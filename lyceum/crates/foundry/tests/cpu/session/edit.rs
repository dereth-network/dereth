//! Behaviour: none (tooling: the world editor's edit session, over a small set of files)

use std::path::Path;

use dereth_dat::ModernDat;
use dereth_primitives::{DataId, Vec3};
use lyceum_foundry::compile::{self, Field, StaticOrigin};
use lyceum_foundry::edit::{Op, Session, VertexSet, Weenie};
use lyceum_foundry::source::{self, Height, Place, Rotation};
use lyceum_foundry::world::World;

use crate::common::{Fixture, GFXOBJ, HOME, SETUP};

fn open(f: &Fixture, world: &Path) -> Session {
    let mut s = Session::open(world, &f.dats(), None).unwrap();
    s.set_today("2026-10-18 00:00:00");
    s
}

fn at(x: f32, y: f32, z: f32) -> Place {
    Place {
        x,
        y,
        z: Height::At(z),
    }
}

/// What a full build of the sources as they stand in `s` makes.
fn full(s: &Session) -> compile::Compiled {
    let world = World::read(&s.world().path).unwrap();
    let lock = lyceum_foundry::lock::Lock::read(&world.lock_path()).unwrap();
    compile::compile(&world, s.packs(), s.base(), &lock).unwrap()
}

fn assert_same_as_full(s: &Session) {
    let f = full(s);
    let c = s.compiled();
    assert_eq!(
        c.records, f.records,
        "the records of an incremental compile"
    );
    assert_eq!(c.sql, f.sql, "the SQL");
    assert_eq!(c.lock, f.lock, "the ids");
    assert_eq!(c.statics, f.statics, "where each static came from");
}

#[test]
fn a_placed_static_is_one_named_entry_in_its_landblock_file_and_undo_takes_it_back() {
    let f = Fixture::new("edit-place");
    let world = f.world();
    let mut s = open(&f, &world);
    let applied = s
        .apply(&Op::PlaceStatic {
            landblock: 0x0102,
            model: DataId(SETUP),
            at: at(12.0, 34.5, 56.0),
            rotation: Rotation::Heading(90.0),
            name: None,
        })
        .unwrap();
    assert_eq!(
        applied
            .touched
            .landblocks
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [0x0102]
    );
    let origin = StaticOrigin::Pack {
        pack: 0,
        name: Some("sample:static-1".into()),
        entry: 0,
    };
    assert_eq!(applied.placed, Some((0x0102, origin.clone())));
    let info = s.statics(0x0102).expect("a statics record is made");
    assert_eq!(info.objects.len(), 1);
    assert_eq!(s.origins(0x0102), [origin]);
    assert_eq!(s.terrain(0x0102).unwrap().lbi_exists, 1);
    let written = s.save().unwrap();
    let file = f.path().join("sample/edits/landblocks/0102.toml");
    assert_eq!(written, std::slice::from_ref(&file));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "[[static]]\nname = \"static-1\"\nmodel = 0x02000001\nat = [12.0, 34.5, 56.0]\nheading = 90.0\n"
    );
    assert_same_as_full(&s);
    s.undo().unwrap();
    assert!(
        s.statics(0x0102).is_none(),
        "the record is the base's again"
    );
    assert_eq!(s.terrain(0x0102).unwrap().lbi_exists, 0);
    assert_same_as_full(&s);
    s.redo().unwrap();
    assert_eq!(s.statics(0x0102).unwrap().objects.len(), 1);
}

#[test]
fn a_base_static_moved_twice_is_one_move_by_its_index() {
    let f = Fixture::new("edit-move-base");
    let world = f.world();
    let mut s = open(&f, &world);
    for x in [99.0, 120.0] {
        s.apply(&Op::MoveStatic {
            landblock: HOME,
            which: StaticOrigin::Base(1),
            at: Some(at(x, 98.0, 7.0)),
            rotation: None,
        })
        .unwrap();
    }
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(f.path().join("sample/edits/landblocks/0101.toml")).unwrap(),
        "[[move-static]]\nindex = 1\nat = [120.0, 98.0, 7.0]\n"
    );
    let o = s.statics(HOME).unwrap().objects[1];
    assert_eq!(
        (o.id, o.frame.origin),
        (DataId(SETUP), Vec3::new(120.0, 98.0, 7.0))
    );
    assert_same_as_full(&s);
}

const HAND_WRITTEN: &str = "\
# Two posts by the road, written by hand.

# The first, by the gate.
[[static]]
name = \"post-a\"
model = 0x01000001
at = [1.0, 2.0, \"ground\"] # set on the ground

[[static]]
name = \"post-b\"
model = 0x01000001
at = [4.0, 5.0, 6.0]

# A mound.
[[vertex]]
at = [3, 3]
height = 40
";

#[test]
fn editing_a_hand_written_file_keeps_its_comments_and_the_entries_it_does_not_touch() {
    let f = Fixture::new("edit-keep");
    let world = f.world();
    let file = f.write("sample/edits/landblocks/0101.toml", HAND_WRITTEN);
    let mut s = open(&f, &world);
    // HOME's own two statics come first, then the pack's.
    let origins = s.origins(HOME);
    assert_eq!(origins.len(), 4);
    s.apply(&Op::MoveStatic {
        landblock: HOME,
        which: origins[3].clone(),
        at: Some(at(4.5, 5.0, 6.0)),
        rotation: Some(Rotation::Heading(45.0)),
    })
    .unwrap();
    s.apply(&Op::RemoveStatic {
        landblock: HOME,
        which: origins[2].clone(),
    })
    .unwrap();
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "\
# Two posts by the road, written by hand.

[[static]]
name = \"post-b\"
model = 0x01000001
at = [4.5, 5.0, 6.0]
heading = 45.0

# A mound.
[[vertex]]
at = [3, 3]
height = 40
"
    );
    assert_same_as_full(&s);
}

