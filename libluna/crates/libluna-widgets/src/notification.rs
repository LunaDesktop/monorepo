//! `Notification` — actionable notification card with acceptance actions.
//!
//! A step between [`Banner`](crate::Banner) and [`AlertDialog`](crate::AlertDialog): a compact
//! card with a semantic kind, title, optional body, action buttons (the first one is suggested)
//! and a close button. Useful for “Accept / Decline” prompts, updates and system notifications.
//!
//! Immediate widget: [`Notification::height`] gives the card height, [`Notification::action_at`]
//! and [`Notification::close_at`] handle input, and [`Notification::paint`] draws the card.

use libluna_core::style::weight;
use libluna_core::{Color, IconTheme, Insets, Point, Rect, Theme};
#[cfg(test)]
use libluna_render::TextEngine;
use libluna_render::TextLayout;

use crate::button::{Button, ButtonVariant};
use crate::ctx::PaintCtx;
use crate::glass::paint_frosted_panel;
use crate::icon::{paint_icon_themed, IconName};

/// Semantic kind of a notification (drives accent color and icon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotificationKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

/// Layout of a notification card.
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationRects {
    pub icon: Rect,
    pub title: Rect,
    pub body: Option<Rect>,
    pub actions: Vec<Rect>,
    pub close: Option<Rect>,
}

/// Actionable notification card.
#[derive(Debug, Clone)]
pub struct Notification {
    kind: NotificationKind,
    title: String,
    body: Option<String>,
    actions: Vec<String>,
    dismissible: bool,
}

