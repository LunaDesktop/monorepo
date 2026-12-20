# Roadmap libLuny

Kamienie milowe są ułożone tak, aby **każdy kolejny etap dał się uruchomić i zobaczyć**,
a na końcu odtworzył realne aplikacje środowiska Luna z makiet.

## M0 — Fundament (szkielet + pierwsze okno) — ✅ UKOŃCZONE
- Struktura workspace (cargo), build, `clippy`, `rustfmt`, testy.
- `libluna-core`: geometria (`Point/Size/Rect/Insets`), kolor, skala ekranu, typy zdarzeń,
  tokeny stylu (spacing/radius/typografia/paleta light+dark).
- `libluna-render`: graf sceny + backend CPU (`tiny-skia`), tekst (`fontdue`), clip, linie.
- `libluna-platform`: połączenie Wayland, `xdg-shell` (CSD), bufor `wl_shm`, `calloop`,
  wejście (`seat`, `xkbcommon`), resize/skala, zamknięcie okna.
- **Efekt:** okno z HeaderBar-em (tytuł + `[—] [□] [✕]` + „burger”), rysowane CSD, oraz scena
  makiety Ustawień. Render offline do PNG w obu motywach: `docs/images/settings-*.png`.
- Do weryfikacji na żywo: uruchomienie na kompozytorze Selene (`cargo run --manifest-path apps/luna-demo/Cargo.toml`).

## M0.5 — Wielojęzyczność i wygląd — ✅ UKOŃCZONE
- `libluna-i18n`: czysty, instancyjny silnik tłumaczeń bez gettext (klucz = angielski napis)
  i bez stanu globalnego — aplikacja tworzy własny `Translations`.
- `luna-i18n`: polityka Luny i globalny runtime — **każdy język w osobnym pliku**
  `i18n/<kod>.lang` (wbudowane pl/en/de przez `include_str!`) oraz doładowywanie w runtime
  z `~/.config/luna/i18n`, `~/.local/share/luna/i18n`, `/usr/share/luna/i18n`; wykrywanie
  z `LANG`/`LC_*`, globalne przełączanie, `languages()`/`language_name()`, makro `t!`.
- `libluna-core`: `ThemePreference` (Auto/Jasny/Ciemny), `Accent` (9 kolorów), `ThemeSettings`
  z rozwiązywaniem motywu i zapisem do `~/.config/luna/theme.conf`.
- `libluna-platform`: zdarzenia wejścia (wskaźnik, klawiatura, scroll) przekazywane do `Frame`;
  sterowanie motywem z aplikacji (`set_preference`/`set_accent`) z natychmiastowym przerysowaniem.
- `luna-demo`: interaktywny panel wyglądu (segmenty trybu, paleta akcentów, wybór języka),
  chowanie **paska dolnego** i **paska bocznego** oraz przeciąganie jego krawędzi (drag, 150–460 px);
  skróty `l`/`a`/`g`/`b`/`s`; zrzuty w kilku językach/motywach w `docs/images/`.

## M1 — Render
- Graf sceny: prostokąty, zaokrąglone prostokąty, obcinanie (clip), cień, obrazy/ikony SVG.
- `libluna-text`: shaping/układanie (Pango albo cosmic-text), fallback fontów, ellipsis.
- `damage`/częściowe odświeżanie.
- ✅ **Sonda GPU** (`examples/gpu_probe`): EGL surfaceless + GLES2, ~36× szybsza
  kompozycja 30 okien 1080p od CPU; plan i pomiary w [`docs/gpu.md`](gpu.md).
- ✅ **`GpuRenderer`** za `Renderer` (`LUNA_GPU=1`, `SELENE_GPU=1`, fallback CPU):
  GPU składa obrazy/prostokąty/zaokrąglenia/clip, tekst i wektory idą przez małe
  warstwy CPU w tej samej kolejności `z`. Scena pulpitu 12,6 → **1,6 ms** (z readbackiem).

