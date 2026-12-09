//! Screen 1: traffic graph, core, profile, proxy groups, network, top hosts.

use crossterm::event::KeyCode;

use crate::app::{App, Click, Screen};
use crate::core::Source;
use crate::i18n::{t, tf};
use crate::platform::Kind;
use crate::text::{self, fmt_bytes, fmt_speed, fmt_uptime, nice_max};

use super::canvas::{BoxOpts, Canvas, Part, on_all, p, pb};
use super::{Kv, Val, delay_cell, key, kv, kv_lines, mode_color, spin, ttl};

pub fn draw(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let th = ((h as f64 * 0.42).round() as u16).clamp(7, 22);
    traffic(g, app, x, y, w, th);
    let by = y + th as i32;
    let bh = h - th;
    let ch = if bh >= 20 {
        (bh - 8).clamp(5, 12)
    } else {
        ((bh as f64 * 0.6).ceil() as u16).clamp(5, 12)
    }
    .min(bh);
    if w >= 100 {
        let lw = (w as f64 * 0.36).round() as u16;
        let mw = (w as f64 * 0.31).round() as u16;
        let rw = w - lw - mw;
        core_card(g, app, x, by, lw, ch);
        profile_mini(g, app, x, by + ch as i32, lw, bh - ch);
        groups_mini(g, app, x + lw as i32, by, mw, bh);
        net_card(g, app, x + (lw + mw) as i32, by, rw, ch);
        top_hosts(g, app, x + (lw + mw) as i32, by + ch as i32, rw, bh - ch);
    } else {
        let lw = w / 2;
        let rw = w - lw;
        core_card(g, app, x, by, lw, ch);
        profile_mini(g, app, x, by + ch as i32, lw, bh - ch);
        groups_mini(g, app, x + lw as i32, by, rw, ch);
        net_card(g, app, x + lw as i32, by + ch as i32, rw, bh - ch);
    }
}

fn traffic(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let shared = app.settings.v.traffic_shared;
    let scale_seg = on_all(
        vec![
            pb("S", g.t.hi),
            p(
                format!(
                    " {}",
                    t(if shared {
                        "shared-scale"
                    } else {
                        "separate-scales"
                    })
                ),
                g.t.fg,
            ),
        ],
        Click::Key(KeyCode::Char('S')),
    );
    let rate_seg = vec![
        pb("- ", g.t.hi).on(Click::Key(KeyCode::Char('-'))),
        p(app.refresh_label(), g.t.fg),
        pb(" +", g.t.hi).on(Click::Key(KeyCode::Char('+'))),
    ];
    let col = g.t.box_traffic;
    g.boxed(
        x,
        y,
        w,
        h,
        col,
        &ttl(g, &t("traffic"), None),
        BoxOpts {
            right: vec![scale_seg, rate_seg],
            ..Default::default()
        },
    );
    let (ix, iy, iw, ih) = (x + 1, y + 1, w as usize - 2, h as usize - 2);
    let sw = if w >= 100 { 26 } else { 21 };
    let gw = iw.saturating_sub(sw + 1);
    for j in 0..ih {
        g.put_char(ix + gw as i32, iy + j as i32, '│', g.t.div);
    }
    // junctions only over a plain border line, never over a title or setting label
    if g.symbol_at(ix + gw as i32, y) == "─" {
        g.put_char(ix + gw as i32, y, '┬', col);
    }
    if g.symbol_at(ix + gw as i32, y + h as i32 - 1) == "─" {
        g.put_char(ix + gw as i32, y + h as i32 - 1, '┴', col);
    }
    // upload above the middle line growing up, download below growing down; download gets the odd row
    let hd = ih.div_ceil(2);
    let hu = ih - hd;
    let span = 2 * gw;
    let up: Vec<f64> = app.hist_up.iter().copied().collect();
    let down: Vec<f64> = app.hist_down.iter().copied().collect();
    let tail_max = |v: &[f64]| v.iter().rev().take(span).copied().fold(0.0, f64::max);
    let (pd, pu) = (tail_max(&down), tail_max(&up));
    let floor = 64.0 * 1024.0;
    let both = nice_max(pd.max(pu), floor, 1024.0);
    let max_d = if shared {
        both
    } else {
        nice_max(pd, floor, 1024.0)
    };
    let max_u = if shared {
        both
    } else {
        nice_max(pu, floor, 1024.0)
    };
    let (gu, gd) = (g.t.g_up, g.t.g_down);
    g.graph(ix, iy, gw, hu, &up, max_u, &gu, false);
    g.graph(ix, iy + hu as i32, gw, hd, &down, max_d, &gd, true);
    g.tx(
        ix + 1,
        iy,
        &format!("▲ {}", fmt_speed(max_u)),
        g.t.gtext,
        false,
    );
    g.tx(
        ix + 1,
        iy + ih as i32 - 1,
        &format!("▼ {}", fmt_speed(max_d)),
        g.t.gtext,
        false,
    );
    let secs = (gw as u64 * 2 * app.settings.v.refresh_ms) / 1000;
    let axis = format!("{}m{:02}s", secs / 60, secs % 60);
    g.tx(
        ix + gw as i32 - text::width(&axis) as i32 - 1,
        iy + ih as i32 - 1,
        &axis,
        g.t.gtext,
        false,
    );

    let sx = ix + gw as i32 + 2;
    let sww = sw.saturating_sub(3);
    let (cu, cd) = (
        crate::theme::grad(&g.t.g_up, 1.0),
        crate::theme::grad(&g.t.g_down, 1.0),
    );
    let last = |v: &[f64]| v.last().copied().unwrap_or(0.0);
    let s = Side { x: sx, w: sww };
    s.draw(
        g,
        iy,
        hu,
        ("▲", "upload", cu),
        [last(&up), app.peak_up, app.traffic.up_total as f64],
    );
    s.draw(
        g,
        iy + hu as i32,
        hd,
        ("▼", "download", cd),
        [last(&down), app.peak_down, app.traffic.down_total as f64],
    );
}

