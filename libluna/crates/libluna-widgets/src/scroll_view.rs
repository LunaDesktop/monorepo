//! `ScrollView` — content scrolling (track/"thumb" + wheel and drag handling).
//!
//! Immediate widget: holds the offset and content height. The application draws its content
//! taking [`ScrollView::offset`] into account, clips to the area, and the widget draws the bar
//! ([`ScrollView::paint_scrollbar`]) and handles the wheel ([`ScrollView::on_scroll`]) and
//! dragging the "thumb" ([`ScrollView::begin_drag`] / [`ScrollView::drag_to`] / [`ScrollView::end_drag`]).

use libluna_core::{Point, Rect, Theme};

use crate::ctx::PaintCtx;

/// Vertical scrolling.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScrollView {
    offset: f64,
    content_height: f64,
    /// Pointer offset (y) relative to the start of the "thumb" at drag start.
    drag_grab: Option<f64>,
    /// Pointer is over the scrollbar area (shows a more visible "thumb").
    hovered: bool,
}

impl ScrollView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn content_height(&self) -> f64 {
        self.content_height
    }

    pub fn set_content_height(&mut self, height: f64) {
        self.content_height = height.max(0.0);
    }

    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Maximum offset (0 when everything fits).
    pub fn max_offset(&self, viewport: Rect) -> f64 {
        (self.content_height - viewport.height()).max(0.0)
    }

    pub fn is_scrollable(&self, viewport: Rect) -> bool {
        self.max_offset(viewport) > 0.5
    }

    /// Sets the offset (clamped to the range).
    pub fn set_offset(&mut self, offset: f64, viewport: Rect) {
        self.offset = offset.clamp(0.0, self.max_offset(viewport));
    }

    /// Scrolls by `dy`; returns `true` if the content is scrollable.
    pub fn on_scroll(&mut self, dy: f64, viewport: Rect) -> bool {
        if !self.is_scrollable(viewport) {
            return false;
        }
        self.set_offset(self.offset + dy, viewport);
        true
    }

    /// "Thumb" rect of the scrollbar (or `None` when there is nothing to scroll).
    pub fn thumb_rect(&self, viewport: Rect, theme: &Theme) -> Option<Rect> {
        if !self.is_scrollable(viewport) {
            return None;
        }
        let m = theme.metrics.scrollview;
        let track_h = viewport.height();
        let frac = (viewport.height() / self.content_height).clamp(0.0, 1.0);
        let thumb_h = (track_h * frac).clamp(m.min_thumb, track_h);
        let max = self.max_offset(viewport);
        let t = if max > 0.0 { self.offset / max } else { 0.0 };
        let y = viewport.y() + t * (track_h - thumb_h);
        Some(Rect::from_xywh(
            viewport.right() - m.margin - m.thickness,
            y,
            m.thickness,
            thumb_h,
        ))
    }

    /// Whether the point hits the "thumb" (with thickness tolerance).
    pub fn thumb_at(&self, viewport: Rect, theme: &Theme, p: Point) -> bool {
        self.thumb_rect(viewport, theme)
            .is_some_and(|t| t.inflate(grab_insets(theme)).contains(p))
    }

    /// Starts dragging the "thumb" (if the point hits it).
    ///
    /// The bar is thin, so we grab **beside** the thumb as well (see
    /// [`grab_insets`]). A click on the track outside the thumb moves it immediately to that
    /// place — as in GTK.
    pub fn begin_drag(&mut self, p: Point, viewport: Rect, theme: &Theme) -> bool {
        let Some(t) = self.thumb_rect(viewport, theme) else {
            return false;
        };
        let zone = t.inflate(grab_insets(theme));
        if zone.contains(p) {
            // Chwytamy za miejsce, w które trafiliśmy, żeby kciuk nie skoczył.
            self.drag_grab = Some((p.y - t.y()).clamp(0.0, t.height()));
            return true;
        }
        let in_track_x =
            p.x >= zone.x() && p.x <= viewport.right() + theme.metrics.scrollview.margin.max(0.0);
        if in_track_x && p.y >= viewport.y() && p.y <= viewport.bottom() {
            self.drag_grab = Some(t.height() / 2.0);
            self.drag_to(p, viewport, theme);
            return true;
        }
        false
    }

    /// Updates the "thumb" drag.
    pub fn drag_to(&mut self, p: Point, viewport: Rect, theme: &Theme) {
        let Some(grab) = self.drag_grab else { return };
        let Some(thumb) = self.thumb_rect(viewport, theme) else {
            return;
        };
        let range = viewport.height() - thumb.height();
        if range > 0.0 {
            let t = ((p.y - grab - viewport.y()) / range).clamp(0.0, 1.0);
            self.offset = t * self.max_offset(viewport);
        }
    }

    /// Ends the drag.
    pub fn end_drag(&mut self) {
        self.drag_grab = None;
    }

    /// Marks whether the pointer hovers the scrollbar area.
    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    /// Draws the scrollbar (if there is anything to scroll).
    ///
    /// Like macOS overlay scrollbars: the thumb is subtle at rest, becomes clearer when
    /// hovered and strongest while dragged; a faint track appears only while active.
    pub fn paint_scrollbar(&self, ctx: &mut PaintCtx, viewport: Rect) {
        let theme = *ctx.theme;
        let Some(t) = self.thumb_rect(viewport, &theme) else {
            return;
        };
        let dragging = self.drag_grab.is_some();
        let active = dragging || self.hovered;
        let radius = t.width() / 2.0;
        if active {
            let track = Rect::from_xywh(t.x(), viewport.y(), t.width(), viewport.height());
            ctx.scene
                .fill_rounded_rect(track, radius, theme.colors.text.scale_alpha(0.08));
        }
        let alpha = if dragging {
            0.75
        } else if self.hovered {
            0.65
        } else {
            0.45
        };
        ctx.scene
            .fill_rounded_rect(t, radius, theme.colors.dim_text.scale_alpha(alpha));
    }
}