impl Notification {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            kind: NotificationKind::Info,
            title: title.into(),
            body: None,
            actions: Vec::new(),
            dismissible: true,
        }
    }

    pub fn kind(mut self, kind: NotificationKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Adds an action button; the first one is drawn as the suggested (accent) action.
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.actions.push(label.into());
        self
    }

    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    pub fn kind_value(&self) -> NotificationKind {
        self.kind
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn body_text(&self) -> Option<&str> {
        self.body.as_deref()
    }

    pub fn actions(&self) -> &[String] {
        &self.actions
    }

    pub fn is_dismissible(&self) -> bool {
        self.dismissible
    }

    pub fn color(&self, theme: &Theme) -> Color {
        match self.kind {
            NotificationKind::Info => theme.colors.accent,
            NotificationKind::Success => theme.colors.success,
            NotificationKind::Warning => theme.colors.warning,
            NotificationKind::Error => theme.colors.error,
        }
    }

    pub fn icon(&self) -> IconName {
        match self.kind {
            NotificationKind::Info => IconName::Info,
            NotificationKind::Success => IconName::Check,
            NotificationKind::Warning => IconName::Bell,
            NotificationKind::Error => IconName::Close,
        }
    }

    /// Height needed for the card content.
    pub fn height(&self, theme: &Theme) -> f64 {
        let pad = theme.spacing.md;
        let title_h = theme.typography.body.line_height;
        let body_h = if self.body.is_some() {
            theme.typography.caption.line_height + theme.spacing.xs
        } else {
            0.0
        };
        let actions_h = if self.actions.is_empty() {
            0.0
        } else {
            theme.metrics.button.height.clamp(28.0, 34.0) + theme.spacing.md
        };
        pad * 2.0 + title_h + body_h + actions_h
    }

    /// Computes the card layout inside `area`.
    pub fn rects(&self, area: Rect, theme: &Theme, text: &dyn TextLayout) -> NotificationRects {
        let pad = theme.spacing.md;
        let inner = area.deflate(Insets::splat(pad));
        let icon_side = 28.0;
        let icon = Rect::from_xywh(inner.x(), inner.y() + 1.0, icon_side, icon_side);
        let close = self.dismissible.then(|| {
            let side = 26.0;
            Rect::from_xywh(inner.right() - side, inner.y() - 2.0, side, side)
        });
        let text_left = icon.right() + theme.spacing.md;
        let text_right = close
            .map(|c| c.x() - theme.spacing.sm)
            .unwrap_or(inner.right());
        let text_w = (text_right - text_left).max(0.0);
        let title = Rect::from_xywh(
            text_left,
            inner.y(),
            text_w,
            theme.typography.body.line_height,
        );
        let body = self.body.as_ref().map(|_| {
            Rect::from_xywh(
                text_left,
                title.bottom() + theme.spacing.xs,
                text_w,
                theme.typography.caption.line_height,
            )
        });

        let mut actions = Vec::new();
        if !self.actions.is_empty() {
            let h = theme.metrics.button.height.clamp(28.0, 34.0);
            let y = inner.bottom() - h;
            let mut x = inner.right();
            for label in self.actions.iter().rev() {
                let w = theme.spacing.md * 2.0
                    + text
                        .measure(label, theme.typography.body.size, weight::MEDIUM)
                        .width;
                actions.push(Rect::from_xywh(x - w, y, w, h));
                x -= w + theme.spacing.sm;
            }
            actions.reverse();
        }

        NotificationRects {
            icon,
            title,
            body,
            actions,
            close,
        }
    }

    /// Index of the action under point `p`.
    pub fn action_at(
        &self,
        area: Rect,
        theme: &Theme,
        text: &dyn TextLayout,
        p: Point,
    ) -> Option<usize> {
        self.rects(area, theme, text)
            .actions
            .iter()
            .position(|rect| rect.contains(p))
    }

    /// Whether point `p` hits the close button.
    pub fn close_at(&self, area: Rect, theme: &Theme, text: &dyn TextLayout, p: Point) -> bool {
        self.rects(area, theme, text)
            .close
            .is_some_and(|rect| rect.contains(p))
    }

    pub fn paint(&self, ctx: &mut PaintCtx, area: Rect) {
        if area.width() <= 0.0 || area.height() <= 0.0 {
            return;
        }
        let theme = *ctx.theme;
        let colors = theme.colors;
        let accent = self.color(&theme);
        let r = self.rects(area, &theme, ctx.text);

        paint_frosted_panel(ctx, area, theme.radius.large);
        // Delikatny odcień rodzaju powiadomienia + pasek akcentowy po lewej.
        ctx.scene
            .fill_rounded_rect(area, theme.radius.large, accent.scale_alpha(0.07));
        let inset = theme.radius.large.min(area.height() / 2.0);
        let bar = Rect::from_xywh(
            area.x() + 1.0,
            area.y() + inset,
            4.0,
            (area.height() - 2.0 * inset).max(0.0),
        );
        ctx.scene.fill_rounded_rect(bar, 2.0, accent);

        // Ikona w zaokrąglonym kafelku.
        ctx.scene
            .fill_rounded_rect(r.icon, theme.radius.medium, accent.scale_alpha(0.18));
        paint_icon_themed(
            ctx,
            self.icon(),
            r.icon.deflate(Insets::splat(6.0)),
            accent,
            IconTheme::Monochrome,
        );

        ctx.label_left_fit(
            r.title.x(),
            r.title.center().y,
            &self.title,
            theme.typography.body.size,
            weight::BOLD,
            colors.text,
            r.title.width(),
        );
        if let (Some(body), Some(rect)) = (self.body.as_deref(), r.body) {
            ctx.label_left_fit(
                rect.x(),
                rect.center().y,
                body,
                theme.typography.caption.size,
                weight::NORMAL,
                colors.dim_text,
                rect.width(),
            );
        }
        for (index, (label, rect)) in self.actions.iter().zip(&r.actions).enumerate() {
            let variant = if index == 0 {
                ButtonVariant::Suggested
            } else {
                ButtonVariant::Default
            };
            Button::new(label.clone())
                .variant(variant)
                .paint(ctx, *rect);
        }
        if let Some(close) = r.close {
            paint_icon_themed(
                ctx,
                IconName::Close,
                close.deflate(Insets::splat(6.0)),
                colors.dim_text,
                IconTheme::Monochrome,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn height_grows_with_body_and_actions() {
        let theme = Theme::dark();
        let simple = Notification::new("Title");
        let full = Notification::new("Title")
            .body("Body")
            .action("Akceptuj")
            .action("Odrzuć");
        assert!(full.height(&theme) > simple.height(&theme));
    }

    #[test]
    fn actions_and_close_are_hit_testable() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let area = Rect::from_xywh(0.0, 0.0, 420.0, 96.0);
        let note = Notification::new("Nowa wersja")
            .body("Zainstalować teraz?")
            .action("Akceptuj")
            .action("Odrzuć");
        let rects = note.rects(area, &theme, &text);
        assert_eq!(rects.actions.len(), 2);
        assert_eq!(
            note.action_at(area, &theme, &text, rects.actions[0].center()),
            Some(0)
        );
        assert_eq!(
            note.action_at(area, &theme, &text, rects.actions[1].center()),
            Some(1)
        );
        let close = rects.close.expect("close");
        assert!(note.close_at(area, &theme, &text, close.center()));
    }

    #[test]
    fn paints_card() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        Notification::new("Powiadomienie")
            .kind(NotificationKind::Success)
            .body("Operacja zakończona")
            .action("OK")
            .paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 360.0, 96.0));
        assert!(!scene.is_empty());
    }
}
