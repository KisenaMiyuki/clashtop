//! Keyboard and mouse input.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use crate::actions::{self as act, MODES};
use crate::app::{App, Click, Edit, Input, InputFor, Popup, SORTS, Screen};
use crate::i18n::{t, tf};
use crate::settings::{self, CATEGORIES, DEFS, DefKind};

fn up(k: &KeyCode) -> bool {
    matches!(k, KeyCode::Up | KeyCode::Char('k'))
}
fn down(k: &KeyCode) -> bool {
    matches!(k, KeyCode::Down | KeyCode::Char('j'))
}

fn step(cur: usize, len: usize, delta: i64) -> usize {
    if len == 0 {
        return 0;
    }
    (cur as i64 + delta).clamp(0, len as i64 - 1) as usize
}

pub fn on_key(app: &mut App, k: KeyEvent) {
    if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('c')) {
        app.quit = true;
        return;
    }
    if app.input.is_some() {
        return input_key(app, k);
    }
    if let Some(p) = app.popup.clone() {
        return popup_key(app, p, k);
    }
    match k.code {
        KeyCode::Char('q') => app.quit = true,
        KeyCode::Char(c @ '1'..='6') => act::go(app, Screen::ALL[c as usize - '1' as usize]),
        KeyCode::Char('m') => {
            let cur = MODES.iter().position(|m| *m == app.mode()).unwrap_or(0);
            app.popup = Some(Popup::Mode(cur));
        }
        KeyCode::Char('T') => act::toggle_tun(app),
        KeyCode::Char('s') => act::start_stop(app),
        KeyCode::Char('f') => act::move_to_free_ports(app),
        KeyCode::Char('w') => {
            if !app.warn_other() {
                app.toast(crate::i18n::t("other-none-found"), false);
            }
        }
        KeyCode::Char('o') | KeyCode::Char(',') | KeyCode::F(2) => open_settings(app, None),
        KeyCode::Char('O') => open_settings(app, Some("theme")),
        KeyCode::Char('?') => app.popup = Some(Popup::Help),
        _ => screen_key(app, k),
    }
}

fn open_settings(app: &mut App, at: Option<&str>) {
    if let Some(key) = at {
        if let Some(i) = DEFS.iter().position(|d| d.key == key) {
            app.st.i = i;
        }
    }
    app.st.edit = None;
    app.popup = Some(Popup::Settings);
    if app.update.latest.is_none() {
        act::fetch_latest(app);
    }
}

fn filter_of(app: &mut App, s: Screen) -> Option<&mut String> {
    match s {
        Screen::Proxies => Some(&mut app.px.filter),
        Screen::Conns => Some(&mut app.cn.filter),
        Screen::Logs => Some(&mut app.lg.filter),
        Screen::Rules => Some(&mut app.rl.filter),
        _ => None,
    }
}

fn input_key(app: &mut App, k: KeyEvent) {
    let Some(inp) = app.input.as_mut() else {
        return;
    };
    match k.code {
        KeyCode::Esc => {
            if let InputFor::Filter(s) = inp.for_ {
                if let Some(f) = filter_of(app, s) {
                    f.clear();
                }
            }
            app.input = None;
        }
        KeyCode::Enter => {
            let Some(inp) = app.input.take() else { return };
            if inp.for_ == InputFor::AddProfile {
                act::add_profile(app, inp.text);
            }
        }
        KeyCode::Backspace => {
            inp.text.pop();
        }
        KeyCode::Char(c) => inp.text.push(c),
        _ => {}
    }
    // filters apply as you type
    if let Some(Input {
        for_: InputFor::Filter(s),
        text,
    }) = app.input.clone()
    {
        if let Some(f) = filter_of(app, s) {
            *f = text;
        }
        match s {
            Screen::Proxies => app.px.n = 0,
            Screen::Conns => app.cn.sel = 0,
            Screen::Rules => app.rl.sel = 0,
            _ => {}
        }
    }
}

