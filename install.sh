#!/usr/bin/env bash
# Główny instalator LunaDesktop (całe środowisko albo wybrane aplikacje).
#
# Uruchamia TUI (dialog/whiptail, a bez nich prosty wybór tekstowy), buduje
# wybrane komponenty jako zwykły użytkownik, instaluje je (systemowo przez sudo
# albo do ~/.local) i konfiguruje to, czego brakuje (m.in. greetd dla greetera).
#
# Przykłady:
#   ./install.sh                                   # TUI: wybór komponentów i trybu
#   ./install.sh --components selene,luna,files,editor
#   ./install.sh --user --components files,editor  # bez roota do ~/.local
#   ./install.sh --yes                             # domyślny zestaw bez pytania
#   ./install.sh --dry-run --yes --components files
#   ./install.sh --uninstall --yes --components files
#
# Zaawansowane opcje (destdir, --only, --purge-stale itd.) ma `scripts/install.sh`.

set -euo pipefail

prog="$(basename "$0")"
root="$(cd "$(dirname "$0")" && pwd)"
inner="$root/scripts/install.sh"

all_components="base selene luna greeter portal icons settings files media clock calculator tasks store welcome editor email terminal clipboard package installer iso demo"
default_components="base selene luna greeter portal icons settings files media clock calculator tasks store welcome editor email terminal clipboard package"

selected_components=""
mode=""
prefix="/usr/local"
prefix_explicit=0
do_build=1
dry_run=0
assume_yes=0
no_tui=0
uninstall=0
keep_old=0
with_demo=0
purge_stale=0
install_deps=1

say() { printf '%s\n' "$*"; }
step() { printf '\n\033[1m%s\033[0m\n' "$*"; }

usage() {
    cat <<EOF
$prog — instalator LunaDesktop

Użycie: $prog [opcje]

  --components LIST  komponenty do budowy i instalacji (po przecinku lub
                     spacje; można powtarzać). Pusta lista = domyślny zestaw
                     (środowisko + aplikacje, bez instalatora, ISO i demo).
  --only NAME        alias --components dla pojedynczego komponentu
  --user             instalacja dla użytkownika do ~/.local (bez roota)
  --system           instalacja systemowa (domyślnie /usr/local, przez sudo)
  --prefix DIR       prefiks instalacji systemowej (domyślnie /usr/local)
  --no-build         nie buduj — użyj istniejących binarek z target/release
  --no-deps          nie sprawdzaj/nie instaluj zależności systemowych
  --install-deps     instaluj brakujące zależności systemowe (domyślnie w trybie systemowym)
  --dry-run          pokaż plan, nic nie zmieniaj
  --no-tui           bez dialog/whiptail — prosty wybór tekstowy
  --yes, -y          bez pytań (domyślne komponenty/tryb, albo z opcji)
  --uninstall        usuń zainstalowane pliki (dla wybranych komponentów)
  --keep-old         przy instalacji nie usuwaj starej wersji
  --with-demo        dołącz demo/galerię widgetów (to samo co komponent demo)
  --purge-stale      usuń inne kopie binarek Luny z PATH
  -h, --help         ta pomoc

Komponenty:
  środowisko: base, selene, luna, greeter, portal, icons
  aplikacje:  settings, files, media, clock, calculator, tasks, store,
              welcome, editor, email, terminal, clipboard, package
  opcjonalne: installer, iso, demo

Przykłady:
  $prog
  $prog --user --components files,editor
  $prog --system --prefix /usr --components selene,luna,greeter
  $prog --dry-run --yes --components selene,luna,files
EOF
}

allowed_components() { printf '%s' "$all_components"; }

add_component() {
    local c="$1"
    case " $all_components " in
        *" $c "*) ;;
        *) echo "nieznany komponent: $c (dozwolone: ${all_components// /, })" >&2; exit 2 ;;
    esac
    case " $selected_components " in
        *" $c "*) ;;
        *) selected_components="${selected_components:+$selected_components }$c" ;;
    esac
}

