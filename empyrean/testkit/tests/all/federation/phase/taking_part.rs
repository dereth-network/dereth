//! Divergence: V-phasing
//! Who takes part in phasing, and who is seen: a character is told of it once before anybody sees
//! it, one its own world draws nowhere is seen nowhere, a place its client only claims is never
//! told, and what a player or an operator turned off stays off.
//! Fixture: as the module above.

use empyrean_entity::enums::{CloakStatus, PhysicsState, PropertyBool, PropertyInt};
use empyrean_world::federation::commands::{self, PHASED_ON};
use empyrean_world::federation::phase::Standing;

use super::super::squelch::squelch;
use super::*;

/// How many times a player was told of phasing since `mark`.
fn told_of_it(net: &mut Net, slug: &str, who: &str, mark: usize) -> usize {
    let lines = Net::lines(&net.since(slug, who, mark));
    lines.iter().filter(|l| *l == PHASED_ON).count()
}

fn admin(net: &mut Net, slug: &str, words: &[&str]) -> String {
    let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    commands::admin(&mut net.world(slug).ts.world, &words)
}

/// Divergence: V-phasing
///
/// A character already on the network when its world starts to phase is told so, once, before
/// anything of it goes to the hub: never at a later login, nor when phasing stops and starts again.
/// One that goes on the network on a world that phases is told with its answer.
/// Spec: world behavior: who is seen: nobody before it was told.
#[test]
fn a_character_is_told_once_before_it_is_seen() {
    let mut net = super::super::two_worlds(false);
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    let ma = net.mark("aa", "Ann");
    assert!(net.phase_sent.iter().all(|(s, _)| s != "aa"));
    phasing(&mut net, "aa", |_| {});
    net.advance(3.0);
    assert_eq!(
        told_of_it(&mut net, "aa", "Ann", ma),
        1,
        "told as it starts"
    );
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some(), "then seen");

    // Off and on again, and a new login: not told again.
    let ma = net.mark("aa", "Ann");
    admin(&mut net, "aa", &["phase", "off"]);
    net.advance(1.0);
    admin(&mut net, "aa", &["phase", "on"]);
    net.advance(3.0);
    assert_eq!(told_of_it(&mut net, "aa", "Ann", ma), 0);
    let w = net.world("aa");
    let c = w.clients["Ann"];
    w.ts.client_mut(c).log_off();
    net.advance(12.0);
    net.enter("aa", ann());
    net.advance(3.0);
    assert_eq!(
        told_of_it(&mut net, "aa", "Ann", 0),
        0,
        "nor at her next login"
    );
    assert!(phantom_of(&mut net, "bb", "Ann@aa").is_some());
}

