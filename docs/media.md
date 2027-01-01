# Luna Media (`luna-media`)

The Luna environment's image, RAW file, video and PDF viewer, built on libLuna
(`libluna-platform` + `libluna-widgets`), without GTK. PNG/JPEG/SVG images and GIFs
(including animated ones) are decoded natively, RAWs show the embedded preview,
and the remaining formats and videos — through `ffmpeg`. PDF pages are rendered by poppler. Sound
goes to PipeWire/PulseAudio via `pw-play` (or `paplay`).

![Gallery](images/luna-media.png)

## What already works

**Gallery**
- directory scanning (images, RAWs, videos and PDFs, without hidden files), natural
  sorting (`IMG_2` before `IMG_10`);
- a tile grid with **thumbnails computed in the background** (two threads, a
  cache) — videos get a frame at 0.5 s, PDFs get the first page, and RAWs get the
  embedded preview; exotic images are converted by ffmpeg;
- double-click / `Enter` opens the preview, arrows move the selection,
  `Backspace` goes back to the parent directory;
- a sidebar with XDG places (home directory, Pictures, Videos, Downloads, Desktop),
  path breadcrumbs and a details panel (`I`);
- **folder bar** under the title bar: clicking a subdirectory enters it
  (`Ctrl+↓` enters the first one, `Ctrl+↑` goes back);
- a status bar with the number of images, videos and documents, the total size and the
  selection position.

**Image preview**
- fit to window, zoom with `+`/`-` and the mouse wheel, panning by dragging,
  `0` = fit, `1` = actual size, double-click toggles between the two;
- **animated GIFs** play on their own (frame delays and loop from the file),
  and the status bar shows the frame number ("frame 3/15"); the decoder is built in,
  so it works without `ffmpeg`; a memory limit (128 MiB) and a frame limit (600) protect
  against huge animations — frames are scaled when necessary;
- previous/next file (`←`/`→`, arrows at the edges), playlist wrapping;
- slideshow (`S` or `Space`) with an interval from the configuration; skips videos;
- the details panel shows dimensions and the path.

**Video player**
- `ffmpeg` decodes frames (RGBA, fixed 30 fps, max 1024×576) with the `-re` option, so
  the pace matches the material; the application keeps **only the latest** frame and skips
  late ones, so the picture does not fall behind the sound even when drawing
  is slower than 30 fps; `ffprobe` provides dimensions, duration and codec;
- `Space` (or a click on the image) — pause/play, `←`/`→` — previous/next
  file, `PgUp`/`PgDn` — ±10 s, `Home`/`End` — start/end, `M` — mute;
- a playback bar (`MediaControls`): play/pause, position, times; clicking the bar
  seeks; after pausing, the frame is refreshed for the new position;
- audio is a separate `ffmpeg | pw-play` pipeline (fallback: `paplay`) and starts
  together with the picture; seeking restarts both pipelines, so they do not drift apart;
- a video opens with autoplay, respecting the remembered mute state.

**PDF**
- poppler (`pdfinfo` + `pdftocairo`) counts pages and renders them in the background up to 2200 px;
  `PgUp`/`PgDn`, `↑`/`↓`, `Space` and `Home`/`End` change the page,
  and the `‹`/`›` buttons in the bottom bar are inactive at the ends;
- the "Page 2 / 10" counter is in the top-right corner; zoom and panning work
  as for images; the tile thumbnail is the first page;
- **text layer**: `Shift` + drag selects words (also after zoom),
  `Ctrl+C` copies the selection, `Ctrl+A` selects the whole page, and the menu has
  "Copy page text" — requires `pdftotext` from poppler;
- `←`/`→` still switch files (the playlist), not pages.

![PDF preview](images/luna-media-pdf.png)

**Camera RAW**
- CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF, SRW and related;
- we read the **largest valid JPEG preview** embedded in the file (no demosaicing),
  and when it is too small — we automatically run a full demosaic via `dcraw_emu`;
- the **"Develop RAW at full quality"** menu item forces a full development even when
  the preview is enough for the gallery; the result is in sRGB with the camera's white balance.

**Integration**
- the title bar is libLuna's `HeaderBar` — in its `content` area sit ready-made
  widgets: `Button` (back/up), `PathBar` (breadcrumbs), `ToggleButton`
  (details) and `MenuButton` (the `☰` menu); the application does not draw a second bar;
- launching with a file (`luna-media photo.jpg`) opens it in the preview,
  and the rest of the media in that directory becomes the playlist;
- launching with a directory opens the gallery;
- the `☰` menu: open in default application, open directory in Luna Files, copy
  path, details, About;
- `Escape` closes the preview (returns to the gallery), and in the gallery — the window.