fn popup_key(app: &mut App, p: Popup, k: KeyEvent) {
    match p {
        Popup::Confirm(c) => match k.code {
            KeyCode::Char('y') | KeyCode::Enter => {
                app.popup = None;
                act::run_pending(app, c.action);
            }
            KeyCode::Char('n') | KeyCode::Esc | KeyCode::Char('q') => app.popup = None,
            _ => {}
        },
        Popup::Mode(cur) => match k.code {
            c if up(&c) => app.popup = Some(Popup::Mode((cur + 2) % 3)),
            c if down(&c) => app.popup = Some(Popup::Mode((cur + 1) % 3)),
            KeyCode::Char('r') => act::set_mode(app, "rule"),
            KeyCode::Char('g') => act::set_mode(app, "global"),
            KeyCode::Char('d') => act::set_mode(app, "direct"),
            KeyCode::Enter => act::set_mode(app, MODES[cur]),
            KeyCode::Esc | KeyCode::Char('m') | KeyCode::Char('q') => app.popup = None,
            _ => {}
        },
        Popup::Help => {
            if matches!(
                k.code,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
            ) {
                app.popup = None;
            }
        }
        Popup::Cap => match k.code {
            KeyCode::Char('s') | KeyCode::Enter => act::grant_cap(app),
            KeyCode::Esc | KeyCode::Char('q') => app.popup = None,
            _ => {}
        },
        Popup::Settings => settings_key(app, k),
    }
}

