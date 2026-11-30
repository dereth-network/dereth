//! Selection and examination: the selected player's vitals, profiles.

use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use auberean_script::native_object::NativeObject;
use yalain_content::Facts;
use yalain_testkit::play::server_call;
use yalain_testkit::Harness;
use yalain_world::calls::{self, Node, Value};
use yalain_world::examine::function as answered;
use yalain_world::examine::Vitals;
use yalain_world::graph::Builder;
use yalain_world::profile::{self, QuestLine};
use yalain_world::requests::function;

/// Selecting another player is answered with that player's selection information: the selected
/// object and its health and vigor, current and greatest.
/// Behaviour: server.selection.vitals-of-the-selected
#[test]
fn selecting_a_player_is_answered_with_its_vitals() {
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let (_, idb) = h.player_in_world("two", "Babyfare");
    h.run(10);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::SET_SELECTION, &[Arg::LongInt(idb)]),
    );
    let values = h
        .wait_for(a, from, |m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == answered::SELECTION_INFO => {
                c.args.as_ref().and_then(|x| calls::values(&x.0).ok())
            }
            _ => None,
        })
        .expect("answered");
    assert_eq!(
        values.get(1),
        Some(&Value::Long(idb)),
        "the selected object"
    );
    let Some(Node::Native { ty: 171, bytes }) = values[0].root() else {
        panic!("a selection's information: {values:?}")
    };
    let words: Vec<u32> = bytes
        .chunks(4)
        .map(|c| u32::from_le_bytes(c.try_into().expect("words")))
        .collect();
    assert_eq!(words, [0x4000_0001, 100, 0, 100, 100, 0, 100]);
}

/// A selected player's information carries what other players took of its health and vigor, less
/// than nothing, beside its health and vigor; at full health (its greatest having fallen) it still
/// holds it, as a minute's regaining leaves it.
/// Behaviour: server.selection.the-pk-part
#[test]
fn a_selected_players_information_carries_what_other_players_took() {
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let (_, idb) = h.player_in_world("two", "Babyfare");
    h.run(10);
    let selected = |h: &mut Harness| -> Vec<i32> {
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::SET_SELECTION, &[Arg::LongInt(idb)]),
        );
        let values = h
            .wait_for(a, from, |m| match m {
                ServerMessage::PlayerCall(c) if c.function.0 == answered::SELECTION_INFO => {
                    c.args.as_ref().and_then(|x| calls::values(&x.0).ok())
                }
                _ => None,
            })
            .expect("answered");
        let Some(Node::Native { ty: 171, bytes }) = values[0].root() else {
            panic!("a selection's information: {values:?}")
        };
        bytes
            .chunks(4)
            .map(|c| i32::from_le_bytes(c.try_into().expect("words")))
            .collect()
    };
    for p in h.server.players.values_mut().filter(|p| p.character == idb) {
        yalain_world::quals::set_int(&mut p.qualities, 258, 70);
        p.pk_lost = [23, 5];
    }
    assert_eq!(selected(&mut h)[..6], [0x4000_0001, 70, -23, 100, 100, -5]);
    for p in h.server.players.values_mut().filter(|p| p.character == idb) {
        yalain_world::quals::set_int(&mut p.qualities, 258, 100);
    }
    h.run(1200);
    assert_eq!(
        selected(&mut h)[..3],
        [0x4000_0001, 100, -23],
        "at full health"
    );
}

/// Selecting a person whose template names no health or vigor is answered with a person's own
/// numbers, so the meters under its name show full rather than empty; a template that names them
/// keeps them.
///
/// Behaviour: server.selection.a-person-with-no-vitals-of-its-own-has-30-and-130
#[test]
fn a_person_with_no_vitals_of_its_own_has_30_and_130() {
    use yalain_content::{ContentObject, ContentPack, Description, Kind};
    let mut h = Harness::new();
    let (a, id) = h.player_in_world("one", "Elara");
    let at = h
        .server
        .players
        .values()
        .find(|p| p.character == id)
        .expect("in the world")
        .position;
    let person = |object: u64, facts: Facts| ContentObject {
        object: Some(object),
        template: 0x4700_2F80,
        description: Description {
            name_text: None,
            package: 0x13A4,
            look: 0x1F00_0100,
            enter_fx: 0,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: at.cell,
        origin: [at.origin[0] + 1.0, at.origin[1], at.origin[2]],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: Kind::Npc,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts,
        walks: None,
        gate: None,
    };
    let (plain, tough) = (0x40DF_8A00_0000_001E, 0x40DF_8A00_0000_001F);
    h.server.content = ContentPack {
        objects: vec![
            person(plain, Facts::default()),
            person(
                tough,
                Facts {
                    max_health: Some(500),
                    max_vigor: Some(600),
                    ..Facts::default()
                },
            ),
        ],
        ..ContentPack::default()
    };
    let mut words_of = |who: u64| {
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::SET_SELECTION, &[Arg::LongInt(who)]),
        );
        let values = h
            .wait_for(a, from, |m| match m {
                ServerMessage::PlayerCall(c) if c.function.0 == answered::SELECTION_INFO => {
                    c.args.as_ref().and_then(|x| calls::values(&x.0).ok())
                }
                _ => None,
            })
            .expect("answered");
        let Some(Node::Native { ty: 171, bytes }) = values[0].root() else {
            panic!("a selection's information: {values:?}")
        };
        bytes
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().expect("words")))
            .collect::<Vec<u32>>()
    };
    assert_eq!(words_of(plain), [0x4000_0001, 30, 0, 30, 130, 0, 130]);
    assert_eq!(words_of(tough), [0x4000_0001, 500, 0, 500, 600, 0, 600]);
}

/// The bytes of an examination request about an object, asking for the tabs given.
fn about(object: u64, asked: u32) -> Arg {
    let mut bytes = Vec::new();
    for w in [0x4000_0002u32, 0] {
        bytes.extend(w.to_le_bytes());
    }
    bytes.extend(object.to_le_bytes());
    bytes.extend(asked.to_le_bytes());
    let mut b = Builder::new();
    b.native(154, NativeObject::Packed { ty: 154, bytes });
    Arg::Object(b.graph())
}

fn profile_nodes(h: &Harness, b: usize, from: usize) -> Vec<Vec<u8>> {
    h.world_messages(b, from)
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == profile::EXAMINATION_PROFILE => {
                let v = calls::values(&c.args?.0).ok()?;
                match v[0].root() {
                    Some(Node::Native { ty: 153, bytes }) => Some(bytes.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// Examining another player is answered with its profile: the request repeated, then its name,
/// craft title, race and sex, level, kingdom, health and vigor, kingdom points and quest rating;
/// a request to stop examining is not answered.
/// Behaviour: server.examination.player-profile
#[test]
fn examining_a_player_is_answered_with_its_profile_and_stopping_is_not_answered() {
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let (_, idb) = h.player_in_world("two", "Babyfare");
    h.run(10);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(idb, 0x203)]),
    );
    h.run(30);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "one profile");
    let bytes = &got[0];
    let request: Vec<u8> = [0x4000_0002u32, 0]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .chain(idb.to_le_bytes())
        .chain(0x203u32.to_le_bytes())
        .collect();
    assert_eq!(&bytes[..20], &request[..], "the request repeated");
    let want = profile::player(
        0x203,
        "Babyfare [M]",
        1,
        0x1000,
        1,
        None,
        Vitals {
            health: 100,
            max_health: 100,
            vigor: 100,
            max_vigor: 100,
            pk_damage: 0,
            pk_vigor_loss: 0,
        },
        0,
    );
    assert_eq!(bytes[..], want.packed(&request)[..]);
    let from = h.bots[a].inbox.len();
    let mut stop = Builder::new();
    stop.native(
        154,
        NativeObject::Packed {
            ty: 154,
            bytes: vec![0; 8],
        },
    );
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[Arg::Object(stop.graph())]),
    );
    h.run(30);
    assert!(
        profile_nodes(&h, a, from).is_empty(),
        "stopping is not answered"
    );
}

/// A placed object's requirements read as 2017's pages did, word for word from the section's head:
/// its least level, then its kingdom, then heroes alone, then its quest's line by the status its
/// gate names; a hidden quest leaves the section with no line.
/// Behaviour: server.examination.place-requirements
#[test]
fn a_placed_objects_requirements_read_as_the_recorded_pages_did() {
    const HEAD: [u32; 6] = [0x4000_0004, 0x20, 0x33BE_4035, 0x4F39_B658, 0x2500_0011, 0];
    const BRK: [u32; 2] = [0x4000_0006, 0x20];
    const TAB: [u32; 3] = [0x4000_0007, 0x20, 0];
    const LEVEL: [u32; 10] = [
        0x4000_0004,
        0x20,
        0x33BE_4035,
        0x4ED2_0478,
        0x2500_0011,
        0,
        0x4000_0001,
        0x20,
        0xBE5B_6513,
        45,
    ];
    const HERO: [u32; 6] = [0x4000_0004, 0x20, 0xBE5B_6513, 0xE9AE_E04E, 0x2500_0011, 0];
    let quest = |line: u32| {
        [
            0x4000_0004,
            0x20,
            0xBE5B_6513,
            line,
            0x2500_0011,
            1,
            0x2356_2D3A,
            9,
            0xA860_4EEC,
            0x2500_1658,
            0,
        ]
    };
    let shadow: [u32; 20] = [
        0x4000_0004,
        0x20,
        0x33BE_4035,
        0xF2F5_0D95,
        0x2500_0011,
        1,
        0x073E_ACEA,
        2,
        1,
        0x4000_0004,
        0x20,
        0xBE5B_6513,
        0x9923_CC4A,
        0x2500_0011,
        1,
        0x9D06_6C50,
        9,
        0x1260_95B3,
        0x2500_000F,
        0,
    ];
    let page = |f: yalain_content::Facts, q: Option<QuestLine>| -> Vec<u32> {
        let mut p = profile::Profile::new(0x3FF);
        assert!(profile::requirement_lines(&mut p, &f, q));
        let bytes = p.packed(&[]);
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let head = words
            .iter()
            .position(|w| *w == 0x4F39_B658)
            .expect("the section's head");
        words[head - 3..].to_vec()
    };
    let same = |got: Vec<u32>, want: Vec<u32>, what: &str| {
        assert_eq!(got[..want.len()], want[..], "{what}");
        assert_eq!(got.len(), want.len() + 1, "{what}: the page ends there");
    };
    let name = yalain_content::Words::Ref(0xA860_4EEC, 0x2500_1658);
    let hero = yalain_content::Facts {
        hero: true,
        ..yalain_content::Facts::default()
    };
    let level = yalain_content::Facts {
        min_level: Some(45),
        ..yalain_content::Facts::default()
    };
    let all = yalain_content::Facts {
        min_level: Some(45),
        kingdom: Some(1),
        hero: true,
        ..yalain_content::Facts::default()
    };
    let join = |parts: &[&[u32]]| -> Vec<u32> { parts.concat() };
    same(
        page(hero, None),
        join(&[&HEAD, &BRK, &TAB, &TAB, &HERO, &BRK]),
        "heroes alone",
    );
    same(
        page(all, None),
        join(&[
            &HEAD, &BRK, &TAB, &LEVEL, &BRK, &TAB, &shadow, &BRK, &TAB, &TAB, &HERO, &BRK,
        ]),
        "level, kingdom, heroes alone",
    );
    for (status, line) in [
        (0x3000_0000, 0x510A_7F47),
        (0x1000_0000, 0xDB7C_0ACC),
        (0x1000_0002, 0x6C86_F753),
        (yalain_content::QuestGate::HAD, 0x8D31_AAA4),
    ] {
        let said = Some(QuestLine::Named(profile::quest_line(status), name.clone()));
        same(
            page(yalain_content::Facts::default(), said),
            join(&[&HEAD, &BRK, &TAB, &quest(line), &BRK]),
            &format!("{status:x}"),
        );
    }
    same(
        page(
            level,
            Some(QuestLine::Named(
                profile::quest_line(0x1000_0000),
                name.clone(),
            )),
        ),
        join(&[
            &HEAD,
            &BRK,
            &TAB,
            &LEVEL,
            &BRK,
            &TAB,
            &quest(0xDB7C_0ACC),
            &BRK,
        ]),
        "level and quest",
    );
    same(
        page(yalain_content::Facts::default(), Some(QuestLine::Hidden)),
        join(&[&HEAD, &BRK]),
        "a hidden quest",
    );
}

