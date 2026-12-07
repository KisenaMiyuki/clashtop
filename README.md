# clashtop

A btop-style terminal UI for [mihomo](https://github.com/MetaCubeX/mihomo): manage subscriptions, choose proxies and watch traffic from one keyboard-driven screen. Linux first, with WSL2 as the main target.

![clashtop's dashboard at 120×36, with mihomo running and two downloads in progress](docs/screenshot.png)

**Status: MVP.** clashtop runs mihomo, switches subscriptions, picks nodes and shows live traffic, connections and logs. The [implementation notes](docs/implementation-notes.md#mvp-status) list what is in and what comes next.

## Build and install

clashtop is a single Rust binary. It needs Rust 1.85 or newer.

```bash
cargo install --path .
```

Or build it in place; the binary is `target/release/clashtop`:

```bash
cargo build --release
```

mihomo is not included. On first start, press `s` and clashtop downloads the matching release from mihomo's GitHub releases, checks its SHA-256, and starts it. To use a mihomo you already have, set `core.path` in `settings.toml` or put `mihomo` on your `PATH`.

## First run

1. Run `clashtop`.
2. Press `3` for Profiles, then `a`, paste your subscription URL and press `enter`. The first profile becomes the active one.
3. Press `s` to start mihomo (the first time, this downloads it).
4. Send your shell through the proxy: `source ~/.config/clashtop/proxy.env`.

mihomo keeps running after you quit clashtop with `q`. It runs as the `clashtop-mihomo` systemd user service when a user manager is available, and otherwise as a background process (the default on WSL2 unless systemd is enabled there).

## Keys

| Key | Where | What it does |
| --- | --- | --- |
| `1`–`6` | anywhere | Dashboard, Proxies, Profiles, Connections, Logs, Rules |
| `m` | anywhere | Mode: rule, global or direct |
| `T` | anywhere | TUN on or off |
| `s` | anywhere | Start or stop mihomo (stopping asks first) |
| `w` | anywhere | Show the warning about another mihomo or Clash core again |
| `f` | anywhere | Move clashtop to free ports when another core holds them |
| `o` `,` `F2` | anywhere | Settings |
| `O` | anywhere | Settings, at the theme |
| `?` | anywhere | Help |
| `q` | anywhere | Quit (mihomo keeps running) |
| `S` `-` `+` `r` | Dashboard | Shared or separate traffic scales, refresh rate, restart mihomo |
| `enter` `t` `/` `tab` | Proxies | Select a node, test the group, filter, switch panels |
| `a` `u` `U` `enter` `x` `e` | Profiles | Add, update one, update all, use, delete, edit overrides |
| `d` `D` `space` `←→` `/` | Connections | Close one, close all, pause, sort, filter |
| `l` `space` `/` `c` `G` | Logs | Level, pause, search, clear, follow |
| `e` `u` `U` `/` | Rules | Edit custom rules, update rule providers, filter |

## Other cores

clashtop controls only its own core: the `clashtop-mihomo` service, or the process it started and recorded in its pid file. It talks to the API only while that process owns the controller's port, so a Windows client sharing localhost in mirrored WSL, or a mihomo started by hand, is never read from or changed.

Other mihomo and Clash cores are found from the outside: processes inside WSL, and on Windows through `tasklist.exe`, `netstat.exe` and `ipconfig.exe`. The core card shows the one that matters most, such as `windows ! Clash Verge · TUN`, and a toast says what it may cause. `w` shows that again. If another core holds clashtop's ports, `f` moves clashtop to the next free ones, saves them, rewrites `proxy.env` (run `source` again in open shells) and starts the core.

## TUN

`T` turns TUN on through mihomo's API, then reads the config back, because the switch can succeed while creating the interface fails. mihomo needs `CAP_NET_ADMIN` for TUN. If the running core lacks it, clashtop shows the fix and runs it for you when you press `s` in that popup:

```bash
sudo setcap cap_net_admin,cap_net_bind_service+ep ~/.local/share/clashtop/core/mihomo
```

Upgrading the core replaces the file and drops the capability, so clashtop asks again after an upgrade.

## Files

| Path | Contents |
| --- | --- |
| `~/.config/clashtop/settings.toml` | Settings. Edited from the settings window or by hand; clashtop keeps your comments and order |
| `~/.config/clashtop/overrides/<profile>.yaml` | Your changes to a profile's config (DNS, TUN stack, hosts). `e` on the Profiles screen |
| `~/.config/clashtop/rules/<profile>.yaml` | Custom rules, placed before the subscription's. `e` on the Rules screen |
| `~/.config/clashtop/proxy.env` | `http_proxy` and friends for shells |
| `~/.local/share/clashtop/profiles.json` | Your subscriptions and their usage (private: it holds the URLs) |
| `~/.local/share/clashtop/run/config.yaml` | The config mihomo runs, generated from the profile, its overrides and settings.toml |
| `~/.local/share/clashtop/core/mihomo` | The managed mihomo binary |
| `~/.local/state/clashtop/mihomo.log` | mihomo's output when it runs as a background process |

`CLASHTOP_HOME=/some/dir` keeps everything under one folder instead.

## Command line

```bash
clashtop core download          # download and verify the latest mihomo for this machine
clashtop core install FILE.gz   # install a release file you brought yourself (offline)
clashtop core path              # which mihomo clashtop uses
clashtop paths                  # where clashtop keeps its files
```

## Languages

English, 简体中文, 繁體中文, 文言, 喵喵中文 and 日本語, chosen with `language` in the settings window. The text lives in [`locales/`](locales/) as Fluent files; see [its README](locales/README.md) to edit or add a language.

## Development

```bash
cargo fmt                        # rustfmt's defaults; CI runs cargo fmt --check
cargo test
cargo clippy
python3 tools/check_locales.py   # needs: pip install fluent.syntax
python3 tools/missing_ids.py     # message ids the code uses that English lacks
```

| Path | Contents |
| --- | --- |
| [`docs/roadmap.md`](docs/roadmap.md) | What comes next, in order: releases, mouse clicks, card widths, subscription details and quick actions, more themes |
| [`docs/implementation-notes.md`](docs/implementation-notes.md) | Every design decision and pitfall: rendering, the config layers, TUN, platforms, settings, languages, core distribution, MVP status |
| [`docs/mockup/index.html`](docs/mockup/index.html) | Interactive mockup of the full design, drawn cell by cell. Open it in a browser |
| `src/` | The app: `api.rs` (mihomo's REST API), `core.rs` (running and downloading mihomo), `confgen.rs` (config layers), `settings.rs` (settings.toml), `ui/` (screens) |

clashtop talks to mihomo only through its external controller: REST calls, and newline-delimited JSON streams for traffic, memory and logs.

## License

MIT, see [LICENSE](LICENSE). mihomo, which clashtop controls but does not include, is licensed separately under GPL-3.0.
