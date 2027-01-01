# Luna Lua Plugins — Developer Guide

Luna has a **Lua 5.4 widget plugin system**. A plugin is a small directory with
a `plugin.json` manifest and a Lua script (`main.lua`). It declares where in the
environment it should appear (`desktop`, `popup-calendar`, `popup-settings`,
`popup-notifications`, `panel`) and returns a declarative widget that the
shell/desktop renders in the active theme.

Example: [`plugins/weather`](../plugins/weather) — a weather widget using Open-Meteo.

## Plugin structure

```text
weather/
├── plugin.json
├── main.lua
├── assets/
│   ├── img/              # ikony/obrazki widgetu (PNG lub SVG)
│   │   ├── cloudy.svg
│   │   ├── humidity.svg
│   │   └── …
│   └── style/            # style widgetu (JSON)
│       ├── widget.json
│       └── popup-settings.json
└── lang/                 # tłumaczenia (JSON)
    ├── en.json
    ├── pl.json
    └── de.json
```

Installation directory: `~/.local/share/luna/plugins/<id>/`.
User configuration: `~/.config/luna/plugins/<id>.json` (it can also be edited
from **Settings → Plugins**).

## `plugin.json` manifest

```json
{
  "id": "weather",
  "name": "Weather",
  "version": "1.0.0",
  "author": "Luna",
  "description": "Current weather from Open-Meteo.",
  "category": "Widgets",
  "entry": "main.lua",
  "placements": ["desktop", "popup-calendar", "popup-settings"],
  "refresh_secs": 900,
  "permissions": ["network"],
  "license": "GPL-3.0-or-later",
  "images": ["screenshots/desktop.png"],
  "settings": [
    {
      "key": "city",
      "type": "text",
      "label": "City",
      "label_key": "settings.city",
      "default": "Warszawa"
    },
    {
      "key": "units",
      "type": "select",
      "label": "Units",
      "default": "metric",
      "options": [
        { "value": "metric", "label": "Metric" },
        { "value": "imperial", "label": "Imperial" }
      ]
    }
  ],
  "i18n": {
    "pl": { "name": "Pogoda", "description": "Pogoda z Open-Meteo.", "category": "Widgety" },
    "en": { "name": "Weather", "description": "Weather from Open-Meteo.", "category": "Widgets" },
    "de": { "name": "Wetter", "description": "Wetter von Open-Meteo.", "category": "Widgets" }
  }
}
```

| Field | Required | Description |
|---|---|---|
| `id` | yes | `[a-z0-9][a-z0-9._-]*`, max 64 characters; identifier and directory |
| `name` | yes | Default name (overridden by `i18n`) |
| `version` | yes | Version, e.g. `1.0.0` |
| `entry` | no | Lua file, defaults to `main.lua` |
| `placements` | yes | List: `desktop`, `panel`, `popup-calendar`, `popup-settings` (alias `popup-quick`), `popup-notifications` |
| `refresh_secs` | no | How often (in seconds) to refresh `render()` (default 300; `render` is cached) |
| `permissions` | no | Allowed: `network` (exposes `luna.http_get`) and `system` (exposes `luna.system()` — read-only metrics from `/proc` and `/sys`) |
| `network_hosts` | no | Optional list of allowed hosts for `luna.http_get` (e.g. `api.open-meteo.com`, `*.open-meteo.com`); requires `network`, max 16 entries. Empty = any public HTTPS host |
| `category` | yes* | In the registry: `Widgets`, `System`, `Media`, `Productivity`, `Development`, `Other` |
| `i18n` | no | Translations of `name`/`description`/`category` for `pl`, `en`, `de`, … |
| `images` | no | List of preview images (max 8; `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`). In the registry they show up as `image_urls` in the catalog |
| `pseudo_app` | no | `true` creates a pseudo-app: a `.desktop` entry in the launcher that opens the plugin's detail window (`luna-plugin-view --plugin <id>`) |
| `app_icon` | no | Icon hint for the pseudo-app (e.g. `weather`); defaults to the plugin `id` |
| `settings` | no | Schema for settings edited in Settings: `key`, `type` (`text`, `number`, `bool`, `select`), `label`, optionally `label_key`, `description`, `description_key`, `default`, `options`, `min`, `max`, `step`, `unit` |
| `style` | no | **Deprecated**: formerly the default widget style; the widget look is now determined by libLuna (see below), and this block is only accepted for compatibility with old plugins |
| `api` | no | Plugin API version; currently `1` |

