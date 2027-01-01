# Luna Terminal — a terminal on libLuna

`luna-terminal` is a terminal emulator built exclusively on libLuna — **no GTK,
Qt or VTE**. There is no privileged layer: the application opens a
pseudoterminal, starts the user's shell and draws a character grid with a
monospace font.

![Luna Terminal](images/luna-terminal.png)

## How it works

```
luna-terminal ── fork/exec ──> $SHELL (PTY slave)
      │                              │
      │  read (wątek)  <─────────────┘
      │  write (klawisze, wklejanie, DSR/DA)
      └── parser VT → siatka znaków → libluna-render → Selene
```

| Module | Responsibility |
| --- | --- |
| `apps/luna-terminal/src/pty.rs` | `posix_openpt`/`grantpt`/`unlockpt`, `fork`, `setsid`, `TIOCSCTTY`, `execve`, reader thread, `TIOCSWINSZ` |
| `apps/luna-terminal/src/term.rs` | cell grid, scrollback (2000 lines), VT100/xterm parser, SGR, alternate mode, DSR/DA, selection text |
| `apps/luna-terminal/src/ui.rs` | title bar and tabs, ANSI palette, text run rendering, selection, cursor, Settings window |
| `apps/luna-terminal/src/prefs.rs` | settings: scheme, palette preset, colours, font size, cursor shape (`terminal.conf`) |
| `apps/luna-terminal/src/app.rs` | event loop, tabs, keyboard map, clipboard, window title, handling process exit |

Font: `TextEngine::mono()` (`libluna-render`) — Adwaita Mono → DejaVu Sans Mono →
Noto Sans Mono. The platform creates the renderer with this engine after
`AppConfig::monospace(true)`.

## Selection and clipboard

- **Dragging** with the left button selects text; the selection is drawn under
  the text with a semi-transparent accent background.
- **Double click** selects a word (a string without spaces — handy for paths and
  URLs), **triple click** — the whole line, `Shift+click` extends the
  selection.
- **`Ctrl+Shift+C`** copies the selection to the system clipboard
  (`wl_data_device`), **`Ctrl+Shift+V`** pastes. Pasting respects
  `bracketed paste` (`?2004`), so the shell and editors do not execute the pasted
  text immediately.
- **Middle mouse button** pastes the clipboard (like in X11 terminals).
- Lines are joined with `\n` and trailing spaces are trimmed.

```mermaid
flowchart LR
    A[Ctrl+Shift+C] --> B[Frame::copy_to_clipboard]
    B --> C[wl_data_device selection]
    D[Ctrl+Shift+V] --> E[Frame::paste_from_clipboard]
    E --> F[wątek luna-paste czyta schowek]
    F --> G[Event::Paste]
    G --> H[zapis do PTY]
```

Reading the clipboard happens in the background — the frame is not blocked, and
the text comes back as `Event::Paste` in one of the following frames.

## Tabs

- **`Ctrl+Shift+T`** — new tab (new PTY, same grid size), **`Ctrl+Shift+W`** —
  close the active one; the last tab closes the window.
- **`Ctrl+Tab` / `Ctrl+Shift+Tab`**, **`Ctrl+PageUp` / `Ctrl+PageDown`** and
  **`Alt+1…9`** switch tabs.
- **`Ctrl+Shift+N`** opens a new terminal window.
- The tab bar appears when there is more than one tab; clicking selects a tab,
  `×` closes it, the mouse wheel scrolls an overflowing bar. The `+` button
  next to the bar creates a new tab.
- The window title and tab label come from OSC 0/2 of the active program.

## Settings and colour scheme

**`Ctrl+,`** or the gear icon on the title bar opens the Settings window:

| Setting | Values |
| --- | --- |
| Colour theme | `System`, `Light`, `Dark` — independent of the environment theme |
| Palette | `Luna`, `Solarized`, `Tango` (16 ANSI colours + background/text/cursor) |
| Font size | 8–32 (`−`/`+` buttons, also `Ctrl++`, `Ctrl+-`, `Ctrl+0`) |
| Cursor shape | `Block`, `Underline`, `Bar` |
| Background / text colour / cursor | cyclic choice of preset colours (“Default” = from the palette) |

Settings are saved immediately to `$XDG_CONFIG_HOME/luna/terminal.conf` (or
`~/.config/luna/terminal.conf`). The file can be edited by hand:

![Terminal settings](images/luna-terminal-settings.png)

```ini
# luna-terminal
scheme=system        # system | light | dark
preset=luna          # luna | solarized | tango
font_size=14
background=0         # indeks koloru tła (0 = z palety)
foreground=0
cursor=0
cursor_shape=block   # block | underline | bar
```

