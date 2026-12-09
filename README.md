# clashtop

A btop-style terminal UI for [mihomo](https://github.com/MetaCubeX/mihomo): manage subscriptions, choose proxies and watch traffic from one keyboard-driven screen. Linux first, with WSL2 as the main target.

![clashtop's dashboard at 120×36, with mihomo running and two downloads in progress](docs/screenshot.png)

**Status: MVP.** clashtop runs mihomo, switches subscriptions, picks nodes and shows live traffic, connections and logs. The [implementation notes](docs/implementation-notes.md#mvp-status) list what is in and what comes next.

## Install

One line installs the latest release and links it as `~/.local/bin/clashtop`:

```bash
d=${INSTALL_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/clashtop/app}; v=$(curl -fsSLo /dev/null -w '%{url_effective}' https://github.com/KisenaMiyuki/clashtop/releases/latest); v=${v##*/}; a=$(uname -m | sed s/arm64/aarch64/); o=$(uname -s | tr A-Z a-z | sed s/darwin/macos/); mkdir -p "$d" ~/.local/bin && curl -fsSL "https://github.com/KisenaMiyuki/clashtop/releases/download/$v/clashtop-$v-$a-$o.tar.gz" | tar -xz --strip-components=1 -C "$d" && ln -sf "$d/clashtop" ~/.local/bin/clashtop
```

It finds the latest tag, picks the archive for your CPU and system (`x86_64` or `aarch64`, `linux`), and extracts it into `~/.local/share/clashtop/app`, with `mihomo` beside `clashtop`. That folder sits next to clashtop's own data (profiles and mihomo's working files) but holds only the program. To put it elsewhere, set an absolute path first, such as `INSTALL_DIR=~/apps/clashtop;` before the command.

- **Again:** running it again installs the latest release over the same folder, even while the core runs. Restart the core (`r`) to use the new one, and press `T` if you use TUN, to grant the new file its capability.
- **`PATH`:** if `clashtop` isn't found afterwards, `~/.local/bin` isn't on your `PATH`. macOS never adds it, and some Linux setups add it only at login once the folder exists. Add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc` or `~/.bashrc`.
- **Checksums:** the one-liner doesn't check `SHA256SUMS`; the in-app update does.

Or download the archive for your machine from the [releases page](https://github.com/KisenaMiyuki/clashtop/releases), `clashtop-vYY.M.MINOR-x86_64-linux.tar.gz` or `-aarch64-linux`, and extract it wherever you keep programs:

```bash
tar -xzf clashtop-v26.12.0-x86_64-linux.tar.gz -C ~/apps
ln -s ~/apps/clashtop-v26.12.0-x86_64-linux/clashtop ~/.local/bin/clashtop
```

The folder holds `clashtop` and `mihomo` side by side: each release ships the mihomo build it was tested with (pinned in [`packaging/mihomo.toml`](packaging/mihomo.toml)), and clashtop runs the `mihomo` next to its own executable, following symlinks. Keep the two together; a symlink to `clashtop` is fine, a copy of `clashtop` alone isn't.

clashtop finds mihomo in this order:

1. `core.path` in `settings.toml`, if set. If that file doesn't exist, clashtop says so instead of using another one.
2. `mihomo` beside clashtop's executable.
3. `mihomo` on your `PATH`.

clashtop never downloads or upgrades mihomo by itself. A newer mihomo comes with the next clashtop release.

### Updating

The **updates** button in settings (`o`, general section), or `clashtop update`, installs the latest clashtop release over this one. It checks clashtop's GitHub releases, downloads the archive for your machine, verifies its SHA-256, test-runs the new `clashtop` and `mihomo`, and swaps each file in by rename. Then it restarts the core and reopens clashtop on the new version, with one toast giving the result. If TUN was on, it is turned off first, because the new mihomo file needs the capability again (`T` grants it). It replaces only files the install already has, so a `clashtop` you copied on its own stays on its own. The install folder must be writable by you; if it isn't, update the way you installed it, or extract the new archive over it yourself. `core.download_mirror` in `settings.toml` sets a URL prefix for downloads, for networks where GitHub is hard to reach.

### Uninstalling

This stops the core (the systemd unit, or the background process), removes the unit, the program folder and the link. Your settings, profiles and logs stay:

```bash
d=${INSTALL_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/clashtop/app}; systemctl --user disable --now clashtop-mihomo.service 2>/dev/null; rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/clashtop-mihomo.service"; systemctl --user daemon-reload 2>/dev/null; pkill -f "$d/mihomo"; rm -rf "$d" ~/.local/bin/clashtop
```

Then remove `source ~/.config/clashtop/proxy.env` from your shell's startup file if you added it, and open a new shell. If you also want your settings, subscriptions, overrides, custom rules and logs gone:

```bash
rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/clashtop" "${XDG_DATA_HOME:-$HOME/.local/share}/clashtop" "${XDG_STATE_HOME:-$HOME/.local/state}/clashtop"
```

If you granted mihomo a capability for TUN, it went with the file. Nothing else is left: clashtop changes no system files.

### Building from source

clashtop is a single Rust binary. It needs Rust 1.85 or newer.

```bash
cargo build --release
```

The binary is `target/release/clashtop`; put a `mihomo` beside it, on your `PATH`, or set `core.path`. Packagers build with `--no-default-features`, which leaves out the in-app update so the package manager updates clashtop and mihomo instead.

### License

clashtop is MIT-licensed. The bundled mihomo is a separate program under GPL-3.0: its license is `mihomo-LICENSE` in the archive, and `mihomo-SOURCE.md` says where its source is. Each release attaches mihomo's source for the version it ships.

## First run

1. Run `clashtop`.
2. Press `3` for Profiles, then `a`, paste your subscription URL and press `enter`. The first profile becomes the active one.
3. Press `s` to start mihomo.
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
sudo setcap cap_net_admin,cap_net_bind_service+ep ~/.local/share/clashtop/app/mihomo
```

An update replaces the file, which drops the capability. So the update turns TUN off before the core restarts, and its toast says to press `T` to grant the capability again.

## Files

| Path | Contents |
| --- | --- |
| `~/.config/clashtop/settings.toml` | Settings. Edited from the settings window or by hand; clashtop keeps your comments and order |
| `~/.config/clashtop/overrides/<profile>.yaml` | Your changes to a profile's config (DNS, TUN stack, hosts). `e` on the Profiles screen |
| `~/.config/clashtop/rules/<profile>.yaml` | Custom rules, placed before the subscription's. `e` on the Rules screen |
| `~/.config/clashtop/proxy.env` | `http_proxy` and friends for shells |
| `~/.local/share/clashtop/profiles.json` | Your subscriptions and their usage (private: it holds the URLs) |
| `~/.local/share/clashtop/run/config.yaml` | The config mihomo runs, generated from the profile, its overrides and settings.toml |
| `~/.local/state/clashtop/mihomo.log` | mihomo's output when it runs as a background process |

`CLASHTOP_HOME=/some/dir` keeps everything under one folder instead.

## Command line

```bash
clashtop core path              # which mihomo clashtop uses, and why
clashtop update                 # update clashtop and the mihomo beside it to the latest release
clashtop update --check         # only say whether a newer release exists
clashtop paths                  # where clashtop keeps its files, and where it is installed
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
| [`docs/roadmap.md`](docs/roadmap.md) | What comes next, in order: card widths, subscription details and quick actions, more themes; an optional macOS build |
| [`docs/implementation-notes.md`](docs/implementation-notes.md) | Every design decision and pitfall: rendering, the config layers, TUN, platforms, settings, languages, core distribution, MVP status |
| [`docs/mockup/index.html`](docs/mockup/index.html) | Interactive mockup of the full design, drawn cell by cell. Open it in a browser |
| [`packaging/mihomo.toml`](packaging/mihomo.toml) | The mihomo version and file hashes each release bundles; a daily workflow opens a pull request when upstream releases a newer one |
| `tools/package.sh` | Builds one release archive; `.github/workflows/release.yml` runs it for a tag `vYY.M.MINOR` |
| `src/` | The app: `api.rs` (mihomo's REST API), `core.rs` (finding and running mihomo), `update.rs` (updating the install), `confgen.rs` (config layers), `settings.rs` (settings.toml), `ui/` (screens) |

clashtop talks to mihomo only through its external controller: REST calls, and newline-delimited JSON streams for traffic, memory and logs.

## License

MIT, see [LICENSE](LICENSE). mihomo, which the release archives include beside clashtop as a separate program, is licensed separately under GPL-3.0; see [License](#license) under Install.
