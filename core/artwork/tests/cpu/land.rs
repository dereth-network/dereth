//! The land a world's updates change: a world of three updates that begins at a month of another,
//! with its packs on the disk, over two landblocks made up by the test.

use std::collections::BTreeMap;
use std::path::PathBuf;

use dereth_artwork::land::{Laid, OwnLand};
use dereth_artwork::own::{Months, Own};
use dereth_artwork::symbol::Kind;
use dereth_assets::world::{CellLandblock, LandblockInfo, ObjectEntry};
use dereth_assets::Decode;
use dereth_dat::testing::ScratchDir;
use dereth_dat::ModernDat;
use dereth_land_edits::land::Below;
use dereth_pack::error::Error;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use dereth_primitives::{DataId, EraId, Frame, Quat, Vec3};

/// A landblock with two statics, and its neighbor to the north, which has none.
const HOME: u32 = 0x0101_0000;
const NORTH: u32 = 0x0102_0000;
const STONE: DataId = DataId(0x0200_0001);
const TREE: DataId = DataId(0x0200_0002);

/// The month's files.
struct Files {
    era: EraId,
    cell: BTreeMap<u32, Vec<u8>>,
}

impl Files {
    fn new(era: EraId) -> Self {
        let land = |lb: u32, stands: bool| {
            let t = CellLandblock {
                id: DataId(lb | 0xFFFF),
                lbi_exists: u32::from(stands),
                terrain: [1 << 2; 81],
                height: [10; 81],
                dense: None,
            };
            (lb | 0xFFFF, t.encode_for(era).unwrap())
        };
        let object = |id, x| ObjectEntry {
            id,
            frame: Frame::new(Vec3::new(x, 5.0, 0.0), Quat::new(1.0, 0.0, 0.0, 0.0)),
        };
        let info = LandblockInfo {
            id: DataId(HOME | 0xFFFE),
            num_cells: 0,
            objects: vec![object(STONE, 10.0), object(TREE, 20.0)],
            buildings: Vec::new(),
            pack_mask: 0,
            restrictions: None,
        };
        let info = (HOME | 0xFFFE, info.encode_for(era).unwrap());
        let cell = [land(HOME, true), land(NORTH, false), info];
        Self {
            era,
            cell: cell.into(),
        }
    }
}

impl Below for Files {
    fn era(&self) -> EraId {
        self.era
    }

    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        Some((self.cell.get(&id)?.clone(), 1))
    }

    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        [STONE, TREE]
            .contains(&DataId(id))
            .then(|| (id.to_le_bytes().to_vec(), 1))
    }
}

/// A world on the disk, `own`, that begins at the last month of another, `other`.
struct World(ScratchDir);

impl World {
    fn new(tag: &str) -> Self {
        let w = Self(ScratchDir::new(tag).unwrap());
        let other = ["2003-06-heart"];
        let text = "key = \"other\"\ntitle = \"Other\"\npacks = []\n";
        w.world("other", text, &other, "");
        w.put("other/patches/2003-06-heart/packs/land/pack.toml", "");
        let text = "format_version = 1\nkey = \"own\"\ntitle = \"Own\"\n[ids]\nclasses = [3000000, 3999999]\n[from]\nworld = \"../other/world.toml\"\nkey = \"other\"\nmonth = \"2003-06-heart\"\n";
        let own = ["2003-07-june", "2003-08-july", "2003-09-august"];
        w.world("own", text, &own, "2003-06-heart");
        w
    }

    /// A world in the folder `name`, whose updates `ids`, after `after`, each have a pack `land`.
    fn world(&self, name: &str, text: &str, ids: &[&str], after: &str) {
        let (head, rest) = text.split_once("\n[").unwrap_or((text, ""));
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!("[{rest}")
        };
        let text = format!("{head}\ngame = \"ac1\"\nlineage = {ids:?}\n{rest}");
        self.put(&format!("{name}/world.toml"), &text);
        let mut after = after.to_owned();
        for id in ids {
            let date = &id[..7];
            let patch = format!(
                "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{date}-01\"\nafter = \"{after}\"\nstatus = \"written\"\npacks = [\"land\"]\n"
            );
            self.put(&format!("{name}/patches/{id}/patch.toml"), &patch);
            let pack = "name = \"land\"\nversion = \"1\"\n";
            self.put(&format!("{name}/patches/{id}/packs/land/pack.toml"), pack);
            (*id).clone_into(&mut after);
        }
    }

    fn at(&self, within: &str) -> PathBuf {
        self.0.path().join(within)
    }

    fn put(&self, within: &str, text: &str) {
        let path = self.at(within);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Have `update` say `rows` of the landblock [`HOME`].
    fn edit(&self, update: &str, rows: &str) {
        let pack = format!("own/patches/{update}/packs/land");
        self.put(&format!("{pack}/edits/landblocks/0101.toml"), rows);
    }

    fn read(&self, name: &str) -> (Own, Vec<Error>) {
        let world = self.at(name).join("world.toml");
        let lineage = Lineage::read_world_file::<Months>(&DiskStore, &world).unwrap();
        Own::of_world(&lineage, &world)
    }

    fn own(&self) -> Own {
        let (own, wrong) = self.read("own");
        assert!(wrong.is_empty(), "{wrong:?}");
        own
    }
}

