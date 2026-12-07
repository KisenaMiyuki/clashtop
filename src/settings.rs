//! settings.toml: read with a format-preserving parser, written one value at a
//! time so the user's comments, order and key style survive every change.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use toml_edit::{DocumentMut, Item, Table, Value};

/// How the value of a setting is entered in the settings window.
#[derive(Debug, Clone, Copy)]
pub enum DefKind {
    /// `◀ value ▶`: the TOML literal of each preset and its label (a message id).
    Choice(&'static [(&'static str, &'static str)]),
    /// Typed in; checked by [`TextKind`].
    Text(TextKind),
    /// A button that runs something; not stored.
    Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    HostPort,
    Port,
    Ip,
    List,
    Text,
    Password,
}

#[derive(Debug, Clone, Copy)]
pub struct Def {
    pub key: &'static str,
    pub cat: usize,
    /// Message id of the display name.
    pub name: &'static str,
    /// Message id of the description.
    pub desc: &'static str,
    pub kind: DefKind,
    /// TOML literal of the default.
    pub default: &'static str,
}

pub const CATEGORIES: [&str; 5] = [
    "general",
    "dashboard",
    "connection",
    "proxies",
    "appearance",
];

pub const DELAY_URLS: [(&str, &str); 3] = [
    (
        "https://www.gstatic.com/generate_204",
        "gstatic generate_204",
    ),
    (
        "https://cp.cloudflare.com/generate_204",
        "cloudflare generate_204",
    ),
    ("http://captive.apple.com", "captive.apple.com"),
];

pub const LANGUAGES: [(&str, &str); 6] = [
    ("en", "English"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
    ("lzh", "文言"),
    ("zh-x-meow", "喵喵中文"),
    ("ja", "日本語"),
];

/// Labels starting with `=` are shown as written; others are message ids.
pub const DEFS: &[Def] = &[
    Def {
        key: "refresh",
        cat: 0,
        name: "refresh-rate",
        desc: "setting-desc-refresh",
        default: "\"1s\"",
        kind: DefKind::Choice(&[
            ("\"1s\"", "=1s"),
            ("\"1.5s\"", "=1.5s"),
            ("\"2s\"", "=2s"),
            ("\"2.5s\"", "=2.5s"),
            ("\"3s\"", "=3s"),
        ]),
    },
    Def {
        key: "clock",
        cat: 0,
        name: "clock",
        desc: "setting-desc-clock",
        default: "\"24h\"",
        kind: DefKind::Choice(&[("\"24h\"", "=24h"), ("\"12h\"", "=12h"), ("\"off\"", "off")]),
    },
    Def {
        key: "core.upgrade",
        cat: 0,
        name: "mihomo-core",
        desc: "setting-desc-core-upgrade",
        default: "",
        kind: DefKind::Action,
    },
    Def {
        key: "confirm_close_all",
        cat: 0,
        name: "confirm-close-all",
        desc: "setting-desc-confirm-close-all",
        default: "true",
        kind: DefKind::Choice(&[("true", "on"), ("false", "off")]),
    },
    Def {
        key: "traffic.scale",
        cat: 1,
        name: "traffic-scale",
        desc: "setting-desc-traffic-scale",
        default: "\"separate\"",
        kind: DefKind::Choice(&[("\"separate\"", "separate"), ("\"shared\"", "shared")]),
    },
    Def {
        key: "controller.address",
        cat: 2,
        name: "controller-address",
        desc: "setting-desc-controller-address",
        default: "\"127.0.0.1:9090\"",
        kind: DefKind::Text(TextKind::HostPort),
    },
    Def {
        key: "controller.secret",
        cat: 2,
        name: "controller-secret",
        desc: "setting-desc-controller-secret",
        default: "\"\"",
        kind: DefKind::Text(TextKind::Password),
    },
    Def {
        key: "proxy.port",
        cat: 2,
        name: "mixed-port",
        desc: "setting-desc-proxy-port",
        default: "7890",
        kind: DefKind::Text(TextKind::Port),
    },
    Def {
        key: "proxy.bind",
        cat: 2,
        name: "bind-address",
        desc: "setting-desc-proxy-bind",
        default: "\"127.0.0.1\"",
        kind: DefKind::Text(TextKind::Ip),
    },
    Def {
        key: "env.no_proxy",
        cat: 2,
        name: "no-proxy-hosts",
        desc: "setting-desc-env-no-proxy",
        default: "[\"localhost\", \"127.0.0.1\", \"::1\"]",
        kind: DefKind::Text(TextKind::List),
    },
    Def {
        key: "delay.url",
        cat: 3,
        name: "delay-test-url",
        desc: "setting-desc-delay-url",
        default: "\"https://www.gstatic.com/generate_204\"",
        kind: DefKind::Choice(&[
            ("\"https://www.gstatic.com/generate_204\"", "=gstatic"),
            ("\"https://cp.cloudflare.com/generate_204\"", "=cloudflare"),
            ("\"http://captive.apple.com\"", "=apple"),
        ]),
    },
    Def {
        key: "delay.timeout",
        cat: 3,
        name: "delay-timeout",
        desc: "setting-desc-delay-timeout",
        default: "5000",
        kind: DefKind::Choice(&[
            ("2000", "=2000 ms"),
            ("3000", "=3000 ms"),
            ("5000", "=5000 ms"),
        ]),
    },
    Def {
        key: "nodes.sort",
        cat: 3,
        name: "node-order",
        desc: "setting-desc-nodes-sort",
        default: "\"subscription\"",
        kind: DefKind::Choice(&[
            ("\"subscription\"", "subscription-order"),
            ("\"delay\"", "delay"),
            ("\"name\"", "name"),
        ]),
    },
    Def {
        key: "subscription.user_agent",
        cat: 3,
        name: "subscription-agent",
        desc: "setting-desc-subscription-user-agent",
        default: "\"clash.meta\"",
        kind: DefKind::Text(TextKind::Text),
    },
    Def {
        key: "theme",
        cat: 4,
        name: "theme",
        desc: "setting-desc-theme",
        default: "\"default\"",
        kind: DefKind::Choice(&[
            ("\"default\"", "=default"),
            ("\"gruvbox-dark\"", "=gruvbox-dark"),
            ("\"nord\"", "=nord"),
            ("\"tokyo-night\"", "=tokyo-night"),
            ("\"daylight\"", "=daylight"),
        ]),
    },
    Def {
        key: "colors",
        cat: 4,
        name: "colors",
        desc: "setting-desc-colors",
        default: "\"auto\"",
        kind: DefKind::Choice(&[
            ("\"auto\"", "auto"),
            ("\"truecolor\"", "=truecolor"),
            ("\"256\"", "=256"),
        ]),
    },
    Def {
        key: "language",
        cat: 4,
        name: "language",
        desc: "setting-desc-language",
        default: "\"en\"",
        kind: DefKind::Choice(&[
            ("\"en\"", "=English"),
            ("\"zh-Hans\"", "=简体中文"),
            ("\"zh-Hant\"", "=繁體中文"),
            ("\"lzh\"", "=文言"),
            ("\"zh-x-meow\"", "=喵喵中文"),
            ("\"ja\"", "=日本語"),
        ]),
    },
];

/// Keys clashtop reads that are not in the window: changed by keys (`m`, `T`)
/// or edited in the file.
const HIDDEN_KEYS: &[(&str, &str)] = &[
    ("mode", "\"rule\""),
    ("tun", "false"),
    ("core.path", "\"\""),
    ("core.download_mirror", "\"\""),
    ("platform", "\"auto\""),
    ("settings.view", "\"options\""),
];

pub fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    H24,
    H12,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeSort {
    Subscription,
    Delay,
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    True,
    Ansi256,
}

/// The effective values, defaults filled in.
#[derive(Debug, Clone)]
pub struct Values {
    pub refresh_ms: u64,
    pub clock: Clock,
    pub confirm_close_all: bool,
    pub traffic_shared: bool,
    pub delay_url: String,
    pub delay_timeout: u64,
    pub nodes_sort: NodeSort,
    pub theme: String,
    pub colors: ColorMode,
    pub language: String,
    pub controller: String,
    pub secret: String,
    pub port: u16,
    pub bind: String,
    pub no_proxy: Vec<String>,
    pub user_agent: String,
    pub mode: String,
    pub tun: bool,
    pub core_path: Option<PathBuf>,
    pub mirror: String,
    pub platform: String,
}

pub struct Settings {
    pub path: PathBuf,
    doc: DocumentMut,
    /// File text as last read, to notice outside edits before writing.
    loaded_text: Option<String>,
    /// Set when the file doesn't parse: clashtop keeps the last good values and never writes.
    pub broken: Option<String>,
    /// Keys whose value is invalid, with what was expected; the default applies.
    pub problems: Vec<(String, String)>,
    pub v: Values,
}

fn lit(s: &str) -> Value {
    s.parse::<Value>().unwrap_or_else(|_| Value::from(""))
}

/// Looks a dotted key up however it was written: `[a] b = 1`, `a.b = 1` or `a = { b = 1 }`.
fn lookup<'a>(doc: &'a DocumentMut, key: &str) -> Option<&'a Item> {
    let mut item = doc.as_item();
    for part in key.split('.') {
        item = item.get(part)?;
    }
    Some(item)
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let mut s = Settings {
            path: path.to_path_buf(),
            doc: DocumentMut::new(),
            loaded_text: None,
            broken: None,
            problems: vec![],
            v: Values::defaults(),
        };
        s.reload();
        s
    }

    /// Re-reads the file. On a syntax error the previous values stay in use.
    pub fn reload(&mut self) {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => match text.parse::<DocumentMut>() {
                Ok(doc) => {
                    self.doc = doc;
                    self.broken = None;
                    self.loaded_text = Some(text);
                }
                Err(e) => {
                    self.broken = Some(e.to_string().lines().next().unwrap_or("").to_string());
                    self.loaded_text = Some(text);
                    return;
                }
            },
            Err(_) => {
                self.doc = DocumentMut::new();
                self.broken = None;
                self.loaded_text = None;
            }
        }
        self.derive();
    }

    /// Current TOML literal of a key: the file's value if valid, else the default.
    pub fn literal(&self, key: &str) -> String {
        if let Some(v) = lookup(&self.doc, key).and_then(Item::as_value) {
            let mut v = v.clone();
            v.decor_mut().clear();
            let s = v.to_string();
            if self.problems.iter().all(|(k, _)| k != key) {
                return s;
            }
        }
        default_literal(key).to_string()
    }

    pub fn is_default(&self, key: &str) -> bool {
        lit(&self.literal(key)).to_string() == lit(default_literal(key)).to_string()
    }

    pub fn in_file(&self, key: &str) -> bool {
        lookup(&self.doc, key).is_some()
    }

    fn derive(&mut self) {
        self.problems.clear();
        let d = Values::defaults();
        let mut problems = vec![];
        let mut check = |key: &str, ok: bool, expected: &str| {
            if !ok && lookup(&self.doc, key).is_some() {
                problems.push((key.to_string(), expected.to_string()));
            }
        };
        let s =
            |doc: &DocumentMut, k: &str| lookup(doc, k).and_then(Item::as_str).map(str::to_string);
        let i = |doc: &DocumentMut, k: &str| lookup(doc, k).and_then(Item::as_integer);
        let b = |doc: &DocumentMut, k: &str| lookup(doc, k).and_then(Item::as_bool);
        let doc = &self.doc;

        let refresh = s(doc, "refresh").and_then(|r| parse_refresh(&r));
        check("refresh", refresh.is_some(), "\"1s\" to \"3s\"");
        let clock = match s(doc, "clock").as_deref() {
            Some("24h") => Some(Clock::H24),
            Some("12h") => Some(Clock::H12),
            Some("off") => Some(Clock::Off),
            _ => None,
        };
        check("clock", clock.is_some(), "\"24h\", \"12h\" or \"off\"");
        let cca = b(doc, "confirm_close_all");
        check("confirm_close_all", cca.is_some(), "true or false");
        let scale = s(doc, "traffic.scale").filter(|v| v == "separate" || v == "shared");
        check(
            "traffic.scale",
            scale.is_some(),
            "\"separate\" or \"shared\"",
        );
        let url =
            s(doc, "delay.url").filter(|u| u.starts_with("http://") || u.starts_with("https://"));
        check("delay.url", url.is_some(), "an http(s) URL");
        let timeout = i(doc, "delay.timeout").filter(|t| (100..=60000).contains(t));
        check(
            "delay.timeout",
            timeout.is_some(),
            "milliseconds, 100 to 60000",
        );
        let sort = match s(doc, "nodes.sort").as_deref() {
            Some("subscription") => Some(NodeSort::Subscription),
            Some("delay") => Some(NodeSort::Delay),
            Some("name") => Some(NodeSort::Name),
            _ => None,
        };
        check(
            "nodes.sort",
            sort.is_some(),
            "\"subscription\", \"delay\" or \"name\"",
        );
        let theme = s(doc, "theme");
        check("theme", theme.is_some(), "a theme name");
        let colors = match s(doc, "colors").as_deref() {
            Some("auto") => Some(ColorMode::Auto),
            Some("truecolor") => Some(ColorMode::True),
            Some("256") => Some(ColorMode::Ansi256),
            _ => None,
        };
        check(
            "colors",
            colors.is_some(),
            "\"auto\", \"truecolor\" or \"256\"",
        );
        let lang = s(doc, "language").filter(|l| LANGUAGES.iter().any(|(c, _)| c == l));
        check(
            "language",
            lang.is_some(),
            "en, zh-Hans, zh-Hant, lzh, zh-x-meow or ja",
        );
        let ctrl = s(doc, "controller.address").filter(|a| validate(TextKind::HostPort, a).is_ok());
        check("controller.address", ctrl.is_some(), "host:port");
        let secret = s(doc, "controller.secret");
        check("controller.secret", secret.is_some(), "text");
        let port = i(doc, "proxy.port")
            .filter(|p| (1..=65535).contains(p))
            .map(|p| p as u16);
        check("proxy.port", port.is_some(), "1 to 65535");
        let bind = s(doc, "proxy.bind").filter(|a| validate(TextKind::Ip, a).is_ok());
        check("proxy.bind", bind.is_some(), "an IPv4 or IPv6 address");
        let no_proxy = lookup(doc, "env.no_proxy")
            .and_then(Item::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            });
        check("env.no_proxy", no_proxy.is_some(), "a list of hosts");
        let ua =
            s(doc, "subscription.user_agent").filter(|u| !u.is_empty() && u.chars().count() <= 64);
        check(
            "subscription.user_agent",
            ua.is_some(),
            "text, up to 64 characters",
        );
        let mode = s(doc, "mode").filter(|m| ["rule", "global", "direct"].contains(&m.as_str()));
        check("mode", mode.is_some(), "\"rule\", \"global\" or \"direct\"");
        let tun = b(doc, "tun");
        check("tun", tun.is_some(), "true or false");
        let core_path = s(doc, "core.path")
            .filter(|p| !p.is_empty())
            .map(|p| expand_home(&p));
        let mirror = s(doc, "core.download_mirror").unwrap_or_default();
        let platform = s(doc, "platform")
            .filter(|p| ["auto", "wsl", "desktop", "server"].contains(&p.as_str()));
        check(
            "platform",
            platform.is_some(),
            "\"auto\", \"wsl\", \"desktop\" or \"server\"",
        );

        self.v = Values {
            refresh_ms: refresh.unwrap_or(d.refresh_ms),
            clock: clock.unwrap_or(d.clock),
            confirm_close_all: cca.unwrap_or(d.confirm_close_all),
            traffic_shared: scale.map(|s| s == "shared").unwrap_or(d.traffic_shared),
            delay_url: url.unwrap_or(d.delay_url),
            delay_timeout: timeout.map(|t| t as u64).unwrap_or(d.delay_timeout),
            nodes_sort: sort.unwrap_or(d.nodes_sort),
            theme: theme.unwrap_or(d.theme),
            colors: colors.unwrap_or(d.colors),
            language: lang.unwrap_or(d.language),
            controller: ctrl.unwrap_or(d.controller),
            secret: secret.unwrap_or(d.secret),
            port: port.unwrap_or(d.port),
            bind: bind.unwrap_or(d.bind),
            no_proxy: no_proxy.unwrap_or(d.no_proxy),
            user_agent: ua.unwrap_or(d.user_agent),
            mode: mode.unwrap_or(d.mode),
            tun: tun.unwrap_or(d.tun),
            core_path,
            mirror,
            platform: platform.unwrap_or(d.platform),
        };
        self.problems = problems;
    }

    /// Writes one value. Everything else in the file stays byte for byte.
    /// Returns the `key = value` text that was written.
    pub fn set(&mut self, key: &str, literal: &str) -> Result<String> {
        if self.broken.is_some() {
            bail!("settings.toml has an error; fix it first (read-only until it parses)");
        }
        let value: Value = literal
            .parse()
            .map_err(|e| anyhow!("bad value {literal}: {e}"))?;
        // someone else may have edited the file since it was read: apply the edit on top of theirs
        let on_disk = std::fs::read_to_string(&self.path).ok();
        if on_disk != self.loaded_text {
            self.reload();
            if self.broken.is_some() {
                bail!("settings.toml changed on disk and now has an error");
            }
        }
        set_in_doc(&mut self.doc, key, value);
        let text = self.doc.to_string();
        crate::paths::write_private(&self.path, text.as_bytes())
            .with_context(|| format!("writing {}", self.path.display()))?;
        self.loaded_text = Some(text);
        self.derive();
        Ok(format!(
            "{key} = {}",
            if key == "controller.secret" {
                "\"••••••••\"".to_string()
            } else {
                literal.to_string()
            }
        ))
    }

    #[cfg(test)]
    pub fn set_str(&mut self, key: &str, v: &str) -> Result<String> {
        self.set(key, &Value::from(v).to_string())
    }
}

