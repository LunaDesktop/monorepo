//! Stan kreatora ISO: kroki, formularze, pakiety, repozytoria i zadanie budowy.

use std::collections::BTreeSet;

use libluna_core::{Event, Size, Theme};
use libluna_render::TextEngine;
use libluna_widgets::{Entry, WindowControl};

use crate::backend::{self, AuthState, Job, JobEvent};
use crate::model::{critical_reason, Field, IsoPlan, Issue, Repository};
use crate::system::{format_size, CatalogPackage, SystemFacts};

/// Kroki kreatora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Base,
    Identity,
    Repositories,
    Packages,
    Style,
    Build,
    Summary,
    Progress,
    Done,
}

impl Step {
    pub const ALL: [Step; 9] = [
        Step::Base,
        Step::Identity,
        Step::Repositories,
        Step::Packages,
        Step::Style,
        Step::Build,
        Step::Summary,
        Step::Progress,
        Step::Done,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|step| *step == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Step::Base)
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Step::Base => "Base system",
            Step::Identity => "Identity",
            Step::Repositories => "Repositories",
            Step::Packages => "Packages",
            Step::Style => "Style",
            Step::Build => "Build ISO",
            Step::Summary => "Summary",
            Step::Progress => "Progress",
            Step::Done => "Done",
        }
    }

    pub fn is_form(self) -> bool {
        matches!(
            self,
            Step::Base
                | Step::Identity
                | Step::Repositories
                | Step::Packages
                | Step::Style
                | Step::Build
                | Step::Summary
        )
    }
}

/// Pola tekstowe widoczne w danym kroku.
pub fn field_order(step: Step) -> &'static [Field] {
    match step {
        Step::Identity => &[
            Field::Name,
            Field::Id,
            Field::Version,
            Field::VersionId,
            Field::PrettyName,
            Field::Homepage,
            Field::Logo,
            Field::Hostname,
            Field::Locale,
            Field::Timezone,
            Field::KeyboardLayout,
            Field::KeyboardVariant,
            Field::KeyboardModel,
            Field::LiveUser,
            Field::LiveFullName,
        ],
        Step::Style => &[Field::Wallpaper, Field::LogoPath, Field::Accent],
        Step::Build => &[Field::Output, Field::VolumeLabel, Field::WorkDir],
        _ => &[],
    }
}

/// Etykieta pola (msgid tłumaczenia).
pub fn field_label(field: Field) -> &'static str {
    match field {
        Field::Name => "Distribution name",
        Field::Id => "ID",
        Field::Version => "Version",
        Field::VersionId => "VERSION_ID",
        Field::PrettyName => "Pretty name",
        Field::Homepage => "Homepage",
        Field::Logo => "Logo name",
        Field::Hostname => "Hostname",
        Field::Locale => "Locale",
        Field::Timezone => "Timezone",
        Field::KeyboardLayout => "Keyboard layout",
        Field::KeyboardVariant => "Keyboard variant",
        Field::KeyboardModel => "Keyboard model",
        Field::LiveUser => "Live user",
        Field::LiveFullName => "Live user full name",
        Field::RepoUrl => "Repository URL",
        Field::RepoName => "Repository name",
        Field::ThemeId => "Theme",
        Field::Wallpaper => "Wallpaper",
        Field::LogoPath => "Logo file",
        Field::Accent => "Accent",
        Field::Output => "Output ISO",
        Field::VolumeLabel => "Volume label",
        Field::WorkDir => "Work directory",
    }
}

/// Formularz dodawania repozytorium.
pub struct RepoDraft {
    pub url: Entry,
    pub name: Entry,
}

impl Default for RepoDraft {
    fn default() -> Self {
        Self {
            url: Entry::new("https://repo.example.org/stable").clearable(true),
            name: Entry::new("My repository").clearable(true),
        }
    }
}

