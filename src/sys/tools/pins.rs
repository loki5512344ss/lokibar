//! Clipboard texts kept on purpose.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;

const LIMIT: usize = 30;

pub fn load() -> Vec<String> {
    super::state_file("pins")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Only the owner may read the file: copied text can be private.
pub fn save(pins: &[String]) {
    let Some(path) = super::state_file("pins") else {
        return;
    };
    let written = serde_json::to_string(pins).map_err(std::io::Error::from);
    let result = written.and_then(|json| {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)?
            .write_all(json.as_bytes())
    });
    if let Err(e) = result {
        eprintln!("lokibar: {}: {e}", path.display());
    }
}

pub fn add(pins: &mut Vec<String>, text: String) {
    pins.retain(|p| *p != text);
    pins.insert(0, text);
    pins.truncate(LIMIT);
    save(pins);
}
