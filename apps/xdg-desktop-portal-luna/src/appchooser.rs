//! Natywne okno wyboru aplikacji (`org.freedesktop.impl.portal.AppChooser`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_channel::Sender;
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
use zbus::zvariant::OwnedValue;

const KEY_ESCAPE: u32 = 0xff1b;
const KEY_ENTER: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_HOME: u32 = 0xff50;
const KEY_UP: u32 = 0xff52;
const KEY_DOWN: u32 = 0xff54;
const KEY_END: u32 = 0xff57;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Żądanie `ChooseApplication` z magistrali D-Bus.
pub struct AppChoiceRequest {
    pub app_id: String,
    pub parent_window: String,
    pub choices: Vec<String>,
    pub title: String,
    pub last_choice: Option<String>,
    pub content_type: Option<String>,
    pub uri: Option<String>,
    pub filename: Option<String>,
    pub activation_token: Option<String>,
    pub cancel: Arc<AtomicBool>,
    pub wake: Arc<Mutex<Option<WakeHandle>>>,
    pub reply: Sender<AppChoiceReply>,
}

impl AppChoiceRequest {
    #[allow(clippy::too_many_arguments)]
    pub fn from_options(
        app_id: String,
        parent_window: String,
        choices: Vec<String>,
        options: &HashMap<String, OwnedValue>,
        cancel: Arc<AtomicBool>,
        wake: Arc<Mutex<Option<WakeHandle>>>,
        reply: Sender<AppChoiceReply>,
    ) -> Self {
        let option = |key: &str| {
            options
                .get(key)
                .and_then(|value| value.downcast_ref::<&str>().ok())
                .map(str::to_owned)
        };
        Self {
            app_id,
            parent_window,
            choices,
            title: option("title").unwrap_or_default(),
            last_choice: option("last_choice"),
            content_type: option("content_type"),
            uri: option("uri"),
            filename: option("filename"),
            activation_token: option("activation_token"),
            cancel,
            wake,
            reply,
        }
    }
}

/// Wynik wyboru aplikacji.
#[derive(Debug, Clone, Default)]
pub struct AppChoiceReply {
    pub cancelled: bool,
    pub choice: Option<String>,
    pub activation_token: Option<String>,
}

#[derive(Debug, Clone)]
struct Choice {
    id: String,
    name: String,
}

struct AppChooser {
    i18n: Rc<RefCell<LunaI18n>>,
    title: String,
    subtitle: String,
    choices: Vec<Choice>,
    view: ItemView,
    selected: Option<usize>,
    cancel: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<WakeHandle>>>,
    reply: Sender<AppChoiceReply>,
    activation_token: Option<String>,
    pending_reply: Option<AppChoiceReply>,
    pointer: Option<Point>,
    controls_hover: Option<WindowControl>,
    last_click: Option<(usize, Instant)>,
    pending_minimize: bool,
    pending_maximize: bool,
}

