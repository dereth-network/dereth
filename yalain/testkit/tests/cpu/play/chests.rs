//! Chests: a locked chest refuses a plain use and flashes; its key turns and it opens, showing the
//! opener alone what it holds, the key used up; one that only unlocks is then opened by a plain
//! use; closed, it locks again; what it holds is made anew at each opening, what was left cleared;
//! an item is taken out as from a corpse, unless its quest keeps it from the player. Fixture: the test hall with a chest beside the start, a
//! second player watching, chest templates of made-up kinds and a loot profile of two items.

use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use yalain_content::{
    ContentObject, ContentPack, Description, Facts, Kind, LootProfile, Prop, Props,
};
use yalain_testkit::play::server_call;
use yalain_testkit::Harness;
use yalain_world::calls::{self, Node, Value};
use yalain_world::usable::chests;

const CHEST: u64 = 0x4002_9900_0000_0081;
/// A sigil cache (its key opens it) and a small chest (its key only unlocks it).
const CACHE: u32 = 0x4700_0F58;
const SMALL: u32 = 0x4700_0F4B;
const PACKAGE: u32 = 0x0E8B;
const KEY: u32 = 0x4700_0F10;
const KEY_ID: u32 = 0x4000_0044;
const PROFILE: u32 = 0x3F0;
const GEM: u32 = 0x4700_0F20;
const CRYSTAL: u32 = 0x4700_0F21;
const USE: u32 = 0x8216_0016;
const USE_DONE: u32 = 0x8216_0021;
const OPEN_DONE: u32 = 0x820E_005D;
const CLOSE: u32 = 0x820E_000C;
const CLOSE_DONE: u32 = 0x820E_0060;
const DISCRETE_DESTROY: u32 = 0x820E_0058;

fn use_of(item: u64, me: u64, on: u64) -> Arg {
    use yalain_world::graph::{Builder, Slot};
    let mut b = Builder::new();
    b.object(
        0x245,
        &[
            Slot::Ref(None),
            Slot::Ref(None),
            Slot::Long(item),
            Slot::Ref(None),
            Slot::Int(0),
            Slot::Long(me),
            Slot::Int((-1.0f32).to_bits()),
            Slot::Long(on),
            Slot::Int(0),
            Slot::Long(0),
            Slot::Int(0),
            Slot::Ref(None),
            Slot::Int(0),
            Slot::Int(316),
            Slot::Int(0),
            Slot::Int(0),
        ],
    );
    Arg::Object(b.graph())
}

/// The hall with a chest of a template beside the start, its kind's lock as given, holding a gem or
/// two and always a crystal.
fn hall(template: u32, lockable: bool, opens_on_unlock: bool) -> Harness {
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    h.server.content = ContentPack {
        objects: vec![ContentObject {
            object: Some(CHEST),
            template,
            description: Description {
                name_text: None,
                package: PACKAGE,
                look: 0x1F00_0F58,
                enter_fx: 0,
                scale: None,
                name: Some((0x1C06_0002, 0x2500_0002)),
                numbers: [0; 6],
                source: "authored for a test".into(),
            },
            cell: 0x0299_0109,
            origin: [60.0, 240.2, -44.6],
            rotation: [1.0, 0.0, 0.0, 0.0],
            kind: Kind::Static,
            label: String::new(),
            placed: "authored for a test".into(),
            destination: None,
            facts: Facts::default(),
            walks: None,
            gate: None,
        }],
        ..ContentPack::default()
    };
    h.server.chests.packages.insert(PACKAGE);
    let mut chest = Props::default();
    chest
        .set("Lock_Lockable", Prop::Bool(lockable))
        .set("Lock_LockOnClose", Prop::Bool(true))
        .set("Lock_KeyID", Prop::Word(KEY_ID))
        .set("GeneratorProfile", Prop::Word(PROFILE));
    if opens_on_unlock {
        chest.set("Lock_OpenOnUnlock", Prop::Bool(true));
    } else {
        chest.set("Lock_IsLocked", Prop::Bool(true));
    }
    h.server
        .catalog
        .insert(yalain_testkit::test_template(template, PACKAGE, chest));
    let mut key = Props::default();
    key.set("Lock_KeyID", Prop::Word(KEY_ID));
    for (t, p) in [
        (KEY, key),
        (GEM, Props::default()),
        (CRYSTAL, Props::default()),
    ] {
        h.server
            .catalog
            .insert(yalain_testkit::test_template(t, 0x3A1, p));
    }
    h.server
        .catalog
        .profiles
        .insert(PROFILE, "GP_TestChestHoard".into());
    h.server.loot.profiles.push(LootProfile {
        name: "GP_TestChestHoard".into(),
        counts: vec![0.0, 0.5, 0.5],
        items: vec![(GEM, 1)],
        extras: vec![(CRYSTAL, 1.0)],
        placed: "authored for a test".into(),
        confidence: "authored".into(),
        chest: None,
    });
    h
}

fn run_for(h: &mut Harness, seconds: f64) {
    let t = h.now.0 + seconds;
    while h.now.0 < t {
        h.step();
    }
}

fn send_use(h: &mut Harness, b: usize, me: u64, item: u64, on: u64, seconds: f64) {
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_of(item, me, on)]),
    );
    run_for(h, seconds);
}

