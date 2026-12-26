//! Divergence: V-world-lists
//! The lists a world publishes are answered to a client whose character is in the world, as they
//! are at the character screen.
//! Fixture: the crafting fixture's server and character.

use std::sync::{Arc, OnceLock};

use dereth_primitives::NetQueue;
use dereth_protocol::admin::{WorldListAnswer, WorldListQuery, WorldListStatus};
use empyrean_world::managers::world_lists::PublishedLists;

use crate::crafting::recipes_tinkering_salvage::{join, server, ALPHA};

#[test]
fn a_character_in_the_world_is_answered_for_the_worlds_lists() {
    let mut ts = server();
    ts.world.world_lists = Some(Arc::new(OnceLock::from(PublishedLists::of("a", "b"))));
    let (id, _) = join(&mut ts, "alpha", ALPHA, 100);
    ts.send_message(id, NetQueue::ClientCache, &WorldListQuery::default());
    ts.advance(0.1);
    let answers = ts.received::<WorldListAnswer>(id);
    assert_eq!(answers.len(), 1);
    assert_eq!(
        (answers[0].status, answers[0].count, answers[0].size),
        (WorldListStatus::Part, 1, 1)
    );
}
