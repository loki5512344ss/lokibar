//! What the keyboard holds. It can't be read back, so lokibar keeps its own copy.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ak820::{
    Direction, Effect, FnMode, KeyAction, Keymap, Layer, Lighting, Macro, MacroMode, Mods,
    MouseButtons, Rgb, SleepTimer, SystemSettings,
};
use serde::{Deserialize, Serialize};

use crate::sys::tools::state_file;

const FILE: &str = "ak820.json";

/// Built-in effect settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    /// Wire code of the effect.
    pub effect: u8,
    pub color: [u8; 3],
    pub rainbow: bool,
    /// 0..=5.
    pub brightness: u8,
    /// 0..=5.
    pub speed: u8,
    /// 0 left, 1 down, 2 up, 3 right.
    pub direction: u8,
}

impl Default for Light {
    fn default() -> Self {
        Self::from(Lighting::default())
    }
}

impl From<Lighting> for Light {
    fn from(l: Lighting) -> Self {
        Self {
            effect: l.effect.code(),
            color: [l.color.r, l.color.g, l.color.b],
            rainbow: l.rainbow,
            brightness: l.brightness,
            speed: l.speed,
            direction: l.direction as u8,
        }
    }
}

impl Light {
    pub fn effect(&self) -> Effect {
        Effect::from_code(self.effect).unwrap_or(Effect::Rolling)
    }

    /// The setting with `color` in place of the stored colour.
    pub fn lighting(&self, color: [u8; 3]) -> Lighting {
        let direction = match self.direction {
            1 => Direction::Down,
            2 => Direction::Up,
            3 => Direction::Right,
            _ => Direction::Left,
        };
        let caps = self.effect().caps();
        Lighting {
            effect: self.effect(),
            color: Rgb::new(color[0], color[1], color[2]),
            rainbow: self.rainbow && caps.rainbow,
            brightness: self.brightness.min(5),
            speed: self.speed.min(5),
            direction,
        }
    }

    /// Whether the effect shows a single colour of our choice.
    pub fn uses_color(&self) -> bool {
        let caps = self.effect().caps();
        caps.color && !(self.rainbow && caps.rainbow)
    }
}

/// What one key does, as lokibar stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bind {
    /// A key with modifier bits; usage 0 means modifiers only.
    Key {
        mods: u8,
        usage: u8,
    },
    /// A consumer-page usage.
    Media(u16),
    /// Mouse button bits.
    Mouse(u8),
    WheelUp,
    WheelDown,
    Disabled,
    /// Types this ASCII text.
    Text(String),
}

/// Remapped keys of both layers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub normal: BTreeMap<u8, Bind>,
    pub fn_layer: BTreeMap<u8, Bind>,
}

impl Keys {
    pub fn layer(&self, layer: Layer) -> &BTreeMap<u8, Bind> {
        match layer {
            Layer::Normal => &self.normal,
            Layer::Fn => &self.fn_layer,
        }
    }

    pub fn layer_mut(&mut self, layer: Layer) -> &mut BTreeMap<u8, Bind> {
        match layer {
            Layer::Normal => &mut self.normal,
            Layer::Fn => &mut self.fn_layer,
        }
    }

    /// The full key configuration; texts become macros.
    pub fn keymap(&self) -> ak820::Result<Keymap> {
        let mut map = Keymap::default();
        for layer in [Layer::Normal, Layer::Fn] {
            for (&index, bind) in self.layer(layer) {
                let action = match bind {
                    Bind::Key { mods, usage } => KeyAction::Key {
                        mods: Mods(*mods),
                        usage: *usage,
                    },
                    Bind::Media(usage) => KeyAction::Media(*usage),
                    Bind::Mouse(bits) => KeyAction::Mouse(MouseButtons(*bits)),
                    Bind::WheelUp => KeyAction::WheelUp,
                    Bind::WheelDown => KeyAction::WheelDown,
                    Bind::Disabled => KeyAction::Disabled,
                    Bind::Text(text) => KeyAction::Macro {
                        index: map.add_macro(Macro::text(text)?)?,
                        mode: MacroMode::Once,
                        count: 1,
                    },
                };
                map.set(layer, index, action)?;
            }
        }
        Ok(map)
    }
}

