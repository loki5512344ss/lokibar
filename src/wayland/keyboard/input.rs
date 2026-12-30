//! Keys pressed while the keyboard panel is open: capture, the macro field, pages.

use lokibar::sys::kb::hid::{self, Pressed};
use lokibar::sys::kb::{Bind, Page};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};

use super::super::App;

/// Longest macro text: the keyboard's macro memory is small.
const MACRO_MAX: usize = 120;

impl App {
    /// Handles a press; false leaves it to the common panel keys.
    pub fn kb_key(&mut self, event: &KeyEvent) -> bool {
        let kb = &mut self.model.kb;
        if kb.capture {
            match hid::pressed(event.raw_code) {
                Some(Pressed::Usage(usage)) => match hid::modifier(usage) {
                    Some(bit) => {
                        self.kb.held |= bit;
                        self.kb.lone = Some(bit);
                    }
                    None => {
                        let mods = self.kb.held;
                        kb.bind(Some(Bind::Key { mods, usage }));
                        self.kb.lone = None;
                    }
                },
                Some(Pressed::Media(usage)) => kb.bind(Some(Bind::Media(usage))),
                None => {}
            }
            return true;
        }
        if kb.typing {
            match event.keysym {
                Keysym::Escape => kb.typing = false,
                Keysym::BackSpace => {
                    kb.text.pop();
                }
                Keysym::Return | Keysym::KP_Enter => {
                    if let Some(bind) = kb.macro_text() {
                        kb.bind(Some(bind));
                        kb.typing = false;
                    }
                }
                _ => {
                    let typed = event.utf8.as_deref().unwrap_or_default();
                    let fits = kb.text.chars().count() < MACRO_MAX;
                    if fits && !typed.chars().any(char::is_control) {
                        kb.text.push_str(typed);
                    }
                }
            }
            return true;
        }
        let step: isize = match event.keysym {
            Keysym::Tab => 1,
            Keysym::ISO_Left_Tab => -1,
            _ => return false,
        };
        let at = Page::ALL.iter().position(|&p| p == kb.page).unwrap_or(0) as isize;
        let count = Page::ALL.len() as isize;
        kb.page = Page::ALL[(at + step).rem_euclid(count) as usize];
        kb.capture = false;
        self.kb_load();
        true
    }

    /// A released modifier that was pressed alone becomes the binding.
    pub fn key_up(&mut self, event: &KeyEvent) {
        let kb = &mut self.model.kb;
        if !kb.capture {
            return;
        }
        let Some(Pressed::Usage(usage)) = hid::pressed(event.raw_code) else {
            return;
        };
        let Some(bit) = hid::modifier(usage) else {
            return;
        };
        if self.kb.lone == Some(bit) {
            kb.bind(Some(Bind::Key {
                mods: self.kb.held,
                usage: 0,
            }));
            self.kb.lone = None;
        }
        self.kb.held &= !bit;
        self.redraw_all();
    }
}
