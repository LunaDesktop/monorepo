# xdg-desktop-portal-luna

Natywny backend portali XDG dla środowiska **Luna** — bez GTK i bez GNOME.
Proces zarejestrowany na sesyjnej magistrali jako
`org.freedesktop.impl.portal.desktop.luna` obsługuje dziś:

| Interfejs | Metody | Stan |
| --- | --- | --- |
| `FileChooser` | `OpenFile`, `SaveFile`, `SaveFiles` | okno na libLunie, filtry glob/MIME, podgląd |
| `AppChooser` | `ChooseApplication`, `UpdateChoices` | natywne okno wyboru aplikacji |
| `Access` | `AccessDialog` | natywne okno zgody Deny/Grant |
| `Settings` | `Read`, `ReadAll`, `SettingChanged` | motyw, akcent, kontrast i ograniczenie animacji |
| `Wallpaper` | `SetWallpaperURI` | zapis tapety do `wallpaper.conf` |
| `Email` | `ComposeEmail` | uruchomienie `luna-email` z gotowym szkicem |
| `Account` | `GetUserInformation` | zgoda użytkownika, login, nazwa i awatar |
| `Lockdown` | właściwości | blokady sesji w pamięci |
| `Inhibit` | `Inhibit`, `CreateMonitor` | uchwyt blokady przez `Request.Close` |
| `Notification` | `AddNotification`, `RemoveNotification` | przekazanie do `org.freedesktop.Notifications` wraz z akcjami i ikonami |
| `Print` | `PreparePrint`, `Print` | okno wyboru drukarki CUPS, token i zlecenie `lp` |
| `DynamicLauncher` | `PrepareInstall`, `RequestInstallToken` | potwierdzenie instalacji skrótu przez okno zgody |

Pozostałe interfejsy spoza tej listy są celowo wyłączone w `luna-portals.conf`.

## Dlaczego osobny backend

Backend GTK (`xdg-desktop-portal-gtk`) linkuje `libgnome-desktop` (tapeta) i nie
wstaje w systemie bez GNOME. Zamiast go łatać, Luna ma własny backend: okno
wyboru pliku rysuje `libluna-platform` + `libluna-widgets`, a ustawienia czyta
z tego samego `theme.conf`, którego używa powłoka i Ustawienia Luny.

## Jak to działa

- Okno powstaje **dopiero po żądaniu** — proces czeka na magistrali i nie trzyma
  ukrytego okna w tle.
- Dla każdego żądania eksportowany jest obiekt
  `org.freedesktop.impl.portal.Request` pod ścieżką `handle`, więc frontend może
  je anulować (`Close`); `Close` budzi pętlę GUI przez `WakeHandle` (bez
  odpytywania co klatkę).
- Wynik to lista URI `file://…` (kodowanie procentowe bajtów ścieżki).
- `Settings` czyta `ThemeSettings::load()` i `AccessibilitySettings::load()` przy
  każdym wywołaniu, a obserwator plików emituje `SettingChanged`, więc zmiana
  motywu lub dostępności jest widoczna bez restartu portalu.

## Wybór backendu

Pliki instalacyjne:

- `/usr/share/xdg-desktop-portal/portals/luna.portal` — deklaracja interfejsów,
- `/usr/share/xdg-desktop-portal/luna-portals.conf` — wybór backendów w sesji,
- `/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.luna.service`,
- `/usr/lib/systemd/user/xdg-desktop-portal-luna.service`.

W `luna-portals.conf` jest `default=none`. To istotne: bez tego frontend po
interfejsie nieobsługiwanym przez Lunę sięgałby do systemowego `default=gtk`
i próbował uruchomić zepsuty backend GTK (kilkadziesiąt sekund oczekiwania przy
każdym interfejsie). `none` kończy wybór natychmiast.

## Budowanie i testy

```sh
cd apps/xdg-desktop-portal-luna
cargo build --release
cargo test
cargo clippy --all-targets
```

Test dymny przez **frontend** (`xdg-desktop-portal`), który otwiera okno na 3 s
i zamyka je przez `Request.Close`:

```sh
cargo run --example portal-smoke
```

Bezpośredni test backendu (bez GUI, bez frontendu) — ustawienia:

```sh
busctl --user call org.freedesktop.impl.portal.desktop.luna \
  /org/freedesktop/portal/desktop \
  org.freedesktop.impl.portal.Settings Read ss \
  org.freedesktop.appearance color-scheme
```

## Instalacja bez roota (test)

```sh
./scripts/install.sh --user --only portal --no-build
systemctl --user restart xdg-desktop-portal.service
```

`--user` instaluje jednostkę systemd w `~/.local/share/systemd/user` (to
katalog, który systemd naprawdę przeszukuje) oraz plik aktywacji D-Bus w
`~/.local/share/dbus-1/services`.

## Droga dalej

Kolejne ulepszenia, które warto dodać:

- osadzanie okna w oknie aplikacji (`xdg-foreign`, `parent_window`),
- opcje zadania druku (liczba kopii, zakres stron) w oknie `Print`.
