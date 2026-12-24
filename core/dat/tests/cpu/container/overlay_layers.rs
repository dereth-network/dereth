//! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)
//! A world's overlay laid over a store: a record it adds or replaces is read from it, a record a
//! tombstone covers is not there (a whole landblock under a family tombstone), every other record
//! is the base's, the iterations are the base's and the overlay's together, and the base files
//! are never written. An overlay is refused over another base and for another world.
//! Fixture: small containers made in a temp folder with the dat writer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::divine::DbType;
use dereth_dat::overlay::{self, OverlayDir, OverlayError, OverlayWriter};
use dereth_dat::write::DatWriter;
use dereth_dat::{ContainerEra, DatFile, ModernDat, RetailDatStore, ITERATION_LIST};
use dereth_primitives::{AssetSource, DataId};

const KEPT: DataId = DataId(0x0600_0001);
const REPLACED: DataId = DataId(0x0600_0002);
const DELETED: DataId = DataId(0x0600_0003);
const ADDED: DataId = DataId(0x0600_0004);
const LANDBLOCK: DataId = DataId(0xA9B4_FFFF);
const ITS_CELL: DataId = DataId(0xA9B4_0100);
const OTHER_LANDBLOCK: DataId = DataId(0xA9B5_FFFF);

fn base_set(dir: &Path) {
    let make = |name: &str, block: u32, set: u32, subset: u32, records: &[(DataId, &[u8])]| {
        let mut w =
            DatWriter::create(&dir.join(name), block, set, subset, 0x400 + block * 64).unwrap();
        let all: Vec<u32> = (1..=10).collect();
        w.save(
            ITERATION_LIST,
            &dereth_dat::iteration::encode(&all),
            1,
            0,
            1,
        )
        .unwrap();
        for (id, bytes) in records {
            w.save(*id, bytes, 1, 5, 1).unwrap();
        }
    };
    make(
        ModernDat::Portal.file_name(),
        0x400,
        PORTAL_DATFILE,
        0,
        &[(KEPT, b"kept"), (REPLACED, b"old"), (DELETED, b"doomed")],
    );
    make(
        ModernDat::Cell.file_name(),
        0x100,
        CELL_DATFILE,
        1,
        &[
            (LANDBLOCK, b"land"),
            (ITS_CELL, b"room"),
            (OTHER_LANDBLOCK, b"elsewhere"),
        ],
    );
    make(ModernDat::Local.file_name(), 0x400, LOCAL_DATFILE, 1, &[]);
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dereth-overlay-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("base")).unwrap();
    d
}

fn sha(path: &Path) -> Vec<u8> {
    overlay::record_hash(&std::fs::read(path).unwrap()).to_vec()
}

/// The overlay this world was given: one revision (11) adding, replacing and deleting a portal
/// record, and one (12) deleting a whole landblock.
fn write_overlay(store: &RetailDatStore, dir: &OverlayDir, world: &str) {
    let portal = store.portal();
    let mut w = OverlayWriter::open_or_create(
        &dir.container(ModernDat::Portal),
        portal,
        "client_portal.dat",
        world,
        1,
    )
    .unwrap();
    w.save(portal, REPLACED, b"new", 1, 11, 1).unwrap();
    w.save(portal, ADDED, b"added", 1, 11, 1).unwrap();
    w.tombstone(DELETED, 0, 11).unwrap();
    w.add_iteration(11, 1).unwrap();
    w.flush(1).unwrap();
    let cell = store.cell();
    let mut c = OverlayWriter::open_or_create(
        &dir.container(ModernDat::Cell),
        cell,
        "client_cell_1.dat",
        world,
        1,
    )
    .unwrap();
    c.tombstone(LANDBLOCK, 0xFFFF_0000, 12).unwrap();
    c.add_iteration(11, 1).unwrap();
    c.add_iteration(12, 1).unwrap();
    c.flush(1).unwrap();
}