add_component_list() {
    local raw="${1//,/ }" item
    for item in $raw; do
        [ -n "$item" ] || continue
        add_component "$item"
    done
}

component_desc() {
    case "$1" in
        base)       echo "Środowisko: sesja, tłumaczenia, motywy, ikona (zalecane)" ;;
        selene)     echo "Kompozytor Wayland Selene (sesja Luny)" ;;
        luna)       echo "Powłoka Luna (shell, desktop, keyring, blokada, USB)" ;;
        greeter)    echo "Ekran logowania Luna Greeter (greetd)" ;;
        portal)     echo "Natywny portal XDG (FileChooser, Settings)" ;;
        icons)      echo "Pastelowy pakiet ikon Luna-Icons" ;;
        settings)   echo "Centrum ustawień Luna Settings" ;;
        files)      echo "Menedżer plików Luna Files (+ gaminedes)" ;;
        media)      echo "Przeglądarka obrazów i filmów Luna Media" ;;
        clock)      echo "Zegar, kalendarz, minutnik, stoper Luna Time" ;;
        calculator) echo "Kalkulator standardowy i naukowy" ;;
        tasks)      echo "Menedżer procesów i monitor systemu" ;;
        store)      echo "Sklep z oprogramowaniem Luna Store" ;;
        welcome)    echo "Powitanie i nowości Luna Welcome" ;;
        editor)     echo "Edytor tekstu i kodu Luna Editor" ;;
        email)      echo "Klient poczty Luna Email (IMAP/SMTP)" ;;
        terminal)   echo "Emulator terminala Luna Terminal" ;;
        clipboard)  echo "Historia schowka Luna Clipboard" ;;
        package)    echo "Uniwersalny launcher paczek Luna Package" ;;
        installer)  echo "Instalator systemu z live ISO — opcjonalnie" ;;
        iso)        echo "Kreator własnej dystrybucji / ISO — opcjonalnie" ;;
        demo)       echo "Demo i galeria widgetów — tylko deweloperzy" ;;
        *)          echo "$1" ;;
    esac
}

is_default_component() {
    case " $default_components " in
        *" $1 "*) return 0 ;;
        *) return 1 ;;
    esac
}

normalize_components() {
    local out="" c
    for c in $all_components; do
        case " $selected_components " in
            *" $c "*) out="${out:+$out }$c" ;;
        esac
    done
    printf '%s' "$out"
}

# ── Parsowanie opcji ─────────────────────────────────────────────────────────
while [ $# -gt 0 ]; do
    case "$1" in
        --components) add_component_list "$2"; shift 2 ;;
        --components=*) add_component_list "${1#*=}"; shift ;;
        --only) add_component "$2"; shift 2 ;;
        --only=*) add_component "${1#*=}"; shift ;;
        --user) mode="user"; shift ;;
        --system) mode="system"; shift ;;
        --prefix) prefix="$2"; prefix_explicit=1; shift 2 ;;
        --prefix=*) prefix="${1#*=}"; prefix_explicit=1; shift ;;
        --no-build) do_build=0; shift ;;
        --no-deps) install_deps=0; shift ;;
        --install-deps) install_deps=1; shift ;;
        --dry-run) dry_run=1; shift ;;
        --no-tui) no_tui=1; shift ;;
        --yes|-y) assume_yes=1; shift ;;
        --uninstall) uninstall=1; shift ;;
        --keep-old) keep_old=1; shift ;;
        --with-demo) with_demo=1; shift ;;
        --purge-stale) purge_stale=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "nieznana opcja: $1" >&2; usage; exit 2 ;;
    esac
done

[ -f "$inner" ] || { echo "brak $inner — uruchom instalator z katalogu repozytorium" >&2; exit 1; }

# ── TUI ──────────────────────────────────────────────────────────────────────
TUI_TOOL=""
if [ "$no_tui" = 0 ] && [ "$assume_yes" = 0 ] && [ -t 0 ] && [ -t 1 ]; then
    if command -v dialog >/dev/null 2>&1; then
        TUI_TOOL="dialog"
    elif command -v whiptail >/dev/null 2>&1; then
        TUI_TOOL="whiptail"
    fi
