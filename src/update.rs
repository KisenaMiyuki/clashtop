//! Updating clashtop itself: the whole install folder, clashtop and the
//! mihomo beside it, from clashtop's own GitHub releases.
//!
//! A release archive is `clashtop-vYY.M.MINOR-<arch>-linux.tar.gz` with one
//! folder of the same name inside, holding `clashtop`, `mihomo` and their
//! licenses. An update replaces the files of that archive that the install
//! folder already has (clashtop always), each by a rename, so a running
//! clashtop or mihomo keeps its old file until it restarts.
//!
//! Packaged builds turn this off: `cargo build --no-default-features`
//! leaves out the `self-update` feature, and the package manager updates
//! clashtop and mihomo instead.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sha2::{Digest, Sha256};

/// The GitHub repository releases come from.
pub const REPO: &str = "KisenaMiyuki/clashtop";

/// The running version, as in `Cargo.toml`.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The commit this build came from (7 hex digits), or empty for a build
/// made without git. Set by build.rs.
pub const COMMIT: &str = env!("CLASHTOP_COMMIT");

/// `26.12.0 (442e38e)`, or `26.12.0` without a commit. The version stays
/// the first word, since the updater reads `clashtop --version` that way.
pub fn long_version() -> String {
    if COMMIT.is_empty() {
        CURRENT.to_string()
    } else {
        format!("{CURRENT} ({COMMIT})")
    }
}

/// Whether this build updates itself.
pub fn enabled() -> bool {
    cfg!(feature = "self-update")
}

/// `YY.M.MINOR`, with or without a leading `v`.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let mut n = || it.next()?.parse::<u32>().ok();
    let v = (n()?, n()?, n()?);
    it.next().is_none().then_some(v)
}

