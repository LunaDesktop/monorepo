# Stabilność API libLuny

libLuna jest dziś w wersji **0.0.x**. To oznacza, że drobne wersje mogą jeszcze
zmieniać API — ale nie dowolnie: ten dokument mówi, co jest traktowane jako
**kontrakt**, co jest **eksperymentalne**, i jak zamierzamy dojść do 1.0.

## 1. Powierzchnia publiczna

### Stable (traktujemy jak kontrakt)

| Obszar | Wejście | Gwarancja |
|---|---|---|
| Fasada toolkitu | `libluna::prelude::*`, `libluna::{core, render, platform, widgets}` | re-eksporty warstw (bez i18n — aplikacja wybiera własny stos tłumaczeń) |
| Aplikacja i okno | `libluna_platform::{run, AppConfig, Frame, LayerConfig}` | pętla zdarzeń, akcje okna, warstwy |
| Scena | `libluna_render::{Scene, DrawCommand, TextRun, ImageData}` + `Scene::same_as` | niezależna od backendu; porównanie komend do pomijania `draw` |
| Damage | `libluna_render::{diff_bounds, DamageRect}` | damage lite (identyczne klatki, prostokąt zmian) |
| Backend | `libluna_render::{Renderer, SoftwareRenderer}` | `Box<dyn Renderer>` w platformie; `Renderer::text_layout()` zwraca `&dyn TextLayout`, a rasteryzator glifów jest wewnętrzny (`glyph.rs`) |
| Tekst | `libluna_text` (shaping/layout) + `libluna_render::{TextLayout, TextEngine}` | `TextLayout` jest kontraktem pomiaru/układu dla widgetów, sceny i platformy; `TextEngine` pozostaje publicznym helperem/testowym, a `SoftwareRenderer::text_engine()` jest przestarzałe (`#[deprecated]`) |
| Motyw | `libluna_core::{Theme, ThemeSettings, Accent, ThemePreference}` | tokeny i rozwiązywanie motywu |
| Zdarzenia | `libluna_core::{Event, KeyEvent, PointerEvent, ScrollEvent, Modifiers, ButtonState}` | model wejścia |
| Widgety bazowe | `Button`, `Entry`, `Switch`, `Slider`, `HeaderBar`, `NavList`, `ViewSwitcher`, `Menu`, `TabBar`, `ScrollView`, `ItemView`, `Toast`, `Card`, `ActionRow`, `StatusPage`, `Spinner`, `Tooltip`, `Banner`… | konstrukcja, `paint`, hit-testing |
| Schowek | `libluna_widgets::clipboard_command`, `TextClipboardCommand`, `TextInput::{copy, cut, paste}` | rozpoznawanie Ctrl+C/X/V i operacje na polu |
| Ikony | `IconName`, `icon::paint_icon`, `paint_icon_themed` | nazwany zestaw + tryb monochromatyczny |
| i18n aplikacji | `luna-i18n`: `LunaI18n` (instancja aplikacji), `from_config_with`/`BUNDLED_SOURCES`, opcjonalny shim `tr`/`set_locale`/`t!` za cechą `legacy-global`; `libluna-i18n`: `Language`, `Locale`, `Catalog`, `Translations`, `I18n` | klucz = angielski tekst; silnik bez stanu globalnego; wspólne stringi w `luna-i18n`, własne stringi pakietu w `<pakiet>/i18n/*.lang` i module `i18n`; aplikacja posiada własną instancję |
| Usługi systemowe | `libluna_services::{accounts, os, printers, trusted}` + czyste typy `libluna_core::{accounts, printers}` | operacje systemowe poza fasadą UI; zależność tylko od `libluna-core`, zero UI/render/platformy/i18n |

Zmiany w tych obszarach wymagają:
1. wpisu w `docs/` (co i dlaczego),
2. testu (jednostkowego lub w `session-smoke.sh`),
3. co najmniej jednej wersji z deprecation, jeśli da się ją sensownie dodać.

### Eksperymentalne (może się zmienić bez deprecation)

- retencyjne drzewo układu `libluna_widgets::layout` (`Node`, `Constraints`,
  `Layout::fit`) — docelowo osobna warstwa `libluna-layout`,
- pojedyncze, „bogate” widgety galerii (`TextView`, `ColumnView`, `Assistant`,
  `EmojiChooser`, `ColorChooser`, `FlowBox`, `MediaControls`…),
- `libluna_render::gpu::GpuRenderer` oraz szczegóły backendu GPU (`dmabuf`,
  `export_dmabuf`, `GpuStats`, `gl`/EGL) — zamrożony jest wyłącznie `Renderer`,
- `libluna_render::svg` (`scene_to_svg`, `decode_svg`) i `wallpaper`,
- `libluna_render::shaped` (`ShapedText`) i pozostałe funkcje pomocnicze shaping,
- wewnętrzne API aplikacji `luna-*` (panel, powiadomienia, system),
- szczegóły `libluna_platform` poza `run`/`Frame`/`AppConfig`.

