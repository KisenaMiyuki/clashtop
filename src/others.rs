//! Other mihomo or Clash cores: found from the outside, never contacted.
//!
//! clashtop controls exactly one core, the one it tracks (its systemd unit
//! or the process in its pid file). Any other core is only observed, so the
//! dashboard can say what it means for clashtop's own:
//!
//! - in WSL: processes in `/proc`, their listening ports and TUN device;
//! - on Windows, through WSL interop: `tasklist.exe` for processes,
//!   `netstat.exe -ano` for listening ports, `ipconfig.exe` for TUN
//!   addresses. Their labels are translated on non-English Windows, so the
//!   parsers rely on numbers and addresses, never on words.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::i18n::{t, tf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// Windows, seen from WSL.
    Windows,
    /// This machine: inside WSL, or a Linux desktop or server.
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherCore {
    pub place: Place,
    /// The program people know it as: `Clash Verge`, `FlClash`, `mihomo`.
    pub name: String,
    pub pid: u32,
    /// Listening TCP ports, sorted.
    pub ports: Vec<u16>,
    pub tun: bool,
}

/// What another core means for clashtop's, most severe first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// It holds one of clashtop's ports: clashtop's core can't start.
    Ports(u16),
    /// Its TUN is on: WSL traffic can go through two proxies.
    Tun,
    /// Another core on this machine (inside WSL), not clashtop's.
    Local,
    /// No conflict found.
    Ok,
}

/// clashtop's own ports and the network facts the risks depend on.
pub struct Ours {
    /// Mixed port, then controller port.
    pub ports: [u16; 2],
    /// WSL in mirrored mode: Windows and WSL share localhost and ports.
    pub mirrored: bool,
    /// clashtop's TUN is on.
    pub tun_on: bool,
    /// clashtop runs inside WSL.
    pub wsl: bool,
}

impl OtherCore {
    /// Ports are shared with cores in the same network namespace only: WSL
    /// itself, or Windows when WSL mirrors its networking.
    pub fn shares_ports(&self, ours: &Ours) -> bool {
        self.place == Place::Local || ours.mirrored
    }

    pub fn taken(&self, ours: &Ours) -> Vec<u16> {
        if !self.shares_ports(ours) {
            return vec![];
        }
        ours.ports
            .iter()
            .copied()
            .filter(|p| self.ports.contains(p))
            .collect()
    }

    pub fn risk(&self, ours: &Ours) -> Risk {
        if let Some(p) = self.taken(ours).first() {
            Risk::Ports(*p)
        } else if self.tun {
            Risk::Tun
        } else if self.place == Place::Local {
            Risk::Local
        } else {
            Risk::Ok
        }
    }

    /// The core card's row label, where it runs; `=` keeps it untranslated.
    pub fn label(&self, ours: &Ours) -> &'static str {
        match self.place {
            Place::Windows => "=windows",
            Place::Local if ours.wsl => "=wsl",
            Place::Local => "=local",
        }
    }

    /// The tag's last word, which is never cut: the taken port, `TUN`, the
    /// pid, or `ok`.
    pub fn tag_suffix(&self, ours: &Ours) -> String {
        match self.risk(ours) {
            Risk::Ports(p) => format!(":{p}"),
            Risk::Tun => "TUN".into(),
            Risk::Local => format!("pid {}", self.pid),
            Risk::Ok => t("other-tag-ok"),
        }
    }

    /// The card tag in `vw` cells, as (`! name`, ` · suffix`). The suffix is
    /// never cut; a long name is shortened to make room.
    pub fn tag(&self, ours: &Ours, vw: usize) -> (String, String) {
        use crate::text::{fit_left, width};
        let pre = if self.risk(ours) == Risk::Ok {
            ""
        } else {
            "! "
        };
        let tail = format!(" · {}", self.tag_suffix(ours));
        let room = vw.saturating_sub(width(pre) + width(&tail)).max(2);
        let name = if width(&self.name) <= room {
            self.name.clone()
        } else {
            fit_left(&self.name, room).trim_end().to_string()
        };
        (format!("{pre}{name}"), tail)
    }

    /// The full warning for a toast: who, what it holds, and what may happen.
    pub fn message(&self, ours: &Ours) -> String {
        let ports = self
            .ports
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let who = match self.place {
            Place::Windows => tf("other-on-windows", &[("name", (&self.name).into())]),
            Place::Local if ours.wsl => tf("other-in-wsl", &[("name", (&self.name).into())]),
            Place::Local => tf("other-local", &[("name", (&self.name).into())]),
        };
        let mut f = vec![who];
        match self.risk(ours) {
            Risk::Ports(_) => {
                f.push(tf("other-holds-ports", &[("ports", (&ports).into())]));
                f.push(t("other-blocks-start"));
                if self.taken(ours).contains(&ours.ports[0]) {
                    f.push(tf(
                        "other-apps-reach-it",
                        &[("addr", (&format!("127.0.0.1:{}", ours.ports[0])).into())],
                    ));
                }
                if self.place == Place::Windows {
                    f.push(t("other-windows-system-proxy"));
                }
                f.push(t("other-f-moves"));
            }
            Risk::Tun => {
                f.push(t("other-tun-on"));
                f.push(t("other-tun-double-proxy"));
                f.push(t(if ours.tun_on {
                    "other-tun-ours-on"
                } else {
                    "other-tun-ours-off"
                }));
            }
            Risk::Local => {
                f.push(format!("pid {}", self.pid));
                if !ports.is_empty() {
                    f.push(tf("other-ports", &[("ports", (&ports).into())]));
                }
                f.push(t("other-left-alone"));
                f.push(t("other-wsl-risk"));
            }
            Risk::Ok => {
                if !ports.is_empty() {
                    f.push(tf("other-ports", &[("ports", (&ports).into())]));
                }
                f.push(t("other-no-tun"));
                f.push(t("other-no-conflict"));
                if self.shares_ports(ours) {
                    if let Some(p) = self.ports.iter().find(|p| **p != ours.ports[1]) {
                        f.push(tf(
                            "other-apps-reach-it",
                            &[("addr", (&format!("127.0.0.1:{p}")).into())],
                        ));
                    }
                }
            }
        }
        f.join(" · ")
    }
}

