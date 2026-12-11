//! Drawing the screens. Layout follows the mockup: a one-row header with the
//! screen tabs, the screen's boxes, and a one-row footer.

pub mod canvas;
mod dash;
mod lists;
mod popups;
mod settings_view;

use ratatui::Frame;

use crossterm::event::KeyCode;

use crate::app::{App, Click, Hit, Popup, Screen};
use crate::i18n::t;
use crate::settings::Clock;
use crate::text::{self, SUPERSCRIPT, fmt_short};
use crate::theme::Rgb;
use canvas::{Canvas, Part, p, parts_width, pb};

/// Draws a frame and returns its click targets.
pub fn draw(f: &mut Frame, app: &App) -> Vec<Hit> {
    let pal = app.pal.clone();
    let buf = f.buffer_mut();
    let mut g = Canvas::new(buf, &pal);
    g.clear_all();
    if g.w < 40 || g.h < 12 {
        let msg = t("terminal-too-small");
        g.tx(0, 0, &text::truncate(&msg, g.w as usize), g.t.warn, true);
        return Vec::new();
    }
    header(&mut g, app);
    let (x, y, w, h) = (0, 1, g.w, g.h - 2);
    match app.screen {
        Screen::Dash => dash::draw(&mut g, app, x, y, w, h),
        Screen::Proxies => lists::proxies(&mut g, app, x, y, w, h),
        Screen::Profiles => lists::profiles(&mut g, app, x, y, w, h),
        Screen::Conns => lists::connections(&mut g, app, x, y, w, h),
        Screen::Logs => lists::logs(&mut g, app, x, y, w, h),
        Screen::Rules => lists::rules(&mut g, app, x, y, w, h),
    }
    if app.screen.needs_core() && !app.online && app.popup.is_none() {
        popups::stopped(&mut g, app);
    }
    footer(&mut g, app);
    if app.popup.is_some() {
        // a popup takes every click; one outside it closes it (keys::on_click)
        g.hits.clear();
    }
    match &app.popup {
        Some(Popup::Mode(cur)) => popups::mode(&mut g, app, *cur),
        Some(Popup::Help) => popups::help(&mut g, app),
        Some(Popup::Confirm(c)) => popups::confirm(&mut g, c),
        Some(Popup::Cap) => popups::cap(&mut g, app),
        Some(Popup::Settings) => settings_view::draw(&mut g, app),
        None => {}
    }
    g.hits
}

// ───────────── shared pieces ─────────────

/// `k label` key hint for a box border. A click on it presses the key,
/// except for hints that stand for several keys (`←→`, `↑↓`).
pub fn key(g: &Canvas, k: &str, label_id: &str) -> Vec<Part> {
    let v = vec![
        pb(k, g.t.hi),
        p(format!(" {}", crate::i18n::label(label_id)), g.t.fg),
    ];
    match key_code(k) {
        Some(c) => canvas::on_all(v, Click::Key(c)),
        None => v,
    }
}

/// The key a hint names.
pub fn key_code(k: &str) -> Option<KeyCode> {
    let mut cs = k.chars();
    match (k, cs.next(), cs.next()) {
        ("enter", ..) => Some(KeyCode::Enter),
        ("esc", ..) => Some(KeyCode::Esc),
        ("tab", ..) => Some(KeyCode::Tab),
        ("space", ..) => Some(KeyCode::Char(' ')),
        (_, Some(c), None) => Some(KeyCode::Char(c)),
        _ => None,
    }
}

/// Box title, with the screen's key number as a superscript.
pub fn ttl(g: &Canvas, name: &str, num: Option<usize>) -> Vec<Part> {
    let mut v = vec![];
    if let Some(n) = num {
        v.push(p(SUPERSCRIPT[n], g.t.hi));
    }
    v.push(pb(name, g.t.title));
    v
}

pub fn spin(app: &App) -> char {
    text::spinner(app.started.elapsed().as_millis())
}

pub fn delay_parts(g: &Canvas, d: Option<u32>) -> (String, Rgb) {
    match d {
        None => ("—".into(), g.t.dim),
        Some(0) => (t("timeout"), g.t.err),
        Some(d) => (
            format!("{d}ms"),
            if d < 150 {
                g.t.ok
            } else if d < 300 {
                g.t.warn
            } else {
                g.t.err
            },
        ),
    }
}

pub fn delay_cell(g: &mut Canvas, x: i32, y: i32, w: usize, d: Option<u32>) {
    let (s, c) = delay_parts(g, d);
    g.tx_right(x, y, &s, w, c, false);
}

