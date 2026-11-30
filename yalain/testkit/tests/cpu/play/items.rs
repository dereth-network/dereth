//! Items used from the pack for the effects their templates name: a potion drunk (its behavior
//! played, then its effects, the potion spent and the answer at once), a charm used at once off
//! its stack, an egg's mount that lasts until taken off, is never spent and costs focus, and
//! nothing else done while a potion is drunk; the uses refused (moving, a mount with full hands
//! or on a mount, far from the item's place, without its quest, a hidden one's as mysterious,
//! below its level), before any quest step its use moves; a reward quest done with the quest it
//! rewards; an item only looked at; a gem that sends its user to a named place, spent as it comes
//! out; a stone whose use only gives a quest, kept when the quest can't be given; a ward that
//! only changes what creatures make of its bearer, on for its time where a world's row reads it.
//! Fixture: the test world with made-up potion, charm, egg, rod, token, trophy, gem and stone
//! templates and their effects as the data defines them.

use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use yalain_content::props::{LOOK_ENTITY, PILE_APPEARANCE};
use yalain_content::quests::{QuestDef, QuestTable};
use yalain_content::{Prop, Props};
use yalain_testkit::play::server_call;
use yalain_testkit::Harness;
use yalain_world::calls::{self, Node, Value};
use yalain_world::effect_defs::{EffectDef, Kind, Recall, Scale};
use yalain_world::effects::{record_flag, speed};
use yalain_world::item_use::{self, flags, refusal, UsageEffect};
use yalain_world::quests::status;
use yalain_world::state::QuestState;

const POTION: u32 = 0x4700_11B1;
/// The entity the potion is drawn as and its appearance as it lies, as the install names them.
const POTION_ENTITY: u32 = 0x4700_11B0;
const POTION_APPEARANCE: u32 = 0x2000_011F;
const CHARM: u32 = 0x4700_190C;
const EGG: u32 = 0x4700_14CC;
const OVER_TIME: u32 = 0x6F00_2659;
const TENACITY: u32 = 0x6F00_2665;
const LUCK: u32 = 0x6F00_1F1F;
const MOUNT: u32 = 0x6F00_1C4C;
const FOCUS_COST: u32 = 0x6F00_1C4D;
const ROD: u32 = 0x4700_14EF;
const TOKEN: u32 = 0x4700_1C8B;
const TROPHY: u32 = 0x4700_0607;
const TOKEN_QUEST: u32 = 0x4000_02D4;
const FOCUS: u32 = 266;
const LEVEL: u32 = 302;
/// The rod's place, its radius and its table of messages.
const ROD_CELL: u32 = 0x6969_000C;
const ROD_TABLE: u32 = 0x2500_20AB;
const USE: u32 = 0x8216_0016;
const USE_DONE: u32 = 0x8216_0021;
const ITEM_NAME: (u32, u32) = (0xA860_7CEC, 0x2500_1E8E);
/// A gem whose use sends its user to a named place, its recall effect and the effect's table.
const GEM: u32 = 0x4700_1507;
const GEM_RECALL: u32 = 0x6F00_1C70;
const GEM_TABLE: u32 = 0x2500_2BE1;
const GEM_PLACE: &str = "a_holding";
const GEM_TO: yalain_content::Place = yalain_content::Place {
    cell: 0x03E9_0202,
    origin: [-71.59, 50.72, 27.06],
    rotation: [1.0, 0.0, 0.0, 0.0],
};
/// A stone whose use only gives a quest, whose giving puts on the luck.
const STONE: u32 = 0x4700_1C68;
const STONE_QUEST: u32 = 0x4000_02DD;
const STONE_GIVES: u32 = 0x6F00_3BD6;

fn def(state: u32, kind: Kind, seconds: Option<f32>) -> EffectDef {
    EffectDef {
        state,
        kind,
        duration: Scale(seconds.map(|s| vec![(0.0, s)]).unwrap_or_default()),
        priority: Scale::default(),
        fx: 0,
        external_flags: 0,
        internal_flags: 0,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value: 0,
        eq_class: 0,
        name: None,
    }
}

fn template(h: &mut Harness, id: u32, props: Props) {
    let mut t = yalain_testkit::test_template(id, 0x3A1, props);
    t.description.name = Some(ITEM_NAME);
    h.server.catalog.insert(t);
}

/// The test world with a potion (a health over time and a greater health, destroyed on use), a
/// charm (luck, used at once, stacking, destroyed on use) and an egg (a mount of no duration).
fn world() -> Harness {
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let mut potion = Props::default();
    potion
        .set("Item_UsageAction", Prop::Word(item_use::POTION_ACTION))
        .set("Item_IsDestroyOnUse", Prop::Bool(true))
        .set(LOOK_ENTITY, Prop::Word(POTION_ENTITY))
        .set(PILE_APPEARANCE, Prop::Word(POTION_APPEARANCE));
    template(&mut h, POTION, potion);
    let mut charm = Props::default();
    charm
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Item_IsDestroyOnUse", Prop::Bool(true))
        .set("Item_IsStackable", Prop::Bool(true))
        .set("Item_MaxStackSize", Prop::Int(1000));
    template(&mut h, CHARM, charm);
    let mut egg = Props::default();
    egg.set("Item_UsageAction", Prop::Word(item_use::MOUNT_ACTION))
        .set("Item_CanUseWhileMoving", Prop::Bool(false))
        .set("Usage_MinLevel", Prop::Int(51));
    template(&mut h, EGG, egg);
    // A rod used only within 5 m of its place, telling how far it is; not while moving; letting
    // its user go for its effects.
    let mut rod = Props::default();
    rod.set("Item_UsageAction", Prop::Word(0x1F))
        .set("Item_CanUseWhileMoving", Prop::Bool(false))
        .set("Usage_ShouldUnlockUserForUsageEffects", Prop::Bool(true))
        .set(
            "Usage_RequiredLocation",
            Prop::Place(ROD_CELL, [32.5, 63.1, 95.2]),
        )
        .set("Usage_RequiredLocationRadius", Prop::Float(5.0))
        .set("Usage_RequiredLocationFeedbackType", Prop::Word(2))
        .set("Usage_ErrorMessagesTableID", Prop::Word(ROD_TABLE));
    template(&mut h, ROD, rod);
    // A token used only while its quest is under way.
    let mut token = Props::default();
    token
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Usage_RequiredQuest", Prop::Word(TOKEN_QUEST))
        .set("Usage_RequiredQuestStatus", Prop::Word(status::UNDERWAY));
    template(&mut h, TOKEN, token);
    let mut trophy = Props::default();
    trophy.set("Item_UsageAction", Prop::Word(item_use::EXAMINE_ACTION));
    template(&mut h, TROPHY, trophy);
    h.server.quests = QuestTable {
        quests: vec![QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: TOKEN_QUEST,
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
        }],
        steps: Vec::new(),
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    // A gem played as a Tessera is, destroyed on use, letting its user go for its effects; a stone
    // the same, whose use gives its quest.
    for id in [GEM, STONE] {
        let mut p = Props::default();
        p.set("Item_UsageAction", Prop::Word(0x1F))
            .set("Item_IsDestroyOnUse", Prop::Bool(true))
            .set("Usage_UserAnimation", Prop::Word(0x4100_00FC))
            .set("Usage_ShouldUnlockUserForUsageEffects", Prop::Bool(true));
        template(&mut h, id, p);
    }
    let effect = |state, spellcraft| UsageEffect { state, spellcraft };
    h.server
        .item_uses
        .insert(GEM, vec![effect(GEM_RECALL, 1.0)]);
    h.server
        .item_uses
        .insert(STONE, vec![effect(STONE_GIVES, 1.0)]);
    for d in [
        EffectDef {
            name: Some((0xA860_7CEC, GEM_TABLE)),
            ..def(
                GEM_RECALL,
                Kind::Recall(Recall::Named {
                    names: vec![GEM_PLACE.into()],
                    told: false,
                }),
                None,
            )
        },
        def(
            STONE_GIVES,
            Kind::Quest {
                quest: STONE_QUEST,
                update: yalain_world::quests::update::BESTOW,
            },
            None,
        ),
    ] {
        h.server.effect_table.effects.insert(d.state, d);
    }
    h.server.item_uses.insert(
        POTION,
        vec![effect(OVER_TIME, 50.0), effect(TENACITY, 100.0)],
    );
    h.server.item_uses.insert(CHARM, vec![effect(LUCK, 1.0)]);
    h.server
        .item_uses
        .insert(EGG, vec![effect(MOUNT, 1.0), effect(FOCUS_COST, 1.0)]);
    h.server.item_uses.insert(ROD, vec![effect(LUCK, 1.0)]);
    h.server.item_uses.insert(TOKEN, vec![effect(LUCK, 1.0)]);
    for d in [
        def(
            OVER_TIME,
            Kind::VitalOverTime {
                flags: 0x1,
                per_second: Scale(vec![(0.0, 2.0)]),
            },
            Some(120.0),
        ),
        def(
            TENACITY,
            Kind::Numeric {
                flags: 0x4,
                stats: vec![0x4_0103],
                magnitude: Scale(vec![(0.0, 50.0)]),
            },
            Some(300.0),
        ),
        def(
            LUCK,
            Kind::Numeric {
                flags: 0x4,
                stats: vec![0x4_0125],
                magnitude: Scale(vec![(0.0, 20.0)]),
            },
            Some(900.0),
        ),
        def(
            MOUNT,
            Kind::Numeric {
                flags: 0x9,
                stats: vec![speed::VELOCITY],
                magnitude: Scale(vec![(0.0, 1.9)]),
            },
            None,
        ),
        def(
            FOCUS_COST,
            Kind::InstantVital {
                flags: 0xC,
                change: Scale(vec![(0.0, -5.0)]),
            },
            None,
        ),
    ] {
        h.server.effect_table.effects.insert(d.state, d);
    }
    h
}