/// A placed object that leads nowhere names what it keeps players out by, and one for monarchs alone
/// keeps its own lines.
/// Behaviour: server.examination.place-requirements-no-destination
#[test]
fn a_placed_object_leading_nowhere_names_its_kingdom_when_examined() {
    const SANCTUARY: u64 = 0x40CE_8C00_0000_000B;
    let mut h = Harness::new();
    let o = yalain_content::ContentObject {
        object: Some(SANCTUARY),
        template: 0x4700_1154,
        description: yalain_content::Description {
            name_text: None,
            package: 0x13C1,
            look: 0x1F00_0ED5,
            enter_fx: 0,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin: [61.0, 241.0, -44.6],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: yalain_content::Kind::Static,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: yalain_content::Facts {
            kingdom: Some(2),
            ..yalain_content::Facts::default()
        },
        walks: None,
        gate: None,
    };
    h.server.content = yalain_content::ContentPack {
        objects: vec![o],
        ..yalain_content::ContentPack::default()
    };
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(SANCTUARY, 0x3FF)]),
    );
    h.run(30);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "one profile");
    let words: Vec<u32> = got[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    assert!(words.contains(&0x4F39_B658), "the section");
    assert!(words.contains(&0xF2F5_0D95), "the kingdom's line");
    assert!(words.contains(&0x1278_95B3), "the Order, by name");
}

/// A placed object for monarchs alone says so on its requirements tab, as 2017's Allegiance Sign's
/// profile did word for word.
/// Behaviour: server.examination.monarch-only-object
#[test]
fn an_object_for_monarchs_alone_says_so_when_examined() {
    const SIGN: u64 = 0x400D_FA00_0000_0003;
    const TEMPLATE: u32 = 0x4700_11C4;
    let build = |template: u32, name: Option<(u32, u32)>| yalain_content::ContentObject {
        object: Some(SIGN),
        template,
        description: yalain_content::Description {
            name_text: None,
            package: 0x13C1,
            look: 0x1F00_0ED5,
            enter_fx: 0,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin: [61.0, 241.0, -44.6],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: yalain_content::Kind::Static,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: yalain_content::Facts {
            name,
            description: Some((0x6C45_9364, 0x2500_1E91)),
            ..yalain_content::Facts::default()
        },
        walks: None,
        gate: None,
    };
    let mut h = Harness::new();
    let mut props = yalain_content::Props::default();
    props.set("Usage_MonarchOnly", yalain_content::Prop::Bool(true));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(TEMPLATE, 0x13C1, props));
    h.server.content = yalain_content::ContentPack {
        objects: vec![build(TEMPLATE, Some((0xA860_7CEC, 0x2500_1E91)))],
        ..yalain_content::ContentPack::default()
    };
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(SIGN, 0x3FF)]),
    );
    h.run(30);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "one profile");
    let recorded: [u32; 49] = [
        0x0000_000E,
        0x4000_0004,
        0x02,
        0xBE5B_6513,
        0xA860_7CEC,
        0x2500_1E91,
        0,
        0x4000_0006,
        0x02,
        0x4000_0004,
        0x02,
        0x33BE_4035,
        0x6C45_9364,
        0x2500_1E91,
        0,
        0x4000_0006,
        0x02,
        0x4000_0006,
        0x20,
        0x4000_0004,
        0x20,
        0x33BE_4035,
        0x4F39_B658,
        0x2500_0011,
        0,
        0x4000_0006,
        0x20,
        0x4000_0007,
        0x20,
        0,
        0x4000_0004,
        0x20,
        0x33BE_4035,
        0x9D7D_54C6,
        0x2500_0011,
        0,
        0x4000_0006,
        0x20,
        0x4000_0007,
        0x20,
        0,
        0x4000_0007,
        0x20,
        0,
        0x4000_0004,
        0x20,
        0xBE5B_6513,
        0x8ADC_E384,
        0x2500_0011,
    ];
    let got: Vec<u32> = got[0][20..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    assert_eq!(got[..recorded.len()], recorded[..]);
    assert_eq!(got[recorded.len()..], [0, 0x4000_0006, 0x20, 0x22][..]);
}

/// A teaching stone of a class of its own (the Arwic vault's), its name and page given by the
/// world's rows, is examined as 2017's was word for word: its plain name, a break, its page and a
/// break, on the general tab.
/// Behaviour: server.examination.teaching-stone-of-its-own
#[test]
fn a_vault_teaching_stone_is_examined_as_2017s_was_word_for_word() {
    const STONE: u64 = 0x4085_AC00_0000_0001;
    const TABLE: u32 = 0x2500_1AAE;
    let mut h = Harness::new();
    h.server.teaching_stone_packages.insert(0x13A0);
    h.server.content = yalain_content::ContentPack {
        objects: vec![yalain_content::ContentObject {
            object: Some(STONE),
            template: 0x4700_2E4D,
            description: yalain_content::Description {
                name_text: None,
                package: 0x13A0,
                look: 0x1F00_0ED5,
                enter_fx: 0,
                scale: None,
                name: None,
                numbers: [0; 6],
                source: "authored for a test".into(),
            },
            cell: 0x0299_0109,
            origin: [61.0, 241.0, -44.6],
            rotation: [1.0, 0.0, 0.0, 0.0],
            kind: yalain_content::Kind::Static,
            label: String::new(),
            placed: "authored for a test".into(),
            destination: None,
            facts: yalain_content::Facts {
                name: Some((0xA860_7CEC, TABLE)),
                description: Some((0x6C45_9364, TABLE)),
                ..yalain_content::Facts::default()
            },
            walks: None,
            gate: None,
        }],
        ..yalain_content::ContentPack::default()
    };
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(STONE, 0x3FF)]),
    );
    h.run(30);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "one profile");
    let recorded: [u32; 23] = [
        0x4000_0002,
        0,
        0x0000_0001,
        0x4085_AC00,
        0x3FF,
        4,
        0x4000_0004,
        0x02,
        0xBE5B_6513,
        0xA860_7CEC,
        TABLE,
        0,
        0x4000_0006,
        0x02,
        0x4000_0004,
        0x02,
        0x33BE_4035,
        0x6C45_9364,
        TABLE,
        0,
        0x4000_0006,
        0x02,
        0x02,
    ];
    let got: Vec<u32> = got[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    assert_eq!(got, recorded);
}

/// A player's profile names the quest rating its completed quests have added.
/// Behaviour: server.examination.player-quest-rating
#[test]
fn examining_a_player_names_its_quest_rating() {
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let (_, idb) = h.player_in_world("two", "Babyfare");
    h.run(10);
    h.server
        .players
        .values_mut()
        .find(|p| p.character == idb)
        .expect("in the world")
        .play
        .quest_rating = 104_295;
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(idb, 0x203)]),
    );
    h.run(30);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "one profile");
    let at = got[0]
        .windows(4)
        .position(|w| w == yalain_world::profile::var::QUEST_RATING.to_le_bytes())
        .expect("the rating's variable");
    assert_eq!(
        got[0][at + 8..at + 12],
        104_295u32.to_le_bytes(),
        "its value in the line"
    );
    let shown = 104_295i32.to_le_bytes();
    assert!(
        got[0][at + 12..].windows(4).any(|w| w == shown),
        "and on its own beside it"
    );
}

/// A profile keeps its lines in tab order, only for the tabs asked for and the general ones,
/// and notes every tab any line belongs to.
/// Behaviour: server.examination.lines-by-tab
#[test]
fn a_profile_keeps_lines_in_tab_order_for_the_tabs_asked_and_notes_every_tab() {
    let f = Facts {
        min_level: Some(15),
        ..Facts::default()
    };
    let name = profile::literal("Gateway");
    let all = profile::place(
        0x3FF,
        name.clone(),
        profile::line::CANNOT_RECALL_PORTAL,
        &f,
        None,
    );
    let general = profile::place(0x203, name, profile::line::CANNOT_RECALL_PORTAL, &f, None);
    assert_eq!((all.orders, general.orders), (34, 34));
    assert!(
        general.nodes.len() < all.nodes.len(),
        "the requirements tab left out"
    );
    let orders: Vec<u32> = all
        .nodes
        .iter()
        .map(|n| match n {
            profile::Node::Int { order, .. }
            | profile::Node::Text { order, .. }
            | profile::Node::Break { order }
            | profile::Node::Tab { order, .. }
            | profile::Node::Icon { order, .. }
            | profile::Node::Image { order, .. }
            | profile::Node::Countdown { order, .. } => *order,
        })
        .collect();
    assert!(orders.windows(2).all(|w| w[0] <= w[1]), "{orders:?}");
}

