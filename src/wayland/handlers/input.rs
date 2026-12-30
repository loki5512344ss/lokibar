use smithay_client_toolkit::seat::{
    Capability, SeatHandler, SeatState,
    keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
    pointer::{BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_keyboard, wl_pointer, wl_seat, wl_surface},
};

use super::super::App;

type Qh = QueueHandle<App>;
type Keyboard = wl_keyboard::WlKeyboard;

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &Qh, _: wl_seat::WlSeat) {}
    fn remove_seat(&mut self, _: &Connection, _: &Qh, _: wl_seat::WlSeat) {}

    fn new_capability(&mut self, _: &Connection, qh: &Qh, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            match self.seats.get_pointer(qh, &seat) {
                Ok(pointer) => self.pointer = Some(pointer),
                Err(e) => eprintln!("lokibar: pointer: {e}"),
            }
        }
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            match self.seats.get_keyboard(qh, &seat, None) {
                Ok(keyboard) => self.keyboard = Some(keyboard),
                Err(e) => eprintln!("lokibar: keyboard: {e}"),
            }
        }
    }

    fn remove_capability(&mut self, _: &Connection, _: &Qh, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer
            && let Some(pointer) = self.pointer.take()
        {
            pointer.release();
        }
        if cap == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
    }
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &Qh,
        _: &Keyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(&mut self, _: &Connection, _: &Qh, _: &Keyboard, _: &wl_surface::WlSurface, _: u32) {}

    fn press_key(&mut self, _: &Connection, _: &Qh, _: &Keyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }

    fn repeat_key(&mut self, _: &Connection, _: &Qh, _: &Keyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }

    fn release_key(&mut self, _: &Connection, _: &Qh, _: &Keyboard, _: u32, event: KeyEvent) {
        self.key_up(&event);
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &Qh,
        _: &Keyboard,
        _: u32,
        _: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &Qh,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let Some(i) = self.bar_of(&event.surface) else {
                continue;
            };
            let (x, y) = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => {
                    self.drag = None;
                }
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if self.drag.is_some_and(|d| d.0 == i) {
                        self.slide(x);
                    }
                    if self.bars[i].view.hover(x, y) {
                        self.redraw(i);
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if self.bars[i].view.hover(-1.0, -1.0) {
                        self.redraw(i);
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    self.click(i, x, y);
                }
                PointerEventKind::Press { button, .. } if button == BTN_RIGHT => {
                    self.menu(i, x, y);
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let delta = vertical.absolute;
                    if delta != 0.0 {
                        self.scroll(i, delta > 0.0);
                    }
                }
                _ => {}
            }
        }
    }
}
