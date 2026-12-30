//! Notification toast and tray context menu.

use lokibar_dbus::{MenuItem, Toggle};

use super::Ctx;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;

pub(super) const MENU_ROW: f32 = 30.0;
pub(super) const MENU_ROWS: usize = 14;

pub(super) fn toast(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Some(note) = &ctx.model.toast else { return };
    let (theme, area) = (ctx.theme, ctx.area);
    let (x, w) = (area.x + 18.0, area.w - 36.0);
    let app = canvas.text.fit(&note.app_name, 12.0, w);
    canvas.text(&app, 12.0, x, area.y + 20.0, theme.accent, ctx.alpha);
    let summary = canvas.text.fit(&note.summary, 15.0, w);
    canvas.text(
        &summary,
        15.0,
        x,
        area.y + 44.0,
        theme.foreground,
        ctx.alpha,
    );
    let body = note.body.replace('\n', " ");
    let body = canvas.text.fit(&body, 13.0, w);
    canvas.text(
        &body,
        13.0,
        x,
        area.y + 68.0,
        theme.foreground,
        ctx.fade(170),
    );
    regions.push((area, Action::Dismiss(note.id)));
}

pub(super) fn menu_rows(items: &[MenuItem]) -> impl Iterator<Item = &MenuItem> {
    // Submenus are flattened: their entries follow the parent row.
    items
        .iter()
        .flat_map(|i| std::iter::once(i).chain(i.children.iter()))
        .filter(|i| !i.separator)
        .take(MENU_ROWS)
}

pub(super) fn menu(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Some((_, items)) = &ctx.model.menu else {
        return;
    };
    let (theme, area) = (ctx.theme, ctx.area);
    let mut y = area.y + 8.0;
    for item in menu_rows(items) {
        let row = Area::new(area.x + 8.0, y, area.w - 16.0, MENU_ROW);
        let checked = matches!(item.toggle, Toggle::Check(true) | Toggle::Radio(true));
        let label = canvas.text.fit(&item.label, 13.0, row.w - 40.0);
        let alpha = if item.enabled { 255 } else { 100 };
        let mid = y + MENU_ROW / 2.0;
        canvas.text(
            &label,
            13.0,
            row.x + 10.0,
            mid,
            theme.foreground,
            ctx.fade(alpha),
        );
        if checked {
            let x = row.x + row.w - 16.0;
            canvas.icon(Glyph::Check, 14.0, x, mid, theme.accent, ctx.alpha);
        }
        if item.enabled && item.children.is_empty() {
            regions.push((row, Action::MenuItem(item.id)));
        }
        y += MENU_ROW;
    }
}

const NOTE: f32 = 54.0;

/// Notification list on the right side of the dashboard.
pub(super) fn history(
    canvas: &mut Canvas,
    ctx: &Ctx,
    column: Area,
    regions: &mut Vec<(Area, Action)>,
) {
    let (theme, model) = (ctx.theme, ctx.model);
    let (x, w) = (column.x, column.w);
    let head = column.y + 14.0;
    canvas.text("Уведомления", 14.0, x, head, theme.foreground, ctx.alpha);
    let clear = Area::new(x + w - 64.0, head - 13.0, 64.0, 26.0);
    canvas.rect(clear, 13.0, theme.foreground, ctx.fade(20));
    let cx = clear.x + clear.w / 2.0;
    canvas.centered("Стереть", 11.0, cx, head, theme.foreground, ctx.alpha);
    regions.push((clear, Action::ClearHistory));

    let mut y = head + 24.0;
    if model.history.is_empty() {
        let cx = x + w / 2.0;
        canvas.centered("Пусто", 13.0, cx, y + 30.0, theme.foreground, ctx.fade(110));
    }
    let rows = ((column.y + column.h - y) / (NOTE + 6.0)) as usize;
    for note in model.history.iter().take(rows) {
        let row = Area::new(x, y, w, NOTE);
        canvas.rect(row, 12.0, theme.foreground, ctx.fade(18));
        let title = format!("{}: {}", note.app_name, note.summary);
        let title = canvas.text.fit(&title, 13.0, w - 20.0);
        canvas.text(
            &title,
            13.0,
            x + 10.0,
            y + 16.0,
            theme.foreground,
            ctx.alpha,
        );
        let body = note.body.replace('\n', " ");
        let body = canvas.text.fit(&body, 12.0, w - 20.0);
        canvas.text(
            &body,
            12.0,
            x + 10.0,
            y + 35.0,
            theme.foreground,
            ctx.fade(150),
        );
        regions.push((row, Action::Forget(note.id)));
        y += NOTE + 6.0;
    }
}

pub(super) fn osd(canvas: &mut Canvas, ctx: &Ctx) {
    let area = ctx.area;
    let (volume, muted) = ctx.model.stats.volume.unwrap_or_default();
    let mid = area.y + area.h / 2.0;
    let glyph = if muted { Glyph::Muted } else { Glyph::Volume };
    let color = ctx.theme.accent;
    canvas.icon(glyph, 22.0, area.x + 26.0, mid, color, ctx.alpha);
    let track = Area::new(area.x + 48.0, mid - 4.0, area.w - 108.0, 8.0);
    ctx.meter(canvas, track, f32::from(volume.min(100)) / 100.0);
    let text = format!("{volume}%");
    ctx.label(canvas, &text, 13.0, track.x + track.w + 12.0, mid, 255);
}
