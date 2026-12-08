//! What keys do: each action changes mihomo through the API or the files,
//! off the UI thread, and reports back with a message.

use std::time::Duration;

use serde_json::json;

use crate::app::{AfterEdit, App, Confirm, External, Msg, Pending, Popup, Screen};
use crate::core::Supervisor;
use crate::i18n::{t, tf};
use crate::live::short_err;
use crate::others::Risk;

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
    let Some(group) = app.groups.get(app.px.g).cloned() else {
        return;
    };
    let items = app.group_items(&group);
    let Some(node) = items.get(app.px.n).cloned() else {
        return;
    };
    let kind = app
        .proxies
        .get(&group)
        .map(|g| g.kind.clone())
        .unwrap_or_default();
    if kind != "Selector" {
        app.toast(
            tf(
                "group-picks-itself",
                &[("group", (&group).into()), ("type", (&kind).into())],
            ),
            true,
        );
        return;
    }
    if let Some(g) = app.proxies.get_mut(&group) {
        g.now = Some(node.clone());
    }
    let api = app.api.clone();
    let tx = app.tx.clone();
    let ctl = app.ctl.clone();
    tokio::spawn(async move {
        if let Err(e) = api.select(&group, &node).await {
            let _ = tx.send(Msg::Toast(e.to_string(), true));
        }
        ctl.poke.notify_one();
    });
}

