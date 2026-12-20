# Luna ISO — MVP

Uproszczony kreator własnej dystrybucji Linux (Rust edition 2024, egui/eframe,
bez GTK/Qt). Rdzeń: **detekcja systemu → wybór pakietów PAG → rootfs → ISO**
(SquashFS + GRUB BIOS/UEFI + xorriso + SHA-256).

```sh
cargo run                    # GUI (5 ekranów)
cargo test                   # testy jednostkowe + integracyjne
cargo build --release
luna-iso --detect            # wykryty system/backendu jako JSON
luna-iso --build-plan plan.json [--dry-run]   # tryb headless (pkexec)
```

## Ekrany (5)

1. **System** — wykryty system, PAG/repozytoria, narzędzia, dyski, jądra, gotowość projektu.
2. **Pakiety** — wszystkie pakiety (zainstalowane i z repozytoriów) z filtrami,
   kategoriami, krytycznymi zablokowanymi, zależnościami, ostrzeżeniem przy
   odznaczaniu zależności i automatycznym resolverem.
3. **Live + Build** — tryb Rebuild/Snapshot, konfiguracja Live, GRUB (UEFI/BIOS),
   wyjście ISO, kompresja, dry-run, start/anuluj, postęp, walidacja i log.
4. **Profile** — TOML/YAML: zapis, wczytywanie, duplikowanie, eksport/import.
5. **Ustawienia** — motyw, domyślny dry-run, logowanie, ścieżki.

## Moduły

```
src/
  main.rs / lib.rs        wejście CLI + GUI, headless dla pkexec
  app/                    stan GUI, wątek detekcji, zdarzenia budowy
  ui/                     egui: motywy, widżety, 5 stron
  core/                   błędy, zdarzenia, bezpieczne procesy (Command bez powłoki)
  system/                 detektor systemu (os-release, /proc, /sys, sesje, narzędzia)
  packages/
    backend/pag.rs        PAG: installed.json, world, repo cache, paczki .pag
    resolver/             zależności, provides, cykle, konflikty, removal impact
    scanner/              kategorie + krytyczność propagowana po zależnościach
  profiles/               profil TOML/YAML + magazyn
  rootfs/                 RootFS Builder: plan, instalacja do rootfs, walidacja
  snapshot/               Snapshot: rsync + wykluczenia + sanityzacja kont
  live/                   os-release, konto live, autologin, dracut, usługi
  bootloader/             GRUB (grub-mkimage + xorriso args)
  iso/                    SquashFS, xorriso, weryfikacja ISO9660 + SHA-256
  build/                  orkiestracja, protokół zdarzeń, pkexec, historia
  security/               ścieżki, ochrona hosta, workspace z markerem, sekrety
  logging/ utils/         tracing, walidacja ścieżek, rozmiary, SHA-256
```

## PAG (realna obsługa)

- `/var/lib/pag/installed.json` (w tym numeryczne `release` i float `version`),
- `/var/lib/pag/world`, `/etc/pag/repos.conf`, `/etc/pag/trusted.json`,
- indeksy `/var/cache/pag/repos/*.json`, paczki `.pag` (`metadata.json` + `data.tar.xz`),
- pobieranie: cache PAG po SHA-256 lub `curl --proto =https` + SHA-256,
  opcjonalny podpis GPG (`--homedir /etc/pag/gpg`),
- rozpakowanie do rootfs po walidacji ścieżek (`data.tar.xz`), zapis bazy PAG w rootfs,
- `pag files` do usuwania plików wykluczonych pakietów w Snapshot.

Uczciwe ograniczenia: PAG nie ma grup (`capabilities().groups = false`);
inne menedżery pakietów nie są obsługiwane w MVP.

## Bezpieczeństwo

- Brak powłoki — `std::process::Command` z osobnymi argumentami i zaufanym `PATH`.
- Rootfs tylko w katalogu roboczym z markerem `.luna-iso-workspace`; operacje na
  `/`, `/etc`, `/usr` itd. są odrzucane. Host nigdy nie jest modyfikowany.
- Rzeczywista budowa z GUI: `pkexec <luna-iso> --build-plan <plan.json>` (plan 0600).
  Dry-run nic nie zapisuje i działa bez uprawnień.
- Snapshot wyklucza `/proc`, `/sys`, `/dev`, `/run`, `/tmp`, `/home`, `/root`,
  cache, logi, montowania, sekrety; konta UID/GID ≥ 1000 są usuwane, hasła zablokowane.
- Hasła Live/instalatora nie są zapisywane w profilu.

## Testy

`cargo test` — **68 testów** (63 jednostkowe + 5 integracyjne): parser os-release,
detekcja systemu/repozytoriów, PAG na fixture, resolver (zależności, provides, cykle,
konflikty, removal impact), krytyczność, snapshot/wykluczenia/konta, profile
TOML/YAML, dry-run rootfs i całego silnika na fixture oraz **rzeczywiste generowanie
ISO** (mksquashfs + grub-mkimage UEFI/BIOS + xorriso + magic ISO9660).

QEMU nie jest częścią MVP (`qemu-system-x86_64` nie był dostępny w środowisku).

## Wymagania budującego

`xorriso`, `squashfs-tools`, `grub` (`grub-mkimage` + moduły `i386-pc`/`x86_64-efi`),
`dracut`, `tar`, `curl`, `rsync` (Snapshot), `openssl` (hasło Live), `gpg`
(opcjonalnie), `pkexec` (realna budowa z GUI).

## Licencja

GNU GPL v3.0 lub nowsza — [`LICENSE`](LICENSE). © 2026 Luna Project.
