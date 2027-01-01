//! Luna panel settings (`~/.config/luna/panel.conf`).
//!
//! The shell (`luna-shell`) reads this file when drawing the bar, and Settings
//! saves changes immediately — without logging out. The format is the same as other
//! Luna files (`key = value`), so the file can be edited manually.

use std::path::{Path, PathBuf};

use crate::config::{config_file, parse_pairs, save_atomic};

/// Screen edge to which the panel is attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelPosition {
    /// Top edge (default).
    #[default]
    Top,
    /// Bottom edge — bar or dock at the bottom of the screen.
    Bottom,
    /// Left edge — vertical bar.
    Left,
    /// Right edge — vertical bar.
    Right,
}

impl PanelPosition {
    pub const ALL: [PanelPosition; 4] = [
        PanelPosition::Top,
        PanelPosition::Bottom,
        PanelPosition::Left,
        PanelPosition::Right,
    ];

    /// Key in `panel.conf`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "top" | "gora" | "góra" => Some(Self::Top),
            "bottom" | "dol" | "dół" => Some(Self::Bottom),
            "left" | "lewo" | "bok-lewy" => Some(Self::Left),
            "right" | "prawo" | "bok-prawy" => Some(Self::Right),
            _ => None,
        }
    }

    /// Whether the panel is horizontal (top/bottom).
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    /// Whether the panel is vertical (left/right edge).
    pub fn is_vertical(self) -> bool {
        !self.is_horizontal()
    }
}

/// Panel appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelLook {
    /// Classic Luna bar: full width, flat background.
    #[default]
    Luna,
    /// Floating, rounded bar with a margin from the screen edge.
    Floating,
    /// Split layout: fixed top menu & tray bar plus a separate floating dock.
    Split,
}

impl PanelLook {
    pub const ALL: [PanelLook; 3] = [PanelLook::Luna, PanelLook::Floating, PanelLook::Split];

    pub fn key(self) -> &'static str {
        match self {
            Self::Luna => "luna",
            Self::Floating => "floating",
            Self::Split => "split",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "luna" | "luna-like" => Some(Self::Luna),
            // `macos`/`mac`/`dock` to starsze nazwy pływającego paska —
            // czytamy je dalej, żeby nie resetować zapisanych ustawień.
            "floating" | "float" | "macos" | "mac" | "macos-like" | "dock" => Some(Self::Floating),
            "split" | "rozdzielony" | "split-bar" | "menubar" => Some(Self::Split),
            _ => None,
        }
    }
}

/// How to show system tray items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrayStyle {
    /// Icons only (compact, default).
    #[default]
    Icons,
    /// Icon + application name.
    IconsAndLabels,
}

impl TrayStyle {
    pub const ALL: [TrayStyle; 2] = [TrayStyle::Icons, TrayStyle::IconsAndLabels];

    pub fn key(self) -> &'static str {
        match self {
            Self::Icons => "icons",
            Self::IconsAndLabels => "labels",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "icons" | "ikony" | "icon" => Some(Self::Icons),
            "labels" | "nazwy" | "icons-and-labels" | "ikona-nazwa" | "both" => {
                Some(Self::IconsAndLabels)
            }
            _ => None,
        }
    }

    /// Whether to also draw the name next to the icon.
    pub fn labels(self) -> bool {
        matches!(self, Self::IconsAndLabels)
    }
}

/// Panel settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSettings {
    pub position: PanelPosition,
    pub look: PanelLook,
    pub tray: TrayStyle,
    /// Show the active application's Global Menu in the top bar.
    pub global_menu: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            position: PanelPosition::Top,
            look: PanelLook::Luna,
            tray: TrayStyle::Icons,
            global_menu: false,
        }
    }
}

impl PanelSettings {
    /// Whether the desktop shell is currently showing the Global Menu bar.
    ///
    /// In [`PanelLook::Split`] the top bar is always horizontal, so Global Menu is available
    /// regardless of dock edge; in `Luna`/`Floating` it is available on horizontal bars.
    pub fn shows_global_menu(self) -> bool {
        self.global_menu
            && match self.look {
                PanelLook::Split => true,
                PanelLook::Luna | PanelLook::Floating => self.position.is_horizontal(),
            }
    }

