//! Clipboard history, wallpaper grid and the key list.

use super::Ctx;
use crate::sys::data::walls::THUMB;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::{Action, ClipRow};

pub const CLIP_ROWS: usize = 7;
const CLIP_ROW: f32 = 58.0;
pub const WALL_COLUMNS: usize = 4;
const WALL_ROWS: usize = 3;

const KEYS: [(&str, &str); 28] = [
    ("Super", "поиск программ"),
    ("Super + S", "главная панель"),
    ("Super + D", "погода и календарь"),
    ("Super + T", "обои"),
    ("Super + V", "буфер обмена"),
    ("Super + /", "эмодзи"),
    ("Super + .", "комбинации"),
    ("Super + Return", "терминал"),
    ("Super + W", "браузер"),
    ("Super + E", "файлы"),
    ("Super + L", "заблокировать"),
    ("Super + Shift + S", "снимок области"),
    ("Super + Shift + A", "снимок с рисованием"),
    ("Shift + Print", "снимок экрана"),
    ("Super + Shift + R", "запись экрана"),
    ("Super + Q", "закрыть окно"),
    ("Super + F", "во весь экран"),
    ("Super + B", "плавающее окно"),
    ("Super + Tab", "прошлое окно"),
    ("Super + 1…0", "рабочий стол"),
    ("Super + Shift + 1…0", "окно на стол"),
    ("Super + стрелки", "фокус"),
    ("Super + Ctrl + стрелки", "окно на монитор"),
    ("Super + Alt + стрелки", "фокус на монитор"),
    ("Super + Space", "раскладка"),
    ("Alt + S", "скрытый стол с Discord"),
    ("Super + Shift + `", "черновой стол"),
    ("Super + Shift + E", "выход и питание"),
];

fn heading(canvas: &mut Canvas, ctx: &Ctx, text: &str) {
    let (x, y) = (ctx.area.x + 20.0, ctx.area.y + 28.0);
    ctx.label(canvas, text, 15.0, x, y, 255);
}

pub(super) fn clipboard(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx {
        theme, model, area, ..
    } = *ctx;
    heading(canvas, ctx, "Буфер обмена");
    let field = Area::new(area.x + 16.0, area.y + 48.0, area.w - 32.0, 36.0);
    canvas.rect(field, 10.0, theme.foreground, ctx.fade(28));
    canvas.icon(
        Glyph::Search,
        18.0,
        field.x + 18.0,
        field.y + 18.0,
        theme.accent,
        ctx.alpha,
    );
    let empty = model.query.is_empty();
    let shown = if empty { "Найти" } else { &model.query };
    let alpha = if empty { 90 } else { 255 };
    ctx.label(canvas, shown, 14.0, field.x + 36.0, field.y + 18.0, alpha);

    let found = model.clip_rows();
    if found.is_empty() {
        let (cx, y) = (area.x + area.w / 2.0, area.y + 160.0);
        canvas.centered("Пусто", 14.0, cx, y, theme.foreground, ctx.fade(120));
    }
    let first = (model.selected + 1).saturating_sub(CLIP_ROWS);
    let mut y = field.y + 46.0;
    for (row, entry) in found.iter().enumerate().skip(first).take(CLIP_ROWS) {
        let (text, clip) = match *entry {
            ClipRow::Pin(i) => (model.pins[i].replace('\n', " "), None),
            ClipRow::Clip(i) => (model.clips[i].text.clone(), Some(&model.clips[i])),
        };
        let line = Area::new(field.x, y, field.w, CLIP_ROW - 4.0);
        let (tint, alpha) = ctx.tint(row == model.selected);
        canvas.rect(
            line,
            12.0,
            tint,
            ctx.fade(if row == model.selected { alpha } else { 12 }),
        );
        let mid = line.y + line.h / 2.0;
        let mut x = line.x + 12.0;
        if clip.is_none() {
            canvas.icon(Glyph::Pin, 18.0, x + 8.0, mid, theme.accent, ctx.alpha);
            x += 26.0;
        }
        if let Some(thumb) = clip.and_then(|c| c.thumb.as_ref()) {
            let place = Area::new(x - 6.0, line.y + 3.0, 86.0, line.h - 6.0);
            canvas.picture(thumb, place, ctx.alpha);
            x += 90.0;
        } else if clip.is_some_and(|c| c.image) {
            x += 4.0;
        }
        let text = canvas.text.fit(&text, 13.0, line.x + line.w - x - 12.0);
        ctx.label(canvas, &text, 13.0, x, mid, 255);
        regions.push((line, Action::Paste(row)));
        y += CLIP_ROW;
    }
}

pub(super) fn wallpapers(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx {
        theme, model, area, ..
    } = *ctx;
    heading(canvas, ctx, "Обои");
    let per_page = WALL_COLUMNS * WALL_ROWS;
    let page = model.selected / per_page;
    let (w, h) = (THUMB.0 as f32, THUMB.1 as f32);
    for (slot, (index, wall)) in model
        .walls
        .iter()
        .enumerate()
        .skip(page * per_page)
        .take(per_page)
        .enumerate()
    {
        let x = area.x + 16.0 + (slot % WALL_COLUMNS) as f32 * (w + 20.0);
        let y = area.y + 52.0 + (slot / WALL_COLUMNS) as f32 * (h + 42.0);
        let tile = Area::new(x, y, w, h);
        if index == model.selected || wall.current {
            let ring = Area::new(x - 4.0, y - 4.0, w + 8.0, h + 8.0);
            let alpha = if index == model.selected { 255 } else { 110 };
            canvas.rect(ring, 14.0, theme.accent, ctx.fade(alpha));
        }
        match &wall.thumb {
            Some(thumb) => canvas.picture(thumb, tile, ctx.alpha),
            None => canvas.rect(tile, 10.0, theme.foreground, ctx.fade(30)),
        }
        let name = canvas.text.fit(&wall.name, 11.0, w);
        let color = theme.foreground;
        canvas.centered(&name, 11.0, x + w / 2.0, y + h + 16.0, color, ctx.fade(190));
        regions.push((tile, Action::Wallpaper(index)));
    }
    let pages = model.walls.len().div_ceil(per_page).max(1);
    let text = format!("{} / {pages}", page + 1);
    let (cx, y) = (area.x + area.w / 2.0, area.y + area.h - 18.0);
    canvas.centered(&text, 12.0, cx, y, theme.foreground, ctx.fade(130));
}

pub(super) fn keys(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let area = ctx.area;
    heading(canvas, ctx, "Комбинации");
    // The keyboard itself is one click away.
    let open = Area::new(area.x + area.w - 56.0, area.y + 10.0, 40.0, 36.0);
    canvas.rect(open, 14.0, ctx.theme.accent, ctx.fade(60));
    let (cx, cy) = (open.x + open.w / 2.0, open.y + open.h / 2.0);
    canvas.icon(
        Glyph::Keyboard,
        20.0,
        cx,
        cy,
        ctx.theme.foreground,
        ctx.alpha,
    );
    regions.push((open, Action::Toggle(crate::ui::Panel::Keyboard)));
    let rows = KEYS.len().div_ceil(2);
    for (i, (keys, what)) in KEYS.iter().enumerate() {
        let x = area.x + 20.0 + (i / rows) as f32 * (area.w / 2.0 - 8.0);
        let y = area.y + 62.0 + (i % rows) as f32 * 27.0;
        canvas.text(keys, 12.0, x, y, ctx.theme.accent, ctx.alpha);
        ctx.label(canvas, what, 12.0, x + 182.0, y, 220);
    }
}