/// Examining an item in the player's own pack is answered with the item's profile: its picture,
/// its name, its value, its description; a weapon's damage (from its least to its most), combat
/// delay and vigor cost on the stats tab; the races that may use it on the requirements tab. The
/// profile repeats the request.
/// Behaviour: server.examination.item-profiles-as-2017
#[test]
fn examining_an_item_in_the_pack_is_answered_with_its_profile() {
    use yalain_content::Prop;
    const BLADE: u32 = 0x4700_7001;
    let mut h = Harness::new();
    let (a, me) = h.player_in_world("one", "Elara");
    let mut props = yalain_content::Props::default();
    props
        .set("Name", Prop::Str(0xA860_7CEC, 0x2500_7001))
        .set("Description", Prop::Str(0x6C45_9364, 0x2500_7001))
        .set("Icon", Prop::Word(0x4100_7001))
        .set("Item_Value", Prop::Int(12))
        .set("Weapon_Damage", Prop::Int(9))
        .set("Weapon_Variance", Prop::Float(0.24))
        .set("Weapon_Speed", Prop::Int(70))
        .set("Weapon_VigorCost", Prop::Int(4))
        .set("Usage_RequiredRace", Prop::Word(1));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(BLADE, 0x1145, props));
    let item = h.arm(a, me, BLADE);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    let mut view = profile::ItemView::of(
        &h.server.catalog.get(BLADE).expect("made").props,
        1,
        None,
        false,
    );
    view.icon.clear();
    let mut request = Vec::new();
    for w in [0x4000_0002u32, 0] {
        request.extend(w.to_le_bytes());
    }
    request.extend(item.to_le_bytes());
    request.extend(0x3FFu32.to_le_bytes());
    let want = profile::item(0x3FF, &view);
    assert_eq!(got, vec![want.packed(&request)], "the item's profile");
    // Its lines: the picture, the name, the value, the description, the weapon's stats, the race.
    assert!(matches!(
        want.nodes[0],
        profile::Node::Image {
            picture: 0x4100_7001,
            ..
        }
    ));
    assert_eq!(want.orders, 0x2A, "general, stats and requirements");
    let damage = want.nodes.iter().find_map(|n| match n {
        profile::Node::Text { text, .. } if text.string_id == profile::item_line::DAMAGE_VALUE => {
            Some(text.variables.iter().map(|v| v.id).collect::<Vec<_>>())
        }
        _ => None,
    });
    assert!(damage.is_some(), "the damage line");
}

/// A blade examined: its maker named after its description, its durability first on the stats
/// tab, and the effect it puts on whoever wields it on the effects tab after a break, unindented
/// (a weapon's): the heading with how many, the effect's name and description from its own table,
/// and the spellcraft it is cast with; its name drawn as a made item's.
/// Behaviour: server.examination.item-maker-durability-effects
#[test]
fn an_item_names_its_maker_its_durability_and_its_effects() {
    use profile::{item_line as l, look, Node};
    use yalain_content::Prop;
    const BLADE: u32 = 0x4700_7002;
    const EFFECT_TABLE: u32 = 0x2500_7102;
    let mut h = Harness::new();
    let (a, me) = h.player_in_world("one", "Elara");
    let mut props = yalain_content::Props::default();
    props
        .set("Name", Prop::Str(l::NAME, 0x2500_7002))
        .set("Item_Value", Prop::Int(12))
        .set("Weapon_Damage", Prop::Int(9))
        .set("Item_Durability_MaxLevel", Prop::Int(50))
        .set("Item_Durability_CurrentLevel", Prop::Int(48));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(BLADE, 0x1145, props));
    h.server.item_effects.insert(
        BLADE,
        vec![profile::ItemEffect {
            when: profile::When::Equipped,
            table: EFFECT_TABLE,
            spellcraft: Some(50),
            amount: None,
            ends: None,
        }],
    );
    let item = h.arm(a, me, BLADE);
    if let Some(t) = h.server.things.get_mut(item) {
        t.crafter = Some("Ravel".into());
    }
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let mut view = profile::ItemView::of(
        &h.server.catalog.get(BLADE).expect("made").props,
        1,
        None,
        false,
    );
    view.crafter = Some("Ravel".into());
    view.effects = h.server.item_effects[&BLADE].clone();
    let p = profile::item(0x3FF, &view);
    assert_eq!(got[0][20..], p.packed(&got[0][..20])[20..], "the profile");
    let texts: Vec<(u32, u32, u32)> = p
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Text { order, look, text } => Some((*order, *look, text.string_id)),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts[1],
        (profile::GENERAL, profile::name_look::CRAFTED, l::NAME),
        "a made item's name"
    );
    let maker = texts
        .iter()
        .position(|t| t.2 == l::CRAFTED_BY)
        .expect("its maker");
    let value = texts
        .iter()
        .position(|t| t.2 == l::VALUE)
        .expect("its value");
    assert_eq!(maker, value + 2, "after the description");
    let stats: Vec<u32> = texts
        .iter()
        .filter(|t| t.0 == profile::STATS)
        .map(|t| t.2)
        .collect();
    assert_eq!(
        stats[..2],
        [l::DURABILITY, l::DURABILITY_VALUE],
        "durability first"
    );
    let effects: Vec<&Node> = p
        .nodes
        .iter()
        .filter(|n| match n {
            Node::Text { order, .. } | Node::Int { order, .. } | Node::Tab { order, .. } => {
                *order == profile::EFFECTS
            }
            Node::Break { order } => *order == profile::EFFECTS,
            _ => false,
        })
        .collect();
    assert!(matches!(effects[0], Node::Break { .. }), "after a break");
    assert!(
        matches!(effects[1], Node::Tab { count: 0, .. }),
        "unindented"
    );
    assert!(
        matches!(effects[2], Node::Text { look: look::LABEL, text, .. } if text.string_id == l::EFFECTS_WIELDED && text.variables[0].value == auberean_script::native_object::VariableValue::Word(1))
    );
    let lines: Vec<(u32, u32)> = effects
        .iter()
        .filter_map(|n| match n {
            Node::Text { text, .. } => Some((text.table, text.string_id)),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines[1..],
        [
            (0x2500_0011, l::EFFECT_NAME),
            (EFFECT_TABLE, l::DESCRIPTION),
            (0x2500_0011, l::SPELLCRAFT)
        ]
    );
    assert!(
        effects
            .iter()
            .any(|n| matches!(n, Node::Int { value: 50, .. })),
        "cast at 50"
    );
}

/// An effect's spellcraft shows unless the effect happens at once or changes qualities by the
/// same amount whatever the spellcraft; an effect the client never sees is not listed.
/// Behaviour: server.examination.item-effect-spellcraft-shown
#[test]
fn an_effects_spellcraft_shows_unless_it_happens_at_once_or_never_varies() {
    use yalain_world::effect_defs::{EffectDef, Kind, Scale};
    let def = |kind: Kind, internal: u32| EffectDef {
        state: 1,
        kind,
        duration: Scale::default(),
        priority: Scale::default(),
        fx: 0,
        external_flags: 0,
        internal_flags: internal,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value: 0,
        eq_class: 0,
        name: Some((0xA860_7CEC, 0x2500_7103)),
    };
    let numeric = |m: Vec<(f32, f32)>| Kind::Numeric {
        flags: 5,
        stats: vec![],
        magnitude: Scale(m),
    };
    let shown = |d: EffectDef| profile::EffectShown::of(&d).expect("named");
    assert!(shown(def(numeric(vec![(0.0, 40.0), (100.0, 50.0)]), 0x0140_0713)).spellcraft_shown);
    assert!(!shown(def(numeric(vec![(0.0, 2.3)]), 0x0140_2713)).spellcraft_shown);
    assert!(!shown(def(Kind::Other, 0x4140_0513)).spellcraft_shown);
    assert!(shown(def(Kind::Other, 0x0940_0783)).spellcraft_shown);
    assert!(!shown(def(Kind::Other, 0x0140_0782)).visible);
    let mut props = yalain_content::Props::default();
    props
        .set("Usage_Effect1", yalain_content::Prop::Text("Seen".into()))
        .set(
            "Usage_Effect1_Spellcraft",
            yalain_content::Prop::Float(100.0),
        )
        .set("Usage_Effect2", yalain_content::Prop::Text("Unseen".into()));
    let list = profile::item_effects(&props, &mut |n| {
        Some(shown(def(
            Kind::Other,
            if n == "Seen" {
                0x0940_0783
            } else {
                0x0140_0782
            },
        )))
    });
    assert_eq!(
        list,
        [profile::ItemEffect {
            when: profile::When::Used,
            table: 0x2500_7103,
            spellcraft: Some(100),
            amount: None,
            ends: None,
        }]
    );
}

/// While a player examines an item, the item is looked at again every 3.5 s and its profile sent
/// again only when it changed; a stop sent with the request does not end that, a stop sent later
/// does.
/// Behaviour: server.examination.looked-at-again-while-examined
#[test]
fn an_examined_item_is_sent_again_when_it_changes_until_a_later_stop() {
    use yalain_testkit::STEP;
    const STACK: u32 = 0x4700_7004;
    let mut h = Harness::new();
    let (a, me) = h.player_in_world("one", "Elara");
    let mut props = yalain_content::Props::default();
    props.set("Item_Value", yalain_content::Prop::Int(3));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(STACK, 0x1145, props));
    let item = h.arm(a, me, STACK);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let period = (yalain_world::examine::AGAIN_SECONDS / STEP).ceil() as usize + 2;
    let from = h.bots[a].inbox.len();
    // The request and a stop sent with it (the client stopping its earlier examination).
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[stop()]),
    );
    h.run(period);
    assert_eq!(
        profile_nodes(&h, a, from).len(),
        1,
        "answered, not sent again unchanged"
    );
    if let Some(t) = h.server.things.get_mut(item) {
        t.quantity = 5;
    }
    let from = h.bots[a].inbox.len();
    h.run(period);
    assert_eq!(
        profile_nodes(&h, a, from).len(),
        1,
        "sent again once it changed"
    );
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[stop()]),
    );
    h.run(2);
    if let Some(t) = h.server.things.get_mut(item) {
        t.quantity = 7;
    }
    h.run(period * 2);
    assert!(
        profile_nodes(&h, a, from).is_empty(),
        "nothing after a later stop"
    );
}

/// A request to stop examining.
fn stop() -> Arg {
    let mut b = Builder::new();
    b.native(
        154,
        NativeObject::Packed {
            ty: 154,
            bytes: vec![0; 8],
        },
    );
    Arg::Object(b.graph())
}

