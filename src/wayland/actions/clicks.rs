//! What the pointer does.

use std::time::Duration;

use lokibar::sys::data::{self, Data, clips, net};
use lokibar::sys::tools::{Special, emoji};
use lokibar::sys::{apps::search, audio, spawn};
use lokibar::ui::panels::EMOJI_COLUMNS;
use lokibar::ui::{Action, MediaKey, NetAction, Panel, Quick, Session, Tab};
use lokibar_dbus::CloseReason;
use smithay_client_toolkit::shell::{WaylandSurface, wlr_layer::KeyboardInteractivity};

use super::super::App;
use super::drag::{Drag, SINK};

/// How long a volume set by hand outranks the sampled one.
pub const VOLUME_HOLD: Duration = Duration::from_millis(1500);

impl App {
    /// Opens a panel on one bar and closes everything else.
    pub fn open(&mut self, index: usize, panel: Option<Panel>) {
        self.model.query.clear();
        self.model.selected = 0;
        self.model.category = Default::default();
        self.model.month = 0;
        self.model.armed = None;
        self.model.picked = None;
        self.model.kill = None;
        let kb = &mut self.model.kb;
        (kb.capture, kb.typing, kb.armed) = (false, false, false);
        self.drag = None;
        for (i, bar) in self.bars.iter_mut().enumerate() {
            bar.view.open = panel.filter(|_| i == index);
            let keyboard = if bar.view.open.is_some() {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            };
            bar.layer.set_keyboard_interactivity(keyboard);
            bar.layer.commit();
        }
        self.load();
        self.redraw_all();
    }

    /// Opens the control center on a tab, or switches the open one.
    pub fn show(&mut self, index: usize, tab: Tab) {
        self.model.tab = tab;
        if self.bars[index].view.open == Some(Panel::Control) {
            self.model.armed = None;
            self.load();
            self.redraw_all();
        } else {
            self.open(index, Some(Panel::Control));
        }
    }

    pub fn focused_bar(&self) -> usize {
        let focused = self.state.monitors.iter().find(|m| m.focused);
        focused
            .and_then(|m| self.bars.iter().position(|b| b.monitor == m.name))
            .unwrap_or(0)
    }

    pub fn toggle_focused(&mut self, panel: Panel, tab: Option<Tab>) {
        self.refresh();
        let index = self.focused_bar();
        let open = self.bars.get(index).and_then(|b| b.view.open);
        let same = open == Some(panel) && tab.is_none_or(|t| t == self.model.tab);
        match tab {
            _ if same => self.open(index, None),
            Some(tab) => self.show(index, tab),
            None => self.open(index, Some(panel)),
        }
    }