pub fn test_group(app: &mut App) {
    if needs_core(app) {
        return;
    }
    let Some(group) = app.groups.get(app.px.g).cloned() else {
        return;
    };
    app.px.testing = Some(group.clone());
    let api = app.api.clone();
    let tx = app.tx.clone();
    let (url, timeout) = (
        app.settings.v.delay_url.clone(),
        app.settings.v.delay_timeout,
    );
    tokio::spawn(async move {
        if let Err(e) = api.group_delay(&group, &url, timeout).await {
            let _ = tx.send(Msg::Toast(e.to_string(), true));
        }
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
            Ok(pid
                .and_then(crate::core::proc_has_net_admin)
                .unwrap_or(false))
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
            api.patch_configs(json!({ "tun": { "enable": want } }))
                .await?;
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
            // TUN on or off shows in the header and the core card; a toast only
            // when another core (or another TUN or VPN) can put traffic through two proxies
            if want {
                let other_matters = app
                    .worst_other()
                    .is_some_and(|(_, r)| matches!(r, Risk::Tun | Risk::Local));
                if other_matters {
                    app.warn_other();
                } else if let Some(iface) = app.net.foreign_tun(&app.own_tun_device()) {
                    app.toast(tf("tun-double-proxy", &[("iface", (&iface).into())]), true);
                }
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
    restart_core(app);
}

// ───────────── core ─────────────

pub fn start_stop(app: &mut App) {
    if app.is_busy("core") {
        return;
    }
    if app.online || app.core.status.running {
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
        // nothing is downloaded: say where clashtop looked
        let why = core_missing(app);
        app.toast(why, true);
        return;
    };
    // another core on clashtop's ports: say who, and that f moves clashtop
    if !app.taken_by_others().is_empty() {
        app.warn_other();
        return;
    }
    // a taken port makes mihomo exit (or, worse, leaves another program answering)
    if let Some(m) = taken_port(app) {
        app.toast(m, true);
        return;
    }
    // another core elsewhere doesn't block the start, but it may matter now
    app.warn_other();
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
                    (
                        crate::core::ours_alive(sup, &bin.path, &paths),
                        crate::core::last_error(sup, &paths),
                        paths.core_log(),
                    )
                })
                .await;
                // success shows on the core card; only a failure gets a toast
                let msg = match check {
                    Ok((true, ..)) | Err(_) => None,
                    Ok((false, Some(err), _)) => Some(Msg::Toast(
                        tf("core-exited", &[("error", (&err).into())]),
                        true,
                    )),
                    Ok((false, None, log)) => {
                        let log = if sup == Supervisor::Systemd {
                            format!("journalctl --user -u {}", crate::core::UNIT)
                        } else {
                            crate::paths::Paths::pretty(&log)
                        };
                        Some(Msg::Toast(
                            tf("core-exited-see-log", &[("log", (&log).into())]),
                            true,
                        ))
                    }
                };
                if let Some(msg) = msg {
                    let _ = tx.send(msg);
                }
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

/// f: moves clashtop's mixed port and controller off ports another core (or,
/// while clashtop's core is stopped, any program) holds, to the next free
/// ones. Saves settings, rewrites the config and proxy.env, and starts or
/// restarts the core.
pub fn move_to_free_ports(app: &mut App) {
    if app.is_busy("core") {
        return;
    }
    let v = app.settings.v.clone();
    let bind = if v.bind.contains(':') {
        format!("[{}]", v.bind)
    } else {
        v.bind.clone()
    };
    let host = v
        .controller
        .rsplit_once(':')
        .map(|(h, _)| h.to_string())
        .unwrap_or_else(|| "127.0.0.1".into());
    let probe_host = if host == "localhost" {
        "127.0.0.1".to_string()
    } else {
        host.clone()
    };
    let [mp, cp] = app.ours().ports;
    let mut taken = app.taken_by_others();
    if !app.core.status.running {
        if crate::core::port_in_use(&format!("{bind}:{mp}")) {
            taken.push(mp);
        }
        if crate::core::port_in_use(&format!("{probe_host}:{cp}")) {
            taken.push(cp);
        }
    }
    if taken.is_empty() {
        let id = if app.others.is_empty() {
            "other-none-found"
        } else {
            "other-no-port-conflict"
        };
        app.toast(t(id), false);
        return;
    }
    let mut held: std::collections::HashSet<u16> = app
        .others
        .iter()
        .flat_map(|o| o.ports.iter().copied())
        .chain([mp, cp])
        .collect();
    let mut next = |p: u16, host: &str| -> Option<u16> {
        let mut n = p;
        loop {
            n = n.checked_add(1)?;
            if !held.contains(&n) && !crate::core::port_in_use(&format!("{host}:{n}")) {
                held.insert(n);
                return Some(n);
            }
        }
    };
    let nm = if taken.contains(&mp) {
        next(mp, &bind)
    } else {
        Some(mp)
    };
    let nc = if taken.contains(&cp) {
        next(cp, &probe_host)
    } else {
        Some(cp)
    };
    let (Some(nm), Some(nc)) = (nm, nc) else {
        app.toast(t("other-no-port-conflict"), true);
        return;
    };
    if nm != mp {
        app.settings_set_quiet("proxy.port", &nm.to_string());
    }
    if nc != cp {
        app.settings_set_quiet("controller.address", &format!("\"{host}:{nc}\""));
    }
    let _ = crate::confgen::write_proxy_env(&app.paths, &app.settings.v);
    app.restart_live();
    if app.core.status.running {
        restart_core(app);
    } else {
        start_core(app);
    }
    // after starting, so this toast is the one left showing
    let moved = tf(
        "other-moved",
        &[
            ("mixed", (&nm.to_string()).into()),
            ("api", (&nc.to_string()).into()),
        ],
    );
    app.toast(format!("{moved} · {}", t("other-source-again")), false);
}

/// The first of the core's ports something else already listens on, as a message.
fn taken_port(app: &App) -> Option<String> {
    let v = &app.settings.v;
    let proxy = format!(
        "{}:{}",
        if v.bind.contains(':') {
            format!("[{}]", v.bind)
        } else {
            v.bind.clone()
        },
        v.port
    );
    let ctrl_host = v
        .controller
        .rsplit_once(':')
        .map(|(h, _)| h.trim_matches(['[', ']']))
        .unwrap_or("");
    let local_ctrl = ctrl_host.is_empty()
        || ctrl_host == "localhost"
        || ctrl_host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    let mut checks = vec![(proxy, v.port.to_string(), "proxy.port")];
    if local_ctrl {
        let c = v.controller.replace("localhost", "127.0.0.1");
        let port = c.rsplit(':').next().unwrap_or("").to_string();
        checks.push((c, port, "controller.address"));
    }
    let (_, port, key) = checks
        .into_iter()
        .find(|(addr, ..)| crate::core::port_in_use(addr))?;
    let id = if app.net.wsl_mirrored {
        "port-in-use-mirrored"
    } else {
        "port-in-use"
    };
    Some(tf(id, &[("port", (&port).into()), ("key", key.into())]))
}

pub fn stop_core(app: &mut App) {
    let Some(bin) = app.core.bin.clone() else {
        return;
    };
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "core", async move {
        let r =
            tokio::task::spawn_blocking(move || crate::core::stop(sup, &bin.path, &paths)).await;
        let err = match r {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}")),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = err {
            let _ = tx.send(Msg::Toast(e, true));
        }
        let _ = tx.send(Msg::CoreActed);
    });
}