#[test]
fn an_overlay_adds_replaces_and_deletes_over_the_base_and_never_writes_it() {
    let root = scratch("layers");
    let base = root.join("base");
    base_set(&base);
    let before: Vec<Vec<u8>> = ModernDat::REQUIRED
        .iter()
        .map(|d| sha(&d.in_dir(&base)))
        .collect();
    dereth_dat::protect_install(&base);
    let store = RetailDatStore::open_dir(&base).unwrap();
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    write_overlay(&store, &dir, "world one");

    let s = store.clone().with_overlay(&dir, Some("world one")).unwrap();
    assert!(s.has_overlay());
    assert_eq!(s.read_portal(KEPT).unwrap(), b"kept");
    assert_eq!(s.read_portal(REPLACED).unwrap(), b"new");
    assert_eq!(s.read_portal(ADDED).unwrap(), b"added");
    assert!(s.read_portal(DELETED).is_err());
    assert!(!s.exists(DELETED) && s.exists(ADDED) && s.exists(KEPT));
    assert_eq!(s.resolve(ADDED).map(|r| r.0), Some(DbType::RenderSurface));
    assert_eq!(s.resolve(DELETED), None);
    assert_eq!(
        s.ids_of(DbType::RenderSurface),
        vec![KEPT, REPLACED, ADDED],
        "ascending, the deleted one gone"
    );
    assert_eq!(s.era_of(ADDED), ContainerEra::Modern);
    // The whole landblock family is gone; the other landblock stands.
    assert!(s.read_cell(LANDBLOCK).is_err() && s.read_cell(ITS_CELL).is_err());
    assert_eq!(s.read_cell(OTHER_LANDBLOCK).unwrap(), b"elsewhere");
    assert_eq!(
        s.cell().len(),
        1 + 1,
        "the other landblock and the iteration list"
    );
    assert_eq!(
        s.portal().len(),
        3 + 1,
        "three world records and the iteration list"
    );
    // The iterations are the base's run and the overlay's revisions together.
    assert_eq!(
        s.portal().iteration_list().unwrap(),
        (1..=11).collect::<Vec<_>>()
    );
    assert_eq!(
        s.cell().iteration_list().unwrap(),
        (1..=12).collect::<Vec<_>>()
    );
    // The overlay's own records are never world records.
    assert!(!s.exists(overlay::MANIFEST) && !s.exists(overlay::TOMBSTONES));
    // The store without the overlay is the base, and the base files were never written.
    assert_eq!(store.read_portal(REPLACED).unwrap(), b"old");
    let after: Vec<Vec<u8>> = ModernDat::REQUIRED
        .iter()
        .map(|d| sha(&d.in_dir(&base)))
        .collect();
    assert_eq!(before, after);
    // A reload reads the overlay again.
    let mut again = s.clone();
    again.reload().unwrap();
    assert_eq!(again.read_portal(REPLACED).unwrap(), b"new");
    let _ = std::fs::remove_dir_all(&root);
}

/// Behaviour: presentation.era.a-picture-a-world-took-away-is-still-drawn-by-the-interface
#[test]
fn the_interface_reads_the_worlds_pictures_and_the_installed_ones_the_world_deleted() {
    const PALETTE: DataId = DataId(0x0400_0001);
    let root = scratch("interface");
    let base = root.join("base");
    base_set(&base);
    {
        let mut w = DatWriter::open(&ModernDat::Portal.in_dir(&base)).unwrap();
        w.save(PALETTE, b"colors", 1, 5, 1).unwrap();
    }
    let store = Arc::new(RetailDatStore::open_dir(&base).unwrap());
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    write_overlay(&store, &dir, "w");
    {
        let portal = store.portal();
        let at = dir.container(ModernDat::Portal);
        let mut w =
            OverlayWriter::open_or_create(&at, portal, "client_portal.dat", "w", 1).unwrap();
        w.tombstone(PALETTE, 0, 11).unwrap();
        w.flush(1).unwrap();
    }
    let laid = RetailDatStore::clone(&store).with_overlay(&dir, Some("w"));
    let world = Arc::new(laid.unwrap());
    let interface = world.interface_files();

    assert_eq!(interface.read(DELETED).unwrap(), b"doomed");
    assert_eq!(interface.read_portal(DELETED).unwrap(), b"doomed");
    assert!(interface.exists(DELETED));
    assert_eq!(
        interface.ids_of(DbType::RenderSurface),
        vec![KEPT, REPLACED, DELETED, ADDED]
    );
    // A picture the world has is the world's, as it is in the world.
    assert_eq!(interface.read(REPLACED).unwrap(), b"new");
    assert_eq!(interface.read(ADDED).unwrap(), b"added");
    assert_eq!(interface.read(KEPT).unwrap(), b"kept");
    // Only what the screens are made of comes back, and only for the interface.
    assert!(!interface.exists(PALETTE) && interface.read(PALETTE).is_err());
    assert!(!world.exists(DELETED) && world.read(DELETED).is_err());

    // With no overlay the interface reads the store itself.
    assert!(Arc::ptr_eq(&store.interface_files(), &store));
    let _ = std::fs::remove_dir_all(&root);
}

