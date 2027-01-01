//! A look of the world's own: made from one of the game's, its colors and its parts changed, and
//! found again.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::motion::{ClothingTable, ObjectEffect, TextureEffect};
use dereth_assets::Decode as _;
use dereth_primitives::DataId;
use egui::{vec2, Key, Modifiers};
use lyceum_annals::brought::Says;
use lyceum_desk::Page;
use lyceum_play::Stage as At;
use toml::Value;

use crate::common::plays;
use crate::land::dressed::{choose, open, toy, world, CLOAK, DUMMY, SPARE};
use crate::land::files::of;
use crate::played::Stage;
use crate::small::{
    acts, at, nothing, open_as, opening_dressed, press, reads, rest, Scratch, Window, FORGED,
};
use crate::toy::BOX;

fn clothes(w: &Window, item: &str) -> Option<i64> {
    let v = reads(w, item, "did.ClothingBase", FORGED);
    v.and_then(|v| Value::as_integer(&v))
}

/// What the files say that the world's packs bring, each by its path in its pack.
fn brought(w: &Window) -> Vec<(String, String)> {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = view.places(usize::MAX).into_iter();
    all.filter_map(|p| match view.brought(&p) {
        Ok(Some(Says::Text(t))) => Some((p.path.clone(), t)),
        _ => None,
    })
    .collect()
}

fn undo(w: &mut Window) {
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(w);
}

fn begun() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    (s, w)
}

#[test]
fn a_look_of_the_games_is_copied_for_one_or_for_all_that_have_it_in_one_step() {
    let (_s, mut w) = begun();
    assert!(
        w.has("Only Short Axe") && w.has("All 2 with this look"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Make a Copy");
    let own = clothes(&w, "thing 1").expect("it has a look");
    assert!(own > CLOAK.0.into());
    assert_eq!(clothes(&w, "thing 6"), Some(CLOAK.0.into()));
    let files = brought(&w);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, "records/short-axe.toml");
    assert!(files[0].1.contains("like = 0x10000002"), "{}", files[0].1);
    assert!(
        w.has("Colors") && w.has("Gold") && w.has("Deep Sea"),
        "{:?}",
        w.names()
    );
    assert_eq!(acts(&w), 1);
    // It is in no file of the game, and yet nothing is missing.
    let missing = |w: &Window| w.names().iter().any(|n| n.contains("in the DAT files"));
    assert!(!missing(&w), "{:?}", w.names());
    undo(&mut w);
    assert_eq!(clothes(&w, "thing 1"), Some(CLOAK.0.into()));
    assert_eq!((acts(&w), brought(&w)), (0, vec![]));
    // And for all, called something else.
    press(&mut w, "All 2 with this look");
    press(&mut w, "Make a Copy");
    let both = [clothes(&w, "thing 1"), clothes(&w, "thing 6")];
    assert!(both[0] > Some(CLOAK.0.into()) && both[0] == both[1]);
    assert_eq!(acts(&w), 1);
}

#[test]
fn a_color_is_removed_reset_and_added() {
    let (_s, mut w) = begun();
    press(&mut w, "Make a Copy");
    let text = |w: &Window| brought(w)[0].1.clone();
    let first = text(&w);
    press(&mut w, "Deep Sea");
    press(&mut w, "Remove Color");
    assert!(
        text(&w).contains("scheme = 2\nremove = true"),
        "{}",
        text(&w)
    );
    press(&mut w, "Reset Color");
    assert_eq!(text(&w), first);
    undo(&mut w);
    assert!(text(&w).contains("remove = true"));
}

#[test]
fn the_looks_of_a_saved_world_are_there_again_and_what_is_looked_at_stays() {
    let (s, mut w) = begun();
    press(&mut w, "Make a Copy");
    let own = clothes(&w, "thing 1");
    let files = brought(&w);
    w.close();
    drop(w);
    // The same person goes on another day.
    let places = crate::land::files::of(&s, &crate::land::dressed::toy());
    let mut w = open(&nothing(), &s, Some(places));
    rest(&mut w);
    assert_eq!((clothes(&w, "thing 1"), brought(&w)), (own, files));
    assert!(w.has("Colors"), "{:?}", w.names());
}

#[test]
fn a_brightness_is_written_once_when_the_pointer_lets_go_and_the_next_color_begins_with_it() {
    let (_s, mut w) = begun();
    press(&mut w, "Make a Copy");
    let first = brought(&w)[0].1.clone();
    let words = w.find("Brightness").expect("its line");
    let at = words.right_center() + vec2(60.0, 0.0);
    w.drag(at, at + vec2(30.0, 0.0));
    rest(&mut w);
    let dyed = brought(&w)[0].1.clone();
    assert!(
        dyed.contains("brightness = ") && dyed.contains("scheme = 1"),
        "{dyed}"
    );
    assert_eq!(acts(&w), 2, "one for the copy and one for the color");
    // The look has the same number as before it was dyed.
    assert!(w.has("Colors"), "{:?}", w.names());
    press(&mut w, "Add Color");
    w.type_text("ash").key(Key::Enter);
    rest(&mut w);
    let more = brought(&w)[0].1.clone();
    assert!(more.contains("scheme = 3"), "{more}");
    undo(&mut w);
    undo(&mut w);
    assert_eq!(brought(&w)[0].1, first);
}

/// Every number the world's own records have with the changes in, by their kinds and names.
fn numbers(w: &Window) -> BTreeMap<(String, String), u32> {
    let room = w.app().room().expect("a world is open");
    let all = room.picture().view().numbers();
    let of = |(kind, all): (String, BTreeMap<String, u32>)| {
        let named = all.into_iter();
        named.map(move |(symbol, id)| ((kind.clone(), symbol), id))
    };
    all.into_iter().flat_map(of).collect()
}

#[test]
fn what_a_color_makes_besides_the_look_has_numbers_that_stay_with_the_next_change() {
    let (_s, mut w) = begun();
    press(&mut w, "Make a Copy");
    let copied = numbers(&w);
    assert_eq!(copied.len(), 1, "{copied:?}");
    let drag = |w: &mut Window, by: f32| {
        let at = w.find("Brightness").expect("its line").right_center() + vec2(60.0, 0.0);
        w.drag(at, at + vec2(by, 0.0));
        rest(w);
    };
    drag(&mut w, 30.0);
    let dyed = numbers(&w);
    let of = |kind: &str| dyed.keys().filter(|k| k.0 == kind).count();
    assert!(of("palette-set") > 0 && of("palette") > 0, "{dyed:?}");
    let mut ids: Vec<_> = dyed.iter().map(|(k, id)| (&k.0, id)).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), dyed.len(), "each has its own: {dyed:?}");
    assert!(copied.iter().all(|(k, id)| dyed.get(k) == Some(id)));
    drag(&mut w, 15.0);
    let more = numbers(&w);
    assert!(
        dyed.iter().all(|(k, id)| more.get(k) == Some(id)),
        "{more:?}"
    );
    undo(&mut w);
    undo(&mut w);
    assert_eq!(numbers(&w), copied);
}

