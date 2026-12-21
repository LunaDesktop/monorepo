//! Style instalowane z plików (`*.theme`) — tokeny motywu bez rekompilacji.
//!
//! Obsługiwane są **dwa** zapisy, które można łączyć w jednym pliku:
//!
//! 1. Czytelny dla człowieka (sekcje + myślniki), np.
//!    ```text
//!    ::Name - RedLuna
//!    panel:
//!    -color-bar: red
//!    -round: false
//!    -float: true
//!    -transparent: 40%
//!    ```
//! 2. Dotychczasowy `klucz = wartość` (`colors.text = #eceff4`, `radius.small = 4`).
//!
//! W sekcji `panel` dostępne są: `color-bar`, `round`, `float`, `transparent`
//! (procent przezroczystości) albo `opacity` (procent krycia). Kolory można
//! podawać jako `#rrggbb`, `#rrggbbaa` lub nazwy (`red`, `teal`, `black`…).
//!
//! Nieznane klucze są ignorowane (zgodność w przód). Katalogi wyszukiwania
//! (kolejność = priorytet): `~/.config/luna/themes`, `~/.local/share/luna/themes`,
//! `<prefix>/share/luna/themes` (np. `/usr/local` i `/usr`), a w drzewie źródeł
//! dodatkowo `luna/themes` i `examples/luna/themes`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::appearance::Accent;
use crate::color::Color;
use crate::style::{ColorScheme, Theme};
use crate::window_settings::DecorationsStyle;

/// Nadpisania tokenów motywu wczytane z pliku.
#[derive(Debug, Clone, Default)]
pub struct ThemePatch {
    name: Option<String>,
    description: Option<String>,
    entries: BTreeMap<String, String>,
}

