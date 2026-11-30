//! Quests beyond a person's step: an item used on an object that takes the player somewhere and
//! makes its update on arrival, an arrival through a portal that moves quests on, one use running
//! several quests' steps, and what a completion pays; a hidden quest held but never told, the
//! effects a quest's definition names for an update put on first, a timed quest failing when its
//! time runs out.

use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use auberean_script::native_object::QuestInfo;
use auberean_script::wire::In;
use yalain_content::quests::CompletionPay;
use yalain_content::quests::{Need, Place, QuestDef, QuestTable, Step, Trigger, Update};
use yalain_content::{ContentObject, ContentPack, Description, Facts, Kind};
use yalain_testkit::play::server_call;
use yalain_testkit::{test_catalog, Harness, TEST_ITEM};
use yalain_world::calls::{self, Value};
use yalain_world::graph::{Builder, Slot};
use yalain_world::levels::{Level, LevelTable};
use yalain_world::quests::{completion_pay, completion_xp, status};
use yalain_world::state::QuestState;

const USE: u32 = 0x8216_0016;
const UPDATE_QUEST: u32 = 0x8213_0024;
const ENTER_PORTAL_SPACE: u32 = 0x8212_0020;
const DISCRETE_DESTROY: u32 = 0x820E_0058;
const HEAR_TELL: u32 = 0x8205_0017;

const HALL_QUEST: u32 = 0x4000_0088;
const NEXT_QUEST: u32 = 0x4000_0085;
const VAULT: u64 = 0x4002_9900_0000_0057;
const VAULT_TEMPLATE: u32 = 0x4700_1CE8;
const EXPLORER: u64 = 0x8130_0000_0000_0201;
const EXPLORER_TEMPLATE: u32 = 0x4700_31E6;

fn object(id: u64, template: u32, kind: Kind, origin: [f32; 3]) -> ContentObject {
    ContentObject {
        object: Some(id),
        template,
        description: Description {
            name_text: None,
            package: 0x103E,
            look: 0x1F00_0100,
            enter_fx: 0,
            scale: None,
            name: Some((0xAE3C_41DB, 0x2500_1B44)),
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin,
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: Facts::default(),
        walks: None,
        gate: None,
    }
}

fn quest(id: u32, xp: u64, challenge: i32) -> QuestDef {
    QuestDef {
        duration_by_calendar: false,
        ends_as_given: false,
        id,
        name: yalain_content::Words::Ref(0xA860_7CEC, 0x2500_17EE),
        description: (0x6C45_9364, 0x2500_17EE),
        icon: 0x4100_034B,
        play_fx: true,
        journals: (1..=8).map(|n| (n, 0x2500_17EE)).collect(),
        challenge,
        duration: 72000.0,
        timed_phase: 0,
        retry: 0.0,
        xp,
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
    }
}

pub(super) fn step(quest: u32, needs: u32, trigger: Trigger, update: Update) -> Step {
    Step {
        out_of_turn: false,
        skills: Vec::new(),
        key: String::new(),
        quest,
        needs,
        trigger,
        tell: None,
        update,
        xp: 0,
        gives: Vec::new(),
        counts: Vec::new(),
        effects: Vec::new(),
        text: None,
        recipes: Vec::new(),
        placed: "authored for a test".into(),
        requires: Vec::new(),
        takes: Vec::new(),
        races: Vec::new(),
        effects_last: false,
        told_refused: false,
        effects_quiet: false,
        effects_cast: yalain_content::quests::EffectsCast::default(),
        wants: None,
        fellows: false,
        levels: None,
        xp_share: 0.0,
        to: None,
        transforms: None,
        chance: None,
        to_fellows: false,
    }
}

/// A use of an item, on an object or on none.
fn use_on(item: u64, target: u64, player: u64) -> Arg {
    let mut b = Builder::new();
    b.object(
        0x245,
        &[
            Slot::Ref(None),
            Slot::Ref(None),
            Slot::Long(item),
            Slot::Ref(None),
            Slot::Int(0),
            Slot::Long(player),
            Slot::Int((-1.0f32).to_bits()),
            Slot::Long(target),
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

fn calls_of(h: &Harness, b: usize, from: usize) -> Vec<(u32, Vec<Value>)> {
    h.world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) => Some((
                c.function.0,
                c.args
                    .as_ref()
                    .and_then(|a| calls::values(&a.0).ok())
                    .unwrap_or_default(),
            )),
            _ => None,
        })
        .collect()
}

/// The quest update kinds a client received since `from`.
fn updates(h: &Harness, b: usize, from: usize) -> Vec<u32> {
    calls_of(h, b, from)
        .into_iter()
        .filter(|(f, _)| *f == UPDATE_QUEST)
        .filter_map(|(_, v)| match v.last() {
            Some(Value::Int(k)) => Some(*k),
            _ => None,
        })
        .collect()
}

/// Put a player's quest at a phase.
fn at_phase(h: &mut Harness, quest: u32, phase: u32) {
    for p in h.server.players.values_mut() {
        p.play.quests.push(QuestState {
            quest,
            status: status::UNDERWAY,
            phase,
            started: 0,
            updated: 0,
        });
    }
}

/// An item a player holds, given it by the world.
fn held_item(h: &mut Harness, template: u32) -> u64 {
    let world = *h.server.players.keys().next().expect("a player");
    yalain_world::inventory::give(&mut h.server, &mut h.net, world, template, 1);
    h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == template)
        .expect("held")
        .id
}

/// A held item used on an object, when a quest's step is triggered by that pair and takes the
/// player somewhere: the player plays the use; two and a half seconds later the object flashes and
/// the player enters portal space; out of it, the quest moves on, the item is gone and the player
/// is at the step's place, in that order.
/// Behaviour: server.quests.item-on-object-takes-the-player
#[test]
fn an_item_used_on_an_object_takes_the_player_and_moves_the_quest_on_arrival() {
    let mut h = Harness::new();
    h.server.catalog = test_catalog();
    h.server.content = ContentPack {
        objects: vec![object(
            VAULT,
            VAULT_TEMPLATE,
            Kind::Static,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    let to = Place {
        cell: 0x0299_014D,
        origin: [1.15, -7.59, 1.30],
        heading: 0,
    };
    h.server.quests = QuestTable {
        quests: vec![quest(HALL_QUEST, 0, -999)],
        steps: vec![Step {
            takes: vec![TEST_ITEM],
            races: Vec::new(),
            to: Some(to),
            ..step(
                HALL_QUEST,
                6,
                Trigger::UseOn(TEST_ITEM, VAULT_TEMPLATE),
                Update::Advance(7),
            )
        }],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, HALL_QUEST, 6);
    let glyph = held_item(&mut h, TEST_ITEM);
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(glyph, VAULT, me)]),
    );
    h.run(20);
    let first = h.world_messages(b, from);
    assert!(
        first
            .iter()
            .any(|m| matches!(m, ServerMessage::PlayBehavior(e)
            if e.sender.id == me && e.action.behavior == 0x4100_00FC)),
        "the player plays the use"
    );
    assert!(
        updates(&h, b, from).is_empty(),
        "nothing moves on before the trip"
    );
    h.run(100);
    let msgs = h.world_messages(b, from);
    let flash = msgs.iter().position(|m| {
        matches!(m, ServerMessage::DoFx(e)
        if e.sender.id == VAULT && e.action.fx == 0x4100_0044)
    });
    let enter = msgs.iter().position(|m| {
        matches!(m, ServerMessage::PlayerCall(c)
        if c.function.0 == ENTER_PORTAL_SPACE)
    });
    assert!(
        flash.is_some() && enter.is_some() && flash < enter,
        "the flash, then portal space"
    );
    assert_eq!(
        updates(&h, b, from),
        vec![0x2000_0007],
        "moved on to the seventh"
    );
    let gone = calls_of(&h, b, from)
        .iter()
        .any(|(f, v)| *f == DISCRETE_DESTROY && v.first() == Some(&Value::Long(glyph)));
    assert!(gone, "the item is taken");
    let p = h.server.players.values().next().expect("the player");
    assert_eq!(p.position.cell, 0x0299_014D, "at the step's place");
    assert!(p.play.items.iter().all(|i| i.id != glyph));
}

