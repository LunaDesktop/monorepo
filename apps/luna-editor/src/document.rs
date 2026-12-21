//! Model dokumentu: tekst, kursor, undo/redo i wejście/wyjście plików.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use libluna_i18n::LunaI18n;
use libluna_widgets::CodeView;
use unicode_segmentation::UnicodeSegmentation;

use crate::syntax::{self, Language};

/// Maksymalny rozmiar otwieranego pliku (32 MiB).
pub const MAX_FILE_SIZE: u64 = 32 * 1024 * 1024;
/// Ile kroków pamięta undo.
const UNDO_LIMIT: usize = 500;

/// Sposób zapisu końców linii.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }
}

/// Jedna zmiana tekstu (podstawa undo/redo).
#[derive(Debug, Clone)]
struct Edit {
    start: usize,
    removed: String,
    inserted: String,
    cursor_before: usize,
}

/// Otwarty dokument (jedna zakładka).
pub struct Document {
    i18n: Rc<RefCell<LunaI18n>>,
    pub view: CodeView,
    pub path: Option<PathBuf>,
    pub language: Language,
    pub line_ending: LineEnding,
    pub bom: bool,
    pub dirty: bool,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl Document {
    pub fn new() -> Self {
        Self::new_with_i18n(Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    pub fn new_with_i18n(i18n: Rc<RefCell<LunaI18n>>) -> Self {
        let mut view = CodeView::new();
        view.set_focused(true);
        Self {
            i18n,
            view,
            path: None,
            language: Language::Plain,
            line_ending: LineEnding::Lf,
            bom: false,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn with_text(path: Option<PathBuf>, text: &str) -> Self {
        Self::with_text_and_i18n(path, text, Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    pub fn with_text_and_i18n(
        path: Option<PathBuf>,
        text: &str,
        i18n: Rc<RefCell<LunaI18n>>,
    ) -> Self {
        let mut document = Self::new_with_i18n(i18n);
        document.language = path
            .as_deref()
            .map(Language::from_path)
            .unwrap_or(Language::Plain);
        document.path = path;
        document.view.set_text(text);
        document.rehighlight();
        document
    }

    /// Ładuje plik z dysku.
    pub fn load(path: PathBuf) -> Result<Self, String> {
        Self::load_with_i18n(path, Rc::new(RefCell::new(crate::i18n::new("en"))))
    }

    pub fn load_with_i18n(path: PathBuf, i18n: Rc<RefCell<LunaI18n>>) -> Result<Self, String> {
        let loaded = read_document(&path, &i18n.borrow())?;
        let mut document = Self::new_with_i18n(i18n);
        document.language = Language::from_path(&path);
        document.line_ending = loaded.line_ending;
        document.bom = loaded.bom;
        document.path = Some(path);
        document.view.set_text(loaded.text);
        document.rehighlight();
        Ok(document)
    }

    fn tr(&self, key: &str) -> String {
        self.i18n.borrow().tr(key).to_owned()
    }

    /// Nazwa pliku albo „Bez tytułu”.
    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| self.tr("Untitled"))
    }

    /// Etykieta zakładki (ze znacznikiem niezapisanych zmian).
    pub fn tab_title(&self) -> String {
        if self.dirty {
            format!("● {}", self.name())
        } else {
            self.name()
        }
    }

    pub fn file_label(&self) -> String {
        self.path
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.tr("Untitled"))
    }

    pub fn is_empty_untitled(&self) -> bool {
        self.path.is_none() && self.view.is_empty() && !self.dirty
    }

    pub fn rehighlight(&mut self) {
        let spans = syntax::highlight(self.view.text(), self.language);
        self.view.set_spans(spans);
    }

    fn record(&mut self, start: usize, removed: String, inserted: String, cursor_before: usize) {
        self.undo.push(Edit {
            start,
            removed,
            inserted,
            cursor_before,
        });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.rehighlight();
    }

    fn replace_selection(&mut self, insert: &str) {
        let cursor_before = self.view.cursor();
        // Prostokąt: jedna zmiana otaczającego regionu (undo = jeden krok).
        if self.view.rect_selection().is_some() {
            if let Some((start, removed, inserted)) = self.view.replace_rect(insert) {
                self.record(start, removed, inserted, cursor_before);
            }
            return;
        }
        let (start, end) = self
            .view
            .selection()
            .unwrap_or((self.view.cursor(), self.view.cursor()));
        let removed = self.view.text()[start..end].to_owned();
        self.view.replace_range(start, end, insert);
        self.record(start, removed, insert.to_owned(), cursor_before);
    }

    /// Usuwa prostokąt jako jedną zmianę; `true`, gdy zaznaczenie było prostokątne.
    fn delete_rect(&mut self) -> bool {
        if self.view.rect_selection().is_none() {
            return false;
        }
        let cursor_before = self.view.cursor();
        if let Some((start, removed, inserted)) = self.view.replace_rect("") {
            self.record(start, removed, inserted, cursor_before);
        }
        true
    }

    pub fn insert_text(&mut self, text: &str) {
        let plain: String = text
            .chars()
            .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
            .collect();
        if plain.is_empty() {
            return;
        }
        if self.try_auto_pair(&plain) {
            return;
        }
        self.replace_selection(&plain);
    }

    /// Automatyczne domykanie nawiasów i cudzysłowów.
    ///
    /// - pojedynczy znak zamykający nad identycznym znakiem → kursor przeskakuje,
    /// - pojedynczy znak otwierający z zaznaczeniem → owija zaznaczenie,
    /// - pojedynczy znak otwierający bez zaznaczenia → wstawia parę, kursor w środku.
    ///
    /// Auto-closing brackets and quotes: skip over a closing char, wrap the
    /// selection, or insert an empty pair with the caret in the middle.
    fn try_auto_pair(&mut self, plain: &str) -> bool {
        let mut chars = plain.chars();
        let Some(ch) = chars.next() else {
            return false;
        };
        if chars.next().is_some() {
            return false;
        }
        // Prostokąt obsługuje `replace_selection` — pary tylko dla kursora/zwykłego zaznaczenia.
        if self.view.rect_selection().is_some() {
            return false;
        }
        let cursor = self.view.cursor();
        let prev = self.view.text()[..cursor].chars().next_back();
        let next = self.view.text()[cursor..].chars().next();

        // Domykanie: taki sam znak już stoi za kursorem — tylko przeskocz.
        if is_closing(ch) && !self.view.has_selection() && next == Some(ch) {
            let position = next_boundary(self.view.text(), cursor);
            self.view.set_cursor(position);
            return true;
        }

        let Some(close) = auto_pair_for(ch) else {
            return false;
        };

        // Cudzysłowy nie tworzą pary w środku słowa (`don't`, `&'a`).
        if matches!(ch, '\'' | '"' | '`') {
            if prev.is_some_and(char::is_alphanumeric) || prev == Some('&') {
                return false;
            }
            if next.is_some_and(char::is_alphanumeric) {
                return false;
            }
        }

        // Zaznaczenie: owiń parą i zostaw wnętrze zaznaczone.
        if let Some((start, end)) = self.view.selection() {
            let selected = self.view.text()[start..end].to_owned();
            let wrapped = format!("{ch}{selected}{close}");
            let cursor_before = cursor;
            self.view.replace_range(start, end, &wrapped);
            self.record(start, selected.clone(), wrapped, cursor_before);
            let inner = start + ch.len_utf8();
            self.view.set_selection(inner, inner + selected.len());
            return true;
        }

        // Pusta para z kursorem w środku.
        let pair = format!("{ch}{close}");
        let cursor_before = cursor;
        self.view.replace_range(cursor, cursor, &pair);
        self.record(cursor, String::new(), pair, cursor_before);
        self.view.set_cursor(cursor + ch.len_utf8());
        true
    }

    /// Przełącza komentarz liniowy na zaznaczonych liniach (Ctrl+/).
    ///
    /// Toggles line comments on the selected lines (Ctrl+/).
    pub fn toggle_comment(&mut self) {
        let Some(prefix) = self.language.line_comment() else {
            return;
        };
        let (first, last) = match self.view.selection() {
            Some((start, end)) => {
                let last_byte = if end > start { end - 1 } else { end };
                (self.view.line_of(start), self.view.line_of(last_byte))
            }
            None => {
                let line = self.view.cursor_line();
                (line, line)
            }
        };
        let start = self.view.line_start(first);
        let end = self.view.line_end(last);
        let region = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        let had_selection = self.view.has_selection();

        let lines: Vec<&str> = region.split('\n').collect();
        let filled: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let remove = !filled.is_empty()
            && filled
                .iter()
                .all(|line| line.trim_start().starts_with(prefix));

        let mut output = String::with_capacity(region.len() + lines.len() * prefix.len());
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                output.push('\n');
            }
            let indent_len = line.len() - line.trim_start().len();
            let (indent, rest) = line.split_at(indent_len);
            output.push_str(indent);
            if remove {
                let stripped = rest.strip_prefix(prefix).unwrap_or(rest);
                output.push_str(stripped.strip_prefix(' ').unwrap_or(stripped));
            } else {
                output.push_str(prefix);
                if !rest.is_empty() && !rest.starts_with(' ') {
                    output.push(' ');
                }
                output.push_str(rest);
            }
        }
        if output == region {
            return;
        }

        self.view.replace_range(start, end, &output);
        self.record(start, region, output.clone(), cursor_before);
        if had_selection {
            self.view.set_selection(start, start + output.len());
        } else {
            let offset = cursor_before.saturating_sub(start);
            let moved = if remove {
                offset.saturating_sub(prefix.len() + 1)
            } else {
                offset + prefix.len() + 1
            };
            self.view.set_cursor(start + moved.min(output.len()));
        }
    }

    /// Wkleja tekst ze schowka — dosłownie, bez automatycznych par.
    ///
    /// Pastes clipboard text literally, without auto-pairing.
    pub fn paste_text(&mut self, text: &str) {
        let plain: String = text
            .chars()
            .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
            .collect();
        if plain.is_empty() {
            return;
        }
        self.replace_selection(&plain);
    }

    /// Zamienia dopasowania `(start, end)` na `replacement` jako jedną zmianę undo.
    /// Zwraca liczbę rzeczywiście zmienionych wystąpień.
    pub fn replace_matches(&mut self, matches: &[(usize, usize)], replacement: &str) -> usize {
        let text = self.view.text().to_owned();
        let mut valid: Vec<(usize, usize)> = Vec::with_capacity(matches.len());
        let mut last = 0usize;
        for &(start, end) in matches {
            if start < last || start > end || end > text.len() {
                continue;
            }
            if text.get(start..end).is_none() {
                continue;
            }
            valid.push((start, end));
            last = end;
        }
        if valid.is_empty() {
            return 0;
        }
        let cursor_before = self.view.cursor();
        if valid.len() == 1 {
            let (start, end) = valid[0];
            let removed = text[start..end].to_owned();
            if removed == replacement {
                return 0;
            }
            self.view.replace_range(start, end, replacement);
            self.record(start, removed, replacement.to_owned(), cursor_before);
            return 1;
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0usize;
        for &(start, end) in &valid {
            out.push_str(&text[last..start]);
            out.push_str(replacement);
            last = end;
        }
        out.push_str(&text[last..]);
        if out == text {
            return 0;
        }
        self.view.replace_range(0, text.len(), &out);
        self.record(0, text, out, cursor_before);
        valid.len()
    }

    /// Zamienia całą treść dokumentu (np. wynik wtyczki).
    pub fn replace_all(&mut self, text: &str) {
        let plain: String = text
            .chars()
            .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
            .collect();
        let removed = self.view.text().to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(0, removed.len(), &plain);
        self.record(0, removed, plain, cursor_before);
    }

    /// Dopisuje tekst na końcu dokumentu.
    pub fn append(&mut self, text: &str) {
        let plain: String = text
            .chars()
            .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
            .collect();
        if plain.is_empty() {
            return;
        }
        let start = self.view.text().len();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, start, &plain);
        self.record(start, String::new(), plain, cursor_before);
    }

    pub fn newline(&mut self) {
        let cursor = self.view.cursor();
        let line = self.view.cursor_line();
        let line_start = self.view.line_start(line);
        let indent: String = self.view.text()[line_start..cursor]
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect();
        let previous = self.view.text()[..cursor].chars().next_back();
        let extra = if matches!(previous, Some('{' | '(' | '[' | ':')) {
            "    "
        } else {
            ""
        };
        self.replace_selection(&format!("\n{indent}{extra}"));
    }

    pub fn backspace(&mut self) {
        if self.delete_rect() {
            return;
        }
        let (start, end) = if let Some(selection) = self.view.selection() {
            selection
        } else if self.view.cursor() == 0 {
            return;
        } else {
            let cursor = self.view.cursor();
            let prev = prev_boundary(self.view.text(), cursor);
            let open = self.view.text()[prev..cursor].chars().next();
            let close = self.view.text()[cursor..].chars().next();
            // Backspace między pustą parą `()`/`""` usuwa obie połówki.
            let empty_pair = matches!((open, close), (Some(open), Some(close)) if auto_pair_for(open) == Some(close));
            if empty_pair {
                (prev, next_boundary(self.view.text(), cursor))
            } else {
                (prev, cursor)
            }
        };
        let removed = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, end, "");
        self.record(start, removed, String::new(), cursor_before);
    }

    pub fn delete_forward(&mut self) {
        if self.delete_rect() {
            return;
        }
        let (start, end) = if let Some(selection) = self.view.selection() {
            selection
        } else if self.view.cursor() >= self.view.text().len() {
            return;
        } else {
            (
                self.view.cursor(),
                next_boundary(self.view.text(), self.view.cursor()),
            )
        };
        let removed = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, end, "");
        self.record(start, removed, String::new(), cursor_before);
    }