/// What a client saw of the chest and its contents since `from`, in order.
fn seen(h: &Harness, b: usize, from: usize) -> Vec<String> {
    h.world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::DoFx(e) if e.sender.id == CHEST => Some("flash".into()),
            ServerMessage::DoMode(e) if e.sender.id == CHEST => {
                Some(format!("mode {:X}", e.action.0))
            }
            ServerMessage::UpdateBoolVisual(q) if q.object.id == CHEST => {
                Some(if q.value == 1 { "open" } else { "shut" }.to_string())
            }
            ServerMessage::CreateObject(o) if o.weenie.entity_did == GEM => Some("gem".into()),
            ServerMessage::CreateObject(o) if o.weenie.entity_did == CRYSTAL => {
                Some("crystal".into())
            }
            // A clear: by the chest itself, the item then the chest.
            ServerMessage::VisualObjectCall(c)
                if c.object.id == CHEST && c.call.function.0 == chests::DESTROY_CONTAINED =>
            {
                let v = c
                    .call
                    .args
                    .as_ref()
                    .and_then(|a| calls::values(&a.0).ok())?;
                let item = v.iter().find_map(|x| match x {
                    Value::Long(id) if *id != CHEST => Some(*id),
                    _ => None,
                })?;
                let as_sent = auberean_protocol::script::ScriptArgs::from_values(&[
                    Arg::LongInt(item),
                    Arg::LongInt(CHEST),
                ])
                .ok();
                Some(if c.call.args == as_sent {
                    "cleared".into()
                } else {
                    "cleared, the arguments the other way".into()
                })
            }
            ServerMessage::PlayerCall(c) => {
                let v = c.args.as_ref().and_then(|a| calls::values(&a.0).ok())?;
                match c.function.0 {
                    OPEN_DONE => match v.first() {
                        Some(Value::Int(s)) => Some(format!("opened {s}")),
                        _ => None,
                    },
                    CLOSE_DONE => Some("closed".into()),
                    DISCRETE_DESTROY => Some("key gone".into()),
                    chests::DESTROY_CONTAINED => Some("cleared to the player alone".into()),
                    USE_DONE => {
                        let Some(Value::Graph(g)) = v.first() else {
                            return None;
                        };
                        g.iter().find_map(|(_, n)| match n {
                            Node::Script { slots, .. } => {
                                Some(format!("done {} flags {}", slots[11].1, slots[17].1))
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn give_key(h: &mut Harness, me: u64) -> u64 {
    let world = *h
        .server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in")
        .0;
    yalain_world::inventory::give(&mut h.server, &mut h.net, world, KEY, 1);
    h.run(3);
    h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == KEY)
        .expect("a key")
        .id
}

fn close(h: &mut Harness, b: usize, seconds: f64) {
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(CLOSE, &[Arg::LongInt(CHEST)]),
    );
    run_for(h, seconds);
}

/// A locked chest refuses a plain use: its opening is answered locked and it flashes, and the use
/// is not answered.
/// Behaviour: server.places.locked-chest-refuses
#[test]
fn a_locked_chest_refuses_a_plain_use_and_flashes() {
    let mut h = hall(CACHE, true, true);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 0.5);
    assert_eq!(
        seen(&h, a, fa),
        [format!("opened {}", chests::LOCKED), "flash".into()]
    );
}

/// A chest's own key turns, and the chest flashes and plays its opening for everyone; when that has
/// played its opener is told what it holds (made now: a gem or two and the crystal), everyone sees
/// it open, and only the opener is shown the contents; the key is used up and the use answered with
/// the flags of an item used on an object. Closed on request, it plays its closing and locks again.
/// Behaviour: server.places.chest-opens-to-its-key
#[test]
fn a_chests_key_opens_it_its_contents_shown_to_the_opener_alone_and_it_locks_as_it_closes() {
    let mut h = hall(CACHE, true, true);
    let (a, me) = h.player_in_world("one", "Elara");
    let (b, _) = h.player_in_world("two", "Babyfare");
    h.run(10);
    let key = give_key(&mut h, me);
    let (fa, fb) = (h.bots[a].inbox.len(), h.bots[b].inbox.len());
    send_use(&mut h, a, me, key, CHEST, 1.2);
    assert!(seen(&h, a, fa).is_empty(), "the key turns first");
    run_for(&mut h, 0.4);
    assert_eq!(seen(&h, b, fb), ["flash", "mode 41000002"]);
    run_for(&mut h, 4.0);
    let mine = seen(&h, a, fa);
    let gems = mine.iter().filter(|s| *s == "gem").count();
    assert!((1..=2).contains(&gems), "{mine:?}");
    // The contents go unordered: shown once it is open, but not in a set place among the rest.
    let content = |s: &String| s == "gem" || s == "crystal";
    let shown = mine.iter().position(|s| s == "open").expect("shown open");
    assert!(mine[..shown].iter().all(|s| !content(s)), "{mine:?}");
    let told: Vec<&String> = mine[shown..].iter().filter(|s| content(s)).collect();
    assert_eq!(told.len(), gems + 1, "{mine:?}");
    assert_eq!(
        told.iter().filter(|s| **s == "crystal").count(),
        1,
        "{mine:?}"
    );
    let rest: Vec<&String> = mine.iter().filter(|s| !content(s)).collect();
    assert_eq!(
        rest,
        [
            "flash",
            "mode 41000002",
            "opened 0",
            "open",
            "key gone",
            "done 0 flags 317"
        ]
    );
    assert_eq!(
        seen(&h, b, fb),
        ["flash", "mode 41000002", "open"],
        "no contents for others"
    );
    let fa = h.bots[a].inbox.len();
    close(&mut h, a, 0.5);
    assert_eq!(seen(&h, a, fa), ["mode 41000004"]);
    run_for(&mut h, 1.2);
    assert_eq!(seen(&h, a, fa), ["mode 41000004", "closed", "shut"]);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 0.5);
    assert_eq!(
        seen(&h, a, fa),
        [format!("opened {}", chests::LOCKED), "flash".into()],
        "locked again"
    );
}

/// A chest whose key only unlocks it: the key turns, is used up and the use answered, nothing on
/// the chest; a plain use then opens it, unanswered as a use.
/// Behaviour: server.places.chest-unlocked-then-opened
#[test]
fn a_chest_its_key_only_unlocks_opens_to_a_plain_use_after() {
    let mut h = hall(SMALL, true, false);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let key = give_key(&mut h, me);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, key, CHEST, 1.6);
    assert_eq!(seen(&h, a, fa), ["key gone", "done 0 flags 317"]);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let opened = seen(&h, a, fa);
    assert!(
        opened.starts_with(&["flash".into(), "mode 41000002".into(), "opened 0".into()]),
        "{opened:?}"
    );
    assert!(
        !opened.iter().any(|s| s.starts_with("done")),
        "no answer to a plain opening"
    );
}

/// What a chest holds is made anew at each opening, what was left in it cleared for everyone who
/// sees it, by the chest itself between its flash and its opening; an item in an open chest is
/// taken out as from a corpse, into the opener's pack.
/// Behaviour: server.places.chest-filled-at-each-opening
#[test]
fn a_chest_is_filled_anew_at_each_opening_and_an_item_is_taken_out_into_the_pack() {
    let mut h = hall(SMALL, false, false);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let first = h.server.chests.by_id[&CHEST].contents.clone();
    let crystal = *first
        .iter()
        .find(|i| {
            h.server
                .things
                .get(**i)
                .is_some_and(|t| t.template == CRYSTAL)
        })
        .expect("a crystal");
    send_use(&mut h, a, me, crystal, 0, 3.0);
    let world = *h.server.players.keys().next().expect("in");
    assert!(
        h.server.players[&world]
            .play
            .items
            .iter()
            .any(|i| i.id == crystal),
        "in the pack"
    );
    close(&mut h, a, 1.0);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let again = seen(&h, a, fa);
    assert_eq!(
        again.iter().filter(|s| *s == "cleared").count(),
        first.len() - 1,
        "what was left is cleared, not what was taken: {again:?}"
    );
    let at = |what: &str| again.iter().position(|s| s.starts_with(what));
    let (flash, cleared, mode) = (at("flash"), at("cleared"), at("mode"));
    assert!(
        flash.is_some() && flash < cleared && cleared < mode,
        "the flash, the clears, the opening: {again:?}"
    );
    let now = &h.server.chests.by_id[&CHEST].contents;
    assert!(now.iter().all(|i| !first.contains(i)), "made anew");
    assert!(
        first
            .iter()
            .filter(|i| **i != crystal)
            .all(|i| h.server.things.get(*i).is_none()),
        "what was left is gone from the world"
    );
}

/// The client's request to take everything from a container, as the 2017 clients sent it.
fn take_all_request(container: u64, me: u64) -> Arg {
    use yalain_world::graph::{tag, Builder, Slot};
    #[allow(clippy::cast_possible_truncation)]
    let long = |v: u64| {
        [
            Slot::Tagged(tag::LONG, v as u32),
            Slot::Tagged(tag::HIGH, (v >> 32) as u32),
        ]
    };
    let mut slots = vec![
        Slot::Int(0),
        Slot::Int(0),
        Slot::Int(1),
        Slot::Int(0),
        Slot::Int(0),
        Slot::Int(0),
    ];
    slots.extend(long(container));
    slots.extend([Slot::Ref(None), Slot::Int(0), Slot::Int(0), Slot::Ref(None)]);
    slots.extend(long(me));
    let mut g = Builder::new();
    g.object(yalain_world::pack::TAKE_ALL_DESC, &slots);
    Arg::Object(g.graph())
}

/// Taking everything from an open chest brings all it holds into the opener's pack.
/// Behaviour: server.places.chest-taken-all
#[test]
fn everything_in_an_open_chest_is_taken_at_once() {
    let mut h = hall(SMALL, false, false);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let held = h.server.chests.by_id[&CHEST].contents.clone();
    assert!(!held.is_empty());
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(
            yalain_world::pack::function::TAKE_ALL,
            &[take_all_request(CHEST, me)],
        ),
    );
    run_for(&mut h, 3.0);
    let world = *h.server.players.keys().next().expect("in");
    let pack: Vec<u64> = h.server.players[&world]
        .play
        .items
        .iter()
        .map(|i| i.id)
        .collect();
    assert!(held.iter().all(|i| pack.contains(i)), "all in the pack");
}

/// Each item taken all at once into a place of its own in the pack is told in this order: its
/// container cleared, it contained, its container the player, the move answered.
/// Behaviour: server.places.take-all-item-order
#[test]
fn an_item_taken_all_at_once_is_cleared_then_contained_then_held() {
    let mut h = hall(SMALL, false, false);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let held = h.server.chests.by_id[&CHEST].contents.clone();
    assert!(!held.is_empty());
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(
            yalain_world::pack::function::TAKE_ALL,
            &[take_all_request(CHEST, me)],
        ),
    );
    run_for(&mut h, 3.0);
    let order: Vec<&str> = h
        .sent_messages(a, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::UpdateInstanceIdVisual(q) if held.contains(&q.object.id) => {
                Some(if q.value == 0 {
                    "cleared"
                } else if q.value == me {
                    "held"
                } else {
                    "other"
                })
            }
            ServerMessage::Contain(c) if held.contains(&c.0.id) => Some("contained"),
            ServerMessage::PlayerCall(c)
                if c.function.0 == yalain_world::inventory::function::MOVE_DONE =>
            {
                Some("answered")
            }
            _ => None,
        })
        .collect();
    let one = ["cleared", "contained", "held", "answered"];
    assert_eq!(order.len(), one.len() * held.len(), "{order:?}");
    for (n, item) in order.chunks(one.len()).enumerate() {
        assert_eq!(item, one, "item {n}");
    }
}

