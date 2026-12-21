//! Natywne okno druku `org.freedesktop.impl.portal.Print`.
//!
//! Pokazuje listę drukarek z CUPS (`lpstat`) w widgetach libLuny. Po
//! potwierdzeniu zwraca nazwę wybranej drukarki; zlecenie zadania robi
//! `dbus.rs` przez `libluna_services::printers::submit_reader`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_channel::Sender;
use libluna_core::printers::Snapshot;
use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Event, KeyEvent, Point, PointerButton, Rect, Size, Theme, ThemeSettings,
    WindowEvent,
};
use libluna_i18n::LunaI18n;
use libluna_platform::{run as run_app, AppConfig, Frame, WakeHandle};
use libluna_render::{Scene, TextLayout};
use libluna_widgets::display::ellipsize;
use libluna_widgets::{
    Button, ButtonVariant, ControlsSide, HeaderBar, IconName, Item, ItemKind, ItemView, PaintCtx,
    Surface, Toolbar, ToolbarState, WindowControl,
};

const KEY_ESCAPE: u32 = 0xff1b;
const KEY_ENTER: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_HOME: u32 = 0xff50;
const KEY_UP: u32 = 0xff52;
const KEY_DOWN: u32 = 0xff54;
const KEY_END: u32 = 0xff57;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

pub struct PrintRequest {
    pub title: String,
    pub cancel: Arc<AtomicBool>,
    pub wake: Arc<Mutex<Option<WakeHandle>>>,
    pub reply: Sender<PrintReply>,
}

#[derive(Debug, Clone, Default)]
pub struct PrintReply {
    pub cancelled: bool,
    pub printer: Option<String>,
}

struct PrintDialog {
    i18n: Rc<RefCell<LunaI18n>>,
    title: String,
    snapshot: Snapshot,
    view: ItemView,
    selected: Option<usize>,
    cancel: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<WakeHandle>>>,
    reply: Sender<PrintReply>,
    pending_reply: Option<PrintReply>,
    pointer: Option<Point>,
    controls_hover: Option<WindowControl>,
    last_click: Option<(usize, Instant)>,
    pending_minimize: bool,
    pending_maximize: bool,
}

impl PrintDialog {
    #[cfg(test)]
    fn new(request: PrintRequest, snapshot: Snapshot) -> Self {
        Self::with_i18n(
            request,
            snapshot,
            Rc::new(RefCell::new(crate::i18n::new("en"))),
        )
    }

    fn with_i18n(request: PrintRequest, snapshot: Snapshot, i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let selected = snapshot
            .printers
            .iter()
            .position(|printer| printer.is_default)
            .or_else(|| (!snapshot.printers.is_empty()).then_some(0));
        let mut view = ItemView::default();
        let items = {
            let runtime = i18n.borrow();
            snapshot
                .printers
                .iter()
                .map(|printer| item_for(printer, &runtime))
                .collect()
        };
        view.set_items(items);
        view.set_selected(selected);
        let title = if request.title.trim().is_empty() {
            i18n.borrow().tr("Print").to_owned()
        } else {
            request.title
        };
        Self {
            i18n,
            title,
            snapshot,
            view,
            selected,
            cancel: request.cancel,
            wake: request.wake,
            reply: request.reply,
            pending_reply: None,
            pointer: None,
            controls_hover: None,
            last_click: None,
            pending_minimize: false,
            pending_maximize: false,
        }
    }

    fn submit(&mut self) {
        if self.pending_reply.is_some() {
            return;
        }
        let Some(index) = self.selected else {
            return;
        };
        let Some(printer) = self.snapshot.printers.get(index) else {
            return;
        };
        if !printer.enabled {
            // Wyłączona drukarka odrzuci zadanie w CUPS; lepiej nie udawać sukcesu.
            return;
        }
        self.pending_reply = Some(PrintReply {
            cancelled: false,
            printer: Some(printer.name.clone()),
        });
    }

    fn cancel(&mut self) {
        if self.pending_reply.is_none() {
            self.pending_reply = Some(PrintReply {
                cancelled: true,
                printer: None,
            });
        }
    }

