//! Graphic equalizer settings (model + persistence), shared by the shell and settings.
//!
//! Only the model and file format live here — PipeWire control (starting the
//! filter chain, selecting the output) is in `luna::equalizer`, because it requires `wpctl`.
//!
//! File `~/.config/luna/equalizer.conf`:
//!
//! ```text
//! enabled = true
//! preset  = rock
//! preamp  = -1.5
//! band0   = 4.0
//! …
//! band9   = 2.0
//! ```

use crate::config;

/// Number of equalizer bands.
pub const BANDS: usize = 10;

/// Band labels (consistent with the `luna-eq` LADSPA plugin).
/// The names are **identical** to the control ports of the `luna-eq` LADSPA plugin —
/// `filter-chain` matches `control` by port name, so a mismatch means
/// the setting is silently ignored.
pub const BAND_LABELS: [&str; BANDS] = [
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

/// Maximum band and preamp gain (dB).
pub const MAX_GAIN_DB: f32 = 12.0;

/// Name of the PipeWire configuration file generated for the equalizer chain.
pub const CHAIN_FILE: &str = "luna-equalizer.conf";

/// Name of the settings file in `~/.config/luna`.
pub const CONFIG_FILE: &str = "equalizer.conf";

/// Built-in equalizer curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Flat,
    Bass,
    Treble,
    Vocal,
    Rock,
    /// Manually set values (do not correspond to any curve).
    Custom,
}

impl Preset {
    /// Curves shown in the UI (without `Custom` — that is a detected state, not a choice).
    pub const ALL: [Preset; 5] = [
        Preset::Flat,
        Preset::Bass,
        Preset::Vocal,
        Preset::Rock,
        Preset::Treble,
    ];

    /// Name saved in the configuration file.
    pub fn key(self) -> &'static str {
        match self {
            Preset::Flat => "flat",
            Preset::Bass => "bass",
            Preset::Treble => "treble",
            Preset::Vocal => "vocal",
            Preset::Rock => "rock",
            Preset::Custom => "custom",
        }
    }

    /// Name for saving (`Custom` has no curve of its own).
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "flat" => Some(Preset::Flat),
            "bass" => Some(Preset::Bass),
            "treble" => Some(Preset::Treble),
            "vocal" => Some(Preset::Vocal),
            "rock" => Some(Preset::Rock),
            "custom" => Some(Preset::Custom),
            _ => None,
        }
    }

    /// Band gains (dB).
    pub fn bands(self) -> [f32; BANDS] {
        match self {
            Preset::Flat | Preset::Custom => [0.0; BANDS],
            Preset::Bass => [6.0, 5.0, 4.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Preset::Treble => [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 5.0, 6.0],
            Preset::Vocal => [-2.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0],
            Preset::Rock => [5.0, 4.0, 2.0, 0.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0],
        }
    }
}

/// User-saved equalizer curve (name + band gains).
#[derive(Debug, Clone, PartialEq)]
pub struct CustomPreset {
    pub name: String,
    pub bands: [f32; BANDS],
}

/// Equalizer state.
#[derive(Debug, Clone, PartialEq)]
pub struct Equalizer {
    pub enabled: bool,
    pub preset: Preset,
    /// Gain before correction (dB) — protects against clipping after boosting bands.
    pub preamp: f32,
    pub bands: [f32; BANDS],
    /// Presets saved by the user (`preset "Name" = …` in `equalizer.conf`).
    pub custom_presets: Vec<CustomPreset>,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: Preset::Flat,
            preamp: 0.0,
            bands: Preset::Flat.bands(),
            custom_presets: Vec::new(),
        }
    }
}

impl Equalizer {
    /// The curve the current bands correspond to (or `Custom`).
    pub fn detected_preset(&self) -> Preset {
        Preset::ALL
            .into_iter()
            .find(|preset| {
                preset
                    .bands()
                    .iter()
                    .zip(self.bands.iter())
                    .all(|(a, b)| (a - b).abs() < 0.05)
            })
            .unwrap_or(Preset::Custom)
    }

    /// Sets the curve and its bands (preamp stays).
    pub fn set_preset(&mut self, preset: Preset) {
        self.preset = preset;
        if preset != Preset::Custom {
            self.bands = preset.bands();
        }
    }

    /// Sets a single band (dB, clamped to ±[`MAX_GAIN_DB`]).
    pub fn set_band(&mut self, index: usize, gain_db: f32) {
        if index >= BANDS {
            return;
        }
        self.bands[index] = if gain_db.is_finite() {
            gain_db.clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
        } else {
            0.0
        };
        self.preset = self.detected_preset();
    }