/// Stan aplikacji.
pub struct App {
    pub step: Step,
    pub plan: IsoPlan,
    pub facts: SystemFacts,
    pub fields: Vec<(Field, Entry)>,
    pub focus: Option<Field>,
    pub repo_draft: RepoDraft,
    pub package_search: Entry,
    pub catalog: Vec<CatalogPackage>,
    pub filtered: Vec<usize>,
    /// Wszystkie pakiety zainstalowane w systemie (posortowane nazwy).
    pub system_list: Vec<String>,
    /// Indeksy do `system_list` po filtrze wyszukiwania.
    pub system_filtered: Vec<usize>,
    pub selected: BTreeSet<String>,
    pub excluded: BTreeSet<String>,
    pub issues: Vec<Issue>,
    pub status: Option<String>,
    pub scroll: f64,
    pub search_focused: bool,
    pub job: Option<Job>,
    pub log: Vec<String>,
    pub progress: u8,
    pub current_step: String,
    pub result: Option<Result<String, String>>,
    pub last_error: Option<String>,
    pub pending_close: bool,
    pub pending_minimize: bool,
    pub pending_maximize: bool,
    pub pending_move: bool,
    pub controls_hover: Option<WindowControl>,
    pub auth: Option<backend::Authorization>,
    pub auth_state: AuthState,
    pub needs_frames: bool,
}

impl App {
    pub fn new() -> Self {
        let facts = SystemFacts::detect();
        let plan = facts.default_plan();
        Self::with_facts(facts, plan)
    }

    /// Buduje stan z gotowych faktów (testy/render).
    pub fn with_facts(facts: SystemFacts, plan: IsoPlan) -> Self {
        let mut fields = Vec::new();
        for step in Step::ALL {
            for field in field_order(step) {
                let mut entry = Entry::new(field_label(*field)).clearable(true);
                entry.set_text(field_value(&plan, *field));
                fields.push((*field, entry));
            }
        }
        let catalog = facts.catalog.clone();
        let system_list: Vec<String> = facts.installed.keys().cloned().collect();
        let selected: BTreeSet<String> = plan.packages.iter().cloned().collect();
        let excluded: BTreeSet<String> = plan.exclude_packages.iter().cloned().collect();
        let mut app = Self {
            step: Step::Base,
            plan,
            facts,
            fields,
            focus: None,
            repo_draft: RepoDraft::default(),
            package_search: Entry::new("Search packages…")
                .leading(libluna_widgets::EntryIcon::Search)
                .clearable(true),
            catalog,
            filtered: Vec::new(),
            system_list,
            system_filtered: Vec::new(),
            selected,
            excluded,
            issues: Vec::new(),
            status: None,
            scroll: 0.0,
            search_focused: false,
            job: None,
            log: Vec::new(),
            progress: 0,
            current_step: String::new(),
            result: None,
            last_error: None,
            pending_close: false,
            pending_minimize: false,
            pending_maximize: false,
            pending_move: false,
            controls_hover: None,
            auth: None,
            auth_state: AuthState::Idle,
            needs_frames: false,
        };
        app.refresh_issues();
        app.refresh_filtered();
        app
    }

    pub fn entry(&self, field: Field) -> &Entry {
        self.fields
            .iter()
            .find(|(candidate, _)| *candidate == field)
            .map(|(_, entry)| entry)
            .expect("field entry exists")
    }

    pub fn entry_mut(&mut self, field: Field) -> &mut Entry {
        self.fields
            .iter_mut()
            .find(|(candidate, _)| *candidate == field)
            .map(|(_, entry)| entry)
            .expect("field entry exists")
    }

    pub fn focused_entry_mut(&mut self) -> Option<&mut Entry> {
        match self.focus? {
            Field::RepoUrl => Some(&mut self.repo_draft.url),
            Field::RepoName => Some(&mut self.repo_draft.name),
            focus => self
                .fields
                .iter_mut()
                .find(|(candidate, _)| *candidate == focus)
                .map(|(_, entry)| entry),
        }
    }

    /// Przepisuje pola formularza do planu.
    pub fn sync_from_entries(&mut self) {
        let values: Vec<(Field, String)> = self
            .fields
            .iter()
            .map(|(field, entry)| (*field, entry.text().to_owned()))
            .collect();
        for (field, value) in values {
            set_field_value(&mut self.plan, field, value);
        }
        self.selected = self.plan.packages.iter().cloned().collect();
        self.excluded = self.plan.exclude_packages.iter().cloned().collect();
        self.refresh_issues();
    }

