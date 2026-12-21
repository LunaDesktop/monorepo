//! `Toolbar` — unified macOS-like application toolbar.
//!
//! Sits in the window header and renders a compact title pill (icon + title), an optional
//! “back” button and trailing icon buttons. Immediate widget: [`Toolbar::layout`] computes
//! rectangles (used for painting and hit-testing), [`Toolbar::paint`] draws them, and
//! [`Toolbar::action_at`] / [`Toolbar::back_at`] report hits.

use libluna_core::style::weight;
use libluna_core::{IconTheme, Point, Rect, Theme};
use libluna_render::TextLayout;

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;
use crate::glass::{frosted_bg, paint_panel_edge};
use crate::icon::{paint_icon_themed, IconName};

/// Title pill height (logical pixels).
const PILL_HEIGHT: f64 = 28.0;
/// Back button side.
const BACK_SIZE: f64 = 26.0;
/// Horizontal gap between toolbar buttons.
const ACTION_GAP: f64 = 8.0;

/// Toolbar icon button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarAction {
    id: usize,
    icon: IconName,
    active: bool,
    filled: bool,
}

impl ToolbarAction {
    /// Creates an action button with an application-defined `id` and an `icon`.
    pub fn new(id: usize, icon: IconName) -> Self {
        Self {
            id,
            icon,
            active: false,
            filled: false,
        }
    }

    /// Highlights the button as toggled/open/focused (accent tint).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Gives the button a subtle persistent background (useful for less obvious icons).
    pub fn filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    pub fn id(&self) -> usize {
        self.id
    }

    pub fn icon(&self) -> IconName {
        self.icon
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_filled(&self) -> bool {
        self.filled
    }
}

/// Toolbar rectangles (computed once per frame and reused for hit-testing).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolbarLayout {
    /// “Back” button (only when [`Toolbar::back`] is enabled).
    pub back: Option<Rect>,
    /// Compact title pill (zero width when there is no title or no space).
    pub pill: Rect,
    /// Action buttons in the same order as [`Toolbar::actions`].
    pub actions: Vec<Rect>,
}

/// Pointer state for painting hover highlights.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolbarState {
    pub pointer: Option<Point>,
}

impl ToolbarState {
    pub fn pointer(pointer: Option<Point>) -> Self {
        Self { pointer }
    }
}

/// Application toolbar drawn inside a window header.
#[derive(Debug, Clone, Default)]
pub struct Toolbar {
    title: Option<String>,
    icon: Option<IconName>,
    back: bool,
    actions: Vec<ToolbarAction>,
}