/// Set a player's level.
fn at_level(h: &mut Harness, world: yalain_net::ConnId, level: i32) {
    let p = h.server.players.get_mut(&world).expect("in the world");
    yalain_world::quals::set_int(&mut p.qualities, LEVEL, level);
}

/// The focus values a client was sent since `from`.
fn focus_sent(h: &Harness, b: usize, from: usize) -> Vec<i32> {
    h.world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::UpdateInt(q) if q.quality == FOCUS => Some(q.value),
            _ => None,
        })
        .collect()
}

/// Put a player somewhere, standing still.
fn stand_at(h: &mut Harness, world: yalain_net::ConnId, cell: u32, origin: [f32; 3]) {
    let p = h.server.players.get_mut(&world).expect("in the world");
    p.position.cell = cell;
    p.position.origin = origin;
}

/// A player of the test world in it, its scene drawn; the client, the player, its connection.
fn in_world(h: &mut Harness) -> (usize, u64, yalain_net::ConnId) {
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let world = *h
        .server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in the world")
        .0;
    // Outdoors: the test world starts its players in a hall, and a mount is refused indoors.
    let p = h.server.players.get_mut(&world).expect("in the world");
    p.position.cell = p.position.cell & 0xFFFF_0000 | 0x0001;
    (b, me, world)
}

/// Give a player so many of a template; the item's id.
fn give(h: &mut Harness, world: yalain_net::ConnId, template: u32, n: u32) -> u64 {
    yalain_world::inventory::give_stacked(&mut h.server, &mut h.net, world, template, n);
    h.run(3);
    held(h, world, template).expect("given").0
}

/// The item of a template a player holds: its id and quantity.
fn held(h: &Harness, world: yalain_net::ConnId, template: u32) -> Option<(u64, u32)> {
    h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == template)
        .map(|i| (i.id, i.quantity.max(1)))
}

/// A use of an item, as the client asks for it.
fn use_of(item: u64, me: u64) -> Arg {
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
            Slot::Long(0),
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

/// Ask to use an item and run the world `seconds` on; the inbox mark before.
fn send_use(h: &mut Harness, b: usize, me: u64, item: u64, seconds: f64) -> usize {
    let from = h.bots[b].inbox.len();
    h.bots[b].send(true, queue::WEENIE, &server_call(USE, &[use_of(item, me)]));
    run_for(h, seconds);
    from
}

fn run_for(h: &mut Harness, seconds: f64) {
    let t = h.now.0 + seconds;
    while h.now.0 < t {
        h.step();
    }
}

/// An answer to a use: its status, control flags and message's string id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) status: u32,
    pub(crate) flags: u32,
    pub(crate) text: u32,
}

/// The use answers a client was sent since `from`.
pub(crate) fn answers(h: &Harness, b: usize, from: usize) -> Vec<Answer> {
    h.world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE => {
                let v = c.args.as_ref().and_then(|a| calls::values(&a.0).ok())?;
                let Some(Value::Graph(g)) = v.first() else {
                    return None;
                };
                let slots = g.iter().find_map(|(_, n)| match n {
                    Node::Script { slots, .. } => Some(slots.clone()),
                    _ => None,
                })?;
                let text = g.iter().find_map(|(_, n)| match n {
                    Node::TextInfo(t) => Some(t.string_id),
                    _ => None,
                });
                Some(Answer {
                    status: slots[11].1,
                    flags: slots[17].1,
                    text: text.unwrap_or(0),
                })
            }
            _ => None,
        })
        .collect()
}

/// The records a player holds from an item.
fn records_from(
    h: &Harness,
    world: yalain_net::ConnId,
    item: u64,
) -> Vec<yalain_world::state::EffectState> {
    h.server.players[&world]
        .play
        .effects
        .iter()
        .filter(|e| e.item == item)
        .copied()
        .collect()
}

/// A potion used from the pack: the drink played with a copy of the potion in hand for all to see
/// (the entity it is drawn as, in its appearance as it lies), nothing
/// more until it has played out (4.24 s), then at once its two effects on the drinker at their
/// spellcraft, the potion gone, and "You drink {the} %1.".
/// Behaviour: server.items.a-potion-is-drunk-then-takes-effect
#[test]
fn a_potion_is_drunk_and_at_the_drinks_end_takes_effect_and_is_spent() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, POTION, 1);
    let from = send_use(&mut h, b, me, potion, 3.5);
    let drink = h.world_messages(b, from).iter().find_map(|m| match m {
        ServerMessage::PlayBehavior(p) if p.action.behavior == item_use::DRINK => {
            Some(p.action.clone())
        }
        _ => None,
    });
    let drink = drink.expect("the drink is played");
    assert_eq!(drink.target, potion, "toward the potion");
    assert_eq!(drink.bits, item_use::BEHAVIOR_BITS);
    assert_eq!(
        (drink.clone_visual, drink.clone_appearance),
        (POTION_ENTITY, POTION_APPEARANCE),
        "the potion in hand"
    );
    assert!(
        answers(&h, b, from).is_empty(),
        "nothing before the drink's end"
    );
    assert!(records_from(&h, world, potion).is_empty());
    assert!(held(&h, world, POTION).is_some());
    run_for(&mut h, 1.0);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED | flags::SPENT,
            text: item_use::text::DRINK.0,
        }]
    );
    let recs = records_from(&h, world, potion);
    let states: Vec<(u32, f32)> = recs.iter().map(|e| (e.state, e.spellcraft)).collect();
    assert_eq!(states, vec![(OVER_TIME, 50.0), (TENACITY, 100.0)]);
    assert!(recs.iter().all(|e| e.caster == me && e.flags == 66));
    assert!(held(&h, world, POTION).is_none(), "the potion is gone");
}

/// An item's effect that only changes what creatures make of its bearer, which the server makes
/// nothing else of, goes on for its time where a world's row reads it (a safe passage's, a
/// concealing effect's), and is not made where none does.
/// Behaviour: server.creatures.a-used-items-ward-goes-on-where-a-row-reads-it
#[test]
fn an_items_ward_goes_on_for_its_time_where_a_creature_row_reads_it() {
    use yalain_content::creature_rows::{CreatureRows, Guards, Pass, Regard, SafePassage};
    const WARD: u32 = 0x6F00_1DEA;
    const WISP: u32 = 0x4700_2DE7;
    let used = |rows: fn(&mut CreatureRows)| {
        let mut h = world();
        h.server.item_uses.insert(
            CHARM,
            vec![UsageEffect {
                state: WARD,
                spellcraft: 1.0,
            }],
        );
        h.server
            .effect_table
            .effects
            .insert(WARD, def(WARD, Kind::Other, Some(1800.0)));
        rows(&mut h.server.creature_rows);
        let (b, me, world) = in_world(&mut h);
        let charm = give(&mut h, world, CHARM, 2);
        send_use(&mut h, b, me, charm, 0.2);
        records_from(&h, world, charm)
            .iter()
            .map(|e| (e.state, e.timeout))
            .collect::<Vec<_>>()
    };
    assert!(used(|_| {}).is_empty(), "no row reads it: not made");
    assert_eq!(
        used(|r| r.safe_passage.push(SafePassage {
            guards: Guards::Template(WISP),
            pass: Pass::Effect(WARD),
        })),
        vec![(WARD, 1800.0)],
        "a safe passage's: on for its half hour"
    );
    assert_eq!(
        used(|r| {
            r.concealing.insert((WARD, Some(0x49)), Regard::Spares);
        }),
        vec![(WARD, 1800.0)],
        "a concealing effect's"
    );
}

/// A charm with no use behavior acts in the request's instant: its luck put on, one off its stack,
/// the answer keeping the request's message with the flags of a use at once that spent it.
/// Behaviour: server.items.an-item-without-a-use-behavior-acts-at-once
#[test]
fn a_charm_without_a_use_behavior_acts_at_once_and_goes_one_off_its_stack() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let charm = give(&mut h, world, CHARM, 2);
    let from = send_use(&mut h, b, me, charm, 0.2);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::AT_ONCE | flags::SPENT,
            text: 0,
        }]
    );
    assert!(h
        .world_messages(b, from)
        .iter()
        .all(|m| !matches!(m, ServerMessage::PlayBehavior(p) if p.action.target == charm)));
    assert_eq!(records_from(&h, world, charm).len(), 1);
    assert_eq!(
        held(&h, world, CHARM),
        Some((charm, 1)),
        "one off the stack"
    );
}

