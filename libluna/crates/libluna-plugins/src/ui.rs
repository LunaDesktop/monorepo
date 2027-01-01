//! Shared painting for plugin widgets and the full-size detail window.
//!
//! libLuna owns the look of plugins: compact cards in the panel/popups, full
//! cards on the desktop and the detail window opened by clicking a widget
//! (`luna-plugin-view`). Plugins only return content; every colour, radius and
//! spacing comes from the active [`Theme`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use libluna_core::style::{weight, Appearance};
use libluna_core::{Color, IconTheme, Point, Rect, Size, Theme};
use libluna_render::{decode_svg, wallpaper::decode_png, ImageData};
use libluna_widgets::{paint_icon_themed, IconName, PaintCtx};

use crate::prefs::WidgetStyle;
use crate::runtime::{
    DetailRow, DetailSection, RenderedDetail, RenderedWidget, WidgetItem, WidgetView,
};

/// Cached plugin asset entry (bounded, avoids per-frame `canonicalize`/`stat` storms).
struct CachedAsset {
    canonical: PathBuf,
    mtime: Option<SystemTime>,
    checked_at: Instant,
    image: Option<Arc<ImageData>>,
}

const ASSET_CACHE_CAP: usize = 256;
const ASSET_REVALIDATE: Duration = Duration::from_secs(5);

/// Cache of decoded `assets/img/*` files keyed by `(plugin_dir, relative, tint_key)`.
static ASSET_CACHE: OnceLock<Mutex<HashMap<(PathBuf, String, u32), CachedAsset>>> = OnceLock::new();

/// Minimal panel thickness; the desktop host keeps widgets clear of the bar.
pub const PANEL_CLEARANCE: f64 = 48.0;
const STACK_WIDTH: f64 = 300.0;
const STACK_PAD: f64 = 12.0;
const STACK_GAP: f64 = 8.0;
const MAX_WIDGETS: usize = 4;
/// Maximum width of the detail column in the plugin window.
const DETAIL_MAX_WIDTH: f64 = 760.0;

fn load_asset(plugin_dir: &Path, relative: &str) -> Option<Arc<ImageData>> {
    load_asset_tinted(plugin_dir, relative, None)
}

/// Loads an image; `tint` recolours its alpha mask with one colour (theme
/// accent) so plugin icons keep libLuna's visual language.
fn load_asset_tinted(
    plugin_dir: &Path,
    relative: &str,
    tint: Option<Color>,
) -> Option<Arc<ImageData>> {
    if !crate::valid_relative_path(relative) {
        return None;
    }
    let tint_key = tint
        .map(|color| {
            let [r, g, b, a] = color.to_rgba8();
            u32::from_be_bytes([r, g, b, a]).max(1)
        })
        .unwrap_or(0);
    let key = (plugin_dir.to_path_buf(), relative.to_owned(), tint_key);
    let cache = ASSET_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();
    if let Ok(mut map) = cache.lock() {
        if let Some(entry) = map.get_mut(&key) {
            if now.duration_since(entry.checked_at) < ASSET_REVALIDATE {
                return entry.image.clone();
            }
            let mtime = std::fs::metadata(&entry.canonical)
                .ok()
                .and_then(|meta| meta.modified().ok());
            entry.checked_at = now;
            if mtime == entry.mtime {
                return entry.image.clone();
            }
        }
    }

    let root = plugin_dir.canonicalize().ok()?;
    let canonical = plugin_dir.join(relative).canonicalize().ok()?;
    if !canonical.starts_with(&root) || !canonical.is_file() {
        return None;
    }
    let mtime = std::fs::metadata(&canonical)
        .ok()
        .and_then(|meta| meta.modified().ok());
    let bytes = std::fs::read(&canonical).ok()?;
    let ext = canonical
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let decoded = match ext.as_str() {
        "png" => decode_png(&bytes),
        "svg" => decode_svg(&bytes, 96, 96),
        _ => None,
    }
    .map(|image| {
        let image = match tint {
            Some(color) => tint_image(image, color),
            None => image,
        };
        Arc::new(image)
    });
    if let Ok(mut map) = cache.lock() {
        if map.len() >= ASSET_CACHE_CAP && !map.contains_key(&key) {
            if let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, entry)| entry.checked_at)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            }
        }
        map.insert(
            key,
            CachedAsset {
                canonical,
                mtime,
                checked_at: now,
                image: decoded.clone(),
            },
        );
    }
    decoded
}

fn tint_image(image: ImageData, tint: Color) -> ImageData {
    let [tr, tg, tb, ta] = tint.to_rgba8();
    let mut rgba = image.rgba;
    for pixel in rgba.chunks_exact_mut(4) {
        let source_alpha = u32::from(pixel[3]);
        let tint_alpha = u32::from(ta);
        let alpha = source_alpha * tint_alpha / 255;
        pixel[0] = (u32::from(tr) * alpha / 255) as u8;
        pixel[1] = (u32::from(tg) * alpha / 255) as u8;
        pixel[2] = (u32::from(tb) * alpha / 255) as u8;
        pixel[3] = alpha as u8;
    }
    ImageData::new(image.width, image.height, rgba)
}

fn effective_accent(style: &WidgetStyle, theme: &Theme) -> Color {
    style
        .accent_override()
        .and_then(parse_hex)
        .unwrap_or(theme.colors.accent)
}

fn parse_hex(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::from_rgba8(r, g, b, 255))
}

// ── Widget card metrics ─────────────────────────────────────────────────────

/// Measurements shared by card height calculation and painting.
struct CardMetrics {
    pad_x: f64,
    pad_y: f64,
    radius: f64,
    leading: f64,
    leading_gap: f64,
    title: f64,
    title_gap: f64,
    subtitle: f64,
    body: f64,
    body_gap: f64,
    body_bottom: f64,
    items_gap: f64,
    item_h: f64,
    item_gap: f64,
    item_pad_x: f64,
    item_icon: f64,
    item_gap_inner: f64,
    item_text: f64,
    hero: f64,
    progress_h: f64,
    progress_gap: f64,
    min_height: f64,
}

