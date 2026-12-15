//! Pojedyncze okno Wayland (`xdg-shell`) z buforem `wl_shm`, wejściem i pętlą zdarzeń.
//!
//! Kontrakt: [`run`] otwiera okno i woła domknięcie rysujące. Domknięcie otrzymuje
//! [`Frame`], który daje dostęp do sceny, motywu, silnika tekstu oraz **zdarzeń wejścia**
//! od ostatniej klatki. Motywem steruje się z poziomu domknięcia przez
//! [`Frame::set_preference`] i [`Frame::set_accent`] (zmiana jest natychmiast odzwierciedlona
//! i zapisana).
//!
//! Dekoracje są po stronie klienta (CSD) — rysujemy własny HeaderBar.

use std::cell::RefCell;
use std::error::Error;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

use libluna_core::{
    Accent, ButtonState, Color, Event, IconSettings, KeyEvent, Modifiers, Point, PointerButton,
    PointerEvent, Rect, ScrollEvent, Size, Theme, ThemePreference, ThemeSettings, WindowEvent,
};
use libluna_render::{
    diff_bounds, diff_bounds_in, gpu::GpuRenderer, DamageRect, Renderer, Scene, SoftwareRenderer,
    TextEngine,
};

use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopHandle};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::csd_frame::WindowState;
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self as fractional_scale, WpFractionalScaleV1},
};
use smithay_client_toolkit::reexports::protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1,
    zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1,
};
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use smithay_client_toolkit::reexports::protocols::xdg::shell::client::xdg_toplevel;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    data_device_manager::{
        data_device::{DataDevice, DataDeviceData, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer, SelectionOffer},
        data_source::{CopyPasteSource, DataSourceHandler, DragSource},
        DataDeviceManagerState, ReadPipe, WritePipe,
    },
    delegate_compositor, delegate_data_device, delegate_keyboard, delegate_layer, delegate_output,
    delegate_pointer, delegate_primary_selection, delegate_registry, delegate_seat, delegate_shm,
    delegate_simple, delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    primary_selection::{
        device::{
            PrimarySelectionDevice, PrimarySelectionDeviceData, PrimarySelectionDeviceHandler,
        },
        selection::{PrimarySelectionSource, PrimarySelectionSourceHandler},
        PrimarySelectionManagerState,
    },
    registry::{ProvidesRegistryState, RegistryState, SimpleGlobal},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent as SctkKeyEvent, KeyboardHandler, Keysym, Modifiers as KbModifiers},
        pointer::{AxisScroll, PointerEvent as SctkPointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{
        slot::{Buffer, SlotPool},
        Shm, ShmHandler,
    },
};
use wayland_client::{
    delegate_noop,
    globals::registry_queue_init,
    protocol::{
        wl_data_device::WlDataDevice,
        wl_data_device_manager::DndAction,
        wl_data_source::WlDataSource,
        wl_keyboard, wl_output, wl_pointer, wl_region, wl_seat, wl_shm,
        wl_surface::{self, WlSurface},
    },
    Connection, Dispatch, Proxy, QueueHandle,
};

/// Minimalny odstęp między klatkami wywołanymi **wyłącznie** ruchem kursora.
/// Bez tego każdy ruch myszy (setki zdarzeń/s) wysyłałby cały bufor 1920×680.
const MOTION_FRAME: Duration = Duration::from_millis(12);

/// Maksymalne tempo prezentacji powłoki (~60 Hz). Bez tego pętla potrafiła wysłać
/// kilkaset buforów na sekundę: każde wybudzenie przez `wl_buffer.release` kończyło się
/// kolejnym `commit`, a kompozytor dopiero co zwolnił bufor. Powłoka paliła CPU, a obraz
/// i tak nie był szybszy niż odświeżanie monitora.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Domknięcie rysujące jedną klatkę (łącznie z obsługą zdarzeń).
type RenderFn = dyn for<'a> FnMut(&mut Frame<'a>);

/// Uchwyt do wybudzania pętli zdarzeń z innego wątku.
///
/// Używany np. przez powłokę po odebraniu powiadomienia D-Bus: [`WakeHandle::wake`]
/// sprawia, że okno zostanie przerysowane, mimo że nie było żadnego zdarzenia wejścia.
#[derive(Clone)]
pub struct WakeHandle {
    ping: calloop::ping::Ping,
}

impl WakeHandle {
    /// Budzi pętlę zdarzeń (bezpieczne z dowolnego wątku).
    pub fn wake(&self) {
        self.ping.ping();
    }

    /// Uchwyt bez podłączonej pętli — dla testów i trybów headless.
    #[doc(hidden)]
    pub fn detached() -> Self {
        let (ping, _source) = calloop::ping::make_ping().expect("calloop ping");
        Self { ping }
    }
}

/// Konfiguracja okna.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub title: String,
    pub app_id: String,
    pub initial_size: (u32, u32),
    pub settings: ThemeSettings,
    /// Czy system zgłasza tryb ciemny (dla preferencji `System`).
    pub system_dark: bool,
    /// Gdy ustawione — zamiast okna `xdg-shell` tworzymy powierzchnię `wlr-layer-shell`
    /// (panel/dock/tło). To tryb używany przez powłokę Luna.
    pub layer: Option<LayerConfig>,
    /// Przezroczyste tło powierzchni (dla paneli/OSD warstwowych).
    pub transparent: bool,
    /// Czy `Escape` ma zamykać aplikację. Domyślnie **nie** — aplikacja,
    /// która naprawdę chce takiego skrótu, musi go jawnie włączyć.
    ///
    /// Dzięki temu Esc może służyć do zamykania menu, anulowania operacji
    /// albo po prostu trafić do pola tekstowego/terminala, zamiast kończyć proces.
    pub escape_to_exit: bool,
    /// Czy tekst ma być rysowany fontem o stałej szerokości (terminal, edytor kodu).
    pub monospace: bool,
    /// Włącza `Event::ClipboardChanged` przy każdej zmianie selekcji w `wl_data_device`.
    pub watch_clipboard: bool,
}

/// Region wejścia powierzchni.
///
/// `Auto` pozwala kompozytorowi wyliczyć region z kanału alfa (panele) — kliknięcia
/// w przezroczyste części przechodzą do okien pod spodem. `Rects` ustawia jawny region;
/// powłoka używa go, by przy otwartym popupie przechwycić **wszystkie** kliknięcia
/// i zamknąć popup także po kliknięciu poza jego obrysem.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum InputRegion {
    #[default]
    Auto,
    Rects(Vec<Rect>),
}

/// Konfiguracja powierzchni warstwowej (`wlr-layer-shell`).
#[derive(Debug, Clone)]
pub struct LayerConfig {
    /// Przestrzeń nazw (np. „luna-panel”).
    pub namespace: String,
    /// Warstwa rysowania.
    pub layer: Layer,
    /// Kotwice krawędzi (np. `TOP|LEFT|RIGHT` = pasek na całą szerokość).
    pub anchor: Anchor,
    /// Rozmiar (0 = wybierze kompozytor/klient).
    pub size: (u32, u32),
    /// Marginesy: góra, prawa, dół, lewa.
    pub margin: (i32, i32, i32, i32),
    /// Strefa wyłączna (zarezerwowane miejsce; 0 = brak).
    pub exclusive_zone: i32,
    /// Czy panel przyjmuje fokus klawiatury na żądanie.
    pub keyboard: bool,
    /// Czy powierzchnia przejmuje klawiaturę **wyłącznie** (ekran blokady).
    ///
    /// `true` ustawia `KeyboardInteractivity::Exclusive` i pozwala kompozytorowi
    /// nadać fokus od razu po zmapowaniu, bez kliknięcia.
    pub keyboard_exclusive: bool,
}

impl LayerConfig {
    /// Pasek na górnej krawędzi, na całą szerokość, o zadanej grubości.
    pub fn top_panel(namespace: impl Into<String>, thickness: u32, exclusive: bool) -> Self {
        Self {
            namespace: namespace.into(),
            layer: Layer::Top,
            anchor: Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
            size: (0, thickness),
            margin: (0, 0, 0, 0),
            exclusive_zone: if exclusive { thickness as i32 } else { 0 },
            keyboard: true,
            keyboard_exclusive: false,
        }
    }

    /// Panel nakładkowy (OSD/notyfikacje) na środku, bez strefy wyłącznej.
    pub fn overlay(namespace: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            namespace: namespace.into(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP,
            size: (width, height),
            margin: (24, 0, 0, 0),
            exclusive_zone: 0,
            keyboard: false,
            keyboard_exclusive: false,
        }
    }

    /// Powierzchnia „chrome”: pasek o grubości `bar` plus przezroczysty obszar pod nim
    /// (na OSD i powiadomienia). Strefa wyłączna obejmuje tylko pasek.
    /// Gdy `total == 0`, powierzchnia rozciąga się na cały monitor (`Anchor::BOTTOM`).
    pub fn top_chrome(namespace: impl Into<String>, bar: u32, total: u32) -> Self {
        let anchor = if total == 0 {
            Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        } else {
            Anchor::TOP | Anchor::LEFT | Anchor::RIGHT
        };
        Self {
            namespace: namespace.into(),
            layer: Layer::Top,
            anchor,
            size: (0, total),
            margin: (0, 0, 0, 0),
            exclusive_zone: bar as i32,
            keyboard: true,
            keyboard_exclusive: false,
        }
    }

    /// Powierzchnia „chrome” przy dolnej krawędzi (pasek + obszar nad nim).
    pub fn bottom_chrome(namespace: impl Into<String>, bar: u32, total: u32) -> Self {
        let anchor = if total == 0 {
            Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        } else {
            Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        };
        Self {
            namespace: namespace.into(),
            layer: Layer::Top,
            anchor,
            size: (0, total),
            margin: (0, 0, 0, 0),
            exclusive_zone: bar as i32,
            keyboard: true,
            keyboard_exclusive: false,
        }
    }

    /// Powierzchnia „chrome” przy lewej krawędzi (pionowy pasek + obszar po prawej).
    pub fn left_chrome(namespace: impl Into<String>, bar: u32, total: u32) -> Self {
        let anchor = if total == 0 {
            Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        } else {
            Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM
        };
        Self {
            namespace: namespace.into(),
            layer: Layer::Top,
            anchor,
            size: (total, 0),
            margin: (0, 0, 0, 0),
            exclusive_zone: bar as i32,
            keyboard: true,
            keyboard_exclusive: false,
        }
    }

    /// Powierzchnia „chrome” przy prawej krawędzi (pionowy pasek + obszar po lewej).
    pub fn right_chrome(namespace: impl Into<String>, bar: u32, total: u32) -> Self {
        let anchor = if total == 0 {
            Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        } else {
            Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM
        };
        Self {
            namespace: namespace.into(),
            layer: Layer::Top,
            anchor,
            size: (total, 0),
            margin: (0, 0, 0, 0),
            exclusive_zone: bar as i32,
            keyboard: true,
            keyboard_exclusive: false,
        }
    }

    /// Tło pulpitu: pełnoekranowa powierzchnia **pod oknami**, bez rezerwacji
    /// miejsca i bez fokusu klawiatury.
    ///
    /// Klient rysuje tylko ikony (resztę zostawia przezroczystą), więc tapeta
    /// kompozytora pozostaje widoczna. `size = (0, 0)` oznacza „rozciągnij na
    /// całe wyjście” — rozmiar przychodzi w `configure`.
    pub fn background(namespace: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            layer: Layer::Background,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            size: (0, 0),
            margin: (0, 0, 0, 0),
            exclusive_zone: 0,
            keyboard: false,
            keyboard_exclusive: false,
        }
    }

    /// Pełnoekranowa powierzchnia blokady (overlay, wszystkie krawędzie,
    /// klawiatura wyłączna). Kompozytor nadaje jej fokus od razu po zmapowaniu.
    pub fn lock_screen(namespace: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            size: (0, 0),
            margin: (0, 0, 0, 0),
            exclusive_zone: 0,
            keyboard: true,
            keyboard_exclusive: true,
        }
    }
}

impl AppConfig {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            app_id: "eu.paganlinux.Luna.Demo".to_owned(),
            initial_size: (900, 560),
            settings: ThemeSettings::default(),
            system_dark: false,
            layer: None,
            transparent: false,
            escape_to_exit: false,
            monospace: false,
            watch_clipboard: false,
        }
    }

    /// Tworzy powierzchnię warstwową zamiast zwykłego okna.
    pub fn layer(mut self, layer: LayerConfig) -> Self {
        self.layer = Some(layer);
        self
    }

    /// Przezroczyste tło (panel/OSD warstwowy).
    pub fn transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    pub fn app_id(mut self, app_id: impl Into<String>) -> Self {
        self.app_id = app_id.into();
        self
    }

    pub fn initial_size(mut self, width: u32, height: u32) -> Self {
        self.initial_size = (width, height);
        self
    }

    pub fn settings(mut self, settings: ThemeSettings) -> Self {
        self.settings = settings;
        self
    }

    pub fn system_dark(mut self, dark: bool) -> Self {
        self.system_dark = dark;
        self
    }

    /// Włącza/wyłącza zamykanie aplikacji klawiszem `Escape`.
    ///
    /// Domyślnie wyłączone. Włączaj tylko w narzędziach, w których Esc
    /// naprawdę ma zakończyć program.
    pub fn escape_to_exit(mut self, enabled: bool) -> Self {
        self.escape_to_exit = enabled;
        self
    }

    /// Włącza font o stałej szerokości (terminal, edytor kodu).
    pub fn monospace(mut self, enabled: bool) -> Self {
        self.monospace = enabled;
        self
    }

    /// Włącza powiadomienia o zmianie schowka (`Event::ClipboardChanged`).
    pub fn watch_clipboard(mut self, watch: bool) -> Self {
        self.watch_clipboard = watch;
        self
    }
}

