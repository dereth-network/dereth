//! Divergence: V-phasing
//! Which phantoms a player's client holds, and for how long: as it holds other players, without
//! coming and going at the edges; and where one that is indoors stands.
//! Fixture: as the module above.

use super::*;

/// The phantoms Bob's client holds, by their characters' names, in order.
fn held(net: &mut Net, names: &[&'static str]) -> Vec<&'static str> {
    let of = |net: &mut Net, n: &str| phantom_of(net, "bb", &format!("{n}@cc")).is_some();
    names.iter().copied().filter(|n| of(net, n)).collect()
}

/// Divergence: V-phasing
///
/// At the operator's number a phantom keeps its place until another is clearly nearer, five
/// meters: two that keep changing which is the nearer by a step never take turns.
/// Spec: world behavior: who is shown: the nearest first.
#[test]
fn at_the_most_a_player_is_shown_two_near_each_other_never_take_turns() {
    let mut net = alone(|p| p.most = 1);
    let (a, b) = (zed("Abe"), zed("Bea"));
    hand(&mut net, &a, state_of(&a, 0x001D, 70.0, 110.0, 20.0));
    hand(&mut net, &b, state_of(&b, 0x001D, 71.0, 110.0, 20.0));
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Abe"]);
    let mb = net.mark("bb", "Bob");
    for i in 0..10 {
        let x = if i % 2 == 0 { 68.0 } else { 72.0 };
        hand(&mut net, &b, state_of(&b, 0x001D, x, 110.0, 20.0));
    }
    assert!(created(&mut net, "bb", "Bob", mb).is_empty());
    hand(&mut net, &b, state_of(&b, 0x0015, 62.0, 102.0, 20.0));
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Bea"], "clearly nearer");
}

/// Divergence: V-phasing
///
/// A phantom this world shows nowhere takes nobody's place: at the operator's number, a farther one
/// that stands somewhere here is shown.
/// Spec: world behavior: who is shown: the nearest of those that stand somewhere here.
#[test]
fn a_phantom_that_stands_nowhere_here_takes_no_place_from_another() {
    let mut net = alone(|p| p.most = 1);
    let (near, far) = (zed("Near"), zed("Far"));
    // Out of the hall's door, over the edge of the only block bb has.
    hand(&mut net, &near, state_of(&near, 0x0150, -5.0, 110.0, 21.0));
    hand(&mut net, &far, state_of(&far, 0x002D, 135.0, 110.0, 20.0));
    assert_eq!(held(&mut net, &["Near", "Far"]), ["Far"]);
}

/// Divergence: V-phasing
///
/// The phantom a player has selected is never dropped to make room for a nearer one, and is not
/// created again under it: the selection holds as it does on any player.
/// Spec: world behavior: who is shown: the one selected first.
#[test]
fn the_phantom_a_player_has_selected_keeps_its_place() {
    let mut net = alone(|p| p.most = 1);
    let (a, b) = (zed("Abe"), zed("Bea"));
    hand(&mut net, &a, state_of(&a, 0x001D, 90.0, 110.0, 20.0));
    let id = phantom_of(&mut net, "bb", "Abe@cc").expect("Bob sees Abe");
    select(&mut net, "bb", "Bob", id);
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &b, state_of(&b, 0x0015, 62.0, 102.0, 20.0));
    net.advance(1.0);
    assert!(deleted(&mut net, "bb", "Bob", mb).is_empty());
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Abe"]);
    // Something else selected: the nearest again.
    select(&mut net, "bb", "Bob", bob().guid);
    net.advance(1.0);
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Bea"]);
}

/// Divergence: V-phasing
///
/// Only a phantom a player's client holds is selected: the id of one another player of the world
/// is shown, and its client is not, puts that one before no nearer one.
/// Spec: world behavior: who is shown: the one selected first.
#[test]
fn a_phantom_the_client_does_not_hold_is_not_selected() {
    let mut net = alone_with(&[bob(), cy()], |p| p.most = 1);
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    walk_to(&mut net, "bb", "Cy", 100.0, 110.0);
    net.advance(1.0);
    let (a, b) = (zed("Abe"), zed("Bea"));
    hand(&mut net, &a, state_of(&a, 0x0015, 62.0, 102.0, 20.0));
    hand(&mut net, &b, state_of(&b, 0x001D, 95.0, 110.0, 20.0));
    net.advance(1.0);
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Abe"]);
    let w = &net.world("bb").ts.world;
    let cys = w.federation.phase.shown_to(cy().guid);
    let bea = cys
        .into_iter()
        .find(|id| {
            w.federation
                .store
                .stand_ins
                .who(*id)
                .is_some_and(|a| a.to_string() == "Bea@cc")
        })
        .expect("Cy sees Bea");
    select(&mut net, "bb", "Bob", bea);
    net.advance(1.0);
    assert_eq!(held(&mut net, &["Abe", "Bea"]), ["Abe"]);
}

/// Divergence: V-phasing
///
/// A phantom's stand-in id names its character only to a player who was shown it: to anybody else a
/// squelch or a tell by that id finds nobody, as for an id that names nobody, so that nobody learns
/// who of other worlds stands near the players of this world.
/// Spec: world behavior: what a player can do: a request naming a phantom.
#[test]
fn a_phantom_s_id_names_nobody_to_a_player_never_shown_it() {
    use dereth_protocol::comms::CommunicationModifyCharacterSquelch;
    use empyrean_entity::enums::ChatMessageType;
    let mut net = alone_with(&[bob(), cy()], |_| {});
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.say("bb", "Cy", "@dn phase off");
    let z = zed("Zed");
    hand(&mut net, &z, state_of(&z, 0x0015, 62.0, 102.0, 20.0));
    let id = phantom_of(&mut net, "bb", "Zed@cc").expect("Bob sees Zed");
    let squelch = |net: &mut Net, who: &str, add: bool| {
        let m = net.mark("bb", who);
        let w = net.world("bb");
        let c = w.clients[who];
        w.ts.send_game_action(
            c,
            &CommunicationModifyCharacterSquelch {
                add: i32::from(add),
                character_id: ObjectId(id),
                character_name: String::new(),
                msg_type: ChatMessageType::AllChannels.0,
            },
        );
        net.advance(0.3);
        Net::lines(&net.since("bb", who, m))
    };
    assert_eq!(
        squelch(&mut net, "Cy", false),
        ["Couldn't find player to squelch."]
    );
    let m = net.mark("bb", "Cy");
    net.tell_id("bb", "Cy", id, "who are you?");
    let lines = Net::lines(&net.since("bb", "Cy", m));
    assert!(lines.iter().all(|l| !l.contains("Zed")), "{lines:?}");
    // Gone and shown again under the same id, and kept so across a restart: still nobody.
    net.hub_hands_phase(
        "bb",
        &PhaseMessage::Gone {
            who: vec![z.clone()],
        },
    );
    net.advance(0.5);
    hand(&mut net, &z, state_of(&z, 0x0015, 62.0, 102.0, 20.0));
    assert_eq!(
        phantom_of(&mut net, "bb", "Zed@cc"),
        Some(id),
        "shown again"
    );
    assert_eq!(
        squelch(&mut net, "Cy", false),
        ["Couldn't find player to squelch."],
        "shown again"
    );
    let store = &net.world("bb").ts.world.federation.store;
    let saved = serde_json::to_string(store).expect("the store saves");
    let loaded: empyrean_world::federation::NetworkStore =
        serde_json::from_str(&saved).expect("the store loads");
    assert!(loaded.phantom_only.contains(&id), "kept across a restart");
    // A name meets it: the character gets an id of its own, which tells nothing of when it was
    // shown, and the one it was shown under still names nobody to Cy.
    // Its name is held to the pace of new names as any name with no id of its own, so that the
    // pace tells nobody whether it was shown here.
    for i in 0..26u8 {
        let m = net.mark("bb", "Cy");
        let name = format!("Spare{}@cc", char::from(b'a' + i));
        crate::federation::add_friend(&mut net, "bb", "Cy", &name);
        let lines = Net::lines(&net.since("bb", "Cy", m));
        if lines.iter().any(|l| l.contains("too quickly")) {
            break;
        }
    }
    let m = net.mark("bb", "Cy");
    crate::federation::add_friend(&mut net, "bb", "Cy", "Zed@cc");
    let lines = Net::lines(&net.since("bb", "Cy", m));
    assert!(lines.iter().any(|l| l.contains("too quickly")), "{lines:?}");
    net.advance(2.5);
    crate::federation::add_friend(&mut net, "bb", "Cy", "Zed@cc");
    let rows = empyrean_world::federation::friend_rows(
        &mut net.world("bb").ts.world,
        ObjectGuid::new(cy().guid),
    );
    let row = rows.iter().find(|r| r.1 == "Zed@cc").expect("Cy's friend");
    assert_ne!(row.0, id, "an id of its own");
    assert_eq!(
        squelch(&mut net, "Cy", false),
        ["Couldn't find player to squelch."],
        "the one it was shown under"
    );
    assert_eq!(
        squelch(&mut net, "Bob", true),
        ["Zed@cc has been squelched."],
        "to the player shown it, its character"
    );
}

/// A squelch by `id` from `who`'s client on bb (`Communication_ModifyCharacterSquelch`): the lines
/// it is answered with.
fn squelch_id(net: &mut Net, who: &str, id: u32, add: bool) -> Vec<String> {
    use dereth_protocol::comms::CommunicationModifyCharacterSquelch;
    use empyrean_entity::enums::ChatMessageType;
    let m = net.mark("bb", who);
    let w = net.world("bb");
    let c = w.clients[who];
    w.ts.send_game_action(
        c,
        &CommunicationModifyCharacterSquelch {
            add: i32::from(add),
            character_id: ObjectId(id),
            character_name: String::new(),
            msg_type: ChatMessageType::AllChannels.0,
        },
    );
    net.advance(0.3);
    Net::lines(&net.since("bb", who, m))
}

/// Divergence: V-phasing
///
/// A phantom a player's client holds names its character to that player, though the world has
/// since forgotten the id it is shown under: the chat window's squelch and tell use the selected
/// object's id.
/// Spec: world behavior: what a player can do: a request naming a phantom.
#[test]
fn a_held_phantom_names_its_character_though_its_id_is_forgotten() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    hand(&mut net, &z, state_of(&z, 0x0015, 62.0, 102.0, 20.0));
    let id = phantom_of(&mut net, "bb", "Zed@cc").expect("Bob sees Zed");
    let store = &mut net.world("bb").ts.world.federation.store;
    std::sync::Arc::make_mut(&mut store.stand_ins).forget(id);
    store.phantom_only.remove(&id);
    assert_eq!(
        squelch_id(&mut net, "Bob", id, true),
        ["Zed@cc has been squelched."]
    );
}

