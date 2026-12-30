//! Screen image format against gha-projects/ak820-mac (`bloques_imagen`,
//! `pixeles_rgb565`), DarkTiengo/ak820ctl (`screen_blob`, `rgb565`) and
//! wsclx/ak820pro-modder (`encode_animation`, `rgb888_to_rgb565`).

use std::path::PathBuf;

use ak820::screen::{
    FRAME_BYTES, Frame, HEADER_LEN, MAX_FRAMES, decode_frame, delay_byte, encode, fit, load,
    rgb565, test_pattern,
};
use image::{Delay, DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};

fn solid(r: u8, g: u8, b: u8) -> RgbImage {
    RgbImage::from_pixel(128, 128, Rgb([r, g, b]))
}

#[test]
fn rgb565_vectors_from_all_three_projects() {
    assert_eq!(rgb565(0, 0, 0), 0x0000);
    assert_eq!(rgb565(0xFF, 0xFF, 0xFF), 0xFFFF);
    assert_eq!(rgb565(0xFF, 0, 0), 0xF800);
    assert_eq!(rgb565(0, 0xFF, 0), 0x07E0);
    assert_eq!(rgb565(0, 0, 0xFF), 0x001F);
    // gha: ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3).
    assert_eq!(rgb565(0x12, 0x34, 0x56), (0x02 << 11) | (0x0D << 5) | 0x0A);
}

#[test]
fn pixels_are_little_endian_row_major() {
    let mut image = solid(0, 0, 0);
    image.put_pixel(0, 0, Rgb([255, 0, 0]));
    image.put_pixel(1, 0, Rgb([0, 0, 255]));
    image.put_pixel(0, 1, Rgb([0, 255, 0]));
    let frame = Frame::from_rgb(&image, 0).unwrap();
    let px = frame.pixels();
    assert_eq!(px.len(), FRAME_BYTES);
    // dark: rgb565([255,0,0]) == [00, F8], rgb565([0,0,255]) == [1F, 00].
    assert_eq!(px[..4], [0x00, 0xF8, 0x1F, 0x00]);
    assert_eq!(px[256..258], [0xE0, 0x07], "row 1 starts at byte 128 * 2");
    assert!(Frame::from_rgb(&RgbImage::new(127, 128), 0).is_err());
    assert!(Frame::from_rgb565(vec![0; 10], 0).is_err());
}

#[test]
fn still_image_matches_gha_layout() {
    // gha bloques_imagen([(pixels, 0)]): header [1, 1, FF...], 9 blocks, FF padding.
    let payload = encode(&[Frame::from_rgb(&solid(255, 0, 0), 0).unwrap()]).unwrap();
    assert_eq!(payload.len(), 9 * 4096);
    assert_eq!(payload[..2], [1, 1]);
    assert!(payload[2..HEADER_LEN].iter().all(|&b| b == 0xFF));
    let pixels = &payload[HEADER_LEN..HEADER_LEN + FRAME_BYTES];
    assert!(pixels.chunks(2).all(|p| p == [0x00, 0xF8]));
    assert!(
        payload[HEADER_LEN + FRAME_BYTES..]
            .iter()
            .all(|&b| b == 0xFF)
    );
    assert_eq!(payload.len() - HEADER_LEN - FRAME_BYTES, 3840);
}

#[test]
fn animation_header_matches_dark_and_wsclx() {
    let f = |ms| Frame::from_rgb(&solid(0, 0, 0), ms).unwrap();
    // dark screen_blob: two 100 ms frames -> 69632 bytes, [2, 0x32, 0x32, FF].
    let payload = encode(&[f(100), f(100)]).unwrap();
    assert_eq!(payload.len(), 69632);
    assert_eq!(payload[..4], [2, 0x32, 0x32, 0xFF]);
    // wsclx: 100 and 200 ms -> [2, 50, 100, FF], 17 blocks.
    let payload = encode(&[f(100), f(200)]).unwrap();
    assert_eq!(payload[..4], [2, 50, 100, 0xFF]);
    assert_eq!(payload.len(), 17 * 4096);
    assert_eq!(delay_byte(0), 1);
    assert_eq!(delay_byte(1), 1);
    assert_eq!(delay_byte(500), 250);
    assert_eq!(delay_byte(u16::MAX), 255);
}

