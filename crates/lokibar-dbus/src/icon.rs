//! Icons: ARGB pixmaps, notification image data and PNG files from icon themes.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use png::{ColorType, Transformations};
use zbus::Variant;

use crate::{Icon, bytes, int, items, plain};

/// Picks the largest image of an SNI `a(iiay)` pixmap list; pixels are ARGB32 in network order.
pub(crate) fn from_pixmaps(v: &Variant<'_>) -> Option<Icon> {
    let mut best: Option<(i64, i64, &Variant<'_>)> = None;
    for px in items(v) {
        let Variant::Structure(s) = plain(px) else {
            continue;
        };
        let [w, h, data] = s.fields() else { continue };
        let (Some(w), Some(h)) = (int(w), int(h)) else {
            continue;
        };
        if best.is_none_or(|(bw, bh, _)| w * h > bw * bh) {
            best = Some((w, h, data));
        }
    }
    let (w, h, data) = best?;
    let argb = bytes(data);
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    if argb.len() != (w as usize) * (h as usize) * 4 || w == 0 {
        return None;
    }
    let rgba = argb
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[a, r, g, b]| [r, g, b, a])
        .collect();
    Some(Icon {
        width: w,
        height: h,
        rgba,
    })
}

/// Decodes the `image-data` hint of a notification, `(iiibiiay)`.
pub(crate) fn from_image_data(v: &Variant<'_>) -> Option<Icon> {
    let Variant::Structure(s) = plain(v) else {
        return None;
    };
    let [w, h, stride, alpha, _bits, channels, data] = s.fields() else {
        return None;
    };
    let w = usize::try_from(int(w)?).ok()?;
    let h = usize::try_from(int(h)?).ok()?;
    let stride = usize::try_from(int(stride)?).ok()?;
    let channels = usize::try_from(int(channels)?).ok()?;
    let alpha = int(alpha)? != 0;
    if w == 0 || channels < if alpha { 4 } else { 3 } {
        return None;
    }
    let data = bytes(data);
    // The sizes come from another process: check them before allocating.
    let needed = h
        .checked_sub(1)?
        .checked_mul(stride)?
        .checked_add(w.checked_mul(channels)?)?;
    if w > 1024 || h > 1024 || data.len() < needed {
        return None;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        let line = data.get(row * stride..row * stride + w * channels)?;
        for p in line.chunks_exact(channels) {
            rgba.extend_from_slice(&[p[0], p[1], p[2], if alpha { p[3] } else { 255 }]);
        }
    }
    Some(Icon {
        width: u32::try_from(w).ok()?,
        height: u32::try_from(h).ok()?,
        rgba: rgba.into(),
    })
}

/// Resolves an icon name, absolute path or `file://` URL to a PNG and decodes it.
///
/// `extra` is searched first, both flat and as a theme root (SNI `IconThemePath`).
pub(crate) fn lookup(name: &str, extra: Option<&str>) -> Option<Icon> {
    let name = name.strip_prefix("file://").unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return load_png(Path::new(name));
    }
    find(name, extra).and_then(|path| load_png(&path))
}

const THEMES: [&str; 4] = ["hicolor", "Papirus", "Adwaita", "breeze"];
const SIZES: [&str; 9] = ["48", "64", "32", "96", "128", "24", "22", "256", "16"];
const KINDS: [&str; 5] = ["apps", "status", "devices", "panel", "places"];

fn find(name: &str, extra: Option<&str>) -> Option<PathBuf> {
    let file = format!("{name}.png");
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(dir) = extra.filter(|d| !d.is_empty()) {
        let flat = Path::new(dir).join(&file);
        if flat.is_file() {
            return Some(flat);
        }
        roots.push(dir.into());
    }
    roots.extend(data_dirs().into_iter().map(|d| d.join("icons")));
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(Path::new(&home).join(".icons"));
    }
    for root in &roots {
        for theme in THEMES {
            for size in SIZES {
                for kind in KINDS {
                    let path = root
                        .join(theme)
                        .join(format!("{size}x{size}"))
                        .join(kind)
                        .join(&file);
                    if path.is_file() {
                        return Some(path);
                    }
                }
            }
        }
    }
    data_dirs()
        .into_iter()
        .map(|d| d.join("pixmaps").join(&file))
        .find(|p| p.is_file())
}

/// `$XDG_DATA_HOME` followed by `$XDG_DATA_DIRS`, with the spec defaults.
fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) if !d.is_empty() => dirs.push(PathBuf::from(d)),
        _ => {
            if let Some(home) = std::env::var_os("HOME") {
                dirs.push(Path::new(&home).join(".local/share"));
            }
        }
    }
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(
        system
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    dirs
}

fn load_png(path: &Path) -> Option<Icon> {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).ok()?));
    decoder.set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = buf.get(..info.buffer_size())?;
    let rgba: Vec<u8> = match info.color_type {
        ColorType::Rgba => data.to_vec(),
        ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[v, a]| [v, v, v, a])
            .collect(),
        ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        ColorType::Indexed => return None,
    };
    Some(Icon {
        width: info.width,
        height: info.height,
        rgba: rgba.into(),
    })
}
