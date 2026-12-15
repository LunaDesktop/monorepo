# luna-package

Uniwersalny launcher paczek: uruchamia **deb, rpm, paczki Arch, AppImage, `.pag`**
oraz **.exe/.msi przez Wine** na dowolnej dystrybucji Linuksa — bez instalowania
ich w systemie.

Paczka jest rozpakowywana do **prywatnego rootfs** (`~/.local/share/luna-package`),
a program startuje w sandboxie [`bubblewrap`](https://github.com/containers/bubblewrap).
Dzięki temu można pobrać plik `.deb` z Debiana, `.rpm` z Fedory albo `.pkg.tar.zst`
z Archa i uruchomić go na PaganOS — bez `dpkg`, `rpm`, `pacmana` ani roota.

```
luna-package install program.deb     # rozpakuj do rejestru + launcher
luna-package run program.AppImage    # uruchom bez instalowania
luna-package run --installed program # uruchom z rejestru
luna-package extract package.rpm -o ./root
```

## Jak to działa

```
plik .deb/.rpm/.pag/.pkg.tar.zst/.AppImage
        │
        ▼
   ekstrakcja (bsdtar / tar / ar / --appimage-extract)
        │
        ▼
 ~/.local/share/luna-package/<ID>/root   ← prywatny rootfs paczki
        │
        ▼
   bwrap: root paczki = /, system gospodarza = /run/host
```

W sandboxie:

* zawartość paczki jest pod **swoimi oryginalnymi ścieżkami** (`/usr/bin/foo`,
  `/usr/share/foo/...`) — montowana jako `/`,
* biblioteki i narzędzia gospodarza są widoczne pod `/run/host/usr`, `/run/host/bin`,
  a hostowy loader dynamiczny pod `/lib` i `/lib64`,
* brakujące pliki i katalogi gospodarza z `/usr/lib`, `/usr/share` itd. (m.in.
  `libsqlite3.so`, locale, `X11/xkb`) są dowiązywane pod **oryginalne** ścieżki —
  część bibliotek ma w `DT_NEEDED` ścieżki bezwzględne, a `xkbcommon` szuka
  sztywno `/usr/share/X11/xkb`,
* jeśli hostowi brakuje jakiejś biblioteki, a masz zainstalowany runtime Flatpak
  (GNOME/freedesktop), luna-package montuje go read-only i dopisuje do
  `LD_LIBRARY_PATH` **po** katalogach gospodarza — host ma pierwszeństwo,
  runtime uzupełnia tylko braki (np. `libavif.so.16`, `libenchant-2.so.2`).
  Wyłączenie: `LUNA_PACKAGE_NO_FLATPAK_LIBS=1`,
* sieć jest współdzielona (`--share-net`), chyba że podasz `--no-network`,
* sesja graficzna działa przez te same `XDG_RUNTIME_DIR`, `WAYLAND_DISPLAY`
  i `/tmp/.X11-unix`, więc aplikacje GUI po prostu startują.

Nic nie jest instalowane do systemu gospodarza. Rejestr, rootfs paczek i cache
można w każdej chwili usunąć.

## GUI (`luna-package-gui`)

Okno na libLunie (bez GTK) do zarządzania paczkami:

```sh
luna-package-gui
luna-package-gui ~/Downloads/program.deb   # od razu instalator lub uruchomienie
```

**Klik w plik paczki** (deb, rpm, AppImage, `.pag`, Arch, `.exe`, `.msi`) otwiera „Paczki”:

* jeśli ta paczka jest już zainstalowana (to samo ID albo ten sam plik źródłowy)
  — od razu ją **uruchamia**,
* jeśli nie — pokazuje **instalator** z nazwą, wersją i formatem oraz przyciskami
  **Zainstaluj i uruchom / Tylko zainstaluj / Anuluj** (Enter = zainstaluj i uruchom).

Instalator `--user` rejestruje też skojarzenia MIME (`xdg-mime default`), więc
plik `.deb`/`.rpm`/`.AppImage`/`.pag`/`.pkg.tar.*` domyślnie otwiera Paczki.

* lista zainstalowanych paczek z przyciskami **Uruchom / Info / Usuń**,
* **„Dodaj paczkę…”** otwiera wbudowany wybór pliku — pokazuje katalogi i pliki
  w obsługiwanych formatach, a format każdego pliku jest **wykrywany automatycznie**
  (magic + rozszerzenie), z podglądem „Wykryto: deb — nazwa wersja”,
* pole ścieżki wykrywa format na bieżąco podczas wpisywania,
* **przeciągnij i upuść** pliki na okno — obsługiwane paczki instalują się od razu,
* w oknie instalatora jest checkbox **„Dodaj do menu aplikacji”** (domyślnie włączony),
* pliki `.exe`/`.msi` są rozpoznawane i uruchamiane przez Wine (jeśli jest dostępne),
* AppImage z wieloma programami działa od razu: GUI używa `AppRun` albo `Exec=`
  z pliku `.desktop` (gdy trzeba wybrać inny program, użyj CLI z `--exec`),
* jeśli program nie wystartuje, GUI pokazuje pierwszy wiersz błędu (np. brakującą
  bibliotekę), a pełne wyjście zapisuje w `~/.cache/luna-package/gui-run.log`.
* przełącznik **„Wszystkie pliki”** pokazuje też pliki o nieznanym formacie
  (np. żeby sprawdzić, dlaczego nie zostały rozpoznane).

GUI korzysta z tych samych modułów co CLI (wspólna biblioteka `luna_package`),
więc oba interfejsy mają identyczne zachowanie ekstrakcji, rejestru i sandboxa.

## Wymagania

| Narzędzie | Rola | Wymagane |
| --- | --- | --- |
| `bsdtar` (libarchive) | czyta deb/rpm/Arch/tar bez `dpkg-deb`/`rpm2cpio` | tak (albo `tar` + `ar` + `xz`/`zstd`) |
| `bwrap` (bubblewrap) | sandbox | zalecane; bez niego jest fallback `--no-sandbox` |
| `wine` lub Flatpak `org.winehq.Wine` | uruchamianie `.exe`/`.msi` | tylko dla Windows |
| FUSE | montowanie AppImage w miejscu | opcjonalne; bez FUSE używane jest `APPIMAGE_EXTRACT_AND_RUN=1` |

`bsdtar` nie jest wymagany, jeśli w systemie są `tar`, `ar`, `xz`, `zstd` i `rpm2cpio`.
`luna-package` wybiera pierwszy dostępny zestaw narzędzi.

## Budowanie

```sh
cd apps/luna-package
cargo build --release --locked
# binarka: target/release/luna-package

cd ../luna-package-gui
cargo build --release --locked
# binarka GUI: target/release/luna-package-gui
```

Workspace nie ma **żadnych zależności z crates.io** — parsowanie JSON i argumentów
jest wbudowane. Dzięki temu build działa w pełni offline (`cargo build --offline`).

Instalacja user-level:

```sh
./scripts/install.sh --user --only package
```

albo systemowo (receptura PaganOS `de/luna-package/PAGBUILD.yaml`).

## Komendy

### `install <plik>... [--name NAZWA] [--force]`

Rozpakowuje paczkę do rejestru i tworzy launcher w `~/.local/bin`:

```
~/.local/share/luna-package/<ID>/root   — rozpakowana paczka
~/.local/share/luna-package/<ID>/home   — prywatny HOME aplikacji
~/.local/share/luna-package/<ID>/package.info
~/.local/bin/<nazwa>                    — skrypt uruchamiający `run --installed <ID>`
```

```sh
luna-package install hello_1.2_amd64.deb
luna-package install app.rpm --name moja-aplikacja
luna-package install app.pkg.tar.zst --force   # nadpisz istniejący wpis
```

`--name` nadaje własną nazwę (launcher i ID); bez niego nazwa i wersja pochodzą
z metadanych paczki (`control`, `.PKGINFO`, `metadata.json`) albo z nazwy pliku.

Domyślnie instalacja tworzy też **wpis w menu aplikacji**
(`~/.local/share/applications/luna-package-<ID>.desktop`). Wyłączysz go przez
`--no-menu`; `remove` usuwa wpis razem z paczką.

**AppImage z kilkoma programami.** Przy instalacji wybierany jest kanoniczny
punkt wejścia obrazu: `AppRun`, a gdy go nie ma — `Exec=` z pliku `.desktop`
w środku AppImage. Dopiero gdy to nie wystarcza (zwykłe archiwum z wieloma
binarkami), trzeba wskazać program: `--exec /usr/bin/foo`. Nieudana instalacja
nie zostawia po sobie połowicznego wpisu w rejestrze.

### `run <plik> [opcje] [-- argumenty]`

Uruchamia paczkę bez instalowania. Paczka jest rozpakowywana do
`~/.cache/luna-package/` (cache jest odświeżany, gdy zmieni się plik źródłowy).

```sh
luna-package run program.AppImage
luna-package run hello.deb -- --wersja
luna-package run app.rpm --exec /opt/app/app
```

AppImage jest uruchamiany bezpośrednio (jest samowystarczalny), bez sandboxa.
Dla AppImage z kilkoma programami `--exec` rozpakowuje obraz i uruchamia
wskazany program w sandboxie, np. `run app.AppImage --exec usr/bin/tool`.

Opcje:

| Opcja | Znaczenie |
| --- | --- |
| `--installed <ID>` | uruchom paczkę z rejestru zamiast pliku |
| `--exec ŚCIEŻKA` | wskaż program w paczce, gdy heurystyka nie trafi |
| `--no-sandbox` | bez `bwrap` (paczka widzi system gospodarza) |
| `--share-home` | udostępnij prawdziwy `$HOME` zamiast prywatnego |
| `--no-network` | odetnij sieć |
| `--extract-and-run` | AppImage: wymuś rozpakowanie zamiast FUSE |

### `run --installed <ID> [-- argumenty]`

Uruchamia paczkę z rejestru. To robią launchery z `~/.local/bin`:

```sh
luna-package run --installed hello-1.2 -- --wersja
```

### `list`

Tabela zainstalowanych paczek: ID, nazwa, wersja, format, program.

### `info <ID|nazwa>`

Szczegóły wpisu: format, źródło, program, launcher, rootfs.

### `remove <ID|nazwa>...`

Usuwa rootfs, prywatny HOME i launcher. Launcher jest kasowany **tylko** wtedy,
gdy zawiera znacznik `luna-package: <ID>` — cudze pliki w `~/.local/bin` zostają.

### `extract <plik> [-o KATALOG]`

Tylko rozpakowuje zawartość paczki (bez launchera i uruchamiania). Domyślnie
tworzy `<nazwa>-root` obok pliku.

```sh
luna-package extract package.rpm -o ./root
```

## Format `.pag`

Paczka PaganOS to `tar.xz` z `metadata.json` i `data.tar.xz`:

```
metadata.json   {"name": "...", "version": "...", "release": 1, "description": "..."}
data.tar.xz     właściwe pliki paczki
```

`luna-package` czyta `metadata.json` (własny parser JSON, obsługa `\uXXXX`),
a następnie rozpakowuje `data.tar.xz`.

## Windows `.exe` / `.msi` (Wine)

Pliki PE są wykrywane po magic `MZ`/rozszerzeniu `.exe`, a instalatory po `.msi`.
Nie ma tu rootfs do rozpakowania — luna-package tworzy **prywatny prefix Wine**:

```
~/.local/share/luna-package/<ID>/program.exe
~/.local/share/luna-package/<ID>/wineprefix/
```

```sh
luna-package run setup.exe          # uruchom przez Wine (prefix w cache)
luna-package install app.exe        # skopiuj + launcher + wpis w menu
luna-package install program.msi    # msiexec /i w prywatnym prefixie
```

Wine jest wykrywany automatycznie: najpierw natywne `wine`/`wine64`, potem
Flatpak `org.winehq.Wine`. Gdy go nie ma, komunikat mówi wprost, co zainstalować.

**Ograniczenia:** to nie jest sandbox `bwrap` — Wine potrzebuje szerokiego
dostępu do hosta. Anty-cheat, sterowniki jądra i część DRM nie zadziałają.
Instalatory zostawiają aplikację w `drive_c` prefixu; dla portable `.exe`
launcher od razu uruchamia skopiowany plik.

## Wpis w menu aplikacji

Każda instalacja domyślnie dodaje wpis `.desktop`:

```
~/.local/share/applications/luna-package-<ID>.desktop
Exec=<launcher>   X-Luna-Package-Id=<ID>
```

W GUI jest do tego checkbox **„Dodaj do menu aplikacji”** w oknie instalatora.
Przy ponownej instalacji z `--no-menu` (albo odznaczonym checkboxem) stary wpis
jest usuwany. `luna-package remove <ID>` kasuje wpis tylko wtedy, gdy zawiera
nasz znacznik `X-Luna-Package-Id`.

## Zmienne środowiskowe

| Zmienna | Domyślnie | Znaczenie |
| --- | --- | --- |
| `LUNA_PACKAGE_DIR` | `~/.local/share/luna-package` | rejestr zainstalowanych paczek |
| `LUNA_PACKAGE_CACHE` | `~/.cache/luna-package` | cache paczek uruchamianych ad hoc |
| `LUNA_PACKAGE_BSD_TAR` | — | ścieżka do `bsdtar` |
| `LUNA_PACKAGE_BIN` | — | ścieżka do binarki CLI używanej przez launchery i GUI |
| `LUNA_PACKAGE_ALLOW_ROOT` | — | pozwól uruchamiać paczki jako root (domyślnie zabronione) |
| `LUNA_PACKAGE_NO_FLATPAK_LIBS` | — | nie używaj bibliotek z runtime'ów Flatpak jako uzupełnienia braków |

## Ograniczenia

* **To nie jest pełny rootfs dystrybucji.** Paczka widzi biblioteki gospodarza
  pod `/run/host/...` oraz pod oryginalnymi ścieżkami (`/usr/lib`, `/usr/share`).
  Program linkowany z biblioteką, której nie ma **ani w paczce, ani w systemie**,
  nie wystartuje — wtedy trzeba doinstalować bibliotekę w systemie albo użyć
  wersji AppImage (AppImage zwykle wiezie własne biblioteki).
* Programy wymagające **usług systemowych** (systemd, D-Bus systemowy, polkit)
  mogą nie działać w sandboxie. Sesja użytkownika (Wayland, X11, D-Bus, PipeWire)
  jest udostępniana.
* Uzupełnianie bibliotek z runtime'ów Flatpak pomaga przy pojedynczych brakach,
  ale **mieszanie** hostowego stosu graficznego (np. webkit) z bibliotekami runtime
  może nie wystarczyć — wtedy użyj wersji AppImage albo doinstaluj brakujące
  biblioteki systemowo.
* AppImage działa poza sandboxem — jest samowystarczalny i sam zarządza swoim
  rootfs. Przy braku FUSE jest rozpakowywany do katalogu tymczasowego.
* **RPM** jest czytany przez `bsdtar`; bez niego potrzebne są `rpm2cpio` i `cpio`.
* Nie uruchamiaj jako root. Jeśli naprawdę musisz: `LUNA_PACKAGE_ALLOW_ROOT=1`.

## Dodanie nowego formatu

1. Dopisz wariant do `Format` w `src/format.rs` i rozpoznawanie w `detect_from`.
2. W `src/extract.rs` dodaj gałąź w `extract_to` (najczęściej wystarczy
   `extract_raw`, które obsługuje wszystko, co czyta `bsdtar`).
3. Jeśli format ma metadane, dopisz parser w `src/metadata.rs`.
4. Dodaj testy jednostkowe rozpoznawania i parsowania (bez systemu plików).

## Testy

```sh
cargo test --locked
cargo clippy --all-targets -- -D warnings
```
