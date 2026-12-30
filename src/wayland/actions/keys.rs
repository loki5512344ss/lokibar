//! Keyboard control of the open panel.

use lokibar::sys::apps::search;
use lokibar::sys::tools::emoji::TABS;
use lokibar::ui::panels::{CLIP_ROWS, EMOJI_COLUMNS, WALL_COLUMNS};
use lokibar::ui::{Panel, Tab};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};

use super::super::App;

impl App {
    /// How many entries the selection can move over.
    fn count(&self) -> usize {
        match self.open_panel() {
            Some(Panel::Launcher) => {
                let apps = search(&self.model.apps, &self.model.query, self.model.category);
                apps.len() + usize::from(self.model.special().is_some())
            }
            Some(Panel::Clipboard) => self.model.clip_rows().len(),
            Some(Panel::Emoji) => self.model.emoji_found().len(),
            Some(Panel::Wallpapers) => self.model.walls.len(),
            _ => 0,
        }
    }

    pub fn select(&mut self, step: isize) {
        let last = self.count().saturating_sub(1);
        self.model.selected = self.model.selected.saturating_add_signed(step).min(last);
    }

    fn launcher_tab(&mut self, step: isize) {
        self.model.category = self.model.category.step(step);
        self.model.selected = 0;
    }

    pub fn emoji_tab(&mut self, tab: usize) {
        self.model.emoji_tab = tab % TABS.len();
        self.model.query.clear();
        self.model.selected = 0;
    }

    fn typed(&mut self, event: &KeyEvent) {
        if event.keysym == Keysym::BackSpace {
            self.model.query.pop();
        } else {
            let typed = event.utf8.as_deref().unwrap_or_default();
            if typed.chars().all(char::is_control) || self.model.query.len() > 80 {
                return;
            }
            self.model.query.push_str(typed);
        }
        self.model.selected = 0;
    }

    fn confirm(&mut self, index: usize) {
        match self.open_panel() {
            Some(Panel::Launcher) => self.launch(index, self.model.selected),
            Some(Panel::Clipboard) => self.paste(index, self.model.selected),
            Some(Panel::Emoji) => self.emoji(index, self.model.selected),
            Some(Panel::Wallpapers) => self.wallpaper(index, self.model.selected),
            _ => {}
        }
    }

    pub fn key(&mut self, event: &KeyEvent) {
        let Some(index) = self.bars.iter().position(|b| b.view.open.is_some()) else {
            return;
        };
        if self.bars[index].view.open == Some(Panel::Keyboard) && self.kb_key(event) {
            self.redraw_all();
            return;
        }
        let columns = WALL_COLUMNS as isize;
        let wide = EMOJI_COLUMNS as isize;
        match (self.bars[index].view.open, event.keysym) {
            (_, Keysym::Escape) => self.open(index, None),
            (_, Keysym::Return | Keysym::KP_Enter) => self.confirm(index),
            (Some(Panel::Control), Keysym::Right | Keysym::Tab) => {
                self.show(index, self.model.tab.step(1));
            }
            (Some(Panel::Control), Keysym::Left | Keysym::ISO_Left_Tab) => {
                self.show(index, self.model.tab.step(-1));
            }
            (Some(Panel::Control), sym) => {
                let number = sym.raw().wrapping_sub(Keysym::_1.raw()) as usize;
                if let Some(&tab) = Tab::ALL.get(number) {
                    self.show(index, tab);
                }
            }
            (Some(Panel::Wallpapers), Keysym::Left) => self.select(-1),
            (Some(Panel::Wallpapers), Keysym::Right) => self.select(1),
            (Some(Panel::Wallpapers), Keysym::Up) => self.select(-columns),
            (Some(Panel::Wallpapers), Keysym::Down) => self.select(columns),
            (Some(Panel::Clipboard), Keysym::Delete) => self.forget_clip(),
            (Some(Panel::Clipboard), Keysym::Insert) => self.pin(self.model.selected),
            (Some(Panel::Emoji), Keysym::Left) => self.select(-1),
            (Some(Panel::Emoji), Keysym::Right) => self.select(1),
            (Some(Panel::Emoji), Keysym::Up) => self.select(-wide),
            (Some(Panel::Emoji), Keysym::Down) => self.select(wide),
            (Some(Panel::Emoji), Keysym::Tab) => self.emoji_tab(self.model.emoji_tab + 1),
            (Some(Panel::Emoji), Keysym::ISO_Left_Tab) => {
                self.emoji_tab(self.model.emoji_tab + TABS.len() - 1);
            }
            (Some(Panel::Launcher | Panel::Clipboard), Keysym::Down) => self.select(1),
            (Some(Panel::Launcher | Panel::Clipboard), Keysym::Up) => self.select(-1),
            (Some(Panel::Launcher), Keysym::Right | Keysym::Tab) => self.launcher_tab(1),
            (Some(Panel::Launcher), Keysym::Left | Keysym::ISO_Left_Tab) => self.launcher_tab(-1),
            (Some(Panel::Clipboard), Keysym::Page_Down) => self.select(CLIP_ROWS as isize),
            (Some(Panel::Clipboard), Keysym::Page_Up) => self.select(-(CLIP_ROWS as isize)),
            (Some(Panel::Launcher | Panel::Clipboard | Panel::Emoji), _) => self.typed(event),
            _ => return,
        }
        self.redraw_all();
    }
}
