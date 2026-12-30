# Selene — the Luna environment's Wayland compositor

Selene is the Wayland compositor at the heart of the **Luna** desktop. It is
written in **pure Rust** and deliberately **does not depend on smithay**: the protocol is
handled by our own thin layer on top of `wayland-server` (core + xdg-shell), and the event
loop is a direct `poll` over the listening socket and the backend descriptor. `libLuna` is a
normal crate dependency (`libluna-core`, `libluna-render`, `libluna-i18n`).

## Naming

| Layer | Name | Description |
| --- | --- | --- |
| GUI toolkit | **libLuna** | widgets, rendering, i18n (`libluna/crates/libluna-*`) |
| Environment | **Luna** | desktop (panel, launcher, OSD) — `luna` |
| Compositor | **Selene** | Wayland server — `selene` |
| Login | **Luna Greeter** | login screen for greetd — `luna-greeter` |

Source packages are separate workspaces in top-level directories:
`libluna/`, `luna/`, `selene/`, `luna-greeter/` and `apps/*`. The `de/` directory already
contains only the **session integration** (launcher, `.desktop` entries, XDG portals, sample greetd),
shared by these packages.

## What works (M-K5)

- Global interfaces: `wl_compositor` (v4), `wl_shm`, **`wl_output`** (v4, **one per monitor**),
  `xdg_wm_base` (v1), **`wl_seat`** (v1) with a **pointer and keyboard**, **`zxdg_decoration_manager_v1`**
  and **`zwlr_layer_shell_v1`**.
- Surface lifecycle: `wl_surface` (`attach`/`damage`/`frame`/`commit`), `wl_callback`
  (`done` call on commit), `wl_region`.
- `wl_shm`: `create_pool` → `wl_shm_pool.create_buffer` → `wl_buffer`; buffer pixels are
  read without cloning (mmap cache of the pool, BGRA→RGBA swizzle) and inserted into the window model.
- xdg-shell: `get_xdg_surface` → `get_toplevel`/`get_popup`, the first `commit` sends `configure`
  (and `xdg_toplevel.configure`), `ack_configure`, `set_title`/`set_app_id`.
- **Nested output**: `libluna-platform` opens a window on the parent compositor (a separate
  thread), and `libluna-render` composes the scene (background + windows in `z` order). The renderer has a
  `Scene::image`/`ImageData` primitive (zero-copy).
- **Input**: bus (queue + a socket pair to wake `poll`). The output thread
  forwards events from the parent; the protocol routes them to clients:
  `wl_pointer` (`enter`/`motion`/`button`/`axis`/`leave`) and `wl_keyboard` (`keymap`
  from a built-in XKB map, `enter`/`leave`/`key`/`modifiers` with modifier synthesis).
- **Window management (floating)**: hitting a window = focus + raise (`z`);
  **server-side decoration** (SSD): title bar with the title (`set_title`), **minimize /
  maximize / close** buttons, **resize on all edges and corners**, **maximize** and
  **fullscreen** (the window lands on its monitor), `xdg-decoration` (always `server_side`).
  Shortcuts: `Super+M` (minimize), `Super+F` (fullscreen),
  `Super+↑`/`Super+↓` (maximize/restore), `Super+Tab` (window switcher),
  `Super+F12` / `Print` (screenshot palette: all monitors, monitor number,
  area selection), `Super+L` (log out — ends the session).
- **`xdg_popup`**: menus/context menus from the positioner (`anchor_rect` + offset), closed
  by clicking outside (`popup_done`).
- **`wlr-layer-shell`**: panels/docks — anchors, margins, exclusive zone, layers
  (`background`/`bottom`/`top`/`overlay`) and monitor selection; the foundation of the Luna desktop.
- **Monitors**: model `Vec<OutputInfo>` with position and layout, one `wl_output` global per monitor,
  **portable DRM/KMS detection** (`drm.rs`: ioctl `GETRESOURCES`/`GETCONNECTOR`, native mode),
  with a fallback to a single nested output when DRM is unavailable.
