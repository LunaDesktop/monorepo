# libLuna

**English** — A lightweight, pure-Rust GUI toolkit: a from-scratch alternative to **GTK4 + libadwaita**, built for the **Luna** desktop.

![Settings — light](docs/images/settings-light.png)

## Demo

Luna desktop on Selene — panel, desktop icons and the application launcher with live
search and quick actions (English UI, real nested session):

![Luna desktop and launcher](docs/images/demo-desktop-launcher.gif)

Luna Terminal with the `pag` package manager (English UI):

![Luna Terminal — pag](docs/images/demo-terminal-pag.gif)

Luna Settings — appearance, themes, accents and system pages (English UI):

![Luna Settings](docs/images/demo-settings.gif)

> Status: **M0 working** — foundation, drawing, Wayland window, plus **multilingual support
> and appearance switching** (light/dark/auto mode, accent colors, control metrics).
> Repository: <https://github.com/LunaDesktop/libLuna>.

## Why libLuna exists

libLuna exists because building a desktop the way we want it — small, fast, memory-safe and
coherent — is awkward with the options that already exist.

- **GTK4 + libadwaita is capable but heavy.** It drags in the GObject/glib runtime, a large C
dependency tree and manual reference counting. For a lightweight desktop that is more
machinery than the job needs.
- **The alternatives are no better fit.** Qt bindings are enormous; most Rust-native toolkits
(egui, iced, …) are render- or immediate-mode oriented and do not model desktop-shell chrome —
client-side-decorated header bars, sidebars, path bars, tabs, popovers — the way libadwaita does.
- **We want one stack, in pure Rust.** No GObject, no glib, no GTK: just Rust, a scene graph and
a CPU/Wayland backend, with predictable performance and a small binary.
- **We want the looks to be swappable.** Appearance is defined by design tokens — colors *and*
control geometry — so a theme (or a future installed style file) can reshape the UI without
touching widget code.
- **We are building a desktop, not just a widget demo.** libLuna is the UI foundation for the
**Luna** environment (Wayland compositor **Selene**), recreating the GTK4/libadwaita *look and
idioms* without the GTK/Qt bloat.

In short: libLuna is a deliberately small toolkit that gives Luna a fast, memory-safe, cohesive
UI layer it fully controls — written in the language we already build the rest of the system in.

## Naming

Following GTK / GNOME / Mutter (and Qt / KDE / KWin), we separate three layers:

| Layer | GNOME equivalent | KDE equivalent | Our name |
|---|---|---|---|
| Toolkit (library) | GTK | Qt | **libLuna** |
| Environment / shell | GNOME | KDE Plasma | **Luna** |
| Wayland compositor | Mutter | KWin | **Selene** |

This repository is **libLuna** (the toolkit). The **Luna** environment (shell, panels, applications)
and the **Selene** compositor are built on top of it.

## Design decisions

- **Language: pure Rust** — no GObject/glib and no GTK/Qt. Hence the lightweight nature and
  memory safety; integration with the shell happens through standard Wayland (`xdg-shell`,
  and `wlr-layer-shell` for panels).
- **Drawing: our own stack** — scene graph + CPU backend (tiny-skia) and optional GPU backend (EGL/GLES2); text via `luna-text` (harfrust) + FreeType/fontdue. No Cairo/Pango.
- **Multilingual support: our own, without gettext** — the key is the English string, so a missing
  translation gracefully degrades to English. **Each language is a separate file**
  `i18n/<code>.lang`; built in: **pl, en, de**, and more can be added at runtime without
  recompilation (directories `~/.config/luna/i18n`, `~/.local/share/luna/i18n`, `/usr/share/luna/i18n`).
- **Target compositor: Selene** (Wayland) — as a regular `xdg-shell`/`wlr-layer-shell` client.

## Repository structure

This is a **meta-repository**: each package is a separate Cargo workspace (its own
`Cargo.lock`), so it can be released and updated independently (GitHub / OS package).

