//! Onboard macros (`04 19`, `04 15`).

use crate::error::{Error, Result};

/// Largest macro block the keyboard accepts.
pub const MACRO_BLOCK_MAX: usize = 0xE00;
/// Byte where macro bodies start (after the 100-entry index).
const BODY_START: usize = 400;
/// Delay the official driver puts after every action, in ms (it requires at least 10).
const STEP_DELAY_MS: u16 = 15;

/// How a key plays its macro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MacroMode {
    /// Once per press.
    #[default]
    Once = 0,
    /// `count` times per press.
    Times = 1,
    /// Repeats until pressed again.
    Toggle = 2,
    /// Repeats while held.
    Hold = 3,
    /// One event step per press.
    Step = 4,
}

/// One macro event, encoded in 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MacroEvent {
    /// Key down (HID usage; Shift is `E1`).
    KeyDown(u8),
    /// Key up.
    KeyUp(u8),
    /// Wait, in ms.
    Delay(u16),
    /// Mouse button down (1 left, 2 right, 4 middle).
    MouseDown(u8),
    /// Mouse button up.
    MouseUp(u8),
}

impl MacroEvent {
    /// The 4 wire bytes.
    pub fn bytes(self) -> [u8; 4] {
        match self {
            Self::KeyDown(k) => [0, 0, k, 0xB0],
            Self::KeyUp(k) => [0, 0, k, 0x30],
            Self::Delay(ms) => {
                let [lo, hi] = ms.to_le_bytes();
                [lo, hi, 0, 0x50]
            }
            Self::MouseDown(b) => [0, 0, b, 0x90],
            Self::MouseUp(b) => [0, 0, b, 0x10],
        }
    }
}

/// A macro: a list of events.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Macro {
    /// Events in order.
    pub events: Vec<MacroEvent>,
}

impl Macro {
    /// A macro from events.
    pub fn new(events: Vec<MacroEvent>) -> Self {
        Self { events }
    }

    /// A macro that types ASCII text with the US layout, 15 ms between actions.
    pub fn text(text: &str) -> Result<Self> {
        let wait = MacroEvent::Delay(STEP_DELAY_MS);
        let mut events = Vec::new();
        for c in text.chars() {
            let (shift, usage) = us_key(c)
                .ok_or_else(|| Error::invalid(format!("can't type {c:?} with a macro")))?;
            let keys: &[u8] = if shift { &[0xE1, usage] } else { &[usage] };
            for &k in keys {
                events.extend([MacroEvent::KeyDown(k), wait]);
            }
            for &k in keys.iter().rev() {
                events.extend([MacroEvent::KeyUp(k), wait]);
            }
        }
        Ok(Self { events })
    }

    /// A left double click.
    pub fn double_click() -> Self {
        let wait = MacroEvent::Delay(STEP_DELAY_MS);
        let click = [MacroEvent::MouseDown(1), wait, MacroEvent::MouseUp(1), wait];
        Self {
            events: [click, click].concat(),
        }
    }
}

/// (shift, HID usage) of an ASCII character on the US layout.
fn us_key(c: char) -> Option<(bool, u8)> {
    const PLAIN: &str = "-=[]\\;'`,./";
    const PLAIN_USAGE: [u8; 11] = [
        0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38,
    ];
    const SHIFTED: &str = "!@#$%^&*()_+{}|:\"~<>?";
    const SHIFTED_BASE: &str = "1234567890-=[]\\;'`,./";
    let byte = u8::try_from(c).ok()?;
    match c {
        'a'..='z' => Some((false, 0x04 + (byte - b'a'))),
        'A'..='Z' => Some((true, 0x04 + (byte - b'A'))),
        '1'..='9' => Some((false, 0x1E + (byte - b'1'))),
        '0' => Some((false, 0x27)),
        ' ' => Some((false, 0x2C)),
        '\n' => Some((false, 0x28)),
        '\t' => Some((false, 0x2B)),
        _ => {
            if let Some(i) = PLAIN.find(c) {
                return PLAIN_USAGE.get(i).map(|&u| (false, u));
            }
            let base = SHIFTED_BASE.chars().nth(SHIFTED.find(c)?)?;
            us_key(base).map(|(_, u)| (true, u))
        }
    }
}

/// Bytes the index and bodies take, before padding.
fn used_len(macros: &[Macro]) -> usize {
    BODY_START + macros.iter().map(|m| 8 + 4 * m.events.len()).sum::<usize>()
}

/// The macro block: 100-entry index, bodies from byte 400, padded like the official driver
/// (`len / 64 + 1` packets if `len % 64 == 0`, else `+ 2`) with `AA 55` in the last two bytes.
pub fn macro_block(macros: &[Macro]) -> Result<Vec<u8>> {
    if macros.len() > 100 {
        return Err(Error::invalid("at most 100 macros"));
    }
    let used = used_len(macros);
    let packets = used / 64 + if used.is_multiple_of(64) { 1 } else { 2 };
    let len = packets * 64;
    if len > MACRO_BLOCK_MAX {
        return Err(Error::invalid(format!(
            "macros take {len} bytes, the keyboard holds {MACRO_BLOCK_MAX}"
        )));
    }
    let mut block = vec![0u8; len];
    let mut at = BODY_START;
    for (i, m) in macros.iter().enumerate() {
        let offset = u16::try_from(at).map_err(|_| Error::invalid("macro offset overflow"))?;
        let count = u16::try_from(m.events.len()).map_err(|_| Error::invalid("macro too long"))?;
        block[i * 4..i * 4 + 2].copy_from_slice(&offset.to_le_bytes());
        block[at..at + 2].copy_from_slice(&count.to_le_bytes());
        at += 8;
        for event in &m.events {
            block[at..at + 4].copy_from_slice(&event.bytes());
            at += 4;
        }
    }
    block[len - 2..].copy_from_slice(&[0xAA, 0x55]);
    Ok(block)
}
