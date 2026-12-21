//! Natywne okno zgody `org.freedesktop.impl.portal.Access`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_channel::Sender;
use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Event, KeyEvent, Point, PointerButton, Rect, Size, Theme, ThemeSettings,
    WindowEvent,
};
use libluna_i18n::LunaI18n;
use libluna_platform::{run as run_app, AppConfig, Frame, WakeHandle};
use libluna_render::{Scene, TextLayout};
use libluna_widgets::display::wrap_text;
use libluna_widgets::{
    Button, ButtonVariant, ControlsSide, HeaderBar, IconName, PaintCtx, Surface, Toolbar,
    ToolbarState, WindowControl,
};

const KEY_ESCAPE: u32 = 0xff1b;
const KEY_ENTER: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_TAB: u32 = 0xff09;

pub struct AccessRequest {
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub deny_label: String,
    pub grant_label: String,
    pub cancel: Arc<AtomicBool>,
    pub wake: Arc<Mutex<Option<WakeHandle>>>,
    pub reply: Sender<AccessReply>,
}

#[derive(Debug, Clone, Default)]
pub struct AccessReply {
    pub cancelled: bool,
    pub granted: bool,
}

struct AccessDialog {
    title: String,
    subtitle: String,
    body: String,
    deny_label: String,
    grant_label: String,
    focus_grant: bool,
    cancel: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<WakeHandle>>>,
    reply: Sender<AccessReply>,
    pending_reply: Option<AccessReply>,
    pointer: Option<Point>,
    controls_hover: Option<WindowControl>,
    pending_minimize: bool,
    pending_maximize: bool,
}

impl AccessDialog {
    #[cfg(test)]
    fn new(request: AccessRequest) -> Self {
        Self::with_i18n(request, &crate::i18n::new("en"))
    }

    fn with_i18n(request: AccessRequest, i18n: &LunaI18n) -> Self {
        let title = if request.title.trim().is_empty() {
            i18n.tr("Permission request").to_owned()
        } else {
            request.title
        };
        let deny_label = if request.deny_label.trim().is_empty() {
            i18n.tr("Deny").to_owned()
        } else {
            request.deny_label
        };
        let grant_label = if request.grant_label.trim().is_empty() {
            i18n.tr("Grant").to_owned()
        } else {
            request.grant_label
        };
        Self {
            title,
            subtitle: request.subtitle,
            body: request.body,
            deny_label,
            grant_label,
            focus_grant: true,
            cancel: request.cancel,
            wake: request.wake,
            reply: request.reply,
            pending_reply: None,
            pointer: None,
            controls_hover: None,
            pending_minimize: false,
            pending_maximize: false,
        }
    }

    fn finish(&mut self, granted: bool) {
        if self.pending_reply.is_none() {
            self.pending_reply = Some(AccessReply {
                cancelled: false,
                granted,
            });
        }
    }