/// A chest a quest keeps refuses at once a player whose quest is not at the phase it names: "wrong
/// quest", its flags, nothing opened; a player at that phase opens it.
/// Behaviour: server.places.chest-kept-by-a-quest
#[test]
fn a_chest_a_quest_keeps_refuses_a_player_not_at_its_phase() {
    let mut h = hall(SMALL, false, false);
    let quest = 0x8000_038F;
    let mut chest = Props::default();
    chest
        .set("GeneratorProfile", Prop::Word(PROFILE))
        .set("Usage_RequiredQuest", Prop::Word(quest))
        .set("Usage_RequiredQuestStatus", Prop::Word(0x1000_0002));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(SMALL, PACKAGE, chest));
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 0.5);
    assert_eq!(
        seen(&h, a, fa),
        [format!(
            "done {} flags {}",
            chests::WRONG_QUEST,
            chests::WRONG_QUEST_FLAGS
        )]
    );
    for p in h.server.players.values_mut() {
        p.play.quests.push(yalain_world::state::QuestState {
            quest,
            status: yalain_world::quests::status::UNDERWAY,
            phase: 1,
            started: 0,
            updated: 0,
        });
    }
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 0.5);
    assert_eq!(
        seen(&h, a, fa),
        [format!(
            "done {} flags {}",
            chests::WRONG_QUEST,
            chests::WRONG_QUEST_FLAGS
        )],
        "under way at another phase"
    );
    for p in h.server.players.values_mut() {
        p.play.quests[0].phase = 2;
    }
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 2.0);
    assert!(
        seen(&h, a, fa).contains(&"opened 0".to_string()),
        "at its phase it opens"
    );
}

/// An open chest whose opener goes more than six meters from it closes: it plays its closing, the
/// opener is told, and everyone sees it shut.
/// Behaviour: server.places.chest-closes-when-its-opener-walks-away
#[test]
fn an_open_chest_closes_when_its_opener_walks_away() {
    let mut h = hall(SMALL, false, false);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    send_use(&mut h, a, me, CHEST, 0, 2.0);
    let world = *h.server.players.keys().next().expect("in");
    let start = h.server.players[&world].position;
    let stamp = h.server.players[&world].teleport_stamp;
    let step = |h: &mut Harness, dx: f32| {
        let to =
            auberean_primitives::Vec3::new(start.origin[0] + dx, start.origin[1], start.origin[2]);
        h.bots[a].send(
            true,
            queue::WEENIE,
            &yalain_testkit::play::report(
                start.cell,
                to,
                0,
                yalain_world::world::IDLE_MOTION,
                stamp,
            ),
        );
        // The world looks once a second, then the chest plays its closing.
        run_for(h, 3.5);
    };
    let fa = h.bots[a].inbox.len();
    step(&mut h, 4.0);
    assert!(seen(&h, a, fa).is_empty(), "still near");
    step(&mut h, 8.0);
    assert_eq!(seen(&h, a, fa), ["mode 41000004", "closed", "shut"]);
}

