//! `CodeView` — multiline text editor with syntax highlighting.
//!
//! It extends [`TextView`](crate::TextView) with what a code editor needs:
//! colored fragments ([`Span`]), a gutter with line numbers, highlighting of
//! the current line, scrolling in both axes, and cursor hit-testing in text.
//!
//! The widget is “immediate”: it holds state (text, cursor, selection, spans),
//! and the application calls `paint` and editing methods. It does not know any language —
//! highlighting is supplied by the application (e.g. `luna-editor`).

use libluna_core::style::weight;
use libluna_core::{Color, Point, Rect, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;
use unicode_segmentation::UnicodeSegmentation;

use std::time::{Duration, Instant};

use crate::ctx::PaintCtx;
use crate::display::Orientation;
use crate::scrollbar::Scrollbar;
use crate::word::{self, WordMode};

/// Full cursor blink cycle (half visible, half hidden).
const BLINK_CYCLE: Duration = Duration::from_millis(1200);

/// Kind of text fragment to color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    TypeName,
    Function,
    String,
    Number,
    Comment,
    Operator,
    Constant,
    Variable,
}

/// Byte range in the text and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

impl Span {
    pub fn new(start: usize, end: usize, kind: TokenKind) -> Self {
        Self { start, end, kind }
    }
}

/// Token color for the theme.
pub fn token_color(kind: TokenKind, theme: &Theme) -> Color {
    match kind {
        TokenKind::Plain => theme.colors.text,
        TokenKind::Keyword => theme.syntax.keyword,
        TokenKind::TypeName => theme.syntax.type_name,
        TokenKind::Function => theme.syntax.function,
        TokenKind::String => theme.syntax.string,
        TokenKind::Number => theme.syntax.number,
        TokenKind::Comment => theme.syntax.comment,
        TokenKind::Operator => theme.syntax.operator,
        TokenKind::Constant => theme.syntax.constant,
        TokenKind::Variable => theme.syntax.variable,
    }
}

/// Code editor text field.
#[derive(Debug, Clone)]
pub struct CodeView {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
    /// Top-left corner of a rectangular selection (line, grapheme column).
    ///
    /// Top-left corner of a rectangular (column) selection: (line, grapheme column).
    rect_anchor: Option<(usize, usize)>,
    focused: bool,
    spans: Vec<Span>,
    vertical: Scrollbar,
    horizontal: Scrollbar,
    /// Tab width in columns.
    tab_width: usize,
    /// Line starts (bytes); always contains 0.
    starts: Vec<usize>,
    /// Longest line in characters (for horizontal scroll range).
    max_chars: usize,
    /// Start of the current cursor blink phase.
    blink_anchor: Instant,
    /// State from the previous frame — a text/cursor/focus change resets blinking.
    last_cursor: usize,
    last_text_len: usize,
    last_focused: bool,
}

impl Default for CodeView {
    fn default() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: None,
            rect_anchor: None,
            focused: false,
            spans: Vec::new(),
            vertical: Scrollbar::new(Orientation::Vertical),
            horizontal: Scrollbar::new(Orientation::Horizontal),
            tab_width: 4,
            starts: vec![0],
            max_chars: 0,
            blink_anchor: Instant::now(),
            last_cursor: 0,
            last_text_len: 0,
            last_focused: false,
        }
    }
}

/// Geometry of the field interior for a given rectangle and theme.
#[derive(Debug, Clone, Copy)]
pub struct CodeMetrics {
    /// Text area (without gutter and scrollbars).
    pub text_area: Rect,
    /// Line number column.
    pub gutter: Rect,
    pub line_height: f64,
    /// Monospace character width.
    pub char_width: f64,
}

