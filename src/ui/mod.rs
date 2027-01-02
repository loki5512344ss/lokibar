pub mod anim;
pub mod canvas;
pub mod icons;
pub mod islands;
pub mod panels;
pub mod shapes;
pub mod theme;

use crate::sys::{
    apps::{Category, Entry},
    audio::{Sink, Stream},
    data::{Reading, clips::Clip, lyrics::Lyrics, net, walls::Wall, weather::Weather},
    kb::Board,
    stats::Stats,
    system::SystemInfo,
    tools::{self, Special, emoji},
};
use lokibar_dbus::{Media, MenuItem, Notification, TrayItem};

pub const BAR_HEIGHT: u32 = 40;
/// Surface height when the monitor does not report its own.
pub const SURFACE_HEIGHT: u32 = 1080;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Launcher,
    /// The tabbed control center.
    Control,
    Clipboard,
    Wallpapers,
    /// List of key bindings.
    Keys,
    /// Context menu of a tray item.
    Menu,
    /// Notification popping out of the center island.
    Toast,
    Emoji,
    /// Volume shown for a moment after a volume key.
    Osd,
    /// Configurator of the AK820 keyboard.
    Keyboard,
}

impl Panel {
    /// A panel named on the command line, with the tab it asks for.
    pub fn parse(name: &str) -> Option<(Self, Option<Tab>)> {
        let tab = match name {
            "control" => Some(Tab::Home),
            "day" | "dashboard" => Some(Tab::Day),
            "media" => Some(Tab::Media),
            "network" => Some(Tab::Net),
            "system" => Some(Tab::System),
            _ => None,
        };
        if tab.is_some() {
            return Some((Self::Control, tab));
        }
        let panel = match name {
            "launcher" => Self::Launcher,
            "clipboard" => Self::Clipboard,
            "wallpapers" => Self::Wallpapers,
            "keys" => Self::Keys,
            "emoji" => Self::Emoji,
            "keyboard" => Self::Keyboard,
            _ => return None,
        };
        Some((panel, None))
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Home,
    Media,
    Day,
    Net,
    System,
}

impl Tab {
    pub const ALL: [Self; 5] = [Self::Home, Self::Media, Self::Day, Self::Net, Self::System];

    pub fn step(self, by: isize) -> Self {
        let at = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        let count = Self::ALL.len() as isize;
        Self::ALL[(at as isize + by).rem_euclid(count) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Lock,
    Logout,
    Reboot,
    Poweroff,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaKey {
    Previous,
    PlayPause,
    Next,
}

/// Toggles and shortcuts of the home tab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quick {
    Caffeine,
    Wallpapers,
    Keys,
    Screenshot,
    Record,
}

/// Buttons of the network tab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NetAction {
    Pick(usize),
    Move(net::Route),
    Backend(&'static str),
    Warp,
    Throne,
}

/// What a click means.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Workspace(i64),
    Toggle(Panel),
    /// Opens the control center on a tab, or switches to it.
    Show(Tab),
    Launch(usize),
    /// Position of a slider: left edge and width in surface pixels.
    Volume {
        left: f32,
        width: f32,
    },
    Mute,
    /// Volume track of one program: its index, left edge and width.
    Stream {
        at: usize,
        left: f32,
        width: f32,
    },
    MuteStream(usize),
    /// Sends the sound to the output with this index.
    Output(usize),
    /// Ends a program from the system tab.
    Kill(usize),
    /// The headset picture, which turns when dragged.
    Turn,
    Month(i32),
    Session(Session),
    Media(MediaKey),
    Quick(Quick),
    Net(NetAction),
    /// Entry of the clipboard history.
    Paste(usize),
    Wallpaper(usize),
    /// Reads the headset charge again.
    Measure,
    Tray(String),
    MenuItem(i32),
    Dismiss(u32),
    Forget(u32),
    ClearHistory,
    Quiet,
    Category(Category),
    EmojiTab(usize),
    /// Position in the shown emoji list.
    Emoji(usize),
    Tone(usize),
    CancelTimer,
    /// Opens or closes the tray drawer.
    Drawer,
    Kb(panels::KbAction),
    /// Swallows clicks on empty panel space.
    Nothing,
}

/// Data shared by every monitor.
#[derive(Default)]
pub struct Model {
    pub clock: String,
    pub date: String,
    /// Year, month and day of today.
    pub today: (i16, i8, i8),
    /// Seconds since the epoch.
    pub unix: i64,
    pub stats: Stats,
    pub apps: Vec<Entry>,
    /// Text typed into the launcher or the clipboard search.
    pub query: String,
    pub selected: usize,
    pub category: Category,
    pub tab: Tab,
    /// Months shown in the calendar relative to the current one.
    pub month: i32,
    /// Session button waiting for a confirming second click.
    pub armed: Option<Session>,
    pub media: Option<Media>,
    /// Playback position in microseconds.
    pub position: i64,
    pub lyrics: Lyrics,
    pub headset: Option<Reading>,
    pub measuring: bool,
    pub caffeine: bool,
    pub weather: Option<Weather>,
    pub clips: Vec<Clip>,
    pub walls: Vec<Wall>,
    pub net: net::NetState,
    /// Program selected on the network tab.
    pub picked: Option<usize>,
    pub system: SystemInfo,
    pub streams: Vec<Stream>,
    pub sinks: Vec<Sink>,
    /// Frame of the headset picture.
    pub turn: usize,
    /// Program whose kill button was pressed once.
    pub kill: Option<usize>,
    pub tray: Vec<TrayItem>,
    /// Address and entries of the open tray menu.
    pub menu: Option<(String, Vec<MenuItem>)>,
    /// Newest notification still on screen.
    pub toast: Option<Notification>,
    /// Past notifications, newest first.
    pub history: Vec<Notification>,
    /// Do not disturb: keep notifications in the history only.
    pub quiet: bool,
    pub emoji_tab: usize,
    /// Skin tone, 0 for none.
    pub tone: usize,
    pub recent: Vec<String>,
    pub pins: Vec<String>,
    /// End of the running countdown in seconds since the epoch.
    pub timer: Option<i64>,
    pub osd: bool,
    pub kb: Board,
}

/// A row of the clipboard panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipRow {
    Pin(usize),
    Clip(usize),
}

impl Model {
    /// Pinned texts, then the history, both filtered by the typed text.
    pub fn clip_rows(&self) -> Vec<ClipRow> {
        let query = self.query.to_lowercase();
        let matches = |text: &str| text.to_lowercase().contains(&query);
        let pins = (0..self.pins.len()).filter(|&i| matches(&self.pins[i]));
        let clips = (0..self.clips.len()).filter(|&i| matches(&self.clips[i].text));
        pins.map(ClipRow::Pin)
            .chain(clips.map(ClipRow::Clip))
            .collect()
    }

    pub fn emoji_found(&self) -> Vec<&'static emoji::Emoji> {
        emoji::search(&self.query, self.emoji_tab, &self.recent)
    }

    /// Entries of the launcher above the applications: none or one.
    pub fn special(&self) -> Option<Special> {
        tools::special(&self.query)
    }
}
