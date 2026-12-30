//! A private dbus-daemon per test, so the user's session bus is never touched.

#![allow(dead_code)]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lokibar_dbus::{Event, Handle};
use zbus::Connection;

pub struct Bus {
    child: Child,
    pub address: String,
}

impl Bus {
    pub fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start dbus-daemon");
        let mut line = String::new();
        BufReader::new(child.stdout.take().expect("stdout"))
            .read_line(&mut line)
            .expect("read address");
        Self {
            child,
            address: line.trim().to_owned(),
        }
    }

    pub fn connect(&self) -> Connection {
        zbus::block_on(zbus::connection::Builder::address(self.address.as_str()).build())
            .expect("connect")
    }

    pub fn spawn(&self) -> (Handle, Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let handle = lokibar_dbus::spawn_at(&self.address, tx, || {}).expect("spawn");
        (handle, rx)
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Waits for the first event `f` accepts, failing after five seconds.
pub fn wait<T>(rx: &Receiver<Event>, mut f: impl FnMut(Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let event = rx.recv_timeout(left).expect("timed out waiting for event");
        if let Event::Error(e) = &event {
            panic!("backend error: {e}");
        }
        if let Some(v) = f(event) {
            return v;
        }
    }
}

/// Polls `f` until it returns true, failing after five seconds.
pub fn until(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "condition not reached");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Unique name of the owner of `name`, if any.
pub fn owner(conn: &Connection, name: &str) -> Option<String> {
    zbus::block_on(async {
        let dbus = zbus::fdo::DBusProxy::new(conn).await.ok()?;
        let owner = dbus.get_name_owner(name.try_into().ok()?).await.ok()?;
        Some(owner.to_string())
    })
}
