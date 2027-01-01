# Luna Settings — environment and system settings hub

Goal: **one application**, `luna-settings` (the equivalent of GNOME Settings / KDE System Settings),
not just an icon page. It should cover both **environment** settings (appearance, shell,
notifications, shortcuts) and **system** settings (monitors, sound, network, Bluetooth, power,
language, users, drivers).

## Interface

- `apps/luna-settings` runs on libLuna (`NavList`, `PreferencesPage`, `ActionRow`,
  `Switch`, `Slider`, `ViewSwitcher`, `Button`, `HeaderBar`, and since the redesign also
  `IconTile`, `PageHeader`, `ColorSwatches` and `AppearanceTile`).
- The **title bar** is unified with the window body (like macOS), uses
  **libLuna's standard window controls** on the right, and shows the program name
  with a moon icon on the left. Above the content there is a toolbar: back arrow (on
  subpages), a pill with the tab icon and title, a search button and Info.
- The **sidebar** has a search box at the top, a user account row (shortcut to
  **Users**) and grouped navigation with icons and a rounded, accented
  selected item.
- The page content no longer has a big heading — the tab title lives in the toolbar,
  and cards start right below the bar with smaller margins.
- **Cards** group rows of varying height (e.g. theme selection cards).
- **All pages** share a consistent hero card above the content: Appearance, Displays, Sound,
  Network, Bluetooth, Input devices, Workspaces, Login screen, Lock
  screen, Default apps, Shortcuts, Users, Memory, Notifications,
  Privacy & security, Language & region, Accessibility, Power, Printers,
  System and About.
- **Performance**: the glassmorphism background is computed once into a cached image (instead of
  60 circles per frame), hero glows are cached images as well, and the "Appearance & icons" page
  does not scan icon directories or theme files on every frame — the data is cached
  in `SettingsApp` and refreshed on change or every 1–2 s. The event loop does not build
  the page group list for empty frames or for cursor movement alone.
- Sidebar sections: **Appearance & icons**, **Desktop & panel** (wallpaper, desktop, panel;
  subpages for the login screen, lock screen, workspaces and default apps),
  **Displays**, **Sound**, **Network**, **Bluetooth**, **Input devices**,
  **Notifications**, **Power**, **Memory**, **Privacy & security**,
  **Users**, **Language & region**, **Accessibility**, **System** (with subpages for
  printers, default apps and "About Luna").
- **Appearance & icons** has a new layout: **System theme** (Light / Dark /
  Automatic with a mini-window preview), **Accent color**, **Interface style**, **Preview**,
  **Theme components** cards, and below them **Fonts**, **Icons**, **Cursor** and **Windows**.
- Technical details (config paths, backends, limitations) do not clutter
  the page content — they live in the **Info** panel (button in the window header, `BottomSheet`).
- Entry points: Quick Panel on the panel (gear icon), `.desktop` entry, `scripts/install.sh`.
- Headless previews: `cargo run --manifest-path apps/luna-settings/Cargo.toml --bin preview` →
  `docs/images/luna-settings-*.png` (including `luna-settings-language-picker.png`).
- Next steps: more libLuna applications and widgets.

## Application

- `apps/luna-settings` (bin + logic in the library) and `de/session/eu.luna.Settings.desktop`.
- **The name in the window title and header comes from the system** (`/etc/os-release`,
  `NAME` → `PRETTY_NAME` → `ID`), e.g. “Settings — Pagan Linux”. There is no hardcoded
  "Luna Settings" name; the same rule applies on PaganOS, Pagix and other systems.
- **The installer substitutes the system name into the `.desktop` entry** (launcher), e.g.
  `Pagan Linux Settings` / `Settings — Pagan Linux`. The source file in the repo
  stays neutral, so it works on any distribution.
- UI on `libluna-widgets`: `NavList` (groups with separators, accented item,
  custom row height), `PreferencesPage`/`PreferencesGroup` (rows of varying
  height), `ActionRow` (leading element), `IconTile`, `PageHeader`, `ColorSwatches`,
  `AppearanceTile`, `Switch`, `Slider`, `ViewSwitcher`, `Button`, `HeaderBar` (standard
  libLuna window controls), `Toast`, `BottomSheet`.