    /// Sets the preamp (dB, clamped).
    pub fn set_preamp(&mut self, gain_db: f32) {
        self.preamp = if gain_db.is_finite() {
            gain_db.clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
        } else {
            0.0
        };
    }

    /// Highest band boost — a hint for the UI ("add preamp -X dB").
    pub fn max_boost(&self) -> f32 {
        self.bands.iter().copied().fold(0.0, f32::max)
    }

    /// Returns a user preset with the given name.
    pub fn custom_preset(&self, name: &str) -> Option<&CustomPreset> {
        self.custom_presets
            .iter()
            .find(|preset| preset.name == name)
    }

    /// Saves the current bands under `name` (overwrites a preset with the same
    /// name, case-insensitively). Returns `false` for an invalid name.
    pub fn save_custom_preset(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.contains(['\n', '\r', '=', '"']) {
            return false;
        }
        if let Some(existing) = self
            .custom_presets
            .iter_mut()
            .find(|preset| preset.name.eq_ignore_ascii_case(name))
        {
            existing.name = name.to_owned();
            existing.bands = self.bands;
        } else {
            if self.custom_presets.len() >= 32 {
                return false;
            }
            self.custom_presets.push(CustomPreset {
                name: name.to_owned(),
                bands: self.bands,
            });
        }
        true
    }

    /// Removes a user preset by name.
    pub fn remove_custom_preset(&mut self, name: &str) -> bool {
        let before = self.custom_presets.len();
        self.custom_presets.retain(|preset| preset.name != name);
        self.custom_presets.len() != before
    }

    /// Applies a user preset to the current bands.
    pub fn apply_custom_preset(&mut self, name: &str) -> bool {
        let Some(preset) = self.custom_preset(name).cloned() else {
            return false;
        };
        self.bands = preset.bands;
        self.preset = Preset::Custom;
        true
    }

    /// First user preset whose curve matches the current bands.
    pub fn matching_custom_preset(&self) -> Option<&CustomPreset> {
        self.custom_presets.iter().find(|preset| {
            preset
                .bands
                .iter()
                .zip(self.bands.iter())
                .all(|(a, b)| (a - b).abs() < 0.05)
        })
    }