impl CardMetrics {
    fn for_style(compact: bool) -> Self {
        if compact {
            Self {
                pad_x: 14.0,
                pad_y: 12.0,
                radius: 18.0,
                leading: 28.0,
                leading_gap: 10.0,
                title: 14.0,
                title_gap: 2.0,
                subtitle: 11.5,
                body: 13.5,
                body_gap: 7.0,
                body_bottom: 6.0,
                items_gap: 8.0,
                item_h: 28.0,
                item_gap: 5.0,
                item_pad_x: 8.0,
                item_icon: 16.0,
                item_gap_inner: 7.0,
                item_text: 11.5,
                hero: 52.0,
                progress_h: 6.0,
                progress_gap: 8.0,
                min_height: 54.0,
            }
        } else {
            Self {
                pad_x: 18.0,
                pad_y: 16.0,
                radius: 22.0,
                leading: 36.0,
                leading_gap: 12.0,
                title: 15.5,
                title_gap: 3.0,
                subtitle: 12.5,
                body: 15.5,
                body_gap: 9.0,
                body_bottom: 8.0,
                items_gap: 10.0,
                item_h: 34.0,
                item_gap: 6.0,
                item_pad_x: 10.0,
                item_icon: 18.0,
                item_gap_inner: 9.0,
                item_text: 12.5,
                hero: 68.0,
                progress_h: 8.0,
                progress_gap: 10.0,
                min_height: 62.0,
            }
        }
    }

    fn header_height(&self, view: &WidgetView) -> f64 {
        let title = self.title
            + if view.title.is_empty() && view.subtitle.is_empty() {
                0.0
            } else {
                self.title_gap
            };
        let text = title
            + if view.subtitle.is_empty() {
                0.0
            } else {
                self.subtitle + 2.0
            };
        text.max(self.leading)
    }

    fn body_height(&self, view: &WidgetView) -> f64 {
        if !view.body.is_empty() || view.error.is_some() {
            self.body_gap + self.body * 1.2 + self.body_bottom
        } else {
            0.0
        }
    }

    fn items_height(&self, view: &WidgetView) -> f64 {
        let count = view.items.len().min(6) as f64;
        if count > 0.0 {
            self.items_gap + count * self.item_h + (count - 1.0).max(0.0) * self.item_gap
        } else {
            0.0
        }
    }

    fn progress_height(&self, view: &WidgetView) -> f64 {
        if view.progress.is_some() {
            self.progress_gap + self.progress_h
        } else {
            0.0
        }
    }

    fn height(&self, view: &WidgetView) -> f64 {
        let header = self.header_height(view);
        let body = self.body_height(view);
        let top = header + body;
        let hero_extra = match view.image {
            Some(_) if self.hero > top => self.hero - top,
            _ => 0.0,
        };
        let height = self.pad_y * 2.0
            + top
            + hero_extra
            + self.items_height(view)
            + self.progress_height(view);
        height.max(self.min_height)
    }
}

/// Height of one widget card (without y position).
pub fn widget_height(view: &WidgetView) -> f64 {
    widget_height_styled(view, false)
}

/// Height of one widget card, optionally in compact mode.
pub fn widget_height_styled(view: &WidgetView, compact: bool) -> f64 {
    CardMetrics::for_style(compact).height(view)
}

// ── Card surfaces ───────────────────────────────────────────────────────────

/// Card surface shared by desktop widgets and the detail window. Uses the same
/// `libluna_widgets::paint_glass_card` helper as apps and widgets, so plugins
/// match libLuna: plain `card_bg` + border on the standard theme, and the glass
/// shadow/rim only when the active theme enables `effects.glass`.
fn paint_card_surface(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    libluna_widgets::paint_glass_card(ctx, rect, radius);
}

/// Recognizable leading badge drawn by libLuna from the semantic `icon` hint.
fn paint_semantic_badge(ctx: &mut PaintCtx, hint: &str, rect: Rect, accent: Color, fg: Color) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5;
    ctx.scene
        .fill_circle(center, radius * 1.16, accent.with_alpha(0.16));
    ctx.scene.fill_circle(center, radius, accent);
    let inner = Rect::from_xywh(
        rect.x() + rect.width() * 0.24,
        rect.y() + rect.height() * 0.24,
        rect.width() * 0.52,
        rect.height() * 0.52,
    );
    let glyph = fg.with_alpha(0.96);
    let hint = hint.trim().to_ascii_lowercase();
    match hint.as_str() {
        "weather" => {
            let w = inner.width();
            let h = inner.height();
            let cx = inner.center().x;
            let cy = inner.center().y;
            ctx.scene
                .fill_circle(Point::new(cx - w * 0.22, cy + h * 0.08), w * 0.21, glyph);
            ctx.scene
                .fill_circle(Point::new(cx, cy - h * 0.08), w * 0.27, glyph);
            ctx.scene
                .fill_circle(Point::new(cx + w * 0.22, cy + h * 0.08), w * 0.21, glyph);
            ctx.scene.fill_rounded_rect(
                Rect::from_xywh(cx - w * 0.38, cy + h * 0.02, w * 0.76, h * 0.26),
                h * 0.13,
                glyph,
            );
        }
        "wind" | "air-quality" | "air" => {
            let w = inner.width();
            let h = inner.height();
            for (index, fraction) in [0.22, 0.5, 0.78].iter().enumerate() {
                let y = inner.y() + h * fraction;
                let start = inner.x() + w * 0.06;
                let end = if index == 1 {
                    inner.right() - w * 0.06
                } else {
                    inner.x() + w * 0.88
                };
                ctx.scene.stroke_line(
                    Point::new(start, y),
                    Point::new(end, y),
                    (w * 0.14).max(1.5),
                    glyph,
                );
            }
        }
        _ => {
            let icon = match hint.as_str() {
                "clock" => IconName::Clock,
                "terminal" => IconName::Terminal,
                "music" => IconName::Music,
                "bell" | "notifications" => IconName::Bell,
                "settings" => IconName::Settings,
                "globe" | "network" | "connect" => IconName::Globe,
                "chat" | "message" => IconName::Chat,
                "link" | "share" => IconName::Share,
                "system" | "resources" | "cpu" | "memory" => IconName::Memory,
                "disk" | "storage" => IconName::Archive,
                "currency" | "money" | "rates" => IconName::Calculator,
                _ => IconName::Component,
            };
            paint_icon_themed(ctx, icon, inner, glyph, IconTheme::Monochrome);
        }
    }
}

fn paint_hero(ctx: &mut PaintCtx, rect: Rect, image: Arc<ImageData>, _accent: Color) {
    ctx.scene.image(rect, image);
}