## M2.5 — Widgety (start) — ⏳ W TOKU
- `libluna-widgets`: widgety wielokrotnego użytku w modelu immediate — `ViewSwitcher`, `NavList`,
  `Menu` (popover `☰`), `Button` (warianty + chevron), `Switch`, `Slider`, `DropDown`
  (rozwijany przez `Menu`), `HeaderBar` (pasek tytułu z kontrolkami okna), `TabBar`/`TabView`
  (zakładki: pasek + model stron), `BottomSheet` (dolny panel modalny), `Pager` (karuzela stron),
  `PathBar` (okruszki), `Entry` (pole tekstowe) i `SearchEntry` (wyszukiwanie na jego bazie),
  `ItemView` (pliki/katalogi: siatka
  lub lista) i `ScrollView` (przewijanie), oraz `Stepper`, `CheckButton` i `RadioGroup`
  (krokowiec, checkbox, wybór jednokrotny); do tego `Card` i `ActionRow` (karty i wiersze
  ustawień), `Toast` (powiadomienie nakładkowe z akcją), `StatusPage` (ekran stanu: ikona,
  tytuł, opis, akcja — np. „pusty stan” listy), `Spinner` (wskaźnik zajętości), `Tooltip`
  (dymek podpowiedzi) i `Banner` (pasek komunikatu z akcjami); wspólny `PaintCtx`; testy
  hit-testingu bez okna.
- **Galeria libadwaita pokryta**: `Avatar`, `ShortcutLabel`, `ToggleGroup`, `SplitButton`, `Bin`;
  `Row` (switch/combo/expander/entry/password/spin/slider/button/nav) + `PreferencesGroup`/
  `PreferencesPage`; `Dialog` + `AlertDialog`/`AboutDialog`/`ShortcutsDialog`/`PreferencesDialog`;
  `NavigationView`/`NavigationSplitView`/`OverlaySplitView`/`Sidebar` (`Carousel` = `Pager`);
  `ToolbarView`, `WindowTitle`, `Clamp`, `WrapBox`, `BreakpointBin`, `ButtonContent`.
- **Galeria GTK4 pokrywana partiami** (partia 5–10): prezentacja `Label`, `Separator`,
  `ProgressBar`, `LevelBar`, `Frame`, `Revealer`, `Overlay`, `AspectFrame`; przyciski
  `ToggleButton`, `LinkButton`, `ColorButton`; pola specjalne `PasswordEntry` (maskowanie +
  „oko”) i `EditableLabel`; kontenery `CenterBox`, `Grid`, `Fixed`, `Paned`, `Stack`,
  `ActionBar`, `PopoverMenuBar`; dalej `MenuButton`, `SearchBar`, `Expander`, `Statusbar`,
  `Calendar`, `Image`, `TextView`, `Popover`, `ColumnView`, `Assistant`, `Scrollbar`/
  `Adjustment`, `ColorChooser`, `FlowBox`, `SpinButton`, `EmojiChooser`, `NavigationRail`,
  `Viewport`, `WindowHandle`; aliasy GTK4 `ScrolledWindow` = `ScrollView`,
  `StackSwitcher` = `ViewSwitcher`, `Notebook` = `TabView`, `ListBox` = `NavList`.
  Doszły odpowiedniki GTK4: `InfoBar` (4 rodzaje + zamknięcie), `Picture` (`ContentFit`:
  contain/cover/fill/fit-width/fit-height) i `MediaControls` (play/pauza + pasek postępu +
  czasy); podgląd: `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin new-widgets` → `docs/images/new-widgets.png`.
