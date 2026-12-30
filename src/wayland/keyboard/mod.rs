//! The AK820 panel: clicks, device results, the wallpaper colour and the preview.

mod input;

use std::time::{Duration, Instant};

use lokibar::sys::data::Data;
use lokibar::sys::kb::{Event, Fault, Loaded, Page, Part, Worker, media};
use lokibar::ui::Panel;
use lokibar::ui::panels::{KbAction, PICTURE_COLUMNS, PICTURE_ROWS, choice};
use smithay_client_toolkit::reexports::calloop::{
    LoopHandle,
    channel::Sender,
    timer::{TimeoutAction, Timer},
};

use super::App;

/// The accent must hold still this long before the keyboard follows it.
const FOLLOW_WAIT: Duration = Duration::from_secs(3);
const FRAME_TICK: Duration = Duration::from_millis(20);
const NIGHT_RETRY: Duration = Duration::from_secs(60);
/// Notifications closer together than this flash once.
const FLASH_GAP: Duration = Duration::from_secs(3);

pub struct Kb {
    worker: Worker,
    handle: LoopHandle<'static, App>,
    /// Accent seen last and since when.
    seen: Option<([u8; 3], Instant)>,
    /// Accent the keyboard failed to take; not retried until it changes.
    refused: Option<[u8; 3]>,
    /// Accent of the follow write in flight.
    following: Option<[u8; 3]>,
    /// Modifier bits held while capturing.
    held: u8,
    /// A modifier pressed with nothing else yet.
    lone: Option<u8>,
    animating: bool,
    started: Instant,
    /// No night write before this, after one failed.
    night_wait: Option<Instant>,
    flashed: Option<Instant>,
}

impl Kb {
    pub fn new(sender: Sender<Data>, handle: LoopHandle<'static, App>) -> Self {
        let worker = Worker::spawn(move |event| {
            // The bar is exiting when nobody listens.
            let _ = sender.send(Data::Keyboard(Loaded::Device(event)));
        });
        Self {
            worker,
            handle,
            seen: None,
            refused: None,
            following: None,
            held: 0,
            lone: None,
            animating: false,
            started: Instant::now(),
            night_wait: None,
            flashed: None,
        }
    }

    fn send(&self, job: lokibar::sys::kb::Job) {
        if !self.worker.send(job) {
            eprintln!("lokibar: keyboard worker is gone");
        }
    }
}

impl App {
    fn kb_apply(&mut self, action: KbAction) {
        let accent = self.theme.accent;
        let kb = &mut self.model.kb;
        if action != KbAction::Reset {
            kb.armed = false;
        }
        if !matches!(action, KbAction::Field | KbAction::Macro) {
            kb.typing = false;
        }
        match action {
            KbAction::Page(page) => {
                kb.page = page;
                kb.capture = false;
                self.kb_load();
            }
            KbAction::Key(index) => kb.press(index, accent),
            KbAction::Write => {
                if let Some(job) = kb.job(kb.page, accent) {
                    self.kb.send(job);
                }
            }
            KbAction::Effect(code) => kb.effect(code),
            KbAction::Swatch(at) => kb.swatch(at, accent),
            KbAction::Rainbow => kb.rainbow(),
            KbAction::Follow => kb.follow(accent),
            KbAction::Brightness(level) => kb.draft.light.brightness = level,
            KbAction::Speed(level) => kb.draft.light.speed = level,
            KbAction::Direction(code) => kb.draft.light.direction = code,
            KbAction::Tool(tool) => kb.tool = tool,
            KbAction::Fill => kb.fill(accent),
            KbAction::Layer(layer) => {
                kb.layer = layer;
                kb.capture = false;
            }
            KbAction::Capture => {
                kb.capture = !kb.capture;
                (self.kb.held, self.kb.lone) = (0, None);
            }
            KbAction::Bind(at) => {
                if let Some(bind) = choice(at) {
                    kb.bind(bind);
                }
            }
            KbAction::Field => {
                kb.typing = true;
                kb.capture = false;
            }
            KbAction::Macro => {
                if let Some(bind) = kb.macro_text() {
                    kb.bind(Some(bind));
                    kb.typing = false;
                }
            }
            KbAction::Reset => kb.reset_keys(),
            KbAction::Sleep(minutes) => kb.draft.system.sleep = minutes,
            KbAction::Response(level) => kb.draft.system.response = level,
            KbAction::FnToggle(on) => kb.draft.system.fn_toggle = on,
            KbAction::Lock(which) => {
                let system = &mut kb.draft.system;
                let lock = match which {
                    0 => &mut system.block_win,
                    1 => &mut system.block_alt_f4,
                    _ => &mut system.block_alt_tab,
                };
                *lock = !*lock;
            }
            KbAction::Clock => {
                if let Some(job) = kb.clock() {
                    self.kb.send(job);
                }
            }
            KbAction::Picture(at) => self.kb_preview(at),
            KbAction::Night => kb.toggle_night(),
            KbAction::NightShift(back, minutes) => kb.shift_night(back, minutes),
            KbAction::Flash => kb.toggle_flash(),
        }
    }

    /// Decodes a picture off the main loop, exactly as it would be sent.
    fn kb_preview(&mut self, at: usize) {
        let kb = &mut self.model.kb;
        let Some(path) = kb.pictures.get(at).map(|p| p.path.clone()) else {
            return;
        };
        kb.decoding = Some(at);
        kb.preview = None;
        self.tasks.run(move || {
            let preview = media::preview(&path).map_err(|e| {
                eprintln!("lokibar: {}: {e}", path.display());
                Fault::of(&e)
            });
            Data::Keyboard(Loaded::Preview(at, preview))
        });
    }

