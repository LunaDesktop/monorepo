//! Display preferences: mode (resolution + refresh rate) per connector.
//!
//! Selene reads `~/.config/luna/displays.conf` on startup (choosing the mode
//! from the modeset) and Settings reads it (showing what is saved). It requires no root:
//! modes are per-user, and the compositor performs the modeset itself.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Display mode: resolution + refresh rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct OutputMode {
    pub width: u16,
    pub height: u16,
    pub refresh: u16,
}

impl OutputMode {
    pub fn new(width: u16, height: u16, refresh: u16) -> Self {
        Self {
            width,
            height,
            refresh,
        }
    }

    /// Reads the entry `1920x1080@60` (or without `@Hz` — then 0 = any).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (size, refresh) = match text.split_once('@') {
            Some((size, refresh)) => (size, refresh.trim_end_matches("Hz").parse::<u16>().ok()?),
            None => (text, 0),
        };
        // Starsze migawki zapisywały odświeżanie w mHz (np. `@59939`);
        // normalizujemy do Hz, żeby picker i `displays.conf` były spójne.
        //
        // Older snapshots used millihertz; normalise to Hz.
        let refresh = if refresh > 1000 {
            (f64::from(refresh) / 1000.0).round() as u16
        } else {
            refresh
        };
        let (width, height) = size.split_once(['x', 'X'])?;
        Some(Self {
            width: width.trim().parse().ok()?,
            height: height.trim().parse().ok()?,
            refresh,
        })
    }

    /// Configuration file entry (`1920x1080@60`; without `@` when `refresh == 0`).
    pub fn config_value(self) -> String {
        if self.refresh == 0 {
            format!("{}x{}", self.width, self.height)
        } else {
            format!("{}x{}@{}", self.width, self.height, self.refresh)
        }
    }

    pub fn resolution(self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// UI label, e.g. `1920 × 1080 @ 60 Hz`.
    pub fn label(self) -> String {
        if self.refresh == 0 {
            format!("{} × {}", self.width, self.height)
        } else {
            format!("{} × {} @ {} Hz", self.width, self.height, self.refresh)
        }
    }

    /// Whether the mode matches the user's entry (`refresh == 0` = any refresh rate).
    pub fn matches(self, wanted: Self) -> bool {
        self.width == wanted.width
            && self.height == wanted.height
            && (wanted.refresh == 0 || self.refresh == wanted.refresh)
    }
}

/// Preferences for a single connector: mode, layout position, and interface scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutputPreference {
    /// Saved mode (`None` = automatic/native).
    pub mode: Option<OutputMode>,
    /// Logical position (top-left corner) in the global layout space.
    pub position: Option<(i32, i32)>,
    /// Interface scale in percent (100 = 1.0); `None` = 100%.
    ///
    /// Percentage (rather than `f64`) keeps `Eq` and matches the choice in Settings.
    pub scale: Option<u16>,
}

/// Display preferences (all fields optional).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplaySettings {
    outputs: BTreeMap<String, OutputPreference>,
    /// Warm correction strength (night light) 0–100, applied at session startup.
    pub night_light: u8,
    /// Primary connector — the panel, launcher and new windows prefer it.
    primary: Option<String>,
}

impl DisplaySettings {
    pub fn path() -> Option<PathBuf> {
        // Nadpisanie dla testów/CI (nie wpływa na użytkownika).
        if let Some(path) = std::env::var_os("LUNA_DISPLAYS_CONF").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(path));
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("luna").join("displays.conf"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::path() else {
            return Err(std::io::Error::other("brak katalogu konfiguracji"));
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_string())
    }

    /// Mode saved for the connector (`None` = automatic).
    pub fn mode_for(&self, output: &str) -> Option<OutputMode> {
        self.outputs
            .get(output)
            .and_then(|preference| preference.mode)
    }

