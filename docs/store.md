# Luna Store — store and updates

`luna-store` is the software store of the Luna environment, built on **libLuna**
(no GTK/Qt). It shows applications from native package managers and Flatpak and
lets you install, remove and update them — while the list of sources comes from
a **configuration file**, not from code.

![Luna Store — featured](images/luna-store-preview.png)

![Luna Store — search results](images/luna-store-search.png)

![Luna Store — updates](images/luna-store-updates.png)

![Luna Store — details panel](images/luna-store-details.png)

![Luna Store — background operation status](images/luna-store-status.png)

![Luna Store — ☰ menu](images/luna-store-menu.png)

![Luna Store — list view](images/luna-store-list.png)

The headerbar is built like in **Luna Files**: sidebar toggle (`Ctrl+B`),
**Back/Forward** (`Alt+←`/`Alt+→`, mouse buttons work too), a full-width search
field, a **grid/list** toggle and the ☰ menu (navigation, refresh `Ctrl+R`, open
`repositories.conf`, version info).

Cards and rows have tile icons for the source, two-line descriptions and state
pills (**Available** / **Installed** / **Update**). The page header uses large
typography with a tile icon, and the details panel puts the description and
metadata in a separate section. The **Status** page consists of groups in
libLuna settings style (`PreferencesGroup`): current operation, sources, recent
operations and the log.

## Launching on a specific package

The launcher context menu (**Uninstall**) starts the Store with a package
argument:

```sh
luna-store --package org.gnome.Nautilus   # albo -p / --package=<id>
luna-store --search firefox               # albo -s / --search=<fraza>
```

The Store waits until the catalogs load, matches the `.desktop` name to the
package id (including the last segment after the dot, e.g. `nautilus`), opens
the details panel and — if the package is missing — shows search with the
message “Package not found”.

## What's inside

| Layer | File | Role |
| --- | --- | --- |
| model | `apps/luna-store/src/model.rs` | package, source, version comparison |
| configuration | `config.rs` | `repositories.conf` parser + backend detection |
| backends | `backends.rs` | pacman, pag, apt, dnf, emerge, Flatpak, `custom` |
| cache | `cache.rs` | TSV catalogs in `$XDG_CACHE_HOME/luna/store` |
| background work | `worker.rs` | threads + `mpsc` channels, no UI blocking |
| state / UI | `app.rs`, `ui.rs` | data merging, cards, search, details panel |

## Repository file

Lookup order:

1. `$LUNA_STORE_CONFIG`
2. `~/.config/luna/store/repositories.conf`
3. `/etc/luna/store/repositories.conf`
4. `$XDG_DATA_HOME/luna/store/repositories.conf` (`~/.local/share/...`)
5. `/usr/share/luna/store/repositories.conf` (or a directory from `$XDG_DATA_DIRS`)
6. configuration embedded in the binary

If none of these files exists, the store writes a default `repositories.conf` to
`~/.config/luna/store/` so it can be edited right away.

The format is intentionally simple (INI/TOML-like):

```ini
[store]
refresh_minutes = 60      # co ile minut sprawdzać aktualizacje w tle
metadata_refresh_hours = 24  # co ile daemon może odświeżyć indeksy repo (0 = wyłączone)
privilege = auto             # auto | pkexec | sudo | none
featured = firefox, gimp, vlc, steam

[repository.pagan]
name = PaganOS
backend = pag
enabled = auto            # auto | yes | no

[repository.flathub]
name = Flathub
backend = flatpak
remote = flathub
# installation = user     # domyślnie system dla instalacji z remote
enabled = auto
```

`enabled = auto` enables a source only when the backend program is in `PATH`
(or a `probe` exists). A single file therefore works on Arch, PaganOS, Debian,
Fedora and Gentoo — without manual switching.

These are defined by default:

| Backend | Program | Catalog | Installation |
| --- | --- | --- | --- |
| `pacman` | `pacman` | `pacman -Sl` | `pkexec pacman -S` |
| `pag` | `pag` | JSON in `/var/cache/pag/repos` | `pkexec pag install` |
| `apt` | `apt-get` | `apt-cache search .` | `pkexec apt-get install` |
| `dnf` | `dnf` | `dnf list --available` | `pkexec dnf install` |
| `emerge` | `emerge` | `md5-cache` in `/var/db/repos` | `pkexec emerge` |
| `flatpak` | `flatpak` | `flatpak remote-ls` | `flatpak install` (polkit) |

Updates: `pacman -Qu`, `apt list --upgradable`, `dnf list --upgrades`,
`emerge -puDN @world`, comparison of `pag` JSON files,
`flatpak remote-ls --updates`.

