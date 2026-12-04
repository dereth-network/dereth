//! Behaviour: none (tooling: the world editor's stamps, over a small set of files)

use std::path::Path;

use dereth_primitives::{DataId, Quat, Vec3};
use lyceum_foundry::compile::Field;
use lyceum_foundry::edit::{Op, Session, VertexSet, Weenie};
use lyceum_foundry::source::{Height, Place, Rotation};
use lyceum_foundry::stamp::{Stamp, StampSpawn, StampStatic, StampVertex};

use crate::common::{Fixture, HOME, SETUP};

fn open(f: &Fixture, world: &Path) -> Session {
    let mut s = Session::open(world, &f.dats(), None).unwrap();
    s.set_today("2026-10-18 00:00:00");
    s
}

fn set(gx: u32, gy: u32, field: Field, value: u16) -> VertexSet {
    VertexSet {
        gx,
        gy,
        field,
        value,
    }
}

/// A copied rectangle is put down elsewhere as it was: each vertex's height, terrain, scene and
/// road, the static on it as high above the new ground and turned as it was, and the spawn on it,
/// all as one step the history calls a paste; undo takes all of it back.
#[test]
fn a_pasted_stamp_puts_the_land_and_what_stands_on_it_down_elsewhere_as_one_step() {
    let f = Fixture::new("stamp-paste");
    let world = f.world();
    let mut s = open(&f, &world);
    // In HOME, vertices (9, 9) to (12, 11): a raised, painted patch with a road through it.
    let mut sets = Vec::new();
    for gx in 9..=12 {
        for gy in 9..=11 {
            sets.push(set(
                gx,
                gy,
                Field::Height,
                u16::try_from(40 + gx - 9 + gy - 9).unwrap(),
            ));
            sets.push(set(gx, gy, Field::Terrain, 7));
        }
        sets.push(set(gx, 10, Field::Road, 1));
    }
    sets.push(set(10, 11, Field::Scene, 3));
    s.apply(&Op::SetVertices(sets)).unwrap();
    // A static and a spawn on it: HOME's corner is vertex (8, 8), world meters (192, 192).
    s.apply(&Op::PlaceStatic {
        landblock: HOME,
        model: DataId(SETUP),
        at: Place {
            x: 40.0,
            y: 30.0,
            z: Height::Ground,
        },
        rotation: Rotation::Heading(30.0),
        name: None,
    })
    .unwrap();
    s.apply(&Op::PlaceSpawn {
        landblock: HOME,
        weenie: Weenie::Class(7924),
        origin: Vec3::new(50.0, 40.0, 5.0),
        heading: 90.0,
    })
    .unwrap();
    let stamp = Stamp::copy(&s, (12, 11), (9, 9), true);
    assert_eq!((stamp.w, stamp.h, stamp.vertices.len()), (3, 2, 12));
    assert_eq!(
        stamp
            .statics
            .iter()
            .filter(|t| t.model == DataId(SETUP))
            .count(),
        1
    );
    assert_eq!(stamp.spawns.len(), 1);
    let steps = s.history().0;
    // Down at vertex (17, 17), in 0x0202: offset (8, 8).
    let applied = stamp.paste(&mut s, (17, 17)).unwrap();
    assert!(applied.touched.landblocks.contains(&0x0202));
    assert_eq!(s.history().0, steps + 1, "one step");
    let (done, _) = s.history_steps();
    let last = done.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.detail.as_str()),
        ("paste", "0202")
    );
    for gx in 9..=12 {
        for gy in 9..=11 {
            let (a, b) = (s.vertex(gx, gy).unwrap(), s.vertex(gx + 8, gy + 8).unwrap());
            assert_eq!(
                (a.height, a.terrain, a.scene, a.road),
                (b.height, b.terrain, b.scene, b.road),
                "({gx}, {gy})"
            );
        }
    }
    // The static: 0x0202's meters (40, 30) is where (8, 8) vertices of 24 m put it.
    let info = s.statics(0x0202).expect("a statics record");
    let placed = info
        .objects
        .iter()
        .find(|o| o.id == DataId(SETUP))
        .expect("the static");
    assert!(
        (placed.frame.origin.x - 40.0).abs() < 1e-3 && (placed.frame.origin.y - 30.0).abs() < 1e-3
    );
    // On the ground as the first stands on its own: the same land under both.
    let first = s.statics(HOME).unwrap();
    let first = first
        .objects
        .iter()
        .find(|o| (o.frame.origin.x - 40.0).abs() < 1e-3 && (o.frame.origin.y - 30.0).abs() < 1e-3)
        .unwrap();
    assert!(
        (placed.frame.origin.z - first.frame.origin.z).abs() < 0.05,
        "on the ground: {:?} against {:?}",
        placed.frame.origin,
        first.frame.origin
    );
    let heading = dereth_primitives::frame::get_heading(&placed.frame);
    assert!((heading - 30.0).abs() < 0.01, "{heading}");
    let spawned = s
        .spawns()
        .into_iter()
        .filter(|sp| sp.cell >> 16 == 0x0202)
        .count();
    assert_eq!(spawned, 1);
    s.undo().unwrap();
    assert!(s.spawns().into_iter().all(|sp| sp.cell >> 16 != 0x0202));
    assert!(s
        .statics(0x0202)
        .is_none_or(|i| i.objects.iter().all(|o| o.id != DataId(SETUP))));
    assert_ne!(s.vertex(17, 18).unwrap().terrain, 7, "the land back");
}

