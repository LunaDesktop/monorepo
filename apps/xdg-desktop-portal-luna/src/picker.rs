//! Okno wyboru pliku portalu Luny.
//!
//! Jeden proces obsługuje żądania po kolei: wątek główny czeka na kolejce
//! D-Bus, a po odebraniu żądania otwiera zwykłe okno `xdg-shell` (libLuna).
//! Dialog jest w całości rysowany przez libLunę — bez GTK i bez GNOME.
//!
//! Obsługiwane opcje portalu: `multiple`, `directory`, `filters`,
//! `current_folder`, `current_file`, `current_name` oraz `accept_label`.
//! Wynikiem jest lista ścieżek, którą `dbus.rs` zamienia na URI.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_channel::Sender;
use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Event, KeyEvent, Modifiers, Point, PointerButton, Rect, Size, Theme,
    ThemeSettings, WindowEvent,
};
use libluna_i18n::tr;
use libluna_platform::{run as run_app, AppConfig, Frame, WakeHandle};
use libluna_render::{Scene, TextEngine};
use libluna_widgets::display::ellipsize;
use libluna_widgets::{
    clipboard_command, Button, ButtonVariant, ControlsSide, Entry, HeaderBar, Item, ItemKind,
    ItemView, PaintCtx, TextClipboardCommand, TitleAlign, WindowControl,
};
use zbus::zvariant::OwnedValue;

const KEY_ESCAPE: u32 = 0xff1b;
const KEY_ENTER: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_TAB: u32 = 0xff09;
const KEY_BACKSPACE: u32 = 0xff08;
const KEY_DELETE: u32 = 0xffff;
const KEY_HOME: u32 = 0xff50;
const KEY_LEFT: u32 = 0xff51;
const KEY_UP: u32 = 0xff52;
const KEY_RIGHT: u32 = 0xff53;
const KEY_DOWN: u32 = 0xff54;
const KEY_END: u32 = 0xff57;

/// Odstęp, w którym dwa kliknięcia w ten sam wiersz liczą się jako dwuklik.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Tryb okna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Open,
    Save,
}

/// Filtr plików z opcji `filters` (nazwa + wzorce glob).
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Nazwa filtra z portalu (np. „Obrazy”). Zachowana dla przyszłego
    /// selektora filtrów w oknie; samo dopasowywanie używa `patterns`.
    #[allow(dead_code)]
    pub name: String,
    pub patterns: Vec<String>,
}

/// Żądanie z magistrali D-Bus do wątku GUI.
pub struct PickerRequest {
    pub kind: PickerKind,
    pub title: String,
    pub multiple: bool,
    pub directory: bool,
    pub filters: Vec<Filter>,
    pub current_folder: Option<PathBuf>,
    pub current_name: String,
    pub select_name: Option<String>,
    pub accept_label: Option<String>,
    pub cancel: Arc<AtomicBool>,
    /// Uchwyt budzący pętlę GUI — ustawia go okno po pierwszej klatce.
    pub wake: Arc<Mutex<Option<WakeHandle>>>,
    pub reply: Sender<PickerReply>,
}

/// Wynik wyboru.
#[derive(Debug, Clone, Default)]
pub struct PickerReply {
    pub cancelled: bool,
    pub paths: Vec<PathBuf>,
}

impl PickerRequest {
    /// Buduje żądanie z `a{sv}` przekazanego przez `xdg-desktop-portal`.
    pub fn from_options(
        kind: PickerKind,
        title: String,
        options: &HashMap<String, OwnedValue>,
        cancel: Arc<AtomicBool>,
        wake: Arc<Mutex<Option<WakeHandle>>>,
        reply: Sender<PickerReply>,
    ) -> Self {
        let current_name = option_string(options, "current_name")
            .or_else(|| option_string(options, "filename"))
            .unwrap_or_default();

        let mut current_folder =
            option_bytes(options, "current_folder").map(|bytes| bytes_to_path(&bytes));
        let mut select_name = None;
        if let Some(file) = option_bytes(options, "current_file").map(|bytes| bytes_to_path(&bytes))
        {
            if let Some(parent) = file.parent() {
                if parent.is_dir() {
                    current_folder = Some(parent.to_path_buf());
                }
            }
            select_name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
        }

        Self {
            kind,
            title,
            multiple: option_bool(options, "multiple"),
            directory: option_bool(options, "directory"),
            filters: option_filters(options),
            current_folder,
            current_name,
            select_name,
            accept_label: option_string(options, "accept_label"),
            cancel,
            wake,
            reply,
        }
    }
}