/// The figures beside one half of the traffic graph, as many rows as fit.
struct Side {
    x: i32,
    w: usize,
}

impl Side {
    fn draw(
        &self,
        g: &mut Canvas,
        y0: i32,
        rows: usize,
        head: (&str, &str, crate::theme::Rgb),
        [val, peak, total]: [f64; 3],
    ) {
        let (sx, sww) = (self.x, self.w);
        let (arrow, label, color) = head;
        if rows > 0 {
            g.line(
                sx,
                y0,
                sww,
                &[pb(format!("{arrow} "), color), pb(t(label), g.t.title)],
            );
        }
        if rows > 1 {
            g.line(
                sx,
                y0 + 1,
                sww,
                &[pb(format!("  {}", fmt_speed(val)), g.t.title)],
            );
        }
        for (i, (id, v)) in [("peak", fmt_speed(peak)), ("total", fmt_bytes(total, 2))]
            .into_iter()
            .enumerate()
        {
            let yy = y0 + 2 + i as i32;
            if rows > 2 + i {
                g.tx(
                    sx,
                    yy,
                    &text::fit_left(
                        &format!("  {}", t(id)),
                        sww.saturating_sub(text::width(&v) + 1),
                    ),
                    g.t.dim,
                    false,
                );
                g.rline(sx, yy, sww, &[p(v, g.t.fg)]);
            }
        }
    }
}

