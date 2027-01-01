//! The graphics device goes away, as it does when its driver is replaced, and another comes.

use egui::{TextureId, TextureOptions, Ui};
use lyceum_window::{App, Frame, Gpu, Painter};

use crate::program::{gpu, start};

/// A program with a picture of its own.
#[derive(Default)]
struct Stage {
    shown: Option<TextureId>,
    made: u32,
}

impl Stage {
    fn make(&mut self, gpu: &Gpu, painter: &mut Painter) {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        match self.shown {
            Some(id) => painter.show_as(id, &view, TextureOptions::LINEAR),
            None => self.shown = Some(painter.show(&view, TextureOptions::LINEAR)),
        }
        self.made += 1;
    }
}

impl App for Stage {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        if self.shown.is_none() {
            self.make(frame.gpu, frame.painter);
        }
        ui.label("The Shattered Coast");
        if let Some(id) = self.shown {
            ui.image((id, egui::vec2(64.0, 64.0)));
        }
    }

    fn device(&mut self, gpu: &Gpu, painter: &mut Painter) {
        self.make(gpu, painter);
    }
}

/// Behaviour: edit-content.window.goes-on-after-the-graphics-device-was-lost
#[test]
fn everything_is_sent_to_the_new_device_and_painted_again() {
    let mut window = start(Stage::default);
    let first = window.counts();
    window.lose_device(&gpu());
    assert!(!window.is_closed());
    assert_eq!(window.app().made, 2);
    let cost = window.counts() - first;
    assert_eq!((cost.painted, cost.pictures), (1, 1));
    assert_eq!(cost.draws, first.draws / first.painted, "as much as before");
    // The letters' picture, whole.
    assert!(cost.picture_bytes >= 4 * 2048 * 32, "{cost:?}");
}

#[test]
fn a_device_that_is_lost_again_and_again_ends_it_with_a_word_about_why() {
    let mut window = start(Stage::default);
    for _ in 0..3 {
        window.lose_device(&gpu());
        assert!(!window.is_closed());
    }
    window.lose_device(&gpu());
    assert!(window.is_closed());
    let error = window.error().unwrap_or_default();
    assert!(
        error.contains("stopped working 4 times in a minute"),
        "{error}"
    );
    assert!(error.contains("this is a test"), "{error}");
}

#[test]
fn devices_lost_over_a_day_are_no_reason_to_end() {
    let mut window = start(Stage::default);
    for _ in 0..8 {
        window.lose_device(&gpu()).wait(3600.0);
    }
    assert!(!window.is_closed());
    assert_eq!(window.app().made, 9);
}
