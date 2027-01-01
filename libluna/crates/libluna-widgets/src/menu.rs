//! `Menu` — popover with a list of items (actions, separators, sections, shortcuts).
//!
//! Immediate widget: it holds content and highlight state. The application calls
//! [`Menu::paint`] and [`Menu::index_at`] / [`Menu::click_at`] and decides about
//! closing itself (click outside the panel, `Esc`). The widget also computes its own size and can
//! **position itself** under an anchor, clamping to the window edges.

use libluna_core::style::weight;
use libluna_core::{Insets, KeyEvent, Point, Rect, Theme};
use libluna_render::TextLayout;

use crate::ctx::PaintCtx;

/// Menu item.
#[derive(Debug, Clone)]
pub enum MenuEntry {
    /// Action with a label, optional shortcut and enabled state.
    Action {
        label: String,
        shortcut: Option<String>,
        enabled: bool,
    },
    /// Section header.
    Section(String),
    /// Horizontal separator.
    Separator,
}

impl MenuEntry {
    pub fn action(label: impl Into<String>) -> Self {
        MenuEntry::Action {
            label: label.into(),
            shortcut: None,
            enabled: true,
        }
    }

    pub fn shortcut(mut self, text: impl Into<String>) -> Self {
        if let MenuEntry::Action { shortcut, .. } = &mut self {
            *shortcut = Some(text.into());
        }
        self
    }

    pub fn disabled(mut self) -> Self {
        if let MenuEntry::Action { enabled, .. } = &mut self {
            *enabled = false;
        }
        self
    }

    pub fn section(title: impl Into<String>) -> Self {
        MenuEntry::Section(title.into())
    }

    pub fn separator() -> Self {
        MenuEntry::Separator
    }
}

/// Row laid out in the menu rectangle (result of [`Menu::rows`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuRow {
    pub entry: usize,
    pub rect: Rect,
    pub selectable: bool,
}

/// Popover with items.
#[derive(Debug, Clone, Default)]
pub struct Menu {
    entries: Vec<MenuEntry>,
    hovered: Option<usize>,
    /// Content scroll when the menu does not fit in the window.
    scroll: f64,
}

impl Menu {
    pub fn new(entries: Vec<MenuEntry>) -> Self {
        Self {
            entries,
            hovered: None,
            scroll: 0.0,
        }
    }

    /// Scrolls the menu by `delta` pixels (positive value = down).
    pub fn scroll_by(&mut self, delta: f64, panel_height: f64, theme: &Theme) {
        let max = (self.height(theme) - panel_height).max(0.0);
        self.scroll = (self.scroll + delta).clamp(0.0, max);
    }

    /// Returns to the top when the menu is reopened.
    pub fn reset_scroll(&mut self) {
        self.scroll = 0.0;
    }

    /// Current scroll (for tests and scrollbars).
    pub fn scroll(&self) -> f64 {
        self.scroll
    }

