# Luna Icons — pastel icon set for the environment

![Luna icon gallery](images/icons.png)

`luna-icons` is libLuna's built-in vector icon set. It is drawn by
`libluna-widgets::paint_icon` on a 24×24 grid, so the icons are sharp at any
size and do not require raster files. The default style is **pastel**:
each family has its own fixed hue, and the shape communicates what the icon is for.

## Principles

- **Shape before color.** A page has a folded corner and text lines, a terminal —
  a window with a prompt, a camera — a lens, an envelope — a flap. Color only reinforces
  recognition; the icon also works in monochrome mode.
- **One palette per family.** Files and directories are buttery, multimedia pink
  and lilac, devices — blue, status — mint, settings — pearly.
- **A shared margin.** Every icon — pastel and monochrome — fits inside
  the same safe area of the 24×24 grid (a margin of about 2 units).
  The `every_icon_keeps_the_same_safe_margin` test enforces this, so new icons cannot
  "stick out" of their family.
- **Controls stay single-color.** Menus, the magnifier, arrows, "×", "−", "□",
  "✓" and "+" do not change hue, so they do not disrupt the bar and buttons.
- **Side panels are monochrome.** Application sidebars (Files, Store,
  Settings, Editor, Media) draw icons as symbols in the text color
  (accent for selection) — regardless of the chosen set. Navigation is
  therefore consistent and does not compete with colored content.
- **Two styles.** `Luna (pastel)` (default) and `Monochrome`. Both use the
  same 24×24 grid, margins and shape language; monochrome draws
  everything in the text color and **skips colored external sets**, so the interface
  is genuinely single-color.
- **External sets.** If a freedesktop set is selected in Settings
  (Papirus, Adwaita…), its PNGs take precedence for application and place icons;
  missing entries are still drawn by Luna.

## Palette

| Role | Fill | Highlight | Outline | Examples |
|---|---|---|---|---|
| Buttery | `#F4BC3F` | `#FFE9A8` | `#8F5B10` | directories, home, star |
| Peach | `#F7A172` | `#FFDFC9` | `#A54B1E` | store, editing, archive |
| Pink | `#F47FA1` | `#FFD5E1` | `#A8345B` | music, games, power |
| Lilac | `#AD8BF0` | `#E6DAFF` | `#5C37AE` | clock, chat, video, moon |
| Blue | `#6FBBF2` | `#D6EDFF` | `#2765A0` | browser, document, code, devices |
| Mint | `#4FCEB9` | `#D0F6EF` | `#167A6B` | terminal, Wi‑Fi, battery |
| Paper | `#ECE5D6` | `#FCFAF4` | `#797584` | pages, printer, photos |
| Pearly | `#96AFEC` | `#E1E9FF` | `#415899` | settings, user, sliders |

## Tile style

Application icons (Files, Store, Terminal, browser, mail, chat, games)
are rounded tiles in a saturated color with a warm white glyph
and a subtle sheen at the top. Place, file type and status icons
remain flat objects in the same palette, so a file list
or panel does not look like a row of buttons.

## Icon meanings

| Icon | What it depicts | Where it is used |
|---|---|---|
| `Files` | a tile with a white folder | file manager, launcher |
| `Terminal` | a tile with a terminal window and the `>_` prompt | terminal, taskbar |
| `Settings` | a gear wheel — the same shape in the panel and the icon pack | Settings, Quick Panel |
| `Home` | a house with a roof, window and door | home directory |
| `Document` | a page with a folded corner and lines | documents, PDF, text |
| `Image` | a photo frame: sun and mountains | images, gallery |
| `Video` | a screen with a play triangle | video, player |
| `Music` | a musical note | audio, player |
| `Archive` | a box with a handle | ZIP, TAR, 7z |
| `Code` | `</>` angle brackets and a slash | editors, source files |
| `Calculator` | a body with a display and keys | calculator |
| `Game` | a gamepad with a D-pad and buttons | games, Steam |
| `Printer` | a printer with a page | printing |
| `Globe` | a globe with continents | browser, network |
| `Mail` | an envelope with a flap | mail |
| `Chat` | a speech bubble with three dots | messengers |
| `Store` | a tile with a white shopping bag and handle | application store |
| `Clipboard` | a board with a page and clip | clipboard, copying files |
| `Clock` | a clock face | time, history |
| `User` | a person silhouette | account, lock screen |
| `Wifi`, `Volume`, `Battery`, `Power`, `Bluetooth` | device status | panel, OSD |
| `Monitor`, `Screenshot`, `Sliders` | system settings | Settings, Quick Panel |
| `Brightness`, `Moon`, `Auto` | sun, crescent and a half-and-half circle — light/dark/auto modes | theme switcher, Quick Panel |
| `Play`, `Pause` | playback controls | player |
| `Refresh` | a thick circular arrow with a clear arrowhead — refresh | bars, lists, action buttons |
| `Pin` | a pushpin | launcher, pinned applications |
| `Folder` | a directory outline | project tree, folder chooser |
| `Save` | a floppy disk | saving a document |
| `Undo`, `Redo` | curved arrows left/right | editor, toolbar |
| `Trash` | a waste bin | deleting files |
| `Download` | an arrow into a tray | downloading, installation |
| `Share` | three connected nodes | sharing |

