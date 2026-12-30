//! D-Bus backends for lokibar: MPRIS media, StatusNotifierItem tray and a notification server.
//!
//! [`spawn`] connects to the session bus and runs all backends on one background thread. Events
//! arrive on the given [`std::sync::mpsc::Sender`]; after each one `on_wake` runs so the bar can
//! wake its event loop. [`Handle`] sends commands; they run on a second thread, so a slow peer
//! never blocks the caller. Dropping the last [`Handle`] closes the connection.

#![deny(missing_docs)]

mod icon;
mod mpris;
mod notify;
mod tray;
mod types;

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use zbus::{Connection, Variant};

pub use types::{
    Action, CloseReason, Event, Icon, Media, MenuItem, Notification, PlaybackStatus, Timeout,
    Toggle, TrayItem, TrayStatus, Urgency,
};

/// Error of [`spawn`]: the bus could not be reached.
pub type Error = zbus::Error;

/// Connects to the session bus and starts all backends.
///
/// # Errors
///
/// Returns an error if the session bus connection fails. Later failures arrive as
/// [`Event::Error`].
pub fn spawn(sender: Sender<Event>, on_wake: impl Fn() + Send + 'static) -> Result<Handle, Error> {
    start(zbus::block_on(Connection::session())?, sender, on_wake)
}

/// Like [`spawn`], but on the bus at `address`, such as a private test bus.
///
/// # Errors
///
/// Returns an error if the address is invalid or the connection fails.
pub fn spawn_at(
    address: &str,
    sender: Sender<Event>,
    on_wake: impl Fn() + Send + 'static,
) -> Result<Handle, Error> {
    let conn = zbus::block_on(zbus::connection::Builder::address(address).build())?;
    start(conn, sender, on_wake)
}

fn start(
    conn: Connection,
    sender: Sender<Event>,
    on_wake: impl Fn() + Send + 'static,
) -> Result<Handle, Error> {
    let shared = Arc::new(Shared {
        sink: Mutex::new((sender, Box::new(on_wake))),
        player: Mutex::new(None),
        tray: Mutex::new(HashMap::new()),
    });

    let (worker_conn, worker_shared) = (conn.clone(), shared.clone());
    thread::Builder::new()
        .name("lokibar-dbus".into())
        .spawn(move || zbus::block_on(run(worker_conn, worker_shared)))?;

    let (tx, rx) = mpsc::channel::<Command>();
    thread::Builder::new()
        .name("lokibar-dbus-cmd".into())
        .spawn(move || {
            while let Ok(cmd) = rx.recv() {
                if let Err(e) = zbus::block_on(execute(&conn, &shared, cmd)) {
                    shared.send(Event::Error(format!("command: {e}")));
                }
            }
            // Every handle is gone: stop the backends too.
            let _ = zbus::block_on(conn.close());
        })?;
    Ok(Handle { tx })
}

async fn run(conn: Connection, shared: Arc<Shared>) {
    let (m, t, n) = futures_util::future::join3(
        mpris::run(&conn, &shared),
        tray::run(&conn, &shared),
        notify::run(&conn, &shared),
    )
    .await;
    for (name, res) in [("mpris", m), ("tray", t), ("notifications", n)] {
        if let Err(e) = res {
            shared.send(Event::Error(format!("{name}: {e}")));
        }
    }
}

/// Sends commands to the backends. Cloning is cheap; the backends stop when the last one drops.
#[derive(Debug, Clone)]
pub struct Handle {
    tx: Sender<Command>,
}

#[derive(Debug)]
enum Command {
    Media(&'static str),
    Position,
    Activate(String, i32, i32),
    Menu(String),
    MenuClick(String, i32),
    Close(u32, CloseReason),
    Invoke(u32, String),
}

impl Handle {
    fn send(&self, cmd: Command) {
        // The command thread only stops after every handle is gone, so this cannot fail.
        let _ = self.tx.send(cmd);
    }

    /// Requests the playback position; it arrives as [`Event::Position`].
    pub fn position(&self) {
        self.send(Command::Position);
    }

    /// Toggles play and pause on the current player.
    pub fn play_pause(&self) {
        self.send(Command::Media("PlayPause"));
    }

