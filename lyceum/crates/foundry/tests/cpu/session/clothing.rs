//! Behaviour: none (tooling: a pack's own clothing made and changed in the world editor)
//! What a session holds after each change is what the same files compile to anew.

use std::collections::BTreeSet;

use dereth_assets::motion::ClothingTable;
use dereth_assets::{Decode, Palette, PaletteSet};
use dereth_dat::ModernDat;
use dereth_primitives::DataId;
use lyceum_foundry::clothing_edit::{self, Dye, Named, PartChange, Undyed};
use lyceum_foundry::edit::{Op, Session, Weenie};
use lyceum_foundry::scratch::Scratch;

use crate::common::{Fixture, GFXOBJ, SETUP, TEXTURE};
use crate::world::clothing::{color, fixture, table, PALETTE, SET, TABLE};
use crate::world::dyes;

use super::scratch::held;

const GUARD: &str = "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES ({{wcid:guard}}, 'guard', 10, '2026-01-01 00:00:00');
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES ({{wcid:guard}}, 1, 0x02000001) /* Setup */
     , ({{wcid:guard}}, 7, {{clothing:mail}}) /* ClothingBase */;
";

fn write(s: &mut Session, f: &Fixture, text: Option<String>) -> BTreeSet<u32> {
    let file = f.path().join("sample/records").join(clothing_edit::FILE);
    s.apply(&Op::WriteTables { file, text })
        .unwrap()
        .touched
        .clothing
}

fn text(s: &mut Session, f: &Fixture) -> Option<String> {
    s.rows_text(&f.path().join("sample/records").join(clothing_edit::FILE))
}

fn read<T: Decode>(s: &Session, id: u32) -> T {
    let bytes = &s.compiled().records[&ModernDat::Portal][&id].bytes;
    T::decode_payload(DataId(id), bytes).unwrap()
}

