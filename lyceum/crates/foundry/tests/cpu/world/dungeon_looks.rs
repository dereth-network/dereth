//! Behaviour: none (tooling: an AC2 dungeon keeps the look it was made in)

use std::path::PathBuf;

use dereth_primitives::DataId;
use lyceum_foundry::ac2_kit::{Kit, LAND_LOOKS, LAND_TABLE, LOOKS_HEADER};
use lyceum_foundry::compile;
use lyceum_foundry::edit::{Op, Session};
use lyceum_foundry::source::{Link, Rotation};

use crate::common::{Fixture, SURFACE};

/// The dungeon built of the kit's piece, and the one built of the pack's own.
const AC2: u16 = 0x0102;
const AC1: u16 = 0x0201;

/// A piece's environment and the surfaces it is drawn with.
type Drawn = (DataId, Vec<DataId>);

/// A world over a land converted from AC2 whose table makes the first of two pack pieces the
/// basic kit's straight hall, drawn in the surfaces the land names for it. Answers the world,
/// the kit piece's environment and those surfaces, and the other piece's environment and its.
fn land_world(f: &Fixture) -> (PathBuf, Drawn, Drawn) {
    super::piece::source(f, false, "portal_0");
    f.write(
        "sample/records/room.toml",
        "[[piece]]\nname = \"hall\"\nfile = \"art/hall.gltf\"\n\n\
         [[piece]]\nname = \"room\"\nfile = \"art/hall.gltf\"\n",
    );
    let world = f.path().join("world.toml");
    let s = Session::open(&world, &f.dats(), None).unwrap();
    let pieces = s.new_pieces();
    assert_eq!(pieces.len(), 2, "two pieces of the one mesh");
    let kit = (pieces[0].environment, pieces[0].surfaces.clone());
    let own = (pieces[1].environment, pieces[1].surfaces.clone());
    let listed: Vec<String> = kit.1.iter().map(|s| format!("{:08X}", s.raw())).collect();
    f.write(
        &format!("land/{LAND_TABLE}"),
        &format!(
            "mesh\tmade_for\tenvironment\tsurfaces\n01000042\tdungeon\t{:08X}\t{}\n",
            kit.0.raw(),
            listed.join(" ")
        ),
    );
    f.write("sample/records/ac2.toml", "[[ac2-kit]]\nkit = \"basic\"\n");
    let text = std::fs::read_to_string(&world).unwrap();
    std::fs::write(&world, format!("{text}imports = [\"land\"]\n")).unwrap();
    (world, kit, own)
}

/// Piece `env` set in landblock `lb`, drawn with `surfaces`, its doorways shut.
fn place(lb: u16, env: DataId, surfaces: &[DataId], x: f32) -> Op {
    Op::PlaceCell {
        landblock: lb,
        environment: env,
        piece: 0,
        surfaces: surfaces.to_vec(),
        at: [x, 40.0, -40.0],
        rotation: Rotation::Heading(0.0),
        links: vec![Link::Shut, Link::Shut],
    }
}

fn edits(f: &Fixture, lb: u16) -> String {
    std::fs::read_to_string(
        f.path()
            .join(format!("sample/edits/landblocks/{lb:04X}.toml")),
    )
    .unwrap()
}

/// A dungeon of AC2's kit is made in the look its first piece comes in, which its file keeps;
/// every piece after takes that look whatever list it comes with. A dungeon of the pack's own
/// pieces keeps each piece's list as it comes.
#[test]
fn a_new_piece_of_an_ac2_dungeon_takes_the_dungeons_look() {
    let f = Fixture::new("ac2-looks-new-piece");
    let (world, (kit, land), (own, own_surfaces)) = land_world(&f);
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    assert!(s.ac2_from_land());
    assert_eq!(s.ac2_natural_looks(Kit::Basic), ["own"]);
    assert_eq!(
        s.ac2_dungeon_look(AC2),
        None,
        "no look before the first piece"
    );
    s.apply(&place(AC2, kit, &land, 40.0)).unwrap();
    assert_eq!(s.ac2_dungeon_look(AC2).as_deref(), Some("own"));
    s.save().unwrap();
    assert!(
        edits(&f, AC2).contains("look = \"own\""),
        "{}",
        edits(&f, AC2)
    );
    // A piece that comes in another list takes the dungeon's.
    let other = vec![DataId(SURFACE); land.len()];
    s.apply(&place(AC2, kit, &other, 60.0)).unwrap();
    assert!(s.cells(AC2).values().all(|c| c.surfaces == land));
    // The pack's own piece is drawn as it comes, and its dungeon keeps no AC2 look.
    s.apply(&place(AC1, own, &other, 40.0)).unwrap();
    assert!(s.cells(AC1).values().all(|c| c.surfaces == other));
    assert_eq!(s.ac2_dungeon_look(AC1), None);
    assert_ne!(other, own_surfaces);
}

