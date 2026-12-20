# Luna Welcome (`luna-welcome`)

Centrum powitalne środowiska Luna na libLunie: panel boczny z sekcjami,
panorama powitalna, skróty do Sklepu/Ustawień/dokumentacji, weryfikowalna
lista pierwszych kroków, nowości z dokumentacji dystrybucji oraz galeria
zrzutów ekranu aplikacji ekosystemu. Na obrazie live pojawia się wyraźne
przekierowanie do **Luna Installer**.

```sh
cargo run
cargo run -- --live        # wymuś tryb live (podgląd)
cargo test
cargo run --bin welcome-render -- --live --dark /tmp/welcome.png
```

## Wygląd i strony

- **Strona główna** — panorama z nazwą i wersją systemu (`os-info`), cztery
  kafelki szybkich akcji, karta „Pierwsze kroki” z podglądem aplikacji, panel
  „Nowości w Lunie” i trzy karty (wsparcie, społeczność, rozwój).
- **Pierwsze kroki** — szczegółowa lista z realną weryfikacją stanu,
  przyciskami akcji i odświeżaniem.
- **Aktualizacje** — status systemu, wybór źródła nowości (auto/plik/sieć)
  i pełna lista zmian.
- **Aplikacje i możliwości** — wykryte możliwości środowiska (Wayland,
  kompozytor, architektura, dostępne aplikacje) oraz galeria zrzutów ekranu.
- **Dostosuj system**, **Pomoc i dokumentacja**, **O Lunie** — skróty do
  odpowiednich stron Ustawień, dokumentacji i informacje z pakietu wydania.

Podglądy: `docs/images/luna-welcome-dark.png` i `luna-welcome-light.png`,
dodatkowo zrzuty poszczególnych stron `luna-welcome-*.png`.

Skróty klawiszowe: `Tab`/`Shift+Tab` (fokus), `Enter` (akcja), `↑`/`↓`
(przewijanie), `?` (dokumentacja), `Esc`/`Ctrl+W` (zamknięcie).

## Zachowanie

- **Wykrywanie live ISO** sprawdza standardowe znaczniki live-boot/casper,
  `rd.live.image` oraz linię poleceń jądra (`boot=live`). Wynik można wymusić
  zmienną `LUNA_LIVE=1` (live) albo `LUNA_LIVE=0` (system zainstalowany).
- Na obrazie live pojawia się pasek **„You're running the Luna live image”**
  z przyciskiem **Install Luna**, który uruchamia `luna-installer`
  (albo program wskazany przez `LUNA_INSTALLER`).
- Na zainstalowanym systemie nie ma przycisku instalatora — zostają skróty do
  Sklepu, Ustawień i dokumentacji.
- **Nazwa i wersja systemu** pochodzą z `os-info` (`/etc/luna-release`,
  `/etc/pagan-release`, `/etc/os-release`): `NAME`/`PRETTY_NAME`, `VERSION_ID`
  (skracana do `0.6.0`), architektura procesu i nazwa sesji (`Wayland`/`X11`).
  `LUNA_SYSTEM_NAME` i `LUNA_VERSION` mogą nadpisać wartości w sesji.
- **Pierwsze kroki są weryfikowane** (moduł `steps`):
  - *Aktualizacje* — sukces w dzienniku Sklepu (`operations.log`) albo sonda
    menedżera pakietów (`checkupdates` / `pacman -Qu` / `apt-get -s upgrade` /
    `dnf check-update`),
  - *Aplikacje* — dodatkowe wpisy `.desktop` poza podstawowymi aplikacjami Luny,
  - *Wygląd* — zmienione `theme.conf` lub pliki tapety/ikon/czcionek,
  - *Możliwości Luny* — odwiedzenie strony „Aplikacje i możliwości”
    (`explored = true` w `welcome.conf`).
- **Dokumentacja** („Read the documentation”) otwiera adres z pakietu wydania
  („os-info”): `LUNA_DOC_URL` → `DOCUMENTATION_URL`/`DOC_URL`/`DOCS_URL`
  z `/etc/luna-release`, `/etc/pagan-release` lub `/etc/os-release` → lokalny
  `share/os-info/docs/index.html`. Gdy wydanie nic nie poda — domyślne
  `https://luna.paganlinux.eu/docs/`. Podobnie `SUPPORT_URL`, `COMMUNITY_URL`,
  `DEVELOP_URL` i `NEWS_URL` można zdefiniować w pliku wydania.
- Powitanie **nie zmienia dysku ani ustawień systemowych**. Uruchamia wyłącznie
  inne aplikacje (`luna-installer`, `luna-store`, `luna-settings`) lub
  `xdg-open` dla dokumentacji. Błąd uruchomienia trafia do paska komunikatu.
- Zamknięcie: kontrolki okna, `Esc` lub `Ctrl+W`. Na obrazie live `Enter`
  uruchamia instalator.
- **Autostart:** `luna-session` uruchamia powitanie przy każdym logowaniu.
  Checkbox w stopce **„Nie uruchamiaj ponownie po zalogowaniu”** zapisuje przy
  zamknięciu okna `$XDG_CONFIG_HOME/luna/welcome.conf` (`autostart = false`),
  który blokuje kolejne uruchomienia. Usunięcie pliku (albo `autostart = true`)
  przywraca powitanie.

## „Co nowego”

Źródło wybiera `news_source` w `$XDG_CONFIG_HOME/luna/welcome.conf`
(`auto` / `file` / `network`) albo zmienna `LUNA_WELCOME_NEWS_SOURCE`:

- `auto` (domyślnie) — plik z dysku, potem sieć (jeśli wydanie podało
  `NEWS_URL`/`RELEASE_NOTES_URL`/`CHANGELOG_URL`), na końcu wbudowane notatki,
- `file` — tylko plik z dysku / wbudowane,
- `network` — najpierw pobranie z sieci (`LUNA_WELCOME_NEWS_URL` lub adres
  z pakietu wydania) przez `curl`/`wget` z limitem czasu, potem fallback do pliku.

Treść z dysku pochodzi z pierwszego dostępnego pliku:

1. `LUNA_WELCOME_NEWS` (własna ścieżka),
2. `$XDG_DATA_HOME/...` (nadpisanie użytkownika),
3. `/usr/local/share/` i `/usr/share/` (oraz katalogi z `XDG_DATA_DIRS`),
   w każdym z nich kolejno:
   `luna/welcome/news.md`, `os-info/release-notes.md`, `os-info/news.md`,
   `pagan-release/release-notes.md`, `pagan-release/news.md`,
4. wbudowanego `data/news.md`.

Format:

```md
## 0.0.8 — 2026-11-05
- Pierwsza zmiana
- Druga zmiana
```

Nagłówek `##` rozpoczyna wydanie, a linie `- ` / `* ` to punkty. Wersję systemu
czytamy z `LUNA_VERSION`, `/etc/luna-release` (`VERSION=`) albo z pierwszego
wydania w notatkach.

## Podgląd bez Waylanda

```sh
cargo run --bin welcome-render -- --live --dark docs/welcome-dark.png
cargo run --bin welcome-render -- --installed docs/welcome.png
```

## Licencja

GNU GPL v3.0 lub nowsza (`GPL-3.0-or-later`) — pełny tekst w [`LICENSE`](LICENSE).
© 2026 Luna Project.
