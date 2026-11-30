//! A whole server on a virtual clock and an in-memory network, with clients that speak the wire:
//! for the server's tests and the replay of recorded logins.
//!
//! **Depends on** the server's crates (`yalain-world`, `yalain-net`, `yalain-store`,
//! `yalain-content`), the messages (`auberean-protocol`), `auberean-primitives`, the shared math
//! (`dereth-primitives`) and the shared transport (`dereth-transport`); with feature `retail-dats`,
//! the client (`auberean-client-sdk`), the install's data (`auberean-dat`, `auberean-assets`,
//! `auberean-script`) and the world database (`yalain-world-db`) for a whole session of our own
//! client (`session`, on the world of `authored`, a world database compiled against the install);
//! with feature `network`, for the Dereth Network end to end, the friends stream's client half
//! (`auberean-friends`), the first game's client (`dereth-client-sdk`) and where the first game's
//! data is found (`dereth-dat`). **Used by** nothing but tests: no server crate depends on it.
//!
//! **Must never** wait on real time: tests step the clock themselves ([`Harness::step`]) or run
//! until something holds ([`Harness::run_until`]). The clients are [`bot::Bot`]s, or any client
//! the test holds ([`Peer`]); a session's steps take whatever drives them (`session::Drive`),
//! this harness's clock or a loopback test's.

#[cfg(feature = "retail-dats")]
pub mod authored;
pub mod bot;
pub mod faults;
pub mod invariants;
pub mod play;
#[cfg(feature = "retail-dats")]
pub mod session;
#[cfg(feature = "retail-dats")]
pub mod treasure_drops;
mod worn_rows;

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use yalain_net::memory::MemoryNet;
use yalain_net::{fixed_stream, LocalTime, NetConfig, Port, ServerNet, Service};
use yalain_store::{MemoryStore, Store, StoredPosition};
use yalain_world::chargen::{FEMALE, MALE};
use yalain_world::start::StartArea;
use yalain_world::{CharGenRules, Clock, Server, ServerConfig, StartRules};

pub use bot::{Bot, Received};
pub use worn_rows::{test_worn_looks, TEST_WORN};

/// The virtual clock's step.
pub const STEP: f64 = 0.05;

/// The login service's even port in the harness.
pub const LOGIN_PORT: u16 = 9000;
/// The world service's even port in the harness.
pub const WORLD_PORT: u16 = 9002;

/// The address of one of the server's sockets.
#[must_use]
pub fn port_addr(p: Port) -> SocketAddr {
    let base = match p.service {
        Service::Login => LOGIN_PORT,
        Service::World => WORLD_PORT,
    };
    SocketAddr::V4(SocketAddrV4::new(
        Ipv4Addr::LOCALHOST,
        base + u16::from(p.odd),
    ))
}

/// Which appearance each physique type changes, as the September 2013 install's character
/// generation data gives it: `(race, sex, physique type, modifier, appearance)`. The `dat` tier
/// holds the install's to it, row for row.
pub const TEST_PHYSIQUE: [(u32, u32, u32, u32, u32); 67] = [
    (1, MALE, 0x4, 0x1, 0x2000_000C),
    (1, MALE, 0x10, 0x3, 0x2000_000D),
    (1, MALE, 0x20, 0xC, 0x2000_000D),
    (1, MALE, 0x40, 0xB, 0x2000_000D),
    (1, MALE, 0x100, 0x2, 0x2000_0016),
    (1, MALE, 0x200, 0x2, 0x2000_0014),
    (1, MALE, 0x400, 0x2, 0x2000_0019),
    (1, MALE, 0x800, 0x4100_001C, 0x2000_000E),
    (1, FEMALE, 0x4, 0x1, 0x2000_000F),
    (1, FEMALE, 0x10, 0x3, 0x2000_0010),
    (1, FEMALE, 0x40, 0xB, 0x2000_0010),
    (1, FEMALE, 0x100, 0x2, 0x2000_0017),
    (1, FEMALE, 0x200, 0x2, 0x2000_0013),
    (1, FEMALE, 0x400, 0x2, 0x2000_001A),
    (1, FEMALE, 0x800, 0x4100_001C, 0x2000_0011),
    (2, MALE, 0x4, 0x1, 0x2000_0000),
    (2, MALE, 0x8, 0xF, 0x2000_0002),
    (2, MALE, 0x10, 0x3, 0x2000_0001),
    (2, MALE, 0x20, 0xC, 0x2000_0001),
    (2, MALE, 0x40, 0xB, 0x2000_0001),
    (2, MALE, 0x100, 0x2, 0x2000_00DD),
    (2, MALE, 0x200, 0x2, 0x2000_00DE),
    (2, MALE, 0x400, 0x2, 0x2000_001C),
    (2, MALE, 0x800, 0x4100_001C, 0x2000_0002),
    (2, FEMALE, 0x4, 0x1, 0x2000_0003),
    (2, FEMALE, 0x8, 0xF, 0x2000_0005),
    (2, FEMALE, 0x10, 0x3, 0x2000_0004),
    (2, FEMALE, 0x40, 0xB, 0x2000_0004),
    (2, FEMALE, 0x100, 0x2, 0x2000_00DF),
    (2, FEMALE, 0x200, 0x2, 0x2000_00E0),
    (2, FEMALE, 0x400, 0x2, 0x2000_0043),
    (2, FEMALE, 0x800, 0x4100_001C, 0x2000_0005),
    (4, MALE, 0x4, 0x1, 0x2000_0006),
    (4, MALE, 0x8, 0xF, 0x2000_0008),
    (4, MALE, 0x10, 0x3, 0x2000_0007),
    (4, MALE, 0x20, 0xC, 0x2000_0007),
    (4, MALE, 0x40, 0xB, 0x2000_0007),
    (4, MALE, 0x100, 0x2, 0x2000_0038),
    (4, MALE, 0x200, 0x2, 0x2000_0039),
    (4, MALE, 0x800, 0x4100_001C, 0x2000_0008),
    (4, FEMALE, 0x4, 0x1, 0x2000_0009),
    (4, FEMALE, 0x8, 0xF, 0x2000_000B),
    (4, FEMALE, 0x10, 0x3, 0x2000_000A),
    (4, FEMALE, 0x40, 0xB, 0x2000_000A),
    (4, FEMALE, 0x80, 0x4100_0003, 0x2000_000A),
    (4, FEMALE, 0x100, 0x2, 0x2000_0038),
    (4, FEMALE, 0x200, 0x2, 0x2000_0039),
    (4, FEMALE, 0x800, 0x4100_001C, 0x2000_000B),
    (8, MALE, 0x4, 0x1, 0x2000_00ED),
    (8, FEMALE, 0x4, 0x1, 0x2000_00ED),
    (16, MALE, 0x4, 0x1, 0x2000_00E1),
    (16, MALE, 0x10, 0x3, 0x2000_00E4),
    (16, MALE, 0x20, 0xC, 0x2000_00E4),
    (16, MALE, 0x40, 0xB, 0x2000_00E4),
    (16, MALE, 0x100, 0x2, 0x2000_00E6),
    (16, MALE, 0x200, 0x2, 0x2000_00E9),
    (16, MALE, 0x400, 0x2, 0x2000_00E7),
    (16, MALE, 0x800, 0x4100_001C, 0x2000_00E1),
    (16, MALE, 0x1000, 0x4100_002E, 0x2000_00E3),
    (16, FEMALE, 0x4, 0x1, 0x2000_00E2),
    (16, FEMALE, 0x10, 0x3, 0x2000_00E5),
    (16, FEMALE, 0x40, 0xB, 0x2000_00E5),
    (16, FEMALE, 0x100, 0x2, 0x2000_00EA),
    (16, FEMALE, 0x200, 0x2, 0x2000_00EC),
    (16, FEMALE, 0x400, 0x2, 0x2000_00EB),
    (16, FEMALE, 0x800, 0x4100_001C, 0x2000_00E2),
    (16, FEMALE, 0x1000, 0x4100_002E, 0x2000_00E3),
];

/// [`TEST_PHYSIQUE`] by race and sex, as the chargen rules hold it.
#[must_use]
pub fn test_physique(
) -> std::collections::BTreeMap<(u32, u32), Vec<yalain_world::chargen::PhysiqueEffect>> {
    let mut physique: std::collections::BTreeMap<(u32, u32), Vec<_>> =
        std::collections::BTreeMap::new();
    for (race, sex, physique_type, modifier, appearance) in TEST_PHYSIQUE {
        physique
            .entry((race, sex))
            .or_default()
            .push(yalain_world::chargen::PhysiqueEffect {
                physique_type,
                modifier,
                appearance,
            });
    }
    physique
}

/// Each race and sex's body entity, `(race, sex, entity)`, as the install's character generation
/// data holds them (a dat test holds them equal).
pub const BODY_ENTITIES: [(u32, u32, u32); 10] = [
    (1, MALE, 0x4700_00CD),
    (1, FEMALE, 0x4700_00CE),
    (2, MALE, 0x4700_00CF),
    (2, FEMALE, 0x4700_00D1),
    (4, MALE, 0x4700_00D0),
    (4, FEMALE, 0x4700_00D2),
    (8, MALE, 0x4700_0514),
    (8, FEMALE, 0x4700_0514),
    (16, MALE, 0x4700_0512),
    (16, FEMALE, 0x4700_0513),
];

/// The bodies the chargen rules start from in tests: the install's body entities, one look id per
/// race and sex, made up; and the install's physique map.
#[must_use]
pub fn test_rules() -> CharGenRules {
    let mut bodies = std::collections::BTreeMap::new();
    let mut entities = std::collections::BTreeMap::new();
    for (race, sex, entity) in BODY_ENTITIES {
        bodies.insert((race, sex), 0x1F00_0000 | (entity & 0xFFFF));
        entities.insert((race, sex), entity);
    }
    CharGenRules::new(bodies, test_physique()).with_entities(entities)
}

/// The start area kind the test rules give every race.
pub const TEST_START_AREA: u32 = 0x4000_0001;

/// Where the test rules start a character: two copies of a hall, in landblocks `0x0299` and
/// `0x0298`, facing a quarter turn.
#[must_use]
pub fn test_start() -> StartRules {
    let place = |lb: u32| StoredPosition {
        cell: lb << 16 | 0x0109,
        origin: [59.06, 240.2, -44.6],
        rotation: [
            core::f32::consts::FRAC_1_SQRT_2,
            0.0,
            0.0,
            core::f32::consts::FRAC_1_SQRT_2,
        ],
    };
    let mut r = StartRules::default();
    let held = |templates: [u32; 3]| templates.map(yalain_world::start::StartItem::held).to_vec();
    r.items
        .insert(1, held([0x4700_051B, 0x4700_051C, 0x4700_051D]));
    r.items
        .insert(2, held([0x4700_0515, 0x4700_0516, 0x4700_0517]));
    r.items
        .insert(4, held([0x4700_0521, 0x4700_0522, 0x4700_0523]));
    r.areas.insert(
        TEST_START_AREA,
        StartArea {
            kind: TEST_START_AREA,
            name: "Hall".into(),
            places: vec![place(0x0299), place(0x0298)],
        },
    );
    for (race, _, _) in BODY_ENTITIES {
        r.by_race.insert(race, vec![TEST_START_AREA]);
        let mut skills = vec![(835, 0), (96, 0), (176, 0), (207, 0), (1, 1), (7, 1)];
        // The basic attacks every human holds, and a heal, a vigor heal and a buff as if trained.
        skills.extend(BASIC_ATTACKS.iter().map(|k| (*k, 1)));
        skills.extend([(EASE_SUFFERING, 0), (INNER_CALM, 0), (DASH, 0)]);
        r.skills.insert(race, skills);
    }
    r
}

/// A human's basic attacks: a stave's near and far, a sword's, a bow's near and far.
pub const BASIC_ATTACKS: [u32; 21] = [
    62, 63, 64, 65, 66, 67, 122, 123, 124, 125, 126, 194, 195, 196, 197, 198, 199, 200, 201, 202,
    203,
];
/// A heal, a vigor heal and a buff a human trains early.
pub const EASE_SUFFERING: u32 = 85;
pub const INNER_CALM: u32 = 93;
pub const DASH: u32 = 206;