/// A world that brings two looks the game can't have: one like a look there is none of, and one
/// whose file doesn't read.
fn with_faults() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    let forge = "small/patches/2001-01-forge/packs/own/records";
    let lost = "[[clothing]]\nname = \"lost\"\ntitle = \"Lost Coat\"\nlike = 0x10000077\n";
    s.put(&format!("{forge}/lost.toml"), lost);
    s.put(&format!("{forge}/torn.toml"), "[[clothing]]\nname = \n");
    let w = open(&nothing(), &s, Some(places));
    (s, w)
}

#[test]
fn artwork_that_cannot_be_made_is_among_the_problems_and_told_on_its_own_page() {
    let (_s, mut w) = with_faults();
    at(&mut w, FORGED, &Page::Wrong);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(said(&w, "records/lost.toml, line "), "{:?}", w.names());
    assert!(said(&w, "records/torn.toml, line 2"), "{:?}", w.names());
    press(&mut w, "Lost Coat");
    assert!(said(&w, "A look of this world"), "{:?}", w.names());
    assert!(said(&w, "records/lost.toml, line "), "{:?}", w.names());
    // The month before hasn't got them yet.
    at(&mut w, 0, &Page::Wrong);
    assert!(!said(&w, "records/"), "{:?}", w.names());
}

/// Clothes nothing has: other boxes on both bodies, and on a part of the first that has nothing on
/// it otherwise.
const CAPE: DataId = DataId(0x1000_0004);

/// Page of a copy of the axe's look, where there is a cape too.
fn with_cape() -> (Scratch, Window) {
    let s = Scratch::new();
    let _ = world(&s);
    let mut toy = toy();
    let part = |part_num, old| ObjectEffect {
        part_num,
        object_id: BOX,
        texture_effects: vec![TextureEffect {
            old_texture: DataId(old),
            new_texture: DataId(0x0500_0011),
        }],
    };
    let cape = ClothingTable {
        id: CAPE,
        clothing_base_buckets: 11,
        clothing_bases: BTreeMap::from([
            (DUMMY, vec![part(0, 0x0500_0012)]),
            (SPARE, vec![part(0, 0x0500_0013)]),
        ]),
        palette_template_buckets: 11,
        palette_templates: BTreeMap::new(),
    };
    toy.put_portal(CAPE, cape.encode().expect("a small table"));
    // The axe's look dresses the other body as well.
    let cloak = &toy.records()[0][&CLOAK.0];
    let mut cloak = ClothingTable::decode_payload(CLOAK, cloak).expect("the cloak");
    let on = cloak.clothing_bases[&DUMMY].clone();
    cloak.clothing_bases.insert(SPARE, on);
    toy.put_portal(CLOAK, cloak.encode().expect("a small table"));
    let mut w = open(&nothing(), &s, Some(of(&s, &toy)));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    (s, w)
}

