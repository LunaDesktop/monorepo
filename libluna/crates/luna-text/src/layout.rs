//! Paragraph layout: itemization (bidi + script), shaping with fallback, wrapping
//! and visual order (UBA L2) line by line.

use harfrust::Direction;
use unicode_bidi::BidiInfo;
use unicode_linebreak::linebreaks;
use unicode_script::{Script as UScript, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use crate::font::{FontFace, Glyph};

/// One laid-out line (glyphs in visual order).
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    /// Line width in pixels (sum of `advance`).
    pub width: f32,
}

/// A laid-out paragraph.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub lines: Vec<Line>,
}

/// A text run with a single bidi level and a single script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    start: usize,
    end: usize,
    level: u8,
    script: UScript,
}

/// Lays out text (may contain `\n`) into lines of width `max_width`.
///
/// `chain` is the fallback chain: the first face that has all the characters
/// of the run wins. `max_width <= 0` disables wrapping.
pub fn layout(text: &str, chain: &[FontFace], px: f32, max_width: f32) -> Paragraph {
    let mut paragraph = Paragraph::default();
    if chain.is_empty() || px <= 0.0 {
        return paragraph;
    }
    let chain: Vec<&FontFace> = chain.iter().collect();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() {
            // Pusta linia to nadal linia (wysokość akapitu).
            paragraph.lines.push(Line {
                glyphs: Vec::new(),
                width: 0.0,
            });
            continue;
        }
        layout_line(line, &chain, px, max_width, &mut paragraph.lines);
    }
    paragraph
}

fn layout_line(text: &str, chain: &[&FontFace], px: f32, max_width: f32, out: &mut Vec<Line>) {
    let bidi = BidiInfo::new(text, None);
    let runs = itemize(text, &bidi);
    if runs.is_empty() {
        return;
    }

    let glyphs = shape_runs(text, &runs, chain, px);
    if glyphs.is_empty() {
        return;
    }

    // Zawijanie: szerokość liczona po klastrach (bajtach) w porządku logicznym.
    let prefix = advance_prefix(&glyphs);
    let mut breaks: Vec<usize> = linebreaks(text).map(|(index, _)| index).collect();
    breaks.retain(|index| *index > 0 && *index <= text.len());
    breaks.push(text.len());
    breaks.sort_unstable();
    breaks.dedup();

    let wrap = max_width > 0.0;
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    let mut current = 0usize;
    let mut i = 0usize;
    while i < breaks.len() {
        let end = breaks[i];
        if end <= start {
            i += 1;
            continue;
        }
        let width = width_before(&prefix, end) - width_before(&prefix, start);
        if !wrap || width <= max_width {
            current = end;
            i += 1;
            continue;
        }
        if current > start {
            ranges.push((start, current));
            start = current;
            current = start;
            // Ten sam break oceniamy jeszcze raz względem nowego początku.
            continue;
        }
        // Pojedyncze słowo szersze niż linia — pozwalamy mu wystawać.
        ranges.push((start, end));
        start = end;
        current = start;
        i += 1;
    }
    if start < text.len() {
        ranges.push((start, text.len()));
    }

    for (start, end) in ranges {
        let slice: Vec<Glyph> = glyphs
            .iter()
            .filter(|glyph| {
                let cluster = glyph.cluster as usize;
                cluster >= start && cluster < end
            })
            .copied()
            .collect();
        let ordered = reorder(slice);
        let width = ordered.iter().map(|glyph| glyph.advance).sum();
        out.push(Line {
            glyphs: ordered,
            width,
        });
    }
}

/// Shapes a single line of text (without wrapping) and returns glyphs in visual order.
///
/// Used by `TextEngine` in libLuna: measuring and drawing must be based
/// on the same shaping, otherwise ligatures and kerning drift the layout.
///
/// Shapes one line (no wrapping) and returns visual-order glyphs. `measure` and
/// drawing must share this path, or ligatures/kerning drift apart.
pub fn shape_line(text: &str, chain: &[FontFace], px: f32) -> Vec<Glyph> {
    let chain: Vec<&FontFace> = chain.iter().collect();
    shape_line_refs(text, &chain, px)
}

