//! A single Wayland window (`xdg-shell`) with a `wl_shm` buffer, input and an event loop.
//!
//! Contract: [`run`] opens a window and calls the drawing closure. The closure receives
//! [`Frame`], which provides access to the scene, theme, text engine and **input events**
//! from the last frame. The theme is controlled from the closure via
//! [`Frame::set_preference`] and [`Frame::set_accent`] (the change is immediately reflected
//! and saved).
//!
//! Decorations are client-side (CSD) — we draw our own HeaderBar.

use std::cell::RefCell;
use std::error::Error;
use std::ffi::CString;
use std::fmt;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::rc::Rc;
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
    TextLayout,
};

use smithay_client_toolkit::primary_selection::offer::PrimarySelectionOffer;
use smithay_client_toolkit::reexports::calloop::{
    generic::Generic, EventLoop, Interest, LoopHandle, Mode, PostAction,
};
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
        device::{PrimarySelectionDevice, PrimarySelectionDeviceHandler},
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

/// Fallback retry interval when an application calls `request_frame()` without producing
/// any pixel changes (so no `wl_surface.frame` callback is in flight).
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Maximum time to wait for a compositor `wl_surface.frame` callback before allowing a
/// redraw anyway (e.g. when the surface is occluded or minimized).
const FRAME_CALLBACK_TIMEOUT: Duration = Duration::from_millis(60);

/// Fallback interval for polling configuration files when `inotify` is unavailable.
const APPEARANCE_POLL: Duration = Duration::from_millis(250);

/// Closure that draws a single frame (including event handling).
type RenderFn = dyn for<'a> FnMut(&mut Frame<'a>);

/// Handle for waking the event loop from another thread.
///
/// Used e.g. by the shell after receiving a D-Bus notification: [`WakeHandle::wake`]
/// causes the window to be redrawn even though there was no input event.
#[derive(Clone)]
pub struct WakeHandle {
    ping: calloop::ping::Ping,
}

impl WakeHandle {
    /// Wakes the event loop (safe from any thread).
    pub fn wake(&self) {
        self.ping.ping();
    }

    /// A handle with no loop attached — for tests and headless modes.
    #[doc(hidden)]
    pub fn detached() -> Self {
        let (ping, _source) = calloop::ping::make_ping().expect("calloop ping");
        Self { ping }
    }
}

/// Window configuration.
#[derive(Clone)]
pub struct AppConfig {
    pub title: String,
    pub app_id: String,
    pub initial_size: (u32, u32),
    pub settings: ThemeSettings,
    /// Whether the system reports dark mode (for the `System` preference).
    pub system_dark: bool,
    /// When set — instead of an `xdg-shell` window we create a `wlr-layer-shell` surface
    /// (panel/dock/background). This is the mode used by the Luna shell.
    pub layer: Option<LayerConfig>,
    /// Transparent surface background (for layered panels/OSD).
    pub transparent: bool,
    /// Whether `Escape` should close the application. Defaults to **no** — an application
    /// that really wants such a shortcut must explicitly enable it.
    ///
    /// This lets Esc close menus, cancel operations,
    /// or simply reach a text field/terminal instead of terminating the process.
    pub escape_to_exit: bool,
    /// Whether text should be drawn with a monospace font (terminal, code editor).
    pub monospace: bool,
    /// Enables `Event::ClipboardChanged` on every selection change in `wl_data_device`.
    pub watch_clipboard: bool,
    /// Middle-click pastes the primary selection as `Event::Paste`.
    pub middle_click_paste: bool,
    /// Cheap application poll called on every event-loop wake; `true` requests a redraw.
    on_poll: Option<Rc<dyn Fn() -> bool>>,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("title", &self.title)
            .field("app_id", &self.app_id)
            .field("initial_size", &self.initial_size)
            .field("settings", &self.settings)
            .field("system_dark", &self.system_dark)
            .field("layer", &self.layer)
            .field("transparent", &self.transparent)
            .field("escape_to_exit", &self.escape_to_exit)
            .field("monospace", &self.monospace)
            .field("watch_clipboard", &self.watch_clipboard)
            .field("middle_click_paste", &self.middle_click_paste)
            .field("on_poll", &self.on_poll.is_some())
            .finish()
    }
}

/// Surface input region.
///
/// `Auto` lets the compositor derive the region from the alpha channel (panels) — clicks
/// in transparent areas pass through to windows underneath. `Rects` sets an explicit region;
/// the shell uses it to capture **all** clicks while a popup is open
/// and close the popup even when clicking outside its bounds.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum InputRegion {
    #[default]
    Auto,
    Rects(Vec<Rect>),
}

/// Layer surface configuration (`wlr-layer-shell`).
#[derive(Debug, Clone)]
pub struct LayerConfig {
    /// Namespace (e.g. "luna-panel").
    pub namespace: String,
    /// Drawing layer.
    pub layer: Layer,
    /// Edge anchors (e.g. `TOP|LEFT|RIGHT` = full-width bar).
    pub anchor: Anchor,
    /// Size (0 = chosen by the compositor/client).
    pub size: (u32, u32),
    /// Margins: top, right, bottom, left.
    pub margin: (i32, i32, i32, i32),
    /// Exclusive zone (reserved space; 0 = none).
    pub exclusive_zone: i32,
    /// Whether the panel accepts keyboard focus on request.
    pub keyboard: bool,
    /// Whether the surface takes keyboard input **exclusively** (lock screen).
    ///
    /// `true` sets `KeyboardInteractivity::Exclusive` and lets the compositor
    /// grant focus immediately after mapping, without a click.
    pub keyboard_exclusive: bool,
    /// When `true` and the surface is transparent with `wp_viewporter`, an empty
    /// scene commits a 1×1 transparent buffer stretched to the logical output size
    /// instead of holding a full-resolution framebuffer (ideal for `luna-desktop`).
    pub compact_when_empty: bool,
}

impl LayerConfig {
    /// A bar on the top edge, full width, with the given thickness.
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
            compact_when_empty: false,
        }
    }

    /// Overlay panel (OSD/notifications) in the center, without an exclusive zone.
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
            compact_when_empty: false,
        }
    }

    /// "Chrome" surface: a bar of thickness `bar` plus a transparent area below it
    /// (for OSD and notifications). The exclusive zone covers only the bar.
    /// When `total == 0`, the surface extends across the entire monitor (`Anchor::BOTTOM`).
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
            compact_when_empty: false,
        }
    }

    /// "Chrome" surface at the bottom edge (bar + area above it).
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
            compact_when_empty: false,
        }
    }

    /// "Chrome" surface at the left edge (vertical bar + area to the right).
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
            compact_when_empty: false,
        }
    }

    /// "Chrome" surface at the right edge (vertical bar + area to the left).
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
            compact_when_empty: false,
        }
    }

    /// Desktop background: a full-screen surface **below windows**, with no reserved
    /// space and no keyboard focus.
    ///
    /// The client draws only icons (leaving the rest transparent), so the compositor's
    /// wallpaper remains visible. `size = (0, 0)` means "stretch across
    /// the entire output" — the size arrives in `configure`.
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
            compact_when_empty: true,
        }
    }

    /// Full-screen lock surface (overlay, all edges,
    /// exclusive keyboard). The compositor grants it focus immediately after mapping.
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
            compact_when_empty: false,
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
            middle_click_paste: false,
            on_poll: None,
        }
    }

    /// Creates a layer surface instead of a regular window.
    pub fn layer(mut self, layer: LayerConfig) -> Self {
        self.layer = Some(layer);
        self
    }

    /// Transparent background (layered panel/OSD).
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

    /// Enables/disables closing the application with the `Escape` key.
    ///
    /// Disabled by default. Enable only in tools where Esc
    /// is really supposed to terminate the program.
    pub fn escape_to_exit(mut self, enabled: bool) -> Self {
        self.escape_to_exit = enabled;
        self
    }

    /// Enables a monospace font (terminal, code editor).
    pub fn monospace(mut self, enabled: bool) -> Self {
        self.monospace = enabled;
        self
    }

    /// Enables clipboard change notifications (`Event::ClipboardChanged`).
    pub fn watch_clipboard(mut self, watch: bool) -> Self {
        self.watch_clipboard = watch;
        self
    }

    /// Enables middle-click pasting of the primary selection (`Event::Paste`).
    pub fn middle_click_paste(mut self, enabled: bool) -> Self {
        self.middle_click_paste = enabled;
        self
    }

    /// Registers a cheap poll callback called whenever the event loop wakes.
    ///
    /// Returning `true` requests a redraw. This keeps app-owned external state
    /// (for example translations reloaded from the application's own config)
    /// reactive without coupling the platform to a particular policy crate.
    pub fn poll<F>(mut self, callback: F) -> Self
    where
        F: Fn() -> bool + 'static,
    {
        self.on_poll = Some(Rc::new(callback));
        self
    }
}

/// Window actions reported by the application (via [`Frame::close`] etc.).
#[derive(Debug, Clone, Default)]
pub struct WindowActions {
    pub close: bool,
    pub minimize: bool,
    pub toggle_maximize: bool,
    /// Request to start dragging the window (the client moves it via the compositor).
    pub move_requested: bool,
    /// Resize request; bitmask: 1 = top, 2 = bottom, 4 = left, 8 = right.
    pub resize_requested: Option<u8>,
    /// Text to place in the system clipboard (`wl_data_device`).
    pub clipboard: Option<String>,
    /// Files to drag outside the application (Wayland DnD, `text/uri-list`).
    pub drag: Option<Vec<PathBuf>>,
    /// Request to read the clipboard; the result arrives as [`Event::Paste`].
    pub paste_requested: bool,
    /// Text for the primary selection (`zwp_primary_selection_v1`, middle-click).
    pub primary: Option<String>,
    /// Request to read the primary selection; the result as [`Event::Paste`].
    pub primary_paste: bool,
    /// New window title (for `xdg_toplevel`); used when changing language.
    pub title: Option<String>,
    /// Global Menu update (`Some(Some(wire))` = publish, `Some(None)` = clear).
    pub global_menu: Option<Option<String>>,
}

