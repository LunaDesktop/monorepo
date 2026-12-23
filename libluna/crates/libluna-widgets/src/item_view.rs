//! `ItemView` — item view (files/directories) in **grid** or **list** mode.
//!
//! Immediate widget: it holds the list of items, display mode, selection and highlight.
//! The application calls [`ItemView::paint`], [`ItemView::index_at`] / [`ItemView::click_at`] and
//! [`ItemView::slot_rect`] (e.g. for drawing captions). Geometry comes from theme tokens
//! ([`ItemViewMetrics`](libluna_core::ItemViewMetrics)).

use libluna_core::style::weight;
use libluna_core::{Color, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::display::ellipsize;
use crate::hover::hover_fill;
use crate::icon::{self, IconName};

/// Kind of item (affects the icon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemKind {
    Folder,
    #[default]
    File,
    Image,
    Audio,
    Video,
    Archive,
    Document,
    Code,
    Text,
}

/// Single item (file/directory).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub label: String,
    /// Short annotation (e.g. type or size).
    pub detail: Option<String>,
    pub kind: ItemKind,
}

impl Item {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            kind: ItemKind::File,
        }
    }

    pub fn folder(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: None,
            kind: ItemKind::Folder,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn kind(mut self, kind: ItemKind) -> Self {
        self.kind = kind;
        self
    }
}

/// Presentation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

/// Item view.
#[derive(Debug, Clone, Default)]
pub struct ItemView {
    items: Vec<Item>,
    mode: ViewMode,
    /// “Primary” selection (anchor for Shift+click and keyboard).
    selected: Option<usize>,
    /// All selected items (ascending, without duplicates).
    selected_set: Vec<usize>,
    hovered: Option<usize>,
    scroll: f64,
}