/// Akcje okna zgłaszane przez aplikację (przez [`Frame::close`] itd.).
#[derive(Debug, Clone, Default)]
pub struct WindowActions {
    pub close: bool,
    pub minimize: bool,
    pub toggle_maximize: bool,
    /// Żądanie rozpoczęcia przeciągania okna (klient przesuwa je przez kompozytor).
    pub move_requested: bool,
    /// Żądanie zmiany rozmiaru; bitmaska: 1 = góra, 2 = dół, 4 = lewo, 8 = prawo.
    pub resize_requested: Option<u8>,
    /// Tekst do umieszczenia w systemowym schowku (`wl_data_device`).
    pub clipboard: Option<String>,
    /// Pliki do przeciągnięcia poza aplikację (Wayland DnD, `text/uri-list`).
    pub drag: Option<Vec<PathBuf>>,
    /// Prośba o odczyt schowka; wynik przyjdzie jako [`Event::Paste`].
    pub paste_requested: bool,
    /// Tekst do selekcji pierwotnej (`zwp_primary_selection_v1`, middle-click).
    pub primary: Option<String>,
    /// Prośba o odczyt selekcji pierwotnej; wynik jako [`Event::Paste`].
    pub primary_paste: bool,
    /// Nowy tytuł okna (dla `xdg_toplevel`); używane przy zmianie języka.
    pub title: Option<String>,
}

/// Kontekst rysowania i obsługi zdarzeń przekazywany do domknięcia aplikacji.
///
/// Scena jest w pikselach **logicznych**; [`Frame::scale`] mówi, ile pikseli
/// fizycznych przypada na jednostkę. Zdarzenia z [`Frame::events`] dotyczą okresu
/// od poprzedniej klatki.
pub struct Frame<'a> {
    /// Scena w pikselach **logicznych**. Platforma czyści ją przed każdym wywołaniem
    /// domknięcia (aplikacja rysuje całą klatkę od zera — nie musi wołać `clear`).
    pub scene: &'a mut Scene,
    /// Rozwiązany motyw (jasny/ciemny + akcent) dla bieżącej klatki.
    pub theme: Theme,
    pub text: &'a TextEngine,
    pub size: Size,
    pub scale: f64,
    /// Zdarzenia wejścia od poprzedniej klatki.
    pub events: &'a [Event],
    /// Czas od poprzedniej klatki (sekundy) — dla animacji (`advance(dt, …)`).
    pub dt: f64,
    settings: &'a mut ThemeSettings,
    actions: &'a mut WindowActions,
    frame_requested: &'a mut bool,
    /// Termin kolejnej klatki (np. zegar), niezależny od animacji.
    frame_deadline: &'a mut Option<Instant>,
    motion_redraw: &'a mut bool,
    input_region: &'a RefCell<InputRegion>,
    system_dark: bool,
    /// Uchwyt do wybudzania pętli z innego wątku (np. po powiadomieniu D-Bus).
    waker: WakeHandle,
}

impl Frame<'_> {
    /// Prosi o ponowne rozwiązanie motywu (np. po zmianie ustawień dostępności).
    pub fn reload_theme(&mut self) {
        self.settings.touch();
    }

    /// Prosi o zmianę tytułu okna. Ma sens tylko dla zwykłych okien
    /// (`xdg_toplevel`); powierzchnie warstwowe nie mają tytułu w taskbarze.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.actions.title = Some(title.into());
    }

    /// Prosi o zamknięcie okna.
    pub fn close(&mut self) {
        self.actions.close = true;
    }

    /// Prosi o zminimalizowanie okna.
    pub fn minimize(&mut self) {
        self.actions.minimize = true;
    }

    /// Przełącza maksymalizację okna.
    pub fn toggle_maximize(&mut self) {
        self.actions.toggle_maximize = true;
    }

    /// Rozpoczyna przeciąganie okna. Wywołaj przy wciśnięciu lewego przycisku na
    /// własnym pasku tytułu (CSD) — dalszy ruch wykonuje już kompozytor, więc okno
    /// nie „ucieka” względem kursora i działa też poza jego powierzchnią.
    ///
    /// Ma sens tylko dla zwykłych okien (`xdg_toplevel`), nie dla powierzchni
    /// warstwowych.
    pub fn begin_move(&mut self) {
        self.actions.move_requested = true;
    }

    /// Rozpoczyna zmianę rozmiaru okna z podanej krawędzi/rogu.
    ///
    /// `edges` to bitmaska: 1 = góra, 2 = dół, 4 = lewo, 8 = prawo (jak w xdg-shell).
    pub fn begin_resize(&mut self, edges: u8) {
        if edges & 0xf != 0 {
            self.actions.resize_requested = Some(edges & 0xf);
        }
    }

    /// Kopiuje tekst do systemowego schowka (`wl_data_device`, `text/plain`).
    ///
    /// Schowek jest ustawiany po zakończeniu klatki, z serialem ostatniego
    /// zdarzenia wejścia — dlatego wywołuj to w reakcji na kliknięcie lub klawisz.
    pub fn copy_to_clipboard(&mut self, text: impl Into<String>) {
        self.actions.clipboard = Some(text.into());
    }

    /// Prosi o odczyt systemowego schowka.
    ///
    /// Odczyt idzie w tle (nie blokuje klatki); wynik wraca jako
    /// [`Event::Paste`](libluna_core::Event::Paste) w jednej z kolejnych klatek.
    pub fn paste_from_clipboard(&mut self) {
        self.actions.paste_requested = true;
    }

    /// Ustawia tekst selekcji pierwotnej (X11 PRIMARY, middle-click).
    pub fn copy_to_primary(&mut self, text: impl Into<String>) {
        self.actions.primary = Some(text.into());
    }

    /// Prosi o odczyt selekcji pierwotnej; wynik wraca jako [`Event::Paste`].
    pub fn paste_from_primary(&mut self) {
        self.actions.primary_paste = true;
    }

    /// Rozpoczyna przeciąganie plików **poza aplikację** (Wayland DnD).
    ///
    /// Odbiorca (przeglądarka, inny menedżer plików, edytor) dostaje listę
    /// `text/uri-list` z absolutnymi ścieżkami (`file://…`) oraz `text/plain`
    /// z samymi ścieżkami. Kompozytor przejmuje wskaźnik do końca przeciągania,
    /// więc wywołaj to w reakcji na ruch po wciśnięciu przycisku.
    ///
    /// Upuszczenie w innym oknie nie zmienia plików w tej aplikacji — decyzję
    /// „przenieś czy kopiuj” podejmuje odbiorca (oferujemy `copy` i `move`).
    pub fn start_file_drag(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.actions.drag = Some(paths);
        }
    }

    /// Czas od poprzedniej klatki w sekundach (do kroku animacji).
    pub fn delta_time(&self) -> f64 {
        self.dt
    }

    /// Prosi o kolejną klatkę — używane, gdy trwa animacja (utrzymuje płynność).
    /// Dopóki aplikacja nie zawoła tej metody, okno odświeża się tylko na zdarzenia.
    pub fn request_frame(&mut self) {
        *self.frame_requested = true;
    }

    /// Prosi o klatkę po `delay` — np. zegar w panelu albo okresowe sprawdzanie stanu.
    /// Jeśli termin jest już ustawiony wcześniej, zostaje zachowany.
    pub fn request_frame_after(&mut self, delay: Duration) {
        let deadline = Instant::now() + delay;
        match *self.frame_deadline {
            Some(current) if current <= deadline => {}
            _ => *self.frame_deadline = Some(deadline),
        }
    }

    /// Włącza/wyłącza odświeżanie na **sam ruch wskaźnika** (np. podświetlenie pod
    /// kursorem w launcherze). Domyślnie wyłączone dla powierzchni warstwowych, bo
    /// ruch myszy potrafi wysyłać setki zdarzeń na sekundę i wywoływać lawinę
    /// commitów buforów. Powłoka włącza to tylko, gdy otwarte jest menu/launcher.
    pub fn set_motion_redraw(&mut self, on: bool) {
        *self.motion_redraw = on;
    }

    /// Czy włączone jest odświeżanie na ruch wskaźnika.
    pub fn motion_redraw(&self) -> bool {
        *self.motion_redraw
    }

    /// Ustawia region wejścia powierzchni (patrz [`InputRegion`]). Zmiana jest
    /// zastosowana przy najbliższym `commit` (czyli w tej samej klatce).
    ///
    /// Metoda bierze `&self`, bo powłoka wywołuje ją, trzymając już wypożyczone
    /// `frame.text`/`frame.events`.
    pub fn set_input_region(&self, region: InputRegion) {
        *self.input_region.borrow_mut() = region;
    }
    /// Bieżące ustawienia wyglądu (kopia).
    pub fn settings(&self) -> ThemeSettings {
        self.settings.clone()
    }

    /// Mierzy tekst w pikselach logicznych (szerokość i wysokość).
    pub fn measure_text(&self, text: &str, size: f64, weight: u16) -> Size {
        self.text.measure(text, size, weight)
    }

    /// Bieżąca preferencja trybu.
    pub fn preference(&self) -> ThemePreference {
        self.settings.preference()
    }

    /// Ustawia preferencję trybu (auto/jasny/ciemny); zmiana jest zapisywana.
    pub fn set_preference(&mut self, preference: ThemePreference) {
        self.settings.set_preference(preference);
        let _ = self.settings.save();
    }

    /// Bieżący kolor akcentu.
    pub fn accent(&self) -> Accent {
        self.settings.accent()
    }

    /// Ustawia kolor akcentu; zmiana jest zapisywana.
    pub fn set_accent(&mut self, accent: Accent) {
        self.settings.set_accent(accent);
        let _ = self.settings.save();
    }

    /// Nazwa wybranego stylu (instalowanego z pliku), jeśli ustawiona.
    pub fn style(&self) -> Option<&str> {
        self.settings.style()
    }

    /// Ustawia styl (instalowany z pliku); zapisuje i przerysowuje.
    pub fn set_style(&mut self, style: Option<String>) {
        self.settings.set_style(style);
        let _ = self.settings.save();
    }

    /// Czy system zgłasza tryb ciemny.
    pub const fn system_dark(&self) -> bool {
        self.system_dark
    }

    /// Uchwyt do wybudzania pętli zdarzeń z innego wątku.
    pub fn waker(&self) -> WakeHandle {
        self.waker.clone()
    }
}

/// Otwiera okno i uruchamia pętlę zdarzeń, wołając `render` przy każdej potrzebie
/// odświeżenia (start, zmiana rozmiaru/skali, zdarzenia wejścia, zmiana motywu).
///
/// Funkcja wraca, gdy okno zostanie zamknięte przez użytkownika, `Frame::close`
/// albo aplikację, która jawnie włączyła [`AppConfig::escape_to_exit`].
/// Ustawia `WAYLAND_DISPLAY`, gdy go brak (terminal uruchomiony w sesji X11).
///
/// Kolejność: zmienna → marker Selene (`luna-wayland`) → `wayland-0`/`wayland-1`.
/// Dzięki temu `luna-files`, `luna-demo` i inne aplikacje libLuny działają także
/// z terminala odziedziczonego po X11, gdzie `WAYLAND_DISPLAY` nie jest ustawione.
fn ensure_wayland_display() -> Result<(), Box<dyn Error>> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
        return Ok(());
    }
    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .ok_or("brak XDG_RUNTIME_DIR i WAYLAND_DISPLAY — uruchom aplikację w sesji Luny")?;

    let mut names: Vec<String> = Vec::new();
    if let Ok(name) = std::fs::read_to_string(rt.join("luna-wayland")) {
        let name = name.trim().to_owned();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names.push("wayland-0".to_owned());
    names.push("wayland-1".to_owned());

    for name in names {
        let path = if name.starts_with('/') {
            std::path::PathBuf::from(&name)
        } else {
            rt.join(&name)
        };
        if path.exists() {
            std::env::set_var("WAYLAND_DISPLAY", &name);
            return Ok(());
        }
    }
    Err(format!(
        "Nie znaleziono kompozytora Wayland (brak WAYLAND_DISPLAY i gniazda w {}). Uruchom aplikację w sesji Luny.",
        rt.display()
    )
    .into())
}

/// Tworzy backend rysowania.
///
/// `LUNA_GPU=1` prosi o GPU; brak EGL/kontekstu **nie może** przewrócić aplikacji,
/// więc spadamy do CPU z jednym czytelnym komunikatem. Domyślnie CPU.
pub(crate) fn new_renderer(monospace: bool, width: u32, height: u32) -> Box<dyn Renderer> {
    let want_gpu = std::env::var("LUNA_GPU")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false);
    if want_gpu {
        let gpu = if monospace {
            GpuRenderer::new_mono(width, height)
        } else {
            GpuRenderer::new(width, height)
        };
        match gpu {
            Ok(r) => {
                if std::env::var("LUNA_STATS").is_ok() {
                    eprintln!("libluna-platform: backend={}", r.name());
                }
                return Box::new(r);
            }
            Err(e) => eprintln!("libluna-platform: GPU niedostępne ({e}) — backend CPU"),
        }
    }
    if monospace {
        Box::new(SoftwareRenderer::new_mono(width, height))
    } else {
        Box::new(SoftwareRenderer::new(width, height))
    }
}