/// Divergence: V-phasing
///
/// A character its own world shows to nobody (a cloaked member of its staff, or one disguised as a
/// creature, one made invisible, one whose body is hidden, or one between places) is shown and heard
/// on no other world either, and
/// comes back once it is drawn again. Its world does not say it sees the blocks around it, which
/// would tell the others that somebody stands there; only of one on its way somewhere it does.
/// Spec: world behavior: who is seen: only one its own world draws.
#[test]
fn a_character_its_own_world_hides_is_seen_and_heard_nowhere() {
    let mut net = phased();
    let g = ObjectGuid::new(ann().guid);
    for hidden in 0..6 {
        let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
        let hide = |net: &mut Net, on: bool| {
            let w = &mut net.world("aa").ts.world;
            let o = w.objects.get_mut(g).expect("Ann");
            let cloak = match (on, hidden) {
                (false, _) => CloakStatus::Off,
                (true, 0) => CloakStatus::On,
                _ => CloakStatus::Creature,
            };
            let undrawn = match hidden {
                0 | 5 => return o.set_property(PropertyInt::CloakStatus, cloak.0),
                1 => return o.set_property(PropertyBool::Visibility, on),
                2 => {
                    o.wo.world_object.teleporting = on;
                    return;
                }
                3 => PhysicsState::Hidden,
                4 => PhysicsState::NoDraw,
                _ => unreachable!(),
            };
            let body = o.phys.and_then(|h| w.physics.get_mut(h)).expect("her body");
            let bit = undrawn.0.cast_unsigned();
            body.state.0 = if on {
                body.state.0 | bit
            } else {
                body.state.0 & !bit
            };
        };
        hide(&mut net, true);
        let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
        // At that very moment, before anything else happens.
        phase::said(&mut net.world("aa").ts.world, g, Speech::Say, "unseen");
        net.advance(0.5);
        assert_eq!(
            deleted(&mut net, "bb", "Bob", mb),
            [id],
            "way {hidden}: gone"
        );
        net.say("aa", "Ann", "who goes there");
        walk_to(&mut net, "aa", "Ann", 61.0, 100.0);
        assert!(
            !net.phase_sent[mark..].iter().any(|(s, m)| s == "aa"
                && matches!(
                    m,
                    PhaseMessage::Say { .. }
                        | PhaseMessage::State { .. }
                        | PhaseMessage::Look { .. }
                )),
            "way {hidden}: {:?}",
            &net.phase_sent[mark..]
        );
        let view = net.phase_sent.iter().rev().find_map(|(s, m)| match m {
            PhaseMessage::View { blocks, .. } if s == "aa" => Some(blocks.len()),
            _ => None,
        });
        let sees = phantom_of(&mut net, "aa", "Bob@bb").is_some();
        let expected = if hidden == 2 {
            (Some(9), true)
        } else {
            (Some(0), false)
        };
        assert_eq!((view, sees), expected, "way {hidden}");
        hide(&mut net, false);
        net.advance(2.0);
    }
    assert!(
        phantom_of(&mut net, "bb", "Ann@aa").is_some(),
        "she is back"
    );
}

/// Divergence: V-phasing
///
/// A cloaked member of a world's staff sees the phantoms another of its world's players is shown
/// where it stands.
/// Spec: world behavior: who is shown: one its own world hides, beside others.
#[test]
fn a_cloaked_character_sees_the_phantoms_those_around_it_see() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    let w = &mut net.world("bb").ts.world;
    let o = w.objects.get_mut(ObjectGuid::new(cy().guid)).expect("Cy");
    o.set_property(PropertyInt::CloakStatus, CloakStatus::On.0);
    let mark = net.phase_sent.len();
    zed_standing(&mut net);
    let mb = net.mark("bb", "Cy");
    assert_eq!(created(&mut net, "bb", "Cy", 0).len(), 1);
    assert!(deleted(&mut net, "bb", "Cy", mb).is_empty());
    assert!(
        !net.phase_sent[mark..]
            .iter()
            .any(|(_, m)| matches!(m, PhaseMessage::View { .. })),
        "Bob sees all of it already"
    );
}

/// Divergence: V-phasing
///
/// A character is told of, when its world phases again, as it is by then: what it did as phasing
/// stopped, and what it began meanwhile, its world having told nobody of it, leaves nothing behind.
/// Spec: world behavior: an operator switches phasing off and on.
#[test]
fn after_phasing_was_off_a_character_is_told_of_as_it_is_by_then() {
    let walk = Some(empyrean_entity::enums::MotionCommand::WalkForward.0);
    let mut net = phased();
    net.advance(1.0);
    // She walks, and her client says she is off the ground, as phasing stops.
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    report(&mut net, "aa", "Ann", 60.0, 100.0, 20.0, false);
    net.advance(0.3);
    let last = |net: &Net, mark: usize| {
        let states = states_sent(net, "aa", "Ann@aa", mark);
        states.last().map(|s| (s.motion.forward, s.grounded))
    };
    assert_eq!(last(&net, 0), Some((walk, false)));
    admin(&mut net, "aa", &["phase", "off"]);
    net.advance(1.0);
    move_to_state(&mut net, "aa", "Ann", ann().guid, no_keys());
    report(&mut net, "aa", "Ann", 60.0, 100.0, 20.0, true);
    net.advance(1.0);
    let mark = net.phase_sent.len();
    admin(&mut net, "aa", &["phase", "on"]);
    net.advance(3.0);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(
        !states.is_empty()
            && states
                .iter()
                .all(|s| s.motion.forward.is_none() && s.grounded),
        "she stands: {states:?}"
    );
    // And the other way round.
    admin(&mut net, "aa", &["phase", "off"]);
    net.advance(1.0);
    move_to_state(&mut net, "aa", "Ann", ann().guid, forward_key());
    net.advance(1.0);
    let mark = net.phase_sent.len();
    admin(&mut net, "aa", &["phase", "on"]);
    net.advance(0.4);
    let states = states_sent(&net, "aa", "Ann@aa", mark);
    assert_eq!(
        states.first().map(|s| s.motion.forward),
        Some(walk),
        "she walks: {states:?}"
    );
}