/// A template that stacks, a thousand to a stack.
const STACKING: u32 = 0x4700_2109;

/// The quality an item's quantity is told by.
const QUANTITY: u32 = 262;

/// A step that takes an item of a template that stacks takes one of the stack, as an item used is
/// spent: a use of a person leaves a stack of three at two, its new quantity told; the stack used
/// on an object is left one less again; the last of it is taken whole.
/// Behaviour: server.quests.a-step-takes-one-of-a-stack
#[test]
fn a_step_that_takes_an_item_that_stacks_takes_one_of_the_stack_and_the_last_whole() {
    let mut h = Harness::new();
    h.server.catalog = test_catalog();
    let mut props = yalain_content::Props::default();
    props.set("Item_MaxStackSize", yalain_content::Prop::Int(1000));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(STACKING, 0x200, props));
    h.server.content = ContentPack {
        objects: vec![
            object(EXPLORER, EXPLORER_TEMPLATE, Kind::Npc, [61.0, 241.0, -44.6]),
            object(VAULT, VAULT_TEMPLATE, Kind::Static, [61.0, 241.0, -44.6]),
        ],
        ..ContentPack::default()
    };
    let takes = |needs, trigger| Step {
        takes: vec![STACKING],
        ..step(HALL_QUEST, needs, trigger, Update::Advance(needs + 1))
    };
    h.server.quests = QuestTable {
        quests: vec![quest(HALL_QUEST, 0, -999)],
        steps: vec![
            takes(1, Trigger::Use(EXPLORER_TEMPLATE)),
            takes(2, Trigger::UseOn(STACKING, VAULT_TEMPLATE)),
            takes(3, Trigger::UseOn(STACKING, VAULT_TEMPLATE)),
        ],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, HALL_QUEST, 1);
    let world = conn_of(&h, me);
    let stack = yalain_world::inventory::give(&mut h.server, &mut h.net, world, STACKING, 3)
        .expect("given");
    let left = |h: &Harness| {
        h.server.players[&world]
            .play
            .items
            .iter()
            .find(|i| i.id == stack)
            .map(|i| i.quantity)
    };
    let told = |h: &Harness, from: usize, n: i32| {
        h.world_messages(b, from).iter().any(|m| {
            matches!(m, ServerMessage::UpdateIntVisual(q)
                if q.object.id == stack && q.quality == QUANTITY && q.value == n)
        })
    };
    let destroyed = |h: &Harness, from: usize| {
        calls_of(h, b, from)
            .iter()
            .any(|(f, v)| *f == DISCRETE_DESTROY && v.first() == Some(&Value::Long(stack)))
    };

    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        updates(&h, b, from),
        vec![0x2000_0002],
        "the use moved it on"
    );
    assert_eq!(left(&h), Some(2), "one of the three taken");
    assert!(told(&h, from, 2), "its new quantity told");
    assert!(!destroyed(&h, from), "the stack stays");

    let from = h.bots[b].inbox.len();
    let on_vault = server_call(USE, &[use_on(stack, VAULT, me)]);
    h.bots[b].send(true, queue::WEENIE, &on_vault);
    h.run(20);
    assert_eq!(
        updates(&h, b, from),
        vec![0x2000_0003],
        "the item used moved it on"
    );
    assert_eq!(left(&h), Some(1), "one more taken");
    assert!(told(&h, from, 1) && !destroyed(&h, from));

    let from = h.bots[b].inbox.len();
    h.bots[b].send(true, queue::WEENIE, &on_vault);
    h.run(20);
    assert_eq!(updates(&h, b, from), vec![0x2000_0004]);
    assert_eq!(left(&h), None, "the last taken whole");
    assert!(destroyed(&h, from), "and the client told it is gone");
}

/// A held item used on an object, when its step takes the fellowship along: the user's fellow goes
/// through portal space as the user does and comes out at the step's place; a player who is no
/// fellow stays.
/// Behaviour: server.quests.a-step-takes-the-fellowship-along
#[test]
fn an_item_used_on_an_object_whose_step_takes_the_fellowship_along_sends_the_fellow_too() {
    use yalain_world::fellowship::{Fellow, Fellowship, Vitals};
    let mut h = Harness::new();
    h.server.catalog = test_catalog();
    h.server.content = ContentPack {
        objects: vec![object(
            VAULT,
            VAULT_TEMPLATE,
            Kind::Static,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    let to = Place {
        cell: 0x0299_014D,
        origin: [1.15, -7.59, 1.30],
        heading: 0,
    };
    h.server.quests = QuestTable {
        quests: vec![quest(HALL_QUEST, 0, -999)],
        steps: vec![Step {
            takes: vec![TEST_ITEM],
            to: Some(to),
            to_fellows: true,
            ..step(
                HALL_QUEST,
                6,
                Trigger::UseOn(TEST_ITEM, VAULT_TEMPLATE),
                Update::Advance(7),
            )
        }],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    let (c, you) = h.player_in_world("two", "Bran");
    let (_, other) = h.player_in_world("three", "Cael");
    h.bots[c].send(
        true,
        queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    h.server.fellowships.list.push(Fellowship {
        name: "Hunters".into(),
        leader: me,
        flags: 0,
        room: 1,
        fellows: [me, you]
            .iter()
            .map(|&id| Fellow {
                id,
                joined: 0.0,
                sent: Vitals::default(),
                next_check: f64::INFINITY,
            })
            .collect(),
        last_claimant: 0,
    });
    at_phase(&mut h, HALL_QUEST, 6);
    let cell = |h: &Harness, who: u64| {
        h.server
            .players
            .values()
            .find(|p| p.character == who)
            .expect("in the world")
            .position
            .cell
    };
    let stays = cell(&h, other);
    let world = *h
        .server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in the world")
        .0;
    yalain_world::inventory::give(&mut h.server, &mut h.net, world, TEST_ITEM, 1);
    let glyph = h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == TEST_ITEM)
        .expect("held")
        .id;
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(glyph, VAULT, me)]),
    );
    h.run(20);
    assert_ne!(cell(&h, you), to.cell, "not before the user goes");
    h.run(100);
    assert_eq!(cell(&h, me), to.cell, "the user went");
    assert_eq!(cell(&h, you), to.cell, "the fellow went with it");
    assert_eq!(cell(&h, other), stays, "no fellow stays");
}

/// One use runs every step it triggers, each quest at most once: an explorer completes the quest
/// that led to it and gives the next, whose step requires the first done.
/// Behaviour: server.quests.one-event-several-steps
#[test]
fn one_use_completes_a_quest_and_gives_the_next_that_requires_it() {
    let mut h = Harness::new();
    h.server.content = ContentPack {
        objects: vec![object(
            EXPLORER,
            EXPLORER_TEMPLATE,
            Kind::Npc,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    h.server.quests = QuestTable {
        quests: vec![quest(NEXT_QUEST, 0, -999), quest(HALL_QUEST, 0, -999)],
        steps: vec![
            Step {
                requires: vec![(NEXT_QUEST, Need::Done)],
                ..step(
                    HALL_QUEST,
                    0,
                    Trigger::Use(EXPLORER_TEMPLATE),
                    Update::Bestow,
                )
            },
            step(
                NEXT_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
        ],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, NEXT_QUEST, 1);
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(EXPLORER, 0, me)]),
    );
    h.run(20);
    assert_eq!(
        updates(&h, b, from),
        vec![0x3000_0000, 0x1000_0000],
        "the first completed, then the next given"
    );
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(EXPLORER, 0, me)]),
    );
    h.run(20);
    assert!(updates(&h, b, from).is_empty(), "neither again");
}