#[test]
fn an_edge_vertex_is_set_where_a_file_already_sets_it_else_in_its_owning_landblock() {
    let f = Fixture::new("edit-vertex-owner");
    let world = f.world();
    let mut s = open(&f, &world);
    // World (16, 9) is 0x0201's (0, 1) and 0x0101's (8, 1): 0x0201 owns it.
    let set = |value| {
        Op::SetVertices(vec![VertexSet {
            gx: 16,
            gy: 9,
            field: Field::Height,
            value,
        }])
    };
    let applied = s.apply(&set(30)).unwrap();
    assert_eq!(
        applied
            .touched
            .landblocks
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [0x0101, 0x0201]
    );
    assert_eq!(s.terrain(0x0101).unwrap().height[8 * 9 + 1], 30);
    assert_eq!(s.terrain(0x0201).unwrap().height[1], 30);
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(f.path().join("sample/edits/landblocks/0201.toml")).unwrap(),
        "[[vertex]]\nat = [0, 1]\nheight = 30\n"
    );
    assert!(!f.path().join("sample/edits/landblocks/0101.toml").exists());

    // A file that sets it from the other side keeps it.
    let g = Fixture::new("edit-vertex-kept");
    let world = g.world();
    let west = g.write(
        "sample/edits/landblocks/0101.toml",
        "[[vertex]]\nat = [8, 1]\nheight = 20\n",
    );
    let mut s = open(&g, &world);
    s.apply(&set(31)).unwrap();
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(&west).unwrap(),
        "[[vertex]]\nat = [8, 1]\nheight = 31\n"
    );
    assert!(!g.path().join("sample/edits/landblocks/0201.toml").exists());
    assert_same_as_full(&s);
}

#[test]
fn an_unset_vertex_shows_the_world_again_and_a_row_left_setting_nothing_goes() {
    let f = Fixture::new("edit-vertex-unset");
    let world = f.world();
    let file = f.write(
        "sample/edits/landblocks/0202.toml",
        "[[vertex]]\nat = [0, 0]\nto = [2, 2]\nterrain = 5\n\n[[vertex]]\nat = [1, 1]\nheight = 40\n\n\
         [[vertex]]\nat = [2, 1]\nheight = 41\nterrain = 7\n",
    );
    let mut s = open(&f, &world);
    // World (17, 17) is 0x0202's (1, 1), (18, 17) its (2, 1), and (16, 16) its (0, 0).
    assert_eq!(s.vertex(17, 17).unwrap().height, 40);
    s.apply(&Op::UnsetVertices(vec![
        (17, 17, Field::Height),
        (18, 17, Field::Height),
        (16, 16, Field::Terrain),
    ]))
    .unwrap();
    // The world's heights again: every vertex at 10 + x + y.
    assert_eq!(s.vertex(17, 17).unwrap().height, 12);
    assert_eq!(s.vertex(18, 17).unwrap().height, 13);
    // What else a row sets stays, and a rectangle's setting is not taken back.
    assert_eq!(s.vertex(18, 17).unwrap().terrain, 7);
    assert_eq!(s.vertex(16, 16).unwrap().terrain, 5);
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "[[vertex]]\nat = [0, 0]\nto = [2, 2]\nterrain = 5\n\n[[vertex]]\nat = [2, 1]\nterrain = 7\n"
    );
    assert_same_as_full(&s);
    s.undo().unwrap();
    assert_eq!(s.vertex(17, 17).unwrap().height, 40);
}

#[test]
fn a_corner_vertex_reaches_all_four_landblocks_and_one_inside_a_rectangle_is_set_alone() {
    let f = Fixture::new("edit-vertex-corner");
    let world = f.world();
    f.write(
        "sample/edits/landblocks/0202.toml",
        "[[vertex]]\nat = [0, 0]\nto = [2, 2]\nterrain = 5\n",
    );
    let mut s = open(&f, &world);
    // World (16, 16) is the corner the four landblocks share; the rectangle sets its terrain.
    let applied = s
        .apply(&Op::SetVertices(vec![VertexSet {
            gx: 16,
            gy: 16,
            field: Field::Terrain,
            value: 9,
        }]))
        .unwrap();
    assert_eq!(applied.touched.landblocks.len(), 4);
    for (lb, x, y) in [
        (0x0101u16, 8usize, 8usize),
        (0x0102, 8, 0),
        (0x0201, 0, 8),
        (0x0202, 0, 0),
    ] {
        assert_eq!(s.terrain(lb).unwrap().terrain_type(x, y), 9, "{lb:04X}");
    }
    // Its neighbor in the rectangle keeps the rectangle's.
    assert_eq!(s.terrain(0x0202).unwrap().terrain_type(1, 1), 5);
    s.save().unwrap();
    assert_eq!(
        std::fs::read_to_string(f.path().join("sample/edits/landblocks/0202.toml")).unwrap(),
        "[[vertex]]\nat = [0, 0]\nto = [2, 2]\nterrain = 5\n\n[[vertex]]\nat = [0, 0]\nterrain = 9\n"
    );
    assert_same_as_full(&s);
}