    fn select(&mut self, index: usize) {
        if index < self.snapshot.printers.len() {
            self.selected = Some(index);
            self.view.set_selected(Some(index));
        }
    }

    fn move_selection(&mut self, delta: i32, list: Rect, theme: &Theme) {
        if self.snapshot.printers.is_empty() {
            return;
        }
        let current = self.selected.unwrap_or(0) as i32;
        let next = (current + delta).clamp(0, self.snapshot.printers.len() as i32 - 1) as usize;
        self.select(next);
        self.ensure_visible(next, list, theme);
    }

    fn ensure_visible(&mut self, index: usize, list: Rect, theme: &Theme) {
        let row = self.view.slot_rect(list, index, theme);
        if row.y() < list.y() {
            self.view
                .set_scroll(self.view.scroll() - (list.y() - row.y()));
        } else if row.bottom() > list.bottom() {
            self.view
                .set_scroll(self.view.scroll() + (row.bottom() - list.bottom()));
        }
        self.view.clamp_scroll(list, theme);
    }

    fn can_submit(&self) -> bool {
        self.selected
            .and_then(|index| self.snapshot.printers.get(index))
            .is_some_and(|printer| printer.enabled)
    }

    fn handle_events(&mut self, events: &[Event], size: Size, theme: &Theme) -> bool {
        let layout = Layout::compute(size, theme);
        let header = HeaderBar::new().controls(ControlsSide::Right);
        let mut move_window = false;
        for event in events {
            match event {
                Event::PointerButton(button)
                    if button.button == PointerButton::Left
                        && button.state == ButtonState::Pressed =>
                {
                    let position = button.position;
                    if let Some(control) = header.control_at(layout.header, theme, position) {
                        match control {
                            WindowControl::Close => self.cancel(),
                            WindowControl::Minimize => self.pending_minimize = true,
                            WindowControl::Maximize => self.pending_maximize = true,
                        }
                        continue;
                    }
                    if layout.cancel.contains(position) {
                        self.cancel();
                        continue;
                    }
                    if layout.accept.contains(position) {
                        self.submit();
                        continue;
                    }
                    if let Some(index) = self.view.index_at(layout.list, position, theme) {
                        let double = self
                            .last_click
                            .is_some_and(|(last, at)| last == index && at.elapsed() < DOUBLE_CLICK);
                        self.select(index);
                        self.last_click = Some((index, Instant::now()));
                        if double {
                            self.submit();
                        }
                        continue;
                    }
                    if layout.header.contains(position) {
                        move_window = true;
                    }
                }
                Event::PointerMotion { position, .. } => {
                    self.pointer = Some(*position);
                    self.controls_hover = header.control_at(layout.header, theme, *position);
                }
                Event::PointerLeave => {
                    self.pointer = None;
                    self.controls_hover = None;
                }
                Event::Scroll(scroll) if layout.list.contains(scroll.position) => {
                    self.view.set_scroll(self.view.scroll() + scroll.dy);
                    self.view.clamp_scroll(layout.list, theme);
                }
                Event::Key(key) if key.state == ButtonState::Pressed => {
                    self.handle_key(key, layout.list, theme);
                }
                Event::Window(WindowEvent::CloseRequested) => self.cancel(),
                _ => {}
            }
        }
        move_window
    }

    fn handle_key(&mut self, key: &KeyEvent, list: Rect, theme: &Theme) {
        match key.keysym {
            KEY_ESCAPE => self.cancel(),
            KEY_ENTER | KEY_KP_ENTER => self.submit(),
            KEY_UP => self.move_selection(-1, list, theme),
            KEY_DOWN => self.move_selection(1, list, theme),
            KEY_HOME if !self.snapshot.printers.is_empty() => {
                self.select(0);
                self.ensure_visible(0, list, theme);
            }
            KEY_END if !self.snapshot.printers.is_empty() => {
                let last = self.snapshot.printers.len() - 1;
                self.select(last);
                self.ensure_visible(last, list, theme);
            }
            _ => {}
        }
    }

