//! Driver for the Ajazz AK820 Pro keyboard on Linux: wired USB `0c45:8009`
//! (also `800a`), firmware "family B" with vendor usage pages 0xFF13 (configuration,
//! 64-byte feature reports) and 0xFF68 (screen, 4096-byte output reports).
//!
//! ```no_run
//! use ak820::{ClockTime, Keyboard};
//! let mut kb = Keyboard::open()?;
//! kb.sync_clock(&ClockTime::now_local())?;
//! # Ok::<(), ak820::Error>(())
//! ```
//!
//! Most writes land in the keyboard's flash. Don't repeat them in a loop; use
//! [`Keyboard::live_colors`] for anything that changes often.

mod device;
mod error;
pub mod layout;
pub mod proto;
pub mod screen;
pub mod transport;

pub use device::{CMD_DELAY, Keyboard};
pub use error::{Error, Result};
pub use proto::{
    ClockTime, Direction, Effect, FnMode, KeyAction, Keymap, Layer, Lighting, Macro, MacroEvent,
    MacroMode, Mods, MouseButtons, Rgb, SleepTimer, SystemSettings,
};
pub use transport::{Hidraw, Recorder, Transport};

/// Russian names of the 20 built-in effects, in wire-code order (code = position).
pub fn effect_names_ru() -> [&'static str; 20] {
    Effect::ALL.map(Effect::name_ru)
}
