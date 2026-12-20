#!/usr/bin/env bash
# Generuje lokalny tarball workspace'u libLuna (dla receptur PaganOS) i składa gotowy
# do wysłania katalog `out/de/<receptura>/` z uzupełnionymi sumami sha256.
#
# Szablony w de/*/PAGBUILD.yaml zostają nietknięte (mają tokeny __*_SHA256__).
# Generowane są tylko receptury, które istnieją w `de/` — brakujące wpisy są pomijane.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(git -C "$here" rev-parse --show-toplevel)"
ver="$(grep -m1 '^version =' "$root/libluna/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
tarball="luna-${ver}.tar.gz"

out="$here/out/de"
rm -rf "$here/out"
mkdir -p "$out/libluna"

# `git archive HEAD` widzi tylko zacommitowane pliki — bez Cargo.lock build --locked padnie.
missing=""
for lock in libluna/Cargo.lock luna/Cargo.lock luna-i18n/Cargo.lock luna-region/Cargo.lock \
            selene/Cargo.lock luna-greeter/Cargo.lock \
            apps/luna-demo/Cargo.lock apps/luna-files/Cargo.lock apps/luna-media/Cargo.lock \
            apps/luna-settings/Cargo.lock apps/luna-terminal/Cargo.lock apps/luna-clock/Cargo.lock \
            apps/luna-calculator/Cargo.lock apps/luna-editor/Cargo.lock apps/luna-installer/Cargo.lock \
            apps/luna-store/Cargo.lock apps/luna-welcome/Cargo.lock apps/luna-iso/Cargo.lock \
            apps/luna-eq/Cargo.lock apps/xdg-desktop-portal-luna/Cargo.lock \
            apps/luna-package/Cargo.lock apps/luna-package-gui/Cargo.lock; do
    git -C "$root" ls-files --error-unmatch "$lock" >/dev/null 2>&1 || missing="$missing $lock"
done
if [ -n "$missing" ]; then
    echo "UWAGA: nieśledzone Cargo.lock (tarball ich nie zawiera):$missing" >&2
    echo "        zacommituj je przed wydaniem — receptury budują z --locked." >&2
fi

# Niektóre aplikacje są osobnymi repozytoriami (gitlinki). `git archive` pomija
# ich zawartość, a receptury budują je z tarballa — dokładamy więc archiwa HEAD
# tych repozytoriów pod właściwe katalogi.
nested=""
for sub in $(git -C "$root" ls-files -s | awk '$1 == "160000" { print $4 }'); do
    if ! git -C "$root/$sub" rev-parse --verify HEAD >/dev/null 2>&1; then
        echo "UWAGA: pomijam gitlink $sub (brak HEAD repozytorium)" >&2
        continue
    fi
    if [ -n "$(git -C "$root/$sub" status --porcelain)" ]; then
        echo "UWAGA: $sub ma niezacommitowane zmiany — do tarballa trafi tylko HEAD" >&2
    fi
    nested="$nested $sub"
done

recipes=""
for dir in libluna selene luna-settings luna-shell luna-greeter luna-desktop \
           xdg-desktop-portal-luna luna-package; do
    if [ -f "$here/de/$dir/PAGBUILD.yaml" ]; then
        mkdir -p "$out/$dir"
        recipes="$recipes $dir"
    fi
done

# Tarball z bieżącego HEAD (tylko pliki zacommitowane), katalog nadrzędny: luna-${ver}/
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/luna-${ver}"
git -C "$root" archive --format=tar HEAD | tar -xf - -C "$tmp/luna-${ver}"
for sub in $nested; do
    mkdir -p "$tmp/luna-${ver}/$sub"
    git -C "$root/$sub" archive --format=tar HEAD \
        | tar -xf - -C "$tmp/luna-${ver}/$sub"
done
tar -czf "$out/libluna/$tarball" -C "$tmp" "luna-${ver}"
for dir in $recipes; do
    if [ "$dir" != "libluna" ]; then
        cp -f "$out/libluna/$tarball" "$out/$dir/$tarball"
    fi
done

