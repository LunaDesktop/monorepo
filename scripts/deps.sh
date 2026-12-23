#!/usr/bin/env bash
# Zależności systemowe LunaDesktop — sprawdzanie i instalacja.
#
# LibLuna jest biblioteką Rusta linkowaną statycznie do każdej aplikacji, więc
# nie ma osobnego pakietu/libki do instalowania. Instalator kładzie natomiast
# jej dane runtime (tłumaczenia, motywy, licencję) w `share/luna` oraz
# wtyczkę LADSPA `libluna-eq.so`. Ten skrypt dba o zależności systemowe:
# biblioteki i narzędzia potrzebne przez wybrane komponenty.
#
# Obsługiwane menedżery pakietów: pag (PaganOS), pacman (Arch), apt (Debian/
# Ubuntu), dnf (Fedora). Inne systemy dostają listę pakietów do instalacji.
#
# Przykłady:
#   ./scripts/deps.sh --check --components selene,luna,greeter
#   sudo ./scripts/deps.sh --components selene,luna,files,media
#   ./scripts/deps.sh --print --components media
#   ./scripts/deps.sh --dry-run --components files --build

set -euo pipefail

prog="$(basename "$0")"
components=""
include_build=0
dry_run=0
check_only=0
print_only=0

all_components="base selene luna greeter portal icons settings files media clock calculator tasks store welcome editor email terminal clipboard package installer iso demo"
default_components="base selene luna greeter portal icons settings files media clock calculator tasks store welcome editor email terminal clipboard package"

say() { printf '%s\n' "$*"; }
warn() { printf '%s\n' "$*" >&2; }

usage() {
    cat <<EOF
$prog — zależności systemowe LunaDesktop

Użycie: $prog [opcje]

  --components LIST  komponenty (po przecinku/spacje; pusto = domyślny zestaw)
  --build            dodaj zależności budowania (Rust, pkg-config, nagłówki)
  --check            tylko sprawdź brakujące pakiety (kod 1, gdy czegoś brak)
  --print            wypisz pakiety, które zostałyby zainstalowane/sprawdzone
  --dry-run          pokaż polecenie instalacji, nic nie instaluj
  -h, --help         ta pomoc

Menedżer pakietów można wymusić zmienną: LUNA_PM=pag|pacman|apt|dnf
EOF
}

add_component_list() {
    local raw="${1//,/ }" item
    for item in $raw; do
        [ -n "$item" ] || continue
        case " $all_components " in
            *" $item "*) ;;
            *) warn "nieznany komponent: $item"; exit 2 ;;
        esac
        case " $components " in
            *" $item "*) ;;
            *) components="${components:+$components }$item" ;;
        esac
    done
}

while [ $# -gt 0 ]; do
    case "$1" in
        --components) add_component_list "$2"; shift 2 ;;
        --components=*) add_component_list "${1#*=}"; shift ;;
        --build) include_build=1; shift ;;
        --check) check_only=1; shift ;;
        --print) print_only=1; shift ;;
        --dry-run) dry_run=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) warn "nieznana opcja: $1"; usage >&2; exit 2 ;;
    esac
done

if [ -z "$components" ]; then
    components="$default_components"
fi

# ── Komponenty → kanoniczne zależności ───────────────────────────────────────
deps=""
seen_deps=""

add_dep() {
    local d="$1"
    [ -n "$d" ] || return 0
    case " $seen_deps " in
        *" $d "*) return 0 ;;
    esac
    seen_deps="$seen_deps $d"
    deps="${deps:+$deps }$d"
}

add_deps() {
    local d
    for d in $1; do add_dep "$d"; done
}

add_common() { add_deps "xkbcommon dejavu fontconfig"; }
add_installer_deps() {
    add_common
    add_deps "polkit util_linux coreutils rsync gptfdisk parted e2fsprogs btrfs_progs xfsprogs dosfstools cryptsetup grub syslinux shadow initramfs"
}

