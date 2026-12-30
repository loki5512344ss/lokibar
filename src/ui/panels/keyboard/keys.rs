//! Keys page: the picked key, its layer, a pressed combination, media, mouse and macros.

use ak820::Layer;
use ak820::layout;

use super::board::legend;
use super::{Face, KbAction, Regions, button};
use crate::sys::kb::{Bind, hid};
use crate::ui::canvas::{Area, Canvas};
use crate::ui::icons::Glyph;
use crate::ui::panels::Ctx;

const CHOICES: [(Face<'static>, Option<Bind>); 13] = [
    (Face::Icon(Glyph::Previous), Some(Bind::Media(0xB6))),
    (Face::Icon(Glyph::Play), Some(Bind::Media(0xCD))),
    (Face::Icon(Glyph::Next), Some(Bind::Media(0xB5))),
    (Face::Icon(Glyph::Muted), Some(Bind::Media(0xE2))),
    (Face::Icon(Glyph::VolumeDown), Some(Bind::Media(0xEA))),
    (Face::Icon(Glyph::Volume), Some(Bind::Media(0xE9))),
    (Face::Text("ЛКМ"), Some(Bind::Mouse(1))),
    (Face::Text("СКМ"), Some(Bind::Mouse(4))),
    (Face::Text("ПКМ"), Some(Bind::Mouse(2))),
    (Face::Both(Glyph::Mouse, "↑"), Some(Bind::WheelUp)),
    (Face::Both(Glyph::Mouse, "↓"), Some(Bind::WheelDown)),
    (Face::Both(Glyph::Block, "Выкл"), Some(Bind::Disabled)),
    (Face::Both(Glyph::Reboot, "Как было"), None),
];
/// Choices per row: media, mouse, the rest.
const ROWS: [std::ops::Range<usize>; 3] = [0..6, 6..11, 11..13];

/// Binding of a choice; the inner `None` means factory behaviour.
pub fn choice(at: usize) -> Option<Option<Bind>> {
    CHOICES.get(at).map(|(_, bind)| bind.clone())
}

/// How a binding is shown on a key.
pub(super) enum Shown {
    Icon(Glyph),
    Text(String),
}

impl Shown {
    pub(super) fn face(&self) -> Face<'_> {
        match self {
            Self::Icon(glyph) => Face::Icon(*glyph),
            Self::Text(text) => Face::Text(text),
        }
    }
}

pub(super) fn shown(bind: &Bind) -> Shown {
    let media = CHOICES.iter().find(|(_, b)| b.as_ref() == Some(bind));
    match (bind, media) {
        (Bind::Key { mods, usage }, _) => Shown::Text(hid::combo(*mods, *usage)),
        (Bind::Text(_), _) => Shown::Icon(Glyph::TextFields),
        (Bind::Disabled, _) => Shown::Icon(Glyph::Block),
        (_, Some((Face::Icon(glyph), _))) => Shown::Icon(*glyph),
        (_, Some((Face::Text(text), _))) => Shown::Text((*text).to_owned()),
        _ => Shown::Text("?".to_owned()),
    }
}