/// A key/value row with a priority: lower numbers are kept longer. Labels
/// are message ids, or `=text` for terms that are never translated.
pub enum Val {
    Parts(Vec<Part>),
    Meter { frac: f64, text: String },
}

pub struct Kv {
    pub label: String,
    pub val: Val,
    pub pri: u8,
}

pub fn kv(label: &str, parts: Vec<Part>, pri: u8) -> Option<Kv> {
    Some(Kv {
        label: crate::i18n::label(label),
        val: Val::Parts(parts),
        pri,
    })
}

/// Key/value lines. A short box first drops blank spacer rows (`None`),
/// then the lowest-priority rows.
pub fn kv_lines(
    g: &mut Canvas,
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    rows: Vec<Option<Kv>>,
    lw: usize,
) {
    let mut rows = rows;
    if rows.len() > h {
        rows.retain(|r| r.is_some());
        if rows.len() > h {
            let mut idx: Vec<(u8, usize)> = rows
                .iter()
                .enumerate()
                .map(|(i, r)| (r.as_ref().map(|r| r.pri).unwrap_or(9), i))
                .collect();
            idx.sort();
            let keep: std::collections::HashSet<usize> =
                idx.into_iter().take(h).map(|(_, i)| i).collect();
            rows = rows
                .into_iter()
                .enumerate()
                .filter(|(i, _)| keep.contains(i))
                .map(|(_, r)| r)
                .collect();
        }
    }
    for (i, r) in rows.into_iter().take(h).enumerate() {
        let Some(r) = r else { continue };
        let yy = y + i as i32;
        // one cell always stays between label and value
        g.tx(
            x,
            yy,
            &text::fit_left(&r.label, lw.saturating_sub(1)),
            g.t.dim,
            false,
        );
        let vx = x + lw as i32;
        let vw = w.saturating_sub(lw);
        match r.val {
            Val::Parts(parts) => {
                g.line(vx, yy, vw, &parts);
            }
            Val::Meter { frac, text: txt } => {
                let mw = (vw.saturating_sub(text::width(&txt) + 1)).clamp(4, 12);
                let stops = g.t.g_meter;
                g.meter(vx, yy, mw, frac, Some(&stops), None);
                g.line(
                    vx + mw as i32 + 1,
                    yy,
                    vw.saturating_sub(mw + 1),
                    &[p(txt, g.t.fg)],
                );
            }
        }
    }
}

pub fn mode_color(g: &Canvas, mode: &str) -> Rgb {
    if mode == "rule" { g.t.title } else { g.t.warn }
}

/// The TUN glyph: ● on, spinner while switching, ✗ wanted but failed, ○ off.
pub fn tun_glyph(g: &Canvas, app: &App) -> Part {
    if !app.online {
        p("○", g.t.dim)
    } else if app.is_busy("tun") {
        p(spin(app).to_string(), g.t.warn)
    } else if app.tun_on() {
        p("●", g.t.ok)
    } else if app.tun_failed || app.settings.v.tun {
        p("✗", g.t.err)
    } else {
        p("○", g.t.dim)
    }
}

fn header(g: &mut Canvas, app: &App) {
    let w = g.w as i32;
    let mut x = 1;
    x = g.tx(x, 0, "clashtop", g.t.title, true) + 2;
    let long = w >= 110;
    for s in Screen::ALL {
        let name = t(s.name_id(long));
        let act = app.screen == s;
        let tw = text::width(&name) + 3;
        if act {
            g.bg_row(x, 0, tw, g.t.sel_bg);
        }
        g.hit(x, 0, tw, 1, Click::Screen(s));
        let n = s.key();
        g.tx(
            x + 1,
            0,
            SUPERSCRIPT[n],
            if act { g.t.sel_fg } else { g.t.hi },
            act,
        );
        g.tx(x + 2, 0, &name, if act { g.t.sel_fg } else { g.t.fg }, act);
        x += tw as i32;
    }
    let now = crate::time::now_secs();
    let clock = match app.settings.v.clock {
        Clock::Off => String::new(),
        Clock::H12 => crate::time::hms_12(now),
        Clock::H24 => crate::time::hms(now),
    };
    let mode = app.mode();
    let items: Vec<Vec<Part>> = vec![
        vec![pb(clock, g.t.title)],
        canvas::on_all(
            vec![
                p(format!("{} ", t("mode")), g.t.dim),
                pb(crate::actions::mode_name(&mode), mode_color(g, &mode)),
            ],
            Click::Key(KeyCode::Char('m')),
        ),
        canvas::on_all(
            vec![p("tun ", g.t.dim), tun_glyph(g, app)],
            Click::Key(KeyCode::Char('T')),
        ),
        vec![
            p("↓", crate::theme::grad(&g.t.g_down, 1.0)),
            p(format!("{} ", fmt_short(app.traffic.down as f64)), g.t.fg),
            p("↑", crate::theme::grad(&g.t.g_up, 1.0)),
            p(fmt_short(app.traffic.up as f64), g.t.fg),
        ],
    ];
    let mut rx = w - 1;
    for it in &items {
        let iw = parts_width(it) as i32;
        if iw == 0 {
            continue;
        }
        if rx - iw - 2 < x + 1 {
            break;
        }
        g.line(rx - iw, 0, iw as usize, it);
        rx -= iw + 3;
        if rx > x {
            g.put_char(rx + 1, 0, '│', g.t.div);
        }
    }
}

