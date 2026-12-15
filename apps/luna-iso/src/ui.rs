//! Rysowanie i obsługa wejścia kreatora Luna ISO.
//!
//! Jeden przebieg [`layout`] liczy prostokąty, bloki rysowania i obszary
//! klikalne. Dzięki temu rysowanie i trafienia korzystają z tych samych danych.

use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Event, KeyEvent, Point, PointerButton, Rect, Size, Theme, WindowEvent,
};
use libluna_render::{Scene, TextEngine};
use libluna_widgets::{
    Button, ButtonVariant, CheckButton, ControlsSide, Entry, HeaderBar, PaintCtx, TitleAlign,
    WindowControl,
};

use crate::app::{field_label, field_order, App, Step};
use crate::model::Field;
use crate::translations::t;

const PAD: f64 = 28.0;
const ROW_H: f64 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Dim,
    Ok,
    Bad,
    Warn,
    Accent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Primary,
    Secondary,
    Entry(Field),
    Search,
    Package(usize),
    SystemPackage(usize),
    Desktop(u8),
    Authorize,
    RepoInclude(usize),
    RepoRemove(usize),
    AddRepo,
    ThemeNext,
    DetectWallpaper,
    DetectLogo,
    AccentNext,
    Compression,
    ToggleLiveSudo,
    ToggleRunHooks,
    ToggleKeepWorkdir,
    ToggleUnsigned,
    ToggleKeepUsers,
    CloneStyle,
    OpenFolder,
    Retry,
}

#[derive(Debug, Clone)]
pub enum Block {
    Heading(String, Rect),
    Text {
        text: String,
        rect: Rect,
        tone: Tone,
    },
    Entry {
        field: Field,
        rect: Rect,
    },
    Search {
        rect: Rect,
    },
    Button {
        hit: Hit,
        label: String,
        rect: Rect,
        variant: ButtonVariant,
        enabled: bool,
    },
    Check {
        hit: Hit,
        label: String,
        checked: bool,
        rect: Rect,
    },
    Package {
        index: usize,
        name: String,
        meta: String,
        selected: bool,
        installed: bool,
        rect: Rect,
    },
    SystemPackage {
        index: usize,
        name: String,
        meta: String,
        excluded: bool,
        critical: Option<String>,
        rect: Rect,
    },
    Repo {
        index: usize,
        name: String,
        url: String,
        builtin: bool,
        include: bool,
        row: Rect,
        include_rect: Rect,
        remove_rect: Rect,
    },
    Divider(Rect),
    Progress {
        value: u8,
        label: String,
        rect: Rect,
    },
    LogLine(String, Rect),
}

/// Geometria jednej klatki.
pub struct Layout {
    pub content: Rect,
    pub offset: f64,
    pub content_height: f64,
    pub blocks: Vec<Block>,
}

impl Layout {
    pub fn max_scroll(&self) -> f64 {
        (self.content_height - self.content.height()).max(0.0)
    }

    pub fn hit_at(&self, p: Point) -> Option<Hit> {
        for block in self.blocks.iter().rev() {
            let hit = match block {
                Block::Button {
                    hit, rect, enabled, ..
                } if *enabled && rect.contains(p) => Some(*hit),
                Block::Check { hit, rect, .. } if rect.contains(p) => Some(*hit),
                Block::Entry { field, rect } if rect.contains(p) => Some(Hit::Entry(*field)),
                Block::Search { rect } if rect.contains(p) => Some(Hit::Search),
                Block::Package { index, rect, .. } if rect.contains(p) => {
                    Some(Hit::Package(*index))
                }
                Block::SystemPackage { index, rect, .. } if rect.contains(p) => {
                    Some(Hit::SystemPackage(*index))
                }
                Block::Repo {
                    index,
                    row,
                    include_rect,
                    remove_rect,
                    builtin,
                    ..
                } => {
                    if !builtin && remove_rect.contains(p) {
                        Some(Hit::RepoRemove(*index))
                    } else if include_rect.contains(p) || row.contains(p) {
                        Some(Hit::RepoInclude(*index))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if hit.is_some() {
                return hit;
            }
        }
        None
    }
}

struct Builder<'a> {
    x: f64,
    y: f64,
    width: f64,
    top: f64,
    bottom: f64,
    blocks: Vec<Block>,
    theme: &'a Theme,
    text: &'a TextEngine,
    /// Test/scroll: buduj też bloki poza widocznym obszarem.
    include_hidden: bool,
}

impl<'a> Builder<'a> {
    fn new(content: Rect, offset: f64, theme: &'a Theme, text: &'a TextEngine) -> Self {
        Self {
            x: content.x(),
            y: content.y() - offset,
            width: content.width(),
            top: content.y(),
            bottom: content.bottom(),
            blocks: Vec::new(),
            theme,
            text,
            include_hidden: false,
        }
    }

    fn visible(&self, y: f64, height: f64) -> bool {
        self.include_hidden || (y + height >= self.top - 4.0 && y <= self.bottom + 4.0)
    }

    fn gap(&mut self, value: f64) {
        self.y += value;
    }

    fn text(&mut self, value: impl Into<String>, tone: Tone) {
        let height = self.theme.typography.body.line_height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Text {
                text: value.into(),
                rect,
                tone,
            });
        }
        self.y += height + self.theme.spacing.xs;
    }