\* locally `category` can be anything; the `luna.paganlinux.eu` registry accepts
standard categories so that the Store filters work.

## Lua API

The script defines a function:

```lua
function render(ctx)
    return {
        title = "Pogoda",
        subtitle = "Warszawa",
        body = "Bezchmurnie",
        icon = "weather",
        progress = 0.4,
        items = {
            { label = "Wilgotność", value = "55%" },
            { label = "Wiatr", value = "12 km/h" },
        },
    }
end
```

Available in `ctx`:

| Field | Meaning |
|---|---|
| `ctx.locale` | User's language (e.g. `pl`, `en_PL.UTF-8`) |
| `ctx.now` | Unix timestamp (seconds) |
| `ctx.config` | Contents of `~/.config/luna/plugins/<id>.json` as a Lua table |
| `ctx.i18n` | Translation dictionary from the plugin's language files (`en.json`, `pl.json`, …) |
| `ctx.placement` | Render location: `desktop`, `panel`, `popup-calendar`, `popup-settings`, `popup-notifications` or `detail` (in the detail window) |
| `ctx.asset(path)` | Returns the path to an asset: `img/sun.svg` → `assets/img/sun.svg` |
| `ctx.plugin_id` | Plugin identifier |

Available globally: `luna.now`, `luna.locale`, `luna.placement`, `luna.i18n`,
`luna.asset(path)`, `luna.http_get(url)` (only with the `network` permission;
returns the response body, max 1 MiB, 20 s timeout) and `luna.json_decode(text)`
— returns a Lua table (raises an error on invalid JSON, so call it inside
`pcall`).

`luna.http_get` follows a network policy: **HTTPS on port 443 only**, no
credentials in the URL, max 3 redirects and **max 8 requests per render**.
When the manifest has `network_hosts`, only the listed hosts (and their
subdomains) are allowed; without the list — any public host. Private, local,
link-local, CGNAT and loopback addresses (including via IPv4-mapped IPv6) are
blocked, so a plugin cannot probe the machine or the LAN (SSRF).

`luna.system()` (`system` permission) returns a read-only table of metrics —
libLuna reads `/proc`, `/sys` and `statvfs`, and the plugin has no access to
files:

```lua
local s = luna.system()
s.hostname, s.uptime_secs
s.cpu.percent, s.cpu.cores, s.cpu.model, s.cpu.load1..load15, s.cpu.temperature_c
s.memory.total_bytes, s.memory.used_bytes, s.memory.available_bytes, s.memory.percent,
s.memory.swap_total_bytes, s.memory.swap_used_bytes, s.memory.swap_percent
s.disks[i] = { mount, device, filesystem, total_bytes, used_bytes, free_bytes, percent }
s.network.rx_bytes, s.network.tx_bytes, s.network.rx_rate, s.network.tx_rate,
s.network.interfaces[i] = { name, rx_bytes, tx_bytes, rx_rate, tx_rate }
s.gpu[i] = { name, vendor, driver, pci, busy_percent, temperature_c,
             memory_used_bytes, memory_total_bytes }
```

The `percent`/`*_rate` values are computed from sample differences (the first
call waits ~80 ms, subsequent calls within 150 ms return the same result).
Usage example: `plugins/resources` (CPU, GPU, RAM, disks, network).

