//! Divergence: V-phasing
//! What a client is sent as something of a phantom it holds changes, and that it is sent nothing
//! else: its look, what it holds, its motion and where it stands, each as any other player's.
//! Fixture: as the module above.

use dereth_network_protocol::phase::{Action, Effect, Subpalette};
use dereth_protocol::movement::MovementVectorUpdate;
use empyrean_entity::enums::{MotionCommand, MotionStance};

use super::*;

/// Zed of cc in a body bb's files have, shown to Bob standing at (70, 110) facing east, still a
/// while: its stand-in id.
fn zed_in_another_shape(net: &mut Net) -> (Address, u32) {
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand_look(net, other_shape(&z, None));
    hand_state(net, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    net.advance(0.5);
    let id = created(net, "bb", "Bob", mb)
        .first()
        .map(|c| c.id.0)
        .expect("Zed is shown");
    net.advance(6.0);
    (z, id)
}

/// The one texture of a look changed for another bb's files have.
fn retextured() -> Vec<TextureChange> {
    vec![TextureChange {
        part: 0,
        old: super::super::STAFF_TEXTURES[0],
        new: super::super::STAFF_TEXTURES[1],
    }]
}

/// Divergence: V-phasing
///
/// A phantom whose colors or textures alone change is described anew (`Item_ObjDescEvent`), each
/// time they do, and is no new object; the same look again, or one that differs only in what this
/// world's files lack, sends nothing; and one that asks for another body and then for the one it has
/// before that could be made is left as it is.
/// Spec: world behavior: what a phantom looks like: a change of its description alone.
#[test]
fn a_phantom_that_changes_its_colors_is_described_anew_and_is_no_new_object() {
    let mut net = alone(|_| {});
    let (z, id) = zed_in_another_shape(&mut net);
    let colors = vec![Subpalette {
        id: super::super::STAFF_PALETTE,
        offset: 0x18,
        length: 8,
    }];
    let looks = [
        Look {
            textures: retextured(),
            ..other_shape(&z, None)
        },
        Look {
            palette: Some(super::super::STAFF_PALETTE),
            subpalettes: colors.clone(),
            ..other_shape(&z, None)
        },
        other_shape(&z, None),
    ];
    for (i, look) in looks.iter().enumerate() {
        let mb = net.mark("bb", "Bob");
        for _ in 0..2 {
            hand_look(&mut net, look.clone());
            net.advance(0.3);
        }
        let descs = got::<ItemObjDescEvent>(&mut net, "bb", "Bob", mb);
        let [d] = descs.as_slice() else {
            panic!("look {i}: described once: {descs:?}");
        };
        assert_eq!(d.id.0, id);
        assert_eq!(
            (d.objdesc.texture_changes.len(), d.objdesc.subpalettes.len()),
            (look.textures.len(), look.subpalettes.len()),
            "look {i}"
        );
        if !look.subpalettes.is_empty() {
            assert_eq!(d.objdesc.palette_id, super::super::STAFF_PALETTE);
            let s = &d.objdesc.subpalettes[0];
            assert_eq!((s.sub_id, s.offset, s.num_colors), (colors[0].id, 0x18, 8));
        }
        assert!(as_shown(&mut net, id, mb).is_empty(), "look {i}: only that");
    }

    let mb = net.mark("bb", "Bob");
    hand_look(
        &mut net,
        Look {
            sound_table: Some(0x2000_7777),
            textures: vec![TextureChange {
                part: 1,
                old: 0x0500_7777,
                new: 0x0500_7778,
            }],
            ..other_shape(&z, None)
        },
    );
    net.advance(6.0);
    assert!(
        got::<ItemObjDescEvent>(&mut net, "bb", "Bob", mb).is_empty()
            && as_shown(&mut net, id, mb).is_empty(),
        "nothing bb could draw changed"
    );

    // Larger, which makes a new object at once; then as it was, which must wait, and larger again.
    hand_look(&mut net, other_shape(&z, Some(1.5)));
    net.advance(0.3);
    let mb = net.mark("bb", "Bob");
    hand_look(&mut net, other_shape(&z, None));
    net.advance(1.0);
    hand_look(&mut net, other_shape(&z, Some(1.5)));
    net.advance(10.0);
    assert!(as_shown(&mut net, id, mb).is_empty(), "it is that already");
}

/// Divergence: V-phasing
///
/// A phantom created afresh is given nothing of what went before: the walk it was on, which would
/// have had to be ended, is over.
/// Spec: world behavior: what a phantom looks like: created afresh where the clients have it.
#[test]
fn a_phantom_created_afresh_is_given_nothing_of_what_went_before() {
    let mut net = alone(|_| {});
    let (z, id) = zed_in_another_shape(&mut net);
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.2);
    let mb = net.mark("bb", "Bob");
    hand_look(&mut net, other_shape(&z, Some(1.2)));
    net.advance(0.3);
    let made = created(&mut net, "bb", "Bob", mb);
    let at = made[0].physicsdesc.position.expect("where it stands");
    assert_eq!(at.frame.origin.x, 73.0, "at the end of its walk");
    let mb = net.mark("bb", "Bob");
    net.advance(9.0);
    let sent = as_shown(&mut net, id, mb);
    assert!(sent.is_empty(), "its walk needs no end: {sent:?}");
}