impl ThemePatch {
    /// Parsuje styl z tekstu (nieznane klucze są zachowane, ale ignorowane przy nakładaniu).
    pub fn parse(src: &str) -> Self {
        let mut patch = ThemePatch::default();
        let mut section = String::new();
        // Opcjonalny wariant palety: sekcja `[light]` / `[dark]` albo prefiks `light.` / `dark.`.
        let mut variant: Option<String> = None;
        for raw in src.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            // Human-readable package metadata.
            if let Some(rest) = line.strip_prefix("::") {
                if let Some(value) = parse_metadata(rest, "Name") {
                    patch.name = Some(value);
                } else if let Some(value) = parse_metadata(rest, "Description") {
                    patch.description = Some(value);
                }
                continue;
            }
            // Nagłówek sekcji: `panel:` albo `[panel]`; `[light]`/`[dark]`
            // wybiera wariant palety, a `[light.colors]` łączy oba.
            if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let inner = inner.trim().to_ascii_lowercase();
                if matches!(inner.as_str(), "light" | "dark") {
                    variant = Some(inner);
                    section.clear();
                } else if let Some((head, rest)) = inner.split_once('.') {
                    if matches!(head, "light" | "dark") {
                        variant = Some(head.to_owned());
                        section = rest.to_owned();
                    } else {
                        section = inner;
                    }
                } else {
                    section = inner;
                }
                continue;
            }
            if let Some(head) = line.strip_suffix(':') {
                let head = head.trim();
                if !head.is_empty() && !head.contains([':', '=']) {
                    let head = head.to_ascii_lowercase();
                    if matches!(head.as_str(), "light" | "dark") {
                        variant = Some(head);
                        section.clear();
                    } else {
                        section = head;
                    }
                    continue;
                }
            }
            let Some((key, value)) = split_pair(line) else {
                continue;
            };
            let key = key.trim().trim_start_matches('-').trim();
            let value = strip_inline_comment(value.trim());
            if key.is_empty() || value.is_empty() {
                continue;
            }
            if key == "__name__" || key.eq_ignore_ascii_case("name") {
                patch.name = Some(value.to_owned());
                continue;
            }
            // Klucze z kropką są globalne tylko wtedy, gdy zaczynają się od znanej
            // sekcji tokenów (`colors.*`, `metrics.*`…). Dzięki temu w sekcji można
            // pisać zarówno `-body.size: 14`, jak i `colors.text = white`.
            let global_dotted = [
                "colors.",
                "syntax.",
                "typography.",
                "metrics.",
                "spacing.",
                "radius.",
                "panel.",
                "effects.",
                "decorations.",
                "window.",
            ]
            .iter()
            .any(|prefix| key.starts_with(prefix));
            let base = if section.is_empty() || global_dotted {
                key.to_owned()
            } else {
                format!("{section}.{key}")
            };
            let full = match &variant {
                Some(variant) => format!("{variant}.{base}"),
                None => base,
            };
            patch.entries.insert(normalize_key(&full), value.to_owned());
        }
        patch
    }

    /// Wczytuje styl z pliku.
    pub fn from_file(path: &Path) -> io::Result<ThemePatch> {
        const MAX_THEME_BYTES: u64 = 1024 * 1024;
        const MAX_THEME_LINES: usize = 10_000;
        let metadata = std::fs::metadata(path)?;
        if !metadata.is_file() || metadata.len() > MAX_THEME_BYTES {
            return Err(io::Error::other("plik stylu jest za duży"));
        }
        let src = std::fs::read_to_string(path)?;
        if src.lines().count() > MAX_THEME_LINES {
            return Err(io::Error::other("plik stylu ma za dużo linii"));
        }
        Ok(ThemePatch::parse(&src))
    }

    /// Nazwa wyświetlana stylu (`::Name`), jeśli podana.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Krótki opis pakietu (`::Description`), jeśli podany.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Ścieżki assetów zadeklarowanych w metadanych pakietu.
    pub fn assets(&self, root: &Path) -> ThemeAssets {
        let asset = |key: &str| {
            self.entries
                .get(key)
                .and_then(|value| resolve_package_asset(root, value))
        };
        let icon_theme =
            asset("assets.icon_theme").filter(|path| path.join("index.theme").is_file());
        let cursor_theme =
            asset("assets.cursor_theme").filter(|path| path.join("cursors").is_dir());
        let font_regular = asset("assets.font_regular").filter(|path| is_theme_font(path));
        let font_mono = asset("assets.font_mono").filter(|path| is_theme_font(path));
        ThemeAssets {
            icon_theme,
            cursor_theme,
            font_regular,
            font_mono,
        }
    }

    /// Pary `klucz → wartość` (kolejność posortowana).
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    fn appearance(&self) -> Option<&str> {
        self.entries.get("appearance").map(String::as_str)
    }

    /// Buduje motyw: bazą jest wariant z `appearance` (jeśli podany), w przeciwnym razie
    /// `fallback` (czyli tryb jasny/ciemny wybrany w Ustawieniach). Akcent z `fallback`
    /// jest zachowany, o ile styl go nie nadpisuje.
    pub fn build(&self, fallback: Theme) -> Theme {
        let mut theme = match self.appearance() {
            Some("dark") => Theme::dark(),
            Some("light") => Theme::light(),
            _ => fallback,
        };
        // Zachowaj wybrany przez użytkownika akcent, chyba że styl go nadpisze.
        if self.appearance().is_some() {
            theme.colors.accent = fallback.colors.accent;
            theme.colors.accent_fg = fallback.colors.accent_fg;
        }
        self.apply(&mut theme);
        theme
    }

    /// Nakłada nadpisania na istniejący motyw (nieznane klucze są ignorowane).
    ///
    /// Klucze wspólne stosuje zawsze, a następnie klucze wariantu
    /// (`light.*` albo `dark.*`) zgodnego z paletą docelową — dzięki temu jeden styl
    /// obsługuje tryb jasny i ciemny.
    pub fn apply(&self, theme: &mut Theme) {
        for (key, value) in &self.entries {
            if !key.starts_with("light.") && !key.starts_with("dark.") && key != "appearance" {
                apply_entry(theme, key, value);
            }
        }
        let variant = match theme.appearance {
            crate::style::Appearance::Light => "light",
            crate::style::Appearance::Dark => "dark",
        };
        let prefix = format!("{variant}.");
        for (key, value) in &self.entries {
            if let Some(stripped) = key.strip_prefix(&prefix) {
                apply_entry(theme, stripped, value);
            }
        }
        // `color-bar` ma spójnie trafić także do nagłówków okien libLuny,
        // chyba że styl jawnie ustawia własny `colors.headerbar_bg`.
        if let Some(color) = theme.panel.color {
            let headerbar_set = self.entries.contains_key("colors.headerbar_bg")
                || self
                    .entries
                    .contains_key(&format!("{variant}.colors.headerbar_bg"));
            if !headerbar_set {
                theme.colors.headerbar_bg = color;
            }
        }
    }
}