“Refresh” re-reads the **local** indexes (and the Flatpak cache). Refreshing
system repository metadata is often a root operation — it is done by
`apt-get update` (added before `apt-get upgrade`), `pacman -Syu`/`pag update`,
`dnf upgrade` and `flatpak update`. For Gentoo it is worth running `emerge --sync`
periodically.

The update daemon (`luna-store-update`, see below) can additionally refresh the
indexes once every `metadata_refresh_hours` without asking for a password — only
when `pkexec` is available, the polkit rule `49-luna-store.rules` exists and the
user belongs to the `wheel`/`sudo` group. It then uses exactly: `pag sync`,
`apt-get update`, `pacman -Sy`, `dnf makecache` or `emerge --sync`.

## Custom package manager (any distribution)

Just `backend = custom` and the commands. Catalog data is in TSV:

```ini
[repository.void]
name = Void Linux
backend = custom
probe = xbps-query
enabled = auto
catalog_cmd = sh -c 'xbps-query -l | awk ...'
installed_cmd = sh -c 'xbps-query -l | awk ...'
updates_cmd = sh -c 'xbps-install -un | awk ...'
install_cmd = pkexec xbps-install -y {package}
remove_cmd = pkexec xbps-remove -y {package}
update_all_cmd = pkexec xbps-install -Su
```

Output format:

- `catalog_cmd`: `id<TAB>name<TAB>version<TAB>description`
- `installed_cmd`: `id<TAB>version`
- `updates_cmd`: `id<TAB>new_version`

The `{package}` and `{remote}` placeholders are substituted without a shell. If
a command needs a shell, use `sh -c '…'` explicitly — the configuration file is
trusted.

## Selecting and installing multiple packages

- The ✓ button in the headerbar enables **selection mode**: clicking a card
  (outside the action button) selects or deselects it instead of opening the
  details. `Ctrl+A` selects everything visible, `Esc` leaves the mode.
- A bar appears at the bottom with the number of selected packages, an
  **“Install all (N)”** button and “Deselect all”. Packages that are already
  installed without an update are skipped, and selected updates are updated.
- The whole batch runs **in a single thread, one after another** (package
  managers lock their own database), with one password in the authorization
  window. When it finishes, the list and buttons are unlocked and selection mode
  closes itself.
- A wrong password returns to the form for the whole batch; a failure of a
  single package does not block the others.

## Background updates and the “Status” page

- **Update all** first asks for confirmation (“N packages will be updated…”),
  and only then starts the manager via `pkexec` — polkit shows the password
  window.
- If `pkexec` has no setuid bit (this happens in system images; with
  `privilege = auto`) the Store **does not exit with code 127**, but asks for
  the password in its own window and passes it to `sudo -S` via `stdin` (never
  via `argv` or the log). A wrong password returns to the form with a message,
  without closing the window. An explicit `privilege = pkexec` is not silently
  replaced — the error goes to the log on the “Status” page.
- The Store periodically — every `refresh_minutes` minutes (60 by default) —
  checks for updates in the background: it queries the status of every active
  source, and refreshes the catalogs only when the cache is older than that
  interval. Sync is skipped during installation/update and while the password
  window is open. A manual refresh (headerbar button) resets the counter.

### systemd daemon (`luna-store-update`)

When the Store is closed, `luna-store-update` takes care of new updates — a
lightweight windowless binary installed together with the `store` component. It
runs as a **systemd user timer** (`luna-store-update.timer` + one-shot
`luna-store-update.service`): the first check ~2 minutes after login, then every
hour (`OnUnitActiveSec=60min`, random delay up to 5 min). `luna-session` runs
`systemctl --user enable --now luna-store-update.timer` at login; you can also
start it manually:

```bash
systemctl --user start luna-store-update.service   # jedno sprawdzenie teraz
systemctl --user list-timers luna-store-update.timer
journalctl --user -u luna-store-update.service
luna-store-update --no-notify --json             # diagnostyka bez powiadomienia
```

What a single run does:

1. optionally refreshes repository metadata (`metadata_refresh_hours`),
2. refreshes catalogs in the cache if they are empty or older than
   `refresh_minutes`,
3. queries `status` (installed + updates) of every active source,
4. saves the results to `$XDG_CACHE_HOME/luna/store/updates-state.json`,
5. when the number of updates has grown since the last notification — sends a
   system notification “Updates available” (`org.freedesktop.Notifications`).

