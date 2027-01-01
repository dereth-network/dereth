//! The list and the field that finds something in it.

use std::cell::Cell;

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::find::Words;
use lyceum_widgets::list::{finder, Entry, List, ListState};

use crate::common::Person;

/// Creatures by their number, as many as asked for.
struct Creatures {
    rows: usize,
    many: bool,
    /// It is a list of places, and where one is.
    here: Option<Option<usize>>,
    state: ListState,
    typed: String,
    /// How often what was typed changed.
    changed: usize,
    opened: Vec<usize>,
    moved: usize,
    asked: Cell<usize>,
}

impl Creatures {
    fn new(rows: usize) -> Self {
        Self {
            rows,
            many: false,
            here: None,
            state: ListState::default(),
            typed: String::new(),
            changed: 0,
            opened: Vec::new(),
            moved: 0,
            asked: Cell::new(0),
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        self.asked.set(0);
        let field = finder(
            ui,
            "find",
            &mut self.typed,
            "Find a creature",
            &mut self.state,
        );
        self.changed += usize::from(field.changed());
        let words = Words::new(&self.typed);
        let mut list = List::new("creatures", self.rows)
            .two_lines()
            .words(&words)
            .empty("No creature has these letters");
        if self.many {
            list = list.many();
        }
        if let Some(here) = self.here {
            list = list.places(here);
        }
        let answer = list.show(ui, &mut self.state, |row| {
            self.asked.set(self.asked.get() + 1);
            Entry::new(format!("Creature {}", row + 1)).second("A beast of the fen")
        });
        self.opened.extend(answer.opened);
        self.moved += usize::from(answer.moved);
    }
}

fn someone(rows: usize) -> Person<Creatures> {
    Person::new([300.0, 500.0], Creatures::new(rows), Creatures::draw)
}

#[test]
fn only_the_entries_in_view_are_asked_for() {
    let mut p = someone(300_000);
    assert!(
        (10..=14).contains(&p.it.asked.get()),
        "{}",
        p.it.asked.get()
    );
    p.click("Creature 2").key(Key::End);
    assert_eq!(p.it.state.cursor(), 299_999);
    assert!(p.sees("Creature 300000"));
    assert!(p.it.asked.get() <= 14);
    p.wheel(100.0).move_to(egui::pos2(100.0, 200.0));
    assert!(p.it.asked.get() <= 15, "one more for its hint");
}

#[test]
fn keys_walk_and_enter_or_a_double_click_opens() {
    let mut p = someone(50);
    p.click("Creature 2").key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.state.cursor(), 2);
    assert_eq!(p.it.opened, [2]);
    p.double_click("Creature 5");
    assert_eq!(p.it.opened, [2, 4]);
    p.key(Key::Home).key(Key::PageDown);
    assert!((9..13).contains(&p.it.state.cursor()));
}

/// The next stop shows that it has the keyboard: a scroll bar wouldn't.
#[test]
fn tab_leaves_a_list_for_what_comes_after_it() {
    let mut p = someone(300);
    p.click("Creature 2").key(Key::Tab).type_text("7");
    assert_eq!(p.it.typed, "7");
}

#[test]
fn several_are_chosen_only_where_several_can_be() {
    let mut p = someone(50);
    p.click("Creature 2")
        .hold(Modifiers::SHIFT)
        .click("Creature 5");
    assert_eq!(p.it.state.chosen(), [(4, 4)]);

    p.hold(Modifiers::NONE);
    p.it.many = true;
    p.click("Creature 2")
        .hold(Modifiers::SHIFT)
        .click("Creature 4");
    assert_eq!(p.it.state.chosen(), [(1, 3)]);
    p.hold(Modifiers::CTRL).click("Creature 7");
    assert_eq!(p.it.state.chosen(), [(1, 3), (6, 6)]);
    // What is chosen already is taken out again, and the pointer that goes on draws nothing.
    let (from, to) = (p.at("Creature 3"), p.at("Creature 9"));
    p.drag(from, to);
    assert_eq!(p.it.state.chosen(), [(1, 1), (3, 3), (6, 6)]);
    p.key(Key::A);
    assert_eq!(p.it.state.chosen(), [(0, 49)]);
}

#[test]
fn of_places_the_one_where_one_is_is_lit_wherever_the_cursor_is() {
    let lit = |p: &Person<Creatures>| -> Vec<usize> {
        let is = |n: &usize| p.is_lit(&format!("Creature {n}"));
        (1..8).filter(is).collect()
    };
    let mut p = someone(50);
    p.click("Creature 3");
    assert_eq!(lit(&p), [3]);
    p.it.here = Some(Some(4));
    p.click("Creature 2").key(Key::ArrowDown);
    assert_eq!((p.it.state.cursor(), lit(&p)), (2, vec![5]));
    // Where one is may be nowhere in the list.
    p.it.here = Some(None);
    p.frame(Vec::new());
    assert_eq!(lit(&p), [0; 0]);
}

#[test]
fn the_finder_types_and_its_arrows_and_enter_go_to_the_list() {
    let mut p = someone(50);
    p.click("Find a creature").type_text("creature");
    assert_eq!(p.it.typed, "creature");
    p.key(Key::ArrowDown).key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.state.cursor(), 2);
    assert_eq!(p.it.opened, [2]);
    p.type_text(" 3");
    assert_eq!(p.it.typed, "creature 3", "the keyboard never left it");
}

#[test]
fn escape_empties_the_finder_and_then_leaves_it() {
    let mut p = someone(50);
    p.click("Find a creature").type_text("ox");
    assert_eq!(p.it.changed, 2);
    p.key(Key::Escape);
    assert_eq!((p.it.typed.as_str(), p.it.changed), ("", 3));
    p.key(Key::Escape).type_text("a");
    assert_eq!(p.it.typed, "");
    p.click("Find a creature").type_text("a").click("Clear");
    assert_eq!((p.it.typed.as_str(), p.it.changed), ("", 5));
    p.type_text("b");
    assert_eq!(p.it.typed, "b", "the keyboard is in it again");
}

#[test]
fn escape_right_after_the_first_letter_empties_the_finder() {
    let mut p = someone(50);
    p.click("Find a creature");
    p.frame(p.strokes(Key::M, Some("m")));
    assert_eq!(p.it.typed, "m");
    p.frame(p.strokes(Key::Escape, None));
    p.settle();
    assert_eq!(p.it.typed, "");
    p.type_text("ox");
    assert_eq!(p.it.typed, "ox", "the keyboard is in it");
}

#[test]
fn a_list_of_nothing_says_so() {
    let mut p = someone(0);
    p.click_at(egui::pos2(100.0, 200.0));
    p.key(Key::ArrowDown).key(Key::Enter);
    assert!(p.reads("No creature has these letters"));
    assert!(p.it.opened.is_empty());
    assert_eq!(p.it.moved, 0);
    assert!(p.it.state.chosen().is_empty() && !p.it.state.is_chosen(0));
}

#[test]
fn the_empty_room_below_the_entries_is_none_of_them() {
    let mut p = someone(3);
    p.click("Creature 2");
    p.double_click_at(egui::pos2(100.0, 400.0));
    assert!(p.it.opened.is_empty());
    // Nor does a pointer that comes from there choose any.
    p.it.many = true;
    let (from, to) = (egui::pos2(100.0, 400.0), p.at("Creature 1"));
    p.drag(from, to);
    assert_eq!(p.it.state.chosen(), [(1, 1)]);
}
