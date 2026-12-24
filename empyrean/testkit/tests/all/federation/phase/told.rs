//! Divergence: V-phasing
//! What a world says of its own characters where their clients say nothing new: one the world
//! itself walks somewhere, one that runs against something, one that dies, one whose client is
//! lost, and one that talks without end.
//! Fixture: as the module above.

use dereth_network_protocol::limits::Rate;
use dereth_network_protocol::phase::{LINK_ROOM, SAYS_PER_CHARACTER, SAYS_PER_WORLD};
use dereth_protocol::comms::CommunicationTalkDirectByName;
use empyrean_entity::enums::{MotionCommand, MotionStance};
use empyrean_net::enums::SessionTerminationReason;
use empyrean_world::network::motion::movement_data::Motion;
use empyrean_world::world_objects::{player_death, player_move, world_object_networking};

use super::*;

/// What a state sent since `mark` says Ann does forward, for the last of them.
fn last_forward(net: &Net, mark: usize) -> Option<Option<u32>> {
    let states = states_sent(net, "aa", "Ann@aa", mark);
    states.last().map(|s| s.motion.forward)
}

/// Divergence: V-phasing
///
/// A character its own world walks somewhere (to a thing it uses, say) runs no more by its own
/// client's keys: it is told of as standing, its places carrying it, until its client moves it
/// again.
/// Spec: world behavior: what a world says of its characters: one the world itself moves stands.
#[test]
fn a_character_its_world_walks_somewhere_is_told_of_as_standing() {
    let mut net = Net::new(&[("aa", &[ann(), cy()]), ("bb", &[bob()])]);
    for slug in ["aa", "bb"] {
        net.link(slug);
    }
    net.enter("aa", ann());
    net.enter("aa", cy());
    net.enter("bb", bob());
    net.say("aa", "Ann", "@dn on");
    net.say("bb", "Bob", "@dn on");
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    let mark = net.phase_sent.len();
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.3);
    let walk = Some(MotionCommand::WalkForward.0);
    assert_eq!(last_forward(&net, mark), Some(walk), "she walks");
    let mark = net.phase_sent.len();
    player_move::create_move_to_chain(
        &mut net.world("aa").ts.world,
        ObjectGuid::new(ann().guid),
        ObjectGuid::new(cy().guid),
        Box::new(|_, _| {}),
        None,
        false,
    );
    net.advance(0.3);
    assert_eq!(last_forward(&net, mark), Some(None), "her world walks her");
    let mark = net.phase_sent.len();
    for x in [61.0, 62.0, 63.0] {
        report(&mut net, "aa", "Ann", x, 100.0, 20.0, true);
        net.advance(0.6);
    }
    let on_the_way = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(
        on_the_way.len() >= 3 && on_the_way.iter().all(|s| s.motion.forward.is_none()),
        "her places carry her: {on_the_way:?}"
    );
    assert_eq!(on_the_way.last().map(|s| s.x), Some(63.0));
    let mark = net.phase_sent.len();
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.3);
    assert_eq!(last_forward(&net, mark), Some(walk), "she walks again");
}

/// Divergence: V-phasing
///
/// A character that runs against something (a wall, a creature, a shut door) and comes less than a
/// third of the way its motion carries it is told of as standing, so that no phantom of it runs on
/// through what holds it: after half a second where its world moves its body itself, and after a
/// second and a half where only its client's reports, a second apart, say where it is; once it comes
/// half of that way again, it runs again.
/// Spec: link messages: phasing: a character that runs against something.
#[test]
fn a_character_that_runs_against_something_is_told_of_as_standing_until_it_comes_away() {
    for (moves, not_yet) in [(true, 0.4), (false, 1.4)] {
        let mut net = phased();
        moves_its_players(&mut net, "aa", moves);
        net.advance(1.0);
        let mark = net.phase_sent.len();
        move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
        net.advance(not_yet);
        let walk = Some(MotionCommand::WalkForward.0);
        assert_eq!(last_forward(&net, mark), Some(walk), "not yet");
        net.advance(0.4);
        assert_eq!(last_forward(&net, mark), Some(None), "she comes nowhere");
        comes_away(&mut net, walk);
    }
}

/// Ann, told of as standing where she runs against something at (60, 100), comes a third of a meter
/// in a second, which is no way, and then as far as her walk carries her in one: her motion, `walk`,
/// goes again.
fn comes_away(net: &mut Net, walk: Option<u32>) {
    let mark = net.phase_sent.len();
    report(net, "aa", "Ann", 60.0, 100.33, 20.0, true);
    net.advance(1.0);
    assert!(
        !states_sent(net, "aa", "Ann@aa", mark)
            .iter()
            .any(|s| s.motion.forward.is_some()),
        "a third of a meter is no way"
    );
    report(net, "aa", "Ann", 60.0, 102.93, 20.0, true);
    net.advance(0.3);
    assert_eq!(last_forward(net, mark), Some(walk), "she comes away");
}

