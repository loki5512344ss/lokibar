//! The control center: a row of tabs and the chosen page.

mod day;
mod home;
mod media;
mod net;
mod system;

pub use day::month_grid;

use super::Ctx;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::{Action, Tab};

const TABS: [(Tab, Glyph, &str); 5] = [
    (Tab::Home, Glyph::Home, "Главная"),
    (Tab::Media, Glyph::Headphones, "Медиа"),
    (Tab::Day, Glyph::Calendar, "День"),
    (Tab::Net, Glyph::Lan, "Сеть"),
    (Tab::System, Glyph::Monitoring, "Система"),
];

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let area = ctx.area;
    let width = (area.w - 32.0 - 4.0 * 8.0) / TABS.len() as f32;
    for (i, (tab, glyph, name)) in TABS.iter().enumerate() {
        let x = area.x + 16.0 + i as f32 * (width + 8.0);
        let button = Area::new(x, area.y + 14.0, width, 34.0);
        let on = ctx.model.tab == *tab;
        let (tint, alpha) = ctx.tint(on);
        canvas.rect(button, 17.0, tint, ctx.fade(if on { alpha } else { 0 }));
        let label = canvas.text.width(name, 13.0);
        let left = button.x + (width - label - 24.0) / 2.0;
        let mid = button.y + 17.0;
        let color = ctx.theme.foreground;
        canvas.icon(*glyph, 18.0, left + 9.0, mid, ctx.theme.accent, ctx.alpha);
        canvas.text(name, 13.0, left + 24.0, mid, color, ctx.alpha);
        regions.push((button, Action::Show(*tab)));
    }
    let page = Ctx {
        area: Area::new(area.x + 16.0, area.y + 60.0, area.w - 32.0, area.h - 76.0),
        ..*ctx
    };
    match ctx.model.tab {
        Tab::Home => home::draw(canvas, &page, regions),
        Tab::Media => media::draw(canvas, &page, regions),
        Tab::Day => day::draw(canvas, &page, regions),
        Tab::Net => net::draw(canvas, &page, regions),
        Tab::System => system::draw(canvas, &page, regions),
    }
}