pub fn run<F>(config: AppConfig, render: F) -> Result<(), Box<dyn Error>>
where
    F: for<'a> FnMut(&mut Frame<'a>) + 'static,
{
    // Aplikacje GUI nie mogą kończyć się od Ctrl+C / Ctrl+\ z terminala. Sygnał
    // powinien trafić do procesu w PTY (np. `fish`), a nie do klienta Waylanda.
    // Dziecko PTY w luna-terminal jawnie przywraca SIG_DFL przed `exec`.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGQUIT, libc::SIG_IGN);
    }

    // Klient potrzebuje `XDG_RUNTIME_DIR`, żeby znaleźć gniazdo kompozytora. Menedżer
    // sesji zwykle go ustawia; gdy brak (np. zepsuty pam_systemd), wybieramy wspólny
    // katalog — ten sam co kompozytor — żeby uniknąć `NoCompositor`.
    if let Ok(Some(dir)) = libluna_core::runtime::ensure_runtime_dir() {
        eprintln!("libLuna: XDG_RUNTIME_DIR not set, using {}", dir.display());
    }
    // `wayland-client` **nie** zgaduje nazwy gniazda: bez `WAYLAND_DISPLAY` kończy
    // się `NoCompositor`. Terminale uruchamiane przez powłokę dostają czyste
    // środowisko X11, więc odnajdujemy gniazdo Selene po markerze / `wayland-0`.
    ensure_wayland_display()?;
    let conn = Connection::connect_to_env()?;
    let (globals, event_queue) = registry_queue_init(&conn)?;
    let qh = event_queue.handle();

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();
    WaylandSource::new(conn.clone(), event_queue).insert(loop_handle)?;

    // Wybudzanie pętli z innego wątku (np. powiadomienia z magistrali D‑Bus).
    let (ping, ping_source) = calloop::ping::make_ping()?;
    event_loop
        .handle()
        .insert_source(ping_source, |_, _, app: &mut App| {
            app.needs_redraw = true;
            // Wątek odczytu schowka zakończył pracę — przekaż tekst do aplikacji.
            let pasted = app
                .paste_text
                .lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some(text) = pasted {
                if !text.is_empty() {
                    app.queue(Event::Paste(text));
                }
            }
            // Wątek odczytu upuszczonych plików (`text/uri-list`) zakończył pracę.
            let dropped = app.drop_data.lock().ok().and_then(|mut guard| guard.take());
            if let Some((position, copy, paths)) = dropped {
                app.queue(Event::DragLeave);
                app.queue(Event::Drop {
                    position,
                    paths,
                    copy,
                });
            }
        })?;
    let wake = WakeHandle { ping };

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor unavailable: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm unavailable: {e}"))?;
    // Schowek jest opcjonalny: bez `wl_data_device_manager` reszta UI działa dalej.
    let data_device_manager = DataDeviceManagerState::bind(&globals, &qh).ok();
    // Selekcja pierwotna też — starsze kompozytory jej nie mają.
    let primary_manager = PrimarySelectionManagerState::bind(&globals, &qh).ok();

    // Stan wyjść tworzymy **przed** powierzchnią warstwową — pozwala to wybrać monitor,
    // do którego kotwiczymy panel (`LUNA_OUTPUT=<indeks>`). Dzięki temu każdy monitor ma
    // własną instancję powłoki, a nie kopię tego samego bufora.
    let output_state = OutputState::new(&globals, &qh);
    let chosen_output: Option<wl_output::WlOutput> = std::env::var("LUNA_OUTPUT")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .and_then(|idx| output_state.outputs().nth(idx));

    let surface = compositor.create_surface(&qh);

    // Skalowanie ułamkowe (np. 1.5×): sam `wl_output.scale` jest całkowity, więc bez
    // `wp_fractional_scale_v1` powłoka rysowała w 1×, a kompozytor rozciągał bufor —
    // tekst był rozmyty. Wymagamy obu protokołów naraz: fractional podaje dokładny
    // współczynnik, a viewporter mapuje fizyczny bufor na logiczny rozmiar powierzchni.
    let viewporter = SimpleGlobal::<WpViewporter, 1>::bind(&globals, &qh).ok();
    let fractional_manager =
        SimpleGlobal::<WpFractionalScaleManagerV1, 1>::bind(&globals, &qh).ok();
    let (viewport, fractional_scale) = match (viewporter.as_ref(), fractional_manager.as_ref()) {
        (Some(v), Some(m)) => match (v.get(), m.get()) {
            (Ok(vp), Ok(fs)) => (
                Some(vp.get_viewport(&surface, &qh, ())),
                Some(fs.get_fractional_scale(&surface, &qh, ())),
            ),
            _ => (None, None),
        },
        _ => (None, None),
    };
    // Dwa tryby: zwykłe okno `xdg-shell` (CSD) albo powierzchnia warstwowa (panel/dock).
    let target = match &config.layer {
        Some(layer_cfg) => {
            let layer_shell = LayerShell::bind(&globals, &qh)
                .map_err(|e| format!("wlr-layer-shell unavailable: {e}"))?;
            let ls = layer_shell.create_layer_surface(
                &qh,
                surface,
                layer_cfg.layer,
                Some(layer_cfg.namespace.clone()),
                chosen_output.as_ref(),
            );
            ls.set_anchor(layer_cfg.anchor);
            ls.set_size(layer_cfg.size.0, layer_cfg.size.1);
            ls.set_margin(
                layer_cfg.margin.0,
                layer_cfg.margin.1,
                layer_cfg.margin.2,
                layer_cfg.margin.3,
            );
            ls.set_exclusive_zone(layer_cfg.exclusive_zone);
            ls.set_keyboard_interactivity(if layer_cfg.keyboard_exclusive {
                KeyboardInteractivity::Exclusive
            } else if layer_cfg.keyboard {
                KeyboardInteractivity::OnDemand
            } else {
                KeyboardInteractivity::None
            });
            // Pierwszy commit bez bufora — kompozytor odpowie konfiguracją (docelowy rozmiar).
            ls.commit();
            Target::Layer(ls)
        }
        None => {
            let xdg_shell =
                XdgShell::bind(&globals, &qh).map_err(|e| format!("xdg-shell unavailable: {e}"))?;
            // CSD: sami rysujemy HeaderBar (brak dekoracji serwera).
            let window = xdg_shell.create_window(surface, WindowDecorations::ClientOnly, &qh);
            window.set_title(&config.title);
            window.set_app_id(&config.app_id);
            window.set_min_size(Some((380, 260)));
            // Pierwszy commit bez bufora — kompozytor odpowie konfiguracją.
            window.commit();
            Target::Window(window)
        }
    };

    // Powierzchnia z `size = (0, 0)` dostaje rozmiar dopiero w `configure`;
    // początkowy pool bierzemy z `initial_size`, żeby nie alokować 1×1 piksela.
    let (iw, ih) = match &config.layer {
        Some(l) => (
            if l.size.0 == 0 {
                config.initial_size.0
            } else {
                l.size.0
            }
            .max(1),
            if l.size.1 == 0 {
                config.initial_size.1
            } else {
                l.size.1
            }
            .max(1),
        ),
        None => config.initial_size,
    };
    let pool = SlotPool::new((iw as usize * ih as usize * 4).max(1024), &shm)?;

    // Wybrany zestaw i styl ikon są wspólne dla wszystkich procesów libLuny.
    let icons = IconSettings::load();
    libluna_core::icons::set_active_icon_set(icons.effective_external());
    libluna_core::icons::set_active_icon_theme(icons.theme);

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state,
        shm,
        loop_handle: event_loop.handle(),
        exit: false,
        pool,
        width: iw,
        height: ih,
        scale: 1.0,
        system_dark: config.system_dark,
        system_dark_config: config.system_dark,
        theme_stamp: None,
        window_stamp: None,
        locale_stamp: libluna_i18n::locale_config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        icons_stamp: IconSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        font_stamp: libluna_core::fonts::FontSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        transparent: config.transparent,
        buffer: None,
        buffer_format: None,
        target,
        configured: config.layer.is_none(),
        compositor: compositor.clone(),
        viewport,
        fractional_scale,
        qh: qh.clone(),
        keyboard: None,
        pointer: None,
        seat: None,
        last_serial: 0,
        last_pointer_serial: 0,
        axis_source: None,
        data_device_manager,
        data_device: None,
        clipboard_source: None,
        clipboard_text: None,
        primary_manager,
        primary_device: None,
        primary_source: None,
        primary_text: None,
        drag_source: None,
        drag_paths: None,
        drag_pos: None,
        drag_move: false,
        drop_data: Arc::new(Mutex::new(None)),
        drop_busy: Arc::new(AtomicBool::new(false)),
        conn: conn.clone(),
        paste_text: Arc::new(Mutex::new(None)),
        paste_busy: Arc::new(AtomicBool::new(false)),
        modifiers: Modifiers::NONE,
        renderer: new_renderer(config.monospace, iw, ih),
        last_frame: Vec::new(),
        last_scene: Scene::new(),
        last_scene_key: None,
        settings: config.settings,
        theme_cache: None,
        scene: Scene::new(),
        render: Box::new(render),
        pending_events: Vec::new(),
        needs_redraw: true,
        force_present: false,
        motion_present: false,
        actions: WindowActions::default(),
        frame_requested: false,
        frame_deadline: None,
        motion_redraw: false,
        input_region: RefCell::new(InputRegion::Auto),
        // Domyślnie regionu **nie dotykamy** (okna mają pełny obszar, panele liczą go
        // z alfy). Dopiero jawna zmiana tworzy `wl_region`.
        applied_input_region: Some(InputRegion::Auto),
        stats: std::env::var("LUNA_STATS").is_ok(),
        stat_frames: 0,
        stat_skipped: 0,
        stat_ms_draw: 0.0,
        stat_ms_present: 0.0,
        stat_report: Instant::now(),
        last_tick: Instant::now(),
        last_present: Instant::now() - Duration::from_millis(100),
        maximized: false,
        window_app_id: config.app_id.clone(),
        window_title: config.title.clone(),
        wake,
        escape_to_exit: config.escape_to_exit,
        watch_clipboard: config.watch_clipboard,
    };

    while !app.exit {
        // Gdy trwa animacja (aplikacja prosi o klatki), odświeżamy płynnie (~60 Hz).
        let mut timeout = if app.needs_redraw {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(100)
        };
        // Ruch kursora nie może wysyłać bufora częściej niż ~80 Hz — inaczej setki
        // zdarzeń na sekundę zamieniają powłokę w młynkiem commitów (1–5 FPS).
        if app.needs_redraw && app.motion_only_pending() {
            let since = app.last_present.elapsed();
            if since < MOTION_FRAME {
                timeout = timeout.min(MOTION_FRAME - since);
            }
        }
        // Ogólny limit ~60 Hz: dotyczy też animacji i odpowiedzi na zdarzenia.
        if app.needs_redraw {
            let since = app.last_present.elapsed();
            if since < FRAME_INTERVAL {
                timeout = timeout.min(FRAME_INTERVAL - since);
            }
        }
        // Zaplanowana klatka (np. zegar co kilka sekund) — budzimy pętlę na czas.
        if let Some(deadline) = app.frame_deadline {
            let now = Instant::now();
            if now >= deadline {
                app.frame_deadline = None;
                app.needs_redraw = true;
            } else {
                timeout = timeout.min(deadline - now);
            }
        }
        event_loop.dispatch(timeout, &mut app)?;
        // Motyw/system „auto” mogą zmienić się w innym procesie — sprawdzaj przy każdym
        // przebudzeniu pętli (stat pliku jest tani), żeby zmiana działała też bez zdarzeń.
        app.refresh_appearance();
        if app.needs_redraw && app.configured {
            if app.motion_only_pending() && app.last_present.elapsed() < MOTION_FRAME {
                // Za wcześnie — kolejna iteracja pętli dokończy klatkę.
                continue;
            }
            if app.last_present.elapsed() < FRAME_INTERVAL {
                // Kompozytor nie pokaże szybciej niż monitor i tak; nie zalewajmy go.
                continue;
            }
            app.redraw();
        }
    }
    // Zamknij połączenie Waylanda **przed** powrotem: klient powłoki, który tworzy
    // kolejne okna w jednym procesie (np. agent polkit), nie może zostawiać
    // żywej powierzchni poprzedniego okna. Sam `Drop` tylko kolejkuje
    // `xdg_toplevel.destroy`; bez `flush` kompozytor go nie dostaje.
    drop(app);
    drop(event_loop);
    let _ = conn.flush();
    drop(conn);
    Ok(())
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    #[allow(dead_code)]
    loop_handle: LoopHandle<'static, App>,
    exit: bool,
    pool: SlotPool,
    width: u32,
    height: u32,
    scale: f64,
    system_dark: bool,
    /// Wartość z `AppConfig` (jawny override). Reszta pochodzi z systemu (`auto`).
    system_dark_config: bool,
    /// Znacznik czasu `theme.conf` — wykrywa zmiany motywu w innych procesach.
    theme_stamp: Option<std::time::SystemTime>,
    /// Znacznik czasu `window.conf` — zmiana dekoracji powoduje przemalowanie okna.
    window_stamp: Option<std::time::SystemTime>,
    /// Znacznik czasu `locale.conf` — język zmieniony w Ustawieniach działa od razu.
    locale_stamp: Option<std::time::SystemTime>,
    /// Znacznik czasu `icons.conf` — wybór zestawu ikon działa w całym systemie.
    icons_stamp: Option<std::time::SystemTime>,
    /// Znacznik czasu `font.conf` — czcionka z Ustawień działa bez restartu.
    font_stamp: Option<std::time::SystemTime>,
    /// Czy tło powierzchni ma być przezroczyste (panele/OSD).
    transparent: bool,
    buffer: Option<Buffer>,
    /// Format wybrany dla buforów shm (`Abgr/Xbgr` = bez swizzle; `Argb` = fallback).
    buffer_format: Option<wl_shm::Format>,
    target: Target,
    /// Powierzchnia warstwowa ma sens dopiero po pierwszej konfiguracji.
    configured: bool,
    compositor: CompositorState,
    /// `wp_viewport` — mapuje bufor o rozmiarze fizycznym na logiczny rozmiar powierzchni.
    viewport: Option<WpViewport>,
    /// `wp_fractional_scale_v1` — dokładny (ułamkowy) współczynnik skali powierzchni.
    fractional_scale: Option<WpFractionalScaleV1>,
    /// Kolejka zdarzeń — potrzebna do tworzenia regionów wejścia w trakcie działania.
    qh: QueueHandle<App>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Ostatni `wl_seat` — potrzebny do `xdg_toplevel.move`/`resize`.
    seat: Option<wl_seat::WlSeat>,
    /// Serial ostatniego zdarzenia wejścia (wymagany przez `wl_data_device.set_selection`).
    last_serial: u32,
    /// Serial ostatniego **wciśnięcia wskaźnika** (wymagany przez `move`/`resize`).
    last_pointer_serial: u32,
    /// Ostatnie `axis_source` z `wl_pointer` — sctk dostarcza je w osobnym zdarzeniu
    /// o zerowej wartości, a kolejne `axis` nie powtarza źródła. Bez zapamiętania
    /// nie da się odróżnić rolki od gładzika przy skalowaniu kroku.
    axis_source: Option<wl_pointer::AxisSource>,
    /// Menedżer schowka (może być niedostępny w starym kompozytorze).
    data_device_manager: Option<DataDeviceManagerState>,
    /// Urządzenie schowka dla aktywnego seat.
    data_device: Option<DataDevice>,
    /// Trzymane, dopóki nasza oferta jest aktualną selekcją — inaczej `Drop`
    /// zniszczyłby `wl_data_source` i schowek „umarł” zaraz po skopiowaniu.
    clipboard_source: Option<CopyPasteSource>,
    /// Tekst aktualnie oferowany w schowku (wysyłany na żądanie innej aplikacji).
    clipboard_text: Option<String>,
    /// Menedżer selekcji pierwotnej (opcjonalny).
    primary_manager: Option<PrimarySelectionManagerState>,
    /// Urządzenie selekcji pierwotnej dla aktywnego seat.
    primary_device: Option<PrimarySelectionDevice>,
    /// Źródło PRIMARY musi żyć, dopóki jest bieżącą selekcją.
    primary_source: Option<PrimarySelectionSource>,
    /// Tekst oferowany w selekcji pierwotnej.
    primary_text: Option<String>,
    /// Aktywne źródło przeciągania plików — musi żyć do końca operacji.
    drag_source: Option<DragSource>,
    /// Pliki oferowane w trwającym przeciąganiu.
    drag_paths: Option<Vec<PathBuf>>,
    /// Ostatnia pozycja przeciągania **z innej aplikacji** (dla zdarzenia `Drop`).
    drag_pos: Option<Point>,
    /// Czy kompozytor wybrał przenoszenie (a nie kopiowanie).
    drag_move: bool,
    /// Wynik odczytu `text/uri-list` z upuszczonej oferty.
    drop_data: Arc<Mutex<Option<(Point, bool, Vec<PathBuf>)>>>,
    /// Jeden odczyt upuszczonych danych naraz.
    drop_busy: Arc<AtomicBool>,
    /// Połączenie Waylanda — `flush` po zleceniu odczytu schowka.
    conn: Connection,
    /// Wynik odczytu schowka, przekazywany z wątku do pętli.
    paste_text: Arc<Mutex<Option<String>>>,
    /// Jeden odczyt schowka naraz.
    paste_busy: Arc<AtomicBool>,
    modifiers: Modifiers,
    renderer: Box<dyn Renderer>,
    /// Poprzednia klatka (RGBA8888) — do wyznaczania prostokąta uszkodzenia.
    last_frame: Vec<u8>,
    /// Poprzednio narysowana scena — do pomijania `renderer.draw`, gdy komendy
    /// są identyczne (oszczędza rasteryzację na klatkach „bez zmian”).
    last_scene: Scene,
    /// Rozmiar/skala/tło, dla których `last_scene` jest aktualna.
    last_scene_key: Option<(u32, u32, u64, Color)>,
    settings: ThemeSettings,
    /// Rozwiązany motyw razem ze stylem z pliku; `None` = trzeba przeliczyć.
    theme_cache: Option<Theme>,
    scene: Scene,
    render: Box<RenderFn>,
    pending_events: Vec<Event>,
    needs_redraw: bool,
    /// A pointer enter/leave must reach the screen even on layer surfaces where
    /// plain motion is throttled; otherwise a hover preview could stay visible.
    ///
    /// Wejście/wyjście kursora musi trafić na ekran także na powierzchniach
    /// warstwowych, gdzie zwykły ruch jest dławiony — inaczej podgląd hover
    /// mógłby zostać na ekranie.
    force_present: bool,
    /// A motion event requested a frame while motion redraw was enabled. That
    /// frame must be presented even if the callback disables motion redraw while
    /// rendering it (e.g. the pointer just left the hovered element).
    ///
    /// Zdarzenie ruchu zażądało klatki przy włączonym odświeżaniu na ruch. Taką
    /// klatkę trzeba wysłać, nawet jeśli callback wyłączy odświeżanie w trakcie
    /// rysowania (np. kursor właśnie zjechał z elementu).
    motion_present: bool,
    actions: WindowActions,
    /// Aplikacja poprosiła o kolejną klatkę (animacja w toku).
    frame_requested: bool,
    /// Termin kolejnej klatki zaplanowanej przez aplikację (np. zegar).
    frame_deadline: Option<Instant>,
    /// Czy sam ruch kursora ma wywoływać przerysowanie (patrz [`Frame::set_motion_redraw`]).
    motion_redraw: bool,
    /// Żądany region wejścia powierzchni.
    input_region: RefCell<InputRegion>,
    /// Region faktycznie ustawiony (żeby nie tworzyć nowego `wl_region` co klatkę).
    applied_input_region: Option<InputRegion>,
    /// Diagnostyka (`LUNA_STATS=1`): koszt rysowania i wysyłki bufora.
    stats: bool,
    stat_frames: u64,
    /// Klatki pominięte przez damage lite (identyczne z poprzednią).
    stat_skipped: u64,
    stat_ms_draw: f64,
    stat_ms_present: f64,
    stat_report: Instant,
    /// Znacznik czasu poprzedniej klatki (do liczenia `dt`).
    last_tick: Instant,
    /// Kiedy ostatnio wysłaliśmy bufor (limit klatek na ruch kursora).
    last_present: Instant,
    maximized: bool,
    /// Last window app id and title — used by the minimize fallback.
    ///
    /// Ostatni `app_id` i tytuł okna — używane przez fallback minimalizacji.
    window_app_id: String,
    window_title: String,
    /// Uchwyt wybudzania pętli (np. z wątku D‑Bus).
    wake: WakeHandle,
    /// Czy `Escape` zamyka aplikację (patrz [`AppConfig::escape_to_exit`]).
    escape_to_exit: bool,
    /// Czy nasłuchiwać zmian schowka (`Event::ClipboardChanged`).
    watch_clipboard: bool,
}