/// The other core that matters most, if any.
pub fn worst<'a>(others: &'a [OtherCore], ours: &Ours) -> Option<&'a OtherCore> {
    others.iter().min_by_key(|o| o.risk(ours))
}

// ───────────── finding them ─────────────

/// Process names (as `/proc/<pid>/comm` shows them, cut to 15 bytes) of
/// mihomo and Clash cores on Linux.
fn linux_core_name(comm: &str) -> Option<&'static str> {
    let c = comm.trim();
    if c == "mihomo"
        || c.starts_with("mihomo-")
        || c == "clash-meta"
        || c.starts_with("clash-linux")
        || c == "clash"
    {
        Some("mihomo")
    } else if c.starts_with("verge-mihomo") {
        Some("Clash Verge")
    } else if c.starts_with("FlClashCore") {
        Some("FlClash")
    } else {
        None
    }
}

/// Cores on this machine (inside WSL, or on a Linux desktop) other than the
/// tracked one.
pub fn find_local(tracked: Option<u32>) -> Vec<OtherCore> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return vec![];
    };
    let all = crate::sockets::listeners();
    let mut out = vec![];
    for e in dir.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if Some(pid) == tracked || pid == std::process::id() || !crate::core::alive(pid) {
            continue;
        }
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        let Some(name) = linux_core_name(&comm) else {
            continue;
        };
        let tun = std::fs::read_dir(format!("/proc/{pid}/fd"))
            .map(|d| {
                d.flatten().any(|f| {
                    std::fs::read_link(f.path())
                        .is_ok_and(|l| l == std::path::Path::new("/dev/net/tun"))
                })
            })
            .unwrap_or(false);
        out.push(OtherCore {
            place: Place::Local,
            name: name.into(),
            pid,
            ports: crate::sockets::ports_of(pid, &all),
            tun,
        });
    }
    out.sort_by_key(|o| o.pid);
    out
}

/// Windows executables that are proxy cores, with the program they belong to.
/// A plain `mihomo.exe` is named after a known client running beside it.
const WINDOWS_CORES: &[(&str, &str)] = &[
    ("verge-mihomo", "Clash Verge"),
    ("flclashcore", "FlClash"),
    ("mihomo", "mihomo"),
    ("clash-meta", "Clash.Meta"),
    ("clash-win64", "Clash"),
    ("clash-rs", "clash-rs"),
    ("clash", "Clash"),
];
const WINDOWS_CLIENTS: &[(&str, &str)] = &[
    ("clash-verge", "Clash Verge"),
    ("clash verge", "Clash Verge"),
    ("flclash", "FlClash"),
    ("mihomo-party", "Mihomo Party"),
    ("mihomo party", "Mihomo Party"),
    ("clash-nyanpasu", "Clash Nyanpasu"),
    ("clash nyanpasu", "Clash Nyanpasu"),
    ("clash for windows", "Clash for Windows"),
];

/// `tasklist.exe /FO CSV /NH` lines: `"verge-mihomo.exe","14872","Console","1","45,120 K"`.
pub fn parse_tasklist(text: &str) -> Vec<(String, u32)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split("\",\"");
            let name = f.next()?.trim().trim_start_matches('"').to_string();
            let pid = f.next()?.trim_matches('"').parse().ok()?;
            Some((name, pid))
        })
        .collect()
}