    /// Screen edge for the floating dock when [`PanelLook::Split`] is active.
    ///
    /// The top bar always owns the top edge in Split mode, so `PanelPosition::Top`
    /// places the dock at the bottom while `Bottom`, `Left`, and `Right` are respected.
    pub fn dock_position(self) -> PanelPosition {
        match self.position {
            PanelPosition::Top => PanelPosition::Bottom,
            other => other,
        }
    }

    pub fn config_path() -> Option<PathBuf> {
        config_file("panel.conf")
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        let mut global_menu_explicit = false;
        for (key, value) in parse_pairs(text) {
            match key.as_str() {
                "position" => {
                    if let Some(position) = PanelPosition::from_key(&value) {
                        out.position = position;
                    }
                }
                "look" => {
                    if let Some(look) = PanelLook::from_key(&value) {
                        out.look = look;
                    }
                }
                "tray" => {
                    if let Some(tray) = TrayStyle::from_key(&value) {
                        out.tray = tray;
                    }
                }
                "global_menu" | "global-menu" | "globalmenu" => {
                    global_menu_explicit = true;
                    out.global_menu = matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "1" | "true" | "yes" | "on" | "tak"
                    );
                }
                _ => {}
            }
        }
        if !global_menu_explicit && out.look == PanelLook::Split {
            out.global_menu = true;
        }
        out
    }

    pub fn render(&self) -> String {
        format!(
            "# Luna — panel\n\
             # position: top | bottom | left | right\n\
             # look: luna | floating | split\n\
             # tray: icons | labels\n\
             # global_menu: true | false\n\
             position = {}\n\
             look = {}\n\
             tray = {}\n\
             global_menu = {}\n",
            self.position.key(),
            self.look.key(),
            self.tray.key(),
            self.global_menu
        )
    }

    pub fn save_local(&self, path: &Path) -> std::io::Result<()> {
        save_atomic(path, &self.render())
    }

    pub fn save(&self) -> std::io::Result<()> {
        match Self::config_path() {
            Some(path) => self.save_local(&path),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_a_top_luna_bar() {
        let settings = PanelSettings::default();
        assert_eq!(settings.position, PanelPosition::Top);
        assert_eq!(settings.look, PanelLook::Luna);
        assert_eq!(PanelSettings::parse(""), settings);
    }

    #[test]
    fn round_trips_all_positions() {
        for position in PanelPosition::ALL {
            for look in PanelLook::ALL {
                for tray in TrayStyle::ALL {
                    for global_menu in [false, true] {
                        let settings = PanelSettings {
                            position,
                            look,
                            tray,
                            global_menu,
                        };
                        assert_eq!(PanelSettings::parse(&settings.render()), settings);
                    }
                }
            }
        }
    }

    #[test]
    fn split_mode_enables_global_menu_and_places_dock_away_from_top() {
        let parsed = PanelSettings::parse("look = split\nposition = top\n");
        assert!(parsed.global_menu);
        assert!(parsed.shows_global_menu());
        assert_eq!(parsed.dock_position(), PanelPosition::Bottom);
        assert_eq!(
            PanelSettings {
                position: PanelPosition::Left,
                ..parsed
            }
            .dock_position(),
            PanelPosition::Left
        );
        assert_eq!(PanelLook::from_key("rozdzielony"), Some(PanelLook::Split));
    }

    #[test]
    fn accepts_friendly_aliases() {
        assert_eq!(
            PanelSettings::parse("position = dół\nlook = dock\n").position,
            PanelPosition::Bottom
        );
        assert_eq!(PanelLook::from_key("floating"), Some(PanelLook::Floating));
        assert_eq!(
            PanelSettings::parse("look = macos\n").look,
            PanelLook::Floating,
            "starsza nazwa `macos` nadal oznacza pływający pasek"
        );
        assert_eq!(
            PanelSettings::parse("position = right\n").position,
            PanelPosition::Right
        );
        assert_eq!(
            PanelPosition::from_key("bok-lewy"),
            Some(PanelPosition::Left)
        );
        assert!(PanelPosition::Left.is_vertical());
        assert!(PanelPosition::Bottom.is_horizontal());
    }

    #[test]
    fn ignores_unknown_values() {
        let settings = PanelSettings::parse("position = diagonal\nlook = glass\n");
        assert_eq!(settings, PanelSettings::default());
    }
}
