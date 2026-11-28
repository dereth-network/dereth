//! Behaviour: none (tooling: the world editor's scenery brush, the pack rows it writes and their fold over the world's scenery layer)

use std::collections::BTreeSet;
use std::path::Path;

use dereth_dat::{DatFile, ModernDat};
use dereth_primitives::DataId;
use dereth_scenery::layer::tile_record;
use dereth_scenery::Tile;
use lyceum_foundry::brush;
use lyceum_foundry::compile;
use lyceum_foundry::edit::{Op, PointSet, Session};
use lyceum_foundry::scratch::Scratch;
use lyceum_foundry::world::World;

use crate::common::{Fixture, HOME};

/// Tile `(0, 0)` of the fixture's layer: every point of kind 1 ("Lawn"), its water at 5 m.
fn lawn() -> Tile {
    Tile {
        water: Some(5.0),
        kinds: vec![1; 256],
    }
}

fn open(f: &Fixture) -> Session {
    let mut s = Session::open(&f.world(), &f.dats(), None).unwrap();
    s.set_today("2026-11-28 00:00:00");
    s
}

fn paint(px: u32, py: u32, kind: Option<&str>) -> PointSet {
    PointSet {
        px,
        py,
        kind: kind.map(str::to_owned),
    }
}

/// What a full build of the sources as they stand in `s` makes.
fn full(s: &Session) -> compile::Compiled {
    let world = World::read(&s.world().path).unwrap();
    let lock = lyceum_foundry::lock::Lock::read(&world.lock_path()).unwrap();
    compile::compile(&world, s.packs(), s.base(), &lock).unwrap()
}

