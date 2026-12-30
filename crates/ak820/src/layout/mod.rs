//! Physical layout of the AK820 Pro (ANSI), for drawing a clickable keyboard.
//!
//! `key_index` addresses a key everywhere in the protocol: the key table slot, the
//! per-key colour slot and the live colour entry (`light_index` equals it).

mod data;

/// Key pitch in the official driver's picture, in pixels (1u = 37.75 px).
pub const PITCH_PX: f32 = 37.75;
/// Gap between two keys in the picture, in pixels.
pub const GAP_PX: f32 = 9.75;
/// Top-left corner of Esc in the picture, in pixels.
pub const ORIGIN_PX: (u16, u16) = (95, 22);
/// `key_index` of Fn.
pub const FN_INDEX: u8 = 96;
/// `key_index` of Delete, which the keyboard won't remap on the Fn layer.
pub const DELETE_INDEX: u8 = 119;

/// One physical key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInfo {
    /// Protocol index (1..=121, not contiguous).
    pub index: u8,
    /// Stable ASCII id, e.g. `pgdn`.
    pub id: &'static str,
    /// Label from the official driver, e.g. `PgDn` or `!1`.
    pub label: &'static str,
    /// Default HID usage (`0xAF` for Fn, which has no usage of its own).
    pub code: u8,
    /// Row 0..=5 in the official grid.
    pub row: u8,
    /// Column in the official grid.
    pub col: u8,
    /// Rectangle in the official picture: left, top, width, height in pixels.
    pub rect_px: [u16; 4],
    /// The official driver forbids changing this key on the Fn layer.
    pub fn_layer_disabled: bool,
}

/// Rounds a length in key units to a quarter unit.
fn quarter(units: f32) -> f32 {
    (units * 4.0).round() / 4.0
}

impl KeyInfo {
    /// Left edge in key units (Esc = 0), rounded to 0.25u.
    pub fn x(&self) -> f32 {
        quarter((f32::from(self.rect_px[0]) - f32::from(ORIGIN_PX.0)) / PITCH_PX)
    }

    /// Top edge in key units (F row = 0), rounded to 0.25u.
    pub fn y(&self) -> f32 {
        quarter((f32::from(self.rect_px[1]) - f32::from(ORIGIN_PX.1)) / PITCH_PX)
    }

    /// Width in key units, rounded to 0.25u.
    pub fn width(&self) -> f32 {
        quarter((f32::from(self.rect_px[2]) + GAP_PX) / PITCH_PX)
    }

    /// Height in key units, rounded to 0.25u.
    pub fn height(&self) -> f32 {
        quarter((f32::from(self.rect_px[3]) + GAP_PX) / PITCH_PX)
    }

    /// Whether the key may be remapped on the Fn layer.
    pub fn fn_layer_allowed(&self) -> bool {
        !self.fn_layer_disabled && self.index != DELETE_INDEX && self.index != FN_INDEX
    }
}

/// All keys, row by row.
pub fn keys() -> &'static [KeyInfo] {
    &data::KEYS
}

/// Key by `key_index`.
pub fn key(index: u8) -> Option<&'static KeyInfo> {
    data::KEYS.iter().find(|k| k.index == index)
}

/// Key by id (`pgdn`) or label (`PgDn`), case-insensitive.
pub fn find(name: &str) -> Option<&'static KeyInfo> {
    data::KEYS
        .iter()
        .find(|k| k.id.eq_ignore_ascii_case(name))
        .or_else(|| {
            data::KEYS
                .iter()
                .find(|k| k.label.eq_ignore_ascii_case(name))
        })
}

/// Overall size of the layout in key units (width, height).
pub fn size() -> (f32, f32) {
    keys().iter().fold((0.0, 0.0), |(w, h), k| {
        (w.max(k.x() + k.width()), h.max(k.y() + k.height()))
    })
}
