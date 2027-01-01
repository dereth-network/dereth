//! What is inside of a thing: its lists in its form, and each as a page of its own.

use egui::{Key, Modifiers};
use lyceum_desk::Page;
use lyceum_window::At;

use crate::small::{
    asking, at, inside, list, open, reads, rest, write, Scratch, Window, FORGED, HARVESTED,
};

const CTRL: Modifiers = Modifiers::COMMAND;

/// The window with the smith in its form, in the month at `month`.
fn smith(s: &Scratch, month: usize) -> Window {
    write(s);
    let mut w = open(s);
    at(&mut w, month, &Page::list("smith"));
    w.click("Name, row 1");
    rest(&mut w);
    w
}

#[test]
fn what_a_thing_has_is_shown_before_what_it_does() {
    let s = Scratch::new();
    let w = smith(&s, FORGED);
    let all = [
        "General",
        "Lists",
        "Wares",
        "Long Sword",
        "Talk",
        "Greeted",
        "Other",
    ];
    let places = all.map(|what| w.find(what).map(|r| r.top()));
    assert!(places.iter().all(Option::is_some), "{:?}", w.names());
    assert!(places.is_sorted(), "{places:?}");
}

#[test]
fn a_few_letters_and_enter_add_to_a_list() {
    let s = Scratch::new();
    let mut w = smith(&s, FORGED);
    w.click("Add: type a name");
    w.type_text("broa").key(Key::Enter);
    // The next is typed at once, whether the first is done by then or not.
    w.type_text("sho").key(Key::Enter);
    rest(&mut w);
    // With what the others in it have alike, and without what they differ in.
    assert_eq!(list(&w, "wares", FORGED), "[1,many=5,2,many=1,4,1]");
    assert_eq!(list(&w, "wares", FORGED - 1), "[1,many=5,2,many=1]");
    assert!(w.has("Broad Axe"), "{:?}", w.names());
    w.key(Key::Escape);
    for _ in 0..2 {
        w.key_with(CTRL, Key::Z);
    }
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[1,many=5,2,many=1]");
}

#[test]
fn a_thing_is_given_a_field_it_has_not() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("broad axe"));
    w.click("Name, row 1");
    rest(&mut w);
    for (field, typed, reads_so) in [
        ("Encumbrance Val", "250", "250"),
        ("Long Desc", "It is broad.", "\"It is broad.\""),
        ("Material Bits", "copper", "2"),
    ] {
        // What it reads is typed at once.
        w.click("Add Field").type_text(field).key(Key::Enter);
        w.type_text(typed).key(Key::Enter);
        rest(&mut w);
        let table = if field == "Long Desc" {
            "string"
        } else {
            "int"
        };
        let name = format!("{table}.{}", field.replace(' ', ""));
        let now = reads(&w, "thing 4", &name, FORGED).map(|v| v.to_string());
        assert_eq!(now.as_deref(), Some(reads_so), "{field}");
    }
    // One that is given up is no field of it.
    w.click("Add Field").type_text("Setup").key(Key::Enter);
    w.key(Key::Escape);
    rest(&mut w);
    assert_eq!(reads(&w, "thing 4", "did.Setup", FORGED), None);
}

#[test]
fn a_thing_without_a_list_is_given_one() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("broad axe"));
    w.click("Name, row 1");
    rest(&mut w);
    w.click("Add Field").type_text("wares").key(Key::Enter);
    // Its first entries are typed at once.
    w.type_text("long").key(Key::Enter);
    w.type_text("sho").key(Key::Enter);
    rest(&mut w);
    let wares = reads(&w, "thing 4", "wares", FORGED).map(|v| v.to_string());
    assert_eq!(wares.as_deref(), Some("[{ class = 2 }, { class = 1 }]"));
}

#[test]
fn what_is_no_entry_stays_where_it_was_typed_and_says_why() {
    let s = Scratch::new();
    let mut w = smith(&s, FORGED);
    w.click("Add: type a name");
    w.type_text("bread").key(Key::Enter);
    rest(&mut w);
    let why = |w: &Window| {
        w.names()
            .into_iter()
            .find(|n| n.contains("bread"))
            .unwrap_or_default()
    };
    assert_eq!(why(&w), "There's nothing called bread");
    assert_eq!(list(&w, "wares", FORGED), "[1,many=5,2,many=1]");
}

#[test]
fn an_entry_is_changed_part_by_part_and_put_back() {
    let s = Scratch::new();
    let mut w = smith(&s, HARVESTED);
    w.click("Short Axe").key(Key::Enter);
    // The keyboard is in what the entry is about; the next part is how many.
    w.key(Key::Tab).key_with(CTRL, Key::A);
    w.type_text("12").key(Key::Enter);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=12,2,many=1]");
    assert_eq!(list(&w, "wares", HARVESTED - 1), "[1,many=5,2,many=1]");
    // Its line says so, and the part tells what it was.
    assert!(w.has("many 12, Changed this month"), "{:?}", w.names());
    // After the one for the list that for the part.
    assert!(w.has("was 5"));
    w.click(At::nth("Revert", 1));
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2,many=1]");
}

#[test]
fn what_is_taken_out_stays_to_be_put_back() {
    let s = Scratch::new();
    let mut w = smith(&s, HARVESTED);
    w.click("Short Axe").key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[2,many=1]");
    // The cursor is on the next: another press takes that too, and nothing is left of the list.
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "");
    assert!(w.has("Short Axe") && w.has("Long Sword"));
    // The first line of it.
    w.click(At::nth("Restore", 0));
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5]");
}