    /// Usuwa token przed kursorem (Ctrl+Backspace) — z undo, jak zwykły Backspace.
    ///
    /// Deletes the token before the cursor (Ctrl+Backspace), undo-aware.
    pub fn delete_word_backward(&mut self) {
        if self.delete_rect() {
            return;
        }
        let (start, end) = if let Some(selection) = self.view.selection() {
            selection
        } else {
            let start = self.view.word_start_before_cursor();
            if start >= self.view.cursor() {
                return;
            }
            (start, self.view.cursor())
        };
        let removed = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, end, "");
        self.record(start, removed, String::new(), cursor_before);
    }

    /// Usuwa token za kursorem (Ctrl+Delete) — z undo.
    ///
    /// Deletes the token after the cursor (Ctrl+Delete), undo-aware.
    pub fn delete_word_forward(&mut self) {
        if self.delete_rect() {
            return;
        }
        let (start, end) = if let Some(selection) = self.view.selection() {
            selection
        } else {
            let end = self.view.word_end_after_cursor();
            if end <= self.view.cursor() {
                return;
            }
            (self.view.cursor(), end)
        };
        let removed = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, end, "");
        self.record(start, removed, String::new(), cursor_before);
    }

    /// Linie objęte zaznaczeniem (albo linia kursora), 0-based.
    fn selected_lines(&self) -> (usize, usize) {
        if let Some((start, end)) = self.view.selection() {
            let last_byte = if end > start { end - 1 } else { end };
            (self.view.line_of(start), self.view.line_of(last_byte))
        } else {
            let line = self.view.cursor_line();
            (line, line)
        }
    }

    /// Przesuwa zaznaczone linie o `direction` (−1 = w górę, 1 = w dół).
    ///
    /// Moves the selected lines by `direction` (−1 = up, 1 = down).
    pub fn move_lines(&mut self, direction: isize) {
        if direction == 0 {
            return;
        }
        let (first, last) = self.selected_lines();
        let count = self.view.line_count();
        let (region_first, region_last) = if direction < 0 {
            if first == 0 {
                return;
            }
            (first - 1, last)
        } else {
            if last + 1 >= count {
                return;
            }
            (first, last + 1)
        };
        let start = self.view.line_start(region_first);
        let end = if region_last + 1 < count {
            self.view.line_start(region_last + 1)
        } else {
            self.view.text().len()
        };
        let region = self.view.text()[start..end].to_owned();
        let trailing_newline = region.ends_with('\n');
        let body = region.strip_suffix('\n').unwrap_or(&region);
        let mut lines: Vec<&str> = body.split('\n').collect();
        if direction < 0 {
            lines.rotate_left(1);
        } else {
            lines.rotate_right(1);
        }
        let mut rebuilt = lines.join("\n");
        if trailing_newline {
            rebuilt.push('\n');
        }

        let cursor_before = self.view.cursor();
        let (cursor_line, column) = self.view.line_col();
        let column = column.saturating_sub(1);
        let had_selection = self.view.has_selection();
        self.view.replace_range(start, end, &rebuilt);
        self.record(start, region, rebuilt, cursor_before);

        let new_line = (cursor_line as isize - 1 + direction)
            .clamp(0, self.view.line_count() as isize - 1) as usize;
        let line_text = self.view.line_text(new_line);
        let target = self.view.line_start(new_line) + byte_at_grapheme(line_text, column);
        if had_selection {
            let block = last - first;
            let first_new = (first as isize + direction).clamp(0, count as isize - 1) as usize;
            let last_new = (first_new + block).min(self.view.line_count() - 1);
            let sel_start = self.view.line_start(first_new);
            let sel_end = self.view.line_end(last_new);
            self.view.set_selection(sel_start, sel_end);
        } else {
            self.view.set_cursor(target);
        }
    }

    /// Usuwa zaznaczone linie (albo bieżącą) razem z końcem linii — Ctrl+Shift+K.
    ///
    /// Deletes the selected lines (or the current one) including the line break.
    pub fn delete_line(&mut self) {
        let (first, last) = self.selected_lines();
        let count = self.view.line_count();
        let mut start = self.view.line_start(first);
        let end = if last + 1 < count {
            self.view.line_start(last + 1)
        } else {
            self.view.text().len()
        };
        // Pusta ostatnia linia: usuwamy poprzedzający znak nowej linii.
        if start == end && start > 0 {
            start -= 1;
        }
        if start >= end {
            return;
        }
        let removed = self.view.text()[start..end].to_owned();
        let cursor_before = self.view.cursor();
        self.view.replace_range(start, end, "");
        self.record(start, removed, String::new(), cursor_before);
    }

    pub fn tab(&mut self, unindent: bool) {
        let line = self.view.cursor_line();
        let start = self.view.line_start(line);
        if unindent {
            let line_text = self.view.line_text(line);
            let remove = line_text
                .chars()
                .take(self.view.tab_width())
                .take_while(|ch| *ch == ' ')
                .count();
            if remove == 0 {
                return;
            }
            let cursor_before = self.view.cursor();
            let removed = self.view.text()[start..start + remove].to_owned();
            self.view.replace_range(start, start + remove, "");
            self.view.set_cursor(cursor_before.saturating_sub(remove));
            self.record(start, removed, String::new(), cursor_before);
            return;
        }
        let prefix = &self.view.text()[start..self.view.cursor()];
        let column = display_column(prefix, self.view.tab_width());
        let spaces = self.view.tab_width() - column % self.view.tab_width();
        self.replace_selection(&" ".repeat(spaces));
    }

    pub fn undo(&mut self) {
        let Some(edit) = self.undo.pop() else {
            return;
        };
        let end = edit.start + edit.inserted.len();
        self.view.replace_range(edit.start, end, &edit.removed);
        self.view.set_cursor(edit.cursor_before);
        self.redo.push(edit);
        self.dirty = true;
        self.rehighlight();
    }

    pub fn redo(&mut self) {
        let Some(edit) = self.redo.pop() else {
            return;
        };
        let end = edit.start + edit.removed.len();
        self.view.replace_range(edit.start, end, &edit.inserted);
        self.view.set_cursor(edit.start + edit.inserted.len());
        self.undo.push(edit);
        self.dirty = true;
        self.rehighlight();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn copy(&self) -> Option<String> {
        self.view.copy()
    }

    pub fn cut(&mut self) -> Option<String> {
        let text = self.view.cut()?;
        self.dirty = true;
        self.rehighlight();
        Some(text)
    }

    /// Zapisuje dokument pod jego ścieżką.
    pub fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Err(self.tr("The file has no path"));
        };
        write_document(
            &path,
            self.view.text(),
            self.line_ending,
            self.bom,
            &self.i18n.borrow(),
        )?;
        self.dirty = false;
        self.rehighlight();
        Ok(())
    }

    /// Zapisuje dokument pod nową ścieżką i zmienia język.
    pub fn save_as(&mut self, path: PathBuf) -> Result<(), String> {
        write_document(
            &path,
            self.view.text(),
            self.line_ending,
            self.bom,
            &self.i18n.borrow(),
        )?;
        self.language = Language::from_path(&path);
        self.path = Some(path);
        self.dirty = false;
        self.rehighlight();
        Ok(())
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

struct LoadedDocument {
    text: String,
    line_ending: LineEnding,
    bom: bool,
}

fn read_document(path: &Path, i18n: &LunaI18n) -> Result<LoadedDocument, String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(i18n.tr("Not a regular file").to_owned());
    }
    if metadata.len() > MAX_FILE_SIZE {
        return Err(i18n.tr("File is too large").to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.contains(&0) {
        return Err(i18n.tr("Binary file").to_owned());
    }
    let mut text =
        String::from_utf8(bytes).map_err(|_| i18n.tr("The file is not valid UTF-8").to_owned())?;
    let bom = text.starts_with('\u{feff}');
    if bom {
        text.remove(0);
    }
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count();
    let line_ending = if crlf > 0 && crlf == lf {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    };
    if text.contains('\r') {
        text = text.replace("\r\n", "\n").replace('\r', "\n");
    }
    Ok(LoadedDocument {
        text,
        line_ending,
        bom,
    })
}

fn write_document(
    path: &Path,
    text: &str,
    line_ending: LineEnding,
    bom: bool,
    i18n: &LunaI18n,
) -> Result<(), String> {
    let mut content = String::with_capacity(text.len() + 3);
    if bom {
        content.push('\u{feff}');
    }
    match line_ending {
        LineEnding::Lf => content.push_str(text),
        LineEnding::Crlf => content.push_str(&text.replace('\n', "\r\n")),
    }
    let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    if let Some(directory) = directory {
        if !directory.is_dir() {
            return Err(format!(
                "{}: {}",
                directory.display(),
                i18n.tr("Directory does not exist")
            ));
        }
    }
    let temp = temp_path(path);
    if let Err(error) = std::fs::write(&temp, content.as_bytes()) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("{}: {error}", temp.display()));
    }
    if let Ok(metadata) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&temp, metadata.permissions());
    }
    if let Err(error) = std::fs::rename(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("luna-editor");
    let temp = format!(".{name}.tmp-{}", std::process::id());
    path.with_file_name(temp)
}

