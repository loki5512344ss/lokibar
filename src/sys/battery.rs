use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

const O_NONBLOCK: i32 = 0o4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
}

/// The mouse receiver pushes its charge on its own; nothing is ever sent.
#[derive(Default)]
pub struct Mouse {
    device: Option<File>,
    last: Option<Charge>,
}

impl Mouse {
    pub fn poll(&mut self) -> Option<Charge> {
        if self.device.is_none() {
            self.device = find().and_then(|path| {
                let mut options = OpenOptions::new();
                options.read(true).custom_flags(O_NONBLOCK);
                options.open(path).ok()
            });
        }
        let mut report = [0; 64];
        while let Some(device) = &mut self.device {
            match device.read(&mut report) {
                Ok(0) => break,
                Ok(n) => self.last = parse(&report[..n]).or(self.last),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // Unplugged: look for it again next time.
                Err(_) => (self.device, self.last) = (None, None),
            }
        }
        self.last
    }
}

/// Battery event of the Attack Shark X11 receiver.
pub fn parse(report: &[u8]) -> Option<Charge> {
    match *report {
        [0x03, 0x55, 0x40, state, percent, ..] if percent <= 100 => Some(Charge {
            percent,
            charging: state == 3,
        }),
        _ => None,
    }
}

/// hidraw node of USB interface 2 of the receiver.
fn find() -> Option<PathBuf> {
    fs::read_dir("/sys/class/hidraw").ok()?.find_map(|entry| {
        let entry = entry.ok()?;
        let alias = fs::read_to_string(entry.path().join("device/../modalias")).ok()?;
        let ours = alias.starts_with("usb:v1D57pFA60") && alias.trim_end().ends_with("in02");
        ours.then(|| PathBuf::from("/dev").join(entry.file_name()))
    })
}