- **Pakiet ikon symbolicznych** (`libluna-widgets::icon`): `IconName` + `paint_icon`,
  48 ikon rysowanych wektorowo w naszym stylu — domyślnie **pastelowych**
  (Menu/Search/Files/Settings/Terminal/Music/Star/Clock/Store/Edit/Wifi/Volume/Battery/
  Power/Grid/List/Carousel/…/Moon/Pin). Zestaw jest **wyliczalny** (`IconName::ALL` +
  `IconName::name()`), a cały pakiet ma galerię-podgląd:
  `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin icons` → `docs/images/icons.png` (motyw jasny i ciemny).
  Styl opisuje [`docs/icons.md`](icons.md): kształty i paleta per rodzina, tryb
  `Monochrome` oraz zestawy zewnętrzne.
  Renderer zyskał prymitywy: `fill_circle`, `stroke_circle`, `stroke_polyline`, `fill_polygon`
  (z zaokrąglonymi końcami). Ikony użyte w panelu, launcherze oraz w OSD i powiadomieniach
  Luny (zamiast glifów fontu).
  Tokeny metryk kontenerów: `Theme::metrics.container`. Animacje: `libluna-core` `motion`
  (`Easing`, `lerp`, `Animation`), użyte w `Stack` (przejścia `StackTransition`), `Revealer`,
  `Toast`, `BottomSheet` i `Pager` (sterowane `advance(dt, …)`).
- **Edycja tekstu**: `Entry`/`SearchEntry`/`PasswordEntry`/`TextView` mają **zaznaczanie**
  (`set_selection`, `select_all`, zakres, Shift+strzałki/Ctrl+A) oraz operacje schowka
  (`copy`/`cut`/`paste`); `TextInput` rozszerzono o metody zaznaczania.
- **`CodeView`** (edytor kodu): kolorowane spany (`Span`/`TokenKind`), gutter
  z numerami linii, bieżąca linia, przewijanie w obu osiach, trafianie kursorem
  i zaznaczanie myszą. Paleta tokenów jest częścią motywu (`Theme::syntax`,
  nadpisywalna kluczami `syntax.*`); pierwszy konsument to `apps/luna-editor`,
  który łączy wiele plików w zakładki (`TabBar`), ma wbudowany manager plików
  i panel projektu z podglądem.
- `libluna-platform`: realne akcje okna z `Frame` (`close`/`minimize`/`toggle_maximize`).
  **Klatki animacji**: `Frame::delta_time()` + `Frame::request_frame()` (płynne ~60 Hz, gdy trwa
  animacja; bez tego okno odświeża się tylko na zdarzenia).
- Demo używa widgetów zamiast ręcznego rysowania (pasek boczny, wybór motywu/widoku, menu `☰`,
  przycisk „Opcje”, przełączniki, suwak, wybór języka, pasek tytułu, zakładki `TabBar`/`TabView`).
  Powiadomienie (`Toast`) w demo animuje się (wjazd + fade), zmiana zakładki
  to animowane przejście (`Stack` slide), a dolny panel wysuwa się i karuzela „przyciąga”.
- **Galeria widgetów** headless: `cargo run --manifest-path apps/luna-demo/Cargo.toml --bin gallery` → `docs/images/gallery.png`
  (lista widgetów z wyszukiwarką po lewej; działający przykład i przełączany kod po prawej,
  z przyciskiem „Kopiuj” do systemowego schowka).
- **Schowek systemowy**: `Frame::copy_to_clipboard()` w `libluna-platform` tworzy
  `wl_data_source` (`text/plain;charset=utf-8`) i ustawia selekcję przez `wl_data_device`;
  `Frame::paste_from_clipboard()` czyta schowek w tle (limit 4 MiB i czasu) i zwraca
  tekst jako `Event::Paste`. Działa pod Selene bez zewnętrznych narzędzi (`wl-copy`).
  (kontenery, tabela, kalendarz, chooser’y, kreator kroków, pasek stanu z cz. 5–12).
- Motywy: wariant (light/dark/auto) + akcent, z trwałością. **Component metrics**: rozmiary
  i paddingi kontrolek wyniesione z widgetów do tokenów (`Theme::metrics`), więc styl steruje
  też geometrią (README, „Własny wygląd”).
