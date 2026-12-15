//! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)
//! A month put together from small files the tests write: whole and partial captures over a base
//! in the layout before Throne of Destiny, a later capture's added records, and later files dated
//! by their entries' iterations; then written as an overlay and read back through it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::container::CELL_DATFILE;
use dereth_dat::overlay::Layer;
use dereth_dat::testing::{classic_container, ScratchDir};
use dereth_dat::write::DatWriter;
use dereth_dat::{DatError, DatFile};
use dereth_primitives::DataId;

use super::{Composer, Step};

/// A cell file in the layout before Throne of Destiny holding `records`, at `name` in `dir`.
fn classic(dir: &Path, name: &str, records: &[(u32, &[u8])]) -> DatFile {
    let records: Vec<(u32, Vec<u8>)> = records.iter().map(|(id, b)| (*id, b.to_vec())).collect();
    let path = dir.join(name);
    std::fs::write(&path, classic_container(0x100, 1, &records)).expect("written");
    DatFile::open(&path).expect("it opens")
}

/// A later cell file holding `records`, each `(id, bytes, entry iteration)`, at `name` in `dir`.
fn later(dir: &Path, name: &str, records: &[(u32, &[u8], u32)]) -> DatFile {
    let path = dir.join(name);
    let mut w = DatWriter::create(&path, 0x100, CELL_DATFILE, 0, 0x400 + 0x100 * 64).expect("made");
    for (id, bytes, iteration) in records {
        w.save(DataId(*id), bytes, 1, *iteration, 1).expect("saved");
    }
    drop(w);
    DatFile::open(&path).expect("it opens")
}

/// The month written as an overlay over `base`, laid over it.
fn laid(month: &Composer<'_>, base: &DatFile, dir: &Path) -> DatFile {
    let path = dir.join("overlay_cell.dat");
    month
        .write(&path, "cell.dat", "a month")
        .expect("the overlay is written");
    let layer = Layer::over(
        base,
        DatFile::open(&path).expect("it opens"),
        Some("a month"),
    )
    .expect("it lies over its base");
    base.layered(Arc::new(layer))
}

fn read(file: &DatFile, id: u32) -> Option<Vec<u8>> {
    match file.read(DataId(id)) {
        Ok(b) => Some(b),
        Err(DatError::NotFound(_)) => None,
        Err(e) => panic!("{id:08X}: {e}"),
    }
}

/// A land record (`LLLLFFFF`): its id, its flag for an info, and the rest of its 252 bytes.
fn land(id: u32, info: bool) -> Vec<u8> {
    let mut b = vec![0u8; 252];
    b[0..4].copy_from_slice(&id.to_le_bytes());
    b[4..8].copy_from_slice(&u32::from(info).to_le_bytes());
    b
}

/// A landblock info (`LLLLFFFE`) with `objects` statics at the origin and no buildings.
fn info(id: u32, objects: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&id.to_le_bytes());
    b.extend_from_slice(&2u32.to_le_bytes());
    b.extend_from_slice(&objects.to_le_bytes());
    for k in 0..objects {
        b.extend_from_slice(&(0x0100_0000 + k).to_le_bytes());
        b.extend_from_slice(&[0u8; 12]);
        b.extend_from_slice(&1f32.to_le_bytes());
        b.extend_from_slice(&[0u8; 12]);
    }
    b.extend_from_slice(&0u32.to_le_bytes());
    b
}

#[test]
fn a_whole_capture_then_partials_make_the_month_and_a_stale_copy_is_skipped() {
    let scratch = ScratchDir::new("restore-whole").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base"), (3, b"c-base")]);
    let whole = classic(d, "whole", &[(1, b"a-one"), (2, b"b-base")]);
    let newer = classic(d, "newer", &[(1, b"a-two")]);
    // A partial holding the version the month already moved past: a stale copy.
    let stale = classic(d, "stale", &[(1, b"a-one"), (4, b"d-new")]);
    let mut month = Composer::new(&base, true);
    assert_eq!(
        month.whole(&whole, true).expect("whole"),
        Step {
            taken: 2,
            removed: 1,
            ..Step::default()
        }
    );
    assert_eq!(month.partial(&newer).expect("partial").taken, 1);
    assert_eq!(
        month.partial(&stale).expect("partial"),
        Step {
            taken: 1,
            stale: 1,
            ..Step::default()
        }
    );
    let diff = month.diff().expect("the diff");
    assert_eq!(
        (diff.added, diff.changed, diff.removed),
        (vec![4], vec![1], vec![3])
    );
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-two"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-base"[..]));
    assert_eq!(read(&files, 3), None, "gone that month");
    assert_eq!(read(&files, 4).as_deref(), Some(&b"d-new"[..]));
}