#[test]
fn clothing_is_made_dyed_and_changed_and_what_is_drawn_follows() {
    let f = fixture("session-clothing");
    let world = f.world();
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    let (mut scratch, _) = Scratch::create(&f.path().join("scratch"), &s).unwrap();
    let mut n = 0;
    let mut follow = |s: &Session, touched: &BTreeSet<u32>| {
        scratch.pend_records(touched);
        let w = scratch.update(s, &BTreeSet::new()).unwrap();
        n += 1;
        let whole = f.path().join(format!("whole-{n}"));
        s.write_scratch(&whole).unwrap();
        assert_eq!(held(&w.dir), held(&whole), "after step {n}");
        assert!(!w.whole, "step {n}");
    };

    let made = clothing_edit::copy(None, "mail", TABLE).unwrap();
    let touched = write(&mut s, &f, made);
    assert_eq!(touched, [TABLE + 1].into());
    follow(&s, &touched);

    // A weenie wears it by its name.
    let file = f.path().join("sample/server/sql/weenies/guard.sql");
    let text_of = Some(GUARD.to_owned());
    s.apply(&Op::WriteSql {
        file,
        text: text_of,
    })
    .unwrap();
    assert_eq!(
        s.pack_weenies()["sample:guard"].clothing_base,
        Some(TABLE + 1)
    );
    let filled = s.compiled().sql.values().any(|t| t.contains("0x10000011"));
    assert!(filled, "the server's rows have its number");
    assert_eq!(
        s.numbered(
            "sample",
            "{{clothing:mail}} {{wcid:guard}} {{palette:none}}"
        ),
        "0x10000011 {{wcid:guard}} {{palette:none}}"
    );

    // A scheme dyed: a palette and a set of its own.
    let from = Undyed {
        like: 4,
        sets: vec![(SET, vec![(0, 2048)])],
    };
    let blue = Dye {
        tint: Some(0x0030_60C0),
        brightness: 1.0,
    };
    let now = text(&mut s, &f);
    let dyed = clothing_edit::dye(now.as_deref(), "mail", 93, &from, blue).unwrap();
    let touched = write(&mut s, &f, dyed);
    assert_eq!(touched, [PALETTE + 1, SET + 1, TABLE + 1].into());
    follow(&s, &touched);
    let set: PaletteSet = read(&s, SET + 1);
    assert_eq!(set.palette_ids, [DataId(PALETTE + 1)]);
    let own = |s: &Session| read::<Palette>(s, PALETTE + 1).colors_argb[200];
    let recolored = |tint| lyceum_foundry::clothing::recolored(color(200), Some(tint), 1.0);
    assert_eq!(own(&s), recolored(0x0030_60C0));

    // Dyed again, its records keep their numbers.
    let red = Dye {
        tint: Some(0x00C0_3030),
        ..blue
    };
    let now = text(&mut s, &f);
    let dyed = clothing_edit::dye(now.as_deref(), "mail", 93, &from, red).unwrap();
    let touched = write(&mut s, &f, dyed);
    follow(&s, &touched);
    assert_eq!(own(&s), recolored(0x00C0_3030));

    // A part given a model where the table had none.
    let wears = PartChange::Wears(
        Named::Id(GFXOBJ),
        vec![(Named::Id(TEXTURE), Named::Id(TEXTURE))],
    );
    let now = text(&mut s, &f);
    let parts = clothing_edit::set_part(
        now.as_deref(),
        "mail",
        &clothing_edit::Named::Id(SETUP),
        5,
        Some(&wears),
    )
    .unwrap();
    let touched = write(&mut s, &f, parts);
    follow(&s, &touched);
    let t: ClothingTable = read(&s, TABLE + 1);
    let worn: Vec<u32> = t.clothing_bases[&DataId(SETUP)]
        .iter()
        .map(|e| e.part_num)
        .collect();
    assert_eq!(worn, [0, 3, 5]);
    assert_eq!(
        t.palette_templates.keys().copied().collect::<Vec<_>>(),
        [4, 9, 93]
    );

    // A change that can't be is refused, and leaves everything as it was.
    let before = s.compiled().records.clone();
    let out = clothing_edit::delete(text(&mut s, &f).as_deref(), "mail").unwrap();
    let file = f.path().join("sample/records").join(clothing_edit::FILE);
    let why = s
        .apply(&Op::WriteTables { file, text: out })
        .unwrap_err()
        .to_string();
    assert!(why.contains("mail"), "{why}");
    assert_eq!(s.compiled().records, before);

    // What a session holds is what its files compile to.
    s.save().unwrap();
    let again = Session::open(&world, &f.dats(), None).unwrap();
    assert_eq!(again.compiled().records, s.compiled().records);
    assert_eq!(again.compiled().sql, s.compiled().sql);
    assert!(again
        .weenie_file(&Weenie::Symbol("sample:guard".into()))
        .is_some());

    // Taken back step by step, its palettes go, then the table.
    for _ in 0..3 {
        let touched = s.undo().unwrap().clothing;
        follow(&s, &touched);
    }
    let portal = |s: &Session| {
        let own = s.compiled().records.get(&ModernDat::Portal);
        own.map_or(Vec::new(), |r| r.keys().copied().collect())
    };
    assert_eq!(portal(&s), [TABLE + 1]);
    assert_eq!(
        read::<ClothingTable>(&s, TABLE + 1).palette_templates,
        table().palette_templates
    );
    s.undo().unwrap();
    let touched = s.undo().unwrap().clothing;
    follow(&s, &touched);
    assert_eq!(portal(&s), Vec::<u32>::new());
}

/// How a picture is made follows from the clothing that wears it, so it is made again with it.
#[test]
fn a_dyed_picture_follows_the_clothing_that_wears_it() {
    let f = dyes::fixture("session-dyes");
    let world = f.world();
    dyes::dressed(&f);
    f.write("sample/records/suit.toml", dyes::MODEL);
    let mut s = Session::open(&world, &f.dats(), None).unwrap();
    let wears = |table: u32| Some(dyes::piece("chest", &format!("dyes_like = {table:#x}")));
    let anew = |f: &Fixture, s: &mut Session| {
        s.save().unwrap();
        let again = Session::open(&world, &f.dats(), None).unwrap();
        assert_eq!(again.compiled().records, s.compiled().records);
        s.compiled().records[&ModernDat::Portal].clone()
    };
    let unworn = anew(&f, &mut s);
    let touched = write(&mut s, &f, wears(dyes::DYES));
    let first = anew(&f, &mut s);
    write(&mut s, &f, wears(dyes::BOOTS));
    let second = anew(&f, &mut s);
    let picture = touched.iter().find(|id| **id >> 24 == 0x06).unwrap();
    assert_ne!(first[picture], second[picture], "dyed in another place");
    s.undo().unwrap();
    assert_eq!(s.compiled().records[&ModernDat::Portal], first);
    s.undo().unwrap();
    assert_eq!(s.compiled().records[&ModernDat::Portal], unworn);
}
