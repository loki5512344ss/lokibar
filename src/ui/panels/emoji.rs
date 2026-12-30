//! Emoji grid with search, groups and skin tones.

use super::Ctx;
use crate::sys::tools::emoji::TABS;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;

pub const EMOJI_COLUMNS: usize = 12;
const ROWS: usize = 7;
const CELL: f32 = 50.0;
const ROW: f32 = 46.0;
const HANDS: [&str; 6] = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx {
        theme, model, area, ..
    } = *ctx;
    let x = area.x + (area.w - CELL * EMOJI_COLUMNS as f32) / 2.0;
    let field = Area::new(area.x + 16.0, area.y + 16.0, area.w - 32.0, 36.0);
    canvas.rect(field, 10.0, theme.foreground, ctx.fade(28));
    let mid = field.y + 18.0;
    canvas.icon(
        Glyph::Search,
        18.0,
        field.x + 18.0,
        mid,
        theme.accent,
        ctx.alpha,
    );
    let empty = model.query.is_empty();
    let shown = if empty {
        "Найти эмодзи"
    } else {
        &model.query
    };
    let alpha = if empty { 90 } else { 255 };
    ctx.label(canvas, shown, 14.0, field.x + 36.0, mid, alpha);

    let width = (area.w - 32.0) / TABS.len() as f32;
    let top = field.y + 44.0;
    for (i, icon) in TABS.iter().enumerate() {
        let button = Area::new(field.x + i as f32 * width + 2.0, top, width - 4.0, 34.0);
        if i == model.emoji_tab && empty {
            canvas.rect(button, 17.0, theme.accent, ctx.fade(90));
        }
        canvas.emoji(icon, 18.0, button.x + button.w / 2.0, top + 17.0, ctx.alpha);
        regions.push((button, Action::EmojiTab(i)));
    }

    let found = model.emoji_found();
    let grid = top + 42.0;
    if found.is_empty() {
        let text = if empty {
            "Здесь будут недавние"
        } else {
            "Ничего нет"
        };
        let (cx, y) = (area.x + area.w / 2.0, grid + 100.0);
        canvas.centered(text, 14.0, cx, y, theme.foreground, ctx.fade(120));
    }
    let first = (model.selected / EMOJI_COLUMNS).saturating_sub(ROWS - 1) * EMOJI_COLUMNS;
    let shown = found
        .iter()
        .enumerate()
        .skip(first)
        .take(ROWS * EMOJI_COLUMNS);
    for (index, emoji) in shown {
        let slot = index - first;
        let cell = Area::new(
            x + (slot % EMOJI_COLUMNS) as f32 * CELL,
            grid + (slot / EMOJI_COLUMNS) as f32 * ROW,
            CELL - 2.0,
            ROW - 2.0,
        );
        if index == model.selected {
            canvas.rect(cell, 12.0, theme.accent, ctx.fade(80));
        }
        let (cx, cy) = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
        canvas.emoji(emoji.shown(model.tone), 28.0, cx, cy, ctx.alpha);
        regions.push((cell, Action::Emoji(index)));
    }

    let y = area.y + area.h - 26.0;
    for (tone, hand) in HANDS.iter().enumerate() {
        let cx = area.x + area.w / 2.0 + (tone as f32 - 2.5) * 46.0;
        let button = Area::new(cx - 20.0, y - 18.0, 40.0, 36.0);
        if tone == model.tone {
            canvas.rect(button, 14.0, theme.accent, ctx.fade(90));
        }
        canvas.emoji(hand, 22.0, cx, y, ctx.alpha);
        regions.push((button, Action::Tone(tone)));
    }
}
