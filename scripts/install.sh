#!/usr/bin/env bash
# Instalator środowiska Luna (libLuna + Selene + powłoka Luna) na zwykłym PC.
#
# Buduje binarki w trybie release i instaluje je do prefiksu (domyślnie /usr/local):
#   bin/selene, bin/luna-shell, bin/luna-session
#   bin/luna-greeter, bin/luna-greeter-config, bin/luna-greeter-session (ekran logowania dla greetd)
#   bin/luna-settings (centrum ustawień; zapis ekranu logowania przez pkexec)
#   bin/luna-store (sklep: pacman/pag/apt/dnf/emerge/Flatpak + aktualizacje)
#   bin/luna-store-update + jednostki systemd --user (okresowe sprawdzanie aktualizacji)
#   bin/luna-welcome (powitanie, nowości, skrót do instalatora na live ISO)
#   bin/luna-installer (kreator instalacji systemu Luna z obrazu live)
#   bin/luna-iso (kreator własnej dystrybucji / live ISO z luna-installer;
#                silnik budowy wbudowany w binarkę, tryb headless przez pkexec)
#   libexec/luna/luna-install-backend (referencyjny backend instalacji, pkexec)
#   bin/luna-eq, lib/luna/libluna-eq.so (korektor graficzny: CLI + wtyczka LADSPA)
#   bin/luna-accounts (pomocnik roota: dodawanie kont i zmiana haseł przez sudo)
#   lib/luna/luna-usb-pam (pomocnik PAM: logowanie kluczem USB)
#   lib/luna/luna-usb-key (pomocnik roota: tworzenie kluczy USB)
#   lib/luna/luna-usb-mount (pomocnik roota: automatyczne montowanie nośników USB)
#   lib/systemd/system/luna-usb-mount@.service + luna-usb-mount-detach@.service
#   share/luna/udev/70-luna-usb-mount.rules (kopiowana też do /etc/udev/rules.d)
#   bin/luna-security (monitor prywatności: mikrofon/kamera/sieć + zgody aplikacji)
#   bin/luna-terminal (emulator terminala: PTY + VT100/xterm na libLunie)
#   bin/luna-media (przeglądarka obrazów i filmów: libLuna + ffmpeg)
#   bin/luna-clock (czas: zegar, minutnik, stoper, strefy czasowe i kalendarz)
#   bin/luna-calculator (kalkulator standardowy i naukowy)
#   bin/luna-tasks (menedżer procesów i monitor systemu)
#
# Demo/galeria widgetów (`bin/luna-demo`, `bin/luna-gallery`, `bin/luna-showcase`)
# to dokumentacja dla deweloperów — **nie** instalujemy jej u zwykłych użytkowników.
# Włącza się ją jawnie przez `--with-demo` (albo `--only demo`).
#
#   share/wayland-sessions/selene.desktop   (sesja „Luna” w menedżerze logowania)
#   share/icons/hicolor/scalable/apps/luna.svg   (ikona sesji)
#   share/icons/hicolor/<N>x<N>/apps/luna.png     (rastrowe, dla greeterów bez SVG)
#   share/icons/Luna-Icons/                       (pastelowy pakiet PNG 16–512 px + SVG, freedesktop)
#   share/pixmaps/luna.png
#   share/luna/i18n/*.lang, share/luna/themes/*.theme
#   share/luna/greetd/config.toml.example   (konfiguracja greetd dla Luny)
#   share/licenses/luna/LICENSE
#
# Przykłady:
#   ./scripts/install.sh                      # instalacja do /usr/local (wymaga uprawnień)
#   sudo ./scripts/install.sh --prefix /usr
#   ./scripts/install.sh --destdir /tmp/test --prefix /usr   # instalacja „do paczki”/testowa
#   ./scripts/install.sh --dry-run            # tylko pokaż, co zostanie zrobione
#   sudo ./scripts/install.sh --uninstall     # usuń zainstalowane pliki
#   sudo ./scripts/install.sh --only terminal # aktualizuj TYLKO terminal (nie całe środowisko)
#   ./scripts/install.sh --components selene,luna,files,editor  # wybrane komponenty
#   ./scripts/install.sh --build-only --components files        # tylko zbuduj (bez instalacji)
#   sudo ./scripts/install.sh --with-demo     # doinstaluj demo/galerię widgetów (dev)
#   sudo ./scripts/install.sh --keep-old      # nadpisz pliki bez usuwania starej wersji
#   ./scripts/install.sh --user --only store  # instalacja bez roota do ~/.local
#
# Domyślnie instalator robi **czystą instalację**: najpierw usuwa pliki starej
# wersji (także te, których nowa wersja już nie buduje), potem kopiuje nowe.
#
# Test bez psucia systemu:  ./scripts/install.sh --destdir /tmp/luna-test --prefix /usr --no-build

set -euo pipefail

prog="$(basename "$0")"
root="$(cd "$(dirname "$0")/.." && pwd)"

prefix="/usr/local"
destdir=""
do_build=1
dry_run=0
uninstall=0
keep_old=0
purge_stale=0
user_install=0
components=""
with_demo=0
build_only=0
install_deps=0

# Znajduje cargo: $CARGO → PATH → typowe lokalizacje rustup/systemowe.
find_cargo() {
    if [ -n "${CARGO:-}" ]; then
        if command -v "$CARGO" >/dev/null 2>&1 || [ -x "$CARGO" ]; then
            printf '%s' "$CARGO"; return 0
        fi
    fi
    if command -v cargo >/dev/null 2>&1; then
        printf 'cargo'; return 0
    fi
    local c
    for c in "$HOME/.cargo/bin/cargo" /usr/local/bin/cargo /usr/bin/cargo; do
        if [ -x "$c" ]; then printf '%s' "$c"; return 0; fi
    done
    return 1
}