fn apply_entry(theme: &mut Theme, key: &str, value: &str) {
    if let Some(field) = key.strip_prefix("window.") {
        if matches!(field, "decorations" | "buttons" | "titlebar") {
            if let Some(style) = DecorationsStyle::from_key(value) {
                theme.decorations = style;
            }
        }
        return;
    }
    if let Some(field) = key.strip_prefix("decorations.") {
        if matches!(field, "style" | "buttons" | "titlebar") {
            if let Some(style) = DecorationsStyle::from_key(value) {
                theme.decorations = style;
            }
        }
        return;
    }
    if matches!(key, "decorations" | "buttons" | "titlebar") {
        if let Some(style) = DecorationsStyle::from_key(value) {
            theme.decorations = style;
        }
        return;
    }
    if let Some(field) = key.strip_prefix("colors.") {
        if let Some(color) = parse_color(value) {
            set_color(&mut theme.colors, field, color);
        }
        return;
    }
    if let Some(field) = key.strip_prefix("syntax.") {
        if let Some(color) = parse_color(value) {
            set_syntax_color(&mut theme.syntax, field, color);
        }
        return;
    }
    if let Some(field) = key.strip_prefix("effects.") {
        if field == "glass" {
            if let Some(strength) = parse_fraction(value) {
                theme.glass = strength;
            }
        }
        return;
    }
    if let Some(field) = key.strip_prefix("panel.") {
        match field {
            "color" => {
                if let Some(color) = parse_color(value) {
                    theme.panel.color = Some(color);
                }
            }
            "round" => {
                if let Some(on) = parse_bool(value) {
                    theme.panel.round = Some(on);
                }
            }
            "float" => {
                if let Some(on) = parse_bool(value) {
                    theme.panel.float = Some(on);
                }
            }
            // `transparent: 40%` = 40% przezroczystości → krycie 60%.
            "transparent" => {
                if let Some(transparent) = parse_fraction(value) {
                    theme.panel.opacity = Some((1.0 - transparent).clamp(0.0, 1.0));
                }
            }
            "opacity" => {
                if let Some(opacity) = parse_fraction(value) {
                    theme.panel.opacity = Some(opacity);
                }
            }
            _ => {}
        }
        return;
    }
    macro_rules! set_f64 {
        ($target:expr) => {
            if let Some(n) = finite_in_range(value, 0.0, 256.0) {
                $target = n;
            }
        };
    }
    match key {
        // Czytelne aliasy: jeden promień/odstęp rozkładany na skalę.
        "radius.base" => {
            if let Some(n) = finite_in_range(value, 0.0, 256.0) {
                let n = n.max(0.0);
                theme.radius.small = (n * 0.6).max(1.0);
                theme.radius.medium = n.max(1.0);
                theme.radius.large = (n * 1.4).max(n);
            }
        }
        "spacing.base" => {
            if let Some(n) = finite_in_range(value, 1.0, 256.0) {
                let n = n.max(1.0);
                theme.spacing.xs = (n * 0.5).max(1.0);
                theme.spacing.sm = (n * 0.75).max(1.0);
                theme.spacing.md = n;
                theme.spacing.lg = (n * 1.5).max(n);
                theme.spacing.xl = (n * 2.0).max(n);
            }
        }
        "spacing.xs" => set_f64!(theme.spacing.xs),
        "spacing.sm" => set_f64!(theme.spacing.sm),
        "spacing.md" => set_f64!(theme.spacing.md),
        "spacing.lg" => set_f64!(theme.spacing.lg),
        "spacing.xl" => set_f64!(theme.spacing.xl),
        "radius.small" => set_f64!(theme.radius.small),
        "radius.medium" => set_f64!(theme.radius.medium),
        "radius.large" => set_f64!(theme.radius.large),
        "typography.title.size" => set_f64!(theme.typography.title.size),
        "typography.heading.size" => set_f64!(theme.typography.heading.size),
        "typography.body.size" => set_f64!(theme.typography.body.size),
        "typography.caption.size" => set_f64!(theme.typography.caption.size),
        "metrics.headerbar.height" => set_f64!(theme.metrics.headerbar.height),
        "metrics.headerbar.control" => set_f64!(theme.metrics.headerbar.control),
        "metrics.button.height" => set_f64!(theme.metrics.button.height),
        "metrics.switch.width" => set_f64!(theme.metrics.switch.width),
        "metrics.switch.height" => set_f64!(theme.metrics.switch.height),
        "metrics.slider.track_height" => set_f64!(theme.metrics.slider.track_height),
        "metrics.tabs.height" => set_f64!(theme.metrics.tabs.height),
        "metrics.entry.height" => set_f64!(theme.metrics.entry.height),
        "metrics.menu.item_h" => set_f64!(theme.metrics.menu.item_h),
        "metrics.card.header" => set_f64!(theme.metrics.card.header),
        "metrics.itemview.row_h" => set_f64!(theme.metrics.itemview.row_h),
        "accent" => {
            if let Some(a) = Accent::from_name(value) {
                theme.colors.accent = a.color();
                theme.colors.accent_fg = a.foreground();
            } else if let Some(color) = parse_color(value) {
                // Dowolny kolor akcentu — tekst dobieramy według jasności.
                theme.colors.accent = color;
                theme.colors.accent_fg = if luminance(color) > 0.6 {
                    Color::from_rgba8(0x2e, 0x2e, 0x2e, 0xff)
                } else {
                    Color::WHITE
                };
            }
        }
        _ => {}
    }
}

fn parse_metadata(line: &str, key: &str) -> Option<String> {
    let rest = line.trim();
    let rest = rest
        .strip_prefix(key)
        .or_else(|| rest.strip_prefix(&key.to_ascii_lowercase()))?;
    let value = rest.trim_start_matches([' ', '-', ':', '—']).trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn resolve_package_asset(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative.trim());
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return None;
    }
    let root = std::fs::canonicalize(root).ok()?;
    let candidate = root.join(relative);
    let mut current = root.clone();
    for component in relative.components() {
        current.push(component);
        if std::fs::symlink_metadata(&current)
            .ok()?
            .file_type()
            .is_symlink()
        {
            return None;
        }
    }
    let resolved = std::fs::canonicalize(candidate).ok()?;
    resolved.starts_with(root).then_some(resolved)
}

fn is_theme_font(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc"
                )
            })
}