/// Drawing and event-handling context passed to the application closure.
///
/// The scene is in **logical** pixels; [`Frame::scale`] tells how many physical
/// pixels per unit. Events in [`Frame::events`] cover the period
/// since the previous frame.
pub struct Frame<'a> {
    /// Scene in **logical** pixels. The platform clears it before each call
    /// to the closure (the application draws the whole frame from scratch — no need to call `clear`).
    pub scene: &'a mut Scene,
    /// Resolved theme (light/dark + accent) for the current frame.
    pub theme: Theme,
    pub text: &'a dyn TextLayout,
    pub size: Size,
    pub scale: f64,
    /// Input events since the previous frame.
    pub events: &'a [Event],
    /// Time since the previous frame (seconds) — for animation (`advance(dt, …)`).
    pub dt: f64,
    settings: &'a mut ThemeSettings,
    actions: &'a mut WindowActions,
    frame_requested: &'a mut bool,
    /// Deadline for the next frame (e.g. clock), independent of animation.
    frame_deadline: &'a mut Option<Instant>,
    motion_redraw: &'a mut bool,
    input_region: &'a RefCell<InputRegion>,
    layer_size: &'a RefCell<Option<(u32, u32)>>,
    system_dark: bool,
    global_menu_active: bool,
    /// Handle for waking the loop from another thread (e.g. after a D-Bus notification).
    waker: WakeHandle,
}

impl Frame<'_> {
    /// Requests re-resolving the theme (e.g. after changing accessibility settings).
    pub fn reload_theme(&mut self) {
        self.settings.touch();
    }

    /// Requests changing the window title. Only meaningful for regular windows
    /// (`xdg_toplevel`); layer surfaces have no title in the taskbar.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.actions.title = Some(title.into());
    }

    /// Publishes this application's Global Menu to Selene / `luna-shell`.
    ///
    /// Safe to call every frame: the platform deduplicates identical wire payloads
    /// and opens the `$XDG_RUNTIME_DIR/luna-menu` socket lazily. When the user clicks
    /// an item in the top bar, an [`Event::MenuAction`] with the item's `id` arrives.
    pub fn set_global_menu(&mut self, menu: &libluna_core::GlobalMenu) {
        self.actions.global_menu = Some(Some(menu.encode_wire()));
    }

    /// Unpublishes this application's Global Menu from the desktop bar.
    pub fn clear_global_menu(&mut self) {
        self.actions.global_menu = Some(None);
    }

    /// Whether the desktop shell is currently showing the Global Menu bar
    /// (loaded from `panel.conf` and refreshed live on config changes).
    pub fn global_menu_active(&self) -> bool {
        self.global_menu_active
    }

    /// Requests closing the window.
    pub fn close(&mut self) {
        self.actions.close = true;
    }

    /// Requests minimizing the window.
    pub fn minimize(&mut self) {
        self.actions.minimize = true;
    }

    /// Toggles window maximization.
    pub fn toggle_maximize(&mut self) {
        self.actions.toggle_maximize = true;
    }

    /// Starts dragging the window. Call when the left button is pressed on
    /// your own title bar (CSD) — further movement is handled by the compositor, so the window
    /// does not "run away" from the cursor and works even outside its surface.
    ///
    /// Only meaningful for regular windows (`xdg_toplevel`), not for layer
    /// surfaces.
    pub fn begin_move(&mut self) {
        self.actions.move_requested = true;
    }

    /// Starts resizing the window from the given edge/corner.
    ///
    /// `edges` is a bitmask: 1 = top, 2 = bottom, 4 = left, 8 = right (as in xdg-shell).
    pub fn begin_resize(&mut self, edges: u8) {
        if edges & 0xf != 0 {
            self.actions.resize_requested = Some(edges & 0xf);
        }
    }

    /// Copies text to the system clipboard (`wl_data_device`, `text/plain`).
    ///
    /// The clipboard is set after the frame finishes, with the serial of the last
    /// input event — so call this in response to a click or key.
    pub fn copy_to_clipboard(&mut self, text: impl Into<String>) {
        self.actions.clipboard = Some(text.into());
    }

    /// Requests reading the system clipboard.
    ///
    /// The read runs in the background (does not block the frame); the result returns as
    /// [`Event::Paste`](libluna_core::Event::Paste) in one of the following frames.
    pub fn paste_from_clipboard(&mut self) {
        self.actions.paste_requested = true;
    }

    /// Sets the primary selection text (X11 PRIMARY, middle-click).
    pub fn copy_to_primary(&mut self, text: impl Into<String>) {
        self.actions.primary = Some(text.into());
    }

    /// Requests reading the primary selection; the result returns as [`Event::Paste`].
    pub fn paste_from_primary(&mut self) {
        self.actions.primary_paste = true;
    }

    /// Starts dragging files **outside the application** (Wayland DnD).
    ///
    /// The recipient (browser, another file manager, editor) receives a list
    /// `text/uri-list` with absolute paths (`file://…`) and `text/plain`
    /// with just the paths. The compositor grabs the pointer until the drag ends,
    /// so call this in response to motion after pressing the button.
    ///
    /// Dropping in another window does not modify files in this application — the
    /// "move or copy" decision is made by the recipient (we offer `copy` and `move`).
    pub fn start_file_drag(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.actions.drag = Some(paths);
        }
    }

    /// Time since the previous frame in seconds (for the animation step).
    pub fn delta_time(&self) -> f64 {
        self.dt
    }

    /// Requests the next frame — used while an animation is running (keeps it smooth).
    /// Until the application calls this method, the window refreshes only on events.
    pub fn request_frame(&mut self) {
        *self.frame_requested = true;
    }

    /// Requests a frame after `delay` — e.g. a panel clock or periodic state check.
    /// If a deadline is already set earlier, it is kept.
    pub fn request_frame_after(&mut self, delay: Duration) {
        let deadline = Instant::now() + delay;
        match *self.frame_deadline {
            Some(current) if current <= deadline => {}
            _ => *self.frame_deadline = Some(deadline),
        }
    }

    /// Enables/disables redraw on **pointer motion alone** (e.g. hover highlight in
    /// the launcher). Disabled by default for layer surfaces, because
    /// mouse motion can send hundreds of events per second and trigger a flood
    /// of buffer commits. The shell enables it only when a menu/launcher is open.
    pub fn set_motion_redraw(&mut self, on: bool) {
        *self.motion_redraw = on;
    }

    /// Whether redraw on pointer motion is enabled.
    pub fn motion_redraw(&self) -> bool {
        *self.motion_redraw
    }

    /// Sets the surface input region (see [`InputRegion`]). The change is
    /// applied on the next `commit` (i.e. in the same frame).
    ///
    /// The method takes `&self` because the shell calls it while already holding borrows
    /// of `frame.text`/`frame.events`.
    pub fn set_input_region(&self, region: InputRegion) {
        *self.input_region.borrow_mut() = region;
    }

    /// Requests a new logical size for a `wlr-layer-shell` surface (`0` along an
    /// anchored axis stretches to the output edge). Applied on the next `commit`
    /// without altering the exclusive zone; no-op for regular `xdg` windows.
    pub fn set_layer_size(&self, width: u32, height: u32) {
        *self.layer_size.borrow_mut() = Some((width, height));
    }
    /// Current appearance settings (a copy).
    pub fn settings(&self) -> ThemeSettings {
        self.settings.clone()
    }

    /// Measures text in logical pixels (width and height).
    pub fn measure_text(&self, text: &str, size: f64, weight: u16) -> Size {
        let measured = self.text.measure(text, size, weight);
        Size::new(measured.width, measured.height)
    }

    /// Current mode preference.
    pub fn preference(&self) -> ThemePreference {
        self.settings.preference()
    }

    /// Sets the mode preference (auto/light/dark); the change is saved.
    pub fn set_preference(&mut self, preference: ThemePreference) {
        self.settings.set_preference(preference);
        let _ = self.settings.save();
    }

    /// Current accent color.
    pub fn accent(&self) -> Accent {
        self.settings.accent()
    }

    /// Sets the accent color; the change is saved.
    pub fn set_accent(&mut self, accent: Accent) {
        self.settings.set_accent(accent);
        let _ = self.settings.save();
    }

    /// Name of the selected style (installed from a file), if set.
    pub fn style(&self) -> Option<&str> {
        self.settings.style()
    }

    /// Sets the style (installed from a file); saves and redraws.
    pub fn set_style(&mut self, style: Option<String>) {
        self.settings.set_style(style);
        let _ = self.settings.save();
    }

    /// Whether the system reports dark mode.
    pub const fn system_dark(&self) -> bool {
        self.system_dark
    }

    /// Handle for waking the event loop from another thread.
    pub fn waker(&self) -> WakeHandle {
        self.waker.clone()
    }
}

/// Opens a window and runs the event loop, calling `render` whenever
/// a refresh is needed (start, size/scale change, input events, theme change).
///
/// The function returns when the window is closed by the user, `Frame::close`
/// or an application that explicitly enabled [`AppConfig::escape_to_exit`].
/// Sets `WAYLAND_DISPLAY` when missing (terminal started in an X11 session).
///
/// Order: variable → Selene marker (`luna-wayland`) → `wayland-0`/`wayland-1`.
/// Thanks to this, `luna-files`, `luna-demo` and other libLuna applications also work
/// from a terminal inherited from X11, where `WAYLAND_DISPLAY` is not set.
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

/// Whether `LUNA_GPU` asks for the GPU backend (unset = preferred, `0`/empty = disabled).
fn gpu_requested(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(value) => !value.is_empty() && value != "0",
    }
}

/// Whether `LUNA_EGL_WINDOW` allows native Wayland `wl_egl_window` zero-copy presentation
/// (unset = preferred, `0`/empty = fall back to `wl_shm` readback).
fn egl_window_requested(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(value) => !value.is_empty() && value != "0",
    }
}

/// Creates a drawing backend bound directly to the Wayland surface via `wl_egl_window`
/// (zero-copy GPU swapchain, no `glReadPixels`, no `wl_shm`), falling back seamlessly to
/// surfaceless GPU or CPU `wl_shm` if EGL Wayland is unavailable.
fn new_wayland_renderer(
    conn: &Connection,
    surface: &WlSurface,
    monospace: bool,
    width: u32,
    height: u32,
) -> Box<dyn Renderer> {
    let want_gpu = gpu_requested(std::env::var("LUNA_GPU").ok().as_deref());
    let want_egl_win = egl_window_requested(std::env::var("LUNA_EGL_WINDOW").ok().as_deref());
    if want_gpu && want_egl_win {
        let wl_display = conn.backend().display_ptr() as *mut std::ffi::c_void;
        let wl_surface = surface.id().as_ptr() as *mut std::ffi::c_void;
        // SAFETY: `renderer` is dropped before `target` (`wl_surface`) and `conn` (`wl_display`)
        // in `struct App`.
        match unsafe { GpuRenderer::new_wayland(wl_display, wl_surface, width, height, monospace) }
        {
            Ok(r) => {
                if std::env::var("LUNA_STATS").is_ok() {
                    eprintln!("libluna-platform: backend={} (wl_egl_window zero-copy)", r.name());
                }
                return Box::new(r);
            }
            Err(e) => {
                if std::env::var("LUNA_STATS").is_ok() {
                    eprintln!(
                        "libluna-platform: wl_egl_window niedostępne ({e}) — fallback wl_shm"
                    );
                }
            }
        }
    }
    new_renderer(monospace, width, height)
}

