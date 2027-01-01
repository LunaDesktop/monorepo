 # GPU in Luna — measurements, architecture and stages

This document is a **plan for bringing the GPU into the core** (libLuna + Selene), based on
real measurements rather than assumptions. The starting point: a CPU renderer
(`SoftwareRenderer`, `docs/rendering.md`) and a compositor that composites windows as images
on the CPU.

## 1. What we measured

The `libluna-render/examples/gpu_probe` probe (no new dependencies: `dlopen` + EGL/GLES2):

```sh
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example gpu_probe

# JSON do CI
cargo run --release ... --example gpu_probe -- --json
```

Measurement environment (dev): NVIDIA GTX 1660 SUPER, driver 610.57.04, EGL 1.5,
GLES 3.2, **EGL surfaceless** (no X11/Wayland), 1920×1080:

| Operation | Time |
|---|---:|
| `clear` + compositing 30 windows (GPU) | **1.37 ms** |
| the same scene on CPU (`SoftwareRenderer`) | **49.3 ms** |
| desktop: background + 6 windows + SSD + cursor, GPU | **1.56 ms** |
| the same desktop, CPU | **12.63 ms** |

Conclusion: with 30 windows the GPU is ~36× faster, and a realistic desktop with text
(SSD bars) ~8× — even though **text** is already drawn with glyphs from an atlas (no CPU
layers), while vectors still go through small CPU layers. The render itself is ~0.4–0.6 ms;
the rest is `glReadPixels` (output without zero-copy). Limiting the read to the changes (damage
320×160) cuts the whole desktop frame from 1.66 down to **0.48 ms** — see section 4.

### Available extensions (this machine)

| Extension | Result | Meaning |
|---|---|---|
| `EGL_KHR_surfaceless_context` | yes | context without a window — works headless and in DRM |
| `EGL_EXT_image_dma_buf_import` | **yes** | import of client GPU buffers (`zwp_linux_dmabuf_v1`) |
| `EGL_EXT_image_dma_buf_import_modifiers` | **yes** | formats with modifiers (tiling) |
| `EGL_KHR_fence_sync` | yes | GPU synchronization without guessing |
| `EGL_ANDROID_native_fence_sync` | yes | fence fd instead of `glFinish` |
| `EGL_KHR_swap_buffers_with_damage` | yes | future zero-copy output |
| `EGL_PLATFORM_GBM` (`gbm_create_device`) | **no** | no `nvidia-drm` GBM backend on this machine |

Consequence: **dmabuf import is feasible right now**, but zero-copy output to
DRM on NVIDIA proprietary requires the `libnvidia-egl-gbm` package/a newer driver.
On Mesa (Intel/AMD) `EGL_PLATFORM_GBM` is standard — zero-copy will be the
default there. The design must have **both variants**: dmabuf→FBO→page-flip (Mesa) and
FBO→glReadPixels→shm/dumb (fallback, NVIDIA today).

## 2. Target architecture

```text
klienci Wayland (wl_shm; dmabuf — etap 2)
        │
        ▼
   Selene: model okien → Scene (obrazy, SSD, kursor, overview)
        │  Renderer::draw(scene, scale, background)
        ▼
   libluna-render
        ├─ SoftwareRenderer (CPU, domyślnie)
        └─ GpuRenderer (EGL/GLES; LUNA_GPU=1 / SELENE_GPU=1)
              ├─ GPU: obrazy, prostokąty, zaokrąglenia, obwódki, okręgi, clip
              ├─ GPU: tekst z atlasu glifów (krycie w alfie, kolor z uniformu)
              ├─ CPU: wektory (ikony, kursor) → małe warstwy wstawiane w kolejności z
              └─ wyjście: glReadPixels → wl_shm (nested) / dumb buffer (DRM)
                        (tylko region damage, gdy wołający go zna)
```

Widgets and applications **do not know** about EGL. The backend sits strictly behind `Renderer`,
and Selene/an application chooses the GPU only when EGL works — otherwise the CPU stays.
Zero-copy (`dmabuf` → texture → page-flip) arrives in stages 2 and 4.

## 3. Stages (each ends with a measurement and a fallback)

### STAGE 1 — `GpuCompositor` in Selene (biggest gain, lowest risk)

**Status: ✅ implemented as `libluna_render::gpu::GpuRenderer`.**