#[test]
fn the_terrain_brush_paints_a_ground_type_and_variant_and_a_plain_type_clears_the_variant() {
    use lyceum_foundry::brush::{covered, dab, Brush};
    use lyceum_foundry::land::ground;
    let f = Fixture::new("edit-vertex-ground");
    let world = f.world();
    // 0x0202's vertices (0, 0) to (4, 4), world (16, 16) to (20, 20): type 3, variant 2.
    let held = ground(3, 2);
    f.write(
        "sample/edits/landblocks/0202.toml",
        &format!("[[vertex]]\nat = [0, 0]\nto = [4, 4]\nterrain = {held}\n"),
    );
    let mut s = open(&f, &world);
    let square: Vec<(u32, u32)> = (16..=20)
        .flat_map(|x| (16..=20).map(move |y| (x, y)))
        .collect();
    assert!(square
        .iter()
        .all(|&(x, y)| s.vertex(x, y).unwrap().terrain == held));
    let scenes: Vec<u16> = square
        .iter()
        .map(|&(x, y)| s.vertex(x, y).unwrap().scene)
        .collect();
    // A dab at the square's middle vertex, world meters (18 * 24, 18 * 24).
    let (mx, my, radius) = (18.0 * 24.0, 18.0 * 24.0, 30.0);
    let painted: Vec<(u32, u32)> = covered(&s.grid(), mx, my, radius);
    assert!(painted.len() >= 5, "{painted:?}");
    let count = |s: &Session, terrain: u16| {
        square
            .iter()
            .filter(|&&(x, y)| s.vertex(x, y).unwrap().terrain == terrain)
            .count()
    };
    for chosen in [ground(12, 0), ground(12, 5), ground(3, 0)] {
        let sets = dab(&s, Brush::Terrain(chosen), mx, my, radius);
        s.apply(&Op::SetVertices(sets)).unwrap();
        // Every painted vertex carries exactly the chosen type and variant, the rest of the
        // square what it held.
        for &(x, y) in &painted {
            assert_eq!(s.vertex(x, y).unwrap().terrain, chosen, "({x}, {y})");
        }
        assert_eq!(count(&s, chosen), painted.len(), "{chosen}");
        assert_eq!(count(&s, held), square.len() - painted.len(), "{chosen}");
    }
    // Painting the ground changes neither scene nor road.
    let after: Vec<u16> = square
        .iter()
        .map(|&(x, y)| s.vertex(x, y).unwrap().scene)
        .collect();
    assert_eq!(after, scenes);
    // A plain type is written as it is: no variant left in the word.
    let (_, word) = lyceum_foundry::land::vertex(&s.terrain(0x0202).unwrap(), 2, 2).unwrap();
    assert_eq!((word >> 2) & 0x1FF, 3);
    assert_same_as_full(&s);
}

/// The vertices on a straight line are the same whichever end it is drawn from: one for every
/// step along the longer axis, each the nearest the line there; a line of one point is that point.
#[test]
fn a_line_of_vertices_is_one_a_step_along_its_longer_axis_from_either_end() {
    use dereth_primitives::land_grid::LandGrid;
    use lyceum_foundry::brush::line_vertices;
    let g = LandGrid::DEFAULT;
    let m = |x: u32, y: u32| {
        #[allow(clippy::cast_precision_loss)]
        (x as f32 * 24.0, y as f32 * 24.0)
    };
    let line = line_vertices(&g, m(8, 8), m(24, 16));
    assert_eq!(line.len(), 17);
    assert_eq!((line[0], line[16]), ((8, 8), (24, 16)));
    assert!(line
        .windows(2)
        .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 - w[0].1 <= 1));
    let mut back = line_vertices(&g, m(24, 16), m(8, 8));
    back.reverse();
    assert_eq!(back, line, "the same both ways");
    assert_eq!(
        line_vertices(&g, m(9, 9), (9.0 * 24.0 + 5.0, 9.0 * 24.0 - 5.0)),
        [(9, 9)]
    );
}