/// Divergence: V-phasing
///
/// A character its motion moves says where it is once a second for as long as it is where its last
/// state has it by now, since the worlds that show it carry it on themselves; once it is more than
/// half a meter from there, it says so at once.
/// Spec: link messages: phasing: when a state goes.
#[test]
fn a_moving_character_says_where_it_is_each_second_and_at_once_when_it_is_off_its_course() {
    let mut net = phased();
    moves_its_players(&mut net, "aa", false);
    // Facing north, then walking 2.6 m a second.
    report(&mut net, "aa", "Ann", 60.0, 100.0, 20.0, true);
    net.advance(1.0);
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.5);
    let mark = net.phase_sent.len();
    report(&mut net, "aa", "Ann", 60.0, 101.3, 20.0, true);
    net.advance(0.4);
    let sent = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(sent.is_empty(), "where her start has her: {sent:?}");
    net.advance(0.4);
    let sent = states_sent(&net, "aa", "Ann@aa", mark);
    let [on_course] = sent.as_slice() else {
        panic!("a second after her start: {sent:?}");
    };
    assert!((on_course.y - 101.3).abs() < 1e-3, "{on_course:?}");
    // 0.9 seconds after her last report she should be 2.34 m on, and is 0.7 m short of that.
    net.advance(0.1);
    let mark = net.phase_sent.len();
    report(&mut net, "aa", "Ann", 60.0, 102.94, 20.0, true);
    net.advance(0.3);
    let sent = states_sent(&net, "aa", "Ann@aa", mark);
    let [off_course] = sent.as_slice() else {
        panic!("at once: {sent:?}");
    };
    assert!((off_course.y - 102.94).abs() < 1e-3, "{off_course:?}");
}

/// Divergence: V-phasing
///
/// A character that runs and turns, its client saying nothing all the while, is told of on the way
/// its world moves its body, its place and its heading of one moment and as good as new: also after
/// the position its own world's players are sent once a second.
/// Spec: link messages: phasing: a state's place is where its world has moved its character by now.
#[test]
fn a_character_that_runs_and_turns_is_told_of_on_the_way_it_takes() {
    let start = super::super::outdoor(60.0, 100.0);
    let mut net = Net::on(
        &[("aa", &[(ann(), start)]), ("bb", &[(bob(), start)])],
        &super::super::Land::Running,
    );
    for (slug, who) in [("aa", ann()), ("bb", bob())] {
        net.link(slug);
        net.enter(slug, who);
        net.say(slug, who.name, "@dn on");
        phasing(&mut net, slug, |_| {});
    }
    net.advance(3.0);
    let run = RawMotionState {
        current_holdkey: Some(2),
        forward_command: Some(MotionCommand::WalkForward.0),
        forward_holdkey: Some(2),
        turn_command: Some(MotionCommand::TurnRight.0),
        turn_holdkey: Some(1),
        ..RawMotionState::default()
    };
    move_to_state(&mut net, "aa", "Ann", ann().guid, run);
    let g = ObjectGuid::new(ann().guid);
    let (mut mark, mut told, mut way, mut turned) = (net.phase_sent.len(), 0, 0.0, 0.0);
    let mut was: Option<(f64, f64, f64)> = None;
    for pass in 0..70 {
        net.advance(0.05);
        let w = &net.world("aa").ts.world;
        let body = phys_ext::physics_obj(w, g).expect("her body");
        let at = phys_ext::position(w, body).expect("where it is").frame;
        let (x, y) = (f64::from(at.origin.x), f64::from(at.origin.y));
        let heading = phase::heading_of(at.rotation);
        for s in states_sent(&net, "aa", "Ann@aa", mark) {
            told += 1;
            // Her body goes 0.4 m and turns 7 degrees in one step.
            let off = math::hypot(s.x - x, s.y - y);
            let aside = (s.heading - heading + 540.0).rem_euclid(360.0) - 180.0;
            assert!(
                off < 0.45 && aside.abs() < 8.0 && s.age < 0.051,
                "step {pass}: {off:.2} m and {aside:.0} degrees off: {s:?}"
            );
        }
        mark = net.phase_sent.len();
        if let Some((px, py, ph)) = was {
            way += math::hypot(x - px, y - py);
            turned += (heading - ph).rem_euclid(360.0);
        }
        was = Some((x, y, heading));
    }
    assert!(
        way > 15.0 && turned > 180.0 && told >= 3,
        "she ran {way:.0} m, turned {turned:.0} degrees and was told of {told} times"
    );
}

