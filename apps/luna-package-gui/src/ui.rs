//! Rysowanie okna i obsługa zdarzeń.

use libluna::core::style::weight;
use libluna::core::{IconTheme, WindowEvent};
use libluna::prelude::*;
use libluna::render::TextLayout;
use libluna::widgets::{
    centered_modal, edge_scrollbar_viewport, ellipsize, ellipsize_weighted, hover_fill,
    paint_close_button, paint_glass_card, paint_icon_themed, paint_inner_surface, paint_modal_card,
    scrollbar_hover_at, Button, ButtonVariant, ControlsSide, HeaderBar, IconName, PaintCtx,
    Toolbar, ToolbarState, WindowControl,
};

use crate::app::{App, PendingInstall};
use crate::picker::{Picker, ROW_H as PICK_ROW_H};

const ROW_H: f64 = 70.0;
const ROW_GAP: f64 = 8.0;
const MARGIN: f64 = 12.0;
const PANEL_GAP: f64 = 10.0;

// Keysyms XKB.
const KEY_ESCAPE: u32 = 0xff1b;
const KEY_RETURN: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_TAB: u32 = 0xff09;
const KEY_BACKSPACE: u32 = 0xff08;
const KEY_DELETE: u32 = 0xffff;
const KEY_HOME: u32 = 0xff50;
const KEY_UP: u32 = 0xff52;
const KEY_DOWN: u32 = 0xff54;
const KEY_LEFT: u32 = 0xff51;
const KEY_RIGHT: u32 = 0xff53;
const KEY_END: u32 = 0xff57;

struct Chrome {
    header: Rect,
    controls: Rect,
    browse: Rect,
    entry: Rect,
    add: Rect,
    detect: Rect,
    body: Rect,
    status: Rect,
}

fn chrome(size: Size, theme: &Theme, has_status: bool) -> Chrome {
    let header_h = theme.metrics.headerbar.height;
    let header = Rect::from_xywh(0.0, 0.0, size.width, header_h);
    let bh = theme.metrics.button.height;
    let pad = 14.0;
    let controls = Rect::from_xywh(
        MARGIN,
        header_h + 10.0,
        (size.width - 2.0 * MARGIN).max(0.0),
        bh + 46.0,
    );
    let row_y = controls.y() + 12.0;
    let browse = Rect::from_xywh(controls.x() + pad, row_y, 168.0, bh);
    let add = Rect::from_xywh(controls.right() - pad - 96.0, row_y, 96.0, bh);
    let entry_x = browse.right() + 10.0;
    let entry_w = (add.x() - 10.0 - entry_x).max(120.0);
    let entry = Rect::from_xywh(entry_x, row_y, entry_w, bh);
    let detect = Rect::from_xywh(
        controls.x() + pad,
        row_y + bh + 6.0,
        (controls.width() - 2.0 * pad).max(0.0),
        18.0,
    );

    let status_h = if has_status { 28.0 } else { 0.0 };
    let status = Rect::from_xywh(0.0, size.height - status_h, size.width, status_h);
    let body_top = controls.bottom() + PANEL_GAP;
    let body_bottom = (size.height - status_h - PANEL_GAP).max(body_top);
    let body = Rect::from_xywh(
        MARGIN,
        body_top,
        (size.width - 2.0 * MARGIN).max(0.0),
        (body_bottom - body_top).max(0.0),
    );

    Chrome {
        header,
        controls,
        browse,
        entry,
        add,
        detect,
        body,
        status,
    }
}

/// Wewnętrzny obszar listy paczek (karta listy + margines wewnętrzny).
fn list_rect(body: Rect) -> Rect {
    body.deflate(Insets::splat(12.0))
}

/// Standardowy przycisk zamknięcia w nagłówku modala.
fn modal_close(card: Rect) -> Rect {
    Rect::from_xywh(card.right() - 22.0 - 28.0, card.y() + 20.0, 28.0, 28.0)
}

/// Tytuł modala obok kafelkowej ikony.
fn modal_title(ctx: &mut PaintCtx, tile: Rect, title: &str, right_x: f64, theme: &Theme) {
    ctx.label_left_fit(
        tile.right() + 12.0,
        tile.center().y,
        title,
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
        (right_x - 10.0 - (tile.right() + 12.0)).max(0.0),
    );
}

struct Row {
    card: Rect,
    run: Rect,
    info: Rect,
    remove: Rect,
    text_w: f64,
}

fn row_layout(y: f64, body: Rect, theme: &Theme) -> Row {
    let card = Rect::from_xywh(body.x(), y, body.width(), ROW_H);
    let bh = (theme.metrics.button.height - 4.0).max(26.0);
    let by = card.y() + (ROW_H - bh) / 2.0;
    let pad = 14.0;
    let gap = 8.0;
    let remove = Rect::from_xywh(card.right() - pad - 74.0, by, 74.0, bh);
    let info = Rect::from_xywh(remove.x() - gap - 66.0, by, 66.0, bh);
    let run = Rect::from_xywh(info.x() - gap - 92.0, by, 92.0, bh);
    // Miejsce na ikonę formatu (36 px + odstęp) po lewej stronie wiersza.
    let text_w = (run.x() - card.x() - pad - 36.0 - 12.0 - 12.0).max(40.0);
    Row {
        card,
        run,
        info,
        remove,
        text_w,
    }
}

