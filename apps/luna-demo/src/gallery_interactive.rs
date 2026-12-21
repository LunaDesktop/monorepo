//! Interaktywne przykłady widgetów w dokumentacji.
//!
//! Każdy wpis z [`Kind`] ma prawdziwy, działający przykład: kliknięcia i klawisze
//! zmieniają stan, który rysowany jest przez widgety z `libluna-widgets`. Wszystkie
//! wpisy katalogu mają interaktywny przykład; [`Kind::Static`] jest tylko awaryjnym
//! trybem dla przyszłych podglądów bez stanu (rysowanych z [`crate::gallery_previews`]).

use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use libluna_core::civil::CivilDate;
use libluna_core::style::weight;
use libluna_core::{ButtonState, Insets, KeyEvent, Point, Rect, Size, Theme};
#[cfg(test)]
use libluna_render::TextEngine;
use libluna_render::{ImageData, TextLayout};
use libluna_widgets::{
    hero_layout, paint_frosted_panel, paint_glass_card, paint_hero_disc, paint_hero_info,
    paint_hero_panel, paint_hero_visual_card, paint_icon, paint_soft_glow, ActionBar, ActionRow,
    Adjustment, AppearancePreview, AppearanceTile, AspectFrame, Assistant, Avatar, Badge,
    BadgeTone, Banner, BannerKind, BinAlign, BreakpointBin, Button, ButtonVariant, Calendar, Card,
    CheckButton, Clamp, CodeBlock, ColorButton, ColorChooser, ColorSwatches, Column, ColumnView,
    ContentFit, ControlsSide, DropDown, EditableLabel, EmojiChooser, Entry, Expander, FlowBox,
    Frame, Grid, HeaderBar, IconButton, IconName, IconTile, IconTileStyle, Image, ImageIcon,
    InfoBar, InfoBarKind, Item, ItemView, Label, LabelAlign, LevelBar, LinkButton, MediaControls,
    Menu, MenuButton, MenuEntry, NavEntry, NavList, NavigationRail, NavigationSplitView,
    NavigationView, Notification, NotificationKind, Orientation, Overlay, OverlaySplitView,
    PageHeader, Pager, PaintCtx, Paned, PasswordEntry, PathBar, Picture, Popover, PopoverMenuBar,
    PopoverPlacement, PreferencesGroup, PreferencesPage, ProgressBar, RadioGroup, Revealer, Row,
    ScrollView, Scrollbar, SearchBar, SearchEntry, SectionHeading, Separator, ShortcutLabel,
    Sidebar, Slider, SpinButton, Spinner, Stack, StatusIcon, StatusPage, Statusbar, Stepper,
    StepperSide, Surface, Switch, TabBar, TabView, TextInput, TextView, TitleAlign, ToggleButton,
    ToggleGroup, Toolbar, ToolbarState, ToolbarView, Tooltip, ViewMode, ViewSwitcher,
    WindowControl, WindowTitle, WrapBox,
};

/// Co robi dany widget w trybie interaktywnym.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Button,
    ButtonsExtra,
    SplitButton,
    MenuButton,
    Entry,
    Password,
    Search,
    SearchBar,
    TextView,
    Slider,
    Switch,
    Check,
    Radio,
    DropDown,
    ToggleGroup,
    Calendar,
    ColorChooser,
    Emoji,
    Spin,
    Stepper,
    ViewSwitcher,
    NavList,
    NavRail,
    TabBar,
    PathBar,
    Pager,
    NavigationView,
    NavigationSplit,
    OverlaySplit,
    Menu,
    PopoverMenuBar,
    Expander,
    FlowBox,
    Paned,
    Stack,
    ItemView,
    ColumnView,
    Media,
    Progress,
    InfoBar,
    Banner,
    StatusPage,
    HeaderBar,
    Assistant,
    IconButton,
    ColorSwatches,
    AppearanceTile,
    Label,
    Separator,
    Image,
    Avatar,
    Badge,
    Spinner,
    ShortcutLabel,
    Tooltip,
    Icons,
    SurfaceGlass,
    Hero,
    IconTile,
    PageHeader,
    Toolbar,
    SoftGlow,
    SectionHeading,
    CodeBlock,
    EditableLabel,
    TabView,
    Sidebar,
    Card,
    PreferencesGroup,
    PreferencesPage,
    ActionRow,
    RowList,
    GridLayout,
    FrameLayout,
    WrapLayout,
    ToolbarViewLayout,
    ScrollViewDemo,
    ScrollbarDemo,
    Picture,
    ToastDemo,
    StatusbarDemo,
    NotificationDemo,
    PopoverDemo,
    WindowTitleDemo,
    DialogDemo,
    AlertDemo,
    AboutDemo,
    ShortcutsDemo,
    PreferencesDemo,
    BottomSheetDemo,
    /// Tylko podgląd (prawdziwy widget, ale bez stanu).
    Static,
}

/// Mapowanie nazwy wpisu katalogu na zachowanie interaktywne.
pub fn kind(name: &str) -> Kind {
    match name {
        "Button" => Kind::Button,
        "ToggleButton / LinkButton / ColorButton" => Kind::ButtonsExtra,
        "SplitButton" => Kind::SplitButton,
        "MenuButton" => Kind::MenuButton,
        "Entry" => Kind::Entry,
        "PasswordEntry" => Kind::Password,
        "SearchEntry" => Kind::Search,
        "SearchBar" => Kind::SearchBar,
        "TextView" => Kind::TextView,
        "Slider" => Kind::Slider,
        "Switch" => Kind::Switch,
        "CheckButton" => Kind::Check,
        "RadioGroup" => Kind::Radio,
        "DropDown" => Kind::DropDown,
        "ToggleGroup" => Kind::ToggleGroup,
        "Calendar" => Kind::Calendar,
        "ColorChooser" => Kind::ColorChooser,
        "EmojiChooser" => Kind::Emoji,
        "SpinButton" => Kind::Spin,
        "Stepper" => Kind::Stepper,
        "ViewSwitcher" => Kind::ViewSwitcher,
        "NavList" => Kind::NavList,
        "NavigationRail" => Kind::NavRail,
        "TabBar" => Kind::TabBar,
        "PathBar" => Kind::PathBar,
        "Pager" => Kind::Pager,
        "NavigationView" => Kind::NavigationView,
        "NavigationSplitView" => Kind::NavigationSplit,
        "OverlaySplitView" => Kind::OverlaySplit,
        "Menu" => Kind::Menu,
        "PopoverMenuBar" => Kind::PopoverMenuBar,
        "Expander" => Kind::Expander,
        "FlowBox" => Kind::FlowBox,
        "Paned" => Kind::Paned,
        "Stack" => Kind::Stack,
        "ItemView" => Kind::ItemView,
        "ColumnView" => Kind::ColumnView,
        "MediaControls" => Kind::Media,
        "ProgressBar / LevelBar" => Kind::Progress,
        "InfoBar" => Kind::InfoBar,
        "Banner" => Kind::Banner,
        "StatusPage" => Kind::StatusPage,
        "HeaderBar" => Kind::HeaderBar,
        "Assistant" => Kind::Assistant,
        "IconButton" => Kind::IconButton,
        "ColorSwatches" => Kind::ColorSwatches,
        "AppearanceTile" => Kind::AppearanceTile,
        "Label" => Kind::Label,
        "Separator" => Kind::Separator,
        "Image" => Kind::Image,
        "Avatar" => Kind::Avatar,
        "Badge" => Kind::Badge,
        "Spinner" => Kind::Spinner,
        "ShortcutLabel" => Kind::ShortcutLabel,
        "Tooltip" => Kind::Tooltip,
        "IconName / paint_icon" => Kind::Icons,
        "Surface / Glass" => Kind::SurfaceGlass,
        "Hero (karta statusu)" => Kind::Hero,
        "IconTile" => Kind::IconTile,
        "PageHeader" => Kind::PageHeader,
        "Toolbar" => Kind::Toolbar,
        "Poświata (paint_soft_glow)" => Kind::SoftGlow,
        "SectionHeading" => Kind::SectionHeading,
        "CodeBlock" => Kind::CodeBlock,
        "EditableLabel" => Kind::EditableLabel,
        "TabView" => Kind::TabView,
        "Sidebar" => Kind::Sidebar,
        "Card" => Kind::Card,
        "PreferencesGroup" => Kind::PreferencesGroup,
        "PreferencesPage" => Kind::PreferencesPage,
        "ActionRow" => Kind::ActionRow,
        "Row" => Kind::RowList,
        "Grid / Fixed / CenterBox / Bin" => Kind::GridLayout,
        "Clamp / AspectFrame / Frame / Overlay / Revealer" => Kind::FrameLayout,
        "WrapBox / BreakpointBin / ButtonContent" => Kind::WrapLayout,
        "ToolbarView / Viewport / WindowHandle / ActionBar" => Kind::ToolbarViewLayout,
        "ScrollView" => Kind::ScrollViewDemo,
        "Scrollbar / Adjustment" => Kind::ScrollbarDemo,
        "Picture" => Kind::Picture,
        "Toast" => Kind::ToastDemo,
        "Statusbar" => Kind::StatusbarDemo,
        "Notification" => Kind::NotificationDemo,
        "Popover" => Kind::PopoverDemo,
        "WindowTitle" => Kind::WindowTitleDemo,
        "Dialog" => Kind::DialogDemo,
        "AlertDialog" => Kind::AlertDemo,
        "AboutDialog" => Kind::AboutDemo,
        "ShortcutsDialog" => Kind::ShortcutsDemo,
        "PreferencesDialog" => Kind::PreferencesDemo,
        "BottomSheet" => Kind::BottomSheetDemo,
        _ => Kind::Static,
    }
}

/// Czy widget ma działający, klikalny przykład.
pub fn supports(name: &str) -> bool {
    kind(name) != Kind::Static
}

/// Advances time-based examples (spinner, progress bar). Returns `true` when another frame
/// should be requested by the application loop.
pub fn animate(name: &str, st: &mut ExampleState, dt: f64) -> bool {
    let dt = dt.clamp(0.0, 0.1);
    match kind(name) {
        Kind::Spinner => {
            st.spinner_pos = (st.spinner_pos + dt * 0.45).rem_euclid(1.0);
            true
        }
        Kind::Progress => {
            st.level = (st.level + dt * 0.22).rem_euclid(1.0);
            true
        }
        _ => false,
    }
}

fn today_civil() -> CivilDate {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    CivilDate::from_unix_days(days)
}

/// Które pole tekstowe ma fokus w przykładzie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    None,
    Entry,
    Password,
    Search,
    SearchBar,
    Note,
}

/// Stan interaktywnych przykładów (wspólny dla wszystkich widgetów).
#[derive(Debug, Clone)]
pub struct ExampleState {
    pub switch_on: bool,
    pub checked: bool,
    pub toggle_on: bool,
    pub slider: f64,
    pub level: f64,
    pub radio: usize,
    pub view: usize,
    pub tab: usize,
    pub drop_selected: usize,
    pub drop_open: bool,
    pub group: [bool; 3],
    pub expanded: bool,
    pub spin: f64,
    pub step: i64,
    pub media_playing: bool,
    pub media_pos: f64,
    pub color: usize,
    pub calendar_year: i32,
    pub calendar_month: u32,
    pub calendar_day: u32,
    pub pager: Pager,
    pub clicks: u32,
    pub last: String,
    pub entry: Entry,
    pub password: PasswordEntry,
    pub search: SearchEntry,
    pub focus: Focus,
    /// Trwa przeciąganie suwaka / szukanie w odtwarzaczu.
    pub dragging: bool,

    // ── Rozszerzone przykłady ──
    pub split_open: bool,
    pub split_clicks: u32,
    pub search_bar: bool,
    pub bar_entry: SearchEntry,
    pub note: TextView,
    pub emoji: usize,
    pub nav_selected: Option<usize>,
    pub rail_selected: usize,
    pub path: PathBar,
    pub menu_selected: Option<usize>,
    pub menu_bar: PopoverMenuBar,
    pub flow_selected: Option<usize>,
    pub paned: Paned,
    pub stack: Stack,
    pub stack_page: usize,
    pub nav_view: NavigationView,
    pub split_sidebar: bool,
    pub overlay_open: bool,
    pub item_view: ItemView,
    pub column_selected: Option<usize>,
    pub info_visible: bool,
    pub banner_visible: bool,
    pub status_clicks: u32,
    pub header_variant: usize,
    pub header_hover: Option<WindowControl>,
    pub header_view: usize,
    pub assistant: Assistant,
    pub icon_active: bool,
    pub swatch: usize,
    pub appearance: usize,
    pub variant: usize,
    pub flag: bool,
    pub spinner_pos: f64,
    pub scroll_value: f64,
    pub editable: EditableLabel,
    pub demo_scroll: ScrollView,
    pub switches: [bool; 3],
    pub demo_scrollbar: Scrollbar,
    pub pref_lang: usize,
    pub split_selected: usize,
    pub notification_open: bool,
}

impl Default for ExampleState {
    fn default() -> Self {
        let mut paned = Paned::new(Orientation::Horizontal);
        paned.set_position(0.4);
        let mut stack = Stack::with_count(3);
        stack.set_visible_index(0);
        let mut item_view = ItemView::new(vec![
            Item::folder("Projekty"),
            Item::new("Raport").detail("PDF"),
            Item::new("Notatki").detail("TXT"),
            Item::new("Budżet").detail("XLSX"),
        ]);
        item_view.set_mode(ViewMode::List);
        item_view.set_selected(Some(1));
        let mut note = TextView::new("Napisz notatkę…");
        note.insert_str("Notatka\nDruga linia");
        let today = today_civil();
        let mut demo_scrollbar = Scrollbar::new(Orientation::Vertical);
        demo_scrollbar.set_adjustment(Adjustment::new(0.0, 100.0, 20.0));
        Self {
            switch_on: true,
            checked: false,
            toggle_on: true,
            slider: 0.45,
            level: 0.65,
            radio: 0,
            view: 1,
            tab: 0,
            drop_selected: 0,
            drop_open: false,
            group: [true, false, false],
            expanded: true,
            spin: 5.0,
            step: 3,
            media_playing: true,
            media_pos: 0.25,
            color: 0,
            calendar_year: today.year,
            calendar_month: today.month,
            calendar_day: today.day,
            pager: Pager::new(5),
            clicks: 0,
            last: String::new(),
            entry: Entry::new("Wpisz tekst…").clearable(true),
            password: PasswordEntry::new("Hasło"),
            search: SearchEntry::new("Szukaj…"),
            focus: Focus::None,
            dragging: false,
            split_open: false,
            split_clicks: 0,
            search_bar: true,
            bar_entry: SearchEntry::new("Szukaj w dokumentacji…"),
            note,
            emoji: 3,
            nav_selected: Some(1),
            rail_selected: 1,
            path: PathBar::new(["Dom", "Dokumenty", "Projekty"]),
            menu_selected: None,
            menu_bar: PopoverMenuBar::new(["Plik", "Edycja", "Widok"]),
            flow_selected: Some(2),
            paned,
            stack,
            stack_page: 0,
            nav_view: NavigationView::new(),
            split_sidebar: true,
            overlay_open: false,
            item_view,
            column_selected: Some(1),
            info_visible: true,
            banner_visible: true,
            status_clicks: 0,
            header_variant: 0,
            header_hover: None,
            header_view: 0,
            assistant: Assistant::new(["Powitanie", "Szczegóły", "Gotowe"]),
            icon_active: false,
            swatch: 4,
            appearance: 1,
            variant: 0,
            flag: false,
            spinner_pos: 0.25,
            scroll_value: 0.0,
            editable: EditableLabel::new("Kliknij, aby edytować"),
            demo_scroll: ScrollView::new(),
            switches: [true, false, false],
            demo_scrollbar,
            pref_lang: 0,
            split_selected: 0,
            notification_open: true,
        }
    }
}

impl ExampleState {
    /// Reset stanu po wybraniu innego widgetu (żeby przykłady startowały czysto).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Krótki opis ostatniej akcji — rysowany pod podglądem.
    pub fn status(&self) -> String {
        self.last.clone()
    }
}

// ── Rysowanie ───────────────────────────────────────────────────────────────

/// Rysuje interaktywny przykład. Zwraca `false` dla [`Kind::Static`].
pub fn paint(name: &str, ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) -> bool {
    let kind = kind(name);
    if kind == Kind::Static {
        return false;
    }
    let theme = *ctx.theme;
    match kind {
        Kind::Button => paint_buttons(ctx, rect, st),
        Kind::ButtonsExtra => paint_buttons_extra(ctx, rect, st),
        Kind::SplitButton => paint_split_button(ctx, rect, st),
        Kind::MenuButton => paint_menu_button(ctx, rect, st),
        Kind::Entry => {
            st.entry
                .paint(ctx, field_rect(rect, st.entry.height(&theme)));
        }
        Kind::Password => {
            st.password
                .paint(ctx, field_rect(rect, st.password.height(&theme)));
            if !st.password.text().is_empty() {
                hint(ctx, rect, "Kliknij pole i pisz — tekst jest maskowany");
            }
        }
        Kind::Search => {
            st.search
                .paint(ctx, field_rect(rect, st.search.height(&theme)));
        }
        Kind::SearchBar => paint_search_bar(ctx, rect, st),
        Kind::TextView => {
            let area = inner(rect);
            st.note.paint(ctx, area);
            hint(
                ctx,
                rect,
                if st.focus == Focus::Note {
                    "Pisanie działa — Enter dodaje linię"
                } else {
                    "Kliknij pole i pisz — Enter dodaje linię"
                },
            );
        }
        Kind::Slider => paint_slider(ctx, rect, st.slider),
        Kind::Switch => paint_switch(ctx, rect, st),
        Kind::Check => paint_check(ctx, rect, st.checked),
        Kind::Radio => paint_radio(ctx, rect, st.radio),
        Kind::DropDown => paint_dropdown(ctx, rect, st),
        Kind::ToggleGroup => paint_toggle_group(ctx, rect, st),
        Kind::Calendar => paint_calendar(ctx, rect, st),
        Kind::ColorChooser => paint_color_chooser(ctx, rect, st),
        Kind::Emoji => paint_emoji(ctx, rect, st),
        Kind::Spin => paint_spin(ctx, rect, st.spin),
        Kind::Stepper => paint_stepper(ctx, rect, st.step),
        Kind::ViewSwitcher => paint_view_switcher(ctx, rect, st),
        Kind::NavList => paint_nav_list(ctx, rect, st),
        Kind::NavRail => paint_nav_rail(ctx, rect, st),
        Kind::TabBar => paint_tab_bar(ctx, rect, st),
        Kind::PathBar => paint_path_bar(ctx, rect, st),
        Kind::Pager => paint_pager(ctx, rect, st),
        Kind::NavigationView => paint_navigation_view(ctx, rect, st),
        Kind::NavigationSplit => paint_navigation_split(ctx, rect, st),
        Kind::OverlaySplit => paint_overlay_split(ctx, rect, st),
        Kind::Menu => paint_menu(ctx, rect, st),
        Kind::PopoverMenuBar => paint_popover_menu_bar(ctx, rect, st),
        Kind::Expander => paint_expander(ctx, rect, st.expanded),
        Kind::FlowBox => paint_flow_box(ctx, rect, st),
        Kind::Paned => paint_paned(ctx, rect, st),
        Kind::Stack => paint_stack(ctx, rect, st),
        Kind::ItemView => paint_item_view(ctx, rect, st),
        Kind::ColumnView => paint_column_view(ctx, rect, st),
        Kind::Media => paint_media(ctx, rect, st),
        Kind::Progress => paint_progress(ctx, rect, st.level),
        Kind::InfoBar => paint_info_bar(ctx, rect, st),
        Kind::Banner => paint_banner(ctx, rect, st),
        Kind::StatusPage => paint_status_page(ctx, rect, st),
        Kind::HeaderBar => paint_header_bar(ctx, rect, st),
        Kind::Assistant => paint_assistant(ctx, rect, st),
        Kind::IconButton => paint_icon_button(ctx, rect, st),
        Kind::ColorSwatches => paint_color_swatches(ctx, rect, st),
        Kind::AppearanceTile => paint_appearance_tile(ctx, rect, st),
        Kind::Label => paint_label(ctx, rect, st),
        Kind::Separator => paint_separator(ctx, rect, st),
        Kind::Image => paint_image(ctx, rect, st),
        Kind::Avatar => paint_avatar(ctx, rect, st),
        Kind::Badge => paint_badge(ctx, rect, st),
        Kind::Spinner => paint_spinner(ctx, rect, st),
        Kind::ShortcutLabel => paint_shortcut_label(ctx, rect, st),
        Kind::Tooltip => paint_tooltip(ctx, rect, st),
        Kind::Icons => paint_icons(ctx, rect, st),
        Kind::SurfaceGlass => paint_surface_glass(ctx, rect, st),
        Kind::Hero => paint_hero_example(ctx, rect, st),
        Kind::IconTile => paint_icon_tile_demo(ctx, rect, st),
        Kind::PageHeader => paint_page_header_demo(ctx, rect, st),
        Kind::Toolbar => paint_toolbar_demo(ctx, rect, st),
        Kind::SoftGlow => paint_soft_glow_demo(ctx, rect, st),
        Kind::SectionHeading => paint_section_heading_demo(ctx, rect, st),
        Kind::CodeBlock => paint_code_block_demo(ctx, rect, st),
        Kind::EditableLabel => paint_editable_label_demo(ctx, rect, st),
        Kind::TabView => paint_tab_view_demo(ctx, rect, st),
        Kind::Sidebar => paint_sidebar_demo(ctx, rect, st),
        Kind::Card => paint_card_demo(ctx, rect, st),
        Kind::PreferencesGroup => paint_preferences_group_demo(ctx, rect, st),
        Kind::PreferencesPage => paint_preferences_page_demo(ctx, rect, st),
        Kind::ActionRow => paint_action_row_demo(ctx, rect, st),
        Kind::RowList => paint_row_demo(ctx, rect, st),
        Kind::GridLayout => paint_grid_layout_demo(ctx, rect, st),
        Kind::FrameLayout => paint_frame_layout_demo(ctx, rect, st),
        Kind::WrapLayout => paint_wrap_layout_demo(ctx, rect, st),
        Kind::ToolbarViewLayout => paint_toolbar_view_demo(ctx, rect, st),
        Kind::ScrollViewDemo => paint_scroll_view_demo(ctx, rect, st),
        Kind::ScrollbarDemo => paint_scrollbar_demo(ctx, rect, st),
        Kind::Picture => paint_picture_demo(ctx, rect, st),
        Kind::ToastDemo => paint_toast_demo(ctx, rect, st),
        Kind::StatusbarDemo => paint_statusbar_demo(ctx, rect, st),
        Kind::NotificationDemo => paint_notification_demo(ctx, rect, st),
        Kind::PopoverDemo => paint_popover_demo(ctx, rect, st),
        Kind::WindowTitleDemo => paint_window_title_demo(ctx, rect, st),
        Kind::DialogDemo => paint_dialog_demo(ctx, rect, st),
        Kind::AlertDemo => paint_alert_demo(ctx, rect, st),
        Kind::AboutDemo => paint_about_demo(ctx, rect, st),
        Kind::ShortcutsDemo => paint_shortcuts_demo(ctx, rect, st),
        Kind::PreferencesDemo => paint_preferences_demo(ctx, rect, st),
        Kind::BottomSheetDemo => paint_bottom_sheet_demo(ctx, rect, st),
        Kind::Static => return false,
    }
    true
}

