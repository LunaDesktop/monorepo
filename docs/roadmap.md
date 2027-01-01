# libLuna Roadmap

The milestones are ordered so that **every next stage can be run and seen**,
and in the end reproduces the real Luna environment applications from the mockups.

## M0 — Foundation (skeleton + first window) — ✅ DONE
- Workspace structure (cargo), build, `clippy`, `rustfmt`, tests.
- `libluna-core`: geometry (`Point/Size/Rect/Insets`), color, screen scale, event types,
  style tokens (spacing/radius/typography/light+dark palette).
- `libluna-render`: scene graph + CPU backend (`tiny-skia`), text (`fontdue`), clip, lines.
- `libluna-platform`: Wayland connection, `xdg-shell` (CSD), `wl_shm` buffer, `calloop`,
  input (`seat`, `xkbcommon`), resize/scale, window close.
- **Result:** a window with a HeaderBar (title + `[—] [□] [✕]` + "burger"), drawn with CSD, and a
  Settings mockup scene. Offline render to PNG in both themes: `docs/images/settings-*.png`.
- To verify live: run on the Selene compositor (`cargo run --manifest-path apps/luna-demo/Cargo.toml`).

## M0.5 — Multilingual support and appearance — ✅ DONE
- `libluna-i18n`: a clean, instance-based translation engine without gettext (key = English string)
  and without global state — an application creates its own `Translations`.
- `luna-i18n`: Luna's policy and the global runtime — **each language in a separate file**
  `i18n/<code>.lang` (pl/en/de built in via `include_str!`) plus runtime loading
  from `~/.config/luna/i18n`, `~/.local/share/luna/i18n`, `/usr/share/luna/i18n`; detection
  from `LANG`/`LC_*`, global switching, `languages()`/`language_name()`, the `t!` macro.
- `libluna-core`: `ThemePreference` (Auto/Light/Dark), `Accent` (9 colors), `ThemeSettings`
  with theme resolution and saving to `~/.config/luna/theme.conf`.
- `libluna-platform`: input events (pointer, keyboard, scroll) forwarded to `Frame`;
  theme control from the application (`set_preference`/`set_accent`) with immediate redraw.
- `luna-demo`: an interactive appearance panel (mode segments, accent palette, language picker),
  hiding the **bottom bar** and the **sidebar** and dragging its edge (drag, 150–460 px);
  `l`/`a`/`g`/`b`/`s` shortcuts; screenshots in several languages/themes in `docs/images/`.

## M1 — Render
- Scene graph: rectangles, rounded rectangles, clipping (clip), shadow, SVG images/icons.
- `libluna-text`: shaping/layout (Pango or cosmic-text), font fallback, ellipsis.
- `damage`/partial refresh.
- ✅ **GPU probe** (`examples/gpu_probe`): EGL surfaceless + GLES2, ~36× faster
  compositing of 30 windows at 1080p than the CPU; plan and measurements in [`docs/gpu.md`](gpu.md).
- ✅ **`GpuRenderer`** behind `Renderer` (`LUNA_GPU=1`, `SELENE_GPU=1`, CPU fallback):
  the GPU composites images/rectangles/rounded corners/clip, text and vectors go through small
  CPU layers in the same `z` order. Desktop scene 12.6 → **1.6 ms** (with readback).

## M2.5 — Widgets (start) — ⏳ IN PROGRESS
- `libluna-widgets`: reusable widgets in an immediate model — `ViewSwitcher`, `NavList`,
  `Menu` (`☰` popover), `Button` (variants + chevron), `Switch`, `Slider`, `DropDown`
  (expanded via `Menu`), `HeaderBar` (title bar with window controls), `TabBar`/`TabView`
  (tabs: bar + page model), `BottomSheet` (bottom modal panel), `Pager` (page carousel),
  `PathBar` (breadcrumbs), `Entry` (text field) and `SearchEntry` (search built on it),
  `ItemView` (files/directories: grid
  or list) and `ScrollView` (scrolling), plus `Stepper`, `CheckButton` and `RadioGroup`
  (stepper, checkbox, single choice); additionally `Card` and `ActionRow` (settings cards and
  rows), `Toast` (overlay notification with an action), `StatusPage` (status screen: icon,
  title, description, action — e.g. an "empty state" for a list), `Spinner` (busy indicator), `Tooltip`
  (hint bubble) and `Banner` (message bar with actions); a shared `PaintCtx`; hit-test
  tests without a window.