/// Divergence: V-phasing
///
/// Phasing switched off and on again in one go, as an operator's script does, starts afresh: the hub
/// is told that the world left off before it is told anew what it sees, hands it everybody again,
/// and tells it anew who watches.
/// Spec: link messages: phasing: a world that phases again.
#[test]
fn phasing_switched_off_and_on_in_one_go_starts_afresh() {
    let mut net = phased();
    let (mark, mb) = (net.phase_sent.len(), net.mark("bb", "Bob"));
    let ma = net.mark("aa", "Ann");
    admin(&mut net, "bb", &["phase", "off"]);
    admin(&mut net, "bb", &["phase", "on"]);
    net.advance(3.0);
    let views: Vec<bool> = net.phase_sent[mark..]
        .iter()
        .filter_map(|(s, m)| match m {
            PhaseMessage::View { off, .. } if s == "bb" => Some(*off),
            _ => None,
        })
        .collect();
    assert_eq!(views, [true, false], "off, then its view");
    assert_eq!(deleted(&mut net, "bb", "Bob", mb).len(), 1);
    assert_eq!(created(&mut net, "bb", "Bob", mb).len(), 1, "Ann again");
    assert_eq!(created(&mut net, "aa", "Ann", ma).len(), 1, "and Bob");
}

/// Divergence: V-phasing
///
/// Where a character's client says it stands, leaves the ground or lands is told to the other
/// worlds only when that is near where its own world has it: of any other claim nothing is told but
/// the place its world has, and it is seen there all the while.
/// Spec: world behavior: where it stands: a client's claim only near where its world has it.
#[test]
fn a_place_a_client_only_claims_is_never_told() {
    let mut net = phased();
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let mb = net.mark("bb", "Bob");
    let near = |net: &Net, mark: usize, claim: &str| {
        let states = states_sent(net, "aa", "Ann@aa", mark);
        assert!(!states.is_empty(), "{claim}: something is told");
        for s in states {
            assert!(
                (s.x - 60.0).abs() < 1.0
                    && (s.y - 100.0).abs() < 5.0
                    && (15.0..30.0).contains(&s.z),
                "{claim}: told {s:?}"
            );
        }
    };
    let far = HOME + 0x0300;
    for (block, at) in [
        (HOME, [f32::NAN, 100.0, 20.0]),
        (HOME, [60.0, 100.0, 9_000.0]),
        (far, [60.0, 100.0, 20.0]),
    ] {
        let mark = net.phase_sent.len();
        report_in(&mut net, "aa", "Ann", block, at, true);
        net.advance(11.0);
        near(&net, mark, "a standing place");
    }
    let mark = net.phase_sent.len();
    jump_from(&mut net, [0.0, 1.0, 4.0], 130.0, 100.0);
    net.advance(0.3);
    near(&net, mark, "a jump");
    report_in(&mut net, "aa", "Ann", far, [60.0, 100.0, 20.0], true);
    net.advance(3.0);
    near(&net, mark, "a landing");
    let last = states_sent(&net, "aa", "Ann@aa", mark);
    assert!(last.last().expect("she landed").grounded);
    assert!(deleted(&mut net, "bb", "Bob", mb).is_empty());
    assert_eq!(phantom_of(&mut net, "bb", "Ann@aa"), Some(id));
}

