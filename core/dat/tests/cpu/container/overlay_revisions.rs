//! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)
//! A world published again as the next revision of its overlay: what reads as it did keeps its
//! revision, what changed or is new goes into the next one, what is gone is deleted in it, and the
//! earlier deletions stay. A client patched to the last revision and given only the next one, and
//! a client given every revision, then read exactly the new world. A world that changes nothing
//! adds no revision; one that stops changing a file has it read as the base again.
//! Fixture: small containers made in a temp folder with the dat writer, and a client overlay
//! patched by revision as a server patches one.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::overlay::{Layer, OverlayDir, OverlayWriter};
use dereth_dat::revise::{self, ReviseError};
use dereth_dat::write::DatWriter;
use dereth_dat::{DatFile, ModernDat, ITERATION_LIST};
use dereth_primitives::DataId;

const WORLD: &str = "a world published twice";
const A: DataId = DataId(0x0600_0001);
const B: DataId = DataId(0x0600_0002);
const C: DataId = DataId(0x0600_0003);
const X: DataId = DataId(0x0600_0010);
const Y: DataId = DataId(0x0600_0011);
const LANDBLOCK: DataId = DataId(0xA9B4_FFFF);
const ROOM_1: DataId = DataId(0xA9B4_0100);
const ROOM_2: DataId = DataId(0xA9B4_0101);
const ELSEWHERE: DataId = DataId(0xA9B5_FFFF);

/// The base: ten iterations, the pictures A, B and C, and two landblocks, one with two rooms.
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
        &[(A, b"a"), (B, b"b"), (C, b"c")],
    );
    make(
        ModernDat::Cell.file_name(),
        0x100,
        CELL_DATFILE,
        1,
        &[
            (LANDBLOCK, b"land"),
            (ROOM_1, b"room one"),
            (ROOM_2, b"room two"),
            (ELSEWHERE, b"elsewhere"),
        ],
    );
    make(ModernDat::Local.file_name(), 0x400, LOCAL_DATFILE, 1, &[]);
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dereth-revisions-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("base")).unwrap();
    d
}

