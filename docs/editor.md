# Luna Editor

The Luna environment's lightweight text and code editor — no GTK, no Electron. It draws
with libLuna's own renderer and uses the new **`CodeView`** widget, added
to `libluna-widgets` together with this application.

![Luna Editor](images/luna-editor.png)

![Luna Editor — dark theme](images/luna-editor-dark.png)

![Luna Editor — project panel with preview](images/luna-editor-workspace.png)

![Luna Editor — file context menu](images/luna-editor-tree-menu.png)

![Luna Editor — creating a file in the project panel](images/luna-editor-prompt.png)

![Luna Editor — built-in file manager](images/luna-editor-browser.png)

![Luna Editor — About dialog with text wrapping](images/luna-editor-about.png)

![Luna Editor — application settings](images/luna-editor-settings.png)

![Luna Editor — plugin manager](images/luna-editor-plugins.png)

## Features

- **Syntax highlighting**: Rust, TOML, JSON, Markdown, Shell, C, C++, Python,
  HTML/XML, CSS, JavaScript/TypeScript, PHP and YAML (the language is chosen by the file
  extension). Colors come from the theme (`Theme::syntax`) and can be overridden in
  `.theme` files with `syntax.*` keys.
- **Line numbers**, current line highlighting and **scrolling on both axes**
  (scrollbar thumbs can be dragged; the wheel scrolls vertically, `dx` horizontally).
- **Editing**: insert/delete, mouse and keyboard selection, clipboard,
  `Tab`/`Shift+Tab` (soft tabs of 2/4/8 columns), auto-indent after `{`, `(`,
  `[` and `:` (both behaviors are configurable in Settings).
- **Undo/redo** (`Ctrl+Z`, `Ctrl+Shift+Z`/`Ctrl+Y`) with a 500-step limit.
- **Search** (`Ctrl+F`): highlights the first match, `Enter`/`Shift+Enter`
  moves forward/backward, `Esc` closes the bar.
- **Go to line** (`Ctrl+G`) and a status bar: language, `Ln`/`Col`, LF/CRLF, UTF-8,
  unsaved changes marker.
- **Tabs**: multiple open files, labels in the header bar, `●` next to
  unsaved changes, `✕` closes a tab (with a save prompt),
  `Ctrl+Tab`/`Ctrl+Shift+Tab` switches, `Ctrl+W` closes.
- **Built-in file manager** for "Open", "Save As…" and "Open folder":
  a directory listing (directories first), XDG places (Home, Downloads, Pictures,
  Desktop, `/`) and a file name field — no retyping paths from memory.
- **Project panel (workspace)**: an expandable directory tree, a file preview
  card (binary file detection), double-click opens a file in a tab,
  and an "Open" button in the preview card. Right-click opens a context menu
  (open, new file/folder, rename, delete, refresh),
  and the keyboard supports arrows, `Enter`, `F2` and `Delete`.
  New files are created in the selected directory (or next to the selected file);
  rename and delete also work for open tabs.
- **Files**: open (`Ctrl+O`), save (`Ctrl+S`), "Save As…"
  (`Ctrl+Shift+S`), new file (`Ctrl+N`), save prompts when closing a
  tab or the window. Saving is **atomic** (temporary file + `rename`),
  preserves permissions, line endings (LF/CRLF) and the BOM.
- **Application settings** (`Ctrl+,` or the menu): tab width (2/4/8),
  automatic indentation, showing hidden files, skipping `target`
  and `node_modules`, opening the project panel at startup and **autosave** of files
  after a moment without edits. Preferences are saved to
  `~/.config/luna/editor.conf`.
- **Context menu (RMB)**: in the text area — cut, copy, paste,
  select all, undo, redo and go to line; on a tab (file name) —
  close tab, copy path and copy file name. The tab bar is
  flat, and the active tab has an accent underline.
- **Safety**: binary files, invalid UTF-8 and files larger than
  32 MiB are rejected with a readable message.
- **Plugins**: installed from GitHub (or from a `.tar.gz` archive), run
  as separate processes — not embedded in the Editor. The first official
  plugin is **AI Writer** (Gemini, OpenAI, Claude, DeepSeek, OpenRouter,
  Mistral, Groq, Ollama).
- **Chat panel with an AI assistant** (`Ctrl+Shift+A`): appears only when a
  plugin declaring `chat = true` is installed. The assistant sees the project
  structure, the contents of small files and the active document, and during the
  conversation it can read and write files (`read_file`, `list_dir`, `search`, `write_file`,
  `create_file`, `delete_file`). Changes land on disk, and clean buffers
  refresh immediately; files with unsaved changes are protected.

## Plugins

The **☰ → Plugins…** menu (`Ctrl+Shift+P`) opens the manager: installing from a GitHub
URL, removal, settings and running commands. After installation, the plugin's commands
also appear directly in the main menu (a section named after the plugin),
so there is no need to open the manager every time. A plugin is a directory
with a `plugin.conf` manifest and any program (Python, shell, Rust…)
communicating with the Editor through environment variables and standard
input/output. Full manifest and protocol description:
[`docs/plugins.md`](plugins.md).

Installing AI Writer:

```
https://github.com/LunaDesktop/luna-editor-ai-writer
```

## Assistant chat (agent)