- Układ: **retencyjne drzewo `measure`/`allocate`** (`libluna-widgets::layout`) — `Node`
  (`VBox`/`HBox`, `Padding`, `Expanded`, `Center`, `Spacer`, `Label`, `Fixed`), `Constraints`,
  `Layout::fit`; przykład karty złożonej z drzewa (`bin/layout.rs` → `docs/images/layout.png`).
- **Style instalowane z plików**: `libluna-core::theme_file` (`ThemePatch`, klucze kropkowe,
  `available_themes()`, nakładanie na bazę), trwały wybór stylu w `ThemeSettings` (`theme.conf`),
  przykłady `examples/luna/themes/*.theme`, podgląd przez `render/layout --theme`.
- Wybór stylu w UI: menu `☰` → „Styl” (lista `available_themes()`, „Domyślny” + style z plików),
  stosowany na żywo i zapisywany w `theme.conf`; `LUNA_THEMES_DIR` dla dev/testów.
- Podgląd motywów (headless): `bin/styles` renderuje realny interfejs w kilku stylach i składa
  montaż (`docs/images/styles.png`) — odpowiednik „okna podglądu”.
- `TabBar`: przewijanie przy przepełnieniu (scroll + przyciski chevron na krawędziach, wybór
  zawsze widoczny).
- `luna-demo` używa drzewa układu: karty i ich wiersze liczy `measure`/`allocate`.
- Dalej: **okno podglądu na żywo w aplikacji**, stany (disabled/focus/pierścień fokusu),
  `Separator`/`Spacer` jako widżety, kolejne kamienie (M1 render, M3 listy).

## M2 — Układ + widgety bazowe
- Dwuprzebiegowy silnik measure/allocate — ✅ **częściowo** (silnik + kontenery `VBox`/`HBox`,
  `Padding`, `Expanded`, `Center`, `Spacer`, `Label`; do zrobienia: migracja demo i zaokrąglenia API).
- `Box` (h/v), `Label`, `Icon`, `Button`, `Separator`, `Spacer`.
- Stany: hover/pressed/disabled/focus + pierścień fokusu klawiatury.

## M3 — Sterowanie i listy
- `Switch`, `Slider`, `CheckButton`, `RadioButton`, `Entry`, `DropDown`, `Stepper`.
- `ScrollView`, `ListView`, `GridView` (siatka kafelków) z zaznaczaniem i aktywacją.
- `Sidebar` (sekcje + wiersze z ikonami, grupy rozwijane).

## M4 — „Chrome” okna
- `Window`, `HeaderBar` (slot start/center/end), `WindowControls` (`— □ ✕`).
- `MenuButton` + `Popover` (menu „burger”: pozycje, separatory, skróty, podmenu).
- `TabBar` / `ViewSwitcher` (segmentowy: Lista | Siatka).
- `PathBar` (okruszki z `>` i `▾`), `SearchBar`/`SearchEntry`.
- Bottom bar / pasek statusu.

## M5 — Zestaw „adwaita”
- `Card` (nagłówek sekcji + wiersze), `ActionRow` (tytuł/podtytuł + suffix).
- `PreferencesGroup`, `Banner`, `Toast`, `StatusPage`.
- `Spinner`, `Tooltip`, ikony symboliczne motywowane.

## M6 — Odtworzenie makiet (cel!)
- **Luna Settings** — panel boczny (Przegląd/Zaawansowane), karty z `Switch`/`DropDown`/
  `Slider`, pasek akcji, pasek statusu.
- **Luna Files** — HeaderBar z `PathBar` + wyszukiwarką + przełącznikiem widoku + kontrolkami
  okna, panel boczny (Miejsca/Urządzenia/Sieć), widok siatki, popover opcji/sortowania,
  bottom bar z wolnym miejscem.
- **Luna Terminal** — ✅ emulator VT100/xterm na libLunie (`apps/luna-terminal`): PTY
  (`posix_openpt` + `fork`/`exec`), scrollback 2000 linii, kolory 16/256/truecolor,
  tryb alternatywny (`vim`/`less`/`htop`), kursory aplikacji i mapa klawiatury xterm-256color.

