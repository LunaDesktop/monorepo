# Luna Lua Plugins — Developer Guide

Luna supports **Lua 5.4 widget plugins**. A plugin is a small directory with a
`plugin.json` manifest and a Lua entry file (`main.lua`). It declares where the
widget should appear (`desktop`, `popup-calendar`, `popup-settings`,
`popup-notifications`, `panel`) and returns a declarative widget view that the
desktop/shell renders using the active theme.

Example: [`plugins/weather`](../plugins/weather) — an Open-Meteo weather widget.

## Plugin directory

```text
plugin/
├── plugin.json
├── main.lua
├── assets/
│   ├── img/              # widget icons/images (PNG or SVG)
│   └── style/            # widget style JSON
│       ├── widget.json
│       └── popup-settings.json
└── lang/                 # translations
    ├── en.json
    ├── pl.json
    └── de.json
```

## `plugin.json`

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
    { "key": "city", "type": "text", "label": "City", "label_key": "settings.city", "default": "Warszawa" },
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
    "en": { "name": "Weather", "description": "Weather from Open-Meteo.", "category": "Widgets" }
  }
}
```

Registry categories: `Widgets`, `System`, `Media`, `Productivity`, `Development`,
`Other`. Supported placements: `desktop`, `panel`, `popup-calendar`,
`popup-settings` (`popup-quick` alias), `popup-notifications`. Permissions:
`network` (exposes `luna.http_get`) and `system` (exposes `luna.system()` —
read-only metrics from `/proc` and `/sys`).

Optional manifest fields:

- `network_hosts` — optional list of hosts `luna.http_get` may reach (e.g.
  `api.open-meteo.com`, `*.open-meteo.com`); requires `network`, max 16 entries;
  empty means any public HTTPS host,
- `images` — up to 8 relative preview images (`.png`, `.jpg`, `.jpeg`, `.webp`,
  `.gif`); the registry exposes them as `image_urls` in the catalog,
- `pseudo_app` — `true` registers a launcher pseudo-app: a managed `.desktop`
  entry (`luna-plugin-<id>.desktop`) that opens the plugin's detail window
  (`luna-plugin-view --plugin <id>`),
- `app_icon` — optional icon hint for the pseudo-app (e.g. `weather`); defaults
  to the plugin id,
- `settings` — schema for **Settings → Plugins**: `key`, `type` (`text`,
  `number`, `bool`, `select`), `label`, optional `label_key`, `description`,
  `description_key`, `default`, `options`, `min`, `max`, `step`, `unit`,
- `style` — **deprecated**; previously the default widget style, now ignored for
  rendering because libLuna owns the widget style (kept for compatibility).

## Lua entry

```lua
function render(ctx)
    return {
        title = "Weather",
        subtitle = "Warsaw",
        body = "Clear",
        icon = "weather",
        progress = 0.4,
        items = {
            { label = "Humidity", value = "55%" },
            { label = "Wind", value = "12 km/h" },
        },
    }
