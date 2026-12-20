 # GPU w Lunie — pomiary, architektura i etapy

Ten dokument jest **planem wejścia GPU do rdzenia** (libLuna + Selene), opartym na
realnym pomiarze, a nie na założeniach. Punkt wyjścia: renderer CPU
(`SoftwareRenderer`, `docs/rendering.md`) i kompozytor, który składa okna obrazkami
na CPU.

## 1. Co zmierzyliśmy

Sonda `libluna-render/examples/gpu_probe` (bez nowych zależności: `dlopen` + EGL/GLES2):

```sh
cargo run --release --manifest-path libluna/Cargo.toml \
    -p libluna-render --example gpu_probe

# JSON do CI
cargo run --release ... --example gpu_probe -- --json
```

Środowisko pomiaru (dev): NVIDIA GTX 1660 SUPER, sterownik 610.57.04, EGL 1.5,
GLES 3.2, **EGL surfaceless** (bez X11/Waylanda), 1920×1080:

| Operacja | Czas |
|---|---:|
| `clear` + kompozycja 30 okien (GPU) | **1,37 ms** |
| ta sama scena na CPU (`SoftwareRenderer`) | **49,3 ms** |
| pulpit: tło + 6 okien + SSD + kursor, GPU | **1,56 ms** |
| ten sam pulpit, CPU | **12,63 ms** |

Wniosek: przy 30 oknach GPU jest ~36× szybsze, a realistyczny pulpit z tekstem
(paski SSD) ~8× — mimo że **tekst** jest już rysowany glifami z atlasu (bez warstw
CPU), a wektory nadal idą przez małe warstwy CPU. Sam render to ~0,4–0,6 ms; reszta
to `glReadPixels` (wyjście bez zero-copy). Zawężenie odczytu do zmian (damage
320×160) zbija całą klatkę pulpitu z 1,66 do **0,48 ms** — patrz sekcja 4.

### Dostępne rozszerzenia (ta maszyna)

| Rozszerzenie | Wynik | Znaczenie |
|---|---|---|
| `EGL_KHR_surfaceless_context` | tak | kontekst bez okna — działa headless i w DRM |
| `EGL_EXT_image_dma_buf_import` | **tak** | import buforów GPU klientów (`zwp_linux_dmabuf_v1`) |
| `EGL_EXT_image_dma_buf_import_modifiers` | **tak** | formaty z modyfikatorami (tiling) |
| `EGL_KHR_fence_sync` | tak | synchronizacja GPU bez zgadywania |
| `EGL_ANDROID_native_fence_sync` | tak | fence fd zamiast `glFinish` |
| `EGL_KHR_swap_buffers_with_damage` | tak | przyszłe zero-copy wyjście |
| `EGL_PLATFORM_GBM` (`gbm_create_device`) | **nie** | brak `nvidia-drm` backendu GBM na tej maszynie |

Konsekwencja: **import dmabuf jest wykonalny już teraz**, ale zero-copy wyjście do
DRM na NVIDIA proprietary wymaga pakietu `libnvidia-egl-gbm`/nowszego sterownika.
Na Mesa (Intel/AMD) `EGL_PLATFORM_GBM` jest standardem — tam zero-copy będzie
domyślne. Projekt musi mieć **oba warianty**: dmabuf→FBO→page-flip (Mesa) oraz
FBO→glReadPixels→shm/dumb (fallback, dziś NVIDIA).

## 2. Architektura docelowa

```text
klienci Wayland (wl_shm; dmabuf — etap 2)
        │
        ▼
   Selene: model okien → Scene (obrazy, SSD, kursor, overview)
        │  Renderer::draw(scene, scale, background)
        ▼
   libluna-render
        ├─ SoftwareRenderer (CPU, domyślnie)
        └─ GpuRenderer (EGL/GLES; LUNA_GPU=1 / SELENE_GPU=1)
              ├─ GPU: obrazy, prostokąty, zaokrąglenia, obwódki, okręgi, clip
              ├─ GPU: tekst z atlasu glifów (krycie w alfie, kolor z uniformu)
              ├─ CPU: wektory (ikony, kursor) → małe warstwy wstawiane w kolejności z
              └─ wyjście: glReadPixels → wl_shm (nested) / dumb buffer (DRM)
                        (tylko region damage, gdy wołający go zna)
```

