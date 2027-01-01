//! # libluna-core
//!
//! Foundation of libLuna: primitives independent of the platform or drawing backend.
//!
//! - [`geometry`] — `Point`, `Size`, `Rect`, `Insets` (in logical pixels).
//! - [`color`] — [`Color`] in sRGB space with an alpha channel.
//! - [`scale`] — [`Scale`] for converting logical pixels to physical.
//! - [`event`] — [`Event`] and accompanying input types.
//! - [`motion`] — [`Easing`] curves and [`lerp`] interpolation (motion math).
//! - [`runtime`] — choosing the `XDG_RUNTIME_DIR` directory (shared by compositor and clients).
//! - [`style`] — appearance tokens ([`style::Theme`], spacing, radius, typography).
//!
//! The module does not depend on Wayland or a specific rasterizer — it is the shared
//! dictionary of types for the entire rest of the toolkit.

/// Version of the Luna environment (release), independent of individual package versions.
pub const VERSION: &str = "0.20.0";

/// Codename of the current Luna release.
pub const CODENAME: &str = "Luna Island";

pub mod primitives;
pub mod system;
pub mod theme;

// Compatibility re-exports: every historical `libluna_core::<module>` path
// keeps working while modules are grouped by responsibility.
pub use primitives::{civil, color, event, geometry, motion, scale};
pub use system::{
    accounts, clock_state, compositor, config, cursor, desktop, display, egg, equalizer, fonts,
    global_menu, greeter, holidays, icons, idle, input, lock, printers, region, runtime, shortcuts,
    sound, workspaces,
};
pub use theme::{accessibility, appearance, panel_settings, style, theme_file, window_settings};

pub use accessibility::{AccessibilitySettings, TEXT_SCALE_CHOICES};
pub use appearance::{system_dark, Accent, ThemePreference, ThemeSettings};
pub use color::Color;
pub use compositor::CompositorSettings;
pub use cursor::{CursorChoice, CursorSettings, CursorThemeInfo};
pub use desktop::{DesktopEntry, DesktopItemKind, DesktopSettings};
pub use display::{DisplaySettings, OutputMode, OutputPreference};
pub use event::{
    ButtonState, ClipboardData, Event, KeyEvent, Modifiers, PointerButton, PointerEvent,
    ScrollEvent, WindowEvent, SCROLL_NOTCH_PX, SCROLL_WHEEL_AXIS_PX,
};
pub use geometry::{Insets, Point, Rect, Size};
pub use global_menu::{GlobalMenu, GlobalMenuItem, GlobalMenuTop, GLOBAL_MENU_SOCKET_NAME};
pub use greeter::GreeterSettings;
pub use icons::{IconSet, IconSettings, IconTheme, DEFAULT_ICON_SET};
pub use input::{
    InputSettings, MAX_REPEAT_DELAY, MAX_REPEAT_RATE, MIN_REPEAT_DELAY, MIN_REPEAT_RATE,
};
pub use lock::{LockSettings, LockWallpaper};
pub use motion::{lerp, Animation, Easing};
pub use panel_settings::{PanelLook, PanelPosition, PanelSettings, TrayStyle};
pub use region::RegionSettings;
pub use scale::Scale;
pub use shortcuts::{Binding, ShortcutAction, ShortcutProfile, ShortcutSettings};
pub use style::{
    ActionRowMetrics, AvatarMetrics, BannerMetrics, BarMetrics, BottomSheetMetrics, ButtonMetrics,
    CardMetrics, CheckMetrics, ContainerMetrics, DropDownMetrics, EntryMetrics, FocusMetrics,
    GroupMetrics, HeaderBarMetrics, ItemViewMetrics, MenuMetrics, Metrics, NavMetrics,
    PagerMetrics, PanelTheme, PathBarMetrics, RadioMetrics, Radius, ScrollViewMetrics,
    SegmentedMetrics, ShortcutMetrics, SliderMetrics, Spacing, SpinnerMetrics, SplitMetrics,
    StatusPageMetrics, StepperMetrics, SwitchMetrics, SyntaxColors, TabsMetrics, Theme,
    ToastMetrics, TooltipMetrics, Typography,
};
pub use theme_file::{available as available_themes, StyledTheme, ThemePatch};
pub use window_settings::{
    effective_decorations, DecorationsPreference, DecorationsStyle, WindowSettings,
};
pub use workspaces::{WorkspaceLayout, MAX_WORKSPACES, MIN_WORKSPACES};
