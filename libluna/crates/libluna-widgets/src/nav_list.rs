//! `NavList` — navigation menu (sections + selectable items) for a sidebar.
//!
//! Immediate widget. Items are selectable; section headers act as captions.
//! Labels are provided by the application (already translated) — the widget does not know i18n.

use libluna_core::style::weight;
use libluna_core::{IconTheme, Point, Rect, Theme};
use libluna_render::TextLayout;

use crate::ctx::PaintCtx;
use crate::icon::{paint_icon, paint_icon_themed, IconName};

/// Shortens a label to `max_w` with an ellipsis, preserving font weight.
///
/// Shortens a label to `max_w` with an ellipsis, keeping the font weight.
fn ellipsize_label(
    text: &str,
    max_w: f64,
    size: f64,
    weight: u16,
    engine: &dyn TextLayout,
) -> String {
    if max_w <= 0.0 || engine.measure(text, size, weight).width <= max_w {
        return text.to_owned();
    }
    let dots_w = engine.measure("…", size, weight).width;
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        if engine.measure(&probe, size, weight).width + dots_w > max_w {
            break;
        }
        out = probe;
    }
    out.push('…');
    out
}

/// Navigation menu element.
#[derive(Debug, Clone)]
pub enum NavEntry {
    /// Section header (not clickable).
    Section(String),
    /// Thin divider between groups of items (not clickable).
    Separator,
    /// Selectable item.
    Item(String),
}

/// Row laid out in the list rectangle (result of [`NavList::rows`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavRow {
    /// Index of the element in [`NavList::entries`].
    pub entry: usize,
    /// Row rectangle.
    pub rect: Rect,
    /// Whether the item is selectable (and therefore clickable).
    pub selectable: bool,
}

/// Navigation menu.
#[derive(Debug, Clone, Default)]
pub struct NavList {
    entries: Vec<NavEntry>,
    icons: Vec<Option<IconName>>,
    selected: Option<usize>,
    hovered: Option<usize>,
    /// Force monochromatic icons (e.g. in application sidebars).
    monochrome: bool,
    /// Draw the selected item as an accent-filled pill with on-accent text.
    accent_selection: bool,
    /// Optional custom item height (defaults to `theme.metrics.nav.item_h`).
    item_h: Option<f64>,
}

impl NavList {
    pub fn new(entries: Vec<NavEntry>) -> Self {
        Self {
            entries,
            icons: Vec::new(),
            selected: None,
            hovered: None,
            monochrome: false,
            accent_selection: false,
            item_h: None,
        }
    }

    /// Draws the selected row as a rounded accent pill (settings-style sidebar).
    pub fn accent_selection(mut self, on: bool) -> Self {
        self.accent_selection = on;
        self
    }

    /// Overrides the item row height (logical pixels).
    pub fn item_height(mut self, height: f64) -> Self {
        self.item_h = Some(height.max(16.0));
        self
    }

    fn resolved_item_height(&self, theme: &Theme) -> f64 {
        self.item_h.unwrap_or(theme.metrics.nav.item_h)
    }

    fn separator_height(&self, theme: &Theme) -> f64 {
        (theme.metrics.nav.section_h * 0.5).clamp(10.0, 18.0)
    }

    /// Draws row icons as monochromatic symbols, regardless of
    /// the global icon set. Used by application sidebars.
    pub fn monochrome(mut self, on: bool) -> Self {
        self.monochrome = on;
        self
    }

    /// Sets row icons (index matches [`NavList::entries`]).
    /// Items without an icon keep a dot as before.
    pub fn set_icons(&mut self, mut icons: Vec<Option<IconName>>) {
        icons.resize(self.entries.len(), None);
        self.icons = icons;
    }

    pub fn entries(&self) -> &[NavEntry] {
        &self.entries
    }

    /// Index of the selected item (or `None`).
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_label(&self) -> Option<&str> {
        match self.selected.and_then(|i| self.entries.get(i)) {
            Some(NavEntry::Item(label)) => Some(label),
            _ => None,
        }
    }

