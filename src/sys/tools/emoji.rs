//! Every emoji with Russian and English search words.

use std::sync::OnceLock;

/// Recent ones first, then the nine Unicode groups.
pub const TABS: [&str; 10] = ["🕘", "😀", "👋", "🐻", "🍔", "🚗", "⚽", "💡", "🔣", "🏁"];
const RECENT: usize = 48;

pub struct Emoji {
    group: usize,
    text: &'static str,
    words: String,
    /// Light to dark skin, for those that have it.
    tones: Vec<&'static str>,
}

impl Emoji {
    /// The form for a skin tone, where 0 is the plain one.
    pub fn shown(&self, tone: usize) -> &'static str {
        tone.checked_sub(1)
            .and_then(|i| self.tones.get(i))
            .copied()
            .unwrap_or(self.text)
    }
}

pub fn all() -> &'static [Emoji] {
    static LIST: OnceLock<Vec<Emoji>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../../../assets/emoji.tsv")
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some(Emoji {
                    group: fields.next()?.parse().ok()?,
                    text: fields.next()?,
                    words: fields.next()?.to_lowercase(),
                    tones: fields.collect(),
                })
            })
            .collect()
    })
}

/// What the grid shows: matches of the typed words, else the chosen tab.
pub fn search(query: &str, tab: usize, recent: &[String]) -> Vec<&'static Emoji> {
    let query = query.trim().to_lowercase();
    if !query.is_empty() {
        return all()
            .iter()
            .filter(|e| query.split_whitespace().all(|w| e.words.contains(w)))
            .collect();
    }
    match tab.checked_sub(1) {
        Some(group) => all().iter().filter(|e| e.group == group).collect(),
        None => recent
            .iter()
            .filter_map(|r| all().iter().find(|e| e.text == r))
            .collect(),
    }
}

fn read(name: &str) -> String {
    let path = super::state_file(name);
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
}

fn write(name: &str, content: &str) {
    let Some(path) = super::state_file(name) else {
        return;
    };
    if let Err(e) = std::fs::write(&path, content) {
        eprintln!("lokibar: {}: {e}", path.display());
    }
}

pub fn load_recent() -> Vec<String> {
    read("emoji").lines().map(str::to_owned).collect()
}

/// Moves an emoji to the front of the recent ones.
pub fn remember(recent: &mut Vec<String>, emoji: &Emoji) {
    recent.retain(|r| r != emoji.text);
    recent.insert(0, emoji.text.to_owned());
    recent.truncate(RECENT);
    write("emoji", &recent.join("\n"));
}

pub fn load_tone() -> usize {
    read("tone").trim().parse().unwrap_or(0).min(5)
}

pub fn save_tone(tone: usize) {
    write("tone", &tone.to_string());
}

/// Puts the text on the clipboard and types it into the focused window.
pub fn insert(text: &str) {
    crate::sys::spawn("wl-copy", &["--", text]);
    let text = text.to_owned();
    std::thread::spawn(move || {
        // The window needs a moment to get the keyboard back.
        std::thread::sleep(std::time::Duration::from_millis(200));
        crate::sys::spawn("wtype", &["--", &text]);
    });
}