- The same split as in the panel: the **model** (`SettingsApp`, `Page`, page data) is separated
  from drawing (`PaintCtx`). Thanks to that, pages have tests and headless previews.
- Entry points: Quick Panel on the panel (gear icon), launcher entry
  (`eu.luna.Settings.desktop`) and `luna-settings` directly.
- Settings apply immediately, as long as the backend supports it. The **language** switches
  running Luna applications without a restart (see "Language — live switching").

## Pages and order

| Page | Scope | Backend / dependency | Status |
|---|---|---|---|
| **About** | host, kernel, architecture, user, Luna/Selene versions | `/proc`, `/etc/os-release` | ✅ |
| **Appearance & icons** | light/dark/auto cards, accent, style from file, preview, theme components, fonts, **icons** (bundled Luna-Icons, vector style and external freedesktop sets), cursor and windows | `ThemeSettings`, `theme_file`, `~/.config/luna/icons.conf`, `~/.config/luna/cursor.conf`, `~/.config/luna/window.conf` | ✅ |
| **Desktop & panel** | **desktop wallpaper** (thumbnails + picking a PNG from disk, change without logging out), desktop icons, panel (position/appearance/tray) and links to the login screen, lock screen, workspaces and default apps | `~/.config/luna/wallpaper.conf`, `desktop.conf`, `panel.conf`, `greeter.conf`, `lock.conf`, `workspaces.conf` | ✅ |
| **Login screen** | PNG wallpapers in a **3×N grid with thumbnails**, a **“More wallpapers”** tile (sources: Pictures, System wallpapers, home directory, **Surprise me**, browse disk), mode/accent, greeter clock; **draft changes + “Apply changes” + administrator password form** (`sudo`) | `/etc/luna/greeter.conf`, `luna-greeter-config` | ✅ |
| **Lock screen** | mode/accent, clock, desktop wallpaper or solid background, and **automatic idle lock** | `~/.config/luna/lock.conf`, `~/.config/luna/idle.conf`, `luna-lock` (no root) | ✅ |
| **Language & region** | searchable language picker, locales (`locale -a`/`SUPPORTED`) and time zones (`zone.tab`/`timedatectl`); saves `locale.conf` + `region.conf`; the language works **live** in all Luna applications; NTP switch | `libluna-i18n`, `luna-i18n`, `libluna-platform` (`AppConfig::poll`), session (`LC_TIME`, `TZ`), `timedatectl` | ✅ |
| **Notifications** | DND, toast position in one of the four corners, **“Send test” button** (D-Bus), daemon status | `~/.config/luna/notifications.conf`, `luna-shell` | ✅ |
| **Workspaces** | count (live via `luna-control workspace-count`) and names; the panel, desktop and `Super+Tab` overview update immediately; optional **switching via the bottom corners** and **overview in the top-left corner of the workspace area** (the same as `Super+Tab`); the corner triggers after a **0.5 s hold**, and a growing **corner glow** shows the countdown (passing through on the way to the launcher opens nothing) | `~/.config/luna/workspaces.conf`, Selene (`ext_workspace_v1`, `luna-control workspace-corner` / `workspace-overview-corner`) | ✅ |
| **Network** | Wi‑Fi: scanning, connecting (including with a password and hidden networks), enabling/disabling the radio, saved networks (“Auto-connect”, “Forget”); wired: DHCP or static IPv4 with gateway and DNS; metered-connection flag; **VPN**: profile list, connect/disconnect, `.ovpn`/`.conf` import | NetworkManager (D-Bus, the `luna::network` and `luna::vpn` layers); `nmcli` **only** for file import | ✅ |
| **Sound** | volume, mute, choosing the **output** and **input** (PipeWire device list) and a **10-band equalizer** with preamp and curves (Flat/Bass/Vocal/Rock/Treble); equalizer state and volume are shared with the panel | `wpctl` / PipeWire, LADSPA plugin `luna-eq`, `~/.config/luna/equalizer.conf` | ✅ |
| **Displays** | **graphical monitor layout** (drag rectangles with edge snapping, “arrange automatically”, click selects a monitor), connector list with resolution, position and mode count, choosing **resolution** and **refresh rate** (switched **live**, saved per monitor), **night light** (gamma LUT, live), brightness and **ICC color profiles** assigned to monitors | Selene (`luna-monitors` snapshot, modes from modeset, `luna-control output-mode`), `~/.config/luna/displays.conf`, `/sys/class/backlight`, **colord** (D-Bus) | ✅ |
| **Power** | battery, **power profile selection** (power saver/balanced/performance), **screen blanking** and **suspend after idle** (plus “lock on blank”) | `power-profiles-daemon` (D-Bus), `/sys`, `~/.config/luna/idle.conf`, Selene | ✅ |
| **Users** | list of local accounts, current account, role (administrator/standard), home directory and shell; **adding accounts** and **changing passwords** through a form with the administrator password; **other users' sessions** with switching | `/etc/passwd`, `/etc/group`, helper `luna-accounts` (`sudo`), logind (D-Bus) | ✅ |
| **Accessibility** | **text scale** (100/125/150 %), **high contrast**, **reduced motion** — applied by the theme, so they work across the whole environment | `~/.config/luna/accessibility.conf`, `ThemeSettings::resolve_themed` | ✅ |
| **Default apps** | browser, mail, file manager, images, video, music, PDF, editor — chosen from installed `.desktop` entries; saved via `xdg-mime` (`mimeapps.list`) | `xdg-mime`, `$XDG_DATA_DIRS/applications`, `~/.config/mimeapps.list` | ✅ |
| **Bluetooth** | adapter (on/off), scanning, device list with RSSI, pairing, connecting/disconnecting and removing | BlueZ (D-Bus, `org.bluez`) | ✅ |
| **Keyboard & mouse** | key repeat delay and rate, natural scrolling (live via `luna-control input …`); tap-to-click, gestures and acceleration — clearly marked as “work in progress” | `~/.config/luna/input.conf`, Selene input | ◐ |
| **Keyboard shortcuts** | the **Luna profile** (Super+…) and 19 desktop actions (windows, tiling, overview, workspaces, screenshot, logout) with **key combination recording**; changes apply **without logging out** (file `mtime`) | `~/.config/luna/shortcuts.conf`, `libluna-core::shortcuts`, Selene | ✅ |
| **Applications** | default apps, autostart, permissions/portals | `xdg-mime`, XDG autostart | ⏳ |
| **Icon packs** | choosing **installed** freedesktop sets works (globally); downloading/installing new ones and removing them is the next step | `~/.config/luna/icons.conf`, `icons` directories | ◐ |
| **Privacy & lock** | idle timeout, keyring/polkit (the lock look already exists) | `ext_session_lock`, `luna-keyring` | ◐ |
| **Printers** | CUPS queue list with status and IPP address, default printer, enabling/disabling, removing, and adding a network printer (driverless IPP) | CUPS (`lpstat`, `lpadmin` via `pkexec`) | ✅ |
| **Drivers & updates** | hardware status, system updates | distribution backend (PaganOS/Arch) — **not** a universal manager | ⏳ |

