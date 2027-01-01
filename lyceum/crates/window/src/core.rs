//! A window's frames from the input to the paint: the same whether they are shown on a display or
//! kept as pictures.

use std::sync::Arc;

use egui::epaint::ClippedShape;
use egui::{
    pos2, vec2, Context, PlatformOutput, RawInput, Rect, Shape, TextureId, ViewportCommand,
    ViewportId,
};

use crate::app::{App, Frame, Setup};
use crate::gpu::Gpu;
use crate::lent::Lent;
use crate::order;
use crate::painter::{Counts, Painter};
use crate::waker::Waker;

/// The widest a picture of egui's own gets. The letters' picture is as wide as this and grows
/// downward, doubling: a narrow one is sent whole for less.
const WIDEST: usize = 2048;

/// Runs a program's frames and paints them.
pub(crate) struct Core {
    pub ctx: Context,
    pub gpu: Gpu,
    pub painter: Painter,
    pub waker: Waker,
    /// What came in since the last frame.
    pub input: RawInput,
    /// Where letters come from that the program's typefaces don't have.
    pub lent: Option<Lent>,
    /// What was painted last, to tell whether a frame looks different.
    shown: Option<Shown>,
    /// A frame that waits for its paint.
    new: Option<New>,
}

/// How a frame looks.
struct Shown {
    size: [u32; 2],
    scale: f32,
    shapes: Vec<ClippedShape>,
}

/// What painting a frame takes, besides how it looks.
struct New {
    encoder: wgpu::CommandEncoder,
    /// Pictures that no later frame shows.
    free: Vec<TextureId>,
}

/// What a frame asks of its window.
pub(crate) struct Asks {
    /// The pointer's shape, texts to copy, links to open, where text is typed.
    pub platform: PlatformOutput,
    /// Its title, its size and the like.
    pub commands: Vec<ViewportCommand>,
    /// The program closes the window.
    pub close: bool,
}