/// Pojedynczy wpis katalogu (obok etykiety widoku, żeby znać pełną ścieżkę).
#[derive(Debug, Clone)]
struct PickerEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: Option<u64>,
}

/// Zdrowie okna.
struct Picker {
    kind: PickerKind,
    title: String,
    dir: PathBuf,
    entries: Vec<PickerEntry>,
    view: ItemView,
    name: Entry,
    multiple: bool,
    directory: bool,
    filters: Vec<Filter>,
    accept_label: Option<String>,
    cancel: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<WakeHandle>>>,
    reply: Sender<PickerReply>,
    pending_reply: Option<PickerReply>,
    pointer: Option<Point>,
    controls_hover: Option<WindowControl>,
    last_click: Option<(usize, Instant)>,
    error: Option<String>,
    overwrite_pending: Option<PathBuf>,
    pending_minimize: bool,
    pending_maximize: bool,
    clipboard: Option<String>,
    paste: bool,
}

impl Picker {
    fn new(request: PickerRequest) -> Self {
        let start = request
            .current_folder
            .filter(|path| path.is_dir())
            .unwrap_or_else(home_dir);

        let mut picker = Self {
            kind: request.kind,
            title: request.title,
            dir: PathBuf::new(),
            entries: Vec::new(),
            view: ItemView::default(),
            name: Entry::new(tr("File name")),
            multiple: request.multiple,
            directory: request.directory,
            filters: request.filters,
            accept_label: request.accept_label,
            cancel: request.cancel,
            wake: request.wake,
            reply: request.reply,
            pending_reply: None,
            pointer: None,
            controls_hover: None,
            last_click: None,
            error: None,
            overwrite_pending: None,
            pending_minimize: false,
            pending_maximize: false,
            clipboard: None,
            paste: false,
        };

        picker.navigate(start);
        if picker.kind == PickerKind::Save {
            let name = if request.current_name.trim().is_empty() {
                tr("Untitled")
            } else {
                request.current_name
            };
            picker.name.set_text(name);
            picker.name.set_focused(true);
        }
        if let Some(select) = request.select_name {
            if let Some(index) = picker.entries.iter().position(|entry| entry.name == select) {
                picker.view.set_selected(Some(index));
            }
        }
        picker
    }

    fn navigate(&mut self, dir: PathBuf) {
        match read_dir(&dir, &self.filters) {
            Ok(entries) => {
                self.dir = dir;
                self.entries = entries;
                self.view
                    .set_items(self.entries.iter().map(item_for).collect());
                self.last_click = None;
                self.error = None;
                self.overwrite_pending = None;
            }
            Err(err) => {
                self.error = Some(format!("{}: {err}", dir.display()));
            }
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            self.navigate(parent);
        }
    }

    fn selection_summary(&self) -> String {
        match self.view.selected_indices().len() {
            0 => {
                if self.directory {
                    tr("Select a folder")
                } else {
                    tr("Select a file")
                }
            }
            1 => {
                let entry = &self.entries[self.view.selected_indices()[0]];
                if entry.is_dir {
                    format!("{}/", entry.name)
                } else {
                    entry.name.clone()
                }
            }
            count => format!("{count} {}", tr("selected")),
        }
    }

    fn accept_label(&self) -> String {
        self.accept_label
            .clone()
            .unwrap_or_else(|| match self.kind {
                PickerKind::Save => tr("Save"),
                PickerKind::Open if self.directory => tr("Select"),
                PickerKind::Open => tr("Open"),
            })
    }

    fn can_accept(&self) -> bool {
        match self.kind {
            PickerKind::Save => !self.name.text().trim().is_empty(),
            PickerKind::Open if self.directory => true,
            PickerKind::Open => !self.view.selected_indices().is_empty(),
        }
    }

