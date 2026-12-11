//! clashtop: a btop-style terminal interface for the mihomo proxy core.

mod actions;
mod api;
mod app;
mod confgen;
mod core;
mod i18n;
mod keys;
mod live;
mod others;
mod paths;
mod platform;
mod profiles;
mod settings;
mod sockets;
mod text;
mod theme;
mod time;
mod ui;
mod update;

use std::io::{self, Write};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, EventStream, KeyEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use futures_util::StreamExt;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::app::{App, External};
use crate::paths::Paths;

const HELP: &str = "\
clashtop: a btop-style terminal interface for the mihomo proxy core

usage:
  clashtop                    open the interface
  clashtop core path          print which mihomo clashtop uses
  clashtop update             update clashtop and the mihomo beside it to the latest release
  clashtop update --check     only say whether a newer release exists
  clashtop paths              print where clashtop keeps its files
  clashtop --version

mihomo ships beside clashtop in each release. To use another one, set
core.path in settings.toml or put mihomo on your PATH.
Settings live in ~/.config/clashtop/settings.toml; press o in the interface.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let paths = Paths::detect();
    match a.as_slice() {
        [] => run_tui(paths, None),
        // the new clashtop after an in-app update, started by the old one
        ["--after-update", from, note] => run_tui(
            paths,
            Some(app::AfterUpdate {
                from: from.to_string(),
                note: update::CapNote::from_arg(note),
            }),
        ),
        ["-h" | "--help" | "help"] => {
            println!("{HELP}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("clashtop {}", update::long_version());
            Ok(())
        }
        ["paths"] => {
            println!("config  {}", paths.config.display());
            println!("data    {}", paths.data.display());
            println!("state   {}", paths.state.display());
            if let Some(d) = core::install_dir() {
                println!("install {}", d.display());
            }
            println!("config.yaml  {}", paths.run_config().display());
            Ok(())
        }
        ["core", "path"] => {
            let s = settings::Settings::load(&paths.settings());
            match core::locate(s.v.core_path.as_deref()) {
                Some(b) => {
                    let v = core::binary_version(&b.path).unwrap_or_else(|| "?".into());
                    let src = match b.source {
                        core::Source::Bundled => "bundled with clashtop",
                        core::Source::External if s.v.core_path.is_some() => "core.path",
                        core::Source::External => "PATH",
                    };
                    println!("{} ({v}, {src})", b.path.display());
                    Ok(())
                }
                None => bail!("{}", core::not_found_reason(s.v.core_path.as_deref())),
            }
        }
        ["update"] => update_cli(&paths, false),
        ["update", "--check"] => update_cli(&paths, true),
        _ => {
            eprintln!("{HELP}");
            bail!("unknown arguments: {}", args.join(" "))
        }
    }
}

/// `clashtop update`: the same steps as the settings button, printed.
fn update_cli(paths: &Paths, check_only: bool) -> Result<()> {
    let s = settings::Settings::load(&paths.settings());
    let rt = tokio::runtime::Runtime::new()?;
    let rel = rt.block_on(update::latest(&s.v.mirror))?;
    if !rel.is_newer() {
        println!(
            "clashtop {} is up to date (latest release {})",
            update::CURRENT,
            rel.tag
        );
        return Ok(());
    }
    println!("clashtop {} → {} is available", update::CURRENT, rel.tag);
    if check_only {
        return Ok(());
    }
    let dir = update::install_dir()?;
    let mut s = s;
    let bin = dir.join("mihomo");
    // what is true before the files change: the old file's capabilities go with it
    let ours = core::locate(s.v.core_path.as_deref()).is_some_and(|b| b.path == bin);
    let had_caps = core::file_has_net_admin(&bin) == Some(true);
    let sup = core::supervisor();
    let running = core::status(sup, paths, Some(&bin)).running;
    println!("downloading {}", rel.asset);
    let data = rt.block_on(update::download(&rel))?;
    let i = update::install(&data, &rel.tag, &dir)?;
    println!(
        "updated clashtop v{} → v{} in {} (sha256 verified)",
        i.from,
        i.to,
        dir.display()
    );
    let Some(v) = &i.core else {
        return Ok(());
    };
    println!("mihomo is now {v}");
    let note = update::CapNote::decide(true, ours, s.v.tun, had_caps);
    if note == update::CapNote::TunOff {
        // the new file has no capabilities: TUN goes off before the core restarts on it
        s.set("tun", "false")?;
        let active = profiles::Index::load(paths).active;
        confgen::generate(paths, &s.v, active.as_deref())?;
        println!("turned TUN off");
    }
    if running && ours {
        core::restart(sup, &bin, paths)?;
        println!("restarted the core");
    }
    if note != update::CapNote::None {
        println!("the new mihomo needs the capability again for TUN:");
        println!("  {}", core::setcap_command(&bin));
    }
    Ok(())
}