Scope (done):
1. `gpu.rs`: EGL/GLES loader (`dlopen`/`eglGetProcAddress`), surfaceless context,
   shaders (texture with clip; SDF shapes: rectangle, rounded corner, border, circle).
2. Importing `wl_shm` as textures with a cache per `Arc<ImageData>` (eviction after 120 frames).
3. `z` order preserved: **text goes through glyphs from an atlas** (one texture,
   coverage in alpha, color from a uniform, cache per character/size), while vectors (icons,
   cursor) go into small **CPU layers** rasterized by `SoftwareRenderer`
   and drawn as a quad exactly at that scene position — no change in appearance.
4. Output: `glReadPixels` into the `Renderer::data()` buffer (fallback without GBM).
5. Enablement: `LUNA_GPU=1` (default in the Luna session; can be disabled with `LUNA_GPU=0`) or `SELENE_GPU=1` (nested
   compositor). No EGL = log + CPU, the session stays alive.
6. Criterion: desktop renderer 12.63 → **1.56 ms**; `luna-panel` with `LUNA_GPU=1`
   produces images consistent with the CPU (differences only in rounded-corner antialiasing).

Remaining in this stage: measurement in a real session on low-end hardware.

**The DRM path uses the GPU too** (`SELENE_GPU=1`): each monitor gets its own
context (EGL is bound to a thread), rendering is sequential — at ~1.5 ms per
frame that is still faster than parallel CPU (7–10 ms per monitor). The frame goes back to the
`dumb buffer` via `glReadPixels`, because this machine has no `EGL_PLATFORM_GBM`.
Screenshots (`Super+F12`) come from the active backend, so with the GPU you can also see
`dmabuf` windows.

**The context must be switched before every draw.** `eglMakeCurrent` applies
per thread, and each `GpuRenderer` has its own context — once the second monitor's renderer
is created, the last one's context is active. Previously `draw` did not
call `eglMakeCurrent`, so the first monitor drew into another context's objects:
the screen flickered and content appeared at the wrong size (with a **single** output, e.g.
nested, the problem did not occur — which is why it slipped through testing). Now `Gl::bind()`
is called at the start of `draw` and `create_targets`; the test
`gpu::tests::two_renderers_keep_their_own_context` guards this (two renderers of different
sizes must return their own colors and their own dimensions).
In addition, `DrmBackend::present` **does not page-flip** when the frame size does not
match the output mode — previously it showed a stale buffer
(flicker) and only logged it with `SELENE_STATS=1`.

### STAGE 2 — `zwp_linux_dmabuf_v1` (GPU clients)

**Status: ✅ implemented (stage 2 scope).**

Scope (done):
1. Global `zwp_linux_dmabuf_v1` **v4** + `zwp_linux_buffer_params_v1`
   (`create` → `created`, `create_immed`, `add`, `destroy`). The global is created
   **only** when `LUNA_GPU=1` and EGL can import dmabuf. The default "Luna" session
   has the GPU enabled (`LUNA_GPU=1`), with automatic CPU fallback;
   for diagnostics you can run `LUNA_GPU=0 luna-session`.
2. `feedback` (v4): `format_table` (memfd, **16 B per entry**: 4 B format,
   4 B padding and 8 B modifier — without the padding Xwayland aborts with an `assert`,
   and Mesa reads modifiers 4 B too early), `main_device` and one tranche (`tranche_target_device`,
   `tranche_formats`, `tranche_flags=0`, `tranche_done`, `done`). The device is
   the `dev_t` of the `/dev/dri/renderD*` node matching the GPU driver; `LUNA_RENDER_NODE`
   lets you point at it explicitly (hybrid setups). v1–v3 clients still get
   `format`/`modifier` — events outside the object's version abort the client.
   Without `feedback` Mesa does not know the device and prints
   `failed to get driver name for fd -1`, then falls back to software.
3. **Single-plane** formats `ARGB/XRGB/ABGR/XBGR8888`, modifiers from
   `eglQueryDmaBufFormatsEXT`/`eglQueryDmaBufModifiersEXT` (filtered down to
   what we actually import). Other formats → `failed`; the client stays on shm.
4. Import: `eglCreateImageKHR(EGL_LINUX_DMA_BUF_EXT)` +
   `glEGLImageTargetTexture2DOES` → texture in the `GpuRenderer` cache
   (key `Arc<DmabufImage>`, released together with the `EGLImage`).
