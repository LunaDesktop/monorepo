# libLuna API Stability

libLuna is currently at version **0.0.x**. This means that minor versions may still
change the API — but not arbitrarily: this document describes what is treated as a
**contract**, what is **experimental**, and how we plan to reach 1.0.

## 1. Public surface

### Stable (treated as a contract)

| Area | Entry point | Guarantee |
|---|---|---|
| Toolkit facade | `libluna::prelude::*`, `libluna::{core, render, platform, widgets}` | re-exports of the layers (no i18n — the application picks its own translation stack) |
| Application and window | `libluna_platform::{run, AppConfig, Frame, LayerConfig}` | event loop, window actions, layers |
| Scene | `libluna_render::{Scene, DrawCommand, TextRun, ImageData}` + `Scene::same_as` | backend-independent; command comparison for skipping `draw` |
| Damage | `libluna_render::{diff_bounds, DamageRect}` | light damage (identical frames, change rectangle) |
| Backend | `libluna_render::{Renderer, SoftwareRenderer}` | `Box<dyn Renderer>` in the platform; `Renderer::text_layout()` returns `&dyn TextLayout`, and the glyph rasterizer is internal (`glyph.rs`) |
| Text | `libluna_text` (shaping/layout) + `libluna_render::{TextLayout, TextEngine}` | `TextLayout` is the measure/layout contract for widgets, scene and platform; `TextEngine` remains a public test helper, and `SoftwareRenderer::text_engine()` is deprecated (`#[deprecated]`) |
| Theme | `libluna_core::{Theme, ThemeSettings, Accent, ThemePreference}` | tokens and theme resolution |
| Events | `libluna_core::{Event, KeyEvent, PointerEvent, ScrollEvent, Modifiers, ButtonState}` | input model |
| Base widgets | `Button`, `Entry`, `Switch`, `Slider`, `HeaderBar`, `NavList`, `ViewSwitcher`, `Menu`, `TabBar`, `ScrollView`, `ItemView`, `Toast`, `Card`, `ActionRow`, `StatusPage`, `Spinner`, `Tooltip`, `Banner`… | construction, `paint`, hit-testing |
| Clipboard | `libluna_widgets::clipboard_command`, `TextClipboardCommand`, `TextInput::{copy, cut, paste}` | Ctrl+C/X/V recognition and field operations |
| Icons | `IconName`, `icon::paint_icon`, `paint_icon_themed` | named set + monochrome mode |
| Application i18n | `luna-i18n`: `LunaI18n` (application instance), `from_config_with`/`BUNDLED_SOURCES`, optional `tr`/`set_locale`/`t!` shim behind the `legacy-global` feature; `libluna-i18n`: `Language`, `Locale`, `Catalog`, `Translations`, `I18n` | key = English text; engine without global state; shared strings in `luna-i18n`, package-specific strings in `<package>/i18n/*.lang` and the `i18n` module; the application owns its own instance |
| System services | `libluna_services::{accounts, os, printers, trusted}` + pure types `libluna_core::{accounts, printers}` | system operations outside the UI facade; depends only on `libluna-core`, zero UI/render/platform/i18n |

Changes in these areas require:
1. an entry in `docs/` (what and why),
2. a test (unit or in `session-smoke.sh`),
3. at least one release with a deprecation, if one can reasonably be added.

### Experimental (may change without deprecation)

- the retained layout tree `libluna_widgets::layout` (`Node`, `Constraints`,
  `Layout::fit`) — eventually a separate `libluna-layout` layer,
- individual "rich" gallery widgets (`TextView`, `ColumnView`, `Assistant`,
  `EmojiChooser`, `ColorChooser`, `FlowBox`, `MediaControls`…),
- `libluna_render::gpu::GpuRenderer` and GPU backend details (`dmabuf`,
  `export_dmabuf`, `GpuStats`, `gl`/EGL) — only `Renderer` is frozen,
- `libluna_render::svg` (`scene_to_svg`, `decode_svg`) and `wallpaper`,
- `libluna_render::shaped` (`ShapedText`) and the other shaping helper functions,
- internal APIs of the `luna-*` applications (panel, notifications, system),
- details of `libluna_platform` beyond `run`/`Frame`/`AppConfig`.

