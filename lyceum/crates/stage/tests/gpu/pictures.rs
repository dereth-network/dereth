//! What the pictures look like: the land the right way up, everything in its color, an edit there
//! at once, and an outline around what is selected.

use dereth_primitives::Vec3;
use glam::DVec3;
use lyceum_stage::{world, Camera, Edge, KindLook, Look, Side, Thing, What};

use crate::bench::{Bench, SIZE};
use crate::game;
use crate::toy::{at, Toy, BOX, EAST, HOME, LEVEL, NORTH};

/// The place `(x, y)` of the ground of `block`.
fn ground(block: u16, x: f32, y: f32) -> DVec3 {
    world(u32::from(block) << 16, Vec3::new(x, y, LEVEL))
}

/// The middle of a meadow where nothing stands, moved to the east.
fn meadow(x: f32) -> DVec3 {
    ground(HOME, 40.0 + x, 130.0)
}

fn over(center: DVec3, height: f64, turns: u8) -> Look {
    let camera = Camera::Flat {
        side: Side::Top,
        turns,
        center,
        height,
    };
    Look {
        camera,
        grid: false,
        ..Look::default()
    }
}

/// A box on the meadow.
fn thing(x: f32) -> Thing {
    Thing {
        cell: u32::from(HOME) << 16 | 14,
        frame: at([40.0 + x, 130.0, LEVEL]),
        model: Some(BOX),
        ..Thing::default()
    }
}

fn is_green([r, g, b]: [u8; 3]) -> bool {
    g > r.saturating_add(20) && g > b.saturating_add(20)
}

fn is_sand([r, g, b]: [u8; 3]) -> bool {
    r > b.saturating_add(20) && g > b.saturating_add(20) && r >= g
}

#[test]
fn the_land_lies_as_on_a_map_and_turns_with_the_camera() {
    let mut bench = Bench::of(Toy::village().shared());
    // Grass, with sand to the north of it.
    let center = ground(HOME, 96.0, 130.0);
    let at = |x: u32, y: u32| (y * SIZE[0] + x) as usize;
    let (w, h) = (SIZE[0], SIZE[1]);
    // Upward, to the left, downward and to the right, 173 meters away.
    let far = 130;
    let edges = [
        at(w / 2, h / 2 - far),
        at(w / 2 - far, h / 2),
        at(w / 2, h / 2 + far),
        at(w / 2 + far, h / 2),
    ];
    for (turns, north) in (0..4).zip(edges) {
        bench.settle(&over(center, 400.0, turns));
        let picture = bench.read_back();
        assert!(is_green(picture[at(w / 2, h / 2)]), "the middle");
        assert!(is_sand(picture[north]), "{turns}: {:?}", picture[north]);
        // Each of the others is grass, or where the files have no land.
        for edge in edges.into_iter().filter(|e| *e != north) {
            assert!(!is_sand(picture[edge]), "{turns}: {:?}", picture[edge]);
        }
        assert!(is_sand(bench.color(ground(NORTH, 96.0, 40.0))));
        assert!(is_green(bench.color(ground(EAST, 40.0, 130.0))));
    }
}

#[test]
fn the_land_that_is_marked_is_tinted_to_its_landblock_s_edge_and_no_further() {
    let mut bench = Bench::of(Toy::village().shared());
    let look = Look {
        marked: [255, 0, 255, 255],
        ..over(ground(HOME, 96.0, 192.0), 60.0, 0)
    };
    bench.settle(&look);
    let sides = [ground(HOME, 96.0, 188.0), ground(NORTH, 96.0, 4.0)];
    let [home, north] = sides.map(|at| bench.color(at));
    bench.mark_land([NORTH]);
    bench.settle(&look);
    assert_eq!(bench.color(sides[0]), home);
    assert_ne!(bench.color(sides[1]), north);
    // What is there is found all the same.
    let what = |bench: &Bench| sides.map(|at| bench.found(at).map(|h| h.what));
    assert_eq!(
        what(&bench),
        [HOME, NORTH].map(|block| Some(What::Ground { block }))
    );
    bench.mark_land([]);
    bench.settle(&look);
    assert_eq!(sides.map(|at| bench.color(at)), [home, north]);
}

