//! What of the world a look shows: by month, by kind, by place, cut away, and from far away.

use dereth_primitives::Vec3;
use glam::DVec3;
use lyceum_stage::{world, Camera, Edge, KindLook, Look, Place, Side, Thing, What, When};

use crate::bench::Bench;
use crate::toy::{at, Toy, BOX, BOX_AT, HALL, HOME, HOUSE_AT, LEVEL, VAULT, VAULT_AT};

/// The place `(x, y)` of the home landblock's ground in the world.
fn home(x: f32, y: f32) -> DVec3 {
    world(u32::from(HOME) << 16, Vec3::new(x, y, LEVEL))
}

fn over(center: DVec3, height: f64) -> Look {
    let camera = Camera::Flat {
        side: Side::Top,
        turns: 0,
        center,
        height,
    };
    Look {
        camera,
        ..Look::default()
    }
}

fn thing(x: f32, y: f32) -> Thing {
    Thing {
        cell: u32::from(HOME) << 16 | 1,
        frame: at([x, y, LEVEL]),
        model: Some(BOX),
        ..Thing::default()
    }
}

/// The numbers of the host's things that show anywhere in the picture.
fn shown(bench: &Bench) -> Vec<u64> {
    let all = bench.pick_box([0, 0], [u32::MAX, u32::MAX]);
    let number = |w: What| match w {
        What::Thing(number) => Some(number),
        _ => None,
    };
    all.into_iter().filter_map(number).collect()
}

#[test]
fn a_thing_shows_by_how_it_stands_to_the_month() {
    let mut bench = Bench::of(Toy::village().shared());
    // Every way to stand to a month, some twice.
    let mut things = Vec::new();
    let (none, other, same) = (Edge::Nothing, Edge::Otherwise, Edge::Same);
    for first in 0..5 {
        for last in first..5 {
            for (before, after) in [(none, none), (other, none), (none, other), (same, same)] {
                let n = u16::try_from(things.len()).expect("a few");
                things.push(Thing {
                    first,
                    last,
                    before,
                    after,
                    ..thing(10.0 + f32::from(n % 9) * 4.0, 10.0 + f32::from(n / 9) * 4.0)
                });
            }
        }
    }
    bench.fill((0..).zip(things.iter().copied()));
    let whole = over(home(28.0, 20.0), 40.0);
    bench.settle(&whole);
    for month in 0..6 {
        for when in When::ALL {
            let mut look = Look {
                month,
                ..whole.clone()
            };
            for (w, l) in When::ALL.into_iter().zip(&mut look.whens) {
                l.shown = w == when;
            }
            let stands = |t: &Thing| When::of(month, (t.first, t.last), t.before, t.after);
            let those: Vec<u64> = (0..)
                .zip(&things)
                .filter(|(_, t)| stands(t) == when)
                .map(|(n, _)| n)
                .collect();
            bench.settle(&look);
            assert_eq!(shown(&bench), those, "{when:?} in month {month}");
            look.ghosts = false;
            bench.settle(&look);
            let those = if when.is_ghost() { Vec::new() } else { those };
            assert_eq!(shown(&bench), those, "{when:?} in month {month}, no ghosts");
        }
    }
}

#[test]
fn kinds_ghosts_and_what_is_hidden_are_left_out_when_asked() {
    let mut bench = Bench::of(Toy::village().shared());
    let base = |n: u8| thing(10.0 + f32::from(n) * 4.0, 10.0);
    bench.set(0, Some(base(0)));
    bench.set(1, Some(Thing { kind: 1, ..base(1) }));
    bench.set(
        2,
        Some(Thing {
            kind: 200,
            ..base(2)
        }),
    );
    let ghost = Thing {
        ghost: true,
        ..base(3)
    };
    bench.set(3, Some(ghost));
    let hidden = Thing {
        hidden: true,
        ..base(4)
    };
    bench.set(4, Some(hidden));
    let mut look = over(home(18.0, 10.0), 20.0);
    bench.settle(&look);
    assert_eq!(shown(&bench), [0, 1, 2, 3]);
    look.ghosts = false;
    bench.settle(&look);
    assert_eq!(shown(&bench), [0, 1, 2]);
    let away = KindLook {
        shown: false,
        ..KindLook::default()
    };
    look.kinds = vec![KindLook::default(), away];
    bench.settle(&look);
    assert_eq!(shown(&bench), [0, 2]);
}

