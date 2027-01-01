//! Rysowanie i obsługa wejścia Luna Editor.

use libluna_core::style::weight;
use libluna_core::{
    ButtonState, Color, Event, IconTheme, Insets, KeyEvent, Point, PointerButton, Rect, Size,
    Theme, WindowEvent,
};
use libluna_i18n::LunaI18n;
use libluna_render::{Scene, TextLayout};
use libluna_widgets::{
    centered_modal, clipboard_command, hover_fill, paint_close_button, paint_glass_card,
    paint_icon_themed, paint_inner_surface, paint_modal_card, sidebar_icon, Button,
    ButtonVariant, ControlsSide, Entry, HeaderBar, IconButton, IconName, IconTile, PaintCtx,
    SearchEntry, Switch, TextClipboardCommand, TextInput, ViewSwitcher, WindowControl,
};

use crate::app::{App, PromptKind};
use crate::browser::{BrowserMode, FileBrowser};
use crate::prefs::TAB_WIDTHS;
use crate::syntax::Language;

const HEADER_BTN: f64 = 30.0;
const STATUS_H: f64 = 26.0;
const FIND_H: f64 = 40.0;
const SCROLL_STEP: f64 = 64.0;
const WORKSPACE_W: f64 = 236.0;
const WORKSPACE_ROW_H: f64 = 28.0;
const PREVIEW_H: f64 = 168.0;
const BROWSER_ROW_H: f64 = 28.0;
const CONTENT_MARGIN: f64 = 10.0;
const PANEL_GAP: f64 = 10.0;

/// Geometria okna.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub header: Rect,
    pub workspace_toggle: Rect,
    pub tabs: Rect,
    pub menu: Rect,
    pub workspace: Rect,
    pub workspace_root: Rect,
    pub workspace_folder: Rect,
    pub workspace_tree: Rect,
    pub workspace_preview: Rect,
    pub find_bar: Rect,
    pub find_entry: Rect,
    pub find_replace_entry: Rect,
    pub find_toggle: Rect,
    pub find_replace: Rect,
    pub find_replace_all: Rect,
    pub find_close: Rect,
    pub editor: Rect,
    pub status: Rect,
    /// Panel czatu AI (pusty prostokąt, gdy panel jest schowany).
    pub chat: Rect,
    pub chat_header: Rect,
    pub chat_messages: Rect,
    pub chat_input: Rect,
    pub chat_send: Rect,
    pub chat_close: Rect,
    pub chat_clear: Rect,
    pub chat_gear: Rect,
    /// Pasek selektora modelu (pod nagłówkiem panelu).
    pub chat_model: Rect,
    /// Przycisk czatu w nagłówku (0×0, gdy nie ma wtyczki AI).
    pub chat_ai: Rect,
    /// Prawa szyna ikon (wtyczki + szybkie akcje); zerowa szerokość na wąskim oknie.
    pub rail: Rect,
}

pub fn layout(
    size: Size,
    theme: &Theme,
    workspace_visible: bool,
    find_open: bool,
    replace_open: bool,
    chat_visible: bool,
    _chat_button: bool,
) -> Layout {
    let header = Rect::from_xywh(0.0, 0.0, size.width, theme.metrics.headerbar.height);
    let status = Rect::from_xywh(0.0, size.height - STATUS_H, size.width, STATUS_H);
    let rail = crate::rail::rect(size, header.bottom(), status.y());
    let header_content = HeaderBar::new()
        .controls(ControlsSide::Right)
        .controls_layout(header, theme)
        .content;
    let workspace_toggle = Rect::from_xywh(
        header_content.x(),
        header.center().y - HEADER_BTN / 2.0,
        HEADER_BTN,
        HEADER_BTN,
    );
    let menu = Rect::from_xywh(
        header_content.right() - HEADER_BTN,
        header.center().y - HEADER_BTN / 2.0,
        HEADER_BTN,
        HEADER_BTN,
    );
    let chat_ai = Rect::from_xywh(menu.x(), menu.y(), 0.0, 0.0);
    // Ikona czatu jest teraz kafelkiem prawej szyny (wtyczki), nie w nagłówku.
    let tabs_right = menu.x() - 8.0;
    let tabs = Rect::from_xywh(
        workspace_toggle.right() + 6.0,
        header.center().y - theme.metrics.tabs.height / 2.0,
        (tabs_right - (workspace_toggle.right() + 6.0)).max(40.0),
        theme.metrics.tabs.height,
    );

    let content_top = header.bottom() + CONTENT_MARGIN;
    let content_bottom = (status.y() - CONTENT_MARGIN).max(content_top);
    let workspace_w = if workspace_visible {
        WORKSPACE_W.min((size.width * 0.30).max(170.0))
    } else {
        0.0
    };
    // Panel projektu jest pełnowysokościowym menu bocznym (jak w Plikach).
    let workspace = Rect::from_xywh(
        0.0,
        header.bottom(),
        workspace_w,
        (status.y() - header.bottom()).max(0.0),
    );
    let workspace_root = Rect::from_xywh(
        workspace.x() + 10.0,
        workspace.y() + 10.0,
        (workspace.width() - 20.0 - HEADER_BTN - 6.0).max(0.0),
        26.0,
    );
    let folder_button = Rect::from_xywh(
        workspace.right() - 10.0 - HEADER_BTN,
        workspace.y() + 10.0,
        HEADER_BTN,
        26.0,
    );
    let workspace_preview = Rect::from_xywh(
        workspace.x() + 8.0,
        (workspace.bottom() - PREVIEW_H - 8.0).max(workspace.y() + 46.0),
        (workspace.width() - 16.0).max(0.0),
        PREVIEW_H,
    );
    let workspace_tree = Rect::from_xywh(
        workspace.x() + 6.0,
        workspace_root.bottom() + 8.0,
        (workspace.width() - 12.0).max(0.0),
        (workspace_preview.y() - 8.0 - (workspace_root.bottom() + 8.0)).max(0.0),
    );

    // Karty treści: panel projektu, edytor i czat mają wspólne marginesy okna.
    let chat_w = if chat_visible {
        crate::chat::panel_width(size)
    } else {
        0.0
    };
    let chat_x = size.width - rail.width() - chat_w - CONTENT_MARGIN;
    let content_right = if chat_visible {
        chat_x - PANEL_GAP
    } else {
        size.width - rail.width() - CONTENT_MARGIN
    };
    let editor_left = if workspace_visible {
        workspace.right() + PANEL_GAP
    } else {
        CONTENT_MARGIN
    };
    let editor_full = Rect::from_xywh(
        editor_left,
        content_top,
        (content_right - editor_left).max(0.0),
        (content_bottom - content_top).max(0.0),
    );
    let find_rows = if find_open && replace_open { 2.0 } else { 1.0 };
    let find_bar = Rect::from_xywh(
        editor_full.x(),
        editor_full.y(),
        editor_full.width(),
        if find_open { FIND_H * find_rows } else { 0.0 },
    );
    let find_close = Rect::from_xywh(
        find_bar.right() - 10.0 - 28.0,
        find_bar.y() + FIND_H / 2.0 - 14.0,
        28.0,
        28.0,
    );
    let find_toggle = Rect::from_xywh(
        find_close.x() - 6.0 - 82.0,
        find_bar.y() + (FIND_H - 26.0) / 2.0,
        82.0,
        26.0,
    );
    let find_entry = Rect::from_xywh(
        find_bar.x() + 12.0,
        find_bar.y() + 4.0,
        (find_toggle.x() - 10.0 - 64.0 - (find_bar.x() + 12.0)).max(40.0),
        (FIND_H - 8.0).max(20.0),
    );
    let find_replace = Rect::from_xywh(
        find_bar.right() - 10.0 - 124.0 - 8.0 - 104.0,
        find_bar.y() + FIND_H + (FIND_H - 28.0) / 2.0,
        104.0,
        28.0,
    );
    let find_replace_all = Rect::from_xywh(
        find_bar.right() - 10.0 - 124.0,
        find_bar.y() + FIND_H + (FIND_H - 28.0) / 2.0,
        124.0,
        28.0,
    );
    let find_replace_entry = Rect::from_xywh(
        find_bar.x() + 12.0,
        find_bar.y() + FIND_H + 4.0,
        (find_replace.x() - 8.0 - (find_bar.x() + 12.0)).max(40.0),
        (FIND_H - 8.0).max(20.0),
    );

    let editor_top = if find_open {
        find_bar.bottom() + 8.0
    } else {
        editor_full.y()
    };
    let editor = Rect::from_xywh(
        editor_full.x(),
        editor_top,
        editor_full.width(),
        (editor_full.bottom() - editor_top).max(0.0),
    );

    let chat = Rect::from_xywh(
        chat_x,
        content_top,
        chat_w,
        (content_bottom - content_top).max(0.0),
    );
    let chat_card = chat.deflate(Insets::splat(10.0));
    let chat_pad = crate::chat::padding();
    let chat_close = Rect::from_xywh(chat_card.right() - 26.0, chat_card.y(), 26.0, 26.0);
    let chat_gear = Rect::from_xywh(chat_close.x() - 4.0 - 26.0, chat_card.y(), 26.0, 26.0);
    let chat_clear = Rect::from_xywh(chat_gear.x() - 6.0 - 58.0, chat_card.y(), 58.0, 26.0);
    let chat_header = Rect::from_xywh(
        chat_card.x() + chat_pad,
        chat_card.y(),
        (chat_clear.x() - 6.0 - (chat_card.x() + chat_pad)).max(0.0),
        26.0,
    );
    let chat_model = Rect::from_xywh(
        chat_card.x() + chat_pad,
        chat_card.y() + 32.0,
        (chat_card.width() - 2.0 * chat_pad).max(0.0),
        26.0,
    );
    let input_h = crate::chat::input_height();
    let chat_send = Rect::from_xywh(
        chat_card.right() - chat_pad - 74.0,
        chat_card.bottom() - chat_pad - input_h,
        74.0,
        input_h,
    );
    let chat_input = Rect::from_xywh(
        chat_card.x() + chat_pad,
        chat_send.y(),
        (chat_send.x() - 8.0 - (chat_card.x() + chat_pad)).max(0.0),
        input_h,
    );
    let chat_messages = Rect::from_xywh(
        chat_card.x(),
        chat_model.bottom() + 6.0,
        chat_card.width(),
        (chat_input.y() - 26.0 - (chat_model.bottom() + 6.0)).max(0.0),
    );

    Layout {
        header,
        workspace_toggle,
        tabs,
        menu,
        workspace,
        workspace_root,
        workspace_folder: folder_button,
        workspace_tree,
        workspace_preview,
        find_bar,
        find_entry,
        find_replace_entry,
        find_toggle,
        find_replace,
        find_replace_all,
        find_close,
        editor,
        status,
        chat,
        chat_header,
        chat_messages,
        chat_input,
        chat_send,
        chat_close,
        chat_clear,
        chat_gear,
        chat_model,
        chat_ai,
        rail,
    }
}

pub fn paint(app: &mut App, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
    let chat_button = crate::chat::available(app);
    let lay = layout(
        size,
        theme,
        app.workspace.visible,
        app.find.is_some(),
        app.find.as_ref().is_some_and(|find| find.replace_open),
        app.chat.visible && chat_button,
        chat_button,
    );
    let mut ctx = PaintCtx::new(scene, theme, text);
    let colors = theme.colors;
    ctx.scene.fill_rect(Rect::from_size(size), colors.window_bg);

    HeaderBar::new()
        .controls(ControlsSide::Right)
        .paint(&mut ctx, lay.header, app.hover_control);

    paint_header_button(
        &mut ctx,
        lay.workspace_toggle,
        app.hover_workspace_toggle,
        false,
    );
    sidebar_icon(
        &mut ctx,
        colors.text,
        lay.workspace_toggle,
        app.workspace.visible,
    );

    app.tabs.paint(&mut ctx, lay.tabs);

    paint_header_button(&mut ctx, lay.menu, app.hover_menu, app.menu_open);
    paint_icon_themed(
        &mut ctx,
        IconName::Menu,
        lay.menu.deflate(Insets::splat(6.0)),
        colors.text,
        IconTheme::Monochrome,
    );

    if lay.chat_ai.width() > 0.0 {
        paint_header_button(
            &mut ctx,
            lay.chat_ai,
            app.hover_chat_toggle,
            app.chat.visible,
        );
        paint_icon_themed(
            &mut ctx,
            IconName::Chat,
            lay.chat_ai.deflate(Insets::splat(7.0)),
            if app.chat.visible {
                colors.accent
            } else {
                colors.text
            },
            IconTheme::Monochrome,
        );
    }

    if app.workspace.visible {
        paint_workspace(app, &mut ctx, &lay);
    }
    if app.find.is_some() {
        paint_find_bar(app, &mut ctx, &lay);
    }
    // Edytor jako zaokrąglona karta na wspólnym tle okna.
    paint_glass_card(&mut ctx, lay.editor, theme.radius.large);
    ctx.scene.push_clip_rounded(lay.editor, theme.radius.large);
    app.view_mut().paint(&mut ctx, lay.editor);
    ctx.scene.pop_clip();
    ctx.scene
        .stroke_rounded_rect(lay.editor, theme.radius.large, 1.0, colors.border);
    paint_status(app, &mut ctx, &lay);
    crate::chat::paint(app, &mut ctx, &lay);
    crate::rail::paint(app, &mut ctx, lay.rail, size);

    if app.browser.is_some() {
        paint_browser(app, &mut ctx, size);
    }
    if app.prompt.is_some() {
        paint_prompt(app, &mut ctx, size);
    }
    if app.goto.is_some() {
        paint_goto(app, &mut ctx, size);
    }
    if app.settings_open {
        paint_settings(app, &mut ctx, size);
    }
    crate::plugin_ui::paint(app, &mut ctx, size);

    // Menu muszą być nad panelami wtyczek/ustawień — inaczej giną pod nimi
    // i wyglądają jak „pozostałość” po zamkniętym formularzu.
    if app.menu_open {
        if let Some(panel) = menu_panel(app, &lay, size, theme, text) {
            app.menu.paint(&mut ctx, panel);
        }
    }
    if let Some(tree) = &app.tree_menu {
        let width = tree.menu.width(text, theme);
        let panel = tree
            .menu
            .place(tree.anchor, width, Rect::from_size(size), theme);
        tree.menu.paint(&mut ctx, panel);
    }
    if let Some(menu) = &app.editor_menu {
        let width = menu.menu.width(text, theme);
        let panel = menu
            .menu
            .place(menu.anchor, width, Rect::from_size(size), theme);
        menu.menu.paint(&mut ctx, panel);
    }
    crate::rail::paint_menu(app, &mut ctx, size);

    if let Some(confirm) = &app.confirm {
        confirm.dialog.paint(&mut ctx, size);
    }
    if let Some((_, dialog)) = &app.pending_delete {
        dialog.paint(&mut ctx, size);
    }
    if let Some((_, dialog)) = &app.overwrite {
        dialog.paint(&mut ctx, size);
    }
    if let Some(error) = &app.error {
        error.paint(&mut ctx, size);
    }

    // Paleta historii schowka rysowana nad edytorem (Ctrl+Shift+V).
    if let Some(panel) = paste_panel(app, &lay, theme, text) {
        if let Some(menu) = &app.paste_menu {
            menu.paint(&mut ctx, panel);
        }
    }
}

fn paint_header_button(ctx: &mut PaintCtx, rect: Rect, hover: bool, active: bool) {
    if hover || active {
        ctx.scene
            .fill_rounded_rect(rect, ctx.theme.radius.small, ctx.theme.colors.shade);
    }
}

