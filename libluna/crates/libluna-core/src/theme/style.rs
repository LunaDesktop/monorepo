//! Appearance tokens — counterpart of "design tokens" in libadwaita.
//!
//! Instead of CSS stylesheets, libLuna starts with typed tokens: spacing, radii,
//! typographic scale, and palette (light/dark). The `libluna-widgets` layer builds
//! concrete widgets from them, so the appearance is consistent and cheap to change.
//!
//! Palette values are close to libadwaita (GNOME 45+) and may require calibration
//! during deployment.

use crate::color::Color;
use crate::window_settings::DecorationsStyle;

/// Spacing in logical pixels (3/6/12/18/24 grid — as in GNOME).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    pub xs: f64,
    pub sm: f64,
    pub md: f64,
    pub lg: f64,
    pub xl: f64,
}

impl Spacing {
    pub const fn standard() -> Self {
        Self {
            xs: 3.0,
            sm: 6.0,
            md: 12.0,
            lg: 18.0,
            xl: 24.0,
        }
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Self::standard()
    }
}

/// Corner radii (logical pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radius {
    pub small: f64,
    pub medium: f64,
    pub large: f64,
    /// "Pill" value — large enough for buttons to be fully rounded.
    pub pill: f64,
}

impl Radius {
    pub const fn standard() -> Self {
        Self {
            small: 8.0,
            medium: 10.0,
            large: 14.0,
            pill: 999.0,
        }
    }
}

impl Default for Radius {
    fn default() -> Self {
        Self::standard()
    }
}

/// Font weights.
pub mod weight {
    pub const NORMAL: u16 = 400;
    pub const MEDIUM: u16 = 500;
    pub const BOLD: u16 = 700;
}

/// A single font style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontStyle {
    /// Size (logical pixels).
    pub size: f64,
    /// Weight (see [`weight`]).
    pub weight: u16,
    /// Line height (logical pixels).
    pub line_height: f64,
    /// Whether to use a monospaced typeface.
    pub monospace: bool,
}

impl FontStyle {
    const fn new(size: f64, weight: u16, line_height: f64, monospace: bool) -> Self {
        Self {
            size,
            weight,
            line_height,
            monospace,
        }
    }
}

/// Typographic scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    /// Large window / page title.
    pub title: FontStyle,
    /// Section heading.
    pub heading: FontStyle,
    /// Body text.
    pub body: FontStyle,
    /// Small helper text.
    pub caption: FontStyle,
}

impl Typography {
    pub const fn standard() -> Self {
        Self {
            title: FontStyle::new(20.0, weight::BOLD, 26.0, false),
            heading: FontStyle::new(15.0, weight::BOLD, 20.0, false),
            body: FontStyle::new(14.0, weight::NORMAL, 20.0, false),
            caption: FontStyle::new(12.0, weight::NORMAL, 16.0, false),
        }
    }

    /// Scales text sizes and line heights (accessibility: larger text).
    pub fn scaled(self, factor: f64) -> Self {
        let scale = |font: FontStyle| FontStyle {
            size: font.size * factor,
            line_height: font.line_height * factor,
            ..font
        };
        Self {
            title: scale(self.title),
            heading: scale(self.heading),
            body: scale(self.body),
            caption: scale(self.caption),
        }
    }
}

impl Default for Typography {
    fn default() -> Self {
        Self::standard()
    }
}

/// Color palette for one variant (light or dark).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorScheme {
    /// Application window background.
    pub window_bg: Color,
    /// Main view / list background.
    pub view_bg: Color,
    /// Card / elevated surface background.
    pub card_bg: Color,
    /// Header background (HeaderBar).
    pub headerbar_bg: Color,
    /// Sidebar background.
    pub sidebar_bg: Color,
    /// Primary text color.
    pub text: Color,
    /// Secondary / muted text color.
    pub dim_text: Color,
    /// Accent color (e.g. suggested button, on switch).
    pub accent: Color,
    /// Text on accent.
    pub accent_fg: Color,
    /// Border and separator color.
    pub border: Color,
    /// Subtle overlay (hover/pressed/"shade").
    pub shade: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
}

