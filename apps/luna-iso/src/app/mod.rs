//! Stan aplikacji MVP i komunikacja z wątkami tła (detekcja systemu, budowa).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::build::{BuildJobHandle, BuildPlanFile, append_history, load_history, spawn_build};
use crate::core::{BuildEvent, BuildRecord, LogLevel, LogLine};
use crate::packages::{self, PackageCatalog, PackageCategory, RemovalImpact, removal_impact};
use crate::profiles::{Profile, ProfileEntry, ProfileStore, SCHEMA_VERSION, load_profile};
use crate::system::{self, SystemFacts};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Dark => "Ciemny",
            Self::Light => "Jasny",
            Self::System => "Systemowy",
        }
    }

    pub fn all() -> &'static [ThemeMode] {
        &[Self::Dark, Self::Light, Self::System]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_theme")]
    pub theme: ThemeMode,
    #[serde(default)]
    pub verbose_logging: bool,
    #[serde(default)]
    pub default_dry_run: bool,
    #[serde(default)]
    pub profile_yaml: bool,
}

fn default_theme() -> ThemeMode {
    ThemeMode::Dark
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            verbose_logging: false,
            default_dry_run: false,
            profile_yaml: false,
        }
    }
}

impl AppSettings {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/var/tmp"));
        base.join("luna-iso/settings.toml")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|content| toml::from_str(&content).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> crate::core::Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(self).unwrap_or_default())?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    System,
    Packages,
    Build,
    Profiles,
    Settings,
}

