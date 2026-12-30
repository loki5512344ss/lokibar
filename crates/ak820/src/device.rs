//! Session logic: the order, pauses and checks of every operation.
//!
//! Sequences follow gha-projects/ak820-mac (hardware-verified on 0c45:800A), which
//! reproduces the official driver: 35 ms before and after every command, a feature
//! read after every command, table data without reads.

use std::time::Duration;

use crate::error::{Error, Result};
use crate::proto::{
    ClockTime, KEY_TABLE_LEN, Keymap, Layer, Lighting, Packet, Rgb, SystemSettings, checksum,
    clock_packet, cmd, color_table, control, custom_lighting_packet, live_frame, macro_block,
    packet_count, packets,
};
use crate::transport::{Hidraw, Transport};

/// Pause before and after every command (`cmd_delaytime` of the official driver).
pub const CMD_DELAY: Duration = Duration::from_millis(35);
/// Margin after the last command of an operation.
pub(crate) const SETTLE: Duration = Duration::from_millis(100);
const BEGIN_ATTEMPTS: usize = 10;
const BEGIN_RETRY: Duration = Duration::from_millis(300);
const UPLOAD_ATTEMPTS: usize = 3;
const MACRO_PAUSE: Duration = Duration::from_millis(30);
const LIVE_CMD_DELAY: Duration = Duration::from_millis(5);
const LIVE_DATA_DELAY: Duration = Duration::from_millis(2);

/// The keyboard, over any [`Transport`].
#[derive(Debug)]
pub struct Keyboard<T: Transport> {
    transport: T,
    check_replies: bool,
}

/// How a command reply reads.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Ok,
    Busy,
    Other,
}

fn classify(reply: &Packet, command: u8) -> Reply {
    if reply.iter().all(|&b| b == 0) || (reply[..2] == [0x04, command] && reply[3] == 0xFF) {
        Reply::Busy
    } else if reply[..2] == [0x04, command] && reply[3] == 0x01 {
        Reply::Ok
    } else {
        Reply::Other
    }
}

impl Keyboard<Hidraw> {
    /// Finds the keyboard through sysfs and opens it.
    pub fn open() -> Result<Self> {
        Ok(Self::new(Hidraw::open()?))
    }
}