impl ColorScheme {
    /// High-contrast variant: black-and-white text, strong borders.
    ///
    /// The accent stays from the user's theme so selections remain legible.
    pub const fn high_contrast(dark: bool, accent: Color, accent_fg: Color) -> Self {
        if dark {
            Self {
                window_bg: Color::from_rgba8(0x00, 0x00, 0x00, 0xff),
                view_bg: Color::from_rgba8(0x00, 0x00, 0x00, 0xff),
                card_bg: Color::from_rgba8(0x0a, 0x0a, 0x0a, 0xff),
                headerbar_bg: Color::from_rgba8(0x0a, 0x0a, 0x0a, 0xff),
                sidebar_bg: Color::from_rgba8(0x0a, 0x0a, 0x0a, 0xff),
                text: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
                dim_text: Color::rgba(1.0, 1.0, 1.0, 0.80),
                accent,
                accent_fg,
                border: Color::rgba(1.0, 1.0, 1.0, 0.60),
                shade: Color::rgba(1.0, 1.0, 1.0, 0.18),
                error: Color::from_rgba8(0xff, 0x8a, 0x8a, 0xff),
                warning: Color::from_rgba8(0xff, 0xe0, 0x66, 0xff),
                success: Color::from_rgba8(0x8a, 0xff, 0xb0, 0xff),
            }
        } else {
            Self {
                window_bg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
                view_bg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
                card_bg: Color::from_rgba8(0xf2, 0xf2, 0xf2, 0xff),
                headerbar_bg: Color::from_rgba8(0xe6, 0xe6, 0xe6, 0xff),
                sidebar_bg: Color::from_rgba8(0xe6, 0xe6, 0xe6, 0xff),
                text: Color::from_rgba8(0x00, 0x00, 0x00, 0xff),
                dim_text: Color::rgba(0.0, 0.0, 0.0, 0.85),
                accent,
                accent_fg,
                border: Color::rgba(0.0, 0.0, 0.0, 0.60),
                shade: Color::rgba(0.0, 0.0, 0.0, 0.16),
                error: Color::from_rgba8(0xa4, 0x00, 0x00, 0xff),
                warning: Color::from_rgba8(0x6b, 0x47, 0x00, 0xff),
                success: Color::from_rgba8(0x00, 0x60, 0x28, 0xff),
            }
        }
    }

    /// Light variant (approximation of libadwaita light).
    pub const fn light() -> Self {
        Self {
            window_bg: Color::from_rgba8(0xf6, 0xf6, 0xf6, 0xff),
            view_bg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
            card_bg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
            headerbar_bg: Color::from_rgba8(0xed, 0xed, 0xed, 0xff),
            sidebar_bg: Color::from_rgba8(0xed, 0xed, 0xed, 0xff),
            text: Color::from_rgba8(0x23, 0x23, 0x23, 0xff),
            dim_text: Color::rgba(0.0, 0.0, 0.0, 0.55),
            accent: Color::from_rgba8(0x35, 0x84, 0xe4, 0xff),
            accent_fg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
            border: Color::rgba(0.0, 0.0, 0.0, 0.10),
            shade: Color::rgba(0.0, 0.0, 0.0, 0.06),
            error: Color::from_rgba8(0xc0, 0x1c, 0x28, 0xff),
            warning: Color::from_rgba8(0xe5, 0xa5, 0x0a, 0xff),
            success: Color::from_rgba8(0x2e, 0xc2, 0x7e, 0xff),
        }
    }

    /// Dark variant (approximation of libadwaita dark).
    pub const fn dark() -> Self {
        Self {
            window_bg: Color::from_rgba8(0x1e, 0x1e, 0x1e, 0xff),
            view_bg: Color::from_rgba8(0x1a, 0x1a, 0x1a, 0xff),
            card_bg: Color::from_rgba8(0x2a, 0x2a, 0x2a, 0xff),
            headerbar_bg: Color::from_rgba8(0x25, 0x25, 0x25, 0xff),
            sidebar_bg: Color::from_rgba8(0x25, 0x25, 0x25, 0xff),
            text: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
            dim_text: Color::rgba(1.0, 1.0, 1.0, 0.55),
            accent: Color::from_rgba8(0x35, 0x84, 0xe4, 0xff),
            accent_fg: Color::from_rgba8(0xff, 0xff, 0xff, 0xff),
            border: Color::rgba(1.0, 1.0, 1.0, 0.12),
            shade: Color::rgba(1.0, 1.0, 1.0, 0.08),
            error: Color::from_rgba8(0xff, 0x7b, 0x63, 0xff),
            warning: Color::from_rgba8(0xf8, 0xe4, 0x5c, 0xff),
            success: Color::from_rgba8(0x8f, 0xf0, 0xa4, 0xff),
        }
    }
}

