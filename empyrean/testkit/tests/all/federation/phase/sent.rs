//! Divergence: V-phasing
//! What a world sends the hub of its characters, and when: each thing as it changes, all of it
//! again every minute, within the messages' bounds, and nothing of what is over by the time it
//! could go.
//! Fixture: as the module above.

use empyrean_entity::enums::{MotionCommand, MotionStance, PlayScript, PropertyString, Sound};
use empyrean_world::entity::motion::Motion as Shown;
use empyrean_world::federation::commands::PHASED_ON;
use empyrean_world::network::game_messages::messages::{
    game_message_obj_desc_event::game_message_obj_desc_event,
    game_message_script::game_message_script, game_message_sound::game_message_sound,
};

use super::*;

fn anns_id() -> ObjectGuid {
    ObjectGuid::new(ann().guid)
}

/// How many times aa sent the hub Ann's look, her details and what she holds since `mark`.
fn told_of_her(net: &Net, mark: usize) -> [usize; 3] {
    let who = |a: &Address| a.to_string() == "Ann@aa";
    let mut n = [0; 3];
    for (_, m) in net.phase_sent[mark..].iter().filter(|(s, _)| s == "aa") {
        match m {
            PhaseMessage::Look { looks } => n[0] += looks.iter().filter(|l| who(&l.who)).count(),
            PhaseMessage::Details { details } => {
                n[1] += details.iter().filter(|d| who(&d.who)).count();
            }
            PhaseMessage::Held { held } => n[2] += held.iter().filter(|h| who(&h.who)).count(),
            _ => {}
        }
    }
    n
}

/// Divergence: V-phasing
///
/// A character's look, what its world shares of it and what it holds go again every minute though
/// none of it changed, so that one lost on the way is made good, and no oftener.
/// Spec: link messages: phasing: looks, details and held items again every 60 seconds.
#[test]
fn what_a_world_says_of_a_character_goes_again_every_minute() {
    let mut net = phased();
    let mark = net.phase_sent.len();
    net.advance(61.0);
    assert_eq!(told_of_her(&net, mark), [1, 1, 1], "within the first");
    let mark = net.phase_sent.len();
    net.advance(120.0);
    assert_eq!(told_of_her(&net, mark), [2, 2, 2], "in two more");
}

/// Divergence: V-phasing
///
/// A character's new look goes as soon as its own world shows it to the players around it; one its
/// world says nothing of is found within ten seconds.
/// Spec: world behavior: what a world says of its characters: a look as it changes.
#[test]
fn a_new_look_goes_as_soon_as_its_world_shows_it() {
    let mut net = phased();
    let grow = |net: &mut Net, scale: f32, shown: bool| {
        let w = &mut net.world("aa").ts.world;
        let o = w.objects.get_mut(anns_id()).expect("Ann");
        o.set_obj_scale(Some(scale));
        if shown {
            let m = game_message_obj_desc_event(w, anns_id());
            phase::played(w, &[m]);
        }
    };
    // The scales of the looks that went since `mark`.
    let went = |net: &Net, mark: usize| -> Vec<Option<f64>> {
        let sent = net.phase_sent[mark..].iter().filter(|(s, _)| s == "aa");
        let looks = sent.filter_map(|(_, m)| match m {
            PhaseMessage::Look { looks } => Some(looks),
            _ => None,
        });
        looks.flatten().map(|l| l.scale).collect()
    };
    let mark = net.phase_sent.len();
    grow(&mut net, 1.25, true);
    net.advance(0.1);
    assert_eq!(went(&net, mark), [Some(1.25)], "at once");
    let mark = net.phase_sent.len();
    grow(&mut net, 1.5, false);
    net.advance(5.0);
    assert!(went(&net, mark).is_empty(), "nothing said so");
    net.advance(5.5);
    assert_eq!(went(&net, mark), [Some(1.5)], "looked over in time");
}

