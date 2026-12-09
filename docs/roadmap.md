# clashtop roadmap

Requests and planned work after the MVP, in the order they should be done. Each item says why it sits where it does. The MVP's own "later" list is in the [implementation notes](implementation-notes.md#mvp-status); items from it move here when they are scheduled.

Recorded 2026-12-01, from testing the MVP on WSL2 (Debian, Windows Terminal). Item 1 added 2026-12-03.

**Status:** item 1 is built (2026-12-07). Item 2 is built for Linux (2026-12-08, the commit in `--version` 2026-12-09). Item 3 is built (2026-12-09). Item 4 is next. The macOS build is [optional](#optional-macos-build) (2026-12-09).

## 1. Only the tracked core: warn about other cores, never control them

**Built 2026-12-07.** How it was built, and the small choices made along the way, are in the [implementation notes](implementation-notes.md#mvp-status) under "Whose core", "Other cores, as built" and "Toasts".

**Why first:** it replaces behaviour that is wrong today. clashtop treats whatever answers on `controller.address` as its core, so with a Windows client in mirrored mode it shows that client's data, and `T`, mode and node changes act on a core clashtop doesn't own. Known bugs that come from this: `T` on such a core shows the setcap popup for the wrong process (or, as root, switches the other core's TUN on); switching profile or changing ports fails, because the other core is sent a WSL path it can't load; the core card shows the local pid and caps for a core that isn't local.

**The rule:**

- **clashtop controls exactly one core: the one it tracks.** That is its systemd unit, or the process in its pid file, including a binary from `core.path` as long as clashtop started it.
- **It uses the API only if the tracked process owns the controller's socket.** If something else answers on `controller.address`, clashtop treats its own core as not running and says why. It never reads from or sends to that core. The `external` state (`core_external`, the `external` label, the refusals on `s` and `r`) goes away.
- **Every other core is detected from the outside only:**
  - mihomo or Clash processes in WSL that aren't the tracked one;
  - on Windows, through WSL interop: processes (`tasklist.exe`), listening ports (`netstat.exe -ano`), and TUN adapters (`ipconfig.exe`; in mirrored mode they also show inside WSL).
- **Warnings never block clashtop's own core.** Starting, stopping, `T`, mode and nodes keep working; the warning stays visible. A port conflict is the only case where the start itself fails, and `f` resolves it.

**Decided, 2026-12-03:**

- **Where warnings appear: a short tag on the core card, and the full text in a toast.**
  - The tag is a core card row at priority 1, so the lowest-priority rows (ports, uptime) give way first.
  - The tag is at most 22 cells, which is the core card's value column at 100 columns. The outcome word (`TUN`, `:7890`, `ok`) is never cut; a long program name is shortened instead. A test draws the card at 100 columns in every language and fails if a tag is cut.
  - The toast holds the full text, including what may happen. It shows when the other core is first found, when `s` starts the core, and when `T` turns TUN on. `w` shows it again, and so will a click on the card once mouse clicks work (item 3).
  - Long toasts already wrap in a box above the footer. They should also stay up longer in proportion to their length, rather than the fixed 3.6 s (6 s for errors).
- **Toasts are only for other cores (decided 2026-12-04).** A toast shows a warning or information about another mihomo/Clash core, or the result of `f`. One exception (decided 2026-12-08): the neutral toast after an in-app update, which gives the result and whether TUN needs the capability again.
  - General events show no toast. That includes TUN on or off, mode changes, node selection, settings saved, profiles updated, and the core started or stopped. Their result is already visible in the header, the cards and the lists.
  - The other-core toast carries no general-event prefix: `T` with a Windows TUN running shows only the double-proxy warning, not `tun on · …`.
  - Errors keep their toasts (decided 2026-12-08): an action that was refused or failed, such as `that is not a URL` or `switch to another profile before deleting this one`, still says why, so a key never seems to do nothing.
  - In the app, `App::toast` calls for general events are removed as part of this item.
- **Port conflicts: warn, and `f` moves clashtop to free ports in one key.**
  - The mixed port and the controller each move to the next free port, for example 7890 → 7891 and 9090 → 9091.
  - clashtop saves `settings.toml`, regenerates the config and `proxy.env`, and starts the core if the conflict had blocked it.
  - The toast names the new ports and says to `source proxy.env` again in open shells.
  - There is no confirm step: the change is shown, and reversible in settings.
- **Detail about the other core: detailed wording (decided 2026-12-08).** The warning names the program, where it runs, and its ports or pid. Tag `windows ! Clash Verge · TUN`, toast `Clash Verge on Windows · TUN on · …`, followed by the outcome. The short version (`another core is running`) was drafted and dropped.
- **The current `external` behaviour is replaced, not kept behind a setting.**

**What the warnings say may happen:**

| Situation | Tag (detailed) | Outcome in the toast |
| --- | --- | --- |
| Windows core with TUN on (either network mode) | `windows ! Clash Verge · TUN` | WSL traffic may pass through it as well, so apps can go through two proxies; turning on clashtop's TUN as well makes this more likely |
| Windows core on clashtop's ports, mirrored mode | `windows ! FlClash · :7890` (red) | clashtop's core can't start while it holds them; apps set to `127.0.0.1:7890` reach it, not clashtop; if it sets the Windows system proxy, WSL can copy it into `http_proxy`; `f` moves clashtop to free ports |
| Another mihomo in WSL | `wsl ! mihomo · pid 977` | clashtop won't stop or change it; if it turns on TUN or takes clashtop's ports, traffic may go through two proxies |
| Windows core, no TUN, ports not shared (NAT, or different ports) | `windows Clash Verge · ok` (dim) | no conflict with clashtop's core; in mirrored mode, apps set to its port reach it, not clashtop |

**The mockup** shows all of this. Pick a case in its Other core menu and try `s`, `f`, `T` and `w`. Its 100 × 30 size shows the narrowest core card.

## 2. Releases: CI builds and a release schema

**Why second:** every later item needs testing on real machines, and today a test build means someone builds it by hand. Automated builds make every later fix one tag away from the people testing it.

Decided 2026-12-08 unless marked as proposed. **Linux releases are built** (2026-12-08): `.github/workflows/release.yml` for a tag, `build.yml` for the archives, `mihomo-bump.yml` for the core; the [implementation notes](implementation-notes.md#core-distribution) describe the bundled core and the in-app update. The commit in `--version` was added 2026-12-09. The macOS build became an [optional item](#optional-macos-build) on 2026-12-09.

- **Versioning: CalVer, `YY.M.MINOR` (changed 2026-12-07 from SemVer).**
  - `YY` is the two-digit year and `M` the month with no leading zero. Cargo only accepts SemVer syntax, which forbids leading zeros: `26.1.0` is valid, `26.01.0` is rejected.
  - `MINOR` counts releases within the month, starting at 0 each month. The first release in December 2026 is `26.12.0`; the next one that month is `26.12.1`, and the first in January is `27.1.0`.
  - The same form is used everywhere: `version` in `Cargo.toml`, tags (`v26.12.0`), archive names and `clashtop --version`. Nothing converts between forms.
  - The version no longer says whether settings.toml, profiles.json or the config layers changed, so the release notes must say so whenever they do.
- **Every tagged version is published as a release.**
  - Pushing a tag `vYY.M.MINOR` runs the release workflow. Nothing is released from an untagged commit.
  - A fix reaches testers before the next tag through the builds kept for every push to `main` (below).
- **Platforms: Linux, and macOS as an option.**
  - Linux: static musl binaries for `x86_64` and `aarch64`. Static builds run on any distro, including older WSL images.
  - macOS is optional (2026-12-09); see [Optional: macOS build](#optional-macos-build).
  - `armv7` is not built for now.
- **What a release contains:**
  - One archive per platform, `clashtop-vYY.M.MINOR-<arch>-<linux|macos>.tar.gz`, with clashtop, the pinned mihomo beside it, README, LICENSE, and mihomo's license and source note. There is no archive without mihomo.
  - mihomo's source for the pinned version (upstream's source and `vendor.tar.gz`), because mihomo is GPL-3.0.
  - A `SHA256SUMS` file for every file of the release.
  - Release notes generated from the scoped commit subjects since the previous tag, grouped by scope and naming the bundled mihomo, then edited by hand where needed.
- **The core comes with clashtop (decided 2026-12-08).** Each release bundles the mihomo version pinned in `packaging/mihomo.toml` (`amd64-v1` and `arm64`), downloaded from upstream and checked against the pinned SHA-256. clashtop finds it beside its executable, after `core.path` and before PATH, and never downloads or upgrades mihomo on its own.
  - A daily workflow opens a pull request when upstream releases a newer mihomo. A release that only bumps the core is fine.
- **In-app update of the whole install (decided 2026-12-08).** The **updates** button in settings and `clashtop update` install the latest release over this one: a CalVer "newer than" check, SHA-256 verification, a test run of both new binaries, a swap by rename, TUN turned off before the core restarts (the new file has no capabilities), a relaunch, and one neutral toast with the result and `T` to grant the capability again. It needs a writable install folder and says so otherwise; packaged builds turn it off with `--no-default-features`.
- **Checks before building:** the tag must match `version` in `Cargo.toml`, and the existing CI (tests, clippy, locale checks) must pass on the tagged commit.
- **Builds between releases:** every push to `main` also builds the binaries and keeps them as workflow artifacts for a few days. They are for testing a fix before it is tagged, not a release channel.
- **Version string (built 2026-12-09):** `clashtop --version` and the help popup include the commit (`26.12.0 (442e38e)`), so a bug report says exactly which build it came from. `build.rs` reads it from git; a build without git shows the version alone, and packagers can set `CLASHTOP_COMMIT`. The version stays the second word, which is what the updater's test run reads.
- **Later:** a `.deb`, an AUR package and an install script can come once releases are routine.

## 3. Mouse clicks

**Built 2026-12-09.** What each click does, and the choices made while building, are in the [implementation notes](implementation-notes.md#mvp-status) under "Mouse clicks, as built". Text selection is Shift+drag, said in the help popup; there is no setting to turn mouse capture off.

**Why third:** it is a bug as users see it. clashtop turns on mouse capture, so the terminal stops handling the mouse itself, but only the scroll wheel does anything (`keys::on_mouse` handles `ScrollUp` and `ScrollDown` and nothing else). Clicking a tab, a node or a button is silently ignored.

- **Click targets while drawing:** register a rectangle and an action for each clickable thing, as the mockup's `g.hit` does. The `Hit` type that was removed as unused in the MVP comes back for this.
- **What clicks should do (from the mockup):**
  - Header tabs switch screens; the header's mode opens the mode popup; `tun` toggles TUN.
  - In lists (groups, nodes, connections, profiles, rules), a click selects and a second click acts like `enter`.
  - The proxy groups card on the dashboard opens that group on the Proxies screen; the footer's key hints run their key.
  - In the settings window: tabs, entries, the `◀ ▶` arrows, the `↵` mark and the core button.
  - Confirm popups: `y` and `n`.
- **Text selection:** with capture on, selecting text needs Shift+drag in most terminals (Windows Terminal included). Say so in the help popup, or offer a setting to turn mouse capture off.

## 4. Dashboard card widths

**Why fourth:** a small, visible fix. At 120 columns the three columns are fixed at 36%, 31% and 33% (43, 37 and 40 cells). The network (wsl2) card cuts values such as `localhost shared with Windows` and `127.0.0.1:7890 · Windows apps can use it`, while the core card has room to spare.

- **Size columns from content:** measure the widest row each card wants (label column plus value), give each column its minimum, and share the remaining width in proportion to what was cut. Fixed percentages stay as the fallback below 100 columns.
- **Shorter values where they help:** for example `kernel 6.18` rather than the full release string, so the cards need less width in the first place.
- **Check at:** 100, 120, 160 and 200 columns, in English and Japanese.

## 5. Subscription details window

**Why here:** the Profiles screen shows details but nothing can be changed without editing `profiles.json` by hand. This also provides the window that the quick actions in item 6 open from.

- **A popup on `enter` or `i`** (with "use" moving to `space` or staying on `enter`; decide when building), showing everything known about the profile: name, URL (masked, with a key to reveal), update interval, last update and its result, usage, expiry, proxy and group counts, the files it uses (subscription copy, overrides, custom rules).
- **Editable fields:** name, URL, update interval, and a per-profile User-Agent that falls back to `subscription.user_agent`. These use the same text fields and validation as the settings window.
- **Saving** writes `profiles.json`. Changing the URL or User-Agent offers to update the profile right away.

## 6. Quick actions on subscriptions

**Why after item 5:** both need the same plumbing (renaming files safely, editing `profiles.json`), and the details window is the natural place to show the actions as buttons as well as keys.

- **Copy link (`y`):** puts the subscription URL on the clipboard through the terminal (OSC 52), which works over SSH and in Windows Terminal. Terminals without OSC 52 support show the URL in a popup to copy by hand. The URL is a secret: never put it in a message or log.
- **Rename (`R`):** renames the profile and its files together: `profiles/<name>.yaml`, `overrides/<name>.yaml` and `rules/<name>.yaml`. If it is the active profile, it regenerates the config. A name already in use is refused.
- **Also worth adding here:** duplicate a profile, open the downloaded subscription file read-only, and copy its custom rules to another profile (from the notes' custom rules section).

## 7. More built-in themes

**Why last:** it changes nothing about what works, and user theme files (also still to do) let anyone add a theme without a release.

- **Candidates:** Catppuccin (Mocha and Latte), Dracula, Solarized (dark and light), One Dark, Everforest, Rosé Pine and Kanagawa. These cover the palettes terminal users already pick, and include two more light themes.
- **Each theme defines every key**, including the three graph gradients, and needs a check in 256-color mode, where close colors merge (see the rendering notes).
- **Do user theme files in the same release:** TOML files in `~/.config/clashtop/themes/`, as the notes' Themes section describes. Then a missing theme is a file away, not a feature request.

## Optional: macOS build

**Recorded 2026-12-09 as optional.** It has no place in the order above: it is done when there is time, or when someone asks for it. Until then, releases are Linux only.

**Why optional:** clashtop is used on Linux and WSL today. A macOS build needs platform code that doesn't exist yet, and a real Mac to check it on.

- **Unsigned (decided 2026-12-09).** Releases are not signed with a Developer ID or notarized, so no Apple Developer account is needed. Users allow the binaries by hand once.
  - Apple Silicon only runs signed code, but an ad-hoc signature is enough, and the Rust and Go linkers already add one. Nothing extra is done in CI.
  - Files from an archive downloaded in a browser are quarantined, and Gatekeeper refuses to open `clashtop` and `mihomo` the first time. The README says how to allow them: `xattr -d com.apple.quarantine clashtop mihomo` in the install folder, or **Open Anyway** in System Settings → Privacy & Security, once for each file.
  - Archives downloaded with `curl`, and the in-app update, are not quarantined, so later updates need no extra step.
  - Signing and notarization can be added later without changing anything else.
- **Compile:** Linux-only code (`/proc`, `getifaddrs` details, capabilities, `wslinfo`) goes behind `cfg(target_os)`.
- **Core:** pin mihomo's `darwin-amd64-v1` and `darwin-arm64` files in `packaging/mihomo.toml` and bundle them like the Linux ones. Run the core as a background process with a pid file; a launchd agent can replace that later, as systemd does on Linux. The in-app update needs a `-macos` target.
- **TUN:** needs root on macOS, since there are no file capabilities. The setcap popup becomes an explanation of running the core with `sudo`.
- **Network card:** interface, address, gateway and DNS from macOS's own tools (`route`, `scutil`), and the system proxy (`networksetup`) in place of GNOME's.
- **Builds:** `x86_64` (Intel) and `aarch64` (Apple Silicon) on GitHub's macOS runners, as `clashtop-vYY.M.MINOR-<arch>-macos.tar.gz`.
- **Checked on a real Mac** before it ships.
