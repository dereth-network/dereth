//! Headings in a list: the cursor passes over them, and they are nothing to press or to choose.

use egui::{vec2, Key, Modifiers, Ui};
use lyceum_widgets::list::{finder, Entry, List, ListState};
use lyceum_widgets::menu;

use crate::common::Person;

/// Entries by their text; the ones that begin with a sharp are headings.
struct Creatures {
    all: Vec<&'static str>,
    many: bool,
    state: ListState,
    typed: String,
    clicked: usize,
    moved: usize,
    opened: Vec<usize>,
}

const KINDS: [&str; 9] = [
    "# Beasts",
    "Ash Hound",
    "Marsh Boar",
    "Bristle Ox",
    "# Birds",
    "# of the coast",
    "Salt Raven",
    "Cave Heron",
    "# Folk",
];

impl Creatures {
    fn draw(&mut self, ui: &mut Ui) {
        finder(ui, "find", &mut self.typed, "Find one", &mut self.state);
        let mut list = List::new("creatures", self.all.len());
        if self.many {
            list = list.many();
        }
        let answer = list.show(ui, &mut self.state, |row| {
            let text = self.all[row];
            match text.strip_prefix("# ") {
                Some(text) => Entry::new(text).note("7").head(),
                None => Entry::new(text),
            }
        });
        self.clicked += usize::from(answer.response.clicked());
        self.moved += usize::from(answer.moved);
        self.opened.extend(answer.opened);
        menu::on(&answer.response, |ui| {
            let _ = ui.button("Take it out");
        });
    }

    fn on(&self) -> &'static str {
        self.all[self.state.cursor()]
    }
}

