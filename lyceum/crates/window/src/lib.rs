//! The world editor's window: a loop that sleeps until there is something to do, a painter for
//! egui on wgpu, and the same without a window, for tests and pictures.
//!
//! **Depends on** the clipboard (`dereth-clipboard`); its gallery and its tests show the editor's
//! widgets (`lyceum-widgets`). **Used by** the world editor.
//!
//! **Must never** know what a world is, or run, draw or send anything when nothing changed.
//!
//! A program is an [`App`]: a function that lays out a frame, and answers to what else a window
//! may ask of it. [`run`](fn@run) opens a window for it:
//!
//! ```no_run
//! use lyceum_window::{run, App, Frame, Options, Setup};
//!
//! struct Editor;
//!
//! impl Editor {
//!     fn new(setup: &mut Setup<'_>) -> Result<Self, String> {
//!         lyceum_widgets::theme::put_on(setup.ctx);
//!         Ok(Editor)
//!     }
//! }
//!
//! impl App for Editor {
//!     fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame<'_>) {
//!         ui.label("Working in February 2005");
//!     }
//! }
//!
//! # fn main() -> Result<(), String> {
//! let options = Options {
//!     title: "Lyceum".to_owned(),
//!     ..Options::default()
//! };
//! run(options, Editor::new)
//! # }
//! ```
//!
//! [`Offscreen`] runs the same program without a window, by the same loop and with the same
//! painter: a script points at things by their names, types and presses, and gets pictures and
//! [`Counts`] of what was run, painted and sent.
//!
//! The program and the interface share one device ([`Gpu`]). What the program draws itself, a view
//! of the world say, goes into a texture of its own ([`App::draw`]) that is shown like any
//! picture ([`Painter::show`]). Its threads wake the window with a [`Waker`].

mod app;
pub mod browse;
mod clipboard;
mod core;
mod gpu;
mod hands;
mod input;
mod lent;
mod offscreen;
mod order;
mod painter;
mod place;
mod reveal;
mod run;
mod shell;
mod waker;

pub use app::{App, Frame, Setup};
pub use browse::Browse;
pub use gpu::{Gpu, Needs};
pub use offscreen::{At, Offscreen, Picture};
pub use painter::{Counts, Painter};
pub use reveal::reveal;
pub use run::{run, Options};
pub use waker::Waker;
