//! NFS over ONC RPC (RFC 5531): NFSv3 LOOKUP/CREATE/READ/WRITE (RFC 1813,
//! file handles mapped to names through LOOKUP replies) and NFSv4 COMPOUND
//! (RFC 7530/8881) with PUTFH/LOOKUP/OPEN path reconstruction.

use super::rd::{Rd, text};

const NFS_PROG: u32 = 100_003;
const MAX_ENTRIES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NfsFile {
    pub path: String,
    pub access: Access,
    pub version: u32,
}

#[derive(Clone, Debug, Default)]
pub struct NfsState {
    /// xid -> path of a v3 LOOKUP/CREATE awaiting its reply.
    pending: Vec<(u32, String)>,
    /// file handle -> (path, reported read, reported write)
    fhs: Vec<(Vec<u8>, String, bool, bool)>,
}

fn push_capped<T>(v: &mut Vec<T>, x: T) {
    if v.len() >= MAX_ENTRIES {
        v.remove(0);
    }
    v.push(x);
}

impl NfsState {
    fn fh_path(&self, fh: &[u8]) -> Option<String> {
        self.fhs
            .iter()
            .rev()
            .find(|f| f.0 == fh)
            .map(|f| f.1.clone())
    }

    fn join(&self, dir: &[u8], name: &str) -> String {
        match self.fh_path(dir) {
            Some(p) if !p.is_empty() => format!("{p}/{name}"),
            _ => name.to_string(),
        }
    }

    /// TCP segment with RPC record marking.
    pub fn tcp_segment(&mut self, d: &[u8], out: &mut Vec<NfsFile>) {
        let mut pos = 0;
        for _ in 0..16 {
            let Some(m) = d.get(pos..pos + 4) else { break };
            let len = (u32::from_be_bytes([m[0], m[1], m[2], m[3]]) & 0x7fff_ffff) as usize;
            if len < 24 {
                break;
            }
            let start = pos + 4;
            self.message(&d[start..(start + len).min(d.len())], out);
            pos = start + len;
        }
    }

    /// One RPC message (UDP payload or TCP record).
    pub fn message(&mut self, m: &[u8], out: &mut Vec<NfsFile>) {
        let mut r = Rd::new(m);
        let (Some(xid), Some(mtype)) = (r.be32(), r.be32()) else {
            return;
        };
        match mtype {
            0 => {
                let _ = self.call(xid, &mut r, out);
            }
            1 => {
                let _ = self.reply(xid, &mut r);
            }
            _ => {}
        }
    }

    fn call(&mut self, xid: u32, r: &mut Rd<'_>, out: &mut Vec<NfsFile>) -> Option<()> {
        if r.be32()? != 2 || r.be32()? != NFS_PROG {
            return None;
        }
        let vers = r.be32()?;
        let proc_ = r.be32()?;
        r.be32()?;
        r.xdr_opaque(400)?; // credentials
        r.be32()?;
        r.xdr_opaque(400)?; // verifier
        match (vers, proc_) {
            (3, 3) | (3, 8) => {
                let dir = r.xdr_opaque(64)?;
                let name = text(r.xdr_opaque(255)?, 255);
                let path = self.join(dir, &name);
                if proc_ == 8 {
                    out.push(NfsFile {
                        path: path.clone(),
                        access: Access::Write,
                        version: 3,
                    });
                }
                push_capped(&mut self.pending, (xid, path));
            }
            (3, 6) | (3, 7) => {
                let fh = r.xdr_opaque(64)?;
                let write = proc_ == 7;
                if let Some(f) = self.fhs.iter_mut().rev().find(|f| f.0 == fh) {
                    let seen = if write { &mut f.3 } else { &mut f.2 };
                    if !*seen {
                        *seen = true;
                        out.push(NfsFile {
                            path: f.1.clone(),
                            access: if write { Access::Write } else { Access::Read },
                            version: 3,
                        });
                    }
                }
            }
            (4, 1) => self.compound(r, out)?,
            _ => {}
        }
        Some(())
    }

    fn reply(&mut self, xid: u32, r: &mut Rd<'_>) -> Option<()> {
        let i = self.pending.iter().position(|p| p.0 == xid)?;
        let (_, path) = self.pending.remove(i);
        if r.be32()? != 0 {
            return None; // denied
        }
        r.be32()?;
        r.xdr_opaque(400)?;
        if r.be32()? != 0 || r.be32()? != 0 {
            return None; // accept_stat / nfsstat3
        }
        // LOOKUP3resok starts with the object handle; CREATE3resok with
        // post_op_fh3 (bool + handle).
        let save = r.pos;
        let fh = match r.xdr_opaque(64) {
            Some(fh) if fh.len() > 1 => fh,
            _ => {
                r.pos = save;
                if r.be32()? != 1 {
                    return None;
                }
                r.xdr_opaque(64)?
            }
        };
        push_capped(&mut self.fhs, (fh.to_vec(), path, false, false));
        Some(())
    }

