//! Interior cells as physics holds them, built from the target install's cell file.

use std::fmt::Write;
use std::sync::Arc;

use dereth_physics::source::LandSource;
use dereth_primitives::{CellId, LandblockId};
use dereth_world_data::env_cells::{
    cell_statics, physics_geometry, static_geometry, EnvCellLoader,
};
use dereth_world_data::land_source::DatLandSource;
use dereth_world_data::setup::SetupPartStats;

/// FNV-1a, 64 bits, over everything written to it, and how many bytes that was.
struct Digest(u64, u64);

impl Write for Digest {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for b in s.bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01B3);
        }
        self.1 += s.len() as u64;
        Ok(())
    }
}

/// Every interior cell of the dungeon column (blocks `0x0100` to `0x01FF`), the training dungeon,
/// four more dungeons and Holtburg's buildings, built as the client and the server build them,
/// with the objects each cell bakes in and the buildings standing on those blocks: their whole
/// collision geometry, every polygon and tree, digests to what it digested when this was
/// recorded. A change to how cells are held that leaves what they hold alone keeps it; a change to
/// what they hold has to say so here.
///
/// Behaviour: physics.cells.interior-cells-build-to-the-recorded-geometry
#[test]
fn interior_cells_build_to_the_recorded_geometry() {
    let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {} -- \
             set DERETH_TEST_DAT_DIR",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let region = dereth_world_data::landblock::load_region(&store).expect("the region");
    let land = DatLandSource::new(Arc::clone(&store), &region).expect("the land");
    let mut loader = EnvCellLoader::new();
    let mut stats = SetupPartStats::default();
    let mut d = Digest(0xCBF2_9CE4_8422_2325, 0);
    let mut cells = 0;
    let blocks = (0x0100..=0x01FF).chain([0x0007, 0x7F03, 0x8602, 0xA9B4, 0xEA6C]);
    for block in blocks {
        let decoded = loader.load_block(&store, block);
        land.load_block_cells(LandblockId(block));
        for c in &decoded {
            cells += 1;
            write!(d, "{:?}", physics_geometry(c)).unwrap();
            write!(d, "{:?}", land.env_cell(c.id)).unwrap();
            for s in cell_statics(c) {
                write!(d, "{:?}", static_geometry(&store, s.id, &mut stats)).unwrap();
            }
        }
        for k in 1..=64 {
            let id = CellId((u32::from(block) << 16) | k);
            write!(d, "{:?}", land.building(id)).unwrap();
        }
    }
    assert_eq!(
        format!("{cells} cells, {} bytes, digest {:016X}", d.1, d.0),
        "90390 cells, 2777366398 bytes, digest 74FDBFB18240E04C"
    );
}

/// Everything a land source holds of `blocks`' cells and buildings, written out.
fn held(land: &DatLandSource, blocks: &[u16]) -> String {
    let mut out = String::new();
    for &block in blocks {
        for k in 1..=0xFFFF_u32 {
            let id = CellId((u32::from(block) << 16) | k);
            if let Some(c) = land.env_cell(id) {
                write!(out, "{id:?} {c:?}").unwrap();
            }
            if k <= 64 {
                write!(
                    out,
                    "{id:?} {:?} {:?}",
                    land.building(id),
                    land.building_cells(id)
                )
                .unwrap();
            }
        }
    }
    write!(
        out,
        "{:?} {:?} {} {} {}",
        land.cell_stats(),
        land.building_stats(),
        land.resident_cells(),
        land.resident_buildings(),
        land.building_cell_count()
    )
    .unwrap();
    out
}