pub fn restart_core(app: &mut App) {
    let Some(bin) = app.core.bin.clone() else {
        app.toast(t("no-core-found"), true);
        return;
    };
    app.regenerate(false);
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "core", async move {
        let r =
            tokio::task::spawn_blocking(move || crate::core::restart(sup, &bin.path, &paths)).await;
        let err = match r {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}")),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = err {
            let _ = tx.send(Msg::Toast(e, true));
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
        let _ = tx.send(Msg::CoreActed);
    });
}

/// Why there is no core to start: a `core.path` that doesn't exist, or none anywhere.
pub fn core_missing(app: &App) -> String {
    match &app.settings.v.core_path {
        Some(p) => tf(
            "core-path-missing",
            &[("path", (&crate::paths::Paths::pretty(p)).into())],
        ),
        None => t("core-where-to-put"),
    }
}

// ───────────── updates ─────────────

/// Looks up clashtop's latest release for the settings button.
pub fn fetch_latest(app: &mut App) {
    if app.is_busy("latest") || !crate::update::enabled() {
        return;
    }
    let tx = app.tx.clone();
    let mirror = app.settings.v.mirror.clone();
    spawn_busy(app, "latest", async move {
        let r = crate::update::latest(&mirror)
            .await
            .map_err(|e| short_err(&e));
        let _ = tx.send(Msg::Latest(r));
    });
}

/// The settings button: check, then ask before updating, because the core
/// restarts and clashtop reopens.
pub fn update_clashtop(app: &mut App) {
    if !crate::update::enabled() {
        app.toast(t("update-packaged"), true);
        return;
    }
    if app.is_busy("update") || app.is_busy("relaunch") || app.is_busy("latest") {
        return;
    }
    match app.update.latest.clone() {
        Some(rel) if rel.is_newer() => {
            app.popup = Some(Popup::Confirm(Confirm {
                text: tf("update-confirm", &[("version", (&rel.tag).into())]),
                note: Some(t("update-confirm-note")),
                action: Pending::Update(rel),
            }));
        }
        Some(rel) => app.toast(
            tf("update-is-latest", &[("version", (&rel.tag).into())]),
            false,
        ),
        // not looked up yet, or the lookup failed: try again
        None => fetch_latest(app),
    }
}

/// Downloads and installs a release over this install; [`on_updated`]
/// takes it from there.
fn install_update(app: &mut App, rel: crate::update::Release) {
    if app.is_busy("update") {
        return;
    }
    let tx = app.tx.clone();
    spawn_busy(app, "update", async move {
        let r = async {
            let dir = crate::update::install_dir()?;
            let data = crate::update::download(&rel).await?;
            let tag = rel.tag.clone();
            let i = tokio::task::spawn_blocking(move || crate::update::install(&data, &tag, &dir))
                .await??;
            Ok::<_, anyhow::Error>(i)
        }
        .await
        .map_err(|e| format!("{} · {}", short_err(&e), t("update-manual-hint")));
        let _ = tx.send(Msg::Updated(r));
    });
}

