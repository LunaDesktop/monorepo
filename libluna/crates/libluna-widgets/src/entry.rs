//! `Entry` — single-line text field with cursor, optional leading icon and clearing.
//!
//! Immediate widget: holds the content and cursor position (byte index, always on a character boundary).
//! The application provides keyboard events as method calls ([`Entry::insert_str`],
//! [`Entry::backspace`], [`Entry::move_left`]…) and decides focus itself ([`Entry::set_focused`]).
//!
//! [`SearchEntry`](crate::SearchEntry) is a thin wrapper: `Entry` with a magnifier icon and clearing.

use libluna_core::style::weight;
use libluna_core::{Point, Rect, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;
use unicode_segmentation::UnicodeSegmentation;

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;
use crate::icon;
use crate::word::{self, WordMode};

/// Leading icon of the field (before the text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryIcon {
    /// Magnifier (search fields).
    Search,
    /// Padlock (password field).
    Lock,
}

/// Text field.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    text: String,
    /// Cursor position as a byte index (always on a grapheme boundary).
    cursor: usize,
    placeholder: String,
    leading: Option<EntryIcon>,
    clearable: bool,
    focused: bool,
    hover_clear: bool,
    /// Masking character (e.g. `•`); `None` when text is visible.
    mask: Option<char>,
    /// Password peek ("eye"): shows plain text despite the mask.
    peek: bool,
    /// Space reserved on the right (e.g. for the "eye" icon).
    trailing: f64,
    /// Selection anchor (byte); `None` = no selection.
    anchor: Option<usize>,
    /// Cursor blinking enabled by the application (e.g. chat field).
    blink: bool,
    /// Cursor hidden in the current blink phase.
    hide_caret: bool,
    /// Press point that may turn into a window drag.
    ///
    /// Origin of a press that may turn into a window drag (header entries).
    drag_origin: Option<Point>,
    /// Validation error state (error-colored border).
    invalid: bool,
    /// Optional helper/validation message drawn below the field.
    message: Option<String>,
    /// Whether the message is an error (error color) rather than neutral help.
    message_is_error: bool,
}

impl Entry {
    pub fn new(placeholder: impl Into<String>) -> Self {
        Self {
            placeholder: placeholder.into(),
            ..Self::default()
        }
    }

    /// Adds a leading icon (e.g. a magnifier).
    pub fn leading(mut self, icon: EntryIcon) -> Self {
        self.leading = Some(icon);
        self
    }

    /// Enables a clear button ("×") visible when the field is non-empty.
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// Masks text with the `mask` character (e.g. `•`) — password fields.
    pub fn masked(mut self, mask: char) -> Self {
        self.mask = Some(mask);
        self
    }

    pub fn set_masked(&mut self, mask: Option<char>) {
        self.mask = mask;
    }

    pub fn is_masked(&self) -> bool {
        self.mask.is_some()
    }

    /// Shows plain text despite the mask (password peek).
    pub fn set_peek(&mut self, peek: bool) {
        self.peek = peek;
    }

    pub fn is_peek(&self) -> bool {
        self.peek
    }

    /// Reserves space on the right (e.g. for the "eye" icon).
    pub fn set_trailing_space(&mut self, space: f64) {
        self.trailing = space.max(0.0);
    }

