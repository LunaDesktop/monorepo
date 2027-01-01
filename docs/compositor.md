# Selene — architecture and protocols

Selene is currently built on **Smithay 0.7**. The low-level layer
(DRM/KMS, GBM, EGL, libinput, libseat, winit) comes from Smithay's backends,
the Wayland protocols from `smithay::wayland`, and the floating window manager is
our own thin layer in `src/wm/`.

## Module architecture

| Directory | Contents |
| --- | --- |
| `src/backends/` | `udev.rs` (DRM/KMS+GBM+EGL+libinput), `winit.rs` (nested), `drm_scanner` |
| `src/handlers/` | handlers and delegations: compositor, xdg-shell, seat/data-device, layer-shell, decoration |
| `src/wm/` | window positioning and focus, move/resize grabs, shortcuts, SSD |
| `src/state.rs` | `SeleneState`, `Space<Window>`, `Seat`, configuration, IPC |
| `src/render.rs`, `src/ui.rs` | frame composition and the LunaDesktop UI hook |
| `src/ipc.rs` | Unix socket for controlling the compositor |

New windows are centered in the work area of the active output (with a cascading
offset), respecting `wlr-layer-shell` panel exclusive zones.
A click raises the window, sets keyboard focus and assigns the `Activated` state.
Decorations are server-side by default (SSD), and `Super + LMB/RMB` starts
moving/resizing without client involvement.

> The protocol list below also describes the historical implementation on
> `wayland-server`. Most of the mechanisms listed are now provided
> by Smithay; the list remains a useful record of decisions and edge cases.

## What works

