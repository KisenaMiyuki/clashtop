//! What keys do: each action changes mihomo through the API or the files,
//! off the UI thread, and reports back with a message.

use std::time::Duration;

use serde_json::json;

use crate::app::{App, AfterEdit, Confirm, External, Msg, Pending, Popup, Screen};
use crate::core::{Source, Supervisor};
use crate::i18n::{t, tf};
use crate::live::short_err;

fn spawn_busy<F>(app: &mut App, key: &str, fut: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    app.busy.insert(key.to_string());
    let tx = app.tx.clone();
    let k = key.to_string();
    tokio::spawn(async move {
        fut.await;
        let _ = tx.send(Msg::Done(k));
    });
}

pub fn needs_core(app: &mut App) -> bool {
    if app.online {
        return false;
    }
    app.toast(t("mihomo-stopped-s-starts"), true);
    true
}

// ───────────── proxies ─────────────

pub fn select_node(app: &mut App) {
    if needs_core(app) {
        return;
    }
    let Some(group) = app.groups.get(app.px.g).cloned() else { return };
    let items = app.group_items(&group);
    let Some(node) = items.get(app.px.n).cloned() else { return };
    let kind = app.proxies.get(&group).map(|g| g.kind.clone()).unwrap_or_default();
    if kind != "Selector" {
        app.toast(tf("group-picks-itself", &[("group", (&group).into()), ("type", (&kind).into())]), true);
        return;
    }
    if let Some(g) = app.proxies.get_mut(&group) {
        g.now = Some(node.clone());
    }
    let api = app.api.clone();
    let tx = app.tx.clone();
    let ctl = app.ctl.clone();
    tokio::spawn(async move {
        let msg = match api.select(&group, &node).await {
            Ok(()) => Msg::Toast(format!("{group} → {node}"), false),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
        ctl.poke.notify_one();
    });
}

pub fn test_group(app: &mut App) {
    if needs_core(app) {
        return;
    }
    let Some(group) = app.groups.get(app.px.g).cloned() else { return };
    let count = app.proxies.get(&group).and_then(|g| g.all.as_ref()).map(|a| a.len()).unwrap_or(0);
    app.px.testing = Some(group.clone());
    let api = app.api.clone();
    let tx = app.tx.clone();
    let (url, timeout) = (app.settings.v.delay_url.clone(), app.settings.v.delay_timeout);
    tokio::spawn(async move {
        let msg = match api.group_delay(&group, &url, timeout).await {
            Ok(_) => Msg::Toast(tf("group-tested", &[("count", count.into()), ("group", (&group).into())]), false),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
        let _ = tx.send(Msg::GroupTested(group));
    });
}

// ───────────── mode ─────────────

pub const MODES: [&str; 3] = ["rule", "global", "direct"];

pub fn mode_name(m: &str) -> String {
    t(&format!("mode-name-{m}"))
}

pub fn set_mode(app: &mut App, mode: &str) {
    app.popup = None;
    let mode = mode.to_string();
    app.settings_set_quiet("mode", &format!("\"{mode}\""));
    app.regenerate(false);
    if let Some(c) = app.configs.as_mut() {
        c.mode = mode.clone();
    }
    app.toast(tf("mode-changed", &[("mode", (&mode_name(&mode)).into())]), false);
    if !app.online {
        return;
    }
    let api = app.api.clone();
    let tx = app.tx.clone();
    let ctl = app.ctl.clone();
    tokio::spawn(async move {
        if let Err(e) = api.patch_configs(json!({ "mode": mode })).await {
            let _ = tx.send(Msg::Toast(e.to_string(), true));
        }
        ctl.poke.notify_one();
    });
}

impl App {
    /// Saves a setting without the "saved" message (the action reports itself).
    pub fn settings_set_quiet(&mut self, key: &str, literal: &str) {
        if let Err(e) = self.settings.set(key, literal) {
            self.toast(e.to_string(), true);
        }
    }
}

// ───────────── TUN ─────────────

pub fn toggle_tun(app: &mut App) {
    if needs_core(app) || app.is_busy("tun") {
        return;
    }
    if app.tun_on() {
        apply_tun(app, false);
        return;
    }
    app.busy.insert("tun".into());
    let pid = app.core.status.pid;
    let tx = app.tx.clone();
    tokio::task::spawn_blocking(move || {
        let r = if !std::path::Path::new("/dev/net/tun").exists() {
            Err(t("tun-no-device"))
        } else if crate::core::is_root() {
            Ok(true)
        } else {
            // the running process's effective set, not the file on disk
            Ok(pid.and_then(crate::core::proc_has_net_admin).unwrap_or(false))
        };
        let _ = tx.send(Msg::TunPreflight(r));
    });
}

pub fn on_tun_preflight(app: &mut App, r: Result<bool, String>) {
    match r {
        Ok(true) => apply_tun(app, true),
        Ok(false) => {
            app.busy.remove("tun");
            app.tun_failed = true;
            app.popup = Some(Popup::Cap);
        }
        Err(e) => {
            app.busy.remove("tun");
            app.tun_failed = true;
            app.toast(e, true);
        }
    }
}

fn apply_tun(app: &mut App, want: bool) {
    app.busy.insert("tun".into());
    app.tun_failed = false;
    let api = app.api.clone();
    let tx = app.tx.clone();
    tokio::spawn(async move {
        let r = async {
            api.patch_configs(json!({ "tun": { "enable": want } })).await?;
            // the PATCH can succeed while creating the interface fails: read it back
            tokio::time::sleep(Duration::from_millis(1200)).await;
            Ok::<bool, anyhow::Error>(api.configs().await?.tun.enable)
        }
        .await
        .map_err(|e| e.to_string());
        let _ = tx.send(Msg::TunApplied(want, r));
    });
}

pub fn on_tun_applied(app: &mut App, want: bool, r: Result<bool, String>) {
    app.busy.remove("tun");
    app.ctl.poke.notify_one();
    match r {
        Ok(on) if on == want => {
            app.settings_set_quiet("tun", if want { "true" } else { "false" });
            app.regenerate(false);
            if let Some(c) = app.configs.as_mut() {
                c.tun.enable = on;
            }
            match app.net.foreign_tun(&app.own_tun_device()).filter(|_| want) {
                // another proxy's TUN or a VPN (in mirrored WSL, often the Windows client's) is also up
                Some(iface) => app.toast(tf("tun-double-proxy", &[("iface", (&iface).into())]), true),
                None => app.toast(t(if want { "tun-turned-on" } else { "tun-turned-off" }), false),
            }
        }
        Ok(_) => {
            app.tun_failed = want;
            app.toast(t("tun-failed-see-logs"), true);
        }
        Err(e) => {
            app.tun_failed = want;
            app.toast(e, true);
        }
    }
}

/// From the capability popup: run setcap with sudo, then restart the core.
pub fn grant_cap(app: &mut App) {
    app.popup = None;
    match app.core.bin.clone() {
        Some(b) => app.external = Some(External::Setcap(b.path)),
        None => app.toast(t("no-core-found"), true),
    }
}

pub fn after_setcap(app: &mut App, ok: bool) {
    if !ok {
        app.toast(t("setcap-failed"), true);
        return;
    }
    app.toast(t("setcap-done-restarting"), false);
    restart_core(app);
}

// ───────────── core ─────────────

pub fn start_stop(app: &mut App) {
    if app.is_busy("core") {
        return;
    }
    if app.core_external() {
        let m = app.external_core_message();
        app.toast(m, true);
        return;
    }
    if app.online || (app.core.status.running && app.core.ours) {
        app.popup = Some(Popup::Confirm(Confirm {
            text: t("confirm-stop-core"),
            note: Some(t("proxied-traffic-stops-until-it-starts-again")),
            action: Pending::StopCore,
        }));
    } else {
        start_core(app);
    }
}

pub fn start_core(app: &mut App) {
    let Some(bin) = app.core.bin.clone() else {
        // first run: fetch the managed core, then start it
        upgrade_core(app, true);
        return;
    };
    // a taken port makes mihomo exit (or, worse, leaves another program answering)
    if let Some(m) = taken_port(app) {
        app.toast(m, true);
        return;
    }
    app.regenerate(false);
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "core", async move {
        let (b2, p2) = (bin.path.clone(), paths.clone());
        let r = tokio::task::spawn_blocking(move || crate::core::start(sup, &b2, &p2)).await;
        match r {
            Ok(Ok(())) => {
                // it can exit right after starting: say why instead of reporting success
                tokio::time::sleep(Duration::from_millis(1500)).await;
                let check = tokio::task::spawn_blocking(move || {
                    (crate::core::ours_alive(sup, &bin.path, &paths), crate::core::last_error(sup, &paths), paths.core_log())
                })
                .await;
                let msg = match check {
                    Ok((true, ..)) | Err(_) => {
                        Msg::Toast(t(if sup == Supervisor::Systemd { "core-started-systemd" } else { "started-mihomo-as-a-background-process" }), false)
                    }
                    Ok((false, Some(err), _)) => Msg::Toast(tf("core-exited", &[("error", (&err).into())]), true),
                    Ok((false, None, log)) => {
                        let log = if sup == Supervisor::Systemd {
                            format!("journalctl --user -u {}", crate::core::UNIT)
                        } else {
                            crate::paths::Paths::pretty(&log)
                        };
                        Msg::Toast(tf("core-exited-see-log", &[("log", (&log).into())]), true)
                    }
                };
                let _ = tx.send(msg);
            }
            Ok(Err(e)) => {
                let _ = tx.send(Msg::Toast(format!("{e:#}"), true));
            }
            Err(e) => {
                let _ = tx.send(Msg::Toast(e.to_string(), true));
            }
        }
        let _ = tx.send(Msg::CoreActed);
    });
}

/// The first of the core's ports something else already listens on, as a message.
fn taken_port(app: &App) -> Option<String> {
    let v = &app.settings.v;
    let proxy = format!("{}:{}", if v.bind.contains(':') { format!("[{}]", v.bind) } else { v.bind.clone() }, v.port);
    let ctrl_host = v.controller.rsplit_once(':').map(|(h, _)| h.trim_matches(['[', ']'])).unwrap_or("");
    let local_ctrl = ctrl_host.is_empty()
        || ctrl_host == "localhost"
        || ctrl_host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    let mut checks = vec![(proxy, v.port.to_string(), "proxy.port")];
    if local_ctrl {
        let c = v.controller.replace("localhost", "127.0.0.1");
        let port = c.rsplit(':').next().unwrap_or("").to_string();
        checks.push((c, port, "controller.address"));
    }
    let (_, port, key) = checks.into_iter().find(|(addr, ..)| crate::core::port_in_use(addr))?;
    let id = if app.net.wsl_mirrored { "port-in-use-mirrored" } else { "port-in-use" };
    Some(tf(id, &[("port", (&port).into()), ("key", key.into())]))
}

pub fn stop_core(app: &mut App) {
    let Some(bin) = app.core.bin.clone() else { return };
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "core", async move {
        let r = tokio::task::spawn_blocking(move || crate::core::stop(sup, &bin.path, &paths)).await;
        let msg = match r {
            Ok(Ok(())) => Msg::Toast(t("core-stopped-toast"), false),
            Ok(Err(e)) => Msg::Toast(format!("{e:#}"), true),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
        let _ = tx.send(Msg::CoreActed);
    });
}

pub fn restart_core(app: &mut App) {
    let Some(bin) = app.core.bin.clone() else {
        app.toast(t("no-core-found"), true);
        return;
    };
    if app.core_external() || (app.core.status.running && !app.core.ours) {
        let m = app.external_core_message();
        app.toast(m, true);
        return;
    }
    app.regenerate(false);
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "core", async move {
        let r = tokio::task::spawn_blocking(move || crate::core::restart(sup, &bin.path, &paths)).await;
        let msg = match r {
            Ok(Ok(())) => Msg::Toast(t("core-restarted"), false),
            Ok(Err(e)) => Msg::Toast(format!("{e:#}"), true),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
        tokio::time::sleep(Duration::from_millis(800)).await;
        let _ = tx.send(Msg::CoreActed);
    });
}

pub fn fetch_latest(app: &mut App) {
    if app.is_busy("latest") {
        return;
    }
    let tx = app.tx.clone();
    let mirror = app.settings.v.mirror.clone();
    spawn_busy(app, "latest", async move {
        let r = crate::core::latest_release(&mirror).await.map_err(|e| short_err(&e));
        let _ = tx.send(Msg::Latest(r));
    });
}

/// The settings button: download the latest release and restart onto it.
/// With `then_start`, the first-run download that `s` triggers.
pub fn upgrade_core(app: &mut App, then_start: bool) {
    if app.is_busy("core") {
        return;
    }
    if let Some(b) = &app.core.bin {
        if b.source == Source::External {
            app.toast(tf("core-external-not-updated", &[("path", (&b.path.display().to_string()).into())]), true);
            return;
        }
    }
    let tx = app.tx.clone();
    let mirror = app.settings.v.mirror.clone();
    let paths = app.paths.clone();
    let installed = app.core.version.clone();
    let start = then_start || app.core.status.running;
    let (sup, ours) = (app.core.sup, app.core.ours || !app.core.status.running);
    spawn_busy(app, "core", async move {
        let rel = match crate::core::latest_release(&mirror).await {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(Msg::Latest(Err(short_err(&e))));
                let _ = tx.send(Msg::Upgraded(Err(format!("{} · {}", short_err(&e), t("core-offline-install-hint")))));
                return;
            }
        };
        let _ = tx.send(Msg::Latest(Ok(rel.clone())));
        if installed.as_deref() == Some(rel.tag.as_str()) {
            let _ = tx.send(Msg::Toast(tf("core-is-latest", &[("version", (&rel.tag).into())]), false));
            return;
        }
        let _ = tx.send(Msg::Toast(tf("core-downloading", &[("version", (&rel.tag).into())]), false));
        let r = crate::core::download_and_install(&rel, &paths).await.map_err(|e| format!("{e:#}"));
        if r.is_ok() && start && ours {
            let p2 = paths.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let bin = p2.managed_core();
                crate::core::restart(sup, &bin, &p2)
            })
            .await;
        }
        let _ = tx.send(Msg::Upgraded(r));
        tokio::time::sleep(Duration::from_millis(800)).await;
        let _ = tx.send(Msg::CoreActed);
    });
}