- **libadwaita gallery covered**: `Avatar`, `ShortcutLabel`, `ToggleGroup`, `SplitButton`, `Bin`;
  `Row` (switch/combo/expander/entry/password/spin/slider/button/nav) + `PreferencesGroup`/
  `PreferencesPage`; `Dialog` + `AlertDialog`/`AboutDialog`/`ShortcutsDialog`/`PreferencesDialog`;
  `NavigationView`/`NavigationSplitView`/`OverlaySplitView`/`Sidebar` (`Carousel` = `Pager`);
  `ToolbarView`, `WindowTitle`, `Clamp`, `WrapBox`, `BreakpointBin`, `ButtonContent`.
- **GTK4 gallery covered in batches** (batches of 5–10): presentation `Label`, `Separator`,
  `ProgressBar`, `LevelBar`, `Frame`, `Revealer`, `Overlay`, `AspectFrame`; buttons
  `ToggleButton`, `LinkButton`, `ColorButton`; special fields `PasswordEntry` (masking +
  "eye") and `EditableLabel`; containers `CenterBox`, `Grid`, `Fixed`, `Paned`, `Stack`,
  `ActionBar`, `PopoverMenuBar`; then `MenuButton`, `SearchBar`, `Expander`, `Statusbar`,
  `Calendar`, `Image`, `TextView`, `Popover`, `ColumnView`, `Assistant`, `Scrollbar`/
  `Adjustment`, `ColorChooser`, `FlowBox`, `SpinButton`, `EmojiChooser`, `NavigationRail`,
  `Viewport`, `WindowHandle`; GTK4 aliases `ScrolledWindow` = `ScrollView`,
  `StackSwitcher` = `ViewSwitcher`, `Notebook` = `TabView`, `ListBox` = `NavList`.
  GTK4 counterparts have been added: `InfoBar` (4 kinds + close), `Picture` (`ContentFit`:
  contain/cover/fill/fit-width/fit-height) and `MediaControls` (play/pause + progress bar +
  times); preview: `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin new-widgets` → `docs/images/new-widgets.png`.
- **Symbolic icon pack** (`libluna-widgets::icon`): `IconName` + `paint_icon`,
  48 icons drawn as vectors in our style — **pastel** by default
  (Menu/Search/Files/Settings/Terminal/Music/Star/Clock/Store/Edit/Wifi/Volume/Battery/
  Power/Grid/List/Carousel/…/Moon/Pin). The set is **enumerable** (`IconName::ALL` +
  `IconName::name()`), and the whole pack has a preview gallery:
  `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin icons` → `docs/images/icons.png` (light and dark theme).
  The style is described in [`docs/icons.md`](icons.md): shapes and palette per family, the
  `Monochrome` mode and external sets.
  The renderer gained primitives: `fill_circle`, `stroke_circle`, `stroke_polyline`, `fill_polygon`
  (with rounded ends). Icons are used in the panel, launcher, and in Luna's OSD and notifications
  (instead of font glyphs).
  Container metric tokens: `Theme::metrics.container`. Animations: `libluna-core` `motion`
  (`Easing`, `lerp`, `Animation`), used in `Stack` (`StackTransition` transitions), `Revealer`,
  `Toast`, `BottomSheet` and `Pager` (driven by `advance(dt, …)`).
- **Text editing**: `Entry`/`SearchEntry`/`PasswordEntry`/`TextView` have **selection**
  (`set_selection`, `select_all`, range, Shift+arrows/Ctrl+A) and clipboard operations
  (`copy`/`cut`/`paste`); `TextInput` was extended with selection methods.
- **`CodeView`** (code editor): colored spans (`Span`/`TokenKind`), a gutter
  with line numbers, the current line, scrolling on both axes, cursor hit-testing
  and mouse selection. The token palette is part of the theme (`Theme::syntax`,
  overridable with `syntax.*` keys); the first consumer is `apps/luna-editor`,
  which combines multiple files into tabs (`TabBar`), has a built-in file manager
  and a project panel with a preview.
- `libluna-platform`: real window actions from `Frame` (`close`/`minimize`/`toggle_maximize`).
  **Animation frames**: `Frame::delta_time()` + `Frame::request_frame()` (a smooth ~60 Hz while an
  animation is running; without it the window only refreshes on events).