fn footer(g: &mut Canvas, app: &App) {
    let y = g.h as i32 - 1;
    let w = g.w as usize;
    let busy = app.is_busy("core");
    let (glyph, gc) = if busy {
        (format!("{} ", spin(app)), g.t.warn)
    } else if app.online {
        ("● ".to_string(), g.t.ok)
    } else {
        ("○ ".to_string(), g.t.err)
    };
    let ver = if app.online {
        app.version.clone()
    } else {
        app.core.version.clone().unwrap_or_default()
    };
    let mut parts = vec![p(glyph, gc), p(format!("mihomo {ver}"), g.t.fg)];
    if !app.online {
        parts.push(p(" · ", g.t.fg));
        parts.push(p(t("stopped"), g.t.err));
    }
    parts.push(p("  ", g.t.fg));
    parts.push(p(
        app.active_profile().unwrap_or_else(|| t("no-profile")),
        g.t.accent2,
    ));
    let hints: Vec<(&str, String)> = vec![
        ("m", t("mode")),
        ("o", t("settings")),
        ("?", t("help")),
        ("q", t("quit")),
    ];
    let hw: usize = hints
        .iter()
        .map(|(k, l)| text::width(k) + text::width(l) + 2)
        .sum();
    let left = g.line(1, y, w.saturating_sub(hw + 2), &parts);
    let mut rx = w.saturating_sub(hw) as i32;
    for (k, l) in &hints {
        g.tx(rx, y, k, g.t.hi, true);
        g.tx(rx + 1, y, &format!(" {l}"), g.t.dim, false);
        let kw = text::width(k) + text::width(l) + 1;
        if let Some(c) = key_code(k) {
            g.hit(rx, y, kw, 1, Click::Key(c));
        }
        rx += kw as i32 + 1;
    }
    if let Some(toast) = &app.toast {
        let room = w.saturating_sub(hw + left + 6);
        let color = if toast.err { g.t.err } else { g.t.title };
        if text::width(&toast.text) + 2 <= room {
            g.line(
                left as i32 + 4,
                y,
                room,
                &[p("» ", g.t.hi), p(toast.text.clone(), color)],
            );
        } else {
            // too long for the footer: a box above it, wrapped, so nothing is cut off
            let bw = w
                .saturating_sub(4)
                .min(72)
                .min(text::width(&toast.text) + 6)
                .max(20);
            let lines = settings_view::wrap(&toast.text, bw - 4);
            let bh = (lines.len() + 2).min(g.h as usize - 3);
            let (bx, by) = ((w - bw) as i32 - 1, y - bh as i32);
            let col = if toast.err { g.t.err } else { g.t.box_pop };
            g.frame(bx, by, bw as u16, bh as u16, col);
            for (i, l) in lines.iter().take(bh - 2).enumerate() {
                g.tx(bx + 2, by + 1 + i as i32, l, color, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_hints_name_their_key() {
        assert_eq!(key_code("enter"), Some(KeyCode::Enter));
        assert_eq!(key_code("space"), Some(KeyCode::Char(' ')));
        assert_eq!(key_code("U"), Some(KeyCode::Char('U')));
        assert_eq!(key_code("/"), Some(KeyCode::Char('/')));
        // hints for several keys aren't clickable
        assert_eq!(key_code("←→"), None);
        assert_eq!(key_code("u U"), None);
    }
}
