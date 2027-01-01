//! What a program is to its window.

use egui::Context;

use crate::gpu::Gpu;
use crate::painter::Painter;
use crate::waker::Waker;

/// A program in a window, or in one that is only pictures ([`crate::Offscreen`]).
pub trait App {
    /// Lays out the whole window and answers what was done in it. Called for a frame, and a frame
    /// is run only for input, for [`Waker::wake`] or when egui was asked for one
    /// ([`Context::request_repaint`]); egui may call it twice for one.
    ///
    /// What changes after the widget that shows it was laid out is seen in the next frame: a
    /// program that changes something so asks for one. What a person does while a frame takes long
    /// is told in the frames after it, one click or one shortcut in each.
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame<'_>);

    /// Draws the program's own textures, after the layout and before the window is painted, so
    /// that what is shown of them is of this frame. Answers whether it drew anything; what it
    /// recorded when it didn't is thrown away, and a frame that looks like the last isn't painted.
    fn draw(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder) -> bool {
        let _ = (gpu, encoder);
        false
    }

    /// The graphics device was lost and this is a new one: everything made on the old one is
    /// gone, the pictures loaded through egui included, and is made again before the next frame.
    fn device(&mut self, gpu: &Gpu, painter: &mut Painter) {
        let _ = (gpu, painter);
    }

    /// The person closes the window. A program with something to ask first answers no, asks, and
    /// closes with [`Frame::close`].
    fn closing(&mut self) -> bool {
        true
    }
}

/// What a program is made with.
#[derive(Debug)]
pub struct Setup<'a> {
    /// The interface: its look is put on here.
    pub ctx: &'a Context,
    /// The device the window is painted with.
    pub gpu: &'a Gpu,
    /// Shows textures of the program's own in the interface.
    pub painter: &'a mut Painter,
    /// Wakes the window; its clones go to the program's threads.
    pub waker: &'a Waker,
}

/// What a program reaches while it lays out a frame.
#[derive(Debug)]
pub struct Frame<'a> {
    /// The device the window is painted with: the program's own textures are made on it.
    pub gpu: &'a Gpu,
    /// Shows textures of the program's own in the interface.
    pub painter: &'a mut Painter,
    /// Wakes the window; its clones go to the program's threads.
    pub waker: &'a Waker,
    pub(crate) close: &'a mut bool,
}

impl Frame<'_> {
    /// Closes the window after this frame, without asking [`App::closing`].
    pub fn close(&mut self) {
        *self.close = true;
    }
}
