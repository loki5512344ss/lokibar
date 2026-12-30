//! Linux hidraw transport: feature reports through ioctls, screen blocks through write().

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Nodes, SCREEN_BLOCK_LEN, Transport, find_nodes};
use crate::error::{Error, Result};
use crate::proto::{PACKET_LEN, Packet};

/// Feature buffer: report ID 0 followed by the 64-byte payload.
const FEATURE_LEN: usize = PACKET_LEN + 1;

/// `_IOC(_IOC_READ | _IOC_WRITE, 'H', nr, len)` as in `<linux/hidraw.h>`.
const fn hid_ioc(nr: u32, len: usize) -> u32 {
    // len is 65 here, far below the 14-bit size field.
    (3 << 30) | ((len as u32) << 16) | ((b'H' as u32) << 8) | nr
}

/// `HIDIOCSFEATURE(65)`.
const HIDIOCSFEATURE: u32 = hid_ioc(0x06, FEATURE_LEN);
/// `HIDIOCGFEATURE(65)`.
const HIDIOCGFEATURE: u32 = hid_ioc(0x07, FEATURE_LEN);

/// The keyboard's two hidraw nodes, opened read-write.
#[derive(Debug)]
pub struct Hidraw {
    config: File,
    screen: File,
    nodes: Nodes,
}

fn open(path: &Path, nonblocking: bool) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    if nonblocking {
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => Error::PermissionDenied {
            path: path.to_path_buf(),
        },
        _ => Error::io(format!("open {}", path.display()), e),
    })
}

/// Runs one feature ioctl on a 65-byte buffer and returns the byte count.
#[allow(unsafe_code)]
fn feature_ioctl(file: &File, request: u32, buf: &mut [u8; FEATURE_LEN]) -> io::Result<usize> {
    // SAFETY: `file` owns an open hidraw descriptor for the whole call. The request
    // encodes the buffer length (65) and `buf` is exactly 65 writable bytes that live
    // across the call; the kernel reads or writes at most that many.
    let ret = unsafe { libc::ioctl(file.as_raw_fd(), request as libc::Ioctl, buf.as_mut_ptr()) };
    usize::try_from(ret).map_err(|_| io::Error::last_os_error())
}

impl Hidraw {
    /// Finds the keyboard through sysfs and opens both interfaces.
    pub fn open() -> Result<Self> {
        Self::open_nodes(find_nodes()?)
    }

    /// Opens given nodes.
    pub fn open_nodes(nodes: Nodes) -> Result<Self> {
        Ok(Self {
            config: open(&nodes.config, false)?,
            screen: open(&nodes.screen, true)?,
            nodes,
        })
    }

    /// The opened nodes.
    pub fn nodes(&self) -> &Nodes {
        &self.nodes
    }
}

impl Transport for Hidraw {
    fn set_feature(&mut self, packet: &Packet) -> Result<()> {
        let mut buf = [0u8; FEATURE_LEN];
        buf[1..].copy_from_slice(packet);
        let written = feature_ioctl(&self.config, HIDIOCSFEATURE, &mut buf)
            .map_err(|e| Error::io("SET_FEATURE", e))?;
        if written != FEATURE_LEN {
            return Err(Error::ShortWrite {
                expected: FEATURE_LEN,
                written,
            });
        }
        Ok(())
    }

    fn get_feature(&mut self) -> Result<Packet> {
        // buf[0] = report ID 0; the kernel returns it followed by the payload.
        let mut buf = [0u8; FEATURE_LEN];
        let read = feature_ioctl(&self.config, HIDIOCGFEATURE, &mut buf)
            .map_err(|e| Error::io("GET_FEATURE", e))?;
        let mut reply = [0u8; PACKET_LEN];
        let n = read.saturating_sub(1).min(PACKET_LEN);
        reply[..n].copy_from_slice(&buf[1..1 + n]);
        Ok(reply)
    }

    fn write_screen(&mut self, block: &[u8; SCREEN_BLOCK_LEN]) -> Result<()> {
        // Report ID 0 first: usbhid strips it and sends 4096 bytes on the interrupt OUT
        // endpoint, like WriteFile of 4097 bytes in the official driver.
        let mut buf = Vec::with_capacity(SCREEN_BLOCK_LEN + 1);
        buf.push(0);
        buf.extend_from_slice(block);
        let written = self
            .screen
            .write(&buf)
            .map_err(|e| Error::io("write screen block", e))?;
        if written != buf.len() {
            return Err(Error::ShortWrite {
                expected: buf.len(),
                written,
            });
        }
        Ok(())
    }

    fn read_screen(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        let deadline = Instant::now() + timeout;
        let mut report = [0u8; PACKET_LEN];
        loop {
            match self.screen.read(&mut report) {
                Ok(0) => {}
                Ok(_) => return Ok(Some(report)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::io("read screen acknowledgement", e)),
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}