/// An item in the pack that its quest keeps from the player is used no more than taken: refused, the
/// answer as a take's; when the quest is where it asks, the use goes on to what the item does, here
/// nothing, so refused as unusable.
/// Behaviour: server.inventory.use-refused-by-the-quest-for-taking
#[test]
fn an_item_in_the_pack_its_quest_keeps_is_refused_by_its_use() {
    use yalain_content::quests::{QuestDef, QuestTable};
    use yalain_world::item_use::refusal;
    use yalain_world::quests::status;
    use yalain_world::state::QuestState;
    const QUEST: u32 = 0x8000_037B;
    const PIECE: u32 = 0x4700_7B09;
    let mut h = hall(SMALL, false, false);
    let mut piece = Props::default();
    piece
        .set("Usage_RequiredQuest_ForTaking", Prop::Word(QUEST))
        .set(
            "Usage_RequiredQuestStatus_ForTaking",
            Prop::Word(status::UNDERWAY | 2),
        );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(PIECE, 0x200, piece));
    let def = |hidden: bool| QuestDef {
        duration_by_calendar: false,
        ends_as_given: false,
        timed_phase: 0,
        id: QUEST,
        name: yalain_content::Words::Ref(0xA860_7CEC, 0x2500_17EE),
        description: (0x6C45_9364, 0x2500_17EE),
        icon: 0,
        play_fx: false,
        journals: Vec::new(),
        challenge: -999,
        duration: 0.0,
        retry: 0.0,
        xp: 0,
        cancellable: false,
        placed: "authored for a test".into(),
        hidden,
        effects: Vec::new(),
        subquests: Vec::new(),
        min_level: 0,
        fails_on_death: false,
        fails_on_logout: false,
        fails_on_teleport: false,
        once: false,
        fellows: yalain_content::quests::Fellows::default(),
        ranges: Vec::new(),
        hero_only: false,
        pay: yalain_content::quests::CompletionPay::default(),
        required: None,
        cancel_wait: None,
    };
    h.server.quests = QuestTable {
        quests: vec![def(false)],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let world = *h.server.players.keys().next().expect("in");
    yalain_world::inventory::give(&mut h.server, &mut h.net, world, PIECE, 1);
    h.run(3);
    let item = h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == PIECE)
        .expect("given")
        .id;
    let set = |h: &mut Harness, phase: Option<u32>| {
        h.server.players.get_mut(&world).expect("in").play.quests = phase
            .map(|phase| QuestState {
                quest: QUEST,
                status: status::UNDERWAY,
                phase,
                started: 0,
                updated: 0,
            })
            .into_iter()
            .collect();
    };
    let answer = |h: &mut Harness| {
        let from = h.bots[a].inbox.len();
        send_use(h, a, me, item, 0, 3.0);
        seen(h, a, from)
            .into_iter()
            .filter(|s| s.starts_with("done"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        answer(&mut h),
        [format!("done {} flags 316", refusal::LACKING_QUEST_TAKE)],
        "never had"
    );
    set(&mut h, Some(1));
    assert_eq!(
        answer(&mut h),
        [format!(
            "done {} flags 316",
            refusal::WRONG_QUEST_STATUS_TAKE
        )],
        "at another phase"
    );
    h.server.quests.quests = vec![def(true)];
    assert_eq!(
        answer(&mut h),
        [format!("done {} flags 316", refusal::MYSTERIOUS_TAKE)],
        "a hidden quest"
    );
    set(&mut h, Some(2));
    assert_eq!(
        answer(&mut h),
        [format!(
            "done {} flags 316",
            yalain_world::places::USE_STATUS_IN_USE
        )],
        "where it asks: nothing it does"
    );
}

/// An item in the pack whose template names a quest for its use as well as one for its taking is
/// judged by the one for its use: with its taking's quest under way, as its taking left it, it is
/// used while its use's quest can be given; with that quest under way it is refused with the use's
/// own refusal, not a take's.
/// Behaviour: server.inventory.use-judged-by-its-own-quest
#[test]
fn an_item_in_the_pack_naming_a_quest_for_its_use_is_judged_by_that_quest() {
    use yalain_content::quests::{QuestDef, QuestTable};
    use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
    use yalain_world::item_use::{refusal, UsageEffect, CAN_BE_BESTOWED};
    use yalain_world::quests::status;
    use yalain_world::state::QuestState;
    const TAKEN: u32 = 0x8000_01D1;
    const USED: u32 = 0x8000_01C7;
    const BOOK: u32 = 0x4700_7B0A;
    const TEACHES: u32 = 0x6F00_1CAD;
    const RECIPE: u32 = 0x6F00_1CAE;
    let mut h = hall(SMALL, false, false);
    let mut book = Props::default();
    book.set("Usage_RequiredQuest_ForTaking", Prop::Word(TAKEN))
        .set(
            "Usage_RequiredQuestStatus_ForTaking",
            Prop::Word(CAN_BE_BESTOWED),
        )
        .set("Usage_RequiredQuest", Prop::Word(USED))
        .set("Usage_RequiredQuestStatus", Prop::Word(CAN_BE_BESTOWED));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(BOOK, 0x200, book));
    h.server.item_uses.insert(
        BOOK,
        vec![UsageEffect {
            state: TEACHES,
            spellcraft: 1.0,
        }],
    );
    h.server.effect_table.effects.insert(
        TEACHES,
        EffectDef {
            state: TEACHES,
            kind: EffectKind::GrantRecipe(RECIPE),
            duration: Scale(Vec::new()),
            priority: Scale(Vec::new()),
            fx: 0,
            external_flags: 0,
            internal_flags: 0x4040_0012,
            ends_at_logout: false,
            ends_at_teleport: false,
            enum_value: 0,
            eq_class: 0,
            name: None,
        },
    );
    let def = |id: u32| QuestDef {
        duration_by_calendar: false,
        ends_as_given: false,
        timed_phase: 0,
        id,
        name: yalain_content::Words::Ref(0xA860_7CEC, 0x2500_17EE),
        description: (0x6C45_9364, 0x2500_17EE),
        icon: 0,
        play_fx: false,
        journals: Vec::new(),
        challenge: -999,
        duration: 0.0,
        retry: 0.0,
        xp: 0,
        cancellable: false,
        placed: "authored for a test".into(),
        hidden: false,
        effects: Vec::new(),
        subquests: Vec::new(),
        min_level: 0,
        fails_on_death: false,
        fails_on_logout: false,
        fails_on_teleport: false,
        once: false,
        fellows: yalain_content::quests::Fellows::default(),
        ranges: Vec::new(),
        hero_only: false,
        pay: yalain_content::quests::CompletionPay::default(),
        required: None,
        cancel_wait: None,
    };
    h.server.quests = QuestTable {
        quests: vec![def(TAKEN), def(USED)],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let world = *h.server.players.keys().next().expect("in");
    let under_way = |quest: u32| QuestState {
        quest,
        status: status::UNDERWAY,
        phase: 1,
        started: 0,
        updated: 0,
    };
    let give_book = |h: &mut Harness| {
        yalain_world::inventory::give(&mut h.server, &mut h.net, world, BOOK, 1);
        h.run(3);
        h.server.players[&world]
            .play
            .items
            .iter()
            .find(|i| i.template == BOOK)
            .expect("given")
            .id
    };
    let taught = |h: &Harness, from: usize| {
        h.calls(a, from).iter().any(|(f, v)| {
            *f == yalain_world::craft::function::ADD_RECIPE
                && v.iter().any(|x| matches!(x, Value::Int(r) if *r == RECIPE))
        })
    };
    let item = give_book(&mut h);
    h.server.players.get_mut(&world).expect("in").play.quests = vec![under_way(TAKEN)];
    let from = h.bots[a].inbox.len();
    send_use(&mut h, a, me, item, 0, 3.0);
    let done: Vec<String> = seen(&h, a, from)
        .into_iter()
        .filter(|s| s.starts_with("done"))
        .collect();
    assert!(
        done.len() == 1 && done[0].starts_with("done 0 "),
        "used: {done:?}"
    );
    assert!(taught(&h, from), "what its use does, done");
    let item = give_book(&mut h);
    h.server.players.get_mut(&world).expect("in").play.quests =
        vec![under_way(TAKEN), under_way(USED)];
    let from = h.bots[a].inbox.len();
    send_use(&mut h, a, me, item, 0, 3.0);
    let done: Vec<String> = seen(&h, a, from)
        .into_iter()
        .filter(|s| s.starts_with("done"))
        .collect();
    assert!(
        done.len() == 1 && done[0].starts_with(&format!("done {} ", refusal::WRONG_QUEST_STATUS)),
        "its use's own refusal: {done:?}"
    );
    assert!(!taught(&h, from), "nothing done");
}

/// An item its quest keeps from the player is not taken out of a chest: refused at once, the
/// request's flags kept, for a quest the player never had (10022), for one not where the item
/// needs it (10021), for a hidden one either way (10042); with the quest where it needs it, the
/// item is taken, and one that names no status is taken with the quest under way at any phase.
/// Behaviour: server.items.take-kept-by-a-quest
#[test]
fn an_item_its_quest_keeps_is_refused_when_taken_until_the_quest_is_where_it_needs_it() {
    use yalain_content::quests::{QuestDef, QuestTable};
    use yalain_world::item_use::refusal;
    use yalain_world::quests::status;
    use yalain_world::state::QuestState;
    const QUEST: u32 = 0x8000_037B;
    let mut h = hall(SMALL, false, false);
    let mut crystal = Props::default();
    crystal
        .set("Usage_RequiredQuest_ForTaking", Prop::Word(QUEST))
        .set(
            "Usage_RequiredQuestStatus_ForTaking",
            Prop::Word(status::UNDERWAY | 2),
        );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(CRYSTAL, 0x3A1, crystal));
    // A gem that names the quest and no status: the quest under way, at any phase, will do.
    let mut gem = Props::default();
    gem.set("Usage_RequiredQuest_ForTaking", Prop::Word(QUEST));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(GEM, 0x3A1, gem));
    let def = |hidden: bool| QuestDef {
        duration_by_calendar: false,
        ends_as_given: false,
        id: QUEST,
        name: yalain_content::Words::Ref(0xA860_7CEC, 0x2500_17EE),
        description: (0x6C45_9364, 0x2500_17EE),
        icon: 0,
        play_fx: false,
        journals: Vec::new(),
        challenge: -999,
        duration: 0.0,
        timed_phase: 0,
        retry: 0.0,
        xp: 0,
        cancellable: false,
        placed: "authored for a test".into(),
        hidden,
        effects: Vec::new(),
        subquests: Vec::new(),
        min_level: 0,
        fails_on_death: false,
        fails_on_logout: false,
        fails_on_teleport: false,
        once: false,
        fellows: yalain_content::quests::Fellows::default(),
        ranges: Vec::new(),
        hero_only: false,
        pay: yalain_content::quests::CompletionPay::default(),
        required: None,
        cancel_wait: None,
    };
    h.server.quests = QuestTable {
        quests: vec![def(false)],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    send_use(&mut h, a, me, CHEST, 0, 1.6);
    let crystal = *h.server.chests.by_id[&CHEST]
        .contents
        .iter()
        .find(|i| {
            h.server
                .things
                .get(**i)
                .is_some_and(|t| t.template == CRYSTAL)
        })
        .expect("a crystal");
    let gem = *h.server.chests.by_id[&CHEST]
        .contents
        .iter()
        .find(|i| h.server.things.get(**i).is_some_and(|t| t.template == GEM))
        .expect("a gem");
    let world = *h.server.players.keys().next().expect("in");
    let set = |h: &mut Harness, phase: Option<u32>| {
        h.server.players.get_mut(&world).expect("in").play.quests = phase
            .map(|phase| QuestState {
                quest: QUEST,
                status: status::UNDERWAY,
                phase,
                started: 0,
                updated: 0,
            })
            .into_iter()
            .collect();
    };
    let taken = |h: &Harness, item: u64| {
        h.server.players[&world]
            .play
            .items
            .iter()
            .any(|i| i.id == item)
    };
    let answer_to = |h: &mut Harness, item: u64| {
        let from = h.bots[a].inbox.len();
        send_use(h, a, me, item, 0, 3.0);
        seen(h, a, from)
            .into_iter()
            .filter(|s| s.starts_with("done"))
            .collect::<Vec<_>>()
    };
    let answer = |h: &mut Harness| answer_to(h, crystal);
    assert_eq!(
        answer(&mut h),
        [format!("done {} flags 316", refusal::LACKING_QUEST_TAKE)],
        "never had"
    );
    set(&mut h, Some(1));
    assert_eq!(
        answer(&mut h),
        [format!(
            "done {} flags 316",
            refusal::WRONG_QUEST_STATUS_TAKE
        )],
        "at another phase"
    );
    h.server.quests.quests = vec![def(true)];
    assert_eq!(
        answer(&mut h),
        [format!("done {} flags 316", refusal::MYSTERIOUS_TAKE)],
        "hidden"
    );
    assert!(!taken(&h, crystal), "not taken while refused");
    h.server.quests.quests = vec![def(false)];
    set(&mut h, Some(2));
    assert!(answer(&mut h).is_empty(), "a take is not answered as a use");
    assert!(taken(&h, crystal), "taken with the quest at its phase");
    assert!(answer_to(&mut h, gem).is_empty());
    assert!(
        taken(&h, gem),
        "an item naming no status: taken with the quest under way"
    );
}

