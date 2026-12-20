//! Stan i akcje aplikacji Luna Welcome.
//!
//! Powitanie nie wykonuje operacji systemowych poza uruchomieniem wybranej
//! aplikacji przeglądarki/dokumentacji. Pierwsze kroki są **weryfikowane** na
//! podstawie realnego stanu systemu (patrz [`crate::steps`]).

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use libluna_core::Point;
use libluna_i18n::LunaI18n;
use libluna_widgets::{CheckButton, FocusModel, IconName, ScrollArea};

use crate::live::LiveEnvironment;
use crate::news::{self, NewsSource, Notes};
use crate::os_info::{self, SystemInfo};
use crate::settings::WelcomeSettings;
use crate::steps::{self, Capabilities, StepState};

/// Strona w panelu bocznym.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    FirstSteps,
    Updates,
    Apps,
    Customize,
    Help,
    About,
}

impl Page {
    pub const ALL: [Page; 7] = [
        Page::Home,
        Page::FirstSteps,
        Page::Updates,
        Page::Apps,
        Page::Customize,
        Page::Help,
        Page::About,
    ];

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Home => "Home page",
            Self::FirstSteps => "First steps",
            Self::Updates => "Updates",
            Self::Apps => "Apps and capabilities",
            Self::Customize => "Customize system",
            Self::Help => "Help and documentation",
            Self::About => "About Luna",
        }
    }

    pub fn title(self, app: &App) -> String {
        app.tr(self.title_key())
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Home => IconName::Home,
            Self::FirstSteps => IconName::Star,
            Self::Updates => IconName::Refresh,
            Self::Apps => IconName::Grid,
            Self::Customize => IconName::Sliders,
            Self::Help => IconName::Info,
            Self::About => IconName::Moon,
        }
    }
}

/// Akcja dostępna z poziomu powitania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Store,
    StoreUpdates,
    Settings,
    SettingsPage(&'static str),
    Files,
    Editor,
    Terminal,
    Media,
    Clock,
    Calculator,
    Docs,
    Support,
    Community,
    Develop,
    Diagnostics,
    OpenPage(Page),
    RefreshSteps,
    RefreshNews,
    SetNewsSource(NewsSource),
    ToggleAutostart,
    Close,
}

impl Action {
    pub fn label(self, app: &App) -> String {
        match self {
            Self::Install => {
                let system = libluna_services::os::name();
                app.tr_args("Install {system}", &[("system", &system)])
            }
            Self::Store => app.tr("Open the Store"),
            Self::StoreUpdates => app.tr("Open Updates"),
            Self::Settings => app.tr("Open Settings"),
            Self::SettingsPage(_) => app.tr("Open Settings"),
            Self::Files => app.tr("Files"),
            Self::Editor => app.tr("Editor"),
            Self::Terminal => app.tr("Terminal"),
            Self::Media => app.tr("Media"),
            Self::Clock => app.tr("Time"),
            Self::Calculator => app.tr("Calculator"),
            Self::Docs => app.tr("Read the documentation"),
            Self::Support => app.tr("Support the project"),
            Self::Community => app.tr("Join the community"),
            Self::Develop => app.tr("Develop Luna"),
            Self::Diagnostics => app.tr("Review in Settings"),
            Self::OpenPage(page) => page.title(app),
            Self::RefreshSteps => app.tr("Check again"),
            Self::RefreshNews => app.tr("Refresh news"),
            Self::SetNewsSource(source) => match source {
                NewsSource::Auto => app.tr("Automatic source"),
                NewsSource::File => app.tr("Local file"),
                NewsSource::Network => app.tr("Network"),
            },
            Self::ToggleAutostart => app.tr("Don't show again at login"),
            Self::Close => app.tr("Close"),
        }
    }
}

/// Żądania okna, wykonane po zakończeniu klatki.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pending {
    pub close: bool,
    pub minimize: bool,
    pub maximize: bool,
    pub begin_move: bool,
}

