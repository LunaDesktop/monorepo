# Luna tests

This document describes what we test and how — from widget unit tests to the full
session flow on a nested compositor.

## 1. Unit and integration tests (no window)

Every workspace has its own `Cargo.toml`/`Cargo.lock`, so tests are run through a
shared script:

```sh
./scripts/workspaces.sh test          # wszystkie pakiety, bez doctestów
./scripts/workspaces.sh test -- --nocapture
```

Doctests require `rustdoc` in `PATH` (toolchains without `rust-docs` do not have it):

```sh
./scripts/workspaces.sh test-doc
```

Scope:

| Layer | What is checked |
|---|---|
| `libluna-core` | geometry, colors, themes, settings, i18n |
| `libluna-render` | scene, clipping (including text), rasterization, SVG icons |
| `libluna-widgets` | hit-testing, layout, text field selection and clipboard (`clipboard_command`), icon gallery |
| `libluna-platform` | event mapping, `wl_data_device` clipboard, window actions |
| `selene` | input routing, clipboard, xdg-shell, XWM, window geometry |
| applications | UI logic without Wayland: demo (interactions), Settings, Files, Terminal |

### Clipboard in text fields

The flow has three layers — worth knowing when writing tests:

1. `libluna-widgets::clipboard_command(&mut pole, &KeyEvent)` recognizes
   **Ctrl+C / Ctrl+X / Ctrl+V** and returns `TextClipboardCommand`
   (`Copy(Option<String>)`, `Cut(Option<String>)`, `Paste`).
   The widget itself knows nothing about Wayland, so it does not touch the clipboard.
2. The application passes the text to `Frame::copy_to_clipboard`, and on `Paste` calls
   `Frame::paste_from_clipboard` and remembers the **target field**.
3. The platform reads the clipboard in the background and sends `Event::Paste(String)`;
   the application inserts the text into the remembered field (`Entry::paste`).

Unit tests cover step 1 (`clipboard_command`) and routing in applications
(e.g. `luna-demo/tests/interaction.rs`, the `paste_into` tests in Settings/Files).

## 2. Full session smoke test (`scripts/session-smoke.sh`)

The harness starts its **own, nested Selene** in an isolated `XDG_RUNTIME_DIR`
and drives it through `SELENE_INPUT_SCRIPT` (the same events as from evdev).
It does not touch the user's running session.

```sh
# najpierw binarki (domyślnie profil release, wspólny target/)
./scripts/workspaces.sh build --release

# test (potrzebny działający nadrzędny kompozytor Wayland)
./scripts/session-smoke.sh
# równoważnie, przez wspólny runner:
./scripts/workspaces.sh smoke

# szybszy wariant na buildzie debug
LUNA_SMOKE_PROFILE=debug ./scripts/session-smoke.sh

# wskazanie konkretnego gniazda nadrzędnego kompozytora
LUNA_SMOKE_PARENT=/run/user/1000/wayland-0 ./scripts/session-smoke.sh

# ten sam test z backendem GPU kompozytora (brak EGL = automatyczny fallback CPU)
SELENE_GPU=1 ./scripts/session-smoke.sh
```

Variables:

| Variable | Meaning |
|---|---|
| `LUNA_SMOKE_PROFILE` | `release` (default) or `debug` — the `target/<profile>` directory |
| `LUNA_SMOKE_BIN_DIR` | a directory with binaries directly |
| `LUNA_SMOKE_PARENT` | path to the parent compositor's socket (`wayland-0`) |
| `SELENE_BIN`, `LUNA_SHELL_BIN`, `LUNA_TERMINAL_BIN`, `LUNA_SETTINGS_BIN`, `LUNA_LOCK_BIN` | override individual binaries |

Requirements: a running parent Wayland compositor, `python3` and `dd`/`stty`
(coreutils). Clients get isolated `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`,
so the test does not depend on the language or theme from `~/.config`.

### What it checks

1. **Compositor start** — Selene creates `wayland-0` and the `luna-control` socket.
2. **Panel** — `luna-shell` maps a layer surface (`layer=true`).
3. **dmabuf** — `luna-control dmabuf`: `enabled=true` only with a GPU
   (`SELENE_GPU=1`/`LUNA_GPU=1`), `enabled=false` on CPU. The global must not
   appear without a backend that can display it.