/// A key gone from the pack when it has turned opens nothing, shows nothing and is not used up; one
/// gone as the chest opens shows nothing, and the chest shuts locked.
/// Behaviour: server.places.a-key-gone-opens-no-chest
#[test]
fn a_key_out_of_the_pack_before_a_chest_opens_shows_nothing_and_is_not_used_up() {
    for (when, moved) in [(0.05, false), (1.5, true)] {
        let mut h = hall(CACHE, true, true);
        let (a, me) = h.player_in_world("one", "Elara");
        h.run(10);
        let key = give_key(&mut h, me);
        let from = h.bots[a].inbox.len();
        send_use(&mut h, a, me, key, CHEST, when);
        assert_eq!(
            seen(&h, a, from).contains(&"flash".to_string()),
            moved,
            "it has begun to open"
        );
        let world = *h.server.players.keys().next().expect("in");
        h.server
            .players
            .get_mut(&world)
            .expect("in")
            .play
            .items
            .retain(|i| i.id != key);
        run_for(&mut h, 8.0);
        assert!(h.server.things.get(key).is_some(), "not used up");
        let told = seen(&h, a, from);
        assert!(
            !told
                .iter()
                .any(|t| t == "gem" || t == "crystal" || t == "open"),
            "{told:?}"
        );
        let c = &h.server.chests.by_id[&CHEST];
        assert!(!c.unlocked, "still locked");
        assert!(c.opener.is_none(), "nobody has it open");
        assert_eq!(c.phase, yalain_world::usable::chests::Phase::Closed, "shut");
    }
}

/// A key's asking to go down while it turns is refused: it turns, the chest opens and the key is
/// used up.
/// Behaviour: server.places.a-key-gone-opens-no-chest
#[test]
fn a_key_is_not_put_down_while_it_turns_at_a_chest() {
    use yalain_world::inventory::{move_graph, Move};
    let mut h = hall(CACHE, true, true);
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let key = give_key(&mut h, me);
    let from = h.bots[a].inbox.len();
    send_use(&mut h, a, me, key, CHEST, 0.05);
    let down = Move {
        move_type: yalain_world::drops::DROP,
        merge: true,
        unlock: true,
        check_take: true,
        all_taken: true,
        grab: true,
        contain: true,
        auto_merge: true,
        from: me,
        actual_from: me,
        item: key,
        split_item: key,
        quantity: 1,
        quantity_left: 1,
        ..Move::default()
    };
    let call = server_call(
        yalain_world::drops::function::MOVE_ITEM,
        &[move_graph(&down)],
    );
    h.bots[a].send(true, auberean_protocol::queue::WEENIE, &call);
    run_for(&mut h, 6.0);
    let told = seen(&h, a, from);
    assert!(told.contains(&"key gone".to_string()), "{told:?}");
    assert!(told.contains(&"open".to_string()), "{told:?}");
}

