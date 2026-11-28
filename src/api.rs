//! mihomo's REST API (external-controller). clashtop talks to the core only
//! through this, so any mihomo build that serves the API works.
//!
//! Routes and payloads were checked against mihomo's `hub/route` sources.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::{Method, RequestBuilder};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    stream_http: reqwest::Client,
    base: String,
    secret: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Version {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub meta: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct TunConfig {
    #[serde(default)]
    pub enable: bool,
    #[serde(default)]
    pub stack: String,
    #[serde(default)]
    pub device: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Configs {
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub tun: TunConfig,
    #[serde(default, rename = "mixed-port")]
    pub mixed_port: u16,
    #[serde(default, rename = "allow-lan")]
    pub allow_lan: bool,
    #[serde(default, rename = "bind-address")]
    pub bind_address: String,
    #[serde(default, rename = "log-level")]
    pub log_level: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DelaySample {
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub delay: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Proxy {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub all: Option<Vec<String>>,
    #[serde(default)]
    pub history: Vec<DelaySample>,
    #[serde(default)]
    pub udp: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl Proxy {
    pub fn is_group(&self) -> bool {
        self.all.is_some()
    }

    /// Last measured delay: `None` never tested, `Some(0)` failed.
    pub fn last_delay(&self) -> Option<u32> {
        self.history.last().map(|h| h.delay)
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ConnMeta {
    #[serde(default)]
    pub network: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default, rename = "sourceIP")]
    pub source_ip: String,
    #[serde(default, rename = "destinationIP")]
    pub destination_ip: String,
    #[serde(default, rename = "sourcePort")]
    pub source_port: String,
    #[serde(default, rename = "destinationPort")]
    pub destination_port: String,
    #[serde(default)]
    pub host: String,
    #[serde(default, rename = "sniffHost")]
    pub sniff_host: String,
    #[serde(default)]
    pub process: String,
    #[serde(default, rename = "processPath")]
    pub process_path: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Connection {
    pub id: String,
    #[serde(default)]
    pub metadata: ConnMeta,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub chains: Vec<String>,
    #[serde(default)]
    pub rule: String,
    #[serde(default, rename = "rulePayload")]
    pub rule_payload: String,
}

impl Connection {
    /// The host to show: the domain when known, else the address.
    pub fn host(&self) -> &str {
        let m = &self.metadata;
        if !m.host.is_empty() {
            &m.host
        } else if !m.sniff_host.is_empty() {
            &m.sniff_host
        } else {
            &m.destination_ip
        }
    }

    pub fn rule_text(&self) -> String {
        if self.rule_payload.is_empty() { self.rule.clone() } else { format!("{},{}", self.rule, self.rule_payload) }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Snapshot {
    #[serde(default, rename = "downloadTotal")]
    pub download_total: u64,
    #[serde(default, rename = "uploadTotal")]
    pub upload_total: u64,
    #[serde(default)]
    pub connections: Option<Vec<Connection>>,
    #[serde(default)]
    pub memory: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RuleExtra {
    #[serde(default)]
    pub disabled: bool,
    #[serde(default, rename = "hitCount")]
    pub hit_count: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Rule {
    #[serde(default)]
    pub index: usize,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub payload: String,
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub extra: Option<RuleExtra>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RuleProvider {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub behavior: String,
    #[serde(default)]
    pub format: String,
    #[serde(default, rename = "ruleCount")]
    pub rule_count: u64,
    #[serde(default, rename = "vehicleType")]
    pub vehicle: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SubInfo {
    #[serde(default, rename = "Upload")]
    pub upload: i64,
    #[serde(default, rename = "Download")]
    pub download: i64,
    #[serde(default, rename = "Total")]
    pub total: i64,
    #[serde(default, rename = "Expire")]
    pub expire: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProxyProvider {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "vehicleType")]
    pub vehicle: String,
    #[serde(default)]
    pub proxies: Vec<Proxy>,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
    #[serde(default, rename = "subscriptionInfo")]
    pub sub: Option<SubInfo>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
pub struct Traffic {
    #[serde(default)]
    pub up: u64,
    #[serde(default)]
    pub down: u64,
    #[serde(default, rename = "upTotal")]
    pub up_total: u64,
    #[serde(default, rename = "downTotal")]
    pub down_total: u64,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
pub struct Memory {
    #[serde(default)]
    pub inuse: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogLine {
    #[serde(default, rename = "type")]
    pub level: String,
    #[serde(default)]
    pub payload: String,
}

/// Percent-encodes one path segment. Group and node names carry spaces,
/// slashes and emoji, and the API needs the exact original name.
pub fn seg(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", seg(v))).collect::<Vec<_>>().join("&")
}

impl Api {
    pub fn new(controller: &str, secret: &str) -> Api {
        let base = if controller.starts_with("http") { controller.to_string() } else { format!("http://{controller}") };
        // the controller is local: never send it through http_proxy
        let http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(70))
            .build()
            .expect("http client");
        let stream_http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .build()
            .expect("http client");
        Api { http, stream_http, base: base.trim_end_matches('/').to_string(), secret: secret.to_string() }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn req(&self, client: &reqwest::Client, m: Method, path: &str) -> RequestBuilder {
        let r = client.request(m, format!("{}{}", self.base, path));
        if self.secret.is_empty() { r } else { r.bearer_auth(&self.secret) }
    }

    async fn send(&self, rb: RequestBuilder) -> Result<reqwest::Response> {
        let resp = rb.send().await?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let body = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
            .unwrap_or(body);
        if status.as_u16() == 401 {
            bail!("unauthorized: the controller secret doesn't match");
        }
        bail!("HTTP {}: {}", status.as_u16(), msg.trim())
    }

    async fn get<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T> {
        let r = self.send(self.req(&self.http, Method::GET, path).timeout(Duration::from_secs(5))).await?;
        r.json::<T>().await.with_context(|| format!("decoding GET {path}"))
    }

    pub async fn version(&self) -> Result<Version> {
        self.get("/version").await
    }

    pub async fn configs(&self) -> Result<Configs> {
        self.get("/configs").await
    }

    /// `PATCH /configs`: live change, lost when mihomo restarts.
    pub async fn patch_configs(&self, body: Value) -> Result<()> {
        self.send(self.req(&self.http, Method::PATCH, "/configs").json(&body)).await.map(|_| ())
    }

    /// `PUT /configs?force=true`: reload from a file under mihomo's home directory.
    pub async fn reload(&self, path: &str) -> Result<()> {
        self.send(self.req(&self.http, Method::PUT, "/configs?force=true").json(&json!({ "path": path, "payload": "" })))
            .await
            .map(|_| ())
    }

    pub async fn proxies(&self) -> Result<HashMap<String, Proxy>> {
        #[derive(Deserialize)]
        struct R {
            proxies: HashMap<String, Proxy>,
        }
        Ok(self.get::<R>("/proxies").await?.proxies)
    }

    pub async fn select(&self, group: &str, name: &str) -> Result<()> {
        self.send(self.req(&self.http, Method::PUT, &format!("/proxies/{}", seg(group))).json(&json!({ "name": name })))
            .await
            .map(|_| ())
    }

    /// Delay of one proxy in ms; `Ok(0)` when it timed out or failed.
    pub async fn proxy_delay(&self, name: &str, url: &str, timeout: u64) -> Result<u32> {
        let path = format!("/proxies/{}/delay?{}", seg(name), query(&[("url", url), ("timeout", &timeout.to_string())]));
        let r = self.req(&self.http, Method::GET, &path).timeout(Duration::from_millis(timeout + 3000)).send().await?;
        if r.status().as_u16() == 504 || r.status().as_u16() == 503 {
            return Ok(0);
        }
        let v: Value = r.error_for_status()?.json().await?;
        Ok(v.get("delay").and_then(Value::as_u64).unwrap_or(0) as u32)
    }

    /// Tests every member of a group at once; returns the delays that came back.
    pub async fn group_delay(&self, group: &str, url: &str, timeout: u64) -> Result<HashMap<String, u32>> {
        let path = format!("/group/{}/delay?{}", seg(group), query(&[("url", url), ("timeout", &timeout.to_string())]));
        let r = self
            .send(self.req(&self.http, Method::GET, &path).timeout(Duration::from_millis(timeout + 5000)))
            .await?;
        Ok(r.json().await?)
    }

    pub async fn connections(&self) -> Result<Snapshot> {
        self.get("/connections").await
    }

    pub async fn close_connection(&self, id: &str) -> Result<()> {
        self.send(self.req(&self.http, Method::DELETE, &format!("/connections/{}", seg(id)))).await.map(|_| ())
    }

    pub async fn close_all(&self) -> Result<()> {
        self.send(self.req(&self.http, Method::DELETE, "/connections")).await.map(|_| ())
    }

    pub async fn rules(&self) -> Result<Vec<Rule>> {
        #[derive(Deserialize)]
        struct R {
            rules: Vec<Rule>,
        }
        Ok(self.get::<R>("/rules").await?.rules)
    }

    pub async fn rule_providers(&self) -> Result<Vec<RuleProvider>> {
        #[derive(Deserialize)]
        struct R {
            providers: HashMap<String, RuleProvider>,
        }
        let mut v: Vec<_> = self.get::<R>("/providers/rules").await?.providers.into_values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(v)
    }

    pub async fn proxy_providers(&self) -> Result<Vec<ProxyProvider>> {
        #[derive(Deserialize)]
        struct R {
            providers: HashMap<String, ProxyProvider>,
        }
        let mut v: Vec<_> = self
            .get::<R>("/providers/proxies")
            .await?
            .providers
            .into_values()
            .filter(|p| p.vehicle != "Compatible")
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(v)
    }

    pub async fn update_rule_provider(&self, name: &str) -> Result<()> {
        self.send(self.req(&self.http, Method::PUT, &format!("/providers/rules/{}", seg(name)))).await.map(|_| ())
    }

    pub async fn update_proxy_provider(&self, name: &str) -> Result<()> {
        self.send(self.req(&self.http, Method::PUT, &format!("/providers/proxies/{}", seg(name)))).await.map(|_| ())
    }

    /// Streams newline-delimited JSON (`/traffic`, `/memory`, `/logs`) into a
    /// channel until the connection drops or the receiver goes away.
    pub async fn stream<T, F>(&self, path: &str, mut each: F) -> Result<()>
    where
        T: for<'de> Deserialize<'de>,
        F: FnMut(T) -> bool,
    {
        let resp = self.send(self.req(&self.stream_http, Method::GET, path)).await?;
        let mut body = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        while let Some(chunk) = body.next().await {
            buf.extend_from_slice(&chunk?);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                if line.len() <= 1 {
                    continue;
                }
                if let Ok(v) = serde_json::from_slice::<T>(&line) {
                    if !each(v) {
                        return Ok(());
                    }
                }
            }
        }
        bail!("stream {path} ended")
    }

    pub async fn stream_traffic(&self, tx: mpsc::UnboundedSender<Traffic>) -> Result<()> {
        self.stream("/traffic", |t: Traffic| tx.send(t).is_ok()).await
    }

    pub async fn stream_memory(&self, tx: mpsc::UnboundedSender<Memory>) -> Result<()> {
        self.stream("/memory", |m: Memory| tx.send(m).is_ok()).await
    }

    pub async fn stream_logs(&self, level: &str, tx: mpsc::UnboundedSender<LogLine>) -> Result<()> {
        self.stream(&format!("/logs?level={level}"), |l: LogLine| tx.send(l).is_ok()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_names() {
        assert_eq!(seg("🇭🇰 香港/01"), "%F0%9F%87%AD%F0%9F%87%B0%20%E9%A6%99%E6%B8%AF%2F01");
        assert_eq!(seg("Proxy"), "Proxy");
    }

    #[test]
    fn decodes_snapshot() {
        let s: Snapshot = serde_json::from_str(
            r#"{"downloadTotal":5,"uploadTotal":3,"memory":1,"connections":[{"id":"a","metadata":{"network":"tcp","type":"HTTP","sourceIP":"127.0.0.1","destinationIP":"1.2.3.4","sourcePort":"5000","destinationPort":"443","host":"crates.io","process":"cargo"},"upload":10,"download":20,"start":"2026-11-28T10:00:00.123+08:00","chains":["n","Proxy"],"rule":"Match","rulePayload":""}]}"#,
        )
        .unwrap();
        let c = &s.connections.unwrap()[0];
        assert_eq!(c.host(), "crates.io");
        assert_eq!(c.rule_text(), "Match");
    }
}