end
```

`ctx` contains `locale`, `now`, `config` (JSON from
`~/.config/luna/plugins/<id>.json`), `i18n`, `placement`, `asset(path)` and
`plugin_id`. Globals: `luna.now`, `luna.locale`, `luna.placement`, `luna.i18n`,
`luna.asset(path)`, `luna.http_get(url)` (requires `"network"`) and
`luna.json_decode(text)` (returns a Lua table, or raises an error on invalid
JSON — wrap it in `pcall`).

`luna.asset("img/cloudy.svg")` resolves to `assets/img/cloudy.svg`; the same
works for `ctx.asset(...)`. The render cache is keyed per `placement` + locale.
The plugin returns **content** (text, icons, images), not the look: card styling
(full on the desktop, compact in popups) and the detail window are owned by
libLuna (`libluna_plugins::ui`).

Translations live in `lang/<lang>.json` (preferred; `i18n/<lang>.json` and
`<lang>.json` next to `plugin.json` remain supported for compatibility). Nested
JSON objects are flattened into dotted keys (`{"settings":{"city":…}}` →
`ctx.i18n["settings.city"]`). `en.json` is always loaded as a fallback and
overridden by the user's locale. Example:

```json
{ "title": "Weather", "settings.city": "City" }
```

```lua
local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end
```

Setting values are edited in **Settings → Plugins** and saved to
`~/.config/luna/plugins/<id>.json`; `label_key`/`description_key` refer to keys
in the plugin's translation files.

### Launcher pseudo-app (`pseudo_app`)

A plugin can appear in the launcher and taskbar like a regular application:

```json
{
  "id": "weather",
  "pseudo_app": true,
  "app_icon": "weather"
}
```

libLuna then writes `$XDG_DATA_HOME/applications/luna-plugin-<id>.desktop`
(`Exec=luna-plugin-view --plugin <id>`, `StartupWMClass=luna-plugin-<id>`), so
clicking the launcher icon opens the full `detail(ctx)` window (e.g. the 7-day
weather forecast). The entry is refreshed on install/update and removed on
uninstall (or when the plugin is disabled). **Settings → Plugins** also has a
“Launcher app” switch per plugin (stored in `prefs.json`, independent of the
manifest default).

### Full-size detail window (`detail(ctx)`)

Clicking a widget (on the desktop or next to a shell popup) opens
`luna-plugin-view --plugin <id>`, a window with the plugin's full content. A
plugin can define `function detail(ctx)` (or `details(ctx)`); `ctx.placement` and
`luna.placement` are `"detail"` there. The returned table extends the widget
fields with sections:

```lua
function detail(ctx)
    return {
        title = "Weather",
        subtitle = "Warsaw",
        body = "6.7°C · Cloudy",   -- split at " · ": big headline + tagline
        icon = "weather",
        image = luna.asset("img/cloudy.svg"),
        items = {                  -- metric tiles (up to 9)
            { label = "Wind", value = "10 km/h", icon = luna.asset("img/wind.svg") },
        },
        sections = {               -- row cards (up to 8 sections, 64 rows each)
            {
                title = "7-day forecast",
                subtitle = "Warsaw",
                rows = {
                    { label = "Mon 28.12", value = "6° / 1°", detail = "Cloudy · 20%",
                      icon = luna.asset("img/cloudy.svg") },
                },
            },
        },
    }
end
```

When a plugin does not define `detail()`, libLuna shows the compact widget
(content from `render(ctx)`) in the same window. `luna-plugin detail <id>` prints
the rendered detail as JSON for debugging. The weather example uses Open-Meteo's
daily forecast to show a 7-day section.

### Widget visibility and style

libLuna owns the **widget look**: full card on the desktop and automatically
compact in the panel and popups (tighter padding and fonts). The card uses a
theme-accent glow, tinted border, larger badge/hero, pill-shaped metric rows and
a rounded progress bar; the detail window reuses the same tokens (hero card,
metric tile grid, section row cards). Plugins only return content, so widgets
look consistent with the rest of the system regardless of the author. Users can
still override individual style fields in Settings.

**Settings → Plugins** shows a list of installed plugins; each row has a
settings gear icon that opens a separate page with that plugin's configuration
(the toolbar back button returns to the list). The plugin page contains:

- a **Show plugin** master switch,
- per-placement switches from `plugin.json` (`Desktop`, `Panel`, `Calendar
  popup`, `Settings popup`, `Notifications popup`) — e.g. keep the weather
  widget only in `popup-settings` and hide it on the desktop,
- **Widget style**: accent colour override (`#rrggbb` or empty = plugin/theme
  colour), **Compact card**, and visibility switches for title, subtitle, body,
  item rows and the value bar.

Preferences are stored in `~/.config/luna/plugins/prefs.json` and picked up live
by the desktop and shell (within ~1 s). Style preferences are partial overrides:
fields you do not touch keep following libLuna's placement style. By default a
plugin is shown only in the first placement from its manifest; enable other
placements manually. When a popup shows the same plugin, its desktop copy is
hidden while the popup is open.

Desktop widgets can be **dragged with the mouse**. Their position is saved in
`prefs.json` (`desktop_positions`, per monitor) as a fraction of the work area,
so it survives resolution changes. Widgets without a saved position stay in the
stack on the right edge.

Example: `plugins/weather` has an `auto_location` setting — the configured city
is geocoded via Open-Meteo and the plugin returns weather icons, a condition
image, an hourly (24 h) forecast and a 14-day forecast in `detail(ctx)`; libLuna renders the compact card
(compact in popups) and the detail window.