/// A chest whose opener leaves the world is shut for the next to open, whether it stood open or was
/// still opening.
/// Behaviour: server.places.a-chest-its-opener-left-opens-again
#[test]
fn a_chest_whose_opener_leaves_the_world_opens_for_the_next() {
    for still_opening in [false, true] {
        let mut h = hall(SMALL, false, false);
        let (a, me) = h.player_in_world("one", "Elara");
        let (b, them) = h.player_in_world("two", "Babyfare");
        h.run(10);
        send_use(
            &mut h,
            a,
            me,
            CHEST,
            0,
            if still_opening { 0.2 } else { 3.0 },
        );
        let world = *h
            .server
            .players
            .iter()
            .find(|(_, p)| p.character == me)
            .expect("in")
            .0;
        yalain_world::world::leave(&mut h.server, &mut h.net, world);
        run_for(&mut h, 3.0);
        let c = &h.server.chests.by_id[&CHEST];
        assert!(c.opener.is_none(), "nobody has it open");
        assert_eq!(c.phase, yalain_world::usable::chests::Phase::Closed, "shut");
        let fb = h.bots[b].inbox.len();
        send_use(&mut h, b, them, CHEST, 0, 3.0);
        assert!(
            seen(&h, b, fb).contains(&"opened 0".to_string()),
            "{:?}",
            seen(&h, b, fb)
        );
    }
}

/// What a chest draws is treasure of the level its profile's row names, each piece worth a draw from
/// the row's band and carrying what that level gives it; its extras aren't; a profile whose row names
/// none leaves its draw as its template has it.
/// Behaviour: server.places.a-chests-draw-is-treasure-of-its-level
#[test]
fn a_chests_draw_is_treasure_of_the_level_its_row_names() {
    let opened = |chest: Option<yalain_content::ChestTreasure>| {
        let mut h = hall(SMALL, false, false);
        for p in &mut h.server.loot.profiles {
            p.chest = chest;
        }
        h.server.treasure.equipment.insert(0x3A1);
        let (a, me) = h.player_in_world("one", "Elara");
        h.run(10);
        let props = &mut h
            .server
            .catalog
            .templates
            .get_mut(&SMALL)
            .expect("made")
            .props;
        props.set("Lock_Lockable", Prop::Bool(false));
        send_use(&mut h, a, me, CHEST, 0, 1.6);
        let c = h.server.chests.by_id[&CHEST].contents.clone();
        c.iter()
            .map(|i| {
                let t = h.server.things.get(*i).expect("made");
                (t.template, t.value, t.own.min_level)
            })
            .collect::<Vec<_>>()
    };
    let got = opened(Some(yalain_content::ChestTreasure {
        level: 45,
        value: (130, 189),
    }));
    assert!(got.iter().any(|(t, _, _)| *t == GEM), "{got:?}");
    for (t, v, least) in &got {
        if *t == GEM {
            assert!((130..=189).contains(v), "{v}");
            assert!(least.is_some_and(|l| (45..=48).contains(&l)), "{least:?}");
        } else {
            assert_eq!((*t, *v, *least), (CRYSTAL, 0, None), "an extra");
        }
    }
    let plain = opened(None);
    assert!(
        plain.iter().all(|(_, v, least)| *v == 0 && least.is_none()),
        "{plain:?}"
    );
}

/// A chest's profile whose row names a rare and a level rolls the rare once at each opening, drawn at
/// that level: at a chance of 1 each of three openings holds the one rare whose window holds level
/// 45 and never the one whose window stops at 10, beside the gems and the crystal; a row that names
/// no level holds none.
/// Behaviour: server.places.a-chests-rare-once-an-opening
#[test]
fn a_chests_rare_is_rolled_once_at_each_opening_at_its_rows_level() {
    use yalain_content::pools::{Draws, Entry, Pool, Target, OPEN_ABOVE};
    const HIGH_RARE: u32 = 0x4700_2109;
    const LOW_RARE: u32 = 0x4700_210A;
    let opened = |chest: Option<yalain_content::ChestTreasure>| {
        let mut h = hall(SMALL, false, false);
        for p in &mut h.server.loot.profiles {
            p.chest = chest;
        }
        for t in [HIGH_RARE, LOW_RARE] {
            h.server
                .catalog
                .insert(yalain_testkit::test_template(t, 0x3A1, Props::default()));
        }
        let entry = |t: u32, least: i32, most: i32| Entry {
            to: Target::Template(t),
            weight: 1.0,
            least,
            most,
        };
        h.server.loot.pools.pools.insert(
            "GP_Rares".into(),
            Pool {
                name: "GP_Rares".into(),
                race: 0,
                own: 0.0,
                entries: vec![entry(HIGH_RARE, 40, OPEN_ABOVE), entry(LOW_RARE, 0, 10)],
            },
        );
        h.server.loot.pools.profiles.insert(
            "GP_TestChestHoard".into(),
            Draws {
                draws: Vec::new(),
                rare: Some(("GP_Rares".into(), 1.0)),
            },
        );
        let (a, me) = h.player_in_world("one", "Elara");
        h.run(10);
        let mut held = Vec::new();
        for _ in 0..3 {
            send_use(&mut h, a, me, CHEST, 0, 1.6);
            let c = h.server.chests.by_id[&CHEST].contents.clone();
            held.push(
                c.iter()
                    .map(|i| h.server.things.get(*i).expect("made").template)
                    .collect::<Vec<_>>(),
            );
            close(&mut h, a, 1.6);
        }
        held
    };
    for got in opened(Some(yalain_content::ChestTreasure {
        level: 45,
        value: (130, 189),
    })) {
        let rares = got.iter().filter(|t| **t == HIGH_RARE).count();
        assert_eq!(rares, 1, "one rare: {got:08X?}");
        assert!(!got.contains(&LOW_RARE), "{got:08X?}");
        assert!(got.contains(&GEM) && got.contains(&CRYSTAL), "{got:08X?}");
    }
    for got in opened(None) {
        assert!(
            !got.contains(&HIGH_RARE) && !got.contains(&LOW_RARE),
            "{got:08X?}"
        );
    }
}

/// A chest's profile draws at the operator's loot rate: none of its gems at 0, twice its one or two
/// at 2; its extra (the crystal) is drawn as it is.
/// Behaviour: server.operator.loot-rate
#[test]
fn a_chests_draw_is_at_the_operators_loot_rate() {
    let opened = |rate: f64| {
        let mut h = hall(SMALL, false, false);
        h.server.cfg.rates.loot = rate;
        let (a, me) = h.player_in_world("one", "Elara");
        h.run(10);
        send_use(&mut h, a, me, CHEST, 0, 1.6);
        let c = h.server.chests.by_id[&CHEST].contents.clone();
        let of = |template: u32| {
            c.iter()
                .filter(|i| {
                    h.server
                        .things
                        .get(**i)
                        .is_some_and(|t| t.template == template)
                })
                .count()
        };
        (of(GEM), of(CRYSTAL))
    };
    assert_eq!(opened(0.0), (0, 1));
    let (gems, crystals) = opened(2.0);
    assert!([2, 4].contains(&gems), "{gems}");
    assert_eq!(crystals, 1);
    let (gems, _) = opened(1.0);
    assert!([1, 2].contains(&gems), "{gems}");
}