    /// Sets the selection; ignores indices pointing to section headers.
    pub fn set_selected(&mut self, index: Option<usize>) {
        self.selected = match index {
            Some(i) if matches!(self.entries.get(i), Some(NavEntry::Item(_))) => Some(i),
            _ => None,
        };
    }

    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = hovered;
    }

    /// Height needed for the whole list (logical pixels).
    pub fn height(&self, theme: &Theme) -> f64 {
        let m = theme.metrics.nav;
        let body: f64 = self
            .entries
            .iter()
            .map(|e| match e {
                NavEntry::Section(_) => m.section_h,
                NavEntry::Separator => self.separator_height(theme),
                NavEntry::Item(_) => self.resolved_item_height(theme),
            })
            .sum();
        m.pad_v + body + m.pad_v
    }

    /// Lays out rows from the top of `rect`.
    pub fn rows(&self, rect: Rect, theme: &Theme) -> Vec<NavRow> {
        let m = theme.metrics.nav;
        let mut rows = Vec::with_capacity(self.entries.len());
        let mut y = rect.y() + m.pad_v;
        for (i, entry) in self.entries.iter().enumerate() {
            let (h, selectable) = match entry {
                NavEntry::Section(_) => (m.section_h, false),
                NavEntry::Separator => (self.separator_height(theme), false),
                NavEntry::Item(_) => (self.resolved_item_height(theme), true),
            };
            rows.push(NavRow {
                entry: i,
                rect: Rect::from_xywh(rect.x(), y, rect.width(), h),
                selectable,
            });
            y += h;
        }
        rows
    }

    /// Index of the selectable item under point `p` (headers return `None`).
    pub fn index_at(&self, rect: Rect, p: Point, theme: &Theme) -> Option<usize> {
        self.rows(rect, theme)
            .into_iter()
            .find(|row| row.selectable && row.rect.contains(p))
            .map(|row| row.entry)
    }

    /// Handles a click: sets the selection. Returns `true` if the selection changed.
    pub fn click_at(&mut self, rect: Rect, p: Point, theme: &Theme) -> bool {
        match self.index_at(rect, p, theme) {
            Some(i) if self.selected != Some(i) => {
                self.selected = Some(i);
                true
            }
            _ => false,
        }
    }

    /// Draws the list in the rectangle `rect`.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let radius = theme.radius;
        let colors = theme.colors;
        let caption = theme.typography.caption.size;
        let body = theme.typography.body.size;
        let pad_x = theme.metrics.nav.pad_x;

        for row in self.rows(rect, ctx.theme) {
            match &self.entries[row.entry] {
                NavEntry::Section(title) => {
                    ctx.label_left(
                        row.rect.x() + pad_x + 8.0,
                        row.rect.center().y,
                        title,
                        caption,
                        weight::BOLD,
                        colors.dim_text,
                    );
                }
                NavEntry::Separator => {
                    let line = Rect::from_xywh(
                        row.rect.x() + pad_x + 8.0,
                        row.rect.center().y,
                        (row.rect.width() - 2.0 * (pad_x + 8.0)).max(0.0),
                        1.0,
                    );
                    ctx.scene.fill_rect(line, colors.border.scale_alpha(0.7));
                }
                NavEntry::Item(label) => {
                    let accent_selected = self.accent_selection && self.selected == Some(row.entry);
                    let item = if accent_selected {
                        Rect::from_xywh(
                            row.rect.x() + pad_x * 0.5,
                            row.rect.y() + 1.0,
                            (row.rect.width() - pad_x).max(0.0),
                            (row.rect.height() - 2.0).max(0.0),
                        )
                    } else {
                        Rect::from_xywh(
                            row.rect.x() + pad_x,
                            row.rect.y(),
                            (row.rect.width() - 2.0 * pad_x).max(0.0),
                            row.rect.height(),
                        )
                    };
                    let selected = self.selected == Some(row.entry);
                    if accent_selected {
                        ctx.scene
                            .fill_rounded_rect(item, theme.radius.medium, colors.accent);
                    } else if selected || self.hovered == Some(row.entry) {
                        ctx.scene
                            .fill_rounded_rect(item, radius.small, colors.shade);
                    }
                    let icon = self.icons.get(row.entry).copied().flatten();
                    let content_pad = if accent_selected { 10.0 } else { 6.0 };
                    let label_x = if let Some(icon) = icon {
                        let icon_rect = Rect::from_xywh(
                            item.x() + content_pad,
                            item.center().y - 9.0,
                            18.0,
                            18.0,
                        );
                        let color = if accent_selected {
                            colors.accent_fg
                        } else if selected {
                            colors.accent
                        } else {
                            colors.text.scale_alpha(0.86)
                        };
                        if self.monochrome {
                            paint_icon_themed(ctx, icon, icon_rect, color, IconTheme::Monochrome);
                        } else {
                            paint_icon(ctx, icon, icon_rect, color);
                        }
                        item.x() + content_pad + 24.0
                    } else {
                        let dot = Rect::from_xywh(item.x() + 8.0, item.center().y - 4.0, 8.0, 8.0);
                        let dot_color = if accent_selected {
                            colors.accent_fg
                        } else if selected {
                            colors.accent
                        } else {
                            colors.dim_text
                        };
                        ctx.scene.fill_rounded_rect(dot, 4.0, dot_color);
                        item.x() + 26.0
                    };

                    let fg = if accent_selected {
                        colors.accent_fg
                    } else {
                        colors.text
                    };
                    let weight = if selected {
                        weight::MEDIUM
                    } else {
                        weight::NORMAL
                    };
                    // Sidebar labels used to be clipped mid-glyph ("bezpieczeństw");
                    // ellipsize them so long translations stay readable.
                    //
                    // Etykiety boczne ucinały się w środku literału
                    // („bezpieczeństw”); dodajemy wielokropek.
                    let avail = (item.right() - label_x - 6.0).max(0.0);
                    let label = ellipsize_label(label, avail, body, weight, ctx.text);
                    ctx.label_left(label_x, item.center().y, &label, body, weight, fg);
                }
            }
        }
    }

    /// Sets highlighting based on the pointer position (convenient in `PointerMotion`).
    pub fn hover_at(&mut self, rect: Rect, p: Option<Point>, theme: &Theme) {
        self.hovered = p.and_then(|p| self.index_at(rect, p, theme));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> NavList {
        NavList::new(vec![
            NavEntry::Item("Overview".into()),
            NavEntry::Item("Account".into()),
            NavEntry::Section("Advanced".into()),
            NavEntry::Item("Network".into()),
        ])
    }

    fn area() -> Rect {
        Rect::from_xywh(0.0, 0.0, 200.0, 400.0)
    }

    #[test]
    fn rows_have_expected_heights() {
        let theme = Theme::light();
        let m = theme.metrics.nav;
        let l = list();
        let rows = l.rows(area(), &theme);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].rect.height(), m.item_h);
        assert!(!rows[2].selectable);
        assert_eq!(
            l.height(&theme),
            m.pad_v * 2.0 + 3.0 * m.item_h + m.section_h
        );
    }

    #[test]
    fn index_at_skips_sections() {
        let theme = Theme::light();
        let l = list();
        let rows = l.rows(area(), &theme);
        // Środek nagłówka sekcji → brak trafienia.
        let section_p = rows[2].rect.center();
        assert_eq!(l.index_at(area(), section_p, &theme), None);
        // Środek pierwszej pozycji → trafienie w indeks 0.
        assert_eq!(l.index_at(area(), rows[0].rect.center(), &theme), Some(0));
    }

    #[test]
    fn click_sets_selection_and_reports_change() {
        let theme = Theme::light();
        let mut l = list();
        let rows = l.rows(area(), &theme);
        assert!(l.click_at(area(), rows[3].rect.center(), &theme));
        assert_eq!(l.selected(), Some(3));
        assert_eq!(l.selected_label(), Some("Network"));
        assert!(!l.click_at(area(), rows[3].rect.center(), &theme));
    }

    #[test]
    fn cannot_select_a_section() {
        let mut l = list();
        l.set_selected(Some(2));
        assert_eq!(l.selected(), None);
    }

    #[test]
    fn icons_align_with_entries_and_pad_missing() {
        let mut l = list();
        l.set_icons(vec![Some(IconName::Home), None, Some(IconName::Archive)]);
        assert_eq!(l.icons.len(), 4);
        assert_eq!(l.icons[0], Some(IconName::Home));
        assert_eq!(l.icons[2], Some(IconName::Archive));
        assert_eq!(l.icons[3], None);
    }
}
