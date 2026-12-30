//! Content of the collapsed islands.

use lokibar_dbus::{PlaybackStatus, TrayStatus};

use super::super::canvas::{Area, Canvas};
use super::super::icons::Glyph;
use super::super::theme::Theme;
use super::super::{Action, Model, Tab};

const ICON: f32 = 18.0;
const SLOT: f32 = 26.0;

/// One icon with an optional reading next to it.
type Segment = (Option<Glyph>, String);

const GLYPH: f32 = 18.0;
const SPACE: f32 = 14.0;

/// Video titles are left out of the bar.
fn youtube(url: Option<&str>) -> bool {
    url.is_some_and(|u| u.contains("youtube.com/") || u.contains("youtu.be/"))
}

fn center_segments(model: &Model) -> Vec<Segment> {
    let mut list = vec![(None, format!("{}  ·  {}", model.clock, model.date))];
    if let Some(end) = model.timer {
        let left = (end - model.unix).max(0);
        list.push((
            Some(Glyph::Timer),
            format!("{}:{:02}", left / 60, left % 60),
        ));
    }
    if let Some(m) = &model.media
        && m.status == PlaybackStatus::Playing
        && !youtube(m.url.as_deref())
    {
        list.push((Some(Glyph::Music), m.title.chars().take(36).collect()));
    }
    list
}

fn status_segments(model: &Model) -> Vec<Segment> {
    let s = &model.stats;
    let mut list = vec![
        (Some(Glyph::Cpu), format!("{}%", s.cpu)),
        (Some(Glyph::Memory), format!("{:.1}", s.ram_used_gib)),
    ];
    if let Some((volume, muted)) = s.volume {
        let glyph = if muted { Glyph::Muted } else { Glyph::Volume };
        list.push((Some(glyph), format!("{volume}%")));
    }
    let net = if s.uplinks.is_empty() {
        Glyph::Offline
    } else {
        Glyph::Wifi
    };
    list.push((Some(net), String::new()));
    list.push((Some(Glyph::Power), String::new()));
    list
}

fn segment_width(canvas: &mut Canvas, (glyph, text): &Segment) -> f32 {
    let icon = glyph.map_or(0.0, |_| GLYPH);
    let gap = if glyph.is_some() && !text.is_empty() {
        5.0
    } else {
        0.0
    };
    let label = if text.is_empty() {
        0.0
    } else {
        canvas.text.width(text, 14.0)
    };
    icon + gap + label
}

fn segments_width(canvas: &mut Canvas, list: &[Segment]) -> f32 {
    let sum: f32 = list.iter().map(|s| segment_width(canvas, s) + SPACE).sum();
    (sum - SPACE).max(0.0)
}

fn draw_segments(
    canvas: &mut Canvas,
    theme: Theme,
    list: &[Segment],
    mut x: f32,
    mid: f32,
    alpha: u8,
) {
    for segment in list {
        let width = segment_width(canvas, segment);
        let (glyph, text) = segment;
        let mut at = x;
        if let Some(glyph) = glyph {
            canvas.icon(*glyph, GLYPH, at + GLYPH / 2.0, mid, theme.accent, alpha);
            at += GLYPH + 5.0;
        }
        if !text.is_empty() {
            canvas.text(text, 14.0, at, mid, theme.foreground, alpha);
        }
        x += width + SPACE;
    }
}

pub(super) fn center_width(canvas: &mut Canvas, model: &Model) -> f32 {
    segments_width(canvas, &center_segments(model))
}

pub(super) fn draw_center(
    canvas: &mut Canvas,
    theme: Theme,
    model: &Model,
    area: Area,
    alpha: u8,
    regions: &mut Vec<(Area, Action)>,
) {
    let list = center_segments(model);
    let mut x = area.x + (area.w - segments_width(canvas, &list)) / 2.0;
    draw_segments(canvas, theme, &list, x, area.y + 16.0, alpha);
    for segment in &list {
        let width = segment_width(canvas, segment);
        let target = Area::new(x - SPACE / 2.0, area.y, width + SPACE, area.h);
        let action = match segment.0 {
            Some(Glyph::Timer) => Action::CancelTimer,
            Some(Glyph::Music) => Action::Show(Tab::Media),
            _ => Action::Show(Tab::Day),
        };
        regions.push((target, action));
        x += width + SPACE;
    }
}

fn visible(model: &Model) -> impl Iterator<Item = &lokibar_dbus::TrayItem> {
    model
        .tray
        .iter()
        .filter(|i| i.status != TrayStatus::Passive)
}

/// Tray icons shown right now: none while the drawer is closed.
fn drawer(model: &Model, open: bool) -> usize {
    if open { visible(model).count() } else { 0 }
}

pub(super) fn status_width(canvas: &mut Canvas, model: &Model, open: bool) -> f32 {
    let arrow = if visible(model).next().is_some() {
        SLOT
    } else {
        0.0
    };
    let icons = drawer(model, open) as f32 * SLOT;
    segments_width(canvas, &status_segments(model)) + arrow + icons
}

/// Tray icons followed by the system readings, inside the right island.
pub(super) fn draw_status(
    canvas: &mut Canvas,
    theme: Theme,
    model: &Model,
    area: Area,
    open: bool,
    alpha: u8,
    regions: &mut Vec<(Area, Action)>,
) {
    let mid = area.y + 16.0;
    let mut x = area.x + (area.w - status_width(canvas, model, open)) / 2.0;
    if visible(model).next().is_some() {
        let glyph = if open { Glyph::Up } else { Glyph::Down };
        canvas.icon(glyph, 18.0, x + 9.0, mid, theme.accent, alpha);
        let target = Area::new(x - 4.0, mid - 14.0, SLOT, 28.0);
        regions.push((target, Action::Drawer));
        x += SLOT;
    }
    for item in visible(model).take(drawer(model, open)) {
        let place = Area::new(x, mid - ICON / 2.0, ICON, ICON);
        match &item.icon {
            Some(icon) => canvas.image(&icon.rgba, icon.width, icon.height, place, alpha),
            None => {
                let letter: String = item.title.chars().take(1).collect();
                canvas.centered(&letter, 13.0, x + ICON / 2.0, mid, theme.accent, alpha);
            }
        }
        let target = Area::new(x - 3.0, mid - 14.0, SLOT, 28.0);
        regions.push((target, Action::Tray(item.address.clone())));
        x += SLOT;
    }
    let list = status_segments(model);
    draw_segments(canvas, theme, &list, x, mid, alpha);
    for segment in &list {
        let width = segment_width(canvas, segment);
        let tab = match segment.0 {
            Some(Glyph::Cpu | Glyph::Memory) => Tab::System,
            Some(Glyph::Volume | Glyph::Muted) => Tab::Media,
            Some(Glyph::Wifi | Glyph::Offline) => Tab::Net,
            _ => Tab::Home,
        };
        let target = Area::new(x - SPACE / 2.0, mid - 14.0, width + SPACE, 28.0);
        regions.push((target, Action::Show(tab)));
        x += width + SPACE;
    }
}
