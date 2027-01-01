//! Rysowanie i obsługa wejścia Luna Welcome.
//!
//! Układ liczymy raz ([`layout`]) i używamy go zarówno do rysowania, jak i do
//! trafień. Dzięki temu kafelki, przycisk instalatora i checkbox nie „rozjeżdżają
//! się” względem obrazu po przewinięciu.
//!
//! Wygląd trzyma się języka libLuny: duża karta powitalna z delikatnym akcentem,
//! sekcje z nagłówkami zamiast nagłówków kart, kafelki akcji i timeline nowości.

use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Color, Event, IconTheme, Insets, KeyEvent, Point, PointerButton, Rect, Size, Theme,
};
use libluna_render::{Scene, TextLayout};
use libluna_widgets::{
    edge_scrollbar_viewport, glass, hover_fill, is_activate_key, paint_focus_ring,
    paint_glass_card, paint_icon_themed, paint_panel_edge, scrollbar_hover_at, Button,
    ButtonVariant, CheckButton, ControlsSide, HeaderBar, IconName, IconTile, PaintCtx, ScrollDrag,
    Toolbar, ToolbarState, WindowControl,
};

use crate::app::{Action, App};
use crate::news::{Notes, Release};

const PAD: f64 = 24.0;
const CONTENT_MAX: f64 = 920.0;
const SECTION_H: f64 = 30.0;
const SECTION_GAP: f64 = 22.0;
const HERO_H_WIDE: f64 = 196.0;
const HERO_H_NARROW: f64 = 196.0;
const FOOTER_H: f64 = 44.0;
const TILE_H_WIDE: f64 = 118.0;
const TILE_H_NARROW: f64 = 78.0;
const SCROLL_STEP: f64 = 64.0;
/// Poniżej tej szerokości treści kafelki układają się w jedną kolumnę.
const WIDE_MIN: f64 = 700.0;

/// Geometria widoku.
#[derive(Debug, Clone)]
pub struct Layout {
    pub header: Rect,
    pub viewport: Rect,
    pub footer: Rect,
    pub content: Rect,
    pub hero: Rect,
    pub banner: Option<Rect>,
    /// Nagłówek sekcji „Zacznij tutaj”.
    pub quick_heading: Rect,
    /// Nagłówek sekcji „Co nowego”.
    pub news_heading: Rect,
    pub news: Rect,
    /// Karta „Pomóż ulepszyć Lunę” (diagnostyka).
    pub report: Rect,
    /// Obszar siatki kafelków akcji.
    pub quick: Rect,
    /// Checkbox „Nie uruchamiaj ponownie po zalogowaniu” w stopce.
    pub autostart: Rect,
    /// Akcje klikalne (przycisk instalatora + kafelki „Zacznij tutaj”).
    pub actions: Vec<(Action, Rect)>,
    /// Wysokość całej treści (do paska przewijania).
    pub content_height: f64,
    /// Bieżące przesunięcie treści.
    pub offset: f64,
    /// Czy kafelki są w rzędzie (szerokie okno).
    pub wide: bool,
}

/// Wiersz „Co nowego” — nagłówek wydania albo zawinięty punkt.
#[derive(Debug, Clone, PartialEq)]
pub enum NewsRow {
    Heading { version: String, date: String },
    Bullet(Vec<String>),
}

