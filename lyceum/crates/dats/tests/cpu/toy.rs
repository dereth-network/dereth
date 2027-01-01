//! A world of six months, over two base pairs of data files, with the captures they are made from.
//!
//! The first four are of the time before Throne of Destiny and the last two of today's; nothing in
//! them is of any use but to tell which version it is.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::testing::{classic_container, ScratchDir};
use dereth_dat::{ClassicDat, DatWriter, ModernDat, ITERATION_LIST};
use dereth_datfetch::archive::Format;
use dereth_datfetch::files::{Answer, Net};
use dereth_datfetch::sources::{ArchiveSource, FileSource, Mirror};
use dereth_datfetch::testing::{host, Hosted};
use dereth_datfetch::{CaptureSource, Catalogue};
use dereth_primitives::DataId;
use lyceum_dats::{File, Month, Months, Places};
use sha2::{Digest as _, Sha256};

pub type Records = Vec<(u32, Vec<u8>)>;

/// The layers, by what each says its files are made from.
pub const LAYERS: [(&str, &str); 6] = [
    ("restore.toml", FIRST),
    ("restore.toml", SECOND),
    ("restore.toml", THIRD),
    ("restore.toml", FOURTH),
    ("restore.toml", FIFTH),
    ("patch.toml", "portal_iteration = 40\ncell_iteration = 30\n"),
];
const FIRST: &str = r#"
[portal]
base = 12
steps = [{ whole = "portal-old", removes = true }]
[cell]
base = 11
steps = [{ whole = "cell-old", removes = true }]
"#;
const SECOND: &str = r#"
[portal]
base = 12
steps = [{ whole = "portal-old", removes = true }, { adds = "portal-new" }]
[cell]
base = 11
steps = [{ whole = "cell-old", removes = true }, { partial = "cell-some" }]
"#;
const THIRD: &str = r#"
[portal]
base = 12
steps = [{ whole = "portal-new" }]
[cell]
base = 11
steps = [
  { whole = "cell-old", removes = true },
  { partial = "cell-some" },
  { partial = "cell-old" },
  { adds = "cell-more" },
]
"#;
const FOURTH: &str = r#"
[portal]
base = 12
steps = [{ records = [0x01000002], from = "portal-new" }]
[cell]
base = 11
steps = [{ partial = "cell-some" }]
"#;
const FIFTH: &str = r#"
[portal]
base = 40
steps = [
  { up_to = 35, held = ["portal-late"] },
  { records = [0xFFFF0001], from = "portal-late" },
  { image = 0x06000009, url = "https://a.example/bars.jpg", sha256 = "8268c4fa5266f530d39583152a3dfbf10120b33383d2eca434f256df9d95347b", or = 0x06000001 },
]
[cell]
base = 30
steps = [{ up_to = 25, held = ["cell-late"] }]
[local]
base = 1
steps = [{ layout = 0x21000001, picture = 0x06000001, becomes = 0x06000009 }]
"#;

/// The image file the fifth month's own picture is made from, by its SHA-256.
pub const IMAGE: &str = "8268c4fa5266f530d39583152a3dfbf10120b33383d2eca434f256df9d95347b";
/// Its bytes: a JPEG of 24 by 16 pixels, in three upright bars of eight.
const BARS: &str =
    "ffd8ffe000104a46494600010100000100010000ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f132015\
    13121213271c1e17202e2931302e292d2c333a4a3e333646372c2d405741464c4e525352323e5a615a50\
    604a51524fffdb0043010e0e0e131113261515264f352d354f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f\
    4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4fffc000110800100018\
    03011100021101031101ffc4001500010100000000000000000000000000000506ffc400141001000000\
    00000000000000000000000000ffc40017010003010000000000000000000000000004060705ffc40014\
    110100000000000000000000000000000000ffda000c03010002110311003f001801b8e804ad20a637c9\
    108ea74025690531beffd9";
/// The picture every month of today's layout has, and the one the fifth has beside it.
pub const PICTURE: u32 = 0x0600_0001;
pub const OWN_PICTURE: u32 = 0x0600_0009;
/// What the interface is laid out by.
pub const LAYOUT: u32 = 0x2100_0001;

