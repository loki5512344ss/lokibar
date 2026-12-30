//! System settings (`04 17`) and the clock (`04 28`).

use super::{PACKET_LEN, Packet};
use crate::error::{Error, Result};

/// How the Fn key works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum FnMode {
    /// Fn layer while Fn is held (factory).
    #[default]
    Hold = 0,
    /// A tap on Fn toggles the Fn layer.
    Toggle = 1,
}

/// Sleep timer. Applies on battery only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SleepTimer {
    /// Never sleep.
    Never = 0,
    /// One minute.
    Min1 = 1,
    /// Five minutes (factory).
    #[default]
    Min5 = 2,
    /// Thirty minutes.
    Min30 = 3,
}

impl SleepTimer {
    /// From minutes: 0, 1, 5 or 30.
    pub fn from_minutes(minutes: u16) -> Option<Self> {
        match minutes {
            0 => Some(Self::Never),
            1 => Some(Self::Min1),
            5 => Some(Self::Min5),
            30 => Some(Self::Min30),
            _ => None,
        }
    }
}

/// All system settings. They travel in one packet and can't be read back,
/// so the host must keep the last values it sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemSettings {
    /// Disable the Win key.
    pub block_win: bool,
    /// Disable Alt+F4.
    pub block_alt_f4: bool,
    /// Disable Alt+Tab.
    pub block_alt_tab: bool,
    /// Fn key behaviour.
    pub fn_mode: FnMode,
    /// Sleep timer.
    pub sleep: SleepTimer,
    /// Key response (debounce) level 1..=5; wired about 2-3 ms at 1 up to ~18 ms at 5.
    pub response: u8,
}

impl Default for SystemSettings {
    /// Factory values: nothing blocked, Fn held, sleep 5 min, response 2.
    fn default() -> Self {
        Self {
            block_win: false,
            block_alt_f4: false,
            block_alt_tab: false,
            fn_mode: FnMode::Hold,
            sleep: SleepTimer::Min5,
            response: 2,
        }
    }
}

impl SystemSettings {
    /// The data packet that follows `04 17 01`.
    pub fn packet(&self) -> Result<Packet> {
        if !(1..=5).contains(&self.response) {
            return Err(Error::invalid("key response must be 1..=5"));
        }
        let mut p = [0u8; PACKET_LEN];
        p[1] = 0x01;
        p[2] = u8::from(self.block_win);
        p[3] = u8::from(self.block_alt_f4);
        p[4] = u8::from(self.block_alt_tab);
        p[5] = self.fn_mode as u8;
        p[6] = self.sleep as u8;
        p[8] = self.response;
        p[62..].copy_from_slice(&[0xAA, 0x55]);
        Ok(p)
    }
}

/// Local wall-clock time for the keyboard (plain numbers, not BCD).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockTime {
    /// 2000..=2255.
    pub year: u16,
    /// 1..=12.
    pub month: u8,
    /// 1..=31.
    pub day: u8,
    /// 0..=23.
    pub hour: u8,
    /// 0..=59.
    pub minute: u8,
    /// 0..=59.
    pub second: u8,
    /// Day of the week, Sunday = 0.
    pub weekday: u8,
}

impl ClockTime {
    /// The current local time of this machine.
    pub fn now_local() -> Self {
        Self::from_zoned(&jiff::ZonedDateTime::now())
    }

    /// From a jiff zoned time.
    pub fn from_zoned(t: &jiff::ZonedDateTime) -> Self {
        let part = |v: i8| u8::try_from(v).unwrap_or(0);
        Self {
            year: u16::try_from(t.year()).unwrap_or(2000),
            month: part(t.month()),
            day: part(t.day()),
            hour: part(t.hour()),
            minute: part(t.minute()),
            second: part(t.second()),
            weekday: part(t.weekday().to_sunday_zero_offset()),
        }
    }
}

/// The data packet that follows `04 28`.
///
/// Byte 10 is the weekday (Sunday = 0): a USB capture of the official driver on a
/// Thursday shows `04` there, and the driver's 2.4G clock fills it with the weekday.
pub fn clock_packet(t: &ClockTime) -> Result<Packet> {
    let year = t
        .year
        .checked_sub(2000)
        .and_then(|y| u8::try_from(y).ok())
        .ok_or_else(|| Error::invalid("year must be 2000..=2255"))?;
    let valid = (1..=12).contains(&t.month)
        && (1..=31).contains(&t.day)
        && t.hour < 24
        && t.minute < 60
        && t.second < 60
        && t.weekday < 7;
    if !valid {
        return Err(Error::invalid("clock fields out of range"));
    }
    let mut p = [0u8; PACKET_LEN];
    p[1] = 0x01;
    p[2] = 0x5A;
    p[3..9].copy_from_slice(&[year, t.month, t.day, t.hour, t.minute, t.second]);
    p[10] = t.weekday;
    p[62..].copy_from_slice(&[0xAA, 0x55]);
    Ok(p)
}