5. `wl_buffer.release` is sent **on the surface's next commit**
   (the GPU still reads the previous frame after `commit`); the renderer ends the frame with
   `glFinish`. Explicit fences (`EGL_KHR_fence_sync`) are a later optimization.
6. Verification: a round-trip test in `libluna-render` (GL texture → MESA export
   to dmabuf → import → identical pixels), parameter validation tests
   in `selene/src/dmabuf.rs` and `luna-control dmabuf` in the session test
   (`enabled=true` only with the GPU).
6. **Zed natively on Wayland** (without `LUNA_X11_APPS`) in a nested Selene
   with `SELENE_GPU=1` — the log confirms a real client dmabuf:

   ```text
   selene/dmabuf: okno "tmp" 1536x1095 format=0x34325258 modifier=0x0300000000e08014
   libluna-render: dmabuf 1536x1095 (…, premultiplied) → tekstura 3
   ```

   Format `XR24` with NVIDIA's linear modifier — meaning GPU window compositing
   works end-to-end, without an intermediate shm copy.

Stage 2 limitations: no `y_invert`/`interlaced`, no per-surface
`get_surface_feedback` (we send the same description as the default one),
layer surfaces (`wlr-layer-shell`) still require shm. Multi-plane formats
(`NV12/NV21/YUV420/YV12`) are advertised and passed to EGL as
all planes; their final conversion to RGB depends on the driver (Mesa does it
on import, some drivers will need a separate YUV shader).

Client cursors with `dmabuf` are supported: Selene imports the buffer via EGL into
an FBO, does a readback (`GpuRenderer::dmabuf_to_rgba`) and only then does such an image reach
the hardware plane or the scene. Without that, Zed/GPUI set the cursor with a GPU buffer
that could not be shown — the cursor was invisible or "frozen"
at the previous shape.

**Readback context cache.** Previously every `dmabuf_to_rgba` call
created a new `GpuRenderer`, i.e. a new EGL context — synchronously on the protocol
thread. A click changes the cursor shape (arrow ↔ I-beam), so the session
could stall for tens of ms on every click. The renderer is now kept in a
`thread_local` and only grows when a larger image shows up; the result is cropped
to the cursor size.

Criterion for the next step: a GPU client (Zed/Chrome) starts natively on
Wayland without `LUNA_X11_APPS` — **met for Zed** (see item 6).

### STAGE 3 — full GPU for `Scene` (paths, text, clip)

**Status: ✅ the basics work** (images, rectangles, rounded corners, borders,
circles, rectangular/rounded clip, **text from a glyph atlas**, **batching of
consecutive shapes and glyphs**; vectors through CPU layers; the GPU backend is
preferred by default in `libluna-platform`, with a CPU fallback).

Remaining:
1. **Stencil clip** for multiple rounded clips at once (today: the last one).
2. Criterion: the same scenarios as `render_bench`, p95 ≤ 8 ms at 2560×1440,
   memory ≤ +20%, CPU fallback when EGL is missing.

Done: **paths natively** (`StrokeLine`, `StrokePolyline`, `FillPolygon`).
Segments go as SDF capsules (`mode 5` in `FS_SHAPE`), so rounded ends
give exactly round joins. Polygons are triangulated with ear clipping, and the
triangle shader computes the distance **only to the outline edges** (diagonals get
`(0,0,-1e6)`), so AA is on the border, without bright seams inside.
An ambiguous/self-intersecting polygon falls back to a CPU layer (`tiny-skia`).
Forcing the old path: `LUNA_GPU_CPU_PATHS=1`. Tests: `tessellate_*` and
`gpu_draws_filled_polygon` / `gpu_draws_stroke_line`.

Done: **glyph atlas and text batching** — `TextEngine::glyph` gives coverage +
metrics; `GpuRenderer` keeps separate, multi-page atlases:
- regular glyphs: single-channel **R8** (`GL_R8`/`GL_RED` with `GL_EXT_texture_rg`,
  otherwise `GL_ALPHA` — always 1 byte/texel),
- color glyphs (emoji): **RGBA8** (`raster.rgba` from FreeType, premultiplied).

The cache key is the font identity (path/file size), `glyph_id`, physical size
(px×2) and rasterization flags (bold/italic/color/hinting). Pages have 1 px of padding,
are zeroed on creation, filtered with `GL_NEAREST` and released on `reload_fonts`
and after filling up (closing the current batch before deleting textures).