## M7 — Migracja z GTK4
- Najpierw `karton-settings` (mniejszy, `window.c` ~590 linii + strony) — strona po stronie.
- Potem `karton-files` (`window.c` ~5100 linii) — etapami.
- Opcjonalnie ujednolicenie `karton-shell` na libLunę (dziś cairo/pango bezpośrednio).

## M8 — Kompozytor Selene + środowisko Luna (`de/`)
- **Selene** (`selene`) — kompozytor Wayland w czystym Rust, **bez smithay**: własna warstwa
  na `wayland-server` (rdzeń + xdg-shell) i bezpośrednia pętla `poll` po gnieździe i backendzie.
  ✅ M-K0: globale `wl_compositor`, `wl_shm`, `xdg_wm_base`, `wl_seat`; cykl życia powierzchni
  + frame-callbacki, `xdg_surface.configure`, i18n, profil release z LTO.
  ✅ M-K1: **wyjście nested** (`libluna-platform`) + kompozycja okien klientów (`wl_shm` →
  piksele → `libluna-render`); nowy prymityw `Scene::image`/`ImageData` w rendererze.
  ✅ M-K2: **wejście** — `wl_output`, `wl_seat` z wskaźnikiem i klawiaturą (`wl_pointer`,
  `wl_keyboard` z mapą XKB i syntezą modyfikatorów), magistrala wejścia z wybudzaniem,
  oraz **pływające okna** (fokus, podnoszenie, przeciąganie).
  ✅ M-K3: **dekoracje po stronie serwera** (pasek tytułu, przyciski minimalizacji/maksymalizacji/
  zamknięcia, uchwyt przeskalowania) + operacje okna (przeciąganie, `xdg_toplevel.configure`/
  `close`, **zmiana rozmiaru za wszystkie krawędzie i narożniki**, **maksymalizacja**, **pełny
  ekran**, `xdg-decoration` z trybem `server_side`; skróty `Super+M`/`Super+F`/`Super+↑`/
  `Super+↓`/`Super+Tab`).
  ✅ M-K4: **`xdg_popup`** (menu/kontekstowe z kotwiczeniem do pozycjonera i zamykaniem poza)
  oraz **`wlr-layer-shell`** (panele/docki: kotwice, marginesy, strefa wyłączna, warstwy,
  wybór monitora) — fundament pulpitu Luna.
  ✅ M-K5: **wiele monitorów** — model `OutputInfo` z pozycją, global `wl_output` per monitor,
  przenośne **wykrywanie DRM/KMS** (`selene/src/drm.rs`, ioctl `GETRESOURCES`/`GETCONNECTOR`)
  z fallbackiem na wyjście nested; okna maksymalizują się na swoim monitorze.
  ✅ M-K6: **schowek** (`wl_data_device_manager`: `data_source`/`data_offer`/`selection`,
  kopiuj/wklej między klientami) oraz **układy klawiatury** z otoczenia
  (`LUNA_KEYBOARD_LAYOUT`/`LUNA_KEYBOARD_VARIANT`) i `wl_keyboard.repeat_info`.
  ✅ M-K7: **drag & drop** (`start_drag`, `enter`/`motion`/`leave`/`drop`, `dnd_finished`)
  oraz **realne wyjście DRM/KMS** (`SELENE_BACKEND=drm`, opcjonalne): master, bufor dumb,
  `ADDFB2`, `SETCRTC`, podwójne buforowanie i **page-flip**; bezpieczny fallback do nested,
  gdy master trzyma inna sesja.
  ✅ M-K8: **wejście evdev** (`SELENE_INPUT=evdev`): własne czytanie `/dev/input/event*`
  (wskaźnik względny z wirtualnym kursorem, przyciski, kółko, klawiatura) — rodzime wejście
  dla trybu DRM. Wymaga grupy `input`/root.
  ✅ **X11 (XWayland + XWM)**: `xwayland_shell_v1`, EWMH, SSD, CSD, menu X11, a także
  **diagnostyka** `luna-control x11` i test end-to-end `scripts/x11-smoke.sh`
  (`make smoke-x11`). Model okna X11 używa **treści** (bez `border_width`), więc
  maksymalizacja daje dokładnie szerokość monitora.
  ✅ **GPU + dmabuf**: `GpuRenderer` (`LUNA_GPU`/`SELENE_GPU`), `zwp_linux_dmabuf_v1`
  v3 z modyfikatorami i importem `EGLImage`, `luna-control dmabuf`. Szczegóły
  i pomiary: [`docs/gpu.md`](gpu.md).
  ✅ Optymalizacje: cache `mmap` puli `wl_shm` i zero-copy w rendererze (`PixmapRef::from_bytes`).
  Uruchomienie: `cargo run --manifest-path selene/Cargo.toml` (szczegóły: `de/README.md`).