/// The captures the first months are made from, those of today's layout, and one that no month is
/// made from.
const CAPTURES: [&str; 8] = [
    "portal-old",
    "portal-new",
    "cell-old",
    "cell-some",
    "cell-more",
    "portal-late",
    "cell-late",
    "portal-lent",
];

/// A palette of two colors that a world may borrow.
pub const GRAY: u32 = 0x0400_0010;
pub fn gray() -> Vec<u8> {
    let words = [GRAY, 2, 0xFF80_8080, 0xFF40_4040];
    words.map(u32::to_le_bytes).concat()
}

/// The home landblock's records.
pub const LAND: u32 = 0x1234_FFFF;
pub const INFO: u32 = 0x1234_FFFE;
pub const ROOM: u32 = 0x1234_0100;

/// The land of block `id`, all as high as `height` says, saying whether anything stands on it.
fn land(id: u32, stands: bool, height: u8) -> Vec<u8> {
    let mut out = vec![0; 252];
    out[..4].copy_from_slice(&id.to_le_bytes());
    out[4..8].copy_from_slice(&u32::from(stands).to_le_bytes());
    out[170..251].fill(height);
    out
}

/// What stands on block `id`: nothing, and `rooms` rooms below it.
fn info(id: u32, rooms: u32) -> Vec<u8> {
    [id, rooms, 0, 0].map(u32::to_le_bytes).concat()
}

fn text(id: u32, says: &str) -> (u32, Vec<u8>) {
    (id, says.as_bytes().to_vec())
}

/// The records of the capture `id`, or of a pair's file: each with the iteration it is of, which
/// only today's layout says.
fn records(id: &str) -> Vec<(u32, u32, Vec<u8>)> {
    let old = |all: Records| all.into_iter().map(|(id, b)| (id, 0, b)).collect();
    match id {
        "classic portal" => old(vec![
            text(0x0100_0001, "a stone"),
            text(0x0100_0002, "a house"),
            text(0x0100_0003, "a well that came later"),
        ]),
        "classic cell" => old(vec![
            (INFO, info(INFO, 3)),
            (LAND, land(LAND, true, 7)),
            text(ROOM, "a cellar"),
            text(ROOM + 1, "its stairs"),
            text(ROOM + 2, "a room that came later"),
            (0x1235_FFFF, land(0x1235_FFFF, false, 1)),
            (0x2222_FFFF, land(0x2222_FFFF, false, 2)),
        ]),
        "portal-old" => old(vec![
            text(0x0100_0001, "a stone"),
            text(0x0100_0002, "a tent"),
        ]),
        "portal-new" => old(vec![
            text(0x0100_0001, "a stone with moss"),
            text(0x0100_0002, "a house"),
            text(0x0100_0009, "a tree that is gone now"),
            (GRAY, gray()),
        ]),
        // It says four rooms: one it has, two that only the pair has, and one that no file has.
        "cell-old" => old(vec![
            (INFO, info(INFO, 4)),
            (LAND, land(LAND, true, 5)),
            text(ROOM, "a cellar"),
            (0x1235_FFFF, land(0x1235_FFFF, false, 1)),
            (0x2222_FFFF, land(0x2222_FFFF, false, 9)),
        ]),
        "cell-some" => old(vec![
            (LAND, land(LAND, true, 6)),
            text(ROOM + 1, "its first stairs"),
        ]),
        // What stands on a block whose land says that nothing does: the land is made to say so.
        "cell-more" => old(vec![
            (0x1235_FFFE, info(0x1235_FFFE, 1)),
            text(0x1235_0100, "a cave"),
            (LAND, land(LAND, true, 200)),
        ]),
        "today's portal" => vec![
            (0x0100_0001, 1, b"a stone of today".to_vec()),
            (0x0100_0002, 38, b"a house of today".to_vec()),
            (0x0200_0001, 39, b"a creature of the end".to_vec()),
            (PICTURE, 1, [PICTURE, 6, 0].map(u32::to_le_bytes).concat()),
        ],
        "today's cell" => vec![
            (INFO, 1, info(INFO, 1)),
            (LAND, 28, land(LAND, true, 40)),
            (ROOM, 1, b"a cellar of today".to_vec()),
            (0x1235_FFFF, 1, land(0x1235_FFFF, true, 1)),
        ],
        "portal-late" => vec![
            (0x0100_0002, 33, b"a house of the year before".to_vec()),
            (0x0100_0002 + 7, 36, b"what came and went after".to_vec()),
        ],
        "portal-lent" => old(vec![(GRAY, gray())]),
        "cell-late" => vec![(LAND, 20, land(LAND, true, 6))],
        "words" => vec![
            (LAYOUT, 1, [LAYOUT, PICTURE].map(u32::to_le_bytes).concat()),
            (0x2300_0001, 1, b"words".to_vec()),
        ],
        _ => panic!("no capture {id}"),
    }
}