/// Divergence: V-phasing
///
/// However many one-shot motions, effects and sounds a character begins at once, its state carries
/// the latest eight of each, in the order they came; and one that is put elsewhere before they went
/// is seen where it arrives without them.
/// Spec: link messages: phasing: at most eight of each in a state, the latest kept.
#[test]
fn a_state_carries_the_latest_of_what_a_character_begins() {
    let mut net = phased();
    net.advance(1.0);
    let begins = |net: &mut Net| {
        for i in 0..11 {
            let motion = if i % 2 == 0 {
                MotionCommand::Wave
            } else {
                MotionCommand::Cheer
            };
            let motion = Shown::new(MotionStance::NonCombat, motion, 1.0);
            plays(net, "aa", ann().guid, &motion, false);
        }
        let mut msgs = Vec::new();
        for i in 1..=11 {
            msgs.push(game_message_script(anns_id(), PlayScript(i), 1.0));
            msgs.push(game_message_sound(anns_id(), Sound(100 + i), 0.5));
        }
        phase::played(&mut net.world("aa").ts.world, &msgs);
    };
    let mark = net.phase_sent.len();
    begins(&mut net);
    net.advance(0.3);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let s = states.first().expect("a state goes at once");
    let (wave, cheer) = (MotionCommand::Wave.0, MotionCommand::Cheer.0);
    assert_eq!(
        s.actions.iter().map(|a| a.command).collect::<Vec<_>>(),
        [cheer, wave, cheer, wave, cheer, wave, cheer, wave],
        "the last eight of eleven"
    );
    assert_eq!(
        s.effects.iter().map(|e| e.script).collect::<Vec<_>>(),
        (4..=11).collect::<Vec<u32>>()
    );
    assert_eq!(
        s.sounds
            .iter()
            .map(|s| (s.sound, s.volume))
            .collect::<Vec<_>>(),
        (104..=111).map(|i| (i, Some(0.5))).collect::<Vec<_>>()
    );
    assert!(
        states[1..].iter().all(|s| !s.begins()),
        "once: {:?}",
        &states[1..]
    );

    let mark = net.phase_sent.len();
    begins(&mut net);
    phase::was_put(&mut net.world("aa").ts.world, anns_id());
    net.advance(1.0);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(
        !states.is_empty() && states.iter().all(|s| !s.begins()),
        "over by the time she arrived: {states:?}"
    );
}

/// Divergence: V-phasing
///
/// What waited for a link that went is over when it comes back: a line said just before it went is
/// never heard late, and each world is told afresh of the characters that stand there now.
/// Spec: link messages: phasing: nothing is kept for a link that is down.
#[test]
fn nothing_that_waited_goes_after_the_link_comes_back() {
    let mut net = phased();
    let w = &mut net.world("aa").ts.world;
    phase::said(w, anns_id(), Speech::Say, "too late");
    let mark = net.phase_sent.len();
    net.unlink("aa");
    assert_eq!(phantom_of(&mut net, "bb", "Ann@aa"), None);
    net.link("aa");
    net.advance(3.0);
    let said = net.phase_sent[mark..]
        .iter()
        .filter(|(_, m)| matches!(m, PhaseMessage::Say { .. }))
        .count();
    assert_eq!(said, 0, "the line is over");
    assert!(
        phantom_of(&mut net, "bb", "Ann@aa").is_some(),
        "she is back"
    );
}

/// Divergence: V-phasing
///
/// Which blocks other worlds watch is what the hub says over the link that is up: with the link down
/// a world phases with nobody, and once it is back nothing of any character goes until the hub says
/// so again.
/// Spec: link messages: phasing: nothing is kept for a link that is down.
#[test]
fn nothing_goes_after_the_link_comes_back_until_the_hub_says_what_is_watched() {
    let mut net = alone(|_| {});
    drawn(&mut net, "bb", bob());
    let watched = PhaseMessage::Watched {
        blocks: vec![HOME],
        worlds: vec!["cc".into()],
    };
    let of_bob = |net: &Net, mark: usize| states_sent(net, "bb", "Bob@bb", mark).len();
    net.hub_hands_phase("bb", &watched);
    net.advance(1.0);
    assert!(of_bob(&net, 0) > 0, "Bob is told of");
    net.unlink("bb");
    let phasing_with = |net: &mut Net| net.world("bb").ts.world.federation.phase.worlds().len();
    assert_eq!(phasing_with(&mut net), 0, "with nobody");
    net.link("bb");
    let mark = net.phase_sent.len();
    net.advance(3.0);
    assert_eq!(of_bob(&net, mark), 0, "nobody watches yet");
    net.hub_hands_phase("bb", &watched);
    net.advance(1.0);
    assert!(of_bob(&net, mark) > 0, "and told of again");
}