/// A treasure item's own least level and Arcane Lore stay with it across a logout, its profile
/// listing them under its requirements, and its holder's hero skill credits are kept.
/// Behaviour: server.world.treasure-own-kept-across-sessions
#[test]
fn a_treasure_items_own_requirements_and_the_hero_credits_are_kept_across_a_logout() {
    use auberean_protocol::login::CharacterRef;
    use auberean_protocol::ClientMessage;
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    let own = yalain_world::treasure::Own {
        min_level: Some(33),
        arcane_lore: Some(17),
        ..yalain_world::treasure::Own::default()
    };
    h.server.things.get_mut(item).expect("made").own = own;
    h.server
        .players
        .get_mut(&world)
        .expect("in")
        .play
        .hero_credits = 7;
    let before = h.bots[a].inbox.len();
    h.bots[a].send(
        false,
        queue::LOGON,
        &ClientMessage::LogOff(CharacterRef { character: me }),
    );
    assert!(h.run_until(400, |h| h.bots[a].inbox[before..]
        .iter()
        .any(|r| matches!(r.message(), Some(ServerMessage::CharacterList(_))))));
    assert!(h.server.things.get(item).is_none(), "out of the world");
    let entered = h.bots[a].inbox.len();
    h.enter_world(a, "one", me);
    assert_eq!(h.server.things.get(item).expect("back").own, own);
    let p = h.server.players.values().next().expect("back in the world");
    assert_eq!(p.play.hero_credits, 7, "the hero skill credits kept");
    let repository = h
        .world_messages(a, entered)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == 0x8212_0027 => {
                c.args.as_ref().and_then(|x| calls::values(&x.0).ok())
            }
            _ => None,
        })
        .flatten()
        .find_map(|v| match v {
            Value::Graph(g) => g.iter().find_map(|(_, n)| match n {
                Node::Script {
                    package: 0x233,
                    slots,
                } => Some(slots.iter().map(|(_, w)| *w).collect::<Vec<u32>>()),
                _ => None,
            }),
            _ => None,
        })
        .expect("the session start's skill repository");
    assert_eq!(repository[3], 7, "the session start sends them");
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let mut view = profile::ItemView::of(
        &h.server
            .catalog
            .get(yalain_testkit::TEST_ITEM)
            .expect("made")
            .props,
        1,
        None,
        false,
    );
    view.min_level = 33;
    view.arcane_lore = 17;
    let p = profile::item(0x3FF, &view);
    assert_eq!(
        got[0][20..],
        p.packed(&got[0][..20])[20..],
        "its own requirements listed"
    );
}

/// A made item kept in the pack names its maker again after its holder logs out and back in.
/// Behaviour: server.examination.item-maker-kept-across-sessions
#[test]
fn a_made_items_maker_is_named_again_after_a_logout() {
    use auberean_protocol::login::CharacterRef;
    use auberean_protocol::ClientMessage;
    use profile::{item_line as l, Node};
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    if let Some(t) = h.server.things.get_mut(item) {
        t.crafter = Some("Ravel".into());
    }
    let before = h.bots[a].inbox.len();
    h.bots[a].send(
        false,
        queue::LOGON,
        &ClientMessage::LogOff(CharacterRef { character: me }),
    );
    assert!(h.run_until(400, |h| h.bots[a].inbox[before..]
        .iter()
        .any(|r| matches!(r.message(), Some(ServerMessage::CharacterList(_))))));
    assert!(h.server.things.get(item).is_none(), "out of the world");
    h.enter_world(a, "one", me);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let mut view = profile::ItemView::of(
        &h.server
            .catalog
            .get(yalain_testkit::TEST_ITEM)
            .expect("made")
            .props,
        1,
        None,
        false,
    );
    view.crafter = Some("Ravel".into());
    let p = profile::item(0x3FF, &view);
    assert!(
        p.nodes
            .iter()
            .any(|n| matches!(n, Node::Text { text, .. } if text.string_id == l::CRAFTED_BY)),
        "the expected profile names a maker"
    );
    assert_eq!(
        got[0][20..],
        p.packed(&got[0][..20])[20..],
        "its maker named"
    );
}

/// An item its template or its class makes destroyed on use (a key, a potion) says so on its
/// requirements tab; one that wears by its uses (a forager's food, anything with durability) does
/// not, as its wear spends it.
/// Behaviour: server.examination.destroyed-on-use-by-kind
#[test]
fn a_potions_profile_says_it_is_destroyed_on_use_and_a_worn_items_does_not() {
    use profile::{item_line as l, Node};
    use yalain_content::Prop;
    let rows = yalain_testkit::test_item_rows();
    let spends = |t: u32, p: &yalain_content::Props| yalain_world::item_use::spends(&rows, t, p);
    let mut destroyed = yalain_content::Props::default();
    destroyed.set("Item_IsDestroyOnUse", Prop::Bool(true));
    assert!(spends(0x4700_7001, &destroyed));
    let mut worn = destroyed.clone();
    worn.set("Item_Durability_MaxLevel", Prop::Int(5));
    assert!(!spends(0x4700_7001, &worn), "it wears");
    assert!(
        !spends(yalain_testkit::FOOD, &destroyed),
        "the forager's food wears"
    );

    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    if let Some(t) = h
        .server
        .catalog
        .templates
        .get_mut(&yalain_testkit::TEST_ITEM)
    {
        t.props.set("Item_IsDestroyOnUse", Prop::Bool(true));
    }
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let mut view = profile::ItemView::of(
        &h.server
            .catalog
            .get(yalain_testkit::TEST_ITEM)
            .expect("made")
            .props,
        1,
        None,
        false,
    );
    view.destroyed_on_use = true;
    let p = profile::item(0x3FF, &view);
    assert!(
        p.nodes
            .iter()
            .any(|n| matches!(n, Node::Text { text, .. } if text.string_id == l::DESTROYED_ON_USE)),
        "the expected profile says so"
    );
    assert_eq!(
        got[0][20..],
        p.packed(&got[0][..20])[20..],
        "destroyed on use"
    );
}

/// An item that takes a skill and Arcane Lore says so under its requirements: "Must have skills:"
/// and each skill by its own name, then the Arcane Lore needed.
/// Behaviour: server.examination.skills-needed-listed
#[test]
fn an_item_lists_the_skills_and_arcane_lore_it_takes() {
    use profile::{item_line as l, Node};
    use yalain_content::Prop;
    const HAMMER: u32 = 0x4700_7201;
    const SKILL: u32 = 731;
    let mut h = Harness::new();
    let (a, me) = h.player_in_world("one", "Elara");
    h.server.skill_table.skills.insert(
        SKILL,
        yalain_world::skills::SkillDef {
            id: SKILL,
            name: (0xA860_7CEC, 0x2500_0566),
            ..Default::default()
        },
    );
    let mut props = yalain_content::Props::default();
    props
        .set("Item_Value", Prop::Int(3))
        .set("Usage_RequiredSkill1", Prop::Word(SKILL))
        .set("Usage_RequiredArcaneLore", Prop::Int(40));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(HAMMER, 0x200, props));
    let item = h.arm(a, me, HAMMER);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let mut view = profile::ItemView::of(
        &h.server.catalog.get(HAMMER).expect("made").props,
        1,
        None,
        false,
    );
    assert_eq!(view.arcane_lore, 40, "the Arcane Lore from its template");
    view.skills = vec![profile::string(0x2500_0566, 0xA860_7CEC)];
    let p = profile::item(0x3FF, &view);
    let texts: Vec<u32> = p
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Text { order, text, .. } if *order == profile::REQUIREMENTS => {
                Some(text.string_id)
            }
            _ => None,
        })
        .collect();
    let at = texts
        .iter()
        .position(|t| *t == l::SKILLS_NEEDED)
        .expect("skills");
    assert_eq!(texts[at + 1], 0xA860_7CEC, "the skill by its name");
    assert_eq!(texts[at + 2], l::ARCANE_LORE, "then the Arcane Lore");
    // The layout: the label, a break, each skill twice indented and broken.
    let shape: Vec<&str> = p
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Text { order, .. } if *order == profile::REQUIREMENTS => Some("text"),
            Node::Int { order, .. } if *order == profile::REQUIREMENTS => Some("int"),
            Node::Break { order } if *order == profile::REQUIREMENTS => Some("break"),
            Node::Tab { order, .. } if *order == profile::REQUIREMENTS => Some("tab"),
            _ => None,
        })
        .collect();
    let end = shape.len();
    assert_eq!(
        shape[end - 11..],
        ["tab", "text", "break", "tab", "tab", "text", "break", "tab", "text", "int", "break"],
        "skills, then the Arcane Lore"
    );
    assert_eq!(got[0][20..], p.packed(&got[0][..20])[20..], "as built");
}

/// An inscribed item's profile ends with who wrote on it and the words, on their own tab; one asked
/// without that tab leaves them out and still notes the tab.
/// Behaviour: server.examination.an-inscription-is-shown
#[test]
fn an_inscribed_item_shows_who_wrote_it_and_the_words_when_examined() {
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("a player");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    h.server.things.get_mut(item).expect("made").inscription =
        Some(("Sharp".to_owned(), "Elara [F]".to_owned()));
    h.run(2);
    let ask = |h: &mut Harness, asked: u32| {
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(item, asked)]),
        );
        h.run(10);
        profile_nodes(h, a, from).pop().expect("answered")
    };
    let mut lines = profile::Profile::new(0x3FF);
    profile::inscription_lines(&mut lines, "Sharp", "Elara [F]");
    let lines = lines.packed(&[]);
    let want = &lines[4..lines.len() - 4];
    let all = ask(&mut h, 0x3FF);
    assert!(
        all[..all.len() - 4].ends_with(want),
        "the profile ends with the lines"
    );
    assert_ne!(
        u32::from_le_bytes(all[all.len() - 4..].try_into().expect("a word")) & 0x80,
        0
    );
    let without = ask(&mut h, 0x203);
    assert!(
        !without.windows(want.len()).any(|w| w == want),
        "not asked for"
    );
    assert_ne!(
        u32::from_le_bytes(without[without.len() - 4..].try_into().expect("a word")) & 0x80,
        0,
        "the tab is still noted"
    );
}

/// An item in another player's pack answers no examination until the other side knows of it, as
/// an offer in a trade makes it known.
/// Behaviour: server.selection.examining-what-another-holds
#[test]
fn an_item_in_another_players_pack_answers_only_once_offered() {
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, ida) = h.player_in_world("one", "Elara");
    let (b, idb) = h.player_in_world("two", "Birch");
    let world_of = |h: &Harness, id: u64| {
        *h.server
            .players
            .iter()
            .find(|(_, p)| p.character == id)
            .expect("in the world")
            .0
    };
    let (owner, viewer) = (world_of(&h, ida), world_of(&h, idb));
    let mut at = h.server.players[&owner].position;
    at.origin[0] += 1.0;
    h.server.players.get_mut(&viewer).expect("in").position = at;
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        owner,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    h.run(2);
    let ask = |h: &mut Harness| {
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
        );
        h.run(10);
        profile_nodes(h, b, from).len()
    };
    assert_eq!(ask(&mut h), 0, "a stranger's pack");
    use yalain_world::trade::function as trade;
    h.ask(a, trade::OPEN, &[Arg::LongInt(idb)], 10);
    h.ask(b, trade::OPEN, &[Arg::LongInt(ida)], 10);
    h.ask(a, trade::OFFER, &[Arg::Int(1), Arg::LongInt(item)], 10);
    assert_eq!(ask(&mut h), 1, "offered to it");
}