fn paint_widget(ctx: &mut PaintCtx, rect: Rect, widget: &RenderedWidget) {
    let t = ctx.theme;
    let metrics = CardMetrics::for_style(widget.style.compact);
    let accent = effective_accent(&widget.style, t);
    paint_card_surface(ctx, rect, metrics.radius);

    let content_x = rect.x() + metrics.pad_x;
    let content_right = rect.right() - metrics.pad_x;
    let content_w = (content_right - content_x).max(0.0);
    let hero = widget
        .view
        .image
        .as_deref()
        .and_then(|relative| load_asset(&widget.dir, relative));
    let hero_space = if hero.is_some() {
        metrics.hero + 8.0
    } else {
        0.0
    };
    let leading_x = content_x;
    let title_x = content_x + metrics.leading + metrics.leading_gap;
    let text_right = (content_right - hero_space).max(title_x + 20.0);
    let title = if widget.view.title.trim().is_empty() {
        widget.name.as_str()
    } else {
        widget.view.title.as_str()
    };

    let mut y = rect.y() + metrics.pad_y;
    let header_top = y;
    let header_h = metrics.header_height(&widget.view);
    ctx.label_left_fit(
        title_x,
        header_top + metrics.title * 0.55,
        title,
        metrics.title,
        weight::BOLD,
        t.colors.text,
        (text_right - title_x).max(0.0),
    );
    if !widget.view.subtitle.is_empty() {
        ctx.label_left_fit(
            title_x,
            header_top + metrics.title + metrics.title_gap + metrics.subtitle * 0.55,
            &widget.view.subtitle,
            metrics.subtitle,
            weight::NORMAL,
            t.colors.dim_text,
            (text_right - title_x).max(0.0),
        );
    }
    paint_semantic_badge(
        ctx,
        &widget.view.icon,
        Rect::from_xywh(
            leading_x,
            header_top + (header_h - metrics.leading).max(0.0) * 0.5,
            metrics.leading,
            metrics.leading,
        ),
        accent,
        t.colors.accent_fg,
    );
    y += header_h;

    if let Some(image) = hero {
        let image_rect = Rect::from_xywh(
            content_right - metrics.hero,
            rect.y() + metrics.pad_y - 1.0,
            metrics.hero,
            metrics.hero,
        );
        paint_hero(ctx, image_rect, image, accent);
    }

    if let Some(error) = &widget.view.error {
        y += metrics.body_gap;
        let body_h = metrics.body * 1.2;
        let rect_box = Rect::from_xywh(content_x, y, content_w, body_h);
        ctx.scene
            .fill_rounded_rect(rect_box, 10.0, t.colors.error.with_alpha(0.12));
        ctx.label_left_fit(
            content_x + 10.0,
            y + body_h * 0.5,
            error,
            metrics.body * 0.86,
            weight::MEDIUM,
            t.colors.error,
            (content_w - 20.0).max(0.0),
        );
        y += body_h + metrics.body_bottom;
    } else if !widget.view.body.is_empty() {
        y += metrics.body_gap;
        let body_size = metrics.body;
        ctx.label_left_fit(
            content_x,
            y + body_size * 0.62,
            &widget.view.body,
            body_size,
            weight::BOLD,
            t.colors.text,
            (text_right - content_x).max(0.0),
        );
        y += body_size * 1.2 + metrics.body_bottom;
    }

    if !widget.view.items.is_empty() {
        y += metrics.items_gap;
        let row_radius = (metrics.item_h * 0.38).min(12.0);
        for item in widget.view.items.iter().take(6) {
            let row = Rect::from_xywh(content_x, y, content_w, metrics.item_h);
            let row_fill = if matches!(t.appearance, Appearance::Dark) {
                Color::WHITE.with_alpha(0.045)
            } else {
                Color::BLACK.with_alpha(0.035)
            };
            ctx.scene.fill_rounded_rect(row, row_radius, row_fill);
            paint_item(ctx, &widget.dir, row, item, &metrics, accent);
            y += metrics.item_h + metrics.item_gap;
        }
    }

    if let Some(progress) = widget.view.progress {
        let track = Rect::from_xywh(
            content_x,
            rect.bottom() - metrics.pad_y - metrics.progress_h,
            content_w,
            metrics.progress_h,
        );
        ctx.scene
            .fill_rounded_rect(track, metrics.progress_h * 0.5, t.colors.shade);
        let fill_w = (track.width() * f64::from(progress.clamp(0.0, 1.0))).max(0.0);
        if fill_w > 0.0 {
            let fill = Rect::from_xywh(
                track.x(),
                track.y(),
                fill_w.max(metrics.progress_h),
                track.height(),
            );
            ctx.scene
                .fill_rounded_rect(fill, metrics.progress_h * 0.5, accent);
        }
    }
}

fn paint_item(
    ctx: &mut PaintCtx,
    plugin_dir: &Path,
    row: Rect,
    item: &WidgetItem,
    metrics: &CardMetrics,
    accent: Color,
) {
    let t = ctx.theme;
    let center_y = row.center().y;
    let inner_x = row.x() + metrics.item_pad_x;
    let inner_right = row.right() - metrics.item_pad_x;
    let mut label_x = inner_x;
    if let Some(icon) = item
        .icon
        .as_deref()
        .and_then(|relative| load_asset_tinted(plugin_dir, relative, Some(accent)))
    {
        let size = metrics.item_icon;
        let icon_rect = Rect::from_xywh(inner_x, center_y - size * 0.5, size, size);
        ctx.scene.image(icon_rect, icon);
        label_x = inner_x + size + metrics.item_gap_inner;
    }
    let available = (inner_right - label_x).max(0.0);
    let value_size = metrics.item_text;
    let value_width = if item.value.is_empty() {
        0.0
    } else {
        ctx.measure(&item.value, value_size, weight::BOLD)
            .min(available * 0.58)
            .max(36.0)
    };
    if !item.label.is_empty() {
        let label_w = (available - value_width - 8.0).max(0.0);
        ctx.label_left_fit(
            label_x,
            center_y,
            &item.label,
            value_size,
            weight::MEDIUM,
            t.colors.dim_text,
            label_w,
        );
    }
    if !item.value.is_empty() {
        ctx.label_right_fit(
            inner_right,
            center_y,
            &item.value,
            value_size,
            weight::BOLD,
            t.colors.text,
            value_width,
        );
    }
}

// ── Stacks and desktop placement ────────────────────────────────────────────

/// Paint widgets in a vertical stack within `rect`; returns the used height.
pub fn paint_stack(ctx: &mut PaintCtx, rect: Rect, widgets: &[RenderedWidget]) -> f64 {
    let mut y = rect.y();
    let mut used = 0.0;
    for widget in widgets.iter().take(MAX_WIDGETS) {
        let height = widget_height_styled(&widget.view, widget.style.compact);
        if y + height > rect.bottom() + 0.5 {
            break;
        }
        let card = Rect::from_xywh(rect.x(), y, rect.width(), height);
        paint_widget(ctx, card, widget);
        y += height + STACK_GAP;
        used = y - rect.y();
    }
    used
}

