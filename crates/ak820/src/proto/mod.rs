//! Pure packet builders of the wired "family B" protocol (usage pages 0xFF13 and 0xFF68).
//!
//! Everything here is side-effect free; [`crate::Keyboard`] sequences the packets.
//! All multi-byte numbers are little-endian.

mod keys;
mod lighting;
mod macros;
mod settings;

pub use keys::{
    KEY_TABLE_LEN, KeyAction, Keymap, LIVE_FRAME_LEN, Layer, Mods, MouseButtons, color_table,
    key_table, live_frame,
};
pub use lighting::{Direction, Effect, EffectCaps, Lighting, Rgb, custom_lighting_packet};
pub use macros::{MACRO_BLOCK_MAX, Macro, MacroEvent, MacroMode, macro_block};
pub use settings::{ClockTime, FnMode, SleepTimer, SystemSettings, clock_packet};

/// Size of one feature report payload (report ID 0 is added by the transport).
pub const PACKET_LEN: usize = 64;

/// One 64-byte feature report payload, without the report ID.
pub type Packet = [u8; PACKET_LEN];

/// Command bytes (byte 1 of a control packet that starts with `04`).
pub mod cmd {
    /// Begin a session. Byte 8 is a flag (0 or 1 depending on the operation).
    pub const BEGIN: u8 = 0x18;
    /// Commit. The reply carries status at [3] and the 16-bit data sum at [4..6].
    pub const COMMIT: u8 = 0x02;
    /// Save to flash.
    pub const SAVE: u8 = 0xF0;
    /// Clock.
    pub const CLOCK: u8 = 0x28;
    /// Lighting effect (saved).
    pub const LIGHTING: u8 = 0x13;
    /// Key table, normal layer.
    pub const KEYS_NORMAL: u8 = 0x11;
    /// Key table, Fn layer.
    pub const KEYS_FN: u8 = 0x27;
    /// Erase macros.
    pub const MACRO_ERASE: u8 = 0x19;
    /// Macro data.
    pub const MACRO_DATA: u8 = 0x15;
    /// System settings.
    pub const SETTINGS: u8 = 0x17;
    /// Per-key colours (saved).
    pub const KEY_COLORS: u8 = 0x23;
    /// Per-key colours, live (not saved).
    pub const LIVE: u8 = 0x20;
    /// Screen image announce: byte 2 = slot, bytes 8..10 = block count.
    pub const SCREEN: u8 = 0x72;
}

/// Control packet `[0]=04 [1]=command [2]=arg [8..10]=count (LE)`, rest zero.
pub fn control(command: u8, arg: u8, count: u16) -> Packet {
    let mut p = [0u8; PACKET_LEN];
    p[0] = 0x04;
    p[1] = command;
    p[2] = arg;
    p[8..10].copy_from_slice(&count.to_le_bytes());
    p
}

/// The 16-bit sum of all bytes, as the keyboard reports it in the commit reply.
pub fn checksum(data: &[u8]) -> u16 {
    data.iter()
        .fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)))
}

/// Splits data whose length is a multiple of 64 into packets.
pub fn packets(data: &[u8]) -> impl Iterator<Item = Packet> + '_ {
    data.chunks(PACKET_LEN).map(|chunk| {
        let mut p = [0u8; PACKET_LEN];
        p[..chunk.len()].copy_from_slice(chunk);
        p
    })
}

/// The packet count announced in byte 8 for a multiple-of-64 data block.
pub fn packet_count(data: &[u8]) -> u16 {
    u16::try_from(data.len().div_ceil(PACKET_LEN)).unwrap_or(u16::MAX)
}

/// Commands that announce `count` data packets in bytes 8..10.
pub fn announces_data(command: u8) -> bool {
    matches!(
        command,
        cmd::LIGHTING
            | cmd::CLOCK
            | cmd::SETTINGS
            | cmd::KEYS_NORMAL
            | cmd::KEYS_FN
            | cmd::KEY_COLORS
            | cmd::MACRO_DATA
            | cmd::LIVE
    )
}