/// Divergence: V-phasing
///
/// A character put somewhere else in the middle of a jump, and one that left the world running, are
/// seen where they come, standing: neither the jump nor the run goes on there.
/// Spec: world behavior: who is seen: one between places is seen nowhere, and comes anew.
#[test]
fn a_character_that_comes_anew_comes_standing_whatever_it_was_doing() {
    let mut net = phased();
    net.advance(1.0);
    jump_from(&mut net, [0.0, 4.0, 6.0], 60.0, 100.0);
    net.advance(0.3);
    let w = &mut net.world("aa").ts.world;
    let mut to = w
        .objects
        .get(anns_id())
        .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
        .expect("where she is");
    (to.position_x, to.position_y, to.position_z) = (80.0, 60.0, 20.0);
    player_location::teleport(w, anns_id(), &to, false);
    net.advance(0.3);
    let mark = net.phase_sent.len();
    player_location::on_teleport_complete(&mut net.world("aa").ts.world, anns_id());
    net.advance(4.0);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    let there = states.first().expect("she arrives");
    assert!(
        (there.x - 80.0).abs() < 1.0 && (there.y - 60.0).abs() < 1.0,
        "where she was put: {there:?}"
    );
    assert!(
        states.iter().all(|s| s.grounded && s.jump.is_none()),
        "her jump is over: {states:?}"
    );

    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(0.5);
    let w = net.world("aa");
    let c = w.clients["Ann"];
    w.ts.client_mut(c).log_off();
    net.advance(12.0);
    let left = net.world("aa").ts.world.objects.get(anns_id()).is_none();
    assert!(left, "she leaves the world");
    let mark = net.phase_sent.len();
    net.enter("aa", ann());
    net.advance(3.0);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(
        !states.is_empty()
            && states
                .iter()
                .all(|s| s.grounded && s.motion == Motion::standing()),
        "she is back, standing: {states:?}"
    );
}

/// Divergence: V-phasing
///
/// A character that falls is in the air for as long as its client says it has no ground under it,
/// and stands again where its client next says it has: each goes at once, and in between where it
/// falls goes once a second, however often its client says so.
/// Spec: world behavior: what a world says of its characters: on the ground unless its client says
/// otherwise.
#[test]
fn a_character_is_in_the_air_exactly_while_its_client_says_so() {
    let mut net = phased();
    net.advance(1.0);
    let says = |net: &mut Net, z: f32, contact: bool| {
        let mark = net.phase_sent.len();
        report(net, "aa", "Ann", 60.0, 103.0, z, contact);
        net.advance(0.1);
        let states = states_sent(net, "aa", "Ann@aa", mark);
        let [s] = states.as_slice() else {
            panic!("one state at once: {states:?}");
        };
        assert!(s.jump.is_none());
        s.grounded
    };
    assert!(!says(&mut net, 24.0, false), "she falls");
    // Her client says where she falls ten times a second, three seconds long, and her world takes
    // its word for it.
    moves_its_players(&mut net, "aa", false);
    let mark = net.phase_sent.len();
    for i in 1..=30u8 {
        report(
            &mut net,
            "aa",
            "Ann",
            60.0,
            103.0,
            24.0 - f32::from(i) * 0.1,
            false,
        );
        net.advance(0.1);
    }
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(states.iter().all(|s| !s.grounded), "and falls: {states:?}");
    assert!(
        (2..=4).contains(&states.len()),
        "once a second: {}",
        states.len()
    );
    // Past the fifth of a second any two states keep apart.
    net.advance(0.3);
    assert!(says(&mut net, 20.0, true), "she lands");
}

