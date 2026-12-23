# Luna Files (`luna-files`)

The first "big" app in the Luna universe: a file manager built **exclusively on
libLuna** (`libluna-platform` + `libluna-widgets`), without GTK, running on the
Selene compositor.

Available binaries:

| Binary | Description |
|---|---|
| `luna-files` | the base app name (window "Files") |
| `gaminedes` | alias — the same app, with a different window name and App ID |

![Open with… window](../../docs/images/luna-files-open-with.png)

## What already works

**Navigation and view**
- breadcrumb with clickable segments, `Ctrl+L` — edit path, `Backspace` — up,
  `Alt+←/→` — history, mouse Back/Forward buttons;
- **list with columns** (Name / Size / Type / Modified) and clickable sort
  headers (the arrow shows the direction), **grid** of tiles with file type icons;
- sorting (name/size/date/type, ascending/descending), hiding files (`Ctrl+H`),
  live filter (`Ctrl+F`), sidebar toggle `F9`;
- tabs (`Ctrl+T`, `Ctrl+W`, `Tab`), split view (`F3`), file preview
  (`Space` or menu → "Preview": text/code, PNG and **JPEG**; metadata for everything else);
- **tiles with truncated names** (ellipsis, without overlapping neighboring tiles)
  and an **info tooltip** after hovering for a moment (name, type, size, date, path);
- **dragging files** with the mouse: dropping onto a folder (including the other panel),
  a sidebar place, a mounted medium or the Trash moves the selection — including a
  **multi-selection grabbed by any of its selected items** (a plain click on an
  already-selected item keeps the group so it can be dragged; releasing without
  movement narrows the selection to that one item); `Ctrl` while dragging copies,
  and the target is highlighted (Trash in red);
- **dragging outside the window** (Wayland DnD): when the drag leaves the window, files
  go to the compositor as `text/uri-list` + `text/plain` (`file://…`), so they can
  be dropped into a browser (upload field), another file manager, an editor
  or a mail client. The recipient decides whether to copy or move;
- **accepting files from other apps**: dropping into the Files window
  (from a browser, another manager, an archive) copies them into the folder under
  the cursor, a sidebar place, the Trash or — when there is no folder under the cursor —
  the current directory of the panel. The target is highlighted during the drag,
  and the `move`/`copy` action is chosen by the compositor (drag modifiers);
- multi-selection: `Ctrl+click`, `Shift+click` (range), `Shift+↑/↓`, `Ctrl+A`;
  the status bar shows the count **and total size** of the selection;
- context menu (right button) and main menu (☰) — all labels through i18n.

**Files**
- copy/cut/paste (`Ctrl+C/X/V`) with a **conflict dialog**
  (Replace / Skip / Rename / Replace all);
- moving to trash compliant with the **XDG Trash Spec** (`Delete`) and permanent deletion
  (`Shift+Delete`), **restoring from trash** to the original path and emptying
  the trash with confirmation;
- rename (`F2`), new folder (`Ctrl+N`), refresh (`F5`/`Ctrl+R`),
  opening files with the default app (`xdg-open`), terminal in the directory (`F4`);
- **"Open with…"** (file context menu) — a list of apps from `.desktop`
  entries, icons, a MIME type hint and a marker for the default app;
  double-clicking an unknown type (or when there is no default app) opens this window on its own,
  and the choice is remembered via `xdg-mime default` in `mimeapps.list`
  (the "Always use for this file type" toggle is on by default
  for recognized MIME types — it can be turned off to open the file just once);
- **Properties** show the directory size computed recursively in the background
  (number of files and subdirectories), without blocking the UI.

**Archives**
- packing the selection into a **ZIP** (context menu → "Compress to ZIP"),
  with a unique name (`Paczka.zip`, `Paczka (2).zip`), in the background with progress and cancellation;
- extracting **ZIP / TAR / TAR.GZ / TAR.XZ / TAR.BZ2 / 7z / RAR** —
  "Extract here" and "Extract to folder" (a subdirectory named after the archive);
- uses `bsdtar`/`tar`/`zip`/`7z`/`unrar` (libarchive), so we don't pull in
  heavy libraries, and RAR works despite the closed format.