Legend: ✅ works, ◐ read-only/partial, ⏳ planned.

## User accounts

- The **Users** page reads `/etc/passwd` and `/etc/group` (no processes): login,
  full name, role (`wheel`/`sudo`/`admin`), home directory and shell.
- **Add account** and **Change password** open a modal: new password + confirmation +
  administrator password. Validation (login, name, password length) also happens
  on the root side.
- Changes are performed by the `bin/luna-accounts` helper: Settings first run
  `sudo -S -v` (administrator password authentication) and then launch the
  helper via `sudo -n` — `useradd -m -s /bin/bash` + `chpasswd` (new account)
  or `chpasswd` (password change). **Passwords only go through stdin** — never as
  arguments, so they are not visible in `ps`; the helper only receives the new password, even
  when `sudo` already has a valid timestamp.
- If setting the new account's password fails, the account is removed
  (`userdel -r`) so that no account without a password is left behind.
- Requirements: `sudo` on the system and the helper installed
  (`sudo ./scripts/install.sh --only luna`). Without it, the page shows a message.

## Bluetooth (BlueZ, D-Bus)

- The `luna::bluetooth` layer reads `ObjectManager.GetManagedObjects` and shows adapters
  (`Adapter1`) and devices (`Device1`) with name, address, RSSI, pairing/connection
  state and trust.