/// Divergence: V-phasing
///
/// A phantom whose shape changes while it is in the air flies on as it was: it is created afresh
/// only once it has landed, where it landed, and nothing of its flight comes after.
/// Spec: world behavior: what a phantom looks like: created afresh only on the ground.
#[test]
fn a_phantom_that_changes_its_shape_in_the_air_is_created_afresh_once_it_has_landed() {
    let mut net = alone(|_| {});
    let (z, id) = zed_in_another_shape(&mut net);
    hand_state(&mut net, jumping(&z, [0.0, 4.0, 6.0]));
    net.advance(0.05);
    // Before the motion it owes since it left the ground has gone.
    let mb = net.mark("bb", "Bob");
    hand_look(&mut net, other_shape(&z, Some(1.2)));
    net.advance(1.15);
    // Its own motion goes for when it lands, and nothing else.
    let sent = as_shown(&mut net, id, mb);
    assert!(
        sent.iter().all(|(o, _)| *o == 0xF74C),
        "it flies on: {sent:?}"
    );
    hand_state(&mut net, going(&z, 70.0, 114.5, 90.0, None));
    net.advance(0.2);
    let made = created(&mut net, "bb", "Bob", mb);
    let [c] = made.as_slice() else {
        panic!("afresh once it landed: {made:?}");
    };
    assert_eq!((c.id.0, c.physicsdesc.object_scale), (id, Some(1.2)));
    let at = c.physicsdesc.position.expect("where it stands");
    assert_eq!(at.frame.origin.y, 114.5, "where it landed");
    let mb = net.mark("bb", "Bob");
    net.advance(9.0);
    let sent = as_shown(&mut net, id, mb);
    assert!(sent.is_empty(), "and no more: {sent:?}");
}

/// Divergence: V-phasing
///
/// What a phantom holds that did not change sends nothing, beside what did; a look that comes back
/// is told as any change is; and what was put away names nothing any more, so that a player who asks
/// for it is not told it is on another world. An item as see-through as its world says is created
/// so.
/// Spec: world behavior: what a phantom holds: each change alone.
#[test]
fn only_what_changed_of_what_a_phantom_holds_is_sent() {
    let mut net = alone(|_| {});
    let (z, _) = zed_standing(&mut net);
    let shield = HeldItem {
        location: 3,
        name: "Buckler".into(),
        translucency: Some(0.5),
        ..staff()
    };
    let textured = HeldItem {
        textures: retextured(),
        ..staff()
    };
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![staff(), shield.clone()]);
    let first = held_created(&mut net, "Bob", mb);
    let [s, b] = first.as_slice() else {
        panic!("both: {first:?}");
    };
    assert_eq!(s.physicsdesc.bitfield & physics::TRANSLUCENCY, 0, "solid");
    assert_eq!(b.physicsdesc.translucency, Some(0.5));
    assert_ne!(b.physicsdesc.bitfield & physics::TRANSLUCENCY, 0);
    let (staff_id, shield_id) = (s.id.0, b.id.0);
    for item in [textured, staff()] {
        let mb = net.mark("bb", "Bob");
        hand_held(&mut net, &z, vec![item.clone(), shield.clone()]);
        let descs = got::<ItemObjDescEvent>(&mut net, "bb", "Bob", mb);
        let [d] = descs.as_slice() else {
            panic!("the staff's look alone: {descs:?}");
        };
        assert_eq!(d.id.0, staff_id);
        assert_eq!(d.objdesc.texture_changes.len(), item.textures.len());
        assert!(got::<ItemParentEvent>(&mut net, "bb", "Bob", mb).is_empty());
        assert!(all_deleted(&mut net, mb).is_empty());
        assert!(held_created(&mut net, "Bob", mb).is_empty());
    }
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![shield]);
    assert_eq!(all_deleted(&mut net, mb), [staff_id]);
    let w = &net.world("bb").ts.world;
    assert!(!phase::is_phantom(w, staff_id) && phase::is_phantom(w, shield_id));
}