    pub fn trailing_space(&self) -> f64 {
        self.trailing
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = self.text.len();
        self.anchor = None;
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// Enables cursor blinking. The application toggles the phase via
    /// [`Entry::set_caret_visible`] — the widget has no clock.
    pub fn set_blinking(&mut self, on: bool) {
        self.blink = on;
    }

    pub fn is_blinking(&self) -> bool {
        self.blink
    }

    /// Sets cursor visibility in the current phase (ignored without blinking).
    pub fn set_caret_visible(&mut self, visible: bool) {
        self.hide_caret = !visible;
    }

    /// Whether the cursor should be visible in this frame.
    pub fn caret_visible(&self) -> bool {
        !self.blink || !self.hide_caret
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<String>) {
        self.placeholder = placeholder.into();
    }

    pub fn set_hover_clear(&mut self, hovered: bool) {
        self.hover_clear = hovered;
    }

    /// Records a press in the field that may turn into a window drag.
    ///
    /// The click itself still places the cursor; only movement past the threshold
    /// (see [`Entry::take_window_drag`]) moves the window.
    pub fn begin_drag(&mut self, origin: Point) {
        self.drag_origin = Some(origin);
    }

    /// Returns `true` when the gesture should be treated as a window drag.
    ///
    /// Consumes the candidate so a single press moves the window only once.
    pub fn take_window_drag(&mut self, position: Point, threshold: f64) -> bool {
        let Some(origin) = self.drag_origin else {
            return false;
        };
        if (position.x - origin.x).hypot(position.y - origin.y) >= threshold {
            self.drag_origin = None;
            true
        } else {
            false
        }
    }

    /// Cancels the drag candidate (button release, click outside the field).
    pub fn cancel_drag(&mut self) {
        self.drag_origin = None;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = None;
    }

    /// Selection range `(start, end)` in bytes (or `None`).
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        if a == self.cursor {
            None
        } else {
            Some((a.min(self.cursor), a.max(self.cursor)))
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection().is_some()
    }

    /// Selected text (or `None`).
    pub fn selected_text(&self) -> Option<&str> {
        self.selection().map(|(a, b)| &self.text[a..b])
    }

    /// Sets the selection `start..end` (clamped to character boundaries); cursor at `end`.
    pub fn set_selection(&mut self, start: usize, end: usize) {
        self.anchor = Some(clamp_boundary(&self.text, start));
        self.cursor = clamp_boundary(&self.text, end);
    }

    /// Selects all text.
    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    /// Returns the selection to the application clipboard.
    pub fn copy(&self) -> Option<String> {
        self.selected_text().map(str::to_owned)
    }

    /// Cuts the selection (removes and returns it).
    pub fn cut(&mut self) -> Option<String> {
        let s = self.copy()?;
        self.delete_selection();
        Some(s)
    }

    /// Pastes text (replaces the selection).
    pub fn paste(&mut self, s: &str) {
        self.insert_str(s);
    }

    fn delete_selection(&mut self) {
        if let Some((a, b)) = self.selection() {
            self.text.replace_range(a..b, "");
            self.cursor = a;
        }
        self.anchor = None;
    }

    fn begin_or_clear(&mut self, shift: bool) {
        if shift {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
    }

    /// Inserts text at the cursor (replaces the selection).
    pub fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    pub fn insert_char(&mut self, c: char) {
        let mut buf = [0u8; 4];
        self.insert_str(c.encode_utf8(&mut buf));
    }

    /// Deletes the character before the cursor (or the selection).
    pub fn backspace(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.cursor > 0 {
            let prev = prev_boundary(&self.text, self.cursor);
            self.text.replace_range(prev..self.cursor, "");
            self.cursor = prev;
        }
    }

    /// Deletes the character after the cursor (or the selection).
    pub fn delete_forward(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.cursor < self.text.len() {
            let next = next_boundary(&self.text, self.cursor);
            self.text.replace_range(self.cursor..next, "");
        }
    }

    pub fn move_left(&mut self) {
        self.move_left_selecting(false);
    }

    pub fn move_right(&mut self) {
        self.move_right_selecting(false);
    }

    /// Moves the cursor left; with `shift` extends the selection.
    pub fn move_left_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = prev_boundary(&self.text, self.cursor);
    }

    /// Moves the cursor right; with `shift` extends the selection.
    pub fn move_right_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = next_boundary(&self.text, self.cursor);
    }

    /// Moves by a word to the left (Ctrl+←); with `shift` extends the selection.
    ///
    /// Word-wise move left (Ctrl+←); `shift` extends the selection.
    pub fn move_word_left(&mut self) {
        self.move_word_left_selecting(false);
    }

    /// Moves by a word to the right (Ctrl+→).
    ///
    /// Word-wise move right (Ctrl+→).
    pub fn move_word_right(&mut self) {
        self.move_word_right_selecting(false);
    }

