//! Okno wyboru pliku portalu Luny.
//!
//! Jeden proces obsługuje żądania po kolei: wątek główny czeka na kolejce
//! D-Bus, a po odebraniu żądania otwiera zwykłe okno `xdg-shell` (libLuna).
//! Dialog jest w całości rysowany przez libLunę — bez GTK i bez GNOME.
//!
//! Obsługiwane opcje portalu: `multiple`, `directory`, `filters`,
//! `current_folder`, `current_file`, `current_name`, `files` oraz `accept_label`.
//! Wynikiem jest lista ścieżek, którą `dbus.rs` zamienia na URI.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use image::io::Reader as ImageReader;

use async_channel::Sender;
use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Event, IconTheme, Insets, KeyEvent, Modifiers, Point, PointerButton, Rect, Size,
    Theme, ThemeSettings, WindowEvent,
};
use libluna_i18n::LunaI18n;
use libluna_platform::{run as run_app, AppConfig, Frame, WakeHandle};
use libluna_render::{ImageData, Scene, TextLayout};
use libluna_widgets::display::ellipsize;
use libluna_widgets::{
    clipboard_command, icon, Button, ButtonVariant, ControlsSide, Entry, HeaderBar, IconName, Item,
    ItemKind, ItemView, Menu, MenuEntry, PaintCtx, PathBar, ScrollView, SearchEntry, Sidebar,
    Surface, TextClipboardCommand, WindowControl,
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
/// Bok kwadratowego przycisku ikonowego w górnym pasku.
const HEADER_BTN: f64 = 32.0;
/// Wysokość nagłówka sekcji w pasku miejsc.
const PLACE_HEADER_H: f64 = 24.0;
/// Wysokość wiersza miejsca w pasku miejsc.
const PLACE_ROW_H: f64 = 34.0;
/// Poziomy margines etykiety w pasku miejsc.
const PLACE_PAD_X: f64 = 10.0;

/// Tryb okna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Open,
    Save,
    SaveFiles,
}

/// Filtr plików z opcji `filters` (nazwa + wzorce glob i typy MIME).
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Nazwa filtra z portalu (np. „Obrazy”). Zachowana dla przyszłego
    /// selektora filtrów w oknie; samo dopasowywanie używa reguł.
    #[allow(dead_code)]
    pub name: String,
    pub patterns: Vec<String>,
    pub mime_types: Vec<String>,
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
    pub files: Vec<String>,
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
            files: option_files(options),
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
    modified: Option<std::time::SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortMode {
    Name,
    Modified,
    Size,
}

impl SortMode {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Modified => "Modified",
            Self::Size => "Size",
        }
    }
}

/// Akcja z menu głównego okna (indeks wiersza w `Menu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Sort(SortMode),
    NewFolder,
    ToggleBookmark,
    ToggleHidden,
}

#[derive(Debug, Clone)]
enum Preview {
    Image {
        data: Arc<ImageData>,
        width: u32,
        height: u32,
    },
    Text(String),
    Info(String),
}

#[derive(Debug, Clone)]
enum PlaceItem {
    Header(String),
    Place { label: String, path: PathBuf },
}

type LoadResult = (u64, PathBuf, std::io::Result<Vec<PickerEntry>>);

/// Zdrowie okna.
struct Picker {
    i18n: Rc<RefCell<LunaI18n>>,
    kind: PickerKind,
    title: String,
    dir: PathBuf,
    all_entries: Vec<PickerEntry>,
    entries: Vec<PickerEntry>,
    view: ItemView,
    scrollbar: ScrollView,
    places_scroll: ScrollView,
    places_dragging: bool,
    menu: Menu,
    menu_open: bool,
    path_hover: Option<usize>,
    search: SearchEntry,
    preview: Option<Preview>,
    preview_path: Option<PathBuf>,
    show_hidden: bool,
    sort_mode: SortMode,
    name: Entry,
    multiple: bool,
    directory: bool,
    filters: Vec<Filter>,
    files: Vec<String>,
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
    scrollbar_dragging: bool,
    load_receiver: Option<mpsc::Receiver<LoadResult>>,
    load_generation: u64,
    loading: bool,
}

