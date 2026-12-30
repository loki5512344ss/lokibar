use super::Ctx;
use crate::sys::apps::{Category, search};
use crate::sys::tools::Special;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;

pub const ROWS: usize = 9;
const TAB: f32 = 30.0;
const ROW: f32 = 38.0;

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let Ctx {
        theme, model, area, ..
    } = *ctx;
    let (x, w) = (area.x + 16.0, area.w - 32.0);
    let field = Area::new(x, area.y + 16.0, w, 40.0);
    canvas.rect(field, 12.0, theme.foreground, ctx.fade(24));
    let mid = field.y + 20.0;
    canvas.icon(Glyph::Search, 18.0, x + 20.0, mid, theme.accent, ctx.alpha);
    let (query, alpha) = if model.query.is_empty() {
        ("Найти приложение", 110)
    } else {
        (model.query.as_str(), 255)
    };
    let query = canvas.text.fit(query, 15.0, w - 60.0);
    canvas.text(
        &query,
        15.0,
        x + 42.0,
        mid,
        theme.foreground,
        ctx.fade(alpha),
    );

    let tab = w / Category::TABS.len() as f32;
    let top = field.y + field.h + 8.0;
    for (i, (category, label)) in Category::TABS.iter().enumerate() {
        let button = Area::new(x + i as f32 * tab + 2.0, top, tab - 4.0, TAB);
        let on = *category == model.category && model.query.is_empty();
        let (tint, alpha) = if on {
            (theme.accent, 70)
        } else {
            (theme.foreground, 16)
        };
        canvas.rect(button, TAB / 2.0, tint, ctx.fade(alpha));
        let (cx, cy) = (button.x + button.w / 2.0, top + TAB / 2.0);
        canvas.centered(label, 12.0, cx, cy, theme.foreground, ctx.alpha);
        regions.push((button, Action::Category(*category)));
    }

    let found = search(&model.apps, &model.query, model.category);
    let mut y = top + TAB + 8.0;
    let special = model.special();
    let mut rows = ROWS;
    let offset = usize::from(special.is_some());
    if let Some(special) = &special {
        let row = Area::new(x, y, w, ROW - 2.0);
        if model.selected == 0 {
            canvas.rect(row, 10.0, theme.accent, ctx.fade(60));
        }
        let (glyph, text) = match special {
            Special::Sum(value) => (Glyph::Calculate, format!("= {value}")),
            Special::Timer(minutes) => (Glyph::Timer, format!("Таймер на {minutes} мин")),
            Special::Keyboard => (Glyph::Keyboard, "Клавиатура".to_owned()),
        };
        canvas.icon(glyph, 20.0, x + 21.0, y + 18.0, theme.accent, ctx.alpha);
        canvas.text(&text, 15.0, x + 44.0, y + 18.0, theme.foreground, ctx.alpha);
        regions.push((row, Action::Launch(0)));
        y += ROW;
        rows -= 1;
    }
    let first = model
        .selected
        .saturating_sub(offset)
        .saturating_sub(rows - 1);
    for (index, app) in found.iter().enumerate().skip(first).take(rows) {
        let row = Area::new(x, y, w, ROW - 2.0);
        let selected = index + offset == model.selected;
        if selected {
            canvas.rect(row, 10.0, theme.accent, ctx.fade(60));
        }
        let badge = Area::new(x + 8.0, y + 5.0, 26.0, 26.0);
        let mid = y + 18.0;
        if !canvas.app_icon(&app.icon, badge, ctx.alpha) {
            canvas.rect(badge, 8.0, theme.accent, ctx.fade(50));
            let letter: String = app.name.chars().take(1).collect();
            let cx = badge.x + 13.0;
            canvas.centered(&letter, 13.0, cx, mid, theme.accent, ctx.alpha);
        }
        let name = canvas.text.fit(&app.name, 14.0, w - 60.0);
        canvas.text(&name, 14.0, x + 44.0, mid, theme.foreground, ctx.alpha);
        regions.push((row, Action::Launch(index + offset)));
        y += ROW;
    }
}