- **Clipboard** (`wl_data_device_manager`): copy/paste between clients — `wl_data_source`,
  `data_offer`/`offer`/`selection` broadcast to the remaining devices, `wl_data_offer.receive`
  forwarded to the source (`.send`). **Drag & drop**: `start_drag`, `enter`/`motion`/`leave`/
  `drop` to the target (with an offer), `dnd_drop_performed`/`dnd_finished`/`cancelled` to the source.
- **Keyboard**: layout and variant from the environment (`LUNA_KEYBOARD_LAYOUT`, `LUNA_KEYBOARD_VARIANT`,
  sanitized), `wl_keyboard.repeat_info`.
- **Real DRM/KMS output** (`SELENE_BACKEND=drm`, optional): acquiring master, selecting the monitor's
  native mode (maximum resolution, then highest refresh rate), a "dumb" buffer,
  framebuffer (`ADDFB2`), `SETCRTC` and **page-flip** on detected monitors; rendering
  the scene directly into buffers (double buffering). When another session holds master — a safe
  fallback to nested (it does not take over the screen).
- **evdev input** (`SELENE_INPUT=evdev`, optional): direct reading of `/dev/input/event*`
  (relative pointer with a virtual cursor, buttons, wheel, keyboard) — native input
  for DRM mode, without a parent compositor. Requires access to the `input` group/root.
- **Isolation from console signals**: in DRM mode, Selene creates its own process group and
  takes over the VT foreground (`vt.rs`). Without this, the kernel console (which stays in text mode)
  sent `SIGINT` from Ctrl+C to the **entire** process group of the session — the `greetd`
  process supervising the session died, and logind ended the session (it looked like a logout). `SIGINT`,
  `SIGQUIT` and `SIGTSTP` are ignored, and `SIGTERM`/`SIGHUP` log the sender's pid and terminate
  the session with code `128+n`.
- Multilingual support (`libluna-i18n`) and optimization (`[profile.release]` LTO, `shm` cache).

## Luna shell (`luna`)

Luna graphical environment (the GNOME Shell equivalent) on libLuna, running on the Selene
compositor.

- `luna/src/panel.rs` — **top panel** (the burger button alone, window title, clock/date,
  toggle buttons with icons, workspaces, user) and **launcher** in three views:
  **List**, **Grid**, **Carousel** (segmented switch in the header).
  Icons from the `libluna-widgets::icon` package (`IconName`/`paint_icon`) — vector, consistent with the style.
- `luna-panel` (bin) — headless rendering: `docs/images/luna-panel-idle.png`,
  `luna-launcher-{list,grid,carousel}.png`, `luna-popup-*.png` (including
  `luna-popup-notifications.png`) and `luna-osd.png`.
- `luna-shell` (bin) — live "chrome" surface: the burger opens/closes the launcher,
  view switcher, **list scrolling**, clicking an application **launches** it;
  **keyboard navigation** (arrows move the selection, `Enter` launches, `Esc` closes),
  plus the **OSD** and **notifications** (`osd.rs`, `notifications.rs`) with package icons.
  Clicking the clock opens the calendar **and notification center** (history, "Clear");
  a dot next to the clock shows that there are notifications in history.
- **Launcher search**: the field has an **"×"** button that clears the query, and closing
  the launcher resets the search and scroll position — the next opening shows the full list.
- **Right-click menu in the launcher**: right-clicking an application opens a menu with actions
  *Open*, *Add to favorites / Remove from favorites*, *Open as administrator*
  (polkit/pkexec — password dialog), *Copy launch command* and *Uninstall*
  (opens the Store on the package). The menu also supports arrows and `Enter`; `Esc` closes
  only the menu, not the launcher.
- **Fresh application list**: after installing a package (a new `.desktop` file) the launcher
  detects the change on its own (a cheap marker of `applications/` directories, checked every second)
  and adds the new application without restarting the shell.
- **Panel and launcher**: every clickable element (burger, window buttons, workspace dots,
  toggles, clock, user, power, launcher tiles/rows, view switcher,
  search "×", Quick Panel tiles and buttons, session menu, Wi-Fi and volume lists)
  highlights under the cursor. The mechanism is shared (`libluna_widgets::Hover`):
  the shell feeds it events, and drawing queries `is_hovered`/`index`.