Widgety i aplikacje **nie wiedzą** o EGL. Backend wchodzi wyłącznie za `Renderer`,
a Selene/aplikacja wybiera GPU tylko wtedy, gdy EGL działa — inaczej zostaje CPU.
Zero-copy (`dmabuf` → tekstura → page-flip) dochodzi w etapach 2 i 4.

## 3. Etapy (każdy kończy się pomiarem i fallbackiem)

### ETAP 1 — `GpuCompositor` w Selene (największy zysk, najmniejsze ryzyko)

**Status: ✅ zaimplementowany jako `libluna_render::gpu::GpuRenderer`.**

Zakres (zrobione):
1. `gpu.rs`: loader EGL/GLES (`dlopen`/`eglGetProcAddress`), kontekst surfaceless,
   shadery (tekstura z clipem; kształty SDF: prostokąt, zaokrąglenie, obwódka, okrąg).
2. Import `wl_shm` jako tekstur z cache per `Arc<ImageData>` (eviction po 120 klatkach).
3. Kolejność `z` zachowana: **tekst idzie glifami z atlasu** (jedna tekstura,
krycie w alfie, kolor z uniformu, cache per znak/rozmiar), a wektory (ikony,
kursor) idą do małych **warstw CPU** rasteryzowanych przez `SoftwareRenderer`
i rysowanych jako quad dokładnie w tym miejscu sceny — bez zmiany wyglądu.
4. Wyjście: `glReadPixels` do bufora `Renderer::data()` (fallback bez GBM).
5. Włączenie: `LUNA_GPU=1` (domyślnie w sesji Luna; można wyłączyć `LUNA_GPU=0`) lub `SELENE_GPU=1` (kompozytor
   zagnieżdżony). Brak EGL = log + CPU, sesja żyje.
6. Kryterium: renderer desktop 12,63 → **1,56 ms**; `luna-panel` z `LUNA_GPU=1`
   daje obrazy zgodne z CPU (różnice tylko antyaliasing zaokrągleń).

Pozostało w tym etapie: pomiar w realnej sesji na słabym sprzęcie.

**Ścieżka DRM też używa GPU** (`SELENE_GPU=1`): każdy monitor dostaje własny
kontekst (EGL jest przypięty do wątku), render jest sekwencyjny — przy ~1,5 ms na
klatkę to wciąż szybciej niż równoległy CPU (7–10 ms na monitor). Klatka wraca do
`dumb buffer` przez `glReadPixels`, bo na tej maszynie nie ma `EGL_PLATFORM_GBM`.
Zrzuty ekranu (`Super+F12`) idą z aktywnego backendu, więc z GPU widać także okna
`dmabuf`.

**Kontekst trzeba przełączać przed każdym rysowaniem.** `eglMakeCurrent` działa
na wątek, a każdy `GpuRenderer` ma własny kontekst — po utworzeniu renderera
drugiego monitora aktywny jest kontekst ostatniego z nich. Wcześniej `draw` nie
wołał `eglMakeCurrent`, więc pierwszy monitor rysował w obiekty obcego kontekstu:
na ekranie było migotanie i treść w złym rozmiarze (przy **jednym** wyjściu, np.
nested, problem nie występował — stąd nie wyszedł w testach). Teraz `Gl::bind()`
jest wołane na początku `draw` i `create_targets`; pilnuje tego test
`gpu::tests::two_renderers_keep_their_own_context` (dwa renderery o różnych
rozmiarach muszą zwrócić własne kolory i własne wymiary).
Dodatkowo `DrmBackend::present` **nie robi page-flipu**, gdy rozmiar klatki nie
zgadza się z trybem wyjścia — wcześniej pokazywał wtedy nieodświeżony bufor
(migotanie) i logował to tylko przy `SELENE_STATS=1`.

### ETAP 2 — `zwp_linux_dmabuf_v1` (klienci GPU)

**Status: ✅ zaimplementowany (zakres etapu 2).**

Zakres (zrobione):
1. Global `zwp_linux_dmabuf_v1` **v4** + `zwp_linux_buffer_params_v1`
   (`create` → `created`, `create_immed`, `add`, `destroy`). Global powstaje
   **tylko** gdy `LUNA_GPU=1` i EGL potrafi zaimportować dmabuf. Domyślna sesja
   „Luna” ma GPU włączone (`LUNA_GPU=1`), z automatycznym fallbackiem CPU;
   do diagnostyki można uruchomić `LUNA_GPU=0 luna-session`.