impl Picker {
    #[cfg(test)]
    fn new(request: PickerRequest) -> Self {
        Self::with_i18n(request, Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    fn tr(&self, key: &str) -> String {
        self.i18n.borrow().tr(key).to_owned()
    }

    fn with_i18n(request: PickerRequest, i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let start = request
            .current_folder
            .filter(|path| path.is_dir())
            .unwrap_or_else(home_dir);
        let search_placeholder = i18n.borrow().tr("Search files…").to_owned();
        let name_placeholder = i18n.borrow().tr("File name").to_owned();

        let mut picker = Self {
            i18n,
            kind: request.kind,
            title: request.title,
            dir: PathBuf::new(),
            all_entries: Vec::new(),
            entries: Vec::new(),
            view: ItemView::default(),
            scrollbar: ScrollView::new(),
            places_scroll: ScrollView::new(),
            places_dragging: false,
            menu: Menu::default(),
            menu_open: false,
            path_hover: None,
            search: SearchEntry::new(search_placeholder),
            preview: None,
            preview_path: None,
            show_hidden: false,
            sort_mode: SortMode::Name,
            name: Entry::new(name_placeholder),
            multiple: request.multiple,
            directory: request.directory || request.kind == PickerKind::SaveFiles,
            filters: request.filters,
            files: request.files,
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
            scrollbar_dragging: false,
            load_receiver: None,
            load_generation: 0,
            loading: false,
        };

        picker.navigate(start);
        if picker.kind == PickerKind::Open {
            picker.search.set_focused(true);
        }
        if picker.kind == PickerKind::Save {
            let name = if request.current_name.trim().is_empty() {
                picker.tr("Untitled")
            } else {
                request.current_name
            };
            picker.name.set_text(name);
            picker.name.set_focused(true);
        }
        if let Some(select) = request.select_name {
            if let Some(index) = picker.entries.iter().position(|entry| entry.name == select) {
                picker.view.set_selected(Some(index));
                picker.update_preview();
            }
        }
        picker
    }

    fn navigate(&mut self, dir: PathBuf) {
        match read_dir(&dir, &self.filters, self.show_hidden) {
            Ok(entries) => {
                self.dir = dir;
                self.loading = false;
                self.load_receiver = None;
                record_recent_directory(&self.dir);
                self.all_entries = entries;
                self.apply_search();
                self.last_click = None;
                self.error = None;
                self.overwrite_pending = None;
                self.preview = None;
                self.preview_path = None;
            }
            Err(err) => {
                self.error = Some(format!("{}: {err}", dir.display()));
            }
        }
    }

    fn begin_navigate(&mut self, dir: PathBuf) {
        if !dir.is_dir() {
            let missing = self.tr("Folder not found");
            self.error = Some(format!("{}: {missing}", dir.display()));
            return;
        }
        self.load_generation = self.load_generation.wrapping_add(1);
        let generation = self.load_generation;
        let filters = self.filters.clone();
        let show_hidden = self.show_hidden;
        let (sender, receiver) = mpsc::channel();
        let wake = self.wake.lock().ok().and_then(|guard| guard.clone());
        let worker_dir = dir.clone();
        let result_dir = dir.clone();
        std::thread::spawn(move || {
            let result = read_dir(&worker_dir, &filters, show_hidden);
            let _ = sender.send((generation, result_dir, result));
            if let Some(wake) = wake {
                wake.wake();
            }
        });
        self.dir = dir;
        self.all_entries.clear();
        self.entries.clear();
        self.view.set_items(Vec::new());
        self.scrollbar
            .set_offset(0.0, Rect::from_xywh(0.0, 0.0, 1.0, 1.0));
        self.preview = None;
        self.preview_path = None;
        self.error = None;
        self.loading = true;
        self.load_receiver = Some(receiver);
    }

    fn poll_load(&mut self) {
        let Some(receiver) = self.load_receiver.as_ref() else {
            return;
        };
        let Ok((generation, dir, result)) = receiver.try_recv() else {
            return;
        };
        if generation != self.load_generation || dir != self.dir {
            return;
        }
        self.load_receiver = None;
        self.loading = false;
        match result {
            Ok(entries) => {
                self.all_entries = entries;
                record_recent_directory(&self.dir);
                self.apply_search();
                self.last_click = None;
                self.overwrite_pending = None;
            }
            Err(err) => self.error = Some(format!("{}: {err}", self.dir.display())),
        }
    }

    fn apply_search(&mut self) {
        self.all_entries.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| match self.sort_mode {
                SortMode::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortMode::Modified => b.modified.cmp(&a.modified),
                SortMode::Size => b.size.cmp(&a.size),
            })
        });
        let query = self.search.text().trim().to_lowercase();
        self.entries = if query.is_empty() {
            self.all_entries.clone()
        } else {
            self.all_entries
                .iter()
                .filter(|entry| entry.name.to_lowercase().contains(&query))
                .cloned()
                .collect()
        };
        self.view
            .set_items(self.entries.iter().map(item_for).collect());
        self.scrollbar
            .set_offset(0.0, Rect::from_xywh(0.0, 0.0, 1.0, 1.0));
    }

    fn sync_scroll(&mut self, list: Rect, theme: &Theme) {
        self.scrollbar
            .set_content_height(self.view.content_height(list, theme));
        self.view.clamp_scroll(list, theme);
        self.scrollbar.set_offset(self.view.scroll(), list);
    }

    fn update_preview(&mut self) {
        let Some(index) = self.view.selected() else {
            self.preview = None;
            self.preview_path = None;
            return;
        };
        let Some(entry) = self.entries.get(index) else {
            self.preview = None;
            self.preview_path = None;
            return;
        };
        if self.preview_path.as_deref() == Some(entry.path.as_path()) {
            return;
        }
        self.preview_path = Some(entry.path.clone());
        let preview = {
            let i18n = self.i18n.borrow();
            load_preview(entry, &i18n)
        };
        self.preview = preview;
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        let dir = self.dir.clone();
        self.begin_navigate(dir);
    }

    fn set_sort_mode(&mut self, mode: SortMode) {
        if self.sort_mode == mode {
            return;
        }
        self.sort_mode = mode;
        self.apply_search();
        self.preview = None;
        self.preview_path = None;
    }

    fn is_bookmarked(&self) -> bool {
        bookmark_directories()
            .iter()
            .any(|saved| saved == &self.dir)
    }

    fn menu_entries(&self) -> Vec<MenuEntry> {
        let i18n = self.i18n.borrow();
        let sort_entry = |mode: SortMode| {
            let mut entry = MenuEntry::action(i18n.tr(mode.label()));
            if self.sort_mode == mode {
                entry = entry.shortcut("✓");
            }
            entry
        };
        let bookmark = if self.is_bookmarked() {
            i18n.tr("Remove bookmark")
        } else {
            i18n.tr("Add bookmark")
        };
        let hidden = if self.show_hidden {
            format!("✓ {}", i18n.tr("Show hidden files"))
        } else {
            i18n.tr("Show hidden files").to_owned()
        };
        vec![
            MenuEntry::section(i18n.tr("Sort")),
            sort_entry(SortMode::Name),
            sort_entry(SortMode::Modified),
            sort_entry(SortMode::Size),
            MenuEntry::separator(),
            MenuEntry::action(i18n.tr("New folder")).shortcut("Ctrl+Shift+N"),
            MenuEntry::action(bookmark).shortcut("Ctrl+D"),
            MenuEntry::action(hidden).shortcut("Ctrl+H"),
        ]
    }

    fn open_menu(&mut self) {
        self.menu = Menu::new(self.menu_entries());
        self.menu_open = true;
    }

    fn perform_menu_action(&mut self, index: usize) {
        let action = match index {
            1 => Some(MenuAction::Sort(SortMode::Name)),
            2 => Some(MenuAction::Sort(SortMode::Modified)),
            3 => Some(MenuAction::Sort(SortMode::Size)),
            5 => Some(MenuAction::NewFolder),
            6 => Some(MenuAction::ToggleBookmark),
            7 => Some(MenuAction::ToggleHidden),
            _ => None,
        };
        match action {
            Some(MenuAction::Sort(mode)) => self.set_sort_mode(mode),
            Some(MenuAction::NewFolder) => self.create_folder(),
            Some(MenuAction::ToggleBookmark) => self.toggle_bookmark(),
            Some(MenuAction::ToggleHidden) => self.toggle_hidden(),
            None => {}
        }
    }

    fn menu_panel(
        &self,
        layout: &Layout,
        size: Size,
        theme: &Theme,
        text: &dyn TextLayout,
    ) -> Rect {
        let width = self
            .menu
            .width(text, theme)
            .max(220.0)
            .min((size.width - 16.0).max(120.0));
        self.menu
            .place(layout.menu, width, Rect::from_size(size), theme)
    }

    fn place_items(&self) -> Vec<PlaceItem> {
        let home = home_dir();
        let i18n = self.i18n.borrow();
        let standard = vec![
            (i18n.tr("Home").to_owned(), home.clone()),
            (i18n.tr("Desktop").to_owned(), home.join("Desktop")),
            (i18n.tr("Documents").to_owned(), home.join("Documents")),
            (i18n.tr("Downloads").to_owned(), home.join("Downloads")),
            (i18n.tr("Pictures").to_owned(), home.join("Pictures")),
            (i18n.tr("Music").to_owned(), home.join("Music")),
            (i18n.tr("Videos").to_owned(), home.join("Videos")),
        ];
        assemble_place_items(
            &i18n,
            &home,
            standard,
            recent_directories(),
            bookmark_directories(),
        )
    }

    fn sync_places_scroll(&mut self, rect: Rect, theme: &Theme) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        let items = self.place_items();
        let viewport = places_viewport(rect, theme);
        self.places_scroll
            .set_content_height(places_content_height(&items, theme));
        self.places_scroll
            .set_offset(self.places_scroll.offset(), viewport);
    }

    fn create_folder(&mut self) {
        let base = self.tr("New Folder");
        let mut name = base.clone();
        let mut suffix = 2;
        while self.dir.join(&name).exists() {
            name = format!("{base} {suffix}");
            suffix += 1;
        }
        match std::fs::create_dir(self.dir.join(&name)) {
            Ok(()) => self.begin_navigate(self.dir.clone()),
            Err(err) => {
                let message = self.tr("Cannot create folder");
                self.error = Some(format!("{message}: {err}"));
            }
        }
    }

    fn toggle_bookmark(&mut self) {
        let path = self.dir.clone();
        let mut bookmarks = bookmark_directories();
        if let Some(index) = bookmarks.iter().position(|saved| saved == &path) {
            bookmarks.remove(index);
        } else {
            bookmarks.insert(0, path);
            bookmarks.truncate(12);
        }
        save_path_list("portal-bookmarks", &bookmarks);
    }

    fn place_at(&self, position: Point, rect: Rect, theme: &Theme) -> Option<PathBuf> {
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let items = self.place_items();
        let viewport = places_viewport(rect, theme);
        let content = places_content_rect(rect, theme);
        let mut scroll = self.places_scroll;
        scroll.set_content_height(places_content_height(&items, theme));
        scroll.set_offset(scroll.offset(), viewport);
        place_at_row(&items, content, viewport, position, theme, scroll.offset())
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            self.begin_navigate(parent);
        }
    }

    fn selection_summary(&self) -> String {
        match self.kind {
            PickerKind::SaveFiles => {
                if self.files.is_empty() {
                    self.tr("Select a file")
                } else if self.files.len() == 1 {
                    self.files[0].clone()
                } else {
                    format!("{} {}", self.files.len(), self.tr("selected"))
                }
            }
            _ => match self.view.selected_indices().len() {
                0 => {
                    if self.directory {
                        self.tr("Select a folder")
                    } else {
                        self.tr("Select a file")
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
                count => format!("{count} {}", self.tr("selected")),
            },
        }
    }

    fn accept_label(&self) -> String {
        if let Some(label) = &self.accept_label {
            return label.clone();
        }
        match self.kind {
            PickerKind::Save => self.tr("Save"),
            PickerKind::SaveFiles => self.tr("Select"),
            PickerKind::Open if self.directory => self.tr("Select"),
            PickerKind::Open => self.tr("Open"),
        }
    }

    fn can_accept(&self) -> bool {
        match self.kind {
            PickerKind::Save => !self.name.text().trim().is_empty(),
            PickerKind::SaveFiles => !self.files.is_empty(),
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
                    self.begin_navigate(dir);
                }
            }
            PickerKind::SaveFiles => {
                if self.files.is_empty() {
                    self.error = Some(self.tr("Enter a file name"));
                    return;
                }
                let mut paths = Vec::with_capacity(self.files.len());
                let mut planned: Vec<PathBuf> = Vec::with_capacity(self.files.len());
                for name in &self.files {
                    if !valid_file_name(name) {
                        self.error = Some(self.tr("The file name cannot contain “/”"));
                        return;
                    }
                    let path = unique_destination(&self.dir, name, &planned);
                    planned.push(path.clone());
                    paths.push(path);
                }
                self.finish(paths);
            }
            PickerKind::Save => {
                let name = self.name.text().trim().to_owned();
                if name.is_empty() {
                    self.error = Some(self.tr("Enter a file name"));
                    return;
                }
                if name.contains('/') {
                    self.error = Some(self.tr("The file name cannot contain “/”"));
                    return;
                }
                let path = self.dir.join(&name);
                if path.is_dir() {
                    self.error = Some(self.tr("A folder with that name already exists"));
                    return;
                }
                if path.exists() && self.overwrite_pending.as_deref() != Some(path.as_path()) {
                    self.overwrite_pending = Some(path);
                    self.error =
                        Some(self.tr("The file already exists — press Save again to overwrite"));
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
            self.preview = None;
            self.preview_path = None;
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
        self.update_preview();

        if !double {
            if self.kind == PickerKind::Save && !self.entries[index].is_dir {
                self.name.set_text(self.entries[index].name.clone());
                self.overwrite_pending = None;
            }
            return;
        }

        if self.entries[index].is_dir {
            let path = self.entries[index].path.clone();
            self.begin_navigate(path);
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
        self.update_preview();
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
        self.sync_scroll(list, theme);
    }

    fn handle_events(
        &mut self,
        events: &[Event],
        size: Size,
        theme: &Theme,
        text: &dyn TextLayout,
    ) -> bool {
        let save = matches!(self.kind, PickerKind::Save | PickerKind::SaveFiles);
        let layout = Layout::compute(size, theme, save);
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
                    if self.menu_open {
                        let panel = self.menu_panel(&layout, size, theme, text);
                        if let Some(index) = self.menu.click_at(panel, position, theme) {
                            self.perform_menu_action(index);
                        }
                        self.menu_open = false;
                        continue;
                    }
                    if layout.up.contains(position) {
                        self.go_up();
                        continue;
                    }
                    if layout.home.contains(position) {
                        self.begin_navigate(home_dir());
                        continue;
                    }
                    if layout.new_folder.contains(position) {
                        self.create_folder();
                        continue;
                    }
                    if layout.menu.contains(position) {
                        self.open_menu();
                        continue;
                    }
                    if layout.path.contains(position) {
                        let bar = PathBar::new(path_components(&self.dir));
                        if let Some(index) = bar.click_at(layout.path, text, theme, position) {
                            self.begin_navigate(segment_path(&self.dir, index));
                            continue;
                        }
                    }
                    if layout.search.contains(position) {
                        if self.search.clear_at(layout.search, theme, position) {
                            self.search.clear();
                            self.search.set_focused(true);
                            self.apply_search();
                        } else {
                            self.search.set_focused(true);
                            self.name.set_focused(false);
                            self.search.place_cursor(
                                layout.search,
                                theme,
                                text,
                                position,
                                button.modifiers.shift,
                            );
                        }
                        continue;
                    }
                    if layout.places.contains(position) {
                        let viewport = places_viewport(layout.places, theme);
                        if self.places_scroll.thumb_at(viewport, theme, position) {
                            self.places_dragging =
                                self.places_scroll.begin_drag(position, viewport, theme);
                        } else if let Some(path) = self.place_at(position, layout.places, theme) {
                            self.begin_navigate(path);
                        }
                        continue;
                    }
                    if layout.list.contains(position) {
                        if self.scrollbar.begin_drag(position, layout.list, theme) {
                            self.scrollbar_dragging = true;
                        } else {
                            self.search.set_focused(false);
                            self.name.set_focused(false);
                            self.click_list(position, layout.list, theme, &button.modifiers);
                        }
                        continue;
                    }
                    if layout.name.contains(position) && save {
                        self.name.set_focused(true);
                        self.search.set_focused(false);
                        self.name.place_cursor(
                            layout.name,
                            theme,
                            text,
                            position,
                            button.modifiers.shift,
                        );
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
                    if layout.header.contains(position) {
                        move_window = true;
                    }
                }
                Event::PointerButton(button)
                    if button.button == PointerButton::Left
                        && button.state == ButtonState::Released =>
                {
                    self.scrollbar_dragging = false;
                    self.scrollbar.end_drag();
                    self.places_scroll.end_drag();
                    self.places_dragging = false;
                }
                Event::PointerMotion { position, .. } => {
                    self.pointer = Some(*position);
                    self.controls_hover = header.control_at(layout.header, theme, *position);
                    if self.scrollbar_dragging {
                        self.scrollbar.drag_to(*position, layout.list, theme);
                        self.view.set_scroll(self.scrollbar.offset());
                        self.sync_scroll(layout.list, theme);
                    }
                    if self.places_dragging {
                        let viewport = places_viewport(layout.places, theme);
                        self.places_scroll.drag_to(*position, viewport, theme);
                        self.sync_places_scroll(layout.places, theme);
                    }
                    if layout.path.contains(*position) {
                        let bar = PathBar::new(path_components(&self.dir));
                        self.path_hover = bar.index_at(layout.path, text, theme, *position);
                    } else {
                        self.path_hover = None;
                    }
                    if self.menu_open {
                        let panel = self.menu_panel(&layout, size, theme, text);
                        self.menu.hover_at(panel, Some(*position), theme);
                    }
                }
                Event::PointerLeave => {
                    self.pointer = None;
                    self.controls_hover = None;
                    self.path_hover = None;
                }
                Event::Scroll(scroll) => {
                    if layout.list.contains(scroll.position) {
                        self.view.set_scroll(self.view.scroll() + scroll.dy);
                        self.sync_scroll(layout.list, theme);
                    } else if layout.places.contains(scroll.position) {
                        let viewport = places_viewport(layout.places, theme);
                        let _ = self.places_scroll.on_scroll(scroll.dy, viewport);
                        self.sync_places_scroll(layout.places, theme);
                    } else if self.menu_open {
                        let panel = self.menu_panel(&layout, size, theme, text);
                        self.menu.scroll_by(scroll.dy, panel.height(), theme);
                    }
                }
                Event::Key(key) if key.state == ButtonState::Pressed => {
                    self.handle_key(key, &layout, size, theme, text);
                }
                Event::Paste(value) => {
                    let clean = value.split(['\n', '\r']).next().unwrap_or_default();
                    if self.search.is_focused() {
                        self.search.insert_str(clean);
                        self.apply_search();
                    } else if save {
                        self.name.paste(clean);
                        self.overwrite_pending = None;
                    }
                }
                Event::Window(WindowEvent::CloseRequested) => self.cancel(),
                _ => {}
            }
        }
        let _ = layout.preview;
        move_window
    }

    fn handle_key(
        &mut self,
        key: &KeyEvent,
        layout: &Layout,
        size: Size,
        theme: &Theme,
        text: &dyn TextLayout,
    ) {
        if self.menu_open {
            if key.keysym == KEY_ESCAPE {
                self.menu_open = false;
                return;
            }
            let panel = self.menu_panel(layout, size, theme, text);
            if let Some(index) = self.menu.handle_key(key, panel, theme) {
                self.perform_menu_action(index);
                self.menu_open = false;
            }
            return;
        }

        if key.modifiers.ctrl && key.modifiers.shift && key.keysym == 0x4e {
            self.create_folder();
            return;
        }
        if key.modifiers.ctrl && !key.modifiers.shift {
            match key.keysym {
                0x48 => {
                    self.toggle_hidden();
                    return;
                }
                0x44 => {
                    self.toggle_bookmark();
                    return;
                }
                0x46 => {
                    self.search.set_focused(true);
                    self.name.set_focused(false);
                    return;
                }
                _ => {}
            }
        }

        if self.search.is_focused() {
            if let Some(command) = clipboard_command(&mut self.search, key) {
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
                KEY_ESCAPE => {
                    if self.search.is_empty() {
                        self.cancel();
                    } else {
                        self.search.clear();
                        self.apply_search();
                    }
                }
                KEY_ENTER | KEY_KP_ENTER => self.accept(),
                KEY_BACKSPACE => {
                    self.search.backspace();
                    self.apply_search();
                }
                KEY_DELETE => {
                    self.search.delete_forward();
                    self.apply_search();
                }
                KEY_LEFT => self.search.move_left_selecting(key.modifiers.shift),
                KEY_RIGHT => self.search.move_right_selecting(key.modifiers.shift),
                KEY_HOME => self.search.home_selecting(key.modifiers.shift),
                KEY_END => self.search.end_selecting(key.modifiers.shift),
                0x61 => self.search.select_all(),
                KEY_UP => self.move_selection(-1, layout.list, theme),
                KEY_DOWN | KEY_TAB => self.move_selection(1, layout.list, theme),
                _ => {
                    if !key.modifiers.ctrl {
                        if let Some(value) = &key.text {
                            if !value.chars().any(char::is_control) {
                                self.search.insert_str(value);
                                self.apply_search();
                            }
                        }
                    }
                }
            }
            return;
        }

        if self.kind == PickerKind::Save && self.name.is_focused() {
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
                0x61 => self.name.select_all(),
                KEY_UP => self.move_selection(-1, layout.list, theme),
                KEY_DOWN | KEY_TAB => self.move_selection(1, layout.list, theme),
                KEY_ENTER | KEY_KP_ENTER => self.accept(),
                _ => {
                    if !key.modifiers.ctrl {
                        if let Some(value) = &key.text {
                            if !value.chars().any(char::is_control) {
                                self.name.insert_str(value);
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
            KEY_UP => self.move_selection(-1, layout.list, theme),
            KEY_DOWN | KEY_TAB => self.move_selection(1, layout.list, theme),
            KEY_HOME if !self.entries.is_empty() => self.select_index(0, layout.list, theme),
            KEY_END if !self.entries.is_empty() => {
                self.select_index(self.entries.len() - 1, layout.list, theme)
            }
            KEY_BACKSPACE | KEY_LEFT => self.go_up(),
            _ => {}
        }
    }

    fn paint(&self, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
        let save = matches!(self.kind, PickerKind::Save | PickerKind::SaveFiles);
        let layout = Layout::compute(size, theme, save);
        // Aktualizacja jest bezstanowa dla rysowania, ale zapewnia poprawny kciuk
        // także po zmianie rozmiaru okna między klatkami.
        let mut scrollbar = self.scrollbar;
        scrollbar.set_content_height(self.view.content_height(layout.list, theme));
        let mut ctx = PaintCtx::new(scene, theme, text);

        HeaderBar::new().controls(ControlsSide::Right).paint(
            &mut ctx,
            layout.header,
            self.controls_hover,
        );

        let hovered = |rect: Rect| self.pointer.is_some_and(|p| rect.contains(p));
        paint_header_icon(
            &mut ctx,
            layout.up,
            IconName::ChevronLeft,
            self.dir.parent().is_some(),
            false,
            hovered(layout.up),
        );
        paint_header_icon(
            &mut ctx,
            layout.home,
            IconName::Home,
            true,
            false,
            hovered(layout.home),
        );
        paint_header_icon(
            &mut ctx,
            layout.new_folder,
            IconName::Plus,
            true,
            false,
            hovered(layout.new_folder),
        );
        paint_header_icon(
            &mut ctx,
            layout.menu,
            IconName::Menu,
            true,
            self.menu_open,
            hovered(layout.menu),
        );

        if layout.path.width() > 0.0 {
            let mut bar = PathBar::new(path_components(&self.dir));
            bar.set_hovered(self.path_hover);
            bar.paint(&mut ctx, layout.path);
        }

        if layout.search.width() > 0.0 {
            self.search.paint(&mut ctx, layout.search);
        }
        let places = self.place_items();
        paint_places(
            &mut ctx,
            layout.places,
            &places,
            self.pointer,
            self.places_scroll,
        );
        self.view.paint(&mut ctx, layout.list);
        scrollbar.paint_scrollbar(&mut ctx, layout.list);
        paint_preview(
            &mut ctx,
            layout.preview,
            self.preview.as_ref(),
            text,
            &self.i18n.borrow(),
        );
        if self.loading {
            ctx.label_center(
                layout.list.center().x,
                layout.list.center().y,
                &self.tr("Loading…"),
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        } else if self.entries.is_empty() {
            ctx.label_center(
                layout.list.center().x,
                layout.list.center().y,
                &self.tr("No files"),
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

        let mut cancel = Button::new(self.tr("Cancel"));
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

        if self.menu_open {
            let panel = self.menu_panel(&layout, size, theme, text);
            self.menu.paint(&mut ctx, panel);
        }
    }
}

/// Geometria okna (wspólna dla rysowania i trafień).
struct Layout {
    header: Rect,
    up: Rect,
    home: Rect,
    new_folder: Rect,
    menu: Rect,
    path: Rect,
    search: Rect,
    places: Rect,
    list: Rect,
    preview: Rect,
    name: Rect,
    cancel: Rect,
    accept: Rect,
}

impl Layout {
    fn compute(size: Size, theme: &Theme, save: bool) -> Self {
        let width = size.width.max(1.0);
        let height = size.height.max(1.0);
        let pad = theme.spacing.xl.max(16.0);
        let gap = theme.spacing.md;
        let row = theme.metrics.button.height;
        let header = Rect::from_xywh(0.0, 0.0, width, theme.metrics.headerbar.height);
        let bar = HeaderBar::new()
            .controls(ControlsSide::Right)
            .controls_layout(header, theme)
            .content;
        let cy = header.center().y;
        let icon = HEADER_BTN.min(bar.height().max(1.0));
        let mut icon_x = bar.x();
        let next_icon = |x: &mut f64| {
            let rect = Rect::from_xywh(*x, cy - icon / 2.0, icon, icon);
            *x += icon + 2.0;
            rect
        };
        let up = next_icon(&mut icon_x);
        let home = next_icon(&mut icon_x);
        let new_folder = next_icon(&mut icon_x);

        let menu_w = HEADER_BTN.min((bar.width() * 0.2).max(24.0));
        let menu = Rect::from_xywh(
            (bar.right() - menu_w).max(bar.x()),
            cy - icon / 2.0,
            menu_w,
            icon,
        );
        let available = (menu.x() - icon_x - 4.0).max(1.0);
        let search_w = (bar.width() * 0.32).clamp(110.0, 240.0).min(available);
        let search = Rect::from_xywh(
            (menu.x() - 4.0 - search_w).max(icon_x),
            cy - (theme.metrics.pathbar.height / 2.0),
            search_w,
            theme.metrics.pathbar.height,
        );
        let path_right = (search.x() - 4.0).max(icon_x);
        let path = Rect::from_xywh(
            icon_x,
            cy - (theme.metrics.pathbar.height / 2.0),
            (path_right - icon_x).max(1.0),
            theme.metrics.pathbar.height,
        );

        let sidebar_w = (width * 0.22).clamp(160.0, 220.0);
        let places = Rect::from_xywh(
            0.0,
            header.bottom(),
            sidebar_w,
            (height - header.bottom()).max(1.0),
        );

        let footer_y = height - pad - row;
        let name_y = (footer_y - gap - row).max(header.bottom() + pad);
        let top = header.bottom() + theme.spacing.md;
        let content_bottom = (name_y - gap).max(top + 1.0);
        let content_h = (content_bottom - top).max(1.0);

        let preview_w = if width >= 760.0 {
            (width * 0.28).clamp(220.0, 320.0)
        } else {
            (width * 0.28).clamp(180.0, 220.0)
        };
        let preview = Rect::from_xywh(
            (width - pad - preview_w).max(1.0),
            top,
            preview_w,
            content_h,
        );
        let list_x = places.right() + gap;
        let list_right = (preview.x() - gap).max(list_x + 1.0);
        let list = Rect::from_xywh(list_x, top, (list_right - list_x).max(1.0), content_h);

        let right_edge = preview.right();
        let name = Rect::from_xywh(list.x(), name_y, (right_edge - list.x()).max(1.0), row);
        let accept = Rect::from_xywh(width - pad - 120.0, footer_y, 120.0, row);
        let cancel = Rect::from_xywh(accept.x() - theme.spacing.sm - 100.0, footer_y, 100.0, row);

        let _ = save;
        Self {
            header,
            up,
            home,
            new_folder,
            menu,
            path,
            search,
            places,
            list,
            preview,
            name,
            cancel,
            accept,
        }
    }
}

fn paint_header_icon(
    ctx: &mut PaintCtx,
    rect: Rect,
    name: IconName,
    enabled: bool,
    active: bool,
    hovered: bool,
) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    if enabled && (hovered || active) {
        let fill = if active {
            colors.accent.scale_alpha(0.16)
        } else {
            colors.shade
        };
        ctx.scene.fill_rounded_rect(rect, theme.radius.small, fill);
    }
    let color = if !enabled {
        colors.dim_text.scale_alpha(0.45)
    } else if active {
        colors.accent
    } else {
        colors.text
    };
    icon::paint_icon_themed(
        ctx,
        name,
        rect.deflate(Insets::splat(6.0)),
        color,
        IconTheme::Monochrome,
    );
}

fn paint_places(
    ctx: &mut PaintCtx,
    rect: Rect,
    items: &[PlaceItem],
    pointer: Option<Point>,
    scroll: ScrollView,
) {
    let theme = *ctx.theme;
    Sidebar::new().paint(ctx, rect);
    let viewport = places_viewport(rect, &theme);
    let content = places_content_rect(rect, &theme);
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 {
        return;
    }
    let mut scroll = scroll;
    scroll.set_content_height(places_content_height(items, &theme));
    scroll.set_offset(scroll.offset(), viewport);
    ctx.scene.push_clip(viewport);
    let mut y = content.y() - scroll.offset();
    for item in items {
        match item {
            PlaceItem::Header(label) => {
                let row = Rect::from_xywh(content.x(), y, content.width(), PLACE_HEADER_H);
                if row.bottom() >= viewport.y() && row.y() <= viewport.bottom() {
                    let fitted = ellipsize(
                        label,
                        (content.width() - 2.0 * PLACE_PAD_X).max(1.0),
                        theme.typography.caption.size,
                        ctx.text,
                    );
                    ctx.label_left(
                        content.x() + PLACE_PAD_X,
                        row.center().y,
                        &fitted,
                        theme.typography.caption.size,
                        weight::MEDIUM,
                        theme.colors.dim_text,
                    );
                }
                y += PLACE_HEADER_H + theme.spacing.xs;
            }
            PlaceItem::Place { label, .. } => {
                let row = Rect::from_xywh(content.x(), y, content.width(), PLACE_ROW_H);
                if row.bottom() >= viewport.y() && row.y() <= viewport.bottom() {
                    let hovered = pointer
                        .is_some_and(|point| viewport.contains(point) && row.contains(point));
                    if hovered {
                        ctx.scene.fill_rounded_rect(
                            row,
                            theme.radius.medium,
                            theme.colors.shade.scale_alpha(1.8),
                        );
                    }
                    let fitted = ellipsize(
                        label,
                        (content.width() - 2.0 * PLACE_PAD_X).max(1.0),
                        theme.typography.body.size,
                        ctx.text,
                    );
                    ctx.label_left(
                        content.x() + PLACE_PAD_X,
                        row.center().y,
                        &fitted,
                        theme.typography.body.size,
                        weight::NORMAL,
                        theme.colors.text,
                    );
                }
                y += PLACE_ROW_H + theme.spacing.xs;
            }
        }
    }
    ctx.scene.pop_clip();
    scroll.paint_scrollbar(ctx, viewport);
}

fn paint_preview(
    ctx: &mut PaintCtx,
    rect: Rect,
    preview: Option<&Preview>,
    text: &dyn TextLayout,
    i18n: &LunaI18n,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let theme = *ctx.theme;
    Surface::view().paint(ctx, rect);
    let inner = Rect::from_xywh(
        rect.x() + theme.spacing.md,
        rect.y() + theme.spacing.md,
        (rect.width() - 2.0 * theme.spacing.md).max(1.0),
        (rect.height() - 2.0 * theme.spacing.md).max(1.0),
    );
    match preview {
        Some(Preview::Image {
            data,
            width,
            height,
        }) => {
            let scale = (inner.width() / *width as f64).min(inner.height() / *height as f64);
            let image = Rect::from_xywh(
                inner.center().x - (*width as f64 * scale) / 2.0,
                inner.center().y - (*height as f64 * scale) / 2.0,
                *width as f64 * scale,
                *height as f64 * scale,
            );
            ctx.scene.image(image, data.clone());
        }
        Some(Preview::Text(value)) => {
            let mut y = inner.y() + theme.typography.caption.size;
            for line in value.lines().take(12) {
                ctx.label_left(
                    inner.x(),
                    y,
                    &ellipsize(line, inner.width(), theme.typography.caption.size, text),
                    theme.typography.caption.size,
                    weight::NORMAL,
                    theme.colors.text,
                );
                y += theme.typography.caption.size + 4.0;
                if y > inner.bottom() {
                    break;
                }
            }
        }
        Some(Preview::Info(value)) => {
            ctx.label_left(
                inner.x(),
                inner.y() + theme.typography.body.size,
                value,
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
        None => ctx.label_center(
            rect.center().x,
            rect.center().y,
            i18n.tr("Select a file to preview"),
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.dim_text,
        ),
    }
}

fn places_viewport(rect: Rect, theme: &Theme) -> Rect {
    let content = Sidebar::new().content_rect(rect, theme);
    let pad_y = theme.spacing.xs;
    Rect::from_xywh(
        content.x(),
        content.y() + pad_y,
        content.width(),
        (content.height() - 2.0 * pad_y).max(0.0),
    )
}

fn places_content_rect(rect: Rect, theme: &Theme) -> Rect {
    let viewport = places_viewport(rect, theme);
    Rect::from_xywh(
        viewport.x(),
        viewport.y(),
        viewport.width(),
        viewport.height(),
    )
}

fn places_content_height(items: &[PlaceItem], theme: &Theme) -> f64 {
    items
        .iter()
        .map(|item| {
            let height = match item {
                PlaceItem::Header(_) => PLACE_HEADER_H,
                PlaceItem::Place { .. } => PLACE_ROW_H,
            };
            height + theme.spacing.xs
        })
        .sum()
}

fn place_at_row(
    items: &[PlaceItem],
    content: Rect,
    viewport: Rect,
    position: Point,
    theme: &Theme,
    scroll: f64,
) -> Option<PathBuf> {
    if !viewport.contains(position) {
        return None;
    }
    let mut y = content.y() - scroll;
    for item in items {
        let height = match item {
            PlaceItem::Header(_) => PLACE_HEADER_H,
            PlaceItem::Place { .. } => PLACE_ROW_H,
        };
        let row = Rect::from_xywh(content.x(), y, content.width(), height);
        if row.contains(position) {
            return match item {
                PlaceItem::Place { path, .. } => Some(path.clone()),
                PlaceItem::Header(_) => None,
            };
        }
        y += height + theme.spacing.xs;
    }
    None
}

/// Etykieta katalogu w pasku miejsc: ścieżka względem domu (z podkatalogami),
/// żeby np. `~/Luna` i `~/Luna/projekt` nie miały tej samej nazwy.
fn relative_label(path: &Path, home: &Path) -> String {
    if path == home {
        return "~".to_owned();
    }
    if let Ok(rest) = path.strip_prefix(home) {
        if rest.components().next().is_some() {
            return rest.to_string_lossy().into_owned();
        }
    }
    path.display().to_string()
}

/// Buduje listę miejsc bez duplikatów: „Ostatnie” pomija stałe miejsca i zakładki,
/// a zakładki pomijają to, co już jest na liście.
fn assemble_place_items(
    i18n: &LunaI18n,
    home: &Path,
    standard: Vec<(String, PathBuf)>,
    recent_dirs: Vec<PathBuf>,
    bookmark_dirs: Vec<PathBuf>,
) -> Vec<PlaceItem> {
    let standard_paths: Vec<PathBuf> = standard
        .iter()
        .filter(|(_, path)| path.is_dir())
        .map(|(_, path)| path.clone())
        .collect();
    let bookmarks: Vec<PathBuf> = bookmark_dirs
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();

    let mut items = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();

    let mut recent: Vec<PathBuf> = Vec::new();
    for path in recent_dirs {
        if !path.is_dir()
            || standard_paths.contains(&path)
            || bookmarks.contains(&path)
            || recent.contains(&path)
        {
            continue;
        }
        recent.push(path);
    }
    if !recent.is_empty() {
        items.push(PlaceItem::Header(i18n.tr("Recent").to_owned()));
        for path in recent {
            let label = relative_label(&path, home);
            seen.push(path.clone());
            items.push(PlaceItem::Place { label, path });
        }
    }

    for (label, path) in standard {
        if path.is_dir() && !seen.contains(&path) {
            seen.push(path.clone());
            items.push(PlaceItem::Place { label, path });
        }
    }

    for path in bookmarks {
        if seen.contains(&path) {
            continue;
        }
        let label = format!("★ {}", relative_label(&path, home));
        seen.push(path.clone());
        items.push(PlaceItem::Place { label, path });
    }

    items
}

fn path_components(path: &Path) -> Vec<String> {
    let home = home_dir();
    if path == home {
        return vec!["~".to_owned()];
    }
    if let Ok(rest) = path.strip_prefix(&home) {
        let mut out = vec!["~".to_owned()];
        for component in rest.components() {
            if let Component::Normal(name) = component {
                out.push(name.to_string_lossy().into_owned());
            }
        }
        return out;
    }
    let mut out = vec!["/".to_owned()];
    for component in path.components() {
        if let Component::Normal(name) = component {
            out.push(name.to_string_lossy().into_owned());
        }
    }
    out
}

fn segment_path(path: &Path, index: usize) -> PathBuf {
    let components = path_components(path);
    if index == 0 {
        return if components.first().is_some_and(|first| first == "~") {
            home_dir()
        } else {
            PathBuf::from("/")
        };
    }
    let mut target = if components.first().is_some_and(|first| first == "~") {
        home_dir()
    } else {
        PathBuf::from("/")
    };
    for component in components.iter().skip(1).take(index) {
        target.push(component);
    }
    target
}

/// Otwiera okno wyboru i czeka, aż użytkownik je zamknie.
pub fn run(
    request: PickerRequest,
    i18n: Rc<RefCell<LunaI18n>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut picker = Picker::with_i18n(request, Rc::clone(&i18n));
    let title = if picker.title.trim().is_empty() {
        let runtime = i18n.borrow();
        match picker.kind {
            PickerKind::Save => runtime.tr("Save File").to_owned(),
            PickerKind::SaveFiles => runtime.tr("Save Files").to_owned(),
            PickerKind::Open => runtime.tr("Open File").to_owned(),
        }
    } else {
        picker.title.clone()
    };
    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();
    let reply = picker.reply.clone();
    let answered = Arc::new(AtomicBool::new(false));

    let poll_i18n = Rc::clone(&i18n);
    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Portal")
        .initial_size(920, 620)
        .settings(settings)
        .system_dark(system_dark)
        .middle_click_paste(true)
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

        picker.poll_load();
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

fn portal_config_path(name: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("luna").join(name))
}

fn load_path_list(name: &str) -> Vec<PathBuf> {
    let Some(path) = portal_config_path(name) else {
        return Vec::new();
    };
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.starts_with('/'))
        .map(PathBuf::from)
        .collect()
}

fn save_path_list(name: &str, paths: &[PathBuf]) {
    let Some(path) = portal_config_path(name) else {
        return;
    };
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let text = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(path, format!("{text}\n"));
}

fn bookmark_directories() -> Vec<PathBuf> {
    load_path_list("portal-bookmarks")
}

fn recent_directories() -> Vec<PathBuf> {
    load_path_list("portal-recent")
}

fn record_recent_directory(path: &Path) {
    let mut recent = recent_directories();
    recent.retain(|saved| saved != path);
    recent.insert(0, path.to_path_buf());
    recent.truncate(8);
    save_path_list("portal-recent", &recent);
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn load_preview(entry: &PickerEntry, i18n: &LunaI18n) -> Option<Preview> {
    if entry.is_dir {
        return Some(Preview::Info(i18n.tr("Folder").to_owned()));
    }
    let size = entry.size.unwrap_or(0);
    if size > 16 * 1024 * 1024 {
        return Some(Preview::Info(format!(
            "{}\n{}",
            i18n.tr("File"),
            human_size(size)
        )));
    }
    match kind_for(&entry.name, false) {
        ItemKind::Image => {
            let reader = ImageReader::open(&entry.path)
                .ok()?
                .with_guessed_format()
                .ok()?;
            let image = reader.decode().ok()?;
            let thumbnail = image.thumbnail(640, 480).to_rgba8();
            let (width, height) = thumbnail.dimensions();
            Some(Preview::Image {
                data: Arc::new(ImageData::new(width, height, thumbnail.into_raw())),
                width,
                height,
            })
        }
        ItemKind::Text | ItemKind::Code => {
            let bytes = std::fs::read(&entry.path).ok()?;
            if bytes.contains(&0) {
                return Some(Preview::Info(i18n.tr("Binary file").to_owned()));
            }
            let text = String::from_utf8_lossy(&bytes)
                .chars()
                .take(16_000)
                .collect::<String>();
            Some(Preview::Text(text))
        }
        _ => Some(Preview::Info(format!(
            "{}\n{}",
            i18n.tr("File"),
            human_size(size)
        ))),
    }
}

fn read_dir(
    dir: &Path,
    filters: &[Filter],
    show_hidden: bool,
) -> std::io::Result<Vec<PickerEntry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && !show_hidden {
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
            modified: metadata.modified().ok(),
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
    let has_rules = filters
        .iter()
        .any(|filter| !filter.patterns.is_empty() || !filter.mime_types.is_empty());
    if !has_rules {
        return true;
    }
    if filters.iter().any(|filter| {
        filter
            .patterns
            .iter()
            .any(|pattern| glob_match(name, pattern))
    }) {
        return true;
    }
    let Some(mime) = mime_for(name) else {
        return false;
    };
    filters.iter().any(|filter| {
        filter
            .mime_types
            .iter()
            .any(|pattern| glob_match(mime, pattern))
    })
}

fn mime_for(name: &str) -> Option<&'static str> {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())?;
    Some(match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/x-rar-compressed",
        "txt" | "log" | "conf" | "ini" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "xml" => "application/xml",
        "json" => "application/json",
        "yaml" | "yml" => "application/yaml",
        _ => return None,
    })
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

fn valid_file_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains('\0')
}

fn unique_destination(dir: &Path, name: &str, planned: &[PathBuf]) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() && !planned.contains(&candidate) {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(name);
    let extension = path.extension().and_then(|extension| extension.to_str());
    let mut index = 1u64;
    loop {
        let file_name = match extension {
            Some(extension) => format!("{stem}-{index}.{extension}"),
            None => format!("{stem}-{index}"),
        };
        let candidate = dir.join(file_name);
        if !candidate.exists() && !planned.contains(&candidate) {
            return candidate;
        }
        index += 1;
    }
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

fn option_files(options: &HashMap<String, OwnedValue>) -> Vec<String> {
    let Some(value) = options.get("files") else {
        return Vec::new();
    };
    let Ok(files) = Vec::<Vec<u8>>::try_from(value.clone()) else {
        return Vec::new();
    };
    files
        .into_iter()
        .map(|bytes| bytes_to_path(&bytes).to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
        .collect()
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
        .map(|(name, rules)| {
            let mut patterns = Vec::new();
            let mut mime_types = Vec::new();
            for (kind, rule) in rules {
                match kind {
                    0 => patterns.push(rule),
                    1 => mime_types.push(rule),
                    _ => {}
                }
            }
            Filter {
                name,
                patterns,
                mime_types,
            }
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
    use libluna_render::TextEngine;

    fn filter(pattern: &str) -> Filter {
        Filter {
            name: "Test".to_owned(),
            patterns: vec![pattern.to_owned()],
            mime_types: Vec::new(),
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
            files: Vec::new(),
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
                mime_types: Vec::new(),
            }]
        ));
    }

    #[test]
    fn mime_filters_match_extensions_and_wildcards() {
        let filters = vec![
            Filter {
                name: "Images".to_owned(),
                patterns: vec!["*.png".to_owned()],
                mime_types: vec!["image/png".to_owned()],
            },
            Filter {
                name: "Audio".to_owned(),
                patterns: Vec::new(),
                mime_types: vec!["audio/*".to_owned()],
            },
        ];
        assert!(matches_filters("photo.PNG", &filters));
        assert!(matches_filters("song.flac", &filters));
        assert!(!matches_filters("document.pdf", &filters));
        assert!(!matches_filters("no-extension", &filters));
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
    fn hidden_files_are_toggleable() {
        let dir = temp_dir("hidden");
        std::fs::write(dir.join(".secret"), b"x").unwrap();
        std::fs::write(dir.join("visible.txt"), b"x").unwrap();
        let normal = read_dir(&dir, &[], false).unwrap();
        assert!(normal.iter().all(|entry| !entry.name.starts_with('.')));
        let with_hidden = read_dir(&dir, &[], true).unwrap();
        assert!(with_hidden.iter().any(|entry| entry.name == ".secret"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_accepts_typed_name() {
        let dir = temp_dir("save");
        let mut picker = Picker::new(request(PickerKind::Save, &dir, "wynik.dng"));
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        assert!(!reply.cancelled);
        assert_eq!(reply.paths, vec![dir.join("wynik.dng")]);
        let _ = std::fs::remove_dir_all(dir);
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
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_save_name_is_rejected() {
        let dir = temp_dir("empty");
        let mut picker = Picker::new(request(PickerKind::Save, &dir, ""));
        picker.name.set_text("");
        picker.accept();
        assert!(picker.pending_reply.is_none());
        assert!(picker.error.is_some());
        let _ = std::fs::remove_dir_all(dir);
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
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn directory_mode_returns_current_folder_without_selection() {
        let dir = temp_dir("directory");
        let mut request = request(PickerKind::Open, &dir, "");
        request.directory = true;
        let mut picker = Picker::new(request);
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        assert_eq!(reply.paths, vec![dir.clone()]);
        let _ = std::fs::remove_dir_all(dir);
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
        assert_eq!(parsed.current_folder, Some(dir.clone()));
        assert_eq!(parsed.current_name, "gotowe.dng");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn text_preview_is_limited_and_readable() {
        let dir = temp_dir("text-preview");
        let path = dir.join("note.txt");
        std::fs::write(&path, "Ala ma kota\nDruga linia").unwrap();
        let entry = PickerEntry {
            name: "note.txt".to_owned(),
            path: path.clone(),
            is_dir: false,
            size: Some(std::fs::metadata(&path).unwrap().len()),
            modified: None,
        };
        let preview = load_preview(&entry, &crate::i18n::new("en")).expect("podgląd");
        match preview {
            Preview::Text(text) => assert!(text.contains("Ala ma kota")),
            other => panic!("oczekiwano tekstu, jest {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn png_preview_is_decoded_to_a_thumbnail() {
        let dir = temp_dir("image-preview");
        let path = dir.join("photo.png");
        let image = image::RgbaImage::from_pixel(800, 600, image::Rgba([255, 0, 0, 255]));
        image.save(&path).unwrap();
        let entry = PickerEntry {
            name: "photo.png".to_owned(),
            path: path.clone(),
            is_dir: false,
            size: Some(std::fs::metadata(&path).unwrap().len()),
            modified: None,
        };
        let preview = load_preview(&entry, &crate::i18n::new("en")).expect("podgląd");
        match preview {
            Preview::Image { width, height, .. } => {
                assert!(width <= 640 && height <= 480);
            }
            other => panic!("oczekiwano obrazu, jest {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn path_components_map_back_to_directories() {
        let dir = temp_dir("path-components");
        let path = dir.join("projekt").join("pliki");
        let _ = std::fs::create_dir_all(&path);
        let components = path_components(&path);
        assert!(!components.is_empty());
        assert_eq!(components.last().map(String::as_str), Some("pliki"));
        assert_eq!(segment_path(&path, components.len() - 1), path);
        assert_eq!(segment_path(&path, 0), PathBuf::from("/"));
        let _ = std::fs::remove_dir_all(dir);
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
                modifiers: libluna_core::Modifiers::NONE,
            })],
            size,
            &theme,
            &text,
        );

        assert!(
            picker.view.scroll() > 0.0,
            "rolka w dół ma zwiększyć offset listy"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sidebar_layout_keeps_columns_inside_window() {
        let theme = Theme::dark();
        for width in [760.0, 920.0, 1400.0] {
            let layout = Layout::compute(Size::new(width, 620.0), &theme, false);
            assert!(layout.places.width() > 0.0);
            assert!(layout.places.x() >= 0.0);
            assert!(layout.places.right() <= layout.list.x());
            assert!(layout.list.width() > 100.0);
            assert!(layout.list.right() <= layout.preview.x());
            assert!(layout.preview.right() <= width);
        }
        let narrow = Layout::compute(Size::new(700.0, 620.0), &theme, false);
        assert!(narrow.list.x() > 0.0);
        assert!(narrow.list.right() <= narrow.preview.x());
        assert!(narrow.preview.right() <= 700.0);
    }

    #[test]
    fn header_controls_fit_between_window_controls() {
        let theme = Theme::dark();
        for width in [760.0, 920.0, 1400.0] {
            let layout = Layout::compute(Size::new(width, 620.0), &theme, false);
            assert!(layout.up.x() >= 0.0);
            assert!(layout.up.right() <= layout.home.x());
            assert!(layout.home.right() <= layout.new_folder.x());
            assert!(layout.new_folder.right() <= layout.path.x());
            assert!(layout.path.right() <= layout.search.x());
            assert!(layout.search.right() <= layout.menu.x());
            assert!(layout.menu.right() <= width);
            assert!(layout.search.width() > 100.0);
            assert!(layout.path.width() > 50.0);
        }
    }

    #[test]
    fn sidebar_rows_follow_scroll_offset_and_skip_headers() {
        let theme = Theme::dark();
        let rect = Rect::from_xywh(0.0, 100.0, 200.0, 140.0);
        let content = places_content_rect(rect, &theme);
        let viewport = places_viewport(rect, &theme);
        let items = vec![
            PlaceItem::Header("Ostatnie".to_owned()),
            PlaceItem::Place {
                label: "Ala".to_owned(),
                path: PathBuf::from("/tmp/ala"),
            },
            PlaceItem::Place {
                label: "Ola".to_owned(),
                path: PathBuf::from("/tmp/ola"),
            },
        ];
        let x = content.x() + PLACE_PAD_X;
        let header_point = Point::new(x, content.y() + 12.0);
        assert_eq!(
            place_at_row(&items, content, viewport, header_point, &theme, 0.0),
            None
        );
        let first_point = Point::new(x, content.y() + 24.0 + theme.spacing.xs + 17.0);
        assert_eq!(
            place_at_row(&items, content, viewport, first_point, &theme, 0.0),
            Some(PathBuf::from("/tmp/ala"))
        );
        let second_scroll = 24.0 + theme.spacing.xs + PLACE_ROW_H + theme.spacing.xs;
        let second_point = Point::new(x, content.y() + 17.0);
        assert_eq!(
            place_at_row(
                &items,
                content,
                viewport,
                second_point,
                &theme,
                second_scroll
            ),
            Some(PathBuf::from("/tmp/ola"))
        );
    }

    #[test]
    fn save_files_builds_unique_paths_and_rejects_unsafe_names() {
        let dir = temp_dir("save-files");
        std::fs::write(dir.join("photo.png"), b"x").unwrap();
        let mut first = request(PickerKind::SaveFiles, &dir, "");
        first.files = vec!["photo.png".to_owned(), "nowy.txt".to_owned()];
        let mut picker = Picker::new(first);
        picker.accept();
        let reply = picker.pending_reply.expect("odpowiedź");
        assert!(!reply.cancelled);
        assert_eq!(
            reply.paths,
            vec![dir.join("photo-1.png"), dir.join("nowy.txt")]
        );

        let mut second = request(PickerKind::SaveFiles, &dir, "");
        second.files = vec!["../escapuje".to_owned()];
        let mut picker = Picker::new(second);
        picker.accept();
        assert!(picker.pending_reply.is_none());
        assert!(picker.error.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_path_bar_area_starts_window_move() {
        let dir = temp_dir("move");
        let mut picker = Picker::new(request(PickerKind::Open, &dir, ""));
        let theme = Theme::dark();
        let text = TextEngine::system();
        let size = Size::new(920.0, 620.0);
        let layout = Layout::compute(size, &theme, false);
        let position = Point::new(layout.path.right() - 2.0, layout.path.center().y);
        let bar = PathBar::new(path_components(&picker.dir));
        assert_eq!(
            bar.index_at(layout.path, &text, &theme, position),
            None,
            "punkt testowy musi być pustym miejscem paska ścieżki"
        );
        let moved = picker.handle_events(
            &[Event::PointerButton(libluna_core::PointerEvent {
                position,
                button: PointerButton::Left,
                state: ButtonState::Pressed,
                modifiers: libluna_core::Modifiers::NONE,
            })],
            size,
            &theme,
            &text,
        );
        assert!(moved, "puste miejsce paska ścieżki ma przesuwać okno");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn place_labels_keep_subdirectories() {
        let home = Path::new("/home/u");
        assert_eq!(relative_label(&home.join("Luna"), home), "Luna");
        assert_eq!(
            relative_label(&home.join("Luna/projekt"), home),
            "Luna/projekt"
        );
        assert_eq!(relative_label(Path::new("/mnt/usb"), home), "/mnt/usb");
    }

    #[test]
    fn places_skip_duplicates_across_sections() {
        let root = temp_dir("places");
        let home = root.join("home");
        let desktop = home.join("Desktop");
        let luna = home.join("Luna");
        let project = luna.join("projekt");
        let bookmarked = home.join("Bookmarked");
        for dir in [&home, &desktop, &luna, &project, &bookmarked] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let i18n = crate::i18n::new("en");
        let standard = vec![
            ("Home".to_owned(), home.clone()),
            ("Desktop".to_owned(), desktop.clone()),
        ];
        let items = assemble_place_items(
            &i18n,
            &home,
            standard,
            vec![
                home.clone(),
                desktop.clone(),
                luna.clone(),
                project.clone(),
                luna.clone(),
            ],
            vec![desktop.clone(), bookmarked.clone(), project.clone()],
        );
        let places: Vec<&Path> = items
            .iter()
            .filter_map(|item| match item {
                PlaceItem::Place { path, .. } => Some(path.as_path()),
                PlaceItem::Header(_) => None,
            })
            .collect();
        assert_eq!(
            places,
            vec![
                luna.as_path(),
                home.as_path(),
                desktop.as_path(),
                bookmarked.as_path(),
                project.as_path(),
            ]
        );
        let labels: Vec<Option<&str>> = items
            .iter()
            .map(|item| match item {
                PlaceItem::Place { label, .. } => Some(label.as_str()),
                PlaceItem::Header(_) => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                None,
                Some("Luna"),
                Some("Home"),
                Some("Desktop"),
                Some("★ Bookmarked"),
                Some("★ Luna/projekt"),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