fn paint_workspace(app: &App, ctx: &mut PaintCtx, lay: &Layout) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let glass = theme.glass > 0.01;
    let fill = if glass {
        colors.sidebar_bg
    } else {
        colors.sidebar_bg.lerp(colors.window_bg, 0.28)
    };
    ctx.scene.fill_rect(lay.workspace, fill);
    ctx.scene.fill_rect(
        Rect::from_xywh(
            lay.workspace.right() - 1.0,
            lay.workspace.y(),
            1.0,
            lay.workspace.height(),
        ),
        colors.border.scale_alpha(0.8),
    );
    if glass {
        ctx.scene.fill_rect(
            Rect::from_xywh(
                lay.workspace.right() - 2.0,
                lay.workspace.y(),
                1.0,
                lay.workspace.height(),
            ),
            Color::WHITE.with_alpha(0.05 * theme.glass),
        );
    }

    let tile = Rect::from_xywh(lay.workspace_root.x(), lay.workspace_root.y(), 26.0, 26.0);
    IconTile::new(IconName::Folder).accent().paint(ctx, tile);
    let root = elide(
        ctx,
        &app.workspace.root_name(),
        (lay.workspace_root.width() - 34.0).max(0.0),
        theme.typography.body.size,
    );
    ctx.label_left(
        tile.right() + 8.0,
        lay.workspace_root.center().y,
        &root,
        theme.typography.body.size,
        weight::MEDIUM,
        colors.text,
    );
    let folder_hover = app
        .pointer
        .is_some_and(|p| lay.workspace_folder.contains(p));
    let mut folder = IconButton::new(IconName::Files);
    folder.set_hovered(folder_hover);
    folder.paint(ctx, lay.workspace_folder);

    let row_h = WORKSPACE_ROW_H;
    ctx.scene.push_clip(lay.workspace_tree);
    let offset = app.workspace.scroll;
    for (index, row) in app.workspace.rows.iter().enumerate() {
        let y = lay.workspace_tree.y() + index as f64 * row_h - offset;
        if y + row_h < lay.workspace_tree.y() || y > lay.workspace_tree.bottom() {
            continue;
        }
        let rect = row_rect(lay, offset, index);
        let pill = Rect::from_xywh(
            rect.x() + 2.0,
            rect.y() + 1.0,
            (rect.width() - 4.0).max(0.0),
            (rect.height() - 2.0).max(0.0),
        );
        let selected = app.workspace.selected.as_ref() == Some(&row.path);
        if selected {
            ctx.scene
                .fill_rounded_rect(pill, theme.radius.medium, colors.accent);
        } else if app.hover_workspace_row == Some(index) {
            ctx.scene
                .fill_rounded_rect(pill, theme.radius.medium, hover_fill(&theme));
        }
        let x = rect.x() + 10.0 + row.depth as f64 * 12.0;
        let icon = if row.is_dir {
            IconName::Files
        } else {
            file_icon(&row.name)
        };
        paint_icon_themed(
            ctx,
            icon,
            Rect::from_xywh(x, y + 6.0, 16.0, 16.0),
            if selected {
                colors.accent_fg
            } else if row.is_dir {
                colors.text
            } else {
                colors.dim_text
            },
            IconTheme::Monochrome,
        );
        let name = elide(
            ctx,
            &row.name,
            (rect.right() - x - 26.0).max(20.0),
            theme.typography.body.size,
        );
        ctx.label_left(
            x + 22.0,
            y + row_h / 2.0,
            &name,
            theme.typography.body.size,
            if selected || row.is_dir {
                weight::MEDIUM
            } else {
                weight::NORMAL
            },
            if selected {
                colors.accent_fg
            } else {
                colors.text
            },
        );
    }
    ctx.scene.pop_clip();

    paint_preview(app, ctx, lay);
}

fn row_rect(lay: &Layout, scroll: f64, index: usize) -> Rect {
    let y = lay.workspace_tree.y() + index as f64 * WORKSPACE_ROW_H - scroll;
    Rect::from_xywh(
        lay.workspace_tree.x() + 4.0,
        y,
        (lay.workspace_tree.width() - 8.0).max(0.0),
        WORKSPACE_ROW_H,
    )
}

/// Prostokąt wiersza drzewa — używany też przez podgląd w `editor-render`.
pub fn workspace_row_anchor(app: &App, lay: &Layout, index: usize) -> Option<Rect> {
    (index < app.workspace.rows.len()).then(|| row_rect(lay, app.workspace.scroll, index))
}

fn preview_open_rect(card: Rect) -> Rect {
    Rect::from_xywh(card.right() - 96.0, card.bottom() - 40.0, 84.0, 28.0)
}

fn paint_preview(app: &App, ctx: &mut PaintCtx, lay: &Layout) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let card = lay.workspace_preview;
    paint_inner_surface(ctx, card, theme.radius.medium);
    let Some(preview) = &app.workspace.preview else {
        ctx.label_center(
            card.center().x,
            card.center().y,
            &app.tr("Select a file to preview"),
            theme.typography.caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
        return;
    };
    let x = card.x() + 12.0;
    let mut y = card.y() + 20.0;
    let name = elide(
        ctx,
        &preview.name,
        (card.width() - 24.0).max(0.0),
        theme.typography.body.size,
    );
    ctx.label_left(
        x,
        y,
        &name,
        theme.typography.body.size,
        weight::MEDIUM,
        colors.text,
    );
    y += 18.0;
    let meta = if preview.is_dir {
        app.tr("Folder")
    } else {
        format!("{} · {}", preview.size_label(), preview.language.name())
    };
    ctx.label_left(
        x,
        y,
        &meta,
        theme.typography.caption.size,
        weight::NORMAL,
        colors.dim_text,
    );
    y += 16.0;
    if let Some(error) = &preview.error {
        ctx.label_left(
            x,
            y,
            error,
            theme.typography.caption.size,
            weight::NORMAL,
            colors.warning,
        );
    } else {
        for line in &preview.lines {
            let line = elide(
                ctx,
                line,
                (card.width() - 24.0).max(0.0),
                theme.typography.caption.size,
            );
            ctx.label_left(
                x,
                y,
                &line,
                theme.typography.caption.size,
                weight::NORMAL,
                colors.dim_text,
            );
            y += theme.typography.caption.line_height;
            if y > card.bottom() - 34.0 {
                break;
            }
        }
    }
    if !preview.is_dir {
        let button = preview_open_rect(card);
        let mut action = Button::new(app.tr("Open"));
        action.set_hovered(app.hover_workspace_open);
        action.paint(ctx, button);
    }
}

fn paint_find_bar(app: &App, ctx: &mut PaintCtx, lay: &Layout) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    paint_glass_card(ctx, lay.find_bar, theme.radius.medium);
    let pointer = app.pointer;
    if let Some(find) = &app.find {
        find.entry.paint(ctx, lay.find_entry);
        let count = if find.matches.is_empty() {
            if find.entry.is_empty() {
                String::new()
            } else {
                app.tr("No matches")
            }
        } else {
            format!("{}/{}", find.index + 1, find.matches.len())
        };
        if !count.is_empty() {
            ctx.label_right(
                lay.find_toggle.x() - 10.0,
                lay.find_bar.y() + FIND_H / 2.0,
                &count,
                theme.typography.caption.size,
                weight::NORMAL,
                colors.dim_text,
            );
        }
        let mut toggle = Button::new(app.tr("Replace")).variant(ButtonVariant::Flat);
        toggle.set_pressed(find.replace_open);
        toggle.set_hovered(pointer.is_some_and(|p| lay.find_toggle.contains(p)));
        toggle.paint(ctx, lay.find_toggle);
        if find.replace_open {
            find.replace.paint(ctx, lay.find_replace_entry);
            let has_matches = !find.matches.is_empty();
            let mut replace = Button::new(app.tr("Replace")).enabled(has_matches);
            replace.set_hovered(pointer.is_some_and(|p| lay.find_replace.contains(p)));
            replace.paint(ctx, lay.find_replace);
            let mut replace_all = Button::new(app.tr("Replace All")).enabled(has_matches);
            replace_all.set_hovered(pointer.is_some_and(|p| lay.find_replace_all.contains(p)));
            replace_all.paint(ctx, lay.find_replace_all);
        }
    }
    let close_hover = pointer.is_some_and(|p| lay.find_close.contains(p));
    let mut close = IconButton::new(IconName::Close);
    close.set_hovered(close_hover);
    close.paint(ctx, lay.find_close);
}