| Protocol / feature | Notes |
|---|---|
| `wl_compositor` v4 | `wl_surface`, regions, damage, frame callbacks |
| `wl_subcompositor` v1 | child surfaces: `sync`/`desync`, position, stack order, alpha composition |
| `wl_shm` v1 | ARGB/XRGB/ABGR/XBGR → RGBA, pool with `resize` |
| `wl_output` v4 | geometry, mode, 1× scale, name, `done` |
| `zxdg_output_manager_v1` v3 (`xdg-output`) | **logical** position and size, connector name and description (`DP-1`). Events are sent **before** `wl_output.done` — a v3 client finishes the batch on `wl_output.done` and with the reverse order it computed a zero-size monitor (GTK4: `scale >= 1` assertion and segfault). We send `zxdg_output_v1.done` only to v1/v2 (it is deprecated since v3) |
| `wp_single_pixel_buffer_v1` | 1×1 buffers (`memfd`, ARGB8888) — GTK4/Chromium backgrounds and masks without a full shm buffer |
| `wp_content_type_v1` | content kind (`none`/`photo`/`video`) stored in `SurfaceData.content_type`; input for future scanout decisions |
| `wp_tearing_control_v1` | `vsync`/`async` preference accepted and stored (`SurfaceData.tearing`); presentation is still synchronized to vblank — the protocol allows ignoring it |
| `wp_pointer_warp_v1` | moving the cursor within a window (X11 apps via Xwayland, Java/AWT, Wine); a request outside the window is rejected, per the protocol |
| `zwp_keyboard_shortcuts_inhibit_v1` | desktop shortcut inhibitor for games/emulators/remote desktop; while the inhibitor is active, `keyboard_key` does not swallow Super/Alt+Tab/Alt+F4/Print or shortcuts from `shortcuts.conf`, and the `active`/`inactive` state is sent to the client on focus changes |
| `wl_seat` v5 | pointer + keyboard, `frame`, key repeat, XKB (pl/en/de) |
| `wl_pointer.set_cursor` + `wp_cursor_shape_v1` v2 | client cursors: custom image (`set_cursor`), **including a `dmabuf` buffer** (Zed/GPUI), and named shapes (I-beam, hand, resize); XCursor theme from `SELENE_CURSOR_THEME`/`XCURSOR_THEME`/GTK with `Inherits` list expansion (`Pagan-Cursors` → `Adwaita`), fallback = built-in arrow; an oversized image (>64 px) is drawn in the scene; the cursor is visible from the first frame (starts at the center of the monitor, without waiting for mouse movement) |
| `wl_data_device_manager` v3 | clipboard and drag & drop within the session; `wl_data_offer.accept` is forwarded to the source as `wl_data_source.target` (without it XWayland/CLI do not send data), offers use the client's version, not a hardcoded v3 |
| **Wayland ↔ X11 clipboard bridge (text)** | Xwayland **does not implement** `wl_data_device`, so the compositor does the bridging (like KWin/Mutter). Wayland → X11: on `set_selection` we fetch the text from the source (pipe + `poll` in the main loop) and the XWM exposes it as `CLIPBOARD` (`TARGETS`, `UTF8_STRING`, `STRING`, `TEXT`, `text/plain*`). X11 → Wayland: the XWM detects the `CLIPBOARD` owner, fetches the text (`TARGETS` + data), and the main loop sets it as a Wayland selection; refreshing every 0.5 s catches content changes in the same window (Zed). This makes both "Chrome → Zed" and "Zed → Chrome" work |
| `zwp_primary_selection_v1` | primary selection — middle-click paste (terminals, editors, XWayland) |
| `zwp_pointer_constraints_v1` | locking the cursor in place (mouselook) and confining it to a region; `oneshot` ends on the first button press; `luna-control cursor` shows the active lock |
| `zwp_idle_inhibit_v1` | video/presentations do not dim the screen or trigger locking/sleep |
| `zwp_text_input_v3` + `zwp_input_method_v2` | IME: fcitx5/ibus, CJK composition, preedit/commit, `delete_surrounding_text`, keyboard grab and `zwp_virtual_keyboard_v1` for forwarded keys; the candidate window (`zwp_input_popup_surface_v2`) is drawn next to the text field |
| `xdg_activation_v1` | activation tokens (portals, launchers): the new window gets focus and is raised; the token is one-shot, 10 s |
| `ext_data_control_v1` | clipboard manager: history and survival of source exit; the manager's sources are translated into a common model and visible to regular clients (primary selection too) |
| `wp_viewporter` + `wp_fractional_scale_v1` | destination/source for surfaces; `preferred_scale=120` (1×) for now, ready for HiDPI |
| `xdg_wm_base` v3 | toplevel, popup, full `xdg_positioner` (anchor, gravity, flip/slide) + **clamping to the work area**; `xdg_popup.reposition`; monitor chosen by the popup anchor (two outputs). `wl_surface.enter`/`leave` sent for windows, popups and child surfaces |
| `zxdg_decoration_manager_v1` | policy: always SSD (or `LUNA_CLIENT_DECORATIONS=1`) |
| `zwlr_layer_shell_v1` v4 | panels, background, OSD; input region from alpha |
| `zwp_linux_dmabuf_v1` v3 | client GPU buffers (`ARGB/XRGB/ABGR/XBGR8888`, EGL modifiers, **NV12/NV21/YUV420/YV12**) — only with `SELENE_GPU=1`/`LUNA_GPU=1`, import in `GpuRenderer` |
| `zwlr_foreign_toplevel_manager_v1` v3 | taskbar: title, state, activation, close |
| `zwlr_screencopy_v1` v3 | screenshots and screen video for `grim`, `wf-recorder`, OBS alongside the session: `wl_shm` `Xrgb8888`/`Argb8888`, whole output or region, `copy`/`copy_with_damage` |
| **native recording** | `luna-control record [start\|stop\|toggle\|region\|output <name>] [audio]` and `Super+Shift+R`; H.264 in MKV to `$XDG_VIDEOS_DIR` / `~/Videos`, audio optionally via `pw-record`; progress visible in the REC tile of the screenshots menu |
| `ext_workspace_manager_v1` | workspaces |
| lock screen (`luna-lock`) | overlay + `keyboard_interactivity=exclusive`; one surface for all outputs |
| `xwayland_shell_v1` + XWM | X11 windows, `_NET_WM_STATE`, frames, X11 menus |
| X11 diagnostics | `luna-control x11` — screen, WM owner, window count and content of each window (`content=WxH border=N`) |
| monitor diagnostics | `luna-control outputs` — name, `WxH`, position; session tests compute coordinates from it |
| dmabuf diagnostics | `luna-control dmabuf` — whether the global is advertised and how many formats/modifiers |
| cursor diagnostics | `luna-control cursor` — current image/shape, client surface, number of `wl_pointer` and the focus slot; `SELENE_TRACE_POINTER=1` logs every pointer focus change |
| clipboard diagnostics | `luna-control clipboard` — source kind (`wayland`/`control`), MIME, number of data devices (including Xwayland) and primary selection; with `SELENE_STATS=1`, `get_data_device`/`set_selection` are logged too |
| **GPU (nested)** | `SELENE_GPU=1` → `libluna_render::gpu::GpuRenderer` (EGL surfaceless) instead of CPU; no EGL = automatic fallback, the session keeps running. Details: [`docs/gpu.md`](gpu.md) |
| X11 test | `scripts/x11-smoke.sh` (`make smoke-x11`): Xwayland + `xclock`, SSD maximization, X11 client cursor (GTK4 via Xwayland) and closing |
| X11 CSD (Firefox etc.) | move: `_NET_WM_MOVERESIZE` in `_NET_SUPPORTED` **and** self-move via `ConfigureRequest`; maximize: `_NET_WM_STATE` with action 2 and two atoms — target computed once per message |
| `xdg_surface.set_window_geometry` | visible rectangle vs buffer with CSD shadows |
| input in clients | "implicit grab" of buttons: motion and release go back to the client that received the press; `zwp_relative_pointer_v1` for games/mouselook |
| multi-monitor | work areas per output, the panel reserves space only on its own output |

## Gaps — ordered by impact on daily work

1. **`xdg_toplevel` v2+** — `wm_capabilities`, `configure_bounds`, `tiled` state;
   today we advertise v1, so clients do not get full tiling information.
2. **`buffer_scale` / `buffer_transform`** — full HiDPI (including fractional) and
   screen rotation; `wp_fractional_scale_v1` already advertises 1× scale.
3. **`ext_session_lock`** — standard session locking; today `luna-lock` uses the
   `overlay` layer. (`zwlr_screencopy_v1` is already advertised — see above.)
