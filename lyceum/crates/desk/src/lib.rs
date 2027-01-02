//! The world editor's workspace: a world opened at any of its months, its things in lists and
//! forms a person types into, and their changes.
//!
//! **Depends on** the annals (`lyceum-annals`), the view of the world its map shows
//! (`lyceum-stage`), the data files of its months (`lyceum-dats`), where they are downloaded from
//! (`dereth-datfetch`), what the world brings of its own (`dereth-artwork`, `lyceum-foundry`) and
//! where in its files that is wrong (`dereth-pack`), what draws a thing as it looks
//! (`lyceum-looks`), what a month is played with (`lyceum-play`), the widgets (`lyceum-widgets`), the window (`lyceum-window`),
//! `dereth-primitives` (ids, places and turns), `dereth-assets` (what a world calls the points its
//! characters start at, and the tables of the files), `dereth-progression` (what a talk is asked
//! and answered in) and `dereth-presentation` with `dereth-client-contract` and `dereth-rules`
//! (which pictures the game makes an icon of).
//! **Used by** the world editor.
//!
//! **Must never** make the window wait: what takes longer than a frame is worked out on another
//! thread, and the window shows what it last knew until the answer is there.
//!
//! # How it works
//!
//! A [`World`] is opened once and never changes. A person's changes belong to one thread, the
//! [`Doer`](doer::Doer): it is told what to do and answers with a new [`Picture`], the world with
//! the changes in. The window holds the last picture and shows nothing else, so a list, a form and
//! a job in the background always read one world, whatever is being changed meanwhile.
//!
//! What a panel shows it reads from [`Now`](panel::Now): the world, the picture, the month being
//! worked in. What a person does in it comes back as a [`Wish`](panel::Wish), which the workspace
//! grants when the frame is laid out. So no panel changes anything another reads, and each is
//! tried alone.
//!
//! What is asked of a whole world, a list of all its weapons say, is a job
//! ([`Slot`](job::Slot)): the newest question wins, and the last answer is shown until it is there.

mod art;
mod away;
mod before;
mod bring;
pub mod cast;
pub mod census;
mod center;
mod desk;
pub mod doer;
mod draw;
mod files;
mod hands;
mod hangs;
mod icons;
pub mod job;
mod judged;
mod left;
mod lend;
mod lists;
mod made;
mod map;
mod missing;
mod new_update;
mod notes;
mod offers;
mod outing;
mod own_land;
mod page;
pub mod panel;
mod paths;
mod pick;
mod playing;
mod room;
mod shape;
pub mod shelf;
mod side;
mod span;
mod stands;
mod starts;
mod status;
mod taste;
pub mod theirs;
pub mod thing;
mod trip;
mod trying;
mod typed;
mod verbs;
mod watch;
mod whereabouts;
mod world;

pub use desk::{
    At, Desk, Gets, Given, Land, Lands, Opening, Others, Reads, Reveals, Shared, Takes,
};
pub use doer::{Picture, TRIES};
pub use files::{lack, lack_borrowed, Act, Said};
pub use lyceum_dats::Places;
pub use page::arrive::{arrivals, Arrival};
pub use page::{Among, Are, Asked, Inside, Life, Making, Many, Page, Recipe, Rules};
pub use pick::Pick;
pub use playing::{Ask, Playing};
pub use room::Room;
pub use trying::Tryout;
pub use watch::WATCHES;
pub use world::{Month, World};