sha_of() {
    if [ -f "$1" ]; then
        sha256sum "$1" | cut -d' ' -f1
    else
        printf ''
    fi
}

copy_if_exists() {
    if [ -f "$1" ]; then
        cp -f "$1" "$2"
    fi
}

sha_tar="$(sha_of "$out/libluna/$tarball")"
sha_ses="$(sha_of "$here/de/selene/luna-session")"
sha_desk="$(sha_of "$here/de/selene/selene.desktop")"
sha_settings_desk="$(sha_of "$root/de/session/eu.luna.Settings.desktop")"
sha_portals="$(sha_of "$here/de/luna-shell/luna-portals.conf")"
sha_shell_ses="$(sha_of "$here/de/luna-shell/luna-session")"

if [ -f "$here/de/libluna/PAGBUILD.yaml" ]; then
    sed "s/__TARBALL_SHA256__/$sha_tar/" \
        "$here/de/libluna/PAGBUILD.yaml" > "$out/libluna/PAGBUILD.yaml"
fi

if [ -f "$here/de/selene/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        -e "s/__SESSION_SHA256__/$sha_ses/" \
        -e "s/__DESKTOP_SHA256__/$sha_desk/" \
        "$here/de/selene/PAGBUILD.yaml" > "$out/selene/PAGBUILD.yaml"
    copy_if_exists "$here/de/selene/luna-session" "$out/selene/"
    copy_if_exists "$here/de/selene/selene.desktop" "$out/selene/"
fi

if [ -f "$here/de/luna-settings/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        -e "s/__DESKTOP_SHA256__/$sha_settings_desk/" \
        "$here/de/luna-settings/PAGBUILD.yaml" > "$out/luna-settings/PAGBUILD.yaml"
    copy_if_exists "$root/de/session/eu.luna.Settings.desktop" "$out/luna-settings/"
fi

if [ -f "$here/de/luna-shell/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        -e "s/__SESSION_SHA256__/$sha_shell_ses/" \
        -e "s/__PORTALS_SHA256__/$sha_portals/" \
        "$here/de/luna-shell/PAGBUILD.yaml" > "$out/luna-shell/PAGBUILD.yaml"
    copy_if_exists "$here/de/luna-shell/luna-session" "$out/luna-shell/"
    copy_if_exists "$here/de/luna-shell/luna-portals.conf" "$out/luna-shell/"
fi

if [ -f "$here/de/luna-greeter/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        "$here/de/luna-greeter/PAGBUILD.yaml" > "$out/luna-greeter/PAGBUILD.yaml"
fi

if [ -f "$here/de/luna-desktop/PAGBUILD.yaml" ]; then
    # Metapakiet nie ma źródeł ani sum — kopiujemy bez podmian.
    cp -f "$here/de/luna-desktop/PAGBUILD.yaml" "$out/luna-desktop/PAGBUILD.yaml"
fi

if [ -f "$here/de/xdg-desktop-portal-luna/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        "$here/de/xdg-desktop-portal-luna/PAGBUILD.yaml" \
        > "$out/xdg-desktop-portal-luna/PAGBUILD.yaml"
fi

if [ -f "$here/de/luna-package/PAGBUILD.yaml" ]; then
    sed -e "s/__TARBALL_SHA256__/$sha_tar/" \
        "$here/de/luna-package/PAGBUILD.yaml" \
        > "$out/luna-package/PAGBUILD.yaml"
fi

cat <<MSG
libLuna ${ver} — gotowe do wysłania w: packaging/paganos/out/

  sha256 tarball        : $sha_tar
  sha256 session        : $sha_ses
  sha256 selene.desktop : $sha_desk
  sha256 settings.desktop: $sha_settings_desk
  sha256 portals        : $sha_portals

Skopiuj zawartość do repo receptur:
MSG
for dir in $recipes; do
    printf '  packaging/paganos/out/de/%-28s ->  de/%s/\n' "$dir/" "$dir"
done
cat <<MSG

Test lokalny (gdy masz pagbuild):
MSG
for dir in $recipes; do
    printf '  pagbuild packaging/paganos/out/de/%s/PAGBUILD.yaml\n' "$dir"
done