/// Divergence: V-phasing
///
/// A client that asks for a phantom it holds again (`Object_SendForceObjdesc`), as a client does
/// for an object it lacks, is created it again, with no delete first, at most once in five seconds;
/// one that holds none of that id is answered nothing.
/// Spec: world behavior: who is shown: each client as it comes.
#[test]
fn a_client_that_asks_for_a_phantom_again_is_shown_it_afresh() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.say("bb", "Cy", "@dn phase off");
    let z = zed("Zed");
    hand(&mut net, &z, state_of(&z, 0x0015, 62.0, 102.0, 20.0));
    let id = phantom_of(&mut net, "bb", "Zed@cc").expect("Bob sees Zed");
    let ask = |net: &mut Net, who: &str| {
        let w = net.world("bb");
        let c = w.clients[who];
        w.ts.send_message(
            c,
            dereth_primitives::NetQueue::Control,
            &dereth_protocol::objects::ObjectSendForceObjdesc { id: ObjectId(id) },
        );
        net.advance(1.0);
    };
    let (mb, mc) = (net.mark("bb", "Bob"), net.mark("bb", "Cy"));
    ask(&mut net, "Bob");
    ask(&mut net, "Cy");
    let made: Vec<u32> = created(&mut net, "bb", "Bob", mb)
        .iter()
        .map(|c| c.id.0)
        .collect();
    assert_eq!(made, [id], "Bob is shown Zed afresh");
    assert!(
        deleted(&mut net, "bb", "Bob", mb).is_empty(),
        "and nothing deleted, which a client lacking it would keep for the create"
    );
    assert!(
        created(&mut net, "bb", "Cy", mc).is_empty(),
        "Cy holds none"
    );
    // Asked again at once: once in five seconds; past them, again.
    let mb = net.mark("bb", "Bob");
    ask(&mut net, "Bob");
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "not again so soon"
    );
    net.advance(4.0);
    let mb = net.mark("bb", "Bob");
    ask(&mut net, "Bob");
    assert_eq!(
        created(&mut net, "bb", "Bob", mb).len(),
        1,
        "past five seconds"
    );
}