fi

tui_checklist() {
    local -a args=()
    local c state out
    for c in $all_components; do
        if [ -n "$selected_components" ]; then
            case " $selected_components " in
                *" $c "*) state="on" ;;
                *)        state="off" ;;
            esac
        else
            if is_default_component "$c"; then state="on"; else state="off"; fi
        fi
        args+=("$c" "$(component_desc "$c")" "$state")
    done
    out="$("$TUI_TOOL" --backtitle "LunaDesktop — instalator" \
        --title "Komponenty" \
        --separate-output \
        --checklist "Zaznacz komponenty do zbudowania i zainstalowania.\nSpacja = wybór, Enter = zatwierdź." \
        24 86 20 "${args[@]}" 3>&1 1>&2 2>&3)" || return 1
    printf '%s' "$out"
}

tui_menu_mode() {
    local out
    out="$("$TUI_TOOL" --backtitle "LunaDesktop — instalator" \
        --title "Tryb instalacji" \
        --menu "Gdzie zainstalować Lunę?" 14 78 3 \
        system "Systemowo (/usr/local) — dla całego komputera (sudo)" \
        user "Dla użytkownika (~/.local) — bez roota" \
        3>&1 1>&2 2>&3)" || return 1
    printf '%s' "$out"
}

tui_input_prefix() {
    local out
    out="$("$TUI_TOOL" --backtitle "LunaDesktop — instalator" \
        --title "Prefiks instalacji" \
        --inputbox "Katalog docelowy instalacji systemowej:" 12 72 "$prefix" \
        3>&1 1>&2 2>&3)" || return 1
    printf '%s' "$out"
}

tui_confirm() {
    "$TUI_TOOL" --backtitle "LunaDesktop — instalator" \
        --title "Podsumowanie" \
        --yesno "$1" 18 78
}

plain_select_components() {
    local c line n i out
    local -A chosen=()
    if [ -n "$selected_components" ]; then
        for c in $selected_components; do chosen[$c]=1; done
    else
        for c in $default_components; do chosen[$c]=1; done
    fi
    while true; do
        printf '\nKomponenty (Enter = zatwierdź, numery = przełącz):\n' >&2
        i=1
        for c in $all_components; do
            if [ -n "${chosen[$c]:-}" ]; then mark="x"; else mark=" "; fi
            printf '  %2d) [%s] %-11s %s\n' "$i" "$mark" "$c" "$(component_desc "$c")" >&2
            i=$((i + 1))
        done
        printf '\nNumery do przełączenia (np. 20 21), Enter = OK: ' >&2
        read -r line || return 1
        [ -z "$line" ] && break
        line="${line//,/ }"
        local -A toggle=()
        for n in $line; do
            case "$n" in
                ''|*[!0-9]*) printf 'pomijam: %s\n' "$n" >&2; continue ;;
            esac
            if [ "$n" -ge 1 ] && [ "$n" -le 22 ]; then
                toggle[$n]=1
            else
                printf 'poza zakresem: %s\n' "$n" >&2
            fi
        done
        i=1
        for c in $all_components; do
            if [ -n "${toggle[$i]:-}" ]; then
                if [ -n "${chosen[$c]:-}" ]; then
                    unset 'chosen[$c]'
                else
                    chosen[$c]=1
                fi
            fi
            i=$((i + 1))
        done
    done
    out=""
    for c in $all_components; do
        if [ -n "${chosen[$c]:-}" ]; then
            out="${out:+$out }$c"
        fi
    done
    printf '%s' "$out"
}