for comp in $components; do
    case "$comp" in
        icons)
            # Sam pakiet ikon nie potrzebuje bibliotek runtime.
            ;;
        base)
            add_common
            ;;
        selene)
            add_common
            add_deps "mesa libglvnd libinput seatd systemd xorg_xwayland pipewire dbus xdg_portal xdg_portal_gtk xdg_portal_wlr xdg_utils wayland xkeyboard_config"
            ;;
        luna)
            add_common
            add_deps "dbus polkit sudo systemd networkmanager udisks2 xdg_utils xdg_portal xdg_portal_gtk xdg_portal_wlr shared_mime_info pipewire util_linux"
            ;;
        greeter)
            add_common
            add_deps "greetd pam polkit systemd"
            ;;
        portal)
            add_common
            add_deps "dbus systemd xdg_portal"
            ;;
        settings)
            add_common
            add_deps "networkmanager bluez polkit sudo pipewire wireplumber upower power_profiles_daemon cups colord xdg_utils xdg_portal xdg_portal_gtk"
            ;;
        files)
            add_common
            add_deps "udisks2 util_linux xdg_utils shared_mime_info libarchive"
            ;;
        media)
            add_common
            add_deps "ffmpeg poppler ghostscript libraw xdg_utils"
            ;;
        editor)
            add_common
            add_deps "curl tar xdg_utils"
            ;;
        email)
            add_common
            add_deps "ca_certificates dbus"
            ;;
        store)
            add_common
            add_deps "dbus pag flatpak polkit sudo xdg_utils"
            ;;
        welcome)
            add_common
            add_deps "xdg_utils"
            ;;
        package)
            add_common
            add_deps "libarchive bubblewrap"
            ;;
        installer)
            add_installer_deps
            ;;
        iso)
            add_installer_deps
            add_deps "libisoburn mtools squashfs_tools dracut grub gnupg e2fsprogs dosfstools parted gptfdisk wayland mesa libglvnd xorg_libx11 xorg_libxcursor xorg_libxrandr xorg_libxi"
            ;;
        demo|clock|calculator|tasks|terminal|clipboard)
            add_common
            ;;
    esac
done

have_cargo() {
    command -v cargo >/dev/null 2>&1 && return 0
    local u="${LUNA_BUILD_USER:-${SUDO_USER:-}}"
    if [ -n "$u" ] && [ "$u" != "root" ]; then
        local h
        h="$(getent passwd "$u" 2>/dev/null | cut -d: -f6)"
        if [ -n "$h" ] && [ -x "$h/.cargo/bin/cargo" ]; then return 0; fi
    fi
    [ -x "$HOME/.cargo/bin/cargo" ] && return 0
    return 1
}

if [ "$include_build" = 1 ]; then
    add_deps "b_pkgconf b_wayland b_wayland_protocols b_libinput b_systemd b_seatd b_libdrm b_mesa b_libglvnd b_xkbcommon b_xorgproto b_cc"
    if ! have_cargo; then
        add_dep b_rust
    fi
fi

# ── Kanoniczne nazwy → nazwy pakietów dystrybucji ────────────────────────────
declare -A DEFAULT=(
    [xkbcommon]=libxkbcommon
    [dejavu]=dejavu-ttf
    [fontconfig]=xorg-fontconfig
    [mesa]=mesa
    [libglvnd]=libglvnd
    [libinput]=libinput
    [seatd]=seatd
    [systemd]=systemd
    [xorg_xwayland]=xorg-xwayland
    [pipewire]=pipewire
    [dbus]=dbus
    [xdg_portal]=xdg-desktop-portal
    [xdg_portal_gtk]=xdg-desktop-portal-gtk
    [xdg_portal_wlr]=xdg-desktop-portal-wlr
    [xdg_utils]=xdg-utils
    [wayland]=wayland
    [xkeyboard_config]=xorg-xkeyboard-config
    [polkit]=polkit
    [sudo]=sudo
    [networkmanager]=networkmanager
    [udisks2]=udisks2
    [shared_mime_info]=shared-mime-info
    [util_linux]=util-linux
    [bluez]=bluez
    [wireplumber]=wireplumber
    [upower]=upower
    [power_profiles_daemon]=power-profiles-daemon
    [cups]=cups
    [colord]=colord
    [ffmpeg]=ffmpeg
    [poppler]=poppler
    [ghostscript]=ghostscript
    [libraw]=libraw
    [curl]=curl
    [tar]=tar
    [ca_certificates]=ca-certificates
    [pag]=pag
    [flatpak]=flatpak
    [libarchive]=libarchive
    [bubblewrap]=bubblewrap
    [rsync]=rsync
    [gptfdisk]=gptfdisk
    [parted]=parted
    [e2fsprogs]=e2fsprogs
    [btrfs_progs]=btrfs-progs
    [xfsprogs]=xfsprogs
    [dosfstools]=dosfstools
    [cryptsetup]=cryptsetup
    [grub]=grub
    [syslinux]=syslinux
    [shadow]=shadow
    [initramfs]=pagan-initramfs
    [libisoburn]=libisoburn
    [mtools]=mtools
    [squashfs_tools]=squashfs-tools
    [dracut]=dracut
    [gnupg]=gnupg
    [xorg_libx11]=xorg-libx11
    [xorg_libxcursor]=xorg-libxcursor
    [xorg_libxrandr]=xorg-libxrandr
    [xorg_libxi]=xorg-libxi
    [librsvg]=librsvg
    [pam]=pam
    [greetd]=greetd
    [coreutils]=coreutils
    # zależności budowania (PaganOS trzyma nagłówki w pakietach głównych)
    [b_rust]=rustc
    [b_pkgconf]=pkgconf
    [b_wayland]=wayland
    [b_wayland_protocols]=wayland-protocols
    [b_libinput]=libinput
    [b_systemd]=systemd
    [b_seatd]=seatd
    [b_libdrm]=xorg-libdrm
    [b_mesa]=mesa
    [b_libglvnd]=libglvnd
    [b_xkbcommon]=libxkbcommon
    [b_xorgproto]=xorgproto
    [b_cc]=gcc
)