impl Page {
    pub fn all() -> &'static [Page] {
        &[
            Self::System,
            Self::Packages,
            Self::Build,
            Self::Profiles,
            Self::Settings,
        ]
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Packages => "Pakiety",
            Self::Build => "Live + Build",
            Self::Profiles => "Profile",
            Self::Settings => "Ustawienia",
        }
    }

    pub fn short(&self) -> &'static str {
        match self {
            Self::System => "◎  System",
            Self::Packages => "▣  Pakiety",
            Self::Build => "⚙  Live + Build",
            Self::Profiles => "▦  Profile",
            Self::Settings => "✦  Ustawienia",
        }
    }

    pub fn index(&self) -> usize {
        Self::all().iter().position(|p| p == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub enum LoadState {
    Loading,
    Ready,
    Failed(String),
}

impl LoadState {
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectionBundle {
    pub facts: SystemFacts,
    pub catalog: PackageCatalog,
}

pub enum AppEvent {
    Detected(Result<DetectionBundle, String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageShowFilter {
    All,
    Installed,
    Selected,
    NotInstalled,
    Orphans,
}

impl PackageShowFilter {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "Wszystkie",
            Self::Installed => "Zainstalowane",
            Self::Selected => "Zaznaczone",
            Self::NotInstalled => "Niezainstalowane",
            Self::Orphans => "Osierocone",
        }
    }

    pub fn all() -> &'static [PackageShowFilter] {
        &[
            Self::All,
            Self::Installed,
            Self::Selected,
            Self::NotInstalled,
            Self::Orphans,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageSort {
    Name,
    SizeDesc,
    SizeAsc,
    Category,
    Version,
}

impl PackageSort {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Name => "Nazwa",
            Self::SizeDesc => "Rozmiar (malejąco)",
            Self::SizeAsc => "Rozmiar (rosnąco)",
            Self::Category => "Kategoria",
            Self::Version => "Wersja",
        }
    }

    pub fn all() -> &'static [PackageSort] {
        &[
            Self::Name,
            Self::SizeDesc,
            Self::SizeAsc,
            Self::Category,
            Self::Version,
        ]
    }
}

pub struct PackageFilterState {
    pub search: String,
    pub category: Option<PackageCategory>,
    pub show: PackageShowFilter,
    pub sort: PackageSort,
    pub selected_detail: Option<String>,
    pub pending_removal: Option<RemovalImpact>,
}

impl Default for PackageFilterState {
    fn default() -> Self {
        Self {
            search: String::new(),
            category: None,
            show: PackageShowFilter::All,
            sort: PackageSort::Name,
            selected_detail: None,
            pending_removal: None,
        }
    }
}

pub struct LunaIsoApp {
    pub tx: Sender<AppEvent>,
    pub rx: Receiver<AppEvent>,
    pub settings: AppSettings,
    pub page: Page,
    pub profile: Profile,
    pub profile_name: String,
    pub profile_store: ProfileStore,
    pub profiles: Vec<ProfileEntry>,
    pub profile_name_input: String,
    pub profile_format_yaml: bool,
    pub import_path: String,
    pub export_path: String,
    pub system: Option<SystemFacts>,
    pub catalog: Option<PackageCatalog>,
    pub detection_state: LoadState,
    pub selected_packages: BTreeSet<String>,
    pub selection_initialized: bool,
    pub package_filter: PackageFilterState,
    pub build_job: Option<BuildJobHandle>,
    pub build_log: Vec<LogLine>,
    pub build_progress: u8,
    pub build_step: String,
    pub build_detail: String,
    pub build_running: bool,
    pub build_validation: Vec<(String, bool, String)>,
    pub last_record: Option<BuildRecord>,
    pub history: Vec<BuildRecord>,
    pub toast: Option<(String, f64)>,
}

impl LunaIsoApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let settings = AppSettings::load();
        let store = ProfileStore::default_store();
        let profiles = store.list();
        let (tx, rx) = mpsc::channel();
        let mut profile = Profile::default();
        profile.schema_version = SCHEMA_VERSION;
        profile.build.verify_signatures = true;
        profile.build.dry_run = settings.default_dry_run;
        let history = load_history();
        spawn_detection(tx.clone(), PathBuf::from("/"));

        Self {
            tx,
            rx,
            settings,
            page: Page::System,
            profile,
            profile_name: "default".into(),
            profile_store: store,
            profiles,
            profile_name_input: "default".into(),
            profile_format_yaml: false,
            import_path: String::new(),
            export_path: String::new(),
            system: None,
            catalog: None,
            detection_state: LoadState::Loading,
            selected_packages: BTreeSet::new(),
            selection_initialized: false,
            package_filter: PackageFilterState::default(),
            build_job: None,
            build_log: Vec::new(),
            build_progress: 0,
            build_step: String::new(),
            build_detail: String::new(),
            build_running: false,
            build_validation: Vec::new(),
            last_record: None,
            history,
            toast: None,
        }
    }

    pub fn toast(&mut self, message: impl Into<String>, ctx: Option<&egui::Context>) {
        self.toast = Some((message.into(), egui_now() + 4.0));
        if let Some(ctx) = ctx {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    pub fn toast_active(&self) -> Option<&str> {
        if let Some((message, until)) = &self.toast {
            if *until > egui_now() {
                return Some(message.as_str());
            }
        }
        None
    }

    pub fn current_profile_issues(&self) -> Vec<crate::profiles::ProfileIssue> {
        self.profile.validate()
    }

    pub fn installed_package_names(&self) -> BTreeSet<String> {
        self.catalog
            .as_ref()
            .map(|c| {
                c.records
                    .iter()
                    .filter(|r| r.installed)
                    .map(|r| r.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn estimated_package_bytes(&self) -> u64 {
        let Some(catalog) = &self.catalog else {
            return 0;
        };
        catalog
            .records
            .iter()
            .filter(|r| self.selected_packages.contains(&r.name))
            .map(|r| r.size_bytes)
            .sum()
    }

    pub fn estimated_iso_bytes(&self) -> u64 {
        self.estimated_package_bytes() * 55 / 100 + 128 * 1024 * 1024
    }

    pub fn selected_count(&self) -> usize {
        self.selected_packages.len()
    }

    pub fn sync_profile(&mut self) {
        self.profile.schema_version = SCHEMA_VERSION;
        self.profile.packages.selected = self.selected_packages.iter().cloned().collect();
        let installed = self.installed_package_names();
        let excluded: Vec<String> = installed
            .iter()
            .filter(|name| !self.selected_packages.contains(*name))
            .filter(|name| {
                self.catalog
                    .as_ref()
                    .and_then(|c| c.find(name))
                    .map(|a| !a.critical)
                    .unwrap_or(true)
            })
            .cloned()
            .collect();
        self.profile.packages.excluded = excluded;
    }

    pub fn request_toggle_package(
        &mut self,
        name: &str,
        checked: bool,
        ctx: Option<&egui::Context>,
    ) {
        if let Some(catalog) = &self.catalog {
            if let Some(analyzed) = catalog.find(name) {
                if analyzed.critical && !checked {
                    let reason = analyzed
                        .critical_reason
                        .clone()
                        .unwrap_or_else(|| "pakiet krytyczny systemu".into());
                    self.toast(
                        format!("Nie można odznaczyć {}: {}", analyzed.record.name, reason),
                        ctx,
                    );
                    return;
                }
            }
        }
        if checked {
            self.selected_packages.insert(name.to_owned());
            self.package_filter.pending_removal = None;
        } else {
            let impact = self
                .catalog
                .as_ref()
                .map(|c| removal_impact(&c.records, &self.selected_packages, name));
            match impact {
                Some(impact) if !impact.dependents.is_empty() => {
                    self.package_filter.pending_removal = Some(impact);
                }
                _ => {
                    self.selected_packages.remove(name);
                }
            }
        }
    }

    pub fn confirm_removal(&mut self) {
        if let Some(impact) = self.package_filter.pending_removal.take() {
            self.selected_packages.remove(&impact.package);
        }
    }

    pub fn cancel_removal(&mut self) {
        self.package_filter.pending_removal = None;
    }

    pub fn reset_default_selection(&mut self, ctx: Option<&egui::Context>) {
        self.selected_packages = self.installed_package_names();
        if let Some(catalog) = &self.catalog {
            for analyzed in &catalog.analyzed {
                if analyzed.critical {
                    self.selected_packages.insert(analyzed.record.name.clone());
                }
            }
        }
        self.profile.packages.excluded.clear();
        self.toast("Przywrócono domyślny wybór pakietów", ctx);
    }

    pub fn start_build(&mut self, ctx: &egui::Context) {
        if self.build_running {
            return;
        }
        self.sync_profile();
        self.build_log.clear();
        self.build_validation.clear();
        self.build_progress = 0;
        self.build_step = "Przygotowanie".into();
        self.build_detail = String::new();
        self.last_record = None;
        let plan = BuildPlanFile {
            profile: self.profile.clone(),
            dry_run: self.profile.build.dry_run,
        };
        match spawn_build(plan) {
            Ok(handle) => {
                self.build_job = Some(handle);
                self.build_running = true;
                self.toast(
                    if self.profile.build.dry_run {
                        "Uruchomiono dry-run budowy"
                    } else {
                        "Uruchomiono budowę (pkexec)"
                    },
                    Some(ctx),
                );
            }
            Err(error) => {
                self.toast(format!("Nie można uruchomić budowy: {error}"), Some(ctx));
            }
        }
    }

    pub fn cancel_build(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.build_job {
            job.cancel.cancel();
            self.toast("Wysłano żądanie anulowania budowy", Some(ctx));
        }
    }

    pub fn redetect(&mut self, ctx: &egui::Context) {
        self.detection_state = LoadState::Loading;
        spawn_detection(self.tx.clone(), PathBuf::from("/"));
        self.toast("Ponowne wykrywanie systemu...", Some(ctx));
        ctx.request_repaint();
    }

    pub fn save_settings(&mut self, ctx: &egui::Context) {
        match self.settings.save() {
            Ok(()) => self.toast("Zapisano ustawienia", Some(ctx)),
            Err(error) => self.toast(format!("Błąd zapisu ustawień: {error}"), Some(ctx)),
        }
    }

    pub fn refresh_profiles(&mut self) {
        self.profiles = self.profile_store.list();
    }

    pub fn new_profile(&mut self, ctx: &egui::Context) {
        let mut profile = if let Some(facts) = &self.system {
            Profile::for_system(facts)
        } else {
            Profile::default()
        };
        profile.build.dry_run = self.settings.default_dry_run;
        self.profile = profile;
        self.selected_packages = self.installed_package_names();
        if let Some(catalog) = &self.catalog {
            for a in &catalog.analyzed {
                if a.critical {
                    self.selected_packages.insert(a.record.name.clone());
                }
            }
        }
        self.selection_initialized = true;
        self.profile_name = "default".into();
        self.profile_name_input = "default".into();
        self.package_filter = PackageFilterState::default();
        self.toast("Utworzono nowy profil", Some(ctx));
    }

    pub fn save_profile_named(&mut self, name: &str, yaml: bool, ctx: &egui::Context) {
        self.sync_profile();
        match self.profile_store.save_named(name, &self.profile, yaml) {
            Ok(path) => {
                self.profile_name = name.to_owned();
                self.refresh_profiles();
                self.settings.profile_yaml = yaml;
                let _ = self.settings.save();
                self.toast(format!("Zapisano profil: {}", path.display()), Some(ctx));
            }
            Err(error) => self.toast(format!("Błąd zapisu profilu: {error}"), Some(ctx)),
        }
    }

    pub fn load_profile_entry(&mut self, path: &Path, ctx: &egui::Context) {
        match load_profile(path) {
            Ok(profile) => {
                self.profile = profile;
                self.selected_packages = self.profile.packages.selected.iter().cloned().collect();
                if self.selected_packages.is_empty() {
                    self.selected_packages = self.installed_package_names();
                }
                if let Some(catalog) = &self.catalog {
                    for a in &catalog.analyzed {
                        if a.critical {
                            self.selected_packages.insert(a.record.name.clone());
                        }
                    }
                }
                self.selection_initialized = true;
                self.profile_name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "profile".into());
                self.profile_name_input = self.profile_name.clone();
                self.package_filter = PackageFilterState::default();
                self.toast(format!("Wczytano profil {}", self.profile_name), Some(ctx));
            }
            Err(error) => self.toast(format!("Błąd odczytu profilu: {error}"), Some(ctx)),
        }
    }

    pub fn export_profile_to(&mut self, destination: &str, ctx: &egui::Context) {
        self.sync_profile();
        let path = Path::new(destination.trim());
        if path.as_os_str().is_empty() {
            self.toast("Podaj ścieżkę eksportu", Some(ctx));
            return;
        }
        match crate::profiles::save_profile(path, &self.profile) {
            Ok(()) => self.toast(
                format!("Wyeksportowano profil do {}", path.display()),
                Some(ctx),
            ),
            Err(error) => self.toast(format!("Błąd eksportu: {error}"), Some(ctx)),
        }
    }

    pub fn import_profile_from(
        &mut self,
        source: &str,
        name: &str,
        yaml: bool,
        ctx: &egui::Context,
    ) {
        let path = Path::new(source.trim());
        if path.as_os_str().is_empty() {
            self.toast("Podaj ścieżkę importu", Some(ctx));
            return;
        }
        match self.profile_store.import(path, name, yaml) {
            Ok(saved) => {
                self.refresh_profiles();
                self.toast(
                    format!("Zaimportowano profil: {}", saved.display()),
                    Some(ctx),
                );
            }
            Err(error) => self.toast(format!("Błąd importu: {error}"), Some(ctx)),
        }
    }

    pub fn duplicate_current_profile(&mut self, new_name: &str, yaml: bool, ctx: &egui::Context) {
        self.sync_profile();
        match self.profile_store.save_named(new_name, &self.profile, yaml) {
            Ok(saved) => {
                self.refresh_profiles();
                self.toast(
                    format!("Zapisano kopię profilu: {}", saved.display()),
                    Some(ctx),
                );
            }
            Err(error) => self.toast(format!("Błąd duplikowania: {error}"), Some(ctx)),
        }
    }

    pub fn delete_profile_named(&mut self, name: &str, ctx: &egui::Context) {
        match self.profile_store.delete(name) {
            Ok(()) => {
                self.refresh_profiles();
                self.toast(format!("Usunięto profil {name}"), Some(&ctx.clone()));
            }
            Err(error) => self.toast(format!("Błąd usuwania profilu: {error}"), Some(ctx)),
        }
    }

    pub fn handle_app_events(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            events.push(event);
        }
        for event in events {
            match event {
                AppEvent::Detected(result) => self.on_detected(result, ctx),
            }
        }
    }

    fn on_detected(&mut self, result: Result<DetectionBundle, String>, ctx: &egui::Context) {
        match result {
            Ok(bundle) => {
                let first = !self.selection_initialized;
                let installed = bundle
                    .catalog
                    .records
                    .iter()
                    .filter(|r| r.installed)
                    .map(|r| r.name.clone())
                    .collect::<BTreeSet<_>>();
                if first {
                    if self.profile.packages.selected.is_empty() {
                        let mut profile = Profile::for_system(&bundle.facts);
                        profile.build.dry_run = self.settings.default_dry_run;
                        profile.build.verify_signatures = true;
                        self.profile = profile;
                    }
                    self.selected_packages = installed.clone();
                    for analyzed in &bundle.catalog.analyzed {
                        if analyzed.critical {
                            self.selected_packages.insert(analyzed.record.name.clone());
                        }
                    }
                    self.selection_initialized = true;
                } else {
                    for analyzed in &bundle.catalog.analyzed {
                        if analyzed.critical && analyzed.record.installed {
                            self.selected_packages.insert(analyzed.record.name.clone());
                        }
                    }
                }
                self.system = Some(bundle.facts);
                self.catalog = Some(bundle.catalog);
                self.detection_state = LoadState::Ready;
                self.toast("Wykryto system i załadowano katalog pakietów", Some(ctx));
            }
            Err(error) => {
                self.detection_state = LoadState::Failed(error.clone());
                self.toast(
                    format!("Wykrywanie systemu nie powiodło się: {error}"),
                    Some(ctx),
                );
            }
        }
    }

    pub fn handle_build_events(&mut self, ctx: &egui::Context) {
        let events = match &self.build_job {
            Some(job) => job.drain(),
            None => return,
        };
        let mut terminal = false;
        for event in events {
            match event {
                BuildEvent::Step { title, detail } => {
                    self.build_step = title.clone();
                    self.build_detail = detail.clone();
                    self.build_log.push(LogLine::new(
                        LogLevel::Info,
                        format!("== {title}: {detail} =="),
                    ));
                }
                BuildEvent::Progress { percent, message } => {
                    self.build_progress = percent;
                    if !message.is_empty() {
                        self.build_log.push(LogLine::new(LogLevel::Debug, message));
                    }
                }
                BuildEvent::Log(line) => {
                    self.build_log.push(line);
                    if self.build_log.len() > 4000 {
                        let drain = self.build_log.len() - 4000;
                        self.build_log.drain(0..drain);
                    }
                }
                BuildEvent::Validation(checks) => {
                    self.build_validation.extend(checks);
                }
                BuildEvent::Completed(record) => {
                    terminal = true;
                    self.build_running = false;
                    self.build_progress = 100;
                    let _ = append_history(&record);
                    self.history = load_history();
                    self.toast(
                        if record.dry_run {
                            "Dry-run zakończony pomyślnie".to_owned()
                        } else {
                            format!(
                                "ISO gotowe: {}",
                                record.output_path.clone().unwrap_or_default()
                            )
                        },
                        Some(ctx),
                    );
                    self.last_record = Some(record);
                }
                BuildEvent::Failed(message) => {
                    terminal = true;
                    self.build_running = false;
                    self.build_log
                        .push(LogLine::new(LogLevel::Error, message.clone()));
                    let mut record = BuildRecord::new(
                        self.profile.identity.name.clone(),
                        format!("{:?}", self.profile.base.mode),
                        self.profile.build.dry_run,
                    );
                    record.message = message.clone();
                    let _ = append_history(&record);
                    self.history = load_history();
                    self.last_record = Some(record);
                    self.toast(format!("Budowa nie powiodła się: {message}"), Some(ctx));
                }
                BuildEvent::Cancelled => {
                    terminal = true;
                    self.build_running = false;
                    self.build_log.push(LogLine::new(
                        LogLevel::Warn,
                        "Budowa została przerwana przez użytkownika",
                    ));
                    self.toast("Budowa anulowana", Some(ctx));
                }
            }
        }
        if terminal {
            self.build_job = None;
        }
    }
}

impl eframe::App for LunaIsoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_app_events(ctx);
        self.handle_build_events(ctx);
        crate::ui::show(self, ctx);
        if self.build_running || self.detection_state.is_loading() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if let Some((_, until)) = &self.toast {
            if *until > egui_now() {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }
    }
}

fn egui_now() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn spawn_detection(tx: Sender<AppEvent>, root: PathBuf) {
    thread::spawn(move || {
        let result = (|| -> Result<DetectionBundle, String> {
            let facts = system::detect_system(&root).map_err(|e| e.to_string())?;
            let preferred = facts
                .package_manager
                .as_ref()
                .map(|p| p.backend_id.as_str());
            let backend =
                packages::select_backend(&root, preferred, false).map_err(|e| e.to_string())?;
            let catalog = packages::load_catalog(backend.as_ref()).map_err(|e| e.to_string())?;
            Ok(DetectionBundle { facts, catalog })
        })();
        let _ = tx.send(AppEvent::Detected(result));
    });
}