/// The release is newer than `current`. CalVer compares as numbers, field
/// by field: 27.1.0 is newer than 26.12.3.
pub fn is_newer(tag: &str, current: &str) -> bool {
    match (parse_version(tag), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The platform part of the archive name (`x86_64-linux`), or None where
/// no release is built.
pub fn target() -> Option<String> {
    let (arch, os) = (std::env::consts::ARCH, std::env::consts::OS);
    (os == "linux" && matches!(arch, "x86_64" | "aarch64")).then(|| format!("{arch}-{os}"))
}

pub fn archive_name(tag: &str, target: &str) -> String {
    format!("clashtop-{tag}-{target}.tar.gz")
}

#[derive(Debug, Clone)]
pub struct Release {
    /// `v26.12.1`
    pub tag: String,
    pub asset: String,
    pub url: String,
    /// SHA-256 from GitHub's asset digest or the release's SHA256SUMS.
    pub sha256: Option<String>,
}

impl Release {
    pub fn is_newer(&self) -> bool {
        is_newer(&self.tag, CURRENT)
    }
}

/// What the message after an update says about TUN. The new mihomo file
/// has no file capabilities, so TUN can't work until they are granted again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapNote {
    /// Nothing to say: the core wasn't replaced, isn't the one in use, runs as root, or never had them.
    None,
    /// TUN was on: it is turned off (and saved off) before the core restarts, so nothing fails.
    TunOff,
    /// TUN was off but the old file had the capability: TUN will need it again.
    Grant,
}

impl CapNote {
    /// From what was true before the update.
    pub fn decide(core_replaced: bool, core_in_use: bool, tun: bool, had_caps: bool) -> CapNote {
        if !core_replaced || !core_in_use || crate::core::is_root() {
            CapNote::None
        } else if tun {
            CapNote::TunOff
        } else if had_caps {
            CapNote::Grant
        } else {
            CapNote::None
        }
    }

    const ALL: [CapNote; 3] = [CapNote::None, CapNote::TunOff, CapNote::Grant];
    const ARGS: [&'static str; 3] = ["none", "tun-off", "grant"];

    /// How the old clashtop passes it to the new one.
    pub fn arg(self) -> &'static str {
        Self::ARGS[self as usize]
    }

    pub fn from_arg(s: &str) -> CapNote {
        Self::ARGS
            .iter()
            .position(|a| *a == s)
            .map_or(CapNote::None, |i| Self::ALL[i])
    }
}

/// What an update replaced.
#[derive(Debug, Clone)]
pub struct Installed {
    pub from: String,
    /// The new version, without the `v`.
    pub to: String,
    /// The folder the files were replaced in.
    pub dir: PathBuf,
    /// The new mihomo's version, when the update replaced the bundled mihomo.
    pub core: Option<String>,
    /// Set by the caller, from what was true before the update.
    pub note: CapNote,
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("clashtop/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()?)
}

/// Looks up clashtop's latest release and the archive for this machine.
/// `mirror` is a URL prefix for downloads (`core.download_mirror`).
pub async fn latest(mirror: &str) -> Result<Release> {
    let target = target().ok_or_else(|| {
        anyhow!(
            "no clashtop release is built for {}-{}",
            std::env::consts::ARCH,
            std::env::consts::OS
        )
    })?;
    let client = http()?;
    let resp = client
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("can't reach api.github.com")?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("no release published yet");
    }
    let v: serde_json::Value = resp.error_for_status()?.json().await?;
    let tag = v["tag_name"]
        .as_str()
        .ok_or_else(|| anyhow!("release has no tag"))?
        .to_string();
    let name = archive_name(&tag, &target);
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
        if let Some(sums) = find("SHA256SUMS") {
            let url = sums["browser_download_url"].as_str().unwrap_or_default();
            if let Ok(r) = client.get(format!("{mirror}{url}")).send().await {
                let text = r.text().await.unwrap_or_default();
                sha256 = sum_for(&text, &name);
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

/// The hash for `name` in a sha256sum-style file.
fn sum_for(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (h, f) = l.split_once(char::is_whitespace)?;
        (f.trim().trim_start_matches('*').trim_start_matches("./") == name).then(|| h.to_string())
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Downloads the archive and checks its SHA-256.
pub async fn download(rel: &Release) -> Result<Vec<u8>> {
    let Some(want) = &rel.sha256 else {
        bail!(
            "release {} publishes no checksum for {}; not installing it",
            rel.tag,
            rel.asset
        );
    };
    let bytes = http()?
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
    Ok(bytes.to_vec())
}

/// The install folder, or why clashtop can't update it.
pub fn install_dir() -> Result<PathBuf> {
    if !enabled() {
        bail!("this build of clashtop is updated by its package manager");
    }
    crate::core::install_dir().ok_or_else(|| anyhow!("can't tell where clashtop is installed"))
}

/// A writable folder next to the install, on the same file system so the
/// new files can be renamed into place.
fn staging(dir: &Path) -> Result<PathBuf> {
    let stage = dir.join(format!(".clashtop-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    match std::fs::create_dir(&stage) {
        Ok(()) => Ok(stage),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            bail!("can't write to {} ({})", dir.display(), e.kind())
        }
        Err(e) => Err(e).with_context(|| format!("creating {}", stage.display())),
    }
}

/// Unpacks the files at the top of the archive's folder into `stage`.
/// Anything deeper, links and paths that leave the folder are skipped.
fn unpack(archive: &[u8], stage: &Path) -> Result<Vec<String>> {
    let gz = flate2::read::GzDecoder::new(archive);
    let mut tar = tar::Archive::new(gz);
    let mut names = Vec::new();
    for entry in tar.entries().context("reading the archive")? {
        let mut entry = entry.context("reading the archive")?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let parts: Vec<_> = path.components().collect();
        // <folder>/<file>
        let [
            std::path::Component::Normal(_),
            std::path::Component::Normal(file),
        ] = parts.as_slice()
        else {
            continue;
        };
        let Some(file) = file.to_str().map(str::to_string) else {
            continue;
        };
        entry
            .unpack(stage.join(&file))
            .with_context(|| format!("unpacking {file}"))?;
        names.push(file);
    }
    Ok(names)
}

fn clashtop_version(bin: &Path) -> Option<String> {
    let out = Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    version_word(&String::from_utf8_lossy(&out.stdout))
}

/// The version in `clashtop 26.12.0 (442e38e)`: the second word, which
/// is also what releases before the commit was added print.
fn version_word(out: &str) -> Option<String> {
    out.split_whitespace().nth(1).map(str::to_string)
}

/// Checks the unpacked files and moves them over the installed ones.
/// Every file is renamed aside first, so a failure part way puts the old
/// ones back. Returns what was replaced.
pub fn install(archive: &[u8], tag: &str, dir: &Path) -> Result<Installed> {
    let stage = staging(dir)?;
    let r = install_in(archive, tag, dir, &stage);
    let _ = std::fs::remove_dir_all(&stage);
    r
}

fn install_in(archive: &[u8], tag: &str, dir: &Path, stage: &Path) -> Result<Installed> {
    let names = unpack(archive, stage)?;
    let want = tag.trim_start_matches('v');
    // run both before touching the install: a build for the wrong CPU, or a
    // broken archive, fails here
    let new_clashtop = stage.join("clashtop");
    if !new_clashtop.is_file() {
        bail!("the archive has no clashtop");
    }
    match clashtop_version(&new_clashtop) {
        Some(v) if v == want => {}
        Some(v) => bail!("the archive's clashtop says it is {v}, not {want}"),
        None => bail!("the new clashtop doesn't run on this machine"),
    }
    let new_core = stage.join("mihomo");
    let core_version = if new_core.is_file() {
        Some(
            crate::core::binary_version(&new_core)
                .ok_or_else(|| anyhow!("the new mihomo doesn't run on this machine"))?,
        )
    } else {
        None
    };
    // what this install has: README or mihomo may have been left out when
    // clashtop was copied somewhere on its own, and stay left out
    let mut order: Vec<&String> = names
        .iter()
        .filter(|n| *n == "clashtop" || dir.join(n).is_file())
        .collect();
    // mihomo first and clashtop last: a failure part way leaves the running
    // clashtop whole, and it puts back whatever it had already replaced
    order.sort_by_key(|n| match n.as_str() {
        "mihomo" => 0,
        "clashtop" => 2,
        _ => 1,
    });
    let mut done: Vec<&String> = Vec::new();
    let mut fail = None;
    for n in &order {
        let dest = dir.join(n);
        let old = stage.join(format!("{n}.old"));
        let had = dest.exists();
        if had {
            if let Err(e) = std::fs::rename(&dest, &old) {
                fail = Some(anyhow!(e).context(format!("moving {} aside", dest.display())));
                break;
            }
        }
        if let Err(e) = std::fs::rename(stage.join(n), &dest) {
            if had {
                let _ = std::fs::rename(&old, &dest);
            }
            fail = Some(anyhow!(e).context(format!("replacing {}", dest.display())));
            break;
        }
        done.push(n);
    }
    if let Some(e) = fail {
        for n in done {
            let old = stage.join(format!("{n}.old"));
            if old.exists() {
                let _ = std::fs::rename(&old, dir.join(n));
            }
        }
        return Err(e);
    }
    let core = if order.iter().any(|n| *n == "mihomo") {
        core_version
    } else {
        None
    };
    Ok(Installed {
        from: CURRENT.to_string(),
        to: want.to_string(),
        dir: dir.to_path_buf(),
        core,
        note: CapNote::None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_read_with_or_without_commit() {
        assert_eq!(
            version_word("clashtop 26.12.0\n").as_deref(),
            Some("26.12.0")
        );
        assert_eq!(
            version_word("clashtop 26.12.1 (442e38e)\n").as_deref(),
            Some("26.12.1")
        );
        assert_eq!(
            version_word(&format!("clashtop {}", long_version())).as_deref(),
            Some(CURRENT)
        );
        assert_eq!(version_word(""), None);
    }

    #[test]
    fn calver_compares_as_numbers() {
        assert_eq!(parse_version("v26.12.0"), Some((26, 12, 0)));
        assert_eq!(parse_version("26.1.10"), Some((26, 1, 10)));
        assert_eq!(parse_version("26.1"), None);
        assert_eq!(parse_version("26.1.0.1"), None);
        assert!(is_newer("v26.12.1", "26.12.0"));
        assert!(is_newer("v27.1.0", "26.12.9"));
        assert!(is_newer("v26.10.0", "26.9.3"));
        assert!(!is_newer("v26.12.0", "26.12.0"));
        assert!(!is_newer("v26.11.4", "26.12.0"));
        assert!(!is_newer("nightly", "26.12.0"));
    }

    #[test]
    fn sums_file() {
        let t = "abc  clashtop-v26.12.1-x86_64-linux.tar.gz\ndef *clashtop-v26.12.1-aarch64-linux.tar.gz\n";
        assert_eq!(
            sum_for(t, "clashtop-v26.12.1-aarch64-linux.tar.gz").as_deref(),
            Some("def")
        );
        assert_eq!(sum_for(t, "other"), None);
    }

    fn archive(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, data, mode) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(*mode);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    fn script(version_line: &str) -> Vec<u8> {
        format!("#!/bin/sh\necho '{version_line}'\n").into_bytes()
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("clashtop-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn cap_note_round_trips() {
        for n in [CapNote::None, CapNote::TunOff, CapNote::Grant] {
            assert_eq!(CapNote::from_arg(n.arg()), n);
        }
        if !crate::core::is_root() {
            assert_eq!(CapNote::decide(true, true, true, false), CapNote::TunOff);
            assert_eq!(CapNote::decide(true, true, false, true), CapNote::Grant);
            assert_eq!(CapNote::decide(true, true, false, false), CapNote::None);
        }
        assert_eq!(CapNote::decide(false, true, true, true), CapNote::None);
        assert_eq!(CapNote::decide(true, false, true, true), CapNote::None);
    }

    // one test, so no other test thread forks while a script is still open for writing
    #[test]
    fn replaces_only_installed_files() {
        let dir = tmpdir("update");
        std::fs::write(dir.join("clashtop"), "old").unwrap();
        std::fs::write(dir.join("mihomo"), "old core").unwrap();
        std::fs::write(dir.join("unrelated"), "keep").unwrap();
        let new_ct = script("clashtop 26.12.1");
        let new_core = script("Mihomo Meta v1.19.40 linux amd64");
        let a = archive(&[
            ("clashtop-v26.12.1-x86_64-linux/clashtop", &new_ct, 0o755),
            ("clashtop-v26.12.1-x86_64-linux/mihomo", &new_core, 0o755),
            ("clashtop-v26.12.1-x86_64-linux/README.md", b"readme", 0o644),
            ("clashtop-v26.12.1-x86_64-linux/sub/deep", b"no", 0o644),
        ]);
        let i = install(&a, "v26.12.1", &dir).unwrap();
        assert_eq!(i.to, "26.12.1");
        assert_eq!(i.core.as_deref(), Some("v1.19.40"));
        assert_eq!(std::fs::read(dir.join("clashtop")).unwrap(), new_ct);
        assert_eq!(std::fs::read(dir.join("mihomo")).unwrap(), new_core);
        // not installed before, so not added
        assert!(!dir.join("README.md").exists());
        assert!(!dir.join("deep").exists() && !dir.join("sub").exists());
        assert_eq!(std::fs::read(dir.join("unrelated")).unwrap(), b"keep");
        // the staging folder is gone
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 3, "{left:?}");

        // an archive whose clashtop isn't the release's version changes nothing
        let a = archive(&[(
            "clashtop-v26.12.2-x86_64-linux/clashtop",
            &script("clashtop 26.12.0"),
            0o755,
        )]);
        let e = install(&a, "v26.12.2", &dir).unwrap_err();
        assert!(e.to_string().contains("not 26.12.2"), "{e}");
        assert_eq!(std::fs::read(dir.join("clashtop")).unwrap(), new_ct);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
