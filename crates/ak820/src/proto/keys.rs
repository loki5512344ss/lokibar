//! Key remapping tables (`04 11` / `04 27`), per-key colours (`04 23`) and live colours (`04 20`).

use std::collections::BTreeMap;

use super::lighting::Rgb;
use super::macros::{Macro, MacroMode};
use crate::error::{Error, Result};
use crate::layout;

/// Size of a key or colour table: 144 slots of 4 bytes, ending in `AA 55`.
pub const KEY_TABLE_LEN: usize = 576;
/// Size of a live colour frame: up to 128 `[index, R, G, B]` entries.
pub const LIVE_FRAME_LEN: usize = 512;

/// HID modifier bits of a key combination.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods(pub u8);

impl Mods {
    /// No modifier.
    pub const NONE: Mods = Mods(0);
    /// Left Ctrl.
    pub const CTRL: Mods = Mods(0x01);
    /// Left Shift.
    pub const SHIFT: Mods = Mods(0x02);
    /// Left Alt.
    pub const ALT: Mods = Mods(0x04);
    /// Left Win / GUI.
    pub const GUI: Mods = Mods(0x08);
    /// Right Ctrl.
    pub const RCTRL: Mods = Mods(0x10);
    /// Right Shift.
    pub const RSHIFT: Mods = Mods(0x20);
    /// Right Alt.
    pub const RALT: Mods = Mods(0x40);
    /// Right Win / GUI.
    pub const RGUI: Mods = Mods(0x80);
}

impl std::ops::BitOr for Mods {
    type Output = Mods;
    fn bitor(self, rhs: Mods) -> Mods {
        Mods(self.0 | rhs.0)
    }
}

/// Mouse button bits. The keyboard's mouse declares only three buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MouseButtons(pub u8);

impl MouseButtons {
    /// Left button.
    pub const LEFT: MouseButtons = MouseButtons(0x01);
    /// Right button.
    pub const RIGHT: MouseButtons = MouseButtons(0x02);
    /// Middle button.
    pub const MIDDLE: MouseButtons = MouseButtons(0x04);
}

/// What a key does. Encoded as one 4-byte slot of the key table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeyAction {
    /// Factory behaviour.
    #[default]
    Default,
    /// A key with modifiers (`usage` 0 = modifiers only). HID keyboard usages.
    Key {
        /// Modifier bits.
        mods: Mods,
        /// HID usage of the key.
        usage: u8,
    },
    /// A consumer-page usage: play `CD`, next `B5`, prev `B6`, mute `E2`, vol+ `E9`, vol- `EA`.
    Media(u16),
    /// Mouse button click.
    Mouse(MouseButtons),
    /// One wheel notch up.
    WheelUp,
    /// One wheel notch down.
    WheelDown,
    /// Play macro `index` of [`Keymap::macros`].
    Macro {
        /// Macro number.
        index: u8,
        /// Playback mode.
        mode: MacroMode,
        /// Repeat count for [`MacroMode::Times`].
        count: u8,
    },
    /// Up to three plain keys at once (`0` = empty).
    MultiKey([u8; 3]),
    /// Key does nothing. Encoding `05 03 00 00` is inferred from the official driver, unverified.
    Disabled,
}

impl KeyAction {
    /// The 4-byte slot.
    pub fn bytes(self) -> [u8; 4] {
        match self {
            Self::Default => [0; 4],
            Self::Key { mods, usage } => [0x02, mods.0, usage, 0],
            Self::Media(usage) => {
                let [lo, hi] = usage.to_le_bytes();
                [0x03, lo, hi, 0]
            }
            Self::Mouse(buttons) => [0x01, 0x01, buttons.0, 0],
            Self::WheelUp => [0x01, 0x03, 0x01, 0],
            Self::WheelDown => [0x01, 0x03, 0xFF, 0],
            Self::Macro { index, mode, count } => [0x06, index, mode as u8, count],
            Self::MultiKey([a, b, c]) => [0x07, a, b, c],
            Self::Disabled => [0x05, 0x03, 0, 0],
        }
    }
}

/// Keyboard layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Without Fn.
    Normal,
    /// With Fn held (or toggled).
    Fn,
}

/// Complete onboard key configuration: both layers and the shared macro block.
///
/// The keyboard cannot be read back, so the host keeps this and sends it whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    normal: BTreeMap<u8, KeyAction>,
    fn_layer: BTreeMap<u8, KeyAction>,
    macros: Vec<Macro>,
}

