mod actions;
mod bar;
mod dbus;
mod handlers;
mod keyboard;

use std::error::Error;
use std::io::{ErrorKind, Read};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lokibar::hypr::{Hypr, State, is_workspace_event};
use lokibar::sys::{
    apps,
    data::Data,
    kb::{Board, Saved},
    socket_path, spawn,
    stats::{self, Stats},
    tools::{emoji, pins},
};
use lokibar::ui::{Model, Panel, canvas::Text, theme::Theme};
use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    reexports::{
        calloop::{
            EventLoop, Interest, Mode, PostAction,
            channel::{self, Event as ChannelEvent},
            generic::Generic,
            ping::make_ping,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::RegistryState,
    seat::SeatState,
    shell::wlr_layer::LayerShell,
    shm::Shm,
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_pointer},
};

use actions::{Drag, Tasks, VOLUME_HOLD};
use bar::Bar;

pub struct App {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    qh: QueueHandle<App>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    bars: Vec<Bar>,
    hypr: Hypr,
    state: State,
    pending: Vec<u8>,
    model: Model,
    text: Text,
    theme: Theme,
    dbus: Option<lokibar_dbus::Handle>,
    toast_until: Option<Instant>,
    /// Monitor whose tray icon asked for its menu.
    menu_bar: Option<usize>,
    tasks: Tasks,
    /// What the held button moves, and on which bar.
    drag: Option<(usize, Drag)>,
    volume_held: Option<Instant>,
    osd_until: Option<Instant>,
    kb: keyboard::Kb,
    exit: bool,
}

impl App {
    fn redraw_all(&mut self) {
        for i in 0..self.bars.len() {
            self.redraw(i);
        }
    }

    fn refresh(&mut self) {
        match self.hypr.state() {
            Ok(state) => self.state = state,
            Err(e) => eprintln!("lokibar: hyprland state: {e}"),
        }
        for bar in &mut self.bars {
            bar.sync(&self.state);
        }
    }

    fn update_clock(&mut self) {
        let now = jiff::ZonedDateTime::now();
        self.model.clock = now.strftime("%H:%M").to_string();
        self.model.date = now.strftime("%d.%m.%Y").to_string();
        self.model.unix = now.timestamp().as_second();
        self.model.today = (now.year(), now.month(), now.day());
    }

    fn tick(&mut self) {
        self.expire_toast();
        let before = (self.model.clock.clone(), self.theme);
        self.update_clock();
        self.expire();
        self.poll();
        self.theme = Theme::load();
        let expired = self.kb_tick();
        if expired || self.model.timer.is_some() || before != (self.model.clock.clone(), self.theme)
        {
            self.redraw_all();
        }
    }

    /// Ends the volume popup and the countdown when their time comes.
    fn expire(&mut self) {
        if self.osd_until.is_some_and(|t| Instant::now() >= t) {
            self.osd_until = None;
            self.model.osd = false;
            self.redraw_all();
        }
        if self.model.timer.is_some_and(|end| self.model.unix >= end) {
            self.model.timer = None;
            timer_done();
            self.redraw_all();
        }
    }

    fn set_stats(&mut self, mut stats: Stats) {
        if self.volume_held.is_some_and(|t| t.elapsed() < VOLUME_HOLD) {
            stats.volume = self.model.stats.volume;
        }
        if stats != self.model.stats {
            self.model.stats = stats;
            self.redraw_all();
        }
    }

