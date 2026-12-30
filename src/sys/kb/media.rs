//! Pictures for the 128x128 screen: the list, thumbnails and an exact preview.

use std::path::{Path, PathBuf};

use ak820::screen::{self, Frame};
use tiny_skia::{ColorU8, Pixmap};

use crate::sys::data::{clips::shrink, walls};

/// Thumbnail side in pixels.
pub const THUMB: u32 = 72;
const STILLS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

pub struct Picture {
    pub path: PathBuf,
    pub thumb: Option<Pixmap>,
    /// From `~/Pictures/Keyboard`, not a wallpaper.
    pub own: bool,
}

/// What the keyboard will show, frame by frame.
pub struct Preview {
    pub path: PathBuf,
    pub frames: Vec<Frame>,
    /// Each frame decoded back from the wire format.
    pub pictures: Vec<Pixmap>,
}

impl Preview {
    /// Frame on screen `ms` milliseconds after the start, looping.
    pub fn frame_at(&self, ms: u128) -> usize {
        let delays: Vec<u128> = self
            .frames
            .iter()
            .map(|f| u128::from(f.delay_ms().max(screen::MIN_DELAY_MS)))
            .collect();
        let total: u128 = delays.iter().sum();
        if total == 0 || delays.len() < 2 {
            return 0;
        }
        let mut left = ms % total;
        for (i, delay) in delays.iter().enumerate() {
            if left < *delay {
                return i;
            }
            left -= delay;
        }
        0
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// RGBA pixmap of the pixels a frame puts on the screen.
fn picture(payload: &[u8], index: usize) -> Option<Pixmap> {
    let image = screen::decode_frame(payload, index)?;
    let mut pixmap = Pixmap::new(image.width(), image.height())?;
    for (out, rgb) in pixmap
        .pixels_mut()
        .iter_mut()
        .zip(image.as_raw().as_chunks::<3>().0)
    {
        *out = ColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255).premultiply();
    }
    Some(pixmap)
}

/// Decodes a file into the frames that would be uploaded and their exact look.
pub fn preview(path: &Path) -> ak820::Result<Preview> {
    let loaded = screen::load(path)?;
    let payload = screen::encode(&loaded.frames)?;
    let pictures = (0..loaded.frames.len())
        .filter_map(|i| picture(&payload, i))
        .collect();
    Ok(Preview {
        path: path.to_owned(),
        frames: loaded.frames,
        pictures,
    })
}

/// `~/Pictures/Keyboard` first, then the still wallpapers.
pub fn list() -> Vec<Picture> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut own: Vec<PathBuf> = std::fs::read_dir(home.join("Pictures/Keyboard"))
        .map(|dir| dir.filter_map(|e| Some(e.ok()?.path())).collect())
        .unwrap_or_default();
    own.retain(|p| extension(p) == "gif" || STILLS.contains(&extension(p).as_str()));
    own.sort();
    let mut list: Vec<Picture> = own
        .into_iter()
        .map(|path| {
            let thumb = first_frame(&path).map(|p| shrink(&p, THUMB, THUMB));
            Picture {
                path,
                thumb,
                own: true,
            }
        })
        .collect();
    let walls = walls::load().into_iter().filter(|w| {
        let ext = extension(&w.path);
        ext == "gif" || STILLS.contains(&ext.as_str())
    });
    list.extend(walls.map(|wall| Picture {
        thumb: wall.thumb.as_ref().map(|t| shrink(t, THUMB, THUMB)),
        path: wall.path,
        own: false,
    }));
    list
}

/// The first frame as the keyboard would show it.
fn first_frame(path: &Path) -> Option<Pixmap> {
    let loaded = screen::load(path).ok()?;
    let payload = screen::encode(loaded.frames.get(..1)?).ok()?;
    picture(&payload, 0)
}
