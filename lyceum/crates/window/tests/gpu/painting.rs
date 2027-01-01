//! Colors, clips, letters, the program's own textures, and patches.

use egui::{pos2, vec2, Color32, Pos2, Rect, TextureId, TextureOptions, Ui};
use lyceum_widgets::theme::{self, Look};
use lyceum_window::{App, Frame, Gpu, Needs, Offscreen, Painter, Picture};

fn gpu() -> Gpu {
    Gpu::alone(&Needs::default()).expect("these tests need a graphics card")
}

fn open<A: App>(gpu: &Gpu, size: [u32; 2], scale: f32, app: A) -> Offscreen<A> {
    Offscreen::new(gpu, size, scale, |setup| {
        theme::put_on(setup.ctx);
        Ok(app)
    })
    .expect("the program needs nothing that could be missing")
}

fn picture<A: App>(window: &Offscreen<A>) -> Picture {
    window.picture().expect("the card gives it back")
}

/// A program that is one function.
struct Drawn(fn(&mut Ui));

impl App for Drawn {
    fn ui(&mut self, ui: &mut Ui, _: &mut Frame<'_>) {
        (self.0)(ui);
    }
}

fn square(x: f32, y: f32, side: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(side, side))
}

#[test]
fn colors_are_the_ones_named_and_mix_as_they_are_stored() {
    const RED: Color32 = Color32::from_rgb(200, 40, 10);
    let window = open(
        &gpu(),
        [64, 64],
        1.0,
        Drawn(|ui| {
            let painter = ui.painter();
            painter.rect_filled(
                square(0.0, 0.0, 64.0),
                0.0,
                Color32::from_rgb(100, 100, 100),
            );
            painter.rect_filled(square(8.0, 8.0, 16.0), 0.0, RED);
            let half = Color32::from_rgba_premultiplied(0, 0, 100, 128);
            painter.rect_filled(square(40.0, 40.0, 16.0), 0.0, half);
        }),
    );
    let picture = picture(&window);
    assert_eq!(picture.at(2, 2), [100, 100, 100, 255]);
    assert_eq!(picture.at(16, 16), [200, 40, 10, 255]);
    let [r, g, b, _] = picture.at(48, 48);
    for (is, want) in [(r, 50), (g, 50), (b, 150)] {
        assert!(is.abs_diff(want) <= 1, "{r} {g} {b}");
    }
}

#[test]
fn nothing_is_painted_outside_of_its_part_of_the_window() {
    let window = open(
        &gpu(),
        [100, 100],
        2.0,
        Drawn(|ui| {
            ui.painter()
                .with_clip_rect(square(10.0, 10.0, 20.0))
                .rect_filled(square(0.0, 0.0, 50.0), 0.0, Color32::WHITE);
            ui.painter()
                .rect_filled(square(0.0, 45.0, 5.0), 0.0, Color32::from_rgb(1, 2, 3));
        }),
    );
    let picture = picture(&window);
    for (x, y, inside) in [
        (20, 20, true),
        (59, 59, true),
        (19, 30, false),
        (60, 30, false),
        (30, 19, false),
        (30, 60, false),
    ] {
        let white = picture.at(x, y) == [255; 4];
        assert_eq!(white, inside, "{x}, {y}");
    }
    assert_eq!(
        picture.at(4, 94),
        [1, 2, 3, 255],
        "and what comes after it is whole"
    );
}

#[test]
fn letters_are_there_and_dark_on_a_light_ground() {
    let window = open(
        &gpu(),
        [300, 80],
        1.0,
        Drawn(|ui| {
            let look = Look::of(ui);
            ui.painter().rect_filled(ui.max_rect(), 0.0, look.paper);
            ui.painter().text(
                pos2(20.0, 20.0),
                egui::Align2::LEFT_TOP,
                "Ashen Glaive",
                theme::text(),
                look.text,
            );
        }),
    );
    let look = Look::when(window.ctx().theme() == egui::Theme::Dark);
    let picture = picture(&window);
    let paper = look.paper.to_array();
    let (mut ink, mut out) = (0, 0);
    for y in 0..80 {
        for x in 0..300 {
            if picture.at(x, y) != paper {
                if (18..110).contains(&x) && (18..40).contains(&y) {
                    ink += 1;
                } else {
                    out += 1;
                }
            }
        }
    }
    assert!((150..900).contains(&ink), "{ink} pixels of ink");
    assert_eq!(out, 0, "and none beside it");
}