fn popup_stack_rect(popup: Rect, bounds: Size) -> Option<Rect> {
    let right_x = popup.right() + 10.0;
    let left_x = popup.x() - STACK_WIDTH - 10.0;
    let x = if right_x + STACK_WIDTH <= bounds.width - 8.0 {
        right_x
    } else if left_x >= 8.0 {
        left_x
    } else {
        return None;
    };
    let available_h = (bounds.height - popup.y() - 8.0).max(0.0);
    Some(Rect::from_xywh(x, popup.y(), STACK_WIDTH, available_h))
}

fn stack_rects(area: Rect, widgets: &[RenderedWidget]) -> Vec<Rect> {
    let mut y = area.y();
    let mut rects = Vec::new();
    for widget in widgets.iter().take(MAX_WIDGETS) {
        let height = widget_height_styled(&widget.view, widget.style.compact);
        if y + height > area.bottom() + 0.5 {
            break;
        }
        rects.push(Rect::from_xywh(area.x(), y, area.width(), height));
        y += height + STACK_GAP;
    }
    rects
}

/// Rectangles of widgets attached to a popup (`popup-calendar`, `popup-settings`),
/// in the same order as `widgets` (empty when the cards do not fit beside it).
pub fn popup_stack_rects(popup: Rect, bounds: Size, widgets: &[RenderedWidget]) -> Vec<Rect> {
    if widgets.is_empty() {
        return Vec::new();
    }
    match popup_stack_rect(popup, bounds) {
        Some(area) => stack_rects(area, widgets),
        None => Vec::new(),
    }
}

/// Paint widgets attached to a popup (`popup-calendar`, `popup-settings`).
///
/// Cards appear to the right of the popup when there is room, otherwise to the
/// left; if neither side fits, they are hidden rather than covering the popup.
pub fn paint_popup_stack(
    ctx: &mut PaintCtx,
    popup: Rect,
    bounds: Size,
    widgets: &[RenderedWidget],
) {
    let Some(area) = popup_stack_rect(popup, bounds) else {
        return;
    };
    paint_stack(ctx, area, widgets);
}

/// Usable desktop area (excluding the panel clearance).
pub fn desktop_work_area(bounds: Size, panel_on_bottom: bool) -> Rect {
    let top = if panel_on_bottom {
        STACK_PAD
    } else {
        PANEL_CLEARANCE
    };
    let bottom = if panel_on_bottom {
        bounds.height - PANEL_CLEARANCE
    } else {
        bounds.height - STACK_PAD
    };
    Rect::from_xywh(0.0, top, bounds.width.max(1.0), (bottom - top).max(1.0))
}

fn desktop_widget_width(bounds: Size) -> f64 {
    STACK_WIDTH.min((bounds.width - 2.0 * STACK_PAD).max(120.0))
}

/// Minimum gap kept between two desktop plugin widgets.
const WIDGET_GAP: f64 = STACK_GAP;

fn rects_overlap_with_gap(a: Rect, b: Rect, gap: f64) -> bool {
    a.x() < b.right() + gap
        && a.right() + gap > b.x()
        && a.y() < b.bottom() + gap
        && a.bottom() + gap > b.y()
}

fn horizontally_close(a: Rect, b: Rect, gap: f64) -> bool {
    a.x() < b.right() + gap && a.right() + gap > b.x()
}

/// Moves `desired` to the nearest free spot so plugin widgets never cover each
/// other (saved position, drag or default stack): tries downward, then upward
/// and finally scans the work area from the top.
fn resolve_widget_collision(desired: Rect, placed: &[Rect], area: Rect, gap: f64) -> Rect {
    let collides = |rect: Rect| {
        placed
            .iter()
            .any(|other| rects_overlap_with_gap(rect, *other, gap))
    };
    if !collides(desired) {
        return desired;
    }
    let x = desired.x();
    let w = desired.width();
    let h = desired.height();
    let sort_asc = |mut values: Vec<f64>| {
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        values
    };
    let neighbours: Vec<&Rect> = placed
        .iter()
        .filter(|other| horizontally_close(desired, **other, gap))
        .collect();

    // 1. Slide down below the blocking widget(s).
    let mut down = vec![desired.y()];
    down.extend(neighbours.iter().map(|other| other.bottom() + gap));
    for y in sort_asc(down) {
        if y < area.y() - 0.5 {
            continue;
        }
        let candidate = Rect::from_xywh(x, y, w, h);
        if candidate.bottom() > area.bottom() + 0.5 {
            continue;
        }
        if !collides(candidate) {
            return candidate;
        }
    }

    // 2. Slide up above the blocking widget(s).
    let mut up: Vec<f64> = neighbours.iter().map(|other| other.y() - gap - h).collect();
    up.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    for y in up {
        if y < area.y() - 0.5 {
            continue;
        }
        let candidate = Rect::from_xywh(x, y, w, h);
        if candidate.bottom() > area.bottom() + 0.5 {
            continue;
        }
        if !collides(candidate) {
            return candidate;
        }
    }

    // 3. Last resort: scan the same column from the top of the work area.
    let step = (gap * 2.0).max(12.0);
    let mut y = area.y();
    while y + h <= area.bottom() + 0.5 {
        let candidate = Rect::from_xywh(x, y, w, h);
        if !collides(candidate) {
            return candidate;
        }
        y += step;
    }
    desired
}

