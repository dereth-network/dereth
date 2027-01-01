//! Offers under a line of a form, and the line that names another thing.

use std::cell::RefCell;

use egui::{pos2, vec2, Key, Pos2, Rect, Ui, UiBuilder};
use lyceum_widgets::field::{Answer, Field, FormState};
use lyceum_widgets::value::Whole;

use super::{creatures, kinds, CTRL, KINDS};
use crate::common::Person;

/// A weapon's form: its kind, its damage, the number of the creature it was made for, and the name
/// of the one that carries it.
struct Form {
    state: FormState,
    /// Where in the window the form begins.
    top: f32,
    kind: String,
    damage: i64,
    made_for: i64,
    carrier: String,
    /// The carrier can only be read.
    locked: bool,
    /// The texts the program was asked for.
    asked: RefCell<Vec<String>>,
    log: Vec<String>,
}

impl Form {
    fn told<T: std::fmt::Debug>(&mut self, key: &str, answer: &Answer<T>) {
        if let Some(value) = &answer.set {
            self.log.push(format!("{key} = {value:?}"));
        }
        if answer.go {
            self.log.push(format!("to {}", self.carrier));
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let room = Rect::from_min_size(pos2(0.0, self.top), vec2(600.0, 200.0));
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(room));
        let mut form = std::mem::take(&mut self.state);
        let form = &mut form;

        let ask = |typed: &str| {
            self.asked.borrow_mut().push(typed.to_owned());
            kinds(typed)
        };
        let check = |typed: &str| {
            if KINDS.contains(&typed) {
                Ok(())
            } else {
                Err("no kind is called that".to_owned())
            }
        };
        let kind = Field::new("kind", "Kind").offers(&ask).check(&check);
        let kind = kind.text(ui, form, &self.kind);
        self.told("kind", &kind);
        self.kind = kind.set.unwrap_or(std::mem::take(&mut self.kind));

        let damage = Field::new("damage", "Damage").whole(ui, form, self.damage, &Whole::new());
        self.told("damage", &damage);
        self.damage = damage.set.unwrap_or(self.damage);

        let made = Field::new("made", "Made for").offers(&creatures);
        let made = made.whole(ui, form, self.made_for, &Whole::new());
        self.told("made for", &made);
        self.made_for = made.set.unwrap_or(self.made_for);

        let mut carrier = Field::new("carrier", "Carried by").offers(&creatures);
        if self.locked {
            carrier = carrier.locked();
        }
        let carrier = carrier.thing(ui, form, &self.carrier);
        self.told("carrier", &carrier);
        self.carrier = carrier.set.unwrap_or(std::mem::take(&mut self.carrier));
        self.state = std::mem::take(form);
    }

    /// The texts the program was asked for since the last time.
    fn asked(&mut self) -> Vec<String> {
        self.asked.take()
    }
}

/// Where a line's name is: beside what is offered for another.
fn name_of(p: &Person<Form>, line: &str) -> Pos2 {
    pos2(30.0, p.at(line).y)
}

fn someone_at(top: f32) -> Person<Form> {
    let form = Form {
        state: FormState::default(),
        top,
        kind: "Axe".to_owned(),
        damage: 12,
        made_for: 273,
        carrier: "Fen Hag".to_owned(),
        locked: false,
        asked: RefCell::default(),
        log: Vec::new(),
    };
    Person::new([600.0, 500.0], form, Form::draw)
}

fn someone() -> Person<Form> {
    someone_at(0.0)
}

#[test]
fn a_line_that_is_come_to_offers_nothing_before_something_is_typed() {
    let mut p = someone();
    p.click("Kind").wait(1.0);
    assert!(p.it.asked().is_empty() && p.offers().is_empty());
    assert!(!p.it.state.is_typing());
    p.type_text("bo");
    assert_eq!(p.it.asked(), ["b", "bo"]);
    assert_eq!(p.offers(), ["Bow", "Crossbow"]);
    assert_eq!(p.chosen(), Some("Bow"), "the text itself is no value");
    p.wait(1.0).key(Key::ArrowDown);
    assert!(p.it.asked().is_empty(), "the text is the same");
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["kind = \"Crossbow\""]);
    assert!(p.offers().is_empty());
    assert_eq!(p.told("Kind"), ["Crossbow"]);
}