declare -A OV_pacman=(
    [dejavu]=ttf-dejavu
    [fontconfig]=fontconfig
    [xkeyboard_config]=xkeyboard-config
    [pag]=pacman
    [initramfs]=mkinitcpio
    [xorg_libx11]=libx11
    [xorg_libxcursor]=libxcursor
    [xorg_libxrandr]=libxrandr
    [xorg_libxi]=libxi
    [b_rust]=rust
    [b_libdrm]=libdrm
)

declare -A OV_apt=(
    [dejavu]=fonts-dejavu-core
    [fontconfig]=fontconfig
    [mesa]="libgbm1 libegl1 libgl1-mesa-dri"
    [libglvnd]=libglvnd0
    [libinput]=libinput10
    [seatd]=libseat1
    [systemd]="systemd libudev1"
    [xorg_xwayland]=xwayland
    [xkeyboard_config]=xkb-data
    [wayland]=libwayland-client0
    [polkit]=polkitd
    [networkmanager]=network-manager
    [poppler]=poppler-utils
    [libraw]=libraw-bin
    [pag]=apt
    [libarchive]=libarchive-tools
    [gptfdisk]=gdisk
    [grub]=grub-common
    [shadow]=passwd
    [initramfs]=initramfs-tools
    [libisoburn]=xorriso
    [xorg_libx11]=libx11-6
    [xorg_libxcursor]=libxcursor1
    [xorg_libxrandr]=libxrandr2
    [xorg_libxi]=libxi6
    [librsvg]=librsvg2-bin
    [pam]=libpam0g
    [b_rust]=cargo
    [b_pkgconf]=pkg-config
    [b_wayland]=libwayland-dev
    [b_wayland_protocols]=wayland-protocols
    [b_libinput]=libinput-dev
    [b_systemd]="libsystemd-dev libudev-dev"
    [b_seatd]=libseat-dev
    [b_libdrm]=libdrm-dev
    [b_mesa]="libgbm-dev libegl-dev libgl-dev"
    [b_libglvnd]=libglvnd-dev
    [b_xkbcommon]=libxkbcommon-dev
    [b_xorgproto]=x11proto-dev
    [b_cc]=build-essential
)

declare -A OV_dnf=(
    [dejavu]=dejavu-sans-fonts
    [fontconfig]=fontconfig
    [mesa]="mesa-libgbm mesa-libEGL mesa-libGL mesa-dri-drivers"
    [seatd]=libseat
    [systemd]="systemd systemd-libs"
    [xorg_xwayland]=xorg-x11-server-Xwayland
    [xkeyboard_config]=xkeyboard-files
    [wayland]=libwayland-client
    [networkmanager]=NetworkManager
    [poppler]=poppler-utils
    [libraw]=LibRaw
    [pag]=dnf
    [libarchive]=bsdtar
    [gptfdisk]=gdisk
    [grub]=grub2-tools
    [shadow]=shadow-utils
    [initramfs]=dracut
    [libisoburn]=xorriso
    [xorg_libx11]=libX11
    [xorg_libxcursor]=libXcursor
    [xorg_libxrandr]=libXrandr
    [xorg_libxi]=libXi
    [librsvg]=librsvg2-tools
    [gnupg]=gnupg2
    [b_rust]=cargo
    [b_pkgconf]=pkgconf-pkg-config
    [b_wayland]=wayland-devel
    [b_wayland_protocols]=wayland-protocols-devel
    [b_libinput]=libinput-devel
    [b_systemd]=systemd-devel
    [b_seatd]=libseat-devel
    [b_libdrm]=libdrm-devel
    [b_mesa]="mesa-libgbm-devel mesa-libEGL-devel mesa-libGL-devel"
    [b_libglvnd]=libglvnd-devel
    [b_xkbcommon]=libxkbcommon-devel
    [b_xorgproto]=xorg-x11-proto-devel
    [b_cc]=gcc
)

map_pkg() {
    local pm="$1" key="$2" v="" ov="OV_$pm"
    if declare -p "$ov" >/dev/null 2>&1; then
        local -n m="$ov"
        v="${m[$key]:-}"
    fi
    if [ -z "$v" ]; then
        v="${DEFAULT[$key]:-}"
    fi
    printf '%s' "$v"
}

