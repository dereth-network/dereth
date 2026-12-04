//! Behaviour: none (tooling: the record checks, against faults planted in a small set of files)

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::world::{CellPortal, EnvCell, LandblockInfo};
use dereth_assets::{Environment, SurfaceTexture, VertexArray};
use dereth_dat::{DatWriter, ModernDat};
use dereth_primitives::{DataId, Vec3};
use lyceum_foundry::dats::DatSet;
use lyceum_foundry::validate::{validate, Scope};

use crate::common::{self, Fixture, HOME};

#[test]
fn the_checks_pass_on_the_files_as_they_are() {
    let f = Fixture::new("pack-checks-clean");
    let report = validate(&DatSet::open(&f.dats()).unwrap(), &Scope::All);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    // Four landblocks, one statics record, a surface, an image texture and a picture.
    assert_eq!(report.checked, 8);
}

#[test]
fn the_checks_find_each_fault_planted_in_the_files() {
    let f = Fixture::new("pack-checks-faults");
    let cell = ModernDat::Cell.in_dir(&f.dats());
    let mut w = DatWriter::open(&cell).unwrap();
    // A statics record that counts two cells its landblock does not hold.
    let mut info = common::home_statics();
    info.num_cells = 2;
    w.save(info.id, &info.encode(), 2, 1, 0).unwrap();
    // A landblock that says it has a statics record, and has none.
    w.save(
        DataId(0x0202_FFFF),
        &common::terrain(0x0202, true).encode(),
        2,
        1,
        0,
    )
    .unwrap();
    // A statics record whose terrain says it has none.
    let other = LandblockInfo {
        id: DataId(0x0201_FFFE),
        ..common::home_statics()
    };
    w.save(other.id, &other.encode(), 2, 1, 0).unwrap();
    drop(w);
    let mut w = DatWriter::open(&ModernDat::Portal.in_dir(&f.dats())).unwrap();
    // An image texture that names a picture the files do not hold.
    let texture = SurfaceTexture {
        id: DataId(common::TEXTURE),
        data_category: 0,
        unknown_byte: 2,
        source_levels: vec![DataId(0x0600_0099)],
    };
    w.save(texture.id, &texture.encode(), 2, 1, 0).unwrap();
    drop(w);
    let report = validate(&DatSet::open(&f.dats()).unwrap(), &Scope::All);
    let found = |s: &str| report.problems.iter().any(|p| p.contains(s));
    assert!(
        found("0x0101FFFE: says 2 cells, and cell 0x01010100"),
        "{:?}",
        report.problems
    );
    assert!(
        found("0x0202FFFF: says it has a statics record"),
        "{:?}",
        report.problems
    );
    assert!(
        found("0x0201FFFF: has a statics record"),
        "{:?}",
        report.problems
    );
    assert!(
        found("0x05000010: names image 0x06000099"),
        "{:?}",
        report.problems
    );
    assert_eq!(report.problems.len(), 4, "{:?}", report.problems);
}

/// The environment the indoor cells below are pieces of.
const ENVIRONMENT: u32 = 0x0D00_0010;

/// Environment `id`, of one piece: a floor three meters square.
fn environment(id: u32) -> Vec<u8> {
    let corner = |id: i16, x: f32, y: f32| dereth_assets::SwVertex {
        id,
        position: Vec3::new(x, y, 0.0),
        normal: Vec3::new(0.0, 0.0, 1.0),
        uvs: vec![(0.0, 0.0)],
    };
    let va = VertexArray {
        vertex_type: 1,
        vertices: vec![
            corner(0, 0.0, 0.0),
            corner(1, 3.0, 0.0),
            corner(2, 3.0, 3.0),
            corner(3, 0.0, 3.0),
        ],
    };
    let floor = dereth_assets::Polygon {
        poly_id: 0,
        num_pts: 4,
        stippling: 0,
        sides_type: 0,
        pos_surface: 0,
        neg_surface: 0xFFFF,
        vertex_ids: vec![0, 1, 2, 3],
        pos_uv_indices: Some(vec![0; 4]),
        neg_uv_indices: None,
    };
    let tree = dereth_builder::bsp::cell(&va, std::slice::from_ref(&floor));
    let piece =
        dereth_builder::bsp::cell_struct(va, vec![floor.clone()], Vec::new(), vec![floor], tree)
            .unwrap();
    Environment {
        id: DataId(id),
        cells: vec![piece],
    }
    .encode()
}