/// Oblicza układ dla bieżącego stanu i rozmiaru okna.
pub fn layout(app: &App, size: Size, theme: &Theme, text: &dyn TextLayout) -> Layout {
    let header = Rect::from_xywh(
        0.0,
        0.0,
        size.width,
        theme.metrics.headerbar.height.min(size.height),
    );
    let footer = Rect::from_xywh(
        0.0,
        (size.height - FOOTER_H).max(header.bottom()),
        size.width,
        FOOTER_H,
    );
    let viewport = Rect::from_xywh(
        0.0,
        header.bottom(),
        size.width,
        (footer.y() - header.bottom()).max(0.0),
    );

    let width = (viewport.width() - 2.0 * PAD).min(CONTENT_MAX).max(0.0);
    let x = viewport.x() + (viewport.width() - width) / 2.0;
    let content = Rect::from_xywh(x, viewport.y() + PAD, width, 0.0);

    let wide = width >= WIDE_MIN;
    let hero_h = if wide { HERO_H_WIDE } else { HERO_H_NARROW };
    let hero = Rect::from_xywh(content.x(), content.y(), width, hero_h);

    let mut y = hero.bottom() + SECTION_GAP;
    let banner = app.live.live.then(|| {
        let r = Rect::from_xywh(content.x(), y, width, 92.0);
        y = r.bottom() + SECTION_GAP;
        r
    });

    // „Zacznij tutaj” — nagłówek sekcji, potem kafelki akcji.
    let quick_heading = Rect::from_xywh(content.x(), y, width, SECTION_H);
    y = quick_heading.bottom() + 10.0;
    let cols = if wide { 3 } else { 1 };
    let gap = if wide { 12.0 } else { 8.0 };
    let tile_h = if wide { TILE_H_WIDE } else { TILE_H_NARROW };
    let tile_w = ((width - gap * (cols as f64 - 1.0)) / cols as f64).max(0.0);
    let rows = 3_usize.div_ceil(cols);
    let quick_h = rows as f64 * tile_h + (rows as f64 - 1.0) * gap;
    let quick = Rect::from_xywh(content.x(), y, width, quick_h);
    y = quick.bottom() + SECTION_GAP;

    // Karta „Pomóż ulepszyć Lunę” — informacja + skrót do Ustawień.
    let report = Rect::from_xywh(content.x(), y, width, 96.0);
    y = report.bottom() + SECTION_GAP;

    // „Co nowego” — nagłówek sekcji i panel z timeline.
    let news_heading = Rect::from_xywh(content.x(), y, width, SECTION_H);
    y = news_heading.bottom() + 10.0;
    let news_pad = theme.spacing.lg;
    let rows = news_rows(
        app,
        &app.notes,
        theme,
        text,
        (width - 2.0 * news_pad).max(80.0),
    );
    let news_h = 2.0 * news_pad + news_height(&rows, theme);
    let news = Rect::from_xywh(content.x(), y, width, news_h);
    y = news.bottom() + PAD;

    let content_height = (y - content.y()).max(0.0);
    let max_offset = (content_height - viewport.height()).max(0.0);
    let offset = app.scroll.offset().min(max_offset);

    // Checkbox w stopce — zawsze z marginesem od prawej krawędzi (PAD).
    let check_label = app.tr("Don't show again at login");
    let check_w = theme.metrics.check.size
        + theme.metrics.check.gap
        + text
            .measure(&check_label, theme.typography.body.size, weight::NORMAL)
            .width;
    let available = (footer.width() - 2.0 * PAD).max(0.0);
    let check_w = check_w.min(available);
    let autostart = Rect::from_xywh(
        footer.right() - PAD - check_w,
        footer.y() + 6.0,
        check_w,
        (footer.height() - 12.0).max(0.0),
    );

    // Pozycje po uwzględnieniu przewinięcia.
    let shift = |r: Rect| Rect::from_xywh(r.x(), r.y() - offset, r.width(), r.height());
    let hero = shift(hero);
    let banner = banner.map(shift);
    let quick_heading = shift(quick_heading);
    let news_heading = shift(news_heading);
    let news = shift(news);
    let quick = shift(quick);
    let report = shift(report);

    let mut actions = Vec::new();
    if let Some(area) = banner {
        actions.push((Action::Install, live_action_rect(app, area, theme, text)));
    }
    for (index, action) in [Action::Store, Action::Settings, Action::Docs]
        .into_iter()
        .enumerate()
    {
        let col = index % cols;
        let row = index / cols;
        let rect = Rect::from_xywh(
            quick.x() + col as f64 * (tile_w + gap),
            quick.y() + row as f64 * (tile_h + gap),
            tile_w,
            tile_h,
        );
        actions.push((action, rect));
    }
    actions.push((
        Action::Diagnostics,
        report_action_rect(app, report, theme, text),
    ));

    Layout {
        header,
        viewport,
        footer,
        content,
        hero,
        banner,
        quick_heading,
        news_heading,
        news,
        report,
        quick,
        autostart,
        actions,
        content_height,
        offset,
        wide,
    }
}

fn action_button_rect(area: Rect, label: &str, theme: &Theme, text: &dyn TextLayout) -> Rect {
    let bh = theme.metrics.button.height;
    let w = Button::new(label).width(text, theme).max(120.0);
    Rect::from_xywh(area.right() - 20.0 - w, area.center().y - bh / 2.0, w, bh)
}

fn live_action_rect(app: &App, area: Rect, theme: &Theme, text: &dyn TextLayout) -> Rect {
    let system = libluna_services::os::name();
    let label = app.tr_args("Install {system}", &[("system", &system)]);
    action_button_rect(area, &label, theme, text)
}

fn report_action_rect(app: &App, area: Rect, theme: &Theme, text: &dyn TextLayout) -> Rect {
    action_button_rect(area, &app.tr("Review in Settings"), theme, text)
}

