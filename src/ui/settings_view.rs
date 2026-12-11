//! The settings window, options view (btop-like): numbered section tabs,
//! two-row entries with ◀ ▶ choosers, the description beside them.

use crate::app::{App, Click};
use crate::i18n::{label, t, tf};
use crate::keys::choice_index;
use crate::settings::{self, CATEGORIES, DEFS, Def, DefKind, TextKind};
use crate::text;

use super::canvas::{BoxOpts, Canvas, Part, p, scroll_to};
use super::{key, spin, ttl};

/// Word wrap by cells. CJK text breaks between characters, since it has no spaces.
pub fn wrap(s: &str, w: usize) -> Vec<String> {
    let mut out = vec![];
    let mut line = String::new();
    let mut lw = 0;
    let mut word = String::new();
    let mut ww = 0;
    let flush_word = |line: &mut String,
                      lw: &mut usize,
                      word: &mut String,
                      ww: &mut usize,
                      out: &mut Vec<String>| {
        if *lw + *ww > w && *lw > 0 {
            out.push(line.trim_end().to_string());
            *line = String::new();
            *lw = 0;
        }
        line.push_str(word);
        *lw += *ww;
        word.clear();
        *ww = 0;
    };
    for c in s.chars() {
        let cw = text::char_width(c);
        if c == ' ' {
            flush_word(&mut line, &mut lw, &mut word, &mut ww, &mut out);
            if lw > 0 && lw < w {
                line.push(' ');
                lw += 1;
            }
        } else if cw == 2 {
            flush_word(&mut line, &mut lw, &mut word, &mut ww, &mut out);
            if lw + 2 > w {
                out.push(line.trim_end().to_string());
                line.clear();
                lw = 0;
            }
            line.push(c);
            lw += 2;
        } else {
            word.push(c);
            ww += cw;
        }
    }
    flush_word(&mut line, &mut lw, &mut word, &mut ww, &mut out);
    if !line.trim().is_empty() {
        out.push(line.trim_end().to_string());
    }
    out
}

fn value_label(app: &App, d: &Def) -> String {
    match d.kind {
        DefKind::Choice(vals) => match choice_index(app, d.key, vals) {
            Some(i) => label(vals[i].1),
            None => settings::text_of(TextKind::Text, &app.settings.literal(d.key)),
        },
        DefKind::Text(TextKind::Password) => {
            if settings::text_of(TextKind::Password, &app.settings.literal(d.key)).is_empty() {
                t("not-set")
            } else {
                "••••••••".into()
            }
        }
        DefKind::Text(k) => settings::text_of(k, &app.settings.literal(d.key)),
        DefKind::Action => action_label(app),
    }
}

fn action_label(app: &App) -> String {
    let u = &app.update;
    let current = format!("v{}", crate::update::CURRENT);
    if !crate::update::enabled() {
        return t("package-manager");
    }
    if app.is_busy("update") || app.is_busy("relaunch") {
        return format!("{} {}", spin(app), t("downloading"));
    }
    match &u.latest {
        Some(l) if l.is_newer() => tf("update-to", &[("version", (&l.tag).into())]),
        Some(_) => format!("{} · {current}", t("up-to-date")),
        None if app.is_busy("latest") => format!("{} {}", spin(app), t("checking")),
        None => t("check-for-updates"),
    }
}