/// Divergence: V-phasing
///
/// A phantom that leaves a player's sight stays on its client for twenty-one seconds, as the world
/// keeps its own players, moving on where it goes: one that comes back meanwhile was never deleted,
/// and one that does not goes then, before the client forgets it by itself at twenty-five.
/// Spec: world behavior: who is shown: after it left the player's sight.
#[test]
fn a_phantom_out_of_sight_stays_twenty_one_seconds() {
    let mut net = alone(|_| {});
    let z = zed("Zed");
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    let id = phantom_of(&mut net, "bb", "Zed@cc").expect("Bob sees Zed");
    let mb = net.mark("bb", "Bob");
    // Seven cells east of Bob: past what a client is shown.
    let away = |net: &mut Net| hand(net, &z, state_of(&z, 0x003D, 180.0, 110.0, 20.0));
    away(&mut net);
    net.advance(18.0);
    hand(&mut net, &z, state_of(&z, 0x001D, 70.0, 110.0, 20.0));
    net.advance(30.0);
    assert!(
        deleted(&mut net, "bb", "Bob", mb).is_empty(),
        "back in time"
    );
    away(&mut net);
    net.advance(20.0);
    assert!(deleted(&mut net, "bb", "Bob", mb).is_empty(), "not yet");
    net.advance(1.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [id]);
    net.advance(5.0);
    assert!(created(&mut net, "bb", "Bob", mb).is_empty(), "nor back");
}