/// An item whose use grants a reset of skills gives its user one more reset held, told so; nothing
/// is kept as a record.
/// Behaviour: server.skills.an-effect-grants-a-reset
#[test]
fn an_item_whose_effect_grants_a_reset_gives_its_user_one() {
    use yalain_world::effect_defs::Reset;
    use yalain_world::skills::reset;
    const GRANTER: u32 = 0x4700_7E50;
    const GRANT: u32 = 0x6F00_7E51;
    let mut h = world();
    let mut granter = Props::default();
    granter.set("Item_UsageAction", Prop::Word(0x1F));
    template(&mut h, GRANTER, granter);
    let d = def(GRANT, Kind::Reset(Reset::Skills), None);
    h.server.effect_table.effects.insert(d.state, d);
    h.server.item_uses.insert(
        GRANTER,
        vec![UsageEffect {
            state: GRANT,
            spellcraft: 1.0,
        }],
    );
    let (b, me, world) = in_world(&mut h);
    let item = give(&mut h, world, GRANTER, 1);
    let from = send_use(&mut h, b, me, item, 0.5);
    assert_eq!(
        h.texts(b, from),
        [(reset::SHOWN_AS, reset::SKILLS_GRANTED.0)]
    );
    assert_eq!(
        yalain_world::quals::int(&h.server.players[&world].qualities, reset::SKILLS_HELD),
        Some(1)
    );
    assert!(records_from(&h, world, item).is_empty());
}

/// An egg (an item not destroyed on use) is kept; its mount, an effect of no duration, is a record
/// that never runs out and goes at logout, and its speed is sent.
/// Behaviour: server.items.an-effect-without-a-duration-lasts-until-taken-off
#[test]
fn an_eggs_mount_lasts_until_taken_off_its_speed_sent_and_the_egg_kept() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 60);
    let egg = give(&mut h, world, EGG, 1);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::MOUNT,
            text: 0,
        }]
    );
    let recs = records_from(&h, world, egg);
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].timeout, f32::MAX);
    assert_eq!(
        recs[0].flags,
        record_flag::INFINITE | record_flag::LOGOUT | record_flag::TRANSIENT
    );
    let sped = h
        .world_messages(b, from)
        .iter()
        .any(|m| matches!(m, ServerMessage::VelocityScale(v) if (v.action.0 - 1.9).abs() < 1e-4));
    assert!(sped, "the mount's speed is sent");
    assert!(held(&h, world, EGG).is_some(), "the egg is kept");
    run_for(&mut h, 30.0);
    assert_eq!(records_from(&h, world, egg).len(), 1, "it does not run out");
}

/// While a potion is drunk another use is refused (1029, the answer alone, nothing done); the
/// potion still takes effect at the drink's end.
/// Behaviour: server.items.nothing-else-while-drinking
#[test]
fn another_use_while_a_potion_is_drunk_is_refused_and_does_nothing() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, POTION, 1);
    let charm = give(&mut h, world, CHARM, 2);
    send_use(&mut h, b, me, potion, 1.0);
    let from = send_use(&mut h, b, me, charm, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![1029]
    );
    assert!(records_from(&h, world, charm).is_empty());
    assert_eq!(held(&h, world, CHARM), Some((charm, 2)));
    run_for(&mut h, 4.0);
    assert_eq!(
        records_from(&h, world, potion).len(),
        2,
        "the drink still ends"
    );
}

/// An egg's use takes five from its user's focus as its mount goes on, and five again at the next
/// use; the focus is sent each time.
/// Behaviour: server.items.an-eggs-mount-costs-focus
#[test]
fn an_eggs_use_takes_five_from_the_focus() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 60);
    let egg = give(&mut h, world, EGG, 1);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(focus_sent(&h, b, from), vec![95]);
    h.server
        .players
        .get_mut(&world)
        .expect("in the world")
        .play
        .effects
        .clear();
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(focus_sent(&h, b, from), vec![90]);
}

/// An item that may not be used moving is refused while its user moves (10055), its answer the
/// flags its use would have, nothing done; standing still, the same use goes through.
/// Behaviour: server.items.not-while-moving
#[test]
fn an_egg_used_moving_is_refused_and_does_nothing() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 60);
    let egg = give(&mut h, world, EGG, 1);
    h.server
        .players
        .get_mut(&world)
        .expect("in the world")
        .heading_motion = yalain_world::world::motion(127, 255, 127);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: refusal::MOVING,
            flags: flags::MOUNT,
            text: 0,
        }]
    );
    assert!(records_from(&h, world, egg).is_empty());
    assert!(focus_sent(&h, b, from).is_empty());
    h.server
        .players
        .get_mut(&world)
        .expect("in the world")
        .heading_motion = yalain_world::world::IDLE_MOTION;
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
}

/// A mount's item is refused while anything is in its user's hands (10045), and while a mount is
/// already on (10047); nothing is done either time.
/// Behaviour: server.items.a-mount-needs-empty-hands-and-no-mount
#[test]
fn a_mount_is_refused_with_full_hands_and_on_a_mount() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 60);
    let egg = give(&mut h, world, EGG, 1);
    let charm = give(&mut h, world, CHARM, 1);
    let set_hands = |h: &mut Harness, at: u32| {
        let p = h.server.players.get_mut(&world).expect("in the world");
        p.play
            .items
            .iter_mut()
            .find(|i| i.id == charm)
            .expect("held")
            .location = at;
    };
    set_hands(&mut h, 0x40);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| (a.status, a.flags))
            .collect::<Vec<_>>(),
        vec![(refusal::HANDS_NOT_EMPTY, flags::MOUNT)]
    );
    assert!(records_from(&h, world, egg).is_empty());
    set_hands(&mut h, 0);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![refusal::MOUNTED]
    );
    assert_eq!(records_from(&h, world, egg).len(), 1, "no second mount");
    assert!(focus_sent(&h, b, from).is_empty());
}

/// An item used farther from its place than its radius is refused (10054) with the flags its use
/// would have but for being carried out, and the item says the player is outside its bands; within
/// the radius it is carried out.
/// Behaviour: server.items.used-only-near-its-place
#[test]
fn an_item_used_far_from_its_place_is_refused_and_says_so() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let rod = give(&mut h, world, ROD, 1);
    let base = flags::AT_ONCE | flags::NOT_WHILE_MOVING | flags::UNLOCKS;
    stand_at(&mut h, world, ROD_CELL, [32.5, 69.1, 95.2]);
    let from = send_use(&mut h, b, me, rod, 0.2);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: refusal::NOT_THERE,
            flags: base & !flags::CARRIED_OUT,
            text: 0,
        }]
    );
    assert_eq!(
        h.texts(b, from),
        vec![(1, yalain_world::usable::maps::text::OUTSIDE)]
    );
    assert!(records_from(&h, world, rod).is_empty());
    stand_at(&mut h, world, ROD_CELL, [33.5, 61.1, 95.2]);
    let from = send_use(&mut h, b, me, rod, 0.2);
    assert_eq!(
        answers(&h, b, from)[0],
        Answer {
            status: 0,
            flags: base,
            text: 0,
        }
    );
    assert_eq!(records_from(&h, world, rod).len(), 1);
}

/// An item whose use moves a quest is held to its own requirements first: away from its place it
/// is refused (10054) as any item is, told how far, and the quest is not moved; at its place the
/// use moves the quest.
/// Behaviour: server.items.place-before-its-quest-step
#[test]
fn a_rod_whose_use_moves_a_quest_is_refused_away_from_its_place_and_moves_it_there() {
    use yalain_content::quests::{Step, Trigger, Update};
    let mut h = world();
    h.server.quests.steps.push(Step {
        out_of_turn: false,
        skills: Vec::new(),
        key: String::new(),
        quest: TOKEN_QUEST,
        needs: 0,
        trigger: Trigger::Use(ROD),
        tell: None,
        update: Update::Bestow,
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
    });
    let (b, me, world) = in_world(&mut h);
    let rod = give(&mut h, world, ROD, 1);
    let quests = |h: &Harness| -> Vec<u32> {
        h.server.players[&world]
            .play
            .quests
            .iter()
            .map(|q| q.quest)
            .collect()
    };
    stand_at(&mut h, world, ROD_CELL, [32.5, 69.1, 95.2]);
    let from = send_use(&mut h, b, me, rod, 0.2);
    let base = flags::AT_ONCE | flags::NOT_WHILE_MOVING | flags::UNLOCKS;
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: refusal::NOT_THERE,
            flags: base & !flags::CARRIED_OUT,
            text: 0,
        }]
    );
    assert_eq!(
        h.texts(b, from),
        vec![(1, yalain_world::usable::maps::text::OUTSIDE)]
    );
    assert!(quests(&h).is_empty(), "the quest not moved");
    stand_at(&mut h, world, ROD_CELL, [33.5, 61.1, 95.2]);
    let from = send_use(&mut h, b, me, rod, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
    assert_eq!(quests(&h), [TOKEN_QUEST], "moved at its place");
}

/// An item that needs its quest under way is refused when the player never had it (10019) and
/// when it is done (10020), and goes through while it is under way.
/// Behaviour: server.items.needs-its-quest
#[test]
fn an_item_that_needs_a_quest_under_way_is_refused_without_it() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let token = give(&mut h, world, TOKEN, 1);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, refusal::LACKING_QUEST);
    let set = |h: &mut Harness, st: u32| {
        h.server
            .players
            .get_mut(&world)
            .expect("in the world")
            .play
            .quests = vec![QuestState {
            quest: TOKEN_QUEST,
            status: st,
            phase: 1,
            started: 0,
            updated: 0,
        }];
    };
    set(&mut h, status::COMPLETED);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, refusal::WRONG_QUEST_STATUS);
    assert!(records_from(&h, world, token).is_empty());
    set(&mut h, status::UNDERWAY);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
    assert_eq!(records_from(&h, world, token).len(), 1);
}