/// Whether the theme is light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// Title bar geometry ([`HeaderBar`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderBarMetrics {
    /// Bar height (logical pixels).
    pub height: f64,
    /// Side of the square window control area (`— □ ✕`).
    pub control: f64,
    /// Spacing between window controls (and from the bar edge).
    pub control_gap: f64,
}

/// Button geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonMetrics {
    /// Default height.
    pub height: f64,
    /// Internal horizontal padding (on both sides of the label).
    pub pad_x: f64,
    /// Expand indicator span (chevron).
    pub chevron: f64,
    /// Label–chevron spacing.
    pub chevron_gap: f64,
}

/// Switch geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwitchMetrics {
    pub width: f64,
    pub height: f64,
}

/// Slider geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderMetrics {
    /// Handle radius (also horizontal hit tolerance).
    pub knob_r: f64,
    /// Vertical hit tolerance above/below the track.
    pub hit_pad: f64,
    /// Default track height.
    pub track_height: f64,
}

/// Drop-down geometry ([`DropDown`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropDownMetrics {
    pub height: f64,
    /// Internal horizontal padding.
    pub pad_x: f64,
    /// Expand indicator span.
    pub chevron: f64,
    /// Label–chevron spacing.
    pub chevron_gap: f64,
    /// Minimum control width.
    pub min_width: f64,
}

/// Popover geometry ([`Menu`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuMetrics {
    /// Action row height.
    pub item_h: f64,
    /// Section header height.
    pub section_h: f64,
    /// Separator height.
    pub separator_h: f64,
    /// Panel vertical padding (top/bottom).
    pub pad_v: f64,
    /// Content horizontal padding.
    pub pad_h: f64,
    /// Minimum spacing between label and shortcut.
    pub label_gap: f64,
    /// Minimum panel width.
    pub min_width: f64,
    /// Margin from window edge when placed.
    pub margin: f64,
    /// Anchor–panel spacing.
    pub anchor_gap: f64,
}

/// Navigation menu geometry ([`NavList`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavMetrics {
    /// Row height.
    pub item_h: f64,
    /// Section header height.
    pub section_h: f64,
    /// List top/bottom padding.
    pub pad_v: f64,
    /// Row horizontal padding.
    pub pad_x: f64,
}

/// Segmented switcher geometry ([`ViewSwitcher`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentedMetrics {
    /// How far the "track" background extends beyond the segments.
    pub track_pad: f64,
}

/// Tab bar geometry ([`TabBar`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabsMetrics {
    /// Tab bar height.
    pub height: f64,
    /// Minimum tab width.
    pub min_width: f64,
    /// Maximum tab width.
    pub max_width: f64,
    /// Label internal horizontal padding.
    pub pad_x: f64,
    /// Spacing between tabs.
    pub gap: f64,
    /// Side of the tab close button area.
    pub close: f64,
}

/// Bottom panel geometry ([`BottomSheet`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BottomSheetMetrics {
    /// Default panel height.
    pub height: f64,
    /// "Grabber" width.
    pub handle_width: f64,
    /// "Grabber" height.
    pub handle_height: f64,
    /// Panel header height.
    pub header: f64,
    /// Panel top corner radius.
    pub radius: f64,
    /// Dimming background opacity (0..1).
    pub scrim: f64,
    /// Downward offset (px) after which releasing closes the panel.
    pub dismiss: f64,
}

/// Page carousel geometry ([`Pager`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagerMetrics {
    /// Indicator dot diameter.
    pub dot: f64,
    /// Spacing between dots.
    pub gap: f64,
    /// Spacing of dots from the bottom edge.
    pub pad: f64,
}

/// Path / breadcrumb bar geometry ([`PathBar`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathBarMetrics {
    /// Bar height.
    pub height: f64,
    /// Internal horizontal padding of an item.
    pub pad_x: f64,
    /// Spacing around the separator.
    pub gap: f64,
}

/// Text field geometry ([`SearchEntry`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntryMetrics {
    /// Field height.
    pub height: f64,
    /// Internal horizontal padding.
    pub pad_x: f64,
    /// Icon side (magnifier, "×").
    pub icon: f64,
}