    pub fn click(&mut self, index: usize, x: f32, y: f32) {
        let action = self.bars[index].view.hit(x, y);
        if !matches!(action, Some(Action::Session(_))) {
            self.model.armed = None;
        }
        if !matches!(action, Some(Action::Kill(_))) {
            self.model.kill = None;
        }
        match action {
            None => self.open(index, None),
            Some(Action::Toggle(panel)) => self.open(index, Some(panel)),
            Some(Action::Show(tab)) => self.show(index, tab),
            Some(Action::Workspace(id)) => {
                if let Err(e) = self.hypr.focus_workspace(id) {
                    eprintln!("lokibar: focus: {e}");
                }
            }
            Some(Action::Launch(found)) => self.launch(index, found),
            Some(Action::Volume { left, width }) => {
                self.drag = Some((index, Drag::Master { left, width }));
                self.slide(x);
            }
            Some(Action::Stream { at, left, width }) => {
                self.drag = Some((index, Drag::Stream { at, left, width }));
                self.slide(x);
            }
            Some(Action::MuteStream(at)) => self.mute_stream(at),
            Some(Action::Output(at)) => {
                if let Some(id) = self.model.sinks.get(at).map(|s| s.id) {
                    self.tasks.run(move || Data::Sinks(audio::set_default(id)));
                }
            }
            Some(Action::Turn) => {
                let frame = self.model.turn;
                self.drag = Some((index, Drag::Turn { from: x, frame }));
            }
            Some(Action::Kill(at)) => self.kill(at),
            Some(Action::Mute) => spawn("wpctl", &["set-mute", SINK, "toggle"]),
            Some(Action::Month(step)) => self.model.month += step,
            Some(Action::Session(session)) => self.session(index, session),
            Some(Action::Media(key)) => {
                if let Some(dbus) = &self.dbus {
                    match key {
                        MediaKey::Previous => dbus.previous(),
                        MediaKey::PlayPause => dbus.play_pause(),
                        MediaKey::Next => dbus.next(),
                    }
                }
            }
            Some(Action::Quick(quick)) => self.quick(index, quick),
            Some(Action::Net(action)) => self.network(action),
            Some(Action::Paste(at)) => self.paste(index, at),
            Some(Action::Emoji(at)) => self.emoji(index, at),
            Some(Action::EmojiTab(tab)) => self.emoji_tab(tab),
            Some(Action::Tone(tone)) => {
                self.model.tone = tone;
                emoji::save_tone(tone);
            }
            Some(Action::CancelTimer) => self.model.timer = None,
            Some(Action::Wallpaper(at)) => self.wallpaper(index, at),
            Some(Action::Measure) => {
                if !self.model.measuring {
                    self.model.measuring = true;
                    self.tasks.run(data::measure_headset);
                }
            }
            Some(Action::Tray(address)) => {
                if let Some(dbus) = &self.dbus {
                    dbus.tray_activate(&address, x as i32, y as i32);
                }
            }
            Some(Action::MenuItem(id)) => {
                if let (Some(dbus), Some((address, _))) = (&self.dbus, &self.model.menu) {
                    dbus.tray_menu_click(address, id);
                }
                self.open(index, None);
            }
            Some(Action::Dismiss(id)) => {
                // A click on the toast runs its default action, if it has one.
                let default = self
                    .model
                    .toast
                    .as_ref()
                    .is_some_and(|n| n.actions.iter().any(|a| a.key == "default"));
                if default && let Some(dbus) = &self.dbus {
                    dbus.invoke_notification(id, "default");
                    self.model.toast = None;
                } else {
                    self.dismiss(id, CloseReason::Dismissed);
                }
            }
            Some(Action::Forget(id)) => self.model.history.retain(|n| n.id != id),
            Some(Action::ClearHistory) => self.model.history.clear(),
            Some(Action::Quiet) => self.model.quiet = !self.model.quiet,
            Some(Action::Drawer) => {
                let view = &mut self.bars[index].view;
                view.tray_open = !view.tray_open;
            }
            Some(Action::Category(category)) => {
                self.model.category = category;
                self.model.selected = 0;
            }
            Some(Action::Kb(action)) => self.kb_action(action),
            Some(Action::Nothing) => {}
        }
        self.redraw_all();
    }

    /// The first click arms the button, the second closes the program.
    fn kill(&mut self, at: usize) {
        if self.model.kill != Some(at) {
            self.model.kill = Some(at);
            return;
        }
        self.model.kill = None;
        if at < self.model.system.top.len() {
            let program = self.model.system.top.remove(at);
            let pids: Vec<String> = program.pids.iter().map(u32::to_string).collect();
            let args: Vec<&str> = pids.iter().map(String::as_str).collect();
            spawn("kill", &args);
        }
    }

    /// Right click: the context menu of a tray icon.
    pub fn menu(&mut self, index: usize, x: f32, y: f32) {
        if let Some(Action::Paste(at)) = self.bars[index].view.hit(x, y) {
            self.pin(at);
        } else if self.bars[index].view.hit(x, y).is_none() {
            self.open(index, None);
        } else if let Some(Action::Tray(address)) = self.bars[index].view.hit(x, y)
            && let Some(dbus) = &self.dbus
        {
            dbus.tray_menu(&address);
            self.menu_bar = Some(index);
        }
    }