    /// Loads settings; missing file = default value (equalizer disabled).
    pub fn load() -> Self {
        let Some(path) = config::config_file(CONFIG_FILE) else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&text)
    }

    /// Saves settings atomically.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = config::config_file(CONFIG_FILE) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "brak katalogu konfiguracji",
            ));
        };
        config::save_atomic(&path, &self.to_text())
    }

    /// Configuration file text.
    pub fn to_text(&self) -> String {
        let mut text = String::from("# Korektor Luny — zapisuje centrum ustawień.\n");
        text.push_str(&format!("enabled = {}\n", self.enabled));
        text.push_str(&format!("preset = {}\n", self.detected_preset().key()));
        text.push_str(&format!("preamp = {:.2}\n", self.preamp));
        for (i, gain) in self.bands.iter().enumerate() {
            text.push_str(&format!("band{i} = {gain:.2}\n"));
        }
        for preset in &self.custom_presets {
            let bands: Vec<String> = preset
                .bands
                .iter()
                .map(|gain| format!("{gain:.2}"))
                .collect();
            text.push_str(&format!(
                "preset \"{}\" = {}\n",
                preset.name,
                bands.join(",")
            ));
        }
        text
    }

    /// Parses the file text (unknown keys and malformed values are skipped).
    pub fn parse(text: &str) -> Self {
        let mut eq = Self::default();
        for (key, value) in config::parse_pairs(text) {
            match key.as_str() {
                "enabled" => eq.enabled = value == "true" || value == "1",
                "preset" => {
                    if let Some(preset) = Preset::from_key(&value) {
                        eq.preset = preset;
                    }
                }
                "preamp" => {
                    if let Ok(v) = value.parse::<f32>() {
                        eq.set_preamp(v);
                    }
                }
                _ => {
                    if let Some(index) = key
                        .strip_prefix("band")
                        .and_then(|n| n.parse::<usize>().ok())
                    {
                        if let Ok(v) = value.parse::<f32>() {
                            eq.set_band(index, v);
                        }
                    } else if let Some(name) = key.strip_prefix("preset ") {
                        let name = name.trim().trim_matches('"');
                        let parsed: Option<Vec<f32>> = value
                            .split(',')
                            .map(|part| part.trim().parse::<f32>().ok())
                            .collect();
                        if let Some(parsed) = parsed {
                            if parsed.len() == BANDS
                                && !name.is_empty()
                                && name.chars().count() <= 40
                                && eq.custom_presets.len() < 32
                            {
                                let mut bands = [0.0f32; BANDS];
                                bands.copy_from_slice(&parsed);
                                for gain in &mut bands {
                                    *gain = gain.clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
                                }
                                eq.custom_presets.push(CustomPreset {
                                    name: name.to_owned(),
                                    bands,
                                });
                            }
                        }
                    }
                }
            }
        }
        // Krzywa zapisana w pliku jest tylko podpowiedzią — liczą się wartości pasm.
        eq.preset = eq.detected_preset();
        eq
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_disabled_and_flat() {
        let eq = Equalizer::default();
        assert!(!eq.enabled);
        assert_eq!(eq.detected_preset(), Preset::Flat);
        assert!(eq.bands.iter().all(|g| *g == 0.0));
    }

    #[test]
    fn presets_round_trip_through_text() {
        for preset in Preset::ALL {
            let mut eq = Equalizer::default();
            eq.enabled = true;
            eq.set_preset(preset);
            let parsed = Equalizer::parse(&eq.to_text());
            assert_eq!(parsed, eq, "{preset:?}");
            assert_eq!(parsed.detected_preset(), preset);
        }
    }

    #[test]
    fn manual_band_becomes_custom() {
        let mut eq = Equalizer::default();
        eq.set_preset(Preset::Rock);
        eq.set_band(0, -1.0);
        assert_eq!(eq.detected_preset(), Preset::Custom);
        assert_eq!(eq.preset, Preset::Custom);
        // Powrót do wartości z krzywej znów ją rozpoznaje.
        eq.set_band(0, 5.0);
        assert_eq!(eq.detected_preset(), Preset::Rock);
    }

    #[test]
    fn gains_are_clamped() {
        let mut eq = Equalizer::default();
        eq.set_band(0, 99.0);
        eq.set_band(1, f32::NAN);
        eq.set_preamp(-99.0);
        assert_eq!(eq.bands[0], MAX_GAIN_DB);
        assert_eq!(eq.bands[1], 0.0);
        assert_eq!(eq.preamp, -MAX_GAIN_DB);
        assert!(eq.to_text().contains("band0 = 12.00"));
    }

    #[test]
    fn ignores_garbage_entries() {
        let eq = Equalizer::parse(
            "enabled = maybe\nband0 = xyz\nband11 = 5\nband2 = 3.5\npreamp = -2\n",
        );
        assert!(!eq.enabled);
        assert_eq!(eq.bands[2], 3.5);
        assert_eq!(eq.preamp, -2.0);
    }

    #[test]
    fn max_boost_helps_ui() {
        let mut eq = Equalizer::default();
        assert_eq!(eq.max_boost(), 0.0);
        eq.set_preset(Preset::Bass);
        assert_eq!(eq.max_boost(), 6.0);
    }

    #[test]
    fn custom_presets_save_apply_remove_and_round_trip() {
        let mut eq = Equalizer::default();
        eq.set_band(2, 4.5);
        eq.set_band(7, -3.0);
        assert!(eq.save_custom_preset("  Mój bas  "));
        assert_eq!(eq.custom_preset("Mój bas").unwrap().bands[2], 4.5);
        assert!(eq.matching_custom_preset().is_some());
        assert!(!eq.save_custom_preset(""));
        assert!(!eq.save_custom_preset("zły=znak"));

        eq.set_preset(Preset::Flat);
        assert!(!eq.matching_custom_preset().is_some());
        assert!(eq.apply_custom_preset("Mój bas"));
        assert_eq!(eq.bands[2], 4.5);
        assert_eq!(eq.detected_preset(), Preset::Custom);

        let text = eq.to_text();
        assert!(text.contains("preset \"Mój bas\" = "), "{text}");
        let parsed = Equalizer::parse(&text);
        assert_eq!(parsed.custom_presets, eq.custom_presets);
        assert_eq!(parsed.bands, eq.bands);

        // Ponowny zapis pod tą samą nazwą nadpisuje preset.
        eq.set_band(2, 1.0);
        assert!(eq.save_custom_preset("mój bas"));
        assert_eq!(eq.custom_presets.len(), 1);
        assert_eq!(eq.custom_presets[0].name, "mój bas");
        assert!(eq.remove_custom_preset("mój bas"));
        assert!(eq.custom_presets.is_empty());
    }
}
