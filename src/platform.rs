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
    pub wsl_mirrored: bool,
    /// Other tunnel interfaces that are up (tailscale0, wg0, …).
    pub tunnels: Vec<String>,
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
    if std::env::var_os("WSL_DISTRO_NAME").is_some() || read("/proc/version").to_lowercase().contains("microsoft") {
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
            return Some((f[0].to_string(), format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])));
        }
    }
    None
}

/// IPv4 address and prefix length of an interface, from getifaddrs.
fn address_of(iface: &str) -> String {
    let mut out = String::new();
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
            let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_string_lossy();
            if name != iface {
                continue;
            }
            let addr = &*(ifa.ifa_addr as *const libc::sockaddr_in);
            let ip = std::net::Ipv4Addr::from(u32::from_be(addr.sin_addr.s_addr));
            let prefix = if ifa.ifa_netmask.is_null() {
                32
            } else {
                u32::from_be((*(ifa.ifa_netmask as *const libc::sockaddr_in)).sin_addr.s_addr).count_ones()
            };
            out = format!("{ip}/{prefix}");
            break;
        }
        libc::freeifaddrs(head);
    }
    out
}

fn wsl_mirrored() -> bool {
    let Ok(users) = std::fs::read_dir("/mnt/c/Users") else { return false };
    users.flatten().any(|u| {
        let text = std::fs::read_to_string(u.path().join(".wslconfig")).unwrap_or_default().to_lowercase();
        text.lines().any(|l| l.replace(' ', "").starts_with("networkingmode=mirrored"))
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
    let address = if iface.is_empty() { String::new() } else { address_of(&iface) };
    let wireless = !iface.is_empty() && Path::new(&format!("/sys/class/net/{iface}/wireless")).exists();
    let dns = read("/etc/resolv.conf")
        .lines()
        .find_map(|l| l.strip_prefix("nameserver").map(|v| v.trim().to_string()))
        .unwrap_or_default();
    let tunnels = std::fs::read_dir("/sys/class/net")
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with("tailscale") || n.starts_with("wg") || n.starts_with("zt"))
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
        wsl_mirrored: kind == Kind::Wsl && wsl_mirrored(),
        tunnels,
    }
}