    fn accept(&mut self) {
        if self.pending_reply.is_some() {
            return;
        }
        match self.kind {
            PickerKind::Open => {
                if self.directory {
                    let selected = self
                        .view
                        .selected_indices()
                        .iter()
                        .filter_map(|index| self.entries.get(*index))
                        .find(|entry| entry.is_dir)
                        .map(|entry| entry.path.clone());
                    self.finish(vec![selected.unwrap_or_else(|| self.dir.clone())]);
                    return;
                }

                let files: Vec<PathBuf> = self
                    .view
                    .selected_indices()
                    .iter()
                    .filter_map(|index| self.entries.get(*index))
                    .filter(|entry| !entry.is_dir)
                    .map(|entry| entry.path.clone())
                    .collect();
                if !files.is_empty() {
                    self.finish(files);
                    return;
                }

                // Zaznaczony jest tylko katalog — wejdź do niego (jak GTK).
                let dir = self
                    .view
                    .selected_indices()
                    .iter()
                    .filter_map(|index| self.entries.get(*index))
                    .find(|entry| entry.is_dir)
                    .map(|entry| entry.path.clone());
                if let Some(dir) = dir {
                    self.navigate(dir);
                }
            }
            PickerKind::Save => {
                let name = self.name.text().trim().to_owned();
                if name.is_empty() {
                    self.error = Some(tr("Enter a file name"));
                    return;
                }
                if name.contains('/') {
                    self.error = Some(tr("The file name cannot contain “/”"));
                    return;
                }
                let path = self.dir.join(&name);
                if path.is_dir() {
                    self.error = Some(tr("A folder with that name already exists"));
                    return;
                }
                if path.exists() && self.overwrite_pending.as_deref() != Some(path.as_path()) {
                    self.overwrite_pending = Some(path);
                    self.error = Some(tr(
                        "The file already exists — press Save again to overwrite",
                    ));
                    return;
                }
                self.finish(vec![path]);
            }
        }
    }

    fn finish(&mut self, paths: Vec<PathBuf>) {
        self.pending_reply = Some(PickerReply {
            cancelled: false,
            paths,
        });
    }

    fn cancel(&mut self) {
        if self.pending_reply.is_none() {
            self.pending_reply = Some(PickerReply {
                cancelled: true,
                paths: Vec::new(),
            });
        }
    }

    fn click_list(&mut self, position: Point, list: Rect, theme: &Theme, modifiers: &Modifiers) {
        let Some(index) = self.view.index_at(list, position, theme) else {
            self.view.clear_selection();
            return;
        };

        let double = self
            .last_click
            .is_some_and(|(last, at)| last == index && at.elapsed() < DOUBLE_CLICK);
        if modifiers.ctrl && self.multiple {
            self.view.toggle_selected(index);
        } else {
            self.view.set_selected(Some(index));
        }
        self.last_click = Some((index, Instant::now()));

        if !double {
            if self.kind == PickerKind::Save && !self.entries[index].is_dir {
                self.name.set_text(self.entries[index].name.clone());
                self.overwrite_pending = None;
            }
            return;
        }

        if self.entries[index].is_dir {
            let path = self.entries[index].path.clone();
            self.navigate(path);
        } else if self.kind == PickerKind::Open && !self.directory {
            self.accept();
        }
    }

    fn select_index(&mut self, index: usize, list: Rect, theme: &Theme) {
        if index >= self.entries.len() {
            return;
        }
        self.view.set_selected(Some(index));
        self.ensure_visible(index, list, theme);
        if self.kind == PickerKind::Save && !self.entries[index].is_dir {
            self.name.set_text(self.entries[index].name.clone());
            self.overwrite_pending = None;
        }
    }