The `render()` cache is computed separately for each `placement` + language
pair. The plugin returns **content** (texts, icons, images), not the look —
the card style (full on the desktop, compact in popups) and the detail window
are determined by libLuna (`libluna_plugins::ui`).

### Translations in JSON files

Keep UI strings in `lang/<lang>.json` (preferred; for compatibility,
`i18n/<lang>.json` and `<lang>.json` next to `plugin.json` are also supported).
It is a plain JSON object; nested objects are flattened into dotted keys
(`"settings": {"city": "Miasto"}` → `ctx.i18n["settings.city"]`). The `en.json`
language is always loaded as a fallback and overridden by the user's language.

```json
{
  "title": "Pogoda",
  "humidity": "Wilgotność",
  "settings.city": "Miasto"
}
```

```lua
local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end
```

### Settings from the GUI

The `settings` field in the manifest describes the form generated in
**Settings → Plugins**. Values are saved to `~/.config/luna/plugins/<id>.json`,
and the script reads them in `ctx.config`. `label_key`/`description_key` point
to keys in the plugin's translation files (e.g. `settings.city`).

### Assets and styles (`assets/`)

- `assets/img/*.png` and `assets/img/*.svg` — icons/images used in `image` and
  `items[].icon` (e.g. `luna.asset("img/humidity.svg")`). Paths are relative to
  the plugin directory; the host blocks escaping outside the directory. `image`
  (the main weather image) is drawn in its original colours, while row icons
  (SVG/PNG) are consistently tinted with the theme accent — icon styling belongs
  to libLuna.
- `assets/style/*.json` and `style` in `plugin.json` — **deprecated**. The host
  still loads them when migrating old user preferences, but they do not affect
  the look of new widgets. The widget style is shared and belongs to libLuna.

### Pseudo-app (`pseudo_app`)

A plugin can show up in the launcher/taskbar like a regular application:

```json
{
  "id": "weather",
  "pseudo_app": true,
  "app_icon": "weather"
}
```

libLuna then generates `$XDG_DATA_HOME/applications/luna-plugin-<id>.desktop`
(`Exec=luna-plugin-view --plugin <id>`, `StartupWMClass=luna-plugin-<id>`), so
clicking the launcher icon opens a window with the `detail(ctx)` content (e.g.
the full weather forecast). The entry is updated on install/update and removed
on uninstall (or when the plugin is disabled). In **Settings → Plugins** each
plugin can also be enabled/disabled with the "Launcher app" switch (saved in
`prefs.json`, independent of `pseudo_app` in the manifest).

### Detail window (`detail(ctx)`)

Clicking a widget (on the desktop or next to a shell popup) opens
`luna-plugin-view --plugin <id>` — a window with the plugin's full content. The
plugin can define `function detail(ctx)` (alias `details(ctx)`); then
`ctx.placement` and `luna.placement` have the value `"detail"`. The returned
table extends the widget fields with sections:

```lua
function detail(ctx)
    return {
        title = "Pogoda",
        subtitle = "Warszawa",
        body = "6.7°C · Zachmurzenie", -- część przed „ · ” to duży nagłówek, reszta — podpis
        icon = "weather",
        image = luna.asset("img/cloudy.svg"),
        items = {                      -- kafelki danych (max 9)
            { label = "Wiatr", value = "10 km/h", icon = luna.asset("img/wind.svg") },
        },
        sections = {                   -- karty wierszy (max 8 sekcji po 64 wiersze)
            {
                title = "Prognoza 7 dni",
                subtitle = "Warszawa",
                rows = {
                    { label = "Pon 28.12", value = "6° / 1°", detail = "Zachmurzenie · 20%",
                      icon = luna.asset("img/cloudy.svg") },
                },
            },
        },
    }
end
```

When a plugin has no `detail()`, libLuna shows the card from `render(ctx)` in
that window. `luna-plugin detail <id>` prints the rendered detail view as JSON
(for debugging). The `plugins/weather` example uses Open-Meteo's daily forecast
to show a 7-day section.