    fn compound(&mut self, r: &mut Rd<'_>, out: &mut Vec<NfsFile>) -> Option<()> {
        r.xdr_opaque(64)?; // tag
        let _minor = r.be32()?;
        let n = r.be32()?.min(32);
        let mut cur = String::new();
        for _ in 0..n {
            match r.be32()? {
                // SEQUENCE
                53 => r.skip(32)?,
                // PUTFH
                22 => cur = self.fh_path(r.xdr_opaque(128)?).unwrap_or_default(),
                // PUTROOTFH, PUTPUBFH
                24 | 23 => cur.clear(),
                15 => {
                    let name = text(r.xdr_opaque(255)?, 255);
                    cur = if cur.is_empty() {
                        name
                    } else {
                        format!("{cur}/{name}")
                    };
                }
                16 => {
                    if let Some(i) = cur.rfind('/') {
                        cur.truncate(i);
                    } else {
                        cur.clear();
                    }
                }
                10 | 31 | 32 => {} // GETFH, RESTOREFH, SAVEFH
                9 => {
                    let words = r.be32()?.min(8);
                    r.skip(4 * words as usize)?;
                }
                3 => r.skip(4)?, // ACCESS
                18 => {
                    let (name, access) = open_args(r)?;
                    let path = match (cur.is_empty(), name) {
                        (_, None) => cur.clone(),
                        (true, Some(n)) => n,
                        (false, Some(n)) => format!("{cur}/{n}"),
                    };
                    if !path.is_empty() {
                        out.push(NfsFile {
                            path,
                            access,
                            version: 4,
                        });
                    }
                    return Some(());
                }
                _ => return Some(()),
            }
        }
        Some(())
    }
}

/// OPEN4args: returns (CLAIM_NULL component name, share access).
fn open_args(r: &mut Rd<'_>) -> Option<(Option<String>, Access)> {
    r.be32()?; // seqid
    let share = r.be32()? & 3;
    r.be32()?; // deny
    r.be64()?; // clientid
    r.xdr_opaque(1024)?; // owner
    if r.be32()? == 1 {
        // OPEN4_CREATE
        match r.be32()? {
            0 | 1 => {
                let words = r.be32()?.min(8);
                r.skip(4 * words as usize)?;
                r.xdr_opaque(4096)?;
            }
            2 => r.skip(8)?,
            3 => {
                r.skip(8)?;
                let words = r.be32()?.min(8);
                r.skip(4 * words as usize)?;
                r.xdr_opaque(4096)?;
            }
            _ => return None,
        }
    }
    let claim = r.be32()?;
    let name = if claim == 0 {
        Some(text(r.xdr_opaque(255)?, 255))
    } else {
        None
    };
    let access = match share {
        1 => Access::Read,
        2 => Access::Write,
        _ => Access::Both,
    };
    Some((name, access))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen::nfs;

    #[test]
    fn v3_lookup_then_read_and_create() {
        let mut s = NfsState::default();
        let mut out = Vec::new();
        s.tcp_segment(&nfs::v3_lookup_call(1, &[1; 32], "export"), &mut out);
        s.tcp_segment(&nfs::v3_lookup_reply(1, &[2; 32]), &mut out);
        s.tcp_segment(&nfs::v3_lookup_call(2, &[2; 32], "video.mkv"), &mut out);
        s.tcp_segment(&nfs::v3_lookup_reply(2, &[3; 32]), &mut out);
        assert!(out.is_empty());
        s.tcp_segment(&nfs::v3_read_call(3, &[3; 32]), &mut out);
        s.tcp_segment(&nfs::v3_read_call(4, &[3; 32]), &mut out);
        assert_eq!(
            out,
            [NfsFile {
                path: "export/video.mkv".into(),
                access: Access::Read,
                version: 3
            }]
        );
        out.clear();
        s.tcp_segment(&nfs::v3_create_call(5, &[2; 32], "novy.txt"), &mut out);
        assert_eq!(out[0].path, "export/novy.txt");
        assert_eq!(out[0].access, Access::Write);
    }

    #[test]
    fn v4_compound_open() {
        let mut s = NfsState::default();
        let mut out = Vec::new();
        s.message(
            &nfs::v4_open_call(9, &["home", "anna"], "memo.odt", 2),
            &mut out,
        );
        assert_eq!(
            out,
            [NfsFile {
                path: "home/anna/memo.odt".into(),
                access: Access::Write,
                version: 4
            }]
        );
    }

    #[test]
    fn garbage() {
        let mut s = NfsState::default();
        let mut out = Vec::new();
        s.tcp_segment(&[0x80, 0, 0, 30, 0, 0, 0, 1], &mut out);
        s.message(&[0xff; 64], &mut out);
        assert!(out.is_empty());
    }
}