When an AI plugin is installed, a chat icon appears in the header
(`Ctrl+Shift+A`). The panel shows the conversation history, a question field and a
**Send** button. Below the header is a **model selector** (a list fetched from the provider's
API, with search), and the gear next to the plugin name opens its
settings without leaving the chat — no need to look for them in the main menu.
The cursor in the question field blinks (as in the editor) so it is clear you can type.
The conversation is multi-step: the model can ask to read a file,
search the project or save changes, and the Editor runs those tools
and returns the result to the model (at most 6 steps per turn).

What the Editor passes to the plugin:

- a list of up to 400 project files (excluding `target`, `node_modules` and hidden directories),
- the contents of small files (up to 24 kB each, 48 kB total), so the model does not have to
  ask about everything,
- the active document together with the selection,
- the entire conversation history.

Safety: the tools only see files **inside the project directory**
(absolute paths and `..` are rejected), and writing to an open
file with unsaved changes ends with a tool error — nothing is lost without saving.
API keys and plugin settings live in
`~/.config/luna/editor/plugins/<id>.conf` with `0600` permissions; the conversation is
not sent anywhere except to the chosen provider's API.

The protocol (the `__chat__` action, JSON format, tool list) is described
in [`docs/plugins.md`](plugins.md) — using it you can write your own
assistant in any language.

## Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` | new file / open / save |
| `Ctrl+Shift+S` | save as |
| `Ctrl+W` / `Ctrl+Tab` / `Ctrl+Shift+Tab` | close tab / next / previous |
| `Ctrl+B` | show/hide the project panel |
| `Ctrl+Shift+P` | plugin manager |
| `Ctrl+Shift+A` | show/hide the AI chat panel |
| `Ctrl+,` | application settings |
| `F2` / `Delete` | rename / delete the selected project panel item |
| arrows, `Home`/`End`, `Enter`, `Esc` | navigating the project tree (when focused) |
| `Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` | undo / redo |
| `Ctrl+F` / `Ctrl+G` | find / go to line |
| `Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | select all / clipboard |
| `Tab` / `Shift+Tab` | indent / unindent |
| `Enter` | new line keeping the indentation |
| `Home`/`End`, `Ctrl+Home`/`Ctrl+End` | start/end of line or file |
| `PageUp`/`PageDown`, arrows + `Shift` | scrolling and selection |

## Architecture

```
apps/luna-editor/
  src/syntax.rs    # płaskie leksery → Vec<Span>
  src/document.rs  # dokument, ładowanie/zapis, undo/redo, końce linii
  src/workspace.rs # drzewo projektu i podgląd plików
  src/browser.rs   # wbudowany manager plików (otwórz/zapisz/folder)
  src/prefs.rs     # preferencje programu (~/.config/luna/editor.conf)
  src/plugins.rs   # manifest, instalacja z GitHuba, uruchamianie wtyczek
  src/plugin_ui.rs # menedżer wtyczek, ustawienia i okno instrukcji
  src/app.rs       # zakładki, pliki, wyszukiwanie, dialogi
  src/ui.rs        # układ, rysowanie, klawiatura i mysz
  src/bin/editor-render.rs  # zrzuty PNG bez kompozytora
  plugins/ai-writer/        # źródło pierwszej wtyczki (instalowana osobno)
libluna/
  crates/libluna-widgets/src/code_view.rs  # CodeView, Span, TokenKind
  crates/libluna-widgets/src/tab_bar.rs    # zakładki w headerbarze
  crates/libluna-widgets/src/dialogs.rs    # AlertDialog z zawijaniem tekstu
  crates/libluna-core/src/style.rs         # Theme::syntax
```

`CodeView` is a reusable widget (logs, diffs, config preview),
not a private editor view. The application only supplies spans from lexers;
libLuna does the rest — the cursor, selection, gutter, scrolling and mouse hit-testing.

### Limitations

- No view splitting or tab dragging.
- No LSP and no autocompletion; the lexers are deliberately flat (no grammar).
- No drag & drop (the platform does not forward DnD events yet) — files are
  opened via `Ctrl+O`, "Open with" or a command-line argument.
- Search is text-based (no regular expressions and no replace).

## Building and installing

```sh
cd apps/luna-editor
cargo build --release

# instalacja użytkownika (bez roota)
./scripts/install.sh --user --only editor --no-build
```

Documentation screenshots are generated by `editor-render`:

```sh
cargo run --bin editor-render -- --no-workspace ../../docs/images/luna-editor.png
cargo run --bin editor-render -- --no-workspace --dark --lang en ../../docs/images/luna-editor-dark.png
cargo run --bin editor-render -- --folder ../../apps/luna-editor/src --preview syntax.rs ../../docs/images/luna-editor-workspace.png
cargo run --bin editor-render -- --folder ../../apps/luna-editor/src --preview syntax.rs --tree-menu ../../docs/images/luna-editor-tree-menu.png
cargo run --bin editor-render -- --folder ../../apps/luna-editor/src --preview syntax.rs --prompt new-file ../../docs/images/luna-editor-prompt.png
cargo run --bin editor-render -- --no-workspace --browser open ../../docs/images/luna-editor-browser.png
cargo run --bin editor-render -- --no-workspace --about ../../docs/images/luna-editor-about.png
cargo run --bin editor-render -- --no-workspace --settings ../../docs/images/luna-editor-settings.png
cargo run --bin editor-render -- --plugins ../../docs/images/luna-editor-plugins.png
```

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
New libLuna code (`CodeView`, syntax palette) is licensed under MPL-2.0.
© 2026 Luna Project.