/// One use of a person runs one step of the server's errands, a quest under way first: the use
/// that completes one gives none, and the next use gives the person's next errand.
/// Behaviour: server.quests.one-errand-step-a-use
#[test]
fn one_use_completes_an_errand_and_the_next_use_gives_the_next() {
    const DONE_FIRST: u32 = 0x8000_0101;
    const GIVEN_NEXT: u32 = 0x8000_0102;
    let mut h = Harness::new();
    h.server.content = ContentPack {
        objects: vec![object(
            EXPLORER,
            EXPLORER_TEMPLATE,
            Kind::Npc,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    h.server.quests = QuestTable {
        quests: vec![quest(DONE_FIRST, 0, -999), quest(GIVEN_NEXT, 0, -999)],
        steps: vec![
            // Listed first and asking nothing: still the second use's.
            step(
                GIVEN_NEXT,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Bestow,
            ),
            step(
                DONE_FIRST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
        ],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, DONE_FIRST, 1);
    let mut uses = Vec::new();
    for _ in 0..3 {
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(USE, &[use_on(EXPLORER, 0, me)]),
        );
        h.run(20);
        uses.push(updates(&h, b, from));
    }
    assert_eq!(
        uses,
        vec![vec![0x3000_0000], vec![0x1000_0000], Vec::new()],
        "completed at the first use, the next given at the second"
    );
}

/// A completion pays the quest's experience weighed by its challenge against the player's level
/// as a kill is (full from ten levels under; 15% less a level further; none weighed without a
/// challenge).
/// Behaviour: server.quests.completion-pays-by-challenge
#[test]
fn a_completion_pays_its_experience_weighed_by_challenge_against_level() {
    assert_eq!(completion_xp(100, 3, 13), 100);
    assert_eq!(completion_xp(100, 3, 14), 85);
    assert_eq!(completion_xp(100, 3, 16), 55);
    assert_eq!(completion_xp(1000, 3, 40), 10);
    assert_eq!(completion_xp(500, -999, 40), 500);
}

/// A completion below a player of level 50 falls as a kill does, sooner and faster: the 2017 vault
/// shards of challenge 44 paid level 50 60% and level 47 in full.
/// Behaviour: server.experience.from-level-50-the-fall-comes-sooner
#[test]
fn a_completion_below_a_level_50_player_is_weighed_as_a_kill_of_that_level_is() {
    assert_eq!(completion_xp(1_500_000, 44, 50), 900_000);
    assert_eq!(completion_xp(2_600_000, 44, 50), 1_560_000);
    assert_eq!(completion_xp(1_500_000, 44, 47), 1_500_000);
    assert_eq!(completion_xp(3_800_000, 46, 50), 3_800_000);
    assert_eq!(completion_xp(10_000_000, 40, 57), 100_000);
    assert_eq!(completion_xp(500, -999, 60), 500, "no challenge: whole");
}

/// The experience a completion's text names, one entry a text, and whether totals were sent.
fn quest_xp_told(h: &Harness, b: usize, from: usize) -> (Vec<u64>, bool) {
    use auberean_script::native_object::VariableValue;
    use yalain_world::calls::Node;
    use yalain_world::progress::{q, text, var};
    let mut said = Vec::new();
    let mut totals = false;
    for m in h.world_messages(b, from) {
        match m {
            ServerMessage::PlayerCall(c)
                if c.function.0 == yalain_world::session::function::SHOW_TEXT =>
            {
                let v = c
                    .args
                    .as_ref()
                    .and_then(|a| calls::values(&a.0).ok())
                    .unwrap_or_default();
                for x in &v {
                    if let Some(Node::TextInfo(t)) = x.root() {
                        if t.string_id == text::QUEST_XP.0 {
                            let xp = t.variables.iter().find_map(|v| match v.value {
                                VariableValue::Long(n) if v.id == var::XP => Some(n),
                                _ => None,
                            });
                            said.push(xp.unwrap_or(u64::MAX));
                        }
                    }
                }
            }
            ServerMessage::UpdateLongInt(x) if x.quality == q::TOTAL_XP => totals = true,
            _ => {}
        }
    }
    (said, totals)
}

/// A completion of a quest that pays tells what it earned even when the quest's challenge weighs
/// it down to nothing (an explorer's 80 at challenge 4 is nothing to a level-30 player: "0
/// experience points", and no totals); one that pays at level 10 tells its 80; a quest that pays
/// nothing tells nothing.
/// Behaviour: server.quests.completion-text-even-at-nothing
#[test]
fn a_completion_tells_its_experience_even_weighed_to_nothing_and_a_quest_that_pays_nothing_says_nothing(
) {
    const PAYS: u32 = 0x8000_0111;
    const NOTHING: u32 = 0x8000_0112;
    let mut h = Harness::new();
    h.server.content = ContentPack {
        objects: vec![object(
            EXPLORER,
            EXPLORER_TEMPLATE,
            Kind::Npc,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    h.server.quests = QuestTable {
        quests: vec![quest(PAYS, 80, 4), quest(NOTHING, 0, 4)],
        steps: vec![
            step(PAYS, 1, Trigger::Use(EXPLORER_TEMPLATE), Update::Complete),
            step(
                NOTHING,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
        ],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    let mut told = Vec::new();
    for level in [30, 10] {
        for p in h.server.players.values_mut() {
            yalain_world::quals::set_int(&mut p.qualities, yalain_world::progress::q::LEVEL, level);
            p.play.quests.clear();
        }
        at_phase(&mut h, PAYS, 1);
        at_phase(&mut h, NOTHING, 1);
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(USE, &[use_on(EXPLORER, 0, me)]),
        );
        h.run(20);
        told.push(quest_xp_told(&h, b, from));
    }
    assert_eq!(
        told,
        vec![(vec![0], false), (vec![80], true)],
        "level 30: the paying quest's 0 and no totals; level 10: its 80; the other never"
    );
    // A share of a level's experience is a pay too.
    let mut shared = quest(0x8000_0113, 0, 4);
    shared.pay.share = 0.02;
    assert!(yalain_world::quests::pays(&shared));
    assert!(!yalain_world::quests::pays(&quest(NOTHING, 0, 4)));
}

/// A level table where a level takes the amounts given to reach the next, from level 1.
fn level_costs(costs: &[(i32, u64)]) -> LevelTable {
    let top = costs.iter().map(|(l, _)| *l).max().unwrap_or(0) + 1;
    let mut xp = 0;
    let levels = (1..=top)
        .map(|level| {
            let this = Level {
                xp,
                ..Level::default()
            };
            xp += costs
                .iter()
                .find(|(l, _)| *l == level)
                .map_or(1, |(_, cost)| *cost);
            this
        })
        .collect();
    LevelTable { levels }
}

fn conn_of(h: &Harness, me: u64) -> yalain_net::ConnId {
    *h.server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in the world")
        .0
}

fn paying(challenge: i32, pay: CompletionPay) -> QuestDef {
    QuestDef {
        pay,
        ..quest(HALL_QUEST, 0, challenge)
    }
}

/// A completion adds its quest's points to its player's quest rating: whole, whatever the quest's
/// challenge against the player's level, and every time the quest is completed. Other updates add
/// nothing, and the rating is kept with the character.
/// Behaviour: server.quests.completion-adds-points
#[test]
fn a_completion_adds_its_points_to_the_rating_every_time_whatever_the_level() {
    const QUEST: u32 = 0x4000_0033;
    let mut h = Harness::new();
    let def = QuestDef {
        pay: CompletionPay {
            points: 400,
            ..CompletionPay::default()
        },
        ..quest(QUEST, 800, 8)
    };
    h.server.quests = QuestTable {
        quests: vec![def],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (_, me) = h.player_in_world("one", "Elara");
    let world = conn_of(&h, me);
    yalain_world::quals::set_int(
        &mut h.server.players.get_mut(&world).unwrap().qualities,
        302,
        60,
    );
    let rating = |h: &Harness| h.server.players[&world].play.quest_rating;
    let run = |h: &mut Harness, up: Update| {
        let clock = h.clock();
        yalain_world::quests::apply(&mut h.server, &mut h.net, world, QUEST, up, 0, clock);
    };
    assert_eq!(rating(&h), 0, "a new character's");
    run(&mut h, Update::Bestow);
    run(&mut h, Update::Advance(2));
    assert_eq!(rating(&h), 0, "only a completion adds");
    for times in 1..=3 {
        run(&mut h, Update::Complete);
        assert_eq!(rating(&h), 400 * times, "every time, whatever the level");
    }
    let play = h.server.players[&world].play.clone();
    let back = yalain_world::state::PlayState::from_bytes(&play.to_bytes()).expect("reads");
    assert_eq!(back.quest_rating, 1200, "kept");
    // Saved before there was a rating: none (the rating, and the words kept after it since, the
    // quests completed before and the steps waited on among them, none here, and when it last left
    // a kingdom).
    assert!(play.completed_before.is_empty() && play.step_waits.is_empty());
    let mut old = play.to_bytes();
    old.truncate(old.len() - 28);
    old[..4].copy_from_slice(&14u32.to_le_bytes());
    let older = yalain_world::state::PlayState::from_bytes(&old).expect("reads");
    assert_eq!(older.quest_rating, 0, "an older save");
}

/// A hidden quest's completion pays what it pays with no text and no update told; a quest shown
/// names itself in the text of its pay.
/// Behaviour: server.quests.hidden-pays-quietly
#[test]
fn a_hidden_quests_completion_pays_with_no_text() {
    const HIDDEN: u32 = 0x4000_0033;
    const SHOWN: u32 = 0x4000_0035;
    let mut h = Harness::new();
    h.server.quests = QuestTable {
        quests: vec![
            QuestDef {
                hidden: true,
                ..quest(HIDDEN, 800, -999)
            },
            quest(SHOWN, 800, -999),
        ],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    let world = conn_of(&h, me);
    let total = |h: &Harness| {
        yalain_world::quals::long(&h.server.players[&world].qualities, 300).unwrap_or(0)
    };
    let run = |h: &mut Harness, q: u32| {
        let from = h.bots[b].inbox.len();
        let before = total(h);
        let clock = h.clock();
        yalain_world::quests::apply(
            &mut h.server,
            &mut h.net,
            world,
            q,
            Update::Complete,
            0,
            clock,
        );
        h.run(3);
        (total(h) - before, h.texts(b, from), h.functions(b, from))
    };
    let (paid, texts, calls) = run(&mut h, HIDDEN);
    assert_eq!(paid, 800, "its pay");
    assert!(texts.is_empty(), "no text: {texts:x?}");
    assert!(
        !calls.contains(&yalain_world::quests::UPDATE_QUEST),
        "no update"
    );
    let (paid, texts, calls) = run(&mut h, SHOWN);
    assert_eq!(paid, 800);
    assert_eq!(texts.len(), 1, "a shown quest's pay is named");
    assert!(calls.contains(&yalain_world::quests::UPDATE_QUEST));
}

/// A quest named by words, standing in for a name the install's text can't write, is told by those
/// words: in its record as it is given, and in the text of what its completion pays.
/// Behaviour: server.quests.a-name-in-words-is-told-as-written
#[test]
fn a_quest_named_by_words_is_told_by_them() {
    use auberean_script::native_object::{TextInfo, VariableValue};
    const NAMED: u32 = 0x4000_0035;
    const WORDS: &str = "Marsh Terror Must Be Stopped";
    let literal = |t: &TextInfo| t.literal.as_ref().map(|l| String::from_utf16_lossy(l));
    let mut h = Harness::new();
    h.server.quests = QuestTable {
        quests: vec![QuestDef {
            name: yalain_content::Words::Literal(WORDS.into()),
            ..quest(NAMED, 800, -999)
        }],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    let world = conn_of(&h, me);
    let run = |h: &mut Harness, update: Update| {
        let from = h.bots[b].inbox.len();
        let clock = h.clock();
        yalain_world::quests::apply(&mut h.server, &mut h.net, world, NAMED, update, 0, clock);
        h.run(3);
        from
    };
    let from = run(&mut h, Update::Bestow);
    let given = records(&h, b, from);
    assert_eq!(given.len(), 1, "its record");
    assert_eq!(
        literal(&given[0].name).as_deref(),
        Some(WORDS),
        "{:?}",
        given[0].name
    );
    let from = run(&mut h, Update::Complete);
    let paid: Vec<TextInfo> = h
        .calls(b, from)
        .into_iter()
        .filter(|(f, _)| *f == yalain_world::session::function::SHOW_TEXT)
        .filter_map(|(_, v)| {
            v.iter().find_map(|x| match x.root() {
                Some(yalain_world::calls::Node::TextInfo(t)) => Some(t.clone()),
                _ => None,
            })
        })
        .collect();
    assert_eq!(paid.len(), 1, "its pay's text");
    let named = paid[0].variables.iter().find_map(|v| match &v.value {
        VariableValue::Nested(t) => literal(t),
        _ => None,
    });
    assert_eq!(named.as_deref(), Some(WORDS), "{:?}", paid[0]);
}

/// A quest may pay a share of what its player's level takes to reach the next, rounded down: the
/// amounts below are what January 2017's completions paid, with each kind of limit a setup names.
/// Behaviour: server.quests.completion-pays-a-share
#[test]
fn a_completion_pays_a_share_of_what_the_level_takes_within_its_limits() {
    let levels = level_costs(&[
        (42, 21_000_000),
        (46, 83_998_037),
        (47, 110_785_010),
        (49, 191_266_097),
        (52, 600_000_000),
        (55, 1_491_900_877),
        (57, 2_992_628_674),
    ]);
    let share = |share: f32| CompletionPay {
        share,
        flat: true,
        ..CompletionPay::default()
    };
    assert_eq!(
        completion_pay(&levels, &paying(49, share(0.04)), 49),
        7_650_643,
        "the share"
    );
    let at_level = |s: f32, level: i32| CompletionPay {
        most_at_level: Some((s, level)),
        ..share(s)
    };
    assert_eq!(
        completion_pay(&levels, &paying(46, at_level(0.045, 46)), 49),
        3_779_911,
        "over the level its limit names, what that level comes to"
    );
    assert_eq!(
        completion_pay(&levels, &paying(52, at_level(0.03, 52)), 49),
        5_737_982,
        "under that level, its own"
    );
    let chaos = CompletionPay {
        least: 40_000_000,
        most: 100_000_000,
        ..share(0.02)
    };
    assert_eq!(
        completion_pay(&levels, &paying(-999, chaos), 47),
        40_000_000,
        "at least its least"
    );
    assert_eq!(
        completion_pay(&levels, &paying(-999, chaos), 57),
        59_852_572,
        "over its least, its own"
    );
    let most = CompletionPay {
        least: 1_000_000,
        most: 5_000_000,
        ..share(0.35)
    };
    assert_eq!(
        completion_pay(&levels, &paying(-999, most), 42),
        5_000_000,
        "at most its most"
    );
}

/// A quest whose setup says its challenge is ignored pays its amount whole, and any other is
/// weighed: at level 13, a challenge 1 quest of 300 pays 300 or 210.
/// Behaviour: server.quests.completion-paid-whole
#[test]
fn a_completion_its_setup_says_ignores_its_challenge_is_paid_whole() {
    let levels = LevelTable::default();
    let weighed = quest(HALL_QUEST, 300, 1);
    assert_eq!(completion_pay(&levels, &weighed, 13), 210);
    let whole = QuestDef {
        pay: CompletionPay {
            flat: true,
            ..CompletionPay::default()
        },
        ..weighed
    };
    assert_eq!(completion_pay(&levels, &whole, 13), 300);
}

/// Completing a quest that pays a share adds that much to the player's experience.
/// Behaviour: server.quests.completion-pays-a-share
#[test]
fn completing_a_quest_that_pays_a_share_adds_it_to_the_players_experience() {
    let mut h = Harness::new();
    h.server.levels = level_costs(&[(1, 1_000)]);
    h.server.content = ContentPack {
        objects: vec![object(
            EXPLORER,
            EXPLORER_TEMPLATE,
            Kind::Npc,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    h.server.quests = QuestTable {
        quests: vec![paying(
            -999,
            CompletionPay {
                share: 0.5,
                flat: true,
                ..CompletionPay::default()
            },
        )],
        steps: vec![step(
            HALL_QUEST,
            1,
            Trigger::Use(EXPLORER_TEMPLATE),
            Update::Complete,
        )],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, HALL_QUEST, 1);
    let total = |h: &Harness| {
        h.server
            .players
            .values()
            .next()
            .and_then(|p| {
                yalain_world::quals::long(&p.qualities, yalain_world::progress::q::TOTAL_XP)
            })
            .unwrap_or(0)
    };
    let before = total(&h);
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(EXPLORER, 0, me)]),
    );
    h.run(20);
    assert_eq!(total(&h) - before, 500);
}

/// A step for some races runs only for a player of one of them: of two steps on the same use, one
/// for Tumeroks and one for humans, a human gets the humans' and a Tumerok the Tumeroks'.
/// Behaviour: server.quests.step-for-some-races
#[test]
fn a_step_for_some_races_runs_only_for_a_player_of_one_of_them() {
    let mut h = Harness::new();
    h.server.catalog = test_catalog();
    let trigger = Trigger::Use(VAULT_TEMPLATE);
    h.server.quests = QuestTable {
        quests: vec![quest(HALL_QUEST, 0, -999)],
        steps: vec![
            Step {
                races: vec![4],
                xp: 4,
                ..step(HALL_QUEST, 0, trigger, Update::Bestow)
            },
            Step {
                races: vec![1],
                xp: 1,
                ..step(HALL_QUEST, 0, trigger, Update::Bestow)
            },
        ],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let (_b, _me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("a player");
    let chosen =
        |h: &Harness| yalain_world::quests::step_for(&h.server, world, trigger, 0).map(|s| s.xp);
    for (race, want) in [(1, Some(1)), (4, Some(4)), (2, None)] {
        if let Some(p) = h.server.players.get_mut(&world) {
            p.race = race;
        }
        assert_eq!(chosen(&h), want, "race {race}");
    }
}

/// The explorer standing beside the start, and the test world's quest table.
fn explorer_world(quests: Vec<QuestDef>, steps: Vec<Step>) -> Harness {
    let mut h = Harness::new();
    h.server.content = ContentPack {
        objects: vec![object(
            EXPLORER,
            EXPLORER_TEMPLATE,
            Kind::Npc,
            [61.0, 241.0, -44.6],
        )],
        ..ContentPack::default()
    };
    h.server.quests = QuestTable {
        quests,
        steps,
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    h
}

/// Use the explorer and let the world run a second.
fn use_explorer(h: &mut Harness, b: usize, me: u64) -> usize {
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(EXPLORER, 0, me)]),
    );
    h.run(20);
    from
}

/// A player's status and phase of a quest, if it holds it.
fn held(h: &Harness, quest: u32) -> Option<(u32, u32)> {
    h.server
        .players
        .values()
        .next()
        .and_then(|p| p.play.quests.iter().find(|q| q.quest == quest))
        .map(|q| (q.status, q.phase))
}

/// The tells and quest updates a client was sent since `from`, in the order the server sent
/// them: a tell as `None`, an update as its answer (0, or why a giving was refused) and kind.
fn tells_and_updates(h: &Harness, b: usize, from: usize) -> Vec<Option<(u32, u32)>> {
    h.sent_messages(b, from)
        .iter()
        .filter_map(|m| {
            let ServerMessage::PlayerCall(c) = m else {
                return None;
            };
            match c.function.0 {
                HEAR_TELL => Some(None),
                UPDATE_QUEST => {
                    let v = calls::values(&c.args.as_ref()?.0).ok()?;
                    match (v.first(), v.last()) {
                        (Some(Value::Int(answer)), Some(Value::Int(kind))) => {
                            Some(Some((*answer, *kind)))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        })
        .collect()
}

/// A person's step told when refused: a player who already holds its quest hears its line and is
/// then told the giving was refused as under way; a player who doesn't hears the line and is
/// given the quest.
/// Behaviour: server.quests.a-step-told-when-refused
#[test]
fn a_step_told_when_refused_says_its_line_and_tells_the_refusal_to_one_holding_its_quest() {
    let giving = Step {
        tell: Some(yalain_content::Words::Ref(0xA303_0C8E, 0x2500_2A34)),
        told_refused: true,
        ..step(
            NEXT_QUEST,
            0,
            Trigger::Use(EXPLORER_TEMPLATE),
            Update::Bestow,
        )
    };
    // Held already: the line, then the refusal.
    let mut h = explorer_world(vec![quest(NEXT_QUEST, 0, -999)], vec![giving.clone()]);
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, NEXT_QUEST, 1);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        tells_and_updates(&h, b, from),
        vec![
            None,
            Some((yalain_world::quests::refused::UNDER_WAY, 0x1000_0000))
        ],
        "the line, then the giving refused as under way"
    );
    assert_eq!(
        held(&h, NEXT_QUEST),
        Some((status::UNDERWAY, 1)),
        "as it was"
    );
    // Not held: the line, then the giving.
    let mut h = explorer_world(vec![quest(NEXT_QUEST, 0, -999)], vec![giving]);
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        tells_and_updates(&h, b, from),
        vec![None, Some((0, 0x1000_0000))],
        "the line, then the giving"
    );
}

/// A step told when refused that pauses tells its refusal once its pause is over, as its giving
/// would come: a completion sets it off, and the refusal comes the pause after it.
/// Behaviour: server.quests.a-step-told-when-refused
#[test]
fn a_step_told_when_refused_that_pauses_tells_the_refusal_after_its_pause() {
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999), quest(NEXT_QUEST, 0, -999)],
        vec![
            step(
                HALL_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
            Step {
                key: "s1".into(),
                told_refused: true,
                ..step(NEXT_QUEST, 0, Trigger::Done(HALL_QUEST), Update::Bestow)
            },
        ],
    );
    h.server
        .content
        .step_pauses
        .insert((NEXT_QUEST, "s1".into()), 1500);
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, HALL_QUEST, 1);
    at_phase(&mut h, NEXT_QUEST, 1);
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_on(EXPLORER, 0, me)]),
    );
    h.run(10);
    assert_eq!(
        tells_and_updates(&h, b, from),
        vec![Some((0, 0x3000_0000))],
        "the completion alone at first"
    );
    h.run(30);
    assert_eq!(
        tells_and_updates(&h, b, from),
        vec![
            Some((0, 0x3000_0000)),
            Some((yalain_world::quests::refused::UNDER_WAY, 0x1000_0000))
        ],
        "then the refusal, after the pause"
    );
}

/// A hidden quest is held and moved on as any other, but no update of it is ever told: given, it
/// is under way at its first phase; completed, it is done; the client hears of neither.
/// Behaviour: server.quests.hidden-never-told
#[test]
fn a_hidden_quest_is_held_and_moved_on_but_never_told() {
    let hidden = QuestDef {
        hidden: true,
        ..quest(HALL_QUEST, 0, -999)
    };
    let mut h = explorer_world(
        vec![hidden],
        vec![
            step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Bestow,
            ),
            step(
                HALL_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
        ],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    assert!(updates(&h, b, from).is_empty(), "its giving is not told");
    assert_eq!(held(&h, HALL_QUEST), Some((status::UNDERWAY, 1)));
    let from = use_explorer(&mut h, b, me);
    assert!(updates(&h, b, from).is_empty(), "nor its completion");
    assert_eq!(held(&h, HALL_QUEST), Some((status::COMPLETED, 0)));
}

/// An update puts on the player the effects the quest's definition names for that kind of update
/// before the update is told: a completion whose effect gives another quest tells that quest given,
/// then the completion.
/// Behaviour: server.quests.update-effects-come-first
#[test]
fn an_update_puts_on_its_definitions_effects_before_it_is_told() {
    use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
    const GIVES_HALL: u32 = 0x6F00_4484;
    let rewarding = QuestDef {
        effects: vec![(0x3000_0000, GIVES_HALL, 1.0)],
        ..quest(NEXT_QUEST, 0, -999)
    };
    let mut h = explorer_world(
        vec![rewarding, quest(HALL_QUEST, 0, -999)],
        vec![step(
            NEXT_QUEST,
            1,
            Trigger::Use(EXPLORER_TEMPLATE),
            Update::Complete,
        )],
    );
    h.server.effect_table.effects.insert(
        GIVES_HALL,
        EffectDef {
            state: GIVES_HALL,
            kind: EffectKind::Quest {
                quest: HALL_QUEST,
                update: 0x1000_0000,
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
    let (b, me) = h.player_in_world("one", "Elara");
    at_phase(&mut h, NEXT_QUEST, 1);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        updates(&h, b, from),
        vec![0x1000_0000, 0x3000_0000],
        "the effect's quest given, then the completion told"
    );
    assert_eq!(held(&h, HALL_QUEST), Some((status::UNDERWAY, 1)));
}

/// A craft experience reward a quest's completion puts on pays at the spellcraft its record names:
/// 3877 points at 10 of a reward of 2500 at 1 and 10000 at 50, added to what the player's pool
/// holds and its total, and told; at 1 it pays 2500.
/// Behaviour: server.effects.craft-experience-at-its-spellcraft
#[test]
fn a_craft_experience_reward_pays_at_the_spellcraft_its_quests_record_names() {
    use yalain_world::craft::pool;
    use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
    const REWARD: u32 = 0x6F00_0DCE;
    for (spellcraft, pays) in [(10.0_f32, 3877_u64), (1.0, 2500)] {
        let rewarding = QuestDef {
            effects: vec![(0x3000_0000, REWARD, spellcraft)],
            ..quest(NEXT_QUEST, 0, -999)
        };
        let mut h = explorer_world(
            vec![rewarding],
            vec![step(
                NEXT_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            )],
        );
        h.server.effect_table.effects.insert(
            REWARD,
            EffectDef {
                state: REWARD,
                kind: EffectKind::CraftExperience(Scale(vec![(1.0, 2500.0), (50.0, 10000.0)])),
                duration: Scale::default(),
                priority: Scale::default(),
                fx: 0,
                external_flags: 6,
                internal_flags: 0,
                ends_at_logout: false,
                ends_at_teleport: false,
                enum_value: 0,
                eq_class: 0,
                name: None,
            },
        );
        let (b, me) = h.player_in_world("one", "Elara");
        let world = *h
            .server
            .players
            .iter()
            .find(|(_, p)| p.character == me)
            .expect("in the world")
            .0;
        let before = |h: &Harness, k| {
            yalain_world::quals::long(&h.server.players[&world].qualities, k).unwrap_or(0)
        };
        let (left, total) = (before(&h, pool::AVAILABLE), before(&h, pool::TOTAL));
        at_phase(&mut h, NEXT_QUEST, 1);
        use_explorer(&mut h, b, me);
        assert_eq!(held(&h, NEXT_QUEST).map(|q| q.0), Some(status::COMPLETED));
        assert_eq!(
            (before(&h, pool::AVAILABLE), before(&h, pool::TOTAL)),
            (left + pays, total + pays),
            "at {spellcraft}"
        );
    }
}

/// A quest with a duration fails when its time runs out: nothing just before, then one update
/// of the fail kind, the quest failed and its whole wait to be taken again in the record.
/// Behaviour: server.quests.fails-when-its-time-runs-out
#[test]
fn a_timed_quest_fails_when_its_time_runs_out() {
    let timed = QuestDef {
        duration: 60.0,
        timed_phase: 0,
        retry: 3600.0,
        ..quest(HALL_QUEST, 0, -999)
    };
    let mut h = explorer_world(
        vec![timed],
        vec![step(
            HALL_QUEST,
            0,
            Trigger::Use(EXPLORER_TEMPLATE),
            Update::Bestow,
        )],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let asked = h.now.0;
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x1000_0000]);
    let from = h.bots[b].inbox.len();
    h.run_to(yalain_net::LocalTime(asked + 58.0));
    assert!(updates(&h, b, from).is_empty(), "not yet");
    assert_eq!(held(&h, HALL_QUEST), Some((status::UNDERWAY, 1)));
    h.run_to(yalain_net::LocalTime(asked + 64.0));
    assert_eq!(updates(&h, b, from), vec![0x4000_0000], "failed");
    assert_eq!(held(&h, HALL_QUEST), Some((status::FAILED, 0)));
    let record = calls_of(&h, b, from)
        .into_iter()
        .filter(|(f, _)| *f == UPDATE_QUEST)
        .find_map(|(_, v)| match v.get(1)?.root()? {
            yalain_world::calls::Node::Native { bytes, .. } => {
                QuestInfo::unpack(&mut In::new(bytes)).ok()
            }
            _ => None,
        })
        .expect("the failed quest's record");
    assert_eq!((record.status, record.phase), (status::FAILED, 0));
    assert!(
        (f64::from_bits(record.seconds_until_retry) - 3600.0).abs() < 1e-6,
        "its whole wait to be taken again"
    );
}

/// The records of a quest a client was told since `from`.
fn records(h: &Harness, b: usize, from: usize) -> Vec<QuestInfo> {
    calls_of(h, b, from)
        .into_iter()
        .filter(|(f, _)| *f == UPDATE_QUEST)
        .filter_map(|(_, v)| match v.get(1)?.root()? {
            yalain_world::calls::Node::Native { bytes, .. } => {
                QuestInfo::unpack(&mut In::new(bytes)).ok()
            }
            _ => None,
        })
        .collect()
}

/// A quest of a minute's time in one phase, moved on by each use of the explorer.
fn timed_in(phase: u32) -> Harness {
    let timed = QuestDef {
        duration: 60.0,
        timed_phase: phase,
        retry: 3600.0,
        ..quest(HALL_QUEST, 0, -999)
    };
    let explorer = Trigger::Use(EXPLORER_TEMPLATE);
    explorer_world(
        vec![timed],
        vec![
            step(HALL_QUEST, 0, explorer, Update::Bestow),
            step(HALL_QUEST, 1, explorer, Update::Advance(2)),
            step(HALL_QUEST, 2, explorer, Update::Advance(3)),
        ],
    )
}

/// A record's time left, if it says it has one.
fn time_left(q: &QuestInfo) -> Option<f64> {
    (q.expires != 0).then(|| f64::from_bits(q.seconds_remaining))
}

/// A quest whose duration runs in its first phase shows its time there. Once its next phase comes it
/// shows none, and its time running out then does not fail it.
/// Behaviour: server.quests.timed-in-one-phase
#[test]
fn a_quest_timed_in_its_first_phase_only_cannot_fail_after_it() {
    let mut h = timed_in(1);
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    let left = time_left(&records(&h, b, from)[0]).expect("timed");
    assert!((left - 60.0).abs() < 2.0, "{left} s left");
    let from = use_explorer(&mut h, b, me);
    let second = records(&h, b, from);
    assert_eq!(second[0].phase, 2);
    assert_eq!(time_left(&second[0]), None, "no time at its next phase");
    let t = h.now.0 + 70.0;
    h.run_to(yalain_net::LocalTime(t));
    assert_eq!(
        held(&h, HALL_QUEST),
        Some((status::UNDERWAY, 2)),
        "not lost"
    );
}

/// A quest timed in a later phase shows no time before it, and cannot fail then. As that phase comes
/// the whole of its time starts, with when the quest was given unchanged, and its running out fails
/// the quest.
/// Behaviour: server.quests.timed-in-one-phase
#[test]
fn a_quest_timed_in_a_later_phase_counts_from_when_that_phase_comes() {
    let mut h = timed_in(2);
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    let first = records(&h, b, from);
    assert_eq!(time_left(&first[0]), None, "no time yet");
    let t = h.now.0 + 70.0;
    h.run_to(yalain_net::LocalTime(t));
    assert_eq!(
        held(&h, HALL_QUEST),
        Some((status::UNDERWAY, 1)),
        "not lost"
    );
    let from = use_explorer(&mut h, b, me);
    let second = records(&h, b, from);
    assert_eq!(second[0].phase, 2);
    let left = time_left(&second[0]).expect("timed now");
    assert!((left - 60.0).abs() < 2.0, "the whole of it: {left} s");
    assert_eq!(
        second[0].bestowed, first[0].bestowed,
        "when it was given is unchanged"
    );
    let t = h.now.0 + 66.0;
    h.run_to(yalain_net::LocalTime(t));
    assert_eq!(held(&h, HALL_QUEST), Some((status::FAILED, 0)));
}

/// A move of a subquest in the phase a quest is timed in does not start its time again.
/// Behaviour: server.quests.timed-in-one-phase
#[test]
fn a_subquests_move_leaves_a_timed_phases_time_running() {
    const SUB: u32 = 0x4000_0F01;
    const OTHER_SUB: u32 = 0x4000_0F02;
    const ELSEWHERE: u32 = 0x4700_0F01;
    let timed = QuestDef {
        duration: 60.0,
        timed_phase: 2,
        retry: 3600.0,
        subquests: vec![yalain_content::quests::Subquests {
            phase: 2,
            quests: vec![SUB, OTHER_SUB],
            any: false,
        }],
        ..quest(HALL_QUEST, 0, -999)
    };
    let hidden = |id| QuestDef {
        duration: 0.0,
        hidden: true,
        ..quest(id, 0, -999)
    };
    let explorer = Trigger::Use(EXPLORER_TEMPLATE);
    let mut h = explorer_world(
        vec![timed, hidden(SUB), hidden(OTHER_SUB)],
        vec![
            step(HALL_QUEST, 0, explorer, Update::Bestow),
            step(HALL_QUEST, 1, explorer, Update::Advance(2)),
            step(SUB, 1, Trigger::Use(ELSEWHERE), Update::Complete),
        ],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    use_explorer(&mut h, b, me);
    let from = use_explorer(&mut h, b, me);
    let began = time_left(&records(&h, b, from)[0]).expect("timed");
    let t = h.now.0 + 30.0;
    h.run_to(yalain_net::LocalTime(t));
    let from = h.bots[b].inbox.len();
    let world = *h.server.players.keys().next().expect("the player");
    let clock = h.clock();
    yalain_world::quests::triggered(
        &mut h.server,
        &mut h.net,
        world,
        Trigger::Use(ELSEWHERE),
        None,
        clock,
    );
    h.run(20);
    let moved = records(&h, b, from);
    assert_eq!(moved[0].phase, 2, "its phase kept");
    let left = time_left(&moved[0]).expect("still timed");
    assert!(
        (began - left - 31.0).abs() < 2.0,
        "{began} s to begin with, {left} s now"
    );
}

/// A quest moved on past the phase its duration runs in is not failed by that phase's timer.
/// Behaviour: server.quests.timed-in-one-phase
#[test]
fn a_quest_moved_on_past_its_timed_phase_keeps_going() {
    let mut h = timed_in(2);
    let (b, me) = h.player_in_world("one", "Elara");
    use_explorer(&mut h, b, me);
    use_explorer(&mut h, b, me);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(time_left(&records(&h, b, from)[0]), None);
    let t = h.now.0 + 70.0;
    h.run_to(yalain_net::LocalTime(t));
    assert_eq!(
        held(&h, HALL_QUEST),
        Some((status::UNDERWAY, 3)),
        "not lost"
    );
}

/// A use of a person or an object whose step leads somewhere tells its update and takes the player
/// in the same instant: first the update, then portal space, then the place. A step that does not
/// lead on, and a use its step does not run for, take no one.
/// Behaviour: server.quests.a-use-that-leads-on
#[test]
fn a_persons_step_that_leads_somewhere_tells_its_update_then_takes_the_player() {
    const THERE: u32 = 0x6CB9_0029;
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999)],
        vec![
            Step {
                to: Some(Place {
                    cell: THERE,
                    origin: [100.0, 20.0, 50.0],
                    heading: 0,
                }),
                ..step(
                    HALL_QUEST,
                    0,
                    Trigger::Use(EXPLORER_TEMPLATE),
                    Update::Bestow,
                )
            },
            step(
                HALL_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            ),
        ],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x1000_0000], "told at once");
    let until = h.now.0 + 1.0;
    while h.now.0 < until {
        h.step();
    }
    let calls: Vec<u32> = calls_of(&h, b, from).into_iter().map(|(f, _)| f).collect();
    let told = calls.iter().position(|f| *f == UPDATE_QUEST);
    let went = calls.iter().position(|f| *f == ENTER_PORTAL_SPACE);
    assert!(
        told.is_some() && went.is_some() && told < went,
        "the update, then portal space, within a second: {calls:08X?}"
    );
    let until = h.now.0 + 12.0;
    while h.now.0 < until {
        h.step();
    }
    let p = h.server.players.values().next().expect("a player");
    assert_eq!(p.position.cell, THERE, "at the place");
    assert!(p.trip.is_none(), "the trip is over");
    p_walk_back(&mut h);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x3000_0000], "its last step");
    let until = h.now.0 + 12.0;
    while h.now.0 < until {
        h.step();
    }
    assert!(
        !calls_of(&h, b, from)
            .iter()
            .any(|(f, _)| *f == ENTER_PORTAL_SPACE),
        "a step that does not lead on takes no one"
    );
}

/// Back to where the explorer stands.
fn p_walk_back(h: &mut Harness) {
    let at = h.server.content.objects[0].clone();
    for p in h.server.players.values_mut() {
        p.position.cell = at.cell;
        p.position.origin = at.origin;
    }
}

/// A step may require another quest free to be given: never had, or its wait over; the quest
/// done with its wait running, or under way, holds the step back.
/// Behaviour: server.quests.a-step-requires-a-quest-free
#[test]
fn a_step_that_requires_a_quest_free_waits_for_that_quests_wait() {
    let timer = QuestDef {
        retry: 3600.0,
        ..quest(NEXT_QUEST, 0, -999)
    };
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999), timer],
        vec![Step {
            requires: vec![(NEXT_QUEST, Need::Free)],
            ..step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Bestow,
            )
        }],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let now = h.unix;
    let set = |h: &mut Harness, st: u32, updated: i64| {
        for p in h.server.players.values_mut() {
            p.play.quests.clear();
            p.play.quests.push(QuestState {
                quest: NEXT_QUEST,
                status: st,
                phase: u32::from(st == status::UNDERWAY),
                started: 0,
                updated,
            });
        }
    };
    set(&mut h, status::COMPLETED, now - 60);
    let from = use_explorer(&mut h, b, me);
    assert!(updates(&h, b, from).is_empty(), "its wait is running");
    set(&mut h, status::UNDERWAY, now - 60);
    let from = use_explorer(&mut h, b, me);
    assert!(updates(&h, b, from).is_empty(), "it is under way");
    set(&mut h, status::COMPLETED, now - 7200);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x1000_0000], "its wait is over");
}