/// Powierzchnia docelowa: zwykłe okno albo powierzchnia warstwowa (panel/dock).
enum Target {
    Window(Window),
    Layer(LayerSurface),
}

impl Target {
    fn surface(&self) -> &wl_surface::WlSurface {
        match self {
            Target::Window(w) => w.wl_surface(),
            Target::Layer(l) => l.wl_surface(),
        }
    }

    fn commit(&self) {
        match self {
            Target::Window(w) => w.commit(),
            Target::Layer(l) => l.commit(),
        }
    }
}

/// Asks Selene to minimize this window over its control socket.
///
/// `xdg_toplevel.set_minimized` is version 7, but Selene advertises 6, so a
/// client-side decoration's minimize button uses this fallback instead. The
/// compositor finds the window by app id + title and hides it.
///
/// Prosi Selene o minimalizację tego okna przez gniazdo sterowania. Przycisk
/// minimalizacji w dekoracjach klienta używa tego fallbacku, bo Selene ogłasza
/// xdg-shell 6 (bez `set_minimized` z wersji 7).
fn luna_control_minimize(app_id: &str, title: &str) {
    use std::io::Write;
    let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") else {
        return;
    };
    let path = std::path::Path::new(&runtime).join("luna-control");
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(path) else {
        return;
    };
    let app_id = app_id.replace(['\t', '\n', '\r'], " ");
    let title = title.replace(['\t', '\n', '\r'], " ");
    let _ = writeln!(stream, "minimize\t{app_id}\t{title}");
}

impl App {
    fn queue(&mut self, event: Event) {
        let is_motion = matches!(event, Event::PointerMotion { .. } | Event::PointerLeave);
        let is_layer = matches!(&self.target, Target::Layer(_));
        self.pending_events.push(event);
        // Dla powierzchni warstwowych (np. powłoka luna-shell) sam ruch kursora nie
        // wymusza przerysowania — chyba że aplikacja jawnie o to poprosi
        // ([`Frame::set_motion_redraw`], np. gdy otwarty jest launcher i chcemy
        // podświetlać pozycję pod kursorem). Zapobiega to lawinie commitów buforów
        // 1920x1080 i spadkowi wydajności do 1-5 FPS.
        if !(is_layer && is_motion) || self.motion_redraw {
            self.needs_redraw = true;
            if is_layer && is_motion {
                self.motion_present = true;
            }
        }
    }

    /// Klawisz powtarzany przez SCTK — przekazywany jako `Pressed` z `repeat: true`.
    ///
    /// A key repeated by SCTK's timer, forwarded as `Pressed` with `repeat: true`.
    fn key_repeat(&mut self, event: SctkKeyEvent) {
        self.queue(Event::Key(KeyEvent {
            keysym: u32::from(event.keysym),
            keycode: event.raw_code,
            text: event.utf8.clone(),
            state: ButtonState::Pressed,
            modifiers: self.modifiers,
            repeat: true,
        }));
    }

    /// Wykrywa zmiany motywu zapisane przez inny proces (np. Quick Panel w powłoce)
    /// i aktualizuje stan „system ciemny” dla trybu Auto.
    fn refresh_appearance(&mut self) {
        let stamp = ThemeSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if stamp.is_some() && stamp != self.theme_stamp {
            self.theme_stamp = stamp;
            self.settings = ThemeSettings::load();
            self.theme_cache = None;
            self.needs_redraw = true;
            if self.stats {
                eprintln!("luna-platform: przeładowano motyw z pliku");
            }
        }
        // Zmiana dekoracji okien (`window.conf`) nie wymaga przeliczenia motywu:
        // `HeaderBar` czyta preferencję przy rysowaniu. Wystarczy przemalować okno.
        let window_stamp = libluna_core::WindowSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if window_stamp != self.window_stamp {
            self.window_stamp = window_stamp;
            self.needs_redraw = true;
        }
        let effective = self.system_dark_config || libluna_core::appearance::system_dark();
        if effective != self.system_dark {
            self.system_dark = effective;
            self.theme_cache = None;
            self.needs_redraw = true;
            if self.stats {
                eprintln!("luna-platform: system dark = {effective}");
            }
        }

        // Zestaw ikon wybrany w Ustawieniach jest globalny — ustawiamy go przy starcie
        // i przeładowujemy, gdy `icons.conf` zmieni inny proces.
        let icons_stamp = IconSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if icons_stamp != self.icons_stamp {
            self.icons_stamp = icons_stamp;
            let icons = IconSettings::load();
            libluna_core::icons::set_active_icon_set(icons.effective_external());
            libluna_core::icons::set_active_icon_theme(icons.theme);
            self.needs_redraw = true;
            if self.stats {
                eprintln!(
                    "luna-platform: zestaw ikon = {}",
                    libluna_core::icons::active_icon_set().unwrap_or_else(|| "luna".to_owned())
                );
            }
        }

        // Język zmieniony w Ustawieniach ma działać **w całym systemie** bez restartu
        // aplikacji. Każdy proces libLuny sprawdza `locale.conf` przy przebudzeniu pętli.
        let locale_stamp = libluna_i18n::locale_config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if locale_stamp != self.locale_stamp {
            self.locale_stamp = locale_stamp;
            libluna_i18n::set_locale(libluna_i18n::preferred_locale());
            libluna_i18n::load_catalogs_from_dirs();
            // Nowe procesy uruchomione z tej aplikacji (np. z launchera) mają
            // dziedziczyć nowy język, nawet jeśli sesja wystartowała ze starym.
            libluna_i18n::sync_environment(&libluna_i18n::locale());
            self.needs_redraw = true;
            if self.stats {
                eprintln!(
                    "luna-platform: język = {}",
                    libluna_i18n::locale().language()
                );
            }
        }

        // Czcionka wybrana w Ustawieniach: `font.conf` zmienia się bez restartu
        // aplikacji. Każdy proces libLuny sprawdza plik przy przebudzeniu pętli.
        //
        // Font chosen in Settings: `font.conf` changes without an app restart.
        // Every libLuna process checks the file when the loop wakes up.
        let font_stamp = libluna_core::fonts::FontSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if font_stamp != self.font_stamp {
            self.font_stamp = font_stamp;
            self.renderer.reload_fonts();
            self.needs_redraw = true;
            if self.stats {
                eprintln!("luna-platform: przeładowano czcionki");
            }
        }
    }