/// An id table of `id` holding `entries`, each named by its number.
fn id_table(id: DataId, entries: &[(u32, u32)]) -> Vec<u8> {
    let count = u8::try_from(entries.len()).unwrap();
    let mut b = id.0.to_le_bytes().to_vec();
    for _ in 0..2 {
        b.extend([1, count]);
        for (key, value) in entries {
            b.extend(key.to_le_bytes());
            b.extend(value.to_le_bytes());
        }
        b.extend([1, count]);
        for (key, value) in entries {
            b.extend(key.to_le_bytes());
            b.push(4);
            b.extend(value.to_be_bytes());
        }
    }
    b
}

/// Behaviour: presentation.era.a-picture-a-world-took-away-is-still-drawn-by-the-interface
#[test]
fn the_interface_reads_a_worlds_id_table_with_the_entries_it_lacks() {
    const TABLE: DataId = DataId(0x2500_0004);
    const GONE: DataId = DataId(0x2500_0005);
    const OPTIONS: DataId = DataId(0x7800_0000);
    let root = scratch("id-table");
    let base = root.join("base");
    base_set(&base);
    let installed = id_table(TABLE, &[(1, 0x10), (2, 0x20), (3, 0x30)]);
    let gone = id_table(GONE, &[(1, 0x50)]);
    {
        let mut w = DatWriter::open(&ModernDat::Portal.in_dir(&base)).unwrap();
        w.save(TABLE, &installed, 1, 5, 1).unwrap();
        w.save(GONE, &gone, 1, 5, 1).unwrap();
        w.save(OPTIONS, b"captions", 1, 5, 1).unwrap();
    }
    let store = Arc::new(RetailDatStore::open_dir(&base).unwrap());
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    write_overlay(&store, &dir, "w");
    let worlds = id_table(TABLE, &[(2, 0x21), (9, 0x90)]);
    {
        let portal = store.portal();
        let at = dir.container(ModernDat::Portal);
        let mut w =
            OverlayWriter::open_or_create(&at, portal, "client_portal.dat", "w", 1).unwrap();
        w.save(portal, TABLE, &worlds, 1, 11, 1).unwrap();
        w.tombstone(GONE, 0, 11).unwrap();
        w.tombstone(OPTIONS, 0, 11).unwrap();
        w.flush(1).unwrap();
    }
    let laid = RetailDatStore::clone(&store).with_overlay(&dir, Some("w"));
    let world = Arc::new(laid.unwrap());
    let interface = world.interface_files();

    // The world's entries are its own, and the two it lacks follow them.
    assert_eq!(
        interface.read_portal(TABLE).unwrap(),
        id_table(TABLE, &[(2, 0x21), (9, 0x90), (1, 0x10), (3, 0x30)])
    );
    assert_eq!(interface.read_portal(GONE).unwrap(), gone);
    // What the option pages say of their options comes back too.
    assert_eq!(interface.read_portal(OPTIONS).unwrap(), b"captions");
    // The world itself has only what it was given.
    assert_eq!(world.read_portal(TABLE).unwrap(), worlds);
    assert!(world.read_portal(GONE).is_err() && world.read_portal(OPTIONS).is_err());
    assert_eq!(
        store.interface_files().read_portal(TABLE).unwrap(),
        installed
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_overlay_is_refused_over_another_base_for_another_world_and_in_a_base_folder() {
    let root = scratch("refusals");
    let base = root.join("base");
    base_set(&base);
    let store = RetailDatStore::open_dir(&base).unwrap();
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    write_overlay(&store, &dir, "world one");
    assert_eq!(dir.world_key().as_deref(), Some("world one"));

    assert!(matches!(
        store.clone().with_overlay(&dir, Some("world two")),
        Err(OverlayError::OtherWorld { .. })
    ));
    assert!(matches!(
        OverlayDir::new(&base),
        Err(OverlayError::BaseFolder(_))
    ));
    // Another base: the same files, one record changed.
    {
        let mut w = DatWriter::open(&ModernDat::Portal.in_dir(&base)).unwrap();
        w.save(KEPT, b"changed", 1, 6, 2).unwrap();
    }
    let changed = RetailDatStore::open_dir(&base).unwrap();
    let refused = changed.with_overlay(&dir, None);
    assert!(
        matches!(refused, Err(OverlayError::BaseMismatch { .. })),
        "{refused:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_record_older_than_the_one_in_force_is_refused_and_the_overlay_copy_wins_over_a_tombstone() {
    let root = scratch("older");
    let base = root.join("base");
    base_set(&base);
    let store = RetailDatStore::open_dir(&base).unwrap();
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    let portal: DatFile = store.portal().clone();
    let mut w = OverlayWriter::open_or_create(
        &dir.container(ModernDat::Portal),
        &portal,
        "client_portal.dat",
        "w",
        1,
    )
    .unwrap();
    assert_eq!(
        w.save(&portal, KEPT, b"older", 1, 4, 1).unwrap(),
        dereth_dat::SaveOutcome::RefusedOlderIteration
    );
    w.tombstone(DELETED, 0, 11).unwrap();
    // Deleted, then sent again in a later revision: the overlay's copy is read.
    w.save(&portal, DELETED, b"back", 1, 12, 1).unwrap();
    w.flush(1).unwrap();
    drop(w);
    let s = store.with_overlay(&dir, Some("w")).unwrap();
    assert_eq!(s.read_portal(KEPT).unwrap(), b"kept");
    assert_eq!(s.read_portal(DELETED).unwrap(), b"back");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_reverted_record_reads_as_the_bases_again_and_an_added_one_is_gone() {
    let root = scratch("revert");
    let base = root.join("base");
    base_set(&base);
    let store = RetailDatStore::open_dir(&base).unwrap();
    let dir = OverlayDir::new(&root.join("overlay")).unwrap();
    write_overlay(&store, &dir, "w");
    let portal: DatFile = store.portal().clone();
    let mut w = OverlayWriter::open_or_create(
        &dir.container(ModernDat::Portal),
        &portal,
        "client_portal.dat",
        "w",
        1,
    )
    .unwrap();
    assert!(w.revert(REPLACED).unwrap());
    assert!(w.revert(ADDED).unwrap());
    assert!(!w.revert(KEPT).unwrap(), "the overlay never held it");
    assert!(
        w.revert(overlay::MANIFEST).is_err(),
        "an overlay's own record"
    );
    assert_eq!(w.hash_of(REPLACED), None);
    w.flush(1).unwrap();
    drop(w);
    let s = store.with_overlay(&dir, Some("w")).unwrap();
    assert_eq!(s.read_portal(REPLACED).unwrap(), b"old");
    assert!(!s.exists(ADDED));
    // A tombstone stands: reverting is not undeleting.
    assert!(!s.exists(DELETED));
    let _ = std::fs::remove_dir_all(&root);
}