fn paint_buttons(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let h = theme.metrics.button.height;
    let buttons = [
        ("Default", ButtonVariant::Default),
        ("Suggested", ButtonVariant::Suggested),
        ("Danger", ButtonVariant::Destructive),
    ];
    let gap = 10.0;
    let widths: Vec<f64> = buttons
        .iter()
        .map(|(label, _)| Button::new(*label).width(ctx.text, &theme))
        .collect();
    let total: f64 = widths.iter().sum::<f64>() + gap * (buttons.len() as f64 - 1.0);
    let mut x = rect.center().x - total / 2.0;
    let y = rect.center().y - h / 2.0 - 16.0;
    for ((label, variant), width) in buttons.iter().zip(widths) {
        let r = Rect::from_xywh(x, y, width, h);
        Button::new(*label).variant(*variant).paint(ctx, r);
        x += width + gap;
    }
    let disabled = Rect::from_xywh(rect.center().x - 70.0, y + h + 14.0, 140.0, h);
    Button::new("Wyłączony").enabled(false).paint(ctx, disabled);
    hint(
        ctx,
        rect,
        &if st.last.is_empty() {
            "Kliknij przycisk — wynik pojawi się tutaj".to_owned()
        } else {
            format!("{} (kliknięć: {})", st.last, st.clicks)
        },
    );
}

fn paint_buttons_extra(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let h = 32.0;
    let y = rect.center().y - h / 2.0;
    let x = rect.center().x - 210.0;
    ToggleButton::new("Pogrubienie")
        .active(st.toggle_on)
        .paint(ctx, Rect::from_xywh(x, y, 120.0, h));
    LinkButton::new("Dokumentacja").paint(ctx, Rect::from_xywh(x + 132.0, y, 130.0, h));
    let palette = ColorChooser::default_palette();
    ColorButton::new(palette[st.color]).paint(ctx, Rect::from_xywh(x + 280.0, y + 2.0, 30.0, 28.0));
    hint(ctx, rect, "Przełącz „Pogrubienie”, kliknij kolor albo link");
}

fn paint_split_button(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let split = libluna_widgets::SplitButton::new("Eksportuj");
    let h = split.height(&theme);
    let r = Rect::from_xywh(rect.center().x - 150.0, rect.y() + 36.0, 300.0, h);
    split.paint(ctx, r);
    if st.split_open {
        let menu = demo_menu();
        let panel = menu.place(
            Rect::from_xywh(r.right() - 80.0, r.bottom() + 4.0, 80.0, h),
            200.0,
            rect,
            &theme,
        );
        menu.paint(ctx, panel);
    }
    let hint_text = if st.split_clicks == 0 {
        "Kliknij główną część lub strzałkę".to_owned()
    } else {
        format!(
            "Akcja główna: {} · strzałka: {}",
            st.split_clicks,
            if st.split_open {
                "otwarta"
            } else {
                "zamknięta"
            }
        )
    };
    hint(ctx, rect, &hint_text);
}

fn paint_menu_button(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let h = theme.metrics.button.height;
    let x = rect.center().x - 70.0;
    let y = rect.y() + 30.0;
    let mut button = MenuButton::new("Opcje");
    button.set_open(st.drop_open);
    button.paint(ctx, Rect::from_xywh(x, y, 140.0, h));
    if st.drop_open {
        let menu = demo_menu();
        let panel = menu.place(
            Rect::from_xywh(x, y + h + 4.0, 140.0, h),
            160.0,
            rect,
            &theme,
        );
        menu.paint(ctx, panel);
    }
    hint(
        ctx,
        rect,
        if st.drop_open {
            "Menu otwarte — kliknij przycisk, aby zamknąć"
        } else {
            "Kliknij „Opcje”, aby rozwinąć menu"
        },
    );
}

fn paint_search_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let bar = SearchBar::with_mode(st.search_bar);
    let h = bar.height(&theme);
    let area = Rect::from_xywh(
        rect.x() + 12.0,
        rect.y() + 24.0,
        (rect.width() - 24.0).max(0.0),
        h,
    );
    bar.paint(ctx, area);
    let entry = bar.entry_rect(area, &theme);
    if entry.height() > 0.0 {
        st.bar_entry.paint(ctx, entry);
    }
    let (toggle, label) = search_bar_toggle(rect, ctx.text, &theme, st.search_bar);
    Button::new(label).paint(ctx, toggle);
    hint(
        ctx,
        rect,
        if st.search_bar {
            "Pisz w polu — „Ukryj pasek” schowa wyszukiwanie"
        } else {
            "Tryb zwykły — kliknij „Pokaż pasek”"
        },
    );
}

fn search_bar_toggle(
    rect: Rect,
    text: &dyn TextLayout,
    theme: &Theme,
    mode: bool,
) -> (Rect, &'static str) {
    let label = if mode { "Ukryj pasek" } else { "Pokaż pasek" };
    let w = Button::new(label).width(text, theme);
    let h = theme.metrics.button.height;
    (
        Rect::from_xywh(rect.center().x - w / 2.0, rect.bottom() - 72.0, w, h),
        label,
    )
}

fn paint_slider(ctx: &mut PaintCtx, rect: Rect, value: f64) {
    let theme = *ctx.theme;
    let track = Rect::from_xywh(
        rect.x() + 40.0,
        rect.center().y - theme.metrics.slider.track_height / 2.0,
        (rect.width() - 80.0).max(40.0),
        theme.metrics.slider.track_height,
    );
    Slider::new(value).paint(ctx, track);
    hint(ctx, rect, &format!("Wartość: {:.0}%", value * 100.0));
}

fn switch_demo_rows(rect: Rect) -> [Rect; 3] {
    let w = (rect.width() - 80.0).clamp(220.0, 360.0);
    let h = 38.0;
    let x = rect.center().x - w / 2.0;
    let y = rect.center().y - 1.5 * h - 12.0;
    std::array::from_fn(|index| Rect::from_xywh(x, y + index as f64 * h, w, h))
}

fn paint_switch(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let labels = ["Motyw ciemny", "Powiadomienia", "Tryb samolotowy"];
    let rows = switch_demo_rows(rect);
    for (index, row) in rows.iter().enumerate() {
        let (w, h) = Switch::new(st.switches[index]).size(&theme);
        ctx.label_left(
            row.x() + 6.0,
            row.center().y,
            labels[index],
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.text,
        );
        let sw = Rect::from_xywh(row.right() - w - 6.0, row.center().y - h / 2.0, w, h);
        Switch::new(st.switches[index]).paint(ctx, sw);
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij dowolny przełącznik, aby zmienić opcję"),
    );
}

fn paint_check(ctx: &mut PaintCtx, rect: Rect, checked: bool) {
    let mut check = CheckButton::new("Pokaż ukryte pliki");
    check.set_checked(checked);
    let r = Rect::from_xywh(rect.center().x - 150.0, rect.center().y - 18.0, 300.0, 36.0);
    check.paint(ctx, r);
    hint(
        ctx,
        rect,
        if checked {
            "Zaznaczone — kliknij, aby odznaczyć"
        } else {
            "Odznaczone — kliknij, aby zaznaczyć"
        },
    );
}

fn paint_radio(ctx: &mut PaintCtx, rect: Rect, selected: usize) {
    let theme = *ctx.theme;
    let mut radio = RadioGroup::new(["Luna", "Selene", "libLuna"]);
    radio.set_selected(selected);
    let row_h = theme.metrics.radio.row_h;
    let r = Rect::from_xywh(
        rect.center().x - 150.0,
        rect.center().y - row_h * 3.0 / 2.0,
        260.0,
        row_h * 3.0,
    );
    radio.paint(ctx, r);
    hint(
        ctx,
        rect,
        &format!(
            "Wybrano: {}",
            ["Luna", "Selene", "libLuna"][selected.min(2)]
        ),
    );
}

fn paint_dropdown(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let options = ["Luna", "Selene", "libLuna", "PaganOS"];
    let mut drop = DropDown::new(options);
    drop.set_selected(st.drop_selected);
    let h = drop.height(&theme);
    let w = drop.width(ctx.text, &theme).max(200.0);
    let x = rect.center().x - w / 2.0;
    let y = rect.y() + 32.0;
    drop.paint(ctx, Rect::from_xywh(x, y, w, h));
    if st.drop_open {
        let menu = drop.menu();
        let panel = menu.place(Rect::from_xywh(x, y + h + 4.0, w, h), w, rect, &theme);
        menu.paint(ctx, panel);
    }
    hint(
        ctx,
        rect,
        &format!(
            "Wybrano: {} · kliknij, aby rozwinąć",
            options[st.drop_selected]
        ),
    );
}

fn paint_toggle_group(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let mut group = ToggleGroup::new(["Pogrubienie", "Kursywa", "Podkreślenie"]);
    for (i, on) in st.group.iter().enumerate() {
        group.set_active(i, *on);
    }
    let r = Rect::from_xywh(rect.center().x - 200.0, rect.center().y - 16.0, 400.0, 32.0);
    group.paint(ctx, r);
    hint(
        ctx,
        rect,
        "Kliknij segmenty — mogą być aktywne jednocześnie",
    );
}

fn calendar_rect(rect: Rect) -> Rect {
    let w = 320.0_f64.min((rect.width() - 40.0).max(180.0));
    let h = (rect.height() - 60.0).clamp(180.0, 300.0);
    Rect::from_xywh(rect.center().x - w / 2.0, rect.y() + 24.0, w, h)
}

fn calendar_arrows(rect: Rect, theme: &Theme) -> (Rect, Rect) {
    let r = calendar_rect(rect);
    let title_h = Calendar::new(2000, 1).title_height(theme);
    let prev = Rect::from_xywh(r.right() - 70.0, r.y(), 28.0, title_h);
    let next = Rect::from_xywh(r.right() - 38.0, r.y(), 28.0, title_h);
    (prev, next)
}

fn paint_calendar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut cal = Calendar::new(st.calendar_year, st.calendar_month);
    cal.set_selected(st.calendar_day);
    let today = today_civil();
    if today.year == st.calendar_year && today.month == st.calendar_month {
        cal.set_today(Some(today.day));
    }
    let r = calendar_rect(rect);
    let title = format!("{} {}", month_name(st.calendar_month), st.calendar_year);
    cal.paint(ctx, r, &title, &weekdays());
    let (prev, next) = calendar_arrows(rect, &theme);
    IconButton::new(IconName::ChevronLeft).paint(ctx, prev);
    IconButton::new(IconName::ChevronRight).paint(ctx, next);
    let default_hint = format!(
        "Dzisiaj: {} · wybrano {:04}-{:02}-{:02} · kliknij dzień lub ‹ ›",
        today.to_iso(),
        st.calendar_year,
        st.calendar_month,
        st.calendar_day
    );
    hint(ctx, rect, status_hint(st, &default_hint));
}

fn paint_color_chooser(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let palette = ColorChooser::default_palette();
    let mut chooser = ColorChooser::new(palette);
    chooser.set_columns(4);
    chooser.set_selected(st.color);
    let w = 220.0;
    let h = chooser.height(w, &theme);
    let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
    chooser.paint(ctx, r);
    hint(ctx, rect, &format!("Wybrany kolor: {}", st.color + 1));
}

fn paint_emoji(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut emoji = EmojiChooser::new(EmojiChooser::default_palette());
    emoji.set_columns(9);
    emoji.set_selected(st.emoji);
    let w = (rect.width() - 24.0).min(320.0);
    let h = emoji.height(w, &theme);
    emoji.paint(
        ctx,
        Rect::from_xywh(rect.x() + 12.0, rect.center().y - h / 2.0, w, h),
    );
    let selected = emoji.selected_emoji().unwrap_or("");
    hint(ctx, rect, &format!("Wybrany symbol: {selected}"));
}

fn paint_spin(ctx: &mut PaintCtx, rect: Rect, value: f64) {
    let theme = *ctx.theme;
    let mut spin = SpinButton::new(value, 0.0, 10.0).step(1.0).digits(0);
    spin.set_value(value);
    let h = spin.height(&theme);
    let w = 140.0;
    let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
    spin.paint(ctx, r);
    hint(ctx, rect, &format!("Wartość: {value:.0} (0–10)"));
}

fn paint_stepper(ctx: &mut PaintCtx, rect: Rect, value: i64) {
    let theme = *ctx.theme;
    let mut stepper = Stepper::new(value, 1, 10);
    stepper.set_value(value);
    let h = stepper.height(&theme);
    let w = stepper.width(&theme);
    let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
    stepper.paint(ctx, r);
    hint(ctx, rect, &format!("Wartość: {value} (1–10)"));
}

fn paint_view_switcher(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let mut switcher = ViewSwitcher::new(["Lista", "Siatka", "Karuzela"]);
    switcher.set_selected(st.view);
    let r = centered_rect(rect, 300.0, 32.0, 0.42);
    switcher.paint(ctx, r);
    hint(
        ctx,
        rect,
        &format!(
            "Wybrany widok: {}",
            ["Lista", "Siatka", "Karuzela"][st.view]
        ),
    );
}

fn nav_list_layout(rect: Rect) -> (Rect, Rect) {
    let area = inner(rect);
    let nav_w = (area.width() * 0.36).clamp(150.0, 220.0).min(area.width());
    let nav = Rect::from_xywh(area.x(), area.y(), nav_w, area.height());
    let gap = 12.0;
    let detail = Rect::from_xywh(
        nav.right() + gap,
        area.y(),
        (area.right() - nav.right() - gap).max(0.0),
        area.height(),
    );
    (nav, detail)
}

fn nav_rail_layout(rect: Rect, theme: &Theme) -> (Rect, Rect) {
    let area = inner(rect);
    let rail = NavigationRail::new(NAV_RAIL_ITEMS);
    let w = rail.width(theme);
    let rail_rect = Rect::from_xywh(area.x(), area.y(), w, area.height());
    let gap = 12.0;
    let content = Rect::from_xywh(
        rail_rect.right() + gap,
        area.y(),
        (area.right() - rail_rect.right() - gap).max(0.0),
        area.height(),
    );
    (rail_rect, content)
}

const NAV_RAIL_ITEMS: [&str; 4] = ["Poczta", "Kalendarz", "Pliki", "Ustawienia"];

fn paint_nav_detail(ctx: &mut PaintCtx, area: Rect, title: &str, lines: &[&str]) {
    if area.width() < 2.0 || area.height() < 2.0 {
        return;
    }
    let theme = *ctx.theme;
    paint_glass_card(ctx, area, theme.radius.medium);
    ctx.label_left(
        area.x() + 14.0,
        area.y() + 22.0,
        title,
        theme.typography.body.size,
        weight::BOLD,
        theme.colors.text,
    );
    for (index, line) in lines.iter().enumerate() {
        let y = area.y() + 46.0 + index as f64 * 30.0;
        if y + 24.0 > area.bottom() - 8.0 {
            break;
        }
        let row = Rect::from_xywh(area.x() + 10.0, y, (area.width() - 20.0).max(0.0), 24.0);
        ctx.scene.fill_rounded_rect(
            row,
            theme.radius.small,
            if index % 2 == 0 {
                theme.colors.shade.scale_alpha(0.55)
            } else {
                theme.colors.card_bg
            },
        );
        ctx.label_left(
            row.x() + 10.0,
            row.center().y,
            line,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
    }
}

fn paint_nav_list(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let (nav_rect, detail_rect) = nav_list_layout(rect);
    let mut nav = demo_nav();
    nav.set_selected(st.nav_selected);
    nav.paint(ctx, nav_rect);
    let (title, lines) = nav_page_for_entry(st.nav_selected);
    paint_nav_detail(ctx, detail_rect, title, lines);
    let selected = nav.selected_label().unwrap_or("—");
    hint(ctx, rect, &format!("Wybrano: {selected} · dane po prawej"));
}

fn paint_nav_rail(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let (rail_rect, content) = nav_rail_layout(rect, &theme);
    let mut rail = NavigationRail::new(NAV_RAIL_ITEMS);
    rail.set_selected(st.rail_selected);
    rail.paint(ctx, rail_rect);
    let (title, lines) = nav_page_for_rail(st.rail_selected);
    paint_nav_detail(ctx, content, title, lines);
    hint(
        ctx,
        rect,
        &format!("Wybrano: {}", rail.selected_label().unwrap_or("—")),
    );
}

fn paint_tab_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let mut tabs = TabBar::new(["Ogólne", "Wygląd", "Zaawansowane"]);
    tabs.set_selected(st.tab);
    let r = Rect::from_xywh(
        rect.x() + 20.0,
        rect.y() + 40.0,
        (rect.width() - 40.0).max(0.0),
        36.0,
    );
    tabs.paint(ctx, r);
    hint(
        ctx,
        rect,
        &format!(
            "Aktywna zakładka: {}",
            ["Ogólne", "Wygląd", "Zaawansowane"][st.tab]
        ),
    );
}

