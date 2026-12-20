//! Wbudowany wybór pliku: lista katalogów i paczek z automatycznym wykrywaniem formatu.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use libluna::core::{Point, Rect};
use libluna::widgets::ScrollView;
use libluna_i18n::LunaI18n;
use luna_package::format::Format;
use luna_package::metadata;
use luna_package::util;

/// Wysokość wiersza listy (piksele logiczne).
pub const ROW_H: f64 = 40.0;

#[derive(Debug, Clone)]
pub struct PickEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub format: Option<Format>,
}

pub struct Picker {
    pub dir: PathBuf,
    pub entries: Vec<PickEntry>,
    pub selected: Option<usize>,
    pub show_all: bool,
    pub scroll: ScrollView,
    pub error: Option<String>,
    pub preview: Option<String>,
    pub preview_ok: bool,
    i18n: Rc<RefCell<LunaI18n>>,
    pointer: Option<Point>,
}

impl Picker {
    pub fn new(i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let mut picker = Self {
            dir: start_dir(),
            entries: Vec::new(),
            selected: None,
            show_all: false,
            scroll: ScrollView::new(),
            error: None,
            preview: None,
            preview_ok: false,
            i18n,
            pointer: None,
        };
        picker.refresh();
        picker
    }

    pub fn tr(&self, key: &str) -> String {
        self.i18n.borrow().tr(key).to_owned()
    }

    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.i18n.borrow().tr_args(key, args)
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        self.selected = None;
        self.preview = None;
        self.preview_ok = false;
        self.error = None;
        self.scroll = ScrollView::new();

        let dir_entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) => {
                let dir = self.dir.display().to_string();
                let err = err.to_string();
                self.error = Some(self.tr_args(
                    "Could not open {dir}: {err}",
                    &[("dir", &dir), ("err", &err)],
                ));
                return;
            }
        };

        for entry in dir_entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            let format = (!is_dir).then(|| Format::detect(&path));
            if !is_dir && !self.show_all && !format.is_some_and(Format::is_supported) {
                continue;
            }
            self.entries.push(PickEntry {
                path,
                name,
                is_dir,
                format,
            });
        }

        self.entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    pub fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            if parent != self.dir {
                self.dir = parent.to_path_buf();
                self.refresh();
            }
        }
    }

    pub fn set_pointer(&mut self, pointer: Option<Point>) {
        self.pointer = pointer;
    }

    pub fn pointer_hover(&self, rect: Rect) -> bool {
        self.pointer.is_some_and(|point| rect.contains(point))
    }

    /// Klik: katalog otwiera, plik zaznacza.
    pub fn click(&mut self, index: usize) {
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        if entry.is_dir {
            let path = entry.path.clone();
            self.dir = path;
            self.refresh();
        } else {
            self.select(index);
        }
    }

    /// Strzałki góra/dół: zaznaczenie bez wchodzenia do katalogów.
    pub fn move_selection(&mut self, delta: i32) {
        if self.entries.is_empty() {
            self.selected = None;
            return;
        }
        let len = self.entries.len() as i32;
        let current = self
            .selected
            .map(|index| index as i32)
            .unwrap_or(if delta >= 0 { -1 } else { 0 });
        let next = (current + delta).rem_euclid(len);
        self.select(next as usize);
    }

    /// Enter / „Dodaj”: katalog otwiera, plik zwraca do zainstalowania.
    pub fn activate(&mut self) -> Option<PathBuf> {
        let index = self.selected?;
        let entry = self.entries.get(index)?;
        if entry.is_dir {
            let path = entry.path.clone();
            self.dir = path;
            self.refresh();
            None
        } else {
            Some(entry.path.clone())
        }
    }

    fn select(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        self.selected = Some(index);
        let (text, ok) = self.describe(index);
        self.preview = Some(text);
        self.preview_ok = ok;
    }

    fn describe(&self, index: usize) -> (String, bool) {
        let Some(entry) = self.entries.get(index) else {
            return (String::new(), false);
        };
        if entry.is_dir {
            return (self.tr("directory"), false);
        }
        let Some(format) = entry.format else {
            return (self.tr("unknown format"), false);
        };
        if !format.is_supported() {
            return (self.tr("unsupported format"), false);
        }
        let meta = metadata::read(&entry.path, format);
        let name = if meta.name.is_empty() {
            util::name_from_filename(&entry.path)
        } else {
            meta.name
        };
        let version = if meta.version.is_empty() {
            String::new()
        } else {
            format!(" {}", meta.version)
        };
        let text = self.tr_args(
            "Detected: {format} — {name}{version}",
            &[
                ("format", format.name()),
                ("name", &name),
                ("version", &version),
            ],
        );
        (text, true)
    }
}

/// Katalog startowy: `~/Downloads`, potem `$HOME`, na końcu bieżący katalog.
pub fn start_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| Path::new("/").to_path_buf())
}