- Dalej: GLES/akceleracja, hotplug monitorów (`zwlr_output_manager`), `libinput` (gesty),
  selekcja pierwotna, IME (`text-input`).
- **Luna** (`luna`) — powłoka środowiska na `libluna-widgets`. ✅ start: **panel górny**
  (sam **burger** — bez etykiety, który otwiera launcher; tytuł okna, zegar/data,
  przełączniki, przestrzenie, użytkownik) i **launcher** w trzech widokach
  (**Lista / Siatka / Karuzela** z segmentowym przełącznikiem); render headless do
  `docs/images/luna-panel-idle.png`, `docs/images/luna-launcher-{list,grid,carousel}.png`
  i `docs/images/luna-popup-*.png` (`cargo run --manifest-path luna/Cargo.toml --bin luna-panel`).
  Dane (`PanelState`, `App`, `Launcher`) oddzielone od rysowania (`PaintCtx`) — ten sam kod do
  podglądów i sesji na żywo. ✅ **Prawdziwe aplikacje**: `apps.rs` skanuje pliki `.desktop`
  (XDG), parsuje `[Desktop Entry]` z lokalizacją nazw i filtrowaniem `NoDisplay`/`Hidden`;
  klik w pozycję uruchamia polecenie. Podgląd listy: `cargo run --manifest-path luna/Cargo.toml --bin luna-apps`.
  ✅ **Przewijanie** listy/siatki (scroll + klip zawartości). ✅ **Nawigacja klawiaturą**:
  strzałki (lista ±1, siatka kolumny/wiersze, karuzela karty), `Enter` uruchamia zaznaczoną
  pozycję, `Esc` zamyka; zaznaczenie automatycznie przewija się do widoku
  (`Launcher::navigate` + `ensure_selection_visible`).
  ✅ **Przypięte i ostatnio używane**: PPM na aplikacji otwiera menu kontekstowe
  (otwórz, dodaj/usuń z ulubionych, otwórz jako administrator przez polkit,
  kopiuj polecenie uruchamiające, odinstaluj → Sklep na pakiecie). Wybór
  „Dodaj do ulubionych” przypina pozycję na górę listy, kolejne przypięte idą
  w kolejności dodania, a po nich lista „ostatnio używanych” (8 pozycji, bez
  duplikatów). Stan przetrwa przelogowanie w `~/.config/luna/launcher.conf`
  (`luna::launcher_conf`, klucze = nazwy plików `.desktop`); usunięcie aplikacji
  z systemu nie psuje konfiguracji — wpis po prostu znika z listy. Kolejność jest
  częścią kontraktu: indeksy w rysowaniu, hit-testach i nawigacji klawiatury
  liczy jedno `Launcher::filter_apps`. ✅ **Odświeżanie po instalacji**: powłoka
  porównuje tani znacznik katalogów `applications/` (`apps::stamp`) i przebudowuje
  listę, gdy pojawi się nowy plik `.desktop` — bez restartu i bez utraty pozycji.
  ✅ **`luna-shell`** (bin) uruchamia panel jako prawdziwą **powierzchnię
  warstwową** (`wlr-layer-shell` po stronie klienta w `libluna-platform`); bez kompozytora
  kończy się czytelnym `NoCompositor`. ✅ **OSD** (`osd.rs`) i **powiadomienia** (`notifications.rs`)
  — pokazywane pod paskiem na powierzchni „chrome”; oba korzystają z pakietu ikon
  (`IconName`) zamiast glifów tekstowych. ✅ **Usługa D-Bus**
  `org.freedesktop.Notifications` (`dbus_notifications.rs`): akcje, `replaces_id`,
  `CloseNotification`, powiadomienia trwałe (`expire_timeout = 0`) i poprawne
  `NotificationClosed`/`ActionInvoked`, a także
  **centrum powiadomień** przy zegarze (historia, „Wyczyść”, wpisy przy trybie
  „nie przeszkadzać”) i **menu kontekstowe** taskbara (schowaj/pokaż, zamknij,
  przenieś na przestrzeń). Kropka przy zegarze sygnalizuje historię powiadomień.
  ✅ **Ekran blokady** `luna-lock`: overlay `wlr-layer-shell` z klawiaturą wyłączną,
  wspólny dla wszystkich monitorów; hasło przez PAM (`unix_chkpwd`, z `pam_faillock`).
  Restart/wyłączenie
  w menu sesji idą przez `systemctl` (poprzednie `loginctl reboot`/`poweroff`
  nie istnieją i dlatego nic nie robiły).