    fn read_events(&mut self, mut socket: &UnixStream) -> std::io::Result<PostAction> {
        let mut data = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            match socket.read(&mut chunk) {
                Ok(0) => {
                    self.exit = true;
                    return Ok(PostAction::Remove);
                }
                Ok(n) => data.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        // An event may be split between reads: only whole lines are parsed.
        self.pending.extend_from_slice(&data);
        if let Some(end) = self.pending.iter().rposition(|&b| b == b'\n') {
            let lines: Vec<u8> = self.pending.drain(..=end).collect();
            if is_workspace_event(&String::from_utf8_lossy(&lines)) {
                self.refresh();
                self.redraw_all();
            }
        }
        Ok(PostAction::Continue)
    }

    /// One command per connection from `lokibar toggle <panel>`.
    /// A bad client is logged, never fatal.
    fn accept(&mut self, listener: &UnixListener) {
        match read_command(listener) {
            Ok(command) => {
                if command.trim() == "osd" {
                    self.tasks.run(|| Data::Osd(stats::volume()));
                } else if let Some((panel, tab)) = Panel::parse(command.trim()) {
                    self.toggle_focused(panel, tab);
                }
            }
            Err(e) => eprintln!("lokibar: control socket: {e}"),
        }
    }
}

fn timer_done() {
    spawn(
        "notify-send",
        &["-u", "critical", "-a", "lokibar", "Таймер", "Время вышло"],
    );
    let sound = "/run/current-system/sw/share/sounds/freedesktop/stereo/complete.oga";
    let home = "/etc/profiles/per-user/loki/share/sounds/freedesktop/stereo/complete.oga";
    let file = [home, sound]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists());
    if let Some(file) = file {
        spawn("pw-play", &[file]);
    }
}

fn read_command(listener: &UnixListener) -> std::io::Result<String> {
    let (stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut command = Vec::new();
    stream.take(32).read_to_end(&mut command)?;
    Ok(String::from_utf8_lossy(&command).into_owned())
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let hypr = Hypr::from_env()?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh: QueueHandle<App> = queue.handle();
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let handle = event_loop.handle();

    let path = socket_path()?;
    if UnixStream::connect(&path).is_ok() {
        return Err("lokibar is already running".into());
    }
    // A socket left by a previous run cannot be bound again.
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;

    let (loads, loaded) = channel::channel();
    let kb = keyboard::Kb::new(loads.clone(), handle.clone());
    let events = hypr.events()?;
    let state = hypr.state()?;
    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        layer_shell: LayerShell::bind(&globals, &qh)?,
        shm: Shm::bind(&globals, &qh)?,
        qh: qh.clone(),
        pointer: None,
        keyboard: None,
        bars: Vec::new(),
        hypr,
        state,
        pending: Vec::new(),
        model: Model {
            apps: apps::load(),
            tone: emoji::load_tone(),
            recent: emoji::load_recent(),
            pins: pins::load(),
            emoji_tab: 1,
            kb: Board::new(Saved::load()),
            ..Model::default()
        },
        text: Text::default(),
        theme: Theme::load(),
        dbus: None,
        toast_until: None,
        menu_bar: None,
        tasks: Tasks::new(loads),
        drag: None,
        volume_held: None,
        osd_until: None,
        kb,
        exit: false,
    };
    app.tick();

    let (sender, notices) = mpsc::channel();
    let (ping, pings) = make_ping()?;
    match lokibar_dbus::spawn(sender, move || ping.ping()) {
        Ok(dbus) => app.dbus = Some(dbus),
        Err(e) => eprintln!("lokibar: dbus: {e}"),
    }
    handle.insert_source(pings, move |_, _, app| app.drain_dbus(&notices))?;

    WaylandSource::new(conn, queue).insert(handle.clone())?;
    handle.insert_source(
        Generic::new(events, Interest::READ, Mode::Level),
        |_, socket, app| app.read_events(socket),
    )?;
    handle.insert_source(
        Generic::new(listener, Interest::READ, Mode::Level),
        |_, listener, app| {
            app.accept(listener);
            Ok(PostAction::Continue)
        },
    )?;
    handle.insert_source(loaded, |event, _, app| {
        if let ChannelEvent::Msg(data) = event {
            app.loaded(data);
        }
    })?;
    let (readings, stats) = channel::channel();
    stats::watch(move |sample| readings.send(sample).is_ok())?;
    handle.insert_source(stats, |event, _, app| {
        if let ChannelEvent::Msg(sample) = event {
            app.set_stats(sample);
        }
    })?;
    let second = Duration::from_secs(1);
    handle.insert_source(Timer::from_duration(second), move |_, _, app| {
        app.tick();
        TimeoutAction::ToDuration(second)
    })?;

    while !app.exit {
        event_loop.dispatch(None, &mut app)?;
    }
    std::fs::remove_file(path)?;
    Ok(())
}