#[test]
fn a_whole_capture_that_keeps_what_it_lacks_leaves_it_as_it_was() {
    let scratch = ScratchDir::new("restore-keeps").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base")]);
    let whole = classic(d, "whole", &[(1, b"a-one")]);
    let mut month = Composer::new(&base, false);
    assert_eq!(month.whole(&whole, false).expect("whole").removed, 0);
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-one"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-base"[..]));
}

#[test]
fn a_later_captures_added_records_come_but_an_info_with_statics_waits() {
    let scratch = ScratchDir::new("restore-adds").expect("scratch");
    let d = scratch.path();
    let (a, b) = (0x0101_0000, 0x0202_0000);
    // The base is later still: it holds both blocks' infos and the dungeon's room.
    let base = classic(
        d,
        "base",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, true)),
            (a | 0xFFFE, &info(a | 0xFFFE, 0)),
            (a | 0x0100, b"room-base"),
            (b | 0xFFFF, &land(b | 0xFFFF, true)),
            (b | 0xFFFE, &info(b | 0xFFFE, 2)),
        ],
    );
    // The month's own capture: two blocks of bare land.
    let earlier = classic(
        d,
        "earlier",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, false)),
            (b | 0xFFFF, &land(b | 0xFFFF, false)),
        ],
    );
    // The next capture: a dungeon under block a, and statics on block b.
    let next = classic(
        d,
        "next",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, true)),
            (a | 0xFFFE, &info(a | 0xFFFE, 0)),
            (a | 0x0100, b"room-next"),
            (b | 0xFFFF, &land(b | 0xFFFF, true)),
            (b | 0xFFFE, &info(b | 0xFFFE, 2)),
        ],
    );
    let mut month = Composer::new(&base, true);
    month.whole(&earlier, true).expect("whole");
    assert_eq!(
        month.adds(&next).expect("adds"),
        Step {
            taken: 2,
            withheld: 1,
            flagged: 1,
            ..Step::default()
        }
    );
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, a | 0x0100).as_deref(), Some(&b"room-next"[..]));
    assert_eq!(read(&files, a | 0xFFFE), Some(info(a | 0xFFFE, 0)));
    // Block a's land now says it has an info, so its dungeon is read; block b's statics wait, and
    // its land says it has none.
    assert_eq!(read(&files, a | 0xFFFF), Some(land(a | 0xFFFF, true)));
    assert_eq!(read(&files, b | 0xFFFE), None);
    assert_eq!(read(&files, b | 0xFFFF), Some(land(b | 0xFFFF, false)));
}

#[test]
fn up_to_an_iteration_takes_each_records_newest_version_no_later_and_drops_later_ones() {
    let scratch = ScratchDir::new("restore-upto").expect("scratch");
    let d = scratch.path();
    let base = later(
        d,
        "base",
        &[(1, b"a-ten", 10), (2, b"b-two", 2), (3, b"c-nine", 9)],
    );
    let x = later(d, "x", &[(1, b"a-five", 5), (4, b"d-three", 3)]);
    // Another copy of iteration 5, later in the list: it wins the tie.
    let y = later(d, "y", &[(1, b"a-five-y", 5), (4, b"d-seven", 7)]);
    let mut month = Composer::new(&base, true);
    let step = month.up_to(&[&x, &y], 6).expect("up to");
    assert_eq!((step.taken, step.removed), (2, 1));
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-five-y"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-two"[..]));
    assert_eq!(read(&files, 3), None, "no version that early");
    assert_eq!(read(&files, 4).as_deref(), Some(&b"d-three"[..]));
}

