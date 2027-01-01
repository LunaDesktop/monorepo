# libLuna Architecture

> **Audit and refactoring contract:** [`docs/architecture-audit.md`](architecture-audit.md)
> describes the current dependencies, the target crate graph, the classification of
> `libluna-core` modules and the split of the text contract into `TextLayout` / `Scene` / `Renderer`.
> This document remains a description of the vision and concept mapping; where the two
> diverge, the audit is authoritative.

Project naming (analogy to GTK / GNOME / Mutter):

| Layer | GNOME equivalent | KDE equivalent | Our name |
|---|---|---|---|
| Toolkit (library) | GTK | Qt | **libLuna** |
| Environment / shell | GNOME | KDE Plasma | **Luna** |
| Wayland compositor | Mutter | KWin | **Selene** |

## 1. Layers (mapping GTK/GDK/Gsk/libadwaita concepts → libLuna)

| Role | GTK/Adw equivalent | libLuna module | Status |
|---|---|---|---|
| Primitives: geometry, color, scale, events, tokens | grunt/pango types | `libluna-core` (`primitives`/`theme`/`system`) | ✅ M0 |
| 2D drawing, buffering, clip | Gsk (+Cairo) | `libluna-render` | ✅ M0 |
| Text: shaping, metrics, rasterization | Pango | `luna-text` (harfrust) + `libluna-render` (`TextLayout`, `glyph`) | ✅ shaping + FreeType/fontdue |
| System services (accounts, printers, trusted programs, OS) | — | `libluna-services` (outside the UI facade) | ✅ M0 |
| Platform layer / windows / input | GDK | `libluna-platform` | ✅ M0 |
| Layout engine (measure/allocate) | GtkLayoutManager | `libluna-layout` (target; today `libluna-widgets::layout`) | ⏳ M2 |
| Base widgets | Gtk* | `libluna-widgets` | ⏳ M2–M3 |
| The "libadwaita" set (Card, HeaderBar, Sidebar…) | libadwaita | `libluna-adwaita` (target) | ⏳ M4–M5 |
| Event loop and application | GtkApplication / GMainLoop | `libluna-app` (target; today `libluna-platform::run`) | ⏳ M4 |

The `libluna` facade (crate `libluna/crates/libluna`) collects the UI layers into a single
entry point for applications; system services (`libluna-services`) and translations
(`luna-i18n`) are deliberately outside the facade.

## 2. Decision (made): pure Rust

We chose **pure Rust**, with no GObject/glib and no GTK/Qt. Rationale:

- **Lightweight**: no glib/gobject runtime; statically linked, small dependency set.
- **Safety**: memory management by the compiler instead of manual refcounting.
- **Modern toolchain**: `cargo` + `clippy` + `rustfmt`.
- **Integration**: the Selene compositor is a regular Wayland server, so the standard
  protocol suffices (`xdg-shell`, and `wlr-layer-shell` for panels).

Considered and rejected alternatives:

- **C + GObject + Cairo/Pango** — native for the current KartONDE and cheapest to migrate,
  but it stays in the glib world and drags in heavy GObject.
- **Rust + C ABI / GObject bridge** — gives a modern core, but adds two FFI boundaries.

## 3. Drawing and text

- **Scene graph** (`libluna-render::scene`) is backend-independent; it is built by widgets.
- **Backend contract**: `libluna_render::Renderer` (`renderer.rs`) — `resize`, `draw`,
  `draw_damage`, `data`, `encode_png`, `text_layout`; the platform holds `Box<dyn Renderer>`.
  Widgets and the scene depend solely on `TextLayout` (measurement), not on `TextEngine`.
  This lets the GPU backend work without changes to widgets (details:
  [`docs/rendering.md`](rendering.md), [`docs/architecture-audit.md`](architecture-audit.md),
  section 5).
- **Backends**: CPU (`tiny-skia`) and optional GPU (EGL/GLES2 with an R8/RGBA8 glyph atlas,
  damage and fallback to CPU). The CPU RGBA8888 buffer goes to `wl_shm`
  (conversion to BGRA/`Argb8888`).
- **Text**: shaping and bidi in `luna-text` (harfrust), measurement through `TextLayout`;
  glyph rasterization in the private module `libluna-render::glyph` (FreeType with hinting
  via `dlopen`, `fontdue` fallback). Colour emoji and ligatures/Arabic forms are
  handled via `glyph_id`.
- **Themes**: theme modules are grouped in `libluna-core::theme` with re-exports of
  historical paths; extracting `libluna-theme` was deferred until the system
  `icons`/`fonts`/`cursor`/`lock` modules are split out.

## 4. Widget model (shared by all layers)

```
Widget:
  measure(constraints) -> Size            // faza 1: ile chce
  allocate(rect)                          // faza 2: gdzie trafia
  draw(scene, theme)                      // rysowanie sceny
  handle(event) -> Handled | Propagate    // wejście
  focus/grab/hover state
```

- Layout: two-pass **measure/allocate** (like GTK/Flutter) — predictable and simple.
- Input: a single event tree, propagation from leaves upward, keyboard focus, pointer grab.

## 5. Communication with the compositor (Selene)

- Application windows: `xdg-shell` with client-side decorations (CSD) — we draw the HeaderBar ourselves.
- Panels/shell: `wlr-layer-shell` (like `karton-shell`).
- Scaling: `wp_fractional_scale_v1` + `wp_viewporter` — surfaces render at the exact output
  scale (1.25/1.5×), so text is not blurred by stretching a 1× buffer. Without these
  protocols, integer `wl_surface.set_buffer_scale` remains.
- To consider later: `xdg-decoration`,
  `foreign-toplevel-management` (taskbar integration), `idle-inhibit`.
- Buffering: start with `wl_shm` (CPU), later an optional EGL/`wl_drm` backend.

## 6. Theming

- Tokens: `spacing` (3/6/12/18/24), `radius` (6/9/12/pill), `typography`
  (title/heading/body/caption), **control metrics** (`Metrics`) and `light`/`dark` palettes + `accent`.
- "adwaita-look" layer: cards, lists, headers, buttons, switches — visually consistent
  with the mockups.
- Control geometry is no longer a constant in widgets — it comes from `Theme::metrics`, so the
  style also drives sizes (HeaderBar, Switch, Button…).
- Shared visual elements (hero cards, glow, `IconButton`, accessibility scale)
  are available in `libluna_widgets::style` — rules and application rebuild status:
  [`docs/styling.md`](styling.md).
- Optionally later: a mini CSS subset keyed by style classes; tokens take precedence.

## 7. Deliberately deferred (outside MVP)

- Accessibility: AT-SPI (over D-Bus) — essential for a real desktop, but a later phase.
- IME / `text-input-v3`, virtual keyboard.
- Clipboard: **copy and paste** work (`Frame::copy_to_clipboard`,
  `Frame::paste_from_clipboard` → `Event::Paste`, `wl_data_device`). Text fields
  use this through `libluna-widgets::clipboard_command` (Ctrl+C/X/V),
  and the application sends text to `Frame` and routes `Event::Paste` to the active field
  (terminal, demo, Settings, Files). Drag & drop — later.
- Animations and easing, GPU backend.
- API stability and versioning rules: [`docs/api-stability.md`](api-stability.md).
- Tests (unit, integration, smoke session): [`docs/testing.md`](testing.md).
