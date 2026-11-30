//! Surveying and mining: a delving stone used from the pack conjures its resource node in front of
//! the player and is spent; the summoner mines the node for its material and the mining skill's
//! experience, three times; another player may not; a node's units follow its summoner's surveying
//! level; a vein placed in the world is anyone's, and comes back where it stood after it is spent;
//! a hoard's vein is mined only while the hoard's quest runs, and when its time runs out the miner
//! is sent out.
//! Fixture: the test world with the surveying and iron mining skills, a rusty delving stone and a
//! pickaxe in the player's pack, the summoned iron vein, a placed hoard vein and their ore as
//! made-up templates.

use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use yalain_content::{Prop, Props};
use yalain_testkit::play::server_call;
use yalain_testkit::Harness;
use yalain_world::calls::{self, Node, Value};
use yalain_world::craft::{CraftSkillDef, LevelMap};
use yalain_world::mining::{self, refusal};

const STONE: u32 = 0x4700_0BDC;
const VEIN: u32 = 0x4700_0C8C;
const ORE: u32 = 0x4700_06C1;
const PICKAXE: u32 = 0x4700_0CC1;
const IRON: u32 = 0x6F00_069C;
const USE: u32 = 0x8216_0016;
const USE_DONE: u32 = 0x8216_0021;

/// A use of an item or an object, as the client asks for it.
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

fn gathering(did: u32) -> CraftSkillDef {
    CraftSkillDef {
        bonus_stat: 0,
        common_name: (0, 0),
        did,
        cap: 150,
        name: (0xA860_7CEC, 0x2500_13CA),
        advancement: vec![0, 0, 10, 20, 30, 40, 50],
        daily: LevelMap {
            first: 1,
            values: vec![120; 10],
        },
        usage_xp: Some(LevelMap {
            first: 1,
            values: vec![2; 10],
        }),
        pool_share: 0.01,
        cannot_raise: false,
    }
}

/// The test world with surveying and iron mining, the stone, the vein, the ore and the pickaxe.
fn world() -> Harness {
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    h.server.crafting.skills.push(gathering(mining::SURVEYING));
    h.server.crafting.skills.push(gathering(IRON));
    let mut stone = Props::default();
    stone
        .set(
            "Usage_Effect1",
            Prop::Text("Eff_SummonMine_Iron_Delving".into()),
        )
        .set("Item_Durability_MaxLevel", Prop::Int(2));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(STONE, 0x3A1, stone));
    let mut vein = Props::default();
    vein.set("Mine_Object", Prop::Word(ORE))
        .set("Mine_ObjectQuantity", Prop::Int(50))
        .set("Mine_ObjectQuantityVariance", Prop::Float(0.1))
        .set("Mine_MaxUses", Prop::Int(3))
        .set("CraftSkill", Prop::Word(IRON))
        .set("Usage_SummonerOnly", Prop::Bool(true));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(VEIN, 0x1BFC, vein));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(ORE, 0x3A1, Props::default()));
    let mut pick = Props::default();
    pick.set("Usage_UserAnimation", Prop::Word(0x4100_014D));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(PICKAXE, 0x3A1, pick));
    h
}

/// A player of the test world in it, its scene drawn; the client, the player, its connection.
fn in_world(h: &mut Harness, name: &str) -> (usize, u64, yalain_net::ConnId) {
    let (b, me) = h.player_in_world(name, name);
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
    (b, me, world)
}

/// Give a player an item of a template; its id.
fn give(h: &mut Harness, world: yalain_net::ConnId, template: u32) -> u64 {
    yalain_world::inventory::give(&mut h.server, &mut h.net, world, template, 1);
    h.run(3);
    h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == template)
        .expect("given")
        .id
}

/// Send a use and run the world `seconds` on; the inbox mark before.
fn send_use(h: &mut Harness, b: usize, me: u64, item: u64, seconds: f64) -> usize {
    let from = h.bots[b].inbox.len();
    h.bots[b].send(true, queue::WEENIE, &server_call(USE, &[use_of(item, me)]));
    h.run(4);
    let t = h.now.0 + seconds;
    while h.now.0 < t {
        h.step();
    }
    from
}

/// The use answers a client was sent since `from`: (status, the message's string id).
fn use_answers(h: &Harness, b: usize, from: usize) -> Vec<(u32, u32)> {
    h.world_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE => {
                let v = c.args.as_ref().and_then(|a| calls::values(&a.0).ok())?;
                let Some(Value::Graph(g)) = v.first() else {
                    return None;
                };
                let status = g.iter().find_map(|(_, n)| match n {
                    Node::Script { slots, .. } => Some(slots[11].1),
                    _ => None,
                })?;
                let text = g.iter().find_map(|(_, n)| match n {
                    Node::TextInfo(t) => Some(t.string_id),
                    _ => None,
                });
                Some((status, text.unwrap_or(0)))
            }
            _ => None,
        })
        .collect()
}

/// The node a client was told of since `from`: its id and where it stands.
fn node_made(h: &Harness, b: usize, from: usize) -> Option<(u64, [f32; 3])> {
    h.world_messages(b, from).iter().find_map(|m| match m {
        ServerMessage::CreateObject(o) if o.weenie.entity_did == VEIN => {
            let p = o.physics.position.frame.origin;
            Some((o.id, [p.x, p.y, p.z]))
        }
        _ => None,
    })
}