/// Indoor cell `low` of [`HOME`], piece `piece` of `environment`, seeing `visible`.
fn room(low: u16, environment: u32, piece: u16, visible: &[u16]) -> EnvCell {
    let id = (u32::from(HOME) << 16) | u32::from(low);
    EnvCell {
        id: DataId(id),
        flags: 0,
        cell_id_repeat: id,
        surfaces: Vec::new(),
        environment: DataId(environment),
        cell_struct: piece,
        frame: common::frame(10.0, 10.0, -20.0),
        portals: Vec::new(),
        visible_cells: visible.to_vec(),
        static_objects: Vec::new(),
        restriction_obj: None,
    }
}

/// A fixture whose [`HOME`] has the indoor cells `cells`, its statics record counting
/// `counted`, and whose portal file holds the environments `environments`.
fn with_rooms(tag: &str, environments: &[u32], counted: u32, cells: &[EnvCell]) -> Fixture {
    let environments: Vec<(u32, Vec<u8>)> =
        environments.iter().map(|e| (*e, environment(*e))).collect();
    let f = Fixture::with_portal(tag, &environments);
    let mut w = DatWriter::open(&ModernDat::Cell.in_dir(&f.dats())).unwrap();
    let info = LandblockInfo {
        num_cells: counted,
        ..common::home_statics()
    };
    w.save(info.id, &info.encode(), 2, 1, 0).unwrap();
    for c in cells {
        w.save(c.id, &c.encode(), 2, 1, 0).unwrap();
    }
    drop(w);
    f
}

/// Cells whose environments the files hold pass, the environment numbered 0 among them: what
/// the client cannot do without is the record, not a number.
#[test]
fn indoor_cells_with_their_environment_and_each_other_in_view_pass_the_checks() {
    let f = with_rooms(
        "pack-checks-rooms",
        &[0x0D00_0000, ENVIRONMENT],
        2,
        &[
            room(0x0100, ENVIRONMENT, 0, &[0x0101]),
            room(0x0101, 0x0D00_0000, 0, &[0x0100]),
        ],
    );
    let set = DatSet::open(&f.dats()).unwrap();
    let report = validate(&set, &Scope::All);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    // The eight records of the files as they were, and the two cells.
    assert_eq!(report.checked, 10);
    let rooms: BTreeSet<u32> = [0x0101_0100, 0x0101_0101].into();
    let report = validate(
        &set,
        &Scope::Only(BTreeMap::from([(ModernDat::Cell, rooms)])),
    );
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert_eq!(report.checked, 2);
}

/// Cell `low` of [`HOME`] with a portal outside and one into cell `other`.
fn leading_to(low: u16, other: u32, visible: &[u16]) -> EnvCell {
    let mut c = room(low, ENVIRONMENT, 0, visible);
    c.portals = vec![
        CellPortal {
            flags: 4,
            polygon_id: 0,
            other_cell_id: 0xFFFF_FFFF,
            other_portal_id: -1,
        },
        CellPortal {
            flags: 0,
            polygon_id: 0,
            other_cell_id: other,
            other_portal_id: 0,
        },
    ];
    c
}

/// `cells` written as a world's own, in an overlay over `f`'s files: the files as the world
/// reads them.
fn over(f: &Fixture, cells: &[EnvCell]) -> DatSet {
    let base = DatSet::open(&f.dats()).unwrap();
    let file = base.file(ModernDat::Cell).unwrap();
    let iteration = dereth_dat::decompose::revision_over(file);
    let dir = f.path().join("overlay");
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = dereth_dat::overlay::OverlayWriter::open_or_create(
        &dir.join(dereth_dat::overlay::container_name(ModernDat::Cell)),
        file,
        ModernDat::Cell.file_name(),
        "test-world",
        0,
    )
    .unwrap();
    for c in cells {
        w.put(c.id, &c.encode(), 1, iteration, 0).unwrap();
    }
    w.add_iteration(iteration, 0).unwrap();
    w.flush(0).unwrap();
    drop(w);
    base.with_overlay(&dir, None).unwrap()
}