/// Zawija tekst do zadanej szerokości (bez dzielenia słów).
pub fn wrap_text(
    text: &dyn TextLayout,
    input: &str,
    size: f64,
    weight: u16,
    max_width: f64,
) -> Vec<String> {
    if max_width <= 0.0 {
        return vec![input.to_owned()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in input.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        if current.is_empty() || text.measure(&candidate, size, weight).width <= max_width {
            current = candidate;
        } else {
            lines.push(current);
            current = word.to_owned();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Przygotowuje wiersze „Co nowego” dla wszystkich wydań.
pub fn news_rows(
    app: &App,
    notes: &Notes,
    theme: &Theme,
    text: &dyn TextLayout,
    width: f64,
) -> Vec<NewsRow> {
    let body = theme.typography.body;
    let mut rows = Vec::new();
    for release in &notes.releases {
        rows.push(NewsRow::Heading {
            version: release.version_display(app),
            date: release.date.clone(),
        });
        for item in &release.items {
            rows.push(NewsRow::Bullet(wrap_text(
                text,
                item,
                body.size,
                weight::NORMAL,
                (width - 22.0).max(40.0),
            )));
        }
    }
    rows
}

fn news_height(rows: &[NewsRow], theme: &Theme) -> f64 {
    let body = theme.typography.body;
    let mut h = 0.0;
    for row in rows {
        match row {
            NewsRow::Heading { .. } => h += 20.0 + theme.spacing.md,
            NewsRow::Bullet(lines) => {
                h += lines.len() as f64 * body.line_height + theme.spacing.xs;
            }
        }
    }
    h
}

impl Release {
    fn version_display(&self, app: &App) -> String {
        if self.version.is_empty() {
            app.tr("Highlights")
        } else {
            self.version.clone()
        }
    }
}

/// Rysuje całe okno.
pub fn paint(app: &App, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
    let lay = layout(app, size, theme, text);
    let mut ctx = PaintCtx::new(scene, theme, text);
    let colors = theme.colors;
    ctx.scene.fill_rect(Rect::from_size(size), colors.window_bg);

    let header = HeaderBar::new().controls(ControlsSide::Right);
    let hover_control = app
        .pointer
        .and_then(|p| header.control_at(lay.header, theme, p));
    header.paint(&mut ctx, lay.header, hover_control);
    let toolbar = Toolbar::new()
        .icon(IconName::Moon)
        .title(app.tr("Welcome to Luna"));
    let toolbar_area = header.controls_layout(lay.header, theme).content;
    toolbar.paint(&mut ctx, toolbar_area, ToolbarState::pointer(app.pointer));

    ctx.scene.push_clip(lay.viewport);

    paint_hero(app, &mut ctx, lay.hero, lay.wide);

    if let (Some(area), true) = (lay.banner, app.live.live) {
        let index = lay
            .actions
            .iter()
            .position(|(action, _)| *action == Action::Install);
        let focused = index.is_some_and(|index| app.focus.is_focused(index));
        let hovered = index.is_some_and(|index| app.hover == Some(index));
        paint_live_banner(app, &mut ctx, area, focused, hovered);
    }

    section_heading(&mut ctx, lay.quick_heading, &app.tr("Get started"));
    paint_tiles(app, &mut ctx, &lay);

    let report_index = lay
        .actions
        .iter()
        .position(|(action, _)| *action == Action::Diagnostics);
    let report_focused = report_index.is_some_and(|index| app.focus.is_focused(index));
    let report_hovered = report_index.is_some_and(|index| app.hover == Some(index));
    paint_report_banner(app, &mut ctx, lay.report, report_focused, report_hovered);

    section_heading(&mut ctx, lay.news_heading, &app.tr("What's new"));
    paint_news(app, &mut ctx, lay.news);

    if let Some(error) = &app.error {
        paint_error_banner(app, &mut ctx, error, lay.viewport);
    }

    ctx.scene.pop_clip();

    // Pasek przewijania musi znać wysokość treści.
    let mut scroll = app.scroll;
    scroll.set_content_height(lay.content_height);
    scroll.set_offset(lay.offset, lay.viewport);
    scroll.paint_scrollbar(
        &mut ctx,
        edge_scrollbar_viewport(lay.viewport, Rect::from_size(size), theme),
    );

    paint_footer(app, &mut ctx, lay.footer, lay.autostart, lay.actions.len());
}

/// Karta powitalna: ciepły akcent, księżyc w tle i wersja jako pigułki.
fn paint_hero(app: &App, ctx: &mut PaintCtx, area: Rect, wide: bool) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let radius = theme.radius.large.max(16.0);

    paint_glass_card(ctx, area, radius);
    ctx.scene.push_clip_rounded(area, radius);

    // Delikatna „zorza” z kół akcentu — bez gradientów, które nie istnieją w scenie.
    let blob = area.width().min(460.0);
    circle(
        ctx,
        Point::new(area.right() - blob * 0.10, area.y() + blob * 0.05),
        blob * 0.52,
        colors.accent.with_alpha(0.10),
    );
    circle(
        ctx,
        Point::new(area.right() - blob * 0.62, area.bottom() + blob * 0.18),
        blob * 0.42,
        colors.accent.with_alpha(0.06),
    );

    if wide {
        let moon_size = 136.0;
        let moon = Rect::from_xywh(
            area.right() - moon_size - 26.0,
            area.y() + (area.height() - moon_size) / 2.0,
            moon_size,
            moon_size,
        );
        paint_icon_themed(
            ctx,
            IconName::Moon,
            moon,
            colors.accent.with_alpha(0.62),
            IconTheme::Monochrome,
        );
    }
    ctx.scene.pop_clip();
    ctx.scene
        .stroke_rounded_rect(area, radius, 1.0, colors.border);
    if glass::enabled(&theme) {
        paint_panel_edge(ctx, area, radius);
    }

    let pad = theme.spacing.xl.max(24.0);
    let text_x = area.x() + pad;
    let text_w = if wide {
        (area.width() - 2.0 * pad - 170.0).max(180.0)
    } else {
        (area.width() - 2.0 * pad).max(120.0)
    };

    let title_size = (theme.typography.title.size * 1.15).clamp(22.0, 30.0);
    let mut y = area.y() + pad + title_size * 0.55;
    ctx.label_left(
        text_x,
        y,
        &app.tr("Welcome to Luna"),
        title_size,
        weight::BOLD,
        colors.text,
    );

    y += title_size * 0.9 + 16.0;
    let mut x = text_x;
    x += pill(
        ctx,
        x,
        y,
        &format!("Luna {}", app.version),
        colors.accent.scale_alpha(0.15),
        colors.accent,
    ) + 8.0;
    let mode = if app.live.live {
        app.tr("live image")
    } else {
        app.tr("installed system")
    };
    let _ = pill(ctx, x, y, &mode, colors.shade, colors.dim_text);

    y += 24.0 + 12.0;
    let intro =
        app.tr("A calm, fast desktop built on libLuna. See what's new, then start exploring.");
    let lines = wrap_text(
        ctx.text,
        &intro,
        theme.typography.body.size,
        weight::NORMAL,
        text_w,
    );
    for line in lines.iter().take(3) {
        ctx.label_left(
            text_x,
            y,
            line,
            theme.typography.body.size,
            weight::NORMAL,
            colors.dim_text,
        );
        y += theme.typography.body.line_height;
    }
}

/// Karta „Pomóż ulepszyć Lunę” — czysta informacja z jednym skrótem.
fn paint_report_banner(app: &App, ctx: &mut PaintCtx, area: Rect, focused: bool, hovered: bool) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    paint_glass_card(ctx, area, theme.radius.large);
    let tile = Rect::from_xywh(area.x() + 18.0, area.center().y - 20.0, 40.0, 40.0);
    IconTile::new(IconName::Shield).accent().paint(ctx, tile);
    let button_rect = report_action_rect(app, area, &theme, ctx.text);
    let text_x = tile.right() + 12.0;
    let text_w = (button_rect.x() - 12.0 - text_x).max(60.0);
    ctx.label_left(
        text_x,
        area.center().y - 10.0,
        &fit_text(
            ctx,
            &app.tr("Help improve Luna"),
            theme.typography.body.size,
            weight::BOLD,
            text_w,
        ),
        theme.typography.body.size,
        weight::BOLD,
        colors.text,
    );
    let description = app
        .tr("Optional diagnostics — you review everything first; nothing is sent automatically.");
    ctx.label_left(
        text_x,
        area.center().y + 12.0,
        &fit_text(
            ctx,
            &description,
            theme.typography.caption.size,
            weight::NORMAL,
            text_w,
        ),
        theme.typography.caption.size,
        weight::NORMAL,
        colors.dim_text,
    );
    let mut button = Button::new(app.tr("Review in Settings"));
    button.set_hovered(hovered);
    button.set_focused(focused);
    button.paint(ctx, button_rect);
}

fn paint_live_banner(app: &App, ctx: &mut PaintCtx, area: Rect, focused: bool, hovered: bool) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    paint_glass_card(ctx, area, theme.radius.large);
    let tile = Rect::from_xywh(area.x() + 18.0, area.center().y - 20.0, 40.0, 40.0);
    IconTile::new(IconName::Download).accent().paint(ctx, tile);
    let system = libluna_services::os::name();
    let button_rect = live_action_rect(app, area, &theme, ctx.text);
    let text_x = tile.right() + 12.0;
    let text_w = (button_rect.x() - 12.0 - text_x).max(60.0);
    let title = app.tr_args(
        "You're running the {system} live image",
        &[("system", &system)],
    );
    ctx.label_left(
        text_x,
        area.center().y - 10.0,
        &fit_text(
            ctx,
            &title,
            theme.typography.body.size,
            weight::BOLD,
            text_w,
        ),
        theme.typography.body.size,
        weight::BOLD,
        colors.text,
    );
    let description = app.tr("Nothing is written to your disk until you confirm in the installer.");
    ctx.label_left(
        text_x,
        area.center().y + 12.0,
        &fit_text(
            ctx,
            &description,
            theme.typography.caption.size,
            weight::NORMAL,
            text_w,
        ),
        theme.typography.caption.size,
        weight::NORMAL,
        colors.dim_text,
    );
    let label = app.tr_args("Install {system}", &[("system", &system)]);
    let mut button = Button::new(label).variant(ButtonVariant::Suggested);
    button.set_hovered(hovered);
    button.set_focused(focused);
    button.paint(ctx, button_rect);
}

/// Nagłówek sekcji: mały akcentowy pasek + tytuł.
fn section_heading(ctx: &mut PaintCtx, area: Rect, title: &str) {
    let theme = *ctx.theme;
    let bar = Rect::from_xywh(area.x(), area.center().y - 8.0, 4.0, 16.0);
    ctx.scene.fill_rounded_rect(bar, 2.0, theme.colors.accent);
    ctx.label_left(
        area.x() + 14.0,
        area.center().y,
        title,
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );
}

/// Kafelki „Zacznij tutaj” — w rzędzie na szerokim oknie, w kolumnie na wąskim.
fn paint_tiles(app: &App, ctx: &mut PaintCtx, lay: &Layout) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let radius = theme.radius.large;
    let body = theme.typography.body;
    let caption = theme.typography.caption;

    for (action, icon) in [
        (Action::Store, IconName::Store),
        (Action::Settings, IconName::Settings),
        (Action::Docs, IconName::Info),
    ] {
        let Some(rect) = lay
            .actions
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map(|(_, rect)| *rect)
        else {
            continue;
        };
        let position = lay
            .actions
            .iter()
            .position(|(candidate, _)| *candidate == action);
        let focused = position.is_some_and(|index| app.focus.is_focused(index));
        let hovered = position.is_some_and(|index| app.hover == Some(index));
        paint_glass_card(ctx, rect, radius);
        if hovered {
            ctx.scene
                .fill_rounded_rect(rect, radius, hover_fill(&theme));
            ctx.scene
                .stroke_rounded_rect(rect, radius, 1.5, colors.accent);
        }

        let icon_size = if lay.wide { 40.0 } else { 34.0 };
        let icon_rect = Rect::from_xywh(
            rect.x() + 14.0,
            rect.center().y - icon_size / 2.0,
            icon_size,
            icon_size,
        );
        IconTile::new(icon).accent().paint(ctx, icon_rect);

        let text_x = icon_rect.right() + 12.0;
        let max_text = (rect.right() - 36.0 - text_x).max(48.0);
        let title = fit_text(ctx, &action.label(app), body.size, weight::MEDIUM, max_text);
        ctx.label_left(
            text_x,
            rect.center().y - 9.0,
            &title,
            body.size,
            weight::MEDIUM,
            colors.text,
        );
        let subtitle = fit_text(
            ctx,
            &tile_subtitle(app, action),
            caption.size,
            weight::NORMAL,
            max_text,
        );
        ctx.label_left(
            text_x,
            rect.center().y + 12.0,
            &subtitle,
            caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
        paint_icon_themed(
            ctx,
            IconName::ChevronRight,
            Rect::from_xywh(rect.right() - 26.0, rect.center().y - 8.0, 16.0, 16.0),
            colors.dim_text,
            IconTheme::Monochrome,
        );
        if focused {
            paint_focus_ring(ctx, rect, radius);
        }
    }
}

fn tile_subtitle(app: &App, action: Action) -> String {
    match action {
        Action::Store => app.tr("Install and update software"),
        Action::Settings => app.tr("Themes, network and accounts"),
        Action::Docs => app.tr("Guides and API reference"),
        _ => String::new(),
    }
}

fn paint_news(app: &App, ctx: &mut PaintCtx, area: Rect) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    panel(ctx, area);

    let pad = theme.spacing.lg;
    let content = area.deflate(Insets::splat(pad));
    let width = (content.width()).max(80.0);
    let rows = news_rows(app, &app.notes, &theme, ctx.text, width);
    let body = theme.typography.body;
    let caption = theme.typography.caption;

    let mut y = content.y();
    for row in rows {
        if y > content.bottom() - 4.0 {
            break;
        }
        match row {
            NewsRow::Heading { version, date } => {
                let badge_w = ctx.measure(&version, caption.size, weight::MEDIUM) + 18.0;
                let badge = Rect::from_xywh(content.x(), y, badge_w, 20.0);
                ctx.scene
                    .fill_rounded_rect(badge, 10.0, colors.accent.scale_alpha(0.16));
                ctx.label_center(
                    badge.center().x,
                    badge.center().y,
                    &version,
                    caption.size,
                    weight::MEDIUM,
                    colors.accent,
                );
                if !date.is_empty() {
                    ctx.label_right(
                        content.right(),
                        y + 10.0,
                        &date,
                        caption.size,
                        weight::NORMAL,
                        colors.dim_text,
                    );
                }
                y += 20.0 + theme.spacing.md;
            }
            NewsRow::Bullet(lines) => {
                let dot_y = y + body.line_height * 0.55;
                ctx.scene.fill_rounded_rect(
                    Rect::from_xywh(content.x() + 5.0, dot_y - 2.5, 5.0, 5.0),
                    2.5,
                    colors.accent,
                );
                for line in lines {
                    ctx.label_left(
                        content.x() + 20.0,
                        y + body.line_height / 2.0,
                        &line,
                        body.size,
                        weight::NORMAL,
                        colors.text,
                    );
                    y += body.line_height;
                }
                y += theme.spacing.xs;
            }
        }
    }
}