fn core_card(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let c = &app.core;
    let busy = app.is_busy("core");
    let right: Vec<Part> = if busy {
        vec![p(
            format!(
                "{} {}",
                spin(app),
                t(if app.online { "restarting" } else { "starting" })
            ),
            g.t.warn,
        )]
    } else if !app.online {
        vec![p(format!("○ {}", t("stopped")), g.t.err)]
    } else {
        let sup = match c.sup {
            crate::core::Supervisor::Systemd => "systemd".to_string(),
            crate::core::Supervisor::Background => t("background"),
        };
        let bg = c.sup == crate::core::Supervisor::Background;
        vec![
            p(format!("● {}", t("running")), g.t.ok),
            p(format!(" · {sup}"), if bg { g.t.warn } else { g.t.dim }),
        ]
    };
    // while another core holds clashtop's ports, f takes r's place
    let blocked = !app.taken_by_others().is_empty();
    let bottom = vec![
        key(g, "s", if app.online { "stop" } else { "start" }),
        if blocked {
            key(g, "f", "free-ports")
        } else {
            key(g, "r", "restart")
        },
        key(g, "T", "=tun"),
    ];
    if app.worst_other().is_some() {
        // the card shows the other core's tag; a click repeats its warning
        g.hit(x, y, w as usize, h as usize, Click::Key(KeyCode::Char('w')));
    }
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_core,
        &ttl(g, &t("core"), None),
        BoxOpts {
            right: vec![right],
            bottom,
            ..Default::default()
        },
    );

    let version_row = match (&c.bin, app.online) {
        (_, true) => vec![
            pb(app.version.clone(), g.t.title),
            p(format!(" · {}", crate::core::arch_name()), g.t.dim),
        ],
        (Some(_), false) => vec![
            pb(c.version.clone().unwrap_or_else(|| "?".into()), g.t.title),
            p(format!(" · {}", t("installed")), g.t.dim),
        ],
        (None, false) => vec![p(t("core-not-found"), g.t.warn)],
    };
    let uptime = match (app.online, c.status.since) {
        (true, Some(since)) => vec![
            p(
                fmt_uptime((crate::time::now_secs() - since).max(0) as u64),
                g.t.fg,
            ),
            p(format!("  pid {}", c.status.pid.unwrap_or(0)), g.t.dim),
        ],
        _ => vec![p("—", g.t.dim)],
    };
    let mem = app.memory as f64 / 1048576.0;
    let mode = app.mode();
    let tun_row = if app.is_busy("tun") {
        vec![p(format!("{} {}", spin(app), t("switching")), g.t.warn)]
    } else if !app.online {
        vec![
            p(format!("○ {}", t("off")), g.t.dim),
            p(format!(" · {}", t("core-stopped")), g.t.dim),
        ]
    } else if app.tun_on() {
        let stack = app
            .configs
            .as_ref()
            .map(|c| c.tun.stack.to_lowercase())
            .unwrap_or_default();
        vec![
            p(format!("● {}", t("on")), g.t.ok),
            p(format!(" · {stack}"), g.t.fg),
        ]
    } else if app.tun_failed || app.settings.v.tun {
        vec![
            p(format!("✗ {}", t("failed")), g.t.err),
            p(format!("  {} ", t("press")), g.t.dim),
            pb("T", g.t.hi),
        ]
    } else {
        vec![
            p(format!("○ {}", t("off")), g.t.dim),
            p(format!("   {} ", t("turn-on-with")), g.t.dim),
            pb("T", g.t.hi),
        ]
    };
    let caps = if crate::core::is_root() {
        vec![p("✓ root", g.t.ok)]
    } else if c.cap_proc == Some(true) {
        vec![
            p("✓ cap_net_admin", g.t.ok),
            p(format!(" ({})", t("file-caps")), g.t.dim),
        ]
    } else if c.cap_file == Some(true) {
        vec![
            p(t("granted-on-file"), g.t.warn),
            p(format!(" · {}", t("restart-core-to-apply")), g.t.dim),
        ]
    } else {
        vec![p(format!("✗ {}", t("missing")), g.t.err)]
    };
    let env = if crate::confgen::env_exported(&app.settings.v) {
        vec![
            p(format!("● {}", t("exported")), g.t.ok),
            p(" · proxy.env", g.t.fg),
        ]
    } else {
        vec![
            p("○ proxy.env", g.t.dim),
            p(format!(" · {}", t("not-in-this-shell")), g.t.dim),
        ]
    };
    let service = if c.status.running && c.sup == crate::core::Supervisor::Background {
        kv(
            "service",
            vec![
                p(t("background"), g.t.warn),
                p(format!(" · {}", t("no-restart-on-crash")), g.t.dim),
            ],
            2,
        )
    } else if c.bin.as_ref().is_some_and(|b| b.source == Source::External) {
        kv(
            "core",
            vec![p(
                crate::paths::Paths::pretty(
                    &c.bin.as_ref().map(|b| b.path.clone()).unwrap_or_default(),
                ),
                g.t.dim,
            )],
            5,
        )
    } else {
        None
    };
    let ctrl_port = app
        .settings
        .v
        .controller
        .rsplit(':')
        .next()
        .unwrap_or("")
        .to_string();
    // the value column is w - 4 - 10 cells wide; the tag must fit it uncut
    let other = other_tag(g, app, (w as usize).saturating_sub(14));
    let rows = vec![
        kv("=mihomo", version_row, 0),
        kv("uptime", uptime, 3),
        Some(Kv {
            label: t("memory"),
            val: Val::Meter {
                frac: mem / 160.0,
                text: format!("{mem:.1} MiB"),
            },
            pri: 2,
        }),
        None,
        kv(
            "mode",
            vec![
                pb(crate::actions::mode_name(&mode), mode_color(g, &mode)),
                p(format!("   {} ", t("change-with")), g.t.dim),
                pb("m", g.t.hi),
            ],
            1,
        ),
        kv("=tun", tun_row, 0),
        kv("caps", caps, 1),
        kv("env-proxy", env, 3),
        service,
        other,
        kv(
            "ports",
            vec![
                p(format!("{} ", t("mixed")), g.t.dim),
                p(app.settings.v.port.to_string(), g.t.fg),
                p("  api ", g.t.dim),
                p(ctrl_port, g.t.fg),
            ],
            4,
        ),
    ];
    kv_lines(g, x + 2, y + 1, w as usize - 4, h as usize - 2, rows, 10);
}