pub fn on_upgraded(app: &mut App, r: Result<String, String>) {
    match r {
        Ok(v) => {
            app.toast(tf("core-upgraded-to", &[("version", (&v).into())]), false);
            app.core.version = Some(v);
            app.core.bin = Some(crate::core::Binary { path: app.paths.managed_core(), source: Source::Managed });
            // a new binary has no file capabilities: TUN would fail at the next start
            if app.settings.v.tun && !crate::core::is_root() {
                app.popup = Some(Popup::Cap);
            }
        }
        Err(e) => app.toast(e, true),
    }
}

// ───────────── connections ─────────────

pub fn close_selected(app: &mut App) {
    if needs_core(app) {
        return;
    }
    let list = app.conn_list();
    let Some(r) = list.get(app.cn.sel) else { return };
    let (id, host) = (r.c.id.clone(), r.c.host().to_string());
    app.conns.retain(|c| c.c.id != id);
    let api = app.api.clone();
    let tx = app.tx.clone();
    tokio::spawn(async move {
        let msg = match api.close_connection(&id).await {
            Ok(()) => Msg::Toast(tf("connection-closed", &[("host", (&host).into())]), false),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
    });
}

pub fn close_all(app: &mut App, confirmed: bool) {
    if needs_core(app) {
        return;
    }
    let n = app.conns.len();
    if !confirmed && app.settings.v.confirm_close_all {
        app.popup = Some(Popup::Confirm(Confirm { text: tf("confirm-close-all-question", &[("count", n.into())]), note: None, action: Pending::CloseAll }));
        return;
    }
    app.conns.clear();
    let api = app.api.clone();
    let tx = app.tx.clone();
    tokio::spawn(async move {
        let msg = match api.close_all().await {
            Ok(()) => Msg::Toast(tf("connections-closed", &[("count", n.into())]), false),
            Err(e) => Msg::Toast(e.to_string(), true),
        };
        let _ = tx.send(msg);
    });
}

pub fn run_pending(app: &mut App, p: Pending) {
    match p {
        Pending::StopCore => stop_core(app),
        Pending::CloseAll => close_all(app, true),
        Pending::DeleteProfile(name) => delete_profile(app, &name),
    }
}

// ───────────── rules ─────────────

pub fn update_rule_providers(app: &mut App, all: bool) {
    if needs_core(app) {
        return;
    }
    let names: Vec<String> = if all {
        app.rule_providers.iter().map(|p| p.name.clone()).collect()
    } else {
        app.rule_providers.get(app.rl.psel).map(|p| vec![p.name.clone()]).unwrap_or_default()
    };
    if names.is_empty() {
        return;
    }
    app.toast(tf("rule-providers-updating", &[("count", names.len().into())]), false);
    let api = app.api.clone();
    let tx = app.tx.clone();
    let ctl = app.ctl.clone();
    spawn_busy(app, "rprov", async move {
        for n in names {
            if let Err(e) = api.update_rule_provider(&n).await {
                let _ = tx.send(Msg::Toast(format!("{n}: {e}"), true));
            }
        }
        ctl.poke.notify_one();
    });
}

// ───────────── profiles ─────────────

pub fn add_profile(app: &mut App, url: String) {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        app.toast(t("profile-url-invalid"), true);
        return;
    }
    fetch_profile(app, String::new(), url, true);
}