usage() {
    cat <<EOF
$prog — instalator środowiska Luna

Użycie: $prog [opcje]

  --prefix DIR     prefiks instalacji (domyślnie /usr/local)
  --destdir DIR    katalog pośredni (DESTDIR) — instalacja „do paczki”/testowa
  --no-build       nie buduj binarek (użyj istniejących z target/release)
  --dry-run        pokaż planowane operacje, nic nie zmieniaj
  --uninstall      usuń zainstalowane pliki
  --keep-old       nie usuwaj starej wersji przed instalacją
                   (domyślnie: czysta instalacja — najpierw \`rm\`, potem nowe pliki)
  --purge-stale    usuń z PATH inne kopie selene/luna-* (np. stare /usr/bin/selene),
                   które sesja mogłaby uruchomić zamiast nowej instalacji
  --user           instalacja bez roota do ~/.local (bin, share, aplikacje)
  --only NAME      wybrany komponent (można podawać wielokrotnie lub listę
                   po przecinku): base, selene, luna, greeter, demo, settings,
                   files, media, clock, calculator, tasks, store, welcome,
                   installer, editor, email, terminal, portal, package,
                   clipboard, icons, iso
  --components LIST  to samo co --only, ale dla listy komponentów
                   (np. --components selene,luna,files,editor)
  --build-only     tylko zbuduj wybrane komponenty (bez instalowania)
  --install-deps   doinstaluj brakujące zależności systemowe (scripts/deps.sh)
  --with-demo      doinstaluj demo/galerię widgetów (luna-demo, luna-gallery,
                   luna-showcase). Domyślnie pomijane — to narzędzie dla
                   deweloperów, nie część pulpitu dla zwykłego użytkownika.
  -h, --help       ta pomoc

Zmienne: CARGO (domyślnie: cargo), PREFIX, DESTDIR,
         LUNA_SYSTEM_NAME (nadpisuje nazwę systemu w tytule/launcherze)
EOF
}

allowed_components="base selene luna greeter demo settings files media clock calculator tasks store welcome installer editor email terminal portal package clipboard icons iso"

add_component() {
    local c="$1"
    case " $allowed_components " in
        *" $c "*) ;;
        *) echo "nieznany komponent: $c (dozwolone: ${allowed_components// /, })" >&2; exit 2 ;;
    esac
    case " $components " in
        *" $c "*) ;;
        *) components="${components:+$components }$c" ;;
    esac
}

add_component_list() {
    local raw="${1//,/ }" item
    for item in $raw; do
        [ -n "$item" ] || continue
        add_component "$item"
    done
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) prefix="$2"; shift 2 ;;
        --prefix=*) prefix="${1#*=}"; shift ;;
        --destdir) destdir="$2"; shift 2 ;;
        --destdir=*) destdir="${1#*=}"; shift ;;
        --no-build) do_build=0; shift ;;
        --dry-run) dry_run=1; shift ;;
        --uninstall) uninstall=1; shift ;;
        --keep-old) keep_old=1; shift ;;
        --purge-stale) purge_stale=1; shift ;;
        --user) prefix="${HOME:?brak HOME}/.local"; user_install=1; shift ;;
        --only) add_component_list "$2"; shift 2 ;;
        --only=*) add_component_list "${1#*=}"; shift ;;
        --components) add_component_list "$2"; shift 2 ;;
        --components=*) add_component_list "${1#*=}"; shift ;;
        --build-only) build_only=1; shift ;;
        --install-deps) install_deps=1; shift ;;
        --with-demo) with_demo=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "nieznana opcja: $1" >&2; usage; exit 2 ;;
    esac
done

# `--only demo` / `--components ...,demo,...` jest równoważne `--with-demo`.
case " $components " in
    *" demo "*) with_demo=1 ;;
esac

# Pusta lista komponentów = wszystkie. Inaczej wybór jest przecięciem.
comp_selected() {
    [ -z "$components" ] && return 0
    case " $components " in
        *" $1 "*) return 0 ;;
        *) return 1 ;;
    esac
}

# Nie budujemy jako root: pliki w `target/` i cache Cargo byłyby root-owned,
# a kompilacja uruchamia build-script'y. Build robi użytkownik, instalacja root.
if [ "$do_build" = 1 ] && [ "$(id -u)" -eq 0 ] \
        && [ "${LUNA_ALLOW_ROOT_BUILD:-0}" != "1" ]; then
    echo "budowanie jako root jest zabronione" >&2
    echo "  najpierw zbuduj jako użytkownik:  make build" >&2
    echo "  potem zainstaluj:                sudo $0 --no-build" >&2
    echo "  (świadomy wyjątek dla CI: LUNA_ALLOW_ROOT_BUILD=1)" >&2
    exit 1
fi

dest="${destdir}${prefix}"

# Jednostki `systemd --user` systemd szuka w `$XDG_DATA_HOME/systemd/user`
# (`~/.local/share/systemd/user`), a nie w `~/.local/lib/systemd/user`.
# Przy instalacji systemowej poprawny jest `<prefix>/lib/systemd/user`.
if [ "$user_install" = 1 ]; then
    systemd_user_dir="$dest/share/systemd/user"
else
    systemd_user_dir="$dest/lib/systemd/user"
fi

# Katalog domowy **użytkownika**, który uruchomił instalator. Pod `sudo` `HOME`
# bywa `/root` — a stare binarki testowe leżą zwykle w `~użytkownik/.local/bin`
# i mają pierwszeństwo przed systemowymi (sesja Luny dodaje ten katalog do PATH).
user_home="${HOME:-}"
if [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    sudo_home="$(getent passwd "$SUDO_USER" 2>/dev/null | cut -d: -f6)"
    [ -n "$sudo_home" ] && user_home="$sudo_home"
fi

# Wszystkie niezależne workspace'y budują do wspólnego target/, dzięki czemu
# instalator i `make build` widzą te same binarki. Można nadpisać CARGO_TARGET_DIR.
: "${CARGO_TARGET_DIR:=$root/target}"
case "$CARGO_TARGET_DIR" in
    /*) ;;
    *) CARGO_TARGET_DIR="$root/$CARGO_TARGET_DIR" ;;
esac
export CARGO_TARGET_DIR
lib="$CARGO_TARGET_DIR/release"

# Typowa pułapka: target/ po wcześniejszym `sudo cargo build` należy do roota.
# Gdy instalator działa pod sudo, od razu przywracamy własność użytkownikowi.
if [ "$dry_run" = 0 ] && [ "$do_build" = 1 ]; then
    if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
        chown -R "$SUDO_USER" "$CARGO_TARGET_DIR" 2>/dev/null || true
    elif [ "$(id -u)" -ne 0 ] && [ -d "$CARGO_TARGET_DIR" ]; then
        if find "$CARGO_TARGET_DIR" -maxdepth 4 -user 0 -print -quit 2>/dev/null | grep -q .; then
            echo "katalog $CARGO_TARGET_DIR zawiera pliki należące do roota (po wcześniejszym sudo)" >&2
            echo "napraw:  sudo chown -R \$(id -u):\$(id -g) '$CARGO_TARGET_DIR'" >&2
            echo "albo:    sudo rm -rf '$CARGO_TARGET_DIR'" >&2
            exit 1
        fi
    fi
fi

say() { printf '%s\n' "$*"; }
step() { printf '\n\033[1m%s\033[0m\n' "$*"; }
do_cmd() { if [ "$dry_run" = 1 ]; then say "  [dry-run] $*"; else "$@"; fi; }

# Wartość z /etc/os-release (np. NAME). Puste, gdy brak klucza/pliku.
os_release_value() {
    local _key _k _v
    _key="${1:-}"
    [ -r /etc/os-release ] || return 1
    while IFS='=' read -r _k _v; do
        [ "$_k" = "$_key" ] || continue
        _v="${_v%\"}"; _v="${_v#\"}"
        _v="${_v%\'}"; _v="${_v#\'}"
        [ -n "$_v" ] && { printf '%s' "$_v"; return 0; }
    done </etc/os-release
    return 1
}

# Nazwa systemu do tytułu Ustawień i wpisu w launcherze.
# `LUNA_SYSTEM_NAME` pozwala nadpisać ją przy budowaniu paczki dla innego systemu.
system_name="${LUNA_SYSTEM_NAME:-}"
[ -n "$system_name" ] || system_name="$(os_release_value NAME || true)"
[ -n "$system_name" ] || system_name="$(os_release_value PRETTY_NAME || true)"
[ -n "$system_name" ] || system_name="$(os_release_value ID || true)"
[ -n "$system_name" ] || system_name="Linux"

# ── Pliki: komponent | źródło | cel | prawa ───────────────────────────────────
#
# `files` (bez argumentu) wypisuje tylko to, co **jest** zbudowane — instalator nie
# może kopiować nieistniejącej binarki. `files all` wypisuje **pełną** listę znanych
# celów niezależnie od `target/`, żeby czyszczenie starej wersji zabrało również
# pliki komponentów, których nowa wersja już nie buduje.
files() {
    local all="${1:-}"
    emit() {
        # W trybie --user nie instalujemy pomocników, które są uruchamiane
        # jako root przez sudo/pkexec. Taki plik w ~/.local byłby podmienialny
        # przez użytkownika i dawałby eskalację do roota.
        if [ "$user_install" = 1 ]; then
            case "$3" in
                */bin/luna-accounts|*/bin/luna-greeter-config|*/bin/luna-security|*/lib/luna/luna-usb-pam|*/lib/luna/luna-usb-key|*/lib/luna/luna-usb-mount|*/share/luna/udev/70-luna-usb-mount.rules|*/lib/systemd/system/luna-usb-mount@.service|*/lib/systemd/system/luna-usb-mount-detach@.service)
                    return 0
                    ;;
            esac
        fi
        printf '%s|%s|%s|%s\n' "$1" "$2" "$3" "$4"
    }
    emit "selene"   "$lib/selene"          "$dest/bin/selene"          "755"
    emit "selene"   "$root/de/session/selene.desktop" "$dest/share/wayland-sessions/selene.desktop" "644"
    emit "luna"     "$lib/luna-shell"      "$dest/bin/luna-shell"      "755"
    emit "luna"     "$lib/luna-desktop"    "$dest/bin/luna-desktop"    "755"
    emit "luna"     "$lib/luna-keyring"    "$dest/bin/luna-keyring"    "755"
    emit "luna"     "$lib/luna-polkit"     "$dest/bin/luna-polkit"     "755"
    emit "luna"     "$lib/luna-lock"       "$dest/bin/luna-lock"       "755"
    emit "luna"     "$lib/luna-eq"         "$dest/bin/luna-eq"         "755"
    emit "luna"     "$lib/luna-accounts"   "$dest/bin/luna-accounts"   "755"
    emit "luna"     "$lib/luna-plugin"     "$dest/bin/luna-plugin"     "755"
    emit "luna"     "$lib/luna-plugin-view" "$dest/bin/luna-plugin-view" "755"
    emit "luna"     "$lib/luna-security"   "$dest/bin/luna-security"   "755"
    emit "luna"     "$lib/luna-usb-pam"    "$dest/lib/luna/luna-usb-pam" "755"
    emit "luna"     "$lib/luna-usb-key"    "$dest/lib/luna/luna-usb-key" "755"
    emit "luna"     "$lib/luna-usb-mount"  "$dest/lib/luna/luna-usb-mount" "755"
    emit "luna"     "$root/de/udev/70-luna-usb-mount.rules" "$dest/share/luna/udev/70-luna-usb-mount.rules" "644"
    emit "luna"     "$root/de/systemd/luna-usb-mount@.service" "$dest/lib/systemd/system/luna-usb-mount@.service" "644"
    emit "luna"     "$root/de/systemd/luna-usb-mount-detach@.service" "$dest/lib/systemd/system/luna-usb-mount-detach@.service" "644"
    emit "luna"     "$lib/libluna_eq.so"   "$dest/lib/luna/libluna-eq.so" "755"
    emit "greeter"  "$lib/luna-greeter"    "$dest/bin/luna-greeter"    "755"
    emit "greeter"  "$lib/luna-greeter-config" "$dest/bin/luna-greeter-config" "755"
    emit "greeter"  "$root/de/session/luna-greeter-session" "$dest/bin/luna-greeter-session" "755"
    emit "greeter"  "$root/de/greetd/config.toml.example" "$dest/share/luna/greetd/config.toml.example" "644"
    emit "greeter"  "$root/de/greetd/pam.d-greetd.example" "$dest/share/luna/greetd/pam.d-greetd.example" "644"
    # Demo/galeria/showcase to dokumentacja widgetów dla deweloperów — nie jest
    # częścią pulpitu zwykłego użytkownika. Instalujemy ją tylko na jawne żądanie
    # (`--with-demo` / `--only demo`); przy `files all` (odinstalowanie i czysta
    # instalacja) wypisujemy ją zawsze, żeby usunąć pozostałości po starszych wersjach.
    if [ "$all" = "all" ] || [ "$with_demo" = 1 ]; then
        emit "demo" "$lib/luna-demo" "$dest/bin/luna-demo" "755"
        if [ "$all" = "all" ] || [ -f "$lib/gallery" ]; then
            emit "demo" "$lib/gallery" "$dest/bin/luna-gallery" "755"
        fi
        # Dokumentacja widgetów libLuny (binarka `showcase` z luna-demo).
        if [ "$all" = "all" ] || [ -f "$lib/showcase" ]; then
            emit "demo" "$lib/showcase" "$dest/bin/luna-showcase" "755"
            emit "demo" "$root/de/session/luna-showcase.desktop" "$dest/share/applications/luna-showcase.desktop" "644"
        fi
    fi
    # Komponenty opcjonalne: instalujemy tylko wtedy, gdy binarka istnieje.
    # `files all` pomija ten warunek — czyszczenie musi znać także stare cele.
    if [ "$all" = "all" ] || [ -f "$lib/luna-settings" ]; then
        emit "settings" "$lib/luna-settings" "$dest/bin/luna-settings" "755"
        emit "settings" "$root/de/session/eu.luna.Settings.desktop" "$dest/share/applications/eu.luna.Settings.desktop" "644"
    fi
    if [ "$all" = "all" ] || [ -f "$lib/luna-terminal" ]; then
        emit "terminal" "$lib/luna-terminal" "$dest/bin/luna-terminal" "755"
        emit "terminal" "$root/de/session/eu.luna.Terminal.desktop" "$dest/share/applications/eu.luna.Terminal.desktop" "644"
    fi
    # Menadżer plików Luna Files (+ alias `gaminedes`).
    if [ "$all" = "all" ] || [ -f "$lib/luna-files" ]; then
        emit "files" "$lib/luna-files" "$dest/bin/luna-files" "755"
        emit "files" "$root/de/session/eu.luna.Files.desktop" "$dest/share/applications/eu.luna.Files.desktop" "644"
        emit "files" "$lib/gaminedes" "$dest/bin/gaminedes" "755"
    fi
    # Przeglądarka obrazów i filmów Luna Media.
    if [ "$all" = "all" ] || [ -f "$lib/luna-media" ]; then
        emit "media" "$lib/luna-media" "$dest/bin/luna-media" "755"
        emit "media" "$root/de/session/eu.luna.Media.desktop" "$dest/share/applications/eu.luna.Media.desktop" "644"
    fi
    # Edytor tekstu i kodu Luna Editor.
    if [ "$all" = "all" ] || [ -f "$lib/luna-editor" ]; then
        emit "editor" "$lib/luna-editor" "$dest/bin/luna-editor" "755"
        emit "editor" "$root/de/session/eu.luna.Editor.desktop" "$dest/share/applications/eu.luna.Editor.desktop" "644"
    fi
    # Klient poczty Mail (IMAP/SMTP) + demon powiadomień uruchamiany w sesji.
    if [ "$all" = "all" ] || [ -f "$lib/luna-email" ]; then
        emit "email" "$lib/luna-email" "$dest/bin/luna-email" "755"
        emit "email" "$root/apps/email/packaging/eu.luna.Email.desktop" "$dest/share/applications/eu.luna.Email.desktop" "644"
    fi
    # Czas i kalendarz Luna Time (binarka `luna-clock`).
    if [ "$all" = "all" ] || [ -f "$lib/luna-clock" ]; then
        emit "clock" "$lib/luna-clock" "$dest/bin/luna-clock" "755"
        emit "clock" "$root/de/session/eu.luna.Clock.desktop" "$dest/share/applications/eu.luna.Clock.desktop" "644"
    fi
    # Kalkulator standardowy i naukowy Luna Calculator.
    if [ "$all" = "all" ] || [ -f "$lib/luna-calculator" ]; then
        emit "calculator" "$lib/luna-calculator" "$dest/bin/luna-calculator" "755"
        emit "calculator" "$root/de/session/eu.luna.Calculator.desktop" "$dest/share/applications/eu.luna.Calculator.desktop" "644"
    fi
    # Menedżer procesów i monitor systemu Luna Tasks.
    if [ "$all" = "all" ] || [ -f "$lib/luna-tasks" ]; then
        emit "tasks" "$lib/luna-tasks" "$dest/bin/luna-tasks" "755"
        emit "tasks" "$root/apps/luna-tasks/packaging/eu.luna.Tasks.desktop" "$dest/share/applications/eu.luna.Tasks.desktop" "644"
    fi
    # Historia schowka Luna Clipboard.
    if [ "$all" = "all" ] || [ -f "$lib/luna-clipboard" ]; then
        emit "clipboard" "$lib/luna-clipboard" "$dest/bin/luna-clipboard" "755"
        emit "clipboard" "$root/apps/clipboard/packaging/eu.luna.Clipboard.desktop" "$dest/share/applications/eu.luna.Clipboard.desktop" "644"
    fi
    # Sklep z oprogramowaniem Luna Store (+ domyślny plik repozytoriów, reguła polkit).
    if [ "$all" = "all" ] || [ -f "$lib/luna-store" ]; then
        emit "store" "$lib/luna-store" "$dest/bin/luna-store" "755"
        if [ "$all" = "all" ] || [ -f "$lib/luna-store-update" ]; then
            emit "store" "$lib/luna-store-update" "$dest/bin/luna-store-update" "755"
        fi
        emit "store" "$root/de/session/eu.luna.Store.desktop" "$dest/share/applications/eu.luna.Store.desktop" "644"
        emit "store" "$root/apps/luna-store/data/repositories.conf" "$dest/share/luna/store/repositories.conf" "644"
        emit "store" "$root/apps/luna-store/data/49-luna-store.rules" "$dest/share/polkit-1/rules.d/49-luna-store.rules" "644"
        # Timer użytkownika: okresowe sprawdzanie aktualizacji w tle.
        emit "store" "$root/de/systemd/luna-store-update.service" "$systemd_user_dir/luna-store-update.service" "644"
        emit "store" "$root/de/systemd/luna-store-update.timer" "$systemd_user_dir/luna-store-update.timer" "644"
    fi
    # Powitanie: nowości i (na obrazie live) przejście do instalatora.
    if [ "$all" = "all" ] || [ -f "$lib/luna-welcome" ]; then
        emit "welcome" "$lib/luna-welcome" "$dest/bin/luna-welcome" "755"
        emit "welcome" "$root/de/session/eu.luna.Welcome.desktop" "$dest/share/applications/eu.luna.Welcome.desktop" "644"
        emit "welcome" "$root/apps/luna-welcome/data/news.md" "$dest/share/luna/welcome/news.md" "644"
    fi
    # Instalator systemu + referencyjny backend (uruchamiany przez pkexec).
    if [ "$all" = "all" ] || [ -f "$lib/luna-installer" ]; then
        emit "installer" "$lib/luna-installer" "$dest/bin/luna-installer" "755"
        emit "installer" "$root/de/session/eu.luna.Installer.desktop" "$dest/share/applications/eu.luna.Installer.desktop" "644"
        emit "installer" "$root/apps/luna-installer/data/luna-install-backend" "$dest/libexec/luna/luna-install-backend" "755"
    fi
    # Kreator własnej dystrybucji (live ISO); silnik budowy jest wbudowany
    # w binarkę luna-iso i uruchamiany przez pkexec (--build-plan).
    if [ "$all" = "all" ] || [ -f "$lib/luna-iso" ]; then
        emit "iso" "$lib/luna-iso" "$dest/bin/luna-iso" "755"
        emit "iso" "$root/de/session/eu.luna.Iso.desktop" "$dest/share/applications/eu.luna.Iso.desktop" "644"
    fi
    emit "base"     "$root/de/session/luna-session" "$dest/bin/luna-session" "755"
    # Target sesji systemd: wciąga `graphical-session.target` zależnością
    # (`RefuseManualStart=yes` blokuje ręczny start). Usługi portali mają
    # `Requisite=graphical-session.target`, więc bez tego targetu nie startują
    # przez D-Bus, a Flatpaki czekają na portal do timeoutu.
    emit "base"     "$root/de/session/luna-session.target" "$systemd_user_dir/luna-session.target" "644"

    # Backend portali XDG dla Luny — bez tego `xdg-desktop-portal` nie wybiera backendu
    # (aplikacje flatpak/żądania portalu kończą się timeoutem).
    emit "base"     "$root/de/session/luna-portals.conf" "$dest/share/xdg-desktop-portal/luna-portals.conf" "644"
    # Natywny backend portali XDG Luny (FileChooser + Settings na libLunie).
    # Binarka trafia do `libexec`, bo uruchamia ją D-Bus według ścieżki z pliku
    # `.service` — nie jest to program do ręcznego startu z PATH.
    if [ "$all" = "all" ] || [ -f "$lib/xdg-desktop-portal-luna" ]; then
        emit "portal" "$lib/xdg-desktop-portal-luna" "$dest/libexec/xdg-desktop-portal-luna" "755"
        emit "portal" "$root/de/portal/luna.portal" "$dest/share/xdg-desktop-portal/portals/luna.portal" "644"
        # `--only portal` musi też odświeżyć wybór backendów w sesji.
        emit "portal" "$root/de/session/luna-portals.conf" "$dest/share/xdg-desktop-portal/luna-portals.conf" "644"
    fi
    # Uniwersalny launcher paczek (deb/rpm/Arch/AppImage/pag). Działa bez roota,
    # więc instaluje się także przy `--user`.
    if [ "$all" = "all" ] || [ -f "$lib/luna-package" ]; then
        emit "package" "$lib/luna-package" "$dest/bin/luna-package" "755"
    fi
    # Okno do zarządzania paczkami (libLuna, bez GTK) + wpis w menu aplikacji.
    if [ "$all" = "all" ] || [ -f "$lib/luna-package-gui" ]; then
        emit "package" "$lib/luna-package-gui" "$dest/bin/luna-package-gui" "755"
        emit "package" "$root/de/session/eu.luna.Package.desktop" "$dest/share/applications/eu.luna.Package.desktop" "644"
        emit "package" "$root/de/mime/luna-package.xml" "$dest/share/mime/packages/luna-package.xml" "644"
    fi
    emit "base"     "$root/assets/branding/luna.svg" "$dest/share/icons/hicolor/scalable/apps/luna.svg" "644"
    emit "base"     "$root/LICENSE" "$dest/share/licenses/luna/LICENSE" "644"
    local f
    for f in "$root"/luna-i18n/i18n/*.lang; do
        emit "base" "$f" "$dest/share/luna/i18n/$(basename "$f")" "644"
    done
    for f in "$root"/examples/luna/themes/*.theme; do
        emit "base" "$f" "$dest/share/luna/themes/$(basename "$f")" "644"
    done
    for d in "$root"/examples/luna/themes/*/; do
        [ -d "$d" ] || continue
        theme="$(basename "$d")"
        while IFS= read -r f; do
            [ -n "$f" ] || continue
            rel="${f#"$d"}"
            emit "base" "$f" "$dest/share/luna/themes/$theme/$rel" "644"
        done < <(find "$d" -type f | sort)
    done
}

# Rozmiary rastrowej ikony sesji (greeter bez wsparcia SVG użyje którejś z nich).
icon_sizes="16 24 32 48 64 128 256 512"

# Usuwa pliki starej wersji wybranych komponentów. Używane przez `--uninstall`
# oraz przez czystą instalację (domyślnie przed skopiowaniem nowej wersji).
#
# Lista pochodzi z `files all`, więc obejmuje także komponenty, których nowa
# wersja już nie buduje (np. usunięta aplikacja albo zmieniona nazwa binarki).
remove_installed() {
    while IFS='|' read -r comp _ dst _; do
        comp_selected "$comp" || continue
        do_cmd rm -f "$dst"
    done < <(files all)
    if comp_selected luna; then
        if [ "$destdir" = "" ] && [ "$(id -u)" -eq 0 ] && [ "$user_install" = 0 ]; then
            do_cmd rm -f "/etc/udev/rules.d/70-luna-usb-mount.rules"
            if command -v udevadm >/dev/null 2>&1; then
                do_cmd udevadm control --reload-rules || true
            fi
        fi
    fi
    if comp_selected store; then
        do_cmd rmdir "$dest/share/luna/store" 2>/dev/null || true
        do_cmd rmdir "$dest/share/polkit-1/rules.d" 2>/dev/null || true
        do_cmd rmdir "$dest/share/polkit-1" 2>/dev/null || true
        if [ "$destdir" = "" ] && [ "$(id -u)" -eq 0 ]; then
            do_cmd rm -f "/etc/polkit-1/rules.d/49-luna-store.rules"
        fi
    fi
    if comp_selected base; then
        # Całe drzewa danych Luna: nowa wersja może nie mieć starych plików
        # językowych/motywów, a `rmdir` zostawiał je w systemie.
        do_cmd rm -rf "$dest/share/luna/i18n" "$dest/share/luna/themes" "$dest/share/luna/greetd"
        # Rastrowa ikona sesji (generowana w trakcie instalacji) i pozostałe artefakty.
        for s in $icon_sizes; do
            do_cmd rm -f "$dest/share/icons/hicolor/${s}x${s}/apps/luna.png"
        done
        do_cmd rm -f "$dest/share/pixmaps/luna.png"
        do_cmd rm -f "$dest/share/dbus-1/services/org.freedesktop.secrets.service"
        # Puste katalogi po naszych plikach.
        for d in "$dest/share/luna/store" "$dest/share/luna" "$dest/share/wayland-sessions" \
                 "$dest/share/licenses/luna" \
                 "$dest/share/dbus-1/services" \
                 "$dest/share/icons/hicolor/scalable/apps" "$dest/lib/luna"; do
            do_cmd rmdir "$d" 2>/dev/null || true
        done
        for s in $icon_sizes; do
            do_cmd rmdir "$dest/share/icons/hicolor/${s}x${s}/apps" 2>/dev/null || true
        done
        # Domyślny motyw kursora utworzony przez instalator — usuwamy TYLKO
        # nasz plik (dystrybucja może mieć tam własny wybór).
        if [ -f "$dest/share/icons/default/index.theme" ] \
            && grep -qx 'Inherits=Adwaita' "$dest/share/icons/default/index.theme" 2>/dev/null; then
            do_cmd rm -f "$dest/share/icons/default/index.theme"
            do_cmd rmdir "$dest/share/icons/default" 2>/dev/null || true
        fi
    fi
    # Pastelowy pakiet ikon (freedesktop) instalowany jako całe drzewo.
    if comp_selected base || comp_selected icons; then
        do_cmd rm -rf "$dest/share/icons/Luna-Icons"
    fi
}

if [ "$uninstall" = 1 ]; then
    step "Odinstalowywanie Luna z $dest"
    remove_installed
    say "Gotowe."
    exit 0
fi

if [ "$install_deps" = 1 ]; then
    step "Zależności systemowe"
    deps_components="${components:-base selene luna greeter portal icons settings files media clock calculator tasks store welcome installer iso editor email terminal clipboard package}"
    dep_cmd=(bash "$root/scripts/deps.sh" --components "${deps_components// /,}")
    [ "$do_build" = 1 ] && dep_cmd+=(--build)
    [ "$dry_run" = 1 ] && dep_cmd+=(--dry-run)
    if [ "$user_install" = 1 ]; then
        "${dep_cmd[@]}" --check || say "  (tryb --user: zainstaluj zależności systemowo)"
    else
        LUNA_BUILD_USER="${SUDO_USER:-}" "${dep_cmd[@]}" || true
    fi
fi

if [ "$do_build" = 1 ]; then
    step "Budowanie (release, --locked)"
    if ! cargo="$(find_cargo)"; then
        cat >&2 <<'EOF'
Nie znaleziono cargo. Zainstaluj toolchain Rust i spróbuj ponownie:
  • PaganOS:          sudo pag install rustc      # pakiet 'rustc' dostarcza cargo
  • inne dystrybucje: sudo pacman/apt/dnf install rustc   (lub 'rust')
  • rustup:           curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  • własna ścieżka:   CARGO=/ścieżka/do/cargo ./scripts/install.sh ...
EOF
        exit 1
    fi
    say "używam: $cargo"

    # Każdy pakiet to osobny workspace Cargo — budujemy go z jego katalogu.
    build_dir() {
        if [ "$dry_run" = 1 ]; then
            say "  [dry-run] (cd $1 && $cargo build --release --locked)"
        else
            ( cd "$1" && "$cargo" build --release --locked )
        fi
    }

    build_component() {
        case "$1" in
            selene)   build_dir "$root/selene" ;;
            luna)     build_dir "$root/luna"; build_dir "$root/apps/luna-eq" ;;
            greeter)  build_dir "$root/luna-greeter" ;;
            demo)     build_dir "$root/apps/luna-demo" ;;
            settings) build_dir "$root/apps/luna-settings" ;;
            files)    build_dir "$root/apps/luna-files" ;;
            media)    build_dir "$root/apps/luna-media" ;;
            clock)    build_dir "$root/apps/luna-clock" ;;
            calculator) build_dir "$root/apps/luna-calculator" ;;
            tasks)    build_dir "$root/apps/luna-tasks" ;;
            clipboard) build_dir "$root/apps/clipboard" ;;
            store)    build_dir "$root/apps/luna-store" ;;
            welcome)  build_dir "$root/apps/luna-welcome" ;;
            installer) build_dir "$root/apps/luna-installer" ;;
            iso)      build_dir "$root/apps/luna-iso" ;;
            editor)   build_dir "$root/apps/luna-editor" ;;
            email)    build_dir "$root/apps/email" ;;
            terminal) build_dir "$root/apps/luna-terminal" ;;
            portal)   build_dir "$root/apps/xdg-desktop-portal-luna" ;;
            package)  build_dir "$root/apps/luna-package"; build_dir "$root/apps/luna-package-gui" ;;
            base)     : ;;
            icons)    : ;;
            *) echo "nieznany komponent: $1" >&2; exit 2 ;;
        esac
    }

    if [ -n "$components" ]; then
        for c in $components; do
            build_component "$c"
        done
    else
        # Demo pomijamy domyślnie — buduje je dopiero `--with-demo`.
        for c in selene luna greeter settings files media clock calculator tasks store welcome installer iso editor email terminal portal package clipboard; do
            build_component "$c"
        done
        if [ "$with_demo" = 1 ]; then
            build_component demo
        fi
    fi

    # Po budowaniu pod sudo przywracamy własność target/ normalnemu użytkownikowi,
    # żeby kolejne wywołania bez sudo nie kończyły się błędem „Permission denied”.
    if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
        chown -R "$SUDO_USER" "$CARGO_TARGET_DIR" 2>/dev/null || true
    fi
fi

if [ "$build_only" = 1 ]; then
    step "Build zakończony (--build-only)"
    exit 0
fi

# Brak binarek przy --no-build to błąd — ale tylko gdy budujemy środowisko
# bazowe (selene). Przy wyborze samych aplikacji wystarczy ich własny target.
if [ "$dry_run" = 0 ] && [ "$do_build" = 0 ] && comp_selected selene; then
    [ -x "$lib/selene" ] || { echo "brak $lib/selene — zbuduj lub usuń --no-build" >&2; exit 1; }
fi

step "Przygotowanie instalacji w $dest"
if [ "$do_build" = 0 ]; then
    say "tryb --no-build: używam istniejących binarek z $lib (bez kompilacji)"
    say "jeśli źródła są nowsze, uruchom instalator bez --no-build albo najpierw:"
    say "  ./scripts/workspaces.sh build --release"
fi

# Pułapka: `--no-build` instaluje to, co leży w target/ — po edycji źródeł i nieudanym
# buildzie (np. przez pliki roota w target/) kopiowana jest **stara** binarka i poprawka
# „nie działa”. Ostrzegamy, gdy źródła są nowsze niż binarka.
stale_bins=""
check_stale() {
    _bin="$1"; shift
    [ -f "$_bin" ] || return 0
    if [ -n "$(find "$@" -name '*.rs' -newer "$_bin" -print -quit 2>/dev/null)" ]; then
        stale_bins="$stale_bins $(basename "$_bin")"
    fi
}
if [ -f "$lib/selene" ]; then
    check_stale "$lib/selene" "$root/selene/src"
    # Jeden crate `luna` buduje wszystkie binarki (shell, keyring, lock, polkit) —
    # sprawdzamy `luna-shell`, żeby nie zgłaszać fałszywych alarmów o keyring/lock/polkit.
    check_stale "$lib/luna-shell" "$root/luna/src"
    check_stale "$lib/luna-greeter" "$root/luna-greeter/src"
    check_stale "$lib/luna-package" "$root/apps/luna-package/src"
    check_stale "$lib/luna-package-gui" "$root/apps/luna-package-gui/src"
    check_stale "$lib/luna-store-update" "$root/apps/luna-store/src"
    for app in files media settings store editor email terminal clock calculator tasks welcome installer iso; do
        check_stale "$lib/luna-$app" "$root/apps/luna-$app/src"
    done
    if [ "$with_demo" = 1 ]; then
        check_stale "$lib/luna-demo" "$root/apps/luna-demo/src"
    fi
fi
if [ -n "$stale_bins" ]; then
    say ""
    say "UWAGA: te binarki są STARSZE niż źródła:$stale_bins"
    say "  Instalacja wstawi stary kod. Najpierw:  make build"
    say "  (gdy build nie może pisać do target/:  sudo chown -R \$(id -u):\$(id -g) target)"
    say ""
fi

# ── Czysta instalacja: usuń starą wersję, potem wstaw nową ───────────────────
# Domyślnie czyścimy wszystkie znane pliki (także te, których nowa wersja już nie
# buduje). Dzięki temu po aktualizacji nie zostają stare binarki, wpisy .desktop
# ani pliki językowe/motywów. `--keep-old` zostawia poprzednią instalację.
if [ "$keep_old" = 0 ]; then
    # Najpierw sprawdź źródła nowej wersji — nie usuwaj starej, jeśli instalacja
    # i tak by się przerwała w połowie.
    missing=""
    while IFS='|' read -r comp src _ _; do
        comp_selected "$comp" || continue
        if [ "$dry_run" = 0 ] && [ ! -f "$src" ]; then
            missing="$missing $src"
        fi
    done < <(files)
    if [ -n "$missing" ]; then
        echo "brak plików źródłowych nowej wersji:$missing" >&2
        echo "stara wersja NIE została usunięta" >&2
        exit 1
    fi
    step "Usuwanie starej wersji z $dest"
    remove_installed
fi

# ── Kontrola świeżości binarek przy --no-build ──────────────────────────────
# `--no-build` nie kompiluje: kopiuje to, co leży w `target/release`. Gdy źródła
# są nowsze od binarki, instalator „nie podmienia pakietu” — bo nowego builda
# po prostu nie ma. Ostrzegamy głośno, zamiast milczeć.
sources_for() {
    case "$1" in
    selene) printf '%s\n' "$root/selene" "$root/libluna" ;;
    luna-greeter | luna-greeter-config) printf '%s\n' "$root/luna-greeter" "$root/libluna" ;;
    luna-settings) printf '%s\n' "$root/apps/luna-settings" "$root/luna" "$root/libluna" ;;

    xdg-desktop-portal-luna) printf '%s\n' "$root/apps/xdg-desktop-portal-luna" "$root/libluna" ;;
    luna-package) printf '%s\n' "$root/apps/luna-package" ;;
    luna-package-gui) printf '%s\n' "$root/apps/luna-package-gui" "$root/libluna" ;;
    luna-store | luna-store-update) printf '%s\n' "$root/apps/luna-store" "$root/libluna" ;;
    luna-shell | luna-desktop | luna-panel | luna-apps | luna-lock | luna-keyring | luna-polkit | luna-eq | luna-accounts | luna-usb-pam | luna-usb-key | luna-usb-mount | luna-security | luna-plugin | luna-plugin-view)
        printf '%s\n' "$root/luna" "$root/libluna"
        ;;
    luna-*) printf '%s\n' "$root/apps/$1" "$root/libluna" ;;
    *) return 0 ;;
    esac
}

if [ "$do_build" = 0 ] && [ "$dry_run" = 0 ]; then
    stale=""
    while IFS='|' read -r comp src dst mode; do
        comp_selected "$comp" || continue
        [ -f "$src" ] || continue
        case "$src" in "$lib"/*) ;; *) continue ;; esac
        for dir in $(sources_for "$(basename "$src")"); do
            [ -d "$dir" ] || continue
            newer="$(find "$dir" -name '*.rs' -newer "$src" -print -quit 2>/dev/null)"
            if [ -n "$newer" ]; then
                stale="$stale
  $(basename "$src")  ←  ${newer#"$root"/}"
                break
            fi
        done
    done < <(files)
    if [ -n "$stale" ]; then
        say ""
        say "UWAGA: --no-build kopiuje build starszy od źródeł:$stale"
        say "  Nowa poprawka NIE zostanie zainstalowana, dopóki nie zbudujesz:"
        say "    CARGO_TARGET_DIR=$CARGO_TARGET_DIR cargo build --release"
        say "  (albo uruchom instalator bez --no-build — sam zbuduje)"
        say ""
    fi
fi

step "Kopiowanie nowych plików"
while IFS='|' read -r comp src dst mode; do
    comp_selected "$comp" || continue
    if [ "$dry_run" = 0 ] && [ ! -f "$src" ]; then
        echo "brak pliku źródłowego: $src" >&2
        exit 1
    fi
    if [ "$dry_run" = 1 ]; then
        say "  [dry-run] $src -> $dst"
    elif ! install -D -m "$mode" "$src" "$dst"; then
        # Cicha porażka kopiowania była najgorszym przypadkiem: instalator
        # kończył się „sukcesem”, a w systemie zostawał stary plik.
        echo "NIE UDAŁO SIĘ zainstalować: $src -> $dst" >&2
        exit 1
    fi
done < <(files)

# Jednostka systemd użytkownika dla daemona aktualizacji: podstawiamy ścieżkę
# binarki w prefiksie instalacji (systemowym lub ~/.local).
if comp_selected store; then
    update_unit="$systemd_user_dir/luna-store-update.service"
    update_bin="$prefix/bin/luna-store-update"
    if [ "$dry_run" = 1 ]; then
        if [ -f "$update_unit" ] || [ -f "$root/de/systemd/luna-store-update.service" ]; then
            say "  [dry-run] systemd --user: luna-store-update.service -> $update_unit (ExecStart=$update_bin)"
        fi
    elif [ -f "$update_unit" ]; then
        tmp="$update_unit.tmp.$$"
        sed "s|@LUNA_STORE_UPDATE@|$update_bin|g" "$update_unit" > "$tmp"
        chmod 644 "$tmp"
        mv "$tmp" "$update_unit"
    fi
fi

# Jednostki systemd dla automatycznego montowania USB: podstawiamy rzeczywistą
# ścieżkę pomocnika w prefiksie instalacji (domyślnie /usr/local/lib/luna).
if [ "$user_install" = 0 ] && comp_selected luna; then
    usb_mount_helper="${prefix}/lib/luna/luna-usb-mount"
    for unit in luna-usb-mount@.service luna-usb-mount-detach@.service; do
        unit_path="$dest/lib/systemd/system/$unit"
        if [ "$dry_run" = 1 ]; then
            if [ -f "$unit_path" ] || [ -f "$root/de/systemd/$unit" ]; then
                say "  [dry-run] systemd: $unit -> $unit_path (ExecStart=$usb_mount_helper)"
            fi
        elif [ -f "$unit_path" ]; then
            tmp="$unit_path.tmp.$$"
            sed "s|@LUNA_USB_MOUNT@|$usb_mount_helper|g" "$unit_path" > "$tmp"
            chmod 644 "$tmp"
            mv "$tmp" "$unit_path"
        fi
    done
fi

# Instalacja użytkownika: menedżer logowania rozwiązuje `Exec=luna-session`
# przez własny PATH, w którym często `/usr/local/bin` jest przed `~/.local/bin`
# — wtedy startował stary systemowy skrypt sesji. Wpis w `~/.local/share`
# wskazujemy więc na bezwzględną ścieżkę nowej instalacji.
if [ "$user_install" = 1 ] && [ "$dry_run" = 0 ] \
    && { comp_selected selene || comp_selected base; }; then
    session_desktop="$dest/share/wayland-sessions/selene.desktop"
    if [ -f "$session_desktop" ]; then
        sed -i \
            -e "s|^Exec=luna-session.*|Exec=$dest/bin/luna-session|" \
            -e "s|^TryExec=selene.*|TryExec=$dest/bin/selene|" \
            "$session_desktop"
    fi
fi

# Migracja wpisów sesji: usuwamy dawne warianty „Luna (bez GPU)” i
# „Luna (eksperymentalna GPU)” — zostaje jedna sesja „Luna” (GPU + fallback CPU).
if comp_selected selene || comp_selected base; then
    for legacy in \
        "$dest/share/wayland-sessions/selene-cpu.desktop" \
        "$dest/share/wayland-sessions/selene-gpu.desktop" \
        "$dest/bin/luna-session-cpu" \
        "$dest/bin/luna-session-gpu"
    do
        if [ -e "$legacy" ]; then
            do_cmd rm -f "$legacy"
            say "  usunięto wpis poprzedniej sesji: $legacy"
        fi
    done
fi

# Launcher nie może czytać /etc/os-release, więc nazwę systemu wstawiamy do
# wpisu .desktop już przy instalacji (runtime robi to samo w tytule okna).
if comp_selected settings; then
    settings_desktop="$dest/share/applications/eu.luna.Settings.desktop"
    if [ "$dry_run" = 1 ]; then
        if [ -f "$lib/luna-settings" ]; then
            say "  [dry-run] launcher: $system_name Settings ($settings_desktop)"
        fi
    elif [ -f "$settings_desktop" ]; then
        tmp="$settings_desktop.tmp.$$"
        while IFS= read -r line || [ -n "$line" ]; do
            case "$line" in
                Name=*)      printf 'Name=%s Settings\n' "$system_name" ;;
                'Name[pl]='*) printf 'Name[pl]=Ustawienia — %s\n' "$system_name" ;;
                'Name[de]='*) printf 'Name[de]=Einstellungen — %s\n' "$system_name" ;;
                *)           printf '%s\n' "$line" ;;
            esac
        done <"$settings_desktop" >"$tmp"
        chmod 644 "$tmp"
        mv "$tmp" "$settings_desktop"
        say "launcher: $system_name Settings"
    fi
fi

if comp_selected installer; then
    installer_desktop="$dest/share/applications/eu.luna.Installer.desktop"
    if [ "$dry_run" = 1 ]; then
        if [ -f "$lib/luna-installer" ]; then
            say "  [dry-run] launcher: Install $system_name ($installer_desktop)"
        fi
    elif [ -f "$installer_desktop" ]; then
        tmp="$installer_desktop.tmp.$$"
        while IFS= read -r line || [ -n "$line" ]; do
            case "$line" in
                Name=*)          printf 'Name=Install %s\n' "$system_name" ;;
                'Name[pl]='*)    printf 'Name[pl]=Zainstaluj %s\n' "$system_name" ;;
                'Name[de]='*)    printf 'Name[de]=%s installieren\n' "$system_name" ;;
                Comment=*)       printf 'Comment=Install %s on this computer from the live image\n' "$system_name" ;;
                'Comment[pl]='*) printf 'Comment[pl]=Zainstaluj system %s na tym komputerze z obrazu live\n' "$system_name" ;;
                'Comment[de]='*) printf 'Comment[de]=%s von einem Live-Image auf diesem Computer installieren\n' "$system_name" ;;
                *)               printf '%s\n' "$line" ;;
            esac
        done <"$installer_desktop" >"$tmp"
        chmod 644 "$tmp"
        mv "$tmp" "$installer_desktop"
        say "launcher: Install $system_name"
    fi
fi

# Domyślny motyw kursora dla X11/Xwayland. libXcursor bez motywu „default”
# cofa się do wbudowanego `X_cursor` (litera „X”) — dlatego aplikacje X11
# (m.in. Zed) pokazywały X zamiast strzałki. Nie nadpisujemy istniejącego pliku:
# dystrybucja albo użytkownik mogą mieć własny wybór. Sesja Luny dodaje
# `<prefix>/share/icons` do `XCURSOR_PATH`, więc prefiks inny niż /usr też działa.
if comp_selected base; then
    default_theme="$dest/share/icons/default/index.theme"
    if [ ! -e "$default_theme" ]; then
        do_cmd install -d "$dest/share/icons/default"
        if [ "$dry_run" = 1 ]; then
            say "  [dry-run] $default_theme (Inherits=Adwaita)"
        else
            printf '%s\n' '[Icon Theme]' 'Name=Default' 'Inherits=Adwaita' >"$default_theme"
        fi
    fi
fi

# Aktywacja D-Bus usługi sekretów. Bez tego pliku D-Bus nie potrafi „wskrzesić”
# `luna-keyring`, gdy ten padnie albo zostanie uruchomiony później niż aplikacja,
# która pyta o hasła — objawia się to jako „keyring nie działa”.
if comp_selected luna || comp_selected base; then
    dbus_dir="$dest/share/dbus-1/services"
    do_cmd install -d "$dbus_dir"
    if [ "$dry_run" = 1 ]; then
        say "  [dry-run] $dbus_dir/org.freedesktop.secrets.service"
    else
        printf '%s\n' \
            '[D-BUS Service]' \
            'Name=org.freedesktop.secrets' \
            "Exec=$prefix/bin/luna-keyring" \
            >"$dbus_dir/org.freedesktop.secrets.service"
    fi
fi

# Aktywacja D-Bus backendu portali Luny. `xdg-desktop-portal` uruchamia backend
# przez D-Bus; bez pliku `.service` żądanie wyboru pliku (np. z Flatpaka) kończy
# się timeoutem. Jednostka `systemd --user` pozwala też startować portal razem
# z sesją (`luna-session.target`).
if comp_selected portal || comp_selected base; then
    dbus_dir="$dest/share/dbus-1/services"
    do_cmd install -d "$dbus_dir"
    unit_dir="$systemd_user_dir"
    do_cmd install -d "$unit_dir"
    if [ "$dry_run" = 1 ]; then
        say "  [dry-run] $dbus_dir/org.freedesktop.impl.portal.desktop.luna.service"
        say "  [dry-run] $unit_dir/xdg-desktop-portal-luna.service"
    else
        # Bez `SystemdService=` aktywuje dbus-daemon (`Exec=`), więc portal działa
        # także wtedy, gdy jednostka nie jest jeszcze znana menedżerowi sesji.
        printf '%s\n' \
            '[D-BUS Service]' \
            'Name=org.freedesktop.impl.portal.desktop.luna' \
            "Exec=$prefix/libexec/xdg-desktop-portal-luna" \
            >"$dbus_dir/org.freedesktop.impl.portal.desktop.luna.service"
        printf '%s\n' \
            '[Unit]' \
            'Description=Luna portal backend (FileChooser, Settings)' \
            'PartOf=graphical-session.target' \
            'After=graphical-session.target' \
            '' \
            '[Service]' \
            'Type=dbus' \
            'BusName=org.freedesktop.impl.portal.desktop.luna' \
            "ExecStart=$prefix/libexec/xdg-desktop-portal-luna" \
            '' \
            '[Install]' \
            'WantedBy=graphical-session.target' \
            >"$unit_dir/xdg-desktop-portal-luna.service"
    fi
fi

# Pastelowy pakiet ikon freedesktop — wspólny dla Luny i aplikacji GTK/Qt.
# Instalujemy go przy **każdym** przebiegu (także `--only terminal/files/settings`),
# bo Pliki i Ustawienia szukają go w `<prefix>/share/icons`.
if [ -d "$root/assets/icons/Luna-Icons" ]; then
    step "Ikony Luna (PNG, freedesktop)"
    do_cmd install -d "$dest/share/icons"
    do_cmd cp -a "$root/assets/icons/Luna-Icons" "$dest/share/icons/"
    # Pastelowa ikona sesji Luny (także dla greeterów korzystających z hicolor).
    do_cmd install -D -m644 "$root/assets/branding/luna.svg" \
        "$dest/share/icons/hicolor/scalable/apps/luna.svg"
    if [ "$destdir" = "" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
        do_cmd gtk-update-icon-cache -q -t -f "$dest/share/icons/Luna-Icons" || true
    fi
fi

# Pomocnik PAM polkit musi być setuid root. W niektórych instalacjach PaganOS bit
# jest zgubiony — wtedy **żaden** agent (także luna-polkit) nie zweryfikuje hasła,
# a okno autoryzacji kończy się błędem. Przywracamy wyłącznie brakujący bit.
if [ "$destdir" = "" ] && [ "$(id -u)" -eq 0 ]; then
    for helper in /usr/lib/polkit-1/polkit-agent-helper-1 \
                  /usr/libexec/polkit-agent-helper-1 \
                  /usr/lib64/polkit-1/polkit-agent-helper-1; do
        if [ -f "$helper" ] && [ ! -u "$helper" ]; then
            say "polkit: przywracam setuid na $helper (wymagane do logowania hasłem)"
            do_cmd chmod 4755 "$helper"
        fi
    done

    # Reguła polkit dla Sklepu: tylko dokładne polecenia synchronizacji,
    # bez dodatkowych opcji (np. `apt-get update -o ...` NIE jest dopuszczone).
    # Polkit czyta reguły z /etc/polkit-1/rules.d/ oraz /usr/share/polkit-1/rules.d/.
    # Jeśli instalujemy z prefiksem innym niż /usr (np. /usr/local), demon polkit
    # nie zobaczy pliku w /usr/local/share, więc kopiujemy go także do systemowego katalogu reguł.
    if [ -f "$root/apps/luna-store/data/49-luna-store.rules" ]; then
        if [ -d /etc/polkit-1/rules.d ]; then
            say "polkit: instaluję wąską regułę synchronizacji Sklepu do /etc/polkit-1/rules.d/49-luna-store.rules"
            do_cmd install -D -m 644 "$root/apps/luna-store/data/49-luna-store.rules" "/etc/polkit-1/rules.d/49-luna-store.rules"
        elif [ -d /usr/share/polkit-1/rules.d ]; then
            say "polkit: instaluję wąską regułę synchronizacji Sklepu do /usr/share/polkit-1/rules.d/49-luna-store.rules"
            do_cmd install -D -m 644 "$root/apps/luna-store/data/49-luna-store.rules" "/usr/share/polkit-1/rules.d/49-luna-store.rules"
        fi
    fi
fi

# Automatyczne montowanie nośników USB z kluczem Luny: reguła udev musi leżeć
# w katalogu czytanym przez systemowy udevd (/etc/udev/rules.d), a udev musi
# zobaczyć jednostki systemd. Pomiń przy instalacji użytkownika i w destdir.
if [ "$destdir" = "" ] && [ "$(id -u)" -eq 0 ] && [ "$user_install" = 0 ] \
        && comp_selected luna; then
    if [ -f "$root/de/udev/70-luna-usb-mount.rules" ]; then
        do_cmd install -D -m 644 "$root/de/udev/70-luna-usb-mount.rules" "/etc/udev/rules.d/70-luna-usb-mount.rules"
        if command -v udevadm >/dev/null 2>&1; then
            do_cmd udevadm control --reload-rules || true
            do_cmd udevadm trigger --subsystem-match=block || true
        fi
    fi
    if command -v systemctl >/dev/null 2>&1; then
        do_cmd systemctl daemon-reload || true
    fi
fi

managed_bins="selene luna-shell luna-desktop luna-lock luna-keyring luna-polkit luna-eq luna-accounts luna-usb-pam luna-usb-key luna-usb-mount luna-security luna-plugin luna-plugin-view luna-greeter luna-greeter-config luna-demo luna-settings luna-files luna-media luna-clock luna-calculator luna-tasks luna-clipboard luna-store luna-store-update luna-welcome luna-installer luna-iso luna-editor luna-email luna-terminal luna-session"

# ── Inne kopie naszych binarek w PATH ────────────────────────────────────────
# Typowa pułapka: w /usr/bin leży stary `selene` z poprzedniej instalacji,
# a sesja uruchamia go zamiast świeżego z /usr/local/bin. Wykrywamy każdą
# inną kopię i ostrzegamy; `--purge-stale` usuwa je (poza celem instalacji).
stale_found=""
declare -A seen_dirs=()
for dir in /usr/local/bin /usr/bin /bin /usr/local/sbin /usr/sbin /sbin "$user_home/.local/bin"; do
    [ -d "$dir" ] || continue
    # /bin → /usr/bin, /sbin → /usr/bin itd. — bez tego te same pliki były
    # raportowane trzy razy.
    real_dir="$(cd "$dir" && pwd -P)"
    [ -z "${seen_dirs[$real_dir]:-}" ] || continue
    seen_dirs[$real_dir]=1
    for name in $managed_bins; do
        candidate="$dir/$name"
        [ -f "$candidate" ] && [ -x "$candidate" ] || continue
        [ "$candidate" -ef "$dest/bin/$name" ] && continue
        stale_found="$stale_found $candidate"
    done
done
if [ -n "$stale_found" ]; then
    say ""
    say "UWAGA: poza instalacją leżą INNE kopie binarek Luny:"
    for f in $stale_found; do say "  $f"; done
    say "  Zależnie od PATH sesja może uruchomić jedną z nich zamiast $dest/bin."
    if [ "$purge_stale" = 1 ]; then
        step "Usuwanie starych kopii (--purge-stale)"
        for f in $stale_found; do do_cmd rm -f "$f"; done
    else
        say "  Usuń je ręcznie albo uruchom instalator z --purge-stale."
    fi
fi

# Podsumowanie: co **naprawdę** leży teraz w prefiksie i skąd. Bez tego łatwo
# pomyśleć, że „instalacja nic nie zrobiła”, a problemem jest stary build albo
# nierestrygowana sesja (podmiana pliku nie restartuje działającego `selene`).
step "Zainstalowane binarki"
for name in $managed_bins; do
    s="$lib/$name"
    [ -f "$s" ] || s="$root/de/session/$name"
    d="$dest/bin/$name"
    [ -f "$d" ] || continue
    say "  $name"
    say "    źródło:     $(stat -c %y "$s" 2>/dev/null | cut -d. -f1)  ($s)"
    say "    zainstal.:  $(stat -c %y "$d" 2>/dev/null | cut -d. -f1)  ($d)"
    if command -v sha256sum >/dev/null 2>&1; then
        src_sum="$(sha256sum "$s" 2>/dev/null | cut -d' ' -f1)"
        dst_sum="$(sha256sum "$d" 2>/dev/null | cut -d' ' -f1)"
        if [ -n "$src_sum" ] && [ "$src_sum" = "$dst_sum" ]; then
            say "    sha256:     $(printf '%s' "$dst_sum" | cut -c1-12) (zgodne ze źródłem)"
        else
            say "    sha256:     RÓŻNE od źródła — plik nie został podmieniony!"
        fi
    fi
done
say ""
say "Uwaga: działająca sesja ma w pamięci STARE procesy — wyloguj się i zaloguj ponownie,"
say "żeby nowy selene/luna-shell faktycznie wystartował."

# Ikona sesji w rozmiarach rastrowych — dla greeterów bez rsvg.
if comp_selected base; then
step "Ikona sesji (rastrowa)"
if command -v rsvg-convert >/dev/null 2>&1; then
    for s in $icon_sizes; do
        dir="$dest/share/icons/hicolor/${s}x${s}/apps"
        do_cmd install -d "$dir"
        do_cmd rsvg-convert -w "$s" -h "$s" "$root/assets/branding/luna.svg" -o "$dir/luna.png"
    done
    do_cmd install -d "$dest/share/pixmaps"
    do_cmd rsvg-convert -w 256 -h 256 "$root/assets/branding/luna.svg" -o "$dest/share/pixmaps/luna.png"
    # Odświeżenie cache ikon tylko w instalacji systemowej (bez DESTDIR).
    if [ "$destdir" = "" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
        do_cmd gtk-update-icon-cache -q -t -f "$dest/share/icons/hicolor" || true
    fi
else
    say "  (pomijam PNG — brak rsvg-convert; greeter użyje SVG)"
fi
fi

# Skojarzenia plików: kliknięcie paczki ma otwierać „Paczki”.
# `xdg-mime default` zapisuje wybór w profilu użytkownika, więc robimy to
# wyłącznie przy instalacji `--user` (pod sudo trafiłby do profilu roota).
if comp_selected package && [ "$user_install" = 1 ] && [ "$dry_run" = 0 ]; then
    step "Skojarzenia plików (deb, rpm, AppImage, pag, Arch, exe, msi)"
    if command -v update-mime-database >/dev/null 2>&1; then
        update-mime-database "$dest/share/mime" >/dev/null 2>&1 || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$dest/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v xdg-mime >/dev/null 2>&1; then
        for mime in application/vnd.debian.binary-package application/x-rpm \
                    application/vnd.appimage application/x-iso9660-appimage \
                    application/x-appimage application/x-pagan-package \
                    application/x-arch-package application/x-msdownload \
                    application/vnd.microsoft.portable-executable application/x-msi; do
            xdg-mime default eu.luna.Package.desktop "$mime" 2>/dev/null || true
        done
        say "  ustawiono domyślną aplikację dla paczek deb/rpm/AppImage/pag/Arch/exe/msi"
    else
        say "  (brak xdg-mime — w menu „Otwórz za pomocą” wybierz Paczki)"
    fi
fi

# Timer sprawdzania aktualizacji Luna Store (systemd --user).
# Przy instalacji systemowej timer włącza `luna-session` przy zalogowaniu;
# przy `--user` próbujemy od razu, jeśli działa sesyjny menedżer systemd.
if [ "$user_install" = 1 ] && [ "$dry_run" = 0 ] && [ "$destdir" = "" ] \
    && comp_selected store && command -v systemctl >/dev/null 2>&1; then
    step "Włączanie timera aktualizacji (systemd --user)"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    if systemctl --user enable --now luna-store-update.timer >/dev/null 2>&1; then
        say "  timer luna-store-update.timer włączony (sprawdzanie co godzinę)"
    else
        say "  (nie udało się włączyć timera — zrobi to luna-session przy logowaniu)"
    fi
fi

step "Gotowe"
say "Zainstalowano w: $dest"
say ""
say "Uruchomienie sesji Luna na PC:"
say "  1) wyloguj się z bieżącego pulpitu (Selene musi przejąć master DRM),"
say "  2) wybierz sesję „Luna” w menedżerze logowania, albo z konsoli (TTY):"
say "       SELENE_BACKEND=drm luna-session"
say "  3) testowo, obok działającej sesji (bez przejmowania ekranu):"
say "       SELENE_BACKEND=nested selene &   # okno Selene na obecnym pulpicie"
say "       WAYLAND_DISPLAY=wayland-0 luna-shell"
say ""
say "Uwaga: na DRM/KMS potrzebny jest wolny master i dostęp do /dev/input (grupa 'input')."