- **Lock screen** (`luna-lock`): fullscreen `wlr-layer-shell` overlay with an exclusive keyboard,
  password verified in the background through PAM, a single surface
  drawn on all monitors. Entry: session menu → **Lock Screen**.
  The background is **the same wallpaper as on the desktop** (dimmed behind the card):
  `LUNA_WALLPAPER`/`SELENE_WALLPAPER`, then `~/.config/luna/wallpaper.conf`
  (`path=/path/to.png`); no file → built-in Luna artwork.
  `SELENE_NO_WALLPAPER=1` disables the wallpaper on the lock screen as well.
- **Session menu**: Settings, Lock Screen, Log Out, Restart, Shut Down.
  Restart and shutdown go through `systemctl` (not `loginctl`, which has no such commands).
- **Notification daemon** (in `luna-shell`): standard `org.freedesktop.Notifications`
  with actions, `replaces_id`, `CloseNotification` and persistent entries (`expire_timeout = 0`).
  History, DND and the notification center are in the same shell; applications call ordinary D-Bus.
- **Luna Settings** (`luna-settings`, `apps/luna-settings`) — settings center on
  libLuna: sidebar with sections **Environment / Hardware / Information** and pages
  **Appearance** (theme, accent, style), **Icons** (vector style + **external
  freedesktop sets**, e.g. Papirus, with preview and global selection), **Login Screen**
  (wallpapers with thumbnails, greeter theme and clock; draft changes, **Apply
  changes** button and **administrator password form** via `sudo -S`), **Lock Screen**
  (per user, without root), **Notifications** (DND + toast corner + **test**),
  **Language & Region** (searchable language/locale/timezone selector; `locale.conf` +
  `region.conf`; changing the language takes effect **immediately** in all Luna applications),
  **Workspaces** (count + names; the panel and `Super+Tab` update
  live through `luna-control`), **Displays** (DRM reading
  + brightness), **Sound**, **Power**, **System** and **About Luna**. Entry from the session menu
  ("Settings") and a `.desktop` entry. Previews:
  `cargo run --manifest-path apps/luna-settings/Cargo.toml --bin preview` → `docs/images/luna-settings-*.png`.
- **Luna Terminal** (`luna-terminal`, `apps/luna-terminal`) — VT100/xterm emulator without
  GTK/VTE: `posix_openpt` + `fork`/`exec`, 2000-line scrollback, 16/256/truecolor,
  alternate screen mode (`vim`, `less`, `htop`), application cursors and an xterm-256color
  keyboard map. Monospace font: `TextEngine::mono()` + `AppConfig::monospace(true)`.
  Entry from the `eu.luna.Terminal.desktop` entry; headless preview:
  `cargo run --manifest-path apps/luna-terminal/Cargo.toml --bin preview` → `docs/images/luna-terminal.png`.
  Details: [`docs/terminal.md`](../docs/terminal.md).
- **Luna Editor** (`luna-editor`, `apps/luna-editor`) — text and code editor:
  syntax highlighting (Rust, TOML, JSON, Markdown, Shell, C/C++, Python) via
  the new `CodeView` in libLuna, line numbers, current line, scrolling on both axes,
  selection, clipboard, undo/redo, search (`Ctrl+F`), "Go to line"
  (`Ctrl+G`), LF/CRLF and BOM preservation, and atomic file saving.
  Entry from the `eu.luna.Editor.desktop` entry (text/code MIME — also from Files via
  "Open with"); headless preview:
  `cargo run --manifest-path apps/luna-editor/Cargo.toml --bin editor-render --`
  → `docs/images/luna-editor.png` and `luna-editor-dark.png`.
  Details: [`docs/editor.md`](../docs/editor.md).
- **Luna Media** (`luna-media`, `apps/luna-media`) — viewer for images, RAW files,
  videos and PDFs: gallery with thumbnails, preview with zoom and pan,
  slideshow, video player (pause, seek, mute) and a PDF
  reader with page changing and text selection. PNG/JPEG/SVG images we decode
  natively, RAW files through an embedded JPEG preview or full `dcraw_emu` demosaic,
  everything else and videos through `ffmpeg`, PDF pages through poppler; sound through
  `pw-play`/`paplay`.
  Entry from the `eu.luna.Media.desktop` entry; headless preview:
  `cargo run --manifest-path apps/luna-media/Cargo.toml --bin preview` →
  `docs/images/luna-media.png`, `luna-media-viewer.png`, `luna-media-video.png`,
  `luna-media-pdf.png`.
  Details: [`docs/media.md`](../docs/media.md).