    fn caption(&mut self, value: impl Into<String>, tone: Tone) {
        let height = self.theme.typography.caption.line_height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Text {
                text: value.into(),
                rect,
                tone,
            });
        }
        self.y += height + self.theme.spacing.xs;
    }

    fn heading(&mut self, value: impl Into<String>) {
        let height = self.theme.typography.heading.line_height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Heading(value.into(), rect));
        }
        self.y += height + self.theme.spacing.sm;
    }

    fn divider(&mut self) {
        let rect = Rect::from_xywh(self.x, self.y, self.width, 1.0);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Divider(rect));
        }
        self.y += self.theme.spacing.sm;
    }

    fn entry(&mut self, field: Field) {
        self.caption(t(field_label(field)), Tone::Dim);
        let height = self.theme.metrics.entry.height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Entry { field, rect });
        }
        self.y += height + self.theme.spacing.sm;
    }

    fn search(&mut self) {
        let height = self.theme.metrics.entry.height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Search { rect });
        }
        self.y += height + self.theme.spacing.sm;
    }

    fn button(
        &mut self,
        hit: Hit,
        label: impl Into<String>,
        width: f64,
        variant: ButtonVariant,
        enabled: bool,
    ) {
        let height = self.theme.metrics.button.height;
        let rect = Rect::from_xywh(self.x, self.y, width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Button {
                hit,
                label: label.into(),
                rect,
                variant,
                enabled,
            });
        }
        self.y += height + self.theme.spacing.sm;
    }

    fn button_width(&self, label: &str) -> f64 {
        Button::new(label).width(self.text, self.theme)
    }

    fn check(&mut self, hit: Hit, label: impl Into<String>, checked: bool) {
        let height =
            (self.theme.metrics.check.size + 8.0).max(self.theme.typography.body.line_height + 8.0);
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Check {
                hit,
                label: label.into(),
                checked,
                rect,
            });
        }
        self.y += height + self.theme.spacing.xs;
    }

    fn package(
        &mut self,
        index: usize,
        name: String,
        meta: String,
        selected: bool,
        installed: bool,
    ) {
        let rect = Rect::from_xywh(self.x, self.y, self.width, ROW_H - 2.0);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Package {
                index,
                name,
                meta,
                selected,
                installed,
                rect,
            });
        }
        self.y += ROW_H;
    }

    #[allow(clippy::too_many_arguments)]
    fn system_tile(
        &mut self,
        position: usize,
        index: usize,
        name: String,
        meta: String,
        excluded: bool,
        critical: Option<String>,
    ) {
        const TILE_H: f64 = 72.0;
        let gap = self.theme.spacing.sm;
        let width = ((self.width - gap) / 2.0).max(0.0);
        let column = position % 2;
        let rect = Rect::from_xywh(
            self.x + column as f64 * (width + gap),
            self.y,
            width,
            TILE_H,
        );
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::SystemPackage {
                index,
                name,
                meta,
                excluded,
                critical,
                rect,
            });
        }
        if column == 1 {
            self.y += TILE_H + self.theme.spacing.xs;
        }
    }

    fn finish_grid(&mut self, count: usize) {
        if count % 2 == 1 {
            self.y += 72.0 + self.theme.spacing.xs;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn repo(&mut self, index: usize, name: String, url: String, builtin: bool, include: bool) {
        let height = 88.0;
        let row = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(row.y(), row.height()) {
            let include_height = self.theme.typography.caption.line_height + 8.0;
            let include_rect = Rect::from_xywh(
                self.x + 10.0,
                row.bottom() - include_height - 6.0,
                260.0,
                include_height,
            );
            let remove_w = self.button_width(&t("Remove"));
            let remove_rect = Rect::from_xywh(
                row.right() - 10.0 - remove_w,
                row.y() + 10.0,
                remove_w,
                self.theme.metrics.button.height,
            );
            self.blocks.push(Block::Repo {
                index,
                name,
                url,
                builtin,
                include,
                row,
                include_rect,
                remove_rect,
            });
        }
        self.y += height + self.theme.spacing.sm;
    }

    fn progress(&mut self, value: u8, label: impl Into<String>) {
        let rect = Rect::from_xywh(self.x, self.y, self.width, 14.0);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::Progress {
                value,
                label: label.into(),
                rect,
            });
        }
        self.y += 14.0 + self.theme.spacing.md;
    }

    fn log_line(&mut self, text: impl Into<String>) {
        let height = self.theme.typography.caption.line_height;
        let rect = Rect::from_xywh(self.x, self.y, self.width, height);
        if self.visible(rect.y(), rect.height()) {
            self.blocks.push(Block::LogLine(text.into(), rect));
        }
        self.y += height;
    }

    fn finish(self) -> (Vec<Block>, f64) {
        let content_height = (self.y - self.top).max(0.0);
        (self.blocks, content_height)
    }
}

/// Pasek tytułu dla bieżącego kroku (tytuł + kontrolki okna).
fn header_bar(app: &App) -> HeaderBar {
    HeaderBar::new()
        .title(t(app.step.title_key()))
        .title_align(TitleAlign::Start)
        .controls(ControlsSide::Right)
}

fn header_rect(size: Size, theme: &Theme) -> Rect {
    Rect::from_xywh(0.0, 0.0, size.width, theme.metrics.headerbar.height)
}

/// Liczy układ dla bieżącego kroku i rozmiaru okna.
pub fn layout(app: &App, size: Size, theme: &Theme, text: &TextEngine) -> Layout {
    layout_with(app, size, theme, text, false)
}

/// Jak [`layout`], ale ze wszystkimi blokami (także poza ekranem). Używane do
/// przewinięcia do aktywnego pola po Tab.
fn layout_with(app: &App, size: Size, theme: &Theme, text: &TextEngine, all: bool) -> Layout {
    let area = Rect::from_xywh(0.0, 0.0, size.width, size.height);
    let header_h = header_rect(size, theme).height();
    let footer_h = theme.metrics.button.height + theme.spacing.md * 2.0;
    let content = Rect::from_xywh(
        PAD,
        header_h + theme.spacing.sm,
        (area.width() - PAD * 2.0).max(0.0),
        (area.height() - header_h - footer_h - theme.spacing.sm * 2.0).max(0.0),
    );
    let offset = app.scroll;
    let mut build = Builder::new(content, offset, theme, text);
    build.include_hidden = all;

    match app.step {
        Step::Base => base_layout(&mut build, app),
        Step::Identity => identity_layout(&mut build, app),
        Step::Repositories => repositories_layout(&mut build, app),
        Step::Packages => packages_layout(&mut build, app),
        Step::Style => style_layout(&mut build, app),
        Step::Build => build_layout(&mut build, app),
        Step::Summary => summary_layout(&mut build, app),
        Step::Progress => progress_layout(&mut build, app),
        Step::Done => done_layout(&mut build, app),
    }

    let (blocks, content_height) = build.finish();
    Layout {
        content,
        offset,
        content_height,
        blocks,
    }
}

fn auth_line(app: &App) -> (String, Tone) {
    match &app.auth_state {
        crate::backend::AuthState::Idle => (
            t("Administrator rights: not requested").to_owned(),
            Tone::Warn,
        ),
        crate::backend::AuthState::Pending => (
            t("Waiting for the administrator password…").to_owned(),
            Tone::Accent,
        ),
        crate::backend::AuthState::Granted => {
            (t("Administrator rights: granted").to_owned(), Tone::Ok)
        }
        crate::backend::AuthState::Denied(error) => (
            format!("{}: {error}", t("Administrator rights denied")),
            Tone::Bad,
        ),
    }
}