/// A step may wait on a hidden timer having run out: the timer given with the quest, the step
/// holds back while its time runs and runs once it has run out, the timer told at no point.
/// Behaviour: server.quests.a-step-waits-for-a-timer-to-run-out
#[test]
fn a_step_that_requires_a_quest_failed_waits_for_a_hidden_timer_to_run_out() {
    let timer = QuestDef {
        duration: 60.0,
        hidden: true,
        ..quest(NEXT_QUEST, 0, -999)
    };
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999), timer],
        vec![
            step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Bestow,
            ),
            step(NEXT_QUEST, 0, Trigger::Given(HALL_QUEST), Update::Bestow),
            Step {
                requires: vec![(NEXT_QUEST, Need::Failed)],
                ..step(
                    HALL_QUEST,
                    1,
                    Trigger::Use(EXPLORER_TEMPLATE),
                    Update::Complete,
                )
            },
        ],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let asked = h.now.0;
    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        updates(&h, b, from),
        vec![0x1000_0000],
        "the quest alone told"
    );
    assert_eq!(held(&h, NEXT_QUEST), Some((status::UNDERWAY, 1)));
    let from = use_explorer(&mut h, b, me);
    assert!(updates(&h, b, from).is_empty(), "its time is running");
    let from = h.bots[b].inbox.len();
    h.run_to(yalain_net::LocalTime(asked + 64.0));
    assert_eq!(held(&h, NEXT_QUEST), Some((status::FAILED, 0)));
    assert!(updates(&h, b, from).is_empty(), "its running out untold");
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x3000_0000], "run out: done");
    assert_eq!(held(&h, HALL_QUEST), Some((status::COMPLETED, 0)));
}

