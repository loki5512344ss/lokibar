//! Material Symbols interface icons and application icons.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use resvg::{tiny_skia::Pixmap, usvg};

macro_rules! icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Glyph {
            $($name),+
        }

        impl Glyph {
            fn svg(self) -> &'static [u8] {
                match self {
                    $(Self::$name => {
                        include_bytes!(concat!("../../assets/icons/", $file, ".svg"))
                    })+
                }
            }
        }
    };
}

icons! {
    Search => "search", Cpu => "memory", Memory => "ram",
    Volume => "volume_up", Muted => "volume_off", Wifi => "wifi",
    Offline => "wifi_off", Power => "power_settings_new", Lock => "lock",
    Logout => "logout", Reboot => "restart_alt", Mouse => "mouse",
    Left => "chevron_left", Right => "chevron_right", Play => "play_arrow",
    Pause => "pause", Previous => "skip_previous", Next => "skip_next",
    Music => "music_note", Check => "check", Up => "keyboard_arrow_up",
    Down => "keyboard_arrow_down", Coffee => "coffee", Wallpaper => "wallpaper",
    Keyboard => "keyboard", Quiet => "notifications_off",
    Screenshot => "screenshot_region", Record => "videocam", Home => "home",
    Headphones => "headphones", Calendar => "calendar_month", Lan => "lan",
    Monitoring => "monitoring", Sunny => "sunny",
    PartlyCloudy => "partly_cloudy_day", Cloudy => "cloud", Rainy => "rainy",
    Snowy => "weather_snowy", Storm => "thunderstorm", Foggy => "foggy",
    Close => "close",
    Calculate => "calculate", Timer => "timer", Pin => "keep",
    Palette => "palette", Light => "light_mode", Speed => "speed",
    Image => "image", Upload => "upload", Sleep => "bedtime",
    Clock => "schedule", Brush => "brush", Block => "block",
    Layers => "layers", ArrowLeft => "arrow_back", ArrowRight => "arrow_forward",
    ArrowUp => "arrow_upward", ArrowDown => "arrow_downward",
    VolumeDown => "volume_down", TextFields => "text_fields",
    Settings => "settings", Folder => "folder", Fill => "format_color_fill",
    Eraser => "ink_eraser", Save => "save", Move => "open_with",
    Sync => "sync", Bell => "notifications_active",
}

/// Rasterised icons, kept for the life of the process.
#[derive(Default)]
pub struct Cache {
    glyphs: HashMap<(Glyph, u32), Option<Pixmap>>,
    apps: HashMap<String, Option<Pixmap>>,
}

impl Cache {
    /// Coverage mask of an interface icon; only its alpha is meaningful.
    pub fn glyph(&mut self, glyph: Glyph, size: u32) -> Option<&Pixmap> {
        self.glyphs
            .entry((glyph, size))
            .or_insert_with(|| render(glyph.svg(), size))
            .as_ref()
    }

    pub fn app(&mut self, name: &str, size: u32) -> Option<&Pixmap> {
        if !self.apps.contains_key(name) {
            let icon = find(name).and_then(|path| load(&path, size));
            self.apps.insert(name.to_owned(), icon);
        }
        self.apps.get(name)?.as_ref()
    }
}

fn render(svg: &[u8], size: u32) -> Option<Pixmap> {
    let tree =
        usvg::Tree::from_data(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut pixmap = Pixmap::new(size, size)?;
    let scale = size as f32 / tree.size().width().max(tree.size().height());
    let place = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, place, &mut pixmap.as_mut());
    Some(pixmap)
}

fn load(path: &Path, size: u32) -> Option<Pixmap> {
    if path.extension().is_some_and(|e| e == "svg") {
        return render(&std::fs::read(path).ok()?, size);
    }
    Pixmap::load_png(path).ok()
}

/// Icon file for a desktop entry: an absolute path or a themed name.
fn find(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"));
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let bases: Vec<PathBuf> = home
        .into_iter()
        .chain(system.split(':').map(PathBuf::from))
        .collect();
    let folders = [
        "icons/Papirus-Dark/48x48/apps",
        "icons/Papirus/48x48/apps",
        "icons/hicolor/scalable/apps",
        "icons/hicolor/256x256/apps",
        "icons/hicolor/128x128/apps",
        "icons/hicolor/64x64/apps",
        "icons/hicolor/48x48/apps",
        "icons/hicolor/32x32/apps",
        "icons/Papirus-Dark/48x48/devices",
        "icons/Papirus-Dark/48x48/categories",
        "pixmaps",
    ];
    folders.iter().find_map(|folder| {
        bases.iter().find_map(|base| {
            ["svg", "png"]
                .iter()
                .map(|ext| base.join(folder).join(format!("{name}.{ext}")))
                .find(|p| p.is_file())
        })
    })
}