    pub fn entries(&self) -> &[MenuEntry] {
        &self.entries
    }

    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = hovered;
    }

    /// Index of the highlighted (hovered or keyboard-focused) entry.
    pub fn highlighted(&self) -> Option<usize> {
        self.hovered
    }

    fn selectable(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                MenuEntry::Action { enabled: true, .. } => Some(index),
                _ => None,
            })
            .collect()
    }

    /// Moves the keyboard highlight by `delta` (wrapping, skipping separators and disabled actions).
    pub fn move_selection(&mut self, delta: isize) {
        let items = self.selectable();
        if items.is_empty() {
            self.hovered = None;
            return;
        }
        let next = match self
            .hovered
            .and_then(|current| items.iter().position(|&index| index == current))
        {
            None if delta < 0 => items.len() - 1,
            None => 0,
            Some(position) => {
                let len = items.len() as isize;
                (position as isize + delta).rem_euclid(len) as usize
            }
        };
        self.hovered = Some(items[next]);
    }

    /// Highlights the first enabled action.
    pub fn focus_first(&mut self) {
        self.hovered = self.selectable().first().copied();
    }

    /// Highlights the last enabled action.
    pub fn focus_last(&mut self) {
        self.hovered = self.selectable().last().copied();
    }

    /// Handles keyboard navigation (`↑`/`↓`/`Home`/`End`) and activation (`Enter`/`Space`).
    ///
    /// Returns the index of the activated action (if any); `None` for navigation or
    /// unrecognized keys. Scrolling keeps the highlighted row visible in `panel`.
    pub fn handle_key(&mut self, key: &KeyEvent, panel: Rect, theme: &Theme) -> Option<usize> {
        match key.keysym {
            0xff52 => {
                self.move_selection(-1);
                self.scroll_to_highlight(panel, theme);
                None
            }
            0xff54 => {
                self.move_selection(1);
                self.scroll_to_highlight(panel, theme);
                None
            }
            0xff50 => {
                self.focus_first();
                self.scroll_to_highlight(panel, theme);
                None
            }
            0xff57 => {
                self.focus_last();
                self.scroll_to_highlight(panel, theme);
                None
            }
            0xff0d | 0xff8d | 0x20 => {
                let index = self.hovered?;
                matches!(
                    self.entries.get(index),
                    Some(MenuEntry::Action { enabled: true, .. })
                )
                .then_some(index)
            }
            _ => None,
        }
    }

    fn scroll_to_highlight(&mut self, panel: Rect, theme: &Theme) {
        let Some(index) = self.hovered else {
            return;
        };
        let max_scroll = (self.height(theme) - panel.height()).max(0.0);
        if max_scroll <= 0.0 {
            return;
        }
        let Some(row) = self
            .rows(panel, theme)
            .into_iter()
            .find(|row| row.entry == index)
        else {
            return;
        };
        if row.rect.y() < panel.y() + 2.0 {
            self.scroll = (self.scroll - (panel.y() + 2.0 - row.rect.y())).clamp(0.0, max_scroll);
        } else if row.rect.bottom() > panel.bottom() - 2.0 {
            self.scroll =
                (self.scroll + (row.rect.bottom() - (panel.bottom() - 2.0))).clamp(0.0, max_scroll);
        }
    }

    /// Panel height.
    pub fn height(&self, theme: &Theme) -> f64 {
        let m = theme.metrics.menu;
        let body: f64 = self
            .entries
            .iter()
            .map(|e| match e {
                MenuEntry::Action { .. } => m.item_h,
                MenuEntry::Section(_) => m.section_h,
                MenuEntry::Separator => m.separator_h,
            })
            .sum();
        m.pad_v * 2.0 + body
    }

    /// Suggested width — matched to the longest item (with label and shortcut).
    pub fn width(&self, text: &dyn TextLayout, theme: &Theme) -> f64 {
        let m = theme.metrics.menu;
        let body = theme.typography.body.size;
        let caption = theme.typography.caption.size;
        let mut w = m.min_width;
        for entry in &self.entries {
            if let MenuEntry::Action {
                label, shortcut, ..
            } = entry
            {
                let mut row = text.measure(label, body, weight::NORMAL).width + 2.0 * m.pad_h;
                if let Some(shortcut) = shortcut {
                    row += m.label_gap + text.measure(shortcut, caption, weight::NORMAL).width;
                }
                w = w.max(row);
            }
        }
        w
    }

    /// Positions the panel under `anchor`, clamping to `viewport`
    /// (at the right edge it aligns right, at the bottom it opens upwards).
    pub fn place(&self, anchor: Rect, width: f64, viewport: Rect, theme: &Theme) -> Rect {
        let m = theme.metrics.menu;
        let content_height = self.height(theme);
        let margin = m.margin;
        // Menu dłuższe niż okno dostaje wysokość widoku i staje się przewijalne.
        let max_height = (viewport.height() - 2.0 * margin).max(0.0);
        let height = content_height.min(max_height);

        let mut x = anchor.x();
        if x + width > viewport.right() - margin {
            x = viewport.right() - margin - width;
        }
        x = x.max(viewport.x() + margin);

        let mut y = anchor.bottom() + m.anchor_gap;
        if y + height > viewport.bottom() - margin {
            y = anchor.y() - height - m.anchor_gap;
        }
        let min_y = viewport.y() + margin;
        let max_y = (viewport.bottom() - margin - height).max(min_y);
        y = y.clamp(min_y, max_y);

        Rect::from_xywh(x, y, width, height)
    }

    /// Lays out rows from the top of the panel (taking scroll into account).
    pub fn rows(&self, panel: Rect, theme: &Theme) -> Vec<MenuRow> {
        let m = theme.metrics.menu;
        let content_height = self.height(theme);
        let max_scroll = (content_height - panel.height()).max(0.0);
        let scroll = self.scroll.clamp(0.0, max_scroll);
        let mut rows = Vec::with_capacity(self.entries.len());
        let mut y = panel.y() + m.pad_v - scroll;
        for (i, entry) in self.entries.iter().enumerate() {
            let (h, selectable) = match entry {
                MenuEntry::Action { enabled, .. } => (m.item_h, *enabled),
                MenuEntry::Section(_) => (m.section_h, false),
                MenuEntry::Separator => (m.separator_h, false),
            };
            rows.push(MenuRow {
                entry: i,
                rect: Rect::from_xywh(panel.x(), y, panel.width(), h),
                selectable,
            });
            y += h;
        }
        rows
    }

    /// Index of the action under point `p` (sections, separators and disabled actions → `None`).
    pub fn index_at(&self, panel: Rect, p: Point, theme: &Theme) -> Option<usize> {
        if !panel.contains(p) {
            return None;
        }
        self.rows(panel, theme)
            .into_iter()
            .find(|row| row.selectable && row.rect.contains(p))
            .map(|row| row.entry)
    }

    /// Click handling: returns the index of the selected action (the application decides about closing).
    pub fn click_at(&mut self, panel: Rect, p: Point, theme: &Theme) -> Option<usize> {
        self.index_at(panel, p, theme)
    }

    /// Highlight from the pointer position.
    pub fn hover_at(&mut self, panel: Rect, p: Option<Point>, theme: &Theme) {
        self.hovered = p.and_then(|p| self.index_at(panel, p, theme));
    }

    /// Draws the panel.
    pub fn paint(&self, ctx: &mut PaintCtx, panel: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let radius = theme.radius;

        crate::glass::paint_frosted_panel(ctx, panel, radius.medium);

        let body = theme.typography.body.size;
        let caption = theme.typography.caption.size;
        let m = theme.metrics.menu;
        let content_height = self.height(&theme);
        let max_scroll = (content_height - panel.height()).max(0.0);
        let scroll = self.scroll.clamp(0.0, max_scroll);

        // Zawartość dłuższa niż panel jest przycinana, a nie rysowana poza oknem.
        ctx.scene.push_clip(panel);
        for row in self.rows(panel, &theme) {
            if row.rect.bottom() <= panel.y() || row.rect.y() >= panel.bottom() {
                continue;
            }
            match &self.entries[row.entry] {
                MenuEntry::Separator => {
                    let y = row.rect.center().y;
                    ctx.scene.fill_rect(
                        Rect::from_xywh(
                            panel.x() + m.pad_h,
                            y,
                            (panel.width() - 2.0 * m.pad_h).max(0.0),
                            1.0,
                        ),
                        colors.border,
                    );
                }
                MenuEntry::Section(title) => {
                    ctx.label_left(
                        panel.x() + m.pad_h,
                        row.rect.center().y,
                        title,
                        caption,
                        weight::BOLD,
                        colors.dim_text,
                    );
                }
                MenuEntry::Action {
                    label,
                    shortcut,
                    enabled,
                } => {
                    let highlighted = self.hovered == Some(row.entry) && *enabled;
                    if highlighted {
                        let hl =
                            row.rect
                                .deflate(Insets::new(0.0, m.pad_h - 2.0, 0.0, m.pad_h - 2.0));
                        ctx.scene.fill_rounded_rect(
                            hl,
                            radius.small,
                            crate::hover::hover_fill(&theme),
                        );
                    }
                    let fg = if *enabled {
                        colors.text
                    } else {
                        colors.dim_text
                    };
                    ctx.label_left(
                        panel.x() + m.pad_h,
                        row.rect.center().y,
                        label,
                        body,
                        weight::NORMAL,
                        fg,
                    );
                    if let Some(shortcut) = shortcut {
                        ctx.label_right(
                            panel.right() - m.pad_h,
                            row.rect.center().y,
                            shortcut,
                            caption,
                            weight::NORMAL,
                            colors.dim_text,
                        );
                    }
                }
            }
        }
        ctx.scene.pop_clip();

        if max_scroll > 0.0 {
            let track = Rect::from_xywh(
                panel.right() - 5.0,
                panel.y() + 6.0,
                3.0,
                (panel.height() - 12.0).max(0.0),
            );
            let ratio = (panel.height() / content_height).clamp(0.0, 1.0);
            let thumb_height = (track.height() * ratio).max(24.0).min(track.height());
            let progress = if max_scroll > 0.0 {
                (scroll / max_scroll).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let thumb_y = track.y() + (track.height() - thumb_height) * progress;
            ctx.scene.fill_rounded_rect(
                Rect::from_xywh(track.x(), thumb_y, track.width(), thumb_height),
                1.5,
                colors.dim_text.scale_alpha(0.35),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        Menu::new(vec![
            MenuEntry::action("New Window").shortcut("Ctrl+N"),
            MenuEntry::action("Shortcuts"),
            MenuEntry::separator(),
            MenuEntry::action("Settings"),
            MenuEntry::action("Disabled").disabled(),
        ])
    }

    fn panel(theme: &Theme) -> Rect {
        Rect::from_xywh(100.0, 100.0, 200.0, menu().height(theme))
    }

    #[test]
    fn height_counts_separators_and_items() {
        let m = Theme::light().metrics.menu;
        let h = menu().height(&Theme::light());
        assert_eq!(h, m.pad_v * 2.0 + 4.0 * m.item_h + m.separator_h);
    }

    #[test]
    fn keyboard_navigation_skips_disabled_and_wraps() {
        use libluna_core::{ButtonState, Modifiers};
        let theme = Theme::light();
        let key = |keysym| KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
            repeat: false,
        };
        let mut m = Menu::new(vec![
            MenuEntry::action("A"),
            MenuEntry::action("B"),
            MenuEntry::separator(),
            MenuEntry::action("Disabled").disabled(),
            MenuEntry::action("D"),
        ]);
        let panel = Rect::from_xywh(100.0, 100.0, 200.0, m.height(&theme));
        assert_eq!(m.highlighted(), None);
        assert_eq!(m.handle_key(&key(0xff54), panel, &theme), None);
        assert_eq!(m.highlighted(), Some(0));
        m.handle_key(&key(0xff54), panel, &theme);
        assert_eq!(m.highlighted(), Some(1));
        m.handle_key(&key(0xff54), panel, &theme);
        assert_eq!(m.highlighted(), Some(4), "pomija wyłączoną pozycję");
        m.handle_key(&key(0xff54), panel, &theme);
        assert_eq!(m.highlighted(), Some(0), "zapętla listę");
        m.handle_key(&key(0xff52), panel, &theme);
        assert_eq!(m.highlighted(), Some(4));
        assert_eq!(m.handle_key(&key(0xff0d), panel, &theme), Some(4));
        assert_eq!(m.handle_key(&key(0x20), panel, &theme), Some(4));
    }

    #[test]
    fn keyboard_navigation_scrolls_long_menu() {
        use libluna_core::{ButtonState, Modifiers};
        let theme = Theme::light();
        let entries: Vec<MenuEntry> = (0..20)
            .map(|i| MenuEntry::action(format!("Item {i}")))
            .collect();
        let mut m = Menu::new(entries);
        let panel = Rect::from_xywh(0.0, 0.0, 200.0, 120.0);
        let down = KeyEvent {
            keysym: 0xff54,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: Modifiers::NONE,
            repeat: false,
        };
        for _ in 0..8 {
            m.handle_key(&down, panel, &theme);
        }
        assert_eq!(m.highlighted(), Some(7));
        assert!(m.scroll() > 0.0, "podświetlony wiersz musi być widoczny");
    }

    #[test]
    fn index_at_skips_separator_and_disabled() {
        let theme = Theme::light();
        let m = menu();
        let p = panel(&theme);
        let rows = m.rows(p, &theme);
        assert_eq!(m.index_at(p, rows[0].rect.center(), &theme), Some(0));
        assert_eq!(m.index_at(p, rows[2].rect.center(), &theme), None); // separator
        assert_eq!(m.index_at(p, rows[4].rect.center(), &theme), None); // wyłączona
    }

    #[test]
    fn place_shifts_left_near_right_edge() {
        let theme = Theme::light();
        let m = menu();
        let viewport = Rect::from_xywh(0.0, 0.0, 300.0, 400.0);
        let anchor = Rect::from_xywh(280.0, 0.0, 20.0, 20.0);
        let placed = m.place(anchor, 200.0, viewport, &theme);
        assert!(placed.right() <= viewport.right() - theme.metrics.menu.margin + 0.001);
        assert!(placed.x() >= 0.0);
    }

    #[test]
    fn place_flips_up_near_bottom_edge() {
        let theme = Theme::light();
        let m = menu();
        let viewport = Rect::from_xywh(0.0, 0.0, 300.0, 400.0);
        let anchor = Rect::from_xywh(10.0, 380.0, 20.0, 20.0);
        let placed = m.place(anchor, 200.0, viewport, &theme);
        assert!(placed.bottom() <= anchor.y());
    }

    #[test]
    fn tall_menu_is_clamped_to_the_viewport_and_scrolls() {
        let theme = Theme::light();
        let entries = (0..40)
            .map(|index| MenuEntry::action(format!("Item {index}")))
            .collect();
        let mut menu = Menu::new(entries);
        let viewport = Rect::from_xywh(0.0, 40.0, 300.0, 400.0);
        let anchor = Rect::from_xywh(10.0, 50.0, 20.0, 20.0);
        let panel = menu.place(anchor, 200.0, viewport, &theme);
        assert!(
            panel.bottom() <= viewport.bottom() - theme.metrics.menu.margin + 0.001,
            "menu nie może wychodziü poza dół okna"
        );
        assert!(panel.height() < menu.height(&theme));

        let rows = menu.rows(panel, &theme);
        assert!(panel.contains(rows[0].rect.center()));

        // Przewiń na koniec — pierwszy wiersz znika, ostatni jest widoczny.
        menu.scroll_by(10_000.0, panel.height(), &theme);
        let rows = menu.rows(panel, &theme);
        assert!(rows[0].rect.center().y < panel.y());
        assert!(panel.contains(rows.last().unwrap().rect.center()));
        assert!(menu.scroll() > 0.0);
    }

    #[test]
    fn clicks_outside_the_panel_are_ignored_after_scrolling() {
        let theme = Theme::light();
        let entries = (0..40)
            .map(|index| MenuEntry::action(format!("Item {index}")))
            .collect();
        let mut menu = Menu::new(entries);
        let viewport = Rect::from_xywh(0.0, 0.0, 300.0, 300.0);
        let anchor = Rect::from_xywh(10.0, 0.0, 20.0, 20.0);
        let panel = menu.place(anchor, 200.0, viewport, &theme);
        menu.scroll_by(400.0, panel.height(), &theme);
        assert_eq!(
            menu.index_at(
                panel,
                Point::new(panel.center().x, panel.y() - 10.0),
                &theme
            ),
            None
        );
    }
}