fn paint_path_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let h = st.path.height(&theme);
    let r = Rect::from_xywh(
        rect.x() + 12.0,
        rect.y() + 40.0,
        (rect.width() - 24.0).max(0.0),
        h,
    );
    st.path.paint(ctx, r);
    hint(ctx, rect, "Kliknij okruszek, aby skrócić ścieżkę");
}

fn paint_pager(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let strip = Rect::from_xywh(rect.center().x - 120.0, rect.center().y - 8.0, 240.0, 16.0);
    st.pager.paint(ctx, strip);
    hint(
        ctx,
        rect,
        &format!("Strona {} z {}", st.pager.active() + 1, st.pager.count()),
    );
}

fn paint_navigation_view(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    st.nav_view.paint(ctx, area);
    let bar = st.nav_view.bar_rect(area, &theme);
    let content = st.nav_view.content_rect(area, &theme);
    let level = st.nav_view.depth().min(2);
    let titles = NAV_VIEW_TITLES;
    let title_x = if st.nav_view.can_pop() {
        bar.x() + 46.0
    } else {
        bar.x() + 14.0
    };
    ctx.label_left(
        title_x,
        bar.center().y,
        titles[level],
        theme.typography.body.size,
        weight::BOLD,
        theme.colors.text,
    );
    match level {
        0 => paint_nav_detail(
            ctx,
            content.deflate(Insets::splat(8.0)),
            "Skrzynki",
            &["Odebrane · 12", "Wysłane · 4", "Szkice · 2", "Kosz · 0"],
        ),
        1 => paint_nav_detail(
            ctx,
            content.deflate(Insets::splat(8.0)),
            "Odebrane",
            &[
                "Anna Nowak — Spotkanie o 14:00",
                "Luna Team — Nowa wersja",
                "PaganOS — Podsumowanie",
            ],
        ),
        _ => {
            paint_glass_card(
                ctx,
                content.deflate(Insets::splat(8.0)),
                theme.radius.medium,
            );
            let body = content.deflate(Insets::splat(20.0));
            ctx.label_left(
                body.x(),
                body.y() + 16.0,
                "Anna Nowak",
                theme.typography.body.size,
                weight::BOLD,
                theme.colors.text,
            );
            ctx.label_left(
                body.x(),
                body.y() + 42.0,
                "Temat: Spotkanie zespołu",
                theme.typography.caption.size,
                weight::MEDIUM,
                theme.colors.accent,
            );
            ctx.label_left(
                body.x(),
                body.y() + 68.0,
                "Dzień dobry, potwierdzam termin o 14:00.",
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
            );
        }
    }
    hint(
        ctx,
        rect,
        if st.nav_view.can_pop() {
            "Kliknij treść, aby wejść głębiej; „‹” wraca"
        } else {
            "Kliknij treść, aby wejść głębiej"
        },
    );
}

fn paint_navigation_split(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut view = NavigationSplitView::new().sidebar_width(170.0);
    view.set_show_sidebar(st.split_sidebar);
    let area = inner(rect);
    if let Some(side) = view.sidebar_rect(area) {
        Sidebar::new().paint(ctx, side);
        let mut nav = demo_nav();
        nav.set_selected(split_nav_entry(st.split_selected));
        nav.paint(ctx, side.deflate(Insets::new(4.0, 6.0, 4.0, 6.0)));
    }
    let content = view.content_rect(area);
    ctx.scene.fill_rect(content, theme.colors.view_bg);
    if let Some(toggle) = split_toggle(content) {
        paint_toggle_button(ctx, toggle, st.split_sidebar);
    }
    let (title, lines) = nav_page_for_entry(split_nav_entry(st.split_selected));
    let body = Rect::from_xywh(
        content.x() + 10.0,
        content.y() + 44.0,
        (content.width() - 20.0).max(0.0),
        (content.height() - 52.0).max(0.0),
    );
    paint_nav_detail(ctx, body, title, lines);
    hint(
        ctx,
        rect,
        "Kliknij menu, aby schować panel; kliknij pozycję w panelu",
    );
}

fn paint_overlay_split(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut view = OverlaySplitView::new().sidebar_width(170.0);
    view.set_open(st.overlay_open);
    let area = inner(rect);
    ctx.scene.fill_rect(area, theme.colors.view_bg);
    let (title, lines) = nav_page_for_entry(split_nav_entry(st.split_selected));
    let body = Rect::from_xywh(
        area.x() + 10.0,
        area.y() + 44.0,
        (area.width() - 20.0).max(0.0),
        (area.height() - 52.0).max(0.0),
    );
    paint_nav_detail(ctx, body, title, lines);
    if st.overlay_open {
        view.paint_scrim(ctx, area);
        let side = view.sidebar_rect(area);
        Sidebar::new().paint(ctx, side);
        let mut nav = demo_nav();
        nav.set_selected(split_nav_entry(st.split_selected));
        nav.paint(ctx, side.deflate(Insets::new(4.0, 6.0, 4.0, 6.0)));
    }
    if let Some(toggle) = split_toggle(area) {
        paint_toggle_button(ctx, toggle, st.overlay_open);
    }
    hint(
        ctx,
        rect,
        if st.overlay_open {
            "Kliknij tło, aby zamknąć nakładany panel"
        } else {
            "Kliknij przycisk menu, aby otworzyć nakładany panel"
        },
    );
}

fn paint_menu(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let menu = demo_menu();
    let w = (rect.width() - 24.0).min(230.0);
    let h = menu.height(&theme);
    let panel = Rect::from_xywh(rect.x() + 12.0, rect.center().y - h / 2.0, w, h);
    menu.paint(ctx, panel);
    let selected = st
        .menu_selected
        .and_then(|i| menu.entries().get(i))
        .and_then(|entry| match entry {
            MenuEntry::Action { label, .. } => Some(label.clone()),
            _ => None,
        });
    hint(
        ctx,
        rect,
        &match selected {
            Some(label) => format!("Wybrano: {label}"),
            None => "Kliknij pozycję menu".to_owned(),
        },
    );
}

fn paint_popover_menu_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let h = theme.metrics.button.height;
    let bar = Rect::from_xywh(
        rect.x() + 12.0,
        rect.y() + 24.0,
        (rect.width() - 24.0).max(0.0),
        h,
    );
    st.menu_bar.paint(ctx, bar);
    if let Some(i) = st.menu_bar.open_index() {
        let buttons = st.menu_bar.buttons(bar, ctx.text, &theme);
        if let Some(anchor) = buttons.get(i).copied() {
            let menu = demo_menu();
            let panel = menu.place(anchor, 200.0, rect, &theme);
            menu.paint(ctx, panel);
        }
    }
    hint(
        ctx,
        rect,
        &match st.menu_bar.open_index() {
            Some(i) => format!("Otwarte menu: {}", ["Plik", "Edycja", "Widok"][i]),
            None => "Kliknij Plik / Edycję / Widok".to_owned(),
        },
    );
}

fn paint_expander(ctx: &mut PaintCtx, rect: Rect, expanded: bool) {
    let expander = Expander::new("Ustawienia zaawansowane").expanded(expanded);
    let r = Rect::from_xywh(rect.x() + 20.0, rect.y() + 24.0, rect.width() - 40.0, 160.0);
    expander.paint(ctx, r);
    if expanded {
        let content = expander.content_rect(r, ctx.theme);
        ctx.label_left(
            content.x() + 8.0,
            content.y() + 16.0,
            "Ukryta treść rozwinięta kliknięciem nagłówka.",
            ctx.theme.typography.caption.size,
            weight::NORMAL,
            ctx.theme.colors.dim_text,
        );
    }
    hint(ctx, rect, "Kliknij nagłówek, aby zwinąć lub rozwinąć");
}

fn flow_box_area(rect: Rect) -> Rect {
    inner(rect)
}

fn paint_flow_box(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut flow = FlowBox::new(44.0);
    flow.set_count(10);
    flow.set_selected(st.flow_selected);
    let area = flow_box_area(rect);
    flow.paint(ctx, area);
    for (i, cell) in flow.cells(area).iter().enumerate() {
        let bg = if st.flow_selected == Some(i) {
            theme.colors.accent.scale_alpha(0.22)
        } else {
            theme.colors.shade
        };
        ctx.scene.fill_rounded_rect(*cell, theme.radius.small, bg);
        ctx.label_center(
            cell.center().x,
            cell.center().y,
            &(i + 1).to_string(),
            theme.typography.caption.size,
            weight::MEDIUM,
            theme.colors.text,
        );
    }
    hint(
        ctx,
        rect,
        &format!(
            "Wybrany element: {}",
            st.flow_selected.map(|i| i + 1).unwrap_or(0)
        ),
    );
}

fn paint_paned(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let (a, b) = st.paned.panes(area, &theme);
    ctx.scene.fill_rect(a, theme.colors.shade);
    ctx.scene.fill_rect(b, theme.colors.card_bg);
    st.paned.paint(ctx, area);
    ctx.label_center(
        a.center().x,
        a.center().y,
        "Panel A",
        theme.typography.body.size,
        weight::NORMAL,
        theme.colors.text,
    );
    ctx.label_center(
        b.center().x,
        b.center().y,
        "Panel B",
        theme.typography.body.size,
        weight::NORMAL,
        theme.colors.text,
    );
    hint(ctx, rect, "Przeciągnij separator, aby zmienić podział");
}

fn paint_stack(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let (outgoing, incoming) = st.stack.frames(area);
    ctx.scene.fill_rounded_rect(
        outgoing.rect,
        theme.radius.small,
        theme.colors.shade.scale_alpha(outgoing.alpha as f32),
    );
    ctx.scene.fill_rounded_rect(
        incoming.rect,
        theme.radius.small,
        theme
            .colors
            .accent
            .scale_alpha(0.18 * incoming.alpha as f32),
    );
    ctx.label_center(
        incoming.rect.center().x,
        incoming.rect.center().y,
        &format!("Strona {}", st.stack_page + 1),
        theme.typography.heading.size,
        weight::MEDIUM,
        theme.colors.text,
    );
    hint(ctx, rect, "Kliknij, aby przejść do kolejnej strony");
}

fn paint_item_view(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    st.item_view.paint(ctx, inner(rect));
    hint(
        ctx,
        rect,
        if st.item_view.selected_indices().is_empty() {
            "Kliknij element, aby go zaznaczyć"
        } else {
            "Kliknij element, aby przełączyć zaznaczenie"
        },
    );
}

fn paint_column_view(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let table = demo_table();
    let area = inner(rect);
    table.paint(ctx, area);
    for (i, name) in ["Projekty", "Raport.pdf", "Notatki.txt", "Budżet.xlsx"]
        .iter()
        .enumerate()
    {
        let cell = table.cell_rect(area, &theme, i, 0);
        ctx.label_left(
            cell.x() + theme.spacing.md,
            cell.center().y,
            name,
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.text,
        );
        let value = table.cell_rect(area, &theme, i, 1);
        ctx.label_left(
            value.x() + theme.spacing.md,
            value.center().y,
            ["12 MB", "340 KB", "2 KB", "18 KB"][i],
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    hint(
        ctx,
        rect,
        &match st.column_selected {
            Some(i) => format!("Wybrany wiersz: {}", i + 1),
            None => "Kliknij wiersz, aby go zaznaczyć".to_owned(),
        },
    );
}

fn paint_media(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let mut media = MediaControls::new("Noc nad jeziorem", "Luna Ensemble");
    media.set_playing(st.media_playing);
    media.set_position(st.media_pos);
    media.set_times("1:12", "4:48");
    let h = (media.height(ctx.theme) + 40.0).min(rect.height() - 40.0);
    let r = Rect::from_xywh(
        rect.x() + 20.0,
        rect.center().y - h / 2.0,
        rect.width() - 40.0,
        h,
    );
    media.paint(ctx, r);
    hint(
        ctx,
        rect,
        if st.media_playing {
            "Odtwarzanie — kliknij ⏸ lub pasek postępu"
        } else {
            "Pauza — kliknij ▶ lub pasek postępu"
        },
    );
}

fn paint_progress(ctx: &mut PaintCtx, rect: Rect, value: f64) {
    let w = (rect.width() - 80.0).clamp(120.0, 520.0);
    let x = rect.center().x - w / 2.0;
    let y = rect.center().y - 30.0;
    ProgressBar::new()
        .fraction(value)
        .text(format!("{:.0}%", value * 100.0))
        .paint(ctx, Rect::from_xywh(x, y, w, 10.0));
    LevelBar::new()
        .value(value)
        .segments(10)
        .paint(ctx, Rect::from_xywh(x, y + 44.0, w, 10.0));
    hint(ctx, rect, "Kliknij pasek, aby ustawić postęp");
}

fn paint_info_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    if st.info_visible {
        let bar = InfoBar::new("Mało miejsca na dysku")
            .kind(InfoBarKind::Warning)
            .action("Zarządzaj");
        let area = Rect::from_xywh(rect.x() + 12.0, rect.y() + 24.0, rect.width() - 24.0, 40.0);
        bar.paint(ctx, area);
        hint(ctx, rect, "Kliknij akcję lub ×, aby ukryć pasek");
    } else {
        centered_note(ctx, rect, "Pasek ukryty — kliknij, aby pokazać ponownie");
        hint(ctx, rect, "Kliknij gdziekolwiek, aby przywrócić InfoBar");
    }
}

fn paint_banner(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    if st.banner_visible {
        let banner = Banner::new("Nowa wersja libLuny")
            .kind(BannerKind::Info)
            .description("Wszystkie widgety są już dostępne.")
            .action("Zainstaluj");
        let area = Rect::from_xywh(rect.x() + 12.0, rect.y() + 14.0, rect.width() - 24.0, 56.0);
        banner.paint(ctx, area);
        hint(ctx, rect, "Kliknij „Zainstaluj”, aby zobaczyć akcję");
    } else {
        centered_note(ctx, rect, "Baner ukryty — kliknij, aby pokazać ponownie");
        hint(ctx, rect, "Kliknij gdziekolwiek, aby przywrócić Banner");
    }
}

fn paint_status_page(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let title = if st.status_clicks > 0 {
        "Wyczyszczono"
    } else {
        "Brak wyników"
    };
    let page = StatusPage::new(title)
        .icon(StatusIcon::Search)
        .description("Zmień frazę i spróbuj ponownie")
        .action("Wyczyść");
    let area = inner(rect);
    page.paint(ctx, area);
    hint(
        ctx,
        rect,
        &format!("Kliknięcia akcji: {}", st.status_clicks),
    );
}

fn paint_header_bar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let labels = HEADER_VARIANTS;
    let variant = st.header_variant.min(labels.len() - 1);
    let mut switcher = ViewSwitcher::new(labels);
    switcher.set_selected(variant);
    switcher.paint(ctx, header_switcher_rect(rect));

    let bar = header_variant_bar(variant);
    let bar_rect = header_demo_rect(rect, &theme);
    bar.paint(ctx, bar_rect, st.header_hover);

    if variant == 3 {
        let (burger, new, sw) = header_action_rects(bar_rect, &theme, ctx.text);
        MenuButton::burger().paint(ctx, burger);
        Button::new("Nowy").paint(ctx, new);
        let mut view = ViewSwitcher::new(["Lista", "Siatka"]);
        view.set_selected(st.header_view.min(1));
        view.paint(ctx, sw);
    }

    let hint_text = if st.last.is_empty() {
        format!("Wariant: {} · kliknij kontrolki okna", labels[variant])
    } else {
        st.last.clone()
    };
    hint(ctx, rect, &hint_text);
}

const HEADER_VARIANTS: [&str; 5] = [
    "Klasyczny",
    "Tytuł z lewej",
    "Lewe kontrolki",
    "Z akcjami",
    "Bez kontrolek",
];

fn header_switcher_rect(rect: Rect) -> Rect {
    let w = (rect.width() - 40.0).min(560.0);
    Rect::from_xywh(rect.center().x - w / 2.0, rect.y() + 40.0, w, 32.0)
}

fn header_demo_rect(rect: Rect, theme: &Theme) -> Rect {
    let h = theme.metrics.headerbar.height;
    Rect::from_xywh(rect.x() + 16.0, rect.y() + 96.0, rect.width() - 32.0, h)
}

fn header_variant_bar(variant: usize) -> HeaderBar {
    match variant {
        0 => HeaderBar::new()
            .title("Pliki")
            .controls(ControlsSide::Right),
        1 => HeaderBar::new()
            .title("Dokumentacja")
            .title_align(TitleAlign::Start)
            .controls(ControlsSide::Right),
        2 => HeaderBar::new()
            .title("Ustawienia")
            .controls(ControlsSide::Left),
        3 => HeaderBar::new().controls(ControlsSide::Right),
        _ => HeaderBar::new()
            .title("Pełny ekran")
            .controls(ControlsSide::None),
    }
}

fn header_action_rects(bar_rect: Rect, theme: &Theme, text: &dyn TextLayout) -> (Rect, Rect, Rect) {
    let content = header_variant_bar(3)
        .controls_layout(bar_rect, theme)
        .content;
    let h = theme.metrics.button.height;
    let cy = bar_rect.center().y;
    let burger = Rect::from_xywh(content.x() + 2.0, cy - h / 2.0, h, h);
    let new_w = Button::new("Nowy").width(text, theme);
    let new = Rect::from_xywh(burger.right() + 8.0, cy - h / 2.0, new_w, h);
    let sw_w = 190.0_f64.min((content.width() - 80.0).max(120.0));
    let sw = Rect::from_xywh(content.right() - sw_w - 4.0, cy - 14.0, sw_w, 28.0);
    (burger, new, sw)
}

fn window_control_label(control: WindowControl) -> &'static str {
    match control {
        WindowControl::Minimize => "Minimalizuj",
        WindowControl::Maximize => "Maksymalizuj",
        WindowControl::Close => "Zamknij",
    }
}

fn paint_assistant(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    st.assistant.paint(ctx, area, "Anuluj", "Dalej");
    let content = st.assistant.content_rect(area, &theme);
    ctx.label_center(
        content.center().x,
        content.center().y,
        &format!(
            "Krok {}/{}",
            st.assistant.current() + 1,
            st.assistant.count()
        ),
        theme.typography.heading.size,
        weight::MEDIUM,
        theme.colors.text,
    );
    hint(ctx, rect, "Kliknij „Dalej” lub „Anuluj” w stopce");
}

fn status_hint<'a>(st: &'a ExampleState, fallback: &'a str) -> &'a str {
    if st.last.is_empty() {
        fallback
    } else {
        &st.last
    }
}

fn demo_panel(ctx: &mut PaintCtx, rect: Rect, title: &str) -> Rect {
    let theme = *ctx.theme;
    let w = (rect.width() - 80.0)
        .clamp(220.0, 420.0)
        .min((rect.width() - 24.0).max(160.0));
    let h = (rect.height() - 80.0)
        .clamp(150.0, 236.0)
        .min((rect.height() - 24.0).max(120.0));
    let panel = Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - h / 2.0 - 6.0,
        w,
        h,
    );
    paint_frosted_panel(ctx, panel, theme.radius.large);
    ctx.label_left(
        panel.x() + theme.spacing.md,
        panel.y() + 22.0,
        title,
        theme.typography.body.size,
        weight::BOLD,
        theme.colors.text,
    );
    panel
}

fn demo_gradient() -> Arc<ImageData> {
    static IMAGE: OnceLock<Arc<ImageData>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            let (w, h) = (160u32, 100u32);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let r = (x * 255 / w.max(1)) as u8;
                    let g = (y * 255 / h.max(1)) as u8;
                    rgba.extend_from_slice(&[r, g, 200, 255]);
                }
            }
            Arc::new(ImageData::new(w, h, rgba))
        })
        .clone()
}