/// Rectangles for desktop widgets. Widgets with a saved position use normalized
/// coordinates (`0..1`) of the usable work area; the rest stack on the right.
pub fn desktop_widget_rects(
    bounds: Size,
    widgets: &[RenderedWidget],
    panel_on_bottom: bool,
    positions: &HashMap<String, (f64, f64)>,
    dragging: Option<(&str, Point)>,
) -> Vec<Rect> {
    let area = desktop_work_area(bounds, panel_on_bottom);
    let width = desktop_widget_width(bounds);
    let mut rects = Vec::with_capacity(widgets.len().min(MAX_WIDGETS));
    let mut stack_x = (bounds.width - width - STACK_PAD).max(0.0);
    let mut stack_y = area.y();
    let mut placed: Vec<Rect> = Vec::with_capacity(widgets.len().min(MAX_WIDGETS));
    for widget in widgets.iter().take(MAX_WIDGETS) {
        let height = widget_height_styled(&widget.view, widget.style.compact);
        let mut stacked = false;
        let desired = if dragging.is_some_and(|(id, _)| id == widget.plugin_id) {
            let point = dragging.map(|(_, point)| point).unwrap_or_default();
            let x = point.x.clamp(0.0, (bounds.width - width).max(0.0));
            let y = point
                .y
                .clamp(area.y(), (area.bottom() - height).max(area.y()));
            Rect::from_xywh(x, y, width, height)
        } else if let Some((fx, fy)) = positions.get(&widget.plugin_id).copied() {
            let usable_x = (bounds.width - width).max(0.0);
            let usable_y = (area.bottom() - height - area.y()).max(0.0);
            let x = fx.clamp(0.0, 1.0) * usable_x;
            let y = area.y() + fy.clamp(0.0, 1.0) * usable_y;
            Rect::from_xywh(x, y, width, height)
        } else {
            // Gdy stos nie mieści się w pionie (mały ekran, np. 1024×768),
            // dokładamy kolumnę w lewo zamiast wypychać widgety poza ekran.
            if stack_y + height > area.bottom() + 0.5 && stack_x - (width + STACK_GAP) >= STACK_PAD
            {
                stack_x -= width + STACK_GAP;
                stack_y = area.y();
            }
            let x = stack_x;
            let y = stack_y;
            stacked = true;
            stack_y += height + STACK_GAP;
            Rect::from_xywh(x, y, width, height)
        };
        // Widgets must never hide under each other: resolve collisions with the
        // rectangles already placed (saved spots, drag preview and default stack).
        let rect = resolve_widget_collision(desired, &placed, area, WIDGET_GAP);
        if stacked && rect.y() > desired.y() && rect.x() == desired.x() {
            stack_y = rect.bottom() + STACK_GAP;
        }
        placed.push(rect);
        rects.push(rect);
    }
    rects
}

/// Paint desktop widgets at explicit rectangles (supports user positioning).
pub fn paint_desktop_widgets(ctx: &mut PaintCtx, widgets: &[RenderedWidget], rects: &[Rect]) {
    for (widget, rect) in widgets.iter().take(MAX_WIDGETS).zip(rects.iter().copied()) {
        paint_widget(ctx, rect, widget);
    }
}

/// Paint desktop widgets on the right edge of the screen.
pub fn paint_desktop_stack(
    ctx: &mut PaintCtx,
    bounds: Size,
    widgets: &[RenderedWidget],
    panel_on_bottom: bool,
) {
    if widgets.is_empty() {
        return;
    }
    let rects = desktop_widget_rects(bounds, widgets, panel_on_bottom, &HashMap::new(), None);
    paint_desktop_widgets(ctx, widgets, &rects);
}

// ── Detail view ─────────────────────────────────────────────────────────────

const DETAIL_PAD: f64 = 24.0;
const HERO_H: f64 = 156.0;
const HERO_PROGRESS_EXTRA: f64 = 14.0;
const METRIC_GAP: f64 = 10.0;
const METRIC_H: f64 = 64.0;
const SECTION_GAP: f64 = 18.0;
const SECTION_HEADER_H: f64 = 30.0;
const DETAIL_ROW_H: f64 = 58.0;
const DETAIL_ROW_PAD: f64 = 6.0;

fn detail_columns(width: f64) -> usize {
    if width >= 660.0 {
        3
    } else if width >= 380.0 {
        2
    } else {
        1
    }
}

fn detail_hero_height(detail: &RenderedDetail) -> f64 {
    HERO_H
        + if detail.view.progress.is_some() {
            HERO_PROGRESS_EXTRA
        } else {
            0.0
        }
}

fn detail_metric_rows(detail: &RenderedDetail, width: f64) -> usize {
    let count = detail.view.items.len().min(9);
    if count == 0 {
        return 0;
    }
    count.div_ceil(detail_columns(width))
}

fn detail_sections(detail: &RenderedDetail) -> impl Iterator<Item = &DetailSection> {
    detail
        .view
        .sections
        .iter()
        .filter(|section| !section.rows.is_empty())
}

/// Total height of the detail column (hero + metric tiles + sections).
pub fn detail_height(detail: &RenderedDetail, width: f64) -> f64 {
    let mut height = DETAIL_PAD + detail_hero_height(detail);
    let metric_rows = detail_metric_rows(detail, width);
    if metric_rows > 0 {
        height += 14.0 + metric_rows as f64 * METRIC_H + (metric_rows - 1) as f64 * METRIC_GAP;
    }
    for section in detail_sections(detail) {
        height += SECTION_GAP + SECTION_HEADER_H;
        height += DETAIL_ROW_PAD * 2.0 + section.rows.len() as f64 * DETAIL_ROW_H;
    }
    height + DETAIL_PAD + 8.0
}

fn paint_detail_surface(ctx: &mut PaintCtx, rect: Rect, radius: f64, _accent: Option<Color>) {
    paint_card_surface(ctx, rect, radius);
}

fn paint_detail_hero(ctx: &mut PaintCtx, rect: Rect, detail: &RenderedDetail, accent: Color) {
    let t = ctx.theme;
    paint_detail_surface(ctx, rect, 22.0, Some(accent));
    let image = detail
        .view
        .image
        .as_deref()
        .and_then(|relative| load_asset(&detail.dir, relative));
    let pad = 22.0;
    let hero_size = 104.0;
    let hero_space = if image.is_some() {
        hero_size + 18.0
    } else {
        0.0
    };
    let left_x = rect.x() + pad;
    let text_right = (rect.right() - pad - hero_space).max(left_x + 60.0);
    let badge = 40.0;
    let title_x = left_x + badge + 12.0;
    let title = if detail.view.title.trim().is_empty() {
        detail.name.as_str()
    } else {
        detail.view.title.as_str()
    };
    paint_semantic_badge(
        ctx,
        &detail.view.icon,
        Rect::from_xywh(left_x, rect.y() + pad, badge, badge),
        accent,
        t.colors.accent_fg,
    );
    ctx.label_left_fit(
        title_x,
        rect.y() + pad + 13.0,
        title,
        18.0,
        weight::BOLD,
        t.colors.text,
        (text_right - title_x).max(0.0),
    );
    if !detail.view.subtitle.is_empty() {
        ctx.label_left_fit(
            title_x,
            rect.y() + pad + 33.0,
            &detail.view.subtitle,
            12.5,
            weight::NORMAL,
            t.colors.dim_text,
            (text_right - title_x).max(0.0),
        );
    }
    if let Some(image) = image {
        let image_rect = Rect::from_xywh(
            rect.right() - pad - hero_size,
            rect.y() + (rect.height() - hero_size) * 0.5 - 4.0,
            hero_size,
            hero_size,
        );
        paint_hero(ctx, image_rect, image, accent);
    }
    let body_top = rect.y() + pad + badge + 18.0;
    let body_width = (text_right - left_x).max(0.0);
    if let Some(error) = &detail.view.error {
        ctx.label_left_fit(
            left_x,
            body_top + 12.0,
            error,
            15.0,
            weight::MEDIUM,
            t.colors.error,
            (rect.width() - pad * 2.0).max(0.0),
        );
    } else if !detail.view.body.is_empty() {
        let (headline, tagline) = match detail.view.body.split_once(" · ") {
            Some((headline, tagline)) => (headline, Some(tagline)),
            None => (detail.view.body.as_str(), None),
        };
        ctx.label_left_fit(
            left_x,
            body_top + 14.0,
            headline,
            if tagline.is_some() { 30.0 } else { 24.0 },
            weight::BOLD,
            t.colors.text,
            body_width,
        );
        if let Some(tagline) = tagline {
            ctx.label_left_fit(
                left_x,
                body_top + 42.0,
                tagline,
                13.5,
                weight::NORMAL,
                t.colors.dim_text,
                body_width,
            );
        }
    }
    if let Some(progress) = detail.view.progress {
        let track = Rect::from_xywh(
            rect.x() + pad,
            rect.bottom() - pad + 2.0,
            (rect.width() - pad * 2.0).max(0.0),
            6.0,
        );
        ctx.scene.fill_rounded_rect(track, 3.0, t.colors.shade);
        let fill_w = (track.width() * f64::from(progress.clamp(0.0, 1.0))).max(0.0);
        if fill_w > 0.0 {
            let fill = Rect::from_xywh(track.x(), track.y(), fill_w.max(6.0), track.height());
            ctx.scene.fill_rounded_rect(fill, 3.0, accent);
        }
    }
}