- **Luna Settings** (`apps/luna-settings`) — centrum ustawień środowiska i systemu
  (wygląd, język, dźwięk, ekrany, zasilanie, powiadomienia, informacje o systemie):
  pierwsza wersja działa; plan i zakres w **[`docs/settings.md`](settings.md)**.
- **Luna Time** (`apps/luna-clock`) — zegar, minutnik, stoper, strefy czasowe
  i kalendarz z wydarzeniami, świętami offline i automatycznym motywem;
  panel czyta ten sam plik wydarzeń i otwiera aplikację na wybranym dniu.
  Po zamknięciu aplikacji działający minutnik/stoper trafia do **widgetu pod paskiem**
  (`active.conf` + `luna::clock_widget`), co jest pierwszym krokiem do systemu widgetów.
  Szczegóły i zasady prywatności: **[`docs/clock.md`](clock.md)**.
- **Luna Calculator** (`apps/luna-calculator`) — kalkulator standardowy i naukowy
  z lokalnym parserem wyrażeń, trybami `DEG`/`RAD`, podglądem wyniku i obsługą
  klawiatury. Szczegóły: **[`docs/calculator.md`](calculator.md)**.

## Później (poza MVP)
- **Pakiety ikon** (kolejny krok razem z centrum ustawień): manifest `icons.toml`
  (`id`, `name`, `version`, `license`, mapowanie nazw symbolicznych → pliki SVG/PNG),
  instalacja przez rozpakowanie do `~/.local/share/luna/icons/<id>/` (bez wykonywania
  kodu; limity rozmiaru i walidacja ścieżek), rasteryzacja SVG **przy instalacji** do
  cache PNG (żeby sesja nie ciągnęła parsera SVG), wybór aktywnego pakietu i podgląd
  w ustawieniach oraz fallback do wbudowanego `IconName`.
- Dostępność AT-SPI, IME, drag & drop, animacje, backend GPU, mini-CSS dla motywów.
- Renderer: ✅ **klip obejmuje tekst** (`DrawCommand::Text` respektuje `ClipRect`) — naprawione,
  `ScrollView` i inne przewijane widoki przycinają też napisy.

## Inwentarz widgetów (z makiet → moduł docelowy)