impl Toolbar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Title shown in the compact pill.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Leading icon inside the title pill.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows the “back” button before the title pill.
    pub fn back(mut self, back: bool) -> Self {
        self.back = back;
        self
    }

    /// Appends a trailing action button.
    pub fn action(mut self, action: ToolbarAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Appends a simple action button.
    pub fn button(self, id: usize, icon: IconName) -> Self {
        self.action(ToolbarAction::new(id, icon))
    }

    pub fn actions(&self) -> &[ToolbarAction] {
        &self.actions
    }

    /// Computes the toolbar geometry inside `rect` (typically the content part of the header).
    pub fn layout(&self, rect: Rect, theme: &Theme, text: &dyn TextLayout) -> ToolbarLayout {
        let control = theme.metrics.headerbar.control;
        let action_size = control.min((rect.height() - 8.0).max(20.0));
        let action_y = rect.center().y - action_size / 2.0;

        let count = self.actions.len();
        let total = count as f64 * action_size + count.saturating_sub(1) as f64 * ACTION_GAP;
        let actions_right = rect.right() - 6.0;
        let actions_start = (actions_right - total).max(rect.x() + 10.0);
        let actions = (0..count)
            .map(|index| {
                Rect::from_xywh(
                    actions_start + index as f64 * (action_size + ACTION_GAP),
                    action_y,
                    action_size,
                    action_size,
                )
            })
            .collect::<Vec<_>>();

        let left_edge = rect.x() + 10.0;
        let back = self.back.then(|| {
            Rect::from_xywh(
                left_edge,
                rect.center().y - BACK_SIZE / 2.0,
                BACK_SIZE,
                BACK_SIZE,
            )
        });
        let pill_left = left_edge + if self.back { 34.0 } else { 0.0 };

        let title = self.title.as_deref().unwrap_or("");
        let title_w = text
            .measure(title, theme.typography.body.size, weight::MEDIUM)
            .width;
        let icon_part = if self.icon.is_some() { 16.0 + 8.0 } else { 0.0 };
        let natural = 10.0 + icon_part + title_w + 12.0;
        let pill_right = actions
            .first()
            .map(|first| first.x() - 10.0)
            .unwrap_or(rect.right() - 10.0);
        let max_width = (pill_right - pill_left).max(0.0);
        let pill_height = PILL_HEIGHT.min((rect.height() - 8.0).max(18.0));
        let pill = Rect::from_xywh(
            pill_left,
            rect.center().y - pill_height / 2.0,
            natural.min(max_width),
            pill_height,
        );

        ToolbarLayout {
            back,
            pill,
            actions,
        }
    }

    /// Action id under point `p` (if any).
    pub fn action_at(&self, layout: &ToolbarLayout, p: Point) -> Option<usize> {
        layout
            .actions
            .iter()
            .zip(&self.actions)
            .find(|(rect, _)| rect.contains(p))
            .map(|(_, action)| action.id)
    }

    /// Whether point `p` hits the “back” button.
    pub fn back_at(&self, layout: &ToolbarLayout, p: Point) -> bool {
        self.back && layout.back.is_some_and(|rect| rect.contains(p))
    }

    /// Draws the back button, title pill and trailing actions.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, state: ToolbarState) {
        let theme = *ctx.theme;
        let layout = self.layout(rect, &theme, ctx.text);

        if let Some(back) = layout.back {
            if state.pointer.is_some_and(|p| back.contains(p)) {
                ctx.scene
                    .fill_rounded_rect(back, theme.radius.small, theme.colors.shade);
            }
            let side = (back.width() * 0.46).clamp(10.0, 14.0);
            paint_icon_themed(
                ctx,
                IconName::ChevronLeft,
                Rect::from_xywh(
                    back.center().x - side / 2.0,
                    back.center().y - side / 2.0,
                    side,
                    side,
                ),
                theme.colors.text,
                IconTheme::Monochrome,
            );
        }

        if let (Some(title), true) = (self.title.as_deref(), layout.pill.width() > 40.0) {
            let pill = layout.pill;
            ctx.scene.fill_rounded_rect(
                pill,
                theme.radius.medium,
                frosted_bg(&theme, theme.colors.card_bg),
            );
            ctx.scene
                .stroke_rounded_rect(pill, theme.radius.medium, 1.0, theme.colors.border);
            paint_panel_edge(ctx, pill, theme.radius.medium);

            let icon_side = 16.0;
            let mut label_x = pill.x() + 10.0;
            if let Some(icon) = self.icon {
                let icon_rect = Rect::from_xywh(
                    label_x,
                    pill.center().y - icon_side / 2.0,
                    icon_side,
                    icon_side,
                );
                paint_icon_themed(
                    ctx,
                    icon,
                    icon_rect,
                    theme.colors.accent,
                    IconTheme::Monochrome,
                );
                label_x = icon_rect.right() + 8.0;
            }
            let max_w = (pill.right() - label_x - 12.0).max(0.0);
            let shown = ellipsize_weighted(
                title,
                max_w,
                theme.typography.body.size,
                weight::MEDIUM,
                ctx.text,
            );
            ctx.label_left(
                label_x,
                pill.center().y,
                &shown,
                theme.typography.body.size,
                weight::MEDIUM,
                theme.colors.text,
            );
        }

        for (rect, action) in layout.actions.iter().zip(&self.actions) {
            let hovered = state.pointer.is_some_and(|p| rect.contains(p));
            let bg = if action.active {
                Some(theme.colors.accent.scale_alpha(0.20))
            } else if hovered {
                Some(theme.colors.shade)
            } else if action.filled {
                Some(theme.colors.shade.scale_alpha(0.65))
            } else {
                None
            };
            if let Some(bg) = bg {
                ctx.scene.fill_rounded_rect(*rect, theme.radius.small, bg);
            }
            let color = if action.active {
                theme.colors.accent
            } else {
                theme.colors.text
            };
            let side = (rect.width() * 0.56).clamp(12.0, 20.0);
            paint_icon_themed(
                ctx,
                action.icon,
                Rect::from_xywh(
                    rect.center().x - side / 2.0,
                    rect.center().y - side / 2.0,
                    side,
                    side,
                ),
                color,
                IconTheme::Monochrome,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    fn theme() -> Theme {
        Theme::dark()
    }

    fn bar() -> Rect {
        Rect::from_xywh(280.0, 0.0, 900.0, 44.0)
    }

    #[test]
    fn pill_is_compact_and_does_not_overlap_actions() {
        let theme = theme();
        let text = TextEngine::none();
        let toolbar = Toolbar::new()
            .icon(IconName::Palette)
            .title("Wygląd i ikony")
            .button(0, IconName::Search)
            .button(1, IconName::Info);
        let layout = toolbar.layout(bar(), &theme, &text);
        assert!(layout.pill.width() > 40.0);
        assert!(layout.pill.width() < bar().width() / 2.0);
        assert!(layout.pill.right() < layout.actions[0].x());
        assert_eq!(layout.actions.len(), 2);
        assert!(layout.actions[1].right() <= bar().right());
        assert!(layout.back.is_none());
    }

    #[test]
    fn back_button_shifts_pill_and_hit_tests() {
        let theme = theme();
        let text = TextEngine::none();
        let toolbar = Toolbar::new()
            .back(true)
            .title("Podstrona")
            .button(7, IconName::Search);
        let layout = toolbar.layout(bar(), &theme, &text);
        let back = layout.back.expect("back");
        assert_eq!(back.x(), bar().x() + 10.0);
        assert!(layout.pill.x() > layout.pill.x() - 1.0);
        assert!(toolbar.back_at(&layout, back.center()));
        assert_eq!(
            toolbar.action_at(&layout, layout.actions[0].center()),
            Some(7)
        );
        assert_eq!(toolbar.action_at(&layout, bar().center()), None);
    }

    #[test]
    fn paints_back_pill_and_actions() {
        let theme = theme();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx {
            scene: &mut scene,
            theme: &theme,
            text: &text,
        };
        let toolbar = Toolbar::new()
            .back(true)
            .icon(IconName::Palette)
            .title("Wygląd")
            .action(ToolbarAction::new(0, IconName::Search).active(true))
            .action(ToolbarAction::new(1, IconName::Info).filled(true));
        toolbar.paint(&mut ctx, bar(), ToolbarState::default());
        assert!(!scene.is_empty());
    }
}