fn paint_detail_metric(
    ctx: &mut PaintCtx,
    rect: Rect,
    item: &WidgetItem,
    plugin_dir: &Path,
    accent: Color,
) {
    let t = ctx.theme;
    paint_detail_surface(ctx, rect, 14.0, None);
    let chip = Rect::from_xywh(rect.x() + 12.0, rect.center().y - 15.0, 30.0, 30.0);
    ctx.scene
        .fill_rounded_rect(chip, 9.0, accent.with_alpha(0.15));
    if let Some(icon) = item
        .icon
        .as_deref()
        .and_then(|relative| load_asset_tinted(plugin_dir, relative, Some(accent)))
    {
        let size = 18.0;
        ctx.scene.image(
            Rect::from_xywh(
                chip.center().x - size * 0.5,
                chip.center().y - size * 0.5,
                size,
                size,
            ),
            icon,
        );
    }
    let text_x = chip.right() + 10.0;
    let text_right = rect.right() - 12.0;
    if item.label.is_empty() {
        ctx.label_left_fit(
            text_x,
            rect.center().y,
            &item.value,
            15.0,
            weight::BOLD,
            t.colors.text,
            (text_right - text_x).max(0.0),
        );
    } else {
        ctx.label_left_fit(
            text_x,
            rect.y() + 23.0,
            &item.label,
            11.5,
            weight::MEDIUM,
            t.colors.dim_text,
            (text_right - text_x).max(0.0),
        );
        ctx.label_left_fit(
            text_x,
            rect.y() + 42.0,
            &item.value,
            14.5,
            weight::BOLD,
            t.colors.text,
            (text_right - text_x).max(0.0),
        );
    }
}

fn paint_detail_row(
    ctx: &mut PaintCtx,
    rect: Rect,
    row: &DetailRow,
    plugin_dir: &Path,
    accent: Color,
) {
    let t = ctx.theme;
    let row_w = rect.width();
    let chip = Rect::from_xywh(rect.x() + 14.0, rect.center().y - 17.0, 34.0, 34.0);
    if let Some(icon) = row
        .icon
        .as_deref()
        .and_then(|relative| load_asset_tinted(plugin_dir, relative, Some(accent)))
    {
        ctx.scene
            .fill_rounded_rect(chip, 10.0, accent.with_alpha(0.13));
        let size = 20.0;
        ctx.scene.image(
            Rect::from_xywh(
                chip.center().x - size * 0.5,
                chip.center().y - size * 0.5,
                size,
                size,
            ),
            icon,
        );
    }
    let label_x = chip.right() + 12.0;
    let right = rect.right() - 16.0;
    let value_w = if row.value.is_empty() {
        0.0
    } else {
        ctx.measure(&row.value, 14.0, weight::BOLD)
            .min(row_w * 0.42)
            .max(42.0)
    };
    let label_w = (right - label_x - value_w - 10.0).max(0.0);
    let center_y = rect.center().y;
    if row.detail.is_empty() {
        ctx.label_left_fit(
            label_x,
            center_y,
            &row.label,
            14.0,
            weight::BOLD,
            t.colors.text,
            label_w,
        );
    } else {
        ctx.label_left_fit(
            label_x,
            center_y - 9.0,
            &row.label,
            14.0,
            weight::BOLD,
            t.colors.text,
            label_w,
        );
        ctx.label_left_fit(
            label_x,
            center_y + 10.0,
            &row.detail,
            11.5,
            weight::NORMAL,
            t.colors.dim_text,
            label_w,
        );
    }
    if !row.value.is_empty() {
        ctx.label_right_fit(
            right,
            center_y,
            &row.value,
            14.0,
            weight::BOLD,
            t.colors.text,
            value_w,
        );
    }
}

