# Luna Greeter — login manager

`luna-greeter` is the Luna login screen built on libLuna. It does not implement
PAM and does not start sessions on its own — it is a **frontend for greetd**. The
entire privileged part (PAM, logind, session start) stays in the `greetd` daemon,
and the greeter runs as the regular `greeter` user.

> **Protocol:** greetd does not use D-Bus. It exposes a simple protocol over a
> Unix socket (`GREETD_SOCK`, usually `/run/greetd-ipc`): a 4-byte payload length
> (native endian) + UTF-8 JSON. The `org.freedesktop.DisplayManager` interface on
> D-Bus applies to LightDM/SDDM and similar; Luna chose greetd because it is
> smaller and needs no privileges in the UI layer.

![Luna Greeter](images/greeter.png)

```
greetd (root) ── Unix socket /run/greetd-ipc ── luna-greeter (greeter)
     │
     └── start_session → luna-session → selene + luna-shell
```

## What's inside

| Element | Description |
| --- | --- |
| `luna-greeter/src/greetd.rs` | greetd protocol (frames: 4-byte length + JSON), worker thread, handling of `auth_message` |
| `luna-greeter/src/sessions.rs` | Wayland/X11 session discovery from `wayland-sessions/` and `xsessions/` (XDG) |
| `luna-greeter/src/users.rs` | list of local accounts from `/etc/passwd` (UID 1000–69999, real shell) |
| `luna-greeter/src/avatars.rs` | profile pictures from AccountsService + fallback to initials |
| `luna-greeter/src/state.rs` | remembered last account and session (safe state file) |
| `luna-greeter/src/app.rs` | UI: login card, account and session selection, password, keyboard/mouse, clock |
| `luna-greeter/src/bin/config.rs` | `luna-greeter-config` — safe write of `/etc/luna/greeter.conf` (via `pkexec`) |
| `de/session/luna-greeter-session` | starts Selene (the greeter compositor) and `luna-greeter` |
| `de/greetd/config.toml.example` | example greetd configuration |
| `de/greetd/pam.d-greetd.example` | example `/etc/pam.d/greetd` with USB key login (`luna-usb-pam`) |

The greeter handles the full standard greetd dialog:

- `create_session` → `auth_message` (`visible` / `secret` / `info` / `error`) →
  `post_auth_message_response` → `success` → `start_session`,
- `auth_error` clears the password and allows another attempt; the greeter immediately
sends `cancel_session` to greetd, because greetd keeps a failed session in the
"configuring" state and without cancellation it would reject **all** subsequent logins
with "a session is already being configured" (until greetd is restarted).
A new greeter connection also starts with `cancel_session`, so an orphaned session
after a greeter restart does not block login.
- a missing socket shows a "no connection" state with the option to reconnect,
- local accounts are only a hint — any name can be typed (LDAP/SSSD),
- if the password is entered before the first `Enter`, the greeter sends it automatically
  when PAM asks for the secret — a **single** `Enter` is enough.

## Accounts and sessions — data from the system

The greeter **does not use mocks** in production mode:

- **Accounts** come from the local `/etc/passwd` (UID 1000–69999, real shell,
  sane home directory). An account can also be typed manually — LDAP/SSSD works then.
  The name and initials in the avatar come from the GECOS field, e.g. `Patryk Szkudlarek`.
- **Sessions** are discovered from `wayland-sessions/` and `xsessions/` in the system
  `XDG_DATA_DIRS` directories (usually `/usr/local/share` and `/usr/share`). We deliberately
  do not read the `greeter` user's `XDG_DATA_HOME` — that is a writable directory, so it could
  be used to inject a custom session command. The greeter shows only sessions whose
  `Exec`/`TryExec` can be run, and sends
  the selected command to greetd + `XDG_SESSION_TYPE=wayland|x11` and
  `XDG_SESSION_DESKTOP`/`XDG_CURRENT_DESKTOP` from `DesktopNames`.
- By default the Luna session is selected if it is installed; next to it you see
  GNOME, KDE, sway, labwc, etc., if they have their own `.desktop` files.

![Session selection in Luna Greeter](images/greeter-sessions.png)

The session can be changed before login with the "Session" button (a menu with the Wayland/X11 type).
An account is selected from the "Other accounts" list or typed manually in the username field.

## Remembering the account and session

After successful authentication the greeter saves the last account and session to the state file
(`$XDG_STATE_HOME/luna/greeter.conf`, or when missing — `$HOME/.local/state/luna/greeter.conf`
or `/var/lib/greetd/luna/greeter.conf`). The file has mode `0600` and is written atomically.

On startup the values are treated only as a **hint**:
- the username must pass login validation,
- the session identifier must point to one of the sessions discovered in the system,
- **the session command is never taken from the state file** — always from the system
  `.desktop` files.

## Avatars from the system

The greeter reads the profile picture from AccountsService:

