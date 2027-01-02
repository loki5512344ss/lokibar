//! Background loaders: what to fetch for the panel on screen.

use std::time::{Duration, Instant};

use lokibar::sys::data::{self, Data, clips, lyrics, net, walls, weather};
use lokibar::sys::{audio, system};
use lokibar::ui::{Panel, Tab};
use smithay_client_toolkit::reexports::calloop::channel::Sender;

use super::super::App;

const WEATHER_AGE: Duration = Duration::from_secs(30 * 60);
const WEATHER_RETRY: Duration = Duration::from_secs(60);
const OSD: Duration = Duration::from_millis(1200);

pub struct Tasks {
    sender: Sender<Data>,
    /// A network or system reading is on its way.
    polling: bool,
    weather_asked: Option<Instant>,
}

impl Tasks {
    pub fn new(sender: Sender<Data>) -> Self {
        Self {
            sender,
            polling: false,
            weather_asked: None,
        }
    }

    /// Runs a blocking loader on its own thread.
    pub fn run(&self, load: impl FnOnce() -> Data + Send + 'static) {
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            // The bar is exiting when nobody listens.
            let _ = sender.send(load());
        });
    }
}

impl App {
    pub fn open_panel(&self) -> Option<Panel> {
        self.bars.iter().find_map(|b| b.view.open)
    }

    /// Loads what a freshly opened panel or tab shows.
    pub fn load(&mut self) {
        match self.open_panel() {
            Some(Panel::Clipboard) => self.tasks.run(|| Data::Clips(clips::load())),
            Some(Panel::Wallpapers) => self.tasks.run(|| Data::Walls(walls::load())),
            Some(Panel::Control) => match self.model.tab {
                Tab::Home => {
                    self.tasks.run(data::caffeine);
                    self.tasks.run(|| Data::Streams(audio::load()));
                }
                Tab::Media => {
                    self.tasks.run(data::headset);
                    self.tasks.run(|| Data::Sinks(audio::sinks()));
                    self.want_lyrics();
                }
                Tab::Day => self.want_weather(),
                Tab::Net | Tab::System => self.poll(),
            },
            Some(Panel::Keyboard) => self.kb_load(),
            _ => {}
        }
    }

    /// Once a second while something on screen changes by itself.
    pub fn poll(&mut self) {
        if self.open_panel() != Some(Panel::Control) {
            return;
        }
        match self.model.tab {
            Tab::Home => self.tasks.run(|| Data::Streams(audio::load())),
            Tab::Media => {
                self.tasks.run(|| Data::Sinks(audio::sinks()));
                if let Some(dbus) = &self.dbus {
                    dbus.position();
                }
            }
            Tab::Net if !self.tasks.polling => {
                self.tasks.polling = true;
                self.tasks.run(|| Data::Net(net::load()));
            }
            Tab::System if !self.tasks.polling => {
                self.tasks.polling = true;
                self.tasks.run(|| Data::System(system::load()));
            }
            Tab::Day => self.want_weather(),
            _ => {}
        }
    }

    fn want_weather(&mut self) {
        let wait = if self.model.weather.is_some() {
            WEATHER_AGE
        } else {
            WEATHER_RETRY
        };
        if self.tasks.weather_asked.is_none_or(|t| t.elapsed() > wait) {
            self.tasks.weather_asked = Some(Instant::now());
            self.tasks.run(|| Data::Weather(weather::load()));
        }
    }

    /// Fetches lyrics once per track, only while the media tab is shown.
    pub fn want_lyrics(&mut self) {
        let shown = self.open_panel() == Some(Panel::Control) && self.model.tab == Tab::Media;
        let Some(media) = self.model.media.clone().filter(|_| shown) else {
            return;
        };
        let key = format!("{}\n{}", media.artist, media.title);
        if self.model.lyrics.key == key {
            return;
        }
        self.model.position = 0;
        self.model.lyrics = lyrics::Lyrics {
            key: key.clone(),
            loading: true,
            ..Default::default()
        };
        self.tasks
            .run(move || Data::Lyrics(lyrics::load(key, &media.artist, &media.title)));
    }

    pub fn loaded(&mut self, data: Data) {
        match data {
            Data::Clips(clips) => self.model.clips = clips,
            Data::Walls(walls) => {
                let current = walls.iter().position(|w| w.current);
                self.model.selected = current.unwrap_or(0);
                self.model.walls = walls;
            }
            Data::Weather(weather) => self.model.weather = weather.or(self.model.weather.take()),
            // A slow answer for a track that is already over is dropped.
            Data::Lyrics(lyrics) if lyrics.key == self.model.lyrics.key => {
                self.model.lyrics = lyrics;
            }
            Data::Lyrics(_) => {}
            Data::Net(net) => {
                self.tasks.polling = false;
                self.model.picked = self.model.picked.filter(|&i| i < net.apps.len());
                self.model.net = net;
            }
            Data::System(system) => {
                self.tasks.polling = false;
                self.model.system = system;
            }
            Data::Headset(reading) => {
                self.model.headset = reading;
                self.model.measuring = false;
            }
            Data::Caffeine(on) => self.model.caffeine = on,
            Data::Osd(volume) => {
                self.model.stats.volume = volume;
                self.volume_held = Some(Instant::now());
                self.osd_until = Some(Instant::now() + OSD);
                self.model.osd = true;
            }
            // A slider being dragged outranks the reading.
            Data::Streams(streams) if self.drag.is_none() => self.model.streams = streams,
            Data::Streams(_) => {}
            Data::Sinks(sinks) => self.model.sinks = sinks,
            Data::Keyboard(loaded) => self.kb_loaded(loaded),
        }
        self.redraw_all();
    }
}