fn base_layout(build: &mut Builder, app: &App) {
    let (message, tone) = auth_line(app);
    build.text(message, tone);
    if !app.auth_state.is_granted() {
        let width = build.button_width(&t("Grant administrator rights"));
        build.button(
            Hit::Authorize,
            t("Grant administrator rights"),
            width.max(260.0),
            ButtonVariant::Suggested,
            true,
        );
    }
    build.divider();
    build.heading(t("Base system source"));
    build.text(app.facts.base_source.display().to_string(), Tone::Normal);
    if app.facts.live {
        build.caption(
            t("Live session detected — its root filesystem is used as the base."),
            Tone::Accent,
        );
    } else {
        build.caption(
            t("The ISO is assembled from the current system."),
            Tone::Dim,
        );
    }
    build.gap(build.theme.spacing.sm);
    build.text(
        format!(
            "{}: {}",
            t("Installed packages"),
            app.facts.installed_count()
        ),
        Tone::Normal,
    );
    build.text(
        format!(
            "{}: {}",
            t("Packages in the catalog"),
            app.facts.catalog_count()
        ),
        Tone::Normal,
    );
    build.divider();
    build.heading(t("Required tools"));
    for tool in &app.facts.tools {
        let mark = if tool.ok { "✓" } else { "✗" };
        let tone = if tool.ok {
            Tone::Ok
        } else if tool.required {
            Tone::Bad
        } else {
            Tone::Dim
        };
        build.caption(format!("{mark} {} — {}", tool.label, tool.detail), tone);
    }
    if !app.facts.required_ok() {
        build.gap(build.theme.spacing.sm);
        build.text(
            format!("{}: {}", t("Missing"), t("Required tools")),
            Tone::Bad,
        );
    }
    build.divider();
    build.heading(t("Required packages"));
    for name in [
        "kernel",
        "pagan-initramfs",
        "glibc",
        "systemd",
        "dbus",
        "bash",
        "coreutils",
        "pag",
    ] {
        let found = app.facts.installed.contains_key(name);
        let label = if found { t("present") } else { t("not found") };
        build.caption(
            format!("{} {name} — {label}", if found { "✓" } else { "—" }),
            if found { Tone::Ok } else { Tone::Dim },
        );
    }
}

fn identity_layout(build: &mut Builder, app: &App) {
    build.caption(
        t("Locale, timezone, keyboard and the live user were detected from this computer. You can change any of them."),
        Tone::Dim,
    );
    for field in field_order(Step::Identity) {
        build.entry(*field);
    }
    build.divider();
    build.check(
        Hit::ToggleLiveSudo,
        t("Passwordless sudo for the live user"),
        app.plan.identity.live_sudo,
    );
}

fn repositories_layout(build: &mut Builder, app: &App) {
    build.caption(
        "Repozytoria PAG (HTTPS). Domyślnie PaganOS; własne repo musi mieć zgodny format repo.json.",
        Tone::Dim,
    );
    build.caption(
        t("The package catalog comes from the local PAG cache; a new repository is fetched during the build."),
        Tone::Dim,
    );
    build.gap(build.theme.spacing.sm);
    for (index, repo) in app.plan.repositories.iter().enumerate() {
        build.repo(
            index,
            repo.name.clone(),
            repo.url.clone(),
            repo.builtin,
            repo.include_in_system,
        );
    }
    build.heading(t("Add repository"));
    build.entry(Field::RepoUrl);
    build.entry(Field::RepoName);
    let width = build.button_width(&t("Add"));
    build.button(
        Hit::AddRepo,
        t("Add"),
        width.max(140.0),
        ButtonVariant::Suggested,
        true,
    );
}

fn packages_layout(build: &mut Builder, app: &App) {
    build.search();
    build.caption(app.selected_summary(), Tone::Accent);
    build.caption(app.system_summary(), Tone::Dim);
    build.gap(build.theme.spacing.sm);

    build.heading(t("Packages from the current system"));
    build.caption(
        t("Uncheck packages you do not want in the image. Packages marked as required cannot be removed."),
        Tone::Dim,
    );
    let system_count = app.system_filtered.len();
    if system_count == 0 {
        build.text(t("No package matches the search."), Tone::Dim);
    } else {
        for (position, index) in app.system_filtered.iter().enumerate() {
            let Some(name) = app.system_list.get(*index) else {
                continue;
            };
            let (version, size) = app
                .facts
                .installed
                .get(name)
                .map(|pkg| (pkg.version.clone(), pkg.size_bytes))
                .unwrap_or_default();
            let meta = format!("{version} · {}", crate::system::format_size(size));
            let critical = crate::model::critical_reason(name)
                .map(|reason| crate::translations::t(reason).to_owned());
            build.system_tile(
                position,
                *index,
                name.clone(),
                meta,
                app.excluded.contains(name),
                critical,
            );
        }
        build.finish_grid(system_count);
    }

    build.divider();
    build.heading(t("Desktop environment"));
    build.caption(
        format!(
            "{}: {} · {}: {}",
            t("Detected on this computer"),
            app.source_desktop_name(),
            t("Selected for the image"),
            app.desktop_label()
        ),
        Tone::Dim,
    );
    for (index, option) in crate::model::DESKTOP_OPTIONS.iter().enumerate() {
        build.check(
            Hit::Desktop(index as u8),
            option.label,
            app.plan.desktop_environment == option.id,
        );
    }

    build.divider();
    build.heading(t("Additional packages from repositories"));
    build.caption(
        t("The search field filters both lists. Selected packages are downloaded during the build."),
        Tone::Dim,
    );
    if app.filtered.is_empty() {
        build.text(t("No package matches the search."), Tone::Dim);
        return;
    }
    for index in &app.filtered {
        let Some(pkg) = app.catalog.get(*index) else {
            continue;
        };
        let mut meta = format!("{} · {}", pkg.version, pkg.size_label());
        if !pkg.depends.is_empty() {
            meta.push_str(&format!(" · deps: {}", pkg.depends.len()));
        }
        build.package(
            *index,
            pkg.name.clone(),
            meta,
            app.selected.contains(&pkg.name),
            pkg.is_installed(),
        );
    }
}

fn style_layout(build: &mut Builder, app: &App) {
    build.caption(
        format!(
            "{}: {} · {}: {}",
            t("Detected desktop"),
            app.source_desktop_name(),
            t("Target"),
            app.desktop_label()
        ),
        Tone::Accent,
    );
    build.check(
        Hit::CloneStyle,
        t("Clone the current desktop style"),
        app.plan.style.clone_current,
    );
    if app.plan.style.clone_current {
        build.caption(
            format!(
                "{}: {}",
                t("Will clone configuration of"),
                app.source_desktop_name()
            ),
            Tone::Dim,
        );
    }
    build.gap(build.theme.spacing.sm);
    build.caption(
        format!("{}: {}", t("Theme"), app.theme_label()),
        Tone::Normal,
    );
    let width = build.button_width(&t("Next theme"));
    build.button(
        Hit::ThemeNext,
        t("Next theme"),
        width.max(150.0),
        ButtonVariant::Default,
        true,
    );
    build.entry(Field::Wallpaper);
    let width = build.button_width(&t("Detect"));
    build.button(
        Hit::DetectWallpaper,
        t("Detect"),
        width.max(120.0),
        ButtonVariant::Default,
        true,
    );
    build.entry(Field::LogoPath);
    let width = build.button_width(&t("Detect"));
    build.button(
        Hit::DetectLogo,
        t("Detect"),
        width.max(120.0),
        ButtonVariant::Default,
        true,
    );
    build.entry(Field::Accent);
    let width = build.button_width(&t("Change"));
    build.button(
        Hit::AccentNext,
        t("Change"),
        width.max(120.0),
        ButtonVariant::Default,
        true,
    );
}