/// Divergence: V-phasing
///
/// A character its world moves itself, as a world does unless its operator turns that off, that
/// comes off the way its last state has it on (its client said it is elsewhere) is told of at once,
/// where it is, not at the next second.
/// Spec: link messages: phasing: when a state goes.
#[test]
fn a_character_its_world_moves_is_told_of_at_once_when_it_comes_off_its_course() {
    let start = super::super::outdoor(60.0, 100.0);
    let mut net = Net::on(
        &[("aa", &[(ann(), start)]), ("bb", &[(bob(), start)])],
        &super::super::Land::Running,
    );
    for (slug, who) in [("aa", ann()), ("bb", bob())] {
        net.link(slug);
        net.enter(slug, who);
        net.say(slug, who.name, "@dn on");
        phasing(&mut net, slug, |_| {});
    }
    net.advance(3.0);
    let walk = RawMotionState {
        current_holdkey: Some(2),
        forward_command: Some(MotionCommand::WalkForward.0),
        forward_holdkey: Some(2),
        ..RawMotionState::default()
    };
    let mark = net.phase_sent.len();
    move_to_state(&mut net, "aa", "Ann", ann().guid, walk);
    net.advance(0.3);
    assert_eq!(
        states_sent(&net, "aa", "Ann@aa", mark).len(),
        1,
        "her start"
    );
    // A little after it, her client says she is a meter and a half to the side.
    let g = ObjectGuid::new(ann().guid);
    let w = &net.world("aa").ts.world;
    let body = phys_ext::physics_obj(w, g).expect("her body");
    let at = phys_ext::position(w, body)
        .expect("where it is")
        .frame
        .origin;
    let mark = net.phase_sent.len();
    report(&mut net, "aa", "Ann", at.x + 1.5, at.y, at.z, true);
    net.advance(0.3);
    let sent = states_sent(&net, "aa", "Ann@aa", mark);
    let off = sent.first().expect("told of at once");
    assert!(
        (off.x - f64::from(at.x + 1.5)).abs() < 0.5,
        "where her client says: {off:?}"
    );
}

/// Divergence: V-phasing
///
/// A jump begun before anybody watched is known when somebody does: a character still in the air is
/// told of so and lands in its time, and one that jumped long ago stands, though its client's last
/// word, from the air, was that it had no ground under it.
/// Spec: world behavior: a jump: when it is over.
#[test]
fn a_jump_nobody_watched_is_over_in_its_time() {
    let mut net = phased();
    let watched = |net: &mut Net, on: bool| {
        let blocks = if on { vec![HOME] } else { Vec::new() };
        let worlds = vec!["bb".to_owned()];
        net.hub_hands_phase("aa", &PhaseMessage::Watched { blocks, worlds });
        net.advance(0.3);
    };
    let grounded = |net: &Net, mark: usize| -> Vec<bool> {
        let states = states_sent(net, "aa", "Ann@aa", mark);
        states.iter().map(|s| s.grounded).collect()
    };
    for (secs, first) in [(0.1, false), (8.0, true)] {
        watched(&mut net, false);
        let mark = net.phase_sent.len();
        // Leaping east: where that flight would come down is five meters from where she is.
        jump_from(&mut net, [4.0, 0.0, 6.0], 60.0, 100.0);
        net.advance(0.1);
        report(&mut net, "aa", "Ann", 60.0, 100.0, 20.5, false);
        net.advance(secs);
        assert!(grounded(&net, mark).is_empty(), "nobody watches");
        watched(&mut net, true);
        let states = grounded(&net, mark);
        assert_eq!(states.first(), Some(&first), "{secs} s on: {states:?}");
        // Standing, where her world has her by now, not where that old flight came down.
        if first {
            let w = &net.world("aa").ts.world;
            let g = ObjectGuid::new(ann().guid);
            let body = phys_ext::physics_obj(w, g).expect("her body");
            let x = f64::from(
                phys_ext::position(w, body)
                    .expect("where it is")
                    .frame
                    .origin
                    .x,
            );
            let at = states_sent(&net, "aa", "Ann@aa", mark)[0].x;
            assert!((at - x).abs() < 0.5, "told at {at}, her body at {x}");
        }
        net.advance(4.0);
        assert_eq!(grounded(&net, mark).last(), Some(&true), "and she stands");
    }
}

