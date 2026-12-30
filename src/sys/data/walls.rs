//! Wallpapers and their ready-made thumbnails.

use std::path::PathBuf;

use tiny_skia::Pixmap;

pub const THUMB: (u32, u32) = (170, 96);

pub struct Wall {
    pub path: PathBuf,
    pub name: String,
    pub thumb: Option<Pixmap>,
    pub current: bool,
}

pub fn load() -> Vec<Wall> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let current =
        std::fs::read_to_string(home.join(".cache/wallpaper-current")).unwrap_or_default();
    let thumbs = home.join(".cache/wallpaper-thumbs");
    let Ok(dir) = std::fs::read_dir(home.join("Pictures/Wallpapers")) else {
        return Vec::new();
    };
    let mut list: Vec<Wall> = dir
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if !["png", "jpg", "jpeg", "webp", "mp4", "webm"].contains(&ext.as_str()) {
                return None;
            }
            let file = path.file_name()?.to_str()?;
            let thumb = Pixmap::load_png(thumbs.join(format!("{file}.png")))
                .ok()
                .map(|p| super::clips::shrink(&p, THUMB.0, THUMB.1));
            Some(Wall {
                name: path.file_stem()?.to_str()?.replace(['-', '_'], " "),
                current: current.trim() == path.to_string_lossy(),
                thumb,
                path,
            })
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// `wallpaper` is a fish function; the path goes in as an argument, not as code.
pub fn apply(wall: &Wall) {
    let path = wall.path.to_string_lossy();
    crate::sys::spawn("fish", &["-c", "wallpaper $argv[1]", &path]);
}