4. **`ext_idle_notify_v1`** — idle notification to clients (browsers, players).
5. **`wp_presentation_time`** — frame presentation timestamps (games, latency
   measurements).
6. **`zwp_xwayland_keyboard_grab_v1`** — keyboard grab for X11 applications
   (fullscreen games, virtual machines, remote desktop).
7. **`zwp_pointer_gestures_v1` / `zwp_tablet_manager_v2`** — touchpad and graphics
   tablet gestures (requires multi-touch input from the backend).
8. **`zwlr_output_management_v1`** — changing modes through third-party tools
   (today: `luna-control output-mode`).
9. **X11: XDND and `_XWAYLAND_GLOBAL_OUTPUT_SCALE` scaling** — dragging between
   X11 and Wayland and HiDPI for X11 windows.
10. **`wp_viewport.set_source` cropping** — destination already scales the buffer;
    the source crop still requires a shader/CPU crop.
11. **Multiplane YUV** — the formats are already negotiated and passed to EGL;
    the actual conversion depends on the driver (it works on Mesa, NVIDIA sometimes
    requires a YUV shader).

It would also be worth adding DnD actions for `wl_data_device` (`set_actions`/`action`);
`ext_data_control_v1` itself has no drag & drop.

The clipboard bridge handles **text** in both directions. Still to do: images
(`image/png`), HTML, files (`text/uri-list`) and primary selection
(`PRIMARY`/middle-click). It would also be worth adding a lightweight history manager
(`ext_data_control_v1`) so the clipboard survives source exit.

## Window decorations (SSD/CSD)

By default we draw our own bar (SSD) and answer `server_side` to the
`zxdg_decoration_manager_v1` negotiation. Some clients (Chromium: Chrome, Ecosia, Edge,
Brave; Electron) confirm `server_side` but **still draw their own decorations**.
We detect this by a buffer larger than `xdg_surface.set_window_geometry` by CSD
shadows (`image_offset > 0`) and by the browser's `app_id`/title, and then we **do not
add our own bar**. Without this the window had a double title, and the top strip of
our bar intercepted clicks on the ⋮ menu and the client's buttons.

`xdg_popup` popups get their first configure already on commit **without a buffer**
(with the size from `xdg_positioner`), are kept above the parent after being shown
again and — per `xdg-shell` — **never get keyboard focus**. A click in a menu
raises it only in `z` order; focus stays on the parent window. Giving focus
to a popup (previously done by `set_keyboard_focus`) caused X11/GTK/Chromium clients
to treat it as closing the menu: the menu disappeared already on `pressed`,
so `released` and item selection were lost. This affected both X11 menus (Chrome,
Thunar, terminals) and `xdg_popup`.

## X11 cursor ("X" instead of an arrow)

Symptom: in an X11 application (e.g. Zed via Xwayland) you see the letter **X**
instead of an arrow, while in native Wayland clients cursors are correct.

Cause: Xwayland uses the built-in `X_cursor` for windows that have not set their
own cursor when the system **has no `default` theme** (and `Pagan-Cursors`
is sometimes an empty wrapper with just `Inherits`). The fix is three-layered:

- `selene/src/xwm.rs` sets the main X11 window's cursor to `XC_left_ptr` from the
  `cursor` font — child windows inherit it, so it works even without an XCursor theme;
- the installer creates `<prefix>/share/icons/default/index.theme` (`Inherits=Adwaita`),
  unless the user/distribution has their own choice;
- `luna-session` picks the first theme with a **non-empty** `cursors/` and exports
  `XCURSOR_THEME`, `XCURSOR_SIZE` and `XCURSOR_PATH` (libXcursor does not look in
  `/usr/local/share/icons` by default).

## Known issues to investigate

- **Zed via XWayland can "eat" a whole core** (97% CPU, several GB of RAM) despite a
  correct UI. Suspected: a `ConfigureNotify`/expose loop in the XWM or a missing
  `_NET_WM_SYNC_REQUEST`. To be reproduced on an isolated session with Xwayland's `DISPLAY`.
- `xdg_popup.reposition` is handled (recomputes the position and sends a fresh
  configure). `grab` is implemented via regular input routing and
  closing on a click outside the menu.
- **Chrome/Ecosia bubbles drawn as `wl_subsurface`** (extensions menu, profile
  menu): the pointer now lands on the **child surface** (`wl_pointer.enter`
  with its `wl_surface` and coordinates computed from its origin), because Chromium
  hit-tests them on that surface. Previously `enter`/`motion` went only to the window,
  so the bubble got neither highlighting nor clicks (a click closed the menu as if
  "outside it"). `xdg_popup` menus (⋮, RMB, submenus) worked and still work.
  Risk: other clients' child surfaces (video/GL) also get `enter` — a
  client that does not know them ignores the event, but it is worth watching.
- **New menus under a stationary cursor** require sending `wl_pointer.enter` without
  mouse movement. The main loop does this via `seat::refresh_pointer_focus` after every
  window stack change; without it browsers did not highlight menu items until
  you moved the mouse (and the first click was sometimes treated as a click outside the menu).