/// Divergence: V-phasing
///
/// A world tells the hub what its players see at most once a second, however often that changes,
/// and ends with what they see last.
/// Spec: link messages: phasing: the view, at most once a second.
#[test]
fn a_world_says_what_its_players_see_at_most_once_a_second() {
    let mut net = alone(|_| {});
    net.advance(2.0);
    let mark = net.phase_sent.len();
    for i in 0..15 {
        let on = if i % 2 == 0 { "off" } else { "on" };
        net.say("bb", "Bob", &format!("@dn phase {on}"));
    }
    net.advance(2.0);
    let views: Vec<usize> = net.phase_sent[mark..]
        .iter()
        .filter_map(|(_, m)| match m {
            PhaseMessage::View { blocks, .. } => Some(blocks.len()),
            _ => None,
        })
        .collect();
    assert!(
        (2..=5).contains(&views.len()),
        "at most one for each of five seconds: {views:?}"
    );
    assert_eq!(views.last(), Some(&0), "off in the end");
}

/// Divergence: V-phasing
///
/// A character between places is told that players of other worlds see it only once it has arrived,
/// and is seen by none until it was told.
/// Spec: world behavior: who takes part: told once, in the world, before it is seen.
#[test]
fn a_character_between_places_is_told_once_it_has_arrived() {
    let mut net = super::super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    let between = |net: &mut Net, yes: bool| {
        let w = &mut net.world("aa").ts.world;
        let o = w.objects.get_mut(anns_id()).expect("Ann");
        o.wo.world_object.teleporting = yes;
    };
    between(&mut net, true);
    let ma = net.mark("aa", "Ann");
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    let told = |net: &mut Net| {
        let lines = Net::lines(&net.since("aa", "Ann", ma));
        lines.iter().filter(|l| *l == PHASED_ON).count()
    };
    assert_eq!(told(&mut net), 0, "not yet");
    assert_eq!(phantom_of(&mut net, "bb", "Ann@aa"), None);
    between(&mut net, false);
    net.advance(1.0);
    assert_eq!(told(&mut net), 1);
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some());
}

/// Divergence: V-phasing
///
/// A character whose name changes while it is in the world is gone from the others under its old
/// name and is there under its new one.
/// Spec: link messages: phasing: a character is its address.
#[test]
fn a_character_that_is_renamed_goes_and_comes_under_its_new_name() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    let w = &mut net.world("aa").ts.world;
    let o = w.objects.get_mut(anns_id()).expect("Ann");
    o.set_property(PropertyString::Name, "Una".to_owned());
    net.advance(1.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
    let names: Vec<String> = created(&mut net, "bb", "Bob", mb)
        .iter()
        .map(|c| c.wdesc.name.clone())
        .collect();
    assert_eq!(names, ["Una@aa"]);
}

/// Divergence: V-phasing
///
/// A player who leaves the world and comes back is shown the phantoms that stand there as if for
/// the first time: the world keeps nothing of what its client held.
/// Spec: world behavior: who is shown: each client as it comes.
#[test]
fn a_player_who_comes_back_is_shown_the_phantoms_anew() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    let (z, id) = zed_standing(&mut net);
    // Cy stays, whose client holds Zed all the while.
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    let w = net.world("bb");
    let c = w.clients["Bob"];
    w.ts.client_mut(c).log_off();
    for _ in 0..4 {
        net.advance(5.0);
        hand_state(&mut net, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    }
    let g = ObjectGuid::new(bob().guid);
    assert!(net.world("bb").ts.world.objects.get(g).is_none(), "he left");
    net.enter("bb", bob());
    net.advance(1.0);
    let shown: Vec<u32> = created(&mut net, "bb", "Bob", 0)
        .iter()
        .map(|c| c.id.0)
        .collect();
    assert_eq!(shown, [id], "Zed, once");
}