| Widget | Moduł | Makieta |
|---|---|---|
| Window + CSD HeaderBar | `libluna-adwaita` | obie |
| WindowControls `— □ ✕` | `libluna-adwaita` | obie |
| MenuButton + Popover (burger) | `libluna-widgets` | obie |
| TabBar / ViewSwitcher | `libluna-widgets` | Settings, Files |
| BottomSheet | `libluna-widgets` | Settings, Files |
| Pager (karuzela stron) | `libluna-widgets` | (przeglądarka, onboarding) |
| Sidebar (sekcje, wiersze) | `libluna-adwaita` | obie |
| PathBar (okruszki) | `libluna-widgets` | Files |
| Entry (pole tekstowe) | `libluna-widgets` | Settings, Files |
| SearchEntry / SearchBar | `libluna-widgets` | Files |
| GridView / ListView | `libluna-widgets` (`ItemView`) | Files |
| ScrollView | `libluna-widgets` | obie |
| Card + ActionRow | `libluna-widgets` | Settings |
| Switch | `libluna-widgets` | Settings |
| Slider (+ etykieta %) | `libluna-widgets` | Settings |
| DropDown | `libluna-widgets` | Settings |
| Button (pill/suggested/flat) | `libluna-widgets` | Settings |
| Stepper / Check / Radio | `libluna-widgets` | Files (popover) |
| Toast | `libluna-widgets` | Settings, Files |
| Avatar / ShortcutLabel | `libluna-widgets` | Settings |
| ToggleGroup / SplitButton | `libluna-widgets` | Settings, Files |
| Row (switch/combo/expander/entry/spin/button) | `libluna-widgets` | Settings, Files |
| PreferencesGroup / PreferencesPage | `libluna-widgets` | Settings |
| Dialog / AlertDialog / AboutDialog / ShortcutsDialog / PreferencesDialog | `libluna-widgets` | obie |
| NavigationView / NavigationSplitView / OverlaySplitView / Sidebar | `libluna-widgets` | Files |
| ToolbarView / WindowTitle / Clamp / WrapBox / BreakpointBin / Bin | `libluna-widgets` | obie |
| Banner | `libluna-widgets` | Files, Settings |
| Spinner / Tooltip | `libluna-widgets` | obie |
| StatusBar / bottom info | `libluna-widgets` | obie |
| StatusPage (pusty stan) | `libluna-widgets` | Files |

## Bezpieczeństwo i prywatność (`luna-security`)

✅ **Monitor i strażnik uprawnień**: daemon wykrywa użycie mikrofonu/kamery
(PipeWire + `/proc/<pid>/fd`) i publiczne połączenia sieciowe, pokazuje ikony
na panelu i prosi o zgodę modalem w powłoce; decyzje zapisuje w
`~/.config/luna/security.conf`.
✅ **Egzekwowanie („Mjolnir”)**: `deny` odcina sieć (cgroup v2 + `nftables`),
niszczy i wycisza strumienie PipeWire, a bezpośredni dostęp do urządzenia kończy
`SIGKILL`; opcjonalny `freeze_on_ask` wstrzymuje proces na czas prośby.
✅ **Włącznik systemowy**: `/etc/luna/security.enabled`, przełącznik w
**Ustawienia → Prywatność i bezpieczeństwo** (hasło administratora) oraz
`luna-security set-enabled on|off`.
✅ **Luna Tasks → Prywatność**: podgląd aktywności i decyzji `luna-security`
w menedżerze zadań (`Ctrl+P`).
CLI: `luna-security status/pending/allow/deny/reset/log/scan/watch/set-enabled`.
Szczegóły: [`docs/security.md`](security.md).

## Kompozytor (Selene)

Status protokołów Waylanda (co działa, czego brakuje i w jakiej kolejności dodajemy)
opisuje **[`docs/compositor.md`](compositor.md)**.

## Kryterium „gotowca” (Definition of Done dla MVP)
Odtworzenie **obu makiet** (Settings i Files) wyłącznie na libLunie, bez GTK4, z jasnym i
ciemnym motywem, uruchamialne na kompozytorze Selene, w rozsądnym rozmiarze binarki
i zużyciu pamięci względem odpowiedników GTK4.
