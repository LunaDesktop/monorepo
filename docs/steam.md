# Games and Steam on Luna

Luna runs games natively and through **Steam Flatpak** and **Lutris**. Their
correct operation depends on two things beyond the compositor itself: permissions
for input devices and a working XDG portal (Flatpak uses it to launch games).

## 0. Deploying the system fixes

The Luna session starts `/usr/local/bin/selene` (the system one), not the version
from `~/.local/bin`, so a user-only installation is not enough. After updating
the repository, run:

```sh
sudo ./scripts/install.sh --only selene --no-build   # nowy kompozytor
sudo ./scripts/install.sh --only base   --no-build   # luna-session + i18n
sudo ./scripts/install-input-rules.sh                # /dev/uinput + pady
sudo pag install gnome-desktop-44.5                  # backend portali
```

Then **log out and log back in**. Only the new session will start the new
compositor and portal.

## 1. “Missing permissions for input devices”

Steam Flatpak checks whether it has read and write permission to `/dev/uinput`.
On a fresh system the node looks like this:

```text
crw------- 1 root root 10, 223 /dev/uinput
```

The Flatpak sandbox (`--device=all`, which Steam has by default) sees the
device, but **the host permissions still apply**, so the write fails. Steam Input
(virtual gamepad) does not work, and a warning appears at startup.

Fix — a rule in `de/udev/60-luna-input.rules`:

```sh
sudo ./scripts/install-input-rules.sh
```

The script:
- installs `/etc/udev/rules.d/60-luna-input.rules`,
- loads `uinput` and reloads the rules,
- gives `/dev/uinput` the `input` group, mode `0660` and the active session ACL (`uaccess`),
- adds access to Valve controllers (USB `28de`, `hidraw`).

After installation, check:

```sh
ls -l /dev/uinput
# crw-rw----+ 1 root input ... /dev/uinput
```

The user should also belong to the `input` group (a fallback when the logind ACL
does not work):

```sh
sudo usermod -aG input "$USER"
```

After changing the group, **log out and log back in**.

## 2. Flatpak does not start / “portal timed out”

In the session log (`~/.local/state/luna/session.log`) you may see:

```text
luna-session: xdg-desktop-portal: backend GTK niekompletny
  (libgnome-desktop-3.so.20 => not found) — pomijam portal
```

In that case `xdg-desktop-portal` does not work, and Flatpak (including Steam)
waits for `org.freedesktop.portal.Flatpak` and ends with a timeout. This is not a
Luna bug — a library required by `xdg-desktop-portal-gtk` is missing.

Fix (Pagan Linux):

```sh
sudo pag install gnome-desktop-44.5
ldd /usr/lib/xdg-desktop-portal-gtk | grep "not found"   # pusto = OK
```

Then log out and log back in — `luna-session` starts the portal by itself once
the backend is complete. Verification:

```sh
pgrep -af xdg-desktop-portal
```

On other distributions, install the package that provides
`libgnome-desktop-3.so.20` (e.g. `gnome-desktop3` / `libgnome-desktop-3-20`).

## 3. Flatpak permissions

Steam Flatpak already has `devices=all`:

```sh
flatpak info --show-permissions com.valvesoftware.Steam | grep devices
# devices=all;
```

If you use another installation without this entry:

```sh
flatpak override --user --device=input com.valvesoftware.Steam
# albo pełny dostęp do urządzeń:
flatpak override --user --device=all com.valvesoftware.Steam
```

## 4. Broken Steam update

In `~/.var/app/com.valvesoftware.Steam/.local/share/Steam/logs/console-linux.txt`
you may see:

```text
Error: Failed to unzip package (.../bins_codecs_ubuntu12.zip)
Fatal error: Failed to load steamui.so
```

This is an interrupted update download. The following helps:

```sh
flatpak update com.valvesoftware.Steam
# awaryjnie: usuń niedokończone archiwum i uruchom Steam ponownie
rm -f ~/.var/app/com.valvesoftware.Steam/.local/share/Steam/package/*.zip
```

## 5. Mouse and gamepads in games

Selene announces `zwp_relative_pointer_v1` (raw mouse movement for mouselook)
and correctly performs the buttons' “implicit grab”. Pointer locking
(`zwp_pointer_constraints_v1`) is still planned — see
[`docs/compositor.md`](compositor.md).

## Quick diagnostics

```sh
# urządzenia
ls -l /dev/uinput
flatpak info --show-permissions com.valvesoftware.Steam | grep -E "devices|filesystems"

# portal
pgrep -af xdg-desktop-portal
ldd /usr/lib/xdg-desktop-portal-gtk | grep "not found"

# Steam
flatpak run com.valvesoftware.Steam
tail -n 30 ~/.var/app/com.valvesoftware.Steam/.local/share/Steam/logs/console-linux.txt
```
