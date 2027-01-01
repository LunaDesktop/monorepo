# Luna Editor Plugins — Developer Documentation

The editor **does not ship plugins built in**. A plugin is a separate program
installed from the outside (e.g. from GitHub) into the user's directory. This
lets you write it in any language and develop it without rebuilding the Editor.

The first official plugin is **AI Writer** — an AI agent for writing, editing,
translating and summarizing text (Gemini, OpenAI, Claude, DeepSeek, OpenRouter,
Mistral, Groq, Ollama). Repository:
<https://github.com/LunaDesktop/luna-editor-ai-writer>.

![Plugin manager in Luna Editor](images/luna-editor-plugins.png)

## Installation

In the Editor, open **menu ☰ → Plugins…** and paste the address:

```
https://github.com/<owner>/<repo>
```

The installer:

1. downloads the `main` archive (or `master` if it does not exist) via `curl`
   or `wget`, or a direct `.tar.gz` archive URL,
2. extracts it with `tar`,
3. looks for the `plugin.conf` file (up to 3 directory levels),
4. copies the plugin directory to
   `$XDG_DATA_HOME/luna/editor/plugins/<id>/`
   (by default `~/.local/share/luna/editor/plugins/<id>/`).

Required system tools: `curl` (or `wget`) and `tar`.

A plugin is removed with the **Remove** button in the manager. Settings
(including API keys) are stored separately in
`$XDG_CONFIG_HOME/luna/editor/plugins/<id>.conf` with `0600` permissions.

After installation, the plugin's commands are also available **in the Editor's
main menu** (a section named after the plugin), next to the `Plugins…` manager.

## `plugin.conf` manifest

The file must be in the repository root (or in a subdirectory — the installer
finds it up to 3 levels deep). The format is line-based: `key = value`,
comments start with `#`.

```ini
id = example
name = Example plugin
version = 0.1.0
author = Twoje imię
description = Krótki opis widoczny w menedżerze wtyczek.
entry = plugin.py
interpreter = python3

command = hello|Przywitaj się||selection|insert
command = write|Napisz tekst…|prompt|document|insert

setting = tone|Ton wypowiedzi|select|neutralny,formalny,swobodny|neutralny
setting = api_key|Klucz API|secret||
```

### Manifest keys

| Key | Required | Description |
|---|---|---|
| `id` | yes | Unique identifier: letters, digits, `.`, `_`, `-` |
| `name` | no | Display name (defaults to `id`) |
| `version` | no | Version shown in the manager |
| `author` | no | Author |
| `description` | no | Description in the manager |
| `entry` | yes | Program relative to the plugin directory |
| `interpreter` | no | E.g. `python3`, `node`, `sh`. Without it the file must be executable |
| `command` | yes (≥1) | Command visible in the UI (required unless the plugin only has `chat`) |
| `chat` | no | `chat = true` — the plugin supports the chat panel (see below) |
| `setting` | no | Configuration field |

### `command = id|title|prompt|context|output`

| Field | Values | Meaning |
|---|---|---|
| `id` | text | Passed as `LUNA_PLUGIN_ACTION` |
| `title` | text | Button label (Polish characters are allowed) |
| `prompt` | `prompt` or empty | `prompt` = ask for an instruction first |
| `context` | `document`, `selection`, `none` | What goes to standard input |
| `output` | `insert`, `replace_selection`, `replace_document`, `append` | What to do with the result |

- `insert` — insert at the cursor position (replaces the selection),
- `replace_selection` — replace the selection; with no selection, insert at the cursor,
- `replace_document` — replace the entire document content,
- `append` — append at the end of the document.

### `setting = key|label|type|options|default`

| Type | Description |
|---|---|
| `text` | Plain text field |
| `secret` | Masked field (e.g. API key) |
| `select` | Selection list; options separated by commas |
| `models` | List fetched from the plugin on click (e.g. LLM models); shown in a popup with search |