/// Zamienia `~` na katalog domowy i ścieżkę relatywną na absolutną.
pub fn expand_path(value: &str) -> PathBuf {
    let expanded = if value == "~" {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
    } else if let Some(rest) = value.strip_prefix("~/") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(rest)
    } else {
        PathBuf::from(value)
    };
    if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(expanded)
    }
}

pub fn find_all(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let lowered_text = text.to_lowercase();
    let lowered_query = query.to_lowercase();
    if lowered_text.len() == text.len() && lowered_query.len() == query.len() {
        let mut out = Vec::new();
        let mut offset = 0;
        while let Some(position) = lowered_text[offset..].find(&lowered_query) {
            let start = offset + position;
            out.push((start, start + query.len()));
            offset = start + query.len().max(1);
        }
        out
    } else {
        text.match_indices(query)
            .map(|(start, _)| (start, start + query.len()))
            .collect()
    }
}

fn prev_boundary(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    text[..index]
        .grapheme_indices(true)
        .next_back()
        .map(|(position, _)| position)
        .unwrap_or(0)
}

fn next_boundary(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    text[index..]
        .graphemes(true)
        .next()
        .map(|grapheme| index + grapheme.len())
        .unwrap_or(text.len())
}

/// Indeks bajtowy kolumny grafu w linii.
fn byte_at_grapheme(text: &str, column: usize) -> usize {
    text.grapheme_indices(true)
        .nth(column)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

/// Znak zamykający, który po wpisaniu można „przeskoczyć”.
fn is_closing(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`')
}

/// Domykający znak pary (cudzysłowy domykają się same).
fn auto_pair_for(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' | '\'' | '`' => Some(ch),
        _ => None,
    }
}

