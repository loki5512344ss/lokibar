mod bar;
mod dots;

pub use dots::Item;

use super::anim::Spring;
use super::canvas::{Area, Canvas};
use super::icons::Glyph;
use super::panels::Ctx;
use super::theme::Theme;
use super::{Action, Model, Panel, panels};
use dots::Dots;

const TOP: f32 = 6.0;
const HEIGHT: f32 = 32.0;
const EDGE: f32 = 12.0;
const PAD: f32 = 14.0;
const FILL: u8 = 215;
/// Where the launcher lands: the middle of a 1080p screen.
const CENTRE_TOP: f32 = 280.0;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Center,
    Right,
}

/// One floating island that morphs into its panel.
struct Island {
    side: Side,
    /// Panel opened by a click on the collapsed island.
    panel: Panel,
    width: Spring,
    height: Spring,
    open: Spring,
    top: Spring,
}

impl Island {
    fn new(side: Side, panel: Panel) -> Self {
        Self {
            side,
            panel,
            width: Spring::new(0.0),
            height: Spring::firm(HEIGHT),
            open: Spring::new(0.0),
            top: Spring::firm(TOP),
        }
    }

    fn area(&self, screen: f32) -> Area {
        let w = self.width.value.max(HEIGHT);
        let x = match self.side {
            Side::Left => EDGE,
            Side::Center => (screen - w) / 2.0,
            Side::Right => screen - EDGE - w,
        };
        Area::new(x, self.top.value, w, self.height.value.max(HEIGHT))
    }

    fn step(&mut self, dt: f32) -> bool {
        self.width.step(dt) | self.height.step(dt) | self.open.step(dt) | self.top.step(dt)
    }
}

/// Everything one monitor shows.
pub struct View {
    islands: [Island; 3],
    dots: Dots,
    pub open: Option<Panel>,
    pub tray_open: bool,
    regions: Vec<(Area, Action)>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            islands: [
                Island::new(Side::Left, Panel::Launcher),
                Island::new(Side::Center, Panel::Control),
                Island::new(Side::Right, Panel::Control),
            ],
            dots: Dots::default(),
            open: None,
            tray_open: false,
            regions: Vec::new(),
        }
    }
}

impl View {
    pub fn set_items(&mut self, items: &[Item]) {
        self.dots.set(items);
    }

    /// Panel a given island shows right now.
    fn shown(&self, side: Side, model: &Model) -> Option<Panel> {
        let center = side == Side::Center && self.open.is_none();
        let popup = if model.osd {
            Some(Panel::Osd)
        } else {
            model.toast.is_some().then_some(Panel::Toast)
        };
        self.open
            .filter(|&p| side_of(p) == side)
            .or(popup.filter(|_| center))
    }

    /// The topmost action under the pointer, from the last drawn frame.
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.regions
            .iter()
            .rev()
            .find(|(area, _)| area.contains(x, y))
            .map(|(_, action)| action.clone())
    }

    /// First row below everything the last frame could have painted.
    pub fn bottom(&self, screen: f32) -> f32 {
        self.island_areas(screen)
            .iter()
            .fold(0.0, |low, a| low.max(a.y + a.h + 2.0))
    }

    /// Screen areas covered by islands, for the input region.
    pub fn island_areas(&self, screen: f32) -> [Area; 3] {
        [0, 1, 2].map(|i| self.islands[i].area(screen))
    }

    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        let hit = match self.hit(x, y) {
            Some(Action::Workspace(id)) => Some(id),
            _ => None,
        };
        self.dots.set_hover(hit)
    }

    /// Draws a frame after advancing by `dt`; true while still animating.
    pub fn draw(&mut self, canvas: &mut Canvas, theme: Theme, model: &Model, dt: f32) -> bool {
        let screen = canvas.pixmap.width() as f32;
        self.regions.clear();
        let mut moving = self.dots.step(dt);
        for index in 0..self.islands.len() {
            let (side, panel) = (self.islands[index].side, self.islands[index].panel);
            let shown = self.shown(side, model);
            let collapsed = match side {
                Side::Left => 30.0 + self.dots.width() + PAD * 2.0,
                Side::Center => bar::center_width(canvas, model) + PAD * 2.0,
                Side::Right => bar::status_width(canvas, model, self.tray_open) + PAD * 2.0,
            };
            let island = &mut self.islands[index];
            let (w, h) = shown.map_or((collapsed, HEIGHT), |p| panels::size(p, model));
            if island.width.value == 0.0 {
                island.width = Spring::new(w);
            }
            island.width.target = w;
            island.height.target = h;
            island.open.target = if shown.is_some() { 1.0 } else { 0.0 };
            island.top.target = if shown.is_some_and(floating) {
                // Tall panels rise so that they stay in the middle.
                CENTRE_TOP
                    .min((canvas.pixmap.height() as f32 - h) / 2.0)
                    .max(TOP)
            } else {
                TOP
            };
            moving |= island.step(dt);
            let area = island.area(screen);
            let open = island.open.value.clamp(0.0, 1.0);
            canvas.rect(area, HEIGHT / 2.0 + 6.0 * open, theme.background, FILL);
            self.regions.push((area, Action::Toggle(panel)));
            // The bar content fades out first, then the panel fades in.
            let bar = ((1.0 - open * 2.5).clamp(0.0, 1.0) * 255.0) as u8;
            let body = (((open - 0.55) / 0.45).clamp(0.0, 1.0) * 255.0) as u8;
            if bar > 0 {
                self.draw_bar(canvas, theme, model, side, area, bar);
            }
            if body > 0
                && let Some(shown) = shown
            {
                self.regions.push((area, Action::Nothing));
                let regions = &mut self.regions;
                let ctx = Ctx {
                    theme,
                    model,
                    area,
                    alpha: body,
                };
                panels::draw(shown, canvas, ctx, regions);
            }
        }
        moving
    }

    fn draw_bar(
        &mut self,
        canvas: &mut Canvas,
        theme: Theme,
        model: &Model,
        side: Side,
        area: Area,
        alpha: u8,
    ) {
        let mid = TOP + HEIGHT / 2.0;
        match side {
            Side::Left => {
                let x = area.x + PAD;
                canvas.icon(Glyph::Search, 17.0, x + 8.0, mid, theme.accent, alpha);
                self.dots
                    .draw(canvas, theme, x + 30.0, mid, alpha, &mut self.regions);
            }
            Side::Center => {
                bar::draw_center(canvas, theme, model, area, alpha, &mut self.regions);
            }
            Side::Right => {
                let drawer = self.tray_open;
                bar::draw_status(canvas, theme, model, area, drawer, alpha, &mut self.regions);
            }
        }
    }
}

fn side_of(panel: Panel) -> Side {
    match panel {
        Panel::Menu => Side::Right,
        _ => Side::Center,
    }
}

/// Panels that drop into the middle of the screen, away from the bar.
fn floating(panel: Panel) -> bool {
    matches!(
        panel,
        Panel::Launcher
            | Panel::Clipboard
            | Panel::Wallpapers
            | Panel::Keys
            | Panel::Emoji
            | Panel::Keyboard
    )
}
