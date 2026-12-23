# Luna ISO — MVP

A simplified custom Linux distribution builder (Rust edition 2024, egui/eframe,
without GTK/Qt). Core: **system detection → PAG package selection → rootfs → ISO**
(SquashFS + GRUB BIOS/UEFI + xorriso + SHA-256).

```sh
cargo run                    # GUI (5 screens)
cargo test                   # unit + integration tests
cargo build --release
luna-iso --detect            # detected system/backend as JSON
luna-iso --build-plan plan.json [--dry-run]   # headless mode (pkexec)
```

## Screens (5)

1. **System** — detected system, PAG/repositories, tools, disks, kernels, project readiness.
2. **Packages** — all packages (installed and from repositories) with filters,
   categories, locked critical ones, dependencies, a warning when
   unchecking a dependency, and an automatic resolver.
3. **Live + Build** — Rebuild/Snapshot mode, Live configuration (including the
   **Minimal installation ISO** variant, which selects only the base system,
   installer and installer tools — desktop environment and extra packages are
   chosen later in `luna-installer`), GRUB (UEFI/BIOS), ISO output, compression,
   dry-run, start/cancel, progress, validation and log.
4. **Profiles** — TOML/YAML: save, load, duplicate, export/import.
5. **Settings** — theme, default dry-run, logging, paths.

## Modules

```
src/
  main.rs / lib.rs        CLI + GUI entry point, headless for pkexec
  app/                    GUI state, detection thread, build events
  ui/                     egui: themes, widgets, 5 pages
  core/                   errors, events, safe processes (Command without a shell)
  system/                 system detector (os-release, /proc, /sys, sessions, tools)
  packages/
    backend/pag.rs        PAG: installed.json, world, repo cache, .pag packages
    resolver/             dependencies, provides, cycles, conflicts, removal impact
    scanner/              categories + criticality propagated through dependencies
  profiles/               TOML/YAML profile + store
  rootfs/                 RootFS Builder: plan, install to rootfs, validation
  snapshot/               Snapshot: rsync + exclusions + account sanitisation
  live/                   os-release, live account, autologin, dracut, services
  bootloader/             GRUB (grub-mkimage + xorriso args)
  iso/                    SquashFS, xorriso, ISO9660 verification + SHA-256
  build/                  orchestration, event protocol, pkexec, history
  security/               paths, host protection, workspace with marker, secrets
  logging/ utils/         tracing, path validation, sizes, SHA-256
```

## PAG (real support)

- `/var/lib/pag/installed.json` (including numeric `release` and float `version`),
- `/var/lib/pag/world`, `/etc/pag/repos.conf`, `/etc/pag/trusted.json`,
- indexes `/var/cache/pag/repos/*.json`, `.pag` packages (`metadata.json` + `data.tar.xz`),
- fetching: PAG cache by SHA-256 or `curl --proto =https` + SHA-256,
  optional GPG signature (`--homedir /etc/pag/gpg`),
- extraction into the rootfs after path validation (`data.tar.xz`), writing the PAG database into the rootfs,
- `pag files` for removing files of excluded packages in Snapshot.

Honest limitations: PAG has no groups (`capabilities().groups = false`);
other package managers are not supported in the MVP.

## Security

- No shell — `std::process::Command` with separate arguments and a trusted `PATH`.
- Rootfs only in a working directory with a `.luna-iso-workspace` marker; operations on
  `/`, `/etc`, `/usr` etc. are rejected. The host is never modified.
- Real build from the GUI: `pkexec <luna-iso> --build-plan <plan.json>` (plan 0600).
  Dry-run writes nothing and works without privileges.
- Snapshot excludes `/proc`, `/sys`, `/dev`, `/run`, `/tmp`, `/home`, `/root`,
  caches, logs, mounts, secrets; accounts with UID/GID ≥ 1000 are removed, passwords locked.
- Live/installer passwords are not stored in the profile.

## Tests

`cargo test` — **68 tests** (63 unit + 5 integration): os-release parser,
system/repository detection, PAG on fixtures, resolver (dependencies, provides, cycles,
conflicts, removal impact), criticality, snapshot/exclusions/accounts, TOML/YAML
profiles, dry-run of rootfs and the whole engine on fixtures, and **actual ISO
generation** (mksquashfs + grub-mkimage UEFI/BIOS + xorriso + ISO9660 magic).

QEMU is not part of the MVP (`qemu-system-x86_64` was not available in the environment).

## Builder requirements

`xorriso`, `squashfs-tools`, `grub` (`grub-mkimage` + `i386-pc`/`x86_64-efi` modules),
`dracut`, `tar`, `curl`, `rsync` (Snapshot), `openssl` (Live password), `gpg`
(optional), `pkexec` (real build from the GUI).

## Screenshots

![Luna ISO identity](../../docs/images/iso-identity.png)

![Package selection](../../docs/images/iso-packages.png)

![Build summary](../../docs/images/iso-summary.png)

![Build progress](../../docs/images/iso-build.png)

## License

GNU GPL v3.0 or later — [`LICENSE`](LICENSE). © 2026 Luna Project.