/// Dzieli wiersz na klucz i wartość po pierwszym `=` albo `:`.
fn finite_in_range(value: &str, min: f64, max: f64) -> Option<f64> {
    let number = value.parse::<f64>().ok()?;
    (number.is_finite() && (min..=max).contains(&number)).then_some(number)
}

fn split_pair(line: &str) -> Option<(&str, &str)> {
    let eq = line.find('=');
    let colon = line.find(':');
    let index = match (eq, colon) {
        (Some(e), Some(c)) => e.min(c),
        (Some(e), None) => e,
        (None, Some(c)) => c,
        (None, None) => return None,
    };
    Some((&line[..index], &line[index + 1..]))
}

/// Usuwa komentarz na końcu wartości (`red  # opis`), nie ruszając `#rrggbb`.
fn strip_inline_comment(value: &str) -> &str {
    let mut cut = value.len();
    for marker in [" #", "\t#", " //"] {
        if let Some(index) = value.find(marker) {
            cut = cut.min(index);
        }
    }
    value[..cut].trim()
}

/// Ujednolica czytelne nazwy (`color-bar`, `background`…) na klucze motywu.
fn normalize_key(key: &str) -> String {
    let lower = key.trim().to_ascii_lowercase();
    if let Some((variant, rest)) = lower.split_once('.') {
        if matches!(variant, "light" | "dark") {
            return format!("{variant}.{}", normalize_key(rest));
        }
    }
    match lower.as_str() {
        "panel.color" | "panel.color-bar" | "panel.color_bar" | "panel.bar-color"
        | "panel.bar_color" | "panel.bar" | "color-bar" | "bar-color" => "panel.color".to_owned(),
        "panel.round" | "panel.rounded" | "round" | "rounded" => "panel.round".to_owned(),
        "panel.float" | "panel.floating" | "panel.detached" | "float" | "floating" => {
            "panel.float".to_owned()
        }
        "panel.transparent" | "panel.transparency" | "transparent" | "transparency" => {
            "panel.transparent".to_owned()
        }
        "panel.opacity" | "opacity" => "panel.opacity".to_owned(),
        "background" | "window-background" => "colors.window_bg".to_owned(),
        "view-background" => "colors.view_bg".to_owned(),
        "card-background" => "colors.card_bg".to_owned(),
        "text" | "text-color" => "colors.text".to_owned(),
        "dim-text" | "dim-text-color" => "colors.dim_text".to_owned(),
        "border" | "border-color" => "colors.border".to_owned(),
        "headerbar-color" | "header-color" => "colors.headerbar_bg".to_owned(),
        "radius" | "rounding" => "radius.base".to_owned(),
        "spacing" => "spacing.base".to_owned(),
        _ => lower,
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" | "tak" => Some(true),
        "false" | "no" | "off" | "0" | "nie" => Some(false),
        _ => None,
    }
}

/// `40%` → 0.40, `0.4` → 0.40, `40` → 0.40.
fn parse_fraction(value: &str) -> Option<f32> {
    let value = value.trim();
    let number = |text: &str| text.trim().parse::<f32>().ok();
    if let Some(percent) = value.strip_suffix('%') {
        return number(percent).map(|n| (n / 100.0).clamp(0.0, 1.0));
    }
    let n = number(value)?;
    Some(if n > 1.0 {
        (n / 100.0).clamp(0.0, 1.0)
    } else {
        n.clamp(0.0, 1.0)
    })
}

/// Kolor z `#rrggbb[aa]` albo nazwy (`red`, `teal`, `black`…).
fn parse_color(value: &str) -> Option<Color> {
    Color::from_hex(value).or_else(|| named_color(value))
}

fn named_color(value: &str) -> Option<Color> {
    let color = match value.trim().to_ascii_lowercase().as_str() {
        "transparent" | "none" => Color::TRANSPARENT,
        "black" => Color::BLACK,
        "white" => Color::WHITE,
        "gray" | "grey" => Color::from_rgba8(0x80, 0x80, 0x80, 0xff),
        "silver" => Color::from_rgba8(0xc0, 0xc0, 0xc0, 0xff),
        "red" => Color::from_rgba8(0xe6, 0x2d, 0x42, 0xff),
        "orange" => Color::from_rgba8(0xed, 0x5b, 0x00, 0xff),
        "yellow" => Color::from_rgba8(0xc8, 0x88, 0x00, 0xff),
        "lime" => Color::from_rgba8(0x00, 0xff, 0x00, 0xff),
        "green" => Color::from_rgba8(0x3a, 0x94, 0x4a, 0xff),
        "teal" | "cyan" => Color::from_rgba8(0x21, 0x90, 0xa4, 0xff),
        "blue" => Color::from_rgba8(0x35, 0x84, 0xe4, 0xff),
        "navy" => Color::from_rgba8(0x00, 0x00, 0x80, 0xff),
        "purple" => Color::from_rgba8(0x91, 0x41, 0xac, 0xff),
        "magenta" => Color::from_rgba8(0xff, 0x00, 0xff, 0xff),
        "pink" => Color::from_rgba8(0xd5, 0x61, 0x99, 0xff),
        "brown" => Color::from_rgba8(0xa5, 0x2a, 0x2a, 0xff),
        "slate" => Color::from_rgba8(0x6f, 0x83, 0x96, 0xff),
        _ => return None,
    };
    Some(color)
}