fn row_at(app: &App, body: Rect, theme: &Theme, point: Point) -> Option<(usize, Row)> {
    let index = app.package_at(body, ROW_H, ROW_GAP, point)?;
    let y = body.y() + index as f64 * (ROW_H + ROW_GAP) - app.list_scroll.offset();
    Some((index, row_layout(y, body, theme)))
}

struct PickerLayout {
    card: Rect,
    tile: Rect,
    close: Rect,
    title: Rect,
    path: Rect,
    up: Rect,
    all: Rect,
    list: Rect,
    preview: Rect,
    cancel: Rect,
    add: Rect,
}

fn picker_layout(size: Size, theme: &Theme) -> PickerLayout {
    let w = (size.width - 96.0).clamp(420.0, 780.0);
    let h = (size.height - 96.0).clamp(360.0, 580.0);
    let card = centered_modal(size, w, h);
    let pad = 22.0;
    let bh = theme.metrics.button.height;

    let tile = Rect::from_xywh(card.x() + pad, card.y() + 20.0, 36.0, 36.0);
    let close = modal_close(card);
    let title = Rect::from_xywh(
        tile.right() + 12.0,
        tile.center().y - 13.0,
        (close.x() - 10.0 - (tile.right() + 12.0)).max(0.0),
        26.0,
    );
    let row_y = card.y() + 70.0;
    let up = Rect::from_xywh(card.right() - pad - 84.0, row_y, 84.0, bh);
    let all = Rect::from_xywh(up.x() - 8.0 - 140.0, row_y, 140.0, bh);
    let path = Rect::from_xywh(
        card.x() + pad,
        row_y,
        (all.x() - 8.0 - (card.x() + pad)).max(80.0),
        bh,
    );

    let list_top = row_y + bh + 12.0;
    let footer_h = bh + 34.0;
    let list_surface = Rect::from_xywh(
        card.x() + pad,
        list_top,
        w - 2.0 * pad,
        (card.bottom() - pad - footer_h - list_top).max(80.0),
    );
    let list = list_surface.deflate(Insets::splat(6.0));
    let preview = Rect::from_xywh(
        card.x() + pad,
        list_surface.bottom() + 6.0,
        w - 2.0 * pad,
        18.0,
    );

    let cancel = Rect::from_xywh(
        card.right() - pad - 90.0,
        card.bottom() - pad - bh,
        90.0,
        bh,
    );
    let add = Rect::from_xywh(cancel.x() - 8.0 - 96.0, cancel.y(), 96.0, bh);

    PickerLayout {
        card,
        tile,
        close,
        title,
        path,
        up,
        all,
        list,
        preview,
        cancel,
        add,
    }
}

fn info_card(size: Size, theme: &Theme) -> (Rect, Rect) {
    let w = (size.width - 140.0).clamp(420.0, 600.0);
    let h = (size.height - 120.0).clamp(340.0, 410.0);
    let card = centered_modal(size, w, h);
    let bh = theme.metrics.button.height;
    let done = Rect::from_xywh(
        card.right() - 22.0 - 116.0,
        card.bottom() - 18.0 - bh,
        116.0,
        bh,
    );
    (card, done)
}

struct InstallLayout {
    card: Rect,
    close: Rect,
    install_run: Rect,
    install_only: Rect,
    cancel: Rect,
    menu: Rect,
}

fn install_card(size: Size, theme: &Theme) -> InstallLayout {
    let w = (size.width - 140.0).clamp(480.0, 660.0);
    let h = (size.height - 140.0).clamp(340.0, 360.0);
    let card = centered_modal(size, w, h);
    let bh = theme.metrics.button.height;
    let pad = 22.0;
    let y = card.bottom() - pad - bh;
    let cancel = Rect::from_xywh(card.right() - pad - 84.0, y, 84.0, bh);
    let install_only = Rect::from_xywh(cancel.x() - 8.0 - 124.0, y, 124.0, bh);
    let install_run = Rect::from_xywh(install_only.x() - 8.0 - 164.0, y, 164.0, bh);
    let menu = Rect::from_xywh(card.x() + pad, install_run.y() - 30.0, 320.0, 22.0);
    InstallLayout {
        card,
        close: modal_close(card),
        install_run,
        install_only,
        cancel,
        menu,
    }
}

fn sync_list_height(app: &mut App) {
    let stride = ROW_H + ROW_GAP;
    let content = if app.packages.is_empty() {
        0.0
    } else {
        app.packages.len() as f64 * stride - ROW_GAP
    };
    app.list_scroll.set_content_height(content);
}

fn hovered(app: &App, rect: Rect) -> bool {
    app.pointer.is_some_and(|point| rect.contains(point))
}

