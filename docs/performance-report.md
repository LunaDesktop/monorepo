# Raport wydajności libLuna (audyt + optymalizacje)

Zakres: renderer CPU, ścieżka tekstu, zaokrąglone kształty, damage/scene
fingerprint, pętla zdarzeń platformy. Pomiary wykonano na x86_64, profil
`release`, 1920×1080 (2,07 Mpx), 8 klatek pomiarowych po rozgrzewce.

## 1. Metodologia

- `libluna-render/examples/render_bench` — sceny syntetyczne (`rects`,
  `rounded`, `text`, `clip`, `icons`, `mixed`), pomiar samego `Renderer::draw`.
- `libluna-render/examples/scene_bench` — realistyczny pulpit (tapeta, panel,
  okna, clip, przygaszenie).
- Testy jednostkowe renderera i platformy (m.in. `damage::diff_bounds`,
  `Scene::same_as`, `Scene::damage_bounds`, `fast_solid_rect`, tekst).
- Diagnostyka sesji: `LUNA_STATS=1` (klatki/s, pominięte klatki, czas rysowania
  i wysyłki), `SELENE_STATS=1` (render/present/wait_flip).

## 2. Wyniki — render_bench (1920×1080, CPU)

| Scena | Komendy | Przed (ms) | Po (ms) | Zmiana |
|---|---:|---:|---:|---:|
| `rects` | 900 | 5,0 | **2,3** | ~2,2× |
| `rounded` | 1400 | 29,1 | **20,8** | ~1,4× |
| `text` | 400 | 21,7 | **2,0** | ~10,5× |
| `clip` | 480 | 7,6 | **4,9** | ~1,5× |
| `icons` | 750 | 8,2 | **8,1** | bez zmian |
| `mixed` | 1800 | 39,7 | **27,1** | ~1,5× |

Pamięć procesu benchmarku: VmHWM ≈ 44–48 MiB (fonty, cache glifów, bufor
1920×1080, kopia poprzedniej klatki do damage lite). PNG 1920×1080: ~13 ms, 2,2 MiB.

## 3. Wyniki — scene_bench (realistyczny pulpit)

| Scena | Przed (ms) | Po (ms) |
|---|---:|---:|
| tło | 0,5 | **0,8** |
| tło + panel | 0,7 | **0,7–1,0** |
| tło + okno | 1,2 | **1,4** |
| tło + okno + clip | 2,3 | **2,9** |
| 900×600 + clip | 1,4 | **1,3** |
| desktop (2 okna) | 2,2 | **2,2** |
| desktop + przygaszenie | 9,1 | **5,3** |
| desktop + offscreen | 1,0 | **0,9** |

Wartości `scene_bench` mają większy szum między uruchomieniami (współdzielony
host); główny zysk to przygaszenie nieaktywnych okien (LUT blendowania) oraz
stabilnie szybki blit nieprzezroczystych buforów.

## 4. Wykryte wąskie gardła i co zostało zrobione

1. **Tekst — cache kształtowania i kopiowanie glifów** (dominujące przed zmianą):
   - `ShapeCache` miał limit 256 wpisów, a realne ekrany mają setki etykiet —
     cache był ciągle ewiktowany i shaping harfrustem powtarzał się co klatkę.
     Limit zwiększono do 2048 wpisów.
   - `FtFace::glyph_raster_by_id` zwracał `GlyphRaster` przez wartość, kopiując
     bitmapę glifu (`Vec<u8>`) przy każdym glifie każdej klatki. Koszyk trzyma
     teraz `Arc<GlyphRaster>`, a ścieżka rysowania używa taniego klona `Arc`.
   - Blendowanie glifów przepisano z `f32` na arytmetykę całkowitą z `div255`,
     z wyliczaniem widocznego prostokąta glifu (clip/buf) poza pętlą pikseli.
   - Efekt: `text` 21,7 → **2,0 ms**; `mixed` 39,7 → **27,1 ms** (część tekstowa).