/// What one build of the world changes in a file: records and deletions.
#[derive(Clone, Default)]
struct Changes {
    put: Vec<(DataId, &'static [u8])>,
    gone: Vec<DataId>,
}

/// A build's overlay, as a world builder writes one: every change in one revision past the base.
fn build(dir: &Path, bases: &[(ModernDat, DatFile)], files: &[(ModernDat, Changes)]) -> OverlayDir {
    let _ = std::fs::remove_dir_all(dir);
    let out = OverlayDir::new(dir).unwrap();
    for (t, changes) in files {
        let base = &bases.iter().find(|(b, _)| b == t).unwrap().1;
        let revision = dereth_dat::decompose::revision_over(base);
        let mut w =
            OverlayWriter::open_or_create(&out.container(*t), base, t.file_name(), WORLD, 0)
                .unwrap();
        for id in &changes.gone {
            w.tombstone(*id, 0, revision).unwrap();
        }
        for (id, bytes) in &changes.put {
            w.put(*id, bytes, 3, revision, 0).unwrap();
        }
        w.add_iteration(revision, 0).unwrap();
        w.flush(0).unwrap();
    }
    out
}

fn bases(dir: &Path) -> Vec<(ModernDat, DatFile)> {
    [ModernDat::Portal, ModernDat::Cell, ModernDat::Local]
        .into_iter()
        .map(|t| (t, DatFile::open(&t.in_dir(dir)).unwrap()))
        .collect()
}

/// `base` with the overlay in `dir` over it, when the folder has one for this file.
fn read_through(dir: &OverlayDir, t: ModernDat, base: &DatFile) -> DatFile {
    match dir.layer_over(t, base, None).unwrap() {
        Some(layer) => base.layered(Arc::new(layer)),
        None => base.base(),
    }
}

/// Bring the client's overlay `client` to the server's `served`, revision by revision, as a server
/// patches a client: each revision the client lacks has its deletions made and its records saved
/// (the save rule refusing an older record), and is then recorded. Answers the revisions sent.
fn patch(client: &OverlayDir, served: &OverlayDir, bases: &[(ModernDat, DatFile)]) -> Vec<u32> {
    let mut sent = Vec::new();
    for (t, base) in bases {
        let Some(server) = served.layer_over(*t, base, Some(WORLD)).unwrap() else {
            continue;
        };
        let have: BTreeSet<u32> = read_through(client, *t, base)
            .iteration_list()
            .unwrap()
            .into_iter()
            .collect();
        let missing: Vec<u32> = server
            .iterations()
            .iter()
            .copied()
            .filter(|r| !have.contains(r))
            .collect();
        if missing.is_empty() {
            continue;
        }
        let mut w = client.writer(*t, base, t.file_name(), WORLD, 1).unwrap();
        for r in &missing {
            for x in server.tombstones().iter().filter(|x| x.iteration == *r) {
                w.tombstone(DataId(x.id), x.mask, *r).unwrap();
            }
            let records: Vec<DataId> = server
                .records()
                .filter(|(_, e)| e.iteration == *r)
                .map(|(id, _)| id)
                .collect();
            for id in records {
                let bytes = server.read(id).unwrap();
                w.save(base, id, &bytes, 3, *r, 1).unwrap();
            }
            w.add_iteration(*r, 1).unwrap();
            sent.push(*r);
        }
        w.flush(1).unwrap();
    }
    sent
}

/// How many records and deletions `served` would send `client`: those of every revision the
/// client doesn't hold.
fn records_to_send(
    client: &OverlayDir,
    served: &OverlayDir,
    bases: &[(ModernDat, DatFile)],
) -> usize {
    let mut n = 0;
    for (t, base) in bases {
        let Some(server) = served.layer_over(*t, base, Some(WORLD)).unwrap() else {
            continue;
        };
        let have: BTreeSet<u32> = read_through(client, *t, base)
            .iteration_list()
            .unwrap()
            .into_iter()
            .collect();
        n += server
            .records()
            .filter(|(_, e)| !have.contains(&e.iteration))
            .count();
        n += server
            .tombstones()
            .iter()
            .filter(|x| !have.contains(&x.iteration))
            .count();
    }
    n
}

/// The client's files read exactly as the world's: every record either side has, and as many
/// records. The iteration lists are each overlay's own.
fn assert_reads_as(client: &OverlayDir, world: &OverlayDir, bases: &[(ModernDat, DatFile)]) {
    for (t, base) in bases {
        let mine = read_through(client, *t, base);
        let theirs = read_through(world, *t, base);
        assert_eq!(mine.len(), theirs.len(), "{t:?}: as many records");
        let ids: BTreeSet<DataId> = mine.iter_ids().chain(theirs.iter_ids()).collect();
        for id in ids.into_iter().filter(|id| *id != ITERATION_LIST) {
            assert_eq!(mine.read(id).ok(), theirs.read(id).ok(), "{t:?} {id:?}");
        }
    }
}

/// The client holds every revision the published overlay has.
fn assert_iterations_of(
    client: &OverlayDir,
    published: &OverlayDir,
    bases: &[(ModernDat, DatFile)],
) {
    for (t, base) in bases {
        assert_eq!(
            read_through(client, *t, base).iteration_list().unwrap(),
            read_through(published, *t, base).iteration_list().unwrap(),
            "{t:?}"
        );
    }
}

/// The first build: A changed, X added and B deleted in the portal; the first room changed.
fn first() -> Vec<(ModernDat, Changes)> {
    vec![
        (
            ModernDat::Portal,
            Changes {
                put: vec![(A, b"a, first"), (X, b"x")],
                gone: vec![B],
            },
        ),
        (
            ModernDat::Cell,
            Changes {
                put: vec![(ROOM_1, b"room one, first")],
                gone: vec![],
            },
        ),
    ]
}

/// The second build: A changed again, B back as it was, X gone, Y added and C deleted; the first
/// room as it was in the first build, the second room deleted.
fn second() -> Vec<(ModernDat, Changes)> {
    vec![
        (
            ModernDat::Portal,
            Changes {
                put: vec![(A, b"a, second"), (Y, b"y")],
                gone: vec![C],
            },
        ),
        (
            ModernDat::Cell,
            Changes {
                put: vec![(ROOM_1, b"room one, first")],
                gone: vec![ROOM_2],
            },
        ),
    ]
}

#[test]
fn skipping_the_month_a_record_came_back_keeps_its_latest_deletion() {
    let root = scratch("skip-return");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let start = build(&root.join("first"), &bases, &first());
    let middle = build(&root.join("second"), &bases, &second());
    let back = OverlayDir::new(&root.join("back")).unwrap();
    let gone = OverlayDir::new(&root.join("gone")).unwrap();
    // B is absent in 11, restored to its base contents in 12, then removed in 13.
    revise::revise_folder(&bases, Some(&start), &middle, &back, WORLD).unwrap();
    revise::revise_folder(&bases, Some(&back), &start, &gone, WORLD).unwrap();
    let client = OverlayDir::new(&root.join("client")).unwrap();
    patch(&client, &start, &bases);
    patch(&client, &gone, &bases);
    assert_reads_as(&client, &gone, &bases);
    assert_iterations_of(&client, &gone, &bases);
    let deletions = |dir: &OverlayDir| {
        dir.layer_over(ModernDat::Portal, &bases[0].1, Some(WORLD))
            .unwrap()
            .unwrap()
            .tombstones()
            .to_vec()
    };
    let wanted = deletions(&gone);
    assert!(wanted.iter().any(|t| t.id == B.raw() && t.iteration == 13));
    assert_eq!(deletions(&client), wanted);
    assert!(patch(&client, &gone, &bases).is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn repeated_deletions_keep_the_latest_revision_of_each_mask() {
    let root = scratch("repeat-mask");
    base_set(&root.join("base"));
    let cell = ModernDat::Cell;
    let base = DatFile::open(&cell.in_dir(&root.join("base"))).unwrap();
    let client = OverlayDir::new(&root.join("client")).unwrap();
    let mask = 0xFFFF_0000;
    let block = DataId(ROOM_1.raw() & mask);
    {
        let mut w = client
            .writer(cell, &base, cell.file_name(), WORLD, 1)
            .unwrap();
        w.tombstone(ROOM_1, mask, 11).unwrap();
        w.tombstone(block, 0, 12).unwrap();
        w.tombstone(ROOM_2, mask, 14).unwrap();
        w.tombstone(ROOM_1, mask, 13).unwrap();
        w.flush(1).unwrap();
    }
    let layer = client
        .layer_over(cell, &base, Some(WORLD))
        .unwrap()
        .unwrap();
    let gone: Vec<_> = layer
        .tombstones()
        .iter()
        .map(|t| (t.id, t.mask, t.iteration))
        .collect();
    assert_eq!(gone, [(block.raw(), 0, 12), (block.raw(), mask, 14)]);
    drop(layer);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn lifting_a_batch_keeps_the_same_rooms_and_deletions_as_lifting_them_one_at_a_time() {
    let root = scratch("batch-lift");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let cell = ModernDat::Cell;
    let base = &bases[1].1;
    let mask = 0xFFFF_0000;
    let block = LANDBLOCK.raw() & mask;
    let keep = BTreeSet::from([(ROOM_2.raw(), 0), (ELSEWHERE.raw() & mask, mask)]);
    let make = |name: &str, batch: bool| {
        let dir = OverlayDir::new(&root.join(name)).unwrap();
        let mut w = dir.writer(cell, base, cell.file_name(), WORLD, 1).unwrap();
        for (id, m) in [
            (ROOM_1, 0),
            (ROOM_2, 0),
            (LANDBLOCK, mask),
            (ELSEWHERE, mask),
        ] {
            w.tombstone(id, m, 11).unwrap();
        }
        w.put(LANDBLOCK, b"new land", 1, 12, 0).unwrap();
        if batch {
            let mut visited = 0;
            assert_eq!(
                w.retain_tombstones(|t| {
                    visited += 1;
                    keep.contains(&(t.id, t.mask))
                }),
                2
            );
            assert_eq!(visited, 4);
            assert_eq!(w.retain_tombstones(|_| true), 0);
        } else {
            for gone in [(ROOM_1.raw(), 0), (block, mask)] {
                assert_eq!(w.retain_tombstones(|t| (t.id, t.mask) != gone), 1);
            }
        }
        w.add_iteration(11, 0).unwrap();
        w.add_iteration(12, 0).unwrap();
        w.flush(1).unwrap();
        dir
    };
    let one = make("one", false);
    let batch = make("batch", true);
    assert_reads_as(&batch, &one, &bases);
    assert_iterations_of(&batch, &one, &bases);
    let layer = |d: &OverlayDir| d.layer_over(cell, base, Some(WORLD)).unwrap().unwrap();
    assert_eq!(layer(&batch).tombstones(), layer(&one).tombstones());
    let read = read_through(&batch, cell, base);
    assert_eq!(read.read(LANDBLOCK).unwrap(), b"new land");
    assert_eq!(read.read(ROOM_1).unwrap(), b"room one");
    assert!(read.read(ROOM_2).is_err());
    assert!(read.read(ELSEWHERE).is_err());
    drop(read);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_client_patched_to_the_last_publish_is_sent_the_next_revision_alone_and_reads_the_new_world() {
    let root = scratch("twice");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let first_build = build(&root.join("build-1"), &bases, &first());
    let publish_1 = OverlayDir::new(&root.join("publish-1")).unwrap();
    let r1 = revise::revise_folder(&bases, None, &first_build, &publish_1, WORLD).unwrap();
    assert_eq!(
        r1.iter().map(|(_, r)| r.revision).collect::<Vec<_>>(),
        [Some(11), Some(11), None],
        "a world's first publish is one revision past its base"
    );
    assert!(
        !publish_1.holds(ModernDat::Local),
        "a file it does not change"
    );
    assert_reads_as(&publish_1, &first_build, &bases);

    // A client patched to the first publish.
    let client = OverlayDir::new(&root.join("client")).unwrap();
    assert_eq!(patch(&client, &publish_1, &bases), [11, 11]);
    assert_reads_as(&client, &first_build, &bases);
    assert_iterations_of(&client, &publish_1, &bases);

    let second_build = build(&root.join("build-2"), &bases, &second());
    let publish_2 = OverlayDir::new(&root.join("publish-2")).unwrap();
    let r2 =
        revise::revise_folder(&bases, Some(&publish_1), &second_build, &publish_2, WORLD).unwrap();
    let portal = &r2[0].1;
    assert_eq!(portal.revision, Some(12));
    assert_eq!(portal.revisions, [11, 12]);
    // A again and Y; B as the base has it, over its earlier deletion.
    assert_eq!((portal.changed, portal.deleted, portal.kept), (3, 2, 0));
    let cell = &r2[1].1;
    assert_eq!(
        (cell.revision, cell.changed, cell.deleted, cell.kept),
        (Some(12), 0, 1, 1)
    );
    assert_reads_as(&publish_2, &second_build, &bases);
    // What reads as it did keeps its revision; the earlier deletion stays in its own.
    let layer = |t: ModernDat| -> Layer {
        publish_2
            .layer_over(t, &bases.iter().find(|(b, _)| *b == t).unwrap().1, None)
            .unwrap()
            .unwrap()
    };
    assert_eq!(layer(ModernDat::Cell).record(ROOM_1).unwrap().iteration, 11);
    assert_eq!(layer(ModernDat::Portal).record(A).unwrap().iteration, 12);
    let gone: Vec<(u32, u32)> = layer(ModernDat::Portal)
        .tombstones()
        .iter()
        .map(|t| (t.id, t.iteration))
        .collect();
    assert_eq!(gone, [(C.raw(), 12), (X.raw(), 12)]);

    // The client patched to the first publish is sent the second's revision alone.
    assert_eq!(patch(&client, &publish_2, &bases), [12, 12]);
    assert_reads_as(&client, &second_build, &bases);
    assert_iterations_of(&client, &publish_2, &bases);
    // A client with nothing is sent both, and reads the same world.
    let new_client = OverlayDir::new(&root.join("new-client")).unwrap();
    assert_eq!(patch(&new_client, &publish_2, &bases), [11, 12, 11, 12]);
    assert_reads_as(&new_client, &second_build, &bases);
    assert_iterations_of(&new_client, &publish_2, &bases);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_publish_that_changes_nothing_adds_no_revision_and_one_that_stops_changing_a_file_restores_it()
{
    let root = scratch("again");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let first_build = build(&root.join("build-1"), &bases, &first());
    let publish_1 = OverlayDir::new(&root.join("publish-1")).unwrap();
    revise::revise_folder(&bases, None, &first_build, &publish_1, WORLD).unwrap();
    let client = OverlayDir::new(&root.join("client")).unwrap();
    patch(&client, &publish_1, &bases);

    // The same world again: the same revisions, and nothing for the client.
    let same = OverlayDir::new(&root.join("publish-same")).unwrap();
    let r = revise::revise_folder(&bases, Some(&publish_1), &first_build, &same, WORLD).unwrap();
    assert!(r
        .iter()
        .all(|(_, r)| r.revision.is_none() && r.changed + r.deleted == 0));
    assert_eq!(r[0].1.revisions, [11]);
    assert!(patch(&client, &same, &bases).is_empty());
    assert_reads_as(&same, &first_build, &bases);

    // The world stops changing the cell file: its next revision reads as the base.
    let portal_only = build(&root.join("build-portal"), &bases, &first()[..1]);
    let publish_2 = OverlayDir::new(&root.join("publish-2")).unwrap();
    let r = revise::revise_folder(&bases, Some(&same), &portal_only, &publish_2, WORLD).unwrap();
    assert_eq!(r[0].1.revision, None, "the portal reads as it did");
    assert_eq!(r[1].1.revision, Some(12));
    assert!(
        publish_2.holds(ModernDat::Cell),
        "a revision to bring a client back to the base"
    );
    assert_eq!(patch(&client, &publish_2, &bases), [12]);
    assert_reads_as(&client, &portal_only, &bases);
    assert_iterations_of(&client, &publish_2, &bases);
    let cell = read_through(&client, ModernDat::Cell, &bases[1].1);
    assert_eq!(cell.read(ROOM_1).unwrap(), b"room one");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_overlay_with_its_worlds_own_iterations_is_not_revised() {
    let root = scratch("own");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let own = OverlayDir::new(&root.join("own")).unwrap();
    let portal = &bases[0].1;
    let mut w = OverlayWriter::open_or_create(
        &own.container(ModernDat::Portal),
        portal,
        "client_portal.dat",
        WORLD,
        0,
    )
    .unwrap();
    w.put(A, b"a", 3, 7, 0).unwrap();
    w.set_exact_iterations(&[1, 2, 7], 0).unwrap();
    w.flush(0).unwrap();
    drop(w);
    let out = OverlayDir::new(&root.join("out")).unwrap();
    let e = revise::revise_folder(&bases, None, &own, &out, WORLD).unwrap_err();
    assert!(matches!(e, ReviseError::OwnIterations(_)), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A world published by generation (its content's, from a ledger): each publish holds its
/// generation's iterations, unbroken, a generation it skipped among them; what changed goes into
/// the last of them and what reads as it did keeps its own. A client patched to an earlier
/// generation is sent only the iterations it lacks and reads the new world; one with nothing is
/// sent every one. A last overlay numbered past the new generation is refused.
#[test]
fn a_publish_by_generation_raises_only_what_changed_and_holds_every_iteration_of_it() {
    let root = scratch("generations");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let first_build = build(&root.join("build-1"), &bases, &first());
    let publish_1 = OverlayDir::new(&root.join("publish-1")).unwrap();
    let r1 =
        revise::revise_folder_at(&bases, None, &first_build, &publish_1, WORLD, Some(1)).unwrap();
    assert_eq!(
        r1[0].1.revisions,
        [11],
        "generation 1: one iteration past the base"
    );
    let client = OverlayDir::new(&root.join("client")).unwrap();
    assert_eq!(patch(&client, &publish_1, &bases), [11, 11]);

    // Generation 3 (the ledger's second was never served): its three iterations.
    let second_build = build(&root.join("build-2"), &bases, &second());
    let publish_3 = OverlayDir::new(&root.join("publish-3")).unwrap();
    let r3 = revise::revise_folder_at(
        &bases,
        Some(&publish_1),
        &second_build,
        &publish_3,
        WORLD,
        Some(3),
    )
    .unwrap();
    assert_eq!(r3[0].1.revisions, [11, 12, 13]);
    assert_eq!(r3[1].1.revisions, [11, 12, 13]);
    assert!(
        !publish_3.holds(ModernDat::Local),
        "a file it does not change"
    );
    let layer = |t: ModernDat| -> Layer {
        publish_3
            .layer_over(t, &bases.iter().find(|(b, _)| *b == t).unwrap().1, None)
            .unwrap()
            .unwrap()
    };
    assert_eq!(
        layer(ModernDat::Cell).record(ROOM_1).unwrap().iteration,
        11,
        "as it was: its own"
    );
    assert_eq!(layer(ModernDat::Portal).record(A).unwrap().iteration, 13);
    assert_reads_as(&publish_3, &second_build, &bases);

    // The client from generation 1 is sent the two it lacks; what changed is in the last.
    assert_eq!(patch(&client, &publish_3, &bases), [12, 13, 12, 13]);
    assert_reads_as(&client, &second_build, &bases);
    assert_iterations_of(&client, &publish_3, &bases);
    let new_client = OverlayDir::new(&root.join("new-client")).unwrap();
    assert_eq!(
        patch(&new_client, &publish_3, &bases),
        [11, 12, 13, 11, 12, 13]
    );
    assert_reads_as(&new_client, &second_build, &bases);

    // A last overlay of generation 3 under a new generation 2 is numbered past it.
    let back = OverlayDir::new(&root.join("publish-back")).unwrap();
    let e = revise::revise_folder_at(
        &bases,
        Some(&publish_3),
        &first_build,
        &back,
        WORLD,
        Some(2),
    )
    .unwrap_err();
    assert!(matches!(e, ReviseError::Numbering { .. }), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

/// **A record laid over a served overlay is its next revision, and a client holding the overlay
/// is sent that alone**: a host laying its own record over the overlay it serves (a land) writes a
/// folder that reads as the overlay with the record over it, every record of the overlay in the
/// revision it had, the overlay's other files beside it; laid again the same, it adds nothing, and
/// laid again changed, one revision more.
#[test]
fn a_record_laid_over_an_overlay_is_its_next_revision_alone() {
    const TABLE: DataId = DataId(0x0E00_0002);
    let root = scratch("laid");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let land = root.join("land");
    build(&land, &bases, &first());
    std::fs::write(land.join("land.toml"), "land = 1\n").unwrap();
    let served = root.join("served");
    let lay = |payload: &[u8]| {
        revise::lay_over_folder(
            &bases,
            &land,
            &[revise::Laid {
                target: ModernDat::Portal,
                id: TABLE,
                payload: payload.to_vec(),
            }],
            &served,
        )
        .unwrap()
    };
    let client = build(&root.join("client"), &bases, &first());

    lay(b"the world's table");
    let dir = OverlayDir::new(&served).unwrap();
    let sent = patch(&client, &dir, &bases);
    assert_eq!(sent.len(), 1, "the record's revision alone: {sent:?}");
    assert_reads_as(&client, &dir, &bases);
    let portal = read_through(&dir, ModernDat::Portal, &bases[0].1);
    assert_eq!(portal.read(TABLE).unwrap(), b"the world's table");
    assert_eq!(
        portal.read(A).unwrap(),
        b"a, first",
        "the overlay's records stay"
    );
    let land_portal = read_through(
        &OverlayDir::new(&land).unwrap(),
        ModernDat::Portal,
        &bases[0].1,
    );
    assert_eq!(
        portal.entry(A).map(|e| e.iteration),
        land_portal.entry(A).map(|e| e.iteration),
        "in the revision they had"
    );
    assert!(
        served.join("land.toml").is_file(),
        "the overlay's other files beside it"
    );

    lay(b"the world's table");
    assert!(
        patch(&client, &OverlayDir::new(&served).unwrap(), &bases).is_empty(),
        "laid again the same, nothing is added"
    );
    lay(b"another table");
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(
        patch(&client, &dir, &bases).len(),
        1,
        "changed, one revision more"
    );
    assert_reads_as(&client, &dir, &bases);
    let _ = std::fs::remove_dir_all(&root);
}

/// **A served layer is written only for the records that change**: laid again over the same overlay
/// with the same records, nothing in the folder is written; one record of several changed goes
/// into one revision more alone; a record laid no more reads as the overlay has it again, and one
/// neither the overlay nor the base holds is deleted, each in one revision more; and a client
/// holding the layer served before is sent that, and reads the world laid now.
#[test]
fn a_served_layer_is_written_only_for_the_records_that_change() {
    const TABLE: DataId = DataId(0x0E00_0002);
    let root = scratch("laid-changes");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let land = root.join("land");
    build(&land, &bases, &first());
    let served = root.join("served");
    let lay = |records: &[(DataId, &[u8])]| {
        let laid: Vec<revise::Laid> = records
            .iter()
            .map(|(id, payload)| revise::Laid {
                target: ModernDat::Portal,
                id: *id,
                payload: payload.to_vec(),
            })
            .collect();
        revise::lay_over_folder(&bases, &land, &laid, &served).unwrap()
    };
    // Each file of the served folder, by its name, with its size and when it was written.
    let files = || -> Vec<(String, u64, std::time::SystemTime)> {
        let mut out: Vec<_> = std::fs::read_dir(&served)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let m = e.metadata().unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    m.len(),
                    m.modified().unwrap(),
                )
            })
            .collect();
        out.sort();
        out
    };
    let portal = |dir: &OverlayDir| read_through(dir, ModernDat::Portal, &bases[0].1);

    lay(&[(TABLE, b"the table"), (A, b"a, the world's")]);
    let before = files();
    assert!(lay(&[(TABLE, b"the table"), (A, b"a, the world's")]).is_empty());
    assert_eq!(files(), before, "laid again the same: nothing written");
    let client = build(&root.join("client"), &bases, &first());
    patch(&client, &OverlayDir::new(&served).unwrap(), &bases);

    lay(&[(TABLE, b"another table"), (A, b"a, the world's")]);
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(
        records_to_send(&client, &dir, &bases),
        1,
        "the changed one alone"
    );
    patch(&client, &dir, &bases);
    assert_reads_as(&client, &dir, &bases);
    assert_eq!(portal(&client).read(TABLE).unwrap(), b"another table");

    lay(&[(TABLE, b"another table")]);
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(
        records_to_send(&client, &dir, &bases),
        1,
        "the one laid no more"
    );
    patch(&client, &dir, &bases);
    assert_reads_as(&client, &dir, &bases);
    assert_eq!(
        portal(&client).read(A).unwrap(),
        b"a, first",
        "as the land has it"
    );

    lay(&[]);
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(records_to_send(&client, &dir, &bases), 1, "its deletion");
    patch(&client, &dir, &bases);
    assert_reads_as(&client, &dir, &bases);
    assert!(portal(&client).read(TABLE).is_err(), "no one holds it");
    let _ = std::fs::remove_dir_all(&root);
}

/// **Laying over a land the first time writes what revising it would**: records laid over a land
/// (one new, one the land changes, one as the land has it already, one in the cell file) make the
/// same layer as a copy of the land with the records written in, revised after the land: the same
/// iterations, every record in the same revision with the same bytes, and the same deletions.
#[test]
fn a_first_lay_over_a_land_is_the_land_revised_with_its_records() {
    const TABLE: DataId = DataId(0x0E00_0002);
    let root = scratch("laid-first");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let land = root.join("land");
    build(&land, &bases, &first());
    let laid = [
        (ModernDat::Portal, TABLE, &b"the table"[..]),
        (ModernDat::Portal, A, b"a, the world's"),
        (ModernDat::Portal, X, b"x"),
        (ModernDat::Cell, ROOM_1, b"room one, the world's"),
    ];
    let records: Vec<revise::Laid> = laid
        .iter()
        .map(|&(target, id, payload)| revise::Laid {
            target,
            id,
            payload: payload.to_vec(),
        })
        .collect();
    let served = root.join("served");
    revise::lay_over_folder(&bases, &land, &records, &served).unwrap();

    // The same, as a fresh copy of the land with the records written in, revised after the land.
    let fresh = root.join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    for e in std::fs::read_dir(&land).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), fresh.join(e.file_name())).unwrap();
    }
    let fresh_dir = OverlayDir::new(&fresh).unwrap();
    for (t, base) in &bases {
        let mine: Vec<&revise::Laid> = records.iter().filter(|r| r.target == *t).collect();
        if mine.is_empty() {
            continue;
        }
        let next = fresh_dir
            .layer_over(*t, base, None)
            .unwrap()
            .and_then(|l| l.iterations().last().copied())
            .map_or_else(|| dereth_dat::decompose::revision_over(base), |i| i + 1);
        let mut w = fresh_dir.writer(*t, base, t.file_name(), WORLD, 0).unwrap();
        for r in mine {
            w.put(r.id, &r.payload, 1, next, 0).unwrap();
        }
        w.add_iteration(next, 0).unwrap();
        w.flush(0).unwrap();
    }
    let revised = OverlayDir::new(&root.join("revised")).unwrap();
    revise::revise_folder(
        &bases,
        Some(&OverlayDir::new(&land).unwrap()),
        &fresh_dir,
        &revised,
        WORLD,
    )
    .unwrap();

    let dir = OverlayDir::new(&served).unwrap();
    for (t, base) in &bases {
        let (a, b) = (
            dir.layer_over(*t, base, None).unwrap(),
            revised.layer_over(*t, base, None).unwrap(),
        );
        let (Some(a), Some(b)) = (a, b) else {
            assert!(
                dir.layer_over(*t, base, None).unwrap().is_none()
                    == revised.layer_over(*t, base, None).unwrap().is_none(),
                "{t:?}"
            );
            continue;
        };
        assert_eq!(a.iterations(), b.iterations(), "{t:?}: iterations");
        let records = |l: &Layer| -> Vec<(u32, u32, Vec<u8>)> {
            l.records()
                .map(|(id, e)| (id.raw(), e.iteration, l.read(id).unwrap()))
                .collect()
        };
        assert_eq!(records(&a), records(&b), "{t:?}: records");
        let deletions = |l: &Layer| -> Vec<(u32, u32, u32)> {
            l.tombstones()
                .iter()
                .map(|x| (x.id, x.mask, x.iteration))
                .collect()
        };
        assert_eq!(deletions(&a), deletions(&b), "{t:?}: deletions");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// The land a record was laid over built again under the same numbers, other records in it (a
/// newer converter's land of the same number): a client holding the land as built now is sent the
/// laid record alone, not the records the land changed since it was last laid over.
#[test]
fn a_record_laid_over_a_land_built_again_is_its_next_revision_alone() {
    const TABLE: DataId = DataId(0x0E00_0002);
    let root = scratch("laid-again");
    base_set(&root.join("base"));
    let bases = bases(&root.join("base"));
    let land = root.join("land");
    let served = root.join("served");
    let lay = || {
        revise::lay_over_folder(
            &bases,
            &land,
            &[revise::Laid {
                target: ModernDat::Portal,
                id: TABLE,
                payload: b"the world's table".to_vec(),
            }],
            &served,
        )
        .unwrap()
    };
    build(&land, &bases, &first());
    lay();
    // Built again, as the same land number: the same revision, other records.
    build(&land, &bases, &second());
    lay();
    let client = build(&root.join("client"), &bases, &second());
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(
        records_to_send(&client, &dir, &bases),
        1,
        "the laid record alone"
    );
    patch(&client, &dir, &bases);
    assert_reads_as(&client, &dir, &bases);
    // Laid again over the same land: still the one record, and a client that took it is sent
    // nothing.
    lay();
    let dir = OverlayDir::new(&served).unwrap();
    assert_eq!(records_to_send(&client, &dir, &bases), 0);
    let fresh = build(&root.join("fresh"), &bases, &second());
    assert_eq!(records_to_send(&fresh, &dir, &bases), 1);
    let _ = std::fs::remove_dir_all(&root);
}