#[test]
fn frame_limit() {
    let frame = Frame::from_rgb(&solid(1, 2, 3), 30).unwrap();
    let payload = encode(&vec![frame.clone(); MAX_FRAMES]).unwrap();
    assert_eq!(payload.len(), 1121 * 4096);
    assert_eq!(payload[0], 140);
    assert_eq!(payload[140], 15);
    assert_eq!(payload[141], 0xFF);
    assert!(encode(&vec![frame; MAX_FRAMES + 1]).is_err());
    assert!(encode(&[]).is_err());
}

#[test]
fn decode_round_trip() {
    let pattern = test_pattern();
    let payload = encode(&[Frame::from_rgb(&pattern, 0).unwrap()]).unwrap();
    let back = decode_frame(&payload, 0).unwrap();
    // Pure colours survive RGB565 exactly.
    assert_eq!(back, pattern);
    assert!(decode_frame(&payload, 1).is_none());
}

#[test]
fn test_pattern_layout() {
    let p = test_pattern();
    assert_eq!(p.dimensions(), (128, 128));
    assert_eq!(p.get_pixel(0, 0).0, [0, 0, 0], "border");
    assert_eq!(p.get_pixel(127, 127).0, [0, 0, 0], "border");
    assert_eq!(p.get_pixel(10, 10).0, [255, 0, 0], "top-left red");
    assert_eq!(p.get_pixel(117, 10).0, [0, 255, 0], "top-right green");
    assert_eq!(p.get_pixel(10, 117).0, [0, 0, 255], "bottom-left blue");
    assert_eq!(
        p.get_pixel(117, 117).0,
        [255, 255, 255],
        "bottom-right white"
    );
    assert_eq!(p.get_pixel(64, 18).0, [0, 0, 0], "arrow tip at the top");
    assert_eq!(p.get_pixel(64, 110).0, [0, 0, 0], "shaft at the bottom");
    assert_ne!(p.get_pixel(40, 18).0, [0, 0, 0], "narrow head near the top");
    assert_eq!(p.get_pixel(40, 54).0, [0, 0, 0], "wide head lower down");
}

#[test]
fn fit_crops_centre_and_flattens_alpha() {
    // 256x128: left half red, right half blue, with a green centre strip.
    let wide = RgbImage::from_fn(256, 128, |x, _| match x {
        0..64 => Rgb([255, 0, 0]),
        192.. => Rgb([0, 0, 255]),
        _ => Rgb([0, 255, 0]),
    });
    let out = fit(&DynamicImage::ImageRgb8(wide));
    assert_eq!(out.dimensions(), (128, 128));
    assert!(
        out.pixels().all(|p| p.0 == [0, 255, 0]),
        "only the centre remains"
    );
    let clear = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 0]));
    let out = fit(&DynamicImage::ImageRgba8(clear));
    assert!(
        out.pixels().all(|p| p.0 == [0, 0, 0]),
        "transparent becomes black"
    );
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn temp(name: &str) -> TempFile {
    TempFile(std::env::temp_dir().join(format!("ak820-test-{}-{name}", std::process::id())))
}

#[test]
fn loads_gif_with_delays() {
    let file = temp("anim.gif");
    {
        let out = std::fs::File::create(&file.0).unwrap();
        let mut encoder = image::codecs::gif::GifEncoder::new(out);
        let frames = [(255, 100), (0, 20), (128, 0)].map(|(r, ms)| {
            let buffer = RgbaImage::from_pixel(64, 64, Rgba([r, 0, 0, 255]));
            image::Frame::from_parts(buffer, 0, 0, Delay::from_numer_denom_ms(ms, 1))
        });
        encoder.encode_frames(frames).unwrap();
    }
    let loaded = load(&file.0).unwrap();
    assert_eq!(loaded.dropped, 0);
    let delays: Vec<u16> = loaded.frames.iter().map(Frame::delay_ms).collect();
    // 20 ms is raised to the official minimum of 30; 0 means the default 100.
    assert_eq!(delays, [100, 30, 100]);
    assert_eq!(loaded.frames[0].pixels()[..2], [0x00, 0xF8]);
    let payload = encode(&loaded.frames).unwrap();
    assert_eq!(payload[..5], [3, 50, 15, 50, 0xFF]);
}

#[test]
fn loads_png_as_still() {
    let file = temp("still.png");
    solid(0, 0, 255).save(&file.0).unwrap();
    let loaded = load(&file.0).unwrap();
    assert_eq!(loaded.frames.len(), 1);
    assert_eq!(loaded.frames[0].delay_ms(), 0);
    assert_eq!(loaded.frames[0].pixels()[..2], [0x1F, 0x00]);
    assert!(load(&std::env::temp_dir().join("ak820-no-such-file.png")).is_err());
}