- **Luna Time** (`luna-clock`, `apps/luna-clock`) — local and world clock,
  timer, stopwatch and calendar with custom events, holidays computed
  offline and an automatic theme at selected hours. The panel reads the same events
  file (dots and day schedule) and opens the application on the selected day; after closing
  the application, a running timer/stopwatch shows up as a widget below the bar.
  Entry from the `eu.luna.Clock.desktop` entry; previews:
  `cargo run --manifest-path apps/luna-clock/Cargo.toml --bin preview` →
  `docs/images/clock-*.png`.
  Details and privacy: [`docs/clock.md`](../docs/clock.md).
- **Luna Calculator** (`luna-calculator`, `apps/luna-calculator`) — standard and
  scientific calculator: the four operations, percentages, parentheses, trigonometry,
  logarithms, powers, factorial, `π`/`e`, `DEG`/`RAD` and scientific notation. The result is
  computed locally, and a preview appears even before `=`. The menu in the title bar
  offers **History** (the last 100 calculations, saved locally), **Settings**
  (angle unit, startup mode; saved in `~/.config/luna/calculator.conf`)
  and **About Calculator**. Entry from the `eu.luna.Calculator.desktop` entry;
  previews:
  `cargo run --manifest-path apps/luna-calculator/Cargo.toml --bin preview` →
  `docs/images/calculator-*.png`.
  Details: [`docs/calculator.md`](../docs/calculator.md).
- **Live multilingual support**: `libluna-platform` watches `~/.config/luna/locale.conf`,
  reloads the `libluna-i18n` catalogs, sets `LANGUAGE`/`LANG` and redraws the window;
  applications with cached strings (sidebar, navigation, window title) refresh them after
  the language change. Settings also write `~/.config/environment.d/00-luna-locale.conf`
  and update the D-Bus/systemd user environment, so **new applications outside Luna**
  start in the new language. Details: `docs/settings.md`.
- **Icon gallery**: `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin icons` → `docs/images/icons.png`
  (the entire `IconName::ALL` with labels, light and dark theme).
- **Real applications**: `apps.rs` scans `.desktop` files (`XDG_DATA_HOME`/`XDG_DATA_DIRS`),
  parses `[Desktop Entry]` (names localized by `LANG`), filters `NoDisplay`/`Hidden`;
  preview: `cargo run --manifest-path luna/Cargo.toml --bin luna-apps`. When there are no `.desktop` files — a demo set.
- `libluna-platform` now supports both modes: an `xdg-shell` window (CSD) and a layer
  surface (`AppConfig::layer(LayerConfig::…)`) — `LayerConfig::top_panel`/`overlay`/`top_chrome`
  and a transparent background (`AppConfig::transparent`).
- Data (`PanelState`, `App`) is separated from drawing (`PaintCtx`), so the same code
  handles previews and the live session. Notification center preview:
  `docs/images/luna-popup-notifications.png` (`cargo run --manifest-path luna/Cargo.toml --bin luna-panel`).

## Login manager (`luna-greeter`)

- `luna-greeter` is a **greetd** frontend (JSON over `GREETD_SOCK` / `/run/greetd-ipc`);
  PAM, logind and session startup stay in the daemon, and the UI runs as the `greeter` user.
- The screen shows local accounts from `/etc/passwd`, allows typing any name (LDAP/SSSD),
  and detects sessions from the system `wayland-sessions/` and `xsessions/` (Wayland/X11 menu).
  After a successful login it remembers the last account/session, and takes avatars from AccountsService.
  It handles `auth_message` (`secret`/`visible`/`info`/`error`), retries after `auth_error`
  and starts the selected session via `start_session`.
- `de/session/luna-greeter-session` starts Selene as the greeter compositor and releases DRM
  after the greeter finishes. greetd configuration: `de/greetd/config.toml.example`.
