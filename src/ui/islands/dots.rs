use super::super::Action;
use super::super::anim::Spring;
use super::super::canvas::{Area, Canvas};
use super::super::theme::Theme;

const GAP: f32 = 8.0;
const DOT: f32 = 10.0;
const ACTIVE: f32 = 32.0;

/// What one workspace dot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub id: i64,
    pub active: bool,
    pub occupied: bool,
}

struct Dot {
    item: Item,
    width: Spring,
    glow: Spring,
}

#[derive(Default)]
pub struct Dots {
    dots: Vec<Dot>,
    hover: Option<i64>,
}

impl Dots {
    pub fn set(&mut self, items: &[Item]) {
        let mut old = std::mem::take(&mut self.dots);
        self.dots = items
            .iter()
            .map(|&item| {
                let mut dot = match old.iter().position(|d| d.item.id == item.id) {
                    Some(i) => old.swap_remove(i),
                    None => Dot {
                        item,
                        width: Spring::new(0.0),
                        glow: Spring::new(0.0),
                    },
                };
                dot.item = item;
                dot
            })
            .collect();
        self.retarget();
    }

    pub fn set_hover(&mut self, hover: Option<i64>) -> bool {
        if self.hover == hover {
            return false;
        }
        self.hover = hover;
        self.retarget();
        true
    }

    fn retarget(&mut self) {
        for dot in &mut self.dots {
            let hovered = self.hover == Some(dot.item.id);
            dot.width.target = match (dot.item.active, hovered) {
                (true, _) => ACTIVE,
                (false, true) => DOT * 1.8,
                (false, false) => DOT,
            };
            dot.glow.target = if dot.item.active { 1.0 } else { 0.0 };
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.dots.iter_mut().fold(false, |moving, dot| {
            let width = dot.width.step(dt);
            let glow = dot.glow.step(dt);
            moving | width | glow
        })
    }

    pub fn width(&self) -> f32 {
        let sum: f32 = self.dots.iter().map(|d| d.width.value + GAP).sum();
        (sum - GAP).max(0.0)
    }

    pub fn draw(
        &self,
        canvas: &mut Canvas,
        theme: Theme,
        mut x: f32,
        mid: f32,
        alpha: u8,
        regions: &mut Vec<(Area, Action)>,
    ) {
        for dot in &self.dots {
            let glow = dot.glow.value.clamp(0.0, 1.0);
            let base = if dot.item.occupied { 190.0 } else { 70.0 };
            let fade = f32::from(alpha) / 255.0;
            let area = Area::new(x, mid - DOT / 2.0, dot.width.value.max(0.0), DOT);
            let idle = (base * (1.0 - glow) * fade) as u8;
            canvas.rect(area, DOT, theme.foreground, idle);
            canvas.rect(area, DOT, theme.accent, (255.0 * glow * fade) as u8);
            // A taller target than the dot itself is easier to click.
            let target = Area::new(x - GAP / 2.0, mid - 14.0, area.w + GAP, 28.0);
            regions.push((target, Action::Workspace(dot.item.id)));
            x += area.w + GAP;
        }
    }
}