    pub fn scroll(&mut self, index: usize, down: bool) {
        let step = if down { 1 } else { -1 };
        match self.bars[index].view.open {
            Some(Panel::Launcher | Panel::Clipboard) => self.select(step),
            Some(Panel::Emoji) => self.select(step * EMOJI_COLUMNS as isize),
            Some(Panel::Wallpapers) => self.select(step * 4),
            Some(Panel::Keyboard) => self.kb_scroll(down),
            Some(Panel::Control) if self.model.tab == Tab::Day => {
                self.model.month += step as i32;
            }
            _ => {
                let step = if down { "2%-" } else { "2%+" };
                spawn("wpctl", &["set-volume", "-l", "1.0", SINK, step]);
            }
        }
        self.redraw_all();
    }

    fn session(&mut self, index: usize, session: Session) {
        // Everything but locking asks for a second click.
        if session != Session::Lock && self.model.armed != Some(session) {
            self.model.armed = Some(session);
            return;
        }
        self.open(index, None);
        match session {
            Session::Lock => spawn("loginctl", &["lock-session"]),
            Session::Logout => spawn("uwsm", &["stop"]),
            Session::Reboot => spawn("systemctl", &["reboot"]),
            Session::Poweroff => spawn("systemctl", &["poweroff"]),
        }
    }

    fn quick(&mut self, index: usize, quick: Quick) {
        match quick {
            Quick::Caffeine => {
                let on = !self.model.caffeine;
                self.model.caffeine = on;
                self.tasks.run(move || data::set_caffeine(on));
            }
            Quick::Wallpapers => self.open(index, Some(Panel::Wallpapers)),
            Quick::Keys => self.open(index, Some(Panel::Keys)),
            Quick::Screenshot => {
                self.open(index, None);
                spawn("screenshot", &["area"]);
            }
            Quick::Record => {
                self.open(index, None);
                spawn("record-toggle", &[]);
            }
        }
    }

    /// Changes the network and reads it back, off the main loop.
    fn network(&mut self, action: NetAction) {
        match action {
            NetAction::Pick(i) => {
                self.model.picked = (self.model.picked != Some(i)).then_some(i);
            }
            NetAction::Move(route) => {
                let picked = self.model.picked.take();
                if let Some(app) = picked.and_then(|i| self.model.net.apps.get(i)).cloned() {
                    self.tasks.run(move || {
                        net::move_app(&app, route);
                        Data::Net(net::load())
                    });
                }
            }
            NetAction::Backend(name) => self.tasks.run(move || {
                net::set_backend(name);
                Data::Net(net::load())
            }),
            NetAction::Warp => {
                let on = !self.model.net.warp;
                self.tasks.run(move || {
                    net::set_warp(on);
                    Data::Net(net::load())
                });
            }
            NetAction::Throne => net::open_throne(),
        }
    }

    pub fn launch(&mut self, index: usize, mut found: usize) {
        if let Some(special) = self.model.special() {
            if found == 0 {
                match special {
                    Special::Sum(value) => clips::copy(&value),
                    Special::Timer(minutes) => {
                        self.model.timer = Some(self.model.unix + i64::from(minutes) * 60);
                    }
                    Special::Keyboard => return self.open(index, Some(Panel::Keyboard)),
                }
                self.open(index, None);
                return;
            }
            found -= 1;
        }
        let Some(app) = search(&self.model.apps, &self.model.query, self.model.category)
            .get(found)
            .map(|a| (*a).clone())
        else {
            return;
        };
        let command = if app.terminal {
            format!("foot {}", app.exec)
        } else {
            app.exec
        };
        self.open(index, None);
        spawn("uwsm", &["app", "--", "sh", "-c", &command]);
    }
}