/// Paints the full-size detail view inside `viewport` (clipped, scrolled) and
/// returns the total content height.
pub fn paint_detail(
    ctx: &mut PaintCtx,
    viewport: Rect,
    detail: &RenderedDetail,
    scroll: f64,
) -> f64 {
    let t = ctx.theme;
    let width = viewport.width().min(DETAIL_MAX_WIDTH);
    let x = viewport.x() + ((viewport.width() - width) * 0.5).max(0.0);
    let total = detail_height(detail, width);
    let accent = effective_accent(&detail.style, t);
    ctx.scene.push_clip(viewport);
    let mut y = viewport.y() - scroll + DETAIL_PAD;

    let view_top = viewport.y();
    let view_bottom = viewport.bottom();

    // Hero card.
    let hero_rect = Rect::from_xywh(x, y, width, detail_hero_height(detail));
    if hero_rect.bottom() >= view_top && hero_rect.y() <= view_bottom {
        paint_detail_hero(ctx, hero_rect, detail, accent);
    }
    y += hero_rect.height();

    // Metric tiles.
    let items = &detail.view.items;
    if !items.is_empty() {
        y += 14.0;
        let columns = detail_columns(width).min(items.len().max(1));
        let gap = METRIC_GAP;
        let tile_w = ((width - gap * (columns as f64 - 1.0)) / columns as f64).max(40.0);
        let count = items.len().min(9);
        for (index, item) in items.iter().take(9).enumerate() {
            let col = index % columns;
            let row = index / columns;
            let remaining = count - index;
            let tile = if col == 0 && remaining == 1 && columns > 1 {
                Rect::from_xywh(x, y + row as f64 * (METRIC_H + gap), width, METRIC_H)
            } else {
                Rect::from_xywh(
                    x + col as f64 * (tile_w + gap),
                    y + row as f64 * (METRIC_H + gap),
                    tile_w,
                    METRIC_H,
                )
            };
            if tile.bottom() >= view_top && tile.y() <= view_bottom {
                paint_detail_metric(ctx, tile, item, &detail.dir, accent);
            }
        }
        let rows = detail_metric_rows(detail, width);
        y += rows as f64 * METRIC_H + (rows.saturating_sub(1)) as f64 * gap;
    }

    // Sections with rows (forecasts, schedules, …).
    for section in detail_sections(detail) {
        y += SECTION_GAP;
        let header_visible = y + SECTION_HEADER_H >= view_top && y <= view_bottom;
        if header_visible {
            if !section.title.is_empty() {
                ctx.label_left(
                    x + 4.0,
                    y + 11.0,
                    &section.title,
                    15.0,
                    weight::BOLD,
                    t.colors.text,
                );
            }
            if !section.subtitle.is_empty() {
                ctx.label_right_fit(
                    x + width - 4.0,
                    y + 11.0,
                    &section.subtitle,
                    12.0,
                    weight::NORMAL,
                    t.colors.dim_text,
                    width * 0.45,
                );
            }
        }
        y += SECTION_HEADER_H;
        let card_h = DETAIL_ROW_PAD * 2.0 + section.rows.len() as f64 * DETAIL_ROW_H;
        let card = Rect::from_xywh(x, y, width, card_h);
        if card.bottom() >= view_top && card.y() <= view_bottom {
            paint_detail_surface(ctx, card, 18.0, None);
            let mut row_y = card.y() + DETAIL_ROW_PAD;
            for (index, row) in section.rows.iter().enumerate() {
                let row_rect = Rect::from_xywh(card.x(), row_y, card.width(), DETAIL_ROW_H);
                if row_rect.bottom() >= view_top && row_rect.y() <= view_bottom {
                    paint_detail_row(ctx, row_rect, row, &detail.dir, accent);
                    if index + 1 < section.rows.len() {
                        let sep_y = row_rect.bottom();
                        let shade = t.colors.border.scale_alpha(
                            if matches!(t.appearance, Appearance::Dark) {
                                1.6
                            } else {
                                1.2
                            },
                        );
                        ctx.scene.stroke_line(
                            Point::new(card.x() + 16.0, sep_y),
                            Point::new(card.right() - 16.0, sep_y),
                            1.0,
                            shade,
                        );
                    }
                }
                row_y += DETAIL_ROW_H;
            }
        }
        y += card_h;
    }

    ctx.scene.pop_clip();
    total
}