/// A delving stone used from the pack: the surveying skill pays, the stone's durability falls by
/// one (at nothing it is destroyed through overuse, its node still made), the use is answered, and
/// the node its effect names appears two meters straight ahead of the player.
/// Behaviour: server.craft.delving-stone-summons-a-node
#[test]
fn a_delving_stone_conjures_its_node_in_front_of_the_player_and_is_spent() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    let stone = give(&mut h, world, STONE);
    let at = h.server.players[&world].position;
    let from = send_use(&mut h, b, me, stone, 0.5);
    assert_eq!(use_answers(&h, b, from).first().map(|a| a.0), Some(0));
    let (_, p) = node_made(&h, b, from).expect("the node appears");
    let d = ((p[0] - at.origin[0]).powi(2) + (p[1] - at.origin[1]).powi(2)).sqrt();
    assert!((d - mining::SUMMON_DISTANCE).abs() < 0.01, "{d} m away");
    assert_eq!(
        h.server.things.get(stone).and_then(|t| t.durability),
        Some(1)
    );
    let again = send_use(&mut h, b, me, stone, 0.5);
    assert!(node_made(&h, b, again).is_some(), "a second node");
    assert!(
        !h.server.players[&world]
            .play
            .items
            .iter()
            .any(|i| i.template == STONE),
        "the stone is worn out"
    );
    let record = h.server.players[&world]
        .play
        .craft_skills
        .iter()
        .find(|c| c.skill == mining::SURVEYING)
        .map(|c| c.today);
    assert_eq!(record, Some(4), "surveying pays each use 2");
}

/// The summoner mines its node: the iron skill's behavior played and let go, about two seconds
/// later the answer with the units, the ore on the player's stack and the iron skill's pay; after
/// three uses the node flashes, a fourth is refused, and the node goes.
/// Behaviour: server.craft.mining-gathers-a-material
#[test]
fn the_summoner_mines_its_node_three_times_for_ore_and_experience() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    give(&mut h, world, PICKAXE);
    let stone = give(&mut h, world, STONE);
    let from = send_use(&mut h, b, me, stone, 0.5);
    let (node, _) = node_made(&h, b, from).expect("the node");
    let mut total = 0;
    for n in 1..=3 {
        let from = send_use(&mut h, b, me, node, 0.5);
        assert!(use_answers(&h, b, from).is_empty(), "not done yet");
        let msgs = h.world_messages(b, from);
        assert!(msgs.iter().any(|m| matches!(m,
            ServerMessage::PlayBehavior(e) if e.sender.id == me
                && e.action.behavior == 0x4100_014D)));
        let t = h.now.0 + mining::WORK_SECONDS + 0.5;
        while h.now.0 < t {
            h.step();
        }
        let got = use_answers(&h, b, from);
        assert_eq!(got.len(), 1, "use {n} answered once");
        assert_eq!(got[0].0, 0, "use {n} made");
        let ore = h.server.players[&world]
            .play
            .items
            .iter()
            .find(|i| i.template == ORE)
            .map_or(0, |i| i.quantity);
        let units = ore - total;
        // A level 1 surveyor's vein of 50 gives 50 units, spread by a tenth; twice for a rich find.
        assert!(
            (45..=55).contains(&units) || (90..=110).contains(&units),
            "{units} units"
        );
        total = ore;
    }
    let record = h.server.players[&world]
        .play
        .craft_skills
        .iter()
        .find(|c| c.skill == IRON)
        .map(|c| c.today);
    assert_eq!(record, Some(6), "each use pays 2");
    let from = send_use(&mut h, b, me, node, 0.0);
    assert_eq!(
        use_answers(&h, b, from).first().map(|a| a.0),
        Some(refusal::USED_UP)
    );
    assert!(h.world_messages(b, 0).iter().any(|m| matches!(m,
        ServerMessage::DoFx(e) if e.sender.id == node && e.action.fx == mining::SPENT_FX)));
    let t = h.now.0 + mining::SPENT_SECONDS + 0.5;
    while h.now.0 < t {
        h.step();
    }
    assert!(h.server.things.get(node).is_none(), "the node is gone");
}

/// What a skill's node plays and answers, and the node its delving stone conjures, are the world's
/// `[[mine]]` row's: a row giving iron another behavior and answer, and its stone another node, is
/// played, said and conjured.
/// Behaviour: server.craft.mining-by-world-rows
#[test]
fn a_mine_row_sets_what_its_nodes_play_and_say_and_what_its_stone_conjures() {
    const OTHER: u32 = 0x4700_0C8D;
    const BEHAVIOR: u32 = 0x4100_0150;
    const SAID: u32 = 0x1234_5678;
    let mut h = world();
    let mut other = h.server.catalog.get(VEIN).expect("the vein").clone();
    other.id = OTHER;
    h.server.catalog.insert(other);
    let iron = h
        .server
        .crafting
        .gathering
        .mines
        .get_mut(&IRON)
        .expect("iron");
    iron.behavior = BEHAVIOR;
    iron.answer = (SAID, 0x2500_0CEC);
    iron.rich_answer = (SAID, 0x2500_0CEC);
    iron.delving = Some(("Eff_SummonMine_Iron_Delving".into(), OTHER));
    let (b, me, world) = in_world(&mut h, "Elara");
    let stone = give(&mut h, world, STONE);
    let from = send_use(&mut h, b, me, stone, 0.5);
    let node = h
        .world_messages(b, from)
        .iter()
        .find_map(|m| match m {
            ServerMessage::CreateObject(o) if o.weenie.entity_did == OTHER => Some(o.id),
            _ => None,
        })
        .expect("the row's node");
    let from = send_use(&mut h, b, me, node, mining::WORK_SECONDS + 0.5);
    assert!(h.world_messages(b, from).iter().any(|m| matches!(m,
        ServerMessage::PlayBehavior(e) if e.sender.id == me && e.action.behavior == BEHAVIOR)));
    assert_eq!(use_answers(&h, b, from), [(0, SAID)]);
}

