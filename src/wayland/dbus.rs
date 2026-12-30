//! Events from the D-Bus backends.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use lokibar::ui::Panel;
use lokibar_dbus::{CloseReason, Event, Timeout, Urgency};

use super::App;

const TOAST: Duration = Duration::from_secs(5);
const HISTORY: usize = 30;

impl App {
    pub fn drain_dbus(&mut self, events: &Receiver<Event>) {
        for event in events.try_iter() {
            match event {
                Event::Media(media) => {
                    self.model.media = media;
                    self.want_lyrics();
                }
                Event::Position(us) => self.model.position = us,
                Event::TrayItem(item) => {
                    let tray = &mut self.model.tray;
                    match tray.iter_mut().find(|i| i.address == item.address) {
                        Some(old) => *old = item,
                        None => tray.push(item),
                    }
                }
                Event::TrayItemRemoved(address) => {
                    self.model.tray.retain(|i| i.address != address);
                }
                Event::TrayMenu { address, items } => {
                    let index = self.menu_bar.unwrap_or_else(|| self.focused_bar());
                    self.model.menu = Some((address, items));
                    self.open(index, Some(Panel::Menu));
                }
                Event::Notification(note) => {
                    let history = &mut self.model.history;
                    history.retain(|n| n.id != note.id);
                    history.insert(0, note.clone());
                    history.truncate(HISTORY);
                    if self.model.quiet && note.urgency != Urgency::Critical {
                        continue;
                    }
                    self.toast_until = match note.timeout {
                        Timeout::After(time) => Some(Instant::now() + time),
                        Timeout::Never => None,
                        Timeout::Default if note.urgency == Urgency::Critical => None,
                        Timeout::Default => Some(Instant::now() + TOAST),
                    };
                    self.kb_flash(&note.app_name);
                    self.model.toast = Some(note);
                }
                Event::NotificationClosed(id) => {
                    if self.model.toast.as_ref().is_some_and(|n| n.id == id) {
                        self.model.toast = None;
                    }
                }
                Event::Error(e) => eprintln!("lokibar: dbus: {e}"),
                _ => {}
            }
        }
        self.redraw_all();
    }

    pub fn dismiss(&mut self, id: u32, reason: CloseReason) {
        self.model.toast = None;
        self.toast_until = None;
        if let Some(dbus) = &self.dbus {
            dbus.close_notification(id, reason);
        }
    }

    pub fn expire_toast(&mut self) {
        let expired = self.toast_until.is_some_and(|t| Instant::now() >= t);
        if expired && let Some(id) = self.model.toast.as_ref().map(|n| n.id) {
            self.dismiss(id, CloseReason::Expired);
            self.redraw_all();
        }
    }
}