### Widget display and style

The widget look is determined by **libLuna**: on the desktop the card is full,
and in the panel and popups it is automatically compact (smaller spacing and
fonts). The card uses a theme-accent glow, a tinted border, a larger badge/image,
pill-shaped data rows and a rounded value bar; the detail window uses the same
tokens (hero card, tile grid, section cards). The plugin returns only content —
the same card looks consistent with system elements, regardless of the plugin
author. The user can additionally override the style in Settings.

**Settings → Plugins** shows a list of installed plugins; each one has a settings
icon (gear) that opens a separate page with that plugin's configuration (the
"back" button returns to the list). The plugin page contains:

- a **Show plugin** switch (global enable/disable),
- placement switches from `plugin.json` (`Desktop`, `Panel`, `Calendar popup`,
  `Settings popup`, `Notifications popup`) — you can e.g. keep the plugin only
  in `popup-settings` and hide it on the desktop,
- a **Widget style** section: accent colour override (`#rrggbb` or empty =
  plugin/theme colour), **Compact card** mode, and switches for the visibility
  of the title, subtitle, body, data rows and the value bar.

Preferences are saved in `~/.config/luna/plugins/prefs.json` and applied live by
the desktop and shell (a change is visible within ~1 s). Style preferences are
only overrides — fields you do not change still follow libLuna's style for the
given placement. By default a plugin appears only in the first placement from its
manifest; you enable the others manually. When the same plugin is shown in an
open popup (calendar/quick menu), its desktop copy is temporarily hidden.

Desktop widgets can be **dragged with the mouse** to set your own layout. The
position is saved in `prefs.json` (`desktop_positions`, separately for each
monitor) as a fraction of the work area, so it stays sensible after a resolution
change. Plugins without a saved position are arranged in a stack at the right
edge.

Example: `plugins/weather` has an `auto_location` setting — once a city is
provided in Settings, the plugin geocodes it via Open-Meteo and returns icons, a
weather image, an hourly forecast (24 h) and a 14-day forecast in `detail(ctx)`;
the card layout (including compact in popups) and the detail window are
determined by libLuna.

**Sandbox and limits:** `os`, `io`, `package`, `debug`, `require`, `dofile`,
`loadfile`, `load` and `collectgarbage` are set to `nil` — the plugin has no
access to files or processes. Memory is limited to 16 MiB, **the execution time
of a single `render`/`detail` to 2 s** (a loop like `while true do end` is
interrupted and an error is shown, without freezing the shell), and the entry
script may be at most 512 KiB. `luna.json_decode` accepts text up to 2 MiB.
The network is reachable only through `luna.http_get` (policy described above).

**Example:** `plugins/resources` uses `luna.system()` for a widget and detail
window with CPU, GPU, RAM, disks and network.

**Installation and registry:** the archive from the catalog is verified with a
`sha256` checksum and must have the same `id` as the catalog entry (no plugin
substitution). The installer rejects `..` paths, symlinks/hard links, devices,
FIFOs, duplicate paths, files over the limits and a `plugin.json` larger than
256 KiB. On upload, the registry rejects Lua scripts that use `os.`, `io.`,
`package.`, `debug.`, `require(`, `dofile(`, `loadfile(`, `loadstring(`,
`load(`, `collectgarbage(` or `string.dump` (the scan skips comments and string
literals).

### Widget fields

| Field | Type | Description |
|---|---|---|
| `title` | string | Card title (defaults to the plugin name) |
| `subtitle` | string | Subtitle |
| `body` | string | Content (a single line, trimmed) |
| `icon` | string | Vector icon hint (`weather`, `clock`, `calendar`…) |
| `image` | string | Path to a plugin image (`assets/img/…png|svg`, e.g. `luna.asset("img/cloudy.svg")`) |
| `accent` | `#rrggbb` | **Deprecated**: the widget accent colour (icons, badge) is determined by libLuna from the theme; it can be overridden in Settings |
| `progress` | 0..1 | Optional value bar at the bottom of the card (e.g. humidity or AQI); it can be hidden in Settings |
| `items` | list | Max 6 `{label, value, icon?}` rows — `icon` is an image from `assets/img/…` (SVG/PNG is tinted with the theme accent; `accent` in a row is ignored) |