const JUNE: &str = "2003-07-june";
const JULY: &str = "2003-08-july";
const AUGUST: &str = "2003-09-august";

fn lands(own: &Own, update: &str, files: &Files) -> Vec<Laid> {
    let (laid, wrong) = own.what_lands(update, files);
    assert!(wrong.is_empty(), "{wrong:?}");
    laid
}

fn read<T: Decode>(laid: &[Laid], files: &Files, id: u32) -> Option<T> {
    let l = laid.iter().find(|l| l.id == DataId(id))?;
    assert_eq!(l.file, ModernDat::Cell);
    Some(T::decode_payload_for(files.era, l.id, &l.bytes).unwrap())
}

/// The height of the vertex at `x` and `y` of the block `lb`, where it is among `laid`.
fn height(laid: &[Laid], files: &Files, lb: u32, x: usize, y: usize) -> Option<u8> {
    let t: CellLandblock = read(laid, files, lb | 0xFFFF)?;
    Some(t.height[x * 9 + y])
}

/// What stands on [`HOME`]: each thing with where it is from west to east.
fn stands(laid: &[Laid], files: &Files) -> Vec<(DataId, f32)> {
    let info: LandblockInfo = read(laid, files, HOME | 0xFFFE).unwrap();
    let all = info.objects.iter();
    all.map(|o| (o.id, o.frame.origin.x)).collect()
}

const HILL: &str = "[[vertex]]\nat = [2, 8]\nheight = 50\n";

#[test]
fn what_an_update_changes_of_the_land_holds_for_its_month_and_every_later_one() {
    let w = World::new("artwork-land-months");
    w.edit(JULY, HILL);
    let own = w.own();
    for era in [EraId::Infiltration, EraId::Eor] {
        let files = Files::new(era);
        assert!(!own.has_land("2003-06-heart") && !own.has_land(JUNE));
        assert!(own.is_empty(JUNE) && lands(&own, JUNE, &files).is_empty());
        // The last brings nothing itself.
        for update in [JULY, AUGUST] {
            assert!(own.has_land(update) && !own.is_empty(update));
            let laid = lands(&own, update, &files);
            assert_eq!(height(&laid, &files, HOME, 2, 8), Some(50));
            // The landblock to the north has that vertex too.
            assert_eq!(height(&laid, &files, NORTH, 2, 0), Some(50));
            assert_eq!(height(&laid, &files, HOME, 3, 8), Some(10));
            assert_eq!(laid.len(), 2, "what stands there is as it was");
        }
    }
    let of = |update| own.lands(update).map(|(lb, _)| lb).collect::<Vec<_>>();
    assert_eq!(
        (of(JUNE), of(JULY), of(AUGUST)),
        (vec![], vec![0x0101], vec![])
    );
    assert_eq!(own.last(), Some(JULY));
}

#[test]
fn of_two_updates_that_change_a_landblock_the_later_one_stands_and_the_rest_of_both_is_kept() {
    let w = World::new("artwork-land-twice");
    w.edit(
        JUNE,
        "[[vertex]]\nat = [2, 2]\nto = [3, 2]\nheight = 50\n\n[[move-static]]\nindex = 0\nat = [30.0, 5.0, 0.0]\n\n[[static]]\nname = \"more\"\nmodel = 0x02000002\nat = [60.0, 5.0, 0.0]\n",
    );
    w.edit(
        JULY,
        "[[vertex]]\nat = [3, 2]\nheight = 90\n\n[[move-static]]\nindex = 0\nat = [40.0, 5.0, 0.0]\n\n[[remove-static]]\nindex = 1\n",
    );
    let (own, files) = (w.own(), Files::new(EraId::Infiltration));
    let of = |update: &str| {
        let laid = lands(&own, update, &files);
        let heights = [2, 3].map(|x| height(&laid, &files, HOME, x, 2).unwrap());
        (heights, stands(&laid, &files))
    };
    let all = vec![(STONE, 30.0), (TREE, 20.0), (TREE, 60.0)];
    assert_eq!(of(JUNE), ([50, 50], all));
    // A row names a static by its place in the month's own files, whatever June did.
    assert_eq!(of(JULY), ([50, 90], vec![(STONE, 40.0), (TREE, 60.0)]));
}