/// A world with no `[[mine]]` or `[[map_region]]` rows has no mines or maps' nodes and names the
/// kinds it lacks, its tools yielding only what its `[[tool]]` rows say; a world with rows of a kind
/// has those alone and names the other.
/// Behaviour: server.craft.gathering-without-rows
#[test]
fn a_world_without_mine_or_map_region_rows_has_none_and_names_the_kinds_it_lacks() {
    use yalain_content::gathering::Gathering;
    let test = yalain_testkit::test_gathering();
    let mut craft = yalain_world::craft::Crafting::default();
    craft.tool_yields.insert(PICKAXE, 9);
    let missing = mining::take_world_gathering(&mut craft, &Gathering::default());
    assert_eq!(missing, ["mine", "map_region"]);
    assert_eq!(craft.gathering, Gathering::default());
    assert_eq!(
        craft.tool_yields.into_iter().collect::<Vec<_>>(),
        [(PICKAXE, 9)],
        "a [[tool]] row's yield alone"
    );
    let one = Gathering {
        mines: test.mines.clone().into_iter().take(1).collect(),
        ..Gathering::default()
    };
    let mut craft = yalain_world::craft::Crafting::default();
    let missing = mining::take_world_gathering(&mut craft, &one);
    assert_eq!(missing, ["map_region"]);
    assert_eq!(craft.gathering, one, "its rows alone");
    let mut craft = yalain_world::craft::Crafting::default();
    assert!(mining::take_world_gathering(&mut craft, &test).is_empty());
    assert_eq!(craft.gathering, test);
}

/// Another player may not mine a node it did not summon: refused, nothing gathered.
/// Behaviour: server.craft.mining-summoner-only
#[test]
fn only_the_summoner_may_mine_a_node() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    let stone = give(&mut h, world, STONE);
    let from = send_use(&mut h, b, me, stone, 0.5);
    let (node, _) = node_made(&h, b, from).expect("the node");
    let (c, other, other_world) = in_world(&mut h, "Torvald");
    let at = h.server.players[&world].position;
    h.server
        .players
        .get_mut(&other_world)
        .expect("there")
        .position = at;
    let from = send_use(&mut h, c, other, node, mining::WORK_SECONDS + 0.5);
    assert_eq!(
        use_answers(&h, c, from).first().map(|a| a.0),
        Some(refusal::SUMMONER_ONLY)
    );
    assert!(!h.server.players[&other_world]
        .play
        .items
        .iter()
        .any(|i| i.template == ORE));
}

/// A node's units follow its summoner's surveying level: its quantity and 40 for every 150 levels.
/// Behaviour: server.craft.mining-units-by-surveying
#[test]
fn a_nodes_units_follow_its_summoners_surveying_level() {
    assert!((mining::units_for(50, 0) - 50.0).abs() < 1e-3);
    assert!((mining::units_for(50, 63) - 66.8).abs() < 1e-3);
    assert!((mining::units_for(50, 150) - 90.0).abs() < 1e-3);
    assert!((mining::units_for(35, 150) - 75.0).abs() < 1e-3);
    assert!((mining::units_for(30, 84) - 52.4).abs() < 1e-3);
}

/// A crude mining tool adds 1, a made one its own yield, a hand-made one with none the 6 of the
/// lowest level it is made at, as the world's rows say; a tool no row names and not made adds 1.
/// Behaviour: server.craft.mining-units-by-tool-and-perk
#[test]
fn a_mining_tools_yield_is_its_own_else_its_kinds() {
    let unmade: std::collections::HashMap<u32, u32> = yalain_testkit::test_mining_tool_yields()
        .into_iter()
        .collect();
    assert_eq!(mining::tool_yield(&unmade, PICKAXE, Some(18)), 18);
    assert_eq!(mining::tool_yield(&unmade, 0x4700_0CC2, None), 1);
    assert_eq!(mining::tool_yield(&unmade, PICKAXE, None), 6);
    assert_eq!(
        mining::tool_yield(&std::collections::HashMap::new(), PICKAXE, None),
        1
    );
    assert!((mining::use_units(52.4, 15, 14.0) - 81.4).abs() < 1e-3);
}