/// Item view geometry ([`ItemView`](crate::style)) — grid and list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemViewMetrics {
    /// Tile width (grid mode).
    pub tile_w: f64,
    /// Tile height (grid mode).
    pub tile_h: f64,
    /// Spacing between tiles.
    pub gap: f64,
    /// Row height (list mode).
    pub row_h: f64,
    /// Item icon size.
    pub icon: f64,
}

/// Scroll bar geometry ([`ScrollView`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollViewMetrics {
    /// Bar thickness.
    pub thickness: f64,
    /// Minimum handle ("thumb") length.
    pub min_thumb: f64,
    /// Spacing of the bar from the area edge.
    pub margin: f64,
    /// Distance of an edge-overlay scrollbar from the outer frame wall.
    ///
    /// Small values keep the bar close to the window/card edge instead of
    /// floating over the content area.
    pub edge_inset: f64,
}

/// Stepper geometry ([`Stepper`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepperMetrics {
    /// Control height.
    pub height: f64,
    /// Default width.
    pub width: f64,
    /// Side of the `−`/`+` button.
    pub button: f64,
}

/// Check box geometry ([`CheckButton`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckMetrics {
    /// Side of the square (checkbox).
    pub size: f64,
    /// Spacing of the square from the label.
    pub gap: f64,
}

/// Option group geometry ([`RadioGroup`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioMetrics {
    /// Circle diameter.
    pub dot: f64,
    /// Spacing of the circle from the label.
    pub gap: f64,
    /// Option row height.
    pub row_h: f64,
}

/// Card geometry ([`Card`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardMetrics {
    /// Card header height.
    pub header: f64,
    /// Internal padding (header).
    pub pad: f64,
}

/// Action row geometry ([`ActionRow`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionRowMetrics {
    /// Horizontal padding (left and right).
    pub pad_x: f64,
    /// Spacing between title and subtitle.
    pub gap: f64,
}

/// Notification geometry ([`Toast`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToastMetrics {
    /// Spacing from the bottom window edge.
    pub margin_bottom: f64,
    /// Horizontal padding (inside).
    pub pad_x: f64,
    /// Spacing between text and action.
    pub gap: f64,
    /// Notification height.
    pub height: f64,
}

/// Status page geometry ([`StatusPage`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusPageMetrics {
    /// Icon side.
    pub icon: f64,
    /// Vertical spacing between elements.
    pub gap: f64,
    /// Action button width.
    pub button_w: f64,
    /// Action button height.
    pub button_h: f64,
}

/// Busy indicator geometry ([`Spinner`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpinnerMetrics {
    /// Default side.
    pub size: f64,
    /// Arc thickness.
    pub thickness: f64,
    /// Arc length as a fraction of the full circle (0..1).
    pub sweep: f64,
}

/// Tooltip bubble geometry ([`Tooltip`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooltipMetrics {
    /// Horizontal padding.
    pub pad_x: f64,
    /// Vertical padding.
    pub pad_y: f64,
    /// Corner radius.
    pub radius: f64,
    /// Spacing from the anchor (above the anchor).
    pub gap: f64,
}

/// Banner geometry ([`Banner`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BannerMetrics {
    /// Internal padding.
    pub pad: f64,
    /// Spacing between elements.
    pub gap: f64,
    /// Icon side.
    pub icon: f64,
    /// Minimum height.
    pub min_height: f64,
    /// Action button height.
    pub button_h: f64,
}

/// Avatar geometry ([`Avatar`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvatarMetrics {
    /// Default diameter.
    pub size: f64,
}

/// Shortcut label geometry ([`ShortcutLabel`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortcutMetrics {
    /// Key horizontal padding.
    pub pad_x: f64,
    /// Key vertical padding.
    pub pad_y: f64,
    /// Key radius.
    pub radius: f64,
    /// Spacing between keys (for the `+` separator).
    pub gap: f64,
}

/// Split button geometry ([`SplitButton`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitMetrics {
    /// Width of the arrow part.
    pub arrow_w: f64,
    /// Separator thickness between parts.
    pub divider: f64,
}

