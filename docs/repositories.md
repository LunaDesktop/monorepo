# Separate repositories and package updates

This repository is a **meta-repository**: each package has its own `Cargo.toml`
with a `[workspace]` table and its own `Cargo.lock`. Thanks to this, it can be opened,
built, tested and released independently of the rest of the environment.

| Directory | Workspace | Depends on | Role |
| --- | --- | --- | --- |
| `libluna/` | `libluna` | — | GUI toolkit (facade + `libluna-core/-render/-platform/-widgets/-i18n`) |
| `luna/` | `luna` | libluna | shell: panel, launcher, OSD, keyring/polkit |
| `selene/` | `selene` | libluna | Wayland compositor |
| `luna-greeter/` | `luna-greeter` | libluna | login screen for greetd |
| `apps/luna-demo/` | `luna-demo` | libluna | demo / widget gallery |
| `apps/luna-files/` | `luna-files` | libluna | file manager |
| `apps/luna-media/` | `luna-media` | libluna | video player and media browser |
| `apps/luna-editor/` | `luna-editor` | libluna | code editor with externally installed plugins |
| `apps/luna-eq/` | `luna-eq` | — (LADSPA plugin) | graphic equalizer for PipeWire |
| `apps/luna-settings/` | `luna-settings` | libluna, luna | settings center |
| `apps/luna-clock/` | `luna-clock` | libluna | time: clock, timer, stopwatch and calendar |
| `apps/luna-calculator/` | `luna-calculator` | libluna | standard and scientific calculator |
| `apps/luna-store/` | `luna-store` | libluna | store and updates (pacman/pag/apt/dnf/emerge/Flatpak) |
| `apps/luna-installer/` | `luna-installer` | libluna | system installer from a live image (pkexec backend) |
| `apps/luna-iso/` | `luna-iso` | libluna | custom distribution / live ISO builder with luna-installer |
| `apps/luna-terminal/` | `luna-terminal` | libluna | terminal |

`de/` is not a Cargo package — it is the shared **session integration** (launcher,
`.desktop` entries, XDG portals, sample greetd).

## Daily work in the meta-repo

```bash
./scripts/workspaces.sh build      # wszystkie pakiety
./scripts/workspaces.sh check      # szybka weryfikacja typów
./scripts/workspaces.sh test       # testy jednostkowe/integracyjne (bez doctestów)
./scripts/workspaces.sh test-doc   # doctesty (wymaga rustdoc w PATH)
./scripts/workspaces.sh lock       # odśwież Cargo.lock po zmianie wersji

./install.sh                          # TUI: wybór komponentów, build + instalacja + konfiguracja
./install.sh --user --components files,editor  # aplikacje do ~/.local
./scripts/install.sh --components selene,luna,terminal  # zaawansowane CLI
./scripts/install.sh --only terminal  # nadal działa: tylko terminal
./scripts/deps.sh --check --components selene,luna --build  # sprawdź zależności systemowe
```

`make` equivalents: `make build`, `make check`, `make test`,
`make test-doc`, `make lock`, `make install`, `make install-terminal`.

`test` skips doctests because not every toolchain has `rustdoc`. If the system `make`
does not start due to a missing `libguile-3.0.so.1`, use `./scripts/workspaces.sh`
or install `guile` (`sudo pag install guile`).

`make` sets a shared `CARGO_TARGET_DIR=target/`, so `scripts/install.sh`
finds binaries from all packages. A direct `cargo build` in a package directory
creates its own `target/` — that is fine.

## Splitting a package into its own repository

First **commit everything** — `git subtree` and `git archive` only see
committed files (this also applies to generated `Cargo.lock` files).

### Option A: `git subtree` (mirror from the meta-repo)

```bash
# np. libLuna
git subtree split -P libluna -b split/libluna
git remote add libluna git@github.com:TWOJ_USER/libLuna.git
git push libluna split/libluna:main

# np. terminal
git subtree split -P apps/luna-terminal -b split/luna-terminal
git remote add terminal git@github.com:TWOJ_USER/luna-terminal.git
git push terminal split/luna-terminal:main
```