/// Each use of a summoned node gives the node's units, the yield of its craft skill's own tool in
/// the miner's hand and the miner's mining perk: another skill's tool in hand in its place adds
/// nothing; the perk gone, its part goes too.
/// Behaviour: server.craft.mining-units-by-tool-and-perk
#[test]
fn a_summoned_nodes_use_adds_the_tool_in_hand_and_the_mining_perk() {
    const PERK: u32 = 2027;
    const CHISEL: u32 = 0x4700_0CB5;
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    let pick = give(&mut h, world, PICKAXE);
    if let Some(t) = h.server.things.get_mut(pick) {
        t.own.made = Some(yalain_world::made::Made {
            tool_yield: Some(18),
            ..yalain_world::made::Made::default()
        });
    }
    h.server.catalog.insert(yalain_testkit::test_template(
        CHISEL,
        0x3A1,
        Props::default(),
    ));
    let chisel = give(&mut h, world, CHISEL);
    if let Some(t) = h.server.things.get_mut(chisel) {
        t.own.made = Some(yalain_world::made::Made {
            tool_yield: Some(15),
            ..yalain_world::made::Made::default()
        });
    }
    let wield = |h: &mut Harness, item: u64, at: u32| {
        if let Some(i) = h
            .server
            .players
            .get_mut(&world)
            .expect("there")
            .play
            .items
            .iter_mut()
            .find(|i| i.id == item)
        {
            i.location = at;
        }
    };
    wield(&mut h, pick, yalain_world::equip::PRIMARY_HAND);
    h.server.skill_table.skills.insert(
        PERK,
        yalain_world::skills::SkillDef {
            id: PERK,
            perk: Some(yalain_world::skills::Perk {
                kind: yalain_world::skills::perk_kind::MINED_UNITS,
                value: 20.0,
                priority: 6,
            }),
            ..yalain_world::skills::SkillDef::default()
        },
    );
    h.server
        .players
        .get_mut(&world)
        .expect("there")
        .play
        .skills
        .push(yalain_world::state::SkillState {
            skill: PERK,
            granted: 0,
            mask: 0,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
    let stone = give(&mut h, world, STONE);
    let from = send_use(&mut h, b, me, stone, 0.5);
    let (node, _) = node_made(&h, b, from).expect("the node");
    let own = {
        let n = h
            .server
            .things
            .get_mut(node)
            .and_then(|t| t.node.as_mut())
            .expect("a node");
        n.variance = 0.0;
        n.units
    };
    let mut total = 0;
    let mut mine = |h: &mut Harness| {
        send_use(h, b, me, node, mining::WORK_SECONDS + 0.5);
        let ore = h.server.players[&world]
            .play
            .items
            .iter()
            .find(|i| i.template == ORE)
            .map_or(0, |i| i.quantity);
        let got = ore - total;
        total = ore;
        got
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = |more: f32| (own + more).round() as u32;
    let rich_or_plain = |got: u32, want: u32| got == want || got == 2 * want;
    let got = mine(&mut h);
    assert!(rich_or_plain(got, units(38.0)), "tool and perk: {got}");
    wield(&mut h, pick, 0);
    wield(&mut h, chisel, yalain_world::equip::PRIMARY_HAND);
    let got = mine(&mut h);
    assert!(rich_or_plain(got, units(20.0)), "the perk alone: {got}");
    h.server
        .players
        .get_mut(&world)
        .expect("there")
        .play
        .skills
        .retain(|k| k.skill != PERK);
    let got = mine(&mut h);
    assert!(rich_or_plain(got, units(0.0)), "neither: {got}");
}

/// Give the player a perk of a kind at a value (its own made-up skill).
fn holds_perk(h: &mut Harness, world: yalain_net::ConnId, kind: u32, value: f64) {
    let skill = 9_000 + kind;
    h.server.skill_table.skills.insert(
        skill,
        yalain_world::skills::SkillDef {
            id: skill,
            perk: Some(yalain_world::skills::Perk {
                kind,
                value,
                priority: 3,
            }),
            ..yalain_world::skills::SkillDef::default()
        },
    );
    h.server
        .players
        .get_mut(&world)
        .expect("there")
        .play
        .skills
        .push(yalain_world::state::SkillState {
            skill,
            granted: 0,
            mask: 0,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
}

/// A summoned iron node's player with a stone, mining it once: the units it got and the node's
/// own (its variance taken out).
fn mined_once(h: &mut Harness, b: usize, me: u64, world: yalain_net::ConnId) -> (u32, f32) {
    let stone = give(h, world, STONE);
    let from = send_use(h, b, me, stone, 0.5);
    let (node, _) = node_made(h, b, from).expect("the node");
    let own = {
        let n = h
            .server
            .things
            .get_mut(node)
            .and_then(|t| t.node.as_mut())
            .expect("a node");
        n.variance = 0.0;
        n.units
    };
    let before = h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == ORE)
        .map_or(0, |i| i.quantity);
    send_use(h, b, me, node, mining::WORK_SECONDS + 0.5);
    let after = h.server.players[&world]
        .play
        .items
        .iter()
        .find(|i| i.template == ORE)
        .map_or(0, |i| i.quantity);
    (after - before, own)
}

/// A mining perk of a node's material adds its units to each use (Iron Miner's 3 on iron); one of
/// another material (Crystal Miner) adds nothing.
/// Behaviour: server.perks.material-miners
#[test]
fn a_material_miners_perk_adds_its_units_to_a_node_of_its_material() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    holds_perk(&mut h, world, 44, 3.0);
    let (got, own) = mined_once(&mut h, b, me, world);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = |more: f32| (own + more).round() as u32;
    assert!(
        got == units(0.0) || got == 2 * units(0.0),
        "another material's: {got}"
    );
    holds_perk(&mut h, world, 43, 3.0);
    let (got, own) = mined_once(&mut h, b, me, world);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = (own + 3.0).round() as u32;
    assert!(got == units || got == 2 * units, "Iron Miner's 3: {got}");
}

/// An effect that raises a material miner's perk (the install's Carenzi Friends: up to 10 units)
/// adds its units to each use of a node of that material, though the player holds no rank of it,
/// while it runs; once it has run out the use gives the node's own again.
/// Behaviour: server.perks.raised-by-effects
#[test]
fn an_effect_raising_a_material_miners_perk_adds_its_units_until_it_runs_out() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    yalain_testkit::raise_perk(&mut h, world, 0x6F00_7C01, 43, 10.0, 60.0);
    let (got, own) = mined_once(&mut h, b, me, world);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = |more: f32| (own + more).round() as u32;
    assert!(
        got == units(10.0) || got == 2 * units(10.0),
        "the effect's 10: {got}"
    );
    h.run_to(yalain_net::LocalTime(h.now.0 + 61.0));
    let (got, own) = mined_once(&mut h, b, me, world);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let units = own.round() as u32;
    assert!(got == units || got == 2 * units, "run out: {got}");
}

/// Prospector adds its points to the chance a use is a rich find, twice the units: at a made-up
/// 100 points every use is.
/// Behaviour: server.perks.prospector
#[test]
fn prospector_adds_its_points_to_the_chance_of_a_rich_find() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    holds_perk(&mut h, world, 29, 100.0);
    for _ in 0..3 {
        let (got, own) = mined_once(&mut h, b, me, world);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let units = own.round() as u32;
        assert_eq!(got, 2 * units, "rich");
    }
}

/// A mine a quest works, placed beside the start: a made-up barium mine of three units, and a ruby
/// mine its recipe works.
fn with_quest_mines(h: &mut Harness, quest: u32) -> (u64, u64) {
    use yalain_content::{ContentObject, ContentPack, Description, Facts, Kind};
    const BARIUM_MINE: u32 = 0x4700_18F2;
    const RUBY_MINE: u32 = 0x4700_0B3D;
    let mine = |id: u64, template: u32, x: f32| ContentObject {
        object: Some(id),
        template,
        description: Description {
            name_text: None,
            package: 0x3A0,
            look: 0x1F00_0001,
            enter_fx: 0,
            scale: None,
            name: Some((0x1C06_0003, 0x2500_0003)),
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin: [x, 241.0, -44.6],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: Kind::Static,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: Facts::default(),
        walks: None,
        gate: None,
    };
    let (barium, ruby) = (0x4002_9900_0000_0091, 0x4002_9900_0000_0092);
    h.server.content = ContentPack {
        objects: vec![mine(barium, BARIUM_MINE, 61.0), mine(ruby, RUBY_MINE, 57.0)],
        ..ContentPack::default()
    };
    let mut b = Props::default();
    b.set("Mine_Object", Prop::Word(ORE))
        .set("Mine_ObjectQuantity", Prop::Int(3))
        .set("Mine_MaxUses", Prop::Int(0))
        .set("Usage_RequiredQuest", Prop::Word(quest))
        .set("Usage_UserAnimation", Prop::Word(0x4100_014D))
        .set("Usage_UserAnimationRepeatCount", Prop::Int(3));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(BARIUM_MINE, 0x3A0, b.clone()));
    b.set("Mine_Recipe", Prop::Text("Rcp_RubyUlkas.wc".into()));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(RUBY_MINE, 0x3A0, b));
    (barium, ruby)
}

