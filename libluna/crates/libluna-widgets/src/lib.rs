//! # libluna-widgets
//!
//! Widgets for libLuna in the **immediate** model: a widget is an ordinary struct with state, and
//! the application calls `paint` (drawing) and `*_at` / `click_at` (hit-testing and state changes).
//! This keeps widgets easy to test (hit-test without a window) and cheap to compose.
//!
//! ## Style and theming (new standard)
//!
//! Applications should use the [`style`] facade instead of reimplementing cards, hero panels,
//! glows, headers or accessibility scaling locally. Every visual value comes from [`libluna_core::Theme`]
//! (`colors`, `radius`, `spacing`, `typography`, `metrics`). Glassmorphism (`theme.glass > 0`) is
//! applied by the platform as an aurora backdrop under the window fill (`theme.colors.window_bg`).
//!
//! Key style primitives:
//! - [`style::Surface`] / [`style::Card`], [`paint_glass_card`], [`paint_frosted_panel`],
//!   [`paint_panel_shadow`], [`paint_panel_edge`], [`paint_backdrop`] — surfaces and glass.
//! - [`HeaderBar`], [`Toolbar`], [`PageHeader`], [`IconButton`], [`IconTile`] — window and page chrome.
//! - [`HeroLayout`] + [`hero_layout`] + [`paint_hero_panel`] / [`paint_hero_visual_card`] /
//!   [`paint_hero_disc`] / [`paint_hero_chip`] / [`paint_hero_info`] — large status cards.
//! - [`AppearanceTile`], [`ColorSwatches`] — appearance and accent pickers.
//! - [`SectionHeading`], [`CodeBlock`] — documentation sections and code snippets.
//! - [`paint_soft_glow`] / [`soft_glow_image`] — cached soft radial glow.
//! - [`ui_scale`] / [`scale_metric`] — accessibility scaling from `theme.typography.body`.
//!
//! ## Widget families
//!
//! - **Basics**: [`Button`], [`ToggleButton`], [`LinkButton`], [`ColorButton`], [`SplitButton`],
//!   [`MenuButton`], [`Label`], [`Separator`], [`Image`], [`Avatar`], [`Badge`], [`Spinner`],
//!   [`ProgressBar`], [`LevelBar`], [`ShortcutLabel`], [`Tooltip`], [`IconButton`], [`IconTile`].
//! - **Style / chrome**: [`Surface`], [`Card`], [`PageHeader`], [`Toolbar`], [`ToolbarView`],
//!   [`HeaderBar`], [`WindowTitle`], [`AppearanceTile`], [`ColorSwatches`], [`HeroLayout`].
//! - **Forms**: [`Entry`], [`SearchEntry`], [`PasswordEntry`], [`EditableLabel`], [`SearchBar`],
//!   [`TextView`], [`SpinButton`], [`Stepper`], [`Slider`], [`Switch`], [`CheckButton`],
//!   [`RadioGroup`], [`DropDown`], [`ToggleGroup`], [`Calendar`], [`ColorChooser`], [`EmojiChooser`].
//! - **Navigation**: [`ViewSwitcher`], [`NavList`], [`NavigationRail`], [`TabBar`], [`TabView`],
//!   [`PathBar`], [`Pager`], [`NavigationView`], [`NavigationSplitView`], [`OverlaySplitView`],
//!   [`Sidebar`], [`PopoverMenuBar`], [`Menu`].
//! - **Layout / containers**: [`Bin`], [`Row`], [`PreferencesGroup`], [`PreferencesPage`],
//!   [`ActionRow`], [`Expander`], [`FlowBox`], [`Paned`], [`Stack`], [`Grid`], [`Fixed`],
//!   [`CenterBox`], [`Clamp`], [`AspectFrame`], [`Frame`], [`Overlay`], [`Revealer`], [`WrapBox`],
//!   [`BreakpointBin`], [`ButtonContent`], [`ActionBar`], [`Viewport`], [`WindowHandle`].
//! - **Collections / media**: [`ItemView`], [`ColumnView`], [`ScrollView`], [`Scrollbar`],
//!   [`Adjustment`], [`MediaControls`], [`Picture`], [`CodeView`].
//! - **Feedback / overlays**: [`InfoBar`], [`Banner`], [`Notification`], [`Toast`], [`StatusPage`], [`Statusbar`],
//!   [`Popover`], [`BottomSheet`], [`Dialog`], [`AlertDialog`], [`AboutDialog`],
//!   [`ShortcutsDialog`], [`PreferencesDialog`], [`Assistant`].
//! - **State and input**: [`FocusModel`], [`Hover`], [`paint_focus_ring`], [`hover_fill`].
//! - GTK4-style aliases: [`Carousel`] = [`Pager`], [`ScrolledWindow`] = [`ScrollView`],
//!   [`StackSwitcher`] = [`ViewSwitcher`], [`Notebook`] = [`TabView`], [`ListBox`] = [`NavList`].
//!
//! Layout (retained tree, `measure`/`allocate`): [`layout`] ([`Node`], [`Layout`], [`Constraints`]).
//!
//! ```no_run
//! use libluna_widgets::style::{paint_hero_panel, IconButton, IconName};
//! use libluna_widgets::PaintCtx;
//! # fn demo(ctx: &mut PaintCtx, rect: libluna_core::Rect) {
//! paint_hero_panel(ctx, rect);
//! let button = IconButton::new(IconName::Settings).active(true);
//! button.paint(ctx, rect);
//! # }
//! ```