/// The stand-in ids of the phantoms `who`'s client was created since `mark`.
fn came(net: &mut Net, who: &str, mark: usize) -> Vec<u32> {
    let made = created(net, "bb", who, mark);
    made.iter().map(|c| c.id.0).collect()
}

/// `who` leaves bb's world.
fn log_out(net: &mut Net, who: Seed, still: &PhaseState) {
    let w = net.world("bb");
    let c = w.clients[who.name];
    w.ts.client_mut(c).log_off();
    for _ in 0..4 {
        net.advance(5.0);
        hand_state(net, still.clone());
    }
    let left = net
        .world("bb")
        .ts
        .world
        .objects
        .get(ObjectGuid::new(who.guid));
    assert!(left.is_none(), "{} left", who.name);
}

/// Divergence: V-phasing
///
/// The players who see a phantom hold one object: each is sent what follows, and one who comes, goes
/// or comes back changes nothing for the others, whether by phasing or by the world's door. It is
/// the same object to each for as long as somebody holds it, and once nobody does, neither its id
/// nor that of what it holds names anything.
/// Spec: world behavior: who is shown: one object for all who see it.
#[test]
fn players_who_see_the_same_phantom_come_and_go_unnoticed_by_each_other() {
    let mut net = alone_with(&[bob(), cy()], |_| {});
    let (z, id) = zed_standing(&mut net);
    let mb = net.mark("bb", "Bob");
    hand_held(&mut net, &z, vec![staff()]);
    let item = held_created(&mut net, "Bob", mb)[0].id.0;
    let walked = |net: &mut Net, who: &str, mark: usize| {
        let to = got::<MovementSetObjectMovement>(net, "bb", who, mark);
        to.iter().filter(|m| m.id.0 == id).count()
    };
    let named = |net: &mut Net| {
        let w = &net.world("bb").ts.world;
        [phase::is_phantom(w, id), phase::is_phantom(w, item)]
    };

    let mb = net.mark("bb", "Bob");
    net.enter("bb", cy());
    net.say("bb", "Cy", "@dn on");
    net.advance(0.5);
    assert_eq!(came(&mut net, "Cy", 0), [id], "Cy comes");
    assert!(as_shown(&mut net, id, mb).is_empty(), "nothing for Bob");
    let (mb, mc) = (net.mark("bb", "Bob"), net.mark("bb", "Cy"));
    hand_state(&mut net, going(&z, 73.0, 110.0, 90.0, None));
    net.advance(0.3);
    assert_eq!(
        (walked(&mut net, "Bob", mb), walked(&mut net, "Cy", mc)),
        (1, 1),
        "both see it walk"
    );

    let (mb, mc) = (net.mark("bb", "Bob"), net.mark("bb", "Cy"));
    net.say("bb", "Cy", "@dn phase off");
    net.advance(0.5);
    assert_eq!(deleted(&mut net, "bb", "Cy", mc), [id], "Cy goes");
    let mc = net.mark("bb", "Cy");
    hand_state(&mut net, going(&z, 78.0, 110.0, 90.0, None));
    net.advance(0.3);
    assert_eq!(
        (walked(&mut net, "Bob", mb), walked(&mut net, "Cy", mc)),
        (1, 0),
        "Bob alone sees it walk on"
    );
    assert!(deleted(&mut net, "bb", "Bob", mb).is_empty());
    net.say("bb", "Cy", "@dn phase on");
    net.advance(0.5);
    assert_eq!(came(&mut net, "Cy", mc), [id], "Cy is back");
    assert!(came(&mut net, "Bob", mb).is_empty());

    let mc = net.mark("bb", "Cy");
    let still = going(&z, 78.0, 110.0, 90.0, None);
    log_out(&mut net, bob(), &still);
    assert!(deleted(&mut net, "bb", "Cy", mc).is_empty());
    assert_eq!(named(&mut net), [true, true], "Cy holds it still");
    net.say("bb", "Cy", "@dn phase off");
    net.advance(0.5);
    assert_eq!(named(&mut net), [false, false], "nobody does");
    net.say("bb", "Cy", "@dn phase on");
    net.advance(0.5);
    assert!(named(&mut net)[0], "Cy does");
    log_out(&mut net, cy(), &still);
    assert_eq!(named(&mut net), [false, false], "nobody is here");
}