#[test]
fn the_first_is_taken_for_a_text_that_is_no_value() {
    for leave in [Key::Enter, Key::Tab] {
        let mut p = someone();
        p.click("Kind").type_text("bo").key(leave);
        assert_eq!(p.it.log, ["kind = \"Bow\""], "{leave:?}");
    }
    // After a press elsewhere the only one is, and of several none that wasn't gone to.
    let mut p = someone();
    p.click("Kind").type_text("cro");
    p.click_at(name_of(&p, "Damage"));
    assert_eq!(p.it.log, ["kind = \"Crossbow\""]);
    p.click("Kind").type_text("bo");
    p.click_at(name_of(&p, "Damage"));
    assert_eq!(p.it.log.len(), 1);
    assert_eq!(p.told("Kind"), ["bo"]);
    assert!(p.reads("no kind is called that"));
}

#[test]
fn what_was_typed_and_cant_be_taken_is_told_when_it_is_let_go_of() {
    let mut p = someone();
    p.click("Kind").type_text("bludgeon").click("Damage");
    // It stays where it was typed, with what is wrong with it.
    assert!(p.it.log.is_empty() && p.reads("no kind is called that"));
    assert!(p.it.state.lost().is_empty());
    // The form is of another weapon.
    p.it.state.about(2);
    let lost = p.it.state.lost();
    let [lost] = &lost[..] else {
        panic!("{lost:?}")
    };
    assert_eq!((&*lost.name, &*lost.text), ("Kind", "bludgeon"));
    assert_eq!(lost.why.as_deref(), Some("no kind is called that"));
    assert!(p.it.state.lost().is_empty(), "it is told once");
}

#[test]
fn down_opens_everything_with_the_value_chosen() {
    let mut p = someone();
    p.click("Kind").key(Key::ArrowDown);
    assert_eq!(p.it.asked(), [""]);
    assert_eq!(p.offers(), KINDS[..10]);
    assert_eq!(p.chosen(), Some("Axe"));
    assert!(p.it.state.is_typing(), "the person is choosing");
    p.key(Key::Enter);
    assert!(p.it.log.is_empty(), "it is the same");
    assert!(p.offers().is_empty());
    p.key(Key::ArrowDown).key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.log, ["kind = \"Bow\""]);
    // What is typed already is what it opens for.
    p.type_text("ha").key(Key::Escape).key(Key::ArrowDown);
    assert_eq!(p.offers(), ["Hammer", "Halberd"]);
}

#[test]
fn tab_takes_the_chosen_one_and_leads_to_the_next_line() {
    let mut p = someone();
    p.click("Kind").type_text("bo").key(Key::ArrowDown);
    p.key(Key::Tab).type_text("7\n");
    assert_eq!(p.it.log, ["kind = \"Crossbow\"", "damage = 7"]);
}

#[test]
fn a_press_elsewhere_takes_the_chosen_one() {
    let mut p = someone();
    p.click("Kind").type_text("bo").key(Key::ArrowDown);
    p.click_at(name_of(&p, "Damage")).type_text("7\n");
    assert_eq!(p.it.log, ["kind = \"Crossbow\"", "damage = 7"]);
}

#[test]
fn a_click_takes_one_and_the_line_keeps_the_keyboard() {
    let mut p = someone();
    p.click("Kind").type_text("bo").click("Crossbow");
    assert_eq!(p.it.log, ["kind = \"Crossbow\""]);
    assert!(p.offers().is_empty());
    p.type_text("Mace\n");
    assert_eq!(p.it.log[1..], ["kind = \"Mace\""]);
}

#[test]
fn escape_closes_the_offers_then_brings_back_the_value_then_leaves() {
    let mut p = someone();
    p.click("Kind").type_text("bo").key(Key::ArrowDown);
    p.key(Key::Escape);
    assert!(p.offers().is_empty());
    assert_eq!(p.told("Kind"), ["bo"]);
    p.key(Key::Escape);
    assert_eq!(p.told("Kind"), ["Axe"]);
    p.key(Key::Escape).type_text("Mace\n");
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
}

#[test]
fn a_number_is_taken_for_a_name_and_one_typed_to_its_end_stays() {
    let mut p = someone();
    p.click("Made for").type_text("44\n");
    assert_eq!(p.it.log, ["made for = 44"]);
    p.type_text("moth").key(Key::Enter);
    assert_eq!(p.it.log[1..], ["made for = 440"]);
    p.type_text("4\n");
    assert_eq!(p.it.log[2..], ["made for = 4"], "not one that begins so");
    p.type_text("Fen Hag\n");
    assert_eq!(p.it.log[3..], ["made for = 273"]);
}