/// A step requiring a quest failed runs only with it failed: not with it never had, under way or
/// done, nor with a failure of a giving before the step's own quest was given.
/// Behaviour: server.quests.a-step-requires-a-quest-failed
#[test]
fn a_step_that_requires_a_quest_failed_needs_a_failure_since_its_own_quest_was_given() {
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999), quest(NEXT_QUEST, 0, -999)],
        vec![Step {
            requires: vec![(NEXT_QUEST, Need::Failed)],
            ..step(
                HALL_QUEST,
                1,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            )
        }],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let now = h.unix;
    let set = |h: &mut Harness, other: Option<(u32, i64)>| {
        for p in h.server.players.values_mut() {
            p.play.quests.clear();
            p.play.quests.push(QuestState {
                quest: HALL_QUEST,
                status: status::UNDERWAY,
                phase: 1,
                started: now - 100,
                updated: now - 100,
            });
            if let Some((st, started)) = other {
                p.play.quests.push(QuestState {
                    quest: NEXT_QUEST,
                    status: st,
                    phase: u32::from(st == status::UNDERWAY),
                    started,
                    updated: now - 10,
                });
            }
        }
    };
    for (other, why) in [
        (None, "never had"),
        (Some((status::UNDERWAY, now - 50)), "under way"),
        (Some((status::COMPLETED, now - 50)), "done"),
        (Some((status::CANCELLED, now - 50)), "cancelled"),
        (
            Some((status::FAILED, now - 200)),
            "failed in an earlier run",
        ),
    ] {
        set(&mut h, other);
        let from = use_explorer(&mut h, b, me);
        assert!(updates(&h, b, from).is_empty(), "{why}");
    }
    set(&mut h, Some((status::FAILED, now - 100)));
    let from = use_explorer(&mut h, b, me);
    assert_eq!(
        updates(&h, b, from),
        vec![0x3000_0000],
        "failed in this run"
    );
}