/// A block's cells made ready on another thread, or from cells decoded elsewhere, and taken in
/// at once are the cells loaded in place: every cell, building shell and building's cells the
/// same, and the same counts. Taken again they change nothing, and once the source has been given new files, cells
/// made ready from the old ones are not taken. Fixture: the training dungeon, Holtburg's
/// buildings and three dungeons.
///
/// Behaviour: none (an equivalence of two load paths inside the client, not a retail claim)
#[test]
fn cells_made_ready_on_another_thread_are_the_cells_loaded_in_place() {
    let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let region = dereth_world_data::landblock::load_region(&store).expect("the region");
    let blocks = [0x8602_u16, 0xA9B4, 0x0007, 0x7F03, 0x01D9];
    let in_place = DatLandSource::new(Arc::clone(&store), &region).expect("the land");
    for &block in &blocks {
        in_place.load_block_cells(LandblockId(block));
    }
    let taken = Arc::new(DatLandSource::new(Arc::clone(&store), &region).expect("the land"));
    let prepared: Vec<_> = std::thread::scope(|scope| {
        blocks
            .iter()
            .map(|&block| {
                let land = &taken;
                scope.spawn(move || land.prepare_block_cells(LandblockId(block)))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().expect("made ready"))
            .collect()
    });
    let again: Vec<_> = blocks
        .iter()
        .map(|&block| {
            let mut loader = EnvCellLoader::new();
            let decoded = loader.load_block(&store, block);
            taken.prepare_decoded_cells(LandblockId(block), &decoded, loader.stats)
        })
        .collect();
    for p in prepared {
        assert!(taken.take_block_cells(p), "taken");
    }
    let expected = held(&in_place, &blocks);
    assert!(
        in_place.resident_cells() > 0 && in_place.resident_buildings() > 0,
        "there are cells and buildings to compare"
    );
    assert_eq!(held(&taken, &blocks), expected, "made ready and taken");
    for p in again {
        assert!(taken.take_block_cells(p), "taken again");
    }
    assert_eq!(
        held(&taken, &blocks),
        expected,
        "taken again, nothing changes"
    );

    let stale = {
        let mut loader = EnvCellLoader::new();
        let decoded = loader.load_block(&store, 0x0100);
        taken.prepare_decoded_cells(LandblockId(0x0100), &decoded, loader.stats)
    };
    taken.resupply(Arc::clone(&store), &[]);
    assert!(
        !taken.take_block_cells(stale),
        "made ready from the old files"
    );
    assert!(
        !taken.landblock_resident(LandblockId(0x0100)),
        "and not taken in"
    );
}

/// Two loaders that each read some blocks, one taken into the other, hold what one loader that
/// read them all holds: the same counts. Taken into it again, the environments it had are
/// kept. Fixture: the training dungeon, Holtburg's buildings and two dungeons.
///
/// Behaviour: none (how the client counts its cell loads across threads, not a retail claim)
#[test]
fn loaders_put_together_count_what_one_loader_counts() {
    let store = dereth_dat::testing::open_store().expect("the retail dats");
    let (first, second) = ([0x8602_u16, 0xA9B4], [0x7F03_u16, 0x01D9]);
    let mut one = EnvCellLoader::new();
    let mut a = EnvCellLoader::new();
    let mut b = EnvCellLoader::new();
    let mut cells = (Vec::new(), Vec::new());
    for &block in &first {
        cells.0.extend(one.load_block(&store, block));
        cells.1.extend(a.load_block(&store, block));
    }
    for &block in &second {
        cells.0.extend(one.load_block(&store, block));
        cells.1.extend(b.load_block(&store, block));
    }
    a.absorb(b);
    assert!(one.stats.loaded > 0, "there are cells to count");
    assert_eq!(a.stats, one.stats);
    assert_eq!(cells.0.len(), cells.1.len());
    // And what it decoded then is decoded as it was.
    let again = a.load_block(&store, first[0]);
    assert_eq!(
        again.len(),
        EnvCellLoader::new().load_block(&store, first[0]).len()
    );
}

/// A land source told where to let go of what it is done with hands it there rather than letting
/// go of it in place: the cells it decoded to load a block, and cells made ready for a block it
/// held already. It holds what one that lets go in place holds. Fixture: the training dungeon and
/// Holtburg's buildings.
///
/// Behaviour: none (where the client frees what it is done with, not a retail claim)
#[test]
fn a_land_source_lets_go_of_what_it_is_done_with_where_it_is_told() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let region = dereth_world_data::landblock::load_region(&store).expect("the region");
    let blocks = [0x8602_u16, 0xA9B4];
    let in_place = DatLandSource::new(Arc::clone(&store), &region).expect("the land");
    let told = DatLandSource::new(Arc::clone(&store), &region).expect("the land");
    let handed = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&handed);
    assert!(!told.lets_go_elsewhere());
    told.let_go_with(Box::new(move |what| {
        counted.fetch_add(1, SeqCst);
        drop(what);
    }));
    assert!(told.lets_go_elsewhere());
    for &block in &blocks {
        in_place.load_block_cells(LandblockId(block));
        told.load_block_cells(LandblockId(block));
    }
    assert_eq!(handed.load(SeqCst), 2, "each block's decoded cells, once");
    told.load_block_cells(LandblockId(blocks[0]));
    assert_eq!(
        handed.load(SeqCst),
        2,
        "a block loaded already decodes nothing"
    );
    assert!(
        told.take_block_cells(told.prepare_block_cells(LandblockId(blocks[0]))),
        "cells of a block held already are taken as in"
    );
    assert_eq!(handed.load(SeqCst), 3, "and handed over");
    assert!(in_place.resident_cells() > 0, "there are cells to compare");
    assert_eq!(held(&told, &blocks), held(&in_place, &blocks));
}