    pub fn move_word_left_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = word::prev_word_boundary(&self.text, self.cursor, WordMode::Prose);
    }

    pub fn move_word_right_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = word::next_word_boundary(&self.text, self.cursor, WordMode::Prose);
    }

    /// Deletes the word before the cursor (Ctrl+Backspace).
    ///
    /// Deletes the word before the cursor (Ctrl+Backspace).
    pub fn delete_word_backward(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        let start = word::prev_word_boundary(&self.text, self.cursor, WordMode::Prose);
        if start < self.cursor {
            self.text.replace_range(start..self.cursor, "");
            self.cursor = start;
        }
    }

    /// Deletes the word after the cursor (Ctrl+Delete).
    ///
    /// Deletes the word after the cursor (Ctrl+Delete).
    pub fn delete_word_forward(&mut self) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        let end = word::next_word_boundary(&self.text, self.cursor, WordMode::Prose);
        if end > self.cursor {
            self.text.replace_range(self.cursor..end, "");
        }
    }

    /// Selects the word at the byte index (double click).
    /// `false` when the index lands on pure whitespace.
    ///
    /// Selects the word at `index` (double click); `false` on pure whitespace.
    pub fn select_word_at(&mut self, index: usize) -> bool {
        match word::word_range_at(&self.text, index, WordMode::Prose) {
            Some((start, end)) => {
                self.anchor = Some(start);
                self.cursor = end;
                true
            }
            None => false,
        }
    }

    pub fn home(&mut self) {
        self.home_selecting(false);
    }

    pub fn end(&mut self) {
        self.end_selecting(false);
    }

    pub fn home_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = 0;
    }

    pub fn end_selecting(&mut self, shift: bool) {
        self.begin_or_clear(shift);
        self.cursor = self.text.len();
    }

    pub fn height(&self, theme: &Theme) -> f64 {
        theme.metrics.entry.height
    }

    /// Marks the field as invalid (error border).
    pub fn set_invalid(&mut self, invalid: bool) {
        self.invalid = invalid;
    }

    pub fn is_invalid(&self) -> bool {
        self.invalid
    }

    /// Neutral helper text shown under the field.
    pub fn set_helper_text(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
        self.message_is_error = false;
    }

    /// Validation error message shown under the field; marks the field as invalid.
    pub fn set_error_message(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
        self.message_is_error = true;
        self.invalid = true;
    }

    pub fn clear_message(&mut self) {
        self.message = None;
        self.message_is_error = false;
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Extra height needed below the field for the message (0 when absent).
    pub fn message_height(&self, theme: &Theme) -> f64 {
        if self.message.is_some() {
            theme.typography.caption.line_height + 4.0
        } else {
            0.0
        }
    }

    pub fn contains(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Clear button rect ("×").
    pub fn clear_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        let m = theme.metrics.entry;
        Rect::from_xywh(
            rect.right() - m.pad_x - m.icon - self.trailing,
            rect.center().y - m.icon / 2.0,
            m.icon,
            m.icon,
        )
    }

    /// Whether the point hits the clear button (only when the field is clearable and non-empty).
    pub fn clear_at(&self, rect: Rect, theme: &Theme, p: Point) -> bool {
        self.clearable && !self.text.is_empty() && self.clear_rect(rect, theme).contains(p)
    }

    /// Text to display (taking the password mask and peek into account).
    fn display_text(&self) -> String {
        match (self.mask, self.peek) {
            (Some(ch), false) => ch.to_string().repeat(self.text.graphemes(true).count()),
            _ => self.text.clone(),
        }
    }

    /// Text prefix (in the displayed version) up to the `index` boundary — taking the mask into account.
    fn display_prefix_at(&self, index: usize) -> String {
        let upto = &self.text[..index];
        match (self.mask, self.peek) {
            (Some(ch), false) => ch.to_string().repeat(upto.graphemes(true).count()),
            _ => upto.to_string(),
        }
    }

    /// Text prefix up to the cursor in the displayed version (for computing cursor position).
    fn display_prefix(&self) -> String {
        self.display_prefix_at(self.cursor)
    }

    /// Position (x) where the text starts (after the leading icon, if any).
    fn text_x(&self, rect: Rect, theme: &Theme) -> f64 {
        let m = theme.metrics.entry;
        match self.leading {
            Some(_) => rect.x() + m.pad_x + m.icon + 8.0,
            None => rect.x() + m.pad_x,
        }
    }

    /// Text offset to the left when the cursor goes past the right edge.
    ///
    /// Single-line fields do not wrap, so without this a long subject or address
    /// hid the cursor past the edge and the ending could not be typed.
    fn scroll_offset(&self, rect: Rect, theme: &Theme, text: &dyn TextLayout) -> f64 {
        if !self.focused {
            return 0.0;
        }
        let m = theme.metrics.entry;
        let text_x = self.text_x(rect, theme);
        let clear_space = if self.clearable { m.icon + 8.0 } else { 0.0 };
        let text_right = rect.right() - m.pad_x - clear_space - self.trailing;
        let visible = (text_right - text_x).max(0.0);
        if visible <= 0.0 {
            return 0.0;
        }
        let size = theme.typography.body.size;
        let caret = text
            .measure(&self.display_prefix(), size, weight::NORMAL)
            .width;
        if caret > visible {
            // Pół znaku zapasu, żeby kursor nie stykał się z krawędzią.
            caret - visible + size * 0.5
        } else {
            0.0
        }
    }

    /// Byte index closest to the horizontal position `width` (in pixels from
    /// the start of the text). Always returns a character boundary.
    fn index_at_width(&self, theme: &Theme, text: &dyn TextLayout, width: f64) -> usize {
        let size = theme.typography.body.size;
        let mut best = 0;
        let mut best_distance = f64::INFINITY;
        let boundaries = self
            .text
            .grapheme_indices(true)
            .map(|(index, _)| index)
            .chain(std::iter::once(self.text.len()));
        for index in boundaries {
            let prefix = self.display_prefix_at(index);
            let prefix_width = text.measure(&prefix, size, weight::NORMAL).width;
            let distance = (prefix_width - width).abs();
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
        }
        best
    }

    /// Sets the cursor based on a field click (taking text
    /// scrolling into account). `extend` = Shift extends the selection.
    ///
    /// Returns `true` when the point hit the field.
    pub fn place_cursor(
        &mut self,
        rect: Rect,
        theme: &Theme,
        text: &dyn TextLayout,
        p: Point,
        extend: bool,
    ) -> bool {
        if !rect.contains(p) {
            return false;
        }
        let previous = self.cursor;
        let shift = self.scroll_offset(rect, theme, text);
        let relative = (p.x - self.text_x(rect, theme) + shift).max(0.0);
        self.cursor = self.index_at_width(theme, text, relative);
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(previous);
            }
        } else {
            self.anchor = None;
        }
        true
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let m = theme.metrics.entry;
        let colors = theme.colors;
        let radius = theme.radius.medium;

        let (border, width) = if self.invalid {
            (colors.error, if self.focused { 2.0 } else { 1.5 })
        } else if self.focused {
            (colors.accent, 2.0)
        } else {
            (colors.border, 1.0)
        };
        ctx.scene.fill_rounded_rect(rect, radius, colors.shade);
        ctx.scene.stroke_rounded_rect(rect, radius, width, border);

        let cy = rect.center().y;
        if let Some(icon_kind) = self.leading {
            let icon_color = if self.invalid {
                colors.error
            } else if self.focused {
                colors.accent
            } else {
                colors.dim_text
            };
            match icon_kind {
                EntryIcon::Search => icon::search(
                    ctx,
                    icon_color,
                    Point::new(rect.x() + m.pad_x + m.icon / 2.0, cy),
                    m.icon,
                ),
                EntryIcon::Lock => icon::lock(
                    ctx,
                    icon_color,
                    Point::new(rect.x() + m.pad_x + m.icon / 2.0, cy),
                    m.icon,
                ),
            }
        }
        let text_x = self.text_x(rect, &theme);
        let shift = self.scroll_offset(rect, &theme, ctx.text);
        let draw_x = text_x - shift;

        if self.text.is_empty() {
            ctx.label_left(
                text_x,
                cy,
                &self.placeholder,
                theme.typography.body.size,
                weight::NORMAL,
                colors.dim_text,
            );
            // Pusty, ale aktywny: kursor przy placeholdzie, żeby było widać, że można pisać.
            if self.focused && self.caret_visible() {
                ctx.scene.fill_rect(
                    Rect::from_xywh(text_x, rect.y() + 6.0, 1.5, (rect.height() - 12.0).max(0.0)),
                    colors.text,
                );
            }
        } else {
            let clear_space = if self.clearable { m.icon + 8.0 } else { 0.0 };
            let text_right = rect.right() - m.pad_x - clear_space - self.trailing;
            ctx.scene.push_clip(Rect::from_xywh(
                text_x,
                rect.y(),
                (text_right - text_x).max(0.0),
                rect.height(),
            ));
            // Podświetlenie zaznaczenia (pod tekstem).
            if let Some((a, b)) = self.selection() {
                let size = theme.typography.body.size;
                let x1 = draw_x + ctx.measure(&self.display_prefix_at(a), size, weight::NORMAL);
                let x2 = draw_x + ctx.measure(&self.display_prefix_at(b), size, weight::NORMAL);
                ctx.scene.fill_rect(
                    Rect::from_xywh(
                        x1,
                        rect.y() + 5.0,
                        (x2 - x1).max(0.0),
                        (rect.height() - 10.0).max(0.0),
                    ),
                    colors.accent.scale_alpha(0.30),
                );
            }
            let display = self.display_text();
            ctx.label_left(
                draw_x,
                cy,
                &display,
                theme.typography.body.size,
                weight::NORMAL,
                colors.text,
            );
            if self.focused && self.caret_visible() {
                let prefix = self.display_prefix();
                let cx = draw_x + ctx.measure(&prefix, theme.typography.body.size, weight::NORMAL);
                ctx.scene.fill_rect(
                    Rect::from_xywh(cx, rect.y() + 6.0, 1.5, (rect.height() - 12.0).max(0.0)),
                    colors.text,
                );
            }
            ctx.scene.pop_clip();
        }

        if self.clearable && !self.text.is_empty() {
            let cb = self.clear_rect(rect, &theme);
            if self.hover_clear {
                ctx.scene
                    .fill_rounded_rect(cb, cb.width() / 2.0, colors.shade.scale_alpha(1.8));
            }
            icon::close(ctx, colors.dim_text, cb, 4.0);
        }

        if let Some(message) = &self.message {
            let caption = theme.typography.caption;
            let color = if self.message_is_error {
                colors.error
            } else {
                colors.dim_text
            };
            let label = ellipsize_weighted(
                message,
                rect.width(),
                caption.size,
                weight::NORMAL,
                ctx.text,
            );
            ctx.label_left(
                rect.x() + 2.0,
                rect.bottom() + 2.0 + caption.line_height / 2.0,
                &label,
                caption.size,
                weight::NORMAL,
                color,
            );
        }
    }
}