fn build_layout(build: &mut Builder, app: &App) {
    build.entry(Field::Output);
    build.entry(Field::VolumeLabel);
    build.entry(Field::WorkDir);
    build.caption(
        format!(
            "{}: {}",
            t("Compression"),
            app.plan.build.compression_label()
        ),
        Tone::Normal,
    );
    let width = build.button_width(&t("Change"));
    build.button(
        Hit::Compression,
        t("Change"),
        width.max(120.0),
        ButtonVariant::Default,
        true,
    );
    build.divider();
    build.check(
        Hit::ToggleRunHooks,
        t("Run package hooks in the chroot (advanced)"),
        app.plan.build.run_hooks,
    );
    build.check(
        Hit::ToggleKeepWorkdir,
        t("Keep the work directory"),
        app.plan.build.keep_workdir,
    );
    build.check(
        Hit::ToggleUnsigned,
        t("Allow unsigned repositories (not recommended)"),
        app.plan.build.allow_unsigned_repos,
    );
    build.check(
        Hit::ToggleKeepUsers,
        t("Keep existing users and password hashes"),
        app.plan.build.keep_existing_users,
    );
    build.divider();
    build.caption(
        t("The next screen lists everything that will be downloaded, installed and removed."),
        Tone::Dim,
    );
}

fn summary_layout(build: &mut Builder, app: &App) {
    let (message, tone) = auth_line(app);
    build.text(message, tone);
    if !app.auth_state.is_granted() {
        let width = build.button_width(&t("Grant administrator rights"));
        build.button(
            Hit::Authorize,
            t("Grant administrator rights"),
            width.max(260.0),
            ButtonVariant::Suggested,
            true,
        );
    }
    build.divider();
    build.heading(t("Distribution"));
    build.text(
        format!("{}: {}", t("Distribution name"), app.plan.pretty_name()),
        Tone::Normal,
    );
    build.text(format!("ID: {}", app.plan.identity.id), Tone::Normal);
    build.text(
        format!("{}: {}", t("Hostname"), app.plan.identity.hostname),
        Tone::Normal,
    );
    build.text(
        format!("{}: {}", t("Live user"), app.plan.identity.live_user),
        Tone::Normal,
    );
    build.text(
        format!(
            "{}: {} · {}: {}",
            t("Locale"),
            app.plan.identity.locale,
            t("Timezone"),
            app.plan.identity.timezone
        ),
        Tone::Normal,
    );
    build.text(
        format!(
            "{}: {} ({})",
            t("Keyboard"),
            app.plan.identity.keyboard_layout,
            app.plan.identity.keyboard_model
        ),
        Tone::Normal,
    );

    build.divider();
    build.heading(t("Base and desktop"));
    build.text(
        format!("{}: {}", t("Base system"), app.plan.base_source),
        Tone::Normal,
    );
    build.text(
        format!(
            "{}: {} · {}: {}",
            t("Desktop environment"),
            app.desktop_label(),
            t("Detected"),
            app.source_desktop_name()
        ),
        Tone::Normal,
    );

    build.divider();
    build.heading(t("Will be installed"));
    let selected = app.plan.selected_packages();
    build.text(
        format!("{}: {}", t("Repositories"), app.plan.repositories.len()),
        Tone::Normal,
    );
    if selected.is_empty() {
        build.caption(t("No extra packages selected."), Tone::Dim);
    } else {
        build.caption(
            format!(
                "{} {} · {} {}",
                selected.len(),
                t("packages"),
                t("at least"),
                crate::system::format_size(app.selected_size())
            ),
            Tone::Accent,
        );
        for name in selected.iter().take(40) {
            build.caption(
                format!(
                    "• {} ({})",
                    name,
                    crate::system::format_size(app.package_size(name))
                ),
                Tone::Normal,
            );
        }
        if selected.len() > 40 {
            build.caption(
                format!("… +{} {}", selected.len() - 40, t("more")),
                Tone::Dim,
            );
        }
    }

    build.divider();
    build.heading(t("Will be removed from the base"));
    let excluded = app.plan.excluded_packages();
    if excluded.is_empty() {
        build.caption(t("Nothing — the whole base system is kept."), Tone::Dim);
    } else {
        build.caption(
            format!(
                "{} {} · {} {}",
                excluded.len(),
                t("packages"),
                t("frees about"),
                crate::system::format_size(app.excluded_size())
            ),
            Tone::Warn,
        );
        for name in excluded.iter().take(60) {
            build.caption(format!("• {name}"), Tone::Normal);
        }
        if excluded.len() > 60 {
            build.caption(
                format!("… +{} {}", excluded.len() - 60, t("more")),
                Tone::Dim,
            );
        }
    }

    build.divider();
    build.heading(t("Style"));
    build.text(
        format!(
            "{}: {} · {}",
            t("Clone current style"),
            if app.plan.style.clone_current {
                t("yes")
            } else {
                t("no")
            },
            app.source_desktop_name()
        ),
        Tone::Normal,
    );

    build.divider();
    build.heading(t("Output"));
    build.text(
        format!("{}: {}", t("Output ISO"), app.plan.build.output),
        Tone::Normal,
    );
    build.text(
        format!("{}: {}", t("Volume label"), app.plan.build.volume_label),
        Tone::Normal,
    );
    build.text(
        format!(
            "{}: {} · {}: {}",
            t("Compression"),
            app.plan.build.compression_label(),
            t("Work directory"),
            app.plan.build.work_dir
        ),
        Tone::Normal,
    );

    build.divider();
    let blocking = app.blocking_issues();
    let warnings = app.warnings();
    if blocking.is_empty() && warnings.is_empty() {
        build.text(t("Ready to build."), Tone::Ok);
    }
    if !blocking.is_empty() {
        build.heading(t("Blocking problems"));
        for issue in blocking {
            build.caption(format!("• {}", t(&issue.message)), Tone::Bad);
        }
    }
    if !warnings.is_empty() {
        build.heading(t("Warnings"));
        for issue in warnings {
            build.caption(format!("• {}", t(&issue.message)), Tone::Warn);
        }
    }
}

fn progress_layout(build: &mut Builder, app: &App) {
    build.progress(app.progress, t("The ISO is being built…"));
    if !app.current_step.is_empty() {
        build.text(app.current_step.clone(), Tone::Accent);
    }
    build.divider();
    build.heading(t("Log"));
    let line_h = build.theme.typography.caption.line_height;
    let available = (build.bottom - build.y).max(0.0);
    let visible = (available / line_h).floor().max(1.0) as usize;
    let skip = app.log.len().saturating_sub(visible);
    for line in app.log.iter().skip(skip) {
        build.log_line(line.clone());
    }
}