/// An item that needs its quest able to be given goes through as a quest's giving would: for one
/// who never had it, and one whose failure's wait is over; refused (10020) while that wait runs,
/// and for one who has done a quest done once, whatever the time since.
/// Behaviour: server.items.needs-its-quest-able-to-be-given
#[test]
fn an_item_that_needs_its_quest_able_to_be_given_waits_as_a_giving_does() {
    let mut h = world();
    h.server.quests.quests[0].retry = 60.0;
    let mut token = Props::default();
    token
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Usage_RequiredQuest", Prop::Word(TOKEN_QUEST))
        .set(
            "Usage_RequiredQuestStatus",
            Prop::Word(item_use::CAN_BE_BESTOWED),
        );
    template(&mut h, TOKEN, token);
    let (b, me, world) = in_world(&mut h);
    let token = give(&mut h, world, TOKEN, 1);
    let set = |h: &mut Harness, st: u32, ago: i64| {
        let updated = h.clock().unix - ago;
        h.server
            .players
            .get_mut(&world)
            .expect("in the world")
            .play
            .quests = vec![QuestState {
            quest: TOKEN_QUEST,
            status: st,
            phase: 0,
            started: 0,
            updated,
        }];
    };
    let used = |h: &mut Harness| {
        let from = send_use(h, b, me, token, 0.2);
        answers(h, b, from)[0].status
    };
    assert_eq!(used(&mut h), 0, "never had");
    set(&mut h, status::FAILED, 10);
    assert_eq!(
        used(&mut h),
        refusal::WRONG_QUEST_STATUS,
        "failed, its wait not over"
    );
    set(&mut h, status::FAILED, 61);
    assert_eq!(used(&mut h), 0, "failed, its wait over");
    h.server.quests.quests[0].once = true;
    set(&mut h, status::COMPLETED, 100_000);
    assert_eq!(
        used(&mut h),
        refusal::WRONG_QUEST_STATUS,
        "done, and done once"
    );
}

/// A hidden quest with no phases, given by an item's second use effect (a quest's effect of the giving
/// kind), the item needing it able to be given: a charge of mana, say.
/// `ends_as_given`: whether the quest runs out as it is given. The harness, a player in the world
/// (its client, itself, its connection) and its stack of three charges.
fn charge_world(ends_as_given: bool) -> (Harness, (usize, u64, yalain_net::ConnId), u64) {
    const CONTROL: u32 = 0x4000_026A;
    const CHARGE: u32 = 0x4700_150B;
    const GIVES: u32 = 0x6F00_3E46;
    let mut h = world();
    let control = QuestDef {
        id: CONTROL,
        journals: Vec::new(),
        hidden: true,
        retry: 60.0,
        ends_as_given,
        ..h.server.quests.quests[0].clone()
    };
    h.server.quests.quests.push(control);
    let mut charge = Props::default();
    charge
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Item_IsDestroyOnUse", Prop::Bool(true))
        .set("Item_IsStackable", Prop::Bool(true))
        .set("Item_MaxStackSize", Prop::Int(10))
        .set("Usage_RequiredQuest", Prop::Word(CONTROL))
        .set(
            "Usage_RequiredQuestStatus",
            Prop::Word(item_use::CAN_BE_BESTOWED),
        );
    template(&mut h, CHARGE, charge);
    h.server.item_uses.insert(
        CHARGE,
        vec![
            UsageEffect {
                state: LUCK,
                spellcraft: 1.0,
            },
            UsageEffect {
                state: GIVES,
                spellcraft: 1.0,
            },
        ],
    );
    let gives = def(
        GIVES,
        Kind::Quest {
            quest: CONTROL,
            update: yalain_world::quests::update::BESTOW,
        },
        None,
    );
    h.server.effect_table.effects.insert(GIVES, gives);
    let who = in_world(&mut h);
    let item = give(&mut h, who.2, CHARGE, 3);
    (h, who, item)
}

/// The control quest of [`charge_world`] as a player holds it.
fn control_held(h: &Harness, world: yalain_net::ConnId) -> Option<QuestState> {
    h.server.players[&world]
        .play
        .quests
        .iter()
        .find(|q| q.quest == 0x4000_026A)
        .copied()
}

/// The quest updates a client was told since `from`.
fn quest_updates(h: &Harness, b: usize, from: usize) -> usize {
    h.world_messages(b, from)
        .iter()
        .filter(|m| {
            matches!(m, ServerMessage::PlayerCall(c) if c.function.0 == yalain_world::quests::UPDATE_QUEST)
        })
        .count()
}

/// A charge whose hidden control quest runs out as it is given, which its use's second effect gives:
/// the use puts on the charge's own effect, then gives the quest, which fails at once, nothing told, its wait
/// to be given again from then; a second charge inside the wait is refused as mysterious (10043) and
/// does nothing; once the wait is over a charge is used again, and gives and ends the quest again.
/// Behaviour: server.items.quest-ending-as-given-waits-between-uses
#[test]
fn a_charge_whose_quest_runs_out_as_given_is_used_once_in_its_wait() {
    let (mut h, (b, me, world), charge) = charge_world(true);
    let from = send_use(&mut h, b, me, charge, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0, "the first");
    assert_eq!(records_from(&h, world, charge).len(), 1, "its own effect");
    let first = control_held(&h, world).expect("given");
    assert_eq!(first.status, status::FAILED, "ended as it was given");
    assert_eq!(quest_updates(&h, b, from), 0, "hidden: nothing told");
    run_for(&mut h, 30.0);
    let from = send_use(&mut h, b, me, charge, 0.2);
    assert_eq!(
        answers(&h, b, from)[0].status,
        refusal::MYSTERIOUS_USE,
        "inside the wait"
    );
    assert_eq!(control_held(&h, world), Some(first), "nothing done");
    assert_eq!(held(&h, world, 0x4700_150B).map(|(_, n)| n), Some(2));
    run_for(&mut h, 30.0);
    let from = send_use(&mut h, b, me, charge, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0, "the wait over");
    let again = control_held(&h, world).expect("given again");
    assert_eq!(again.status, status::FAILED);
    assert!(again.updated >= first.updated + 60, "{again:?}");
    assert_eq!(held(&h, world, 0x4700_150B).map(|(_, n)| n), Some(1));
}

/// A hidden quest with no phases that no row says runs out as it is given (a portal's quest given by
/// a death, which a place needs under way) stays under way when an item's use gives it, and the item
/// that needs it able to be given is then refused.
/// Behaviour: server.quests.phaseless-quest-stays-under-way
#[test]
fn a_phaseless_quest_not_marked_to_run_out_stays_under_way_when_given() {
    let (mut h, (b, me, world), charge) = charge_world(false);
    let from = send_use(&mut h, b, me, charge, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
    let held_now = control_held(&h, world).expect("given");
    assert_eq!((held_now.status, held_now.phase), (status::UNDERWAY, 1));
    run_for(&mut h, 61.0);
    assert_eq!(control_held(&h, world), Some(held_now), "still under way");
    let from = send_use(&mut h, b, me, charge, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, refusal::MYSTERIOUS_USE);
}

/// An item that needs a hidden quest is refused as mysterious (10043), never as lacking the quest
/// or as at the wrong status; with the quest where it needs it, the item is used.
/// Behaviour: server.items.hidden-quest-refused-as-mysterious
#[test]
fn an_item_that_needs_a_hidden_quest_is_refused_as_mysterious() {
    let mut h = world();
    h.server.quests.quests[0].hidden = true;
    let (b, me, world) = in_world(&mut h);
    let token = give(&mut h, world, TOKEN, 1);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(
        answers(&h, b, from)[0].status,
        refusal::MYSTERIOUS_USE,
        "never had"
    );
    let set = |h: &mut Harness, st: u32| {
        h.server
            .players
            .get_mut(&world)
            .expect("in the world")
            .play
            .quests = vec![QuestState {
            quest: TOKEN_QUEST,
            status: st,
            phase: 1,
            started: 0,
            updated: 0,
        }];
    };
    set(&mut h, status::COMPLETED);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(
        answers(&h, b, from)[0].status,
        refusal::MYSTERIOUS_USE,
        "done"
    );
    assert!(records_from(&h, world, token).is_empty());
    set(&mut h, status::UNDERWAY);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
    assert_eq!(records_from(&h, world, token).len(), 1);
}

/// A reward quest is completed with the quest it rewards: completing the rewarded quest tells that
/// completion alone, the hidden reward is held done with it, and an item that needs the reward done
/// (refused as mysterious before) is used.
/// Behaviour: server.quests.reward-done-with-its-quest
#[test]
fn a_reward_quest_is_completed_with_the_quest_it_rewards() {
    use yalain_content::quests::{Step, Trigger, Update};
    const REWARDED: u32 = 0x4000_0263;
    const REWARD: u32 = 0x4000_0269;
    let mut h = world();
    let base = h.server.quests.quests[0].clone();
    h.server.quests = QuestTable {
        quests: vec![
            QuestDef {
                id: REWARDED,
                ..base.clone()
            },
            QuestDef {
                id: REWARD,
                hidden: true,
                ..base
            },
        ],
        steps: vec![Step {
            out_of_turn: false,
            skills: Vec::new(),
            key: String::new(),
            quest: REWARD,
            needs: 0,
            trigger: Trigger::Done(REWARDED),
            tell: None,
            update: Update::Complete,
            xp: 0,
            gives: Vec::new(),
            counts: Vec::new(),
            effects: Vec::new(),
            text: None,
            recipes: Vec::new(),
            placed: "authored for a test".into(),
            requires: Vec::new(),
            takes: Vec::new(),
            to: None,
            races: Vec::new(),
            effects_last: false,
            told_refused: false,
            effects_quiet: false,
            effects_cast: yalain_content::quests::EffectsCast::default(),
            wants: None,
            fellows: false,
            levels: None,
            xp_share: 0.0,
            transforms: None,
            chance: None,
            to_fellows: false,
        }],
        gives: Vec::new(),
        rooms: Vec::new(),
    };
    let mut token = Props::default();
    token
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Usage_RequiredQuest", Prop::Word(REWARD))
        .set("Usage_RequiredQuestStatus", Prop::Word(status::COMPLETED));
    template(&mut h, TOKEN, token);
    let (b, me, world) = in_world(&mut h);
    let token = give(&mut h, world, TOKEN, 1);
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, refusal::MYSTERIOUS_USE);
    h.server
        .players
        .get_mut(&world)
        .expect("in the world")
        .play
        .quests = vec![QuestState {
        quest: REWARDED,
        status: status::UNDERWAY,
        phase: 1,
        started: 0,
        updated: 0,
    }];
    let from = h.bots[b].inbox.len();
    let clock = h.clock();
    yalain_world::quests::apply(
        &mut h.server,
        &mut h.net,
        world,
        REWARDED,
        Update::Complete,
        0,
        clock,
    );
    run_for(&mut h, 0.2);
    let told: Vec<u32> = h
        .functions(b, from)
        .into_iter()
        .filter(|f| *f == yalain_world::quests::UPDATE_QUEST)
        .collect();
    assert_eq!(
        told.len(),
        1,
        "the rewarded quest's completion alone is told"
    );
    let held = |q: u32| {
        h.server.players[&world]
            .play
            .quests
            .iter()
            .find(|s| s.quest == q)
            .map(|s| s.status)
    };
    assert_eq!(held(REWARDED), Some(status::COMPLETED));
    assert_eq!(
        held(REWARD),
        Some(status::COMPLETED),
        "the reward done with it"
    );
    let from = send_use(&mut h, b, me, token, 0.2);
    assert_eq!(answers(&h, b, from)[0].status, 0);
}