/// A road line puts a road on every vertex of the line, as one step the history calls a road
/// line; a vertex on a road already keeps its own; undo takes it all back.
#[test]
fn a_road_line_is_a_road_on_every_vertex_of_the_line_as_one_step() {
    use lyceum_foundry::brush::line_vertices;
    use lyceum_foundry::script::Action;
    let f = Fixture::new("edit-road-line");
    let world = f.world();
    let mut s = open(&f, &world);
    // HOME's landblock meters: its corner is vertex (8, 8). The line runs inside the four
    // landblocks, from vertex (9, 9) to (23, 15).
    let m = |v: u32| {
        #[allow(clippy::cast_precision_loss)]
        let x = v as f32 * 24.0;
        x
    };
    let on = line_vertices(&s.grid(), (m(9), m(9)), (m(23), m(15)));
    assert_eq!(on.len(), 15);
    // A vertex of the line on a road of its own first.
    let (kx, ky) = on[5];
    s.apply(&Op::SetVertices(vec![VertexSet {
        gx: kx,
        gy: ky,
        field: Field::Road,
        value: 2,
    }]))
    .unwrap();
    s.act(&Action::RoadLine {
        road: 1,
        landblock: HOME,
        from: [m(1), m(1)],
        to: [m(15), m(7)],
    })
    .unwrap();
    for &(x, y) in &on {
        let want = if (x, y) == (kx, ky) { 2 } else { 1 };
        assert_eq!(s.vertex(x, y).unwrap().road, want, "({x}, {y})");
    }
    assert_eq!(s.vertex(9, 15).unwrap().road, 0, "off the line");
    let (done, _) = s.history_steps();
    let last = done.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.detail.as_str()),
        ("road_line", "0101")
    );
    assert_eq!(s.history(), (2, 0), "one step");
    s.undo().unwrap();
    assert!(on
        .iter()
        .filter(|&&p| p != (kx, ky))
        .all(|&(x, y)| s.vertex(x, y).unwrap().road == 0));
    assert_same_as_full(&s);
}

/// A fill sets the terrain over the vertices of the starting one's ground type joined to it,
/// and no others, as one step the history calls a fill; an area past the limit is refused whole.
#[test]
fn a_fill_floods_the_ground_type_it_starts_on_and_stops_at_any_other() {
    use lyceum_foundry::brush::fill_within;
    use lyceum_foundry::land::ground;
    use lyceum_foundry::script::Action;
    let f = Fixture::new("edit-fill");
    let world = f.world();
    // The four landblocks are type 1; 0x0202's vertices (16, 16) to (20, 20) are type 3.
    f.write(
        "sample/edits/landblocks/0202.toml",
        &format!(
            "[[vertex]]\nat = [0, 0]\nto = [4, 4]\nterrain = {}\n",
            ground(3, 2)
        ),
    );
    let mut s = open(&f, &world);
    // Every vertex of the four landblocks but those on the world's outer edge, which the
    // landblocks the files lack share: (9, 9) to (23, 23).
    let all: Vec<(u32, u32)> = (9..=23)
        .flat_map(|x| (9..=23).map(move |y| (x, y)))
        .collect();
    let square = |x: u32, y: u32| (16..=20).contains(&x) && (16..=20).contains(&y);
    let squares = all.iter().filter(|&&(x, y)| square(x, y)).count();
    assert_eq!(squares, 25);
    // From the square: the square alone.
    s.act(&Action::Fill {
        terrain: ground(12, 0),
        landblock: 0x0202,
        at: [48.0, 48.0],
    })
    .unwrap();
    for &(x, y) in &all {
        let want = if square(x, y) { ground(12, 0) } else { 1 };
        assert_eq!(s.vertex(x, y).unwrap().terrain, want, "({x}, {y})");
    }
    let (done, _) = s.history_steps();
    let last = done.last().unwrap();
    assert_eq!(
        (last.label.as_str(), last.detail.as_str()),
        ("fill", "0202")
    );
    // From outside it: everything else, round the square.
    s.act(&Action::Fill {
        terrain: ground(5, 1),
        landblock: HOME,
        at: [48.0, 48.0],
    })
    .unwrap();
    for &(x, y) in &all {
        let want = if square(x, y) {
            ground(12, 0)
        } else {
            ground(5, 1)
        };
        assert_eq!(s.vertex(x, y).unwrap().terrain, want, "({x}, {y})");
    }
    assert_eq!(s.history(), (2, 0));
    s.undo().unwrap();
    assert!(all.iter().filter(|&&(x, y)| !square(x, y)).all(|&(x, y)| s
        .vertex(x, y)
        .unwrap()
        .terrain
        == 1));
    assert_same_as_full(&s);
    // Past the limit: none.
    let at = (10.0 * 24.0, 10.0 * 24.0);
    assert_eq!(fill_within(&s, ground(5, 0), at, 100), Err(100));
    assert_eq!(
        fill_within(&s, ground(5, 0), at, 10_000).map(|v| v.len()),
        Ok(all.len() - squares)
    );
}

#[test]
fn a_spawn_is_one_sql_file_its_instance_numbered_as_a_build_numbers_it() {
    let f = Fixture::new("edit-spawn");
    let world = f.world();
    let mut s = open(&f, &world);
    let applied = s
        .apply(&Op::PlaceSpawn {
            landblock: HOME,
            weenie: Weenie::Class(7924),
            origin: Vec3::new(36.0, 18.0, 5.0),
            heading: 180.0,
        })
        .unwrap();
    let file = f
        .path()
        .join("sample/server/sql/landblocks/0101 weenie-7924.sql");
    assert_eq!(applied.spawned.as_deref(), Some(file.as_path()));
    assert!(applied.touched.sql);
    let filled = &s.compiled().sql[Path::new("sample/landblocks/0101 weenie-7924.sql")];
    assert!(
        filled.contains(
            "VALUES (0x70101FFF, 7924, 0x01010009, 36.0, 18.0, 5.0, 0.0, 0.0, 0.0, -1.0, False, '2026-10-18 00:00:00');"
        ),
        "{filled}"
    );
    assert_same_as_full(&s);
    let written = s.save().unwrap();
    assert_eq!(written, [file, world.with_file_name("world.lock")]);
    assert!(std::fs::read_to_string(world.with_file_name("world.lock"))
        .unwrap()
        .contains("\"sample:weenie-7924@0101\" = 0x70101FFF"));
    // The spawn's instance reads back from the source.
    let spawns = s.spawns();
    assert_eq!(spawns.len(), 1);
    assert_eq!(spawns[0].cell, 0x0101_0009);
    assert_eq!(spawns[0].frame.origin, Vec3::new(36.0, 18.0, 5.0));
}

