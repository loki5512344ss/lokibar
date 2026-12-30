//! Clipboard rows and emoji picked in their panels.

use lokibar::sys::data::{clips, walls};
use lokibar::sys::tools::{emoji, pins};
use lokibar::ui::ClipRow;

use super::super::App;

impl App {
    /// Copies the clipboard row `at`.
    pub fn paste(&mut self, index: usize, at: usize) {
        match self.model.clip_rows().get(at) {
            Some(&ClipRow::Pin(i)) => {
                clips::copy(&self.model.pins[i]);
                self.open(index, None);
            }
            Some(&ClipRow::Clip(i)) => {
                let line = self.model.clips[i].line.clone();
                self.open(index, None);
                std::thread::spawn(move || clips::paste(&line));
            }
            None => {}
        }
    }

    pub fn forget_clip(&mut self) {
        match self.model.clip_rows().get(self.model.selected) {
            Some(&ClipRow::Pin(i)) => {
                self.model.pins.remove(i);
                pins::save(&self.model.pins);
            }
            Some(&ClipRow::Clip(i)) => {
                let line = self.model.clips.remove(i).line;
                std::thread::spawn(move || clips::delete(&line));
            }
            None => {}
        }
        self.select(0);
    }

    /// Pins a text entry, or unpins a pinned one.
    pub fn pin(&mut self, at: usize) {
        match self.model.clip_rows().get(at) {
            Some(&ClipRow::Pin(i)) => {
                self.model.pins.remove(i);
                pins::save(&self.model.pins);
            }
            Some(&ClipRow::Clip(i)) if !self.model.clips[i].image => {
                if let Some(text) = clips::content(&self.model.clips[i].line) {
                    pins::add(&mut self.model.pins, text);
                }
            }
            _ => {}
        }
        self.redraw_all();
    }

    pub fn emoji(&mut self, index: usize, at: usize) {
        let Some(&found) = self.model.emoji_found().get(at) else {
            return;
        };
        let text = found.shown(self.model.tone);
        emoji::remember(&mut self.model.recent, found);
        self.open(index, None);
        emoji::insert(text);
    }

    pub fn wallpaper(&mut self, index: usize, at: usize) {
        if let Some(wall) = self.model.walls.get(at) {
            walls::apply(wall);
            self.open(index, None);
        }
    }
}
