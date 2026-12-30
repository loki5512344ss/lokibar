mod input;

use smithay_client_toolkit::{
    compositor::CompositorHandler,
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::SeatState,
    shell::{
        WaylandSurface,
        wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{Shm, ShmHandler},
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_output, wl_surface},
};

use super::App;

type Qh = QueueHandle<App>;
type Surface = wl_surface::WlSurface;
type Output = wl_output::WlOutput;

impl App {
    fn bar_of(&self, surface: &Surface) -> Option<usize> {
        self.bars
            .iter()
            .position(|b| b.layer.wl_surface() == surface)
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &Qh, _: &Surface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &Qh, _: &Surface, _: wl_output::Transform) {}
    fn surface_enter(&mut self, _: &Connection, _: &Qh, _: &Surface, _: &Output) {}
    fn surface_leave(&mut self, _: &Connection, _: &Qh, _: &Surface, _: &Output) {}

    fn frame(&mut self, _: &Connection, _: &Qh, surface: &Surface, _: u32) {
        if let Some(i) = self.bar_of(surface) {
            self.bars[i].frame_pending = false;
            self.redraw(i);
        }
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &Qh, output: Output) {
        self.add_bar(output);
    }

    fn update_output(&mut self, _: &Connection, _: &Qh, _: Output) {}

    fn output_destroyed(&mut self, _: &Connection, _: &Qh, output: Output) {
        self.bars.retain(|b| b.output != output);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &Qh, layer: &LayerSurface) {
        self.bars
            .retain(|b| b.layer.wl_surface() != layer.wl_surface());
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &Qh,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(i) = self.bar_of(layer.wl_surface()) {
            (self.bars[i].width, self.bars[i].height) = configure.new_size;
            self.redraw(i);
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(App);
