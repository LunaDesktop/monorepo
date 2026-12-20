//! # libluna-widgets
//!
//! A set of libLuna widgets in the **immediate** model: a widget is an ordinary struct with state,
//! and the application calls `paint` (drawing) and `*_at`/`click_at` (hit-testing and state
//! changes) for it. This makes widgets easy to test (hit-test without a window) and cheap.
//!
//! Eventually (M2) a retained tree with `measure`/`allocate` will be built on top of this; these widgets
//! will become its leaves, but the contract (`paint`/`hit`) remains.
//!
//! Widgets:
//! - [`ViewSwitcher`] — segmented switcher (`Lista | Siatka`, `Jasny | Ciemny | Auto`).
//! - [`NavList`] — navigation menu (sections + items).
//! - [`Menu`] — popover with items, separators and shortcuts (the `☰` menu).
//! - [`Button`] — button with label and variants.
//! - [`Switch`] — on/off switch.
//! - [`Slider`] — 0..1 slider.
//! - [`DropDown`] — drop-down list (expanded via [`Menu`]).
//! - [`HeaderBar`] — window title bar (CSD) with window controls and a content area.
//! - [`TabBar`] / [`TabView`] — tab bar and page model (add, close, select).
//! - [`BottomSheet`] — bottom (modal) panel with a “grabber” and close.
//! - [`Pager`] — page carousel (horizontal scrolling + dot indicators).
//! - [`PathBar`] — path bar (breadcrumbs) with separators and ellipsis collapsing.
//! - [`Entry`] — text field (cursor, editing, optional icon and clear).
//! - [`SearchEntry`] — search text field (magnifier, cursor, clear).
//! - [`ItemView`] — item view (files/directories) in a grid or list.
//! - [`ScrollView`] — vertical scrolling (bar + “thumb”).
//! - [`Stepper`] — stepper (`−` value `+`).
//! - [`CheckButton`] — checkbox with label.
//! - [`RadioGroup`] — list of options with single selection.
//! - [`Card`] — card with header and content area.
//! - [`ActionRow`] — settings row (title/subtitle + area for a control).
//! - [`Toast`] — short notification (overlay) with optional action.
//! - [`StatusPage`] — status screen (empty/welcome): icon, title, description, action.
//! - [`Spinner`] — busy indicator (rotating arc).
//! - [`Tooltip`] — tooltip bubble above an element.
//! - [`Banner`] — message bar (info/warning/error) with actions.
//! - [`Avatar`] — circular avatar with initials.
//! - [`Badge`] — small status pill (tone + optional dot).
//! - [`ShortcutLabel`] — keyboard shortcut as keys (`Ctrl` `+` `N`).
//! - [`ToggleGroup`] — group of toggles (multiple selection).
//! - [`SplitButton`] — split button (action + arrow).
//! - [`Bin`] — single-child container (padding + alignment).
//! - [`Row`] — list row (switch/combo/expander/entry/spin…) — the “boxed list” family.
//! - [`PreferencesGroup`] / [`PreferencesPage`] — settings group and page.
//! - [`Dialog`] (+ [`AlertDialog`], [`AboutDialog`], [`ShortcutsDialog`], [`PreferencesDialog`]) — modal windows.
//! - [`NavigationView`] / [`NavigationSplitView`] / [`OverlaySplitView`] / [`Sidebar`] — navigation.
//! - [`Label`], [`Separator`], [`ProgressBar`], [`LevelBar`], [`Frame`], [`Revealer`], [`Overlay`],
//!   [`AspectFrame`] — presentation widgets (GTK4 Display).
//! - [`ToggleButton`], [`LinkButton`], [`ColorButton`] — other buttons (GTK4).
//! - [`PasswordEntry`], [`EditableLabel`] — special fields (GTK4).
//! - [`CenterBox`], [`Grid`], [`Fixed`], [`Paned`], [`Stack`], [`ActionBar`], [`PopoverMenuBar`] —
//!   GTK4 containers (`Box` = layout tree stack: [`Node::hbox`]/[`Node::vbox`]).
//! - [`MenuButton`], [`SearchBar`], [`Expander`], [`Statusbar`], [`Calendar`] — more GTK4 widgets.
//! - [`Image`], [`TextView`] — image (vector icons) and multiline field (GTK4).
//! - [`CodeView`] — code editor: colored spans, gutter with line numbers,
//!   current line, scrolling in both axes and cursor hit-testing in text.
//! - [`Popover`], [`ColumnView`], [`Assistant`] — generic popover, table and step wizard (GTK4).
//! - [`Scrollbar`]/[`Adjustment`], [`ColorChooser`] — scrolling (both axes) and color palette.
//! - Animations (`libluna-core::motion`): `Easing`/`lerp`/`Animation`; used in [`Revealer`],
//!   [`Toast`] and [`Stack`] transitions ([`StackTransition`]).
//! - [`FlowBox`], [`SpinButton`], [`EmojiChooser`], [`NavigationRail`] — more libLuna widgets.
//! - [`FocusModel`] — keyboard navigation (`Tab`/`Shift+Tab`) and focus ring
//!   ([`paint_focus_ring`]).
//! - [`Hover`] — cursor tracking and consistent highlighting of elements (panel, launcher, lists).
//! - [`Viewport`], [`WindowHandle`] — window/area helpers (GTK4).
//! - GTK4-style aliases: [`Carousel`] = [`Pager`], [`ScrolledWindow`] = [`ScrollView`],
//!   [`StackSwitcher`] = [`ViewSwitcher`], [`Notebook`] = [`TabView`], [`ListBox`] = [`NavList`].
//! - [`Carousel`] (alias [`Pager`]), [`ToolbarView`], [`WindowTitle`], [`Clamp`], [`WrapBox`],
//!   [`BreakpointBin`], [`ButtonContent`] — helpers.
//!
//! Layout (retained tree, `measure`/`allocate`): [`layout`] ([`Node`], [`Layout`], [`Constraints`]).
//!
//! ```no_run
//! use libluna_widgets::{PaintCtx, ViewSwitcher};
//! # fn demo(ctx: &mut PaintCtx, rect: libluna_core::Rect) {
//! let mut switcher = ViewSwitcher::new(["Lista", "Siatka"]);
//! switcher.paint(ctx, rect);
//! # }
//! ```

