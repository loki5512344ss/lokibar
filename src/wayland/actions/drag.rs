//! Holding the button: sliders and the turning picture.

use std::time::Instant;

use lokibar::sys::spawn;
use lokibar::ui::shapes::SPIN_FRAMES;

use super::super::App;

pub const SINK: &str = "@DEFAULT_AUDIO_SINK@";
/// Pointer travel that turns the picture by one frame.
const TURN_STEP: f32 = 5.0;

/// What the held button is moving.
#[derive(Clone, Copy)]
pub enum Drag {
    Master { left: f32, width: f32 },
    Stream { at: usize, left: f32, width: f32 },
    Turn { from: f32, frame: usize },
}

impl App {
    /// Follows the pointer while the button is held on a slider or the picture.
    pub fn slide(&mut self, x: f32) {
        let Some((_, drag)) = self.drag else {
            return;
        };
        let share =
            |left: f32, width: f32| (((x - left) / width).clamp(0.0, 1.0) * 100.0).round() as u8;
        match drag {
            Drag::Master { left, width } => {
                let percent = share(left, width);
                let Some((volume, _)) = &mut self.model.stats.volume else {
                    return;
                };
                self.volume_held = Some(Instant::now());
                if *volume == percent {
                    return;
                }
                *volume = percent;
                spawn("wpctl", &["set-volume", SINK, &format!("{percent}%")]);
            }
            Drag::Stream { at, left, width } => {
                let percent = share(left, width);
                let Some(stream) = self.model.streams.get_mut(at) else {
                    return;
                };
                if stream.volume == percent {
                    return;
                }
                stream.volume = percent;
                for id in &stream.ids {
                    let (id, value) = (id.to_string(), format!("{percent}%"));
                    spawn("wpctl", &["set-volume", &id, &value]);
                }
            }
            Drag::Turn { from, frame } => {
                let steps = ((x - from) / TURN_STEP).round() as isize;
                let count = SPIN_FRAMES as isize;
                let turn = (frame as isize + steps).rem_euclid(count) as usize;
                if self.model.turn == turn {
                    return;
                }
                self.model.turn = turn;
            }
        }
        self.redraw_all();
    }

    pub fn mute_stream(&mut self, at: usize) {
        let Some(stream) = self.model.streams.get_mut(at) else {
            return;
        };
        stream.muted = !stream.muted;
        let value = if stream.muted { "1" } else { "0" };
        for id in &stream.ids {
            spawn("wpctl", &["set-mute", &id.to_string(), value]);
        }
    }
}