fn paint_error_banner(app: &App, ctx: &mut PaintCtx, message: &str, viewport: Rect) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let width = viewport.width().min(720.0) - 32.0;
    let area = Rect::from_xywh(
        viewport.center().x - width / 2.0,
        viewport.y() + 12.0,
        width,
        56.0,
    );
    paint_glass_card(ctx, area, theme.radius.medium);
    ctx.scene.stroke_rounded_rect(
        area,
        theme.radius.medium,
        1.0,
        colors.error.scale_alpha(0.55),
    );
    let tile = Rect::from_xywh(area.x() + 12.0, area.center().y - 14.0, 28.0, 28.0);
    IconTile::new(IconName::Info).neutral().paint(ctx, tile);
    let text_x = tile.right() + 10.0;
    let text_w = (area.right() - 14.0 - text_x).max(40.0);
    ctx.label_left(
        text_x,
        area.center().y - 9.0,
        &fit_text(
            ctx,
            &app.tr("Something went wrong"),
            theme.typography.caption.size,
            weight::BOLD,
            text_w,
        ),
        theme.typography.caption.size,
        weight::BOLD,
        colors.error,
    );
    ctx.label_left(
        text_x,
        area.center().y + 9.0,
        &fit_text(
            ctx,
            message,
            theme.typography.caption.size,
            weight::NORMAL,
            text_w,
        ),
        theme.typography.caption.size,
        weight::NORMAL,
        colors.dim_text,
    );
}