### Wewnętrzne (bez gwarancji)

- pola struktur aplikacji (`Demo`, `SettingsApp`, `App` w Plikach),
- moduły `luna::*` używane przez powłokę,
- protokoły Waylanda obsługiwane przez Selene — patrz `docs/compositor.md`,
- układ plików `~/.config/luna/*` (poza tym, co opisane w `docs/`).

## 2. Zasady zależności

```text
libluna-core ──► libluna-services
      │
      ├──► libluna-render ──► libluna-widgets ──► libluna (fasada)
      │          │
      │          └──► libluna-platform
      └───────────┴──► libluna-widgets (tylko kontrakt sceny/tekstu)

aplikacje ──► luna-i18n ──► libluna-i18n (silnik, zero zależności)
```

- `libluna-core` ma zero zależności; zawiera `primitives`, `theme` i `system` z
  re-eksportami historycznych ścieżek.
- `libluna-services` zależy wyłącznie od `libluna-core` (czyste typy/parsery) i nie
  jest re-eksportowany przez fasadę UI.

- **Widgety nie znają platformy** (`libluna-platform` nie jest zależnością
  `libluna-widgets`). Dlatego schowek jest rozpoznawany w widgetach, ale
  wykonywany przez aplikację/`Frame`.
- **Platforma nie zna i18n** — zmiana języka jest obsługiwana przez aplikację
  (np. przez generyczny `AppConfig::poll` z domknięciem wołającym
  `LunaI18n::poll_config` na współdzielonej instancji, albo shim `refresh_from_config`).
- **Aplikacje korzystają z fasady** (`libluna::prelude`) albo z pełnych nazw
  warstw — nie kopiują kodu platformy.
- **Backend GPU** wchodzi wyłącznie za `libluna_render::Renderer`; widgety nie
  mogą zależeć od EGL/wgpu. Docelowo widgety widzą wyłącznie `Scene` i `TextLayout`
  (patrz [`docs/architecture-audit.md`](architecture-audit.md)).

## 3. Wersjonowanie

- `0.x.y`: `x` = zmiany API (mogą być łamące, ale opisane w `docs/`),
  `y` = poprawki i dodatki wstecznie zgodne.
- Migracja operacji systemowych `accounts`/`os`/`printers`/`trusted` do
  `libluna-services` jest świadomą zmianą 0.x: czyste typy i parsery zostają w
  `libluna-core`, a wywołania wykonujące I/O importują `libluna_services`.
- `1.0`: zamrażamy tabelę **Stable** powyżej. Od tego momentu obowiązuje semver:
  usunięcie/zmiana sygnatury = major, dodanie = minor.
- Wewnętrzne crate’y (`selene`, `luna`, `luna-greeter`, aplikacje) mają własne
  wersje; nie muszą być synchronizowane z libLuną.
- Każdy workspace ma własny `Cargo.lock`; `scripts/workspaces.sh lock` odświeża
  je po zmianie wersji.

## 4. Jak sprawdzić, co jest publiczne

- `cargo doc --manifest-path libluna/Cargo.toml --no-deps` (wymaga `rustdoc`),
- `docs/` — opis warstw i decyzji,
- `libluna/crates/libluna/src/lib.rs` — faktyczna fasada i `prelude`,
- `libluna/crates/*/src/lib.rs` — re-eksporty (`pub use`).

Przed 1.0 nie utrzymujemy osobnego pliku „API diff”; zamiast tego każdy PR
zmieniający tabelę **Stable** aktualizuje ten dokument.

## 5. Wymagania runtime

### System i grafika

- **Linux z Waylandem** (protokół `wl_compositor` v4+) — libLuna nie ma backendu X11.
- Wymagane globale klienta: `wl_compositor`, `wl_shm`, `wl_seat`, `xdg_wm_base`
  (dla okien) albo `zwlr_layer_shell_v1` (dla paneli/overlayów).
- Opcjonalne: `wp_fractional_scale_v1` + `wp_viewporter` (ostry obraz przy 1,25×/1,5×;
  bez nich zostaje skala całkowita), `wl_data_device_manager` (schowek),
  `zwp_primary_selection_v1` (PRIMARY, środkowy przycisk).
- Renderer CPU (`SoftwareRenderer`): `tiny-skia`, bez wymagań GPU.
- Opcjonalny renderer GPU (`GpuRenderer`): `libEGL.so.1` (lub `libEGL.so`),
  `libGLESv2.so.2` (lub `libGLESv2.so`), kontekst EGL surfaceless (GLES2);
  brak EGL/kontekstu = automatyczny fallback CPU. `dmabuf` dodatkowo wymaga
  `EGL_EXT_image_dma_buf_import` i `GL_OES_EGL_image`; brak = zostaje `wl_shm`.

### Czcionki i dane

