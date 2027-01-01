//! What the tests share: a small world, the window it is open in, and what its months are played
//! with.

use std::sync::Arc;

use lyceum_desk::Playing;

use played::{Fakes, Stage};
use small::Scratch;

#[path = "../../../../play/tests/cpu/common.rs"]
pub mod played;
pub mod small;
#[path = "../../../../stage/tests/toy.rs"]
pub mod toy;

/// The programs of `stage`, to play the months of the world in `s` with.
pub fn plays(s: &Scratch, stage: &Arc<Stage>) -> Option<Playing> {
    Some(Playing {
        programs: Arc::new(Fakes(Arc::clone(stage))),
        world: s.path().join("small/world.toml"),
        folder: s.path().join("played"),
        characters: Some(s.path().join("characters")),
    })
}