## Supported sequences

- **Cursor:** CUP/HVP, CUU/CUD/CUF/CUB, CNL/CPL, CHA, VPA, save/restore (`ESC 7/8`, CSI `s/u`).
- **Erasing:** ED (`J` 0/1/2/3), EL (`K` 0/1/2), ECH (`X`).
- **Editing:** ICH (`@`), DCH (`P`), IL (`L`), DL (`M`), SU/SD (`S`/`T`).
- **SGR:** 0, 1, 2, 3, 4, 7, 8, 22–24, 27, 28, 30–37, 39, 40–47, 49, 90–97, 100–107,
  `38;5;n`, `48;5;n`, `38;2;r;g;b`, `48;2;r;g;b`.
- **Private modes:** `?1` (application cursor keys), `?7` (autowrap), `?25` (cursor),
  `?47`/`?1047`/`?1049` (alternate screen), `?2004` (bracketed paste).
- **OSC:** 0/2 — window title (BEL or `ESC \`).
- **Responses:** DSR `CSI 5n`/`6n`, DA `CSI c`.
- **Scroll region:** DECSTBM (`CSI r`), index/reverse index (`ESC D`/`ESC M`).
- **UTF-8:** incremental decoding; wide characters (CJK/emoji) occupy 2 columns,
  combining characters are appended to the previous cell.

## Keyboard

| Key | Action |
| --- | --- |
| letters/digits/characters | sent as UTF-8 (`KeyEvent.text`) |
| `Ctrl+A`…`Ctrl+Z`, `Ctrl+[ \ ] ^ _`, `Ctrl+Space` | control codes 0x01–0x1f |
| `Alt+key` | `ESC` + character |
| arrows, Home/End, Insert/Delete, PageUp/PageDown, F1–F12 | xterm sequences (SS3 in application mode) |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | copy / paste |
| `Ctrl+Shift+T` / `Ctrl+Shift+W` / `Ctrl+Shift+N` | new tab / close tab / new window |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+PageUp/Down`, `Alt+1…9` | switching tabs |
| `Ctrl+,` | Settings |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | font size |
| `Shift+PageUp` / `Shift+PageDown` | history (3/4 screen) |
| `Shift+Home` / `Shift+End` | start / end of history |
| mouse wheel | history (3 lines per “notch”); over the tab bar it scrolls the bar |
| any key while browsing history | return to the bottom |

`Escape` **does not close the window** (`escape_to_exit(false)`) — it goes to the
program (e.g. leaving insert mode in `vim`). The window closes with the `✕`
control on the title bar or when the process exits (450 ms by default). Tabs
whose process has exited close by themselves, unless `LUNA_TERMINAL_HOLD=1` is
set.

## Running

```bash
luna-terminal                 # $SHELL (domyślnie /bin/sh)
luna-terminal -e htop         # dowolne polecenie
luna-terminal --              # to samo co -e
luna-terminal --prefill /ścieżka/plik.txt   # wpisuje tekst w prompt po starcie
```

| Variable | Meaning |
| --- | --- |
| `LUNA_TERMINAL_FONT_SIZE` | font size 8–32 (default 14, overrides the saved setting) |
| `LUNA_TERMINAL_CMD` | command instead of the shell, run through `sh -c` |
| `LUNA_TERMINAL_HOLD=1` | do not close the window when the process exits |
| `LUNA_FONT_MONO`, `LUNA_FONT_MONO_BOLD` | custom monospace font files |

The child gets `TERM=xterm-256color`, `COLORTERM=truecolor`, `LUNA_TERMINAL=1`
and the inherited environment; the working directory is `$HOME`.

## Installation

```bash
sudo ./scripts/install.sh --prefix /usr
```

The installer places `luna-terminal` and the `eu.luna.Terminal.desktop` entry
(category `System;TerminalEmulator;`, icon `utilities-terminal`).

Preview without a compositor and without a PTY:

```bash
cargo run --manifest-path apps/luna-terminal/Cargo.toml --bin preview   # → docs/images/luna-terminal.png
```

## Limitations

- No reflow on resize — wrapped lines are not recalculated (like in many classic
  terminals); content is truncated/extended.
- No mouse reporting (`?1000`/`?1006`) and no drag & drop — selection and
  clipboard work, but fullscreen applications do not receive mouse events.
- No OSC 8 hyperlinks and no kitty/sixel images.
- Italic is parsed (SGR 3), but the text engine only has a regular/bold variant.
- Scrollback: 2000 lines; a cell holds a `String`, so memory usage is higher than
  in terminals with 64-bit cells.
- Background/text/cursor colour is chosen from preset sets (no arbitrary colour
  picker); custom values would require extending the configuration format.