detect_pm() {
    if [ -n "${LUNA_PM:-}" ]; then
        printf '%s' "$LUNA_PM"; return 0
    fi
    local id=""
    if [ -r /etc/os-release ]; then
        id="$(sed -n 's/^ID=//; s/"//g; p' /etc/os-release | head -n1)"
    fi
    if [ "$id" = "pagan" ] && command -v pag >/dev/null 2>&1; then
        printf 'pag'; return 0
    fi
    if command -v apt-get >/dev/null 2>&1; then printf 'apt'; return 0; fi
    if command -v pacman >/dev/null 2>&1; then printf 'pacman'; return 0; fi
    if command -v dnf >/dev/null 2>&1; then printf 'dnf'; return 0; fi
    if command -v pag >/dev/null 2>&1; then printf 'pag'; return 0; fi
    printf 'none'
}

pm="$(detect_pm)"
case "$pm" in
    pag|pacman|apt|dnf) ;;
    *)
        if [ "$print_only" = 1 ]; then
            # Wypisz kanoniczne nazwy + rozwiązaną listę, nawet bez PM.
            for key in $deps; do
                say "$(map_pkg pag "$key")"
            done | awk 'NF'
            exit 0
        fi
        warn "Nie rozpoznano menedżera pakietów (pag/pacman/apt/dnf)."
        warn "Zainstaluj ręcznie biblioteki i narzędzia dla komponentów: $components"
        for key in $deps; do
            v="$(map_pkg pag "$key")"
            [ -n "$v" ] && warn "  $v"
        done
        exit 0
        ;;
esac

# ── Sprawdzenie zainstalowanych pakietów ─────────────────────────────────────
declare -A installed_set=()

load_installed() {
    local p
    case "$pm" in
        pag)
            if [ -r /var/lib/pag/installed.json ] && command -v python3 >/dev/null 2>&1; then
                while IFS= read -r p; do
                    [ -n "$p" ] && installed_set["$p"]=1
                done < <(python3 -c 'import json; print("\n".join(json.load(open("/var/lib/pag/installed.json")).keys()))')
            else
                while IFS= read -r p; do
                    [ -n "$p" ] && installed_set["$p"]=1
                done < <(pag list --installed 2>/dev/null \
                    | sed -n 's/^  \(.*\)-[0-9][^ ]*  –.*/\1/p')
            fi
            ;;
        pacman)
            while IFS= read -r p; do
                [ -n "$p" ] && installed_set["$p"]=1
            done < <(pacman -Qq 2>/dev/null || true)
            ;;
        apt)
            while IFS= read -r p; do
                [ -n "$p" ] && installed_set["$p"]=1
            done < <(dpkg-query -W -f='${Status}\t${Package}\n' 2>/dev/null \
                | awk -F'\t' '$1=="install ok installed" {print $2}')
            ;;
        dnf)
            while IFS= read -r p; do
                [ -n "$p" ] && installed_set["$p"]=1
            done < <(rpm -qa --qf '%{NAME}\n' 2>/dev/null || true)
            ;;
    esac
}

load_installed

all_pkgs=""
missing=""
missing_seen=""

add_missing() {
    local p
    for p in $1; do
        case " $missing_seen " in
            *" $p "*) continue ;;
        esac
        missing_seen="$missing_seen $p"
        missing="${missing:+$missing }$p"
    done
}

for key in $deps; do
    pkgs="$(map_pkg "$pm" "$key")"
    [ -n "$pkgs" ] || continue
    for p in $pkgs; do
        all_pkgs="${all_pkgs:+$all_pkgs }$p"
        if [ -z "${installed_set[$p]:-}" ]; then
            add_missing "$p"
        fi
    done
done

if [ "$print_only" = 1 ]; then
    for p in $all_pkgs; do say "$p"; done
    exit 0
fi

if [ -z "$missing" ]; then
    say "Wszystkie zależności dla wybranych komponentów są już zainstalowane ($pm)."
    exit 0
fi

if [ "$check_only" = 1 ]; then
    say "Brakujące pakiety ($pm): $missing"
    exit 1
fi

say "Brakujące zależności ($pm): $missing"

case "$pm" in
    pag)    install_cmd=(pag install -y $missing) ;;
    pacman) install_cmd=(pacman -S --needed --noconfirm $missing) ;;
    apt)    install_cmd=(apt-get install -y $missing) ;;
    dnf)    install_cmd=(dnf install -y $missing) ;;
esac

if [ "$dry_run" = 1 ]; then
    say "  [dry-run] ${install_cmd[*]}"
    exit 0
fi

if [ "$(id -u)" -eq 0 ]; then
    "${install_cmd[@]}"
else
    if ! command -v sudo >/dev/null 2>&1; then
        warn "instalacja pakietów wymaga roota (brak sudo)"
        exit 1
    fi
    sudo "${install_cmd[@]}"
fi
