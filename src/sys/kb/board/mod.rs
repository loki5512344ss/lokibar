//! State of the keyboard panel: the draft being edited next to what was written.

use std::time::{Duration, Instant};

use ak820::{Layer, layout};

use super::media::{Picture, Preview};
use super::saved::{Bind, Saved};
use super::worker::{Event, Fault, Job, Part};
use super::{Page, SWATCHES, Tool};

mod auto;

pub use auto::NIGHT_STEP;

/// How long a result stays in the panel.
const NOTE: Duration = Duration::from_secs(4);

/// The last result, shown for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    Done(Part),
    Failed(Fault),
}

pub struct Board {
    /// What the keyboard holds.
    pub saved: Saved,
    /// What the panel shows and the next write sends.
    pub draft: Saved,
    pub page: Page,
    /// Key picked on the drawing.
    pub key: Option<u8>,
    pub layer: Layer,
    pub tool: Tool,
    /// The next key pressed becomes the binding.
    pub capture: bool,
    /// Typing goes into the macro field.
    pub typing: bool,
    pub text: String,
    /// The factory reset waits for a second click.
    pub armed: bool,
    /// Part being written now.
    pub busy: Option<Part>,
    pub progress: Option<(usize, usize)>,
    pub note: Option<(Note, Instant)>,
    pub pictures: Vec<Picture>,
    /// First shown row of pictures.
    pub scroll: usize,
    pub preview: Option<Preview>,
    /// Picture whose preview is being decoded.
    pub decoding: Option<usize>,
    pub frame: usize,
    /// Snapshot of the draft the running job came from.
    sent: Option<Saved>,
    /// `saved` changed without a write and wants storing.
    changed: bool,
}

impl Default for Board {
    fn default() -> Self {
        Self::new(Saved::default())
    }
}

impl Board {
    pub fn new(saved: Saved) -> Self {
        Self {
            draft: saved.clone(),
            saved,
            page: Page::Light,
            key: None,
            layer: Layer::Normal,
            tool: Tool::Brush,
            capture: false,
            typing: false,
            text: String::new(),
            armed: false,
            busy: None,
            progress: None,
            note: None,
            pictures: Vec::new(),
            scroll: 0,
            preview: None,
            decoding: None,
            frame: 0,
            sent: None,
            changed: false,
        }
    }

    /// Colour of the effect and of the brush.
    pub fn color(&self, accent: [u8; 3]) -> [u8; 3] {
        if self.draft.follow {
            accent
        } else {
            self.draft.light.color
        }
    }

    /// Whether the page has something to write.
    pub fn dirty(&self, page: Page) -> bool {
        let (d, s) = (&self.draft, &self.saved);
        match page {
            Page::Light => {
                (&d.light, &d.paint, d.custom, d.follow) != (&s.light, &s.paint, s.custom, s.follow)
            }
            Page::Keys => d.keys != s.keys,
            Page::Screen => self
                .preview
                .as_ref()
                .is_some_and(|p| s.screen.as_ref() != Some(&p.path)),
            Page::Setup => d.system != s.system,
        }
    }

    pub fn fail(&mut self, fault: Fault) {
        self.note = Some((Note::Failed(fault), Instant::now() + NOTE));
    }

    pub fn note(&self, now: Instant) -> Option<Note> {
        self.note.filter(|(_, at)| now < *at).map(|(n, _)| n)
    }

    pub fn effect(&mut self, code: u8) {
        self.draft.light.effect = code;
        self.draft.custom = false;
    }

    /// Swatch 0 is the accent; any other turns following off.
    pub fn swatch(&mut self, at: usize, accent: [u8; 3]) {
        let light = &mut self.draft.light;
        light.rainbow = false;
        light.color = if at == 0 {
            accent
        } else {
            SWATCHES.get(at - 1).copied().unwrap_or(accent)
        };
        if at != 0 {
            self.draft.follow = false;
        }
    }

    pub fn rainbow(&mut self) {
        let light = &mut self.draft.light;
        light.rainbow = light.effect().caps().rainbow && !light.rainbow;
        if light.rainbow {
            self.draft.follow = false;
        }
    }

    pub fn follow(&mut self, accent: [u8; 3]) {
        let on = !self.draft.follow;
        self.draft.follow = on;
        if on {
            self.draft.light.color = accent;
            self.draft.light.rainbow = false;
            self.draft.custom = false;
        }
    }

    /// Every key in the current colour.
    pub fn fill(&mut self, accent: [u8; 3]) {
        let color = self.color(accent);
        self.draft.paint = layout::keys().iter().map(|k| (k.index, color)).collect();
        self.draft.custom = true;
    }