2. **Zaokrąglone prostokąty i obwódki**:
   - Zamiast pełnej rasteryzacji `Path` w tiny-skia wypełnienie jest liczone
     analitycznie: wnętrze wypełniane spanami wierszy, a tylko piksele krawędzi
     i narożników dostają pokrycie z SDF (`fast_rounded_fill`).
   - Obrys (pasek o grubości `width` wokół krawędzi) używa SDF tylko w pasie
     obwódki; proste boki pionowe liczą pokrycie 1-D bez `sqrt`
     (`fast_rounded_stroke`). Działa z maską clipu.
   - Efekt: `rounded` 29,1 → **20,8 ms**; `clip` 7,6 → **4,9 ms**.

3. **Blendowanie jednolitych kolorów**:
   - Dla stałego alpha budowana jest tablica LUT `div255(d * inv_a)` (256 B)
     raz na komendę; kanał alfa nie jest przeliczany, gdy tło jest nieprzezroczyste.
   - Efekt: `rects` 5,0 → **2,3 ms**; `desktop+dim` 9,1 → **5,3 ms**.

4. **Damage tracking / scene fingerprint** (już istniało, zweryfikowane):
   - `Scene::same_as` pomija `draw` przy identycznej liście komend.
   - `damage::diff_bounds` zawęża `damage_buffer` i pomija pusty `commit`.
   - `Scene::damage_bounds` + `Renderer::draw_damage` ograniczają readback GPU.
   - Świeży bufor `wl_shm` dostaje pełną klatkę (poprawność przy double
     bufferingu), a `wl_surface.damage_buffer` dostaje tylko zmieniony prostokąt.

5. **Pętla zdarzeń platformy** (ETAP 4):
   - Wykrywanie zmian `theme.conf`/`font.conf`/`icons.conf`/`window.conf` oraz
     `system-dark` jest ograniczone limitem `APPEARANCE_POLL` = 250 ms. Wcześniej
     każdy wake-up pętli (także 60 Hz animacji) wykonywał 4–5 `stat`/odczytów env;
     `AppConfig::poll` nadal działa przy każdym wake-up.
   - Kolejne zdarzenia `PointerMotion` są scalane w kolejce (`push_pending_event`):
     z jednego batcha `wl_pointer` do klatki trafia tylko najnowsza pozycja, bez
     zwiększania liczby klatek (test `consecutive_pointer_motion_is_coalesced`).
   - `cursor::apply_globally` nie blokuje już wątku głównego: `gsettings` i
     `kwriteconfig6/5` działają w wątku `luna-cursor-sync`; env i pliki GTK/Qt
     `.ini` są aktualizowane synchronicznie.
   - Throttling klatek wywołanych wyłącznie ruchem kursora i limit ~60 Hz dla
     powierzchni warstwowych; `motion_redraw` tylko przy otwartym popupie/launcherze.
   - Cache motywu w platformie (`theme_cache`) — `resolve_themed` nie czyta
     katalogów stylów co klatkę.
   - `wp_fractional_scale_v1` i `wl_surface.scale` po zmianie skali czyszczą bufor,
     kolejkoją `ScaleChanged` i wymuszają przerysowanie; `renderer.resize` jest
     no-opem dla niezmienionego rozmiaru (CPU i GPU).

6. **Zasoby GPU** (ETAP 5):
   - `GpuRenderer` i `Gl` mają teraz `Drop`: zwalniają tekstury (w tym cache
     obrazów/dmabuf i atlasy glifów), bufory VBO, programy shaderów, FBO oraz
     kontekst EGL. Wcześniej zamknięcie okna/monitora zostawiało te zasoby.
   - Shadery są usuwane po linkowaniu programu, a błędy kompilacji/linkowania
     sprzątają utworzone obiekty.
   - Test `gpu_renderer_releases_resources_on_drop` tworzy i zwalnia 8 rendererów
     z teksturami i rysowaniem, po czym sprawdza działanie kolejnego kontekstu.

## 5. Testy długotrwałe i pamięć (ETAP 5)

- `render_bench --iters 60 --width 1920 1080` (release, 360 klatek syntetycznych):
  czas stabilny (patrz tabela wyżej), `VmHWM` renderera ≈ 45,7 MiB — brak wzrostu
  pamięci między klatkami; PNG 1920×1080: 12,1 ms / 2,2 MiB.
- `render_bench` w trybie `--json` może służyć jako benchmark CI; progi należy
  kalibrować na konkretnym runnerze.