fn paint_label(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let modes = [
        ("Normalna etykieta", false, false, LabelAlign::Start),
        ("Pogrubiona etykieta", true, false, LabelAlign::Start),
        ("Wyciszona etykieta", false, true, LabelAlign::Start),
        ("Etykieta do prawej", false, false, LabelAlign::End),
        ("Etykieta wyśrodkowana", true, false, LabelAlign::Center),
    ];
    let (text, bold, dim, align) = modes[st.variant % modes.len()];
    let area = inner(rect);
    let r = Rect::from_xywh(area.x(), area.center().y - 28.0, area.width(), 24.0);
    Label::new(text)
        .bold(bold)
        .dim(dim)
        .align(align)
        .paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić styl etykiety"),
    );
}

fn paint_separator(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let area = inner(rect);
    if st.flag {
        let r = Rect::from_xywh(
            area.center().x - 1.0,
            area.y() + 20.0,
            2.0,
            area.height() - 60.0,
        );
        Separator::vertical().paint(ctx, r);
    } else {
        let r = Rect::from_xywh(area.x(), area.center().y - 20.0, area.width(), 2.0);
        Separator::horizontal().paint(ctx, r);
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przełączyć orientację separatora"),
    );
}

fn paint_image(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let icons = [
        ImageIcon::Folder,
        ImageIcon::File,
        ImageIcon::Search,
        ImageIcon::Close,
        ImageIcon::Burger,
    ];
    let icon = icons[st.variant % icons.len()];
    let side = 48.0;
    let r = Rect::from_xywh(
        rect.center().x - side / 2.0,
        rect.center().y - side / 2.0 - 12.0,
        side,
        side,
    );
    Image::new(icon).size(side).paint(ctx, r);
    ctx.label_center(
        r.center().x,
        r.bottom() + 14.0,
        match icon {
            ImageIcon::Folder => "Folder",
            ImageIcon::File => "Plik",
            ImageIcon::Search => "Szukaj",
            ImageIcon::Close => "Zamknij",
            ImageIcon::Burger => "Menu",
        },
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić ikonę obrazu"),
    );
}

fn paint_avatar(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let initials = ["LU", "AL", "MK", "JD"];
    let side = 64.0;
    let r = Rect::from_xywh(
        rect.center().x - side / 2.0,
        rect.center().y - side / 2.0 - 12.0,
        side,
        side,
    );
    Avatar::new(initials[st.variant % initials.len()]).paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić inicjały awatara"),
    );
}

fn paint_badge(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let options = [
        ("Gotowe", BadgeTone::Success),
        ("Akcent", BadgeTone::Accent),
        ("Ostrzeżenie", BadgeTone::Warning),
        ("Błąd", BadgeTone::Error),
        ("Neutralne", BadgeTone::Neutral),
    ];
    let (label, tone) = options[st.variant % options.len()];
    let badge = Badge::new(label).tone(tone).dot(st.flag);
    let h = badge.height(&theme);
    let w = badge.width(ctx.text, &theme);
    let r = Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - h / 2.0 - 12.0,
        w,
        h,
    );
    badge.paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić ton odznaki"),
    );
}

fn paint_spinner(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let mut spinner = Spinner::new();
    spinner.set_progress(st.spinner_pos);
    let side = spinner.size(&theme);
    let r = Rect::from_xywh(
        rect.center().x - side / 2.0,
        rect.center().y - side / 2.0 - 12.0,
        side,
        side,
    );
    spinner.paint(ctx, r);
    ctx.label_center(
        r.center().x,
        r.bottom() + 14.0,
        &format!("{}%", (st.spinner_pos * 100.0).round() as i32),
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przesunąć fazę wskaźnika"),
    );
}

fn paint_shortcut_label(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let combos: [&[&str]; 4] = [
        &["Ctrl", "N"],
        &["Ctrl", "Shift", "T"],
        &["Super", "L"],
        &["Alt", "Tab"],
    ];
    let combo = combos[st.variant % combos.len()];
    let label = ShortcutLabel::new(combo.iter().copied());
    let h = label.height(&theme);
    let w = label.width(&theme, ctx.text);
    let r = Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - h / 2.0 - 12.0,
        w,
        h,
    );
    label.paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić skrót klawiszowy"),
    );
}

fn paint_tooltip(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let messages = ["Odśwież listę", "Otwórz ustawienia", "Usuń element"];
    let message = messages[st.variant % messages.len()];
    let h = Button::new("Przycisk").height(ctx.theme);
    let anchor = Rect::from_xywh(
        rect.center().x - 60.0,
        rect.center().y - h / 2.0 + 12.0,
        120.0,
        h,
    );
    Button::new("Przycisk").paint(ctx, anchor);
    let tooltip = Tooltip::new(message);
    let tip = tooltip.rect(anchor, ctx.theme, ctx.text);
    tooltip.paint(ctx, tip);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić treść dymka"),
    );
}

fn paint_icons(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let icons = [
        IconName::Files,
        IconName::Search,
        IconName::Settings,
        IconName::Moon,
        IconName::Star,
        IconName::Palette,
    ];
    let gap = 14.0;
    let side = 28.0;
    let total = icons.len() as f64 * side + (icons.len() - 1) as f64 * gap;
    let mut x = rect.center().x - total / 2.0;
    let y = rect.center().y - side / 2.0 - 12.0;
    for (index, icon) in icons.into_iter().enumerate() {
        let selected = index == st.variant % icons.len();
        let icon_rect = Rect::from_xywh(x, y, side, side);
        if selected {
            paint_glass_card(
                ctx,
                icon_rect.inflate(Insets::splat(5.0)),
                theme.radius.small,
            );
        }
        paint_icon(
            ctx,
            icon,
            icon_rect,
            if selected {
                theme.colors.accent
            } else {
                theme.colors.text
            },
        );
        x += side + gap;
    }
    hint(ctx, rect, status_hint(st, "Kliknij, aby wybrać ikonę"));
}

fn paint_surface_glass(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let gap = 8.0;
    let w = ((area.width() - gap * 2.0) / 3.0).max(0.0);
    let h = (area.height() - 30.0).clamp(70.0, 150.0);
    let y = rect.center().y - h / 2.0 - 8.0;
    let cards = [
        ("Surface", "karta motywu"),
        ("Glass card", "półprzezroczysta"),
        ("Frosted", "panel z cieniem"),
    ];
    for (index, (label, sub)) in cards.into_iter().enumerate() {
        let r = Rect::from_xywh(area.x() + index as f64 * (w + gap), y, w, h);
        match index {
            0 => Surface::card().paint(ctx, r),
            1 => paint_glass_card(ctx, r, theme.radius.medium),
            _ => paint_frosted_panel(ctx, r, theme.radius.medium),
        }
        if index == st.variant % cards.len() {
            ctx.scene
                .stroke_rounded_rect(r, theme.radius.medium, 2.0, theme.colors.accent);
        }
        ctx.label_center(
            r.center().x,
            r.center().y - 8.0,
            label,
            theme.typography.caption.size,
            weight::MEDIUM,
            theme.colors.text,
        );
        ctx.label_center(
            r.center().x,
            r.center().y + 10.0,
            sub,
            theme.typography.caption.size - 1.0,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby wybrać powierzchnię"),
    );
}

fn paint_hero_example(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let muted = st.flag;
    let action = if muted { "Włącz" } else { "Wycisz" };
    let lay = hero_layout(area, &theme, ctx.text, Some(action));
    paint_hero_panel(ctx, area);
    paint_hero_visual_card(ctx, lay.visual, &theme);
    let radius = (lay.visual.width().min(lay.visual.height()) * 0.28).clamp(18.0, 40.0);
    let center = Point::new(
        lay.visual.center().x,
        lay.visual.y() + lay.visual.height() * 0.45,
    );
    paint_hero_disc(
        ctx,
        center,
        radius,
        IconName::Volume,
        !muted,
        Some(if muted { 0.0 } else { 0.62 }),
        &theme,
    );
    let chips = [
        (
            if muted {
                "0%".to_owned()
            } else {
                "62%".to_owned()
            },
            true,
        ),
        ("Wyjście".to_owned(), false),
    ];
    paint_hero_info(
        ctx,
        &lay,
        Some(Point::new(rect.x(), rect.y())),
        "DŹWIĘK",
        "Głośnik",
        if muted {
            "Wyciszony"
        } else {
            "Wbudowane wyjście audio"
        },
        &chips,
        Some(action),
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij hero, aby wyciszyć lub włączyć dźwięk"),
    );
}

fn paint_icon_tile_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let styles = [
        (IconTileStyle::Neutral, "neutral"),
        (IconTileStyle::Accent, "accent"),
        (IconTileStyle::Filled, "filled"),
        (IconTileStyle::Plain, "plain"),
    ];
    let side = 44.0;
    let gap = 22.0;
    let total = styles.len() as f64 * side + (styles.len() - 1) as f64 * gap;
    let x = rect.center().x - total / 2.0;
    let y = rect.center().y - side / 2.0 - 12.0;
    for (index, (style, label)) in styles.into_iter().enumerate() {
        let r = Rect::from_xywh(x + index as f64 * (side + gap), y, side, side);
        IconTile::new(IconName::Palette).style(style).paint(ctx, r);
        if index == st.variant % styles.len() {
            ctx.scene.stroke_rounded_rect(
                r.inflate(Insets::splat(3.0)),
                theme.radius.medium,
                2.0,
                theme.colors.accent,
            );
        }
        ctx.label_center(
            r.center().x,
            r.bottom() + 14.0,
            label,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby wybrać styl kafelka"),
    );
}

fn paint_page_header_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let themes = [
        (
            IconName::Palette,
            "Wygląd i ikony",
            "Dostosuj wygląd środowiska Luna.",
        ),
        (
            IconName::Settings,
            "System",
            "Konfiguracja systemu i aktualizacji.",
        ),
        (
            IconName::Moon,
            "Ekran blokady",
            "Wygląd ekranu blokady i logowania.",
        ),
    ];
    let (icon, title, subtitle) = themes[st.variant % themes.len()];
    let area = inner(rect);
    let header_rect = Rect::from_xywh(area.x(), area.y(), area.width(), 74.0);
    PageHeader::new(icon, title)
        .subtitle(subtitle)
        .paint(ctx, header_rect);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić nagłówek strony"),
    );
}

fn demo_toolbar(st: &ExampleState) -> Toolbar {
    Toolbar::new()
        .back(st.flag)
        .icon(IconName::Settings)
        .title(if st.flag { "Dokumenty" } else { "Ustawienia" })
        .button(0, IconName::Search)
        .button(1, IconName::Info)
}

fn paint_toolbar_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let bar = Rect::from_xywh(area.x(), area.center().y - 22.0, area.width(), 44.0);
    paint_frosted_panel(ctx, bar, theme.radius.medium);
    demo_toolbar(st).paint(ctx, bar, ToolbarState::pointer(None));
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij strzałkę lub ikonę akcji w pasku"),
    );
}

fn paint_soft_glow_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    paint_glass_card(ctx, area, theme.radius.medium);
    ctx.label_left(
        area.x() + 16.0,
        area.y() + 20.0,
        "Miękka poświata (paint_soft_glow)",
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );
    ctx.scene.push_clip_rounded(area, theme.radius.medium);
    let alpha = 0.08 + (st.variant % 4) as f32 * 0.05;
    let labels = ["akcent", "sukces", "ostrzeżenie"];
    let colors = [
        theme.colors.accent,
        theme.colors.success,
        theme.colors.warning,
    ];
    for (index, color) in colors.into_iter().enumerate() {
        let cx = area.x() + area.width() * (0.22 + index as f64 * 0.28);
        let center = Point::new(cx, area.center().y - 4.0);
        paint_soft_glow(ctx, center, area.height() * 0.38, color, alpha);
        ctx.label_center(
            cx,
            area.bottom() - 22.0,
            labels[index],
            theme.typography.caption.size,
            weight::MEDIUM,
            color,
        );
    }
    ctx.scene.pop_clip();
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić intensywność poświaty"),
    );
}

fn paint_section_heading_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    paint_glass_card(ctx, area, theme.radius.medium);
    let first = Rect::from_xywh(area.x() + 16.0, area.y() + 22.0, area.width() - 32.0, 32.0);
    let mut heading = SectionHeading::new("Jak użyć");
    if st.flag {
        heading = heading.subtitle("model immediate");
    }
    heading.paint(ctx, first);
    let second = Rect::from_xywh(
        area.x() + 16.0,
        first.bottom() + 18.0,
        area.width() - 32.0,
        32.0,
    );
    SectionHeading::new("Bardzo długi tytuł sekcji, który zostaje skrócony wielokropkiem")
        .subtitle("po prawej")
        .paint(ctx, second);
    ctx.label_left(
        area.x() + 16.0,
        second.bottom() + 26.0,
        "Pasek akcentu po lewej · tytuł obok · opcjonalny podtytuł wyrównany do prawej",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    ctx.label_left(
        area.x() + 16.0,
        second.bottom() + 48.0,
        "Długi tytuł jest automatycznie skracany do dostępnej szerokości.",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przełączyć podtytuł sekcji"),
    );
}

fn paint_code_block_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let block = CodeBlock::new(
        "let mut button = IconButton::new(IconName::Settings);\n\
         button.set_hovered(hovered);\n\
         button.paint(ctx, rect);\n\
         if button.click_at(rect, pos) { open(); }",
    )
    .line_numbers(st.flag);
    let h = block.height(&theme).min(area.height());
    let r = Rect::from_xywh(area.x(), area.center().y - h / 2.0, area.width(), h);
    block.paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby włączyć lub wyłączyć numery linii"),
    );
}

fn paint_editable_label_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let area = inner(rect);
    let w = (area.width() - 40.0).clamp(180.0, 360.0);
    let r = Rect::from_xywh(area.center().x - w / 2.0, area.center().y - 20.0, w, 40.0);
    st.editable.paint(ctx, r);
    hint(
        ctx,
        rect,
        if st.editable.is_editing() {
            "Pisanie działa — Enter zapisuje, Esc anuluje"
        } else {
            "Kliknij etykietę, aby rozpocząć edycję"
        },
    );
}

fn paint_tab_view_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let mut view = TabView::new();
    view.add_titled("Ogólne");
    view.add_titled("Zaawansowane");
    view.add_titled("O aplikacji");
    view.select(st.variant % view.len());
    let bar_rect = Rect::from_xywh(area.x(), area.y(), area.width(), theme.metrics.tabs.height);
    view.tab_bar().paint(ctx, bar_rect);
    let content = Rect::from_xywh(
        area.x(),
        bar_rect.bottom() + 8.0,
        area.width(),
        (area.bottom() - bar_rect.bottom() - 8.0).max(0.0),
    );
    Surface::card().paint(ctx, content);
    let title = view.selected_title().unwrap_or("Ogólne");
    ctx.label_center(
        content.center().x,
        content.center().y,
        title,
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij zakładkę, aby zmienić stronę"),
    );
}

fn sidebar_demo_rects(rect: Rect, _theme: &Theme) -> (Rect, Rect) {
    let area = inner(rect);
    let side_w = (area.width() * 0.30).clamp(96.0, 170.0);
    let side = Rect::from_xywh(area.x(), area.y(), side_w, area.height() - 24.0);
    let content = Rect::from_xywh(
        side.right() + 10.0,
        side.y(),
        (area.right() - side.right() - 10.0).max(0.0),
        side.height(),
    );
    (side, content)
}

fn paint_sidebar_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let (side, content) = sidebar_demo_rects(rect, &theme);
    Sidebar::new().paint(ctx, side);
    let inner_side = Sidebar::new().content_rect(side, &theme);
    let items = ["Poczta", "Kalendarz", "Pliki"];
    let row_h = 30.0;
    for (index, label) in items.iter().enumerate() {
        let row = Rect::from_xywh(
            inner_side.x() + 6.0,
            inner_side.y() + 12.0 + index as f64 * row_h,
            (inner_side.width() - 12.0).max(0.0),
            row_h - 4.0,
        );
        if index == st.variant % items.len() {
            ctx.scene.fill_rounded_rect(
                row,
                theme.radius.small,
                theme.colors.accent.scale_alpha(0.18),
            );
        }
        ctx.label_left(
            row.x() + 8.0,
            row.center().y,
            label,
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.text,
        );
    }
    Surface::card().paint(ctx, content);
    ctx.label_center(
        content.center().x,
        content.center().y,
        items[st.variant % items.len()],
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić sekcję sidebaru"),
    );
}

fn paint_card_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let titles = ["Wygląd", "Sieć", "O systemie"];
    let area = Rect::from_xywh(
        rect.x() + 16.0,
        rect.y() + 14.0,
        (rect.width() - 32.0).max(0.0),
        (rect.height() - 50.0).max(0.0),
    );
    let title = titles[st.variant % titles.len()];
    let content = Card::new(title).paint(ctx, area);
    ctx.label_left(
        content.x() + theme.metrics.card.pad,
        content.center().y,
        "Treść karty — kliknij, aby zmienić tytuł",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić tytuł karty"),
    );
}

const PREF_DEMO_LANGS: [&str; 3] = ["Polski", "English", "Deutsch"];
const PREF_DEMO_ROW_H: f64 = 44.0;

fn preferences_demo_area(rect: Rect) -> Rect {
    Rect::from_xywh(
        rect.x() + 16.0,
        rect.y() + 10.0,
        (rect.width() - 32.0).max(0.0),
        (rect.height() - 48.0).max(0.0),
    )
}

fn preferences_demo_content(rect: Rect, theme: &Theme) -> Rect {
    let area = preferences_demo_area(rect);
    let header = PreferencesGroup::new("Sieć").header_height(theme);
    Rect::from_xywh(
        area.x(),
        area.y() + header,
        area.width(),
        (area.height() - header).max(0.0),
    )
}

fn preferences_demo_row_rect(content: Rect, index: usize) -> Rect {
    PreferencesGroup::row_rect(
        content.deflate(Insets::new(4.0, 4.0, 4.0, 4.0)),
        index,
        PREF_DEMO_ROW_H,
    )
}

fn preferences_demo_rows(st: &ExampleState) -> [Row; 3] {
    [
        Row::switch("Wi-Fi", st.toggle_on).subtitle("Połączono z Luna-5G"),
        Row::combo(
            "Język",
            PREF_DEMO_LANGS[st.pref_lang % PREF_DEMO_LANGS.len()],
        ),
        Row::nav("Zaawansowane"),
    ]
}

fn paint_preferences_group_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let area = preferences_demo_area(rect);
    let group = PreferencesGroup::new("Sieć");
    let content = group.paint(ctx, area);
    for (index, row) in preferences_demo_rows(st).iter().enumerate() {
        row.paint(ctx, preferences_demo_row_rect(content, index));
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij wiersz: Wi-Fi, język lub zaawansowane"),
    );
}

fn paint_preferences_page_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = Rect::from_xywh(
        rect.x() + 16.0,
        rect.y() + 8.0,
        (rect.width() - 32.0).max(0.0),
        (rect.height() - 36.0).max(0.0),
    );
    let page = PreferencesPage::new()
        .add(PreferencesGroup::new("Wygląd"), 2)
        .add(PreferencesGroup::new("System"), 2);
    let row_h = 38.0;
    let contents = page.paint(ctx, area, row_h);
    let labels = ["Motyw", "Akcent", "Aktualizacje", "Informacje"];
    let mut index = 0usize;
    for content in contents {
        for row_index in 0..2 {
            let row = PreferencesGroup::row_rect(content, row_index, row_h);
            if index == st.variant % labels.len() {
                ctx.scene.fill_rounded_rect(
                    row,
                    theme.radius.small,
                    theme.colors.accent.scale_alpha(0.16),
                );
            }
            ctx.label_left(
                row.x() + theme.spacing.md,
                row.center().y,
                labels[index],
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.text,
            );
            index += 1;
        }
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby wybrać wiersz ustawień"),
    );
}

fn paint_action_row_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let row = Rect::from_xywh(area.x(), area.center().y - 28.0, area.width(), 56.0);
    let suffix_w = theme.metrics.switch.width;
    let action = ActionRow::new("Tryb ciemny").subtitle("Automatycznie według systemu");
    let suffix = action.paint(ctx, row, suffix_w);
    Switch::new(st.toggle_on).paint(
        ctx,
        Rect::from_xywh(
            suffix.right() - suffix_w,
            suffix.center().y - theme.metrics.switch.height / 2.0,
            suffix_w,
            theme.metrics.switch.height,
        ),
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przełączyć przełącznik"),
    );
}

