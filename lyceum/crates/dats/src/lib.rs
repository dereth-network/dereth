//! The data files of a world's months: made from the captures that witness each month, kept once
//! for all months, compared with each other, and read as a month had them.
//!
//! Retail changed its data files nearly every month: the land, dungeons, models, pictures, tables.
//! Hardly any month's files are left whole, but single files people kept, whole or in part, say
//! what most months had, and a month's `restore.toml` says how to put its own together from them,
//! over the files of a time that is left. This crate does so, keeps what comes of it, and gives any
//! month's files to read.
//!
//! - [`Months`] are the files of all the months of a world: which are here, which can be made of
//!   what is here, and what has to be got for the others. Making happens on a thread of its own.
//!   **Nothing is ever got from the network unless a person asked for that month**
//!   ([`Months::get`]).
//! - [`Month`] is one of them, to read, and to compare with another ([`Month::differs`]).
//! - [`Laid`] is where one of them is on the disk, for a program that opens data files itself
//!   ([`Months::overlay`]): the pair, and an overlay over it that makes it the month's.
//! - [`Index`] says what each month changed, by the numbers of the records alone: small enough for
//!   a world to bring with it, so that it is there before any file is.
//!
//! **What is kept.** Two months next to each other share nearly all their records. So a record's
//! version is kept once for all months, and a month is a list of which version it had of what it
//! had otherwise than the files it is made over. Every month there was takes some 300 megabytes
//! like this, where an overlay for each would take ten times that; what two months had differently
//! is known from their lists alone; and a capture that was read isn't needed again, for that month
//! or any other. It is one folder for all worlds, of which one program at a time adds to it and any
//! number read it. Only a month whose files were asked for on the disk has an overlay there.
//!
//! **Captures** are data files of strangers. One is read only when it is, byte for byte, the file
//! that the list of captures names; it is read as data and nothing else; and what this crate got
//! itself it unpacks in a folder of its own, and removes once it is read.
//!
//! **Images.** A few pictures that no capture holds are made from an image file, which a recipe
//! names by its address. This crate never asks that address: it takes the file when it lies with
//! the captures, as whoever hosts a month keeps it, and otherwise the month has the picture that
//! its recipe names instead. A month is made again once the file is there.
//!
//! **A recipe of a later version**, with a step this one doesn't know, is told of its month and no
//! other ([`State::Never`]): the rest are made and compared as if it weren't among them.
//!
//! **A world with a land of its own** ([`Places::land`]) has the same files in every month: the last
//! retail ones, with its land over them as it was built on this computer. Until that is here none of
//! its months has any ([`State::NoLand`]), and no other land is given for it.
//!
//! **What a world brings of its own**, its textures, models and looks ([`Months::bring`]), lies over
//! the files of its month and of every later one, in memory only. What it borrows from another month
//! is read from the files of that one ([`Months::borrowed`] says which of them have to be got).
//!
//! **Depends on** `dereth-artwork` for what a world brings of its own, `dereth-land-edits` for the files its land is made over, `dereth-dat` for the data files, `dereth-restore` for the steps that make a month's
//! files, `dereth-datfetch` for where captures are had from and how they are got, `dereth-pack` for
//! which land a world is on and which files its months name, `dereth-assets` for what a landblock says of its rooms and where characters start, and `dereth-primitives`. **Used
//! by** the desk, which shows a month on its own land and says what it changed in the files.
//!
//! **Must never** get anything that nobody asked for, write into a world, or make its host wait for
//! more than a record.

mod borrowed;
mod brought;
mod capture;
mod index;
mod laid;
mod land;
mod month;
mod months;
mod net;
mod own;
mod packed;
mod pair;
mod recipe;
mod store;

pub use borrowed::Lender;
pub use brought::Brought;
pub use index::{Changes, Did, Index, Numbers};
pub use laid::Laid;
pub use land::{LandDid, Tally};
pub use month::{Differ, Month};
pub use months::{Months, Places, State, Whose};
pub use pair::File;
