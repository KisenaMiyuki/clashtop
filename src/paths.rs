//! Where clashtop keeps its files (XDG base directories).
//!
//! `CLASHTOP_HOME` puts everything under one folder instead, which tests and
//! portable setups use.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    /// `~/.config/clashtop`: settings.toml, profiles.toml, overrides/, rules/, themes/, proxy.env
    pub config: PathBuf,
    /// `~/.local/share/clashtop`: profiles/, run/
    pub data: PathBuf,
    /// `~/.local/state/clashtop`: mihomo.pid, mihomo.log
    pub state: PathBuf,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if Path::new(&v).is_absolute() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

impl Paths {
    pub fn detect() -> Self {
        if let Some(root) = std::env::var_os("CLASHTOP_HOME") {
            let root = PathBuf::from(root);
            return Paths {
                config: root.join("config"),
                data: root.join("data"),
                state: root.join("state"),
            };
        }
        Paths {
            config: xdg("XDG_CONFIG_HOME", ".config").join("clashtop"),
            data: xdg("XDG_DATA_HOME", ".local/share").join("clashtop"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("clashtop"),
        }
    }

    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.toml")
    }
    pub fn overrides(&self, profile: &str) -> PathBuf {
        self.config
            .join("overrides")
            .join(format!("{profile}.yaml"))
    }
    pub fn custom_rules(&self, profile: &str) -> PathBuf {
        self.config.join("rules").join(format!("{profile}.yaml"))
    }
    pub fn proxy_env(&self) -> PathBuf {
        self.config.join("proxy.env")
    }
    pub fn subscription(&self, profile: &str) -> PathBuf {
        self.data.join("profiles").join(format!("{profile}.yaml"))
    }
    /// mihomo's home directory (`-d`): cache.db, geodata and the generated config.
    pub fn run_dir(&self) -> PathBuf {
        self.data.join("run")
    }
    pub fn run_config(&self) -> PathBuf {
        self.run_dir().join("config.yaml")
    }
    /// Where clashtop kept the core it downloaded, before mihomo shipped
    /// beside clashtop. Only used to recognise a core started from there.
    pub fn legacy_core(&self) -> PathBuf {
        self.data.join("core").join("mihomo")
    }
    pub fn pid_file(&self) -> PathBuf {
        self.state.join("mihomo.pid")
    }
    pub fn core_log(&self) -> PathBuf {
        self.state.join("mihomo.log")
    }

    /// `~` instead of the home directory, for display.
    pub fn pretty(p: &Path) -> String {
        let h = home();
        match p.strip_prefix(&h) {
            Ok(rest) if h != Path::new("/") => format!("~/{}", rest.display()),
            _ => p.display().to_string(),
        }
    }
}

/// Writes through a temporary file and a rename, keeping the old file's
/// permissions, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(contents)?;
        f.sync_all()?;
    }
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path)
}

/// Like [`write_atomic`] but readable only by the owner (secrets, tokens).
pub fn write_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let existed = path.exists();
    write_atomic(path, contents)?;
    if !existed {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