pub mod action_row;
pub mod appearance_tile;
pub mod assistant;
pub mod avatar;
pub mod badge;
pub mod banner;
pub mod bin;
pub mod bottom_sheet;
pub mod button;
pub mod buttons;
pub mod calendar;
pub mod card;
pub mod check_button;
pub mod clipboard;
pub mod code_block;
pub mod code_view;
pub mod color_chooser;
pub mod color_swatches;
pub mod column_view;
pub mod containers;
pub mod ctx;
pub mod dialogs;
pub mod display;
pub mod dropdown;
pub mod effects;
pub mod emoji_chooser;
pub mod entries;
pub mod entry;
pub mod expander;
pub mod flow_box;
pub mod focus;
pub mod glass;
pub mod header_bar;
pub mod helpers;
pub mod hero;
pub mod hover;
pub mod icon;
pub mod icon_button;
pub mod icon_tile;
pub mod image;
pub mod infobar;
pub mod item_view;
pub mod layout;
pub mod media_controls;
pub mod menu;
pub mod menu_button;
pub mod nav_list;
pub mod navigation;
pub mod navigation_rail;
pub mod notification;
pub mod page_header;
pub mod pager;
pub mod path_bar;
pub mod picture;
pub mod popover;
pub mod preferences;
pub mod radio_group;
pub mod rows;
pub mod scroll_area;
pub mod scroll_view;
pub mod scrollbar;
pub mod search_bar;
pub mod search_entry;
pub mod section_heading;
pub mod shortcut_label;
pub mod slider;
pub mod spin_button;
pub mod spinner;
pub mod split_button;
pub mod status_page;
pub mod statusbar;
pub mod stepper;
pub mod surface;
pub mod switch;
pub mod tab_bar;
pub mod tab_view;
pub mod text_view;
pub mod toast;
pub mod toggle_group;
pub mod toolbar;
pub mod tooltip;
pub mod view_switcher;
mod word;

/// Shared visual-style helpers for applications.
///
/// Applications should build their windows from these primitives instead of reimplementing
/// cards, hero panels, glows, header bars and accessibility scaling locally. This facade is
/// the recommended entry point when an application wants the same look as Luna Settings.
pub mod style {
    pub use crate::appearance_tile::{AppearancePreview, AppearanceTile};
    pub use crate::card::Card;
    pub use crate::code_block::{code_token_color, CodeBlock};
    pub use crate::color_swatches::ColorSwatches;
    pub use crate::effects::{paint_soft_glow, soft_glow_image};
    pub use crate::glass::{
        enabled as glass_enabled, frosted_bg, header_bg, paint_backdrop, paint_frosted_panel,
        paint_glass_card, paint_panel_edge, paint_panel_shadow,
    };
    pub use crate::header_bar::{ControlsSide, HeaderBar};
    pub use crate::helpers::{scale_metric, ui_scale};
    pub use crate::hero::{
        arc_points, hero_layout, paint_hero_chip, paint_hero_disc, paint_hero_info,
        paint_hero_panel, paint_hero_visual_card, HeroLayout, HERO_GAP, HERO_INFO_MIN_WIDTH,
        HERO_PAD,
    };
    pub use crate::icon::{paint_icon, paint_icon_themed, IconName};
    pub use crate::icon_button::IconButton;
    pub use crate::icon_tile::{IconTile, IconTileStyle};
    pub use crate::notification::{Notification, NotificationKind};
    pub use crate::page_header::PageHeader;
    pub use crate::section_heading::SectionHeading;
    pub use crate::surface::{
        centered_modal, paint_close_button, paint_inner_surface, paint_modal_card, paint_scrim,
        Surface, SurfaceTone,
    };
    pub use crate::toolbar::{Toolbar, ToolbarAction, ToolbarLayout, ToolbarState};
}

