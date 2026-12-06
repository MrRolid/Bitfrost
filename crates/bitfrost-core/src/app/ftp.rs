//! FTP control channel (RFC 959: RETR/STOR/APPE with CWD tracking, server
//! banner) and the rsync daemon protocol (module and paths from the
//! `--server` argument list).

use super::rd::text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub path: String,
    /// The client uploads (STOR) rather than downloads (RETR).
    pub upload: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FtpState {
    cwd: String,
}

fn join(cwd: &str, name: &str) -> String {
    if name.starts_with('/') || cwd.is_empty() {
        name.to_string()
    } else if cwd.ends_with('/') {
        format!("{cwd}{name}")
    } else {
        format!("{cwd}/{name}")
    }
}

impl FtpState {
    /// Client -> server command lines.
    pub fn client(&mut self, d: &[u8], out: &mut Vec<Transfer>) {
        for line in d.split(|&b| b == b'\n').take(16) {
            let line = text(line, 300);
            let (cmd, arg) = line.split_once(' ').unwrap_or((&line, ""));
            let arg = arg.trim();
            match cmd.to_ascii_uppercase().as_str() {
                "CWD" if !arg.is_empty() => {
                    self.cwd = if arg == ".." {
                        self.cwd
                            .rsplit_once('/')
                            .map(|x| x.0.to_string())
                            .unwrap_or_default()
                    } else {
                        join(&self.cwd, arg)
                    };
                }
                "CDUP" => {
                    self.cwd = self
                        .cwd
                        .rsplit_once('/')
                        .map(|x| x.0.to_string())
                        .unwrap_or_default()
                }
                "RETR" if !arg.is_empty() => out.push(Transfer {
                    path: join(&self.cwd, arg),
                    upload: false,
                }),
                "STOR" | "APPE" | "STOU" => out.push(Transfer {
                    path: join(&self.cwd, if arg.is_empty() { "(STOU)" } else { arg }),
                    upload: true,
                }),
                _ => {}
            }
        }
    }
}

/// Server greeting ("220 ...") of FTP/SMTP, "+OK" of POP3, "* OK" of IMAP.
pub fn banner(d: &[u8]) -> Option<String> {
    let first = d.split(|&b| b == b'\n').next()?;
    let ok = first.starts_with(b"220") || first.starts_with(b"+OK") || first.starts_with(b"* OK");
    ok.then(|| text(first, 80))
}

/// rsync daemon: client -> server data. Returns the module/path list and
/// whether the server is the sender (client downloads).
pub fn rsync_args(d: &[u8], module: &mut Option<String>) -> Option<Transfer> {
    if d.starts_with(b"@RSYNCD:") {
        return None;
    }
    let sep = if d.contains(&0) { 0u8 } else { b'\n' };
    let args: Vec<String> = d
        .split(|&b| b == sep)
        .map(|a| text(a, 200))
        .filter(|a| !a.is_empty())
        .collect();
    if !args.iter().any(|a| a == "--server") {
        // A bare module name line before the arguments.
        if args.len() == 1 && !args[0].starts_with('-') && !args[0].starts_with('#') {
            *module = Some(args[0].clone());
        }
        return None;
    }
    let sender = args.iter().any(|a| a == "--sender");
    let paths: Vec<&String> = args
        .iter()
        .skip_while(|a| *a != ".")
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let path = match (paths.first(), module.as_deref()) {
        (Some(p), _) => p.to_string(),
        (None, Some(m)) => m.to_string(),
        (None, None) => return None,
    };
    Some(Transfer {
        path,
        upload: !sender,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftp_commands() {
        let mut s = FtpState::default();
        let mut out = Vec::new();
        s.client(b"USER anonymous\r\n", &mut out);
        s.client(b"CWD /pub/linux\r\n", &mut out);
        s.client(b"RETR mint-22.iso\r\n", &mut out);
        s.client(b"CWD ..\r\nSTOR upload.txt\r\n", &mut out);
        assert_eq!(
            out,
            [
                Transfer {
                    path: "/pub/linux/mint-22.iso".into(),
                    upload: false
                },
                Transfer {
                    path: "/pub/upload.txt".into(),
                    upload: true
                }
            ]
        );
        assert_eq!(
            banner(b"220 ProFTPD Server (corp)\r\n").unwrap(),
            "220 ProFTPD Server (corp)"
        );
        assert!(banner(b"331 Password required").is_none());
    }

    #[test]
    fn rsync() {
        let mut module = None;
        assert!(rsync_args(b"@RSYNCD: 31.0 sha512 sha256\n", &mut module).is_none());
        assert!(rsync_args(b"backups\n", &mut module).is_none());
        let t = rsync_args(
            b"--server\0--sender\0-vlogDtpre.iLsfxCIvu\0.\0backups/2026/\0\0",
            &mut module,
        )
        .unwrap();
        assert_eq!(
            t,
            Transfer {
                path: "backups/2026/".into(),
                upload: false
            }
        );
        let t = rsync_args(
            b"--server\0-vlogDtpre.iLsfxCIvu\0.\0backups/\0\0",
            &mut module,
        )
        .unwrap();
        assert!(t.upload);
    }
}