fn fetch_profile(app: &mut App, name: String, url: String, is_new: bool) {
    let key = format!("p:{name}");
    if app.is_busy(&key) {
        return;
    }
    let tx = app.tx.clone();
    let ua = app.settings.v.user_agent.clone();
    app.toast(tf("profile-downloading", &[("profile", (if name.is_empty() { &url } else { &name }).into()), ("agent", (&ua).into())]), false);
    spawn_busy(app, &key, async move {
        let r = crate::profiles::fetch(&url, &ua).await.map_err(|e| format!("{e:#}"));
        let _ = tx.send(Msg::Fetched(name, is_new.then_some(url), r));
    });
}

pub fn on_fetched(app: &mut App, name: String, new_url: Option<String>, r: Result<crate::profiles::Fetched, String>) {
    let new = new_url.is_some();
    let f = match r {
        Ok(f) => f,
        Err(e) => {
            if !new {
                if let Some(p) = app.profiles.get_mut(&name) {
                    p.error = Some(e.clone());
                }
                let _ = app.profiles.save(&app.paths);
            }
            app.toast(format!("{}{e}", if name.is_empty() { String::new() } else { format!("{name}: ") }), true);
            return;
        }
    };
    let name = if let Some(url) = new_url {
        let name = app.profiles.unique_name(f.suggested_name.as_deref().unwrap_or("profile"));
        app.profiles.profiles.push(crate::profiles::Profile { name: name.clone(), url, interval_hours: 24, ..Default::default() });
        name
    } else {
        name
    };
    let paths = app.paths.clone();
    let Some(p) = app.profiles.get_mut(&name) else { return };
    if let Err(e) = crate::profiles::store(&paths, p, &f) {
        app.toast(e.to_string(), true);
        return;
    }
    let first = app.profiles.active.is_none();
    if first {
        app.profiles.active = Some(name.clone());
    }
    let _ = app.profiles.save(&app.paths);
    app.toast(tf("item-updated", &[("name", (&name).into())]), false);
    if first || app.profiles.active.as_deref() == Some(name.as_str()) {
        app.regenerate(true);
    }
    if new {
        app.pf.sel = app.profiles.profiles.len() - 1;
    }
}