/// Divergence: V-phasing
///
/// A player's squelch of one character of another world hides that one from the player alone, and
/// an operator's block of it from everybody on this world; others of its world are still seen.
/// Spec: world behavior: who is shown: a squelch and a block of one character.
#[test]
fn one_character_squelched_or_blocked_is_hidden_and_the_rest_of_its_world_is_not() {
    let mut net = alone(|_| {});
    let (z, y) = (zed("Zed"), zed("Yan"));
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    hand(&mut net, &y, state_of(&y, 0x001D, 72.0, 110.0, 20.0));
    let shown = |net: &mut Net| {
        [
            phantom_of(net, "bb", "Zed@cc").is_some(),
            phantom_of(net, "bb", "Yan@cc").is_some(),
        ]
    };
    assert_eq!(shown(&mut net), [true, true]);
    squelch(&mut net, "bb", "Bob", "Zed@cc", true);
    net.advance(0.5);
    assert_eq!(shown(&mut net), [false, true], "squelched");
    let mb = net.mark("bb", "Bob");
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Say {
            who: z.clone(),
            how: Speech::Say,
            text: "hear me".to_owned(),
        },
    );
    net.advance(0.1);
    assert!(heard(&mut net, "bb", "Bob", mb, HEAR_SPEECH).is_empty());
    squelch(&mut net, "bb", "Bob", "Zed@cc", false);
    net.advance(0.5);
    assert_eq!(shown(&mut net), [true, true]);
    admin(&mut net, "bb", &["block", "Zed@cc"]);
    net.advance(0.5);
    assert_eq!(shown(&mut net), [false, true], "blocked");
    admin(&mut net, "bb", &["unblock", "Zed@cc"]);
    net.advance(0.5);
    assert_eq!(shown(&mut net), [true, true]);
}

/// Divergence: V-phasing
///
/// An operator switches phasing off while the world runs: every phantom goes at once, the hub is
/// told once that the world phases no more, so that its characters go from the other worlds, and it
/// stays off, for a server started with its store again too, until it is switched on. `dn admin phase` says
/// how it stands: the worlds it phases with and how many are seen, or why it is off.
/// Spec: world behavior: an operator switches phasing off and on.
#[test]
fn an_operator_switches_phasing_off_at_once_and_on_again() {
    let mut net = phased();
    assert_eq!(
        admin(&mut net, "bb", &["phase"]),
        "Phasing is on, with aa. 1 player of this world's seen there, 1 of theirs here."
    );
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    let mark = net.phase_sent.len();
    net.world("bb").ts.world.federation.dirty = false;
    assert_eq!(
        admin(&mut net, "bb", &["phase", "off"]),
        "Phasing is off, and stays off until you type dn admin phase on."
    );
    net.advance(3.0);
    assert_eq!(
        deleted(&mut net, "bb", "Bob", mb).len(),
        1,
        "Bob sees nobody"
    );
    assert_eq!(deleted(&mut net, "aa", "Ann", ma).len(), 1, "nor is seen");
    let sent: Vec<&PhaseMessage> = net.phase_sent[mark..]
        .iter()
        .filter(|(s, _)| s == "bb")
        .map(|(_, m)| m)
        .collect();
    assert!(
        matches!(sent.as_slice(), [PhaseMessage::View { off: true, .. }]),
        "told once: {sent:?}"
    );
    let store = net.world("bb").ts.world.federation.store.clone();
    let saved = serde_json::to_string(&store).expect("the store as it is saved");
    let again: federation::NetworkStore = serde_json::from_str(&saved).expect("and read again");
    assert!(again.phasing_off, "it stays off");
    assert!(net.world("bb").ts.world.federation.dirty, "it is saved");
    assert_eq!(
        phase::standing(&net.world("bb").ts.world),
        Standing::SwitchedOff
    );

    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    admin(&mut net, "bb", &["phase", "on"]);
    net.advance(3.0);
    assert_eq!(created(&mut net, "bb", "Bob", mb).len(), 1);
    assert_eq!(created(&mut net, "aa", "Ann", ma).len(), 1);

    net.unlink("bb");
    let line = admin(&mut net, "bb", &["phase"]);
    assert!(line.starts_with("Phasing is on. The hub is "), "{line}");
    net.world("bb").ts.world.federation.settings.phasing.on = false;
    let line = admin(&mut net, "bb", &["phase", "on"]);
    assert!(line.contains("set phasing = true"), "{line}");
    assert!(!phase::phases(&net.world("bb").ts.world));
}