#[test]
fn a_text_that_can_t_be_the_value_stays_and_says_why() {
    let mut p = someone();
    p.click("Kind").type_text("bo").key(Key::ArrowUp);
    p.key(Key::Enter);
    assert!(p.it.log.is_empty());
    assert_eq!(p.told("Kind"), ["bo"]);
    assert_eq!(p.offers(), ["Bow", "Crossbow"], "one of these, maybe");
    let said = p.written("no kind is called that");
    assert!(said.iter().any(|r| r.max.y <= p.offered()[0].1.min.y));
    // It stays when the keyboard goes, and the offers don't.
    p.click_at(name_of(&p, "Damage"));
    assert!(p.reads("no kind is called that") && p.offers().is_empty());
    p.click("Kind").type_text("Bow\n");
    assert_eq!(p.it.log, ["kind = \"Bow\""]);
    assert!(!p.reads("no kind is called that"));
}

#[test]
fn an_arrow_leads_to_the_thing_and_so_does_ctrl_enter() {
    let mut p = someone();
    p.click("Go to Fen Hag");
    assert_eq!(p.it.log, ["to Fen Hag"]);
    p.click("Carried by").key_with(CTRL, Key::Enter);
    assert_eq!(p.it.log[1..], ["to Fen Hag"]);
    // What is typed is taken first, and then leads somewhere else.
    p.type_text("moth").key(Key::ArrowDown);
    p.key_with(CTRL, Key::Enter);
    assert_eq!(p.it.log[2..], ["carrier = \"440\""]);
    p.key_with(CTRL, Key::Enter).click("Go to 440");
    assert_eq!(p.it.log[3..], ["to 440", "to 440"]);
}

#[test]
fn the_arrow_takes_what_is_typed_before_it_leads_there() {
    let mut p = someone();
    p.click("Carried by").type_text("Ash Wolf");
    p.click("Go to Fen Hag");
    assert_eq!(p.it.log, ["carrier = \"Ash Wolf\"", "to Ash Wolf"]);
}

#[test]
fn a_locked_line_leads_to_its_thing_and_offers_nothing() {
    let mut p = someone();
    p.it.locked = true;
    p.settle();
    p.click("Go to Fen Hag");
    let name = p.at("Fen Hag");
    p.click_at(name - vec2(60.0, 0.0))
        .key_with(CTRL, Key::Enter);
    assert_eq!(p.it.log, ["to Fen Hag", "to Fen Hag"]);
    p.key(Key::ArrowDown).type_text("moth\n");
    assert!(p.offers().is_empty());
    assert_eq!(p.it.log.len(), 2);
}

#[test]
fn a_line_without_a_name_leads_nowhere() {
    let mut p = someone();
    p.it.carrier.clear();
    p.frame(Vec::new());
    p.settle();
    assert!(!p.sees("Go to "));
    p.click("Carried by").key_with(CTRL, Key::Enter);
    assert!(p.it.log.is_empty());
}

#[test]
fn the_list_is_as_wide_as_the_value_and_never_over_it() {
    for top in [0.0, 380.0] {
        let mut p = someone_at(top);
        p.click("Kind").key(Key::ArrowDown);
        let places = p.offered().into_iter().map(|(_, place, _)| place);
        let list = places.reduce(Rect::union).unwrap();
        let value = *p.all("Kind").last().unwrap();
        assert_eq!(list.max.y < value.min.y, top > 0.0, "{list:?} at {value:?}");
        assert!(list.min.y > value.max.y || list.max.y < value.min.y);
        // Around them are the list's edge and at their right its scroll bar.
        let sides = [list.min.x - value.min.x, value.max.x - list.max.x];
        assert_eq!(sides, [6.0, 18.0]);
        assert!(list.min.y > 0.0 && list.max.y < 500.0, "{list:?}");
    }
}

#[test]
fn a_value_the_program_changes_is_no_text_to_offer_for() {
    let mut p = someone();
    p.click("Kind");
    p.it.kind = "Mace".to_owned();
    p.frame(Vec::new());
    p.settle();
    assert_eq!(p.told("Kind"), ["Mace"]);
    assert!(p.it.asked().is_empty() && p.offers().is_empty());
}