/// The core card's row about another core: `! FlClash · :7890`. The last
/// word (taken port, TUN, pid or ok) is never cut; a long name is shortened.
pub fn other_tag(g: &Canvas, app: &App, vw: usize) -> Option<Kv> {
    use crate::others::Risk;
    let (o, risk) = app.worst_other()?;
    let ours = app.ours();
    let col = match risk {
        Risk::Ports(_) => g.t.err,
        Risk::Ok => g.t.dim,
        _ => g.t.warn,
    };
    let (head, tail) = o.tag(&ours, vw);
    kv(o.label(&ours), vec![p(head, col), p(tail, g.t.dim)], 1)
}

fn usage_meter(g: &mut Canvas, x: i32, y: i32, w: usize, used: u64, total: u64) {
    let gib = |b: u64| b as f64 / 1073741824.0;
    let txt = if total > 0 {
        format!(" {:.1}/{:.0} GiB", gib(used), gib(total))
    } else {
        format!(" {:.1} GiB", gib(used))
    };
    let mw = w.saturating_sub(text::width(&txt)).max(4);
    let stops = g.t.g_meter;
    g.meter(
        x,
        y,
        mw,
        if total > 0 {
            used as f64 / total as f64
        } else {
            0.0
        },
        Some(&stops),
        None,
    );
    g.tx(
        x + mw as i32,
        y,
        &text::fit_left(&txt, w.saturating_sub(mw)),
        g.t.fg,
        false,
    );
}

pub fn expiry_parts(g: &Canvas, expire: Option<i64>) -> Vec<Part> {
    match expire {
        None => vec![p(t("no-expiry"), g.t.dim)],
        Some(e) => {
            let days = (e - crate::time::now_secs()).div_euclid(86400);
            let c = if days < 0 {
                g.t.err
            } else if days < 14 {
                g.t.warn
            } else {
                g.t.fg
            };
            let rest = if days >= 0 {
                tf("days-left-short", &[("count", days.into())])
            } else {
                tf("expired-days-ago", &[("count", (-days).into())])
            };
            vec![p(crate::time::date(e), g.t.fg), p(format!(" · {rest}"), c)]
        }
    }
}

