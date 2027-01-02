//! Headset and mouse charge, sound outputs, lyrics and the player.

use lokibar_dbus::PlaybackStatus;

use super::super::Ctx;
use super::home::volume;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::{Action, MediaKey};

const DEVICES: f32 = 260.0;
const PLAYER: f32 = 100.0;
const OUTPUTS: f32 = 44.0;

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let area = ctx.area;
    let top = area.h - PLAYER - 12.0;
    let devices = Area::new(area.x, area.y, DEVICES, top);
    ctx.card(canvas, devices);
    headset(canvas, ctx, devices, regions);
    let x = area.x + DEVICES + 12.0;
    let width = area.w - DEVICES - 12.0;
    let row = Area::new(x, area.y, width, OUTPUTS);
    outputs(canvas, ctx, row, regions);
    let below = OUTPUTS + 8.0;
    let words = Area::new(x, area.y + below, width, top - below);
    ctx.card(canvas, words);
    lyrics(canvas, ctx, words);
    let bar = Area::new(area.x, area.y + area.h - PLAYER, area.w, PLAYER);
    ctx.card(canvas, bar);
    player(canvas, ctx, bar, regions);
}

/// One button per output device, the current one lit.
fn outputs(canvas: &mut Canvas, ctx: &Ctx, row: Area, regions: &mut Vec<(Area, Action)>) {
    let sinks = &ctx.model.sinks;
    if sinks.is_empty() {
        return;
    }
    let count = sinks.len() as f32;
    let width = (row.w - 8.0 * (count - 1.0)) / count;
    for (at, sink) in sinks.iter().enumerate() {
        let x = row.x + at as f32 * (width + 8.0);
        let button = Area::new(x, row.y, width, row.h);
        let (tint, alpha) = ctx.tint(sink.current);
        canvas.rect(button, row.h / 2.0, tint, ctx.fade(alpha));
        let name = canvas.text.fit(&sink.name, 12.0, width - 20.0);
        let (cx, cy) = (x + width / 2.0, row.y + row.h / 2.0);
        canvas.centered(&name, 12.0, cx, cy, ctx.theme.foreground, ctx.alpha);
        regions.push((button, Action::Output(at)));
    }
}

fn headset(canvas: &mut Canvas, ctx: &Ctx, card: Area, regions: &mut Vec<(Area, Action)>) {
    let Ctx { theme, model, .. } = *ctx;
    let cx = card.x + card.w / 2.0;
    let picture = Area::new(cx - 100.0, card.y + 2.0, 200.0, 200.0);
    canvas.headset(model.turn, picture, ctx.alpha);
    regions.push((picture, Action::Turn));
    let mut y = card.y + 214.0;
    let color = theme.foreground;
    let (charge, age) = match model.headset {
        Some(r) => {
            let minutes = (model.unix - r.unix).max(0) / 60;
            let age = match minutes {
                0 => "только что".to_owned(),
                1..60 => format!("{minutes} мин назад"),
                60..1440 => format!("{} ч назад", minutes / 60),
                _ => format!("{} дн назад", minutes / 1440),
            };
            (format!("{}%", r.percent), age)
        }
        None => ("—".to_owned(), "ещё не измеряли".to_owned()),
    };
    canvas.centered(&charge, 30.0, cx, y, color, ctx.alpha);
    y += 28.0;
    let name = format!("G435 · {age}");
    canvas.centered(&name, 12.0, cx, y, color, ctx.fade(150));
    y += 30.0;
    let text = if model.measuring {
        "Измеряю…"
    } else {
        "Измерить заряд"
    };
    let button = Area::new(card.x + 10.0, y - 15.0, card.w - 20.0, 30.0);
    canvas.rect(button, 15.0, color, ctx.fade(22));
    let text = canvas.text.fit(text, 11.0, button.w - 12.0);
    canvas.centered(&text, 11.0, cx, y, color, ctx.alpha);
    regions.push((button, Action::Measure));

    let mouse = model.stats.mouse.map_or_else(
        || "спит".to_owned(),
        |m| {
            let bolt = if m.charging { " ⚡" } else { "" };
            format!("{}%{bolt}", m.percent)
        },
    );
    let y = card.y + card.h - 24.0;
    canvas.icon(
        Glyph::Mouse,
        18.0,
        card.x + 24.0,
        y,
        theme.accent,
        ctx.alpha,
    );
    ctx.label(canvas, "Мышь", 13.0, card.x + 40.0, y, 160);
    let width = canvas.text.width(&mouse, 13.0);
    ctx.label(canvas, &mouse, 13.0, card.x + card.w - width - 16.0, y, 255);
}

