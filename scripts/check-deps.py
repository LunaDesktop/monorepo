#!/usr/bin/env python3
"""Guards the dependency direction between libLuna/Luna crates.

Each manifest is inspected via `cargo metadata --no-deps` and every internal
dependency must be explicitly allowed for the owning package. This prevents
architecture regressions such as platform -> i18n or i18n -> core.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

MANIFESTS = [
    ROOT / "libluna" / "Cargo.toml",
    ROOT / "luna-i18n" / "Cargo.toml",
    ROOT / "luna-region" / "Cargo.toml",
]

# Allowed internal dependencies (crate -> crates it may depend on).
ALLOWED: dict[str, set[str]] = {
    "libluna-core": set(),
    "libluna-i18n": set(),
    "luna-text": set(),
    "libluna-render": {"libluna-core", "luna-text"},
    "libluna-platform": {"libluna-core", "libluna-render"},
    "libluna-services": {"libluna-core"},
    "libluna-widgets": {"libluna-core", "libluna-render"},
    "libluna-plugins": {"libluna-core", "libluna-render", "libluna-widgets"},
    "libluna": {"libluna-core", "libluna-render", "libluna-platform", "libluna-widgets"},
    "luna-i18n": {"libluna-i18n"},
    "luna-region": {"libluna-core", "luna-i18n"},
}

# Every crate whose dependencies are checked.
KNOWN = set(ALLOWED)


def metadata(manifest: Path) -> dict:
    output = subprocess.run(
        [
            "cargo",
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
            str(manifest),
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(output.stdout)


def main() -> int:
    errors: list[str] = []
    checked = 0
    for manifest in MANIFESTS:
        data = metadata(manifest)
        for package in data.get("packages", []):
            name = package["name"]
            if name not in KNOWN:
                continue
            checked += 1
            allowed = ALLOWED[name]
            for dep in package.get("dependencies", []):
                dep_name = dep["name"]
                # Only internal architecture crates are constrained here.
                if dep_name not in KNOWN:
                    continue
                if dep_name not in allowed:
                    errors.append(
                        f"{name} ({manifest.relative_to(ROOT)}) depends on forbidden crate '{dep_name}'"
                    )

    if errors:
        print("Dependency architecture violations:", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print(f"Dependency guard OK ({checked} crates checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
