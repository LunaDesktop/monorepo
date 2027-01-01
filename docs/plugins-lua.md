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

Katalog instalujący: `~/.local/share/luna/plugins/<id>/`.
Konfiguracja użytkownika: `~/.config/luna/plugins/<id>.json` (można ją edytować
także z **Ustawienia → Wtyczki**).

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

| Pole | Wymagane | Opis |
|---|---|---|
| `id` | tak | `[a-z0-9][a-z0-9._-]*`, maks. 64 znaki; identyfikator i katalog |
| `name` | tak | Nazwa domyślna (nadpisywana przez `i18n`) |
| `version` | tak | Wersja, np. `1.0.0` |
| `entry` | nie | Plik Lua, domyślnie `main.lua` |
| `placements` | tak | Lista: `desktop`, `panel`, `popup-calendar`, `popup-settings` (alias `popup-quick`), `popup-notifications` |
| `refresh_secs` | nie | Co ile sekund odświeżać `render()` (domyślnie 300; `render` jest cache’owane) |
| `permissions` | nie | Dozwolone: `network` (udostępnia `luna.http_get`) i `system` (udostępnia `luna.system()` — tylko odczyt metryk z `/proc` i `/sys`) |
| `network_hosts` | nie | Opcjonalna lista dozwolonych hostów dla `luna.http_get` (np. `api.open-meteo.com`, `*.open-meteo.com`); wymaga `network`, max 16 wpisów. Puste = dowolny publiczny host HTTPS |
| `category` | tak* | W rejestrze: `Widgets`, `System`, `Media`, `Productivity`, `Development`, `Other` |
| `i18n` | nie | Tłumaczenia `name`/`description`/`category` dla `pl`, `en`, `de`, … |
| `images` | nie | Lista obrazów podglądowych (max 8; `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`). W rejestrze pojawiają się jako `image_urls` w katalogu |
| `pseudo_app` | nie | `true` tworzy pseudo-aplikację: wpis `.desktop` w launcherze otwierający okno szczegółów wtyczki (`luna-plugin-view --plugin <id>`) |
| `app_icon` | nie | Podpowiedź ikony dla pseudo-aplikacji (np. `weather`); domyślnie `id` wtyczki |
| `settings` | nie | Schemat ustawień edytowanych w Ustawieniach: `key`, `type` (`text`, `number`, `bool`, `select`), `label`, opcjonalnie `label_key`, `description`, `description_key`, `default`, `options`, `min`, `max`, `step`, `unit` |
| `style` | nie | **Przestarzałe**: dawniej domyślny styl widgetu; obecnie wygląd widgetów dyktuje libLuna (zobacz niżej), a ten blok jest tylko akceptowany dla zgodności starych wtyczek |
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
        progress = 0.4,
        items = {
            { label = "Wilgotność", value = "55%" },
            { label = "Wiatr", value = "12 km/h" },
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
| `ctx.i18n` | Słownik tłumaczeń z plików językowych wtyczki (`en.json`, `pl.json`, …) |
| `ctx.placement` | Miejsce renderowania: `desktop`, `panel`, `popup-calendar`, `popup-settings`, `popup-notifications` lub `detail` (w oknie szczegółów) |
| `ctx.asset(path)` | Zwraca ścieżkę do zasobu: `img/sun.svg` → `assets/img/sun.svg` |
| `ctx.plugin_id` | Identyfikator wtyczki |

Dostępne globalnie: `luna.now`, `luna.locale`, `luna.placement`, `luna.i18n`,
`luna.asset(path)`, `luna.http_get(url)` (tylko z uprawnieniem `network`; zwraca
treść odpowiedzi, max 1 MiB, timeout 20 s) oraz `luna.json_decode(text)` —
zwraca tabelę Lua (błąd przy niepoprawnym JSON zgłasza wyjątek, więc wołaj w
`pcall`).

`luna.http_get` ma politykę sieciową: **tylko HTTPS na porcie 443**, bez danych
logowania w URL, max 3 przekierowania i **max 8 żądań na jedno renderowanie**.
Gdy manifest ma `network_hosts`, dozwolone są wyłącznie wymienione hosty (i ich
subdomeny); bez listy — dowolny publiczny host. Adresy prywatne, lokalne,
link-local, CGNAT i loopback (także przez IPv4-mapped IPv6) są blokowane, więc
wtyczka nie może sondować maszyny ani sieci LAN (SSRF).

`luna.system()` (uprawnienie `system`) zwraca tabelę z metrykami tylko do
odczytu — libLuna czyta `/proc`, `/sys` i `statvfs`, a wtyczka nie ma dostępu do
plików:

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

Wartości `percent`/`*_rate` liczone są z różnicy próbek (pierwsze wywołanie
czeka ~80 ms, kolejne w ciągu 150 ms zwracają ten sam wynik). Przykład użycia:
`plugins/resources` (CPU, GPU, RAM, dyski, sieć).

Cache `render()` jest liczony osobno dla każdej pary `placement` + język.
Wtyczka zwraca **treść** (teksty, ikony, obrazki), a nie wygląd — styl karty
(pełna na pulpicie, kompaktowa w popupach) i okno szczegółów ustala libLuna
(`libluna_plugins::ui`).

### Tłumaczenia w plikach JSON

Napisy interfejsu trzymaj w `lang/<lang>.json` (preferowane; dla zgodności
obsługiwane są też `i18n/<lang>.json` i `<lang>.json` obok `plugin.json`). To
zwykły obiekt JSON; zagnieżdżone obiekty są spłaszczane do kluczy z kropką
(`"settings": {"city": "Miasto"}` → `ctx.i18n["settings.city"]`). Język
`en.json` jest zawsze wczytywany jako fallback i nadpisywany przez język
użytkownika.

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

### Ustawienia z GUI

Pole `settings` w manifeście opisuje formularz generowany w **Ustawienia →
Wtyczki**. Wartości są zapisywane do `~/.config/luna/plugins/<id>.json`, a
skrypt czyta je w `ctx.config`. `label_key`/`description_key` wskazują klucze w
plikach tłumaczeń wtyczki (np. `settings.city`).

### Zasoby i style (`assets/`)

- `assets/img/*.png` i `assets/img/*.svg` — ikony/obrazki używane w `image` i
  `items[].icon` (np. `luna.asset("img/humidity.svg")`). Ścieżki są względne wobec
  katalogu wtyczki; host blokuje wyjście poza katalog. `image` (główny obrazek
  pogody) rysowany jest w oryginalnych kolorach, a ikony wierszy (SVG/PNG) są
  spójnie barwione akcentem motywu — styl ikon należy do libLuny.
- `assets/style/*.json` oraz `style` w `plugin.json` — **przestarzałe**. Host
  nadal je wczytuje przy migracji starych preferencji użytkownika, ale nie
  wpływają na wygląd nowych widgetów. Styl widgetów jest wspólny i należy do
  libLuny.

### Pseudo-aplikacja (`pseudo_app`)

Wtyczka może pojawić się w launcherze/taskbarze jak zwykła aplikacja:

```json
{
  "id": "weather",
  "pseudo_app": true,
  "app_icon": "weather"
}
```

libLuna generuje wtedy `$XDG_DATA_HOME/applications/luna-plugin-<id>.desktop`
(`Exec=luna-plugin-view --plugin <id>`, `StartupWMClass=luna-plugin-<id>`),
więc kliknięcie ikony w launcherze otwiera okno z treścią `detail(ctx)`
(np. pełną prognozę pogody). Wpis jest aktualizowany przy instalacji/aktualizacji
i usuwany przy odinstalowaniu (albo wyłączeniu wtyczki). W **Ustawienia →
Wtyczki** każdą wtyczkę można też włączyć/wyłączyć przełącznikiem „Aplikacja w
launcherze” (zapis w `prefs.json`, niezależnie od `pseudo_app` w manifeście).

### Okno szczegółów (`detail(ctx)`)

Kliknięcie widgetu (na pulpicie albo obok popupu powłoki) otwiera
`luna-plugin-view --plugin <id>` — okno z pełną treścią wtyczki. Wtyczka może
definiować `function detail(ctx)` (alias `details(ctx)`); wtedy `ctx.placement` i
`luna.placement` mają wartość `"detail"`. Zwracana tabela rozszerza pola widgetu
o sekcje:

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

Gdy wtyczka nie ma `detail()`, libLuna pokazuje w tym oknie kartę z `render(ctx)`.
`luna-plugin detail <id>` wypisuje wyrenderowany widok szczegółów jako JSON (do
debugowania). Przykład `plugins/weather` używa dziennej prognozy Open-Meteo,
żeby pokazać sekcję 7-dniową.

### Wyświetlanie i styl widgetu

Wygląd widgetów dyktuje **libLuna**: na pulpicie karta jest pełna, a w panelu i
popupach automatycznie kompaktowa (mniejsze odstępy i czcionki). Karta używa
poświaty akcentu motywu, podbarwionej ramki, większego badge'a/obrazka,
wierszy danych w formie pigułek i zaokrąglonego paska wartości; okno szczegółów
korzysta z tych samych tokenów (karta hero, siatka kafelków, karty sekcji).
Wtyczka zwraca tylko treść — ta sama karta wygląda spójnie jak elementy systemu,
niezależnie od autora wtyczki. Użytkownik może dodatkowo nadpisać styl w
Ustawieniach.

**Ustawienia → Wtyczki** pokazuje listę zainstalowanych wtyczek; przy każdej
jest ikona ustawień (koło zębate), która otwiera osobną kartę z konfiguracją
danej wtyczki (przycisk „wstecz” wraca do listy). Na karcie wtyczki są:

- przełącznik **Pokaż wtyczkę** (globalne włączenie/wyłączenie),
- przełączniki miejsc z `plugin.json` (`Pulpit`, `Panel`, `Wyskakujący
  kalendarz`, `Wyskakujące ustawienia`, `Wyskakujące powiadomienia`) — możesz
  np. zostawić wtyczkę tylko w `popup-settings` i ukryć na pulpicie,
- sekcja **Styl widgetu**: nadpisanie koloru akcentu (`#rrggbb` albo puste =
  kolor wtyczki/motywu), tryb **Kompaktowa karta** oraz przełączniki
  widoczności tytułu, podtytułu, treści, wierszy danych i paska wartości.

Preferencje są zapisywane w `~/.config/luna/plugins/prefs.json` i stosowane
przez pulpit oraz powłokę na żywo (zmiana widoczna w ciągu ~1 s). Preferencje
stylu to tylko nadpisania — pola, których nie zmieniasz, dalej podlegają
stylowi libLuny dla danego miejsca. Domyślnie wtyczka pojawia się tylko w
pierwszym miejscu z manifestu; pozostałe włączasz ręcznie. Gdy ta sama wtyczka
jest pokazywana w otwartym popupie (kalendarz/quick menu), jej kopia na
pulpicie jest chwilowo ukrywana.

Widgety na pulpicie można **przeciągać myszką**, aby ustawić własny układ.
Pozycja jest zapisywana w `prefs.json` (`desktop_positions`, osobno dla każdego
monitora) jako ułamek obszaru roboczego, więc pozostaje sensowna po zmianie
rozdzielczości. Wtyczki bez zapisanej pozycji układają się w stos przy prawej
krawędzi.

Przykład: `plugins/weather` ma ustawienie `auto_location` — po podaniu miasta w
Ustawieniach wtyczka geokoduje je przez Open-Meteo i zwraca ikony, obrazek
pogody, prognozę godzinową (24 h) i 14-dniową w `detail(ctx)`; układ karty (w tym kompaktowy w
popupach) i okno szczegółów ustala libLuna.

**Piaskownica i limity:** `os`, `io`, `package`, `debug`, `require`, `dofile`,
`loadfile`, `load` i `collectgarbage` są ustawione na `nil` — wtyczka nie ma
dostępu do plików ani procesów. Pamięć jest ograniczona do 16 MiB, **czas
wykonania jednego `render`/`detail` do 2 s** (pętla typu `while true do end`
zostaje przerwana i pokazany jest błąd, bez zamrożenia powłoki), a skrypt
wejściowy może mieć max 512 KiB. `luna.json_decode` przyjmuje tekst do 2 MiB.
Sieć jest tylko przez `luna.http_get` (polityka opisana wyżej).

**Przykład:** `plugins/resources` używa `luna.system()` do widżetu i okna
szczegółów z CPU, GPU, RAM, dyskami i siecią.

**Instalacja i rejestr:** archiwum z katalogu jest weryfikowane sumą `sha256` i
musi mieć ten sam `id` co wpis w katalogu (żadnej podmiany wtyczki). Instalator
odrzuca ścieżki `..`, dowiązania symboliczne/twarde, urządzenia, FIFO, duplikaty
ścieżek, pliki ponad limity i `plugin.json` większy niż 256 KiB. Rejestr przy
uploadzie odrzuca skrypty Lua używające `os.`, `io.`, `package.`, `debug.`,
`require(`, `dofile(`, `loadfile(`, `loadstring(`, `load(`, `collectgarbage(` lub
`string.dump` (skan pomija komentarze i napisy).

### Pola widgetu

| Pole | Typ | Opis |
|---|---|---|
| `title` | string | Tytuł karty (domyślnie nazwa wtyczki) |
| `subtitle` | string | Podtytuł |
| `body` | string | Treść (jedna linia, przycinana) |
| `icon` | string | Podpowiedź ikonki wektorowej (`weather`, `clock`, `calendar`…) |
| `image` | string | Ścieżka do obrazka wtyczki (`assets/img/…png|svg`, np. `luna.asset("img/cloudy.svg")`) |
| `accent` | `#rrggbb` | **Przestarzałe**: kolor akcentu widgetu (ikony, badge) ustala libLuna z motywu; można nadpisać w Ustawieniach |
| `progress` | 0..1 | Opcjonalny pasek wartości na dole karty (np. wilgotność lub AQI); w Ustawieniach można go ukryć |
| `items` | lista | Max 6 wierszy `{label, value, icon?}` — `icon` to obrazek z `assets/img/…` (SVG/PNG jest barwiony akcentem motywu; `accent` w wierszu jest ignorowane) |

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

Aktualizacja wtyczki: w profilu autora przy opublikowanej wtyczce kliknij
**Aktualizuj wtyczkę**, podnieś `version` w `plugin.json` i wgraj archiwum. W
Sklepie zainstalowane wtyczki pokazują przycisk aktualizacji (`luna-plugin
update <id>`).

Rejestr `luna.paganlinux.eu` przyjmuje archiwa `.tar.gz` oraz `.zip`; archiwum
ZIP jest normalizowane po stronie serwera do kanonicznego `.tar.gz`, więc
`luna-plugin` i Sklep zawsze pobierają ten sam format.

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

## Rejestr `luna.paganlinux.eu`

Publiczne API:

| Endpoint | Opis |
|---|---|
| `GET /api/v1/plugins.json` | zatwierdzony katalog (format dla `luna-plugin` / Sklepu) |
| `GET /api/v1/categories.json` | lista kategorii |
| `GET /api/v1/plugins/<id>/<version>.tar.gz` | archiwum zatwierdzonej wtyczki |
| `GET /api/v1/plugins/<id>/<version>/<obraz>` | obraz podglądowy z archiwum (tylko zadeklarowany w `images`) |
| `POST /api/register` | `{username,email,password,language,accept_terms:true}` — wysyła link weryfikacyjny |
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
- instalacja w `luna-plugin` dodatkowo pilnuje ścieżek i manifestu,
- rejestracja wymaga akceptacji regulaminu i polityki prywatności (`/terms`, `/privacy`),
- adresy e-mail są szyfrowane w bazie (klucz w `LUNA_SITE_KEY_FILE` lub
  `$LUNA_SITE_DATA/secret.key`), a wyszukiwanie działa przez kluczowany HMAC;
  chroń plik klucza i rób jego kopię zapasową,
- obrazy i ustawienia z manifestu są walidowane po stronie serwera (dozwolone
  rozszerzenia, ścieżki względne, typy pól, zakresy `min`/`max`, opcje `select`).

Backend strony i instrukcja wdrożenia znajdują się w
[`plugins-site/README.md`](../plugins-site/README.md).