    fn cancel(&mut self) {
        if self.pending_reply.is_none() {
            self.pending_reply = Some(AccessReply {
                cancelled: true,
                granted: false,
            });
        }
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
                    let p = button.position;
                    if let Some(control) = header.control_at(layout.header, theme, p) {
                        match control {
                            WindowControl::Close => self.cancel(),
                            WindowControl::Minimize => self.pending_minimize = true,
                            WindowControl::Maximize => self.pending_maximize = true,
                        }
                    } else if layout.deny.contains(p) {
                        self.finish(false);
                    } else if layout.grant.contains(p) {
                        self.finish(true);
                    } else if layout.header.contains(p) {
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
                Event::Key(key) if key.state == ButtonState::Pressed => {
                    self.handle_key(key);
                }
                Event::Window(WindowEvent::CloseRequested) => self.cancel(),
                _ => {}
            }
        }
        move_window
    }

    fn handle_key(&mut self, key: &KeyEvent) {
        match key.keysym {
            KEY_ESCAPE => self.cancel(),
            KEY_ENTER | KEY_KP_ENTER => self.finish(self.focus_grant),
            KEY_TAB => {
                self.focus_grant = !self.focus_grant;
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
            .icon(IconName::Shield)
            .title(self.title.clone());
        let area = header.controls_layout(layout.header, theme).content;
        toolbar.paint(&mut ctx, area, ToolbarState::pointer(self.pointer));
        Surface::card().paint(&mut ctx, layout.card);
        let inner = layout
            .card
            .deflate(libluna_core::Insets::splat(theme.spacing.lg));
        let mut y = inner.y() + theme.typography.heading.size;
        if !self.subtitle.trim().is_empty() {
            let lines = wrap_text(
                &self.subtitle,
                inner.width(),
                theme.typography.body.size,
                weight::BOLD,
                text,
            );
            for line in lines.into_iter().take(2) {
                ctx.label_left(
                    inner.x(),
                    y,
                    &line,
                    theme.typography.body.size,
                    weight::BOLD,
                    theme.colors.text,
                );
                y += theme.typography.body.line_height;
            }
            y += theme.spacing.sm;
        }
        if !self.body.trim().is_empty() {
            let lines = wrap_text(
                &self.body,
                inner.width(),
                theme.typography.body.size,
                weight::NORMAL,
                text,
            );
            for line in lines.into_iter().take(6) {
                ctx.label_left(
                    inner.x(),
                    y,
                    &line,
                    theme.typography.body.size,
                    weight::NORMAL,
                    theme.colors.dim_text,
                );
                y += theme.typography.body.line_height;
            }
        }
        let mut deny = Button::new(self.deny_label.clone());
        deny.set_hovered(self.pointer.is_some_and(|p| layout.deny.contains(p)));
        deny.paint(&mut ctx, layout.deny);
        let mut grant = Button::new(self.grant_label.clone()).variant(ButtonVariant::Suggested);
        grant.set_hovered(self.pointer.is_some_and(|p| layout.grant.contains(p)));
        grant.paint(&mut ctx, layout.grant);
    }
}

struct Layout {
    header: Rect,
    card: Rect,
    deny: Rect,
    grant: Rect,
}

impl Layout {
    fn compute(size: Size, theme: &Theme) -> Self {
        let pad = theme.spacing.xl.max(16.0);
        let row = 34.0;
        let header = Rect::from_xywh(0.0, 0.0, size.width, theme.metrics.headerbar.height);
        let card = Rect::from_xywh(
            pad,
            header.bottom() + theme.spacing.lg,
            (size.width - 2.0 * pad).max(1.0),
            (size.height - header.bottom() - 2.0 * theme.spacing.lg).max(1.0),
        );
        let grant = Rect::from_xywh(
            card.right() - pad - 120.0,
            card.bottom() - pad - row,
            120.0,
            row,
        );
        let deny = Rect::from_xywh(grant.x() - theme.spacing.sm - 100.0, grant.y(), 100.0, row);
        Self {
            header,
            card,
            deny,
            grant,
        }
    }
}

pub fn run(
    request: AccessRequest,
    i18n: Rc<RefCell<LunaI18n>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut dialog = AccessDialog::with_i18n(request, &i18n.borrow());
    let title = dialog.title.clone();
    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();
    let reply = dialog.reply.clone();
    let answered = Arc::new(AtomicBool::new(false));
    let poll_i18n = Rc::clone(&i18n);
    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Portal")
        .initial_size(520, 320)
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
        if let Some(value) = dialog.pending_reply.take() {
            let _ = dialog.reply.send_blocking(value);
            answered_in_frame.store(true, Ordering::Relaxed);
            frame.close();
        }
    });
    if !answered.load(Ordering::Relaxed) {
        let _ = reply.send_blocking(AccessReply {
            cancelled: true,
            granted: false,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> (AccessRequest, async_channel::Receiver<AccessReply>) {
        let (reply, incoming) = async_channel::bounded(1);
        (
            AccessRequest {
                title: "Title".to_owned(),
                subtitle: "Subtitle".to_owned(),
                body: "Body".to_owned(),
                deny_label: String::new(),
                grant_label: String::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                wake: Arc::new(Mutex::new(None)),
                reply,
            },
            incoming,
        )
    }

    #[test]
    fn grant_and_deny_return_expected_replies() {
        let (first, _incoming) = request();
        let mut dialog = AccessDialog::new(first);
        dialog.finish(true);
        assert!(dialog.pending_reply.as_ref().unwrap().granted);
        assert!(!dialog.pending_reply.as_ref().unwrap().cancelled);

        let (second, _incoming) = request();
        let mut dialog = AccessDialog::new(second);
        dialog.finish(false);
        assert!(!dialog.pending_reply.as_ref().unwrap().granted);
    }

    #[test]
    fn escape_cancels_and_enter_uses_focus() {
        let (first, _incoming) = request();
        let mut dialog = AccessDialog::new(first);
        let key = |keysym| KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: libluna_core::Modifiers::NONE,
            repeat: false,
        };
        dialog.handle_key(&key(KEY_TAB));
        assert!(!dialog.focus_grant);
        dialog.handle_key(&key(KEY_ENTER));
        assert!(!dialog.pending_reply.as_ref().unwrap().granted);

        let (second, _incoming) = request();
        let mut dialog = AccessDialog::new(second);
        dialog.handle_key(&key(KEY_ESCAPE));
        assert!(dialog.pending_reply.as_ref().unwrap().cancelled);
    }
}
