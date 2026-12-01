//! ACE: Source/ACE.Server/WorldObjects/Player_Use.cs::HandleActionUseItem
//! (real-content) A portal the character cannot reach (hung above the ground) leaves nothing set
//! that stops a later portal use from teleporting, for a player and for a player killer, whose
//! body walks the move-to on the server.
//! Fixture: virtual-time bots, retail dats and world.pack.

// The move-to chains: Player_Move.cs::CreateMoveToChain, Player_Move2.cs::CreateMoveToChain2.
#![allow(clippy::disallowed_methods)]

#[cfg(feature = "real-content")]
mod real {
    use dereth_primitives::ObjectId;
    use dereth_protocol::items::InventoryUseEvent;
    use dereth_protocol::login::CharacterLoginCompleteNotification;
    use dereth_protocol::objects::EffectsPlayerTeleport;
    use empyrean_entity::enums::{PlayerKillerStatus, PropertyInt};
    use empyrean_entity::{ObjectGuid, Position};
    use empyrean_testkit::decode;
    use empyrean_world::physics::phys_ext;
    use empyrean_world::world_objects::player_tick;

    use crate::support::real_content_bot::real::{autonomous, create_character, Loop};

    /// Holtburg's "Portal to Town Network" (outdoors, west of the life stone).
    const TOWN_NETWORK_PORTAL: u32 = 43065;

    /// Waits for the teleport since `mark`, then leaves portal space as the client does.
    fn arrive(l: &mut Loop, mark: usize) {
        let id = l.id;
        assert!(
            l.ts.run_until(5.0, |ts| !decode::all_of::<EffectsPlayerTeleport>(
                &ts.received_raw(id)[mark..]
            )
            .is_empty()),
            "the character is teleported"
        );
        l.collect_not_ported();
        l.advance(1.0);
        l.action(&CharacterLoginCompleteNotification);
        l.advance(3.0);
    }

    /// The portal and where it stands, with the character just arrived beside it.
    fn beside_the_portal() -> (Loop, ObjectGuid, Position) {
        let mut l = create_character(&[44, 6, 21, 22, 24]);
        l.enter_world();
        let mark = l.mark();
        l.admin_command("@teleloc 0xA9B40003 16.4 55.6 78.2");
        arrive(&mut l, mark);
        let portal = *l
            .nearby_wcid(TOWN_NETWORK_PORTAL)
            .first()
            .expect("the Portal to Town Network");
        let at = l.location_of(portal);
        (l, portal, at)
    }

    /// Puts `o` at `at`, on the server and in its body.
    fn place(l: &mut Loop, o: ObjectGuid, at: Position) {
        l.ts.world
            .objects
            .get_mut(o)
            .expect("placed")
            .set_location(Some(at));
        let h =
            l.ts.world
                .objects
                .get(o)
                .and_then(|o| o.phys)
                .expect("a body");
        phys_ext::set_position(&mut l.ts.world, h, &phys_ext::to_physics_position(&at));
    }

    /// Uses the portal and walks toward where it stands, a quarter metre every 0.1 s as a
    /// client's reports, for up to `secs`; answers how many teleports followed.
    fn use_and_walk(l: &mut Loop, portal: ObjectGuid, at: &Position, secs: f64) -> usize {
        let mark = l.mark();
        l.action(&InventoryUseEvent {
            object: ObjectId(portal.full()),
        });
        let id = l.id;
        let teleports = |l: &Loop| {
            decode::all_of::<EffectsPlayerTeleport>(&l.ts.received_raw(id)[mark..]).len()
        };
        let mut waited = 0.0;
        while waited < secs && teleports(l) == 0 {
            let mut to = l.location();
            let (dx, dy) = (at.position_x - to.position_x, at.position_y - to.position_y);
            let d = dx.hypot(dy);
            if d > 0.01 {
                let step = d.min(0.25);
                to.position_x += dx / d * step;
                to.position_y += dy / d * step;
            }
            l.action(&autonomous(&to));
            l.advance(0.1);
            waited += 0.1;
        }
        teleports(l)
    }

    fn a_later_use_still_teleports(player_killer: bool) {
        let (mut l, portal, at) = beside_the_portal();
        if player_killer {
            l.ts.world
                .objects
                .get_mut(l.g)
                .expect("in the world")
                .set_property(
                    PropertyInt::PlayerKillerStatus,
                    PlayerKillerStatus::PK.0.cast_signed(),
                );
            assert!(
                player_tick::fast_tick(&l.ts.world, l.g),
                "the premise: a player killer's body walks the move-to on the server"
            );
        }
        // Hung 6 m above where it stood: the character walks under it and stands there, out of
        // reach, for longer than the move-to's 15 s limit.
        let mut high = at;
        high.position_z += 6.0;
        place(&mut l, portal, high);
        assert_eq!(
            use_and_walk(&mut l, portal, &at, 25.0),
            0,
            "the premise: the hung portal cannot be reached"
        );
        assert!(
            !l.ts
                .world
                .objects
                .get(l.g)
                .expect("in the world")
                .wo
                .world_object
                .teleporting,
            "no teleport was begun"
        );
        // On the ground 3 m from where the character now stands: the next use takes.
        let mut low = l.location();
        low.position_x -= 3.0;
        place(&mut l, portal, low);
        assert_eq!(
            use_and_walk(&mut l, portal, &low, 10.0),
            1,
            "the portal the character can reach teleports it"
        );
    }

    #[test]
    fn a_portal_use_after_one_out_of_reach_still_teleports() {
        a_later_use_still_teleports(false);
    }

    #[test]
    fn a_player_killers_portal_use_after_one_out_of_reach_still_teleports() {
        a_later_use_still_teleports(true);
    }
}
