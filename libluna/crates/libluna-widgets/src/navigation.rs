//! `NavigationView` / `NavigationSplitView` / `OverlaySplitView` / `Sidebar` — navigation.
//!
//! Layout and “chrome” helpers for navigation (like `AdwNavigationView` and split views):
//! they determine panel rectangles and draw the bar with a “back” button.

use libluna_core::{Insets, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::icon;

/// Navigation bar: “back” + title area + page content.
#[derive(Debug, Clone, Default)]
pub struct NavigationView {
    depth: usize,
}

impl NavigationView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stack depth (0 = main page).
    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn can_pop(&self) -> bool {
        self.depth > 0
    }

    pub fn push(&mut self) {
        self.depth += 1;
    }

    /// Pops a page; returns `true` if something was popped.
    pub fn pop(&mut self) -> bool {
        if self.depth > 0 {
            self.depth -= 1;
            true
        } else {
            false
        }
    }

    fn bar_height(theme: &Theme) -> f64 {
        theme.metrics.headerbar.height
    }

    /// Navigation bar (above the page content).
    pub fn bar_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        Rect::from_xywh(rect.x(), rect.y(), rect.width(), Self::bar_height(theme))
    }

    /// Page content rectangle (below the bar).
    pub fn content_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        let h = Self::bar_height(theme);
        Rect::from_xywh(
            rect.x(),
            rect.y() + h,
            rect.width(),
            (rect.height() - h).max(0.0),
        )
    }

    /// “Back” button rectangle (when there is something to pop).
    pub fn back_rect(&self, rect: Rect, theme: &Theme) -> Option<Rect> {
        if !self.can_pop() {
            return None;
        }
        let bar = self.bar_rect(rect, theme);
        let control = theme.metrics.headerbar.control;
        Some(Rect::from_xywh(
            rect.x() + theme.spacing.md,
            bar.center().y - control / 2.0,
            control,
            control,
        ))
    }

    pub fn back_at(&self, rect: Rect, theme: &Theme, p: Point) -> bool {
        self.back_rect(rect, theme).is_some_and(|r| r.contains(p))
    }

    /// Draws the navigation bar (background + “back”). The application draws the title (e.g. `WindowTitle`).
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let bar = self.bar_rect(rect, &theme);
        ctx.scene.fill_rect(bar, crate::glass::header_bg(&theme));
        if !crate::glass::enabled(&theme) {
            ctx.scene.fill_rect(
                Rect::from_xywh(bar.x(), bar.bottom() - 1.0, bar.width(), 1.0),
                theme.colors.border,
            );
        }
        if let Some(b) = self.back_rect(rect, &theme) {
            icon::chevron_left(ctx, theme.colors.text, b.center(), 4.0, 2.0);
        }
    }
}

/// Split view: sidebar panel + content (the panel can be hidden).
#[derive(Debug, Clone)]
pub struct NavigationSplitView {
    show_sidebar: bool,
    sidebar_width: f64,
}

impl Default for NavigationSplitView {
    fn default() -> Self {
        Self {
            show_sidebar: true,
            sidebar_width: 220.0,
        }
    }
}

impl NavigationSplitView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sidebar_width(mut self, width: f64) -> Self {
        self.sidebar_width = width;
        self
    }

    pub fn show_sidebar(&self) -> bool {
        self.show_sidebar
    }

    pub fn set_show_sidebar(&mut self, show: bool) {
        self.show_sidebar = show;
    }

    pub fn toggle(&mut self) {
        self.show_sidebar = !self.show_sidebar;
    }

    /// Sidebar panel rectangle (when visible).
    pub fn sidebar_rect(&self, rect: Rect) -> Option<Rect> {
        self.show_sidebar
            .then(|| Rect::from_xywh(rect.x(), rect.y(), self.sidebar_width, rect.height()))
    }

    /// Content rectangle (next to the panel, or full width when hidden).
    pub fn content_rect(&self, rect: Rect) -> Rect {
        let x = if self.show_sidebar {
            self.sidebar_width
        } else {
            0.0
        };
        Rect::from_xywh(
            rect.x() + x,
            rect.y(),
            (rect.width() - x).max(0.0),
            rect.height(),
        )
    }
}