impl AppChooser {
    #[cfg(test)]
    fn new(request: AppChoiceRequest) -> Self {
        Self::with_i18n(request, Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    fn with_i18n(request: AppChoiceRequest, i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let choices: Vec<Choice> = {
            let runtime = i18n.borrow();
            request
                .choices
                .into_iter()
                .map(|id| Choice {
                    name: desktop_name(&id, &runtime).unwrap_or_else(|| id.clone()),
                    id,
                })
                .collect()
        };
        let selected = request
            .last_choice
            .as_ref()
            .and_then(|last| choices.iter().position(|choice| &choice.id == last))
            .or_else(|| (!choices.is_empty()).then_some(0));
        let default_subtitle = i18n.borrow().tr("Choose an application").to_owned();
        let subtitle = request
            .filename
            .or_else(|| request.uri.map(|uri| shorten_uri(&uri)))
            .or(request.content_type)
            .unwrap_or(default_subtitle);
        let _ = (&request.app_id, &request.parent_window);
        let mut view = ItemView::default();
        view.set_items(choices.iter().map(item_for).collect());
        view.set_selected(selected);
        let title = if request.title.trim().is_empty() {
            i18n.borrow().tr("Open With").to_owned()
        } else {
            request.title
        };
        Self {
            i18n,
            title,
            subtitle,
            choices,
            view,
            selected,
            cancel: request.cancel,
            wake: request.wake,
            reply: request.reply,
            activation_token: request.activation_token,
            pending_reply: None,
            pointer: None,
            controls_hover: None,
            last_click: None,
            pending_minimize: false,
            pending_maximize: false,
        }
    }

    fn choose_selected(&mut self) {
        let Some(index) = self.selected else { return };
        let Some(choice) = self.choices.get(index) else {
            return;
        };
        if self.pending_reply.is_none() {
            self.pending_reply = Some(AppChoiceReply {
                cancelled: false,
                choice: Some(choice.id.clone()),
                activation_token: self.activation_token.clone(),
            });
        }
    }

    fn cancel(&mut self) {
        if self.pending_reply.is_none() {
            self.pending_reply = Some(AppChoiceReply {
                cancelled: true,
                choice: None,
                activation_token: None,
            });
        }
    }

    fn select(&mut self, index: usize) {
        if index < self.choices.len() {
            self.selected = Some(index);
            self.view.set_selected(Some(index));
        }
    }

    fn move_selection(&mut self, delta: i32, list: Rect, theme: &Theme) {
        if self.choices.is_empty() {
            return;
        }
        let current = self.selected.unwrap_or(0) as i32;
        let next = (current + delta).clamp(0, self.choices.len() as i32 - 1) as usize;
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
                        self.choose_selected();
                        continue;
                    }
                    if let Some(index) = self.view.index_at(layout.list, position, theme) {
                        let double = self
                            .last_click
                            .is_some_and(|(last, at)| last == index && at.elapsed() < DOUBLE_CLICK);
                        self.select(index);
                        self.last_click = Some((index, Instant::now()));
                        if double {
                            self.choose_selected();
                        }
                        continue;
                    }
                    if layout.list.contains(position) {
                        self.selected = None;
                        self.view.set_selected(None);
                    } else if layout.header.contains(position) {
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
            KEY_ENTER | KEY_KP_ENTER => self.choose_selected(),
            KEY_UP => self.move_selection(-1, list, theme),
            KEY_DOWN => self.move_selection(1, list, theme),
            KEY_HOME if !self.choices.is_empty() => {
                self.select(0);
                self.ensure_visible(0, list, theme);
            }
            KEY_END if !self.choices.is_empty() => {
                let last = self.choices.len() - 1;
                self.select(last);
                self.ensure_visible(last, list, theme);
            }
            _ => {}
        }
    }

    fn paint(&self, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
        let layout = Layout::compute(size, theme);
        let i18n = self.i18n.borrow();
        let mut ctx = PaintCtx::new(scene, theme, text);
        let header = HeaderBar::new().controls(ControlsSide::Right);
        header.paint(&mut ctx, layout.header, self.controls_hover);
        let toolbar = Toolbar::new().icon(IconName::App).title(self.title.clone());
        let area = header.controls_layout(layout.header, theme).content;
        toolbar.paint(&mut ctx, area, ToolbarState::pointer(self.pointer));
        Surface::view().paint(&mut ctx, layout.body);
        let subtitle = ellipsize(
            &self.subtitle,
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
        if self.choices.is_empty() {
            ctx.label_center(
                layout.list.center().x,
                layout.list.center().y,
                i18n.tr("No applications"),
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
        let mut cancel = Button::new(i18n.tr("Cancel"));
        cancel.set_hovered(self.pointer.is_some_and(|p| layout.cancel.contains(p)));
        cancel.paint(&mut ctx, layout.cancel);
        let mut accept = Button::new(i18n.tr("Open"))
            .variant(ButtonVariant::Suggested)
            .enabled(self.selected.is_some());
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

fn item_for(choice: &Choice) -> Item {
    Item::new(choice.name.clone())
        .detail(choice.id.clone())
        .kind(ItemKind::File)
}

fn shorten_uri(uri: &str) -> String {
    let path = uri
        .strip_prefix("file://")
        .and_then(|rest| rest.strip_prefix("localhost").or(Some(rest)))
        .unwrap_or(uri);
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

fn desktop_name(id: &str, i18n: &LunaI18n) -> Option<String> {
    let file_name = if id.ends_with(".desktop") {
        id.to_owned()
    } else {
        format!("{id}.desktop")
    };
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let mut dirs = Vec::new();
    if let Some(dir) = data_home {
        dirs.push(dir.join("applications"));
    }
    if let Some(dirs_env) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&dirs_env) {
            dirs.push(dir.join("applications"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/share/applications"));
        dirs.push(PathBuf::from("/usr/share/applications"));
    }
    dirs.into_iter()
        .map(|dir| dir.join(&file_name))
        .find_map(|path| parse_desktop_name(&path, i18n))
}

fn parse_desktop_name(path: &Path, i18n: &LunaI18n) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let lang = i18n.language_code();
    let localized = format!("Name[{lang}]");
    let mut fallback = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if key == localized {
            return Some(value.to_owned());
        }
        if key == "Name" {
            fallback = Some(value.to_owned());
        }
    }
    fallback
}

/// Otwiera okno wyboru aplikacji i czeka na wynik.
pub fn run(
    request: AppChoiceRequest,
    i18n: Rc<RefCell<LunaI18n>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut chooser = AppChooser::with_i18n(request, Rc::clone(&i18n));
    let title = chooser.title.clone();
    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();
    let reply = chooser.reply.clone();
    let answered = Arc::new(AtomicBool::new(false));
    let poll_i18n = Rc::clone(&i18n);
    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Portal")
        .initial_size(520, 480)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);
    let answered_in_frame = answered.clone();
    let result = run_app(config, move |frame: &mut Frame| {
        let theme = frame.settings().resolve_themed(frame.system_dark());
        if let Ok(mut slot) = chooser.wake.lock() {
            if slot.is_none() {
                *slot = Some(frame.waker());
            }
        }
        let move_window = chooser.handle_events(frame.events, frame.size, &theme);
        if chooser.pending_minimize {
            chooser.pending_minimize = false;
            frame.minimize();
        }
        if chooser.pending_maximize {
            chooser.pending_maximize = false;
            frame.toggle_maximize();
        }
        if move_window {
            frame.begin_move();
        }
        if chooser.cancel.load(Ordering::Relaxed) {
            chooser.cancel();
        }
        chooser.paint(frame.scene, frame.size, &theme, frame.text);
        if let Some(reply_value) = chooser.pending_reply.take() {
            let _ = chooser.reply.send_blocking(reply_value);
            answered_in_frame.store(true, Ordering::Relaxed);
            frame.close();
        }
    });
    if !answered.load(Ordering::Relaxed) {
        let _ = reply.send_blocking(AppChoiceReply {
            cancelled: true,
            ..AppChoiceReply::default()
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(choices: &[&str], last_choice: Option<&str>) -> AppChoiceRequest {
        let (reply, _incoming) = async_channel::bounded(1);
        AppChoiceRequest {
            app_id: "org.example.App".to_owned(),
            parent_window: String::new(),
            choices: choices.iter().map(|id| (*id).to_owned()).collect(),
            title: "Open With".to_owned(),
            last_choice: last_choice.map(str::to_owned),
            content_type: Some("image/png".to_owned()),
            uri: None,
            filename: Some("photo.png".to_owned()),
            activation_token: Some("token".to_owned()),
            cancel: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(Mutex::new(None)),
            reply,
        }
    }

    #[test]
    fn last_choice_is_selected_when_available() {
        let chooser = AppChooser::new(request(
            &["org.a.One.desktop", "org.b.Two.desktop"],
            Some("org.b.Two.desktop"),
        ));
        assert_eq!(chooser.selected, Some(1));
        assert_eq!(chooser.subtitle, "photo.png");
    }

    #[test]
    fn choosing_returns_selected_id_and_token() {
        let mut chooser = AppChooser::new(request(
            &["org.a.One.desktop", "org.b.Two.desktop"],
            Some("org.b.Two.desktop"),
        ));
        chooser.choose_selected();
        let reply = chooser.pending_reply.expect("odpowiedź");
        assert!(!reply.cancelled);
        assert_eq!(reply.choice.as_deref(), Some("org.b.Two.desktop"));
        assert_eq!(reply.activation_token.as_deref(), Some("token"));
    }

    #[test]
    fn cancelling_sets_cancelled_reply() {
        let mut chooser = AppChooser::new(request(&["org.a.One.desktop"], None));
        chooser.cancel();
        let reply = chooser.pending_reply.expect("odpowiedź");
        assert!(reply.cancelled);
        assert!(reply.choice.is_none());
    }

    #[test]
    fn parses_desktop_name_and_shortens_uri() {
        let dir = std::env::temp_dir().join(format!("luna-portal-{}-app", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("demo.desktop");
        std::fs::write(&path, "[Desktop Entry]\nName=Demo App\nExec=demo\n").unwrap();
        assert_eq!(
            parse_desktop_name(&path, &crate::i18n::new("en")).as_deref(),
            Some("Demo App")
        );
        assert_eq!(
            shorten_uri("file:///home/user/Documents/raport.pdf"),
            "raport.pdf"
        );
        assert_eq!(shorten_uri("https://example.com/a/b"), "b");
        let _ = std::fs::remove_dir_all(dir);
    }
}