/// The human starting skills that are used, written out as the September 2013 data defines them
/// (their reach, waits, vigor, implements, behaviors and hooks), for the server's skill table in
/// tests without the install: Lifestone Recall, Mind Lash, Riposte and Deadeye; the basic attacks
/// of a bow, a stave and a sword; Ease Suffering, Inner Calm and Dash.
#[must_use]
pub fn test_skills() -> yalain_world::skills::SkillTable {
    use yalain_world::skills::{Hook, SkillDef, SkillTable, Usage};
    let opening = 0x7000_0725;
    let strike = Hook {
        damages: true,
        flags: 0x2002,
        add: 5.0,
        mult: 1.0,
        chance: 1.0,
        radius: 2.0,
        anim_hook: 1,
        target_behavior: [0x4100_007C, 0x4100_007F, 0x4100_007D],
        ..Hook::default()
    };
    let plays = |fx: u32| Hook {
        flags: 0x40,
        mult: 1.0,
        chance: 1.0,
        attacker_fx: [fx, 0, 0],
        ..Hook::default()
    };
    let special =
        |behavior: u32, recovery: f32, right: i32, ui_flags: u32, hooks: Vec<Hook>| Usage {
            min_range: -1.0,
            max_range: 1.0,
            recovery,
            min_use: 0.5,
            powerup_behavior: 0x4100_00BF,
            vigor_add: -32.0,
            min_vigor: 1.0,
            implements_right: right,
            implements_left: 1,
            valid_targets: 0x0030_0980,
            behavior_other: [behavior; 3],
            target_effects: vec![opening],
            hooks,
            ui_flags,
            ..Usage::default()
        };
    let deadeye = Usage {
        min_range: 2.0,
        max_range: 80.0,
        ..special(
            0x4100_007A,
            2.0,
            0x4,
            0x1480,
            vec![Hook {
                flags: 0x2804,
                missile: 0x4700_00BE,
                missile_speed: 35.0,
                radius: 0.0,
                ..strike.clone()
            }],
        )
    };
    let recall = Usage {
        recovery: 1.0,
        reset: 30.0,
        min_use: 0.5,
        powerup: 10.0,
        powerup_behavior: 0x4100_00BF,
        vigor_mult: 1.0,
        min_vigor: 1.0,
        implements_right: -2,
        implements_left: -1,
        valid_targets: 1,
        behavior_other: [0x4100_00D5; 3],
        behavior_self: [0x4100_00D5; 2],
        target_effects: vec![0x7000_0722],
        hooks: vec![
            plays(0x4100_048A),
            Hook {
                damages: true,
                flags: 0x2018,
                mult: 1.0,
                chance: 1.0,
                anim_hook: 1,
                ..Hook::default()
            },
        ],
        ui_flags: 0x72E0,
        ..Usage::default()
    };
    // The summonings are used as the recall is, at half the vigor.
    let summon = |effect: u32| Usage {
        vigor_mult: 0.5,
        target_effects: vec![effect],
        ui_flags: 0x32C0,
        ..recall.clone()
    };
    // Portal Recall, the cities' recalls (their recall and protection put on their user) and
    // Allegiance Recall are used as the lifestone's is.
    let recall_to = |effect: u32| Usage {
        target_effects: vec![effect],
        ui_flags: 0x22E0,
        ..recall.clone()
    };
    let city = |effect: u32| Usage {
        target_effects: Vec::new(),
        user_effects: vec![effect, RECALL_PROTECTION_EFFECT],
        ui_flags: 0x22E0,
        ..recall.clone()
    };
    let mut skills = std::collections::HashMap::new();
    for (id, usage) in [
        (871, summon(0x7000_0728)),
        (872, summon(0x7000_0729)),
        (870, recall_to(PORTAL_RECALL_EFFECT)),
        (925, city(CRAGSTONE_RECALL_EFFECT)),
        (1045, city(ARRAMORA_RECALL_EFFECT)),
        (
            999,
            Usage {
                target_effects: Vec::new(),
                user_effects: vec![ALLEGIANCE_RECALL_EFFECT],
                ..recall.clone()
            },
        ),
        (835, recall),
        (
            96,
            special(
                0x4100_00B9,
                5.0,
                0x4_0000,
                0xC81,
                vec![plays(0x8100_00CD), strike.clone()],
            ),
        ),
        (
            176,
            special(0x4100_0077, 1.0, 0xA_0062, 0xC81, vec![strike]),
        ),
        (207, deadeye),
    ] {
        skills.insert(
            id,
            SkillDef {
                id,
                cap: 1,
                table: 0x6F00_000B,
                flags: 0x44,
                active: true,
                usage: Some(usage),
                ..SkillDef::default()
            },
        );
    }
    let linear = |flags: u32, anim: u32| Hook {
        flags,
        mult: 0.0,
        chance: 1.0,
        radius: 2.0,
        anim_hook: anim,
        target_behavior: [0x4100_007C, 0x4100_007F, 0x4100_007D],
        ..Hook::default()
    };
    let plays = |fx: u32| Hook {
        flags: 0x40,
        chance: 1.0,
        attacker_fx: [fx, 0, 0],
        ..Hook::default()
    };
    let basic = |min: f32, max: f32, right: i32, left: i32, behavior: u32, ui: u32, hooks| Usage {
        min_range: min,
        max_range: max,
        implements_right: right,
        implements_left: left,
        valid_targets: 0x0030_0980,
        behavior_other: [behavior; 3],
        hooks,
        ui_flags: ui,
        ..Usage::default()
    };
    let arrow = Hook {
        missile: 0x4700_00BE,
        missile_speed: 35.0,
        radius: 0.0,
        ..linear(0x2804, 1)
    };
    let bolt = Hook {
        missile: 0x4700_0393,
        missile_speed: 30.0,
        ..linear(0x2004, 1)
    };
    let mut autos: Vec<(u32, Usage)> = Vec::new();
    for i in 0..3 {
        autos.push((
            62 + i,
            basic(
                -1.0,
                10.0,
                0x4_0000,
                1,
                0x4100_00B0 + i,
                0x14A0,
                vec![plays(0), linear(0x2018, 1)],
            ),
        ));
        autos.push((
            65 + i,
            basic(
                9.0,
                20.0,
                0x4_0000,
                1,
                0x4100_00B0 + i,
                0x14A0,
                vec![plays(0), bolt.clone()],
            ),
        ));
    }
    for i in 0..5 {
        autos.push((
            122 + i,
            basic(
                -1.0,
                1.0,
                0x8_0062,
                0x11,
                0x4100_0089 + i,
                0xCA1,
                vec![linear(0x2002, 1)],
            ),
        ));
        autos.push((
            194 + i,
            basic(
                -1.0,
                1.0,
                0x4,
                1,
                0x4100_0089 + i,
                0x14A1,
                vec![linear(0x2002, 1)],
            ),
        ));
        autos.push((
            199 + i,
            basic(
                1.0,
                80.0,
                0x4,
                1,
                0x4100_00E2 + i,
                0x14A0,
                vec![arrow.clone()],
            ),
        ));
    }
    for (id, usage) in autos {
        skills.insert(
            id,
            SkillDef {
                id,
                cap: 1,
                table: 0x6F00_000B,
                flags: 0x4A,
                active: true,
                auto_attack: true,
                usage: Some(usage),
                ..SkillDef::default()
            },
        );
    }
    let helpful = |behavior: u32, vigor: f32, effect: u32| Usage {
        min_range: -1.0,
        max_range: 40.0,
        recovery: 7.0,
        min_use: 0.5,
        powerup_behavior: 0x4100_00BF,
        vigor_add: -vigor,
        min_vigor: 1.0,
        implements_right: -2,
        implements_left: -1,
        valid_targets: 0x101,
        behavior_other: [behavior; 3],
        behavior_self: [behavior; 2],
        target_effects: vec![effect],
        hooks: vec![
            plays(0x8100_01D0),
            Hook {
                flags: 0x2018,
                mult: 1.0,
                chance: 1.0,
                radius: 2.0,
                anim_hook: 1,
                ..Hook::default()
            },
        ],
        ui_flags: 0x10_12C0,
        ..Usage::default()
    };
    let ease = helpful(0x4100_00C2, 100.0, EASE_SUFFERING_EFFECT);
    let calm = Usage {
        powerup: 1.0,
        ..helpful(0x4100_00C9, 160.0, INNER_CALM_EFFECT)
    };
    let dash = Usage {
        min_range: -1.0,
        max_range: -1.0,
        recovery: 300.0,
        powerup_behavior: 0x4100_010C,
        vigor_add: -1.0,
        min_vigor: 1.0,
        implements_right: -2,
        implements_left: -1,
        valid_targets: 1,
        behavior_other: [0x4100_00ED; 3],
        behavior_self: [0x4100_00ED; 2],
        target_effects: vec![DASH_EFFECT],
        hooks: vec![Hook {
            flags: 0x2018,
            mult: 1.0,
            chance: 1.0,
            anim_hook: 1,
            ..Hook::default()
        }],
        ui_flags: 0x22C1,
        ..Usage::default()
    };
    for (id, usage) in [(EASE_SUFFERING, ease), (INNER_CALM, calm), (DASH, dash)] {
        skills.insert(
            id,
            SkillDef {
                id,
                cap: 50,
                table: 0x6F00_000B,
                flags: 0x41,
                active: true,
                usage: Some(usage),
                ..SkillDef::default()
            },
        );
    }
    for (id, state, usage) in effect_skills() {
        skills.insert(
            id,
            SkillDef {
                id,
                state,
                name: (0xA860_7CEC, 0x2500_0000 | id),
                cap: 50,
                table: 0x6F00_000B,
                // The toggled ones carry the toggle flag.
                flags: if matches!(id, ESPIRIT | LUMBERING_MIGHT) {
                    0x61
                } else {
                    0x41
                },
                active: true,
                usage: Some(usage),
                ..SkillDef::default()
            },
        );
    }
    for (id, effect) in [
        (CREATURE_HEAL, CREATURE_HEAL_EFFECT),
        (CREATURE_ABSORB, CREATURE_ABSORB_EFFECT),
        (CREATURE_FORTIFY, CREATURE_FORTIFY_EFFECT),
        (CREATURE_RESTORE_VIGOR, CREATURE_RESTORE_VIGOR_EFFECT),
    ] {
        skills.insert(
            id,
            SkillDef {
                id,
                helps: true,
                usage: Some(creature_help(effect)),
                ..SkillDef::default()
            },
        );
    }
    let mut tables = std::collections::HashMap::new();
    tables.insert(0x6F00_000B, vec![0, 0]);
    SkillTable {
        skills,
        tables,
        ..SkillTable::default()
    }
}

/// A creature's heal and its damage-absorbing buff, each used on itself or a friend; a second
/// buff, of its armor, and a restore of its vigor.
pub const CREATURE_HEAL: u32 = 1818;
pub const CREATURE_ABSORB: u32 = 1815;
pub const CREATURE_FORTIFY: u32 = 1811;
pub const CREATURE_RESTORE_VIGOR: u32 = 2188;
/// Their effects: the heal (2 at a rating of 1, 300 at 50) and the buff (ten seconds, its own
/// appearance); a player's debuff that takes from a creature's hits (5 at a rating of 1, 40 at 50,
/// thirty seconds).
pub const CREATURE_HEAL_EFFECT: u32 = 0x6F00_018C;
pub const CREATURE_ABSORB_EFFECT: u32 = 0x6F00_0186;
/// The armor buff's effect (ten seconds) and the vigor restore's (vigor back at once).
pub const CREATURE_FORTIFY_EFFECT: u32 = 0x6F00_017E;
pub const CREATURE_RESTORE_VIGOR_EFFECT: u32 = 0x6F00_0197;
pub const BLOOD_LOATHER_EFFECT: u32 = 0x7000_0785;

/// A creature's heal or buff as the September 2013 data defines it: used on itself or a friend
/// within 30 m, its behavior on itself and on another, one hook, the effect it puts on.
fn creature_help(effect: u32) -> yalain_world::skills::Usage {
    use yalain_world::skills::{Hook, Usage};
    Usage {
        min_range: -1.0,
        max_range: 30.0,
        min_vigor: -1.0,
        implements_right: -1,
        implements_left: -1,
        valid_targets: 0x0030_0181,
        behavior_other: [0x4100_0075; 3],
        behavior_self: [0x4100_0074; 2],
        target_effects: vec![effect],
        hooks: vec![Hook {
            damages: true,
            flags: 0x2008,
            mult: 1.0,
            chance: 1.0,
            anim_hook: 1,
            ..Hook::default()
        }],
        ui_flags: 0x10A7,
        ..Usage::default()
    }
}

/// Skills that put effects on creatures, reach an area, combine, and toggle an aura.
pub const VACUUM: u32 = 121;
pub const PARALYZE: u32 = 138;
pub const CHARGED_AIR: u32 = 667;
pub const EYE_OF_THE_STORM: u32 = 671;
pub const SINEW_SNAP: u32 = 994;
pub const LILITHAS_VENGEANCE: u32 = 993;
pub const ESPIRIT: u32 = 670;
/// A toggled skill that turns on no aura: its use turns its two effects on, its next use off.
pub const LUMBERING_MIGHT: u32 = 697;