- Systemowe fonty TrueType/OpenType (`.ttf`/`.otf`/`.ttc`) + opcjonalny `fontconfig`
  (lista rodzin w Ustawieniach); wybór zapisany w `$XDG_CONFIG_HOME/luna/font.conf`.
- Katalogi `$XDG_CONFIG_HOME/luna/` i `$XDG_RUNTIME_DIR` (m.in. gniazdo `luna-control`
  Selene do minimalizacji okien); brak `$XDG_RUNTIME_DIR` nie blokuje klienta poza
  akcjami wymagającymi kompozytora.
- Motywy w Ustawieniach: trzy pozycje — **Domyślny** (wbudowany), **Pastel**
  (`pastel.theme`) i **Aurora** (`aurora.theme`), instalowane do
  `share/luna/themes/`; każdy działa w trybie jasnym i ciemnym (`[light]`/`[dark]`
  w pliku motywu, wybieranym przez „Tryb motywu”); brak pliku = motyw domyślny
  z `ThemeSettings`.
- Opcjonalne narzędzia wywoływane asynchronicznie: `gsettings`, `kwriteconfig6/5`
  (propagacja kursora), `xdg-open`/`gio` (tylko aplikacje powłoki).

### Wątki i pętla zdarzeń

- `run(config, render)` musi być wywołane na wątku głównym; domknięcie rysujące,
  `on_poll` i `WakeHandle` są wywoływane z wątku pętli zdarzeń.
- Schowek, DnD i odczyt plików działają w wątkach pomocniczych; nie wolno blokować
  domknięcia rysującego (`Frame`), bo wstrzymuje to całą pętlę.
- Platforma jest jednowątkowa; `WakeHandle::wake()` jest bezpieczny z innych wątków.

## 6. Podstawy stabilnego ABI

- **Rust nie ma stabilnego ABI**: libLuna jest dystrybuowana jako crate’y źródłowe
  i łączy się je na poziomie Cargo/Rust (kompilacja z tym samym toolchainem).
  Nie oferujemy stabilnego C ABI ani `cdylib` w 0.1.0; ewentualny cienki mostek C
  musiałby być osobnym, zamrożonym API.
- Kontrakt stabilności opiera się na **semver** (patrz §3) i **MSRV** deklarowanym
  w `libluna/Cargo.toml` (`rust-version = "1.80"`). Podniesienie MSRV jest zmianą
  opisaną w changelogu.
- Publiczna powierzchnia to wyłącznie re-eksporty z `libluna/crates/*/src/lib.rs`
  i moduły `pub`; pola struktur spoza tabeli **Stable** nie są gwarantowane.
- Zmiany w `Renderer` i `TextLayout` są łamaniem kontraktu dla backendów/widgetów —
  wersja 0.1.x może je jeszcze doprecyzować, ale wymagają wpisu w changelogu.
- Cargo features nie przełączają publicznego API toolkitu; jedyna cecha
  kompatybilności to `legacy-global` w `luna-i18n` (domyślnie wyłączona).
  Zależności opcjonalne (`libEGL`/`libGLESv2`) są ładowane dynamicznie w runtime,
  nie na etapie linkowania.
- Każdy crate ma własny `Cargo.lock` (workspace’y niezależne); `scripts/check-deps.py`
  pilnuje kierunku zależności między warstwami (patrz §2).

## 7. Przykład użycia widgetów

Widgety są natychmiastowe (`paint` + hit-testing), więc działają bez Waylanda
w testach i w domknięciu rysującym:

```rust
use libluna::prelude::*;
use libluna::widgets::{Button, PaintCtx};

fn draw_button(frame: &mut Frame<'_>, button: &Button, rect: Rect) -> bool {
    let mut ctx = PaintCtx::new(&mut *frame.scene, &frame.theme, frame.text);
    button.paint(&mut ctx, rect);
    frame.events.iter().any(|event| match event {
        Event::PointerButton(pe) if pe.state == ButtonState::Released => {
            button.click_at(rect, pe.position)
        }
        _ => false,
    })
}
```

Pełna galeria widgetów: `apps/luna-demo` (`cargo run -p luna-demo`) oraz
dokumentacja modułów w `libluna/crates/libluna-widgets/src/`.

## 8. Definition of Done dla 1.0 (API)

1. Tabela **Stable** pokrywa wszystko, czego potrzebuje aplikacja trzecia
   (okno, wejście, scena, motyw, widgety bazowe, schowek, silnik i18n, ikony).
2. Przykład `libluna/crates/libluna/examples/minimal.rs` buduje się **tylko** przez fasadę.
3. `docs/api-stability.md`, `docs/architecture.md` i `docs/rendering.md` są spójne
   z kodem (żadnych obietnic bez implementacji).
4. Testy: jednostkowe + `scripts/session-smoke.sh` przechodzą na release.
5. Zamrożony `Renderer` — backend GPU może dojść bez zmian w widgetach.