Interface controls (`Menu`, `Search`, arrows, `Close`, `Pin`, `Folder`, `Save`,
`Undo`, `Redo`, `Trash`, `Download`, `Share`) are always drawn
symbolically in the color passed by the caller — even in the pastel theme —
so they do not disappear against cards and buttons.

File type icons in `luna-files` (`folder`, `file`, `Image`, `Music`,
`Video`, `Archive`, `Document`, `Code`, `Text`) use the same palette,
so a file list reads as a coherent set rather than a collection of random
symbols.

## Preview and regeneration

The gallery in both themes is produced by the same code:

```bash
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin icons
# → docs/images/icons.png (góra: motyw jasny, dół: ciemny)
```

The style is switched on the **Icons** page in Settings (`~/.config/luna/icons.conf`:

```ini
theme = luna
icon_set = Luna-Icons
# icon_set = none   # świadomie tylko ikony wektorowe
# theme = monochrome
```

## freedesktop package (PNG + SVG)

The same code can export a full package for **GTK/Qt/KDE** applications —
with sizes 16, 24, 32, 48, 64, 128, 256 and 512 px and the `apps`, `places`,
`mimetypes`, `devices`, `status`, `actions`, `emblems` and `categories` directories:

```sh
make icons
# → assets/icons/Luna-Icons/16x16…512x512/…/*.png
# → assets/icons/Luna-Icons/scalable/…/*.svg
```

In addition to the raster images, a `scalable/` directory is produced with the same icons in SVG
(24×24 grid, `viewBox="0 0 24 24"`). The SVG is generated from **the same scene**
as the PNG, so application bars, the launcher and system icons have identical shapes,
line weights and palette. `index.theme` declares the `scalable/*` directories as
`Type=Scalable` (`MinSize=16`, `MaxSize=512`), so a toolkit will pick
the vector whenever it supports SVG.

The installer copies the whole package to `share/icons/Luna-Icons`, so the "Luna Icons" set
appears in Settings → **Icons** → **External set** and is available
to other toolkits. It is Luna's **default** set — when the package is absent
(e.g. fresh sources without `make icons`), the same drawing is produced as vector art.
Aliases (e.g. `application-pdf` → `text-x-generic`) are symbolic links,
for both PNG and SVG, so the package does not duplicate the same files.

### Application icon library

Besides system icons, the generator also draws a broad library of application icons
in the tile style (drawings in `apps/luna-demo/src/bin/export-icons/art.rs`).
As a result, the launcher and taskbar recognize hundreds of popular programs without
adding them to the public `IconName` enum:

- **Browsers:** Firefox/LibreWolf/Zen/Waterfox, Chromium, Chrome, Brave,
  Vivaldi, Edge, Opera, Tor, Epiphany, Falkon, Qutebrowser, Midori and others.
- **Terminals:** GNOME Terminal, Konsole, Xfce Terminal, Alacritty, kitty, foot,
  WezTerm, urxvt, xterm, Terminator, Tilix, Guake, Sakura, Ghostty and others.
- **Editors and IDEs:** VS Code, VSCodium, Zed, Neovim, Vim, Emacs, Sublime Text,
  Kate, Geany, gedit, Mousepad, Xed, FeatherPad, Bluefish, Arduino IDE and others.
- **File managers, multimedia, office, communication, tools and games:**
  Nautilus, Thunar, Dolphin, GIMP, Inkscape, Krita, VLC, mpv, Spotify,
  LibreOffice, Zathura, Calibre, Thunderbird, Telegram, Discord, Signal,
  GParted, KeepassXC, Steam, Lutris, Prism Launcher and so on.

Each entry is exported under its name from the `.desktop` file (e.g.
`firefox-esr`, `org.gnome.Nautilus`, `kitty`, `com.spotify.Client`), and the scalable
versions go to `scalable/apps/*.svg`.

### Icons for bars and buttons

File names follow freedesktop, so it is enough to reference an icon name
(e.g. `folder`, `utilities-terminal`, `preferences-system`, `view-refresh`) —
the application gets an SVG from `scalable/` and picks the size itself. Theme modes have a
complete set: `display-brightness` (light), `weather-clear-night` (dark)
and `theme-auto` (automatic). In libLuna code, the same effect is provided by
`paint_icon` / `paint_named_icon`, which draw an identical shape without loading
a file.

### Applications outside the set

The launcher and taskbar do not force Luna's icon for an unknown application. If
`Luna-Icons` has no entry (e.g. `gparted`, `darktable`, `net.lutris.Lutris`),
libLuna looks for the **original icon** in `hicolor`, then in the other
installed themes, and finally in `pixmaps`. Both PNG and
SVG are supported — the latter (e.g. `org.gnome.Adwaita1.Demo`, `org.gtk.Demo4`, Papirus)
are rasterized by `resvg`. Only when nothing is found does it draw a generic
vector icon. High-contrast themes are skipped, so black-and-white
variants do not end up in the colorful launcher.
