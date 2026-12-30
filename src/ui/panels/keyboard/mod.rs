//! Configurator of the AK820 keyboard: a drawing of it, four pages and a write button.

mod board;
mod keys;
mod light;
mod screen;
mod setup;

pub use keys::choice;
pub use screen::{PICTURE_COLUMNS, PICTURE_ROWS};

use std::time::Instant;

use ak820::Layer;

use super::Ctx;
use crate::sys::kb::{Fault, Note, Page, Part, Tool};
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::theme::Rgb;

const PAD: f32 = 20.0;
const RAIL: f32 = 220.0;
const BAND: f32 = 336.0;
const GAP: f32 = 16.0;
const ROW: f32 = 36.0;

/// What a click in the keyboard panel means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KbAction {
    Page(Page),
    /// A key on the drawing, by protocol index.
    Key(u8),
    Write,
    Effect(u8),
    /// 0 is the wallpaper accent, then the fixed swatches.
    Swatch(usize),
    Rainbow,
    Follow,
    Brightness(u8),
    Speed(u8),
    Direction(u8),
    Tool(Tool),
    Fill,
    Layer(Layer),
    Capture,
    /// Entry of the binding choices.
    Bind(usize),
    Field,
    Macro,
    Reset,
    Sleep(u16),
    Response(u8),
    FnToggle(bool),
    /// 0 Win, 1 Alt+F4, 2 Alt+Tab.
    Lock(u8),
    Clock,
    Picture(usize),
    Night,
    /// Moves the end (`true`) or the start of the night by minutes.
    NightShift(bool, i16),
    Flash,
}

/// What a button shows.
#[derive(Clone, Copy)]
pub(super) enum Face<'a> {
    Text(&'a str),
    Icon(Glyph),
    Both(Glyph, &'a str),
}

type Regions = Vec<(Area, Action)>;
/// Action of the n-th cell of a segmented row.
pub(super) type Pick<'a> = &'a dyn Fn(usize) -> KbAction;

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Regions) {
    let area = ctx.area;
    let kb = &ctx.model.kb;
    let rail = Area::new(area.x + PAD, area.y + PAD, RAIL, BAND);
    let band = Area::new(
        rail.x + RAIL + GAP,
        rail.y,
        area.w - 2.0 * PAD - RAIL - GAP,
        BAND,
    );
    let top = rail.y + BAND + GAP;
    let body = Area::new(rail.x, top, area.w - 2.0 * PAD, area.y + area.h - PAD - top);
    pages(canvas, ctx, rail, regions);
    board::draw(canvas, ctx, band, regions);
    match kb.page {
        Page::Light => light::draw(canvas, ctx, body, regions),
        Page::Keys => keys::draw(canvas, ctx, body, regions),
        Page::Screen => screen::draw(canvas, ctx, body, regions),
        Page::Setup => setup::draw(canvas, ctx, body, regions),
    }
}

const PAGES: [(Page, Glyph, &str); 4] = [
    (Page::Light, Glyph::Palette, "Подсветка"),
    (Page::Keys, Glyph::Keyboard, "Клавиши"),
    (Page::Screen, Glyph::Image, "Экран"),
    (Page::Setup, Glyph::Settings, "Настройки"),
];

/// The page list, the last result and the write button.
fn pages(canvas: &mut Canvas, ctx: &Ctx, rail: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    for (i, (page, glyph, name)) in PAGES.iter().enumerate() {
        let tab = Area::new(rail.x, rail.y + i as f32 * 58.0, rail.w, 50.0);
        let on = kb.page == *page;
        let (tint, alpha) = if on {
            (ctx.theme.accent, 100)
        } else {
            (ctx.theme.foreground, 12)
        };
        canvas.rect(tab, 16.0, tint, ctx.fade(alpha));
        let mid = tab.y + tab.h / 2.0;
        let color = if on {
            ctx.theme.foreground
        } else {
            ctx.theme.accent
        };
        canvas.icon(*glyph, 22.0, tab.x + 28.0, mid, color, ctx.alpha);
        ctx.label(canvas, name, 14.0, tab.x + 52.0, mid, 255);
        regions.push((tab, Action::Kb(KbAction::Page(*page))));
    }

    let button = Area::new(rail.x, rail.y + rail.h - 48.0, rail.w, 48.0);
    if let Some(note) = kb.note(Instant::now()) {
        let (glyph, text) = note_face(note);
        let mid = button.y - 24.0;
        canvas.icon(glyph, 18.0, rail.x + 28.0, mid, ctx.theme.accent, ctx.alpha);
        ctx.label(canvas, text, 13.0, rail.x + 52.0, mid, 220);
    }
    write_button(canvas, ctx, button, regions);
}

fn note_face(note: Note) -> (Glyph, &'static str) {
    match note {
        Note::Done(Part::Clock) => (Glyph::Clock, "Часы верны"),
        Note::Done(Part::Screen) => (Glyph::Check, "На экране"),
        Note::Done(_) => (Glyph::Check, "Записано"),
        Note::Failed(Fault::Missing) => (Glyph::Close, "Нет клавиатуры"),
        Note::Failed(Fault::Denied) => (Glyph::Lock, "Нет доступа"),
        Note::Failed(Fault::Busy) => (Glyph::Timer, "Занята"),
        Note::Failed(Fault::Failed) => (Glyph::Close, "Не вышло"),
    }
}