/// Common text-editing interface for fields ([`Entry`], [`SearchEntry`](crate::SearchEntry)).
///
/// Lets the application handle keyboard events with one function, regardless of whether
/// the field is a "plain" `Entry` or a specialized variant.
pub trait TextInput {
    fn insert_str(&mut self, s: &str);
    fn insert_char(&mut self, c: char);
    fn backspace(&mut self);
    fn delete_forward(&mut self);
    fn move_left(&mut self);
    fn move_right(&mut self);
    fn home(&mut self);
    fn end(&mut self);
    /// Moves left; with `shift` extends the selection.
    fn move_left_selecting(&mut self, shift: bool);
    /// Moves right; with `shift` extends the selection.
    fn move_right_selecting(&mut self, shift: bool);
    fn home_selecting(&mut self, shift: bool);
    fn end_selecting(&mut self, shift: bool);
    /// Selects all text.
    fn select_all(&mut self);
    /// Clears the selection (without changing the text).
    fn clear_selection(&mut self);
    /// Returns the selected text (for the system clipboard).
    fn copy(&self) -> Option<String>;
    /// Cuts the selection (removes and returns it).
    fn cut(&mut self) -> Option<String>;
    /// Pastes text at the cursor (replaces the selection).
    fn paste(&mut self, s: &str);
}

