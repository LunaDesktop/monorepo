# Rendering and performance

This document describes the current drawing backend, how it is measured and the
**GPU decision criteria**. The numbers are a reference point — not a promise
that the CPU will always be enough.

## 1. Architecture

```text
widgety / aplikacje
        │  budują Scene (piksele logiczne)
        ▼
   libluna-render::Scene
        │  Renderer::draw(scene, scale, background)
        ▼
┌───────────────────────┐
│  SoftwareRenderer     │  ← CPU: tiny-skia + FreeType/fontdue, bufor RGBA8888
│  (backend CPU)        │     gotowy do wl_shm
└───────────────────────┘
┌───────────────────────┐
│  GpuRenderer          │  ← EGL (surfaceless) + GLES2; LUNA_GPU=1
│  (backend GPU)        │     obrazy/kształty/tekst na GPU, wektory w warstwach
└───────────────────────┘
        │  data() → wl_shm (dla GPU: readback)
        ▼
     Selene / kompozytor
```

The backend contract is `libluna_render::Renderer` (`renderer.rs`):

- `name()`, `resize()`, `width()`, `height()`,
- `draw(&Scene, scale, background)` / `draw_damage(...)`,
- `data() -> &[u8]` (RGBA8888),
- `encode_png()`,
- `text_layout() -> &dyn TextLayout`.

The contract does not mention `TextEngine`; glyph rasterization (FreeType with hinting via
`dlopen`, fallback `fontdue`) and the GPU atlas are private details of the backend
(`libluna-render/src/glyph.rs`, `gpu.rs`).

`libluna-platform` holds a `Box<dyn Renderer>`, so swapping the backend requires no
changes in widgets or applications. The GPU backend (`GpuRenderer`, `LUNA_GPU=1`)
fulfils the same contract; the EGL/dmabuf/synchronization details stay inside its
implementation. Without EGL, the platform falls back to the CPU with a single log line.

### What `Scene` does and does not do

- `Scene` is **backend-independent**: rectangles, rounded rectangles, strokes,
  clip (including rounded), lines, circles, polygons, text, images, background.
- `Scene` does not know about physical pixels — `scale` converts logical coordinates.
- Every frame is built from scratch (`Scene::clear()`). The platform compares the finished
  buffer with the previous frame (`damage::diff_bounds`) and:
  - skips `wl_surface.commit` when the frame is identical,
  - narrows `wl_surface.damage_buffer` to the smallest changed rectangle.
- In addition, `Scene::same_as` compares the **command list** with the previously drawn scene
  (images by `Arc`, not by content). If the commands are identical and the
  size/scale/background has not changed, the platform skips `renderer.draw` itself.
- This is **damage lite + scene fingerprint** — it still does not replace selective scene
  drawing (full damage tracking reported by widgets is a separate stage).
- A **fresh `wl_shm` buffer** (the first or second one with double buffering) always gets
  the **whole** frame, not just the damage rectangle. Otherwise, after switching buffers
  the rest of the surface was empty/stale and the panel "flickered" with the wallpaper or the old frame
  (visible as a shifted bar).

## 2. Benchmark

```sh
# obowiązkowo release — na debug liczby nie mają sensu
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example render_bench

# wynik do CI / porównań
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example render_bench -- --json

# jedna rozdzielczość i więcej klatek
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example render_bench -- --width 1920 --height 1080 --iters 60
```

Synthetic scenes:

| Scene | What it contains |
|---|---|
| `rects` | 900 filled rectangles |
| `rounded` | 700 cards (fill + stroke) |
| `text` | 400 text strings (11–19 px) |
| `clip` | 48 clipped cells with 8 shapes each |
| `icons` | 250 vector icons: circle + polyline + polygon (path cache) |
| `mixed` | 180 cards: background, image, heading, 4 rows in a clip |

This is the **upper bound** of density, not a typical screen. A 900×600 terminal in practice
draws ~0.5–2 ms/frame, the shell panel ~1–3 ms.

### Baseline (development machine, x86_64, release)

`--iters 30`, CPU backend:

| Resolution | Scene | Commands | Avg ms | FPS | Mpx/s |
|---|---:|---:|---:|---:|---:|
| 1280×800 | rects | 900 | 6.80 | 147 | 151 |
| 1280×800 | rounded | 1400 | 28.82 | 35 | 36 |
| 1280×800 | text | 400 | 13.50 | 74 | 76 |
| 1280×800 | clip | 480 | 6.76 | 148 | 152 |
| 1280×800 | icons | 750 | 8.72 | 115 | 117 |
| 1280×800 | mixed | 1800 | 47.10 | 21 | 22 |
| 1920×1080 | rects | 900 | 7.49 | 134 | 277 |
| 1920×1080 | rounded | 1400 | 30.65 | 33 | 68 |
| 1920×1080 | text | 400 | 13.98 | 72 | 148 |
| 1920×1080 | clip | 480 | 8.07 | 124 | 257 |
| 1920×1080 | icons | 750 | 8.73 | 115 | 238 |
| 1920×1080 | mixed | 1800 | 49.86 | 20 | 42 |
| 2560×1440 | rects | 900 | 8.55 | 117 | 431 |
| 2560×1440 | rounded | 1400 | 32.91 | 30 | 112 |
| 2560×1440 | text | 400 | 14.89 | 67 | 248 |
| 2560×1440 | clip | 480 | 11.19 | 89 | 330 |
| 2560×1440 | icons | 750 | 9.98 | 100 | 369 |
| 2560×1440 | mixed | 1800 | 57.87 | 17 | 64 |