/// Writes the data file of `id` at `path`: of iteration `iteration`, in the layout it is of.
fn write(path: &Path, id: &str, iteration: u32) {
    let (block, set) = match id {
        id if id.contains("cell") => (0x100, CELL_DATFILE),
        "words" => (0x400, LOCAL_DATFILE),
        _ => (0x400, PORTAL_DATFILE),
    };
    let records = records(id);
    if records.iter().all(|r| r.1 == 0) {
        let records: Records = records.into_iter().map(|(id, _, b)| (id, b)).collect();
        // The classic layout's files say which they are by their block.
        std::fs::write(path, classic_container(block, iteration, &records)).unwrap();
        return;
    }
    let size = 0x400 + 0x400 * 64;
    let mut w = DatWriter::create(path, u32::try_from(block).unwrap(), set, 0, size).unwrap();
    for (id, iteration, bytes) in records {
        w.save(DataId(id), &bytes, 1, iteration, 1).unwrap();
    }
    let had: Vec<u32> = (1..=iteration).collect();
    let list = dereth_dat::iteration::encode(&had);
    w.save(ITERATION_LIST, &list, 1, iteration, 1).unwrap();
}

/// The little world, in a folder of its own.
pub struct World {
    dir: ScratchDir,
    pub catalogue: Catalogue,
    hosted: Vec<Hosted>,
}