/// Vacuum, Paralyze, Charged Air, the Eye of the Storm, Sinew Snap, Lilitha's Vengeance, Espirit
/// and Lumbering Might as the September 2013 data defines them (their saved states, reach, waits, vigor,
/// behaviors, hooks and effects), but for Charged Air's and the Eye of the Storm's implement (any
/// here) and the effects of theirs the tests do not follow (left out).
#[must_use]
pub fn effect_skills() -> Vec<(u32, u32, yalain_world::skills::Usage)> {
    use yalain_world::skills::{Hook, Usage};
    let plays = |fx: u32| Hook {
        flags: 0x40,
        chance: 1.0,
        attacker_fx: [fx, 0, 0],
        ..Hook::default()
    };
    let area = |radius: f32, hit_fx: u32| Hook {
        flags: 0x2019,
        chance: 1.0,
        radius,
        anim_hook: 1,
        target_behavior: [0x4100_007C, 0x4100_007F, 0x4100_007D],
        target_fx: [hit_fx, 0x4100_04A9, hit_fx],
        ..Hook::default()
    };
    let arrow = |flags: u32, missile: u32| Hook {
        flags,
        chance: 1.0,
        radius: if flags & 0x800 != 0 { 0.0 } else { 2.0 },
        anim_hook: 1,
        missile,
        missile_speed: 35.0,
        target_behavior: [0x4100_007C, 0x4100_007F, 0x4100_007D],
        target_fx: [0x8100_025A, 0, 0x8100_025A],
        ..Hook::default()
    };
    let hostile = |max: f32, recovery: f32, vigor: f32, right: i32, behavior: u32, ui: u32| Usage {
        min_range: -1.0,
        max_range: max,
        recovery,
        powerup_behavior: 0x4100_00BF,
        vigor_add: -vigor,
        min_vigor: 1.0,
        implements_right: right,
        implements_left: 1,
        valid_targets: 0x0030_0980,
        behavior_other: [behavior; 3],
        behavior_self: [behavior; 2],
        ui_flags: ui,
        ..Usage::default()
    };
    let vacuum = Usage {
        powerup: 1.0,
        target_effects: vec![VACUUM_EFFECT],
        hooks: vec![plays(0x8100_01CF), area(10.0, 0x4100_0081)],
        ..hostile(40.0, 5.0, 250.0, 0x4_0000, 0x4100_00D2, 0x1480)
    };
    let paralyze = Usage {
        max_range: 1.0,
        powerup_behavior: 0x4100_0109,
        implements_left: 0x8_0073,
        behavior_self: [0; 2],
        target_effects: vec![PARALYZE_EFFECT],
        hooks: vec![Hook {
            flags: 0x2002,
            chance: 1.0,
            radius: 2.0,
            anim_hook: 1,
            target_behavior: [0x4100_007C, 0x4100_007F, 0x4100_007D],
            target_fx: [0x8100_025A, 0, 0x8100_025A],
            ..Hook::default()
        }],
        ..hostile(1.0, 5.0, 200.0, 0x8_0062, 0x4100_009E, 0xC81)
    };
    let charged_air = Usage {
        target_effects: vec![CHARGED_AIR_EFFECT],
        hooks: vec![plays(0x4100_0487), area(10.0, 0x4100_019C)],
        ..hostile(40.0, 7.0, 150.0, -1, 0x4100_00DE, 0x1480)
    };
    let eye = Usage {
        target_effects: vec![EYE_OF_THE_STORM_EFFECT],
        hooks: vec![plays(0x4100_0487), area(10.0, 0)],
        ..hostile(10.0, 7.0, 80.0, -1, 0x4100_00DE, 0x2480)
    };
    let sinew = Usage {
        max_range: 70.0,
        powerup_behavior: 0x4100_010C,
        behavior_self: [0; 2],
        target_effects: vec![SINEW_SNAP_LINK],
        hooks: vec![arrow(0x2004, 0x4700_00BE)],
        ..hostile(70.0, 4.0, 200.0, 0x4, 0x4100_007B, 0x1481)
    };
    let lilitha = Usage {
        min_range: 2.0,
        powerup_behavior: 0x4100_010C,
        behavior_self: [0; 2],
        target_effects: vec![LILITHAS_COMBO],
        hooks: vec![arrow(0x2804, 0x4700_04C9)],
        ..hostile(70.0, 5.0, 230.0, 0x4, 0x4100_00E8, 0x1481)
    };
    let espirit = Usage {
        min_range: -1.0,
        max_range: 10.0,
        recovery: 5.0,
        powerup: 1.0,
        powerup_behavior: 0x4100_00BF,
        vigor_add: -1.0,
        min_vigor: 1.0,
        implements_right: -2,
        implements_left: -1,
        valid_targets: 1,
        behavior_other: [0x4100_00C9; 3],
        behavior_self: [0x4100_00C6; 2],
        user_effects: vec![ESPIRIT_AURA],
        hooks: vec![
            plays(0x4100_0494),
            Hook {
                damages: true,
                flags: 0x2008,
                mult: 1.0,
                chance: 1.0,
                anim_hook: 1,
                target_fx: [0, 0x4100_04A8, 0],
                attacker_fx: [0, 0x4100_000B, 0],
                ..Hook::default()
            },
        ],
        ui_flags: 0x32C1,
        ..Usage::default()
    };
    let lumbering = Usage {
        min_range: -1.0,
        max_range: 1.0,
        recovery: 5.0,
        min_use: 0.5,
        vigor_add: -100.0,
        min_vigor: 1.0,
        implements_right: -2,
        implements_left: -1,
        valid_targets: 1,
        behavior_other: [0x4100_009D; 3],
        behavior_self: [0x4100_009D; 2],
        user_effects: vec![LUMBERING_MIGHT_ARMOR, LUMBERING_MIGHT_HEALTH],
        hooks: vec![Hook {
            damages: true,
            flags: 0x2018,
            mult: 1.0,
            chance: 1.0,
            anim_hook: 1,
            ..Hook::default()
        }],
        ui_flags: 0x32C1,
        ..Usage::default()
    };
    vec![
        (VACUUM, 0x7000_175F, vacuum),
        (PARALYZE, 0x7000_1783, paralyze),
        (CHARGED_AIR, 0x7000_19C4, charged_air),
        (EYE_OF_THE_STORM, 0x7000_19C8, eye),
        (SINEW_SNAP, 0x7000_3450, sinew),
        (LILITHAS_VENGEANCE, 0x7000_344F, lilitha),
        (ESPIRIT, 0x7000_19C7, espirit),
        (LUMBERING_MIGHT, LUMBERING_MIGHT_STATE, lumbering),
    ]
}

/// Effects of the September 2013 data, by saved state: Ease Suffering's and Inner Calm's heals,
/// Dash's speed, the Sapphire Obelisk's blessing, the Arwic mines' recipe given and taken and their
/// quest moved on; and a change of health over time made up for the tests.
pub const EASE_SUFFERING_EFFECT: u32 = 0x7000_0772;
pub const INNER_CALM_EFFECT: u32 = 0x7000_077A;
pub const DASH_EFFECT: u32 = 0x7000_07E4;
pub const COURAGE_EFFECT: u32 = 0x6F00_1DF7;
pub const GRANT_MINES_RECIPE: u32 = 0x6F00_19EF;
pub const REMOVE_MINES_RECIPE: u32 = 0x6F00_19F0;
pub const MINES_PHASE_4: u32 = 0x6F00_11AA;
pub const TEST_OVER_TIME: u32 = 0x6FFF_0001;
/// Robustify: for three minutes, a combat health rate (0.02 at a rating of 1, 0.08 at 50) and the
/// peace health rate multiplied (1.1 to 2).
pub const ROBUSTIFY_EFFECT: u32 = 0x6F00_10F0;
/// A crafted item's bonus while worn: a combat health rate of 0.08 (its wearer shown it, a death
/// ending it).
pub const WORN_HEALTH_RATE_EFFECT: u32 = 0x6F00_1730;
/// The recalls' effects: the lifestone's and Portal Recall's (to the places a player keeps),
/// Cragstone's and Arramora's (to named places), Allegiance Recall's, and a city recall's
/// protection; and a resurrection's protection.
pub const LIFESTONE_RECALL_EFFECT: u32 = 0x7000_0722;
pub const PORTAL_RECALL_EFFECT: u32 = 0x7000_0727;
pub const CRAGSTONE_RECALL_EFFECT: u32 = 0x7000_1FC0;
pub const ARRAMORA_RECALL_EFFECT: u32 = 0x6F00_0222;
pub const ALLEGIANCE_RECALL_EFFECT: u32 = 0x7000_1EC5;
pub const RECALL_PROTECTION_EFFECT: u32 = 0x7000_2014;
pub const LIFESTONE_PROTECTION_EFFECT: u32 = 0x7000_0973;
/// The places Cragstone's and Arramora's recalls name.
pub const CRAGSTONE_PLACE: &str = "human_recall_cragstone_01";
pub const ARRAMORA_PLACE: &str = "arramora_start";
/// A creature's opening, the starting specials' combination that exploits it and what that does.
pub const OPENING_EFFECT: u32 = 0x7000_06D7;
pub const EXPLOIT_COMBO: u32 = 0x7000_0725;
pub const EXPLOIT: u32 = 0x7000_0726;
/// Vacuum's debuff, Paralyze's hold, Charged Air's and the Eye of the Storm's damage over time,
/// Sinew Snap's link, Lilitha's Vengeance's combination and what it does, Espirit's aura and the
/// effect its pulses put on.
pub const VACUUM_EFFECT: u32 = 0x7000_07A2;
pub const PARALYZE_EFFECT: u32 = 0x7000_07C4;
pub const CHARGED_AIR_EFFECT: u32 = 0x7000_08CD;
pub const EYE_OF_THE_STORM_EFFECT: u32 = 0x7000_08D1;
pub const SINEW_SNAP_LINK: u32 = 0x7000_1F5B;
pub const LILITHAS_COMBO: u32 = 0x7000_1F59;
pub const LILITHAS_STRIKE: u32 = 0x7000_1F58;
pub const ESPIRIT_AURA: u32 = 0x6F00_022B;
pub const ESPIRIT_PULSE: u32 = 0x6F00_1147;
/// Lumbering Might's saved state and its effects: natural armor and maximum health, each held while
/// it is on.
pub const LUMBERING_MIGHT_STATE: u32 = 0x7000_1A23;
pub const LUMBERING_MIGHT_ARMOR: u32 = 0x7000_0922;
pub const LUMBERING_MIGHT_HEALTH: u32 = 0x7000_0924;
/// Still Water's slowing of attacks and Heart of Ice's slowing of movement.
pub const STILL_WATER_EFFECT: u32 = 0x7000_07A0;
pub const HEART_OF_ICE_EFFECT: u32 = 0x7000_0777;

/// The Arwic mines' quest, its recipe (twenty iron into a short sword), the iron and the sword; a
/// starting recipe (a knife from nothing); and two craft skills (the quest recipes', tools').
pub const MINES_QUEST: u32 = 0x4000_00C1;
pub const MINES_RECIPE: u32 = 0x6F00_02A6;
pub const IRON: u32 = 0x4700_06C1;
pub const MINES_SWORD: u32 = 0x4700_0B21;
pub const KNIFE_RECIPE: u32 = 0x6F00_1071;
pub const KNIFE: u32 = 0x4700_0CBD;
pub const QUEST_RECIPES: u32 = 0x6F00_06A0;
pub const TOOLS: u32 = 0x6F00_06A7;