### Internal (no guarantees)

- fields of application structs (`Demo`, `SettingsApp`, `App` in Files),
- `luna::*` modules used by the shell,
- Wayland protocols handled by Selene — see `docs/compositor.md`,
- the layout of `~/.config/luna/*` files (beyond what is described in `docs/`).

## 2. Dependency rules

```text
libluna-core ──► libluna-services
      │
      ├──► libluna-render ──► libluna-widgets ──► libluna (fasada)
      │          │
      │          └──► libluna-platform
      └───────────┴──► libluna-widgets (tylko kontrakt sceny/tekstu)

aplikacje ──► luna-i18n ──► libluna-i18n (silnik, zero zależności)
```

- `libluna-core` has zero dependencies; it contains `primitives`, `theme` and `system` with
  re-exports of historical paths.
- `libluna-services` depends solely on `libluna-core` (pure types/parsers) and is not
  re-exported by the UI facade.

- **Widgets do not know the platform** (`libluna-platform` is not a dependency of
  `libluna-widgets`). That is why the clipboard is recognized in widgets but
  performed by the application/`Frame`.
- **The platform does not know i18n** — language changes are handled by the application
  (e.g. through a generic `AppConfig::poll` with a closure calling
  `LunaI18n::poll_config` on a shared instance, or the `refresh_from_config` shim).
- **Applications use the facade** (`libluna::prelude`) or the full layer
  names — they do not copy platform code.
- **The GPU backend** enters only behind `libluna_render::Renderer`; widgets must not
  depend on EGL/wgpu. Eventually widgets see only `Scene` and `TextLayout`
  (see [`docs/architecture-audit.md`](architecture-audit.md)).

## 3. Versioning

- `0.x.y`: `x` = API changes (may be breaking, but documented in `docs/`),
  `y` = backwards-compatible fixes and additions.
- Migrating the system operations `accounts`/`os`/`printers`/`trusted` to
  `libluna-services` is a deliberate 0.x change: pure types and parsers stay in
  `libluna-core`, while calls that perform I/O import `libluna_services`.
- `1.0`: we freeze the **Stable** table above. From that point on semver applies:
  removal/signature change = major, addition = minor.
- Internal crates (`selene`, `luna`, `luna-greeter`, applications) have their own
  versions; they do not need to be synchronized with libLuna.
- Each workspace has its own `Cargo.lock`; `scripts/workspaces.sh lock` refreshes
  them after a version change.

## 4. How to check what is public

- `cargo doc --manifest-path libluna/Cargo.toml --no-deps` (requires `rustdoc`),
- `docs/` — description of the layers and decisions,
- `libluna/crates/libluna/src/lib.rs` — the actual facade and `prelude`,
- `libluna/crates/*/src/lib.rs` — re-exports (`pub use`).

Before 1.0 we do not maintain a separate "API diff" file; instead, every PR that
changes the **Stable** table updates this document.

## 5. Runtime requirements

### System and graphics

- **Linux with Wayland** (`wl_compositor` v4+ protocol) — libLuna has no X11 backend.
- Required client globals: `wl_compositor`, `wl_shm`, `wl_seat`, `xdg_wm_base`
  (for windows) or `zwlr_layer_shell_v1` (for panels/overlays).
- Optional: `wp_fractional_scale_v1` + `wp_viewporter` (sharp image at 1.25×/1.5×;
  without them, integer scaling remains), `wl_data_device_manager` (clipboard),
  `zwp_primary_selection_v1` (PRIMARY, middle button).
- CPU renderer (`SoftwareRenderer`): `tiny-skia`, no GPU requirements.
- Optional GPU renderer (`GpuRenderer`): `libEGL.so.1` (or `libEGL.so`),
  `libGLESv2.so.2` (or `libGLESv2.so`), surfaceless EGL context (GLES2);
  no EGL/context = automatic CPU fallback. `dmabuf` additionally requires
  `EGL_EXT_image_dma_buf_import` and `GL_OES_EGL_image`; missing = `wl_shm` remains.

