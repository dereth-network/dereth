//! Players of other worlds of the Dereth Network standing in this one: which objects they are,
//! what they hold, and which of them the player chose not to see.
//!
//! An object is one by what the world describes ([`is_player_of_another_world`]), told each time
//! it is described and kept until it goes. What one holds is told by its holder, however deep,
//! never by its own id. Everything that treats them apart (the picture, the radar, a click, the
//! selection keys, the examine page, the plugins) asks here, so all of it agrees on every object;
//! and with none in the world every answer is the same single look at an empty set.

use std::collections::BTreeSet;

use dereth_client_contract::options::other_worlds::{is_player_of_another_world, Look};
use dereth_primitives::ObjectId;

use crate::weenie::Weenie;
use crate::World;

/// How many holders deep [`World::player_of_another_world`] looks: past any real holding, and a
/// bound on a chain that would loop.
const DEEPEST_HOLDING: usize = 8;

/// The players of other worlds standing in this one.
#[derive(Debug, Default)]
pub(crate) struct OtherWorldPlayers(BTreeSet<ObjectId>);

impl OtherWorldPlayers {
    /// Keep the object just described among them, or not, as its description says.
    pub(crate) fn described(&mut self, w: &Weenie) {
        if is_player_of_another_world(w.id, w.is_player(), &w.pwd.name) {
            self.0.insert(w.id);
        } else {
            self.gone(w.id);
        }
    }

    /// Object `id` left the world.
    pub(crate) fn gone(&mut self, id: ObjectId) {
        self.0.remove(&id);
    }
}

impl World {
    /// The players of other worlds standing in this one now: none on a world that shows none,
    /// which is all a walk over every object needs to ask.
    #[must_use]
    pub fn players_of_other_worlds(&self) -> &BTreeSet<ObjectId> {
        &self.other_world_players.0
    }

    /// Whether object `id` is a player of another world.
    #[must_use]
    pub fn is_player_of_another_world(&self, id: ObjectId) -> bool {
        self.other_world_players.0.contains(&id)
    }

    /// The player of another world object `id` is, or that holds it, however deep. `None` when it
    /// is neither.
    #[must_use]
    pub fn player_of_another_world(&self, id: ObjectId) -> Option<ObjectId> {
        if self.other_world_players.0.is_empty() {
            return None;
        }
        let mut at = id;
        for _ in 0..=DEEPEST_HOLDING {
            if self.is_player_of_another_world(at) {
                return Some(at);
            }
            at = self.physics_parent(at)?.0;
        }
        None
    }

    /// What the player chose not to see: every player of another world, and what each holds,
    /// while Players of Other Worlds is Hidden, and otherwise nothing. The choice is read here, as
    /// it stands now, once for however many objects are then asked about.
    #[must_use]
    pub fn hidden_by_choice(&self) -> HiddenByChoice<'_> {
        let hiding = !self.other_world_players.0.is_empty() && Look::chosen().hides();
        HiddenByChoice(hiding.then_some(self))
    }
}

/// The objects the player chose not to see ([`World::hidden_by_choice`]).
#[derive(Debug, Clone, Copy)]
pub struct HiddenByChoice<'a>(Option<&'a World>);