/// Two instances written by hand in one statement, with a comment between them.
const PAIR: &str = "\
/* Two guards at the gate. */
INSERT INTO `landblock_instance` (`guid`, `weenie_Class_Id`, `obj_Cell_Id`, `origin_X`, `origin_Y`, `origin_Z`, `angles_W`, `angles_X`, `angles_Y`, `angles_Z`, `is_Link_Child`, `last_Modified`)
VALUES ({{guid:guard-a@0101}}, 7924, 0x01010001, 1.5, 2.5, 5.0, 1.0, 0.0, 0.0, 0.0, False, '2026-01-01 00:00:00') /* the left one */
     , ({{guid:guard-b@0101}}, 7924, 0x01010001, 4.5, 2.5, 5.0, 1.0, 0.0, 0.0, 0.0, False, '2026-01-01 00:00:00') /* the right one */;
";

#[test]
fn a_moved_spawn_is_rewritten_where_its_values_are_written_and_undo_puts_them_back() {
    let f = Fixture::new("edit-spawn-move");
    let world = f.world();
    let pair = f.write("sample/server/sql/landblocks/0101 guards.sql", PAIR);
    let mut s = open(&f, &world);
    let guard = |s: &Session, guid: &str| {
        s.spawns()
            .into_iter()
            .find(|x| x.guid == guid)
            .expect("the guard")
    };
    s.apply(&Op::MoveSpawn {
        file: pair.clone(),
        guid: "{{guid:guard-b@0101}}".into(),
        origin: Vec3::new(60.0, 70.0, 6.25),
        heading: 90.0,
    })
    .unwrap();
    assert_same_as_full(&s);
    let b = guard(&s, "{{guid:guard-b@0101}}");
    // Cell (2, 2) of the landblock, outdoors.
    assert_eq!(b.cell, 0x0101_0013);
    assert_eq!(b.frame.origin, Vec3::new(60.0, 70.0, 6.25));
    let heading = dereth_primitives::frame::get_heading(&b.frame);
    assert!((heading - 90.0).abs() < 0.01, "{heading}");
    // Only the moved instance's cell, origin and angles changed; its comment, its other
    // values and the other instance are as they were written.
    let q = lyceum_foundry::compile::heading_quat(90.0);
    let f6 = |v: f32| {
        let t = format!("{v:.6}");
        let t = t.trim_end_matches('0');
        if t.ends_with('.') {
            format!("{t}0")
        } else {
            t.to_owned()
        }
    };
    let expected = PAIR.replace(
        "({{guid:guard-b@0101}}, 7924, 0x01010001, 4.5, 2.5, 5.0, 1.0, 0.0, 0.0, 0.0,",
        &format!(
            "({{{{guid:guard-b@0101}}}}, 7924, 0x01010013, 60.0, 70.0, 6.25, {}, {}, {}, {},",
            f6(q.w),
            f6(q.x),
            f6(q.y),
            f6(q.z)
        ),
    );
    assert_ne!(expected, PAIR);
    s.save().unwrap();
    assert_eq!(std::fs::read_to_string(&pair).unwrap(), expected);
    assert_eq!(
        guard(&s, "{{guid:guard-a@0101}}").frame.origin,
        Vec3::new(1.5, 2.5, 5.0)
    );
    // A spawn cannot leave its landblock, and a file of two is not taken away for one.
    assert!(s
        .apply(&Op::MoveSpawn {
            file: pair.clone(),
            guid: "{{guid:guard-a@0101}}".into(),
            origin: Vec3::new(200.0, 10.0, 0.0),
            heading: 0.0,
        })
        .is_err());
    assert!(s.apply(&Op::RemoveSpawn { file: pair.clone() }).is_err());
    s.undo().unwrap();
    assert_same_as_full(&s);
    assert_eq!(guard(&s, "{{guid:guard-b@0101}}").cell, 0x0101_0001);
    s.save().unwrap();
    assert_eq!(std::fs::read_to_string(&pair).unwrap(), PAIR);
}