/// Względna jasność (do wyboru koloru tekstu na akcencie).
fn luminance(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

fn set_color(colors: &mut ColorScheme, field: &str, color: Color) {
    match field {
        "window_bg" => colors.window_bg = color,
        "view_bg" => colors.view_bg = color,
        "card_bg" => colors.card_bg = color,
        "headerbar_bg" => colors.headerbar_bg = color,
        "sidebar_bg" => colors.sidebar_bg = color,
        "text" => colors.text = color,
        "dim_text" => colors.dim_text = color,
        "accent" => colors.accent = color,
        "accent_fg" => colors.accent_fg = color,
        "border" => colors.border = color,
        "shade" => colors.shade = color,
        "error" => colors.error = color,
        "warning" => colors.warning = color,
        "success" => colors.success = color,
        _ => {}
    }
}

fn set_syntax_color(syntax: &mut crate::style::SyntaxColors, field: &str, color: Color) {
    match field {
        "keyword" => syntax.keyword = color,
        "type_name" => syntax.type_name = color,
        "function" => syntax.function = color,
        "string" => syntax.string = color,
        "number" => syntax.number = color,
        "comment" => syntax.comment = color,
        "operator" => syntax.operator = color,
        "constant" => syntax.constant = color,
        "variable" => syntax.variable = color,
        _ => {}
    }
}

/// Zasoby opcjonalnie dostarczane przez pakiet motywu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeAssets {
    pub icon_theme: Option<PathBuf>,
    pub cursor_theme: Option<PathBuf>,
    pub font_regular: Option<PathBuf>,
    pub font_mono: Option<PathBuf>,
}

/// Wpis dostępnego stylu. `path` wskazuje plik tokenów, a `root` katalog pakietu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledTheme {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub path: PathBuf,
    pub root: PathBuf,
    pub preview: Option<PathBuf>,
    pub assets: ThemeAssets,
}

/// Katalogi wyszukiwania stylów (kolejność = priorytet).
///
/// Oprócz katalogów standardowych uwzględnia `LUNA_THEMES_DIR` — listę katalogów
/// rozdzielonych `:` (przydatne w dev/testach, by wskazać katalog ze stylami).
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(extra) = std::env::var_os("LUNA_THEMES_DIR") {
        for part in std::env::split_paths(&extra) {
            if !part.as_os_str().is_empty() {
                dirs.push(part);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".config").join("luna").join("themes"));
        dirs.push(
            home.join(".local")
                .join("share")
                .join("luna")
                .join("themes"),
        );
    }
    // Instalacja ze źródeł domyślnie trafia do `/usr/local`, a nie `/usr`.
    dirs.push(PathBuf::from("/usr/local/share/luna/themes"));
    dirs.push(PathBuf::from("/usr/share/luna/themes"));
    // Obok binarki (`<prefix>/bin/../share/luna/themes`) oraz w drzewie źródeł:
    // `target/release/luna-settings` → wystarczy przejść kilka katalogów w górę.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            if let Some(prefix) = bin.parent() {
                dirs.push(prefix.join("share").join("luna").join("themes"));
            }
            let mut current = Some(bin);
            for _ in 0..8 {
                let Some(dir) = current else { break };
                dirs.push(dir.join("luna").join("themes"));
                dirs.push(dir.join("examples").join("luna").join("themes"));
                current = dir.parent();
            }
        }
    }
    dirs
}

/// Katalogi wbudowanych motywów (instalacja systemowa albo `examples/` w repo).
///
/// Celowo pomija `~/.config/luna/themes` i `~/.local/share/luna/themes` — stare
/// pliki użytkownika (np. z eksperymentalnych pakietów) nie mogą przesłaniać
/// trzech motywów oferowanych w Ustawieniach.
fn bundled_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(extra) = std::env::var_os("LUNA_THEMES_DIR") {
        for part in std::env::split_paths(&extra) {
            if !part.as_os_str().is_empty() {
                dirs.push(part);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            if let Some(prefix) = bin.parent() {
                dirs.push(prefix.join("share").join("luna").join("themes"));
            }
            let mut current = Some(bin);
            for _ in 0..8 {
                let Some(dir) = current else { break };
                dirs.push(dir.join("luna").join("themes"));
                dirs.push(dir.join("examples").join("luna").join("themes"));
                current = dir.parent();
            }
        }
    }
    dirs.push(PathBuf::from("/usr/local/share/luna/themes"));
    dirs.push(PathBuf::from("/usr/share/luna/themes"));
    dirs
}