/// A program that fills a texture of its own with a color and shows it.
struct Stage {
    color: [f64; 3],
    view: Option<(wgpu::TextureView, TextureId)>,
}

const AT: Pos2 = pos2(10.0, 10.0);

impl Stage {
    fn make(&mut self, gpu: &Gpu, painter: &mut Painter) {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage"),
            size: wgpu::Extent3d {
                width: 32,
                height: 32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id = match self.view.take() {
            Some((_, id)) => {
                painter.show_as(id, &view, TextureOptions::NEAREST);
                id
            }
            None => painter.show(&view, TextureOptions::NEAREST),
        };
        self.view = Some((view, id));
    }
}

impl App for Stage {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        if self.view.is_none() {
            self.make(frame.gpu, frame.painter);
        }
        let Some((_, id)) = &self.view else { return };
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let place = Rect::from_min_size(AT, vec2(32.0, 32.0));
        ui.painter().image(*id, place, whole, Color32::WHITE);
        ui.label("beside it");
    }

    fn draw(&mut self, _: &Gpu, encoder: &mut wgpu::CommandEncoder) -> bool {
        let Some((view, _)) = &self.view else {
            return false;
        };
        let [r, g, b] = self.color;
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        true
    }

    fn device(&mut self, gpu: &Gpu, painter: &mut Painter) {
        self.make(gpu, painter);
    }
}

#[test]
fn the_program_s_own_texture_is_shown_as_it_was_drawn_in_the_same_frame() {
    let gpu = gpu();
    let stage = Stage {
        color: [1.0, 0.0, 0.0],
        view: None,
    };
    let mut window = open(&gpu, [100, 60], 1.0, stage);
    assert_eq!(picture(&window).at(20, 20), [255, 0, 0, 255]);
    window.app_mut().color = [0.0, 0.0, 1.0];
    let before = window.counts();
    window.wake();
    assert_eq!((window.counts() - before).run, 1);
    assert_eq!(picture(&window).at(20, 20), [0, 0, 255, 255]);
}

#[test]
fn another_device_shows_the_same() {
    let first = gpu();
    let stage = Stage {
        color: [0.0, 1.0, 0.0],
        view: None,
    };
    let mut window = open(&first, [100, 60], 1.0, stage);
    let before = picture(&window);
    window.lose_device(&gpu());
    let after = picture(&window);
    assert_eq!(before.at(20, 20), [0, 255, 0, 255]);
    assert!(before == after, "what is seen changed with the device");
}

/// A text that grows.
struct Text(String);

impl App for Text {
    fn ui(&mut self, ui: &mut Ui, _: &mut Frame<'_>) {
        let (at, corner) = (pos2(5.0, 5.0), egui::Align2::LEFT_TOP);
        let look = Look::of(ui);
        ui.painter()
            .text(at, corner, &self.0, theme::text(), look.text);
    }
}

#[test]
fn letters_sent_one_by_one_look_like_letters_sent_at_once() {
    let gpu = gpu();
    let words = "Quartz-veined Halberd, 1,284 lb (\u{a7}7)";
    let mut slow = open(&gpu, [400, 60], 1.0, Text(String::new()));
    let before = slow.counts();
    for (at, c) in words.char_indices() {
        slow.app_mut().0 = words[..at + c.len_utf8()].to_owned();
        slow.wake();
    }
    let cost = slow.counts() - before;
    assert!(cost.pictures > 15, "{cost:?}");
    assert!(cost.picture_bytes < 40_000, "{cost:?}");

    // The same letters in the same places of their picture, which is sent whole here.
    slow.lose_device(&gpu);
    let whole = picture(&slow);
    let mut again = open(&gpu, [400, 60], 1.0, Text(String::new()));
    for (at, c) in words.char_indices() {
        again.app_mut().0 = words[..at + c.len_utf8()].to_owned();
        again.wake();
    }
    assert!(picture(&again) == whole, "patches leave something out");
}