const ROW_DEMO_H: f64 = 56.0;

fn row_demo_list_rect(rect: Rect) -> Rect {
    let area = inner(rect);
    let h = ROW_DEMO_H * 3.0;
    let w = (area.width() - 40.0).clamp(280.0, 560.0).min(area.width());
    Rect::from_xywh(area.center().x - w / 2.0, area.center().y - h / 2.0, w, h)
}

fn row_demo_rows(st: &ExampleState) -> [Row; 3] {
    [
        Row::switch("Wi-Fi", st.toggle_on).subtitle("Połączono z Luna-5G"),
        Row::combo(
            "Język",
            PREF_DEMO_LANGS[st.pref_lang % PREF_DEMO_LANGS.len()],
        ),
        Row::nav("O nas"),
    ]
}

fn paint_row_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let list = row_demo_list_rect(rect);
    paint_glass_card(ctx, list, theme.radius.medium);
    for (index, row) in row_demo_rows(st).iter().enumerate() {
        if index > 0 {
            let y = list.y() + index as f64 * ROW_DEMO_H;
            ctx.scene.fill_rect(
                Rect::from_xywh(list.x() + 14.0, y, (list.width() - 28.0).max(0.0), 1.0),
                theme.colors.border,
            );
        }
        row.paint(ctx, PreferencesGroup::row_rect(list, index, ROW_DEMO_H));
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij wiersz: Wi-Fi, język lub „O nas”"),
    );
}

fn paint_grid_layout_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let grid = Grid::new(2, 3);
    let cells = grid.cells(area, &theme);
    let selected = st.variant % cells.len().max(1);
    for (index, cell) in cells.iter().enumerate() {
        paint_glass_card(ctx, *cell, theme.radius.small);
        if index == selected {
            ctx.scene
                .stroke_rounded_rect(*cell, theme.radius.small, 1.5, theme.colors.accent);
        }
        ctx.label_center(
            cell.center().x,
            cell.center().y,
            &format!("{}×{}", index / 3 + 1, index % 3 + 1),
            theme.typography.caption.size,
            weight::MEDIUM,
            if index == selected {
                theme.colors.accent
            } else {
                theme.colors.dim_text
            },
        );
    }
    hint(ctx, rect, status_hint(st, "Kliknij komórkę siatki"));
}

fn paint_frame_layout_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let column = Clamp::new(360.0).content_rect(area);
    if column.x() - area.x() > 4.0 {
        ctx.label_center(
            area.x() + (column.x() - area.x()) / 2.0,
            area.center().y,
            "poza Clamp",
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text.scale_alpha(0.8),
        );
    }
    if area.right() - column.right() > 4.0 {
        ctx.label_center(
            column.right() + (area.right() - column.right()) / 2.0,
            area.center().y,
            "poza Clamp",
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text.scale_alpha(0.8),
        );
    }
    let frame = Frame::new().label("Clamp 360 px · Frame");
    let content = frame.paint(ctx, column);
    let inside = content.deflate(Insets::splat(8.0));
    let aspect_area = Rect::from_xywh(
        inside.x(),
        inside.y(),
        inside.width(),
        (inside.height() - 28.0).max(0.0),
    );
    let aspect = AspectFrame::new(16.0 / 9.0).content_rect(aspect_area);
    Surface::view().paint(ctx, aspect);
    ctx.label_center(
        aspect.center().x,
        aspect.center().y,
        "AspectFrame 16:9",
        theme.typography.caption.size,
        weight::MEDIUM,
        theme.colors.text,
    );
    let badge = Overlay::new().child_rect(
        aspect,
        Size::new(110.0, 24.0),
        BinAlign::End,
        BinAlign::Start,
        8.0,
    );
    ctx.scene.fill_rounded_rect(
        badge,
        theme.radius.small,
        theme.colors.accent.scale_alpha(0.28),
    );
    ctx.label_center(
        badge.center().x,
        badge.center().y,
        "Overlay",
        theme.typography.caption.size,
        weight::MEDIUM,
        theme.colors.accent,
    );
    let mut revealer = Revealer::new();
    revealer.set_fraction(if st.flag { 1.0 } else { 0.35 });
    let rev = revealer.reveal_rect(Rect::from_xywh(
        inside.x(),
        inside.bottom() - 20.0,
        inside.width(),
        18.0,
    ));
    if rev.height() > 1.0 {
        ctx.scene.fill_rounded_rect(
            rev,
            theme.radius.small,
            theme.colors.accent.scale_alpha(0.22),
        );
        if rev.height() > 12.0 {
            ctx.label_center(
                rev.center().x,
                rev.center().y,
                "Revealer",
                theme.typography.caption.size,
                weight::MEDIUM,
                theme.colors.accent,
            );
        }
    }
    hint(
        ctx,
        rect,
        status_hint(
            st,
            "Clamp = wąska kolumna na środku · Overlay = plakietka · kliknij Revealer",
        ),
    );
}

fn paint_wrap_layout_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let width = [72.0, 104.0, 136.0][st.variant % 3];
    let sizes: Vec<Size> = (0..6).map(|_| Size::new(width, 24.0)).collect();
    let wrap = WrapBox::new().spacing(8.0).line_spacing(8.0);
    let rects = wrap.layout(
        Rect::from_xywh(
            area.x(),
            area.y() + 22.0,
            area.width(),
            (area.height() - 40.0).max(0.0),
        ),
        &sizes,
    );
    for (index, r) in rects.iter().enumerate() {
        let color = if index % 2 == 0 {
            theme.colors.accent.scale_alpha(0.22)
        } else {
            theme.colors.shade
        };
        ctx.scene.fill_rounded_rect(*r, theme.radius.small, color);
        ctx.scene
            .stroke_rounded_rect(*r, theme.radius.small, 1.0, theme.colors.border);
    }
    let breakpoints = BreakpointBin::new(vec![300.0, 500.0, 700.0]);
    let active = breakpoints.active(area.width());
    ctx.label_left(
        area.x(),
        area.y() + 8.0,
        &format!("BreakpointBin: progi 300/500/700 → aktywny {active}"),
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić szerokość elementów"),
    );
}

fn paint_toolbar_view_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let view = ToolbarView::new()
        .top(28.0)
        .bottom(if st.flag { 26.0 } else { 0.0 });
    let parts = view.rects(area);
    if let Some(top) = parts.top {
        ctx.scene
            .fill_rounded_rect(top, theme.radius.small, theme.colors.shade.scale_alpha(0.7));
        ctx.label_left(
            top.x() + 10.0,
            top.center().y,
            "ToolbarView · top",
            theme.typography.caption.size,
            weight::MEDIUM,
            theme.colors.text,
        );
    }
    paint_glass_card(ctx, parts.content, theme.radius.medium);
    ctx.label_center(
        parts.content.center().x,
        parts.content.center().y,
        "Obszar treści",
        theme.typography.body.size,
        weight::MEDIUM,
        theme.colors.text,
    );
    if let Some(bottom) = parts.bottom {
        ActionBar.paint(ctx, bottom);
        let [start, _end] = ActionBar::parts(bottom, &theme, 80.0, 0.0);
        Button::new("Akcja").paint(ctx, start.deflate(Insets::splat(2.0)));
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby włączyć lub ukryć dolny pasek"),
    );
}

fn paint_scroll_view_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let viewport = Rect::from_xywh(
        area.x(),
        area.y(),
        area.width(),
        (area.height() - 24.0).max(60.0),
    );
    let mut scroll = st.demo_scroll;
    scroll.set_content_height(360.0);
    scroll.set_offset(st.scroll_value, viewport);
    Surface::view().paint(ctx, viewport);
    ctx.scene.push_clip(viewport);
    for index in 0..12 {
        let y = viewport.y() + 8.0 + index as f64 * 30.0 - scroll.offset();
        if y + 26.0 < viewport.y() || y > viewport.bottom() {
            continue;
        }
        let row = Rect::from_xywh(
            viewport.x() + 8.0,
            y,
            (viewport.width() - 16.0).max(0.0),
            26.0,
        );
        ctx.scene.fill_rounded_rect(
            row,
            theme.radius.small,
            if index % 2 == 0 {
                theme.colors.shade.scale_alpha(0.7)
            } else {
                theme.colors.card_bg
            },
        );
        ctx.label_left(
            row.x() + 10.0,
            row.center().y,
            &format!("Wiersz {}", index + 1),
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
    }
    ctx.scene.pop_clip();
    scroll.paint_scrollbar(ctx, viewport);
    hint(ctx, rect, status_hint(st, "Kliknij, aby przewinąć listę"));
}

const SCROLLBAR_DEMO_ROWS: usize = 12;

fn scrollbar_demo_area(rect: Rect) -> Rect {
    let area = inner(rect);
    let w = area.width().min(320.0);
    Rect::from_xywh(area.center().x - w / 2.0, area.y(), w, area.height())
}

fn scrollbar_demo_bar(st: &ExampleState) -> Scrollbar {
    let mut bar = st.demo_scrollbar;
    let mut adjustment = Adjustment::new(0.0, 100.0, 20.0);
    adjustment.set_fraction(st.scroll_value);
    bar.set_adjustment(adjustment);
    bar
}

fn paint_scrollbar_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let track = scrollbar_demo_area(rect);
    paint_frosted_panel(ctx, track, theme.radius.medium);
    let list = Rect::from_xywh(
        track.x() + 12.0,
        track.y() + 10.0,
        (track.width() - 40.0).max(0.0),
        (track.height() - 20.0).max(0.0),
    );
    let content_h = SCROLLBAR_DEMO_ROWS as f64 * 30.0;
    let offset = st.scroll_value * (content_h - list.height()).max(0.0);
    ctx.scene.push_clip(list);
    for index in 0..SCROLLBAR_DEMO_ROWS {
        let y = list.y() + index as f64 * 30.0 - offset;
        if y + 26.0 < list.y() || y > list.bottom() {
            continue;
        }
        let row = Rect::from_xywh(list.x(), y, list.width(), 26.0);
        ctx.scene.fill_rounded_rect(
            row,
            theme.radius.small,
            if index % 2 == 0 {
                theme.colors.shade.scale_alpha(0.6)
            } else {
                theme.colors.card_bg
            },
        );
        ctx.label_left(
            row.x() + 10.0,
            row.center().y,
            &format!("Element {}", index + 1),
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
    }
    ctx.scene.pop_clip();
    let bar = scrollbar_demo_bar(st);
    bar.paint(ctx, track);
    let message = if st.last.is_empty() {
        format!(
            "Wartość: {:.0} / 100 · przeciągnij kciuk lub kliknij tor",
            st.scroll_value * 100.0
        )
    } else {
        st.last.clone()
    };
    hint(ctx, rect, &message);
}

fn demo_notification() -> Notification {
    Notification::new("Nowa wersja libLuny")
        .kind(NotificationKind::Info)
        .body("Zainstalować aktualizację teraz?")
        .action("Akceptuj")
        .action("Odrzuć")
}

fn notification_demo_rect(rect: Rect, theme: &Theme) -> Rect {
    let note = demo_notification();
    let area = inner(rect);
    let w = area.width().min(460.0);
    let h = note.height(theme).min(area.height());
    Rect::from_xywh(area.center().x - w / 2.0, area.center().y - h / 2.0, w, h)
}

fn paint_notification_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    if st.notification_open {
        let note = demo_notification();
        let card = notification_demo_rect(rect, &theme);
        note.paint(ctx, card);
        hint(
            ctx,
            rect,
            status_hint(
                st,
                "Powiadomienie z akcjami — kliknij Akceptuj, Odrzuć lub ×",
            ),
        );
    } else {
        centered_note(
            ctx,
            inner(rect),
            "Powiadomienie zamknięte — kliknij, aby przywrócić",
        );
        hint(
            ctx,
            rect,
            status_hint(st, "Kliknij, aby ponownie pokazać powiadomienie"),
        );
    }
}

fn paint_picture_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let fits = [
        (ContentFit::Contain, "Contain"),
        (ContentFit::Cover, "Cover"),
        (ContentFit::Fill, "Fill"),
    ];
    let (fit, label) = fits[st.variant % fits.len()];
    let mut picture = Picture::with_image(demo_gradient());
    picture.set_fit(fit);
    let box_ = Rect::from_xywh(
        area.x() + 20.0,
        area.y() + 8.0,
        (area.width() - 40.0).max(0.0),
        (area.height() - 44.0).max(0.0),
    );
    Surface::view().paint(ctx, box_);
    ctx.scene.push_clip_rounded(box_, theme.radius.medium);
    picture.paint(ctx, box_);
    ctx.scene.pop_clip();
    let message = if st.last.is_empty() {
        format!("ContentFit::{label} — kliknij, aby zmienić dopasowanie")
    } else {
        st.last.clone()
    };
    hint(ctx, rect, &message);
}

fn paint_toast_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    if !st.flag {
        let button = Button::new("Pokaż powiadomienie");
        let h = button.height(&theme);
        let w = button.width(ctx.text, &theme);
        let r = Rect::from_xywh(
            rect.center().x - w / 2.0,
            rect.center().y - h / 2.0 - 8.0,
            w,
            h,
        );
        button.paint(ctx, r);
    } else {
        let w = (rect.width() - 60.0).min(300.0);
        let h = theme.metrics.toast.height;
        let toast = Rect::from_xywh(
            rect.center().x - w / 2.0,
            rect.center().y - h / 2.0 + 8.0,
            w,
            h,
        );
        ctx.scene
            .fill_rounded_rect(toast, theme.radius.medium, theme.colors.text);
        ctx.label_left(
            toast.x() + theme.metrics.toast.pad_x,
            toast.center().y,
            "Zmieniono motyw",
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.view_bg,
        );
        ctx.label_right(
            toast.right() - theme.metrics.toast.pad_x,
            toast.center().y,
            "Cofnij",
            theme.typography.body.size,
            weight::BOLD,
            theme.colors.accent,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby pokazać lub ukryć powiadomienie"),
    );
}

fn paint_statusbar_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let area = inner(rect);
    let messages = ["Gotowe", "Zapisywanie…", "Zapisano", "Błąd połączenia"];
    let message = messages[st.variant % messages.len()];
    let mut bar = Statusbar::new();
    bar.set_message(message);
    bar.set_right(format!("{} elementów", 12 + st.variant % 5));
    let h = bar.height(&theme);
    let r = Rect::from_xywh(area.x(), area.center().y - h / 2.0, area.width(), h);
    paint_glass_card(ctx, r, theme.radius.small);
    bar.paint(ctx, r);
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić komunikat paska"),
    );
}

fn paint_popover_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let placements = [
        PopoverPlacement::Below,
        PopoverPlacement::Above,
        PopoverPlacement::Right,
        PopoverPlacement::Left,
    ];
    let placeholder = ["poniżej", "powyżej", "po prawej", "po lewej"];
    let index = st.variant % placements.len();
    let anchor = Rect::from_xywh(rect.center().x - 70.0, rect.center().y - 16.0, 140.0, 32.0);
    Button::new("Kotwica").paint(ctx, anchor);
    if st.flag {
        let popover = Popover::new(placements[index]);
        let panel = popover.place(
            anchor,
            Size::new(176.0, 52.0),
            rect.deflate(Insets::splat(8.0)),
            &theme,
        );
        popover.paint(ctx, panel);
        ctx.label_center(
            panel.center().x,
            panel.center().y,
            &format!("Popover {}", placeholder[index]),
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
    }
    hint(ctx, rect, status_hint(st, "Kliknij, aby otworzyć popover"));
}

fn paint_window_title_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let area = inner(rect);
    let title = if st.flag {
        WindowTitle::new("Dokumenty").subtitle("12 elementów")
    } else {
        WindowTitle::new("Dokumenty")
    };
    title.paint(
        ctx,
        Rect::from_xywh(area.x(), area.center().y - 24.0, area.width(), 48.0),
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przełączyć podtytuł okna"),
    );
}

fn paint_dialog_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    if !st.flag {
        let button = Button::new("Otwórz okno");
        let h = button.height(&theme);
        let w = button.width(ctx.text, &theme);
        button.paint(
            ctx,
            Rect::from_xywh(
                rect.center().x - w / 2.0,
                rect.center().y - h / 2.0 - 8.0,
                w,
                h,
            ),
        );
    } else {
        let panel = demo_panel(ctx, rect, "Preferencje");
        paint_icon(
            ctx,
            IconName::Close,
            Rect::from_xywh(panel.right() - 30.0, panel.y() + 12.0, 18.0, 18.0),
            theme.colors.dim_text,
        );
        ctx.label_left(
            panel.x() + theme.spacing.md,
            panel.y() + 52.0,
            "Treść okna dialogowego — kliknij, aby zamknąć.",
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby otworzyć lub zamknąć dialog"),
    );
}

fn alert_rects(rect: Rect) -> (Rect, Rect, Rect) {
    let panel = demo_panel_rect(rect, 300.0, 150.0);
    let h = 28.0;
    let y = panel.bottom() - h - 12.0;
    let cancel = Rect::from_xywh(panel.right() - 148.0, y, 66.0, h);
    let delete = Rect::from_xywh(panel.right() - 76.0, y, 64.0, h);
    (panel, cancel, delete)
}

fn demo_panel_rect(rect: Rect, w: f64, h: f64) -> Rect {
    let w = w.min((rect.width() - 24.0).max(160.0));
    let h = h.min((rect.height() - 30.0).max(100.0));
    Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - h / 2.0 - 6.0,
        w,
        h,
    )
}

fn paint_alert_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let (panel, cancel, delete) = alert_rects(rect);
    paint_frosted_panel(ctx, panel, theme.radius.large);
    ctx.label_left(
        panel.x() + theme.spacing.md,
        panel.y() + 24.0,
        "Usunąć plik?",
        theme.typography.body.size,
        weight::BOLD,
        theme.colors.text,
    );
    ctx.label_left(
        panel.x() + theme.spacing.md,
        panel.y() + 50.0,
        "Tej operacji nie można cofnąć.",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    let mut cancel_button = Button::new("Anuluj");
    cancel_button.set_hovered(st.variant == 1);
    cancel_button.paint(ctx, cancel);
    let mut delete_button = Button::new("Usuń").variant(ButtonVariant::Destructive);
    delete_button.set_hovered(st.variant == 2);
    delete_button.paint(ctx, delete);
    hint(ctx, rect, status_hint(st, "Kliknij „Anuluj” lub „Usuń”"));
}