/// A dyed item's profile shows its icon with what its dye gives it through its appearance table,
/// and a potion's its color through the potions' table.
/// Behaviour: server.examination.an-items-icon-takes-its-appearance
#[test]
fn a_dyed_items_icon_takes_its_dyes_color() {
    const TABLE: u32 = 0x2000_7001;
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    h.server.catalog.icons.insert(
        yalain_testkit::TEST_ITEM,
        vec![
            [1000, 0x4100_0001, 0xFFFF_FFFF],
            [2000, 0x4100_0002, 0xFFFF_FFFF],
        ],
    );
    let steps = |key: u32| {
        vec![yalain_content::IconTable {
            keys: vec![(
                key,
                vec![
                    (0.0, vec![[2000, 0, 0xFF00_0001]]),
                    (0.1, vec![[2000, 0, 0xFF00_0002]]),
                    (0.2, vec![[2000, 0, 0xFF00_0003]]),
                ],
            )],
        }]
    };
    let (potions, key) = yalain_world::inventory::POTION_COLOR;
    h.server.catalog.icon_tables.insert(TABLE, steps(2));
    h.server.catalog.icon_tables.insert(potions, steps(key));
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("a player");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    h.server.things.get_mut(item).expect("made").own.dye = Some((TABLE, 0.15));
    h.run(2);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    let t = h.server.things.get(item).expect("held");
    let icon = yalain_world::inventory::icon_of(&h.server, t);
    assert_eq!(
        icon,
        [
            [1000, 0x4100_0001, 0xFFFF_FFFF],
            [2000, 0x4100_0002, 0xFF00_0002]
        ],
        "the color of the step its dye falls in"
    );
    let mut view = profile::ItemView::of(
        &h.server
            .catalog
            .get(yalain_testkit::TEST_ITEM)
            .expect("made")
            .props,
        1,
        None,
        false,
    );
    view.icon = icon;
    let mut request = Vec::new();
    for w in [0x4000_0002u32, 0] {
        request.extend(w.to_le_bytes());
    }
    request.extend(item.to_le_bytes());
    request.extend(0x3FFu32.to_le_bytes());
    assert_eq!(got, vec![profile::item(0x3FF, &view).packed(&request)]);
    let t = h.server.things.get_mut(item).expect("held");
    t.own.dye = None;
    t.own.effect = Some(yalain_world::treasure::OwnEffect {
        state: 0,
        spellcraft: 0.0,
        table: 0,
        color: 0.25,
    });
    let t = h.server.things.get(item).expect("held");
    assert_eq!(
        yalain_world::inventory::icon_of(&h.server, t)[1],
        [2000, 0x4100_0002, 0xFF00_0003]
    );
}

/// A shield no one made shows its template's numbers as a shield's: its rating leading, the delay
/// it wears with, and its effects when wielded indented once, under no heading of armor or weapons.
/// Behaviour: server.examination.a-plain-shield-shows-shield-stats
#[test]
fn a_plain_shield_shows_shield_stats_from_its_template() {
    use profile::{item_line as l, ItemEffect, ItemView, Node, When};
    use yalain_content::Prop;
    let mut props = yalain_content::Props::default();
    props.set("Item_ArmorLevel", Prop::Int(69));
    props.set("Weapon_Damage", Prop::Int(142));
    props.set("Weapon_Variance", Prop::Float(0.21));
    props.set("Weapon_Speed", Prop::Int(15));
    props.set("Weapon_VigorCost", Prop::Int(15));
    let mut view = ItemView::of(&props, 1, None, true);
    assert_eq!(view.shield, Some(69));
    assert_eq!(view.armor, None);
    assert_eq!(view.weapon, Some((142, 0.21, 0, 15)), "no delay of its own");
    props.set("Item_CombatDelay", Prop::Int(10));
    assert_eq!(
        ItemView::of(&props, 1, None, true).weapon.map(|w| w.2),
        Some(10)
    );

    view.effects.push(ItemEffect {
        when: When::Equipped,
        table: 1,
        spellcraft: None,
        amount: None,
        ends: None,
    });
    let nodes = profile::item(0x3FF, &view).nodes;
    let line = |id: u32| {
        nodes
            .iter()
            .position(|n| matches!(n, Node::Text { text, .. } if text.string_id == id))
    };
    assert!(line(l::SHIELD_STATS).is_some());
    assert_eq!(line(l::ARMOR_STATS), None);
    assert_eq!(line(l::WEAPON_STATS), None);
    let rating = line(l::SHIELD_RATING).expect("its rating");
    assert!(matches!(nodes[rating + 1], Node::Int { value: 69, .. }));
    assert!(rating < line(l::DAMAGE).expect("its damage"), "it leads");
    let heading = line(l::EFFECTS_WIELDED).expect("its effects");
    assert!(matches!(nodes[heading - 1], Node::Tab { count: 1, .. }));
}

/// A shield no one made is told by its class, whatever its template holds: one whose template has
/// only a rating and a delay, as a store sells it or a quest gives it, shows under Shield Stats with
/// its rating leading, its delay, and a damage line and vigor cost of none; the same template of
/// another class shows as armor.
/// Behaviour: server.examination.a-shield-by-its-class
#[test]
fn a_plain_shield_whose_template_holds_no_damage_shows_as_a_shield() {
    use profile::{item_line as l, ItemView};
    const BUCKLER: u32 = 0x4700_7006;
    const HELM: u32 = 0x4700_7007;
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("a player");
    let mut props = yalain_content::Props::default();
    props
        .set("Item_ArmorLevel", yalain_content::Prop::Int(20))
        .set("Item_CombatDelay", yalain_content::Prop::Int(6))
        .set(
            "Item_ValidInventoryLocations",
            yalain_content::Prop::Word(0x80),
        );
    h.server
        .catalog
        .insert(yalain_testkit::test_template(BUCKLER, 0x201, props.clone()));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(HELM, 0x202, props.clone()));
    h.server.treasure.shields.insert(0x201);
    let mut request = Vec::new();
    for w in [0x4000_0002u32, 0] {
        request.extend(w.to_le_bytes());
    }
    let mut examined = |template: u32| {
        let item = yalain_world::inventory::give(&mut h.server, &mut h.net, world, template, 1)
            .expect("given");
        h.run(2);
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
        );
        h.run(10);
        let got = profile_nodes(&h, a, from);
        assert_eq!(got.len(), 1, "answered once");
        let mut asked = request.clone();
        asked.extend(item.to_le_bytes());
        asked.extend(0x3FFu32.to_le_bytes());
        (got[0].clone(), asked)
    };
    let (shield, asked) = examined(BUCKLER);
    let has = |bytes: &[u8], id: u32| bytes.windows(4).any(|w| w == id.to_le_bytes());
    assert!(has(&shield, l::SHIELD_STATS) && has(&shield, l::SHIELD_RATING));
    assert!(!has(&shield, l::ARMOR_STATS) && !has(&shield, l::ARMOR_RATING));
    // Built by hand from the armor it would be: a shield's lines in place of armor's.
    let view = ItemView {
        shield: Some(20),
        weapon: Some((0, 0.0, 6, 0)),
        armor: None,
        ..ItemView::of(&props, 1, None, false)
    };
    assert_eq!(shield, profile::item(0x3FF, &view).packed(&asked));
    let (armor, _) = examined(HELM);
    assert!(has(&armor, l::ARMOR_STATS) && !has(&armor, l::SHIELD_STATS));
}

/// A stack with a value of its own shows what all its pieces are worth, as a sale of it pays.
/// Behaviour: server.inventory.a-stack-pays-for-each-piece
#[test]
fn a_stack_with_its_own_value_shows_the_value_of_all_its_pieces() {
    const STACK: u32 = 0x4700_7002;
    let mut h = Harness::new();
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("a player");
    let mut props = yalain_content::Props::default();
    props.set("Item_MaxStackSize", yalain_content::Prop::Int(1000));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(STACK, 0x200, props));
    let item =
        yalain_world::inventory::give(&mut h.server, &mut h.net, world, STACK, 3).expect("given");
    h.server.things.get_mut(item).expect("made").value = 40;
    h.run(2);
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    let view = profile::ItemView::of(
        &h.server.catalog.get(STACK).expect("made").props,
        3,
        Some(120),
        false,
    );
    let mut request = Vec::new();
    for w in [0x4000_0002u32, 0] {
        request.extend(w.to_le_bytes());
    }
    request.extend(item.to_le_bytes());
    request.extend(0x3FFu32.to_le_bytes());
    assert_eq!(got, vec![profile::item(0x3FF, &view).packed(&request)]);
}

/// A treasure item keeps the value it was drawn across a logout: it is still named and valued as
/// one on its next entry.
/// Behaviour: server.world.treasure-value-kept-across-sessions
#[test]
fn a_treasure_items_drawn_value_is_kept_across_a_logout() {
    use auberean_protocol::login::CharacterRef;
    use auberean_protocol::ClientMessage;
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    h.server.things.get_mut(item).expect("made").value = 77;
    let shown = yalain_world::inventory::item_create(h.server.things.get(item).expect("made"));
    let before = h.bots[a].inbox.len();
    h.bots[a].send(
        false,
        queue::LOGON,
        &ClientMessage::LogOff(CharacterRef { character: me }),
    );
    assert!(h.run_until(400, |h| h.bots[a].inbox[before..]
        .iter()
        .any(|r| matches!(r.message(), Some(ServerMessage::CharacterList(_))))));
    h.enter_world(a, "one", me);
    let t = h.server.things.get(item).expect("back in the world");
    assert_eq!(t.value, 77, "the value it was drawn");
    assert_eq!(
        yalain_world::inventory::item_create(t).weenie,
        shown.weenie,
        "named and valued as before"
    );
}