/// Divergence: V-phasing
///
/// A phantom walked to a place shows what its character begins there at once, its walk ended by that
/// one motion, though its place is the one it walks to already.
/// Spec: world behavior: how a phantom moves: any other motion ends its walk.
#[test]
fn a_phantom_that_is_walked_somewhere_plays_what_its_character_begins_there() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.3);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            actions: vec![Action {
                command: MotionCommand::Wave.0,
                speed: None,
            }],
            ..going(&z, 73.0, 110.0, 90.0, None)
        },
    );
    net.advance(10.0);
    let (motions, places) = moves_of(&mut net, id, mb);
    let [wave] = motions.as_slice() else {
        panic!("one motion: {motions:?}");
    };
    let its = wave.decoded_movement().expect("a movement").body;
    let its = its.interpreted.expect("no walk");
    assert_eq!(its.actions.len(), 1, "the wave");
    assert!(places.is_empty(), "it is there: {places:?}");
}

/// Divergence: V-phasing
///
/// A phantom that comes to stand a few steps on in another stance is slid there and takes the
/// stance, once, however long it stood: only one that changes nothing else is walked. So is one that
/// stands on ground too steep to walk here, where a walk would take it nowhere.
/// Spec: world behavior: how a phantom moves: its motion changed, or on ground too steep to walk.
#[test]
fn a_phantom_that_changes_its_stance_or_stands_on_steep_ground_is_never_walked() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            motion: Motion {
                stance: MotionStance::Magic.0,
                ..Motion::standing()
            },
            ..going(&z, 73.0, 110.0, 90.0, None)
        },
    );
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert_eq!(movement_types(&motions), [0], "its stance, no walk");
    let [slide] = places.as_slice() else {
        panic!("slid: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.x, 73.0);

    let mut net = alone_on(&[bob()], |_| {}, steep_east);
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001D, 78.0, 110.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)[0].id.0;
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, state_of(&z, 0x001D, 81.0, 110.0, 20.0));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(motions.is_empty(), "no walk: {motions:?}");
    assert_eq!(places.len(), 1, "{places:?}");
}

/// Divergence: V-phasing
///
/// A running phantom whose character turned a corner is set right as it turns: its new place is
/// measured along its new way, off which the way it ran on lies, though it is no farther behind on
/// the old one than a late place may be.
/// Spec: world behavior: how a phantom moves: a place measured along the way it goes.
#[test]
fn a_running_phantom_that_turned_a_corner_is_set_right_at_once() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    hand_state(&mut net, going(&z, 70.0, 110.0, 90.0, run));
    net.advance(1.0);
    let mb = net.mark("bb", "Bob");
    // Run on to 74 here; its character turned north at 72.
    hand_state(&mut net, going(&z, 72.0, 110.0, 0.0, run));
    net.advance(0.2);
    let (_, places) = moves_of(&mut net, id, mb);
    let [slide] = places.as_slice() else {
        panic!("one place: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.x, 72.0);
    assert!(facing(slide) < 0.1, "facing north");
}

/// Divergence: V-phasing
///
/// The phantom a player has selected is never taken from its client to be made again there, which
/// would lose the selection: coming near with its run still to play, it is sent its place instead.
/// Spec: world behavior: too far off to move: unless the player has it selected.
#[test]
fn the_phantom_a_player_has_selected_is_not_created_again_as_it_comes_near() {
    let mut net = alone(|_| {});
    walk_to(&mut net, "bb", "Bob", 2.0, 2.0);
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x001B, 80.0, 70.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)[0].id.0;
    select(&mut net, "bb", "Bob", id);
    net.advance(3.0);
    for k in 0..3 {
        zed_runs_in(&mut net, &z, id, k);
    }
    let near = zed_runs_in(&mut net, &z, id, 3);
    assert_eq!(
        near,
        (vec![(71.51, 61.51)], vec![], vec![], vec![]),
        "92 m off: its place alone"
    );
}

