//! The mihomo core: finding it and running it.
//!
//! mihomo is a separate file, never embedded. Each clashtop release ships
//! the mihomo build it was tested with beside its own executable, and
//! clashtop updates both together (see [`crate::update`]); it never
//! downloads or replaces mihomo on its own. A mihomo the user points at
//! with `core.path`, or one on PATH, works too. clashtop runs the core as a
//! systemd user service when a user manager is available, and otherwise as
//! a detached background process with a pid file. Either way the core
//! outlives the TUI.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::paths::Paths;

pub const UNIT: &str = "clashtop-mihomo.service";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The mihomo next to clashtop's executable, shipped in the same archive.
    Bundled,
    /// Set with `core.path` or found on PATH; clashtop never replaces it.
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supervisor {
    Systemd,
    Background,
}

#[derive(Debug, Clone)]
pub struct Binary {
    pub path: PathBuf,
    pub source: Source,
}

/// The folder clashtop's executable is in, symlinks resolved: a link in
/// `~/.local/bin` still leads to the extracted archive.
pub fn install_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // after a self-update the running file is gone and the path ends in " (deleted)"
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.parent().map(Path::to_path_buf)
}

/// The mihomo shipped beside clashtop, whether or not it is there.
pub fn bundled_path() -> Option<PathBuf> {
    install_dir().map(|d| d.join("mihomo"))
}

/// Where the core binary is: `core.path`, then the mihomo beside clashtop's
/// executable, then PATH. A `core.path` that doesn't exist finds nothing,
/// rather than quietly running a different core; callers say why.
pub fn locate(core_path: Option<&Path>) -> Option<Binary> {
    if let Some(p) = core_path {
        return p.is_file().then(|| Binary {
            path: p.to_path_buf(),
            source: Source::External,
        });
    }
    if let Some(b) = bundled_path().filter(|p| p.is_file()) {
        return Some(Binary {
            path: b,
            source: Source::Bundled,
        });
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join("mihomo"))
        .find(|p| p.is_file())
        .map(|path| Binary {
            path,
            source: Source::External,
        })
}

/// Why [`locate`] found nothing, for the command line.
pub fn not_found_reason(core_path: Option<&Path>) -> String {
    match core_path {
        Some(p) => format!("core.path is {}, which doesn't exist", p.display()),
        None => "no mihomo found: keep the mihomo that came with clashtop beside it, put one on PATH, or set core.path".into(),
    }
}

/// The architecture as mihomo's release files name it, for display.
pub fn arch_name() -> String {
    match std::env::consts::ARCH {
        "x86_64" => "amd64".into(),
        "aarch64" => "arm64".into(),
        a => a.into(),
    }
}

/// `mihomo -v` → `v1.19.34`.
pub fn binary_version(path: &Path) -> Option<String> {
    let out = Command::new(path)
        .arg("-v")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.split_whitespace()
        .find(|w| {
            (w.starts_with('v') && w[1..].starts_with(|c: char| c.is_ascii_digit()))
                || w.starts_with("alpha")
        })
        .map(str::to_string)
}

/// A systemd user manager is running and reachable.
pub fn systemd_available() -> bool {
    let uid = unsafe { libc::getuid() };
    if !Path::new(&format!("/run/user/{uid}/systemd")).exists() {
        return false;
    }
    Command::new("systemctl")
        .args(["--user", "is-system-running"])
        .stderr(Stdio::null())
        .output()
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            matches!(s.trim(), "running" | "degraded" | "starting")
        })
        .unwrap_or(false)
}

pub fn supervisor() -> Supervisor {
    if systemd_available() {
        Supervisor::Systemd
    } else {
        Supervisor::Background
    }
}

fn args(paths: &Paths) -> Vec<String> {
    vec![
        "-d".into(),
        paths.run_dir().display().to_string(),
        "-f".into(),
        paths.run_config().display().to_string(),
    ]
}

fn unit_text(bin: &Path, paths: &Paths) -> String {
    let quote = |s: String| {
        if s.contains(' ') {
            format!("\"{s}\"")
        } else {
            s
        }
    };
    let exec = std::iter::once(bin.display().to_string())
        .chain(args(paths))
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "# written by clashtop; changes are overwritten when clashtop reinstalls the unit\n\
         [Unit]\nDescription=mihomo proxy core (managed by clashtop)\nAfter=network-online.target\n\n\
         [Service]\nType=simple\nExecStart={exec}\nRestart=on-failure\nRestartSec=3\nLimitNOFILE=65535\n\n\
         [Install]\nWantedBy=default.target\n"
    )
}