**Settings and information**
- **Settings** window (`Ctrl+,` or ☰ menu) with a `PreferencesDialog` +
  `PreferencesGroup` layout: **Appearance** (theme), **View** (list/grid + zoom
  slider), **Files** (hidden files and folders, interface language) — theme,
  view and language are chosen from libLuna dropdown menus (`Menu`/popover);
- **Ctrl+mouse wheel** over the list or grid smoothly changes the size of tiles,
  rows and icons (80–200%, saved in `files.conf`); the slider in Settings does
  the same, and the shortcut shows the current percentage;
- choices are persistent (`$XDG_CONFIG_HOME/luna/files.conf`), and changing the language works
  immediately (including in the sidebar and menus);
- **About** — name, version, license.

**Devices**
- sidebar: XDG places (from `~/.config/user-dirs.dirs`), trash, **removable media
  even before mounting** (e.g. a freshly plugged-in flash drive — `lsblk`, UDisks2)
  and mounted disks with free space (`statvfs`);
- **Virtual disks**: mounted FUSE and remote filesystems (rclone, sshfs, GVFS/Nextcloud,
  gocryptfs, SMB/NFS/WebDAV) appear in a separate sidebar section and work
  like a regular disk (copying, moving, screenshots with preview). The app has no
  built-in cloud client and generates no background network traffic — it does not query
  `statvfs` on virtual mounts; unmounting goes through `fusermount3`/`fusermount`.
- clicking an unmounted medium mounts it via UDisks2 (`udisksctl` → D-Bus,
  the password is asked for by `luna-polkit`), and the context menu offers "Mount"/"Unmount";
- for removable media (USB/SD) the context menu adds **"Format as…"**:
  FAT32, exFAT, ext4, Btrfs or NTFS — with a modal confirmation, automatic
  unmounting, formatting via `pkexec`/polkit (`mkfs.*`) and remounting
  after success. Removability detection works from `lsblk` and has a
  fallback to `/sys/class/block/.../removable`; internal, system
  and virtual disks (FUSE/SMB/NFS) do not get this option;
- the list refreshes every 2 s (and after a mount action), so plugging in USB appears
  "by itself", without moving the mouse.

**Background operations**
- a task queue in a separate thread (`ops.rs`): progress in the status bar with **speed
  and estimated time**, cancellation (`✕` or `Escape`), a summary result in a notification;
  the UI never blocks on a large copy.

## Architecture

| File | Role |
|---|---|
| `model.rs` | directory entries, sorting, filtering, sizes and dates (tests without UI) |
| `list.rs` | list with columns, sort headers, row virtualization |
| `open_with.rs` | `.desktop` entry scanner, MIME (`xdg-mime`), `Exec=` expansion, app chooser window |
| `trash.rs` | XDG trash: `files/` + `info/*.trashinfo`, name collisions, `EXDEV` |
| `places.rs` | XDG places, mounts (`/proc/self/mountinfo`), `statvfs`, UDisks2 |
| `ops.rs` | multithreaded queue for copy/move/delete/rename/pack/unpack |
| `archive.rs` | format detection, command plans for `zip`/`tar`/`bsdtar`/`7z`, cancellation |
| `prefs.rs` | persistent preferences (`language`, `view`, `show_hidden`) in XDG |
| `app.rs` | app state, history, tabs, notifications, frame loop |
| `ui.rs` | layout, drawing, mouse/keyboard handling, menus |

## Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | enter a path |
| `Ctrl+F` | search in the directory |
| `Ctrl+T` / `Ctrl+W` | new tab / close tab |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | copy / cut / paste |
| `Ctrl+A` | select all |
| `Ctrl+H` | hide/show hidden files |
| `F9` | show/hide sidebar |
| `Ctrl+N` | new folder |
| `Ctrl+,` | Settings |
| `F2` / `F3` / `F4` / `F5` | rename / two panels / terminal / refresh |
| `Space` | preview |
| `Delete` / `Shift+Delete` | move to trash / delete permanently |
| `Escape` | close preview/menu, clear selection |

## Next steps

- MTP/PTP (phones) via GVFS/libmtp, LUKS and mounting system partitions;
- image and video thumbnails, PDF preview, columns (Miller), bulk rename;
- direct UDisks2 signals (`InterfacesAdded/Removed`) instead of polling;
- system clipboard for "Copy path" (requires a clipboard API in `libluna-platform`).

## Screenshots

![Luna Files](../../docs/images/luna-files.png)

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
