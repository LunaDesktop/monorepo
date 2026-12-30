# Changelog

Wszystkie istotne zmiany w libLuna. Format oparty na
[Keep a Changelog](https://keepachangelog.com/pl/1.1.0/);
wersjonowanie zgodnie z `docs/api-stability.md` (do 1.0: `0.y` = zmiany API,
`0.y.z` = poprawki/dodatki).

## [0.5.1] — 2026-12-30

- Przebudowana stylistyka wtyczek w libLunie (`libluna-plugins::ui`): karty
  widgetów, spójne kolory/typografia, adaptacyjne kolumny kafelków oraz okno
  szczegółów `luna-plugin-view` (kliknięcie widgetu otwiera np. pełną prognozę
  pogody na 7 dni). Nowe API `DetailView`/`DetailSection`/`DetailRow` i
  `PluginManager::render_detail`; wtyczka `weather` 1.5.0.
- Okna dopasowują się do małego ekranu: `libluna-platform` respektuje
  `xdg_toplevel.bounds`, Selene przycina rozmiar do obszaru roboczego
  (1024×768 i mniejsze), a widgety pulpitu zawijają kolumny.
- Instalator: automatyczny wybór rozmiaru swapfile (`--swap auto`, 2/4/8 GiB
  wg RAM z limitem wolnego miejsca).
- Luna Mail: demo z jedną wiadomością (Lorem Ipsum).
- Wszystkie pakiety środowiska mają wspólną wersję **0.5.1** (Cargo.toml,
  zależności `path`, `Cargo.lock`, receptury).

## [0.5.0] — 2026-12-21

- Wszystkie aplikacje Luny, powłoka Luna, kompozytor Selene i libLuna
  (wszystkie crate’y workspace’u) mają teraz wspólną wersję **0.5.0**.
- Zaktualizowane wymagania wersji zależności `path` oraz `Cargo.lock`
  w każdym workspace’ie i w podrepozytoriach aplikacji.
- Odświeżone receptury PaganOS (`pkgver: '0.5.0'`) i podglądy aplikacji.

## [0.1.0] — 2026-12-20

Pierwsze wydanie po stabilizacji: przywrócony stabilny system motywów,
audyt i optymalizacja renderera, stabilizacja pętli zdarzeń, testy, dokumentacja
oraz przygotowanie podstaw pod przyszłe ABI.

### Przywrócony system motywów (ETAP 1)

- Przywrócono stabilną implementację motywów z `theme_file` (schema 1.x) po
  wycofaniu eksperymentalnego „Theme 2.0” (dynamiczne tryby `[light]`/`[dark]`,
  obrazki/9-slice, `export_theme`, `active_assets`, blokada trybu w Ustawieniach).
- W Ustawieniach (Wygląd → Styl) są trzy motywy: **Domyślny** (wbudowany),
  **Pastel** (`pastel.theme`) i **Aurora** (`aurora.theme`); każdy działa w trybie
  jasnym i ciemnym (`[light]`/`[dark]` w pliku motywu, wybieranym przez „Tryb motywu”).
  Dodano testy regresyjne parsowania wariantów i wartości tokenów.
- Usunięto nieużywany kod po eksperymentach (m.in. `theme_asset`, edytor motywów,
  `luna-theme-check`, dokumentacja i akcje Ustawień dla eksperymentalnego edytora).
- Widgety rysują ponownie wektorowo (bez zależności od zasobów motywu).

### Wydajność renderera (ETAP 2–3)

- Tekst: limit cache kształtowania 256 → 2048 wpisów; cache glifów trzyma
  `Arc<GlyphRaster>` (bez kopiowania bitmapy glifu co klatkę); blendowanie glifów
  na arytmetyce całkowitej z `div255` i wyliczonym prostokątem widoczności.
- Zaokrąglone prostokąty i obwódki: analityczne wypełnianie/obrys z SDF zamiast
  pełnej rasteryzacji ścieżek tiny-skia (z obsługą maski clipu).
- Jednolite kolory: LUT blendowania na komendę; szybszy `fast_solid_rect`.
- Efekty (release CPU, 1920×1080, `render_bench`, `--iters 8`):
  `text` 21,7 → 2,0 ms, `rects` 5,0 → 2,3 ms, `rounded` 29,1 → 20,8 ms,
  `clip` 7,6 → 4,9 ms, `mixed` 39,7 → 27,1 ms.
- `Scene::same_as`, `Scene::damage_bounds`, `diff_bounds`/`diff_bounds_in` i
  `Renderer::draw_damage` ograniczają rysowanie, odczyt GPU i `damage_buffer`.
- Raport: `docs/performance-report.md`.

### Pętla zdarzeń i zasoby (ETAP 4–5)

- Odpytywanie plików motywu/ikon/czcionek/`window.conf`/`system-dark` jest
  ograniczone do 250 ms (`APPEARANCE_POLL`); `AppConfig::poll` nadal działa przy
  każdym wake-up.
- Kolejne zdarzenia `PointerMotion` są scalane w kolejce do najnowszej pozycji.
- Propagacja kursora do `gsettings`/`kwriteconfig6/5` działa w wątku tła
  (`luna-cursor-sync`), bez blokowania wątku głównego.
- `GpuRenderer`/`Gl` zwalniają przy `Drop` tekstury, atlasy glifów, bufory, FBO,
  programy shaderów i kontekst EGL; shadery są usuwane po linkowaniu.
- Dodano testy: layout (`libluna-widgets::layout`), renderowanie/deterministyczność
  i `resize` renderera CPU, zwalnianie zasobów GPU, coalescing motion, motywy.

### Struktura i API (ETAP 6)

- Moduły `libluna-core` pogrupowano w `primitives`/`theme`/`system`
  (stare ścieżki `libluna_core::*` działają przez re-eksporty).
- Wydzielono `libluna-services` (`accounts`, `os`, `printers`, `trusted`) —
  operacje systemowe zależne wyłącznie od `libluna-core`, bez UI/renderu/i18n;
  aplikacje importują je jawnie (m.in. Ustawienia, Pliki, Instalator, Edytor).

- `docs/api-stability.md`: aktualny podział Stable/Eksperymentalne (m.in.
  `GpuRenderer`, `TextLayout`), wymagania runtime (Wayland, opcjonalne EGL/dmabuf,
  fonty, katalogi XDG), podstawy stabilnego ABI (MSRV 1.80, semver, brak C ABI
  w 0.1.0) oraz przykład użycia widgetów.
- Dodano `libluna/crates/libluna/examples/widgets.rs` (fasada + `Button` + `PaintCtx`).
- `scripts/check-deps.py` pilnuje kierunku zależności między warstwami.

### Wydanie (ETAP 7)

- Wersja workspace’u libLuna: `0.1.0` (MSRV 1.80, edition 2021).
- Receptury PaganOS (`libluna`, `selene`, `xdg-desktop-portal-luna`, `luna-package`)
  oraz `packaging/paganos/make-tarball.sh` używają wersji `0.1.0`.

[0.1.0]: https://github.com/LunaDesktop/libLuna/releases/tag/v0.1.0