/// Convenience helper for hosts that paint the detail column width themselves.
pub fn detail_width(viewport: Rect) -> f64 {
    viewport.width().min(DETAIL_MAX_WIDTH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{DetailView, WidgetView};
    use libluna_render::{Scene, TextEngine};

    fn sample_widget() -> RenderedWidget {
        RenderedWidget {
            plugin_id: "weather".to_owned(),
            name: "Weather".to_owned(),
            description: String::new(),
            category: String::new(),
            dir: PathBuf::new(),
            view: WidgetView {
                title: "Pogoda".to_owned(),
                ..WidgetView::default()
            },
            style: WidgetStyle::default(),
        }
    }

    #[test]
    fn desktop_widget_layout_supports_saved_and_dragged_positions() {
        let widget = sample_widget();
        let bounds = Size::new(1280.0, 800.0);
        let default = desktop_widget_rects(
            bounds,
            std::slice::from_ref(&widget),
            true,
            &HashMap::new(),
            None,
        );
        assert!(default[0].x() > 900.0);
        let mut positions = HashMap::new();
        positions.insert("weather".to_owned(), (0.25, 0.5));
        let saved = desktop_widget_rects(
            bounds,
            std::slice::from_ref(&widget),
            true,
            &positions,
            None,
        );
        assert!(saved[0].x() > 0.0 && saved[0].x() < default[0].x());
        assert!(saved[0].y() > default[0].y());
        let dragged = desktop_widget_rects(
            bounds,
            std::slice::from_ref(&widget),
            true,
            &positions,
            Some(("weather", Point::new(-100.0, 2000.0))),
        );
        assert_eq!(dragged[0].x(), 0.0);
        assert!(dragged[0].bottom() <= bounds.height - PANEL_CLEARANCE + 1.0);
    }

    #[test]
    fn desktop_widgets_never_overlap_each_other() {
        let mut first = sample_widget();
        first.plugin_id = "first".to_owned();
        let mut second = sample_widget();
        second.plugin_id = "second".to_owned();
        second.view.items = vec![WidgetItem {
            label: "Row".to_owned(),
            value: "1".to_owned(),
            ..WidgetItem::default()
        }];
        let widgets = vec![first, second];
        let bounds = Size::new(1280.0, 800.0);
        // Two widgets saved at the same spot must be separated.
        let mut positions = HashMap::new();
        positions.insert("first".to_owned(), (0.5, 0.5));
        positions.insert("second".to_owned(), (0.5, 0.5));
        let rects = desktop_widget_rects(bounds, &widgets, true, &positions, None);
        assert_eq!(rects.len(), 2);
        assert!(
            !rects_overlap_with_gap(rects[0], rects[1], 1.0),
            "saved widgets overlap: {:?} / {:?}",
            rects[0],
            rects[1]
        );
        // Dragging one onto the other is pushed to a free spot as well.
        let dragged = desktop_widget_rects(
            bounds,
            &widgets,
            true,
            &positions,
            Some(("second", Point::new(rects[0].x(), rects[0].y()))),
        );
        assert!(!rects_overlap_with_gap(dragged[0], dragged[1], 1.0));
        // Default stack plus a saved widget in the same column cannot hide it.
        let mut positions = HashMap::new();
        positions.insert("first".to_owned(), (1.0, 0.0));
        let rects = desktop_widget_rects(bounds, &widgets, true, &positions, None);
        assert!(!rects_overlap_with_gap(rects[0], rects[1], 1.0));
    }

    #[test]
    fn desktop_stack_wraps_to_a_second_column_on_small_screens() {
        let mut widget = sample_widget();
        widget.view.items = (0..6)
            .map(|index| WidgetItem {
                label: format!("Row {index}"),
                value: "1".to_owned(),
                ..WidgetItem::default()
            })
            .collect();
        let widgets = vec![widget; 4];
        let bounds = Size::new(1024.0, 768.0);
        let rects = desktop_widget_rects(bounds, &widgets, true, &HashMap::new(), None);
        assert_eq!(rects.len(), 4);
        // Each rect starts inside the desktop work area and none hangs off-screen.
        for rect in &rects {
            assert!(rect.x() >= 0.0 && rect.right() <= bounds.width);
            assert!(rect.y() >= 0.0 && rect.bottom() <= bounds.height);
        }
        // At 1024×768 the stack cannot hold four tall cards in one column.
        assert!(rects.iter().any(|rect| rect.x() != rects[0].x()));
    }

    #[test]
    fn popup_stack_rects_align_with_widgets_for_hit_testing() {
        let widget = sample_widget();
        let popup = Rect::from_xywh(400.0, 60.0, 320.0, 420.0);
        let bounds = Size::new(1280.0, 800.0);
        let rects = popup_stack_rects(popup, bounds, std::slice::from_ref(&widget));
        assert_eq!(rects.len(), 1);
        assert!(rects[0].x() >= popup.right());
        let narrow = Size::new(600.0, 800.0);
        let popup_left = Rect::from_xywh(250.0, 60.0, 320.0, 420.0);
        // No room on either side in a 600 px viewport.
        assert!(popup_stack_rects(popup_left, narrow, std::slice::from_ref(&widget)).is_empty());
    }

    #[test]
    fn card_height_grows_with_items_and_compact_is_smaller() {
        let mut view = WidgetView {
            title: "Weather".to_owned(),
            subtitle: "Warszawa".to_owned(),
            body: "6°C · Clear".to_owned(),
            ..WidgetView::default()
        };
        let base = widget_height(&view);
        view.items.push(WidgetItem {
            label: "Wind".to_owned(),
            value: "10 km/h".to_owned(),
            ..WidgetItem::default()
        });
        assert!(widget_height(&view) > base);
        assert!(widget_height_styled(&view, true) < widget_height(&view));
    }

    #[test]
    fn detail_height_grows_with_sections_and_paints() {
        let detail = RenderedDetail {
            plugin_id: "weather".to_owned(),
            name: "Weather".to_owned(),
            description: "test".to_owned(),
            category: "Widgets".to_owned(),
            dir: PathBuf::new(),
            view: DetailView {
                title: "Pogoda".to_owned(),
                subtitle: "Warszawa".to_owned(),
                body: "6°C · Clear".to_owned(),
                items: vec![WidgetItem {
                    label: "Wind".to_owned(),
                    value: "10 km/h".to_owned(),
                    ..WidgetItem::default()
                }],
                sections: vec![DetailSection {
                    title: "Forecast".to_owned(),
                    subtitle: "7 days".to_owned(),
                    rows: vec![DetailRow {
                        label: "Mon".to_owned(),
                        value: "6° / 1°".to_owned(),
                        detail: "Cloudy".to_owned(),
                        ..DetailRow::default()
                    }],
                }],
                ..DetailView::default()
            },
            style: WidgetStyle::default(),
            refresh_secs: 900,
        };
        let base = detail_height(&detail, 472.0);
        let mut taller = detail.clone();
        taller.view.sections[0].rows.push(DetailRow {
            label: "Tue".to_owned(),
            value: "4° / 0°".to_owned(),
            ..DetailRow::default()
        });
        assert!(detail_height(&taller, 472.0) > base);

        let theme = Theme::light();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        let viewport = Rect::from_xywh(0.0, 0.0, 520.0, 700.0);
        let total = paint_detail(&mut ctx, viewport, &detail, 0.0);
        assert_eq!(total, base);
        assert!(!scene.is_empty());
    }

    #[test]
    fn loads_svg_assets_and_blocks_path_escape() {
        let dir = std::env::temp_dir().join(format!(
            "libluna-plugin-assets-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("assets/img")).unwrap();
        std::fs::write(
            dir.join("assets/img/sun.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><circle cx="16" cy="16" r="10" fill="#f6b93b"/></svg>"##,
        )
        .unwrap();
        let image = load_asset(&dir, "assets/img/sun.svg").expect("svg decoded");
        assert_eq!((image.width, image.height), (96, 96));
        assert!(load_asset(&dir, "../outside.svg").is_none());
        assert!(load_asset(&dir, "assets/img/missing.svg").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn weather_assets_decode_and_tint_with_theme_accent() {
        let plugin_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/weather");
        if !plugin_root.join("assets/img").is_dir() {
            return;
        }
        for name in [
            "clear.svg",
            "cloudy.svg",
            "rain.svg",
            "snow.svg",
            "storm.svg",
            "fog.svg",
            "unknown.svg",
            "humidity.svg",
            "wind.svg",
            "feels.svg",
            "pressure.svg",
            "uv.svg",
        ] {
            let relative = format!("assets/img/{name}");
            assert!(
                load_asset(&plugin_root, &relative).is_some(),
                "nie udało się zdekodować {name}"
            );
        }
        let accent = Color::from_rgba8(0x21, 0x90, 0xa4, 255);
        let tinted = load_asset_tinted(&plugin_root, "assets/img/humidity.svg", Some(accent))
            .expect("tinted icon");
        let pixel = tinted
            .rgba
            .chunks_exact(4)
            .find(|pixel| pixel[3] > 200)
            .expect("nieprzezroczysty piksel");
        assert!(pixel[1] > pixel[0], "tint powinien użyć akcentu motywu");
        assert!(pixel[3] > 0);
    }

    #[test]
    fn theme_is_used_for_accent_and_rejects_bad_hex() {
        let theme = Theme::dark();
        assert!(parse_hex("#ff00aa").is_some());
        assert!(parse_hex("ff00aa").is_none());
        assert!(parse_hex("#gg00aa").is_none());
        let style = WidgetStyle::default();
        assert_eq!(effective_accent(&style, &theme), theme.colors.accent);
        let mut overridden = WidgetStyle::default();
        overridden.accent = "#ff0000".to_owned();
        assert_eq!(
            effective_accent(&overridden, &theme),
            Color::from_rgba8(0xff, 0, 0, 255)
        );
    }
}
