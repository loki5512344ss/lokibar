//! Weather next to the calendar.

use super::super::Ctx;
use crate::sys::data::weather::Weather;
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;

const MONTHS: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

const WEEK: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

const WEATHER: f32 = 344.0;

/// Year and month `shift` months away, the weekday of its first day (0 is
/// Monday) and its day count.
pub fn month_grid(year: i16, month: i8, shift: i32) -> Option<(i16, i8, usize, i8)> {
    let months = i32::from(year) * 12 + i32::from(month) - 1 + shift;
    let year = i16::try_from(months.div_euclid(12)).ok()?;
    let month = i8::try_from(months.rem_euclid(12) + 1).ok()?;
    let first = jiff::civil::Date::new(year, month, 1).ok()?;
    let offset = first.weekday().to_monday_zero_offset();
    Some((
        year,
        month,
        usize::try_from(offset).ok()?,
        first.days_in_month(),
    ))
}

/// Picture for a World Weather Online condition code.
pub fn glyph(code: u32) -> Glyph {
    match code {
        113 => Glyph::Sunny,
        116 => Glyph::PartlyCloudy,
        119 | 122 => Glyph::Cloudy,
        143 | 248 | 260 => Glyph::Foggy,
        200 | 386..=395 => Glyph::Storm,
        179 | 227 | 230 | 323..=338 | 350 | 368..=377 => Glyph::Snowy,
        _ => Glyph::Rainy,
    }
}

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, regions: &mut Vec<(Area, Action)>) {
    let area = ctx.area;
    let left = Area::new(area.x, area.y, WEATHER, area.h);
    ctx.card(canvas, left);
    match &ctx.model.weather {
        Some(weather) => forecast(canvas, ctx, left, weather),
        None => {
            let (cx, cy) = (left.x + left.w / 2.0, left.y + left.h / 2.0);
            let color = ctx.theme.foreground;
            canvas.centered("Узнаю погоду…", 14.0, cx, cy, color, ctx.fade(130));
        }
    }
    let x = area.x + WEATHER + 12.0;
    let right = Area::new(x, area.y, area.w - WEATHER - 12.0, area.h);
    ctx.card(canvas, right);
    calendar(canvas, ctx, right, regions);
}

fn forecast(canvas: &mut Canvas, ctx: &Ctx, card: Area, weather: &Weather) {
    let theme = ctx.theme;
    let color = theme.foreground;
    let x = card.x + 20.0;
    let top = card.y;
    canvas.icon(
        glyph(weather.code),
        72.0,
        x + 36.0,
        top + 62.0,
        theme.accent,
        ctx.alpha,
    );
    let temp = format!("{}°", weather.temp);
    ctx.label(canvas, &temp, 48.0, x + 92.0, top + 52.0, 255);
    let feels = format!("ощущается {}°", weather.feels);
    ctx.label(canvas, &feels, 12.0, x + 94.0, top + 92.0, 150);
    let text = canvas.text.fit(&weather.text, 15.0, card.w - 40.0);
    ctx.label(canvas, &text, 15.0, x, top + 130.0, 255);
    let place = canvas.text.fit(&weather.place, 12.0, card.w - 40.0);
    canvas.text(&place, 12.0, x, top + 154.0, theme.accent, ctx.alpha);
    let more = format!(
        "влажность {}%  ·  ветер {} км/ч",
        weather.humidity, weather.wind
    );
    ctx.label(canvas, &more, 12.0, x, top + 180.0, 150);

    let mut y = top + 232.0;
    for day in weather.days.iter().take(3) {
        let row = Area::new(card.x + 12.0, y - 24.0, card.w - 24.0, 48.0);
        canvas.rect(row, 12.0, color, ctx.fade(14));
        let date: jiff::civil::Date = day.date.parse().unwrap_or_default();
        let weekday = date.weekday().to_monday_zero_offset() as usize;
        let name = format!("{} {}", WEEK[weekday.min(6)], date.day());
        ctx.label(canvas, &name, 13.0, row.x + 14.0, y, 220);
        let cx = row.x + row.w / 2.0;
        canvas.icon(glyph(day.code), 24.0, cx, y, theme.accent, ctx.alpha);
        let range = format!("{}° … {}°", day.low, day.high);
        let width = canvas.text.width(&range, 13.0);
        ctx.label(canvas, &range, 13.0, row.x + row.w - 14.0 - width, y, 255);
        y += 56.0;
    }
}

fn calendar(canvas: &mut Canvas, ctx: &Ctx, card: Area, regions: &mut Vec<(Area, Action)>) {
    let Ctx { theme, model, .. } = *ctx;
    let color = theme.foreground;
    let cx = card.x + card.w / 2.0;
    let top = card.y;
    canvas.centered(&model.clock, 40.0, cx, top + 46.0, color, ctx.alpha);
    canvas.centered(&model.date, 13.0, cx, top + 84.0, theme.accent, ctx.alpha);

    let (year, month, today) = model.today;
    let grid = month_grid(year, month, model.month);
    let Some((shown_year, shown_month, offset, days)) = grid else {
        return;
    };
    let header = format!("{} {shown_year}", MONTHS[(shown_month - 1) as usize]);
    let y = top + 122.0;
    canvas.centered(&header, 15.0, cx, y, color, ctx.alpha);
    let cell = (card.w - 40.0) / 7.0;
    for (glyph, at, step) in [
        (Glyph::Left, card.x + 30.0, -1),
        (Glyph::Right, card.x + card.w - 30.0, 1),
    ] {
        canvas.icon(glyph, 22.0, at, y, theme.accent, ctx.alpha);
        regions.push((
            Area::new(at - 16.0, y - 14.0, 32.0, 28.0),
            Action::Month(step),
        ));
    }

    let column = |i: usize| card.x + 20.0 + cell * (i as f32 + 0.5);
    for (i, day) in WEEK.iter().enumerate() {
        canvas.centered(day, 12.0, column(i), top + 156.0, color, ctx.fade(110));
    }
    for day in 1..=days {
        let index = offset + usize::try_from(day - 1).unwrap_or(0);
        let x = column(index % 7);
        let y = top + 190.0 + 36.0 * (index / 7) as f32;
        let is_today = model.month == 0 && day == today;
        let tint = if is_today {
            canvas.rect(
                Area::new(x - 15.0, y - 15.0, 30.0, 30.0),
                15.0,
                theme.accent,
                ctx.alpha,
            );
            theme.background
        } else if index % 7 > 4 {
            theme.accent
        } else {
            color
        };
        canvas.centered(&day.to_string(), 13.0, x, y, tint, ctx.alpha);
    }
}
