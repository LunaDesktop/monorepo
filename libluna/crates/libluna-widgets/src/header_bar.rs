//! `HeaderBar` — window title bar (CSD): background, title, window controls and a content area.
//!
//! Immediate widget: computes layout ([`HeaderBar::controls_layout`]), draws
//! ([`HeaderBar::paint`]) and reports hits ([`HeaderBar::control_at`]). The application
//! fills the returned `content` with its own widgets (e.g. sidebar toggle, menu).

use libluna_core::style::weight;
use libluna_core::{Color, DecorationsStyle, Insets, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::icon;

/// Window control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControl {
    Minimize,
    Maximize,
    Close,
}

/// Which side to draw the window controls on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlsSide {
    Left,
    #[default]
    Right,
    None,
}

/// Title alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitleAlign {
    #[default]
    Center,
    Start,
}

/// Bar layout: control rectangles and free area for content.
#[derive(Debug, Clone, Copy)]
pub struct ControlsLayout {
    pub minimize: Option<Rect>,
    pub maximize: Option<Rect>,
    pub close: Option<Rect>,
    /// Free area (between the edge and the controls) for the application's own widgets.
    pub content: Rect,
}

/// “Colorful” style button colors (consistent with the Selene SSD frame).
const COLOR_MIN: Color = Color::rgba(0.93, 0.71, 0.28, 1.0);
const COLOR_MAX: Color = Color::rgba(0.48, 0.64, 0.97, 1.0);
const COLOR_CLOSE: Color = Color::rgba(0.85, 0.36, 0.42, 1.0);

/// Title bar (HeaderBar).
#[derive(Debug, Clone, Default)]
pub struct HeaderBar {
    title: Option<String>,
    title_align: TitleAlign,
    controls: ControlsSide,
    /// Optional colors matched to the window: `(background, text/icons)`.
    tint: Option<(Color, Color)>,
    /// Forced button appearance (e.g. a compositor drawing SSD).
    decorations: Option<DecorationsStyle>,
}

impl HeaderBar {
    pub fn new() -> Self {
        Self {
            title: None,
            title_align: TitleAlign::Center,
            controls: ControlsSide::Right,
            tint: None,
            decorations: None,
        }
    }

