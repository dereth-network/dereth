//! Behaviour: none (tooling: a month's data files as files on the disk)
use std::path::Path;
use std::sync::Arc;

use dereth_artwork::symbol::Kind;
use dereth_dat::overlay::{is_reserved, OverlayDir};
use dereth_dat::{ClassicDat, ContainerEra, DatFile, ModernDat};
use lyceum_dats::{File, Laid, State};

use crate::brought::{borrows, brings, GRAY_AT, PLAIN, PLAIN_AT};
use crate::toy::{all, Records, World, LAYERS, OWN_PICTURE};

/// Every record of `file` as a program reads it that opens what `laid` names.
fn read(laid: &Laid, file: File) -> Records {
    let (target, older) = match file {
        File::Portal => (ModernDat::Portal, Some(ClassicDat::Portal)),
        File::Cell => (ModernDat::Cell, Some(ClassicDat::Cell)),
        File::Local => (ModernDat::Local, None),
    };
    let path = match (laid.era, older) {
        (ContainerEra::Modern, _) => target.in_dir(&laid.pair),
        (ContainerEra::Classic, Some(older)) => older.in_dir(&laid.pair),
        (ContainerEra::Classic, None) => return Records::new(),
    };
    let mut pair = DatFile::open(&path).unwrap();
    if let Some(overlay) = &laid.overlay {
        let overlay = OverlayDir::new(overlay).unwrap();
        if let Some(layer) = overlay.layer_over(target, &pair, None).unwrap() {
            pair = pair.layered(Arc::new(layer));
        }
    }
    let ids = pair.iter_ids().filter(|id| !is_reserved(*id));
    ids.map(|id| (id.raw(), pair.read(id).unwrap())).collect()
}

fn names(dir: &Path) -> Vec<String> {
    let all = std::fs::read_dir(dir).unwrap();
    let mut all: Vec<String> = all
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort_unstable();
    all
}

#[test]
fn a_months_overlay_over_its_pair_reads_as_the_month() {
    let world = World::new("dats-laid");
    world.put_image();
    let months = world.months(world.places());
    for at in 0..LAYERS.len() {
        // Its files are made for it.
        let laid = months.overlay(at).unwrap();
        let month = months.own(at).unwrap().unwrap();
        for file in File::ALL {
            assert_eq!(read(&laid, file), all(&month, file), "{at} {file:?}");
        }
        let pair = if at < 4 { "classic" } else { "today" };
        assert_eq!((laid.pair, laid.era), (world.at(pair), month.era()));
        // The last is its pair as it is.
        assert_eq!(laid.overlay.is_none(), at == 5, "{at}");
    }
    let fifth = read(&months.overlay(4).unwrap(), File::Portal);
    assert!(fifth.iter().any(|(id, _)| *id == OWN_PICTURE));
}

#[test]
fn what_a_world_brings_of_its_own_isnt_in_a_months_overlay() {
    let world = World::new("dats-laid-brings");
    let months = world.months(world.places());
    let before = months.overlay(3).unwrap();
    months.bring(brings(PLAIN));
    let month = months.own(3).unwrap().unwrap();
    assert!(month.has(File::Portal, PLAIN_AT));
    assert_eq!(months.overlay(3).as_ref(), Ok(&before));
    let has = |laid: &Laid| {
        let all = read(laid, File::Portal);
        all.iter().any(|(id, _)| *id == PLAIN_AT.raw())
    };
    assert!(!has(&before));
    // Nor in that of a month which is first asked for now.
    assert!(!has(&months.overlay(2).unwrap()));
}