/// A hidden quest of one phase, as a chest's own quest is, its id and its name in the install.
const CHEST_QUEST: u32 = 0x8000_02CE;

fn hidden_quest(h: &mut Harness) {
    h.server
        .quests
        .quests
        .push(yalain_content::quests::QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: CHEST_QUEST,
            name: yalain_content::Words::Ref(0, 0),
            description: (0, 0),
            icon: 0,
            play_fx: false,
            journals: vec![(1, 0)],
            challenge: 0,
            duration: 0.0,
            timed_phase: 0,
            retry: 0.0,
            xp: 0,
            cancellable: false,
            placed: "authored for a test".into(),
            hidden: true,
            effects: Vec::new(),
            subquests: Vec::new(),
            min_level: 0,
            fails_on_death: false,
            fails_on_logout: false,
            fails_on_teleport: false,
            once: false,
            fellows: yalain_content::quests::Fellows::default(),
            ranges: Vec::new(),
            hero_only: false,
            pay: yalain_content::quests::CompletionPay::default(),
            required: None,
            cancel_wait: None,
        });
    h.server
        .quest_ids
        .insert("QuestTestChestControl".into(), CHEST_QUEST);
}

/// A chest kept by its own quest, whose use completes that quest; and a player holding it.
fn control_chest() -> (Harness, usize, u64) {
    let mut h = hall(SMALL, false, false);
    hidden_quest(&mut h);
    let mut chest = Props::default();
    chest
        .set("GeneratorProfile", Prop::Word(PROFILE))
        .set("Usage_RequiredQuest", Prop::Word(CHEST_QUEST))
        .set("Usage_RequiredQuestStatus", Prop::Word(0x1000_0000))
        .set(
            "Usage_Effect1",
            Prop::Text("Eff_CompleteQuestTestChestControl".into()),
        );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(SMALL, PACKAGE, chest));
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    for p in h.server.players.values_mut() {
        p.play.quests.push(yalain_world::state::QuestState {
            quest: CHEST_QUEST,
            status: yalain_world::quests::status::UNDERWAY,
            phase: 1,
            started: 0,
            updated: 0,
        });
    }
    (h, a, me)
}

/// A chest whose kind completes its own quest opens for its holder, the quest over as it begins, and
/// refuses it after with the refusal of a hidden quest.
/// Behaviour: server.places.a-chests-use-comes-on-its-opener
#[test]
fn a_chest_that_completes_its_own_quest_opens_once() {
    let (mut h, a, me) = control_chest();
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 0.1);
    let held = |h: &Harness| {
        let p = h.server.players.values().next().expect("in the world");
        yalain_world::quests::phase_of(&p.play.quests, CHEST_QUEST)
    };
    assert_eq!(held(&h), 0, "over as it begins to open");
    run_for(&mut h, 2.0);
    assert!(seen(&h, a, fa).iter().any(|s| s.starts_with("opened")));
    close(&mut h, a, 2.0);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 2.0);
    assert_eq!(
        seen(&h, a, fa),
        [format!(
            "done {} flags {}",
            yalain_world::item_use::refusal::MYSTERIOUS_USE,
            chests::WRONG_QUEST_FLAGS
        )]
    );
}

/// A chest whose kind needs its quest able to be given opens for a player who has never had it, the
/// quest given as it begins to open, and refuses that player while the quest is under way.
/// Behaviour: server.places.chest-for-a-quest-able-to-be-given
#[test]
fn a_chest_needing_its_quest_able_to_be_given_opens_for_one_who_may_be_given_it() {
    let mut h = hall(SMALL, false, false);
    hidden_quest(&mut h);
    let mut chest = Props::default();
    chest
        .set("GeneratorProfile", Prop::Word(PROFILE))
        .set("Usage_RequiredQuest", Prop::Word(CHEST_QUEST))
        .set("Usage_RequiredQuestStatus", Prop::Word(0x5000_0000))
        .set(
            "Usage_Effect1",
            Prop::Text("Eff_BestowQuestTestChestControl".into()),
        );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(SMALL, PACKAGE, chest));
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 2.0);
    assert!(
        seen(&h, a, fa).iter().any(|s| s.starts_with("opened")),
        "never had: it opens"
    );
    let p = h.server.players.values().next().expect("in the world");
    assert_eq!(
        yalain_world::quests::phase_of(&p.play.quests, CHEST_QUEST),
        1,
        "given as it opens"
    );
    close(&mut h, a, 2.0);
    let fa = h.bots[a].inbox.len();
    send_use(&mut h, a, me, CHEST, 0, 2.0);
    assert_eq!(
        seen(&h, a, fa),
        [format!(
            "done {} flags {}",
            yalain_world::item_use::refusal::MYSTERIOUS_USE,
            chests::WRONG_QUEST_FLAGS
        )],
        "under way: not to be given now"
    );
}

/// A use accepted on the way to a chest doesn't open it if another of its kind has completed the
/// quest that keeps them both.
/// Behaviour: server.places.a-chests-use-comes-on-its-opener
#[test]
fn a_chest_walked_to_refuses_once_its_quest_is_over() {
    let (mut h, a, me) = control_chest();
    const OTHER: u64 = CHEST + 1;
    let mut far = h.server.content.objects[0].clone();
    far.object = Some(OTHER);
    far.origin[0] += 20.0;
    h.server.content.objects.push(far);
    h.run(10);
    send_use(&mut h, a, me, OTHER, 0, 0.1);
    let (&conn, p) = h.server.players.iter().next().expect("in the world");
    assert!(p.walking_to.is_some(), "on its way");
    let clock = h.clock();
    let u = p.walking_to.clone().expect("walking").0;
    let mut here = u.clone();
    here.item = CHEST;
    yalain_world::usable::chests::at_chest(&mut h.server, &mut h.net, conn, here, clock);
    let fa = h.bots[a].inbox.len();
    yalain_world::usable::chests::at_chest(&mut h.server, &mut h.net, conn, u, clock);
    run_for(&mut h, 2.0);
    assert!(
        h.server
            .chests
            .by_id
            .get(&OTHER)
            .is_none_or(|c| c.contents.is_empty()),
        "nothing made in the other"
    );
    assert!(seen(&h, a, fa).iter().any(|s| s.starts_with("done")));
}