- The demo uses widgets instead of manual drawing (sidebar, theme/view selection, `☰` menu,
  the "Options" button, switches, slider, language picker, title bar, `TabBar`/`TabView` tabs).
  A notification (`Toast`) in the demo animates (slide in + fade), a tab change
  is an animated transition (`Stack` slide), and the bottom panel slides up and the carousel "snaps".
- **Widget gallery** headless: `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin gallery` → `docs/images/gallery.png`
  (a widget list with search on the left; a working example and toggleable code on the right,
  with a "Copy" button to the system clipboard).
- **System clipboard**: `Frame::copy_to_clipboard()` in `libluna-platform` creates
  a `wl_data_source` (`text/plain;charset=utf-8`) and sets the selection via `wl_data_device`;
  `Frame::paste_from_clipboard()` reads the clipboard in the background (4 MiB and time limit) and returns
  text as `Event::Paste`. It works under Selene without external tools (`wl-copy`).
  (containers, table, calendar, choosers, step wizard, status bar from parts 5–12).
- Themes: variant (light/dark/auto) + accent, with persistence. **Component metrics**: control sizes
  and paddings moved out of widgets into tokens (`Theme::metrics`), so the style also controls
  geometry (README, "Custom look").
- Layout: a **retained `measure`/`allocate` tree** (`libluna-widgets::layout`) — `Node`
  (`VBox`/`HBox`, `Padding`, `Expanded`, `Center`, `Spacer`, `Label`, `Fixed`), `Constraints`,
  `Layout::fit`; an example of a card built from the tree (`bin/layout.rs` → `docs/images/layout.png`).
- **Styles installed from files**: `libluna-core::theme_file` (`ThemePatch`, dotted keys,
  `available_themes()`, overlaying onto the base), persistent style choice in `ThemeSettings` (`theme.conf`),
  examples `examples/luna/themes/*.theme`, preview via `render/layout --theme`.
- Style selection in the UI: `☰` menu → "Style" (list of `available_themes()`, "Default" + file-based styles),
  applied live and saved in `theme.conf`; `LUNA_THEMES_DIR` for dev/testing.
- Theme preview (headless): `bin/styles` renders the real interface in several styles and assembles
  a montage (`docs/images/styles.png`) — the counterpart of a "preview window".
- `TabBar`: scrolling when overflowing (scroll + chevron buttons at the edges, selection
  always visible).
- `luna-demo` uses the layout tree: cards and their rows are computed by `measure`/`allocate`.
- Next: **a live preview window inside the application**, states (disabled/focus/focus ring),
  `Separator`/`Spacer` as widgets, further milestones (M1 render, M3 lists).

## M2 — Layout + base widgets
- Two-pass measure/allocate engine — ✅ **partially** (engine + containers `VBox`/`HBox`,
  `Padding`, `Expanded`, `Center`, `Spacer`, `Label`; todo: demo migration and API rounding).
- `Box` (h/v), `Label`, `Icon`, `Button`, `Separator`, `Spacer`.
- States: hover/pressed/disabled/focus + keyboard focus ring.

## M3 — Controls and lists
- `Switch`, `Slider`, `CheckButton`, `RadioButton`, `Entry`, `DropDown`, `Stepper`.
- `ScrollView`, `ListView`, `GridView` (tile grid) with selection and activation.
- `Sidebar` (sections + rows with icons, expandable groups).

## M4 — Window "chrome"
- `Window`, `HeaderBar` (start/center/end slots), `WindowControls` (`— □ ✕`).
- `MenuButton` + `Popover` ("burger" menu: items, separators, shortcuts, submenus).
- `TabBar` / `ViewSwitcher` (segmented: List | Grid).
- `PathBar` (breadcrumbs with `>` and `▾`), `SearchBar`/`SearchEntry`.
- Bottom bar / status bar.

## M5 — The "adwaita" set
- `Card` (section header + rows), `ActionRow` (title/subtitle + suffix).
- `PreferencesGroup`, `Banner`, `Toast`, `StatusPage`.
- `Spinner`, `Tooltip`, themed symbolic icons.

## M6 — Reproducing the mockups (the goal!)
- **Luna Settings** — sidebar (Overview/Advanced), cards with `Switch`/`DropDown`/
  `Slider`, action bar, status bar.
- **Luna Files** — HeaderBar with `PathBar` + search + view switcher + window
  controls, sidebar (Places/Devices/Network), grid view, options/sorting popover,
  bottom bar with free space.