/// Viewport for an overlay scrollbar placed at the edge of the application.
///
/// Keeps the vertical position/height of `viewport`, but sets the right edge so the
/// thumb hugs `frame`'s right wall at `theme.metrics.scrollview.edge_inset` (default 4 px).
/// Use the returned rectangle for `paint_scrollbar` and hit-testing.
pub fn edge_scrollbar_viewport(viewport: Rect, frame: Rect, theme: &Theme) -> Rect {
    let m = theme.metrics.scrollview;
    let inset = m.edge_inset.max(0.0);
    let right = frame.right() - inset + m.margin;
    Rect::from_xywh(
        viewport.x(),
        viewport.y(),
        (right - viewport.x()).max(0.0),
        viewport.height(),
    )
}

/// Whether point `p` lies in the hover activation zone of the scrollbar track.
pub fn scrollbar_hover_at(viewport: Rect, p: Point, theme: &Theme) -> bool {
    let m = theme.metrics.scrollview;
    let band = m.thickness + 10.0;
    p.x >= viewport.right() - m.margin - band
        && p.x <= viewport.right() + m.margin
        && p.y >= viewport.y()
        && p.y <= viewport.bottom()
}

/// Paints an overlay scrollbar thumb for custom scroll state (without a `ScrollView`).
/// `content_height` is the full scrolled content height, `offset` the current scroll.
pub fn paint_overlay_scrollbar(
    ctx: &mut PaintCtx,
    viewport: Rect,
    offset: f64,
    content_height: f64,
    hovered: bool,
) {
    let mut view = ScrollView::new();
    view.set_content_height(content_height);
    view.set_offset(offset, viewport);
    view.set_hovered(hovered);
    view.paint_scrollbar(ctx, viewport);
}