The sandbox removes `os`, `io`, `package`, `debug`, `require`, `dofile`,
`loadfile`, `load` and `collectgarbage`. Plugins cannot access files or spawn
processes. Memory is capped at 16 MiB, **one `render`/`detail` call has a 2 s
CPU budget** (`while true do end` is aborted with an error instead of freezing
the shell) and the entry script may be at most 512 KiB; `luna.json_decode`
accepts up to 2 MiB of text.

`luna.system()` (requires the `system` permission) returns a read-only table of
metrics collected by libLuna from `/proc`, `/sys` and `statvfs` — plugins never
touch files directly:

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

`percent`/`*_rate` come from sample deltas (the first call waits ~80 ms, calls
within 150 ms reuse the cached result). Example plugin: `plugins/resources`.

`luna.http_get` follows the network policy: **HTTPS on port 443 only**, no
credentials in the URL, at most 3 redirects and **max 8 requests per render**.
With `network_hosts` in the manifest only the listed hosts (and subdomains) are
reachable; without it any public host is allowed. Private, loopback, link-local,
CGNAT and documentation addresses (including IPv4-mapped IPv6) are blocked, so a
plugin cannot probe the machine or the LAN (SSRF protection).

Installs are verified: catalog archives must match their `sha256` and the
manifest `id` of the catalog entry, and the installer rejects `..` paths,
symlinks/hard links, devices, FIFOs, duplicate paths, oversized files and a
`plugin.json` above 256 KiB. The registry rejects uploaded Lua scripts that use
`os.`, `io.`, `package.`, `debug.`, `require(`, `dofile(`, `loadfile(`,
`loadstring(`, `load(`, `collectgarbage(` or `string.dump` (comments and string
literals are ignored).

Widget fields: `title`, `subtitle`, `body`, `icon` (semantic badge hint drawn by
libLuna), `image` (`assets/img/...png|svg`, full colour hero image), `progress`
(optional 0..1 value bar at the bottom, e.g. humidity/AQI; can be hidden in
Settings) and `items` (up to 6 `{label, value, icon?}` rows; `icon` is an image
asset tinted with the theme accent; `accent` fields are legacy/ignored).

Plugin assets:

- `assets/img/*.png` / `*.svg` — widget images referenced by `image` and
  `items[].icon`; paths are relative to the plugin directory and cannot escape
  it. `image` keeps its own colours, while row icons (SVG/PNG) are tinted with
  the theme accent so icons stay visually consistent with libLuna.
- `assets/style/*.json` and `plugin.json` `style` — **deprecated**. They are still
  read when migrating old user preferences, but they no longer affect widget
  rendering; libLuna decides the style.

## Install and CLI

```bash
luna-plugin validate plugins/weather
luna-plugin run weather --placement desktop
luna-plugin detail weather --locale pl
luna-plugin catalog --category Widgets
luna-plugin update [weather]
luna-plugin install weather
luna-plugin remove weather
```

Installed plugins live in `~/.local/share/luna/plugins/<id>/`. The Store has a
dedicated **Plugins** page with category chips (`All`, `Widgets`, `System`,
`Media`, `Productivity`, `Development`, `Other`) and installs/updates/removes
plugins through `luna-plugin`.

To update a published plugin, click **Update plugin** next to it in the author
profile, bump `version` in `plugin.json` and upload the new archive. Installed
plugins show an update action in the Store (`luna-plugin update <id>`).

The `luna.paganlinux.eu` registry accepts both `.tar.gz` and `.zip` uploads;
ZIP archives are normalized server-side to canonical `.tar.gz`, so
`luna-plugin` and the Store always download a single format.

## Registry

The `luna.paganlinux.eu` registry provides:

- `GET /api/v1/plugins.json` — approved catalog (with `image_urls`),
- `GET /api/v1/plugins/<id>/<version>/<image>` — declared preview images,
- `POST /api/register` (`accept_terms: true` required), `GET /verify?token=…`,
  `POST /api/resend`,
- `POST /api/login`, `POST /api/plugins` (verified authors only),
- admin moderation via `/admin` or `/api/admin/submissions/...`,
- `/terms` and `/privacy` pages, disposable/temporary e-mail domain blocking,
  e-mail encryption at rest (key in `LUNA_SITE_KEY_FILE` or
  `$LUNA_SITE_DATA/secret.key`) and archive validation (including images and
  setting schemas).

See [`plugins-site/README.md`](../plugins-site/README.md) for deployment details
and [`docs/plugins-lua.md`](plugins-lua.md) for the Polish version.