impl TextInput for Entry {
    fn insert_str(&mut self, s: &str) {
        Entry::insert_str(self, s);
    }
    fn insert_char(&mut self, c: char) {
        Entry::insert_char(self, c);
    }
    fn backspace(&mut self) {
        Entry::backspace(self);
    }
    fn delete_forward(&mut self) {
        Entry::delete_forward(self);
    }
    fn move_left(&mut self) {
        Entry::move_left(self);
    }
    fn move_right(&mut self) {
        Entry::move_right(self);
    }
    fn home(&mut self) {
        Entry::home(self);
    }
    fn end(&mut self) {
        Entry::end(self);
    }
    fn move_left_selecting(&mut self, shift: bool) {
        Entry::move_left_selecting(self, shift);
    }
    fn move_right_selecting(&mut self, shift: bool) {
        Entry::move_right_selecting(self, shift);
    }
    fn home_selecting(&mut self, shift: bool) {
        Entry::home_selecting(self, shift);
    }
    fn end_selecting(&mut self, shift: bool) {
        Entry::end_selecting(self, shift);
    }
    fn select_all(&mut self) {
        Entry::select_all(self);
    }
    fn clear_selection(&mut self) {
        Entry::clear_selection(self);
    }
    fn copy(&self) -> Option<String> {
        Entry::copy(self)
    }
    fn cut(&mut self) -> Option<String> {
        Entry::cut(self)
    }
    fn paste(&mut self, s: &str) {
        Entry::paste(self, s);
    }
}