/// An item for monarchs alone used by anyone else is refused (10038) and does nothing.
/// Behaviour: server.items.monarch-only
#[test]
fn an_item_for_monarchs_alone_is_refused_to_anyone_else() {
    use yalain_world::allegiance::Node;
    const CROWN: u32 = 0x4700_2158;
    let mut h = world();
    let mut props = Props::default();
    props
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Usage_MonarchOnly", Prop::Bool(true));
    template(&mut h, CROWN, props);
    h.server.item_uses.insert(
        CROWN,
        vec![item_use::UsageEffect {
            state: LUCK,
            spellcraft: 1.0,
        }],
    );
    let (b, me, world) = in_world(&mut h);
    let crown = give(&mut h, world, CROWN, 1);
    let from = send_use(&mut h, b, me, crown, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![refusal::MONARCH_ONLY]
    );
    assert!(records_from(&h, world, crown).is_empty());
    h.server.allegiances.nodes.insert(me, Node::default());
    let from = send_use(&mut h, b, me, crown, 0.2);
    assert!(
        answers(&h, b, from)
            .iter()
            .all(|a| a.status != refusal::MONARCH_ONLY),
        "a monarch is not refused"
    );
    assert!(!records_from(&h, world, crown).is_empty(), "and it works");
}

/// An item for heroes alone used by anyone else is refused (10049) and does nothing; a hero's use
/// works.
/// Behaviour: server.items.hero-only
#[test]
fn an_item_for_heroes_alone_is_refused_to_anyone_else() {
    const TROPHY: u32 = 0x4700_14CC;
    let mut h = world();
    let mut props = Props::default();
    props
        .set("Item_UsageAction", Prop::Word(0x1F))
        .set("Usage_HeroOnly", Prop::Bool(true));
    template(&mut h, TROPHY, props);
    h.server.item_uses.insert(
        TROPHY,
        vec![item_use::UsageEffect {
            state: LUCK,
            spellcraft: 1.0,
        }],
    );
    let (b, me, world) = in_world(&mut h);
    let trophy = give(&mut h, world, TROPHY, 1);
    let from = send_use(&mut h, b, me, trophy, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![refusal::HERO_ONLY]
    );
    assert_eq!(refusal::HERO_ONLY, 10_049);
    assert!(records_from(&h, world, trophy).is_empty());
    let p = h.server.players.get_mut(&world).expect("in the world");
    yalain_world::focus::set_hero_kept(&mut p.qualities, true);
    let from = send_use(&mut h, b, me, trophy, 0.2);
    assert!(
        answers(&h, b, from)
            .iter()
            .all(|a| a.status != refusal::HERO_ONLY),
        "a hero is not refused"
    );
    assert!(!records_from(&h, world, trophy).is_empty(), "and it works");
}

/// An item used below its least level is refused (10009) and does nothing.
/// Behaviour: server.items.least-level
#[test]
fn an_egg_used_below_its_least_level_is_refused() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 50);
    let egg = give(&mut h, world, EGG, 1);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![refusal::LEVEL_TOO_LOW]
    );
    assert!(records_from(&h, world, egg).is_empty());
}

/// An item used above its greatest level is refused (10010) and does nothing; at its greatest
/// level it works.
/// Behaviour: server.items.greatest-level
#[test]
fn an_egg_used_above_its_greatest_level_is_refused_and_works_at_it() {
    let mut h = world();
    let mut egg = h.server.catalog.get(EGG).expect("the egg").clone();
    egg.props.set("Usage_MaxLevel", Prop::Int(60));
    h.server.catalog.insert(egg);
    let (b, me, world) = in_world(&mut h);
    at_level(&mut h, world, 61);
    let egg = give(&mut h, world, EGG, 1);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![refusal::LEVEL_TOO_HIGH]
    );
    assert_eq!(refusal::LEVEL_TOO_HIGH, 10_010);
    assert!(records_from(&h, world, egg).is_empty());
    at_level(&mut h, world, 60);
    let from = send_use(&mut h, b, me, egg, 0.2);
    assert!(
        answers(&h, b, from).iter().all(|a| a.status == 0),
        "at its greatest level it is not refused"
    );
    assert_eq!(records_from(&h, world, egg).len(), 1, "and it works");
}

/// An item only looked at is shown to its user as an examination, then the use is answered at
/// once.
/// Behaviour: server.items.looked-at
#[test]
fn a_trophy_used_is_shown_then_answered() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let trophy = give(&mut h, world, TROPHY, 1);
    let from = send_use(&mut h, b, me, trophy, 0.2);
    let calls: Vec<u32> = h
        .functions(b, from)
        .into_iter()
        .filter(|f| *f == yalain_world::places::FORCE_EXAMINE || *f == USE_DONE)
        .collect();
    assert_eq!(calls, vec![yalain_world::places::FORCE_EXAMINE, USE_DONE]);
    assert_eq!(
        answers(&h, b, from)[0],
        Answer {
            status: 0,
            flags: flags::AT_ONCE,
            text: 0,
        }
    );
    assert!(held(&h, world, TROPHY).is_some());
}

/// A potion's drink is cut short by a jump: the use answered as interrupted (91) in the jump's
/// instant with the flags of a use that takes its time, nothing put on, the potion kept, and
/// nothing more at the drink's end; a death cuts the next drink short the same way.
/// Behaviour: server.items.a-jump-cuts-a-use-short
#[test]
fn a_jump_or_a_death_cuts_a_drink_short() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, POTION, 1);
    let from = send_use(&mut h, b, me, potion, 1.0);
    let at = h.server.players[&world].position;
    let mut jump = yalain_testkit::play::report(
        at.cell,
        auberean_primitives::Vec3::new(at.origin[0], at.origin[1], at.origin[2]),
        0,
        yalain_world::world::IDLE_MOTION,
        h.server.players[&world].teleport_stamp,
    );
    if let auberean_protocol::ClientMessage::Position(p) = &mut jump {
        p.flags |= auberean_protocol::physics::position_flags::JUMP;
    }
    h.bots[b].send(true, queue::WEENIE, &jump);
    run_for(&mut h, 0.2);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: item_use::INTERRUPTED,
            flags: flags::PLAYED,
            text: 0,
        }]
    );
    run_for(&mut h, 4.0);
    assert_eq!(answers(&h, b, from).len(), 1, "nothing at the drink's end");
    assert!(records_from(&h, world, potion).is_empty());
    assert!(held(&h, world, POTION).is_some(), "the potion is kept");
    let from = send_use(&mut h, b, me, potion, 1.0);
    let clock = h.clock();
    yalain_world::death::player_dies(&mut h.server, &mut h.net, world, None, clock);
    run_for(&mut h, 4.0);
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![item_use::INTERRUPTED]
    );
    assert!(records_from(&h, world, potion).is_empty());
}