fn screen_key(app: &mut App, k: KeyEvent) {
    let page = 10;
    match app.screen {
        Screen::Dash => match k.code {
            KeyCode::Char('S') => {
                let lit = if app.settings.v.traffic_shared {
                    "\"separate\""
                } else {
                    "\"shared\""
                };
                app.save_setting("traffic.scale", lit);
            }
            KeyCode::Char('-') | KeyCode::Char('+') | KeyCode::Char('=') => {
                let plus = k.code != KeyCode::Char('-');
                let cur = app.settings.v.refresh_ms;
                let next = if plus {
                    cur + 500
                } else {
                    cur.saturating_sub(500)
                };
                if !(1000..=3000).contains(&next) {
                    let id = if plus {
                        "setting-at-highest"
                    } else {
                        "setting-at-lowest"
                    };
                    app.toast(
                        tf(
                            id,
                            &[
                                ("setting", (&t("refresh-rate")).into()),
                                ("value", (&app.refresh_label()).into()),
                            ],
                        ),
                        true,
                    );
                } else {
                    let label = if next % 1000 == 0 {
                        format!("\"{}s\"", next / 1000)
                    } else {
                        format!("\"{:.1}s\"", next as f64 / 1000.0)
                    };
                    app.save_setting("refresh", &label);
                }
            }
            KeyCode::Char('r') => act::restart_core(app),
            _ => {}
        },
        Screen::Proxies => {
            let gl = app.groups.len();
            let nl = app
                .groups
                .get(app.px.g)
                .map(|g| app.group_items(g).len())
                .unwrap_or(0);
            let move_by = |app: &mut App, d: i64| {
                if app.px.nodes_focus {
                    app.px.n = step(app.px.n, nl, d);
                } else {
                    let g = step(app.px.g, gl, d);
                    if g != app.px.g {
                        app.px.g = g;
                        app.px.n = 0;
                    }
                }
            };
            match k.code {
                c if up(&c) => move_by(app, -1),
                c if down(&c) => move_by(app, 1),
                KeyCode::PageUp => move_by(app, -page),
                KeyCode::PageDown => move_by(app, page),
                KeyCode::Home | KeyCode::Char('g') => move_by(app, -100_000),
                KeyCode::End | KeyCode::Char('G') => move_by(app, 100_000),
                KeyCode::Tab | KeyCode::BackTab => app.px.nodes_focus = !app.px.nodes_focus,
                KeyCode::Left | KeyCode::Char('h') => app.px.nodes_focus = false,
                KeyCode::Right | KeyCode::Char('l') => app.px.nodes_focus = true,
                KeyCode::Enter => {
                    if app.px.nodes_focus {
                        act::select_node(app)
                    } else {
                        app.px.nodes_focus = true
                    }
                }
                KeyCode::Char('t') => act::test_group(app),
                KeyCode::Char('/') => {
                    app.input = Some(Input {
                        for_: InputFor::Filter(Screen::Proxies),
                        text: app.px.filter.clone(),
                    })
                }
                KeyCode::Esc => app.px.filter.clear(),
                _ => {}
            }
        }
        Screen::Profiles => {
            let n = app.profiles.profiles.len();
            match k.code {
                c if up(&c) => app.pf.sel = step(app.pf.sel, n, -1),
                c if down(&c) => app.pf.sel = step(app.pf.sel, n, 1),
                KeyCode::Char('a') => {
                    app.input = Some(Input {
                        for_: InputFor::AddProfile,
                        text: String::new(),
                    })
                }
                KeyCode::Char('u') => act::update_profile(app, app.pf.sel),
                KeyCode::Char('U') => act::update_all_profiles(app),
                KeyCode::Enter => act::use_profile(app),
                KeyCode::Char('x') | KeyCode::Delete => act::ask_delete_profile(app),
                KeyCode::Char('e') => act::edit_overrides(app),
                _ => {}
            }
        }
        Screen::Conns => {
            let n = app.conn_list().len();
            match k.code {
                c if up(&c) => app.cn.sel = step(app.cn.sel, n, -1),
                c if down(&c) => app.cn.sel = step(app.cn.sel, n, 1),
                KeyCode::PageUp => app.cn.sel = step(app.cn.sel, n, -page),
                KeyCode::PageDown => app.cn.sel = step(app.cn.sel, n, page),
                KeyCode::Home | KeyCode::Char('g') => app.cn.sel = 0,
                KeyCode::End | KeyCode::Char('G') => app.cn.sel = n.saturating_sub(1),
                KeyCode::Char('d') | KeyCode::Delete => act::close_selected(app),
                KeyCode::Char('D') => act::close_all(app, false),
                KeyCode::Char(' ') => app.cn.paused = !app.cn.paused,
                KeyCode::Left | KeyCode::Char('h') => {
                    app.cn.sort = (app.cn.sort + SORTS.len() - 1) % SORTS.len()
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    app.cn.sort = (app.cn.sort + 1) % SORTS.len()
                }
                KeyCode::Char('/') => {
                    app.input = Some(Input {
                        for_: InputFor::Filter(Screen::Conns),
                        text: app.cn.filter.clone(),
                    })
                }
                KeyCode::Esc => app.cn.filter.clear(),
                _ => {}
            }
        }
        Screen::Logs => {
            let n = app.log_list().len();
            let scroll = |app: &mut App, d: i64| {
                app.lg.scroll =
                    (app.lg.scroll as i64 + d).clamp(0, n.saturating_sub(1) as i64) as usize;
            };
            match k.code {
                c if up(&c) => scroll(app, 1),
                c if down(&c) => scroll(app, -1),
                KeyCode::PageUp => scroll(app, page),
                KeyCode::PageDown => scroll(app, -page),
                KeyCode::Char('l') => app.lg.level = (app.lg.level + 1) % 4,
                KeyCode::Char('L') => app.lg.level = (app.lg.level + 3) % 4,
                KeyCode::Char(' ') => {
                    app.lg.paused = !app.lg.paused;
                    if !app.lg.paused {
                        app.lg.scroll = 0;
                    }
                }
                KeyCode::Char('c') => {
                    app.logs.clear();
                    app.lg.scroll = 0;
                }
                KeyCode::Char('G') | KeyCode::End => {
                    app.lg.scroll = 0;
                    app.lg.paused = false;
                }
                KeyCode::Char('/') => {
                    app.input = Some(Input {
                        for_: InputFor::Filter(Screen::Logs),
                        text: app.lg.filter.clone(),
                    })
                }
                KeyCode::Esc => app.lg.filter.clear(),
                _ => {}
            }
        }
        Screen::Rules => {
            let rn = app.rules.len();
            let pn = app.rule_providers.len();
            match k.code {
                c if up(&c) => {
                    if app.rl.providers_focus {
                        app.rl.psel = step(app.rl.psel, pn, -1)
                    } else {
                        app.rl.sel = step(app.rl.sel, rn, -1)
                    }
                }
                c if down(&c) => {
                    if app.rl.providers_focus {
                        app.rl.psel = step(app.rl.psel, pn, 1)
                    } else {
                        app.rl.sel = step(app.rl.sel, rn, 1)
                    }
                }
                KeyCode::PageUp => app.rl.sel = step(app.rl.sel, rn, -page),
                KeyCode::PageDown => app.rl.sel = step(app.rl.sel, rn, page),
                KeyCode::Tab | KeyCode::BackTab => app.rl.providers_focus = !app.rl.providers_focus,
                KeyCode::Char('e') => act::edit_rules(app),
                KeyCode::Char('u') => act::update_rule_providers(app, false),
                KeyCode::Char('U') => act::update_rule_providers(app, true),
                KeyCode::Char('/') => {
                    app.input = Some(Input {
                        for_: InputFor::Filter(Screen::Rules),
                        text: app.rl.filter.clone(),
                    })
                }
                KeyCode::Esc => app.rl.filter.clear(),
                _ => {}
            }
        }
    }
}

