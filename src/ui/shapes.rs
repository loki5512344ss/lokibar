//! Lines, rings and ready-made pictures.

use tiny_skia::{
    FilterQuality, IntRect, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform,
};

use super::canvas::{Area, Canvas};
use super::theme::Rgb;

/// Frames of the headset sheet: eight columns, six rows.
pub const SPIN_FRAMES: usize = 48;
const SPIN_COLUMNS: usize = 8;

/// The rotating headset, cut into frames on first use.
pub fn headset_frames() -> Vec<Pixmap> {
    let Ok(sheet) = Pixmap::decode_png(include_bytes!("../../assets/headset.png")) else {
        return Vec::new();
    };
    let size = sheet.width() / SPIN_COLUMNS as u32;
    (0..SPIN_FRAMES)
        .filter_map(|i| {
            let x = (i % SPIN_COLUMNS) as u32 * size;
            let y = (i / SPIN_COLUMNS) as u32 * size;
            sheet.clone_rect(IntRect::from_xywh(x as i32, y as i32, size, size)?)
        })
        .collect()
}

fn stroke(canvas: &mut Canvas, path: PathBuilder, width: f32, rgb: Rgb, alpha: u8) {
    let Some(path) = path.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], alpha);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    let still = Transform::identity();
    canvas
        .pixmap
        .stroke_path(&path, &paint, &stroke, still, None);
}

impl Canvas<'_> {
    /// Curve leaving `from` and entering `to` horizontally.
    pub fn wire(&mut self, from: (f32, f32), to: (f32, f32), width: f32, rgb: Rgb, alpha: u8) {
        let bend = (to.0 - from.0) / 2.0;
        let mut path = PathBuilder::new();
        path.move_to(from.0, from.1);
        path.cubic_to(from.0 + bend, from.1, to.0 - bend, to.1, to.0, to.1);
        stroke(self, path, width, rgb, alpha);
    }

    /// `share` of a ring, clockwise from the top.
    pub fn arc(
        &mut self,
        (cx, cy): (f32, f32),
        radius: f32,
        width: f32,
        share: f32,
        rgb: Rgb,
        alpha: u8,
    ) {
        let share = share.clamp(0.0, 1.0);
        if share <= 0.0 {
            return;
        }
        let steps = (share * 96.0).ceil().max(1.0) as usize;
        let mut path = PathBuilder::new();
        for i in 0..=steps {
            let turn = std::f32::consts::TAU * share * i as f32 / steps as f32;
            let (x, y) = (cx + radius * turn.sin(), cy - radius * turn.cos());
            if i == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        stroke(self, path, width, rgb, alpha);
    }

    /// A prepared picture scaled to fit inside `area`, centred.
    pub fn picture(&mut self, picture: &Pixmap, area: Area, alpha: u8) {
        let (w, h) = (picture.width() as f32, picture.height() as f32);
        let scale = (area.w / w).min(area.h / h);
        let x = (area.x + (area.w - w * scale) / 2.0).round();
        let y = (area.y + (area.h - h * scale) / 2.0).round();
        let paint = PixmapPaint {
            opacity: f32::from(alpha) / 255.0,
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        let place = Transform::from_row(scale, 0.0, 0.0, scale, x, y);
        self.pixmap
            .draw_pixmap(0, 0, picture.as_ref(), &paint, place, None);
    }

    /// A colour emoji centred on `(cx, cy)`; drawn once per size, then reused.
    pub fn emoji(&mut self, text: &str, size: f32, cx: f32, cy: f32, alpha: u8) {
        let key = (text.to_owned(), size as u32);
        if !self.text.emoji.contains_key(&key) {
            let side = (size * 1.6) as u32;
            let Some(mut tile) = Pixmap::new(side, side) else {
                return;
            };
            let half = side as f32 / 2.0;
            let mut canvas = Canvas {
                pixmap: &mut tile,
                text: self.text,
            };
            canvas.centered(text, size, half, half, [255, 255, 255], 255);
            self.text.emoji.insert(key.clone(), tile);
        }
        let Some(tile) = self.text.emoji.get(&key) else {
            return;
        };
        let side = tile.width() as f32;
        let place = Area::new(cx - side / 2.0, cy - side / 2.0, side, side);
        let tile = tile.clone();
        self.picture(&tile, place, alpha);
    }

    pub fn headset(&mut self, frame: usize, area: Area, alpha: u8) {
        if self.text.headset.is_empty() {
            self.text.headset = headset_frames();
        }
        let count = self.text.headset.len().max(1);
        if let Some(picture) = self.text.headset.get(frame % count).cloned() {
            self.picture(&picture, area, alpha);
        }
    }
}
