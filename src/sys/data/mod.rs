//! Slow data the panels show. Every loader blocks, so run it off the main loop.

pub mod clips;
pub mod lyrics;
pub mod net;
pub mod walls;
pub mod weather;

use std::process::Command;

use super::system::SystemInfo;

/// One finished loader.
pub enum Data {
    Clips(Vec<clips::Clip>),
    Walls(Vec<walls::Wall>),
    Weather(Option<weather::Weather>),
    Lyrics(lyrics::Lyrics),
    Net(net::NetState),
    System(SystemInfo),
    Headset(Option<Reading>),
    /// Sink volume asked for by the volume keys.
    Osd(Option<(u8, bool)>),
    /// Whether the idle daemon is stopped.
    Caffeine(bool),
    Streams(Vec<super::audio::Stream>),
    Sinks(Vec<super::audio::Sink>),
    Keyboard(super::kb::Loaded),
}

/// Last charge the headset service wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub percent: u8,
    pub millivolts: u32,
    pub unix: i64,
}

/// Standard output of a command that succeeded.
pub fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `<percent> <millivolts> <unix seconds>`, as the service writes it.
pub fn parse_reading(line: &str) -> Option<Reading> {
    let mut fields = line.split_whitespace();
    let percent: u8 = fields.next()?.parse().ok()?;
    Some(Reading {
        percent: percent.min(100),
        millivolts: fields.next()?.parse().ok()?,
        unix: fields.next()?.parse().ok()?,
    })
}

pub fn headset() -> Data {
    let line = std::fs::read_to_string("/run/lokibar/g435").unwrap_or_default();
    Data::Headset(parse_reading(&line))
}

/// Asks the service for a fresh reading; the sound drops for a moment.
pub fn measure_headset() -> Data {
    if output("systemctl", &["start", "lokibar-g435.service"]).is_none() {
        eprintln!("lokibar: headset service failed");
    }
    headset()
}

pub fn caffeine() -> Data {
    let active = output("systemctl", &["--user", "is-active", "swayidle.service"]);
    Data::Caffeine(active.is_none())
}

pub fn set_caffeine(on: bool) -> Data {
    let verb = if on { "stop" } else { "start" };
    output("systemctl", &["--user", verb, "swayidle.service"]);
    caffeine()
}