    /// Loads what the open page shows.
    pub fn kb_load(&mut self) {
        let kb = &self.model.kb;
        if self.open_panel() != Some(Panel::Keyboard) || kb.page != Page::Screen {
            return;
        }
        if kb.pictures.is_empty() {
            self.tasks
                .run(|| Data::Keyboard(Loaded::Pictures(media::list())));
        }
        self.kb_animate_start();
    }

    pub fn kb_loaded(&mut self, loaded: Loaded) {
        let kb = &mut self.model.kb;
        match loaded {
            Loaded::Pictures(pictures) => kb.pictures = pictures,
            Loaded::Preview(at, result) if kb.decoding == Some(at) => {
                kb.decoding = None;
                match result {
                    Ok(preview) => {
                        kb.preview = Some(preview);
                        kb.frame = 0;
                        self.kb_animate_start();
                    }
                    Err(fault) => kb.fail(fault),
                }
            }
            Loaded::Preview(..) => {}
            Loaded::Device(event) => {
                match event {
                    Event::Failed(Part::Follow, _) => self.kb.refused = self.kb.following,
                    Event::Failed(Part::Night(_), _) => {
                        self.kb.night_wait = Some(Instant::now() + NIGHT_RETRY);
                    }
                    _ => {}
                }
                if matches!(event, Event::Done(_) | Event::Failed(..)) {
                    self.kb.following = None;
                }
                if kb.event(event) {
                    kb.saved.save();
                }
            }
        }
    }

    /// Once a second: follows the wallpaper accent and clears old results.
    pub fn kb_tick(&mut self) -> bool {
        let accent = self.theme.accent;
        let now = Instant::now();
        if self.kb.seen.is_none_or(|(a, _)| a != accent) {
            self.kb.seen = Some((accent, now));
        }
        let still = self.kb.seen.is_some_and(|(_, t)| now - t >= FOLLOW_WAIT);
        if still
            && self.kb.refused != Some(accent)
            && let Some(job) = self.model.kb.follow_job(accent)
        {
            self.kb.following = Some(accent);
            self.kb.send(job);
        }
        if self.kb.night_wait.is_none_or(|t| now >= t)
            && let Some(job) = self.model.kb.night_job(minute_of_day())
        {
            self.kb.night_wait = None;
            self.kb.send(job);
        }
        self.kb_store();
        let kb = &mut self.model.kb;
        let expired = kb.note.is_some_and(|(_, until)| now >= until);
        if expired {
            kb.note = None;
        }
        expired
    }

    pub fn kb_scroll(&mut self, down: bool) {
        let kb = &mut self.model.kb;
        if kb.page != Page::Screen {
            return;
        }
        let rows = kb.pictures.len().div_ceil(PICTURE_COLUMNS);
        let last = rows.saturating_sub(PICTURE_ROWS);
        kb.scroll = if down {
            (kb.scroll + 1).min(last)
        } else {
            kb.scroll.saturating_sub(1)
        };
    }

    /// Plays an animated preview while the screen page is open.
    fn kb_animate_start(&mut self) {
        let many = self
            .model
            .kb
            .preview
            .as_ref()
            .is_some_and(|p| p.pictures.len() > 1);
        if self.kb.animating || !many {
            return;
        }
        self.kb.animating = true;
        self.kb.started = Instant::now();
        let timer = Timer::from_duration(FRAME_TICK);
        let added = self.kb.handle.insert_source(timer, |_, _, app| {
            if app.kb_animate() {
                TimeoutAction::ToDuration(FRAME_TICK)
            } else {
                app.kb.animating = false;
                TimeoutAction::Drop
            }
        });
        if let Err(e) = added {
            eprintln!("lokibar: preview timer: {e}");
            self.kb.animating = false;
        }
    }

    fn kb_animate(&mut self) -> bool {
        let kb = &self.model.kb;
        let shown = self.open_panel() == Some(Panel::Keyboard) && kb.page == Page::Screen;
        let Some(preview) = kb
            .preview
            .as_ref()
            .filter(|p| shown && p.pictures.len() > 1)
        else {
            return false;
        };
        let frame = preview.frame_at(self.kb.started.elapsed().as_millis());
        if frame != kb.frame {
            self.model.kb.frame = frame;
            if let Some(index) = self.bars.iter().position(|b| b.view.open.is_some()) {
                self.redraw(index);
            }
        }
        true
    }
}

impl App {
    pub fn kb_action(&mut self, action: KbAction) {
        self.kb_apply(action);
        self.kb_store();
    }

    /// Sends a wave over the backlight for a notification.
    pub fn kb_flash(&mut self, app: &str) {
        let recent = self.kb.flashed.is_some_and(|t| t.elapsed() < FLASH_GAP);
        if recent || self.model.quiet {
            return;
        }
        if let Some(job) = self.model.kb.flash_job(lokibar::sys::kb::app_color(app)) {
            self.kb.flashed = Some(Instant::now());
            self.kb.send(job);
        }
    }

    /// Stores settings changed without a write.
    fn kb_store(&mut self) {
        if self.model.kb.take_changed() {
            self.model.kb.saved.save();
        }
    }
}

fn minute_of_day() -> u16 {
    let now = jiff::ZonedDateTime::now();
    u16::try_from(i32::from(now.hour()) * 60 + i32::from(now.minute())).unwrap_or(0)
}