/// What a recipe's item level gave an item, its value and its permanent effects are kept across a
/// logout, its name still its level's.
/// Behaviour: server.craft.made-item-kept
#[test]
fn a_made_items_own_numbers_are_kept_across_a_logout() {
    use auberean_protocol::login::CharacterRef;
    use auberean_protocol::ClientMessage;
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    let made = yalain_world::made::Made {
        prefix: yalain_world::made::prefix(20),
        value: 7,
        damage: Some((110, 0.2)),
        delay: Some(13),
        vigor: Some(5),
        slots: 2,
        harmonic: true,
        damage_changed: true,
        durability: Some(200),
        tool_yield: Some(25),
        craft_needed: Some(60),
        ..yalain_world::made::Made::default()
    };
    let drawn = yalain_world::treasure::Look {
        table: 0x2000_0122,
        values: [(2, 0.31), (14, 0.02), (0, 0.0)],
    };
    {
        let t = h.server.things.get_mut(item).expect("made");
        t.own.made = Some(made);
        t.own.min_level = Some(20);
        t.value = 7;
        t.enchantments = vec![(0x6F00_0F2B, 20.0)];
        t.own.dye = Some((0x2000_036A, 0.573));
        t.own.look = Some(drawn);
        t.own.suffix = Some(0x2500_1292);
    }
    let before = h.bots[a].inbox.len();
    h.bots[a].send(
        false,
        queue::LOGON,
        &ClientMessage::LogOff(CharacterRef { character: me }),
    );
    assert!(h.run_until(400, |h| h.bots[a].inbox[before..]
        .iter()
        .any(|r| matches!(r.message(), Some(ServerMessage::CharacterList(_))))));
    h.enter_world(a, "one", me);
    let t = h.server.things.get(item).expect("back in the world");
    assert_eq!(t.own.made, Some(made));
    assert_eq!(t.own.min_level, Some(20));
    assert_eq!(t.value, 7);
    assert_eq!(t.enchantments, vec![(0x6F00_0F2B, 20.0)]);
    assert_eq!(t.own.dye, Some((0x2000_036A, 0.573)));
    assert_eq!(t.own.look, Some(drawn));
    assert_eq!(t.own.suffix, Some(0x2500_1292));
}

/// A treasure item with an enchantment is named for it: in the name it is made with and in its
/// profile, the suffix in the effect's own table with the item's name inside it; a piece of jewelry
/// has no word before it.
/// Behaviour: server.loot.treasure-named-for-an-enchantment
#[test]
fn a_treasure_item_is_named_for_its_enchantment_in_its_create_and_its_profile() {
    use yalain_world::inventory::{
        item_create, jewelry_name, treasure_item_name, treasure_name, treasure_word_name,
    };
    const NAME: (u32, u32) = (0x1234_5678, 0x2500_0777);
    const TABLE: u32 = 0x2500_1292;
    let mut h = Harness::new();
    h.server.catalog = yalain_testkit::test_catalog();
    let (a, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let item = yalain_world::inventory::give(
        &mut h.server,
        &mut h.net,
        world,
        yalain_testkit::TEST_ITEM,
        1,
    )
    .expect("given");
    let shape = |h: &mut Harness, made: bool, suffix: Option<u32>| {
        let t = h.server.things.get_mut(item).expect("made");
        t.facts.name = Some(NAME);
        t.value = 7;
        t.own.made = made.then(yalain_world::made::Made::default);
        t.own.suffix = suffix;
        item_create(h.server.things.get(item).expect("made"))
            .weenie
            .name
    };
    assert_eq!(shape(&mut h, true, None), treasure_item_name(NAME, None));
    assert_eq!(
        shape(&mut h, false, Some(TABLE)),
        jewelry_name(NAME, Some(TABLE))
    );
    let named = shape(&mut h, true, Some(TABLE));
    assert_eq!(named, treasure_item_name(NAME, Some(TABLE)));
    let suffix = named
        .variables
        .iter()
        .find(|v| v.id == treasure_name::SUFFIX)
        .expect("a suffix");
    let auberean_protocol::text::VariableValue::Nested(suffix) = &suffix.value else {
        panic!("a nested string");
    };
    assert_eq!(
        (suffix.string_id, suffix.table_id),
        (treasure_name::EFFECT_SUFFIX, TABLE)
    );
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    assert_eq!(got.len(), 1, "answered once");
    let has = |id: u32| got[0].windows(4).any(|w| w == id.to_le_bytes());
    assert!(has(treasure_name::EFFECT_SUFFIX) && has(TABLE), "named");
    assert!(has(treasure_name::PREFIX_TEXT.0), "with treasure's word");
    // A word it drew, in its create and its profile; none at all with nothing of its own.
    const STEADY: u32 = 0xEF4F_89B9;
    let t = h.server.things.get_mut(item).expect("made");
    t.own.made = Some(yalain_world::made::Made {
        prefix: STEADY,
        ..yalain_world::made::Made::default()
    });
    assert_eq!(
        item_create(h.server.things.get(item).expect("made"))
            .weenie
            .name,
        treasure_word_name(NAME, Some(TABLE), STEADY)
    );
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
    );
    h.run(10);
    let got = profile_nodes(&h, a, from);
    let has = |id: u32| got[0].windows(4).any(|w| w == id.to_le_bytes());
    assert!(has(STEADY) && has(TABLE), "its word and its suffix");
    assert!(!has(treasure_name::PREFIX_TEXT.0));
    assert_eq!(shape(&mut h, false, None), jewelry_name(NAME, None));
}

/// A person, or an object, a world gave a name of its own is examined under that name, as it is
/// shown over its head; the template's stays for the rest.
/// Behaviour: server.examination.a-rows-own-name
#[test]
fn a_row_with_a_name_of_its_own_is_examined_under_it() {
    use yalain_content::{ContentObject, ContentPack, Description, Facts, Kind};

    const PERSON: u64 = 0x40DF_8A00_0000_0021;
    const OTHER: u64 = 0x40DF_8A00_0000_0022;
    let template_name = (0x1111_2222, 0x2500_1E91);
    let row = |object: u64, kind: Kind, name_text: Option<&str>| ContentObject {
        object: Some(object),
        template: 0x4700_2F80,
        description: Description {
            name_text: name_text.map(str::to_owned),
            package: 0x13A4,
            look: 0x1F00_0100,
            enter_fx: 0,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin: [61.0, 241.0, -44.6],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts: Facts {
            name: Some(template_name),
            ..Facts::default()
        },
        walks: None,
        gate: None,
    };
    let mut h = Harness::new();
    h.server.content = ContentPack {
        objects: vec![
            row(PERSON, Kind::Npc, Some("Old Tom")),
            row(OTHER, Kind::Npc, None),
        ],
        ..ContentPack::default()
    };
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let says = |h: &mut Harness, object: u64| {
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(object, 0x3FF)]),
        );
        h.run(30);
        profile_nodes(h, a, from).concat()
    };
    // What follows the request repeated is the profile of a person of that name.
    let of_name = |name| profile::npc(0, name, &Facts::default()).packed(&[]);
    let own = says(&mut h, PERSON);
    assert!(own.ends_with(&of_name(profile::literal("Old Tom"))));
    let plain = says(&mut h, OTHER);
    assert!(plain.ends_with(&of_name(profile::string(template_name.1, template_name.0))));
}

/// However often a player asks to examine, one look waits for it: what the world keeps for it does
/// not grow with what it asks, and the newest asked is the one looked at.
/// Behaviour: server.examination.one-look-waits
#[test]
fn asking_to_examine_again_and_again_leaves_one_look_waiting() {
    use yalain_testkit::STEP;
    const STACK: u32 = 0x4700_7A01;
    let mut h = Harness::new();
    let (a, me) = h.player_in_world("one", "Elara");
    let mut props = yalain_content::Props::default();
    props.set("Item_Value", yalain_content::Prop::Int(3));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(STACK, 0x1145, props));
    let item = h.arm(a, me, STACK);
    for _ in 0..50 {
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(item, 0x3FF)]),
        );
    }
    h.run(5);
    let waiting = h
        .server
        .timers
        .iter()
        .filter(|(_, t)| matches!(t, yalain_world::Timer::Examine { .. }))
        .count();
    assert_eq!(waiting, 1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let period = (yalain_world::examine::AGAIN_SECONDS / STEP).ceil() as usize + 2;
    if let Some(t) = h.server.things.get_mut(item) {
        t.quantity = 5;
    }
    let from = h.bots[a].inbox.len();
    h.run(period);
    assert_eq!(profile_nodes(&h, a, from).len(), 1, "looked at again");
}

/// A placed static object of the test hall, its id ending in `n`: its template, its package, the
/// name its row gives it, its facts.
fn placed(
    n: u64,
    template: u32,
    package: u32,
    row_name: Option<(u32, u32)>,
    facts: Facts,
) -> yalain_content::ContentObject {
    yalain_content::ContentObject {
        object: Some(0x400D_FA00_0000_0100 | n),
        template,
        description: yalain_content::Description {
            name_text: None,
            package,
            look: 0x1F00_0ED5,
            enter_fx: 0,
            scale: None,
            name: row_name,
            numbers: [0; 6],
            source: "authored for a test".into(),
        },
        cell: 0x0299_0109,
        origin: [61.0, 241.0, -44.6],
        rotation: [1.0, 0.0, 0.0, 0.0],
        kind: yalain_content::Kind::Static,
        label: String::new(),
        placed: "authored for a test".into(),
        destination: None,
        facts,
        walks: None,
        gate: None,
    }
}

/// The words of each object's general tab as one player examines them, after the request.
fn general_words(h: &mut Harness, objects: &[u64]) -> Vec<Vec<u32>> {
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let mut out = Vec::new();
    for &o in objects {
        let from = h.bots[a].inbox.len();
        h.bots[a].send(
            true,
            queue::WEENIE,
            &server_call(function::EXAMINE, &[about(o, 0x0A)]),
        );
        h.run(30);
        let got = profile_nodes(h, a, from);
        let words = got
            .last()
            .map(|p| {
                p[20..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_le_bytes(*c))
                    .collect()
            })
            .unwrap_or_default();
        out.push(words);
    }
    out
}

const DOOR_PACKAGE: u32 = 0x0EB2;
const SIGN_PACKAGE: u32 = 0x13C1;
const NAME: (u32, u32) = (0xA860_7CEC, 0x2500_0105);
const PAGE: (u32, u32) = (0x6C45_9364, 0x2500_0105);