fn done_layout(build: &mut Builder, app: &App) {
    let success = matches!(app.result, Some(Ok(_)));
    build.heading(if success {
        t("ISO created")
    } else {
        t("ISO build failed")
    });
    match &app.result {
        Some(Ok(path)) => build.text(path.clone(), Tone::Ok),
        Some(Err(error)) => build.text(error.clone(), Tone::Bad),
        None => build.text(app.status.clone().unwrap_or_default(), Tone::Dim),
    }
    if success {
        build.caption(
            t("Write the ISO to a USB drive (for example with dd) and boot the computer from it. The live session starts the Luna installer."),
            Tone::Dim,
        );
        let width = build.button_width(&t("Open folder"));
        build.button(
            Hit::OpenFolder,
            t("Open folder"),
            width.max(150.0),
            ButtonVariant::Default,
            true,
        );
    } else {
        let width = build.button_width(&t("Retry"));
        build.button(
            Hit::Retry,
            t("Retry"),
            width.max(140.0),
            ButtonVariant::Suggested,
            true,
        );
    }
    build.divider();
    build.heading(t("Log"));
    let line_h = build.theme.typography.caption.line_height;
    let available = (build.bottom - build.y).max(0.0);
    let visible = (available / line_h).floor().max(1.0) as usize;
    let skip = app.log.len().saturating_sub(visible);
    for line in app.log.iter().skip(skip) {
        build.log_line(line.clone());
    }
}