impl Keymap {
    /// Assigns an action to the key with this `key_index`.
    ///
    /// Fn itself can't be remapped; on the Fn layer neither can Esc, Backspace, Home,
    /// `\`, Win (official `fnlayer_disable`) and Delete (the keyboard ignores it).
    pub fn set(&mut self, layer: Layer, key_index: u8, action: KeyAction) -> Result<()> {
        let key = layout::key(key_index)
            .ok_or_else(|| Error::invalid(format!("no key with index {key_index}")))?;
        if key.index == layout::FN_INDEX {
            return Err(Error::invalid("the Fn key can't be remapped"));
        }
        if layer == Layer::Fn && !key.fn_layer_allowed() {
            return Err(Error::invalid(format!(
                "{} can't be changed on the Fn layer",
                key.id
            )));
        }
        let map = self.layer_mut(layer);
        if action == KeyAction::Default {
            map.remove(&key_index);
        } else {
            map.insert(key_index, action);
        }
        Ok(())
    }

    /// Adds a macro and returns its index for [`KeyAction::Macro`].
    pub fn add_macro(&mut self, m: Macro) -> Result<u8> {
        let index = u8::try_from(self.macros.len())
            .ok()
            .filter(|&i| i < 100)
            .ok_or_else(|| Error::invalid("at most 100 macros"))?;
        self.macros.push(m);
        Ok(index)
    }

    /// Changed keys of a layer, by `key_index`.
    pub fn layer(&self, layer: Layer) -> &BTreeMap<u8, KeyAction> {
        match layer {
            Layer::Normal => &self.normal,
            Layer::Fn => &self.fn_layer,
        }
    }

    fn layer_mut(&mut self, layer: Layer) -> &mut BTreeMap<u8, KeyAction> {
        match layer {
            Layer::Normal => &mut self.normal,
            Layer::Fn => &mut self.fn_layer,
        }
    }

    /// Macros, shared by both layers.
    pub fn macros(&self) -> &[Macro] {
        &self.macros
    }

    /// The 576-byte table of one layer; checks macro references.
    pub fn table(&self, layer: Layer) -> Result<[u8; KEY_TABLE_LEN]> {
        let map = self.layer(layer);
        for action in map.values() {
            if let KeyAction::Macro { index, .. } = action
                && usize::from(*index) >= self.macros.len()
            {
                return Err(Error::invalid(format!("macro {index} does not exist")));
            }
        }
        Ok(key_table(map.iter().map(|(&i, a)| (i, a.bytes()))))
    }
}

fn table_with(slots: impl IntoIterator<Item = (u8, [u8; 4])>) -> [u8; KEY_TABLE_LEN] {
    let mut table = [0u8; KEY_TABLE_LEN];
    for (index, slot) in slots {
        let at = usize::from(index) * 4;
        // Slots 143 and up would overlap the AA 55 trailer; layout indices stop at 121.
        if at + 4 <= KEY_TABLE_LEN - 2 {
            table[at..at + 4].copy_from_slice(&slot);
        }
    }
    table[KEY_TABLE_LEN - 2..].copy_from_slice(&[0xAA, 0x55]);
    table
}

/// Key table from `(key_index, slot)` pairs; other slots stay `00 00 00 00`.
pub fn key_table(slots: impl IntoIterator<Item = (u8, [u8; 4])>) -> [u8; KEY_TABLE_LEN] {
    table_with(slots)
}

/// Per-key colour table: `[index, R, G, B]` in each key's slot.
pub fn color_table(colors: impl IntoIterator<Item = (u8, Rgb)>) -> [u8; KEY_TABLE_LEN] {
    table_with(colors.into_iter().map(|(i, c)| (i, [i, c.r, c.g, c.b])))
}

/// Live colour frame: `[index, R, G, B]` entries one after another (not by slot).
pub fn live_frame(colors: &[(u8, Rgb)]) -> Result<[u8; LIVE_FRAME_LEN]> {
    if colors.len() > LIVE_FRAME_LEN / 4 {
        return Err(Error::invalid("at most 128 live colours"));
    }
    let mut frame = [0u8; LIVE_FRAME_LEN];
    for (entry, &(i, c)) in frame.as_chunks_mut::<4>().0.iter_mut().zip(colors) {
        entry.copy_from_slice(&[i, c.r, c.g, c.b]);
    }
    Ok(frame)
}