/// What a client was sent of a use each step since `from`, with the clock's time of the step: "stop"
/// (its user's stop order), "behavior" (the use's behavior), "answer" (the use's answer).
fn use_steps(
    h: &mut Harness,
    b: usize,
    from: usize,
    me: u64,
    seconds: f64,
) -> Vec<(f64, &'static str)> {
    let mut seen = Vec::new();
    let mut at = from;
    let end = h.now.0 + seconds;
    while h.now.0 < end {
        h.step();
        let now = h.now.0;
        let mut step: Vec<(u64, &'static str)> = h.bots[b].inbox[at..]
            .iter()
            .filter(|r| r.world)
            .filter_map(|r| {
                let c = match r.message()? {
                    ServerMessage::MoveTo(e)
                        if e.sender.id == me && e.action.params.flags == 0x40 =>
                    {
                        "stop"
                    }
                    ServerMessage::PlayBehavior(e) if e.sender.id == me => "behavior",
                    ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE => "answer",
                    _ => return None,
                };
                Some((r.blob_id & 0xFFFF_FFFF, c))
            })
            .collect();
        step.sort_by_key(|(n, _)| *n);
        seen.extend(step.into_iter().map(|(_, c)| (now, c)));
        at = h.bots[b].inbox.len();
    }
    seen
}

/// A use's behavior goes out a moment after its request, and the drink's use is carried out as the
/// drink plays out, 3.94 s after its behavior; a user still moving as the moment ends is stopped
/// first, the behavior just after the stop; a jump in the moment cuts the use short, answered as
/// interrupted, with no behavior (2017: the request to the behavior a median 0.30 s with no stop,
/// 188 uses; the stop to the behavior 0.06 s, 33; the behavior to the drink's answer 3.94 s, 149).
/// Behaviour: server.items.a-use-plays-a-moment-after-its-request
#[test]
fn a_drinks_behavior_comes_a_moment_after_the_request_and_its_answer_as_it_plays_out() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, POTION, 2);
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_of(potion, me)]),
    );
    // The server's own moments, read from its timers step by step: the request handled (its wait
    // begun), the behavior sent (its play begun), the use carried out.
    let phase = |h: &Harness| {
        let of = |t: &yalain_world::Timer| match t {
            yalain_world::Timer::ItemUseBegins { world: w, .. } if *w == world => 1,
            yalain_world::Timer::ItemUse { world: w, .. } if *w == world => 2,
            _ => 0,
        };
        h.server
            .timers
            .iter()
            .map(|(_, t)| of(t))
            .max()
            .unwrap_or(0)
    };
    let mut moments = Vec::new();
    let mut was = 0;
    let end = h.now.0 + 5.0;
    while h.now.0 < end {
        h.step();
        let now = phase(&h);
        if now != was {
            moments.push((h.now.0, now));
            was = now;
        }
    }
    let at = |p: i32| moments.iter().find(|(_, x)| *x == p).map(|(t, _)| *t);
    let handled = at(1).expect("the request handled");
    let played = at(2).expect("the drink played");
    let done = moments
        .iter()
        .rev()
        .find(|(_, x)| *x == 0)
        .map(|(t, _)| *t)
        .expect("carried out");
    assert!(
        (0.15..=0.30).contains(&(played - handled)),
        "the behavior {:.3} s after the request",
        played - handled
    );
    assert!(
        (done - played - 3.94).abs() <= 0.1,
        "carried out {:.3} s after the behavior",
        done - played
    );
    let seen: Vec<&str> = h.bots[b].inbox[from..]
        .iter()
        .filter_map(|r| match r.message()? {
            ServerMessage::MoveTo(e) if e.sender.id == me && e.action.params.flags == 0x40 => {
                Some("stop")
            }
            ServerMessage::PlayBehavior(e) if e.sender.id == me => Some("behavior"),
            ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE => Some("answer"),
            _ => None,
        })
        .collect();
    assert_eq!(
        seen,
        ["behavior", "answer"],
        "a user standing still is not stopped"
    );
    // Moving as the moment ends: stopped first, the behavior just after.
    let idle = h.server.players[&world].heading_motion;
    h.server.players.get_mut(&world).expect("in").heading_motion = idle & 0xFF00_0000 | 0x0001;
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_of(potion, me)]),
    );
    let seen = use_steps(&mut h, b, from, me, 1.0);
    let order: Vec<&str> = seen.iter().map(|(_, c)| *c).collect();
    assert_eq!(order, ["stop", "behavior"], "a moving user stopped first");
    assert!(
        seen[1].0 > seen[0].0,
        "the behavior a moment after the stop: {seen:?}"
    );
    h.server.players.get_mut(&world).expect("in").heading_motion = idle;
    run_for(&mut h, 5.0);
    // A jump in the moment: interrupted, and no behavior.
    let potion = give(&mut h, world, POTION, 1);
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(USE, &[use_of(potion, me)]),
    );
    h.step();
    let at_pos = h.server.players[&world].position;
    let mut jump = yalain_testkit::play::report(
        at_pos.cell,
        auberean_primitives::Vec3::new(at_pos.origin[0], at_pos.origin[1], at_pos.origin[2]),
        0,
        yalain_world::world::IDLE_MOTION,
        h.server.players[&world].teleport_stamp,
    );
    if let auberean_protocol::ClientMessage::Position(p) = &mut jump {
        p.flags |= auberean_protocol::physics::position_flags::JUMP;
    }
    h.bots[b].send(true, queue::WEENIE, &jump);
    let seen = use_steps(&mut h, b, from, me, 1.0);
    assert!(
        !seen.iter().any(|(_, c)| *c == "behavior"),
        "no behavior after the jump: {seen:?}"
    );
    assert_eq!(
        answers(&h, b, from)
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        vec![item_use::INTERRUPTED]
    );
}

/// A forager's food: drunk as a potion is, then at once health and vigor each healed by 244 (its
/// effects at the spellcraft of 40, the greatest values a cap), the answer with the drink's text
/// and the flags of a use that took its time (never spent), and the food one durability down;
/// at its fifth use it is destroyed through overuse instead. Its class makes it destroyed on use,
/// but its wear spends it, as 2017 shows (65 of 65 uses not spent, 12 of 12 gone at the fifth).
/// Behaviour: server.items.food-heals-and-wears
#[test]
fn a_forager_s_food_heals_health_and_vigor_and_wears_out_at_its_fifth_use() {
    use yalain_testkit::FOOD;
    const HEALTH: u32 = 258;
    const VIGOR: u32 = 259;
    let mut h = world();
    let food_effects: Vec<u32> = h.server.item_rows.effects(FOOD).map(|(s, _)| s).collect();
    let mut food_props = Props::default();
    food_props.set("Item_IsDestroyOnUse", yalain_content::Prop::Bool(true));
    template(&mut h, FOOD, food_props);
    let heals = |state: u32, flags: u32, top: f32| {
        let mut d = def(
            state,
            Kind::InstantVital {
                flags,
                change: Scale(vec![(1.0, 30.0), (50.0, 300.0), (150.0, top)]),
            },
            None,
        );
        d.external_flags = flags;
        d
    };
    for d in [
        heals(food_effects[0], 0x21, 600.0),
        heals(food_effects[1], 0x22, 450.0),
    ] {
        h.server.effect_table.effects.insert(d.state, d);
    }
    let (b, me, world) = in_world(&mut h);
    let food = give(&mut h, world, FOOD, 1);
    let set = |h: &mut Harness, q: u32, v: i32| {
        let p = h.server.players.get_mut(&world).expect("in");
        yalain_world::quals::set_int(&mut p.qualities, q, v);
    };
    let vitals = |h: &Harness, from: usize| -> Vec<(u32, i32)> {
        h.world_messages(b, from)
            .iter()
            .filter_map(|m| match m {
                ServerMessage::UpdateInt(q) if q.quality == HEALTH || q.quality == VIGOR => {
                    Some((q.quality, q.value))
                }
                _ => None,
            })
            .collect()
    };
    let durability = |h: &Harness| h.server.things.get(food).and_then(|t| t.durability);
    set(&mut h, yalain_world::player::quality::HEALTH_MAX, 1000);
    set(&mut h, yalain_world::player::quality::VIGOR_MAX, 1000);
    set(&mut h, HEALTH, 100);
    set(&mut h, VIGOR, 900);
    // It regains nothing by itself, so a regeneration step drawn into the drink adds nothing.
    {
        use yalain_world::regen::rate::{PEACE_HEALTH, PEACE_VIGOR};
        let p = h.server.players.get_mut(&world).expect("in");
        yalain_world::quals::set_float(&mut p.qualities, PEACE_HEALTH, 0.0);
        yalain_world::quals::set_float(&mut p.qualities, PEACE_VIGOR, 0.0);
    }
    let from = send_use(&mut h, b, me, food, 3.5);
    assert!(answers(&h, b, from).is_empty(), "drinking");
    let drunk = h.world_messages(b, from).iter().any(
        |m| matches!(m, ServerMessage::PlayBehavior(p) if p.action.behavior == item_use::DRINK),
    );
    assert!(drunk, "the drink played");
    run_for(&mut h, 1.0);
    let mut got = vitals(&h, from);
    got.sort_unstable();
    assert_eq!(
        got,
        [(HEALTH, 344), (VIGOR, 1000)],
        "244 each, to the greatest"
    );
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED,
            text: item_use::text::DRINK.0,
        }]
    );
    assert_eq!(durability(&h), Some(4), "one down");
    for left in [3, 2, 1] {
        send_use(&mut h, b, me, food, 5.0);
        assert_eq!(durability(&h), Some(left));
    }
    let from = send_use(&mut h, b, me, food, 5.0);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED,
            text: item_use::text::DRINK.0,
        }],
        "answered as before, not spent"
    );
    assert!(held(&h, world, FOOD).is_none(), "destroyed through overuse");
}