### Fonts and data

- System TrueType/OpenType fonts (`.ttf`/`.otf`/`.ttc`) + optional `fontconfig`
  (family list in Settings); the choice is saved in `$XDG_CONFIG_HOME/luna/font.conf`.
- Directories `$XDG_CONFIG_HOME/luna/` and `$XDG_RUNTIME_DIR` (including the Selene
  `luna-control` socket for window minimization); a missing `$XDG_RUNTIME_DIR` does not
  block the client except for actions requiring the compositor.
- Themes in Settings: three entries — **Default** (built-in), **Pastel**
  (`pastel.theme`) and **Aurora** (`aurora.theme`), installed to
  `share/luna/themes/`; each works in light and dark mode (`[light]`/`[dark]`
  in the theme file, selected by "Theme mode"); a missing file = the default theme
  from `ThemeSettings`.
- Optional tools invoked asynchronously: `gsettings`, `kwriteconfig6/5`
  (cursor propagation), `xdg-open`/`gio` (shell applications only).

### Threads and event loop

- `run(config, render)` must be called on the main thread; the drawing closure,
  `on_poll` and `WakeHandle` are invoked from the event loop thread.
- Clipboard, DnD and file reads run on helper threads; the drawing closure
  (`Frame`) must not block, because that stalls the whole loop.
- The platform is single-threaded; `WakeHandle::wake()` is safe from other threads.

## 6. Foundations of stable ABI

- **Rust has no stable ABI**: libLuna is distributed as source crates and linked
  at the Cargo/Rust level (compiled with the same toolchain).
  We do not offer a stable C ABI or `cdylib` in 0.1.0; a possible thin C bridge
  would have to be a separate, frozen API.
- The stability contract is based on **semver** (see §3) and the **MSRV** declared
  in `libluna/Cargo.toml` (`rust-version = "1.80"`). Raising the MSRV is a change
  described in the changelog.
- The public surface consists solely of re-exports from `libluna/crates/*/src/lib.rs`
  and `pub` modules; fields of structs outside the **Stable** table are not guaranteed.
- Changes to `Renderer` and `TextLayout` break the contract for backends/widgets —
  version 0.1.x may still refine them, but they require a changelog entry.
- Cargo features do not toggle the toolkit's public API; the only compatibility feature
  is `legacy-global` in `luna-i18n` (disabled by default).
  Optional dependencies (`libEGL`/`libGLESv2`) are loaded dynamically at runtime,
  not at link time.
- Each crate has its own `Cargo.lock` (independent workspaces); `scripts/check-deps.py`
  guards the dependency direction between layers (see §2).

## 7. Widget usage example

Widgets are immediate-mode (`paint` + hit-testing), so they work without Wayland
in tests and in the drawing closure:

```rust
use libluna::prelude::*;
use libluna::widgets::{Button, PaintCtx};

fn draw_button(frame: &mut Frame<'_>, button: &Button, rect: Rect) -> bool {
    let mut ctx = PaintCtx::new(&mut *frame.scene, &frame.theme, frame.text);
    button.paint(&mut ctx, rect);
    frame.events.iter().any(|event| match event {
        Event::PointerButton(pe) if pe.state == ButtonState::Released => {
            button.click_at(rect, pe.position)
        }
        _ => false,
    })
}
```

Full widget gallery: `apps/luna-demo` (`cargo run -p luna-demo`) and the module
documentation in `libluna/crates/libluna-widgets/src/`.

## 8. Definition of Done for 1.0 (API)

1. The **Stable** table covers everything a third-party application needs
   (window, input, scene, theme, base widgets, clipboard, i18n engine, icons).
2. The `libluna/crates/libluna/examples/minimal.rs` example builds **only** through the facade.
3. `docs/api-stability.md`, `docs/architecture.md` and `docs/rendering.md` are consistent
   with the code (no promises without implementation).
4. Tests: unit tests + `scripts/session-smoke.sh` pass on release.
5. Frozen `Renderer` — the GPU backend can be added without changes to widgets.
