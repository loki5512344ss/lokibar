//! The Ajazz AK820 Pro: what lokibar keeps about it and how it talks to it.

pub mod board;
pub mod hid;
pub mod media;
pub mod saved;
pub mod worker;

pub use board::{Board, NIGHT_STEP, Note};
pub use saved::{Bind, Saved};
pub use worker::{Event, Fault, Job, Part, Worker};

/// What the background loaders bring for the panel.
pub enum Loaded {
    Pictures(Vec<media::Picture>),
    /// Preview of the picture at this position, or why it failed.
    Preview(usize, Result<media::Preview, Fault>),
    Device(Event),
}

/// Colours offered after the wallpaper accent.
pub const SWATCHES: [[u8; 3]; 10] = [
    [60, 0, 112],
    [0xFF, 0xFF, 0xFF],
    [0xFF, 0x3B, 0x30],
    [0xFF, 0x95, 0x00],
    [0xFF, 0xD6, 0x0A],
    [0x34, 0xC7, 0x59],
    [0x32, 0xD4, 0xE6],
    [0x2F, 0x6B, 0xFF],
    [0x8E, 0x5C, 0xFF],
    [0xFF, 0x4F, 0xA3],
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Light,
    Keys,
    Screen,
    Setup,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Light, Self::Keys, Self::Screen, Self::Setup];
}

/// What a click on a key does on the lighting page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Brush,
    Eraser,
}

/// Colour of the sending program, white for the unknown ones.
pub fn app_color(app: &str) -> [u8; 3] {
    let app = app.to_lowercase();
    let known: [(&str, [u8; 3]); 5] = [
        ("discord", [88, 101, 242]),
        ("vesktop", [88, 101, 242]),
        ("spotify", [30, 215, 96]),
        ("telegram", [40, 170, 235]),
        ("steam", [0, 140, 255]),
    ];
    known
        .iter()
        .find(|(name, _)| app.contains(name))
        .map_or([255, 255, 255], |(_, color)| *color)
}
