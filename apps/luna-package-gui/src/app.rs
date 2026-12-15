//! Stan aplikacji i akcje na paczkach (instalacja, usuwanie, uruchamianie).

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use libluna::core::{Color, Point, Rect, Theme};
use libluna::widgets::{Entry, ScrollView, WindowControl};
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
    pub packages: Vec<InstalledPackage>,
    pub selected: Option<usize>,
    pub pointer: Option<Point>,
    pub controls_hover: Option<WindowControl>,
    pub entry: Entry,
    pub entry_focused: bool,
    /// Ostatni tekst, dla którego policzono wykrywanie formatu.
    detect_last: String,
    pub detect_line: Option<String>,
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
    pub fn new() -> Self {
        let mut app = Self {
            packages: Vec::new(),
            selected: None,
            pointer: None,
            controls_hover: None,
            entry: Entry::new("Ścieżka do paczki (.deb, .rpm, .AppImage, .pag…)"),
            entry_focused: false,
            detect_last: String::new(),
            detect_line: None,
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
            self.set_status(
                StatusKind::Error,
                format!("Nie ma pliku {}", path.display()),
            );
            return;
        }
        let format = Format::detect(&path);
        if !format.is_supported() {
            self.set_status(
                StatusKind::Error,
                format!("Nie rozpoznano formatu: {}", path.display()),
            );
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
            self.set_status(
                StatusKind::Error,
                format!("Nie ma pliku {}", path.display()),
            );
            return;
        }
        let format = Format::detect(&path);
        if !format.is_supported() {
            self.set_status(
                StatusKind::Error,
                format!("Nie rozpoznano formatu: {}", path.display()),
            );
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
            self.detect_line = Some(format!("Wykryto format: {} — {name}", format.name()));
        } else {
            self.detect_line = Some("Nie rozpoznano formatu paczki".to_owned());
        }
    }

    pub fn open_picker(&mut self) {
        if self.entry_focused {
            self.entry_focused = false;
            self.entry.set_focused(false);
        }
        self.picker = Some(Picker::new());
    }

    pub fn picker_add_selected(&mut self) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        if picker.selected.is_none() {
            picker.preview = Some("Najpierw wybierz plik z listy".to_owned());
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
            self.set_status(StatusKind::Error, "Podaj ścieżkę do paczki");
            return;
        }
        let path = expand_path(&text);
        if !path.is_file() {
            self.set_status(
                StatusKind::Error,
                format!("Nie ma pliku {}", path.display()),
            );
            return;
        }
        self.prompt_install(path);
        self.entry.clear();
        self.detect_last.clear();
        self.detect_line = None;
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
            return Err(format!("Nie ma pliku {}", path.display()));
        }
        let format = Format::detect(path);
        if !format.is_supported() {
            return Err(format!("Nie rozpoznano formatu: {}", path.display()));
        }
        let meta = metadata::read(path, format);
        // Ten sam ID → aktualizacja (nadpisanie) zamiast duplikatu `-2`.
        let update = registry::find(&meta.id()).is_ok();
        let installed = registry::install(path, format, &meta, update, None, None, add_to_menu)
            .map_err(|err| err.to_string())?;
        let verb = if update {
            "Zaktualizowano"
        } else {
            "Zainstalowano"
        };
        Ok(format!(
            "{verb} {} ({}) — {}",
            installed.info.name, installed.info.format, installed.id
        ))
    }

    pub fn run_package(&mut self, index: usize) {
        let Some(package) = self.packages.get(index) else {
            return;
        };
        let id = package.id.clone();
        let name = package.info.name.clone();
        let Some(cli) = util::cli_executable() else {
            self.set_status(
                StatusKind::Error,
                "Nie znaleziono binarki `luna-package` (ustaw LUNA_PACKAGE_BIN)",
            );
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
                self.set_status(StatusKind::Info, format!("Uruchamiam {name}…"));
            }
            Err(err) => self.set_status(
                StatusKind::Error,
                format!("Nie można uruchomić {name}: {err}"),
            ),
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
                self.set_status(StatusKind::Info, format!("Uruchomiono {name}"));
            }
            Ok(RunOutcome::Exited {
                success,
                code,
                log,
                log_path,
            }) => {
                self.run_watch = None;
                if success {
                    self.set_status(
                        StatusKind::Info,
                        format!(
                            "{name}: program zakończył się (kod {}) — log: {}",
                            code.unwrap_or(0),
                            log_path.display()
                        ),
                    );
                } else {
                    let line = log
                        .lines()
                        .map(str::trim)
                        .find(|line| !line.is_empty())
                        .unwrap_or("brak komunikatu");
                    self.set_status(
                        StatusKind::Error,
                        format!("{name}: {line} (log: {})", log_path.display()),
                    );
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
                self.set_status(StatusKind::Success, format!("Usunięto {name}"));
            }
            Err(err) => self.set_status(StatusKind::Error, format!("Nie można usunąć: {err}")),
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