- USB unlock keys from Settings → Users also work at the greetd login screen via
  the root PAM helper `luna-usb-pam` (`pam_exec` line; example:
  `de/greetd/pam.d-greetd.example`). Keys use format `LUNA-USB-KEY-3`
  (AES-256-GCM + Ed25519, bound to the installation key in `/var/lib/luna`),
  provisioning uses the root helper `luna-usb-key` (admin approval in Settings).
  Without a matching key PAM falls back to the normal password prompt; legacy
  V1/V2 files are rejected and require explicit recreation. USB media are mounted
  automatically by the udev rule `70-luna-usb-mount.rules` + `luna-usb-mount`
  helper in `/run/luna/usb-keys/<dev>` (`nosuid,nodev,noexec`), so no manual
  "Mount" click is needed; detaching unmounts only that mount point. Security
  model and limitations: `docs/usb-auth.md`.
- Installation details, requirements (`video`/`render`/`input`, `wlr-layer-shell`) and preview mode:
  [`docs/greeter.md`](../docs/greeter.md).

## Not yet

- **evdev input** (`evdev.rs`): implemented and controlled by `SELENE_INPUT=evdev`, but
  it requires access to `/dev/input` (the `input` group/root); without it, Selene reports
  `evdev input unavailable`.
- GLES/acceleration: ✅ **nested** composition through EGL (`SELENE_GPU=1`), client GPU
  buffers (`zwp_linux_dmabuf_v1`); in DRM mode the output is still CPU. Missing:
  monitor hotplug (`zwlr_output_manager`), `libinput` (touchpad gestures,
  acceleration) instead of raw events.
- **Primary selection** (`primary selection`); IME / `text-input`.
- Dynamic `wl_output` (mode change), keyboard focus after clicking outside the window.
- Rendering only when the model changes (partial refresh/damage).

## Running

```sh
# runtime directory with 0700 permissions
mkdir -p .selene-runtime && chmod 700 .selene-runtime
XDG_RUNTIME_DIR="$PWD/.selene-runtime" cargo run --manifest-path selene/Cargo.toml
# → "Selene compositor started (wayland-0)" + wayland-0 socket in the runtime directory
```

`XDG_RUNTIME_DIR` is usually set by the session manager. When it is missing (e.g. `pam_systemd`
did not create a session), Selene picks the directory itself: first `/run/user/<uid>`, and when that does not
exist — it creates a private `0700` directory under `$TMPDIR`. The `luna-session` script makes the same
choice earlier, so clients inherit the variable as well. `luna-session` also starts
the `luna-shell` shell (panel/OSD), provided it is installed; in DRM mode Selene
draws its own cursor (an arrow), because there is no parent compositor.

The session startup log goes to the persistent file `~/.local/state/luna/session.log`
(LightDM keeps only two `.xsession-errors` files and rotates them on every session, so
without this the diagnostics are lost).
- **Screenshots without a mouse**: `touch "$XDG_RUNTIME_DIR/luna-shell-launcher"` opens/closes
  the launcher in the running shell (useful for language and appearance tests).

Nested mode (the default) opens a window on the parent compositor. **Real DRM output**
(when you have a free master, e.g. from a separate console):

```sh
SELENE_BACKEND=drm XDG_RUNTIME_DIR="$PWD/.selene-runtime" cargo run --manifest-path selene/Cargo.toml
# diagnostics without changing the mode:  SELENE_DRM_PROBE=1 cargo run --manifest-path selene/Cargo.toml
# native input (when there is no parent compositor):  SELENE_INPUT=evdev cargo run --manifest-path selene/Cargo.toml
```

Note: DRM mode takes over the screen (page-flip); when your session holds master, Selene
reports this and does **not** touch the displays. When the session is started by a login manager, the greeter
may still hold master for a moment — Selene waits for it for up to ~5 s, then gives up.

Environment installer (binaries + the "Luna" session + translations + themes).
The main root installer has a TUI with component selection (installs missing system dependencies
for the selected components, builds as your user, installs system-wide via sudo or per-user into
`~/.local`, and configures greetd when `greeter` is selected). libLuna itself is linked statically
into the binaries; the installer only lays down its data files and the `libluna-eq.so` plugin:

```sh
./install.sh                                                 # TUI: choose components and mode
./install.sh --user --components files,editor                # selected apps into ~/.local
./install.sh --system --components selene,luna,greeter       # system install
```

