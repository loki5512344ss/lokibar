use std::collections::HashMap;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Transform};

use super::icons::{Cache, Glyph};
use super::theme::Rgb;

/// Font state shared by all monitors.
pub struct Text {
    fonts: FontSystem,
    cache: SwashCache,
    icons: Cache,
    widths: HashMap<(String, u32), f32>,
    pub(super) headset: Vec<Pixmap>,
    pub(super) emoji: HashMap<(String, u32), Pixmap>,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            fonts: FontSystem::new(),
            cache: SwashCache::new(),
            icons: Cache::default(),
            widths: HashMap::new(),
            headset: Vec::new(),
            emoji: HashMap::new(),
        }
    }
}

impl Text {
    fn layout(&mut self, text: &str, size: f32) -> Buffer {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.3));
        let attrs = Attrs::new()
            .family(Family::Name(if pictographs(text) {
                "Noto Color Emoji"
            } else {
                "FiraCode Nerd Font Mono"
            }))
            .weight(Weight::MEDIUM);
        buffer.set_size(None, None);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    pub fn width(&mut self, text: &str, size: f32) -> f32 {
        let key = (text.to_owned(), size.to_bits());
        if let Some(&width) = self.widths.get(&key) {
            return width;
        }
        let buffer = self.layout(text, size);
        let width = buffer.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
        // Clocks and titles keep changing: do not grow for ever.
        if self.widths.len() > 2000 {
            self.widths.clear();
        }
        self.widths.insert(key, width);
        width
    }

    /// Cuts the text with an ellipsis so it is at most `max` pixels wide.
    pub fn fit(&mut self, text: &str, size: f32, max: f32) -> String {
        if self.width(text, size) <= max {
            return text.to_owned();
        }
        let mut cut: Vec<char> = text.chars().take(200).collect();
        while cut.pop().is_some() {
            let candidate = format!("{}…", cut.iter().collect::<String>());
            if self.width(&candidate, size) <= max {
                return candidate;
            }
        }
        String::new()
    }
}

/// Cap height of the font as a share of its size.
const CAP: f32 = 0.69;

/// A frame being drawn.
pub struct Canvas<'a> {
    pub pixmap: &'a mut Pixmap,
    pub text: &'a mut Text,
}

impl Canvas<'_> {
    /// Draws one line with its left edge at `x`, centred on `cy`.
    pub fn text(&mut self, text: &str, size: f32, x: f32, cy: f32, rgb: Rgb, alpha: u8) {
        if alpha == 0 {
            return;
        }
        let mut buffer = self.text.layout(text, size);
        // Put the middle of capitals and digits on `cy`, so text lines up with icons.
        let baseline = buffer.layout_runs().next().map_or(size, |r| r.line_y);
        let top = ((cy + size * CAP / 2.0).round() - baseline.round()) as i32;
        let left = x.round() as i32;
        let (width, height) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let pixels = self.pixmap.pixels_mut();
        let color = Color::rgb(rgb[0], rgb[1], rgb[2]);
        let Text { fonts, cache, .. } = &mut *self.text;
        buffer.draw(fonts, cache, color, |gx, gy, w, h, c| {
            let a = (u16::from(c.a()) * u16::from(alpha) / 255) as u8;
            for py in top + gy..top + gy + h as i32 {
                for px in left + gx..left + gx + w as i32 {
                    if px < 0 || py < 0 || px >= width || py >= height {
                        continue;
                    }
                    let pixel = &mut pixels[(py * width + px) as usize];
                    *pixel = over(*pixel, [c.r(), c.g(), c.b()], a);
                }
            }
        });
    }

    pub fn centered(&mut self, text: &str, size: f32, cx: f32, cy: f32, rgb: Rgb, alpha: u8) {
        let width = self.text.width(text, size);
        self.text(text, size, cx - width / 2.0, cy, rgb, alpha);
    }

    /// Filled rounded rectangle.
    pub fn rect(&mut self, area: Area, radius: f32, rgb: Rgb, alpha: u8) {
        let Some(rect) = Rect::from_xywh(area.x, area.y, area.w, area.h) else {
            return;
        };
        if alpha == 0 {
            return;
        }
        let r = radius.min(area.h / 2.0).min(area.w / 2.0);
        // Cubic approximation of a quarter circle.
        let k = r * (1.0 - 0.552_284_8);
        let (l, t, rt, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
        let mut path = PathBuilder::new();
        path.move_to(l + r, t);
        path.line_to(rt - r, t);
        path.cubic_to(rt - k, t, rt, t + k, rt, t + r);
        path.line_to(rt, b - r);
        path.cubic_to(rt, b - k, rt - k, b, rt - r, b);
        path.line_to(l + r, b);
        path.cubic_to(l + k, b, l, b - k, l, b - r);
        path.line_to(l, t + r);
        path.cubic_to(l, t + k, l + k, t, l + r, t);
        path.close();
        if let Some(path) = path.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], alpha);
            paint.anti_alias = true;
            let id = Transform::identity();
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, id, None);
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