pub fn ago(secs: Option<i64>) -> String {
    match secs {
        None => t("never"),
        Some(s) => tf(
            "time-ago",
            &[(
                "age",
                (&text::fmt_age((crate::time::now_secs() - s) as f64)).into(),
            )],
        ),
    }
}

fn profile_mini(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    if h < 3 {
        return;
    }
    let act = app.profiles.active();
    let right = act.map(|p0| {
        vec![p(
            tf(
                "every-interval",
                &[("interval", (&format!("{}h", p0.interval_hours)).into())],
            ),
            g.t.fg,
        )]
    });
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_profile,
        &ttl(g, &t("profile"), Some(3)),
        BoxOpts {
            right: right.into_iter().collect(),
            ..Default::default()
        },
    );
    let (ix, iw, ih) = (x + 2, w as usize - 4, h as usize - 2);
    let Some(pr) = act else {
        g.line(ix, y + 1, iw, &[p(t("no-profile-yet"), g.t.dim)]);
        if ih > 1 {
            g.line(
                ix,
                y + 2,
                iw,
                &[
                    pb("3", g.t.hi),
                    p(format!(" {} ", t("then")), g.t.dim),
                    pb("a", g.t.hi),
                    p(format!(" {}", t("adds-a-subscription")), g.t.dim),
                ],
            );
        }
        return;
    };
    if ih > 0 {
        g.line(
            ix,
            y + 1,
            iw,
            &[p("● ", g.t.ok), pb(pr.name.clone(), g.t.title)],
        );
    }
    if ih > 1 {
        usage_meter(g, ix, y + 2, iw, pr.used(), pr.total);
    }
    if ih > 2 {
        let mut parts = vec![p(format!("{} ", t("expires")), g.t.dim)];
        parts.extend(expiry_parts(g, pr.expire));
        g.line(ix, y + 3, iw, &parts);
    }
    if ih > 3 {
        let parts = match &pr.error {
            Some(e) => vec![p(format!("✗ {e}"), g.t.err)],
            None => vec![
                p(format!("{} ", t("updated")), g.t.dim),
                p(ago(pr.updated), g.t.fg),
            ],
        };
        g.line(ix, y + 4, iw, &parts);
    }
    let mut yy = y + 6;
    for o in &app.profiles.profiles {
        if Some(&o.name) == app.profiles.active.as_ref() {
            continue;
        }
        if yy >= y + h as i32 - 1 {
            break;
        }
        let gib = |b: u64| b as f64 / 1073741824.0;
        let st = match &o.error {
            Some(_) => p(format!("✗ {}", t("failed")), g.t.err),
            None if o.total > 0 => p(
                format!("{:.0}/{:.0} GiB", gib(o.used()), gib(o.total)),
                g.t.dim,
            ),
            None => p(String::new(), g.t.dim),
        };
        g.tx(ix, yy, "○ ", g.t.dim, false);
        g.line(
            ix + 2,
            yy,
            iw.saturating_sub(16),
            &[p(o.name.clone(), g.t.fg)],
        );
        g.rline(ix + iw as i32 - 14, yy, 14, &[st]);
        yy += 1;
    }
}

/// Which groups fit: MATCH's group and where it points first, then by
/// session traffic, then subscription order; idle groups that just follow
/// the default collapse into one summary line.
fn dash_groups(app: &App, rows: usize) -> (Vec<String>, usize, usize, String) {
    let groups: Vec<String> = app
        .groups
        .iter()
        .filter(|g| *g != "GLOBAL")
        .cloned()
        .collect();
    if groups.len() <= rows {
        return (groups, 0, 0, String::new());
    }
    let m = app.match_policy().unwrap_or_default();
    let def = app.path_of(&m).get(1).cloned().unwrap_or_else(|| m.clone());
    let traffic = |n: &str| app.group_traffic.get(n).copied().unwrap_or(0);
    let core: Vec<String> = groups
        .iter()
        .filter(|g| **g == m || **g == def)
        .cloned()
        .collect();
    let now_of = |n: &str| {
        app.proxies
            .get(n)
            .and_then(|p| p.now.clone())
            .unwrap_or_default()
    };
    let followers: Vec<String> = groups
        .iter()
        .filter(|g| !core.contains(g) && now_of(g) == def && traffic(g) == 0)
        .cloned()
        .collect();
    let mut rest: Vec<(String, u64, usize)> = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| !core.contains(g) && !followers.contains(g))
        .map(|(i, g)| (g.clone(), traffic(g), i))
        .collect();
    rest.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    let mut all = core;
    all.extend(rest.into_iter().map(|e| e.0));
    let room = rows.saturating_sub(1);
    let hidden = all.len().saturating_sub(room);
    all.truncate(room);
    (all, followers.len(), hidden, def)
}