/// What a chest's kind names by an effect the install holds comes on its opener with the opening,
/// and once though its quest is named too.
/// Behaviour: server.places.a-chests-use-comes-on-its-opener
#[test]
fn a_chests_quest_effect_held_as_a_state_moves_its_quest_once() {
    use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
    const STATE: u32 = 0x6F00_7700;
    let (mut h, a, me) = control_chest();
    let mut phases = h.server.quests.quests[0].clone();
    phases.journals = vec![(1, 0), (2, 0), (3, 0)];
    phases.hidden = false;
    h.server.quests.quests[0] = phases;
    let mut chest = h.server.catalog.get(SMALL).expect("the kind").props.clone();
    chest.set(
        "Usage_Effect1",
        Prop::Text("Eff_IncrementQuestTestChestControl".into()),
    );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(SMALL, PACKAGE, chest));
    h.server.item_uses.insert(
        SMALL,
        vec![yalain_world::item_use::UsageEffect {
            state: STATE,
            spellcraft: 1.0,
        }],
    );
    h.server.effect_table.effects.insert(
        STATE,
        EffectDef {
            state: STATE,
            kind: EffectKind::Quest {
                quest: CHEST_QUEST,
                update: yalain_world::quests::update::INCREMENT,
            },
            duration: Scale::default(),
            priority: Scale::default(),
            fx: 0,
            external_flags: 0,
            internal_flags: 0,
            ends_at_logout: false,
            ends_at_teleport: false,
            enum_value: 0,
            eq_class: 0,
            name: None,
        },
    );
    send_use(&mut h, a, me, CHEST, 0, 0.1);
    let p = h.server.players.values().next().expect("in the world");
    assert_eq!(
        yalain_world::quests::phase_of(&p.play.quests, CHEST_QUEST),
        2,
        "one move, not two"
    );
}

/// A chest's death treasure, at a chance of 1, comes only with an opening its key paid for: a sigil
/// cache holds it at each opening its key makes, a chest its key only unlocks at the one opening
/// after, and never again while it stays unlocked; a chest no key opens never holds it, opened
/// again and again.
/// Behaviour: server.places.chest-death-treasure-paid-by-its-key
#[test]
fn a_chests_death_treasure_comes_only_with_an_opening_its_key_paid_for() {
    const TREASURE: u32 = 0x4700_0F22;
    let opening = |template: u32, lockable: bool, opens_on_unlock: bool, plan: &[bool]| {
        let mut h = hall(template, lockable, opens_on_unlock);
        h.server.catalog.insert(yalain_testkit::test_template(
            TREASURE,
            0x3A1,
            Props::default(),
        ));
        h.server.loot.treasures = vec![yalain_content::DeathTreasure {
            from: yalain_content::Dropper::Template(template),
            item: TREASURE,
            chance: 1.0,
            requires: None,
            placed: "authored for a test".into(),
            confidence: "authored".into(),
        }];
        if lockable && !opens_on_unlock {
            let props = &mut h
                .server
                .catalog
                .templates
                .get_mut(&template)
                .expect("made")
                .props;
            props.set("Lock_LockOnClose", Prop::Bool(false));
        }
        let (a, me) = h.player_in_world("one", "Elara");
        h.run(10);
        let mut held = Vec::new();
        for by_key in plan {
            if *by_key {
                let key = give_key(&mut h, me);
                send_use(&mut h, a, me, key, CHEST, 1.6);
            }
            if !(*by_key && opens_on_unlock) {
                send_use(&mut h, a, me, CHEST, 0, 1.6);
            }
            run_for(&mut h, 4.0);
            let c = h.server.chests.by_id[&CHEST].contents.clone();
            held.push(
                c.iter()
                    .filter(|i| {
                        h.server
                            .things
                            .get(**i)
                            .is_some_and(|t| t.template == TREASURE)
                    })
                    .count(),
            );
            close(&mut h, a, 3.0);
        }
        held
    };
    assert_eq!(opening(CACHE, true, true, &[true, true]), [1, 1], "a cache");
    assert_eq!(
        opening(SMALL, true, false, &[true, false, false]),
        [1, 0, 0],
        "unlocked once"
    );
    assert_eq!(
        opening(SMALL, false, false, &[false; 3]),
        [0, 0, 0],
        "no key"
    );
}

/// What an open chest holds of a template.
fn held_of(h: &Harness, template: u32) -> Vec<u64> {
    h.server.chests.by_id[&CHEST]
        .contents
        .iter()
        .copied()
        .filter(|i| {
            h.server
                .things
                .get(*i)
                .is_some_and(|t| t.template == template && t.container == Some(CHEST))
        })
        .collect()
}

/// A chest's death treasure that names a quest is in the chest for an opener whose quest is where
/// it needs it, at every such opening, though no key opens the chest: a chest with no draw and no
/// lock holds nothing for a player without the quest; with the quest at its phase it holds the item
/// at each opening, the one left from before cleared, so one is in the world at a time; taken, and
/// the quest moved on as its taking moves it, the next opening holds nothing, and the one taken
/// stays in the pack.
/// Behaviour: server.places.chest-holds-a-quests-item
#[test]
fn a_chest_holds_a_quests_item_for_its_opener_only_while_the_quest_is_where_it_needs_it() {
    const PIECE: u32 = 0x4700_0F23;
    const QUEST: u32 = 0x4000_0D6D;
    let mut h = hall(SMALL, false, false);
    // No draw of its own and no lock, as a quest's chest is.
    h.server.catalog.insert(yalain_testkit::test_template(
        SMALL,
        PACKAGE,
        Props::default(),
    ));
    h.server.catalog.insert(yalain_testkit::test_template(
        PIECE,
        0x3A1,
        Props::default(),
    ));
    h.server.loot.treasures = vec![yalain_content::DeathTreasure {
        from: yalain_content::Dropper::Template(SMALL),
        item: PIECE,
        chance: 1.0,
        requires: Some(yalain_content::QuestGate {
            quest: QUEST,
            status: yalain_world::quests::status::UNDERWAY | 1,
        }),
        placed: "authored for a test".into(),
        confidence: "authored".into(),
    }];
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let world = *h.server.players.keys().next().expect("in");
    send_use(&mut h, a, me, CHEST, 0, 4.0);
    assert_eq!(
        held_of(&h, PIECE),
        Vec::<u64>::new(),
        "nothing without the quest"
    );
    close(&mut h, a, 3.0);
    h.server
        .players
        .get_mut(&world)
        .expect("in")
        .play
        .quests
        .push(yalain_world::state::QuestState {
            quest: QUEST,
            status: yalain_world::quests::status::UNDERWAY,
            phase: 1,
            started: 0,
            updated: 0,
        });
    send_use(&mut h, a, me, CHEST, 0, 4.0);
    let first = held_of(&h, PIECE);
    assert_eq!(first.len(), 1, "at its phase");
    close(&mut h, a, 3.0);
    send_use(&mut h, a, me, CHEST, 0, 4.0);
    let again = held_of(&h, PIECE);
    assert_eq!(again.len(), 1, "again at the next opening");
    assert_ne!(again, first, "made anew");
    assert!(
        h.server.things.get(first[0]).is_none(),
        "the one left before is gone from the world"
    );
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(
            yalain_world::pack::function::TAKE_ALL,
            &[take_all_request(CHEST, me)],
        ),
    );
    run_for(&mut h, 3.0);
    let pack = |h: &Harness| -> Vec<u64> {
        h.server.players[&world]
            .play
            .items
            .iter()
            .filter(|i| i.template == PIECE)
            .map(|i| i.id)
            .collect()
    };
    assert_eq!(pack(&h), again, "taken into the pack");
    h.server.players.get_mut(&world).expect("in").play.quests[0].phase = 2;
    close(&mut h, a, 3.0);
    send_use(&mut h, a, me, CHEST, 0, 4.0);
    assert_eq!(
        held_of(&h, PIECE),
        Vec::<u64>::new(),
        "nothing once the quest has moved on"
    );
    assert_eq!(pack(&h), again, "the one taken is kept");
}
