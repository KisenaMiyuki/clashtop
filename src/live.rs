//! Background tasks that keep the interface fed with mihomo's live data.
//!
//! One task watches the connection and runs the three streams (traffic,
//! memory, logs); another polls the snapshot endpoints. They only send
//! messages; the app decides what to do with them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::{Notify, mpsc};
use tokio::task::JoinHandle;

use crate::api::{Api, LogLine, Memory, Traffic};
use crate::app::Msg;

/// Shared knobs the app changes while the tasks run.
#[derive(Clone)]
pub struct Control {
    pub online: Arc<AtomicBool>,
    pub refresh_ms: Arc<AtomicU64>,
    /// Wakes the poller for an immediate refresh after an action.
    pub poke: Arc<Notify>,
    /// Rules and providers are polled only while that screen is open.
    pub want_rules: Arc<AtomicBool>,
}

impl Control {
    pub fn new(refresh_ms: u64) -> Control {
        Control {
            online: Arc::new(AtomicBool::new(false)),
            refresh_ms: Arc::new(AtomicU64::new(refresh_ms)),
            poke: Arc::new(Notify::new()),
            want_rules: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub fn spawn(api: Api, tx: mpsc::UnboundedSender<Msg>, ctl: Control) -> Vec<JoinHandle<()>> {
    vec![tokio::spawn(connector(api.clone(), tx.clone(), ctl.clone())), tokio::spawn(poller(api, tx, ctl))]
}

async fn connector(api: Api, tx: mpsc::UnboundedSender<Msg>, ctl: Control) {
    loop {
        match api.version().await {
            Ok(v) => {
                ctl.online.store(true, Ordering::Relaxed);
                ctl.poke.notify_one();
                if tx.send(Msg::Online(v)).is_err() {
                    return;
                }
                let (ttx, mut trx) = mpsc::unbounded_channel::<Traffic>();
                let (mtx, mut mrx) = mpsc::unbounded_channel::<Memory>();
                let (ltx, mut lrx) = mpsc::unbounded_channel::<LogLine>();
                let fwd = {
                    let tx = tx.clone();
                    async move {
                        loop {
                            let m = tokio::select! {
                                Some(t) = trx.recv() => Msg::Traffic(t),
                                Some(m) = mrx.recv() => Msg::Memory(m.inuse),
                                Some(l) = lrx.recv() => Msg::Log(l),
                                else => break,
                            };
                            if tx.send(m).is_err() {
                                break;
                            }
                        }
                    }
                };
                // debug level: the Logs screen filters by level itself, so changing it needs no reconnect
                let err = tokio::select! {
                    r = api.stream_traffic(ttx) => r.err(),
                    r = api.stream_memory(mtx) => r.err(),
                    r = api.stream_logs("debug", ltx) => r.err(),
                    _ = fwd => None,
                };
                ctl.online.store(false, Ordering::Relaxed);
                let why = err.map(|e| e.to_string()).unwrap_or_else(|| "connection closed".into());
                if tx.send(Msg::Offline(why)).is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            Err(e) => {
                ctl.online.store(false, Ordering::Relaxed);
                if tx.send(Msg::Offline(short_err(&e))).is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

pub fn short_err(e: &anyhow::Error) -> String {
    let s = format!("{e:#}");
    if s.contains("Connection refused") || s.contains("connection refused") || s.contains("error sending request") {
        "can't connect".into()
    } else {
        s.lines().next().unwrap_or("").chars().take(120).collect()
    }
}

async fn poller(api: Api, tx: mpsc::UnboundedSender<Msg>, ctl: Control) {
    let mut n: u64 = 0;
    loop {
        let every = Duration::from_millis(ctl.refresh_ms.load(Ordering::Relaxed).max(500));
        let poked = tokio::select! {
            _ = tokio::time::sleep(every) => false,
            _ = ctl.poke.notified() => true,
        };
        if !ctl.online.load(Ordering::Relaxed) {
            continue;
        }
        n += 1;
        if let Ok(s) = api.connections().await {
            if tx.send(Msg::Snapshot(s)).is_err() {
                return;
            }
        }
        if poked || n % 3 == 1 {
            if let Ok(p) = api.proxies().await {
                let _ = tx.send(Msg::Proxies(p));
            }
            if let Ok(c) = api.configs().await {
                let _ = tx.send(Msg::Configs(c));
            }
        }
        let rules_open = ctl.want_rules.load(Ordering::Relaxed);
        // the dashboard needs the rules too (the MATCH policy is the default route), just less often
        if poked || n % 30 == 1 || (rules_open && n % 5 == 1) {
            if let Ok(r) = api.rules().await {
                let _ = tx.send(Msg::Rules(r));
            }
        }
        if (poked || n % 5 == 1) && rules_open {
            if let Ok(r) = api.rule_providers().await {
                let _ = tx.send(Msg::RuleProviders(r));
            }
            if let Ok(r) = api.proxy_providers().await {
                let _ = tx.send(Msg::ProxyProviders(r));
            }
        }
    }
}