plain_menu_mode() {
    local def="1" ans
    if [ "$mode" = "user" ] || { [ -z "$mode" ] && [ "$(id -u)" -ne 0 ]; }; then def="2"; fi
    printf '\nTryb instalacji:\n' >&2
    printf '  1) systemowo (%s, sudo)\n' "$prefix" >&2
    printf '  2) dla użytkownika (~/.local, bez roota)\n' >&2
    printf 'Wybór [%s]: ' "$def" >&2
    read -r ans || return 1
    [ -n "$ans" ] || ans="$def"
    case "$ans" in
        1) printf 'system' ;;
        2) printf 'user' ;;
        *) printf 'system' ;;
    esac
}

plain_confirm() {
    local ans
    printf '%s [T/n]: ' "$1" >&2
    read -r ans || return 1
    case "$ans" in
        ""|t|T|y|Y|tak|yes) return 0 ;;
        *) return 1 ;;
    esac
}

# Wybór komponentów i trybu (TUI albo zwykłe pytania).
if [ "$uninstall" = 0 ] && [ "$assume_yes" = 0 ]; then
    if [ ! -t 0 ]; then
        echo "brak interaktywnego terminala — użyj --yes albo podaj --components i tryb" >&2
        exit 2
    fi
    if [ -n "$TUI_TOOL" ]; then
        chosen="$(tui_checklist)" || { echo "Anulowano." >&2; exit 1; }
        selected_components="${chosen//$'\n'/ }"
        if [ -z "$selected_components" ]; then
            echo "nie wybrano żadnego komponentu" >&2
            exit 2
        fi
        if [ -z "$mode" ]; then
            mode="$(tui_menu_mode)" || { echo "Anulowano." >&2; exit 1; }
        fi
        if [ "$mode" = "system" ] && [ "$prefix_explicit" = 0 ]; then
            prefix="$(tui_input_prefix)" || { echo "Anulowano." >&2; exit 1; }
            [ -n "$prefix" ] || prefix="/usr/local"
        fi
    else
        selected_components="$(plain_select_components)" || { echo "Anulowano." >&2; exit 1; }
        if [ -z "$selected_components" ]; then
            echo "nie wybrano żadnego komponentu" >&2
            exit 2
        fi
        if [ -z "$mode" ]; then
            mode="$(plain_menu_mode)" || { echo "Anulowano." >&2; exit 1; }
        fi
        if [ "$mode" = "system" ]; then
            printf 'Prefiks instalacji [%s]: ' "$prefix" >&2
            read -r ans_prefix || exit 1
            [ -n "${ans_prefix:-}" ] && prefix="$ans_prefix"
        fi
    fi
fi

# Domyślne wartości, gdy nie było TUI ani podanych opcji.
if [ -z "$selected_components" ]; then
    if [ "$uninstall" = 1 ]; then
        selected_components=""   # pusto = wszystkie (jak w scripts/install.sh)
    else
        selected_components="$default_components"
    fi
fi
if [ "$uninstall" = 0 ] && [ -z "$selected_components" ]; then
    selected_components="$default_components"
fi
if [ "$uninstall" = 0 ] && [ "$with_demo" = 1 ]; then
    case " $selected_components " in
        *" demo "*) ;;
        *) selected_components="${selected_components:+$selected_components }demo" ;;
    esac
fi
selected_components="$(normalize_components)"
components_csv="${selected_components// /,}"

if [ -z "$mode" ]; then
    if [ "$(id -u)" -eq 0 ]; then
        mode="system"
    else
        mode="user"
    fi
fi
case "$mode" in
    system|user) ;;
    *) echo "nieznany tryb instalacji: $mode" >&2; exit 2 ;;
esac

if [ "$mode" = "user" ] && [ "$(id -u)" -eq 0 ] && [ -z "${SUDO_USER:-}" ]; then
    echo "tryb --user wymaga uruchomienia jako zwykły użytkownik (albo przez sudo)" >&2
    exit 1
fi

# ── Pomocnicze: uruchamianie jako użytkownik / root ──────────────────────────
target_user="$(id -un)"
if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    target_user="$SUDO_USER"
fi

