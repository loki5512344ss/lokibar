//! Plain data types delivered to the bar.

use std::sync::Arc;
use std::time::Duration;

/// Everything the backends report to the bar.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    /// Playback position of the current player in microseconds.
    Position(i64),
    /// The current MPRIS player changed state; `None` when no player is left.
    Media(Option<Media>),
    /// A tray item appeared or changed.
    TrayItem(TrayItem),
    /// A tray item went away; the value is its address.
    TrayItemRemoved(String),
    /// The menu layout of a tray item, sent after [`crate::Handle::tray_menu`].
    TrayMenu {
        /// Address of the item the menu belongs to.
        address: String,
        /// Top-level entries.
        items: Vec<MenuItem>,
    },
    /// A new notification, or a replacement of one with the same id.
    Notification(Notification),
    /// A client closed the notification with this id.
    NotificationClosed(u32),
    /// Whether this crate owns `org.freedesktop.Notifications` now.
    NotificationServer(bool),
    /// A backend failed; the text says which one and why.
    Error(String),
}

/// Playback state of an MPRIS player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    /// Media is playing.
    Playing,
    /// Media is paused.
    Paused,
    /// Nothing is playing.
    Stopped,
}

/// The track of the current MPRIS player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    /// Bus name of the player, such as `org.mpris.MediaPlayer2.spotify`.
    pub player: String,
    /// Track title; empty when the player gives none.
    pub title: String,
    /// Artists joined with ", ".
    pub artist: String,
    /// Playback state.
    pub status: PlaybackStatus,
    /// `mpris:artUrl`, usually a `file://` or `https://` URL.
    pub art_url: Option<String>,
    /// `xesam:url`, the page or file being played.
    pub url: Option<String>,
    /// `mpris:length` in microseconds.
    pub length_us: Option<i64>,
}

/// An image as straight (not premultiplied) RGBA8 pixels, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Arc<[u8]>,
}

/// Status of a tray item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    /// Not important; a bar may hide it.
    Passive,
    /// Normal.
    Active,
    /// Wants attention.
    NeedsAttention,
}

/// A StatusNotifierItem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    /// Unique key of the item, `bus_name` + object path; pass it back to [`crate::Handle`].
    pub address: String,
    /// `Id` property of the item.
    pub id: String,
    /// `Title` property, falling back to the tooltip title.
    pub title: String,
    /// Status of the item.
    pub status: TrayStatus,
    /// Icon from `IconPixmap`, or from `IconName` found in an icon theme as PNG.
    pub icon: Option<Icon>,
    /// The item has a DBusMenu.
    pub has_menu: bool,
    /// The item only shows a menu; a left click should open the menu too.
    pub item_is_menu: bool,
}

/// How a menu entry toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Plain entry.
    None,
    /// Check box with its state.
    Check(bool),
    /// Radio button with its state.
    Radio(bool),
}

/// One DBusMenu entry; invisible entries are left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    /// Id to pass to [`crate::Handle::tray_menu_click`].
    pub id: i32,
    /// Label with mnemonic underscores removed; empty for separators.
    pub label: String,
    /// The entry is a separator.
    pub separator: bool,
    /// The entry can be clicked.
    pub enabled: bool,
    /// Toggle state.
    pub toggle: Toggle,
    /// Submenu entries.
    pub children: Vec<MenuItem>,
}

/// How long a notification should stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timeout {
    /// The bar chooses.
    Default,
    /// Until the user closes it.
    Never,
    /// This long.
    After(Duration),
}

/// Urgency hint of a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    /// Low.
    Low,
    /// Normal.
    Normal,
    /// Critical.
    Critical,
}

/// An action button of a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    /// Key to pass to [`crate::Handle::invoke_notification`].
    pub key: String,
    /// Text to show.
    pub label: String,
}

/// A notification received by the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Id; a later notification with the same id replaces this one.
    pub id: u32,
    /// Sending application.
    pub app_name: String,
    /// One-line summary.
    pub summary: String,
    /// Body text, possibly with simple markup.
    pub body: String,
    /// Image from the hints or the application icon.
    pub icon: Option<Icon>,
    /// How long to show it.
    pub timeout: Timeout,
    /// Urgency hint.
    pub urgency: Urgency,
    /// Action buttons; the key `default` means a click on the notification itself.
    pub actions: Vec<Action>,
}

/// Why the bar closed a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// Its time ran out.
    Expired,
    /// The user closed it.
    Dismissed,
}