/// The new files are in place. The new mihomo file has no capabilities, so
/// TUN is turned off (and saved off) before the core restarts on it: nothing
/// fails, and the new clashtop says in one toast what to do. Then the core
/// restarts if it runs the bundled mihomo, and clashtop relaunches.
pub fn on_updated(app: &mut App, r: Result<crate::update::Installed, String>) {
    let mut i = match r {
        Ok(i) => i,
        Err(e) => return app.toast(e, true),
    };
    let bin = i.dir.join("mihomo");
    let ours = app.core.bin.as_ref().is_some_and(|b| b.path == bin);
    let had_caps = app.core.cap_file == Some(true) || app.core.cap_proc == Some(true);
    i.note = crate::update::CapNote::decide(i.core.is_some(), ours, app.settings.v.tun, had_caps);
    if i.note == crate::update::CapNote::TunOff {
        app.settings_set_quiet("tun", "false");
        app.regenerate(false);
    }
    if !(i.core.is_some() && ours && app.core.status.running) {
        app.relaunch = Some(i);
        return;
    }
    let (sup, paths) = (app.core.sup, app.paths.clone());
    let tx = app.tx.clone();
    spawn_busy(app, "relaunch", async move {
        // the new files are in place whether or not the restart works; the new
        // clashtop shows the core's state either way
        let _ = tokio::task::spawn_blocking(move || crate::core::restart(sup, &bin, &paths)).await;
        let _ = tx.send(Msg::Relaunch(i));
    });
}

/// In the new clashtop, right after an update: one neutral toast with the
/// result and, when TUN needs the capability again, how to grant it.
pub fn after_update(app: &mut App, a: crate::app::AfterUpdate) {
    let mut parts = vec![tf(
        "updated-from",
        &[
            ("from", (&format!("v{}", a.from)).into()),
            ("to", (&format!("v{}", crate::update::CURRENT)).into()),
        ],
    )];
    match a.note {
        crate::update::CapNote::TunOff => {
            parts.push(t("update-tun-turned-off"));
            parts.push(t("update-grant-again"));
        }
        crate::update::CapNote::Grant => parts.push(t("update-grant-for-tun")),
        crate::update::CapNote::None => {}
    }
    app.toast(parts.join(" · "), false);
}

// ───────────── connections ─────────────

pub fn close_selected(app: &mut App) {
    if needs_core(app) {
        return;
    }
    let list = app.conn_list();
    let Some(r) = list.get(app.cn.sel) else {
        return;
    };
    let id = r.c.id.clone();
    app.conns.retain(|c| c.c.id != id);
    let api = app.api.clone();
    let tx = app.tx.clone();
    tokio::spawn(async move {
        if let Err(e) = api.close_connection(&id).await {
            let _ = tx.send(Msg::Toast(e.to_string(), true));
        }
    });
}

pub fn close_all(app: &mut App, confirmed: bool) {
    if needs_core(app) {
        return;
    }
    let n = app.conns.len();
    if !confirmed && app.settings.v.confirm_close_all {
        app.popup = Some(Popup::Confirm(Confirm {
            text: tf("confirm-close-all-question", &[("count", n.into())]),
            note: None,
            action: Pending::CloseAll,
        }));
        return;
    }
    app.conns.clear();
    let api = app.api.clone();
    let tx = app.tx.clone();
    tokio::spawn(async move {
        if let Err(e) = api.close_all().await {
            let _ = tx.send(Msg::Toast(e.to_string(), true));
        }
    });
}