/// Preferences group geometry ([`PreferencesGroup`](crate::style)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupMetrics {
    /// Group header height (title above the frame).
    pub header: f64,
    /// Spacing between groups.
    pub gap: f64,
    /// Horizontal indentation of group content.
    pub pad_x: f64,
}

/// Bar geometry (progress, level).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarMetrics {
    /// Bar thickness.
    pub thickness: f64,
    /// Corner radius.
    pub radius: f64,
}

/// Container geometry (Box, Grid, Paned, CenterBox…).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainerMetrics {
    /// Default spacing between children (Box, Grid).
    pub gap: f64,
    /// Paned separator thickness.
    pub separator: f64,
    /// Extra hit area around the separator (on each side).
    pub hit_pad: f64,
}

/// Keyboard focus ring geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusMetrics {
    /// Outline thickness.
    pub width: f64,
    /// Outline spacing from the control.
    pub offset: f64,
}

/// Control geometry ("component metrics") — sizes and paddings in logical pixels.
///
/// Widgets no longer have their own fixed sizes: they read them from the theme, so
/// changing tokens (e.g. in a future installed style) also controls control geometry —
/// not just colors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub headerbar: HeaderBarMetrics,
    pub button: ButtonMetrics,
    pub switch: SwitchMetrics,
    pub slider: SliderMetrics,
    pub dropdown: DropDownMetrics,
    pub menu: MenuMetrics,
    pub nav: NavMetrics,
    pub segmented: SegmentedMetrics,
    pub tabs: TabsMetrics,
    pub sheet: BottomSheetMetrics,
    pub pager: PagerMetrics,
    pub pathbar: PathBarMetrics,
    pub entry: EntryMetrics,
    pub itemview: ItemViewMetrics,
    pub scrollview: ScrollViewMetrics,
    pub stepper: StepperMetrics,
    pub check: CheckMetrics,
    pub radio: RadioMetrics,
    pub card: CardMetrics,
    pub row: ActionRowMetrics,
    pub toast: ToastMetrics,
    pub status: StatusPageMetrics,
    pub spinner: SpinnerMetrics,
    pub tooltip: TooltipMetrics,
    pub banner: BannerMetrics,
    pub avatar: AvatarMetrics,
    pub shortcut: ShortcutMetrics,
    pub split: SplitMetrics,
    pub group: GroupMetrics,
    pub bar: BarMetrics,
    pub container: ContainerMetrics,
    pub focus: FocusMetrics,
}

