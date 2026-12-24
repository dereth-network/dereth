//! Divergence: V-phasing
//! What another world, or a hub, may not do: nothing it says makes a phantom faster, louder or
//! larger than a player, leaves one unseen, or has this world send, work or fail without end.
//! Fixture: as the module above.

use dereth_network_protocol::phase::{Action, Effect, Sound};
use empyrean_entity::enums::MotionCommand;
use empyrean_world::federation::commands;
use empyrean_world::federation::phase::Standing;

use super::*;

/// The effects that fade a body from sight, and the one that brings it back.
const HIDE: u32 = 116;
const UN_HIDE: u32 = 117;
const PLAY_EFFECT: u32 = 0xF755;
const PLAY_SOUND: u32 = 0xF750;

fn effect(script: u32) -> Effect {
    Effect {
        script,
        intensity: None,
    }
}

/// Divergence: V-phasing
///
/// Whatever speed, intensity or volume another world says, a phantom moves and acts at most six
/// times its own speed, and its effects and sounds play at most at full strength; a motion at no
/// speed, which a client would never finish, is none.
/// Spec: world behavior: how a phantom moves: no faster than a player could.
#[test]
fn a_phantom_moves_and_sounds_no_faster_or_louder_than_a_player() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            motion: Motion {
                forward: Some(MotionCommand::RunForward.0),
                forward_speed: Some(90.0),
                side: Some(MotionCommand::SideStepRight.0),
                side_speed: Some(0.0),
                ..Motion::standing()
            },
            actions: vec![
                Action {
                    command: MotionCommand::Wave.0,
                    speed: Some(0.0),
                },
                Action {
                    command: MotionCommand::Cheer.0,
                    speed: Some(-70.0),
                },
            ],
            effects: vec![Effect {
                script: 138,
                intensity: Some(80.0),
            }],
            sounds: vec![Sound {
                sound: 20,
                volume: Some(-9.0),
            }],
            ..going(&z, 70.0, 110.0, 90.0, None)
        },
    );
    net.advance(0.2);
    let motions: Vec<MovementSetObjectMovement> = got(&mut net, "bb", "Bob", mb);
    let m = motions.iter().find(|m| m.id.0 == id).expect("its motion");
    let its = m.decoded_movement().expect("a movement").body;
    let its = its.interpreted.expect("its state");
    assert_eq!(its.forward_speed, Some(6.0));
    assert_eq!(its.sidestep_command, None, "a step at no speed is none");
    let speeds: Vec<f32> = its.actions.iter().map(|a| a.speed).collect();
    assert_eq!(speeds, [-6.0], "the wave at no speed is left out");
    let power = |net: &mut Net, opcode: u32| {
        let of = heard(net, "bb", "Bob", mb, opcode);
        let of: Vec<f32> = of
            .iter()
            .filter(|b| b[..4] == id.to_le_bytes())
            .map(|b| f32_at(b, 8))
            .collect();
        of
    };
    assert_eq!(power(&mut net, PLAY_EFFECT), [1.0], "at full strength");
    assert_eq!(power(&mut net, PLAY_SOUND), [0.0]);
}

/// Divergence: V-phasing
///
/// An effect or a motion that fades a body from sight (a recall's, a log out's) leaves no phantom
/// unseen: one still there five seconds later is created afresh, solid; one that its world brought
/// back meanwhile is not.
/// Spec: world behavior: effects: one that fades a body.
#[test]
fn a_phantom_that_faded_and_is_still_there_is_created_afresh() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let fades = [
        PhaseState {
            effects: vec![effect(HIDE)],
            ..going(&z, 70.0, 110.0, 90.0, None)
        },
        PhaseState {
            actions: vec![Action {
                command: MotionCommand::EnterPortal.0,
                speed: None,
            }],
            ..going(&z, 70.0, 110.0, 90.0, None)
        },
    ];
    for state in fades {
        let mb = net.mark("bb", "Bob");
        hand_state(&mut net, state);
        net.advance(4.5);
        assert!(created(&mut net, "bb", "Bob", mb).is_empty(), "not yet");
        net.advance(1.0);
        assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
        let made = created(&mut net, "bb", "Bob", mb);
        assert_eq!(made.len(), 1, "{made:?}");
        net.advance(10.0);
        assert_eq!(created(&mut net, "bb", "Bob", mb).len(), 1, "once");
    }
    let mb = net.mark("bb", "Bob");
    for script in [HIDE, UN_HIDE] {
        hand_state(
            &mut net,
            PhaseState {
                effects: vec![effect(script)],
                ..going(&z, 70.0, 110.0, 90.0, None)
            },
        );
        net.advance(1.0);
    }
    net.advance(9.0);
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "brought back"
    );
}