    pub fn refresh_issues(&mut self) {
        self.issues = self.plan.validate();
    }

    pub fn blocking_issues(&self) -> Vec<&Issue> {
        self.issues.iter().filter(|issue| issue.blocking).collect()
    }

    pub fn warnings(&self) -> Vec<&Issue> {
        self.issues.iter().filter(|issue| !issue.blocking).collect()
    }

    pub fn can_advance(&self) -> bool {
        match self.step {
            Step::Base => self.facts.required_ok(),
            Step::Identity => self
                .issues
                .iter()
                .all(|issue| !issue.blocking || !identity_field(issue.field)),
            Step::Repositories => {
                !self.plan.repositories.is_empty()
                    && self.plan.repositories.iter().all(|repo| {
                        crate::model::valid_repo_url(&repo.url) && !repo.id.trim().is_empty()
                    })
            }
            Step::Packages => true,
            Step::Style => self.issues.iter().all(|issue| {
                !issue.blocking
                    || !matches!(
                        issue.field,
                        Some(Field::Wallpaper) | Some(Field::LogoPath) | Some(Field::Accent)
                    )
            }),
            Step::Build => self.blocking_issues().is_empty(),
            Step::Summary => self.auth_state.is_granted() && self.blocking_issues().is_empty(),
            Step::Progress => false,
            Step::Done => false,
        }
    }

    pub fn next(&mut self) {
        self.sync_from_entries();
        if !self.can_advance() {
            self.status = Some(if self.step == Step::Base {
                let missing = self.facts.required_missing();
                if missing.is_empty() {
                    crate::translations::t("Blocking problems")
                } else {
                    let names: Vec<&str> = missing.iter().map(|tool| tool.label.as_str()).collect();
                    format!(
                        "{}: {}",
                        crate::translations::t("Missing"),
                        names.join(", ")
                    )
                }
            } else {
                self.blocking_issues()
                    .first()
                    .map(|issue| crate::translations::t(&issue.message))
                    .unwrap_or_else(|| crate::translations::t("Blocking problems"))
            });
            return;
        }
        match self.step {
            Step::Summary => self.start_build(),
            Step::Progress | Step::Done => {}
            _ => {
                self.step = Step::from_index(self.step.index() + 1);
                self.focus = None;
                self.search_focused = false;
                self.scroll = 0.0;
                self.status = None;
            }
        }
    }

    pub fn back(&mut self) {
        match self.step {
            Step::Base | Step::Progress => {}
            Step::Done => self.step = Step::Summary,
            _ => {
                self.step = Step::from_index(self.step.index().saturating_sub(1));
                self.focus = None;
                self.search_focused = false;
                self.scroll = 0.0;
                self.status = None;
            }
        }
    }