// ───────────── settings window ─────────────

fn cat_items(cat: usize) -> Vec<usize> {
    DEFS.iter()
        .enumerate()
        .filter(|(_, d)| d.cat == cat)
        .map(|(i, _)| i)
        .collect()
}

/// The index of the current value among a choice's presets.
pub fn choice_index(app: &App, key: &str, vals: &[(&str, &str)]) -> Option<usize> {
    let cur: toml_edit::Value = app.settings.literal(key).parse().ok()?;
    let norm = |v: &toml_edit::Value| {
        let mut v = v.clone();
        v.decor_mut().clear();
        v.to_string()
    };
    vals.iter().position(|(lit, _)| {
        lit.parse::<toml_edit::Value>()
            .map(|v| norm(&v) == norm(&cur))
            .unwrap_or(false)
    })
}

fn settings_key(app: &mut App, k: KeyEvent) {
    let d = &DEFS[app.st.i];
    if app.st.edit.is_some() {
        return edit_key(app, d, k);
    }
    match k.code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('o') => app.popup = None,
        c if up(&c) || down(&c) => {
            // ↑↓ wrap inside the section, never into the next one
            let items = cat_items(d.cat);
            let pos = items.iter().position(|i| *i == app.st.i).unwrap_or(0);
            let n = items.len();
            let next = if up(&c) {
                (pos + n - 1) % n
            } else {
                (pos + 1) % n
            };
            app.st.i = items[next];
        }
        KeyCode::Tab | KeyCode::BackTab => {
            let n = CATEGORIES.len();
            let cat = if k.code == KeyCode::Tab {
                (d.cat + 1) % n
            } else {
                (d.cat + n - 1) % n
            };
            app.st.i = cat_items(cat)[0];
        }
        KeyCode::Char(c @ '1'..='5') => app.st.i = cat_items(c as usize - '1' as usize)[0],
        KeyCode::Left | KeyCode::Right | KeyCode::Char('h') | KeyCode::Char('l') => {
            let right = matches!(k.code, KeyCode::Right | KeyCode::Char('l'));
            match d.kind {
                DefKind::Choice(vals) => cycle(app, d, vals, if right { 1 } else { -1 }),
                DefKind::Text(_) | DefKind::Action => app.toast(t("enter-runs-this"), true),
            }
        }
        KeyCode::Enter | KeyCode::Char(' ') => match d.kind {
            DefKind::Choice(vals) => cycle(app, d, vals, 1),
            DefKind::Text(kind) => {
                let text = settings::text_of(kind, &app.settings.literal(d.key));
                let cur = text.chars().count();
                app.st.edit = Some(Edit { text, cur });
            }
            DefKind::Action => act::update_clashtop(app),
        },
        KeyCode::Char('r') => match d.kind {
            DefKind::Action => app.toast(t("enter-runs-this"), true),
            _ => if app.save_setting(d.key, settings::default_literal(d.key)) {},
        },
        KeyCode::Char('e') => {
            app.popup = None;
            act::edit_settings(app);
        }
        _ => {}
    }
}

