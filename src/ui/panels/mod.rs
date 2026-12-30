mod control;
mod emoji;
mod keyboard;
mod launcher;
mod notices;
mod picker;

pub use control::month_grid;
pub use emoji::EMOJI_COLUMNS;
pub use keyboard::{KbAction, PICTURE_COLUMNS, PICTURE_ROWS, choice};
pub use launcher::ROWS;
pub use picker::{CLIP_ROWS, WALL_COLUMNS};

use super::canvas::{Area, Canvas};
use super::icons::Glyph;
use super::theme::{Rgb, Theme};
use super::{Action, Model, Panel};

/// Expanded island size.
pub fn size(panel: Panel, model: &Model) -> (f32, f32) {
    match panel {
        Panel::Toast => (400.0, 92.0),
        Panel::Menu => {
            let rows = model
                .menu
                .as_ref()
                .map_or(0, |(_, items)| notices::menu_rows(items).count());
            (280.0, rows as f32 * notices::MENU_ROW + 16.0)
        }
        Panel::Launcher => (460.0, 480.0),
        Panel::Control => (800.0, 520.0),
        Panel::Clipboard => (560.0, 500.0),
        Panel::Wallpapers => (772.0, 500.0),
        Panel::Keys => (760.0, 440.0),
        Panel::Emoji => (640.0, 486.0),
        Panel::Osd => (320.0, 46.0),
        Panel::Keyboard => (1180.0, 680.0),
    }
}

pub fn draw(panel: Panel, canvas: &mut Canvas, ctx: Ctx, regions: &mut Vec<(Area, Action)>) {
    match panel {
        Panel::Launcher => launcher::draw(canvas, &ctx, regions),
        Panel::Control => control::draw(canvas, &ctx, regions),
        Panel::Clipboard => picker::clipboard(canvas, &ctx, regions),
        Panel::Wallpapers => picker::wallpapers(canvas, &ctx, regions),
        Panel::Keys => picker::keys(canvas, &ctx, regions),
        Panel::Menu => notices::menu(canvas, &ctx, regions),
        Panel::Toast => notices::toast(canvas, &ctx, regions),
        Panel::Emoji => emoji::draw(canvas, &ctx, regions),
        Panel::Osd => notices::osd(canvas, &ctx),
        Panel::Keyboard => keyboard::draw(canvas, &ctx, regions),
    }
}

/// What every panel is drawn from.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub theme: Theme,
    pub model: &'a Model,
    pub area: Area,
    pub alpha: u8,
}

impl Ctx<'_> {
    /// Alpha scaled by the panel fade.
    fn fade(&self, alpha: u8) -> u8 {
        (u16::from(alpha) * u16::from(self.alpha) / 255) as u8
    }

    /// Faint rounded background that groups content.
    fn card(&self, canvas: &mut Canvas, area: Area) {
        canvas.rect(area, 16.0, self.theme.foreground, self.fade(16));
    }

    /// Text in the main colour at `strength` of full opacity.
    fn label(&self, canvas: &mut Canvas, text: &str, size: f32, x: f32, y: f32, strength: u8) {
        let color = self.theme.foreground;
        canvas.text(text, size, x, y, color, self.fade(strength));
    }

    /// A clickable pill; `on` paints it in the accent colour.
    fn pill(
        &self,
        canvas: &mut Canvas,
        area: Area,
        text: &str,
        on: bool,
        action: Action,
        regions: &mut Vec<(Area, Action)>,
    ) {
        let (tint, alpha) = self.tint(on);
        canvas.rect(area, area.h / 2.0, tint, self.fade(alpha));
        let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        canvas.centered(text, 12.0, cx, cy, self.theme.foreground, self.alpha);
        regions.push((area, action));
    }

    fn tint(&self, on: bool) -> (Rgb, u8) {
        if on {
            (self.theme.accent, 100)
        } else {
            (self.theme.foreground, 22)
        }
    }

    /// An icon with a caption under it.
    fn tile(
        &self,
        canvas: &mut Canvas,
        area: Area,
        (glyph, text): (Glyph, &str),
        on: bool,
        action: Action,
        regions: &mut Vec<(Area, Action)>,
    ) {
        let (tint, alpha) = self.tint(on);
        canvas.rect(area, 16.0, tint, self.fade(alpha));
        let cx = area.x + area.w / 2.0;
        let color = self.theme.foreground;
        canvas.icon(
            glyph,
            24.0,
            cx,
            area.y + area.h / 2.0 - 10.0,
            color,
            self.alpha,
        );
        let y = area.y + area.h - 14.0;
        canvas.centered(text, 11.0, cx, y, color, self.fade(180));
        regions.push((area, action));
    }

    /// Horizontal bar filled to `share`.
    fn meter(&self, canvas: &mut Canvas, area: Area, share: f32) {
        let radius = area.h / 2.0;
        canvas.rect(area, radius, self.theme.foreground, self.fade(32));
        let w = (area.w * share.clamp(0.0, 1.0)).max(area.h);
        let used = Area::new(area.x, area.y, w, area.h);
        canvas.rect(used, radius, self.theme.accent, self.alpha);
    }
}
