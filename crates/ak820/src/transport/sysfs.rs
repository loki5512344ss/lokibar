//! Finds the keyboard's hidraw nodes through sysfs, by usage page. Read-only.

use std::fs;
use std::path::{Path, PathBuf};

use super::{CONFIG_USAGE_PAGE, PRODUCT_IDS, SCREEN_USAGE_PAGE, VENDOR_ID};
use crate::error::{Error, Result};

/// One hidraw node of an AK820.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// `/dev/hidrawN`.
    pub node: PathBuf,
    /// USB product ID.
    pub product_id: u16,
    /// First usage page of the report descriptor.
    pub usage_page: Option<u16>,
    /// sysfs path of the USB device the interface belongs to.
    pub usb_device: PathBuf,
    /// Raw HID report descriptor.
    pub descriptor: Vec<u8>,
}

/// The two hidraw nodes of one keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nodes {
    /// Configuration interface (usage page 0xFF13).
    pub config: PathBuf,
    /// Screen interface (usage page 0xFF68).
    pub screen: PathBuf,
    /// USB product ID.
    pub product_id: u16,
}

/// Report descriptor of the 0xFF13 interface on 8009 fw 1.14 and 800A fw 1.11 (wsclx).
pub const CONFIG_DESCRIPTOR: [u8; 30] = [
    0x06, 0x13, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40,
    0x09, 0x02, 0x81, 0x02, 0x09, 0x03, 0x91, 0x02, 0x0A, 0x00, 0xFF, 0xB1, 0x02, 0xC0,
];
/// Report descriptor of the 0xFF68 interface: 64-byte input, 4096-byte output report.
pub const SCREEN_DESCRIPTOR: [u8; 35] = [
    0x06, 0x68, 0xFF, 0x09, 0x61, 0xA1, 0x01, 0x09, 0x62, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x95, 0x40,
    0x75, 0x08, 0x81, 0x02, 0x09, 0x63, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x96, 0x00, 0x10, 0x75, 0x08,
    0x91, 0x02, 0xC0,
];
/// Usage page that marks the newer "family A" firmware, which speaks another protocol.
const FAMILY_A_USAGE_PAGE: u16 = 0xFF67;

/// First Usage Page item of a HID report descriptor.
pub fn parse_usage_page(descriptor: &[u8]) -> Option<u16> {
    let mut i = 0;
    while let Some(&prefix) = descriptor.get(i) {
        if prefix == 0xFE {
            // Long item: prefix, size, tag, data.
            i += 3 + usize::from(*descriptor.get(i + 1)?);
            continue;
        }
        let size = [0, 1, 2, 4][usize::from(prefix & 0x03)];
        let data = descriptor.get(i + 1..i + 1 + size)?;
        if prefix & 0xFC == 0x04 {
            let value = data
                .iter()
                .rev()
                .fold(0u32, |v, &b| (v << 8) | u32::from(b));
            return u16::try_from(value).ok();
        }
        i += 1 + size;
    }
    None
}

/// `(vendor, product)` from a uevent's `HID_ID=0003:00000C45:00008009` line.
fn parse_hid_id(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').skip(1);
    let vid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    Some((u16::try_from(vid).ok()?, u16::try_from(pid).ok()?))
}

fn candidate(class_dir: &Path, name: &str) -> Option<Candidate> {
    let device = class_dir.join(name).join("device");
    let (vid, pid) = parse_hid_id(&fs::read_to_string(device.join("uevent")).ok()?)?;
    if vid != VENDOR_ID || !PRODUCT_IDS.contains(&pid) {
        return None;
    }
    let descriptor = fs::read(device.join("report_descriptor")).ok()?;
    // device -> .../3-1/3-1:1.3/0003:0C45:8009.0009; two levels up is the USB device.
    let real = fs::canonicalize(&device).ok()?;
    let usb_device = real.parent()?.parent()?.to_path_buf();
    Some(Candidate {
        node: Path::new("/dev").join(name),
        product_id: pid,
        usage_page: parse_usage_page(&descriptor),
        usb_device,
        descriptor,
    })
}

/// All hidraw nodes of AK820 keyboards under a sysfs class directory.
pub fn candidates_in(class_dir: &Path) -> Result<Vec<Candidate>> {
    let entries = fs::read_dir(class_dir)
        .map_err(|e| Error::io(format!("read {}", class_dir.display()), e))?;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    Ok(names
        .iter()
        .filter_map(|name| candidate(class_dir, name))
        .collect())
}

/// Finds the configuration and screen nodes of the first keyboard in `/sys/class/hidraw`.
pub fn find_nodes() -> Result<Nodes> {
    nodes_from(&candidates_in(Path::new("/sys/class/hidraw"))?)
}

/// Picks a config/screen pair that belongs to one USB device.
pub fn nodes_from(candidates: &[Candidate]) -> Result<Nodes> {
    let config = candidates
        .iter()
        .find(|c| c.usage_page == Some(CONFIG_USAGE_PAGE))
        .ok_or(Error::NotFound {
            interface: "config interface (usage page 0xFF13)",
        })?;
    let screen = candidates
        .iter()
        .find(|c| c.usage_page == Some(SCREEN_USAGE_PAGE) && c.usb_device == config.usb_device)
        .ok_or(Error::NotFound {
            interface: "screen interface (usage page 0xFF68)",
        })?;
    let same_device = |c: &&Candidate| c.usb_device == config.usb_device;
    if candidates
        .iter()
        .filter(same_device)
        .any(|c| c.usage_page == Some(FAMILY_A_USAGE_PAGE))
    {
        return Err(Error::invalid(
            "this keyboard has usage page 0xFF67 (newer firmware family A); not supported",
        ));
    }
    for (c, expected) in [
        (config, &CONFIG_DESCRIPTOR[..]),
        (screen, &SCREEN_DESCRIPTOR[..]),
    ] {
        if c.descriptor != expected {
            return Err(Error::invalid(format!(
                "{} has an unknown report descriptor; refusing to talk to it",
                c.node.display()
            )));
        }
    }
    Ok(Nodes {
        config: config.node.clone(),
        screen: screen.node.clone(),
        product_id: config.product_id,
    })
}