impl World {
    pub fn new(tag: &str) -> Self {
        let dir = ScratchDir::new(tag).unwrap();
        let at = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        for (n, (file, says)) in LAYERS.iter().enumerate() {
            std::fs::write(at(&format!("world/{n}")).join(file), says).unwrap();
        }
        let classic = at("classic");
        write(&ClassicDat::Portal.in_dir(&classic), "classic portal", 12);
        write(&ClassicDat::Cell.in_dir(&classic), "classic cell", 11);
        let today = at("today");
        write(&ModernDat::Portal.in_dir(&today), "today's portal", 40);
        write(&ModernDat::Cell.in_dir(&today), "today's cell", 30);
        write(&ModernDat::Local.in_dir(&today), "words", 1);
        let (mut captures, mut hosted) = (Vec::new(), Vec::new());
        for (seed, id) in (1..).zip(CAPTURES) {
            let name = format!("{}.dat", &id[..id.find('-').unwrap()]);
            let path = at(&format!("captures/{id}")).join(&name);
            write(&path, id, 3);
            let bytes = std::fs::read(&path).unwrap();
            let archive = packed(&name, &bytes);
            let kept = host(
                &format!("file{seed:04}"),
                &format!("{id}.zip"),
                &archive,
                seed,
            );
            captures.push(CaptureSource {
                id: id.to_owned(),
                label: id.to_owned(),
                file: name.clone(),
                iteration: 3,
                whole: true,
                archives: vec![ArchiveSource {
                    format: Format::Zip,
                    size: archive.len() as u64,
                    mirrors: vec![Mirror {
                        link: kept.link(),
                        key: None,
                    }],
                    files: vec![FileSource {
                        name,
                        size: bytes.len() as u64,
                        sha256: Some(hex(&Sha256::digest(&bytes))),
                    }],
                    folder: None,
                    unpacked: None,
                    optional: false,
                }],
            });
            hosted.push(kept);
        }
        Self {
            dir,
            catalogue: Catalogue {
                captures,
                ..Catalogue::built_in()
            },
            hosted,
        }
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The file of the capture `id`.
    pub fn capture(&self, id: &str) -> PathBuf {
        let source = self.catalogue.capture(id).unwrap();
        self.at("captures").join(id).join(&source.file)
    }

    /// The image file the fifth month's picture is made from comes to this computer.
    pub fn put_image(&self) {
        let digits = BARS.as_bytes().chunks(2);
        let byte = |d: &[u8]| u8::from_str_radix(std::str::from_utf8(d).unwrap(), 16).unwrap();
        let folder = self.at("captures").join(IMAGE);
        std::fs::create_dir_all(&folder).unwrap();
        let bytes: Vec<u8> = digits.map(byte).collect();
        std::fs::write(folder.join("image.jpg"), bytes).unwrap();
    }

    /// How large the archive of the capture `id` is.
    pub fn packed(&self, id: &str) -> u64 {
        self.catalogue.capture(id).unwrap().download_bytes()
    }

    /// The world's files where they are, without a way to get anything.
    pub fn places(&self) -> Places {
        Places {
            store: self.at("store"),
            pairs: vec![self.at("classic"), self.at("today")],
            captures: vec![self.at("captures")],
            learned: Some(self.at("learned")),
            catalogue: Some(self.catalogue.clone()),
            ..Places::default()
        }
    }

    pub fn months(&self, places: Places) -> Months {
        self.months_told(places, || {})
    }

    pub fn months_told(&self, places: Places, wake: impl Fn() + Send + Sync + 'static) -> Months {
        let layers = (0..LAYERS.len()).map(|n| self.at(&format!("world/{n}")));
        Months::new(&layers.collect::<Vec<_>>(), places, wake)
    }

    /// The archive's host, that answers as it should.
    pub fn host(&self) -> Arc<Host> {
        let of = |h: &Hosted| {
            let url = format!("https://host/{}", h.handle);
            (h.handle.clone(), h.cipher.clone(), h.api_reply(&url))
        };
        Arc::new(Host {
            hosted: self.hosted.iter().map(of).collect(),
            asked: AtomicUsize::new(0),
            gone: AtomicBool::new(false),
        })
    }

    /// All the captures are away: what they say has to be known by now, or be got.
    pub fn lose_captures(&self) {
        std::fs::remove_dir_all(self.at("captures")).unwrap();
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A zip that holds the file `name`.
fn packed(name: &str, bytes: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default();
    zip.start_file(name, how).unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap().into_inner()
}

/// The archive's host, played.
pub struct Host {
    /// The files it keeps: their handles, their bytes, and what it says of each.
    hosted: Vec<(String, Vec<u8>, String)>,
    asked: AtomicUsize,
    /// Whether it says that it has no such file, whichever is asked for.
    gone: AtomicBool,
}

impl Host {
    /// How often it was asked for anything.
    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::Acquire)
    }

    /// Has it say that it has no file at all, or answer as it should again.
    pub fn lose(&self, all: bool) {
        self.gone.store(all, Ordering::Release);
    }
}

impl Net for Host {
    fn post(&self, _: &str, body: &str, _: Option<&str>) -> Result<Answer, String> {
        self.asked.fetch_add(1, Ordering::AcqRel);
        if self.gone.load(Ordering::Acquire) {
            return Ok(Answer::Body("[-9]".to_owned()));
        }
        let known = self.hosted.iter().find(|h| body.contains(&h.0));
        Ok(Answer::Body(known.ok_or("no such file")?.2.clone()))
    }

    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        self.asked.fetch_add(1, Ordering::AcqRel);
        let path = url.strip_prefix("https://host/").ok_or("another host")?;
        let (handle, range) = path.split_once('/').ok_or("no range")?;
        let (from, to) = range.split_once('-').ok_or("no range")?;
        let known = self.hosted.iter().find(|h| h.0 == handle);
        let from: usize = from.parse().map_err(|_| "no number")?;
        let to: usize = to.parse().map_err(|_| "no number")?;
        for part in known.ok_or("no such file")?.1[from..=to].chunks(64) {
            if !piece(&mut part.to_vec()) {
                break;
            }
        }
        Ok(200)
    }
}

/// Everything `month` has of `file`.
pub fn all(month: &Month, file: File) -> Records {
    let read = |id: DataId| (id.raw(), month.read(file, id).expect("it says it has it"));
    month.all(file).map(read).collect()
}