#[test]
fn only_marked_land_keeps_its_colors_when_it_alone_is_meant() {
    let mut bench = Bench::of(Toy::village().shared());
    let ever = Look {
        marked: [255, 0, 255, 255],
        ..over(ground(HOME, 96.0, 192.0), 60.0, 0)
    };
    let alone = Look {
        alone: true,
        ..ever.clone()
    };
    let sides = [ground(HOME, 96.0, 180.0), ground(NORTH, 96.0, 12.0)];
    let colors = |bench: &Bench| sides.map(|at| bench.color(at));
    let spread = |[r, g, b]: [u8; 3]| r.max(g).max(b) - r.min(g).min(b);
    bench.settle(&ever);
    let [home, north] = colors(&bench);
    // Without marked land all looks as ever.
    bench.settle(&alone);
    assert_eq!(colors(&bench), [home, north]);
    bench.mark_land([NORTH]);
    bench.settle(&alone);
    let [beside, meant] = colors(&bench);
    assert_eq!(meant, north, "nothing is laid over it from near");
    assert!(
        spread(beside) * 3 < spread(home),
        "gray: {beside:?} was {home:?}"
    );
    // It ends in a line, on its own side.
    let edge = bench.color(ground(NORTH, 96.0, 0.1));
    let is_paint = |[r, g, b]: [u8; 3]| r > 150 && b > 150 && g < 100;
    assert!(is_paint(edge), "{edge:?}");
    // What stands beside it steps back too, and is found all the same.
    bench.set(1, Some(thing(0.0)));
    let near = |alone| Look {
        marked: ever.marked,
        alone,
        ..over(meadow(0.0), 30.0, 0)
    };
    bench.settle(&near(false));
    let was = bench.color(meadow(0.0));
    let found = bench.found(meadow(0.0)).map(|h| h.what);
    bench.settle(&near(true));
    let is = bench.color(meadow(0.0));
    assert!(spread(is) * 3 < spread(was), "gray: {is:?} was {was:?}");
    assert_eq!(bench.found(meadow(0.0)).map(|h| h.what), found);
}

#[test]
fn an_edit_is_seen_in_the_next_picture() {
    let mut bench = Bench::of(Toy::village().shared());
    let look = over(meadow(0.0), 30.0, 0);
    bench.set(1, Some(thing(-5.0)));
    bench.settle(&look);
    let (there, then) = (meadow(-5.0), meadow(5.0));
    let (grass, top) = (bench.color(then), bench.color(there));
    assert_ne!(grass, top);
    bench.set(1, Some(thing(5.0)));
    assert!(bench.draw(&look, SIZE));
    assert_eq!((bench.color(there), bench.color(then)), (grass, top));
}

#[test]
fn a_thing_has_its_surfaces_colors_under_its_tint() {
    let mut bench = Bench::of(Toy::village().shared());
    let look = over(meadow(0.0), 30.0, 0);
    let blue = Some([40, 40, 255]);
    bench.set(1, Some(thing(-5.0)));
    bench.set(
        2,
        Some(Thing {
            tint: blue,
            ..thing(5.0)
        }),
    );
    bench.settle(&look);
    assert!(is_green(bench.color(meadow(-5.0))), "its top");
    let [r, g, b] = bench.color(meadow(5.0));
    assert!(b > r && b > g, "{r} {g} {b}");
    // From the south it is red.
    let mut front = look.clone();
    front.camera = Camera::Flat {
        side: Side::Front,
        turns: 0,
        center: meadow(-5.0),
        height: 10.0,
    };
    front.cut.low.y = meadow(0.0).y - 5.0;
    bench.settle(&front);
    let [r, g, b] = bench.color(meadow(-5.0) + DVec3::new(0.0, -1.0, 1.0));
    assert!(r > g + 50 && r > b + 50, "{r} {g} {b}");
}

#[test]
fn a_ghost_lets_the_ground_through() {
    let mut bench = Bench::of(Toy::village().shared());
    let look = over(meadow(0.0), 30.0, 0);
    let place = meadow(0.0);
    bench.settle(&look);
    let ground = bench.color(place);
    let tint = Some([255, 0, 0]);
    let solid = Thing {
        tint,
        size: 3.0,
        ..thing(0.0)
    };
    bench.set(1, Some(solid));
    bench.settle(&look);
    let whole = bench.color(place);
    bench.set(
        1,
        Some(Thing {
            ghost: true,
            ..solid
        }),
    );
    bench.settle(&look);
    let half = bench.color(place);
    for i in 0..3 {
        let between = (u16::from(ground[i]) + u16::from(whole[i])) / 2;
        assert!(
            u16::from(half[i]).abs_diff(between) <= 2,
            "{ground:?} {whole:?} {half:?}"
        );
    }
}