/// A placed object's name on its page is plain, as its template or its qualities record names it,
/// except a door's or a lifestone's whose entities name it nothing (its script names it): that
/// one is composed as an item's name. A door its entities name, or one its row names from another
/// table, is plain too (2017: every examination of 89 other kinds plain; 618 of 620 of the door
/// and lifestone kinds named by their scripts composed).
/// Behaviour: server.examination.placed-names-as-2017
#[test]
fn a_placed_objects_name_is_plain_unless_a_door_or_lifestones_script_composes_it() {
    let mut h = Harness::new();
    h.server
        .doors
        .packages
        .insert(DOOR_PACKAGE, yalain_world::usable::doors::Kind::Plain);
    let by_record = Facts {
        name: Some(NAME),
        description: Some(PAGE),
        entities_unnamed: true,
        ..Facts::default()
    };
    let by_entities = Facts {
        entities_unnamed: false,
        ..by_record
    };
    let other_row = (0xDFC3_B28E, 0x2500_1E5C);
    h.server.content = yalain_content::ContentPack {
        objects: vec![
            placed(1, 0x4700_1BB7, SIGN_PACKAGE, None, by_record),
            placed(2, 0x4700_0FCE, DOOR_PACKAGE, None, by_record),
            placed(3, 0x4700_0FCE, DOOR_PACKAGE, Some(NAME), by_record),
            placed(4, 0x4700_0FC1, DOOR_PACKAGE, None, by_entities),
            placed(5, 0x4700_0FCE, DOOR_PACKAGE, Some(other_row), by_record),
        ],
        ..yalain_content::ContentPack::default()
    };
    let ids: Vec<u64> = (1..=5).map(|n| 0x400D_FA00_0000_0100 | n).collect();
    let got = general_words(&mut h, &ids);
    // The first line: a text (its kind and tab), its look, the string and its table.
    let first = |w: &Vec<u32>| (w.get(4).copied(), w.get(5).copied());
    let composed = (
        Some(profile::line::ITEM_NAME),
        Some(profile::line::ITEM_NAMES),
    );
    assert_eq!(
        first(&got[0]),
        (Some(NAME.0), Some(NAME.1)),
        "a sign: plain"
    );
    assert_eq!(first(&got[1]), composed, "a door its script names");
    assert_eq!(first(&got[2]), composed, "its row giving the same name");
    assert_eq!(
        first(&got[3]),
        (Some(NAME.0), Some(NAME.1)),
        "a door its entities name"
    );
    assert_eq!(
        first(&got[4]),
        (Some(other_row.0), Some(other_row.1)),
        "a door its row names from another table"
    );
}

/// The lines a door's or a chest's page ends with, after its page and its break (the answer's
/// last word, the tabs it holds, left off).
fn page_end(words: &[u32]) -> Vec<u32> {
    let page = words.iter().position(|w| *w == PAGE.0).expect("the page");
    words[page + 5..words.len() - 1].to_vec()
}

/// A door's page says its lock after its description: "Lock Status:" and "No lock", "Locked" or
/// "Unlocked" (its key has opened it since it last closed), then two breaks on the stats tab. A
/// chest's says its contents are unknown and its lock: none for a template with no lock, locked,
/// or unlocked once its key has unlocked it (2017: every examination of a door and of a chest).
/// Behaviour: server.examination.lock-status-as-2017
#[test]
fn a_doors_page_says_its_lock_and_a_chests_its_contents_and_lock() {
    use yalain_content::{Lock, Prop, Props};
    use yalain_world::profile::line;
    const CHEST_PACKAGE: u32 = 0x0EA3;
    const CHEST: u32 = 0x4700_0F2E;
    const OPEN_CHEST: u32 = 0x4700_0F2F;
    const PLAIN_CHEST: u32 = 0x4700_1867;
    let mut h = Harness::new();
    h.server
        .doors
        .packages
        .insert(DOOR_PACKAGE, yalain_world::usable::doors::Kind::Plain);
    h.server.chests.packages.insert(CHEST_PACKAGE);
    for (t, lockable, locked) in [
        (CHEST, true, true),
        (OPEN_CHEST, true, false),
        (PLAIN_CHEST, false, false),
    ] {
        let mut p = Props::default();
        p.set("Lock_Lockable", Prop::Bool(lockable));
        p.set("Lock_IsLocked", Prop::Bool(locked));
        h.server
            .catalog
            .insert(yalain_testkit::test_template(t, CHEST_PACKAGE, p));
    }
    let f = Facts {
        name: Some(NAME),
        description: Some(PAGE),
        ..Facts::default()
    };
    h.server.content = yalain_content::ContentPack {
        objects: vec![
            placed(1, 0x4700_0FC1, DOOR_PACKAGE, None, f),
            placed(2, 0x4700_0FC1, DOOR_PACKAGE, None, f),
            placed(3, CHEST, CHEST_PACKAGE, None, f),
            placed(4, OPEN_CHEST, CHEST_PACKAGE, None, f),
            placed(5, PLAIN_CHEST, CHEST_PACKAGE, None, f),
        ],
        ..yalain_content::ContentPack::default()
    };
    let id = |n: u64| 0x400D_FA00_0000_0100 | n;
    h.server.locks.objects.insert(id(2), Lock { key: None });
    let got = general_words(&mut h, &[id(1), id(2), id(3), id(4), id(5)]);
    let (text, brk, label, value) = (0x4000_0004, 0x4000_0006, 0x33BE_4035, 0xBE5B_6513);
    let general = |s: u32| [text, 2, label, s, line::TABLE, 0];
    let door = |word: u32| {
        let mut w = general(line::LOCK_STATUS).to_vec();
        w.extend([text, 2, value, word, line::TABLE, 0, brk, 8, brk, 8]);
        w
    };
    assert_eq!(
        page_end(&got[0]),
        door(line::NO_LOCK),
        "a door with no lock"
    );
    assert_eq!(page_end(&got[1]), door(line::LOCKED), "a locked door");
    let chest = |word: u32| {
        let mut w = vec![brk, 2];
        w.extend(general(profile::corpse_line::CONTENTS_UNKNOWN));
        w.extend([brk, 2, brk, 2]);
        w.extend(general(word));
        w.extend([brk, 2]);
        w
    };
    assert_eq!(page_end(&got[2]), chest(line::LOCKED), "a locked chest");
    assert_eq!(
        page_end(&got[3]),
        chest(line::UNLOCKED),
        "a lock not locked"
    );
    assert_eq!(page_end(&got[4]), chest(line::NO_LOCK), "no lock");
}

/// A profile's lines after its request, each as text: a text line's tab, look and string (with
/// its variables' strings), a break's tab, a tab's tab and count.
fn profile_lines(bytes: &[u8]) -> Vec<String> {
    use auberean_script::native_object::{TextInfo, VariableValue};
    use auberean_script::wire::In;
    fn text(t: &TextInfo) -> String {
        let vars: Vec<String> = t
            .variables
            .iter()
            .filter_map(|v| match &v.value {
                VariableValue::Nested(n) => Some(format!("{:08X}={}", v.id, text(n))),
                _ => None,
            })
            .collect();
        let own = format!("{:08X}@{:08X}", t.string_id, t.table);
        if vars.is_empty() {
            own
        } else {
            format!("{own}[{}]", vars.join(","))
        }
    }
    let mut r = In::new(&bytes[20..]);
    let n = r.u32().expect("a count");
    let mut out = Vec::new();
    for _ in 0..n {
        let (ty, order) = (r.u32().expect("a kind"), r.u32().expect("a tab"));
        out.push(match ty {
            0x4000_0004 => {
                let look = r.u32().expect("a look");
                let t = TextInfo::unpack(&mut r).expect("a text");
                format!("T{order} {look:08X} {}", text(&t))
            }
            0x4000_0006 => format!("break {order}"),
            0x4000_0007 => format!("tab{order}:{}", r.u32().expect("a count")),
            other => panic!("a line of kind {other:08X}"),
        });
    }
    out
}

/// Examine an object with every tab asked: its profile's lines.
fn examined_lines(h: &mut Harness, a: usize, object: u64) -> Vec<String> {
    let from = h.bots[a].inbox.len();
    h.bots[a].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(object, 0x3FF)]),
    );
    h.run(30);
    profile_lines(profile_nodes(h, a, from).last().expect("a profile"))
}