/// Rysuje całą klatkę.
pub fn paint(app: &App, scene: &mut Scene, size: Size, theme: &Theme, text: &TextEngine) {
    scene.fill_rect(
        Rect::from_xywh(0.0, 0.0, size.width, size.height),
        theme.colors.window_bg,
    );

    let footer_h = theme.metrics.button.height + theme.spacing.md * 2.0;
    let header = header_rect(size, theme);
    let footer = Rect::from_xywh(0.0, size.height - footer_h, size.width, footer_h);
    scene.fill_rect(footer, theme.colors.headerbar_bg);
    scene.fill_rect(
        Rect::from_xywh(0.0, footer.y(), size.width, 1.0),
        theme.colors.border,
    );

    let layout = layout(app, size, theme, text);
    let mut ctx = PaintCtx::new(scene, theme, text);

    // Nagłówek: tytuł kroku, kontrolki okna i wskaźnik postępu.
    let bar = header_bar(app);
    bar.paint(&mut ctx, header, app.controls_hover);
    let content = bar.controls_layout(header, theme).content;
    let step_text = format!("{} / {}", app.step.index() + 1, Step::ALL.len());
    ctx.label_right(
        content.right(),
        header.center().y,
        &step_text,
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );

    // Treść (przycięta).
    ctx.scene.push_clip(layout.content);
    for block in &layout.blocks {
        paint_block(&mut ctx, app, block);
    }
    paint_scrollbar(&mut ctx, &layout);
    ctx.scene.pop_clip();

    // Stopka.
    let (secondary, primary) = footer_buttons(app, size, theme, text);
    if app.step != Step::Progress && app.step != Step::Done {
        let back = Button::new(t(app.secondary_label())).variant(ButtonVariant::Flat);
        back.paint(&mut ctx, secondary);
    }
    let enabled = match app.step {
        Step::Progress | Step::Done => true,
        _ => app.can_advance(),
    };
    Button::new(t(app.primary_label()))
        .variant(ButtonVariant::Suggested)
        .enabled(enabled)
        .paint(&mut ctx, primary);

    if let Some(status) = &app.status {
        ctx.label_left(
            PAD,
            footer.center().y,
            status,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
}

fn footer_buttons(app: &App, size: Size, theme: &Theme, text: &TextEngine) -> (Rect, Rect) {
    let footer_h = theme.metrics.button.height + theme.spacing.md * 2.0;
    let y = size.height - footer_h + theme.spacing.md;
    let primary_w = Button::new(t(app.primary_label())).width(text, theme);
    let primary = Rect::from_xywh(
        size.width - PAD - primary_w,
        y,
        primary_w,
        theme.metrics.button.height,
    );
    let secondary_w = Button::new(t(app.secondary_label())).width(text, theme);
    let secondary = Rect::from_xywh(
        primary.x() - theme.spacing.sm - secondary_w,
        y,
        secondary_w,
        theme.metrics.button.height,
    );
    (secondary, primary)
}

fn paint_block(ctx: &mut PaintCtx, app: &App, block: &Block) {
    let theme = *ctx.theme;
    match block {
        Block::Heading(value, rect) => {
            ctx.label_left(
                rect.x(),
                rect.center().y,
                value,
                theme.typography.heading.size,
                weight::BOLD,
                theme.colors.text,
            );
        }
        Block::Text { text, rect, tone } => {
            let (size, color) = match tone {
                Tone::Normal => (theme.typography.body.size, theme.colors.text),
                Tone::Dim => (theme.typography.caption.size, theme.colors.dim_text),
                Tone::Ok => (theme.typography.caption.size, theme.colors.success),
                Tone::Bad => (theme.typography.caption.size, theme.colors.error),
                Tone::Warn => (theme.typography.caption.size, theme.colors.warning),
                Tone::Accent => (theme.typography.caption.size, theme.colors.accent),
            };
            ctx.label_left(rect.x(), rect.center().y, text, size, weight::NORMAL, color);
        }
        Block::Entry { field, rect } => {
            let mut entry = match field {
                Field::RepoUrl => app.repo_draft.url.clone(),
                Field::RepoName => app.repo_draft.name.clone(),
                field => app.entry(*field).clone(),
            };
            entry.set_focused(app.focus == Some(*field));
            entry.paint(ctx, *rect);
        }
        Block::Search { rect } => {
            let mut entry = app.package_search.clone();
            entry.set_focused(app.search_focused);
            entry.paint(ctx, *rect);
        }
        Block::Button {
            label,
            rect,
            variant,
            enabled,
            ..
        } => {
            Button::new(label)
                .variant(*variant)
                .enabled(*enabled)
                .paint(ctx, *rect);
        }
        Block::Check {
            label,
            checked,
            rect,
            ..
        } => {
            let mut check = CheckButton::new(label);
            check.set_checked(*checked);
            check.paint(ctx, *rect);
        }
        Block::Package {
            name,
            meta,
            selected,
            installed,
            rect,
            ..
        } => {
            let bg = if *selected {
                theme.colors.accent.scale_alpha(0.18)
            } else {
                theme.colors.card_bg
            };
            ctx.scene.fill_rounded_rect(*rect, theme.radius.small, bg);
            let check_rect = Rect::from_xywh(rect.x() + 8.0, rect.y(), 30.0, rect.height());
            let mut check = CheckButton::new("");
            check.set_checked(*selected);
            check.paint(ctx, check_rect);
            let name_x = rect.x() + 42.0;
            ctx.label_left(
                name_x,
                rect.y() + rect.height() * 0.36,
                name,
                theme.typography.body.size,
                weight::MEDIUM,
                theme.colors.text,
            );
            ctx.label_left(
                name_x,
                rect.y() + rect.height() * 0.74,
                meta,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
            if *installed {
                ctx.label_right(
                    rect.right() - 10.0,
                    rect.y() + rect.height() * 0.36,
                    &t("installed"),
                    theme.typography.caption.size,
                    weight::NORMAL,
                    theme.colors.accent,
                );
            }
        }
        Block::SystemPackage {
            name,
            meta,
            excluded,
            critical,
            rect,
            ..
        } => {
            let bg = if critical.is_some() {
                theme.colors.warning.scale_alpha(0.12)
            } else if *excluded {
                theme.colors.card_bg.scale_alpha(0.55)
            } else {
                theme.colors.card_bg
            };
            ctx.scene.fill_rounded_rect(*rect, theme.radius.small, bg);
            let check_rect = Rect::from_xywh(rect.x() + 6.0, rect.center().y - 12.0, 26.0, 24.0);
            let mut check = CheckButton::new("");
            check.set_checked(!*excluded || critical.is_some());
            check.paint(ctx, check_rect);
            let text_x = rect.x() + 36.0;
            let name_color = if *excluded {
                theme.colors.dim_text
            } else {
                theme.colors.text
            };
            ctx.label_left(
                text_x,
                rect.y() + 18.0,
                name,
                theme.typography.body.size,
                weight::MEDIUM,
                name_color,
            );
            ctx.label_left(
                text_x,
                rect.y() + 40.0,
                meta,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
            if let Some(reason) = critical {
                ctx.label_left(
                    text_x,
                    rect.y() + 57.0,
                    &format!("{}: {reason}", t("required")),
                    theme.typography.caption.size,
                    weight::NORMAL,
                    theme.colors.warning,
                );
            }
        }
        Block::Repo {
            name,
            url,
            builtin,
            include,
            row,
            include_rect,
            remove_rect,
            ..
        } => {
            ctx.scene
                .fill_rounded_rect(*row, theme.radius.medium, theme.colors.card_bg);
            ctx.label_left(
                row.x() + 12.0,
                row.y() + 20.0,
                name,
                theme.typography.body.size,
                weight::MEDIUM,
                theme.colors.text,
            );
            ctx.label_left(
                row.x() + 12.0,
                row.y() + 40.0,
                url,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
            if *builtin {
                ctx.label_right(
                    row.right() - 12.0,
                    row.y() + 20.0,
                    &t("Built in"),
                    theme.typography.caption.size,
                    weight::NORMAL,
                    theme.colors.dim_text,
                );
            } else {
                Button::new(t("Remove"))
                    .variant(ButtonVariant::Flat)
                    .paint(ctx, *remove_rect);
            }
            let mut check = CheckButton::new(t("Use in the installed system"));
            check.set_checked(*include);
            check.paint(ctx, *include_rect);
        }
        Block::Divider(rect) => {
            ctx.scene.fill_rect(*rect, theme.colors.border);
        }
        Block::Progress { value, label, rect } => {
            ctx.scene.fill_rounded_rect(*rect, 7.0, theme.colors.shade);
            let fill_w = rect.width() * (*value as f64 / 100.0);
            if fill_w > 0.5 {
                ctx.scene.fill_rounded_rect(
                    Rect::from_xywh(rect.x(), rect.y(), fill_w, rect.height()),
                    7.0,
                    theme.colors.accent,
                );
            }
            ctx.label_right(
                rect.right(),
                rect.y() - theme.typography.caption.line_height,
                &format!("{value}% {label}"),
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
        Block::LogLine(text, rect) => {
            ctx.label_left(
                rect.x(),
                rect.center().y,
                text,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
    }
}

fn paint_scrollbar(ctx: &mut PaintCtx, layout: &Layout) {
    let max = layout.max_scroll();
    if max <= 1.0 {
        return;
    }
    let theme = *ctx.theme;
    let track = Rect::from_xywh(
        layout.content.right() - 6.0,
        layout.content.y(),
        4.0,
        layout.content.height(),
    );
    ctx.scene.fill_rounded_rect(track, 2.0, theme.colors.shade);
    let frac = (layout.content.height() / layout.content_height).clamp(0.0, 1.0);
    let thumb_h = (track.height() * frac).max(24.0);
    let t = (layout.offset / max).clamp(0.0, 1.0);
    let thumb = Rect::from_xywh(
        track.x(),
        track.y() + t * (track.height() - thumb_h),
        track.width(),
        thumb_h,
    );
    ctx.scene
        .fill_rounded_rect(thumb, 2.0, theme.colors.dim_text);
}

/// Obsługa zdarzeń wejścia.
pub fn handle_events(
    app: &mut App,
    events: &[Event],
    size: Size,
    theme: &Theme,
    text: &TextEngine,
) {
    let layout = layout(app, size, theme, text);
    let (secondary, primary) = footer_buttons(app, size, theme, text);
    let header = header_rect(size, theme);
    let bar = header_bar(app);
    let mut focus_changed = false;
    for event in events {
        match event {
            Event::PointerMotion { position, .. } => {
                app.controls_hover = bar.control_at(header, theme, *position);
            }
            Event::PointerLeave => {
                app.controls_hover = None;
            }
            Event::PointerButton(pointer)
                if pointer.button == PointerButton::Left
                    && pointer.state == ButtonState::Pressed =>
            {
                if let Some(control) = bar.control_at(header, theme, pointer.position) {
                    match control {
                        WindowControl::Minimize => app.pending_minimize = true,
                        WindowControl::Maximize => app.pending_maximize = true,
                        WindowControl::Close => app.pending_close = true,
                    }
                    continue;
                }
                if header.contains(pointer.position) {
                    app.pending_move = true;
                    continue;
                }
                let primary_enabled = match app.step {
                    Step::Progress | Step::Done => true,
                    _ => app.can_advance(),
                };
                if primary_enabled && primary.contains(pointer.position) {
                    app.primary();
                    continue;
                }
                if app.step != Step::Progress
                    && app.step != Step::Done
                    && secondary.contains(pointer.position)
                {
                    app.secondary();
                    continue;
                }
                if let Some(hit) = layout.hit_at(pointer.position) {
                    apply_hit(app, hit);
                    if let Some(rect) = block_rect(&layout, hit) {
                        let extend = pointer.modifiers.shift;
                        match hit {
                            Hit::Entry(_) => {
                                if let Some(entry) = app.focused_entry_mut() {
                                    entry.place_cursor(rect, theme, text, pointer.position, extend);
                                }
                            }
                            Hit::Search => {
                                app.package_search.place_cursor(
                                    rect,
                                    theme,
                                    text,
                                    pointer.position,
                                    extend,
                                );
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::Scroll(scroll) => {
                let max = layout.max_scroll();
                app.scroll = (app.scroll + scroll.dy).clamp(0.0, max);
            }
            Event::Key(key) if key.state == ButtonState::Pressed => {
                let before = app.focus;
                handle_key(app, key);
                if app.focus != before {
                    focus_changed = true;
                }
            }
            Event::Text(value) => handle_text(app, value),
            Event::Paste(value) => handle_text(app, &value),
            Event::Window(WindowEvent::CloseRequested) => app.pending_close = true,
            _ => {}
        }
    }
    let max = layout.max_scroll();
    app.scroll = app.scroll.clamp(0.0, max);
    if focus_changed {
        ensure_focus_visible(app, size, theme, text);
    }
}

/// Przewija treść tak, aby aktywne pole (po Tab) było widoczne.
fn ensure_focus_visible(app: &mut App, size: Size, theme: &Theme, text: &TextEngine) {
    let Some(field) = app.focus else {
        return;
    };
    let layout = layout_with(app, size, theme, text, true);
    let Some(rect) = layout.blocks.iter().find_map(|block| match block {
        Block::Entry {
            field: candidate,
            rect,
        } if *candidate == field => Some(*rect),
        _ => None,
    }) else {
        return;
    };
    let content = layout.content;
    if rect.y() < content.y() {
        app.scroll = (app.scroll - (content.y() - rect.y())).max(0.0);
    } else if rect.bottom() > content.bottom() {
        app.scroll += rect.bottom() - content.bottom();
    }
    app.scroll = app.scroll.clamp(0.0, layout.max_scroll());
}

fn apply_hit(app: &mut App, hit: Hit) {
    match hit {
        Hit::Primary => app.primary(),
        Hit::Secondary => app.secondary(),
        Hit::Entry(field) => {
            app.focus = Some(field);
            app.search_focused = false;
        }
        Hit::Search => {
            app.search_focused = true;
            app.focus = None;
        }
        Hit::Package(index) => app.toggle_package(index),
        Hit::SystemPackage(index) => app.toggle_system_package(index),
        Hit::Desktop(index) => {
            if let Some(option) = crate::model::DESKTOP_OPTIONS.get(index as usize) {
                app.set_desktop(option.id);
            }
        }
        Hit::Authorize => app.request_admin(),
        Hit::RepoInclude(index) => {
            if let Some(repo) = app.plan.repositories.get_mut(index) {
                repo.include_in_system = !repo.include_in_system;
            }
        }
        Hit::RepoRemove(index) => app.remove_repo(index),
        Hit::AddRepo => app.add_repo(),
        Hit::ThemeNext => app.cycle_theme(),
        Hit::DetectWallpaper => app.detect_wallpaper(),
        Hit::DetectLogo => app.detect_logo(),
        Hit::AccentNext => app.cycle_accent(),
        Hit::Compression => app.next_compression(),
        Hit::ToggleLiveSudo => app.plan.identity.live_sudo = !app.plan.identity.live_sudo,
        Hit::ToggleRunHooks => app.plan.build.run_hooks = !app.plan.build.run_hooks,
        Hit::ToggleKeepWorkdir => app.plan.build.keep_workdir = !app.plan.build.keep_workdir,
        Hit::ToggleUnsigned => {
            app.plan.build.allow_unsigned_repos = !app.plan.build.allow_unsigned_repos
        }
        Hit::ToggleKeepUsers => {
            app.plan.build.keep_existing_users = !app.plan.build.keep_existing_users
        }
        Hit::CloneStyle => app.plan.style.clone_current = !app.plan.style.clone_current,
        Hit::OpenFolder => {
            if let Some(Ok(path)) = &app.result {
                if let Some(parent) = std::path::Path::new(path).parent() {
                    let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
                }
            }
        }
        Hit::Retry => {
            app.step = Step::Summary;
            app.result = None;
            app.status = None;
            app.last_error = None;
            app.scroll = 0.0;
            app.auth = None;
            app.auth_state = crate::backend::AuthState::Idle;
            app.request_admin();
        }
    }
    app.sync_from_entries();
}

/// Prostokąt bloku odpowiadający trafieniu (do ustawienia kursora w polu).
fn block_rect(layout: &Layout, hit: Hit) -> Option<Rect> {
    layout.blocks.iter().find_map(|block| match (hit, block) {
        (
            Hit::Entry(field),
            Block::Entry {
                field: candidate,
                rect,
            },
        ) if field == *candidate => Some(*rect),
        (Hit::Search, Block::Search { rect }) => Some(*rect),
        _ => None,
    })
}

fn handle_text(app: &mut App, value: &str) {
    if value.is_empty() {
        return;
    }
    if app.search_focused {
        app.package_search.insert_str(value);
        app.refresh_filtered();
        return;
    }
    if app.focus.is_some() {
        let is_repo = matches!(app.focus, Some(Field::RepoUrl) | Some(Field::RepoName));
        if let Some(entry) = app.focused_entry_mut() {
            entry.insert_str(value);
        }
        if !is_repo {
            app.sync_from_entries();
        }
    }
}

/// Wstawia znak/obsługuje edycję w aktywnym polu. LibLuna dostarcza zwykłe
/// znaki w `KeyEvent.text` (a `Event::Text` tylko dla IME/wklejania).
fn text_key(entry: &mut Entry, key: &KeyEvent) -> bool {
    if key.modifiers.ctrl {
        if key.keysym == 0x61 {
            entry.select_all();
            return true;
        }
        return false;
    }
    if let Some(text) = &key.text {
        if !text.is_empty() && !text.chars().all(char::is_control) {
            entry.insert_str(text);
            return true;
        }
    }
    if (0x20..=0x7e).contains(&key.keysym) {
        if let Some(ch) = char::from_u32(key.keysym) {
            entry.insert_char(ch);
            return true;
        }
    }
    match key.keysym {
        0xff08 => entry.backspace(),
        0xffff => entry.delete_forward(),
        0xff51 => entry.move_left(),
        0xff53 => entry.move_right(),
        0xff50 => entry.home(),
        0xff57 => entry.end(),
        _ => return false,
    }
    true
}

fn edit_key(app: &mut App, key: &KeyEvent) -> bool {
    if app.search_focused {
        let changed = text_key(&mut app.package_search, key);
        if changed {
            app.refresh_filtered();
        }
        return changed;
    }
    let is_repo = matches!(app.focus, Some(Field::RepoUrl) | Some(Field::RepoName));
    let changed = app
        .focused_entry_mut()
        .map(|entry| text_key(entry, key))
        .unwrap_or(false);
    if changed && !is_repo {
        app.sync_from_entries();
    }
    changed
}

fn handle_key(app: &mut App, key: &KeyEvent) {
    const KEY_TAB: u32 = 0xff09;
    const KEY_RETURN: u32 = 0xff0d;
    const KEY_KP_ENTER: u32 = 0xff8d;
    const KEY_ESCAPE: u32 = 0xff1b;

    match key.keysym {
        KEY_TAB => {
            if key.modifiers.shift {
                app.focus_prev();
            } else {
                app.focus_next();
            }
        }
        KEY_RETURN | KEY_KP_ENTER => app.primary(),
        KEY_ESCAPE => {
            app.focus = None;
            app.search_focused = false;
        }
        _ => {
            edit_key(app, key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::model::IsoPlan;
    use crate::system::SystemFacts;

    fn app() -> App {
        App::with_facts(SystemFacts::empty(), IsoPlan::default())
    }

    fn text() -> TextEngine {
        TextEngine::none()
    }

    #[test]
    fn layout_has_clickable_primary_footer() {
        let app = app();
        let theme = Theme::dark();
        let text = text();
        let layout = layout(&app, Size::new(1000.0, 700.0), &theme, &text);
        assert!(layout.content.height() > 0.0);
        assert!(layout.content_height > 0.0);
    }

    #[test]
    fn identity_fields_are_scrollable() {
        let mut app = app();
        app.step = Step::Identity;
        let theme = Theme::dark();
        let text = text();
        let layout = layout(&app, Size::new(1000.0, 600.0), &theme, &text);
        assert!(layout.max_scroll() > 0.0);
    }

    #[test]
    fn package_rows_are_hit_testable() {
        let mut app = app();
        app.step = Step::Packages;
        app.catalog.push(crate::system::CatalogPackage {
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
        let theme = Theme::dark();
        let text = text();
        let layout = layout(&app, Size::new(1000.0, 700.0), &theme, &text);
        let row = layout
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::Package { rect, index, .. } => Some((*rect, *index)),
                _ => None,
            })
            .expect("package row");
        assert_eq!(layout.hit_at(row.0.center()), Some(Hit::Package(row.1)));
    }

    #[test]
    fn checkboxes_toggle_plan_flags() {
        let mut app = app();
        apply_hit(&mut app, Hit::ToggleRunHooks);
        assert!(app.plan.build.run_hooks);
        apply_hit(&mut app, Hit::ToggleLiveSudo);
        assert!(!app.plan.identity.live_sudo);
    }

    #[test]
    fn typing_reaches_the_focused_entry() {
        use libluna_core::{Modifiers, PointerEvent};

        let mut app = app();
        app.step = Step::Identity;
        app.entry_mut(Field::Name).set_text("");
        let theme = Theme::dark();
        let text = text();
        let size = Size::new(1000.0, 700.0);
        let lay = layout(&app, size, &theme, &text);
        let rect = lay
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::Entry { field, rect } if *field == Field::Name => Some(*rect),
                _ => None,
            })
            .expect("name entry");
        let click = Event::PointerButton(PointerEvent {
            position: rect.center(),
            button: PointerButton::Left,
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
        });
        let key = Event::Key(KeyEvent {
            keysym: 0x41,
            keycode: 0,
            text: Some("A".to_owned()),
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
            repeat: false,
        });
        handle_events(&mut app, &[click, key], size, &theme, &text);
        assert_eq!(app.entry(Field::Name).text(), "A");
        assert_eq!(app.plan.identity.name, "A");
    }

    #[test]
    fn typing_reaches_the_repository_form() {
        use libluna_core::{Modifiers, PointerEvent};

        let mut app = app();
        app.step = Step::Repositories;
        app.repo_draft.url.set_text("");
        let theme = Theme::dark();
        let text = text();
        let size = Size::new(1000.0, 700.0);
        let lay = layout(&app, size, &theme, &text);
        let rect = lay
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::Entry { field, rect } if *field == Field::RepoUrl => Some(*rect),
                _ => None,
            })
            .expect("repo url entry");
        let click = Event::PointerButton(PointerEvent {
            position: rect.center(),
            button: PointerButton::Left,
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
        });
        let key = Event::Key(KeyEvent {
            keysym: 0x68,
            keycode: 0,
            text: Some("h".to_owned()),
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
            repeat: false,
        });
        handle_events(&mut app, &[click, key], size, &theme, &text);
        assert_eq!(app.repo_draft.url.text(), "h");
    }

    #[test]
    fn dragging_the_header_requests_a_move() {
        use libluna_core::{Modifiers, PointerEvent};

        let mut app = app();
        let theme = Theme::dark();
        let text = text();
        let size = Size::new(1000.0, 700.0);
        let click = Event::PointerButton(PointerEvent {
            position: Point::new(20.0, 10.0),
            button: PointerButton::Left,
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
        });
        handle_events(&mut app, &[click], size, &theme, &text);
        assert!(app.pending_move);
    }

    #[test]
    fn paint_does_not_panic() {
        let app = app();
        let theme = Theme::dark();
        let text = text();
        paint(
            &app,
            &mut Scene::new(),
            Size::new(1000.0, 700.0),
            &theme,
            &text,
        );
    }

    #[test]
    fn summary_step_paints() {
        let mut app = app();
        app.step = Step::Summary;
        let theme = Theme::dark();
        let text = text();
        paint(
            &app,
            &mut Scene::new(),
            Size::new(1000.0, 700.0),
            &theme,
            &text,
        );
    }

    #[test]
    fn tab_scrolls_to_the_off_screen_live_user_field() {
        let mut app = app();
        app.step = Step::Identity;
        app.focus = Some(Field::LiveUser);
        let theme = Theme::dark();
        let text = text();
        let size = Size::new(900.0, 360.0);
        ensure_focus_visible(&mut app, size, &theme, &text);
        assert!(app.scroll > 0.0);
    }

    #[test]
    fn system_package_tiles_are_hit_testable() {
        let mut facts = SystemFacts::empty();
        facts.installed.insert(
            "bash".to_owned(),
            crate::system::InstalledPackage {
                name: "bash".to_owned(),
                version: "5".to_owned(),
                description: "Shell".to_owned(),
                size_bytes: 100,
            },
        );
        let mut app = App::with_facts(facts, IsoPlan::default());
        app.step = Step::Packages;
        app.refresh_filtered();
        let theme = Theme::dark();
        let text = text();
        let layout = layout(&app, Size::new(1000.0, 700.0), &theme, &text);
        let (rect, index) = layout
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::SystemPackage { rect, index, .. } => Some((*rect, *index)),
                _ => None,
            })
            .expect("system tile");
        assert_eq!(
            layout.hit_at(rect.center()),
            Some(Hit::SystemPackage(index))
        );
    }

    #[test]
    fn window_controls_act_without_moving_the_window() {
        use libluna_core::{Modifiers, PointerEvent};

        let theme = Theme::dark();
        let text = text();
        let size = Size::new(1000.0, 700.0);
        let header = header_rect(size, &theme);
        let controls = header_bar(&app()).controls_layout(header, &theme);

        for (rect, apply) in [
            (controls.minimize.unwrap(), 0usize),
            (controls.maximize.unwrap(), 1),
            (controls.close.unwrap(), 2),
        ] {
            let mut app = app();
            let click = Event::PointerButton(PointerEvent {
                position: rect.center(),
                button: PointerButton::Left,
                state: ButtonState::Pressed,
                modifiers: Modifiers::NONE,
            });
            handle_events(&mut app, &[click], size, &theme, &text);
            assert!(!app.pending_move);
            match apply {
                0 => assert!(app.pending_minimize),
                1 => assert!(app.pending_maximize),
                _ => assert!(app.pending_close),
            }
        }
    }

    #[test]
    fn hovering_a_control_is_reported() {
        use libluna_core::Modifiers;

        let theme = Theme::dark();
        let text = text();
        let size = Size::new(1000.0, 700.0);
        let close = header_bar(&app())
            .controls_layout(header_rect(size, &theme), &theme)
            .close
            .unwrap();
        let mut app = app();
        let motion = Event::PointerMotion {
            position: close.center(),
            modifiers: Modifiers::NONE,
        };
        handle_events(&mut app, &[motion], size, &theme, &text);
        assert_eq!(app.controls_hover, Some(WindowControl::Close));
    }
}