- Actions: `Powered`, `StartDiscovery`/`StopDiscovery`, `Pair`, `Connect`,
  `Disconnect`, `RemoveDevice` — all via `org.bluez`.
- Pairing registers a temporary `NoInputNoOutput` agent (only for the duration of the operation),
  so it works for "Just Works" headphones/keyboards. Devices that require
  a PIN or passkey show a clear error (a prompting agent is planned).
- The page refreshes its snapshot every 2 s (in the background), so the device list grows during a scan.

## VPN (NetworkManager)

- The list of `type=vpn|wireguard` profiles from `Settings.ListConnections`, activity state
  from `ActiveConnections`; `connect`/`disconnect`/`remove` go over D-Bus.
- File import (`.ovpn`, `.conf`) is done by `nmcli connection import` — the only place
  with a CLI, because NetworkManager has no D-Bus method for importing a file.

## Printers (CUPS)

- Reading: `lpstat -p -d` + `lpstat -v` (name, state, URI, default printer).
- Changes: `pkexec lpadmin`/`cupsenable`/`cupsdisable` — polkit shows the authorization dialog
  (agent `luna-polkit`). Adding uses the `everywhere` model (driverless IPP),
  and the printer name is derived from the address (`ipp://biuro.local:631/…` → `biuro.local`).

## Accessibility

- `~/.config/luna/accessibility.conf`: `text_scale` (100/125/150 %),
  `high_contrast`, `reduce_motion`.
- `ThemeSettings::resolve_themed` applies them **after** the theme and style, so the same
  configuration works in Settings, Files, Terminal, the shell and the greeter.
  The scale increases typography and control heights; high contrast replaces the palette
  (the user's accent is kept). `reduce_motion` disables toast animations.
- The magnifier and on-screen keyboard are marked as planned (out of beta scope).

## Sessions and color profiles

- **Sessions** (`luna::sessions`): `logind.Manager.ListSessions` + the `Type`/`Active`
  properties; “Switch” calls `ActivateSession` (logind may ask for consent).
- **Color profiles** (`luna::colors`): `colord.GetDevices/GetProfiles`;
  assignment goes through `pkexec colormgr device-add-profile`, ICC file import
  through `pkexec colormgr import-profile`. A missing colord is a “service unavailable”,
  not a page error.

## Default applications

- The `luna::default_apps` layer reads `.desktop` entries from `$XDG_DATA_HOME/applications`
  and `$XDG_DATA_DIRS/applications` (the first directory wins, `NoDisplay`/`Hidden`
  are skipped) and asks `xdg-mime query default` for the current associations.
- Categories (browser, mail, files, images, video, music, PDF, text) are
  filtered by the entry's `MimeType` and the `.desktop` category (`WebBrowser`,
  `FileManager`, `ImageViewer`…). Saving: `xdg-mime default <id> <mime…>`,
  i.e. the standard `~/.config/mimeapps.list` — no custom database and no root.
- A missing `xdg-mime` shows a clear message rather than a page error.

## Keyboard shortcuts

- The file `~/.config/luna/shortcuts.conf` (`profile` + `action = combination`, e.g.
  `close-window = Super+Q`). Selene reads it from cache based on `mtime` on every
  key press, so a change takes effect immediately, without logging out.
- **Luna profile** — the only built-in set (`Super+…`); manually changing one
  combination marks the profile as `custom`, and “Restore defaults” goes back to Luna.
- Actions: close/minimize/maximize/restore, fullscreen, tile
  left/right, overview, window switching, 8 workspaces (with Shift — move the
  window), screenshot and logout.
- Recording in Settings requires Super, Ctrl or Alt (a bare key is not enough),
  Esc cancels, and `Alt+Tab`/`Alt+F4` are rejected as reserved for the compositor.
  A conflict causes a **swap** of combinations between actions (with a message).
