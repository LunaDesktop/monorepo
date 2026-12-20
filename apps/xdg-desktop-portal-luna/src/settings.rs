//! Mapowanie ustawień wyglądu Luny na interfejs `org.freedesktop.impl.portal.Settings`.
//!
//! Aplikacje (w tym Flatpaki) czytają stąd klucze przestrzeni
//! `org.freedesktop.appearance`:
//!
//! * `color-scheme` — `0` = brak preferencji, `1` = ciemny, `2` = jasny,
//! * `accent-color` — kolor akcentu jako `(ddd)` w zakresie 0..1,
//! * `contrast` — `0` = normalny, `1` = wysoki kontrast,
//! * `reduced-motion` — `0` = normalne animacje, `1` = ograniczone.
//!
//! Źródłem prawdy jest `ThemeSettings` libLuny (ten sam plik, który zapisują
//! Ustawienia Luny), więc zmiana motywu jest widoczna bez restartu portalu.

use std::collections::HashMap;

use libluna_core::{Accent, AccessibilitySettings, ThemePreference, ThemeSettings};
use zbus::zvariant::{OwnedValue, Value};

/// Przestrzeń nazw wyglądu (freedesktop).
pub const APPEARANCE: &str = "org.freedesktop.appearance";
/// Preferowany schemat kolorów.
pub const COLOR_SCHEME: &str = "color-scheme";
/// Kolor akcentu.
pub const ACCENT_COLOR: &str = "accent-color";
/// Preferowany poziom kontrastu.
pub const CONTRAST: &str = "contrast";
/// Preferowane ograniczenie animacji.
pub const REDUCED_MOTION: &str = "reduced-motion";

fn namespace_matches(namespaces: &[String]) -> bool {
    namespaces.iter().any(|pattern| {
        pattern.is_empty()
            || pattern == "*"
            || pattern == APPEARANCE
            || pattern
                .strip_suffix('*')
                .is_some_and(|prefix| APPEARANCE.starts_with(prefix))
    })
}

/// `ReadAll`: wszystkie obsługiwane klucze (albo tylko wybrane przestrzenie).
pub fn read_all(namespaces: &[String]) -> HashMap<String, HashMap<String, OwnedValue>> {
    let wanted = namespaces.is_empty() || namespace_matches(namespaces);
    if !wanted {
        return HashMap::new();
    }
    let mut appearance = HashMap::new();
    appearance.insert(COLOR_SCHEME.to_owned(), color_scheme());
    appearance.insert(ACCENT_COLOR.to_owned(), accent_color());
    appearance.insert(CONTRAST.to_owned(), contrast());
    appearance.insert(REDUCED_MOTION.to_owned(), reduced_motion());
    let mut result = HashMap::new();
    result.insert(APPEARANCE.to_owned(), appearance);
    result
}

/// `Read`: pojedynczy klucz albo `None`, gdy nieobsługiwany.
pub fn read(namespace: &str, key: &str) -> Option<OwnedValue> {
    match (namespace, key) {
        (APPEARANCE, COLOR_SCHEME) => Some(color_scheme()),
        (APPEARANCE, ACCENT_COLOR) => Some(accent_color()),
        (APPEARANCE, CONTRAST) => Some(contrast()),
        (APPEARANCE, REDUCED_MOTION) => Some(reduced_motion()),
        _ => None,
    }
}

/// Wszystkie klucze wyglądu w jednym odczycie (dla obserwatora `SettingChanged`).
pub fn appearance_snapshot() -> Vec<(&'static str, OwnedValue)> {
    let theme = ThemeSettings::load();
    let accessibility = AccessibilitySettings::load();
    vec![
        (COLOR_SCHEME, color_scheme_value(&theme)),
        (ACCENT_COLOR, accent_color_value(theme.accent())),
        (CONTRAST, contrast_value(&accessibility)),
        (REDUCED_MOTION, reduced_motion_value(&accessibility)),
    ]
}

fn color_scheme() -> OwnedValue {
    color_scheme_value(&ThemeSettings::load())
}

fn color_scheme_value(theme: &ThemeSettings) -> OwnedValue {
    let scheme = match theme.preference() {
        // `System` nie narzuca schematu — aplikacja decyduje sama.
        ThemePreference::System => 0u32,
        ThemePreference::Dark => 1,
        ThemePreference::Light => 2,
    };
    OwnedValue::from(scheme)
}

fn accent_color() -> OwnedValue {
    accent_color_value(ThemeSettings::load().accent())
}

fn accent_color_value(accent: Accent) -> OwnedValue {
    let [red, green, blue, _] = accent.color().to_rgba8();
    let value = Value::from((
        red as f64 / 255.0,
        green as f64 / 255.0,
        blue as f64 / 255.0,
    ));
    OwnedValue::try_from(value).expect("kolor akcentu jest poprawną strukturą (ddd)")
}

fn contrast() -> OwnedValue {
    contrast_value(&AccessibilitySettings::load())
}

fn contrast_value(accessibility: &AccessibilitySettings) -> OwnedValue {
    OwnedValue::from(u32::from(accessibility.high_contrast))
}

fn reduced_motion() -> OwnedValue {
    reduced_motion_value(&AccessibilitySettings::load())
}

fn reduced_motion_value(accessibility: &AccessibilitySettings) -> OwnedValue {
    OwnedValue::from(u32::from(accessibility.reduce_motion))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_scheme_is_in_range() {
        let value = color_scheme();
        let scheme = u32::try_from(value).expect("u32");
        assert!(scheme <= 2, "color-scheme musi być 0, 1 lub 2");
    }

    #[test]
    fn accent_color_is_three_unit_floats() {
        let value = Value::from(accent_color());
        let (red, green, blue) = <(f64, f64, f64)>::try_from(value).expect("(ddd)");
        for channel in [red, green, blue] {
            assert!(
                (0.0..=1.0).contains(&channel),
                "kanał poza zakresem: {channel}"
            );
        }
    }

    #[test]
    fn read_all_filters_namespaces() {
        let all = read_all(&[]);
        assert!(all.contains_key(APPEARANCE));

        let other = read_all(&["org.example.other".to_owned()]);
        assert!(other.is_empty());

        let selected = read_all(&[APPEARANCE.to_owned()]);
        let appearance = selected.get(APPEARANCE).expect("appearance");
        assert!(appearance.contains_key(COLOR_SCHEME));
        assert!(appearance.contains_key(ACCENT_COLOR));
        assert!(appearance.contains_key(CONTRAST));
        assert!(appearance.contains_key(REDUCED_MOTION));

        let globbed = read_all(&["org.freedesktop.*".to_owned()]);
        assert!(globbed.contains_key(APPEARANCE));
    }

    #[test]
    fn accessibility_keys_are_zero_or_one() {
        for value in [contrast(), reduced_motion()] {
            let number = u32::try_from(value).expect("u32");
            assert!(number <= 1);
        }
    }

    #[test]
    fn unknown_key_is_none() {
        assert!(read(APPEARANCE, "does-not-exist").is_none());
        assert!(read("org.example.other", COLOR_SCHEME).is_none());
    }
}
