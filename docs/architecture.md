# Architektura libLuny

> **Audyt i kontrakt refaktoryzacji:** [`docs/architecture-audit.md`](architecture-audit.md)
> opisuje aktualne zależności, docelowy graf crate'ów, klasyfikację modułów
> `libluna-core` oraz podział kontraktu tekstu na `TextLayout` / `Scene` / `Renderer`.
> Ten dokument pozostaje opisem wizji i mapowania pojęć; przy rozbieżnościach
> wiążący jest audyt.

Nazewnictwo projektu (analogia do GTK / GNOME / Mutter):

| Warstwa | Odpowiednik GNOME | Odpowiednik KDE | Nasza nazwa |
|---|---|---|---|
| Toolkit (biblioteka) | GTK | Qt | **libLuna** |
| Środowisko / powłoka | GNOME | KDE Plasma | **Luna** |
| Kompozytor Wayland | Mutter | KWin | **Selene** |

## 1. Warstwy (mapowanie pojęć GTK/GDK/Gsk/libadwaita → libLuna)

| Rola | Odpowiednik w GTK/Adw | Moduł libLuny | Stan |
|---|---|---|---|
| Prymitywy: geometria, kolor, skala, zdarzenia, tokeny | grunt/pango types | `libluna-core` (`primitives`/`theme`/`system`) | ✅ M0 |
| Rysowanie 2D, buforowanie, clip | Gsk (+Cairo) | `libluna-render` | ✅ M0 |
| Tekst: shaping, metryki, rasteryzacja | Pango | `luna-text` (harfrust) + `libluna-render` (`TextLayout`, `glyph`) | ✅ shaping + FreeType/fontdue |
| Usługi systemowe (konta, drukarki, zaufane programy, OS) | — | `libluna-services` (poza fasadą UI) | ✅ M0 |
| Warstwa platformy / okna / wejście | GDK | `libluna-platform` | ✅ M0 |
| Silnik układu (measure/allocate) | GtkLayoutManager | `libluna-layout` (docelowo; dziś `libluna-widgets::layout`) | ⏳ M2 |
| Widgety bazowe | Gtk* | `libluna-widgets` | ⏳ M2–M3 |
| Zestaw „libadwaita” (Card, HeaderBar, Sidebar…) | libadwaita | `libluna-adwaita` (docelowo) | ⏳ M4–M5 |
| Pętla zdarzeń i aplikacja | GtkApplication / GMainLoop | `libluna-app` (docelowo; dziś `libluna-platform::run`) | ⏳ M4 |

Fasada `libluna` (crate `libluna/crates/libluna`) zbiera warstwy UI w jedno wejście dla
aplikacji; usługi systemowe (`libluna-services`) i tłumaczenia (`luna-i18n`) są
świadomie poza fasadą.

## 2. Decyzja (podjęta): czysty Rust

Wybraliśmy **czysty Rust**, bez GObject/glib i bez GTK/Qt. Uzasadnienie:

- **Lekkość**: brak runtime glib/gobject; statycznie linkowany, mały zestaw zależności.
- **Bezpieczeństwo**: zarządzanie pamięcią przez kompilator zamiast ręcznego refcountingu.
- **Nowoczesny toolchain**: `cargo` + `clippy` + `rustfmt`.
- **Integracja**: kompozytor Selene jest zwykłym serwerem Wayland, więc wystarczy standardowy
  protokół (`xdg-shell`, a dla paneli `wlr-layer-shell`).

Rozważane, odrzucone alternatywy:

- **C + GObject + Cairo/Pango** — natywne dla obecnego KartONDE i najtańsze w migracji, ale
  zostaje w świecie glib i wciąga ciężki GObject.
- **Rust + C ABI / mostek GObject** — daje nowoczesny rdzeń, lecz dodaje dwie granice FFI.

## 3. Rysowanie i tekst

- **Graf sceny** (`libluna-render::scene`) jest niezależny od backendu; budują go widgety.
- **Kontrakt backendu**: `libluna_render::Renderer` (`renderer.rs`) — `resize`, `draw`,
  `draw_damage`, `data`, `encode_png`, `text_layout`; platforma trzyma `Box<dyn Renderer>`.
  Widgety i scena zależą wyłącznie od `TextLayout` (pomiar), a nie od `TextEngine`.
  Dzięki temu backend GPU działa bez zmian w widgetach (szczegóły:
  [`docs/rendering.md`](rendering.md), [`docs/architecture-audit.md`](architecture-audit.md),
  sekcja 5).