- Testy pamięci/renderowania: `SoftwareRenderer::resize` (no-op dla tego samego
  rozmiaru, realokacja dla zmiany), deterministyczność powtarzanych klatek
  (`repeated_draws_produce_identical_frames`), `Scene::same_as` / `damage_bounds`,
  `diff_bounds` / `diff_bounds_in`.
- Testy GPU: `gpu_survives_resize_and_font_reload`,
  `gpu_renderer_releases_resources_on_drop`, `two_renderers_keep_their_own_context`,
  `gpu_glyph_atlas_reuse_matches_fresh_renderer`; na llvmpipe znany jest
  środowiskowy test `dmabuf_import_roundtrip_from_egl_export` (pominięty w CI CPU).

## 6. Pozostałe wąskie gardła / rekomendacje

- `rounded` nadal dominuje w scenie syntetycznej (700 unikalnych geometrii).
  Kolejny krok: cache rastrowy (maski pokrycia) dla powtarzalnych rozmiarów
  kart/przycisków albo SIMD dla blendowania.
- `icons` (wektory: okręgi, łamane, wielokąty) — koszt tiny-skia; kandydat na
  cache rastrowy ikon / atlas.
- Cache masek clipu dla przyciętych okien (pełny bufor budowany co klatkę).
- Pełny damage tracking po stronie widgetów (dziś scena budowana od zera,
  zawężany jest tylko odczyt/prezentacja).
- Częściowe przeliczanie layoutu: obecny `layout::Layout::fit` buduje pomiar
  od nowa; przy drzewach z wieloma `Label` warto dodać cache `measure`.
- Benchmark w CI z progiem regresji (`render_bench --json`).

## 7. Glassmorphism i Ustawienia (ETAP 6)

- **Tło glass (`libluna-render/glass.rs`)**: wcześniej każda klatka każdego okna
  emitowała 5 plam × 12 warstw = **60 wielkich, antyaliasowanych kół**. Na CPU to
  ~60 pełnoekranowych wypełnień tiny-skia, na GPU ~60 pełnoekranowych quadów
  z blendingiem. Teraz ten sam profil warstw jest rysowany **raz** do małego
  premultiplied obrazu (maks. 192 px, rozmiar kwantyzowany co 8 px, cache per motyw
  i proporcje) i wstawiany do sceny jako **jeden `Image`**. Cache nie jest
  ewiktowany, więc `Arc` ma stabilny adres dla cache'u tekstur GPU. Testy:
  `backdrop_is_a_single_cached_image_command`, `scene_backdrop_follows_background_and_is_idempotent`.
- **Poświaty hero (`luna-settings/ui.rs`)**: `paint_soft_glow` (10 kół na każdą
  poświatę, w tym 4× w podglądzie wbudowanej tapety) rysuje teraz jedną teksturę
  poświaty z cache per kolor/alpha (`Image` zamiast 10 `FillCircle`).
- **Strona „Wygląd i ikony”**: usunięto I/O z pętli rysowania —
  `icon_search_dirs()`, `find_icon_set()`, `icon_set_display_name()`,
  `find_cursor_theme()` i `configured_path()` nie są już wołane co klatkę.
  `SettingsApp` trzyma cache (`icon_dirs`, `external_icon_label`,
  `desktop_wallpaper`), odświeżany przy zmianie, nawigacji i co 1–2 s.
- **Pętla Ustawień**: `sync_system()` nie klonuje już stringów (użytkownik, wyjście
  audio, profil zasilania) co klatkę; `dnd`/`power-saver` czytane co 1 s, migawka
  sieci kopiowana do UI co 250 ms; `handle_events()` pomija budowę grup strony dla
  pustych lub wyłącznie kursorowych partii zdarzeń (poza przeciąganiem paska).
- **Przebudowa UI**: wszystkie pozostałe strony (Pamięć, Powiadomienia,
  Prywatność i bezpieczeństwo, Język i region, Dostępność, Zasilanie, Drukarki,
  System, O aplikacji) otrzymały karty hero z akcjami kontekstowymi, domykając
  spójny wygląd całej aplikacji.
- Testy: `luna-settings` 120 passed (1 ignored), `libluna-render` 99 passed +
  znany środowiskowy test `dmabuf_import_roundtrip_from_egl_export` na llvmpipe
  (opisany wcześniej w raporcie).
