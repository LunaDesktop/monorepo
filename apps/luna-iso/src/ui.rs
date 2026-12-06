//! Rysowanie i obsługa wejścia kreatora Luna ISO.
//!
//! Jeden przebieg [`layout`] liczy prostokąty, bloki rysowania i obszary
//! klikalne. Dzięki temu rysowanie i trafienia korzystają z tych samych danych.

use libluna_core::style::weight;
use libluna_core::{ButtonState, Event, KeyEvent, Point, PointerButton, Rect, Size, Theme};
use libluna_render::{Scene, TextEngine};
use libluna_widgets::{Button, ButtonVariant, CheckButton, PaintCtx};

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
        }
    }

    fn visible(&self, y: f64, height: f64) -> bool {
        y + height >= self.top - 4.0 && y <= self.bottom + 4.0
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

/// Liczy układ dla bieżącego kroku i rozmiaru okna.
pub fn layout(app: &App, size: Size, theme: &Theme, text: &TextEngine) -> Layout {
    let area = Rect::from_xywh(0.0, 0.0, size.width, size.height);
    let header_h = theme.typography.heading.line_height + theme.spacing.md * 2.0;
    let footer_h = theme.metrics.button.height + theme.spacing.md * 2.0;
    let content = Rect::from_xywh(
        PAD,
        header_h + theme.spacing.sm,
        (area.width() - PAD * 2.0).max(0.0),
        (area.height() - header_h - footer_h - theme.spacing.sm * 2.0).max(0.0),
    );
    let offset = app.scroll;
    let mut build = Builder::new(content, offset, theme, text);

    match app.step {
        Step::Base => base_layout(&mut build, app),
        Step::Identity => identity_layout(&mut build, app),
        Step::Repositories => repositories_layout(&mut build, app),
        Step::Packages => packages_layout(&mut build, app),
        Step::Style => style_layout(&mut build, app),
        Step::Build => build_layout(&mut build, app),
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

fn base_layout(build: &mut Builder, app: &App) {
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
    build.gap(build.theme.spacing.xs);
    if app.filtered.is_empty() {
        build.text(t("No package matches the search."), Tone::Dim);
        return;
    }
    for index in &app.filtered {
        let Some(pkg) = app.catalog.get(*index) else {
            continue;
        };
        let mut meta = format!("{} · {}", pkg.version, pkg.size_label());
        if pkg.from_system {
            meta.push_str(" · ");
            meta.push_str(&t("system"));
        } else if pkg.is_installed() {
            meta.push_str(" · ");
            meta.push_str(&t("installed"));
        }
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
    build.check(
        Hit::CloneStyle,
        t("Clone the current Luna style"),
        app.plan.style.clone_current,
    );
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
    build.heading(t("Summary"));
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
        format!("{}: {}", t("Repositories"), app.plan.repositories.len()),
        Tone::Normal,
    );
    build.text(
        format!("{}: {}", t("Packages"), app.selected.len()),
        Tone::Normal,
    );
    build.text(
        format!("{}: {}", t("Output ISO"), app.plan.build.output),
        Tone::Normal,
    );
    build.text(
        format!("{}: {}", t("Volume label"), app.plan.build.volume_label),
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

    let header_h = theme.typography.heading.line_height + theme.spacing.md * 2.0;
    let footer_h = theme.metrics.button.height + theme.spacing.md * 2.0;
    let header = Rect::from_xywh(0.0, 0.0, size.width, header_h);
    let footer = Rect::from_xywh(0.0, size.height - footer_h, size.width, footer_h);
    scene.fill_rect(header, theme.colors.headerbar_bg);
    scene.fill_rect(footer, theme.colors.headerbar_bg);
    scene.fill_rect(
        Rect::from_xywh(0.0, header_h - 1.0, size.width, 1.0),
        theme.colors.border,
    );
    scene.fill_rect(
        Rect::from_xywh(0.0, footer.y(), size.width, 1.0),
        theme.colors.border,
    );

    let layout = layout(app, size, theme, text);
    let mut ctx = PaintCtx::new(scene, theme, text);

    // Nagłówek: tytuł kroku + wskaźnik.
    let title = t(app.step.title_key());
    ctx.label_left(
        PAD,
        header.center().y,
        &title,
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );
    let step_text = format!("{} / {}", app.step.index() + 1, Step::ALL.len());
    ctx.label_right(
        size.width - PAD,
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
    for event in events {
        match event {
            Event::PointerButton(pointer)
                if pointer.button == PointerButton::Left
                    && pointer.state == ButtonState::Pressed =>
            {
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
                }
            }
            Event::Scroll(scroll) => {
                let max = layout.max_scroll();
                app.scroll = (app.scroll + scroll.dy).clamp(0.0, max);
            }
            Event::Key(key) if key.state == ButtonState::Pressed => handle_key(app, key),
            Event::Text(value) => handle_text(app, value),
            _ => {}
        }
    }
    let max = layout.max_scroll();
    app.scroll = app.scroll.clamp(0.0, max);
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
            app.step = Step::Build;
            app.result = None;
            app.status = None;
            app.last_error = None;
            app.scroll = 0.0;
        }
    }
    app.sync_from_entries();
}

fn handle_text(app: &mut App, value: &str) {
    if app.search_focused {
        app.package_search.insert_str(value);
        app.refresh_filtered();
        return;
    }
    if let Some(entry) = app.focused_entry_mut() {
        entry.insert_str(value);
        let field = app.focus;
        if !matches!(field, Some(Field::RepoUrl) | Some(Field::RepoName)) {
            app.sync_from_entries();
        }
    }
}

fn handle_key(app: &mut App, key: &KeyEvent) {
    const KEY_BACKSPACE: u32 = 0xff08;
    const KEY_TAB: u32 = 0xff09;
    const KEY_RETURN: u32 = 0xff0d;
    const KEY_KP_ENTER: u32 = 0xff8d;
    const KEY_ESCAPE: u32 = 0xff1b;
    const KEY_DELETE: u32 = 0xffff;
    const KEY_LEFT: u32 = 0xff51;
    const KEY_RIGHT: u32 = 0xff53;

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
        KEY_BACKSPACE => {
            if app.search_focused {
                app.package_search.backspace();
                app.refresh_filtered();
            } else if let Some(entry) = app.focused_entry_mut() {
                entry.backspace();
                if !matches!(app.focus, Some(Field::RepoUrl) | Some(Field::RepoName)) {
                    app.sync_from_entries();
                }
            }
        }
        KEY_DELETE => {
            if app.search_focused {
                app.package_search.delete_forward();
                app.refresh_filtered();
            } else if let Some(entry) = app.focused_entry_mut() {
                entry.delete_forward();
                if !matches!(app.focus, Some(Field::RepoUrl) | Some(Field::RepoName)) {
                    app.sync_from_entries();
                }
            }
        }
        KEY_LEFT => {
            if let Some(entry) = app.focused_entry_mut() {
                entry.move_left();
            }
        }
        KEY_RIGHT => {
            if let Some(entry) = app.focused_entry_mut() {
                entry.move_right();
            }
        }
        _ => {}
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
}
