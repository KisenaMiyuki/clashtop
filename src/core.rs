//! The mihomo core: finding it, running it and keeping it updated.
//!
//! mihomo is a separate file, never embedded: clashtop downloads it from
//! mihomo's own GitHub releases (or uses one the user already has), runs it
//! as a systemd user service when a user manager is available, and otherwise
//! as a detached background process with a pid file. Either way the core
//! outlives the TUI.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sha2::{Digest, Sha256};

use crate::paths::Paths;

pub const UNIT: &str = "clashtop-mihomo.service";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Downloaded and kept updated by clashtop.
    Managed,
    /// Set with `core.path` or found on PATH; never updated by clashtop.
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

/// Where the core binary is: `core.path`, then the managed copy, then PATH.
pub fn locate(paths: &Paths, core_path: Option<&Path>) -> Option<Binary> {
    if let Some(p) = core_path {
        return p.exists().then(|| Binary {
            path: p.to_path_buf(),
            source: Source::External,
        });
    }
    let managed = paths.managed_core();
    if managed.exists() {
        return Some(Binary {
            path: managed,
            source: Source::Managed,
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
    same_file(&exe, bin).then_some(pid)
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

// ───────────── download ─────────────

/// The release file name part for this CPU, as mihomo's build matrix names it.
pub fn asset_arch() -> Result<String> {
    match std::env::consts::ARCH {
        "x86_64" => {
            let flags = std::fs::read_to_string("/proc/cpuinfo")
                .unwrap_or_default()
                .lines()
                .find(|l| l.starts_with("flags"))
                .unwrap_or("")
                .to_string();
            let has = |f: &str| flags.split_whitespace().any(|x| x == f);
            let v2 = ["sse4_2", "popcnt", "ssse3", "cx16"].iter().all(|f| has(f));
            let v3 = v2 && ["avx2", "bmi2", "fma", "movbe"].iter().all(|f| has(f));
            Ok(if v3 {
                "amd64-v3"
            } else if v2 {
                "amd64-v2"
            } else {
                "amd64-v1"
            }
            .into())
        }
        "aarch64" => Ok("arm64".into()),
        "arm" => Ok("armv7".into()),
        "riscv64" => Ok("riscv64".into()),
        "loongarch64" => Ok("loong64-abi2".into()),
        a => bail!("no mihomo release for {a}; install one yourself and set core.path"),
    }
}

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub asset: String,
    pub url: String,
    /// SHA-256 from GitHub's asset digest or the release's checksums.txt.
    pub sha256: Option<String>,
}

fn http(user_agent: &str) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()?)
}

/// Looks up the latest release and the file for this machine.
pub async fn latest_release(mirror: &str) -> Result<Release> {
    let client = http("clashtop")?;
    let v: serde_json::Value = client
        .get("https://api.github.com/repos/MetaCubeX/mihomo/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("can't reach api.github.com")?
        .error_for_status()?
        .json()
        .await?;
    let tag = v["tag_name"]
        .as_str()
        .ok_or_else(|| anyhow!("release has no tag"))?
        .to_string();
    let name = format!("mihomo-linux-{}-{tag}.gz", asset_arch()?);
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let find = |n: &str| {
        assets
            .iter()
            .find(|a| a["name"].as_str() == Some(n))
            .cloned()
    };
    let asset = find(&name).ok_or_else(|| anyhow!("{name} is not in release {tag}"))?;
    let gh_url = asset["browser_download_url"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let mut sha256 = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_string);
    if sha256.is_none() {
        if let Some(sums) = find("checksums.txt") {
            let url = sums["browser_download_url"].as_str().unwrap_or_default();
            if let Ok(r) = client.get(url).send().await {
                let text = r.text().await.unwrap_or_default();
                sha256 = text.lines().find_map(|l| {
                    let (h, f) = l.split_once(char::is_whitespace)?;
                    (f.trim().trim_start_matches("./").trim_start_matches('*') == name)
                        .then(|| h.to_string())
                });
            }
        }
    }
    Ok(Release {
        tag,
        asset: name,
        url: format!("{mirror}{gh_url}"),
        sha256,
    })
}

/// Downloads, verifies and installs a release as the managed core.
pub async fn download_and_install(rel: &Release, paths: &Paths) -> Result<String> {
    let Some(want) = &rel.sha256 else {
        bail!(
            "release {} publishes no checksum for {}; download it yourself and run `clashtop core install <file>`",
            rel.tag,
            rel.asset
        );
    };
    let bytes = http("clashtop")?
        .get(&rel.url)
        .send()
        .await
        .with_context(|| format!("downloading {}", rel.url))?
        .error_for_status()?
        .bytes()
        .await?;
    let got = hex(&Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(want) {
        bail!(
            "checksum mismatch for {}: expected {want}, got {got}",
            rel.asset
        );
    }
    let paths = paths.clone();
    tokio::task::spawn_blocking(move || install_bytes(&bytes, &paths)).await?
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_file(p: &Path) -> Result<String> {
    Ok(hex(&Sha256::digest(std::fs::read(p)?)))
}

/// Installs a release file (`.gz` or a plain binary) as the managed core.
/// Returns the installed version.
pub fn install_bytes(data: &[u8], paths: &Paths) -> Result<String> {
    let bin = if data.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(data)
            .read_to_end(&mut out)
            .context("unpacking")?;
        out
    } else {
        data.to_vec()
    };
    if !bin.starts_with(b"\x7fELF") {
        bail!("not a Linux executable (expected a mihomo-linux-*.gz release file)");
    }
    let dest = paths.managed_core();
    let tmp = dest.with_extension("new");
    std::fs::create_dir_all(dest.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(&tmp, &bin)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    let version = binary_version(&tmp).ok_or_else(|| {
        let _ = std::fs::remove_file(&tmp);
        anyhow!("the file doesn't run as mihomo on this machine (wrong CPU build?)")
    })?;
    std::fs::rename(&tmp, &dest)?;
    Ok(version)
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
    fn arch_name() {
        assert!(asset_arch().is_ok());
    }
}