fn write_button(canvas: &mut Canvas, ctx: &Ctx, button: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let screen = kb.page == Page::Screen;
    let ready = kb.dirty(kb.page) && kb.busy.is_none();
    let (glyph, name) = if screen {
        (Glyph::Upload, "Загрузить")
    } else {
        (Glyph::Save, "Записать")
    };
    let (tint, alpha) = ctx.tint(ready);
    canvas.rect(
        button,
        16.0,
        tint,
        ctx.fade(if ready { 150 } else { alpha }),
    );
    if let Some(part) = kb.busy {
        let share = kb.progress.map_or(0.0, |(d, t)| d as f32 / t.max(1) as f32);
        let w = (button.w * share).max(button.h);
        if part == Part::Screen {
            let fill = Area::new(button.x, button.y, w, button.h);
            canvas.rect(fill, 16.0, ctx.theme.accent, ctx.fade(120));
        }
        let text = match kb.progress {
            Some((done, total)) => format!("{}%", done * 100 / total.max(1)),
            None => "…".to_owned(),
        };
        let (cx, cy) = (button.x + button.w / 2.0, button.y + button.h / 2.0);
        canvas.centered(&text, 14.0, cx, cy, ctx.theme.foreground, ctx.alpha);
        return;
    }
    let strength = if ready { 255 } else { 110 };
    let face = Face::Both(glyph, name);
    draw_face(canvas, ctx, face, button, 14.0, strength);
    if ready {
        regions.push((button, Action::Kb(KbAction::Write)));
    }
}

/// Icon and text centred in `area`.
pub(super) fn draw_face(
    canvas: &mut Canvas,
    ctx: &Ctx,
    face: Face,
    area: Area,
    size: f32,
    strength: u8,
) {
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let color = ctx.theme.foreground;
    let alpha = ctx.fade(strength);
    match face {
        Face::Text(text) => {
            // A long name gets a slightly smaller font before it is cut.
            let room = area.w - 8.0;
            let size = if canvas.text.width(text, size) > room {
                size - 1.5
            } else {
                size
            };
            let text = canvas.text.fit(text, size, room);
            canvas.centered(&text, size, cx, cy, color, alpha);
        }
        Face::Icon(glyph) => canvas.icon(glyph, size + 6.0, cx, cy, color, alpha),
        Face::Both(glyph, text) => {
            let width = canvas.text.width(text, size) + size + 14.0;
            let left = cx - width / 2.0;
            canvas.icon(
                glyph,
                size + 6.0,
                left + (size + 6.0) / 2.0,
                cy,
                color,
                alpha,
            );
            canvas.text(text, size, left + size + 14.0, cy, color, alpha);
        }
    }
}

/// A rounded button; `on` paints it in the accent colour, `None` disables it.
pub(super) fn button(
    canvas: &mut Canvas,
    ctx: &Ctx,
    area: Area,
    face: Face,
    on: bool,
    action: Option<KbAction>,
    regions: &mut Regions,
) {
    let (tint, alpha) = ctx.tint(on);
    let alpha = if action.is_some() { alpha } else { alpha / 2 };
    canvas.rect(area, (area.h / 2.0).min(14.0), tint, ctx.fade(alpha));
    let strength = if action.is_some() { 255 } else { 90 };
    draw_face(canvas, ctx, face, area, 13.0, strength);
    if let Some(action) = action {
        regions.push((area, Action::Kb(action)));
    }
}

/// A row of joined cells with one picked; `None` actions disable the row.
pub(super) fn segments(
    canvas: &mut Canvas,
    ctx: &Ctx,
    area: Area,
    faces: &[Face],
    picked: Option<usize>,
    action: Option<Pick>,
    regions: &mut Regions,
) {
    let strength = if action.is_some() { 255 } else { 90 };
    canvas.rect(area, area.h / 2.0, ctx.theme.foreground, ctx.fade(14));
    let width = area.w / faces.len().max(1) as f32;
    for (i, face) in faces.iter().enumerate() {
        let cell = Area::new(area.x + i as f32 * width, area.y, width, area.h);
        if picked == Some(i) {
            let inner = Area::new(cell.x + 3.0, cell.y + 3.0, cell.w - 6.0, cell.h - 6.0);
            let alpha = if action.is_some() { 120 } else { 50 };
            canvas.rect(inner, inner.h / 2.0, ctx.theme.accent, ctx.fade(alpha));
        }
        draw_face(canvas, ctx, *face, cell, 12.0, strength);
        if let Some(action) = action {
            regions.push((cell, Action::Kb(action(i))));
        }
    }
}

/// Row caption at the left edge of a row.
pub(super) fn caption(canvas: &mut Canvas, ctx: &Ctx, glyph: Glyph, x: f32, cy: f32) {
    canvas.icon(glyph, 20.0, x + 12.0, cy, ctx.theme.accent, ctx.alpha);
}

/// Hue `h` in 0..1 at full saturation.
pub(super) fn hue(h: f32) -> Rgb {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let byte = |v: f32| (v * 255.0).round() as u8;
    [byte(r), byte(g), byte(b)]
}