3. **Launcher + favorites** — clicking the burger opens the launcher, and right-clicking the first
   tile opens the context menu; choosing "Add to favorites" writes `pinned=`
   to `$XDG_CONFIG_HOME/luna/launcher.conf`; reopening the menu and choosing
   "Remove from favorites" removes the entry. This checks the whole path: tile hit-test →
   context menu → `Launcher::toggle_pin` → atomic write. The same test verifies that
   `Esc` closes the menu, not the whole shell.
4. **Windows** — `luna-settings` and terminals map as ordinary windows.
5. **Keyboard** — a character sent by the script reaches the process in the PTY (`dd` writes the byte).
6. **Clipboard between clients** — terminal A copies a line (`Ctrl+Shift+C`),
   terminal B pastes it (`Ctrl+Shift+V`), and the result lands in a file.
   This tests the full path: `wl_data_source` → Selene → `wl_data_offer` → the second client.
7. **Lock screen** — `luna-lock` maps the overlay and **grabs the keyboard**:
   a character sent after locking does not reach the terminal underneath.
8. **Shutdown** — all processes terminate on `SIGTERM` (no hung clients).

### X11 test (`scripts/x11-smoke.sh`)

A separate test for the `Xwayland + XWM` path (requires `xclock` from the `x11-apps` package):

```sh
./scripts/x11-smoke.sh
# lub
make smoke-x11
```

It checks: Xwayland startup and the `luna-display` marker, `wm=true` from
`luna-control x11`, the `xclock` window as an ordinary window (not a layer),
**maximization** and **closing** with our SSD buttons, and that the width
after maximization is exactly the monitor width (an X11 frame regression).

### What the harness does not do

- It **does not log in through the greeter** (`greetd`/PAM) and **does not unlock** the screen with a password —
  that requires real credentials and a full logind session. Locking is verified
  as an overlay + keyboard grab; unlocking remains a manual test.
- It **does not test DRM/KMS** — it deliberately uses the nested backend so it does not take over the screen.
  Check the DRM path on a test machine: `SELENE_BACKEND=drm SELENE_INPUT=evdev selene`.
- It **does not test monitor hotplug** or XWayland (disabled with `SELENE_NO_XWAYLAND=1`).

### Debugging a failed run

On error the script **leaves the temporary directory in place** and prints its path. It contains:

- `selene.log` — compositor messages and `luna-control` responses,
- `<name>.log` — stdout/stderr of each application (panel, terminals, Settings, lock screen),
- `input` — the exact input script that was sent.

On success the directory is removed.

## 3. Manual tests (full session)

Before a release it is worth going through the checklist on a real DRM session:

1. Greeter → select the Luna session → log in.
2. Panel: launcher, quick panel, notifications, workspace switching.
3. Terminal: selection, `Ctrl+Shift+C/V`, new tab, Terminal settings.
4. Settings: language, theme, login screen wallpaper (requires the administrator password).
5. Files: copy/move, name conflicts, trash, preview.
6. `luna-lock` (Super+L): locking on all monitors, unlocking with a password.
7. Logging out from the session menu → back to the greeter with no hung processes.

## 4. Rules for writing new tests

- UI logic must be testable **without Wayland** — events come in through
  `handle_events`, state comes out as fields of the application struct.
- Platform actions (`close`, `copy_to_clipboard`, `paste_from_clipboard`) are
  deferred to the application state and applied in the frame loop — thanks to this a test
  does not need `Frame`.
- Add a new keyboard shortcut in a text field through
  `libluna-widgets::clipboard_command`, not by copying the logic into the application.
- Add a new protocol in Selene together with an assertion in `session-smoke.sh` or
  a unit test of the routing.

## 5. Related documents

- [`docs/rendering.md`](rendering.md) — CPU backend, benchmark and GPU criteria,
- [`docs/api-stability.md`](api-stability.md) — what is a contract, what is experimental,
- [`docs/architecture.md`](architecture.md) — layers and boundaries of responsibility.