    pub fn primary_label(&self) -> &'static str {
        match self.step {
            Step::Summary => "Create ISO",
            Step::Done | Step::Progress => "Close",
            _ => "Next",
        }
    }

    pub fn secondary_label(&self) -> &'static str {
        match self.step {
            Step::Base => "Cancel",
            Step::Done | Step::Progress => "Close",
            _ => "Back",
        }
    }

    pub fn primary(&mut self) {
        match self.step {
            Step::Summary => self.start_build(),
            Step::Done | Step::Progress => self.pending_close = true,
            _ => self.next(),
        }
    }

    pub fn secondary(&mut self) {
        match self.step {
            Step::Base => self.pending_close = true,
            Step::Progress | Step::Done => self.pending_close = true,
            _ => self.back(),
        }
    }

    pub fn start_build(&mut self) {
        self.sync_from_entries();
        if !self.plan.is_valid() {
            self.status = self
                .blocking_issues()
                .first()
                .map(|issue| crate::translations::t(&issue.message));
            return;
        }
        if !self.auth_state.is_granted() {
            match &self.auth_state {
                AuthState::Pending => {
                    self.status = Some(crate::translations::t("Waiting for administrator rights…"));
                }
                AuthState::Denied(error) => {
                    self.status = Some(error.clone());
                }
                _ => {
                    self.request_admin();
                    self.status = Some(crate::translations::t("Waiting for administrator rights…"));
                }
            }
            return;
        }
        let result = match self.auth.take() {
            Some(auth) => auth.start(&self.plan),
            None => backend::start(&self.plan),
        };
        match result {
            Ok(job) => {
                self.job = Some(job);
                self.step = Step::Progress;
                self.progress = 0;
                self.scroll = 0.0;
                self.log.clear();
                self.result = None;
                self.last_error = None;
                self.status = None;
                self.current_step = crate::translations::t("The ISO is being built…");
                self.needs_frames = true;
            }
            Err(error) => {
                self.status = Some(error);
                self.auth_state = AuthState::Idle;
            }
        }
    }

    /// Pyta o hasło administratora przy starcie kreatora.
    pub fn request_admin(&mut self) {
        if matches!(self.auth_state, AuthState::Granted | AuthState::Pending) {
            return;
        }
        match backend::spawn_authorization() {
            Ok(auth) => {
                self.auth = Some(auth);
                self.auth_state = AuthState::Pending;
                self.needs_frames = true;
            }
            Err(error) => self.auth_state = AuthState::Denied(error),
        }
    }

    fn poll_auth(&mut self) {
        let events = self
            .auth
            .as_ref()
            .map(|auth| auth.drain())
            .unwrap_or_default();
        let mut granted = false;
        let mut denied = None;
        for event in events {
            match event {
                JobEvent::AuthOk => granted = true,
                JobEvent::AuthFailed(message) => denied = Some(message),
                _ => {}
            }
        }
        if granted {
            self.auth_state = AuthState::Granted;
            // Nie ma potrzeby rysować 12 razy na sekundę, gdy backend tylko czeka.
            self.needs_frames = false;
        }
        if let Some(message) = denied {
            self.auth = None;
            self.auth_state = AuthState::Denied(message);
            self.needs_frames = false;
        }
    }

    pub fn poll_job(&mut self) {
        self.poll_auth();
        let Some(job) = self.job.take() else {
            return;
        };
        let mut finished = None;
        for event in job.drain() {
            match event {
                JobEvent::Step(text) => {
                    self.current_step = text.clone();
                    self.push_log(format!("→ {text}"));
                }
                JobEvent::Progress(value) => self.progress = value,
                JobEvent::Output(path) => {
                    self.result = Some(Ok(path.clone()));
                    self.push_log(format!("ISO: {path}"));
                }
                JobEvent::Line(line) => {
                    if let Some(message) = line.trim().strip_prefix("ERROR:") {
                        self.last_error = Some(message.trim().to_owned());
                    }
                    self.push_log(line);
                }
                JobEvent::Finished(result) => finished = Some(result),
                JobEvent::AuthOk | JobEvent::AuthFailed(_) => {}
            }
        }
        if let Some(result) = finished {
            self.needs_frames = false;
            self.progress = 100;
            self.step = Step::Done;
            self.scroll = 0.0;
            match result {
                Ok(path) => {
                    self.result = Some(Ok(path.display().to_string()));
                    self.status = Some(crate::translations::t("ISO created"));
                }
                Err(error) => {
                    let message = self.last_error.take().unwrap_or(error);
                    self.status = Some(message.clone());
                    self.result = Some(Err(message));
                }
            }
        } else {
            self.job = Some(job);
            self.needs_frames = true;
        }
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 5000 {
            let drain = self.log.len() - 5000;
            self.log.drain(0..drain);
        }
    }

    pub fn tick(&mut self, _dt: f64) {}

    pub fn needs_frames(&self) -> bool {
        self.needs_frames
    }

    pub fn apply_pending(&mut self, frame: &mut libluna_platform::Frame) {
        if self.pending_move {
            self.pending_move = false;
            frame.begin_move();
        }
        if self.pending_close {
            if let Some(job) = &self.job {
                if let Some(pid) = job.pid {
                    unsafe {
                        libc::kill(pid as libc::pid_t, libc::SIGTERM);
                    }
                }
            }
            self.pending_close = false;
            frame.close();
        }
        if self.pending_minimize {
            self.pending_minimize = false;
            frame.minimize();
        }
        if self.pending_maximize {
            self.pending_maximize = false;
            frame.toggle_maximize();
        }
    }

    pub fn handle_events(
        &mut self,
        events: &[Event],
        size: Size,
        theme: &Theme,
        text: &TextEngine,
    ) {
        crate::ui::handle_events(self, events, size, theme, text);
    }

    // --- Pakiety ---

    pub fn refresh_filtered(&mut self) {
        let query = self.package_search.text().trim().to_ascii_lowercase();
        self.filtered = self
            .catalog
            .iter()
            .enumerate()
            .filter(|(_, pkg)| !pkg.from_system && !pkg.is_installed() && pkg.matches(&query))
            .map(|(index, _)| index)
            .collect();
        self.system_filtered = self
            .system_list
            .iter()
            .enumerate()
            .filter(|(_, name)| {
                if query.is_empty() {
                    return true;
                }
                if name.to_ascii_lowercase().contains(&query) {
                    return true;
                }
                self.facts
                    .installed
                    .get(*name)
                    .map(|package| package.description.to_ascii_lowercase().contains(&query))
                    .unwrap_or(false)
            })
            .map(|(index, _)| index)
            .collect();
    }

    pub fn toggle_package(&mut self, catalog_index: usize) {
        let Some(pkg) = self.catalog.get(catalog_index) else {
            return;
        };
        let name = pkg.name.clone();
        let selected = self.selected.contains(&name);
        if selected {
            self.selected.remove(&name);
        } else {
            self.selected.insert(name.clone());
        }
        self.plan.set_selected(&name, !selected);
        self.refresh_issues();
    }

    /// Wyklucza/wyklucza pakiet z systemu bazowego. Pakiety krytyczne są zablokowane.
    pub fn toggle_system_package(&mut self, system_index: usize) {
        let Some(name) = self.system_list.get(system_index).cloned() else {
            return;
        };
        if let Some(reason) = critical_reason(&name) {
            self.status = Some(format!("{}: {}", name, crate::translations::t(reason)));
            return;
        }
        let excluded = self.excluded.contains(&name);
        if excluded {
            self.excluded.remove(&name);
        } else {
            self.excluded.insert(name.clone());
        }
        self.plan.set_excluded(&name, !excluded);
        self.refresh_issues();
    }

    pub fn system_summary(&self) -> String {
        let excluded = self.excluded.len();
        format!(
            "{}: {} · {}: {}",
            crate::translations::t("System packages"),
            self.system_list.len(),
            crate::translations::t("excluded"),
            excluded
        )
    }

    pub fn excluded_size(&self) -> u64 {
        self.excluded
            .iter()
            .filter_map(|name| self.facts.installed.get(name))
            .map(|package| package.size_bytes)
            .sum()
    }

    pub fn desktop_label(&self) -> &'static str {
        crate::model::desktop_label(&self.plan.desktop_environment)
    }

    pub fn source_desktop_name(&self) -> &str {
        &self.facts.desktop.name
    }

    pub fn set_desktop(&mut self, id: &str) {
        self.plan.set_desktop(id);
        self.selected = self.plan.packages.iter().cloned().collect();
        self.refresh_issues();
    }

    pub fn selected_packages(&self) -> Vec<&CatalogPackage> {
        self.selected
            .iter()
            .filter_map(|name| self.catalog.iter().find(|pkg| &pkg.name == name))
            .collect()
    }

    /// Rozmiar pakietu z katalogu albo z bazy systemu (0, gdy nieznany).
    pub fn package_size(&self, name: &str) -> u64 {
        self.catalog
            .iter()
            .find(|pkg| pkg.name == name)
            .map(|pkg| pkg.size_bytes)
            .or_else(|| self.facts.installed.get(name).map(|pkg| pkg.size_bytes))
            .unwrap_or(0)
    }

    pub fn selected_size(&self) -> u64 {
        self.plan
            .packages
            .iter()
            .map(|name| self.package_size(name))
            .sum()
    }

    pub fn selected_summary(&self) -> String {
        format!(
            "{}: {} ({})",
            crate::translations::t("Selected"),
            self.plan.packages.len(),
            format_size(self.selected_size())
        )
    }

    // --- Repozytoria ---

    pub fn add_repo(&mut self) {
        let url = self
            .repo_draft
            .url
            .text()
            .trim()
            .trim_end_matches('/')
            .to_owned();
        let name = self.repo_draft.name.text().trim().to_owned();
        if !crate::model::valid_repo_url(&url) {
            self.status = Some(crate::translations::t("Invalid repository URL."));
            return;
        }
        if self.plan.has_repo(&url) {
            self.status = Some(crate::translations::t("This repository already exists."));
            return;
        }
        let id = {
            let mut base = name
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>();
            while base.contains("--") {
                base = base.replace("--", "-");
            }
            base.trim_matches('-').to_owned()
        };
        let id = if id.is_empty() {
            format!("repo{}", self.plan.repositories.len() + 1)
        } else {
            id
        };
        let name = if name.is_empty() { url.clone() } else { name };
        self.plan.repositories.push(Repository {
            id,
            name,
            url,
            fingerprint: String::new(),
            builtin: false,
            include_in_system: true,
        });
        self.repo_draft.url.clear();
        self.repo_draft.name.clear();
        self.refresh_issues();
        self.status = Some(crate::translations::t("Repository added."));
    }

    pub fn remove_repo(&mut self, index: usize) {
        if self
            .plan
            .repositories
            .get(index)
            .is_some_and(|repo| repo.builtin)
        {
            self.status = Some(crate::translations::t(
                "Built-in repositories cannot be removed.",
            ));
            return;
        }
        if index < self.plan.repositories.len() {
            self.plan.repositories.remove(index);
            self.refresh_issues();
        }
    }

    // --- Styl ---

    pub fn cycle_theme(&mut self) {
        if self.facts.themes.is_empty() {
            return;
        }
        let current = self.plan.style.theme_id.clone();
        let position = self
            .facts
            .themes
            .iter()
            .position(|(id, _)| id == &current)
            .unwrap_or(usize::MAX);
        let next = if position == usize::MAX {
            0
        } else {
            (position + 1) % self.facts.themes.len()
        };
        self.plan.style.theme_id = self.facts.themes[next].0.clone();
    }

    pub fn theme_label(&self) -> String {
        let current = self.plan.style.theme_id.trim();
        if current.is_empty() {
            return crate::translations::t("Built in");
        }
        self.facts
            .themes
            .iter()
            .find(|(id, _)| id == current)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| current.to_owned())
    }

    pub fn detect_wallpaper(&mut self) {
        if !self.facts.current_wallpaper.is_empty() {
            self.plan.style.wallpaper = self.facts.current_wallpaper.clone();
            let wallpaper = self.plan.style.wallpaper.clone();
            self.entry_mut(Field::Wallpaper).set_text(wallpaper);
        }
    }

    pub fn detect_logo(&mut self) {
        let path = self.facts.logo_path();
        if !path.is_empty() {
            self.plan.style.logo_path = path.clone();
            self.entry_mut(Field::LogoPath).set_text(path);
        }
    }

    pub fn cycle_accent(&mut self) {
        let accents = [
            "blue", "teal", "green", "yellow", "orange", "red", "pink", "purple", "slate",
        ];
        let position = accents
            .iter()
            .position(|accent| *accent == self.plan.style.accent)
            .unwrap_or(accents.len() - 1);
        self.plan.style.accent = accents[(position + 1) % accents.len()].to_owned();
        let accent = self.plan.style.accent.clone();
        self.entry_mut(Field::Accent).set_text(accent);
    }

    pub fn next_compression(&mut self) {
        self.plan.build.next_compression();
    }

    // --- Fokus i klawiatura ---

    pub fn focus_next(&mut self) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let current = self
            .focus
            .and_then(|field| order.iter().position(|candidate| *candidate == field));
        let next = current.map(|index| (index + 1) % order.len()).unwrap_or(0);
        self.focus = Some(order[next]);
        self.search_focused = false;
    }

    pub fn focus_prev(&mut self) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let current = self
            .focus
            .and_then(|field| order.iter().position(|candidate| *candidate == field));
        let prev = match current {
            Some(0) | None => order.len() - 1,
            Some(index) => index - 1,
        };
        self.focus = Some(order[prev]);
        self.search_focused = false;
    }

    fn focus_order(&self) -> Vec<Field> {
        match self.step {
            Step::Repositories => vec![Field::RepoUrl, Field::RepoName],
            _ => field_order(self.step).to_vec(),
        }
    }
}

