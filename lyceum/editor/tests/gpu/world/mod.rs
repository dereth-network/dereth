//! The world and its dungeons: a world on older files, dungeon mode and its floors, the flying
//! camera, the links between spawns, the marks on the world view, the move handles and moves of
//! the selection, the server's own spawns given back to the editor's world, and the view from
//! above.

mod classic;
pub(crate) mod dungeon;
mod floors;
mod fly;
mod handles;
mod links;
#[cfg(feature = "live-server-tests")]
mod live_restore;
mod marks;
mod top_down;
