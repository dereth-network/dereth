//! The data files of the small world's months: the village as a pair of today's layout, and
//! captures some of its months are made from.

// Each test binary uses its own part of it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_assets::RenderSurface;
use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::{DatWriter, ModernDat, ITERATION_LIST};
use dereth_datfetch::archive::Format;
use dereth_datfetch::files::{Answer, Net};
use dereth_datfetch::sources::{ArchiveSource, FileSource, Mirror};
use dereth_datfetch::{CaptureSource, Catalogue};
use dereth_primitives::DataId;
use lyceum_desk::Places;
use sha2::{Digest as _, Sha256};

use crate::small::Scratch;
use crate::toy::Toy;

pub type Records = BTreeMap<u32, Vec<u8>>;

/// The iterations every month says its files are of ([`crate::small::FILES`]).
const PORTAL: u32 = 40;
const CELL: u32 = 30;

/// The village's own land in every month.
pub fn village(s: &Scratch) -> Places {
    of(s, &Toy::village())
}

/// The land of `toy` in every month that says nothing else.
pub fn of(s: &Scratch, toy: &Toy) -> Places {
    let today = s.path().join("today");
    std::fs::create_dir_all(&today).expect("a folder");
    let [portal, cell] = toy.records();
    let words = Records::from([(0x2300_0001, b"words".to_vec())]);
    let portal_at = ModernDat::Portal.in_dir(&today);
    write(&portal_at, (0x400, PORTAL_DATFILE), PORTAL, portal);
    write(
        &ModernDat::Cell.in_dir(&today),
        (0x100, CELL_DATFILE),
        CELL,
        cell,
    );
    write(
        &ModernDat::Local.in_dir(&today),
        (0x400, LOCAL_DATFILE),
        1,
        &words,
    );
    Places {
        store: s.path().join("store"),
        pairs: vec![today],
        captures: vec![s.path().join("captures")],
        learned: Some(s.path().join("restore.index")),
        catalogue: Some(Catalogue {
            captures: Vec::new(),
            ..Catalogue::built_in()
        }),
        ..Places::default()
    }
}

/// Has the archive keep a capture with these records, called `id` by the file it is of,
/// `portal-…` or `cell-…`; one that is `here` is on this computer too.
pub fn capture(s: &Scratch, places: &mut Places, id: &str, records: &Records, here: bool) {
    let folder = s.path().join(if here { "captures" } else { "elsewhere" });
    let path = folder.join(id).join("a.dat");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
    let (of, iteration) = if id.starts_with("cell") {
        ((0x100, CELL_DATFILE), CELL)
    } else {
        ((0x400, PORTAL_DATFILE), PORTAL)
    };
    write(&path, of, iteration, records);
    let bytes = std::fs::read(&path).expect("it was written");
    let digest = Sha256::digest(&bytes);
    let catalogue = places.catalogue.as_mut().expect("the archive's list");
    catalogue.captures.push(CaptureSource {
        id: id.to_owned(),
        label: id.to_owned(),
        file: "a.dat".to_owned(),
        iteration,
        whole: true,
        archives: vec![ArchiveSource {
            format: Format::Zip,
            size: 2_500_000,
            mirrors: vec![Mirror {
                link: "https://mega.nz/file/abcdefgh".to_owned(),
                key: Some("A".repeat(43)),
            }],
            files: vec![FileSource {
                name: "a.dat".to_owned(),
                size: bytes.len() as u64,
                sha256: Some(digest.iter().map(|b| format!("{b:02x}")).collect()),
            }],
            folder: None,
            unpacked: None,
            optional: false,
        }],
    });
}

/// Until the harvest the months had the files of `toy`, which are made from captures of them.
pub fn before(s: &Scratch, places: &mut Places, toy: &Toy) {
    let [portal, cell] = toy.records();
    capture(s, places, "portal-old", portal, true);
    capture(s, places, "cell-old", cell, true);
    let steps = |of: &str, base: u32| {
        format!("[{of}]\nbase = {base}\nsteps = [{{ whole = \"{of}-old\", removes = true }}]\n")
    };
    let text = steps("portal", PORTAL) + &steps("cell", CELL);
    s.put("small/restore.toml", &text);
    s.put("small/patches/2001-01-forge/restore.toml", &text);
}

/// The record of a picture `side` high and wide, all of one color, given as red, green and blue.
pub fn picture(id: DataId, side: u32, [r, g, b]: [u8; 3]) -> Vec<u8> {
    let points = side * side;
    let header = RenderSurface {
        id,
        data_category: 6,
        width: side,
        height: side,
        format: 21,
        image_size: points * 4,
        data_offset: 0x18,
        default_palette_id: None,
    };
    header.encode(&[b, g, r, 255].repeat(points as usize))
}

fn write(path: &Path, (block, set): (u32, u32), iteration: u32, records: &Records) {
    let bytes: usize = records.values().map(|r| r.len() / 200 + 2).sum();
    let size = 0x400 + block * u32::try_from(bytes + 64).expect("a small file");
    let mut w = DatWriter::create(path, block, set, 0, size).expect("a data file");
    for (id, record) in records {
        w.save(DataId(*id), record, 1, 1, 1).expect("room for it");
    }
    let had: Vec<u32> = (1..=iteration).collect();
    let list = dereth_dat::iteration::encode(&had);
    w.save(ITERATION_LIST, &list, 1, iteration, 1)
        .expect("room for the list");
}

/// The way to an archive that is closed.
pub struct Closed;

impl Closed {
    pub fn way() -> Option<Arc<dyn Net>> {
        Some(Arc::new(Self))
    }
}

impl Net for Closed {
    fn post(&self, _: &str, _: &str, _: Option<&str>) -> Result<Answer, String> {
        Err("the archive is closed".to_owned())
    }

    fn get(&self, _: &str, _: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        Err("the archive is closed".to_owned())
    }
}