pub fn update_profile(app: &mut App, idx: usize) {
    let Some(p) = app.profiles.profiles.get(idx) else { return };
    let (name, url) = (p.name.clone(), p.url.clone());
    fetch_profile(app, name, url, false);
}

pub fn update_all_profiles(app: &mut App) {
    for i in 0..app.profiles.profiles.len() {
        update_profile(app, i);
    }
}

pub fn update_due_profiles(app: &mut App) {
    let now = crate::time::now_secs();
    let due: Vec<usize> = app.profiles.profiles.iter().enumerate().filter(|(_, p)| p.due(now) && p.error.is_none()).map(|(i, _)| i).collect();
    for i in due {
        update_profile(app, i);
    }
}

pub fn use_profile(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else { return };
    let name = p.name.clone();
    if app.profiles.active.as_deref() == Some(name.as_str()) {
        app.toast(tf("profile-already-active", &[("profile", (&name).into())]), false);
        return;
    }
    if !app.paths.subscription(&name).exists() {
        app.toast(t("profile-not-downloaded"), true);
        return;
    }
    app.profiles.active = Some(name.clone());
    let _ = app.profiles.save(&app.paths);
    app.regenerate(true);
    app.toast(tf("profile-switched", &[("profile", (&name).into())]), false);
}

pub fn ask_delete_profile(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else { return };
    if app.profiles.active.as_deref() == Some(p.name.as_str()) {
        app.toast(t("profile-cant-delete-active"), true);
        return;
    }
    let name = p.name.clone();
    app.popup = Some(Popup::Confirm(Confirm {
        text: tf("confirm-delete-profile", &[("profile", (&name).into())]),
        note: None,
        action: Pending::DeleteProfile(name),
    }));
}

