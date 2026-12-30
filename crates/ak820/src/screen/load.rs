//! Decoding PNG, JPEG, WebP and GIF files into screen frames.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, ImageFormat, ImageReader, RgbImage, RgbaImage};

use super::{DEFAULT_DELAY_MS, Frame, HEIGHT, MAX_DELAY_MS, MAX_FRAMES, MIN_DELAY_MS, WIDTH};
use crate::error::{Error, Result};

/// Frames decoded from a file.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// At most [`MAX_FRAMES`] frames.
    pub frames: Vec<Frame>,
    /// Frames of the file left out because of the limit.
    pub dropped: usize,
}

/// Composites onto black, then centre-crops and scales to 128x128.
pub fn fit(image: &DynamicImage) -> RgbImage {
    let filled = image.resize_to_fill(WIDTH, HEIGHT, FilterType::CatmullRom);
    over_black(&filled.to_rgba8())
}

fn over_black(rgba: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let scale = |c: u8| u8::try_from(u16::from(c) * u16::from(a) / 255).unwrap_or(u8::MAX);
        image::Rgb([scale(r), scale(g), scale(b)])
    })
}

/// A file delay in ms, clamped to what the official driver allows (0 = default).
fn clamp_delay(ms: u32) -> u16 {
    if ms == 0 {
        return DEFAULT_DELAY_MS;
    }
    u16::try_from(ms.clamp(u32::from(MIN_DELAY_MS), u32::from(MAX_DELAY_MS)))
        .unwrap_or(MAX_DELAY_MS)
}

fn open(path: &Path) -> Result<BufReader<File>> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|e| Error::io(format!("open {}", path.display()), e))
}

fn animation<'a>(frames: image::Frames<'a>) -> Result<Loaded> {
    let mut out = Vec::new();
    let mut dropped = 0;
    for frame in frames {
        let frame = frame?;
        if out.len() == MAX_FRAMES {
            dropped += 1;
            continue;
        }
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = num.checked_div(den).unwrap_or(0);
        let image = DynamicImage::ImageRgba8(frame.into_buffer());
        out.push(Frame::from_rgb(&fit(&image), clamp_delay(ms))?);
    }
    if out.is_empty() {
        return Err(Error::invalid("the animation has no frames"));
    }
    if let [only] = out.as_mut_slice() {
        // A lone frame is a still picture: delay 0, encoded as the minimum byte 1.
        only.delay_ms = 0;
    }
    Ok(Loaded {
        frames: out,
        dropped,
    })
}

fn still(image: &DynamicImage) -> Result<Loaded> {
    Ok(Loaded {
        frames: vec![Frame::from_rgb(&fit(image), 0)?],
        dropped: 0,
    })
}

/// Decodes a PNG, JPEG, WebP (still or animated) or GIF file into frames.
pub fn load(path: &Path) -> Result<Loaded> {
    let reader = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| Error::io(format!("open {}", path.display()), e))?;
    match reader.format() {
        Some(ImageFormat::Gif) => animation(GifDecoder::new(open(path)?)?.into_frames()),
        Some(ImageFormat::WebP) => {
            let decoder = WebPDecoder::new(open(path)?)?;
            if decoder.has_animation() {
                animation(decoder.into_frames())
            } else {
                still(&DynamicImage::from_decoder(decoder)?)
            }
        }
        Some(_) => still(&reader.decode()?),
        None => Err(Error::invalid(format!(
            "{}: unknown image format",
            path.display()
        ))),
    }
}
