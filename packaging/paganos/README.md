# Receptury PaganOS dla libLuna i Selene

**English** — `PAGBUILD.yaml` recipes for the **PaganOS** build system (`pagbuild`/`pag`),
packaging **libLuna** (the GUI toolkit) and **Selene** (the Wayland compositor). They follow
the conventions of the central `recipes` repo (`https://git.paganlinux.eu/recipes.git`):
a local source tarball, `cargo build --release --locked`, files installed into `${PKGDIR}`.

**Polski** — receptury `PAGBUILD.yaml` dla systemu budowania **PaganOS** (`pagbuild`/`pag`),
pakietujące **libLunę** (toolkit GUI) oraz **Selene** (kompozytor Wayland). Trzymają się
konwencji centralnego repo `recipes`: lokalny tarball źródła, `cargo build --release --locked`,
pliki instalowane do `${PKGDIR}`.

## Zawartość

| Plik | Rola |
| --- | --- |
| `de/libluna/PAGBUILD.yaml` | pakiet `libluna` — tłumaczenia i przykładowe motywy (bez demo — to osobny, opcjonalny pakiet `luna-demo` dla deweloperów) |
| `de/selene/PAGBUILD.yaml` | pakiet `selene` — binarka kompozytora, skrypt sesji i wpis sesji Wayland |
| `de/selene/luna-session` | launcher sesji (ustawia `XDG_*` i `SELENE_BACKEND`) |
| `de/selene/selene.desktop` | wpis do `/usr/share/wayland-sessions` |
| `de/luna-settings/PAGBUILD.yaml` | pakiet `luna-settings` — centrum ustawień (wygląd, ekran logowania, sieć, dźwięk, wejście), ikony i tłumaczenia |
| `de/luna-shell/PAGBUILD.yaml` | pakiet `luna-shell` — powłoka, ekran blokady, keyring, agent polkit, korektor dźwięku, pomocnik kont |
| `de/luna-greeter/PAGBUILD.yaml` | pakiet `luna-greeter` — ekran logowania (frontend greetd), skrypt sesji greetera i domyślna tapeta |
| `de/luna-desktop/PAGBUILD.yaml` | **metapakiet** `luna-desktop` — kompozytor, powłoka, Ustawienia i usługi systemowe w jednej instalacji |
| `de/xdg-desktop-portal-luna/PAGBUILD.yaml` | pakiet `xdg-desktop-portal-luna` — natywny backend portali (FileChooser + Settings) na libLunie, bez GTK/GNOME |
| `de/luna-package/PAGBUILD.yaml` | pakiet `luna-package` — CLI + GUI (`luna-package-gui`) do uruchamiania paczek (deb, rpm, Arch, AppImage, pag, exe/msi przez Wine) z sandboxem `bubblewrap` |
| `make-tarball.sh` | generuje tarball i składa gotowy katalog `out/` z uzupełnionymi sha256 |

Oba pakiety budują się z **tego samego** tarballa, ale każdy z **własnego workspace'u**
(`libluna/`, `selene/`) — dzięki temu można je wydawać i aktualizować
niezależnie. Katalog w tarballu to
`luna-${pkgver}/`, stąd `cd luna-${pkgver}` w fazach `build:`.

## Jak zrobić wydanie receptur

```sh
# 1) Zapisz stan, który chcesz spakować (receptury biorą `git archive HEAD`).
git add -A && git commit -m "release: 0.0.1"

# 2) Wygeneruj tarball + uzupełnij sha256 (powstaje packaging/paganos/out/).
packaging/paganos/make-tarball.sh

# 3) Skopiuj do centralnego repo receptur i zbuduj.
cp -r packaging/paganos/out/de/libluna  <recipes>/de/libluna
cp -r packaging/paganos/out/de/selene   <recipes>/de/selene
pagbuild <recipes>/de/libluna/PAGBUILD.yaml
pagbuild <recipes>/de/selene/PAGBUILD.yaml
```

Szablony w `de/*/PAGBUILD.yaml` mają tokeny (`__TARBALL_SHA256__` itd.) i **nie** zawierają
sum — te wpisuje dopiero skrypt, bo zależą od konkretnego commita/taga.

