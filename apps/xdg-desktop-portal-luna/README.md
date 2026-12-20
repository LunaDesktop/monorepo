# xdg-desktop-portal-luna

Native XDG portal backend for the **Luna** environment — without GTK and without GNOME.
A process registered on the session bus as
`org.freedesktop.impl.portal.desktop.luna` currently supports:

| Interface | Methods | State |
| --- | --- | --- |
| `FileChooser` | `OpenFile`, `SaveFile`, `SaveFiles` | libLuna window, glob/MIME filters, preview |
| `AppChooser` | `ChooseApplication`, `UpdateChoices` | native application chooser window |
| `Access` | `AccessDialog` | native Deny/Grant consent window |
| `Settings` | `Read`, `ReadAll`, `SettingChanged` | theme, accent, contrast and reduced motion |
| `Wallpaper` | `SetWallpaperURI` | saves the wallpaper to `wallpaper.conf` |
| `Email` | `ComposeEmail` | launches `luna-email` with a ready draft |
| `Account` | `GetUserInformation` | user consent, login, name and avatar |
| `Lockdown` | properties | session lockdowns held in memory |
| `Inhibit` | `Inhibit`, `CreateMonitor` | lock handle via `Request.Close` |
| `Notification` | `AddNotification`, `RemoveNotification` | forwarding to `org.freedesktop.Notifications` with actions and icons |
| `Print` | `PreparePrint`, `Print` | CUPS printer selection window, token and `lp` job |
| `DynamicLauncher` | `PrepareInstall`, `RequestInstallToken` | shortcut install confirmation via a consent window |

All other interfaces not on this list are intentionally disabled in `luna-portals.conf`.

## Why a separate backend

The GTK backend (`xdg-desktop-portal-gtk`) links `libgnome-desktop` (wallpaper) and does not
start on a system without GNOME. Instead of patching it, Luna has its own backend: the file
chooser window is drawn by `libluna-platform` + `libluna-widgets`, and settings are read
from the same `theme.conf` that Luna's shell and Settings use.

## How it works

- The window is created **only on request** — the process waits on the bus and does not keep a
  hidden window in the background.
- For each request, an `org.freedesktop.impl.portal.Request` object is exported
  under the `handle` path, so the frontend can
  cancel it (`Close`); `Close` wakes the GUI loop via `WakeHandle` (without
  polling every frame).
- The result is a list of `file://…` URIs (percent-encoded path bytes).
- `Settings` reads `ThemeSettings::load()` and `AccessibilitySettings::load()` on
  every call, and a file watcher emits `SettingChanged`, so a theme or accessibility change
  is visible without restarting the portal.

## Backend selection

Installed files:

- `/usr/share/xdg-desktop-portal/portals/luna.portal` — interface declarations,
- `/usr/share/xdg-desktop-portal/luna-portals.conf` — backend selection in the session,
- `/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.luna.service`,
- `/usr/lib/systemd/user/xdg-desktop-portal-luna.service`.

`luna-portals.conf` has `default=none`. This matters: without it, for an interface not
supported by Luna the frontend would fall back to the system `default=gtk`
and try to launch the broken GTK backend (dozens of seconds of waiting for
each interface). `none` makes the selection finish immediately.

## Building and testing

```sh
cd apps/xdg-desktop-portal-luna
cargo build --release
cargo test
cargo clippy --all-targets
```

A smoke test through the **frontend** (`xdg-desktop-portal`), which opens a window for 3 s
and closes it via `Request.Close`:

```sh
cargo run --example portal-smoke
```

A direct backend test (no GUI, no frontend) — settings:

```sh
busctl --user call org.freedesktop.impl.portal.desktop.luna \
  /org/freedesktop/portal/desktop \
  org.freedesktop.impl.portal.Settings Read ss \
  org.freedesktop.appearance color-scheme
```

## Installation without root (testing)

```sh
./scripts/install.sh --user --only portal --no-build
systemctl --user restart xdg-desktop-portal.service
```

`--user` installs the systemd unit in `~/.local/share/systemd/user` (a
directory that systemd actually searches) and the D-Bus activation file in
`~/.local/share/dbus-1/services`.

## Roadmap

Further improvements worth adding:

- embedding the window in the application window (`xdg-foreign`, `parent_window`),
- print job options (number of copies, page range) in the `Print` window.