    fn move_selection(&mut self, delta: i32, list: Rect, theme: &Theme) {
        if self.entries.is_empty() {
            return;
        }
        let current = self
            .view
            .selected()
            .map(|index| index as i32)
            .unwrap_or(if delta > 0 {
                -1
            } else {
                self.entries.len() as i32
            });
        let next = (current + delta).clamp(0, self.entries.len() as i32 - 1) as usize;
        self.select_index(next, list, theme);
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

    fn handle_events(
        &mut self,
        events: &[Event],
        size: Size,
        theme: &Theme,
        _text: &TextEngine,
    ) -> bool {
        let layout = Layout::compute(size, theme, self.kind == PickerKind::Save);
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
                    if layout.up.contains(position) {
                        self.go_up();
                        continue;
                    }
                    if layout.home.contains(position) {
                        self.navigate(home_dir());
                        continue;
                    }
                    if layout.cancel.contains(position) {
                        self.cancel();
                        continue;
                    }
                    if layout.accept.contains(position) {
                        self.accept();
                        continue;
                    }
                    if self.kind == PickerKind::Save && layout.name.contains(position) {
                        self.name.set_focused(true);
                        continue;
                    }
                    if layout.list.contains(position) {
                        self.click_list(position, layout.list, theme, &button.modifiers);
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
                Event::Scroll(scroll) => {
                    if layout.list.contains(scroll.position) {
                        // `dy > 0` = rolka w dół; `ItemView` trzyma offset w pikselach
                        // i zwiększa go w dół, tak samo jak `ScrollView` w resztce
                        // libLuny (`offset + dy`). Wcześniej był tu minus, przez co
                        // kółko działało odwrotnie tylko w oknie portalu.
                        self.view.set_scroll(self.view.scroll() + scroll.dy);
                        self.view.clamp_scroll(layout.list, theme);
                    }
                }
                Event::Key(key) if key.state == ButtonState::Pressed => {
                    self.handle_key(key, layout.list, theme);
                }
                Event::Paste(text) => {
                    if self.kind == PickerKind::Save {
                        let clean = text.split(['\n', '\r']).next().unwrap_or_default();
                        self.name.paste(clean);
                        self.overwrite_pending = None;
                    }
                }
                Event::Window(WindowEvent::CloseRequested) => self.cancel(),
                _ => {}
            }
        }
        move_window
    }

    fn handle_key(&mut self, key: &KeyEvent, list: Rect, theme: &Theme) {
        if self.kind == PickerKind::Save {
            if let Some(command) = clipboard_command(&mut self.name, key) {
                match command {
                    TextClipboardCommand::Copy(text) | TextClipboardCommand::Cut(text) => {
                        if text.is_some() {
                            self.clipboard = text;
                        }
                    }
                    TextClipboardCommand::Paste => self.paste = true,
                }
                return;
            }
            match key.keysym {
                KEY_ESCAPE => self.cancel(),
                KEY_BACKSPACE => {
                    self.name.backspace();
                    self.overwrite_pending = None;
                }
                KEY_DELETE => {
                    self.name.delete_forward();
                    self.overwrite_pending = None;
                }
                KEY_LEFT => self.name.move_left_selecting(key.modifiers.shift),
                KEY_RIGHT => self.name.move_right_selecting(key.modifiers.shift),
                KEY_HOME => self.name.home_selecting(key.modifiers.shift),
                KEY_END => self.name.end_selecting(key.modifiers.shift),
                0x61 if key.modifiers.ctrl => self.name.select_all(),
                KEY_UP => self.move_selection(-1, list, theme),
                KEY_DOWN | KEY_TAB => self.move_selection(1, list, theme),
                KEY_ENTER | KEY_KP_ENTER => self.accept(),
                _ => {
                    if !key.modifiers.ctrl {
                        if let Some(text) = &key.text {
                            if !text.chars().any(char::is_control) {
                                self.name.insert_str(text);
                                self.overwrite_pending = None;
                            }
                        }
                    }
                }
            }
            return;
        }

        match key.keysym {
            KEY_ESCAPE => self.cancel(),
            KEY_ENTER | KEY_KP_ENTER => self.accept(),
            KEY_UP => self.move_selection(-1, list, theme),
            KEY_DOWN | KEY_TAB => self.move_selection(1, list, theme),
            KEY_HOME if !self.entries.is_empty() => self.select_index(0, list, theme),
            KEY_END if !self.entries.is_empty() => {
                self.select_index(self.entries.len() - 1, list, theme)
            }
            KEY_BACKSPACE | KEY_LEFT => self.go_up(),
            _ => {}
        }
    }

