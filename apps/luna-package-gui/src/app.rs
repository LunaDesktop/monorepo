//! Stan aplikacji i akcje na paczkach (instalacja, usuwanie, uruchamianie).

use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use libluna::core::{Color, Point, Rect, Theme};
use libluna::widgets::{Entry, ScrollView, WindowControl};
use libluna_i18n::LunaI18n;
use luna_package::format::Format;
use luna_package::metadata;
use luna_package::registry::{self, InstalledPackage};
use luna_package::util;

use crate::picker::Picker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Success,
    Error,
}

impl StatusKind {
    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Info => theme.colors.dim_text,
            Self::Success => theme.colors.success,
            Self::Error => theme.colors.error,
        }
    }
}

pub enum RunOutcome {
    /// Proces nadal działa po krótkim okresie próbnym.
    Running,
    Exited {
        success: bool,
        code: Option<i32>,
        log: String,
        log_path: PathBuf,
    },
}

pub struct RunWatch {
    name: String,
    rx: Receiver<RunOutcome>,
}

/// Paczka wskazana argumentem CLI, czekająca na decyzję „zainstaluj”.
pub struct PendingInstall {
    pub path: PathBuf,
    pub format: Format,
    pub name: String,
    pub version: String,
    pub description: String,
    pub add_to_menu: bool,
}

pub struct App {
    i18n: Rc<RefCell<LunaI18n>>,
    pub packages: Vec<InstalledPackage>,
    pub selected: Option<usize>,
    pub pointer: Option<Point>,
    pub controls_hover: Option<WindowControl>,
    pub entry: Entry,
    pub entry_focused: bool,
    /// Ostatni tekst, dla którego policzono wykrywanie formatu.
    detect_last: String,
    pub detect_line: Option<String>,
    pub detect_ok: bool,
    pub status: Option<(StatusKind, String)>,
    pub picker: Option<Picker>,
    pub info: Option<InstalledPackage>,
    pub list_scroll: ScrollView,
    pub pending_close: bool,
    pub pending_minimize: bool,
    pub pending_maximize: bool,
    pub pending_move: bool,
    pub pending_paste: bool,
    pub pending_install: Option<PendingInstall>,
    run_watch: Option<RunWatch>,
}

/// Zamienia `~/…` na ścieżkę w katalogu domowym (reszta bez zmian).
fn expand_path(text: &str) -> PathBuf {
    let text = text.trim();
    if text == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = text.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(text)
}

impl App {
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::with_i18n(Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    pub fn with_i18n(i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let placeholder = i18n
            .borrow()
            .tr("Package path (.deb, .rpm, .AppImage, .pag…)")
            .to_owned();
        let mut app = Self {
            i18n,
            packages: Vec::new(),
            selected: None,
            pointer: None,
            controls_hover: None,
            entry: Entry::new(placeholder),
            entry_focused: false,
            detect_last: String::new(),
            detect_line: None,
            detect_ok: false,
            status: None,
            picker: None,
            info: None,
            list_scroll: ScrollView::new(),
            pending_close: false,
            pending_minimize: false,
            pending_maximize: false,
            pending_move: false,
            pending_paste: false,
            pending_install: None,
            run_watch: None,
        };
        app.reload();
        app
    }

    pub fn tr(&self, key: &str) -> String {
        self.i18n.borrow().tr(key).to_owned()
    }

    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.i18n.borrow().tr_args(key, args)
    }

    fn file_not_found(&self, path: &Path) -> String {
        let path = path.display().to_string();
        self.tr_args("File not found: {path}", &[("path", &path)])
    }

    fn unrecognized_format(&self, path: &Path) -> String {
        let path = path.display().to_string();
        self.tr_args("Unrecognized format: {path}", &[("path", &path)])
    }

    pub fn reload(&mut self) {
        self.packages = registry::list().unwrap_or_default();
        if self
            .selected
            .is_some_and(|index| index >= self.packages.len())
        {
            self.selected = None;
        }
    }

