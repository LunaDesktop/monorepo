#!/bin/sh
# Audyt znanych podatności w zależnościach wszystkich workspace'ów Luny.
#
#   ./scripts/audit-deps.sh
#
# Wymaga `cargo-audit` (cargo install cargo-audit). Skrypt nie zmienia plików.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"

if ! command -v cargo-audit >/dev/null 2>&1 && ! cargo audit --version >/dev/null 2>&1; then
    echo "brak cargo-audit: zainstaluj 'cargo install cargo-audit'" >&2
    exit 2
fi

status=0
for lock in \
    "$root/Cargo.lock" \
    "$root/selene/Cargo.lock" \
    "$root/luna-greeter/Cargo.lock" \
    "$root/apps"/*/Cargo.lock; do
    [ -f "$lock" ] || continue
    dir=$(dirname "$lock")
    echo "==> $dir"
    if ! (cd "$dir" && cargo audit --quiet); then
        status=1
    fi
done

if [ "$status" -ne 0 ]; then
    echo "Wykryto podatne zależności — zaktualizuj lub udokumentuj wyjątek." >&2
fi
exit "$status"