fn cycle(app: &mut App, d: &settings::Def, vals: &[(&str, &str)], dir: i64) {
    let n = vals.len() as i64;
    let cur = choice_index(app, d.key, vals);
    let next = match cur {
        None => 0,
        Some(i) => {
            let j = i as i64 + dir;
            if d.key == "refresh" {
                // the refresh rate stops at the ends instead of wrapping
                if !(0..n).contains(&j) {
                    let id = if dir > 0 {
                        "setting-at-highest"
                    } else {
                        "setting-at-lowest"
                    };
                    app.toast(
                        tf(
                            id,
                            &[
                                ("setting", (&t(d.name)).into()),
                                ("value", (&crate::i18n::label(vals[i].1)).into()),
                            ],
                        ),
                        true,
                    );
                    return;
                }
                j
            } else {
                j.rem_euclid(n)
            }
        }
    };
    app.save_setting(d.key, vals[next as usize].0);
}

fn edit_key(app: &mut App, d: &settings::Def, k: KeyEvent) {
    let DefKind::Text(kind) = d.kind else {
        app.st.edit = None;
        return;
    };
    let Some(e) = app.st.edit.as_mut() else {
        return;
    };
    let len = e.text.chars().count();
    let byte = |s: &str, ci: usize| s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len());
    match k.code {
        KeyCode::Esc => app.st.edit = None,
        KeyCode::Enter => {
            let text = e.text.clone();
            match settings::validate(kind, &text) {
                Err(msg) => app.toast(msg, true),
                Ok(_) => {
                    let lit = settings::text_literal(kind, &text);
                    if app.save_setting(d.key, &lit) {
                        app.st.edit = None;
                    }
                }
            }
        }
        KeyCode::Left => e.cur = e.cur.saturating_sub(1),
        KeyCode::Right => e.cur = (e.cur + 1).min(len),
        KeyCode::Home => e.cur = 0,
        KeyCode::End => e.cur = len,
        KeyCode::Backspace if e.cur > 0 => {
            let b = byte(&e.text, e.cur - 1);
            e.text.remove(b);
            e.cur -= 1;
        }
        KeyCode::Delete if e.cur < len => {
            let b = byte(&e.text, e.cur);
            e.text.remove(b);
        }
        KeyCode::Char(c) => {
            let b = byte(&e.text, e.cur);
            e.text.insert(b, c);
            e.cur += 1;
        }
        _ => {}
    }
}

// ───────────── clicks ─────────────

/// A left click at a cell: runs the topmost target there. With a popup
/// open, a click outside it closes it, as `esc` would.
fn on_press(app: &mut App, x: u16, y: u16) {
    let (x, y) = (x as i32, y as i32);
    match &app.input {
        // typing a URL: a stray click must not lose it
        Some(Input {
            for_: InputFor::AddProfile,
            ..
        }) => return,
        // a filter stays as typed, as with enter
        Some(_) => app.input = None,
        None => {}
    }
    let hit = app
        .hits
        .iter()
        .rev()
        .find(|h| x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h)
        .map(|h| h.click);
    match hit {
        Some(c) => on_click(app, c),
        None => match app.popup {
            Some(Popup::Mode(_) | Popup::Help | Popup::Cap) => app.popup = None,
            Some(Popup::Settings) if app.st.edit.is_none() => app.popup = None,
            _ => {}
        },
    }
}