fn sample() -> Stamp {
    Stamp {
        w: 3,
        h: 1,
        spacing: 24.0,
        steps: 8,
        vertices: vec![
            StampVertex {
                dx: 0,
                dy: 0,
                height: 40,
                terrain: 7,
                scene: 2,
                road: 0,
            },
            StampVertex {
                dx: 3,
                dy: 1,
                height: 41,
                terrain: 9,
                scene: 0,
                road: 1,
            },
        ],
        statics: vec![StampStatic {
            model: DataId(SETUP),
            at: [12.5, 6.25],
            above: 1.5,
            rotation: Quat::from_heading(30.0),
        }],
        spawns: vec![StampSpawn {
            weenie: Weenie::Symbol("sample:guide".into()),
            at: [60.0, 12.0],
            above: 0.0,
            heading: 45.0,
        }],
    }
}

/// A quarter turn clockwise: the size swaps, a vertex `(dx, dy)` goes to `(dy, w - dx)`, a thing's
/// place turns about the stamp the same way and its heading by 90°; four turns are none.
#[test]
fn a_stamp_turns_a_quarter_turn_clockwise() {
    let s = sample();
    let t = s.turned(1);
    assert_eq!((t.w, t.h), (1, 3));
    let at: Vec<(u32, u32)> = t.vertices.iter().map(|v| (v.dx, v.dy)).collect();
    assert_eq!(at, [(0, 3), (1, 0)]);
    assert_eq!(t.statics[0].at, [6.25, 72.0 - 12.5]);
    let f = dereth_primitives::Frame::new(Vec3::ZERO, t.statics[0].rotation);
    let heading = dereth_primitives::frame::get_heading(&f);
    assert!((heading - 120.0).abs() < 0.01, "{heading}");
    assert_eq!((t.spawns[0].at, t.spawns[0].heading), ([12.0, 12.0], 135.0));
    let round = s.turned(4);
    assert_eq!((round.w, round.h, &round.vertices), (s.w, s.h, &s.vertices));
    assert_eq!(round.spawns, s.spawns);
    assert!(
        (round.statics[0].at[0] - 12.5).abs() < 1e-4
            && (round.statics[0].at[1] - 6.25).abs() < 1e-4
    );
}

/// A stamp kept as a pack reads back the same, and the folder is a pack.
#[test]
fn a_stamp_kept_as_a_pack_reads_back_the_same() {
    let f = Fixture::new("stamp-keep");
    let dir = f.path().join("stamps").join("gate");
    let s = sample();
    s.write(&dir, "gate").unwrap();
    assert!(dir.join("pack.toml").is_file() && dir.join("edits/landblocks/0000.toml").is_file());
    let back = Stamp::read(&dir).unwrap();
    assert_eq!(back, s);
    let pack = lyceum_foundry::source::read_pack(&dir).unwrap();
    assert_eq!(pack.edits.len(), 1, "a pack with one landblock's edits");
}

/// A stamp of land laid out at another spacing is refused, and changes nothing.
#[test]
fn a_stamp_of_another_spacing_is_refused() {
    let f = Fixture::new("stamp-spacing");
    let world = f.world();
    let mut s = open(&f, &world);
    let mut other = sample();
    other.spacing = 12.0;
    assert!(other.paste(&mut s, (9, 9)).is_err());
    assert_eq!(s.history(), (0, 0));
}

/// A stamp kept in the library is put down by a script's paste, turned as it says, as one step.
#[test]
fn a_kept_stamp_is_put_down_by_a_scripts_paste_turned() {
    use lyceum_foundry::script::Action;
    let f = Fixture::new("stamp-script");
    let world = f.world();
    let mut s = open(&f, &world);
    s.apply(&Op::SetVertices(vec![
        set(9, 9, Field::Terrain, 7),
        set(12, 9, Field::Terrain, 9),
    ]))
    .unwrap();
    let dir = f.path().join("stamps").join("strip");
    Stamp::copy(&s, (9, 9), (12, 10), false)
        .write(&dir, "strip")
        .unwrap();
    // Its corner at the vertex nearest 0x0202's (24, 24), (17, 17), turned once.
    s.act(&Action::Paste {
        stamp: dir,
        landblock: 0x0202,
        at: [24.0, 24.0],
        turns: 1,
    })
    .unwrap();
    let (done, _) = s.history_steps();
    assert_eq!(done.last().unwrap().label, "paste");
    // Turned: (dx, dy) to (dy, w - dx), w = 3: (0, 0) at (0, 3), (3, 0) at (0, 0).
    assert_eq!(s.vertex(17, 20).unwrap().terrain, 7);
    assert_eq!(s.vertex(17, 17).unwrap().terrain, 9);
}