/// An interior cell and its collision tree hold one list of the cell's polygons between them:
/// every cell of the training dungeon and Holtburg that has a tree.
///
/// Behaviour: physics.cells.a-cell-and-its-tree-hold-one-list-of-polygons
#[test]
fn a_cell_and_its_tree_hold_one_list_of_polygons() {
    let store = dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {} -- \
             set DERETH_TEST_DAT_DIR",
            dereth_dat::testing::dat_dir().display()
        )
    });
    let mut loader = EnvCellLoader::new();
    let mut trees = 0;
    for block in [0x8602, 0xA9B4] {
        for c in &loader.load_block(&store, block) {
            let g = physics_geometry(c);
            let Some(tree) = &g.physics_bsp else { continue };
            trees += 1;
            assert!(
                Arc::ptr_eq(&g.physics_polygons, &tree.polygons),
                "cell {:08X} and its tree hold lists of their own",
                c.id.0
            );
        }
    }
    assert!(trees > 600, "cells with a tree: {trees}");
}

/// How far, in metres, the furthest corner of any room seen from outside reaches past its own
/// block's 192 m square, over every block with buildings in `store`.
fn rooms_reach_past_their_blocks(store: &dereth_dat::RetailDatStore) -> (f32, u32, usize) {
    let mut loader = EnvCellLoader::new();
    let (mut worst, mut worst_id, mut rooms) = (0f32, 0u32, 0usize);
    for block in 0..=0xFEFEu16 {
        if block & 0xFF > 0xFE {
            continue;
        }
        let lbi = dereth_world_data::landblock::lbi_did(block);
        if store.read_typed(dereth_dat::DbType::Lbi, lbi).is_err() {
            continue;
        }
        for d in loader.load_block(store, block) {
            if d.cell.flags & 1 == 0 {
                continue;
            }
            rooms += 1;
            for v in &d.structure.vertex_array.vertices {
                let p = dereth_primitives::frame::localtoglobal(&d.cell.frame, v.position);
                let past = (-p.x).max(p.x - 192.0).max(-p.y).max(p.y - 192.0).max(0.0);
                if past > worst {
                    (worst, worst_id) = (past, d.id.0);
                }
            }
        }
    }
    (worst, worst_id, rooms)
}

/// Behaviour: world.landblock-detail.only-the-nearest-blocks-and-the-players-room-hold-their-rooms
///
/// **No room seen from outside reaches near the player while its block holds no rooms.** A block
/// holds its rooms only while it is one of the nearest blocks, the player's block and the ring round
/// it, and takes them in only when it comes into them; a room of a block two out can stand in the
/// ring only as far as it reaches past its own block. Over every room of the cell file that is seen
/// from outside, the furthest corner reaches less than 96 m past its block, so such a room is always
/// more than 96 m from the player's block, a body must cross the ring to come near it, and the room
/// is held from the step its block comes into the nearest blocks.
#[test]
fn no_room_seen_from_outside_reaches_near_the_player_while_its_block_holds_none() {
    let store = dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {} -- \
             set DERETH_TEST_DAT_DIR",
            dereth_dat::testing::dat_dir().display()
        )
    });
    let (worst, id, rooms) = rooms_reach_past_their_blocks(&store);
    eprintln!("{rooms} rooms seen from outside; the furthest reaches {worst:.1} m past its block, {id:#010X}");
    assert!(
        rooms > 50_000,
        "only {rooms} rooms seen from outside: the cell file did not open"
    );
    assert!(
        worst < 96.0,
        "{id:#010X} reaches {worst:.1} m past its block, near the player's block while its own \
         holds no rooms"
    );
}
