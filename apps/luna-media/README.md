# Luna Media (`luna-media`)

A viewer for images, RAWs, videos, audio files and PDFs for the Luna environment
on libLuna — a gallery with thumbnails, a preview with zoom and slideshow
(including animated GIFs), a video player with audio, a music player and a PDF
reader with page navigation and text selection.

```sh
cargo run                       # gallery of the Pictures directory (or the last one)
cargo run -- ~/Wideo/film.mp4   # opens the video in the preview
cargo run -- ~/Obrazy           # opens the directory gallery
```

| Support | Method |
|---|---|
| PNG, JPEG, SVG | native |
| GIF (including animated playback) | native (built-in decoder, no ffmpeg needed) |
| WebP, BMP, TIFF, AVIF… | `ffmpeg` |
| RAW (CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF…) | embedded JPEG preview + full `dcraw_emu` demosaicing |
| PDF | `pdfinfo` + `pdftocairo` / `pdftotext` (poppler) |
| videos (MP4, MKV, WebM…) | `ffmpeg` + `ffprobe` |
| audio (MP3, FLAC, OGG/Opus, WAV, M4A/AAC…) | `ffmpeg` + `pw-play` / `paplay` |

Full description of features, shortcuts, architecture and limitations:
[`docs/media.md`](../../docs/media.md).

Headless preview:

```sh
cargo run --bin preview
# → ../../docs/images/luna-media.png, luna-media-viewer.png,
#   luna-media-video.png, luna-media-pdf.png
```

## Screenshots

![Luna Media gallery](../../docs/images/luna-media.png)

![Video player](../../docs/images/luna-media-video.png)

![PDF reader](../../docs/images/luna-media-pdf.png)

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