/// Restyling: an AC2 dungeon keeps the look it was made in, so an AC1 dungeon's look, another
/// AC2 look or a room drawn otherwise is refused for it; renaming it keeps its look. A dungeon of
/// the pack's own pieces still takes an AC1 dungeon's look and its rooms another list.
#[test]
fn an_ac2_dungeon_is_not_restyled_and_an_ac1_dungeon_still_is() {
    let f = Fixture::new("ac2-looks-restyle");
    let (world, (kit, land), (own, own_surfaces)) = land_world(&f);
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    s.apply(&place(AC2, kit, &land, 40.0)).unwrap();
    s.apply(&place(AC1, own, &own_surfaces, 40.0)).unwrap();
    let other = vec![DataId(SURFACE); land.len()];
    let set = |lb: u16, look: Option<u16>, ac2_look: Option<&str>| Op::SetDungeon {
        landblock: lb,
        name: Some("Warren".into()),
        look,
        ac2_look: ac2_look.map(str::to_owned),
    };
    let kept = |e: lyceum_foundry::error::Error| {
        let e = e.to_string();
        assert!(e.contains("keeps the look it was made in"), "{e}");
    };
    kept(s.apply(&set(AC2, Some(0x019E), None)).unwrap_err());
    kept(s.apply(&set(AC2, None, Some("haunted"))).unwrap_err());
    let cell = *s.cells(AC2).keys().next().unwrap();
    kept(
        s.apply(&Op::DressCell {
            landblock: AC2,
            cell,
            surfaces: other.clone(),
        })
        .unwrap_err(),
    );
    s.apply(&set(AC2, None, Some("own"))).unwrap();
    assert_eq!(s.dungeon_info(AC2).name.as_deref(), Some("Warren"));
    assert_eq!(s.ac2_dungeon_look(AC2).as_deref(), Some("own"));
    // AC1's dungeon: restyled as before.
    s.apply(&set(AC1, Some(0x019E), None)).unwrap();
    assert_eq!(s.dungeon_info(AC1).look, Some(0x019E));
    let cell = *s.cells(AC1).keys().next().unwrap();
    s.apply(&Op::DressCell {
        landblock: AC1,
        cell,
        surfaces: other.clone(),
    })
    .unwrap();
    assert_eq!(s.cells(AC1)[&cell].surfaces, other);
}

/// A look kept for an AC2 dungeon that its kit does not offer stops the build, naming it: another
/// kit's, or one of the kit's own the world can't make with no install.
#[test]
fn a_look_the_dungeons_kit_does_not_offer_is_a_fault_of_the_build() {
    let f = Fixture::new("ac2-looks-check");
    let (world, (kit, land), _) = land_world(&f);
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    s.apply(&place(AC2, kit, &land, 40.0)).unwrap();
    s.save().unwrap();
    compile::build(&world, &f.dats(), None, false).unwrap();
    let file = f
        .path()
        .join(format!("sample/edits/landblocks/{AC2:04X}.toml"));
    for (look, why) in [
        ("broken", "not one of the basic kit's looks (own)"),
        ("haunted", "lists no such look"),
    ] {
        let text = edits(&f, AC2).replace("look = \"own\"", &format!("look = \"{look}\""));
        std::fs::write(&file, &text).unwrap();
        let e = compile::build(&world, &f.dats(), None, false)
            .unwrap_err()
            .to_string();
        assert!(e.contains(look) && e.contains(why), "{e}");
        std::fs::write(
            &file,
            text.replace(&format!("look = \"{look}\""), "look = \"own\""),
        )
        .unwrap();
    }
    compile::build(&world, &f.dats(), None, false).unwrap();
}

/// A land that lists its looks offers each of the kit's natural looks for its pieces, with no
/// install: a dungeon made in one it lists draws its pieces in that look's surfaces and keeps it,
/// and builds; one it leaves out for the piece draws it as its own.
#[test]
fn a_lands_listed_looks_are_offered_and_a_dungeon_made_in_one_keeps_it() {
    let f = Fixture::new("ac2-looks-land-listed");
    let (world, (kit, land), _) = land_world(&f);
    let haunted = vec![DataId(SURFACE); land.len()];
    let listed: Vec<String> = haunted.iter().map(|s| format!("{:08X}", s.raw())).collect();
    f.write(
        &format!("land/{LAND_LOOKS}"),
        &format!("{LOOKS_HEADER}\n01000042\t4100000F\t{}\n", listed.join(" ")),
    );
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    assert_eq!(
        s.ac2_natural_looks(Kit::Basic),
        ["own", "haunted", "emplite"]
    );
    let p = s.ac2_pieces()[0].clone();
    assert_eq!(p.surfaces("haunted"), haunted.as_slice());
    assert_eq!(
        p.surfaces("emplite"),
        land.as_slice(),
        "not listed: its own"
    );
    s.apply(&place(AC2, kit, &haunted, 40.0)).unwrap();
    s.apply(&place(AC2, kit, &land, 60.0)).unwrap();
    assert_eq!(s.ac2_dungeon_look(AC2).as_deref(), Some("haunted"));
    assert!(s.cells(AC2).values().all(|c| c.surfaces == haunted));
    s.save().unwrap();
    assert!(edits(&f, AC2).contains("look = \"haunted\""));
    compile::build(&world, &f.dats(), None, false).unwrap();
}
