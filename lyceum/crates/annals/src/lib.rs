//! The annals of a world: every row its base and dated patches hold, compiled once and kept in
//! memory, so any item reads as it stood in any month, with its history, and a change is tried
//! without writing a file.
//!
//! **Depends on** the pack format (`dereth-pack`), whose rules of folding it keeps to, a world's own
//! records (`dereth-artwork`) for which numbers those can have, and the shared maths
//! (`dereth-primitives`). **Used by** the world editor, its command line and its
//! window.
//!
//! **Must never** name a game's kinds of row, fields or values: what there is comes from the
//! server's tools at run time ([`schema::Schema`]), and so does what it says ([`meaning`]).
//!
//! A world repository is a base and a lineage of dated patches, each a few packs of rows in many
//! thousands of small files ([`dereth_pack::lineage`]). Folding all of it to look at one month
//! takes a minute; looking at the next month takes another. The annals are made for looking and
//! changing instead:
//!
//! - **Compiled by layer** ([`store`]). A layer's files are read once into a compact form and
//!   kept in a cache; opening reads that, and only a layer whose files changed is read again.
//! - **Linked by item.** Every row of one item lies side by side in the order of the layers, its
//!   names and values held once each, so an item's history is one short run of memory.
//! - **Folded one item at a time** ([`run`]). What `dereth_pack::fold` does to a whole world it
//!   does to each item alone, so an item is folded when it is looked at, and a whole month of the
//!   world is every item folded side by side on all cores, in milliseconds.

pub mod along;
mod already;
pub mod amend;
pub mod answer;
mod apart;
pub mod ask;
pub mod asking;
pub mod atlas;
pub mod brought;
pub mod carried;
pub mod change;
pub mod characters;
pub mod check;
mod columns;
mod compile;
pub mod crafts;
pub mod draft;
pub mod edit;
pub mod entries;
pub mod evidence;
mod far;
pub mod faults;
pub mod find;
pub mod grounds;
pub mod habits;
pub mod intern;
pub mod laws;
pub mod lines;
pub mod lists;
pub mod lost;
pub mod made;
pub mod meaning;
pub mod merges;
pub mod months;
pub mod new_pack;
pub mod nothing;
pub mod odds;
pub mod ops;
pub mod outcome;
pub mod own;
pub mod parcel;
pub mod patterns;
pub mod pieces;
pub mod records;
pub mod refs;
pub mod related;
mod renumbered;
pub mod reply;
pub mod repository;
pub mod rounds;
pub mod rows;
pub mod rule;
pub mod run;
mod said;
pub mod save;
pub mod schema;
pub mod scores;
pub mod script;
pub mod shapes;
pub mod shifts;
pub mod stands;
mod stood;
pub mod store;
pub mod sum;
mod systems;
pub mod taken;
pub mod tell;
pub mod timeline;
mod track;
pub mod typing;
pub mod untie;
pub mod value;
pub mod verdict;
pub mod whole;
pub mod words;
pub mod work;
pub mod writing;
pub mod wrongs;

pub use amend::Amended;
pub use answer::Answer;
pub use ask::{Ask, When};
pub use asking::Asking;
pub use atlas::{Atlas, Passage, Site};
pub use change::Change;
pub use compile::Does;
pub use crafts::Crafts;
pub use draft::{Draft, Hand, How, Question, Reason, Spot, View, Why};
pub use entries::Entries;
pub use evidence::{Evidence, Phrase, Sure};
pub use far::Far;
pub use faults::{Checked, Fault, Wrong};
pub use find::{Area, Fields};
pub use habits::{Habits, ListOf};
pub use laws::Law;
pub use lines::Lines;
pub use meaning::Meaning;
pub use months::Months;
pub use ops::{Outlook, Until};
pub use outcome::Outcome;
pub use own::Own;
pub use records::Record;
pub use refs::{Named, Refs, Use};
pub use reply::Reply;
pub use rule::{Deed, Fate, Plan, Rule, Would};
pub use run::{By, Event, Read, Settles, Standing, State};
pub use schema::{FieldOf, Schema, Type};
pub use store::{
    Annals, ItemId, Lacks, Layer, NameId, Opening, Pack, Row, RowId, Stopped, ValueId,
};
pub use sum::{End, Holds, Open, Sum};
pub use timeline::{Ripple, Timeline};
pub use value::Val;
pub use verdict::{Say, Verdict, Verdicts};
pub use words::Words;
pub use work::{Act, Moved, Turn, What, Work};
pub use writing::Unwritten;