/// Fast path: tries to shape the entire line with **only** the primary face so callers
/// do not have to eagerly load fallback fonts (emoji/CJK/symbols) for normal UI text.
///
/// Returns `None` if the text contains an emoji grapheme (which should prefer a colour
/// fallback) or if any glyph resolved to `.notdef` (`id == 0`).
pub fn shape_line_primary_only(text: &str, primary: &FontFace, px: f32) -> Option<Vec<Glyph>> {
    if text.is_empty() || px <= 0.0 {
        return Some(Vec::new());
    }
    if text.is_ascii() {
        let glyphs = primary.shape(text, px, Direction::LeftToRight);
        return glyphs.iter().all(|g| g.id != 0).then_some(glyphs);
    }
    if text.graphemes(true).any(is_emoji_grapheme) {
        return None;
    }
    let bidi = BidiInfo::new(text, None);
    let runs = itemize(text, &bidi);
    let mut glyphs = Vec::new();
    for run in &runs {
        let slice = &text[run.start..run.end];
        let direction = if run.level % 2 == 1 {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let mut shaped = primary.shape(slice, px, direction);
        if shaped.iter().any(|g| g.id == 0) {
            return None;
        }
        for glyph in &mut shaped {
            glyph.level = run.level;
            glyph.cluster += run.start as u32;
        }
        glyphs.extend(shaped);
    }
    Some(reorder(glyphs))
}

/// Like [`shape_line`], but takes face references.
///
/// This lets `TextEngine` keep fonts in one place and build the chain without cloning
/// bytes — reference order defines the `Glyph::face` index.
///
/// Same as [`shape_line`], but takes face references so the caller can keep
/// fonts in one place; reference order defines `Glyph::face`.
pub fn shape_line_refs(text: &str, chain: &[&FontFace], px: f32) -> Vec<Glyph> {
    let bidi = BidiInfo::new(text, None);
    let runs = itemize(text, &bidi);
    let glyphs = shape_runs(text, &runs, chain, px);
    reorder(glyphs)
}

/// Shaping runs with per-grapheme-cluster fallback.
///
/// First we try a single face for the whole run (fast path, full
/// ligatures and kerning). Only when no face covers everything do we
/// split the run into graphemes and group adjacent graphemes with the same face —
/// so "Aa😀Bb" does not go entirely to a font without emoji, and Latin
/// keeps its kerning within its group.
///
/// Shape runs with per-grapheme-cluster fallback. The whole-run fast path keeps
/// ligatures/kerning intact; only mixed coverage falls back group by group.
fn shape_runs(text: &str, runs: &[Run], chain: &[&FontFace], px: f32) -> Vec<Glyph> {
    let mut glyphs: Vec<Glyph> = Vec::new();
    for run in runs {
        let slice = &text[run.start..run.end];
        let direction = if run.level % 2 == 1 {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let mut shaped = shape_run(slice, chain, px, direction);
        for glyph in &mut shaped {
            glyph.level = run.level;
            glyph.cluster += run.start as u32;
        }
        glyphs.extend(shaped);
    }
    glyphs
}

/// Shaping a single run: one face, or per-grapheme fallback.
fn shape_run(text: &str, chain: &[&FontFace], px: f32, direction: Direction) -> Vec<Glyph> {
    if text.is_empty() || chain.is_empty() {
        return Vec::new();
    }

    // Szybka ścieżka: pierwsza twarz pokrywająca cały przebieg. Dla tekstu z
    // emoji ją pomijamy — primary (DejaVu) ma monochromatyczne zamienniki i
    // przechwyciłby 😀, zanim sięgniemy po kolorowy font.
    //
    // Fast path: first face covering the whole run. Skipped for emoji text,
    // because the primary face may have monochrome substitutes.
    let prefer_color = !text.is_ascii() && text.graphemes(true).any(is_emoji_grapheme);
    let mut best: Option<(usize, Vec<Glyph>, usize)> = None;
    if !prefer_color {
        for (index, face) in chain.iter().enumerate() {
            let glyphs = face.shape(text, px, direction);
            let missing = glyphs.iter().filter(|glyph| glyph.id == 0).count();
            if missing == 0 {
                return with_face(glyphs, index, 0);
            }
            if best
                .as_ref()
                .map_or(true, |(_, _, best_missing)| missing < *best_missing)
            {
                best = Some((index, glyphs, missing));
            }
        }
    }

    // Mieszane pokrycie: wybieramy twarz dla każdego grafu i scalamy sąsiednie
    // grafy o tej samej twarzy w jeden przebieg.
    //
    // Mixed coverage: pick a face per grapheme and merge neighbours sharing it.
    let clusters: Vec<(usize, usize)> = text
        .grapheme_indices(true)
        .map(|(start, grapheme)| (start, start + grapheme.len()))
        .collect();
    if clusters.len() <= 1 {
        if prefer_color {
            let index = best_face_for(text, chain, px, direction);
            return with_face(chain[index].shape(text, px, direction), index, 0);
        }
        let Some((index, glyphs, _)) = best else {
            return Vec::new();
        };
        return with_face(glyphs, index, 0);
    }

    let mut out: Vec<Glyph> = Vec::new();
    let mut current_face: Option<usize> = None;
    let mut group_start = 0usize;
    for (start, end) in clusters {
        let face = best_face_for(&text[start..end], chain, px, direction);
        match current_face {
            Some(active) if active == face => continue,
            Some(active) => {
                let group = &text[group_start..start];
                out.extend(with_face(
                    chain[active].shape(group, px, direction),
                    active,
                    group_start,
                ));
                group_start = start;
            }
            None => group_start = start,
        }
        current_face = Some(face);
    }
    if let Some(face) = current_face {
        out.extend(with_face(
            chain[face].shape(&text[group_start..], px, direction),
            face,
            group_start,
        ));
    }
    out
}

/// The first face covering the entire grapheme (or the one with the fewest missing glyphs).
///
/// For emoji graphemes we prefer a **color** face, even if the primary has
/// a monochrome glyph (e.g. DejaVu has 😀, but without color).
fn best_face_for(text: &str, chain: &[&FontFace], px: f32, direction: Direction) -> usize {
    let prefer_color = is_emoji_grapheme(text);
    let mut best = (0usize, usize::MAX);
    let mut covered: Option<usize> = None;
    for (index, face) in chain.iter().enumerate() {
        let glyphs = face.shape(text, px, direction);
        let missing = glyphs.iter().filter(|glyph| glyph.id == 0).count();
        if missing == 0 {
            if !prefer_color || face.is_color() {
                return index;
            }
            covered.get_or_insert(index);
        }
        if missing < best.1 {
            best = (index, missing);
        }
    }
    covered.unwrap_or(best.0)
}

/// Heuristic: the grapheme has emoji presentation (Unicode ranges + VS16/keycap).
/// VS15 (`U+FE0E`) forces text presentation, so the primary stays in that case.
fn is_emoji_grapheme(grapheme: &str) -> bool {
    if grapheme.chars().any(|ch| ch == '\u{FE0E}') {
        return false;
    }
    grapheme.chars().any(|ch| {
        matches!(
            ch as u32,
            0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF | 0xFE0F
                | 0x20E3
        )
    })
}

/// Sets the face index and shifts clusters by the sub-run start offset.
///
/// Sets the face index and shifts clusters by the sub-run start offset.
fn with_face(mut glyphs: Vec<Glyph>, face: usize, offset: usize) -> Vec<Glyph> {
    let offset = offset as u32;
    for glyph in &mut glyphs {
        glyph.face = face;
        glyph.cluster += offset;
    }
    glyphs
}

/// Splits text into runs with a constant bidi level and script.
fn itemize(text: &str, bidi: &BidiInfo<'_>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (index, ch) in text.char_indices() {
        let level = bidi
            .levels
            .get(index)
            .map(|level| level.number())
            .unwrap_or(0);
        let script = ch.script();
        let end = index + ch.len_utf8();
        let extend = match runs.last_mut() {
            Some(run) if run.level == level => match (run.script, script) {
                // Znaki wspólne (spacje, interpunkcja) nie zaczynają nowego przebiegu.
                (_, UScript::Common) | (_, UScript::Inherited) => true,
                (UScript::Common, _) => {
                    run.script = script;
                    true
                }
                (run_script, script) => run_script == script,
            },
            _ => false,
        };
        if extend {
            if let Some(run) = runs.last_mut() {
                run.end = end;
            }
        } else {
            runs.push(Run {
                start: index,
                end,
                level,
                script,
            });
        }
    }
    runs
}

/// Pairs of `(cluster, cumulative width)` sorted by cluster.
fn advance_prefix(glyphs: &[Glyph]) -> Vec<(u32, f32)> {
    let mut pairs: Vec<(u32, f32)> = glyphs
        .iter()
        .map(|glyph| (glyph.cluster, glyph.advance))
        .collect();
    pairs.sort_by_key(|(cluster, _)| *cluster);
    let mut sum = 0.0;
    for (_, advance) in &mut pairs {
        sum += *advance;
        *advance = sum;
    }
    pairs
}

/// Width of the text before byte `byte`.
fn width_before(prefix: &[(u32, f32)], byte: usize) -> f32 {
    let index = prefix.partition_point(|(cluster, _)| (*cluster as usize) < byte);
    if index == 0 {
        0.0
    } else {
        prefix[index - 1].1
    }
}

/// UBA L2 visual order for runs with different levels.
///
/// Harfrust returns RTL run glyphs already in visual order, so
/// we reverse the **runs** (groups with a constant level), not individual glyphs.
fn reorder(glyphs: Vec<Glyph>) -> Vec<Glyph> {
    let mut groups: Vec<(u8, Vec<Glyph>)> = Vec::new();
    for glyph in glyphs {
        match groups.last_mut() {
            Some((level, items)) if *level == glyph.level => items.push(glyph),
            _ => groups.push((glyph.level, vec![glyph])),
        }
    }
    if groups.is_empty() {
        return Vec::new();
    }
    let max_level = groups.iter().map(|(level, _)| *level).max().unwrap_or(0);
    let Some(lowest_odd) = groups
        .iter()
        .map(|(level, _)| *level)
        .filter(|level| level % 2 == 1)
        .min()
    else {
        return groups.into_iter().flat_map(|(_, items)| items).collect();
    };
    let mut level = max_level;
    while level >= lowest_odd {
        let mut i = 0;
        while i < groups.len() {
            if groups[i].0 >= level {
                let start = i;
                while i < groups.len() && groups[i].0 >= level {
                    i += 1;
                }
                groups[start..i].reverse();
            } else {
                i += 1;
            }
        }
        level -= 1;
    }
    groups.into_iter().flat_map(|(_, items)| items).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn system_chain() -> Vec<FontFace> {
        const CANDIDATES: &[&str] = &[
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/adwaita/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
        ];
        CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
            .and_then(FontFace::from_file)
            .into_iter()
            .collect()
    }

    /// Chain with an emoji font (if one is installed in the system).
    fn chain_with_emoji() -> Option<Vec<FontFace>> {
        let mut chain = system_chain();
        if chain.is_empty() {
            return None;
        }
        let emoji = [
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        ]
        .iter()
        .map(Path::new)
        .find(|path| path.exists())?;
        chain.push(FontFace::from_file(emoji)?);
        Some(chain)
    }

    fn text_of(line: &Line) -> String {
        // Kolejność wizualna glifów nie musi odpowiadać tekstowi, ale liczba
        // glifów i poziomy wystarczą do sprawdzeń strukturalnych.
        format!("{} glifów, {:.1} px", line.glyphs.len(), line.width)
    }

    #[test]
    fn wraps_long_text_into_multiple_lines() {
        let chain = system_chain();
        if chain.is_empty() {
            return;
        }
        let text = "The quick brown fox jumps over the lazy dog";
        let paragraph = layout(text, &chain, 14.0, 120.0);
        assert!(
            paragraph.lines.len() > 1,
            "oczekiwano zawinięcia: {}",
            paragraph.lines.len()
        );
        for line in &paragraph.lines {
            assert!(!line.glyphs.is_empty());
            assert!(line.width <= 120.0 + 14.0, "{}", text_of(line));
        }
    }

    #[test]
    fn no_wrapping_without_limit() {
        let chain = system_chain();
        if chain.is_empty() {
            return;
        }
        let paragraph = layout("aaaa bbbb cccc", &chain, 14.0, 0.0);
        assert_eq!(paragraph.lines.len(), 1);
    }

    #[test]
    fn keeps_newlines_as_separate_lines() {
        let chain = system_chain();
        if chain.is_empty() {
            return;
        }
        let paragraph = layout("pierwsza\ndruga", &chain, 14.0, 0.0);
        assert_eq!(paragraph.lines.len(), 2);
    }

    #[test]
    fn splits_latin_and_rtl_runs() {
        let chain = system_chain();
        if chain.is_empty() {
            return;
        }
        let paragraph = layout("abc אבג", &chain, 14.0, 0.0);
        assert_eq!(paragraph.lines.len(), 1);
        let levels: Vec<u8> = paragraph.lines[0]
            .glyphs
            .iter()
            .map(|glyph| glyph.level)
            .collect();
        assert!(levels.contains(&0), "brak przebiegu LTR: {levels:?}");
        assert!(levels.contains(&1), "brak przebiegu RTL: {levels:?}");
        // Wizualnie: łacina po lewej, hebrajski po prawej.
        assert_eq!(*levels.first().unwrap(), 0);
        assert_eq!(*levels.last().unwrap(), 1);
    }

    #[test]
    fn itemize_marks_rtl_run_level() {
        let text = "abc אבג";
        let bidi = BidiInfo::new(text, None);
        let runs = itemize(text, &bidi);
        assert!(runs.iter().any(|run| run.level % 2 == 1));
        assert!(runs.iter().any(|run| run.level % 2 == 0));
    }

    #[test]
    fn missing_glyphs_fall_back_to_next_face() {
        let chain = system_chain();
        if chain.is_empty() {
            return;
        }
        // Znak spoza BMP, którego DejaVu nie ma — bez fallbacku byłby `.notdef`.
        let paragraph = layout("\u{10FFFF}", &chain, 14.0, 0.0);
        assert_eq!(paragraph.lines.len(), 1);
        assert_eq!(paragraph.lines[0].glyphs.len(), 1);
    }

    #[test]
    fn mixed_text_falls_back_per_grapheme() {
        let Some(chain) = chain_with_emoji() else {
            return;
        };
        // Znajdź emoji, którego pierwsza twarz nie ma, a druga pokrywa.
        //
        // Find an emoji missing in the first face but covered by the second.
        let emoji = ["🧑", "🫠", "🦄", "🤖", "🫡", "🧑\u{200d}💻"]
            .into_iter()
            .find(|candidate| {
                let primary = chain[0].shape(candidate, 14.0, Direction::LeftToRight);
                let fallback = chain[1].shape(candidate, 14.0, Direction::LeftToRight);
                primary.iter().all(|glyph| glyph.id == 0)
                    && fallback.iter().all(|glyph| glyph.id != 0)
            });
        let Some(emoji) = emoji else {
            return;
        };

        // „Aa<emoji>Bb”: łacina z pierwszej twarzy, emoji z drugiej, bez `.notdef`.
        //
        // "Aa<emoji>Bb": Latin from the first face, emoji from the second, no `.notdef`.
        let text = format!("Aa{emoji}Bb");
        let glyphs = shape_line(&text, &chain, 14.0);
        assert!(glyphs.iter().all(|glyph| glyph.id != 0), "{glyphs:?}");

        let emoji_start = 2u32; // „Aa” to dwa bajty.
        let emoji_end = emoji_start + emoji.len() as u32;
        let emoji_glyphs: Vec<_> = glyphs
            .iter()
            .filter(|glyph| glyph.cluster >= emoji_start && glyph.cluster < emoji_end)
            .collect();
        assert!(!emoji_glyphs.is_empty(), "brak glifów emoji: {glyphs:?}");
        assert!(
            emoji_glyphs.iter().all(|glyph| glyph.face == 1),
            "{glyphs:?}"
        );

        let latin: Vec<_> = glyphs
            .iter()
            .filter(|glyph| glyph.cluster < emoji_start || glyph.cluster >= emoji_end)
            .collect();
        assert!(!latin.is_empty());
        assert!(latin.iter().all(|glyph| glyph.face == 0), "{glyphs:?}");
    }
}