/// Split view with an **overlaid** panel (on narrow windows).
#[derive(Debug, Clone, Default)]
pub struct OverlaySplitView {
    open: bool,
    sidebar_width: f64,
}

impl OverlaySplitView {
    pub fn new() -> Self {
        Self {
            open: false,
            sidebar_width: 220.0,
        }
    }

    pub fn sidebar_width(mut self, width: f64) -> Self {
        self.sidebar_width = width;
        self
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Panel rectangle (docked to the left).
    pub fn sidebar_rect(&self, rect: Rect) -> Rect {
        Rect::from_xywh(rect.x(), rect.y(), self.sidebar_width, rect.height())
    }

    /// Whether the point hits the background outside the panel (closing click; only when open).
    pub fn scrim_at(&self, rect: Rect, p: Point) -> bool {
        self.open && !self.sidebar_rect(rect).contains(p)
    }

    pub fn paint_scrim(&self, ctx: &mut PaintCtx, rect: Rect) {
        if self.open {
            let theme = *ctx.theme;
            use libluna_core::Color;
            ctx.scene.fill_rect(
                rect,
                Color::rgba(0.0, 0.0, 0.0, theme.metrics.sheet.scrim as f32),
            );
        }
    }
}

/// Sidebar: background + edge, content area for a list ([`NavList`](crate::NavList)).
#[derive(Debug, Clone, Default)]
pub struct Sidebar;

impl Sidebar {
    pub fn new() -> Self {
        Self
    }

    /// Content rectangle (without internal padding).
    pub fn content_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        rect.deflate(Insets::symmetric(theme.spacing.sm, 0.0))
    }

    /// Draws the panel background and the right edge.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        // Nowy standard: sidebar delikatnie wtapia się w ciało okna (spójnie z Ustawieniami).
        let fill = theme.colors.sidebar_bg.lerp(theme.colors.window_bg, 0.28);
        ctx.scene.fill_rect(rect, fill);
        ctx.scene.fill_rect(
            Rect::from_xywh(rect.right() - 1.0, rect.y(), 1.0, rect.height()),
            theme.colors.border,
        );
        if crate::glass::enabled(&theme) {
            let sheen = Rect::from_xywh(rect.right() - 2.0, rect.y(), 1.0, rect.height());
            ctx.scene.fill_rect(
                sheen,
                libluna_core::Color::WHITE.with_alpha(0.05 * theme.glass),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 800.0, 600.0)
    }

    #[test]
    fn navigation_view_back_only_after_push() {
        let theme = Theme::light();
        let mut nav = NavigationView::new();
        assert!(nav.back_rect(rect(), &theme).is_none());
        assert!(!nav.can_pop());
        nav.push();
        assert!(nav.can_pop());
        let back = nav.back_rect(rect(), &theme).unwrap();
        assert!(nav.back_at(rect(), &theme, back.center()));
        assert!(nav.pop());
        assert!(!nav.pop());
    }

    #[test]
    fn split_view_content_and_sidebar() {
        let v = NavigationSplitView::new().sidebar_width(200.0);
        assert_eq!(v.sidebar_rect(rect()).unwrap().width(), 200.0);
        assert_eq!(v.content_rect(rect()).x(), 200.0);
        let mut v = v;
        v.set_show_sidebar(false);
        assert!(v.sidebar_rect(rect()).is_none());
        assert_eq!(v.content_rect(rect()), rect());
    }

    #[test]
    fn overlay_scrim_closes_only_when_open() {
        let mut o = OverlaySplitView::new().sidebar_width(200.0);
        assert!(!o.scrim_at(rect(), Point::new(500.0, 300.0)));
        o.set_open(true);
        assert!(o.scrim_at(rect(), Point::new(500.0, 300.0)));
        assert!(!o.scrim_at(rect(), Point::new(50.0, 300.0)));
    }
}