#[test]
fn the_files_own_things_are_left_out_when_asked() {
    let mut bench = Bench::of(Toy::village().shared());
    let mut look = over(home(70.0, 70.0), 100.0);
    let [x, y, _] = BOX_AT;
    let box_at = home(x, y);
    let [x, y, _] = HOUSE_AT;
    let house_at = home(x, y);
    let object = What::Object {
        block: HOME,
        index: 0,
    };
    let house = What::Building {
        block: HOME,
        index: 0,
    };
    let ground = What::Ground { block: HOME };
    let what = |bench: &Bench, at| bench.found(at).map(|h| h.what);
    bench.settle(&look);
    assert_eq!(what(&bench, box_at), Some(object));
    assert_eq!(what(&bench, house_at), Some(house));
    look.own.objects = false;
    bench.settle(&look);
    assert_eq!(what(&bench, box_at), Some(ground));
    assert_eq!(what(&bench, house_at), Some(house));
    look.own.buildings = false;
    bench.settle(&look);
    // Its rooms go with it.
    assert_eq!(what(&bench, house_at), Some(ground));
    look.own.land = false;
    bench.settle(&look);
    assert_eq!(what(&bench, house_at), None);
    // One alone, too.
    look = over(home(70.0, 70.0), 100.0);
    bench.mark(object, false, true);
    bench.settle(&look);
    assert_eq!(what(&bench, box_at), Some(ground));
    bench.mark(object, false, false);
    bench.settle(&look);
    assert_eq!(what(&bench, box_at), Some(object));
}

#[test]
fn a_cut_takes_the_host_s_things_whole_and_goes_through_the_files_own() {
    let mut bench = Bench::of(Toy::village().shared());
    let high = Thing {
        frame: at([14.0, 10.0, LEVEL + 6.0]),
        ..thing(0.0, 0.0)
    };
    bench.fill([(0, thing(10.0, 10.0)), (1, high)]);
    let mut look = over(home(14.0, 10.0), 40.0);
    let level = f64::from(LEVEL);
    let cases: [(Option<f32>, f64, &[u64]); 5] = [
        (None, f64::INFINITY, &[0, 1]),
        // It is cut above where the lower one stands, below its top.
        (None, level + 1.0, &[0]),
        (None, level - 1.0, &[]),
        (Some(3.0), f64::INFINITY, &[0]),
        (Some(7.0), f64::INFINITY, &[0, 1]),
    ];
    for (above, height, those) in cases {
        look.cut.above_ground = above;
        look.cut.high.z = height;
        bench.settle(&look);
        assert_eq!(shown(&bench), those, "{above:?} {height}");
    }
    // The files' own box, cut at half its height, is open above.
    let [x, y, z] = BOX_AT;
    let mut front = Look {
        camera: Camera::Flat {
            side: Side::Front,
            turns: 0,
            center: home(x, y),
            height: 10.0,
        },
        ..Look::default()
    };
    front.cut.low.y = home(x, y - 5.0).y;
    front.cut.high.z = f64::from(z) + 1.0;
    bench.settle(&front);
    let wall = |up: f64| home(x, y - 1.0) + DVec3::Z * up;
    let object = What::Object {
        block: HOME,
        index: 0,
    };
    assert_eq!(bench.found(wall(0.8)).map(|h| h.what), Some(object));
    assert_eq!(bench.found(wall(1.2)).map(|h| h.what), None);
}

#[test]
fn a_dungeon_is_seen_alone_and_never_from_outdoors() {
    let mut bench = Bench::of(Toy::village().shared());
    let [x, y, z] = VAULT_AT;
    let below = Thing {
        cell: VAULT,
        frame: at([x + 5.0, y, z]),
        ..thing(0.0, 0.0)
    };
    let inside = Thing {
        cell: HALL,
        frame: at([HOUSE_AT[0] + 3.0, HOUSE_AT[1], LEVEL]),
        ..thing(0.0, 0.0)
    };
    bench.fill([(0, thing(x + 5.0, y)), (1, below), (2, inside)]);
    let mut look = over(home(70.0, 70.0), 100.0);
    look.own.buildings = false;
    bench.settle(&look);
    assert_eq!(shown(&bench), [0, 2], "what is in a house is outdoors");
    // The mark of the way in is there from near as well.
    bench.settle(&over(home(96.0, 96.0), 100.0));
    let mark = bench.found(home(96.0, 96.0)).map(|h| h.what);
    let dungeon = What::Dungeon { block: HOME };
    assert_eq!(mark, Some(dungeon));
    bench.settle(&Look {
        camera: Camera::Flat {
            side: Side::Front,
            turns: 0,
            center: home(96.0, 96.0),
            height: 100.0,
        },
        ..Look::default()
    });
    let mark = bench.found(home(96.0, 96.0)).map(|h| h.what);
    assert_ne!(mark, Some(dungeon), "from a side it would be anywhere");
    look.place = Place::Dungeon(HOME);
    // From above a room has no ceiling: it shows inward.
    bench.settle(&look);
    assert_eq!(shown(&bench), [1, 2]);
    let floor = bench
        .found(world(VAULT, Vec3::new(x - 8.0, y, z)))
        .expect("a floor");
    assert_eq!(
        (floor.what, floor.cell),
        (What::Room { cell: VAULT }, VAULT)
    );
    assert!((floor.at.z - z).abs() < 1e-3);
    let fixed = bench.found(world(VAULT, Vec3::new(x, y, z)));
    let what = What::Fixture {
        cell: VAULT,
        index: 0,
    };
    assert_eq!(fixed.map(|h| h.what), Some(what));
}