    /// Rozwiązuje motyw bieżących ustawień (z ewentualnym stylem z pliku).
    ///
    /// Wynik jest cache'owany, bo `resolve_themed` czyta katalogi stylów i plik
    /// `.theme`; bez tego każda klatka (także panelu) robiłaby I/O.
    fn resolved_theme(&mut self) -> Theme {
        if let Some(theme) = self.theme_cache {
            return theme;
        }
        let theme = self.settings.resolve_themed(self.system_dark);
        self.theme_cache = Some(theme);
        theme
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().clamp(0.0, 0.1);
        self.last_tick = now;

        let events = std::mem::take(&mut self.pending_events);
        self.needs_redraw = false;
        self.actions = WindowActions::default();
        self.frame_requested = false;

        self.settings.clear_dirty();
        let mut theme = self.resolved_theme();
        let t_draw = Instant::now();
        self.render_frame(theme, &events, dt);

        // Jeśli domknięcie zmieniło motyw w trakcie, przerysuj bez zdarzeń.
        let mut guard = 0;
        while self.settings.is_dirty() && guard < 4 {
            self.settings.clear_dirty();
            self.theme_cache = None;
            theme = self.resolved_theme();
            self.render_frame(theme, &[], dt);
            guard += 1;
        }
        if self.settings.is_dirty() {
            self.settings.clear_dirty();
            self.needs_redraw = true;
        }

        let is_layer = matches!(&self.target, Target::Layer(_));
        let motion_only = !events.is_empty()
            && events
                .iter()
                .all(|e| matches!(e, Event::PointerMotion { .. } | Event::PointerLeave));
        // Region wejścia ustawiamy **przed** ewentualnym wczesnym powrotem — zmiana
        // regionu (otwarcie/zamknięcie popupu) musi zostać wysłana do kompozytora.
        let input_changed = self.apply_input_region();
        let force_present = std::mem::take(&mut self.force_present);
        let motion_present = std::mem::take(&mut self.motion_present);
        if is_layer
            && !self.frame_requested
            && !self.motion_redraw
            && motion_only
            && !force_present
            && !motion_present
        {
            // Brak żądania nowej klatki i tylko ruchy myszy — nie wysyłaj bufora do
            // kompozytora. Gdy powłoka prosi o odświeżanie na ruch (`motion_redraw`,
            // otwarty launcher/popup), klatkę jednak wysyłamy — inaczej podświetlenie
            // pod kursorem nie nadążało za myszą.
            if input_changed {
                self.target.commit();
            }
            return;
        }

        let t_present = Instant::now();
        let presented = self.present(input_changed);
        let ms_present = t_present.elapsed().as_secs_f64() * 1000.0;
        self.apply_actions();

        // Diagnostyka (`LUNA_STATS=1`): ile kosztuje rysowanie sceny, a ile wysyłka
        // bufora do kompozytora. To rozstrzyga, czy wąskim gardłem jest powłoka, czy
        // samo `present` (konwersja + `commit`).
        if self.stats {
            self.stat_ms_draw += t_draw.elapsed().as_secs_f64() * 1000.0 - ms_present;
            self.stat_ms_present += ms_present;
            self.stat_frames += 1;
            if !presented {
                self.stat_skipped += 1;
            }
            let secs = self.stat_report.elapsed().as_secs_f64();
            if secs >= 2.0 {
                let n = self.stat_frames.max(1) as f64;
                eprintln!(
                    "luna-platform: {:.1} klatek/s (pominięte {:.1}/s) | rysowanie {:.2} ms, wysyłka {:.2} ms",
                    self.stat_frames as f64 / secs,
                    self.stat_skipped as f64 / secs,
                    self.stat_ms_draw / n,
                    self.stat_ms_present / n
                );
                self.stat_frames = 0;
                self.stat_skipped = 0;
                self.stat_ms_draw = 0.0;
                self.stat_ms_present = 0.0;
                self.stat_report = Instant::now();
            }
        }

        // Aplikacja poprosiła o kolejną klatkę (animacja) — odśwież ponownie.
        if self.frame_requested {
            self.needs_redraw = true;
        }
    }

    /// Wykonuje akcje okna zgłoszone w trakcie klatki.
    fn apply_actions(&mut self) {
        if let Some(text) = self.actions.clipboard.take() {
            self.set_clipboard(text);
        }
        if let Some(paths) = self.actions.drag.take() {
            self.start_file_drag(paths);
        }
        if self.actions.paste_requested {
            self.actions.paste_requested = false;
            // Jesteśmy właścicielem schowka — mamy tekst lokalnie. Odpytywanie
            // własnego źródła przez kompozytor bywa zawodne (część kompozytorów
            // nie wysyła źródłu jego własnej oferty), a to najczęstszy przypadek:
            // kopiuj i wklej w tym samym terminalu.
            let local = self
                .clipboard_source
                .as_ref()
                .and_then(|_| self.clipboard_text.clone());
            match local {
                Some(text) => self.queue(Event::Paste(text)),
                None => self.request_paste(),
            }
        }
        if let Some(text) = self.actions.primary.take() {
            self.set_primary(text);
        }
        if self.actions.primary_paste {
            self.actions.primary_paste = false;
            // Selekcja pierwotna często jest nasza (właśnie zaznaczyliśmy tekst),
            // więc nie ma po co pytać kompozytora.
            let local = self
                .primary_source
                .as_ref()
                .and_then(|_| self.primary_text.clone());
            match local {
                Some(text) => self.queue(Event::Paste(text)),
                None => self.request_primary_paste(),
            }
        }
        if self.actions.close {
            if std::env::var("LUNA_DEBUG_INPUT").is_ok() {
                eprintln!("platform: actions.close → exit");
            }
            self.exit = true;
        }
        let (want_move, want_resize) = (self.actions.move_requested, self.actions.resize_requested);
        if std::env::var("LUNA_DEBUG_INPUT").is_ok() && (want_move || want_resize.is_some()) {
            eprintln!(
                "platform: actions move={want_move} resize={want_resize:?} seat={} target_window={}",
                self.seat.is_some(),
                matches!(&self.target, Target::Window(_))
            );
        }
        if let Target::Window(window) = &self.target {
            if let Some(title) = self.actions.title.take() {
                self.window_title = title.clone();
                window.set_title(&title);
            }
            if self.actions.minimize {
                // `xdg_toplevel.set_minimized` is version 7, but Selene only
                // advertises xdg-shell 6. Sending it would be a protocol error,
                // so ask the compositor over its control socket instead.
                //
                // `xdg_toplevel.set_minimized` jest z wersji 7, a Selene
                // ogłasza xdg-shell 6. Wysłanie go byłoby błędem protokołu,
                // więc prosimy kompozytor przez gniazdo sterowania.
                if window.xdg_toplevel().version() >= 7 {
                    window.set_minimized();
                } else {
                    luna_control_minimize(&self.window_app_id, &self.window_title);
                }
            }
            if self.actions.toggle_maximize {
                self.maximized = !self.maximized;
                if self.maximized {
                    window.set_maximized();
                } else {
                    window.unset_maximized();
                }
            }
            if want_move || want_resize.is_some() {
                if let Some(seat) = self.seat.clone() {
                    let serial = self.last_pointer_serial;
                    if std::env::var("LUNA_DEBUG_INPUT").is_ok() {
                        eprintln!(
                            "platform: move={want_move} resize={want_resize:?} serial={serial}"
                        );
                    }
                    if want_move {
                        window.move_(&seat, serial);
                    } else if let Some(edges) = want_resize {
                        window.resize(&seat, serial, resize_edge(edges));
                    }
                }
            }
        }
    }

    /// Ustawia systemowy schowek przez `wl_data_device`.
    ///
    /// `wl_data_source` musi pozostać żywe, dopóki inne aplikacje mogą czytać
    /// schowek — dlatego trzymamy je w `clipboard_source`, a treść w
    /// `clipboard_text` (wysyłana w [`DataSourceHandler::send_request`]).
    fn set_clipboard(&mut self, text: String) {
        if self.last_serial == 0 {
            return;
        }
        let (Some(manager), Some(device)) = (&self.data_device_manager, &self.data_device) else {
            return;
        };
        let source = manager.create_copy_paste_source(
            &self.qh,
            [
                "text/plain;charset=utf-8",
                "text/plain",
                "UTF8_STRING",
                "STRING",
            ],
        );
        source.set_selection(device, self.last_serial);
        self.clipboard_text = Some(text);
        // Poprzednie źródło zostanie zniszczone dopiero po podmianie — zgodnie z protokołem.
        self.clipboard_source = Some(source);
    }

    /// Ustawia selekcję pierwotną (PRIMARY). Nie wymaga formatów — to zawsze tekst.
    fn set_primary(&mut self, text: String) {
        if self.last_serial == 0 {
            return;
        }
        let (Some(manager), Some(device)) = (&self.primary_manager, &self.primary_device) else {
            return;
        };
        let source = manager.create_selection_source(
            &self.qh,
            [
                "text/plain;charset=utf-8",
                "text/plain",
                "UTF8_STRING",
                "STRING",
            ],
        );
        source.set_selection(device, self.last_serial);
        self.primary_text = Some(text);
        self.primary_source = Some(source);
    }

    /// Rozpoczyna Wayland DnD z listą plików (`text/uri-list`).
    ///
    /// Serial musi pochodzić z wciśnięcia przycisku — bierzemy ostatni zapisany
    /// przycisk wskaźnika. Brak `wl_data_device` (stary kompozytor) oznacza, że
    /// przeciąganie poza okno po prostu nie zadziała.
    fn start_file_drag(&mut self, paths: Vec<PathBuf>) {
        let (Some(manager), Some(device)) = (&self.data_device_manager, &self.data_device) else {
            return;
        };
        if self.last_pointer_serial == 0 {
            return;
        }
        let source = manager.create_drag_and_drop_source(
            &self.qh,
            ["text/uri-list", "text/plain;charset=utf-8", "text/plain"],
            DndAction::Copy | DndAction::Move,
        );
        self.drag_paths = Some(paths);
        source.start_drag(
            device,
            self.target.surface(),
            None,
            self.last_pointer_serial,
        );
        self.drag_source = Some(source);
    }

    /// Wczytuje tekst ze schowka w wątku tła (odpytanie oferty może czekać na źródło).
    fn request_paste(&mut self) {
        if self.paste_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(device) = self.data_device.as_ref().map(|d| d.inner().clone()) else {
            self.paste_busy.store(false, Ordering::SeqCst);
            return;
        };
        let conn = self.conn.clone();
        // Serial ostatniego wejścia jest wymagany przez `wl_data_offer.accept`.
        let serial = self.last_serial;
        let slot = Arc::clone(&self.paste_text);
        let busy = Arc::clone(&self.paste_busy);
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("luna-paste".into())
            .spawn(move || {
                let text = read_clipboard(&device, &conn, serial);
                if let Ok(mut guard) = slot.lock() {
                    *guard = text;
                }
                busy.store(false, Ordering::SeqCst);
                // Wybudź pętlę: wynik trafi do aplikacji jako `Event::Paste`.
                wake.wake();
            });
        if spawned.is_err() {
            self.paste_busy.store(false, Ordering::SeqCst);
        }
    }

    /// To samo dla selekcji pierwotnej (środkowy przycisk myszy).
    fn request_primary_paste(&mut self) {
        if self.paste_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(device) = self.primary_device.as_ref().map(|d| d.inner().clone()) else {
            self.paste_busy.store(false, Ordering::SeqCst);
            return;
        };
        let conn = self.conn.clone();
        let serial = self.last_serial;
        let slot = Arc::clone(&self.paste_text);
        let busy = Arc::clone(&self.paste_busy);
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("luna-primary-paste".into())
            .spawn(move || {
                let text = read_primary(&device, &conn, serial);
                if let Ok(mut guard) = slot.lock() {
                    *guard = text;
                }
                busy.store(false, Ordering::SeqCst);
                wake.wake();
            });
        if spawned.is_err() {
            self.paste_busy.store(false, Ordering::SeqCst);
        }
    }

    fn render_frame(&mut self, theme: Theme, events: &[Event], dt: f64) {
        let (width, height, scale, system_dark) =
            (self.width, self.height, self.scale, self.system_dark);
        let phys_w = (width as f64 * scale).round().max(1.0) as u32;
        let phys_h = (height as f64 * scale).round().max(1.0) as u32;
        self.renderer.resize(phys_w, phys_h);

        // Scena jest wielokrotnego użytku, więc **musi** zostać wyczyszczona przed każdym
        // wywołaniem domknięcia. Bez tego komendy rysowania sumowały się z klatki na
        // klatkę i powłoka zwalniała z każdą sekundą (panel schodził do 1–5 FPS).
        self.scene.clear();
        // Kanarek: gdyby ktoś usunął czyszczenie, build z `debug_assertions` to zgłosi.
        debug_assert!(
            self.scene.is_empty(),
            "scena nie została wyczyszczona przed klatką"
        );

        {
            let App {
                render,
                scene,
                renderer,
                settings,
                actions,
                frame_requested,
                frame_deadline,
                motion_redraw,
                input_region,
                wake,
                ..
            } = self;
            let mut frame = Frame {
                scene,
                theme,
                text: renderer.text_engine(),
                size: Size::new(width as f64, height as f64),
                scale,
                events,
                dt,
                settings,
                actions,
                frame_requested,
                frame_deadline,
                motion_redraw,
                input_region: &*input_region,
                system_dark,
                waker: wake.clone(),
            };
            render(&mut frame);
        }

        // Panele/OSD warstwowe mają przezroczyste tło (widać pulpit pod spodem).
        let bg = if self.transparent {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        } else {
            theme.colors.window_bg
        };

        // Klatka zawierająca wyłącznie ruch kursora, pusta scena i brak żądania klatki:
        // nie ma czego rysować ani wysyłać. Wypełnianie bufora (1920x680 ≈ 5 MB)
        // dla każdego zdarzenia myszy zapychało procesor bez żadnego efektu.
        let motion_only = events
            .iter()
            .all(|e| matches!(e, Event::PointerMotion { .. } | Event::PointerLeave));
        let is_layer = matches!(&self.target, Target::Layer(_));
        if self.transparent
            && is_layer
            && self.scene.is_empty()
            && motion_only
            && !self.frame_requested
        {
            return;
        }

        // Scena identyczna z poprzednią (i ten sam rozmiar/skala/tło) → nie ma po co
        // rasteryzować. `present` i tak pominie commit, ale to oszczędza `draw`.
        let key = (phys_w, phys_h, scale.to_bits(), bg);
        let same_key = self.last_scene_key == Some(key);
        let same = same_key && self.scene.same_as(&self.last_scene);
        if !same {
            // Zawężenie odczytu z GPU: konserwatywny prostokąt różnicy scen.
            // Gdy zmienił się rozmiar, skala albo **tło** (kolor nie jest częścią
            // `Scene`), bierzemy całą klatkę — inaczej zostałby stary obraz.
            let damage = if same_key {
                self.last_scene
                    .damage_bounds(&self.scene, self.renderer.text_engine())
            } else {
                None
            };
            self.renderer.draw_damage(&self.scene, scale, bg, damage);
            std::mem::swap(&mut self.scene, &mut self.last_scene);
            self.last_scene_key = Some(key);
        }
    }

