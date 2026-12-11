//! Mode, help, confirm, capability and core-stopped popups.

use crate::actions::{MODES, mode_name};
use crossterm::event::KeyCode;

use crate::app::{App, Click, Confirm};
use crate::i18n::{t, tf};
use crate::text;

use super::canvas::{BoxOpts, Canvas, p, pb};
use super::{key, ttl};

fn center(g: &Canvas, w: u16, h: u16) -> (i32, i32) {
    (((g.w - w) / 2) as i32, ((g.h - h) / 2) as i32)
}

pub fn mode(g: &mut Canvas, app: &App, cur: usize) {
    let w = (g.w - 4).min(50);
    let h = 9;
    let (x, y) = center(g, w, h);
    g.hit(x, y, w as usize, h as usize, Click::Inside);
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_pop,
        &ttl(g, &t("mode"), None),
        BoxOpts {
            bottom: vec![key(g, "enter", "apply"), key(g, "esc", "close")],
            ..Default::default()
        },
    );
    let now = app.mode();
    let desc = [
        "follow-the-rules-top-to-bottom",
        "send-everything-to-global",
        "connect-without-a-proxy",
    ];
    for (i, m) in MODES.iter().enumerate() {
        let yy = y + 2 + i as i32;
        g.hit(x + 1, yy, w as usize - 2, 1, Click::Mode(i));
        let sel = i == cur;
        if sel {
            g.bg_row(x + 1, yy, w as usize - 2, g.t.sel_bg);
        }
        let sf = sel.then_some(g.t.sel_fg);
        g.tx(
            x + 3,
            yy,
            if now == *m { "●" } else { "○" },
            if now == *m { g.t.ok } else { g.t.dim },
            false,
        );
        let en = crate::i18n::language() == "en";
        if en {
            // the key letter is the word's first letter
            g.tx(x + 5, yy, &m[..1], g.t.hi, true);
            g.tx_fit(x + 6, yy, &m[1..], 7, sf.unwrap_or(g.t.title), true);
        } else {
            g.tx(x + 5, yy, &m[..1], g.t.hi, true);
            g.tx_fit(x + 7, yy, &mode_name(m), 9, sf.unwrap_or(g.t.title), true);
        }
        let dx = if en { 13 } else { 17 };
        g.line(
            x + dx,
            yy,
            w as usize - dx as usize - 2,
            &[p(t(desc[i]), sf.unwrap_or(g.t.fg))],
        );
    }
    g.line(
        x + 3,
        y + 6,
        w as usize - 6,
        &[p(t("mode-saved-note"), g.t.dim)],
    );
}

pub fn confirm(g: &mut Canvas, c: &Confirm) {
    let tw = text::width(&c.text)
        .max(c.note.as_ref().map(|n| text::width(n)).unwrap_or(0))
        .max(18);
    let w = (g.w - 4).min(tw as u16 + 8);
    let h = if c.note.is_some() { 7 } else { 6 };
    let (x, y) = center(g, w, h);
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.err,
        &ttl(g, &t("confirm"), None),
        BoxOpts::default(),
    );
    g.line(
        x + 3,
        y + 2,
        w as usize - 6,
        &[pb(c.text.clone(), g.t.title)],
    );
    if let Some(n) = &c.note {
        g.line(x + 3, y + 3, w as usize - 6, &[p(n.clone(), g.t.fg)]);
    }
    let ky = y + if c.note.is_some() { 4 } else { 3 };
    g.line(
        x + 3,
        ky,
        w as usize - 6,
        &[
            pb("y", g.t.hi).on(Click::Key(KeyCode::Char('y'))),
            p(format!(" {}", t("yes")), g.t.fg).on(Click::Key(KeyCode::Char('y'))),
            p("    ", g.t.fg),
            pb("n", g.t.hi).on(Click::Key(KeyCode::Char('n'))),
            p(format!(" {}", t("no")), g.t.fg).on(Click::Key(KeyCode::Char('n'))),
        ],
    );
}