/// Divergence: V-phasing
///
/// A character said to stand miles up in the air stands on this world's ground at once, as one ten
/// meters up does: nothing is looked for in between.
/// Spec: world behavior: where it stands: at most ten meters down to what it stands on.
#[test]
fn a_character_miles_up_stands_on_the_ground() {
    let mut net = alone(|_| {});
    rock(
        &mut net,
        dereth_primitives::Vec3::new(70.0, 110.0, 20.0 + 2.0),
        2.0,
    );
    let high = shown_at(&mut net, "Hal", 70.0, 110.0, 9_999.0).expect("Hal is shown");
    assert_eq!(high.z, 20.0, "on the ground, not looked for on the rock");
}

/// Divergence: V-phasing
///
/// A state that says at once that its character stands on the ground and that it jumped is taken at
/// its word that it stands: its phantom never leaves the ground, nor falls.
/// Spec: link messages: phasing: a jump only on a state in the air.
#[test]
fn a_jump_of_a_character_that_stands_is_none() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_state(
        &mut net,
        PhaseState {
            jump: Some([4.0, 0.0, 6.0]),
            ..state_of(&z, 0x001D, 70.0, 110.0, 20.0)
        },
    );
    net.advance(3.0);
    let flown = phantom_messages(&mut net, id, mb);
    assert!(flown.is_empty(), "nothing moves it: {flown:?}");
}

/// Divergence: V-phasing
///
/// A hub that hands states without end has them taken at one and a half times its own pace, and no
/// faster: the rest go nowhere, and the character is where the next one says.
/// Spec: link messages: phasing: a world takes states at the pace its hub gave.
#[test]
fn states_handed_without_end_are_taken_at_their_pace() {
    let mut net = alone(|_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    for i in 0..1_000_u32 {
        let far = if i % 2 == 0 { 0.0 } else { 40.0 };
        let state = PhaseMessage::State {
            states: vec![state_of(&z, 0x0015, 60.0, 100.0 - far, 20.0)],
        };
        let w = &mut net.world("bb").ts.world;
        federation::on_link_frame(w, &state.to_json());
    }
    net.advance(0.1);
    assert_eq!(
        phantom_of(&mut net, "bb", "Zed@cc"),
        Some(id),
        "still there"
    );
    let (_, places) = moves_of(&mut net, id, mb);
    assert!(
        (1..=61).contains(&places.len()),
        "at most sixty at once: {}",
        places.len()
    );
    net.advance(5.0);
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, state_of(&z, 0x0015, 62.0, 118.0, 20.0));
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, id, mb);
    assert_eq!(
        places.last().map(|p| p.position.origin.origin.y),
        Some(118.0)
    );
}

/// Divergence: V-phasing
///
/// One world may bring this one a thousand new names at once, each kept for good for its phantom's
/// id, and a thousand more an hour: past that its new characters are not shown yet, those already
/// named are, and another world's are too.
/// Spec: world behavior: stand-in ids: a thousand new names an hour from each world.
#[test]
fn a_world_brings_only_so_many_new_names() {
    let mut net = alone(|p| p.most = 2_000);
    let name = |i: u32| {
        let c = |n: u32| char::from(b'a' + u8::try_from(n % 26).expect("a letter"));
        format!("Q{}{}{}", c(i / 676), c(i / 26), c(i))
    };
    let mb = net.mark("bb", "Bob");
    let crowd: Vec<Address> = (0..1_050).map(|i| zed(&name(i))).collect();
    for part in crowd.chunks(75) {
        let looks = part.iter().map(look_of).collect();
        let states = part
            .iter()
            .map(|who| state_of(who, 0x001D, 70.0, 110.0, 20.0))
            .collect();
        net.hub_hands_phase("bb", &PhaseMessage::Look { looks });
        net.hub_hands_phase("bb", &PhaseMessage::State { states });
    }
    net.advance(2.0);
    assert_eq!(created(&mut net, "bb", "Bob", mb).len(), 1_000);
    let other = Address::parse("Dee@dd").expect("an address");
    hand(
        &mut net,
        &other,
        state_of(&other, 0x001D, 71.0, 110.0, 20.0),
    );
    assert!(
        phantom_of(&mut net, "bb", "Dee@dd").is_some(),
        "dd's are named"
    );
}

