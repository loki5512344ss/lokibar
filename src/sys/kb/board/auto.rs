//! Writes nobody clicked: the wallpaper colour, the night and notification flashes.

use ak820::{Effect, Lighting, Rgb};

use super::Board;
use crate::sys::kb::worker::{Job, Part};

/// Half an hour, the step of the night times.
pub const NIGHT_STEP: i16 = 30;

impl Board {
    /// True once after `saved` changed without a write; store it then.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Rewrites the effect colour when the wallpaper accent moved away from it.
    /// While the light is out only the stored colour changes.
    pub fn follow_job(&mut self, accent: [u8; 3]) -> Option<Job> {
        let s = &mut self.saved;
        let wanted = s.follow && !s.custom && s.light.uses_color();
        if self.busy.is_some() || !wanted || s.applied == Some(accent) {
            return None;
        }
        if s.dark {
            s.light.color = accent;
            s.applied = Some(accent);
            if self.draft.follow {
                self.draft.light.color = accent;
            }
            self.changed = true;
            return None;
        }
        let mut sent = s.clone();
        sent.light.color = accent;
        sent.applied = Some(accent);
        let lighting = sent.light.lighting(accent);
        self.start(sent, Part::Follow);
        Some(Job::Lighting(lighting, Part::Follow))
    }

    /// Puts the light out or brings it back when `minute` of the day crosses the
    /// schedule. Nothing happens between the two moments.
    pub fn night_job(&mut self, minute: u16) -> Option<Job> {
        let s = &self.saved;
        let dark = s.night.step(minute, s.dark)?;
        if self.busy.is_some() {
            return None;
        }
        let mut sent = s.clone();
        sent.dark = dark;
        let part = Part::Night(dark);
        let lighting = s.light.lighting(s.light.color);
        let job = if dark {
            let off = Lighting {
                effect: Effect::Off,
                ..lighting
            };
            Job::Lighting(off, part)
        } else if s.custom {
            Job::Paint(s.paint_list(), s.light.brightness.min(5), part)
        } else {
            Job::Lighting(lighting, part)
        };
        self.start(sent, part);
        Some(job)
    }

    /// A wave for a notification, unless switched off or a write runs.
    pub fn flash_job(&self, color: [u8; 3]) -> Option<Job> {
        let s = &self.saved;
        if s.flash_off || self.busy.is_some() {
            return None;
        }
        let base = if s.dark {
            Vec::new()
        } else if s.custom {
            s.paint_list()
        } else if s.light.effect() == Effect::Static {
            // Live frames ignore the brightness of the effect.
            let level = u16::from(s.light.brightness.min(5));
            let [r, g, b] = s.light.color.map(|c| (u16::from(c) * level / 5) as u8);
            let keys = ak820::layout::keys();
            keys.iter().map(|k| (k.index, Rgb::new(r, g, b))).collect()
        } else {
            Vec::new()
        };
        let [r, g, b] = color;
        Some(Job::Flash(Rgb::new(r, g, b), base))
    }

    pub fn toggle_night(&mut self) {
        self.saved.night.on = !self.saved.night.on;
        self.draft.night = self.saved.night;
        self.changed = true;
    }

    /// Moves the start (`back` false) or the end of the night by `minutes`.
    pub fn shift_night(&mut self, back: bool, minutes: i16) {
        let night = &mut self.saved.night;
        let time = if back {
            &mut night.back
        } else {
            &mut night.off
        };
        let moved = (i32::from(*time) + i32::from(minutes)).rem_euclid(1440);
        *time = u16::try_from(moved).unwrap_or(0);
        self.draft.night = *night;
        self.changed = true;
    }

    pub fn toggle_flash(&mut self) {
        self.saved.flash_off = !self.saved.flash_off;
        self.draft.flash_off = self.saved.flash_off;
        self.changed = true;
    }
}
