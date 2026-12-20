# Luna Welcome (`luna-welcome`)

The Luna environment welcome centre on libLuna: a sidebar with sections,
a welcome panorama, shortcuts to the Store/Settings/documentation, a verifiable
first-steps checklist, news from the distribution documentation and a gallery
of screenshots of ecosystem applications. On the live image, a clear
redirect to **Luna Installer** appears.

```sh
cargo run
cargo run -- --live        # force live mode (preview)
cargo test
cargo run --bin welcome-render -- --live --dark /tmp/welcome.png
```

## Appearance and pages

- **Home** — a panorama with the system name and version (`os-info`), four
  quick-action tiles, a "First steps" card with an application preview, a
  "What's new in Luna" panel and three cards (support, community, development).
- **First steps** — a detailed list with real status verification,
  action buttons and refresh.
- **Updates** — system status, news source selection (auto/file/network)
  and the full changelog.
- **Applications and capabilities** — detected environment capabilities (Wayland,
  compositor, architecture, available applications) and a screenshot gallery.
- **Customise system**, **Help and documentation**, **About Luna** — shortcuts to
  the relevant Settings pages, documentation and information from the release package.

Previews: `docs/images/luna-welcome-dark.png` and `luna-welcome-light.png`,
plus per-page screenshots `luna-welcome-*.png`.

Keyboard shortcuts: `Tab`/`Shift+Tab` (focus), `Enter` (action), `↑`/`↓`
(scroll), `?` (documentation), `Esc`/`Ctrl+W` (close).

## Behaviour

- **Live ISO detection** checks standard live-boot/casper markers,
  `rd.live.image` and the kernel command line (`boot=live`). The result can be forced
  with the `LUNA_LIVE=1` (live) or `LUNA_LIVE=0` (installed system) variable.
- On the live image, a bar appears: **"You're running the Luna live image"**
  with an **Install Luna** button that launches `luna-installer`
  (or the program specified by `LUNA_INSTALLER`).
- On an installed system there is no installer button — only shortcuts to
  the Store, Settings and documentation remain.
- **System name and version** come from `os-info` (`/etc/luna-release`,
  `/etc/pagan-release`, `/etc/os-release`): `NAME`/`PRETTY_NAME`, `VERSION_ID`
  (shortened to `0.6.0`), process architecture and session name (`Wayland`/`X11`).
  `LUNA_SYSTEM_NAME` and `LUNA_VERSION` can override the values in the session.
- **First steps are verified** (the `steps` module):
  - *Updates* — success in the Store journal (`operations.log`) or a package
    manager probe (`checkupdates` / `pacman -Qu` / `apt-get -s upgrade` /
    `dnf check-update`),
  - *Applications* — extra `.desktop` entries beyond Luna's base applications,
  - *Appearance* — a changed `theme.conf` or wallpaper/icon/font files,
  - *Luna capabilities* — visiting the "Applications and capabilities" page
    (`explored = true` in `welcome.conf`).
- **Documentation** ("Read the documentation") opens the address from the release package
  ("os-info"): `LUNA_DOC_URL` → `DOCUMENTATION_URL`/`DOC_URL`/`DOCS_URL`
  from `/etc/luna-release`, `/etc/pagan-release` or `/etc/os-release` → local
  `share/os-info/docs/index.html`. When the release provides nothing — the default
  `https://luna.paganlinux.eu/docs/`. Similarly, `SUPPORT_URL`, `COMMUNITY_URL`,
  `DEVELOP_URL` and `NEWS_URL` can be defined in the release file.
- Welcome **does not modify the disk or system settings**. It only launches
  other applications (`luna-installer`, `luna-store`, `luna-settings`) or
  `xdg-open` for documentation. A launch error appears in the message bar.
- Closing: window controls, `Esc` or `Ctrl+W`. On the live image, `Enter`
  launches the installer.
- **Autostart:** `luna-session` launches Welcome on every login.
  The **"Don't launch again after login"** checkbox in the footer saves
  `$XDG_CONFIG_HOME/luna/welcome.conf` (`autostart = false`) when the window is closed,
  which blocks further launches. Deleting the file (or setting `autostart = true`)
  restores Welcome.

## "What's new"

The source is selected by `news_source` in `$XDG_CONFIG_HOME/luna/welcome.conf`
(`auto` / `file` / `network`) or the `LUNA_WELCOME_NEWS_SOURCE` variable:

- `auto` (default) — a file from disk, then the network (if the release provided
  `NEWS_URL`/`RELEASE_NOTES_URL`/`CHANGELOG_URL`), and finally built-in notes,
- `file` — only the file from disk / built-in notes,
- `network` — first download from the network (`LUNA_WELCOME_NEWS_URL` or the address
  from the release package) via `curl`/`wget` with a timeout, then fall back to the file.

Content from disk comes from the first available file:

1. `LUNA_WELCOME_NEWS` (custom path),
2. `$XDG_DATA_HOME/...` (user override),
3. `/usr/local/share/` and `/usr/share/` (and directories from `XDG_DATA_DIRS`),
   in each of them in order:
   `luna/welcome/news.md`, `os-info/release-notes.md`, `os-info/news.md`,
   `pagan-release/release-notes.md`, `pagan-release/news.md`,
4. the built-in `data/news.md`.

Format:

```md
## 0.0.8 — 2026-11-05
- First change
- Second change
```

A `##` heading starts a release, and lines starting with `- ` / `* ` are bullets. The
system version is read from `LUNA_VERSION`, `/etc/luna-release` (`VERSION=`) or from the first
release in the notes.

## Preview without Wayland

```sh
cargo run --bin welcome-render -- --live --dark docs/welcome-dark.png
cargo run --bin welcome-render -- --installed docs/welcome.png
```

## Screenshots

![Luna Welcome home](../../docs/images/luna-welcome-home.png)

![Luna Welcome dark](../../docs/images/luna-welcome-dark.png)

![Luna Welcome light](../../docs/images/luna-welcome-light.png)

![Apps and capabilities](../../docs/images/luna-welcome-apps.png)

![Updates](../../docs/images/luna-welcome-updates.png)

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