In addition, a **realistic desktop** (wallpaper + panel + client windows, as in a session):

```sh
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example scene_bench
```

| Scene (1920×1080) | Before | After |
|---|---:|---:|
| background + 1920×1002 window | 13.2 ms | **1.6 ms** |
| background + window + rounded clip | 17.0 ms | **3.8 ms** |
| desktop: panel + 2 windows | 19.0 ms | **3.3 ms** |
| desktop + dimming inactive windows | 31.1 ms | **6.3 ms** |
| (1600×900) desktop + dimming | 24.6 ms | **4.1 ms** |

This matches real numbers from a DRM session (without `SELENE_GPU`): `SELENE_STATS=1`
showed **render 19–20 ms/frame**; after the changes the same scene fits in 3–6 ms.
Present (2 ms) and `wait_flip` (4 ms) remain unchanged.

Also: PNG 1920×1080 ≈ **13.6 ms**, 2.2 MiB; the benchmark process's `VmHWM`
≈ **52 MiB** (fonts, glyph cache, 1920×1080 buffer).

### Another optimization round (after the themes stabilized)

`render_bench --iters 8 --width 1920 1080` measurements, CPU, release:

| Scene | Before (ms) | After (ms) |
|---|---:|---:|
| `rects` | 5.0 | **2.3** |
| `rounded` | 29.1 | **20.8** |
| `text` | 21.7 | **2.0** |
| `clip` | 7.6 | **4.9** |
| `icons` | 8.2 | **8.1** |
| `mixed` | 39.7 | **27.1** |

- text: `ShapeCache` 256 → 2048 entries, glyphs in `Arc` (no copying
  the bitmap every frame), integer glyph blending + a narrowed drawing
  rectangle,
- rounded shapes: analytical span filling + SDF only on
  edges/corners (`fast_rounded_fill`), SDF stroke only in the stroke band
  with 1-D coverage of straight sides (`fast_rounded_stroke`),
- solid colors: a `div255` LUT for constant alpha and skipping the alpha channel
  on an opaque background (`fast_solid_rect`, `fill_full_row`).

Detailed audit report: [`docs/performance-report.md`](performance-report.md).

Conclusions:

- **`FillRect` through `Pixmap::fill_rect`** (without building a `Path`) took `rects`
  from 10.4 → 7.5 ms at 1080p (~28%). It is the cheapest win and has been enabled permanently.
- The **path cache** (`PathCache`, 2048 entries, 0.25 px) helps with repetitive
  shapes (icons, fixed cards), but in the `rounded` scene with unique geometry
  it changed almost nothing: **rasterization dominates over path building**.
- The bottleneck remains **rounded corners/strokes and clip** — not background filling.
- Filling 2560×1440 alone is cheap; the cost grows with the number of paths and glyphs.
- The frame buffer is 4.1 MiB (1280×800), 8.3 MiB (1920×1080), 14.7 MiB (2560×1440).
  `wl_shm` with double buffering can hold two such buffers.
- **Damage lite** adds one copy of the previous frame per process (the same as
  a buffer) to compare pixels. This is a deliberate memory cost for less traffic to
  the compositor and no empty commits.

## 3. When a GPU makes sense

Not "just because", only after measurements on the **weakest supported hardware**:

1. **Frame budget**: 16.7 ms at 60 Hz. Target: p95 `draw` ≤ 8 ms (the rest goes to
   composition, `wl_shm`/copy, input).
2. **CPU first**: if typical screens (panel + list + terminal) exceed
   the budget, it is cheaper to add **damage tracking** and caching than a GPU backend.
3. **Only then a GPU**, behind the existing `Renderer`:
   - EGL + `zwp_linux_dmabuf_v1` (zero-copy client buffers, a requirement for Zed/Vulkan
     and hardware video — see `docs/compositor.md`),
   - CPU fallback when EGL/dmabuf is unavailable,
   - the same `Scene`, with no changes in widgets.
4. **Acceptance criterion**: the same scenes in the benchmark, p95 ≤ 8 ms at
   2560×1440 on the target hardware, with no memory regression > 20%.

Anti-goal: a GPU will not fix a badly built scene (e.g. 1800 commands per frame).
Therefore the order is **damage → fewer commands → possibly a GPU**.

## 4. Next steps (renderer)