fn groups_mini(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let n = app.groups.iter().filter(|g| *g != "GLOBAL").count();
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_proxy,
        &ttl(g, &t("proxy-groups"), Some(2)),
        BoxOpts {
            right: vec![vec![p(tf("count-groups", &[("count", n.into())]), g.t.fg)]],
            ..Default::default()
        },
    );
    let (ix, iw, ih) = (x + 2, w as usize - 4, h as usize - 2);
    if !app.online {
        g.line(ix, y + 1, iw, &[p(t("core-stopped"), g.t.dim)]);
        return;
    }
    let nw = 10.min(iw / 3).max(6);
    let tw = if iw >= 44 { 9 } else { 0 };
    let dw = 7;
    let cw = iw.saturating_sub(nw + tw + dw + 2);
    let (list, follow, hidden, def) = dash_groups(app, ih);
    let mut yy = y + 1;
    for name in &list {
        let Some(pr) = app.proxies.get(name) else {
            continue;
        };
        if let Some(gi) = app.groups.iter().position(|n| n == name) {
            g.hit(x + 1, yy, w as usize - 2, 1, Click::OpenGroup(gi));
        }
        g.tx_fit(ix, yy, name, nw, g.t.title, true);
        if tw > 0 {
            g.tx_fit(ix + nw as i32, yy, &pr.kind, tw, g.t.dim, false);
        }
        let now = pr.now.clone().unwrap_or_default();
        let is_group = app.proxies.get(&now).is_some_and(|p| p.is_group());
        g.line(
            ix + (nw + tw) as i32,
            yy,
            cw,
            &[
                p("→ ", g.t.dim),
                p(now.clone(), if is_group { g.t.accent2 } else { g.t.fg }),
            ],
        );
        delay_cell(g, ix + (iw - dw) as i32, yy, dw, app.delay_of(&now));
        yy += 1;
    }
    if follow > 0 || hidden > 0 {
        let mut parts = vec![p("+", g.t.dim)];
        if follow > 0 {
            parts.push(p(follow.to_string(), g.t.fg));
            parts.push(p(
                format!(" {}", tf("group-follows", &[("group", (&def).into())])),
                g.t.dim,
            ));
        }
        if follow > 0 && hidden > 0 {
            parts.push(p(" · ", g.t.dim));
        }
        if hidden > 0 {
            parts.push(p(hidden.to_string(), g.t.fg));
            parts.push(p(format!(" {}", t("more")), g.t.dim));
        }
        g.hit(x + 1, yy, w as usize - 2, 1, Click::Screen(Screen::Proxies));
        g.line(ix, yy, iw.saturating_sub(6), &parts);
        g.rline(ix, yy, iw, &[p("²", g.t.hi), p(t("all"), g.t.fg)]);
    }
}

