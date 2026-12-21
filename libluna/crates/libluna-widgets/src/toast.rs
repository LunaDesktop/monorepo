//! `Toast` — short notification floating above the content (overlay).
//!
//! Immediate widget: it holds text, an optional action label and the open state.
//! The application calls [`Toast::paint`] (at the very top of the scene) and [`Toast::action_at`]
//! (click on the action — e.g. “Undo”). Hide timing is controlled by the application (no animation loop).

use libluna_core::style::{weight, Appearance};
use libluna_core::{Animation, Easing, Point, Rect, Size, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;

/// Notification (“toast”).
#[derive(Debug, Clone, Default)]
pub struct Toast {
    message: String,
    action: Option<String>,
    open: bool,
    animation: Animation,
}

impl Toast {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }

    /// Sets the action label (e.g. “Undo”).
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self
    }

    pub fn set_message(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }

    pub fn set_action(&mut self, action: Option<String>) {
        self.action = action;
    }

    /// Shows the notification (immediately).
    pub fn show(&mut self) {
        self.open = true;
        self.animation.jump_to(1.0);
    }

    /// Shows the notification with animation (slide in + fade in).
    pub fn show_animated(&mut self) {
        self.open = true;
        self.animation.set_easing(Easing::EaseOut);
        self.animation.animate_to(1.0);
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.animation.jump_to(if open { 1.0 } else { 0.0 });
    }

    /// Sets the state with animation (show/hide).
    pub fn set_open_animated(&mut self, open: bool) {
        self.open = open;
        self.animation.animate_to(if open { 1.0 } else { 0.0 });
    }

    /// Animation step (`dt` and `duration` in seconds); returns `true` while still running.
    pub fn advance(&mut self, dt: f64, duration: f64) -> bool {
        self.animation.advance(dt, duration)
    }

    pub fn is_animating(&self) -> bool {
        self.animation.is_animating()
    }

    /// Show progress (0..1).
    pub fn progress(&self) -> f64 {
        self.animation.value()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn action_label(&self) -> Option<&str> {
        self.action.as_deref()
    }

    /// Notification height (from theme metrics).
    pub fn height(&self, theme: &Theme) -> f64 {
        theme.metrics.toast.height
    }

    /// Notification rectangle (horizontally centered, offset from the bottom).
    pub fn rect(&self, size: Size, theme: &Theme, text: &dyn TextLayout) -> Rect {
        let m = theme.metrics.toast;
        let body = theme.typography.body.size;
        let mut w = m.pad_x * 2.0 + text.measure(&self.message, body, weight::NORMAL).width;
        let action_w = if let Some(action) = &self.action {
            m.gap + text.measure(action, body, weight::MEDIUM).width
        } else {
            0.0
        };
        w += action_w;
        // Na wąskim oknie toast nie może wyjść poza krawędź — wtedy tekst jest
        // skracany, a akcja zostaje widoczna.
        let margin = 16.0;
        let max_w = (size.width - 2.0 * margin).max(m.pad_x * 2.0 + action_w);
        let w = w.min(max_w);
        Rect::from_xywh(
            (size.width - w) / 2.0,
            size.height - m.margin_bottom - m.height,
            w,
            m.height,
        )
    }

    /// Action rectangle (if any), at the right end of the notification.
    pub fn action_rect(&self, size: Size, theme: &Theme, text: &dyn TextLayout) -> Option<Rect> {
        let action = self.action.as_ref()?;
        let t = self.rect(size, theme, text);
        let body = theme.typography.body.size;
        let pad = theme.spacing.sm;
        let w = text.measure(action, body, weight::MEDIUM).width + pad * 2.0;
        Some(Rect::from_xywh(
            t.right() - theme.metrics.toast.pad_x - w,
            t.y(),
            w,
            t.height(),
        ))
    }

    /// Whether the point hits the notification action.
    pub fn action_at(&self, size: Size, theme: &Theme, text: &dyn TextLayout, p: Point) -> bool {
        self.open
            && self
                .action_rect(size, theme, text)
                .is_some_and(|r| r.contains(p))
    }

    /// Whether the point hits the notification outside its action (closing click).
    pub fn dismiss_at(&self, size: Size, theme: &Theme, text: &dyn TextLayout, p: Point) -> bool {
        self.open
            && self.rect(size, theme, text).contains(p)
            && !self
                .action_rect(size, theme, text)
                .is_some_and(|r| r.contains(p))
    }

    /// Draws the notification (on top of the scene).
    pub fn paint(&self, ctx: &mut PaintCtx, size: Size) {
        let progress = self.animation.value();
        if progress <= 0.001 {
            return;
        }
        let theme = *ctx.theme;
        let colors = theme.colors;
        let m = theme.metrics.toast;
        let settled = self.rect(size, &theme, ctx.text);
        // Wjazd od dołu: im mniejszy postęp, tym niżej i mniej widoczne.
        let t = Rect::from_xywh(
            settled.x(),
            settled.y() + (1.0 - progress) * (m.height + m.margin_bottom),
            settled.width(),
            settled.height(),
        );
        let alpha = progress.clamp(0.0, 1.0) as f32;

        // Powierzchnia o wysokim kontraście: w motywie jasnym ciemna, w ciemnym nieco
        // jaśniejsza od tła okna (jak „toast” w libadwaita).
        let (bg, fg) = match theme.appearance {
            Appearance::Light => (
                crate::glass::frosted_bg(&theme, colors.text),
                colors.view_bg,
            ),
            Appearance::Dark => (
                crate::glass::frosted_bg(&theme, colors.card_bg),
                colors.text,
            ),
        };
        let bg = bg.scale_alpha(alpha);
        let fg = fg.scale_alpha(alpha);

        ctx.scene.fill_rounded_rect(t, t.height() / 2.0, bg);

        let body = theme.typography.body.size;
        let action_rect = self.action_rect(size, &theme, ctx.text);
        let message_right = action_rect.map_or(t.right() - m.pad_x, |ar| ar.x() - m.gap);
        let available = (message_right - (t.x() + m.pad_x)).max(0.0);
        let message = ellipsize_weighted(&self.message, available, body, weight::NORMAL, ctx.text);
        ctx.label_left(
            t.x() + m.pad_x,
            t.center().y,
            &message,
            body,
            weight::NORMAL,
            fg,
        );

        if let (Some(action), Some(ar)) = (&self.action, action_rect) {
            let available = (ar.width() - 2.0 * theme.spacing.sm).max(0.0);
            let action = ellipsize_weighted(action, available, body, weight::MEDIUM, ctx.text);
            ctx.label_center(
                ar.center().x,
                ar.center().y,
                &action,
                body,
                weight::MEDIUM,
                colors.accent.scale_alpha(alpha),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size() -> Size {
        Size::new(900.0, 800.0)
    }

    #[test]
    fn hidden_toast_never_hits_action() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let toast = Toast::new("Zapisano").action("Cofnij");
        let ar = toast.action_rect(size(), &theme, &text).unwrap();
        assert!(!toast.action_at(size(), &theme, &text, ar.center()));
    }

    #[test]
    fn shown_toast_hits_action() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let mut toast = Toast::new("Zapisano").action("Cofnij");
        toast.show();
        let ar = toast.action_rect(size(), &theme, &text).unwrap();
        assert!(toast.action_at(size(), &theme, &text, ar.center()));
        assert!(!toast.action_at(size(), &theme, &text, Point::new(5.0, 5.0)));
    }

    #[test]
    fn body_dismisses_but_action_does_not() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let mut toast = Toast::new("Saved").action("Undo");
        toast.show();
        let r = toast.rect(size(), &theme, &text);
        // Klik w lewy skraj treści zamyka.
        assert!(toast.dismiss_at(size(), &theme, &text, Point::new(r.x() + 6.0, r.center().y)));
        // Klik w akcję nie zamyka (obsługiwany osobno).
        let ar = toast.action_rect(size(), &theme, &text).unwrap();
        assert!(!toast.dismiss_at(size(), &theme, &text, ar.center()));
        // Klik poza powiadomieniem nie zamyka.
        assert!(!toast.dismiss_at(size(), &theme, &text, Point::new(5.0, 5.0)));
    }

    #[test]
    fn toast_is_centered_and_above_bottom() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let mut toast = Toast::new("Gotowe");
        toast.show();
        let r = toast.rect(size(), &theme, &text);
        assert!((r.center().x - 450.0).abs() < 1e-9);
        assert!((r.bottom() - (800.0 - theme.metrics.toast.margin_bottom)).abs() < 1e-9);
        assert!(toast.action_rect(size(), &theme, &text).is_none());
    }

    #[test]
    fn long_toast_fits_a_narrow_window() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let mut toast =
            Toast::new("Bardzo długi komunikat o zapisie pliku, który nie zmieści się na ekranie")
                .action("Cofnij");
        toast.show();
        let narrow = Size::new(260.0, 400.0);
        let r = toast.rect(narrow, &theme, &text);
        assert!(r.x() >= 16.0 - 1e-6);
        assert!(r.right() <= narrow.width - 16.0 + 1e-6);
        // Akcja nadal mieści się w powiadomieniu.
        let ar = toast.action_rect(narrow, &theme, &text).unwrap();
        assert!(ar.right() <= r.right());
    }

    #[test]
    fn show_is_instant_but_animated_show_ramps() {
        let mut instant = Toast::new("A");
        instant.show();
        assert_eq!(instant.progress(), 1.0);
        assert!(!instant.is_animating());

        let mut animated = Toast::new("B");
        animated.show_animated();
        assert!(animated.is_animating());
        assert!(animated.advance(0.25, 0.5)); // pół drogi
                                              // EaseOut po połowie czasu daje 0.75 postępu wizualnego.
        assert!((animated.progress() - 0.75).abs() < 1e-9);
        assert!(!animated.advance(0.25, 0.5)); // koniec
        assert_eq!(animated.progress(), 1.0);
    }
}
