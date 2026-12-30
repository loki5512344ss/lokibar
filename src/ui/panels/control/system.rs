//! Rings for the chips, bars for the disks, the busiest programs.

use super::super::Ctx;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;

fn gauge(canvas: &mut Canvas, ctx: &Ctx, card: Area, share: f32, name: &str, note: &str) {
    ctx.card(canvas, card);
    let (cx, cy) = (card.x + card.w / 2.0, card.y + 74.0);
    canvas.arc((cx, cy), 48.0, 9.0, 1.0, ctx.theme.foreground, ctx.fade(30));
    canvas.arc((cx, cy), 48.0, 9.0, share, ctx.theme.accent, ctx.alpha);
    let percent = format!("{:.0}%", share * 100.0);
    let color = ctx.theme.foreground;
    canvas.centered(&percent, 20.0, cx, cy, color, ctx.alpha);
    canvas.centered(name, 13.0, cx, card.y + 148.0, color, ctx.alpha);
    let note = canvas.text.fit(note, 11.0, card.w - 16.0);
    canvas.centered(&note, 11.0, cx, card.y + 170.0, color, ctx.fade(140));
}

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx { model, area, .. } = *ctx;
    let (stats, system) = (&model.stats, &model.system);
    let width = (area.w - 36.0) / 4.0;
    let card = |i: f32| Area::new(area.x + i * (width + 12.0), area.y, width, 188.0);

    let temp = stats.temp.map_or_else(String::new, |t| format!("{t}°C"));
    gauge(
        canvas,
        ctx,
        card(0.0),
        f32::from(stats.cpu) / 100.0,
        "Процессор",
        &temp,
    );
    let memory = format!("{:.1} из {:.0} ГБ", stats.ram_used_gib, stats.ram_total_gib);
    let share = stats.ram_used_gib / stats.ram_total_gib.max(1.0);
    gauge(canvas, ctx, card(1.0), share, "Память", &memory);
    if let Some(gpu) = &system.gpu {
        let temp = format!("{}°C", gpu.temp);
        gauge(
            canvas,
            ctx,
            card(2.0),
            f32::from(gpu.load) / 100.0,
            "Видеокарта",
            &temp,
        );
        let memory = format!(
            "{:.1} из {:.0} ГБ",
            gpu.used_mib as f32 / 1024.0,
            gpu.total_mib as f32 / 1024.0
        );
        let share = gpu.used_mib as f32 / gpu.total_mib.max(1) as f32;
        gauge(canvas, ctx, card(3.0), share, "Видеопамять", &memory);
    }

    let half = (area.w - 12.0) / 2.0;
    let disks = Area::new(area.x, area.y + 198.0, half, area.h - 198.0);
    ctx.card(canvas, disks);
    let mut y = disks.y + 28.0;
    for disk in &system.disks {
        let gib = |b: u64| b as f64 / f64::from(1_u32 << 30);
        ctx.label(canvas, &disk.mount, 13.0, disks.x + 16.0, y, 255);
        let text = format!("{:.0} из {:.0} ГБ", gib(disk.used), gib(disk.total));
        let width = canvas.text.width(&text, 12.0);
        ctx.label(
            canvas,
            &text,
            12.0,
            disks.x + disks.w - width - 16.0,
            y,
            170,
        );
        let track = Area::new(disks.x + 16.0, y + 16.0, disks.w - 32.0, 8.0);
        ctx.meter(canvas, track, disk.used as f32 / disk.total.max(1) as f32);
        y += 56.0;
    }
    let up = system.uptime_minutes;
    let note = format!("Включён {} ч {} мин", up / 60, up % 60);
    ctx.label(
        canvas,
        &note,
        12.0,
        disks.x + 16.0,
        disks.y + disks.h - 44.0,
        170,
    );
    let kernel = format!("Linux {}", system.kernel);
    ctx.label(
        canvas,
        &kernel,
        12.0,
        disks.x + 16.0,
        disks.y + disks.h - 22.0,
        170,
    );

    let top = Area::new(area.x + half + 12.0, disks.y, half, disks.h);
    ctx.card(canvas, top);
    programs(canvas, ctx, top, regions);
}

/// Icon, name, memory, load and a button that needs two clicks to close.
fn programs(canvas: &mut Canvas, ctx: &Ctx, card: Area, regions: &mut Vec<(Area, Action)>) {
    let Ctx { theme, model, .. } = *ctx;
    let total = model.system.memory_total_kib.max(1) as f32;
    let mut y = card.y + 24.0;
    for (at, proc) in model.system.top.iter().enumerate() {
        let icon = Area::new(card.x + 12.0, y - 11.0, 22.0, 22.0);
        if !canvas.app_icon(&proc.name.to_lowercase(), icon, ctx.alpha) {
            canvas.rect(icon, 11.0, theme.accent, ctx.fade(80));
        }
        let name = canvas.text.fit(&proc.name, 12.0, card.w - 200.0);
        ctx.label(canvas, &name, 12.0, card.x + 44.0, y - 4.0, 255);
        let share = Area::new(card.x + 44.0, y + 8.0, card.w - 200.0, 3.0);
        ctx.meter(canvas, share, proc.rss_kib as f32 / total);
        let memory = format!("{:.1} ГБ", proc.rss_kib as f32 / 1_048_576.0);
        let width = canvas.text.width(&memory, 12.0);
        ctx.label(
            canvas,
            &memory,
            12.0,
            card.x + card.w - 92.0 - width,
            y,
            230,
        );
        let load = format!("{:.0}%", proc.cpu);
        let width = canvas.text.width(&load, 12.0);
        ctx.label(canvas, &load, 12.0, card.x + card.w - 46.0 - width, y, 140);
        if !proc.vital() {
            let close = Area::new(card.x + card.w - 34.0, y - 12.0, 24.0, 24.0);
            let armed = model.kill == Some(at);
            if armed {
                canvas.rect(close, 12.0, theme.accent, ctx.fade(130));
            }
            let alpha = if armed { ctx.alpha } else { ctx.fade(120) };
            let (cx, cy) = (close.x + 12.0, close.y + 12.0);
            canvas.icon(Glyph::Close, 16.0, cx, cy, theme.foreground, alpha);
            regions.push((close, Action::Kill(at)));
        }
        y += 37.0;
    }
}