impl Metrics {
    pub const fn standard() -> Self {
        Self {
            headerbar: HeaderBarMetrics {
                height: 40.0,
                control: 30.0,
                control_gap: 4.0,
            },
            button: ButtonMetrics {
                height: 34.0,
                pad_x: 14.0,
                chevron: 9.0,
                chevron_gap: 8.0,
            },
            switch: SwitchMetrics {
                width: 44.0,
                height: 24.0,
            },
            slider: SliderMetrics {
                knob_r: 9.0,
                hit_pad: 12.0,
                track_height: 6.0,
            },
            dropdown: DropDownMetrics {
                height: 34.0,
                pad_x: 12.0,
                chevron: 9.0,
                chevron_gap: 10.0,
                min_width: 140.0,
            },
            menu: MenuMetrics {
                item_h: 34.0,
                section_h: 26.0,
                separator_h: 9.0,
                pad_v: 6.0,
                pad_h: 10.0,
                label_gap: 20.0,
                min_width: 200.0,
                margin: 6.0,
                anchor_gap: 4.0,
            },
            nav: NavMetrics {
                item_h: 32.0,
                section_h: 28.0,
                pad_v: 6.0,
                pad_x: 12.0,
            },
            segmented: SegmentedMetrics { track_pad: 2.0 },
            tabs: TabsMetrics {
                height: 34.0,
                min_width: 120.0,
                max_width: 200.0,
                pad_x: 12.0,
                gap: 2.0,
                close: 16.0,
            },
            sheet: BottomSheetMetrics {
                height: 320.0,
                handle_width: 36.0,
                handle_height: 4.0,
                header: 44.0,
                radius: 12.0,
                scrim: 0.4,
                dismiss: 96.0,
            },
            pager: PagerMetrics {
                dot: 8.0,
                gap: 8.0,
                pad: 12.0,
            },
            pathbar: PathBarMetrics {
                height: 34.0,
                pad_x: 10.0,
                gap: 6.0,
            },
            entry: EntryMetrics {
                height: 34.0,
                pad_x: 12.0,
                icon: 16.0,
            },
            itemview: ItemViewMetrics {
                tile_w: 100.0,
                tile_h: 76.0,
                gap: 12.0,
                row_h: 44.0,
                icon: 28.0,
            },
            scrollview: ScrollViewMetrics {
                thickness: 6.0,
                min_thumb: 24.0,
                margin: 2.0,
                edge_inset: 4.0,
            },
            stepper: StepperMetrics {
                height: 34.0,
                width: 120.0,
                button: 34.0,
            },
            check: CheckMetrics {
                size: 20.0,
                gap: 10.0,
            },
            radio: RadioMetrics {
                dot: 20.0,
                gap: 10.0,
                row_h: 30.0,
            },
            card: CardMetrics {
                header: 40.0,
                pad: 12.0,
            },
            row: ActionRowMetrics {
                pad_x: 12.0,
                gap: 8.0,
            },
            toast: ToastMetrics {
                margin_bottom: 40.0,
                pad_x: 16.0,
                gap: 16.0,
                height: 40.0,
            },
            status: StatusPageMetrics {
                icon: 64.0,
                gap: 12.0,
                button_w: 160.0,
                button_h: 34.0,
            },
            spinner: SpinnerMetrics {
                size: 24.0,
                thickness: 2.5,
                sweep: 0.75,
            },
            tooltip: TooltipMetrics {
                pad_x: 10.0,
                pad_y: 6.0,
                radius: 8.0,
                gap: 8.0,
            },
            banner: BannerMetrics {
                pad: 12.0,
                gap: 12.0,
                icon: 20.0,
                min_height: 56.0,
                button_h: 30.0,
            },
            avatar: AvatarMetrics { size: 40.0 },
            shortcut: ShortcutMetrics {
                pad_x: 6.0,
                pad_y: 3.0,
                radius: 5.0,
                gap: 4.0,
            },
            split: SplitMetrics {
                arrow_w: 30.0,
                divider: 1.0,
            },
            group: GroupMetrics {
                header: 30.0,
                gap: 18.0,
                pad_x: 12.0,
            },
            bar: BarMetrics {
                thickness: 8.0,
                radius: 4.0,
            },
            container: ContainerMetrics {
                gap: 8.0,
                separator: 1.0,
                hit_pad: 4.0,
            },
            focus: FocusMetrics {
                width: 2.0,
                offset: 2.0,
            },
        }
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Self::standard()
    }
}

/// Syntax highlighting colors (code editor, diff preview, logs).
///
/// Light/dark variants are matched to the theme palette, but they can be overridden
/// in the `.theme` file with `syntax.<name>` keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    pub keyword: Color,
    pub type_name: Color,
    pub function: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub operator: Color,
    pub constant: Color,
    pub variable: Color,
}

impl SyntaxColors {
    pub const fn light() -> Self {
        Self {
            keyword: Color::from_rgba8(0xa6, 0x26, 0xa4, 0xff),
            type_name: Color::from_rgba8(0xc1, 0x84, 0x01, 0xff),
            function: Color::from_rgba8(0x40, 0x78, 0xf2, 0xff),
            string: Color::from_rgba8(0x50, 0xa1, 0x4f, 0xff),
            number: Color::from_rgba8(0x98, 0x68, 0x01, 0xff),
            comment: Color::from_rgba8(0x9a, 0x9d, 0xa3, 0xff),
            operator: Color::from_rgba8(0x01, 0x84, 0xbc, 0xff),
            constant: Color::from_rgba8(0xe4, 0x56, 0x49, 0xff),
            variable: Color::from_rgba8(0x38, 0x3a, 0x42, 0xff),
        }
    }

    pub const fn dark() -> Self {
        Self {
            keyword: Color::from_rgba8(0xc6, 0x78, 0xdd, 0xff),
            type_name: Color::from_rgba8(0xe5, 0xc0, 0x7b, 0xff),
            function: Color::from_rgba8(0x61, 0xaf, 0xef, 0xff),
            string: Color::from_rgba8(0x98, 0xc3, 0x79, 0xff),
            number: Color::from_rgba8(0xd1, 0x9a, 0x66, 0xff),
            comment: Color::from_rgba8(0x7f, 0x84, 0x8e, 0xff),
            operator: Color::from_rgba8(0x56, 0xb6, 0xc2, 0xff),
            constant: Color::from_rgba8(0xe0, 0x6c, 0x75, 0xff),
            variable: Color::from_rgba8(0xab, 0xb2, 0xbf, 0xff),
        }
    }
}