impl Core {
    /// Frames on `gpu`, for textures of `format`.
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat, waker: Waker) -> Self {
        let ctx = Context::default();
        let bell = waker.clone();
        ctx.set_request_repaint_callback(move |info| bell.wake_after(info.delay));
        let mut input = RawInput {
            max_texture_side: Some(WIDEST),
            focused: true,
            ..RawInput::default()
        };
        // Nothing was ever shown.
        input.viewports.entry(ViewportId::ROOT).or_default();
        waker.wake();
        Self {
            ctx,
            gpu: gpu.clone(),
            painter: Painter::new(gpu, format),
            waker,
            input,
            lent: None,
            shown: None,
            new: None,
        }
    }

    /// Makes the program.
    pub fn make<A>(
        &mut self,
        make: impl FnOnce(&mut Setup<'_>) -> Result<A, String>,
    ) -> Result<A, String> {
        make(&mut Setup {
            ctx: &self.ctx,
            gpu: &self.gpu,
            painter: &mut self.painter,
            waker: &self.waker,
        })
    }

    /// How many pixels a point is on a display where the system's own scale is `native`.
    pub fn scale(&self, native: f32) -> f32 {
        native * self.ctx.zoom_factor()
    }

    /// Runs the program for one frame of `size` pixels.
    pub fn run(&mut self, app: &mut dyn App, size: [u32; 2], native: f32) -> Asks {
        self.waker.answer();
        #[allow(clippy::cast_precision_loss)] // a window's size in pixels
        let points = vec2(size[0] as f32, size[1] as f32) / self.scale(native);
        self.input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), points));
        self.input.time = Some(self.waker.now());
        self.input.max_texture_side = Some(WIDEST);
        self.input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(native);

        let mut close = false;
        let later = order::rest(&mut self.input.events);
        let raw = self.input.take();
        if !later.is_empty() {
            self.input.events = later;
            self.waker.wake();
        }
        let ctx = self.ctx.clone();
        let mut out = ctx.run_ui(raw, |ui| {
            app.ui(
                ui,
                &mut Frame {
                    gpu: &self.gpu,
                    painter: &mut self.painter,
                    waker: &self.waker,
                    close: &mut close,
                },
            );
        });
        self.painter.counts.run += 1;

        let mut pictures = false;
        for (id, deltas) in out.textures_delta.set.drain() {
            for delta in deltas {
                self.painter.set_picture(id, &delta);
                pictures = true;
            }
        }
        let free = out.textures_delta.free.drain().collect();
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let drew = app.draw(&self.gpu, &mut encoder);
        let same = self.shown.as_ref().is_some_and(|s| {
            s.size == size && s.scale == out.pixels_per_point && alike(&s.shapes, &out.shapes)
        });
        if let Some(lent) = self.lent.as_mut().filter(|_| !same) {
            if lent.look(&self.ctx, &out.shapes) {
                self.waker.wake();
            }
        }
        if drew || pictures || !same {
            self.shown = Some(Shown {
                size,
                scale: out.pixels_per_point,
                shapes: out.shapes,
            });
            let mut new = New { encoder, free };
            // One that was never painted: what the program drew for it is done all the same.
            if let Some(last) = self.new.take() {
                self.gpu.queue.submit([last.encoder.finish()]);
                new.free.extend(last.free);
            }
            self.new = Some(new);
        } else {
            self.release(free);
        }

        let commands = out
            .viewport_output
            .get_mut(&ViewportId::ROOT)
            .map(|v| std::mem::take(&mut v.commands))
            .unwrap_or_default();
        Asks {
            platform: out.platform_output,
            commands,
            close,
        }
    }

    /// The last frame run looks different from the one before and isn't painted yet.
    pub fn is_new(&self) -> bool {
        self.new.is_some()
    }

    /// Paints the last frame run, if it looks different from the one before.
    pub fn paint(&mut self, target: &wgpu::TextureView) {
        let (Some(mut new), Some(shown)) = (self.new.take(), &self.shown) else {
            return;
        };
        let primitives = self.ctx.tessellate(shown.shapes.clone(), shown.scale);
        let ground = self.ctx.global_style().visuals.panel_fill;
        self.painter.paint(
            &mut new.encoder,
            target,
            shown.size,
            shown.scale,
            ground,
            &primitives,
        );
        self.gpu.queue.submit([new.encoder.finish()]);
        self.release(new.free);
    }

    /// The next frame is painted however it looks: what is on the display isn't the last one.
    pub fn repaint(&mut self) {
        self.shown = None;
        self.waker.wake();
    }

    /// Takes the keyboard from what has it, as a click beside it would.
    pub fn let_go(&mut self) {
        self.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    /// Goes on with another device: the painter is made anew, and the letters are sent to it
    /// whole. The program makes its own things again.
    pub fn renew(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, app: &mut dyn App) {
        let counts = self.counts();
        self.new = None;
        self.gpu = gpu.clone();
        self.painter = Painter::new(gpu, format);
        self.painter.counts = counts;
        let letters = self.ctx.fonts(|f| f.image());
        self.painter.set_picture(
            TextureId::default(),
            &egui::epaint::ImageDelta::full(letters, egui::TextureOptions::LINEAR),
        );
        app.device(gpu, &mut self.painter);
        self.repaint();
    }

    /// What was run, painted and sent so far.
    pub fn counts(&self) -> Counts {
        self.painter.counts()
    }

    fn release(&mut self, pictures: Vec<TextureId>) {
        for id in pictures {
            self.painter.forget(id);
        }
    }
}

/// Two frames look the same. Egui keeps a text it laid out for as long as frames use it, so the
/// same text is the same place in memory and no letter of it is compared.
fn alike(a: &[ClippedShape], b: &[ClippedShape]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.clip_rect == b.clip_rect && same(&a.shape, &b.shape))
}

fn same(a: &Shape, b: &Shape) -> bool {
    match (a, b) {
        (Shape::Vec(a), Shape::Vec(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Shape::Text(a), Shape::Text(b)) => {
            Arc::ptr_eq(&a.galley, &b.galley)
                && a.pos == b.pos
                && a.fallback_color == b.fallback_color
                && a.override_text_color == b.override_text_color
                && a.underline == b.underline
                && a.opacity_factor == b.opacity_factor
                && a.angle == b.angle
        }
        (a, b) => a == b,
    }
}