pub fn cap(g: &mut Canvas, app: &App) {
    let w = (g.w - 4).min(68);
    let h = 17;
    let (x, y) = center(g, w, h);
    let iw = w as usize - 6;
    let cx = x + 3;
    g.hit(x, y, w as usize, h as usize, Click::Inside);
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.err,
        &ttl(g, "TUN", None),
        BoxOpts {
            right: vec![vec![p(t("preflight-failed"), g.t.err)]],
            bottom: vec![key(g, "s", "grant"), key(g, "esc", "cancel")],
            ..Default::default()
        },
    );
    g.line(
        cx,
        y + 2,
        iw,
        &[pb(t("mihomo-cant-create-a-tun-device"), g.t.title)],
    );
    g.line(
        cx,
        y + 3,
        iw,
        &[p(t("the-running-core-lacks-cap-net-admin"), g.t.fg)],
    );
    let pid = app.core.status.pid.unwrap_or(0);
    let bin = app
        .core
        .bin
        .as_ref()
        .map(|b| b.path.clone())
        .unwrap_or_default();
    let checks = [
        (
            "/dev/net/tun".to_string(),
            std::path::Path::new("/dev/net/tun").exists(),
            if std::path::Path::new("/dev/net/tun").exists() {
                t("present")
            } else {
                t("missing")
            },
        ),
        (
            format!("/proc/{pid}/status CapEff"),
            app.core.cap_proc == Some(true),
            if app.core.cap_proc == Some(true) {
                "net_admin".into()
            } else {
                t("no-net-admin")
            },
        ),
        (
            format!(
                "{} {}",
                bin.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default(),
                t("file-caps")
            ),
            app.core.cap_file == Some(true),
            if app.core.cap_file == Some(true) {
                t("set-needs-restart")
            } else {
                t("none")
            },
        ),
    ];
    for (i, (what, ok, note)) in checks.iter().enumerate() {
        let yy = y + 5 + i as i32;
        g.line(cx, yy, 30, &[p(what.clone(), g.t.dim)]);
        g.line(
            cx + 30,
            yy,
            iw.saturating_sub(30),
            &[
                p(
                    if *ok { "✓ " } else { "✗ " },
                    if *ok { g.t.ok } else { g.t.err },
                ),
                p(note.clone(), if *ok { g.t.fg } else { g.t.err }),
            ],
        );
    }
    g.line(
        cx,
        y + 9,
        iw,
        &[
            pb("s", g.t.hi),
            p(
                format!("  {}", t("grant-with-sudo-then-restart-the-core")),
                g.t.fg,
            ),
        ],
    );
    g.line(
        cx + 3,
        y + 10,
        iw - 3,
        &[p(
            "sudo setcap cap_net_admin,cap_net_bind_service+ep \\",
            g.t.accent,
        )],
    );
    g.line(
        cx + 5,
        y + 11,
        iw - 5,
        &[p(crate::paths::Paths::pretty(&bin), g.t.accent)],
    );
    g.line(
        cx,
        y + 13,
        iw,
        &[p(t("file-caps-are-lost-whenever-the-core"), g.t.dim)],
    );
    g.line(
        cx,
        y + 14,
        iw,
        &[p(t("clashtop-re-checks-after-every-upgrade"), g.t.dim)],
    );
}

pub fn stopped(g: &mut Canvas, app: &App) {
    let w = (g.w - 4).min(56);
    let h = 8;
    let (x, y) = center(g, w, h);
    let title = if app.ever_online || app.core.bin.is_some() {
        t("core-stopped")
    } else {
        t("core-not-running")
    };
    let taken = app.taken_by_others();
    let mut bottom = vec![key(g, "s", "start")];
    if !taken.is_empty() {
        bottom.push(key(g, "f", "free-ports"));
    }
    // a click anywhere on it does what it most needs; its key hints still win
    let k = if taken.is_empty() { 's' } else { 'f' };
    g.hit(x, y, w as usize, h as usize, Click::Key(KeyCode::Char(k)));
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.err,
        &ttl(g, &title, None),
        BoxOpts {
            bottom,
            ..Default::default()
        },
    );
    let iw = w as usize - 6;
    g.line(
        x + 3,
        y + 2,
        iw,
        &[pb(t("this-screen-needs-a-running-core"), g.t.title)],
    );
    g.line(
        x + 3,
        y + 3,
        iw,
        &[p(t("profiles-and-settings-still-work"), g.t.dim)],
    );
    if let Some(port) = taken.first() {
        let taken = tf("other-port-taken", &[("port", (&port.to_string()).into())]);
        g.line(
            x + 3,
            y + 4,
            iw,
            &[
                p(format!("! {taken}"), g.t.err),
                p(" · ", g.t.dim),
                pb("f", g.t.hi),
                p(format!(" {}", t("free-ports")), g.t.fg),
            ],
        );
    } else {
        let hint = if app.core.bin.is_none() {
            crate::actions::core_missing(app)
        } else {
            t("s-starts-it-again")
        };
        g.line(x + 3, y + 4, iw, &[p(hint, g.t.fg)]);
    }
    if !app.offline_reason.is_empty() {
        // the reason matters more than the address when both don't fit
        let full = format!("{} · {}", app.api.base(), app.offline_reason);
        let line = if text::width(&full) <= iw {
            full
        } else {
            app.offline_reason.clone()
        };
        g.line(x + 3, y + 5, iw, &[p(line, g.t.dim)]);
    }
}