Consecutive glyphs (and consecutive SDF shapes) go into a dynamic VBO as quads with
per-vertex color, clip and UV — a whole text run is **one draw call**
(instead of one per glyph). We compute `advance` from the exact size, so strings do not
drift relative to `measure`. `GpuRenderer::stats()` / `total_stats()` return
counters: draw calls, batches, glyphs, cache hits/misses, texture uploads, scene
processing and readback time; `LUNA_GPU_STATS=1` prints a summary every 60 frames.

Done: **rounded clip on the GPU**. The `round` uniform packed `(x, y, width,
radius)`, and the shader read `(width, height)` and the radius from it — i.e. it
rejected the whole window, because the clip's "height" was equal to the radius. Symptom: the GPU drew
the wallpaper and the SSD bar, but **no window content** (including `dmabuf`). The radius now has its
own `round_r` uniform, and the clip size goes in `zw`; the test
`gpu_draws_shm_image` and `window_content_is_visible_in_render` in Selene guard this.

### STAGE 4 — zero-copy output (DRM/Mesa)

1. [x] **Zero-copy via EGL export** (`SELENE_ZEROCOPY`, enabled by default with the GPU):
   `GpuRenderer` renders to **two** targets (ping-pong), the frame goes through
   `eglCreateImage(EGL_GL_TEXTURE_2D_KHR)` → `EGL_MESA_image_dma_buf_export` →
   `PRIME_FD_TO_HANDLE` → `AddFB2WithModifiers` → page-flip. In scanout mode
   `draw` **does not read back** (`scanout_only`); screenshots call an explicit
   `readback_full()`. Each output can individually fall back to readback when the driver
   rejects the buffer — zero-copy never corrupts the image.
2. **Result on NVIDIA 610 (GTX 1660 SUPER), measured:** `dmabuf` export works
   (`ABGR8888`, block-linear modifier `0x030000000e08013/14`), `PRIME` works,
   but `AddFB2WithModifiers` returns **EINVAL** for every size (64×48,
   256×256, 1920×1080). Declaring the buffer as **linear** (`flags=0`,
   `modifier=0`) is accepted by the kernel, but that is a trap: importing the same buffer
   with `modifier=0` yields a black/garbage image (the memory is tiled), so
   such "zero-copy" would display garbage. Therefore the fallback goes **to readback**.
   The test `drm::tests::exported_dmabuf_becomes_a_framebuffer` verifies that export
   and `PRIME` work, and reports whether `AddFB2` accepted the modifier.
3. [–] **Zero-copy on NVIDIA — research finished, not feasible via `dmabuf`.**
   On this machine (GTX 1660 SUPER, driver 615.78.08) we checked:
   - the host **does** have GBM: `libgbm`, `libnvidia-egl-gbm.so`, `gbm/nvidia-drm_gbm.so`
     (`selene/drm: GBM (zero-copy NVIDIA): yes`),
   - `gbm_bo_create(LINEAR | RENDERING)` → `EINVAL`; only
     `SCANOUT | LINEAR` works (modifier 0, stride = width × 4),
   - such a buffer **is not usable as a render target** (`FBO incomplete`),
   - `glEGLImageTargetTexture2DOES` on it → `GL_INVALID_OPERATION` (even when
     EGL is initialized on the GBM platform, `EGL_PLATFORM_GBM_KHR`),
     i.e. the driver does not let GL **touch** a linear buffer.
   Conclusion: on NVIDIA zero-copy via `dmabuf` is not feasible (a tiled
   buffer from EGL is rejected by `nvidia-drm`, and a linear one is not accepted by GL). What remains
   is a deliberate fallback: **render on the GPU + one readback to the CPU** — without losing
   image correctness. Retrying only makes sense via `EGLStream` (a proprietary path)
   or after the driver's behavior changes.
4. [x] **Readback only from the damage region** (platform/nested): `Renderer::draw_damage`
   + `Scene::damage_bounds` (a conservative rectangle of the scene difference, text measured
   by the text engine). `GpuRenderer` reads only that rectangle from the FBO, and
   `libluna-platform` then copies **only that region** into `wl_shm` and updates
   `last_frame` locally. Measurement: desktop 1.66 ms → **0.48 ms** with 320×160 damage
   (readback 1.08 → 0.22 ms). Changing the size, scale or **background** (outside the scene)
   forces a full frame — otherwise the old image would remain.