fn identity_field(field: Option<Field>) -> bool {
    matches!(
        field,
        Some(
            Field::Name
                | Field::Id
                | Field::Version
                | Field::VersionId
                | Field::PrettyName
                | Field::Homepage
                | Field::Logo
                | Field::Hostname
                | Field::Locale
                | Field::Timezone
                | Field::KeyboardLayout
                | Field::KeyboardVariant
                | Field::KeyboardModel
                | Field::LiveUser
                | Field::LiveFullName
        )
    )
}

fn field_value(plan: &IsoPlan, field: Field) -> String {
    match field {
        Field::Name => plan.identity.name.clone(),
        Field::Id => plan.identity.id.clone(),
        Field::Version => plan.identity.version.clone(),
        Field::VersionId => plan.identity.version_id.clone(),
        Field::PrettyName => plan.identity.pretty_name.clone(),
        Field::Homepage => plan.identity.homepage.clone(),
        Field::Logo => plan.identity.logo.clone(),
        Field::Hostname => plan.identity.hostname.clone(),
        Field::Locale => plan.identity.locale.clone(),
        Field::Timezone => plan.identity.timezone.clone(),
        Field::KeyboardLayout => plan.identity.keyboard_layout.clone(),
        Field::KeyboardVariant => plan.identity.keyboard_variant.clone(),
        Field::KeyboardModel => plan.identity.keyboard_model.clone(),
        Field::LiveUser => plan.identity.live_user.clone(),
        Field::LiveFullName => plan.identity.live_full_name.clone(),
        Field::Wallpaper => plan.style.wallpaper.clone(),
        Field::LogoPath => plan.style.logo_path.clone(),
        Field::Accent => plan.style.accent.clone(),
        Field::Output => plan.build.output.clone(),
        Field::VolumeLabel => plan.build.volume_label.clone(),
        Field::WorkDir => plan.build.work_dir.clone(),
        Field::RepoUrl | Field::RepoName | Field::ThemeId => String::new(),
    }
}

