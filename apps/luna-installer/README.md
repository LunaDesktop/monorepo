# Luna Installer (`luna-installer`)

Installer wizard for the Luna system from a live image, built exclusively on libLuna.
It walks through Calamares-style steps and delegates disk work to a backend
launched via `pkexec`.

```sh
cargo run
cargo test
cargo run --bin installer-render -- --step disk --dark /tmp/installer.png
```

## Steps

1. **Welcome** — installation overview and a warning about live mode.
2. **Language & keyboard** — languages **from the system** (not just Luna) with Luna
   translation coverage in percent, searchable XKB layout popup, variants and model.
3. **Region & timezone** — zone detected automatically, searchable `zone.tab`
   popup; the language suggests the zone.
4. **Network** — connection status, Wi-Fi list and connecting via `nmcli` (checked in the
   background) (password via `stdin`, not `argv`), rescanning.
5. **Requirements** — architecture, live image, UEFI/BIOS, Secure Boot, RAM,
   power, network, backend, disks and required tools. Errors block proceeding.
6. **Disk & partitioning** — disk + three modes:
   - **automatic** (new partition table, whole disk),
   - **install alongside** (largest unallocated area, min. 20 GiB),
   - **manual** (select root/EFI/swap, no resizing).
   Plus **ext4/Btrfs/XFS**, swap (automatic — 2/4/8 GiB based on RAM and free
   space, or fixed 0/2/4/8 GiB or a partition), **LUKS2**,
   GRUB or no bootloader, and **system update during installation**.
7. **Desktop & packages** — desktop environment (**keep live image**, **minimal**
   without a desktop, **Luna Desktop**, **Xfce** or **PaganDE**, each with its
   extra DE packages) and optional package groups (**Office**, **Internet**,
   **Multimedia**, **Utilities**, **Development**; gaming is not offered yet).
   The NVIDIA GPU is detected automatically from PCI/sysfs; when a card is
   present and the proprietary driver is missing, the installer selects it by
   default and installs `nvidia-kernel`, `nvidia`, `nvidia-vaapi-driver` and
   `vulkan-tools`.
8. **Account** — user details, password, hostname, autologin and root mode
   (locked / user password / separate root password).
9. **Summary** — full plan, warnings and mandatory confirmation
   "Erase disk and install Luna".
10. **Progress** — percentage, backend log, hiding details, saving the log.
11. **Done** — reboot, shut down, retry after an error and save the log.

## Security

- The UI does not format disks itself: it creates a plan and launches
  `luna-install-backend` (or the path from `LUNA_INSTALL_BACKEND`).
- Passwords (user, root, LUKS) go to the backend on separate **stdin** lines;
  they never appear in `argv`, `ps` or the log.
- Disks with a running system/live medium and smaller than 8 GiB are
  blocked. The "alongside" mode requires 20 GiB of unallocated space.
- Without confirmation in the summary, the backend is not launched.
- The backend additionally checks that the disk is not a partition and is not mounted.

## Backend

Contract:

```sh
luna-install-backend --mode erase|free|manual --disk /dev/nvme0n1 \
    --filesystem btrfs --swap 4 --encrypt yes --bootloader grub \
    --update yes --firmware uefi --hostname luna-pc --username luna \
    --full-name "Luna Tester" --locale pl_PL.UTF-8 --timezone Europe/Warsaw \
    --keyboard-layout pl --keyboard-variant "" --keyboard-model pc105 \
    --autologin no --root-mode locked \
    --desktop keep|luna|xfce|pagande|none --packages pkg1,pkg2,... \
    [--root-partition /dev/... --efi-partition /dev/... --swap-partition /dev/...]
# stdin: user password, root password (custom), LUKS password
```

The reference backend (`data/luna-install-backend`, installed to
`/usr/libexec/luna/`) supports:

- GPT + ESP/bios_grub or reusing an existing ESP,
- `ext4`, `Btrfs` (`@`/`@home`/`@swap` subvolumes, zstd compression) and `XFS`,
- LUKS2 + `/etc/crypttab`,
- a swapfile (on Btrfs always inside `@swap` mounted at `/swap`, so snapshots of
  `@` work and `pag` does not skip them) or the selected swap partition,
- installation of the chosen desktop environment and extra package groups via
  `pag` (with fallbacks for `pacman`, `apt-get`, `dnf`, `emerge`),
- `rsync` of the live system, fstab with UUIDs, locale, timezone, keyboard,
- an account in the `sudo/wheel/video/render/input/audio/...` groups,
- autologin in `greetd` or LightDM (if the configuration exists), using the
  session command matching the selected desktop environment,
- update in chroot — the same managers as the Store:
  `pacman -Syu`, `pag upgrade -y`, `apt-get update && apt-get -y upgrade`,
  `dnf -y upgrade`, `emerge -uDN @world`,
- GRUB UEFI/BIOS and initramfs refresh.

It requires, among others, `rsync`, `blkid`, `sgdisk`/`parted`, `mkfs.*`, `cryptsetup`
(for LUKS), `grub-install`. A distribution may provide its own backend with the
same contract.

## Preview without Wayland

```sh
for step in welcome language region network requirements disk account summary progress done; do
  cargo run --bin installer-render -- --step "$step" "/tmp/installer-$step.png"
done
cargo run --bin installer-render -- --step done --error --dark /tmp/installer-error.png
```

## Screenshots

![Luna Installer welcome](../../docs/images/installer-welcome.png)

![Language selection](../../docs/images/installer-language.png)

![Disk selection](../../docs/images/installer-disk.png)

![Installation summary](../../docs/images/installer-summary.png)

![Installation progress](../../docs/images/installer-progress.png)

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