run_as_target_user() {
    if [ "$(id -u)" -eq 0 ] && [ "$target_user" != "root" ]; then
        local h
        h="$(getent passwd "$target_user" 2>/dev/null | cut -d: -f6)"
        [ -n "$h" ] || h="/home/$target_user"
        local -a env_args=(
            env "HOME=$h" "PATH=$PATH"
            "CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target}"
        )
        [ -n "${CARGO:-}" ] && env_args+=("CARGO=$CARGO")
        sudo -u "$target_user" -H "${env_args[@]}" "$@"
    else
        "$@"
    fi
}

as_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    else
        sudo "$@"
    fi
}

ensure_sudo() {
    if [ "$mode" = "system" ] && [ "$(id -u)" -ne 0 ] && [ "$dry_run" = 0 ]; then
        if ! command -v sudo >/dev/null 2>&1; then
            echo "tryb systemowy wymaga sudo (albo użyj --user)" >&2
            exit 1
        fi
        sudo -v || { echo "brak autoryzacji sudo" >&2; exit 1; }
    fi
}

# ── Podsumowanie planu ───────────────────────────────────────────────────────
if [ "$uninstall" = 1 ]; then
    step "Plan: odinstalowanie Luny"
else
    step "Plan instalacji Luny"
fi
say "  komponenty: ${selected_components:-wszystkie}"
say "  tryb:       $mode"
[ "$mode" = "system" ] && say "  prefiks:    $prefix"
if [ "$uninstall" = 0 ]; then
    say "  budowanie:  $([ "$do_build" = 1 ] && echo tak || echo 'nie (--no-build)')"
    say "  zależności: $([ "$install_deps" = 1 ] && echo 'sprawdź/instaluj' || echo 'pomijam (--no-deps)')"
fi
say "  dry-run:    $([ "$dry_run" = 1 ] && echo tak || echo nie)"

if [ "$uninstall" = 0 ] && [ "$assume_yes" = 0 ] && [ -n "$TUI_TOOL" ]; then
    plan_text="Komponenty: ${selected_components// /, }\nTryb: $mode$([ "$mode" = system ] && printf '\nPrefiks: %s' "$prefix")\nBudowanie: $([ "$do_build" = 1 ] && echo tak || echo nie)\nZależności: $([ "$install_deps" = 1 ] && echo 'sprawdź/instaluj' || echo 'pomijam')"
    tui_confirm "$plan_text\n\nRozpocząć?" || { echo "Anulowano." >&2; exit 1; }
elif [ "$uninstall" = 0 ] && [ "$assume_yes" = 0 ] && [ -t 0 ]; then
    plain_confirm "Rozpocząć?" || { echo "Anulowano." >&2; exit 1; }
fi

# ── Odinstalowanie ───────────────────────────────────────────────────────────
if [ "$uninstall" = 1 ]; then
    if [ "$mode" = "system" ]; then
        cmd=(bash "$inner" --uninstall --prefix "$prefix")
        [ -n "$components_csv" ] && cmd+=(--components "$components_csv")
        if [ "$dry_run" = 1 ]; then
            say "  [dry-run] ${cmd[*]} --dry-run"
            cmd+=(--dry-run)
            "${cmd[@]}" || true
            exit 0
        fi
        if [ "$(id -u)" -eq 0 ]; then
            "${cmd[@]}"
        else
            ensure_sudo
            sudo "${cmd[@]}"
        fi
    else
        cmd=(bash "$inner" --uninstall --user)
        [ -n "$components_csv" ] && cmd+=(--components "$components_csv")
        [ "$dry_run" = 1 ] && cmd+=(--dry-run)
        run_as_target_user "${cmd[@]}"
    fi
    exit 0
fi