#[test]
fn what_is_selected_is_outlined_even_behind_a_wall() {
    let mut bench = Bench::of(Toy::village().shared());
    let look = over(meadow(0.0), 30.0, 0);
    let low = thing(0.0);
    // It lies under a larger one.
    let roof = Thing {
        frame: at([40.0, 130.0, LEVEL + 5.0]),
        size: 4.0,
        ..low
    };
    bench.fill([(1, low), (2, roof)]);
    bench.settle(&look);
    let yellow = |[r, g, b]: &[u8; 3]| *r > 200 && *g > 150 && *b < 140;
    let count = |bench: &Bench| bench.read_back().iter().filter(|c| yellow(c)).count();
    assert_eq!(count(&bench), 0);
    bench.set(
        1,
        Some(Thing {
            selected: true,
            ..low
        }),
    );
    bench.settle(&look);
    // Two meters each way at ten points a meter, one or two points wide.
    let around = count(&bench);
    assert!((60..=240).contains(&around), "{around}");
    // One that the month changed is what it is now, not what it was.
    let was = Thing {
        selected: true,
        last: 0,
        after: Edge::Otherwise,
        ..low
    };
    bench.set(1, Some(was));
    for (month, outlined) in [(0, true), (1, false)] {
        let mut later = look.clone();
        later.month = month;
        for when in &mut later.whens {
            (when.shown, when.tint) = (true, [0; 4]);
        }
        bench.settle(&later);
        assert_eq!(count(&bench) > 0, outlined, "in month {month}");
    }
    bench.set(1, Some(low));
    bench.settle(&look);
    assert_eq!(count(&bench), 0);
}

#[test]
fn the_same_look_is_the_same_picture_to_the_last_point() {
    let mut bench = Bench::of(Toy::village().shared());
    // Marks and boxes of many colors on the same few places, some of them see-through.
    let kinds = (0..5_u8).map(|i| KindLook {
        shown: true,
        marker: [i * 50, 200 - i * 40, 90],
        tint: [200 - i * 40, 90, i * 50, 200],
    });
    let look = Look {
        kinds: kinds.collect(),
        ..over(meadow(10.0), 40.0, 0)
    };
    let things = (0..6_000_u16).map(|i| {
        let it = Thing {
            kind: u8::try_from(i % 5).expect("a few"),
            model: (i % 3 == 0).then_some(BOX),
            ghost: i % 7 == 0,
            ..thing(f32::from(i % 41) * 0.5)
        };
        (i.into(), it)
    });
    bench.fill(things);
    bench.settle(&look);
    let first = bench.read_back();
    for month in 1..=5 {
        bench.settle(&Look {
            month,
            ..look.clone()
        });
        bench.settle(&look);
        assert!(bench.read_back() == first, "it flickers");
    }
}

/// How many in a thousand of the points of two pictures are clearly another color.
fn differ(one: &[[u8; 3]], other: &[[u8; 3]]) -> usize {
    let differs = |(a, b): &(&[u8; 3], &[u8; 3])| (0..3).any(|i| a[i].abs_diff(b[i]) > 12);
    one.iter().zip(other).filter(differs).count() * 1_000 / one.len()
}

#[test]
fn a_month_s_files_look_the_same_whatever_the_card_held_before() {
    // Holtburg, from the south-west.
    let town = world(0xA9B4_0000, Vec3::new(100.0, 20.0, 94.0));
    let look = Look {
        camera: Camera::Free {
            eye: town + DVec3::new(-60.0, -70.0, 40.0),
            heading: 40.0,
            pitch: -25.0,
            fov: 60.0,
        },
        ..Look::default()
    };
    let mut bench = Bench::of(game::older().clone());
    bench.settle(&look);
    let alone = bench.read_back();
    drop(bench);
    let mut bench = Bench::of(game::last().clone());
    bench.settle(&look);
    let last = bench.read_back();
    bench.read(game::older().clone());
    bench.settle(&look);
    let after = bench.read_back();
    assert!(differ(&alone, &last) > 100, "the months differ");
    // Only what is see-through may cover other samples of a point.
    assert!(differ(&alone, &after) < 20);
}