- **Luna Terminal** — ✅ a VT100/xterm emulator on libLuna (`apps/luna-terminal`): PTY
  (`posix_openpt` + `fork`/`exec`), 2000-line scrollback, 16/256/truecolor colors,
  alternate mode (`vim`/`less`/`htop`), application cursors and an xterm-256color key map.

## M7 — Migration from GTK4
- First `karton-settings` (smaller, `window.c` ~590 lines + pages) — page by page.
- Then `karton-files` (`window.c` ~5100 lines) — in stages.
- Optionally unify `karton-shell` on libLuna (today it uses cairo/pango directly).

## M8 — Selene compositor + Luna environment (`de/`)
- **Selene** (`selene`) — a Wayland compositor in pure Rust, **without smithay**: its own layer
  on `wayland-server` (core + xdg-shell) and a direct `poll` loop over the socket and the backend.
  ✅ M-K0: globals `wl_compositor`, `wl_shm`, `xdg_wm_base`, `wl_seat`; surface lifecycle
  + frame callbacks, `xdg_surface.configure`, i18n, release profile with LTO.
  ✅ M-K1: **nested output** (`libluna-platform`) + compositing of client windows (`wl_shm` →
  pixels → `libluna-render`); a new `Scene::image`/`ImageData` primitive in the renderer.
  ✅ M-K2: **input** — `wl_output`, `wl_seat` with pointer and keyboard (`wl_pointer`,
  `wl_keyboard` with an XKB map and modifier synthesis), an input bus with wakeup,
  and **floating windows** (focus, raise, dragging).
  ✅ M-K3: **server-side decorations** (title bar, minimize/maximize/
  close buttons, resize handle) + window operations (dragging, `xdg_toplevel.configure`/
  `close`, **resizing from all edges and corners**, **maximize**, **fullscreen**,
  `xdg-decoration` with the `server_side` mode; shortcuts `Super+M`/`Super+F`/`Super+↑`/
  `Super+↓`/`Super+Tab`).
  ✅ M-K4: **`xdg_popup`** (menus/context menus anchored to a positioner and closing on outside clicks)
  and **`wlr-layer-shell`** (panels/docks: anchors, margins, exclusive zone, layers,
  monitor selection) — the foundation of the Luna desktop.
  ✅ M-K5: **multiple monitors** — an `OutputInfo` model with position, a `wl_output` global per monitor,
  portable **DRM/KMS detection** (`selene/src/drm.rs`, ioctl `GETRESOURCES`/`GETCONNECTOR`)
  with a fallback to nested output; windows maximize on their own monitor.
  ✅ M-K6: **clipboard** (`wl_data_device_manager`: `data_source`/`data_offer`/`selection`,
  copy/paste between clients) and **keyboard layouts** from the environment
  (`LUNA_KEYBOARD_LAYOUT`/`LUNA_KEYBOARD_VARIANT`) and `wl_keyboard.repeat_info`.
  ✅ M-K7: **drag & drop** (`start_drag`, `enter`/`motion`/`leave`/`drop`, `dnd_finished`)
  and **real DRM/KMS output** (`SELENE_BACKEND=drm`, optional): master, dumb buffer,
  `ADDFB2`, `SETCRTC`, double buffering and **page-flip**; a safe fallback to nested
  when another session holds the master.
  ✅ M-K8: **evdev input** (`SELENE_INPUT=evdev`): our own reading of `/dev/input/event*`
  (relative pointer with a virtual cursor, buttons, wheel, keyboard) — native input
  for DRM mode. Requires the `input` group/root.
  ✅ **X11 (XWayland + XWM)**: `xwayland_shell_v1`, EWMH, SSD, CSD, X11 menus, and also
  **diagnostics** `luna-control x11` and the end-to-end test `scripts/x11-smoke.sh`
  (`make smoke-x11`). The X11 window model uses the **content** (without `border_width`), so
  maximizing gives exactly the monitor width.
  ✅ **GPU + dmabuf**: `GpuRenderer` (`LUNA_GPU`/`SELENE_GPU`), `zwp_linux_dmabuf_v1`
  v3 with modifiers and `EGLImage` import, `luna-control dmabuf`. Details
  and measurements: [`docs/gpu.md`](gpu.md).
  ✅ Optimizations: an `mmap` cache of the `wl_shm` pool and zero-copy in the renderer (`PixmapRef::from_bytes`).
  Running: `cargo run --manifest-path selene/Cargo.toml` (details: `de/README.md`).
- Next: GLES/acceleration, monitor hotplug (`zwlr_output_manager`), `libinput` (gestures),
  primary selection, IME (`text-input`).