/// Divergence: V-phasing
///
/// A hub says how a character looks before anything else of it: whatever it says of one whose look
/// never came takes no place here, and nobody is shown it.
/// Spec: link messages: phasing: a character's look goes first.
#[test]
fn a_character_whose_look_never_came_takes_no_place() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    hand_state(&mut net, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    hand_held(&mut net, &z, vec![staff()]);
    let details = Details {
        who: z.clone(),
        level: Some(50),
        heritage: None,
        gender: None,
        title: None,
        face: None,
    };
    let say = PhaseMessage::Say {
        who: z.clone(),
        how: Speech::Say,
        text: "anybody".to_owned(),
    };
    for m in [
        PhaseMessage::Details {
            details: vec![details],
        },
        say,
        PhaseMessage::Gone { who: vec![z] },
    ] {
        net.hub_hands_phase("bb", &m);
        net.advance(0.3);
        assert_eq!(net.world("bb").ts.world.federation.phase.phantom_count(), 0);
    }
    assert!(created(&mut net, "bb", "Bob", mb).is_empty());
}

/// The room of HOME [`FaultyLand`] fails at.
const FAULTY_ROOM: u32 = 0x0199;

/// Land that fails, as a fault in the server would, when it is asked for [`FAULTY_ROOM`].
struct FaultyLand(dereth_physics::StaticLandSource);

impl dereth_physics::LandSource for FaultyLand {
    fn landblock(
        &self,
        id: dereth_primitives::LandblockId,
    ) -> Option<Arc<dereth_physics::LandblockCollision>> {
        self.0.landblock(id)
    }
    fn height_table(&self) -> &[f32; dereth_physics::globals::LAND_HEIGHT_TABLE_LEN] {
        self.0.height_table()
    }
    fn env_cell(&self, cell: CellId) -> Option<Arc<dereth_physics::EnvCellGeometry>> {
        assert!(cell.0 & 0xFFFF != FAULTY_ROOM, "a fault on purpose");
        self.0.env_cell(cell)
    }
}

/// Divergence: V-phasing
///
/// A fault in phasing never reaches the world: it is logged, the phantoms go, and phasing goes on
/// by itself ten seconds later, everybody shown again; the third within an hour stops it until an
/// operator switches it on. The world, and the rest of the network, go on all the while.
/// Spec: world behavior: the world comes first.
#[test]
fn a_fault_in_phasing_takes_the_phantoms_down_and_never_the_world() {
    let mut land = dereth_physics::StaticLandSource::linear();
    land.add_flat_block(dereth_primitives::LandblockId(HOME), 10);
    let mut net = alone_over(&[bob()], |_| {}, Arc::new(FaultyLand(land)));
    let (z, y) = (zed("Zed"), zed("Yan"));
    for fault in 1..=3 {
        hand(&mut net, &y, state_of(&y, 0x001D, 72.0, 110.0, 20.0));
        let id = phantom_of(&mut net, "bb", "Yan@cc").expect("Bob sees Yan");
        let mb = net.mark("bb", "Bob");
        hand(&mut net, &z, state_of(&z, FAULTY_ROOM, 70.0, 110.0, 20.0));
        assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id], "fault {fault}");
        let standing = phase::standing(&net.world("bb").ts.world);
        let expected = if fault < 3 {
            Standing::Paused
        } else {
            Standing::Stopped
        };
        assert_eq!(standing, expected, "fault {fault}");
        // The world goes on: Bob moves, speaks, and asks the network how it is.
        let mb = net.mark("bb", "Bob");
        walk_to(&mut net, "bb", "Bob", 61.0, 100.0);
        net.say("bb", "Bob", "still here");
        assert_eq!(heard(&mut net, "bb", "Bob", mb, HEAR_SPEECH).len(), 1);
        net.advance(10.0);
        let on = phase::phases(&net.world("bb").ts.world);
        assert_eq!(on, fault < 3, "fault {fault}: goes on by itself");
    }
    net.advance(600.0);
    assert!(!phase::phases(&net.world("bb").ts.world), "off for good");
    let words = ["phase".to_owned(), "on".to_owned()];
    commands::admin(&mut net.world("bb").ts.world, &words);
    hand(&mut net, &y, state_of(&y, 0x001D, 72.0, 110.0, 20.0));
    assert!(phantom_of(&mut net, "bb", "Yan@cc").is_some(), "on again");
}