fn systemctl(args: &[&str]) -> Result<String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .context("running systemctl")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("systemctl --user {}: {}", args.join(" "), err.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn unit_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("systemd/user").join(UNIT)
}

/// Writes the unit when it is missing or out of date.
fn ensure_unit(bin: &Path, paths: &Paths) -> Result<()> {
    let p = unit_path();
    let want = unit_text(bin, paths);
    if std::fs::read_to_string(&p).ok().as_deref() != Some(want.as_str()) {
        crate::paths::write_atomic(&p, want.as_bytes())?;
        systemctl(&["daemon-reload"])?;
        let _ = systemctl(&["enable", UNIT]);
    }
    Ok(())
}

/// What is running right now.
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub running: bool,
    pub pid: Option<u32>,
    /// Unix seconds the process started.
    pub since: Option<i64>,
}

fn proc_start_secs(pid: u32) -> Option<i64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    let start_ticks: f64 = after.split_whitespace().nth(19)?.parse().ok()?;
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let now = crate::time::now_secs() as f64;
    Some((now - uptime + start_ticks / hz) as i64)
}

/// The process exists and isn't a zombie waiting to be reaped.
pub fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| {
            s.rsplit_once(')')
                .map(|(_, rest)| !rest.trim_start().starts_with('Z'))
        })
        .unwrap_or(false)
}

fn exe_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

fn same_file(a: &Path, b: &Path) -> bool {
    let strip = |p: &Path| PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)"));
    match (strip(a).canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => strip(a) == b,
    }
}

/// The pid from the pid file, only if that process really is our core (a
/// stale file can point at a pid another program reuses).
fn background_pid(paths: &Paths, bin: &Path) -> Option<u32> {
    let pid: u32 = std::fs::read_to_string(paths.pid_file())
        .ok()?
        .trim()
        .parse()
        .ok()?;
    if !alive(pid) {
        return None;
    }
    let exe = exe_of(pid)?;
    // a core started by a clashtop before the bundled core (from the old
    // managed folder) is still ours, so it can be stopped and restarted
    (same_file(&exe, bin) || same_file(&exe, &paths.legacy_core())).then_some(pid)
}

/// The tracked core only: the systemd unit's main process, or the process
/// in the pid file if it runs the configured binary. Other cores are found
/// by [`crate::others`] and never counted here.
pub fn status(sup: Supervisor, paths: &Paths, bin: Option<&Path>) -> Status {
    let pid = match sup {
        Supervisor::Systemd => systemctl(&["show", "-p", "MainPID", "--value", UNIT])
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|p| *p > 0),
        Supervisor::Background => bin.and_then(|b| background_pid(paths, b)),
    };
    Status {
        running: pid.is_some(),
        pid,
        since: pid.and_then(proc_start_secs),
    }
}

pub fn start(sup: Supervisor, bin: &Path, paths: &Paths) -> Result<()> {
    std::fs::create_dir_all(paths.run_dir())?;
    match sup {
        Supervisor::Systemd => {
            ensure_unit(bin, paths)?;
            systemctl(&["start", UNIT]).map(|_| ())
        }
        Supervisor::Background => {
            if background_pid(paths, bin).is_some() {
                return Ok(());
            }
            std::fs::create_dir_all(&paths.state)?;
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(paths.core_log())?;
            let child = Command::new(bin)
                .args(args(paths))
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                // its own process group, so a ^C in the terminal doesn't reach it
                .process_group(0)
                .spawn()
                .with_context(|| format!("starting {}", bin.display()))?;
            crate::paths::write_atomic(&paths.pid_file(), child.id().to_string().as_bytes())?;
            // the child is not waited for: it keeps running after clashtop exits
            std::mem::forget(child);
            Ok(())
        }
    }
}