/// A forager's food tells each wear before its use's answer, and its last use, which wears it out,
/// answers first: then "destroyed through overuse" and the food taken away (2017: 47 of 47 wears
/// told before the answer, 12 of 12 last wears' removals after it).
/// Behaviour: server.items.a-wear-before-the-answer
#[test]
fn a_foods_wear_comes_before_its_answer_and_its_last_after() {
    use yalain_testkit::FOOD;
    use yalain_world::butchery::wear;
    let mut h = world();
    template(&mut h, FOOD, Props::default());
    let (b, me, world) = in_world(&mut h);
    let food = give(&mut h, world, FOOD, 1);
    let mut orders = Vec::new();
    for _ in 0..5 {
        let from = send_use(&mut h, b, me, food, 5.0);
        let mut sent: Vec<(u64, ServerMessage)> = h.bots[b].inbox[from..]
            .iter()
            .filter(|r| r.world)
            .filter_map(|r| Some((r.blob_id & 0xFFFF_FFFF, r.message()?)))
            .collect();
        sent.sort_by_key(|(n, _)| *n);
        let order: Vec<&str> = sent
            .iter()
            .filter_map(|(_, m)| match m {
                ServerMessage::UpdateIntVisual(q)
                    if q.object.id == food && q.quality == wear::DURABILITY =>
                {
                    Some("wear")
                }
                ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE => Some("answer"),
                ServerMessage::PlayerCall(c)
                    if c.function.0 == yalain_world::inventory::function::DISCRETE_DESTROY =>
                {
                    Some("gone")
                }
                ServerMessage::PlayerCall(c)
                    if c.function.0 == yalain_world::session::function::SHOW_TEXT =>
                {
                    Some("text")
                }
                _ => None,
            })
            .collect();
        orders.push(order);
    }
    for (i, order) in orders.iter().take(4).enumerate() {
        assert_eq!(order, &["wear", "answer"], "use {}", i + 1);
    }
    assert_eq!(orders[4], ["answer", "text", "gone"], "its last use");
    assert!(held(&h, world, FOOD).is_none(), "worn out");
}

/// A training hall's potion, whose template names no effect, is drunk as a potion is: the drink
/// played, then at its end its one effect at the spellcraft of 1, the potion spent and "You drink
/// {the} %1.".
/// Behaviour: server.items.training-hall-potions
#[test]
fn a_training_hall_potion_is_drunk_for_its_one_effect() {
    let mut h = world();
    let potion_template = 0x4700_1AEE;
    let (state, _) = h
        .server
        .item_rows
        .effects(potion_template)
        .next()
        .expect("its row");
    let mut p = Props::default();
    p.set("Item_IsDestroyOnUse", Prop::Bool(true));
    template(&mut h, potion_template, p);
    let d = def(
        state,
        Kind::Numeric {
            flags: 0x4,
            stats: vec![speed::VELOCITY],
            magnitude: Scale(vec![(0.0, 1.2)]),
        },
        Some(300.0),
    );
    h.server.effect_table.effects.insert(d.state, d);
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, potion_template, 1);
    let from = send_use(&mut h, b, me, potion, 3.5);
    assert!(
        h.world_messages(b, from).iter().any(
            |m| matches!(m, ServerMessage::PlayBehavior(p) if p.action.behavior == item_use::DRINK)
        ),
        "the drink played"
    );
    assert!(answers(&h, b, from).is_empty(), "drinking");
    run_for(&mut h, 1.0);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED | flags::SPENT,
            text: item_use::text::DRINK.0,
        }]
    );
    let states: Vec<(u32, f32)> = records_from(&h, world, potion)
        .iter()
        .map(|e| (e.state, e.spellcraft))
        .collect();
    assert_eq!(states, vec![(state, 1.0)]);
    assert!(held(&h, world, potion_template).is_none(), "spent");
}

/// A world's item use row gives a template whose own data names nothing its use: the behavior it
/// names played, at its end the row's effect at the row's spellcraft, the item kept and worn by one
/// (it wears by its uses), and at its last use destroyed through overuse.
/// Behaviour: server.items.item-use-rows
#[test]
fn an_item_use_row_gives_a_template_naming_nothing_its_effect_behavior_and_wear() {
    const SALVE: u32 = 0x4700_7A10;
    const BEHAVIOR: u32 = 0x4100_00FC;
    let mut h = world();
    template(&mut h, SALVE, Props::default());
    let d = def(
        TENACITY,
        Kind::Numeric {
            flags: 0x4,
            stats: vec![speed::VELOCITY],
            magnitude: Scale(vec![(0.0, 1.2)]),
        },
        Some(300.0),
    );
    h.server.effect_table.effects.insert(d.state, d);
    h.server.item_rows.uses.insert(
        SALVE,
        yalain_content::item_rows::ItemUse {
            template: SALVE,
            effects: vec![(TENACITY, 7.0)],
            behavior: Some(BEHAVIOR),
            wears: Some(2),
        },
    );
    let (b, me, world) = in_world(&mut h);
    let salve = give(&mut h, world, SALVE, 1);
    let from = send_use(&mut h, b, me, salve, 3.5);
    assert!(
        h.world_messages(b, from)
            .iter()
            .any(|m| matches!(m, ServerMessage::PlayBehavior(p) if p.action.behavior == BEHAVIOR)),
        "its row's behavior played"
    );
    run_for(&mut h, 1.0);
    let states: Vec<(u32, f32)> = records_from(&h, world, salve)
        .iter()
        .map(|e| (e.state, e.spellcraft))
        .collect();
    assert_eq!(states, vec![(TENACITY, 7.0)]);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED,
            text: item_use::text::USE.0,
        }],
        "not spent"
    );
    assert_eq!(
        h.server.things.get(salve).and_then(|t| t.durability),
        Some(1)
    );
    send_use(&mut h, b, me, salve, 5.0);
    assert!(
        held(&h, world, SALVE).is_none(),
        "destroyed through overuse"
    );
}

/// A world with no item use, book or first gift rows has none of each, and names the kinds it
/// lacks; one with rows of a kind has its rows alone of that kind and names the others: its food
/// then heals nothing beyond what its template names.
/// Behaviour: server.items.item-rows-without-rows
#[test]
fn a_world_without_item_rows_has_none_and_names_the_kinds_it_lacks() {
    use yalain_content::item_rows::{ItemRows, ItemUse};
    use yalain_testkit::FOOD;
    assert_eq!(
        item_use::kinds_missing(&ItemRows::default()),
        ["item_use", "book", "start_item"]
    );
    assert!(item_use::kinds_missing(&yalain_testkit::test_item_rows()).is_empty());
    let one = ItemUse {
        template: 0x4700_7A10,
        effects: vec![(TENACITY, 1.0)],
        behavior: None,
        wears: None,
    };
    let rows = ItemRows {
        uses: [(one.template, one.clone())].into_iter().collect(),
        ..ItemRows::default()
    };
    assert_eq!(item_use::kinds_missing(&rows), ["book", "start_item"]);
    let mut h = world();
    h.server.item_rows = rows;
    assert_eq!(
        item_use::own_effects(&h.server.item_rows, one.template),
        [UsageEffect {
            state: TENACITY,
            spellcraft: 1.0
        }]
    );
    assert!(
        item_use::own_effects(&h.server.item_rows, FOOD).is_empty(),
        "no row of the food's"
    );
}

/// A treasure potion's own effect: dropped by a level 46 creature it is given one of the nine kinds
/// of the highest tier at a spellcraft from 0 to 100, named "{the potion} of {the effect}" and
/// colored by it; drunk, it puts on that effect at that spellcraft, spent, "You drink {the} %1.".
/// Behaviour: server.items.treasure-potions-drunk-for-their-own-effect
#[test]
fn a_treasure_potion_is_named_colored_and_drunk_for_its_own_effect() {
    use yalain_content::treasure_tables::POTION_EFFECTS;
    use yalain_world::inventory::{item_create, potion_name, POTION_COLOR};
    use yalain_world::treasure;
    const MAGIC: u32 = 0x4700_11B4;
    const MAGIC_PACKAGE: u32 = 0xF15;
    let mut h = world();
    let mut p = Props::default();
    p.set("Item_IsDestroyOnUse", Prop::Bool(true));
    let mut t = yalain_testkit::test_template(MAGIC, MAGIC_PACKAGE, p);
    t.description.name = Some(ITEM_NAME);
    t.facts.name = Some(ITEM_NAME);
    h.server.catalog.insert(t);
    h.server.treasure.potions.insert(MAGIC_PACKAGE);
    for (n, &state) in POTION_EFFECTS.iter().flatten().enumerate() {
        let n = u32::try_from(n).unwrap();
        h.server
            .treasure
            .potion_looks
            .insert(state, (0x2500_08D0 + n, 0.1 + 0.01 * n as f32));
        let d = def(
            state,
            Kind::Numeric {
                flags: 0x4,
                stats: vec![speed::VELOCITY],
                magnitude: Scale(vec![(0.0, 1.1), (100.0, 1.3)]),
            },
            Some(300.0),
        );
        h.server.effect_table.effects.insert(state, d);
    }
    let (b, me, world) = in_world(&mut h);
    let potion = give(&mut h, world, MAGIC, 1);
    treasure::endow(&mut h.server, potion, 46, Some(470));
    let own = h.server.things.get(potion).unwrap().own;
    let e = own
        .effect
        .expect("a treasure potion has an effect of its own");
    assert!(
        POTION_EFFECTS.iter().any(|kind| kind[4] == e.state),
        "the highest tier's: {:08X}",
        e.state
    );
    assert!((0.0..=100.0).contains(&e.spellcraft));
    assert_eq!(
        own.min_level, None,
        "a potion has no least level of its own"
    );
    let made = item_create(h.server.things.get(potion).unwrap());
    assert_eq!(made.weenie.name, potion_name(ITEM_NAME, e.table));
    let colors = &made.visual.global.appearance.entries;
    assert_eq!(colors.len(), 1);
    assert_eq!(colors[0].0, POTION_COLOR.0);
    assert_eq!(colors[0].1.entries, vec![(POTION_COLOR.1, e.color)]);
    let from = send_use(&mut h, b, me, potion, 5.0);
    assert!(
        h.world_messages(b, from).iter().any(
            |m| matches!(m, ServerMessage::PlayBehavior(p) if p.action.behavior == item_use::DRINK)
        ),
        "the drink played"
    );
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED | flags::SPENT,
            text: item_use::text::DRINK.0,
        }]
    );
    let states: Vec<(u32, f32)> = records_from(&h, world, potion)
        .iter()
        .map(|r| (r.state, r.spellcraft))
        .collect();
    assert_eq!(states, vec![(e.state, e.spellcraft)]);
    assert!(held(&h, world, MAGIC).is_none(), "spent");
}

