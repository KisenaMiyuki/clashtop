//! Screens 2 to 6: proxies, profiles, connections, logs, rules.

use crate::app::{App, Click, InputFor, SORTS, Screen};
use crate::i18n::{t, tf};
use crate::text::{self, fmt_age, fmt_bytes, fmt_short, fmt_speed};

use super::canvas::{BoxOpts, Canvas, Col, Part, layout_cols, p, pb, scroll_to};
use super::dash::{ago, expiry_parts};
use super::{delay_cell, key, kv, kv_lines, mode_color, spin, ttl};

/// Text being typed on a box's bottom border. It must fit, or the border
/// would drop the whole segment, so long text scrolls: the end stays in view
/// behind a `‹` that marks the hidden start.
fn input_seg(g: &Canvas, label: Part, text: &str, box_w: u16) -> Vec<Part> {
    // corners, the gaps beside the segment, and its ┘└ marks
    let room = (box_w as usize).saturating_sub(6);
    let avail = room.saturating_sub(text::width(&label.text) + 1);
    let shown = if text::width(text) <= avail {
        text.to_string()
    } else {
        let mut tail: Vec<char> = vec![];
        let mut w = 1;
        for c in text.chars().rev() {
            let cw = text::char_width(c);
            if w + cw > avail {
                break;
            }
            tail.push(c);
            w += cw;
        }
        tail.reverse();
        format!("‹{}", tail.into_iter().collect::<String>())
    };
    vec![label, p(shown, g.t.title), p("█", g.t.fg)]
}

/// The bottom hints, replaced by the filter being typed or the active filter.
fn filter_bottom(
    g: &Canvas,
    app: &App,
    s: Screen,
    filter: &str,
    box_w: u16,
    normal: Vec<Vec<Part>>,
) -> Vec<Vec<Part>> {
    if let Some(inp) = &app.input {
        if inp.for_ == InputFor::Filter(s) {
            return vec![input_seg(g, pb("/ ", g.t.hi), &inp.text, box_w)];
        }
    }
    if !filter.is_empty() {
        let shown = text::truncate(filter, (box_w as usize).saturating_sub(20));
        return vec![
            vec![pb("/", g.t.hi), p(format!(" {shown}"), g.t.title)],
            key(g, "esc", "clear"),
        ];
    }
    normal
}

