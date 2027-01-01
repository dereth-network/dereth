//! A program that is one function, in a window without a display.

use egui::Ui;
use lyceum_widgets::theme;
use lyceum_window::{App, Frame, Gpu, Offscreen};

/// What is kept, and the function that shows it.
pub struct Program<T> {
    pub it: T,
    show: fn(&mut T, &mut Ui, &mut Frame<'_>),
}

impl<T> App for Program<T> {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        (self.show)(&mut self.it, ui, frame);
    }
}

pub fn gpu() -> Gpu {
    Gpu::imaginary().expect("a device that draws nothing is always there")
}

/// Opens a window for something and the function that shows it.
pub fn open<T>(it: T, show: fn(&mut T, &mut Ui, &mut Frame<'_>)) -> Offscreen<Program<T>> {
    start(|| Program { it, show })
}

/// Opens a window for a program.
pub fn start<A: App>(make: impl FnOnce() -> A) -> Offscreen<A> {
    Offscreen::new(&gpu(), [800, 600], 1.0, |setup| {
        theme::put_on(setup.ctx);
        Ok(make())
    })
    .expect("the program needs nothing that could be missing")
}
