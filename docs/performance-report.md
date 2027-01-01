# libLuna performance report (audit + optimizations)

Scope: CPU renderer, text path, rounded shapes, damage/scene fingerprint,
platform event loop. Measurements were taken on x86_64, `release` profile,
1920×1080 (2.07 Mpx), 8 measurement frames after warm-up.

## 1. Methodology

- `libluna-render/examples/render_bench` — synthetic scenes (`rects`,
  `rounded`, `text`, `clip`, `icons`, `mixed`), measuring `Renderer::draw` alone.
- `libluna-render/examples/scene_bench` — realistic desktop (wallpaper, panel,
  windows, clip, dimming).
- Renderer and platform unit tests (including `damage::diff_bounds`,
  `Scene::same_as`, `Scene::damage_bounds`, `fast_solid_rect`, text).
- Session diagnostics: `LUNA_STATS=1` (frames/s, skipped frames, draw and send
  time), `SELENE_STATS=1` (render/present/wait_flip).

## 2. Results — render_bench (1920×1080, CPU)

| Scene | Commands | Before (ms) | After (ms) | Change |
|---|---:|---:|---:|---:|
| `rects` | 900 | 5.0 | **2.3** | ~2.2× |
| `rounded` | 1400 | 29.1 | **20.8** | ~1.4× |
| `text` | 400 | 21.7 | **2.0** | ~10.5× |
| `clip` | 480 | 7.6 | **4.9** | ~1.5× |
| `icons` | 750 | 8.2 | **8.1** | no change |
| `mixed` | 1800 | 39.7 | **27.1** | ~1.5× |

Benchmark process memory: VmHWM ≈ 44–48 MiB (fonts, glyph cache, 1920×1080
buffer, copy of the previous frame for damage lite). PNG 1920×1080: ~13 ms,
2.2 MiB.

## 3. Results — scene_bench (realistic desktop)

| Scene | Before (ms) | After (ms) |
|---|---:|---:|
| background | 0.5 | **0.8** |
| background + panel | 0.7 | **0.7–1.0** |
| background + window | 1.2 | **1.4** |
| background + window + clip | 2.3 | **2.9** |
| 900×600 + clip | 1.4 | **1.3** |
| desktop (2 windows) | 2.2 | **2.2** |
| desktop + dimming | 9.1 | **5.3** |
| desktop + offscreen | 1.0 | **0.9** |

`scene_bench` values have more noise between runs (shared host); the main gain is
dimming of inactive windows (blending LUT) and steadily fast blitting of opaque
buffers.

## 4. Bottlenecks found and what was done

1. **Text — shaping cache and glyph copying** (dominant before the change):
   - `ShapeCache` had a limit of 256 entries, while real screens have hundreds of
     labels — the cache was constantly evicted and harfbuzz shaping repeated every
     frame. The limit was raised to 2048 entries.
   - `FtFace::glyph_raster_by_id` returned `GlyphRaster` by value, copying the
     glyph bitmap (`Vec<u8>`) for every glyph of every frame. The cache now holds
     `Arc<GlyphRaster>`, and the drawing path uses a cheap `Arc` clone.
   - Glyph blending was rewritten from `f32` to integer arithmetic with `div255`,
     computing the visible glyph rectangle (clip/buf) outside the pixel loop.
   - Effect: `text` 21.7 → **2.0 ms**; `mixed` 39.7 → **27.1 ms** (the text part).

2. **Rounded rectangles and outlines**:
   - Instead of fully rasterizing a `Path` in tiny-skia, the fill is computed
     analytically: the interior is filled with row spans, and only edge and
     corner pixels get coverage from an SDF (`fast_rounded_fill`).
   - The outline (a strip of thickness `width` around the edge) uses the SDF only
     in the outline band; simple vertical sides compute 1-D coverage without
     `sqrt` (`fast_rounded_stroke`). It works with a clip mask.
   - Effect: `rounded` 29.1 → **20.8 ms**; `clip` 7.6 → **4.9 ms**.

3. **Solid colour blending**:
   - For a constant alpha, a LUT `div255(d * inv_a)` (256 B) is built once per
     command; the alpha channel is not recomputed when the background is opaque.
   - Effect: `rects` 5.0 → **2.3 ms**; `desktop+dim` 9.1 → **5.3 ms**.

4. **Damage tracking / scene fingerprint** (already existed, verified):
   - `Scene::same_as` skips `draw` for an identical command list.
   - `damage::diff_bounds` narrows `damage_buffer` and skips an empty `commit`.
   - `Scene::damage_bounds` + `Renderer::draw_damage` limit the GPU readback.
   - A fresh `wl_shm` buffer gets the full frame (correctness under double
     buffering), while `wl_surface.damage_buffer` gets only the changed rectangle.