    fn present(&mut self, force_commit: bool) -> bool {
        let (width, height, scale) = (self.width, self.height, self.scale);
        let phys_w = (width as f64 * scale).round().max(1.0) as u32;
        let phys_h = (height as f64 * scale).round().max(1.0) as u32;
        let stride = phys_w as i32 * 4;

        // Damage lite: porównanie z poprzednią klatką pozwala pominąć commit,
        // gdy nic się nie zmieniło, i zawęzić `damage_buffer` do realnego obszaru.
        let pixels = self.renderer.data();
        // Backend mógł odczytać z GPU tylko fragment klatki — wtedy i diff robimy
        // w tym fragmencie (reszta bufora jest identyczna z poprzednią klatką).
        let damage = match self.renderer.last_readback() {
            Some(r) if r.width() < 1.0 || r.height() < 1.0 => None,
            Some(r) => diff_bounds_in(
                &self.last_frame,
                pixels,
                phys_w,
                phys_h,
                readback_region(r, phys_w, phys_h),
            ),
            None => diff_bounds(&self.last_frame, pixels, phys_w, phys_h),
        };
        let Some(damage) = damage else {
            // Klatka identyczna — bez kopiowania i bez nowego bufora. Commit jest
            // potrzebny tylko wtedy, gdy zmienił się inny stan powierzchni (np. region
            // wejścia), bo inaczej zmiana czekałaby do najbliższej zmiany pikseli.
            if force_commit {
                self.target.commit();
            }
            // Aktualizujemy czas, żeby pętla nie próbowała odświeżać w kółko (~60 Hz).
            self.last_present = Instant::now();
            return false;
        };

        // Preferujemy format natywny dla renderera (`RGBA` w pamięci): `Abgr8888`
        // (z alfą, panele) albo `Xbgr8888` (okna nieprzezroczyste). Dzięki temu
        // `present` to zwykły `memcpy`, a nie podmiana R↔B na 5 MB każdą klatkę.
        // Gdy kompozytor ich nie ogłasza — zostaje `Argb8888` + swizzle.
        let format = match self.buffer_format {
            Some(f) => f,
            None => {
                let want = if self.transparent {
                    wl_shm::Format::Abgr8888
                } else {
                    wl_shm::Format::Xbgr8888
                };
                let f = if self.shm.formats().contains(&want) {
                    want
                } else {
                    wl_shm::Format::Argb8888
                };
                self.buffer_format = Some(f);
                if self.stats {
                    eprintln!("luna-platform: format shm {:?}", f);
                }
                f
            }
        };

        let buffer = {
            let mut fresh = false;
            let buffer = self.buffer.get_or_insert_with(|| {
                fresh = true;
                self.pool
                    .create_buffer(phys_w as i32, phys_h as i32, stride, format)
                    .expect("shm buffer allocation")
                    .0
            });
            (buffer, fresh)
        };
        let (buffer, mut fresh) = buffer;

        let canvas = match self.pool.canvas(buffer) {
            Some(canvas) => canvas,
            None => {
                // Kompozytor wciąż trzyma poprzedni bufor — potrzebny drugi (double buffering).
                let (second, canvas) = self
                    .pool
                    .create_buffer(phys_w as i32, phys_h as i32, stride, format)
                    .expect("second shm buffer allocation");
                *buffer = second;
                fresh = true;
                canvas
            }
        };

        let count = (phys_w as usize * phys_h as usize)
            .min(canvas.len() / 4)
            .min(pixels.len() / 4);
        let direct = matches!(format, wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888);
        let rows = (count / phys_w.max(1) as usize) as u32;
        let mut damage = clamp_damage(damage, phys_w, rows);
        // Świeży bufor shm nie zawiera poprzedniej klatki — trzeba skopiować **całość**.
        // Wcześniej kopiowaliśmy tylko damage, więc po przełączeniu buforów (kompozytor
        // trzymał poprzedni) reszta panelu/okna była pusta i „migała” tapetą.
        if fresh {
            damage = DamageRect {
                x: 0,
                y: 0,
                width: phys_w,
                height: rows,
            };
        }
        if damage.width == 0 || damage.height == 0 {
            if force_commit {
                self.target.commit();
            }
            self.last_present = Instant::now();
            return false;
        }
        copy_region(canvas, pixels, phys_w, damage, direct);

        let surface = self.target.surface();
        if let Some(viewport) = &self.viewport {
            // Bufor ma `phys_w × phys_h`, a powierzchnia logiczne `width × height`.
            // Viewport mapuje cały bufor na ten rozmiar — kompozytor nie rozciąga
            // już gotowego obrazu 1×, więc napisy pozostają ostre przy 1.25/1.5×.
            viewport.set_destination(width as i32, height as i32);
        } else {
            // Bez viewportera skala musi być całkowita; `set_buffer_scale` mówi
            // kompozytorowi, ile pikseli fizycznych ma jednostka logiczna.
            surface.set_buffer_scale(self.scale.round().max(1.0) as i32);
        }
        surface.damage_buffer(
            damage.x as i32,
            damage.y as i32,
            damage.width as i32,
            damage.height as i32,
        );
        buffer.attach_to(surface).expect("buffer attach");
        self.target.commit();
        if self.last_frame.len() == pixels.len() {
            copy_region(&mut self.last_frame, pixels, phys_w, damage, true);
        } else {
            self.last_frame.clear();
            self.last_frame.extend_from_slice(pixels);
        }
        self.last_present = Instant::now();
        true
    }

    /// Ustawia region wejścia, gdy zmienił się od poprzedniej klatki.
    ///
    /// `InputRegion::Auto` wysyła **pusty** region — kompozytor traktuje go jako
    /// „wróć do regionu z kanału alfa”. `Rects` wysyła jawne prostokąty.
    fn apply_input_region(&mut self) -> bool {
        let desired = self.input_region.borrow().clone();
        if self.applied_input_region.as_ref() == Some(&desired) {
            return false;
        }
        let surface = self.target.surface().clone();
        let region = self.compositor.wl_compositor().create_region(&self.qh, ());
        if let InputRegion::Rects(rects) = &desired {
            for r in rects {
                region.add(
                    r.x().round() as i32,
                    r.y().round() as i32,
                    r.width().round().max(0.0) as i32,
                    r.height().round().max(0.0) as i32,
                );
            }
        }
        surface.set_input_region(Some(&region));
        region.destroy();
        self.applied_input_region = Some(desired);
        true
    }

    /// Czy oczekujące zdarzenia to wyłącznie ruch kursora (bez kliknięć/klawiszy).
    fn motion_only_pending(&self) -> bool {
        !self.pending_events.is_empty()
            && self
                .pending_events
                .iter()
                .all(|e| matches!(e, Event::PointerMotion { .. } | Event::PointerLeave))
    }
}

/// Zamienia prostokąt odczytu z backendu (piksele fizyczne) na `DamageRect`
/// ograniczony do powierzchni.
fn readback_region(rect: libluna_core::Rect, width: u32, height: u32) -> DamageRect {
    clamp_damage(
        DamageRect {
            x: rect.x().max(0.0) as u32,
            y: rect.y().max(0.0) as u32,
            width: rect.width().max(0.0) as u32,
            height: rect.height().max(0.0) as u32,
        },
        width,
        height,
    )
}

/// Ogranicza prostokąt do rozmiaru bufora (nigdy poza pamięć).
fn clamp_damage(d: DamageRect, width: u32, height: u32) -> DamageRect {
    let x = d.x.min(width);
    let y = d.y.min(height);
    DamageRect {
        x,
        y,
        width: d.width.min(width - x),
        height: d.height.min(height - y),
    }
}

/// Kopiuje z `src` do `dst` tylko prostokąt `damage` (RGB(A) → docelowa kolejność).
fn copy_region(dst: &mut [u8], src: &[u8], width: u32, damage: DamageRect, direct: bool) {
    let stride = width as usize;
    for row in damage.y as usize..(damage.y + damage.height) as usize {
        let start = row * stride + damage.x as usize;
        let end = start + damage.width as usize;
        let (Some(d), Some(s)) = (dst.get_mut(start * 4..end * 4), src.get(start * 4..end * 4))
        else {
            return;
        };
        if direct {
            d.copy_from_slice(s);
            continue;
        }
        // Po 4 bajty naraz, bez rzutowania `[u8]` na `[u32]` (align 1 ≠ align 4
        // byłoby UB). Podmieniamy R↔B bajt po bajcie.
        for (dd, ss) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            dd[0] = ss[2];
            dd[1] = ss[1];
            dd[2] = ss[0];
            dd[3] = ss[3];
        }
    }
}

/// Czyta bieżącą selekcję schowka jako tekst (wątek tła).
///
/// Preferujemy UTF-8; limit 4 MiB chroni przed „nieskończonym” schowkiem.
/// `flush` jest konieczny — bez niego żądanie `wl_data_offer.receive` nie
/// dotarłoby do źródła i odczyt czekałby w nieskończoność.
fn read_clipboard(device: &WlDataDevice, conn: &Connection, serial: u32) -> Option<String> {
    let data = device.data::<DataDeviceData>()?;
    let offer = data.selection_offer()?;
    let mime = pick_clipboard_mime(&offer)?;
    // `accept` informuje źródło o wybranym typie. Część źródeł (Xwayland,
    // niektóre narzędzia CLI) czeka na nie przed wysłaniem danych; bez tego
    // wklejanie działało tylko między aplikacjami libLuny. Wymaga świeżego
    // serialu wejścia — przy braku serialu samo `receive` nadal wystarcza.
    if serial != 0 {
        offer.inner().accept(serial, Some(mime.clone()));
    }
    let pipe = offer.receive(mime).ok()?;
    let _ = conn.flush();
    let bytes = read_selection_pipe(&pipe)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Czyta selekcję pierwotną (PRIMARY) — zawsze jako tekst.
///
/// SCTK nie wystawia `zwp_primary_selection_offer_v1.accept`, ale źródła
/// Wayland wysyłają dane po samym `receive`; `accept` jest tylko podpowiedzią
/// dla źródeł X11 (most obsługuje XWM).
fn read_primary(
    device: &ZwpPrimarySelectionDeviceV1,
    conn: &Connection,
    _serial: u32,
) -> Option<String> {
    let data = device.data::<PrimarySelectionDeviceData>()?;
    let offer = data.selection_offer()?;
    let mime = offer.with_mime_types(pick_text_mime)?;
    let pipe = offer.receive(mime).ok()?;
    let _ = conn.flush();
    let bytes = read_selection_pipe(&pipe)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Najlepszy tekstowy typ MIME z listy oferty.
fn pick_text_mime(types: &[String]) -> Option<String> {
    types
        .iter()
        .filter_map(|mime| clipboard_mime_rank(mime).map(|rank| (rank, mime)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, mime)| mime.clone())
}

/// Wybiera najlepszy dostępny typ MIME dla wklejanego tekstu.
///
/// Kolejność: UTF-8 → `text/plain` → `UTF8_STRING` → starsze typy X11.
/// Porównujemy bez wielkości liter, bo klienci piszą `charset=UTF-8`
/// i `charset=utf-8` zamiennie.
fn pick_clipboard_mime(offer: &SelectionOffer) -> Option<String> {
    offer.with_mime_types(|types| {
        types
            .iter()
            .filter_map(|available| clipboard_mime_rank(available).map(|rank| (rank, available)))
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, available)| available.clone())
    })
}

fn is_password_manager_hint_mime(mime: &str) -> bool {
    mime.trim().split(';').next().is_some_and(|name| {
        name.trim()
            .eq_ignore_ascii_case("application/x-kde-passwordmanagerhint")
    })
}

/// Ranga typu MIME (mniejsza = lepsza); `None` dla typów nietekstowych.
fn clipboard_mime_rank(mime: &str) -> Option<u8> {
    let lower = mime.trim().to_ascii_lowercase();
    let base = lower.split(';').next().unwrap_or("").trim();
    match base {
        "text/plain" => {
            if lower.contains("charset=utf-8") || lower.contains("charset=utf8") {
                Some(0)
            } else {
                Some(1)
            }
        }
        "utf8_string" => Some(2),
        "string" | "text" | "compound_text" => Some(3),
        _ => None,
    }
}

/// Czyta dane z rury schowka z limitem czasu i rozmiaru.
///
/// Źródło schowka może nie zamknąć `fd` (np. gdy aplikacja padnie) — `read_to_end`
/// zawiesiłby wątek na zawsze i zablokował kolejne wklejania.
fn read_selection_pipe(pipe: &ReadPipe) -> Option<Vec<u8>> {
    use std::os::fd::AsRawFd;

    const LIMIT: usize = 4 * 1024 * 1024;
    let fd = pipe.as_raw_fd();
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let mut pollfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe {
            libc::poll(
                &mut pollfd,
                1,
                left.as_millis().min(i32::MAX as u128) as i32,
            )
        };
        if ready < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
        if ready == 0 {
            break;
        }
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 0 {
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() >= LIMIT {
                out.truncate(LIMIT);
                break;
            }
        } else if n == 0 {
            break;
        } else {
            let err = std::io::Error::last_os_error();
            match err.kind() {
                std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock => continue,
                _ => return None,
            }
        }
    }
    Some(out)
}

/// Zamienia zdarzenie `wl_pointer.axis` na przesunięcie w pikselach logicznych.
///
/// Protokół potrafi opisać ten sam ruch na dwa sposoby: `axis` (piksele, używane
/// przez gładziki) oraz `axis_discrete`/`axis_value120` (ząbki kółka). Bierzemy
/// **jedną** jednostkę dla całej aplikacji:
///
/// - rolka (`source=Wheel`, także bez źródła, gdy jest `discrete`) →
///   `ząbki × `[`SCROLL_NOTCH_PX`](libluna_core::SCROLL_NOTCH_PX),
/// - gładzik (`Finger`/`Continuous`) → `axis` bez zmian (to już piksele).
///
/// Kompozytory wysyłają `axis` w standardowych pikselach (15 na ząbek).
/// Rolka bez `discrete` (protokół v8+: `axis_value120`, którego sctk 0.19 nie
/// mapuje) jest więc skalowana z 15 px do [`SCROLL_NOTCH_PX`] — dzięki temu
/// jeden ząbek to nadal jeden krok aplikacji, a klienty zewnętrzne dostają
/// standardowe wartości.
fn axis_scroll_pixels(
    horizontal: AxisScroll,
    vertical: AxisScroll,
    source: Option<wl_pointer::AxisSource>,
) -> (f64, f64) {
    fn axis(scroll: AxisScroll, source: Option<wl_pointer::AxisSource>) -> f64 {
        let continuous = matches!(
            source,
            Some(wl_pointer::AxisSource::Finger | wl_pointer::AxisSource::Continuous)
        );
        if !continuous && scroll.discrete != 0 {
            scroll.discrete as f64 * libluna_core::SCROLL_NOTCH_PX
        } else if matches!(source, Some(wl_pointer::AxisSource::Wheel)) {
            scroll.absolute * (libluna_core::SCROLL_NOTCH_PX / libluna_core::SCROLL_WHEEL_AXIS_PX)
        } else {
            scroll.absolute
        }
    }
    (axis(horizontal, source), axis(vertical, source))
}