impl ItemView {
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
        self.selected = None;
        self.selected_set.clear();
        self.scroll = 0.0;
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: ViewMode) {
        self.mode = mode;
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            ViewMode::List => ViewMode::Grid,
            ViewMode::Grid => ViewMode::List,
        };
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// All selected indices (ascending).
    pub fn selected_indices(&self) -> &[usize] {
        &self.selected_set
    }

    pub fn is_selected(&self, i: usize) -> bool {
        self.selected_set.binary_search(&i).is_ok()
    }

    pub fn set_selected(&mut self, selected: Option<usize>) {
        self.selected = selected;
        self.selected_set.clear();
        if let Some(i) = selected {
            self.selected_set.push(i);
        }
    }

    /// Adds/removes an item from the selection (Ctrl+click); it becomes the anchor.
    pub fn toggle_selected(&mut self, i: usize) {
        match self.selected_set.binary_search(&i) {
            Ok(pos) => {
                self.selected_set.remove(pos);
            }
            Err(pos) => self.selected_set.insert(pos, i),
        }
        self.selected = Some(i);
    }

    /// Selects the range from the anchor to `to` (Shift+click).
    pub fn select_range(&mut self, to: usize) {
        let from = self.selected.unwrap_or(to);
        let (a, b) = if from <= to { (from, to) } else { (to, from) };
        self.selected_set = (a..=b).collect();
        self.selected = Some(to);
    }

    /// Replaces the whole selection with `indices` (sorted, deduplicated, out of range
    /// entries ignored). The last selected item becomes the anchor.
    pub fn set_selection<I>(&mut self, indices: I)
    where
        I: IntoIterator<Item = usize>,
    {
        let mut set: Vec<usize> = indices
            .into_iter()
            .filter(|index| *index < self.items.len())
            .collect();
        set.sort_unstable();
        set.dedup();
        self.selected = set.last().copied();
        self.selected_set = set;
    }

    pub fn select_all(&mut self) {
        self.selected_set = (0..self.items.len()).collect();
        self.selected = self.items.len().checked_sub(1);
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selected_set.clear();
    }

    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = hovered;
    }

    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    pub fn scroll(&self) -> f64 {
        self.scroll
    }

    pub fn set_scroll(&mut self, scroll: f64) {
        self.scroll = scroll.max(0.0);
    }

    /// Number of columns in grid mode for the given width.
    pub fn columns(&self, rect: Rect, theme: &Theme) -> usize {
        let m = theme.metrics.itemview;
        if m.tile_w + m.gap <= 0.0 {
            return 1;
        }
        (((rect.width() + m.gap) / (m.tile_w + m.gap)).floor() as usize).max(1)
    }

    /// Height of the entire content for the given width (for clamping scrolling).
    pub fn content_height(&self, rect: Rect, theme: &Theme) -> f64 {
        let m = theme.metrics.itemview;
        if self.items.is_empty() {
            return 0.0;
        }
        match self.mode {
            ViewMode::Grid => {
                let cols = self.columns(rect, theme);
                let rows = self.items.len().div_ceil(cols);
                rows as f64 * (m.tile_h + m.gap) - m.gap
            }
            ViewMode::List => self.items.len() as f64 * m.row_h,
        }
    }

    /// Maximum scroll (0 when everything fits).
    pub fn max_scroll(&self, rect: Rect, theme: &Theme) -> f64 {
        (self.content_height(rect, theme) - rect.height()).max(0.0)
    }

    /// Clamps the scroll to the allowed range.
    pub fn clamp_scroll(&mut self, rect: Rect, theme: &Theme) {
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(rect, theme));
    }

    /// Rectangle of item `i` (taking mode and scroll into account).
    pub fn slot_rect(&self, rect: Rect, i: usize, theme: &Theme) -> Rect {
        let m = theme.metrics.itemview;
        match self.mode {
            ViewMode::Grid => {
                let cols = self.columns(rect, theme);
                let col = i % cols;
                let row = i / cols;
                Rect::from_xywh(
                    rect.x() + col as f64 * (m.tile_w + m.gap),
                    rect.y() + row as f64 * (m.tile_h + m.gap) - self.scroll,
                    m.tile_w,
                    m.tile_h,
                )
            }
            ViewMode::List => Rect::from_xywh(
                rect.x(),
                rect.y() + i as f64 * m.row_h - self.scroll,
                rect.width(),
                m.row_h,
            ),
        }
    }

    /// Index of the item under point `p` (only if the hit is in the visible area).
    pub fn index_at(&self, rect: Rect, p: Point, theme: &Theme) -> Option<usize> {
        if !rect.contains(p) {
            return None;
        }
        (0..self.items.len()).find(|i| self.slot_rect(rect, *i, theme).contains(p))
    }

    /// Selects the item under point `p`; returns its index.
    pub fn click_at(&mut self, rect: Rect, p: Point, theme: &Theme) -> Option<usize> {
        let i = self.index_at(rect, p, theme)?;
        self.set_selected(Some(i));
        Some(i)
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let m = theme.metrics.itemview;
        let colors = theme.colors;
        let body = theme.typography.body.size;
        let caption = theme.typography.caption.size;

        ctx.scene.push_clip(rect);
        for (i, item) in self.items.iter().enumerate() {
            let s = self.slot_rect(rect, i, &theme);
            // Wirtualizacja: elementy poza widokiem nie generują komend rysowania.
            // Bez tego katalog z tysiącami plików zamulał każdą klatkę.
            if s.bottom() <= rect.y() || s.y() >= rect.bottom() {
                continue;
            }
            let selected = self.is_selected(i);
            let highlight = Rect::from_xywh(
                s.x() + 4.0,
                s.y() + 2.0,
                (s.width() - 8.0).max(0.0),
                (s.height() - 4.0).max(0.0),
            );
            if selected {
                ctx.scene.fill_rounded_rect(
                    highlight,
                    theme.radius.small,
                    colors.accent.scale_alpha(0.18),
                );
                ctx.scene.stroke_rounded_rect(
                    highlight,
                    theme.radius.small,
                    1.0,
                    colors.accent.scale_alpha(0.35),
                );
            } else if self.hovered == Some(i) {
                ctx.scene
                    .fill_rounded_rect(highlight, theme.radius.small, hover_fill(&theme));
            }

            match self.mode {
                ViewMode::Grid => {
                    // Odstępy skalują się z wysokością kafelka, więc mniejszy zoom
                    // (zmniejszone `tile_h`/`icon`) nadal mieści ikonę, nazwę i opis.
                    let top = (s.height() * 0.105).max(4.0);
                    let ib =
                        Rect::from_xywh(s.center().x - m.icon / 2.0, s.y() + top, m.icon, m.icon);
                    draw_icon(ctx, item.kind, ib, colors.accent, colors.dim_text);
                    // Etykieta nie może wychodzić poza kafelek — inaczej długie nazwy
                    // nachodzą na sąsiednie kafelki i przestają być czytelne.
                    let max_w = (s.width() - 2.0 * theme.spacing.sm).max(1.0);
                    let label = ellipsize(&item.label, max_w, body, ctx.text);
                    let label_y = ib.bottom() + (s.height() * 0.158).max(6.0);
                    ctx.label_center(
                        s.center().x,
                        label_y,
                        &label,
                        body,
                        weight::NORMAL,
                        colors.text,
                    );
                    if let Some(detail) = &item.detail {
                        let detail = ellipsize(detail, max_w, caption, ctx.text);
                        let detail_y = (s.bottom() - (s.height() * 0.105).max(5.0))
                            .max(label_y + caption * 0.9);
                        ctx.label_center(
                            s.center().x,
                            detail_y,
                            &detail,
                            caption,
                            weight::NORMAL,
                            colors.dim_text,
                        );
                    }
                }
                ViewMode::List => {
                    let ib =
                        Rect::from_xywh(s.x() + 12.0, s.center().y - m.icon / 2.0, m.icon, m.icon);
                    draw_icon(ctx, item.kind, ib, colors.accent, colors.dim_text);
                    let tx = ib.right() + 12.0;
                    let detail_w = item
                        .detail
                        .as_ref()
                        .map(|d| ctx.text.measure(d, caption, weight::NORMAL).width + 12.0)
                        .unwrap_or(0.0);
                    let max_w = (s.right() - 12.0 - tx - detail_w).max(1.0);
                    let label = ellipsize(&item.label, max_w, body, ctx.text);
                    ctx.label_left(tx, s.center().y, &label, body, weight::NORMAL, colors.text);
                    if let Some(detail) = &item.detail {
                        let detail =
                            ellipsize(detail, (s.width() * 0.35).max(40.0), caption, ctx.text);
                        ctx.label_right(
                            s.right() - 12.0,
                            s.center().y,
                            &detail,
                            caption,
                            weight::NORMAL,
                            colors.dim_text,
                        );
                    }
                }
            }
        }
        ctx.scene.pop_clip();
    }
}