5. [x] **Readback only from the damage region in the DRM path**: `present_region`
   copies only the damage rectangle (and not the whole 8 MB). Because the `back` buffer
   was presented **two** flips ago, the copy uses the sum of the damage from the current
   and the previous frame. A scene with a visible `dmabuf` forces a full frame — the client
   can draw new content into the same buffer, so the scene difference by `Arc`
   would be falsely zero. Criterion: during panel animation, reading ≤ 10% of the frame.
   Tests: `drm::tests::present_region_*`.

**Pacing (done):** waiting for flips happens **before presentation**, not at the
start of the iteration: the scene and readback of the current frame are computed while the
previous one is being scanned out, so render latency is not lost as a whole vblank (previously
at 60 Hz YouTube dropped from 60 to 30 frames). After `FLIP_COMPLETE` the output thread wakes
the main loop (`present_wake`), which immediately sends clients
`wl_buffer.release` and `wl_callback.done` — without waiting for mouse movement.

**Buffer consistency under damage (done):** `DrmOutput::force_full_frames`
forces a copy of the **entire** frame after events that break the damage history:
after `present_dmabuf` (zero-copy changes the CRTC framebuffer), after a failed flip
and after a mode change/wakeup. Without this, a browser drawing a small fragment
(video progress bar) got it on the old background — square artifacts and
flicker around the player. `dmabuf` framebuffers are freed only after
`FLIP_COMPLETE` (`flip_pending == false`): an earlier `RMFB`/`GEM_CLOSE`
made the kernel scan freed memory.

**Per-monitor EGL context (done):** `Gl::bind()` before every `draw`
— without it the second monitor drew into the first one's objects (flicker and content at the wrong
size); `gpu::tests::two_renderers_keep_their_own_context` guards this.

## 4. Risks and rules

- **Always a CPU fallback.** No `libEGL`, no context, no dmabuf format →
  log and the existing path. The session must never die because of the GPU.
- **We do not guess dmabuf formats.** The list comes from EGL, otherwise `failed`.
- **We do not keep shm mappings around.** Texture cache per `wl_buffer`, removed
  on `release`; otherwise a memory leak with large windows.
- **Readback is not a failure.** 1.09 ms at 1080p (NVIDIA) is cheaper than
  overcomplicating the output; zero-copy only when the platform offers it.
- **Measurements before and after** with the same tool (`render_bench` + `gpu_probe`),
  otherwise "speedup" is an anecdote.

## 5. Order of work (concrete)

1. [x] EGL probe + benchmark (`gpu_probe`), confirming dmabuf/fence.
2. [x] `GpuRenderer` (stage 1) — `LUNA_GPU=1`/`SELENE_GPU=1`, CPU fallback, measured
   12.6 → 1.6 ms on the desktop scene.
3. [x] `zwp_linux_dmabuf_v1` v3 (stage 2): single-plane formats + modifiers,
   `create_immed`/`create`, `EGLImage` cache, release on the next commit.
4. [x] Test with a real GPU client (Zed in a separate instance) — a `dmabuf` `XR24`
   with NVIDIA's modifier imported and displayed.
5. [x] GPU compositing in DRM mode (per-monitor context, sequential render,
   readback to the dumb buffer, screenshots from the active backend).
6. [x] Glyph atlas: text without CPU layers (desktop render 0.40 ms; readback 1.08 ms).
7. [x] Paths natively (icons, cursor): SDF capsules + ear clipping with AA on
   the outline; `LUNA_GPU_CPU_PATHS=1` goes back to the CPU layer.
8. [x] Damage readback in the platform/nested path (desktop 1.66 → 0.48 ms at 320×160).
8a. [x] Damage in DRM presentation (`present_region`, sum of two frames).
9. [~] Zero-copy DRM: the EGL export path is ready and enabled by default with a fallback;
   on NVIDIA 610 `AddFB2WithModifiers` rejects the EGL modifier (EINVAL) → readback.
   GBM detection is ready (`libluna_render::gbm`); BO allocation after installing
   `nvidia-dkms` with `libnvidia-egl-gbm` + `gbm/nvidia-drm_gbm.so`.
10. [x] Multi-plane formats (NV12/NV21/YUV420/YV12) — negotiation and all
    planes passed to EGL (YUV conversion depends on the driver).
11. [ ] Fence (`EGL_KHR_fence_sync`) instead of synchronous readback and
    dmabuf for `wlr-layer-shell`.
