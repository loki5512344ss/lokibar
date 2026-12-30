use std::time::Instant;

use lokibar::hypr::State;
use lokibar::ui::canvas::{Area, Canvas};
use lokibar::ui::islands::{Item, View};
use lokibar::ui::{BAR_HEIGHT, SURFACE_HEIGHT};
use smithay_client_toolkit::{
    compositor::{FrameCallbackData, Region},
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, Layer, LayerSurface},
    },
    shm::slot::{Buffer, SlotPool},
};
use tiny_skia::Pixmap;
use wayland_client::protocol::{wl_output::WlOutput, wl_shm};

use super::App;

pub struct Bar {
    pub output: WlOutput,
    pub monitor: String,
    pub layer: LayerSurface,
    pub view: View,
    pub width: u32,
    /// Height the compositor confirmed for the surface.
    pub height: u32,
    pub frame_pending: bool,
    pool: Option<SlotPool>,
    /// Reused buffers, each with the rows it still holds content in.
    buffers: Vec<(Buffer, u32)>,
    pixmap: Option<Pixmap>,
    last_frame: Option<Instant>,
    painted: u32,
}

impl Bar {
    pub fn sync(&mut self, state: &State) {
        let active = state.active_on(&self.monitor);
        let items: Vec<_> = state
            .on_monitor(&self.monitor)
            .iter()
            .map(|w| Item {
                id: w.id,
                active: Some(w.id) == active,
                occupied: w.windows > 0,
            })
            .collect();
        self.view.set_items(&items);
    }
}

impl App {
    pub fn add_bar(&mut self, output: WlOutput) {
        let Some(monitor) = self.outputs.info(&output).and_then(|i| i.name) else {
            eprintln!("lokibar: output without a name, skipped");
            return;
        };
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Top,
            Some("lokibar"),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        // The height never changes: the compositor stretches a resizing layer.
        // As tall as the monitor, so that a click anywhere outside closes a panel.
        let height = self
            .outputs
            .info(&output)
            .and_then(|i| i.logical_size)
            .and_then(|(_, h)| u32::try_from(h).ok())
            .unwrap_or(SURFACE_HEIGHT);
        layer.set_size(0, height);
        layer.set_exclusive_zone(BAR_HEIGHT as i32);
        layer.commit();
        let mut bar = Bar {
            output,
            monitor,
            layer,
            view: View::default(),
            width: 0,
            height: 0,
            frame_pending: false,
            pool: None,
            buffers: Vec::new(),
            pixmap: None,
            last_frame: None,
            painted: 0,
        };
        bar.sync(&self.state);
        self.bars.push(bar);
    }

    /// Draws now, or leaves it to the frame callback already in flight.
    pub fn redraw(&mut self, index: usize) {
        if let Err(e) = self.try_draw(index) {
            eprintln!("lokibar: draw: {e}");
        }
    }

    fn try_draw(&mut self, index: usize) -> Result<(), Box<dyn std::error::Error>> {
        let open = self.bars.iter().any(|b| b.view.open.is_some());
        let Some(bar) = self.bars.get_mut(index) else {
            return Ok(());
        };
        if bar.width == 0 {
            return Ok(());
        }
        if bar.frame_pending {
            return Ok(());
        }
        let now = Instant::now();
        // After idling there is no previous frame: assume one 120 Hz step.
        let dt = bar
            .last_frame
            .map_or(1.0 / 120.0, |t| (now - t).as_secs_f32().min(1.0 / 30.0));

        let (w, h) = (bar.width, bar.height);
        if bar
            .pixmap
            .as_ref()
            .is_none_or(|p| (p.width(), p.height()) != (w, h))
        {
            bar.pixmap = Pixmap::new(w, h);
            bar.pool = None;
            bar.buffers.clear();
            bar.painted = 0;
        }
        let pixmap = bar.pixmap.as_mut().ok_or("cannot allocate pixmap")?;
        // Only the rows the last frame painted need clearing.
        let dirty = (w * bar.painted.min(h) * 4) as usize;
        pixmap.data_mut()[..dirty].fill(0);
        let mut canvas = Canvas {
            pixmap,
            text: &mut self.text,
        };
        let moving = bar.view.draw(&mut canvas, self.theme, &self.model, dt);
        bar.last_frame = moving.then_some(now);

        if bar.pool.is_none() {
            bar.pool = Some(SlotPool::new((w * h * 4) as usize, &self.shm)?);
        }
        let pool = bar.pool.as_mut().ok_or("cannot allocate shm pool")?;
        // A buffer the compositor has released, else a new one.
        let free = (0..bar.buffers.len()).find(|&i| bar.buffers[i].0.canvas(pool).is_some());
        let slot = match free {
            Some(i) => i,
            None => {
                let format = wl_shm::Format::Argb8888;
                let (buffer, memory) =
                    pool.create_buffer(w as i32, h as i32, w as i32 * 4, format)?;
                memory.fill(0);
                bar.buffers.push((buffer, 0));
                bar.buffers.len() - 1
            }
        };
        let (buffer, held) = &mut bar.buffers[slot];
        let memory = buffer.canvas(pool).ok_or("shm buffer is busy")?;
        // tiny-skia is RGBA, wl_shm ARGB8888 is BGRA in memory.
        // Rows below the islands are empty: no need to convert them.
        let bottom = (bar.view.bottom(w as f32).ceil() as u32).min(h);
        let rows = bottom.max(bar.painted).min(h);
        bar.painted = bottom;
        let used = &mut memory[..(w * bottom * 4) as usize];
        let source = pixmap.data().as_chunks::<4>().0;
        for (out, px) in used.as_chunks_mut::<4>().0.iter_mut().zip(source) {
            *out = [px[2], px[1], px[0], px[3]];
        }
        if *held > bottom {
            memory[(w * bottom * 4) as usize..(w * (*held).min(h) * 4) as usize].fill(0);
        }
        *held = bottom;

        // With a panel open anywhere every monitor takes clicks, to close it.
        let region = Region::new(&self.compositor)?;
        if open {
            region.add(0, 0, w as i32, h as i32);
        } else {
            for Area { x, y, w, h } in bar.view.island_areas(w as f32) {
                region.add(x as i32, y as i32, w as i32, h as i32);
            }
        }
        let surface = bar.layer.wl_surface();
        surface.set_input_region(Some(region.wl_region()));
        surface.damage_buffer(0, 0, w as i32, rows as i32);
        if moving {
            surface.frame(&self.qh, FrameCallbackData(surface.clone()));
            bar.frame_pending = true;
        }
        buffer.attach_to(surface)?;
        bar.layer.commit();
        Ok(())
    }
}