type Term = Terminal<CrosstermBackend<io::Stdout>>;

fn setup() -> Result<Term> {
    enable_raw_mode()?;
    let mut out = io::stdout();
    // bracketed paste: a paste arrives as one event, so a trailing newline in it can't submit early
    execute!(
        out,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableFocusChange,
        EnableBracketedPaste,
        Clear(ClearType::All)
    )?;
    Ok(Terminal::new(CrosstermBackend::new(out))?)
}

fn restore() {
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        DisableBracketedPaste,
        DisableFocusChange,
        DisableMouseCapture,
        LeaveAlternateScreen,
        crossterm::cursor::Show
    );
}

fn run_tui(paths: Paths, after: Option<app::AfterUpdate>) -> Result<()> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    let rt = tokio::runtime::Runtime::new()?;
    let mut term = setup()?;
    let r = rt.block_on(event_loop(&mut term, paths, after));
    restore();
    // the runtime's threads must be gone before exec
    drop(rt);
    match r? {
        Some(i) => relaunch(&i),
        None => Ok(()),
    }
}

/// Replaces this process with the clashtop an update just installed.
fn relaunch(i: &update::Installed) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let exe = i.dir.join("clashtop");
    let err = std::process::Command::new(&exe)
        .args(["--after-update", &i.from, i.note.arg()])
        .exec();
    Err(err).with_context(|| format!("starting {}", exe.display()))
}

/// Runs until quit; returns the update to relaunch into, if one was installed.
async fn event_loop(
    term: &mut Term,
    paths: Paths,
    after: Option<app::AfterUpdate>,
) -> Result<Option<update::Installed>> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(paths, tx);
    if let Some(a) = after {
        actions::after_update(&mut app, a);
    }
    let mut events = EventStream::new();
    let mut draw_tick = tokio::time::interval(Duration::from_millis(100));
    let mut refresh_at = tokio::time::Instant::now();
    loop {
        let mut hits = Vec::new();
        term.draw(|f| hits = ui::draw(f, &app))?;
        app.hits = hits;
        let animating = !app.busy.is_empty() || app.px.testing.is_some();
        tokio::select! {
            ev = events.next() => match ev {
                Some(Ok(Event::Key(k))) if k.kind != KeyEventKind::Release => keys::on_key(&mut app, k),
                Some(Ok(Event::Mouse(m))) => keys::on_mouse(&mut app, m),
                Some(Ok(Event::Paste(s))) => keys::on_paste(&mut app, &s),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
                None => break,
            },
            Some(m) = rx.recv() => {
                app.on_msg(m);
                // take whatever else is queued before drawing again
                while let Ok(m) = rx.try_recv() {
                    app.on_msg(m);
                }
            }
            _ = tokio::time::sleep_until(refresh_at) => {
                app.on_refresh();
                refresh_at = tokio::time::Instant::now() + Duration::from_millis(app.settings.v.refresh_ms);
            }
            _ = draw_tick.tick(), if animating => {}
        }
        if let Some(i) = app.relaunch.take() {
            return Ok(Some(i));
        }
        if app.quit {
            break;
        }
        if let Some(ext) = app.external.take() {
            // the TUI steps aside: the event reader must stop so it doesn't steal the editor's input
            drop(events);
            restore();
            let ok = run_external(&ext);
            // a new terminal: its first frame redraws every cell (no cursor query, which the
            // old event reader could swallow)
            *term = setup()?;
            events = EventStream::new();
            match ext {
                External::Editor { then, .. } => actions::after_edit(&mut app, then),
                External::Setcap(_) => actions::after_setcap(&mut app, ok),
            }
        }
    }
    Ok(None)
}

fn run_external(ext: &External) -> bool {
    let mut out = io::stdout();
    let _ = writeln!(out);
    match ext {
        External::Editor { file, .. } => {
            let editor = std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "vi".into());
            let mut parts = editor.split_whitespace();
            let prog = parts.next().unwrap_or("vi");
            std::process::Command::new(prog)
                .args(parts)
                .arg(file)
                .status()
                .is_ok_and(|s| s.success())
        }
        External::Setcap(bin) => {
            println!("clashtop: granting TUN capabilities to {}", bin.display());
            println!("$ {}", core::setcap_command(bin));
            let ok = std::process::Command::new("sudo")
                .args(["setcap", "cap_net_admin,cap_net_bind_service+ep"])
                .arg(bin)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                println!("setcap failed; press enter to go back");
                let mut s = String::new();
                let _ = io::stdin().read_line(&mut s);
            }
            ok
        }
    }
}
