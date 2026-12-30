//! A still picture that makes upload faults obvious.
//!
//! Red top-left, green top-right, blue bottom-left, white bottom-right, a 2-pixel
//! black border and a black arrow pointing up. Wrong byte order turns red and blue
//! into other colours, a shifted block breaks the border or moves the quadrant
//! edges, and a flipped or rotated screen points the arrow elsewhere.

use image::{Rgb, RgbImage};

use super::{HEIGHT, WIDTH};

const RED: Rgb<u8> = Rgb([255, 0, 0]);
const GREEN: Rgb<u8> = Rgb([0, 255, 0]);
const BLUE: Rgb<u8> = Rgb([0, 0, 255]);
const WHITE: Rgb<u8> = Rgb([255, 255, 255]);
const BLACK: Rgb<u8> = Rgb([0, 0, 0]);
const BORDER: u32 = 2;

/// Whether pixel (x, y) belongs to the up arrow: a triangle from y 16 to 56 and a
/// 16-pixel shaft down to y 112, centred on x 64.
fn in_arrow(x: u32, y: u32) -> bool {
    let dx = (f64::from(x) + 0.5 - 64.0).abs();
    let head = (16..56).contains(&y) && dx <= f64::from(y - 16 + 1) * 28.0 / 40.0;
    let shaft = (56..112).contains(&y) && (56..72).contains(&x);
    head || shaft
}

/// The 128x128 test picture.
pub fn test_pattern() -> RgbImage {
    RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let border = x < BORDER || y < BORDER || x >= WIDTH - BORDER || y >= HEIGHT - BORDER;
        if border || in_arrow(x, y) {
            return BLACK;
        }
        match (x < WIDTH / 2, y < HEIGHT / 2) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => WHITE,
        }
    })
}