impl Default for SyntaxColors {
    fn default() -> Self {
        Self::light()
    }
}

/// Complete theme: spacing, radii, typography, control geometry, and palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub spacing: Spacing,
    pub radius: Radius,
    pub metrics: Metrics,
    pub typography: Typography,
    pub colors: ColorScheme,
    pub syntax: SyntaxColors,
    pub appearance: Appearance,
    /// Animations limited by the accessibility setting (`reduce_motion`).
    pub reduce_motion: bool,
    /// Window button appearance described by the theme (`.theme`: `decorations = …`).
    /// Preference in `window.conf` can override it (see `DecorationsPreference`).
    pub decorations: DecorationsStyle,
    /// Panel bar appearance described in the style (`[panel]` in the `.theme` file).
    pub panel: PanelTheme,
    /// Glassmorphism strength (`effects.glass` in the `.theme` file), `0.0..=1.0`.
    /// `0.0` = classic opaque interfaces; higher values enable translucent glass
    /// surfaces, soft aurora backdrop and highlight edges.
    pub glass: f32,
}

/// Panel appearance controlled by style (`panel` in the `.theme` file).
///
/// `None` = "leave the user's choice" (Settings → Appearance → Panel).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PanelTheme {
    /// Bar color (`color-bar`). Defaults to `colors.headerbar_bg`.
    pub color: Option<Color>,
    /// Rounded bar (`round`) — depends on panel appearance by default.
    pub round: Option<bool>,
    /// Floating bar (`float`) — does not span the entire edge.
    pub float: Option<bool>,
    /// Bar background opacity (`transparent`/`opacity`), `0.0..=1.0`.
    pub opacity: Option<f32>,
}

impl Theme {
    pub const fn light() -> Self {
        Self {
            spacing: Spacing::standard(),
            radius: Radius::standard(),
            metrics: Metrics::standard(),
            typography: Typography::standard(),
            colors: ColorScheme::light(),
            syntax: SyntaxColors::light(),
            appearance: Appearance::Light,
            reduce_motion: false,
            decorations: DecorationsStyle::Luna,
            panel: PanelTheme {
                color: None,
                round: None,
                float: None,
                opacity: None,
            },
            glass: 0.0,
        }
    }

    pub const fn dark() -> Self {
        Self {
            spacing: Spacing::standard(),
            radius: Radius::standard(),
            metrics: Metrics::standard(),
            typography: Typography::standard(),
            colors: ColorScheme::dark(),
            syntax: SyntaxColors::dark(),
            appearance: Appearance::Dark,
            reduce_motion: false,
            decorations: DecorationsStyle::Luna,
            panel: PanelTheme {
                color: None,
                round: None,
                float: None,
                opacity: None,
            },
            glass: 0.0,
        }
    }

    /// The same theme with a replaced accent and color of content on the accent.
    pub fn accented(mut self, accent: Color, foreground: Color) -> Self {
        self.colors.accent = accent;
        self.colors.accent_fg = foreground;
        self
    }

