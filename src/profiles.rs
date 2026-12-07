//! Subscriptions: the list of profiles, downloading them, and their usage.
//!
//! The list lives in `~/.local/share/clashtop/profiles.json` (it holds
//! subscription URLs, so it is private to the user); each downloaded config
//! in `profiles/<name>.yaml` next to it.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Profile {
    pub name: String,
    pub url: String,
    /// Hours between automatic updates; the provider's `profile-update-interval` if it sends one.
    #[serde(default = "default_interval")]
    pub interval_hours: u32,
    #[serde(default)]
    pub updated: Option<i64>,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub expire: Option<i64>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub proxies: usize,
    #[serde(default)]
    pub groups: usize,
}

fn default_interval() -> u32 {
    24
}

impl Profile {
    pub fn used(&self) -> u64 {
        self.upload + self.download
    }

    pub fn due(&self, now: i64) -> bool {
        self.interval_hours > 0
            && self
                .updated
                .is_none_or(|u| now - u >= self.interval_hours as i64 * 3600)
    }

    /// The URL with its secret part hidden, for display.
    pub fn url_masked(&self) -> String {
        match self.url.find('?') {
            Some(i) => format!("{}?••••••••", &self.url[..i]),
            None => {
                let cut = self
                    .url
                    .len()
                    .min(self.url.rfind('/').map(|i| i + 1).unwrap_or(self.url.len()));
                format!("{}••••••••", &self.url[..cut])
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Index {
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

impl Index {
    pub fn path(paths: &Paths) -> std::path::PathBuf {
        paths.data.join("profiles.json")
    }

    pub fn load(paths: &Paths) -> Index {
        std::fs::read_to_string(Self::path(paths))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        crate::paths::write_private(&Self::path(paths), text.as_bytes())?;
        Ok(())
    }

    pub fn active(&self) -> Option<&Profile> {
        let a = self.active.as_ref()?;
        self.profiles.iter().find(|p| &p.name == a)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.name == name)
    }

    /// A file-safe name not used yet.
    pub fn unique_name(&self, base: &str) -> String {
        let clean: String = base
            .chars()
            .map(|c| {
                if c == '/' || c == '\\' || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim_matches(|c: char| c == '.' || c.is_whitespace())
            .chars()
            .take(40)
            .collect();
        let clean = if clean.is_empty() {
            "profile".to_string()
        } else {
            clean
        };
        if !self.profiles.iter().any(|p| p.name == clean) {
            return clean;
        }
        (2..)
            .map(|n| format!("{clean}-{n}"))
            .find(|n| !self.profiles.iter().any(|p| &p.name == n))
            .unwrap_or(clean)
    }
}

/// What a download brought back.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub body: String,
    pub suggested_name: Option<String>,
    pub interval_hours: Option<u32>,
    pub usage: Option<(u64, u64, u64, Option<i64>)>,
    pub proxies: usize,
    pub groups: usize,
}

/// `upload=1; download=2; total=3; expire=4`.
pub fn parse_userinfo(s: &str) -> (u64, u64, u64, Option<i64>) {
    let mut r = (0u64, 0u64, 0u64, None);
    for part in s.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "upload" => r.0 = v.parse::<f64>().unwrap_or(0.0) as u64,
            "download" => r.1 = v.parse::<f64>().unwrap_or(0.0) as u64,
            "total" => r.2 = v.parse::<f64>().unwrap_or(0.0) as u64,
            "expire" => r.3 = v.parse::<f64>().ok().map(|x| x as i64).filter(|x| *x > 0),
            _ => {}
        }
    }
    r
}

fn filename_from_disposition(h: &str) -> Option<String> {
    // filename*=UTF-8''name.yaml wins over filename="name.yaml"
    if let Some(i) = h.find("filename*=") {
        let v = h[i + 10..].split(';').next()?.trim();
        let v = v.rsplit("''").next()?;
        return Some(percent_decode(v));
    }
    let i = h.find("filename=")?;
    Some(
        h[i + 9..]
            .split(';')
            .next()?
            .trim()
            .trim_matches('"')
            .to_string(),
    )
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn strip_ext(s: &str) -> String {
    s.trim_end_matches(".yaml")
        .trim_end_matches(".yml")
        .to_string()
}

/// Counts proxies and groups; fails when the body isn't a mihomo config.
pub fn inspect(body: &str) -> Result<(usize, usize)> {
    let v: serde_yaml::Value = serde_yaml::from_str(body).map_err(|_| {
        anyhow!("not a Clash/mihomo YAML config (the provider may want another user agent)")
    })?;
    let map = v
        .as_mapping()
        .ok_or_else(|| anyhow!("not a Clash/mihomo YAML config"))?;
    let count = |k: &str| {
        map.get(k)
            .and_then(|x| x.as_sequence())
            .map(|s| s.len())
            .unwrap_or(0)
    };
    let providers = map
        .get("proxy-providers")
        .and_then(|x| x.as_mapping())
        .map(|m| m.len())
        .unwrap_or(0);
    if count("proxies") == 0 && providers == 0 {
        bail!("the config has no proxies or proxy-providers");
    }
    Ok((count("proxies"), count("proxy-groups")))
}

pub async fn fetch(url: &str, user_agent: &str) -> Result<Fetched> {
    let client = reqwest::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()?;
    let resp = client
        .get(url)
        .send()
        .await
        .context("can't reach the subscription server")?;
    let status = resp.status();
    if !status.is_success() {
        bail!("HTTP {}", status.as_u16());
    }
    let h = resp.headers().clone();
    let header = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let body = resp.text().await?;
    let (proxies, groups) = inspect(&body)?;
    let title = header("profile-title").map(|t| match t.strip_prefix("base64:") {
        Some(b) => decode_b64(b).unwrap_or(t.clone()),
        None => t,
    });
    let suggested_name = header("content-disposition")
        .and_then(|d| filename_from_disposition(&d))
        .or(title)
        .map(|n| strip_ext(&n))
        .or_else(|| {
            url.split("://")
                .nth(1)
                .and_then(|r| r.split(['/', ':', '?']).next())
                .map(str::to_string)
        });
    Ok(Fetched {
        body,
        suggested_name,
        interval_hours: header("profile-update-interval").and_then(|v| v.trim().parse().ok()),
        usage: header("subscription-userinfo").map(|u| parse_userinfo(&u)),
        proxies,
        groups,
    })
}

fn decode_b64(s: &str) -> Option<String> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.trim().bytes() {
        if c == b'=' {
            break;
        }
        let v = T.iter().position(|&x| x == c).or(match c {
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        })? as u32;
        buf = buf << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    String::from_utf8(out).ok()
}

/// Stores a download for a profile and records its usage.
pub fn store(paths: &Paths, p: &mut Profile, f: &Fetched) -> Result<()> {
    crate::paths::write_private(&paths.subscription(&p.name), f.body.as_bytes())?;
    p.updated = Some(crate::time::now_secs());
    p.error = None;
    p.proxies = f.proxies;
    p.groups = f.groups;
    if let Some(i) = f.interval_hours {
        p.interval_hours = i;
    }
    if let Some((u, d, t, e)) = f.usage {
        p.upload = u;
        p.download = d;
        p.total = t;
        p.expire = e;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn userinfo_and_names() {
        assert_eq!(
            parse_userinfo("upload=10; download=20; total=1000; expire=1795831200"),
            (10, 20, 1000, Some(1795831200))
        );
        assert_eq!(
            filename_from_disposition("attachment; filename*=UTF-8''nebula%20main.yaml").as_deref(),
            Some("nebula main.yaml")
        );
        assert_eq!(
            filename_from_disposition("attachment; filename=\"x.yaml\"").as_deref(),
            Some("x.yaml")
        );
        assert_eq!(decode_b64("5L2g5aW9").as_deref(), Some("你好"));
        let idx = Index {
            active: None,
            profiles: vec![Profile {
                name: "a".into(),
                ..Default::default()
            }],
        };
        assert_eq!(idx.unique_name("a"), "a-2");
        assert_eq!(idx.unique_name("x/y"), "x-y");
    }

    #[test]
    fn inspects_configs() {
        assert_eq!(
            inspect("proxies:\n  - {name: a, type: ss}\nproxy-groups: []\n").unwrap(),
            (1, 0)
        );
        assert!(inspect("dm1lc3M6Ly8=").is_err());
    }
}