#[test]
fn every_incremental_compile_gives_what_a_full_build_of_the_same_sources_gives() {
    let f = Fixture::new("edit-incremental");
    let world = f.world();
    f.write("sample/edits/landblocks/0101.toml", HAND_WRITTEN);
    let mut s = open(&f, &world);
    let ops = vec![
        Op::PlaceStatic {
            landblock: 0x0202,
            model: DataId(GFXOBJ),
            at: Place {
                x: 10.0,
                y: 10.0,
                z: Height::Ground,
            },
            rotation: Rotation::Heading(0.0),
            name: None,
        },
        // A hill over the corner the four landblocks share, under the ground static.
        Op::SetVertices(
            [(15, 15), (16, 15), (16, 16), (17, 16), (16, 17)]
                .into_iter()
                .map(|(gx, gy)| VertexSet {
                    gx,
                    gy,
                    field: Field::Height,
                    value: 60,
                })
                .collect(),
        ),
        Op::MoveStatic {
            landblock: HOME,
            which: StaticOrigin::Base(0),
            at: Some(at(50.0, 60.0, 1.0)),
            rotation: Some(Rotation::Heading(10.0)),
        },
        Op::RemoveStatic {
            landblock: HOME,
            which: StaticOrigin::Base(1),
        },
        Op::PlaceSpawn {
            landblock: 0x0201,
            weenie: Weenie::Class(1),
            origin: Vec3::new(100.0, 100.0, 0.0),
            heading: 0.0,
        },
        Op::SetVertices(vec![VertexSet {
            gx: 16,
            gy: 16,
            field: Field::Road,
            value: 1,
        }]),
    ];
    for op in &ops {
        s.apply(op).unwrap();
        assert_same_as_full(&s);
    }
    for _ in 0..3 {
        s.undo().unwrap();
        assert_same_as_full(&s);
    }
    s.redo().unwrap();
    assert_same_as_full(&s);
    // And the overlay written from it is the build's, byte for byte.
    s.save().unwrap();
    compile::build(&world, &f.dats(), None, false).unwrap();
    let mine = f.path().join("mine");
    compile::write_overlay(s.compiled(), s.base(), "test-world", &mine).unwrap();
    for t in [ModernDat::Portal, ModernDat::Cell] {
        let name = dereth_dat::overlay::container_name(t);
        let built = f.out().join("overlay").join(name);
        assert_eq!(
            std::fs::read(mine.join(name)).ok(),
            std::fs::read(&built).ok(),
            "{name}"
        );
    }
}

#[test]
fn saving_writes_only_the_files_whose_text_changed() {
    let f = Fixture::new("edit-save");
    let world = f.world();
    let a = f.write("sample/edits/landblocks/0101.toml", HAND_WRITTEN);
    let b = f.write(
        "sample/edits/landblocks/0202.toml",
        "# untouched\n[[vertex]]\nat = [1, 1]\nheight = 12\n",
    );
    let mut s = open(&f, &world);
    // A change that is taken back again leaves its file as it was.
    s.apply(&Op::SetVertices(vec![VertexSet {
        gx: 17,
        gy: 17,
        field: Field::Height,
        value: 13,
    }]))
    .unwrap();
    s.undo().unwrap();
    s.apply(&Op::RemoveStatic {
        landblock: HOME,
        which: StaticOrigin::Base(0),
    })
    .unwrap();
    assert!(s.unsaved());
    assert_eq!(s.save().unwrap(), std::slice::from_ref(&a));
    assert!(!s.unsaved());
    assert_eq!(
        std::fs::read_to_string(&b).unwrap(),
        "# untouched\n[[vertex]]\nat = [1, 1]\nheight = 12\n"
    );
    assert!(std::fs::read_to_string(&a)
        .unwrap()
        .ends_with("\n[[remove-static]]\nindex = 0\nmodel = 0x01000001\n"));
    // The pack reads back as the session holds it.
    let pack = source::read_pack(&f.path().join("sample")).unwrap();
    assert_eq!(pack.edits.len(), 2);
}

#[test]
fn a_brush_stroke_dragged_over_several_frames_is_one_undo() {
    let f = Fixture::new("edit-stroke");
    let world = f.world();
    let mut s = open(&f, &world);
    let raise = |gx, value| {
        Op::SetVertices(vec![VertexSet {
            gx,
            gy: 8 + 4,
            field: Field::Height,
            value,
        }])
    };
    s.apply(&raise(8 + 3, 40)).unwrap();
    s.apply_into_last(&raise(8 + 4, 41)).unwrap();
    s.apply_into_last(&raise(8 + 5, 42)).unwrap();
    assert_eq!(s.history(), (1, 0));
    s.undo().unwrap();
    let t = s.terrain(HOME).unwrap();
    assert_eq!(
        (
            t.height[3 * 9 + 4],
            t.height[4 * 9 + 4],
            t.height[5 * 9 + 4]
        ),
        (17, 18, 19),
        "the fixture's own heights"
    );
    assert_same_as_full(&s);
}