    /// Applies accessibility settings (text scale, high contrast).
    ///
    /// Called by [`ThemeSettings::resolve_themed`](crate::ThemeSettings::resolve_themed),
    /// so the same configuration works across all libLuna applications.
    pub fn with_accessibility(
        mut self,
        settings: &crate::accessibility::AccessibilitySettings,
    ) -> Self {
        let factor = settings.scale_factor();
        self.reduce_motion = settings.reduce_motion;
        if settings.high_contrast {
            // W wysokim kontraście fokus musi być widoczny także na jasnym tle.
            self.metrics.focus.width = self.metrics.focus.width.max(3.0);
        }
        if (factor - 1.0).abs() > 0.001 {
            self.typography = self.typography.scaled(factor);
            // Tekst musi się mieścić w kontrolkach, kartach i wierszach o stałej
            // wysokości — skalujemy wszystkie elementy, których rozmiar wynika z treści.
            let m = &mut self.metrics;
            m.headerbar.height *= factor;
            m.headerbar.control *= factor;
            m.button.height *= factor;
            m.button.chevron *= factor;
            m.button.chevron_gap *= factor;
            m.entry.height *= factor;
            m.entry.icon *= factor;
            m.dropdown.height *= factor;
            m.dropdown.chevron *= factor;
            m.dropdown.chevron_gap *= factor;
            m.check.size *= factor;
            m.switch.width *= factor;
            m.switch.height *= factor;
            m.group.header *= factor;
            m.tabs.height *= factor;
            m.tabs.close *= factor;
            m.tabs.min_width *= factor;
            m.tabs.max_width *= factor;
            m.menu.item_h *= factor;
            m.menu.section_h *= factor;
            m.pathbar.height *= factor;
            m.stepper.height *= factor;
            m.stepper.button *= factor;
            m.stepper.width *= factor;
            m.sheet.header *= factor;
            m.card.header *= factor;
            m.banner.min_height *= factor;
            m.banner.button_h *= factor;
            m.radio.row_h *= factor;
            m.toast.height *= factor;
            m.itemview.row_h *= factor;
            m.itemview.tile_h *= factor;
            m.itemview.tile_w *= factor;
            m.itemview.icon *= factor;
        }
        if settings.high_contrast {
            self.colors = ColorScheme::high_contrast(
                self.appearance == Appearance::Dark,
                self.colors.accent,
                self.colors.accent_fg,
            );
        }
        self
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_differ() {
        assert_ne!(
            Theme::light().colors.window_bg,
            Theme::dark().colors.window_bg
        );
        assert_eq!(Theme::light().appearance, Appearance::Light);
        assert_eq!(Theme::dark().appearance, Appearance::Dark);
    }

    #[test]
    fn standard_tokens_are_sane() {
        let s = Spacing::standard();
        assert!(s.xs < s.sm && s.sm < s.md && s.md < s.lg && s.lg < s.xl);
        let t = Typography::standard();
        assert!(t.title.size > t.heading.size && t.heading.size > t.body.size);
    }

    #[test]
    fn accessibility_scales_text_and_controls() {
        let settings = crate::accessibility::AccessibilitySettings {
            text_scale: 150,
            high_contrast: false,
            reduce_motion: false,
        };
        let scaled = Theme::dark().with_accessibility(&settings);
        let base = Theme::dark();
        assert!((scaled.typography.body.size - base.typography.body.size * 1.5).abs() < 0.01);
        assert!((scaled.metrics.button.height - base.metrics.button.height * 1.5).abs() < 0.01);
        // Tekst w zakładkach, menu, panelu i toastach też musi mieć więcej miejsca.
        assert!((scaled.metrics.tabs.height - base.metrics.tabs.height * 1.5).abs() < 0.01);
        assert!((scaled.metrics.menu.item_h - base.metrics.menu.item_h * 1.5).abs() < 0.01);
        assert!((scaled.metrics.dropdown.height - base.metrics.dropdown.height * 1.5).abs() < 0.01);
        assert!((scaled.metrics.sheet.header - base.metrics.sheet.header * 1.5).abs() < 0.01);
        assert!((scaled.metrics.toast.height - base.metrics.toast.height * 1.5).abs() < 0.01);
        // Akcent i wygląd zostają bez zmian.
        assert_eq!(scaled.colors.accent, base.colors.accent);
        assert_eq!(scaled.appearance, Appearance::Dark);
    }

    #[test]
    fn high_contrast_keeps_the_users_accent() {
        let base = Theme::dark();
        let settings = crate::accessibility::AccessibilitySettings {
            text_scale: 100,
            high_contrast: true,
            reduce_motion: false,
        };
        let contrast = base.with_accessibility(&settings);
        assert_eq!(contrast.colors.accent, base.colors.accent);
        assert_ne!(contrast.colors.window_bg, base.colors.window_bg);
        assert_eq!(contrast.colors.window_bg, Color::from_rgba8(0, 0, 0, 0xff));
    }

    #[test]
    fn reduce_motion_is_carried_by_the_theme() {
        let settings = crate::accessibility::AccessibilitySettings {
            text_scale: 100,
            high_contrast: false,
            reduce_motion: true,
        };
        assert!(Theme::dark().with_accessibility(&settings).reduce_motion);
        assert!(!Theme::dark().reduce_motion);
    }
}