/// The ids of the scenery tile records `c` writes.
fn tiles_written(c: &compile::Compiled) -> BTreeSet<u32> {
    let first = dereth_scenery::layer::FIRST_TILE;
    c.records
        .get(&ModernDat::Portal)
        .map(|r| {
            r.keys()
                .copied()
                .filter(|id| (first..dereth_scenery::layer::HEAD).contains(id))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_painted_point_is_a_row_in_its_tiles_file_and_regrows_its_tile_and_undo_takes_it_back() {
    let f = Fixture::with_layer("scenery-paint", &["Lawn", "Rocks"], &lawn());
    let mut s = open(&f);
    let applied = s
        .apply(&Op::SetPoints(vec![paint(3, 4, Some("Rocks"))]))
        .unwrap();
    let file = f.path().join("sample/edits/scenery/000000.toml");
    s.save().unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim(), "[[point]]\nat = [3, 4]\nkind = \"Rocks\"");
    assert_eq!(applied.touched.tiles, BTreeSet::from([(0, 0)]));
    assert!(
        applied.touched.landblocks.contains(&HOME),
        "the landblock under the tile draws its scenery again: {:?}",
        applied.touched.landblocks
    );
    let t = s.scenery_tile(0, 0).unwrap();
    assert_eq!(
        t.kinds[3 * 16 + 4],
        2,
        "the point is of the layer's second kind"
    );
    assert_eq!(t.kinds.iter().filter(|k| **k != 1).count(), 1);
    assert_eq!(t.water, Some(5.0), "the tile keeps its water");
    assert_eq!(
        s.compiled().records,
        full(&s).records,
        "as a full build makes it"
    );
    // Painted again, then cleared: the one row changes in place.
    s.apply(&Op::SetPoints(vec![paint(3, 4, None)])).unwrap();
    s.save().unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim(), "[[point]]\nat = [3, 4]\nkind = \"none\"");
    assert_eq!(s.scenery_tile(0, 0).unwrap().kinds[3 * 16 + 4], 0);
    s.undo().unwrap();
    let touched = s.undo().unwrap();
    assert_eq!(touched.tiles, BTreeSet::from([(0, 0)]));
    s.save().unwrap();
    assert!(!file.exists(), "the file goes with its one row");
    assert_eq!(s.scenery_tile(0, 0).unwrap(), lawn());
    assert!(
        tiles_written(s.compiled()).is_empty(),
        "the base's tile again"
    );
}

#[test]
fn a_point_set_by_a_rectangle_is_painted_by_a_row_after_it_and_unset_by_taking_that_row_away() {
    let f = Fixture::with_layer("scenery-rect", &["Lawn", "Rocks"], &lawn());
    f.write(
        "sample/edits/scenery/000000.toml",
        "[[point]]\nat = [0, 0]\nto = [3, 3]\nkind = \"none\"\n",
    );
    let mut s = open(&f);
    assert_eq!(s.scenery_tile(0, 0).unwrap().kinds[16 + 1], 0);
    s.apply(&Op::SetPoints(vec![paint(1, 1, Some("Rocks"))]))
        .unwrap();
    let t = s.scenery_tile(0, 0).unwrap();
    assert_eq!((t.kinds[16 + 1], t.kinds[16 + 2]), (2, 0));
    s.apply(&Op::UnsetPoints(vec![(1, 1)])).unwrap();
    let t = s.scenery_tile(0, 0).unwrap();
    assert_eq!(t.kinds[16 + 1], 0, "the rectangle's again");
    assert_eq!(s.compiled().records, full(&s).records);
}

#[test]
fn the_build_writes_exactly_the_tiles_its_rows_paint_and_the_rows_fold_over_a_new_base() {
    let rows = "[[point]]\nat = [2, 2]\nto = [3, 2]\nkind = \"Rocks\"\n";
    let f = Fixture::with_layer("scenery-fold", &["Lawn", "Rocks"], &lawn());
    f.write("sample/edits/scenery/000000.toml", rows);
    let s = open(&f);
    let c = s.compiled();
    assert_eq!(
        tiles_written(c),
        BTreeSet::from([tile_record(0, 0).unwrap()]),
        "the painted tile, and no other"
    );
    let t = s.scenery_tile(0, 0).unwrap();
    assert_eq!(
        (
            t.kinds[2 * 16 + 2],
            t.kinds[3 * 16 + 2],
            t.kinds[4 * 16 + 2]
        ),
        (2, 2, 1)
    );
    // A new base: its kinds in another order, its tile all rocks and dry. The rows keep naming
    // their kind, and fold over it.
    let new = Tile {
        water: None,
        kinds: vec![1; 256],
    };
    let g = Fixture::with_layer("scenery-fold-new", &["Rocks", "Lawn", "Fern"], &new);
    g.write("sample/edits/scenery/000000.toml", rows);
    g.write(
        "sample/edits/scenery/000001.toml",
        "[[point]]\nat = [0, 0]\nkind = \"Fern\"\n",
    );
    let s = open(&g);
    let t = s.scenery_tile(0, 0).unwrap();
    assert_eq!(t.water, None);
    assert_eq!((t.kinds[2 * 16 + 2], t.kinds[4 * 16 + 2]), (1, 1));
    // A tile the base has no record of is made, of no kinds and no water but the painted point.
    let n = s.scenery_tile(0, 1).unwrap();
    assert_eq!((n.water, n.kinds[0], n.kinds[1]), (None, 3, 0));
    assert_eq!(
        tiles_written(s.compiled()),
        BTreeSet::from([tile_record(0, 1).unwrap()]),
        "tile (0, 0) painted as the new base holds it is left to the base"
    );
}

#[test]
fn a_row_naming_a_kind_the_layer_lacks_stops_the_build_at_its_line() {
    let f = Fixture::with_layer("scenery-unknown", &["Lawn"], &lawn());
    f.write(
        "sample/edits/scenery/000000.toml",
        "[[point]]\nat = [1, 1]\nkind = \"Lawn\"\n\n[[point]]\nat = [2, 2]\nkind = \"Moss\"\n",
    );
    let e = Session::open(&f.world(), &f.dats(), None).unwrap_err();
    let said = e.to_string();
    assert!(said.contains("no kind named \"Moss\""), "{said}");
    assert!(said.contains("000000.toml:5"), "{said}");
}

#[test]
fn a_world_without_a_scenery_layer_refuses_scenery_rows_and_the_brush_paints_nothing() {
    let f = Fixture::new("scenery-none");
    let mut s = open(&f);
    assert!(s.scenery_layer().is_none());
    assert!(brush::scenery_dab(&s, 1, 200.0, 200.0, 20.0).is_empty());
    assert!(s
        .apply(&Op::SetPoints(vec![paint(0, 0, Some("Lawn"))]))
        .is_err());
    f.write(
        "sample/edits/scenery/000000.toml",
        "[[point]]\nat = [1, 1]\nkind = \"Lawn\"\n",
    );
    let said = Session::open(&f.world(), &f.dats(), None)
        .unwrap_err()
        .to_string();
    assert!(said.contains("no scenery layer"), "{said}");
}

#[test]
fn the_scenery_brush_paints_every_lattice_point_within_its_radius_that_it_changes() {
    let f = Fixture::with_layer("scenery-brush", &["Lawn", "Rocks"], &lawn());
    let s = open(&f);
    let layer = s.scenery_layer().unwrap();
    // Point (5, 5), 192 + 50 meters east and north: the editor centers the brush on the point
    // nearest the cursor.
    assert_eq!(brush::nearest_point(&layer, 243.0, 238.0), Some((5, 5)));
    let (x, y) = brush::point_meters(&layer, (5, 5));
    assert_eq!((x, y), (242.0, 242.0));
    let one = brush::scenery_dab(&s, 2, x, y, 0.0);
    assert_eq!(
        one,
        vec![paint(5, 5, Some("Rocks"))],
        "radius 0: the one point"
    );
    let points: BTreeSet<(u32, u32)> = brush::scenery_dab(&s, 2, x, y, 10.0)
        .into_iter()
        .map(|p| (p.px, p.py))
        .collect();
    assert_eq!(
        points,
        BTreeSet::from([(5, 5), (4, 5), (6, 5), (5, 4), (5, 6)]),
        "the points within 10 m of the center: a step of the layer's spacing, not the land's"
    );
    assert!(
        brush::scenery_dab(&s, 1, x, y, 10.0).is_empty(),
        "every point there is already lawn"
    );
    assert_eq!(brush::step_scenery_radius(10.0, 0.0, 1), 10.0);
    assert_eq!(brush::step_scenery_radius(10.0, 100.0, 1), 100.0);
}

/// The scenery tile record `id` in the overlay folder `dir`.
fn tile_in(dir: &Path, id: u32) -> Option<Vec<u8>> {
    let path = dir.join(dereth_dat::overlay::container_name(ModernDat::Portal));
    DatFile::open(&path).ok()?.read(DataId(id)).ok()
}

#[test]
fn a_painted_tile_reaches_the_editors_overlay_without_a_whole_write() {
    let f = Fixture::with_layer("scenery-scratch", &["Lawn", "Rocks"], &lawn());
    let mut s = open(&f);
    let (mut scratch, _) = Scratch::create(&f.path().join("scratch"), &s).unwrap();
    let id = tile_record(0, 0).unwrap();
    for (op, kind) in [
        (Op::SetPoints(vec![paint(7, 7, Some("Rocks"))]), 2),
        (Op::SetPoints(vec![paint(7, 7, Some("Lawn"))]), 1),
    ] {
        let touched = s.apply(&op).unwrap().touched;
        scratch.pend_tiles(&touched.tiles);
        let w = scratch.update(&s, &touched.landblocks).unwrap();
        assert!(!w.whole);
        let held = tile_in(&w.dir, id).map(|b| Tile::decode(&b, 16).unwrap());
        assert_eq!(
            held.map(|t| t.kinds[7 * 16 + 7]),
            Some(kind).filter(|k| *k != 1)
        );
        let whole = f.path().join(format!("whole-{kind}"));
        s.write_scratch(&whole).unwrap();
        assert_eq!(tile_in(&w.dir, id), tile_in(&whole, id));
    }
}