pub fn draw(g: &mut Canvas, app: &App) {
    let w = (g.w - 4).min(78);
    let h = (g.h - 2).min(24);
    let x = ((g.w - w) / 2) as i32;
    let y = ((g.h - h) / 2) as i32;
    let cur = &DEFS[app.st.i];
    let editing = app.st.edit.is_some();
    let bottom = if editing {
        vec![
            key(g, "enter", "save"),
            key(g, "esc", "cancel"),
            key(g, "←→", "move"),
        ]
    } else {
        vec![
            key(g, "↑↓", "select"),
            key(g, "←→", "change"),
            key(g, "tab", "section"),
            key(g, "r", "reset"),
            key(g, "e", "edit"),
            key(g, "esc", "close"),
        ]
    };
    let mut right = vec![];
    if app.settings.broken.is_some() {
        right.push(vec![p(
            format!("{} · {}", t("read-only"), t("file-has-an-error")),
            g.t.err,
        )]);
    } else if !app.settings.problems.is_empty() {
        right.push(vec![p(
            tf(
                "count-problems",
                &[("count", app.settings.problems.len().into())],
            ),
            g.t.warn,
        )]);
    }
    g.hit(x, y, w as usize, h as usize, Click::Inside);
    g.boxed(
        x,
        y,
        w,
        h,
        g.t.box_pop,
        &ttl(g, &t("options"), None),
        BoxOpts {
            right,
            bottom,
            ..Default::default()
        },
    );

    // section tabs
    let tabs: Vec<String> = CATEGORIES
        .iter()
        .enumerate()
        .map(|(i, c)| format!(" {} {} ", i + 1, t(c)))
        .collect();
    let tw: usize = tabs.iter().map(|s| text::width(s)).sum::<usize>() + tabs.len() - 1;
    let mut tx = x + (w as i32 - tw as i32) / 2;
    for (i, lab) in tabs.iter().enumerate() {
        let on = i == cur.cat;
        let lw = text::width(lab);
        if on {
            g.bg_row(tx, y + 1, lw, g.t.sel_bg);
        }
        g.hit(tx, y + 1, lw, 1, Click::SettingsTab(i));
        g.tx(
            tx + 1,
            y + 1,
            &(i + 1).to_string(),
            if on { g.t.sel_fg } else { g.t.hi },
            true,
        );
        g.tx(
            tx + 3,
            y + 1,
            &t(CATEGORIES[i]),
            if on { g.t.sel_fg } else { g.t.fg },
            on,
        );
        tx += lw as i32 + 1;
    }
    let col = g.t.box_pop;
    g.put_char(x, y + 2, '├', col);
    g.put_char(x + w as i32 - 1, y + 2, '┤', col);
    for i in x + 1..x + w as i32 - 1 {
        g.put_char(i, y + 2, '─', col);
    }
    let lw = 30.min((w as usize - 3) * 44 / 100);
    let dx = x + lw as i32 + 1;
    g.put_char(dx, y + 2, '┬', col);
    for j in y + 3..y + h as i32 - 1 {
        g.put_char(dx, j, '│', g.t.div);
    }
    if g.symbol_at(dx, y + h as i32 - 1) == "─" {
        g.put_char(dx, y + h as i32 - 1, '┴', col);
    }

    // entries: two rows each plus a gap
    let items: Vec<(usize, &Def)> = DEFS
        .iter()
        .enumerate()
        .filter(|(_, d)| d.cat == cur.cat)
        .collect();
    let vis = (h as usize - 4) / 3;
    let pos = items.iter().position(|(i, _)| *i == app.st.i).unwrap_or(0);
    let st = scroll_to(pos, vis, items.len());
    for (k, (i, d)) in items.iter().enumerate().skip(st).take(vis) {
        let yy = y + 4 + ((k - st) * 3) as i32;
        let sel = *i == app.st.i;
        g.hit(x + 1, yy, lw, 2, Click::Setting(*i));
        if sel {
            g.bg_row(x + 1, yy, lw, g.t.sel_bg);
            g.bg_row(x + 1, yy + 1, lw, g.t.sel_bg);
        }
        let name = t(d.name);
        let nw = text::width(&name).min(lw);
        g.tx(
            x + 1 + ((lw - nw) / 2) as i32,
            yy,
            &text::truncate(&name, lw),
            if sel { g.t.sel_fg } else { g.t.title },
            sel,
        );
        let vy = yy + 1;
        match d.kind {
            DefKind::Choice(_) => {
                let v = value_label(app, d);
                let changed = !app.settings.is_default(d.key);
                let vw = text::width(&v).min(lw.saturating_sub(6));
                let cx = x + 1 + ((lw - vw - 4) / 2) as i32;
                g.tx(cx, vy, "◀ ", if sel { g.t.hi } else { g.t.dim }, true);
                g.hit(cx, vy, 2, 1, Click::SettingStep(*i, -1));
                g.hit(cx + 2 + vw as i32, vy, 2, 1, Click::SettingStep(*i, 1));
                g.tx(
                    cx + 2,
                    vy,
                    &text::truncate(&v, vw),
                    if sel {
                        g.t.sel_fg
                    } else if changed {
                        g.t.accent
                    } else {
                        g.t.fg
                    },
                    sel,
                );
                g.tx(
                    cx + 2 + vw as i32,
                    vy,
                    " ▶",
                    if sel { g.t.hi } else { g.t.dim },
                    true,
                );
            }
            DefKind::Text(kind) => {
                let edit = app.st.edit.as_ref().filter(|_| sel);
                let room = lw.saturating_sub(4);
                let raw = match edit {
                    Some(e) if kind == TextKind::Password => "•".repeat(e.text.chars().count()),
                    Some(e) => e.text.clone(),
                    None => value_label(app, d),
                };
                let invalid = edit.is_some_and(|e| settings::validate(kind, &e.text).is_err());
                let fg = if invalid {
                    g.t.err
                } else if sel {
                    g.t.sel_fg
                } else if !app.settings.is_default(d.key) {
                    g.t.accent
                } else {
                    g.t.fg
                };
                match edit {
                    Some(e) => {
                        // the left edge stays put while typing; long values scroll sideways
                        let chars: Vec<char> = raw.chars().collect();
                        // start where the saved value is drawn, so the field doesn't jump on enter
                        let saved = text::truncate(&value_label(app, d), room);
                        let fx = x + 1 + ((lw - text::width(&saved) - 2) / 2) as i32;
                        let room = (x + lw as i32 - 2 - fx).max(4) as usize;
                        let width_before: usize = chars[..e.cur.min(chars.len())]
                            .iter()
                            .map(|c| text::char_width(*c))
                            .sum();
                        let skip_w = width_before.saturating_sub(room.saturating_sub(2));
                        let mut acc = 0;
                        let mut start = 0;
                        while start < chars.len() && acc < skip_w {
                            acc += text::char_width(chars[start]);
                            start += 1;
                        }
                        if start > 0 {
                            g.tx(fx - 1, vy, "‹", g.t.dim, false);
                        }
                        let mut cx = fx;
                        for (ci, c) in chars.iter().enumerate().skip(start) {
                            let cw = text::char_width(*c) as i32;
                            if cx + cw > fx + room as i32 {
                                g.tx(fx + room as i32, vy, "›", g.t.dim, false);
                                break;
                            }
                            let at = ci == e.cur;
                            g.tx_bg(
                                cx,
                                vy,
                                &c.to_string(),
                                if at { g.t.bg } else { fg },
                                at.then_some(g.t.hi),
                                false,
                            );
                            cx += cw;
                        }
                        if e.cur >= chars.len() && cx < fx + room as i32 {
                            g.tx_bg(cx, vy, " ", g.t.bg, Some(g.t.hi), false);
                            cx += 1;
                        }
                        g.tx(cx.max(fx) + 1, vy, "↵", g.t.hi, true);
                        g.hit(cx.max(fx) + 1, vy, 1, 1, Click::SettingRun(*i));
                    }
                    None => {
                        let v = text::truncate(&raw, room);
                        let vw = text::width(&v);
                        let fx = x + 1 + ((lw - vw - 2) / 2) as i32;
                        g.tx(fx, vy, &v, fg, false);
                        // the mark shows only on the highlighted entry; its space is always kept
                        if sel {
                            g.tx(fx + vw as i32 + 1, vy, "↵", g.t.hi, true);
                            g.hit(fx + vw as i32 + 1, vy, 1, 1, Click::SettingRun(*i));
                        }
                    }
                }
            }
            DefKind::Action => {
                let v = format!("[ {} ]", value_label(app, d));
                let vw = text::width(&v).min(lw);
                g.hit(
                    x + 1 + ((lw - vw) / 2) as i32,
                    vy,
                    vw,
                    1,
                    Click::SettingRun(*i),
                );
                g.tx(
                    x + 1 + ((lw - vw) / 2) as i32,
                    vy,
                    &text::truncate(&v, lw),
                    if sel { g.t.sel_fg } else { g.t.accent },
                    true,
                );
            }
        }
    }
    if items.len() > vis {
        g.rline(
            x + 1,
            y + 3,
            lw - 1,
            &[
                p(
                    format!(
                        "{} ",
                        tf(
                            "scroll-position",
                            &[
                                ("first", (st + 1).into()),
                                ("last", (st + vis).min(items.len()).into()),
                                ("total", items.len().into())
                            ]
                        )
                    ),
                    g.t.dim,
                ),
                p(if st > 0 { "▲" } else { " " }, g.t.hi),
                p(if st + vis < items.len() { "▼" } else { " " }, g.t.hi),
            ],
        );
    }

    // description
    let rx = dx + 2;
    let rw = (x + w as i32 - 2 - rx) as usize;
    g.tx_fit(rx, y + 4, &t(cur.name), rw, g.t.title, true);
    let by = y + h as i32 - 5;
    let desc = wrap(&t(cur.desc), rw);
    for (i, l) in desc.iter().enumerate() {
        let yy = y + 6 + i as i32;
        if yy >= by - 1 {
            break;
        }
        g.tx(rx, yy, l, g.t.fg, false);
    }
    let lab = |id: &str, w: usize| text::fit_left(&t(id), w);
    let saved_parts = |g: &Canvas| -> Vec<Part> {
        if app.settings.broken.is_some() {
            vec![
                p(lab("file", 8), g.t.dim),
                p(t("not-saved-until-it-parses"), g.t.err),
            ]
        } else if app.settings.in_file(cur.key) {
            let lit = if cur.key == "controller.secret" {
                "\"••••••••\"".to_string()
            } else {
                app.settings.literal(cur.key)
            };
            vec![
                p(lab("saved", 8), g.t.dim),
                p(format!("{} = {lit}", cur.key), g.t.dim),
            ]
        } else {
            vec![
                p(lab("saved", 8), g.t.dim),
                p(
                    format!("{} · {}", cur.key, t("default-not-in-file")),
                    g.t.dim,
                ),
            ]
        }
    };
    if let Some((_, why)) = app.settings.problems.iter().find(|(k, _)| k == cur.key) {
        g.line(rx, by - 1, rw, &[p(format!("! {why}"), g.t.warn)]);
    }
    match cur.kind {
        DefKind::Action => {
            let u = &app.update;
            let c = &app.core;
            g.line(rx, by - 1, rw, &[p(t("enter-runs-this"), g.t.dim)]);
            g.line(
                rx,
                by,
                rw,
                &[
                    p(lab("installed", 10), g.t.dim),
                    p(format!("v{}", crate::update::CURRENT), g.t.fg),
                ],
            );
            let latest = if !crate::update::enabled() {
                p(t("update-packaged"), g.t.dim)
            } else {
                match (&u.latest, &u.err) {
                    (Some(l), _) => p(
                        l.tag.clone(),
                        if l.is_newer() { g.t.accent } else { g.t.fg },
                    ),
                    (None, Some(e)) => p(e.clone(), g.t.err),
                    (None, None) => p("…", g.t.dim),
                }
            };
            g.line(rx, by + 1, rw, &[p(lab("latest", 10), g.t.dim), latest]);
            // the core that updates with clashtop, or the one clashtop leaves alone
            let core = match &c.bin {
                Some(b) if b.source == crate::core::Source::Bundled => {
                    let v = c.version.clone().unwrap_or_else(|| "?".into());
                    vec![p(format!("{v} · {}", t("bundled")), g.t.fg)]
                }
                Some(b) => vec![
                    p(crate::paths::Paths::pretty(&b.path), g.t.fg),
                    p(format!(" · {}", t("not-updated")), g.t.dim),
                ],
                None => vec![p(t("core-not-found"), g.t.warn)],
            };
            let mut row = vec![p(text::fit_left("mihomo", 10), g.t.dim)];
            row.extend(core);
            g.line(rx, by + 2, rw, &row);
        }
        DefKind::Text(kind) => {
            let status = match &app.st.edit {
                Some(e) => match settings::validate(kind, &e.text) {
                    Ok(None) => vec![p(format!("✓ {}", t("valid")), g.t.ok)],
                    Ok(Some(w)) => vec![p(format!("! {w}"), g.t.warn)],
                    Err(e) => vec![p(format!("✗ {e}"), g.t.err)],
                },
                None => vec![],
            };
            g.line(rx, by - 1, rw, &status);
            let def = settings::text_of(kind, settings::default_literal(cur.key));
            g.line(
                rx,
                by,
                rw,
                &[
                    p(lab("default", 8), g.t.dim),
                    p(if def.is_empty() { t("not-set") } else { def }, g.t.fg),
                ],
            );
            let fmt = match kind {
                TextKind::HostPort => t("format-host-port"),
                TextKind::Port => "1-65535".into(),
                TextKind::Ip => "IPv4 / IPv6".into(),
                TextKind::List => "a, b, c".into(),
                TextKind::Text | TextKind::Password => t("format-text"),
            };
            g.line(
                rx,
                by + 1,
                rw,
                &[p(lab("format", 8), g.t.dim), p(fmt, g.t.fg)],
            );
            let sp = saved_parts(g);
            g.line(rx, by + 2, rw, &sp);
        }
        DefKind::Choice(vals) => {
            let def_i = vals
                .iter()
                .position(|(l, _)| *l == cur.default)
                .unwrap_or(0);
            g.line(
                rx,
                by,
                rw,
                &[
                    p(lab("default", 8), g.t.dim),
                    p(label(vals[def_i].1), g.t.fg),
                ],
            );
            let curi = choice_index(app, cur.key, vals);
            let mut parts = vec![p(lab("values", 8), g.t.dim)];
            for (i, (_, l)) in vals.iter().enumerate() {
                if i > 0 {
                    parts.push(p(" · ", g.t.dim));
                }
                parts.push(p(
                    label(l),
                    if Some(i) == curi {
                        g.t.accent2
                    } else {
                        g.t.dim
                    },
                ));
            }
            g.line(rx, by + 1, rw, &parts);
            let sp = saved_parts(g);
            g.line(rx, by + 2, rw, &sp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wraps_words_and_cjk() {
        assert_eq!(wrap("aa bb cc", 5), vec!["aa bb", "cc"]);
        assert_eq!(wrap("一二三四五", 4), vec!["一二", "三四", "五"]);
        for l in wrap(
            "How often screens redraw and the traffic graph moves one step",
            20,
        ) {
            assert!(crate::text::width(&l) <= 20, "{l}");
        }
    }
}