/// Stan aplikacji.
pub struct App {
    /// Instancja tłumaczeń należąca do aplikacji (nie do biblioteki).
    i18n: Rc<RefCell<LunaI18n>>,
    pub live: LiveEnvironment,
    pub notes: Notes,
    pub system: SystemInfo,
    pub version: String,
    pub page: Page,
    pub scroll: ScrollArea,
    /// Fokus klawiatury (`Tab`) — akcje ekranu, na końcu checkbox w stopce.
    pub focus: FocusModel,
    pub pointer: Option<Point>,
    /// Indeks akcji pod kursorem w bieżącym układzie (`Layout::actions`).
    pub hover: Option<usize>,
    pub hover_page: Option<Page>,
    pub pending: Pending,
    pub error: Option<String>,
    /// Checkbox „Nie uruchamiaj ponownie po zalogowaniu” (strona O Lunie).
    pub dont_show_again: CheckButton,
    pub dont_show_again_hovered: bool,
    /// Dokąd prowadzi „Dokumentacja” (os-info → domyślny adres Luny).
    pub docs: String,
    pub support_url: String,
    pub community_url: String,
    pub develop_url: String,
    pub settings: WelcomeSettings,
    pub steps: StepState,
    pub capabilities: Capabilities,
    error_until: Option<Instant>,
    started: Instant,
}

impl App {
    pub fn new() -> Self {
        Self::new_with_i18n(Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    /// Aplikacja z instancją i18n przekazaną przez aplikację.
    pub fn new_with_i18n(i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let settings = WelcomeSettings::load();
        let live = LiveEnvironment::detect();
        let source = std::env::var("LUNA_WELCOME_NEWS_SOURCE")
            .ok()
            .and_then(|value| NewsSource::from_name(&value))
            .unwrap_or(settings.news_source);
        let language = i18n.borrow().language_code().to_owned();
        let notes = news::load_with(source, &language);
        let system = os_info::system_info();
        let version = if system.short_version().is_empty() {
            news::system_version(&notes)
        } else {
            system.short_version()
        };
        Self::with_settings_and_i18n(live, notes, version, settings, i18n)
    }

    /// Wariant bez czytania konfiguracji użytkownika (podgląd/testy).
    pub fn with_environment(live: LiveEnvironment, notes: Notes, version: String) -> Self {
        Self::with_settings(live, notes, version, WelcomeSettings::default())
    }

    /// Wariant headless z jawną instancją i18n (podglądy, testy).
    pub fn with_environment_and_i18n(
        live: LiveEnvironment,
        notes: Notes,
        version: String,
        i18n: Rc<RefCell<LunaI18n>>,
    ) -> Self {
        Self::with_settings_and_i18n(live, notes, version, WelcomeSettings::default(), i18n)
    }

    pub fn with_settings(
        live: LiveEnvironment,
        notes: Notes,
        version: String,
        settings: WelcomeSettings,
    ) -> Self {
        Self::with_settings_and_i18n(
            live,
            notes,
            version,
            settings,
            Rc::new(RefCell::new(crate::i18n::new("en"))),
        )
    }

    pub fn with_settings_and_i18n(
        live: LiveEnvironment,
        notes: Notes,
        version: String,
        settings: WelcomeSettings,
        i18n: Rc<RefCell<LunaI18n>>,
    ) -> Self {
        let dont_show_label = i18n.borrow().tr("Don't show again at login").to_owned();
        let mut dont_show_again = CheckButton::new(dont_show_label);
        dont_show_again.set_checked(!settings.autostart);
        let docs = os_info::documentation_target();
        let support_url = os_info::support_url().unwrap_or_else(|| docs.clone());
        let community_url = os_info::community_url().unwrap_or_else(|| docs.clone());
        let develop_url = os_info::develop_url().unwrap_or_else(|| docs.clone());
        let system = os_info::system_info();
        let steps_state = steps::verify(settings.explored);
        let capabilities = steps::detect_capabilities();
        Self {
            i18n,
            live,
            notes,
            system,
            version,
            page: Page::Home,
            scroll: ScrollArea::new(),
            focus: FocusModel::new(),
            pointer: None,
            hover: None,
            hover_page: None,
            pending: Pending::default(),
            error: None,
            dont_show_again,
            dont_show_again_hovered: false,
            docs,
            support_url,
            community_url,
            develop_url,
            settings,
            steps: steps_state,
            capabilities,
            error_until: None,
            started: Instant::now(),
        }
    }

    /// Tłumaczy klucz w instancji i18n tej aplikacji.
    pub fn tr(&self, key: &str) -> String {
        self.i18n.borrow().tr(key).to_owned()
    }

    /// Tłumaczy klucz z podstawieniem `{argumentów}`.
    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.i18n.borrow().tr_args(key, args)
    }

    /// Kod języka wybranego w instancji aplikacji.
    pub fn language_code(&self) -> String {
        self.i18n.borrow().language_code().to_owned()
    }

    /// Przełącza stronę panelu bocznego.
    pub fn go_to_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.scroll = ScrollArea::new();
        self.focus.clear();
        self.hover = None;
        if page == Page::Apps && !self.settings.explored {
            self.settings.explored = true;
            self.settings.autostart = !self.dont_show_again.checked();
            let _ = self.settings.save();
            self.steps.explore_done = true;
        }
    }