    /// Skips to the next track on the current player.
    pub fn next(&self) {
        self.send(Command::Media("Next"));
    }

    /// Goes to the previous track on the current player.
    pub fn previous(&self) {
        self.send(Command::Media("Previous"));
    }

    /// Activates a tray item (left click) at screen position `x`, `y`.
    pub fn tray_activate(&self, address: &str, x: i32, y: i32) {
        self.send(Command::Activate(address.into(), x, y));
    }

    /// Requests the menu of a tray item; it arrives as [`Event::TrayMenu`].
    pub fn tray_menu(&self, address: &str) {
        self.send(Command::Menu(address.into()));
    }

    /// Clicks the menu entry `id` of a tray item.
    pub fn tray_menu_click(&self, address: &str, id: i32) {
        self.send(Command::MenuClick(address.into(), id));
    }

    /// Closes a notification shown by the bar and tells its sender why.
    pub fn close_notification(&self, id: u32, reason: CloseReason) {
        self.send(Command::Close(id, reason));
    }

    /// Invokes an action of a notification and closes it as dismissed.
    pub fn invoke_notification(&self, id: u32, key: &str) {
        self.send(Command::Invoke(id, key.into()));
    }
}

async fn execute(conn: &Connection, shared: &Shared, cmd: Command) -> zbus::Result<()> {
    match cmd {
        Command::Media(method) => mpris::command(conn, shared, method).await,
        Command::Position => mpris::position(conn, shared).await,
        Command::Activate(addr, x, y) => tray::activate(conn, shared, &addr, x, y).await,
        Command::Menu(addr) => tray::menu(conn, shared, &addr).await,
        Command::MenuClick(addr, id) => tray::menu_click(conn, shared, &addr, id).await,
        Command::Close(id, reason) => notify::close(conn, id, reason).await,
        Command::Invoke(id, key) => notify::invoke(conn, id, &key).await,
    }
}

type Sink = (Sender<Event>, Box<dyn Fn() + Send>);

/// State shared by the backend thread, the command thread and zbus's own threads.
pub(crate) struct Shared {
    sink: Mutex<Sink>,
    /// Bus name of the current MPRIS player.
    pub(crate) player: Mutex<Option<String>>,
    /// Tray items by address.
    pub(crate) tray: Mutex<HashMap<String, tray::ItemRef>>,
}

impl Shared {
    /// Delivers an event and wakes the bar; a closed receiver is ignored.
    pub(crate) fn send(&self, event: Event) {
        let sink = lock(&self.sink);
        if sink.0.send(event).is_ok() {
            (sink.1)();
        }
    }
}

/// Locks a mutex, ignoring poisoning: the data stays usable after a panic elsewhere.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Unwraps nested `v` layers.
pub(crate) fn plain<'a, 'b>(v: &'b Variant<'a>) -> &'b Variant<'a> {
    match v {
        Variant::Variant(inner) => plain(inner),
        other => other,
    }
}

/// A string or object path value.
pub(crate) fn string(v: &Variant<'_>) -> Option<String> {
    match plain(v) {
        Variant::Str(s) => Some(s.to_string()),
        Variant::ObjectPath(p) => Some(p.to_string()),
        _ => None,
    }
}

/// An integer value of any width that fits `i64`.
pub(crate) fn int(v: &Variant<'_>) -> Option<i64> {
    Some(match plain(v) {
        Variant::U8(n) => (*n).into(),
        Variant::I16(n) => (*n).into(),
        Variant::U16(n) => (*n).into(),
        Variant::I32(n) => (*n).into(),
        Variant::U32(n) => (*n).into(),
        Variant::I64(n) => *n,
        Variant::Bool(b) => (*b).into(),
        _ => return None,
    })
}

/// Elements of an array value.
pub(crate) fn items<'a, 'b>(v: &'b Variant<'a>) -> &'b [Variant<'a>] {
    match plain(v) {
        Variant::Array(a) => a.inner(),
        _ => &[],
    }
}

/// Bytes of an `ay` value.
pub(crate) fn bytes(v: &Variant<'_>) -> Vec<u8> {
    items(v)
        .iter()
        .filter_map(|b| match b {
            Variant::U8(b) => Some(*b),
            _ => None,
        })
        .collect()
}