/// The quest a quest mine works, five phases, as the world's quests hold it.
fn with_mine_quest(h: &mut Harness, quest: u32) {
    h.server
        .quests
        .quests
        .push(yalain_content::quests::QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: quest,
            name: yalain_content::Words::Ref(1, 0x2500_14B4),
            description: (2, 0x2500_14B4),
            icon: 0,
            play_fx: false,
            journals: vec![(3, 0x2500_14B4); 5],
            challenge: 0,
            duration: 3600.0,
            timed_phase: 0,
            retry: 86_400.0,
            xp: 0,
            cancellable: true,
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
        });
}

/// A quest's player with it under way at its first phase.
fn quest_under_way(h: &mut Harness, world: yalain_net::ConnId, quest: u32) {
    h.server
        .players
        .get_mut(&world)
        .expect("in")
        .play
        .quests
        .push(yalain_world::state::QuestState {
            quest,
            status: yalain_world::quests::status::UNDERWAY,
            phase: 1,
            started: 0,
            updated: 0,
        });
}

/// A mine a quest works refuses a player without its quest under way; with it, the work plays
/// some seconds, then the quest moves on and the use is answered with the units extracted, the
/// material in the pack, no experience; a mine its recipe works refuses every use.
/// Behaviour: server.craft.quest-mines
#[test]
fn a_quest_mine_gives_its_material_and_moves_its_quest_on_and_a_recipe_mine_refuses() {
    use yalain_world::quests;
    let quest = 0x8000_02E5;
    let mut h = world();
    with_mine_quest(&mut h, quest);
    let (barium, ruby) = with_quest_mines(&mut h, quest);
    let (b, me, world) = in_world(&mut h, "Elara");
    let answers = |h: &Harness, from: usize| -> Vec<(u32, u32, u32)> {
        h.calls(b, from)
            .iter()
            .filter(|(f, _)| *f == USE_DONE)
            .filter_map(|(_, v)| match v.first() {
                Some(Value::Graph(g)) => {
                    let (st, fl) = g.iter().find_map(|(_, n)| match n {
                        Node::Script { slots, .. } => Some((slots[11].1, slots[17].1)),
                        _ => None,
                    })?;
                    let t = g
                        .iter()
                        .find_map(|(_, n)| match n {
                            Node::TextInfo(t) => Some(t.string_id),
                            _ => None,
                        })
                        .unwrap_or(0);
                    Some((st, fl, t))
                }
                _ => None,
            })
            .collect()
    };
    let send = |h: &mut Harness, item: u64, secs: f64| -> usize {
        let from = h.bots[b].inbox.len();
        h.bots[b].send(true, queue::WEENIE, &server_call(USE, &[use_of(item, me)]));
        let t = h.now.0 + secs;
        while h.now.0 < t {
            h.step();
        }
        from
    };
    let from = send(&mut h, barium, 1.0);
    assert_eq!(
        answers(&h, from),
        [(
            mining::quest_refusal::WRONG_QUEST,
            mining::quest_refusal::FLAGS,
            0
        )],
        "no quest under way"
    );
    quest_under_way(&mut h, world, quest);
    let from = send(&mut h, ruby, 1.0);
    assert_eq!(
        answers(&h, from),
        [(
            mining::quest_refusal::BY_RECIPE,
            mining::quest_refusal::FLAGS,
            0
        )],
        "a recipe works it"
    );
    let from = send(&mut h, barium, 7.0);
    assert!(answers(&h, from).is_empty(), "the work still under way");
    let t = h.now.0 + 1.5;
    while h.now.0 < t {
        h.step();
    }
    assert_eq!(answers(&h, from), [(0, 316, mining::EXTRACTED.0)]);
    assert_eq!(
        quests::phase_of(&h.server.players[&world].play.quests, quest),
        2,
        "the quest moved on"
    );
    let ore: u32 = h.server.players[&world]
        .play
        .items
        .iter()
        .filter(|i| i.template == ORE)
        .map(|i| i.quantity.max(1))
        .sum();
    assert_eq!(ore, 3);
}

