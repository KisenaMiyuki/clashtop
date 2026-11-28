# clashtop

A btop-style terminal UI for [mihomo](https://github.com/MetaCubeX/mihomo): manage subscriptions, choose proxies and watch traffic from one keyboard-driven screen. Linux first, with WSL2 as the main target.

**Status: design done, implementation not started.** This repository holds the design and the translations; the Rust code comes next.

## What's here

| Path | Contents |
| --- | --- |
| [`docs/implementation-notes.md`](docs/implementation-notes.md) | Every design decision and pitfall: rendering, the config layers, TUN, the exit IP, platforms, settings, languages, core distribution, and the proposed MVP |
| [`docs/mockup/index.html`](docs/mockup/index.html) | Interactive mockup of the whole interface, drawn cell by cell on a fixed character grid. Open it in a browser; the keys work as described in its help (`?`) |
| [`locales/`](locales/) | Interface text in Fluent format: English, 简体中文, 繁體中文, 文言, 喵喵中文 and 日本語 |
| [`tools/check_locales.py`](tools/check_locales.py) | Checks every language against English: same message ids, same variables |

## Design in brief

- **Talks to mihomo only through its API** (REST and WebSocket on the external controller). mihomo runs as its own process, as a systemd user service where available, and keeps running after clashtop exits.
- **mihomo is not bundled.** clashtop downloads and manages the core as a separate file, or uses one already installed. mihomo is GPL-3.0 and is not part of this repository.
- **Planned stack:** Rust, ratatui, crossterm, tokio, fluent-rs.

## License

MIT, see [LICENSE](LICENSE). mihomo, which clashtop controls but does not include, is licensed separately under GPL-3.0.