Lower-level CLI (`scripts/install.sh`) is still available for advanced use:

```sh
./scripts/install.sh --destdir /tmp/luna-test --prefix /usr   # test without system changes
sudo ./scripts/install.sh --prefix /usr                        # system installation
./scripts/install.sh --components selene,luna,terminal        # selected components only
./scripts/deps.sh --check --components selene,luna --build    # check system dependencies
```

Session files: `de/session/luna-session` (launcher) and `de/session/selene.desktop`
(`share/wayland-sessions`). The launcher runs `luna-shell`, `luna-desktop`,
`luna-polkit` and `luna-security` under a lightweight supervisor: a crashed process
is restarted automatically with exponential backoff (1 → 2 → 4 → 8 s, reset after
20 s of stable work). `luna-shell` asking for a surface restart (panel edge change)
exits with code 75 and is relaunched immediately without duplicating the process.
When the session ends, the `EXIT` trap stops all supervised processes and the
monitor watcher. In the login menu there is one session **"Luna"**: by default
`LUNA_GPU=1`, so Selene advertises `zwp_linux_dmabuf_v1` and composes client buffers
in hardware. When EGL/dmabuf is unavailable or the driver rejects the buffer, the compositor
automatically falls back to the CPU path. For diagnostics you can disable the GPU: `LUNA_GPU=0 luna-session`.
The session icon (`Icon=luna`) is `assets/branding/luna.svg` — the installer places
it in `share/icons/hicolor/scalable/apps` and rasterizes it (rsvg-convert) to PNG in sizes
16–256 and `share/pixmaps`, so the greeter shows it even without SVG support.

You can connect a client by setting `WAYLAND_DISPLAY=wayland-0` (`XDG_RUNTIME_DIR` is chosen
by the client itself as a fallback, just like Selene — see `libluna_core::runtime`). Rendering will appear once
the display backend comes up.

## Security

- Wayland clients run with the privileges of the same user and are **trusted** — the compositor
  does not sandbox applications (as in any Wayland). The security boundary is the user/system.
- The Wayland socket is created in `XDG_RUNTIME_DIR` with `0700` permissions; Selene validates this directory,
  and when it is missing — chooses a safe fallback (no setuid, no network sockets).
- Input (`/dev/input`, `input` group) and DRM master (`/dev/dri`, `video`/root group) are
  group permissions — a deliberate decision for DRM mode, not a requirement of nested mode.
- Robustness: client handling is isolated (`catch_unwind`), locks recover state after
  a mutex is "poisoned" (`sync::LockExt`), the `wl_shm` buffer is validated (sizes, `stride`, no
  SIGBUS/OOM), and queues (frame-callbacks, MIME) have limits.

## Architecture

```
selene/src/
  main.rs        # display, globals (wl_output per monitor), socket, poll loop
  state.rs       # state: window model (min/max/fullscreen), z-order, focus, drag/resize, monitors
  compositor.rs  # wl_compositor / wl_surface / wl_region / wl_callback + window composition
  shm.rs         # wl_shm / wl_shm_pool / wl_buffer (+ mmap cache, pixel readout)
  shell.rs       # xdg_wm_base / xdg_surface / xdg_toplevel / xdg_popup / xdg_positioner
  decoration.rs  # zxdg_decoration_manager_v1 (SSD: server_side reply)
  layer.rs       # zwlr_layer_shell_v1 (panels/docks: anchors, layers, monitor selection)
  data.rs        # wl_data_device_manager (clipboard + drag & drop)
  monitors.rs    # wl_output (multi-monitor model, layout, hit testing)
  drm.rs         # DRM/KMS detection + scanout (ioctl, dumb buffer, page-flip), nested fallback
  seat.rs        # wl_seat: pointer + keyboard + input routing and window operations
  evdev.rs       # input from /dev/input/event* (DRM mode, virtual cursor)
  input.rs       # input bus (queue + wakeup)
  output.rs      # nested output (libluna-platform + libluna-render)
```

## Screenshots

![Luna desktop session](../docs/images/luna-desktop.png)

![Luna lock screen](../docs/images/luna-lock.png)

![Luna Greeter](../docs/images/greeter.png)
