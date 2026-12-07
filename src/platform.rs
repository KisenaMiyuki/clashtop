//! What kind of machine clashtop runs on, and how it is wired to the network.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wsl,
    Desktop,
    Server,
}

#[derive(Debug, Clone, Default)]
pub struct NetInfo {
    pub distro: String,
    pub kernel: String,
    pub desktop: String,
    pub iface: String,
    pub wireless: bool,
    pub address: String,
    pub gateway: String,
    pub dns: String,
    /// WSL networking mode as WSL names it (`nat`, `mirrored`, `virtioproxy`, …); empty off WSL.
    pub wsl_mode: String,
    pub wsl_mirrored: bool,
    /// Other tunnel interfaces that are up (tailscale0, wg0, …).
    pub tunnels: Vec<String>,
    /// Every interface's IPv4 address: (interface, address, prefix length).
    pub addrs: Vec<(String, std::net::Ipv4Addr, u32)>,
}

impl NetInfo {
    /// An interface that looks like another proxy's TUN or a VPN: an address in
    /// the ranges proxy clients use for TUN (198.18.0.0/15, as mihomo and Clash
    /// do; 172.19.0.0/30, FlClash's default). In mirrored WSL this is often a
    /// Windows client's adapter showing up inside Linux. `own` is mihomo's
    /// device, which is skipped.
    pub fn foreign_tun(&self, own: &str) -> Option<String> {
        self.addrs
            .iter()
            .find(|(name, ip, _)| {
                let o = ip.octets();
                let tun_range = (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                    || (o[0] == 172 && o[1] == 19 && o[2] == 0 && o[3] < 4);
                tun_range && name != own && name != "lo"
            })
            .map(|(name, ..)| name.clone())
    }

    /// DNS goes through WSL's DNS tunnelling (the 10.255.255.254 resolver).
    pub fn dns_tunnel(&self) -> bool {
        self.dns == "10.255.255.254"
    }
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// Detects the platform, or takes the `platform` setting when it isn't `auto`.
pub fn detect(setting: &str) -> Kind {
    match setting {
        "wsl" => return Kind::Wsl,
        "desktop" => return Kind::Desktop,
        "server" => return Kind::Server,
        _ => {}
    }
    if std::env::var_os("WSL_DISTRO_NAME").is_some()
        || read("/proc/version").to_lowercase().contains("microsoft")
    {
        Kind::Wsl
    } else if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| !d.is_empty()) {
        Kind::Desktop
    } else {
        Kind::Server
    }
}

/// Default route from /proc/net/route: (interface, gateway).
fn default_route() -> Option<(String, String)> {
    for line in read("/proc/net/route").lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() > 2 && f[1] == "00000000" {
            let g = u32::from_str_radix(f[2], 16).ok()?;
            let b = g.to_le_bytes();
            return Some((
                f[0].to_string(),
                format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]),
            ));
        }
    }
    None
}

/// Every interface's IPv4 addresses with prefix lengths, from getifaddrs.
fn all_addresses() -> Vec<(String, std::net::Ipv4Addr, u32)> {
    let mut out = vec![];
    // SAFETY: getifaddrs allocates a list we only read and then free.
    unsafe {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let mut cur = head;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || (*ifa.ifa_addr).sa_family as i32 != libc::AF_INET {
                continue;
            }
            let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                .to_string_lossy()
                .to_string();
            let addr = &*(ifa.ifa_addr as *const libc::sockaddr_in);
            let ip = std::net::Ipv4Addr::from(u32::from_be(addr.sin_addr.s_addr));
            let prefix = if ifa.ifa_netmask.is_null() {
                32
            } else {
                u32::from_be(
                    (*(ifa.ifa_netmask as *const libc::sockaddr_in))
                        .sin_addr
                        .s_addr,
                )
                .count_ones()
            };
            out.push((name, ip, prefix));
        }
        libc::freeifaddrs(head);
    }
    out
}

/// WSL's networking mode. `wslinfo --networking-mode` answers on current WSL
/// releases; older ones fall back to reading `.wslconfig` in the Windows user
/// folders, which misses a config kept elsewhere.
fn wsl_mode() -> String {
    if let Ok(o) = std::process::Command::new("wslinfo")
        .arg("--networking-mode")
        .stderr(std::process::Stdio::null())
        .output()
    {
        let m = String::from_utf8_lossy(&o.stdout).trim().to_lowercase();
        if o.status.success() && !m.is_empty() && m.chars().all(|c| c.is_ascii_alphanumeric()) {
            return m;
        }
    }
    if wsl_mirrored() {
        "mirrored".into()
    } else {
        "nat".into()
    }
}

fn wsl_mirrored() -> bool {
    let Ok(users) = std::fs::read_dir("/mnt/c/Users") else {
        return false;
    };
    users.flatten().any(|u| {
        let text = std::fs::read_to_string(u.path().join(".wslconfig"))
            .unwrap_or_default()
            .to_lowercase();
        text.lines()
            .any(|l| l.replace(' ', "").starts_with("networkingmode=mirrored"))
    })
}

pub fn gather(kind: Kind) -> NetInfo {
    let os = read("/etc/os-release");
    let distro = os
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').replace(" GNU/Linux", "").to_string())
        .unwrap_or_else(|| "Linux".into());
    let kernel = read("/proc/sys/kernel/osrelease").trim().to_string();
    let (iface, gateway) = default_route().unwrap_or_default();
    let addrs = all_addresses();
    let address = addrs
        .iter()
        .find(|(n, ..)| *n == iface)
        .map(|(_, ip, pre)| format!("{ip}/{pre}"))
        .unwrap_or_default();
    let wireless =
        !iface.is_empty() && Path::new(&format!("/sys/class/net/{iface}/wireless")).exists();
    let dns = read("/etc/resolv.conf")
        .lines()
        .find_map(|l| l.strip_prefix("nameserver").map(|v| v.trim().to_string()))
        .unwrap_or_default();
    let wsl_mode = if kind == Kind::Wsl {
        wsl_mode()
    } else {
        String::new()
    };
    let tunnels = std::fs::read_dir("/sys/class/net")
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    n.starts_with("tailscale") || n.starts_with("wg") || n.starts_with("zt")
                })
                .filter(|n| read(&format!("/sys/class/net/{n}/operstate")).trim() != "down")
                .collect()
        })
        .unwrap_or_default();
    NetInfo {
        distro,
        kernel: kernel.split('-').next().unwrap_or("").to_string(),
        desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        iface,
        wireless,
        address,
        gateway,
        dns,
        wsl_mirrored: wsl_mode == "mirrored",
        wsl_mode,
        tunnels,
        addrs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn finds_foreign_tun() {
        let mut n = NetInfo {
            addrs: vec![
                ("eth0".into(), Ipv4Addr::new(192, 168, 1, 5), 24),
                ("Meta".into(), Ipv4Addr::new(198, 18, 0, 1), 30),
            ],
            ..Default::default()
        };
        assert_eq!(n.foreign_tun("Meta"), None);
        n.addrs
            .push(("eth1".into(), Ipv4Addr::new(172, 19, 0, 1), 30));
        assert_eq!(n.foreign_tun("Meta").as_deref(), Some("eth1"));
        assert_eq!(n.foreign_tun("other").as_deref(), Some("Meta"));
    }
}
