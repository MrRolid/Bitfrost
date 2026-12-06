//! SMB2/3 over TCP 445/139 (MS-SMB2): share path from TREE_CONNECT, file
//! names from CREATE (mapped to the FileId of the response) and the data
//! direction from READ/WRITE. With SMB3 encryption only the transform
//! header is visible ("SMB encrypted").

use super::rd::{Rd, utf16le};

const MAX_ENTRIES: usize = 256;
const ALL_FF: u128 = u128::MAX;

pub const CMD_TREE_CONNECT: u16 = 3;
pub const CMD_CREATE: u16 = 5;
pub const CMD_CLOSE: u16 = 6;
pub const CMD_READ: u16 = 8;
pub const CMD_WRITE: u16 = 9;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmbEvent {
    /// Share connected (path "\\server\share").
    Tree(String),
    /// First READ (`write == false`) or WRITE of a file, issued by the
    /// sender of this segment (the client).
    File { path: String, write: bool },
    /// SMB3 transform header seen.
    Encrypted,
}

#[derive(Clone, Debug, Default)]
pub struct SmbState {
    trees: Vec<(u32, String)>,
    pending_tree: Vec<(u64, String)>,
    pending_create: Vec<(u64, u32, String)>,
    /// FileId -> (path, reported read, reported write)
    files: Vec<(u128, String, bool, bool)>,
    encrypted: bool,
}

fn push_capped<T>(v: &mut Vec<T>, x: T) {
    if v.len() >= MAX_ENTRIES {
        v.remove(0);
    }
    v.push(x);
}

impl SmbState {
    fn tree_path(&self, tid: u32) -> String {
        self.trees
            .iter()
            .rev()
            .find(|t| t.0 == tid)
            .map(|t| t.1.clone())
            .unwrap_or_default()
    }

    fn join(&self, tid: u32, name: &str) -> String {
        let t = self.tree_path(tid);
        match (t.is_empty(), name.is_empty()) {
            (true, _) => name.to_string(),
            (false, true) => t,
            (false, false) => format!("{t}\\{name}"),
        }
    }

    /// One TCP segment (starting at a NetBIOS session header).
    pub fn segment(&mut self, d: &[u8], out: &mut Vec<SmbEvent>) {
        let mut pos = 0;
        for _ in 0..32 {
            let Some(h) = d.get(pos..pos + 4) else { break };
            if h[0] != 0 {
                break;
            }
            let len = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
            let start = pos + 4;
            let end = (start + len).min(d.len());
            self.message(&d[start..end], out);
            pos = start + len;
        }
    }

    fn message(&mut self, m: &[u8], out: &mut Vec<SmbEvent>) {
        match m.get(..4) {
            Some([0xfd, b'S', b'M', b'B']) => {
                if !self.encrypted {
                    self.encrypted = true;
                    out.push(SmbEvent::Encrypted);
                }
            }
            Some([0xfe, b'S', b'M', b'B']) => self.chain(m, out),
            _ => {}
        }
    }