/// Proxy cores among Windows processes, named after their client.
pub fn windows_cores(procs: &[(String, u32)]) -> Vec<(String, u32)> {
    let stem = |n: &str| n.to_lowercase().trim_end_matches(".exe").to_string();
    let client = procs.iter().find_map(|(n, _)| {
        let s = stem(n);
        WINDOWS_CLIENTS
            .iter()
            .find(|(k, _)| s == *k || s.starts_with(&format!("{k}-")))
            .map(|(_, v)| *v)
    });
    procs
        .iter()
        .filter_map(|(n, pid)| {
            let s = stem(n);
            // the client's own window process is not the core
            if WINDOWS_CLIENTS.iter().any(|(k, _)| s == *k) {
                return None;
            }
            let (_, name) = WINDOWS_CORES.iter().find(|(k, _)| {
                s == *k || s.starts_with(&format!("{k}-")) || s.starts_with(&format!("{k}_"))
            })?;
            let name = if *name == "mihomo" || *name == "Clash" {
                client.unwrap_or(name)
            } else {
                name
            };
            Some((name.to_string(), *pid))
        })
        .collect()
}

/// Listening TCP ports per pid from `netstat.exe -ano`. A listening socket
/// is the one whose foreign address is `0.0.0.0:0` or `[::]:0`; the state
/// column is translated on non-English Windows, so it isn't read.
pub fn parse_netstat(text: &str) -> Vec<(u32, u16)> {
    let mut out = vec![];
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 5 || !f[0].eq_ignore_ascii_case("TCP") {
            continue;
        }
        if !(f[2] == "0.0.0.0:0" || f[2] == "[::]:0") {
            continue;
        }
        let Some(port) = f[1].rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) else {
            continue;
        };
        let Some(pid) = f.last().and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        out.push((pid, port));
    }
    out
}

/// Whether `ipconfig.exe` shows an address in the ranges proxy clients give
/// their TUN adapters: mihomo's 198.18.0.0/15 and Clash Verge's 172.19.0.0/30.
pub fn ipconfig_has_tun(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|w| w.parse::<std::net::Ipv4Addr>().ok())
        .any(|ip| {
            let o = ip.octets();
            (o[0] == 198 && (o[1] & 0xfe) == 18)
                || (o[0] == 172 && o[1] == 19 && o[2] == 0 && o[3] < 4)
        })
}