    /// Obsługuje plik podany z linii poleceń (skojarzenie „otwórz w Paczkach”).
    ///
    /// Jeśli ta sama paczka (ID albo źródło) jest już zainstalowana, od razu ją
    /// uruchamia. W przeciwnym razie pokazuje okno instalatora z podsumowaniem.
    pub fn open_from_cli(&mut self, args: &[String]) {
        let Some(arg) = args.iter().find(|arg| !arg.starts_with('-')) else {
            return;
        };
        let path = expand_path(arg);
        if !path.is_file() {
            let message = self.file_not_found(&path);
            self.set_status(StatusKind::Error, message);
            return;
        }
        let format = Format::detect(&path);
        if !format.is_supported() {
            let message = self.unrecognized_format(&path);
            self.set_status(StatusKind::Error, message);
            return;
        }

        let meta = metadata::read(&path, format);
        let id = meta.id();
        if let Some(index) = self.installed_index(&id, &path) {
            self.selected = Some(index);
            self.run_package(index);
            return;
        }
        self.prompt_install(path);
    }

    /// Pokazuje okno instalatora dla pliku (z opcją dodania do menu).
    pub fn prompt_install(&mut self, path: PathBuf) {
        if !path.is_file() {
            let message = self.file_not_found(&path);
            self.set_status(StatusKind::Error, message);
            return;
        }
        let format = Format::detect(&path);
        if !format.is_supported() {
            let message = self.unrecognized_format(&path);
            self.set_status(StatusKind::Error, message);
            return;
        }
        let meta = metadata::read(&path, format);
        let fallback = util::name_from_filename(&path);
        self.pending_install = Some(PendingInstall {
            path,
            format,
            name: if meta.name.is_empty() {
                fallback
            } else {
                meta.name
            },
            version: meta.version,
            description: meta.description,
            add_to_menu: true,
        });
    }

    /// Indeks zainstalowanej paczki o tym ID albo wskazującej na ten sam plik.
    fn installed_index(&self, id: &str, path: &Path) -> Option<usize> {
        if let Some(index) = self.packages.iter().position(|package| package.id == id) {
            return Some(index);
        }
        let canonical = fs::canonicalize(path).ok()?;
        self.packages.iter().position(|package| {
            fs::canonicalize(&package.info.source)
                .map(|source| source == canonical)
                .unwrap_or(false)
        })
    }

    /// Instaluje paczkę z okna instalatora; opcjonalnie uruchamia po instalacji.
    pub fn confirm_install(&mut self, run_after: bool) {
        let Some(pending) = self.pending_install.take() else {
            return;
        };
        let id = metadata::read(&pending.path, pending.format).id();
        let name = pending.name.clone();
        self.install_paths(std::slice::from_ref(&pending.path), pending.add_to_menu);
        if !run_after
            || self
                .status
                .as_ref()
                .is_some_and(|(kind, _)| *kind == StatusKind::Error)
        {
            return;
        }
        let index = self.installed_index(&id, &pending.path).or_else(|| {
            self.packages
                .iter()
                .position(|package| package.info.name == name)
        });
        if let Some(index) = index {
            self.selected = Some(index);
            self.run_package(index);
        }
    }

    pub fn cancel_install(&mut self) {
        self.pending_install = None;
    }

    pub fn set_status(&mut self, kind: StatusKind, text: impl Into<String>) {
        self.status = Some((kind, text.into()));
    }

