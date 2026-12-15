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

0. **Uprawnienia** — hasło administratora jest pytane raz, przy otwarciu
   kreatora. Backend czeka uprzywilejowany do momentu rozpoczęcia budowy.
1. **System bazowy** — wykrywa bieżący system (albo sesję live) i pokazuje
   wszystkie wymagane narzędzia: kernel, initramfs, `luna-installer`, `pag`,
   `dracut`, `mksquashfs`, `grub-mkrescue`, `xorriso`, `mtools`, `rsync`.
   Brak wymaganego narzędzia blokuje budowę.
2. **Tożsamość** — nazwa, `ID`, wersja, `PRETTY_NAME`, strona domowa, logo,
   hostname, locale, strefa czasowa, klawiatura oraz użytkownik live. Locale,
   strefa i klawiatura są wykrywane z bieżącego komputera.
3. **Repozytoria** — domyślnie PaganOS (`https://repo.paganlinux.eu/stable`).
   Możesz dodać własne repozytorium PAG (HTTPS, `repo.json` + podpis GPG) i
   zdecydować, czy trafi też do `/etc/pag/repos.conf` w gotowym ISO. Klucz
   repozytorium jest brany z `/etc/pag/trusted.json` (albo
   `/etc/luna/keys/<id>.fpr`); domyślne repozytorium PaganOS ma zapisany
   oficjalny fingerprint, więc budowa nie zatrzymuje się na brakującym pliku.
4. **Pakiety** — dwie sekcje: pakiety z obecnego systemu (kafelki, można je
   odznaczyć i usunąć z obrazu; pakiety krytyczne są zablokowane i opisane)
   oraz dodatkowe pakiety z repozytoriów. Tutaj wybierasz też środowisko
   graficzne (Luna, KDE Plasma, Xfce).
5. **Styl** — klonowanie obecnego środowiska: aplikacja wykrywa Luna, KDE,
   Xfce albo GNOME i kopiuje odpowiednie pliki konfiguracyjne do obrazu.
6. **Budowa ISO** — live rootfs, dracut `dmsquash-live`, squashfs i hybrydowe
   ISO BIOS+UEFI przez `grub-mkrescue`.
7. **Podsumowanie** — lista pakietów do pobrania i zainstalowania, pakietów
   usuwanych z bazy, wybranego środowiska, stylu i pliku wynikowego.
8. **Postęp i zakończenie** — log budowy, błędy albo potwierdzenie wraz ze
   wskazówkami, jak uruchomić gotowe ISO.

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