pub fn proxies(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let px = &app.px;
    let gw = ((w as f64 * 0.28).round() as u16).clamp(24, 40);
    let f_groups = !px.nodes_focus;
    g.boxed(
        x,
        y,
        gw,
        h,
        g.t.box_proxy,
        &ttl(g, &t("groups"), None),
        BoxOpts {
            right: vec![vec![p(app.groups.len().to_string(), g.t.fg)]],
            bottom: vec![key(g, "tab", "panel")],
            ..Default::default()
        },
    );
    let (ix, iw, ih) = (x + 1, gw as usize - 2, h as usize - 2);
    let per = if ih >= app.groups.len() * 2 { 2 } else { 1 };
    let vis = ih / per;
    let start = scroll_to(px.g, vis, app.groups.len());
    for k in 0..vis {
        let gi = start + k;
        let Some(name) = app.groups.get(gi) else {
            break;
        };
        let Some(gr) = app.proxies.get(name) else {
            continue;
        };
        let yy = y + 1 + (k * per) as i32;
        g.hit(ix, yy, iw, per, Click::Group(gi));
        let sel = gi == px.g;
        if sel {
            for r in 0..per {
                g.bg_row(
                    ix,
                    yy + r as i32,
                    iw,
                    if f_groups { g.t.sel_bg } else { g.t.sel_dim },
                );
            }
        }
        let hl = sel && f_groups;
        let name_fg = if hl { g.t.sel_fg } else { g.t.title };
        let now = gr.now.clone().unwrap_or_default();
        let now_fg = if hl {
            g.t.sel_fg
        } else if app.proxies.get(&now).is_some_and(|p| p.is_group()) {
            g.t.accent2
        } else {
            g.t.fg
        };
        if per == 2 {
            g.tx_fit(ix + 1, yy, name, iw.saturating_sub(11), name_fg, true);
            g.tx_right(
                ix + iw as i32 - 9,
                yy,
                &gr.kind,
                8,
                if hl { g.t.sel_fg } else { g.t.dim },
                false,
            );
            g.line(
                ix + 1,
                yy + 1,
                iw.saturating_sub(10),
                &[p("↳ ", g.t.dim), p(now.clone(), now_fg)],
            );
            delay_cell(g, ix + iw as i32 - 8, yy + 1, 7, app.delay_of(&now));
        } else {
            let nw = 12.min(iw.saturating_sub(20));
            g.tx_fit(ix + 1, yy, name, nw, name_fg, true);
            g.line(
                ix + 1 + nw as i32,
                yy,
                iw.saturating_sub(nw + 10),
                &[p("→ ", g.t.dim), p(now.clone(), now_fg)],
            );
            delay_cell(g, ix + iw as i32 - 8, yy, 7, app.delay_of(&now));
        }
    }

    let nx = x + gw as i32;
    let nw = w - gw;
    let Some(gname) = app.groups.get(px.g) else {
        g.boxed(
            nx,
            y,
            nw,
            h,
            g.t.box_proxy,
            &ttl(g, &t("proxies"), Some(2)),
            BoxOpts::default(),
        );
        if app.online {
            g.line(
                nx + 2,
                y + 1,
                nw as usize - 4,
                &[p(t("no-groups"), g.t.dim)],
            );
        }
        return;
    };
    let gr = app.proxies.get(gname).cloned().unwrap_or_default();
    let items = app.group_items(gname);
    let testing = px.testing.as_deref() == Some(gname.as_str());
    let right = if testing {
        vec![p(format!("{} {}", spin(app), t("testing")), g.t.warn)]
    } else {
        vec![p(
            tf("count-proxies", &[("count", items.len().into())]),
            g.t.fg,
        )]
    };
    let bottom = filter_bottom(
        g,
        app,
        Screen::Proxies,
        &px.filter,
        nw,
        vec![
            key(g, "enter", "select"),
            key(g, "t", "test"),
            key(g, "/", "filter"),
        ],
    );
    let url_short = crate::settings::DELAY_URLS
        .iter()
        .find(|u| u.0 == app.settings.v.delay_url)
        .map(|u| u.1.to_string())
        .unwrap_or_else(|| app.settings.v.delay_url.clone());
    let title = vec![
        p("²", g.t.hi),
        pb(gname.clone(), g.t.title),
        p(format!(" · {}", gr.kind), g.t.dim),
    ];
    g.boxed(
        nx,
        y,
        nw,
        h,
        g.t.box_proxy,
        &title,
        BoxOpts {
            right: vec![right],
            bottom,
            bottom_right: vec![vec![p(
                format!("{url_short} · {}ms", app.settings.v.delay_timeout),
                g.t.dim,
            )]],
        },
    );
    let cols = layout_cols(
        vec![
            Col::fixed("mark", "", 2, 0),
            Col::flex("name", t("name"), 1, 16),
            Col::fixed("type", t("type"), 11, 2),
            Col::fixed("udp", "udp", 3, 3),
            Col::fixed("meter", t("signal"), 8, 1),
            Col::fixed("ms", t("delay"), 8, 0).right(),
        ],
        nw as usize - 4,
    );
    let cx = nx + 2;
    let hy = y + 1;
    for c in &cols {
        if !c.title.is_empty() {
            let s = if c.right {
                text::fit_right(&c.title, c.w)
            } else {
                text::fit_left(&c.title, c.w)
            };
            g.tx(cx + c.x as i32, hy, &s, g.t.dim, false);
        }
    }
    let rows = h as usize - 3;
    let st = scroll_to(px.n, rows, items.len());
    if items.is_empty() {
        g.line(
            cx,
            hy + 1,
            nw as usize - 4,
            &[p(t("no-proxies-match-the-filter"), g.t.dim)],
        );
    }
    for k in 0..rows {
        let i = st + k;
        let Some(name) = items.get(i) else { break };
        let yy = hy + 1 + k as i32;
        g.hit(nx + 1, yy, nw as usize - 2, 1, Click::Node(i));
        let cur = i == px.n;
        let now = gr.now.as_deref() == Some(name.as_str());
        if cur {
            g.bg_row(
                nx + 1,
                yy,
                nw as usize - 2,
                if px.nodes_focus {
                    g.t.sel_bg
                } else {
                    g.t.sel_dim
                },
            );
        }
        let hi = (cur && px.nodes_focus).then_some(g.t.sel_fg);
        let node = app.proxies.get(name);
        let is_group = node.is_some_and(|n| n.is_group());
        let d = app.delay_of(name);
        for c in &cols {
            let xx = cx + c.x as i32;
            match c.id {
                "mark" => {
                    g.tx(xx, yy, if now { "●" } else { " " }, g.t.ok, false);
                }
                "name" => {
                    let fg = hi.unwrap_or(if is_group {
                        g.t.accent2
                    } else if now {
                        g.t.title
                    } else {
                        g.t.fg
                    });
                    g.tx_fit(xx, yy, name, c.w, fg, now);
                }
                "type" => {
                    g.tx_fit(
                        xx,
                        yy,
                        node.map(|n| n.kind.as_str()).unwrap_or(""),
                        c.w,
                        hi.unwrap_or(g.t.dim),
                        false,
                    );
                }
                "udp" => {
                    let udp = node.is_some_and(|n| n.udp);
                    g.tx_fit(
                        xx,
                        yy,
                        if udp { "udp" } else { " · " },
                        c.w,
                        hi.unwrap_or(if udp { g.t.fg } else { g.t.dim }),
                        false,
                    );
                }
                "meter" => match d {
                    Some(ms) if ms > 0 && !testing => {
                        let col = if ms < 150 {
                            g.t.ok
                        } else if ms < 300 {
                            g.t.warn
                        } else {
                            g.t.err
                        };
                        g.meter(
                            xx,
                            yy,
                            c.w,
                            1.0 - (ms.min(600) as f64) / 640.0,
                            None,
                            Some(col),
                        );
                    }
                    _ => g.meter(xx, yy, c.w, 0.0, None, None),
                },
                "ms" => {
                    if testing && !is_group {
                        g.tx_right(xx, yy, &spin(app).to_string(), c.w, g.t.warn, false);
                    } else {
                        delay_cell(g, xx, yy, c.w, d);
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn profiles(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let lw = ((w as f64 * 0.45) as u16).clamp(36, 66).min(w - 20);
    let bottom = match &app.input {
        Some(inp) if inp.for_ == InputFor::AddProfile => {
            vec![input_seg(g, pb("url ", g.t.hi), &inp.text, lw)]
        }
        _ => vec![
            key(g, "a", "add"),
            key(g, "u", "update"),
            key(g, "U", "all"),
            key(g, "enter", "use"),
            key(g, "x", "delete"),
        ],
    };
    let list = &app.profiles.profiles;
    g.boxed(
        x,
        y,
        lw,
        h,
        g.t.box_profile,
        &ttl(g, &t("profiles"), Some(3)),
        BoxOpts {
            right: vec![vec![p(list.len().to_string(), g.t.fg)]],
            bottom,
            ..Default::default()
        },
    );
    let (ix, iw) = (x + 2, lw as usize - 4);
    if list.is_empty() {
        g.line(ix, y + 1, iw, &[p(t("no-profile-yet"), g.t.dim)]);
        g.line(
            ix,
            y + 2,
            iw,
            &super::canvas::on_all(
                vec![
                    pb("a", g.t.hi),
                    p(format!(" {}", t("adds-a-subscription")), g.t.dim),
                ],
                Click::Key(crossterm::event::KeyCode::Char('a')),
            ),
        );
    }
    let per = 4;
    let vis = (h as usize - 2) / per;
    let start = scroll_to(app.pf.sel, vis, list.len());
    for (k, pr) in list.iter().enumerate().skip(start).take(vis) {
        let yy = y + 1 + ((k - start) * per) as i32;
        g.hit(x + 1, yy, lw as usize - 2, 3, Click::Profile(k));
        let sel = k == app.pf.sel;
        if sel {
            for r in 0..3 {
                g.bg_row(x + 1, yy + r, lw as usize - 2, g.t.sel_bg);
            }
        }
        let sf = sel.then_some(g.t.sel_fg);
        let active = app.profiles.active.as_ref() == Some(&pr.name);
        g.tx(
            ix,
            yy,
            if active { "●" } else { "○" },
            if active { g.t.ok } else { g.t.dim },
            false,
        );
        let busy = app.is_busy(&format!("p:{}", pr.name));
        let tag = if busy {
            p(format!("{} {}", spin(app), t("updating")), g.t.warn)
        } else {
            p(
                tf(
                    "every-interval",
                    &[("interval", (&format!("{}h", pr.interval_hours)).into())],
                ),
                sf.unwrap_or(g.t.dim),
            )
        };
        g.line(
            ix + 2,
            yy,
            iw.saturating_sub(18),
            &[pb(pr.name.clone(), sf.unwrap_or(g.t.title))],
        );
        g.rline(ix + iw as i32 - 16, yy, 16, &[tag]);
        usage(g, ix + 2, yy + 1, iw - 2, pr.used(), pr.total);
        match &pr.error {
            Some(e) => {
                g.line(ix + 2, yy + 2, iw - 2, &[p(format!("✗ {e}"), g.t.err)]);
            }
            None => {
                let mut parts = expiry_parts(g, pr.expire);
                parts.push(p(
                    format!(" · {} {}", t("updated"), ago(pr.updated)),
                    sf.unwrap_or(g.t.dim),
                ));
                g.line(ix + 2, yy + 2, iw - 2, &parts);
            }
        }
    }

    // details
    let rx = x + lw as i32;
    let rw = w - lw;
    let dh = ((h as f64 * 0.5).ceil() as u16).clamp(8, 13).min(h);
    let Some(pr) = list.get(app.pf.sel) else {
        g.boxed(
            rx,
            y,
            rw,
            h,
            g.t.box_profile,
            &ttl(g, &t("details"), None),
            BoxOpts::default(),
        );
        g.line(
            rx + 2,
            y + 1,
            rw as usize - 4,
            &[p(t("profiles-explained"), g.t.dim)],
        );
        return;
    };
    let active = app.profiles.active.as_ref() == Some(&pr.name);
    g.boxed(
        rx,
        y,
        rw,
        dh,
        g.t.box_profile,
        &ttl(g, &pr.name, None),
        BoxOpts {
            right: vec![vec![p(
                if active {
                    format!("● {}", t("active"))
                } else {
                    format!("○ {}", t("inactive"))
                },
                if active { g.t.ok } else { g.t.dim },
            )]],
            ..Default::default()
        },
    );
    let (kx, kw) = (rx + 2, rw as usize - 4);
    let gib = |b: u64| format!("{:.1} GiB", b as f64 / 1073741824.0);
    let mut exp = expiry_parts(g, pr.expire);
    exp.insert(0, p(String::new(), g.t.fg));
    let last = match &pr.error {
        Some(e) => vec![p(ago(pr.updated), g.t.fg), p(format!("  ✗ {e}"), g.t.err)],
        None => vec![
            p(
                pr.updated
                    .map(crate::time::date_time)
                    .unwrap_or_else(|| t("never")),
                g.t.fg,
            ),
            p(
                format!(
                    "  {} · {}",
                    tf("count-proxies", &[("count", pr.proxies.into())]),
                    tf("count-groups", &[("count", pr.groups.into())])
                ),
                g.t.dim,
            ),
        ],
    };
    let rows = vec![
        kv("source", vec![p(pr.url_masked(), g.t.accent2)], 0),
        kv(
            "agent",
            vec![
                p(app.settings.v.user_agent.clone(), g.t.fg),
                p("  (User-Agent)", g.t.dim),
            ],
            3,
        ),
        kv(
            "schedule",
            vec![p(
                tf(
                    "every-interval",
                    &[("interval", (&format!("{}h", pr.interval_hours)).into())],
                ),
                g.t.fg,
            )],
            2,
        ),
        kv("last-pull", last, 1),
        kv(
            "traffic",
            vec![
                p("↑ ", g.t.dim),
                p(gib(pr.upload), g.t.fg),
                p("  ↓ ", g.t.dim),
                p(gib(pr.download), g.t.fg),
                p(format!("  {} ", t("traffic-of-total")), g.t.dim),
                p(gib(pr.total), g.t.fg),
            ],
            2,
        ),
        kv("expires", exp, 1),
        kv(
            "pipeline",
            vec![
                p(t("subscription"), g.t.fg),
                p(" → ", g.t.dim),
                p(t("overrides"), g.t.accent),
                p(" → ", g.t.dim),
                p(t("settings"), g.t.ok),
                p(" → ", g.t.dim),
                p("run/config.yaml", g.t.fg),
            ],
            4,
        ),
    ];
    kv_lines(g, kx, y + 1, kw, dh as usize - 2, rows, 10);

    // overrides file
    let oy = y + dh as i32;
    let oh = h - dh;
    if oh < 3 {
        return;
    }
    let ofile = app.paths.overrides(&pr.name);
    g.boxed(
        rx,
        oy,
        rw,
        oh,
        g.t.box_profile,
        &ttl(g, &t("overrides"), None),
        BoxOpts {
            right: vec![key(g, "e", "edit-in-editor")],
            bottom: vec![vec![p(crate::paths::Paths::pretty(&ofile), g.t.dim)]],
            ..Default::default()
        },
    );
    let mut lines: Vec<String> = app
        .profile_warnings
        .iter()
        .filter(|_| active)
        .map(|w| format!("! {w}"))
        .collect();
    match std::fs::read_to_string(&ofile) {
        Ok(text) => lines.extend(text.lines().map(str::to_string)),
        Err(_) => lines.push(format!("# {}", t("no-overrides-yet"))),
    }
    for (i, ln) in lines.iter().take(oh as usize - 2).enumerate() {
        let yy = oy + 1 + i as i32;
        if ln.starts_with("! ") {
            g.line(kx, yy, kw, &[p(ln.clone(), g.t.warn)]);
            continue;
        }
        g.tx_right(kx, yy, &(i + 1).to_string(), 3, g.t.dim, false);
        let (xx, ww) = (kx + 4, kw.saturating_sub(4));
        let trimmed = ln.trim_start();
        if trimmed.starts_with('#') {
            g.line(xx, yy, ww, &[p(ln.clone(), g.t.dim)]);
        } else if let Some((k, v)) = ln.split_once(':') {
            let vt = v.trim();
            let vc = if vt == "true" || vt == "false" {
                g.t.warn
            } else if !vt.is_empty() && vt.chars().all(|c| c.is_ascii_digit() || c == '.') {
                g.t.accent
            } else {
                g.t.fg
            };
            g.line(
                xx,
                yy,
                ww,
                &[
                    p(k.to_string(), g.t.accent2),
                    p(":", g.t.dim),
                    p(v.to_string(), vc),
                ],
            );
        } else {
            g.line(xx, yy, ww, &[p(ln.clone(), g.t.fg)]);
        }
    }
}

fn usage(g: &mut Canvas, x: i32, y: i32, w: usize, used: u64, total: u64) {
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

fn chain_text(chains: &[String]) -> String {
    // mihomo lists the chain node first, group last
    match chains.len() {
        0 => String::new(),
        1 => chains[0].clone(),
        n => format!("{} › {}", chains[n - 1], chains[0]),
    }
}

pub fn connections(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let cn = &app.cn;
    let dh = if h >= 26 { 8 } else { 0 };
    let th = h - dh;
    let list = app.conn_list();
    let sel = cn.sel.min(list.len().saturating_sub(1));
    let bottom = filter_bottom(
        g,
        app,
        Screen::Conns,
        &cn.filter,
        w,
        vec![
            key(g, "d", "close"),
            key(g, "D", "close-all"),
            key(g, "space", if cn.paused { "resume" } else { "pause" }),
            key(g, "←→", "sort"),
            key(g, "/", "filter"),
        ],
    );
    let (td, tu) = list
        .iter()
        .fold((0.0, 0.0), |s, r| (s.0 + r.down, s.1 + r.up));
    let (sk, sl) = SORTS[cn.sort];
    g.boxed(
        x,
        y,
        w,
        th,
        g.t.box_conn,
        &ttl(g, &t("connections"), Some(4)),
        BoxOpts {
            right: vec![
                vec![p(format!("{} ", t("sort")), g.t.dim), pb(t(sl), g.t.title)],
                vec![p(
                    tf("count-active", &[("count", list.len().into())]),
                    g.t.fg,
                )],
                if cn.paused {
                    vec![pb(t("paused"), g.t.warn)]
                } else {
                    vec![p(format!("● {}", t("live")), g.t.ok)]
                },
            ],
            bottom,
            bottom_right: vec![vec![
                p("↓ ", g.t.dim),
                p(fmt_speed(td), g.t.fg),
                p("  ↑ ", g.t.dim),
                p(fmt_speed(tu), g.t.fg),
            ]],
        },
    );
    let cols = layout_cols(
        vec![
            Col::flex("host", t("host"), 3, 16),
            Col::fixed("proc", t("process"), 8, 4),
            Col::fixed("net", "net", 3, 6),
            Col::fixed("rule", t("rule"), 24, 2),
            Col::flex("chain", t("chain"), 2, 13),
            Col::fixed("down", t("down-speed"), 9, 0).right(),
            Col::fixed("up", t("up-speed"), 9, 3).right(),
            Col::fixed("total", t("total"), 9, 5).right(),
            Col::fixed("age", t("age"), 5, 7).right(),
        ],
        w as usize - 4,
    );
    let cx = x + 2;
    let hy = y + 1;
    for c in &cols {
        let is_sort = c.id == sk;
        let title = if is_sort {
            format!("{}{}", c.title, if sk == "host" { " ▲" } else { "▼" })
        } else {
            c.title.clone()
        };
        let s = if c.right {
            text::fit_right(&title, c.w)
        } else {
            text::fit_left(&title, c.w)
        };
        g.tx(
            cx + c.x as i32,
            hy,
            &s,
            if is_sort { g.t.title } else { g.t.dim },
            is_sort,
        );
    }
    let rows = th as usize - 3;
    let st = scroll_to(sel, rows, list.len());
    let now = crate::time::now_ms();
    if list.is_empty() && app.online {
        g.line(
            cx,
            hy + 1,
            w as usize - 4,
            &[p(
                t(if cn.filter.is_empty() {
                    "no-connections"
                } else {
                    "no-connections-match"
                }),
                g.t.dim,
            )],
        );
    }
    for k in 0..rows {
        let i = st + k;
        let Some(r) = list.get(i) else { break };
        let yy = hy + 1 + k as i32;
        g.hit(x + 1, yy, w as usize - 2, 1, Click::Conn(i));
        let is_sel = i == sel;
        if is_sel {
            g.bg_row(x + 1, yy, w as usize - 2, g.t.sel_bg);
        }
        let sf = is_sel.then_some(g.t.sel_fg);
        let c = &r.c;
        for col in &cols {
            let xx = cx + col.x as i32;
            let cw = col.w;
            match col.id {
                "host" => {
                    let big = r.down > 2e5;
                    g.tx_fit(
                        xx,
                        yy,
                        &format!("{}:{}", c.host(), c.metadata.destination_port),
                        cw,
                        sf.unwrap_or(if big { g.t.title } else { g.t.fg }),
                        big,
                    );
                }
                "proc" => {
                    g.tx_fit(
                        xx,
                        yy,
                        &c.metadata.process,
                        cw,
                        sf.unwrap_or(g.t.accent2),
                        false,
                    );
                }
                "net" => {
                    g.tx_fit(
                        xx,
                        yy,
                        &c.metadata.network,
                        cw,
                        sf.unwrap_or(g.t.dim),
                        false,
                    );
                }
                "rule" => {
                    g.tx_fit(xx, yy, &c.rule_text(), cw, sf.unwrap_or(g.t.accent), false);
                }
                "chain" => {
                    g.tx_fit(
                        xx,
                        yy,
                        &chain_text(&c.chains),
                        cw,
                        sf.unwrap_or(g.t.fg),
                        false,
                    );
                }
                "down" => {
                    let s = if r.down >= 1.0 {
                        format!("{}/s", fmt_short(r.down))
                    } else {
                        "·".into()
                    };
                    let col = if r.down >= 1.0 {
                        crate::theme::grad(&g.t.g_down, 0.45 + 0.55 * (r.down / 4e6).min(1.0))
                    } else {
                        g.t.dim
                    };
                    g.tx_right(xx, yy, &s, cw, sf.unwrap_or(col), false);
                }
                "up" => {
                    let s = if r.up >= 1.0 {
                        format!("{}/s", fmt_short(r.up))
                    } else {
                        "·".into()
                    };
                    let col = if r.up >= 1.0 {
                        crate::theme::grad(&g.t.g_up, 0.6)
                    } else {
                        g.t.dim
                    };
                    g.tx_right(xx, yy, &s, cw, sf.unwrap_or(col), false);
                }
                "total" => {
                    g.tx_right(
                        xx,
                        yy,
                        &fmt_bytes((c.download + c.upload) as f64, 1),
                        cw,
                        sf.unwrap_or(g.t.fg),
                        false,
                    );
                }
                "age" => {
                    g.tx_right(
                        xx,
                        yy,
                        &fmt_age((now - r.start_ms) as f64 / 1000.0),
                        cw,
                        sf.unwrap_or(g.t.dim),
                        false,
                    );
                }
                _ => {}
            }
        }
    }
    if dh == 0 {
        return;
    }
    let dy = y + th as i32;
    let cur = list.get(sel);
    let short_id = cur
        .map(|r| r.c.id.chars().take(8).collect::<String>())
        .unwrap_or_default();
    g.boxed(
        x,
        dy,
        w,
        dh,
        g.t.box_conn,
        &ttl(g, &t("details"), None),
        BoxOpts {
            right: if cur.is_some() {
                vec![vec![p(format!("id {short_id}"), g.t.dim)]]
            } else {
                vec![]
            },
            ..Default::default()
        },
    );
    let Some(r) = cur else {
        g.line(
            x + 2,
            dy + 1,
            w as usize - 4,
            &[p(t("no-connection-selected"), g.t.dim)],
        );
        return;
    };
    let c = &r.c;
    let m = &c.metadata;
    let via = match m.kind.as_str() {
        "Tun" => t("via-tun"),
        "Inner" => t("mihomo-internal"),
        _ => tf(
            "via-mixed-port",
            &[("port", (&format!(":{}", app.settings.v.port)).into())],
        ),
    };
    let left = vec![
        kv(
            "host",
            vec![pb(
                format!("{}:{}", c.host(), m.destination_port),
                g.t.title,
            )],
            0,
        ),
        kv(
            "destination",
            vec![
                p(
                    format!("{}:{}", m.destination_ip, m.destination_port),
                    g.t.fg,
                ),
                p(format!("  {}", m.network), g.t.dim),
            ],
            0,
        ),
        kv(
            "source",
            vec![
                p(format!("{}:{}", m.source_ip, m.source_port), g.t.fg),
                p(format!("  {via}"), g.t.dim),
            ],
            0,
        ),
        kv(
            "started",
            vec![
                p(crate::time::hms(r.start_ms / 1000), g.t.fg),
                p(
                    format!(
                        "  {}",
                        tf(
                            "time-ago",
                            &[("age", (&fmt_age((now - r.start_ms) as f64 / 1000.0)).into())]
                        )
                    ),
                    g.t.dim,
                ),
            ],
            0,
        ),
    ];
    let mut chain: Vec<String> = c.chains.clone();
    chain.reverse();
    let right = vec![
        kv(
            "process",
            vec![
                p(m.process.clone(), g.t.accent2),
                p(format!("  {}", m.process_path), g.t.dim),
            ],
            0,
        ),
        kv("rule", vec![p(c.rule_text(), g.t.accent)], 0),
        kv("chain", vec![p(chain.join(" → "), g.t.fg)], 0),
        kv(
            "transfer",
            vec![
                p("↓ ", g.t.dim),
                p(fmt_bytes(c.download as f64, 1), g.t.fg),
                p("  ↑ ", g.t.dim),
                p(fmt_bytes(c.upload as f64, 1), g.t.fg),
            ],
            0,
        ),
    ];
    let rows_n = dh as usize - 2;
    if w >= 100 {
        let hw = (w as usize - 4) / 2;
        kv_lines(g, x + 2, dy + 1, hw - 2, rows_n, left, 12);
        kv_lines(g, x + 2 + hw as i32, dy + 1, hw, rows_n, right, 10);
    } else {
        let mut l = left.into_iter();
        let mut r = right.into_iter();
        let merged = vec![
            l.next().flatten(),
            r.next().flatten(),
            r.next().flatten(),
            r.next().flatten(),
            l.next().flatten(),
            r.next().flatten(),
        ];
        kv_lines(g, x + 2, dy + 1, w as usize - 4, rows_n, merged, 12);
    }
}

pub fn logs(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let lg = &app.lg;
    let levels = [
        ("debug", g.t.dim),
        ("info", g.t.info),
        ("warn", g.t.warn),
        ("error", g.t.err),
    ];
    let mut chips = vec![p(format!("{} ", t("level")), g.t.dim)];
    for (i, (n, c)) in levels.iter().enumerate() {
        let on = i as u8 >= lg.level;
        chips.push(Part {
            text: format!("{}{n}", if i > 0 { " " } else { "" }),
            fg: if on { *c } else { g.t.div },
            bold: i as u8 == lg.level,
            click: Some(Click::LogLevel(i as u8)),
        });
    }
    let list = app.log_list();
    let bottom = filter_bottom(
        g,
        app,
        Screen::Logs,
        &lg.filter,
        w,
        vec![
            key(g, "l", "level"),
            key(g, "space", if lg.paused { "resume" } else { "pause" }),
            key(g, "/", "search"),
            key(g, "c", "clear"),
            key(g, "G", "follow"),
        ],
    );
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_log,
        &ttl(g, &t("logs"), Some(5)),
        BoxOpts {
            right: vec![
                chips,
                vec![p(
                    tf("count-lines", &[("count", list.len().into())]),
                    g.t.fg,
                )],
                if lg.paused || lg.scroll > 0 {
                    vec![pb(t("paused"), g.t.warn)]
                } else {
                    vec![p(format!("● {}", t("following")), g.t.ok)]
                },
            ],
            bottom,
            ..Default::default()
        },
    );
    let rows = h as usize - 2;
    let iw = w as usize - 4;
    let end = list.len().saturating_sub(lg.scroll);
    let start = end.saturating_sub(rows);
    let lvc = [g.t.dim, g.t.info, g.t.warn, g.t.err];
    let lvn = ["DBG", "INF", "WRN", "ERR"];
    for (k, l) in list[start..end].iter().enumerate() {
        let yy = y + 1 + k as i32;
        let body = if l.level == 0 {
            g.t.dim
        } else if l.level == 3 {
            g.t.err
        } else {
            g.t.fg
        };
        // log lines come from mihomo and are never translated
        g.line(
            x + 2,
            yy,
            iw,
            &[
                p(format!("{} ", crate::time::hms(l.t)), g.t.gtext),
                pb(format!("{} ", lvn[l.level as usize]), lvc[l.level as usize]),
                p(l.text.clone(), body),
            ],
        );
    }
    if list.is_empty() {
        g.line(
            x + 2,
            y + 1,
            iw,
            &[p(t("no-log-lines-at-this-level"), g.t.dim)],
        );
    }
}

pub fn rules(g: &mut Canvas, app: &App, x: i32, y: i32, w: u16, h: u16) {
    let rl = &app.rl;
    let lw = if w >= 100 {
        (w as f64 * 0.56) as u16
    } else {
        (w as f64 * 0.55) as u16
    };
    let f = rl.filter.to_lowercase();
    let list: Vec<&crate::api::Rule> = app
        .rules
        .iter()
        .filter(|r| {
            f.is_empty()
                || format!("{} {} {}", r.kind, r.payload, r.proxy)
                    .to_lowercase()
                    .contains(&f)
        })
        .collect();
    let custom = app
        .active_profile()
        .map(|p| {
            crate::confgen::custom_rules(&app.paths, &p)
                .map(|v| v.len())
                .unwrap_or(0)
        })
        .unwrap_or(0);
    let mode = app.mode();
    let bottom = filter_bottom(
        g,
        app,
        Screen::Rules,
        &rl.filter,
        lw,
        vec![
            key(g, "e", "edit-in-editor"),
            key(g, "tab", "panel"),
            key(g, "/", "filter"),
        ],
    );
    g.boxed(
        x,
        y,
        lw,
        h,
        g.t.box_rule,
        &ttl(g, &t("rules"), Some(6)),
        BoxOpts {
            right: vec![
                vec![
                    p(format!("{} ", t("mode")), g.t.dim),
                    pb(crate::actions::mode_name(&mode), mode_color(g, &mode)),
                ],
                vec![
                    pb(format!("+{custom}"), g.t.accent),
                    p(format!(" {} · ", t("custom")), g.t.dim),
                    p(tf("count-rules", &[("count", list.len().into())]), g.t.fg),
                ],
            ],
            bottom,
            bottom_right: if app.active_profile().is_some() {
                vec![vec![p(
                    crate::paths::Paths::pretty(
                        &app.paths
                            .custom_rules(&app.active_profile().unwrap_or_default()),
                    ),
                    g.t.dim,
                )]]
            } else {
                vec![]
            },
        },
    );
    let cols = layout_cols(
        vec![
            Col::fixed("n", "#", 4, 0).right(),
            Col::fixed("ov", "", 1, 0),
            Col::fixed("type", t("type"), 14, 0),
            Col::flex("payload", t("payload"), 1, 10),
            Col::fixed("policy", t("policy"), 12, 1),
        ],
        lw as usize - 4,
    );
    let cx = x + 2;
    for c in &cols {
        if !c.title.is_empty() {
            let s = if c.right {
                text::fit_right(&c.title, c.w)
            } else {
                text::fit_left(&c.title, c.w)
            };
            g.tx(cx + c.x as i32, y + 1, &s, g.t.dim, false);
        }
    }
    let rows = h as usize - 3;
    let sel = rl.sel.min(list.len().saturating_sub(1));
    let st = scroll_to(sel, rows, list.len());
    let fr = !rl.providers_focus;
    for k in 0..rows {
        let i = st + k;
        let Some(r) = list.get(i) else { break };
        let yy = y + 2 + k as i32;
        g.hit(x + 1, yy, lw as usize - 2, 1, Click::Rule(i));
        let is_sel = i == sel;
        if is_sel {
            g.bg_row(
                x + 1,
                yy,
                lw as usize - 2,
                if fr { g.t.sel_bg } else { g.t.sel_dim },
            );
        }
        let off = r.extra.as_ref().is_some_and(|e| e.disabled);
        let sf = if is_sel && fr {
            Some(g.t.sel_fg)
        } else if off {
            Some(g.t.dim)
        } else {
            None
        };
        let is_custom = r.index < custom;
        for c in &cols {
            let xx = cx + c.x as i32;
            match c.id {
                "n" => {
                    g.tx_right(
                        xx,
                        yy,
                        &(r.index + 1).to_string(),
                        c.w,
                        sf.unwrap_or(g.t.dim),
                        false,
                    );
                }
                "ov" => {
                    g.tx(xx, yy, if is_custom { "+" } else { " " }, g.t.accent, true);
                }
                "type" => {
                    g.tx_fit(xx, yy, &r.kind, c.w, sf.unwrap_or(g.t.fg), false);
                }
                "payload" => {
                    let pl = if r.payload.is_empty() {
                        "*".to_string()
                    } else {
                        r.payload.clone()
                    };
                    g.line(
                        xx,
                        yy,
                        c.w,
                        &[
                            p(pl, sf.unwrap_or(g.t.title)),
                            p(if off { "  off" } else { "" }, g.t.warn),
                        ],
                    );
                }
                "policy" => {
                    let pc = match r.proxy.as_str() {
                        "DIRECT" => g.t.ok,
                        "REJECT" | "REJECT-DROP" => g.t.err,
                        _ => g.t.accent2,
                    };
                    g.tx_fit(xx, yy, &r.proxy, c.w, sf.unwrap_or(pc), false);
                }
                _ => {}
            }
        }
    }
    if list.is_empty() && app.online {
        g.line(cx, y + 2, lw as usize - 4, &[p(t("no-rules"), g.t.dim)]);
    }

    // providers
    let rx = x + lw as i32;
    let rw = w - lw;
    let ph = ((app.rule_providers.len() + 4) as u16)
        .clamp(6, (h as f64 * 0.55) as u16)
        .min(h);
    g.boxed(
        rx,
        y,
        rw,
        ph,
        g.t.box_rule,
        &ttl(g, &t("rule-providers"), None),
        BoxOpts {
            right: vec![vec![p(app.rule_providers.len().to_string(), g.t.fg)]],
            bottom: vec![key(g, "u", "update"), key(g, "U", "all")],
            ..Default::default()
        },
    );
    let pc = layout_cols(
        vec![
            Col::flex("name", t("name"), 1, 8),
            Col::fixed("beh", t("behavior"), 9, 1),
            Col::fixed("fmt", t("format-short"), 4, 3),
            Col::fixed("count", t("rules"), 7, 0).right(),
            Col::fixed("upd", t("updated"), 8, 2).right(),
        ],
        rw as usize - 4,
    );
    for c in &pc {
        let s = if c.right {
            text::fit_right(&c.title, c.w)
        } else {
            text::fit_left(&c.title, c.w)
        };
        g.tx(rx + 2 + c.x as i32, y + 1, &s, g.t.dim, false);
    }
    let busy = app.is_busy("rprov");
    for (i, pv) in app.rule_providers.iter().enumerate() {
        let yy = y + 2 + i as i32;
        if yy >= y + ph as i32 - 1 {
            break;
        }
        g.hit(rx + 1, yy, rw as usize - 2, 1, Click::Provider(i));
        let is_sel = rl.providers_focus && i == rl.psel;
        if is_sel {
            g.bg_row(rx + 1, yy, rw as usize - 2, g.t.sel_bg);
        }
        let sf = is_sel.then_some(g.t.sel_fg);
        let upd = crate::time::parse_rfc3339(&pv.updated_at)
            .map(|ms| fmt_age((crate::time::now_ms() - ms) as f64 / 1000.0))
            .unwrap_or_else(|| "—".into());
        for c in &pc {
            let xx = rx + 2 + c.x as i32;
            match c.id {
                "name" => {
                    g.tx_fit(xx, yy, &pv.name, c.w, sf.unwrap_or(g.t.title), false);
                }
                "beh" => {
                    g.tx_fit(
                        xx,
                        yy,
                        &pv.behavior.to_lowercase(),
                        c.w,
                        sf.unwrap_or(g.t.fg),
                        false,
                    );
                }
                "fmt" => {
                    g.tx_fit(
                        xx,
                        yy,
                        &pv.format.to_lowercase().replace("rule", ""),
                        c.w,
                        sf.unwrap_or(g.t.dim),
                        false,
                    );
                }
                "count" => {
                    g.tx_right(
                        xx,
                        yy,
                        &pv.rule_count.to_string(),
                        c.w,
                        sf.unwrap_or(g.t.fg),
                        false,
                    );
                }
                "upd" => {
                    let s = if busy {
                        spin(app).to_string()
                    } else {
                        upd.clone()
                    };
                    g.tx_right(
                        xx,
                        yy,
                        &s,
                        c.w,
                        if busy {
                            g.t.warn
                        } else {
                            sf.unwrap_or(g.t.dim)
                        },
                        false,
                    );
                }
                _ => {}
            }
        }
    }

    let qy = y + ph as i32;
    let qh = h - ph;
    if qh < 3 {
        return;
    }
    g.boxed(
        rx,
        qy,
        rw,
        qh,
        g.t.box_rule,
        &ttl(g, &t("proxy-providers"), None),
        BoxOpts {
            right: vec![vec![p(app.proxy_providers.len().to_string(), g.t.fg)]],
            ..Default::default()
        },
    );
    let mut yy = qy + 1;
    for pv in &app.proxy_providers {
        if yy + 2 > qy + qh as i32 - 1 {
            break;
        }
        let alive = pv
            .proxies
            .iter()
            .filter(|x| x.last_delay().is_some_and(|d| d > 0))
            .count();
        g.line(
            rx + 2,
            yy,
            rw as usize - 4,
            &[
                pb(pv.name.clone(), g.t.title),
                p(
                    format!(
                        "  {}",
                        tf("count-proxies", &[("count", pv.proxies.len().into())])
                    ),
                    g.t.fg,
                ),
            ],
        );
        g.rline(
            rx + 2,
            yy,
            rw as usize - 4,
            &[
                p("● ", g.t.ok),
                p(
                    tf(
                        "nodes-alive",
                        &[("alive", (&format!("{alive}/{}", pv.proxies.len())).into())],
                    ),
                    g.t.fg,
                ),
            ],
        );
        if let Some(s) = &pv.sub {
            usage(
                g,
                rx + 2,
                yy + 1,
                rw as usize - 4,
                (s.upload + s.download).max(0) as u64,
                s.total.max(0) as u64,
            );
        } else {
            g.line(
                rx + 2,
                yy + 1,
                rw as usize - 4,
                &[p(pv.vehicle.to_lowercase(), g.t.dim)],
            );
        }
        yy += 3;
    }
}