    /// Saves the mode (or `None` = automatic) for the connector.
    pub fn set_mode(&mut self, output: &str, mode: Option<OutputMode>) {
        self.outputs.entry(output.to_owned()).or_default().mode = mode;
    }

    /// Position saved for the connector (top-left corner in the layout).
    pub fn position_for(&self, output: &str) -> Option<(i32, i32)> {
        self.outputs
            .get(output)
            .and_then(|preference| preference.position)
    }

    /// Saves the connector position (`None` = automatic horizontal layout).
    pub fn set_position(&mut self, output: &str, position: Option<(i32, i32)>) {
        self.outputs.entry(output.to_owned()).or_default().position = position;
    }

    /// Primary connector selected in Settings (`None` = first available output).
    pub fn primary(&self) -> Option<&str> {
        self.primary.as_deref()
    }

    /// Saves the primary connector (`None` = automatic/first output).
    pub fn set_primary(&mut self, output: Option<&str>) {
        self.primary = output
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
    }

    /// Scale saved for the connector in percent (100 = 1.0).
    pub fn scale_percent_for(&self, output: &str) -> Option<u16> {
        self.outputs
            .get(output)
            .and_then(|preference| preference.scale)
    }

    /// Scale saved for the connector as a multiplier (1.0 = 100%).
    pub fn scale_for(&self, output: &str) -> Option<f64> {
        self.scale_percent_for(output)
            .map(|percent| f64::from(percent) / 100.0)
    }

    /// Saves the scale in percent (`None` = 100%, value clamped to 50–400%).
    pub fn set_scale_percent(&mut self, output: &str, percent: Option<u16>) {
        self.outputs.entry(output.to_owned()).or_default().scale =
            percent.map(|value| value.clamp(50, 400));
    }

    /// Connectors with explicit preference (including "auto").
    pub fn outputs(&self) -> impl Iterator<Item = (&str, OutputPreference)> {
        self.outputs
            .iter()
            .map(|(name, preference)| (name.as_str(), *preference))
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if key == "night_light" {
                if let Ok(percent) = value.parse::<u8>() {
                    settings.night_light = percent.min(100);
                }
                continue;
            }
            if key == "primary" {
                let name = value.trim().trim_matches('"');
                settings.primary = (!name.is_empty() && !name.eq_ignore_ascii_case("auto"))
                    .then(|| name.to_owned());
                continue;
            }
            let Some(rest) = key.strip_prefix("output ") else {
                continue;
            };
            let Some((name, field)) = rest.rsplit_once(' ') else {
                continue;
            };
            let name = name.trim().trim_matches('"');
            if name.is_empty() {
                continue;
            }
            match field.trim() {
                "mode" => {
                    let mode = if value.eq_ignore_ascii_case("auto") || value.is_empty() {
                        None
                    } else {
                        let Some(mode) = OutputMode::parse(value) else {
                            continue;
                        };
                        Some(mode)
                    };
                    settings.outputs.entry(name.to_owned()).or_default().mode = mode;
                }
                "position" => {
                    let Some(position) = parse_position(value) else {
                        continue;
                    };
                    settings
                        .outputs
                        .entry(name.to_owned())
                        .or_default()
                        .position = Some(position);
                }
                "scale" => {
                    let Some(percent) = parse_scale(value) else {
                        continue;
                    };
                    settings.outputs.entry(name.to_owned()).or_default().scale = Some(percent);
                }
                _ => {}
            }
        }
        settings
    }
}