For the `models` type the plugin receives the `__list_models__` action and should
print model identifiers **one per line** to standard output. The editor shows
them in a popup with filtering and scrolling; the selected model is saved to the
settings.

Values are passed to the process as `LUNA_SETTING_<KEY>` variables (uppercase,
non-alphanumeric characters replaced with `_`). Example: `api_key` →
`LUNA_SETTING_API_KEY`.

## Launch protocol

The editor runs the program in the plugin directory and passes:

| Variable | Meaning |
|---|---|
| `LUNA_PLUGIN_ID` | plugin `id` |
| `LUNA_PLUGIN_ACTION` | `id` of the selected command |
| `LUNA_PLUGIN_INSTRUCTION` | Text entered in the command dialog (may be empty) |
| `LUNA_PLUGIN_PATH` | Document path (may be empty for a new file) |
| `LUNA_PLUGIN_LANGUAGE` | Document language, e.g. `Rust`, `Markdown`, `Plain` |
| `LUNA_SETTING_*` | Setting values from the manifest and configuration |

Additionally, when the user clicks a `models` field, the editor runs the plugin
with `LUNA_PLUGIN_ACTION=__list_models__` (with no data on stdin) and expects a
list of models — one per line. This is an action reserved by the plugin system.

**Standard input** contains the context selected in the manifest (the whole
document, the selection, or nothing). The plugin should read stdin first.

**Standard output** is the result — plain text to insert. The editor ignores
trailing newline characters for `insert`/`replace_selection`.

**Standard error** and a non-zero exit code mean an error; its content is
shown to the user in an alert dialog.

Plugins run with the user's privileges. There is no sandbox — install only
trusted repositories.

## Chat panel (agent)

A plugin declaring `chat = true` gets a **chat panel** in the editor (chat icon
button in the header, shortcut `Ctrl+Shift+A`). The panel is shown only when
such a plugin is installed.

The panel has its own **model selector** (for a `setting = …|models|` field) and
a settings gear for the plugin — configuration is available without the
`Plugins…` manager. The model list is fetched with the `__list_models__` action
and filtered in the popup.

A conversation uses the reserved `__chat__` action. The editor calls the plugin
repeatedly (agent loop, up to 6 steps by default): after each response with
`tool_calls` it executes the tools, appends their results to the history and
calls the plugin again.

### What the plugin receives (stdin, JSON)

```json
{
  "version": 1,
  "workspace": {
    "name": "mojprojekt",
    "root": "/home/ula/mojprojekt",
    "files": [{ "path": "src/main.rs", "size": 812 }],
    "contents": [{ "path": "src/main.rs", "text": "fn main() {}\n" }]
  },
  "file": {
    "path": "src/main.rs",
    "language": "Rust",
    "content": "…",
    "selection": "…"
  },
  "messages": [
    { "role": "user", "content": "dodaj testy" },
    { "role": "assistant", "content": "Sprawdzam pliki" },
    { "role": "tool", "content": "[read_file src/main.rs]\nfn main() {}" }
  ],
  "tools": ["read_file", "list_dir", "search", "write_file", "create_file", "delete_file"]
}
```

- `workspace.files` — up to 400 project files (excluding `target`,
  `node_modules` and hidden directories);
- `workspace.contents` — contents of small files (up to 24 kB each, 48 kB
  total), so the model can see the project right away, without extra calls;
- `file` — the active document together with the selection;
- `messages` — the entire conversation history with `user`, `assistant`, `tool`
  roles. Messages with the `note` role (editor messages) are not sent.

### What the plugin returns (stdout, JSON)

```json
{
  "text": "Dopisuję testy do src/main.rs",
  "tool_calls": [
    { "tool": "read_file", "path": "src/main.rs" },
    { "tool": "write_file", "path": "src/main.rs", "content": "…pełna treść…" }
  ]
}
```

- `text` — shown in the panel (may be empty when there are only tools),
- `tool_calls` — optional; when they are absent, the response is final.

