# Luna ISO (`luna-iso`)

Kreator własnej dystrybucji Linux opartej na **PaganOS** i środowisku Luna.
Aplikacja libLuna prowadzi przez kroki w stylu Calamares, a całą pracę z
plikami i uprawnieniami wykonuje backend `luna-iso-backend` uruchamiany przez
`pkexec`.

```sh
cargo run
cargo test
cargo run --release
```

## Co potrafi

1. **System bazowy** — wykrywa bieżący system (albo sesję live) i pokazuje
   wszystkie wymagane narzędzia: kernel, initramfs, `luna-installer`, `pag`,
   `dracut`, `mksquashfs`, `grub-mkrescue`, `xorriso`, `mtools`, `rsync`.
   Brak wymaganego narzędzia blokuje budowę.
2. **Tożsamość** — nazwa, `ID`, wersja, `PRETTY_NAME`, strona domowa, logo,
   hostname, locale, strefa czasowa, klawiatura oraz użytkownik live.
3. **Repozytoria** — domyślnie PaganOS (`https://repo.paganlinux.eu/stable`).
   Możesz dodać własne repozytorium PAG (HTTPS, `repo.json` + podpis GPG) i
   zdecydować, czy trafi też do `/etc/pag/repos.conf` w gotowym ISO.
4. **Pakiety** — katalog z cache PAG + pakiety zainstalowane w systemie.
   Wyszukiwanie, zaznaczanie i instalacja z zależnościami. Pakiety już obecne
   w bazie są pomijane jako zależności; jawnie zaznaczone zostaną nadpisane.
5. **Styl** — klonowanie obecnego stylu Luna: motyw `.theme`, tapeta, logo i
   akcent. Wszystko ląduje w `/usr/share/...`, `/etc/skel` i koncie live.
6. **Budowa ISO** — live rootfs, dracut `dmsquash-live`, squashfs i hybrydowe
   ISO BIOS+UEFI przez `grub-mkrescue`. W obrazie jest `luna-installer`, więc
   ISO można zainstalować na innym PC.

## Bezpieczeństwo i higiena

- Backend **nie modyfikuje systemu gospodarza** — pracuje na kopii w katalogu
  roboczym i zapisuje tylko gotowy plik ISO.
- Domyślnie konta z UID ≥ 1000 są usuwane z obrazu (nie pakujemy cudzych
  hashy haseł ani katalogów domowych). Tworzony jest czysty użytkownik live
  z zablokowanym hasłem i opcjonalnym `sudo` bez hasła.
- Repozytoria są weryfikowane podpisem GPG (`repo.json.asc`/`.sig`), a
  pakiety sumą SHA256. Opcja „pozwól na niepodpisane repozytoria” jest
  świadomym wyłączeniem tej ochrony.
- Hooki pakietów **nie są** domyślnie uruchamiane. Włączenie tej opcji jest
  zaawansowane i oznacza uruchomienie kodu z repozytorium jako root w chroot.
- Po budowie katalog roboczy jest usuwany (opcja „zachowaj” zostawia go do
  diagnostyki).

## Backend

```sh
luna-iso-backend --plan /path/plan.json
luna-iso-backend --plan /path/plan.json --check
```

Plan to JSON zapisany przez aplikację (0600, poza `argv`). Backend wypisuje:

```
STEP: opis kroku
PROGRESS: 0..100
ISO-OK: /ścieżka/do.iso
ERROR: opis błędu
```

Wymaga roota (`pkexec`). Referencyjny backend jest instalowany do
`/usr/libexec/luna/luna-iso-backend`; aplikacja szuka też ścieżki z
`LUNA_ISO_BACKEND` i `data/luna-iso-backend` w drzewie źródeł.

### Jak powstaje ISO

1. `rsync` kopiuje system bazowy (bez `/proc`, `/sys`, `/dev`, `/home`,
   cache, logów, snapshotów btrfs i swapfile).
2. Zapisywane są `os-release`, `pagan-release`, `luna-release`, hostname,
   locale, strefa, klawiatura, repozytoria PAG i marker `/etc/luna/live`.
3. Konta są sanitizowane, tworzony jest użytkownik live i autologin greetd.
4. Pakiety z wybranych repozytoriów są rozwiązywane z zależnościami,
   pobierane, weryfikowane SHA256 i rozpakowywane do rootfs.
5. W chroot uruchamiane są lekkie czynności porządkowe (`ldconfig`, `depmod`,
   cache ikon/fontów, desktop database).
6. `dracut` buduje `/boot/initramfs-live.img` z modułami
   `dmsquash-live` + `overlayfs`.
7. `mksquashfs` tworzy `LiveOS/squashfs.img`, a `grub-mkrescue` — hybrydowe
   ISO z wpisami live i „safe graphics”.

## Wymagania

Na systemie budującym: `pag`, `dracut`, `squashfs-tools`, `grub` (z
`grub-mkrescue`), `xorriso` (pakiet `libisoburn`), `mtools`, `rsync`, `tar`,
`gpg` (zalecane). Na PaganOS:

```sh
sudo pag install libisoburn mtools squashfs-tools dracut grub gnupg
```

W systemie bazowym musi być `luna-installer` i jego backend. Jeśli ich nie
ma, kreator znajdzie binarkę/back end w `target/release` (albo obok
`apps/luna-installer`) i wbuduje je do ISO; w przeciwnym razie budowa jest
blokowana.

## Ograniczenia

- To kreator **live ISO**, nie instalator paczek do dowolnego rootfs.
  Bazą jest bieżący system (albo `LUNA_ISO_SOURCE`), dzięki temu kernel,
  initramfs i sesja Luna są spójne, ale obraz nie jest minimalny.
- Nie usuwa pakietów z bazy; dokłada wybrane i ich zależności.
- Repozytoria inne niż PAG (pacman/apt/dnf) nie są obsługiwane w tej wersji.
- Budowa wymaga miejsca na kopię rootfs + squashfs (kilka GB).

## Licencja

GNU GPL v3.0 lub nowsza (`GPL-3.0-or-later`) — pełny tekst w [`LICENSE`](LICENSE).
© 2026 Luna Project.