/// Puts a value at a dotted key, keeping the style the file already uses.
fn set_in_doc(doc: &mut DocumentMut, key: &str, value: Value) {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, parents) = parts.split_last().expect("non-empty key");
    let mut item: &mut Item = doc.as_item_mut();
    for (n, p) in parents.iter().enumerate() {
        let exists = item.get(p).is_some();
        if !exists {
            // new key: dotted at the top (`latency.interval = 15`), never a new [table]
            let mut t = Table::new();
            t.set_implicit(true);
            t.set_dotted(n == 0 || item.as_table().is_some_and(|t| t.is_dotted()));
            if let Some(tl) = item.as_table_like_mut() {
                tl.insert(p, Item::Table(t));
            }
        }
        item = match item.get_mut(p) {
            Some(i) => i,
            None => return,
        };
    }
    match item.get_mut(last) {
        Some(existing) if existing.is_value() => {
            let decor = existing.as_value().map(|v| v.decor().clone());
            let mut v = value;
            if let Some(d) = decor {
                *v.decor_mut() = d;
            }
            *existing = Item::Value(v);
        }
        _ => {
            if let Some(tl) = item.as_table_like_mut() {
                tl.insert(last, Item::Value(value));
            }
        }
    }
}

pub fn default_literal(key: &str) -> &'static str {
    if let Some(d) = def(key) {
        return d.default;
    }
    HIDDEN_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap_or("\"\"")
}