## Zależności

- **runtime:** `libxkbcommon` (linkowane dynamicznie — potwierdzone `ldd`) oraz `dejavu-ttf`
  (toolkit ładuje `DejaVuSans.ttf` z `/usr/share/fonts`; jeśli jest `adwaita-fonts`, użyje go
  jako pierwszego).
- **build:** `rustc` (dostarcza `cargo`). Crates pobiera `cargo`; brak `-sys` wymagających
  `pkg-config` (wayland-client buduje się z czysto-rdzeniowym backendem — brak `libwayland.so`).

## Uwagi

- `Selene` to kompozytor Wayland; wpis sesji startuje na DRM/KMS (`SELENE_BACKEND=drm`).
  Gdy master DRM trzyma inna sesja, Selene **bezpiecznie** spada do wyjścia nested.
- `XDG_RUNTIME_DIR` pochodzi od menedżera sesji; gdy go brak (np. `pam_systemd` nie założył
  sesji), `luna-session` i sam Selene wybierają katalog awaryjnie (`/run/user/<uid>`, dalej
  prywatny `0700` pod `$TMPDIR`).
- Wejście w trybie DRM (evdev) to kolejny krok — póki go nie ma, sesja jest „podglądowa”.
- `selene` nie deklaruje zależności od pakietu `libluna`, bo linkuje toolkit statycznie
  (Rust) — zależność nie jest potrzebna w runtime.

## Metapakiet `luna-desktop`

`de/luna-desktop/PAGBUILD.yaml` nie buduje źródeł — spina to, co musi być w systemie,
żeby **beta** dała się zainstalować jedną komendą (`pag install luna-desktop`).
Zależności są podzielone na dwie grupy:

1. **Pakiety Luny:** `libluna`, `selene`, `luna-shell`, `luna-settings`, `luna-files`,
   `luna-terminal`, `luna-greeter`.
2. **Usługi systemowe** (interfejs tylko z nich korzysta — nie piszemy własnych demonów):
   `networkmanager` + `wpa_supplicant` (sieć i VPN), `bluez` (Bluetooth),
   `polkit` (autoryzacja zmian profili, drukowania i kolorów; agent `luna-polkit`),
   `pipewire` + `wireplumber` (dźwięk), `upower` (bateria),
   `power-profiles-daemon` (profile zasilania), `cups` (drukarki),
   `colord` (profile kolorów ICC), `xdg-utils` (domyślne aplikacje: `xdg-mime`),
   `xdg-desktop-portal`
   (przyszłe portale powiadomień/plików), `libxkbcommon` i `dejavu-ttf`.

Warstwa sieci w Ustawieniach (`luna::network`) nie linkuje żadnej biblioteki
NetworkManagera — rozmawia z nim po D-Busie. Dlatego pakiet `luna-settings`
wystarczy zainstalować obok `networkmanager`, a metapakiet nie musi nic kompilować.

Receptury `luna-shell`, `luna-settings`, `luna-greeter` i `selene` już są w repo; gdy dołączą
`luna-files` i `luna-terminal`, metapakiet rozwiąże się w całości.
Do tego czasu można go traktować jako **listę kontrolną zależności** dla bety.

Receptura `luna-shell` (`de/luna-shell/PAGBUILD.yaml`) instaluje także pomocniki
z workspace'u `luna/`: **`bin/luna-accounts`** (konta i hasła z Ustawień) oraz
**`bin/luna-eq`** + **`lib/luna/libluna-eq.so`** (korektor dźwięku). Bez nich
Ustawienia pokazują komunikat o brakującym pomocniku — dlatego `luna-accounts`
musi być w tym samym pakiecie co `luna-shell` (metapakiet zależy od obu).
Wzorzec plików jest w `scripts/install.sh` (komponent `luna`).

> Uwaga: `pkgver` receptur (`0.0.5`) odpowiada wersji `libluna/Cargo.toml`,
> bo z niej `make-tarball.sh` bierze nazwę tarballa (`luna-${pkgver}.tar.gz`).
