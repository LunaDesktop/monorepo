# AI Writer — a plugin for Luna Editor

An AI agent for the Luna Editor: it writes new content, continues a document, improves
and summarizes a selection, and translates text. It also has an **agent chat panel**
that sees the project and can read and write files. It supports Gemini,
OpenAI (ChatGPT), Anthropic (Claude), DeepSeek, OpenRouter, Mistral, Groq and
a local Ollama.

## Installation

In the Editor: **menu ☰ → Plugins… → paste the repository URL → Install**.

```
https://github.com/LunaDesktop/luna-editor-ai-writer
```

Requirements: `python3` and `curl` (or `wget`) and `tar` — the installer downloads the
archive from GitHub.

## Configuration

**Plugins… → AI Writer → Settings**:

| Field | Description |
|---|---|
| LLM provider | `Gemini`, `ChatGPT (OpenAI)`, `Claude (Anthropic)`, `DeepSeek`, `OpenRouter`, `Mistral`, `Groq`, `Ollama` |
| Model | **list fetched from the API** after clicking — chosen from a searchable popup |
| API key | the key of the selected provider (not required for `Ollama`) |

After entering the key, click the **Model** field — the plugin will fetch the list of models
available for that key and show it in a searchable popup. The list is
refreshed when the key or provider changes.

Default models (when the provider does not return a list):

The key is stored **locally** in
`~/.config/luna/editor/plugins/ai-writer.conf` with permissions `0600` and sent
only to the selected API provider. The plugin does not collect any data.

Default models:

| Provider | Default model |
|---|---|
| Gemini | `gemini-2.0-flash` |
| OpenAI | `gpt-4o-mini` |
| Anthropic | `claude-3-5-sonnet-latest` |
| DeepSeek | `deepseek-chat` |
| OpenRouter | `openai/gpt-4o-mini` |
| Mistral | `mistral-large-latest` |
| Groq | `llama-3.3-70b-versatile` |
| Ollama | `llama3.2` (locally, `http://localhost:11434`) |

## Commands

After installation, the commands are available in the **Editor's main menu** (the
"AI Writer" section) and in the **Plugins…** manager.

| Command | Context | Result |
|---|---|---|
| **Ask AI…** | whole document | answers the typed question/instruction at the cursor position |
| **Write text…** | whole document | inserts the generated content at the cursor position |
| **Continue writing** | whole document | appends the continuation at the cursor position |
| **Improve selection** | selection | replaces the selection with an improved version |
| **Translate selection…** | selection | replaces the selection with a translation |
| **Summarize selection** | selection | inserts a summary |

## Agent chat

The plugin declares `chat = true`, so a **chat panel** appears in the Editor
(chat icon in the header, `Ctrl+Shift+A`). This is agent mode: the model sees the project
structure, the contents of small files and the active document, and during the conversation it can use
tools:

| Tool | Purpose |
|---|---|
| `read_file` | read a file |
| `list_dir` | list a directory's contents |
| `search` | search for text in the project |
| `write_file` | save a whole file |
| `create_file` | create a new file (error if it exists) |
| `delete_file` | delete a file |

The Editor executes the tools and returns the results to the model (up to 6 steps per turn),
so tasks such as "add tests to `src/main.rs`" or "fix typos in the
README" happen on real files. Writing to a file with unsaved
changes is rejected, and all paths must lie within the project
directory.

The model is asked to respond in JSON (`{"text": …, "tool_calls": […]}`),
but a plain text response also works — in that case it ends the turn.

## How it works

The plugin is an ordinary program. The Editor passes it:

- `LUNA_PLUGIN_ACTION` — the command identifier (`write`, `continue`, …),
- `LUNA_PLUGIN_INSTRUCTION` — the text entered in the command window (if any),
- `LUNA_PLUGIN_PATH`, `LUNA_PLUGIN_LANGUAGE` — the document's path and language,
- `LUNA_SETTING_PROVIDER`, `LUNA_SETTING_MODEL`, `LUNA_SETTING_API_KEY` —
  settings from the manifest and configuration file,
- the context content on standard input.

The result (plain text) goes to standard output. Errors are printed to
standard error — the Editor shows them in an alert window.

## License

GPL-3.0-or-later. © 2026 Luna Project.