    /// Overrides the bar colors (e.g. with a color matched to window content).
    pub fn tinted(mut self, bg: Color, fg: Color) -> Self {
        self.tint = Some((bg, fg));
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn title_align(mut self, align: TitleAlign) -> Self {
        self.title_align = align;
        self
    }

    pub fn controls(mut self, side: ControlsSide) -> Self {
        self.controls = side;
        self
    }

    /// Forces the button appearance (e.g. when the compositor draws SSD and chose the style itself).
    /// Without this, `paint` takes the preference from `window.conf` and the style from the theme.
    pub fn decorations(mut self, style: DecorationsStyle) -> Self {
        self.decorations = Some(style);
        self
    }

    /// Bar height (from theme tokens — component metrics).
    pub fn height(&self, theme: &Theme) -> f64 {
        theme.metrics.headerbar.height
    }

    /// Lays out controls and the free area in the bar rectangle.
    pub fn controls_layout(&self, rect: Rect, theme: &Theme) -> ControlsLayout {
        let metrics = theme.metrics.headerbar;
        let pad = theme.spacing.sm;
        let control = metrics.control;
        let gap = metrics.control_gap;
        let y = rect.center().y - control / 2.0;
        let control = |x: f64| Rect::from_xywh(x, y, control, control);

        match self.controls {
            ControlsSide::None => ControlsLayout {
                minimize: None,
                maximize: None,
                close: None,
                content: rect.deflate(Insets::symmetric(0.0, pad)),
            },
            ControlsSide::Right => {
                let close_x = rect.right() - pad - metrics.control;
                let max_x = close_x - gap - metrics.control;
                let min_x = max_x - gap - metrics.control;
                let content = Rect::from_xywh(
                    rect.x() + pad,
                    rect.y(),
                    (min_x - pad - (rect.x() + pad)).max(0.0),
                    rect.height(),
                );
                ControlsLayout {
                    minimize: Some(control(min_x)),
                    maximize: Some(control(max_x)),
                    close: Some(control(close_x)),
                    content,
                }
            }
            ControlsSide::Left => {
                let min_x = rect.x() + pad;
                let max_x = min_x + metrics.control + gap;
                let close_x = max_x + metrics.control + gap;
                let left = close_x + metrics.control + pad;
                let content = Rect::from_xywh(
                    left,
                    rect.y(),
                    (rect.right() - pad - left).max(0.0),
                    rect.height(),
                );
                ControlsLayout {
                    minimize: Some(control(min_x)),
                    maximize: Some(control(max_x)),
                    close: Some(control(close_x)),
                    content,
                }
            }
        }
    }

    /// Which window control is under point `p` (or `None`).
    pub fn control_at(&self, rect: Rect, theme: &Theme, p: Point) -> Option<WindowControl> {
        let layout = self.controls_layout(rect, theme);
        for (control, hit) in [
            (WindowControl::Minimize, layout.minimize),
            (WindowControl::Maximize, layout.maximize),
            (WindowControl::Close, layout.close),
        ] {
            if hit.is_some_and(|r| r.contains(p)) {
                return Some(control);
            }
        }
        None
    }

    /// Draws the background, title and window controls. `hovered` highlights the indicated control.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, hovered: Option<WindowControl>) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let layout = self.controls_layout(rect, &theme);
        // Unified title bar (macOS-like): the bar shares the window body colour instead of
        // a separate header shade. With glassmorphism it stays transparent so the same
        // aurora backdrop as the body shows through.
        let (bg, fg_default) = self
            .tint
            .unwrap_or((crate::glass::header_bg(&theme), colors.text));
        let decorations = self
            .decorations
            .unwrap_or_else(|| libluna_core::effective_decorations(theme.decorations));

        if bg.a > 0.0 {
            ctx.scene.fill_rect(rect, bg);
        }
        if self.tint.is_some() {
            ctx.scene.fill_rect(
                Rect::from_xywh(rect.x(), rect.bottom() - 1.0, rect.width(), 1.0),
                fg_default.scale_alpha(0.18),
            );
        }

        for (control, hit) in [
            (WindowControl::Minimize, layout.minimize),
            (WindowControl::Maximize, layout.maximize),
            (WindowControl::Close, layout.close),
        ] {
            let Some(box_) = hit else { continue };
            let active = hovered == Some(control);
            if decorations == DecorationsStyle::Colorful {
                // Ten sam wygląd co ramka SSD w Selene: trzy kolorowe kwadraty
                // (od prawej: zamknij, maksymalizuj, minimalizuj).
                let block = (box_.width() * 0.52).min(box_.height() * 0.52).max(10.0);
                let color = match control {
                    WindowControl::Minimize => COLOR_MIN,
                    WindowControl::Maximize => COLOR_MAX,
                    WindowControl::Close => COLOR_CLOSE,
                };
                ctx.scene.fill_rounded_rect(
                    Rect::from_xywh(
                        box_.center().x - block / 2.0,
                        box_.center().y - block / 2.0,
                        block,
                        block,
                    ),
                    4.0,
                    color.scale_alpha(if active { 1.0 } else { 0.9 }),
                );
                continue;
            }
            if active {
                let bg = if control == WindowControl::Close {
                    colors.error
                } else {
                    fg_default.scale_alpha(0.15)
                };
                ctx.scene.fill_rounded_rect(box_, theme.radius.small, bg);
            }
            let fg = if active && control == WindowControl::Close {
                colors.accent_fg
            } else {
                fg_default
            };
            match control {
                WindowControl::Minimize => icon::minimize(ctx, fg, box_, 5.0),
                WindowControl::Maximize => icon::maximize(ctx, fg, box_, 5.0),
                WindowControl::Close => icon::close(ctx, fg, box_, 5.0),
            }
        }

        if let Some(title) = &self.title {
            let size = theme.typography.body.size;
            match self.title_align {
                TitleAlign::Center => ctx.label_center(
                    rect.center().x,
                    rect.center().y,
                    title,
                    size,
                    weight::BOLD,
                    fg_default,
                ),
                TitleAlign::Start => {
                    let x = layout.content.x();
                    ctx.label_left(x, rect.center().y, title, size, weight::BOLD, fg_default)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Rect {
        Rect::from_xywh(0.0, 0.0, 900.0, Theme::light().metrics.headerbar.height)
    }

    #[test]
    fn right_side_controls_are_at_right_edge() {
        let theme = Theme::light();
        let hb = HeaderBar::new().controls(ControlsSide::Right);
        let layout = hb.controls_layout(bar(), &theme);
        let close = layout.close.unwrap();
        let minimize = layout.minimize.unwrap();
        assert!(close.right() <= bar().right());
        assert!(close.x() > minimize.x());
        // Treść nie nachodzi na kontrolki.
        assert!(layout.content.right() <= minimize.x());
    }

    #[test]
    fn left_side_controls_are_at_left_edge() {
        let theme = Theme::light();
        let hb = HeaderBar::new().controls(ControlsSide::Left);
        let layout = hb.controls_layout(bar(), &theme);
        let minimize = layout.minimize.unwrap();
        let close = layout.close.unwrap();
        assert!(minimize.x() >= bar().x());
        assert!(close.x() > minimize.x());
        assert!(layout.content.x() >= close.right());
    }

    #[test]
    fn control_at_hits_close() {
        let theme = Theme::light();
        let hb = HeaderBar::new().controls(ControlsSide::Right);
        let close = hb.controls_layout(bar(), &theme).close.unwrap();
        assert_eq!(
            hb.control_at(bar(), &theme, close.center()),
            Some(WindowControl::Close)
        );
        assert_eq!(hb.control_at(bar(), &theme, Point::new(400.0, 23.0)), None);
    }

    #[test]
    fn no_controls_leaves_full_content() {
        let theme = Theme::light();
        let hb = HeaderBar::new().controls(ControlsSide::None);
        let layout = hb.controls_layout(bar(), &theme);
        assert!(layout.close.is_none());
        assert!(layout.content.width() > 800.0);
    }

    #[test]
    fn metrics_drive_bar_and_control_geometry() {
        let mut theme = Theme::light();
        theme.metrics.headerbar.control = 40.0;
        theme.metrics.headerbar.height = 60.0;
        let hb = HeaderBar::new();
        assert_eq!(hb.height(&theme), 60.0);
        let rect = Rect::from_xywh(0.0, 0.0, 900.0, hb.height(&theme));
        let close = hb.controls_layout(rect, &theme).close.unwrap();
        assert_eq!(close.width(), 40.0);
        assert_eq!(close.height(), 40.0);
    }
}
