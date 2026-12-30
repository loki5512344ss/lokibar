//! Screen page: pictures and wallpapers, and the exact 128x128 preview.

use super::{KbAction, Regions};
use crate::sys::kb::media::THUMB;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::panels::Ctx;

pub const PICTURE_COLUMNS: usize = 11;
const CELL: f32 = THUMB as f32 + 10.0;
const SIDE: f32 = 208.0;

/// Rows of pictures that fit on the page.
pub const PICTURE_ROWS: usize = 3;

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, body: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let theme = ctx.theme;
    let size = THUMB as f32;
    let rows = PICTURE_ROWS;
    let first = kb.scroll * PICTURE_COLUMNS;
    if kb.pictures.is_empty() {
        let (cx, cy) = (body.x + (body.w - SIDE) / 2.0, body.y + body.h / 2.0);
        canvas.icon(Glyph::Folder, 40.0, cx, cy, theme.foreground, ctx.fade(70));
    }
    let shown = kb.pictures.iter().enumerate().skip(first);
    for (slot, (at, picture)) in shown.take(rows * PICTURE_COLUMNS).enumerate() {
        let x = body.x + (slot % PICTURE_COLUMNS) as f32 * CELL;
        let y = body.y + (slot / PICTURE_COLUMNS) as f32 * CELL;
        let tile = Area::new(x, y, size, size);
        let chosen =
            kb.preview.as_ref().is_some_and(|p| p.path == picture.path) || kb.decoding == Some(at);
        let uploaded = kb.saved.screen.as_ref() == Some(&picture.path);
        if chosen || uploaded {
            let ring = Area::new(x - 3.0, y - 3.0, size + 6.0, size + 6.0);
            let alpha = if chosen { 255 } else { 110 };
            canvas.rect(ring, 14.0, theme.accent, ctx.fade(alpha));
            canvas.rect(tile, 12.0, theme.background, ctx.alpha);
        }
        match &picture.thumb {
            Some(thumb) => canvas.picture(thumb, tile, ctx.alpha),
            None => canvas.rect(tile, 12.0, theme.foreground, ctx.fade(24)),
        }
        if picture.own {
            let mark = Area::new(x + size - 22.0, y + 4.0, 18.0, 18.0);
            canvas.rect(mark, 9.0, theme.background, ctx.fade(200));
            canvas.icon(
                Glyph::Keyboard,
                12.0,
                mark.x + 9.0,
                mark.y + 9.0,
                theme.accent,
                ctx.alpha,
            );
        }
        regions.push((tile, Action::Kb(KbAction::Picture(at))));
    }
    let pages = kb.pictures.len().div_ceil(PICTURE_COLUMNS);
    if pages > rows {
        // A thin scroll bar beside the grid.
        let track = Area::new(
            body.x + PICTURE_COLUMNS as f32 * CELL + 4.0,
            body.y,
            4.0,
            body.h,
        );
        canvas.rect(track, 2.0, theme.foreground, ctx.fade(20));
        let h = track.h * rows as f32 / pages as f32;
        let top = track.y + (track.h - h) * kb.scroll as f32 / (pages - rows) as f32;
        canvas.rect(
            Area::new(track.x, top, 4.0, h),
            2.0,
            theme.accent,
            ctx.alpha,
        );
    }
    preview(canvas, ctx, body);
}

/// The picture as the keyboard will show it.
fn preview(canvas: &mut Canvas, ctx: &Ctx, body: Area) {
    let kb = &ctx.model.kb;
    let theme = ctx.theme;
    let column = Area::new(body.x + body.w - SIDE, body.y, SIDE, body.h);
    ctx.card(canvas, column);
    let side = 160.0;
    let screen = Area::new(
        column.x + (SIDE - side) / 2.0,
        column.y + (column.h - side) / 2.0,
        side,
        side,
    );
    let bezel = Area::new(screen.x - 6.0, screen.y - 6.0, side + 12.0, side + 12.0);
    canvas.rect(bezel, 14.0, [0, 0, 0], ctx.fade(230));
    let (cx, cy) = (screen.x + side / 2.0, screen.y + side / 2.0);
    match &kb.preview {
        Some(preview) => {
            let frame = kb.frame % preview.pictures.len().max(1);
            if let Some(picture) = preview.pictures.get(frame) {
                canvas.picture(picture, screen, ctx.alpha);
            }
        }
        None if kb.decoding.is_some() => {
            canvas.centered("…", 20.0, cx, cy, theme.foreground, ctx.fade(160));
        }
        None => canvas.icon(Glyph::Image, 36.0, cx, cy, theme.foreground, ctx.fade(60)),
    }
}