impl<T: Transport> Keyboard<T> {
    /// Wraps a transport. Replies are checked by default.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            check_replies: true,
        }
    }

    /// Whether to require `04 <cmd> .. 01` replies and matching commit sums.
    /// Off reproduces gha-projects, which ignores replies except the sums.
    pub fn with_reply_checks(mut self, on: bool) -> Self {
        self.check_replies = on;
        self
    }

    /// The transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Gives the transport back.
    pub fn into_transport(self) -> T {
        self.transport
    }

    pub(crate) fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// 35 ms, SET_FEATURE, 35 ms, GET_FEATURE.
    fn exchange(&mut self, packet: &Packet) -> Result<Packet> {
        self.transport.sleep(CMD_DELAY);
        self.transport.set_feature(packet)?;
        self.transport.sleep(CMD_DELAY);
        self.transport.get_feature()
    }

    /// Sends a control packet and checks the reply.
    pub(crate) fn command(&mut self, command: u8, arg: u8, count: u16) -> Result<Packet> {
        let reply = self.exchange(&control(command, arg, count))?;
        if self.check_replies {
            match classify(&reply, command) {
                Reply::Ok => {}
                Reply::Busy => return Err(Error::Busy),
                Reply::Other => return Err(Error::Refused { command, reply }),
            }
        }
        Ok(reply)
    }

    /// `04 18` with a flag in byte 8, retried while the keyboard is busy.
    pub(crate) fn begin(&mut self, flag: u16) -> Result<()> {
        for _ in 0..BEGIN_ATTEMPTS {
            let reply = self.exchange(&control(cmd::BEGIN, 0, flag))?;
            if !self.check_replies {
                return Ok(());
            }
            match classify(&reply, cmd::BEGIN) {
                Reply::Ok => return Ok(()),
                Reply::Busy => self.transport.sleep(BEGIN_RETRY),
                Reply::Other => {
                    return Err(Error::Refused {
                        command: cmd::BEGIN,
                        reply,
                    });
                }
            }
        }
        Err(Error::Busy)
    }

    /// Data packets without reading replies, 35 ms after each.
    fn send_data(&mut self, data: &[u8]) -> Result<()> {
        for p in packets(data) {
            self.transport.set_feature(&p)?;
            self.transport.sleep(CMD_DELAY);
        }
        Ok(())
    }

    /// `04 02`; returns the sum the keyboard reports at reply bytes 4..6.
    fn commit(&mut self) -> Result<u16> {
        let reply = self.command(cmd::COMMIT, 0, 0)?;
        Ok(u16::from_le_bytes([reply[4], reply[5]]))
    }

    /// Runs `attempt` until the commit sum matches `data`.
    fn with_retries(
        &mut self,
        command: u8,
        data: &[u8],
        mut attempt: impl FnMut(&mut Self) -> Result<u16>,
    ) -> Result<()> {
        let expected = checksum(data);
        let mut received = 0;
        for _ in 0..UPLOAD_ATTEMPTS {
            received = attempt(self)?;
            if !self.check_replies || received == expected {
                return Ok(());
            }
            self.transport.sleep(Duration::from_millis(200));
        }
        Err(Error::Checksum {
            command,
            expected,
            received,
        })
    }

    /// Sets the keyboard clock; this also brings the screen back to the clock page.
    /// Sequence: `04 18 [8]=1`, `04 28 [8]=1`, data, `04 02`.
    pub fn sync_clock(&mut self, time: &ClockTime) -> Result<()> {
        let data = clock_packet(time)?;
        self.begin(1)?;
        self.command(cmd::CLOCK, 0, 1)?;
        self.exchange(&data)?;
        self.command(cmd::COMMIT, 0, 0)?;
        self.transport.sleep(SETTLE);
        Ok(())
    }

    /// `04 18`, `04 13 [8]=1`, data, `04 02`, `04 F0`. Written to flash: don't stream.
    fn lighting_session(&mut self, data: &Packet) -> Result<()> {
        self.begin(0)?;
        self.command(cmd::LIGHTING, 0, 1)?;
        self.exchange(data)?;
        self.command(cmd::COMMIT, 0, 0)?;
        self.command(cmd::SAVE, 0, 0)?;
        self.transport.sleep(SETTLE);
        Ok(())
    }

    /// Sets a built-in effect (saved in flash).
    pub fn set_lighting(&mut self, lighting: &Lighting) -> Result<()> {
        self.lighting_session(&lighting.packet()?)
    }

    /// One 576-byte table: `04 18`, command `[8]=9`, 9 packets, `04 02` (sum), `04 F0`.
    fn upload_table(&mut self, command: u8, table: &[u8; KEY_TABLE_LEN]) -> Result<()> {
        self.with_retries(command, table, |kb| {
            kb.begin(0)?;
            kb.command(command, 0, packet_count(table))?;
            kb.send_data(table)?;
            kb.commit()
        })?;
        self.command(cmd::SAVE, 0, 0)?;
        Ok(())
    }

    /// Stores per-key colours (saved in flash) and switches to the custom effect `80`.
    /// Keys missing from `colors` stay dark.
    pub fn set_key_colors(&mut self, colors: &[(u8, Rgb)], brightness: u8) -> Result<()> {
        let table = color_table(colors.iter().copied());
        self.lighting_session(&custom_lighting_packet(brightness)?)?;
        self.upload_table(cmd::KEY_COLORS, &table)
    }

    /// Shows per-key colours without saving (`04 20`, 8 packets, `04 02`), about
    /// 23 frames/s at most. The saved effect returns when frames stop.
    pub fn live_colors(&mut self, colors: &[(u8, Rgb)]) -> Result<()> {
        let frame = live_frame(colors)?;
        self.transport
            .set_feature(&control(cmd::LIVE, 0, packet_count(&frame)))?;
        self.transport.sleep(LIVE_CMD_DELAY);
        for p in packets(&frame) {
            self.transport.set_feature(&p)?;
            self.transport.sleep(LIVE_DATA_DELAY);
        }
        self.transport.set_feature(&control(cmd::COMMIT, 0, 0))?;
        self.transport.sleep(LIVE_CMD_DELAY);
        self.transport.get_feature()?;
        Ok(())
    }

    /// Macro block: `04 19`, `04 15 [8]=packets`, data, `04 02` (sum). No `04 18`.
    fn upload_macros(&mut self, block: &[u8]) -> Result<()> {
        self.with_retries(cmd::MACRO_DATA, block, |kb| {
            kb.command(cmd::MACRO_ERASE, 0, 0)?;
            kb.command(cmd::MACRO_DATA, 0, packet_count(block))?;
            kb.transport.sleep(MACRO_PAUSE);
            kb.send_data(block)?;
            kb.transport.sleep(MACRO_PAUSE);
            kb.commit()
        })
    }

    /// Writes the whole key configuration: macros, then the normal and Fn tables.
    /// Everything is validated before the first packet.
    pub fn set_keymap(&mut self, keymap: &Keymap) -> Result<()> {
        let normal = keymap.table(Layer::Normal)?;
        let fn_layer = keymap.table(Layer::Fn)?;
        let block = macro_block(keymap.macros())?;
        self.upload_macros(&block)?;
        self.upload_table(cmd::KEYS_NORMAL, &normal)?;
        self.upload_table(cmd::KEYS_FN, &fn_layer)
    }

    /// Factory keys: empty tables on both layers and no macros.
    pub fn reset_keys(&mut self) -> Result<()> {
        self.set_keymap(&Keymap::default())
    }

    /// System settings: `04 18`, `04 17 01 [8]=1`, data (no read), `04 02` (sum).
    pub fn set_system(&mut self, settings: &SystemSettings) -> Result<()> {
        let data = settings.packet()?;
        self.with_retries(cmd::SETTINGS, &data, |kb| {
            kb.begin(0)?;
            kb.command(cmd::SETTINGS, 1, 1)?;
            kb.transport.sleep(CMD_DELAY);
            kb.transport.set_feature(&data)?;
            kb.transport.sleep(CMD_DELAY);
            kb.commit()
        })
    }
}