The Store and the daemon share `notified-updates` in the cache, so the same
notification does not appear twice (once from the daemon, once from the open
Store). The notification has the hints `luna-page=updates` and
`desktop-entry=eu.luna.Store.desktop`; clicking it launches
`luna-store --updates` (or activates an existing Store window). The open Store
checks the modification time of `updates-state.json` every 5 seconds and
immediately adds fresh updates to the list and to the sidebar counter — without
waiting for slow package manager responses.
- After install/remove/update the Store sends a **system notification**
  (`org.freedesktop.Notifications`, hint `desktop-entry = eu.luna.Store.desktop`).
  An error is a persistent notification. When new updates appear, one
  notification arrives per increase in their count (without repeating on refresh
  or after restarting the Store — the counter is saved in the cache). Clicking
  the notification opens the Store, and if a window already exists — activates
  it (no second instance).
- Every install/update/remove is streamed to a shared log
  `$XDG_CACHE_HOME/luna/store/operations.log`, so progress is visible **live**,
  and `pkexec`/the package manager finishes the work even after the store window
  is closed (the process is not tied to the UI thread).
- The **Status** page (sidebar, ☰ menu): the current operation with a time
  counter, source state (package counts, errors), history of recent operations
  and the tail of the log. After restarting the store, the log and history
  remain.
- For PaganOS, “update all” uses `pag upgrade -y` (not `pag update`, which only
  refreshes the indexes).

## Speed and smoothness

- **Cache**: catalogs are saved as TSV and loaded at startup, so the first frame
  does not wait for `apt-cache` or Flatpak.
- **Threads**: the catalog, install state and every operation go to a separate
  thread; the UI refreshes every ~80 ms while something is in progress.
- **Virtualization**: only visible cards are drawn, so 100,000 packages do not
  slow down scrolling.
- **In-memory filtering**: search uses a single normalized string
  (`id + name + description`), without re-querying the managers.
- **Search is global**: the headerbar field searches **all** sources, also when
  you are on the “Featured” page (previously the filter worked only within the
  current page). Results are titled “Search results”, and matches in the
  name/ID rank higher than those in the description. `Enter` hides the edit,
  `Esc` clears the field, and clicking outside the field removes focus; changing
  the page clears the query. The `/` shortcut (and `Ctrl+F`) puts focus in the
  search box right away.
- **Lazy descriptions**: pacman/dnf fetch the description of the selected
  package only after opening the details.
- **Details panel**: clicking a card (outside the button) slides out a
  BottomSheet with the source icon, id, description, version and actions. The
  panel and notification animation is stepped in `App::tick` (previously the
  panel was “open” but invisible, because the animation stayed at zero).

## Security

- Package names are validated (no spaces, `;`, `|`, leading `-`).
- Commands are built as `argv` (`Command::new`), not through a shell.
- System operations **always require authorization**: `privilege = auto` uses
  `pkexec` (the password window is drawn by Luna's polkit agent, `luna-polkit`),
  and `pkexec` is also looked up in `/usr/sbin`, `/sbin` and `/usr/local/sbin` —
  not only in the `PATH` inherited from the session. `pkexec` is chosen **only
  when it is setuid root**; otherwise (message “pkexec must be setuid root”,
  code 127) the Store asks for a password and uses `sudo -S`. When no working
  tool is available, it shows a clear error instead of silently running the
  manager without privileges. System Flatpak invokes polkit itself; a user
  installation (`installation = user`) does not require a password.
- Removing a package requires confirmation in the details panel.

## Installation

Without root (simplest, works right away in the user session):

```bash
./scripts/install.sh --user --only store
~/.local/bin/luna-store
```

The installer places `~/.local/bin/luna-store`, `~/.local/bin/luna-store-update`
(the update-checking daemon), the `~/.local/share/applications/eu.luna.Store.desktop`
entry, the default `~/.local/share/luna/store/repositories.conf` and the
systemd --user units `luna-store-update.service` and `luna-store-update.timer`
(`~/.local/share/systemd/user/`). With `--user` it tries to enable the timer
right away; with a system installation `luna-session` does it at login
(`systemctl --user enable --now luna-store-update.timer`). The Store will also
appear in Luna's launcher.

System-wide:

```bash
sudo ./scripts/install.sh --prefix /usr --only store
# jednostki trafiają do /usr/lib/systemd/user/; timer włącza luna-session
sudo ./scripts/deps.sh --components store --build   # zależności (m.in. dbus)
```

Or via `make`:

```bash
make install-store-user     # ~/.local
make install-store          # /usr/local (wymaga uprawnień)
```

## Running and tests

```bash
cargo run --manifest-path apps/luna-store/Cargo.toml
cargo test --manifest-path apps/luna-store/Cargo.toml

# zrzut ekranu bez kompozytora (PNG):
cargo run --manifest-path apps/luna-store/Cargo.toml --bin store-render -- --dark /tmp/store.png
cargo run --manifest-path apps/luna-store/Cargo.toml --bin store-render -- --list /tmp/store-list.png
```