/// Divergence: V-phasing
///
/// A phantom that leaves the ground while it is walked somewhere, falling off what it stood on or
/// jumping, is walked no more: nothing brings it back to where that walk was to end.
/// Spec: world behavior: how a phantom moves: in the air it is given no place.
#[test]
fn a_phantom_that_leaves_the_ground_while_it_is_walked_is_not_brought_back() {
    let falls_off: &[u32] = &[];
    let jumps: &[u32] = &[0xF74C, 0xF74E, 0xF74C];
    for (jump, sent) in [(None, falls_off), (Some([0.0, 4.0, 6.0]), jumps)] {
        let mut net = alone(|_| {});
        let (z, id) = zed_standing(&mut net);
        hand_state(&mut net, going(&z, 76.0, 110.0, 90.0, None));
        net.advance(0.3);
        let mb = net.mark("bb", "Bob");
        hand_state(
            &mut net,
            PhaseState {
                grounded: false,
                jump,
                ..going(&z, 76.5, 110.0, 90.0, None)
            },
        );
        net.advance(12.0);
        let got = as_shown(&mut net, id, mb);
        let opcodes: Vec<u32> = got.iter().map(|(o, _)| *o).collect();
        assert_eq!(opcodes, sent, "it leaves the ground, and nothing more");
    }
}

/// Divergence: V-phasing
///
/// A phantom's landing is measured from where its flight brings it down: near there it is slid to
/// its place, however far it flew, and so is one told of a moment before its own flight is over,
/// which it glides from as it lands; farther from there than a walk (its character met a wall on the
/// way), it is put there at once; and so is one whose flight has longer to go (its character met a
/// creature, which a phantom passes through), however near, as a client glides nothing in the air.
/// Spec: world behavior: a jump: the landing.
#[test]
fn a_landing_is_measured_from_where_the_flight_came_down() {
    for (secs, y, at_once) in [
        (1.6, 129.0, false),
        (1.4, 129.0, false),
        (1.6, 112.0, true),
        (1.3, 129.0, true),
        (0.4, 110.0, true),
    ] {
        let mut net = alone(|_| {});
        let (z, id) = zed_standing(&mut net);
        let made = created(&mut net, "bb", "Bob", 0);
        let arrival = made[0].physicsdesc.timestamps.teleport;
        // Twelve meters a second for 1.6 seconds: it comes down 19.6 meters on.
        hand_state(&mut net, jumping(&z, [0.0, 12.0, 8.0]));
        net.advance(secs);
        let mb = net.mark("bb", "Bob");
        hand_state(&mut net, going(&z, 70.0, y, 90.0, None));
        net.advance(0.1);
        let (_, places) = moves_of(&mut net, id, mb);
        let [down] = places.as_slice() else {
            panic!("one place: {places:?}");
        };
        assert_eq!(f64::from(down.position.origin.origin.y), y);
        let put = down.position.teleport_timestamp != arrival;
        assert_eq!(put, at_once, "landing at {y} after {secs} s");
        let stopped = got::<MovementVectorUpdate>(&mut net, "bb", "Bob", mb);
        assert_eq!(!stopped.is_empty(), at_once, "put there, its velocity goes");
    }
}

/// Divergence: V-phasing
///
/// A phantom's flight is over when it comes down to the height it lands at here: onto a rock four
/// meters up a while sooner than back to where it left, off it a while later. It is slid to a
/// landing told of about then, and put there at once by one told of well before, or at a height its
/// flight never comes to.
/// Spec: world behavior: a jump: the landing.
#[test]
fn a_flight_is_over_at_the_height_it_comes_down_to() {
    // From the ground to a rock's top, or from it to the ground, or to a top it never rises to.
    for (from, to, up, secs, at_once) in [
        (20.0, 24.0, 10.0, 1.5, false),
        (24.0, 20.0, 4.0, 1.4, false),
        (24.0, 20.0, 4.0, 1.0, true),
        (20.0, 24.0, 8.0, 0.8, true),
    ] {
        let mut net = alone(|_| {});
        let north = if to > 20.0 { 118.0 } else { 110.0 };
        rock(
            &mut net,
            dereth_primitives::Vec3::new(70.0, north, 22.0),
            2.0,
        );
        let z = zed("Zed");
        let mb = net.mark("bb", "Bob");
        hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, from));
        let made = created(&mut net, "bb", "Bob", mb);
        let (id, arrival) = (made[0].id.0, made[0].physicsdesc.timestamps.teleport);
        net.advance(3.0);
        hand_state(
            &mut net,
            PhaseState {
                z: from,
                ..jumping(&z, [0.0, 8.0 / secs, up])
            },
        );
        net.advance(secs);
        let mb = net.mark("bb", "Bob");
        hand_state(&mut net, state_of(&z, 0x001D, 70.0, 118.0, to));
        net.advance(0.1);
        let (_, places) = moves_of(&mut net, id, mb);
        let [down] = places.as_slice() else {
            panic!("one place: {places:?}");
        };
        let height = f64::from(down.position.origin.origin.z);
        assert!((height - to).abs() < 0.02, "at {height}, not {to}");
        let put = down.position.teleport_timestamp != arrival;
        assert_eq!(put, at_once, "from {from} to {to} in {secs} s");
    }
}