pub use action_row::ActionRow;
pub use appearance_tile::{AppearancePreview, AppearanceTile};
pub use assistant::Assistant;
pub use avatar::Avatar;
pub use badge::{Badge, BadgeTone};
pub use banner::{Banner, BannerKind, BannerRects};
pub use bin::{Bin, BinAlign};
pub use bottom_sheet::BottomSheet;
pub use button::{Button, ButtonVariant};
pub use buttons::{ColorButton, LinkButton, ToggleButton};
pub use calendar::Calendar;
pub use card::Card;
pub use check_button::CheckButton;
pub use clipboard::{clipboard_command, TextClipboardCommand};
pub use code_block::{code_token_color, CodeBlock, CODE_BLOCK_PAD};
pub use code_view::{token_color, CodeMetrics, CodeView, Span, TokenKind};
pub use color_chooser::ColorChooser;
pub use color_swatches::ColorSwatches;
pub use column_view::{Column, ColumnView};
pub use containers::{
    ActionBar, CenterBox, Fixed, Grid, Paned, PopoverMenuBar, Stack, StackFrame, StackTransition,
    Viewport,
};
pub use ctx::PaintCtx;
pub use dialogs::{
    AboutDialog, AlertDialog, AlertRects, Dialog, DialogRects, PreferencesDialog, ShortcutsDialog,
};
pub use display::{
    ellipsize, ellipsize_weighted, wrap_text, AspectFrame, Frame, Label, LabelAlign, LevelBar,
    Orientation, Overlay, ProgressBar, Revealer, Separator,
};
pub use dropdown::DropDown;
pub use effects::{paint_soft_glow, soft_glow_image};
pub use emoji_chooser::EmojiChooser;
pub use entries::{EditableLabel, PasswordEntry};
pub use entry::{Entry, EntryIcon, TextInput};
pub use expander::Expander;
pub use flow_box::FlowBox;
pub use focus::{is_activate_key, paint_focus_ring, FocusModel};
pub use glass::{
    frosted_bg, header_bg, paint_backdrop as paint_glass_backdrop, paint_frosted_panel,
    paint_glass_card, paint_panel_edge, paint_panel_shadow,
};
pub use header_bar::{ControlsLayout, ControlsSide, HeaderBar, TitleAlign, WindowControl};
pub use helpers::{
    scale_metric, ui_scale, BreakpointBin, ButtonContent, Clamp, ToolbarRects, ToolbarView,
    WindowHandle, WindowTitle, WindowTitleRects, WrapBox,
};
pub use hero::{
    arc_points, hero_layout, paint_hero_chip, paint_hero_disc, paint_hero_info, paint_hero_panel,
    paint_hero_visual_card, HeroLayout, HERO_GAP, HERO_INFO_MIN_WIDTH, HERO_PAD,
};
pub use hover::{hover_fill, Hover, Hoverable};
pub use icon::{
    icon_for_hint, paint_icon, paint_icon_themed, paint_named_icon, sidebar_icon, IconName,
};
pub use icon_button::IconButton;
pub use icon_tile::{IconTile, IconTileStyle};
pub use image::{Image, ImageIcon};
pub use infobar::{InfoBar, InfoBarKind, InfoBarRects};
pub use item_view::{Item, ItemKind, ItemView, ViewMode};
pub use layout::{Constraints, Layout, LayoutCtx, Node};
pub use media_controls::{MediaControls, MediaRects};
pub use menu::{Menu, MenuEntry, MenuRow};
pub use menu_button::MenuButton;
/// `ListBox` — GTK4-style name for [`NavList`].
pub use nav_list::NavList as ListBox;
pub use nav_list::{NavEntry, NavList, NavRow};
pub use navigation::{NavigationSplitView, NavigationView, OverlaySplitView, Sidebar};
pub use navigation_rail::NavigationRail;
pub use notification::{Notification, NotificationKind, NotificationRects};
pub use page_header::PageHeader;
pub use pager::Pager;
/// `Carousel` — libadwaita-style name for [`Pager`].
pub use pager::Pager as Carousel;
pub use path_bar::PathBar;
pub use picture::{ContentFit, Picture};
pub use popover::{Popover, PopoverPlacement};
pub use preferences::{PreferencesGroup, PreferencesPage};
pub use radio_group::RadioGroup;
pub use rows::{Row, RowRects, RowSuffix};
pub use scroll_area::{ScrollArea, ScrollDrag, SCROLL_STEP};
/// `ScrolledWindow` — GTK4-style name for [`ScrollView`].
pub use scroll_view::ScrollView as ScrolledWindow;
pub use scroll_view::{
    edge_scrollbar_viewport, paint_overlay_scrollbar, scrollbar_hover_at, ScrollView,
};
pub use scrollbar::{Adjustment, Scrollbar};
pub use search_bar::SearchBar;
pub use search_entry::SearchEntry;
pub use section_heading::SectionHeading;
pub use shortcut_label::ShortcutLabel;
pub use slider::Slider;
pub use spin_button::{SpinArrow, SpinButton};
pub use spinner::Spinner;
pub use split_button::{SplitButton, SplitRects};
pub use status_page::{StatusIcon, StatusPage, StatusRects};
pub use statusbar::Statusbar;
pub use stepper::{Stepper, StepperSide};
pub use surface::{
    centered_modal, paint_close_button, paint_inner_surface, paint_modal_card, paint_scrim,
    Surface, SurfaceTone,
};
pub use switch::Switch;
pub use tab_bar::{ScrollDir, Tab, TabBar};
pub use tab_view::TabView;
/// `Notebook` — GTK4-style name for [`TabView`].
pub use tab_view::TabView as Notebook;
pub use text_view::TextView;
pub use toast::Toast;
pub use toggle_group::ToggleGroup;
pub use toolbar::{Toolbar, ToolbarAction, ToolbarLayout, ToolbarState};
pub use tooltip::Tooltip;
/// `StackSwitcher` — name for [`ViewSwitcher`] as a stack page switcher (GTK4).
pub use view_switcher::ViewSwitcher as StackSwitcher;
pub use view_switcher::ViewSwitcher;