/// A Tessera used from the pack plays its use (its user free to move), and at its end gives a
/// hero skill credit more, the skill repository sent with it; the Tessera is spent and the use
/// answered "You use {the} %1." with flags 309.
/// Behaviour: server.items.tessera-gives-a-hero-skill-credit
#[test]
fn a_tessera_used_gives_a_hero_skill_credit_and_is_spent() {
    const TESSERA: u32 = 0x4700_052F;
    const TESSERA_PACKAGE: u32 = 0x1B33;
    let mut h = world();
    let mut p = Props::default();
    p.set("Item_IsDestroyOnUse", Prop::Bool(true));
    let mut t = yalain_testkit::test_template(TESSERA, TESSERA_PACKAGE, p);
    t.description.name = Some(ITEM_NAME);
    h.server.catalog.insert(t);
    h.server.tesserae.insert(TESSERA_PACKAGE);
    let (b, me, world) = in_world(&mut h);
    {
        let p = h.server.players.get_mut(&world).unwrap();
        p.play.hero_credits = 38;
        p.play.credits = 1;
    }
    let tessera = give(&mut h, world, TESSERA, 1);
    let from = send_use(&mut h, b, me, tessera, 1.0);
    assert!(
        h.world_messages(b, from).iter().any(|m| matches!(
            m,
            ServerMessage::PlayBehavior(p) if p.action.behavior == item_use::TESSERA_BEHAVIOR
        )),
        "its use played"
    );
    assert!(answers(&h, b, from).is_empty(), "playing");
    run_for(&mut h, 3.0);
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: 309,
            text: item_use::text::USE.0,
        }]
    );
    assert!(
        h.world_messages(b, from)
            .iter()
            .any(|m| *m
                == yalain_world::skills::repository_untraining(1, 39, &Default::default(), None)),
        "the repository with a hero skill credit more"
    );
    assert_eq!(h.server.players[&world].play.hero_credits, 39);
    assert!(held(&h, world, TESSERA).is_none(), "spent");
}

/// An item that plays a Tessera's behavior and is no Tessera gives no hero skill credit: only a
/// Tessera's kind does.
/// Behaviour: server.items.tessera-gives-a-hero-skill-credit
#[test]
fn an_item_playing_a_tesseras_behavior_gives_no_hero_skill_credit() {
    const ROCKET: u32 = 0x4700_08EE;
    const TESSERA_PACKAGE: u32 = 0x1B33;
    const ROCKET_PACKAGE: u32 = 0x1B34;
    const EFFECT: u32 = 0x6F00_2255;
    let mut h = world();
    let mut p = Props::default();
    p.set("Item_IsDestroyOnUse", Prop::Bool(true)).set(
        yalain_world::usable::interactions::USER_BEHAVIOR,
        Prop::Word(item_use::TESSERA_BEHAVIOR),
    );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(ROCKET, ROCKET_PACKAGE, p));
    h.server.item_uses.insert(
        ROCKET,
        vec![item_use::UsageEffect {
            state: EFFECT,
            spellcraft: 1.0,
        }],
    );
    h.server.tesserae.insert(TESSERA_PACKAGE);
    let (b, me, world) = in_world(&mut h);
    h.server.players.get_mut(&world).unwrap().play.hero_credits = 38;
    let rocket = give(&mut h, world, ROCKET, 1);
    let _ = send_use(&mut h, b, me, rocket, 1.0);
    run_for(&mut h, 3.0);
    assert_eq!(h.server.players[&world].play.hero_credits, 38);
}

/// The stone's quest, as a world's row gives it: its giving puts on the luck.
fn with_stone_quest(h: &mut Harness) {
    let mut q = h.server.quests.quests[0].clone();
    q.id = STONE_QUEST;
    q.hidden = true;
    q.effects = vec![(yalain_world::quests::update::BESTOW, LUCK, 1.0)];
    h.server.quests.quests.push(q);
}

/// The text ids a client was told since `from`.
fn told(h: &Harness, b: usize, from: usize) -> Vec<(u32, u32)> {
    h.calls(b, from)
        .into_iter()
        .filter(|(f, _)| *f == 0x8205_0011)
        .filter_map(|(_, v)| {
            v.iter().find_map(|x| match x.root() {
                Some(Node::TextInfo(t)) => Some((t.string_id, t.table)),
                _ => None,
            })
        })
        .collect()
}

/// A gem whose use names a recall to a named place plays its behavior, then sends its user into
/// portal space toward that place; the gem is still held and the use unanswered until the user
/// comes out there, told the recall's line from the effect's own table, the gem spent and the use
/// answered as a use that took its time and spent its item.
/// Behaviour: server.items.a-recall-sends-its-user-and-is-spent-on-arrival
#[test]
fn a_gems_recall_sends_its_user_to_the_named_place_and_is_spent_as_it_comes_out() {
    let mut h = world();
    h.server.places_by_name.insert(GEM_PLACE.into(), GEM_TO);
    let (b, me, world) = in_world(&mut h);
    let gem = give(&mut h, world, GEM, 1);
    let from = send_use(&mut h, b, me, gem, 3.0);
    assert!(
        h.server.players[&world].trip.is_some(),
        "in portal space once the behavior has played"
    );
    assert_eq!(
        held(&h, world, GEM),
        Some((gem, 1)),
        "held while on the way"
    );
    assert!(answers(&h, b, from).is_empty(), "unanswered on the way");
    run_for(&mut h, 2.0);
    let p = &h.server.players[&world];
    assert!(p.trip.is_none(), "out");
    assert_eq!(
        (p.position.cell, p.position.origin),
        (GEM_TO.cell, GEM_TO.origin)
    );
    assert!(held(&h, world, GEM).is_none(), "spent");
    assert_eq!(
        answers(&h, b, from),
        vec![Answer {
            status: 0,
            flags: flags::PLAYED | flags::UNLOCKS | flags::CARRIED_OUT | flags::SPENT,
            text: 0,
        }],
        "the request's message kept"
    );
    assert!(told(&h, b, from).contains(&(0x912E_FF1D, GEM_TABLE)));
}

/// A gem whose recall names a place the world lacks is refused before anything plays: kept, its
/// user where it was.
/// Behaviour: server.items.kept-when-its-recall-goes-nowhere
#[test]
fn a_gem_whose_place_the_world_lacks_is_refused_and_kept() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let gem = give(&mut h, world, GEM, 1);
    let was = h.server.players[&world].position;
    let from = send_use(&mut h, b, me, gem, 5.0);
    assert_eq!(held(&h, world, GEM), Some((gem, 1)), "kept");
    assert_eq!(h.server.players[&world].position, was, "not moved");
    let a = answers(&h, b, from);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].flags & flags::SPENT, 0, "not spent");
    assert!(!h
        .world_messages(b, from)
        .iter()
        .any(|m| { matches!(m, ServerMessage::PlayBehavior(p) if p.action.target == gem) }));
}

/// A stone whose use only gives a quest gives it, and the quest's giving puts on its effect; the
/// stone is spent. A second stone while that quest is under way would give nothing: it is refused
/// and kept, and so is one whose quest the world doesn't hold.
/// Behaviour: server.items.kept-when-its-quest-stands-still
#[test]
fn a_stone_that_only_gives_a_quest_is_kept_when_the_quest_cant_be_given() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h);
    let stone = give(&mut h, world, STONE, 1);
    send_use(&mut h, b, me, stone, 5.0);
    assert_eq!(held(&h, world, STONE), Some((stone, 1)), "no quest: kept");
    assert!(h.server.players[&world].play.quests.is_empty());
    with_stone_quest(&mut h);
    let from = send_use(&mut h, b, me, stone, 5.0);
    assert!(held(&h, world, STONE).is_none(), "spent");
    let q = h.server.players[&world]
        .play
        .quests
        .iter()
        .find(|q| q.quest == STONE_QUEST);
    assert_eq!(q.map(|q| q.status), Some(status::UNDERWAY), "given");
    assert!(
        h.server.players[&world]
            .play
            .effects
            .iter()
            .any(|e| e.state == LUCK),
        "its giving's effect on"
    );
    assert_eq!(answers(&h, b, from)[0].flags & flags::SPENT, flags::SPENT);
    let second = give(&mut h, world, STONE, 1);
    let from = send_use(&mut h, b, me, second, 5.0);
    assert_eq!(held(&h, world, STONE), Some((second, 1)), "under way: kept");
    let a = answers(&h, b, from);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].flags & flags::SPENT, 0, "not spent");
}