/// Divergence: V-phasing
///
/// A phantom that has just landed is slid to the places that come in the two seconds after, never
/// walked: its landing may carry it on.
/// Spec: world behavior: how a phantom moves: it landed less than two seconds ago.
#[test]
fn a_phantom_that_has_landed_is_slid_to_its_next_place_never_walked() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    hand_state(&mut net, jumping(&z, [0.0, 0.0, 4.0]));
    net.advance(0.9);
    hand_state(&mut net, going(&z, 70.0, 110.0, 90.0, None));
    net.advance(0.5);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, going(&z, 71.5, 110.0, 90.0, None));
    net.advance(0.3);
    let (motions, places) = moves_of(&mut net, id, mb);
    assert!(motions.is_empty(), "no walk: {motions:?}");
    let [slide] = places.as_slice() else {
        panic!("one place: {places:?}");
    };
    assert_eq!(slide.position.origin.origin.x, 71.5);
}

/// Divergence: V-phasing
///
/// A phantom sent a few steps on goes there at a walk when its character went no faster than one,
/// and at a run, never a walk, when it did.
/// Spec: world behavior: how a phantom moves: a walk, or a run when it went faster.
#[test]
fn a_phantom_goes_a_few_steps_on_at_the_gait_its_character_had() {
    use dereth_protocol::movement::{MoveToArm, MovementParameters};
    const CAN_WALK: u32 = 0x1;
    const CAN_RUN: u32 = 0x2;
    for (secs, gait) in [(3.0, CAN_WALK), (0.6, CAN_RUN)] {
        let mut net = alone(|_| {});
        let (z, id) = zed_standing(&mut net);
        // Sent its place now: it goes the next five meters in `secs`.
        hand_state(&mut net, going(&z, 70.5, 110.0, 90.0, None));
        net.advance(secs);
        let mb = net.mark("bb", "Bob");
        hand_state(&mut net, going(&z, 75.5, 110.0, 90.0, None));
        net.advance(0.1);
        let (motions, _) = moves_of(&mut net, id, mb);
        let [walk] = motions.as_slice() else {
            panic!("one movement: {motions:?}");
        };
        let body = walk.decoded_movement().expect("a movement").body;
        let Ok(Some(MoveToArm::MoveToPosition {
            params: MovementParameters::MoveTo { bitfield, .. },
            ..
        })) = body.decode_move_to()
        else {
            panic!("a move to a position: {body:?}");
        };
        assert_eq!(bitfield & (CAN_WALK | CAN_RUN), gait, "5 m in {secs} s");
    }
}

/// Divergence: V-phasing
///
/// A phantom leaves the ground standing, whatever its character was doing (the client keeps the
/// velocity of a body that stands), and an ordinary effect or sound played on it has it created
/// afresh as little as any player.
/// Spec: world behavior: a jump: standing in its stance, then its velocity.
#[test]
fn a_running_phantom_jumps_standing_and_an_ordinary_effect_changes_nothing_of_it() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let run = Some(MotionCommand::RunForward);
    hand_state(&mut net, going(&z, 70.0, 110.0, 90.0, run));
    net.advance(0.2);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            grounded: false,
            jump: Some([4.0, 0.0, 6.0]),
            ..going(&z, 70.8, 110.0, 90.0, run)
        },
    );
    net.advance(0.2);
    let up = phantom_messages(&mut net, id, mb);
    let motion = up.iter().find(|(o, _)| *o == 0xF74C).expect("its motion");
    assert_eq!(
        stance_and_forward(motion),
        (
            MotionStance::NonCombat.0 & 0xFFFF,
            MotionCommand::Ready.0 & 0xFFFF
        ),
        "standing"
    );
    hand_state(&mut net, going(&z, 75.0, 110.0, 90.0, None));
    net.advance(3.0);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            effects: vec![Effect {
                script: 138,
                intensity: None,
            }],
            ..going(&z, 75.0, 110.0, 90.0, None)
        },
    );
    net.advance(10.0);
    assert!(as_shown(&mut net, id, mb).is_empty(), "the effect alone");
}