/// Chooses the cape's part for the part that is chosen.
fn take(w: &mut Window) {
    press(w, "Choose Part…");
    // It begins at what is there, and what the cape puts there is the next.
    w.key(Key::ArrowRight).key(Key::Enter);
    rest(w);
}

#[test]
fn a_part_is_taken_from_another_look_for_every_body_it_fits_in_one_step() {
    let (_s, mut w) = with_cape();
    let first = brought(&w)[0].1.clone();
    press(&mut w, "Choose Part…");
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 1, "what is there already is no change");
    take(&mut w);
    let text = brought(&w)[0].1.clone();
    for has in ["0x02000006", "0x02000007", "0x05000012", "0x05000013"] {
        assert!(text.contains(has), "{has} in {text}");
    }
    assert_eq!(acts(&w), 2);
    press(&mut w, "Reset Part");
    assert!(
        !brought(&w)[0].1.contains("0x0500001"),
        "{}",
        brought(&w)[0].1
    );
    undo(&mut w);
    undo(&mut w);
    assert_eq!(brought(&w)[0].1, first);
    // Or for the one that is looked at.
    press(&mut w, "Change on all bodies");
    take(&mut w);
    let text = brought(&w)[0].1.clone();
    assert!(
        text.contains("0x05000012") && !text.contains("0x05000013"),
        "{text}"
    );
}

#[test]
fn a_part_is_removed_and_reset() {
    let (_s, mut w) = with_cape();
    press(&mut w, "Part 1");
    press(&mut w, "Remove Part");
    let text = brought(&w)[0].1.clone();
    assert_eq!(text.matches("remove = true").count(), 2, "{text}");
    assert!(!w.has("Remove Part"));
    press(&mut w, "Reset Part");
    assert!(!brought(&w)[0].1.contains("remove"));
    assert!(w.has("Remove Part") && !w.has("Reset Part"));
}

#[test]
fn a_month_is_played_with_a_look_that_is_not_saved() {
    let s = Scratch::new();
    let stage = Arc::new(Stage::default());
    let mut opening = opening_dressed(&s);
    opening.files = Some(world(&s));
    opening.play = plays(&s, &stage);
    let mut w = open_as(opening);
    let hosted = |w: &mut Window| {
        // A game that is there already says it is played until the next one begins.
        let before = w
            .app()
            .room()
            .and_then(|r| r.played())
            .map_or(0, |p| p.turn);
        w.key_with(Modifiers::COMMAND, Key::P);
        w.wait_for("the game", |d| {
            let played = d.room().and_then(|r| r.played());
            played.is_some_and(|p| p.turn > before && p.stage == At::Playing)
        });
        let done = stage.take().into_iter();
        let mut made = done.filter(|d| d.starts_with("host "));
        made.next().expect("it was made ready")
    };
    at(&mut w, FORGED, &Page::Month);
    assert!(!hosted(&mut w).contains("artwork"));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let said = hosted(&mut w);
    let (_, artwork) = said.split_once(", artwork ").expect("the look");
    assert!(artwork.contains("like = 0x10000002"), "{said}");
    assert!(
        artwork.contains("[clothing]") && artwork.contains("short-axe\" = 0x10"),
        "{said}"
    );
}

/// A world that borrows a palette from a month whose files aren't here; `lock` is what its lockfile
/// says of it.
fn with_borrowed(lock: &str) -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    let forge = "small/patches/2001-01-forge/packs/own/records";
    let row = "[[borrowed]]\nname = \"gray\"\nfrom = \"elsewhere\"\nrecords = [0x04000010]\n";
    s.put(&format!("{forge}/gray.toml"), row);
    s.put("small/world.lock", lock);
    let w = open(&nothing(), &s, Some(places));
    (s, w)
}

/// What the lockfile says of it once it was looked up: it is in a file nobody has.
fn borrowed() -> String {
    format!(
        "[palette]\n\"own:gray\" = 0x04003210\n\n[borrowed.\"own:gray\"]\n\
         from = \"elsewhere\"\nnamed = [0x04000010]\n\n\
         [[borrowed.\"own:gray\".file]]\ncapture = \"portal-of-nobody\"\n\
         sha256 = \"{}\"\nrecords = [0x04000010]\n",
        "0".repeat(64)
    )
}

#[test]
fn where_something_borrowed_is_stays_known_while_other_artwork_is_changed() {
    let lock = borrowed();
    let (_s, mut w) = with_borrowed(&lock);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    at(&mut w, FORGED, &Page::Wrong);
    assert!(said(&w, "of-nobody isn't at hand"), "{:?}", w.names());
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    at(&mut w, FORGED, &Page::Wrong);
    assert!(said(&w, "of-nobody isn't at hand"), "{:?}", w.names());
    assert!(!said(&w, "doesn't say yet"), "{:?}", w.names());
}

#[test]
fn something_borrowed_that_was_not_looked_up_keeps_no_other_look_from_its_number() {
    let (_s, mut w) = with_borrowed("");
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let all = numbers(&w);
    assert!(all.keys().any(|k| k.0 == "clothing"), "{all:?}");
}