- **Luna** (`luna`) — the environment shell on `libluna-widgets`. ✅ start: the **top panel**
  (just a **burger** — no label, which opens the launcher; window title, clock/date,
  toggles, workspaces, user) and the **launcher** in three views
  (**List / Grid / Carousel** with a segmented switcher); headless render to
  `docs/images/luna-panel-idle.png`, `docs/images/luna-launcher-{list,grid,carousel}.png`
  and `docs/images/luna-popup-*.png` (`cargo run --manifest-path luna/Cargo.toml --bin luna-panel`).
  Data (`PanelState`, `App`, `Launcher`) is separated from drawing (`PaintCtx`) — the same code for
  previews and the live session. ✅ **Real applications**: `apps.rs` scans `.desktop` files
  (XDG), parses `[Desktop Entry]` with localized names and `NoDisplay`/`Hidden` filtering;
  clicking an item runs the command. List preview: `cargo run --manifest-path luna/Cargo.toml --bin luna-apps`.
  ✅ **Scrolling** of the list/grid (scroll + content clip). ✅ **Keyboard navigation**:
  arrows (list ±1, grid columns/rows, carousel cards), `Enter` launches the selected
  item, `Esc` closes; the selection automatically scrolls into view
  (`Launcher::navigate` + `ensure_selection_visible`).
  ✅ **Pinned and recently used**: right-clicking an application opens a context menu
  (open, add/remove from favorites, open as administrator via polkit,
  copy the launch command, uninstall → Store on the package). The
  "Add to favorites" action pins the item to the top of the list, further pinned items go
  in the order they were added, followed by the "recently used" list (8 items, no
  duplicates). The state survives logout in `~/.config/luna/launcher.conf`
  (`luna::launcher_conf`, keys = `.desktop` file names); removing an application
  from the system does not break the configuration — the entry simply disappears from the list. The order is
  part of the contract: indices in drawing, hit-testing and keyboard navigation
  are computed by a single `Launcher::filter_apps`. ✅ **Refresh after install**: the shell
  compares a cheap stamp of the `applications/` directories (`apps::stamp`) and rebuilds the
  list when a new `.desktop` file appears — without a restart and without losing position.
  ✅ **`luna-shell`** (bin) launches the panel as a real **layer
  surface** (`wlr-layer-shell` on the client side in `libluna-platform`); without a compositor
  it exits with a clear `NoCompositor`. ✅ **OSD** (`osd.rs`) and **notifications** (`notifications.rs`)
  — shown below the panel on the "chrome" surface; both use the icon pack
  (`IconName`) instead of text glyphs. ✅ **D-Bus service**
  `org.freedesktop.Notifications` (`dbus_notifications.rs`): actions, `replaces_id`,
  `CloseNotification`, persistent notifications (`expire_timeout = 0`) and correct
  `NotificationClosed`/`ActionInvoked`, plus a
  **notification center** at the clock (history, "Clear", entries in
  "do not disturb" mode) and a **taskbar context menu** (hide/show, close,
  move to workspace). A dot at the clock indicates notification history.
  ✅ **Lock screen** `luna-lock`: a `wlr-layer-shell` overlay with an exclusive keyboard,
  shared across all monitors; password via PAM (`unix_chkpwd`, with `pam_faillock`).
  Restart/shutdown
  in the session menu go through `systemctl` (the previous `loginctl reboot`/`poweroff`
  do not exist and therefore did nothing).
- **Luna Settings** (`apps/luna-settings`) — the environment and system settings hub
  (appearance, language, sound, displays, power, notifications, system information):
  the first version works; plan and scope in **[`docs/settings.md`](settings.md)**.
- **Luna Time** (`apps/luna-clock`) — clock, timer, stopwatch, time zones
  and a calendar with events, offline holidays and automatic theme;
  the panel reads the same events file and opens the application on the selected day.
  After the application is closed, a running timer/stopwatch goes to a **widget below the panel**
  (`active.conf` + `luna::clock_widget`), which is the first step toward a widget system.
  Details and privacy rules: **[`docs/clock.md`](clock.md)**.
- **Luna Calculator** (`apps/luna-calculator`) — a standard and scientific calculator
  with a local expression parser, `DEG`/`RAD` modes, a result preview and keyboard
  support. Details: **[`docs/calculator.md`](calculator.md)**.

