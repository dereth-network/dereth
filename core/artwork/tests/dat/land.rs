//! A building, a room and a dungeon that an update of a world puts in a month, over the files of
//! February 2005 and of the end of retail.

use dereth_artwork::own::{Months, Own};
use dereth_artwork::symbol::Kind;
use dereth_assets::world::{EnvCell, LandblockInfo};
use dereth_assets::Decode;
use dereth_dat::testing::ScratchDir;
use dereth_dat::{DatFile, ModernDat, RetailDatStore};
use dereth_land_edits::land::Below;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use dereth_primitives::{DataId, EraId};

struct Files<'a> {
    portal: &'a DatFile,
    cell: &'a DatFile,
}

fn record(f: &DatFile, id: u32) -> Option<(Vec<u8>, u16)> {
    Some((f.read(DataId(id)).ok()?, 1))
}

impl Below for Files<'_> {
    fn era(&self) -> EraId {
        super::era(self.portal)
    }

    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        record(self.cell, id)
    }

    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        record(self.portal, id)
    }
}

/// A cottage on the ground west of Holtburg, and a room of its own.
const ABOVE: &str = "[[add-building]]\nname = \"cottage\"\nmodel = 0x01002228\ntemplate = \"3B9C/3\"\nat = [12.0, 12.0, \"ground\"]\n\n[[cell]]\nname = \"nook\"\nenvironment = 0x0D000105\npiece = 0\nsurfaces = [0x080000A1, 0x080000A1, 0x080000A1, 0x080000A1]\nat = [100.0, 100.0, 60.0]\nportals = [\"\", \"\", \"\"]\n";
/// A dungeon copied into a landblock.
const BELOW: &str =
    "[dungeon]\nname = \"Hole\"\n\n[[add-dungeon]]\nname = \"hole\"\ntemplate = 0x0163\n";

fn world(dir: &ScratchDir) -> Own {
    let put = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let update = |of: &str, id: &str, after: &str| {
        let text = format!(
            "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\nstatus = \"written\"\npacks = [\"land\"]\n",
            &id[..7]
        );
        put(&format!("{of}/patches/{id}/patch.toml"), &text);
        let pack = format!("{of}/patches/{id}/packs/land/pack.toml");
        put(&pack, "name = \"land\"\nversion = \"1\"\n");
    };
    put("other/world.toml", "key = \"other\"\ntitle = \"Other\"\ngame = \"ac1\"\npacks = []\nlineage = [\"2003-06-heart\"]\n");
    update("other", "2003-06-heart", "");
    put("own/world.toml", "format_version = 1\nkey = \"own\"\ntitle = \"Own\"\ngame = \"ac1\"\nlineage = [\"2003-07-mine\"]\n[ids]\nclasses = [3000000, 3999999]\n[from]\nworld = \"../other/world.toml\"\nkey = \"other\"\nmonth = \"2003-06-heart\"\n");
    update("own", "2003-07-mine", "2003-06-heart");
    let edits = "own/patches/2003-07-mine/packs/land/edits/landblocks";
    put(&format!("{edits}/A9B4.toml"), ABOVE);
    put(&format!("{edits}/0107.toml"), BELOW);
    let file = dir.path().join("own/world.toml");
    let lineage = Lineage::read_world_file::<Months>(&DiskStore, &file).unwrap();
    let (own, wrong) = Own::of_world(&lineage, &file);
    assert!(wrong.is_empty(), "{wrong:?}");
    own
}

const MINE: &str = "2003-07-mine";

fn puts_rooms_in(files: &RetailDatStore, tag: &str) {
    let (portal, cell) = (&**files.portal_file(), &**files.cell_file());
    let dir = ScratchDir::new(tag).unwrap();
    let (files, mut own) = (Files { portal, cell }, world(&dir));
    let era = files.era();
    let (_, wrong) = own.what_lands(MINE, &files);
    assert!(!wrong.is_empty(), "nothing has a number yet");
    own.number_land(MINE, &files).unwrap();
    assert!(!own.land_needs_ids(MINE));
    let numbers = own.lock.clone();
    own.number_land(MINE, &files).unwrap();
    assert_eq!(own.lock.render(), numbers.render(), "each keeps its number");

    let (laid, wrong) = own.what_lands(MINE, &files);
    assert!(wrong.is_empty(), "{wrong:?}");
    let info = |lb: u32, bytes: &[u8]| {
        LandblockInfo::decode_payload_for(era, DataId(lb | 0xFFFE), bytes).unwrap()
    };
    for (lb, name, rooms, buildings) in [
        (0xA9B4_0000u32, "cottage", 7, 1),
        (0x0107_0000, "hole", 178, 0),
    ] {
        let now = laid.iter().find(|l| l.id.raw() == lb | 0xFFFE).unwrap();
        let now = info(lb, &now.bytes);
        let was = cell.read(DataId(lb | 0xFFFE)).map(|b| info(lb, &b));
        let stood = was.map_or(0, |w| w.buildings.len());
        // The files of the end hold more rooms here than they count.
        let has = |n: &u32| cell.contains(DataId(lb | (0x100 + n)));
        let had = u32::try_from((0..).take_while(has).count()).unwrap();
        let own_room = u32::from(buildings == 1);
        assert_eq!(now.num_cells, had + rooms + own_room, "{name}");
        assert_eq!(now.buildings.len(), stood + buildings, "{name}");
        // Each room it is said to have is there, after those of the month, and reads.
        for n in had..now.num_cells {
            let id = DataId(lb | (0x100 + n));
            let room = laid.iter().find(|l| l.id == id).expect("a room");
            assert_eq!(room.file, ModernDat::Cell);
            let room = EnvCell::decode_payload_for(era, id, &room.bytes).unwrap();
            assert!(portal.read(room.environment).is_ok());
        }
        let first = format!("land:{name}-room-000@{:04X}", lb >> 16);
        let first = own.lock.get(Kind::Cell, &first).unwrap();
        assert!(first >= lb | (0x100 + had));
    }
}

#[test]
fn a_building_a_room_and_a_dungeon_come_after_the_months_own_in_the_files_of_february_2005() {
    puts_rooms_in(&super::older(), "artwork-rooms-older");
}

#[test]
fn a_building_a_room_and_a_dungeon_come_after_the_months_own_in_the_files_of_the_end() {
    puts_rooms_in(&super::later(), "artwork-rooms-later");
}