    /// A click on the drawing.
    pub fn press(&mut self, index: u8, accent: [u8; 3]) {
        if self.page == Page::Light {
            if self.tool == Tool::Brush {
                let color = self.color(accent);
                self.draft.paint.insert(index, color);
            } else {
                self.draft.paint.remove(&index);
            }
            self.draft.custom = true;
            return;
        }
        self.key = Some(index);
        self.capture = false;
        self.typing = false;
    }

    /// Whether the picked key may change on the current layer.
    pub fn editable(&self, index: u8) -> bool {
        let key = layout::key(index);
        key.is_some_and(|k| k.index != layout::FN_INDEX)
            && (self.layer == Layer::Normal || key.is_some_and(|k| k.fn_layer_allowed()))
    }

    /// Binds the picked key; `None` gives it back its factory meaning.
    pub fn bind(&mut self, bind: Option<Bind>) {
        let Some(index) = self.key.filter(|&i| self.editable(i)) else {
            return;
        };
        let map = self.draft.keys.layer_mut(self.layer);
        match bind {
            Some(bind) => map.insert(index, bind),
            None => map.remove(&index),
        };
        self.capture = false;
    }

    /// The typed text, if a macro can type every character of it.
    pub fn macro_text(&self) -> Option<Bind> {
        let text = self.text.trim_end_matches('\n');
        (!text.is_empty() && ak820::Macro::text(text).is_ok()).then(|| Bind::Text(text.to_owned()))
    }

    /// The first click arms, the second clears both layers.
    pub fn reset_keys(&mut self) {
        if self.armed {
            self.draft.keys = Default::default();
            self.armed = false;
        } else {
            self.armed = true;
        }
    }

    /// The write for a page; nothing while another one runs.
    pub fn job(&mut self, page: Page, accent: [u8; 3]) -> Option<Job> {
        if self.busy.is_some() || !self.dirty(page) {
            return None;
        }
        let mut sent = self.draft.clone();
        let job = match page {
            Page::Light if sent.custom => {
                Job::Paint(sent.paint_list(), sent.light.brightness.min(5), Part::Light)
            }
            Page::Light => {
                let color = self.color(accent);
                sent.light.color = color;
                sent.applied = sent.follow.then_some(color);
                Job::Lighting(sent.light.lighting(color), Part::Light)
            }
            Page::Keys => match sent.keys.keymap() {
                Ok(map) => Job::Keys(map),
                Err(e) => {
                    eprintln!("lokibar: keyboard: {e}");
                    self.fail(Fault::Failed);
                    return None;
                }
            },
            Page::Screen => {
                let preview = self.preview.as_ref()?;
                sent.screen = Some(preview.path.clone());
                Job::Screen(preview.frames.clone())
            }
            Page::Setup => Job::System(sent.system.settings()),
        };
        if self.saved.dark && page == Page::Light {
            // The light is out: keep the setting for the morning.
            self.sent = Some(sent);
            self.event(Event::Done(Part::Light));
            self.changed = true;
            return None;
        }
        self.start(sent, job.part());
        Some(job)
    }

    pub fn clock(&mut self) -> Option<Job> {
        if self.busy.is_some() {
            return None;
        }
        self.start(self.draft.clone(), Part::Clock);
        Some(Job::Clock)
    }

    fn start(&mut self, sent: Saved, part: Part) {
        self.sent = Some(sent);
        self.busy = Some(part);
        self.progress = None;
        self.note = None;
    }

    /// Takes a worker event; true when the saved state changed.
    pub fn event(&mut self, event: Event) -> bool {
        if let Event::Done(Part::Flash) | Event::Failed(Part::Flash, _) = event {
            return false;
        }
        let (part, note) = match event {
            Event::Progress(done, total) => {
                self.progress = Some((done, total));
                return false;
            }
            Event::Done(part) => (part, Note::Done(part)),
            Event::Failed(part, fault) => (part, Note::Failed(fault)),
        };
        self.busy = None;
        self.progress = None;
        let sent = self.sent.take();
        // A colour change in the background is no news to show.
        let quiet = matches!(part, Part::Follow | Part::Night(_));
        if !quiet || matches!((part, note), (Part::Follow, Note::Failed(_))) {
            self.note = Some((note, Instant::now() + NOTE));
        }
        let (Note::Done(_), Some(sent)) = (note, sent) else {
            return false;
        };
        let s = &mut self.saved;
        match part {
            Part::Light | Part::Follow => {
                s.light = sent.light;
                s.applied = sent.applied;
                if part == Part::Light {
                    (s.paint, s.custom, s.follow) = (sent.paint, sent.custom, sent.follow);
                } else if self.draft.follow {
                    self.draft.light.color = sent.light.color;
                }
            }
            Part::Keys => s.keys = sent.keys,
            Part::System => s.system = sent.system,
            Part::Screen => s.screen = sent.screen,
            Part::Night(dark) => s.dark = dark,
            Part::Clock | Part::Flash => return false,
        }
        true
    }
}