/// The effects the tests put on players (see the constants above).
#[must_use]
pub fn test_effects() -> yalain_world::effect_defs::EffectTable {
    use yalain_world::effect_defs::{
        EffectDef, EffectTable, Kind, Recall, Scale, REMOVED_ON_DEATH,
    };
    let def = |state: u32, kind: Kind| EffectDef {
        state,
        kind,
        duration: Scale::default(),
        priority: Scale::default(),
        fx: 0,
        external_flags: 0,
        internal_flags: REMOVED_ON_DEATH,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value: 0,
        eq_class: 0,
        name: None,
    };
    let mult = |stat: u32, from: f32, to: f32| EffectDef {
        ..def(
            0,
            Kind::Numeric {
                flags: 0xA,
                stats: vec![stat],
                magnitude: Scale(vec![(1.0, from), (50.0, to)]),
            },
        )
    };
    let mut t = EffectTable::default();
    for d in [
        def(
            EASE_SUFFERING_EFFECT,
            Kind::InstantVital {
                flags: 0x21,
                change: Scale(vec![(1.0, 25.0), (50.0, 250.0)]),
            },
        ),
        def(
            INNER_CALM_EFFECT,
            Kind::InstantVital {
                flags: 0x22,
                change: Scale(vec![(1.0, 200.0), (50.0, 600.0)]),
            },
        ),
        EffectDef {
            duration: Scale(vec![(1.0, 30.0), (50.0, 120.0)]),
            priority: Scale(vec![(0.0, 2.0)]),
            fx: 0x4100_04CB,
            eq_class: 19,
            ..def(
                DASH_EFFECT,
                Kind::Chained(vec![mult(0x3_0127, 1.08, 1.4), mult(0x3_0128, 1.05, 1.1)]),
            )
        },
        EffectDef {
            duration: Scale(vec![(0.0, 7200.0)]),
            priority: Scale::default(),
            eq_class: 11,
            internal_flags: 0,
            name: Some((0xA860_7CEC, 0x2500_10E8)),
            ..def(
                COURAGE_EFFECT,
                Kind::Numeric {
                    flags: 0x200A5,
                    stats: vec![0x4_0107],
                    magnitude: Scale(vec![(0.0, 30.0)]),
                },
            )
        },
        EffectDef {
            fx: 0x4100_0499,
            internal_flags: 0,
            name: Some((0xA860_7CEC, 0x2500_1070)),
            ..def(GRANT_MINES_RECIPE, Kind::GrantRecipe(MINES_RECIPE))
        },
        // The recalls: their links, places and allegiance's hall, named in their own tables.
        EffectDef {
            name: Some((0x5A43_338D, 0x2500_115A)),
            ..def(
                LIFESTONE_RECALL_EFFECT,
                Kind::Recall(Recall::Link(0x4000_0001)),
            )
        },
        EffectDef {
            name: Some((0x5A43_338D, 0x2500_115B)),
            ..def(
                PORTAL_RECALL_EFFECT,
                Kind::Recall(Recall::Link(0x4000_0004)),
            )
        },
        EffectDef {
            name: Some((0xA860_7CEC, 0x2500_1239)),
            ..def(
                CRAGSTONE_RECALL_EFFECT,
                Kind::Recall(Recall::Named {
                    names: vec![CRAGSTONE_PLACE.into()],
                    told: true,
                }),
            )
        },
        EffectDef {
            name: Some((0xA860_7CEC, 0x2500_1890)),
            ..def(
                ARRAMORA_RECALL_EFFECT,
                Kind::Recall(Recall::Named {
                    names: vec![ARRAMORA_PLACE.into()],
                    told: false,
                }),
            )
        },
        EffectDef {
            name: Some((0xA860_7CEC, 0x2500_114F)),
            ..def(ALLEGIANCE_RECALL_EFFECT, Kind::Recall(Recall::Allegiance))
        },
        EffectDef {
            duration: Scale(vec![(0.0, 30.0)]),
            fx: 0x4100_000F,
            ..def(RECALL_PROTECTION_EFFECT, Kind::Other)
        },
        EffectDef {
            internal_flags: 0,
            fx: VITAE_TAP_FX,
            ..def(VITAE_TAP, Kind::VitaeTap(0.1))
        },
        EffectDef {
            duration: Scale(vec![(0.0, 180.0)]),
            fx: 0x4100_000F,
            ..def(LIFESTONE_PROTECTION_EFFECT, Kind::Other)
        },
        EffectDef {
            internal_flags: 0,
            ..def(REMOVE_MINES_RECIPE, Kind::RemoveRecipe(MINES_RECIPE))
        },
        EffectDef {
            internal_flags: 0,
            ..def(
                MINES_PHASE_4,
                Kind::Quest {
                    quest: MINES_QUEST,
                    update: 0x2000_0004,
                },
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 120.0)]),
            ..def(
                TEST_OVER_TIME,
                Kind::VitalOverTime {
                    flags: 0x1,
                    per_second: Scale(vec![(1.0, 3.0), (50.0, 25.0)]),
                },
            )
        },
        EffectDef {
            duration: Scale(vec![(0.0, 7.5)]),
            priority: Scale(vec![(0.0, 1.0)]),
            fx: 0x4100_0003,
            external_flags: 0x5,
            internal_flags: 0x140_0715,
            enum_value: 211,
            eq_class: 3,
            ..def(
                OPENING_EFFECT,
                Kind::Numeric {
                    flags: 0x5,
                    stats: Vec::new(),
                    magnitude: Scale::default(),
                },
            )
        },
        EffectDef {
            external_flags: 0x6,
            internal_flags: 0x4340_0513,
            ..def(
                EXPLOIT_COMBO,
                Kind::Combo(Box::new(yalain_world::effect_defs::Combo {
                    types: vec![211, 6101],
                    if_present: Some(EXPLOIT),
                    ..Default::default()
                })),
            )
        },
        EffectDef {
            external_flags: 0x21,
            internal_flags: 0x4140_0513,
            enum_value: 0x3086,
            fx: 0x4100_0033,
            ..def(
                CREATURE_HEAL_EFFECT,
                Kind::InstantVital {
                    flags: 0x21,
                    change: Scale(vec![(1.0, 2.0), (50.0, 300.0), (100.0, 1200.0)]),
                },
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 10.0), (50.0, 10.0)]),
            external_flags: 0x6102,
            internal_flags: 0x1140_1713,
            enum_value: 0x3083,
            fx: 0x4100_0518,
            ..def(CREATURE_ABSORB_EFFECT, Kind::Other)
        },
        EffectDef {
            duration: Scale(vec![(1.0, 10.0), (50.0, 10.0)]),
            external_flags: 0x6,
            ..def(CREATURE_FORTIFY_EFFECT, Kind::Other)
        },
        EffectDef {
            external_flags: 0x22,
            ..def(
                CREATURE_RESTORE_VIGOR_EFFECT,
                Kind::InstantVital {
                    flags: 0x22,
                    change: Scale(vec![(1.0, 2.0), (50.0, 300.0)]),
                },
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 30.0), (50.0, 30.0)]),
            external_flags: 0x6,
            internal_flags: 0x340_0713,
            enum_value: 0x19C,
            eq_class: 0x20,
            fx: 0x4100_0254,
            ..def(
                BLOOD_LOATHER_EFFECT,
                Kind::Numeric {
                    flags: 6,
                    stats: vec![0x4_0127],
                    magnitude: Scale(vec![(1.0, -5.0), (50.0, -40.0), (100.0, -100.0)]),
                },
            )
        },
        EffectDef {
            duration: Scale(vec![(0.0, 180.0)]),
            priority: Scale(vec![(0.0, 1.0)]),
            eq_class: 5,
            ..def(
                ROBUSTIFY_EFFECT,
                Kind::Chained(vec![
                    def(
                        0,
                        Kind::Numeric {
                            flags: 0x6,
                            stats: vec![0x3_010B],
                            magnitude: Scale(vec![(1.0, 0.02), (50.0, 0.08)]),
                        },
                    ),
                    mult(0x3_0106, 1.1, 2.0),
                ]),
            )
        },
        EffectDef {
            priority: Scale(vec![(0.0, 1.0)]),
            external_flags: 0x5,
            internal_flags: 0x0140_0783,
            eq_class: 1577,
            ..def(
                WORN_HEALTH_RATE_EFFECT,
                Kind::Numeric {
                    flags: 0x5,
                    stats: vec![0x3_010B],
                    magnitude: Scale(vec![(0.0, 0.08)]),
                },
            )
        },
        EffectDef {
            external_flags: 0x9,
            internal_flags: 0x4340_0513,
            ..def(
                EXPLOIT,
                Kind::InstantVital {
                    flags: 0x9,
                    change: Scale(vec![(0.0, -20.0)]),
                },
            )
        },
    ] {
        t.effects.insert(d.state, d);
    }
    for d in creature_effects() {
        t.effects.insert(d.state, d);
    }
    // Of their names' tables only the mines' recipe's holds its application's line.
    t.lines.insert(
        GRANT_MINES_RECIPE,
        (yalain_world::effects::learned::LINE, 0x2500_1070),
    );
    t
}

/// The butchery craft skill, a gathering skill.
pub const BUTCHERY: u32 = 0x6F00_068F;

/// The butchery skill's advancement table's first steps (its data's).
fn butchery_advancement() -> Vec<u64> {
    vec![0, 0, 10, 20, 30, 40, 50, 60, 71, 82, 93, 104, 128, 152]
}

/// Butchery as the data defines it, its tables cut to their first levels: a cap of 150, a
/// hundredth to the player's pool, 120 a day before uses pay less, 2 a use.
#[must_use]
pub fn butchery_skill() -> yalain_world::craft::CraftSkillDef {
    use yalain_world::craft::{CraftSkillDef, LevelMap};
    CraftSkillDef {
        did: BUTCHERY,
        cap: 150,
        name: (0x020C_2386, 0x2500_13CA),
        advancement: butchery_advancement(),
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
        bonus_stat: 0,
        common_name: (0, 0),
    }
}

/// The effects of [`effect_skills`] as the September 2013 data defines them.
#[must_use]
pub fn creature_effects() -> Vec<yalain_world::effect_defs::EffectDef> {
    use yalain_world::effect_defs::{Aura, Combo, EffectDef, Kind, Scale};
    let def = |state: u32, kind: Kind, enum_value: u32, eq_class: u32| EffectDef {
        state,
        kind,
        duration: Scale::default(),
        priority: Scale(vec![(0.0, 1.0)]),
        fx: 0,
        external_flags: 0,
        internal_flags: 0x340_0713,
        ends_at_logout: false,
        ends_at_teleport: false,
        enum_value,
        eq_class,
        name: None,
    };
    let over_time = |state: u32, rate: Vec<(f32, f32)>, enum_value: u32| EffectDef {
        duration: Scale(vec![(0.0, 15.0)]),
        fx: 0x4100_0031,
        external_flags: 0x11,
        internal_flags: 0x2340_0713,
        ..def(
            state,
            Kind::VitalOverTime {
                flags: 0x11,
                per_second: Scale(rate),
            },
            enum_value,
            0x71,
        )
    };
    vec![
        EffectDef {
            duration: Scale(vec![(0.0, 30.0)]),
            fx: 0x4100_0271,
            external_flags: 0x6,
            ..def(
                VACUUM_EFFECT,
                Kind::Numeric {
                    flags: 0x6,
                    stats: vec![0x4_0125],
                    magnitude: Scale(vec![(1.0, -10.0), (50.0, -100.0), (150.0, -180.0)]),
                },
                0x1B9,
                0x16,
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 3.0), (50.0, 10.0)]),
            fx: 0x4100_0290,
            internal_flags: 0x340_0743,
            ..def(
                PARALYZE_EFFECT,
                Kind::Chained(
                    [0x3_0127, 0x3_0129]
                        .map(|stat| {
                            def(
                                0,
                                Kind::Numeric {
                                    flags: 0x9,
                                    stats: vec![stat],
                                    magnitude: Scale(vec![(0.0, 0.0)]),
                                },
                                0,
                                0,
                            )
                        })
                        .to_vec(),
                ),
                0x1DB,
                0x37,
            )
        },
        over_time(
            CHARGED_AIR_EFFECT,
            vec![(1.0, -2.0), (50.0, -8.0), (150.0, -24.0)],
            0x2E3,
        ),
        over_time(
            EYE_OF_THE_STORM_EFFECT,
            vec![(1.0, -2.0), (50.0, -8.0)],
            0x2E7,
        ),
        EffectDef {
            duration: Scale(vec![(1.0, 5.0), (50.0, 10.0)]),
            external_flags: 0x5,
            internal_flags: 0x340_0743,
            ..def(
                SINEW_SNAP_LINK,
                Kind::Numeric {
                    flags: 0x5,
                    stats: Vec::new(),
                    magnitude: Scale::default(),
                },
                0x12D3,
                0x441,
            )
        },
        EffectDef {
            priority: Scale::default(),
            external_flags: 0x6,
            internal_flags: 0x4340_0513,
            ..def(
                LILITHAS_COMBO,
                Kind::Combo(Box::new(Combo {
                    types: vec![0x12D3],
                    if_present: Some(LILITHAS_STRIKE),
                    ..Combo::default()
                })),
                0x12D6,
                0,
            )
        },
        EffectDef {
            priority: Scale::default(),
            fx: 0x4100_02CB,
            external_flags: 0x21,
            internal_flags: 0x4340_0513,
            ..def(
                LILITHAS_STRIKE,
                Kind::InstantVital {
                    flags: 0x21,
                    change: Scale(vec![(1.0, -20.0), (50.0, -200.0), (150.0, -600.0)]),
                },
                0x12D5,
                0,
            )
        },
        EffectDef {
            priority: Scale::default(),
            fx: 0x4100_04C5,
            external_flags: 0x2_0006,
            internal_flags: 0x100_0783,
            ..def(
                LUMBERING_MIGHT_ARMOR,
                Kind::Numeric {
                    flags: 0x2_0006,
                    stats: vec![0x4_0125],
                    magnitude: Scale(vec![
                        (1.0, 1.0),
                        (25.0, 25.0),
                        (50.0, 100.0),
                        (100.0, 200.0),
                    ]),
                },
                828,
                21,
            )
        },
        EffectDef {
            priority: Scale::default(),
            fx: 0x4100_04AF,
            external_flags: 0x2_00A6,
            internal_flags: 0x180_0783,
            ..def(
                LUMBERING_MIGHT_HEALTH,
                Kind::Numeric {
                    flags: 0x2_00A6,
                    stats: vec![0x4_0107],
                    magnitude: Scale(vec![
                        (1.0, 20.0),
                        (35.0, 200.0),
                        (50.0, 600.0),
                        (100.0, 1200.0),
                    ]),
                },
                830,
                11,
            )
        },
        EffectDef {
            internal_flags: 0x102_0783,
            ..def(
                ESPIRIT_AURA,
                Kind::Aura(Aura {
                    pulsed: vec![ESPIRIT_PULSE],
                    targets: 0x1,
                    range: 300.0,
                }),
                0x23D3,
                0x590,
            )
        },
        EffectDef {
            duration: Scale(vec![(0.0, 180.0)]),
            fx: 0x4100_038F,
            external_flags: 0x6,
            internal_flags: 0x140_0713,
            ..def(
                ESPIRIT_PULSE,
                Kind::Numeric {
                    flags: 0x6,
                    stats: vec![0x4_0128],
                    magnitude: Scale(vec![(1.0, -5.0), (50.0, -50.0)]),
                },
                0x2E6,
                0x3B,
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 15.0), (50.0, 30.0)]),
            fx: 0x4100_026F,
            external_flags: 0xA,
            internal_flags: 0x340_0743,
            ..def(
                STILL_WATER_EFFECT,
                Kind::Numeric {
                    flags: 0xA,
                    stats: vec![0x3_0129],
                    magnitude: Scale(vec![(1.0, 0.9), (50.0, 0.5)]),
                },
                0x1B7,
                0x36,
            )
        },
        EffectDef {
            duration: Scale(vec![(1.0, 15.0), (50.0, 30.0)]),
            fx: 0x4100_0242,
            internal_flags: 0x340_0743,
            ..def(
                HEART_OF_ICE_EFFECT,
                Kind::Chained(
                    [(0x3_0127, 0.9, 0.6), (0x3_0128, 0.95, 0.9)]
                        .map(|(stat, from, to)| {
                            def(
                                0,
                                Kind::Numeric {
                                    flags: 0xA,
                                    stats: vec![stat],
                                    magnitude: Scale(vec![(1.0, from), (50.0, to)]),
                                },
                                0,
                                0,
                            )
                        })
                        .to_vec(),
                ),
                0x18A,
                0x34,
            )
        },
    ]
}

/// An effect that only lasts on its holder, doing nothing (a workshop's, say).
#[must_use]
pub fn plain_effect(state: u32) -> yalain_world::effect_defs::EffectDef {
    use yalain_world::effect_defs::{EffectDef, Kind, Scale};
    EffectDef {
        state,
        kind: Kind::Other,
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
    }
}

/// An effect that adds `magnitude` to a kind of perk's quality while it runs (`seconds`), as the
/// install's perk-raising effects do: that one change, added, in a class of its own.
#[must_use]
pub fn perk_effect(
    state: u32,
    kind: u32,
    magnitude: f32,
    seconds: f32,
) -> yalain_world::effect_defs::EffectDef {
    use yalain_world::effect_defs::{numeric, Kind, Scale, CLIENT_VISIBLE};
    yalain_world::effect_defs::EffectDef {
        kind: Kind::Numeric {
            flags: numeric::ADD,
            stats: vec![yalain_world::skills::perk_quality(kind)],
            magnitude: Scale(vec![(0.0, magnitude)]),
        },
        duration: Scale(vec![(0.0, seconds)]),
        internal_flags: CLIENT_VISIBLE,
        eq_class: 4176,
        ..plain_effect(state)
    }
}