impl CodeView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = 0;
        self.anchor = None;
        self.spans.clear();
        self.vertical.adjustment_mut().set_value(0.0);
        self.horizontal.adjustment_mut().set_value(0.0);
        self.reindex();
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        self.cursor = clamp_boundary(&self.text, cursor);
        self.anchor = None;
        self.rect_anchor = None;
    }

    pub fn set_anchor(&mut self, anchor: Option<usize>) {
        self.anchor = anchor.map(|anchor| clamp_boundary(&self.text, anchor));
        self.rect_anchor = None;
    }

    pub fn clear_selection(&mut self) {
        self.anchor = None;
        self.rect_anchor = None;
    }

    /// Selection as `(start, end)` in text order. For a rectangle it returns
    /// the bounding rectangle (to collapse the cursor when moving).
    ///
    /// Selection as `(start, end)`. A rectangle yields its bounding box so arrow
    /// keys can collapse it.
    pub fn selection(&self) -> Option<(usize, usize)> {
        if let Some((line0, _, line1, _)) = self.rect_selection() {
            return Some((self.starts[line0], self.line_end(line1)));
        }
        let anchor = self.anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection().is_some()
    }

    /// Rectangular selection: `(first line, left column, last line, right column)`.
    /// `None` when absent or width is zero.
    ///
    /// Rectangular selection: `(first line, left column, last line, right column)`.
    pub fn rect_selection(&self) -> Option<(usize, usize, usize, usize)> {
        let (line, column) = self.rect_anchor?;
        let cursor_line = self.cursor_line();
        let cursor_column = self.column_chars();
        let (first, last) = (line.min(cursor_line), line.max(cursor_line));
        let (left, right) = (column.min(cursor_column), column.max(cursor_column));
        (left < right).then_some((first, left, last, right))
    }

    /// Sets the rectangle's top-left corner (Alt+click).
    ///
    /// Sets the rectangle's anchor corner (Alt+click).
    pub fn set_rect_anchor(&mut self, index: usize) {
        self.cursor = clamp_boundary(&self.text, index);
        self.anchor = None;
        let line = self.cursor_line();
        let column = self.column_chars();
        self.rect_anchor = Some((line, column));
    }

    /// Moves the opposite corner of the rectangle (Alt+drag).
    ///
    /// Moves the opposite rectangle corner (Alt+drag).
    pub fn extend_rect_to(&mut self, index: usize) {
        self.cursor = clamp_boundary(&self.text, index);
        self.anchor = None;
    }

    pub fn set_selection(&mut self, start: usize, end: usize) {
        let start = clamp_boundary(&self.text, start);
        let end = clamp_boundary(&self.text, end);
        self.anchor = Some(start);
        self.cursor = end;
        self.rect_anchor = None;
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
        self.rect_anchor = None;
    }

    pub fn selected_text(&self) -> Option<&str> {
        if self.rect_selection().is_some() {
            return None;
        }
        self.selection().map(|(start, end)| &self.text[start..end])
    }

    /// Selected text for the clipboard — for a rectangle, lines are joined with `\n`.
    ///
    /// Selected text for the clipboard; a rectangle joins its line slices with `\n`.
    pub fn selection_text(&self) -> Option<String> {
        let ranges = self.selection_ranges();
        if ranges.is_empty() {
            return None;
        }
        Some(
            ranges
                .iter()
                .map(|&(start, end)| &self.text[start..end])
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    /// Byte ranges of the selection — one for a normal selection, several for a rectangle.
    ///
    /// Byte ranges of the selection: one for a normal selection, several for a rectangle.
    fn selection_ranges(&self) -> Vec<(usize, usize)> {
        if let Some((line0, left, line1, right)) = self.rect_selection() {
            let mut ranges = Vec::new();
            for line in line0..=line1 {
                let text = self.line_text(line);
                let from = byte_at_grapheme(text, left);
                let to = byte_at_grapheme(text, right);
                if from < to {
                    ranges.push((self.starts[line] + from, self.starts[line] + to));
                }
            }
            ranges
        } else if let Some((start, end)) = self.selection() {
            vec![(start, end)]
        } else {
            Vec::new()
        }
    }

    /// Deletes the rectangle or replaces it with `insert` as **one** change
    /// to the surrounding region — thanks to this, undo remains one step.
    /// Returns `(start, removed, inserted)` for the undo record.
    ///
    /// Deletes the rectangle or replaces it with `insert` as a single edit over the
    /// bounding region, so undo stays one step. Returns `(start, removed, inserted)`.
    pub fn replace_rect(&mut self, insert: &str) -> Option<(usize, String, String)> {
        let (line0, left, line1, right) = self.rect_selection()?;
        let region_start = self.starts[line0];
        let region_end = self.line_end(line1);
        let region = self.text[region_start..region_end].to_owned();
        let mut output = String::with_capacity(region.len() + insert.len());
        let mut insert_at = 0usize;
        for (offset, line) in region.split('\n').enumerate() {
            if offset > 0 {
                output.push('\n');
            }
            let from = byte_at_grapheme(line, left);
            let to = byte_at_grapheme(line, right);
            output.push_str(&line[..from]);
            if offset == 0 {
                insert_at = output.len();
                output.push_str(insert);
            }
            output.push_str(&line[to..]);
        }
        self.rect_anchor = None;
        if output == region {
            return None;
        }
        self.text.replace_range(region_start..region_end, &output);
        self.cursor = region_start + insert_at + insert.len();
        self.anchor = None;
        self.reindex();
        Some((region_start, region, output))
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn set_tab_width(&mut self, tab_width: usize) {
        self.tab_width = tab_width.max(1);
    }

    pub fn tab_width(&self) -> usize {
        self.tab_width
    }

    /// Sets highlighting spans (sorts, trims to text and removes overlap).
    pub fn set_spans(&mut self, spans: Vec<Span>) {
        let mut spans: Vec<Span> = spans
            .into_iter()
            .filter_map(|span| {
                let start = clamp_boundary(&self.text, span.start.min(span.end));
                let end = clamp_boundary(&self.text, span.start.max(span.end));
                (start < end).then_some(Span { start, end, ..span })
            })
            .collect();
        spans.sort_by_key(|span| (span.start, span.end));
        let mut previous_end = 0;
        spans = spans
            .into_iter()
            .filter_map(|span| {
                let start = span.start.max(previous_end);
                if start >= span.end {
                    return None;
                }
                previous_end = span.end;
                Some(Span { start, ..span })
            })
            .collect();
        self.spans = spans;
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// Number of lines (text ending with `\n` has an extra, empty line).
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// 1-based `(line, column)` for the status bar.
    pub fn line_col(&self) -> (usize, usize) {
        let line = self.cursor_line();
        let start = self.starts[line];
        let col = self.text[start..self.cursor].graphemes(true).count() + 1;
        (line + 1, col)
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.starts.get(line).copied().unwrap_or(self.text.len())
    }

    /// End of the line without the `\n` character.
    pub fn line_end(&self, line: usize) -> usize {
        match self.starts.get(line + 1) {
            Some(&next) => next.saturating_sub(1),
            None => self.text.len(),
        }
    }

    pub fn line_text(&self, line: usize) -> &str {
        &self.text[self.line_start(line)..self.line_end(line)]
    }

    pub fn goto_line(&mut self, line: usize) {
        let line = line.saturating_sub(1).min(self.line_count() - 1);
        self.cursor = self.starts[line];
        self.anchor = None;
        self.rect_anchor = None;
    }

    /// Replaces the range with new text (one operation — the basis of undo/redo).
    pub fn replace_range(&mut self, start: usize, end: usize, insert: &str) {
        let start = clamp_boundary(&self.text, start.min(end));
        let end = clamp_boundary(&self.text, start.max(end));
        self.text.replace_range(start..end, insert);
        self.cursor = start + insert.len();
        self.anchor = None;
        self.rect_anchor = None;
        self.reindex();
    }

    pub fn insert_str(&mut self, insert: &str) {
        if self.rect_selection().is_some() {
            self.replace_rect(insert);
            return;
        }
        let (start, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        self.replace_range(start, end, insert);
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.insert_str(ch.encode_utf8(&mut buf));
    }

    pub fn backspace(&mut self) {
        if self.rect_selection().is_some() {
            self.replace_rect("");
        } else if let Some((start, end)) = self.selection() {
            self.replace_range(start, end, "");
        } else if let Some(previous) = prev_boundary(&self.text, self.cursor) {
            self.replace_range(previous, self.cursor, "");
        }
    }

    pub fn delete_forward(&mut self) {
        if self.rect_selection().is_some() {
            self.replace_rect("");
        } else if let Some((start, end)) = self.selection() {
            self.replace_range(start, end, "");
        } else if let Some(next) = next_boundary(&self.text, self.cursor) {
            self.replace_range(self.cursor, next, "");
        }
    }

    pub fn copy(&self) -> Option<String> {
        self.selection_text()
    }

    pub fn cut(&mut self) -> Option<String> {
        let text = self.selection_text()?;
        if self.rect_selection().is_some() {
            self.replace_rect("");
        } else if let Some((start, end)) = self.selection() {
            self.replace_range(start, end, "");
        }
        Some(text)
    }

    pub fn paste(&mut self, text: &str) {
        let plain: String = text.chars().filter(|ch| *ch != '\r').collect();
        self.insert_str(&plain);
    }

    // ── Ruch kursora ────────────────────────────────────────────────────────

    fn move_to(&mut self, position: usize, select: bool) {
        let position = clamp_boundary(&self.text, position);
        self.rect_anchor = None;
        if select {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.cursor = position;
    }

    pub fn move_left(&mut self, select: bool) {
        if !select {
            if let Some((start, _)) = self.selection() {
                self.move_to(start, false);
                return;
            }
        }
        let position = prev_boundary(&self.text, self.cursor).unwrap_or(0);
        self.move_to(position, select);
    }

    pub fn move_right(&mut self, select: bool) {
        if !select {
            if let Some((_, end)) = self.selection() {
                self.move_to(end, false);
                return;
            }
        }
        let position = next_boundary(&self.text, self.cursor).unwrap_or(self.text.len());
        self.move_to(position, select);
    }

    /// Token-wise move left (Ctrl+←), with `shift` it extends the selection.
    ///
    /// Token-wise move left (Ctrl+←); `shift` extends the selection.
    pub fn move_word_left(&mut self, select: bool) {
        if !select {
            if let Some((start, _)) = self.selection() {
                self.move_to(start, false);
                return;
            }
        }
        let position = word::prev_word_boundary(&self.text, self.cursor, WordMode::Token);
        self.move_to(position, select);
    }

    /// Token-wise move right (Ctrl+→).
    pub fn move_word_right(&mut self, select: bool) {
        if !select {
            if let Some((_, end)) = self.selection() {
                self.move_to(end, false);
                return;
            }
        }
        let position = word::next_word_boundary(&self.text, self.cursor, WordMode::Token);
        self.move_to(position, select);
    }

    /// Deletes the token before the cursor (Ctrl+Backspace).
    pub fn delete_word_backward(&mut self) {
        if self.rect_selection().is_some() {
            self.replace_rect("");
            return;
        }
        if let Some((start, end)) = self.selection() {
            self.replace_range(start, end, "");
            return;
        }
        let start = word::prev_word_boundary(&self.text, self.cursor, WordMode::Token);
        if start < self.cursor {
            self.replace_range(start, self.cursor, "");
        }
    }

    /// Deletes the token after the cursor (Ctrl+Delete).
    pub fn delete_word_forward(&mut self) {
        if self.rect_selection().is_some() {
            self.replace_rect("");
            return;
        }
        if let Some((start, end)) = self.selection() {
            self.replace_range(start, end, "");
            return;
        }
        let end = word::next_word_boundary(&self.text, self.cursor, WordMode::Token);
        if end > self.cursor {
            self.replace_range(self.cursor, end, "");
        }
    }

    /// Selects the token at the byte index (double click).
    ///
    /// Selects the token at `index` (double click).
    pub fn select_word_at(&mut self, index: usize) -> bool {
        match word::word_range_at(&self.text, index, WordMode::Token) {
            Some((start, end)) => {
                self.anchor = Some(start);
                self.cursor = end;
                true
            }
            None => false,
        }
    }

    /// Start of the token preceding the cursor (basis for Ctrl+Backspace).
    pub fn word_start_before_cursor(&self) -> usize {
        word::prev_word_boundary(&self.text, self.cursor, WordMode::Token)
    }

    /// End of the token after the cursor (basis for Ctrl+Delete).
    pub fn word_end_after_cursor(&self) -> usize {
        word::next_word_boundary(&self.text, self.cursor, WordMode::Token)
    }

    pub fn move_up(&mut self, select: bool) {
        let line = self.cursor_line();
        if line == 0 {
            self.move_to(0, select);
            return;
        }
        let column = self.column_chars();
        let target = self.starts[line - 1] + byte_at_grapheme(self.line_text(line - 1), column);
        self.move_to(target, select);
    }

    pub fn move_down(&mut self, select: bool) {
        let line = self.cursor_line();
        if line + 1 >= self.line_count() {
            self.move_to(self.text.len(), select);
            return;
        }
        let column = self.column_chars();
        let target = self.starts[line + 1] + byte_at_grapheme(self.line_text(line + 1), column);
        self.move_to(target, select);
    }

    pub fn move_page(&mut self, lines: isize, select: bool) {
        let line = self.cursor_line();
        let target_line = if lines < 0 {
            line.saturating_sub(lines.unsigned_abs())
        } else {
            (line + lines as usize).min(self.line_count() - 1)
        };
        let column = self.column_chars();
        let target =
            self.starts[target_line] + byte_at_grapheme(self.line_text(target_line), column);
        self.move_to(target, select);
    }

    pub fn home(&mut self, select: bool) {
        let line = self.cursor_line();
        self.move_to(self.starts[line], select);
    }

    pub fn end(&mut self, select: bool) {
        let line = self.cursor_line();
        self.move_to(self.line_end(line), select);
    }

    pub fn document_start(&mut self, select: bool) {
        self.move_to(0, select);
    }

    pub fn document_end(&mut self, select: bool) {
        self.move_to(self.text.len(), select);
    }

    /// Byte index of the start of the current line.
    pub fn cursor_line(&self) -> usize {
        match self.starts.binary_search(&self.cursor) {
            Ok(line) => line,
            Err(next) => next.saturating_sub(1),
        }
    }

    /// 0-based line number containing the given byte index.
    ///
    /// 0-based line number containing `index`.
    pub fn line_of(&self, index: usize) -> usize {
        let index = index.min(self.text.len());
        match self.starts.binary_search(&index) {
            Ok(line) => line,
            Err(next) => next.saturating_sub(1),
        }
    }

    fn column_chars(&self) -> usize {
        let start = self.starts[self.cursor_line()];
        self.text[start..self.cursor].graphemes(true).count()
    }

    // ── Geometria i przewijanie ─────────────────────────────────────────────

    pub fn metrics(&self, rect: Rect, theme: &Theme, text: &dyn TextLayout) -> CodeMetrics {
        let pad = theme.spacing.sm;
        let line_height = theme.typography.body.line_height;
        let size = theme.typography.body.size;
        let char_width = text.measure("0", size, weight::NORMAL).width.max(1.0);
        let scroll = theme.metrics.scrollview;
        let reserve = scroll.margin + scroll.thickness;
        let digits = self.line_count().to_string().len().max(2);
        let gutter_width = char_width * digits as f64 + pad * 2.0;
        let inner = Rect::from_xywh(
            rect.x() + pad,
            rect.y() + pad,
            (rect.width() - 2.0 * pad).max(0.0),
            (rect.height() - 2.0 * pad).max(0.0),
        );
        let gutter = Rect::from_xywh(
            inner.x(),
            inner.y(),
            gutter_width.min(inner.width()),
            inner.height(),
        );
        let text_area = Rect::from_xywh(
            gutter.right() + pad,
            inner.y(),
            (inner.right() - reserve - 4.0 - (gutter.right() + pad)).max(0.0),
            (inner.bottom() - reserve - 4.0 - inner.y()).max(0.0),
        );
        CodeMetrics {
            text_area,
            gutter,
            line_height,
            char_width,
        }
    }

    fn content_size(&self, theme: &Theme, metrics: &CodeMetrics) -> (f64, f64) {
        let height = self.line_count() as f64 * metrics.line_height + theme.spacing.sm;
        let width = self.max_chars as f64 * metrics.char_width + theme.spacing.lg;
        (width, height)
    }

    fn update_bounds(&mut self, rect: Rect, theme: &Theme, text: &dyn TextLayout) -> CodeMetrics {
        let metrics = self.metrics(rect, theme, text);
        let (width, height) = self.content_size(theme, &metrics);
        self.vertical.adjustment_mut().set_bounds(
            0.0,
            height.max(metrics.text_area.height()),
            metrics.text_area.height(),
        );
        self.horizontal.adjustment_mut().set_bounds(
            0.0,
            width.max(metrics.text_area.width()),
            metrics.text_area.width(),
        );
        metrics
    }

    pub fn vertical_offset(&self) -> f64 {
        self.vertical.adjustment().value()
    }

    pub fn horizontal_offset(&self) -> f64 {
        self.horizontal.adjustment().value()
    }

    pub fn set_vertical_offset(&mut self, offset: f64) {
        self.vertical.adjustment_mut().set_value(offset);
    }

    /// Scrolls by `dx`/`dy` pixels (wheel, Shift+wheel).
    pub fn scroll(&mut self, dx: f64, dy: f64, rect: Rect, theme: &Theme, text: &dyn TextLayout) {
        self.update_bounds(rect, theme, text);
        if dx != 0.0 {
            self.horizontal.on_scroll(dx, rect);
        }
        if dy != 0.0 {
            self.vertical.on_scroll(dy, rect);
        }
    }

    /// Scrolls so that the cursor is visible (after editing or moving).
    pub fn ensure_cursor_visible(&mut self, rect: Rect, theme: &Theme, text: &dyn TextLayout) {
        let metrics = self.update_bounds(rect, theme, text);
        let line = self.cursor_line();
        let top = line as f64 * metrics.line_height;
        let bottom = top + metrics.line_height;
        let value = self.vertical.adjustment().value();
        let page = metrics.text_area.height();
        if top < value {
            self.vertical.adjustment_mut().set_value(top);
        } else if bottom > value + page {
            self.vertical.adjustment_mut().set_value(bottom - page);
        }

        let start = self.starts[self.cursor_line()];
        let prefix = expand_tabs(&self.text[start..self.cursor], self.tab_width);
        let x = text
            .measure(&prefix, theme.typography.body.size, weight::NORMAL)
            .width;
        let h = self.horizontal.adjustment().value();
        let width = metrics.text_area.width();
        if x < h {
            self.horizontal.adjustment_mut().set_value(x - 4.0);
        } else if x + 4.0 > h + width {
            self.horizontal.adjustment_mut().set_value(x + 4.0 - width);
        }
    }

    /// Sets scrollbar highlighting when the cursor is over them.
    pub fn set_scroll_hover(&mut self, rect: Rect, theme: &Theme, point: Option<Point>) {
        let point = point.unwrap_or(Point::new(-1.0, -1.0));
        self.vertical
            .set_hovered(self.vertical.thumb_at(rect, theme, point));
        self.horizontal
            .set_hovered(self.horizontal.thumb_at(rect, theme, point));
    }

    /// Starts dragging a scrollbar; `true` when the click hit a scrollbar.
    pub fn begin_scroll_drag(&mut self, rect: Rect, theme: &Theme, point: Point) -> bool {
        if self.vertical.begin_drag(point, rect, theme) {
            return true;
        }
        self.horizontal.begin_drag(point, rect, theme)
    }

    pub fn drag_scroll(&mut self, rect: Rect, theme: &Theme, point: Point) {
        self.vertical.drag_to(point, rect, theme);
        self.horizontal.drag_to(point, rect, theme);
    }

    pub fn end_scroll_drag(&mut self) {
        self.vertical.end_drag();
        self.horizontal.end_drag();
    }

    pub fn is_scroll_dragging(&self) -> bool {
        self.vertical.is_dragging() || self.horizontal.is_dragging()
    }

    /// Byte index under the point (mouse click).
    pub fn index_at(&self, rect: Rect, theme: &Theme, text: &dyn TextLayout, point: Point) -> usize {
        let metrics = self.metrics(rect, theme, text);
        if point.y < metrics.text_area.y() {
            return 0;
        }
        let line = (((point.y - metrics.text_area.y()) + self.vertical_offset())
            / metrics.line_height)
            .floor()
            .max(0.0) as usize;
        let line = line.min(self.line_count() - 1);
        let start = self.starts[line];
        let target = (point.x - metrics.text_area.x()) + self.horizontal_offset();
        let end = self.line_end(line);
        let line_text = &self.text[start..end];
        let size = theme.typography.body.size;
        let mut x = 0.0;
        for (index, grapheme) in line_text.grapheme_indices(true) {
            let width = if grapheme == "\t" {
                let spaces =
                    self.tab_width - ((x / metrics.char_width).round() as usize) % self.tab_width;
                spaces as f64 * metrics.char_width
            } else {
                text.measure(grapheme, size, weight::NORMAL).width
            };
            if x + width / 2.0 >= target {
                return start + index;
            }
            x += width;
        }
        end
    }

    /// Line under the point (0-based) — useful for clicking in the gutter.
    pub fn line_at(&self, rect: Rect, theme: &Theme, text: &dyn TextLayout, point: Point) -> usize {
        let metrics = self.metrics(rect, theme, text);
        let line = (((point.y - metrics.text_area.y()) + self.vertical_offset())
            / metrics.line_height)
            .floor()
            .max(0.0) as usize;
        line.min(self.line_count() - 1)
    }

    // ── Rysowanie ───────────────────────────────────────────────────────────

    pub fn paint(&mut self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let metrics = self.update_bounds(rect, &theme, ctx.text);
        let body = theme.typography.body;
        let caption = theme.typography.caption;

        // Płaska powierzchnia edytora — bez ramki i zaokrągleń, jak w nowoczesnych
        // edytorach kodu; obszar tekstu łączy się z paskiem zakładek.
        ctx.scene.fill_rect(rect, colors.view_bg);

        ctx.scene
            .fill_rect(metrics.gutter, colors.shade.scale_alpha(0.35));
        ctx.scene.fill_rect(
            Rect::from_xywh(
                metrics.gutter.right(),
                metrics.gutter.y(),
                1.0,
                metrics.gutter.height(),
            ),
            colors.border,
        );

        let first = (self.vertical_offset() / metrics.line_height)
            .floor()
            .max(0.0) as usize;
        let rows = (metrics.text_area.height() / metrics.line_height).ceil() as usize + 1;
        let last = (first + rows + 1).min(self.line_count());

        let rect_selection = self.rect_selection();
        let selection = if rect_selection.is_none() {
            self.selection()
        } else {
            None
        };
        let current_line = self.cursor_line();

        // Numery linii rysujemy w osobnym clipie — poziome przewijanie
        // nie może ich przesuwać ani zasłaniać.
        ctx.scene.push_clip(metrics.gutter);
        for line in first..last {
            let y =
                metrics.text_area.y() + line as f64 * metrics.line_height - self.vertical_offset();
            if line == current_line && self.focused {
                ctx.scene.fill_rect(
                    Rect::from_xywh(
                        metrics.gutter.x(),
                        y,
                        metrics.gutter.width(),
                        metrics.line_height,
                    ),
                    colors.shade.scale_alpha(0.55),
                );
            }
            let number = (line + 1).to_string();
            ctx.label_right(
                metrics.gutter.right() - theme.spacing.sm,
                y + metrics.line_height / 2.0,
                &number,
                caption.size,
                weight::NORMAL,
                if line == current_line {
                    colors.text
                } else {
                    colors.dim_text
                },
            );
        }
        ctx.scene.pop_clip();

        ctx.scene.push_clip(metrics.text_area);
        for line in first..last {
            let start = self.starts[line];
            let end = self.line_end(line);
            let y =
                metrics.text_area.y() + line as f64 * metrics.line_height - self.vertical_offset();

            if line == current_line && self.focused {
                ctx.scene.fill_rect(
                    Rect::from_xywh(
                        metrics.text_area.x() - 4.0,
                        y,
                        metrics.text_area.width() + 4.0,
                        metrics.line_height,
                    ),
                    colors.shade.scale_alpha(0.55),
                );
            }

            if let Some((line0, left, line1, right)) = rect_selection {
                if line >= line0 && line <= line1 {
                    let line_text = &self.text[start..end];
                    let from = byte_at_grapheme(line_text, left);
                    let to = byte_at_grapheme(line_text, right);
                    let x1 = metrics.text_area.x()
                        + ctx.measure(
                            &expand_tabs(&line_text[..from], self.tab_width),
                            body.size,
                            weight::NORMAL,
                        )
                        - self.horizontal_offset();
                    let x2 = metrics.text_area.x()
                        + ctx.measure(
                            &expand_tabs(&line_text[..to], self.tab_width),
                            body.size,
                            weight::NORMAL,
                        )
                        - self.horizontal_offset();
                    ctx.scene.fill_rect(
                        Rect::from_xywh(
                            x1,
                            y + 1.0,
                            (x2 - x1).max(2.0),
                            (metrics.line_height - 2.0).max(0.0),
                        ),
                        colors.accent.scale_alpha(0.28),
                    );
                }
            } else if let Some((sel_start, sel_end)) = selection {
                let lo = sel_start.max(start);
                let hi = sel_end.min(end);
                if lo < hi {
                    let x1 = metrics.text_area.x()
                        + ctx.measure(
                            &expand_tabs(&self.text[start..lo], self.tab_width),
                            body.size,
                            weight::NORMAL,
                        )
                        - self.horizontal_offset();
                    let x2 = metrics.text_area.x()
                        + ctx.measure(
                            &expand_tabs(&self.text[start..hi], self.tab_width),
                            body.size,
                            weight::NORMAL,
                        )
                        - self.horizontal_offset();
                    ctx.scene.fill_rect(
                        Rect::from_xywh(
                            x1,
                            y + 1.0,
                            (x2 - x1).max(0.0),
                            (metrics.line_height - 2.0).max(0.0),
                        ),
                        colors.accent.scale_alpha(0.28),
                    );
                }
            }

            self.paint_line_text(ctx, &metrics, start, end, y, body.size);
        }

        // Miganie kursora: każda zmiana tekstu, pozycji kursora lub fokusu
        // zaczyna nowy cykl, więc kursor jest od razu widoczny po wpisaniu znaku.
        let now = Instant::now();
        if self.cursor != self.last_cursor
            || self.text.len() != self.last_text_len
            || self.focused != self.last_focused
        {
            self.blink_anchor = now;
            self.last_cursor = self.cursor;
            self.last_text_len = self.text.len();
            self.last_focused = self.focused;
        }
        let blink_on = self.blink_visible_at(now);

        if self.focused && blink_on {
            let line = current_line;
            let start = self.starts[line];
            let prefix = expand_tabs(&self.text[start..self.cursor], self.tab_width);
            let x = metrics.text_area.x() + ctx.measure(&prefix, body.size, weight::NORMAL)
                - self.horizontal_offset();
            let y =
                metrics.text_area.y() + line as f64 * metrics.line_height - self.vertical_offset();
            ctx.scene.fill_rect(
                Rect::from_xywh(x, y + 2.0, 1.6, (metrics.line_height - 4.0).max(0.0)),
                colors.text,
            );
        }
        ctx.scene.pop_clip();

        self.vertical.paint(ctx, rect);
        self.horizontal.paint(ctx, rect);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_line_text(
        &self,
        ctx: &mut PaintCtx,
        metrics: &CodeMetrics,
        start: usize,
        end: usize,
        y: f64,
        size: f64,
    ) {
        if start == end {
            return;
        }
        let theme = *ctx.theme;
        let mut position = start;
        for span in self
            .spans
            .iter()
            .filter(|span| span.start < end && span.end > start)
        {
            let span_start = span.start.max(start);
            let span_end = span.end.min(end);
            if span_start > position {
                self.paint_run(
                    ctx,
                    metrics,
                    position,
                    span_start,
                    start,
                    y,
                    size,
                    theme.colors.text,
                );
            }
            if span_end > span_start {
                self.paint_run(
                    ctx,
                    metrics,
                    span_start,
                    span_end,
                    start,
                    y,
                    size,
                    token_color(span.kind, &theme),
                );
            }
            position = position.max(span_end);
        }
        if position < end {
            self.paint_run(
                ctx,
                metrics,
                position,
                end,
                start,
                y,
                size,
                theme.colors.text,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_run(
        &self,
        ctx: &mut PaintCtx,
        metrics: &CodeMetrics,
        from: usize,
        to: usize,
        line_start: usize,
        y: f64,
        size: f64,
        color: Color,
    ) {
        let prefix = expand_tabs(&self.text[line_start..from], self.tab_width);
        let x = metrics.text_area.x() + ctx.measure(&prefix, size, weight::NORMAL)
            - self.horizontal_offset();
        let column = prefix.chars().count();
        let run = expand_tabs_from(&self.text[from..to], column, self.tab_width);
        ctx.label_left(
            x,
            y + metrics.line_height / 2.0,
            &run,
            size,
            weight::NORMAL,
            color,
        );
    }

    /// Whether the cursor should be visible at a given moment (blink phase).
    fn blink_visible_at(&self, now: Instant) -> bool {
        let cycle = BLINK_CYCLE.as_millis();
        now.duration_since(self.blink_anchor).as_millis() % cycle < cycle / 2
    }

    fn reindex(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        for (index, byte) in self.text.bytes().enumerate() {
            if byte == b'\n' {
                self.starts.push(index + 1);
            }
        }
        self.max_chars = (0..self.starts.len())
            .map(|line| self.line_text(line).graphemes(true).count())
            .max()
            .unwrap_or(0);
        self.cursor = clamp_boundary(&self.text, self.cursor);
        if let Some(anchor) = self.anchor {
            self.anchor = Some(clamp_boundary(&self.text, anchor));
        }
        if let Some((line, column)) = self.rect_anchor {
            let line = line.min(self.line_count() - 1);
            let column = column.min(self.line_text(line).graphemes(true).count());
            self.rect_anchor = Some((line, column));
        }
    }
}

/// Replaces tabs with spaces (for measuring and drawing).
fn expand_tabs(text: &str, tab_width: usize) -> String {
    expand_tabs_from(text, 0, tab_width)
}

/// Like [`expand_tabs`], but counts columns from `start_column` (successive line fragments).
fn expand_tabs_from(text: &str, start_column: usize, tab_width: usize) -> String {
    let tab_width = tab_width.max(1);
    let mut out = String::with_capacity(text.len());
    let mut column = start_column;
    for ch in text.chars() {
        if ch == '\t' {
            let spaces = tab_width - column % tab_width;
            for _ in 0..spaces {
                out.push(' ');
            }
            column += spaces;
        } else {
            out.push(ch);
            column += 1;
        }
    }
    out
}

// Granice ruchu kursora liczone są na klastrach grafemów, nie na znakach:
// strzałka/Backspace przesuwają się o cały znak diakrytyczny, emoji z ZWJ,
// flagę czy modyfikator skóry — tak jak w GTK/Qt.
//
// Cursor motion works on grapheme clusters rather than chars: arrows and
// Backspace move over whole diacritics, ZWJ emoji, flags and skin modifiers.
fn prev_boundary(text: &str, index: usize) -> Option<usize> {
    let index = clamp_boundary(text, index);
    text[..index]
        .grapheme_indices(true)
        .next_back()
        .map(|(i, _)| i)
}

fn next_boundary(text: &str, index: usize) -> Option<usize> {
    let index = clamp_boundary(text, index);
    text[index..]
        .graphemes(true)
        .next()
        .map(|grapheme| index + grapheme.len())
}

fn byte_at_grapheme(text: &str, column: usize) -> usize {
    text.grapheme_indices(true)
        .nth(column)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn clamp_boundary(text: &str, index: usize) -> usize {
    let limit = index.min(text.len());
    let mut last = 0usize;
    for (index, grapheme) in text.grapheme_indices(true) {
        if index == limit || index + grapheme.len() == limit {
            return limit;
        }
        if index > limit {
            break;
        }
        last = index;
    }
    if limit == text.len() {
        limit
    } else {
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::Scene;

    fn theme() -> Theme {
        Theme::light()
    }

    #[test]
    fn insertion_and_line_breaks_keep_cursor_valid() {
        let mut view = CodeView::new();
        view.set_text("hello");
        view.set_cursor(5);
        view.insert_str("\nworld");
        assert_eq!(view.text(), "hello\nworld");
        assert_eq!(view.line_count(), 2);
        assert_eq!(view.line_col(), (2, 6));
        view.move_up(false);
        assert_eq!(view.cursor(), 5);
        view.move_down(false);
        assert_eq!(view.cursor(), 11);
    }

    #[test]
    fn cursor_blinks_and_resets_on_activity() {
        let mut view = CodeView::new();
        let anchor = Instant::now();
        view.blink_anchor = anchor;
        assert!(view.blink_visible_at(anchor));
        assert!(view.blink_visible_at(anchor + Duration::from_millis(500)));
        assert!(!view.blink_visible_at(anchor + Duration::from_millis(700)));
        assert!(view.blink_visible_at(anchor + Duration::from_millis(1300)));
    }

    #[test]
    fn selection_replaces_text_and_survives_unicode() {
        let mut view = CodeView::new();
        view.set_text("Zażółć gęślą jaźń");
        view.set_selection(0, "Zażółć".len());
        view.insert_str("Łódź");
        assert_eq!(view.text(), "Łódź gęślą jaźń");
        assert_eq!(view.cursor(), "Łódź".len());
        view.move_left(false);
        view.move_right(false);
        assert_eq!(view.line_col(), (1, 5));
    }

    #[test]
    fn shift_selection_moves_with_arrows() {
        let mut view = CodeView::new();
        view.set_text("abcdef");
        view.set_cursor(2);
        view.move_right(true);
        view.move_right(true);
        assert_eq!(view.selection(), Some((2, 4)));
        view.move_left(false);
        assert_eq!(view.cursor(), 2);
        assert!(view.selection().is_none());
    }

    #[test]
    fn hit_test_maps_clicks_to_text() {
        let mut view = CodeView::new();
        view.set_text("abc\ndef");
        let theme = theme();
        let text = TextEngine::none();
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 200.0);
        let metrics = view.metrics(rect, &theme, &text);
        let point = Point::new(metrics.text_area.x() + 2.0, metrics.text_area.y() + 2.0);
        assert_eq!(view.index_at(rect, &theme, &text, point), 0);
        let second_line = Point::new(
            metrics.text_area.x() + 2.0,
            metrics.text_area.y() + metrics.line_height + 2.0,
        );
        assert_eq!(view.index_at(rect, &theme, &text, second_line), 4);
    }

    #[test]
    fn tabs_expand_and_paint_without_panicking() {
        let mut view = CodeView::new();
        view.set_text("a\tb");
        view.set_spans(vec![
            Span::new(0, 1, TokenKind::Keyword),
            Span::new(2, 3, TokenKind::String),
        ]);
        let theme = theme();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        view.paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 500.0, 300.0));
        assert_eq!(expand_tabs("a\tb", 4), "a   b");
    }

    #[test]
    fn scrolling_bounds_follow_content() {
        let mut view = CodeView::new();
        view.set_text("line\n".repeat(200));
        let theme = theme();
        let text = TextEngine::none();
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 200.0);
        view.ensure_cursor_visible(rect, &theme, &text);
        assert_eq!(view.vertical_offset(), 0.0);
        view.document_end(false);
        view.ensure_cursor_visible(rect, &theme, &text);
        assert!(view.vertical_offset() > 0.0);
    }

    #[test]
    fn spans_outside_text_are_clipped() {
        let mut view = CodeView::new();
        view.set_text("abc");
        view.set_spans(vec![Span::new(1, 99, TokenKind::Keyword)]);
        assert_eq!(view.spans().len(), 1);
        assert_eq!(view.spans()[0].end, 3);
    }

    #[test]
    fn backspace_removes_whole_grapheme_cluster() {
        // „e” + łączący akcent to jeden klaster — Backspace usuwa całość.
        let mut view = CodeView::new();
        view.set_text("e\u{301}x");
        view.set_cursor("e\u{301}".len());
        assert_eq!(view.line_col(), (1, 2));
        view.backspace();
        assert_eq!(view.text(), "x");
        assert_eq!(view.cursor(), 0);

        // Emoji ZWJ (programistka) też jest jednym klastrem.
        let mut view = CodeView::new();
        view.set_text("\u{1F469}\u{200D}\u{1F4BB}!");
        view.set_cursor("\u{1F469}\u{200D}\u{1F4BB}".len());
        view.backspace();
        assert_eq!(view.text(), "!");
        assert_eq!(view.cursor(), 0);
    }

    #[test]
    fn arrows_move_by_grapheme_cluster() {
        let mut view = CodeView::new();
        view.set_text("a\u{301}b");
        view.set_cursor(0);
        view.move_right(false);
        assert_eq!(view.cursor(), "a\u{301}".len());
        assert_eq!(view.line_col(), (1, 2));
        view.move_right(false);
        assert_eq!(view.cursor(), view.text().len());
        view.move_left(false);
        assert_eq!(view.cursor(), "a\u{301}".len());
    }

    #[test]
    fn vertical_movement_keeps_grapheme_column() {
        let mut view = CodeView::new();
        view.set_text("a\u{301}b\nxy");
        view.set_cursor("a\u{301}".len());
        view.move_down(false);
        // Kolumna 1 grafemu w drugiej linii, nie bajt 3.
        assert_eq!(view.cursor(), 6);
        view.move_up(false);
        assert_eq!(view.cursor(), "a\u{301}".len());
    }

    #[test]
    fn click_lands_on_grapheme_boundary() {
        let mut view = CodeView::new();
        view.set_text("a\u{301}b");
        let theme = theme();
        let text = TextEngine::mono();
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 200.0);
        let metrics = view.metrics(rect, &theme, &text);
        let point = Point::new(
            metrics.text_area.x() + metrics.char_width * 1.2,
            metrics.text_area.y() + 2.0,
        );
        assert_eq!(view.index_at(rect, &theme, &text, point), "a\u{301}".len());
    }

    #[test]
    fn max_column_counts_graphemes() {
        let mut view = CodeView::new();
        view.set_text("a\u{301}a\u{301}a\u{301}");
        assert_eq!(view.max_chars, 3);
    }

    #[test]
    fn word_navigation_uses_code_tokens() {
        let mut view = CodeView::new();
        view.set_text("let x = foo->bar;");
        view.set_cursor(0);
        view.move_word_right(false);
        assert_eq!(view.cursor(), 3);
        view.move_word_right(false);
        assert_eq!(view.cursor(), 5);
        view.move_word_right(false);
        assert_eq!(view.cursor(), 7);
        view.move_word_left(false);
        assert_eq!(view.cursor(), 6);
    }

    #[test]
    fn double_click_selects_operator_token() {
        let mut view = CodeView::new();
        view.set_text("let x = foo->bar;");
        assert!(view.select_word_at(12));
        assert_eq!(view.selected_text(), Some("->"));
        assert_eq!(view.selection(), Some((11, 13)));
    }

    #[test]
    fn rectangular_selection_copies_columns() {
        let mut view = CodeView::new();
        view.set_text("aaa\nbbb\nccc");
        view.set_rect_anchor(1);
        view.extend_rect_to("aaa\nbbb\n".len() + 2);
        assert_eq!(view.rect_selection(), Some((0, 1, 2, 2)));
        assert_eq!(view.selection_text().as_deref(), Some("a\nb\nc"));
        assert!(view.selected_text().is_none());
    }

    #[test]
    fn replacing_a_rectangle_is_one_region_edit() {
        let mut view = CodeView::new();
        view.set_text("aaa\nbbb\nccc");
        view.set_rect_anchor(1);
        view.extend_rect_to("aaa\nbbb\n".len() + 2);
        let (start, removed, inserted) = view.replace_rect("X").unwrap();
        assert_eq!(start, 0);
        assert_eq!(removed, "aaa\nbbb\nccc");
        assert_eq!(inserted, "aXa\nbb\ncc");
        assert_eq!(view.text(), "aXa\nbb\ncc");
        assert_eq!(view.cursor(), 2);
        assert!(view.rect_selection().is_none());
    }

    #[test]
    fn backspace_deletes_only_the_rectangle() {
        let mut view = CodeView::new();
        view.set_text("aaa\nbbb\nccc");
        view.set_rect_anchor(1);
        view.extend_rect_to("aaa\nbbb\n".len() + 2);
        view.backspace();
        assert_eq!(view.text(), "aa\nbb\ncc");
    }

    #[test]
    fn word_deletion_removes_one_token() {
        let mut view = CodeView::new();
        view.set_text("let x = foo->bar;");
        view.set_cursor(view.text().len());
        view.delete_word_backward();
        assert_eq!(view.text(), "let x = foo->bar");

        let mut view = CodeView::new();
        view.set_text("foo->bar;");
        view.set_cursor(3);
        view.delete_word_forward();
        assert_eq!(view.text(), "foobar;");
    }

    #[test]
    fn measurement_is_additive_for_monospace_runs() {
        let text = TextEngine::mono();
        let size = 14.0;
        let whole = text.measure("use std", size, weight::NORMAL).width;
        let parts = text.measure("use", size, weight::NORMAL).width
            + text.measure(" std", size, weight::NORMAL).width;
        assert!((whole - parts).abs() < 0.5, "{whole} vs {parts}");
    }

    #[test]
    fn size_is_stable_without_fonts() {
        let view = CodeView::new();
        let theme = theme();
        let text = TextEngine::none();
        let metrics = view.metrics(Rect::from_xywh(0.0, 0.0, 400.0, 200.0), &theme, &text);
        assert!(metrics.text_area.width() > 0.0);
        assert!(metrics.gutter.width() > 0.0);
        assert!(metrics.text_area.height() > 0.0);
    }
}