pub fn stop(sup: Supervisor, bin: &Path, paths: &Paths) -> Result<()> {
    match sup {
        Supervisor::Systemd => {
            if !unit_active() {
                bail!("{UNIT} isn't running");
            }
            systemctl(&["stop", UNIT]).map(|_| ())
        }
        Supervisor::Background => {
            if !stop_background(bin, paths)? {
                bail!("no mihomo started by clashtop is running");
            }
            Ok(())
        }
    }
}

/// Stops the process in the pid file; false when there was none to stop.
fn stop_background(bin: &Path, paths: &Paths) -> Result<bool> {
    let Some(pid) = background_pid(paths, bin) else {
        let _ = std::fs::remove_file(paths.pid_file());
        return Ok(false);
    };
    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        // reaps it when this clashtop started it; harmless otherwise
        unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) };
        if !alive(pid) {
            break;
        }
    }
    if alive(pid) {
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) };
    }
    let _ = std::fs::remove_file(paths.pid_file());
    Ok(true)
}

pub fn unit_active() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", UNIT])
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether the core clashtop started is still alive (it can exit right after
/// starting, for example when a port is taken).
pub fn ours_alive(sup: Supervisor, bin: &Path, paths: &Paths) -> bool {
    match sup {
        Supervisor::Systemd => unit_active(),
        Supervisor::Background => background_pid(paths, bin).is_some(),
    }
}

/// The last error mihomo logged, from its log file or the unit's journal.
pub fn last_error(sup: Supervisor, paths: &Paths) -> Option<String> {
    let text = match sup {
        Supervisor::Background => std::fs::read_to_string(paths.core_log()).ok()?,
        Supervisor::Systemd => {
            let o = Command::new("journalctl")
                .args(["--user", "-u", UNIT, "-n", "40", "-o", "cat", "--no-pager"])
                .output()
                .ok()?;
            String::from_utf8_lossy(&o.stdout).into_owned()
        }
    };
    text.lines()
        .rev()
        .take(60)
        .find(|l| l.contains("level=fatal") || l.contains("level=error"))
        .map(|l| {
            // time="…" level=error msg="the message"
            match l.split_once("msg=") {
                Some((_, m)) => m.trim().trim_matches('"').replace("\\\"", "\""),
                None => l.trim().to_string(),
            }
        })
}

/// Something already listens on this address (`host:port`).
pub fn port_in_use(addr: &str) -> bool {
    match std::net::TcpListener::bind(addr) {
        Ok(_) => false,
        Err(e) => e.kind() == std::io::ErrorKind::AddrInUse,
    }
}

pub fn restart(sup: Supervisor, bin: &Path, paths: &Paths) -> Result<()> {
    match sup {
        Supervisor::Systemd => {
            ensure_unit(bin, paths)?;
            systemctl(&["restart", UNIT]).map(|_| ())
        }
        Supervisor::Background => {
            stop_background(bin, paths)?;
            start(sup, bin, paths)
        }
    }
}

// ───────────── capabilities ─────────────

/// CAP_NET_ADMIN in the running process's effective set.
pub fn proc_has_net_admin(pid: u32) -> Option<bool> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let hex = s.lines().find_map(|l| l.strip_prefix("CapEff:"))?.trim();
    let v = u64::from_str_radix(hex, 16).ok()?;
    Some(v & (1 << 12) != 0)
}

/// File capabilities on the binary, from `getcap`.
pub fn file_has_net_admin(bin: &Path) -> Option<bool> {
    let out = Command::new("getcap").arg(bin).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).contains("cap_net_admin"))
}

pub fn setcap_command(bin: &Path) -> String {
    format!(
        "sudo setcap cap_net_admin,cap_net_bind_service+ep {}",
        bin.display()
    )
}

pub fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_quotes_paths() {
        let paths = Paths {
            config: "/c".into(),
            data: "/d d".into(),
            state: "/s".into(),
        };
        let u = unit_text(Path::new("/d d/core/mihomo"), &paths);
        assert!(
            u.contains(
                "ExecStart=\"/d d/core/mihomo\" -d \"/d d/run\" -f \"/d d/run/config.yaml\""
            ),
            "{u}"
        );
    }

    #[test]
    fn port_check() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        assert!(port_in_use(&addr));
        drop(l);
        assert!(!port_in_use(&addr));
    }

    #[test]
    fn install_dir_is_found() {
        assert!(install_dir().is_some());
    }
}
