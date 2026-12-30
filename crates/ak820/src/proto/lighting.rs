//! Lighting effects (`04 13`).

use super::{PACKET_LEN, Packet};
use crate::error::{Error, Result};

/// An RGB colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// Builds a colour.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses `RRGGBB` or `#RRGGBB`.
    pub fn parse_hex(text: &str) -> Result<Self> {
        let hex = text.trim().trim_start_matches('#');
        let value = (hex.len() == 6)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten()
            .ok_or_else(|| Error::invalid(format!("'{text}' is not a RRGGBB colour")))?;
        let [_, r, g, b] = value.to_be_bytes();
        Ok(Self { r, g, b })
    }
}

/// Which knobs an effect honours, from the official driver's mode flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectCaps {
    /// Brightness 0..=5.
    pub brightness: bool,
    /// Speed 0..=5.
    pub speed: bool,
    /// Left / right direction.
    pub horizontal: bool,
    /// Up / down direction.
    pub vertical: bool,
    /// A fixed colour.
    pub color: bool,
    /// Rainbow instead of the colour.
    pub rainbow: bool,
}

/// The 20 built-in effects of the official driver, with their wire codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Effect {
    /// LED off (the last entry in the official list, `00` on the wire).
    Off = 0x00,
    /// Static colour.
    Static = 0x01,
    /// Pressed key lights up.
    SingleOn = 0x02,
    /// Pressed key goes dark.
    SingleOff = 0x03,
    /// Glittering.
    Glittering = 0x04,
    /// Falling (rain).
    Falling = 0x05,
    /// Colourful.
    Colourful = 0x06,
    /// Breath.
    Breath = 0x07,
    /// Spectrum.
    Spectrum = 0x08,
    /// Outward.
    Outward = 0x09,
    /// Scrolling.
    Scrolling = 0x0A,
    /// Rolling (wave), the factory default.
    Rolling = 0x0B,
    /// Rotating.
    Rotating = 0x0C,
    /// Explode.
    Explode = 0x0D,
    /// Launch.
    Launch = 0x0E,
    /// Ripples.
    Ripples = 0x0F,
    /// Flowing.
    Flowing = 0x10,
    /// Pulsating.
    Pulsating = 0x11,
    /// Tilt.
    Tilt = 0x12,
    /// Shuttle.
    Shuttle = 0x13,
}

/// (effect, English id, Russian name, official flags).
/// Flags: 1 brightness, 2 speed, 4 horizontal, 8 vertical, 0x10 colour, 0x20 rainbow.
const TABLE: [(Effect, &str, &str, u8); 20] = [
    (Effect::Off, "off", "Выключено", 0x00),
    (Effect::Static, "static", "Статичный цвет", 0x31),
    (Effect::SingleOn, "single-on", "Загорается от нажатия", 0x33),
    (Effect::SingleOff, "single-off", "Гаснет от нажатия", 0x33),
    (Effect::Glittering, "glittering", "Мерцание", 0x33),
    (Effect::Falling, "falling", "Дождь", 0x33),
    (Effect::Colourful, "colourful", "Разноцветный", 0x03),
    (Effect::Breath, "breath", "Дыхание", 0x33),
    (Effect::Spectrum, "spectrum", "Спектр", 0x03),
    (Effect::Outward, "outward", "Расхождение", 0x33),
    (Effect::Scrolling, "scrolling", "Прокрутка", 0x3B),
    (Effect::Rolling, "rolling", "Волна", 0x37),
    (Effect::Rotating, "rotating", "Вращение", 0x37),
    (Effect::Explode, "explode", "Взрыв", 0x33),
    (Effect::Launch, "launch", "Запуск", 0x33),
    (Effect::Ripples, "ripples", "Рябь", 0x33),
    (Effect::Flowing, "flowing", "Поток", 0x37),
    (Effect::Pulsating, "pulsating", "Пульсация", 0x33),
    (Effect::Tilt, "tilt", "Наклон", 0x37),
    (Effect::Shuttle, "shuttle", "Челнок", 0x33),
];

