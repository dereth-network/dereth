//! A thing's history: what each month made of it, and the world's reasons for that.

use egui::vec2;
use lyceum_desk::{Life, Page};

use crate::small::{
    at, open, press, put, reads, rest, write, Scratch, Window, FORGE, FORGED, HARVESTED,
};

/// The forge says why it makes the short axe do more.
fn world() -> Scratch {
    let s = Scratch::new();
    write(&s);
    let why = "prov = { from = \"source\", source = \"Kept\", revision = \"v1\", \
               note = \"inferred: the smiths learned, says https://a.example/w/The_Forge\" }\n";
    let rows = format!("{FORGE}int.Value = 12\n{why}");
    s.put("small/patches/2001-01-forge/packs/own/rows.toml", &rows);
    s
}

/// The short axe in the form, in the month at `month`.
fn axe(s: &Scratch, month: usize) -> Window {
    let mut w = open(s);
    at(&mut w, month, &Page::Month);
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item("thing 1").expect("the axe");
    room.choose(item);
    rest(&mut w);
    w
}

fn page(w: &Window) -> Page {
    w.app().room().expect("the world is open").page()
}

fn now(w: &Window) -> usize {
    w.app().room().expect("the world is open").at()
}

fn life(w: &Window, field: Option<&str>) -> Page {
    let room = w.app().room().expect("the world is open");
    let item = room.picture().view().item("thing 1").expect("the axe");
    Page::Life(Life {
        item,
        field: field.map(str::to_owned),
    })
}

#[test]
fn a_things_history_says_what_each_month_made_of_it_and_why() {
    let s = world();
    let mut w = axe(&s, HARVESTED);
    press(&mut w, "changed in 1 month");
    assert_eq!(page(&w), life(&w, None));
    for said in [
        "Added with 6 fields",
        "Int: Damage: 4 → 6",
        "Int: Value: 10 → 12",
        "guess",
        "The smiths learned, says ",
        "The Forge",
    ] {
        assert!(w.has(said), "{said}: {:?}", w.names());
    }
    // One of its lines leaves only what happened to that.
    press(&mut w, "Int: Damage: 4 → 6");
    assert_eq!(page(&w), life(&w, Some("int.Damage")));
    assert!(w.has("Int: Damage: 4 → 6") && !w.has("Int: Value: 10 → 12"));
    assert!(w.has("Added with Int: Damage: 4"), "{:?}", w.names());
    press(&mut w, "View Full History");
    assert_eq!(page(&w), life(&w, None));
    // Its month is a press away.
    assert_eq!(now(&w), HARVESTED);
    press(&mut w, "January 2001");
    assert_eq!(now(&w), FORGED);
    assert!(w.has("current month"));
}

#[test]
fn where_a_value_is_from_leads_to_its_history_and_a_change_is_in_it() {
    let s = world();
    let mut w = axe(&s, HARVESTED);
    w.click("Int: Damage");
    w.type_text("8");
    w.key(egui::Key::Enter);
    rest(&mut w);
    assert_eq!(
        reads(&w, "thing 1", "int.Damage", HARVESTED),
        Some(8.into())
    );
    // The value is the harvest's now, and the one beside it still the forge's.
    press(&mut w, "January 2001");
    assert_eq!(page(&w), life(&w, Some("int.Value")));
    press(&mut w, "View Full History");
    assert!(w.has("Int: Damage: 6 → 8"), "{:?}", w.names());
    assert!(w.has("your change"));
}

#[test]
fn what_tells_a_thing_from_others_is_no_change_where_its_first_row_is_the_persons() {
    let s = world();
    let mut w = axe(&s, HARVESTED);
    w.click("Int: Damage").type_text("8").key(egui::Key::Enter);
    rest(&mut w);
    // The row says its number again, as every row does, and that is not another.
    assert!(w.has("Show Changed Fields (1)"), "{:?}", w.names());
}

#[test]
fn a_thing_shows_only_what_the_month_changed_and_takes_the_reason_where_it_is_changed() {
    let s = world();
    let mut w = axe(&s, FORGED);
    let go = |w: &mut Window, month: usize| {
        let room = w.app_mut().room_mut().expect("the world is open");
        room.go_to(month);
        rest(w);
    };
    assert!(w.has("Int: Weapon Skill") && !w.has("Reason"));
    press(&mut w, "Show Changed Fields (2)");
    assert!(w.has("Int: Damage") && w.has("Int: Value") && !w.has("Int: Weapon Skill"));
    w.click("Int: Damage").type_text("8").key(egui::Key::Enter);
    rest(&mut w);
    put(&mut w, "Reason", "Ada says so");
    let room = w.app().room().expect("the world is open");
    let act = room.picture().work.act(0).expect("the change");
    assert_eq!(act.why.text, "Ada says so");
    // A month that leaves it alone shows all of it, and nothing there is the person's.
    go(&mut w, HARVESTED);
    assert!(
        w.has("Int: Weapon Skill") && !w.has("Reason"),
        "{:?}",
        w.names()
    );
    // Back where it was changed, only that again.
    go(&mut w, FORGED);
    assert!(
        !w.has("Int: Weapon Skill") && w.has("Reason"),
        "{:?}",
        w.names()
    );
}

#[test]
fn a_press_on_a_things_life_goes_to_the_month_under_the_pointer() {
    let s = world();
    let mut w = axe(&s, HARVESTED);
    let line = w.find("History by month").expect("its life");
    w.click(line.min + vec2(5.0, 7.0));
    rest(&mut w);
    assert_eq!(now(&w), 0);
}