pub fn on_click(app: &mut App, c: Click) {
    let press = |app: &mut App, code: KeyCode| on_key(app, KeyEvent::new(code, KeyModifiers::NONE));
    match c {
        Click::Key(code) => press(app, code),
        Click::Screen(s) => act::go(app, s),
        Click::Group(i) => {
            if app.px.g != i {
                app.px.g = i;
                app.px.n = 0;
            }
            app.px.nodes_focus = false;
        }
        Click::Node(i) => {
            let again = app.px.n == i && app.px.nodes_focus;
            app.px.n = i;
            app.px.nodes_focus = true;
            if again {
                act::select_node(app);
            }
        }
        Click::OpenGroup(i) => {
            app.px.g = i;
            app.px.n = 0;
            app.px.nodes_focus = false;
            act::go(app, Screen::Proxies);
        }
        Click::Conn(i) => app.cn.sel = i,
        Click::Profile(i) => {
            let again = app.pf.sel == i;
            app.pf.sel = i;
            if again {
                act::use_profile(app);
            }
        }
        Click::Rule(i) => {
            app.rl.sel = i;
            app.rl.providers_focus = false;
        }
        Click::Provider(i) => {
            app.rl.psel = i;
            app.rl.providers_focus = true;
        }
        Click::LogLevel(l) => app.lg.level = l,
        Click::Mode(i) => act::set_mode(app, MODES[i]),
        Click::SettingsTab(cat) => {
            app.st.edit = None;
            app.st.i = cat_items(cat)[0];
        }
        Click::Setting(i) => {
            if app.st.i != i {
                app.st.edit = None;
                app.st.i = i;
            }
        }
        Click::SettingStep(i, dir) => {
            app.st.edit = None;
            app.st.i = i;
            press(
                app,
                if dir < 0 {
                    KeyCode::Left
                } else {
                    KeyCode::Right
                },
            );
        }
        Click::SettingRun(i) => {
            if app.st.i != i {
                app.st.edit = None;
                app.st.i = i;
            }
            press(app, KeyCode::Enter);
        }
        Click::Inside => {}
    }
}

/// Pasted text goes into whatever is being typed: a filter, a profile URL or
/// a settings field. Line breaks and other control characters are dropped,
/// so pasting never submits on its own.
pub fn on_paste(app: &mut App, s: &str) {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return;
    }
    if let Some(inp) = app.input.as_mut() {
        inp.text.push_str(clean);
        if let Input {
            for_: InputFor::Filter(scr),
            text,
        } = inp.clone()
        {
            if let Some(f) = filter_of(app, scr) {
                *f = text;
            }
        }
        return;
    }
    if let (Some(Popup::Settings), Some(e)) = (&app.popup, app.st.edit.as_mut()) {
        let b = e
            .text
            .char_indices()
            .nth(e.cur)
            .map(|(b, _)| b)
            .unwrap_or(e.text.len());
        e.text.insert_str(b, clean);
        e.cur += clean.chars().count();
    }
}

pub fn on_mouse(app: &mut App, m: MouseEvent) {
    let d: i64 = match m.kind {
        MouseEventKind::ScrollUp => -3,
        MouseEventKind::ScrollDown => 3,
        MouseEventKind::Down(MouseButton::Left) => return on_press(app, m.column, m.row),
        _ => return,
    };
    if app.popup.is_some() || app.input.is_some() {
        return;
    }
    match app.screen {
        Screen::Proxies => {
            let gl = app.groups.len();
            if app.px.nodes_focus {
                let nl = app
                    .groups
                    .get(app.px.g)
                    .map(|g| app.group_items(g).len())
                    .unwrap_or(0);
                app.px.n = step(app.px.n, nl, d);
            } else {
                app.px.g = step(app.px.g, gl, d);
                app.px.n = 0;
            }
        }
        Screen::Conns => {
            let n = app.conn_list().len();
            app.cn.sel = step(app.cn.sel, n, d);
        }
        Screen::Logs => {
            let n = app.log_list().len() as i64;
            app.lg.scroll = (app.lg.scroll as i64 - d).clamp(0, (n - 1).max(0)) as usize;
        }
        Screen::Rules => app.rl.sel = step(app.rl.sel, app.rules.len(), d),
        Screen::Profiles => app.pf.sel = step(app.pf.sel, app.profiles.profiles.len(), d.signum()),
        Screen::Dash => {}
    }
}