- **Backendy**: CPU (`tiny-skia`) i opcjonalny GPU (EGL/GLES2 z glyph atlasem R8/RGBA8,
  damage i fallbackiem do CPU). Bufor CPU RGBA8888 trafia do `wl_shm`
  (konwersja do BGRA/`Argb8888`).
- **Tekst**: shaping i bidi w `luna-text` (harfrust), pomiar przez `TextLayout`;
  rasteryzacja glifów w prywatnym module `libluna-render::glyph` (FreeType z hintingiem
  przez `dlopen`, fallback `fontdue`). Kolorowe emoji i ligatury/arabskie formy są
  obsługiwane po `glyph_id`.
- **Motywy**: moduły motywu są zgrupowane w `libluna-core::theme` z re-eksportami
  historycznych ścieżek; wydzielenie `libluna-theme` odłożono do czasu rozdzielenia
  systemowych `icons`/`fonts`/`cursor`/`lock`.

## 4. Model widgetu (wspólny dla wszystkich warstw)

```
Widget:
  measure(constraints) -> Size            // faza 1: ile chce
  allocate(rect)                          // faza 2: gdzie trafia
  draw(scene, theme)                      // rysowanie sceny
  handle(event) -> Handled | Propagate    // wejście
  focus/grab/hover state
```

- Layout: dwuprzebiegowy **measure/allocate** (jak GTK/Flutter) — przewidywalny i prosty.
- Wejście: jedno drzewo zdarzeń, propagacja od liści wzwyż, fokus klawiatury, grab wskaźnika.

## 5. Komunikacja z kompozytorem (Selene)

- Okna aplikacji: `xdg-shell` z dekoracjami po stronie klienta (CSD) — sami rysujemy HeaderBar.
- Panele/powłoka: `wlr-layer-shell` (jak `karton-shell`).
- Skalowanie: `wp_fractional_scale_v1` + `wp_viewporter` — powierzchnie renderują się
  w dokładnej skali wyjścia (1.25/1.5×), więc tekst nie jest rozmyty przez rozciąganie
  bufora 1×. Bez tych protokołów zostaje całkowity `wl_surface.set_buffer_scale`.
- Do rozważenia później: `xdg-decoration`,
  `foreign-toplevel-management` (integracja z panelem zadań), `idle-inhibit`.
- Buforowanie: start od `wl_shm` (CPU), później opcjonalny backend EGL/`wl_drm`.

## 6. Motywowanie

- Tokeny: `spacing` (3/6/12/18/24), `radius` (6/9/12/pill), `typography`
  (title/heading/body/caption), **metryki kontrolek** (`Metrics`) oraz palety `light`/`dark` + `accent`.
- Warstwa „adwaita-look”: karty, listy, nagłówki, przyciski, przełączniki — zgodne
  wizualnie z makietami.
- Geometria kontrolek nie jest już stałą w widgetach — wynika z `Theme::metrics`, więc styl
  steruje też rozmiarami (HeaderBar, Switch, Button…).
- Wspólne elementy wizualne (karty hero, poświata, `IconButton`, skala dostępności)
  są dostępne w `libluna_widgets::style` — zasady i stan przebudowy aplikacji:
  [`docs/styling.md`](styling.md).
- Opcjonalnie później: mini-podzbiór CSS po klasach stylu; tokeny mają pierwszeństwo.

## 7. Świadomie odłożone (poza MVP)

- Dostępność: AT-SPI (przez D-Bus) — niezbędna dla realnego pulpitu, ale faza późniejsza.
- IME / `text-input-v3`, klawiatura wirtualna.
- Schowek: **kopiowanie i wklejanie** działają (`Frame::copy_to_clipboard`,
  `Frame::paste_from_clipboard` → `Event::Paste`, `wl_data_device`). Pola tekstowe
  korzystają z tego przez `libluna-widgets::clipboard_command` (Ctrl+C/X/V),
  a aplikacja wysyła tekst do `Frame` i kieruje `Event::Paste` do aktywnego pola
  (terminal, demo, Ustawienia, Pliki). Drag & drop — później.
- Animacje i easing, backend GPU.
- Stabilność API i zasady wersjonowania: [`docs/api-stability.md`](api-stability.md).
- Testy (jednostkowe, integracyjne, dymna sesja): [`docs/testing.md`](testing.md).