/// Divergence: V-phasing
///
/// Indoors a phantom stands in the room of this world that holds its place, whatever room its own
/// world names: its own, or one that room sees; past the door of a room seen from outside it stands
/// outdoors, on the ground; and past the walls of a closed one nowhere, since a client draws nothing
/// at a place no room holds.
/// Spec: world behavior: where it stands: indoors.
#[test]
fn a_phantom_indoors_stands_in_the_room_that_holds_its_place() {
    let mut net = alone(|_| {});
    let mut stands = |name: &str, cell: u32, x: f64, y: f64, z: f64| {
        let who = zed(name);
        let mb = net.mark("bb", "Bob");
        hand(&mut net, &who, state_of(&who, cell, x, y, z));
        created(&mut net, "bb", "Bob", mb)
            .last()
            .and_then(|c| c.physicsdesc.position)
            .map(|p| (p.objcell_id & 0xFFFF, p.frame.origin.z))
    };
    assert_eq!(
        stands("Una", 0x0150, 70.0, 110.0, 31.5),
        Some((0x0150, 31.5))
    );
    assert_eq!(
        stands("Dun", 0x0150, 100.0, 110.0, 31.5),
        Some((0x0152, 31.5)),
        "in the chamber it sees"
    );
    assert_eq!(
        stands("Tri", 0x0150, 50.0, 110.0, 21.0),
        Some((0x0015, 20.0)),
        "past the door, on the ground"
    );
    assert_eq!(stands("Qua", 0x0170, 20.0, 20.0, -20.0), None, "in rock");
}

