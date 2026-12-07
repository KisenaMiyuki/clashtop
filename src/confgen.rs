//! Builds `run/config.yaml` from three layers, each owning its own keys:
//!
//! 1. the subscription (proxies, groups, rules),
//! 2. the profile's overrides (`overrides/<profile>.yaml`: dns, tun options,
//!    hosts, sniffer) and custom rules (`rules/<profile>.yaml`),
//! 3. clashtop's settings (ports, bind address, controller, mode, tun on/off).
//!
//! Later layers win. The generated file is never edited by hand.

use anyhow::{Context, Result};
use serde_yaml::{Mapping, Value};

use crate::paths::Paths;
use crate::settings::Values;

/// Keys only clashtop's settings may set.
const OWNED: &[&str] = &[
    "port",
    "socks-port",
    "redir-port",
    "tproxy-port",
    "mixed-port",
    "allow-lan",
    "bind-address",
    "external-controller",
    "secret",
    "mode",
];

pub const OVERRIDES_TEMPLATE: &str = "\
# Overrides for this profile, merged over the subscription.
# Maps merge key by key; anything else replaces the subscription's value.
# Ports, bind address, controller, secret, mode and tun.enable come from
# clashtop's settings.toml and are ignored here.
#
# dns:
#   enable: true
#   enhanced-mode: fake-ip
# tun:
#   stack: mixed
#   auto-route: true
#   auto-detect-interface: true
# hosts:
#   router.lan: 192.168.1.1
";

pub const RULES_TEMPLATE: &str = "\
# Custom rules for this profile, placed before all subscription rules.
# One mihomo rule per entry; set enabled: false to leave one out.
#
# - rule: DOMAIN-SUFFIX,example.com,DIRECT
#   enabled: true
";

#[derive(Debug, Default)]
pub struct Report {
    /// Lines from the overrides file that were ignored, with why.
    pub warnings: Vec<String>,
    pub custom_rules: usize,
}

fn key(s: &str) -> Value {
    Value::String(s.to_string())
}

