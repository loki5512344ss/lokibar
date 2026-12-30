use std::{env, fs, path::PathBuf};

pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Rgb,
    pub foreground: Rgb,
    pub accent: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: [0x13, 0x13, 0x18],
            foreground: [0xe4, 0xe1, 0xe9],
            accent: [0xc0, 0xc1, 0xff],
        }
    }
}

impl Theme {
    /// Reads the matugen palette already rendered for foot.
    pub fn load() -> Self {
        env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".config/foot/colors.conf"))
            .and_then(|path| fs::read_to_string(path).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let find = |key: &str, fallback: Rgb| {
            text.lines()
                .filter_map(|line| line.trim().split_once('='))
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| hex(v))
                .unwrap_or(fallback)
        };
        let base = Self::default();
        Self {
            background: find("background", base.background),
            foreground: find("foreground", base.foreground),
            accent: find("regular3", base.accent),
        }
    }
}

fn hex(value: &str) -> Option<Rgb> {
    let n = u32::from_str_radix(value.trim(), 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    (value.trim().len() == 6).then_some([r, g, b])
}