5. **Platform event loop** (STAGE 4):
   - Detection of changes to `theme.conf`/`font.conf`/`icons.conf`/`window.conf` and
     `system-dark` is bounded by `APPEARANCE_POLL` = 250 ms. Previously every
     wake-up of the loop (including 60 Hz animation) performed 4–5 `stat`/env reads;
     `AppConfig::poll` still runs on every wake-up.
   - Consecutive `PointerMotion` events are merged in the queue (`push_pending_event`):
     from one `wl_pointer` batch only the newest position reaches the frame,
     without increasing the frame count (test `consecutive_pointer_motion_is_coalesced`).
   - `cursor::apply_globally` no longer blocks the main thread: `gsettings` and
     `kwriteconfig6/5` run in the `luna-cursor-sync` thread; env and GTK/Qt `.ini`
     files are updated synchronously.
   - Throttling of frames triggered solely by cursor movement and a ~60 Hz limit
     for layer surfaces; `motion_redraw` only when a popup/launcher is open.
   - Theme cache in the platform (`theme_cache`) — `resolve_themed` does not read
     style directories every frame.
   - `wp_fractional_scale_v1` and `wl_surface.scale` clear the buffer after a scale
     change, queue `ScaleChanged` and force a redraw; `renderer.resize` is a no-op
     for an unchanged size (CPU and GPU).

6. **GPU resources** (STAGE 5):
   - `GpuRenderer` and `Gl` now have `Drop`: they release textures (including the
     image/dmabuf cache and glyph atlases), VBO buffers, shader programs, FBOs and
     the EGL context. Previously closing a window/monitor left these resources
     behind.
   - Shaders are deleted after the program is linked, and compile/link errors clean
     up the created objects.
   - Test `gpu_renderer_releases_resources_on_drop` creates and releases 8 renderers
     with textures and drawing, then checks that the next context works.

## 5. Long-running tests and memory (STAGE 5)

- `render_bench --iters 60 --width 1920 1080` (release, 360 synthetic frames):
  stable time (see the table above), renderer `VmHWM` ≈ 45.7 MiB — no memory
  growth between frames; PNG 1920×1080: 12.1 ms / 2.2 MiB.
- `render_bench` in `--json` mode can serve as a CI benchmark; thresholds should
  be calibrated on the specific runner.
- Memory/rendering tests: `SoftwareRenderer::resize` (no-op for the same size,
  reallocation on change), determinism of repeated frames
  (`repeated_draws_produce_identical_frames`), `Scene::same_as` / `damage_bounds`,
  `diff_bounds` / `diff_bounds_in`.
- GPU tests: `gpu_survives_resize_and_font_reload`,
  `gpu_renderer_releases_resources_on_drop`, `two_renderers_keep_their_own_context`,
  `gpu_glyph_atlas_reuse_matches_fresh_renderer`; on llvmpipe the environmental
  test `dmabuf_import_roundtrip_from_egl_export` is known (skipped in CPU CI).

## 6. Remaining bottlenecks / recommendations

- `rounded` still dominates the synthetic scene (700 unique geometries). Next
  step: a raster cache (coverage masks) for repeated card/button sizes, or SIMD
  for blending.
- `icons` (vectors: circles, polylines, polygons) — tiny-skia cost; a candidate
  for an icon raster cache / atlas.
- Clip mask cache for clipped windows (a full buffer is built every frame).
- Full damage tracking on the widget side (today the scene is built from scratch;
  only the readback/presentation is narrowed).
- Partial layout recomputation: the current `layout::Layout::fit` builds the
  measurement from scratch; for trees with many `Label`s it is worth adding a
  `measure` cache.
- Benchmark in CI with a regression threshold (`render_bench --json`).

## 7. Glassmorphism and Settings (STAGE 6)

- **Glass backdrop (`libluna-render/glass.rs`)**: previously every frame of every
  window emitted 5 blobs × 12 layers = **60 large, anti-aliased circles**. On CPU
  that is ~60 fullscreen tiny-skia fills, on GPU ~60 fullscreen quads with
  blending. Now the same layer profile is drawn **once** into a small premultiplied
  image (max 192 px, size quantized in steps of 8 px, cached per theme and aspect
  ratio) and inserted into the scene as a **single `Image`**. The cache is not
  evicted, so the `Arc` keeps a stable address for the GPU texture cache. Tests:
  `backdrop_is_a_single_cached_image_command`, `scene_backdrop_follows_background_and_is_idempotent`.
- **Hero glows (`luna-settings/ui.rs`)**: `paint_soft_glow` (10 circles per glow,
  including 4× in the built-in wallpaper preview) now draws a single glow texture
  cached per colour/alpha (`Image` instead of 10 `FillCircle`).
- **“Appearance and icons” page**: I/O was removed from the drawing loop —
  `icon_search_dirs()`, `find_icon_set()`, `icon_set_display_name()`,
  `find_cursor_theme()` and `configured_path()` are no longer called every frame.
  `SettingsApp` keeps a cache (`icon_dirs`, `external_icon_label`,
  `desktop_wallpaper`), refreshed on change, navigation and every 1–2 s.
- **Settings loop**: `sync_system()` no longer clones strings (user, audio output,
  power profile) every frame; `dnd`/`power-saver` are read every 1 s, the network
  snapshot is copied to the UI every 250 ms; `handle_events()` skips building the
  page's groups for empty or cursor-only event batches (except while dragging a
  bar).
- **UI redesign**: all remaining pages (Memory, Notifications, Privacy and
  security, Language and region, Accessibility, Power, Printers, System, About)
  received hero cards with contextual actions, completing a consistent look across
  the whole application.
- Tests: `luna-settings` 120 passed (1 ignored), `libluna-render` 99 passed + the
  known environmental test `dmabuf_import_roundtrip_from_egl_export` on llvmpipe
  (described earlier in the report).