fn someone_at(all: &[&'static str], high: f32) -> Person<Creatures> {
    let it = Creatures {
        all: all.to_vec(),
        many: false,
        state: ListState::default(),
        typed: String::new(),
        clicked: 0,
        moved: 0,
        opened: Vec::new(),
    };
    Person::new([300.0, high], it, Creatures::draw)
}

fn someone() -> Person<Creatures> {
    someone_at(&KINDS, 400.0)
}

#[test]
fn the_cursor_begins_below_a_heading_and_passes_over_the_others() {
    let mut p = someone();
    assert_eq!(p.it.on(), "Ash Hound");
    p.click("Ash Hound");
    for (key, on) in [
        (Key::ArrowUp, "Ash Hound"),
        (Key::PageDown, "Cave Heron"),
        (Key::ArrowDown, "Cave Heron"),
        (Key::ArrowUp, "Salt Raven"),
        (Key::ArrowUp, "Bristle Ox"),
        (Key::ArrowDown, "Salt Raven"),
        (Key::Home, "Ash Hound"),
        (Key::End, "Cave Heron"),
        (Key::PageUp, "Ash Hound"),
    ] {
        p.key(key);
        assert_eq!(p.it.on(), on, "after {key:?}");
    }
    p.key(Key::Enter);
    assert_eq!(p.it.opened, [1]);
}

#[test]
fn a_press_on_a_heading_does_nothing() {
    let mut p = someone();
    p.click("Marsh Boar");
    let clicked = p.it.clicked;
    p.click("Birds").double_click("Beasts").right_click("Birds");
    assert_eq!((p.it.on(), p.it.clicked), ("Marsh Boar", clicked));
    assert!(p.it.opened.is_empty() && !p.sees("Take it out"));
    // The list still has the keyboard, and so has a text that is being typed.
    p.key(Key::ArrowDown);
    assert_eq!(p.it.on(), "Bristle Ox");
    p.click("Find one").type_text("ox");
    p.click("Birds").type_text("en");
    assert_eq!(p.it.typed, "oxen");
    p.right_click("Salt Raven");
    assert!(p.sees("Take it out"), "an entry has a menu");
}

#[test]
fn a_heading_is_told_as_one_and_not_as_an_entry() {
    let p = someone();
    assert_eq!(p.headings(), ["Beasts", "Birds", "of the coast", "Folk"]);
    assert_eq!(p.written("7").len(), 4);
}

#[test]
fn the_cursor_is_put_beside_a_heading_and_not_on_it() {
    let mut p = someone();
    for (row, on) in [(4, "Salt Raven"), (0, "Ash Hound"), (8, "Cave Heron")] {
        p.it.state.go_to(row);
        p.frame(Vec::new());
        assert_eq!(p.it.on(), on, "put on {row}");
        assert!(p.it.state.is_chosen(p.it.state.cursor()) && !p.it.state.is_chosen(row));
    }
    // Another list: what the cursor was on is a heading now.
    p.click("Ash Hound");
    p.it.all.insert(1, "# of the fen");
    p.frame(Vec::new());
    assert_eq!(p.it.on(), "Ash Hound");
}

#[test]
fn a_list_of_headings_alone_opens_nothing() {
    let mut p = someone_at(&["# Beasts", "# Birds"], 200.0);
    p.click_at(egui::pos2(100.0, 150.0));
    p.double_click_at(egui::pos2(100.0, 150.0));
    for key in [Key::ArrowDown, Key::End, Key::PageUp, Key::Home, Key::Enter] {
        p.key(key);
    }
    p.double_click("Birds");
    assert!(p.it.opened.is_empty() && p.it.moved == 0);
}

#[test]
fn several_are_chosen_over_a_heading() {
    let mut p = someone();
    p.it.many = true;
    p.click("Marsh Boar").hold(Modifiers::SHIFT);
    p.key(Key::ArrowDown).key(Key::ArrowDown);
    assert_eq!(p.it.state.chosen(), [(2, 6)]);
    p.key(Key::ArrowUp);
    assert_eq!(p.it.state.chosen(), [(2, 3)]);
    // A press on a heading draws nothing.
    p.hold(Modifiers::NONE);
    let (from, to) = (p.at("Birds"), p.at("Cave Heron"));
    p.drag(from, to);
    assert_eq!(p.it.state.chosen(), [(2, 3)]);
}

#[test]
fn a_list_starts_at_an_entry_with_its_heading_and_what_follows() {
    let mut all = vec!["Ash Hound"; 20];
    all.extend(["# Birds", "Salt Raven"]);
    all.extend(["Cave Heron"; 20]);
    let mut p = someone_at(&all, 200.0);
    let top = p.at("Ash Hound").y;
    p.it.state.start_at(21);
    p.frame(Vec::new());
    p.settle();
    assert_eq!((p.it.on(), p.at("Birds").y), ("Salt Raven", top));
    assert!(!p.reads("Ash Hound"));
    // The last ones are at the bottom, as there is nothing below them.
    p.it.state.start_at(41);
    p.frame(Vec::new());
    p.settle();
    assert_eq!(p.it.on(), "Cave Heron");
    assert!(p.at("Cave Heron").y < top + 30.0, "the view is full");
}

#[test]
fn the_heading_comes_into_view_with_the_first_entry_below_it() {
    let mut all = vec!["# Beasts", "# of the fen"];
    all.extend(["Ash Hound"; 30]);
    let mut p = someone_at(&all, 200.0);
    p.it.state.go_to(20);
    p.frame(Vec::new());
    p.settle();
    assert!(!p.reads("Beasts"));
    p.it.state.go_to(2);
    p.frame(Vec::new());
    p.settle();
    assert!(p.reads("Beasts") && p.reads("of the fen"));

    // Not by a press: the entry would go from under the pointer.
    p.move_to(egui::pos2(100.0, 100.0)).wheel(-2.0 / 3.0);
    let ash = *p.written("Ash Hound").first().unwrap();
    assert!(!p.reads("of the fen"), "it is scrolled out of view");
    p.double_click_at(ash.left_center() + vec2(5.0, 0.0));
    assert_eq!(p.it.opened, [2]);
}

#[test]
fn what_is_noted_beside_an_entry_or_a_heading_is_read_out_with_it() {
    let p = Person::new([300.0, 400.0], ListState::default(), |state, ui| {
        let _ = List::new("weapons", 3).show(ui, state, |row| match row {
            0 => Entry::new("Maces").note("1,323").head(),
            1 => Entry::new("Thorn Mace").note("Ctrl+M"),
            _ => Entry::new("Ember Mace"),
        });
    });
    assert_eq!(p.told("Maces"), ["1,323"]);
    assert_eq!(p.told("Thorn Mace"), ["Ctrl+M"]);
    assert!(p.told("Ember Mace").is_empty());
}