- Esc on a page (with no modal open) **does not close Settings** — the window has
  `escape_to_exit(false)`; Esc only closes panels, pickers and forms.

## Idle: blanking, locking, suspend

- A single idle timer counts time since the last **any** input
  (keyboard, mouse, wheel, touch). Selene also resets it when an application
  has exclusive focus.
- Three independent thresholds in `~/.config/luna/idle.conf` (0 = never):
  `screen_off` (default 300 s), `lock` (default 0), `suspend` (default 0).
  `lock_on_blank = true` also locks when the screen blanks.
- **Blanking** is a black frame with a hidden cursor (including the hardware cursor); the first
  input event restores the image immediately. Selene does not render the
  scene at that point, so CPU/GPU rest — hardware DPMS/backlight is a separate step.
- **Locking** launches `luna-lock` (a `wlr-layer-shell` overlay, password via PAM).
- **Suspend** calls `systemctl suspend` (logind); the lock is started before sleeping.
- Changes apply **without logging out**: Settings writes the file and sends
  `luna-control idle-reload`; Selene recalculates the thresholds and wakes up at most every 1 s.
- Thresholds are chosen from a list (never / 1 / 5 / 10 / 20 / 30 / 60 min) — no typing numbers.

## Equalizer (audio)

- The **plugin** `apps/luna-eq` → `lib/luna/libluna-eq.so` (LADSPA, 10 octave bands
  31 Hz … 16 kHz + preamp). It is standalone (no libLuna), per channel.
- **Why LADSPA and not a `builtin` plugin**: `filter-chain` loads
  `libspa-filter-graph-plugin-builtin.so` by default, which fails to start on some systems
  (`libsndfile` dependency → missing LAME symbols). The LADSPA path uses
  `libspa-filter-graph-plugin-ladspa.so` and does not have that dependency.
- The **backend** `luna::equalizer` (Settings and the panel use the same functions):
  generates a private file `~/.config/pipewire/luna-equalizer.conf` (it does not touch the
  shared `filter-chain.conf.d`), starts `pipewire -c luna-equalizer.conf`
  via `setsid`, waits for the `luna_eq_sink` node and sets it as the **default output**.
  The hardware output goes to `playback.props.node.target`, so WirePlumber connects the chain
  to the card by itself.
- **Consistency with the panel**: the panel reads the volume/mute of the default output
  (`wpctl @DEFAULT_AUDIO_SINK@`). With the equalizer enabled, the default output is
  `luna_eq_sink` and its volume is copied from the card — the slider in the panel and in
  Settings controls the same thing.
- **Changing the output while the equalizer is enabled** rewires the chain to the new
  device (chain restart, no PipeWire restart).
- **Band changes** are sent once the slider settles (~0.7 s) — LADSPA controls
  are not exposed as node parameters, so new values require a
  chain restart; that is a short audio gap, not a whole-system one.
- **CLI**: `luna-eq start|stop|status|preset <name>|band <0-9> <dB>`.
  The session (`luna-session`) calls `luna-eq start`, so the equalizer comes back after login.
- **Installation requirements**: `sudo ./scripts/install.sh --only luna` installs
  `bin/luna-eq` and `lib/luna/libluna-eq.so`. Without the plugin, the page shows a clear
  message: “The luna-eq plugin is not installed”.

### Important limitations