/// Divergence: V-phasing
///
/// A house is its owners' alone: in a room or a yard the game fences for a house, no phantom is
/// shown, and a character standing in one is shown on no other world and sees none, as in a block
/// kept out; out of it, both again.
/// Spec: world behavior: who is seen: houses.
#[test]
fn a_house_is_kept_out_of_phasing_both_ways() {
    use dereth_primitives::CellId;
    use empyrean_world::physics::phys_ext::set_cell_restriction;
    let hall = CellId(u32::from(HOME) << 16 | 0x0150);
    // Shown in this world's fenced hall: never.
    let mut net = alone(|_| {});
    set_cell_restriction(&mut net.world("bb").ts.world, hall, 0x7000_0001);
    let una = zed("Una");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &una, state_of(&una, 0x0150, 70.0, 110.0, 31.5));
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "not in a house"
    );
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &una, state_of(&una, 0x0015, 50.0, 110.0, 20.0));
    assert_eq!(
        created(&mut net, "bb", "Bob", mb).len(),
        1,
        "out of it, shown"
    );
    // Nor in a yard this world fences for a house, outdoors.
    let yard = CellId(u32::from(HOME) << 16 | 0x0016);
    set_cell_restriction(&mut net.world("bb").ts.world, yard, 0x7000_0001);
    let dee = zed("Dee");
    let mb = net.mark("bb", "Bob");
    hand(&mut net, &dee, state_of(&dee, 0x0016, 50.0, 130.0, 20.0));
    assert!(
        created(&mut net, "bb", "Bob", mb).is_empty(),
        "not in a house's yard"
    );
    // A character of this world standing where a house fences: shown nowhere, and seeing none.
    let mut net = phased();
    let anns = phantom_of(&mut net, "bb", "Ann@aa").expect("Bob sees Ann");
    let bobs = phantom_of(&mut net, "aa", "Bob@bb").expect("Ann sees Bob");
    let (ma, mb) = (net.mark("aa", "Ann"), net.mark("bb", "Bob"));
    let hers = CellId(u32::from(HOME) << 16 | 0x0015);
    set_cell_restriction(&mut net.world("aa").ts.world, hers, 0x7000_0001);
    net.advance(3.0);
    assert_eq!(deleted(&mut net, "bb", "Bob", mb), [anns], "shown nowhere");
    assert_eq!(
        deleted(&mut net, "aa", "Ann", ma),
        [bobs],
        "and seeing none"
    );
    let m = net.mark("aa", "Ann");
    net.say("aa", "Ann", "@dn phase");
    let said = Net::lines(&net.since("aa", "Ann", m)).join(
        "
",
    );
    assert!(
        said.starts_with("Players of other worlds aren't shown here"),
        "{said}"
    );
}