/// Divergence: V-phasing
///
/// The world leads: settings it cannot serve keep phasing off and say why, and change nothing
/// else of the network.
/// Spec: world behavior: settings that cannot be served.
#[test]
fn settings_that_cannot_be_served_keep_phasing_off_and_say_why() {
    let mut net = alone(|p| p.wrong = Some("phasing_radar_color must be 1 to 10".to_owned()));
    assert!(!phase::phases(&net.world("bb").ts.world));
    let line = admin(&mut net, "bb", &["phase"]);
    assert!(
        line.starts_with("Phasing is off: phasing_radar_color must be 1 to 10."),
        "{line}"
    );
    assert!(
        net.phase_sent.is_empty(),
        "nothing goes: {:?}",
        net.phase_sent
    );
    let m = net.mark("bb", "Bob");
    net.say("bb", "Bob", "@dn");
    let lines = Net::lines(&net.since("bb", "Bob", m));
    assert!(!lines.is_empty(), "the network goes on");
}

/// Divergence: V-phasing
///
/// A world whose network half is off does not phase, whatever its phasing setting says.
/// Spec: world behavior: phasing is a part of the network.
#[test]
fn a_world_off_the_network_does_not_phase() {
    let mut net = alone(|_| {});
    let w = &mut net.world("bb").ts.world;
    assert!(phase::phases(w));
    w.federation.settings.enabled = false;
    assert!(!phase::phases(w));
    assert_eq!(phase::standing(w), Standing::NoNetwork);
}

/// Divergence: V-phasing
///
/// What a hub hands of this world's own characters, or of a world its operator blocks, is let go:
/// the world holds no phantom of either.
/// Spec: world behavior: who is shown: characters of other worlds, and none of a blocked one.
#[test]
fn a_hub_that_hands_back_ones_own_or_a_blocked_worlds_characters_is_not_heeded() {
    let mut net = alone(|_| {});
    admin(&mut net, "bb", &["block", "dd"]);
    let shown = |net: &mut Net, who: &str| {
        let who = Address::parse(who).expect("an address");
        let mb = net.mark("bb", "Bob");
        hand(net, &who, state_of(&who, 0x001D, 70.0, 110.0, 20.0));
        let held = net.world("bb").ts.world.federation.phase.phantom_count();
        (held, created(net, "bb", "Bob", mb).len())
    };
    assert_eq!(shown(&mut net, "Eve@bb"), (0, 0), "bb's own");
    assert_eq!(shown(&mut net, "Dee@dd"), (0, 0), "a blocked world's");
    assert_eq!(shown(&mut net, "Zed@cc"), (1, 1), "anybody else's");
}

/// Divergence: V-phasing
///
/// `dn admin phase` counts the characters of each world this one phases with, when there are
/// several.
/// Spec: world behavior: an operator asks how phasing goes.
#[test]
fn an_operator_is_told_how_many_of_each_world_are_here() {
    let mut net = alone(|_| {});
    drawn(&mut net, "bb", bob());
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Watched {
            blocks: vec![HOME],
            worlds: vec!["cc".into(), "dd".into()],
        },
    );
    for who in ["Zed@cc", "Yan@cc", "Dee@dd"] {
        let who = Address::parse(who).expect("an address");
        hand(&mut net, &who, state_of(&who, 0x001D, 70.0, 110.0, 20.0));
    }
    assert_eq!(
        admin(&mut net, "bb", &["phase"]),
        "Phasing is on, with cc, dd. 1 player of this world's seen there, 3 of theirs here (cc 2, dd 1)."
    );
}