2. `feedback` (v4): `format_table` (memfd, **16 B na wpis**: 4 B formatu,
   4 B rezerwy i 8 B modyfikatora — bez rezerwy Xwayland przerywa `assert`-em,
   a Mesa czyta modyfikatory o 4 B za wcześnie), `main_device` i jeden tranche (`tranche_target_device`,
   `tranche_formats`, `tranche_flags=0`, `tranche_done`, `done`). Urządzenie to
   `dev_t` węzła `/dev/dri/renderD*` pasującego do sterownika GPU; `LUNA_RENDER_NODE`
   pozwala wskazać je jawnie (układy hybrydowe). Klienty v1–v3 dostają nadal
   `format`/`modifier` — zdarzenia spoza wersji obiektu kończą klienta abortem.
   Bez `feedback` Mesa nie zna urządzenia i wypisuje
   `failed to get driver name for fd -1`, po czym spada do softwaru.
3. Formaty **jednoplanowe** `ARGB/XRGB/ABGR/XBGR8888`, modyfikatory z
   `eglQueryDmaBufFormatsEXT`/`eglQueryDmaBufModifiersEXT` (odfiltrowane do
   tego, co naprawdę importujemy). Inne formaty → `failed`; klient zostaje przy shm.
4. Import: `eglCreateImageKHR(EGL_LINUX_DMA_BUF_EXT)` +
   `glEGLImageTargetTexture2DOES` → tekstura w cache `GpuRenderer`
   (klucz `Arc<DmabufImage>`, zwalniana razem z `EGLImage`).
5. `wl_buffer.release` jest wysyłany **przy następnym commicie** tej powierzchni
   (GPU czyta poprzednią klatkę jeszcze po `commit`); renderer kończy klatkę
   `glFinish`. Jawne fence (`EGL_KHR_fence_sync`) to optymalizacja na później.
6. Weryfikacja: test round-trip w `libluna-render` (tekstura GL → eksport MESA
   do dmabuf → import → identyczne piksele), testy walidacji parametrów
   w `selene/src/dmabuf.rs` oraz `luna-control dmabuf` w teście sesji
   (`enabled=true` tylko z GPU).
6. **Zed natywnie na Waylandzie** (bez `LUNA_X11_APPS`) w zagnieżdżonym Selene
   z `SELENE_GPU=1` — log potwierdza rzeczywisty dmabuf klienta:

   ```text
   selene/dmabuf: okno "tmp" 1536x1095 format=0x34325258 modifier=0x0300000000e08014
   libluna-render: dmabuf 1536x1095 (…, premultiplied) → tekstura 3
   ```

   Format `XR24` z modyfikatorem liniowym NVIDII — czyli kompozycja okna GPU
   działa end-to-end, bez pośredniego shm.

Ograniczenia etapu 2: brak `y_invert`/`interlaced`, brak
`get_surface_feedback` per powierzchnia (wysyłamy ten sam opis co domyślny),
powierzchnie warstwowe (`wlr-layer-shell`) nadal wymagają shm. Formaty
wieloplanowe (`NV12/NV21/YUV420/YV12`) są ogłaszane i przekazywane do EGL jako
wszystkie plany; ich końcowa konwersja do RGB zależy od sterownika (Mesa robi ją
w imporcie, na części sterowników potrzebny będzie osobny shader YUV).

Kursory klientów z `dmabuf` są obsługiwane: Selene importuje bufor przez EGL do
FBO, robi readback (`GpuRenderer::dmabuf_to_rgba`) i dopiero taki obraz trafia
do płaszczyzny sprzętowej albo sceny. Bez tego Zed/GPUI ustawiał kursor buforem
GPU, którego nie dało się pokazać — kursor był niewidoczny albo „zamrożony”
na poprzednim kształcie.

**Cache kontekstu readback.** Wcześniej każde wywołanie `dmabuf_to_rgba`
tworzyło nowy `GpuRenderer`, czyli nowy kontekst EGL — synchronicznie w wątku
protokołu. Kliknięcie zmienia kształt kursora (strzałka ↔ I-beam), więc sesja
potrafiła się zaciąć na kilkadziesiąt ms przy każdym kliknięciu. Renderer jest
teraz trzymany w `thread_local` i rośnie tylko wtedy, gdy trafi się większy
obraz; wynik jest przycinany do rozmiaru kursora.

Kryterium na kolejny krok: klient GPU (Zed/Chrome) startuje natywnie na
Waylandzie bez `LUNA_X11_APPS` — **spełnione dla Zed** (patrz pkt 6).