/// Put a [`perk_effect`] on a player, of its own casting.
///
/// # Panics
/// The player is not in the world, or the effect does nothing.
pub fn raise_perk(
    h: &mut Harness,
    world: yalain_net::ConnId,
    state: u32,
    kind: u32,
    magnitude: f32,
    seconds: f32,
) {
    h.server
        .effect_table
        .effects
        .insert(state, perk_effect(state, kind, magnitude, seconds));
    let caster = h.server.players[&world].character;
    let cast = yalain_world::effects::Cast {
        caster,
        spellcraft: 1.0,
        ..yalain_world::effects::Cast::default()
    };
    let clock = h.clock();
    assert!(
        yalain_world::effects::apply(&mut h.server, &mut h.net, world, state, cast, clock),
        "the effect goes on"
    );
}

/// An effect that attunes the item it is on to whoever holds it while it runs.
#[must_use]
pub fn attuning_effect(state: u32) -> yalain_world::effect_defs::EffectDef {
    use yalain_world::effect_defs::Scale;
    yalain_world::effect_defs::EffectDef {
        duration: Scale(vec![(0.0, 1800.0)]),
        priority: Scale(vec![(0.0, 1.0)]),
        eq_class: 114,
        ..plain_effect(state)
    }
}

/// What the tests craft (see the constants above), as the September 2013 data defines it.
#[must_use]
pub fn test_crafting() -> yalain_world::craft::Crafting {
    use yalain_world::craft::{
        Action, Check, CraftSkillDef, Crafting, Ingredient, LevelMap, Outcome, RecipeDef,
    };
    let mines = RecipeDef {
        did: MINES_RECIPE,
        skill: QUEST_RECIPES,
        category: 560,
        charges: -1,
        animation: 0x4100_00A4,
        cycles: 2,
        ingredients: vec![Ingredient {
            ordinal: 1,
            quantity: 20,
            items: vec![IRON],
            ..Ingredient::default()
        }],
        checks: vec![Check {
            upto: 2.0,
            outcomes: vec![Outcome {
                upto: 1000.0,
                xp_mod: 1.0,
                actions: vec![
                    Action::Produce {
                        template: MINES_SWORD,
                        quantity: 1,
                        ordinal: 10_001,
                    },
                    Action::Other,
                    Action::Other,
                    Action::Effect {
                        state: MINES_PHASE_4,
                        spellcraft: 1.0,
                    },
                    Action::Destroy {
                        ordinal: 1,
                        quantity: 20,
                        by_spinner: None,
                        spinners: None,
                    },
                    Action::Text {
                        text: (0xE7E3_18D9, 0x2500_1AEF),
                        kind: 8,
                    },
                ],
            }],
        }],
        ..RecipeDef::default()
    };
    let knife = RecipeDef {
        did: KNIFE_RECIPE,
        skill: TOOLS,
        category: 410,
        charges: -1,
        recovery: 10_800.0,
        animation: 0x4100_014B,
        cycles: 3,
        checks: vec![Check {
            upto: 2.0,
            outcomes: vec![Outcome {
                upto: 1000.0,
                xp_mod: 1.0,
                actions: vec![
                    Action::Produce {
                        template: KNIFE,
                        quantity: 1,
                        ordinal: 10_001,
                    },
                    Action::Text {
                        text: (0x53FE_2D25, 0x2500_1758),
                        kind: 8,
                    },
                ],
            }],
        }],
        ..RecipeDef::default()
    };
    let mut c = Crafting {
        skills: vec![
            CraftSkillDef {
                did: QUEST_RECIPES,
                cap: 1,
                name: (0xA860_7CEC, 0x2500_13CA),
                advancement: butchery_advancement(),
                daily: LevelMap {
                    first: 1,
                    values: vec![1728],
                },
                pool_share: 0.2,
                ..CraftSkillDef::default()
            },
            CraftSkillDef {
                did: TOOLS,
                cap: 500,
                name: (0x2A1C_5B7E, 0x2500_13CA),
                advancement: vec![0, 0, 40, 80, 120, 160, 200, 240, 280, 320, 360, 400],
                daily: LevelMap {
                    first: 1,
                    values: vec![1728],
                },
                pool_share: 0.2,
                ..CraftSkillDef::default()
            },
            butchery_skill(),
        ],
        starting_recipes: vec![KNIFE_RECIPE],
        tool_yields: test_mining_tool_yields().into_iter().collect(),
        gathering: test_gathering(),
        crafts: test_crafts(),
        ..Crafting::default()
    };
    c.recipes.insert(MINES_RECIPE, mines);
    c.recipes.insert(KNIFE_RECIPE, knife);
    c
}

/// A made-up creature template of the test world: a level 2 beetle with 46 health, worth 11
/// experience, that notices players within 20 m and gives up 40 m from home.
pub const TEST_CREATURE: u32 = 0x4700_2224;
/// A made-up item template a test creature drops, and the test loot profile's value and name.
pub const TEST_ITEM: u32 = 0x4700_2108;
pub const TEST_PROFILE: u32 = 0x19B;
pub const TEST_PROFILE_NAME: &str = "GP_TestBeetleHoard";

/// A template of the test world with made-up looks.
#[must_use]
pub fn test_template(
    id: u32,
    package: u32,
    props: yalain_content::Props,
) -> yalain_content::Template {
    yalain_content::Template {
        id,
        description: yalain_content::Description {
            name_text: None,
            package,
            look: 0x1F00_0000 | (id & 0xFFFF),
            enter_fx: 0x4100_0010,
            scale: None,
            name: None,
            numbers: [0; 6],
            source: "made up for the tests".into(),
        },
        facts: yalain_content::Facts {
            level: props
                .int("GameplayStatistics_Level")
                .and_then(|v| i32::try_from(v).ok()),
            max_health: props
                .int("GameplayStatistics_MaxHealth")
                .and_then(|v| i32::try_from(v).ok()),
            ..yalain_content::Facts::default()
        },
        props,
    }
}

/// A race's starting weapon as the September 2013 install describes it (its qualities and its
/// class's code), for tests without the install.
#[derive(Debug, Clone, Copy)]
pub struct StartingWeapon {
    pub template: u32,
    /// Its script package and look.
    pub package: u32,
    pub look: u32,
    /// What it is wielded as.
    pub implement: u32,
    /// The table of its name and description.
    pub table: u32,
    /// The races it is for (none: any).
    pub races: u32,
    /// Where it may go and hangs: valid, preferred, precluded, primary, secondary.
    pub places: [u32; 5],
    /// Its stances: alone, with a shield, with a second weapon.
    pub stances: [u32; 3],
}

/// The races' starting weapons, as [`StartingWeapon`] gives each.
pub const STARTING_WEAPONS: [StartingWeapon; 9] = {
    use yalain_world::skill_use::implement as im;
    const BOW_MODES: [u32; 3] = [0x4100_0010; 3];
    const STAFF_MODES: [u32; 3] = [0x4100_0011; 3];
    const SWORD_MODES: [u32; 3] = [0x4100_000A, 0x4100_000B, 0x4100_000E];
    const TWO_HANDS: [u32; 5] = [64, 64, 128, 1, 2];
    const ONE_HAND: [u32; 5] = [192, 64, 0, 1, 0x4000_0006];
    #[allow(clippy::too_many_arguments)]
    const fn w(
        template: u32,
        package: u32,
        look: u32,
        implement: u32,
        table: u32,
        races: u32,
        places: [u32; 5],
        stances: [u32; 3],
    ) -> StartingWeapon {
        StartingWeapon {
            template,
            package,
            look,
            implement,
            table,
            races,
            places,
            stances,
        }
    }
    [
        w(
            0x4700_051B,
            0x1067,
            0x1F00_0063,
            im::BOW,
            0x2500_0184,
            1,
            [64, 64, 128, 2, 1],
            BOW_MODES,
        ),
        w(
            0x4700_051C,
            0x1145,
            0x1F00_0744,
            im::SWORD,
            0x2500_1A66,
            0,
            ONE_HAND,
            SWORD_MODES,
        ),
        w(
            0x4700_051D,
            0x1141,
            0x1F00_02A6,
            im::STAVE,
            0x2500_0C88,
            3,
            TWO_HANDS,
            STAFF_MODES,
        ),
        w(
            0x4700_0515,
            0x1151,
            0x1F00_0057,
            im::SWORD,
            0x2500_01BA,
            0,
            ONE_HAND,
            SWORD_MODES,
        ),
        w(
            0x4700_0516,
            0x1096,
            0x1F00_0321,
            im::HAMMER,
            0x2500_0CBD,
            2,
            [192, 64, 0, 4, 16],
            BOW_MODES,
        ),
        w(
            0x4700_0517,
            0x1128,
            0x1F00_0742,
            im::STAVE,
            0x2500_1A61,
            3,
            TWO_HANDS,
            STAFF_MODES,
        ),
        w(
            0x4700_0521,
            0x1085,
            0x1F00_005D,
            im::DRUM,
            0x2500_0C8C,
            4,
            [64, 64, 128, 3, 3],
            STAFF_MODES,
        ),
        w(
            0x4700_0522,
            0x113B,
            0x1F00_02AE,
            im::SPEAR,
            0x2500_0C9E,
            4,
            [64, 64, 0, 4, 2],
            BOW_MODES,
        ),
        w(
            0x4700_0523,
            0x115D,
            0x1F00_02B9,
            im::SWORD,
            0x2500_0CA8,
            0,
            ONE_HAND,
            SWORD_MODES,
        ),
    ]
};

/// A starting weapon's template, as [`STARTING_WEAPONS`] gives it: what its qualities and class say
/// (each worth 1, at least level 1, damage 9 with variance 0.24, speed 70, vigor 4), and how it is
/// drawn.
///
/// # Panics
/// The template is not a starting weapon.
#[must_use]
pub fn starting_weapon(template: u32) -> yalain_content::Template {
    use yalain_content::Prop;
    use yalain_world::profile::item_line;
    let w = STARTING_WEAPONS
        .into_iter()
        .find(|w| w.template == template)
        .expect("a starting weapon");
    let mut props = yalain_content::Props::default();
    let int = |v: u32| Prop::Int(i64::from(v));
    props
        .set("Name", Prop::Str(item_line::NAME, w.table))
        .set("Description", Prop::Str(item_line::DESCRIPTION, w.table))
        .set("Item_ImplementType", int(w.implement))
        .set(yalain_content::props::EXTRACTABLE, Prop::Bool(true))
        .set("Item_Value", Prop::Int(1))
        .set("Usage_MinLevel", Prop::Int(1))
        .set("Usage_MinLevel_OfClass", Prop::Bool(true))
        .set("Weapon_Damage", Prop::Int(9))
        .set("Weapon_Variance", Prop::Float(0.24))
        .set("Weapon_Speed", Prop::Int(70))
        .set("Weapon_VigorCost", Prop::Int(4));
    let places = [
        "Item_ValidInventoryLocations",
        "Item_PreferredInventoryLocation",
        "Item_PrecludedInventoryLocations",
        "Item_PrimaryParentingLocation",
        "Item_SecondaryParentingLocation",
    ];
    for (name, v) in places.into_iter().zip(w.places) {
        props.set(name, int(v));
    }
    let stances = [
        "Weapon_SingleWeaponStance",
        "Weapon_ShieldStance",
        "Weapon_TwoWeaponStance",
    ];
    for (name, v) in stances.into_iter().zip(w.stances) {
        props.set(name, int(v));
    }
    if w.races != 0 {
        props.set("Usage_RequiredRace", Prop::Word(w.races));
    }
    // The entity each is drawn as and its appearance as it lies.
    const DRAWN: [(u32, u32, u32); 9] = [
        (0x4700_051B, 0x4700_00D5, 0x2000_0154),
        (0x4700_051C, 0x4700_09F6, 0x2000_0197),
        (0x4700_051D, 0x4700_0362, 0x2000_0133),
        (0x4700_0515, 0x4700_00D3, 0x2000_019C),
        (0x4700_0516, 0x4700_038A, 0x2000_0168),
        (0x4700_0517, 0x4700_09F4, 0x2000_0186),
        (0x4700_0521, 0x4700_00D4, 0x2000_015A),
        (0x4700_0522, 0x4700_036A, 0x2000_0191),
        (0x4700_0523, 0x4700_0375, 0x2000_01A1),
    ];
    if let Some((_, entity, appearance)) = DRAWN.iter().find(|d| d.0 == template) {
        props
            .set(yalain_content::props::LOOK_ENTITY, Prop::Word(*entity))
            .set(
                yalain_content::props::PILE_APPEARANCE,
                Prop::Word(*appearance),
            );
    }
    let mut t = test_template(w.template, w.package, props);
    t.description.look = w.look;
    t
}

/// What the test world plays: one beetle template, the item it drops, and its loot profile.
#[must_use]
pub fn test_catalog() -> yalain_content::Catalog {
    use yalain_content::Prop;
    let mut beetle = yalain_content::Props::default();
    beetle
        .set("GameplayStatistics_Level", Prop::Int(2))
        .set("GameplayStatistics_MaxHealth", Prop::Int(46))
        .set("GameplayStatistics_MaxVigor", Prop::Int(46))
        .set("GameplayStatistics_DeathExperience", Prop::Int(11))
        .set("AICombat_NaturalDamage", Prop::Float(10.0))
        .set("AICombat_NaturalVariance", Prop::Float(0.5))
        .set("AI_PerceptionRadius", Prop::Float(20.0))
        .set("AI_HomesickRadius", Prop::Float(40.0))
        .set("NPC_DeathLootProfile", Prop::Word(TEST_PROFILE));
    let mut c = yalain_content::Catalog::default();
    c.insert(test_template(TEST_CREATURE, 0x1169, beetle));
    c.insert(test_template(
        TEST_ITEM,
        0x200,
        yalain_content::Props::default(),
    ));
    c.profiles.insert(TEST_PROFILE, TEST_PROFILE_NAME.into());
    c
}