/// Divergence: V-phasing
///
/// `@dn phase` and `@dn` say so where other worlds don't see a character that takes part: standing
/// in a landblock kept out, hidden by its own world, or appearing offline; and say again that they
/// see it once none of that holds.
#[test]
fn dn_phase_says_where_other_worlds_dont_see_a_character() {
    use empyrean_world::world_objects::player_character::set_appear_offline;
    const SEEN: &str = " You see players of other worlds where you stand, and they see you.";
    let mut net = phased();
    let g = ObjectGuid::new(ann().guid);
    let said = |net: &mut Net, typed: &str| {
        let m = net.mark("aa", "Ann");
        net.say("aa", "Ann", typed);
        Net::lines(&net.since("aa", "Ann", m)).join("\n")
    };
    let cloak = |net: &mut Net, how: CloakStatus| {
        let o = net.world("aa").ts.world.objects.get_mut(g).expect("Ann");
        o.set_property(PropertyInt::CloakStatus, how.0);
    };
    assert!(said(&mut net, "@dn").contains(SEEN));

    set_appear_offline(&mut net.world("aa").ts.world, g, true);
    assert_eq!(
        said(&mut net, "@dn phase"),
        "You see and hear players of other worlds who stand where you stand, but while you appear offline they don't see or hear you."
    );
    assert!(said(&mut net, "@dn").contains(
        " You see players of other worlds where you stand; while you appear offline, they don't see you."
    ));
    cloak(&mut net, CloakStatus::Creature);
    assert_eq!(
        said(&mut net, "@dn phase"),
        "While you are hidden, players of other worlds don't see or hear you, and you see them only where others of this world stand.",
        "hidden before appearing offline"
    );
    assert!(said(&mut net, "@dn")
        .contains(" While you are hidden, players of other worlds don't see you."));
    phasing(&mut net, "aa", |p| {
        p.off_blocks.insert(HOME);
    });
    assert_eq!(
        said(&mut net, "@dn phase"),
        "Players of other worlds aren't shown here, and don't see or hear you here. Elsewhere you see and hear those who stand where you stand, and they you.",
        "kept out before all"
    );
    assert!(
        said(&mut net, "@dn").contains(" Players of other worlds aren't shown where you stand.")
    );

    phasing(&mut net, "aa", |p| p.off_blocks.clear());
    cloak(&mut net, CloakStatus::Off);
    set_appear_offline(&mut net.world("aa").ts.world, g, false);
    assert_eq!(said(&mut net, "@dn phase"), PHASED);
    assert!(said(&mut net, "@dn").contains(SEEN));
}

/// Divergence: V-phasing
///
/// A player is answered for a phantom only when shown it: another of the same world, not shown it,
/// who names its stand-in id (to use it, examine it or select it) is answered as for any id the
/// world has no object for, and learns nothing of who stands where.
#[test]
fn a_phantom_is_answered_only_to_a_player_shown_it() {
    let cy = seed("cy", 0x5000_0002, "Cy");
    let mut net = Net::new(&[("aa", &[ann()]), ("bb", &[bob(), cy])]);
    for slug in ["aa", "bb"] {
        net.link(slug);
    }
    net.enter("aa", ann());
    net.enter("bb", bob());
    net.enter("bb", cy);
    net.say("aa", "Ann", "@dn on");
    net.say("bb", "Bob", "@dn on");
    drawn(&mut net, "aa", ann());
    drawn(&mut net, "bb", bob());
    phasing(&mut net, "aa", |_| {});
    phasing(&mut net, "bb", |_| {});
    net.advance(3.0);
    let id = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let (mb, mc) = (net.mark("bb", "Bob"), net.mark("bb", "Cy"));
    let w = &mut net.world("bb").ts.world;
    let (bob, cy) = (ObjectGuid::new(bob().guid), ObjectGuid::new(cy.guid));
    phase::answered(w, cy, id, |_| {});
    assert!(!phase::appraise(w, cy, id));
    assert!(!phase::health(w, cy, id));
    phase::answered(w, bob, id, |_| {});
    net.advance(0.2);
    assert!(
        Net::lines(&net.since("bb", "Cy", mc)).is_empty(),
        "not shown her"
    );
    assert_eq!(
        Net::lines(&net.since("bb", "Bob", mb)),
        [phase::ON_ANOTHER_WORLD],
        "shown her"
    );
}