/// Maps merge recursively; other values replace.
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Mapping(b), Value::Mapping(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

#[derive(Debug, serde::Deserialize)]
struct CustomRule {
    rule: String,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

/// Reads `rules/<profile>.yaml`: the enabled rules, in order.
pub fn custom_rules(paths: &Paths, profile: &str) -> Result<Vec<String>> {
    let p = paths.custom_rules(profile);
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Ok(vec![]);
    };
    if text
        .lines()
        .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    {
        return Ok(vec![]);
    }
    let rules: Vec<CustomRule> =
        serde_yaml::from_str(&text).with_context(|| format!("reading {}", p.display()))?;
    Ok(rules
        .into_iter()
        .filter(|r| r.enabled)
        .map(|r| r.rule.trim().to_string())
        .collect())
}

fn minimal() -> Value {
    serde_yaml::from_str(
        "proxies: []\nproxy-groups:\n  - name: Proxy\n    type: select\n    proxies: [DIRECT]\nrules:\n  - MATCH,DIRECT\n",
    )
    .expect("static yaml")
}

/// Generates the config for `profile` (or a direct-only one when there is no
/// profile yet, so the core can still start).
pub fn generate(paths: &Paths, v: &Values, profile: Option<&str>) -> Result<Report> {
    let mut report = Report::default();
    let mut cfg = match profile {
        Some(name) => {
            let p = paths.subscription(name);
            let text =
                std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
            serde_yaml::from_str(&text).with_context(|| format!("parsing {}", p.display()))?
        }
        None => minimal(),
    };
    if !cfg.is_mapping() {
        cfg = minimal();
    }

    if let Some(name) = profile {
        let op = paths.overrides(name);
        if let Ok(text) = std::fs::read_to_string(&op) {
            let mut over: Value =
                serde_yaml::from_str(&text).with_context(|| format!("parsing {}", op.display()))?;
            if let Value::Mapping(m) = &mut over {
                for k in OWNED {
                    if m.remove(key(k)).is_some() {
                        report
                            .warnings
                            .push(format!("{k}: set in settings.toml, ignored here"));
                    }
                }
                if let Some(Value::Mapping(tun)) = m.get_mut(key("tun")) {
                    if tun.remove(key("enable")).is_some() {
                        report
                            .warnings
                            .push("tun.enable: switched with T, ignored here".into());
                    }
                }
                if m.remove(key("prepend-rules")).is_some() {
                    report
                        .warnings
                        .push("prepend-rules: custom rules live in the rules file".into());
                }
                merge(&mut cfg, over);
            }
        }
        let custom = custom_rules(paths, name)?;
        report.custom_rules = custom.len();
        if !custom.is_empty() {
            let m = cfg.as_mapping_mut().expect("mapping");
            let mut rules: Vec<Value> = custom.into_iter().map(Value::String).collect();
            if let Some(Value::Sequence(existing)) = m.remove(key("rules")) {
                rules.extend(existing);
            }
            m.insert(key("rules"), Value::Sequence(rules));
        }
    }

    let m: &mut Mapping = cfg.as_mapping_mut().expect("mapping");
    for k in OWNED {
        m.remove(key(k));
    }
    m.insert(key("mixed-port"), Value::from(v.port));
    let local = matches!(v.bind.as_str(), "127.0.0.1" | "::1" | "localhost");
    m.insert(key("allow-lan"), Value::from(!local));
    if !local {
        // with allow-lan off mihomo already listens on loopback only
        m.insert(key("bind-address"), Value::from(v.bind.clone()));
    }
    m.insert(
        key("external-controller"),
        Value::from(v.controller.clone()),
    );
    m.insert(key("secret"), Value::from(v.secret.clone()));
    m.insert(key("mode"), Value::from(v.mode.clone()));
    if !m.contains_key(key("log-level")) {
        m.insert(key("log-level"), Value::from("info"));
    }
    let tun = m
        .entry(key("tun"))
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    if !tun.is_mapping() {
        *tun = Value::Mapping(Mapping::new());
    }
    if let Value::Mapping(t) = tun {
        t.insert(key("enable"), Value::from(v.tun));
        for (k, d) in [
            ("stack", Value::from("mixed")),
            ("auto-route", Value::from(true)),
            ("auto-detect-interface", Value::from(true)),
        ] {
            if !t.contains_key(key(k)) {
                t.insert(key(k), d);
            }
        }
        if !t.contains_key(key("dns-hijack")) {
            t.insert(
                key("dns-hijack"),
                Value::Sequence(vec![Value::from("any:53")]),
            );
        }
    }

    let header = "# generated by clashtop from the active profile, its overrides and settings.toml\n# edits here are overwritten; change the overrides file instead (e on the Profiles screen)\n";
    let body = serde_yaml::to_string(&cfg)?;
    crate::paths::write_private(&paths.run_config(), format!("{header}{body}").as_bytes())?;
    Ok(report)
}

/// `proxy.env` for shells: `source ~/.config/clashtop/proxy.env`.
pub fn write_proxy_env(paths: &Paths, v: &Values) -> Result<()> {
    let host = v.proxy_host();
    let url = format!("http://{host}:{}", v.port);
    let no_proxy = v.no_proxy.join(",");
    let text = format!(
        "# written by clashtop: source this file to send command-line tools through mihomo\n\
         export http_proxy={url}\nexport https_proxy={url}\nexport all_proxy=socks5h://{host}:{port}\n\
         export HTTP_PROXY=$http_proxy\nexport HTTPS_PROXY=$https_proxy\nexport ALL_PROXY=$all_proxy\n\
         export no_proxy={no_proxy}\nexport NO_PROXY=$no_proxy\n",
        port = v.port
    );
    if std::fs::read_to_string(paths.proxy_env()).ok().as_deref() != Some(text.as_str()) {
        crate::paths::write_atomic(&paths.proxy_env(), text.as_bytes())?;
    }
    Ok(())
}

/// Whether this shell already has the proxy from proxy.env.
pub fn env_exported(v: &Values) -> bool {
    let want = format!(":{}", v.port);
    std::env::var("http_proxy")
        .or_else(|_| std::env::var("HTTP_PROXY"))
        .is_ok_and(|p| p.trim_end_matches('/').ends_with(&want))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers() {
        let root = std::env::temp_dir().join(format!("clashtop-gen-{}", std::process::id()));
        let paths = Paths {
            config: root.join("c"),
            data: root.join("d"),
            state: root.join("s"),
        };
        std::fs::create_dir_all(paths.data.join("profiles")).unwrap();
        std::fs::create_dir_all(paths.config.join("overrides")).unwrap();
        std::fs::create_dir_all(paths.config.join("rules")).unwrap();
        std::fs::write(
            paths.subscription("p"),
            "port: 7890\nsocks-port: 7891\nmode: global\ndns: {enable: true, ipv6: false}\nproxies: [{name: a, type: ss}]\nrules:\n  - MATCH,DIRECT\n",
        )
        .unwrap();
        std::fs::write(
            paths.overrides("p"),
            "mixed-port: 1\ntun: {enable: true, stack: gvisor}\ndns: {ipv6: true}\n",
        )
        .unwrap();
        std::fs::write(
            paths.custom_rules("p"),
            "- rule: DOMAIN,x.com,DIRECT\n- rule: DOMAIN,y.com,DIRECT\n  enabled: false\n",
        )
        .unwrap();
        let mut v = Values::defaults();
        v.tun = false;
        let r = generate(&paths, &v, Some("p")).unwrap();
        assert_eq!(r.warnings.len(), 2);
        assert_eq!(r.custom_rules, 1);
        let out: Value =
            serde_yaml::from_str(&std::fs::read_to_string(paths.run_config()).unwrap()).unwrap();
        assert_eq!(out["mixed-port"], Value::from(7890));
        assert!(out.get("port").is_none());
        assert_eq!(out["mode"], Value::from("rule"));
        assert_eq!(out["tun"]["enable"], Value::from(false));
        assert_eq!(out["tun"]["stack"], Value::from("gvisor"));
        assert_eq!(out["dns"]["ipv6"], Value::from(true));
        assert_eq!(out["dns"]["enable"], Value::from(true));
        assert_eq!(out["rules"][0], Value::from("DOMAIN,x.com,DIRECT"));
        assert_eq!(out["rules"][1], Value::from("MATCH,DIRECT"));
        assert_eq!(out["allow-lan"], Value::from(false));
    }
}