fn delete_profile(app: &mut App, name: &str) {
    app.profiles.profiles.retain(|p| p.name != name);
    let _ = std::fs::remove_file(app.paths.subscription(name));
    let _ = app.profiles.save(&app.paths);
    app.pf.sel = app.pf.sel.min(app.profiles.profiles.len().saturating_sub(1));
    app.toast(tf("item-deleted", &[("name", name.into())]), false);
}

pub fn edit_overrides(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else { return };
    let name = p.name.clone();
    let file = app.paths.overrides(&name);
    if !file.exists() {
        let _ = crate::paths::write_atomic(&file, crate::confgen::OVERRIDES_TEMPLATE.as_bytes());
    }
    app.external = Some(External::Editor { file, then: AfterEdit::Overrides(name) });
}

/// The active profile's custom rules in $EDITOR; saving regenerates and reloads.
pub fn edit_rules(app: &mut App) {
    let Some(name) = app.active_profile() else {
        app.toast(t("no-profile-yet"), true);
        return;
    };
    let file = app.paths.custom_rules(&name);
    if !file.exists() {
        let _ = crate::paths::write_atomic(&file, crate::confgen::RULES_TEMPLATE.as_bytes());
    }
    app.external = Some(External::Editor { file, then: AfterEdit::Rules(name) });
}

pub fn edit_settings(app: &mut App) {
    app.external = Some(External::Editor { file: app.paths.settings(), then: AfterEdit::Settings });
}

pub fn after_edit(app: &mut App, then: AfterEdit) {
    match then {
        AfterEdit::Rules(name) | AfterEdit::Overrides(name) => {
            if app.profiles.active.as_deref() == Some(name.as_str()) {
                app.regenerate(true);
                app.toast(t("reloaded"), false);
            }
        }
        AfterEdit::Settings => {
            app.settings.reload();
            for k in ["refresh", "theme", "language", "controller.address"] {
                app.apply_settings(k);
            }
            if app.settings.broken.is_some() {
                app.toast(t("settings-toml-has-an-error"), true);
            }
        }
    }
}

pub fn go(app: &mut App, s: Screen) {
    app.screen = s;
    app.popup = None;
    app.input = None;
    if s == Screen::Rules {
        app.ctl.want_rules.store(true, std::sync::atomic::Ordering::Relaxed);
        app.ctl.poke.notify_one();
    }
}