- [x] **Damage lite**: `libluna_render::damage::diff_bounds` compares frames,
      skips identical `commit`s and narrows `damage_buffer` to the changed rectangle.
- [x] **Scene fingerprint**: `Scene::same_as` + `last_scene` in the platform — when the commands
      are identical, `renderer.draw` is skipped (images by `Arc`).
- [x] **Path cache** (`PathCache`): rounded rectangles, circles, polylines and polygons;
      2048 FIFO entries, 0.25 px quantization. Plus a fast `Pixmap::fill_rect` path
      for plain rectangles.
- [x] **Fast image blit** — opaque 1:1 buffers (`Xrgb8888`, ARGB without
      transparency, detected in `BufferData::to_rgba_with_opacity`) go through
      row `memcpy`, also under a clip mask (`blit_opaque_masked`). On a 1920×1080 desktop:
      13.2 → **1.6 ms** per window.
- [x] **Fast blend of a solid rectangle** — `fast_solid_rect` computes source-over
      directly on `u8` (also with a clip mask). Dimming inactive windows:
      31.1 → **6.3 ms** for the whole scene.
- [x] **Culling and no clip at the edges** — windows outside the monitor do not build a mask
      (≈2 ms each per frame), and a window spanning the full output width does not get
      a rounded clip (the corners lie on the screen edge anyway).
- [x] **Analytical rounded shapes** — span filling + SDF on
      edges (`fast_rounded_fill`) and a stroke with 1-D coverage of straight sides
      (`fast_rounded_stroke`): `rounded` 29.1 → 20.8 ms, `clip` 7.6 → 4.9 ms.
- [x] **Fast text** — `ShapeCache` 2048 entries, glyphs in `Arc`, integer
      blending with a narrowed rectangle: `text` 21.7 → **2.0 ms**.
- [ ] **Raster cache of shapes** (e.g. 9-slice for cards/buttons) — this will finally
      attack the dominant cost of rasterizing unique rounded shapes.
- [ ] **Clip mask cache** — a full-buffer mask is built every frame for
      every clipped window (~1–2 ms); a bounded mask + custom blits could remove it.
- [x] **GPU probe** (`examples/gpu_probe`): EGL surfaceless + GLES2, measuring
      composition vs CPU and detecting `EGL_EXT_image_dma_buf_import`. Results and plan:
      [`docs/gpu.md`](gpu.md).
- [x] **`GpuRenderer`** (`libluna_render::gpu`) behind the same `Renderer`:
      `LUNA_GPU=1` (applications) / `SELENE_GPU=1` (nested compositor), with an automatic
      CPU fallback. On the desktop scene 12.63 → **1.49 ms** (with readback; the render
      itself 0.40 ms).
- [x] **Glyph atlas** — text without CPU layers: rasterization per character/size,
      one texture, color from a uniform. Vectors (icons, cursor) are still in CPU layers.
- [x] **`zwp_linux_dmabuf_v1`** (stage 2) — importing client GPU buffers
      (`EGLImage` + modifiers), cache per `wl_buffer`, release on the next commit.
      Round-trip tested in `libluna-render` (MESA export → import → pixels).
- [ ] Test with a real GPU client (Zed) and multiplane formats (video).
- [ ] Native paths (icons, cursor) — the last CPU layers.
- [x] **Readback with damage**: `Scene::damage_bounds` computes a conservative rectangle
      of the scene difference, `Renderer::draw_damage` reads only that region from the GPU, and
      `libluna-platform` copies only the changed rectangle to `wl_shm`. Desktop
      1.66 → **0.48 ms** with a 320×160 damage region.
- [ ] The same mechanism in the DRM path (`present` with a rectangle) and zero-copy on Mesa.
- [ ] Full damage tracking: widgets report damage rectangles and the renderer does not
      draw the whole scene (today we still build it from scratch; we only narrow the readback).
- [ ] Path cache between frames (today `tiny-skia` builds paths from scratch;
      glyphs are already cached in the `GpuRenderer` atlas).
- [ ] A CI benchmark with a threshold (`--json` + comparison against the baseline).
- [ ] A comparison with GTK4 on the same scenes (Definition of Done from the roadmap).

## 5. Diagnostics in a running session

- `LUNA_STATS=1` — the platform prints frames/s, how many were skipped (`damage lite`)
  and the drawing and upload times. After the scene fingerprint, on an idle Settings screen
  drawing drops from ~3.8 ms to ~0.2–0.6 ms per frame attempt.
- `SELENE_STATS=1` — compositor: output FPS and cursor rate.
  In DRM mode it also prints the frame breakdown: `render`, `present`, `wait_flip`.
- `scripts/session-smoke.sh` — flow correctness (not performance).
- Screenshots: `Print` / `Super+F12` open a palette in Selene (all monitors,
  monitor number, area selection); files land in `~/Pictures/Screenshots`,
  and after saving Luna shows a notification with the file name (or folder);
  clicking the toast or "Open location" launches the file manager in the screenshot's folder.
  Headless previews render to PNG.