fn prev_boundary(s: &str, i: usize) -> usize {
    let i = clamp_boundary(s, i);
    s[..i]
        .grapheme_indices(true)
        .next_back()
        .map(|(j, _)| j)
        .unwrap_or(0)
}

fn next_boundary(s: &str, i: usize) -> usize {
    let i = clamp_boundary(s, i);
    s[i..]
        .graphemes(true)
        .next()
        .map(|g| i + g.len())
        .unwrap_or(i)
}

/// Moves the index to the nearest grapheme boundary (downward) and to the string length.
fn clamp_boundary(s: &str, i: usize) -> usize {
    let limit = i.min(s.len());
    let mut last = 0usize;
    for (index, grapheme) in s.grapheme_indices(true) {
        if index == limit || index + grapheme.len() == limit {
            return limit;
        }
        if index > limit {
            break;
        }
        last = index;
    }
    if limit == s.len() {
        limit
    } else {
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_cursor() {
        let mut e = Entry::new("Nazwa");
        e.insert_str("abc");
        assert_eq!(e.text(), "abc");
        assert_eq!(e.cursor(), 3);
        e.move_left();
        e.insert_char('X');
        assert_eq!(e.text(), "abXc");
        e.backspace();
        assert_eq!(e.text(), "abc");
        assert_eq!(e.cursor(), 2);
        e.delete_forward();
        assert_eq!(e.text(), "ab");
        e.home();
        e.delete_forward();
        assert_eq!(e.text(), "b");
    }

    #[test]
    fn multibyte_is_char_aware() {
        let mut e = Entry::new("");
        e.insert_str("ząb");
        e.backspace();
        assert_eq!(e.text(), "zą");
        e.move_left();
        e.backspace();
        assert_eq!(e.text(), "ą");
    }

    #[test]
    fn backspace_removes_whole_grapheme_cluster() {
        let mut e = Entry::new("");
        e.set_text("e\u{301}x");
        e.backspace();
        assert_eq!(e.text(), "e\u{301}");
        e.backspace();
        assert_eq!(e.text(), "");
        assert_eq!(e.cursor(), 0);
    }

    #[test]
    fn arrows_move_by_grapheme_cluster() {
        let mut e = Entry::new("");
        e.set_text("👩\u{200d}💻x");
        let len = e.text().len();
        assert_eq!(e.cursor(), len);
        e.move_left();
        assert_eq!(e.cursor(), len - 1);
        e.move_left();
        assert_eq!(e.cursor(), 0, "kursor nie może wejść w ZWJ");
        e.move_right();
        assert_eq!(e.cursor(), len - 1);
    }

    #[test]
    fn masked_password_counts_graphemes() {
        let mut e = Entry::new("").masked('•');
        e.set_text("e\u{301}👩\u{200d}💻");
        assert_eq!(e.display_text(), "••");
    }

    #[test]
    fn clear_resets_state() {
        let mut e = Entry::new("");
        e.insert_str("x");
        e.clear();
        assert!(e.is_empty());
        assert_eq!(e.cursor(), 0);
    }

    #[test]
    fn clear_hit_requires_clearable_and_text() {
        let theme = Theme::light();
        let rect = Rect::from_xywh(0.0, 0.0, 200.0, 34.0);
        let mut plain = Entry::new("");
        plain.insert_str("abc");
        let c = plain.clear_rect(rect, &theme).center();
        // Pole nieczyszczalne: brak trafienia nawet z tekstem.
        assert!(!plain.clear_at(rect, &theme, c));

        let mut e = Entry::new("").clearable(true);
        assert!(!e.clear_at(rect, &theme, c));
        e.insert_str("abc");
        assert!(e.clear_at(rect, &theme, c));
    }

    #[test]
    fn height_from_metrics() {
        let theme = Theme::light();
        assert_eq!(Entry::new("").height(&theme), theme.metrics.entry.height);
    }

    #[test]
    fn selection_copy_cut_paste() {
        let mut e = Entry::new("");
        e.set_text("hello world");
        e.set_selection(0, 5);
        assert_eq!(e.selected_text(), Some("hello"));
        assert_eq!(e.copy(), Some("hello".to_owned()));
        // Wklejenie zastępuje zaznaczenie.
        e.paste("HELLO");
        assert_eq!(e.text(), "HELLO world");
        assert!(!e.has_selection());
        // Wycinanie.
        e.set_selection(0, 6);
        assert_eq!(e.cut(), Some("HELLO ".to_owned()));
        assert_eq!(e.text(), "world");
        assert_eq!(e.cursor(), 0);
    }

    #[test]
    fn shift_extends_selection_and_typing_replaces() {
        let mut e = Entry::new("");
        e.set_text("abc");
        e.home();
        e.move_right_selecting(true);
        e.move_right_selecting(true);
        assert_eq!(e.selected_text(), Some("ab"));
        e.insert_char('X');
        assert_eq!(e.text(), "Xc");
    }

    #[test]
    fn backspace_deletes_selection() {
        let mut e = Entry::new("");
        e.set_text("abcdef");
        e.set_selection(1, 4);
        e.backspace();
        assert_eq!(e.text(), "aef");
        assert_eq!(e.cursor(), 1);
    }

    #[test]
    fn select_all_clamps_to_char_boundary() {
        let mut e = Entry::new("");
        e.set_text("jąbko");
        e.select_all();
        assert_eq!(e.selected_text(), Some("jąbko"));
        e.set_selection(2, 2); // środek znaku → przycięte
        assert!(!e.has_selection());
        e.clear_selection();
        assert_eq!(e.selection(), None);
    }

    #[test]
    fn blinking_caret_follows_the_phase() {
        let mut e = Entry::new("pytanie");
        e.set_focused(true);
        assert!(e.caret_visible());
        e.set_blinking(true);
        assert!(e.caret_visible());
        e.set_caret_visible(false);
        assert!(!e.caret_visible());
        e.set_caret_visible(true);
        assert!(e.caret_visible());
        assert!(e.is_blinking());
    }

    #[test]
    fn word_navigation_skips_punctuation() {
        let mut e = Entry::new("");
        e.set_text("hello, brave world");
        e.move_word_left();
        assert_eq!(e.cursor(), 13);
        e.move_word_left();
        assert_eq!(e.cursor(), 7);
        e.move_word_right();
        assert_eq!(e.cursor(), 12);
        e.move_word_right();
        assert_eq!(e.cursor(), 18);
    }

    #[test]
    fn word_selection_and_deletion() {
        let mut e = Entry::new("");
        e.set_text("alpha beta gamma");
        e.move_word_left();
        assert_eq!(e.cursor(), 11);
        e.move_word_left_selecting(true);
        assert_eq!(e.selection(), Some((6, 11)));
        assert_eq!(e.selected_text(), Some("beta "));

        e.set_text("alpha beta gamma");
        e.delete_word_backward();
        assert_eq!(e.text(), "alpha beta ");

        e.set_text("alpha beta gamma");
        e.set_selection(6, 6);
        e.delete_word_forward();
        assert_eq!(e.text(), "alpha  gamma");
    }

    #[test]
    fn double_click_selects_word() {
        let mut e = Entry::new("");
        e.set_text("alpha beta");
        assert!(e.select_word_at(7));
        assert_eq!(e.selected_text(), Some("beta"));
        assert_eq!(e.cursor(), 10);
    }

    #[test]
    fn validation_message_and_state() {
        let theme = Theme::light();
        let mut e = Entry::new("Nazwa");
        assert_eq!(e.message(), None);
        assert_eq!(e.message_height(&theme), 0.0);
        assert!(!e.is_invalid());
        e.set_helper_text("Podpowiedź");
        assert!(!e.is_invalid());
        assert_eq!(e.message(), Some("Podpowiedź"));
        assert!(e.message_height(&theme) > 0.0);
        e.set_error_message("Nieprawidłowa wartość");
        assert!(e.is_invalid());
        assert_eq!(e.message(), Some("Nieprawidłowa wartość"));
        e.clear_message();
        assert_eq!(e.message(), None);
        assert_eq!(e.message_height(&theme), 0.0);
        e.set_invalid(false);
        assert!(!e.is_invalid());
    }

    #[test]
    fn paint_with_message_does_not_panic() {
        let theme = Theme::light();
        let text = TextEngine::none();
        let mut e = Entry::new("Nazwa")
            .leading(EntryIcon::Search)
            .clearable(true);
        e.set_error_message("Błąd walidacji");
        e.set_focused(true);
        let mut scene = libluna_render::Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        e.paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 200.0, 34.0));
        assert!(!scene.is_empty());
    }
}