/// Reads `1920,0` / `-1600, 200` (logical position).
fn parse_position(value: &str) -> Option<(i32, i32)> {
    let (x, y) = value.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Reads scale: `1.25` (multiplier) or `125` (percent). Range 50–400%.
fn parse_scale(value: &str) -> Option<u16> {
    let value: f64 = value.trim().trim_end_matches('%').parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    // Wartości poniżej 10 traktujemy jak mnożnik (1.25), resztę jak procent (125).
    let percent = if value < 10.0 { value * 100.0 } else { value };
    Some((percent.round() as u16).clamp(50, 400))
}

impl std::fmt::Display for DisplaySettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "# Wyświetlacze Luny — zapisuje centrum ustawień")?;
        writeln!(f, "night_light = {}", self.night_light)?;
        if let Some(primary) = &self.primary {
            writeln!(f, "primary = {primary}")?;
        }
        for (name, preference) in &self.outputs {
            let mode = preference
                .mode
                .map(|mode| mode.config_value())
                .unwrap_or_else(|| "auto".to_owned());
            writeln!(f, "output {name} mode = {mode}")?;
            if let Some((x, y)) = preference.position {
                writeln!(f, "output {name} position = {x},{y}")?;
            }
            if let Some(percent) = preference.scale.filter(|percent| *percent != 100) {
                writeln!(f, "output {name} scale = {percent}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_parsing_and_round_trip() {
        assert_eq!(
            OutputMode::parse("1920x1080@60"),
            Some(OutputMode::new(1920, 1080, 60))
        );
        assert_eq!(
            OutputMode::parse("2560X1440@144Hz"),
            Some(OutputMode::new(2560, 1440, 144))
        );
        assert_eq!(
            OutputMode::parse("1600x900"),
            Some(OutputMode::new(1600, 900, 0))
        );
        assert!(OutputMode::parse("natywny").is_none());
        assert!(OutputMode::parse("1920x").is_none());
        // Starsze migawki podawały mHz — normalizujemy do Hz.
        //
        // Older snapshots used millihertz; normalise to Hz.
        assert_eq!(
            OutputMode::parse("1920x1080@59939"),
            Some(OutputMode::new(1920, 1080, 60))
        );
        assert_eq!(
            OutputMode::new(1920, 1080, 60).config_value(),
            "1920x1080@60"
        );
        assert_eq!(OutputMode::new(1920, 1080, 0).config_value(), "1920x1080");
        assert_eq!(
            OutputMode::new(1920, 1080, 60).label(),
            "1920 × 1080 @ 60 Hz"
        );
    }

    #[test]
    fn mode_matching_ignores_refresh_when_zero() {
        let wanted = OutputMode::new(1920, 1080, 0);
        assert!(OutputMode::new(1920, 1080, 60).matches(wanted));
        assert!(OutputMode::new(1920, 1080, 60).matches(OutputMode::new(1920, 1080, 60)));
        assert!(!OutputMode::new(1920, 1080, 60).matches(OutputMode::new(1920, 1080, 144)));
        assert!(!OutputMode::new(2560, 1440, 60).matches(wanted));
    }

    #[test]
    fn position_round_trip() {
        let text = "\
output HDMI-A-1 position = 1920,0
output DP-1 position = -1600, 200
output eDP-1 position = nonsense
";
        let settings = DisplaySettings::parse(text);
        assert_eq!(settings.position_for("HDMI-A-1"), Some((1920, 0)));
        assert_eq!(settings.position_for("DP-1"), Some((-1600, 200)));
        assert_eq!(settings.position_for("eDP-1"), None);

        let round_trip = DisplaySettings::parse(&settings.to_string());
        assert_eq!(round_trip, settings);

        let mut manual = DisplaySettings::default();
        manual.set_mode("X", Some(OutputMode::new(1920, 1080, 60)));
        manual.set_position("X", Some((0, 0)));
        let text = manual.to_string();
        assert!(text.contains("output X mode = 1920x1080@60"), "{text}");
        assert!(text.contains("output X position = 0,0"), "{text}");
    }

    #[test]
    fn scale_parses_factor_and_percent() {
        let text = "\
output DP-1 scale = 1.25
output HDMI-A-1 scale = 150
output eDP-1 scale = nonsense
output VGA-1 scale = 1000
";
        let settings = DisplaySettings::parse(text);
        assert_eq!(settings.scale_percent_for("DP-1"), Some(125));
        assert_eq!(settings.scale_for("DP-1"), Some(1.25));
        assert_eq!(settings.scale_percent_for("HDMI-A-1"), Some(150));
        assert_eq!(settings.scale_percent_for("eDP-1"), None);
        // Poza zakresem obcinamy do 400%.
        assert_eq!(settings.scale_percent_for("VGA-1"), Some(400));
    }

    #[test]
    fn scale_round_trip_and_default_omitted() {
        let mut settings = DisplaySettings::default();
        settings.set_scale_percent("DP-1", Some(125));
        let text = settings.to_string();
        assert!(text.contains("output DP-1 scale = 125"), "{text}");
        assert_eq!(DisplaySettings::parse(&text), settings);

        // 100% to domyślne zachowanie — nie zaśmieca pliku.
        settings.set_scale_percent("DP-1", Some(100));
        assert!(
            !settings.to_string().contains("scale ="),
            "100% nie zapisujemy"
        );
    }

    #[test]
    fn parse_and_display_round_trip() {
        let text = "\
# komentarz
night_light = 25
output HDMI-A-1 mode = 1920x1080@60
output eDP-1 mode = auto
output \"DP-2\" mode = 2560x1440@144
";
        let settings = DisplaySettings::parse(text);
        assert_eq!(settings.night_light, 25);
        assert_eq!(
            settings.mode_for("HDMI-A-1"),
            Some(OutputMode::new(1920, 1080, 60))
        );
        assert_eq!(settings.mode_for("eDP-1"), None);
        assert_eq!(
            settings.mode_for("DP-2"),
            Some(OutputMode::new(2560, 1440, 144))
        );

        let round_trip = DisplaySettings::parse(&settings.to_string());
        assert_eq!(round_trip, settings);
    }

    #[test]
    fn invalid_lines_are_ignored() {
        let settings = DisplaySettings::parse(
            "night_light = 250\noutput  mode = 1920x1080@60\noutput X mode = nonsense\n",
        );
        assert_eq!(settings.night_light, 100);
        assert_eq!(settings.outputs().count(), 0);
    }

    #[test]
    fn set_mode_overrides_and_clears() {
        let mut settings = DisplaySettings::default();
        settings.set_mode("eDP-1", Some(OutputMode::new(1920, 1200, 60)));
        assert!(settings.mode_for("eDP-1").is_some());
        settings.set_mode("eDP-1", None);
        assert!(settings.mode_for("eDP-1").is_none());
        assert_eq!(settings.outputs().count(), 1);
    }

    #[test]
    fn primary_monitor_round_trip_and_clear() {
        let mut settings = DisplaySettings::parse("night_light = 10\nprimary = HDMI-A-1\n");
        assert_eq!(settings.primary(), Some("HDMI-A-1"));
        let text = settings.to_string();
        assert!(text.contains("primary = HDMI-A-1"), "{text}");
        assert_eq!(DisplaySettings::parse(&text), settings);

        settings.set_primary(Some("  DP-1  "));
        assert_eq!(settings.primary(), Some("DP-1"));
        settings.set_primary(None);
        assert_eq!(settings.primary(), None);
        assert!(!settings.to_string().contains("primary ="), "{}", settings);
        assert_eq!(DisplaySettings::parse("primary = auto\n").primary(), None);
    }

    #[test]
    fn save_and_load_round_trip_under_override() {
        let path = std::env::temp_dir().join(format!("luna-displays-{}.conf", std::process::id()));
        let _ = std::fs::remove_file(&path);
        std::env::set_var("LUNA_DISPLAYS_CONF", &path);

        let mut settings = DisplaySettings::default();
        settings.set_mode("HDMI-A-1", Some(OutputMode::new(2560, 1440, 144)));
        settings.night_light = 35;
        settings.save().expect("save");

        let loaded = DisplaySettings::load();
        assert_eq!(loaded, settings);

        std::env::remove_var("LUNA_DISPLAYS_CONF");
        let _ = std::fs::remove_file(&path);
    }
}