```
luna/                        # meta-repository (dev + integration)
  libluna/                   # TOOLKIT — [workspace], separate package/repo
    crates/
      libluna/               # facade: single entry point (core + render + platform + widgets) + prelude
      libluna-core/          # geometry, color, scale, events, theme (primitives/theme/system)
      libluna-i18n/          # pure, instance-based i18n engine (Language, Locale, Catalog, Translations, I18n)
      libluna-render/        # scene graph + CPU/GPU backend (FreeType/fontdue, EGL/GLES2)
      libluna-services/      # system services: accounts, os, printers, trusted (outside the UI facade)
      libluna-platform/      # Wayland: xdg-shell (CSD), wl_shm, input, event loop, theme in Frame
      libluna-widgets/       # widgets: ViewSwitcher, NavList, Menu, Button, Switch, Slider, DropDown, HeaderBar, TabBar/TabView, BottomSheet, Pager, PathBar, SearchEntry, ItemView, ScrollView, Stepper, CheckButton, RadioGroup, Card, ActionRow
    templates/minimal-app/   # starter app template
    tools/libluna-new.sh     # scaffolder: generates a ready-to-use app project
  luna-i18n/                 # Luna policy + LunaI18n and compatibility shim (locale.conf, catalogs, tr/set_locale)
  luna-region/               # Luna region and calendar (DateFormat, month/day names)
  luna/                      # SHELL — [workspace]: panel, launcher, OSD, notifications, keyring/polkit, luna-plugin CLI
  selene/                    # COMPOSITOR — [workspace]: Wayland on Smithay 0.7 (DRM/KMS+GBM+EGL, winit)
  luna-greeter/              # LOGIN — [workspace]: login screen (greetd frontend)
  apps/                      # APPLICATIONS — each a separate [workspace]
    luna-demo/               # widget documentation (live examples, code, HeaderBar variants)
    luna-files/              # Luna Files file manager
    luna-media/              # image and video viewer (ffmpeg)
    luna-editor/             # text and code editor with syntax highlighting
    luna-clock/              # time: clock, timer, stopwatch, time zones and private calendar
    luna-calculator/         # standard and scientific calculator
    luna-settings/          # environment and system settings center
    luna-store/              # store: pacman/pag/apt/dnf/emerge/Flatpak + updates
    luna-welcome/            # welcome, what's new and shortcut to installer (live ISO)
    luna-installer/          # system installation wizard from a live image
    luna-iso/                # custom distribution / live ISO builder with installer
    luna-terminal/           # terminal: PTY + VT100/xterm, monospace font, ANSI colors
  plugins/                   # sample Lua plugins (weather widget)
  plugins-site/              # verified plugin registry (luna.paganlinux.eu, Python stdlib)
  de/                        # session integration (shared across packages)
    README.md                # description of the environment, Selene and naming
    greetd/                  # sample greetd configuration for Luna
    session/                 # session launcher, .desktop entries, XDG portals
  docs/                      # architecture, roadmap, screenshots
  web/luna.paganlinux.eu/    # project site + developer documentation (PL)
  examples/                  # sample themes and translations
  packaging/                 # PaganOS recipes
  install.sh                 # main installer: TUI, component selection, build + install + configure
  scripts/install.sh         # advanced installer: whole environment / selected components
  scripts/deps.sh            # system dependency check/install (pag/pacman/apt/dnf)
  Makefile                   # shared build/test/install
```

Mapping GTK/GDK/Gsk/libadwaita concepts → libLuna: [`docs/architecture.md`](docs/architecture.md).
Further work plan: [`docs/roadmap.md`](docs/roadmap.md).
Time and calendar: [`docs/clock.md`](docs/clock.md).
Calculator: [`docs/calculator.md`](docs/calculator.md).
Settings center: [`docs/settings.md`](docs/settings.md).
Software store: [`docs/store.md`](docs/store.md).
Welcome and installation: [`docs/welcome.md`](docs/welcome.md), [`docs/installer.md`](docs/installer.md).
Editor plugins and documentation for creators: [`docs/plugins.md`](docs/plugins.md).
Lua widget plugins (desktop/popup widgets), CLI and verified registry:
[`docs/plugins-lua.md`](docs/plugins-lua.md) (EN: [`docs/plugins-lua.en.md`](docs/plugins-lua.en.md)).
Icon set: [`docs/icons.md`](docs/icons.md).
Login manager: [`docs/greeter.md`](docs/greeter.md).
Separate repositories and updating individual packages: [`docs/repositories.md`](docs/repositories.md).
Games, Steam Flatpak, `uinput` permissions and XDG portal: [`docs/steam.md`](docs/steam.md).

Sample environment themes (Nord, Paper, RedLuna): [`examples/luna/themes/README.md`](examples/luna/themes/README.md).