fn map_button(code: u32) -> PointerButton {
    match code {
        0x110 => PointerButton::Left,
        0x111 => PointerButton::Right,
        0x112 => PointerButton::Middle,
        // Myszy raportują „wstecz/dalej” na dwa sposoby: BTN_SIDE/BTN_EXTRA
        // (0x113/0x114 — tak robi większość myszy i X11 jako 8/9) oraz
        // BTN_BACK/BTN_FORWARD (0x116/0x115). Obsługujemy oba warianty.
        0x113 | 0x116 => PointerButton::Back,
        0x114 | 0x115 => PointerButton::Forward,
        other => PointerButton::Other(other),
    }
}

/// Skala z `wp_fractional_scale_v1` jest w 120-tnych (180 = 1.5×).
fn fractional_scale_factor(raw: u32) -> f64 {
    (raw as f64 / 120.0).max(1.0)
}

/// Bitmaska krawędzi (1=góra, 2=dół, 4=lewo, 8=prawo) → `xdg_toplevel::ResizeEdge`.
fn resize_edge(bits: u8) -> xdg_toplevel::ResizeEdge {
    match bits & 0xf {
        1 => xdg_toplevel::ResizeEdge::Top,
        2 => xdg_toplevel::ResizeEdge::Bottom,
        4 => xdg_toplevel::ResizeEdge::Left,
        8 => xdg_toplevel::ResizeEdge::Right,
        5 => xdg_toplevel::ResizeEdge::TopLeft,
        9 => xdg_toplevel::ResizeEdge::TopRight,
        6 => xdg_toplevel::ResizeEdge::BottomLeft,
        10 => xdg_toplevel::ResizeEdge::BottomRight,
        _ => xdg_toplevel::ResizeEdge::None,
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        // Gdy mamy `wp_fractional_scale_v1`, całkowity hint jest tylko przybliżeniem —
        // dokładną wartość (np. 1.5) dostarczy zdarzenie PreferredScale.
        if self.fractional_scale.is_some() {
            return;
        }
        let scale = new_factor.max(1) as f64;
        if (self.scale - scale).abs() > f64::EPSILON {
            self.scale = scale;
            // Bufor ma rozmiar fizyczny — po zmianie skali trzeba go zaalokować od nowa.
            self.buffer = None;
            self.queue(Event::Window(WindowEvent::ScaleChanged(scale)));
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        self.needs_redraw = true;
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _window: &Window,
        configure: WindowConfigure,
        _serial: u32,
    ) {
        if std::env::var("LUNA_DEBUG_INPUT").is_ok() {
            eprintln!(
                "platform: configure size={:?} state={:?}",
                configure.new_size, configure.state
            );
        }
        self.buffer = None;
        self.width = configure.new_size.0.map(|v| v.get()).unwrap_or(self.width);
        self.height = configure.new_size.1.map(|v| v.get()).unwrap_or(self.height);
        // Synchronizuj stan z kompozytorem — okno może zostać zmaksymalizowane
        // także z panelu/przełącznika, nie tylko przyciskiem w HeaderBarze.
        self.maximized = configure.state.contains(WindowState::MAXIMIZED)
            || configure.state.contains(WindowState::FULLSCREEN);
        self.queue(Event::Window(WindowEvent::Resize(Size::new(
            self.width as f64,
            self.height as f64,
        ))));
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.buffer = None;
        self.width = configure.new_size.0.max(1);
        self.height = configure.new_size.1.max(1);
        self.configured = true;
        self.queue(Event::Window(WindowEvent::Resize(Size::new(
            self.width as f64,
            self.height as f64,
        ))));
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat = Some(seat);
    }

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        // SCTK nie zawsze woła `new_seat` przy podłączaniu do istniejącej sesji —
        // jedynym pewnym miejscem, w którym mamy uchwyt do globalnego `wl_seat`,
        // jest `new_capability`. Bez tego `self.seat` zostawało `None` i żądania
        // `xdg_toplevel.move`/`resize` (przeciąganie okna za pasek) były po cichu
        // pomijane.
        if self.seat.is_none() {
            self.seat = Some(seat.clone());
        }
        // Schowek potrzebuje `wl_data_device` związanego z seatem.
        if self.data_device.is_none() {
            if let Some(manager) = &self.data_device_manager {
                self.data_device = Some(manager.get_data_device(qh, &seat));
            }
        }
        if self.primary_device.is_none() {
            if let Some(manager) = &self.primary_manager {
                self.primary_device = Some(manager.get_selection_device(qh, &seat));
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            // `get_keyboard_with_repeat` (a nie `get_keyboard`) uruchamia timer
            // auto-repeat SCTK: kompozytor wysyła tylko `repeat_info`, a powtarzanie
            // klawiszy jest zadaniem klienta. Bez tego przytrzymana strzałka czy
            // Backspace nie powtarzają się w żadnej aplikacji Luny.
            //
            // `get_keyboard_with_repeat` (rather than `get_keyboard`) installs
            // SCTK's repeat timer: the compositor only sends `repeat_info`, and
            // key repetition is the client's job.
            let loop_handle = self.loop_handle.clone();
            if let Ok(keyboard) = self.seat_state.get_keyboard_with_repeat(
                qh,
                &seat,
                None,
                loop_handle,
                Box::new(|app: &mut App, _: &wl_keyboard::WlKeyboard, event| {
                    app.key_repeat(event);
                }),
            ) {
                self.keyboard = Some(keyboard);
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(pointer) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(pointer);
            }
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kbd) = self.keyboard.take() {
                kbd.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        serial: u32,
        event: SctkKeyEvent,
    ) {
        // Klawiatura też ustawia selekcję (`Ctrl+Shift+C`) — serial musi być świeży.
        self.last_serial = serial;
        if self.escape_to_exit && event.keysym == Keysym::Escape {
            self.exit = true;
        }
        self.queue(Event::Key(KeyEvent {
            keysym: u32::from(event.keysym),
            keycode: event.raw_code,
            text: event.utf8.clone(),
            state: ButtonState::Pressed,
            modifiers: self.modifiers,
            repeat: false,
        }));
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: SctkKeyEvent,
    ) {
        self.queue(Event::Key(KeyEvent {
            keysym: u32::from(event.keysym),
            keycode: event.raw_code,
            text: None,
            state: ButtonState::Released,
            modifiers: self.modifiers,
            repeat: false,
        }));
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: KbModifiers,
        _layout: u32,
    ) {
        self.modifiers = Modifiers {
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            logo: modifiers.logo,
            // SCTK nie raportuje osobno poziomu 3; stan i tak ustawia kompozytor.
            level3: false,
        };
    }
}

impl App {
    /// Edge bitmask for client-side resize (`1` top, `2` bottom, `4` left, `8` right).
    ///
    /// Luna apps draw their own CSD header, so they must ask the compositor for a
    /// resize grab when the pointer is near the surface border — exactly like the
    /// header asks for `move`.
    ///
    /// Aplikacje Luny rysują własny HeaderBar (CSD), więc przy krawędzi muszą
    /// poprosić kompozytor o grab resize — tak samo, jak pasek tytułu prosi o move.
    fn resize_edges_at(&self, position: Point) -> Option<u8> {
        if self.maximized || !matches!(self.target, Target::Window(_)) {
            return None;
        }
        const EDGE: f64 = 8.0;
        let w = f64::from(self.width);
        let h = f64::from(self.height);
        if w <= EDGE * 2.0 || h <= EDGE * 2.0 {
            return None;
        }

        let mut edges = 0u8;
        if position.x <= EDGE {
            edges |= 4; // left
        } else if position.x >= w - EDGE {
            edges |= 8; // right
        }
        if position.y <= EDGE {
            edges |= 1; // top
        } else if position.y >= h - EDGE {
            edges |= 2; // bottom
        }
        (edges != 0).then_some(edges)
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[SctkPointerEvent],
    ) {
        for event in events {
            if &event.surface != self.target.surface() {
                continue;
            }
            let position = Point::new(event.position.0, event.position.1);
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    self.queue(Event::PointerMotion {
                        position,
                        modifiers: self.modifiers,
                    });
                    // Hover starts here; render even if motion is throttled.
                    //
                    // Tu zaczyna się hover; rysuj, nawet gdy ruch jest dławiony.
                    self.needs_redraw = true;
                    self.force_present = true;
                }
                PointerEventKind::Leave { .. } => {
                    self.queue(Event::PointerLeave);
                    // Hover must be cleared on screen (e.g. close a task preview).
                    //
                    // Hover trzeba wyczyścić na ekranie (np. zamknąć podgląd okna).
                    self.needs_redraw = true;
                    self.force_present = true;
                }
                PointerEventKind::Motion { .. } => {
                    self.queue(Event::PointerMotion {
                        position,
                        modifiers: self.modifiers,
                    });
                }
                PointerEventKind::Press { button, serial, .. } => {
                    // Serial jest wymagany przez `xdg_toplevel.move`/`resize`.
                    self.last_serial = serial;
                    self.last_pointer_serial = serial;

                    // Krawędź/róg okna CSD: przejmujemy wciśnięcie i prosimy
                    // kompozytor o resize. Nie przekazujemy go do aplikacji,
                    // inaczej HeaderBar rozpocząłby jeszcze `move`.
                    if map_button(button) == PointerButton::Left {
                        if let Some(edges) = self.resize_edges_at(position) {
                            if let (Target::Window(window), Some(seat)) =
                                (&self.target, self.seat.as_ref())
                            {
                                window.resize(seat, serial, resize_edge(edges));
                                self.needs_redraw = true;
                                continue;
                            }
                        }
                    }

                    self.queue(Event::PointerButton(PointerEvent {
                        position,
                        button: map_button(button),
                        state: ButtonState::Pressed,
                        modifiers: self.modifiers,
                    }));
                }
                PointerEventKind::Release { button, .. } => {
                    self.queue(Event::PointerButton(PointerEvent {
                        position,
                        button: map_button(button),
                        state: ButtonState::Released,
                        modifiers: self.modifiers,
                    }));
                }
                PointerEventKind::Axis {
                    horizontal,
                    vertical,
                    source,
                    ..
                } => {
                    // `axis_source` przychodzi osobno (z zerowymi wartościami) i nie
                    // powtarza się w kolejnych `axis`, więc zapamiętujemy je na czas
                    // całej sekwencji przewijania.
                    if let Some(src) = source {
                        self.axis_source = Some(src);
                    }
                    let effective = source.or(self.axis_source);
                    let (dx, dy) = axis_scroll_pixels(horizontal, vertical, effective);
                    // `axis_stop` i puste ramki nie są przewijaniem — nie budzimy
                    // aplikacji zdarzeniem o zerowym przesunięciu.
                    if dx == 0.0 && dy == 0.0 {
                        continue;
                    }
                    self.queue(Event::Scroll(ScrollEvent { position, dx, dy }));
                }
            }
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl DataSourceHandler for App {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &WlDataSource,
        mime: String,
        mut fd: WritePipe,
    ) {
        use std::io::Write;
        // Stare oferty mogą jeszcze żyć po podmianie schowka — nie wysyłajmy
        // im nowej treści, tylko aktualnemu źródłu.
        let is_clipboard = self
            .clipboard_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        let is_drag = self
            .drag_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        let body = if is_clipboard {
            self.clipboard_text.clone()
        } else if is_drag {
            self.drag_paths.as_deref().map(|paths| {
                if mime.contains("uri-list") {
                    uri_list(paths)
                } else {
                    paths
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            })
        } else {
            None
        };
        if let Some(body) = body {
            // Treść jest mała (limit pipe'a to zwykle 64 KiB), więc nie blokujemy pętli.
            let _ = fd.write_all(body.as_bytes());
            let _ = fd.flush();
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        // Inna aplikacja przejęła selekcję albo odbiorca anulował przeciąganie.
        let is_clipboard = self
            .clipboard_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if is_clipboard {
            self.clipboard_source = None;
            self.clipboard_text = None;
        }
        let is_drag = self
            .drag_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if is_drag {
            self.drag_source = None;
            self.drag_paths = None;
        }
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        // Upuszczenie zakończone — źródło nie jest już potrzebne.
        let is_drag = self
            .drag_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if is_drag {
            self.drag_source = None;
            self.drag_paths = None;
        }
    }

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl PrimarySelectionDeviceHandler for App {
    fn selection(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &ZwpPrimarySelectionDeviceV1,
    ) {
    }
}

impl PrimarySelectionSourceHandler for App {
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &ZwpPrimarySelectionSourceV1,
        _mime: String,
        mut fd: WritePipe,
    ) {
        use std::io::Write;
        let is_primary = self
            .primary_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if !is_primary {
            return;
        }
        if let Some(text) = self.primary_text.as_deref() {
            let _ = fd.write_all(text.as_bytes());
            let _ = fd.flush();
        }
    }

    fn cancelled(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &ZwpPrimarySelectionSourceV1,
    ) {
        let is_primary = self
            .primary_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if is_primary {
            self.primary_source = None;
            self.primary_text = None;
        }
    }
}

impl DataDeviceHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        device: &WlDataDevice,
        x: f64,
        y: f64,
        _: &WlSurface,
    ) {
        self.accept_drag(device);
        self.drag_pos = Some(Point::new(x, y));
        self.queue(Event::DragHover {
            position: Point::new(x, y),
            move_hint: self.drag_move,
        });
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        self.drag_pos = None;
        self.queue(Event::DragLeave);
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        device: &WlDataDevice,
        x: f64,
        y: f64,
    ) {
        self.accept_drag(device);
        self.drag_pos = Some(Point::new(x, y));
        self.queue(Event::DragHover {
            position: Point::new(x, y),
            move_hint: self.drag_move,
        });
    }

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        // Nie powiadamiaj obserwatorów historii o zawartości oznaczonej przez
        // menedżer haseł; zwykłe żądania wklejenia pozostają niezależne.
        let password_manager_offer = device
            .data::<DataDeviceData>()
            .and_then(|data| data.selection_offer())
            .is_some_and(|offer| {
                offer.with_mime_types(|types| {
                    types.iter().any(|mime| is_password_manager_hint_mime(mime))
                })
            });
        if self.watch_clipboard && !password_manager_offer {
            self.queue(Event::ClipboardChanged);
        }
    }

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        self.read_drop(device);
    }
}

