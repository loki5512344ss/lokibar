//! Clipboard history kept by cliphist.

use std::io::Write;
use std::process::{Command, Stdio};

use tiny_skia::{Pixmap, PixmapPaint, Transform};

const LIMIT: usize = 100;
const THUMBS: usize = 16;
pub const THUMB: (u32, u32) = (96, 54);

pub struct Clip {
    /// Line of `cliphist list`, which cliphist takes back as the key.
    pub line: String,
    pub text: String,
    pub image: bool,
    pub thumb: Option<Pixmap>,
}

/// Splits a `cliphist list` line into what is shown and whether it is an image.
pub fn parse_line(line: &str) -> Option<(String, bool)> {
    let (_, preview) = line.split_once('\t')?;
    let image = preview.starts_with("[[ binary data");
    let text = if image {
        let inner = preview.trim_start_matches("[[ binary data").trim();
        format!("Картинка {}", inner.trim_end_matches("]]").trim())
    } else {
        preview.to_owned()
    };
    Some((text, image))
}

pub fn load() -> Vec<Clip> {
    let list = super::output("cliphist", &["list"]).unwrap_or_default();
    let mut thumbs = 0;
    list.lines()
        .filter_map(|line| {
            let (text, image) = parse_line(line)?;
            // Browsers put an HTML wrapper next to every copied picture.
            if text.starts_with("<meta http-equiv") {
                return None;
            }
            let thumb = (image && thumbs < THUMBS)
                .then(|| thumbnail(line))
                .flatten();
            thumbs += usize::from(image);
            Some(Clip {
                line: line.to_owned(),
                text,
                image,
                thumb,
            })
        })
        .take(LIMIT)
        .collect()
}

/// Feeds `line` to a cliphist subcommand and returns what it prints.
fn pipe(command: &str, line: &str) -> Option<Vec<u8>> {
    let mut child = Command::new("cliphist")
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(line.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn thumbnail(line: &str) -> Option<Pixmap> {
    let full = Pixmap::decode_png(&pipe("decode", line)?).ok()?;
    Some(shrink(&full, THUMB.0, THUMB.1))
}

/// Scales `source` to fill `width`×`height`, cropping the overflow.
pub fn shrink(source: &Pixmap, width: u32, height: u32) -> Pixmap {
    let Some(mut small) = Pixmap::new(width, height) else {
        return source.clone();
    };
    let (w, h) = (source.width() as f32, source.height() as f32);
    let scale = (width as f32 / w).max(height as f32 / h);
    let (x, y) = (
        (width as f32 - w * scale) / 2.0,
        (height as f32 - h * scale) / 2.0,
    );
    let paint = PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    let place = Transform::from_row(scale, 0.0, 0.0, scale, x, y);
    small.draw_pixmap(0, 0, source.as_ref(), &paint, place, None);
    small
}

pub fn paste(line: &str) {
    let Some(content) = pipe("decode", line) else {
        return;
    };
    let copy = Command::new("wl-copy").stdin(Stdio::piped()).spawn();
    if let Ok(mut child) = copy {
        if let Some(mut input) = child.stdin.take()
            && let Err(e) = input.write_all(&content)
        {
            eprintln!("lokibar: wl-copy: {e}");
        }
        std::thread::spawn(move || child.wait());
    }
}

pub fn delete(line: &str) {
    pipe("delete", line);
}

/// Full text of a history entry.
pub fn content(line: &str) -> Option<String> {
    String::from_utf8(pipe("decode", line)?).ok()
}

pub fn copy(text: &str) {
    crate::sys::spawn("wl-copy", &["--", text]);
}