/// A camp of the test world: `n` beetles at spots of the test hall's first copy, beside where a
/// character starts, replaced 60 s after each death.
#[must_use]
pub fn test_camp(n: u32) -> yalain_content::Camp {
    yalain_content::Camp {
        id: "test".into(),
        cell: 0x0299_0109,
        origin: [65.0, 240.0, -44.6],
        radius: 0.0,
        population: n,
        regen: 60.0,
        templates: vec![(TEST_CREATURE, 1)],
        spots: vec![
            (0x0299_0109, [65.0, 240.0, -44.6]),
            (0x0299_0109, [66.0, 244.0, -44.6]),
        ],
        placed: "authored for the tests".into(),
        confidence: "authored".into(),
        moves: yalain_content::CampMoves::default(),
        name: None,
    }
}

/// The test world's loot: the beetle's profile always leaves one test item.
#[must_use]
pub fn test_loot() -> yalain_content::LootTable {
    yalain_content::LootTable {
        profiles: vec![yalain_content::LootProfile {
            name: TEST_PROFILE_NAME.into(),
            counts: vec![0.0, 1.0],
            items: vec![(TEST_ITEM, 1)],
            extras: Vec::new(),
            placed: "authored for the tests".into(),
            confidence: "authored".into(),
            chest: None,
        }],
        treasures: Vec::new(),
        pools: yalain_content::pools::Pools::default(),
        values: std::collections::BTreeMap::new(),
        finds: Vec::new(),
        units: std::collections::BTreeMap::new(),
    }
}

/// Ground made up for a test: the land at one height everywhere if any, and the interior cells each
/// listed cell sees and those its doorways join.
#[derive(Debug, Default)]
pub struct TestGround {
    pub land: Option<f32>,
    /// The water's surface over every outdoor block (none: no water anywhere).
    pub water: Option<f32>,
    pub sees: std::collections::BTreeMap<u32, Vec<u32>>,
    pub joins: std::collections::BTreeMap<u32, Vec<u32>>,
}

impl TestGround {
    /// Ground whose cells see the others as listed: `(cell, the cells it sees)`.
    #[must_use]
    pub fn seeing(cells: &[(u32, &[u32])]) -> Self {
        Self {
            sees: cells.iter().map(|(c, v)| (*c, v.to_vec())).collect(),
            ..Self::default()
        }
    }

    /// A room: the cells its doorways join and those it sees.
    #[must_use]
    pub fn with_room(mut self, cell: u32, joins: &[u32], sees: &[u32]) -> Self {
        self.joins.insert(cell, joins.to_vec());
        self.sees.insert(cell, sees.to_vec());
        self
    }
}

impl yalain_world::Ground for TestGround {
    fn height(&self, _cell: u32, _origin: [f32; 3]) -> Option<f32> {
        self.land
    }

    fn water(&self, _cell: u32) -> Option<f32> {
        self.water
    }

    fn sees(&self, cell: u32) -> Option<&[u32]> {
        self.sees.get(&cell).map(Vec::as_slice)
    }

    fn joins(&self, cell: u32) -> Option<&[u32]> {
        self.joins.get(&cell).map(Vec::as_slice)
    }
}

/// Ground that rises a meter for every five east, everywhere.
#[derive(Debug)]
pub struct Slope;

impl yalain_world::Ground for Slope {
    fn height(&self, _cell: u32, origin: [f32; 3]) -> Option<f32> {
        Some(origin[0] * 0.2)
    }
}

/// A client on the harness's wire that the caller holds (a whole client, say), stepped with the
/// server by [`Harness::step_with`].
pub trait Peer {
    /// Its address on the wire.
    fn addr(&self) -> SocketAddr;
    /// A datagram for it.
    fn on_datagram(&mut self, from: SocketAddr, bytes: &[u8], now: LocalTime);
    /// Its turn at `now`: what it sends, and where.
    fn tick(&mut self, now: LocalTime) -> Vec<(SocketAddr, Vec<u8>)>;
}

/// The server, its network, its clients and the clock.
#[derive(Debug)]
pub struct Harness<S: Store = MemoryStore> {
    pub net: ServerNet,
    pub server: Server<S>,
    pub wire: MemoryNet,
    pub bots: Vec<Bot>,
    /// The transport's clock.
    pub now: LocalTime,
    /// Seconds since 1970, as the server's store sees them.
    pub unix: i64,
    unix_carry: f64,
}

impl Harness<MemoryStore> {
    /// A server with an in-memory store, the default settings and the test bodies. Its dice are
    /// the default seed's, or `YALAIN_TEST_SEED`'s when that is set (hex with `0x`, or decimal;
    /// `_` allowed), so a run under another seed shows a test that passes only on a lucky draw.
    ///
    /// # Panics
    ///
    /// When `YALAIN_TEST_SEED` is set to something that is not a number.
    #[must_use]
    pub fn new() -> Self {
        let mut cfg = ServerConfig::default();
        if let Some(seed) = test_seed() {
            cfg.seed = seed;
        }
        Self::with(cfg, MemoryStore::default(), test_rules())
    }
}

/// The seed `YALAIN_TEST_SEED` names, if it is set.
fn test_seed() -> Option<u64> {
    let raw = std::env::var("YALAIN_TEST_SEED").ok()?;
    let digits = raw.trim().replace('_', "");
    let seed = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => digits.parse(),
    };
    Some(seed.unwrap_or_else(|_| panic!("YALAIN_TEST_SEED is not a number: {raw:?}")))
}

impl Default for Harness<MemoryStore> {
    fn default() -> Self {
        Self::new()
    }
}

use yalain_content::{PetKind, PetWhom};

/// The kinds of pet the test world's rows would name, each with what a test expects of it.
#[must_use]
pub fn test_pet_kinds() -> Vec<PetKind> {
    vec![
        // The Lasher.
        PetKind::new(0x7000_0805, 0x4700_0846, 1096, &LASHER_HEALTH).hits_for(0.075, 0.45, 0.78),
        // The Shreth.
        PetKind::new(0x7000_092C, 0x4700_0863, 1096, &[]).hits_for(0.047, 0.35, 0.77),
        // The Sand Warrior, Sand Fiend and Sand Fury.
        PetKind::new(0x7000_082D, 0x4700_084B, 1096, &[]).hits_for(0.08, 0.35, 0.84),
        PetKind::new(0x7000_082C, 0x4700_084A, 1096, &[]).hits_for(0.08, 0.35, 0.84),
        PetKind::new(0x7000_082E, 0x4700_084C, 1096, &[]).hits_for(0.08, 0.35, 0.84),
        // The Volcanic Rift: it stays where it is made, its fire falling on all near where it
        // lands; it leaves no corpse.
        PetKind::new(0x7000_0830, 0x4700_084E, 1184, &[])
            .hits_for(0.035, 0.5, 0.73)
            .staying()
            .landing_on_all_within(10.0)
            .corpse(None),
        // The Large and Small Turrets: they stay, cannot be set down indoors.
        PetKind::new(0x7000_08B7, 0x4700_0851, 3128, &[])
            .hits_for(0.07, 0.5, 0.75)
            .staying()
            .outdoors_only()
            .corpse(Some(2.8)),
        PetKind::new(0x7000_08BD, 0x4700_0853, 3128, &[])
            .hits_for(0.05, 0.5, 0.75)
            .staying()
            .outdoors_only()
            .corpse(Some(2.8)),
        // The Taunt Orb (its strikes taunt; its skill does no harm) and Axe Orb (four hits a swing).
        PetKind::new(0x7000_1F1F, 0x4700_083E, 1096, &[])
            .taunting()
            .corpse(Some(1.1)),
        PetKind::new(0x7000_1F1D, 0x4700_083D, 1096, &[])
            .hits_for(0.08, 0.35, 0.8)
            .hits_a_swing(4),
        // Living Armor.
        PetKind::new(0x7000_1F22, 0x4700_0840, 1096, &[]).hits_for(0.04, 0.35, 0.8),
        // The mercenaries, known by their contracts: see [`mercenary`].
        PetKind::new(mercenary::CRAFTER, 0x4700_3453, 1096, &[])
            .hits_for(0.05, 0.1, 0.8)
            .hired(mercenary::HIRE),
        PetKind::new(mercenary::KEEPER, 0x4700_3455, 1096, &[])
            .hits_for(0.05, 0.1, 0.8)
            .hired(mercenary::HIRE)
            .tending(mercenary::tends(PetWhom::OwnersPets)),
        PetKind::new(mercenary::MEDIC, 0x4700_3457, 1096, &[])
            .hits_for(0.05, 0.1, 0.8)
            .hired(mercenary::HIRE)
            .tending(mercenary::tends(PetWhom::Owner)),
    ]
}

/// Mercenaries, hired by contract. The numbers here are this server's own: the summons they would
/// run are in no data the server holds, nothing recorded shows one, and each is meant to be changed
/// when something better is known. A contract hires at once as it is bought, dismisses the mercenary
/// before it (one at a time, as its text says) and is used up. The mercenary follows and fights as a
/// pet does, on its template's own numbers; a medic tends its owner, a keeper its owner's other pets.
/// It ends after an hour, with its owner's death or with its owner leaving the world.
pub mod mercenary {
    use yalain_content::{PetHire, PetTends, PetWhom};

    /// The contracts' templates, which also name their kinds.
    pub const CRAFTER: u32 = 0x4700_18D1;
    pub const KEEPER: u32 = 0x4700_18D2;
    pub const MEDIC: u32 = 0x4700_18D3;
    /// Its class of pet, apart from every class a skill summons.
    pub const CLASS: u32 = 0x10_0000;
    /// How long it stays, in seconds.
    pub const SECONDS: f64 = 3600.0;
    /// Its level, its template's, and the spellcraft it tends at.
    pub const LEVEL: f32 = 20.0;
    /// How often it may tend, in seconds, the share of whole health below which it does, and the
    /// effect it tends with (a healer's plain heal).
    pub const TENDS_EVERY: f64 = 30.0;
    pub const TENDS_BELOW: f32 = 0.75;
    pub const TEND_EFFECT: u32 = 0x7000_0772;
    /// A hiring's terms.
    pub const HIRE: PetHire = PetHire {
        class: CLASS,
        seconds: SECONDS,
        level: LEVEL,
    };
    /// A mercenary's tending of someone.
    #[must_use]
    pub const fn tends(whom: PetWhom) -> PetTends {
        PetTends {
            whom,
            effect: TEND_EFFECT,
            every: TENDS_EVERY,
            below: TENDS_BELOW,
        }
    }
}

/// The Lasher's greatest health at its summoner's ratings (2017's: 29, 52, 53 and 54).
pub const LASHER_HEALTH: [(i32, i32); 4] = [(29, 663), (52, 1762), (53, 1813), (54, 1863)];

/// The template of a forager's food, which the test world's item rows have wear by its uses.
pub const FOOD: u32 = 0x4700_0845;

/// The test world's item rows, as the world's rows give them: a forager's food (two heals at the
/// spellcraft of 40, the drink, five uses) and the training hall's three potions (one effect each
/// at the spellcraft of 1, the drink); the four greater trumps whose pictures are known and the two
/// Shi who show the Shaper Architect's book; and the Shaper's Guide for every new character.
#[must_use]
pub fn test_item_rows() -> yalain_content::item_rows::ItemRows {
    use yalain_content::item_rows::{ItemRows, ItemUse, Shows};
    const DRINK: u32 = 0x4100_0023;
    let potion = |template, state| ItemUse {
        template,
        effects: vec![(state, 1.0)],
        behavior: Some(DRINK),
        wears: None,
    };
    let uses = [
        ItemUse {
            template: FOOD,
            effects: vec![(0x6F00_2255, 40.0), (0x6F00_2251, 40.0)],
            behavior: Some(DRINK),
            wears: Some(5),
        },
        potion(0x4700_1AEE, 0x7000_0A13),
        potion(0x4700_1AEF, 0x7000_0A00),
        potion(0x4700_1AF0, 0x7000_09FD),
    ];
    ItemRows {
        uses: uses.into_iter().map(|u| (u.template, u)).collect(),
        books: [
            (0x4700_13C1, Shows::Picture(0x4100_91EC)),
            (0x4700_13CE, Shows::Picture(0x4100_91F0)),
            (0x4700_13D2, Shows::Picture(0x4100_91F2)),
            (0x4700_13DC, Shows::Picture(0x4100_91F7)),
            (0x4700_3367, Shows::Book(0x2500_2C90)),
            (0x4700_3375, Shows::Book(0x2500_2C90)),
        ]
        .into_iter()
        .collect(),
        start_items: [(0x4700_06CD, 1)].into_iter().collect(),
        ..ItemRows::default()
    }
}

/// The effect the patrolling guards of the turrets' base put on a player they see, and the turrets
/// that take on only its holders, of the class it makes hate its holder.
pub const MARK: u32 = 0x6F00_1F31;
pub const MARKED_ONLY: u32 = 0x4700_2C40;
pub const MARK_HATED_BY: u32 = 0x75;