/// Style dostępne w podanych katalogach (pierwszy wygrywa przy powtórzonym `id`).
pub fn available_in(dirs: &[PathBuf]) -> Vec<StyledTheme> {
    let mut out: Vec<StyledTheme> = Vec::new();
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut entries: Vec<_> = read.flatten().collect();
        // Pliki `.theme` mają pierwszeństwo przed katalogami o tej samej nazwie
        // (np. `aurora.theme` przed starym pakietem `aurora/theme.theme`).
        entries.sort_by_key(|entry| {
            (
                entry.path().is_dir(),
                entry.file_name().to_string_lossy().to_string(),
            )
        });
        for entry in entries {
            let candidate = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            let (id, path, root) = if file_type.is_dir() {
                let Some(id) = candidate.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let path = candidate.join("theme.theme");
                if !path.is_file() {
                    continue;
                }
                (id.to_owned(), path, candidate)
            } else if file_type.is_file()
                && candidate
                    .extension()
                    .and_then(|extension| extension.to_str())
                    == Some("theme")
            {
                let Some(id) = candidate.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                let Some(root) = candidate.parent() else {
                    continue;
                };
                let root = root.to_path_buf();
                (id.to_owned(), candidate, root)
            } else {
                continue;
            };
            if out.iter().any(|theme| theme.id == id) {
                continue;
            }
            let Ok(patch) = ThemePatch::from_file(&path) else {
                continue;
            };
            let name = patch
                .name()
                .map(str::to_owned)
                .unwrap_or_else(|| id.clone());
            let description = patch.description().map(str::to_owned);
            let assets = patch.assets(&root);
            let preview = resolve_package_asset(&root, "preview.png")
                .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "png"));
            out.push(StyledTheme {
                id,
                name,
                description,
                path,
                root,
                preview,
                assets,
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Style dostępne w standardowych katalogach.
pub fn available() -> Vec<StyledTheme> {
    available_in(&search_dirs())
}

/// Wbudowane motywy oferowane w Ustawieniach (poza wewnętrznym „Domyślnym”),
/// w kolejności prezentacji.
pub const BUILTIN_THEME_IDS: [&str; 2] = ["pastel", "aurora"];

/// Wbudowane motywy w ustalonej kolejności (tylko te, których pliki są dostępne).
pub fn builtin() -> Vec<StyledTheme> {
    builtin_from(&available_in(&bundled_dirs()))
}

fn builtin_from(all: &[StyledTheme]) -> Vec<StyledTheme> {
    BUILTIN_THEME_IDS
        .iter()
        .filter_map(|id| all.iter().find(|theme| theme.id == *id).cloned())
        .collect()
}

fn locate_builtin(id: &str) -> Option<StyledTheme> {
    if !BUILTIN_THEME_IDS.contains(&id) {
        return None;
    }
    available_in(&bundled_dirs())
        .into_iter()
        .find(|theme| theme.id == id)
}

/// Wczytuje styl o podanym `id` ze standardowych katalogów.
pub fn load(id: &str) -> Option<ThemePatch> {
    if let Some(theme) = locate_builtin(id) {
        return ThemePatch::from_file(&theme.path).ok();
    }
    available()
        .into_iter()
        .find(|t| t.id == id)
        .and_then(|t| ThemePatch::from_file(&t.path).ok())
}

/// Assety zainstalowanego pakietu motywu, jeśli wybrany styl jest pakietem.
pub fn load_assets(id: &str) -> Option<ThemeAssets> {
    if let Some(theme) = locate_builtin(id) {
        return Some(theme.assets);
    }
    available()
        .into_iter()
        .find(|theme| theme.id == id)
        .map(|theme| theme.assets)
}

/// Wczytuje styl z podanej nazwy (`id`) albo bezpośredniej ścieżki do pliku.
pub fn load_spec(spec: &str) -> Option<ThemePatch> {
    let path = Path::new(spec);
    if path.extension().and_then(|e| e.to_str()) == Some("theme") {
        return ThemePatch::from_file(path).ok();
    }
    load(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORD: &str = "\
# przykładowy styl
__name__ = Nord
appearance = dark
colors.card_bg = #3b4252
colors.text = #eceff4
accent = teal
radius.small = 4
metrics.button.height = 38
nieznany.klucz = cokolwiek
";

    #[test]
    fn rejects_non_finite_and_out_of_range_numbers() {
        assert!(finite_in_range("NaN", 0.0, 256.0).is_none());
        assert!(finite_in_range("inf", 0.0, 256.0).is_none());
        assert!(finite_in_range("-inf", 0.0, 256.0).is_none());
        assert!(finite_in_range("-1e308", 0.0, 256.0).is_none());
        assert_eq!(finite_in_range("12", 0.0, 256.0), Some(12.0));
        let patch = ThemePatch::parse("metrics.button.height = NaN\nradius.medium = 1e308\n");
        let theme = patch.build(Theme::dark());
        assert_eq!(
            theme.metrics.button.height,
            Theme::dark().metrics.button.height
        );
        assert_eq!(theme.radius.medium, Theme::dark().radius.medium);
    }

    #[test]
    fn parse_name_and_entries() {
        let p = ThemePatch::parse(NORD);
        assert_eq!(p.name(), Some("Nord"));
        assert_eq!(p.entries().count(), 7);
    }

    #[test]
    fn theme_can_select_colored_window_buttons() {
        let patch = ThemePatch::parse("decorations = colorful\n");
        assert_eq!(
            patch.build(Theme::dark()).decorations,
            DecorationsStyle::Colorful
        );
        let patch = ThemePatch::parse("[decorations]\nstyle = luna\n");
        assert_eq!(
            patch.build(Theme::dark()).decorations,
            DecorationsStyle::Luna
        );
    }

    #[test]
    fn build_overrides_and_keeps_fallback_accent() {
        // Styl bez `accent` → zachowuje akcent z fallbacku.
        let patch = ThemePatch::parse("appearance = dark\ncolors.text = #123456\n");
        let base = Theme::light().accented(Accent::Purple.color(), Accent::Purple.foreground());
        let theme = patch.build(base);
        assert_eq!(theme.colors.text, Color::from_hex("#123456").unwrap());
        assert_eq!(theme.colors.accent, Accent::Purple.color());
        // `appearance = dark` przełącza paletę na ciemną.
        assert_ne!(theme.colors.window_bg, Theme::light().colors.window_bg);
    }

    #[test]
    fn parse_applies_geometry_and_accent_and_ignores_unknown() {
        let patch = ThemePatch::parse(NORD);
        let theme = patch.build(Theme::light());
        assert_eq!(theme.radius.small, 4.0);
        assert_eq!(theme.metrics.button.height, 38.0);
        assert_eq!(theme.colors.accent, Accent::Teal.color());
        assert_eq!(theme.colors.card_bg, Color::from_hex("#3b4252").unwrap());
    }

    #[test]
    fn glass_effect_is_parsed_for_both_variants() {
        let patch = ThemePatch::parse(
            "effects.glass = 0.7\n[light]\neffects:\n-glass: 50%\n[dark]\neffects:\n-glass: 0.85\n",
        );
        assert!((patch.build(Theme::light()).glass - 0.5).abs() < 1e-6);
        assert!((patch.build(Theme::dark()).glass - 0.85).abs() < 1e-6);
    }

    #[test]
    fn syntax_colors_can_be_overridden_in_style_files() {
        let patch = ThemePatch::parse("syntax.keyword = #112233\nsyntax.comment = #445566\n");
        let theme = patch.build(Theme::light());
        assert_eq!(theme.syntax.keyword, Color::from_hex("#112233").unwrap());
        assert_eq!(theme.syntax.comment, Color::from_hex("#445566").unwrap());
    }

    #[test]
    fn available_and_load_from_dir() {
        let dir = std::env::temp_dir().join("libluna-theme-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("testish.theme");
        std::fs::write(&path, "__name__ = Testish\ncolors.text = #010203\n").unwrap();

        let list = available_in(std::slice::from_ref(&dir));
        assert!(list
            .iter()
            .any(|t| t.id == "testish" && t.name == "Testish"));

        let patch = ThemePatch::from_file(&path).unwrap();
        let theme = patch.build(Theme::light());
        assert_eq!(theme.colors.text, Color::from_hex("#010203").unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    const RED_LUNA: &str = "\
::Name - RedLuna
appearance: dark
panel:
-color-bar: red
-round: false
-float: true
-transparent: 40%
";

    #[test]
    fn parses_friendly_theme_syntax() {
        let patch = ThemePatch::parse(RED_LUNA);
        assert_eq!(patch.name(), Some("RedLuna"));

        let theme = patch.build(Theme::light());
        assert_eq!(
            theme.panel.color,
            Some(Color::from_rgba8(0xe6, 0x2d, 0x42, 0xff))
        );
        assert_eq!(theme.panel.round, Some(false));
        assert_eq!(theme.panel.float, Some(true));
        let opacity = theme.panel.opacity.expect("krycie");
        assert!((opacity - 0.6).abs() < 1e-6, "opacity = {opacity}");
        // Bez jawnego `colors.headerbar_bg` kolor paska trafia też do nagłówków.
        assert_eq!(theme.colors.headerbar_bg, theme.panel.color.unwrap());
    }

    #[test]
    fn explicit_headerbar_color_wins_over_bar_color() {
        let patch = ThemePatch::parse("panel:\n-color-bar: red\ncolors.headerbar_bg = #112233\n");
        let theme = patch.build(Theme::light());
        assert_eq!(
            theme.panel.color,
            Some(Color::from_rgba8(0xe6, 0x2d, 0x42, 0xff))
        );
        assert_eq!(
            theme.colors.headerbar_bg,
            Color::from_hex("#112233").unwrap()
        );
    }

    #[test]
    fn friendly_aliases_and_named_colors() {
        let patch = ThemePatch::parse(
            "background: teal\ntext: white\nborder: #123456\nradius: 10\nspacing: 12\nopacity: 80%\n",
        );
        let theme = patch.build(Theme::light());
        assert_eq!(theme.colors.window_bg, named_color("teal").unwrap());
        assert_eq!(theme.colors.text, Color::WHITE);
        assert_eq!(theme.colors.border, Color::from_hex("#123456").unwrap());
        assert_eq!(theme.radius.medium, 10.0);
        assert_eq!(theme.spacing.md, 12.0);
        // `opacity` to krycie, `transparent` to jego odwrotność.
        assert_eq!(theme.panel.opacity, Some(0.8));
    }

    #[test]
    fn fractions_accept_percent_and_fraction() {
        assert!((parse_fraction("40%").unwrap() - 0.4).abs() < 1e-6);
        assert!((parse_fraction("0.4").unwrap() - 0.4).abs() < 1e-6);
        assert!((parse_fraction("40").unwrap() - 0.4).abs() < 1e-6);
        assert_eq!(parse_fraction("abc"), None);
    }

    #[test]
    fn sections_prefix_dotted_subkeys() {
        let patch = ThemePatch::parse(
            "typography:\n-body.size: 16\nmetrics:\n-button.height: 40\ncolors:\n-text: white\n",
        );
        let theme = patch.build(Theme::light());
        assert_eq!(theme.typography.body.size, 16.0);
        assert_eq!(theme.metrics.button.height, 40.0);
        assert_eq!(theme.colors.text, Color::WHITE);
    }

    #[test]
    fn inline_comments_do_not_break_values() {
        let patch = ThemePatch::parse(
            "colors:\n-text: #112233  # opis\npanel:\n-round: false # bez zaokrągleń\n-transparent: 40% // przezroczystość\n",
        );
        let theme = patch.build(Theme::light());
        assert_eq!(theme.colors.text, Color::from_hex("#112233").unwrap());
        assert_eq!(theme.panel.round, Some(false));
        assert_eq!(theme.panel.opacity, Some(0.6));
    }

    #[test]
    fn variant_sections_switch_with_theme_mode() {
        let patch = ThemePatch::parse(
            "radius.medium = 12\n[light]\ncolors:\n-text: #101010\ncolors.window_bg = #f0f0f0\n[dark]\ncolors:\n-text: #f0f0f0\ncolors.window_bg = #101010\n",
        );
        let light = patch.build(Theme::light());
        assert_eq!(light.appearance, crate::style::Appearance::Light);
        assert_eq!(light.colors.text, Color::from_hex("#101010").unwrap());
        assert_eq!(light.colors.window_bg, Color::from_hex("#f0f0f0").unwrap());
        assert_eq!(light.radius.medium, 12.0);
        let dark = patch.build(Theme::dark());
        assert_eq!(dark.appearance, crate::style::Appearance::Dark);
        assert_eq!(dark.colors.text, Color::from_hex("#f0f0f0").unwrap());
        assert_eq!(dark.colors.window_bg, Color::from_hex("#101010").unwrap());
        assert_eq!(dark.radius.medium, 12.0);
    }

    #[test]
    fn prefixed_variant_keys_and_aliases_work() {
        let patch = ThemePatch::parse(
            "light.text = #111111\ndark.text = #eeeeee\nlight.panel.color-bar = red\ndark.panel.color-bar = blue\n",
        );
        assert_eq!(
            patch.build(Theme::light()).colors.text,
            Color::from_hex("#111111").unwrap()
        );
        assert_eq!(
            patch.build(Theme::dark()).colors.text,
            Color::from_hex("#eeeeee").unwrap()
        );
        assert_eq!(
            patch.build(Theme::light()).panel.color,
            Some(Accent::Red.color())
        );
        assert_eq!(
            patch.build(Theme::dark()).panel.color,
            Some(Accent::Blue.color())
        );
    }

    #[test]
    fn bundled_example_themes_still_build() {
        // Dwa instalowane motywy (trzeci to wbudowany „Domyślny”) — każdy z
        // wariantem jasnym i ciemnym.
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/luna/themes");
        let pastel = ThemePatch::from_file(&dir.join("pastel.theme")).expect("pastel.theme");
        assert_eq!(pastel.name(), Some("Pastel"));
        let pastel_light = pastel.build(Theme::light());
        let pastel_dark = pastel.build(Theme::dark());
        assert_eq!(pastel_light.appearance, crate::style::Appearance::Light);
        assert_eq!(pastel_dark.appearance, crate::style::Appearance::Dark);
        assert_ne!(pastel_light.colors.window_bg, pastel_dark.colors.window_bg);

        let aurora = ThemePatch::from_file(&dir.join("aurora.theme")).expect("aurora.theme");
        assert_eq!(aurora.name(), Some("Aurora"));
        let aurora_light = aurora.build(Theme::light());
        let aurora_dark = aurora.build(Theme::dark());
        assert_eq!(aurora_light.appearance, crate::style::Appearance::Light);
        assert_eq!(aurora_dark.appearance, crate::style::Appearance::Dark);
        assert_ne!(aurora_light.colors.window_bg, aurora_dark.colors.window_bg);
        assert_eq!(aurora_dark.metrics.button.height, 34.0);

        // Lista w Ustawieniach: dokładnie Domyślny (wbudowany) + Pastel + Aurora.
        let catalog = available_in(std::slice::from_ref(&dir));
        let built = builtin_from(&catalog);
        assert_eq!(
            built
                .iter()
                .map(|theme| theme.id.as_str())
                .collect::<Vec<_>>(),
            vec!["pastel", "aurora"]
        );
    }
}