/// Grab area around the thumb. The bar is only a few pixels, so we add extra
/// **on the left** (where the content lies) and 2 px at the top/bottom.
fn grab_insets(theme: &Theme) -> libluna_core::Insets {
    let m = theme.metrics.scrollview;
    libluna_core::Insets::new(2.0, m.margin.max(2.0), 2.0, m.thickness.max(6.0) + 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Rect {
        Rect::from_xywh(0.0, 0.0, 200.0, 100.0)
    }

    #[test]
    fn not_scrollable_when_content_fits() {
        let mut s = ScrollView::new();
        s.set_content_height(80.0);
        assert!(!s.is_scrollable(viewport()));
        assert!(!s.on_scroll(50.0, viewport()));
        assert!(s.thumb_rect(viewport(), &Theme::light()).is_none());
    }

    #[test]
    fn offset_is_clamped() {
        let mut s = ScrollView::new();
        s.set_content_height(300.0);
        s.set_offset(999.0, viewport());
        assert_eq!(s.offset(), 200.0);
        s.set_offset(-5.0, viewport());
        assert_eq!(s.offset(), 0.0);
    }

    #[test]
    fn thumb_shrinks_with_content() {
        let theme = Theme::light();
        let mut s = ScrollView::new();
        s.set_content_height(200.0); // viewport 100 → kciuk ~ połowa toru
        let t = s.thumb_rect(viewport(), &theme).unwrap();
        assert!((t.height() - 50.0).abs() < 1e-9);
        // Na dole kciuk dojeżdża do końca toru.
        s.set_offset(100.0, viewport());
        let t2 = s.thumb_rect(viewport(), &theme).unwrap();
        assert!((t2.bottom() - viewport().bottom()).abs() < 1e-9);
    }

    #[test]
    fn drag_moves_thumb_to_bottom() {
        let theme = Theme::light();
        let mut s = ScrollView::new();
        s.set_content_height(200.0);
        let t = s.thumb_rect(viewport(), &theme).unwrap();
        assert!(s.begin_drag(t.center(), viewport(), &theme));
        s.drag_to(Point::new(t.center().x, 500.0), viewport(), &theme);
        assert_eq!(s.offset(), s.max_offset(viewport()));
        s.end_drag();
    }

    #[test]
    fn grab_accepts_points_next_to_the_thin_thumb() {
        let theme = Theme::light();
        let mut s = ScrollView::new();
        s.set_content_height(200.0);
        let t = s.thumb_rect(viewport(), &theme).unwrap();
        // 8 px w lewo od paska — wciąż traktujemy jak chwyt za kciuk.
        assert!(s.begin_drag(Point::new(t.x() - 8.0, t.center().y), viewport(), &theme));
    }

    #[test]
    fn hover_zone_is_a_narrow_band_near_the_bar() {
        let theme = Theme::dark();
        let bar = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
        assert!(scrollbar_hover_at(bar, Point::new(193.0, 50.0), &theme));
        assert!(!scrollbar_hover_at(bar, Point::new(120.0, 50.0), &theme));
    }

    #[test]
    fn edge_viewport_places_thumb_in_right_margin() {
        let theme = Theme::dark();
        let frame = Rect::from_xywh(0.0, 0.0, 1240.0, 820.0);
        let content = Rect::from_xywh(300.0, 50.0, 900.0, 700.0);
        let bar = edge_scrollbar_viewport(content, frame, &theme);
        assert_eq!(bar.y(), content.y());
        assert_eq!(bar.height(), content.height());
        let mut view = ScrollView::new();
        view.set_content_height(1400.0);
        let thumb = view.thumb_rect(bar, &theme).expect("kciuk");
        // Pasek przy samej ścianie: mniejszy odstęp zamiast dawnego 10 px.
        let inset = theme.metrics.scrollview.edge_inset;
        assert!((thumb.right() - (frame.right() - inset)).abs() < 1e-9);
        assert!(thumb.right() > frame.right() - 6.0);
    }

    #[test]
    fn click_on_empty_track_jumps_towards_that_position() {
        let theme = Theme::light();
        let mut s = ScrollView::new();
        s.set_content_height(400.0);
        let t = s.thumb_rect(viewport(), &theme).unwrap();
        // Klik przy dolnej krawędzi toru → kciuk wędruje na dół.
        assert!(s.begin_drag(
            Point::new(t.center().x, viewport().bottom() - 2.0),
            viewport(),
            &theme
        ));
        assert!(s.offset() > s.max_offset(viewport()) * 0.8);
    }
}