After splitting, the package directory is the root of the new repo and already has
`[workspace]`, so `cargo build` works. **However, `path` dependencies on other packages must
be rewritten to `git`** (or registry versions), because outside the meta-repo those directories
do not exist.

Example for `selene/Cargo.toml` after splitting:

```toml
[dependencies]
libluna-core = { git = "https://github.com/TWOJ_USER/libLuna.git", tag = "v0.0.1" }
libluna-render = { git = "https://github.com/TWOJ_USER/libLuna.git", tag = "v0.0.1" }
libluna-i18n = { git = "https://github.com/TWOJ_USER/libLuna.git", tag = "v0.0.1" }
libluna-platform = { git = "https://github.com/TWOJ_USER/libLuna.git", tag = "v0.0.1" }
libluna-widgets = { git = "https://github.com/TWOJ_USER/libLuna.git", tag = "v0.0.1" }
```

The same applies to applications; `apps/luna-settings` additionally:

```toml
luna = { git = "https://github.com/TWOJ_USER/luna.git", tag = "v0.0.1" }
```

### Option B: `git filter-repo` (one-time split with history)

```bash
git clone <meta-repo> libLuna
cd libLuna
git filter-repo --subdirectory-filter libluna
```

In both options, remove the now-unnecessary monorepo comments from the manifest
and set `repository = "https://github.com/TWOJ_USER/<repo>"`.

## Updating a single package

Example: a new terminal release.

1. Change code only in `apps/luna-terminal/`.
2. Bump `version` in `apps/luna-terminal/Cargo.toml` (e.g. `0.0.2`).
3. `cd apps/luna-terminal && cargo test --locked`
4. Commit and tag: `git tag luna-terminal-v0.0.2`
5. Push the mirror: `git subtree push --prefix=apps/luna-terminal <remote> main`
   (or build the OS package from that directory).

The rest of the environment needs no changes or rebuilds. Likewise:

```bash
make install-terminal
sudo ./scripts/install.sh --prefix /usr --only terminal
```

## CI and releases with GitHub Actions

- `ci.yml` — dependency guard, script syntax, installer dry-run, systemd unit
  verification and workspace tests in parallel groups.
- `release.yml` — on a `v*` tag (or manually) builds `--release`, assembles the default
  desktop set via `scripts/install.sh --destdir` and publishes
  `luna-desktop-<version>-linux-x86_64.tar.gz` + `.sha256` in a GitHub Release.

## Release order

Because the packages depend on each other, when changing the libLuna API keep this order:

1. `libluna/` (tag `vX.Y.Z`),
2. `luna/`, `selene/`, `luna-greeter/` (may update the libLuna tag),
3. `apps/*` (including `luna-settings`, which also depends on `luna`).

Updating an application itself (e.g. the terminal) does not require a new libLuna version
if you do not change the toolkit API.

## Versioning and `Cargo.lock`

- Versions in `Cargo.toml` are explicit (not inherited from the meta-repo), so every
  package can be released independently.
- `path` dependencies also carry `version = "0.5.1"` — Cargo enforces compatibility.
- **Commit `Cargo.lock`** in every workspace (they are binaries/applications;
  reproducible builds matter more than the "library" convention).
- After bumping `version` in any package, run `./scripts/workspaces.sh lock`.
  Cargo also requires `path` dependencies to have a **matching version requirement** (e.g. after
  `libluna` 0.5.1 all `libluna-*` should have `version = "0.5.1"`).
- If package versions start to diverge, update `version` in the `path`
  dependencies (e.g. `libluna-core = { path = "...", version = "0.5.1" }`).

## OS packages (PaganOS)

`packaging/paganos/` still builds from a single tarball of the whole meta-repo, but each
recipe enters the appropriate workspace (`apps/luna-demo`, `selene/`, ...).
For full package independence, you can build a separate tarball from a split repo (Option A/B)
and point the recipe's `source:` at it.
