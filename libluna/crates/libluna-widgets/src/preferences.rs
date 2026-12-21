//! `PreferencesGroup` / `PreferencesPage` — settings group and a page of groups.
//!
//! `PreferencesGroup` draws a title above a frame (like a "card") and returns the content area for rows
//! ([`Row`](crate::Row)). `PreferencesPage` lays out groups vertically with a gap and (optionally)
//! scrolls the whole thing — the application draws rows in the returned areas.

use libluna_core::style::weight;
use libluna_core::{Rect, Theme};

use crate::ctx::PaintCtx;

/// Settings group (title + frame with rows).
#[derive(Debug, Clone)]
pub struct PreferencesGroup {
    title: String,
}

impl PreferencesGroup {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Height of the group header (from metrics; zero for untitled groups).
    pub fn header_height(&self, theme: &Theme) -> f64 {
        if self.title.is_empty() {
            0.0
        } else {
            theme.metrics.group.header
        }
    }

    /// Rect of row `index` inside the group's content area.
    pub fn row_rect(content: Rect, index: usize, row_h: f64) -> Rect {
        Rect::from_xywh(
            content.x(),
            content.y() + index as f64 * row_h,
            content.width(),
            row_h,
        )
    }

    /// Rectangles for rows with individual heights (varying-height cards).
    pub fn row_rects(content: Rect, heights: &[f64]) -> Vec<Rect> {
        let mut y = content.y();
        heights
            .iter()
            .map(|height| {
                let rect = Rect::from_xywh(content.x(), y, content.width(), *height);
                y += *height;
                rect
            })
            .collect()
    }

    /// Draws the group title and frame; returns the content area (for rows).
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) -> Rect {
        let theme = *ctx.theme;
        let header = self.header_height(&theme);
        if header > 0.0 {
            ctx.label_left(
                rect.x() + theme.metrics.group.pad_x,
                rect.y() + header / 2.0,
                &self.title,
                theme.typography.caption.size,
                weight::BOLD,
                theme.colors.dim_text,
            );
        }
        let box_ = Rect::from_xywh(
            rect.x(),
            rect.y() + header,
            rect.width(),
            (rect.height() - header).max(0.0),
        );
        if crate::glass::enabled(&theme) {
            crate::glass::paint_panel_shadow(ctx, box_, theme.radius.large);
        }
        ctx.scene
            .fill_rounded_rect(box_, theme.radius.large, theme.colors.card_bg);
        ctx.scene
            .stroke_rounded_rect(box_, theme.radius.large, 1.0, theme.colors.border);
        if crate::glass::enabled(&theme) {
            crate::glass::paint_panel_edge(ctx, box_, theme.radius.large);
        }
        box_
    }
}

/// Row sizing for a group: a uniform count or explicit per-row heights.
#[derive(Debug, Clone)]
enum RowSpec {
    Count(usize),
    Heights(Vec<f64>),
}

/// Settings page: a vertical stack of groups.
#[derive(Debug, Clone, Default)]
pub struct PreferencesPage {
    groups: Vec<(PreferencesGroup, RowSpec)>,
}

impl PreferencesPage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a group with a number of rows of equal height (`row_h`).
    pub fn add(mut self, group: PreferencesGroup, rows: usize) -> Self {
        self.groups.push((group, RowSpec::Count(rows)));
        self
    }

    /// Adds a group whose rows have individual heights (cards, previews).
    pub fn add_sized(
        mut self,
        group: PreferencesGroup,
        heights: impl IntoIterator<Item = f64>,
    ) -> Self {
        self.groups
            .push((group, RowSpec::Heights(heights.into_iter().collect())));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Height of the entire content (with gaps between groups).
    pub fn content_height(&self, row_h: f64, theme: &Theme) -> f64 {
        let gap = theme.metrics.group.gap;
        let n = self.groups.len();
        if n == 0 {
            return 0.0;
        }
        let sum: f64 = self
            .groups
            .iter()
            .map(|(group, spec)| {
                let rows = match spec {
                    RowSpec::Count(count) => *count as f64 * row_h,
                    RowSpec::Heights(heights) => heights.iter().sum(),
                };
                group.header_height(theme) + rows
            })
            .sum();
        sum + gap * (n as f64 - 1.0)
    }

    /// Group frame rects (including headers) within `rect`.
    pub fn group_rects(&self, rect: Rect, row_h: f64, theme: &Theme) -> Vec<Rect> {
        let gap = theme.metrics.group.gap;
        let mut y = rect.y();
        let mut out = Vec::with_capacity(self.groups.len());
        for (group, spec) in &self.groups {
            let rows = match spec {
                RowSpec::Count(count) => *count as f64 * row_h,
                RowSpec::Heights(heights) => heights.iter().sum(),
            };
            let h = group.header_height(theme) + rows;
            out.push(Rect::from_xywh(rect.x(), y, rect.width(), h));
            y += h + gap;
        }
        out
    }

    /// Draws all groups; returns content areas (for rows), in group order.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, row_h: f64) -> Vec<Rect> {
        let theme = *ctx.theme;
        let gap = theme.metrics.group.gap;
        let mut out = Vec::with_capacity(self.groups.len());
        let mut y = rect.y();
        for (group, spec) in &self.groups {
            let rows = match spec {
                RowSpec::Count(count) => *count as f64 * row_h,
                RowSpec::Heights(heights) => heights.iter().sum(),
            };
            let h = group.header_height(&theme) + rows;
            let grect = Rect::from_xywh(rect.x(), y, rect.width(), h);
            out.push(group.paint(ctx, grect));
            y += h + gap;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_paint_returns_content_below_header() {
        let theme = Theme::light();
        let text = libluna_render::TextEngine::system();
        let mut scene = libluna_render::Scene::new();
        let mut ctx = PaintCtx {
            scene: &mut scene,
            theme: &theme,
            text: &text,
        };
        let group = PreferencesGroup::new("Wygląd");
        let rect = Rect::from_xywh(0.0, 0.0, 300.0, 200.0);
        let content = group.paint(&mut ctx, rect);
        assert_eq!(content.y(), rect.y() + theme.metrics.group.header);
        assert_eq!(content.width(), rect.width());
    }

    #[test]
    fn page_stacks_groups_with_gap() {
        let theme = Theme::light();
        let page = PreferencesPage::new()
            .add(PreferencesGroup::new("A"), 3)
            .add(PreferencesGroup::new("B"), 2);
        let rect = Rect::from_xywh(0.0, 0.0, 300.0, 500.0);
        let rects = page.group_rects(rect, 56.0, &theme);
        assert_eq!(rects.len(), 2);
        let a_h = theme.metrics.group.header + 3.0 * 56.0;
        assert!((rects[1].y() - (a_h + theme.metrics.group.gap)).abs() < 1e-9);
        assert!(
            (page.content_height(56.0, &theme)
                - (a_h + theme.metrics.group.header + 2.0 * 56.0 + theme.metrics.group.gap))
                .abs()
                < 1e-9
        );
    }
}