fn paint_status(app: &App, ctx: &mut PaintCtx, lay: &Layout) {
    let theme = *ctx.theme;
    let colors = theme.colors;
    let caption = theme.typography.caption;
    let pad = theme.spacing.md.min((lay.status.width() * 0.04).max(8.0));
    // Pasek statusu: tło odcina go od treści, a separatorzy oddzielają wartości.
    ctx.scene.fill_rect(lay.status, colors.shade);
    ctx.scene.fill_rect(
        Rect::from_xywh(lay.status.x(), lay.status.y(), lay.status.width(), 1.0),
        colors.border,
    );
    let mut left = app.file_label();
    if app.dirty() {
        left.push_str("  ●");
    }
    if let Some(status) = &app.status {
        left.push_str("  ·  ");
        left.push_str(status);
    }
    let left = elide(
        ctx,
        &left,
        (lay.status.width() - 2.0 * pad) * 0.55,
        caption.size,
    );
    ctx.label_left(
        lay.status.x() + pad,
        lay.status.center().y,
        &left,
        caption.size,
        weight::NORMAL,
        colors.dim_text,
    );

    let (line, column) = app.view().line_col();
    let position = format!("{} {}, {} {}", app.tr("Ln"), line, app.tr("Col"), column);
    let mut right = lay.status.right() - pad;
    let mut first = true;
    for value in ["UTF-8", app.line_ending().label()] {
        let width = ctx.measure(value, caption.size, weight::NORMAL);
        if !first {
            ctx.scene.fill_rect(
                Rect::from_xywh(right + 8.0, lay.status.center().y - 6.0, 1.0, 12.0),
                colors.border,
            );
        }
        ctx.label_right(
            right,
            lay.status.center().y,
            value,
            caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
        right -= width + 16.0;
        first = false;
    }
    let width = ctx.measure(&position, caption.size, weight::NORMAL);
    ctx.scene.fill_rect(
        Rect::from_xywh(right + 8.0, lay.status.center().y - 6.0, 1.0, 12.0),
        colors.border,
    );
    ctx.label_right(
        right,
        lay.status.center().y,
        &position,
        caption.size,
        weight::NORMAL,
        colors.dim_text,
    );
    right -= width + 20.0;
    ctx.scene.fill_rect(
        Rect::from_xywh(right + 10.0, lay.status.center().y - 6.0, 1.0, 12.0),
        colors.border,
    );
    ctx.label_right(
        right,
        lay.status.center().y,
        app.language().name(),
        caption.size,
        weight::NORMAL,
        colors.text,
    );
}

// ── Wbudowany manager plików ───────────────────────────────────────────────

struct BrowserLayout {
    card: Rect,
    close: Rect,
    up: Rect,
    path: Rect,
    places: Rect,
    list: Rect,
    filename: Rect,
    error: Rect,
    cancel: Rect,
    action: Rect,
}

fn browser_layout(size: Size) -> BrowserLayout {
    let width = (size.width - 80.0).clamp(520.0, 840.0);
    let height = (size.height - 70.0).clamp(360.0, 580.0);
    let card = centered_modal(size, width, height);
    let pad = 20.0;
    let close = Rect::from_xywh(card.right() - pad - 28.0, card.y() + 20.0, 28.0, 28.0);
    let up = Rect::from_xywh(card.x() + pad, card.y() + 70.0, 32.0, 32.0);
    let path = Rect::from_xywh(
        up.right() + 8.0,
        up.y(),
        (card.right() - pad - (up.right() + 8.0)).max(40.0),
        32.0,
    );
    let filename_h = 36.0;
    let action_w = 136.0;
    let filename = Rect::from_xywh(
        card.x() + pad,
        card.bottom() - pad - filename_h,
        (card.width() - 2.0 * pad - action_w - 104.0).max(100.0),
        filename_h,
    );
    let error = Rect::from_xywh(
        filename.x(),
        filename.y() - 20.0,
        card.width() - 2.0 * pad,
        16.0,
    );
    let action = Rect::from_xywh(
        card.right() - pad - action_w,
        filename.y(),
        action_w,
        filename_h,
    );
    let cancel = Rect::from_xywh(action.x() - 8.0 - 100.0, action.y(), 100.0, filename_h);
    let top = up.bottom() + 12.0;
    let bottom = (error.y() - 10.0).max(top);
    let places_surface = Rect::from_xywh(
        card.x() + pad,
        top,
        (card.width() * 0.24).clamp(120.0, 170.0),
        (bottom - top).max(0.0),
    );
    let places = places_surface.deflate(Insets::splat(8.0));
    let list_surface = Rect::from_xywh(
        places_surface.right() + 10.0,
        top,
        (card.right() - pad - (places_surface.right() + 10.0)).max(0.0),
        places_surface.height(),
    );
    let list = list_surface.deflate(Insets::splat(8.0));
    BrowserLayout {
        card,
        close,
        up,
        path,
        places,
        list,
        filename,
        error,
        cancel,
        action,
    }
}

fn paint_browser(app: &App, ctx: &mut PaintCtx, size: Size) {
    let Some(browser) = &app.browser else {
        return;
    };
    let theme = *ctx.theme;
    let colors = theme.colors;
    let lay = browser_layout(size);
    let pointer = app.pointer;
    let hovered = |rect: Rect| pointer.is_some_and(|p| rect.contains(p));
    paint_modal_card(ctx, size, lay.card.width(), lay.card.height());

    let tile = Rect::from_xywh(lay.card.x() + 20.0, lay.card.y() + 18.0, 36.0, 36.0);
    IconTile::new(IconName::Folder).accent().paint(ctx, tile);
    ctx.label_left_fit(
        tile.right() + 12.0,
        tile.center().y,
        &browser.title(),
        theme.typography.heading.size,
        weight::BOLD,
        colors.text,
        (lay.close.x() - 10.0 - tile.right() - 12.0).max(0.0),
    );
    paint_close_button(ctx, lay.close, hovered(lay.close));

    let mut up = IconButton::new(IconName::ChevronLeft);
    up.set_hovered(hovered(lay.up));
    up.paint(ctx, lay.up);
    paint_inner_surface(ctx, lay.path, theme.radius.medium);
    let dir = elide(
        ctx,
        &browser.dir.display().to_string(),
        (lay.path.width() - 20.0).max(0.0),
        theme.typography.caption.size,
    );
    ctx.label_left(
        lay.path.x() + 10.0,
        lay.path.center().y,
        &dir,
        theme.typography.caption.size,
        weight::NORMAL,
        colors.dim_text,
    );

    let places_surface = Rect::from_xywh(
        lay.places.x() - 8.0,
        lay.places.y() - 8.0,
        lay.places.width() + 16.0,
        lay.places.height() + 16.0,
    );
    paint_inner_surface(ctx, places_surface, theme.radius.medium);
    let list_surface = Rect::from_xywh(
        lay.list.x() - 8.0,
        lay.list.y() - 8.0,
        lay.list.width() + 16.0,
        lay.list.height() + 16.0,
    );
    paint_inner_surface(ctx, list_surface, theme.radius.medium);

    // Miejsca XDG.
    let mut y = lay.places.y();
    for (name, path) in crate::browser::places(&app.i18n().borrow()) {
        let rect = Rect::from_xywh(lay.places.x(), y, lay.places.width(), 26.0);
        if browser.dir == path {
            ctx.scene
                .fill_rounded_rect(rect, theme.radius.small, colors.accent.scale_alpha(0.16));
            ctx.scene.stroke_rounded_rect(
                rect,
                theme.radius.small,
                1.0,
                colors.accent.scale_alpha(0.45),
            );
        } else if hovered(rect) {
            ctx.scene
                .fill_rounded_rect(rect, theme.radius.small, hover_fill(&theme));
        }
        ctx.label_left_fit(
            rect.x() + 8.0,
            rect.center().y,
            &name,
            theme.typography.caption.size,
            weight::NORMAL,
            colors.text,
            (rect.width() - 16.0).max(0.0),
        );
        y += 28.0;
    }

    // Lista plików.
    ctx.scene.push_clip(lay.list);
    let offset = browser.scroll;
    for (index, entry) in browser.entries.iter().enumerate() {
        let row_y = lay.list.y() + 2.0 + index as f64 * BROWSER_ROW_H - offset;
        if row_y + BROWSER_ROW_H < lay.list.y() || row_y > lay.list.bottom() {
            continue;
        }
        let rect = Rect::from_xywh(
            lay.list.x() + 2.0,
            row_y,
            lay.list.width() - 4.0,
            BROWSER_ROW_H,
        );
        if browser.selected == Some(index) {
            ctx.scene
                .fill_rounded_rect(rect, theme.radius.small, colors.accent.scale_alpha(0.16));
            ctx.scene.stroke_rounded_rect(
                rect,
                theme.radius.small,
                1.0,
                colors.accent.scale_alpha(0.45),
            );
        } else if hovered(rect) {
            ctx.scene
                .fill_rounded_rect(rect, theme.radius.small, hover_fill(&theme));
        }
        let icon = if entry.is_dir {
            IconName::Files
        } else {
            file_icon(&entry.name)
        };
        paint_icon_themed(
            ctx,
            icon,
            Rect::from_xywh(rect.x() + 8.0, row_y + 6.0, 16.0, 16.0),
            if entry.is_dir {
                colors.accent
            } else {
                colors.dim_text
            },
            IconTheme::Monochrome,
        );
        let name = elide(
            ctx,
            &entry.name,
            rect.width() - 36.0,
            theme.typography.body.size,
        );
        ctx.label_left(
            rect.x() + 30.0,
            rect.center().y,
            &name,
            theme.typography.body.size,
            weight::NORMAL,
            colors.text,
        );
    }
    ctx.scene.pop_clip();

    if browser.mode != BrowserMode::Folder {
        let focused = browser.filename.is_focused();
        let mut entry = browser.filename.clone();
        entry.set_focused(focused);
        entry.paint(ctx, lay.filename);
    } else {
        ctx.label_left(
            lay.filename.x(),
            lay.filename.center().y,
            &elide(
                ctx,
                &browser.dir.display().to_string(),
                lay.filename.width(),
                theme.typography.caption.size,
            ),
            theme.typography.caption.size,
            weight::NORMAL,
            colors.dim_text,
        );
    }
    if let Some(error) = &browser.error {
        ctx.label_left_fit(
            lay.error.x(),
            lay.error.center().y,
            error,
            theme.typography.caption.size,
            weight::NORMAL,
            colors.warning,
            lay.error.width(),
        );
    }
    let mut action = Button::new(browser.action_label()).variant(ButtonVariant::Suggested);
    action.set_hovered(hovered(lay.action));
    action.paint(ctx, lay.action);
    let mut cancel = Button::new(app.tr("Cancel"));
    cancel.set_hovered(hovered(lay.cancel));
    cancel.paint(ctx, lay.cancel);
}

// ── Okno nazwy w panelu projektu ────────────────────────────────────────────

const PROMPT_W: f64 = 480.0;
const PROMPT_H: f64 = 214.0;
const GOTO_W: f64 = 460.0;
const GOTO_H: f64 = 214.0;

struct PromptLayout {
    card: Rect,
    tile: Rect,
    close: Rect,
    title: Rect,
    hint: Rect,
    entry: Rect,
    error: Rect,
    submit: Rect,
    cancel: Rect,
}

fn prompt_layout(
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    label: &str,
    i18n: &LunaI18n,
) -> PromptLayout {
    let card = centered_modal(size, PROMPT_W, PROMPT_H);
    let pad = 22.0;
    let tile = Rect::from_xywh(card.x() + pad, card.y() + 20.0, 36.0, 36.0);
    let close = Rect::from_xywh(card.right() - pad - 28.0, card.y() + 22.0, 28.0, 28.0);
    let title_x = tile.right() + 12.0;
    let title = Rect::from_xywh(
        title_x,
        tile.center().y - 13.0,
        (close.x() - 10.0 - title_x).max(0.0),
        26.0,
    );
    let hint = Rect::from_xywh(
        card.x() + pad,
        tile.bottom() + 10.0,
        card.width() - 2.0 * pad,
        18.0,
    );
    let entry = Rect::from_xywh(
        card.x() + pad,
        hint.bottom() + 8.0,
        card.width() - 2.0 * pad,
        36.0,
    );
    let error = Rect::from_xywh(
        card.x() + pad,
        entry.bottom() + 6.0,
        card.width() - 2.0 * pad,
        16.0,
    );
    let button_h = theme.metrics.button.height;
    let submit_w = Button::new(label).width(text, theme).max(96.0);
    let submit = Rect::from_xywh(
        card.right() - pad - submit_w,
        card.bottom() - 18.0 - button_h,
        submit_w,
        button_h,
    );
    let cancel_w = Button::new(i18n.tr("Cancel")).width(text, theme).max(88.0);
    let cancel = Rect::from_xywh(submit.x() - 8.0 - cancel_w, submit.y(), cancel_w, button_h);
    PromptLayout {
        card,
        tile,
        close,
        title,
        hint,
        entry,
        error,
        submit,
        cancel,
    }
}

fn paint_prompt(app: &App, ctx: &mut PaintCtx, size: Size) {
    let Some(prompt) = &app.prompt else {
        return;
    };
    let theme = *ctx.theme;
    let label = prompt.kind.submit_label(app);
    let lay = prompt_layout(size, &theme, ctx.text, &label, &app.i18n().borrow());
    paint_modal_card(ctx, size, PROMPT_W, PROMPT_H);
    let icon = match prompt.kind {
        PromptKind::NewFile => IconName::Document,
        PromptKind::NewFolder => IconName::Folder,
        PromptKind::Rename => IconName::Edit,
    };
    IconTile::new(icon).accent().paint(ctx, lay.tile);
    ctx.label_left_fit(
        lay.title.x(),
        lay.title.center().y,
        &prompt.kind.title(app),
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
        lay.title.width(),
    );
    paint_close_button(
        ctx,
        lay.close,
        app.pointer.is_some_and(|p| lay.close.contains(p)),
    );
    let dir = if prompt.kind == PromptKind::Rename {
        prompt.target.parent()
    } else {
        Some(prompt.target.as_path())
    };
    let hint = dir
        .map(|dir| format!("{} · {}", app.tr("Folder"), dir.display()))
        .unwrap_or_default();
    ctx.label_left(
        lay.hint.x(),
        lay.hint.center().y,
        &elide(ctx, &hint, lay.hint.width(), theme.typography.caption.size),
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    prompt.entry.paint(ctx, lay.entry);
    if let Some(error) = &prompt.error {
        ctx.label_left(
            lay.error.x(),
            lay.error.center().y,
            &elide(ctx, error, lay.error.width(), theme.typography.caption.size),
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.warning,
        );
    }
    let pointer = app.pointer;
    let mut submit = Button::new(label).variant(ButtonVariant::Suggested);
    submit.set_hovered(pointer.is_some_and(|p| lay.submit.contains(p)));
    submit.paint(ctx, lay.submit);
    let mut cancel = Button::new(app.tr("Cancel"));
    cancel.set_hovered(pointer.is_some_and(|p| lay.cancel.contains(p)));
    cancel.paint(ctx, lay.cancel);
}

// ── Ustawienia programu ─────────────────────────────────────────────

const SETTINGS_ROWS: usize = 6;
const SETTINGS_ROW_H: f64 = 40.0;
const SETTINGS_HEIGHT: f64 = 420.0;

/// Trafienie w oknie Ustawień.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsHit {
    Close,
    TabWidth(usize),
    AutoIndent,
    ShowHidden,
    SkipBuild,
    ShowWorkspace,
    Autosave,
}

const SETTINGS_W: f64 = 540.0;

struct SettingsLayout {
    card: Rect,
    close: Rect,
    group: Rect,
    rows: [Rect; SETTINGS_ROWS],
    tab_width: Rect,
    auto_indent: Rect,
    show_hidden: Rect,
    skip_build: Rect,
    show_workspace: Rect,
    autosave: Rect,
    done: Rect,
}

fn settings_layout(size: Size, theme: &Theme, _i18n: &LunaI18n) -> SettingsLayout {
    let card = centered_modal(size, SETTINGS_W, SETTINGS_HEIGHT);
    let pad = 22.0;
    let close = Rect::from_xywh(card.right() - pad - 28.0, card.y() + 22.0, 28.0, 28.0);
    let group_top = card.y() + 76.0;
    let inner = Rect::from_xywh(
        card.x() + pad,
        group_top,
        card.width() - 2.0 * pad,
        SETTINGS_ROWS as f64 * SETTINGS_ROW_H,
    );
    let rows: [Rect; SETTINGS_ROWS] = std::array::from_fn(|index| {
        Rect::from_xywh(
            inner.x(),
            inner.y() + index as f64 * SETTINGS_ROW_H,
            inner.width(),
            SETTINGS_ROW_H,
        )
    });
    let seg_w = 180.0_f64.min(inner.width() * 0.5);
    let tab_width = Rect::from_xywh(
        inner.right() - pad + 8.0 - seg_w,
        rows[0].center().y - 15.0,
        seg_w,
        30.0,
    );
    let toggle = theme.metrics.switch;
    let switch_rect = |row: Rect| {
        Rect::from_xywh(
            inner.right() - 10.0 - toggle.width,
            row.center().y - toggle.height / 2.0,
            toggle.width,
            toggle.height,
        )
    };
    let button_h = theme.metrics.button.height;
    let done = Rect::from_xywh(
        card.right() - pad - 120.0,
        card.bottom() - 18.0 - button_h,
        120.0,
        button_h,
    );
    SettingsLayout {
        card,
        close,
        group: inner,
        rows,
        tab_width,
        auto_indent: switch_rect(rows[1]),
        show_hidden: switch_rect(rows[2]),
        skip_build: switch_rect(rows[3]),
        show_workspace: switch_rect(rows[4]),
        autosave: switch_rect(rows[5]),
        done,
    }
}

fn paint_settings(app: &App, ctx: &mut PaintCtx, size: Size) {
    let theme = *ctx.theme;
    let i18n = app.i18n().borrow();
    let lay = settings_layout(size, &theme, &i18n);
    paint_modal_card(ctx, size, SETTINGS_W, SETTINGS_HEIGHT);
    let tile = Rect::from_xywh(lay.card.x() + 22.0, lay.card.y() + 20.0, 36.0, 36.0);
    IconTile::new(IconName::Settings).accent().paint(ctx, tile);
    ctx.label_left_fit(
        tile.right() + 12.0,
        tile.center().y,
        &i18n.tr("Editor Settings"),
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
        (lay.close.x() - 10.0 - (tile.right() + 12.0)).max(0.0),
    );
    paint_close_button(
        ctx,
        lay.close,
        app.pointer.is_some_and(|p| lay.close.contains(p)),
    );
    paint_inner_surface(ctx, lay.group, theme.radius.medium);
    let body = theme.typography.body.size;
    let labels = [
        i18n.tr("Tab width").to_owned(),
        i18n.tr("Auto-indent").to_owned(),
        i18n.tr("Show hidden files").to_owned(),
        i18n.tr("Skip build folders").to_owned(),
        i18n.tr("Show project panel at startup").to_owned(),
        i18n.tr("Autosave").to_owned(),
    ];
    for (index, label) in labels.iter().enumerate() {
        ctx.label_left_fit(
            lay.rows[index].x() + 14.0,
            lay.rows[index].center().y,
            label,
            body,
            weight::NORMAL,
            theme.colors.text,
            (lay.rows[index].width() - 200.0).max(0.0),
        );
        if index > 0 {
            ctx.scene.fill_rect(
                Rect::from_xywh(
                    lay.rows[index].x() + 12.0,
                    lay.rows[index].y(),
                    lay.rows[index].width() - 24.0,
                    1.0,
                ),
                theme.colors.border.scale_alpha(0.6),
            );
        }
    }

    let pointer = app.pointer;
    let hovered = |rect: Rect| pointer.is_some_and(|p| rect.contains(p));
    let mut widths = ViewSwitcher::new(TAB_WIDTHS.iter().map(|width| width.to_string()));
    widths.set_selected(
        TAB_WIDTHS
            .iter()
            .position(|width| *width == app.prefs.tab_width)
            .unwrap_or(1),
    );
    let width_hover = pointer.and_then(|p| widths.index_at(lay.tab_width, p));
    widths.set_hovered(width_hover);
    widths.paint(ctx, lay.tab_width);

    let mut auto_indent = Switch::new(app.prefs.auto_indent);
    auto_indent.set_hovered(hovered(lay.auto_indent));
    auto_indent.paint(ctx, lay.auto_indent);
    let mut show_hidden = Switch::new(app.prefs.show_hidden);
    show_hidden.set_hovered(hovered(lay.show_hidden));
    show_hidden.paint(ctx, lay.show_hidden);
    let mut skip_build = Switch::new(app.prefs.skip_build_dirs);
    skip_build.set_hovered(hovered(lay.skip_build));
    skip_build.paint(ctx, lay.skip_build);
    let mut show_workspace = Switch::new(app.prefs.show_workspace);
    show_workspace.set_hovered(hovered(lay.show_workspace));
    show_workspace.paint(ctx, lay.show_workspace);
    let mut autosave = Switch::new(app.prefs.autosave);
    autosave.set_hovered(hovered(lay.autosave));
    autosave.paint(ctx, lay.autosave);

    let mut done = Button::new(i18n.tr("Done")).variant(ButtonVariant::Suggested);
    done.set_hovered(hovered(lay.done));
    done.paint(ctx, lay.done);
}

fn settings_hit(size: Size, theme: &Theme, i18n: &LunaI18n, point: Point) -> Option<SettingsHit> {
    let lay = settings_layout(size, theme, i18n);
    if !lay.card.contains(point) || lay.close.contains(point) || lay.done.contains(point) {
        return Some(SettingsHit::Close);
    }
    let widths = ViewSwitcher::new(TAB_WIDTHS.iter().map(|width| width.to_string()));
    if let Some(index) = widths.index_at(lay.tab_width, point) {
        return Some(SettingsHit::TabWidth(index));
    }
    if lay.auto_indent.contains(point) {
        return Some(SettingsHit::AutoIndent);
    }
    if lay.show_hidden.contains(point) {
        return Some(SettingsHit::ShowHidden);
    }
    if lay.skip_build.contains(point) {
        return Some(SettingsHit::SkipBuild);
    }
    if lay.show_workspace.contains(point) {
        return Some(SettingsHit::ShowWorkspace);
    }
    if lay.autosave.contains(point) {
        return Some(SettingsHit::Autosave);
    }
    None
}

fn handle_settings(app: &mut App, event: &Event, size: Size, theme: &Theme) {
    match event {
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            let hit = settings_hit(size, theme, &app.i18n().borrow(), button.position);
            match hit {
                Some(SettingsHit::Close) => app.close_settings(),
                Some(SettingsHit::TabWidth(index)) => {
                    if let Some(width) = TAB_WIDTHS.get(index) {
                        app.set_tab_width(*width);
                    }
                }
                Some(SettingsHit::AutoIndent) => app.toggle_auto_indent(),
                Some(SettingsHit::ShowHidden) => app.toggle_show_hidden(),
                Some(SettingsHit::SkipBuild) => app.toggle_skip_build_dirs(),
                Some(SettingsHit::ShowWorkspace) => app.toggle_show_workspace(),
                Some(SettingsHit::Autosave) => app.toggle_autosave(),
                None => {}
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed && key.keysym == 0xff1b => {
            app.close_settings();
        }
        _ => {}
    }
}

/// Prostokąt okna Ustawień (dla testów).
#[cfg(test)]
fn settings_panel(size: Size, theme: &Theme, _i18n: &LunaI18n) -> Rect {
    centered_modal(size, SETTINGS_W, SETTINGS_HEIGHT)
}

// ── Dialog „Idź do linii” ──────────────────────────────────────────────────

struct GotoLayout {
    card: Rect,
    tile: Rect,
    close: Rect,
    title: Rect,
    hint: Rect,
    entry: Rect,
    error: Rect,
    submit: Rect,
    cancel: Rect,
}

fn goto_layout(size: Size, theme: &Theme) -> GotoLayout {
    let card = centered_modal(size, GOTO_W, GOTO_H);
    let pad = 22.0;
    let tile = Rect::from_xywh(card.x() + pad, card.y() + 20.0, 36.0, 36.0);
    let close = Rect::from_xywh(card.right() - pad - 28.0, card.y() + 22.0, 28.0, 28.0);
    let title_x = tile.right() + 12.0;
    let title = Rect::from_xywh(
        title_x,
        tile.center().y - 13.0,
        (close.x() - 10.0 - title_x).max(0.0),
        26.0,
    );
    let hint = Rect::from_xywh(
        card.x() + pad,
        tile.bottom() + 10.0,
        card.width() - 2.0 * pad,
        18.0,
    );
    let entry = Rect::from_xywh(
        card.x() + pad,
        hint.bottom() + 8.0,
        card.width() - 2.0 * pad,
        36.0,
    );
    let error = Rect::from_xywh(
        card.x() + pad,
        entry.bottom() + 6.0,
        card.width() - 2.0 * pad,
        16.0,
    );
    let button_h = theme.metrics.button.height;
    let submit = Rect::from_xywh(
        card.right() - pad - 90.0,
        card.bottom() - 18.0 - button_h,
        90.0,
        button_h,
    );
    let cancel = Rect::from_xywh(submit.x() - 8.0 - 96.0, submit.y(), 96.0, button_h);
    GotoLayout {
        card,
        tile,
        close,
        title,
        hint,
        entry,
        error,
        submit,
        cancel,
    }
}

fn paint_goto(app: &App, ctx: &mut PaintCtx, size: Size) {
    let Some(goto) = &app.goto else {
        return;
    };
    let theme = *ctx.theme;
    let lay = goto_layout(size, &theme);
    paint_modal_card(ctx, size, GOTO_W, GOTO_H);
    IconTile::new(IconName::Search)
        .accent()
        .paint(ctx, lay.tile);
    ctx.label_left_fit(
        lay.title.x(),
        lay.title.center().y,
        &app.tr("Go to line"),
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
        lay.title.width(),
    );
    paint_close_button(
        ctx,
        lay.close,
        app.pointer.is_some_and(|p| lay.close.contains(p)),
    );
    ctx.label_left(
        lay.hint.x(),
        lay.hint.center().y,
        &elide(
            ctx,
            &app.tr("Pass a line number and confirm with Enter"),
            lay.hint.width(),
            theme.typography.caption.size,
        ),
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.dim_text,
    );
    let mut entry = goto.entry.clone();
    entry.set_focused(true);
    entry.paint(ctx, lay.entry);
    if let Some(error) = &goto.error {
        ctx.label_left(
            lay.error.x(),
            lay.error.center().y,
            error,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.warning,
        );
    }
    let pointer = app.pointer;
    let mut submit = Button::new(app.tr("Go")).variant(ButtonVariant::Suggested);
    submit.set_hovered(pointer.is_some_and(|p| lay.submit.contains(p)));
    submit.paint(ctx, lay.submit);
    let mut cancel = Button::new(app.tr("Cancel"));
    cancel.set_hovered(pointer.is_some_and(|p| lay.cancel.contains(p)));
    cancel.paint(ctx, lay.cancel);
}

fn menu_panel(
    app: &App,
    lay: &Layout,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) -> Option<Rect> {
    if !app.menu_open {
        return None;
    }
    let width = app.menu.width(text, theme);
    let viewport = Rect::from_xywh(
        0.0,
        lay.header.bottom(),
        size.width,
        (size.height - lay.header.height()).max(0.0),
    );
    Some(app.menu.place(lay.menu, width, viewport, theme))
}

/// Prostokąt palety historii schowka (albo `None`, gdy zamknięta).
fn paste_panel(app: &App, lay: &Layout, theme: &Theme, text: &dyn TextLayout) -> Option<Rect> {
    let menu = app.paste_menu.as_ref()?;
    let viewport = lay.editor.deflate(Insets::splat(8.0));
    let width = menu
        .width(text, theme)
        .min((viewport.width() - 16.0).max(220.0));
    let anchor = app
        .pointer
        .filter(|point| viewport.contains(*point))
        .map(|point| Rect::from_xywh(point.x, point.y, 1.0, 1.0))
        .unwrap_or_else(|| Rect::from_xywh(viewport.x() + 8.0, viewport.y() + 8.0, 1.0, 1.0));
    Some(menu.place(anchor, width, viewport, theme))
}

fn file_icon(name: &str) -> IconName {
    if Language::from_name(name) == Language::Plain {
        IconName::Document
    } else {
        IconName::Code
    }
}

fn elide(ctx: &PaintCtx, text: &str, max: f64, size: f64) -> String {
    if ctx.measure(text, size, weight::NORMAL) <= max || text.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if ctx.measure(&format!("{out}…"), size, weight::NORMAL) > max {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

// ── Zdarzenia ──────────────────────────────────────────────────────────────

pub fn handle_events(
    app: &mut App,
    events: &[Event],
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let lay = layout(
        size,
        theme,
        app.workspace.visible,
        app.find.is_some(),
        app.find.as_ref().is_some_and(|find| find.replace_open),
        app.chat.visible && crate::chat::available(app),
        crate::chat::available(app),
    );
    for event in events {
        match event {
            Event::PointerMotion { position, .. } => app.pointer = Some(*position),
            Event::PointerLeave => app.pointer = None,
            _ => {}
        }
        if let Event::Window(WindowEvent::CloseRequested) = event {
            app.request_close();
            continue;
        }
        // Pasek tytułu i prawy szyn są ponad panelami wtyczek: klik w menu
        // zamyka formularz ustawień, a PPM na kafelku otwiera menu nad nim.
        let modal = app.error.is_some()
            || app.confirm.is_some()
            || app.overwrite.is_some()
            || app.pending_delete.is_some();
        if !modal {
            if let Event::PointerButton(button) = event {
                if button.button == PointerButton::Left
                    && button.state == ButtonState::Pressed
                    && lay.menu.contains(button.position)
                {
                    crate::plugin_ui::dismiss(app);
                    app.settings_open = false;
                    app.tree_menu = None;
                    app.editor_menu = None;
                    app.menu.reset_scroll();
                    app.menu_open = !app.menu_open;
                    continue;
                }
                if button.button == PointerButton::Right
                    && button.state == ButtonState::Pressed
                    && lay.rail.contains(button.position)
                {
                    crate::rail::handle_click(app, event, lay.rail);
                    continue;
                }
            }
        }
        if app.error.is_some() {
            handle_alert(app, event, size, theme, text, AlertTarget::Error);
        } else if app.confirm.is_some() {
            handle_confirm(app, event, size, theme, text);
        } else if app.overwrite.is_some() {
            handle_alert(app, event, size, theme, text, AlertTarget::Overwrite);
        } else if app.pending_delete.is_some() {
            handle_alert(app, event, size, theme, text, AlertTarget::Delete);
        } else if app.menu_open {
            handle_menu(app, event, &lay, size, theme, text);
        } else if crate::rail::menu_open(app) {
            crate::rail::handle_menu_events(app, event, size, theme, text);
        } else if crate::plugin_ui::is_open(app) {
            crate::plugin_ui::handle_events(app, event, size, theme, text);
        } else if app.settings_open {
            handle_settings(app, event, size, theme);
        } else if app.browser.is_some() {
            handle_browser(app, event, size);
        } else if app.prompt.is_some() {
            handle_prompt(app, event, size, theme, text);
        } else if app.goto.is_some() {
            handle_goto(app, event, size, theme);
        } else if app.tree_menu.is_some() {
            handle_tree_menu(app, event, size, theme, text);
        } else if app.editor_menu.is_some() {
            handle_editor_menu(app, event, size, theme, text);
        } else if crate::chat::handle_events(app, event, &lay, theme, text) {
            // Zdarzenie obsłużone przez panel czatu.
        } else if crate::rail::handle_click(app, event, lay.rail) {
            // Kliknięcie w prawą szynę (wtyczki/akcje) — edytor go nie widzi.
        } else {
            handle_normal(app, event, &lay, size, theme, text);
        }
    }
    app.tabs.scroll_into_view(app.active, lay.tabs, text, theme);
    if app.workspace.visible {
        let max = (app.workspace.rows.len() as f64 * WORKSPACE_ROW_H - lay.workspace_tree.height())
            .max(0.0);
        app.workspace.scroll = app.workspace.scroll.clamp(0.0, max);
    }
    if app.reveal_cursor {
        app.view_mut()
            .ensure_cursor_visible(lay.editor, theme, text);
        app.reveal_cursor = false;
    }
}

enum AlertTarget {
    Error,
    Overwrite,
    Delete,
}

fn handle_alert(
    app: &mut App,
    event: &Event,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    target: AlertTarget,
) {
    let result = match (&target, event) {
        (AlertTarget::Error, Event::PointerButton(button))
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            app.error.as_ref().map(|dialog| {
                let action = dialog.action_at(size, theme, text, button.position);
                let rects = dialog.rects(size, theme, text);
                let dismiss = !rects.dialog.panel.contains(button.position)
                    || rects.dialog.close.contains(button.position);
                (action, dismiss)
            })
        }
        (AlertTarget::Overwrite, Event::PointerButton(button))
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            app.overwrite.as_ref().map(|(_, dialog)| {
                let action = dialog.action_at(size, theme, text, button.position);
                let rects = dialog.rects(size, theme, text);
                let dismiss = !rects.dialog.panel.contains(button.position)
                    || rects.dialog.close.contains(button.position);
                (action, dismiss)
            })
        }
        (AlertTarget::Delete, Event::PointerButton(button))
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            app.pending_delete.as_ref().map(|(_, dialog)| {
                let action = dialog.action_at(size, theme, text, button.position);
                let rects = dialog.rects(size, theme, text);
                let dismiss = !rects.dialog.panel.contains(button.position)
                    || rects.dialog.close.contains(button.position);
                (action, dismiss)
            })
        }
        _ => None,
    };
    if let Some((action, dismiss)) = result {
        if action.is_some() || dismiss {
            match target {
                AlertTarget::Error => app.error = None,
                AlertTarget::Overwrite => {
                    let confirmed = action == Some(0) && !dismiss;
                    app.answer_overwrite(confirmed);
                }
                AlertTarget::Delete => {
                    let confirmed = action == Some(0) && !dismiss;
                    app.answer_delete(confirmed);
                }
            }
        }
        return;
    }
    if let Event::Key(key) = event {
        if key.state == ButtonState::Pressed && key.keysym == 0xff1b {
            match target {
                AlertTarget::Error => app.error = None,
                AlertTarget::Overwrite => app.answer_overwrite(false),
                AlertTarget::Delete => app.answer_delete(false),
            }
        }
    }
}

fn handle_confirm(app: &mut App, event: &Event, size: Size, theme: &Theme, text: &dyn TextLayout) {
    let result = match event {
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            app.confirm.as_ref().map(|confirm| {
                let action = confirm.dialog.action_at(size, theme, text, button.position);
                let rects = confirm.dialog.rects(size, theme, text);
                let dismiss = !rects.dialog.panel.contains(button.position)
                    || rects.dialog.close.contains(button.position);
                (action, dismiss)
            })
        }
        _ => None,
    };
    if let Some((action, dismiss)) = result {
        match action {
            Some(action) => app.answer_confirm(action),
            None if dismiss => app.confirm = None,
            None => {}
        }
        return;
    }
    if let Event::Key(key) = event {
        if key.state == ButtonState::Pressed && key.keysym == 0xff1b {
            app.confirm = None;
        }
    }
}