/// System settings in a stable form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct System {
    pub block_win: bool,
    pub block_alt_f4: bool,
    pub block_alt_tab: bool,
    /// A tap on Fn toggles the layer.
    pub fn_toggle: bool,
    /// Minutes: 0, 1, 5 or 30.
    pub sleep: u16,
    /// 1..=5.
    pub response: u8,
}

impl Default for System {
    fn default() -> Self {
        Self {
            block_win: false,
            block_alt_f4: false,
            block_alt_tab: false,
            fn_toggle: false,
            sleep: 5,
            response: 2,
        }
    }
}

impl System {
    pub fn settings(&self) -> SystemSettings {
        SystemSettings {
            block_win: self.block_win,
            block_alt_f4: self.block_alt_f4,
            block_alt_tab: self.block_alt_tab,
            fn_mode: if self.fn_toggle {
                FnMode::Toggle
            } else {
                FnMode::Hold
            },
            sleep: SleepTimer::from_minutes(self.sleep).unwrap_or_default(),
            response: self.response.clamp(1, 5),
        }
    }
}

/// Backlight off for the night.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    pub on: bool,
    /// Minute of the day the light goes out.
    pub off: u16,
    /// Minute of the day it comes back.
    pub back: u16,
}

impl Default for Night {
    fn default() -> Self {
        Self {
            on: true,
            off: 19 * 60,
            back: 8 * 60,
        }
    }
}

impl Night {
    /// Whether `minute` (of the day) falls into the night; it may span midnight.
    pub fn covers(&self, minute: u16) -> bool {
        let (off, back) = (self.off % 1440, self.back % 1440);
        match off.cmp(&back) {
            std::cmp::Ordering::Less => (off..back).contains(&minute),
            std::cmp::Ordering::Greater => minute >= off || minute < back,
            std::cmp::Ordering::Equal => false,
        }
    }

    /// What to write at `minute` when the light is `dark` now: `Some(true)` puts it
    /// out, `Some(false)` brings it back, `None` leaves the keyboard alone.
    pub fn step(&self, minute: u16, dark: bool) -> Option<bool> {
        let want = self.on && self.covers(minute);
        (want != dark).then_some(want)
    }
}

/// Everything written to the keyboard so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub light: Light,
    /// Per-key colours of the custom effect.
    pub paint: BTreeMap<u8, [u8; 3]>,
    /// The per-key colours are on instead of `light`.
    pub custom: bool,
    /// The effect colour follows the wallpaper accent.
    pub follow: bool,
    /// Accent last written because of `follow`.
    pub applied: Option<[u8; 3]>,
    pub keys: Keys,
    pub system: System,
    /// Picture last uploaded to the screen.
    pub screen: Option<PathBuf>,
    pub night: Night,
    /// The light is out for the night right now.
    pub dark: bool,
    /// No flashing on notifications.
    pub flash_off: bool,
}

impl Saved {
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub fn load() -> Self {
        state_file(FILE)
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = state_file(FILE) else {
            return;
        };
        match serde_json::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&path, text) {
                    eprintln!("lokibar: {}: {e}", path.display());
                }
            }
            Err(e) => eprintln!("lokibar: keyboard state: {e}"),
        }
    }

    /// Per-key colours as the protocol wants them.
    pub fn paint_list(&self) -> Vec<(u8, Rgb)> {
        let rgb = |c: &[u8; 3]| Rgb::new(c[0], c[1], c[2]);
        self.paint.iter().map(|(&i, c)| (i, rgb(c))).collect()
    }
}