fn paint_footer(
    app: &App,
    ctx: &mut PaintCtx,
    area: Rect,
    autostart: Rect,
    autostart_index: usize,
) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let caption = theme.typography.caption;
    ctx.scene.fill_rect(area, colors.shade);
    ctx.scene.fill_rect(
        Rect::from_xywh(area.x(), area.y(), area.width(), 1.0),
        colors.border,
    );
    let mode = if app.live.live {
        app.tr("live image")
    } else {
        app.tr("installed system")
    };
    let label = app.tr_args(
        "Luna {version} · {mode}",
        &[("version", &app.version), ("mode", &mode)],
    );
    let available = (autostart.x() - area.x() - 2.0 * PAD - theme.spacing.lg).max(0.0);
    let label = if available < 60.0 {
        String::new()
    } else if ctx.measure(&label, caption.size, weight::NORMAL) <= available {
        label
    } else {
        fit_text(
            ctx,
            &format!("Luna {}", app.version),
            caption.size,
            weight::NORMAL,
            available,
        )
    };
    let label_w = if label.is_empty() {
        0.0
    } else {
        ctx.measure(&label, caption.size, weight::NORMAL)
    };
    if !label.is_empty() {
        ctx.label_left(
            area.x() + PAD,
            area.center().y,
            &label,
            caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
    }

    let mut check = CheckButton::new(app.tr("Don't show again at login"));
    check.set_checked(app.dont_show_again.checked());
    check.set_hovered(app.dont_show_again_hovered);
    check.set_focused(app.focus.is_focused(autostart_index));
    check.paint(ctx, autostart);

    // Podpowiedź o Esc — tylko jeśli nie nachodzi na wersję systemu.
    let hint = app.tr("Press Esc to close");
    let hint_w = ctx.measure(&hint, caption.size, weight::NORMAL);
    let hint_right = autostart.x() - theme.spacing.lg;
    if hint_right - hint_w > area.x() + PAD + label_w + theme.spacing.lg {
        ctx.label_right(
            hint_right,
            area.center().y,
            &hint,
            caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
    }
}

/// Panel bez nagłówka — spójny z kartami libLuny, ale z własnym nagłówkiem sekcji.
fn panel(ctx: &mut PaintCtx, area: Rect) {
    let theme = *ctx.theme;
    paint_glass_card(ctx, area, theme.radius.large);
}

/// Okrąg z prostokąta o zaokrąglonym promieniu (scena nie ma osobnego prymitywu).
fn circle(ctx: &mut PaintCtx, center: Point, radius: f64, color: Color) {
    ctx.scene.fill_rounded_rect(
        Rect::from_xywh(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        ),
        radius,
        color,
    );
}

/// Pigułka z tekstem; zwraca jej szerokość (do układania w rząd).
fn pill(ctx: &mut PaintCtx, x: f64, cy: f64, label: &str, bg: Color, fg: Color) -> f64 {
    let theme = *ctx.theme;
    let size = theme.typography.caption.size;
    let h = 24.0;
    let w = ctx.measure(label, size, weight::MEDIUM) + 20.0;
    let rect = Rect::from_xywh(x, cy - h / 2.0, w, h);
    ctx.scene.fill_rounded_rect(rect, h / 2.0, bg);
    ctx.label_center(
        rect.center().x,
        rect.center().y,
        label,
        size,
        weight::MEDIUM,
        fg,
    );
    w
}

/// Skraca tekst wielokropkiem, żeby nie wychodził z kafelka.
fn fit_text(ctx: &PaintCtx, text: &str, size: f64, weight: u16, max_w: f64) -> String {
    if ctx.measure(text, size, weight) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut end = chars.len();
    while end > 0 {
        end -= 1;
        let candidate: String = chars[..end].iter().collect::<String>() + "…";
        if ctx.measure(&candidate, size, weight) <= max_w {
            return candidate;
        }
    }
    String::from("…")
}

/// Obsługuje zdarzenia wejścia.
pub fn handle_events(
    app: &mut App,
    events: &[Event],
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let lay = layout(app, size, theme, text);
    let scroll_vp = edge_scrollbar_viewport(lay.viewport, Rect::from_size(size), theme);
    app.scroll.configure(scroll_vp, lay.content_height);
    app.focus.set_count(lay.actions.len() + 1);

    for event in events {
        match event {
            Event::PointerMotion { position, .. } => {
                app.pointer = Some(*position);
                app.scroll
                    .set_hovered(scrollbar_hover_at(scroll_vp, *position, theme));
                if matches!(app.scroll.handle_pointer(event, theme), ScrollDrag::Moved) {
                    continue;
                }
                app.hover = hit_action(&lay, *position);
                app.dont_show_again_hovered = lay.autostart.contains(*position);
            }
            Event::PointerLeave => {
                app.pointer = None;
                app.scroll.set_hovered(false);
                app.hover = None;
                app.dont_show_again_hovered = false;
            }
            Event::Scroll(_) | Event::ScrollStop { .. } => {
                app.scroll.handle_wheel_smooth(event, theme.reduce_motion);
            }
            Event::PointerButton(button)
                if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
            {
                if !matches!(
                    app.scroll.handle_pointer(event, theme),
                    ScrollDrag::Captured
                ) {
                    handle_click(app, &lay, theme, button.position);
                }
            }
            Event::PointerButton(button) if button.state == ButtonState::Released => {
                app.scroll.handle_pointer(event, theme);
            }
            Event::Key(key) if key.state == ButtonState::Pressed => {
                handle_key(app, &lay, key, theme);
            }
            Event::Window(libluna_core::WindowEvent::CloseRequested) => {
                app.pending.close = true;
            }
            _ => {}
        }
    }
}

fn handle_click(app: &mut App, lay: &Layout, theme: &Theme, point: Point) {
    let header = HeaderBar::new().controls(ControlsSide::Right);
    if let Some(control) = header.control_at(lay.header, theme, point) {
        match control {
            WindowControl::Minimize => app.pending.minimize = true,
            WindowControl::Maximize => app.pending.maximize = true,
            WindowControl::Close => app.pending.close = true,
        }
        return;
    }
    if lay.header.contains(point) {
        app.pending.begin_move = true;
        return;
    }
    if lay.autostart.contains(point) {
        app.focus.focus(lay.actions.len());
        app.toggle_dont_show_again();
        return;
    }
    if let Some(index) = lay
        .actions
        .iter()
        .position(|(_, rect)| rect.contains(point))
    {
        app.focus.focus(index);
        app.launch(lay.actions[index].0);
    }
}

fn hit_action(lay: &Layout, point: Point) -> Option<usize> {
    lay.actions
        .iter()
        .position(|(_, rect)| rect.contains(point))
}

fn handle_key(app: &mut App, lay: &Layout, key: &KeyEvent, theme: &Theme) {
    if key.modifiers.ctrl && key.keysym == 0x77 {
        app.pending.close = true;
        return;
    }
    if app.focus.handle_key(key) {
        reveal_focus(app, lay);
        return;
    }
    if app.scroll.handle_key_smooth(key.keysym, theme.reduce_motion) {
        return;
    }
    if app.focus.current().is_some() && is_activate_key(key) {
        match focus_target(lay, app.focus.current()) {
            Some(FocusTarget::Action(action)) => app.launch(action),
            Some(FocusTarget::Autostart) => app.toggle_dont_show_again(),
            None => {}
        }
        return;
    }
    match key.keysym {
        0xff1b => app.pending.close = true,
        0xff0d | 0xff8d => {
            if let Some(action) = app.primary_action() {
                app.launch(action);
            }
        }
        0x3f => app.launch(Action::Docs),
        0xff52 => {
            app.scroll
                .on_scroll_smooth(-SCROLL_STEP, lay.viewport, theme.reduce_motion);
        }
        0xff54 => {
            app.scroll
                .on_scroll_smooth(SCROLL_STEP, lay.viewport, theme.reduce_motion);
        }
        _ => {}
    }
}

/// Element w kolejności `Tab`: akcje ekranu, potem checkbox w stopce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusTarget {
    Action(Action),
    Autostart,
}