# ── Zależności systemowe ─────────────────────────────────────────────────────
if [ "$install_deps" = 1 ]; then
    if [ "$mode" = "system" ]; then
        step "Zależności systemowe"
        dep_cmd=(bash "$root/scripts/deps.sh" --components "$components_csv")
        [ "$do_build" = 1 ] && dep_cmd+=(--build)
        [ "$dry_run" = 1 ] && dep_cmd+=(--dry-run)
        if [ "$dry_run" = 1 ] || [ "$(id -u)" -eq 0 ]; then
            LUNA_BUILD_USER="$target_user" "${dep_cmd[@]}" \
                || say "  UWAGA: nie udało się zainstalować zależności — kontynuuję"
        else
            ensure_sudo
            sudo env "LUNA_BUILD_USER=$target_user" "${dep_cmd[@]}" \
                || say "  UWAGA: nie udało się zainstalować zależności — kontynuuję"
        fi
    else
        step "Sprawdzanie zależności systemowych (tryb --user)"
        dep_cmd=(bash "$root/scripts/deps.sh" --check --components "$components_csv")
        [ "$do_build" = 1 ] && dep_cmd+=(--build)
        if ! LUNA_BUILD_USER="$target_user" "${dep_cmd[@]}"; then
            say "  W trybie --user nie instaluję pakietów systemowych."
            say "  Użyj trybu systemowego albo uruchom: sudo ./scripts/deps.sh --components $components_csv$([ "$do_build" = 1 ] && echo ' --build')"
        fi
    fi
fi

# ── Budowanie (jako zwykły użytkownik) ───────────────────────────────────────
if [ "$do_build" = 1 ]; then
    step "Budowanie wybranych komponentów"
    if [ "$dry_run" = 1 ]; then
        say "  [dry-run] (jako $target_user) bash scripts/install.sh --build-only --components $components_csv"
    else
        if [ "$(id -u)" -eq 0 ] && { [ -z "${SUDO_USER:-}" ] || [ "$SUDO_USER" = "root" ]; }; then
            echo "budowanie jako root jest zabronione." >&2
            echo "  uruchom ./install.sh jako zwykły użytkownik (sudo pojawi się tylko przy instalacji)," >&2
            echo "  albo zbuduj wcześniej: ./scripts/install.sh --build-only --components $components_csv," >&2
            echo "  a potem: sudo ./install.sh --no-build --components $components_csv" >&2
            exit 1
        fi
        run_as_target_user bash "$inner" --build-only --components "$components_csv"
    fi
fi

# ── Instalacja ───────────────────────────────────────────────────────────────
if [ "$mode" = "system" ]; then
    step "Instalacja systemowa w $prefix"
    if [ "$dry_run" = 1 ]; then
        say "  [dry-run] bash scripts/install.sh --no-build --components $components_csv --prefix $prefix --dry-run"
        bash "$inner" --no-build --components "$components_csv" --prefix "$prefix" --dry-run || true
    else
        ensure_sudo
        cmd=(bash "$inner" --no-build --components "$components_csv" --prefix "$prefix")
        [ "$keep_old" = 1 ] && cmd+=(--keep-old)
        [ "$purge_stale" = 1 ] && cmd+=(--purge-stale)
        [ "$with_demo" = 1 ] && cmd+=(--with-demo)
        if [ "$(id -u)" -eq 0 ]; then
            "${cmd[@]}"
        else
            sudo "${cmd[@]}"
        fi
    fi
else
    step "Instalacja użytkownika (~/.local)"
    cmd=(bash "$inner" --no-build --user --components "$components_csv")
    [ "$keep_old" = 1 ] && cmd+=(--keep-old)
    [ "$purge_stale" = 1 ] && cmd+=(--purge-stale)
    [ "$with_demo" = 1 ] && cmd+=(--with-demo)
    [ "$dry_run" = 1 ] && cmd+=(--dry-run)
    run_as_target_user "${cmd[@]}"
fi