/// Divergence: V-phasing
///
/// While a world's link to the hub is behind, nothing of phasing joins what waits on it, and a tell
/// goes as ever; once it has caught up, the latest of each character goes, as old as it is by then.
/// Spec: link messages: phasing: a world sends its own phase messages only while its link takes them.
#[test]
fn while_its_link_is_behind_a_worlds_tells_go_and_its_phasing_waits() {
    let mut net = phased();
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    net.world("aa").unsent = LINK_ROOM;
    for x in [62.0, 64.0, 66.0] {
        report(&mut net, "aa", "Ann", x, 100.0, 20.0, true);
        net.advance(1.0);
    }
    let w = net.world("aa");
    let tell = CommunicationTalkDirectByName {
        message: "are you there?".into(),
        target_name: "Bob@bb".into(),
    };
    w.ts.send_game_action(w.clients["Ann"], &tell);
    net.advance(0.5);
    assert!(states_sent(&net, "aa", "Ann@aa", mark).is_empty());
    let told = events(&mut net, "bb", "Bob", mb, super::super::TELL);
    assert_eq!(told.len(), 1, "the tell went");
    net.world("aa").unsent = 0;
    net.advance(0.1);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let places: Vec<f64> = states.iter().map(|s| s.x).collect();
    assert!(
        places.len() == 1 && (places[0] - 66.0).abs() < 0.01,
        "the latest alone: {places:?}"
    );
}

/// Divergence: V-phasing
///
/// A gagged character's words and emotes are heard on no other world, as on its own.
/// Spec: world behavior: hearing a phantom: a gagged character says nothing.
#[test]
fn a_gagged_character_is_heard_on_no_other_world() {
    use empyrean_entity::enums::PropertyBool;
    use empyrean_world::world_objects::player;
    let mut net = phased();
    let g = ObjectGuid::new(ann().guid);
    let mut says = |gagged: bool| {
        let mark = net.phase_sent.len();
        let w = &mut net.world("aa").ts.world;
        let o = w.objects.get_mut(g).expect("Ann");
        o.set_property(PropertyBool::IsGagged, gagged);
        player::handle_action_emote(w, g, "waves");
        player::handle_action_soul_emote(w, g, "bows");
        net.say("aa", "Ann", "hello");
        net.advance(0.3);
        let sent = net.phase_sent[mark..].iter();
        sent.filter(|(_, m)| matches!(m, PhaseMessage::Say { .. }))
            .count()
    };
    assert_eq!((says(true), says(false)), (0, 3));
}

/// Divergence: V-phasing
///
/// A character that dies falls dead on the other worlds as on its own, is gone from them when it
/// leaves for its lifestone, and stands there, alive, once it has arrived.
/// Spec: world behavior: who is seen: one between places is seen nowhere.
#[test]
fn a_character_that_dies_lies_dead_then_goes_and_stands_again_where_it_wakes() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let g = ObjectGuid::new(ann().guid);
    let falls_dead = Motion::new(MotionStance::NonCombat, MotionCommand::Dead, 1.0);
    let w = &mut net.world("aa").ts.world;
    world_object_networking::enqueue_broadcast_motion(w, g, &falls_dead, None, None);
    net.advance(3.0);
    let dead = Some(MotionCommand::Dead.0);
    assert_eq!(last_forward(&net, mark), Some(dead), "she lies dead");
    let gone = |net: &Net| {
        net.phase_sent[mark..].iter().any(|(s, m)| {
            s == "aa" && matches!(m, PhaseMessage::Gone { who } if who[0].to_string() == "Ann@aa")
        })
    };
    assert!(!gone(&net), "for as long as her world shows her there");
    player_death::thread_safe_teleport_on_death(&mut net.world("aa").ts.world, g);
    net.advance(0.3);
    assert!(gone(&net), "then she leaves");
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);

    let mark = net.phase_sent.len();
    player_location::on_teleport_complete(&mut net.world("aa").ts.world, g);
    net.advance(2.0);
    assert_eq!(last_forward(&net, mark), Some(None), "she stands again");
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some());
}

/// Divergence: V-phasing
///
/// A character whose client is lost without a word is seen on the other worlds for as long as its
/// own world keeps it, and no longer.
/// Spec: world behavior: who is seen: as its own world shows it.
#[test]
fn a_character_whose_client_is_lost_goes_from_the_other_worlds_with_it() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    let g = ObjectGuid::new(ann().guid);
    let ts = &mut net.world("aa").ts;
    let session = ts.world.net.find_by_account("ann").expect("her session");
    let now = ts.world.now;
    ts.world.net.terminate(
        session,
        SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    for _ in 0..240 {
        net.advance(0.25);
        if net.world("aa").ts.world.objects.get(g).is_none() {
            break;
        }
    }
    assert!(
        net.world("aa").ts.world.objects.get(g).is_none(),
        "her world lets her go"
    );
    net.advance(0.5);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
    assert_eq!(phantom_of(&mut net, "bb", "Ann@aa"), None);
}