/// A step may fail its quest: a quest under way fails, told as a failure, and with no wait of its
/// own is given again by the next use.
/// Behaviour: server.quests.a-step-may-fail-its-quest
#[test]
fn a_step_may_fail_its_quest_and_it_may_then_be_given_again() {
    let mut h = explorer_world(
        vec![quest(HALL_QUEST, 0, -999)],
        vec![
            step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Bestow,
            ),
            step(HALL_QUEST, 1, Trigger::Use(EXPLORER_TEMPLATE), Update::Fail),
        ],
    );
    let (b, me) = h.player_in_world("one", "Elara");
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x1000_0000]);
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x4000_0000], "failed and told");
    assert_eq!(held(&h, HALL_QUEST), Some((status::FAILED, 0)));
    let from = use_explorer(&mut h, b, me);
    assert_eq!(updates(&h, b, from), vec![0x1000_0000], "given again");
    assert_eq!(held(&h, HALL_QUEST), Some((status::UNDERWAY, 1)));
}

/// A player of this level, in a world holding these steps.
fn stepping(steps: Vec<Step>, level: i32) -> Harness {
    let mut h = Harness::new();
    h.server.levels = level_costs(&[(1, 1_000), (30, 100_000)]);
    let mut q = quest(HALL_QUEST, 0, -999);
    q.retry = 0.0;
    let mut other = quest(HALL_QUEST + 1, 0, -999);
    other.retry = 0.0;
    h.server.quests = QuestTable {
        quests: vec![q, other],
        steps,
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let _ = h.player_in_world("one", "Elara");
    h.run(5);
    for p in h.server.players.values_mut() {
        yalain_world::quals::set_int(&mut p.qualities, yalain_world::progress::q::LEVEL, level);
    }
    h
}

fn use_person(h: &mut Harness) {
    let world = *h.server.players.keys().next().expect("in the world");
    let clock = h.clock();
    yalain_world::quests::triggered(
        &mut h.server,
        &mut h.net,
        world,
        Trigger::Use(EXPLORER_TEMPLATE),
        None,
        clock,
    );
}

fn phases(h: &Harness) -> Vec<(u32, u32)> {
    let p = h.server.players.values().next().expect("in the world");
    p.play.quests.iter().map(|q| (q.quest, q.phase)).collect()
}

/// A person's quests by level: a player of a level is given the one for that level.
/// Behaviour: server.quests.step-levels
#[test]
fn a_step_for_some_levels_runs_for_those_alone() {
    let band = |q: u32, levels: (i32, i32)| Step {
        levels: Some(levels),
        ..step(q, 0, Trigger::Use(EXPLORER_TEMPLATE), Update::Bestow)
    };
    let given = |level: i32| {
        let mut h = stepping(
            vec![band(HALL_QUEST, (20, 24)), band(HALL_QUEST + 1, (25, 29))],
            level,
        );
        use_person(&mut h);
        phases(&h)
    };
    assert_eq!(given(19), vec![], "under the least");
    assert_eq!(given(20), vec![(HALL_QUEST, 1)]);
    assert_eq!(given(24), vec![(HALL_QUEST, 1)]);
    assert_eq!(given(25), vec![(HALL_QUEST + 1, 1)]);
    assert_eq!(given(30), vec![], "over the most");
}

/// A step that moves no quest gives what it gives and leaves the quest as it was.
/// Behaviour: server.quests.step-levels
#[test]
fn a_step_that_moves_no_quest_gives_its_item() {
    let mut h = stepping(
        vec![Step {
            gives: vec![TEST_ITEM],
            ..step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Nothing,
            )
        }],
        25,
    );
    h.server.catalog = test_catalog();
    let world = *h.server.players.keys().next().expect("in the world");
    assert!(!yalain_world::inventory::holds(&h.server, world, TEST_ITEM));
    use_person(&mut h);
    assert!(yalain_world::inventory::holds(&h.server, world, TEST_ITEM));
    assert_eq!(phases(&h), vec![], "no quest moved");
}