fn set_field_value(plan: &mut IsoPlan, field: Field, value: String) {
    match field {
        Field::Name => plan.identity.name = value,
        Field::Id => plan.identity.id = value,
        Field::Version => plan.identity.version = value,
        Field::VersionId => plan.identity.version_id = value,
        Field::PrettyName => plan.identity.pretty_name = value,
        Field::Homepage => plan.identity.homepage = value,
        Field::Logo => plan.identity.logo = value,
        Field::Hostname => plan.identity.hostname = value,
        Field::Locale => plan.identity.locale = value,
        Field::Timezone => plan.identity.timezone = value,
        Field::KeyboardLayout => plan.identity.keyboard_layout = value,
        Field::KeyboardVariant => plan.identity.keyboard_variant = value,
        Field::KeyboardModel => plan.identity.keyboard_model = value,
        Field::LiveUser => plan.identity.live_user = value,
        Field::LiveFullName => plan.identity.live_full_name = value,
        Field::Wallpaper => plan.style.wallpaper = value,
        Field::LogoPath => plan.style.logo_path = value,
        Field::Accent => plan.style.accent = value,
        Field::Output => plan.build.output = value,
        Field::VolumeLabel => plan.build.volume_label = value,
        Field::WorkDir => plan.build.work_dir = value,
        Field::RepoUrl | Field::RepoName | Field::ThemeId => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_facts(SystemFacts::empty(), IsoPlan::default())
    }

    #[test]
    fn summary_requires_administrator_rights() {
        let mut app = app();
        app.step = Step::Summary;
        app.auth_state = AuthState::Idle;
        assert!(!app.can_advance());
        app.auth_state = AuthState::Granted;
        assert!(app.can_advance());
    }

    #[test]
    fn fields_are_synced_into_the_plan() {
        let mut app = app();
        app.entry_mut(Field::Name).set_text("My Distro");
        app.entry_mut(Field::Id).set_text("mydistro");
        app.sync_from_entries();
        assert_eq!(app.plan.identity.name, "My Distro");
        assert_eq!(app.plan.identity.id, "mydistro");
    }

    #[test]
    fn excluding_system_packages_updates_plan() {
        fn installed(name: &str, size: u64) -> crate::system::InstalledPackage {
            crate::system::InstalledPackage {
                name: name.to_owned(),
                version: "1".to_owned(),
                description: String::new(),
                size_bytes: size,
            }
        }
        let mut facts = SystemFacts::empty();
        facts
            .installed
            .insert("bash".to_owned(), installed("bash", 100));
        facts
            .installed
            .insert("kernel".to_owned(), installed("kernel", 200));
        let mut app = App::with_facts(facts, IsoPlan::default());
        // `system_list` jest posortowana: bash, kernel.
        app.toggle_system_package(0);
        assert!(app.plan.is_excluded("bash"));
        assert_eq!(app.excluded_size(), 100);
        app.toggle_system_package(1);
        assert!(!app.plan.is_excluded("kernel"));
        assert!(app.status.is_some());
    }

    #[test]
    fn package_selection_updates_plan() {
        let mut app = app();
        app.catalog.push(CatalogPackage {
            name: "firefox".to_owned(),
            version: "1".to_owned(),
            description: "Browser".to_owned(),
            size_bytes: 10,
            depends: Vec::new(),
            provides: Vec::new(),
            installed_version: None,
            from_system: false,
        });
        app.refresh_filtered();
        app.toggle_package(0);
        assert!(app.plan.is_selected("firefox"));
        app.toggle_package(0);
        assert!(!app.plan.is_selected("firefox"));
    }

    #[test]
    fn repository_add_and_remove() {
        let mut app = app();
        app.repo_draft.url.set_text("https://example.org/repo");
        app.repo_draft.name.set_text("Example");
        app.add_repo();
        assert_eq!(app.plan.repositories.len(), 2);
        let index = app.plan.repositories.len() - 1;
        app.remove_repo(index);
        assert_eq!(app.plan.repositories.len(), 1);
        app.remove_repo(0);
        assert_eq!(app.plan.repositories.len(), 1, "built-in must stay");
    }

    #[test]
    fn theme_cycle_and_compression_cycle() {
        let mut app = app();
        app.facts.themes = vec![
            ("a".to_owned(), "A".to_owned()),
            ("b".to_owned(), "B".to_owned()),
        ];
        app.plan.style.theme_id = "a".to_owned();
        app.cycle_theme();
        assert_eq!(app.plan.style.theme_id, "b");
        app.next_compression();
        assert_eq!(app.plan.build.compression, "xz");
    }

    #[test]
    fn step_titles_and_field_order_are_stable() {
        assert_eq!(Step::from_index(2), Step::Repositories);
        assert_eq!(Step::Identity.title_key(), "Identity");
        assert!(field_order(Step::Build).contains(&Field::Output));
        assert!(field_order(Step::Base).is_empty());
    }

    #[test]
    fn focus_walks_form_fields() {
        let mut app = app();
        app.step = Step::Identity;
        app.focus_next();
        assert_eq!(app.focus, Some(Field::Name));
        app.focus_next();
        assert_eq!(app.focus, Some(Field::Id));
        app.focus_prev();
        assert_eq!(app.focus, Some(Field::Name));
    }
}