## Formats and dependencies

| Kind | Support |
|---|---|
| PNG, JPEG, SVG | natively (`tiny-skia`, `jpeg-decoder`, `resvg`) |
| GIF (with animation) | natively (a built-in decoder in `gif.rs` — no `ffmpeg`) |
| WebP, BMP, TIFF, AVIF, HEIC, ICO, JXL | via `ffmpeg` (first frame) |
| Camera RAW (CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF, SRW…) | embedded JPEG preview + full demosaic via `dcraw_emu` (LibRaw) |
| PDF | `pdfinfo` + `pdftocairo` (render), `pdftotext` (text layer) |
| MP4, MKV, WebM, AVI, MOV, OGV, FLV, WMV, MPEG, TS, 3GP | `ffmpeg` + `ffprobe` |
| audio | `pw-play` (PipeWire) or `paplay` (PulseAudio) |

Poppler is usually the `poppler` package (PaganOS/Arch) or `poppler-utils`
(Debian/Ubuntu); `dcraw_emu` (LibRaw) is needed for full RAW demosaicing,
but without it embedded JPEG previews still work.

Without `ffmpeg`/`ffprobe` the gallery still shows PNG/JPEG/SVG/GIF thumbnails (with animation),
but videos and exotic images report a readable error instead of crashing. Without poppler, PDFs
show a message about the missing `pdfinfo`/`pdftocairo`. This is a deliberate decision
as in Luna Files (archives via `bsdtar`/`7z`): we do not link against libav or libpoppler.

## Architecture

| File | Role |
|---|---|
| `model.rs` | format detection, directory scanning, natural sorting, formatting |
| `places.rs` | XDG directories and sidebar places |
| `prefs.rs` | persistent settings (`muted`, `slideshow_secs`, `last_dir`) |
| `decode.rs` | image decoding (natively/ffmpeg), RAW (embedded JPEG) and PDF pages |
| `gif.rs` | native GIF decoder: LZW, palettes, transparency, interlacing, disposal, animation |
| `thumb.rs` | background thumbnail queue with a cache |
| `video.rs` | `ffprobe`, `ffmpeg` pipelines, player, pause/seeking, audio |
| `app.rs` | state, navigation, preview, slideshow, frame loop |
| `ui.rs` | layout, `HeaderBar` with libLuna widgets, drawing, input handling |

## Shortcuts

| Shortcut | Gallery | Preview |
|---|---|---|
| `←` `→` `↑` `↓` | selection | previous/next |
| `Enter` / `Space` | open | play/pause (video) / slideshow (image) |
| `Backspace` | up one directory | back to the gallery |
| `Ctrl+↑` / `Ctrl+↓` | up / first subdirectory | — |
| `+` `-` `0` `1` | — | zoom in / out / fit / 1:1 |
| `S` | — | slideshow |
| `M` | — | mute sound |
| `PgUp` `PgDn` | scroll by a page | ±10 s (video) / change page (PDF) |
| `↑` `↓` | selection | file / change page (PDF) |
| `Home` `End` | first/last | start/end of video or PDF page |
| `Space` | open | play/pause (video) / slideshow (image) / next page (PDF) |
| `Shift` + drag | — | selecting PDF text |
| `Ctrl+C` / `Ctrl+A` | — | copy selection / select whole page (PDF) |
| `I` | details | details |
| `F5` / `F9` | refresh / sidebar | refresh |
| `F11` / `F` | maximize | maximize |
| `O` | open externally | open externally |

## Tests and preview

```sh
cd apps/luna-media
cargo test                      # bez okna: model, dekodowanie, UI, prefs
cargo test -- --ignored         # prawdziwy potok ffmpeg (generuje krótki klip)
cargo run --bin preview         # docs/images/luna-media*.png
```

The playback test (`plays_and_seeks_a_generated_clip`) is marked `#[ignore]`
because it requires `ffmpeg` and `ffprobe`; we do not run it in a regular `cargo test`.

## Limitations / next steps

- GIF animation has no pause/frame seeking — playback follows the delays
  from the file (it can only be stopped by closing the file preview).
- EXIF orientation in JPEG is ignored (the `ffmpeg` path respects it).
- RAW defaults to the embedded preview; full demosaicing is available automatically
  for small previews and from the "Develop RAW at full quality" menu.
- PDF is rasterized (2200 px on the longer side by default); text can be selected
  and copied (Shift+drag, also after zoom), but there is no search yet.
- No volume control (mute only), no subtitles and no audio track selection.
- In-memory video decoding is limited to 1024×576; with 4K sources the picture
  is scaled (4K TVs will get window-sized decoding later).