impl HiddenByChoice<'_> {
    /// Whether object `id` is one of them.
    #[must_use]
    pub fn contains(&self, id: ObjectId) -> bool {
        self.0
            .is_some_and(|w| w.player_of_another_world(id).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::PhysicsSetupFacts;
    use crate::RecordingSink;
    use dereth_client_contract::options::{other_worlds::PLAYERS_OF_OTHER_WORLDS, store};
    use dereth_client_contract::PrefValue;
    use dereth_primitives::ServerTime;
    use dereth_protocol::objects::ObjectCreatePayload;
    use dereth_protocol::types::{physicsdesc::flags, PhysicsDesc, PublicWeenieDesc};
    use dereth_rules::weenie::{bitfield, item_type};

    const NOW: ServerTime = ServerTime(1.0);
    const BODY: u32 = 0x0200_0001;
    const RIGHT_HAND: u32 = 1;

    /// A create for `id`: a body named `name` with `flags`, held by `holder` in its right hand if
    /// any does.
    fn create(id: u32, name: &str, bits: u32, holder: Option<u32>) -> ObjectCreatePayload {
        ObjectCreatePayload {
            id: ObjectId(id),
            physicsdesc: PhysicsDesc {
                bitfield: flags::SETUP | holder.map_or(0, |_| flags::PARENT),
                setup_id: Some(BODY),
                parent: holder.map(|h| (ObjectId(h), RIGHT_HAND)),
                ..PhysicsDesc::default()
            },
            wdesc: PublicWeenieDesc {
                name: name.into(),
                bitfield: bits,
                obj_type: item_type::CREATURE,
                ..PublicWeenieDesc::default()
            },
            ..Default::default()
        }
    }

    fn world(creates: &[ObjectCreatePayload]) -> World {
        let mut w = World::new();
        w.register_physics_setup(
            BODY,
            PhysicsSetupFacts::Ready {
                holding_locations: [RIGHT_HAND].into(),
            },
        );
        for c in creates {
            w.create_or_merge(c, NOW, &mut RecordingSink::default())
                .expect("it is made");
        }
        w
    }

    /// A monster, a corpse or a missile a server numbers in the network's block is never a player
    /// of another world, nor is what it holds, while the player beside it under the next id is,
    /// with what that one holds; and Hidden hides those two alone.
    ///
    /// Behaviour: presentation.other-worlds.one-is-told-by-its-id-its-player-flag-and-its-address-together
    #[test]
    fn a_monster_under_a_stand_in_id_is_not_a_player_of_another_world_and_is_never_hidden() {
        const VISITOR: u32 = 0x6000_0001;
        const WAND: u32 = 0x6F00_0001;
        const MONSTER: u32 = 0x6000_0002;
        const CLUB: u32 = 0x6000_0003;
        const CORPSE: u32 = 0x6000_0004;
        const STRAY: u32 = 0x6F00_0002;
        let w = world(&[
            create(VISITOR, "Bob@coldeve", bitfield::PLAYER, None),
            create(WAND, "Wand", 0, Some(VISITOR)),
            create(MONSTER, "Drudge Prowler", bitfield::ATTACKABLE, None),
            create(CLUB, "Club", 0, Some(MONSTER)),
            create(CORPSE, "Corpse of Bob@coldeve", bitfield::CORPSE, None),
            create(STRAY, "Wand", 0, None),
        ]);
        assert_eq!(
            w.players_of_other_worlds()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ObjectId(VISITOR)]
        );
        store::init();
        assert!(store::set_value(
            PLAYERS_OF_OTHER_WORLDS,
            PrefValue::Int(Look::Hidden.value())
        ));
        for (id, theirs) in [
            (VISITOR, true),
            (WAND, true),
            (MONSTER, false),
            (CLUB, false),
            (CORPSE, false),
            (STRAY, false),
        ] {
            let id = ObjectId(id);
            assert_eq!(
                w.player_of_another_world(id),
                theirs.then_some(ObjectId(VISITOR)),
                "{id:?}"
            );
            assert_eq!(w.hidden_by_choice().contains(id), theirs, "{id:?} hidden");
        }
        for look in [Look::Solid, Look::Faded] {
            assert!(store::set_value(
                PLAYERS_OF_OTHER_WORLDS,
                PrefValue::Int(look.value())
            ));
            assert!(
                !w.hidden_by_choice().contains(ObjectId(VISITOR)),
                "{look:?}"
            );
        }
        store::clear();
    }

    /// The newest description decides, whichever message brought it, and an object that leaves
    /// takes its place among them with it, so a monster given the same id after is a monster.
    ///
    /// Behaviour: presentation.other-worlds.one-is-told-by-its-id-its-player-flag-and-its-address-together
    #[test]
    fn the_newest_description_decides_and_one_that_leaves_is_forgotten() {
        const ID: u32 = 0x6000_0001;
        let id = ObjectId(ID);
        let visitor = create(ID, "Bob@coldeve", bitfield::PLAYER, None);
        let monster = create(ID, "Drudge Prowler", bitfield::ATTACKABLE, None);
        let mut w = world(std::slice::from_ref(&visitor));
        assert!(w.is_player_of_another_world(id));

        // Described again where it stands, then made again.
        let _ = w.create_or_merge(&monster, NOW, &mut RecordingSink::default());
        assert!(!w.is_player_of_another_world(id), "merged");
        w.recreate(&visitor, NOW, &mut RecordingSink::default())
            .expect("it is made");
        assert!(w.is_player_of_another_world(id), "made again");

        w.delete_object(id, NOW, &mut RecordingSink::default());
        assert!(w.players_of_other_worlds().is_empty(), "gone");
        w.create_or_merge(&monster, NOW, &mut RecordingSink::default())
            .expect("it is made");
        assert!(!w.is_player_of_another_world(id), "another with its id");
    }

    /// What a player of another world holds is theirs, whatever is held on it in turn, until it is
    /// let go of; a holding that goes round in a circle belongs to nobody.
    ///
    /// Behaviour: presentation.other-worlds.what-they-hold-is-drawn-and-chosen-as-they-are
    #[test]
    fn what_a_player_of_another_world_holds_is_theirs_however_deep_until_it_is_let_go_of() {
        const VISITOR: u32 = 0x6000_0007;
        const WAND: u32 = 0x8000_0010;
        const GEM: u32 = 0x8000_0011;
        const LOCAL: u32 = 0x5000_0007;
        const SWORD: u32 = 0x8000_0012;
        let mut w = world(&[
            create(VISITOR, "Bob@coldeve", bitfield::PLAYER, None),
            create(LOCAL, "Ann", bitfield::PLAYER, None),
            create(WAND, "Wand", 0, Some(VISITOR)),
            create(GEM, "Gem", 0, Some(WAND)),
            create(SWORD, "Sword", 0, Some(LOCAL)),
        ]);
        let holder = |w: &World, id: u32| w.player_of_another_world(ObjectId(id));
        assert_eq!(holder(&w, WAND), Some(ObjectId(VISITOR)));
        assert_eq!(holder(&w, GEM), Some(ObjectId(VISITOR)));
        assert_eq!(holder(&w, SWORD), None, "a person of this world's");
        assert_eq!(holder(&w, LOCAL), None);

        w.unset_physics_parent(ObjectId(WAND), NOW);
        assert_eq!(holder(&w, WAND), None, "let go of");
        assert_eq!(holder(&w, GEM), None, "and what is on it");
        assert!(w.set_physics_parent(ObjectId(WAND), ObjectId(GEM), RIGHT_HAND, NOW));
        assert_eq!(holder(&w, WAND), None, "held in a circle");
    }
}
