//! Which process listens on which TCP port, read from `/proc`.
//!
//! clashtop uses this to tell its own core from anything else answering on
//! the same address: a socket belongs to a process when one of that
//! process's file descriptors links to the socket's inode.

use std::collections::HashSet;

/// A listening TCP socket from `/proc/net/tcp` or `/proc/net/tcp6`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub port: u16,
    pub inode: u64,
}

/// Listening sockets in one `/proc/net/tcp*` table. Lines look like
/// `0: 0100007F:2382 00000000:0000 0A ... 0 12345 ...`, where state 0A is
/// LISTEN and the tenth column is the inode.
pub fn parse_table(text: &str) -> Vec<Listener> {
    let mut out = vec![];
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || f[3] != "0A" {
            continue;
        }
        let Some(port) = f[1]
            .rsplit(':')
            .next()
            .and_then(|p| u16::from_str_radix(p, 16).ok())
        else {
            continue;
        };
        let Ok(inode) = f[9].parse::<u64>() else {
            continue;
        };
        if inode != 0 {
            out.push(Listener { port, inode });
        }
    }
    out
}

/// Every listening TCP socket on this machine (in this network namespace).
pub fn listeners() -> Vec<Listener> {
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|t| parse_table(&t))
        .collect()
}

/// The socket inodes a process holds open. Empty when its file descriptors
/// can't be read (another user's process, unless clashtop runs as root).
pub fn socket_inodes(pid: u32) -> HashSet<u64> {
    let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return HashSet::new();
    };
    dir.flatten()
        .filter_map(|e| std::fs::read_link(e.path()).ok())
        .filter_map(|l| {
            let s = l.to_string_lossy().into_owned();
            s.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
        })
        .collect()
}

/// The ports a process listens on, sorted.
pub fn ports_of(pid: u32, all: &[Listener]) -> Vec<u16> {
    let mine = socket_inodes(pid);
    let mut ports: Vec<u16> = all
        .iter()
        .filter(|l| mine.contains(&l.inode))
        .map(|l| l.port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Who listens on a port, as far as clashtop can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortOwner {
    /// Nothing listens there.
    Free,
    /// The given process listens there.
    Process(u32),
    /// Something listens there, but not the given process.
    Other,
    /// `/proc` can't be read (not Linux), so ownership can't be checked.
    Unknown,
}

/// Whether `pid` owns the listening socket on `port`.
pub fn owner(port: u16, pid: Option<u32>) -> PortOwner {
    if !std::path::Path::new("/proc/net/tcp").exists() {
        return if pid.is_some() {
            PortOwner::Unknown
        } else {
            PortOwner::Free
        };
    }
    let all = listeners();
    let on_port: Vec<&Listener> = all.iter().filter(|l| l.port == port).collect();
    if on_port.is_empty() {
        return PortOwner::Free;
    }
    if let Some(pid) = pid {
        let mine = socket_inodes(pid);
        if on_port.iter().any(|l| mine.contains(&l.inode)) {
            return PortOwner::Process(pid);
        }
    }
    PortOwner::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_listening_sockets_only() {
        let t = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:2382 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 41001 1 0000000000000000 100 0 0 10 0
   1: 0100007F:1ED2 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 41002 1 0000000000000000 100 0 0 10 0
   2: 0100007F:1ED2 0100007F:C350 01 00000000:00000000 00:00000000 00000000     0        0 41003 1 0000000000000000 100 0 0 10 0
";
        assert_eq!(
            parse_table(t),
            vec![
                Listener {
                    port: 9090,
                    inode: 41001
                },
                Listener {
                    port: 7890,
                    inode: 41002
                }
            ]
        );
    }

    #[test]
    fn reads_ipv6_tables() {
        let t = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000000000000:1ED2 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 52001 1 0000000000000000 100 0 0 10 0
";
        assert_eq!(
            parse_table(t),
            vec![Listener {
                port: 7890,
                inode: 52001
            }]
        );
    }
}