pub(super) fn draw(canvas: &mut Canvas, ctx: &Ctx, body: Area, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let theme = ctx.theme;
    let picked = kb.key.and_then(layout::key);
    let editable = picked.is_some_and(|k| kb.editable(k.index));

    // The picked key and what it does now.
    let card = Area::new(body.x, body.y, 300.0, 92.0);
    ctx.card(canvas, card);
    let mid = card.y + card.h / 2.0;
    match picked {
        Some(key) => {
            let name = match legend(key) {
                "" => "Space",
                name => name,
            };
            let cap = Area::new(card.x + 16.0, mid - 30.0, 60.0, 60.0);
            canvas.rect(cap, 12.0, theme.foreground, ctx.fade(24));
            let face = Face::Text(name);
            super::draw_face(canvas, ctx, face, cap, 15.0, 255);
            canvas.icon(
                Glyph::ArrowRight,
                20.0,
                card.x + 104.0,
                mid,
                theme.accent,
                ctx.alpha,
            );
            let target = Area::new(card.x + 128.0, mid - 30.0, card.w - 144.0, 60.0);
            let now = kb.draft.keys.layer(kb.layer).get(&key.index).map(shown);
            let now = now.unwrap_or_else(|| Shown::Text(name.to_owned()));
            let strength = if editable { 255 } else { 90 };
            super::draw_face(canvas, ctx, now.face(), target, 15.0, strength);
        }
        None => canvas.icon(
            Glyph::Keyboard,
            36.0,
            card.x + card.w / 2.0,
            mid,
            theme.accent,
            ctx.fade(140),
        ),
    }

    let layers = Area::new(body.x, card.y + card.h + 14.0, 300.0, 40.0);
    let faces = [Face::Text("Обычный"), Face::Text("Fn")];
    let at = usize::from(kb.layer == Layer::Fn);
    let pick = |i: usize| KbAction::Layer(if i == 0 { Layer::Normal } else { Layer::Fn });
    super::segments(canvas, ctx, layers, &faces, Some(at), Some(&pick), regions);

    let press = Area::new(body.x, layers.y + 54.0, 300.0, 48.0);
    let face = if kb.capture {
        Face::Both(Glyph::Keyboard, "…")
    } else {
        Face::Both(Glyph::Keyboard, "Нажать")
    };
    let act = editable.then_some(KbAction::Capture);
    button(canvas, ctx, press, face, kb.capture, act, regions);

    let x = body.x + 332.0;
    let size = 64.0;
    for (row, range) in ROWS.iter().enumerate() {
        let y = body.y + row as f32 * 58.0;
        for (slot, at) in range.clone().enumerate() {
            let (face, bind) = &CHOICES[at];
            let wide = row == 2;
            let w = if wide { size * 2.0 + 8.0 } else { size };
            let cell = Area::new(
                x + slot as f32 * (size + 8.0) * if wide { 2.0 } else { 1.0 },
                y,
                w,
                48.0,
            );
            let current = picked.and_then(|k| kb.draft.keys.layer(kb.layer).get(&k.index));
            let on = picked.is_some() && current == bind.as_ref();
            let act = editable.then_some(KbAction::Bind(at));
            button(canvas, ctx, cell, *face, on, act, regions);
        }
    }

    macro_field(canvas, ctx, body, editable, regions);
}

/// Text field, the button that binds it, and the factory reset.
fn macro_field(canvas: &mut Canvas, ctx: &Ctx, body: Area, editable: bool, regions: &mut Regions) {
    let kb = &ctx.model.kb;
    let theme = ctx.theme;
    let x = body.x + 332.0 + 6.0 * 72.0 + 24.0;
    let w = body.x + body.w - x;
    let field = Area::new(x, body.y, w, 48.0);
    if kb.typing {
        let ring = Area::new(field.x - 2.0, field.y - 2.0, field.w + 4.0, field.h + 4.0);
        canvas.rect(ring, 14.0, theme.accent, ctx.alpha);
        canvas.rect(field, 12.0, theme.background, ctx.alpha);
    }
    canvas.rect(field, 12.0, theme.foreground, ctx.fade(24));
    let mid = field.y + field.h / 2.0;
    canvas.icon(
        Glyph::TextFields,
        20.0,
        field.x + 22.0,
        mid,
        theme.accent,
        ctx.alpha,
    );
    let caret = if kb.typing { "▏" } else { "" };
    let text = canvas
        .text
        .fit(&format!("{}{caret}", kb.text), 14.0, field.w - 56.0);
    ctx.label(canvas, &text, 14.0, field.x + 44.0, mid, 255);
    regions.push((field, crate::ui::Action::Kb(KbAction::Field)));

    let bind = Area::new(x, field.y + 58.0, w, 48.0);
    let ready = editable && kb.macro_text().is_some();
    let face = Face::Both(Glyph::Check, "Макрос");
    button(
        canvas,
        ctx,
        bind,
        face,
        false,
        ready.then_some(KbAction::Macro),
        regions,
    );

    let reset = Area::new(x, body.y + body.h - 48.0, w, 48.0);
    let face = if kb.armed {
        Face::Both(Glyph::Reboot, "Точно?")
    } else {
        Face::Both(Glyph::Reboot, "Заводские")
    };
    let any = !kb.draft.keys.normal.is_empty() || !kb.draft.keys.fn_layer.is_empty();
    let act = (any || kb.saved.keys != Default::default()).then_some(KbAction::Reset);
    button(canvas, ctx, reset, face, kb.armed, act, regions);
}
