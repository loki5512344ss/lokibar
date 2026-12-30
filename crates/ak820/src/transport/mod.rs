//! How packets reach the keyboard.
//!
//! [`Transport`] is the seam between the session logic and the device: [`Hidraw`]
//! talks to the real keyboard, [`Recorder`] captures every packet for tests and
//! `--dry-run` and answers like a cooperative keyboard.

mod hidraw;
mod record;
mod sysfs;

pub use hidraw::Hidraw;
pub use record::{Event, Recorder, SCREEN_ACK};
pub use sysfs::{
    CONFIG_DESCRIPTOR, Candidate, Nodes, SCREEN_DESCRIPTOR, candidates_in, find_nodes, nodes_from,
    parse_usage_page,
};

use std::time::Duration;

use crate::error::Result;
use crate::proto::Packet;

/// Size of one screen data block (an output report on usage page 0xFF68).
pub const SCREEN_BLOCK_LEN: usize = 4096;

/// Vendor ID of the keyboard (SONiX).
pub const VENDOR_ID: u16 = 0x0C45;
/// Wired product IDs that use this protocol.
pub const PRODUCT_IDS: [u16; 2] = [0x8009, 0x800A];
/// Usage page of the configuration interface (64-byte feature reports).
pub const CONFIG_USAGE_PAGE: u16 = 0xFF13;
/// Usage page of the screen interface (4096-byte output, 64-byte input reports).
pub const SCREEN_USAGE_PAGE: u16 = 0xFF68;

/// The four primitive operations the protocol needs. Report ID 0 is the
/// transport's business: packets here are bare 64-byte payloads.
pub trait Transport {
    /// SET_REPORT (feature) on the configuration interface.
    fn set_feature(&mut self, packet: &Packet) -> Result<()>;
    /// GET_REPORT (feature) on the configuration interface.
    fn get_feature(&mut self) -> Result<Packet>;
    /// One 4096-byte output report on the screen interface.
    fn write_screen(&mut self, block: &[u8; SCREEN_BLOCK_LEN]) -> Result<()>;
    /// Next 64-byte input report of the screen interface, or `None` after `timeout`.
    fn read_screen(&mut self, timeout: Duration) -> Result<Option<Packet>>;
    /// Waits. Real transports sleep; the recorder only notes it.
    fn sleep(&mut self, duration: Duration);
}

impl<T: Transport + ?Sized> Transport for &mut T {
    fn set_feature(&mut self, packet: &Packet) -> Result<()> {
        (**self).set_feature(packet)
    }
    fn get_feature(&mut self) -> Result<Packet> {
        (**self).get_feature()
    }
    fn write_screen(&mut self, block: &[u8; SCREEN_BLOCK_LEN]) -> Result<()> {
        (**self).write_screen(block)
    }
    fn read_screen(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        (**self).read_screen(timeout)
    }
    fn sleep(&mut self, duration: Duration) {
        (**self).sleep(duration)
    }
}
