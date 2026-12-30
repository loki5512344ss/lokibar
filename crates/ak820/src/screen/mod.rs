//! The 128x128 screen: image format and upload.
//!
//! Payload = 256-byte header + frames + `FF` padding to whole 4096-byte blocks.
//! Header: `[0]` frame count, `[1+i]` delay of frame i in 2 ms units (at least 1),
//! the rest `FF`. A frame is 128x128 pixels, row-major from the top-left corner,
//! RGB565 (`RRRRRGGG GGGBBBBB`) stored little-endian: low byte first.

mod load;
mod pattern;
mod upload;

pub use load::{Loaded, fit, load};
pub use pattern::test_pattern;
pub use upload::ScreenReport;

use image::RgbImage;

use crate::error::{Error, Result};
use crate::transport::SCREEN_BLOCK_LEN;

/// Screen width in pixels.
pub const WIDTH: u32 = 128;
/// Screen height in pixels.
pub const HEIGHT: u32 = 128;
/// Bytes of one RGB565 frame.
pub const FRAME_BYTES: usize = (WIDTH * HEIGHT * 2) as usize;
/// Header length (`gif_headlength` in the official layout file).
pub const HEADER_LEN: usize = 256;
/// Most frames the keyboard takes (`gif_maxframes`).
pub const MAX_FRAMES: usize = 140;
/// Shortest frame delay the official driver allows, in ms.
pub const MIN_DELAY_MS: u16 = 30;
/// Longest frame delay the official driver allows, in ms.
pub const MAX_DELAY_MS: u16 = 500;
/// Delay for frames that state none, in ms.
pub const DEFAULT_DELAY_MS: u16 = 100;
/// Image slot in `04 72` byte 2 (official: list position + 1; one GIF slot).
pub const SLOT: u8 = 1;

/// One RGB888 pixel as RGB565, by truncation.
pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3)
}

/// One screen frame in wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pixels: Vec<u8>,
    delay_ms: u16,
}

impl Frame {
    /// From a 128x128 RGB image.
    pub fn from_rgb(image: &RgbImage, delay_ms: u16) -> Result<Self> {
        if image.dimensions() != (WIDTH, HEIGHT) {
            return Err(Error::invalid(format!(
                "frame is {}x{}, the screen is 128x128",
                image.width(),
                image.height()
            )));
        }
        let pixels = image
            .pixels()
            .flat_map(|p| rgb565(p[0], p[1], p[2]).to_le_bytes())
            .collect();
        Ok(Self { pixels, delay_ms })
    }

    /// From 32768 bytes of RGB565 little-endian pixels.
    pub fn from_rgb565(pixels: Vec<u8>, delay_ms: u16) -> Result<Self> {
        if pixels.len() != FRAME_BYTES {
            return Err(Error::invalid(format!(
                "frame has {} bytes, expected {FRAME_BYTES}",
                pixels.len()
            )));
        }
        Ok(Self { pixels, delay_ms })
    }

    /// Wire pixels.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Delay in ms.
    pub fn delay_ms(&self) -> u16 {
        self.delay_ms
    }
}

/// The header byte for a delay: 2 ms units, at least 1, at most 255.
pub fn delay_byte(delay_ms: u16) -> u8 {
    u8::try_from((delay_ms / 2).clamp(1, 255)).unwrap_or(u8::MAX)
}

/// Header, frames and `FF` padding to whole 4096-byte blocks.
pub fn encode(frames: &[Frame]) -> Result<Vec<u8>> {
    if frames.is_empty() || frames.len() > MAX_FRAMES {
        return Err(Error::invalid(format!(
            "the screen takes 1..={MAX_FRAMES} frames, got {}",
            frames.len()
        )));
    }
    let mut payload = vec![0xFF; HEADER_LEN];
    payload[0] = u8::try_from(frames.len()).unwrap_or(u8::MAX);
    for (slot, frame) in payload[1..].iter_mut().zip(frames) {
        *slot = delay_byte(frame.delay_ms);
    }
    for frame in frames {
        payload.extend_from_slice(&frame.pixels);
    }
    payload.resize(
        payload.len().div_ceil(SCREEN_BLOCK_LEN) * SCREEN_BLOCK_LEN,
        0xFF,
    );
    Ok(payload)
}

/// Decodes frame `index` of a payload back to RGB (5/6-bit channels widened), to
/// preview exactly what the keyboard receives.
pub fn decode_frame(payload: &[u8], index: usize) -> Option<RgbImage> {
    let start = HEADER_LEN + index * FRAME_BYTES;
    let bytes = payload.get(start..start + FRAME_BYTES)?;
    let mut image = RgbImage::new(WIDTH, HEIGHT);
    for (pixel, pair) in image.pixels_mut().zip(bytes.as_chunks::<2>().0) {
        let v = u16::from_le_bytes(*pair);
        let widen = |x: u16, bits: u32| {
            let max = (1u16 << bits) - 1;
            u8::try_from(u32::from(x) * 255 / u32::from(max)).unwrap_or(u8::MAX)
        };
        pixel.0 = [
            widen(v >> 11, 5),
            widen((v >> 5) & 0x3F, 6),
            widen(v & 0x1F, 5),
        ];
    }
    Some(image)
}