### ETAP 3 — pełny GPU dla `Scene` (ścieżki, tekst, clip)

**Status: ✅ podstawy działają** (obrazy, prostokąty, zaokrąglenia, obwódki,
okręgi, clip prostokątny/zaokrąglony, **tekst z atlasu glifów**, **batchowanie
kolejnych kształtów i glifów**; wektory przez warstwy CPU; backend GPU jest
preferowany domyślnie w `libluna-platform`, z fallbackiem do CPU).

Pozostało:
1. **Clip stencil** dla wielu zaokrąglonych clipów jednocześnie (dziś ostatni).
2. Kryterium: te same scenariusze co `render_bench`, p95 ≤ 8 ms przy 2560×1440,
   pamięć ≤ +20%, fallback CPU gdy brak EGL.

Zrobione: **ścieżki natywnie** (`StrokeLine`, `StrokePolyline`, `FillPolygon`).
Odcinki idą jako kapsułki SDF (`mode 5` w `FS_SHAPE`), więc zaokrąglone końce
dają dokładnie round-join. Wielokąty są triangulowane ear clippingiem, a shader
trójkątów liczy odległość **tylko do krawędzi obrysu** (przekątne dostają
`(0,0,-1e6)`), dzięki czemu AA jest na brzegu, bez jasnych szwów w środku.
Wielokąt niejednoznaczny/self-intersecting wraca do warstwy CPU (`tiny-skia`).
Wymuszenie starej ścieżki: `LUNA_GPU_CPU_PATHS=1`. Testy: `tessellate_*` oraz
`gpu_draws_filled_polygon` / `gpu_draws_stroke_line`.

Zrobione: **atlas glifów i batchowanie tekstu** — `TextEngine::glyph` daje krycie +
metryki; `GpuRenderer` utrzymuje osobne, wielostronicowe atlasy:
- glify zwykłe: jednokanałowe **R8** (`GL_R8`/`GL_RED` przy `GL_EXT_texture_rg`,
  w przeciwnym razie `GL_ALPHA` — zawsze 1 bajt/teksel),
- glify kolorowe (emoji): **RGBA8** (`raster.rgba` z FreeType, premnożone).

Klucz cache to tożsamość fontu (ścieżka/rozmiar pliku), `glyph_id`, fizyczny rozmiar
(px×2) i flagi rasteryzacji (bold/italic/kolor/hinting). Strony mają 1 px paddingu,
są zerowane przy tworzeniu, filtrowane `GL_NEAREST` i zwalniane przy `reload_fonts`
oraz po pełnym zapełnieniu (z domknięciem bieżącego batcha przed usunięciem tekstur).

Kolejne glify (i kolejne kształty SDF) trafiają do dynamicznego VBO jako quady z
per-wierzchołkowym kolorem, clipem i UV — cały run tekstu to **jeden draw call**
(zamiast jednego na glif). `advance` liczymy z dokładnego rozmiaru, więc napisy nie
rozjeżdżają się względem `measure`. `GpuRenderer::stats()` / `total_stats()` zwracają
liczniki: draw calls, batche, glify, trafienia/pudła cache, uploady tekstur, czas
przetwarzania sceny i readbacku; `LUNA_GPU_STATS=1` wypisuje podsumowanie co 60 klatek.

Zrobione: **clip zaokrąglony na GPU**. Uniform `round` pakował `(x, y, szerokość,
promień)`, a shader czytał z tego `(szerokość, wysokość)` i promień — czyli
odrzucał całe okno, bo „wysokość” clipu była równa promieniowi. Objaw: GPU rysował
tapetę i pasek SSD, ale **żadnej treści okna** (także `dmabuf`). Promień ma teraz
własny uniform `round_r`, a rozmiar clipu idzie w `zw`; pilnuje tego test
`gpu_draws_shm_image` oraz `window_content_is_visible_in_render` w Selene.

### ETAP 4 — wyjście zero-copy (DRM/Mesa)

1. [x] **Zero-copy przez eksport EGL** (`SELENE_ZEROCOPY`, domyślnie włączone przy GPU):
   `GpuRenderer` renderuje do **dwóch** celów (ping-pong), klatka idzie przez
   `eglCreateImage(EGL_GL_TEXTURE_2D_KHR)` → `EGL_MESA_image_dma_buf_export` →
   `PRIME_FD_TO_HANDLE` → `AddFB2WithModifiers` → page-flip. W trybie skanoutu
   `draw` **nie robi readbacku** (`scanout_only`); zrzuty ekranu wołają jawne
   `readback_full()`. Każde wyjście osobno może spaść do readbacku, gdy sterownik
   odrzuci bufor — zero-copy nigdy nie psuje obrazu.