/// The history lists each step with what it was and where: a placed static by its landblock, a
/// stroke of the brush as one terrain step. The point after a step can be named. Jumping to a
/// point undoes or does again every step between, the files then as they stood at that point; a
/// new step after jumping back drops the steps after it, as an undo does, and their names with
/// them.
#[test]
fn the_history_jumps_to_any_point_and_names_the_points_it_is_given() {
    use lyceum_foundry::script::{actions, Action};
    let f = Fixture::new("edit-history");
    let world = f.world();
    let mut s = open(&f, &world);
    let place = |x| Op::PlaceStatic {
        landblock: 0x0102,
        model: DataId(SETUP),
        at: at(x, 34.5, 56.0),
        rotation: Rotation::Heading(0.0),
        name: None,
    };
    let raise = |gx, value| {
        Op::SetVertices(vec![VertexSet {
            gx,
            gy: 8 + 4,
            field: Field::Height,
            value,
        }])
    };
    s.apply(&place(12.0)).unwrap();
    s.apply(&raise(8 + 3, 40)).unwrap();
    s.apply_into_last(&raise(8 + 4, 41)).unwrap();
    assert!(s.name_checkpoint(Some("raised".into())));
    s.apply(&place(20.0)).unwrap();
    let listed = |s: &Session| {
        let (done, undone) = s.history_steps();
        let row = |st: &dereth_pack::session::Step| {
            (st.label.clone(), st.detail.clone(), st.checkpoint.clone())
        };
        (
            done.iter().map(row).collect::<Vec<_>>(),
            undone.into_iter().map(row).collect::<Vec<_>>(),
        )
    };
    let step =
        |l: &str, d: &str, c: Option<&str>| (l.to_owned(), d.to_owned(), c.map(str::to_owned));
    assert_eq!(
        listed(&s).0,
        [
            step("place_static", "0102", None),
            step("terrain", "", Some("raised")),
            step("place_static", "0102", None),
        ]
    );
    // To the start, then to the named point.
    s.jump_to(0).unwrap();
    assert_eq!(s.history(), (0, 3));
    assert!(s.statics(0x0102).is_none(), "nothing placed at the start");
    assert_same_as_full(&s);
    let back = s.act(&Action::JumpTo(2)).unwrap();
    assert!(back.touched.landblocks.contains(&0x0102));
    assert_eq!(s.history(), (2, 1));
    assert_eq!(
        s.statics(0x0102).unwrap().objects.len(),
        1,
        "the first static only"
    );
    assert_eq!(s.terrain(HOME).unwrap().height[4 * 9 + 4], 41, "the stroke");
    assert_eq!(listed(&s).1, [step("place_static", "0102", None)]);
    s.jump_to(99).unwrap();
    assert_eq!(s.history(), (3, 0), "past the last is the last");
    // Back to the start, and a new step drops the three, with the name.
    s.jump_to(0).unwrap();
    s.apply(&place(30.0)).unwrap();
    assert_eq!(
        listed(&s),
        (vec![step("place_static", "0102", None)], Vec::new())
    );
    // As a script says it.
    assert_eq!(
        actions(
            "[[edit]]\ndo = \"jump\"\nto = 2\n\n[[edit]]\ndo = \"checkpoint\"\nname = \"hills\"\n",
            "sample"
        )
        .unwrap(),
        [Action::JumpTo(2), Action::Checkpoint(Some("hills".into()))]
    );
}