fn lyrics(canvas: &mut Canvas, ctx: &Ctx, card: Area) {
    let Ctx { theme, model, .. } = *ctx;
    let cx = card.x + card.w / 2.0;
    let lyrics = &model.lyrics;
    let empty = if model.media.is_none() {
        Some("Ничего не играет")
    } else if lyrics.loading {
        Some("Ищу текст…")
    } else if lyrics.lines.is_empty() {
        Some("Текста нет")
    } else {
        None
    };
    if let Some(text) = empty {
        let y = card.y + card.h / 2.0;
        canvas.centered(text, 14.0, cx, y, theme.foreground, ctx.fade(120));
        return;
    }
    let row = 30.0;
    let rows = ((card.h - 24.0) / row) as usize;
    let ms = u32::try_from(model.position / 1000).unwrap_or(0);
    let now = lyrics.current(ms);
    // Keep the sung line in the middle; unsynced text shows from the top.
    let first = now.map_or(0, |i| i.saturating_sub(rows / 2));
    for (i, (_, line)) in lyrics.lines.iter().enumerate().skip(first).take(rows) {
        let y = card.y + 12.0 + row * (i - first) as f32 + row / 2.0;
        let sung = now == Some(i);
        let size = if sung { 16.0 } else { 13.0 };
        let text = canvas.text.fit(line, size, card.w - 24.0);
        let (color, alpha) = if sung {
            (theme.accent, 255)
        } else {
            (theme.foreground, if lyrics.synced { 110 } else { 200 })
        };
        canvas.centered(&text, size, cx, y, color, ctx.fade(alpha));
    }
}

fn clock(us: i64) -> String {
    let seconds = us.max(0) / 1_000_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn player(canvas: &mut Canvas, ctx: &Ctx, card: Area, regions: &mut Vec<(Area, Action)>) {
    let Ctx { theme, model, .. } = *ctx;
    let sound = Area::new(card.x + card.w - 280.0, card.y + 6.0, 272.0, 44.0);
    volume(canvas, ctx, sound, regions);
    let Some(media) = &model.media else {
        let y = card.y + card.h / 2.0;
        ctx.label(canvas, "Плеер молчит", 14.0, card.x + 20.0, y, 130);
        return;
    };
    let x = card.x + 20.0;
    let title = canvas.text.fit(&media.title, 15.0, card.w - 320.0);
    ctx.label(canvas, &title, 15.0, x, card.y + 24.0, 255);
    let artist = canvas.text.fit(&media.artist, 12.0, card.w - 320.0);
    canvas.text(&artist, 12.0, x, card.y + 46.0, theme.accent, ctx.alpha);

    let play = if media.status == PlaybackStatus::Playing {
        Glyph::Pause
    } else {
        Glyph::Play
    };
    let cx = sound.x + sound.w / 2.0;
    for (glyph, dx, key) in [
        (Glyph::Previous, -52.0, MediaKey::Previous),
        (play, 0.0, MediaKey::PlayPause),
        (Glyph::Next, 52.0, MediaKey::Next),
    ] {
        let (at, y) = (cx + dx, card.y + 68.0);
        canvas.icon(glyph, 24.0, at, y, theme.accent, ctx.alpha);
        let target = Area::new(at - 22.0, y - 18.0, 44.0, 36.0);
        regions.push((target, Action::Media(key)));
    }

    let Some(length) = media.length_us.filter(|&l| l > 0) else {
        return;
    };
    let y = card.y + 76.0;
    let at = clock(model.position);
    ctx.label(canvas, &at, 11.0, x, y, 160);
    let total = clock(length);
    let right = card.x + card.w - 300.0;
    let width = canvas.text.width(&total, 11.0);
    ctx.label(canvas, &total, 11.0, right - width, y, 160);
    let track = Area::new(x + 44.0, y - 3.0, right - width - x - 54.0, 6.0);
    ctx.meter(canvas, track, model.position as f32 / length as f32);
}
