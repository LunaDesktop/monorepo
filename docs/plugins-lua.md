# Wtyczki Lua Luny — dokumentacja dla twórców

Luna ma system **wtyczek-widgetów w Lua 5.4**. Wtyczka to mały katalog z
manifestem `plugin.json` i skryptem Lua (`main.lua`). Deklaruje, w jakich
miejscach środowiska ma się pokazywać (`desktop`, `popup-calendar`,
`popup-settings`, `popup-notifications`, `panel`) i zwraca deklaratywny widget,
który powłoka/pulpit rysuje w aktywnym motywie.

Przykład: [`plugins/weather`](../plugins/weather) — widget pogody z Open-Meteo.

## Struktura wtyczki

```text
weather/
├── plugin.json
└── main.lua
```

Katalog instalujący: `~/.local/share/luna/plugins/<id>/`.
Konfiguracja użytkownika: `~/.config/luna/plugins/<id>.json`.

## Manifest `plugin.json`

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
  "i18n": {
    "pl": { "name": "Pogoda", "description": "Pogoda z Open-Meteo.", "category": "Widgety" },
    "en": { "name": "Weather", "description": "Weather from Open-Meteo.", "category": "Widgets" },
    "de": { "name": "Wetter", "description": "Wetter von Open-Meteo.", "category": "Widgets" }
  }
}
```

| Pole | Wymagane | Opis |
|---|---|---|
| `id` | tak | `[a-z0-9][a-z0-9._-]*`, maks. 64 znaki; identyfikator i katalog |
| `name` | tak | Nazwa domyślna (nadpisywana przez `i18n`) |
| `version` | tak | Wersja, np. `1.0.0` |
| `entry` | nie | Plik Lua, domyślnie `main.lua` |
| `placements` | tak | Lista: `desktop`, `panel`, `popup-calendar`, `popup-settings` (alias `popup-quick`), `popup-notifications` |
| `refresh_secs` | nie | Co ile sekund odświeżać `render()` (domyślnie 300; `render` jest cache’owane) |
| `permissions` | nie | Dozwolone: `network` (udostępnia `luna.http_get`) |
| `category` | tak* | W rejestrze: `Widgets`, `System`, `Media`, `Productivity`, `Development`, `Other` |
| `i18n` | nie | Tłumaczenia `name`/`description`/`category` dla `pl`, `en`, `de`, … |
| `api` | nie | Wersja API wtyczki; obecnie `1` |

\* lokalnie `category` może być dowolna; rejestr `luna.paganlinux.eu` przyjmuje
standardowe kategorie, żeby w Sklepie działały filtry.

## Lua API

Skrypt definiuje funkcję:

```lua
function render(ctx)
    return {
        title = "Pogoda",
        subtitle = "Warszawa",
        body = "Bezchmurnie",
        icon = "weather",
        accent = "#4aa3ff",
        progress = 0.4,
        items = {
            { label = "Wilgotność", value = "55%" },
            { label = "Wiatr", value = "12 km/h", accent = "#7ee787" },
        },
    }
end
```

Dostępne w `ctx`:

| Pole | Znaczenie |
|---|---|
| `ctx.locale` | Język użytkownika (np. `pl`, `en_PL.UTF-8`) |
| `ctx.now` | Znacznik czasu Unix (sekundy) |
| `ctx.config` | Zawartość `~/.config/luna/plugins/<id>.json` jako tabela Lua |
| `ctx.plugin_id` | Identyfikator wtyczki |

Dostępne globalnie: `luna.now`, `luna.locale`, `luna.http_get(url)` (tylko z
uprawnieniem `network`; zwraca treść odpowiedzi, max 1 MiB, timeout 20 s).

**Piaskownica:** `os`, `io`, `package`, `debug`, `require`, `dofile`,
`loadfile`, `load`, `collectgarbage` są ustawione na `nil`. Wtyczka nie ma
dostępu do plików ani procesów. Sieć jest tylko przez `luna.http_get`.

### Pola widgetu

| Pole | Typ | Opis |
|---|---|---|
| `title` | string | Tytuł karty (domyślnie nazwa wtyczki) |
| `subtitle` | string | Podtytuł |
| `body` | string | Treść (jedna linia, przycinana) |
| `icon` | string | Podpowiedź ikony (`weather`, `clock`, `calendar`…) |
| `accent` | `#rrggbb` | Kolor akcentu |
| `progress` | 0..1 | Pasek postępu |
| `items` | lista | Max 6 wierszy `{label, value, accent?}` |