1. `Icon=` from `/var/lib/AccountsService/users/<login>` (if it points to an existing file),
2. fallback: `/var/lib/AccountsService/icons/<login>`.

PNG, JPEG, WebP and GIF are supported (max 8 MiB; an image up to 4096 px is
scaled down to 512 px); the picture is cropped to a circle. When the file is missing,
the greeter has no permissions, or decoding fails, the initials from GECOS remain.
The greeter does not read users' home directories itself, and picture changes are detected
via file metadata (without restarting the login screen).

## Login screen appearance

The screen uses standard libLuna widgets (`Avatar`, `PasswordEntry`, `Button`,
`Menu`) and theme tokens, so it looks consistent with Settings and the shell.
The layout is deliberately minimal — only two elements float over the wallpaper:

- **top bar** — on the left the moon icon and the name `luna-greeter`, on the right
  the date with the clock and three buttons: power, settings and network;
- **narrow card** — a round avatar, the account name as the heading, just the password field
  (with a padlock icon and reveal), a full-width **Sign In** button
  and the footer: `System options` · `Session` · `Power off`.

By default the greeter shows only the password field — the account is known from the last
login or from the first account in the system. The **Other accounts** link expands the username
field and the grid of available accounts; selecting an account collapses this mode back.

![Luna Greeter — light theme](images/greeter.png)

The same screen in the dark theme:

![Luna Greeter — dark theme](images/greeter-dark.png)

### System options

The **System options** button (in the card footer or the gear icon in the top bar)
opens a second screen with system actions: power off, restart, recovery mode,
a console on `tty2` and Luna Settings. The actions are invoked through `loginctl` /
`systemctl` with the privileges of the `greeter` account — if logind/Polkit refuses,
an error message appears below the action list and the greeter stays on the login
screen. `Escape` or **Back** returns to the login card.

![System options](images/greeter-system.png)

The wallpaper, theme (light/dark/auto), accent and clock visibility are set in
**Settings → Login Screen**. Settings write the system file:

```ini
# /etc/luna/greeter.conf
# Wygenerowane przez Ustawienia Luny. Ścieżka tapety musi być absolutna.
theme=dark
accent=blue
show_clock=true
wallpaper=/usr/share/wallpapers/paganlinux/paganlinux-wallpaper.png
```

- The greeter runs as the `greeter` account, so it **does not read** configuration from the
  logging-in user's home directory. The system file has mode `0644`.
- Writing requires root: Settings call `pkexec luna-greeter-config write`
  (the authorization window is shown by the polkit agent, `luna-polkit` in Luna). The helper
  parses **only known keys** and executes no commands.
- The wallpaper must be a **PNG** file (max 32 MiB). If the file is not readable by the
  `greeter` account (e.g. it is in a home directory with mode 0700), the helper copies
  it to `/var/lib/luna/wallpapers/` and stores the copy's path.
- Without a wallpaper in `greeter.conf` the greeter uses the default Luna artwork
  (`/usr/share/wallpapers/luna/luna-desktop.png`) installed by the
  `luna-greeter` package. Only when that is missing too does the background become a
  gradient/accent glow.
- `LUNA_GREETER_CONFIG` points to a different file (`--preview` mode and tests); then writing
  goes directly, without `pkexec`.

Changes take effect from the next greeter start (on logout/restart of
`greetd`). The current state can be inspected with `luna-greeter --list`.

## Installation

1. Install greetd and Luna with the greeter:

   ```bash
   sudo pacman -S greetd        # albo apt/dnf install greetd
   ./install.sh --system --components selene,luna,greeter
   # albo niżej poziomowo: sudo ./scripts/install.sh --prefix /usr --components selene,luna,greeter
   ```

   The main installer (`./install.sh`) in system mode creates the `greeter` account
   itself, adds it to the `video,render,input` groups, writes
   `/etc/greetd/config.toml` (if the file does not exist yet) and enables the `greetd`
   service when no other login manager is enabled. Steps 2 and 3 can then be
   skipped.

2. (Manual) Create the greeter account and give it access to devices (Selene DRM mode):

   ```bash
   sudo useradd --system --home /var/lib/greetd --create-home \
        --shell /usr/sbin/nologin greeter
   sudo usermod -aG video,render,input greeter
   ```

3. (Manual) Copy the greetd configuration:

   ```bash
   sudo install -D -m 644 /usr/share/luna/greetd/config.toml.example /etc/greetd/config.toml
   ```

   (in the source tree the same file is `de/greetd/config.toml.example`)