    /// Ponownie sprawdza pierwsze kroki i możliwości środowiska.
    pub fn refresh_steps(&mut self) {
        self.steps = steps::verify(self.settings.explored);
        self.capabilities = steps::detect_capabilities();
    }

    /// Przełącza checkbox „nie uruchamiaj ponownie” (klik w stronie O Lunie).
    pub fn toggle_dont_show_again(&mut self) {
        let checked = !self.dont_show_again.checked();
        self.dont_show_again.set_checked(checked);
    }

    /// Zapisuje wybór z checkboxa do `welcome.conf` (czyta go `luna-session`).
    pub fn persist_settings(&mut self) {
        self.settings.autostart = !self.dont_show_again.checked();
        if let Err(error) = self.settings.save() {
            eprintln!("luna-welcome: nie udało się zapisać ustawień: {error}");
        }
    }

    /// Akcja sugerowana (Enter / największy przycisk).
    pub fn primary_action(&self) -> Option<Action> {
        self.live.live.then_some(Action::Install)
    }

    /// Wykonuje akcję; błąd trafia do paska komunikatu, nie zamyka aplikacji.
    pub fn launch(&mut self, action: Action) {
        match action {
            Action::Close => {
                self.pending.close = true;
                return;
            }
            Action::OpenPage(page) => {
                self.go_to_page(page);
                return;
            }
            Action::ToggleAutostart => {
                self.toggle_dont_show_again();
                return;
            }
            Action::RefreshSteps => {
                self.refresh_steps();
                return;
            }
            Action::RefreshNews => {
                let source = std::env::var("LUNA_WELCOME_NEWS_SOURCE")
                    .ok()
                    .and_then(|value| NewsSource::from_name(&value))
                    .unwrap_or(self.settings.news_source);
                let language = self.language_code();
                self.notes = news::load_with(source, &language);
                self.refresh_steps();
                return;
            }
            Action::SetNewsSource(source) => {
                self.settings.news_source = source;
                let _ = self.settings.save();
                let language = self.language_code();
                self.notes = news::load_with(source, &language);
                return;
            }
            _ => {}
        }

        let result = match action {
            Action::Install => self.spawn(
                std::env::var_os("LUNA_INSTALLER")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
                    .as_deref()
                    .unwrap_or_else(|| std::path::Path::new("luna-installer")),
            ),
            Action::Store => self.spawn(std::path::Path::new("luna-store")),
            Action::StoreUpdates => {
                self.spawn_with(std::path::Path::new("luna-store"), &["--updates"])
            }
            Action::Settings => self.spawn(std::path::Path::new("luna-settings")),
            Action::SettingsPage(slug) => {
                self.spawn_with(std::path::Path::new("luna-settings"), &["--page", slug])
            }
            Action::Files => self.spawn(std::path::Path::new("luna-files")),
            Action::Editor => self.spawn(std::path::Path::new("luna-editor")),
            Action::Terminal => self.spawn(std::path::Path::new("luna-terminal")),
            Action::Media => self.spawn(std::path::Path::new("luna-media")),
            Action::Clock => self.spawn(std::path::Path::new("luna-clock")),
            Action::Calculator => self.spawn(std::path::Path::new("luna-calculator")),
            Action::Docs => self.open_uri(&self.docs),
            Action::Support => self.open_uri(&self.support_url),
            Action::Community => self.open_uri(&self.community_url),
            Action::Develop => self.open_uri(&self.develop_url),
            Action::Diagnostics => {
                self.spawn_with(std::path::Path::new("luna-settings"), &["--page", "system"])
            }
            Action::OpenPage(_)
            | Action::RefreshSteps
            | Action::RefreshNews
            | Action::SetNewsSource(_)
            | Action::ToggleAutostart
            | Action::Close => Ok(()),
        };
        if let Err(error) = result {
            self.show_error(error);
        }
    }