    fn paint(&self, scene: &mut Scene, size: Size, theme: &Theme, text: &TextEngine) {
        let layout = Layout::compute(size, theme, self.kind == PickerKind::Save);
        let mut ctx = PaintCtx::new(scene, theme, text);

        HeaderBar::new()
            .title(self.title.clone())
            .title_align(TitleAlign::Start)
            .controls(ControlsSide::Right)
            .paint(&mut ctx, layout.header, self.controls_hover);

        paint_button(
            &mut ctx,
            layout.up,
            &tr("Up"),
            self.pointer,
            ButtonVariant::Flat,
        );
        paint_button(
            &mut ctx,
            layout.home,
            &tr("Home"),
            self.pointer,
            ButtonVariant::Flat,
        );

        let path = self.dir.display().to_string();
        let path = ellipsize(
            &path,
            (layout.path.width() - 8.0).max(1.0),
            theme.typography.body.size,
            text,
        );
        ctx.label_left(
            layout.path.x(),
            layout.path.center().y,
            &path,
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );

        self.view.paint(&mut ctx, layout.list);
        if self.entries.is_empty() {
            ctx.label_center(
                layout.list.center().x,
                layout.list.center().y,
                &tr("No files"),
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }

        if self.kind == PickerKind::Save {
            self.name.paint(&mut ctx, layout.name);
        } else {
            let summary = self.selection_summary();
            let summary = ellipsize(
                &summary,
                (layout.name.width() - 8.0).max(1.0),
                theme.typography.body.size,
                text,
            );
            ctx.label_left(
                layout.name.x(),
                layout.name.center().y,
                &summary,
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }

        let mut cancel = Button::new(tr("Cancel"));
        cancel.set_hovered(self.pointer.is_some_and(|p| layout.cancel.contains(p)));
        cancel.paint(&mut ctx, layout.cancel);

        let mut accept = Button::new(self.accept_label())
            .variant(ButtonVariant::Suggested)
            .enabled(self.can_accept());
        accept.set_hovered(self.pointer.is_some_and(|p| layout.accept.contains(p)));
        accept.paint(&mut ctx, layout.accept);

        if let Some(error) = &self.error {
            let band = Rect::from_xywh(
                layout.list.x(),
                layout.list.bottom() - 30.0,
                layout.list.width(),
                30.0,
            );
            ctx.scene.fill_rounded_rect(
                band,
                theme.radius.small,
                theme.colors.error.scale_alpha(0.16),
            );
            let error = ellipsize(
                error,
                (band.width() - 16.0).max(1.0),
                theme.typography.caption.size,
                text,
            );
            ctx.label_left(
                band.x() + 8.0,
                band.center().y,
                &error,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.error,
            );
        }
    }
}

/// Geometria okna (wspólna dla rysowania i trafień).
struct Layout {
    header: Rect,
    up: Rect,
    home: Rect,
    path: Rect,
    list: Rect,
    name: Rect,
    cancel: Rect,
    accept: Rect,
}

impl Layout {
    fn compute(size: Size, theme: &Theme, save: bool) -> Self {
        let pad = theme.spacing.xl.max(16.0);
        let row = 34.0;
        let header = Rect::from_xywh(0.0, 0.0, size.width, theme.metrics.headerbar.height);

        let toolbar_y = header.bottom() + theme.spacing.md;
        let up = Rect::from_xywh(pad, toolbar_y, 64.0, row);
        let home = Rect::from_xywh(up.right() + theme.spacing.sm, toolbar_y, 72.0, row);
        let path = Rect::from_xywh(
            home.right() + theme.spacing.md,
            toolbar_y,
            (size.width - pad - home.right() - theme.spacing.md).max(1.0),
            row,
        );

        let bottom_y = size.height - pad - row;
        let accept = Rect::from_xywh(size.width - pad - 120.0, bottom_y, 120.0, row);
        let cancel = Rect::from_xywh(accept.x() - theme.spacing.sm - 100.0, bottom_y, 100.0, row);
        let name = if save {
            Rect::from_xywh(
                pad,
                bottom_y,
                (cancel.x() - theme.spacing.md - pad).max(120.0),
                row,
            )
        } else {
            Rect::from_xywh(
                pad,
                bottom_y,
                (cancel.x() - theme.spacing.md - pad).max(0.0),
                row,
            )
        };

        let list_top = toolbar_y + row + theme.spacing.md;
        let list = Rect::from_xywh(
            pad,
            list_top,
            (size.width - 2.0 * pad).max(1.0),
            (bottom_y - theme.spacing.md - list_top).max(40.0),
        );

        Self {
            header,
            up,
            home,
            path,
            list,
            name,
            cancel,
            accept,
        }
    }
}

fn paint_button(
    ctx: &mut PaintCtx,
    rect: Rect,
    label: &str,
    pointer: Option<Point>,
    variant: ButtonVariant,
) {
    let mut button = Button::new(label).variant(variant);
    button.set_hovered(pointer.is_some_and(|point| rect.contains(point)));
    button.paint(ctx, rect);
}

/// Otwiera okno wyboru i czeka, aż użytkownik je zamknie.
pub fn run(request: PickerRequest) -> Result<(), Box<dyn std::error::Error>> {
    let mut picker = Picker::new(request);
    let title = if picker.title.trim().is_empty() {
        match picker.kind {
            PickerKind::Save => tr("Save File"),
            PickerKind::Open => tr("Open File"),
        }
    } else {
        picker.title.clone()
    };
    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();
    let reply = picker.reply.clone();
    let answered = Arc::new(AtomicBool::new(false));

    let config = AppConfig::new(title)
        .app_id("eu.luna.Portal")
        .initial_size(920, 620)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);

    let answered_in_frame = answered.clone();
    let result = run_app(config, move |frame: &mut Frame| {
        let theme = frame.settings().resolve_themed(frame.system_dark());

        // `Request.Close` woła `WakeHandle::wake()` z wątku zbus — bez tego
        // musielibyśmy odpytywać zegar co klatkę.
        if let Ok(mut slot) = picker.wake.lock() {
            if slot.is_none() {
                *slot = Some(frame.waker());
            }
        }

        let move_window = picker.handle_events(frame.events, frame.size, &theme, frame.text);

        if let Some(text) = picker.clipboard.take() {
            frame.copy_to_clipboard(text);
        }
        if picker.paste {
            picker.paste = false;
            frame.paste_from_clipboard();
        }
        if move_window {
            frame.begin_move();
        }
        if picker.pending_minimize {
            picker.pending_minimize = false;
            frame.minimize();
        }
        if picker.pending_maximize {
            picker.pending_maximize = false;
            frame.toggle_maximize();
        }

        // Anulowanie z magistrali (`org.freedesktop.impl.portal.Request.Close`).
        if picker.cancel.load(Ordering::Relaxed) {
            picker.cancel();
        }

        picker.paint(frame.scene, frame.size, &theme, frame.text);

        if let Some(reply_value) = picker.pending_reply.take() {
            let _ = picker.reply.send_blocking(reply_value);
            answered_in_frame.store(true, Ordering::Relaxed);
            frame.close();
        }
    });

    // Kompozytor nie wystartował albo okno zamknięto bez odpowiedzi: klient
    // nie może czekać w nieskończoność.
    if !answered.load(Ordering::Relaxed) {
        let _ = reply.send_blocking(PickerReply {
            cancelled: true,
            paths: Vec::new(),
        });
    }
    result
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn read_dir(dir: &Path, filters: &[Filter]) -> std::io::Result<Vec<PickerEntry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        // Ukryte pliki pomijamy — portal nie ma opcji `show_hidden`.
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        let is_dir = metadata.is_dir();
        if !is_dir && !matches_filters(&name, filters) {
            continue;
        }
        entries.push(PickerEntry {
            name,
            path,
            is_dir,
            size: (!is_dir).then_some(metadata.len()),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

fn item_for(entry: &PickerEntry) -> Item {
    let mut item = Item::new(entry.name.clone()).kind(kind_for(&entry.name, entry.is_dir));
    if let Some(size) = entry.size {
        item = item.detail(human_size(size));
    }
    item
}

fn kind_for(name: &str, is_dir: bool) -> ItemKind {
    if is_dir {
        return ItemKind::Folder;
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "heic"
        | "avif" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "raf" | "rw2" | "pef"
        | "srw" | "raw" => ItemKind::Image,
        "mp3" | "flac" | "ogg" | "oga" | "wav" | "m4a" | "opus" => ItemKind::Audio,
        "mp4" | "m4v" | "mkv" | "webm" | "avi" | "mov" => ItemKind::Video,
        "zip" | "tar" | "gz" | "tgz" | "xz" | "7z" | "rar" | "bz2" | "zst" => ItemKind::Archive,
        "pdf" | "odt" | "ods" | "odp" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => {
            ItemKind::Document
        }
        "rs" | "c" | "h" | "cpp" | "hpp" | "py" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "sh"
        | "toml" | "yaml" | "yml" | "json" | "xml" | "css" | "html" | "lua" => ItemKind::Code,
        "txt" | "md" | "markdown" | "log" | "conf" | "ini" => ItemKind::Text,
        _ => ItemKind::File,
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn matches_filters(name: &str, filters: &[Filter]) -> bool {
    let mut any = false;
    for filter in filters {
        for pattern in &filter.patterns {
            any = true;
            if glob_match(name, pattern) {
                return true;
            }
        }
    }
    // Brak filtrów (albo same filtry MIME, których nie umiemy sprawdzić) —
    // pokazujemy wszystko, zamiast ukrywać pliki bez powodu.
    !any || filters.iter().all(|filter| filter.patterns.is_empty())
}

/// Prosty glob (`*`, `?`) bez rozróżniania wielkości liter.
fn glob_match(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let pattern: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    fn helper(name: &[char], pattern: &[char]) -> bool {
        match pattern.first() {
            None => name.is_empty(),
            Some('*') => {
                helper(name, &pattern[1..]) || (!name.is_empty() && helper(&name[1..], pattern))
            }
            Some('?') => !name.is_empty() && helper(&name[1..], &pattern[1..]),
            Some(expected) => {
                !name.is_empty() && name[0] == *expected && helper(&name[1..], &pattern[1..])
            }
        }
    }
    helper(&name, &pattern)
}

fn option_bool(options: &HashMap<String, OwnedValue>, key: &str) -> bool {
    options
        .get(key)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn option_string(options: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .map(str::to_owned)
}

fn option_bytes(options: &HashMap<String, OwnedValue>, key: &str) -> Option<Vec<u8>> {
    let value = options.get(key)?;
    Vec::<u8>::try_from(value.clone()).ok()
}

fn option_filters(options: &HashMap<String, OwnedValue>) -> Vec<Filter> {
    let Some(value) = options.get("filters") else {
        return Vec::new();
    };
    let Ok(rules) = Vec::<(String, Vec<(u32, String)>)>::try_from(value.clone()) else {
        return Vec::new();
    };
    rules
        .into_iter()
        .map(|(name, rules)| Filter {
            name,
            patterns: rules
                .into_iter()
                // 0 = glob, 1 = typ MIME. MIME zostawiamy na później.
                .filter(|(kind, _)| *kind == 0)
                .map(|(_, pattern)| pattern)
                .collect(),
        })
        .collect()
}

/// `ay` z portalu to ścieżka w bajtach, zakończona `\0`.
fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    let bytes = match bytes.split_last() {
        Some((0, rest)) => rest,
        _ => bytes,
    };
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(pattern: &str) -> Filter {
        Filter {
            name: "Test".to_owned(),
            patterns: vec![pattern.to_owned()],
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luna-portal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("katalog testowy");
        dir
    }

    fn request(kind: PickerKind, dir: &Path, name: &str) -> PickerRequest {
        let (reply, _incoming) = async_channel::bounded(1);
        PickerRequest {
            kind,
            title: "Test".to_owned(),
            multiple: false,
            directory: false,
            filters: Vec::new(),
            current_folder: Some(dir.to_path_buf()),
            current_name: name.to_owned(),
            select_name: None,
            accept_label: None,
            cancel: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(Mutex::new(None)),
            reply,
        }
    }

    #[test]
    fn glob_matches_case_insensitively() {
        assert!(glob_match("Photo.DNG", "*.dng"));
        assert!(glob_match("a.png", "a.?ng"));
        assert!(!glob_match("a.png", "*.jpg"));
    }

    #[test]
    fn filters_accept_matching_files_only() {
        let filters = vec![filter("*.png"), filter("*.jpg")];
        assert!(matches_filters("obraz.PNG", &filters));
        assert!(!matches_filters("dokument.pdf", &filters));
    }

    #[test]
    fn no_filters_shows_everything() {
        assert!(matches_filters("anything", &[]));
        assert!(matches_filters(
            "anything",
            &[Filter {
                name: "MIME".to_owned(),
                patterns: Vec::new(),
            }]
        ));
    }

    #[test]
    fn remove_trailing_nul_from_option_path() {
        let path = bytes_to_path(b"/tmp/plik\0");
        assert_eq!(path, PathBuf::from("/tmp/plik"));
    }

    #[test]
    fn human_size_uses_decimal_units() {
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1500), "1.5 kB");
    }

    #[test]
    fn save_accepts_typed_name() {
        let dir = temp_dir("save");
        let mut picker = Picker::new(request(PickerKind::Save, &dir, "wynik.dng"));
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        assert!(!reply.cancelled);
        assert_eq!(reply.paths, vec![dir.join("wynik.dng")]);
    }

    #[test]
    fn save_requires_confirmation_before_overwrite() {
        let dir = temp_dir("overwrite");
        std::fs::write(dir.join("istnieje.txt"), b"x").unwrap();
        let mut picker = Picker::new(request(PickerKind::Save, &dir, "istnieje.txt"));
        picker.accept();
        assert!(
            picker.pending_reply.is_none(),
            "pierwsze naciśnięcie tylko ostrzega"
        );
        assert!(picker.error.is_some());
        picker.accept();
        assert!(
            picker.pending_reply.is_some(),
            "drugie naciśnięcie nadpisuje"
        );
    }

    #[test]
    fn empty_save_name_is_rejected() {
        let dir = temp_dir("empty");
        let mut picker = Picker::new(request(PickerKind::Save, &dir, ""));
        picker.name.set_text("");
        picker.accept();
        assert!(picker.pending_reply.is_none());
        assert!(picker.error.is_some());
    }

    #[test]
    fn open_multiple_returns_selected_files() {
        let dir = temp_dir("multiple");
        std::fs::write(dir.join("a.png"), b"a").unwrap();
        std::fs::write(dir.join("b.png"), b"b").unwrap();
        let mut request = request(PickerKind::Open, &dir, "");
        request.multiple = true;
        let mut picker = Picker::new(request);
        picker.view.set_selected(Some(0));
        picker.view.toggle_selected(1);
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        let mut paths = reply.paths;
        paths.sort();
        assert_eq!(paths, vec![dir.join("a.png"), dir.join("b.png")]);
    }

    #[test]
    fn directory_mode_returns_current_folder_without_selection() {
        let dir = temp_dir("directory");
        let mut request = request(PickerKind::Open, &dir, "");
        request.directory = true;
        let mut picker = Picker::new(request);
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        assert_eq!(reply.paths, vec![dir]);
    }

    #[test]
    fn options_are_parsed_from_dbus_dict() {
        use std::os::unix::ffi::OsStrExt;
        use zbus::zvariant::Value;

        let dir = temp_dir("options");
        let mut options = HashMap::new();
        options.insert("multiple".to_owned(), OwnedValue::from(true));
        options.insert("directory".to_owned(), OwnedValue::from(false));
        let bytes: Vec<u8> = dir
            .as_os_str()
            .as_bytes()
            .iter()
            .copied()
            .chain([0])
            .collect();
        options.insert(
            "current_folder".to_owned(),
            OwnedValue::try_from(Value::from(bytes)).unwrap(),
        );
        options.insert(
            "current_name".to_owned(),
            OwnedValue::try_from(Value::from("gotowe.dng")).unwrap(),
        );
        let (reply, _incoming) = async_channel::bounded(1);
        let parsed = PickerRequest::from_options(
            PickerKind::Save,
            "Tytuł".to_owned(),
            &options,
            Arc::new(AtomicBool::new(false)),
            Arc::new(Mutex::new(None)),
            reply,
        );
        assert!(parsed.multiple);
        assert!(!parsed.directory);
        assert_eq!(parsed.current_folder, Some(dir));
        assert_eq!(parsed.current_name, "gotowe.dng");
    }

    #[test]
    fn wheel_down_scrolls_list_towards_the_end() {
        let dir = temp_dir("scroll");
        for index in 0..40 {
            std::fs::write(dir.join(format!("plik-{index:02}.txt")), b"x").unwrap();
        }
        let mut picker = Picker::new(request(PickerKind::Open, &dir, ""));
        let theme = Theme::dark();
        let text = TextEngine::system();
        let size = Size::new(920.0, 620.0);
        let layout = Layout::compute(size, &theme, false);
        let position = Point::new(layout.list.center().x, layout.list.center().y);

        picker.handle_events(
            &[Event::Scroll(libluna_core::ScrollEvent {
                position,
                dx: 0.0,
                dy: libluna_core::SCROLL_NOTCH_PX,
            })],
            size,
            &theme,
            &text,
        );

        assert!(
            picker.view.scroll() > 0.0,
            "rolka w dół ma zwiększyć offset listy"
        );
    }
}