#[test]
fn lines_are_moved_doubled_copied_and_pasted() {
    let s = Scratch::new();
    let mut w = smith(&s, FORGED);
    w.click("Short Axe")
        .key_with(Modifiers::ALT, Key::ArrowDown);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[2,many=1,1,many=5]");
    w.key_with(CTRL, Key::D);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[2,many=1,1,many=5,1,many=5]");
    w.click("Long Sword").key_with(CTRL, Key::C);
    let copied = w.copied().to_owned();
    assert_eq!(copied, "[\n  { class = 2, many = 1 },\n]\n");
    w.key(Key::End).paste(&copied);
    rest(&mut w);
    let now = "[2,many=1,1,many=5,1,many=5,2,many=1]";
    assert_eq!(list(&w, "wares", FORGED), now);
    // What a person wrote elsewhere, a line for each; and what is no entry of this list.
    w.paste("broad axe\nshort axe, many 3");
    rest(&mut w);
    let now = "[2,many=1,1,many=5,1,many=5,2,many=1,4,1,many=3]";
    assert_eq!(list(&w, "wares", FORGED), now);
    w.paste("[{ deed = \"Say\" }]");
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), now);
    assert!(w.has("There's no field called deed"), "{:?}", w.names());
}

#[test]
fn a_talk_is_written_with_the_keyboard() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    inside(&mut w, FORGED, "thing 3", "talk");
    assert!(w.has("Given Short Axe") && w.has("Give Long Sword"));
    // The page that is opened has the keyboard. After what it says when it is greeted:
    w.key(Key::End).key(Key::Insert);
    w.type_text("say Mind the anvil, it is hot.")
        .key(Key::Enter);
    w.type_text("turn ar").key(Key::Enter);
    // Nothing more: what else happens, and what it does then.
    w.key(Key::Enter).type_text("alo").key(Key::Enter);
    w.type_text("say Where was I?").key(Key::Enter);
    rest(&mut w);
    let talk = list(&w, "talk", FORGED);
    let (_, new) = talk.split_once("words=Goodday.,").unwrap();
    assert_eq!(
        new,
        "deed=Say,words=Mindtheanvil,itishot.,deed=TurnAround],when=Greeted,\
         does=[deed=Say,words=WherewasI?],when=Alone]"
    );
    // The whole of it goes where its heading goes.
    w.key(Key::Enter).key(Key::Enter);
    w.click("Alone").key_with(Modifiers::ALT, Key::ArrowUp);
    rest(&mut w);
    let whens = |w: &Window| -> Vec<String> {
        let talk = reads(w, "thing 3", "talk", FORGED).unwrap();
        let all = talk.as_array().unwrap().iter();
        all.map(|e| e["when"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(whens(&w), ["Given", "Alone", "Greeted"]);
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!(whens(&w), ["Given", "Greeted"]);
}

#[test]
fn a_question_leads_to_each_set_that_answers_it() {
    let s = Scratch::new();
    write(&s);
    asking(&s);
    let mut w = open(&s);
    let talk = |w: &Window| {
        let talk = reads(w, "thing 5", "talk", FORGED).unwrap();
        talk.to_string()
    };
    inside(&mut w, FORGED, "thing 5", "talk");
    // Two answer the first, one of them in small letters: which, is asked.
    w.click("Ask Pass").key(Key::Escape);
    w.key_with(CTRL, Key::Enter);
    assert!(w.has("Yes Pass") && w.has("No pass"), "{:?}", w.names());
    w.key(Key::ArrowDown).key(Key::Enter);
    // The person is on that set now: its line is the next.
    w.key(Key::ArrowDown).key(Key::Delete);
    rest(&mut w);
    let now = talk(&w);
    assert!(!now.contains("Halt!") && now.contains("Go on."), "{now}");
    // What a line is about comes before the sets that another part of it leads to.
    w.click("Give Short Axe").key(Key::Escape);
    w.key_with(CTRL, Key::Enter);
    assert!(w.has("Yes Pass"), "{:?}", w.names());
    w.key(Key::Enter);
    rest(&mut w);
    assert!(
        w.has("Int: Damage"),
        "the axe is in the form: {:?}",
        w.names()
    );
    // One set answers the other question, and it leads there at once.
    w.click("Ask Toll").key(Key::Escape);
    w.key_with(CTRL, Key::Enter).key(Key::ArrowDown);
    w.key(Key::Delete);
    rest(&mut w);
    let now = talk(&w);
    assert!(!now.contains("PASS") && now.contains("Go on."), "{now}");
}

#[test]
fn a_new_set_typed_in_the_form_is_gone_on_with_in_its_page() {
    let s = Scratch::new();
    let mut w = smith(&s, FORGED);
    w.click("Add: Given, Greeted…");
    w.type_text("alone").key(Key::Enter);
    rest(&mut w);
    // The keyboard is where its lines are typed.
    w.type_text("give long").key(Key::Enter);
    rest(&mut w);
    let talk = list(&w, "talk", FORGED);
    assert!(talk.ends_with("does=[2,deed=Give],when=Alone]"), "{talk}");
}

#[test]
fn a_thing_that_is_not_there_yet_is_only_looked_at() {
    let s = Scratch::new();
    let mut w = smith(&s, FORGED);
    // It is taken out a month before the one it is looked at in.
    w.key_with(CTRL, Key::Delete);
    rest(&mut w);
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(HARVESTED);
    rest(&mut w);
    assert!(w.has("Short Axe") && !w.has("Add: type a name"));
    w.click("Short Axe").key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED - 1), "[1,many=5,2,many=1]");
    assert_eq!(list(&w, "wares", HARVESTED), "");
}