#[test]
fn what_a_world_borrows_is_in_the_overlay_of_its_month() {
    let world = World::new("dats-laid-borrows");
    let months = world.months(world.places());
    let plain = months.overlay(2).unwrap();
    let has = |laid: &Laid| {
        read(laid, File::Portal)
            .iter()
            .any(|(id, _)| *id == GRAY_AT.raw())
    };
    assert!(!has(&plain));
    months.bring(borrows("portal-lent"));
    let lent = months.overlay(2).unwrap();
    assert!(has(&lent));
    assert_ne!(lent.overlay, plain.overlay, "the other is every world's");
    // The rest is the month's.
    let mut all = read(&lent, File::Portal);
    all.retain(|(id, _)| *id != GRAY_AT.raw());
    assert_eq!(all, read(&plain, File::Portal));
    assert_eq!(read(&lent, File::Cell), read(&plain, File::Cell));
    // The month before borrows nothing yet.
    assert!(!has(&months.overlay(1).unwrap()));
    assert_eq!(months.overlay(2), Ok(lent.clone()), "it is written once");
    // Once it borrows something else, what it had goes.
    let of = |laid: &Laid| laid.overlay.clone().unwrap();
    let mut own = borrows("portal-lent");
    own.lock
        .insert(Kind::Palette, "looks:gray", GRAY_AT.raw() + 1);
    months.bring(own);
    let other = months.overlay(2).unwrap();
    assert!(!has(&other));
    assert_ne!(of(&other), of(&lent));
    assert!(!of(&lent).exists() && of(&plain).exists());
}

#[test]
fn a_month_that_is_its_pair_has_an_overlay_of_what_is_borrowed() {
    let world = World::new("dats-laid-borrows-last");
    let months = world.months(world.places());
    months.bring(borrows("portal-lent"));
    let laid = months.overlay(5).unwrap();
    let folder = laid.overlay.clone().unwrap();
    assert_eq!(names(&folder), ["overlay_portal.dat"]);
    assert!(read(&laid, File::Portal)
        .iter()
        .any(|(id, _)| *id == GRAY_AT.raw()));
}

#[test]
fn a_months_overlay_is_written_once_and_whole() {
    let world = World::new("dats-laid-once");
    let all = world.at("store/overlays");
    // A program was closed while it wrote one.
    std::fs::create_dir_all(all.join("new")).unwrap();
    std::fs::write(all.join("new/overlay_portal.dat"), "half").unwrap();
    let months = world.months(world.places());
    let first = months.overlay(0).unwrap();
    let folder = first.overlay.clone().unwrap();
    assert_eq!(
        names(&folder),
        ["overlay_cell.dat", "overlay_portal.dat"],
        "there is no language file before Throne of Destiny"
    );
    let of = |f: &Path| f.file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(names(&all), [of(&folder)]);
    // Another start of the program finds it: what was put in its place shows that it isn't written
    // again.
    let mark = folder.join("overlay_cell.dat");
    std::fs::write(&mark, "kept").unwrap();
    drop(months);
    let again = world.months(world.places());
    assert_eq!(again.overlay(0), Ok(first));
    assert_eq!(std::fs::read(&mark).unwrap(), b"kept");
    // Each month has its own, which says so to whoever tells files apart by what is over them.
    let other = again.overlay(1).unwrap().overlay.unwrap();
    assert_ne!(other, folder);
    let key = |f: &Path| OverlayDir::new(f).unwrap().world_key();
    assert_eq!(key(&other), Some(of(&other)));
    assert_eq!(names(&all).len(), 2);
}

#[test]
fn what_a_month_lacks_is_said_and_not_got() {
    let world = World::new("dats-laid-lacks");
    world.lose_captures();
    let host = world.host();
    let mut places = world.places();
    places.net = Some(host.clone());
    let months = world.months(places.clone());
    let bytes = world.packed("portal-old") + world.packed("cell-old");
    assert_eq!(months.overlay(0), Err(State::Needs { bytes }));
    assert_eq!(host.asked(), 0);
    assert!(!world.at("store/overlays").exists());
    // Once it was got it is there.
    months.get(0);
    months.wait();
    assert!(months.overlay(0).unwrap().overlay.is_some());
    places.pairs = vec![world.at("today")];
    let without = world.months(places);
    assert!(matches!(
        without.overlay(0),
        Err(State::NoPair { portal: 12, .. })
    ));
}
