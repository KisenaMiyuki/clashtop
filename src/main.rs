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
  clashtop core install FILE  install a mihomo release file (.gz) you downloaded
  clashtop core download      download the latest mihomo release for this machine
  clashtop core path          print which mihomo clashtop uses
  clashtop paths              print where clashtop keeps its files
  clashtop --version

Settings live in ~/.config/clashtop/settings.toml; press o in the interface.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let paths = Paths::detect();
    match a.as_slice() {
        [] => run_tui(paths),
        ["-h" | "--help" | "help"] => {
            println!("{HELP}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("clashtop {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["paths"] => {
            println!("config  {}", paths.config.display());
            println!("data    {}", paths.data.display());
            println!("state   {}", paths.state.display());
            println!("core    {}", paths.managed_core().display());
            println!("config.yaml  {}", paths.run_config().display());
            Ok(())
        }
        ["core", "path"] => {
            let s = settings::Settings::load(&paths.settings());
            match core::locate(&paths, s.v.core_path.as_deref()) {
                Some(b) => {
                    let v = core::binary_version(&b.path).unwrap_or_else(|| "?".into());
                    let src = if b.source == core::Source::Managed {
                        "managed"
                    } else {
                        "external"
                    };
                    println!("{} ({v}, {src})", b.path.display());
                    Ok(())
                }
                None => bail!("no mihomo found; run `clashtop core download` or set core.path"),
            }
        }
        ["core", "install", file] => {
            let data = std::fs::read(file).with_context(|| format!("reading {file}"))?;
            println!(
                "sha256 {}  {file}",
                core::sha256_file(std::path::Path::new(file))?
            );
            println!("compare it with the release's published checksum before trusting the file");
            let v = core::install_bytes(&data, &paths)?;
            println!("installed mihomo {v} at {}", paths.managed_core().display());
            Ok(())
        }
        ["core", "download"] => {
            let s = settings::Settings::load(&paths.settings());
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(async {
                let rel = core::latest_release(&s.v.mirror).await?;
                println!("downloading {} ({})", rel.asset, rel.tag);
                let v = core::download_and_install(&rel, &paths).await?;
                println!(
                    "installed mihomo {v} at {} (sha256 verified)",
                    paths.managed_core().display()
                );
                Ok(())
            })
        }
        _ => {
            eprintln!("{HELP}");
            bail!("unknown arguments: {}", args.join(" "))
        }
    }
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

fn run_tui(paths: Paths) -> Result<()> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    let rt = tokio::runtime::Runtime::new()?;
    let mut term = setup()?;
    let r = rt.block_on(event_loop(&mut term, paths));
    restore();
    r
}

async fn event_loop(term: &mut Term, paths: Paths) -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(paths, tx);
    let mut events = EventStream::new();
    let mut draw_tick = tokio::time::interval(Duration::from_millis(100));
    let mut refresh_at = tokio::time::Instant::now();
    loop {
        term.draw(|f| ui::draw(f, &app))?;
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
    Ok(())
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