#[test]
fn edits_written_as_text_read_and_one_that_does_not_read_says_which() {
    use lyceum_foundry::brush::Brush;
    use lyceum_foundry::script::{actions, Action};
    let a = actions(
        "[[edit]]\ndo = \"undo\"\n\n[[edit]]\ndo = \"brush\"\nbrush = \"raise\"\namount = 2\n\
         landblock = \"0101\"\nat = [3.0, 4.0]\nradius = 30\n",
        "sample",
    )
    .unwrap();
    assert_eq!(
        a,
        [
            Action::Undo,
            Action::Brush {
                brush: Brush::Raise(2),
                landblock: 0x0101,
                x: 3.0,
                y: 4.0,
                radius: 30.0
            }
        ]
    );
    let e = actions(
        "[[edit]]\ndo = \"undo\"\n\n[[edit]]\ndo = \"place-static\"\nlandblock = \"0101\"\n\
         model = 0x05000001\nat = [1, 2, 3]\n",
        "sample",
    )
    .unwrap_err();
    assert!(e.starts_with("edit 2: a static's model is"), "{e}");
    // A building moved, by its place in the statics record.
    let a = actions(
        "[[edit]]\ndo = \"move-building\"\nlandblock = \"0101\"\nindex = 2\n\
         at = [1.0, 2.0, 3.5]\nheading = 90\n",
        "sample",
    )
    .unwrap();
    assert_eq!(
        a,
        [Action::MoveBuilding {
            landblock: 0x0101,
            index: 2,
            at: [1.0, 2.0, 3.5],
            rotation: lyceum_foundry::source::Rotation::Heading(90.0),
        }]
    );
    let e = actions(
        "[[edit]]\ndo = \"move-building\"\nlandblock = \"0101\"\nat = [1, 2, 3]\n",
        "sample",
    )
    .unwrap_err();
    assert!(e.contains("index = 0"), "{e}");
    // A spawn in a room, by its cell: with no place, at its floor's middle (no number); on the
    // floor's highest under a place "ground".
    let a = actions(
        "[[edit]]\ndo = \"spawn\"\nweenie = 7\nlandblock = \"0101\"\ncell = \"0102\"\n\n\
         [[edit]]\ndo = \"spawn\"\nweenie = 7\nlandblock = \"0101\"\ncell = \"0102\"\n\
         at = [1.0, 2.0, \"ground\"]\n",
        "sample",
    )
    .unwrap();
    let origins: Vec<Vec3> = a
        .iter()
        .map(|a| match a {
            Action::Op(Op::PlaceSpawnInCell {
                landblock: 0x0101,
                cell: 0x0102,
                origin,
                ..
            }) => *origin,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(origins[0].x.is_nan() && origins[0].z.is_nan());
    assert!((origins[1].x - 1.0).abs() < 1e-6 && (origins[1].y - 2.0).abs() < 1e-6);
    assert!(origins[1].z.is_infinite() && origins[1].z > 0.0);
    let e = actions(
        "[[edit]]\ndo = \"spawn\"\nweenie = 7\nlandblock = \"0101\"\ncell = \"0040\"\n",
        "sample",
    )
    .unwrap_err();
    assert!(e.contains("cell = \"0101\""), "{e}");
}

#[test]
fn a_dungeon_is_named_and_given_a_look_in_its_landblocks_file_and_the_list_calls_it_so() {
    let f = Fixture::new("edit-dungeon-name");
    let world = f.world();
    let mut s = open(&f, &world);
    let lb = 0x0102;
    s.apply(&Op::SetDungeon {
        landblock: lb,
        name: Some("Warren of Tests".into()),
        look: Some(0x019E),
        ac2_look: None,
    })
    .unwrap();
    let info = s.dungeon_info(lb);
    assert_eq!(
        (info.name.as_deref(), info.look),
        (Some("Warren of Tests"), Some(0x019E))
    );
    // Named before its first room: the list has it by its name.
    let listed = s.dungeons(&std::collections::BTreeMap::new());
    assert!(listed
        .iter()
        .any(|d| d.landblock == lb && d.name.as_deref() == Some("Warren of Tests")));
    // Saved, the file reads back the same; unnamed, the section goes.
    s.save().unwrap();
    let text = std::fs::read_to_string(f.path().join("sample/edits/landblocks/0102.toml")).unwrap();
    assert!(
        text.contains("[dungeon]") && text.contains("name = \"Warren of Tests\""),
        "{text}"
    );
    let reopened = open(&f, &world);
    assert_eq!(reopened.dungeon_info(lb), info);
    s.apply(&Op::SetDungeon {
        landblock: lb,
        name: None,
        look: None,
        ac2_look: None,
    })
    .unwrap();
    assert_eq!(s.dungeon_info(lb), source::DungeonInfo::default());
}

#[test]
fn the_drop_point_is_where_the_portals_standing_outdoors_send_the_one_most_share() {
    use lyceum_foundry::edit::{drop_point, Entrance};
    let e = |cell: u32, to: (u32, f32)| Entrance {
        guid: String::new(),
        landblock: (cell >> 16) as u16,
        at: Vec3::ZERO,
        cell,
        to: Some((to.0, Vec3::new(to.1, 1.0, 0.0))),
    };
    let outdoor = 0xA9B4_0011;
    let indoor = 0x01FD_0101;
    // Two outdoors to one place, one outdoors to another, three from rooms to a third.
    let all = [
        e(outdoor, (0x019E_0114, 40.0)),
        e(outdoor, (0x019E_0114, 40.0)),
        e(outdoor, (0x019E_0100, 10.0)),
        e(indoor, (0x019E_0105, 5.0)),
        e(indoor, (0x019E_0105, 5.0)),
        e(indoor, (0x019E_0105, 5.0)),
    ];
    assert_eq!(
        drop_point(&all).map(|(c, p)| (c, p.x)),
        Some((0x019E_0114, 40.0))
    );
    // With none outdoors, the one most share of those in rooms.
    assert_eq!(
        drop_point(&all[3..]).map(|(c, p)| (c, p.x)),
        Some((0x019E_0105, 5.0))
    );
    assert_eq!(drop_point(&[]), None);
}

/// **Editing an Asheron's Call world's land writes the records it always has**: heights, terrain,
/// scene and road set over the fixture's 9 × 9 landblocks write landblock records that are 9 × 9
/// still, and byte for byte what they were before the finer grid's height bytes.
#[test]
fn editing_an_ac1_worlds_land_writes_the_records_it_always_has() {
    let f = Fixture::new("edit-ac1-land-bytes");
    let world = f.world();
    let mut s = open(&f, &world);
    let mut sets = Vec::new();
    for (gx, gy) in [
        (9u32, 10u32),
        (12, 12),
        (16, 16),
        (17, 9),
        (20, 22),
        (23, 23),
    ] {
        for (field, value) in [
            (Field::Height, 77u16),
            (Field::Terrain, 9),
            (Field::Scene, 3),
            (Field::Road, 1),
        ] {
            sets.push(VertexSet {
                gx,
                gy,
                field,
                value: value + u16::try_from(gx % 3).unwrap(),
            });
        }
    }
    s.apply(&Op::SetVertices(sets)).unwrap();
    let cell = &s.compiled().records[&ModernDat::Cell];
    let (mut digest, mut blocks) = (0xCBF2_9CE4_8422_2325u64, 0usize);
    for (id, staged) in cell.iter().filter(|(id, _)| *id & 0xFFFF == 0xFFFF) {
        assert_eq!(staged.bytes.len(), 252, "{id:#010X} is a 9 x 9 record");
        for b in id.to_le_bytes().iter().chain(staged.bytes.iter()) {
            digest ^= u64::from(*b);
            digest = digest.wrapping_mul(0x0100_0000_01B3);
        }
        blocks += 1;
    }
    eprintln!("ac1 land edit: {blocks} records, digest {digest}");
    assert_eq!((blocks, digest), (4, 2_377_826_322_810_536_923));
}