An error or exception in `render()` does not break the environment: the card
shows an error message.

## Installation

Manually (user directory):

```bash
mkdir -p ~/.local/share/luna/plugins
cp -r plugins/weather ~/.local/share/luna/plugins/weather
luna-plugin validate ~/.local/share/luna/plugins/weather
luna-plugin run weather --placement desktop
```

From the Store: a dedicated **Plugins** page with category chips (`All`,
`Widgets`, `System`, `Media`, `Productivity`, `Development`, `Other`).
Plugins are installed via `luna-plugin install <id>`, and the Store updates and
removes them via `luna-plugin updates` / `luna-plugin remove <id>`.

Updating a plugin: in the author profile, next to the published plugin, click
**Update plugin**, bump the `version` in `plugin.json` and upload the archive. In
the Store, installed plugins show an update button (`luna-plugin update <id>`).

The `luna.paganlinux.eu` registry accepts `.tar.gz` and `.zip` archives; the ZIP
archive is normalized server-side to a canonical `.tar.gz`, so `luna-plugin` and
the Store always download the same format.

CLI:

```bash
luna-plugin catalog [--category Widgets] [--locale pl]
luna-plugin list
luna-plugin updates
luna-plugin update [weather]
luna-plugin detail weather --locale pl
luna-plugin install weather
luna-plugin remove weather
```

## Registry `luna.paganlinux.eu`

Public API:

| Endpoint | Description |
|---|---|
| `GET /api/v1/plugins.json` | approved catalog (format for `luna-plugin` / Store) |
| `GET /api/v1/categories.json` | list of categories |
| `GET /api/v1/plugins/<id>/<version>.tar.gz` | archive of an approved plugin |
| `GET /api/v1/plugins/<id>/<version>/<image>` | preview image from the archive (only one declared in `images`) |
| `POST /api/register` | `{username,email,password,language,accept_terms:true}` — sends a verification link |
| `GET /verify?token=...` | confirms the e-mail |
| `POST /api/resend` | resend the verification link |
| `POST /api/login` | `{username|email,password}` → session token |
| `POST /api/plugins` | `.tar.gz` upload (Bearer token, verified account) |
| `GET /api/admin/submissions?status=pending` | moderation queue (admin) |
| `POST /api/admin/submissions/<id>/approve` | approve (admin) |
| `POST /api/admin/submissions/<id>/reject` | reject (admin) |

Registry security:

- e-mails from the list of disposable domains (e.g. `mailinator.com`,
  `10minutemail.com`, `yopmail.com`…) are rejected; the list can be extended
  with the `LUNA_SITE_DISPOSABLE_FILE` file,
- the account must confirm its e-mail via a link (valid for 24 h),
- the plugin first goes into the `pending` queue and must be approved in the
  `/admin` panel (or via the admin API),
- the archive is validated: no `..`/absolute paths/symlinks, size and file-count
  limits, the manifest must be valid and `entry` must exist,
- the archive SHA-256 is computed on upload and verified on install,
- installation in `luna-plugin` additionally guards paths and the manifest,
- registration requires accepting the terms and privacy policy (`/terms`,
  `/privacy`),
- e-mail addresses are encrypted in the database (key in `LUNA_SITE_KEY_FILE` or
  `$LUNA_SITE_DATA/secret.key`), and lookups use a keyed HMAC; protect the key
  file and keep a backup of it,
- images and settings from the manifest are validated server-side (allowed
  extensions, relative paths, field types, `min`/`max` ranges, `select`
  options).

The site backend and deployment instructions can be found in
[`plugins-site/README.md`](../plugins-site/README.md).