The response may also be plain text (without JSON) — the editor then treats it
as the final answer. That is why the model can be asked for JSON, but a plain
response does not break the conversation.

### Tools

| Tool | Arguments | Action |
|---|---|---|
| `read_file` | `path` | File contents (up to 48 kB) |
| `list_dir` | `path` (empty = project directory) | List of directory entries |
| `search` | `query`, `path` (optional) | Up to 20 matches `path:line: content` |
| `write_file` | `path`, `content` | Write the whole file (creates directories) |
| `create_file` | `path`, `content` | As above, but errors when the file exists |
| `delete_file` | `path` | Deletes the file |

Safety rules on the editor side:

- paths must be **relative** and cannot escape the project directory
  (`..` and absolute paths are rejected),
- writing to a file open in the editor with **unsaved changes** is rejected
  (the tool result returns an error, so the model can react),
- after a successful write the editor reloads clean buffers and refreshes the
  file tree,
- `write_file` requires the full file content — there is no "insert fragment"
  operation.

### Minimal example (Python)

```python
import json, os, sys

if os.environ.get("LUNA_PLUGIN_ACTION") == "__chat__":
    request = json.load(sys.stdin)
    last = request["messages"][-1]["content"]
    if "[read_file" in last:
        print(json.dumps({"text": "Gotowe."}))
    else:
        print(json.dumps({
            "text": "Zagladam do README.",
            "tool_calls": [{"tool": "read_file", "path": "README.md"}],
        }))
```

## Minimal example (Python)

`plugin.conf`:

```ini
id = hello
name = Hello
version = 0.1.0
entry = hello.py
interpreter = python3
command = hello|Przywitaj się||document|replace_document
```

`hello.py`:

```python
import os
import sys

context = sys.stdin.read()
action = os.environ.get("LUNA_PLUGIN_ACTION", "")
print(f"Witaj! Akcja: {action}, znaków w dokumencie: {len(context)}")
```

## Minimal example (Shell)

```ini
id = upper
name = Wielkie litery
version = 0.1.0
entry = upper.sh
command = upper|Zamień na wielkie litery||selection|replace_selection
```

```sh
#!/bin/sh
tr '[:lower:]' '[:upper:]'
```

The `upper.sh` file must be executable (`chmod +x`). Alternatively, you can set
`interpreter = sh`.

## Publishing a plugin on GitHub

1. Create a repository with `plugin.conf` in the root directory.
2. Add the entry program and (optionally) a README.
3. The user installs it via the repository URL. The `main` and `master` branches
   are used by default; no releases or tags are needed.
4. Update = reinstall from the same URL (the directory is replaced).

## AI Writer — the first plugin

Installation:

```
https://github.com/LunaDesktop/luna-editor-ai-writer
```

After installation: **Plugins… → AI Writer → Settings** — choose a provider,
model, and enter the API key. The key is stored locally (`0600`) and sent only
to the selected provider.

Supported providers: Gemini, ChatGPT (OpenAI), Claude (Anthropic), DeepSeek,
OpenRouter, Mistral, Groq and local Ollama (no key required).

After you enter the API key, the **Model** field fetches the model list directly
from the provider and opens a popup with search. The **Ask AI…** command lets
you enter any question or prompt and insert the answer into the document.

Commands: **Ask AI…**, **Write text…**, **Continue writing**,
**Fix selection**, **Translate selection…**, **Summarize selection**.

## Troubleshooting

| Symptom | Cause / solution |
|---|---|
| "No plugin.conf found in the archive" | The manifest must be in the repository (up to 3 directory levels) |
| "Failed to download the plugin" | Missing `curl`/`wget`, wrong URL, or a private repo |
| "Failed to run the plugin" | Wrong `interpreter`, missing `python3`, or a non-executable file |
| "Missing API key" (AI Writer) | Fill in the plugin settings |
| The plugin returns nothing | The program must print text to standard output |

See also: [Editor documentation](editor.md), [icon system](icons.md).
