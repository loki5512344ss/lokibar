use std::collections::HashSet;
use std::{env, fs, path::PathBuf};

/// Launcher tabs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    #[default]
    All,
    Games,
    Internet,
    Work,
}

impl Category {
    pub const TABS: [(Category, &'static str); 4] = [
        (Self::All, "Все"),
        (Self::Games, "Игры"),
        (Self::Internet, "Интернет"),
        (Self::Work, "Работа"),
    ];

    fn of(categories: &str) -> Self {
        let has = |names: &[&str]| categories.split(';').any(|c| names.contains(&c));
        if has(&["Game"]) {
            Self::Games
        } else if has(&["Network"]) {
            Self::Internet
        } else if has(&["Development", "Graphics", "Office", "AudioVideo"]) {
            Self::Work
        } else {
            Self::All
        }
    }

    /// The tab `step` places away, wrapping around.
    pub fn step(self, step: isize) -> Self {
        let tabs = Self::TABS.len() as isize;
        let at = Self::TABS.iter().position(|(c, _)| *c == self).unwrap_or(0) as isize;
        Self::TABS[(at + step).rem_euclid(tabs) as usize].0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub terminal: bool,
    pub category: Category,
}

/// Parses the main section of a desktop file; hidden entries give nothing.
pub fn parse(text: &str) -> Option<Entry> {
    let lines = text
        .lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['));
    let (mut name, mut local, mut exec, mut terminal) = (None, None, None, false);
    let mut icon = "";
    let mut category = Category::All;
    for (key, value) in lines.filter_map(|l| l.split_once('=')) {
        let value = value.trim();
        match key.trim() {
            "Name" => name = Some(value),
            "Name[ru]" => local = Some(value),
            "Exec" => exec = Some(value),
            "Icon" => icon = value,
            "Categories" => category = Category::of(value),
            "Terminal" => terminal = value == "true",
            "NoDisplay" | "Hidden" if value == "true" => return None,
            "Type" if value != "Application" => return None,
            _ => {}
        }
    }
    let exec: Vec<_> = exec?
        .split_whitespace()
        .filter(|w| !w.starts_with('%'))
        .collect();
    Some(Entry {
        name: local.or(name)?.to_owned(),
        exec: exec.join(" "),
        icon: icon.to_owned(),
        terminal,
        category,
    })
}

/// All visible applications; earlier data directories win.
pub fn load() -> Vec<Entry> {
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"));
    let system = env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs = home.into_iter().chain(system.split(':').map(PathBuf::from));
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(files) = fs::read_dir(dir.join("applications")) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != "desktop") || !seen.insert(file.file_name()) {
                continue;
            }
            if let Some(app) = fs::read_to_string(path).ok().as_deref().and_then(parse) {
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Case-insensitive search; names that start with the query come first.
/// A typed query searches every tab.
pub fn search<'a>(apps: &'a [Entry], query: &str, tab: Category) -> Vec<&'a Entry> {
    let query = query.to_lowercase();
    let mut found: Vec<_> = apps
        .iter()
        .filter(|a| !query.is_empty() || tab == Category::All || a.category == tab)
        .filter_map(|a| {
            let name = a.name.to_lowercase();
            let hit = name.contains(&query) || a.exec.to_lowercase().contains(&query);
            hit.then(|| (!name.starts_with(&query), a))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, a)| a).collect()
}