    fn chain(&mut self, m: &[u8], out: &mut Vec<SmbEvent>) {
        let mut off = 0usize;
        let mut chain_name: Option<(u32, String)> = None;
        for _ in 0..16 {
            let Some(h) = m.get(off..) else { break };
            let mut r = Rd::new(h);
            if r.bytes(4) != Some(&[0xfe, b'S', b'M', b'B'][..]) {
                break;
            }
            let (
                Some(_ss),
                Some(_cc),
                Some(status),
                Some(cmd),
                Some(_cr),
                Some(flags),
                Some(next),
                Some(msgid),
            ) = (
                r.le16(),
                r.le16(),
                r.le32(),
                r.le16(),
                r.le16(),
                r.le32(),
                r.le32(),
                r.le64(),
            )
            else {
                break;
            };
            let _ = r.le32();
            let tid = r.le32().unwrap_or(0);
            let response = flags & 1 != 0;
            let body = h.get(64..).unwrap_or(&[]);
            let mut b = Rd::new(body);
            match (cmd, response) {
                (CMD_TREE_CONNECT, false) => {
                    b.skip(4);
                    if let (Some(po), Some(pl)) = (b.le16(), b.le16())
                        && let Some(p) = h.get(po as usize..po as usize + pl as usize)
                    {
                        push_capped(&mut self.pending_tree, (msgid, utf16le(p, 200)));
                    }
                }
                (CMD_TREE_CONNECT, true) if status == 0 => {
                    if let Some(i) = self.pending_tree.iter().position(|p| p.0 == msgid) {
                        let (_, path) = self.pending_tree.remove(i);
                        out.push(SmbEvent::Tree(path.clone()));
                        push_capped(&mut self.trees, (tid, path));
                    }
                }
                (CMD_CREATE, false) => {
                    let name = (|| {
                        let mut b = Rd::at(body, 44);
                        let no = b.le16()? as usize;
                        let nl = b.le16()? as usize;
                        if nl == 0 {
                            return Some(String::new());
                        }
                        Some(utf16le(h.get(no..no + nl)?, 260))
                    })();
                    if let Some(name) = name {
                        chain_name = Some((tid, name.clone()));
                        push_capped(&mut self.pending_create, (msgid, tid, name));
                    }
                }
                (CMD_CREATE, true) if status == 0 => {
                    if let Some(fid) = body
                        .get(64..80)
                        .map(|f| u128::from_le_bytes(f.try_into().unwrap_or([0; 16])))
                        && let Some(i) = self.pending_create.iter().position(|p| p.0 == msgid)
                    {
                        let (_, ptid, name) = self.pending_create.remove(i);
                        let path = self.join(if tid != 0 { tid } else { ptid }, &name);
                        push_capped(&mut self.files, (fid, path, false, false));
                    }
                }
                (CMD_READ | CMD_WRITE, false) => {
                    let write = cmd == CMD_WRITE;
                    if let Some(fid) = body
                        .get(16..32)
                        .map(|f| u128::from_le_bytes(f.try_into().unwrap_or([0; 16])))
                    {
                        if fid == ALL_FF {
                            // Related compound operation on the file just opened.
                            if let Some((t, n)) = &chain_name {
                                out.push(SmbEvent::File {
                                    path: self.join(*t, n),
                                    write,
                                });
                            }
                        } else if let Some(f) = self.files.iter_mut().find(|f| f.0 == fid) {
                            let seen = if write { &mut f.3 } else { &mut f.2 };
                            if !*seen {
                                *seen = true;
                                out.push(SmbEvent::File {
                                    path: f.1.clone(),
                                    write,
                                });
                            }
                        }
                    }
                }
                (CMD_CLOSE, false) => {}
                _ => {}
            }
            if next == 0 {
                break;
            }
            off += next as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen::smb;

    #[test]
    fn tree_create_read_write() {
        let mut s = SmbState::default();
        let mut ev = Vec::new();
        s.segment(&smb::tree_connect_req(10, r"\\fileserver\data"), &mut ev);
        s.segment(&smb::tree_connect_resp(10, 7), &mut ev);
        assert_eq!(ev, [SmbEvent::Tree(r"\\fileserver\data".into())]);
        ev.clear();
        s.segment(&smb::create_req(11, 7, r"projects\budget.xlsx"), &mut ev);
        s.segment(&smb::create_resp(11, 7, 0x55), &mut ev);
        s.segment(&smb::read_req(12, 7, 0x55), &mut ev);
        s.segment(&smb::read_req(13, 7, 0x55), &mut ev);
        s.segment(&smb::write_req(14, 7, 0x55, &[0u8; 300]), &mut ev);
        let p = r"\\fileserver\data\projects\budget.xlsx".to_string();
        assert_eq!(
            ev,
            [
                SmbEvent::File {
                    path: p.clone(),
                    write: false
                },
                SmbEvent::File {
                    path: p,
                    write: true
                }
            ]
        );
    }

    #[test]
    fn compound_and_encryption() {
        let mut s = SmbState::default();
        let mut ev = Vec::new();
        s.segment(&smb::compound_create_read(20, 3, "readme.txt"), &mut ev);
        assert_eq!(
            ev,
            [SmbEvent::File {
                path: "readme.txt".into(),
                write: false
            }]
        );
        ev.clear();
        s.segment(&smb::transform(&[1, 2, 3]), &mut ev);
        s.segment(&smb::transform(&[4, 5, 6]), &mut ev);
        assert_eq!(ev, [SmbEvent::Encrypted]);
    }

    #[test]
    fn garbage_is_ignored() {
        let mut s = SmbState::default();
        let mut ev = Vec::new();
        s.segment(&[0, 0, 0, 200, 0xfe, b'S', b'M', b'B', 0], &mut ev);
        s.segment(&[0, 0xff, 0xff, 0xff], &mut ev);
        s.segment(b"random", &mut ev);
        assert!(ev.is_empty());
    }
}
