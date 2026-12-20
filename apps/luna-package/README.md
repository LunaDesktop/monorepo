# luna-package

A universal package launcher: runs **deb, rpm, Arch packages, AppImage, `.pag`**
and **.exe/.msi via Wine** on any Linux distribution — without installing
them in the system.

The package is unpacked into a **private rootfs** (`~/.local/share/luna-package`),
and the program starts in a [`bubblewrap`](https://github.com/containers/bubblewrap) sandbox.
This lets you download a `.deb` from Debian, a `.rpm` from Fedora, or a `.pkg.tar.zst`
from Arch and run it on PaganOS — without `dpkg`, `rpm`, `pacman`, or root.

```
luna-package install program.deb     # unpack into the registry + launcher
luna-package run program.AppImage    # run without installing
luna-package run --installed program # run from the registry
luna-package extract package.rpm -o ./root
```

## How it works

```
.deb/.rpm/.pag/.pkg.tar.zst/.AppImage file
        │
        ▼
   extraction (bsdtar / tar / ar / --appimage-extract)
        │
        ▼
 ~/.local/share/luna-package/<ID>/root   ← private rootfs of the package
        │
        ▼
   bwrap: package root = /, host system = /run/host
```

Inside the sandbox:

* the package contents are at **their original paths** (`/usr/bin/foo`,
  `/usr/share/foo/...`) — mounted as `/`,
* host libraries and tools are visible under `/run/host/usr`, `/run/host/bin`,
  and the host dynamic loader under `/lib` and `/lib64`,
* missing host files and directories from `/usr/lib`, `/usr/share` etc. (including
  `libsqlite3.so`, locales, `X11/xkb`) are symlinked under **original** paths —
  some libraries have absolute paths in `DT_NEEDED`, and `xkbcommon` looks
  rigidly for `/usr/share/X11/xkb`,
* if the host is missing some library and you have a Flatpak runtime installed
  (GNOME/freedesktop), luna-package mounts it read-only and appends it to
  `LD_LIBRARY_PATH` **after** the host directories — the host takes precedence,
  the runtime only fills gaps (e.g. `libavif.so.16`, `libenchant-2.so.2`).
  Disable with: `LUNA_PACKAGE_NO_FLATPAK_LIBS=1`,
* the network is shared (`--share-net`) unless you pass `--no-network`,
* the graphical session works through the same `XDG_RUNTIME_DIR`, `WAYLAND_DISPLAY`
  and `/tmp/.X11-unix`, so GUI applications simply start.

Nothing is installed into the host system. The registry, package rootfs and cache
can be deleted at any time.

## GUI (`luna-package-gui`)

A window on libLuna (no GTK) for managing packages:

```sh
luna-package-gui
luna-package-gui ~/Downloads/program.deb   # installer or run right away
```

**Clicking a package file** (deb, rpm, AppImage, `.pag`, Arch, `.exe`, `.msi`) opens "Packages":

* if the package is already installed (same ID or same source file)
  — it **runs** it right away,
* if not — it shows an **installer** with the name, version and format, and buttons
  **Install and run / Install only / Cancel** (Enter = install and run).

The `--user` installer also registers MIME associations (`xdg-mime default`), so a
`.deb`/`.rpm`/`.AppImage`/`.pag`/`.pkg.tar.*` file opens Packages by default.

* a list of installed packages with **Run / Info / Remove** buttons,
* **"Add package…"** opens a built-in file chooser — it shows directories and files
  in supported formats, and each file's format is **detected automatically**
  (magic + extension), with a preview "Detected: deb — name version",
* the path field detects the format as you type,
* **drag and drop** files onto the window — supported packages install immediately,
* the installer window has a **"Add to application menu"** checkbox (enabled by default),
* `.exe`/`.msi` files are recognised and run via Wine (if available),
* an AppImage with multiple programs works immediately: the GUI uses `AppRun` or `Exec=`
  from the `.desktop` file (when you need to choose another program, use the CLI with `--exec`),
* if a program fails to start, the GUI shows the first line of the error (e.g. a missing
  library), and writes the full output to `~/.cache/luna-package/gui-run.log`.
* the **"All files"** toggle also shows files of unknown format
  (e.g. to check why they were not recognised).

The GUI uses the same modules as the CLI (the shared `luna_package` library),
so both interfaces have identical extraction, registry and sandbox behaviour.

## Requirements

| Tool | Role | Required |
| --- | --- | --- |
| `bsdtar` (libarchive) | reads deb/rpm/Arch/tar without `dpkg-deb`/`rpm2cpio` | yes (or `tar` + `ar` + `xz`/`zstd`) |
| `bwrap` (bubblewrap) | sandbox | recommended; without it there is a `--no-sandbox` fallback |
| `wine` or the Flatpak `org.winehq.Wine` | running `.exe`/`.msi` | Windows only |
| FUSE | mounting AppImage in place | optional; without FUSE, `APPIMAGE_EXTRACT_AND_RUN=1` is used |

`bsdtar` is not required if the system has `tar`, `ar`, `xz`, `zstd` and `rpm2cpio`.
`luna-package` picks the first available tool set.

## Building

```sh
cd apps/luna-package
cargo build --release --locked
# binary: target/release/luna-package

cd ../luna-package-gui
cargo build --release --locked
# GUI binary: target/release/luna-package-gui
```

The workspace has **no crates.io dependencies** — JSON and argument parsing
are built in. This makes the build fully offline (`cargo build --offline`).

User-level installation:

```sh
./scripts/install.sh --user --only package
```

or system-wide (PaganOS recipe `de/luna-package/PAGBUILD.yaml`).

## Commands

### `install <file>... [--name NAME] [--force]`

Unpacks a package into the registry and creates a launcher in `~/.local/bin`:

```
~/.local/share/luna-package/<ID>/root   — unpacked package
~/.local/share/luna-package/<ID>/home   — private HOME of the application
~/.local/share/luna-package/<ID>/package.info
~/.local/bin/<nazwa>                    — script that runs `run --installed <ID>`
```

```sh
luna-package install hello_1.2_amd64.deb
luna-package install app.rpm --name moja-aplikacja
luna-package install app.pkg.tar.zst --force   # overwrite an existing entry
```

`--name` sets a custom name (launcher and ID); without it, the name and version come
from the package metadata (`control`, `.PKGINFO`, `metadata.json`) or from the file name.

By default, installation also creates **an application menu entry**
(`~/.local/share/applications/luna-package-<ID>.desktop`). You can disable it with
`--no-menu`; `remove` deletes the entry together with the package.

**An AppImage with several programs.** On installation, the canonical entry point
of the image is chosen: `AppRun`, and if it is missing — `Exec=` from the `.desktop`
file inside the AppImage. Only when that is not enough (a regular archive with multiple
binaries) do you need to specify the program: `--exec /usr/bin/foo`. A failed
installation leaves no half-written registry entry behind.

### `run <file> [options] [-- arguments]`

Runs a package without installing. The package is unpacked into
`~/.cache/luna-package/` (the cache is refreshed when the source file changes).

```sh
luna-package run program.AppImage
luna-package run hello.deb -- --wersja
luna-package run app.rpm --exec /opt/app/app
```

An AppImage is run directly (it is self-contained), without a sandbox.
For an AppImage with several programs, `--exec` unpacks the image and runs
the specified program in the sandbox, e.g. `run app.AppImage --exec usr/bin/tool`.

Options:

| Option | Meaning |
| --- | --- |
| `--installed <ID>` | run a package from the registry instead of a file |
| `--exec PATH` | specify the program in the package when the heuristic misses |
| `--no-sandbox` | without `bwrap` (the package sees the host system) |
| `--share-home` | share the real `$HOME` instead of a private one |
| `--no-network` | cut off the network |
| `--extract-and-run` | AppImage: force extraction instead of FUSE |

### `run --installed <ID> [-- arguments]`

Runs a package from the registry. This is what the launchers in `~/.local/bin` do:

```sh
luna-package run --installed hello-1.2 -- --wersja
```

### `list`

Table of installed packages: ID, name, version, format, program.

### `info <ID|name>`

Entry details: format, source, program, launcher, rootfs.

### `remove <ID|name>...`

Removes the rootfs, private HOME and launcher. The launcher is deleted **only** if
it contains the `luna-package: <ID>` marker — other people's files in `~/.local/bin` are left alone.

### `extract <file> [-o DIRECTORY]`

Only unpacks the package contents (no launcher, no running). By default it
creates `<name>-root` next to the file.

```sh
luna-package extract package.rpm -o ./root
```

## `.pag` format

A PaganOS package is a `tar.xz` with `metadata.json` and `data.tar.xz`:

```
metadata.json   {"name": "...", "version": "...", "release": 1, "description": "..."}
data.tar.xz     the actual package files
```

`luna-package` reads `metadata.json` (its own JSON parser with `\uXXXX` support),
and then unpacks `data.tar.xz`.

## Windows `.exe` / `.msi` (Wine)

PE files are detected by the `MZ` magic/`.exe` extension, and installers by `.msi`.
There is no rootfs to unpack here — luna-package creates a **private Wine prefix**:

```
~/.local/share/luna-package/<ID>/program.exe
~/.local/share/luna-package/<ID>/wineprefix/
```

```sh
luna-package run setup.exe          # run via Wine (prefix in the cache)
luna-package install app.exe        # copy + launcher + menu entry
luna-package install program.msi    # msiexec /i in a private prefix
```

Wine is detected automatically: first the native `wine`/`wine64`, then the
Flatpak `org.winehq.Wine`. When it is not available, the message states plainly what to install.

**Limitations:** this is not a `bwrap` sandbox — Wine needs broad access to the host.
Anti-cheat, kernel drivers and some DRM will not work.
Installers leave the application in the prefix's `drive_c`; for portable `.exe`
files, the launcher runs the copied file right away.

## Application menu entry

Every installation adds a `.desktop` entry by default:

```
~/.local/share/applications/luna-package-<ID>.desktop
Exec=<launcher>   X-Luna-Package-Id=<ID>
```

In the GUI there is also an **"Add to application menu"** checkbox in the installer window.
When reinstalling with `--no-menu` (or with the checkbox unchecked), the old entry
is removed. `luna-package remove <ID>` deletes the entry only if it contains
our `X-Luna-Package-Id` marker.

## Environment variables

| Variable | Default | Meaning |
| --- | --- | --- |
| `LUNA_PACKAGE_DIR` | `~/.local/share/luna-package` | registry of installed packages |
| `LUNA_PACKAGE_CACHE` | `~/.cache/luna-package` | cache for packages run ad hoc |
| `LUNA_PACKAGE_BSD_TAR` | — | path to `bsdtar` |
| `LUNA_PACKAGE_BIN` | — | path to the CLI binary used by launchers and the GUI |
| `LUNA_PACKAGE_ALLOW_ROOT` | — | allow running packages as root (disabled by default) |
| `LUNA_PACKAGE_NO_FLATPAK_LIBS` | — | do not use libraries from Flatpak runtimes to fill gaps |

## Limitations

* **This is not a full distribution rootfs.** The package sees the host libraries
  under `/run/host/...` and under their original paths (`/usr/lib`, `/usr/share`).
  A program linked against a library that is missing **both in the package and in the system**
  will not start — you then need to install the library in the system or use
  an AppImage version (AppImages usually bundle their own libraries).
* Programs requiring **system services** (systemd, system D-Bus, polkit)
  may not work in the sandbox. The user session (Wayland, X11, D-Bus, PipeWire)
  is shared.
* Filling in libraries from Flatpak runtimes helps with individual gaps,
  but **mixing** the host graphics stack (e.g. webkit) with runtime libraries
  may not be enough — in that case, use an AppImage version or install the missing
  libraries system-wide.
* AppImage runs outside the sandbox — it is self-contained and manages its own
  rootfs. When FUSE is unavailable, it is unpacked into a temporary directory.
* **RPM** is read via `bsdtar`; without it, `rpm2cpio` and `cpio` are needed.
* Do not run as root. If you really must: `LUNA_PACKAGE_ALLOW_ROOT=1`.

## Adding a new format

1. Add a variant to `Format` in `src/format.rs` and recognition in `detect_from`.
2. In `src/extract.rs`, add a branch in `extract_to` (most often `extract_raw`
   is enough, which handles everything `bsdtar` can read).
3. If the format has metadata, add a parser in `src/metadata.rs`.
4. Add unit tests for recognition and parsing (without a filesystem).

## Tests

```sh
cargo test --locked
cargo clippy --all-targets -- -D warnings
```