fn parse_refresh(s: &str) -> Option<u64> {
    let n: f64 = s.strip_suffix('s')?.parse().ok()?;
    if !(1.0..=3.0).contains(&n) {
        return None;
    }
    Some(((n * 2.0).round() * 500.0) as u64)
}

fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(rest),
        None => PathBuf::from(p),
    }
}

impl Values {
    pub fn defaults() -> Values {
        Values {
            refresh_ms: 1000,
            clock: Clock::H24,
            confirm_close_all: true,
            traffic_shared: false,
            delay_url: DELAY_URLS[0].0.to_string(),
            delay_timeout: 5000,
            nodes_sort: NodeSort::Subscription,
            theme: "default".into(),
            colors: ColorMode::Auto,
            language: "en".into(),
            controller: "127.0.0.1:9090".into(),
            secret: String::new(),
            port: 7890,
            bind: "127.0.0.1".into(),
            no_proxy: vec!["localhost".into(), "127.0.0.1".into(), "::1".into()],
            user_agent: "clash.meta".into(),
            mode: "rule".into(),
            tun: false,
            core_path: None,
            mirror: String::new(),
            platform: "auto".into(),
        }
    }

    pub fn refresh_label(&self) -> String {
        let s = self.refresh_ms as f64 / 1000.0;
        if self.refresh_ms % 1000 == 0 {
            format!("{}s", self.refresh_ms / 1000)
        } else {
            format!("{s:.1}s")
        }
    }