/// The guards that mark the players they see, and the lines they say as they do, by race: of a
/// human, a Lugian, a Tumerok, a Drudge and an Empyrean.
pub const MARKERS: [u32; 14] = [
    0x4700_278F,
    0x4700_2791,
    0x4700_2792,
    0x4700_2794,
    0x4700_2795,
    0x4700_2796,
    0x4700_2797,
    0x4700_2798,
    0x4700_2799,
    0x4700_279A,
    0x4700_279B,
    0x4700_279C,
    0x4700_279D,
    0x4700_279E,
];
pub const MARK_LINES: [(u32, u32); 5] = [
    (1, 0xC9EA_911E),
    (2, 0x4DE5_0D1C),
    (4, 0xCBF7_8EB2),
    (8, 0xCB63_9BF8),
    (16, 0xF5F6_899E),
];
pub const MARK_TABLE: u32 = 0x2500_261D;

/// The test world's creature rows, as the world's rows give them: the 28 concealing rows (24
/// effects, four of them for two classes each), the five healers' behavior tables, the five friend
/// tables that never attack a player first, the start area's six shooters' rhythms, the 14 guards
/// that mark the players they see and the one turret that takes on only those marked.
#[must_use]
pub fn test_creature_rows() -> yalain_content::creature_rows::CreatureRows {
    use yalain_content::creature_rows::{CreatureRows, Mark, Regard, Rhythm};
    const SPARES: [(u32, Option<u32>); 12] = [
        (0x6F00_1C46, Some(0x17)),
        (0x6F00_1D4A, Some(0x1D)),
        (0x7000_0701, Some(0x1D)),
        (0x6F00_1EEB, Some(0x0E)),
        (0x7000_0713, Some(0x0E)),
        (0x6F00_0DC9, Some(0x3C)),
        (0x7000_1D76, Some(0x3C)),
        (0x6F00_19F1, Some(0x59)),
        (0x6F00_2049, Some(0x46)),
        (0x6F00_2049, Some(0x43)),
        (0x6F00_204B, Some(0x45)),
        (0x6F00_204B, Some(0x44)),
    ];
    const HATES: [(u32, Option<u32>); 16] = [
        (0x6F00_1D4C, Some(0x16)),
        (0x7000_0703, Some(0x16)),
        (0x6F00_1EE8, Some(0x0E)),
        (0x7000_0710, Some(0x0E)),
        (0x6F00_1D2E, Some(0x6F)),
        (0x7000_1DAE, Some(0x6F)),
        (0x6F00_20BC, Some(0x06)),
        (0x7000_1EB8, Some(0x06)),
        (0x6F00_0D8C, None),
        (0x7000_1CB3, None),
        (0x6F00_1C48, Some(0x78)),
        (0x6F00_1C77, Some(0x46)),
        (0x6F00_1C77, Some(0x43)),
        (0x6F00_1C78, Some(0x45)),
        (0x6F00_1C78, Some(0x44)),
        (MARK, Some(MARK_HATED_BY)),
    ];
    let rhythm = |gap, windup| Rhythm { gap, windup };
    let concealing = SPARES
        .iter()
        .map(|k| (*k, Regard::Spares))
        .chain(HATES.iter().map(|k| (*k, Regard::Hates)))
        .collect();
    CreatureRows {
        concealing,
        heals_kin: [
            "NPCTable_DrudgeGloom",
            "NPCTable_BurunLeader",
            "NPCTable_MoarsmanHealer",
            "NPCTable_MimbuHealer",
            "NPCTable_Crone",
        ]
        .into_iter()
        .map(|n| (n.to_string(), true))
        .collect(),
        skips: std::collections::BTreeMap::new(),
        attacks_first: [0x18, 0x0E, 0x23, 0x38, 0x35]
            .into_iter()
            .map(|t| (t, false))
            .collect(),
        rhythms: [
            (0x4700_2398, rhythm(2.37, 0.79)),
            (0x4700_23A0, rhythm(2.37, 0.79)),
            (0x4700_2963, rhythm(1.33, 0.45)),
            (0x4700_296C, rhythm(1.33, 0.45)),
            (0x4700_29EE, rhythm(1.63, 0.98)),
            (0x4700_21BE, rhythm(3.58, 1.14)),
        ]
        .into_iter()
        .collect(),
        marks: MARKERS
            .into_iter()
            .map(|t| {
                let lines = MARK_LINES
                    .iter()
                    .map(|(race, string)| (Some(*race), (*string, MARK_TABLE)))
                    .collect();
                (
                    t,
                    Mark {
                        effect: MARK,
                        lines,
                    },
                )
            })
            .collect(),
        only_hated: [MARKED_ONLY].into_iter().collect(),
        no_victory: std::collections::BTreeSet::new(),
        fights: std::collections::BTreeMap::new(),
        kept_out: std::collections::BTreeMap::new(),
        aligned: std::collections::BTreeMap::new(),
        safe_passage: Vec::new(),
        effects: Vec::new(),
        idle_every: std::collections::BTreeMap::new(),
        notice_idle: std::collections::BTreeMap::new(),
        special_weights: std::collections::BTreeMap::new(),
        special_terms: std::collections::BTreeMap::new(),
    }
}

/// What the test world's summoning skills allow: a test's own skill as a Lasher's, a turret's two.
#[must_use]
pub fn test_pet_limits() -> Vec<(u32, Vec<(usize, u32)>)> {
    vec![
        (227, vec![(1, 0x10)]),
        (444, vec![(2, 0x100)]),
        (450, vec![(2, 0x100)]),
    ]
}

/// The mines and map regions the test world's rows would name: the five mining craft skills (crystal,
/// iron, silver, stone, wood), each with its behavior, its hand-made and crude tool, its answers,
/// the node its delving stone conjures, its lodestones by the finder's level (crumbling, brittle,
/// rough, smooth, shining) and a find of 7 uses in 165, a Tessera two in seven; and Linvak's,
/// Omishan's and Osteth's nodes, one of each material.
#[must_use]
pub fn test_gathering() -> yalain_content::gathering::Gathering {
    use yalain_content::gathering::{Gathering, MapRegion, Mine};
    const T: u32 = 0x2500_0CEC;
    let mine = |skill: u32,
                behavior,
                tools: [u32; 2],
                answers: [u32; 2],
                material: &str,
                node,
                l: [u32; 5]| {
        (
            skill,
            Mine {
                skill,
                behavior,
                tools: tools.to_vec(),
                answer: (answers[0], T),
                rich_answer: (answers[1], T),
                delving: Some((format!("Eff_SummonMine_{material}_Delving"), node)),
                lodestones: [0, 25, 40, 55, 70].into_iter().zip(l).collect(),
                find_chance: 7.0 / 165.0,
                finds: vec![(0x4700_052F, 2.0 / 7.0)],
            },
        )
    };
    let region = |name: &str, nodes: [u32; 5]| {
        let key = name.to_ascii_lowercase();
        let nodes = ["Crystal", "Iron", "Silver", "Stone", "Wood"]
            .into_iter()
            .zip(nodes)
            .map(|(m, n)| (format!("Eff_SummonMine_{m}_{name}"), n))
            .collect();
        (key.clone(), MapRegion { region: key, nodes })
    };
    Gathering {
        mines: [
            mine(
                0x6F00_069B,
                0x4100_0149,
                [0x4700_0CB5, 0x4700_0CB6],
                [0x4862_57E3, 0x284F_06B2],
                "Crystal",
                0x4700_0C8A,
                [
                    0x4700_0C1C,
                    0x4700_0C1A,
                    0x4700_0C1D,
                    0x4700_0C1F,
                    0x4700_0C1E,
                ],
            ),
            mine(
                0x6F00_069C,
                0x4100_014D,
                [0x4700_0CC1, 0x4700_0CC2],
                [0x79C2_76DB, 0x53EE_7371],
                "Iron",
                0x4700_0C8C,
                [
                    0x4700_0C16,
                    0x4700_0C14,
                    0x4700_0C17,
                    0x4700_0C19,
                    0x4700_0C18,
                ],
            ),
            mine(
                0x6F00_069D,
                0x4100_014C,
                [0x4700_0CBF, 0x4700_0CC0],
                [0xEECA_8C2F, 0xF862_249F],
                "Silver",
                0x4700_0C8E,
                [
                    0x4700_0C04,
                    0x4700_0C02,
                    0x4700_0C05,
                    0x4700_0C07,
                    0x4700_0C06,
                ],
            ),
            mine(
                0x6F00_069E,
                0x4100_0149,
                [0x4700_0CC3, 0x4700_0CC4],
                [0x8EA1_7A36, 0xDAF5_223D],
                "Stone",
                0x4700_0C90,
                [
                    0x4700_0C0A,
                    0x4700_0C08,
                    0x4700_0C0B,
                    0x4700_0C0D,
                    0x4700_0C0C,
                ],
            ),
            mine(
                0x6F00_069F,
                0x4100_014A,
                [0x4700_0CB9, 0x4700_0CBA],
                [0xF742_62DC, 0xF742_62DC],
                "Wood",
                0x4700_0C92,
                [
                    0x4700_0C10,
                    0x4700_0C0E,
                    0x4700_0C11,
                    0x4700_0C13,
                    0x4700_0C12,
                ],
            ),
        ]
        .into(),
        map_regions: [
            region(
                "Linvak",
                [
                    0x4700_0C97,
                    0x4700_0C98,
                    0x4700_0C99,
                    0x4700_0C9A,
                    0x4700_0C9B,
                ],
            ),
            region(
                "Omishan",
                [
                    0x4700_0CA1,
                    0x4700_0CA2,
                    0x4700_0CA3,
                    0x4700_0CA4,
                    0x4700_0CA5,
                ],
            ),
            region(
                "Osteth",
                [
                    0x4700_0CA6,
                    0x4700_0CA7,
                    0x4700_0CA8,
                    0x4700_0CA9,
                    0x4700_0CAA,
                ],
            ),
        ]
        .into(),
    }
}

/// The totems the test world's spellbinding makes: of a weapon, a shield, armor.
pub mod totems {
    pub const WEAPON: u32 = 0x4700_0CCB;
    pub const SHIELD: u32 = 0x4700_0CC9;
    pub const ARMOR: u32 = 0x4700_0CC7;
}

/// The crafting work the test world's rows would name: Linvak's, Omishan's and Osteth's five map
/// recipes each (crystal, iron, stone, wood, silver), set waiting five minutes by the effect a
/// drawing puts on and drawn again by their maps' finds, a drawing throwing away the region's held
/// maps by its own effect; the three totems, each with its word; the
/// ten refining recipes' products, each all it takes at level 150.
#[must_use]
pub fn test_crafts() -> yalain_content::crafts::Crafts {
    use yalain_content::crafts::{Crafts, MapRecipes, Refining, Totem};
    use yalain_content::treasure_tables::Sort;
    let map = |region: &str, drawn: u32, found: &str, first: u32, order: [u32; 5]| {
        // Each region's effect that throws away its maps is seven below its drawing's.
        let deletes = drawn - 7;
        (
            region.to_string(),
            MapRecipes {
                region: region.to_string(),
                drawn,
                found: found.to_string(),
                recipes: order.iter().map(|o| first + o).collect(),
                wait: Some(300.0),
                deletes: Some(deletes),
            },
        )
    };
    let refine = |recipe: &str, product: u32| {
        (
            recipe.to_string(),
            Refining {
                recipe: recipe.to_string(),
                product,
                full_at: Some(150),
                start: None,
            },
        )
    };
    Crafts {
        map_recipes: [
            map(
                "linvak",
                0x6F00_170C,
                "Eff_ResetLinvakResetTimers",
                0x6F00_1099,
                [2, 0, 3, 4, 1],
            ),
            map(
                "omishan",
                0x6F00_170D,
                "Eff_ResetOmishanResetTimers",
                0x6F00_1094,
                [2, 0, 3, 4, 1],
            ),
            map(
                "osteth",
                0x6F00_170E,
                "Eff_ResetOstethResetTimers",
                0x6F00_108F,
                [2, 0, 3, 4, 1],
            ),
        ]
        .into(),
        totems: vec![
            Totem {
                sort: Sort::Weapon,
                template: totems::WEAPON,
                word: 0xEE40_CD5E,
            },
            Totem {
                sort: Sort::Shield,
                template: totems::SHIELD,
                word: 0x3B28_4FFE,
            },
            Totem {
                sort: Sort::Armor,
                template: totems::ARMOR,
                word: 0xCED7_169A,
            },
        ],
        refining: [
            refine("SteelRefiningRecipe", 0x4700_0B40),
            refine("DramasticRefiningRecipe", 0x4700_0B46),
            refine("MoonglassRefiningRecipe", 0x4700_08FC),
            refine("RunewoodRefiningRecipe", 0x4700_08DA),
            refine("TukaliteRefiningRecipe", 0x4700_08D3),
            refine("TileRefiningRecipe", 0x4700_0657),
            refine("BlockRefiningRecipe", 0x4700_0658),
            refine("BoardRefiningRecipe", 0x4700_0659),
            refine("BrickRefiningRecipe", 0x4700_0655),
            refine("PlasterRefiningRecipe", 0x4700_0656),
        ]
        .into(),
        recipes: std::collections::BTreeMap::new(),
        combinations: Vec::new(),
    }
}

