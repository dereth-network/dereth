//! A month of a world played as it is being made: made ready by the server's import tool, served
//! on this computer alone, and joined by the game with a character made for it.
//!
//! **Depends on** what a character's build is ordered with (`dereth-progression`) and the words for
//! a full disk (`dereth-datfetch`). **Used by** the
//! workspace a world's months are changed in (`lyceum-desk`), the command line (`lyceum-cli`) and
//! the editor (`lyceum-editor`), whose own world's server is talked with the same way.
//!
//! **Must never** hold any of the server's or the client's code: the import tool, the server and
//! the game are programs it starts, reads the answers of and ends. It listens on and joins the
//! loopback only, and touches no server or game it didn't start.
//!
//! | Module | What it does |
//! |---|---|
//! | [`console`] | a server running: its console, what it says, and the questions it is asked |
//! | [`ready`] | a month made ready in a folder, and the server's settings there |
//! | [`who`] | the character a month is played with |
//! | [`recipe`] | what a person's own test character is, as its file holds it |
//! | [`kits`] | what such a character carries besides its gear |
//! | [`cast`] | those characters, each in a file of a folder, and what became of them in a month |
//! | `open` | a month's rows written, made ready and served |
//! | [`play`] | the whole, step by step, on a thread of its own |
//! | [`programs`] | the three programs |
//! | [`rolls`] | what a loot table gives, as a server draws it |
//! | [`tries`] | what a character says and does, and what a loot table gives, tried without the game |
//! | `tidy` | what months that were played leave on the disk, kept small |
//! | `whole` | files written whole or not at all |

pub mod cast;
pub mod console;
pub mod kits;
mod open;
pub mod play;
pub mod programs;
pub mod ready;
pub mod recipe;
pub mod rolls;
mod tidy;
pub mod tries;
pub mod who;
mod whole;

pub use play::{Place, Play, Rows, Seen, Stage, Wanted};
pub use programs::{Programs, Ways};
pub use recipe::Recipe;
pub use rolls::Draw;
pub use tries::{answer, Answer, Ask, Question, Talk, Tried, Tries, ANSWERS};
pub use who::{Own, Who};