#[test]
fn a_model_of_the_worlds_own_stands_by_its_number_where_the_month_has_it() {
    let w = World::new("artwork-land-model");
    w.edit(
        JUNE,
        "[[static]]\nname = \"post\"\nmodel = \"post\"\nat = [70.0, 5.0, 0.0]\n",
    );
    let files = Files::new(EraId::Infiltration);
    let mut own = w.own();
    let why = |own: &Own| {
        let (laid, wrong) = own.what_lands(JUNE, &files);
        assert!(laid.iter().all(|l| l.id.raw() != HOME | 0xFFFF));
        wrong[0].to_string()
    };
    for id in [None, Some(0x0200_0777)] {
        if let Some(id) = id {
            own.lock.insert(Kind::Setup, "land:post", id);
        }
        let said = why(&own);
        assert!(said.contains("no model called land:post"), "{said}");
        assert!(said.contains("0101.toml:1:"), "{said}");
    }
    let mut own = w.own();
    own.lock.insert(Kind::Setup, "land:post", TREE.raw());
    let laid = lands(&own, JUNE, &files);
    assert_eq!(stands(&laid, &files).last(), Some(&(TREE, 70.0)));
}

#[test]
fn a_row_nothing_can_be_made_of_is_said_with_its_place_and_the_rest_is_made() {
    let w = World::new("artwork-land-wrong");
    let rows = format!(
        "{HILL}\n[[static]]\nname = \"gone\"\nmodel = 0x02000009\nat = [1.0, 1.0, 1.0]\n\n[[move-static]]\nindex = 7\nat = [1.0, 1.0, 1.0]\n"
    );
    w.edit(JUNE, &rows);
    let (own, files) = (w.own(), Files::new(EraId::Infiltration));
    let (laid, wrong) = own.what_lands(JULY, &files);
    let said: Vec<String> = wrong.iter().map(ToString::to_string).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("0101.toml:5:") && said[0].contains("no model 0x02000009"));
    assert!(said[1].contains("0101.toml:10:"), "{}", said[1]);
    assert_eq!(height(&laid, &files, HOME, 2, 8), Some(50));
}

#[test]
fn a_room_to_take_away_that_the_month_has_not_is_said_with_its_place_and_the_rest_is_made() {
    let w = World::new("artwork-land-no-room");
    w.edit(JUNE, &format!("{HILL}\n[[remove-cell]]\ncell = 0x0150\n"));
    let north = format!("own/patches/{JUNE}/packs/land/edits/landblocks/0102.toml");
    w.put(&north, "[[vertex]]\nat = [4, 4]\nheight = 70\n");
    let (own, files) = (w.own(), Files::new(EraId::Infiltration));
    let (laid, wrong) = own.what_lands(JULY, &files);
    let said: Vec<String> = wrong.iter().map(ToString::to_string).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("0101.toml:"), "{}", said[0]);
    assert!(said[0].contains("no cell 0150"), "{}", said[0]);
    assert_eq!(height(&laid, &files, HOME, 2, 8), Some(50));
    assert_eq!(height(&laid, &files, NORTH, 4, 4), Some(70));
}

#[test]
fn a_building_whose_model_the_month_has_not_is_said() {
    let w = World::new("artwork-land-building");
    w.edit(
        JUNE,
        "[[add-building]]\nname = \"tower\"\nmodel = 0x01000009\ntemplate = \"0101/0\"\nat = [1.0, 1.0, 1.0]\n",
    );
    let (_, wrong) = w.own().what_lands(JUNE, &Files::new(EraId::Infiltration));
    let said = wrong[0].to_string();
    assert!(
        said.contains("no model 0x01000009") && said.contains("0101.toml:1:"),
        "{said}"
    );
}

#[test]
fn a_file_that_does_not_read_is_said_and_the_others_are_taken() {
    let w = World::new("artwork-land-broken");
    w.edit(JUNE, HILL);
    w.edit(JULY, "[[hill]]\n");
    let (own, wrong) = w.read("own");
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(wrong[0].to_string().contains("0101.toml:1:"));
    assert!(own.has_land(JUNE));
}