2. **Wynik na NVIDIA 610 (GTX 1660 SUPER), zmierzony:** eksport `dmabuf` działa
   (`ABGR8888`, modyfikator block-linear `0x030000000e08013/14`), `PRIME` działa,
   ale `AddFB2WithModifiers` zwraca **EINVAL** dla każdego rozmiaru (64×48,
   256×256, 1920×1080). Deklarowanie bufora jako **liniowego** (`flags=0`,
   `modifier=0`) kernel przyjmuje, ale to pułapka: import tego samego bufora
   z `modifier=0` daje czarny/śmieciowy obraz (pamięć jest kafelkowana), więc
   taka „zero-copy” wyświetliłaby śmieci. Dlatego fallback idzie **do readbacku**.
   Test `drm::tests::exported_dmabuf_becomes_a_framebuffer` pilnuje, że eksport
   i `PRIME` działają, i raportuje, czy `AddFB2` przyjął modyfikator.
3. [–] **Zero-copy na NVIDIA — badaństwo zakończone, niewykonalne przez `dmabuf`.**
   Na tej maszynie (GTX 1660 SUPER, sterownik 615.78.08) sprawdzone:
   - host **ma** GBM: `libgbm`, `libnvidia-egl-gbm.so`, `gbm/nvidia-drm_gbm.so`
     (`selene/drm: GBM (zero-copy NVIDIA): tak`),
   - `gbm_bo_create(LINEAR | RENDERING)` → `EINVAL`; działa tylko
     `SCANOUT | LINEAR` (modyfikator 0, stride = szerokość × 4),
   - taki bufor **nie nadaje się na cel renderu** (`FBO niekompletne`),
   - `glEGLImageTargetTexture2DOES` na nim → `GL_INVALID_OPERATION` (także gdy
     EGL jest zainicjalizowany na platformie GBM, `EGL_PLATFORM_GBM_KHR`),
     czyli sterownik nie pozwala GL **dotknąć** liniowego bufora.
   Wniosek: na NVIDIA zero-copy przez `dmabuf` jest niewykonalne (kafelkowany
   bufor z EGL odrzuca `nvidia-drm`, a liniowego nie przyjmuje GL). Zostaje
   świadomy fallback: **render na GPU + jeden readback do CPU** — bez utraty
   poprawności obrazu. Ponowna próba ma sens tylko przez `EGLStream` (ścieżka
   zastrzeżona) albo po zmianie zachowania sterownika.
4. [x] **Readback tylko z regionu uszkodzenia** (platforma/nested): `Renderer::draw_damage`
   + `Scene::damage_bounds` (konserwatywny prostokąt różnicy scen, tekst mierzony
   silnikiem tekstu). `GpuRenderer` czyta z FBO tylko ten prostokąt, a
   `libluna-platform` kopiuje potem **tylko ten region** do `wl_shm` i aktualizuje
   `last_frame` lokalnie. Pomiar: pulpit 1,66 ms → **0,48 ms** przy damage 320×160
   (readback 1,08 → 0,22 ms). Zmiana rozmiaru, skali albo **tła** (poza sceną)
   wymusza pełną klatkę — inaczej zostałby stary obraz.
5. [x] **Readback tylko z regionu uszkodzenia w ścieżce DRM**: `present_region`
   kopiuje wyłącznie prostokąt damage (a nie całe 8 MB). Ponieważ bufor `back`
   był prezentowany **dwa** flipy temu, do kopii idzie suma damage z bieżącej
i poprzedniej klatki. Scena z widocznym `dmabuf` wymusza pełną klatkę — klient
   może narysować nową treść do tego samego bufora, więc różnica scen po `Arc`
   byłaby fałszywie zerowa. Kryterium: przy animacji panelu odczyt ≤ 10% klatki.
   Testy: `drm::tests::present_region_*`.

**Pacing (zrobione):** czekanie na flipy stoi **przed prezentacją**, a nie na
początku iteracji: scena i readback bieżącej klatki liczą się w trakcie skanowania
poprzedniej, więc opóźnienie renderu nie przepada jako cały vblank (wcześniej
przy 60 Hz YouTube spadał z 60 do 30 klatek). Po `FLIP_COMPLETE` wątek wyjścia
budzi pętlę główną (`present_wake`), która natychmiast wysyła klientom
`wl_buffer.release` i `wl_callback.done` — bez czekania na ruch myszy.

