# clashtop implementation notes

These are the decisions and pitfalls that came up while designing the clashtop interface; build them into the real app. The [interactive mockup](mockup/index.html) shows most of them working, using sample data. Each section lists what the mockup already shows first, then what is still only a note.

## Terminal grid and text rendering

Every string clashtop draws must take exactly the number of cells its width function says, or box borders shift on that row.

- **One width function for everything.** Truncation, padding and column layout all use the same cell-width count. CJK characters take 2 cells; cut long names with `…` without splitting a wide character.
- **Flag emoji (regional indicator pairs) are rendered as a 2-cell country-code badge by default.** Terminals disagree on their width, and Windows Terminal has no flag glyphs at all.
- **Keep the raw name for the API.** The badge is display only. `PUT /proxies/<group>` must receive the exact original name, flag included.
- **Filter on the plain form.** Convert flags to letters before matching, so `/hk` finds `🇭🇰 香港 01`.
- **Other emoji.** Most group-name emoji (`🚀`, `🐟`) are a stable 2 cells and can pass through. Characters that become emoji only through the invisible variation selector U+FE0F (for example `☁️`) are ambiguous: strip the selector or always count them as 2 cells.
- **Truecolor to 256-color fallback.** Map each color to the nearest of the xterm 6×6×6 cube or the gray ramp, whichever is closer. Some theme colors collapse together (the mockup's selection red turns gray), so themes may need explicit 256-color overrides.

## Config pipeline and persisted settings

clashtop builds `run/config.yaml` from three layers. Each later layer wins, and each one owns its own set of keys.

```mermaid
flowchart LR
  sub["Subscription<br/>downloaded YAML:<br/>proxies, groups, rules"] --> ovr["User overrides<br/>one file per profile:<br/>dns, tun.stack, hosts,<br/>custom rules"]
  ovr --> set["clashtop settings<br/>settings.toml:<br/>tun, mode, ports,<br/>controller, ip.hidden"]
  set --> run["run/config.yaml<br/>generated, never hand-edited"]
  keys["T, m and * keys<br/>PATCH live, then save"] --> set
  run -- "on (re)start" --> core["mihomo"]
```

Each layer overrides the one before it; clashtop settings win.

A live change (`T`, `m`, `*`) takes effect at once through the API, and the setting is also saved so it survives the next regeneration.

- **The overrides file must not own `tun.enable`.** If the overrides file and the `T` key both set it, they compete. Overrides keep the TUN options (`stack`, `auto-route`); clashtop settings decide whether TUN is on.
- **Persist mode and `ip.hidden` the same way.** A live `PATCH /configs` is lost whenever mihomo restarts, a subscription updates or the profile changes.
- **Every live change does both:** `PATCH /configs` for the immediate effect, then a write to `settings.toml`.
- **`e` opens the overrides in `$EDITOR`;** mihomo reloads the config when the editor exits.

* **Decided: clashtop settings own the connection values.** The mixed port (`proxy.port`), bind address (`proxy.bind`), controller address and controller secret live only in `settings.toml` and apply to every profile. The overrides template drops `mixed-port`, `allow-lan`/`bind-address`, `external-controller` and `secret`. If an overrides file sets one anyway, it is ignored, and the Profiles screen shows a warning naming the line.
* **Per-profile files** sit in the overrides layer: `overrides/<profile>.yaml` (DNS, TUN stack, hosts, sniffer) and `rules/<profile>.yaml` (custom rules).

## TUN

`T` toggles TUN from any screen with no confirmation; clicking `tun` in the header does the same. Every switch runs these steps:

1. **Preflight.** Check that `/dev/net/tun` exists, and that the running mihomo has `CAP_NET_ADMIN`: read `CapEff` from `/proc/<pid>/status`, not `getcap`, which only reports the file on disk.
2. **Apply** with `PATCH /configs {"tun":{"enable":true}}`.
3. **Verify.** Re-read `GET /configs` and watch the log for the `[TUN]` startup line or an error. The PATCH can succeed while interface creation fails.
4. **Save** the choice to clashtop settings (see the config pipeline).

When the capability is missing:

- **Show a popup with the fix**, not a silent failure: `sudo setcap cap_net_admin,cap_net_bind_service+ep <core path>`. To run it, leave the TUI's full-screen view for the sudo prompt, the same way `$EDITOR` is launched.
- **Restart the core after `setcap`.** File capabilities apply only when the process starts.
- **Re-check after every update.** An update replaces the bundled mihomo, which drops its file capabilities, so TUN quietly fails after the next restart. Decided: if TUN was on, the update turns it off before the core restarts, and the new clashtop says so in a neutral toast that points at `T`; `T` opens the capability popup, and one key there runs setcap, leaving the TUI briefly for the sudo password. Nothing runs with sudo unless the user agrees.
- **Header states:** `●` on, a spinner while switching, `✗` wanted but failed, `○` off.
- **Turning TUN off leaves `proxy.env` alone.** Apps that read `http_proxy` keep working through the mixed port.

## Exit IP card

The card shows the public IP of the default route: wherever `Final` sends traffic in rule mode, `GLOBAL` in global mode, and the ISP address in direct mode. A `via` line names that route, because in rule mode different apps can leave through different nodes.

- **Fetch** Cloudflare's `/cdn-cgi/trace` at `1.1.1.1` and `[2606:4700:4700::1111]` through `127.0.0.1:7890`. This gives the IP and a country code for each address family.

  **Decided: the ASN (network) is optional, off by default.** `ip.asn` picks the source:

  | `ip.asn` | Source | Key | Limits | Returns |
  | --- | --- | --- | --- | --- |
  | `off` (default) | none | – | – | Card shows country and addresses only |
  | `local` | The GeoLite2-ASN database mihomo uses for `IP-ASN` rules (`geox-url` → `asn`) | none | no network request | AS number and name |
  | `ipinfo` | IPinfo Lite, `https://api.ipinfo.io/lite/<ip>?token=…` | free token, `ip.asn_token` | unlimited requests, HTTPS | `asn`, `as_name`, `as_domain` |
  | `cymru` | Team Cymru DNS: `<reversed-ip>.origin.asn.cymru.com` TXT, then `AS<n>.asn.cymru.com` for the name | none | free community service; bulk mode for volume | AS number, prefix, AS name |
  - **ip-api.com is excluded:** its free tier is HTTP only and restricted to non-commercial use. **RIPEstat is skipped:** it returns the number but no name, so it would need a second call.
  - **`local`:** use the file when present. mihomo's docs don't say where it is stored or when it is downloaded, so find it in mihomo's home directory, or offer to download it from the configured `geox-url`.
  - **IPinfo credit:** the data is CC BY-SA 4.0 and must be credited ("IP address data is powered by IPinfo"). The setting's description says so, and the card names the source after the AS number (`AS64500 · ipinfo`).
  - **`ip.asn_token`:** a masked text setting (8 to 64 letters and digits), shown as dots like the controller secret. It warns when `ipinfo` is chosen without a token, and the card then says `ASN needs a token`.
  - **Hidden IP:** while the IP is hidden, the AS number is masked too.

  Sources: [mihomo config](https://wiki.metacubex.one/en/config/general/), [IPinfo Lite](https://ipinfo.io/lite), [ip-api legal](https://ip-api.com/docs/legal), [RIPEstat](https://stat.ripe.net/docs/data_api), [Team Cymru](https://www.team-cymru.com/ip-asn-mapping).
- **The request follows the rules like any app.** Make sure no rule sends it DIRECT, or the card shows the ISP address.
- **Re-check** on node change, mode change, profile switch, TUN toggle, every few minutes, and on `i`. The mockup does not yet re-check on TUN toggle or on a timer.
- **Show progress and age:** a spinner while checking, then `checked Ns ago`. A timed-out node shows `??` and `check failed`.
- **Show IPv6 as missing, not as an error,** when the node has none: `— none on this node`.
- **Hide key `*`.** Use fixed-length masks (`•••.•••.•••.•••`, `••••:••••:••••::••••`) so hiding doesn't reveal the length. Mask the ASN too, keep the country, and mask the compact form in the 80×24 border.
- **Persist the hide state** as `ip.hidden` so clashtop starts hidden after a restart, which matters during screen sharing.
- **Use documentation ranges in sample data and screenshots:** 203.0.113.0/24, 198.51.100.0/24, 2001:db8::/32, AS64496 to AS64511.

## Country badges

A badge is always exactly 2 cells, the same width as a flag, so switching styles never moves the layout.

- **Setting:** `flags = "auto" | "emoji" | "code"`. `auto` picks code badges on Windows Terminal and WSL. `emoji` passes real flags through for terminals that draw them correctly, such as kitty and WezTerm.
- **Badge style:** `uniform` (the theme accent) or `tinted` (one impression color per country). The tint blends the country color toward the theme background, with light letters on dark themes and dark letters on light themes. Countries without a color keep the uniform badge.
- **Make the colors themable:**

```toml
[badges]
style = "tinted"
[badges.tint]
JP = "#f3a6bd"   # sakura
US = "#3f7fe0"   # blue
```

- **Default tints:** HK bauhinia `#c8478f`, TW oolong `#82b366`, SG orchid `#9a6ad6`, KR celadon `#7fc4b0`, GB pillar-box red `#d0312d`, DE amber `#d99a1e`, NL orange `#ff7a00`, TR turquoise `#2fb8c2`, CN imperial yellow `#ecc93a`.
- **256-color mode:** HK and JP both come out pink, DE and NL both orange. Decided: each built-in country gets a hand-picked xterm-256 index, chosen so neighbors stay distinct, and theme files can override them under \[badges.tint256\].

## Platform detection and network card

The dashboard's network card stays in the same place on every platform. It has the same two parts (network details, then how apps reach the proxy); only the rows change.

| Platform | Title | Network rows | Proxy rows |
| --- | --- | --- | --- |
| WSL2 | `wsl2` · NAT or mirrored | distro, mode, eth0, Windows gateway, WSL DNS | env file, no\_proxy, routing |
| Linux desktop | `network` · wifi or ethernet | host + desktop, interface, address, gateway, resolved DNS | desktop system proxy, env file, routing |
| Linux server | `network` · headless | host + kernel, interface, address, gateway, DNS | allow-lan, env file, routing |

- **Detect at startup.** WSL: `/proc/version` contains "microsoft", or `$WSL_DISTRO_NAME` is set. Desktop: `$XDG_CURRENT_DESKTOP` is set; it's empty when headless. Allow a `platform` override in the config.
- **Desktop system proxy.** `P` toggles it: `gsettings` (`org.gnome.system.proxy`) on GNOME, `kioslaverc` on KDE. On WSL and servers, `P` explains that there is no desktop proxy.
- **The `routing` row tells the user what is covered:** all traffic via TUN; desktop + http\_proxy apps; or http\_proxy apps only, shown as a warning.
- **On quit, leave the system proxy set,** because mihomo keeps running. **When the core stops, turn the system proxy off,** or every desktop app's connections fail until someone notices.
- **Other VPNs.** On native machines, `tailscale0` or `wg0` can conflict with TUN's automatic routing. Warn when another tunnel interface is up, and point to mihomo's options for excluding addresses or interfaces from TUN.
- **DNS.** On native Linux, TUN's DNS capture has to coexist with systemd-resolved at `127.0.0.53`; check this during TUN preflight.

* **Decided: a header item for the system proxy, on desktops only.** When a desktop session is detected, `sys ●` sits next to `tun ●`; clicking it does the same as `P`. WSL and servers keep only `tun`. When the header runs out of room, it drops before the speeds.

## Dashboard layout rules

When space runs short, layouts drop the least important information first; they never let text spill over a border.

- **Column widths at 100+ columns:** about 36% core and profile, 31% proxy groups and exit IP, 33% network and top hosts. Below 100 columns, two columns.
- **Row priority in key/value cards.** Each row has a priority. A short card first drops blank spacer rows, then the lowest-priority rows. For example, the core card at 80×24 keeps version, mode, TUN and caps.
- **Table column priority.** Columns are dropped from the lowest priority up; the host and chain columns flex to fill what is left.
- **Compact forms.** When a section doesn't fit, its key fact moves into the box border, as the exit IP does at 80×24 (`HK 203.0.113.17`).
- **Header items in priority order:** clock, mode, TUN, system proxy (desktop only), speeds. The narrowest terminals keep only the first ones.
- **Short values beat truncation.** Write values that fit the card width at 120×36 (`amd64-v3`, `✓ cap_net_admin (file caps)`). Use `…` only as a fallback.

### Proxy groups card with many groups

Large subscriptions often have 30 or more groups. The card shows everything when it all fits; otherwise it switches to a summary.

1. **The exit IP block keeps its 5 rows.** The latency graph is dropped first.
2. **Pinned groups come first.** `p` on the Proxies screen pins a group; save the pins to `settings.toml`. Pinned names are drawn in the accent color.
3. **Then `Final` and the group it points to (the default route).**
4. **Groups that just follow the default** (`now` = the default group) collapse into one summary line only while idle. Decided: a follower that carried traffic this session is ranked with the other groups by traffic, since it shows where traffic actually went.
5. **The remaining groups** are sorted by session traffic through them, taken from the connection chains, then by subscription order.
6. **One summary line** at the bottom (`+12 follow Proxy · 12 more  ²all`) gives the counts and links to the Proxies screen.

In the Proxies screen's group list, use one line per group when space is short: name, the current selection, and its delay.

### Traffic graph

Upload sits above the middle line and grows upward; download sits below and grows downward. Each half moves the way its arrow points (▲ upload, ▼ download). This deliberately breaks from btop, which puts download on top.

- **Download gets the extra row** when the box height is odd, since it is usually the larger series.
- **Scale setting:** `traffic.scale = "separate" | "shared"`, toggled with capital `S` on the dashboard or by clicking the setting in the box's top border. It is saved to `settings.toml`. Separate scales (the default) keep upload readable; a shared scale makes the two heights directly comparable, but upload often shrinks to a line.
- **The scale labels** sit in the top-left (upload) and bottom-left (download) corners, so they always say which maximum each half uses.
- **Junction marks on the border** (┬ ┴) are drawn only over a plain line, never over a title or setting label.

### Latency graph

The latency graph must not test on every refresh. Each delay test is a real request through the node to the test URL, so once a second would mean 3,600 requests an hour.

1. **Start from history.** On launch, draw what `GET /proxies` already holds in each proxy's `history` (url-test, fallback and provider health checks, plus manual `t` tests), without sending a request.
2. **Probe one node, every 15 s.** Test only the node the default route uses (`Final`, or `GLOBAL` in global mode) with `GET /proxies/{name}/delay`. The interval is a setting: `latency.interval = 15`, where `0` means history only. That's about 240 small requests an hour.
3. **Only while someone is watching.** Probe only while the dashboard is on screen, no popup is open, and the terminal has focus (focus reporting, `CSI ?1004h`; terminals without it keep probing). On returning to the dashboard, probe right away if the last sample is older than the interval.
4. **Merge every result:** clashtop's probes, mihomo's health checks, and manual tests.
5. **No test in direct mode;** the label says so.

What the graph shows:

- **One column per sample**, two samples per braille cell. The label's right edge gives the real time span covered (e.g. `17m`), not the sample count.
- **Node switches** are a dashed line in the accent color; the line never joins two nodes' samples as one series.
- **Gaps** (no samples for more than 3 intervals) are a dim dashed line.
- **Timeouts** are a red `×` at the baseline, never a zero or a hole.
- **Help text:** the number is request time through the proxy, not ICMP ping. With `unified-delay: true`, connection setup is left out.

## Custom rules

**Decided: custom rules belong to a profile.** Each profile has its own rules file, `~/.config/clashtop/rules/<profile>.yaml`, so a rule only ever names groups that exist in that subscription. Switching profiles switches the rule set, and the Rules screen shows the active profile's custom rules. Custom rules are placed before all subscription rules, so they always win. The overrides file no longer carries `prepend-rules`, so there is only one place for custom rules.

- **Managing them on the Rules screen:** `a` adds a rule, `enter` edits, `x` deletes after a confirmation, `J`/`K` move a rule within the custom block, and `space` turns a rule off. Rules that are off are left out of `config.yaml`. Subscription rules are read-only; acting on one explains that you add a custom rule above it instead.
- **From a connection:** `r` on the Connections screen opens the form already filled in with `DOMAIN-SUFFIX`, the connection's domain (e.g. `crates.io`), and the cursor on the policy.
- **The form.** The type is a selector (`←→` cycles, a letter jumps to the next type starting with it), and the full list with one-line descriptions shows beside it. Policy is a second selector listing every group plus DIRECT and REJECT, with where each one leads. The value is checked live for each type. `no-resolve` appears only for types that take it (IP ranges, ASN, GEOIP, rule sets). The exact YAML line is previewed.
- **Supported types:** DOMAIN, DOMAIN-SUFFIX, DOMAIN-KEYWORD, DOMAIN-REGEX, GEOSITE, IP-CIDR, IP-CIDR6, IP-ASN, GEOIP, SRC-IP-CIDR, DST-PORT, SRC-PORT, PROCESS-NAME, PROCESS-PATH, NETWORK, RULE-SET. MATCH is left out because the subscription's last rule already ends the list. Logic rules (AND, OR, NOT) are left for later.
- **Dry run.** While the value is focused, the form lists the open connections the rule would catch, for the types clashtop can check itself (domains, IPv4 ranges, ports, programs, network). For GEOIP, GEOSITE, ASN and rule sets it says mihomo decides at connection time.
- **Saving** writes the active profile's `rules/<profile>.yaml`, regenerates the config, and reloads mihomo. The change applies to new connections only; existing ones keep their route until closed (`d` on the Connections screen).
- **Help popup.** When every section doesn't fit (80×24), it shows the global keys plus the current screen's keys only.

* **Decided: rules can be copied to other profiles.** `c` on the Rules screen opens a checklist of the other profiles, and the selected custom rule is copied into each one checked. If a target profile lacks the rule's group, the copy is still made but stays off there, with a warning naming the missing group, until the user picks another policy.

## Themes

**Decided: capital `O` opens the theme picker** from any screen; lowercase `o` opens settings, as in btop, and the settings theme row opens the same picker with `enter`. Moving the cursor re-renders the whole interface in that theme, `enter` keeps it and `esc` goes back to the previous one.

- **Two sources.** Built-in themes ship in the binary. User themes are TOML files in `~/.config/clashtop/themes/`; the picker labels them with their file path and reloads them when the file changes.
- **`e` edits the selected theme** in `$EDITOR` if it's a user theme. For a built-in theme it explains how to copy it into the themes folder first, because built-ins can't be edited in place.
- **Each row shows a swatch:** the box colors plus the highlight color, drawn on that theme's own background, so light themes read as light before you preview them.
- **The chosen theme is saved** to `settings.toml` as `theme`. A `●` marks it in the list.
- **Color depth.** The picker shows the detected color depth (truecolor when `COLORTERM=truecolor`, otherwise 256). Every theme is mapped down automatically, with the per-color overrides noted under the rendering and country-badge sections.
- **Every theme file defines the same keys** as the built-ins: background, text, title, highlight, dim, divider, selection, the meter background, one color per box, the three graph gradients (download, upload, meter), and the status and accent colors.

## Settings window

**Decided: `o` opens settings, as in btop**; `,` and `F2` do the same, and the footer advertises `o settings`. Every change applies at once and is written to `settings.toml`. There is no Save button, and the status line shows the exact key and value written.

- **One model, any layout.** Each setting has a section, a display name, a TOML key, a list of values, a default and a description. Every layout reads the same list, so a layout is only presentation.
- **The same keys in both views:** `↑↓` select, `←→` (or `enter`) change a choice, `enter` edits a text value, `tab` or `1`–`5` jump between sections (in the options view, ↑↓ wrap around inside the current section and never move to the next one), `r` resets to the default, `esc` closes.
- **Changed values are marked:** accent color, a `•` beside changed sections or rows, a change count, or `# default …` comments, depending on the layout.
- **Two views, chosen by a setting:** `settings.view = "options" | "file"` (appearance section). *options* is the btop-like window: numbered section tabs, two-line options centered with ◀ ▶ choosers, the description beside them. *file* is settings.toml itself, with the cursor on a value and the description as comments. Switching takes effect at once, from either view. The sidebar and single-list layouts were tried and dropped.

* **A third kind of setting: buttons.** Besides choices (`◀ value ▶`) and text fields, a setting can be an action drawn as `[ label ]`. `enter` or a click runs it, and `←→` and `r` explain that `enter` runs it. The first one is **updates** (general section): `[ update to v26.12.1 ]`, then a spinner while downloading, then `[ up to date · v26.12.1 ]`, or `[ package manager ]` in a packaged build. The description panel shows the installed and latest clashtop versions and the bundled mihomo's version. Buttons have no TOML key. The settings.toml view lists them below the file under "actions, not stored in this file", with no line number.
* **Connections are sorted with `←→`,** as in btop, because `s` is start/stop on every screen.

| Section | Setting | TOML key | Values (default first) |
| --- | --- | --- | --- |
| general | refresh rate | `refresh` | 1s; 1s to 3s in 0.5s steps, stops at the ends |
| general | clock | `clock` | 24h, 12h, off |
| general | confirm close all | `confirm_close_all` | true, false |
| dashboard | latency graph | `latency.graph` | true, false |
| dashboard | latency auto test | `latency.interval` | 15, 0 (off), 5, 30, 60 s |
| dashboard | traffic scale | `traffic.scale` | separate, shared |
| dashboard | exit IP | `ip.hidden` | false, true |
| dashboard | exit IP re-check | `ip.recheck` | on change, 5 min, 15 min |
| proxies | delay test URL | `delay.url` | gstatic, Cloudflare, Apple captive |
| proxies | delay timeout | `delay.timeout` | 5000, 2000, 3000 ms |
| proxies | node order | `nodes.sort` | subscription, delay, name |
| appearance | theme | `theme` | default + built-ins + user files |
| appearance | country badges | `badges.style` | uniform, tinted |
| appearance | colors | `colors` | auto, truecolor, 256 |

- **Latency graph off also stops the automatic tests,** since nothing would show them.
- **Decided: the refresh rate is 1 s to 3 s** in 0.5 s steps, never faster than mihomo's once-per-second `/traffic` stream, so every graph step is a real sample. The traffic box's `- 1s +` shows it, and `-`/`+` change it on the dashboard.
- **`colors = "auto"`** follows what the terminal reports. The override is for terminals that claim truecolor but render it wrong.
- **Keys that also change a setting** (`S`, `*`, `O`, `-`/`+`) write the same TOML key, so the window and the keys never disagree.

### Hand-edited settings files

The settings.toml view shows the user's actual file, not a regenerated one. Read it with a parser that keeps formatting (`toml_edit` in Rust). Every change rewrites one value, or adds one missing key, and leaves everything else byte for byte. The mockup's toolbar option **settings.toml** switches between a file written by clashtop, a hand-edited one, and a broken one.

| In the file | How it shows | What editing does |
| --- | --- | --- |
| Keys or sections in another order | In file order; the cursor follows the file | Edits in place; nothing is re-sorted |
| User comments, blank lines | Shown dim, never selectable | Kept exactly |
| Same key written another way (`[latency]` + `interval`, `latency.interval`, inline table) | As written | Edits in that form |
| Missing option | Placeholder with no line number, at the end of its section (or a placeholder section at the end): `default, not in file` | `←→` adds it with a new value; `enter` adds it with the default |
| Unknown key (typo) | Key in warning color, `unknown key, did you mean timeout?` | `enter` renames it to the suggestion; `x` removes it; never removed automatically |
| Renamed key from an older version | `old name, now "url"`; the value still applies | `enter` renames it in place, keeping the value |
| Allowed value outside the presets (`interval = 20`) | `custom value`; used as written | `←→` moves to the nearest preset in that direction |
| Invalid value (`scale = "both"`) | Value in red, `invalid · using "separate"`; the default applies | Picking a value replaces the bad text |
| Overridden by a flag or environment variable | `overridden by --refresh 2s` | Read-only while overridden (not in the mockup) |

- **clashtop's notes are not file text.** They are marked with `◂`, and placeholders have no line number. A user can always tell what is actually in the file.
- **Problem count.** Unknown, renamed and invalid entries are counted as problems in the window's border in every layout (`3 problems`); missing keys are not. The settings.toml view explains each one in the description area.
- **Settings the file doesn't set use their defaults** and are not written back. A key is added only when the user changes it, so the file doesn't fill up with defaults.
- **A file that doesn't parse** (syntax error, duplicate key): clashtop keeps running on the last settings that loaded and never writes to the file. Every layout shows `read-only · file has an error` and refuses changes. The settings.toml view shows the file with the error line marked; `e` opens `$EDITOR`.
- **Outside changes.** Watch the folder rather than the file, because editors often save by replacing it, and reload on change. Before each write, check whether the file changed since it was read; if it did, reload and apply the single edit on top. Write to a temporary file and rename it over the original, keeping its permissions.
- **No built-in text editing.** Free-form changes go through `e` and `$EDITOR`; the view only chooses values, adds missing keys and removes or renames unknown ones.
- **Generated file format.** clashtop's own file uses dotted top-level keys under comment headers (`# ── dashboard ──`), not `[dashboard]` tables. Tables would change the keys' meaning, making `refresh` into `general.refresh`.

### Text input settings

Some settings take typed values instead of a choice. They live in a new **connection** section, plus one under proxies.

| Setting | TOML key | Format | Default | Notes |
| --- | --- | --- | --- | --- |
| controller address | `controller.address` | host:port, IPv6 in brackets | 127.0.0.1:9090 | mihomo's external-controller |
| controller secret | `controller.secret` | any text | not set | Always shown as 8 dots; empty warns that any local program can control mihomo |
| mixed port | `proxy.port` | 1 to 65535 | 7890 | Warns below 1024 (needs cap\_net\_bind\_service) |
| bind address | `proxy.bind` | IPv4 or IPv6 | 127.0.0.1 | Warns for 0.0.0.0 or ::, since other devices can then use the proxy |
| no\_proxy hosts | `env.no_proxy` | hosts, comma separated | localhost, 127.0.0.1, ::1 | Typed as text, saved as a TOML array |
| subscription agent | `subscription.user_agent` | text, up to 64 characters | clash.meta | User-Agent for subscription downloads |

- **No field box; the caret is the cue.** A text value is drawn as plain text on the row, with no background, centered like a choice value and followed by `↵`. Only the block caret shows that it is being edited. While editing, the value's left edge stays where it was, so the text grows to the right instead of re-centering with every key. Long values scroll sideways, with `‹` and `›` marking hidden text on either side.
- **Editing.** `enter` starts editing; the caret is a block cell in the highlight color. `←→`, Home and End move it, and Backspace and Delete remove characters. `enter` saves, `esc` cancels. The window's bottom hints switch to these keys while editing.
- **Live validation.** As you type, the description panel (or the end of the line in the file view) shows `✓ valid`, a yellow `!` warning, or a red `✗` with what's wrong, e.g. `"0.0.0.300" isn't an IPv4 or IPv6 address`. The text turns red while it's invalid, and `enter` refuses to save it.
- **Nothing invalid is written.** The file only changes when the value passes validation.
- **Correcting a bad value in the file.** An invalid value in the file (e.g. `bind = "192.168.1.300"`) opens with the file's own text, so the user corrects it instead of retyping it.
- **Secrets.** The secret shows one dot per character while typing and a fixed 8 dots otherwise, in both views. The file view says `hidden` next to it. Messages and logs never print it.
- **Typed values show elsewhere at once:** the port and controller port on the core card, `:port` and no\_proxy on the network card, the user agent in profile details.

* **Two rows per entry, with an enter mark.** In the options view every entry takes two rows (name, then value), as in btop, and the highlight covers both. A text setting's value row is the value followed by `↵`, the key that edits it and, while editing, saves it. The mark appears only on the highlighted entry, but its space is always kept, so values don't shift as the cursor moves. Clicking it does the same as `enter`. A three-row band with padding below the field was tried and dropped: an empty bottom row against a labelled top row looked lopsided.
* **Focus after switching views.** Changing `settings.view` keeps the cursor on the `settings view` entry in the new view, so the user can switch back with one key. A view change that comes from loading the file (startup or an outside edit) doesn't move the cursor.

## Core distribution

**Decided 2026-12-08 (replaces the managed, separately updated core): each clashtop release ships one mihomo build beside its executable, and the two always update together.** mihomo is still a separate file, never embedded in clashtop's executable. clashtop never downloads or replaces mihomo on its own.

Why bundle a pinned core instead of downloading the latest:

- **One tested pair.** Each release is a clashtop and the mihomo it was tested with. A mihomo regression can't reach users between clashtop releases.
- **First start without GitHub.** Users often install a proxy client because GitHub is hard to reach; the archive already has the core.
- **Less code.** The mihomo version check, its download and checksum lookup, the managed core folder, the offline import and its restore cases all go away.
- **The cost:** a mihomo fix reaches users only with a clashtop release. A release that only bumps the core is fine, and a scheduled workflow opens the bump for review (below).

Why it is still not embedded: `setcap` (for TUN) and the systemd unit both need a real file path, so an embedded core would only be unpacked to disk anyway, and the GPL boundary is clearer with two programs side by side.

**Where clashtop finds the core,** in order (`core::locate`):

| Source | When | clashtop's role |
| --- | --- | --- |
| `core.path` | Set in `settings.toml` | Uses it as is and never replaces it. If the file doesn't exist, clashtop says so and finds nothing: it never falls back to another core |
| Bundled | `mihomo` beside clashtop's executable, symlinks resolved (`current_exe`) | Updated together with clashtop by the in-app update |
| PATH | `mihomo` on `PATH` | Uses it as is and never replaces it |

With none of these, `s` shows a toast saying where to put mihomo, and downloads nothing.

**The pinned build** is in `packaging/mihomo.toml`: the mihomo tag, and per platform the upstream file name and its SHA-256.

- x86_64 ships `amd64-v1`. An archive can't know the CPU it lands on, and v1 runs everywhere; v3 crashes on CPUs without AVX2. aarch64 ships `arm64`. macOS builds come with macOS support.
- `tools/package.sh` downloads the file from MetaCubeX's release, refuses it if the SHA-256 differs from the pin, unpacks it, test-runs both binaries and writes the archive.
- `.github/workflows/mihomo-bump.yml` runs daily. When upstream's latest release differs from the pin, it updates the file with the SHA-256 from GitHub's asset `digest` field and opens a pull request. Merging it and tagging a release ships the new core.

**Release archive:** `clashtop-vYY.M.MINOR-<arch>-linux.tar.gz`, holding one folder of the same name with `clashtop`, `mihomo`, `README.md`, `LICENSE` (clashtop, MIT), `mihomo-LICENSE` (GPL-3.0) and `mihomo-SOURCE.md` (the mihomo version, the upstream file and its SHA-256, and where the source is). There is no archive without mihomo.

**GPL-3.0.** Shipping mihomo makes each release a distributor of it. The archive keeps it unchanged, with its license; the release attaches upstream's source for the pinned tag (`mihomo-<tag>-source.tar.gz`) and its Go dependencies (`mihomo-<tag>-vendor.tar.gz`, upstream's `vendor.tar.gz`), so the source stays available even if upstream removes it. clashtop stays MIT: it is a separate program that starts mihomo and talks to it over its HTTP API, so the archive is an aggregate.

**Updating clashtop in place (`update.rs`).** The **updates** button (general section) and `clashtop update` replace the whole install:

1. **Check** `releases/latest` of clashtop's own repository, and compare the tag with the running version as CalVer numbers, field by field (`27.1.0` is newer than `26.12.3`). The settings window looks it up when it opens, as the core check did.
2. **Ask first.** The button opens a confirmation, because the core restarts and clashtop reopens.
3. **Download and verify** the archive for this platform through `core.download_mirror` if set. The SHA-256 comes from GitHub's asset `digest`, falling back to the release's `SHA256SUMS`; a download that can't be verified isn't installed. Release signing is not done yet.
4. **Unpack** into a staging folder inside the install folder (same file system, so renames work), taking only the files directly in the archive's folder.
5. **Test-run** the new `clashtop --version`, whose second word must be the release's version (a commit may follow it, as in `clashtop 26.12.1 (442e38e)`), and `mihomo -v`. Nothing in the install changes before both pass.
6. **Swap** each file by rename: mihomo first, clashtop last, each old file moved aside first so a failure puts back what was already replaced. Only files the install already has are replaced (clashtop always), so a clashtop copied somewhere on its own doesn't gain a mihomo or a README.
7. **Turn TUN off, restart the core and relaunch (decided 2026-12-08).** The new mihomo file has no file capabilities. So if TUN was on, clashtop turns it off and saves `tun = false` before the core restarts on the new file, and nothing fails: no TUN error popup, no red toast. The core restarts if it runs the bundled mihomo; then the TUI restores the terminal and `exec`s the new clashtop with `--after-update FROM NOTE`. The new process shows one neutral toast with the result, the only toast that isn't about another core:
   - `updated clashtop vFROM → vTO`, always;
   - `· TUN turned off · the new mihomo needs the capability again, T grants it`, when TUN was on;
   - `· the new mihomo needs the capability again for TUN, T grants it`, when TUN was off but the old file had the capability.

   Nothing is said about capabilities when the update didn't replace the core in use, or the core runs as root. `T` then opens the usual capability popup. `clashtop update` does the same and prints the setcap command.

- **A read-only install folder** (a package in `/usr/bin`, a system-wide `/opt`) fails at step 4 with `can't write to <folder>` and a hint to update the way clashtop was installed.
- **Packaged builds** turn the update off at build time: `cargo build --no-default-features` leaves out the `self-update` feature. The button then reads `[ package manager ]`.
- **Old managed cores.** Builds before this kept the core in `~/.local/share/clashtop/core/mihomo`. A core still running from there is recognised as clashtop's own (`Paths::legacy_core`), so it can be stopped, and the next start or restart moves the systemd unit to the bundled file. The old folder can be deleted.

## Core process

**Decided: prefer systemd, fall back to a background process.** When a systemd user manager is running, clashtop installs and drives `clashtop-mihomo.service`, which gives restart-on-crash and start-at-login. Without one, which is the default on WSL2 unless `systemd=true` is set in `/etc/wsl.conf`, clashtop starts mihomo as a detached background process and keeps its pid in `~/.local/state/clashtop/mihomo.pid`. Either way the core survives the TUI exiting.

- **Detection** at startup: `systemctl --user is-system-running` succeeds, and `/run/user/$UID/systemd` exists.
- **The core card** shows which mode is in use (`● running · systemd` or `● running · background`). In background mode, it notes that the core won't restart on a crash or at login, with a one-line hint about enabling systemd on WSL.
- **Decided: start and stop with lowercase `s`, from any screen**, because it's used far more than the traffic scale, which moved to capital `S`. Stopping asks first ("Stop mihomo? Proxied traffic stops until it starts again.") because every proxied connection drops. Starting doesn't ask. It runs `systemctl --user start`/`stop` (or `sudo systemctl` for the root service), or spawns and kills the background process. The core card's hints are `s stop`/`s start`, `r restart`, `T tun`.
- **What a stopped core looks like:**
  - core card: `○ stopped` and `S start`, uptime `—`;
  - footer: `○ mihomo … · stopped`;
  - header: `tun ○`, TUN row `○ off · core stopped` rather than "failed";
  - traffic falls to zero, and network routing says `nothing is proxied`;
  - proxies, connections, logs and rules need the API, so they show a "core stopped" notice with `S start`;
  - profiles and settings keep working because they only touch files.
- **Starting again** restores TUN if it was wanted and re-checks the exit IP.
- **Stopping also turns off the desktop system proxy, if clashtop had turned it on.** A proxy setting that points at a stopped core breaks every app that follows it. Quitting clashtop (`q`) does not stop the core.
- **Restart (`r`) and updates work in both modes:** `systemctl --user restart` or kill-and-respawn from the pid file. Updating is the **updates** button in settings, not a key, and replaces clashtop and mihomo together. A stale pid file (process gone, or the pid reused by another program) is detected by checking the pid's executable path before signalling it.
- **Capabilities:** with file capabilities on the binary (see TUN), the background process gets `CAP_NET_ADMIN` the same way the service does.

* **Decided: servers get both options.** With no desktop session and lingering off, a user service stops at logout and doesn't start at boot. clashtop explains this once and offers two fixes:
  - **lingering** (the default): `sudo loginctl enable-linger $USER` on one key. It keeps the user service and file capabilities.
  - **a root system service**: `/etc/systemd/system/clashtop-mihomo.service`. No capability setup, but the core runs with full privileges.

  The core card shows which one is active.

## Interface language

`language` (appearance section) switches the interface text at once. It is saved as a BCP 47 tag, and each language is listed by its own name.

| Value | Shown as | Notes |
| --- | --- | --- |
| `en` | English | Default; the English text is also the lookup key |
| `zh-Hans` | 简体中文 | Uses mihomo's usual Chinese terms: 规则 / 全局 / 直连 |
| `zh-Hant` | 繁體中文 | Taiwan wording: 連線, 連接埠, 位址 |
| `lzh` | 文言 | Classical Chinese: one or two characters per term (流, 驛, 簿, 律) |
| `zh-x-meow` | 喵喵中文 | Hand-written cat vocabulary (see below); private-use tag |
| `ja` | 日本語 | Katakana for most UI terms |

- **Never translated:** log lines (mihomo writes them), rule types, node and group names, profile names, TOML keys, API paths, and key letters. They come from mihomo, the subscription or the file, and users search for them as written.
- **Width.** CJK characters take two cells, so translated labels grow. The layout already measures text in cells, so translations reflow without changes. Labels in fixed columns must fit, though: key/value labels get 9 cells plus one gap, and longer ones are cut with `…` (e.g. ネットワ…). Choose short terms (稼働時間, not アップタイム).
- **The header drops items by priority** when longer tab names leave no room. In Japanese at 120 columns, the speed readout goes first.
- **Coverage: everything the interface itself says** is translated in all five languages. That includes setting descriptions, status messages, help, the mode, TUN, server and copy popups, the rule form, validation errors, the settings.toml view's notes, table headers and confirmations. About 470 phrases plus about 95 message patterns with placeholders, e.g. `closed $1 connections` → `已关闭 $1 个连接`.
- **How lookup works:** first an exact phrase, then a known prefix mark (`●`, `✓`, `✗`, `◂`, `·`) plus a phrase, then each part of a `·`-joined message, then patterns. Anything unmatched stays English rather than being guessed. In the real app this belongs in a message catalog (e.g. Fluent or gettext) with the same keys.
- **Raw text is marked, not guessed.** Text from mihomo, the subscription or a file (log lines, TOML keys and values, file comments, overrides YAML) is marked raw at the call site and never passes through translation, even when it looks like English UI text.
- **Width stays the caller's.** A translation drawn into a padded or right-aligned slot is cut or padded to that slot's width, so a longer translation never pushes into the next column. Text wrapping breaks CJK between characters, since those languages have no spaces between words.
- **Decided: 喵喵中文 is its own complete language file,** written by hand, not generated from zh-Hans by rules. It has every key the other languages have (enforced: generation fails if one is missing) plus its own message patterns. It uses a cat's-eye vocabulary that still maps to the real concepts:

  | Concept | 喵喵中文 | Why |
  | --- | --- | --- |
  | subscription / profile | 鱼罐头 | a can holds many 小鱼干, as a subscription holds many proxies |
  | proxy / node | 小鱼干 |  |
  | proxy group | 鱼干盘 | a plate of 小鱼干 |
  | connections | 毛线团 |  |
  | core | 猫主子 | the boss of the house; restart is 让主子重来, upgrade is 给主子升级, start/stop is 叫醒/哄睡. Settings stay 布置猫窝 (arranging the nest), which is not the core. |
  | rules / logs / dashboard | 猫规矩 / 猫日记 / 猫抓板 |  |
  | traffic, upload, download | 口粮, 吐出去, 叼回来 |  |
  | mode: rule / global / direct | 姿势: 守规矩 / 全吃鱼干 / 直接冲 |  |
  | delay test | 闻闻鲜度 |  |
  | memory, capabilities, ports | 肚量, 爪权, 猫洞 |  |

  喵 is used where it reads as a sentence-final particle: descriptions, validation messages, status messages and a few imperative hints (算了喵, 关掉喵, 存好喵). Nouns and labels never end in 喵. Each placement is written in the file, not added by code.
  - **Mode names have their own keys** (`mode rule`, `mode global`, `mode direct`) in every language, so the mode name and the word "rule" in table headers can differ. In 喵喵中文 that's 守规矩 versus 规矩.
- **Classical Chinese:** general is 常, so it doesn't collide with 總覽 (dashboard) in the settings tabs.

**Fluent files.** The translations live in `locales/<tag>/main.ftl`, one file per language, with English as the source.

- **Message ids are stable and in kebab-case** (`rule-not-saved`, `setting-desc-traffic-scale`), so editing English text doesn't break translations.
- **Messages with values** use named variables (`{ $count }`, `{ $profile }`) instead of `$1`. English uses Fluent plural selectors, e.g. `closed 1 connection` / `closed { $count } connections`. Variables the app passes already translated (mode names, setting names) are marked `# $mode: translated`.
- **`check_locales.py`** parses every file with `fluent.syntax` and compares ids and variables with English. It exits non-zero on any difference, so it can run in CI.
- **`zh-x-meow` needs a bundle locale:** plural and number-format libraries don't accept the private-use tag (Python's Babel rejects it, and Rust's `unic-langid` doesn't parse `-x-`). The app keeps `zh-x-meow` as the language name and folder, but creates the Fluent bundle with locale `zh-Hans`. Its fallback chain is zh-x-meow → zh-Hans → en.

## MVP status

The first implementation is in `src/`. It targets the scope below; the mockup still shows the full design. Work after the MVP is ordered in the [roadmap](roadmap.md).

| Built | Later |
| --- | --- |
| Core manager: bundled core beside the executable (then `core.path`, PATH), systemd user service with background fallback, start and stop (`s`), restart (`r`), in-app update of clashtop and its mihomo with SHA-256 check, capability popup after an update when TUN is on | Root service and lingering on servers |
| Profiles: add, update, update all, delete, scheduled updates, usage and expiry from `subscription-userinfo`, overrides in `$EDITOR`, `run/config.yaml` from the three layers | Local profile files, copying rules between profiles |
| Dashboard: traffic graph with shared or separate scales, core card, profile card, proxy groups (summary when they don't fit), network card for WSL, desktop and server, top hosts | Exit IP and ASN, latency graph, pinned groups |
| Proxies: choose a node, test a group, filter, node order setting | Pinning groups |
| Connections: live table with windowed speeds, sort, filter, pause, close one or all (with confirmation), details pane | Add a rule from a connection |
| Logs: stream, level filter, search filter, pause, follow | |
| Rules: rule table, custom rules marked and edited in `$EDITOR` (`e`), rule providers with update, proxy providers | The rule form with type and policy selectors, dry run |
| Mode popup; TUN toggle with preflight, read-back check and the setcap popup | Desktop system proxy (`P`, `sys ●`), other-VPN warning beyond the network card row |
| Settings window, options view: choices, text fields with live validation, the core button; settings.toml read and written with `toml_edit` | The settings.toml file view, problem fixing (rename, remove), theme picker with swatches |
| Five built-in themes, truecolor with 256-color fallback; all six languages through Fluent | User theme files, tinted country badges, hand-picked 256-color overrides |

Checked against mihomo's source (`Meta` branch, v1.19.34, `hub/route`) before coding:

- **Live data.** `/traffic`, `/memory` and `/logs` stream newline-delimited JSON over plain HTTP when the request isn't a WebSocket upgrade, so clashtop needs no WebSocket client. `/connections` without an upgrade returns one snapshot; clashtop polls it once per refresh step.
- **Connection counters move in bursts** (they update as mihomo copies buffers), so a single snapshot-to-snapshot difference often reads zero. Speeds are measured over a three-second window instead.
- **`/logs` sends every line at the requested level and above.** clashtop subscribes once at `debug` and filters by level itself, so changing the level needs no reconnect.
- **Reloading takes a path, not the config itself.** `PUT /configs?force=true` with `{"path": …}` only accepts files inside mihomo's home directory (`-d`) or `SAFE_PATHS`. clashtop runs mihomo with `-d ~/.local/share/clashtop/run` and generates `run/config.yaml` there.
- **Delay tests:** `GET /proxies/{name}/delay` and `GET /group/{name}/delay` both take `url` and `timeout` (ms); a timeout answers 504, a failure 503. Names in paths must be percent-encoded, flags and slashes included.
- **`PUT /proxies/{group}`** only works on Selector groups; others answer 400 `Must be a Selector`, which the Proxies screen explains before calling.

Decisions made while building:

- **Profile list:** `~/.local/share/clashtop/profiles.json`, private to the user, because it holds subscription URLs and changes with every update. The downloaded configs sit beside it in `profiles/`.
- **Generated config:** with the bind address on loopback, `allow-lan` is off and `bind-address` is left out, which keeps mihomo on 127.0.0.1. Ports a subscription sets (`port`, `socks-port`, …) are dropped so they can't clash with `proxy.port`. Missing TUN options get `stack: mixed`, `auto-route`, `auto-detect-interface` and `dns-hijack: any:53`.
- **Whose core:** clashtop controls only the core it tracks: its systemd unit's main process, or the process in its pid file whose executable matches. It uses the API only while that process owns the listening socket on the controller port (checked through `/proc/net/tcp*` and the process's socket inodes, before connecting and every 1.5 s while streaming). Anything else answering there leaves clashtop offline, with the reason in the stopped popup. Other cores are detected from outside (`src/others.rs`) and warned about, never contacted; see [roadmap item 1](roadmap.md#1-only-the-tracked-core-warn-about-other-cores-never-control-them). The MVP's `external` state is gone. Zombie processes are ignored when looking for a running core.
- **Other cores, as built:** WSL cores are scanned every 5 s with the core check; Windows ones every 15 s, each scan running `tasklist.exe`, `netstat.exe -ano` and `ipconfig.exe` with a 3 s limit. A plain `mihomo.exe` is named after a known client running beside it (Mihomo Party, Clash Nyanpasu, Clash for Windows). A TUN address can't be tied to a Windows process, so it is counted for the first core found. Outside WSL, local cores are labelled `local` and described as "on this machine". The first-find toast is about the newly found core, and a lesser one doesn't replace a warning still showing. `f` also moves off ports any program holds while clashtop's core is stopped, not only another core's.
- **Toasts:** only for other cores, the result of `f`, and errors or refused actions (shown in the error color, including "already the active profile" and "already at the highest refresh rate"). They stay up for max(3.2 s, 1.2 s + 45 ms per cell), at least 5 s for errors.
- **Text tools:** `$EDITOR` and `sudo setcap` get the terminal to themselves: the event reader is dropped while they run, and the screen is fully redrawn afterwards.
- **Typed input on box borders** starts empty, accepts bracketed paste with control characters dropped, and keeps a long value's end in view behind `‹`. A border segment that doesn't fit is otherwise dropped whole, which hid a pasted subscription URL.
- **Subscription URLs are masked** everywhere they are shown: everything after `?`, or after the last `/`, becomes `••••••••`.
- **Mouse clicks, as built (2026-12-09):** drawing registers click targets (`Hit` in `src/app.rs`) and a left click runs the topmost one, so a key hint, a row and a whole card can overlap. Most targets press a key: header `mode` and `tun`, footer hints, every box-border hint that names one key (`←→` and `↑↓` aren't clickable), confirm `y` and `n`, the traffic box's `S` and `- +`. Lists select on the first click and act on a second (nodes select, profiles are used); groups, connections, rules and providers only select. Log level chips set the level. The dashboard's proxy groups open that group on Proxies, its `+N more` line opens Proxies, and the core card repeats the other-core warning (`w`) when one shows. The core-stopped popup starts the core on a click, or runs `f` when ports are taken. A popup takes every click; a click outside closes mode, help, the capability popup and settings (not while a field is being edited, nor a confirm). While a filter is typed, a click ends typing and keeps the filter; while a URL is typed, clicks are ignored so it isn't lost. Mouse capture stays on, so selecting text needs Shift+drag; the help popup says so.
- **`GLOBAL` is listed last on the Proxies screen**, so the node that global mode uses can be chosen there. The dashboard and rule policies leave it out.

The mockup was synced with these decisions on 2026-12-07, along with two translation fixes: zh-Hans "since start" is 启动以来, and the help heading "global" has its own word in lzh, ja and zh-x-meow (`help-global`).

Where the app still differs from the mockup, without a decision behind it (found 2026-12-07; fix in passing):

- **Rules screen:** rule types show mihomo's API names (`DomainSuffix`, `GeoIP`, `Match`) instead of the config syntax people write (`DOMAIN-SUFFIX`, `GEOIP`, `MATCH`).
- **Proxies screen:** the group list shows raw types (`Selector`, `URLTest`) instead of `select`, `auto`, `fallback`, `balance`.
- **Dashboard:** the traffic box lacks its `¹`, and the time axis lacks `ago`.
- **Footer:** one space between key hints instead of two.
- **Profiles screen:**
  - the list says `every 24h` instead of `remote · 24h`;
  - the details lack the usage meter row, `next in …` and the settings row;
  - the overrides box doesn't show its file path on the bottom border.
- **Logs screen:** the box doesn't show the log file path on the bottom border.

## Open questions

No open questions right now.
