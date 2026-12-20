# PaganOS recipes for libLuna and Selene

**English** — `PAGBUILD.yaml` recipes for the **PaganOS** build system (`pagbuild`/`pag`),
packaging **libLuna** (the GUI toolkit) and **Selene** (the Wayland compositor). They follow
the conventions of the central `recipes` repo (`https://git.paganlinux.eu/recipes.git`):
a local source tarball, `cargo build --release --locked`, files installed into `${PKGDIR}`.

## Contents

| File | Role |
| --- | --- |
| `de/libluna/PAGBUILD.yaml` | the `libluna` package — translations and sample themes (no demo — that is a separate, optional `luna-demo` package for developers) |
| `de/selene/PAGBUILD.yaml` | the `selene` package — the compositor binary, session script and Wayland session entry |
| `de/selene/luna-session` | the session launcher (sets `XDG_*` and `SELENE_BACKEND`) |
| `de/selene/selene.desktop` | the entry in `/usr/share/wayland-sessions` |
| `de/luna-settings/PAGBUILD.yaml` | the `luna-settings` package — settings center (appearance, login screen, network, sound, input), icons and translations |
| `de/luna-shell/PAGBUILD.yaml` | the `luna-shell` package — shell, lock screen, keyring, polkit agent, sound equalizer, account helper |
| `de/luna-greeter/PAGBUILD.yaml` | the `luna-greeter` package — login screen (greetd frontend), greeter session script and default wallpaper |
| `de/luna-desktop/PAGBUILD.yaml` | the **metapackage** `luna-desktop` — compositor, shell, Settings and system services in a single installation |
| `de/xdg-desktop-portal-luna/PAGBUILD.yaml` | the `xdg-desktop-portal-luna` package — native portals backend (FileChooser + Settings) on libLuna, without GTK/GNOME |
| `de/luna-package/PAGBUILD.yaml` | the `luna-package` package — CLI + GUI (`luna-package-gui`) for running packages (deb, rpm, Arch, AppImage, pag, exe/msi via Wine) with `bubblewrap` sandboxing |
| `make-tarball.sh` | generates the tarball and assembles a ready `out/` directory with completed sha256 checksums |

Both packages build from **the same** tarball, but each from **its own workspace**
(`libluna/`, `selene/`) — thanks to this they can be released and updated
independently. The directory in the tarball is
`luna-${pkgver}/`, hence `cd luna-${pkgver}` in the `build:` phases.

## How to make a recipe release

```sh
# 1) Record the state you want to package (recipes take `git archive HEAD`).
git add -A && git commit -m "release: 0.0.1"

# 2) Generate the tarball + fill in sha256 (creates packaging/paganos/out/).
packaging/paganos/make-tarball.sh

# 3) Copy to the central recipes repo and build.
cp -r packaging/paganos/out/de/libluna  <recipes>/de/libluna
cp -r packaging/paganos/out/de/selene   <recipes>/de/selene
pagbuild <recipes>/de/libluna/PAGBUILD.yaml
pagbuild <recipes>/de/selene/PAGBUILD.yaml
```

The templates in `de/*/PAGBUILD.yaml` have tokens (`__TARBALL_SHA256__` etc.) and do **not**
contain checksums — the script fills them in only, because they depend on the specific commit/tag.

## Dependencies

- **runtime:** `libxkbcommon` (linked dynamically — confirmed by `ldd`) and `dejavu-ttf`
  (the toolkit loads `DejaVuSans.ttf` from `/usr/share/fonts`; if `adwaita-fonts` is present, it uses it
  first).
- **build:** `rustc` (provides `cargo`). Crates are fetched by `cargo`; no `-sys` crates requiring
  `pkg-config` (wayland-client builds with a pure-core backend — no `libwayland.so`).

## Notes

- `Selene` is a Wayland compositor; the session entry starts on DRM/KMS (`SELENE_BACKEND=drm`).
  When another session holds the DRM master, Selene **safely** falls back to nested output.
- `XDG_RUNTIME_DIR` comes from the session manager; when it is missing (e.g. `pam_systemd` did not create
  a session), `luna-session` and Selene itself choose a fallback directory (`/run/user/<uid>`, then a
  private `0700` under `$TMPDIR`).
- Input in DRM mode (evdev) is the next step — until it exists, the session is "preview".
- `selene` does not declare a dependency on the `libluna` package because it links the toolkit statically
  (Rust) — the dependency is not needed at runtime.

## The `luna-desktop` metapackage

`de/luna-desktop/PAGBUILD.yaml` does not build sources — it ties together what must be in the system
for the **beta** to be installable with one command (`pag install luna-desktop`).
Dependencies are divided into two groups:

1. **Luna packages:** `libluna`, `selene`, `luna-shell`, `luna-settings`, `luna-files`,
   `luna-terminal`, `luna-greeter`.
2. **System services** (the interface only uses them — we do not write our own daemons):
   `networkmanager` + `wpa_supplicant` (network and VPN), `bluez` (Bluetooth),
   `polkit` (authorization for profile, printing and color changes; the `luna-polkit` agent),
   `pipewire` + `wireplumber` (sound), `upower` (battery),
   `power-profiles-daemon` (power profiles), `cups` (printers),
   `colord` (ICC color profiles), `xdg-utils` (default applications: `xdg-mime`),
   `xdg-desktop-portal`
   (future notification/file portals), `libxkbcommon` and `dejavu-ttf`.

The network layer in Settings (`luna::network`) does not link any NetworkManager
library — it talks to it over D-Bus. That is why installing the `luna-settings` package
alongside `networkmanager` is enough, and the metapackage does not need to compile anything.

The `luna-shell`, `luna-settings`, `luna-greeter` and `selene` recipes are already in the repo; once
`luna-files` and `luna-terminal` join them, the metapackage will resolve entirely.
Until then it can be treated as a **dependency checklist** for the beta.

The `luna-shell` recipe (`de/luna-shell/PAGBUILD.yaml`) also installs helpers
from the `luna/` workspace: **`bin/luna-accounts`** (accounts and passwords from Settings) and
**`bin/luna-eq`** + **`lib/luna/libluna-eq.so`** (sound equalizer). Without them,
Settings shows a missing-helper message — that is why `luna-accounts`
must be in the same package as `luna-shell` (the metapackage depends on both).
The file pattern is in `scripts/install.sh` (component `luna`).

> Note: the recipes' `pkgver` (`0.1.0`) corresponds to the version in `libluna/Cargo.toml`,
> because `make-tarball.sh` takes the tarball name from it (`luna-${pkgver}.tar.gz`).