/// Divergence: V-phasing
///
/// A phantom first shown while it runs along the top of something is created where its character is
/// by now, on that, and not on the ground under it.
/// Spec: world behavior: where it stands: carried on, on what this world has there.
#[test]
fn a_phantom_that_runs_on_top_of_something_is_created_farther_on_upon_it() {
    use empyrean_entity::enums::MotionCommand;
    let mut net = alone(|_| {});
    // A dome 5 m high.
    rock(
        &mut net,
        dereth_primitives::Vec3::new(70.0, 110.0, 20.0),
        5.0,
    );
    let z = zed("Zed");
    let mb = net.mark("bb", "Bob");
    let run = Some(MotionCommand::RunForward);
    let running = PhaseState {
        z: 25.0,
        age: 0.25,
        ..going(&z, 70.0, 110.0, 90.0, run)
    };
    hand(&mut net, &z, running);
    let made = created(&mut net, "bb", "Bob", mb);
    let at = made[0].physicsdesc.position.expect("where it stands");
    let (dx, height) = (at.frame.origin.x - 70.0, at.frame.origin.z - 20.0);
    assert!((0.9..2.2).contains(&dx), "carried on by its run: {dx}");
    let dome = (25.0 - dx * dx).sqrt();
    assert!((height - dome).abs() < 0.05, "{height} up, the dome {dome}");
}

/// Divergence: V-phasing
///
/// However many characters are said to stand in the air, the world looks for what they stand on only
/// so often in a second: past that one stands as high as it says for now, and on what this world has
/// there as soon as it is looked for.
/// Spec: world behavior: the world comes first: what phantoms stand on is looked for at a pace.
#[test]
fn more_characters_in_the_air_than_the_world_looks_under_stand_as_high_as_they_say_for_now() {
    let mut net = alone(|p| p.most = 2_000);
    let crowd: Vec<Address> = (0..1_000)
        .map(|i: u32| {
            let c = |n: u32| char::from(b'a' + u8::try_from(n % 26).expect("a letter"));
            zed(&format!("Q{}{}{}", c(i / 676), c(i / 26), c(i)))
        })
        .collect();
    // Nine meters up, where bb has nothing.
    let hand = |net: &mut Net, looks: bool| {
        for part in crowd.chunks(100) {
            if looks {
                let looks = part.iter().map(look_of).collect();
                net.hub_hands_phase("bb", &PhaseMessage::Look { looks });
            }
            let states = part
                .iter()
                .map(|who| state_of(who, 0x001D, 70.0, 110.0, 29.0))
                .collect();
            net.hub_hands_phase("bb", &PhaseMessage::State { states });
        }
    };
    let mb = net.mark("bb", "Bob");
    hand(&mut net, true);
    net.advance(0.3);
    let made = created(&mut net, "bb", "Bob", mb);
    assert_eq!(made.len(), 1_000, "everybody is shown");
    let z = |c: &ObjectCreatePayload| c.physicsdesc.position.expect("a place").frame.origin.z;
    assert!(made.iter().all(|c| z(c) == 20.0), "a thousand looks");
    // All of them again at once: the looks are spent, and most stand as high as they say for now.
    let mb = net.mark("bb", "Bob");
    hand(&mut net, false);
    net.advance(0.1);
    let mut high = None;
    let mut up = 0;
    for c in &made {
        let (_, places) = moves_of(&mut net, c.id.0, mb);
        if places.last().map(|p| p.position.origin.origin.z) == Some(29.0) {
            up += 1;
            high = Some((c.id.0, c.wdesc.name.clone()));
        }
    }
    // What a few tenths of a second give back is looked for; the rest are not.
    assert!(up >= 600, "{up} as high as they say");
    let high = high.expect("one in the air");
    net.advance(1.5);
    let mb = net.mark("bb", "Bob");
    let who = Address::parse(&high.1).expect("an address");
    hand_state(&mut net, state_of(&who, 0x001D, 70.0, 110.0, 29.0));
    net.advance(0.1);
    let (_, places) = moves_of(&mut net, high.0, mb);
    let z = places.last().map(|p| p.position.origin.origin.z);
    assert_eq!(z, Some(20.0), "on the ground");
}