/// A mine's page goes on after its description with its stats' heading, on the stats tab with
/// nothing under it, then what its use requires: the quest its template asks to be under way; or,
/// of a node only its summoner may mine, that it must be its creator's, its name plain (2017: the
/// world's quest mines, 34 of 34 examinations, and the summoned nodes, 158 of 158, word for word).
/// Behaviour: server.examination.mine-pages-as-2017
#[test]
fn a_mines_page_says_its_stats_heading_and_what_its_use_requires() {
    use yalain_content::{Prop, Props};
    const MINE: u32 = 0x4700_0B3B;
    const NODE: u32 = 0x4700_0C98;
    const QUEST: u32 = 0x4000_018B;
    let mut h = Harness::new();
    let mut mine = Props::default();
    mine.set("Mine_Object", Prop::Word(0x4700_1631))
        .set("Usage_RequiredQuest", Prop::Word(QUEST))
        .set("Usage_RequiredQuestStatus", Prop::Word(0x1000_0000));
    h.server
        .catalog
        .insert(yalain_testkit::test_template(MINE, 0x03A0, mine));
    let mut node = Props::default();
    node.set("Mine_Object", Prop::Word(0x4700_10C1))
        .set("CraftSkill", Prop::Word(0x6F00_069C))
        .set("Usage_SummonerOnly", Prop::Bool(true));
    let mut t = yalain_testkit::test_template(NODE, 0x1BFC, node);
    t.facts.name = Some((0xA860_7CEC, 0x2500_1BB2));
    t.facts.description = Some((0x6C45_9364, 0x2500_1BB2));
    h.server.catalog.insert(t);
    h.server
        .quests
        .quests
        .push(yalain_content::quests::QuestDef {
            duration_by_calendar: false,
            ends_as_given: false,
            id: QUEST,
            name: yalain_content::Words::Ref(0xA860_7CEC, 0x2500_16BB),
            description: (0x6C45_9364, 0x2500_16BB),
            icon: 0,
            play_fx: true,
            journals: Vec::new(),
            challenge: 0,
            duration: 0.0,
            timed_phase: 0,
            retry: 0.0,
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
    h.server.content = yalain_content::ContentPack {
        objects: vec![placed(
            1,
            MINE,
            0x03A0,
            None,
            Facts {
                name: Some((0xA860_7CEC, 0x2500_1BB6)),
                description: Some((0x6C45_9364, 0x2500_1BB6)),
                ..Facts::default()
            },
        )],
        ..yalain_content::ContentPack::default()
    };
    let (a, me) = h.player_in_world("one", "Elara");
    h.run(10);
    let at = h
        .server
        .players
        .values()
        .find(|p| p.character == me)
        .expect("in")
        .position;
    let vein = yalain_world::mining::vein(&mut h.server, NODE, at).expect("a node");
    let recorded = |s: &str| s.split(" | ").map(str::to_string).collect::<Vec<_>>();
    assert_eq!(
        examined_lines(&mut h, a, 0x400D_FA00_0000_0101),
        recorded(
            "T2 BE5B6513 A8607CEC@25001BB6 | break 2 | T2 33BE4035 6C459364@25001BB6 | break 2 | \
             T8 33BE4035 2F071F34@25000011 | break 8 | break 32 | T32 33BE4035 4F39B658@25000011 | break 32 | \
             tab32:0 | T32 BE5B6513 DB7C0ACC@25000011[23562D3A=A8607CEC@250016BB] | break 32"
        ),
        "a quest mine"
    );
    assert_eq!(
        examined_lines(&mut h, a, vein),
        recorded(
            "T2 BE5B6513 A8607CEC@25001BB2 | break 2 | T2 33BE4035 6C459364@25001BB2 | break 2 | \
             T8 33BE4035 2F071F34@25000011 | break 8 | break 32 | T32 33BE4035 4F39B658@25000011 | break 32 | \
             tab32:0 | tab32:0 | T32 BE5B6513 8370EF38@25000011 | break 32"
        ),
        "a summoned node"
    );
}

/// An architect's page goes on after its description with its town's building project from its
/// own table: none under way, and none of the donations of any kind still needed (2017: 32 of 32
/// examinations of the 4 architects, word for word).
/// Behaviour: server.examination.architect-pages-as-2017
#[test]
fn an_architects_page_says_no_building_project_is_under_way() {
    const ARCHITECT: u32 = 0x284E;
    let mut h = Harness::new();
    h.server.architect_packages.insert(ARCHITECT);
    let mut o = placed(
        1,
        0x4700_3367,
        ARCHITECT,
        None,
        Facts {
            name: Some((0x3FF6_2B5B, 0x2500_13BB)),
            description: Some((0x6C45_9364, 0x2500_13BB)),
            ..Facts::default()
        },
    );
    o.kind = yalain_content::Kind::Npc;
    o.object = None;
    h.server.content = yalain_content::ContentPack {
        objects: vec![o],
        ..yalain_content::ContentPack::default()
    };
    let (a, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let id = yalain_world::presence::content_id(&h.server.content.objects, 0);
    let mut recorded: Vec<String> = [
        "T2 BE5B6513 3FF62B5B@250013BB",
        "break 2",
        "T2 33BE4035 6C459364@250013BB",
        "break 2",
        "break 2",
        "T2 33BE4035 61AC061E@250013BB",
        "T2 BE5B6513 68A07CED@250013BB",
        "break 2",
        "break 2",
        "T2 7C7801D4 5CD48C82@250013BB",
        "break 2",
    ]
    .map(str::to_string)
    .to_vec();
    for kind in [
        "9C580A9A", "65880EA2", "DA181EB2", "6C5814A2", "8C449E82", "CC85F9C0",
    ] {
        recorded.push(format!("T2 33BE4035 {kind}@250013BB"));
        recorded.push("T2 BE5B6513 68A07CED@250013BB".into());
        recorded.push("break 2".into());
    }
    recorded.push("break 2".into());
    assert_eq!(examined_lines(&mut h, a, id), recorded);
}

/// A portal the world gives no destination is still examined as a place: its name, two breaks,
/// the line saying what may be recalled to it, its page; an object of another kind with no
/// destination as a plain object (2017: 59 examinations of 38 portals, shards and vaults with no
/// destination here, each with its recall line).
/// Behaviour: server.examination.a-portal-with-no-destination
#[test]
fn a_portal_with_no_destination_is_examined_as_a_place() {
    const PORTAL_PACKAGE: u32 = 0x0E70;
    let mut h = Harness::new();
    h.server.portal_packages.insert(PORTAL_PACKAGE);
    let f = Facts {
        name: Some(NAME),
        description: Some(PAGE),
        ..Facts::default()
    };
    h.server.content = yalain_content::ContentPack {
        objects: vec![
            placed(1, 0x4700_1154, PORTAL_PACKAGE, None, f),
            placed(2, 0x4700_1BB7, SIGN_PACKAGE, None, f),
        ],
        ..yalain_content::ContentPack::default()
    };
    let id = |n: u64| 0x400D_FA00_0000_0100 | n;
    let got = general_words(&mut h, &[id(1), id(2)]);
    let (text, brk, label, value) = (0x4000_0004, 0x4000_0006, 0x33BE_4035, 0xBE5B_6513);
    let line = |look: u32, (s, t): (u32, u32)| [text, 2, look, s, t, 0];
    let mut place = line(value, NAME).to_vec();
    place.extend([brk, 2, brk, 2]);
    place.extend(line(
        label,
        (profile::line::CANNOT_RECALL_PORTAL, profile::line::TABLE),
    ));
    place.extend([brk, 2]);
    place.extend(line(label, PAGE));
    place.extend([brk, 2]);
    assert_eq!(
        got[0][1..got[0].len() - 1],
        place[..],
        "a portal: a place's lines"
    );
    let mut plain = line(value, NAME).to_vec();
    plain.extend([brk, 2]);
    plain.extend(line(label, PAGE));
    plain.extend([brk, 2]);
    assert_eq!(
        got[1][1..got[1].len() - 1],
        plain[..],
        "a sign: its name and page"
    );
}

/// A player beside the test camp's creature, which stays where it is and never fights: the
/// harness, the client, the player's connection and the creature.
fn beside_a_still_creature() -> (Harness, usize, yalain_net::ConnId, u64) {
    let mut h = Harness::new();
    h.add_creatures(1);
    let (b, _) = h.player_in_world("one", "Elara");
    h.run(10);
    let world = *h.server.players.keys().next().expect("in the world");
    let id = h
        .server
        .things
        .awake()
        .find(|i| {
            h.server
                .things
                .get(*i)
                .is_some_and(|t| matches!(t.kind, yalain_world::things::Kind::Creature))
        })
        .expect("the camp's creature");
    if let Some(c) = h
        .server
        .things
        .get_mut(id)
        .and_then(|t| t.creature.as_mut())
    {
        c.stats.fights = false;
    }
    (h, b, world, id)
}

/// The healths a client was sent of an object in selection informations since `from`.
fn selection_healths(h: &Harness, b: usize, from: usize, object: u64) -> Vec<u32> {
    h.world_messages(b, from)
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == answered::SELECTION_INFO => {
                let v = calls::values(&c.args?.0).ok()?;
                if v.get(1) != Some(&Value::Long(object)) {
                    return None;
                }
                match v[0].root() {
                    Some(Node::Native { ty: 171, bytes }) if bytes.len() >= 8 => {
                        Some(u32::from_le_bytes(bytes[4..8].try_into().ok()?))
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn select(h: &mut Harness, b: usize, id: u64) -> usize {
    let from = h.bots[b].inbox.len();
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(function::SET_SELECTION, &[Arg::LongInt(id)]),
    );
    h.run(4);
    from
}

/// When a player's next look at its selection is due, by the harness clock.
fn selection_due(h: &Harness, world: yalain_net::ConnId) -> f64 {
    h.server.selecting[&world].look_at
}

/// Step the harness until its clock reaches `t`.
fn step_to(h: &mut Harness, t: f64) {
    while h.now.0 < t {
        h.step();
    }
}

/// How late, by the harness clock, a thing due is seen done: the step it falls due in runs, and
/// the clock is read after that step has moved it on.
const LATE: f64 = 2.0 * yalain_testkit::STEP;

/// A selected creature hurt between two looks has its information sent again at the next look,
/// not when it is hurt; looks that find its vitals as last sent send nothing.
/// Behaviour: server.selection.sent-again-when-changed
#[test]
fn a_selected_creature_hurt_between_looks_is_sent_again_at_the_next_look() {
    let (mut h, b, world, id) = beside_a_still_creature();
    let from = select(&mut h, b, id);
    let full = selection_healths(&h, b, from, id);
    assert_eq!(full.len(), 1, "answered once");
    // Looks with nothing changed send nothing.
    let due = selection_due(&h, world);
    step_to(
        &mut h,
        due + 2.0 * yalain_world::examine::AGAIN_SECONDS + LATE,
    );
    assert!(
        selection_healths(&h, b, from, id).len() == 1,
        "nothing changed, nothing sent"
    );
    assert!(
        selection_due(&h, world) > due + yalain_world::examine::AGAIN_SECONDS,
        "looked at"
    );
    // Hurt just after a look: nothing until the next, 3.5 s after it; then the new health.
    let last = selection_due(&h, world);
    step_to(&mut h, last + LATE);
    let mark = h.bots[b].inbox.len();
    if let Some(t) = h.server.things.get_mut(id) {
        t.health -= 10;
    }
    let next = selection_due(&h, world);
    assert!(
        (yalain_world::examine::AGAIN_SECONDS..=yalain_world::examine::AGAIN_SECONDS + LATE)
            .contains(&(next - last)),
        "the next look {} s after",
        next - last
    );
    while h.now.0 < next - yalain_testkit::STEP {
        h.step();
        assert!(
            selection_healths(&h, b, mark, id).is_empty(),
            "not before the look"
        );
    }
    step_to(&mut h, next + LATE);
    // As it stands at the look (it regains a little between).
    let now = u32::try_from(h.server.things.get(id).expect("there").health).expect("alive");
    assert!(now < full[0], "still hurt at the look");
    assert_eq!(selection_healths(&h, b, mark, id), [now], "at the look");
}

/// Another selection, or none, ends the looks at the one before: hurt after, it is sent nothing.
/// Behaviour: server.selection.sent-again-when-changed
#[test]
fn a_new_selection_ends_the_looks_at_the_one_before() {
    let (mut h, b, world, id) = beside_a_still_creature();
    select(&mut h, b, id);
    let from = select(&mut h, b, 0);
    assert!(
        !h.server.selecting.contains_key(&world),
        "no looks for nothing"
    );
    if let Some(t) = h.server.things.get_mut(id) {
        t.health -= 10;
    }
    let t = h.now.0 + 3.0 * yalain_world::examine::AGAIN_SECONDS;
    step_to(&mut h, t);
    assert!(selection_healths(&h, b, from, id).is_empty());
}

/// Selected and examined at once, a creature hurt has its selection information sent before its
/// profile when their looks fall in one tick.
/// Behaviour: server.selection.sent-again-when-changed
#[test]
fn a_selection_look_goes_before_the_examinations_in_one_tick() {
    let (mut h, b, world, id) = beside_a_still_creature();
    // Examined first, selected in the same moment: the two looks fall due together.
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(function::EXAMINE, &[about(id, 0x3FF)]),
    );
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(function::SET_SELECTION, &[Arg::LongInt(id)]),
    );
    h.run(4);
    let due = selection_due(&h, world);
    let from = h.bots[b].inbox.len();
    if let Some(t) = h.server.things.get_mut(id) {
        t.health -= 10;
    }
    step_to(&mut h, due + LATE);
    let order: Vec<&str> = h
        .sent_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c) if c.function.0 == answered::SELECTION_INFO => {
                Some("selection")
            }
            ServerMessage::PlayerCall(c) if c.function.0 == profile::EXAMINATION_PROFILE => {
                Some("profile")
            }
            _ => None,
        })
        .collect();
    assert_eq!(order, ["selection", "profile"]);
}
