//! What a creature comes to in the game stands beside what its row has of its own: its skills with
//! what its attributes add, by the files of the month.

use std::collections::BTreeMap;

use dereth_assets::tables::{SkillBase, SkillFormula, SkillTable};
use dereth_primitives::DataId;
use lyceum_desk::{Page, Places};

use crate::land::files::{before, of};
use crate::small::{
    acts, at, open, open_on, put, reads, write, Scratch, Window, FORGED, HARVESTED,
};
use crate::toy::Toy;

const SKILLS: DataId = DataId(0x0E00_0004);

/// A skill that a third, or another part, of quickness and coordination adds to.
fn skill(name: &str, min_level: u32, part: u32) -> SkillBase {
    SkillBase {
        description: String::new(),
        name: name.to_owned(),
        icon: 0,
        trained_cost: 0,
        specialized_cost: 0,
        category: 1,
        chargen_use: 1,
        min_level,
        formula: SkillFormula {
            w: 0,
            x: 1,
            y: 1,
            z: part,
            attr1: 3,
            attr2: 4,
        },
        upper_bound: 1.0,
        lower_bound: 0.0,
        learn_mod: 1.0,
    }
}

/// The village, whose files have the skills; `part` is what is added to magic defense.
fn village(part: u32) -> Toy {
    let mut run = skill("Run", 1, 1);
    (run.formula.y, run.formula.attr2) = (0, 0);
    let skills = BTreeMap::from([
        (24, run),
        (6, skill("Melee Defense", 1, 3)),
        (15, skill("Magic Defense", 1, part)),
        (31, skill("Creature Enchantment", 2, 4)),
    ]);
    let table = SkillTable {
        id: SKILLS,
        buckets: 32,
        skills,
        order: Vec::new(),
    };
    let mut toy = Toy::village();
    toy.put_portal(SKILLS, table.encode());
    toy
}

/// The smith can defend herself. Until the harvest a tenth of what makes her quick
/// went into magic defense, and from then on a seventh.
fn world(s: &Scratch) -> Places {
    write(s);
    let path = "small/base/rows.toml";
    let rows = std::fs::read_to_string(s.path().join(path)).expect("the rows");
    let own = "attribute.Quickness = { own = 100 }\nattribute.Coordination = { own = 110 }\n\
               skill.MeleeDefense = { own = 40, sac = 3 }\n\
               skill.MagicDefense = { own = 5, sac = 1 }\n\
               skill.CreatureEnchantment = { own = 12, sac = 1 }\n\
               skill.Run = { own = 7, sac = 2 }\n\
               spell_book.28 = 2.05\nspell_book.9 = 2\nspell_book.100 = 1.06\nwares = [";
    s.put(path, &rows.replace("wares = [", own));
    let mut places = of(s, &village(7));
    before(s, &mut places, &village(10));
    places
}

fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

fn ada(w: &mut Window, month: usize) {
    at(w, month, &Page::list("type = smith"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item("thing 3").expect("it was read");
    room.choose(item);
    crate::small::rest(w);
}

fn wrote(w: &Window, field: &str) -> String {
    reads(w, "thing 3", field, HARVESTED).map_or_else(String::new, |v| v.to_string())
}

#[test]
fn a_skill_says_what_it_comes_to_and_takes_that_as_well() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    ada(&mut w, HARVESTED);
    let from = "40 base + 70 from Quickness and Coordination";
    assert!(says(&w, from), "{:?}", w.names());
    assert!(w.has("110"), "{:?}", w.names());
    // One attribute alone is told of alone.
    assert!(w.has("Run: 7 base + 100 from Quickness"), "{:?}", w.names());
    // What the attributes give nobody who hasn't learnt it isn't told.
    assert!(!w.has("Creature Enchantment, total"), "{:?}", w.names());

    // Typed is either: what it comes to, or what is its own.
    put(&mut w, "Melee Defense, total", "150");
    assert_eq!(wrote(&w, "skill.MeleeDefense"), "{ own = 80, sac = 3 }");
    put(&mut w, "Melee Defense", "30");
    assert_eq!(wrote(&w, "skill.MeleeDefense"), "{ own = 30, sac = 3 }");
    assert!(w.has("100"), "{:?}", w.names());

    // As it comes out already is no change, and less than the attributes give can't be.
    let done = acts(&w);
    put(&mut w, "Melee Defense, total", "100");
    put(&mut w, "Melee Defense, total", "69");
    assert!(
        says(&w, "must be at least 70, which its attributes already give"),
        "{:?}",
        w.names()
    );
    assert_eq!(acts(&w), done);
}

#[test]
fn the_files_of_the_month_say_what_is_added() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    ada(&mut w, HARVESTED);
    assert!(says(&w, "5 base + 30 from"), "{:?}", w.names());
    // The files of the month before aren't made yet, and the nearest are told of.
    ada(&mut w, FORGED);
    assert!(says(&w, "(using the DAT files of "), "{:?}", w.names());
    // Once the month's page had them made, they are the month's own.
    at(&mut w, FORGED, &Page::Month);
    crate::small::press(&mut w, "This month's DAT file changes aren't known");
    ada(&mut w, FORGED);
    assert!(says(&w, "5 base + 21 from"), "{:?}", w.names());
}

#[test]
fn a_skill_that_only_notes_something_else_isnt_told_as_changed() {
    let s = Scratch::new();
    drop(world(&s));
    let path = "small/patches/2001-02-harvest/packs/own/rows.toml";
    let rows = std::fs::read_to_string(s.path().join(path)).expect("the rows");
    let own = "[[thing]]\nclass = 3\nskill.MeleeDefense = { own = 40, sac = 3, used = 8.5 }\n\
               skill.Run = { own = 9, sac = 2 }\n";
    s.put(path, &format!("{own}{rows}"));
    let mut w = open(&s);
    ada(&mut w, HARVESTED);
    assert!(w.has("was 7") && !w.has("was 40"), "{:?}", w.names());
}

#[test]
fn a_spell_says_the_chance_it_is_written_with() {
    let s = Scratch::new();
    drop(world(&s));
    // It takes no files to know.
    let mut w = open(&s);
    ada(&mut w, HARVESTED);
    for says in ["28: 5%", "9: 2%", "100: 1.06%, old format"] {
        assert!(w.has(says), "{says}: {:?}", w.names());
    }
}

#[test]
fn a_number_that_is_read_with_its_share_says_what_is_its_own() {
    let s = Scratch::new();
    write(&s);
    crate::small::alive(&s);
    let mut w = open(&s);
    ada(&mut w, FORGED);
    assert!(says(&w, "15 base"), "{:?}", w.names());
}