/// A quest mine's behavior, held for its cycles, is let go about six seconds after it begins, with
/// the context it began with, for the miner and for a player who sees it, and before the use is
/// answered.
/// Behaviour: server.craft.quest-mine-let-go
#[test]
fn a_quest_mines_behavior_is_let_go_after_its_cycles() {
    let quest = 0x8000_02E5;
    let mut h = world();
    with_mine_quest(&mut h, quest);
    let (barium, _) = with_quest_mines(&mut h, quest);
    let (b, me, world) = in_world(&mut h, "Elara");
    let (c, _, other_world) = in_world(&mut h, "Torvald");
    let at = h.server.players[&world].position;
    h.server
        .players
        .get_mut(&other_world)
        .expect("there")
        .position = at;
    h.run(10);
    quest_under_way(&mut h, world, quest);
    let seen_from = h.bots[c].inbox.len();
    let from = send_use(&mut h, b, me, barium, 0.0);
    let played = |h: &Harness, bot: usize, from: usize| {
        h.world_messages(bot, from).iter().find_map(|m| match m {
            ServerMessage::PlayBehavior(e) if e.sender.id == me => {
                Some((e.action.behavior, e.action.hold_cycles, e.action.context))
            }
            _ => None,
        })
    };
    let let_go = |h: &Harness, bot: usize, from: usize| {
        h.world_messages(bot, from).iter().find_map(|m| match m {
            ServerMessage::LetGoBehavior(e) if e.sender.id == me => {
                Some((e.action.behavior, e.action.params.context))
            }
            _ => None,
        })
    };
    let (behavior, cycles, context) = played(&h, b, from).expect("the mine's behavior plays");
    assert_eq!((behavior, cycles), (0x4100_014D, 3));
    let began = h.now.0;
    while let_go(&h, b, from).is_none() && h.now.0 - began < 10.0 {
        h.step();
    }
    let after = h.now.0 - began;
    assert!(
        (5.8..=6.2).contains(&after),
        "let go {after:.2} s after it began"
    );
    assert_eq!(let_go(&h, b, from), Some((behavior, context)));
    assert!(
        use_answers(&h, b, from).is_empty(),
        "let go before the answer"
    );
    assert_eq!(
        played(&h, c, seen_from),
        Some((behavior, cycles, context)),
        "the onlooker sees it play"
    );
    assert_eq!(
        let_go(&h, c, seen_from),
        Some((behavior, context)),
        "the onlooker sees it let go"
    );
    let t = h.now.0 + 2.5;
    while h.now.0 < t {
        h.step();
    }
    assert_eq!(use_answers(&h, b, from).first().map(|a| a.0), Some(0));
}