pub mod action_row;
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
pub mod code_view;
pub mod color_chooser;
pub mod column_view;
pub mod containers;
pub mod ctx;
pub mod dialogs;
pub mod display;
pub mod dropdown;
pub mod emoji_chooser;
pub mod entries;
pub mod entry;
pub mod expander;
pub mod flow_box;
pub mod focus;
pub mod header_bar;
pub mod helpers;
pub mod hover;
pub mod icon;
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
pub mod tooltip;
pub mod view_switcher;
mod word;

pub use action_row::ActionRow;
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
pub use code_view::{token_color, CodeMetrics, CodeView, Span, TokenKind};
pub use color_chooser::ColorChooser;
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
pub use emoji_chooser::EmojiChooser;
pub use entries::{EditableLabel, PasswordEntry};
pub use entry::{Entry, EntryIcon, TextInput};
pub use expander::Expander;
pub use flow_box::FlowBox;
pub use focus::{is_activate_key, paint_focus_ring, FocusModel};
pub use header_bar::{ControlsLayout, ControlsSide, HeaderBar, TitleAlign, WindowControl};
pub use helpers::{
    BreakpointBin, ButtonContent, Clamp, ToolbarRects, ToolbarView, WindowHandle, WindowTitle,
    WindowTitleRects, WrapBox,
};
pub use hover::{hover_fill, Hover, Hoverable};
pub use icon::{
    icon_for_hint, paint_icon, paint_icon_themed, paint_named_icon, sidebar_icon, IconName,
};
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
pub use scroll_view::ScrollView;
/// `ScrolledWindow` — GTK4-style name for [`ScrollView`].
pub use scroll_view::ScrollView as ScrolledWindow;
pub use scrollbar::{Adjustment, Scrollbar};
pub use search_bar::SearchBar;
pub use search_entry::SearchEntry;
pub use shortcut_label::ShortcutLabel;
pub use slider::Slider;
pub use spin_button::{SpinArrow, SpinButton};
pub use spinner::Spinner;
pub use split_button::{SplitButton, SplitRects};
pub use status_page::{StatusIcon, StatusPage, StatusRects};
pub use statusbar::Statusbar;
pub use stepper::{Stepper, StepperSide};
pub use surface::{Surface, SurfaceTone};
pub use switch::Switch;
pub use tab_bar::{ScrollDir, Tab, TabBar};
pub use tab_view::TabView;
/// `Notebook` — GTK4-style name for [`TabView`].
pub use tab_view::TabView as Notebook;
pub use text_view::TextView;
pub use toast::Toast;
pub use toggle_group::ToggleGroup;
pub use tooltip::Tooltip;
/// `StackSwitcher` — name for [`ViewSwitcher`] as a stack page switcher (GTK4).
pub use view_switcher::ViewSwitcher as StackSwitcher;
pub use view_switcher::ViewSwitcher;