fn handle_goto(app: &mut App, event: &Event, size: Size, theme: &Theme) {
    let lay = goto_layout(size, theme);
    match event {
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            if lay.submit.contains(button.position) {
                app.submit_goto();
            } else if lay.cancel.contains(button.position)
                || lay.close.contains(button.position)
                || !lay.card.contains(button.position)
            {
                app.goto = None;
                app.focus_editor();
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed => {
            let command = app
                .goto
                .as_mut()
                .and_then(|dialog| clipboard_command(&mut dialog.entry, key));
            if let Some(command) = command {
                match command {
                    TextClipboardCommand::Copy(Some(value))
                    | TextClipboardCommand::Cut(Some(value)) => app.clipboard_text = Some(value),
                    TextClipboardCommand::Paste => app.paste_requested = true,
                    _ => {}
                }
                return;
            }
            match key.keysym {
                0xff1b => {
                    app.goto = None;
                    app.focus_editor();
                }
                0xff0d | 0xff8d => app.submit_goto(),
                _ => {
                    if let Some(dialog) = app.goto.as_mut() {
                        match key.keysym {
                            0xff08 if key.modifiers.ctrl => dialog.entry.delete_word_backward(),
                            0xffff if key.modifiers.ctrl => dialog.entry.delete_word_forward(),
                            0xff51 if key.modifiers.ctrl => {
                                dialog.entry.move_word_left_selecting(key.modifiers.shift)
                            }
                            0xff53 if key.modifiers.ctrl => {
                                dialog.entry.move_word_right_selecting(key.modifiers.shift)
                            }
                            0xff08 => dialog.entry.backspace(),
                            0xffff => dialog.entry.delete_forward(),
                            0xff51 => dialog.entry.move_left(),
                            0xff53 => dialog.entry.move_right(),
                            0xff50 => dialog.entry.home(),
                            0xff57 => dialog.entry.end(),
                            0x61 if key.modifiers.ctrl => dialog.entry.select_all(),
                            _ => {
                                if !key.modifiers.ctrl {
                                    if let Some(text) = typed_text(key) {
                                        dialog.entry.insert_str(&text);
                                        dialog.error = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Event::Text(value) => {
            let plain: String = value.chars().filter(|ch| !ch.is_control()).collect();
            if !plain.is_empty() {
                if let Some(dialog) = app.goto.as_mut() {
                    dialog.entry.insert_str(&plain);
                    dialog.error = None;
                }
            }
        }
        Event::Paste(value) => {
            if let Some(dialog) = app.goto.as_mut() {
                dialog.entry.insert_str(value);
                dialog.error = None;
            }
        }
        _ => {}
    }
}

fn handle_prompt(app: &mut App, event: &Event, size: Size, theme: &Theme, text: &dyn TextLayout) {
    let Some(kind) = app.prompt.as_ref().map(|prompt| prompt.kind) else {
        return;
    };
    let label = kind.submit_label(app);
    let lay = prompt_layout(size, theme, text, &label, &app.i18n().borrow());
    match event {
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            if lay.submit.contains(button.position) {
                app.submit_prompt();
            } else if lay.cancel.contains(button.position)
                || lay.close.contains(button.position)
                || !lay.card.contains(button.position)
            {
                app.cancel_prompt();
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed => {
            let command = app
                .prompt
                .as_mut()
                .and_then(|prompt| clipboard_command(&mut prompt.entry, key));
            if let Some(command) = command {
                match command {
                    TextClipboardCommand::Copy(Some(value))
                    | TextClipboardCommand::Cut(Some(value)) => app.clipboard_text = Some(value),
                    TextClipboardCommand::Paste => app.paste_requested = true,
                    _ => {}
                }
                return;
            }
            match key.keysym {
                0xff1b => app.cancel_prompt(),
                0xff0d | 0xff8d => app.submit_prompt(),
                _ => {
                    if let Some(prompt) = app.prompt.as_mut() {
                        match key.keysym {
                            0xff08 if key.modifiers.ctrl => prompt.entry.delete_word_backward(),
                            0xffff if key.modifiers.ctrl => prompt.entry.delete_word_forward(),
                            0xff51 if key.modifiers.ctrl => {
                                prompt.entry.move_word_left_selecting(key.modifiers.shift)
                            }
                            0xff53 if key.modifiers.ctrl => {
                                prompt.entry.move_word_right_selecting(key.modifiers.shift)
                            }
                            0xff08 => prompt.entry.backspace(),
                            0xffff => prompt.entry.delete_forward(),
                            0xff51 => prompt.entry.move_left(),
                            0xff53 => prompt.entry.move_right(),
                            0xff50 => prompt.entry.home(),
                            0xff57 => prompt.entry.end(),
                            0x61 if key.modifiers.ctrl => prompt.entry.select_all(),
                            _ => {
                                if !key.modifiers.ctrl {
                                    if let Some(text) = typed_text(key) {
                                        prompt.entry.insert_str(&text);
                                        prompt.error = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Event::Text(value) => {
            let plain: String = value.chars().filter(|ch| !ch.is_control()).collect();
            if !plain.is_empty() {
                if let Some(prompt) = app.prompt.as_mut() {
                    prompt.entry.insert_str(&plain);
                    prompt.error = None;
                }
            }
        }
        Event::Paste(value) => {
            if let Some(prompt) = app.prompt.as_mut() {
                prompt.entry.insert_str(value);
                prompt.error = None;
            }
        }
        _ => {}
    }
}

fn handle_tree_menu(
    app: &mut App,
    event: &Event,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let Some(tree) = app.tree_menu.as_ref() else {
        return;
    };
    let width = tree.menu.width(text, theme);
    let panel = tree
        .menu
        .place(tree.anchor, width, Rect::from_size(size), theme);
    match event {
        Event::PointerButton(button) if button.state == ButtonState::Pressed => {
            if button.button == PointerButton::Left {
                let action = app
                    .tree_menu
                    .as_mut()
                    .and_then(|tree| tree.menu.click_at(panel, button.position, theme));
                if let Some(action) = action {
                    app.tree_menu_action(action);
                } else if !panel.contains(button.position) {
                    app.tree_menu = None;
                }
            } else {
                app.tree_menu = None;
            }
        }
        Event::PointerMotion { position, .. } => {
            if let Some(tree) = app.tree_menu.as_mut() {
                tree.menu.hover_at(panel, Some(*position), theme);
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed && key.keysym == 0xff1b => {
            app.tree_menu = None;
        }
        _ => {}
    }
}

fn handle_right_click(
    app: &mut App,
    lay: &Layout,
    theme: &Theme,
    text: &dyn TextLayout,
    point: Point,
) {
    app.tree_menu = None;
    app.editor_menu = None;
    if lay.tabs.contains(point) {
        if let Some(index) = app.tabs.index_at(lay.tabs, text, theme, point) {
            let segments = app.tabs.segments(lay.tabs, text, theme);
            let anchor = segments
                .get(index)
                .copied()
                .unwrap_or_else(|| Rect::from_xywh(point.x, point.y, 1.0, 1.0));
            app.open_tab_menu(index, anchor);
        }
        return;
    }
    if app.workspace.visible && lay.workspace_tree.contains(point) {
        let index = ((point.y - lay.workspace_tree.y() + app.workspace.scroll) / WORKSPACE_ROW_H)
            .floor()
            .max(0.0) as usize;
        if index >= app.workspace.rows.len() {
            return;
        }
        if let Some(anchor) = workspace_row_anchor(app, lay, index) {
            app.open_tree_menu(index, anchor);
        }
        return;
    }
    if lay.editor.contains(point) {
        app.open_editor_menu(Rect::from_xywh(point.x, point.y, 1.0, 1.0));
    }
}

fn handle_editor_menu(
    app: &mut App,
    event: &Event,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let Some(menu) = app.editor_menu.as_ref() else {
        return;
    };
    let width = menu.menu.width(text, theme);
    let panel = menu
        .menu
        .place(menu.anchor, width, Rect::from_size(size), theme);
    match event {
        Event::PointerMotion { position, .. } => {
            app.pointer = Some(*position);
            if let Some(menu) = app.editor_menu.as_mut() {
                menu.menu.hover_at(panel, Some(*position), theme);
            }
        }
        Event::PointerButton(button) if button.state == ButtonState::Pressed => {
            if button.button == PointerButton::Left {
                let action = app
                    .editor_menu
                    .as_mut()
                    .and_then(|menu| menu.menu.click_at(panel, button.position, theme));
                if let Some(action) = action {
                    app.editor_menu_action(action);
                } else if !panel.contains(button.position) {
                    app.editor_menu = None;
                }
            } else {
                app.editor_menu = None;
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed && key.keysym == 0xff1b => {
            app.editor_menu = None;
        }
        Event::Scroll(scroll) => {
            if panel.contains(scroll.position) {
                if let Some(menu) = app.editor_menu.as_mut() {
                    menu.menu
                        .scroll_by(scroll.notches_y() * SCROLL_STEP, panel.height(), theme);
                }
            }
        }
        _ => {}
    }
}

/// Klawiatura drzewa projektu: strzałki, Enter, F2 i Delete.
fn handle_workspace_key(app: &mut App, key: &KeyEvent, lay: &Layout) -> bool {
    if key.modifiers.ctrl || key.modifiers.alt {
        return false;
    }
    match key.keysym {
        0xff52 => app.workspace_move(-1),
        0xff54 => app.workspace_move(1),
        0xff50 => app.workspace_select_edge(false),
        0xff57 => app.workspace_select_edge(true),
        0xff51 => app.workspace_collapse_or_parent(),
        0xff53 => app.workspace_expand_or_child(),
        0xff0d | 0xff8d => app.workspace_activate_selected(),
        0xffbf => app.rename_selected(),
        0xffff => app.delete_selected(),
        0xff1b => app.workspace_focused = false,
        _ => {}
    }
    scroll_workspace_to(app, lay);
    true
}

fn scroll_workspace_to(app: &mut App, lay: &Layout) {
    let Some(index) = app.workspace.selected_index() else {
        return;
    };
    let top = index as f64 * WORKSPACE_ROW_H;
    let bottom = top + WORKSPACE_ROW_H;
    let view = lay.workspace_tree.height();
    if top < app.workspace.scroll {
        app.workspace.scroll = top;
    } else if bottom > app.workspace.scroll + view {
        app.workspace.scroll = bottom - view;
    }
    let max = (app.workspace.rows.len() as f64 * WORKSPACE_ROW_H - view).max(0.0);
    app.workspace.scroll = app.workspace.scroll.clamp(0.0, max);
}

fn handle_browser(app: &mut App, event: &Event, size: Size) {
    let Some(browser) = app.browser.as_ref() else {
        return;
    };
    let lay = browser_layout(size);
    let save_mode = browser.mode == BrowserMode::Save;
    let entry_focused = browser.filename.is_focused();
    match event {
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            let point = button.position;
            if lay.close.contains(point) || !lay.card.contains(point) {
                app.browser = None;
                return;
            }
            if lay.up.contains(point) {
                if let Some(browser) = app.browser.as_mut() {
                    browser.up();
                }
                return;
            }
            if lay.action.contains(point) {
                app.submit_browser();
                return;
            }
            if lay.cancel.contains(point) {
                app.browser = None;
                return;
            }
            if lay.filename.contains(point) && save_mode {
                if let Some(browser) = app.browser.as_mut() {
                    browser.filename.set_focused(true);
                }
                return;
            }
            // Miejsca XDG.
            let mut y = lay.places.y();
            let places = crate::browser::places(&app.i18n().borrow());
            for (_, path) in places {
                let rect = Rect::from_xywh(lay.places.x(), y, lay.places.width(), 26.0);
                if rect.contains(point) {
                    if let Some(browser) = app.browser.as_mut() {
                        browser.navigate(path);
                    }
                    return;
                }
                y += 28.0;
            }
            // Lista plików.
            if lay.list.contains(point) {
                if let Some(browser) = app.browser.as_mut() {
                    let row = ((point.y - lay.list.y() - 2.0 + browser.scroll) / BROWSER_ROW_H)
                        .floor()
                        .max(0.0) as usize;
                    if row < browser.entries.len() {
                        let entry = browser.entries[row].clone();
                        let already = browser.selected == Some(row);
                        browser.select(row);
                        if entry.is_dir {
                            browser.navigate(entry.path);
                        } else if already || !save_mode {
                            app.submit_browser();
                        }
                    }
                }
            }
        }
        Event::PointerMotion { .. } => {}
        Event::Scroll(scroll) if lay.list.contains(scroll.position) => {
            if let Some(browser) = app.browser.as_mut() {
                let max =
                    (browser.entries.len() as f64 * BROWSER_ROW_H - lay.list.height()).max(0.0);
                browser.scroll =
                    (browser.scroll + scroll.notches_y() * BROWSER_ROW_H).clamp(0.0, max);
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed => {
            if key.keysym == 0xff1b {
                app.browser = None;
                return;
            }
            if save_mode && entry_focused {
                let command = app
                    .browser
                    .as_mut()
                    .and_then(|browser| clipboard_command(&mut browser.filename, key));
                if let Some(command) = command {
                    match command {
                        TextClipboardCommand::Copy(Some(value))
                        | TextClipboardCommand::Cut(Some(value)) => {
                            app.clipboard_text = Some(value)
                        }
                        TextClipboardCommand::Paste => app.paste_requested = true,
                        _ => {}
                    }
                    return;
                }
                match key.keysym {
                    0xff0d | 0xff8d => app.submit_browser(),
                    _ => {
                        if let Some(browser) = app.browser.as_mut() {
                            match key.keysym {
                                0xff08 if key.modifiers.ctrl => {
                                    browser.filename.delete_word_backward()
                                }
                                0xffff if key.modifiers.ctrl => {
                                    browser.filename.delete_word_forward()
                                }
                                0xff51 if key.modifiers.ctrl => browser
                                    .filename
                                    .move_word_left_selecting(key.modifiers.shift),
                                0xff53 if key.modifiers.ctrl => browser
                                    .filename
                                    .move_word_right_selecting(key.modifiers.shift),
                                0xff08 => browser.filename.backspace(),
                                0xffff => browser.filename.delete_forward(),
                                0xff51 => browser.filename.move_left(),
                                0xff53 => browser.filename.move_right(),
                                0xff50 => browser.filename.home(),
                                0xff57 => browser.filename.end(),
                                0x61 if key.modifiers.ctrl => browser.filename.select_all(),
                                _ => {
                                    if !key.modifiers.ctrl {
                                        if let Some(text) = typed_text(key) {
                                            browser.filename.insert_str(&text);
                                            browser.error = None;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                return;
            }
            match key.keysym {
                0xff52 => {
                    if let Some(browser) = app.browser.as_mut() {
                        browser.move_selection(-1);
                    }
                }
                0xff54 => {
                    if let Some(browser) = app.browser.as_mut() {
                        browser.move_selection(1);
                    }
                }
                0xff0d | 0xff8d => {
                    let outcome = app
                        .browser
                        .as_mut()
                        .and_then(FileBrowser::activate_selected);
                    if let Some(outcome) = outcome {
                        app.apply_browser_outcome(outcome);
                    }
                }
                0xff08 => {
                    if let Some(browser) = app.browser.as_mut() {
                        browser.up();
                    }
                }
                _ => {}
            }
        }
        Event::Text(value) if save_mode => {
            let plain: String = value.chars().filter(|ch| !ch.is_control()).collect();
            if !plain.is_empty() {
                if let Some(browser) = app.browser.as_mut() {
                    browser.filename.insert_str(&plain);
                    browser.error = None;
                }
            }
        }
        Event::Paste(value) if save_mode => {
            if let Some(browser) = app.browser.as_mut() {
                browser.filename.insert_str(value);
                browser.error = None;
            }
        }
        _ => {}
    }
}

fn handle_menu(
    app: &mut App,
    event: &Event,
    lay: &Layout,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let panel = menu_panel(app, lay, size, theme, text);
    match event {
        Event::PointerMotion { position, .. } => {
            app.hover_menu = lay.menu.contains(*position);
            if let Some(panel) = panel {
                app.menu.hover_at(panel, Some(*position), theme);
            }
        }
        Event::PointerButton(button)
            if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
        {
            if let Some(panel) = panel {
                if panel.contains(button.position) {
                    if let Some(index) = app.menu.click_at(panel, button.position, theme) {
                        app.menu_open = false;
                        app.menu_action(index);
                    }
                    return;
                }
            }
            app.menu_open = false;
        }
        Event::Key(key) if key.state == ButtonState::Pressed && key.keysym == 0xff1b => {
            app.menu_open = false;
        }
        Event::Scroll(scroll) => {
            if let Some(panel) = panel {
                if panel.contains(scroll.position) {
                    // Menu dłuższe niż okno przewija się jak lista.
                    app.menu
                        .scroll_by(scroll.notches_y() * SCROLL_STEP, panel.height(), theme);
                }
            }
        }
        _ => {}
    }
}

/// Obsługa palety historii schowka (Ctrl+Shift+V).
///
/// `true`, gdy zdarzenie zostało zużyte — wtedy normalna obsługa jest pomijana.
fn handle_paste_menu(
    app: &mut App,
    event: &Event,
    lay: &Layout,
    theme: &Theme,
    text: &dyn TextLayout,
) -> bool {
    let Some(panel) = paste_panel(app, lay, theme, text) else {
        return false;
    };
    match event {
        Event::PointerMotion { position, .. } => {
            if !panel.contains(*position) {
                return false;
            }
            if let Some(menu) = app.paste_menu.as_mut() {
                menu.hover_at(panel, Some(*position), theme);
            }
            true
        }
        Event::PointerButton(button) if button.button == PointerButton::Left => {
            if button.state != ButtonState::Pressed {
                return false;
            }
            let picked = app
                .paste_menu
                .as_mut()
                .and_then(|menu| menu.click_at(panel, button.position, theme));
            match picked {
                Some(index) => app.paste_from_history(index),
                None if !panel.contains(button.position) => app.paste_menu = None,
                None => {}
            }
            true
        }
        Event::Key(key) if key.state == ButtonState::Pressed => match key.keysym {
            0xff1b => {
                app.paste_menu = None;
                true
            }
            // Powtórne Ctrl+Shift+V zamyka paletę.
            0x76 if key.modifiers.ctrl => {
                app.paste_menu = None;
                true
            }
            0xff52 => {
                app.move_paste_selection(-1);
                true
            }
            0xff54 => {
                app.move_paste_selection(1);
                true
            }
            0xff55 => {
                app.move_paste_selection(-5);
                true
            }
            0xff56 => {
                app.move_paste_selection(5);
                true
            }
            0xff0d | 0xff8d => {
                app.accept_paste_selection();
                true
            }
            // Każdy inny klawisz zamyka paletę i działa normalnie (np. pisanie).
            _ => {
                app.paste_menu = None;
                false
            }
        },
        _ => false,
    }
}

fn handle_normal(
    app: &mut App,
    event: &Event,
    lay: &Layout,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    if handle_paste_menu(app, event, lay, theme, text) {
        return;
    }
    match event {
        Event::PointerMotion { position, .. } => {
            app.hover_control = HeaderBar::new()
                .controls(ControlsSide::Right)
                .control_at(lay.header, theme, *position);
            app.hover_menu = lay.menu.contains(*position);
            app.hover_chat_toggle = lay.chat_ai.width() > 0.0 && lay.chat_ai.contains(*position);
            app.hover_workspace_toggle = lay.workspace_toggle.contains(*position);
            app.hover_workspace_row =
                if app.workspace.visible && lay.workspace_tree.contains(*position) {
                    let row = ((position.y - lay.workspace_tree.y() + app.workspace.scroll)
                        / WORKSPACE_ROW_H)
                        .floor()
                        .max(0.0) as usize;
                    (row < app.workspace.rows.len()).then_some(row)
                } else {
                    None
                };
            app.hover_workspace_open = app.workspace.visible
                && app
                    .workspace
                    .preview
                    .as_ref()
                    .is_some_and(|preview| !preview.is_dir)
                && preview_open_rect(lay.workspace_preview).contains(*position);
            app.tabs
                .set_hovered(app.tabs.index_at(lay.tabs, text, theme, *position));
            app.view_mut()
                .set_scroll_hover(lay.editor, theme, Some(*position));
            if app.dragging_rect {
                let index = app.view().index_at(lay.editor, theme, text, *position);
                app.view_mut().extend_rect_to(index);
            } else if app.dragging_selection {
                let index = app.view().index_at(lay.editor, theme, text, *position);
                let anchor = app.drag_anchor;
                app.view_mut().set_selection(anchor, index);
            }
            if app.view().is_scroll_dragging() {
                app.view_mut().drag_scroll(lay.editor, theme, *position);
            }
        }
        Event::PointerLeave => {
            app.hover_control = None;
            app.hover_menu = false;
            app.hover_chat_toggle = false;
            app.hover_workspace_toggle = false;
            app.hover_workspace_row = None;
            app.hover_workspace_open = false;
            app.tabs.set_hovered(None);
            app.view_mut().set_scroll_hover(lay.editor, theme, None);
        }
        Event::PointerButton(button) if button.state == ButtonState::Pressed => {
            match button.button {
                PointerButton::Left => handle_click(
                    app,
                    lay,
                    size,
                    theme,
                    text,
                    button.position,
                    button.modifiers.alt,
                ),
                PointerButton::Right => {
                    handle_right_click(app, lay, theme, text, button.position);
                }
                // Środkowy przycisk = wklejenie selekcji pierwotnej.
                PointerButton::Middle => app.primary_paste_requested = true,
                _ => {}
            }
        }
        Event::PointerButton(button) if button.state == ButtonState::Released => {
            app.dragging_selection = false;
            app.dragging_rect = false;
            app.view_mut().end_scroll_drag();
            // Zaznaczenie od razu staje się PRIMARY (konwencja X11) — środkowy
            // przycisk w innym oknie wkleja je bez `Ctrl+C`.
            if button.button == PointerButton::Left {
                if let Some(text) = app.doc().copy() {
                    app.primary_text = Some(text);
                }
            }
        }
        Event::Scroll(scroll) => {
            if lay.tabs.contains(scroll.position) {
                app.tabs
                    .on_scroll(scroll.notches_x() * SCROLL_STEP, lay.tabs, text, theme);
            } else if app.workspace.visible && lay.workspace_tree.contains(scroll.position) {
                let max = (app.workspace.rows.len() as f64 * WORKSPACE_ROW_H
                    - lay.workspace_tree.height())
                .max(0.0);
                app.workspace.scroll =
                    (app.workspace.scroll + scroll.notches_y() * SCROLL_STEP).clamp(0.0, max);
            } else if lay.editor.contains(scroll.position) {
                app.view_mut().scroll(
                    scroll.notches_x() * SCROLL_STEP,
                    scroll.notches_y() * SCROLL_STEP,
                    lay.editor,
                    theme,
                    text,
                );
                app.view_mut()
                    .set_scroll_hover(lay.editor, theme, Some(scroll.position));
            }
        }
        Event::Key(key) if key.state == ButtonState::Pressed => {
            if app.find_focused() {
                handle_find_key(app, key);
            } else if app.workspace_focused && handle_workspace_key(app, key, lay) {
                // Klawiatura drzewa projektu.
            } else {
                handle_editor_key(app, key, lay, theme);
            }
        }
        Event::Text(value) => {
            if app.find_focused() {
                insert_find_text(app, value);
            } else if !app.workspace_focused {
                app.insert_text(value);
            }
        }
        Event::Paste(value) => {
            app.remember_paste(value);
            if app.find_focused() {
                insert_find_text(app, value);
            } else if !app.workspace_focused {
                app.paste_text(value);
            }
        }
        Event::Drop { paths, .. } => {
            // Przeciągnięcie plików z menedżera: otwórz je w zakładkach,
            // a katalog ustaw jako projekt.
            let mut opened = false;
            for path in paths {
                if path.is_dir() {
                    app.workspace.set_root(path.clone());
                } else if path.is_file() {
                    app.open_path(path.clone());
                    opened = true;
                }
            }
            if opened {
                app.focus_editor();
            }
        }
        _ => {}
    }
}

fn handle_click(
    app: &mut App,
    lay: &Layout,
    _size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    point: Point,
    alt: bool,
) {
    let header = HeaderBar::new().controls(ControlsSide::Right);
    app.workspace_focused = false;
    if let Some(control) = header.control_at(lay.header, theme, point) {
        match control {
            WindowControl::Minimize => app.pending.minimize = true,
            WindowControl::Maximize => app.pending.maximize = true,
            WindowControl::Close => app.request_close(),
        }
        return;
    }
    if lay.menu.contains(point) {
        app.menu.reset_scroll();
        app.menu_open = true;
        app.menu.set_hovered(None);
        return;
    }
    if lay.chat_ai.width() > 0.0 && lay.chat_ai.contains(point) {
        crate::chat::toggle(app);
        return;
    }
    if lay.workspace_toggle.contains(point) {
        app.toggle_workspace();
        return;
    }
    // Zakładki w headerbarze.
    if lay.tabs.contains(point) {
        if let Some(dir) = app.tabs.scroll_dir_at(lay.tabs, text, theme, point) {
            let delta = match dir {
                libluna_widgets::ScrollDir::Left => -SCROLL_STEP,
                libluna_widgets::ScrollDir::Right => SCROLL_STEP,
            };
            app.tabs.on_scroll(delta, lay.tabs, text, theme);
            return;
        }
        if let Some(index) = app.tabs.close_at(lay.tabs, text, theme, point) {
            app.close_tab(index);
            return;
        }
        if let Some(index) = app.tabs.index_at(lay.tabs, text, theme, point) {
            app.select_tab(index);
            // Przeciągnięcie zakładki przenosi całe okno (brak przestawiania kart).
            app.pending.begin_move = true;
        }
        // Puste miejsce paska zakładek również chwyta okno.
        if lay.header.contains(point) {
            app.pending.begin_move = true;
        }
        return;
    }
    if lay.header.contains(point) {
        app.pending.begin_move = true;
        return;
    }
    // Workspace.
    if app.workspace.visible && lay.workspace.contains(point) {
        app.workspace_focused = true;
        if lay.workspace_folder.contains(point) || lay.workspace_root.contains(point) {
            app.open_folder_browser();
            return;
        }
        if lay.workspace_tree.contains(point) {
            let row = ((point.y - lay.workspace_tree.y() + app.workspace.scroll) / WORKSPACE_ROW_H)
                .floor()
                .max(0.0) as usize;
            if row < app.workspace.rows.len() {
                app.workspace_row_clicked(row);
            }
            return;
        }
        if app
            .workspace
            .preview
            .as_ref()
            .is_some_and(|preview| !preview.is_dir)
            && preview_open_rect(lay.workspace_preview).contains(point)
        {
            app.workspace_open_selected();
        }
        return;
    }
    if app.find.is_some() && lay.find_bar.contains(point) {
        if lay.find_close.contains(point) {
            app.close_find();
            return;
        }
        if lay.find_toggle.contains(point) {
            app.toggle_replace_row();
            return;
        }
        if lay.find_entry.contains(point) {
            // „×” w polu szukania czyści frazę; wcześniej tylko ustawiał fokus,
            // więc kliknięcie wyglądało na niedziałające.
            let cleared = app.find.as_mut().is_some_and(|find| {
                if find.entry.clear_at(lay.find_entry, theme, point) {
                    find.entry.clear();
                    true
                } else {
                    false
                }
            });
            app.set_find_focus(true);
            if cleared {
                app.refresh_find();
            } else if let Some(find) = app.find.as_mut() {
                find.entry
                    .place_cursor(lay.find_entry, theme, text, point, false);
            }
            return;
        }
        if app.find.as_ref().is_some_and(|find| find.replace_open) {
            if lay.find_replace_entry.contains(point) {
                let cleared = app.find.as_mut().is_some_and(|find| {
                    if find.replace.clear_at(lay.find_replace_entry, theme, point) {
                        find.replace.clear();
                        true
                    } else {
                        false
                    }
                });
                app.set_replace_focus(true);
                if !cleared {
                    if let Some(find) = app.find.as_mut() {
                        find.replace.place_cursor(
                            lay.find_replace_entry,
                            theme,
                            text,
                            point,
                            false,
                        );
                    }
                }
                return;
            }
            if lay.find_replace.contains(point) {
                app.replace_current();
                return;
            }
            if lay.find_replace_all.contains(point) {
                app.replace_all();
                return;
            }
        }
        return;
    }
    if !lay.editor.contains(point) {
        return;
    }
    if app.view_mut().begin_scroll_drag(lay.editor, theme, point) {
        return;
    }
    let metrics = app.view().metrics(lay.editor, theme, text);
    let index = app.view().index_at(lay.editor, theme, text, point);
    app.view_mut().set_focused(true);
    app.set_find_focus(false);
    if metrics.gutter.contains(point) {
        let line = app.view().line_at(lay.editor, theme, text, point);
        let start = app.view().line_start(line);
        let mut end = app.view().line_end(line);
        if end < app.view().text().len() {
            end += 1;
        }
        app.view_mut().set_selection(start, end);
        app.reveal_cursor = true;
        return;
    }
    if point.x > metrics.gutter.right() && metrics.text_area.contains(point) {
        if alt {
            // Alt+przeciąganie — zaznaczenie prostokątne (kolumnowe).
            app.view_mut().set_rect_anchor(index);
            app.dragging_rect = true;
            app.dragging_selection = false;
        } else {
            app.dragging_rect = false;
            let clicks = app.editor_click_count(point);
            if clicks >= 3 {
                // Trójklik — cała linia z `\n`, jak w GTK.
                let line = app.view().line_at(lay.editor, theme, text, point);
                let start = app.view().line_start(line);
                let mut end = app.view().line_end(line);
                if end < app.view().text().len() {
                    end += 1;
                }
                app.view_mut().set_selection(start, end);
                app.dragging_selection = false;
            } else if clicks == 2 {
                // Dwuklik — token pod kursorem. Przeciąganie dalej rozszerza zaznaczenie.
                if !app.view_mut().select_word_at(index) {
                    app.view_mut().set_cursor(index);
                }
                app.drag_anchor = app.view().selection().map_or(index, |(start, _)| start);
                app.dragging_selection = true;
            } else if app.dragging_selection {
                let anchor = app.drag_anchor;
                app.view_mut().set_selection(anchor, index);
            } else {
                app.view_mut().set_cursor(index);
                app.drag_anchor = index;
                app.dragging_selection = true;
            }
        }
        app.reveal_cursor = true;
    }
}

fn handle_editor_key(app: &mut App, key: &KeyEvent, lay: &Layout, theme: &Theme) {
    let shift = key.modifiers.shift;
    if key.modifiers.alt {
        match key.keysym {
            0xff52 => {
                app.move_lines(-1);
                app.reveal_cursor = true;
                return;
            }
            0xff54 => {
                app.move_lines(1);
                app.reveal_cursor = true;
                return;
            }
            0xff51 => {
                app.view_mut().move_left(shift);
                app.reveal_cursor = true;
                return;
            }
            0xff53 => {
                app.view_mut().move_right(shift);
                app.reveal_cursor = true;
                return;
            }
            _ => {}
        }
    }
    if key.modifiers.ctrl {
        match key.keysym {
            0xff51 => {
                app.view_mut().move_word_left(shift);
                app.reveal_cursor = true;
            }
            0xff53 => {
                app.view_mut().move_word_right(shift);
                app.reveal_cursor = true;
            }
            0xff08 => app.delete_word_backward(),
            0xffff => app.delete_word_forward(),
            0x2f => app.toggle_comment(),
            0x6f => app.open_open_browser(),
            0x73 if shift => app.open_save_browser(),
            0x73 => app.save(),
            0x6e => app.new_file(),
            0x77 => app.close_tab(app.active),
            0x66 => app.toggle_find(),
            0x68 => app.open_replace(),
            0x67 => app.open_goto_dialog(),
            0x2c => app.open_settings(),
            0x70 if shift => app.open_plugins(),
            0x61 if shift => crate::chat::toggle(app),
            0x61 => {
                app.view_mut().select_all();
                app.focus_editor();
            }
            0x63 => app.copy(),
            0x78 => app.cut(),
            0x76 if shift => app.open_paste_menu(),
            0x76 => app.paste_requested = true,
            0x7a if shift => app.redo(),
            0x7a => app.undo(),
            0x79 => app.redo(),
            0x62 => app.toggle_workspace(),
            0x6b if shift => app.delete_line(),
            0x09 if shift => app.select_prev_tab(),
            0x09 => app.select_next_tab(),
            0xff50 => {
                app.view_mut().document_start(shift);
                app.reveal_cursor = true;
            }
            0xff57 => {
                app.view_mut().document_end(shift);
                app.reveal_cursor = true;
            }
            _ => {}
        }
        return;
    }
    match key.keysym {
        0xff51 => {
            app.view_mut().move_left(shift);
            app.reveal_cursor = true;
        }
        0xff53 => {
            app.view_mut().move_right(shift);
            app.reveal_cursor = true;
        }
        0xff52 => {
            app.view_mut().move_up(shift);
            app.reveal_cursor = true;
        }
        0xff54 => {
            app.view_mut().move_down(shift);
            app.reveal_cursor = true;
        }
        0xff50 => {
            app.view_mut().home(shift);
            app.reveal_cursor = true;
        }
        0xff57 => {
            app.view_mut().end(shift);
            app.reveal_cursor = true;
        }
        0xff55 => {
            let rows = (lay.editor.height() / theme.typography.body.line_height).floor() as isize;
            app.view_mut().move_page(-rows.max(1), shift);
            app.reveal_cursor = true;
        }
        0xff56 => {
            let rows = (lay.editor.height() / theme.typography.body.line_height).floor() as isize;
            app.view_mut().move_page(rows.max(1), shift);
            app.reveal_cursor = true;
        }
        0xff08 => app.backspace(),
        0xffff => app.delete_forward(),
        0xff0d | 0xff8d => app.newline(),
        0xff09 => app.tab(shift),
        0xff1b => {
            if app.find.is_some() {
                app.close_find();
            } else {
                app.view_mut().clear_selection();
            }
        }
        // Tekst wpisany przychodzi w `KeyEvent.text` — platforma libLuny nie
        // wysyła `Event::Text` (jest zarezerwowane dla IME). Skróty z Ctrl/Alt
        // są obsłużone wyżej.
        //
        // Typed characters arrive in `KeyEvent.text`; the platform does not emit
        // `Event::Text` (reserved for IME). Ctrl/Alt shortcuts were handled above.
        _ => {
            if let Some(text) = typed_text(key) {
                app.insert_text(&text);
            }
        }
    }
}

/// Znaki wpisane z klawiatury, oczyszczone ze znaków sterujących.
///
/// `KeyEvent.text` to jedyna ścieżka tekstu w libLunie — `Event::Text` nie jest
/// wysyłany przez platformę.
///
/// Typed characters, stripped of control characters. `KeyEvent.text` is the only
/// text path in libLuna — the platform never emits `Event::Text`.
fn typed_text(key: &KeyEvent) -> Option<String> {
    let value = key.text.as_ref()?;
    let plain: String = value
        .chars()
        .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
        .collect();
    (!plain.is_empty()).then_some(plain)
}

/// Wspólne operacje pól paska szukania/zamieniania (`SearchEntry` i `Entry`).
trait FindFieldOps: TextInput {
    fn delete_word_backward(&mut self);
    fn delete_word_forward(&mut self);
    fn move_word_left_selecting(&mut self, shift: bool);
    fn move_word_right_selecting(&mut self, shift: bool);
}

impl FindFieldOps for SearchEntry {
    fn delete_word_backward(&mut self) {
        SearchEntry::delete_word_backward(self);
    }
    fn delete_word_forward(&mut self) {
        SearchEntry::delete_word_forward(self);
    }
    fn move_word_left_selecting(&mut self, shift: bool) {
        SearchEntry::move_word_left_selecting(self, shift);
    }
    fn move_word_right_selecting(&mut self, shift: bool) {
        SearchEntry::move_word_right_selecting(self, shift);
    }
}

impl FindFieldOps for Entry {
    fn delete_word_backward(&mut self) {
        Entry::delete_word_backward(self);
    }
    fn delete_word_forward(&mut self) {
        Entry::delete_word_forward(self);
    }
    fn move_word_left_selecting(&mut self, shift: bool) {
        Entry::move_word_left_selecting(self, shift);
    }
    fn move_word_right_selecting(&mut self, shift: bool) {
        Entry::move_word_right_selecting(self, shift);
    }
}

/// Edytuje aktywne pole paska. Zwraca `true`, gdy zmienił się tekst.
fn edit_find_field<F: FindFieldOps>(field: &mut F, key: &KeyEvent) -> bool {
    match key.keysym {
        0xff08 if key.modifiers.ctrl => {
            field.delete_word_backward();
            true
        }
        0xffff if key.modifiers.ctrl => {
            field.delete_word_forward();
            true
        }
        0xff51 if key.modifiers.ctrl => {
            field.move_word_left_selecting(key.modifiers.shift);
            false
        }
        0xff53 if key.modifiers.ctrl => {
            field.move_word_right_selecting(key.modifiers.shift);
            false
        }
        0xff08 => {
            field.backspace();
            true
        }
        0xffff => {
            field.delete_forward();
            true
        }
        0xff51 => {
            field.move_left();
            false
        }
        0xff53 => {
            field.move_right();
            false
        }
        0xff50 => {
            field.home();
            false
        }
        0xff57 => {
            field.end();
            false
        }
        0x61 if key.modifiers.ctrl => {
            field.select_all();
            false
        }
        _ => {
            if key.modifiers.ctrl {
                false
            } else if let Some(text) = typed_text(key) {
                field.insert_str(&text);
                true
            } else {
                false
            }
        }
    }
}

fn handle_find_key(app: &mut App, key: &KeyEvent) {
    let replace_open = app.find.as_ref().is_some_and(|find| find.replace_open);
    let replace_focused = app.replace_focused();
    if key.modifiers.ctrl {
        match key.keysym {
            0x66 => {
                app.set_find_focus(true);
                if let Some(find) = app.find.as_mut() {
                    find.entry.select_all();
                }
                return;
            }
            0x68 => {
                if replace_open {
                    app.set_replace_focus(true);
                    if let Some(find) = app.find.as_mut() {
                        find.replace.select_all();
                    }
                } else {
                    app.toggle_replace_row();
                }
                return;
            }
            _ => {}
        }
    }
    match key.keysym {
        0xff1b => {
            app.close_find();
            return;
        }
        0xff09 if replace_open => {
            if replace_focused {
                app.set_find_focus(true);
            } else {
                app.set_replace_focus(true);
            }
            return;
        }
        0xff0d | 0xff8d => {
            if replace_focused {
                app.replace_current();
            } else {
                app.find_step(!key.modifiers.shift);
            }
            return;
        }
        _ => {}
    }
    let command = app.find.as_mut().and_then(|find| {
        if find.replace_open && find.replace.is_focused() {
            clipboard_command(&mut find.replace, key)
        } else {
            clipboard_command(&mut find.entry, key)
        }
    });
    if let Some(command) = command {
        match command {
            TextClipboardCommand::Copy(Some(text)) | TextClipboardCommand::Cut(Some(text)) => {
                app.clipboard_text = Some(text)
            }
            TextClipboardCommand::Paste => app.paste_requested = true,
            _ => {}
        }
        if !replace_focused {
            app.refresh_find();
        }
        return;
    }
    let changed = if let Some(find) = app.find.as_mut() {
        if find.replace_open && find.replace.is_focused() {
            edit_find_field(&mut find.replace, key)
        } else {
            edit_find_field(&mut find.entry, key)
        }
    } else {
        false
    };
    if changed && !replace_focused {
        app.refresh_find();
    }
}

fn insert_find_text(app: &mut App, value: &str) {
    let plain: String = value.chars().filter(|ch| !ch.is_control()).collect();
    if plain.is_empty() {
        return;
    }
    let replace_focused = app.replace_focused();
    if let Some(find) = app.find.as_mut() {
        if find.replace_open && find.replace.is_focused() {
            find.replace.insert_str(&plain);
        } else {
            find.entry.insert_str(&plain);
        }
    }
    if !replace_focused {
        app.refresh_find();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{TREE_DELETE, TREE_NEW_FILE};
    use libluna_core::{ButtonState, Modifiers, PointerButton, PointerEvent, ScrollEvent};
    use libluna_render::{Scene, TextEngine};

    /// Ten sam układ, jaki widzi obsługa zdarzeń (zależny od wtyczek w systemie).
    fn test_layout(app: &App, theme: &Theme) -> Layout {
        let chat = crate::chat::available(app);
        layout(
            size(),
            theme,
            app.workspace.visible,
            app.find.is_some(),
            app.find.as_ref().is_some_and(|find| find.replace_open),
            chat && app.chat.visible,
            chat,
        )
    }

    fn theme() -> Theme {
        Theme::light()
    }

    fn size() -> Size {
        Size::new(1120.0, 760.0)
    }

    fn click(app: &mut App, point: Point) {
        let theme = theme();
        let text = TextEngine::none();
        handle_events(
            app,
            &[Event::PointerButton(PointerEvent {
                position: point,
                button: PointerButton::Left,
                state: ButtonState::Pressed,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
    }

    fn right_click(app: &mut App, point: Point) {
        let theme = theme();
        let text = TextEngine::none();
        handle_events(
            app,
            &[Event::PointerButton(PointerEvent {
                position: point,
                button: PointerButton::Right,
                state: ButtonState::Pressed,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
    }

    #[test]
    fn typed_character_is_inserted_from_key_event() {
        // Platforma libLuny dostarcza wpisane znaki w `KeyEvent.text` i **nie**
        // wysyła `Event::Text`. Edytor musi czytać to pierwsze — inaczej nie da
        // się pisać (regresja: dokument ignorował każdy znak).
        //
        // The platform delivers typed characters in `KeyEvent.text` and never
        // emits `Event::Text`; the editor must read the former or typing dies.
        let mut app = App::new();
        app.new_file();
        let theme = theme();
        let text = TextEngine::none();
        let key = KeyEvent {
            keysym: 0x61,
            keycode: 0,
            text: Some("a".to_owned()),
            state: ButtonState::Pressed,
            modifiers: Default::default(),
            repeat: false,
        };
        handle_events(&mut app, &[Event::Key(key)], size(), &theme, &text);
        assert_eq!(app.doc().view.text(), "a");
    }

    #[test]
    fn double_click_selects_the_word_under_the_cursor() {
        let mut app = App::new();
        app.new_file();
        app.doc_mut().insert_text("alpha beta gamma");
        let theme = theme();
        let text = TextEngine::mono();
        let lay = test_layout(&app, &theme);
        let metrics = app.view().metrics(lay.editor, &theme, &text);
        // Środek „beta” (bajty 6..10).
        let point = Point::new(
            metrics.text_area.x() + metrics.char_width * 7.5,
            metrics.text_area.y() + metrics.line_height / 2.0,
        );
        let press = |app: &mut App| {
            handle_events(
                app,
                &[Event::PointerButton(PointerEvent {
                    position: point,
                    button: PointerButton::Left,
                    state: ButtonState::Pressed,
                    modifiers: Default::default(),
                })],
                size(),
                &theme,
                &text,
            );
        };
        press(&mut app);
        press(&mut app);
        assert_eq!(app.view().selected_text(), Some("beta"));
    }

    #[test]
    fn ctrl_arrows_and_ctrl_backspace_work_on_tokens() {
        let mut app = App::new();
        app.new_file();
        app.doc_mut().insert_text("foo->bar");
        let theme = theme();
        let text = TextEngine::none();
        let ctrl = Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let press = |app: &mut App, keysym: u32| {
            handle_events(
                app,
                &[Event::Key(KeyEvent {
                    keysym,
                    keycode: 0,
                    text: None,
                    state: ButtonState::Pressed,
                    modifiers: ctrl,
                    repeat: false,
                })],
                size(),
                &theme,
                &text,
            );
        };
        press(&mut app, 0xff51); // Ctrl+← → początek „bar”
        assert_eq!(app.view().cursor(), 5);
        press(&mut app, 0xff08); // Ctrl+Backspace → usuwa „->”
        assert_eq!(app.view().text(), "foobar");
        assert_eq!(app.view().cursor(), 3);
    }

    #[test]
    fn paste_history_is_mru_and_deduplicated() {
        let mut app = App::new();
        app.remember_paste("one");
        app.remember_paste("two");
        app.remember_paste("one");
        app.remember_paste("   ");
        assert_eq!(app.paste_history, vec!["one".to_owned(), "two".to_owned()]);
    }

    #[test]
    fn clipboard_palette_pastes_the_chosen_entry() {
        let mut app = App::new();
        app.new_file();
        app.remember_paste("first");
        app.remember_paste("second");
        let theme = theme();
        let text = TextEngine::none();
        let press = |app: &mut App, keysym: u32, modifiers: Modifiers| {
            handle_events(
                app,
                &[Event::Key(KeyEvent {
                    keysym,
                    keycode: 0,
                    text: None,
                    state: ButtonState::Pressed,
                    modifiers,
                    repeat: false,
                })],
                size(),
                &theme,
                &text,
            );
        };
        press(
            &mut app,
            0x76,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        assert!(app.paste_menu.is_some());
        press(&mut app, 0xff54, Default::default()); // Down → starszy wpis
        press(&mut app, 0xff0d, Default::default()); // Enter
        assert_eq!(app.doc().view.text(), "first");
        assert_eq!(app.paste_history.first().map(String::as_str), Some("first"));
    }

    #[test]
    fn escape_closes_the_clipboard_palette() {
        let mut app = App::new();
        app.remember_paste("x");
        app.open_paste_menu();
        let theme = theme();
        let text = TextEngine::none();
        handle_events(
            &mut app,
            &[Event::Key(KeyEvent {
                keysym: 0xff1b,
                keycode: 0,
                text: None,
                state: ButtonState::Pressed,
                modifiers: Default::default(),
                repeat: false,
            })],
            size(),
            &theme,
            &text,
        );
        assert!(app.paste_menu.is_none());
    }

    #[test]
    fn paint_draws_the_clipboard_palette() {
        let mut app = App::new();
        app.remember_paste("copied text");
        app.open_paste_menu();
        let theme = theme();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        paint(&mut app, &mut scene, size(), &theme, &text);
        assert!(app.paste_menu.is_some());
    }

    #[test]
    fn alt_drag_selects_a_column_block() {
        let mut app = App::new();
        app.new_file();
        app.doc_mut().insert_text("aaa\nbbb\nccc");
        let theme = theme();
        let text = TextEngine::mono();
        let lay = test_layout(&app, &theme);
        let metrics = app.view().metrics(lay.editor, &theme, &text);
        let start = Point::new(
            metrics.text_area.x() + metrics.char_width * 1.5,
            metrics.text_area.y() + metrics.line_height * 0.5,
        );
        let end = Point::new(
            metrics.text_area.x() + metrics.char_width * 2.5,
            metrics.text_area.y() + metrics.line_height * 2.5,
        );
        handle_events(
            &mut app,
            &[Event::PointerButton(PointerEvent {
                position: start,
                button: PointerButton::Left,
                state: ButtonState::Pressed,
                modifiers: Modifiers {
                    alt: true,
                    ..Default::default()
                },
            })],
            size(),
            &theme,
            &text,
        );
        handle_events(
            &mut app,
            &[Event::PointerMotion {
                position: end,
                modifiers: Default::default(),
            }],
            size(),
            &theme,
            &text,
        );
        assert_eq!(app.view().rect_selection(), Some((0, 1, 2, 2)));
        assert_eq!(app.doc().copy().as_deref(), Some("a\nb\nc"));
        handle_events(
            &mut app,
            &[Event::PointerButton(PointerEvent {
                position: end,
                button: PointerButton::Left,
                state: ButtonState::Released,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
        assert!(!app.dragging_rect);
    }

    #[test]
    fn alt_up_moves_the_line_and_ctrl_shift_k_deletes_it() {
        let mut app = App::new();
        app.new_file();
        app.doc_mut().insert_text("one\ntwo");
        let theme = theme();
        let text = TextEngine::none();
        let press = |app: &mut App, keysym: u32, modifiers: Modifiers| {
            handle_events(
                app,
                &[Event::Key(KeyEvent {
                    keysym,
                    keycode: 0,
                    text: None,
                    state: ButtonState::Pressed,
                    modifiers,
                    repeat: false,
                })],
                size(),
                &theme,
                &text,
            );
        };
        press(
            &mut app,
            0xff52,
            Modifiers {
                alt: true,
                ..Default::default()
            },
        );
        assert_eq!(app.doc().view.text(), "two\none");
        press(
            &mut app,
            0x6b,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(app.doc().view.text(), "one");
    }

    #[test]
    fn goto_dialog_accepts_typed_characters() {
        // Ten sam kontrakt w dialogu „Idź do linii”: tekst z `KeyEvent.text`.
        let mut app = App::new();
        app.open_goto_dialog();
        let theme = theme();
        let text = TextEngine::none();
        let typed: Vec<Event> = [0x31u32, 0x32]
            .into_iter()
            .map(|keysym| {
                Event::Key(KeyEvent {
                    keysym,
                    keycode: 0,
                    text: Some(char::from(keysym as u8).to_string()),
                    state: ButtonState::Pressed,
                    modifiers: Default::default(),
                    repeat: false,
                })
            })
            .collect();
        handle_events(&mut app, &typed, size(), &theme, &text);
        assert_eq!(
            app.goto.as_ref().map(|dialog| dialog.entry.text()),
            Some("12")
        );
    }

    #[test]
    fn header_menu_dismisses_plugin_panels_and_settings() {
        let mut app = App::new();
        app.plugin_ui.open = true;
        app.settings_open = true;
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        handle_events(
            &mut app,
            &[Event::PointerButton(PointerEvent {
                position: lay.menu.center(),
                button: PointerButton::Left,
                state: ButtonState::Pressed,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
        assert!(
            !app.plugin_ui.open,
            "panel wtyczek nie może zostać pod menu"
        );
        assert!(!app.settings_open, "ustawienia nie mogą prześwitywać");
        assert!(app.menu_open);
    }

    #[test]
    fn right_click_on_a_plugin_tile_opens_menu_over_the_panel() {
        let mut app = chat_app();
        app.plugin_ui.open = true;
        let theme = theme();
        let lay = test_layout(&app, &theme);
        // Kafelek wtyczki: PAD (6) + połowa boku kafelka (17).
        let position = Point::new(lay.rail.center().x, lay.rail.y() + 6.0 + 17.0);
        right_click(&mut app, position);
        assert!(
            app.plugin_ui.rail_menu.is_some(),
            "PPM musi otworzyć menu szyny mimo otwartego panelu wtyczki"
        );
    }

    #[test]
    fn find_clear_button_empties_the_query() {
        let (dir, mut app) = tree_app();
        app.open_path(dir.join("README.md"));
        app.toggle_find();
        app.find.as_mut().unwrap().entry.set_text("Test");
        app.refresh_find();
        assert!(!app.find.as_ref().unwrap().matches.is_empty());

        let theme = theme();
        let lay = test_layout(&app, &theme);
        let clear = app
            .find
            .as_ref()
            .unwrap()
            .entry
            .clear_rect(lay.find_entry, &theme)
            .center();
        click(&mut app, clear);

        assert!(
            app.find.as_ref().unwrap().entry.is_empty(),
            "„×” czyści frazę w polu szukania"
        );
        assert!(app.find.as_ref().unwrap().matches.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tree_app() -> (std::path::PathBuf, App) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "luna-editor-tree-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.join("README.md"), "# Test\n").unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut app = App::new();
        app.workspace.set_root(dir.clone());
        (dir, app)
    }

    fn row_index(app: &App, name: &str) -> usize {
        app.workspace
            .rows
            .iter()
            .position(|row| row.name == name)
            .expect("row in tree")
    }

    fn menu_panel(app: &App) -> Rect {
        let theme = theme();
        let text = TextEngine::none();
        let tree = app.tree_menu.as_ref().unwrap();
        let width = tree.menu.width(&text, &theme);
        tree.menu
            .place(tree.anchor, width, Rect::from_size(size()), &theme)
    }

    fn menu_item(app: &App, entry: usize) -> Rect {
        let theme = theme();
        app.tree_menu
            .as_ref()
            .unwrap()
            .menu
            .rows(menu_panel(app), &theme)
            .into_iter()
            .find(|row| row.entry == entry)
            .unwrap()
            .rect
    }

    fn two_docs() -> App {
        let mut app = App::new();
        app.new_file();
        app
    }

    #[test]
    fn clicking_a_tab_switches_document() {
        let mut app = two_docs();
        app.select_tab(0);
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        let segments = app.tabs.segments(lay.tabs, &text, &theme);
        assert_eq!(segments.len(), 2);
        click(&mut app, segments[1].center());
        assert_eq!(app.active, 1);
        assert_eq!(app.tabs.selected(), 1);
    }

    #[test]
    fn clicking_a_tab_close_button_closes_it() {
        let mut app = two_docs();
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        let segments = app.tabs.segments(lay.tabs, &text, &theme);
        let metrics = theme.metrics.tabs;
        let seg = segments[1];
        let close = Point::new(
            seg.right() - metrics.pad_x / 2.0 - metrics.close / 2.0,
            seg.center().y,
        );
        click(&mut app, close);
        assert_eq!(app.docs.len(), 1);
        assert_eq!(app.active, 0);
    }

    #[test]
    fn header_drag_starts_window_move_on_tabs_and_empty_space() {
        let mut app = App::new();
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        let seg = app.tabs.segments(lay.tabs, &text, &theme)[0];
        click(&mut app, seg.center());
        assert!(app.pending.begin_move);

        app.pending.begin_move = false;
        click(
            &mut app,
            Point::new(lay.tabs.right() - 4.0, lay.tabs.center().y),
        );
        assert!(app.pending.begin_move);
    }

    fn chat_app() -> App {
        let mut app = App::new();
        app.plugins.plugins = vec![crate::plugins::Plugin {
            dir: std::path::PathBuf::from("/tmp/ai-test"),
            id: "ai-test".into(),
            name: "AI Test".into(),
            version: "1".into(),
            author: String::new(),
            description: String::new(),
            entry: "run.sh".into(),
            interpreter: Some("sh".into()),
            commands: Vec::new(),
            settings: Vec::new(),
            chat: true,
        }];
        app.chat.visible = true;
        app
    }

    #[test]
    fn dropping_a_file_opens_it_in_a_tab() {
        let dir = std::env::temp_dir().join("luna-editor-drop-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("upuszczony.txt");
        std::fs::write(&path, "treść\n").unwrap();

        let mut app = App::new();
        let theme = theme();
        let text = TextEngine::none();
        handle_events(
            &mut app,
            &[Event::Drop {
                position: Point::new(10.0, 10.0),
                paths: vec![path.clone()],
                copy: true,
            }],
            size(),
            &theme,
            &text,
        );
        assert!(app
            .docs
            .iter()
            .any(|doc| doc.path.as_deref() == Some(path.as_path())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chat_panel_shrinks_the_editor_and_opens_settings() {
        let mut app = chat_app();
        let theme = theme();
        let lay = test_layout(&app, &theme);
        assert!(lay.chat.width() > 0.0);
        assert!(lay.editor.right() <= lay.chat.x());
        assert_eq!(
            lay.chat_ai.width(),
            0.0,
            "ikona czatu jest w szynie, nie w nagłówku"
        );
        let mut scene = Scene::new();
        let text = TextEngine::none();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        crate::chat::paint(&mut app, &mut ctx, &lay);
        click(&mut app, lay.chat_gear.center());
        assert!(app.plugin_ui.form.is_some());
    }

    #[test]
    fn header_button_toggles_workspace() {
        let mut app = App::new();
        let theme = theme();
        let lay = test_layout(&app, &theme);
        assert!(app.workspace.visible);
        click(&mut app, lay.workspace_toggle.center());
        assert!(!app.workspace.visible);
        let hidden = test_layout(&app, &theme);
        assert_eq!(hidden.workspace.width(), 0.0);
        assert_eq!(hidden.editor.x(), CONTENT_MARGIN);
        assert_eq!(
            hidden.editor.right(),
            size().width - hidden.rail.width() - CONTENT_MARGIN
        );
        click(&mut app, lay.workspace_toggle.center());
        assert!(app.workspace.visible);
    }

    #[test]
    fn layout_does_not_overlap_at_common_sizes() {
        for size in [Size::new(1120.0, 760.0), Size::new(700.0, 500.0)] {
            for workspace_visible in [false, true] {
                for find_open in [false, true] {
                    for replace_open in [false, true] {
                        let theme = theme();
                        let lay = layout(
                            size,
                            &theme,
                            workspace_visible,
                            find_open,
                            replace_open,
                            false,
                            false,
                        );
                        assert!(lay.header.bottom() <= lay.editor.y());
                        assert!(lay.editor.bottom() <= lay.status.y());
                        assert!(lay.status.bottom() <= size.height);
                        assert!(lay.editor.right() <= size.width);
                        assert!(lay.tabs.right() <= lay.menu.x());
                        assert!(lay.workspace_toggle.right() <= lay.tabs.x());
                        if workspace_visible {
                            assert!(lay.workspace.right() <= lay.editor.x());
                            assert!(lay.workspace.bottom() <= lay.status.y());
                            assert!(lay.workspace_tree.bottom() <= lay.workspace_preview.y());
                        } else {
                            assert_eq!(lay.workspace.width(), 0.0);
                        }
                        if find_open {
                            assert!(lay.find_bar.bottom() <= lay.editor.y());
                            assert!(lay.find_bar.x() >= lay.workspace.right());
                            assert!(lay.find_entry.right() <= lay.find_toggle.x());
                            assert!(lay.find_toggle.right() <= lay.find_close.x());
                            if replace_open {
                                assert_eq!(lay.find_bar.height(), FIND_H * 2.0);
                                assert!(lay.find_replace_entry.right() <= lay.find_replace.x());
                                assert!(lay.find_replace.right() <= lay.find_replace_all.x());
                                assert!(lay.find_replace_all.right() <= lay.find_bar.right());
                            } else {
                                assert_eq!(lay.find_bar.height(), FIND_H);
                            }
                        } else {
                            assert_eq!(lay.find_bar.height(), 0.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn wheel_direction_matches_the_file_manager() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "luna-editor-wheel-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for index in 0..60 {
            std::fs::write(dir.join(format!("file-{index:02}.txt")), "x").unwrap();
        }
        let theme = theme();
        let text = TextEngine::none();
        let mut app = App::new();
        app.workspace.set_root(dir.clone());
        let lay = test_layout(&app, &theme);
        let tree_point = Point::new(lay.workspace_tree.x() + 10.0, lay.workspace_tree.y() + 40.0);
        handle_events(
            &mut app,
            &[Event::Scroll(ScrollEvent {
                position: tree_point,
                dx: 0.0,
                dy: 10.0,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
        let down = app.workspace.scroll;
        assert!(down > 0.0, "rolka w dół przewija drzewo w dół");
        handle_events(
            &mut app,
            &[Event::Scroll(ScrollEvent {
                position: tree_point,
                dx: 0.0,
                dy: -10.0,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
        assert!(app.workspace.scroll < down);

        let long = "linia\n".repeat(200);
        let mut app = App::with_text(None, &long);
        app.reveal_cursor = false;
        let lay = test_layout(&app, &theme);
        handle_events(
            &mut app,
            &[Event::Scroll(ScrollEvent {
                position: lay.editor.center(),
                dx: 0.0,
                dy: 10.0,
                modifiers: Default::default(),
            })],
            size(),
            &theme,
            &text,
        );
        assert!(app.view().vertical_offset() > 0.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_dialog_applies_changes() {
        use crate::app::MENU_SETTINGS;
        let mut app = App::new();
        app.menu_action(MENU_SETTINGS);
        assert!(app.settings_open);
        let theme = theme();
        let mut scene = Scene::new();
        paint(&mut app, &mut scene, size(), &theme, &TextEngine::none());
        let lay = settings_layout(size(), &theme, &app.i18n().borrow());
        click(
            &mut app,
            Point::new(
                lay.tab_width.x() + lay.tab_width.width() / 6.0,
                lay.tab_width.center().y,
            ),
        );
        assert_eq!(app.prefs.tab_width, 2);
        assert_eq!(app.doc().view.tab_width(), 2);

        click(&mut app, lay.auto_indent.center());
        assert!(!app.prefs.auto_indent);
        click(&mut app, lay.show_hidden.center());
        assert!(app.prefs.show_hidden);
        click(&mut app, lay.skip_build.center());
        assert!(!app.prefs.skip_build_dirs);
        click(&mut app, lay.show_workspace.center());
        assert!(!app.prefs.show_workspace);
        assert!(!app.workspace.visible);

        click(&mut app, lay.done.center());
        assert!(!app.settings_open);
        assert!(settings_panel(size(), &theme, &app.i18n().borrow()).width() > 0.0);
    }

    #[test]
    fn paint_handles_all_panels() {
        let mut app = App::new();
        let theme = theme();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        paint(&mut app, &mut scene, size(), &theme, &text);
        app.toggle_workspace();
        app.toggle_workspace();
        app.toggle_find();
        paint(&mut app, &mut scene, size(), &theme, &text);
        app.show_about();
        paint(&mut app, &mut scene, size(), &theme, &text);
    }

    #[test]
    fn right_click_on_a_tree_row_opens_the_context_menu() {
        let (dir, mut app) = tree_app();
        let theme = theme();
        let lay = test_layout(&app, &theme);
        let index = row_index(&app, "src");
        let anchor = workspace_row_anchor(&app, &lay, index).unwrap();
        right_click(&mut app, anchor.center());
        assert!(app.tree_menu.is_some());
        assert_eq!(app.workspace.selected, Some(dir.join("src")));
        assert!(app.workspace_focused);

        // Klik poza panelem zamyka menu bez akcji.
        right_click(
            &mut app,
            Point::new(size().width - 3.0, size().height - 3.0),
        );
        assert!(app.tree_menu.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn context_menu_new_file_starts_the_name_prompt() {
        let (dir, mut app) = tree_app();
        let theme = theme();
        let lay = test_layout(&app, &theme);
        let index = row_index(&app, "README.md");
        let anchor = workspace_row_anchor(&app, &lay, index).unwrap();
        right_click(&mut app, anchor.center());

        let item = menu_item(&app, TREE_NEW_FILE);
        click(&mut app, item.center());
        assert!(app.tree_menu.is_none());
        assert_eq!(app.prompt.as_ref().unwrap().kind, PromptKind::NewFile);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn context_menu_delete_asks_before_removing() {
        let (dir, mut app) = tree_app();
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        let index = row_index(&app, "README.md");
        let anchor = workspace_row_anchor(&app, &lay, index).unwrap();
        right_click(&mut app, anchor.center());

        let item = menu_item(&app, TREE_DELETE);
        click(&mut app, item.center());
        assert!(app.pending_delete.is_some());

        let confirm = {
            let (_, dialog) = app.pending_delete.as_ref().unwrap();
            dialog.rects(size(), &theme, &text).buttons[0].center()
        };
        click(&mut app, confirm);
        assert!(app.pending_delete.is_none());
        assert!(!dir.join("README.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_bar_replaces_all_matches() {
        let mut app = App::with_text(None, "ala Ala ala");
        app.toggle_find();
        app.find.as_mut().unwrap().entry.set_text("ala");
        app.refresh_find();
        let theme = theme();
        let lay = test_layout(&app, &theme);
        click(&mut app, lay.find_toggle.center());
        let find = app.find.as_ref().unwrap();
        assert!(find.replace_open);
        assert!(find.replace.is_focused());
        let text = TextEngine::none();
        let key = |keysym: u32, value: Option<&str>| KeyEvent {
            keysym,
            keycode: 0,
            text: value.map(str::to_owned),
            state: ButtonState::Pressed,
            modifiers: Modifiers::default(),
            repeat: false,
        };
        handle_events(
            &mut app,
            &[Event::Key(key(0x58, Some("X")))],
            size(),
            &theme,
            &text,
        );
        assert_eq!(app.find.as_ref().unwrap().replace.text(), "X");
        let lay = test_layout(&app, &theme);
        click(&mut app, lay.find_replace_all.center());
        assert_eq!(app.view().text(), "X X X");
        assert!(app.find.as_ref().unwrap().matches.is_empty());
    }

    #[test]
    fn enter_in_replace_field_replaces_current_and_moves_on() {
        let mut app = App::with_text(None, "a a a");
        app.toggle_find();
        app.find.as_mut().unwrap().entry.set_text("a");
        app.refresh_find();
        app.open_replace();
        app.find.as_mut().unwrap().replace.set_text("b");
        let theme = theme();
        let text = TextEngine::none();
        let enter = KeyEvent {
            keysym: 0xff0d,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: Modifiers::default(),
            repeat: false,
        };
        handle_events(&mut app, &[Event::Key(enter)], size(), &theme, &text);
        assert_eq!(app.view().text(), "b a a");
        assert_eq!(app.view().selection(), Some((2, 3)));
    }

    #[test]
    fn prompt_can_be_cancelled_with_the_button() {
        let (dir, mut app) = tree_app();
        let theme = theme();
        let text = TextEngine::none();
        app.begin_prompt(PromptKind::NewFile, dir.clone());
        let label = app.prompt.as_ref().unwrap().kind.submit_label(&app);
        let lay = prompt_layout(size(), &theme, &text, &label, &app.i18n().borrow());
        click(&mut app, lay.cancel.center());
        assert!(app.prompt.is_none());
        assert!(dir.join("README.md").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paint_handles_tree_menu_and_prompt() {
        let (dir, mut app) = tree_app();
        let theme = theme();
        let text = TextEngine::none();
        let lay = test_layout(&app, &theme);
        let index = row_index(&app, "src");
        let anchor = workspace_row_anchor(&app, &lay, index).unwrap();
        app.open_tree_menu(index, anchor);
        let mut scene = Scene::new();
        paint(&mut app, &mut scene, size(), &theme, &text);
        app.tree_menu = None;
        app.begin_prompt(PromptKind::NewFolder, dir.clone());
        paint(&mut app, &mut scene, size(), &theme, &text);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