fn net_card(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    if h < 3 {
        return;
    }
    let n = &app.net;
    let v = &app.settings.v;
    let env_row = kv(
        "env-file",
        vec![
            p("● proxy.env", g.t.ok),
            p(format!(" · :{}", v.port), g.t.dim),
        ],
        if app.platform == Kind::Wsl { 1 } else { 3 },
    );
    let routing = if !app.online {
        vec![p(t("nothing-is-proxied"), g.t.err)]
    } else if app.tun_on() {
        vec![p(t("all-traffic-via-tun"), g.t.fg)]
    } else {
        vec![p(t("http-proxy-apps-only"), g.t.warn)]
    };
    let iface_row = |g: &Canvas| {
        let kind = if n.wireless { t("wifi") } else { t("ethernet") };
        kv(
            "iface",
            vec![
                pb(n.iface.clone(), g.t.title),
                p(format!(" · {kind}"), g.t.dim),
            ],
            0,
        )
    };
    // another proxy's TUN (in mirrored WSL, often the Windows client's) or a VPN
    let foreign = n.foreign_tun(&app.own_tun_device());
    let tunnels = if let Some(iface) = &foreign {
        let what = if n.wsl_mirrored {
            t("windows-tun-or-vpn")
        } else {
            t("another-tun-or-vpn")
        };
        Some(Kv {
            label: t("vpn"),
            val: Val::Parts(vec![
                p(format!("! {iface}"), g.t.warn),
                p(format!(" · {what}"), g.t.dim),
            ]),
            pri: 1,
        })
    } else if !n.tunnels.is_empty() {
        Some(Kv {
            label: t("vpn"),
            val: Val::Parts(vec![
                p(format!("! {}", n.tunnels.join(", ")), g.t.warn),
                p(format!(" · {}", t("may-conflict-with-tun")), g.t.dim),
            ]),
            pri: 2,
        })
    } else {
        None
    };
    let dns_row = || {
        let note = if n.dns_tunnel() {
            format!(" ({})", t("dns-tunnelling"))
        } else if n.dns.starts_with("127.0.0.53") {
            " (resolved)".to_string()
        } else {
            String::new()
        };
        kv("=dns", vec![p(n.dns.clone(), g.t.fg), p(note, g.t.dim)], 3)
    };
    let (title, right, rows) = match app.platform {
        Kind::Wsl => {
            let mode = match n.wsl_mode.as_str() {
                "nat" | "" => "NAT".to_string(),
                m => m.to_string(),
            };
            let address = kv(
                if n.iface.is_empty() {
                    "iface"
                } else {
                    "address"
                },
                vec![
                    p(format!("{} ", n.iface), g.t.dim),
                    p(n.address.clone(), g.t.fg),
                ],
                1,
            );
            let rows = if n.wsl_mirrored {
                // Windows and WSL share localhost and ports; the gateway is the LAN's, not Windows'
                let loopback = matches!(v.bind.as_str(), "127.0.0.1" | "::1" | "0.0.0.0" | "::");
                vec![
                    kv(
                        "distro",
                        vec![
                            p(n.distro.clone(), g.t.fg),
                            p(format!(" · {}", n.kernel), g.t.dim),
                        ],
                        3,
                    ),
                    kv(
                        "network",
                        vec![
                            pb(mode.clone(), g.t.title),
                            p(
                                format!(" · {}", t("localhost-shared-with-windows")),
                                g.t.dim,
                            ),
                        ],
                        0,
                    ),
                    address,
                    kv(
                        "gateway",
                        vec![p(n.gateway.clone(), g.t.fg), p(" (lan)", g.t.dim)],
                        2,
                    ),
                    dns_row(),
                    tunnels,
                    None,
                    loopback.then(|| Kv {
                        label: "windows".into(),
                        val: Val::Parts(vec![
                            p(format!("127.0.0.1:{}", v.port), g.t.fg),
                            p(format!(" · {}", t("windows-apps-can-use-it")), g.t.dim),
                        ]),
                        pri: 2,
                    }),
                    env_row,
                    kv("routing", routing, 0),
                ]
            } else {
                vec![
                    kv(
                        "distro",
                        vec![
                            p(n.distro.clone(), g.t.fg),
                            p(format!(" · {}", n.kernel), g.t.dim),
                        ],
                        2,
                    ),
                    kv(
                        "network",
                        vec![
                            pb(mode.clone(), g.t.title),
                            p(format!(" · {}", t("mirrored-off")), g.t.dim),
                        ],
                        0,
                    ),
                    address,
                    kv(
                        "=windows",
                        vec![
                            p(n.gateway.clone(), g.t.fg),
                            p(format!(" ({})", t("gateway")), g.t.dim),
                        ],
                        2,
                    ),
                    dns_row(),
                    tunnels,
                    None,
                    env_row,
                    kv("=no_proxy", vec![p(v.no_proxy.join(","), g.t.fg)], 4),
                    kv("routing", routing, 0),
                ]
            };
            ("wsl2".to_string(), vec![pb(mode, g.t.title)], rows)
        }
        Kind::Desktop | Kind::Server => {
            let desk = app.platform == Kind::Desktop;
            let host_extra = if desk {
                n.desktop.clone()
            } else {
                format!("kernel {}", n.kernel)
            };
            let local = matches!(v.bind.as_str(), "127.0.0.1" | "::1");
            let mut rows = vec![
                kv(
                    "host",
                    vec![
                        p(n.distro.clone(), g.t.fg),
                        p(format!(" · {host_extra}"), g.t.dim),
                    ],
                    2,
                ),
                iface_row(g),
                kv("address", vec![p(n.address.clone(), g.t.fg)], 1),
                kv("gateway", vec![p(n.gateway.clone(), g.t.fg)], 2),
                dns_row(),
                tunnels,
                None,
            ];
            if !desk {
                rows.push(kv(
                    "lan",
                    vec![
                        p(
                            if local {
                                "allow-lan off"
                            } else {
                                "allow-lan on"
                            },
                            g.t.fg,
                        ),
                        p(
                            format!(
                                " · {}",
                                if local {
                                    t("local-only")
                                } else {
                                    v.bind.clone()
                                }
                            ),
                            g.t.dim,
                        ),
                    ],
                    4,
                ));
            }
            rows.push(env_row);
            rows.push(kv("routing", routing, 0));
            (
                "network".to_string(),
                vec![pb(
                    if desk {
                        if n.wireless { "wifi" } else { "ethernet" }
                    } else {
                        "headless"
                    },
                    g.t.title,
                )],
                rows,
            )
        }
    };
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_log,
        &ttl(g, &t(&title), None),
        BoxOpts {
            right: vec![right],
            ..Default::default()
        },
    );
    kv_lines(g, x + 2, y + 1, w as usize - 4, h as usize - 2, rows, 10);
}