4. Make sure PAM has a `greetd` service (the distribution package usually provides it;
   `pam_unix` and `pam_systemd` are needed):

   ```bash
   cat /etc/pam.d/greetd
   ```

   **USB key login (optional):** the system installer installs the helpers
   `/usr/local/lib/luna/luna-usb-pam` and `luna-usb-key` (owned by
   root). To make a USB key created in Settings → Users also unlock the
   greetd login screen, add at the **beginning** of the `auth` stack in
   `/etc/pam.d/greetd`:

   ```text
   auth sufficient pam_exec.so quiet /usr/local/lib/luna/luna-usb-pam
   ```

   A full example is in `/usr/local/share/luna/greetd/pam.d-greetd.example`
   (`de/greetd/pam.d-greetd.example` in the source tree). When the key is absent or
   does not match, `pam_exec` returns an error and PAM falls through to the regular
   `pam_unix.so` (the password works unchanged). The helper accepts **only** the
   `LUNA-USB-KEY-3` format (older V1/V2 are rejected), reads the current user's
   registry `~/.config/luna/usb-keys.conf` (`PAM_USER`) through NSS
   and rejects a file/directory whose owner or permissions do not match. The
   installation key is in `/var/lib/luna` (root, `0600`). Full description of the format, migration
   and threat model: [`usb-auth.md`](usb-auth.md).
   Changes to `/etc/pam.d/greetd` take effect from the next login attempt.

5. Disable the other login manager and enable greetd:

   ```bash
   sudo systemctl disable --now lightdm   # nazwa zależna od dystrybucji
   sudo systemctl enable --now greetd
   ```

6. After a reboot you will see the Luna login screen. The "Luna" session is started
   by `luna-session` (Selene + `luna-shell`).

## Preview without logging in

On a regular desktop you can view the UI without taking over the screen:

```bash
luna-greeter --preview
# albo
LUNA_GREETER_PREVIEW=1 luna-greeter
```

In preview mode the greeter is an ordinary `xdg-shell` window, not a locking
surface, and it does not connect to greetd. Accounts and sessions are still read from the system
(`/etc/passwd`, `wayland-sessions/`, `xsessions/`) — this is not demo data.

## Diagnostics: what the greeter sees in the system

Without starting Wayland and without root privileges you can check which accounts
and sessions will be shown:

```bash
luna-greeter --list
```

Example from a system with Luna, Hyprland, labwc and Xfce:

```
Sesje:
  Luna                     Wayland /usr/local/bin/luna-session
  Hyprland                 Wayland /usr/bin/start-hyprland
  labwc                    Wayland /usr/sbin/labwc
  Sesja Xfce (Wayland)     Wayland /usr/sbin/startxfce4 --wayland
  Sesja Xfce               X11     /usr/sbin/startxfce4
Konta:
  patryks              Patryk Szkudlarek
Ekran logowania:
  konfiguracja: /etc/luna/greeter.conf
  tapeta:      /usr/share/wallpapers/paganlinux/paganlinux-wallpaper.png
  motyw:       dark (akcent: blue, zegar: tak)
```

## Environment variables

| Variable | Meaning |
| --- | --- |
| `GREETD_SOCK` | path to the greetd socket (greetd sets it automatically) |
| `LUNA_GREETER_SESSION` | an additional "Luna (custom)" session or a fallback when the system has no session files |
| `LUNA_GREETER_PREVIEW=1` | preview mode (ordinary window, no login) |
| `LUNA_GREETER_CONFIG` | a different appearance configuration file (default `/etc/luna/greeter.conf`) |
| `LUNA_SYSTEM_DARK=1` | forces the dark theme variant |
| `SELENE_BACKEND` / `SELENE_INPUT` | passed to Selene by the greeter script |

## Requirements and limitations

- The **greeter compositor** must support `wlr-layer-shell` (Selene has it
  built in). Alternatively the greeter can be run under `sway`/`labwc`.
  It is worth checking layer support before choosing a different kiosk compositor.
- In DRM mode the `greeter` user needs the `video`/`render` groups (DRM)
  and `input` (evdev). Without them Selene reports missing access.
- System actions (power off, restart, recovery mode, console) are performed
  as `greeter` through `loginctl`/`systemctl`. They therefore require a logind/Polkit rule
  that allows those operations from the greeter session; without it the UI shows a failure
  message instead of performing the action.
- The account list comes from the local `/etc/passwd`. LDAP/SSSD accounts still work:
  just type the username manually.
- The password is never logged or saved. After it is sent to greetd the field is
  cleared.
- The state file (`greeter.conf`) contains only the account name and session identifier; it is
  validated and cannot point to an arbitrary command to run. Avatars are
  just images — a missing file does not block login.

## Security

- The greeter process runs as `greeter`, not root; greetd starts PAM and the session.
- `Escape` does not close the greeter (`AppConfig::escape_to_exit(false)`) — the system cannot
  accidentally be left without a login screen.
- The greetd socket is passed through `GREETD_SOCK`; the greeter does not look for
  arbitrary sockets in the temporary directory.
- All PAM messages are displayed in the UI, but `secret` responses are not
  saved anywhere.