Developer documentation: <https://luna.paganlinux.eu/docs/> — quick start,
[concepts](https://luna.paganlinux.eu/docs/concepts.html),
[77-widget library](https://luna.paganlinux.eu/docs/widgets.html),
[themes](https://luna.paganlinux.eu/docs/theming.html) and
[API index](https://luna.paganlinux.eu/docs/api.html).
English version: <https://luna.paganlinux.eu/en/docs/>.
Widget previews and the API index are generated from code: `make web-assets`; full
rustdoc: `make web-api`.

## Building and running

Stable Rust toolchain required. If you don't have one:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```bash
# no make dependency (works everywhere):
./scripts/workspaces.sh build    # all packages
./scripts/workspaces.sh test     # tests (without doctests)
./scripts/workspaces.sh check    # quick type check
./scripts/workspaces.sh test-doc # doctests (requires rustdoc in PATH)
./scripts/workspaces.sh smoke    # session smoke test (nested Selene)
./scripts/workspaces.sh lock     # refresh Cargo.lock after a version change

# or, if you have a working make:
make build
make test
make smoke      # session smoke test (nested Selene)
make check

# single package — same as in its separate repository:
cd libluna && cargo build
cd apps/luna-terminal && cargo build
```

`test` deliberately skips doctests: some toolchains (e.g. the system `rustc` on PaganOS)
don't include `rustdoc`. Run doctests with `test-doc` — preferably with a rustup toolchain that has `rustdoc` in `~/.cargo/bin`.

`smoke` runs a **full session flow** on nested Selene (panel, windows, keyboard,
clipboard between clients, lock screen) — details and requirements:
[`docs/testing.md`](docs/testing.md).

Rasterization benchmark (CPU baseline to decide on the GPU backend):

```bash
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example render_bench
```

Results, GPU criteria and API stability rules: [`docs/rendering.md`](docs/rendering.md),
[`docs/api-stability.md`](docs/api-stability.md).

If `make` doesn't start at all (`libguile-3.0.so.1: cannot open shared object file`),
it's a problem with the system `make` package, not the project: use `./scripts/workspaces.sh`
or install the dependency: `sudo pag install guile`.

Both variants use a shared `target/` (so `scripts/install.sh` sees all binaries). The shared
directory requires `.cargo/config.toml` in the root directory, so direct `cargo build`/`cargo test`
run in a package subdirectory also goes to the same `target/` (can be overridden via
`CARGO_TARGET_DIR`, e.g. `CARGO_TARGET_DIR=/tmp/t cargo build`).

The `dev` profile has `debug = "line-tables-only"` — backtraces keep line numbers,
while artifacts are much smaller and faster to save than with full debuginfo.

Widget documentation window (requires a Wayland compositor, e.g. Selene):

```bash
cargo run --manifest-path apps/luna-demo/Cargo.toml
```

This window shows only the "Widgets" page: a list of components, working examples,
ready-to-use code and "how to use" notes. The Settings demo remains only as developer
tools (`render`, `simulate`, `layout`) — it is no longer an application UI.

Preview without a compositor — render to PNG (language, theme and accent selectable):

```bash
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin render -- --lang pl docs/images/settings-light.png
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin render -- --no-sidebar --sidebar-width 340 /tmp/out.png
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin render -- --dark --accent purple --lang de docs/images/settings-de-dark.png
```

### Interactive demo without a compositor (headless)

Interaction logic is independent of Wayland (it takes events + settings), so it can be
run without a window. The "driver" passes **real events** (clicking a theme segment,
an accent dot, a navigation item, the view switcher, the `◧` icon, edge dragging) through
the same `handle_events` function and renders frames:

```bash
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin simulate            # → docs/images/demo-step-*.png + demo-montage.png
cargo test --manifest-path apps/luna-demo/Cargo.toml --test interaction       # the same interactions as assertions
```

![Interaction sequence](docs/images/demo-montage.png)

## Installing the environment on a PC (test / permanent)

Run the main installer from the repository root:

```bash
./install.sh
```

It opens a TUI (`dialog`/`whiptail`, with a plain-text fallback) where you choose the
components and the installation mode. Selected components are built in release mode as
**your user** (never as root), then installed system-wide through `sudo` (`/usr/local` by
default) or per-user into `~/.local`. On a system install the installer also configures
what is needed for the selected components, e.g. `/etc/greetd/config.toml`, the `greeter`
account and its `video,render,input` groups when `greeter` is selected.

Components are grouped as:

- environment: `base`, `selene`, `luna`, `greeter`, `portal`, `icons`,
- applications: `settings`, `files`, `media`, `clock`, `calculator`, `tasks`, `store`,
  `welcome`, `editor`, `email`, `terminal`, `clipboard`, `package`,
- optional: `installer`, `iso`, `demo` — **off by default**. `installer` and `iso` are only
  needed for live/ISO images, and `demo` is widget documentation for developers.

**libLuna and dependencies:** libLuna is a Rust library linked statically into every binary, so
there is no separate libLuna runtime package to install. The installer places its runtime data
(translations, themes, license) and the `libluna-eq.so` LADSPA plugin, and it checks/installs the
system dependencies needed by the selected components (`libxkbcommon`, DejaVu fonts, Mesa/GBM,
libinput, libseat, systemd/udev, XWayland, xdg-desktop-portal backends, per-app tools such as
`ffmpeg`/`poppler`/`bsdtar`/`bubblewrap`, plus build dependencies: Rust, `pkg-config` and headers).
This uses `pag` on PaganOS, `pacman` on Arch, `apt-get` on Debian/Ubuntu or `dnf` on Fedora;
`--no-deps` skips it and `./scripts/deps.sh --components ...` can be run standalone. In `--user`
mode the installer only reports missing system packages.

The default selection is the environment plus the applications (no `installer`, `iso` or
`demo`). You can also pass everything on the command line:

```bash
# install without root — e.g. just files and editor in ~/.local
./install.sh --user --components files,editor

# system installation into a custom prefix
./install.sh --system --prefix /usr --components selene,luna,greeter,files

# non-interactive with defaults, or preview without changes
./install.sh --yes
./install.sh --dry-run --yes --components selene,luna,files

# removal (selected components; omit --components to remove everything)
sudo ./install.sh --uninstall --components files
```

Useful flags: `--components LIST` (comma- or space-separated, repeatable), `--only NAME`,
`--user`, `--system`, `--prefix DIR`, `--no-build`, `--no-deps`, `--install-deps`, `--dry-run`,
`--no-tui`, `--yes`, `--uninstall`, `--keep-old`, `--with-demo`, `--purge-stale`.
Run `./install.sh --help` for the full list. System dependency check/install can also be run
alone: `./scripts/deps.sh --check --components selene,luna,files --build`.

### Advanced: `scripts/install.sh`

`scripts/install.sh` is the lower-level installer used by `./install.sh`. It builds and
installs the **Luna environment** (compositor `selene`, shell `luna-shell`, session
`luna-session`, translations, themes, Wayland session entry, **session icon**, applications
and the login screen `luna-greeter`). The widget demo/gallery (`luna-demo`, `luna-gallery`,
`luna-showcase`) is a developer tool — it is **not** installed by default; `--with-demo`
enables it.

```bash
# update ONLY selected components — without rebuilding/installing the whole environment
sudo ./scripts/install.sh --prefix /usr --components selene,luna,files,editor

# a single component (old syntax, still supported)
sudo ./scripts/install.sh --prefix /usr --only terminal

# install without root — e.g. just the store in ~/.local
./scripts/install.sh --user --only store

# test install into a directory (without touching the system) — requires no privileges
./scripts/install.sh --destdir /tmp/luna-test --prefix /usr

# preview the plan without changes / build only
./scripts/install.sh --dry-run
./scripts/install.sh --build-only --components files

# check/install system dependencies for selected components
sudo ./scripts/deps.sh --components selene,luna,files --build
./scripts/deps.sh --check --components media --build

# system installation / removal
sudo ./scripts/install.sh --prefix /usr
sudo ./scripts/install.sh --prefix /usr --uninstall

# install the widget demo/gallery (developer documentation)
sudo ./scripts/install.sh --prefix /usr --with-demo
```

Components: `base`, `selene`, `luna`, `greeter`, `portal`, `icons`, `settings`, `files`,
`media`, `clock`, `calculator`, `tasks`, `store`, `welcome`, `installer`, `editor`,
`email`, `terminal`, `clipboard`, `package` and `demo` (widget documentation, on demand
only). `base` installs only shared resources (session, translations, themes, icon,
license), and `icons` installs just the pastel icon pack (`share/icons/Luna-Icons`:
PNG 16–512 px + scalable SVG).

After installation, the "Luna" session appears in the login manager (`share/wayland-sessions/selene.desktop`),
with the Luna icon (`share/icons/hicolor/.../apps/luna.svg` + PNGs in several sizes and `pixmaps/luna.png`,
rendered from `assets/branding/luna.svg`). The installer also places `luna-greeter`
and `luna-greeter-session` — the login screen for greetd (configuration and requirements:
[`docs/greeter.md`](docs/greeter.md)).
On hardware, Selene takes over the screen through DRM/KMS — you need to **log out of the current desktop**
(free DRM master) and have access to `/dev/input` (the `input` group) for input. For testing, alongside
a running session, you can run `SELENE_BACKEND=nested selene` (a window on the current desktop) and connect
`luna-shell`. If the session immediately returns to the login manager, check `XDG_RUNTIME_DIR` —
Selene and `luna-session` pick it as a fallback themselves. Details: `de/README.md`.

## CI and release artifacts

- `.github/workflows/ci.yml` runs on pushes, pull requests and manual dispatches: the
dependency-direction guard, installer/shell syntax checks, a non-interactive installer
dry-run, systemd unit verification (`luna-store-update`) and the test suite split into
parallel workspace groups (libLuna, shell/logon, Selene and the applications).
- `.github/workflows/release.yml` runs for `v*` tags (and manually via dispatcher): it builds
all workspaces in release mode, stages the default desktop set with
`scripts/install.sh --no-build --destdir ... --prefix /usr`, and publishes
`luna-desktop-<version>-linux-x86_64.tar.gz` with a matching `.sha256` file as a GitHub
Release asset (or as a workflow artifact on manual runs).

```bash
tar -xzf luna-desktop-0.5.1-linux-x86_64.tar.gz   # paths starting with usr/
sudo tar -xzf luna-desktop-0.5.1-linux-x86_64.tar.gz -C /
```

## Building your own app on libLuna

The fastest path is the **`libluna` facade** — one dependency instead of four. Three ways:

```toml
[dependencies]
libluna = { path = "../libluna/crates/libluna" }     # monorepo / neighboring directory
# libluna = { git = "https://github.com/LunaDesktop/libLuna.git" }  # from the repository
# libluna = "0.0.1"                                      # from the registry (eventually)
```

In code, the `prelude` is enough:

```rust
use libluna::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    set_locale(Locale::from_env());
    let config = AppConfig::new("My app").initial_size(800, 600);
    run(config, |frame: &mut Frame| {
        // frame.events — events; frame.scene — scene graph;
        // frame.theme  — theme;    frame.measure_text(...) — text measurement
    })
}
```

### Scaffolder (quickest)

```bash
./libluna/tools/libluna-new.sh ~/projekty/moja-apka
cd ~/projekty/moja-apka && cargo run
```

The script creates a project with the correct path to libLuna. Template: [`libluna/templates/minimal-app`](libluna/templates/minimal-app).

### Working example

```bash
cargo run --manifest-path libluna/Cargo.toml -p libluna --example minimal
```

> Note: at this stage (before M2), the application fills in the **scene graph** manually. Once
> layout and the widget tree are in place, the same `run(...)` will accept a declarative tree — application code
> will become even shorter.

## Controls in the widget documentation

- **Title bar (CSD)** — drag by the title to move the window; the `[—][□][✕]` controls
  minimize, maximize and close the window.
- **Widget list** — the search box filters by name, description, source and category;
  clicking selects a widget, and `↑/↓`, `Home/End` and `←/→` move through the list.
- **Working example** — click, drag and type in the preview. Stateful widgets
  are marked `INTERACTIVE`; the rest have a `PREVIEW`.
- **Code** — always visible; "Copy code" sends it to the system clipboard.
- **How to use** — a note about the state and `*_at` methods for the selected widget.
- **Themes** — the `Light | Dark | Auto` switcher in the list footer; the choice is saved
  to `~/.config/luna/theme.conf`. `Auto` mode reads `LUNA_SYSTEM_DARK=1`.
- **Text fields** — `Ctrl+C/X/V` works in the search box and example fields;
  `Esc` removes focus.
- **HeaderBar** — the entry in the "Windows" category shows four title bar variants
  (classic, title on the left, controls on the left, with actions) and lets you click the window controls.

## Custom look (themes)

libLuna's look is defined by **tokens**, not widget code — so "moving away from Adwaita" is mostly
swapping the token set rather than rewriting components. The look is described by three layers:

1. **Variant** — `Dark / Light / Auto` (`ThemePreference`).
2. **Accent color** (`Accent`, 9 colors).
3. **Control geometry** (`Metrics`) — widget sizes and paddings.

All tokens (spacing, radii, typography, **control metrics**, palette) live
in `Theme` in `libluna-core`. Changing the variant and accent is immediate, and the choice is saved
in `~/.config/luna/theme.conf`.

### Component metrics

Control sizes and paddings are no longer constants in widgets, but **tokens**
(`Theme::metrics`) divided into per-widget sections: `headerbar`, `button`, `switch`,
`slider`, `dropdown`, `menu`, `nav`, `segmented`, `tabs`, `sheet`, `pager`, `pathbar`, `entry`,
`itemview`, `scrollview`, `stepper`, `check`, `radio`, `card`, `row`, `toast`, `status`. Thanks to this, the look controls **geometry as well**,
not just colors — e.g. `theme.metrics.switch.width` or
`theme.metrics.headerbar.height`. Widgets read these values in `paint`/`layout`, so a
future installed style can change e.g. the title bar height or switch size
without touching code.

### Styles installed from files (like in GNOME/KDE)

The look can be chosen not only via an enum in code, but via a **style installed as a file**.
Styles are `*.theme` files in the directories (order = priority):
`~/.config/luna/themes`, `~/.local/share/luna/themes`, `/usr/share/luna/themes`.

The format is line-based (`key = value`, `#` = comment), with **dotted keys**:

```ini
__name__ = Pastel          # name in the UI
appearance = dark          # light | dark (legacy: forces a palette)
colors.card_bg = #3b4252
colors.text = #eceff4
accent = teal
radius.small = 5
metrics.button.height = 36
metrics.headerbar.height = 48
```

Settings offers three themes: **Default** (built-in), **Pastel** and **Aurora**.
Each works in **Light**, **Dark** and **Auto** mode. A theme file can define both
palettes with `[light]` / `[dark]` sections (or `light.*` / `dark.*` keys), so the
selected theme follows the Theme mode setting:

```ini
::Name - Aurora

[light]
colors:
-window_bg: #f1f7fa
-text: #1e2a32

[dark]
colors:
-window_bg: #131820
-text: #e8eef7
```

Keys cover `colors.*`, `spacing.*`, `radius.*`, `typography.*.size` and `metrics.*`
(e.g. `metrics.switch.width`) — **so a style controls not only colors but also geometry**.
Unknown keys are ignored (forward compatibility). Loading/applying is done by
`libluna_core::theme_file` (`ThemePatch`), and the selected style is saved in `theme.conf`
(`style = <name>`). Examples: `examples/luna/themes/pastel.theme`, `aurora.theme`.

The same file can also be written more readably — with a name after `::`, sections and dashes:

```ini
::Name - Aurora
accent: teal

panel:
-color-bar: red
-round: false
-float: true
-transparent: 40%
```

In the `panel` section, `color-bar`, `round`, `float`, `transparent` (transparency
percentage) and `opacity` (opacity percentage) work. Colors accept `#rrggbb[aa]`
or names (`red`, `teal`, `black`…). A full example of all keys is
`examples/luna/themes/aurora.theme`, and the plan for extending with graphics
(PNG/SVG, 9-slice, control states) is in [`THEMING-TODO.md`](THEMING-TODO.md).

Headless preview of the same window in styles:

```sh
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin render -- --theme examples/luna/themes/pastel.theme docs/images/settings-pastel.png
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin layout -- --theme examples/luna/themes/pastel.theme --out docs/images/layout-pastel.png
```

What remains to be done is the **live preview window** inside the application (a thumbnail updated
as the list scrolls). Style selection itself already works in the demo: **`☰` menu → "Style"** opens a list
("Default" + styles from files), and the choice is immediately applied and saved in `theme.conf`.
The headless preview (theme montage) is `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin styles` →
`docs/images/styles.png`. In headless demo/tests, the styles directory is set via `LUNA_THEMES_DIR`.

### What else determines the "GTK4 look"

Tokens change control colors and geometry, but whether a window "looks like GTK4" is also
determined by **window chrome**: control placement (`[—][□][✕]`), title alignment,
rounded corners, shadow. That's the `HeaderBar` widget layer (options `ControlsSide`,
`TitleAlign`, `ControlsLayout`) — so control side or title alignment can be
changed without rewriting the application. The size of the window controls themselves is already a token
(`theme.metrics.headerbar.control`).

## Adding and editing languages

Each language is **one file** `luna-i18n/i18n/<code>.lang`. Format:

```
__name__ = Français          # native language name in the UI (optional)
Appearance = Apparence       # key (English) = translation
# lines starting with # are comments
```

- Built-in files (`pl`, `en`, `de`) are compiled in via `include_str!`.
- Additional languages just need to be placed as `<code>.lang` in `~/.config/luna/i18n`,
  `~/.local/share/luna/i18n` or `/usr/share/luna/i18n` — they are **loaded at startup**
  (they override built-ins; missing keys fall back to English).
- The demo switches between all detected languages (the `g` key or clicking "Language").

A sample, complete French file is in `examples/luna/i18n/fr.lang`:

```bash
XDG_CONFIG_HOME="$PWD/examples" cargo run --manifest-path apps/luna-demo/Cargo.toml --bin render -- --lang fr /tmp/fr.png
```

## What already works (M0 + i18n/appearance)

- `libluna-core`: `Point/Size/Rect/Insets`, `Color` (sRGB, hex), `Scale`, events, theme
  tokens (`Spacing`, `Radius`, `Typography`), **control metrics** (`Metrics`) and
  **appearance settings** (`ThemePreference`, `Accent`, `ThemeSettings` with persistence
  and `light/dark` resolution), as well as **styles installed from files** (`theme_file`:
  `ThemePatch`, directory scanning `available_themes()`). Animations: `motion` (`Easing`,
  `lerp`, `Animation`) — motion math and an animated scalar, without state in widgets.
- `libluna-i18n`: pure translation engine (`Language`, full `Locale`, `Catalog`,
  `Translations`, `I18n` instance) — no global state and no system dependency;
  the application creates its own translation stack. Each Luna package embeds its own
  `i18n/{en,pl,de}.lang` catalog, and `luna-i18n` provides only common interface concepts.
- `luna-i18n`: Luna policy and `LunaI18n` (system and built-in `pl`/`en`/`de` catalogs,
  `locale.conf`, session propagation) + optional global shim (`tr`/`tr_args`/`set_locale`,
  `t!` macro) behind the `legacy-global` feature, disabled by default. Applications share their own
  `LunaI18n` with the loop via the generic
  `AppConfig::poll` (closure), so **changing the language in Settings works immediately**
  across all Luna processes, and libLuna knows nothing about translation policy.
- `luna-region`: `DateFormat` and date names; depends on `libluna-core` and `luna-i18n`, so
  `luna-i18n` doesn't pull in core types.
- `libluna-render`: scene graph (rectangles, rounded corners, borders, lines, clip, text,
  **images** `Scene::image`/`ImageData`) + CPU/GPU backends; shaping in `luna-text`, measurement
  via `TextLayout`, glyph rasterization in private `glyph.rs` (FreeType/fontdue).
- `libluna-services`: system operations (`accounts`, `os`, `printers`, `trusted`) outside
  the UI facade; depends only on `libluna-core` types/parsers.
- `libluna-platform`: `xdg-shell` window with CSD, `wl_shm` buffer, `calloop` loop, generic
  `AppConfig::poll` hook (closure `Fn() -> bool + 'static`, refresh on external application
  state change), **input
  events** (pointer, keyboard, scroll) in `Frame`, refresh on demand, theme management
  via `Frame::set_preference` / `set_accent` (save + immediate redraw).
  `Frame::close/minimize/toggle_maximize` are **real window actions** (`xdg_toplevel`),
  and `Frame::set_title` lets you change the window title without a restart (e.g. after a language change).
  **Animation frames**: the application reads `Frame::delta_time()` and calls `Frame::request_frame()`
  while the animation is running — the window then refreshes smoothly (~60 Hz), and without it only on events.
- `libluna-widgets`: **reusable widgets** in the immediate model — `ViewSwitcher`
  (segmented), `NavList` (navigation menu with sections), `Menu` (`☰` popover), `Button`
  (with variants and chevron), `Switch`, `Slider`, `DropDown` (with expansion via `Menu`),
  `HeaderBar` (title bar: title, window controls, content area), `TabBar`/`TabView`
  (tab bar and page model: select, add, close; scrollable
  with edge buttons when overflowing), `BottomSheet` (bottom modal panel
  with a "grabber", dragging and closing), `Pager` (page carousel with dots),
  `PathBar` (breadcrumbs with `›` separator, `▾` indicator and collapsing to `…`), `Entry`
  (text field: cursor, editing, **selection** and clipboard — `select_all`/`copy`/`cut`/`paste`,
  Shift+arrows/Ctrl+A, optional leading icon and clear; the same in `TextView`)
  — with `SearchEntry`
  as its search overlay (magnifier + clear), `ItemView` (files/directories in a grid or
  list, with selection and scrolling) and `ScrollView` (vertical scrolling: wheel + "thumb")
  and `Stepper`, `CheckButton` and `RadioGroup` (stepper, checkbox, single choice),
  as well as `Card` (card with header), `ActionRow` (settings row), `Toast` (overlay
  notification with an action, e.g. "Undo"), `StatusPage` (status screen: icon, title, description, action —
  used as an "empty state" for lists), `Spinner` (busy indicator — rotating arc),
  `Tooltip` (tooltip bubble) and `Banner` (info/warning/error message bar with actions)
  as well as a shared `PaintCtx`.
- `libluna-widgets` — **libadwaita-style gallery** (next set): `Avatar`, `ShortcutLabel`,
  `ToggleGroup`, `SplitButton`, `Bin`; the `Row` family (`switch`/`combo`/`expander`/`entry`/
  `password`/`spin`/`slider`/`button`/`nav`) and `PreferencesGroup`/`PreferencesPage`;
  `Dialog`, `AlertDialog`, `AboutDialog`, `ShortcutsDialog`, `PreferencesDialog`; navigation
  `NavigationView`, `NavigationSplitView`, `OverlaySplitView`, `Sidebar` (`Carousel` = alias of
  `Pager`); helpers `ToolbarView`, `WindowTitle`, `Clamp`, `WrapBox`, `BreakpointBin`,
  `ButtonContent`.
- `libluna-widgets` — **GTK4 gallery** (another set): presentation `Label`, `Separator`,
  `ProgressBar`, `LevelBar`, `Frame`, `Revealer`, `Overlay`, `AspectFrame`; buttons
  `ToggleButton`, `LinkButton`, `ColorButton`; special fields `PasswordEntry` (masking +
  "eye" preview) and `EditableLabel`; containers `CenterBox`, `Grid`, `Fixed`, `Paned`
  (draggable separator), `Stack`, `ActionBar`, `PopoverMenuBar`; and `MenuButton`,
  `SearchBar`, `Expander`, `Statusbar`, `Calendar`, `Image` (vector icons),
  `TextView` (multiline field), `Popover` (generic), `ColumnView` (table),
  `Assistant` (step wizard), `Scrollbar`/`Adjustment` (scrolling in both axes),
  `ColorChooser` (palette), `FlowBox` (wrapping grid with selection), `SpinButton` (numeric field),
  `EmojiChooser` (emoji grid), `NavigationRail` (compact navigation rail),
  `Viewport`, `WindowHandle` (window drag area);
  aliases `ScrolledWindow` = `ScrollView`,
  `StackSwitcher` = `ViewSwitcher`, `Notebook` = `TabView`, `ListBox` = `NavList`.
  **Animations built into widgets**: `Stack` transitions (slide/fade via `StackTransition`),
  smooth `Revealer`, `Toast` (slide-in + fade), `BottomSheet` (slide-out), `Pager` (animated
  snap to page) — driven from the application via `advance(dt, …)`.
- `libluna-widgets` — **consistent behavior**: `ScrollArea` (scrolling with wheel, keyboard
  and dragging the "thumb" — one type for lists in applications) and `FocusModel`
  (`Tab`/`Shift+Tab`, activation with Enter/space, focus ring with `paint_focus_ring`;
  reference usage in Luna Welcome).
- `libluna-widgets::layout`: **two-pass layout** (retained `measure`/`allocate` tree) —
  [`Node`] (`VBox`/`HBox`, `Padding`, `Expanded`, `Center`, `Spacer`, `Label`, `Fixed`),
  [`Constraints`](min/max) and [`Layout`](`desired_size`/`fit`). Leaves absorb extra space
  (`Expanded`/`Spacer`), `Label` measures with the actual font.
- `luna-demo`: `HeaderBar` as a widget (title + `[—][□][✕]` on the right + content: `◧`, `+`,
  "Options ▾", `☰`); settings cards and rows drawn with widgets (`Card`, `ActionRow`);
  **`☰` popover**, collapsible and resizable (drag) sidebar (`NavList`),
  collapsible **bottom bar**, theme/view selection (`ViewSwitcher`), `Switch`, `Slider`, `DropDown`,
  **tabs** (`TabBar` + `TabView`) and a **bottom panel** (`BottomSheet` with `Pager` carousel,
  opened from the `☰` menu → "About the app"), as well as a **Files** card (`PathBar` + `SearchEntry` +
  `ItemView` — the **View: List | Grid** switcher changes the item view mode; search
  **filters** items, and no results shows a `StatusPage` "No results" with a "Clear" action).
  Changing the **accent color** shows a `Toast` with an **"Undo"** action.
- Control sizes and paddings are **tokens** (`Theme::metrics`), so geometry is as
  "stylable" as colors — there are no longer constant types in widgets (`HeaderBar::HEIGHT`,
  `Switch::WIDTH`, `Button::HEIGHT`…).

## Layout (measure/allocate)

Rectangles can be computed manually, but `libluna-widgets::layout`
provides a **retained tree**: the application composes a [`Node`], the engine performs **measurement** (`measure`, against
`Constraints` min/max) and **placement** (`allocate`) — two-pass, like in classic
toolkits. Containers: `VBox`/`HBox` (`gap` spacing), `Padding`, `Expanded`/`Spacer` (absorb
extra space along the axis), `Center` (natural size centered). Leaves are `Fixed`, `Label`
(measured with the font) and `Spacer`; `Node::visit` lets you walk the tree with rectangles, and
`Layout::fit` returns leaf rectangles in DFS order. The **Settings Demo** already uses this engine
(cards and their rows in `ui::layout`).

A minimal example (`apps/luna-demo/src/bin/layout.rs`) builds a settings card **only**
from the tree and renders it headless:

```sh
cargo run --manifest-path apps/luna-demo/Cargo.toml --bin layout     # → docs/images/layout.png
```

## Screenshots

Light and dark theme (Luna) and a German version with a purple accent and a French version
from a runtime-loaded file:

![Settings — light](docs/images/settings-light.png)
![Settings — dark](docs/images/settings-dark.png)
![Settings — dark, DE, purple](docs/images/settings-de-dark.png)
![Settings — French from a file](docs/images/settings-fr.png)

Styles installed from files (`examples/luna/themes/pastel.theme`, `aurora.theme`) — color **and geometry**, each in light and dark mode:

![Settings — Pastel style](docs/images/settings-pastel.png)
![Settings — Aurora style](docs/images/settings-aurora.png)

Preview of several themes (headless, `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin styles`) — the same real
interface in each style:

![Style preview](docs/images/styles.png)

New widgets — `Banner`, `Spinner`, `Tooltip` (`cargo run --manifest-path apps/luna-demo/Cargo.toml --bin widgets`):

![Banner, Spinner, Tooltip](docs/images/widgets.png)

Developer gallery — **all** libLuna widgets in documentation form. A list with
search on the left, a working example on the right (clicks and keyboard),
always-visible usage code with a "Copy code" button and a "How to use" note
(`cargo run --manifest-path apps/luna-demo/Cargo.toml --bin gallery` or the "Widgets" item
in the demo; selected widget: `-- Slider /tmp/slider.png`):

![Widget gallery](docs/images/gallery.png)

Luna login screen (`luna-greeter`) — greetd frontend on a wallpaper: top bar
(date, power, settings, network), a narrow card with avatar, password field and footer
(`System options` · `Session` · `Shut down`) and a separate system actions screen
(shutdown, restart, recovery mode, console). Supports PAM via a daemon and session/compositor selection
(Wayland/X11). Wallpaper, theme and clock are changed in
**Settings → Login screen** (`/etc/luna/greeter.conf`; details:
[`docs/greeter.md`](docs/greeter.md)):

![Luna Greeter](docs/images/greeter.png)

Luna terminal (`luna-terminal`) — VT100/xterm emulator on libLuna, without GTK/VTE:
`posix_openpt` + `fork`/`exec`, scrollback, 16/256/truecolor, application cursors,
alternate mode (`vim`, `less`, `htop`), tabs, selection and clipboard
(`Ctrl+Shift+C`/`V`) and color and font settings (`Ctrl+,`).
Details: [`docs/terminal.md`](docs/terminal.md).

![Luna Terminal](docs/images/luna-terminal.png)

Calculator (`luna-calculator`) — standard and scientific mode in one window:
four operations, percentages, parentheses, trigonometry, logarithms, powers, factorial,
`π`/`e`, `DEG`/`RAD` and scientific notation. The menu in the title bar offers
**History**, **Settings** (angle unit and startup mode) and
**About Calculator**; history and result preview work locally, without network.
Details: [`docs/calculator.md`](docs/calculator.md).

![Luna Calculator — standard](docs/images/calculator-standard.png)

![Luna Calculator — history](docs/images/calculator-history.png)

![Luna Calculator — scientific](docs/images/calculator-scientific.png)

![Luna Calculator — menu](docs/images/calculator-menu.png)

![Luna Calculator — settings](docs/images/calculator-settings.png)

![Luna Calculator — about](docs/images/calculator-about.png)

Text and code editor (`luna-editor`) — a lightweight editor on libLuna's `CodeView`:
tabs in the header bar, line numbers, syntax highlighting (Rust, TOML, JSON,
Markdown, Shell, C/C++, Python, HTML/XML, CSS, JavaScript/TypeScript, PHP, YAML),
selection and clipboard, undo/redo, search (`Ctrl+F`), "Go to line" (`Ctrl+G`),
built-in file manager and project panel with file preview (`Ctrl+B`), context menu
and creating/renaming/deleting files. Settings (`Ctrl+,`)
save tab width, auto-indent and tree options in
`~/.config/luna/editor.conf`. Preserves line endings (LF/CRLF) and saves atomically.
Opening also works from Files ("Open with") and from the command line:
`luna-editor plik.rs`. Details: [`docs/editor.md`](docs/editor.md).

![Luna Editor](docs/images/luna-editor.png)

![Luna Editor — dark theme](docs/images/luna-editor-dark.png)

![Luna Editor — project panel with preview](docs/images/luna-editor-workspace.png)

Media viewer (`luna-media`) — gallery of images, RAWs, videos and PDFs,
preview with zoom, slideshow, video player with sound and PDF reader
with page navigation and text selection. PNG/JPEG/SVG images are decoded natively,
RAWs via an embedded JPEG preview or full `dcraw_emu` demosaic, other
formats and videos via `ffmpeg`; PDF pages are rendered by poppler, and audio goes to
PipeWire/PulseAudio (`pw-play`/`paplay`).
Details: [`docs/media.md`](docs/media.md).

![Luna Media](docs/images/luna-media.png)

![Luna Media — player](docs/images/luna-media-video.png)

Interaction sequence (headless `simulate`) — including the `☰` menu, bottom panel, notification (`Toast`)
card 12 and status screen ("No results") frame 14:

![Demo interactions](docs/images/demo-montage.png)

A settings card composed from the layout tree (`measure`/`allocate`):

![Layout from tree](docs/images/layout.png)

## Motivation and context

The **Luna** environment (compositor **Selene**) is meant to eventually replace GTK4/libadwaita in applications
and unify the UI layer in pure Rust. The foundation here is **libLuna**; the former KartONDE world
(shell `karton-shell`, apps `karton-settings`/`karton-files`) is migrating to libLuna.

## License

**libLuna** is available under the **Mozilla Public License 2.0** (`MPL-2.0`).
Other project components (Luna, Selene and applications) are covered by the
**GNU General Public License v3.0 or later** (`GPL-3.0-or-later`), unless
a given package states otherwise. Full MPL-2.0 text: [`LICENSE`](LICENSE);
each component also has its own `LICENSE` file
(e.g. [`libluna/LICENSE`](libluna/LICENSE), [`apps/luna-files/LICENSE`](apps/luna-files/LICENSE)).

libLuna's demo and widget documentation (`apps/luna-demo`) and the project website are
covered by MPL-2.0 along with the library. Full GPLv3 text:
<https://www.gnu.org/licenses/gpl-3.0.html>.

© 2026 Mijagi Kutasamoto / Luna Project.