# ── Konfiguracja greetd (gdy wybrano greeter i tryb systemowy) ───────────────
configure_greetd() {
    case " $selected_components " in
        *" greeter "*) ;;
        *) return 0 ;;
    esac

    step "Konfiguracja greetd (ekran logowania Luna Greeter)"

    local example="$prefix/share/luna/greetd/config.toml.example"
    [ -f "$example" ] || example="$root/de/greetd/config.toml.example"
    if [ ! -f "$example" ]; then
        say "  brak przykładu config.toml — pomijam konfigurację greetd"
        return 0
    fi

    if [ -e /etc/greetd/config.toml ]; then
        say "  /etc/greetd/config.toml już istnieje — nie nadpisuję"
    elif [ "$dry_run" = 1 ]; then
        say "  [dry-run] install -D -m 644 $example /etc/greetd/config.toml (command=$prefix/bin/luna-greeter-session)"
    else
        tmp_cfg="$(mktemp)"
        sed "s|^command = \"luna-greeter-session\"|command = \"$prefix/bin/luna-greeter-session\"|" \
            "$example" >"$tmp_cfg"
        as_root install -D -m 644 "$tmp_cfg" /etc/greetd/config.toml
        rm -f "$tmp_cfg"
        say "  zapisano /etc/greetd/config.toml"
    fi

    if id -u greeter >/dev/null 2>&1; then
        say "  konto greeter już istnieje"
    elif [ "$dry_run" = 1 ]; then
        say "  [dry-run] useradd --system --home-dir /var/lib/greetd --create-home --shell /usr/sbin/nologin greeter"
    elif command -v useradd >/dev/null 2>&1; then
        as_root useradd --system --home-dir /var/lib/greetd --create-home \
            --shell /usr/sbin/nologin greeter
        say "  utworzono konto greeter"
    else
        say "  UWAGA: brak useradd — utwórz konto greeter ręcznie"
    fi

    local groups="" g
    for g in video render input; do
        if getent group "$g" >/dev/null 2>&1; then
            groups="${groups:+$groups,}$g"
        fi
    done
    if [ -n "$groups" ] && { [ "$dry_run" = 1 ] || id -u greeter >/dev/null 2>&1; }; then
        if [ "$dry_run" = 1 ]; then
            say "  [dry-run] usermod -aG $groups greeter"
        else
            as_root usermod -aG "$groups" greeter || true
            say "  greeter w grupach: $groups"
        fi
    fi

    if [ ! -f /etc/pam.d/greetd ]; then
        say "  UWAGA: brak /etc/pam.d/greetd — zainstaluj pakiet greetd (zapewnia PAM)"
    fi

    if command -v systemctl >/dev/null 2>&1; then
        local other_dm="" dm
        for dm in lightdm gdm gdm3 sddm lxdm xdm ly; do
            if systemctl is-enabled "$dm.service" >/dev/null 2>&1; then
                other_dm="${other_dm:+$other_dm }$dm"
            fi
        done
        if systemctl cat greetd.service >/dev/null 2>&1; then
            if systemctl is-enabled greetd.service >/dev/null 2>&1; then
                say "  usługa greetd jest już włączona"
            elif [ -n "$other_dm" ]; then
                say "  UWAGA: włączony jest inny menedżer logowania: $other_dm"
                say "    wyłącz go i włącz greetd:"
                say "      sudo systemctl disable --now ${other_dm// / }"
                say "      sudo systemctl enable --now greetd"
            elif [ "$dry_run" = 1 ]; then
                say "  [dry-run] systemctl enable greetd.service"
            else
                as_root systemctl enable greetd.service || true
                say "  włączono usługę greetd (wyloguj się albo zrestartuj, żeby ją uruchomić)"
            fi
        else
            say "  greetd nie jest zainstalowany — zainstaluj pakiet 'greetd', potem:"
            say "    sudo systemctl enable --now greetd"
        fi
    fi
}

if [ "$mode" = "system" ] && [ "$dry_run" = 1 ]; then
    configure_greetd
elif [ "$mode" = "system" ]; then
    configure_greetd
fi

step "Gotowe"
if [ "$mode" = "system" ]; then
    say "Luna zainstalowana systemowo w $prefix."
else
    say "Luna zainstalowana w ~/.local."
fi
say "Szczegóły i diagnostyka: luna-greeter --list, docs/greeter.md, scripts/install.sh --help"