/// Divergence: V-phasing
///
/// Each object a phantom is on a client is a newer one than the last (its instance stamp), so that
/// the client takes it for a new object and nothing said of the one before it is taken for it. It is
/// shown once its world has said how it looks and where it stands, and not before.
/// Spec: world behavior: a phantom's ids and stamps.
#[test]
fn a_phantom_that_comes_again_is_a_newer_object() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mut stamps = Vec::new();
    for _ in 0..3 {
        let mb = net.mark("bb", "Bob");
        hand_look(&mut net, look_of(&z));
        net.advance(1.0);
        assert!(created(&mut net, "bb", "Bob", mb).is_empty(), "nowhere yet");
        hand_state(&mut net, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
        net.advance(0.5);
        let made = created(&mut net, "bb", "Bob", mb);
        let [c] = made.as_slice() else {
            panic!("shown once its state comes: {made:?}");
        };
        stamps.push(c.physicsdesc.timestamps.instance);
        net.hub_hands_phase(
            "bb",
            &PhaseMessage::Gone {
                who: vec![z.clone()],
            },
        );
        net.advance(0.1);
        let gone = got::<ItemDeleteObject>(&mut net, "bb", "Bob", mb);
        assert_eq!(gone.len(), 1, "gone at once");
        assert_eq!(gone[0].instance_sequence, stamps[stamps.len() - 1]);
    }
    assert!(stamps.windows(2).all(|s| s[1] > s[0]), "newer: {stamps:?}");
}

/// Divergence: V-phasing
///
/// A phantom whose character goes where this world has loaded no land is nowhere here: it goes at
/// once from the clients that hold it, the world loads nothing for it, and it is back when its
/// character is.
/// Spec: world behavior: where it stands: nowhere this world has nothing.
#[test]
fn a_phantom_that_goes_where_this_world_has_no_land_goes_at_once() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &z, state_of(&z, 0x0005, 3.0, 100.0, 20.0));
    let id = created(&mut net, "bb", "Bob", mb)[0].id.0;
    let west = u32::from(HOME) - 0x0100;
    let there = PhaseState {
        cell: west << 16 | 0x003D,
        ..state_of(&z, 0x003D, 190.0, 100.0, 20.0)
    };
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, there);
    net.advance(0.05);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id], "at once");
    net.advance(1.0);
    assert!(created(&mut net, "bb", "Bob", mb).is_empty());
    let land = net.world("bb").ts.world.physics.land();
    assert!(!land.landblock_resident(CellId(west << 16 | 1).landblock()));
    hand_state(&mut net, state_of(&z, 0x0005, 3.0, 100.0, 20.0));
    net.advance(0.5);
    assert_eq!(created(&mut net, "bb", "Bob", mb).len(), 1, "back");
}

/// Divergence: V-phasing
///
/// A line with nothing in it to show is not heard from a phantom, whatever its world made of it.
/// Spec: world behavior: what a phantom says: as any line of another world's.
#[test]
fn a_line_with_nothing_to_show_is_not_heard() {
    let mut net = alone(|_| {});
    let (z, _) = zed_standing(&mut net);
    let says = |net: &mut Net, text: &str| {
        let mb = net.mark("bb", "Bob");
        net.hub_hands_phase(
            "bb",
            &PhaseMessage::Say {
                who: z.clone(),
                how: Speech::Say,
                text: text.to_owned(),
            },
        );
        net.advance(0.1);
        heard(net, "bb", "Bob", mb, HEAR_SPEECH).len()
    };
    assert_eq!(says(&mut net, " \u{7}\t "), 0);
    assert_eq!(says(&mut net, "well met"), 1);
}
