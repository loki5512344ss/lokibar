//! The keyboard drawn from its real layout, lit like the draft says.

use ak820::Effect;
use ak820::layout::{self, KeyInfo};

use super::keys::shown;
use super::{Face, KbAction, Regions, draw_face, hue};
use crate::sys::kb::{Board, Page};
use crate::ui::Action;
use crate::ui::canvas::{Area, Canvas};
use crate::ui::panels::Ctx;
use crate::ui::theme::Rgb;

/// Case border around the keys, in key units.
const MARGIN: f32 = 0.4;
const INSET: f32 = 2.5;

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, band: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let (wu, hu) = layout::size();
    let unit = (band.w / (wu + 2.0 * MARGIN)).min(band.h / (hu + 2.0 * MARGIN));
    let (cw, ch) = ((wu + 2.0 * MARGIN) * unit, (hu + 2.0 * MARGIN) * unit);
    let case = Area::new(
        band.x + (band.w - cw) / 2.0,
        band.y + (band.h - ch) / 2.0,
        cw,
        ch,
    );
    canvas.rect(case, 22.0, ctx.theme.foreground, ctx.fade(14));
    let (ox, oy) = (case.x + MARGIN * unit, case.y + MARGIN * unit);

    // The knob sits in the free corner above Home.
    let knob = unit * 0.8;
    let (kx, ky) = (ox + (wu - 0.5) * unit, oy + 0.5 * unit);
    let ring = Area::new(kx - knob / 2.0, ky - knob / 2.0, knob, knob);
    canvas.rect(ring, knob / 2.0, ctx.theme.foreground, ctx.fade(40));
    let cap = Area::new(ring.x + 4.0, ring.y + 4.0, knob - 8.0, knob - 8.0);
    canvas.rect(cap, cap.w / 2.0, ctx.theme.background, ctx.fade(200));

    for key in layout::keys() {
        let area = Area::new(
            ox + key.x() * unit + INSET,
            oy + key.y() * unit + INSET,
            key.width() * unit - 2.0 * INSET,
            key.height() * unit - 2.0 * INSET,
        );
        draw_key(canvas, ctx, kb, key, area, wu);
        let clickable = match kb.page {
            Page::Light => true,
            Page::Keys => key.index != layout::FN_INDEX,
            _ => false,
        };
        if clickable {
            regions.push((area, Action::Kb(KbAction::Key(key.index))));
        }
    }
}

fn draw_key(canvas: &mut Canvas, ctx: &Ctx, kb: &Board, key: &KeyInfo, area: Area, wu: f32) {
    let theme = ctx.theme;
    let picked = kb.page == Page::Keys && kb.key == Some(key.index);
    if picked {
        let ring = Area::new(area.x - 2.5, area.y - 2.5, area.w + 5.0, area.h + 5.0);
        canvas.rect(ring, 10.0, theme.accent, ctx.alpha);
        canvas.rect(area, 8.0, theme.background, ctx.alpha);
    }
    canvas.rect(area, 8.0, theme.foreground, ctx.fade(20));
    let mut strength = 230;
    let mut face = Face::Text(legend(key));
    let bound;
    match kb.page {
        Page::Light => {
            if let Some(color) = glow(kb, theme.accent, key, wu) {
                let level = if kb.draft.custom {
                    kb.draft.light.brightness
                } else {
                    kb.draft.light.brightness.max(1)
                };
                let alpha = 40 + u16::from(level.min(5)) * 22;
                canvas.rect(area, 8.0, color, ctx.fade(alpha as u8));
            }
        }
        Page::Keys => {
            if let Some(bind) = kb.draft.keys.layer(kb.layer).get(&key.index) {
                canvas.rect(area, 8.0, theme.accent, ctx.fade(110));
                bound = shown(bind);
                face = bound.face();
            } else if !kb.editable(key.index) {
                strength = 70;
            }
        }
        _ => strength = 160,
    }
    let size = if area.w < 50.0 && legend(key).chars().count() > 3 {
        10.0
    } else {
        12.0
    };
    let label = Area::new(area.x + 2.0, area.y, area.w - 4.0, area.h);
    draw_face(canvas, ctx, face, label, size, strength);
}

/// Colour a key shows on the lighting page, if it is lit.
fn glow(kb: &Board, accent: Rgb, key: &KeyInfo, wu: f32) -> Option<Rgb> {
    let draft = &kb.draft;
    if draft.custom {
        return draft.paint.get(&key.index).copied();
    }
    let light = &draft.light;
    let caps = light.effect().caps();
    match light.effect() {
        Effect::Off => None,
        _ if (light.rainbow && caps.rainbow) || !caps.color => {
            Some(hue((key.x() + key.width() / 2.0) / wu * 0.85))
        }
        _ => Some(kb.color(accent)),
    }
}

/// Short printed legend of a key.
pub(super) fn legend(key: &KeyInfo) -> &'static str {
    match key.id {
        "delete" => "Del",
        "grave" => "`",
        "minus" => "-",
        "equal" => "=",
        "backspace" => "⌫",
        "home" => "Home",
        "lbracket" => "[",
        "rbracket" => "]",
        "backslash" => "\\",
        "capslock" => "Caps",
        "semicolon" => ";",
        "quote" => "'",
        "lshift" | "rshift" => "Shift",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "lctrl" | "rctrl" => "Ctrl",
        "win" => "Win",
        "lalt" | "ralt" => "Alt",
        "space" => "",
        id if id.len() == 1 => key.label.get(key.label.len() - 1..).unwrap_or(key.label),
        _ => key.label,
    }
}