impl Effect {
    /// All effects in wire-code order.
    pub const ALL: [Effect; 20] = {
        let mut all = [Effect::Off; 20];
        let mut i = 0;
        while i < 20 {
            all[i] = TABLE[i].0;
            i += 1;
        }
        all
    };

    fn row(self) -> &'static (Effect, &'static str, &'static str, u8) {
        &TABLE[self as usize]
    }

    /// Wire code.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// Stable English id, e.g. `rolling`.
    pub fn id(self) -> &'static str {
        self.row().1
    }

    /// Russian name for the UI.
    pub fn name_ru(self) -> &'static str {
        self.row().2
    }

    /// Knobs the effect honours.
    pub fn caps(self) -> EffectCaps {
        let f = self.row().3;
        EffectCaps {
            brightness: f & 0x01 != 0,
            speed: f & 0x02 != 0,
            horizontal: f & 0x04 != 0,
            vertical: f & 0x08 != 0,
            color: f & 0x10 != 0,
            rainbow: f & 0x20 != 0,
        }
    }

    /// Effect by wire code.
    pub fn from_code(code: u8) -> Option<Self> {
        TABLE.get(usize::from(code)).map(|row| row.0)
    }

    /// Effect by id, Russian name or decimal code.
    pub fn parse(text: &str) -> Option<Self> {
        if let Ok(code) = text.parse::<u8>() {
            return Self::from_code(code);
        }
        TABLE
            .iter()
            .find(|row| {
                row.1.eq_ignore_ascii_case(text) || row.2.to_lowercase() == text.to_lowercase()
            })
            .map(|row| row.0)
    }
}

/// Animation direction (byte 11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Direction {
    /// Left.
    #[default]
    Left = 0,
    /// Down.
    Down = 1,
    /// Up.
    Up = 2,
    /// Right.
    Right = 3,
}

impl Direction {
    /// Parses `left`, `down`, `up` or `right`.
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// A complete lighting setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting {
    /// Effect.
    pub effect: Effect,
    /// Fixed colour (ignored with rainbow).
    pub color: Rgb,
    /// Rainbow colours instead of `color`.
    pub rainbow: bool,
    /// 0..=5.
    pub brightness: u8,
    /// 0..=5.
    pub speed: u8,
    /// Direction for directional effects.
    pub direction: Direction,
}

impl Default for Lighting {
    /// The factory setting: rolling wave, rainbow, brightness 5, speed 3.
    fn default() -> Self {
        Self {
            effect: Effect::Rolling,
            color: Rgb::new(255, 255, 255),
            rainbow: true,
            brightness: 5,
            speed: 3,
            direction: Direction::Left,
        }
    }
}

impl Lighting {
    /// The data packet that follows `04 13`.
    pub fn packet(&self) -> Result<Packet> {
        if self.brightness > 5 || self.speed > 5 {
            return Err(Error::invalid("brightness and speed must be 0..=5"));
        }
        let mut p = [0u8; PACKET_LEN];
        p[0] = self.effect.code();
        if self.effect != Effect::Off {
            p[1..4].copy_from_slice(&[self.color.r, self.color.g, self.color.b]);
            p[8] = u8::from(self.rainbow);
            p[9] = self.brightness;
            p[10] = self.speed;
            p[11] = self.direction as u8;
        }
        p[14..16].copy_from_slice(&[0xAA, 0x55]);
        Ok(p)
    }
}

/// The lighting packet that selects the stored per-key colours (effect `80`).
pub fn custom_lighting_packet(brightness: u8) -> Result<Packet> {
    if brightness > 5 {
        return Err(Error::invalid("brightness must be 0..=5"));
    }
    let mut p = [0u8; PACKET_LEN];
    p[0] = 0x80;
    p[9] = brightness;
    p[14..16].copy_from_slice(&[0xAA, 0x55]);
    Ok(p)
}