/// A person's gift kept to one in a wait by a quest done at once: it gives one at a use, none again
/// until the quest's wait is over, however little of it the player keeps.
/// Behaviour: server.quests.practice-gems
#[test]
fn a_gift_a_quest_done_at_once_keeps_comes_once_in_its_wait() {
    let mut h = stepping(
        vec![Step {
            gives: vec![TEST_ITEM],
            ..step(
                HALL_QUEST,
                0,
                Trigger::Use(EXPLORER_TEMPLATE),
                Update::Complete,
            )
        }],
        25,
    );
    h.server.catalog = test_catalog();
    h.server.quests.quests[0].retry = 604_800.0;
    let items = |h: &Harness| {
        let p = h.server.players.values().next().expect("in the world");
        p.play.items.len()
    };
    let before = items(&h);
    use_person(&mut h);
    assert_eq!(items(&h), before + 1, "the first");
    let p = h.server.players.values().next().expect("in the world");
    assert_eq!(p.play.quests[0].status, status::COMPLETED);
    use_person(&mut h);
    assert_eq!(items(&h), before + 1, "none in the wait");
    let long_ago = h.server.players.values_mut().next().expect("in the world");
    long_ago.play.quests[0].updated -= 604_801;
    long_ago.play.quests[0].started -= 604_801;
    use_person(&mut h);
    assert_eq!(items(&h), before + 2, "another after it");
}

/// A step that fails its quest pays a share of what the player's level takes.
/// Behaviour: server.quests.step-share
#[test]
fn a_failing_step_pays_its_share_of_the_level() {
    let mut h = stepping(
        vec![Step {
            xp_share: 0.14,
            ..step(HALL_QUEST, 4, Trigger::Use(EXPLORER_TEMPLATE), Update::Fail)
        }],
        30,
    );
    at_phase(&mut h, HALL_QUEST, 4);
    let total = |h: &Harness| {
        let p = h.server.players.values().next().expect("in the world");
        yalain_world::quals::long(&p.qualities, yalain_world::progress::q::TOTAL_XP).unwrap_or(0)
    };
    let before = total(&h);
    use_person(&mut h);
    assert_eq!(total(&h) - before, 14_000);
    let p = h.server.players.values().next().expect("in the world");
    assert_eq!(p.play.quests[0].status, status::FAILED);
}
