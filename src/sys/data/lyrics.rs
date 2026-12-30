//! Song lyrics from lrclib.net.

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lyrics {
    /// Artist and title they belong to.
    pub key: String,
    /// Start in milliseconds (zero when not synced) and the line.
    pub lines: Vec<(u32, String)>,
    pub synced: bool,
    pub loading: bool,
}

impl Lyrics {
    /// Index of the line being sung `ms` into the track.
    pub fn current(&self, ms: u32) -> Option<usize> {
        if !self.synced {
            return None;
        }
        self.lines
            .partition_point(|(start, _)| *start <= ms)
            .checked_sub(1)
    }
}

/// Parses `[mm:ss.xx] text` lines; others are dropped.
pub fn parse_lrc(text: &str) -> Vec<(u32, String)> {
    text.lines()
        .filter_map(|line| {
            let (stamp, words) = line.strip_prefix('[')?.split_once(']')?;
            let (minutes, seconds) = stamp.split_once(':')?;
            let minutes: u32 = minutes.parse().ok()?;
            let seconds: f32 = seconds.parse().ok()?;
            let ms = minutes * 60_000 + (seconds * 1000.0) as u32;
            Some((ms, words.trim().to_owned()))
        })
        .collect()
}

fn pick(entry: &Value) -> Option<(Vec<(u32, String)>, bool)> {
    if let Some(text) = entry["syncedLyrics"].as_str().filter(|s| !s.is_empty()) {
        return Some((parse_lrc(text), true));
    }
    let plain = entry["plainLyrics"].as_str().filter(|s| !s.is_empty())?;
    let lines = plain.lines().map(|l| (0, l.trim().to_owned())).collect();
    Some((lines, false))
}

fn get(path: &str, artist: &str, title: &str) -> Option<Value> {
    let url = format!("https://lrclib.net/api/{path}");
    let artist = format!("artist_name={artist}");
    let title = format!("track_name={title}");
    let args = ["-fsS", "-m", "10", "-G", &url];
    let query = ["--data-urlencode", &artist, "--data-urlencode", &title];
    let body = super::output("curl", &[&args[..], &query[..]].concat())?;
    serde_json::from_str(&body).ok()
}

pub fn load(key: String, artist: &str, title: &str) -> Lyrics {
    let found = get("get", artist, title)
        .as_ref()
        .and_then(pick)
        .or_else(|| {
            get("search", artist, title)?
                .as_array()?
                .iter()
                .find_map(pick)
        });
    let (lines, synced) = found.unwrap_or_default();
    Lyrics {
        key,
        lines,
        synced,
        loading: false,
    }
}