/// Help: global keys plus each screen's; only the current screen's when short.
pub fn help(g: &mut Canvas, app: &App) {
    use crate::app::Screen;
    type Sec = (&'static str, Vec<(&'static str, &'static str)>);
    let global: Sec = (
        "help-global",
        vec![
            ("1-6", "help-screens"),
            ("m", "help-mode"),
            ("T", "help-tun"),
            ("s", "start-or-stop-core"),
            ("w", "help-other-warning"),
            ("f", "help-free-ports"),
            ("⇧ drag", "help-select-text"),
            ("o , F2", "settings"),
            ("O", "theme"),
            ("?", "help"),
            ("q", "quit"),
        ],
    );
    let secs: Vec<(Screen, Sec)> = vec![
        (
            Screen::Dash,
            (
                "dashboard",
                vec![
                    ("S", "shared-or-separate-scales"),
                    ("- +", "refresh-rate"),
                    ("r", "restart-core"),
                ],
            ),
        ),
        (
            Screen::Proxies,
            (
                "proxies",
                vec![
                    ("tab", "panel"),
                    ("enter", "select"),
                    ("t", "help-test-group"),
                    ("/", "filter"),
                ],
            ),
        ),
        (
            Screen::Profiles,
            (
                "profiles",
                vec![
                    ("a", "add"),
                    ("u U", "update-one-all"),
                    ("enter", "use"),
                    ("x", "delete"),
                    ("e", "edit-in-editor"),
                ],
            ),
        ),
        (
            Screen::Conns,
            (
                "connections",
                vec![
                    ("d D", "close-one-close-all"),
                    ("space", "pause"),
                    ("←→", "sort"),
                    ("/", "filter"),
                ],
            ),
        ),
        (
            Screen::Logs,
            (
                "logs",
                vec![
                    ("l", "level"),
                    ("space", "pause"),
                    ("/", "search"),
                    ("c", "clear"),
                    ("G", "follow"),
                ],
            ),
        ),
        (
            Screen::Rules,
            (
                "rules",
                vec![
                    ("e", "edit-in-editor"),
                    ("tab", "panel"),
                    ("u U", "update-provider-all"),
                    ("/", "filter"),
                ],
            ),
        ),
    ];
    let w = (g.w - 4).min(78);
    let lines = |s: &[&Sec]| {
        s.iter()
            .map(|x| x.1.len() + 2)
            .sum::<usize>()
            .saturating_sub(1)
    };
    let col_a: Vec<&Sec> = std::iter::once(&global)
        .chain(secs[..2].iter().map(|s| &s.1))
        .collect();
    let col_b: Vec<&Sec> = secs[2..].iter().map(|s| &s.1).collect();
    let full = lines(&col_a).max(lines(&col_b)) + 2 <= g.h as usize - 2;
    let (col_a, col_b) = if full {
        (col_a, col_b)
    } else {
        let cur = secs
            .iter()
            .find(|s| s.0 == app.screen)
            .map(|s| &s.1)
            .unwrap_or(&secs[0].1);
        (vec![&global], vec![cur])
    };
    let h = ((lines(&col_a).max(lines(&col_b)) + 2 + if full { 0 } else { 2 }) as u16).min(g.h - 2);
    let (x, y) = center(g, w, h);
    let ver = format!("clashtop {}", crate::update::long_version());
    g.hit(x, y, w as usize, h as usize, Click::Inside);
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_pop,
        &ttl(g, &t("help"), None),
        BoxOpts {
            right: vec![vec![p(ver, g.t.dim)]],
            bottom: vec![key(g, "esc", "close")],
            ..Default::default()
        },
    );
    let col_w = (w as usize - 6) / 2;
    let max_y = y + h as i32 - 1;
    let draw_col = |g: &mut Canvas, sections: &[&Sec], cx: i32| {
        let mut cy = y + 1;
        for (name, keys) in sections {
            if cy >= max_y {
                return;
            }
            g.tx(cx, cy, &t(name), g.t.title, true);
            cy += 1;
            for (k, d) in keys {
                if cy >= max_y {
                    return;
                }
                g.tx_fit(cx + 1, cy, k, 8, g.t.hi, true);
                g.tx_fit(cx + 10, cy, &t(d), col_w.saturating_sub(10), g.t.fg, false);
                cy += 1;
            }
            cy += 1;
        }
    };
    draw_col(g, &col_a, x + 2);
    draw_col(g, &col_b, x + 3 + col_w as i32);
    if !full {
        g.line(
            x + 3 + col_w as i32,
            y + h as i32 - 3,
            col_w - 1,
            &[p(t("taller-terminal-shows-every-screen"), g.t.dim)],
        );
    }
}