#[test]
fn the_months_a_world_begins_in_keep_their_land() {
    let w = World::new("artwork-land-official");
    let pack = "other/patches/2003-06-heart/packs/land/edits/landblocks/0101.toml";
    w.put(pack, HILL);
    // The other world can't be given land, and the world that begins in it doesn't get any of it.
    let (own, wrong) = w.read("other");
    assert!(!own.has_land("2003-06-heart"));
    assert_eq!(wrong.len(), 1);
    let said = wrong[0].to_string();
    assert!(
        said.contains("stays as it is") && said.contains("0101.toml"),
        "{said}"
    );
    let own = w.own();
    assert!(!own.has_land(AUGUST));
    // Nor by what isn't saved.
    let unsaved = w.at("unsaved");
    w.put(
        "unsaved/2003-06-heart/land/edits/landblocks/0101.toml",
        HILL,
    );
    let said = own.clone().put_folder(&unsaved).unwrap_err().to_string();
    assert!(said.contains("stays as it is"), "{said}");
}

#[test]
fn an_update_can_not_bring_sql() {
    let w = World::new("artwork-land-sql");
    w.put(
        &format!("own/patches/{JUNE}/packs/land/server/sql/weenies/one.sql"),
        "-- rows\n",
    );
    let (_, wrong) = w.read("own");
    let said = wrong[0].to_string();
    assert!(said.contains("one.sql") && said.contains("SQL"), "{said}");
}

#[test]
fn a_world_on_a_land_of_its_own_has_its_edits_in_that_land() {
    let w = World::new("artwork-land-built");
    let text = "key = \"built\"\ntitle = \"Built\"\npacks = []\n[land]\nland_format = 1\n";
    w.world("built", text, &[JUNE], "");
    w.put(
        &format!("built/patches/{JUNE}/packs/land/edits/landblocks/0101.toml"),
        HILL,
    );
    let (own, wrong) = w.read("built");
    assert!(wrong.is_empty() && !own.has_land(JUNE), "{wrong:?}");
}

#[test]
fn what_is_not_saved_stands_in_place_of_the_packs_land_only_where_it_has_some() {
    let w = World::new("artwork-land-unsaved");
    w.edit(JUNE, HILL);
    let files = Files::new(EraId::Infiltration);
    let of = |folder: &str| {
        let mut own = w.own();
        own.put_folder(&w.at(folder)).unwrap();
        let laid = lands(&own, JUNE, &files);
        height(&laid, &files, HOME, 2, 8)
    };
    // A pack whose artwork isn't saved yet.
    w.put(&format!("looks/{JUNE}/land/records/looks.toml"), "");
    assert_eq!(of("looks"), Some(50));
    let edits = format!("{JUNE}/land/edits/landblocks/0101.toml");
    w.put(&format!("higher/{edits}"), &HILL.replace("50", "70"));
    assert_eq!(of("higher"), Some(70));
    std::fs::create_dir_all(w.at(&format!("none/{JUNE}/land/edits"))).unwrap();
    assert_eq!(of("none"), None, "it has no edits any more");
}

#[test]
fn another_land_is_another_digest_from_its_month_on() {
    let w = World::new("artwork-land-digest");
    w.edit(JULY, HILL);
    let first = w.own();
    assert_eq!(first.digest(JUNE), None);
    let of = |own: &Own| own.digest(AUGUST).unwrap();
    assert_eq!(of(&first), of(&w.own()));
    w.edit(JULY, &HILL.replace("50", "51"));
    let mut second = w.own();
    assert_ne!(of(&first), of(&second));
    assert_ne!(second.digest(JULY), first.digest(JULY));
    // The land of the saved world, over one that has other things not saved.
    w.edit(JULY, HILL);
    let world = w.at("own/world.toml");
    let lineage = Lineage::read_world_file::<Months>(&DiskStore, &world).unwrap();
    second.set_land(OwnLand::of_world(&lineage, &world).0);
    assert_eq!(of(&first), of(&second));
}

#[test]
fn a_room_of_its_own_needs_a_number_before_it_is_made() {
    let w = World::new("artwork-land-room");
    w.edit(
        JUNE,
        "[[cell]]\nname = \"nook\"\nenvironment = 0x0D000001\nsurfaces = []\nat = [1.0, 1.0, 1.0]\nportals = []\n",
    );
    let mut own = w.own();
    assert!(own.land_needs_ids(JUNE) && own.check(JUNE).is_err());
    let said = own.check(JULY).unwrap_err().to_string();
    assert!(
        said.contains("land:nook@0101") && said.contains("0101.toml:1:"),
        "{said}"
    );
    own.lock.insert(Kind::Cell, "land:nook@0101", HOME | 0x0100);
    assert!(!own.land_needs_ids(JUNE) && own.check(JULY).is_ok());
}