#[test]
fn from_far_away_a_landblock_s_things_are_a_count_and_a_dungeon_s_another() {
    let mut bench = Bench::of(Toy::village().shared());
    let middle = home(96.0, 96.0);
    let mut things: Vec<Thing> = (0..30_u16)
        .map(|i| thing(f32::from(i) * 3.0, 9.0))
        .collect();
    let look = over(middle, 20_000.0);
    bench.fill((0..).zip(things.iter().copied()));
    bench.settle(&look);
    let found = |bench: &Bench| bench.found(middle).map(|h| (h.what, h.cell));
    let count = What::Count { block: HOME };
    // The mark is over the landblock's middle.
    assert_eq!(found(&bench), Some((count, u32::from(HOME) << 16 | 37)));
    assert_eq!(shown(&bench), [0; 0]);
    for t in &mut things {
        t.cell = VAULT;
    }
    bench.fill((0..).zip(things.iter().copied()));
    bench.settle(&look);
    let dungeon = What::Dungeon { block: HOME };
    assert_eq!(found(&bench).map(|f| f.0), Some(dungeon));
    bench.clear();
    bench.settle(&look);
    let ground = What::Ground { block: HOME };
    assert_eq!(found(&bench).map(|f| f.0), Some(ground));
}

#[test]
fn what_the_month_did_and_what_is_asked_for_are_markers_the_longest() {
    let mut bench = Bench::of(Toy::village().shared());
    let old = Thing {
        before: Edge::Same,
        ..thing(16.0, 10.0)
    };
    bench.fill([(0, thing(10.0, 10.0)), (1, old)]);
    // The boxes are green above, and here their markers are blue.
    let marker = KindLook {
        marker: [0, 0, 255],
        ..KindLook::default()
    };
    let markers = |bench: &mut Bench, height: f64| {
        let mut look = over(home(13.0, 10.0), height);
        look.kinds = vec![marker];
        for when in &mut look.whens {
            when.tint = [0; 4];
        }
        bench.settle(&look);
        [10.0, 16.0].map(|x| bench.color(home(x, 10.0))[2] > 200)
    };
    assert_eq!(markers(&mut bench, 160.0), [true, true]);
    assert_eq!(markers(&mut bench, 60.0), [true, false]);
    assert_eq!(markers(&mut bench, 20.0), [false, false]);
    // What isn't asked for is pale, and hardly there.
    bench.stand_out(Some(Box::new(|n| n == 1)));
    assert_eq!(markers(&mut bench, 60.0), [false, true]);
}

#[test]
fn what_does_not_stand_out_is_pale_and_is_not_counted() {
    let mut bench = Bench::of(Toy::village().shared());
    bench.fill([(0, thing(10.0, 10.0)), (1, thing(16.0, 10.0))]);
    let look = over(home(13.0, 10.0), 20.0);
    bench.settle(&look);
    let colors = |bench: &Bench| [10.0, 16.0].map(|x| bench.color(home(x, 10.0)));
    let [a, b] = colors(&bench);
    assert_eq!(a, b);
    // How far a color is from gray.
    let strength = |c: [u8; 3]| c.iter().max().unwrap_or(&0) - c.iter().min().unwrap_or(&0);
    bench.stand_out(Some(Box::new(|n| n == 0)));
    bench.settle(&look);
    let [first, second] = colors(&bench);
    assert_eq!(first, a);
    assert!(strength(second) < strength(b) / 3, "{second:?} of {b:?}");
    assert_eq!(shown(&bench), [0, 1], "it can be pointed at all the same");
    // What is chosen is never pale.
    let chosen = Thing {
        selected: true,
        ..thing(16.0, 10.0)
    };
    bench.set(1, Some(chosen));
    bench.settle(&look);
    assert!(strength(colors(&bench)[1]) > strength(b) / 2);

    bench.set(1, Some(thing(16.0, 10.0)));
    let middle = home(96.0, 96.0);
    let far = over(middle, 20_000.0);
    let found = |bench: &Bench| bench.found(middle).map(|h| h.what);
    bench.settle(&far);
    assert_eq!(found(&bench), Some(What::Count { block: HOME }));
    bench.stand_out(Some(Box::new(|_| false)));
    bench.settle(&far);
    assert_eq!(found(&bench), Some(What::Ground { block: HOME }));
}