/// The dye plants the test world's rows would name: the thirteen species, each plant with its
/// seed, pollen (the clear Acromitan has none), plant item and pollen's name; and the two crosses,
/// Berimphur with Hennacin pollen three Siennan seeds, Aurim with Siennan pollen two Colban seeds.
#[must_use]
pub fn test_plants() -> yalain_content::plants::DyePlants {
    use yalain_content::plants::{Cross, DyePlants, Species};
    let species = Species::new;
    let cross = |plant, pollen, seeds, count| Cross {
        plant,
        pollen,
        seeds,
        count,
    };
    DyePlants {
        species: [
            species(
                0x4700_341D,
                0x4700_1452,
                Some(0x4700_1446),
                0x4700_0FF5,
                0x8129_71D6,
            ),
            species(
                0x4700_341F,
                0x4700_1453,
                Some(0x4700_1447),
                0x4700_0FF7,
                0x839B_71D6,
            ),
            species(
                0x4700_3420,
                0x4700_1454,
                Some(0x4700_1448),
                0x4700_0FF9,
                0x811B_71D6,
            ),
            species(0x4700_3421, 0x4700_1455, None, 0x4700_0FFB, 0),
            species(
                0x4700_3422,
                0x4700_1456,
                Some(0x4700_1449),
                0x4700_0FFD,
                0x821B_71D6,
            ),
            species(
                0x4700_3423,
                0x4700_1457,
                Some(0x4700_144A),
                0x4700_0FFF,
                0x801B_71D6,
            ),
            species(
                0x4700_3424,
                0x4700_1458,
                Some(0x4700_144B),
                0x4700_1001,
                0x831B_71D6,
            ),
            species(
                0x4700_3425,
                0x4700_1459,
                Some(0x4700_144C),
                0x4700_1003,
                0x859B_71D6,
            ),
            species(
                0x4700_3426,
                0x4700_145A,
                Some(0x4700_144D),
                0x4700_1005,
                0x829B_71D6,
            ),
            species(
                0x4700_3427,
                0x4700_145B,
                Some(0x4700_144E),
                0x4700_1006,
                0x812B_71D6,
            ),
            species(
                0x4700_3428,
                0x4700_145C,
                Some(0x4700_144F),
                0x4700_1007,
                0x812A_71D6,
            ),
            species(
                0x4700_3429,
                0x4700_145D,
                Some(0x4700_1450),
                0x4700_1009,
                0x851B_71D6,
            ),
            species(
                0x4700_342A,
                0x4700_145E,
                Some(0x4700_1451),
                0x4700_100A,
                0x809B_71D6,
            ),
        ]
        .into_iter()
        .map(|s| (s.plant, s))
        .collect(),
        crosses: [
            cross(0x4700_3420, 0x4700_1451, 0x4700_1453, 3),
            cross(0x4700_3424, 0x4700_1447, 0x4700_1456, 2),
        ]
        .into_iter()
        .map(|c| ((c.plant, c.pollen), c))
        .collect(),
    }
}

/// What the test world's rows say its mining tools yield when they were not made: a hand-made one
/// 6, a crude one 1.
#[must_use]
pub fn test_mining_tool_yields() -> Vec<(u32, u32)> {
    test_gathering()
        .mines
        .values()
        .flat_map(|m| [(m.tools[0], 6), (m.tools[1], 1)])
        .collect()
}

/// The wards the test world's rows would name, by the effect's saved state: the six of fire, what
/// lowers vigor, poison and what lowers armor, as their descriptions say.
#[must_use]
pub fn test_wards() -> std::collections::BTreeMap<u32, yalain_world::effect_defs::Ward> {
    const FIRE: &[u32] = &[48, 1119, 5013];
    const VIGOR: &[u32] = &[49, 5014, 26, 4015, 5043, 5050];
    const POISON: &[u32] = &[53, 5007, 5022, 5046];
    const ARMOR: &[u32] = &[22, 5061];
    let ward = |classes: &[u32], chance: f32| yalain_world::effect_defs::Ward {
        classes: classes.to_vec(),
        effects: Vec::new(),
        chance,
    };
    std::collections::BTreeMap::from([
        (0x6F00_2671, ward(VIGOR, 0.15)),
        (0x6F00_2672, ward(FIRE, 0.15)),
        (0x6F00_2675, ward(POISON, 0.15)),
        (0x6F00_266E, ward(ARMOR, 1.0)),
        (0x6F00_2670, ward(ARMOR, 1.0)),
        (0x6F00_2674, ward(ARMOR, 1.0)),
    ])
}

/// The crowd control immunities the test world's rows would name: each the short effect a use
/// puts on along with it, the long one its end leaves, and the classes the long one keeps off for
/// certain.
pub const TEST_IMMUNITIES: [(u32, u32, &[u32]); 12] = [
    (0x7000_0718, 0x7000_0719, &[52, 5015, 98]),
    (0x7000_071A, 0x7000_071B, &[51, 5017, 99]),
    (0x7000_071C, 0x7000_071D, &[77, 101]),
    (0x7000_071E, 0x7000_071F, &[52, 5015, 51, 5017, 97]),
    (0x7000_0720, 0x7000_0721, &[55, 100]),
    (0x7000_1EDF, 0x7000_1EE0, &[1124]),
    (0x6F00_2103, 0x6F00_2104, &[52, 5015, 98]),
    (0x6F00_2105, 0x6F00_2106, &[51, 5017, 99]),
    (0x6F00_2107, 0x6F00_2108, &[1124]),
    (0x6F00_2109, 0x6F00_210A, &[77, 101]),
    (0x6F00_210B, 0x6F00_210C, &[52, 5015, 51, 5017, 97]),
    (0x6F00_210D, 0x6F00_210E, &[55, 100]),
];

/// The effect rules the test world's rows would name: its wards ([`test_wards`]), Aun Aulatah's
/// tap of a tenth of vitae, the Crystalabra's two points given back to its user and fellows, and
/// the twelve crowd control immunities ([`TEST_IMMUNITIES`]) with their long effects' wards.
#[must_use]
pub fn test_effect_rules() -> yalain_world::effect_defs::EffectRules {
    let mut rules = yalain_world::effect_defs::EffectRules {
        wards: test_wards(),
        vitae_taps: std::collections::BTreeMap::from([(VITAE_TAP, 0.1)]),
        vitae_restores: std::collections::BTreeMap::from([(
            CRYSTALABRA_CURE,
            yalain_world::effect_defs::VitaeRestore {
                points: 2.0,
                most: None,
                fellows: true,
            },
        )]),
        immunities: std::collections::BTreeMap::new(),
        resets: std::collections::BTreeMap::new(),
        untrains: std::collections::BTreeSet::new(),
        skills: std::collections::BTreeMap::new(),
        grants: std::collections::BTreeMap::new(),
        places: std::collections::BTreeMap::new(),
        places_named: std::collections::BTreeMap::new(),
        dispels: std::collections::BTreeMap::new(),
        holds_back: std::collections::BTreeMap::new(),
        picks: std::collections::BTreeMap::new(),
        drops_threat: std::collections::BTreeMap::new(),
    };
    for (short, long, classes) in TEST_IMMUNITIES {
        rules.immunities.insert(short, long);
        rules
            .wards
            .entry(long)
            .or_insert_with(|| yalain_world::effect_defs::Ward {
                classes: classes.to_vec(),
                effects: Vec::new(),
                chance: 1.0,
            });
    }
    rules
}

/// The Crystalabra's cure of vitae, by its saved state.
pub const CRYSTALABRA_CURE: u32 = 0x6F00_0DCC;

/// Aun Aulatah's tap of vitae, by its saved state, and the appearance its state names.
pub const VITAE_TAP: u32 = 0x6F00_1C64;
pub const VITAE_TAP_FX: u32 = 0x4100_030B;

impl<S: Store> Harness<S> {
    /// A server with these settings, store and rules.
    #[must_use]
    pub fn with(cfg: ServerConfig, store: S, rules: CharGenRules) -> Self {
        let now = LocalTime(1000.0);
        let world = SocketAddrV4::new(Ipv4Addr::LOCALHOST, WORLD_PORT);
        // A test puts a player where it needs one by a report; those that test the holding say so.
        let cfg = ServerConfig {
            holds_reports: false,
            ..cfg
        };
        let mut server = Server::new(cfg, store, rules)
            .expect("the store sets ids aside")
            .with_world(test_start(), yalain_content::ContentPack::default());
        server.pets.read_rows(test_pet_kinds(), test_pet_limits());
        server.item_rows = test_item_rows();
        server.creature_rows = test_creature_rows();
        server.skill_table = test_skills();
        server.effect_table = test_effects();
        server.crafting = test_crafting();
        server.plants.kinds = test_plants();
        Self {
            net: ServerNet::new(
                NetConfig::retail_ids(world),
                fixed_stream(0x5EED),
                1.25e8,
                now,
            ),
            server,
            wire: MemoryNet::default(),
            bots: Vec::new(),
            now,
            unix: 1_700_000_000,
            unix_carry: 0.0,
        }
    }

    /// A skill every character holds from now on, as if each had trained it: tests of what a skill
    /// does use those of the test world's table, whoever uses them.
    pub fn all_hold(&mut self, skill: u32) {
        for list in self.server.start.skills.values_mut() {
            if !list.iter().any(|(s, _)| *s == skill) {
                list.push((skill, 0));
            }
        }
    }

    /// Give the server the test world's creatures: a camp of `n` beetles beside the start, and
    /// their loot.
    pub fn add_creatures(&mut self, n: u32) {
        let camp = test_camp(n);
        self.server.catalog = test_catalog();
        self.server.loot = test_loot();
        self.server.spawns.camps.push(camp);
        self.server
            .camps
            .push(yalain_world::spawn::CampState::default());
    }

    /// A new client; returns its index.
    pub fn add_bot(&mut self) -> usize {
        self.add_bot_from(Ipv4Addr::LOCALHOST)
    }

    /// A new client at another address; returns its index.
    pub fn add_bot_from(&mut self, ip: Ipv4Addr) -> usize {
        let i = self.bots.len();
        let port = 50_000 + u16::try_from(i).unwrap_or(0);
        let addr = SocketAddr::V4(SocketAddrV4::new(ip, port));
        self.bots.push(Bot::new(addr, port_addr(Port::LOGIN_EVEN)));
        i
    }

    /// The clock as the server sees it.
    #[must_use]
    pub fn clock(&self) -> Clock {
        Clock {
            local: self.now,
            unix: self.unix,
        }
    }

    /// One step: deliver what is in flight, let the server handle it, run every connection,
    /// advance the clock by [`STEP`].
    pub fn step(&mut self) {
        self.step_by(STEP);
    }

    /// One step that advances the clock by `dt` seconds.
    pub fn step_by(&mut self, dt: f64) {
        self.step_with(dt, &mut []);
    }

    /// One step with other clients on the wire besides the bots ([`Peer`]s the caller holds):
    /// deliver what is in flight, let the server handle it, run every connection and every
    /// client, advance the clock by `dt` seconds.
    pub fn step_with(&mut self, dt: f64, peers: &mut [&mut dyn Peer]) {
        for d in self.wire.take() {
            if let Some(port) = Port::ALL.into_iter().find(|p| port_addr(*p) == d.to) {
                self.net.on_datagram(port, d.from, &d.bytes, self.now);
            } else if let Some(b) = self.bots.iter_mut().find(|b| b.addr == d.to) {
                b.on_datagram(d.from, &d.bytes, self.now);
            } else if let Some(p) = peers.iter_mut().find(|p| p.addr() == d.to) {
                p.on_datagram(d.from, &d.bytes, self.now);
            }
        }
        let clock = self.clock();
        self.server.pump(&mut self.net, clock);
        self.net.tick(self.now);
        for d in self.net.take_datagrams() {
            self.wire.send(port_addr(d.from), d.to, d.bytes);
        }
        for b in &mut self.bots {
            for (to, bytes) in b.tick(self.now) {
                self.wire.send(b.addr, to, bytes);
            }
        }
        for p in peers.iter_mut() {
            let from = p.addr();
            for (to, bytes) in p.tick(self.now) {
                self.wire.send(from, to, bytes);
            }
        }
        self.advance(dt);
    }

    /// Step until the clock reads `t`, at most a second at a time, so the connections keep
    /// talking (acknowledgements, clock and echo) through a long wait.
    pub fn run_to(&mut self, t: LocalTime) {
        while self.now.0 < t.0 {
            self.step_by((t.0 - self.now.0).clamp(STEP, 1.0));
        }
    }

    /// Move the clock on without stepping.
    pub fn advance(&mut self, seconds: f64) {
        self.now = LocalTime(self.now.0 + seconds);
        self.unix_carry += seconds;
        #[allow(clippy::cast_possible_truncation)]
        let whole = self.unix_carry.floor() as i64;
        self.unix += whole;
        #[allow(clippy::cast_precision_loss)]
        let back = whole as f64;
        self.unix_carry -= back;
    }

    /// Step until `done` holds, at most `max_steps` times. Returns whether it held.
    pub fn run_until(&mut self, max_steps: usize, mut done: impl FnMut(&Self) -> bool) -> bool {
        for _ in 0..max_steps {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    /// Step `n` times.
    pub fn run(&mut self, n: usize) {
        for _ in 0..n {
            self.step();
        }
    }
}

/// Every test of the world holds this at its end: each client took every object's visual messages
/// in turn, none waiting for a stamp that never came, none carrying a visual stamp outside the
/// visual kind, and no object made at a stamp before one already sent about it.
impl<S: Store> Drop for Harness<S> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        for (b, bot) in self.bots.iter().enumerate() {
            let mut order = invariants::VisualOrder::new();
            for r in bot.inbox.iter().filter(|r| r.world) {
                order.see(r.blob_id, &r.bytes);
            }
            assert_eq!(
                (order.held(), order.misrouted(), order.behind()),
                (Vec::new(), Vec::new(), Vec::new()),
                "client {b}: the visual messages it holds, those sent outside the visual kind, and the \
                 makings sent behind a stamp already sent"
            );
        }
    }
}
