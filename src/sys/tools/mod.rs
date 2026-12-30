//! Small helpers behind the launcher, the emoji list and the clipboard.

pub mod calc;
pub mod emoji;
pub mod pins;

use std::path::PathBuf;

/// What the launcher offers above the applications.
#[derive(Debug, Clone, PartialEq)]
pub enum Special {
    /// The formatted value of the typed expression.
    Sum(String),
    /// A countdown of that many minutes.
    Timer(u32),
    /// The keyboard configurator.
    Keyboard,
}

pub fn special(query: &str) -> Option<Special> {
    let query = query.trim();
    let timer = ["таймер ", "timer ", "t "]
        .iter()
        .find_map(|prefix| query.strip_prefix(prefix))
        .and_then(|rest| rest.trim().parse().ok())
        .filter(|&m| (1..=1440).contains(&m));
    if let Some(minutes) = timer {
        return Some(Special::Timer(minutes));
    }
    let lower = query.to_lowercase();
    let words = ["клавиатур", "подсветк", "keyboard", "ak820"];
    if lower.chars().count() >= 4 && words.iter().any(|w| w.starts_with(&lower)) {
        return Some(Special::Keyboard);
    }
    calc::eval(query).map(|v| Special::Sum(calc::format(v)))
}

/// A file under `~/.local/state/lokibar`.
pub fn state_file(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let dir = home.join(".local/state/lokibar");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(name))
}