impl App {
    /// Akceptuje ofertę przeciągania, jeśli zawiera pliki (`text/uri-list`).
    ///
    /// Bez `accept` źródło dostaje informację, że upuszczenie jest niemożliwe
    /// (i np. przeglądarka pokaże „zakaz”).
    fn accept_drag(&mut self, device: &WlDataDevice) {
        let Some(data) = device.data::<DataDeviceData>() else {
            return;
        };
        let Some(offer) = data.drag_offer() else {
            return;
        };
        let Some(mime) = drag_mime(&offer) else {
            return;
        };
        self.drag_move = offer.selected_action.contains(DndAction::Move);
        offer.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy);
        offer.accept_mime_type(offer.serial, Some(mime));
    }

    /// Wczytuje `text/uri-list` z upuszczonej oferty w wątku tła.
    fn read_drop(&mut self, device: &WlDataDevice) {
        if self.drop_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(data) = device.data::<DataDeviceData>() else {
            self.drop_busy.store(false, Ordering::SeqCst);
            return;
        };
        let Some(offer) = data.drag_offer() else {
            self.drop_busy.store(false, Ordering::SeqCst);
            return;
        };
        let Some(mime) = drag_mime(&offer) else {
            self.drop_busy.store(false, Ordering::SeqCst);
            return;
        };
        let Ok(mut pipe) = offer.receive(mime.clone()) else {
            self.drop_busy.store(false, Ordering::SeqCst);
            return;
        };
        offer.finish();
        let position = self.drag_pos.unwrap_or_else(|| Point::new(0.0, 0.0));
        let copy = !offer.selected_action.contains(DndAction::Move);
        self.drag_pos = None;

        let slot = Arc::clone(&self.drop_data);
        let busy = Arc::clone(&self.drop_busy);
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("luna-drop".into())
            .spawn(move || {
                use std::io::Read;
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                let paths = if mime.contains("uri-list") {
                    parse_uri_list(&text)
                } else {
                    parse_path_list(&text)
                };
                if !paths.is_empty() {
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some((position, copy, paths));
                    }
                }
                busy.store(false, Ordering::SeqCst);
                wake.wake();
            });
        if spawned.is_err() {
            self.drop_busy.store(false, Ordering::SeqCst);
        }
    }
}

impl DataOfferHandler for App {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

impl Dispatch<WpFractionalScaleV1, (), App> for App {
    fn event(
        state: &mut Self,
        _proxy: &WpFractionalScaleV1,
        event: <WpFractionalScaleV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let fractional_scale::Event::PreferredScale { scale } = event {
            // Protokół podaje skalę w 120-tnych (np. 180 = 1.5×).
            let factor = fractional_scale_factor(scale);
            if (state.scale - factor).abs() > 1e-4 {
                state.scale = factor;
                // Bufor ma rozmiar fizyczny — po zmianie skali trzeba go zaalokować od nowa.
                state.buffer = None;
                state.queue(Event::Window(WindowEvent::ScaleChanged(factor)));
            }
        }
    }
}

delegate_noop!(App: ignore WpViewport);
delegate_simple!(App, WpViewporter, 1);
delegate_simple!(App, WpFractionalScaleManagerV1, 1);

delegate_compositor!(App);
delegate_output!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_keyboard!(App);
delegate_pointer!(App);
delegate_xdg_shell!(App);
delegate_xdg_window!(App);
delegate_layer!(App);
delegate_data_device!(App);
delegate_primary_selection!(App);
delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

// `wl_region` nie ma zdarzeń — potrzebny tylko do utworzenia regionu wejścia.
impl Dispatch<wl_region::WlRegion, ()> for App {
    fn event(
        _state: &mut Self,
        _proxy: &wl_region::WlRegion,
        _event: <wl_region::WlRegion as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

/// Linia `text/uri-list` dla jednej ścieżki (`file:///home/…`).
///
/// Kodujemy wszystko poza znakami unreserved i `/` — spacje, `#`, `?`
/// i znaki spoza ASCII muszą być procentowane, inaczej odbiorca utnie ścieżkę.
fn file_uri(path: &std::path::Path) -> String {
    let mut out = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Pierwszy MIME z oferty nadający się na pliki (`text/uri-list`, potem `text/plain`).
fn drag_mime(
    offer: &smithay_client_toolkit::data_device_manager::data_offer::DragOffer,
) -> Option<String> {
    offer.with_mime_types(|types| {
        types
            .iter()
            .find(|mime| mime.contains("uri-list"))
            .cloned()
            .or_else(|| {
                types
                    .iter()
                    .find(|mime| mime.starts_with("text/plain"))
                    .cloned()
            })
    })
}

/// Dekoduje `%XX` (UTF-8) ze ścieżki URI.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Zamienia `file://…` na ścieżkę lokalną (obsługuje `file:///…` i `file://localhost/…`).
fn uri_to_path(line: &str) -> Option<PathBuf> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if let Some(rest) = line.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        if !rest.starts_with('/') {
            return None;
        }
        let decoded = percent_decode(rest);
        return (!decoded.is_empty()).then(|| PathBuf::from(decoded));
    }
    line.starts_with('/')
        .then(|| PathBuf::from(percent_decode(line)))
}

/// Parsuje `text/uri-list` (linie CRLF, komentarze `#`).
pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines().filter_map(uri_to_path).collect()
}

/// Parsuje listę ścieżek (jedna na linię) — zapas dla odbiorców wysyłających `text/plain`.
pub fn parse_path_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.starts_with('/'))
        .map(|line| PathBuf::from(percent_decode(line)))
        .collect()
}

/// Zawartość `text/uri-list` (linie CRLF, na końcu pusta linia).
pub fn uri_list(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        out.push_str(&file_uri(path));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_notches_become_one_step_in_pixels() {
        use libluna_core::SCROLL_NOTCH_PX;
        let notch = |discrete: i32, absolute: f64| AxisScroll {
            absolute,
            discrete,
            stop: false,
        };
        // Rolka: liczy się `discrete`, a nie surowe `axis` (Selene wysyła 15 px).
        let (dx, dy) = axis_scroll_pixels(
            notch(0, 0.0),
            notch(1, 15.0),
            Some(wl_pointer::AxisSource::Wheel),
        );
        assert_eq!((dx, dy), (0.0, SCROLL_NOTCH_PX));
        let (dx, dy) = axis_scroll_pixels(
            notch(0, 0.0),
            notch(-2, -30.0),
            Some(wl_pointer::AxisSource::Wheel),
        );
        assert_eq!((dx, dy), (0.0, -2.0 * SCROLL_NOTCH_PX));
        // Brak `axis_source`, ale jest `discrete` (starsze kompozytory).
        let (_, dy) = axis_scroll_pixels(notch(0, 0.0), notch(1, 15.0), None);
        assert_eq!(dy, SCROLL_NOTCH_PX);
        // Protokół v8+: `axis_value120` jest mapowane przez platformę, więc
        // przychodzi samo `absolute` = 15 px/ząbek — skalujemy je do kroku Luny.
        let (_, dy) = axis_scroll_pixels(
            notch(0, 0.0),
            notch(0, 15.0),
            Some(wl_pointer::AxisSource::Wheel),
        );
        assert_eq!(dy, SCROLL_NOTCH_PX);
        let (_, dy) = axis_scroll_pixels(
            notch(0, 0.0),
            notch(0, -45.0),
            Some(wl_pointer::AxisSource::Wheel),
        );
        assert_eq!(dy, -3.0 * SCROLL_NOTCH_PX);
    }

    #[test]
    fn touchpad_and_hi_res_scroll_stay_in_pixels() {
        let scroll = |absolute: f64, discrete: i32| AxisScroll {
            absolute,
            discrete,
            stop: false,
        };
        // Gładzik: `absolute` jest już w pikselach i nie mnożymy go przez ząbek.
        let (_, dy) = axis_scroll_pixels(
            scroll(0.0, 0),
            scroll(7.5, 0),
            Some(wl_pointer::AxisSource::Finger),
        );
        assert_eq!(dy, 7.5);
        // Rolka bez `discrete` (protokół v8+, `axis_value120`): standardowe
        // 15 px na ząbek skalujemy do wewnętrznego kroku Luny.
        let (_, dy) = axis_scroll_pixels(
            scroll(0.0, 0),
            scroll(15.0, 0),
            Some(wl_pointer::AxisSource::Wheel),
        );
        assert_eq!(dy, libluna_core::SCROLL_NOTCH_PX);
    }

    #[test]
    fn resize_edges_map_to_xdg_edges() {
        assert_eq!(resize_edge(1), xdg_toplevel::ResizeEdge::Top);
        assert_eq!(resize_edge(2), xdg_toplevel::ResizeEdge::Bottom);
        assert_eq!(resize_edge(4), xdg_toplevel::ResizeEdge::Left);
        assert_eq!(resize_edge(8), xdg_toplevel::ResizeEdge::Right);
        // Kombinacje to sumy bitów, nie „albo” — to był realny błąd w pierwszej wersji.
        assert_eq!(resize_edge(1 | 4), xdg_toplevel::ResizeEdge::TopLeft);
        assert_eq!(resize_edge(1 | 8), xdg_toplevel::ResizeEdge::TopRight);
        assert_eq!(resize_edge(2 | 4), xdg_toplevel::ResizeEdge::BottomLeft);
        assert_eq!(resize_edge(2 | 8), xdg_toplevel::ResizeEdge::BottomRight);
        assert_eq!(resize_edge(0), xdg_toplevel::ResizeEdge::None);
    }

    #[test]
    fn uri_list_encodes_spaces_and_non_ascii() {
        let paths = vec![
            PathBuf::from("/home/ula/Moje dokumenty/raport #1.pdf"),
            PathBuf::from("/tmp/zażółć.txt"),
        ];
        assert_eq!(
            uri_list(&paths),
            "file:///home/ula/Moje%20dokumenty/raport%20%231.pdf\r\n\
             file:///tmp/za%C5%BC%C3%B3%C5%82%C4%87.txt\r\n"
        );
    }

    #[test]
    fn parses_dropped_uris_and_paths() {
        let text = "# komentarz\r\nfile:///home/ula/Moje%20pliki/a.txt\r\n\
                    file://localhost/tmp/b%20c.txt\r\n/nie/uri.txt\r\n";
        assert_eq!(
            parse_uri_list(text),
            vec![
                PathBuf::from("/home/ula/Moje pliki/a.txt"),
                PathBuf::from("/tmp/b c.txt"),
                PathBuf::from("/nie/uri.txt"),
            ]
        );
        assert_eq!(
            parse_path_list("/tmp/a\n\n/tmp/za%C5%BC\nwzględna"),
            vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/zaż")]
        );
        // Obce schematy i puste linie są ignorowane.
        assert!(parse_uri_list("https://example.com/x\r\n\r\n").is_empty());
    }

    #[test]
    fn fractional_scale_uses_120ths() {
        assert_eq!(fractional_scale_factor(120), 1.0);
        assert_eq!(fractional_scale_factor(150), 1.25);
        assert_eq!(fractional_scale_factor(180), 1.5);
        assert_eq!(fractional_scale_factor(240), 2.0);
        // Wartości poniżej 1× nie mają sensu dla powłoki — zostaje 1×.
        assert_eq!(fractional_scale_factor(0), 1.0);
    }

    #[test]
    fn escape_to_exit_is_opt_in() {
        // Esc nie może zamykać aplikacji przez przypadek.
        assert!(!AppConfig::new("App").escape_to_exit);
        // Narzędzie, które naprawdę tego chce, może to włączyć jawnie.
        assert!(AppConfig::new("App").escape_to_exit(true).escape_to_exit);
    }

    #[test]
    fn clipboard_password_manager_hint_is_detected_case_insensitively() {
        assert!(is_password_manager_hint_mime(
            "application/x-kde-passwordManagerHint"
        ));
        assert!(is_password_manager_hint_mime(
            "application/x-kde-passwordmanagerhint;version=1"
        ));
        assert!(!is_password_manager_hint_mime("text/plain;charset=utf-8"));
    }

    #[test]
    fn clipboard_prefers_utf8_and_ignores_non_text() {
        // UTF-8 ma pierwszeństwo przed gołym `text/plain` i typami X11.
        assert_eq!(clipboard_mime_rank("text/plain;charset=utf-8"), Some(0));
        assert_eq!(clipboard_mime_rank("text/plain;charset=UTF-8"), Some(0));
        assert_eq!(clipboard_mime_rank("text/plain"), Some(1));
        assert_eq!(clipboard_mime_rank("UTF8_STRING"), Some(2));
        assert_eq!(clipboard_mime_rank("STRING"), Some(3));
        // Nie bierzemy HTML ani obrazków, gdy w ofercie jest tekst.
        assert_eq!(clipboard_mime_rank("text/html"), None);
        assert_eq!(clipboard_mime_rank("image/png"), None);
    }

    #[test]
    fn mouse_side_buttons_map_to_back_and_forward() {
        // Większość myszy: BTN_SIDE/BTN_EXTRA (X11: 8/9).
        assert_eq!(map_button(0x113), PointerButton::Back);
        assert_eq!(map_button(0x114), PointerButton::Forward);
        // Niektóre urządzenia raportują BTN_BACK/BTN_FORWARD.
        assert_eq!(map_button(0x116), PointerButton::Back);
        assert_eq!(map_button(0x115), PointerButton::Forward);
        assert_eq!(map_button(0x112), PointerButton::Middle);
        assert_eq!(map_button(0x999), PointerButton::Other(0x999));
    }
}
