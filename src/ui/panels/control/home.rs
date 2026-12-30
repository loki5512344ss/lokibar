//! Quick toggles, volume, session buttons and notifications.

use super::super::{Ctx, notices};
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::{Action, Quick, Session};

const LEFT: f32 = 384.0;

const SESSION: [(Session, Glyph, &str); 4] = [
    (Session::Lock, Glyph::Lock, "Замок"),
    (Session::Logout, Glyph::Logout, "Выйти"),
    (Session::Reboot, Glyph::Reboot, "Ребут"),
    (Session::Poweroff, Glyph::Power, "Выкл"),
];

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx { model, area, .. } = *ctx;
    let quiet = if model.quiet {
        "Тишина включена"
    } else {
        "Не мешать"
    };
    let coffee = if model.caffeine {
        "Не засыпает"
    } else {
        "Режим кофе"
    };
    let tiles = [
        (
            Glyph::Coffee,
            coffee,
            model.caffeine,
            Action::Quick(Quick::Caffeine),
        ),
        (
            Glyph::Wallpaper,
            "Обои",
            false,
            Action::Quick(Quick::Wallpapers),
        ),
        (
            Glyph::Keyboard,
            "Клавиши",
            false,
            Action::Quick(Quick::Keys),
        ),
        (Glyph::Quiet, quiet, model.quiet, Action::Quiet),
        (
            Glyph::Screenshot,
            "Снимок",
            false,
            Action::Quick(Quick::Screenshot),
        ),
        (Glyph::Record, "Запись", false, Action::Quick(Quick::Record)),
    ];
    let width = (LEFT - 16.0) / 3.0;
    for (i, (glyph, name, on, action)) in tiles.into_iter().enumerate() {
        let x = area.x + (i % 3) as f32 * (width + 8.0);
        let y = area.y + (i / 3) as f32 * 80.0;
        let tile = Area::new(x, y, width, 72.0);
        ctx.tile(canvas, tile, (glyph, name), on, action, regions);
    }

    let card = Area::new(area.x, area.y + 160.0, LEFT, 44.0);
    ctx.card(canvas, card);
    volume(canvas, ctx, card, regions);
    let mixer = Area::new(area.x, card.y + card.h + 8.0, LEFT, 160.0);
    streams(canvas, ctx, mixer, regions);

    let width = (LEFT - 24.0) / 4.0;
    for (i, (session, glyph, name)) in SESSION.iter().enumerate() {
        let x = area.x + i as f32 * (width + 8.0);
        let button = Area::new(x, area.y + area.h - 60.0, width, 60.0);
        let armed = model.armed == Some(*session);
        let name = if armed { "Точно?" } else { name };
        let action = Action::Session(*session);
        ctx.tile(canvas, button, (*glyph, name), armed, action, regions);
    }

    let column = Area::new(area.x + LEFT + 16.0, area.y, area.w - LEFT - 16.0, area.h);
    ctx.card(canvas, column);
    let inner = Area::new(
        column.x + 12.0,
        column.y + 6.0,
        column.w - 24.0,
        column.h - 12.0,
    );
    notices::history(canvas, ctx, inner, regions);
}

/// One volume row per program that is playing.
fn streams(canvas: &mut Canvas, ctx: &Ctx, card: Area, regions: &mut Vec<(Area, Action)>) {
    ctx.card(canvas, card);
    let theme = ctx.theme;
    if ctx.model.streams.is_empty() {
        let (cx, cy) = (card.x + card.w / 2.0, card.y + card.h / 2.0);
        canvas.centered("Тишина", 13.0, cx, cy, theme.foreground, ctx.fade(110));
    }
    for (at, stream) in ctx.model.streams.iter().take(4).enumerate() {
        let mid = card.y + 22.0 + at as f32 * 39.0;
        let icon = Area::new(card.x + 12.0, mid - 12.0, 24.0, 24.0);
        let alpha = if stream.muted {
            ctx.fade(80)
        } else {
            ctx.alpha
        };
        if !canvas.app_icon(&stream.name.to_lowercase(), icon, alpha) {
            canvas.icon(Glyph::Music, 20.0, card.x + 24.0, mid, theme.accent, alpha);
        }
        regions.push((icon, Action::MuteStream(at)));
        let name = canvas.text.fit(&stream.name, 12.0, 92.0);
        ctx.label(canvas, &name, 12.0, card.x + 46.0, mid, 220);
        let track = Area::new(card.x + 146.0, mid - 4.0, card.w - 208.0, 8.0);
        ctx.meter(canvas, track, f32::from(stream.volume.min(100)) / 100.0);
        let percent = format!("{}%", stream.volume);
        ctx.label(canvas, &percent, 12.0, track.x + track.w + 12.0, mid, 200);
        let action = Action::Stream {
            at,
            left: track.x,
            width: track.w,
        };
        let grab = Area::new(track.x - 8.0, mid - 14.0, track.w + 16.0, 28.0);
        regions.push((grab, action));
    }
}

/// Mute button, draggable track and percentage.
pub(super) fn volume(
    canvas: &mut Canvas,
    ctx: &Ctx,
    card: Area,
    regions: &mut Vec<(Area, Action)>,
) {
    let (volume, muted) = ctx.model.stats.volume.unwrap_or_default();
    let mid = card.y + card.h / 2.0;
    let icon = if muted { Glyph::Muted } else { Glyph::Volume };
    let theme = ctx.theme;
    canvas.icon(icon, 22.0, card.x + 24.0, mid, theme.accent, ctx.alpha);
    let mute = Area::new(card.x + 8.0, mid - 16.0, 32.0, 32.0);
    regions.push((mute, Action::Mute));
    let track = Area::new(card.x + 52.0, mid - 6.0, card.w - 112.0, 12.0);
    ctx.meter(canvas, track, f32::from(volume.min(100)) / 100.0);
    let knob = track.x + track.w * f32::from(volume.min(100)) / 100.0;
    let knob = Area::new(knob - 9.0, mid - 9.0, 18.0, 18.0);
    canvas.rect(knob, 9.0, theme.foreground, ctx.alpha);
    let percent = format!("{volume}%");
    ctx.label(canvas, &percent, 13.0, track.x + track.w + 16.0, mid, 255);
    let action = Action::Volume {
        left: track.x,
        width: track.w,
    };
    let grab = Area::new(track.x - 10.0, mid - 16.0, track.w + 20.0, 32.0);
    regions.push((grab, action));
}