fn over(dst: PremultipliedColorU8, src: Rgb, alpha: u8) -> PremultipliedColorU8 {
    let a = u32::from(alpha);
    let mix = |s: u8, d: u8| ((u32::from(s) * a + u32::from(d) * (255 - a)) / 255) as u8;
    let out_a = (a + u32::from(dst.alpha()) * (255 - a) / 255) as u8;
    PremultipliedColorU8::from_rgba(
        mix(src[0], dst.red()).min(out_a),
        mix(src[1], dst.green()).min(out_a),
        mix(src[2], dst.blue()).min(out_a),
        out_a,
    )
    .unwrap_or(dst)
}

impl Canvas<'_> {
    /// Draws straight-alpha RGBA pixels scaled into `area`.
    pub fn image(&mut self, rgba: &[u8], width: u32, height: u32, area: Area, alpha: u8) {
        let Some(mut source) = Pixmap::new(width, height) else {
            return;
        };
        if alpha == 0 || rgba.len() != source.data().len() {
            return;
        }
        for (out, px) in source.pixels_mut().iter_mut().zip(rgba.as_chunks::<4>().0) {
            *out = tiny_skia::ColorU8::from_rgba(px[0], px[1], px[2], px[3]).premultiply();
        }
        let paint = tiny_skia::PixmapPaint {
            opacity: f32::from(alpha) / 255.0,
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        };
        let (sx, sy) = (area.w / width as f32, area.h / height as f32);
        let place = Transform::from_row(sx, 0.0, 0.0, sy, area.x, area.y);
        self.pixmap
            .draw_pixmap(0, 0, source.as_ref(), &paint, place, None);
    }
}

impl Canvas<'_> {
    /// Draws an interface icon of `size` pixels centred on `(cx, cy)`.
    pub fn icon(&mut self, glyph: Glyph, size: f32, cx: f32, cy: f32, rgb: Rgb, alpha: u8) {
        let Some(mask) = self.text.icons.glyph(glyph, size as u32) else {
            return;
        };
        let mut tinted = mask.clone();
        for px in tinted.pixels_mut() {
            let a = u16::from(px.alpha()) * u16::from(alpha) / 255;
            let part = |c: u8| (u16::from(c) * a / 255) as u8;
            let color =
                PremultipliedColorU8::from_rgba(part(rgb[0]), part(rgb[1]), part(rgb[2]), a as u8);
            *px = color.unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
        let (x, y) = ((cx - size / 2.0).round(), (cy - size / 2.0).round());
        let paint = tiny_skia::PixmapPaint::default();
        let still = Transform::identity();
        self.pixmap
            .draw_pixmap(x as i32, y as i32, tinted.as_ref(), &paint, still, None);
    }

    /// Draws the themed icon of an application; false if it has none.
    pub fn app_icon(&mut self, name: &str, area: Area, alpha: u8) -> bool {
        let Some(icon) = self.text.icons.app(name, area.w as u32) else {
            return false;
        };
        let scale = area.w / icon.width().max(icon.height()) as f32;
        let paint = tiny_skia::PixmapPaint {
            opacity: f32::from(alpha) / 255.0,
            quality: tiny_skia::FilterQuality::Bicubic,
            ..Default::default()
        };
        let place = Transform::from_row(scale, 0.0, 0.0, scale, area.x, area.y);
        self.pixmap
            .draw_pixmap(0, 0, icon.as_ref(), &paint, place, None);
        true
    }
}

/// Text made of emoji only: symbols such as ☺ must not come from the UI font.
fn pictographs(text: &str) -> bool {
    text.ends_with('\u{fe0f}')
}