pub fn run_pending(app: &mut App, p: Pending) {
    match p {
        Pending::StopCore => stop_core(app),
        Pending::Update(rel) => install_update(app, rel),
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
        app.rule_providers
            .get(app.rl.psel)
            .map(|p| vec![p.name.clone()])
            .unwrap_or_default()
    };
    if names.is_empty() {
        return;
    }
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
    spawn_busy(app, &key, async move {
        let r = crate::profiles::fetch(&url, &ua)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(Msg::Fetched(name, is_new.then_some(url), r));
    });
}

pub fn on_fetched(
    app: &mut App,
    name: String,
    new_url: Option<String>,
    r: Result<crate::profiles::Fetched, String>,
) {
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
            app.toast(
                format!(
                    "{}{e}",
                    if name.is_empty() {
                        String::new()
                    } else {
                        format!("{name}: ")
                    }
                ),
                true,
            );
            return;
        }
    };
    let name = if let Some(url) = new_url {
        let name = app
            .profiles
            .unique_name(f.suggested_name.as_deref().unwrap_or("profile"));
        app.profiles.profiles.push(crate::profiles::Profile {
            name: name.clone(),
            url,
            interval_hours: 24,
            ..Default::default()
        });
        name
    } else {
        name
    };
    let paths = app.paths.clone();
    let Some(p) = app.profiles.get_mut(&name) else {
        return;
    };
    if let Err(e) = crate::profiles::store(&paths, p, &f) {
        app.toast(e.to_string(), true);
        return;
    }
    let first = app.profiles.active.is_none();
    if first {
        app.profiles.active = Some(name.clone());
    }
    let _ = app.profiles.save(&app.paths);
    if first || app.profiles.active.as_deref() == Some(name.as_str()) {
        app.regenerate(true);
    }
    if new {
        app.pf.sel = app.profiles.profiles.len() - 1;
    }
}

pub fn update_profile(app: &mut App, idx: usize) {
    let Some(p) = app.profiles.profiles.get(idx) else {
        return;
    };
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
    let due: Vec<usize> = app
        .profiles
        .profiles
        .iter()
        .enumerate()
        .filter(|(_, p)| p.due(now) && p.error.is_none())
        .map(|(i, _)| i)
        .collect();
    for i in due {
        update_profile(app, i);
    }
}

pub fn use_profile(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else {
        return;
    };
    let name = p.name.clone();
    if app.profiles.active.as_deref() == Some(name.as_str()) {
        app.toast(
            tf("profile-already-active", &[("profile", (&name).into())]),
            true,
        );
        return;
    }
    if !app.paths.subscription(&name).exists() {
        app.toast(t("profile-not-downloaded"), true);
        return;
    }
    app.profiles.active = Some(name.clone());
    let _ = app.profiles.save(&app.paths);
    app.regenerate(true);
}

pub fn ask_delete_profile(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else {
        return;
    };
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
    app.pf.sel = app
        .pf
        .sel
        .min(app.profiles.profiles.len().saturating_sub(1));
}

pub fn edit_overrides(app: &mut App) {
    let Some(p) = app.profiles.profiles.get(app.pf.sel) else {
        return;
    };
    let name = p.name.clone();
    let file = app.paths.overrides(&name);
    if !file.exists() {
        let _ = crate::paths::write_atomic(&file, crate::confgen::OVERRIDES_TEMPLATE.as_bytes());
    }
    app.external = Some(External::Editor {
        file,
        then: AfterEdit::Overrides(name),
    });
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
    app.external = Some(External::Editor {
        file,
        then: AfterEdit::Rules(name),
    });
}

pub fn edit_settings(app: &mut App) {
    app.external = Some(External::Editor {
        file: app.paths.settings(),
        then: AfterEdit::Settings,
    });
}

pub fn after_edit(app: &mut App, then: AfterEdit) {
    match then {
        AfterEdit::Rules(name) | AfterEdit::Overrides(name) => {
            if app.profiles.active.as_deref() == Some(name.as_str()) {
                app.regenerate(true);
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
        app.ctl
            .want_rules
            .store(true, std::sync::atomic::Ordering::Relaxed);
        app.ctl.poke.notify_one();
    }
}