/// A hoard's vein placed beside the start, of quantity 60 and three uses, anyone's; its id.
fn with_hoard_vein(h: &mut Harness) -> u64 {
    use yalain_content::{ContentObject, ContentPack, Description, Facts, Kind};
    let mut v = Props::default();
    v.set("Mine_Object", Prop::Word(ORE))
        .set("Mine_ObjectQuantity", Prop::Int(60))
        .set("Mine_ObjectQuantityVariance", Prop::Float(0.1))
        .set("Mine_MaxUses", Prop::Int(3))
        .set("CraftSkill", Prop::Word(IRON));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(HOARD_VEIN, 0x1BFC, v));
    h.server.content = ContentPack {
        objects: vec![ContentObject {
            object: None,
            template: HOARD_VEIN,
            description: Description {
                name_text: None,
                package: 0x1BFC,
                look: 0x1F00_0001,
                enter_fx: 0,
                scale: None,
                name: Some((0x1C06_0003, 0x2500_0003)),
                numbers: [0; 6],
                source: "authored for a test".into(),
            },
            cell: 0x0299_0109,
            origin: [59.0, 241.0, -44.6],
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
    mining::place_veins(&mut h.server);
    assert!(
        h.server.content.objects.is_empty(),
        "the vein is no longer a placed object"
    );
    h.server
        .things
        .by_id
        .values()
        .find(|t| t.template == HOARD_VEIN)
        .map(|t| t.id)
        .expect("the vein stands")
}

const HOARD_VEIN: u32 = 0x4700_12C0;

/// A vein placed in the world is anyone's: two players mine it, each use's units drawn for its
/// miner (the vein's quantity and half the miner's level in iron: 60 for one new to iron, 110 at
/// level 100); at its third use it flashes
/// and goes, and two minutes after it went a new vein stands in its place.
/// Behaviour: server.craft.veins-are-anyones-and-come-back
#[test]
fn a_placed_vein_is_mined_by_anyone_and_comes_back_where_it_stood() {
    assert!((mining::vein_units(60, 150) - 135.0).abs() < 1e-3);
    assert!((mining::vein_units(60, 0) - 60.0).abs() < 1e-3);
    let mut h = world();
    let vein = with_hoard_vein(&mut h);
    let (b, me, _) = in_world(&mut h, "Elara");
    let (c, other, other_world) = in_world(&mut h, "Torvald");
    // Torvald is an iron miner of level 100.
    let skills = &mut h
        .server
        .players
        .get_mut(&other_world)
        .expect("there")
        .play
        .craft_skills;
    match skills.iter_mut().find(|r| r.skill == IRON) {
        Some(r) => r.level = 100,
        None => skills.push(yalain_world::state::CraftSkillState {
            skill: IRON,
            level: 100,
            today: 0,
            available: 0,
        }),
    }
    let ore = |h: &Harness, who: u64| {
        h.server
            .players
            .values()
            .find(|p| p.character == who)
            .and_then(|p| p.play.items.iter().find(|i| i.template == ORE))
            .map_or(0, |i| i.quantity)
    };
    for (n, (bot, who)) in [(b, me), (c, other), (b, me)].into_iter().enumerate() {
        let before = ore(&h, who);
        let from = send_use(&mut h, bot, who, vein, mining::WORK_SECONDS + 0.5);
        assert_eq!(
            use_answers(&h, bot, from).first().map(|a| a.0),
            Some(0),
            "use {} made",
            n + 1
        );
        let units = ore(&h, who) - before;
        // Elara, new to iron: about 60 units; Torvald: 110; spread by a tenth, twice when rich.
        let around = if who == other { 110 } else { 60 };
        let within = |u: u32| u * 10 >= around * 9 - 10 && u * 10 <= around * 11 + 10;
        assert!(
            within(units) || within(units / 2),
            "{units} units for {}",
            if who == other { "Torvald" } else { "Elara" }
        );
    }
    let t = h.now.0 + mining::SPENT_SECONDS + 0.5;
    while h.now.0 < t {
        h.step();
    }
    assert!(
        h.server.things.get(vein).is_none(),
        "the spent vein is gone"
    );
    let from = h.bots[b].inbox.len();
    // 2017: back 122.3 and 123.0 s after it went.
    let went = h.now.0;
    let t = went + 118.0;
    while h.now.0 < t {
        h.step_by(1.0);
    }
    assert!(
        !h.server
            .things
            .by_id
            .values()
            .any(|t| t.template == HOARD_VEIN),
        "not back yet"
    );
    let t = went + 128.0;
    while h.now.0 < t {
        h.step_by(1.0);
    }
    let back = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.template == HOARD_VEIN)
        .expect("a new vein");
    assert_ne!(back.id, vein, "a new one");
    assert_eq!(
        back.at.map(|a| (a.cell, a.origin)),
        Some((0x0299_0109, [59.0, 241.0, -44.6])),
        "where the old one stood"
    );
    let id = back.id;
    assert!(
        h.world_messages(b, from)
            .iter()
            .any(|m| matches!(m, ServerMessage::CreateObject(o) if o.id == id)),
        "seen by the player near"
    );
}

/// The hoard's time runs out: the hoard's hidden quest given puts the Shaper's Hoard effect on
/// (and tells nothing of the quest); the vein, refused as mysterious without the quest, is mined
/// while it runs; 300 s on the effect is gone and the quest failed, untold, and the vein refuses
/// as mysterious again; ten seconds after that the player goes through portal space to the place
/// the quest's failure sends it, with no word of it.
/// Behaviour: server.craft.hoard-time-runs-out
#[test]
fn the_hoards_time_runs_out_and_its_miner_is_sent_out() {
    use yalain_content::quests::{QuestDef, QuestTable, Update};
    use yalain_world::effect_defs::{EffectDef, Kind as EffectKind, Scale};
    use yalain_world::item_use::refusal::MYSTERIOUS_USE;
    use yalain_world::quests::status;
    const MINE: u32 = 0x8000_00EF;
    const HOARD_EFFECT: u32 = 0x6F00_0DB4;
    const SEND_OUT: u32 = 0x6F00_0DBA;
    const OUTSIDE: u32 = 0x7000_0001;
    let mut h = world();
    let vein = with_hoard_vein(&mut h);
    let mut v = h
        .server
        .catalog
        .get(HOARD_VEIN)
        .expect("the vein")
        .props
        .clone();
    v.set("Usage_RequiredQuest", Prop::Word(MINE))
        .set("Usage_RequiredQuestStatus", Prop::Word(status::UNDERWAY));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(HOARD_VEIN, 0x1BFC, v));
    h.server.quests = QuestTable {
        quests: vec![QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: MINE,
            name: yalain_content::Words::Ref(0, 0),
            description: (0, 0),
            icon: 0,
            play_fx: true,
            journals: Vec::new(),
            challenge: -999,
            duration: 300.0,
            timed_phase: 0,
            retry: 0.0,
            xp: 0,
            cancellable: false,
            placed: "authored for a test".into(),
            hidden: true,
            effects: vec![
                (0x1000_0000, HOARD_EFFECT, 1.0),
                (0x4000_0000, SEND_OUT, 1.0),
            ],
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
    let def = |state, kind, seconds: f32| EffectDef {
        state,
        kind,
        duration: Scale(vec![(0.0, seconds)]),
        priority: Scale::default(),
        fx: 0,
        external_flags: 0,
        internal_flags: 0,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value: 0,
        eq_class: 0,
        name: None,
    };
    let outside = yalain_store::StoredPosition {
        cell: OUTSIDE,
        origin: [96.45, 120.76, 78.2],
        rotation: [1.0, 0.0, 0.0, 0.0],
    };
    h.server
        .effect_table
        .effects
        .insert(HOARD_EFFECT, def(HOARD_EFFECT, EffectKind::Other, 300.0));
    h.server
        .effect_table
        .effects
        .insert(SEND_OUT, def(SEND_OUT, EffectKind::Teleport(outside), 10.0));
    let (b, me, world) = in_world(&mut h, "Elara");
    let from = send_use(&mut h, b, me, vein, 0.5);
    assert_eq!(
        use_answers(&h, b, from).first().map(|a| a.0),
        Some(MYSTERIOUS_USE),
        "no quest, no mining"
    );
    let start = h.bots[b].inbox.len();
    let given = h.now.0;
    let clock = h.clock();
    yalain_world::quests::apply(
        &mut h.server,
        &mut h.net,
        world,
        MINE,
        Update::Bestow,
        0,
        clock,
    );
    let hoard_on = |h: &Harness| {
        h.server.players[&world]
            .play
            .effects
            .iter()
            .any(|e| e.state == HOARD_EFFECT)
    };
    let mine_status = |h: &Harness| {
        h.server.players[&world]
            .play
            .quests
            .iter()
            .find(|q| q.quest == MINE)
            .map(|q| q.status)
    };
    assert!(hoard_on(&h), "the Shaper's Hoard effect on");
    let from = send_use(&mut h, b, me, vein, mining::WORK_SECONDS + 0.5);
    assert_eq!(
        use_answers(&h, b, from).first().map(|a| a.0),
        Some(0),
        "mined"
    );
    h.run_to(yalain_net::LocalTime(given + 298.5));
    assert!(hoard_on(&h));
    assert_eq!(mine_status(&h), Some(status::UNDERWAY));
    h.run_to(yalain_net::LocalTime(given + 301.0));
    assert!(!hoard_on(&h), "the effect run out");
    assert_eq!(mine_status(&h), Some(status::FAILED), "the quest run out");
    let from = send_use(&mut h, b, me, vein, 0.5);
    assert_eq!(
        use_answers(&h, b, from).first().map(|a| a.0),
        Some(MYSTERIOUS_USE),
        "refused as mysterious again"
    );
    let portal_space = |h: &Harness, from: usize| {
        h.functions(b, from)
            .contains(&yalain_world::places::function::ENTER_PORTAL_SPACE)
    };
    h.run_to(yalain_net::LocalTime(given + 308.5));
    assert!(!portal_space(&h, start), "not sent out yet");
    let from = h.bots[b].inbox.len();
    h.run_to(yalain_net::LocalTime(given + 314.0));
    assert!(portal_space(&h, from), "sent out ten seconds on");
    assert_eq!(h.server.players[&world].position.cell, OUTSIDE);
    assert!(h.texts(b, from).is_empty(), "with no word of it");
    assert!(
        !h.functions(b, start)
            .contains(&yalain_world::quests::UPDATE_QUEST),
        "nothing of the quest told"
    );
}

/// A node refuses a player with no place in its pack for what it would give, and is not worn by it.
/// Behaviour: server.craft.mining-wants-a-place-in-the-pack
#[test]
fn a_node_refuses_a_player_with_no_place_in_its_pack() {
    let mut h = world();
    let (b, me, world) = in_world(&mut h, "Elara");
    give(&mut h, world, PICKAXE);
    let stone = give(&mut h, world, STONE);
    let from = send_use(&mut h, b, me, stone, 0.5);
    let (node, _) = node_made(&h, b, from).expect("the node");
    let items = &mut h.server.players.get_mut(&world).expect("there").play.items;
    for n in u32::try_from(items.len()).expect("few")..mining_room() {
        items.push(yalain_world::state::Held {
            id: 0x8130_0000_0FFF_0000 + u64::from(n),
            template: STONE,
            slot: n,
            location: 0,
            quantity: 1,
        });
    }
    let from = send_use(&mut h, b, me, node, mining::WORK_SECONDS + 0.5);
    assert_eq!(
        use_answers(&h, b, from).first().map(|a| a.0),
        Some(refusal::NO_ROOM)
    );
    assert!(!h.server.players[&world]
        .play
        .items
        .iter()
        .any(|i| i.template == ORE));
    h.server
        .players
        .get_mut(&world)
        .expect("there")
        .play
        .items
        .retain(|i| i.template != STONE);
    let from = send_use(&mut h, b, me, node, mining::WORK_SECONDS + 0.5);
    assert_eq!(use_answers(&h, b, from).first().map(|a| a.0), Some(0));
}

fn mining_room() -> u32 {
    yalain_world::inventory::PACK_ROOM
}