fn focus_target(lay: &Layout, index: Option<usize>) -> Option<FocusTarget> {
    let index = index?;
    match lay.actions.get(index) {
        Some((action, _)) => Some(FocusTarget::Action(*action)),
        None if index == lay.actions.len() => Some(FocusTarget::Autostart),
        None => None,
    }
}

/// Dosuwa treść tak, by fokusowany kafelek był widoczny (stopka jest zawsze widoczna).
fn reveal_focus(app: &mut App, lay: &Layout) {
    let Some(index) = app.focus.current() else {
        return;
    };
    let Some((_, rect)) = lay.actions.get(index) else {
        return;
    };
    let viewport = lay.viewport;
    let margin = 8.0;
    if rect.y() < viewport.y() + margin {
        app.scroll
            .on_scroll(rect.y() - viewport.y() - margin, viewport);
    } else if rect.bottom() > viewport.bottom() - margin {
        app.scroll
            .on_scroll(rect.bottom() - viewport.bottom() + margin, viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::LiveEnvironment;
    use crate::news::Notes;
    use libluna_render::TextEngine;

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

    fn rect_for(lay: &Layout, action: Action) -> Rect {
        lay.actions
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map(|(_, rect)| *rect)
            .expect("akcja w układzie")
    }

    #[test]
    fn live_session_has_installer_action() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(true), Size::new(980.0, 760.0), &theme, &text);
        assert!(lay
            .actions
            .iter()
            .any(|(action, _)| *action == Action::Install));
    }

    #[test]
    fn installed_system_hides_installer_action() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(false), Size::new(980.0, 760.0), &theme, &text);
        assert!(!lay
            .actions
            .iter()
            .any(|(action, _)| *action == Action::Install));
    }

    fn key(keysym: u32, shift: bool) -> Event {
        Event::Key(KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: libluna_core::Modifiers {
                shift,
                ..libluna_core::Modifiers::NONE
            },
            repeat: false,
        })
    }

    fn press(app: &mut App, keysym: u32, shift: bool) {
        handle_events(
            app,
            &[key(keysym, shift)],
            Size::new(980.0, 760.0),
            &Theme::light(),
            &TextEngine::system(),
        );
    }

    #[test]
    fn tab_cycles_actions_and_wraps_to_the_checkbox() {
        let mut app = app(false); // Store, Settings, Docs, Diagnostics + checkbox
        let actions = layout(
            &app,
            Size::new(980.0, 760.0),
            &Theme::light(),
            &TextEngine::system(),
        )
        .actions
        .len();
        press(&mut app, 0xff09, false);
        assert!(app.focus.is_focused(0));
        for _ in 0..actions {
            press(&mut app, 0xff09, false);
        }
        assert!(app.focus.is_focused(actions), "checkbox");
        press(&mut app, 0xff09, false);
        assert!(app.focus.is_focused(0));
    }

    #[test]
    fn shift_tab_starts_at_the_checkbox() {
        let mut app = app(false);
        let actions = layout(
            &app,
            Size::new(980.0, 760.0),
            &Theme::light(),
            &TextEngine::system(),
        )
        .actions
        .len();
        press(&mut app, 0xff09, true);
        assert!(app.focus.is_focused(actions));
    }

    #[test]
    fn enter_activates_the_focused_control() {
        let mut app = app(false);
        let before = app.dont_show_again.checked();
        press(&mut app, 0xff09, true); // fokus na checkboxie
        press(&mut app, 0xff0d, false);
        assert_ne!(app.dont_show_again.checked(), before);
    }

    #[test]
    fn losing_the_installer_clamps_focus() {
        let mut app = app(true); // Install, Store, Settings, Docs, Diagnostics + checkbox
        let theme = Theme::light();
        let text = TextEngine::system();
        let size = Size::new(980.0, 760.0);
        let actions = layout(&app, size, &theme, &text).actions.len();
        press(&mut app, 0xff09, true);
        assert!(app.focus.is_focused(actions));
        app.live.live = false;
        handle_events(&mut app, &[], size, &theme, &text);
        assert!(app.focus.is_focused(actions - 1));
        assert_eq!(app.focus.current(), Some(actions - 1));
    }

    #[test]
    fn wrapped_lines_respect_width() {
        let text = TextEngine::system();
        let lines = wrap_text(
            &text,
            "Luna is a calm, fast desktop built on a small immediate-mode toolkit.",
            14.0,
            400,
            120.0,
        );
        assert!(lines.len() > 1);
        for line in lines {
            assert!(text.measure(&line, 14.0, 400).width <= 121.0);
        }
    }

    #[test]
    fn quick_rows_have_actions() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(false), Size::new(980.0, 760.0), &theme, &text);
        for action in [Action::Store, Action::Settings, Action::Docs] {
            assert!(lay
                .actions
                .iter()
                .any(|(candidate, _)| *candidate == action));
        }
    }

    #[test]
    fn wide_layout_puts_tiles_in_one_row() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(false), Size::new(980.0, 760.0), &theme, &text);
        assert!(lay.wide);
        let store = rect_for(&lay, Action::Store);
        let settings = rect_for(&lay, Action::Settings);
        let docs = rect_for(&lay, Action::Docs);
        assert!((store.y() - settings.y()).abs() < 0.5);
        assert!((store.y() - docs.y()).abs() < 0.5);
        assert!(store.x() < settings.x() && settings.x() < docs.x());
        assert!(store.width() > 200.0);
    }

    #[test]
    fn narrow_layout_stacks_tiles() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(false), Size::new(600.0, 760.0), &theme, &text);
        assert!(!lay.wide);
        let store = rect_for(&lay, Action::Store);
        let settings = rect_for(&lay, Action::Settings);
        let docs = rect_for(&lay, Action::Docs);
        assert!(settings.y() >= store.bottom() - 0.5);
        assert!(docs.y() >= settings.bottom() - 0.5);
        assert!((store.x() - settings.x()).abs() < 0.5);
    }

    #[test]
    fn autostart_checkbox_sits_in_footer_with_margin() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let lay = layout(&app(false), Size::new(980.0, 760.0), &theme, &text);
        assert!(lay.autostart.width() > 0.0);
        assert!(lay.autostart.y() >= lay.footer.y());
        assert!(lay.autostart.bottom() <= lay.footer.bottom());
        // Checkbox nigdy nie dotyka prawej krawędzi okna.
        assert!(lay.autostart.right() <= lay.footer.right() - PAD + 0.5);
        assert!(lay.autostart.right() > lay.footer.right() - PAD - 600.0);
    }

    #[test]
    fn clicking_checkbox_toggles_dont_show_again() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let mut app = app(false);
        let lay = layout(&app, Size::new(980.0, 760.0), &theme, &text);
        let point = lay.autostart.center();
        handle_click(&mut app, &lay, &theme, point);
        assert!(app.dont_show_again.checked());
        handle_click(&mut app, &lay, &theme, point);
        assert!(!app.dont_show_again.checked());
    }
}
