# Luna Lua Plugins — Developer Guide

Luna supports **Lua 5.4 widget plugins**. A plugin is a small directory with a
`plugin.json` manifest and a Lua entry file (`main.lua`). It declares where the
widget should appear (`desktop`, `popup-calendar`, `popup-settings`,
`popup-notifications`, `panel`) and returns a declarative widget view that the
desktop/shell renders using the active theme.

Example: [`plugins/weather`](../plugins/weather) — an Open-Meteo weather widget.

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
`network` only.

Optional manifest fields:

- `images` — up to 8 relative preview images (`.png`, `.jpg`, `.jpeg`, `.webp`,
  `.gif`); the registry exposes them as `image_urls` in the catalog,
- `settings` — schema for **Settings → Plugins**: `key`, `type` (`text`,
  `number`, `bool`, `select`), `label`, optional `label_key`, `description`,
  `description_key`, `default`, `options`, `min`, `max`, `step`, `unit`.

## Lua entry

```lua
function render(ctx)
    return {
        title = "Weather",
        subtitle = "Warsaw",
        body = "Clear",
        icon = "weather",
        accent = "#4aa3ff",
        progress = 0.4,
        items = {
            { label = "Humidity", value = "55%" },
            { label = "Wind", value = "12 km/h" },
        },
    }
end
```

`ctx` contains `locale`, `now`, `config` (JSON from
`~/.config/luna/plugins/<id>.json`), `i18n` and `plugin_id`. Globals:
`luna.now`, `luna.locale`, `luna.i18n`, `luna.http_get(url)` (requires
`"network"`).

Translations live in `<lang>.json` files next to `plugin.json` (or in `i18n/`).
Nested JSON objects are flattened into dotted keys (`{"settings":{"city":…}}` →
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

### Widget visibility and style

**Settings → Plugins** lists every installed plugin with:

- a **Show plugin** master switch,
- per-placement switches from `plugin.json` (`Desktop`, `Panel`, `Calendar
  popup`, `Settings popup`, `Notifications popup`) — e.g. keep the weather
  widget only in `popup-settings` and hide it on the desktop,
- **Widget style**: accent colour override (`#rrggbb` or empty = plugin/theme
  colour), **Compact card**, and visibility switches for title, subtitle, body,
  item rows and the progress bar.

Preferences are stored in `~/.config/luna/plugins/prefs.json` and picked up live
by the desktop and shell (within ~1 s).

The sandbox removes `os`, `io`, `package`, `debug`, `require`, `dofile`,
`loadfile`, `load` and `collectgarbage`. Plugins cannot access files or spawn
processes.

Widget fields: `title`, `subtitle`, `body`, `icon`, `accent` (`#rrggbb`),
`progress` (0..1) and `items` (up to 6 `{label, value, accent?}` rows).

## Install and CLI

```bash
luna-plugin validate plugins/weather
luna-plugin run weather --placement desktop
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