## Later (beyond MVP)
- **Icon packs** (next step together with the settings hub): an `icons.toml` manifest
  (`id`, `name`, `version`, `license`, mapping of symbolic names → SVG/PNG files),
  installation by unpacking into `~/.local/share/luna/icons/<id>/` (without executing
  code; size limits and path validation), SVG rasterization **at install time** into
  a PNG cache (so the session does not pull in an SVG parser), choosing the active pack and a preview
  in settings, plus a fallback to the built-in `IconName`.
- AT-SPI accessibility, IME, drag & drop, animations, GPU backend, mini-CSS for themes.
- Renderer: ✅ **clip covers text** (`DrawCommand::Text` respects `ClipRect`) — fixed,
  `ScrollView` and other scrolled views clip strings too.

## Widget inventory (from mockups → target module)

| Widget | Module | Mockup |
|---|---|---|
| Window + CSD HeaderBar | `libluna-adwaita` | both |
| WindowControls `— □ ✕` | `libluna-adwaita` | both |
| MenuButton + Popover (burger) | `libluna-widgets` | both |
| TabBar / ViewSwitcher | `libluna-widgets` | Settings, Files |
| BottomSheet | `libluna-widgets` | Settings, Files |
| Pager (page carousel) | `libluna-widgets` | (browser, onboarding) |
| Sidebar (sections, rows) | `libluna-adwaita` | both |
| PathBar (breadcrumbs) | `libluna-widgets` | Files |
| Entry (text field) | `libluna-widgets` | Settings, Files |
| SearchEntry / SearchBar | `libluna-widgets` | Files |
| GridView / ListView | `libluna-widgets` (`ItemView`) | Files |
| ScrollView | `libluna-widgets` | both |
| Card + ActionRow | `libluna-widgets` | Settings |
| Switch | `libluna-widgets` | Settings |
| Slider (+ % label) | `libluna-widgets` | Settings |
| DropDown | `libluna-widgets` | Settings |
| Button (pill/suggested/flat) | `libluna-widgets` | Settings |
| Stepper / Check / Radio | `libluna-widgets` | Files (popover) |
| Toast | `libluna-widgets` | Settings, Files |
| Avatar / ShortcutLabel | `libluna-widgets` | Settings |
| ToggleGroup / SplitButton | `libluna-widgets` | Settings, Files |
| Row (switch/combo/expander/entry/spin/button) | `libluna-widgets` | Settings, Files |
| PreferencesGroup / PreferencesPage | `libluna-widgets` | Settings |
| Dialog / AlertDialog / AboutDialog / ShortcutsDialog / PreferencesDialog | `libluna-widgets` | both |
| NavigationView / NavigationSplitView / OverlaySplitView / Sidebar | `libluna-widgets` | Files |
| ToolbarView / WindowTitle / Clamp / WrapBox / BreakpointBin / Bin | `libluna-widgets` | both |
| Banner | `libluna-widgets` | Files, Settings |
| Spinner / Tooltip | `libluna-widgets` | both |
| StatusBar / bottom info | `libluna-widgets` | both |
| StatusPage (empty state) | `libluna-widgets` | Files |

## Security and privacy (`luna-security`)

✅ **Monitor and permission guard**: the daemon detects microphone/camera use
(PipeWire + `/proc/<pid>/fd`) and public network connections, shows icons
in the panel and asks for consent with a modal in the shell; decisions are saved in
`~/.config/luna/security.conf`.
✅ **Enforcement ("Mjolnir")**: `deny` cuts off the network (cgroup v2 + `nftables`),
destroys and mutes PipeWire streams, and direct device access ends with
`SIGKILL`; an optional `freeze_on_ask` pauses the process while the request is pending.
✅ **System switch**: `/etc/luna/security.enabled`, a switch in
**Settings → Privacy & security** (administrator password) and
`luna-security set-enabled on|off`.
✅ **Luna Tasks → Privacy**: a preview of `luna-security` activity and decisions
in the task manager (`Ctrl+P`).
CLI: `luna-security status/pending/allow/deny/reset/log/scan/watch/set-enabled`.
Details: [`docs/security.md`](security.md).

## Compositor (Selene)

The Wayland protocol status (what works, what is missing and in what order we add it)
is described in **[`docs/compositor.md`](compositor.md)**.

## "Ready" criterion (Definition of Done for the MVP)
Reproducing **both mockups** (Settings and Files) entirely on libLuna, without GTK4, with light and
dark themes, runnable on the Selene compositor, at a reasonable binary size
and memory usage compared to the GTK4 counterparts.
