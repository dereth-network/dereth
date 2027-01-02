//! The world editor's widgets and its look: a table for hundreds of thousands of rows, lists,
//! form fields, the strip of months, the command palette and the rest, on egui alone.
//!
//! **Depends on** no other crate of the workspace. **Used by** Lyceum's window for its gallery
//! (`lyceum-window`), and by the world editor's panels.
//!
//! **Must never** know what a world is, open a window or touch a graphics device: a widget is
//! given what it shows and answers what a person did with it.
//!
//! [`theme::put_on`] dresses an egui context once. After that every widget is a value that is
//! drawn by its `show`, with a state the program keeps from frame to frame:
//!
//! - [`table`]: rows and columns, read and typed into like a sheet;
//! - [`list`]: entries of one line or two, and a field to find one by typing;
//! - [`outline`]: lines that are put in, taken out and moved, and opened to change their parts;
//! - [`field`]: the lines of a form, with [`value`] for how numbers are typed;
//! - [`question`]: one line to ask for something in, and [`lines`]: several of them;
//! - [`offer`]: what a person may mean, in a list under the text they type in any of these;
//! - [`months`]: the whole of a world's time in one line;
//! - [`palette`]: everything the program can do, found by typing;
//! - [`sheet`]: pictures side by side to choose one of, and [`image`]: one beside a text;
//! - [`split`]: panes with borders to draw, [`toast`]: messages with an undo, [`menu`]: menus,
//!   [`chip`]: a few words on a ground of their own, [`tick`]: a box to tick.
//!
//! What they have in common: a value is taken when the person says so (Enter, Tab, or going
//! elsewhere) and comes back to the program as one change; a widget only lays out what is in view;
//! and one that nothing happens to asks for no frame.
//!
//! Text is typed in a line of a form, in a table's cell, in a question or in a
//! [finder](list::finder). Egui's own `TextEdit` has shortcuts besides: Ctrl+K, which opens the
//! palette, cuts what is chosen in it.

mod aside;
pub mod chip;
pub mod field;
pub mod find;
pub mod icon;
pub mod image;
pub mod lines;
pub mod list;
pub mod menu;
pub mod months;
pub mod offer;
pub mod outline;
pub mod palette;
mod parts;
mod press;
pub mod question;
mod scroll;
pub mod sheet;
pub mod split;
pub mod strokes;
pub mod table;
mod text;
pub mod theme;
pub mod tick;
pub mod toast;
pub mod value;

pub use aside::aside;
pub use chip::Chip;
pub use icon::Icon;
pub use image::Image;
pub use offer::Offer;
pub use press::second_press;
pub use text::{is_typed, one_line};
pub use theme::{Look, Mark};
