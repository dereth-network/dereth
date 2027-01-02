//! The world as an editor shows it: the whole land, what the data files stand on it and every thing
//! its host names, kept on the graphics card, drawn from any side in flat colors, and drawn again
//! only when something changed.
//!
//! **Depends on** `dereth-dat` (the data files), `dereth-assets` (their records),
//! `dereth-terrain` (how the land's squares are cut, how high they lie and what grows on them),
//! `dereth-render-cpu` (the pixels of a surface's picture), `dereth-primitives` (ids, frames and
//! boxes) and `wgpu` (the host's own graphics device). **Used by** Lyceum's window, which shows
//! its picture.
//!
//! **Must never** make a window or a loop of its own, know where its host's things come from, or
//! read a file on the thread that draws.
//!
//! A [`Stage`] keeps a whole world on the graphics card: its land, everything the data files
//! stand on it and in its rooms, and one small record for each [`Thing`] its host names. A
//! [`Look`] says how it is seen: from any side, in which month, what of it and how tinted, how
//! much of it cut away. What the host gets is a picture ([`Stage::picture`]) to show wherever it
//! likes.
//!
//! It is made to be looked at all day while a world is changed. An edit is one record written
//! and shows on the next picture, another month is another number in the same picture, and when
//! nothing changed nothing is drawn. The data files ([`Files`]) are read on threads, and what
//! isn't read yet is a marker meanwhile.
//!
//! Colors are flat, each surface the average of its picture: what a thing is and where it stands
//! is what matters here, and the game itself shows how it looks there. A picture as it is, for a
//! host that shows one by itself, is read by [`read_picture`].

mod block;
mod book;
mod built;
mod card;
mod color;
mod files;
mod frame;
mod kept;
mod land;
mod lens;
mod look;
mod mesh;
mod pick;
mod reader;
mod source;
mod stage;
mod thing;

/// The small world the tests share, which knows this crate by its name.
#[cfg(test)]
extern crate self as lyceum_stage;
#[cfg(test)]
#[path = "../tests/toy.rs"]
mod toy;

pub use built::{buildings_at, Built};
pub use card::PICTURE_FORMAT;
pub use color::read_picture;
pub use files::{Changed, Files};
pub use land::Heights;
pub use lens::{landblock, outdoors, world, Lens, Ray};
pub use look::{Camera, Cut, KindLook, Look, Own, Paint, Place, Side, When, WhenLook};
pub use pick::Hit;
pub use stage::{Stage, Work};
pub use thing::{Edge, Stand, Thing, What};