fn draw_icon(ctx: &mut PaintCtx, kind: ItemKind, box_: Rect, folder: Color, file: Color) {
    match kind {
        ItemKind::Folder => icon::folder(ctx, folder, box_),
        ItemKind::File => icon::file(ctx, file, box_),
        ItemKind::Image => icon::paint_icon(ctx, IconName::Image, box_, file),
        ItemKind::Audio => icon::paint_icon(ctx, IconName::Music, box_, file),
        ItemKind::Video => icon::paint_icon(ctx, IconName::Video, box_, file),
        ItemKind::Archive => icon::paint_icon(ctx, IconName::Archive, box_, file),
        ItemKind::Document => icon::paint_icon(ctx, IconName::Document, box_, file),
        ItemKind::Code => icon::paint_icon(ctx, IconName::Code, box_, file),
        ItemKind::Text => icon::paint_icon(ctx, IconName::Document, box_, file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        vec![
            Item::folder("Projekty"),
            Item::new("Raport").detail("PDF"),
            Item::new("Notatki").detail("TXT"),
            Item::new("Budżet").detail("XLSX"),
        ]
    }

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 400.0, 200.0)
    }

    #[test]
    fn set_selection_sorts_deduplicates_and_ignores_out_of_range() {
        let mut v = ItemView::new(items());
        v.set_selection([3, 1, 3, 99]);
        assert_eq!(v.selected_indices(), &[1, 3]);
        assert_eq!(v.selected(), Some(3));
    }

    #[test]
    fn grid_columns_and_slots() {
        let theme = Theme::light();
        let mut v = ItemView::new(items());
        v.set_mode(ViewMode::Grid);
        // (400 + 12) / (100 + 12) = 3 kolumny.
        assert_eq!(v.columns(rect(), &theme), 3);
        let a = v.slot_rect(rect(), 0, &theme);
        let b = v.slot_rect(rect(), 1, &theme);
        assert!(b.x() > a.x());
        let d = v.slot_rect(rect(), 3, &theme); // 4. element → 2. rząd
        assert!(d.y() > a.y());
    }

    #[test]
    fn multi_selection_toggle_range_and_all() {
        let mut v = ItemView::new(items());
        v.set_selected(Some(1));
        assert!(v.is_selected(1));
        v.toggle_selected(3);
        assert_eq!(v.selected_indices(), &[1, 3]);
        v.toggle_selected(1);
        assert_eq!(v.selected_indices(), &[3]);
        v.set_selected(Some(1));
        v.select_range(3);
        assert_eq!(v.selected_indices(), &[1, 2, 3]);
        v.select_all();
        assert_eq!(v.selected_indices().len(), 4);
        v.clear_selection();
        assert!(v.selected_indices().is_empty());
    }

    #[test]
    fn list_slots_stack_vertically() {
        let theme = Theme::light();
        let v = ItemView::new(items());
        let r0 = v.slot_rect(rect(), 0, &theme);
        let r1 = v.slot_rect(rect(), 1, &theme);
        assert_eq!(r0.x(), r1.x());
        assert!((r1.y() - r0.y() - theme.metrics.itemview.row_h).abs() < 1e-9);
    }

    #[test]
    fn click_selects_item() {
        let theme = Theme::light();
        let mut v = ItemView::new(items());
        let center = v.slot_rect(rect(), 2, &theme).center();
        assert_eq!(v.click_at(rect(), center, &theme), Some(2));
        assert_eq!(v.selected(), Some(2));
        // Klik poza widokiem nic nie robi.
        assert_eq!(v.click_at(rect(), Point::new(1000.0, 1000.0), &theme), None);
    }

    #[test]
    fn toggle_mode_switches() {
        let mut v = ItemView::new(items());
        assert_eq!(v.mode(), ViewMode::List);
        v.toggle_mode();
        assert_eq!(v.mode(), ViewMode::Grid);
    }

    #[test]
    fn scroll_is_clamped_to_content() {
        let theme = Theme::light();
        let mut v = ItemView::new(items());
        let short = Rect::from_xywh(0.0, 0.0, 400.0, 100.0);
        v.set_scroll(9999.0);
        v.clamp_scroll(short, &theme);
        assert!(v.scroll() <= v.max_scroll(short, &theme) + 1e-9);
    }
}