/// What stops the client loading a cell is refused of any cell, the files' own among them: an
/// environment or a piece of one the files do not hold, and a cell numbered as an outdoor one.
#[test]
fn the_checks_refuse_cells_the_client_cannot_load_even_the_files_own() {
    let mut outdoor = room(0x00FF, ENVIRONMENT, 0, &[]);
    outdoor.id = DataId(0x0101_00FF);
    outdoor.cell_id_repeat = 0x0101_00FF;
    let f = with_rooms(
        "pack-checks-rooms-faults",
        &[ENVIRONMENT],
        4,
        &[
            room(0x0100, ENVIRONMENT, 0, &[0x0101]),
            // The environment numbered 0, which these files do not hold: the client has no
            // shape to build the cell from.
            room(0x0101, 0x0D00_0000, 0, &[]),
            // A piece the environment does not have.
            room(0x0102, ENVIRONMENT, 3, &[]),
            // An environment the files do not hold.
            room(0x0103, 0x0D00_0099, 0, &[]),
            // A cell numbered as an outdoor cell.
            outdoor,
        ],
    );
    let report = validate(&DatSet::open(&f.dats()).unwrap(), &Scope::All);
    let found = |s: &str| report.problems.iter().any(|p| p == s);
    for want in [
        "0x01010101: names environment 0x0D000000, which the files do not hold",
        "0x01010102: is piece 3 of environment 0x0D000010, which has 1",
        "0x01010103: names environment 0x0D000099, which the files do not hold",
        "0x010100FF: is numbered as an outdoor cell; indoor cells start at 0x0100",
    ] {
        assert!(found(want), "{want}: {:?}", report.problems);
    }
    assert_eq!(report.problems.len(), 4, "{:?}", report.problems);
}

/// The files' own cells whose portals and visible lists name cells the files do not hold pass,
/// as the files from before Throne of Destiny ship two dungeons of them: the client follows no
/// such portal and draws no such entry. A world's cell that names them is refused, unless the
/// cell beneath it named the same already.
#[test]
fn a_cell_naming_cells_that_are_not_there_is_refused_only_of_the_worlds_own_names() {
    let f = with_rooms(
        "pack-checks-rooms-names",
        &[ENVIRONMENT],
        2,
        &[
            room(0x0100, ENVIRONMENT, 0, &[0x0101, 0x0198]),
            leading_to(0x0101, 0x0198, &[0x0100, 0x0198]),
        ],
    );
    let report = validate(&DatSet::open(&f.dats()).unwrap(), &Scope::All);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let set = over(
        &f,
        &[
            // The files' cell changed, still naming what it named, and a new name besides.
            room(0x0100, ENVIRONMENT, 0, &[0x0101, 0x0198, 0x0199]),
            // The world's own cells: a visible list naming cell 0, and an outdoor cell; a portal
            // into a cell that is not there, its way outside no fault.
            room(0x0102, ENVIRONMENT, 0, &[0x0100, 0x0000]),
            room(0x0103, ENVIRONMENT, 0, &[0x0020]),
            leading_to(0x0104, 0x0120, &[]),
        ],
    );
    let report = validate(&set, &Scope::All);
    let found = |s: &str| report.problems.iter().any(|p| p == s);
    for want in [
        "0x01010100: its visible list names cell 0x0199, which the files do not hold",
        "0x01010102: its visible list names cell 0x0000, which doesn't exist",
        "0x01010103: its visible list names cell 0x0020, an outdoor cell's number; indoor cells \
         start at 0x0100",
        "0x01010104: portal 1 leads to cell 0x0120, which the files do not hold",
    ] {
        assert!(found(want), "{want}: {:?}", report.problems);
    }
    assert_eq!(report.problems.len(), 4, "{:?}", report.problems);
}