    /// Wykrywanie formatu na bieżąco, gdy użytkownik wpisuje ścieżkę ręcznie.
    pub fn update_detection(&mut self) {
        let text = self.entry.text().trim().to_owned();
        if self.detect_last == text {
            return;
        }
        self.detect_last = text.clone();
        self.detect_line = None;
        self.detect_ok = false;
        if text.is_empty() {
            return;
        }
        let path = expand_path(&text);
        if !path.is_file() {
            return;
        }
        let format = Format::detect(&path);
        if format.is_supported() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| text.clone());
            let line = self.tr_args(
                "Detected format: {format} — {name}",
                &[("format", format.name()), ("name", &name)],
            );
            self.detect_line = Some(line);
            self.detect_ok = true;
        } else {
            self.detect_line = Some(self.tr("Package format not recognized"));
            self.detect_ok = false;
        }
    }

    pub fn open_picker(&mut self) {
        if self.entry_focused {
            self.entry_focused = false;
            self.entry.set_focused(false);
        }
        self.picker = Some(Picker::new(Rc::clone(&self.i18n)));
    }

    pub fn picker_add_selected(&mut self) {
        if self.picker.is_none() {
            return;
        }
        let message = self.tr("Select a file from the list first");
        let Some(picker) = &mut self.picker else {
            return;
        };
        if picker.selected.is_none() {
            picker.preview = Some(message);
            picker.preview_ok = false;
            return;
        }
        let Some(path) = picker.activate() else {
            // `activate` mógł wejść do katalogu — zostajemy w oknie wyboru.
            return;
        };
        self.picker = None;
        self.prompt_install(path);
    }

    pub fn install_entry(&mut self) {
        let text = self.entry.text().trim().to_owned();
        if text.is_empty() {
            let message = self.tr("Enter a package path");
            self.set_status(StatusKind::Error, message);
            return;
        }
        let path = expand_path(&text);
        if !path.is_file() {
            let message = self.file_not_found(&path);
            self.set_status(StatusKind::Error, message);
            return;
        }
        self.prompt_install(path);
        self.entry.clear();
        self.detect_last.clear();
        self.detect_line = None;
        self.detect_ok = false;
    }

    /// Instaluje/aktualizuje paczki i pokazuje zbiorczy komunikat.
    pub fn install_paths(&mut self, paths: &[PathBuf], add_to_menu: bool) {
        let mut done = Vec::new();
        let mut errors = Vec::new();
        for path in paths {
            match self.install_one(path, add_to_menu) {
                Ok(message) => done.push(message),
                Err(message) => errors.push(message),
            }
        }
        self.reload();

        if errors.is_empty() && !done.is_empty() {
            self.set_status(StatusKind::Success, done.join(" • "));
        } else {
            let mut parts = done;
            parts.extend(errors);
            self.set_status(StatusKind::Error, parts.join(" • "));
        }
    }

    fn install_one(&mut self, path: &Path, add_to_menu: bool) -> Result<String, String> {
        if !path.is_file() {
            return Err(self.file_not_found(path));
        }
        let format = Format::detect(path);
        if !format.is_supported() {
            return Err(self.unrecognized_format(path));
        }
        let meta = metadata::read(path, format);
        // Ten sam ID → aktualizacja (nadpisanie) zamiast duplikatu `-2`.
        let update = registry::find(&meta.id()).is_ok();
        let installed = registry::install(path, format, &meta, update, None, None, add_to_menu)
            .map_err(|err| err.localized(&self.i18n.borrow()))?;
        let key = if update {
            "Updated {name} ({format}) — {id}"
        } else {
            "Installed {name} ({format}) — {id}"
        };
        Ok(self.tr_args(
            key,
            &[
                ("name", &installed.info.name),
                ("format", &installed.info.format),
                ("id", &installed.id),
            ],
        ))
    }

    pub fn run_package(&mut self, index: usize) {
        let Some(package) = self.packages.get(index) else {
            return;
        };
        let id = package.id.clone();
        let name = package.info.name.clone();
        let Some(cli) = util::cli_executable() else {
            let message =
                self.tr("Could not find the `luna-package` binary (set LUNA_PACKAGE_BIN)");
            self.set_status(StatusKind::Error, message);
            return;
        };

        // Pełne wyjście trafia do logu, żeby GUI mogło pokazać prawdziwy błąd
        // (np. brak biblioteki), zamiast tylko „Uruchamiam…”.
        let log_path = util::package_cache_dir().join("gui-run.log");
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&log_path)
            .ok();
        let stdout = file
            .as_ref()
            .and_then(|file| file.try_clone().ok())
            .map(Stdio::from)
            .unwrap_or_else(Stdio::null);
        let stderr = file
            .as_ref()
            .and_then(|file| file.try_clone().ok())
            .map(Stdio::from)
            .unwrap_or_else(Stdio::null);

        let spawned = Command::new(cli)
            .arg("run")
            .arg("--installed")
            .arg(&id)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr)
            .spawn();

        match spawned {
            Ok(mut child) => {
                let (tx, rx) = mpsc::channel();
                let log = log_path.clone();
                std::thread::spawn(move || {
                    let start = Instant::now();
                    loop {
                        match child.try_wait() {
                            Ok(Some(status)) => {
                                let text = fs::read_to_string(&log).unwrap_or_default();
                                let _ = tx.send(RunOutcome::Exited {
                                    success: status.success(),
                                    code: status.code(),
                                    log: text,
                                    log_path: log,
                                });
                                return;
                            }
                            Ok(None) => {
                                if start.elapsed() >= Duration::from_millis(1500) {
                                    let _ = tx.send(RunOutcome::Running);
                                    return;
                                }
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            Err(_) => {
                                let _ = tx.send(RunOutcome::Running);
                                return;
                            }
                        }
                    }
                });
                self.run_watch = Some(RunWatch {
                    name: name.clone(),
                    rx,
                });
                let message = self.tr_args("Starting {name}…", &[("name", &name)]);
                self.set_status(StatusKind::Info, message);
            }
            Err(err) => {
                let err = err.to_string();
                let message = self.tr_args(
                    "Could not start {name}: {err}",
                    &[("name", &name), ("err", &err)],
                );
                self.set_status(StatusKind::Error, message);
            }
        }
    }

    /// Sprawdza, czy uruchomiony proces zakończył się w okresie próbnym.
    pub fn poll_run(&mut self) {
        let Some((name, received)) = self
            .run_watch
            .as_ref()
            .map(|watch| (watch.name.clone(), watch.rx.try_recv()))
        else {
            return;
        };
        match received {
            Ok(RunOutcome::Running) => {
                self.run_watch = None;
                let message = self.tr_args("Started {name}", &[("name", &name)]);
                self.set_status(StatusKind::Info, message);
            }
            Ok(RunOutcome::Exited {
                success,
                code,
                log,
                log_path,
            }) => {
                self.run_watch = None;
                if success {
                    let code = code.unwrap_or(0).to_string();
                    let log = log_path.display().to_string();
                    let message = self.tr_args(
                        "{name}: program exited (code {code}) — log: {log}",
                        &[("name", &name), ("code", &code), ("log", &log)],
                    );
                    self.set_status(StatusKind::Info, message);
                } else {
                    let no_message = self.tr("no message");
                    let line = log
                        .lines()
                        .map(str::trim)
                        .find(|line| !line.is_empty())
                        .unwrap_or(&no_message)
                        .to_owned();
                    let log = log_path.display().to_string();
                    let message = self.tr_args(
                        "{name}: {line} (log: {log})",
                        &[("name", &name), ("line", &line), ("log", &log)],
                    );
                    self.set_status(StatusKind::Error, message);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.run_watch = None,
        }
    }

    pub fn run_pending(&self) -> bool {
        self.run_watch.is_some()
    }

    pub fn remove_package(&mut self, index: usize) {
        let Some(package) = self.packages.get(index) else {
            return;
        };
        let name = package.info.name.clone();
        match registry::remove(&package.id) {
            Ok(_) => {
                self.selected = None;
                self.reload();
                let message = self.tr_args("Removed {name}", &[("name", &name)]);
                self.set_status(StatusKind::Success, message);
            }
            Err(err) => {
                let err = err.localized(&self.i18n.borrow());
                let message = self.tr_args("Could not remove: {err}", &[("err", &err)]);
                self.set_status(StatusKind::Error, message);
            }
        }
    }

    pub fn info_package(&mut self, index: usize) {
        if let Some(package) = self.packages.get(index) {
            self.info = Some(package.clone());
        }
    }

    /// Numer paczki pod kursorem (z uwzględnieniem przewinięcia).
    pub fn package_at(&self, body: Rect, row_height: f64, gap: f64, point: Point) -> Option<usize> {
        if !body.contains(point) {
            return None;
        }
        let y = point.y - body.y() + self.list_scroll.offset();
        if y < 0.0 {
            return None;
        }
        let stride = row_height + gap;
        let index = (y / stride).floor() as usize;
        if index >= self.packages.len() {
            return None;
        }
        let within = y - index as f64 * stride;
        (within <= row_height).then_some(index)
    }
}