/// Runs a Windows program through WSL interop, giving up after `limit`.
fn run(cmd: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = std::io::Read::read_to_end(&mut out, &mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader
        .join()
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Cores running on Windows, seen from WSL. Empty when interop is off.
pub fn find_windows() -> Vec<OtherCore> {
    let limit = Duration::from_secs(3);
    let Some(list) = run("tasklist.exe", &["/FO", "CSV", "/NH"], limit) else {
        return vec![];
    };
    let cores = windows_cores(&parse_tasklist(&list));
    if cores.is_empty() {
        return vec![];
    }
    let listening = run("netstat.exe", &["-ano"], limit)
        .map(|s| parse_netstat(&s))
        .unwrap_or_default();
    let tun = run("ipconfig.exe", &[], limit).is_some_and(|s| ipconfig_has_tun(&s));
    let mut out: Vec<OtherCore> = cores
        .into_iter()
        .map(|(name, pid)| {
            let mut ports: Vec<u16> = listening
                .iter()
                .filter(|(p, _)| *p == pid)
                .map(|(_, port)| *port)
                .collect();
            ports.sort_unstable();
            ports.dedup();
            OtherCore {
                place: Place::Windows,
                name,
                pid,
                ports,
                tun: false,
            }
        })
        .collect();
    // the TUN address can't be tied to a process; it goes to the first core
    if let Some(o) = out.first_mut() {
        o.tun = tun;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ours(mirrored: bool) -> Ours {
        Ours {
            ports: [7890, 9090],
            mirrored,
            tun_on: false,
            wsl: true,
        }
    }

    fn core(place: Place, ports: &[u16], tun: bool) -> OtherCore {
        OtherCore {
            place,
            name: "FlClash".into(),
            pid: 9316,
            ports: ports.to_vec(),
            tun,
        }
    }

    #[test]
    fn classifies_risk() {
        let win = core(Place::Windows, &[7890, 9090], false);
        assert_eq!(win.risk(&ours(true)), Risk::Ports(7890));
        // NAT: Windows ports are its own
        assert_eq!(win.risk(&ours(false)), Risk::Ok);
        assert_eq!(
            core(Place::Windows, &[7897], true).risk(&ours(false)),
            Risk::Tun
        );
        assert_eq!(
            core(Place::Local, &[7891], false).risk(&ours(false)),
            Risk::Local
        );
        assert_eq!(
            core(Place::Local, &[9090], false).risk(&ours(false)),
            Risk::Ports(9090)
        );
        let all = [
            core(Place::Windows, &[7897], false),
            core(Place::Windows, &[7890], false),
        ];
        assert_eq!(worst(&all, &ours(true)).unwrap().ports, vec![7890]);
    }

    #[test]
    fn reads_tasklist_and_names_cores() {
        let t = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\"clash-verge.exe\",\"14000\",\"Console\",\"1\",\"80,120 K\"\r\n\"verge-mihomo.exe\",\"14872\",\"Console\",\"1\",\"45,120 K\"\r\n\"FlClash.exe\",\"9000\",\"Console\",\"1\",\"1 K\"\r\n\"FlClashCore.exe\",\"9316\",\"Console\",\"1\",\"1 K\"\r\n";
        let procs = parse_tasklist(t);
        assert_eq!(procs[2], ("verge-mihomo.exe".to_string(), 14872));
        assert_eq!(
            windows_cores(&procs),
            vec![
                ("Clash Verge".to_string(), 14872),
                ("FlClash".to_string(), 9316)
            ]
        );
        // a plain mihomo.exe takes the client's name
        let p = vec![
            ("mihomo-party.exe".to_string(), 1),
            ("mihomo.exe".to_string(), 2),
        ];
        assert_eq!(windows_cores(&p), vec![("Mihomo Party".to_string(), 2)]);
    }

    #[test]
    fn reads_netstat_in_any_language() {
        let t = "\r\nActive Connections\r\n\r\n  Proto  Local Address          Foreign Address        State           PID\r\n  TCP    127.0.0.1:7890         0.0.0.0:0              LISTENING       9316\r\n  TCP    0.0.0.0:9090           0.0.0.0:0              ABHÖREN         9316\r\n  TCP    127.0.0.1:7890         127.0.0.1:50211        ESTABLISHED     9316\r\n  TCP    [::]:7890              [::]:0                 LISTENING       9316\r\n  UDP    0.0.0.0:5353           *:*                                    2200\r\n";
        assert_eq!(
            parse_netstat(t),
            vec![(9316, 7890), (9316, 9090), (9316, 7890)]
        );
    }

    #[test]
    fn spots_tun_addresses() {
        assert!(ipconfig_has_tun(
            "Unknown adapter Mihomo:\r\n   IPv4 Address. . . . . : 198.18.0.1\r\n"
        ));
        assert!(ipconfig_has_tun(
            "   IPv4 地址 . . . . . . : 172.19.0.1\r\n"
        ));
        assert!(!ipconfig_has_tun(
            "   IPv4 Address. . . . . : 192.168.1.20\r\n   Subnet Mask . . : 255.255.255.0\r\n"
        ));
    }

    /// The core card's value column is 22 cells at 100 columns: every tag
    /// fits uncut there, in every language.
    #[test]
    fn tags_fit_the_core_card() {
        use crate::text::width;
        let _lock = crate::i18n::TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let cases = [
            core(Place::Windows, &[7897, 9097], true),
            core(Place::Windows, &[7890, 9090], false),
            OtherCore {
                place: Place::Local,
                name: "mihomo".into(),
                pid: 4194304,
                ports: vec![7891],
                tun: false,
            },
            core(Place::Windows, &[7897], false),
        ];
        for lang in ["en", "zh-Hans", "zh-Hant", "lzh", "ja", "zh-x-meow"] {
            crate::i18n::set_language(lang);
            for mirrored in [true, false] {
                for c in &cases {
                    for name in ["Clash Verge", "FlClash", "mihomo", "Clash for Windows"] {
                        let c = OtherCore {
                            name: name.into(),
                            ..c.clone()
                        };
                        let (head, tail) = c.tag(&ours(mirrored), 22);
                        assert!(width(&head) + width(&tail) <= 22, "{lang}: {head}{tail}");
                        assert!(
                            tail.ends_with(&c.tag_suffix(&ours(mirrored))),
                            "{lang}: {tail}"
                        );
                        // names stay whole, except the longest one, and beside a pid
                        // of 7 digits only `mihomo` has to
                        let whole = name != "Clash for Windows"
                            && (c.place == Place::Windows || name == "mihomo");
                        if whole {
                            assert!(head.ends_with(name), "{lang}: name cut in {head}{tail}");
                        }
                    }
                }
            }
        }
        crate::i18n::set_language("en");
    }

    #[test]
    fn knows_linux_core_names() {
        assert_eq!(linux_core_name("mihomo\n"), Some("mihomo"));
        assert_eq!(linux_core_name("verge-mihomo-al"), Some("Clash Verge"));
        assert_eq!(linux_core_name("bash"), None);
    }
}