    pub fn show_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
        self.error_until = Some(Instant::now() + Duration::from_secs(12));
    }

    fn spawn(&self, program: &std::path::Path) -> Result<(), String> {
        self.spawn_with(program, &[])
    }

    fn spawn_with(&self, program: &std::path::Path, args: &[&str]) -> Result<(), String> {
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.spawn().map(|_| ()).map_err(|err| {
            self.tr_args(
                "Could not start {program}: {error}",
                &[
                    ("program", &program.display().to_string()),
                    ("error", &err.to_string()),
                ],
            )
        })
    }

    fn open_uri(&self, uri: &str) -> Result<(), String> {
        Command::new("xdg-open")
            .arg(uri)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|err| {
                self.tr_args(
                    "Could not open {uri}: {error}",
                    &[("uri", uri), ("error", &err.to_string())],
                )
            })
    }

    /// Aktualizuje licznik czasu (wygaszanie komunikatu błędu).
    pub fn tick(&mut self, dt: f64) {
        let _ = dt;
        if self
            .error_until
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.error = None;
            self.error_until = None;
        }
    }

    pub fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn needs_frames(&self) -> bool {
        self.error.is_some()
    }

    /// Zapisuje żądania okna do [`crate::ui`] — aplikacja wywołuje to raz na klatkę.
    pub fn apply_pending(&mut self, frame: &mut libluna_platform::Frame<'_>) {
        if self.pending.close {
            // Wybór „nie uruchamiaj ponownie” obowiązuje od następnego logowania.
            self.persist_settings();
            frame.close();
        }
        if self.pending.minimize {
            frame.minimize();
        }
        if self.pending.maximize {
            frame.toggle_maximize();
        }
        if self.pending.begin_move {
            frame.begin_move();
        }
        self.pending = Pending::default();
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(live: bool) -> App {
        let notes = Notes::parse("## 0.0.8 — 2026-11-05\n- Nowość\n");
        App::with_environment(
            LiveEnvironment {
                live,
                medium: None,
                reason: String::new(),
            },
            notes,
            "0.0.8".to_owned(),
        )
    }

    #[test]
    fn live_image_offers_installer_as_primary_action() {
        assert_eq!(app(true).primary_action(), Some(Action::Install));
    }

    #[test]
    fn installed_system_has_no_installer_action() {
        assert_eq!(app(false).primary_action(), None);
    }

    #[test]
    fn close_sets_window_request() {
        let mut app = app(true);
        app.launch(Action::Close);
        assert!(app.pending.close);
    }

    #[test]
    fn settings_disable_autostart_checks_the_box() {
        let notes = Notes::parse("## 0.0.8 — 2026-11-05\n- Nowość\n");
        let app = App::with_settings(
            LiveEnvironment {
                live: false,
                medium: None,
                reason: String::new(),
            },
            notes,
            "0.0.8".to_owned(),
            WelcomeSettings {
                autostart: false,
                ..WelcomeSettings::default()
            },
        );
        assert!(app.dont_show_again.checked());
    }

    #[test]
    fn autostart_enabled_leaves_the_box_unchecked() {
        assert!(!app(false).dont_show_again.checked());
    }

    #[test]
    fn visiting_apps_page_marks_explore_step_done() {
        let mut app = app(false);
        app.settings.explored = false;
        app.refresh_steps();
        assert!(!app.steps.explore_done);
        app.page = Page::Home;
        app.go_to_page(Page::Apps);
        assert!(app.settings.explored);
        assert!(app.steps.explore_done);
    }
}