/// A records step takes the named records as its capture holds them, whatever their version, and
/// leaves the rest; a record the capture lacks is an error.
#[test]
fn named_records_come_as_their_capture_holds_them_whatever_their_version() {
    let scratch = ScratchDir::new("restore-records").expect("scratch");
    let d = scratch.path();
    let base = later(d, "base", &[(1, b"a-ten", 10), (2, b"b-ten", 10)]);
    // An older capture, a season the month's own files don't hold.
    let winter = later(d, "winter", &[(1, b"a-winter", 4), (2, b"b-winter", 4)]);
    let mut month = Composer::new(&base, true);
    let step = month.records(&winter, &[1]).expect("records");
    assert_eq!(step.taken, 1);
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-winter"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-ten"[..]));
    let mut month = Composer::new(&base, true);
    assert!(matches!(
        month.records(&winter, &[3]),
        Err(super::RestoreError::Lacks { .. })
    ));
}

#[test]
fn the_same_base_and_steps_write_the_same_bytes() {
    let scratch = ScratchDir::new("restore-same").expect("scratch");
    let d = scratch.path();
    let base = classic(
        d,
        "base",
        &[(1, b"a-base"), (2, b"b-base"), (0x0101_0005, b"e")],
    );
    let whole = classic(d, "whole", &[(1, b"a-one"), (3, b"c-new")]);
    let write = |at: PathBuf| {
        let mut month = Composer::new(&base, true);
        month.whole(&whole, true).expect("whole");
        month.write(&at, "cell.dat", "a month").expect("written");
        std::fs::read(at).expect("read back")
    };
    let first = write(d.join("one.dat"));
    let second = write(d.join("two.dat"));
    assert_eq!(first, second);
}

#[test]
fn a_recipe_read_from_its_json_builds_the_month_from_the_files_it_names() {
    use super::recipe::{build, BuildError, Recipe, Step};
    let scratch = ScratchDir::new("restore-recipe").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base")]);
    let _month = classic(d, "month", &[(1, b"a-one")]);
    let json = serde_json::json!({
        "cell": { "base": 1593, "steps": [{ "whole": "cell-1999-10-09", "removes": true }] }
    });
    let recipe = Recipe::from_json(&json).expect("a recipe");
    assert_eq!(
        recipe.files["cell"].steps,
        [Step::Whole {
            capture: "cell-1999-10-09".into(),
            removes: true
        }]
    );
    assert_eq!(
        recipe.captures().into_iter().collect::<Vec<_>>(),
        ["cell-1999-10-09"]
    );
    let base_of = |name: &str, it: u32| (name == "cell" && it == 1593).then(|| d.join("base"));
    let capture = |id: &str| (id == "cell-1999-10-09").then(|| d.join("month"));
    let out = d.join("restore");
    build(&recipe, &base_of, &capture, &out, "a month").expect("built");
    let layer = Layer::over(
        &base,
        DatFile::open(&out.join("overlay_cell.dat")).expect("it opens"),
        Some("a month"),
    )
    .expect("over its base");
    let files = base.layered(Arc::new(layer));
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-one"[..]));
    assert_eq!(read(&files, 2), None);
    // A capture not to hand is said as missing; a recipe of another shape is refused.
    let nothing = |_: &str| None;
    assert!(matches!(
        build(&recipe, &base_of, &nothing, &d.join("other"), "a month"),
        Err(BuildError::Missing(_))
    ));
    assert!(
        Recipe::from_json(&serde_json::json!({ "highres": { "base": 1, "steps": [] } })).is_err()
    );
    // A records step reads back with its ids and its capture, and names that capture.
    let records = Recipe::from_json(&serde_json::json!({
        "portal": { "base": 2112, "steps": [{ "records": [318_767_104], "from": "portal-2002-01-03" }] }
    }))
    .expect("a recipe");
    assert_eq!(
        records.files["portal"].steps,
        [Step::Records {
            ids: vec![0x1300_0000],
            from: "portal-2002-01-03".into()
        }]
    );
    assert_eq!(
        records.captures().into_iter().collect::<Vec<_>>(),
        ["portal-2002-01-03"]
    );
    assert!(Recipe::from_json(&serde_json::json!({
        "portal": { "base": 1, "steps": [{ "records": [], "from": "x" }] }
    }))
    .is_err());
}