**Spójność buforów przy damage (zrobione):** `DrmOutput::force_full_frames`
wymusza kopię **całej** klatki po zdarzeniach, które psują historię damage:
po `present_dmabuf` (zero-copy zmienia framebuffer CRTC), po nieudanym flipie
i po zmianie trybu/wybudzeniu. Bez tego przeglądarka rysująca mały fragment
(pasek postępu wideo) dostawała go na starym tle — kwadratowe artefakty i
mruganie wokół odtwarzacza. Framebuffery `dmabuf` są zwalniane wyłącznie po
`FLIP_COMPLETE` (`flip_pending == false`): wcześniejsze `RMFB`/`GEM_CLOSE`
kazało kernelowi skanować zwolnioną pamięć.

**Kontekst EGL per monitor (zrobione):** `Gl::bind()` przed każdym `draw`
— bez tego drugi monitor rysował w obiekty pierwszego (migotanie i treść w złym
rozmiarze); pilnuje tego `gpu::tests::two_renderers_keep_their_own_context`.

## 4. Ryzyka i zasady

- **Zawsze fallback CPU.** Brak `libEGL`, brak kontekstu, brak formatu dmabuf →
  log i dotychczasowa ścieżka. Sesja nie może umrzeć z powodu GPU.
- **Nie zgadujemy formatów dmabuf.** Lista z EGL, inaczej `failed`.
- **Nie trzymamy mapowań shm na stałe.** Cache tekstur per `wl_buffer`, usuwany
  przy `release`; inaczej wyciek pamięci przy dużych oknach.
- **Readback to nie porażka.** 1,09 ms na 1080p (NVIDIA) jest tańsze niż
  przekomplikowanie wyjścia; zero-copy dopiero, gdy platforma je oferuje.
- **Pomiary przed i po** tym samym narzędziem (`render_bench` + `gpu_probe`),
  inaczej „przyspieszenie” jest anegdotą.

## 5. Kolejność prac (konkret)

1. [x] Sonda EGL + benchmark (`gpu_probe`), potwierdzenie dmabuf/fence.
2. [x] `GpuRenderer` (etap 1) — `LUNA_GPU=1`/`SELENE_GPU=1`, fallback CPU, pomiar
   12,6 → 1,6 ms na scenie pulpitu.
3. [x] `zwp_linux_dmabuf_v1` v3 (etap 2): formaty jednoplanowe + modyfikatory,
   `create_immed`/`create`, cache `EGLImage`, release przy następnym commicie.
4. [x] Test z realnym klientem GPU (Zed w osobnej instancji) — dmabuf `XR24`
   z modyfikatorem NVIDII zaimportowany i wyświetlony.
5. [x] Kompozycja GPU w trybie DRM (kontekst per monitor, render sekwencyjny,
   readback do dumb buffera, zrzuty z aktywnego backendu).
6. [x] Atlas glifów: tekst bez warstw CPU (render pulpitu 0,40 ms; readback 1,08 ms).
7. [x] Ścieżki natywnie (ikony, kursor): kapsułki SDF + ear clipping z AA na
   obrysie; `LUNA_GPU_CPU_PATHS=1` wraca do warstwy CPU.
8. [x] Readback z damage w platformie/nested (pulpit 1,66 → 0,48 ms przy 320×160).
8a. [x] Damage w prezentacji DRM (`present_region`, suma dwóch klatek).
9. [~] Zero-copy DRM: ścieżka eksportu EGL gotowa i domyślnie włączona z fallbackiem;
   na NVIDIA 610 `AddFB2WithModifiers` odrzuca modyfikator EGL (EINVAL) → readback.
   Detekcja GBM gotowa (`libluna_render::gbm`); alokacja BO po instalacji
   `nvidia-dkms` z `libnvidia-egl-gbm` + `gbm/nvidia-drm_gbm.so`.
10. [x] Formaty wieloplanowe (NV12/NV21/YUV420/YV12) — negocjacja i wszystkie
    plany przekazywane do EGL (konwersja YUV zależy od sterownika).
11. [ ] Fence (`EGL_KHR_fence_sync`) zamiast synchronicznego readbacku oraz
    dmabuf dla `wlr-layer-shell`.