- The **login screen** reads the system configuration `/etc/luna/greeter.conf`, because the greeter
  runs as a separate user. Settings write it via `luna-greeter-config
  write` under `sudo -S` (an administrator password form in the application; the password goes
  through stdin), and the choice also reaches the greeter starting on the same machine.
  Wallpapers outside the system directories (e.g. from a 0700 home directory) are copied by the
  helper to `/var/lib/luna/wallpapers/` so that the `greeter` account can read them.
  The greeter language comes from the system `LANG` (the pre-login screen does not know
  the user's choice yet); after login the session exports `LANGUAGE`
  from `locale.conf`.
- The **lock screen** is a **user** setting (`~/.config/luna/lock.conf`).
  `luna-lock` runs in the user's session, so changes do not require root — unlike
  the system greeter. The **time zone** works per session (`TZ`), and the
  “Apply system-wide” button calls `pkexec timedatectl set-timezone` (polkit).
- **Monitors** cannot be fully configured until Selene gets an output management
  protocol (`zwlr_output_manager_v1`) or commands in `luna-control`.
  Until then the page is read-only.
- **Drivers** are distribution-dependent. We build a backend interface (e.g. PaganOS/pacman),
  not a “universal driver installer”.
- **Language** is shared across the whole environment and works **without restarting** applications:
  applications register a closure in the generic `AppConfig::poll` hook that calls
  `LunaI18n::poll_config()` on their own (shared) instance or, for compatibility,
  `luna_i18n::refresh_from_config()`. The hook checks the `mtime` of `~/.config/luna/locale.conf`,
  reloads the `luna-i18n` catalogs, sets `LANGUAGE` in the process and requests a window
  redraw. Applications that cache strings (the `luna-files` sidebar, Settings navigation,
  the window title) refresh them after detecting a new language. Newly started processes
  inherit `LANGUAGE` from the session. The `libluna-i18n` engine is purely instance-based — libLuna
  has no translation policy of its own.
  Locale and time zone are per session (`LC_TIME`, `TZ`) — they take effect after logging out and back in.
- **Network** has its own thin `luna::network` layer (D-Bus), used by
  **both Settings and the panel** (network list, radio state, connecting). The `Snapshot` with devices, access
  points, saved profiles and IPv4 configuration is refreshed in a background thread
  (`Monitor`), so a UI frame never waits on the bus. Passwords go to
  NetworkManager in an `a{sa{sv}}` dictionary — never via `argv`. Static IPv4 is
  written via `address-data`/`dns-data` (NM ≥ 1.54), and the older `addresses`
  and `dns` fields are still read. A new wired profile on an active interface is
  created via `AddAndActivateConnection` (the `network-control` permission), so
  connecting does not require a password; **modifying** a saved system profile requires
  administrative authorization (polkit; the message in the application is clear then).
  WEP and 802.1X networks are recognized but marked as unsupported.
- The **monitor layout** is saved in `displays.conf` (`output <connector> position = x,y`)
  and applied by Selene **live** (`luna-control output-position`): the output model
  and the geometry sent to clients change, without a modeset. Dragging in Settings
  snaps edges (logical tolerance 24 px), and “arrange automatically” lays monitors out
  horizontally. If a new monitor has no position, it is added on the right side.
- **Displays**: the list comes from two sources — the `$XDG_RUNTIME_DIR/luna-monitors` snapshot
  that Selene writes after a modeset (names, geometry, full mode list with Hz),
  and `sysfs` (`/sys/class/drm/*/modes`) as a fallback when the compositor is not running.
  The resolution/refresh choice goes to Selene as `luna-control output-mode`:
  the output thread creates new buffers and framebuffers, switches the CRTC, frees the old
  framebuffers and rebuilds the renderers (GPU too), so the new mode works **immediately**.
  The choice is saved in `~/.config/luna/displays.conf` and selected at startup
  by `pick_mode` (matching resolution + Hz; with no matching mode we fall back to
  the native one). Night light goes through `luna-control night-light` (gamma LUT) and after
  a mode change is uploaded again, because a modeset zeroes the table.
- The **desktop wallpaper** is a user setting (`~/.config/luna/wallpaper.conf`).
  Selene watches the file `mtime` and the image path (`wallpaper_stamp`), so changing it
  works **without logging out**; picking a file from disk does not require administrator privileges
  (unlike the login screen wallpaper, which ends up in `/etc/luna/greeter.conf`).
- The **wallpaper picker** (`Login screen` → “Choose from disk”, `Appearance` → desktop wallpaper)
  shows a **grid of thumbnails, 3 per row** (real PNG previews, cached at 384×216).
  The first tile is **“More wallpapers”**: Pictures, System wallpapers default
  (`/usr/share/wallpapers`, `/usr/share/backgrounds`), home directory, **“Surprise
  me”** (a random wallpaper from the current directory, applied right away) and
  **“Browse disk…”**, which switches to a file list. The toggle tile next to the
  folder name returns to the grid; arrows/Enter handle keyboard selection.
  For the **desktop**, clicking a tile gives a **live preview** (writes
  `wallpaper.conf`, Selene swaps the background right away); **“Cancel”/Esc restores**
  the previous wallpaper, and “Select” keeps the new one. The login screen stays a
  draft, because its file requires administrator privileges.
- **Notifications**: the position is computed within the shell's “chrome” surface
  (panel + launcher). The top corners sit exactly on screen; for the bottom ones we will need
  a separate full-screen overlay surface (next step).
  The D-Bus service now declares `body-markup`, `icon-static` and `sound`; HTML markup
  is reduced to plain text, and the `image-path`/`desktop-entry` hint picks the toast
  icon. The shell also reads the DND file every second, so the switch in Settings
  works without restarting the session.
- **Workspaces**: names and count work immediately (`luna-control
  workspace-name` / `workspace-count`); Selene adds and removes `ext_workspace_v1`
  handles (with the required `done`), so the panel and the `Super+Tab` overview do not
  require logging out. The count is shared with the output thread and is part of the
  frame signature — the desktop does not get stuck with the old dot count. The
  `workspace-corner` option enables switching via the bottom corners, and
  `workspace-overview-corner` opens the overview (Super+Tab) in the top-left corner
  of the workspace area — below the panel, so it does not collide with its menu.
- **External icons**: sets must be in freedesktop format in
  `/usr/share/icons`, `~/.local/share/icons` or `~/.icons` (with `index.theme`).
  libLuna reads **PNG and SVG** files from them (SVG is rasterized with
  `resvg`; when neither is available, the vector fallback remains). The choice is global:
  the launcher, taskbar, files and Settings draw the same set; UI controls
  (arrows, “×”) stay vector.
  The repo ships a ready **Luna-Icons** pack (`assets/icons/Luna-Icons`, regenerate with
  `make icons`), installed to `share/icons/Luna-Icons` — PNG 16–512 px
  plus scalable SVG.
  In addition, Settings write the theme to **GTK 3/4** (`settings.ini`), **GNOME**
  (`gsettings`), **KDE** (`kdeglobals`) and **Qt** (`qt5ct`/`qt6ct`), so new
  applications using those toolkits use it too. The previous GTK theme is remembered
  (`gtk_previous`) and restored when switching back to Luna icons.
- **Pastel style**: Luna's default vector icons are filled and multicolored,
  but each family has its own fixed tint: directories and files — creamy/light blue,
  terminal — mint, settings — pearl, multimedia — pink/lilac, and state
  (Wi‑Fi, battery, volume) — green/violet. The shapes are meaningful: a page has a
  folded corner and text lines, a terminal a window with a prompt, a camera a lens, and an envelope
  a flap. Interface controls (menu, magnifier, arrows, “×”, “+”) deliberately stay
  single-color so they do not clash with the panel and buttons. `Monochrome` disables
  the colors and draws the whole set in the text color.

## Styles from files (`*.theme`)

- The style is applied by `ThemeSettings::resolve_themed`, and the platform uses it for
  the **entire** `frame.theme`: window background, panel, cards, controls, radii, spacing,
  typography and metrics. Previously `App::redraw` only called `resolve()` (mode + accent),
  so choosing a style did not change the interface.
- The resolved theme is cached (`App::theme_cache`), because reading the style directories
  on every frame would be too expensive. A change in Settings invalidates the cache.
- A style can override the accent (`colors.accent` or `accent = …`); if the accent should
  always win over the user's choice, do not set it in the style file.
- Manually editing a `.theme` file while the application is running becomes visible after
  selecting the style again (or after a restart); the file `mtime` is not watched.

## Backend pattern

- Each page has its own data model and `load`/`apply` functions; drawing does not call
  shells and does not read `/sys` in the frame loop.
- We prefer D-Bus/portals/`/sys`; system commands get timeouts and clear errors.
- A shared configuration module in `~/.config/luna/` (`libluna-core::config`):
  `theme.conf`, `locale.conf`, `region.conf`, `icons.conf`, `lock.conf`,
  `notifications.conf`, `workspaces.conf`, `input.conf`. The shell, locker and settings
  read the same `key = value` format.

## Language — live switching

- Choosing a language in Settings writes `~/.config/luna/locale.conf` (`language = pl|en|de|…`).
- Every process on libLuna checks the file `mtime` when the loop wakes up
  (`libluna-platform::refresh_appearance`). On change: `set_locale(preferred_locale())`,
  `load_catalogs_from_dirs()` again and `std::env::set_var("LANGUAGE", …)`.
- The `i18n/<code>.lang` catalogs are built into the binaries; additional ones can be placed in
  `/usr/share/luna/i18n`, `~/.local/share/luna/i18n` or `~/.config/luna/i18n`.
- Applications that keep ready-made strings in their model (the files sidebar, Settings navigation,
  the window title) detect a `locale()` change and rebuild those elements; `Frame::set_title`
  lets you update the `xdg_toplevel` title without a restart.
- The language is shared by the shell, launcher, popups, OSD, notifications, `luna-lock`,
  `luna-polkit`, `luna-files`, the greeter and Settings. Locale (`LC_TIME`) and `TZ` are set by
  the session at login — changing those fields requires logging out and back in.
- **The whole session**: `save_preferred_locale` writes `~/.config/environment.d/00-luna-locale.conf`
  (`LANGUAGE`, and `LANG` too when the locale is generated), calls
  `dbus-update-activation-environment --systemd` and `systemctl --user import-environment`.
  As a result, new programs outside Luna start in the chosen language; already running ones
  have to be restarted (the same as in GNOME/KDE). `luna-session` does this at login as well.
- **Missing locales** (`pl_PL`, `en_US`, `de_DE`, `C.UTF-8`) are generated without root
  by `localedef` into `~/.local/share/locale`, and the session gets `LOCPATH`. This way,
  e.g. German also works in Qt/GTK applications on a system where only Polish and English
  were generated.
- **After an update**, make sure there is no older copy of the shell in `PATH`
  (e.g. `/usr/local/bin/luna-shell` ahead of the newer `/usr/bin/luna-shell`). An old
  shell does not know the refresh mechanism and the language will not change in the panel/launcher
  until it is replaced and restarted.

## Notifications — current state

- **There is no separate daemon process.** `luna-shell` registers the
  `org.freedesktop.Notifications` service on the session bus (`dbus_notifications.rs`),
  so it is the notification daemon.
- Applications (`libnotify`, `notify-send`, Firefox, file managers) call the standard
  D-Bus; the shell turns the request into a toast and an entry in the notification center.
- If another daemon holds the name (e.g. `dunst`/`mako` in another session), `NotificationsBus::spawn`
  returns `None` and Luna does not take over anything. If an **old `luna-shell`** holds the name,
  the new instance takes it over (`ReplaceExisting`); the shell also retries registration
  every 5 s when the name has no owner or the bus connection was dropped.
- The **Notifications** page shows the real service owner and its version
  (`GetServerInformation`), not a static “luna-shell” string.
- Supported: `actions`, `body`, `body-markup`, `icon-static`, `sound`, `persistence`
  (`expire_timeout = 0`), `replaces_id` (replacing an existing entry) and
  `CloseNotification` (reason 3). The shell sends `ActionInvoked` and `NotificationClosed`;
  expiry is reason 1, a user click is 2.
- `body-markup` content is reduced to plain text (libLuna's renderer does not draw
  HTML), and the `image-path`/`desktop-entry` hint or `app_icon` picks the toast icon.
- Remaining limitations: `image_data` and `sound-name` are not drawn/played yet;
  with `LUNA_PANELS=all` only the first shell instance takes the name, and the history
  lives in its process. Applications packaged as Flatpak/Snap require a working
  `xdg-desktop-portal` (it forwards notifications to `org.freedesktop.Notifications`).
- Next: if notifications are to work independently of the shell and consistently across multiple
  monitors — extract `luna-notifyd`: a single service owner, history and DND in one
  place, with shells subscribing to events and drawing toasts/center.