fn paint_button(
    ctx: &mut PaintCtx,
    rect: Rect,
    label: &str,
    variant: ButtonVariant,
    hovered: bool,
) {
    let mut button = Button::new(label).variant(variant);
    button.set_hovered(hovered);
    button.paint(ctx, rect);
}

fn dash(value: &str) -> String {
    if value.trim().is_empty() {
        "-".to_owned()
    } else {
        value.to_owned()
    }
}

/// Rysuje całą klatkę.
pub fn paint(app: &mut App, scene: &mut Scene, size: Size, theme: &Theme, text: &dyn TextLayout) {
    let chrome = chrome(size, theme, app.status.is_some());
    let mut ctx = PaintCtx::new(scene, theme, text);

    ctx.scene.fill_rect(
        Rect::from_xywh(0.0, 0.0, size.width, size.height),
        theme.colors.window_bg,
    );

    let header = HeaderBar::new().controls(ControlsSide::Right);
    header.paint(&mut ctx, chrome.header, app.controls_hover);
    let toolbar = Toolbar::new()
        .icon(IconName::Archive)
        .title(app.tr("Packages"));
    let toolbar_area = header.controls_layout(chrome.header, theme).content;
    toolbar.paint(&mut ctx, toolbar_area, ToolbarState::pointer(app.pointer));

    paint_glass_card(&mut ctx, chrome.controls, theme.radius.large);
    paint_button(
        &mut ctx,
        chrome.browse,
        &app.tr("Add package…"),
        ButtonVariant::Suggested,
        hovered(app, chrome.browse),
    );
    paint_button(
        &mut ctx,
        chrome.add,
        &app.tr("Add"),
        ButtonVariant::Default,
        hovered(app, chrome.add),
    );
    app.entry.paint(&mut ctx, chrome.entry);

    if let Some(line) = &app.detect_line {
        let color = if app.detect_ok {
            theme.colors.success
        } else {
            theme.colors.error
        };
        let shown = ellipsize(
            line,
            chrome.detect.width(),
            theme.typography.caption.size,
            text,
        );
        ctx.label_left(
            chrome.detect.x(),
            chrome.detect.center().y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            color,
        );
    } else {
        let hint = app.tr("Drag a file here or point to a path — format detected automatically");
        let shown = ellipsize(
            &hint,
            chrome.detect.width(),
            theme.typography.caption.size,
            text,
        );
        ctx.label_left(
            chrome.detect.x(),
            chrome.detect.center().y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }

    paint_packages(&mut ctx, app, chrome.body, size, theme, text);

    if chrome.status.height() > 0.0 {
        ctx.scene.fill_rect(chrome.status, theme.colors.shade);
        ctx.scene.fill_rect(
            Rect::from_xywh(
                chrome.status.x(),
                chrome.status.y(),
                chrome.status.width(),
                1.0,
            ),
            theme.colors.border,
        );
    }
    if let Some((kind, message)) = &app.status {
        let shown = ellipsize(
            message,
            (chrome.status.width() - 2.0 * MARGIN).max(0.0),
            theme.typography.caption.size,
            text,
        );
        ctx.label_left(
            chrome.status.x() + MARGIN,
            chrome.status.center().y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            kind.color(theme),
        );
    }

    if let Some(picker) = &mut app.picker {
        paint_picker(&mut ctx, picker, size, theme, text);
    }
    if let Some(info) = &app.info {
        paint_info(&mut ctx, info, size, theme, text, app);
    }
    if let Some(pending) = &app.pending_install {
        paint_install(&mut ctx, pending, size, theme, text, app);
    }
}

fn paint_packages(
    ctx: &mut PaintCtx,
    app: &mut App,
    body: Rect,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    sync_list_height(app);
    let offset = app.list_scroll.offset();
    let stride = ROW_H + ROW_GAP;
    paint_glass_card(ctx, body, theme.radius.large);
    let list = list_rect(body);

    if app.packages.is_empty() {
        let center = list.center();
        let icon = Rect::from_xywh(center.x - 28.0, center.y - 82.0, 56.0, 56.0);
        IconTile::new(IconName::Archive).neutral().paint(ctx, icon);
        ctx.label_center(
            center.x,
            center.y - 8.0,
            &app.tr("No packages"),
            theme.typography.heading.size,
            weight::BOLD,
            theme.colors.text,
        );
        ctx.label_center(
            center.x,
            center.y + 18.0,
            &app.tr("Drag a file here or click “Add package…”"),
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
        return;
    }

    ctx.scene.push_clip(list);
    for (index, package) in app.packages.iter().enumerate() {
        let y = list.y() + index as f64 * stride - offset;
        if y + ROW_H < list.y() - 1.0 || y > list.bottom() + 1.0 {
            continue;
        }
        let row = row_layout(y, list, theme);
        let selected = app.selected == Some(index);
        paint_inner_surface(ctx, row.card, theme.radius.medium);
        if selected {
            ctx.scene.fill_rounded_rect(
                row.card,
                theme.radius.medium,
                theme.colors.accent.scale_alpha(0.12),
            );
            ctx.scene
                .stroke_rounded_rect(row.card, theme.radius.medium, 1.5, theme.colors.accent);
        }

        let tile_rect =
            Rect::from_xywh(row.card.x() + 14.0, row.card.center().y - 18.0, 36.0, 36.0);
        let tile = if selected {
            IconTile::new(IconName::Archive).accent()
        } else {
            IconTile::new(IconName::Archive).neutral()
        };
        tile.paint(ctx, tile_rect);
        let text_x = tile_rect.right() + 12.0;
        let title = ellipsize_weighted(
            &package.info.name,
            row.text_w,
            theme.typography.heading.size,
            weight::BOLD,
            text,
        );
        ctx.label_left(
            text_x,
            row.card.y() + 25.0,
            &title,
            theme.typography.heading.size,
            weight::BOLD,
            theme.colors.text,
        );
        let subtitle = format!(
            "{} • {} • {}",
            dash(&package.info.version),
            package.info.format,
            package.info.executable
        );
        let subtitle = ellipsize_weighted(
            &subtitle,
            row.text_w,
            theme.typography.caption.size,
            weight::NORMAL,
            text,
        );
        ctx.label_left(
            text_x,
            row.card.y() + 47.0,
            &subtitle,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );

        paint_button(
            ctx,
            row.run,
            &app.tr("Run"),
            ButtonVariant::Suggested,
            hovered(app, row.run),
        );
        paint_button(
            ctx,
            row.info,
            &app.tr("Info"),
            ButtonVariant::Default,
            hovered(app, row.info),
        );
        paint_button(
            ctx,
            row.remove,
            &app.tr("Remove"),
            ButtonVariant::Destructive,
            hovered(app, row.remove),
        );
    }
    ctx.scene.pop_clip();
    let bar_vp = edge_scrollbar_viewport(list, Rect::from_size(size), theme);
    let hovered = app
        .pointer
        .is_some_and(|p| scrollbar_hover_at(bar_vp, p, theme));
    app.list_scroll.set_hovered(hovered);
    app.list_scroll.paint_scrollbar(ctx, bar_vp);
}

fn paint_picker(
    ctx: &mut PaintCtx,
    picker: &mut Picker,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let lay = picker_layout(size, theme);
    paint_modal_card(ctx, size, lay.card.width(), lay.card.height());
    IconTile::new(IconName::Archive)
        .accent()
        .paint(ctx, lay.tile);
    ctx.label_left_fit(
        lay.title.x(),
        lay.title.center().y,
        &picker.tr("Select package"),
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
        lay.title.width(),
    );
    paint_close_button(ctx, lay.close, picker.pointer_hover(lay.close));

    paint_inner_surface(ctx, lay.path, theme.radius.medium);
    let dir_text = picker.dir.display().to_string();
    let dir_shown = ellipsize(
        &dir_text,
        lay.path.width() - 20.0,
        theme.typography.caption.size,
        text,
    );
    ctx.label_left(
        lay.path.x() + 10.0,
        lay.path.center().y,
        &dir_shown,
        theme.typography.caption.size,
        weight::NORMAL,
        theme.colors.text,
    );

    paint_button(
        ctx,
        lay.up,
        &picker.tr("Up"),
        ButtonVariant::Default,
        picker.pointer_hover(lay.up),
    );
    let all_label = if picker.show_all {
        picker.tr("All files: yes")
    } else {
        picker.tr("All files: no")
    };
    paint_button(
        ctx,
        lay.all,
        &all_label,
        if picker.show_all {
            ButtonVariant::Suggested
        } else {
            ButtonVariant::Default
        },
        picker.pointer_hover(lay.all),
    );

    picker
        .scroll
        .set_content_height(picker.entries.len() as f64 * PICK_ROW_H);
    let offset = picker.scroll.offset();

    let list_surface = lay.list.inflate(Insets::splat(6.0));
    paint_inner_surface(ctx, list_surface, theme.radius.medium);
    ctx.scene.push_clip(lay.list);
    if picker.entries.is_empty() {
        let no_files = picker.tr("No matching files");
        let message = picker.error.clone().unwrap_or(no_files);
        ctx.label_center(
            lay.list.center().x,
            lay.list.center().y,
            &message,
            theme.typography.body.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }
    for (index, entry) in picker.entries.iter().enumerate() {
        let y = lay.list.y() + index as f64 * PICK_ROW_H - offset;
        if y + PICK_ROW_H < lay.list.y() - 1.0 || y > lay.list.bottom() + 1.0 {
            continue;
        }
        let rect = Rect::from_xywh(
            lay.list.x(),
            y,
            (lay.list.width() - 10.0).max(0.0),
            PICK_ROW_H - 2.0,
        );
        let selected = picker.selected == Some(index);
        let hover = picker.pointer_hover(rect);
        if selected {
            ctx.scene.fill_rounded_rect(
                rect,
                theme.radius.small,
                theme.colors.accent.scale_alpha(0.16),
            );
            ctx.scene.stroke_rounded_rect(
                rect,
                theme.radius.small,
                1.0,
                theme.colors.accent.scale_alpha(0.45),
            );
        } else if hover {
            ctx.scene
                .fill_rounded_rect(rect, theme.radius.small, hover_fill(theme));
        }

        paint_icon_themed(
            ctx,
            if entry.is_dir {
                IconName::Folder
            } else {
                IconName::Archive
            },
            Rect::from_xywh(rect.x() + 10.0, rect.center().y - 8.0, 16.0, 16.0),
            if entry.is_dir {
                theme.colors.accent
            } else {
                theme.colors.dim_text
            },
            IconTheme::Monochrome,
        );
        let name = if entry.is_dir {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        let shown = ellipsize(
            &name,
            (rect.width() - 132.0).max(40.0),
            theme.typography.body.size,
            text,
        );
        ctx.label_left(
            rect.x() + 32.0,
            rect.center().y,
            &shown,
            theme.typography.body.size,
            weight::NORMAL,
            if entry.is_dir {
                theme.colors.accent
            } else {
                theme.colors.text
            },
        );

        if let Some(format) = entry.format {
            if format.is_supported() {
                let badge = format.name();
                let badge_w =
                    ctx.measure(badge, theme.typography.caption.size, weight::NORMAL) + 16.0;
                let badge_rect = Rect::from_xywh(
                    rect.right() - badge_w - 6.0,
                    rect.center().y - 10.0,
                    badge_w,
                    20.0,
                );
                ctx.scene
                    .fill_rounded_rect(badge_rect, theme.radius.small, theme.colors.shade);
                ctx.label_center(
                    badge_rect.center().x,
                    badge_rect.center().y,
                    badge,
                    theme.typography.caption.size,
                    weight::NORMAL,
                    theme.colors.dim_text,
                );
            }
        }
    }
    ctx.scene.pop_clip();
    let bar_vp = edge_scrollbar_viewport(lay.list, Rect::from_size(size), theme);
    picker.scroll.paint_scrollbar(ctx, bar_vp);

    let preview = picker.preview.clone().unwrap_or_default();
    if !preview.is_empty() {
        let shown = ellipsize(
            &preview,
            lay.preview.width(),
            theme.typography.caption.size,
            text,
        );
        let color = if picker.preview_ok {
            theme.colors.success
        } else {
            theme.colors.dim_text
        };
        ctx.label_left(
            lay.preview.x(),
            lay.preview.center().y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            color,
        );
    }

    paint_button(
        ctx,
        lay.cancel,
        &picker.tr("Cancel"),
        ButtonVariant::Default,
        picker.pointer_hover(lay.cancel),
    );
    paint_button(
        ctx,
        lay.add,
        &picker.tr("Add"),
        ButtonVariant::Suggested,
        picker.pointer_hover(lay.add),
    );
}

fn paint_info(
    ctx: &mut PaintCtx,
    package: &luna_package::registry::InstalledPackage,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    app: &App,
) {
    let (card, done) = info_card(size, theme);
    paint_modal_card(ctx, size, card.width(), card.height());
    let tile = Rect::from_xywh(card.x() + 22.0, card.y() + 20.0, 36.0, 36.0);
    IconTile::new(IconName::Info).accent().paint(ctx, tile);
    let close_x = modal_close(card);
    modal_title(ctx, tile, &app.tr("Package details"), close_x.x(), theme);
    paint_close_button(ctx, close_x, hovered_point(app.pointer, close_x));

    let mut lines = vec![
        ("ID".to_owned(), package.id.clone()),
        (app.tr("Name"), package.info.name.clone()),
        (app.tr("Version"), dash(&package.info.version)),
        (app.tr("Format"), package.info.format.clone()),
        (app.tr("Program"), package.info.executable.clone()),
        (app.tr("Launcher"), dash(&package.info.wrapper)),
        (app.tr("Root"), package.root.display().to_string()),
    ];
    if !package.info.wine_prefix.is_empty() {
        lines.push(("Wine".to_owned(), package.info.wine_prefix.clone()));
    }
    if !package.info.menu.is_empty() {
        lines.push((app.tr("Menu"), package.info.menu.clone()));
    }
    let inner = Rect::from_xywh(
        card.x() + 22.0,
        card.y() + 72.0,
        (card.width() - 44.0).max(0.0),
        (done.y() - 14.0 - (card.y() + 72.0)).max(0.0),
    );
    paint_inner_surface(ctx, inner, theme.radius.medium);
    let label_w = 92.0;
    let value_w = (inner.width() - 24.0 - label_w).max(40.0);
    let mut y = inner.y() + 18.0;
    let step = ((inner.height() - 28.0) / lines.len().max(1) as f64).clamp(20.0, 26.0);
    for (label, value) in lines {
        ctx.label_left(
            inner.x() + 12.0,
            y,
            &label,
            theme.typography.caption.size,
            weight::BOLD,
            theme.colors.dim_text,
        );
        let shown = ellipsize(&value, value_w, theme.typography.caption.size, text);
        ctx.label_left(
            inner.x() + 12.0 + label_w,
            y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
        y += step;
    }

    paint_button(
        ctx,
        done,
        &app.tr("Close dialog"),
        ButtonVariant::Suggested,
        hovered_point(app.pointer, done),
    );
}

fn hovered_point(pointer: Option<Point>, rect: Rect) -> bool {
    pointer.is_some_and(|point| rect.contains(point))
}

fn paint_install(
    ctx: &mut PaintCtx,
    pending: &PendingInstall,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    app: &App,
) {
    let lay = install_card(size, theme);
    paint_modal_card(ctx, size, lay.card.width(), lay.card.height());
    let pad = 22.0;
    let width = (lay.card.width() - 2.0 * pad).max(80.0);
    let tile = Rect::from_xywh(lay.card.x() + pad, lay.card.y() + 20.0, 36.0, 36.0);
    IconTile::new(IconName::Archive).accent().paint(ctx, tile);
    modal_title(
        ctx,
        tile,
        &app.tr("Package installer"),
        lay.close.x(),
        theme,
    );
    paint_close_button(ctx, lay.close, hovered_point(app.pointer, lay.close));

    let name = ellipsize_weighted(
        &pending.name,
        width,
        theme.typography.heading.size,
        weight::BOLD,
        text,
    );
    ctx.label_left(
        lay.card.x() + pad,
        lay.card.y() + 80.0,
        &name,
        theme.typography.heading.size,
        weight::BOLD,
        theme.colors.text,
    );

    let group = Rect::from_xywh(lay.card.x() + pad, lay.card.y() + 98.0, width, 78.0);
    paint_inner_surface(ctx, group, theme.radius.medium);
    let label_w = 78.0;
    let value_w = (group.width() - 24.0 - label_w).max(40.0);
    let mut y = group.y() + 18.0;
    let labels = [
        (app.tr("Format"), pending.format.name().to_owned()),
        (app.tr("Version"), dash(&pending.version)),
        (app.tr("File"), pending.path.display().to_string()),
    ];
    for (label, value) in labels {
        ctx.label_left(
            group.x() + 12.0,
            y,
            &label,
            theme.typography.caption.size,
            weight::BOLD,
            theme.colors.dim_text,
        );
        let shown = ellipsize(&value, value_w, theme.typography.caption.size, text);
        ctx.label_left(
            group.x() + 12.0 + label_w,
            y,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.text,
        );
        y += 22.0;
    }
    if !pending.description.is_empty() {
        let shown = ellipsize(
            &pending.description,
            width,
            theme.typography.caption.size,
            text,
        );
        ctx.label_left(
            lay.card.x() + pad,
            group.bottom() + 16.0,
            &shown,
            theme.typography.caption.size,
            weight::NORMAL,
            theme.colors.dim_text,
        );
    }

    let checkbox = Rect::from_xywh(lay.menu.x(), lay.menu.center().y - 9.0, 18.0, 18.0);
    ctx.scene
        .fill_rounded_rect(checkbox, 5.0, theme.colors.shade);
    ctx.scene.stroke_rounded_rect(
        checkbox,
        5.0,
        1.0,
        if pending.add_to_menu {
            theme.colors.accent
        } else {
            theme.colors.border
        },
    );
    if pending.add_to_menu {
        ctx.label_center(
            checkbox.center().x,
            checkbox.center().y,
            "✓",
            13.0,
            weight::BOLD,
            theme.colors.accent,
        );
    }
    ctx.label_left(
        lay.menu.x() + 26.0,
        lay.menu.center().y,
        &app.tr("Add to application menu"),
        theme.typography.body.size,
        weight::NORMAL,
        theme.colors.text,
    );

    paint_button(
        ctx,
        lay.install_run,
        &app.tr("Install and run"),
        ButtonVariant::Suggested,
        hovered_point(app.pointer, lay.install_run),
    );
    paint_button(
        ctx,
        lay.install_only,
        &app.tr("Install only"),
        ButtonVariant::Default,
        hovered_point(app.pointer, lay.install_only),
    );
    paint_button(
        ctx,
        lay.cancel,
        &app.tr("Cancel"),
        ButtonVariant::Default,
        hovered_point(app.pointer, lay.cancel),
    );
}

fn handle_press(
    app: &mut App,
    point: Point,
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
    chrome: &Chrome,
    header: &HeaderBar,
) {
    if app.pending_install.is_some() {
        let lay = install_card(size, theme);
        if lay.install_run.contains(point) {
            app.confirm_install(true);
        } else if lay.install_only.contains(point) {
            app.confirm_install(false);
        } else if lay.menu.contains(point) {
            if let Some(pending) = app.pending_install.as_mut() {
                pending.add_to_menu = !pending.add_to_menu;
            }
        } else if lay.close.contains(point)
            || lay.cancel.contains(point)
            || !lay.card.contains(point)
        {
            app.cancel_install();
        }
        return;
    }
    if app.info.is_some() {
        let (card, done) = info_card(size, theme);
        if done.contains(point) || modal_close(card).contains(point) || !card.contains(point) {
            app.info = None;
        }
        return;
    }
    if app.picker.is_some() {
        picker_press(app, point, size, theme);
        return;
    }

    if let Some(control) = header.control_at(chrome.header, theme, point) {
        match control {
            WindowControl::Minimize => app.pending_minimize = true,
            WindowControl::Maximize => app.pending_maximize = true,
            WindowControl::Close => app.pending_close = true,
        }
        return;
    }

    if chrome.browse.contains(point) {
        app.open_picker();
        return;
    }
    if chrome.add.contains(point) {
        app.install_entry();
        return;
    }
    if chrome.entry.contains(point) {
        app.entry_focused = true;
        app.entry.set_focused(true);
        app.entry
            .place_cursor(chrome.entry, theme, text, point, false);
        return;
    }

    if app.entry_focused {
        app.entry_focused = false;
        app.entry.set_focused(false);
    }

    if let Some((index, row)) = row_at(app, list_rect(chrome.body), theme, point) {
        if row.run.contains(point) {
            app.run_package(index);
        } else if row.info.contains(point) {
            app.info_package(index);
        } else if row.remove.contains(point) {
            app.remove_package(index);
        } else {
            app.selected = Some(index);
        }
        return;
    }

    if chrome.body.contains(point) {
        app.selected = None;
    } else if chrome.header.contains(point) {
        app.pending_move = true;
    }
}

fn picker_press(app: &mut App, point: Point, size: Size, theme: &Theme) {
    let lay = picker_layout(size, theme);
    if lay.cancel.contains(point) || lay.close.contains(point) {
        app.picker = None;
        return;
    }
    if lay.add.contains(point) {
        app.picker_add_selected();
        return;
    }
    let Some(picker) = app.picker.as_mut() else {
        return;
    };
    if lay.up.contains(point) {
        picker.go_up();
        return;
    }
    if lay.all.contains(point) {
        picker.show_all = !picker.show_all;
        picker.refresh();
        return;
    }
    if lay.list.contains(point) {
        if let Some(index) = picker_index_at(
            lay.list,
            picker.scroll.offset(),
            point,
            picker.entries.len(),
        ) {
            picker.click(index);
        }
        return;
    }
    if !lay.card.contains(point) {
        app.picker = None;
    }
}

fn picker_index_at(list: Rect, offset: f64, point: Point, count: usize) -> Option<usize> {
    if !list.contains(point) {
        return None;
    }
    let y = point.y - list.y() + offset;
    if y < 0.0 {
        return None;
    }
    let index = (y / PICK_ROW_H).floor() as usize;
    (index < count).then_some(index)
}

fn handle_scroll_event(
    app: &mut App,
    event: &Event,
    size: Size,
    theme: &Theme,
    chrome: &Chrome,
) {
    if app.pending_install.is_some() {
        return;
    }
    if app.info.is_some() {
        return;
    }
    if app.picker.is_some() {
        let lay = picker_layout(size, theme);
        if let Some(picker) = app.picker.as_mut() {
            picker
                .scroll
                .set_content_height(picker.entries.len() as f64 * PICK_ROW_H);
            picker
                .scroll
                .handle_scroll_smooth(event, lay.list, PICK_ROW_H, theme.reduce_motion);
        }
        return;
    }
    let list = list_rect(chrome.body);
    let bar_vp = edge_scrollbar_viewport(list, Rect::from_size(size), theme);
    let pos = match event {
        Event::Scroll(s) => s.position,
        Event::ScrollStop { position, .. } => *position,
        _ => return,
    };
    if list.contains(pos) || bar_vp.contains(pos) {
        let stride = ROW_H + ROW_GAP;
        let content = if app.packages.is_empty() {
            0.0
        } else {
            app.packages.len() as f64 * stride - ROW_GAP
        };
        app.list_scroll.set_content_height(content);
        match event {
            Event::Scroll(s) => {
                app.list_scroll
                    .on_scroll_smooth(s.notches_y() * stride, list, theme.reduce_motion);
            }
            Event::ScrollStop { vy, .. } => {
                app.list_scroll.fling(*vy, list, theme.reduce_motion);
            }
            _ => {}
        }
    }
}

/// Advances smooth scrolling & touchpad inertia for the package list / file picker.
pub fn tick_scroll(app: &mut App, dt: f64, size: Size, theme: &Theme) -> bool {
    if let Some(picker) = app.picker.as_mut() {
        let lay = picker_layout(size, theme);
        picker
            .scroll
            .set_content_height(picker.entries.len() as f64 * PICK_ROW_H);
        return picker.scroll.tick(dt, lay.list);
    }
    if !app.list_scroll.is_animating() {
        return false;
    }
    let chrome = chrome(size, theme, app.status.is_some());
    let list = list_rect(chrome.body);
    let stride = ROW_H + ROW_GAP;
    let content = if app.packages.is_empty() {
        0.0
    } else {
        app.packages.len() as f64 * stride - ROW_GAP
    };
    app.list_scroll.set_content_height(content);
    app.list_scroll.tick(dt, list)
}

fn handle_key(app: &mut App, key: &KeyEvent, size: Size, theme: &Theme) {
    if app.pending_install.is_some() {
        match key.keysym {
            KEY_ESCAPE => app.cancel_install(),
            KEY_RETURN | KEY_KP_ENTER => app.confirm_install(true),
            _ => {}
        }
        return;
    }
    if app.info.is_some() {
        if key.keysym == KEY_ESCAPE {
            app.info = None;
        }
        return;
    }

    if app.picker.is_some() {
        let lay = picker_layout(size, theme);
        match key.keysym {
            KEY_ESCAPE => {
                app.picker = None;
                return;
            }
            KEY_RETURN | KEY_KP_ENTER => {
                app.picker_add_selected();
                return;
            }
            _ => {}
        }
        if let Some(picker) = app.picker.as_mut() {
            match key.keysym {
                KEY_UP => picker.move_selection(-1),
                KEY_DOWN => picker.move_selection(1),
                KEY_BACKSPACE => picker.go_up(),
                _ => return,
            }
            reveal_picker_selection(picker, lay.list);
        }
        return;
    }

    if app.entry_focused {
        match key.keysym {
            KEY_ESCAPE => {
                app.entry_focused = false;
                app.entry.set_focused(false);
            }
            KEY_RETURN | KEY_KP_ENTER => app.install_entry(),
            KEY_BACKSPACE => app.entry.backspace(),
            KEY_DELETE => app.entry.delete_forward(),
            KEY_LEFT => app.entry.move_left_selecting(key.modifiers.shift),
            KEY_RIGHT => app.entry.move_right_selecting(key.modifiers.shift),
            KEY_HOME => app.entry.home(),
            KEY_END => app.entry.end(),
            KEY_TAB => {
                app.entry_focused = false;
                app.entry.set_focused(false);
            }
            0x61 if key.modifiers.ctrl => app.entry.select_all(),
            0x76 if key.modifiers.ctrl => app.pending_paste = true,
            _ => {
                if !key.modifiers.ctrl && !key.modifiers.alt {
                    if let Some(input) = &key.text {
                        app.entry.insert_str(input);
                    }
                }
            }
        }
        return;
    }

    match key.keysym {
        KEY_ESCAPE => app.pending_close = true,
        KEY_RETURN | KEY_KP_ENTER => app.open_picker(),
        _ => {}
    }
}

fn reveal_picker_selection(picker: &mut Picker, list: Rect) {
    let Some(index) = picker.selected else {
        return;
    };
    let top = index as f64 * PICK_ROW_H;
    let bottom = top + PICK_ROW_H;
    let offset = picker.scroll.offset();
    if top < offset {
        picker.scroll.set_offset(top, list);
    } else if bottom > offset + list.height() {
        picker.scroll.set_offset(bottom - list.height(), list);
    }
}

/// Obsługuje zdarzenia wejścia.
pub fn handle_events(
    app: &mut App,
    events: &[Event],
    size: Size,
    theme: &Theme,
    text: &dyn TextLayout,
) {
    let chrome = chrome(size, theme, app.status.is_some());
    let header = HeaderBar::new().controls(ControlsSide::Right);

    for event in events {
        match event {
            Event::Window(WindowEvent::CloseRequested) => app.pending_close = true,
            Event::PointerMotion { position, .. } => {
                app.pointer = Some(*position);
                if let Some(picker) = app.picker.as_mut() {
                    picker.set_pointer(Some(*position));
                }
                if app.picker.is_none() && app.info.is_none() {
                    app.controls_hover = header.control_at(chrome.header, theme, *position);
                }
            }
            Event::PointerLeave => {
                app.pointer = None;
                app.controls_hover = None;
                if let Some(picker) = app.picker.as_mut() {
                    picker.set_pointer(None);
                }
            }
            Event::PointerButton(button)
                if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
            {
                handle_press(app, button.position, size, theme, text, &chrome, &header);
            }
            Event::Scroll(_) | Event::ScrollStop { .. } => {
                handle_scroll_event(app, event, size, theme, &chrome);
            }
            Event::Key(key) if key.state == ButtonState::Pressed => {
                handle_key(app, key, size, theme)
            }
            Event::Text(input) => {
                if app.picker.is_none() && app.info.is_none() && app.entry_focused {
                    app.entry.insert_str(input);
                }
            }
            Event::Paste(input) => {
                if app.picker.is_none() && app.info.is_none() && app.entry_focused {
                    app.entry.insert_str(input);
                }
            }
            Event::Drop { paths, .. } => app.install_paths(paths, true),
            _ => {}
        }
    }
}