/// Creates the drawing backend.
///
/// The GPU backend is preferred whenever EGL/GLES initialization succeeds. Missing EGL or a
/// context failure **must not** crash the application: we fall back to CPU with one clear
/// message. `LUNA_GPU=0` forces the CPU backend (diagnostics/remote sessions).
pub(crate) fn new_renderer(monospace: bool, width: u32, height: u32) -> Box<dyn Renderer> {
    let want_gpu = gpu_requested(std::env::var("LUNA_GPU").ok().as_deref());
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
            // Wynik starszego żądania jest ignorowany: liczy się najnowsze.
            let pasted = app
                .paste_text
                .lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some((seq, text)) = pasted {
                if seq == app.paste_seq {
                    if let Some(text) = text {
                        if !text.is_empty() {
                            app.queue(Event::Paste(text));
                        }
                    }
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
    // `wl_data_device` musi powstać **przed** pierwszym `commit` powierzchni.
    // Smithay wysyła aktualną selekcję tylko przy zmianie focusu albo selekcji;
    // jeśli urządzenie powstanie dopiero po zmapowaniu okna (czyli po nadaniu
    // focusu), nowy klient nie dostaje żadnej oferty schowka i `Ctrl+V` nic nie
    // wkleja aż do następnej zmiany okna. Tworzymy je od razu dla pierwszego
    // `wl_seat`, a `new_capability` tylko dba o fallback dla późniejszych seatów.
    let seat_state = SeatState::new(&globals, &qh);
    let initial_seat = seat_state.seats().next();
    let data_device = match (&data_device_manager, &initial_seat) {
        (Some(manager), Some(seat)) => Some(manager.get_data_device(&qh, seat)),
        _ => None,
    };
    let primary_device = match (&primary_manager, &initial_seat) {
        (Some(manager), Some(seat)) => Some(manager.get_selection_device(&qh, seat)),
        _ => None,
    };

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
    // dla pustego pulpitu (`compact_when_empty`) zaczynamy od 1×1 zamiast alokować
    // pełnoekranowy bufor przed pierwszą klatką.
    let compact_when_empty = config
        .layer
        .as_ref()
        .is_some_and(|l| l.compact_when_empty);
    let initial_layer_size = config.layer.as_ref().map(|l| l.size);
    let (iw, ih) = if compact_when_empty && config.transparent && viewport.is_some() {
        (1, 1)
    } else {
        match &config.layer {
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
        }
    };
    let renderer = new_wayland_renderer(&conn, target.surface(), config.monospace, iw, ih);
    // W trybie `wl_egl_window` (zero-copy) nie alokujemy w ogóle `SlotPool` `wl_shm`
    // (oszczędność ~15,8 MiB SHM na okno 1080p).
    let pool = if renderer.is_direct_present() {
        None
    } else {
        Some(SlotPool::new((iw as usize * ih as usize * 4).max(1024), &shm)?)
    };

    // Wybrany zestaw i styl ikon są wspólne dla wszystkich procesów libLuny.
    let icons = IconSettings::load();
    libluna_core::icons::set_active_icon_set(icons.effective_external());
    libluna_core::icons::set_active_icon_theme(icons.theme);

    // Watch `$XDG_CONFIG_HOME/luna` with `inotify` so idle windows sleep with 0 CPU wakeups
    // instead of polling `stat()`/`read()` every 100–250 ms.
    let has_inotify = register_config_inotify(&event_loop.handle());

    let mut app = App {
        renderer,
        registry_state: RegistryState::new(&globals),
        seat_state,
        output_state,
        shm,
        loop_handle: event_loop.handle(),
        exit: false,
        pool,
        width: iw,
        height: ih,
        buffer_size: (iw, ih),
        scale: 1.0,
        system_dark: config.system_dark,
        theme_stamp: None,
        window_stamp: None,
        last_appearance_check: Instant::now() - APPEARANCE_POLL,
        has_inotify,
        appearance_dirty: true,
        icons_stamp: IconSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        font_stamp: libluna_core::fonts::FontSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        panel_stamp: libluna_core::PanelSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok()),
        global_menu_active: libluna_core::PanelSettings::load().shows_global_menu(),
        global_menu_client: crate::global_menu::GlobalMenuClient::new(),
        transparent: config.transparent,
        compact_when_empty,
        buffers: [None, None],
        has_presented_frame: false,
        last_scene_damage: None,
        buffer_format: None,
        target,
        configured: config.layer.is_none(),
        window_configured: false,
        compositor: compositor.clone(),
        viewport,
        fractional_scale,
        qh: qh.clone(),
        keyboard: None,
        pointer: None,
        seat: initial_seat,
        last_serial: 0,
        last_pointer_serial: 0,
        last_pointer_pos: None,
        last_title_click: None,
        axis_source: None,
        scroll_velocity: ScrollVelocityTracker::new(),
        data_device_manager,
        data_device,
        clipboard_source: None,
        clipboard_text: None,
        primary_manager,
        primary_device,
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
        paste_seq: 0,
        pending_paste: None,
        modifiers: Modifiers::NONE,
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
        frame_callback_pending: None,
        frame_deadline: None,
        motion_redraw: false,
        input_region: RefCell::new(InputRegion::Auto),
        // Domyślnie regionu **nie dotykamy** (okna mają pełny obszar, panele liczą go
        // z alfy). Dopiero jawna zmiana tworzy `wl_region`.
        applied_input_region: Some(InputRegion::Auto),
        layer_size: RefCell::new(None),
        applied_layer_size: initial_layer_size,
        applied_opaque_size: None,
        stats: std::env::var("LUNA_STATS").is_ok(),
        stat_frames: 0,
        stat_skipped: 0,
        stat_ms_draw: 0.0,
        stat_ms_present: 0.0,
        stat_report: Instant::now(),
        last_tick: Instant::now(),
        maximized: false,
        window_app_id: config.app_id.clone(),
        window_title: config.title.clone(),
        wake,
        escape_to_exit: config.escape_to_exit,
        watch_clipboard: config.watch_clipboard,
        middle_click_paste: config.middle_click_paste,
        on_poll: config.on_poll.clone(),
    };

    while !app.exit {
        let now = Instant::now();
        // Zaplanowana klatka (np. zegar) — sprawdzamy **przed** wyliczeniem timeoutu,
        // żeby przeterminowany deadline narysował się od razu zamiast spać 100 ms.
        if let Some(deadline) = app.frame_deadline {
            if now >= deadline {
                app.frame_deadline = None;
                app.needs_redraw = true;
            }
        }
        if let Some(sent_at) = app.frame_callback_pending {
            if now.saturating_duration_since(sent_at) >= FRAME_CALLBACK_TIMEOUT {
                app.frame_callback_pending = None;
            }
        }

        let can_draw_now =
            app.needs_redraw && app.configured && app.frame_callback_pending.is_none();
        let mut timeout = if can_draw_now {
            Some(Duration::ZERO)
        } else if app.has_inotify {
            None
        } else {
            Some(APPEARANCE_POLL)
        };

        if app.needs_redraw && app.configured {
            if let Some(sent_at) = app.frame_callback_pending {
                let remain =
                    FRAME_CALLBACK_TIMEOUT.saturating_sub(now.saturating_duration_since(sent_at));
                timeout = min_timeout(timeout, remain);
            }
        }
        if let Some(deadline) = app.frame_deadline {
            timeout = min_timeout(timeout, deadline.saturating_duration_since(now));
        }

        event_loop.dispatch(timeout, &mut app)?;

        let after = Instant::now();
        if let Some(deadline) = app.frame_deadline {
            if after >= deadline {
                app.frame_deadline = None;
                app.needs_redraw = true;
            }
        }
        if let Some(sent_at) = app.frame_callback_pending {
            if after.saturating_duration_since(sent_at) >= FRAME_CALLBACK_TIMEOUT {
                app.frame_callback_pending = None;
            }
        }

        app.refresh_appearance();
        if app.needs_redraw && app.configured && app.frame_callback_pending.is_none() {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteKind {
    Clipboard,
    Primary,
}

/// One slot in the 2-buffer `wl_shm` ring, tracking buffer-age damage so double-buffering
/// copies only the union of missed damage rects instead of the entire framebuffer.
struct ShmSlot {
    buffer: Buffer,
    /// `None` = fresh slot (must receive a full copy).
    /// `Some(None)` = slot matches `last_frame` completely.
    /// `Some(Some(rect))` = slot is stale only inside `rect`.
    stale: Option<Option<DamageRect>>,
}

struct App {
    /// MUST stay declared before `target` (`wl_surface`) and `conn` (`wl_display`)
    /// so `EGLSurface` and `wl_egl_window` are destroyed before the Wayland objects.
    renderer: Box<dyn Renderer>,
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    #[allow(dead_code)]
    loop_handle: LoopHandle<'static, App>,
    exit: bool,
    /// `wl_shm` pool — lazily omitted when `renderer.is_direct_present()` (zero-copy EGL).
    pool: Option<SlotPool>,
    width: u32,
    height: u32,
    /// Physical pixel size of the currently allocated renderer/SHM buffer
    /// (`(1, 1)` when `compact_when_empty` collapses an empty transparent layer).
    buffer_size: (u32, u32),
    scale: f64,
    system_dark: bool,
    /// `theme.conf` timestamp — detects theme changes in other processes.
    theme_stamp: Option<std::time::SystemTime>,
    /// `window.conf` timestamp — changing decorations triggers window repaint.
    window_stamp: Option<std::time::SystemTime>,
    /// `icons.conf` timestamp — chosen icon set takes effect system-wide.
    icons_stamp: Option<std::time::SystemTime>,
    /// `font.conf` timestamp — font from Settings takes effect without restart.
    font_stamp: Option<std::time::SystemTime>,
    /// `panel.conf` timestamp — toggling Global Menu / Split mode updates apps live.
    panel_stamp: Option<std::time::SystemTime>,
    /// Cached `PanelSettings::shows_global_menu()` value for `Frame::global_menu_active`.
    global_menu_active: bool,
    /// Lazy Unix-socket client publishing Global Menu trees to Selene.
    global_menu_client: crate::global_menu::GlobalMenuClient,
    /// When configuration files were last polled (fallback when `inotify` is unavailable).
    last_appearance_check: Instant,
    /// Whether `$XDG_CONFIG_HOME/luna` is watched via `inotify` (zero idle wakeups).
    has_inotify: bool,
    /// Set by `inotify` (or at startup) when config files may have changed.
    appearance_dirty: bool,
    /// Whether the surface background should be transparent (panels/OSD).
    transparent: bool,
    /// Collapse empty transparent layers to a 1×1 `wp_viewporter` buffer.
    compact_when_empty: bool,
    /// Persistent 2-slot `wl_shm` ring buffer with per-slot buffer-age damage tracking.
    buffers: [Option<ShmSlot>; 2],
    /// Whether at least one frame for the current size/scale has already been presented.
    has_presented_frame: bool,
    /// Physical damage rect from `Scene::damage_bounds` for `eglSwapBuffersWithDamage`.
    last_scene_damage: Option<DamageRect>,
    /// Format chosen for shm buffers (`Abgr/Xbgr` = no swizzle; `Argb` = fallback).
    buffer_format: Option<wl_shm::Format>,
    target: Target,
    /// A layer surface makes sense only after the first configure.
    configured: bool,
    /// Whether an `xdg_toplevel` has received at least one `configure`.
    window_configured: bool,
    compositor: CompositorState,
    /// `wp_viewport` — maps a physically sized buffer to the logical surface size.
    viewport: Option<WpViewport>,
    /// `wp_fractional_scale_v1` — exact (fractional) surface scale factor.
    fractional_scale: Option<WpFractionalScaleV1>,
    /// Event queue — needed to create input regions at runtime.
    qh: QueueHandle<App>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Last `wl_seat` — needed for `xdg_toplevel.move`/`resize`.
    seat: Option<wl_seat::WlSeat>,
    /// Serial of the last input event (required by `wl_data_device.set_selection`).
    last_serial: u32,
    /// Serial of the last **pointer press** (required by `move`/`resize`).
    last_pointer_serial: u32,
    /// Position of the last pointer press (for header double-click detection).
    last_pointer_pos: Option<Point>,
    /// Last left button press on the title bar: `(position, time)`.
    last_title_click: Option<(Point, Instant)>,
    /// Last `axis_source` from `wl_pointer` — sctk delivers it in a separate event
    /// with zero value, and subsequent `axis` events do not repeat the source. Without remembering it,
    /// it is impossible to distinguish a wheel from a touchpad when scaling the step.
    axis_source: Option<wl_pointer::AxisSource>,
    /// Sliding velocity estimator for continuous touchpad scrolling (`wl_pointer.axis_stop`).
    scroll_velocity: ScrollVelocityTracker,
    /// Clipboard manager (may be unavailable in an old compositor).
    data_device_manager: Option<DataDeviceManagerState>,
    /// Clipboard device for the active seat.
    data_device: Option<DataDevice>,
    /// Kept while our offer is the current selection — otherwise `Drop`
    /// would destroy `wl_data_source` and the clipboard would "die" right after copying.
    clipboard_source: Option<CopyPasteSource>,
    /// Text currently offered on the clipboard (sent on demand to another application).
    clipboard_text: Option<String>,
    /// Primary selection manager (optional).
    primary_manager: Option<PrimarySelectionManagerState>,
    /// Primary selection device for the active seat.
    primary_device: Option<PrimarySelectionDevice>,
    /// The PRIMARY source must live as long as it is the current selection.
    primary_source: Option<PrimarySelectionSource>,
    /// Text offered in the primary selection.
    primary_text: Option<String>,
    /// Active file drag source — must live until the end of the operation.
    drag_source: Option<DragSource>,
    /// Files offered in the ongoing drag.
    drag_paths: Option<Vec<PathBuf>>,
    /// Last drag position **from another application** (for the `Drop` event).
    drag_pos: Option<Point>,
    /// Whether the compositor chose moving (rather than copying).
    drag_move: bool,
    /// Result of reading `text/uri-list` from the dropped offer.
    drop_data: Arc<Mutex<Option<(Point, bool, Vec<PathBuf>)>>>,
    /// One dropped-data read at a time.
    drop_busy: Arc<AtomicBool>,
    /// Wayland connection — `flush` after requesting a clipboard read.
    conn: Connection,
    /// Clipboard read result `(request sequence, text)`, passed from the thread to the loop.
    paste_text: Arc<Mutex<Option<(u64, Option<String>)>>>,
    /// Sequence number of the newest paste request — older results are ignored.
    paste_seq: u64,
    /// Paste that could not start yet because no selection offer was available.
    pending_paste: Option<PasteKind>,
    modifiers: Modifiers,
    /// Previous frame (RGBA8888) — for determining the damage rectangle.
    last_frame: Vec<u8>,
    /// Previously drawn scene — for skipping `renderer.draw` when commands
    /// are identical (saves rasterization on "no-change" frames).
    last_scene: Scene,
    /// Size/scale/background for which `last_scene` is current.
    last_scene_key: Option<(u32, u32, u64, Color)>,
    settings: ThemeSettings,
    /// Resolved theme together with the style from the file; `None` = needs recalculation.
    theme_cache: Option<Theme>,
    scene: Scene,
    render: Box<RenderFn>,
    pending_events: Vec<Event>,
    needs_redraw: bool,
    /// A pointer enter/leave must reach the screen even on layer surfaces where
    /// plain motion is throttled; otherwise a hover preview could stay visible.
    ///
    /// Pointer enter/leave must reach the screen even on layer
    /// surfaces where plain motion is throttled — otherwise a hover preview
    /// could stay visible on screen.
    force_present: bool,
    /// A motion event requested a frame while motion redraw was enabled. That
    /// frame must be presented even if the callback disables motion redraw while
    /// rendering it (e.g. the pointer just left the hovered element).
    ///
    /// A motion event requested a frame with motion redraw enabled. Such a
    /// frame must be presented even if the callback disables refresh while
    /// drawing it (e.g. the cursor just left the element).
    motion_present: bool,
    actions: WindowActions,
    /// The application requested another frame (animation in progress).
    frame_requested: bool,
    /// Timestamp when a `wl_surface.frame` callback was attached to the last commit.
    frame_callback_pending: Option<Instant>,
    /// Deadline for the next frame scheduled by the application (e.g. clock).
    frame_deadline: Option<Instant>,
    /// Whether cursor motion alone should trigger redraw (see [`Frame::set_motion_redraw`]).
    motion_redraw: bool,
    /// Requested surface input region.
    input_region: RefCell<InputRegion>,
    /// Region actually set (so we do not create a new `wl_region` every frame).
    applied_input_region: Option<InputRegion>,
    /// Pending logical size requested via [`Frame::set_layer_size`].
    layer_size: RefCell<Option<(u32, u32)>>,
    /// Logical size last sent to `zwlr_layer_surface_v1.set_size`.
    applied_layer_size: Option<(u32, u32)>,
    /// Logical size last sent to `wl_surface.set_opaque_region` (for opaque `wl_egl_window` surfaces).
    applied_opaque_size: Option<(u32, u32)>,
    /// Diagnostics (`LUNA_STATS=1`): cost of drawing and presenting the buffer.
    stats: bool,
    stat_frames: u64,
    /// Frames skipped by damage lite (identical to the previous one).
    stat_skipped: u64,
    stat_ms_draw: f64,
    stat_ms_present: f64,
    stat_report: Instant,
    /// Timestamp of the previous frame (for computing `dt`).
    last_tick: Instant,
    maximized: bool,
    /// Last window app id and title — used by the minimize fallback.
    ///
    /// Last `app_id` and window title — used by the minimize fallback.
    window_app_id: String,
    window_title: String,
    /// Loop wake handle (e.g. from the D-Bus thread).
    wake: WakeHandle,
    /// Whether `Escape` closes the application (see [`AppConfig::escape_to_exit`]).
    escape_to_exit: bool,
    /// Whether to listen for clipboard changes (`Event::ClipboardChanged`).
    watch_clipboard: bool,
    /// Middle press pastes the primary selection (`Event::Paste`).
    middle_click_paste: bool,
    /// Application poll callback (see [`AppConfig::poll`]).
    on_poll: Option<Rc<dyn Fn() -> bool>>,
}

/// Target surface: a regular window or a layer surface (panel/dock).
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
/// Asks Selene to minimize this window over its control socket. The minimize
/// button in client-side decorations uses this fallback because Selene advertises
/// xdg-shell 6 (without `set_minimized` from version 7).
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
        push_pending_event(&mut self.pending_events, event);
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

    /// Key repeated by SCTK — forwarded as `Pressed` with `repeat: true`.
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

    /// Clears persistent SHM buffers and forces a full present on the next frame
    /// (called only when the physical buffer size or scale actually changes).
    fn clear_buffers(&mut self) {
        self.buffers = [None, None];
        self.has_presented_frame = false;
    }

    /// Detects theme changes saved by another process (e.g. Quick Panel in the shell)
    /// and updates the "system dark" state for Auto mode.
    ///
    /// When `inotify` watches `$XDG_CONFIG_HOME/luna`, filesystem checks only run when
    /// the kernel notifies of a change (zero idle wakeups). Otherwise falls back to
    /// [`APPEARANCE_POLL`].
    fn refresh_appearance(&mut self) {
        if self.has_inotify {
            if self.appearance_dirty {
                self.appearance_dirty = false;
                self.refresh_appearance_files();
            }
        } else if self.last_appearance_check.elapsed() >= APPEARANCE_POLL {
            self.last_appearance_check = Instant::now();
            self.refresh_appearance_files();
        }
        // Aplikacja może zgłosić własny tani stan zewnętrzny (np. tłumaczenia),
        // który ma wymusić przerysowanie po zmianie.
        if self.on_poll.as_ref().is_some_and(|poll| poll()) {
            self.needs_redraw = true;
        }
    }

    fn refresh_appearance_files(&mut self) {
        let stamp = ThemeSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if stamp.is_some() && stamp != self.theme_stamp {
            self.theme_stamp = stamp;
            self.settings = ThemeSettings::load();
            self.theme_cache = None;
            self.renderer.reload_fonts();
            let icons = IconSettings::load();
            libluna_core::icons::set_active_icon_set(icons.effective_external());
            libluna_core::icons::set_active_icon_theme(icons.theme);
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
        let panel_stamp = libluna_core::PanelSettings::config_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok());
        if panel_stamp != self.panel_stamp {
            self.panel_stamp = panel_stamp;
            let active = libluna_core::PanelSettings::load().shows_global_menu();
            if active != self.global_menu_active {
                self.global_menu_active = active;
                self.needs_redraw = true;
            }
        }
        let effective = libluna_core::appearance::system_dark();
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

    /// Resolves the theme for current settings (with any style from a file).
    ///
    /// The result is cached because `resolve_themed` reads style directories and a
    /// `.theme` file; otherwise every frame (even in a panel) would do I/O.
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
        let mut rendered_any = self.render_frame(theme, &events, dt);

        // Jeśli domknięcie zmieniło motyw w trakcie, przerysuj bez zdarzeń.
        let mut guard = 0;
        while self.settings.is_dirty() && guard < 4 {
            self.settings.clear_dirty();
            self.theme_cache = None;
            theme = self.resolved_theme();
            rendered_any |= self.render_frame(theme, &[], dt);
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
        // Region wejścia i rozmiar warstwy ustawiamy **przed** ewentualnym wczesnym powrotem —
        // zmiana regionu lub rozmiaru (otwarcie/zamknięcie popupu) musi trafić do kompozytora.
        let input_changed = self.apply_input_region();
        let layer_resized = self.apply_layer_size();
        let surface_changed = input_changed || layer_resized;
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
            if surface_changed {
                self.target.commit();
            }
            return;
        }

        let t_present = Instant::now();
        // Gdy `Scene::same_as` pominął rysowanie i poprzednia klatka już jest na ekranie,
        // pomijamy `present()` razem z pełnym skanem `diff_bounds` (~8 MiB przy 1080p).
        let presented = if !rendered_any && self.has_presented_frame {
            if surface_changed {
                self.target.commit();
            }
            false
        } else {
            self.present(surface_changed)
        };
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

        // Aplikacja poprosiła o kolejną klatkę (animacja):
        // - gdy klatka została wysłana (`presented`), czekamy na `wl_surface.frame`
        //   (zsynchronizowane z odświeżaniem monitora: 60/120/144 Hz),
        // - gdy nic się wizualnie nie zmieniło (`!presented`), taktujemy ponowienie
        //   przez `frame_deadline` (~60 Hz), żeby nie kręcić się w pętli 100% CPU.
        if self.frame_requested {
            if presented {
                self.needs_redraw = true;
            } else {
                let next = Instant::now() + FRAME_INTERVAL;
                self.frame_deadline = Some(match self.frame_deadline {
                    Some(existing) => existing.min(next),
                    None => next,
                });
            }
        }
    }

    /// Detects a **double press on the window header**.
    ///
    /// libLuna applications report `begin_move` on every press on the title
    /// bar, so this is the most reliable place for the standard "double-click =
    /// maximize / restore": there is no need to repeat this logic in every
    /// window separately. The second click no longer starts dragging.
    fn register_title_click(&mut self) -> bool {
        let Some(position) = self.last_pointer_pos else {
            return false;
        };
        let now = Instant::now();
        let double = is_title_double_click(self.last_title_click, now, position);
        self.last_title_click = if double { None } else { Some((position, now)) };
        double
    }

    /// Executes window actions reported during the frame.
    fn apply_actions(&mut self) {
        if let Some(text) = self.actions.clipboard.take() {
            self.set_clipboard(text.clone());
            // `Ctrl+C` wypełnia też selekcję pierwotną — środkowy przycisk
            // w innych aplikacjach (także X11) wklei to samo bez osobnego wyboru.
            if self.actions.primary.is_none() {
                self.set_primary(text);
            }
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
                Some(text) => {
                    // Starszy odczyt w tle nie może nadpisać świeżego lokalnego wklejenia.
                    self.paste_seq = self.paste_seq.wrapping_add(1);
                    self.queue(Event::Paste(text));
                }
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
                Some(text) => {
                    self.paste_seq = self.paste_seq.wrapping_add(1);
                    self.queue(Event::Paste(text));
                }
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
        // Detekcja dwukliku musi być **przed** pożyczeniem `self.target` (metoda
        // bierze `&mut self`, a `window` pożycza pole `target`).
        let title_double = want_move && self.register_title_click();
        if std::env::var("LUNA_DEBUG_INPUT").is_ok() && (want_move || want_resize.is_some()) {
            eprintln!(
                "platform: actions move={want_move} resize={want_resize:?} seat={} target_window={}",
                self.seat.is_some(),
                matches!(&self.target, Target::Window(_))
            );
        }
        if let Target::Window(window) = &self.target {
            if let Some(menu_update) = self.actions.global_menu.take() {
                match menu_update {
                    Some(wire) => self.global_menu_client.publish(
                        &wire,
                        &self.loop_handle,
                        |app, action_id| {
                            app.queue(Event::MenuAction(action_id));
                        },
                        |app| {
                            app.global_menu_client.mark_disconnected();
                        },
                    ),
                    None => self.global_menu_client.clear(&self.loop_handle),
                }
            }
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
            if self.actions.toggle_maximize || title_double {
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
                    if want_move && !title_double {
                        window.move_(&seat, serial);
                    } else if let Some(edges) = want_resize {
                        window.resize(&seat, serial, resize_edge(edges));
                    }
                }
            }
        }
    }

    /// Sets the system clipboard via `wl_data_device`.
    ///
    /// `wl_data_source` must stay alive while other applications can read
    /// the clipboard — so we keep it in `clipboard_source`, and the content in
    /// `clipboard_text` (sent in [`DataSourceHandler::send_request`]).
    fn set_clipboard(&mut self, text: String) {
        // Nowa treść unieważnia starsze odczyty schowka w tle.
        self.paste_seq = self.paste_seq.wrapping_add(1);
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

    /// Sets the primary selection (PRIMARY). No formats required — it is always text.
    fn set_primary(&mut self, text: String) {
        self.paste_seq = self.paste_seq.wrapping_add(1);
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

    /// Starts Wayland DnD with a list of files (`text/uri-list`).
    ///
    /// The serial must come from a button press — we take the last recorded
    /// pointer button. Absence of `wl_data_device` (old compositor) means that
    /// dragging outside the window simply will not work.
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

    /// Current clipboard offer (captured on the main thread).
    fn clipboard_offer(&self) -> Option<SelectionOffer> {
        self.data_device.as_ref()?.data().selection_offer()
    }

    /// Current primary selection offer.
    fn primary_offer(&self) -> Option<PrimarySelectionOffer> {
        self.primary_device.as_ref()?.data().selection_offer()
    }

    /// Reads clipboard text in a background thread (querying the offer may wait for the source).
    fn request_paste(&mut self) {
        if self.pending_paste == Some(PasteKind::Clipboard) {
            self.pending_paste = None;
        }
        let Some(offer) = self.clipboard_offer() else {
            // Oferta może jeszcze nie dotrzeć (np. świeżo zmapowane okno) —
            // spróbujemy ponownie po zdarzeniu `selection`.
            self.pending_paste = Some(PasteKind::Clipboard);
            return;
        };
        let Some(mime) = pick_clipboard_mime(&offer) else {
            return;
        };
        let conn = self.conn.clone();
        // Serial ostatniego wejścia jest wymagany przez `wl_data_offer.accept`.
        let serial = self.last_serial;
        let slot = Arc::clone(&self.paste_text);
        let wake = self.wake.clone();
        self.paste_seq = self.paste_seq.wrapping_add(1);
        let seq = self.paste_seq;
        let spawned = std::thread::Builder::new()
            .name("luna-paste".into())
            .spawn(move || {
                let text = read_clipboard(&offer, mime, &conn, serial);
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some((seq, text));
                }
                // Wybudź pętlę: wynik trafi do aplikacji jako `Event::Paste`.
                wake.wake();
            });
        if spawned.is_err() {
            self.pending_paste = Some(PasteKind::Clipboard);
        }
    }

    /// Same for the primary selection (middle mouse button).
    fn request_primary_paste(&mut self) {
        if self.pending_paste == Some(PasteKind::Primary) {
            self.pending_paste = None;
        }
        let Some(offer) = self.primary_offer() else {
            self.pending_paste = Some(PasteKind::Primary);
            return;
        };
        let Some(mime) = offer.with_mime_types(pick_text_mime) else {
            return;
        };
        let conn = self.conn.clone();
        let serial = self.last_serial;
        let slot = Arc::clone(&self.paste_text);
        let wake = self.wake.clone();
        self.paste_seq = self.paste_seq.wrapping_add(1);
        let seq = self.paste_seq;
        let spawned = std::thread::Builder::new()
            .name("luna-primary-paste".into())
            .spawn(move || {
                let text = read_primary(&offer, mime, &conn, serial);
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some((seq, text));
                }
                wake.wake();
            });
        if spawned.is_err() {
            self.pending_paste = Some(PasteKind::Primary);
        }
    }

    fn render_frame(&mut self, theme: Theme, events: &[Event], dt: f64) -> bool {
        let (width, height, scale, system_dark) =
            (self.width, self.height, self.scale, self.system_dark);
        let phys_w = (width as f64 * scale).round().max(1.0) as u32;
        let phys_h = (height as f64 * scale).round().max(1.0) as u32;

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
                layer_size,
                global_menu_active,
                wake,
                ..
            } = self;
            let mut frame = Frame {
                scene,
                theme,
                text: renderer.text_layout(),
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
                layer_size: &*layer_size,
                system_dark,
                global_menu_active: *global_menu_active,
                waker: wake.clone(),
            };
            render(&mut frame);
        }

        // Motyw z glassmorphism (np. Aurora): dodaj miękkie tło aurory pod treścią
        // każdego okna. `ui` może wywołać to samo wcześniej — operacja jest idempotentna.
        if theme.glass > 0.01 && !self.transparent {
            self.scene.apply_glass_backdrop(
                libluna_core::Rect::from_xywh(0.0, 0.0, width as f64, height as f64),
                &theme,
            );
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
            return false;
        }

        // Dla pustej przezroczystej warstwy tła (`luna-desktop` bez ikon/widgetów/menu)
        // używamy bufora 1×1 rozciągniętego przez `wp_viewporter` na pełny ekran —
        // 4 bajty VRAM/RAM zamiast 16–96 MiB przy zachowaniu kliknięć i DnD.
        let compact_empty = self.transparent
            && self.compact_when_empty
            && self.scene.is_empty()
            && self.viewport.is_some();
        let (buf_w, buf_h) = if compact_empty {
            (1, 1)
        } else {
            (phys_w, phys_h)
        };
        if (buf_w, buf_h) != self.buffer_size {
            self.clear_buffers();
            self.buffer_size = (buf_w, buf_h);
        }
        self.renderer.resize(buf_w, buf_h);

        // Scena identyczna z poprzednią (i ten sam rozmiar/skala/tło) → nie ma po co
        // rasteryzować. `redraw()` pominie też `present()`, gdy klatka już jest na ekranie.
        let key = (buf_w, buf_h, scale.to_bits(), bg);
        let same_key = self.last_scene_key == Some(key);
        let same = same_key && self.scene.same_as(&self.last_scene);
        if !same {
            // Zawężenie odczytu z GPU: konserwatywny prostokąt różnicy scen.
            // Gdy zmienił się rozmiar, skala albo **tło** (kolor nie jest częścią
            // `Scene`), bierzemy całą klatkę — inaczej zostałby stary obraz.
            let damage = if same_key {
                self.last_scene
                    .damage_bounds(&self.scene, self.renderer.text_layout())
            } else {
                None
            };
            self.last_scene_damage = if self.has_presented_frame {
                damage.and_then(|r| {
                    if r.width() <= 0.0 || r.height() <= 0.0 {
                        None
                    } else {
                        let x0 = ((r.x() * scale).floor() as i64 - 2).clamp(0, i64::from(buf_w))
                            as u32;
                        let y0 = ((r.y() * scale).floor() as i64 - 2).clamp(0, i64::from(buf_h))
                            as u32;
                        let x1 = ((r.right() * scale).ceil() as i64 + 2)
                            .clamp(0, i64::from(buf_w)) as u32;
                        let y1 = ((r.bottom() * scale).ceil() as i64 + 2)
                            .clamp(0, i64::from(buf_h)) as u32;
                        (x1 > x0 && y1 > y0).then_some(DamageRect {
                            x: x0,
                            y: y0,
                            width: x1 - x0,
                            height: y1 - y0,
                        })
                    }
                })
            } else {
                None
            };
            self.renderer.draw_damage(&self.scene, scale, bg, damage);
            std::mem::swap(&mut self.scene, &mut self.last_scene);
            self.last_scene_key = Some(key);
            true
        } else {
            false
        }
    }

    fn present(&mut self, force_commit: bool) -> bool {
        let (width, height) = (self.width, self.height);
        let (phys_w, phys_h) = self.buffer_size;

        // Zero-copy native Wayland EGL (`wl_egl_window` + `eglSwapBuffersWithDamage`):
        // omija `glReadPixels`, `diff_bounds`, `last_frame` i kopiowanie do `wl_shm`.
        if self.renderer.is_direct_present() {
            if !self.transparent {
                self.apply_opaque_region(width, height);
            }
            let surface = self.target.surface();
            if let Some(viewport) = &self.viewport {
                viewport.set_destination(width as i32, height as i32);
            } else {
                surface.set_buffer_scale(self.scale.round().max(1.0) as i32);
            }
            surface.frame(&self.qh, surface.clone());
            self.frame_callback_pending = Some(Instant::now());
            let dmg = self.last_scene_damage.take();
            if self.renderer.present_surface(dmg) {
                self.has_presented_frame = true;
                return true;
            }
        }

        let stride = phys_w as i32 * 4;
        let pool = self.pool.get_or_insert_with(|| {
            SlotPool::new((phys_w as usize * phys_h as usize * 4).max(1024), &self.shm)
                .expect("lazy shm pool allocation")
        });

        // Damage lite: porównanie z poprzednią klatką pozwala pominąć commit,
        // gdy nic się nie zmieniło, i zawęzić `damage_buffer` do realnego obszaru.
        let pixels = self.renderer.data();
        // Backend mógł odczytać z GPU tylko fragment klatki — wtedy i diff robimy
        // w tym fragmencie (reszta bufora jest identyczna z poprzednią klatką).
        let damage = if !self.has_presented_frame {
            Some(DamageRect {
                x: 0,
                y: 0,
                width: phys_w,
                height: phys_h,
            })
        } else {
            match self.renderer.last_readback() {
                Some(r) if r.width() < 1.0 || r.height() < 1.0 => None,
                Some(r) => diff_bounds_in(
                    &self.last_frame,
                    pixels,
                    phys_w,
                    phys_h,
                    readback_region(r, phys_w, phys_h),
                ),
                None => diff_bounds(&self.last_frame, pixels, phys_w, phys_h),
            }
        };
        let Some(damage) = damage else {
            // Klatka identyczna — bez kopiowania i bez nowego bufora. Commit jest
            // potrzebny tylko wtedy, gdy zmienił się inny stan powierzchni (np. region
            // wejścia), bo inaczej zmiana czekałaby do najbliższej zmiany pikseli.
            if force_commit {
                self.target.commit();
            }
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

        // Prawdziwy 2-slotowy ring buforów `wl_shm`: wybieramy wolny slot (zwolniony
        // przez kompozytor) albo alokujemy drugi, jeśli pierwszy jest wciąż w użyciu.
        let slot_idx = if let Some(idx) = self.buffers.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|s| pool.canvas(&s.buffer).is_some())
        }) {
            idx
        } else if let Some(idx) = self.buffers.iter().position(|slot| slot.is_none()) {
            let (buffer, _) = pool
                .create_buffer(phys_w as i32, phys_h as i32, stride, format)
                .expect("shm buffer allocation");
            self.buffers[idx] = Some(ShmSlot {
                buffer,
                stale: None,
            });
            idx
        } else {
            // Bardzo rzadki przypadek: oba bufory zajęte przez kompozytor → odśwież slot 0.
            let (buffer, _) = pool
                .create_buffer(phys_w as i32, phys_h as i32, stride, format)
                .expect("fallback shm buffer allocation");
            self.buffers[0] = Some(ShmSlot {
                buffer,
                stale: None,
            });
            0
        };

        let slot = self.buffers[slot_idx].as_mut().expect("selected shm slot");
        let canvas = pool
            .canvas(&slot.buffer)
            .expect("selected shm slot canvas must be writable");

        let count = (phys_w as usize * phys_h as usize)
            .min(canvas.len() / 4)
            .min(pixels.len() / 4);
        let direct = matches!(format, wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888);
        let rows = (count / phys_w.max(1) as usize) as u32;
        let surface_damage = clamp_damage(damage, phys_w, rows);
        if surface_damage.width == 0 || surface_damage.height == 0 {
            if force_commit {
                self.target.commit();
            }
            return false;
        }

        // Buffer-age = 2: do bufora SHM kopiujemy tylko brakujący obszar (dla świeżego
        // slotu cały ekran, dla reużytego sumę zmian od jego ostatniej prezentacji),
        // natomiast kompozytorowi zgłaszamy wyłącznie bieżący `surface_damage`.
        let copy_damage = match slot.stale {
            None => DamageRect {
                x: 0,
                y: 0,
                width: phys_w,
                height: rows,
            },
            Some(None) => surface_damage,
            Some(Some(prev)) => clamp_damage(union_damage(prev, surface_damage), phys_w, rows),
        };
        copy_region(canvas, pixels, phys_w, copy_damage, direct);
        slot.stale = Some(None);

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
            surface_damage.x as i32,
            surface_damage.y as i32,
            surface_damage.width as i32,
            surface_damage.height as i32,
        );
        // Prosimy kompozytor o callback po zeskanowaniu klatki (synchronizacja z VSync
        // 60/120/144 Hz zamiast stałego timera 16 ms).
        surface.frame(&self.qh, surface.clone());
        self.frame_callback_pending = Some(Instant::now());
        slot.buffer.attach_to(surface).expect("buffer attach");
        self.target.commit();

        // Drugi slot w ringu musi pamiętać, że pominięto na nim `surface_damage`.
        let other_idx = 1 - slot_idx;
        if let Some(other) = self.buffers[other_idx].as_mut() {
            if let Some(ref mut prev) = other.stale {
                *prev = Some(match *prev {
                    Some(old) => union_damage(old, surface_damage),
                    None => surface_damage,
                });
            }
        }

        if self.last_frame.len() == pixels.len() {
            copy_region(&mut self.last_frame, pixels, phys_w, surface_damage, true);
        } else {
            self.last_frame.clear();
            self.last_frame.extend_from_slice(pixels);
        }
        self.has_presented_frame = true;
        true
    }

    /// Sets the input region when it changed since the previous frame.
    ///
    /// `InputRegion::Auto` sends an **empty** region — the compositor treats it as
    /// "revert to the region from the alpha channel". `Rects` sends explicit rectangles.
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

    /// Updates `zwlr_layer_surface_v1.set_size` when [`Frame::set_layer_size`]
    /// requested a different logical size. Takes effect on the next `commit`.
    fn apply_layer_size(&mut self) -> bool {
        let Some(desired) = self.layer_size.borrow_mut().take() else {
            return false;
        };
        if self.applied_layer_size == Some(desired) {
            return false;
        }
        if let Target::Layer(ls) = &self.target {
            ls.set_size(desired.0, desired.1);
            self.applied_layer_size = Some(desired);
            return true;
        }
        false
    }

    /// Announces the full window area as opaque to the compositor so an RGBA8
    /// `wl_egl_window` surface still qualifies for occlusion culling & direct scanout.
    fn apply_opaque_region(&mut self, width: u32, height: u32) {
        if self.applied_opaque_size == Some((width, height)) {
            return;
        }
        let surface = self.target.surface().clone();
        let region = self.compositor.wl_compositor().create_region(&self.qh, ());
        region.add(0, 0, width as i32, height as i32);
        surface.set_opaque_region(Some(&region));
        region.destroy();
        self.applied_opaque_size = Some((width, height));
    }

}

