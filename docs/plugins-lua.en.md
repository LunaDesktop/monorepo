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
`~/.config/luna/plugins/<id>.json`) and `plugin_id`. Globals:
`luna.now`, `luna.locale`, `luna.http_get(url)` (requires `"network"`).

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
luna-plugin install weather
luna-plugin remove weather
```

Installed plugins live in `~/.local/share/luna/plugins/<id>/`. The Store has a
dedicated **Plugins** page with category chips (`All`, `Widgets`, `System`,
`Media`, `Productivity`, `Development`, `Other`) and installs/updates/removes
plugins through `luna-plugin`.

The `luna.paganlinux.eu` registry accepts both `.tar.gz` and `.zip` uploads;
ZIP archives are normalized server-side to canonical `.tar.gz`, so
`luna-plugin` and the Store always download a single format.

## Registry

The `luna.paganlinux.eu` registry provides:

- `GET /api/v1/plugins.json` — approved catalog,
- `POST /api/register`, `GET /verify?token=…`, `POST /api/resend`,
- `POST /api/login`, `POST /api/plugins` (verified authors only),
- admin moderation via `/admin` or `/api/admin/submissions/...`,
- disposable/temporary e-mail domain blocking and archive validation.

See [`plugins-site/README.md`](../plugins-site/README.md) for deployment details
and [`docs/plugins-lua.md`](plugins-lua.md) for the Polish version.