fn display_column(text: &str, tab_width: usize) -> usize {
    let mut column = 0;
    for grapheme in text.graphemes(true) {
        if grapheme == "\t" {
            column += tab_width.max(1) - column % tab_width.max(1);
        } else {
            column += 1;
        }
    }
    column
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_restore_text_and_cursor() {
        let mut doc = Document::with_text(None, "hello");
        doc.view.set_cursor(5);
        doc.insert_text(" world");
        assert_eq!(doc.view.text(), "hello world");
        assert!(doc.dirty);
        doc.undo();
        assert_eq!(doc.view.text(), "hello");
        assert_eq!(doc.view.cursor(), 5);
        doc.redo();
        assert_eq!(doc.view.text(), "hello world");
    }

    #[test]
    fn enter_keeps_indentation_and_adds_level_after_brace() {
        let mut doc = Document::with_text(None, "    fn main() {");
        doc.view.set_cursor(doc.view.text().len());
        doc.newline();
        assert_eq!(doc.view.text(), "    fn main() {\n        ");
    }

    #[test]
    fn tab_advances_to_next_stop_and_shift_tab_unindents() {
        let mut doc = Document::with_text(None, "ab");
        doc.view.set_cursor(2);
        doc.tab(false);
        assert_eq!(doc.view.text(), "ab  ");

        let mut indented = Document::with_text(None, "    ab");
        indented.view.set_cursor(indented.view.text().len());
        indented.tab(true);
        assert_eq!(indented.view.text(), "ab");
    }

    #[test]
    fn search_is_case_insensitive_when_lengths_allow() {
        let matches = find_all("Ala ma kota, ala", "ala");
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0], (0, 3));
    }

    #[test]
    fn replace_matches_is_one_undo_step() {
        let mut doc = Document::with_text(None, "ala Ala ala");
        let matches = find_all(doc.view.text(), "ala");
        let count = doc.replace_matches(&matches, "X");
        assert_eq!(count, 3);
        assert_eq!(doc.view.text(), "X X X");
        assert!(doc.dirty);
        doc.undo();
        assert_eq!(doc.view.text(), "ala Ala ala");
    }

    #[test]
    fn replace_matches_single_keeps_surrounding_text() {
        let mut doc = Document::with_text(None, "ala ma kota");
        let count = doc.replace_matches(&[(0, 3)], "Ola");
        assert_eq!(count, 1);
        assert_eq!(doc.view.text(), "Ola ma kota");
    }

    #[test]
    fn expand_path_handles_home_and_relative_paths() {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if let Some(home) = home {
            assert_eq!(expand_path("~/x"), home.join("x"));
        }
        assert!(expand_path("relative.txt").is_absolute());
    }

    #[test]
    fn line_endings_are_detected_and_restored() {
        let dir = std::env::temp_dir().join(format!("luna-editor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crlf.txt");
        std::fs::write(&path, b"a\r\nb\r\n").unwrap();
        let document = Document::load(path.clone()).unwrap();
        assert_eq!(document.line_ending, LineEnding::Crlf);
        assert_eq!(document.view.text(), "a\nb\n");
        let out = dir.join("out.txt");
        write_document(
            &out,
            document.view.text(),
            LineEnding::Crlf,
            false,
            &crate::i18n::new("en"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nb\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_files_are_rejected() {
        let dir = std::env::temp_dir().join(format!("luna-editor-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bin.dat");
        std::fs::write(&path, b"abc\0def").unwrap();
        assert!(read_document(&path, &crate::i18n::new("en")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typing_a_bracket_inserts_a_pair() {
        let mut doc = Document::new();
        doc.insert_text("(");
        assert_eq!(doc.view.text(), "()");
        assert_eq!(doc.view.cursor(), 1);
        doc.insert_text(")");
        assert_eq!(doc.view.text(), "()", "zamykający przeskakuje, nie dubluje");
        assert_eq!(doc.view.cursor(), 2);
    }

    #[test]
    fn wrapping_a_selection_keeps_it_inside() {
        let mut doc = Document::new();
        doc.insert_text("abc");
        doc.view.set_selection(0, 3);
        doc.insert_text("[");
        assert_eq!(doc.view.text(), "[abc]");
        assert_eq!(doc.view.selection(), Some((1, 4)));
        assert_eq!(doc.view.selected_text(), Some("abc"));
    }

    #[test]
    fn apostrophes_inside_words_are_not_paired() {
        let mut doc = Document::new();
        doc.insert_text("don");
        doc.insert_text("'");
        assert_eq!(doc.view.text(), "don'");
        assert_eq!(doc.view.cursor(), 4);
    }

    #[test]
    fn backspace_removes_an_empty_pair() {
        let mut doc = Document::new();
        doc.insert_text("{");
        assert_eq!(doc.view.text(), "{}");
        doc.backspace();
        assert_eq!(doc.view.text(), "");
        assert_eq!(doc.view.cursor(), 0);
    }

    #[test]
    fn auto_pair_is_a_single_undo_step() {
        let mut doc = Document::new();
        doc.insert_text("(");
        doc.undo();
        assert_eq!(doc.view.text(), "");
    }

    #[test]
    fn pasted_brackets_are_literal() {
        let mut doc = Document::new();
        doc.paste_text("(");
        assert_eq!(doc.view.text(), "(", "schowek nie tworzy pary");
        assert_eq!(doc.view.cursor(), 1);
    }

    #[test]
    fn rectangular_delete_is_one_undo_step() {
        let mut doc = Document::new();
        doc.insert_text("aaa\nbbb\nccc");
        doc.view.set_rect_anchor(1);
        doc.view.extend_rect_to("aaa\nbbb\n".len() + 2);
        doc.backspace();
        assert_eq!(doc.view.text(), "aa\nbb\ncc");
        doc.undo();
        assert_eq!(doc.view.text(), "aaa\nbbb\nccc");
    }

    #[test]
    fn moving_lines_swaps_neighbours_and_undoes() {
        let mut doc = Document::new();
        doc.insert_text("one\ntwo\nthree");
        doc.view.set_cursor(doc.view.line_start(1) + 1);
        doc.move_lines(-1);
        assert_eq!(doc.view.text(), "two\none\nthree");
        assert_eq!(doc.view.cursor(), 1, "kursor jedzie z linią");
        doc.move_lines(1);
        assert_eq!(doc.view.text(), "one\ntwo\nthree");
        assert_eq!(doc.view.cursor(), 5);
        doc.undo();
        assert_eq!(doc.view.text(), "two\none\nthree");
    }

    #[test]
    fn moving_the_last_line_down_does_nothing() {
        let mut doc = Document::new();
        doc.insert_text("a\nb");
        doc.view.set_cursor(doc.view.line_start(1));
        doc.move_lines(1);
        assert_eq!(doc.view.text(), "a\nb");
    }

    #[test]
    fn deleting_a_line_removes_its_break() {
        let mut doc = Document::new();
        doc.insert_text("a\nb\nc");
        doc.view.set_cursor(doc.view.line_start(1));
        doc.delete_line();
        assert_eq!(doc.view.text(), "a\nc");
        doc.undo();
        assert_eq!(doc.view.text(), "a\nb\nc");
    }

    #[test]
    fn deleting_the_empty_last_line_trims_the_previous_break() {
        let mut doc = Document::new();
        doc.insert_text("a\nb\n");
        doc.delete_line();
        assert_eq!(doc.view.text(), "a\nb");
    }

    #[test]
    fn deleting_selected_lines_removes_the_block() {
        let mut doc = Document::new();
        doc.insert_text("a\nb\nc\nd");
        doc.view.set_selection(0, "a\nb\n".len());
        doc.delete_line();
        assert_eq!(doc.view.text(), "c\nd");
    }

    #[test]
    fn toggle_comment_works_on_one_and_many_lines() {
        let mut doc = Document::with_text(Some(PathBuf::from("/tmp/x.rs")), "let a = 1;");
        doc.toggle_comment();
        assert_eq!(doc.view.text(), "// let a = 1;");
        doc.toggle_comment();
        assert_eq!(doc.view.text(), "let a = 1;");

        let mut doc = Document::with_text(Some(PathBuf::from("/tmp/x.py")), "a = 1\nb = 2\nc = 3");
        doc.view.set_selection(0, "a = 1\nb = 2".len());
        doc.toggle_comment();
        assert_eq!(doc.view.text(), "# a = 1\n# b = 2\nc = 3");
        doc.toggle_comment();
        assert_eq!(doc.view.text(), "a = 1\nb = 2\nc = 3");
    }
}