fn min_timeout(current: Option<Duration>, candidate: Duration) -> Option<Duration> {
    Some(match current {
        Some(c) => c.min(candidate),
        None => candidate,
    })
}

fn union_damage(a: DamageRect, b: DamageRect) -> DamageRect {
    if a.width == 0 || a.height == 0 {
        return b;
    }
    if b.width == 0 || b.height == 0 {
        return a;
    }
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.x.saturating_add(a.width).max(b.x.saturating_add(b.width));
    let y1 = a
        .y
        .saturating_add(a.height)
        .max(b.y.saturating_add(b.height));
    DamageRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// Registers a Linux `inotify` watch on `$XDG_CONFIG_HOME/luna` inside `calloop` so
/// idle windows wake up **only** when a configuration file actually changes.
fn register_config_inotify(handle: &LoopHandle<'static, App>) -> bool {
    let Some(dir) = ThemeSettings::config_path().and_then(|p| p.parent().map(PathBuf::from)) else {
        return false;
    };
    let _ = std::fs::create_dir_all(&dir);
    let Ok(c_dir) = CString::new(dir.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    let raw_fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if raw_fd < 0 {
        return false;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
    let mask = libc::IN_CLOSE_WRITE
        | libc::IN_MOVED_TO
        | libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_ATTRIB;
    let wd = unsafe { libc::inotify_add_watch(fd.as_raw_fd(), c_dir.as_ptr(), mask) };
    if wd < 0 {
        return false;
    }
    let source = Generic::new(fd, Interest::READ, Mode::Level);
    handle
        .insert_source(source, |_, fd, app| {
            let mut buf = [0u8; 4096];
            loop {
                let n = unsafe {
                    libc::read(
                        fd.as_raw_fd(),
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                    )
                };
                if n <= 0 {
                    break;
                }
            }
            app.appearance_dirty = true;
            Ok(PostAction::Continue)
        })
        .is_ok()
}

/// Appends an event to the pending queue, coalescing consecutive pointer-motion events.
///
/// The compositor can deliver several motion events in one batch, but only the latest
/// position matters for a frame. Returns `true` when the event replaced an earlier motion.
fn push_pending_event(pending: &mut Vec<Event>, event: Event) -> bool {
    match event {
        Event::PointerMotion {
            position,
            modifiers,
        } => {
            if let Some(Event::PointerMotion {
                position: prev_position,
                modifiers: prev_modifiers,
            }) = pending.last_mut()
            {
                *prev_position = position;
                *prev_modifiers = modifiers;
                true
            } else {
                pending.push(Event::PointerMotion {
                    position,
                    modifiers,
                });
                false
            }
        }
        other => {
            pending.push(other);
            false
        }
    }
}

/// Converts a readback rectangle from the backend (physical pixels) into a `DamageRect`
/// clamped to the surface.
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

/// Clamps a rectangle to the buffer size (never out of bounds).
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

/// Copies only the `damage` rectangle from `src` to `dst` (RGB(A) → target order).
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

/// Reads the current clipboard selection as text (background thread).
///
/// We prefer UTF-8; the 4 MiB limit protects against an "infinite" clipboard.
/// `flush` is necessary — without it the `wl_data_offer.receive` request would not
/// reach the source and the read would wait forever.
fn read_clipboard(
    offer: &SelectionOffer,
    mime: String,
    conn: &Connection,
    serial: u32,
) -> Option<String> {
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

/// Reads the primary selection (PRIMARY) — always as text.
///
/// SCTK does not expose `zwp_primary_selection_offer_v1.accept`, but Wayland
/// sources send data on `receive` alone; `accept` is only a hint
/// for X11 sources (the bridge handles XWM).
fn read_primary(
    offer: &PrimarySelectionOffer,
    mime: String,
    conn: &Connection,
    _serial: u32,
) -> Option<String> {
    let pipe = offer.receive(mime).ok()?;
    let _ = conn.flush();
    let bytes = read_selection_pipe(&pipe)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Best text MIME type from the offer's list.
fn pick_text_mime(types: &[String]) -> Option<String> {
    types
        .iter()
        .filter_map(|mime| clipboard_mime_rank(mime).map(|rank| (rank, mime)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, mime)| mime.clone())
}

/// Chooses the best available MIME type for pasted text.
///
/// Order: UTF-8 → `text/plain` → `UTF8_STRING` → older X11 types.
/// We compare case-insensitively because clients write `charset=UTF-8`
/// and `charset=utf-8` interchangeably.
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

/// MIME type rank (lower = better); `None` for non-text types.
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

/// Writes clipboard content to the receiving application's pipe.
///
/// Small payloads go straight to the fd; larger text is written on a worker
/// thread so a slow or non-reading destination cannot stall the UI event loop.
fn write_selection_pipe(mut fd: WritePipe, body: Vec<u8>) {
    use std::io::Write;

    const INLINE_LIMIT: usize = 32 * 1024;
    if body.len() <= INLINE_LIMIT {
        let _ = fd.write_all(&body);
        let _ = fd.flush();
        return;
    }
    let _ = std::thread::Builder::new()
        .name("luna-clipboard-write".into())
        .spawn(move || {
            let _ = fd.write_all(&body);
            let _ = fd.flush();
        });
}

/// Reads data from the clipboard pipe with time and size limits.
///
/// The clipboard source may not close `fd` (e.g. when the application crashes) — `read_to_end`
/// would hang the thread forever and block subsequent pastes.
fn read_selection_pipe(pipe: &ReadPipe) -> Option<Vec<u8>> {
    use std::os::fd::AsRawFd;

    const LIMIT: usize = 4 * 1024 * 1024;
    let fd = pipe.as_raw_fd();
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            // Źródło nie zdążyło nic wysłać — traktuj jak błąd, nie jak pusty schowek.
            return if out.is_empty() { None } else { Some(out) };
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
            return if out.is_empty() { None } else { Some(out) };
        }
        if pollfd.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
            return if out.is_empty() { None } else { Some(out) };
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

/// Converts a `wl_pointer.axis` event into a logical-pixel delta.
///
/// The protocol can describe the same motion in two ways: `axis` (pixels, used
/// by touchpads) and `axis_discrete`/`axis_value120` (wheel notches). We take
/// **one** unit for the whole application:
///
/// - wheel (`source=Wheel`, also without a source when `discrete` is present) →
///   `notches × `[`SCROLL_NOTCH_PX`](libluna_core::SCROLL_NOTCH_PX),
/// - touchpad (`Finger`/`Continuous`) → `axis` unchanged (already pixels).
///
/// Sliding-window velocity tracker for continuous touchpad scroll gestures.
///
/// Collects recent `(timestamp, dx, dy)` samples and computes the release
/// velocity (in logical pixels per second) when `wl_pointer.axis_stop` fires.
#[derive(Debug, Default)]
struct ScrollVelocityTracker {
    samples: Vec<(Instant, f64, f64)>,
}

impl ScrollVelocityTracker {
    const WINDOW: Duration = Duration::from_millis(120);
    const MAX_IDLE: Duration = Duration::from_millis(80);
    const MIN_DT: f64 = 0.008;
    const MIN_SPEED: f64 = 60.0;
    const MAX_SPEED: f64 = 4800.0;

    fn new() -> Self {
        Self {
            samples: Vec::with_capacity(12),
        }
    }

    fn clear(&mut self) {
        self.samples.clear();
    }

    fn push(&mut self, now: Instant, dx: f64, dy: f64) {
        // Reversing direction starts a fresh fling estimate.
        if let Some(&(_, _, last_dy)) = self.samples.last() {
            if (dy > 0.0 && last_dy < 0.0) || (dy < 0.0 && last_dy > 0.0) {
                self.samples.clear();
            }
        }
        self.samples.push((now, dx, dy));
        self.prune(now);
    }

    fn prune(&mut self, now: Instant) {
        self.samples
            .retain(|(t, _, _)| now.saturating_duration_since(*t) <= Self::WINDOW);
        if self.samples.len() > 16 {
            let drop_n = self.samples.len() - 16;
            self.samples.drain(..drop_n);
        }
    }

    fn velocity(&mut self, now: Instant) -> (f64, f64) {
        self.prune(now);
        let Some(&(last_t, _, _)) = self.samples.last() else {
            return (0.0, 0.0);
        };
        if now.saturating_duration_since(last_t) > Self::MAX_IDLE {
            return (0.0, 0.0);
        }
        let first_t = self.samples[0].0;
        let span = now
            .saturating_duration_since(first_t)
            .as_secs_f64()
            .max(Self::MIN_DT);
        let (sum_x, sum_y) = self
            .samples
            .iter()
            .fold((0.0, 0.0), |(ax, ay), &(_, dx, dy)| (ax + dx, ay + dy));
        let clean = |v: f64| {
            let speed = (v / span).clamp(-Self::MAX_SPEED, Self::MAX_SPEED);
            if speed.abs() < Self::MIN_SPEED {
                0.0
            } else {
                speed
            }
        };
        (clean(sum_x), clean(sum_y))
    }
}

/// Compositors send `axis` in standard pixels (15 per notch).
/// A wheel without `discrete` (protocol v8+: `axis_value120`, which sctk 0.19 does not
/// map) is therefore scaled from 15 px to [`SCROLL_NOTCH_PX`] — thanks to this,
/// one notch is still one application step, and external clients get
/// standard values.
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

/// The scale from `wp_fractional_scale_v1` is in 120ths (180 = 1.5×).
fn fractional_scale_factor(raw: u32) -> f64 {
    (raw as f64 / 120.0).max(1.0)
}

/// Edge bitmask (1=top, 2=bottom, 4=left, 8=right) → `xdg_toplevel::ResizeEdge`.
/// Maximum interval between clicks that count as a double-click.
const TITLE_DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How many pixels the cursor may "drift" between clicks (hand tremor).
const TITLE_DOUBLE_CLICK_SLOP: f64 = 8.0;

/// Whether `position` at `now` is a second click after `last`.
///
/// Extracted from [`App::register_title_click`] so it can be tested
/// without a Wayland window.
fn is_title_double_click(last: Option<(Point, Instant)>, now: Instant, position: Point) -> bool {
    last.is_some_and(|(previous, at)| {
        now.saturating_duration_since(at) < TITLE_DOUBLE_CLICK
            && (previous.x - position.x).abs() <= TITLE_DOUBLE_CLICK_SLOP
            && (previous.y - position.y).abs() <= TITLE_DOUBLE_CLICK_SLOP
    })
}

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
            self.clear_buffers();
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
        self.frame_callback_pending = None;
        if self.frame_requested || !self.pending_events.is_empty() {
            self.needs_redraw = true;
        }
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

/// Clamps a window size to the compositor-provided `xdg_toplevel.bounds`.
///
/// Compositors (Selene included) send usable work-area bounds so a client
/// does not create a window larger than a small display (e.g. 1200×820 on
/// 1024×768). A missing/zero bound leaves the client's own size untouched.
fn fit_to_bounds(width: u32, height: u32, bounds: Option<(u32, u32)>) -> (u32, u32) {
    match bounds {
        Some((max_w, max_h)) if max_w > 0 && max_h > 0 => (width.min(max_w), height.min(max_h)),
        _ => (width, height),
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
        // Compositor wysyła `xdg_toplevel.bounds` (np. strefę roboczą ekranu bez
        // panelu). Uwzględniamy ją, żeby okno zbyt duże dla 1024×768 nie otwierało
        // się poza ekranem — klient nie może liczyć tylko na `initial_size`.
        let (mut width, mut height) = fit_to_bounds(
            configure.new_size.0.map(|v| v.get()).unwrap_or(self.width),
            configure.new_size.1.map(|v| v.get()).unwrap_or(self.height),
            configure.suggested_bounds,
        );
        width = width.max(1);
        height = height.max(1);
        if std::env::var("LUNA_DEBUG_INPUT").is_ok() {
            eprintln!(
                "platform: configure size={:?} -> {width}x{height} bounds={:?} state={:?}",
                configure.new_size, configure.suggested_bounds, configure.state
            );
        }
        let size_changed = width != self.width || height != self.height;
        let first_configure = !self.window_configured;
        self.window_configured = true;
        if size_changed {
            self.clear_buffers();
            self.frame_callback_pending = None;
            self.width = width;
            self.height = height;
        }
        // Synchronizuj stan z kompozytorem — okno może zostać zmaksymalizowane
        // także z panelu/przełącznika, nie tylko przyciskiem w HeaderBarze.
        let maximized = configure.state.contains(WindowState::MAXIMIZED)
            || configure.state.contains(WindowState::FULLSCREEN);
        if maximized != self.maximized {
            self.maximized = maximized;
            self.needs_redraw = true;
        }
        if size_changed || first_configure {
            self.queue(Event::Window(WindowEvent::Resize(Size::new(
                self.width as f64,
                self.height as f64,
            ))));
        }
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
        let width = configure.new_size.0.max(1);
        let height = configure.new_size.1.max(1);
        let size_changed = width != self.width || height != self.height;
        let first_configure = !self.configured;
        if size_changed {
            self.clear_buffers();
            self.frame_callback_pending = None;
            self.width = width;
            self.height = height;
        }
        self.configured = true;
        if size_changed || first_configure {
            self.queue(Event::Window(WindowEvent::Resize(Size::new(
                self.width as f64,
                self.height as f64,
            ))));
        }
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
    /// Luna applications draw their own HeaderBar (CSD), so near the edge they must
    /// ask the compositor for a resize grab — just as the title bar asks for move.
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
                    self.scroll_velocity.clear();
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
                    self.scroll_velocity.clear();
                    // Serial jest wymagany przez `xdg_toplevel.move`/`resize`.
                    self.last_serial = serial;
                    self.last_pointer_serial = serial;
                    self.last_pointer_pos = Some(position);
                    // Środkowy przycisk = wklejenie selekcji pierwotnej (X11).
                    // Aplikacje z własnym handlerem nie włączają tej opcji.
                    if self.middle_click_paste && map_button(button) == PointerButton::Middle {
                        self.request_primary_paste();
                    }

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
                    let continuous = matches!(
                        effective,
                        Some(wl_pointer::AxisSource::Finger | wl_pointer::AxisSource::Continuous)
                    );
                    if !continuous && effective.is_some() {
                        self.scroll_velocity.clear();
                    }
                    let (dx, dy) = axis_scroll_pixels(horizontal, vertical, effective);
                    let now = Instant::now();
                    if dx != 0.0 || dy != 0.0 {
                        if continuous {
                            self.scroll_velocity.push(now, dx, dy);
                        }
                        self.queue(Event::Scroll(ScrollEvent {
                            position,
                            dx,
                            dy,
                            modifiers: self.modifiers,
                        }));
                    }
                    if horizontal.stop || vertical.stop {
                        if continuous {
                            let (mut vx, mut vy) = self.scroll_velocity.velocity(now);
                            if !horizontal.stop {
                                vx = 0.0;
                            }
                            if !vertical.stop {
                                vy = 0.0;
                            }
                            if vx != 0.0 || vy != 0.0 {
                                self.queue(Event::ScrollStop { position, vx, vy });
                            }
                        }
                        self.scroll_velocity.clear();
                        self.axis_source = None;
                    }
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
        fd: WritePipe,
    ) {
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
            write_selection_pipe(fd, body.into_bytes());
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
        if self.pending_paste == Some(PasteKind::Primary) {
            self.pending_paste = None;
            self.request_primary_paste();
        }
    }
}

impl PrimarySelectionSourceHandler for App {
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &ZwpPrimarySelectionSourceV1,
        _mime: String,
        fd: WritePipe,
    ) {
        let is_primary = self
            .primary_source
            .as_ref()
            .is_some_and(|owned| owned.inner().id() == source.id());
        if !is_primary {
            return;
        }
        if let Some(text) = self.primary_text.clone() {
            write_selection_pipe(fd, text.into_bytes());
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
        if self.pending_paste == Some(PasteKind::Clipboard) {
            self.pending_paste = None;
            self.request_paste();
        }
    }

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        self.read_drop(device);
    }
}

impl App {
    /// Accepts a drag offer if it contains files (`text/uri-list`).
    ///
    /// Without `accept`, the source is told that dropping is impossible
    /// (and e.g. a browser shows "forbidden").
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

    /// Reads `text/uri-list` from the dropped offer in a background thread.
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
                state.clear_buffers();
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

/// A `text/uri-list` line for a single path (`file:///home/…`).
///
/// We encode everything except unreserved characters and `/` — spaces, `#`, `?`
/// and non-ASCII characters must be percent-encoded, otherwise the recipient truncates the path.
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

/// First MIME type from the offer suitable for files (`text/uri-list`, then `text/plain`).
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

/// Decodes `%XX` (UTF-8) from a URI path.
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

/// Converts `file://…` into a local path (supports `file:///…` and `file://localhost/…`).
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

/// Parses `text/uri-list` (CRLF lines, `#` comments).
pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines().filter_map(uri_to_path).collect()
}

/// Parses a path list (one per line) — fallback for recipients sending `text/plain`.
pub fn parse_path_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.starts_with('/'))
        .map(|line| PathBuf::from(percent_decode(line)))
        .collect()
}

/// Contents of `text/uri-list` (CRLF lines, empty line at the end).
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
    fn scroll_velocity_tracker_computes_fling_and_resets_on_idle_or_reversal() {
        let t0 = Instant::now();
        let mut tracker = ScrollVelocityTracker::new();
        tracker.push(t0, 0.0, 20.0);
        tracker.push(t0 + Duration::from_millis(20), 0.0, 20.0);
        tracker.push(t0 + Duration::from_millis(40), 0.0, 20.0);
        let (vx, vy) = tracker.velocity(t0 + Duration::from_millis(50));
        assert_eq!(vx, 0.0);
        assert!((vy - 1200.0).abs() < 1.0, "expected ~1200 px/s, got {vy}");
        // Idle past MAX_IDLE yields zero velocity (no phantom fling).
        let (_, idle_vy) = tracker.velocity(t0 + Duration::from_millis(200));
        assert_eq!(idle_vy, 0.0);
        // Reversing direction clears old positive samples.
        tracker.push(t0 + Duration::from_millis(210), 0.0, 25.0);
        tracker.push(t0 + Duration::from_millis(230), 0.0, -30.0);
        let (_, rev_vy) = tracker.velocity(t0 + Duration::from_millis(240));
        assert!(rev_vy < 0.0, "expected negative velocity after reversal, got {rev_vy}");
    }

    #[test]
    fn title_double_click_needs_two_close_clicks_in_time() {
        let start = Instant::now();
        let position = Point::new(120.0, 16.0);
        let first = Some((position, start));

        // Dwa kliknięcia w to samo miejsce w 200 ms = dwuklik.
        assert!(is_title_double_click(
            first,
            start + Duration::from_millis(200),
            position
        ));
        // Za późno — to dwa osobne kliknięcia (przeciąganie okna).
        assert!(!is_title_double_click(
            first,
            start + Duration::from_millis(700),
            position
        ));
        // Za daleko — użytkownik przesunął kursor, więc nie ma dwukliku.
        assert!(!is_title_double_click(
            first,
            start + Duration::from_millis(100),
            Point::new(200.0, 16.0)
        ));
        // Pierwsze kliknięcie nigdy nie jest dwuklikiem.
        assert!(!is_title_double_click(None, start, position));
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
    fn app_config_poll_accepts_a_stateful_closure() {
        use std::cell::Cell;
        use std::rc::Rc;

        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let config = AppConfig::new("App").poll(move || {
            counter.set(counter.get() + 1);
            counter.get() == 2
        });
        let poll = config.on_poll.as_ref().expect("poll hook registered");
        assert!(!poll());
        assert!(poll());
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn gpu_is_preferred_unless_explicitly_disabled() {
        assert!(gpu_requested(None));
        assert!(gpu_requested(Some("1")));
        assert!(gpu_requested(Some("yes")));
        assert!(!gpu_requested(Some("")));
        assert!(!gpu_requested(Some("0")));
        assert!(egl_window_requested(None));
        assert!(egl_window_requested(Some("1")));
        assert!(!egl_window_requested(Some("0")));
        assert!(!egl_window_requested(Some("")));
    }

    #[test]
    fn consecutive_pointer_motion_is_coalesced() {
        use libluna_core::{Modifiers, Point};

        let mut pending = Vec::new();
        let motion = |x: f64| Event::PointerMotion {
            position: Point::new(x, x),
            modifiers: Modifiers::NONE,
        };
        assert!(!push_pending_event(&mut pending, motion(1.0)));
        assert!(push_pending_event(&mut pending, motion(2.0)));
        assert!(push_pending_event(&mut pending, motion(3.0)));
        assert_eq!(pending.len(), 1);
        assert_eq!(
            pending[0],
            motion(3.0),
            "only the latest motion position should reach the frame"
        );

        // A non-motion event stays between motions: motion after a button press is kept.
        assert!(!push_pending_event(&mut pending, Event::PointerLeave));
        assert!(!push_pending_event(&mut pending, motion(4.0)));
        assert_eq!(pending.len(), 3);
        assert_eq!(pending[1], Event::PointerLeave);
        assert_eq!(pending[2], motion(4.0));
    }

    #[test]
    fn window_size_is_clamped_to_compositor_bounds() {
        assert_eq!(fit_to_bounds(1200, 820, Some((1024, 728))), (1024, 728));
        assert_eq!(fit_to_bounds(980, 720, Some((1024, 728))), (980, 720));
        assert_eq!(fit_to_bounds(1200, 820, None), (1200, 820));
        assert_eq!(fit_to_bounds(1200, 820, Some((0, 0))), (1200, 820));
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

    #[test]
    fn union_damage_combines_bounding_boxes_and_skips_empty() {
        let empty = DamageRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        let a = DamageRect {
            x: 10,
            y: 20,
            width: 30,
            height: 40,
        };
        let b = DamageRect {
            x: 25,
            y: 5,
            width: 50,
            height: 15,
        };
        assert_eq!(union_damage(empty, a), a);
        assert_eq!(union_damage(a, empty), a);
        assert_eq!(
            union_damage(a, b),
            DamageRect {
                x: 10,
                y: 5,
                width: 65,
                height: 55,
            }
        );
    }

    #[test]
    fn min_timeout_picks_shortest_duration() {
        let d10 = Duration::from_millis(10);
        let d50 = Duration::from_millis(50);
        assert_eq!(min_timeout(None, d50), Some(d50));
        assert_eq!(min_timeout(Some(d50), d10), Some(d10));
        assert_eq!(min_timeout(Some(d10), d50), Some(d10));
    }
}