    fn paint(&self, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
        let layout = Layout::compute(size, theme);
        let mut ctx = PaintCtx::new(scene, theme, text);
        let header = HeaderBar::new().controls(ControlsSide::Right);
        header.paint(&mut ctx, layout.header, self.controls_hover);
        let toolbar = Toolbar::new()
            .icon(IconName::Printer)
            .title(self.title.clone());
        let area = header.controls_layout(layout.header, theme).content;
        toolbar.paint(&mut ctx, area, ToolbarState::pointer(self.pointer));
        Surface::view().paint(&mut ctx, layout.body);
        let i18n = self.i18n.borrow();
        let subtitle = if self.snapshot.available {
            i18n.tr("Choose a printer")
        } else {
            i18n.tr("Printing service is unavailable")
        };
        let subtitle = ellipsize(
            &subtitle,
            (layout.body.width() - 24.0).max(1.0),
            theme.typography.body.size,
            text,
        );
        ctx.label_left(
            layout.body.x() + theme.spacing.md,
            layout.subtitle.center().y,
            &subtitle,
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
        self.view.paint(&mut ctx, layout.list);
        if self.snapshot.printers.is_empty() {
            let empty = match self
                .snapshot
                .error
                .as_deref()
                .filter(|message| !message.trim().is_empty())
            {
                Some(message) => message.to_owned(),
                None => i18n.tr("No printers available").to_owned(),
            };
            ctx.label_center(
                layout.list.center().x,
                layout.list.center().y,
                &empty,
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
        let mut cancel = Button::new(i18n.tr("Cancel"));
        cancel.set_hovered(self.pointer.is_some_and(|p| layout.cancel.contains(p)));
        cancel.paint(&mut ctx, layout.cancel);
        let mut accept = Button::new(i18n.tr("Print"))
            .variant(ButtonVariant::Suggested)
            .enabled(self.can_submit());
        accept.set_hovered(self.pointer.is_some_and(|p| layout.accept.contains(p)));
        accept.paint(&mut ctx, layout.accept);
    }
}

struct Layout {
    header: Rect,
    body: Rect,
    subtitle: Rect,
    list: Rect,
    cancel: Rect,
    accept: Rect,
}

impl Layout {
    fn compute(size: Size, theme: &Theme) -> Self {
        let pad = theme.spacing.xl.max(16.0);
        let row = 34.0;
        let header = Rect::from_xywh(0.0, 0.0, size.width, theme.metrics.headerbar.height);
        let body = Rect::from_xywh(
            pad,
            header.bottom() + theme.spacing.md,
            (size.width - 2.0 * pad).max(1.0),
            (size.height - header.bottom() - 2.0 * theme.spacing.md - row - theme.spacing.md)
                .max(1.0),
        );
        let subtitle = Rect::from_xywh(body.x(), body.y(), body.width(), 26.0);
        let list = Rect::from_xywh(
            body.x(),
            subtitle.bottom() + theme.spacing.sm,
            body.width(),
            (body.bottom() - subtitle.bottom() - theme.spacing.sm).max(1.0),
        );
        let bottom_y = size.height - pad - row;
        let accept = Rect::from_xywh(size.width - pad - 120.0, bottom_y, 120.0, row);
        let cancel = Rect::from_xywh(accept.x() - theme.spacing.sm - 100.0, bottom_y, 100.0, row);
        Self {
            header,
            body,
            subtitle,
            list,
            cancel,
            accept,
        }
    }
}

fn item_for(printer: &libluna_core::printers::Printer, i18n: &LunaI18n) -> Item {
    let detail = if printer.is_default {
        format!("{} · {}", i18n.tr("Default"), printer.info)
    } else {
        printer.info.clone()
    };
    Item::new(printer.name.clone())
        .detail(detail)
        .kind(ItemKind::File)
}

/// Otwiera okno druku i czeka na wybór drukarki.
pub fn run(
    request: PrintRequest,
    i18n: Rc<RefCell<LunaI18n>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let snapshot = libluna_services::printers::snapshot();
    let mut dialog = PrintDialog::with_i18n(request, snapshot, Rc::clone(&i18n));
    let title = dialog.title.clone();
    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();
    let reply = dialog.reply.clone();
    let answered = Arc::new(AtomicBool::new(false));
    let poll_i18n = Rc::clone(&i18n);
    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Portal")
        .initial_size(540, 460)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);
    let answered_in_frame = answered.clone();
    let result = run_app(config, move |frame: &mut Frame| {
        let theme = frame.settings().resolve_themed(frame.system_dark());
        if let Ok(mut slot) = dialog.wake.lock() {
            if slot.is_none() {
                *slot = Some(frame.waker());
            }
        }
        let move_window = dialog.handle_events(frame.events, frame.size, &theme);
        if dialog.pending_minimize {
            dialog.pending_minimize = false;
            frame.minimize();
        }
        if dialog.pending_maximize {
            dialog.pending_maximize = false;
            frame.toggle_maximize();
        }
        if move_window {
            frame.begin_move();
        }
        if dialog.cancel.load(Ordering::Relaxed) {
            dialog.cancel();
        }
        dialog.paint(frame.scene, frame.size, &theme, frame.text);
        if let Some(reply_value) = dialog.pending_reply.take() {
            let _ = dialog.reply.send_blocking(reply_value);
            answered_in_frame.store(true, Ordering::Relaxed);
            frame.close();
        }
    });
    if !answered.load(Ordering::Relaxed) {
        let _ = reply.send_blocking(PrintReply {
            cancelled: true,
            printer: None,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::printers::Printer;

    fn snapshot() -> Snapshot {
        Snapshot {
            available: true,
            printers: vec![
                Printer {
                    name: "Office_HP".to_owned(),
                    info: "is idle.".to_owned(),
                    is_default: true,
                    enabled: true,
                    uri: None,
                },
                Printer {
                    name: "Old_Laser".to_owned(),
                    info: "disabled".to_owned(),
                    is_default: false,
                    enabled: false,
                    uri: None,
                },
            ],
            default: Some("Office_HP".to_owned()),
            error: None,
        }
    }

    fn request() -> (PrintRequest, async_channel::Receiver<PrintReply>) {
        let (reply, incoming) = async_channel::bounded(1);
        (
            PrintRequest {
                title: "Print".to_owned(),
                cancel: Arc::new(AtomicBool::new(false)),
                wake: Arc::new(Mutex::new(None)),
                reply,
            },
            incoming,
        )
    }

    #[test]
    fn default_printer_is_selected_first() {
        let (req, _incoming) = request();
        let dialog = PrintDialog::new(req, snapshot());
        assert_eq!(dialog.selected, Some(0));
        assert!(dialog.can_submit());
    }

    #[test]
    fn disabled_printer_cannot_be_printed() {
        let (req, _incoming) = request();
        let mut dialog = PrintDialog::new(req, snapshot());
        dialog.select(1);
        dialog.submit();
        assert!(dialog.pending_reply.is_none());
    }

    #[test]
    fn submitting_and_cancelling_return_expected_replies() {
        let (req, _incoming) = request();
        let mut dialog = PrintDialog::new(req, snapshot());
        dialog.submit();
        let reply = dialog.pending_reply.take().unwrap();
        assert!(!reply.cancelled);
        assert_eq!(reply.printer.as_deref(), Some("Office_HP"));

        let (req, _incoming) = request();
        let mut dialog = PrintDialog::new(req, snapshot());
        dialog.cancel();
        let reply = dialog.pending_reply.take().unwrap();
        assert!(reply.cancelled);
        assert!(reply.printer.is_none());
    }

    #[test]
    fn escape_cancels_and_enter_prints() {
        let (req, _incoming) = request();
        let mut dialog = PrintDialog::new(req, snapshot());
        let key = |keysym| KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: libluna_core::Modifiers::NONE,
            repeat: false,
        };
        let list = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        let theme = Theme::dark();
        dialog.handle_key(&key(KEY_ESCAPE), list, &theme);
        assert!(dialog.pending_reply.take().unwrap().cancelled);

        let (req, _incoming) = request();
        let mut dialog = PrintDialog::new(req, snapshot());
        dialog.handle_key(&key(KEY_ENTER), list, &theme);
        assert_eq!(
            dialog.pending_reply.take().unwrap().printer.as_deref(),
            Some("Office_HP")
        );
    }
}