    pub fn proxy_host(&self) -> String {
        match self.bind.as_str() {
            "0.0.0.0" => "127.0.0.1".into(),
            "::" => "[::1]".into(),
            b if b.contains(':') => format!("[{b}]"),
            b => b.into(),
        }
    }
}

/// Checks a typed value. `Ok(Some(msg))` is a warning; `Err` refuses it.
pub fn validate(kind: TextKind, v: &str) -> std::result::Result<Option<String>, String> {
    let v = v.trim();
    match kind {
        TextKind::Port => match v.parse::<u32>() {
            Ok(p) if (1..=65535).contains(&p) => {
                Ok((p < 1024).then(|| "below 1024 needs cap_net_bind_service".to_string()))
            }
            _ => Err(format!("\"{v}\" isn't a port (1 to 65535)")),
        },
        TextKind::Ip => match v.parse::<std::net::IpAddr>() {
            Ok(ip) if ip.is_unspecified() => Ok(Some("other devices can use the proxy".into())),
            Ok(_) => Ok(None),
            Err(_) => Err(format!("\"{v}\" isn't an IPv4 or IPv6 address")),
        },
        TextKind::HostPort => {
            let (host, port) = if let Some(rest) = v.strip_prefix('[') {
                let (h, p) = rest
                    .split_once("]:")
                    .ok_or_else(|| format!("\"{v}\" isn't host:port"))?;
                (h, p)
            } else {
                v.rsplit_once(':')
                    .ok_or_else(|| format!("\"{v}\" isn't host:port"))?
            };
            if host.is_empty() || host.contains(char::is_whitespace) {
                return Err(format!("\"{v}\" isn't host:port"));
            }
            validate(TextKind::Port, port).map(|_| None)
        }
        TextKind::List => {
            if v.split(',')
                .map(str::trim)
                .any(|h| h.is_empty() || h.contains(char::is_whitespace))
            {
                Err("separate hosts with commas".into())
            } else {
                Ok(None)
            }
        }
        TextKind::Text => {
            if v.is_empty() {
                Err("can't be empty".into())
            } else if v.chars().count() > 64 {
                Err("up to 64 characters".into())
            } else {
                Ok(None)
            }
        }
        TextKind::Password => Ok(v
            .is_empty()
            .then(|| "empty: any local program can control mihomo".to_string())),
    }
}