Błąd lub wyjątek w `render()` nie psuje środowiska: karta pokazuje komunikat
błędu.

## Instalacja

Ręcznie (katalog użytkownika):

```bash
mkdir -p ~/.local/share/luna/plugins
cp -r plugins/weather ~/.local/share/luna/plugins/weather
luna-plugin validate ~/.local/share/luna/plugins/weather
luna-plugin run weather --placement desktop
```

Ze Sklepu: dedykowana strona **Plugins** z chipami kategorii (`Wszystkie`,
`Widgety`, `System`, `Media`, `Produktywność`, `Programowanie`, `Inne`).
Wtyczki instalują się przez `luna-plugin install <id>`, a Sklep aktualizuje je
i usuwa przez `luna-plugin updates` / `luna-plugin remove <id>`.

Rejestr `luna.paganlinux.eu` przyjmuje archiwa `.tar.gz` oraz `.zip`; archiwum
ZIP jest normalizowane po stronie serwera do kanonicznego `.tar.gz`, więc
`luna-plugin` i Sklep zawsze pobierają ten sam format.

CLI:

```bash
luna-plugin catalog [--category Widgets] [--locale pl]
luna-plugin list
luna-plugin updates
luna-plugin install weather
luna-plugin remove weather
```

## Rejestr `luna.paganlinux.eu`

Publiczne API:

| Endpoint | Opis |
|---|---|
| `GET /api/v1/plugins.json` | zatwierdzony katalog (format dla `luna-plugin` / Sklepu) |
| `GET /api/v1/categories.json` | lista kategorii |
| `GET /api/v1/plugins/<id>/<version>.tar.gz` | archiwum zatwierdzonej wtyczki |
| `POST /api/register` | `{username,email,password,language}` — wysyła link weryfikacyjny |
| `GET /verify?token=...` | potwierdza e-mail |
| `POST /api/resend` | ponowny link weryfikacyjny |
| `POST /api/login` | `{username|email,password}` → token sesji |
| `POST /api/plugins` | upload `.tar.gz` (Bearer token, konto zweryfikowane) |
| `GET /api/admin/submissions?status=pending` | kolejka moderacji (admin) |
| `POST /api/admin/submissions/<id>/approve` | akceptacja (admin) |
| `POST /api/admin/submissions/<id>/reject` | odrzucenie (admin) |

Bezpieczeństwo rejestru:

- e-maile z listy tymczasowych domen (np. `mailinator.com`, `10minutemail.com`,
  `yopmail.com`…) są odrzucane; listę można rozszerzyć plikiem
  `LUNA_SITE_DISPOSABLE_FILE`,
- konto musi potwierdzić e-mail linkiem (ważny 24 h),
- wtyczka trafia najpierw do kolejki `pending` i musi zostać zaakceptowana
  w panelu `/admin` (albo przez API administratora),
- archiwum jest walidowane: brak `..`/ścieżek absolutnych/symlinków, limity
  rozmiaru i liczby plików, manifest musi być poprawny, a `entry` musi istnieć,
- SHA-256 archiwum jest wyliczane przy uploadzie i sprawdzane przy instalacji,
- instalacja w `luna-plugin` dodatkowo pilnuje ścieżek i manifestu.

Backend strony i instrukcja wdrożenia znajdują się w
[`plugins-site/README.md`](../plugins-site/README.md).
