# clashtop roadmap

Requests and planned work after the MVP, in the order they should be done. Each item says why it sits where it does. The MVP's own "later" list is in the [implementation notes](implementation-notes.md#mvp-status); items from it move here when they are scheduled.

Recorded 2026-12-01, from testing the MVP on WSL2 (Debian, Windows Terminal).

## 1. Releases: CI builds and a release schema

**Why first:** every other item needs testing on real machines, and today a test build means someone builds it by hand. Automated builds make every later fix one tag away from the people testing it.

Proposed, not yet decided:

- **Versioning: SemVer, staying on 0.x until the config files are stable.** While on 0.x, a minor version (0.2.0) adds features or changes settings.toml, profiles.json or the config layers; a patch version (0.2.1) only fixes bugs. 1.0 means the file formats are kept compatible from then on.
- **Release on every version tag, minor or patch.** Pushing a tag `vX.Y.Z` runs a release workflow; nothing is released from an untagged commit. Patch releases matter as much as minor ones: the paste fix (`07c5234`) is exactly what a tester needs without waiting for the next feature release.
- **What a release contains:**
  - Static musl binaries for `x86_64` and `aarch64` Linux, as `clashtop-vX.Y.Z-<arch>-linux.tar.gz` with the binary, README and LICENSE. Static builds run on any distro, including older WSL images.
  - A `SHA256SUMS` file for the archives.
  - Release notes generated from the scoped commit subjects since the previous tag, grouped by scope, then edited by hand where needed.
- **Checks before building:** the tag must match `version` in `Cargo.toml`, and the existing CI (tests, clippy, locale checks) must pass on the tagged commit.
- **Builds between releases:** every push to `main` also builds the binaries and keeps them as workflow artifacts for a few days. They are for testing a fix before it is tagged, not a release channel.
- **Version string:** `clashtop --version` should include the commit (`0.2.0 (442e38e)`) so a bug report says exactly which build it came from.
- **Later:** a `.deb`, an AUR package and an install script can come once releases are routine.

Open: whether to also build `armv7` (older Raspberry Pi) and macOS. mihomo publishes both; clashtop's platform code is Linux-only for now.

## 2. Mouse clicks

**Why second:** it is a bug as users see it. clashtop turns on mouse capture, so the terminal stops handling the mouse itself, but only the scroll wheel does anything (`keys::on_mouse` handles `ScrollUp` and `ScrollDown` and nothing else). Clicking a tab, a node or a button is silently ignored.

- **Click targets while drawing:** register a rectangle and an action for each clickable thing, as the mockup's `g.hit` does. The `Hit` type that was removed as unused in the MVP comes back for this.
- **What clicks should do (from the mockup):**
  - Header tabs switch screens; the header's mode opens the mode popup; `tun` toggles TUN.
  - In lists (groups, nodes, connections, profiles, rules), a click selects and a second click acts like `enter`.
  - The proxy groups card on the dashboard opens that group on the Proxies screen; the footer's key hints run their key.
  - In the settings window: tabs, entries, the `◀ ▶` arrows, the `↵` mark and the core button.
  - Confirm popups: `y` and `n`.
- **Text selection:** with capture on, selecting text needs Shift+drag in most terminals (Windows Terminal included). Say so in the help popup, or offer a setting to turn mouse capture off.

## 3. Dashboard card widths

**Why third:** a small, visible fix. At 120 columns the three columns are fixed at 36%, 31% and 33% (43, 37 and 40 cells). The network (wsl2) card cuts values such as `localhost shared with Windows` and `127.0.0.1:7890 · Windows apps can use it`, while the core card has room to spare.

- **Size columns from content:** measure the widest row each card wants (label column plus value), give each column its minimum, and share the remaining width in proportion to what was cut. Fixed percentages stay as the fallback below 100 columns.
- **Shorter values where they help:** for example `kernel 6.18` rather than the full release string, so the cards need less width in the first place.
- **Check at:** 100, 120, 160 and 200 columns, in English and Japanese.

## 4. Subscription details window

**Why here:** the Profiles screen shows details but nothing can be changed without editing `profiles.json` by hand. This also provides the window that the quick actions in item 5 open from.

- **A popup on `enter` or `i`** (with "use" moving to `space` or staying on `enter`; decide when building), showing everything known about the profile: name, URL (masked, with a key to reveal), update interval, last update and its result, usage, expiry, proxy and group counts, the files it uses (subscription copy, overrides, custom rules).
- **Editable fields:** name, URL, update interval, and a per-profile User-Agent that falls back to `subscription.user_agent`. These use the same text fields and validation as the settings window.
- **Saving** writes `profiles.json`. Changing the URL or User-Agent offers to update the profile right away.

## 5. Quick actions on subscriptions

**Why after item 4:** both need the same plumbing (renaming files safely, editing `profiles.json`), and the details window is the natural place to show the actions as buttons as well as keys.

- **Copy link (`y`):** puts the subscription URL on the clipboard through the terminal (OSC 52), which works over SSH and in Windows Terminal. Terminals without OSC 52 support show the URL in a popup to copy by hand. The URL is a secret: never put it in a message or log.
- **Rename (`R`):** renames the profile and its files together: `profiles/<name>.yaml`, `overrides/<name>.yaml` and `rules/<name>.yaml`. If it is the active profile, it regenerates the config. A name already in use is refused.
- **Also worth adding here:** duplicate a profile, open the downloaded subscription file read-only, and copy its custom rules to another profile (from the notes' custom rules section).

## 6. More built-in themes

**Why last:** it changes nothing about what works, and user theme files (also still to do) let anyone add a theme without a release.

- **Candidates:** Catppuccin (Mocha and Latte), Dracula, Solarized (dark and light), One Dark, Everforest, Rosé Pine and Kanagawa. These cover the palettes terminal users already pick, and include two more light themes.
- **Each theme defines every key**, including the three graph gradients, and needs a check in 256-color mode, where close colors merge (see the rendering notes).
- **Do user theme files in the same release:** TOML files in `~/.config/clashtop/themes/`, as the notes' Themes section describes. Then a missing theme is a file away, not a feature request.
