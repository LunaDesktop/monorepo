//! Ruch kursora po słowach — wspólny dla `Entry`, `TextView` i `CodeView`.
//!
//! W trybie prozy dzielimy tekst na segmenty UAX #29 (`split_word_bound_indices`)
//! i bierzemy tylko te z literami/cyframi — interpunkcja jest pomijana jak w GTK.
//! W trybie kodu każdy ciąg bez spacji jest tokenem, więc `->`, `::` albo emoji
//! zaznaczają się i przechodzą jednym ruchem.
//!
//! Oba podziały są zgodne z granicami grafemów, więc kursor nigdy nie rozetnie
//! znaku diakrytycznego ani emoji.
//!
//! Word-wise cursor motion shared by `Entry`, `TextView` and `CodeView`.
//! Prose mode drops punctuation (GTK-like); token mode treats every
//! whitespace-free run as one token (`->`, `::`, emoji). Both are grapheme-safe.

use unicode_segmentation::UnicodeSegmentation;

/// Jak traktować interpunkcję przy ruchu po słowach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WordMode {
    /// Litery i cyfry; interpunkcja i spacje są pomijane (pola tekstowe, proza).
    ///
    /// Letters and digits; punctuation and spaces are skipped (text fields, prose).
    Prose,
    /// Każdy ciąg bez spacji jest tokenem — `->`, `::`, emoji (edytor kodu).
    ///
    /// Every whitespace-free run is a token — `->`, `::`, emoji (code editor).
    Token,
}

/// Zakresy „słów” w kolejności rosnącej (granice bajtowe).
///
/// Word ranges in ascending order (byte offsets).
fn word_spans(text: &str, mode: WordMode) -> Vec<(usize, usize)> {
    match mode {
        WordMode::Prose => text
            .split_word_bound_indices()
            .filter(|(_, segment)| segment.chars().any(char::is_alphanumeric))
            .map(|(start, segment)| (start, start + segment.len()))
            .collect(),
        WordMode::Token => {
            // Ciągi tej samej klasy (słowo / interpunkcja) tworzą jeden token,
            // więc `->`, `::` czy `=>` przechodzą jednym ruchem.
            // Runs of the same class (word / punctuation) form one token, so
            // `->`, `::` and `=>` move in a single step.
            fn class(grapheme: &str) -> u8 {
                if grapheme.chars().all(char::is_whitespace) {
                    0
                } else if grapheme.chars().any(char::is_alphanumeric) {
                    1
                } else {
                    2
                }
            }
            let mut spans = Vec::new();
            let mut current: Option<(usize, u8)> = None;
            for (index, grapheme) in text.grapheme_indices(true) {
                let kind = class(grapheme);
                match current {
                    Some((_, previous)) if previous == kind && kind != 0 => {}
                    _ => {
                        if let Some((from, previous)) = current.take() {
                            if previous != 0 {
                                spans.push((from, index));
                            }
                        }
                        if kind != 0 {
                            current = Some((index, kind));
                        }
                    }
                }
            }
            if let Some((from, _)) = current {
                spans.push((from, text.len()));
            }
            spans
        }
    }
}

/// Start bieżącego słowa (gdy kursor jest w jego wnętrzu) albo poprzedniego.
///
/// Start of the current word (when inside it) or of the previous one.
pub(crate) fn prev_word_boundary(text: &str, index: usize, mode: WordMode) -> usize {
    let index = index.min(text.len());
    let mut previous = 0;
    for (start, end) in word_spans(text, mode) {
        if start >= index {
            break;
        }
        if index <= end {
            return start;
        }
        previous = start;
    }
    previous
}

/// Koniec bieżącego słowa, a gdy kursor stoi w spacji — koniec następnego.
///
/// End of the current word; when the cursor sits in whitespace, the end of the next one.
pub(crate) fn next_word_boundary(text: &str, index: usize, mode: WordMode) -> usize {
    let index = index.min(text.len());
    for (_, end) in word_spans(text, mode) {
        if end > index {
            return end;
        }
    }
    text.len()
}

/// Zakres słowa pod indeksem (dwuklik) — `None` dla czystej spacji.
///
/// Word range at `index` (double click) — `None` on pure whitespace.
pub(crate) fn word_range_at(text: &str, index: usize, mode: WordMode) -> Option<(usize, usize)> {
    let index = index.min(text.len());
    let mut trailing = None;
    for (start, end) in word_spans(text, mode) {
        if start > index {
            break;
        }
        if index < end {
            return Some((start, end));
        }
        if index == end {
            trailing = Some((start, end));
        }
    }
    trailing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_moves_between_words() {
        let text = "hello, brave world";
        assert_eq!(prev_word_boundary(text, text.len(), WordMode::Prose), 13);
        assert_eq!(prev_word_boundary(text, 13, WordMode::Prose), 7);
        assert_eq!(prev_word_boundary(text, 7, WordMode::Prose), 0);
        assert_eq!(prev_word_boundary(text, 0, WordMode::Prose), 0);

        assert_eq!(next_word_boundary(text, 0, WordMode::Prose), 5);
        assert_eq!(next_word_boundary(text, 5, WordMode::Prose), 12);
        assert_eq!(next_word_boundary(text, 12, WordMode::Prose), text.len());
    }

    #[test]
    fn token_mode_stops_on_operators() {
        let text = "foo->bar::baz";
        assert_eq!(next_word_boundary(text, 0, WordMode::Token), 3);
        assert_eq!(next_word_boundary(text, 3, WordMode::Token), 5);
        assert_eq!(next_word_boundary(text, 5, WordMode::Token), 8);
        assert_eq!(prev_word_boundary(text, text.len(), WordMode::Token), 10);
        assert_eq!(prev_word_boundary(text, 10, WordMode::Token), 8);
        assert_eq!(prev_word_boundary(text, 8, WordMode::Token), 5);
    }

    #[test]
    fn double_click_selects_word_or_token() {
        assert_eq!(
            word_range_at("hello world", 2, WordMode::Prose),
            Some((0, 5))
        );
        assert_eq!(
            word_range_at("hello world", 7, WordMode::Prose),
            Some((6, 11))
        );
        assert_eq!(
            word_range_at("hello world", 5, WordMode::Prose),
            Some((0, 5))
        );
        assert_eq!(word_range_at("a -> b", 3, WordMode::Token), Some((2, 4)));
        assert_eq!(word_range_at("   ", 1, WordMode::Prose), None);
    }

    #[test]
    fn grapheme_clusters_are_never_split() {
        let text = "e\u{301}x y";
        assert_eq!(next_word_boundary(text, 0, WordMode::Prose), 4);
        assert_eq!(word_range_at(text, 1, WordMode::Prose), Some((0, 4)));
    }
}
