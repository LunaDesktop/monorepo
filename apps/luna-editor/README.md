# Luna Editor (`luna-editor`)

A lightweight text and code editor for the Luna environment, built exclusively on libLuna.
Syntax highlighting is drawn by `CodeView` from `libluna-widgets`, and tabs by
`TabBar` in the headerbar.

## Features

- languages: Rust, TOML, JSON, Markdown, Shell, C, C++, Python, HTML/XML, CSS,
  JavaScript/TypeScript, PHP and YAML (by extension),
- tabs for multiple files, `●` for unsaved changes, close with `✕`,
- a built-in file manager for "Open", "Save as…" and "Open folder",
- project panel with a directory tree and file preview (`Ctrl+B`),
- tree context menu: open, new file/folder, rename, delete,
  refresh — plus arrow-key navigation, `Enter`, `F2` and `Delete`,
- renaming and deleting update the open tabs,
- line numbers, current line, scrolling on both axes, soft tabs,
- selection, clipboard, undo/redo, auto-indent,
- `Ctrl+F` (find), `Ctrl+H` (find and replace), `Ctrl+G` (go to line), `Ctrl+O`/`Ctrl+S`/`Ctrl+Shift+S`,
- `Ctrl+W` closes a tab, `Ctrl+Tab` switches tabs,
- app settings (`Ctrl+,`): tab width, auto-indent, hidden
  files, build folders, project panel at startup and autosave — saved in
  `~/.config/luna/editor.conf`,
- context menu (RMB) in the text area and on a file tab (clipboard,
  selection, undo/redo, copying the path/name, closing the tab),
- LF/CRLF and BOM preservation, atomic saving, protection against binary and
  oversized files,
- dialogs and notifications without a GTK dependency,
- **plugins installed from GitHub** (`Plugins…` menu, `Ctrl+Shift+P`):
  external processes with a `plugin.conf` manifest, without embedding code
  in the Editor. The first official plugin is **AI Writer** (Gemini, OpenAI,
  Claude, DeepSeek, OpenRouter, Mistral, Groq, Ollama). Developer documentation:
  [`../../docs/plugins.md`](../../docs/plugins.md).
- **file dropping** in the window: files open in tabs, and a directory
  becomes the project (panel on the left),
- **AI assistant chat panel** (`Ctrl+Shift+A`, only with a plugin
  declaring `chat = true`): the assistant sees the project structure, the contents of small files
  and the active document, and during a conversation it can read and write files. Changes
  appear immediately in the editor; buffers with unsaved changes are
  protected from being overwritten.

## Running

```sh
cargo run -- plik.rs
cargo run -- --line 42 plik.rs
```

## Screenshots for documentation

![Luna Editor](../../docs/images/luna-editor.png)

![Luna Editor dark theme](../../docs/images/luna-editor-dark.png)

![Luna Editor project panel with preview](../../docs/images/luna-editor-workspace.png)

![Luna Editor plugins](../../docs/images/luna-editor-plugins.png)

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
© 2026 Luna Project.
