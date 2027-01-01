//! The game's presentation rules: how an appraisal, the character sheet, the coordinates and the
//! target indicator are worded, numbered and placed, for any interface.
//!
//! **Depends on** `dereth-primitives`, the contract (`dereth-client-contract`), whose read-only
//! view the rules are functions of, and the shared rules' arithmetic (`dereth-rules`). **Used by**
//! the runtime (`dereth-client-runtime`), the interfaces' framework (`dereth-ui`), the modern
//! interface (`dereth-ui-screens`), the classic interface (`dereth-classic-ui`) and the world
//! editor (`lyceum-desk`), which shows things as the game does.
//!
//! **Must never** draw on a screen, lay out an element, hold a string table or reach the platform:
//! these are facts about what the game shows, and an interface decides where to show them. Like
//! every core crate it builds for `wasm32-unknown-unknown`.
//!
//! - [`appraisal`]: every line, row and colour an identify shows.
//! - [`character`]: the character information sheet's ladders, breakdowns and its augmentation
//!   and luminance section, composed over whatever string service the interface has.
//! - [`coordinates`]: the player's coordinates as text.
//! - [`icon`]: which pictures the icon of a thing or a spell is made of, and the one made of them.
//! - [`numfmt`], [`inforegion`], [`map`]: numeric grouping, information rows and calendar text.
//! - [`journal`]: the journal's pages, its file's text and its captions.
//! - [`target`]: where the target indicator's brackets and arrows go.

pub mod appraisal;
pub mod character;
pub mod coordinates;
pub mod creation;
pub mod icon;
pub mod inforegion;
pub mod journal;
pub mod map;
pub mod numfmt;
pub mod social;
pub mod spell;
pub mod stats;
pub mod target;
pub mod vendor;

/// Wording and ordering conventions, independent of the connected world's capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayVariant {
    Classic,
    Modern,
}