/// Divergence: V-phasing
///
/// A character that talks without end is heard on the other worlds at the pace of one character,
/// ten lines at once and then one every two seconds, its own world hearing it all.
/// Spec: link messages: phasing: how much one character may say.
#[test]
fn a_character_that_talks_without_end_is_heard_elsewhere_at_one_characters_pace() {
    let mut net = phased();
    let (mark, ma) = (net.phase_sent.len(), net.mark("aa", "Ann"));
    let w = &mut net.world("aa").ts.world;
    for i in 0..40 {
        empyrean_world::world_objects::player::handle_action_emote(
            w,
            ObjectGuid::new(ann().guid),
            &format!("counts {i}"),
        );
    }
    let said = |net: &Net| {
        net.phase_sent[mark..]
            .iter()
            .filter(|(s, m)| s == "aa" && matches!(m, PhaseMessage::Say { .. }))
            .count()
    };
    let Rate { burst, per_sec } = SAYS_PER_CHARACTER;
    net.advance(0.5);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at_once = burst as usize;
    assert_eq!(said(&net), at_once, "as many as at once");
    assert_eq!(
        heard(&mut net, "aa", "Ann", ma, HEAR_EMOTE).len(),
        40,
        "her own world shows them all"
    );
    net.advance(1.5 / per_sec);
    let w = &mut net.world("aa").ts.world;
    for _ in 0..5 {
        empyrean_world::world_objects::player::handle_action_emote(
            w,
            ObjectGuid::new(ann().guid),
            "goes on",
        );
    }
    net.advance(0.3);
    assert_eq!(said(&net), at_once + 1, "one more in the time for one");
}

/// Divergence: V-phasing
///
/// A line with nothing in it is no line: nothing goes to the other worlds for it.
/// Spec: link messages: phasing: a line is 1 to 500 characters.
#[test]
fn a_line_with_nothing_in_it_goes_nowhere() {
    let mut net = phased();
    let mark = net.phase_sent.len();
    let w = &mut net.world("aa").ts.world;
    for text in ["", " \t ", "well met"] {
        phase::said(w, ObjectGuid::new(ann().guid), Speech::Say, text);
    }
    net.advance(0.3);
    let said: Vec<&str> = net.phase_sent[mark..]
        .iter()
        .filter_map(|(_, m)| match m {
            PhaseMessage::Say { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(said, ["well met"]);
}

/// Divergence: V-phasing
///
/// Lines a hub hands without end, of one character or of a whole world, are heard at a little over
/// the pace of one, whatever hands them; another world's are heard all the while.
/// Spec: world behavior: the world comes first: lines at a little over their pace.
#[test]
fn lines_handed_without_end_are_heard_at_their_pace() {
    let mut net = alone(|_| {});
    let crowd: Vec<Address> = ["Abe", "Bea", "Cal", "Dot", "Eli", "Fay", "Gus", "Hal"]
        .map(zed)
        .into();
    let other = Address::parse("Dee@dd").expect("an address");
    for who in crowd.iter().chain([&other]) {
        hand(&mut net, who, state_of(who, 0x001D, 70.0, 110.0, 20.0));
    }
    let hear = |net: &mut Net, who: &[Address], times: usize| {
        let mb = net.mark("bb", "Bob");
        let w = &mut net.world("bb").ts.world;
        for (_, who) in (0..times).flat_map(|i| who.iter().map(move |w| (i, w))) {
            let line = PhaseMessage::Say {
                who: who.clone(),
                how: Speech::Emote,
                text: "waves".to_owned(),
            };
            federation::on_link_frame(w, &line.to_json());
        }
        net.advance(0.05);
        heard(net, "bb", "Bob", mb, HEAR_EMOTE).len()
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [one, world] = [SAYS_PER_CHARACTER, SAYS_PER_WORLD].map(|r| r.burst as usize);
    let of_one = hear(&mut net, &crowd[..1], 100);
    assert!((one..=one + 2).contains(&of_one), "one's: {of_one}");
    let of_all = of_one + hear(&mut net, &crowd, 100);
    assert!((world..=world + 5).contains(&of_all), "cc's: {of_all}");
    assert_eq!(hear(&mut net, &[other], 1), 1, "dd's");
}
