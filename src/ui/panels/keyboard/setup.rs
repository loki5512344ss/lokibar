//! Settings page: sleep, key response, Fn mode, blocked keys and the clock.

use super::{Face, KbAction, Pick, Regions, button, caption, segments};
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::panels::Ctx;

const STEP: f32 = 58.0;
const H: f32 = 40.0;
/// Where controls start after the row caption.
const INDENT: f32 = 128.0;
const SLEEP: [u16; 4] = [0, 1, 5, 30];

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, body: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let system = &kb.draft.system;
    let half = (body.w - 40.0) / 2.0;
    let row = |column: f32, n: f32| {
        let x = body.x + column * (half + 40.0);
        Area::new(x + INDENT, body.y + 8.0 + n * STEP, half - INDENT, H)
    };
    let label = |canvas: &mut Canvas, column: f32, n: f32, glyph: Glyph, text: &str| {
        let x = body.x + column * (half + 40.0);
        let mid = body.y + 8.0 + n * STEP + H / 2.0;
        caption(canvas, ctx, glyph, x, mid);
        ctx.label(canvas, text, 14.0, x + 34.0, mid, 230);
    };
    let busy = kb.busy.is_some();

    label(canvas, 0.0, 0.0, Glyph::Sleep, "Сон");
    let faces = [
        Face::Text("Нет"),
        Face::Text("1 мин"),
        Face::Text("5 мин"),
        Face::Text("30 мин"),
    ];
    let at = SLEEP.iter().position(|&m| m == system.sleep);
    let pick = |i: usize| KbAction::Sleep(SLEEP[i.min(3)]);
    segments(
        canvas,
        ctx,
        row(0.0, 0.0),
        &faces,
        at,
        Some(&pick as Pick),
        regions,
    );

    label(canvas, 0.0, 1.0, Glyph::Timer, "Отклик");
    let faces = ["1", "2", "3", "4", "5"].map(Face::Text);
    let at = usize::from(system.response.clamp(1, 5) - 1);
    let pick = |i: usize| KbAction::Response(i as u8 + 1);
    segments(
        canvas,
        ctx,
        row(0.0, 1.0),
        &faces,
        Some(at),
        Some(&pick as Pick),
        regions,
    );

    label(canvas, 0.0, 2.0, Glyph::Layers, "Fn");
    let faces = [Face::Text("Удерживать"), Face::Text("Переключать")];
    let at = usize::from(system.fn_toggle);
    let pick = |i: usize| KbAction::FnToggle(i == 1);
    segments(
        canvas,
        ctx,
        row(0.0, 2.0),
        &faces,
        Some(at),
        Some(&pick as Pick),
        regions,
    );

    label(canvas, 1.0, 0.0, Glyph::Lock, "Запрет");
    let locks = [
        ("Win", system.block_win),
        ("Alt+F4", system.block_alt_f4),
        ("Alt+Tab", system.block_alt_tab),
    ];
    let area = row(1.0, 0.0);
    let w = (area.w - 16.0) / 3.0;
    for (i, (name, on)) in locks.into_iter().enumerate() {
        let cell = Area::new(area.x + i as f32 * (w + 8.0), area.y, w, H);
        let act = Some(KbAction::Lock(i as u8));
        button(canvas, ctx, cell, Face::Text(name), on, act, regions);
    }

    label(canvas, 1.0, 1.0, Glyph::Clock, "Часы");
    let area = row(1.0, 1.0);
    let sync = Area::new(area.x, area.y, w, H);
    let act = (!busy).then_some(KbAction::Clock);
    button(
        canvas,
        ctx,
        sync,
        Face::Both(Glyph::Sync, "Сверить"),
        false,
        act,
        regions,
    );
}