/// The TOML literal for a typed value.
pub fn text_literal(kind: TextKind, v: &str) -> String {
    let v = v.trim();
    match kind {
        TextKind::Port => v.to_string(),
        TextKind::List => {
            let items: Vec<String> = v
                .split(',')
                .map(|h| Value::from(h.trim()).to_string())
                .collect();
            format!("[{}]", items.join(", "))
        }
        _ => Value::from(v).to_string(),
    }
}

/// The typed form of a stored value, for editing.
pub fn text_of(kind: TextKind, literal: &str) -> String {
    let v = lit(literal);
    match (kind, &v) {
        (TextKind::List, Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        (_, Value::String(s)) => s.value().clone(),
        (_, other) => {
            let mut o = other.clone();
            o.decor_mut().clear();
            o.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clashtop-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.toml");
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn keeps_comments_and_style() {
        let p = tmp(
            "style",
            "# mine\ntheme = \"nord\"   # night\n\n[delay]\ntimeout = 3000\n",
        );
        let mut s = Settings::load(&p);
        assert_eq!(s.v.theme, "nord");
        assert_eq!(s.v.delay_timeout, 3000);
        s.set("delay.timeout", "2000").unwrap();
        s.set_str("theme", "daylight").unwrap();
        s.set_str("traffic.scale", "shared").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.starts_with("# mine\ntheme = \"daylight\"   # night\n"),
            "{text}"
        );
        assert!(text.contains("[delay]\ntimeout = 2000\n"), "{text}");
        assert!(text.contains("traffic.scale = \"shared\""), "{text}");
        assert!(s.v.traffic_shared);
    }

    #[test]
    fn invalid_values_use_defaults() {
        let p = tmp("invalid", "traffic.scale = \"both\"\nproxy.port = 70000\n");
        let s = Settings::load(&p);
        assert!(!s.v.traffic_shared);
        assert_eq!(s.v.port, 7890);
        assert_eq!(s.problems.len(), 2);
    }

    #[test]
    fn broken_file_is_read_only() {
        let p = tmp("broken", "theme = \"a\"\ntheme = \"b\"\n");
        let mut s = Settings::load(&p);
        assert!(s.broken.is_some());
        assert!(s.set_str("theme", "nord").is_err());
    }

    #[test]
    fn validation() {
        assert!(validate(TextKind::Ip, "192.168.1.300").is_err());
        assert!(validate(TextKind::Ip, "::").unwrap().is_some());
        assert!(validate(TextKind::HostPort, "[::1]:9090").is_ok());
        assert!(validate(TextKind::HostPort, "127.0.0.1").is_err());
        assert_eq!(text_literal(TextKind::List, "a, b"), "[\"a\", \"b\"]");
        assert_eq!(text_of(TextKind::List, "[\"a\", \"b\"]"), "a, b");
        assert_eq!(parse_refresh("1.5s"), Some(1500));
    }
}