fn paint_about_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let panel = demo_panel(ctx, rect, "Luna Files");
    ctx.label_center(
        panel.center().x,
        panel.y() + 52.0,
        if st.flag { "0.1.0" } else { "0.0.1" },
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    ctx.label_center(
        panel.center().x,
        panel.y() + 72.0,
        "libLuna contributors",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    if st.flag {
        ctx.label_center(
            panel.center().x,
            panel.y() + 92.0,
            "https://luna.paganlinux.eu",
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.accent,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby przełączyć metadane aplikacji"),
    );
}

fn paint_shortcuts_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let panel = demo_panel(ctx, rect, "Skróty klawiszowe");
    let rows = [
        ("Nowe okno", ["Ctrl", "N"]),
        ("Szukaj", ["Ctrl", "F"]),
        ("Ustawienia", ["Ctrl", ","]),
    ];
    let visible = 2 + st.variant % 2;
    for (index, (label, keys)) in rows.iter().take(visible).enumerate() {
        let y = panel.y() + 46.0 + index as f64 * 26.0;
        ctx.label_left(
            panel.x() + theme.spacing.md,
            y,
            label,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
        let shortcut = ShortcutLabel::new(*keys);
        let w = shortcut.width(&theme, ctx.text);
        let h = shortcut.height(&theme);
        shortcut.paint(
            ctx,
            Rect::from_xywh(panel.right() - theme.spacing.md - w, y - h / 2.0, w, h),
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić liczbę skrótów"),
    );
}

fn paint_preferences_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let panel = demo_panel(ctx, rect, "Ustawienia");
    let pages = ["Ogólne", "Wygląd", "Zaawansowane"];
    let active = st.variant % pages.len();
    let side_w: f64 = 104.0;
    let side = Rect::from_xywh(
        panel.x(),
        panel.y() + 34.0,
        side_w.min(panel.width() * 0.4),
        (panel.height() - 34.0).max(0.0),
    );
    ctx.scene.fill_rect(side, theme.colors.sidebar_bg);
    for (index, page) in pages.iter().enumerate() {
        let y = side.y() + 14.0 + index as f64 * 26.0;
        if index == active {
            ctx.scene.fill_rounded_rect(
                Rect::from_xywh(
                    side.x() + 6.0,
                    y - 11.0,
                    (side.width() - 12.0).max(0.0),
                    22.0,
                ),
                theme.radius.small,
                theme.colors.accent.scale_alpha(0.18),
            );
        }
        ctx.label_left(
            side.x() + 12.0,
            y,
            page,
            theme.typography.caption.size,
            if index == active {
                weight::MEDIUM
            } else {
                weight::NORMAL
            },
            theme.colors.text,
        );
    }
    ctx.label_left(
        side.right() + theme.spacing.md,
        panel.y() + 60.0,
        pages[active],
        theme.typography.body.size,
        weight::BOLD,
        theme.colors.text,
    );
    ctx.label_left(
        side.right() + theme.spacing.md,
        panel.y() + 82.0,
        "Treść wybranej strony ustawień.",
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby zmienić stronę w dialogu"),
    );
}

fn paint_bottom_sheet_demo(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    if !st.flag {
        let button = Button::new("Otwórz dolny panel");
        let h = button.height(&theme);
        let w = button.width(ctx.text, &theme);
        button.paint(
            ctx,
            Rect::from_xywh(
                rect.center().x - w / 2.0,
                rect.center().y - h / 2.0 - 8.0,
                w,
                h,
            ),
        );
    } else {
        let area = inner(rect);
        let h = (area.height() * 0.62).clamp(100.0, 190.0);
        let sheet = Rect::from_xywh(area.x(), area.bottom() - h, area.width(), h);
        paint_frosted_panel(ctx, sheet, theme.radius.large);
        let grabber = Rect::from_xywh(sheet.center().x - 18.0, sheet.y() + 8.0, 36.0, 4.0);
        ctx.scene
            .fill_rounded_rect(grabber, 2.0, theme.colors.dim_text);
        ctx.label_left(
            sheet.x() + theme.spacing.md,
            sheet.y() + 30.0,
            "O aplikacji",
            theme.typography.body.size,
            weight::BOLD,
            theme.colors.text,
        );
        ctx.label_left(
            sheet.x() + theme.spacing.md,
            sheet.y() + 54.0,
            "Dolny panel modalny — kliknij, aby zamknąć.",
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    hint(
        ctx,
        rect,
        status_hint(st, "Kliknij, aby otworzyć lub zamknąć dolny panel"),
    );
}

fn icon_button_demo_rects(rect: Rect) -> [Rect; 5] {
    let side = 38.0;
    let gap = 16.0;
    let total = side * 5.0 + gap * 4.0;
    let x = rect.center().x - total / 2.0;
    let y = rect.center().y - side / 2.0 - 18.0;
    std::array::from_fn(|index| Rect::from_xywh(x + index as f64 * (side + gap), y, side, side))
}

fn paint_icon_button(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let theme = *ctx.theme;
    let icons = [
        (IconName::Plus, "normalny", 0),
        (IconName::Settings, "hover", 1),
        (
            IconName::Bell,
            if st.icon_active {
                "aktywny"
            } else {
                "nieaktywny"
            },
            2,
        ),
        (IconName::Search, "wypełniony", 3),
        (IconName::Menu, "wyłączony", 4),
    ];
    let cells = icon_button_demo_rects(rect);
    for (index, (icon, label, mode)) in icons.into_iter().enumerate() {
        let r = cells[index];
        let mut button = IconButton::new(icon);
        match mode {
            1 => button.set_hovered(true),
            2 => button = button.active(st.icon_active),
            3 => button = button.filled(true),
            4 => button = button.enabled(false),
            _ => {}
        }
        button.paint(ctx, r);
        ctx.label_center(
            r.center().x,
            r.bottom() + 16.0,
            label,
            theme.typography.caption.size,
            weight::NORMAL,
            if mode == 2 && st.icon_active {
                theme.colors.accent
            } else {
                theme.colors.dim_text
            },
        );
    }
    hint(
        ctx,
        rect,
        status_hint(
            st,
            "Stany: normalny · hover · aktywny · wypełniony · wyłączony (kliknij dzwonek)",
        ),
    );
}

fn swatch_colors() -> Vec<libluna_core::Color> {
    libluna_core::Accent::ALL
        .iter()
        .map(|accent| accent.color())
        .collect()
}

fn swatch_strip(rect: Rect) -> Rect {
    let swatches = ColorSwatches::new(swatch_colors()).dot(28.0).gap(14.0);
    let (w, h) = swatches.size();
    Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - h / 2.0 - 14.0,
        w,
        h,
    )
}

fn paint_color_swatches(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let swatches = ColorSwatches::new(swatch_colors())
        .selected(Some(st.swatch))
        .dot(28.0)
        .gap(14.0);
    swatches.paint(ctx, swatch_strip(rect));
    hint(
        ctx,
        rect,
        if st.last.is_empty() {
            "Kliknij próbkę koloru"
        } else {
            &st.last
        },
    );
}

fn appearance_demo_rects(rect: Rect) -> [Rect; 3] {
    let area = inner(rect);
    let gap = 10.0;
    let w = ((area.width() - gap * 2.0) / 3.0).max(0.0);
    let h = (area.height() - 44.0).clamp(96.0, 170.0);
    let y = rect.center().y - h / 2.0 - 12.0;
    std::array::from_fn(|index| Rect::from_xywh(area.x() + index as f64 * (w + gap), y, w, h))
}

fn paint_appearance_tile(ctx: &mut PaintCtx, rect: Rect, st: &ExampleState) {
    let rects = appearance_demo_rects(rect);
    let tiles = [
        (AppearancePreview::Light, "Jasny"),
        (AppearancePreview::Dark, "Ciemny"),
        (AppearancePreview::System, "Auto"),
    ];
    for (index, (preview, label)) in tiles.into_iter().enumerate() {
        AppearanceTile::new(preview, label)
            .selected(st.appearance == index)
            .paint(ctx, rects[index]);
    }
    hint(
        ctx,
        rect,
        if st.last.is_empty() {
            "Kliknij kartę wyglądu"
        } else {
            &st.last
        },
    );
}

// ── Obsługa zdarzeń ─────────────────────────────────────────────────────────

/// Kliknięcie w obszarze przykładu.
pub fn pressed(
    name: &str,
    rect: Rect,
    p: Point,
    theme: &Theme,
    text: &dyn TextLayout,
    st: &mut ExampleState,
) -> bool {
    let kind = kind(name);
    match kind {
        Kind::Button => {
            let h = theme.metrics.button.height;
            let gap = 10.0;
            let labels = [
                ("Default", ButtonVariant::Default),
                ("Suggested", ButtonVariant::Suggested),
                ("Danger", ButtonVariant::Destructive),
            ];
            let widths: Vec<f64> = labels
                .iter()
                .map(|(label, _)| Button::new(*label).width(text, theme))
                .collect();
            let total: f64 = widths.iter().sum::<f64>() + gap * (labels.len() as f64 - 1.0);
            let mut x = rect.center().x - total / 2.0;
            let y = rect.center().y - h / 2.0 - 16.0;
            for ((label, _), width) in labels.iter().zip(widths) {
                if Rect::from_xywh(x, y, width, h).contains(p) {
                    st.clicks += 1;
                    st.last = format!("Kliknięto „{label}”");
                    return true;
                }
                x += width + gap;
            }
            true
        }
        Kind::ButtonsExtra => {
            let h = 32.0;
            let y = rect.center().y - h / 2.0;
            let x = rect.center().x - 210.0;
            if Rect::from_xywh(x, y, 120.0, h).contains(p) {
                st.toggle_on = !st.toggle_on;
                st.last = format!(
                    "Pogrubienie {}",
                    if st.toggle_on {
                        "włączone"
                    } else {
                        "wyłączone"
                    }
                );
            } else if Rect::from_xywh(x + 132.0, y, 130.0, h).contains(p) {
                st.last = "Otwarto dokumentację (demo)".to_owned();
            } else if Rect::from_xywh(x + 280.0, y + 2.0, 30.0, 28.0).contains(p) {
                st.color = (st.color + 1) % ColorChooser::default_palette().len();
                st.last = format!("Kolor {}", st.color + 1);
            }
            true
        }
        Kind::SplitButton => {
            let split = libluna_widgets::SplitButton::new("Eksportuj");
            let h = split.height(theme);
            let r = Rect::from_xywh(rect.center().x - 150.0, rect.y() + 36.0, 300.0, h);
            if split.arrow_at(r, theme, p) {
                st.split_open = !st.split_open;
                st.last = format!(
                    "Menu {}",
                    if st.split_open {
                        "otwarte"
                    } else {
                        "zamknięte"
                    }
                );
            } else if split.main_at(r, theme, p) {
                st.split_clicks += 1;
                st.split_open = false;
                st.last = format!("Eksport uruchomiony ({}×)", st.split_clicks);
            }
            true
        }
        Kind::MenuButton => {
            let h = theme.metrics.button.height;
            let x = rect.center().x - 70.0;
            let y = rect.y() + 30.0;
            if st.drop_open {
                let menu = demo_menu();
                let panel = menu.place(
                    Rect::from_xywh(x, y + h + 4.0, 140.0, h),
                    160.0,
                    rect,
                    theme,
                );
                if let Some(index) = menu.index_at(panel, p, theme) {
                    if let Some(MenuEntry::Action { label, .. }) = menu.entries().get(index) {
                        st.last = format!("Wybrano: {label}");
                    }
                }
                st.drop_open = false;
            } else {
                st.drop_open = true;
            }
            true
        }
        Kind::Entry => {
            let r = field_rect(rect, st.entry.height(theme));
            if r.contains(p) {
                if st.entry.clear_at(r, theme, p) {
                    st.entry.clear();
                }
                st.focus = Focus::Entry;
                st.entry.set_focused(true);
            }
            true
        }
        Kind::Password => {
            let r = field_rect(rect, st.password.height(theme));
            if r.contains(p) {
                st.password.click_at(r, theme, p);
                st.focus = Focus::Password;
                st.password.set_focused(true);
            }
            true
        }
        Kind::Search => {
            let r = field_rect(rect, st.search.height(theme));
            if r.contains(p) {
                if st.search.clear_at(r, theme, p) {
                    st.search.clear();
                }
                st.focus = Focus::Search;
                st.search.set_focused(true);
            }
            true
        }
        Kind::SearchBar => {
            let bar = SearchBar::with_mode(st.search_bar);
            let h = bar.height(theme);
            let area = Rect::from_xywh(
                rect.x() + 12.0,
                rect.y() + 24.0,
                (rect.width() - 24.0).max(0.0),
                h,
            );
            let (toggle, _) = search_bar_toggle(rect, text, theme, st.search_bar);
            if toggle.contains(p) {
                st.search_bar = !st.search_bar;
                st.bar_entry.set_focused(st.search_bar);
                st.focus = if st.search_bar {
                    Focus::SearchBar
                } else {
                    Focus::None
                };
                st.last = if st.search_bar {
                    "Włączono tryb wyszukiwania".to_owned()
                } else {
                    "Wyłączono tryb wyszukiwania".to_owned()
                };
            } else if bar.entry_rect(area, theme).contains(p) {
                st.focus = Focus::SearchBar;
                st.bar_entry.set_focused(true);
            }
            true
        }
        Kind::TextView => {
            if inner(rect).contains(p) {
                st.focus = Focus::Note;
                st.note.set_focused(true);
            }
            true
        }
        Kind::Slider => {
            let track = slider_track(theme, rect);
            if Slider::new(0.0).hit(track, p, theme) {
                st.slider = Slider::new(0.0).value_at(track, p);
                st.dragging = true;
                st.last = format!("{:.0}%", st.slider * 100.0);
            }
            true
        }
        Kind::Switch => {
            let labels = ["Motyw ciemny", "Powiadomienia", "Tryb samolotowy"];
            for (index, row) in switch_demo_rows(rect).into_iter().enumerate() {
                if row.contains(p) {
                    st.switches[index] = !st.switches[index];
                    st.last = format!(
                        "{}: {}",
                        labels[index],
                        if st.switches[index] {
                            "włączone"
                        } else {
                            "wyłączone"
                        }
                    );
                }
            }
            true
        }
        Kind::Check => {
            st.checked = !st.checked;
            true
        }
        Kind::Radio => {
            let mut radio = RadioGroup::new(["Luna", "Selene", "libLuna"]);
            let row_h = theme.metrics.radio.row_h;
            let r = Rect::from_xywh(
                rect.center().x - 150.0,
                rect.center().y - row_h * 3.0 / 2.0,
                260.0,
                row_h * 3.0,
            );
            if radio.click_at(r, p, theme) {
                st.radio = radio.selected();
            }
            true
        }
        Kind::DropDown => {
            if st.drop_open {
                let options = ["Luna", "Selene", "libLuna", "PaganOS"];
                let menu = DropDown::new(options).menu();
                let w = 220.0;
                let h = theme.metrics.dropdown.height;
                let x = rect.center().x - w / 2.0;
                let y = rect.y() + 32.0;
                let panel = menu.place(Rect::from_xywh(x, y + h + 4.0, w, h), w, rect, theme);
                if let Some(index) = menu.index_at(panel, p, theme) {
                    if index < options.len() {
                        st.drop_selected = index;
                        st.last = format!("Wybrano {}", options[index]);
                    }
                    st.drop_open = false;
                } else if !Rect::from_xywh(x, y, w, h).contains(p) {
                    st.drop_open = false;
                }
            } else {
                st.drop_open = true;
            }
            true
        }
        Kind::ToggleGroup => {
            let mut group = ToggleGroup::new(["Pogrubienie", "Kursywa", "Podkreślenie"]);
            for (i, on) in st.group.iter().enumerate() {
                group.set_active(i, *on);
            }
            let r = Rect::from_xywh(rect.center().x - 200.0, rect.center().y - 16.0, 400.0, 32.0);
            if let Some(index) = group.click_at(r, p) {
                st.group[index] = !st.group[index];
            }
            true
        }
        Kind::Calendar => {
            let mut cal = Calendar::new(st.calendar_year, st.calendar_month);
            cal.set_selected(st.calendar_day);
            let r = calendar_rect(rect);
            let (prev, next) = calendar_arrows(rect, theme);
            if prev.contains(p) {
                cal.prev_month();
                st.calendar_year = cal.year();
                st.calendar_month = cal.month();
                st.calendar_day = cal.selected();
                st.last = format!("Miesiąc: {} {}", month_name(cal.month()), cal.year());
            } else if next.contains(p) {
                cal.next_month();
                st.calendar_year = cal.year();
                st.calendar_month = cal.month();
                st.calendar_day = cal.selected();
                st.last = format!("Miesiąc: {} {}", month_name(cal.month()), cal.year());
            } else if let Some(day) = cal.day_at(r, theme, p) {
                st.calendar_day = day;
                st.last = format!(
                    "Wybrano: {:04}-{:02}-{:02}",
                    st.calendar_year, st.calendar_month, day
                );
            }
            true
        }
        Kind::ColorChooser => {
            let palette = ColorChooser::default_palette();
            let mut chooser = ColorChooser::new(palette);
            chooser.set_columns(4);
            let w = 220.0;
            let h = chooser.height(w, theme);
            let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
            if chooser.click_at(r, theme, p) {
                st.color = chooser.selected();
            }
            true
        }
        Kind::Emoji => {
            let mut emoji = EmojiChooser::new(EmojiChooser::default_palette());
            emoji.set_columns(9);
            let w = (rect.width() - 24.0).min(320.0);
            let h = emoji.height(w, theme);
            let r = Rect::from_xywh(rect.x() + 12.0, rect.center().y - h / 2.0, w, h);
            if emoji.click_at(r, theme, p) {
                st.emoji = emoji.selected();
            }
            true
        }
        Kind::Spin => {
            let mut spin = SpinButton::new(st.spin, 0.0, 10.0).step(1.0).digits(0);
            let h = spin.height(theme);
            let w = 140.0;
            let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
            if spin.click_at(r, theme, p) {
                st.spin = spin.value();
                st.last = format!("Wartość: {:.0}", st.spin);
            }
            true
        }
        Kind::Stepper => {
            let mut stepper = Stepper::new(st.step, 1, 10);
            let h = stepper.height(theme);
            let w = stepper.width(theme);
            let r = Rect::from_xywh(rect.center().x - w / 2.0, rect.center().y - h / 2.0, w, h);
            if let Some(side) = stepper.side_at(r, theme, p) {
                match side {
                    StepperSide::Minus => stepper.dec(),
                    StepperSide::Plus => stepper.inc(),
                }
                st.step = stepper.value();
                st.last = format!("Wartość: {}", st.step);
            }
            true
        }
        Kind::ViewSwitcher => {
            let switcher = ViewSwitcher::new(["Lista", "Siatka", "Karuzela"]);
            let r = centered_rect(rect, 300.0, 32.0, 0.42);
            if let Some(index) = switcher.index_at(r, p) {
                st.view = index;
            }
            true
        }
        Kind::NavList => {
            let (nav_rect, _) = nav_list_layout(rect);
            let mut nav = demo_nav();
            nav.set_selected(st.nav_selected);
            if nav.click_at(nav_rect, p, theme) {
                st.nav_selected = nav.selected();
                let (title, _) = nav_page_for_entry(st.nav_selected);
                st.last = format!("Wybrano: {title}");
            }
            true
        }
        Kind::NavRail => {
            let (rail_rect, _) = nav_rail_layout(rect, theme);
            let mut rail = NavigationRail::new(NAV_RAIL_ITEMS);
            rail.set_selected(st.rail_selected);
            if rail.click_at(rail_rect, theme, p) {
                st.rail_selected = rail.selected();
                let (title, _) = nav_page_for_rail(st.rail_selected);
                st.last = format!("Wybrano: {title}");
            }
            true
        }
        Kind::TabBar => {
            let mut tabs = TabBar::new(["Ogólne", "Wygląd", "Zaawansowane"]);
            let r = Rect::from_xywh(
                rect.x() + 20.0,
                rect.y() + 40.0,
                (rect.width() - 40.0).max(0.0),
                36.0,
            );
            if tabs.click_at(r, text, theme, p) {
                st.tab = tabs.selected();
            }
            true
        }
        Kind::PathBar => {
            let h = st.path.height(theme);
            let r = Rect::from_xywh(
                rect.x() + 12.0,
                rect.y() + 40.0,
                (rect.width() - 24.0).max(0.0),
                h,
            );
            if let Some(i) = st.path.click_at(r, text, theme, p) {
                st.path.truncate(i + 1);
                st.last = format!("Ścieżka skrócona do {}", i + 1);
            }
            true
        }
        Kind::Pager => {
            let strip =
                Rect::from_xywh(rect.center().x - 120.0, rect.center().y - 8.0, 240.0, 16.0);
            let mut pager = st.pager.clone();
            if pager.click_indicator(strip, theme, p) {
                st.pager.set_active(pager.active());
            }
            true
        }
        Kind::NavigationView => {
            let area = inner(rect);
            if st.nav_view.back_at(area, theme, p) {
                st.nav_view.pop();
                let title = NAV_VIEW_TITLES[st.nav_view.depth().min(2)];
                st.last = format!("Wrócono do: {title}");
            } else if st.nav_view.content_rect(area, theme).contains(p) && st.nav_view.depth() < 2 {
                st.nav_view.push();
                let title = NAV_VIEW_TITLES[st.nav_view.depth().min(2)];
                st.last = format!("Otworzono: {title}");
            }
            true
        }
        Kind::NavigationSplit => {
            let area = inner(rect);
            let mut view = NavigationSplitView::new().sidebar_width(170.0);
            view.set_show_sidebar(st.split_sidebar);
            let content = view.content_rect(area);
            if split_toggle(content).is_some_and(|r| r.contains(p)) {
                st.split_sidebar = !st.split_sidebar;
                st.last = if st.split_sidebar {
                    "Panel boczny widoczny".to_owned()
                } else {
                    "Panel boczny schowany".to_owned()
                };
            } else if let Some(side) = view.sidebar_rect(area) {
                let mut nav = demo_nav();
                nav.set_selected(split_nav_entry(st.split_selected));
                if nav.click_at(side.deflate(Insets::new(4.0, 6.0, 4.0, 6.0)), p, theme) {
                    if let Some(slot) = nav
                        .selected()
                        .and_then(|entry| SPLIT_NAV_ENTRIES.iter().position(|e| *e == entry))
                    {
                        st.split_selected = slot;
                        let (title, _) = nav_page_for_entry(nav.selected());
                        st.last = format!("Wybrano: {title}");
                    }
                }
            }
            true
        }
        Kind::OverlaySplit => {
            let area = inner(rect);
            let mut view = OverlaySplitView::new().sidebar_width(170.0);
            view.set_open(st.overlay_open);
            if st.overlay_open {
                let side = view.sidebar_rect(area);
                if side.contains(p) {
                    let mut nav = demo_nav();
                    nav.set_selected(split_nav_entry(st.split_selected));
                    if nav.click_at(side.deflate(Insets::new(4.0, 6.0, 4.0, 6.0)), p, theme) {
                        if let Some(slot) = nav
                            .selected()
                            .and_then(|entry| SPLIT_NAV_ENTRIES.iter().position(|e| *e == entry))
                        {
                            st.split_selected = slot;
                            let (title, _) = nav_page_for_entry(nav.selected());
                            st.last = format!("Wybrano: {title}");
                        }
                    }
                } else if view.scrim_at(area, p) {
                    st.overlay_open = false;
                    st.last = "Panel zamknięty".to_owned();
                }
            } else if split_toggle(area).is_some_and(|r| r.contains(p)) {
                st.overlay_open = true;
                st.last = "Panel otwarty".to_owned();
            }
            true
        }
        Kind::Menu => {
            let menu = demo_menu();
            let w = (rect.width() - 24.0).min(230.0);
            let h = menu.height(theme);
            let panel = Rect::from_xywh(rect.x() + 12.0, rect.center().y - h / 2.0, w, h);
            if let Some(index) = menu.index_at(panel, p, theme) {
                st.menu_selected = Some(index);
                if let Some(MenuEntry::Action { label, .. }) = menu.entries().get(index) {
                    st.last = format!("Wybrano: {label}");
                }
            }
            true
        }
        Kind::PopoverMenuBar => {
            let h = theme.metrics.button.height;
            let bar_rect = Rect::from_xywh(
                rect.x() + 12.0,
                rect.y() + 24.0,
                (rect.width() - 24.0).max(0.0),
                h,
            );
            if let Some(i) = st.menu_bar.open_index() {
                let buttons = st.menu_bar.buttons(bar_rect, text, theme);
                if let Some(anchor) = buttons.get(i).copied() {
                    let menu = demo_menu();
                    let panel = menu.place(anchor, 200.0, rect, theme);
                    if let Some(index) = menu.index_at(panel, p, theme) {
                        if let Some(MenuEntry::Action { label, .. }) = menu.entries().get(index) {
                            st.last = format!("Wybrano: {label}");
                        }
                        st.menu_bar.close();
                        return true;
                    }
                }
            }
            if let Some(i) = st.menu_bar.click_at(bar_rect, text, theme, p) {
                st.last = format!("Otwarto menu: {}", st.menu_bar.labels()[i]);
            }
            true
        }
        Kind::Expander => {
            let mut expander = Expander::new("Ustawienia zaawansowane").expanded(st.expanded);
            let r = Rect::from_xywh(rect.x() + 20.0, rect.y() + 24.0, rect.width() - 40.0, 160.0);
            if expander.click_at(r, theme, p) {
                st.expanded = expander.is_expanded();
            }
            true
        }
        Kind::FlowBox => {
            let mut flow = FlowBox::new(44.0);
            flow.set_count(10);
            flow.set_selected(st.flow_selected);
            let area = flow_box_area(rect);
            if flow.click_at(area, p) {
                st.flow_selected = flow.selected();
                st.last = format!(
                    "Wybrany element: {}",
                    st.flow_selected.map(|i| i + 1).unwrap_or(0)
                );
            }
            true
        }
        Kind::Paned => {
            let area = inner(rect);
            if st.paned.separator_hit(area, theme, p) {
                st.paned.begin_drag(area, theme, p);
                st.dragging = true;
                st.last = "Przeciąganie separatora".to_owned();
            }
            true
        }
        Kind::Stack => {
            st.stack_page = (st.stack_page + 1) % st.stack.count();
            st.stack.set_visible_index(st.stack_page);
            st.stack.advance(0.0, 0.25);
            st.last = format!("Strona {}", st.stack_page + 1);
            true
        }
        Kind::ItemView => {
            let area = inner(rect);
            if let Some(i) = st.item_view.index_at(area, p, theme) {
                st.item_view.toggle_selected(i);
                st.last = format!(
                    "Zaznaczono {} element(ów)",
                    st.item_view.selected_indices().len()
                );
            }
            true
        }
        Kind::ColumnView => {
            let table = demo_table();
            let area = inner(rect);
            if let Some(row) = table.row_at(area, theme, p) {
                st.column_selected = Some(row);
                st.last = format!("Wiersz {}", row + 1);
            }
            true
        }
        Kind::Media => {
            let media = MediaControls::new("Noc nad jeziorem", "Luna Ensemble");
            let h = (media.height(theme) + 40.0).min(rect.height() - 40.0);
            let r = Rect::from_xywh(
                rect.x() + 20.0,
                rect.center().y - h / 2.0,
                rect.width() - 40.0,
                h,
            );
            if media.play_at(r, theme, text, p) {
                st.media_playing = !st.media_playing;
            } else if let Some(pos) = media.seek_at(r, theme, text, p) {
                st.media_pos = pos;
                st.dragging = true;
            }
            true
        }
        Kind::Progress => {
            let w = (rect.width() - 80.0).clamp(120.0, 520.0);
            let x = rect.center().x - w / 2.0;
            let bar = Rect::from_xywh(x, rect.center().y - 30.0, w, 10.0);
            if p.x >= bar.x()
                && p.x <= bar.right()
                && p.y >= bar.y() - 40.0
                && p.y <= bar.y() + 40.0
            {
                st.level = ((p.x - bar.x()) / bar.width()).clamp(0.0, 1.0);
            }
            true
        }
        Kind::InfoBar => {
            if st.info_visible {
                let bar = InfoBar::new("Mało miejsca na dysku")
                    .kind(InfoBarKind::Warning)
                    .action("Zarządzaj")
                    .show_close(true);
                let area =
                    Rect::from_xywh(rect.x() + 12.0, rect.y() + 24.0, rect.width() - 24.0, 40.0);
                if bar.action_at(area, theme, text, p).is_some() {
                    st.last = "Akcja: Zarządzaj".to_owned();
                    st.info_visible = false;
                } else if bar.close_at(area, theme, text, p) {
                    st.info_visible = false;
                    st.last = "Pasek zamknięty".to_owned();
                }
            } else {
                st.info_visible = true;
                st.last = "Pasek przywrócony".to_owned();
            }
            true
        }
        Kind::Banner => {
            if st.banner_visible {
                let banner = Banner::new("Nowa wersja libLuny")
                    .kind(BannerKind::Info)
                    .description("Wszystkie widgety są już dostępne.")
                    .action("Zainstaluj");
                let area =
                    Rect::from_xywh(rect.x() + 12.0, rect.y() + 14.0, rect.width() - 24.0, 56.0);
                if banner.action_at(area, theme, text, p).is_some() {
                    st.last = "Akcja: Zainstaluj".to_owned();
                    st.banner_visible = false;
                }
            } else {
                st.banner_visible = true;
                st.last = "Baner przywrócony".to_owned();
            }
            true
        }
        Kind::StatusPage => {
            let page = StatusPage::new("Brak wyników")
                .icon(StatusIcon::Search)
                .description("Zmień frazę i spróbuj ponownie")
                .action("Wyczyść");
            let area = inner(rect);
            if page.action_at(area, theme, p) {
                st.status_clicks += 1;
                st.last = "Wyczyszczono wyszukiwanie".to_owned();
            }
            true
        }
        Kind::HeaderBar => {
            let labels = HEADER_VARIANTS;
            let switcher = ViewSwitcher::new(labels);
            if let Some(index) = switcher.index_at(header_switcher_rect(rect), p) {
                st.header_variant = index;
                st.header_hover = None;
                st.last = format!("Wariant: {}", labels[index]);
                return true;
            }
            let variant = st.header_variant.min(labels.len() - 1);
            let bar = header_variant_bar(variant);
            let bar_rect = header_demo_rect(rect, theme);
            if let Some(control) = bar.control_at(bar_rect, theme, p) {
                st.last = format!("Kontrolka okna: {}", window_control_label(control));
                return true;
            }
            if variant == 3 {
                let (burger, new, sw) = header_action_rects(bar_rect, theme, text);
                if burger.contains(p) {
                    st.last = "Menu aplikacji".to_owned();
                } else if new.contains(p) {
                    st.last = "Akcja: Nowy".to_owned();
                } else {
                    let view = ViewSwitcher::new(["Lista", "Siatka"]);
                    if let Some(index) = view.index_at(sw, p) {
                        st.header_view = index;
                        st.last = format!("Widok: {}", ["Lista", "Siatka"][index]);
                    }
                }
            }
            true
        }
        Kind::Assistant => {
            let area = inner(rect);
            let [cancel, next] = st.assistant.buttons(area, text, theme, "Anuluj", "Dalej");
            if next.contains(p) {
                if st.assistant.is_last() {
                    st.last = "Kreator zakończony".to_owned();
                } else {
                    st.assistant.next();
                    st.last = format!("Krok {}", st.assistant.current() + 1);
                }
            } else if cancel.contains(p) {
                st.assistant.set_current(0);
                st.last = "Kreator anulowany".to_owned();
            }
            true
        }
        Kind::IconButton => {
            let cells = icon_button_demo_rects(rect);
            if cells[2].contains(p) {
                st.icon_active = !st.icon_active;
                st.last = format!(
                    "Przycisk {}",
                    if st.icon_active {
                        "aktywny"
                    } else {
                        "aktywny — wyłączony"
                    }
                );
            } else if let Some(index) = cells.iter().position(|r| r.contains(p)) {
                st.last = if index == 4 {
                    "Przycisk wyłączony — brak akcji".to_owned()
                } else {
                    format!("Kliknięto przycisk ikony {}", index + 1)
                };
            }
            true
        }
        Kind::ColorSwatches => {
            let swatches = ColorSwatches::new(swatch_colors()).dot(28.0).gap(14.0);
            if let Some(index) = swatches.index_at(swatch_strip(rect), p) {
                st.swatch = index;
                st.last = format!("Kolor akcentu: {}", index + 1);
            }
            true
        }
        Kind::AppearanceTile => {
            for (index, tile) in appearance_demo_rects(rect).into_iter().enumerate() {
                if tile.contains(p) {
                    st.appearance = index;
                    st.last = format!("Wygląd: {}", ["Jasny", "Ciemny", "Auto"][index]);
                }
            }
            true
        }
        Kind::Label => {
            st.variant += 1;
            st.last = format!("Styl etykiety: {}", st.variant % 5 + 1);
            true
        }
        Kind::Separator => {
            st.flag = !st.flag;
            st.last = format!("Separator {}", if st.flag { "pionowy" } else { "poziomy" });
            true
        }
        Kind::Image => {
            st.variant += 1;
            st.last = format!("Ikona obrazu: {}", st.variant % 5 + 1);
            true
        }
        Kind::Avatar => {
            st.variant += 1;
            st.last = format!("Inicjały awatara: {}", st.variant % 4 + 1);
            true
        }
        Kind::Badge => {
            if p.x < rect.center().x {
                st.variant += 1;
            } else {
                st.flag = !st.flag;
            }
            st.last = format!(
                "Odznaka: ton {} · kropka {}",
                st.variant % 5 + 1,
                if st.flag { "wł." } else { "wył." }
            );
            true
        }
        Kind::Spinner => {
            st.spinner_pos = (st.spinner_pos + 0.125) % 1.0;
            st.last = format!("Faza wskaźnika: {:.0}%", st.spinner_pos * 100.0);
            true
        }
        Kind::ShortcutLabel => {
            st.variant += 1;
            st.last = format!("Skrót: {}", st.variant % 4 + 1);
            true
        }
        Kind::Tooltip => {
            st.variant += 1;
            st.last = format!("Dymek: {}", st.variant % 3 + 1);
            true
        }
        Kind::Icons => {
            st.variant += 1;
            st.last = format!("Wybrana ikona: {}", st.variant % 6 + 1);
            true
        }
        Kind::SurfaceGlass => {
            st.variant += 1;
            st.last = format!("Wybrana powierzchnia: {}", st.variant % 3 + 1);
            true
        }
        Kind::Hero => {
            st.flag = !st.flag;
            st.last = if st.flag {
                "Dźwięk wyciszony".to_owned()
            } else {
                "Dźwięk włączony".to_owned()
            };
            true
        }
        Kind::IconTile => {
            st.variant += 1;
            st.last = format!("Styl kafelka: {}", st.variant % 4 + 1);
            true
        }
        Kind::PageHeader => {
            st.variant += 1;
            st.last = format!("Nagłówek strony: {}", st.variant % 3 + 1);
            true
        }
        Kind::Toolbar => {
            let area = inner(rect);
            let bar = Rect::from_xywh(area.x(), area.center().y - 22.0, area.width(), 44.0);
            let toolbar = demo_toolbar(st);
            let layout = toolbar.layout(bar, theme, text);
            if toolbar.back_at(&layout, p) {
                st.flag = !st.flag;
                st.last = if st.flag {
                    "Przycisk wstecz".to_owned()
                } else {
                    "Widok główny".to_owned()
                };
            } else if let Some(id) = toolbar.action_at(&layout, p) {
                st.variant = id;
                st.last = format!("Akcja paska: {}", id + 1);
            } else {
                st.variant = (st.variant + 1) % 2;
                st.last = format!("Akcja paska: {}", st.variant + 1);
            }
            true
        }
        Kind::SoftGlow => {
            st.variant += 1;
            st.last = format!("Intensywność poświaty: {}", st.variant % 4 + 1);
            true
        }
        Kind::SectionHeading => {
            st.flag = !st.flag;
            st.last = format!(
                "Podtytuł {}",
                if st.flag { "włączony" } else { "wyłączony" }
            );
            true
        }
        Kind::CodeBlock => {
            st.flag = !st.flag;
            st.last = format!(
                "Numery linii {}",
                if st.flag { "włączone" } else { "wyłączone" }
            );
            true
        }
        Kind::EditableLabel => {
            if st.editable.is_editing() {
                st.editable.commit();
                st.last = format!("Zapisano: {}", st.editable.text());
            } else {
                st.editable.start_editing();
                st.last = "Rozpoczęto edycję".to_owned();
            }
            true
        }
        Kind::TabView => {
            let area = inner(rect);
            let bar_rect =
                Rect::from_xywh(area.x(), area.y(), area.width(), theme.metrics.tabs.height);
            let bar = TabBar::new(["Ogólne", "Zaawansowane", "O aplikacji"]);
            if let Some(index) = bar.index_at(bar_rect, text, theme, p) {
                st.variant = index;
            } else {
                st.variant = (st.variant + 1) % 3;
            }
            st.last = format!("Zakładka: {}", st.variant + 1);
            true
        }
        Kind::Sidebar => {
            st.variant += 1;
            st.last = format!("Sekcja sidebaru: {}", st.variant % 3 + 1);
            true
        }
        Kind::Card => {
            st.variant += 1;
            st.last = format!("Tytuł karty: {}", st.variant % 3 + 1);
            true
        }
        Kind::PreferencesGroup => {
            let content = preferences_demo_content(rect, theme);
            let rows = preferences_demo_rows(st);
            for (index, _) in rows.iter().enumerate() {
                if preferences_demo_row_rect(content, index).contains(p) {
                    match index {
                        0 => {
                            st.toggle_on = !st.toggle_on;
                            st.last = format!(
                                "Wi-Fi {}",
                                if st.toggle_on {
                                    "włączone"
                                } else {
                                    "wyłączone"
                                }
                            );
                        }
                        1 => {
                            st.pref_lang = (st.pref_lang + 1) % PREF_DEMO_LANGS.len();
                            st.last = format!("Język: {}", PREF_DEMO_LANGS[st.pref_lang]);
                        }
                        _ => {
                            st.variant += 1;
                            st.last = "Otworzono ustawienia zaawansowane".to_owned();
                        }
                    }
                }
            }
            true
        }
        Kind::PreferencesPage => {
            st.variant += 1;
            st.last = format!("Wiersz ustawień: {}", st.variant % 4 + 1);
            true
        }
        Kind::ActionRow => {
            st.toggle_on = !st.toggle_on;
            st.last = format!(
                "Tryb ciemny {}",
                if st.toggle_on {
                    "włączony"
                } else {
                    "wyłączony"
                }
            );
            true
        }
        Kind::RowList => {
            let list = row_demo_list_rect(rect);
            let rows = row_demo_rows(st);
            for (index, _) in rows.iter().enumerate() {
                if PreferencesGroup::row_rect(list, index, ROW_DEMO_H).contains(p) {
                    match index {
                        0 => {
                            st.toggle_on = !st.toggle_on;
                            st.last = format!(
                                "Wi-Fi {}",
                                if st.toggle_on {
                                    "włączone"
                                } else {
                                    "wyłączone"
                                }
                            );
                        }
                        1 => {
                            st.pref_lang = (st.pref_lang + 1) % PREF_DEMO_LANGS.len();
                            st.last = format!("Język: {}", PREF_DEMO_LANGS[st.pref_lang]);
                        }
                        _ => {
                            st.last = "Otwarto: O nas".to_owned();
                        }
                    }
                }
            }
            true
        }
        Kind::GridLayout => {
            let area = inner(rect);
            let grid = Grid::new(2, 3);
            if let Some((row, col)) = grid.cell_at(area, theme, p) {
                st.variant = row * 3 + col;
            } else {
                st.variant += 1;
            }
            st.last = format!("Komórka siatki: {}", st.variant % 6 + 1);
            true
        }
        Kind::FrameLayout => {
            st.flag = !st.flag;
            st.last = format!(
                "Revealer {}",
                if st.flag { "rozszerzony" } else { "zwinięty" }
            );
            true
        }
        Kind::WrapLayout => {
            st.variant += 1;
            st.last = format!("Szerokość elementów: {}", st.variant % 3 + 1);
            true
        }
        Kind::ToolbarViewLayout => {
            st.flag = !st.flag;
            st.last = format!(
                "Dolny pasek {}",
                if st.flag { "widoczny" } else { "ukryty" }
            );
            true
        }
        Kind::ScrollViewDemo => {
            st.scroll_value = if st.scroll_value >= 300.0 {
                0.0
            } else {
                st.scroll_value + 60.0
            };
            st.last = format!("Przewinięto: {:.0}", st.scroll_value);
            true
        }
        Kind::ScrollbarDemo => {
            let track = scrollbar_demo_area(rect);
            let mut bar = scrollbar_demo_bar(st);
            if bar.begin_drag(p, track, theme) {
                st.scroll_value = bar.adjustment().fraction();
                st.demo_scrollbar = bar;
                st.dragging = true;
                st.last = format!("Przewinięto: {:.0} / 100", st.scroll_value * 100.0);
            }
            true
        }
        Kind::Picture => {
            st.variant += 1;
            st.last = format!("Dopasowanie: {}", st.variant % 3 + 1);
            true
        }
        Kind::ToastDemo => {
            st.flag = !st.flag;
            st.last = if st.flag {
                "Powiadomienie widoczne".to_owned()
            } else {
                "Powiadomienie ukryte".to_owned()
            };
            true
        }
        Kind::StatusbarDemo => {
            st.variant += 1;
            st.last = format!("Komunikat paska: {}", st.variant % 4 + 1);
            true
        }
        Kind::NotificationDemo => {
            if st.notification_open {
                let note = demo_notification();
                let card = notification_demo_rect(rect, theme);
                if let Some(index) = note.action_at(card, theme, text, p) {
                    st.notification_open = false;
                    st.last = match index {
                        0 => "Zaakceptowano aktualizację".to_owned(),
                        1 => "Odrzucono aktualizację".to_owned(),
                        _ => format!("Akcja {}", index + 1),
                    };
                } else if note.close_at(card, theme, text, p) {
                    st.notification_open = false;
                    st.last = "Zamknięto powiadomienie".to_owned();
                }
            } else {
                st.notification_open = true;
                st.last = "Powiadomienie przywrócone".to_owned();
            }
            true
        }
        Kind::PopoverDemo => {
            if st.flag {
                st.flag = false;
                st.variant += 1;
                st.last = "Zamknięto popover".to_owned();
            } else {
                st.flag = true;
                st.last = "Otwarto popover".to_owned();
            }
            true
        }
        Kind::WindowTitleDemo => {
            st.flag = !st.flag;
            st.last = format!("Podtytuł {}", if st.flag { "widoczny" } else { "ukryty" });
            true
        }
        Kind::DialogDemo => {
            st.flag = !st.flag;
            st.last = if st.flag {
                "Dialog otwarty".to_owned()
            } else {
                "Dialog zamknięty".to_owned()
            };
            true
        }
        Kind::AlertDemo => {
            let (_panel, cancel, delete) = alert_rects(rect);
            if cancel.contains(p) {
                st.variant = 1;
                st.last = "Anulowano".to_owned();
            } else if delete.contains(p) {
                st.variant = 2;
                st.last = "Usunięto plik".to_owned();
            } else {
                st.variant = 0;
                st.last = "Kliknięto poza przyciskami".to_owned();
            }
            true
        }
        Kind::AboutDemo => {
            st.flag = !st.flag;
            st.last = if st.flag {
                "Pełne metadane".to_owned()
            } else {
                "Skrócone metadane".to_owned()
            };
            true
        }
        Kind::ShortcutsDemo => {
            st.variant += 1;
            st.last = format!("Liczba skrótów: {}", 2 + st.variant % 2);
            true
        }
        Kind::PreferencesDemo => {
            st.variant += 1;
            st.last = format!("Strona ustawień: {}", st.variant % 3 + 1);
            true
        }
        Kind::BottomSheetDemo => {
            st.flag = !st.flag;
            st.last = if st.flag {
                "Dolny panel otwarty".to_owned()
            } else {
                "Dolny panel zamknięty".to_owned()
            };
            true
        }
        Kind::Static => false,
    }
}

/// Ruch wskaźnika (przeciąganie suwaka / separatora / paska odtwarzacza).
pub fn motion(
    name: &str,
    rect: Rect,
    p: Point,
    theme: &Theme,
    text: &dyn TextLayout,
    st: &mut ExampleState,
) -> bool {
    let kind = kind(name);
    if kind == Kind::HeaderBar {
        let bar = header_variant_bar(st.header_variant);
        let bar_rect = header_demo_rect(rect, theme);
        st.header_hover = bar.control_at(bar_rect, theme, p);
        return false;
    }
    if kind == Kind::Paned {
        let area = inner(rect);
        if st.paned.is_dragging() {
            st.paned.drag_to(area, theme, p);
            st.last = "Przeciągnięto separator".to_owned();
            return true;
        }
        return false;
    }
    if !st.dragging {
        return false;
    }
    match kind {
        Kind::Slider => {
            st.slider = Slider::new(0.0).value_at(slider_track(theme, rect), p);
            true
        }
        Kind::Media => {
            let media = MediaControls::new("Noc nad jeziorem", "Luna Ensemble");
            let h = (media.height(theme) + 40.0).min(rect.height() - 40.0);
            let r = Rect::from_xywh(
                rect.x() + 20.0,
                rect.center().y - h / 2.0,
                rect.width() - 40.0,
                h,
            );
            if let Some(pos) = media.seek_at(r, theme, text, p) {
                st.media_pos = pos;
            }
            true
        }
        Kind::ScrollbarDemo => {
            if st.demo_scrollbar.is_dragging() {
                let track = scrollbar_demo_area(rect);
                let mut bar = st.demo_scrollbar;
                bar.drag_to(p, track, theme);
                st.scroll_value = bar.adjustment().fraction();
                st.demo_scrollbar = bar;
                st.last = format!("Przewinięto: {:.0} / 100", st.scroll_value * 100.0);
                return true;
            }
            false
        }
        _ => false,
    }
}

/// Zwolnienie przycisku — kończy przeciąganie.
pub fn released(st: &mut ExampleState) {
    st.dragging = false;
    st.paned.end_drag();
    st.demo_scrollbar.end_drag();
}

/// Klawiatura w przykładzie. Zwraca `true`, gdy zdarzenie zostało zużyte.
pub fn key(st: &mut ExampleState, ke: &KeyEvent) -> bool {
    if st.editable.is_editing() {
        if ke.keysym == 0xff1b {
            st.editable.cancel();
            return true;
        }
        if ke.state == ButtonState::Pressed {
            if ke.keysym == 0xff0d {
                st.editable.commit();
                return true;
            }
            return text_key(st.editable.entry_mut(), ke);
        }
    }
    // Escape zawsze zdejmuje fokus z pól tekstowych.
    if ke.keysym == 0xff1b {
        if st.focus != Focus::None {
            st.focus = Focus::None;
            st.entry.set_focused(false);
            st.password.set_focused(false);
            st.search.set_focused(false);
            st.bar_entry.set_focused(false);
            st.note.set_focused(false);
            return true;
        }
        return false;
    }

    if ke.state != ButtonState::Pressed {
        return false;
    }

    match st.focus {
        Focus::Entry => {
            st.entry.set_focused(true);
            text_key(&mut st.entry, ke)
        }
        Focus::Password => {
            st.password.set_focused(true);
            text_key(&mut st.password, ke)
        }
        Focus::Search => {
            st.search.set_focused(true);
            text_key(&mut st.search, ke)
        }
        Focus::SearchBar => {
            st.bar_entry.set_focused(true);
            text_key(&mut st.bar_entry, ke)
        }
        Focus::Note => {
            st.note.set_focused(true);
            text_view_key(&mut st.note, ke)
        }
        Focus::None => false,
    }
}

pub(crate) fn text_key<T: TextInput>(entry: &mut T, ke: &KeyEvent) -> bool {
    let shift = ke.modifiers.shift;
    let ctrl = ke.modifiers.ctrl;
    if ctrl && ke.keysym == 0x61 {
        entry.select_all();
        return true;
    }
    if !ctrl {
        if let Some(text) = &ke.text {
            if !text.is_empty() && !text.chars().all(char::is_control) {
                entry.insert_str(text);
                return true;
            }
        }
    }
    match ke.keysym {
        0xff08 => entry.backspace(),
        0xffff => entry.delete_forward(),
        0xff51 => {
            if shift {
                entry.move_left_selecting(true)
            } else {
                entry.move_left()
            }
        }
        0xff53 => {
            if shift {
                entry.move_right_selecting(true)
            } else {
                entry.move_right()
            }
        }
        0xff50 => {
            if shift {
                entry.home_selecting(true)
            } else {
                entry.home()
            }
        }
        0xff57 => {
            if shift {
                entry.end_selecting(true)
            } else {
                entry.end()
            }
        }
        0x20..=0x7e if !ctrl => {
            if let Some(ch) = char::from_u32(ke.keysym) {
                entry.insert_char(ch);
            }
        }
        _ => return false,
    }
    true
}

fn text_view_key(view: &mut TextView, ke: &KeyEvent) -> bool {
    let shift = ke.modifiers.shift;
    let ctrl = ke.modifiers.ctrl;
    if ctrl && ke.keysym == 0x61 {
        view.select_all();
        return true;
    }
    if !ctrl {
        if let Some(text) = &ke.text {
            if !text.is_empty() && !text.chars().all(char::is_control) {
                view.insert_str(text);
                return true;
            }
        }
    }
    match ke.keysym {
        0xff0d => view.insert_newline(),
        0xff08 => view.backspace(),
        0xffff => view.delete_forward(),
        0xff51 => {
            if shift {
                view.move_left_selecting(true)
            } else {
                view.move_left()
            }
        }
        0xff53 => {
            if shift {
                view.move_right_selecting(true)
            } else {
                view.move_right()
            }
        }
        0xff50 => {
            if shift {
                view.home_selecting(true)
            } else {
                view.home()
            }
        }
        0xff57 => {
            if shift {
                view.end_selecting(true)
            } else {
                view.end()
            }
        }
        0xff52 => {
            if shift {
                view.move_up_selecting(true)
            } else {
                view.move_up()
            }
        }
        0xff54 => {
            if shift {
                view.move_down_selecting(true)
            } else {
                view.move_down()
            }
        }
        0x20..=0x7e if !ctrl => {
            if let Some(ch) = char::from_u32(ke.keysym) {
                view.insert_char(ch);
            }
        }
        _ => return false,
    }
    true
}

// ── Pomocnicze ──────────────────────────────────────────────────────────────

fn demo_menu() -> Menu {
    Menu::new(vec![
        MenuEntry::action("Nowy"),
        MenuEntry::action("Otwórz"),
        MenuEntry::action("Zapisz").shortcut("Ctrl+S"),
        MenuEntry::separator(),
        MenuEntry::action("Zamknij"),
    ])
}

const NAV_VIEW_TITLES: [&str; 3] = ["Poczta", "Odebrane", "Wiadomość od Anny"];

const NAV_PAGES: [(&str, &[&str]); 4] = [
    ("Poczta", &["Odebrane · 12", "Wysłane · 4", "Szkice · 2"]),
    (
        "Kalendarz",
        &["Dzisiaj · 3 spotkania", "Ten tydzień", "Miesiąc"],
    ),
    ("Pliki", &["Dokumenty · 18", "Obrazy · 64", "Pobrane · 7"]),
    ("Ustawienia", &["Wygląd i ikony", "Sieć i konta", "System"]),
];

fn nav_page_for_entry(entry: Option<usize>) -> (&'static str, &'static [&'static str]) {
    match entry {
        Some(2) => NAV_PAGES[1],
        Some(3) => NAV_PAGES[2],
        Some(5) => NAV_PAGES[3],
        _ => NAV_PAGES[0],
    }
}

fn nav_page_for_rail(index: usize) -> (&'static str, &'static [&'static str]) {
    NAV_PAGES
        .get(index % NAV_PAGES.len())
        .copied()
        .unwrap_or(NAV_PAGES[0])
}

const SPLIT_NAV_ENTRIES: [usize; 4] = [1, 2, 3, 5];

fn split_nav_entry(index: usize) -> Option<usize> {
    Some(SPLIT_NAV_ENTRIES[index % SPLIT_NAV_ENTRIES.len()])
}

fn demo_nav() -> NavList {
    let mut nav = NavList::new(vec![
        NavEntry::Section("Aplikacje".into()),
        NavEntry::Item("Poczta".into()),
        NavEntry::Item("Kalendarz".into()),
        NavEntry::Item("Pliki".into()),
        NavEntry::Section("System".into()),
        NavEntry::Item("Ustawienia".into()),
    ]);
    nav.set_icons(vec![
        None,
        Some(IconName::Mail),
        Some(IconName::Clock),
        Some(IconName::Folder),
        None,
        Some(IconName::Settings),
    ]);
    nav
}

fn demo_table() -> ColumnView {
    let mut table = ColumnView::new(vec![
        Column::new("Nazwa").weight(2.0),
        Column::new("Rozmiar"),
    ]);
    table.set_rows(4);
    table
}

fn inner(rect: Rect) -> Rect {
    Rect::from_xywh(
        rect.x() + 12.0,
        rect.y() + 10.0,
        (rect.width() - 24.0).max(0.0),
        (rect.height() - 38.0).max(0.0),
    )
}

fn split_toggle(content: Rect) -> Option<Rect> {
    if content.width() < 48.0 || content.height() < 48.0 {
        None
    } else {
        Some(Rect::from_xywh(
            content.x() + 8.0,
            content.y() + 8.0,
            30.0,
            30.0,
        ))
    }
}

fn paint_toggle_button(ctx: &mut PaintCtx, rect: Rect, active: bool) {
    let theme = *ctx.theme;
    let bg = if active {
        theme.colors.accent.scale_alpha(0.2)
    } else {
        theme.colors.card_bg
    };
    ctx.scene.fill_rounded_rect(rect, theme.radius.small, bg);
    ctx.scene
        .stroke_rounded_rect(rect, theme.radius.small, 1.0, theme.colors.border);
    let color = if active {
        theme.colors.accent
    } else {
        theme.colors.dim_text
    };
    let cx = rect.center().x;
    let cy = rect.center().y;
    for i in -1..=1 {
        let bar = Rect::from_xywh(cx - 6.0, cy + i as f64 * 4.5 - 0.75, 12.0, 1.5);
        ctx.scene.fill_rounded_rect(bar, 0.75, color);
    }
}

fn field_rect(rect: Rect, height: f64) -> Rect {
    let w = (rect.width() - 80.0).clamp(220.0, 420.0);
    Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.center().y - height / 2.0 - 14.0,
        w,
        height,
    )
}

fn slider_track(theme: &Theme, rect: Rect) -> Rect {
    Rect::from_xywh(
        rect.x() + 40.0,
        rect.center().y - theme.metrics.slider.track_height / 2.0,
        (rect.width() - 80.0).max(40.0),
        theme.metrics.slider.track_height,
    )
}

fn centered_rect(rect: Rect, w: f64, h: f64, ratio: f64) -> Rect {
    Rect::from_xywh(
        rect.center().x - w / 2.0,
        rect.y() + rect.height() * ratio - h / 2.0,
        w,
        h,
    )
}

fn hint(ctx: &mut PaintCtx, rect: Rect, text: &str) {
    let theme = *ctx.theme;
    ctx.label_center(
        rect.center().x,
        rect.bottom() - 16.0,
        text,
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
}

fn centered_note(ctx: &mut PaintCtx, rect: Rect, text: &str) {
    let theme = *ctx.theme;
    ctx.label_center(
        rect.center().x,
        rect.center().y,
        text,
        theme.typography.body.size,
        weight::MEDIUM,
        theme.colors.dim_text,
    );
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Styczeń",
        2 => "Luty",
        3 => "Marzec",
        4 => "Kwiecień",
        5 => "Maj",
        6 => "Czerwiec",
        7 => "Lipiec",
        8 => "Sierpień",
        9 => "Wrzesień",
        10 => "Październik",
        11 => "Listopad",
        _ => "Grudzień",
    }
}

fn weekdays() -> Vec<String> {
    ["Pn", "Wt", "Śr", "Cz", "Pt", "So", "Nd"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery_catalog::DEMOS;
    use libluna_render::Scene;

    #[test]
    fn every_interactive_demo_accepts_clicks_and_paints() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let points = [
            rect.center(),
            Point::new(rect.x() + 20.0, rect.y() + 20.0),
            Point::new(rect.right() - 20.0, rect.bottom() - 20.0),
        ];
        for demo in DEMOS {
            if !supports(demo.name) {
                continue;
            }
            let mut state = ExampleState::default();
            for p in points {
                assert!(
                    pressed(demo.name, rect, p, &theme, &text, &mut state),
                    "{} nie przyjął kliknięcia",
                    demo.name
                );
            }
            let mut scene = Scene::new();
            let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
            assert!(
                paint(demo.name, &mut ctx, rect, &state),
                "{} nie narysował się",
                demo.name
            );
            assert!(!scene.is_empty(), "{} nie dodał nic do sceny", demo.name);
        }
    }

    #[test]
    fn every_catalog_entry_is_interactive() {
        for demo in DEMOS {
            assert!(
                supports(demo.name),
                "{} nie ma interaktywnego przykładu",
                demo.name
            );
        }
    }

    #[test]
    fn animate_advances_spinner_and_progress_only_for_animated_demos() {
        let mut state = ExampleState::default();
        let pos = state.spinner_pos;
        assert!(animate("Spinner", &mut state, 0.05));
        assert!(state.spinner_pos > pos);
        let level = state.level;
        assert!(animate("ProgressBar / LevelBar", &mut state, 0.05));
        assert!(state.level > level);
        assert!(!animate("Button", &mut state, 0.05));
    }

    #[test]
    fn notification_accept_action_and_close_work() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let note = demo_notification();
        let card = notification_demo_rect(rect, &theme);
        let rects = note.rects(card, &theme, &text);
        assert!(pressed(
            "Notification",
            rect,
            rects.actions[0].center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(!state.notification_open);
        assert!(state.last.contains("Zaakceptowano"));
        // Kliknięcie przy zamkniętym powiadomieniu przywraca je.
        assert!(pressed(
            "Notification",
            rect,
            rect.center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(state.notification_open);
    }

    #[test]
    fn scrollbar_drag_updates_value_and_release_ends_drag() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let track = scrollbar_demo_area(rect);
        let bar = scrollbar_demo_bar(&state);
        let thumb = bar.thumb_rect(track, &theme).expect("kciuk paska");
        assert!(pressed(
            "Scrollbar / Adjustment",
            rect,
            thumb.center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(state.demo_scrollbar.is_dragging());
        assert!(motion(
            "Scrollbar / Adjustment",
            rect,
            Point::new(thumb.center().x, track.bottom() - 4.0),
            &theme,
            &text,
            &mut state
        ));
        assert!(state.scroll_value > 0.8, "wartość: {}", state.scroll_value);
        released(&mut state);
        assert!(!state.demo_scrollbar.is_dragging());
    }

    #[test]
    fn flowbox_selects_clicked_cell() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let area = flow_box_area(rect);
        let mut flow = FlowBox::new(44.0);
        flow.set_count(10);
        let cell = flow.cells(area)[0].center();
        assert!(pressed("FlowBox", rect, cell, &theme, &text, &mut state));
        assert_eq!(state.flow_selected, Some(0));
    }

    #[test]
    fn preferences_rows_are_independently_interactive() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let content = preferences_demo_content(rect, &theme);
        assert!(pressed(
            "PreferencesGroup",
            rect,
            preferences_demo_row_rect(content, 0).center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(!state.toggle_on);
        assert!(pressed(
            "PreferencesGroup",
            rect,
            preferences_demo_row_rect(content, 1).center(),
            &theme,
            &text,
            &mut state
        ));
        assert_eq!(state.pref_lang, 1);
        assert!(state.last.contains("Język"));
    }

    #[test]
    fn icon_button_bell_toggles() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let cells = icon_button_demo_rects(rect);
        assert!(pressed(
            "IconButton",
            rect,
            cells[2].center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(state.icon_active);
    }

    #[test]
    fn headerbar_variants_switch_and_report_window_controls() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let rect = Rect::from_xywh(0.0, 0.0, 800.0, 300.0);
        let mut state = ExampleState::default();
        let labels = HEADER_VARIANTS;
        let segments = ViewSwitcher::new(labels).segments(header_switcher_rect(rect));
        assert!(pressed(
            "HeaderBar",
            rect,
            segments[2].center(),
            &theme,
            &text,
            &mut state
        ));
        assert_eq!(state.header_variant, 2);

        let bar = header_variant_bar(2);
        let close = bar
            .controls_layout(header_demo_rect(rect, &theme), &theme)
            .close
            .expect("kontrolka zamknięcia");
        assert!(pressed(
            "HeaderBar",
            rect,
            close.center(),
            &theme,
            &text,
            &mut state
        ));
        assert!(state.last.contains("Zamknij"));
    }
}
