//! Lighting page: effects, colour, brightness, speed, direction and per-key paint.

use ak820::Effect;

use super::{Face, KbAction, Pick, ROW, Regions, button, caption, hue, segments};
use crate::sys::kb::{NIGHT_STEP, SWATCHES, Tool};
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::panels::Ctx;

const GRID: f32 = 700.0;
const COLUMNS: usize = 4;
const STEP: f32 = 50.0;
const LEVELS: [Face; 6] = [
    Face::Text("0"),
    Face::Text("1"),
    Face::Text("2"),
    Face::Text("3"),
    Face::Text("4"),
    Face::Text("5"),
];

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, body: Area, regions: &mut Regions) {
    let draft = &ctx.model.kb.draft;
    let width = (GRID - 8.0 * (COLUMNS - 1) as f32) / COLUMNS as f32;
    for (i, effect) in Effect::ALL.iter().enumerate() {
        let (col, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
        let cell = Area::new(
            body.x + col * (width + 8.0),
            body.y + row * STEP,
            width,
            ROW,
        );
        let on = !draft.custom && draft.light.effect == effect.code();
        let action = Some(KbAction::Effect(effect.code()));
        button(
            canvas,
            ctx,
            cell,
            Face::Text(effect.name_ru()),
            on,
            action,
            regions,
        );
    }

    let x = body.x + GRID + 32.0;
    let w = body.x + body.w - x;
    let caps = draft.light.effect().caps();
    let custom = draft.custom;
    swatches(canvas, ctx, Area::new(x, body.y, w, ROW), regions);

    let track = |row: f32| Area::new(x + 40.0, body.y + row * STEP, w - 40.0, ROW);
    let mid = |row: f32| body.y + row * STEP + ROW / 2.0;
    caption(canvas, ctx, Glyph::Light, x, mid(1.0));
    let level = Some(usize::from(draft.light.brightness));
    let bright = |i: usize| KbAction::Brightness(i as u8);
    let act = (caps.brightness || custom).then_some(&bright as Pick);
    segments(canvas, ctx, track(1.0), &LEVELS, level, act, regions);

    caption(canvas, ctx, Glyph::Speed, x, mid(2.0));
    let speed = Some(usize::from(draft.light.speed));
    let pace = |i: usize| KbAction::Speed(i as u8);
    let act = (caps.speed && !custom).then_some(&pace as Pick);
    segments(canvas, ctx, track(2.0), &LEVELS, speed, act, regions);

    // Arrows in screen order; codes 0 left, 1 down, 2 up, 3 right.
    let codes: &[u8] = match (caps.horizontal, caps.vertical) {
        (_, true) => &[0, 2, 1, 3],
        (true, false) => &[0, 3],
        _ => &[],
    };
    let faces: Vec<Face> = codes.iter().map(|&c| Face::Icon(arrow(c))).collect();
    let picked = codes.iter().position(|&c| c == draft.light.direction);
    let arrows = Area::new(x + 40.0, body.y + 3.0 * STEP, 196.0, ROW);
    caption(canvas, ctx, Glyph::Move, x, mid(3.0));
    if faces.is_empty() {
        let dim = [Face::Icon(Glyph::ArrowLeft), Face::Icon(Glyph::ArrowRight)];
        segments(canvas, ctx, arrows, &dim, None, None, regions);
    } else {
        let act = |i: usize| KbAction::Direction(codes.get(i).copied().unwrap_or(0));
        let act = (!custom).then_some(&act as Pick);
        segments(canvas, ctx, arrows, &faces, picked, act, regions);
    }
    let follow = Area::new(arrows.x + arrows.w + 12.0, arrows.y, w - 248.0, ROW);
    let face = Face::Both(Glyph::Wallpaper, "Под обои");
    let act = caps.color.then_some(KbAction::Follow);
    button(canvas, ctx, follow, face, draft.follow, act, regions);

    caption(canvas, ctx, Glyph::Brush, x, mid(4.0));
    let tools = Area::new(x + 40.0, body.y + 4.0 * STEP, 196.0, ROW);
    let faces = [Face::Icon(Glyph::Brush), Face::Icon(Glyph::Eraser)];
    let tool = ctx.model.kb.tool;
    let picked = custom.then_some(usize::from(tool == Tool::Eraser));
    let act = |i: usize| KbAction::Tool(if i == 0 { Tool::Brush } else { Tool::Eraser });
    segments(
        canvas,
        ctx,
        tools,
        &faces,
        picked,
        Some(&act as Pick),
        regions,
    );
    let fill = Area::new(tools.x + tools.w + 12.0, tools.y, w - 248.0, ROW);
    let face = Face::Both(Glyph::Fill, "Залить");
    button(
        canvas,
        ctx,
        fill,
        face,
        false,
        Some(KbAction::Fill),
        regions,
    );
    night(
        canvas,
        ctx,
        Area::new(x, body.y + 5.0 * STEP, w, ROW),
        regions,
    );
}

fn arrow(code: u8) -> Glyph {
    match code {
        1 => Glyph::ArrowDown,
        2 => Glyph::ArrowUp,
        3 => Glyph::ArrowRight,
        _ => Glyph::ArrowLeft,
    }
}

/// Accent, fixed colours and the rainbow, as circles.
fn swatches(canvas: &mut Canvas, ctx: &Ctx, row: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let light = &kb.draft.light;
    let caps = light.effect().caps();
    let usable = caps.color || kb.draft.custom;
    let accent = ctx.theme.accent;
    caption(canvas, ctx, Glyph::Palette, row.x, row.y + ROW / 2.0);
    let rainbow = light.rainbow && caps.rainbow && !kb.draft.custom;
    let color = kb.color(accent);
    let picked = if rainbow {
        Some(SWATCHES.len() + 1)
    } else if kb.draft.follow {
        Some(0)
    } else {
        std::iter::once(accent)
            .chain(SWATCHES)
            .position(|c| c == color)
    };
    let count = SWATCHES.len() + 2;
    let step = (row.w - 40.0) / count as f32;
    for i in 0..count {
        let cx = row.x + 40.0 + step * (i as f32 + 0.5);
        let cy = row.y + ROW / 2.0;
        let enabled = if i == count - 1 {
            caps.rainbow && !kb.draft.custom
        } else {
            usable
        };
        let alpha = if enabled { 255 } else { 60 };
        if picked == Some(i) {
            let ring = Area::new(cx - 17.0, cy - 17.0, 34.0, 34.0);
            canvas.rect(ring, 17.0, ctx.theme.foreground, ctx.fade(alpha));
            let gap = Area::new(cx - 15.0, cy - 15.0, 30.0, 30.0);
            canvas.rect(gap, 15.0, ctx.theme.background, ctx.alpha);
        }
        let dot = Area::new(cx - 12.0, cy - 12.0, 24.0, 24.0);
        if i == count - 1 {
            // Six slices of the colour wheel stacked into a disc.
            for s in 0..6 {
                let part = Area::new(dot.x + s as f32 * 4.0, dot.y, 24.0 - s as f32 * 4.0, 24.0);
                canvas.rect(part, 12.0, hue(s as f32 / 6.0), ctx.fade(alpha));
            }
        } else {
            let c = if i == 0 { accent } else { SWATCHES[i - 1] };
            canvas.rect(dot, 12.0, c, ctx.fade(alpha));
        }
        if enabled {
            let action = if i == count - 1 {
                KbAction::Rainbow
            } else {
                KbAction::Swatch(i)
            };
            let hit = Area::new(cx - step / 2.0, row.y, step, ROW);
            regions.push((hit, Action::Kb(action)));
        }
    }
}

/// The night switch, its two times and the notification flash switch.
fn night(canvas: &mut Canvas, ctx: &Ctx, row: Area, regions: &mut Regions) {
    let saved = &ctx.model.kb.saved;
    let night = saved.night;
    caption(canvas, ctx, Glyph::Clock, row.x, row.y + ROW / 2.0);
    let toggle = Area::new(row.x + 40.0, row.y, 52.0, ROW);
    let face = Face::Icon(Glyph::Sleep);
    button(
        canvas,
        ctx,
        toggle,
        face,
        night.on,
        Some(KbAction::Night),
        regions,
    );
    let bell = Area::new(row.x + row.w - 52.0, row.y, 52.0, ROW);
    let face = Face::Icon(Glyph::Bell);
    let on = !saved.flash_off;
    button(canvas, ctx, bell, face, on, Some(KbAction::Flash), regions);
    let left = toggle.x + toggle.w + 12.0;
    let w = (bell.x - 12.0 - left - 12.0) / 2.0;
    let times = [(false, night.off), (true, night.back)];
    for (i, (back, minute)) in times.into_iter().enumerate() {
        let area = Area::new(left + i as f32 * (w + 12.0), row.y, w, ROW);
        stepper(canvas, ctx, area, (back, minute), night.on, regions);
    }
}

/// `‹ 19:00 ›`: each half moves the time by half an hour.
fn stepper(
    canvas: &mut Canvas,
    ctx: &Ctx,
    area: Area,
    (back, minute): (bool, u16),
    on: bool,
    regions: &mut Regions,
) {
    let alpha = ctx.fade(if on { 255 } else { 110 });
    canvas.rect(area, area.h / 2.0, ctx.theme.foreground, ctx.fade(14));
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let text = format!("{:02}:{:02}", minute / 60, minute % 60);
    canvas.centered(&text, 13.0, cx, cy, ctx.theme.foreground, alpha);
    let accent = ctx.theme.accent;
    canvas.icon(Glyph::Left, 18.0, area.x + 16.0, cy, accent, alpha);
    canvas.icon(
        Glyph::Right,
        18.0,
        area.x + area.w - 16.0,
        cy,
        accent,
        alpha,
    );
    let half = area.w / 2.0;
    for (i, minutes) in [-NIGHT_STEP, NIGHT_STEP].into_iter().enumerate() {
        let hit = Area::new(area.x + i as f32 * half, area.y, half, area.h);
        regions.push((hit, Action::Kb(KbAction::NightShift(back, minutes))));
    }
}