fn top_hosts(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    if h < 3 {
        return;
    }
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_conn,
        &ttl(g, &t("top-hosts"), Some(4)),
        BoxOpts {
            right: vec![vec![p(t("since-start"), g.t.fg)]],
            ..Default::default()
        },
    );
    let (ix, iw) = (x + 2, w as usize - 4);
    let mut list: Vec<(&String, &u64)> = app.host_totals.iter().collect();
    list.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    list.truncate(h as usize - 2);
    let max = list.first().map(|e| *e.1).unwrap_or(1).max(1) as f64;
    let (bw, vw) = (8, 9);
    let hw = iw.saturating_sub(bw + vw + 2);
    let live: std::collections::HashSet<&str> = app
        .conns
        .iter()
        .filter(|c| c.down > 1e4)
        .map(|c| c.c.host())
        .collect();
    for (i, (host, tot)) in list.iter().enumerate() {
        let yy = y + 1 + i as i32;
        let f = **tot as f64 / max;
        g.tx_fit(
            ix,
            yy,
            host,
            hw,
            if live.contains(host.as_str()) {
                g.t.title
            } else {
                g.t.fg
            },
            false,
        );
        g.meter(
            ix + hw as i32 + 1,
            yy,
            bw,
            f,
            None,
            Some(crate::theme::grad(&g.t.g_down, 0.4 + 0.6 * f)),
        );
        g.tx_right(
            ix + (hw + bw + 2) as i32,
            yy,
            &fmt_bytes(**tot as f64, 1),
            vw,
            g.t.fg,
            false,
        );
    }
    if list.is_empty() {
        g.line(ix, y + 1, iw, &[p(t("no-traffic-yet"), g.t.dim)]);
    }
}
