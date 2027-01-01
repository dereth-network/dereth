//! The lines of a form: when a value is taken, when it is let go of, and what is said about it.

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::field::{Answer, Field, FormState};
use lyceum_widgets::value::{Real, Whole};
use lyceum_widgets::Chip;

use crate::common::Person;

const CTRL: Modifiers = Modifiers::CTRL;
const KINDS: [&str; 6] = ["Axe", "Bow", "Crossbow", "Dagger", "Mace", "Staff"];
const TRAITS: [(&str, u64); 3] = [("Burns", 1), ("Freezes", 2), ("Two-handed", 12)];

/// What a weapon's form shows, and everything it said.
struct Form {
    state: FormState,
    /// Which weapon it is about.
    weapon: u32,
    name: String,
    damage: i64,
    was: Option<i64>,
    speed: f64,
    limit: Option<i64>,
    sold: bool,
    kind: usize,
    traits: u64,
    words: String,
    log: Vec<String>,
}

impl Form {
    fn new() -> Self {
        Self {
            state: FormState::default(),
            weapon: 1,
            name: "Copper Axe".to_owned(),
            damage: 24,
            was: None,
            speed: 0.5,
            limit: None,
            sold: false,
            kind: 0,
            traits: 1 << 6,
            words: "Worn smooth.".to_owned(),
            log: Vec::new(),
        }
    }

    fn told<T: std::fmt::Debug>(log: &mut Vec<String>, key: &str, a: &Answer<T>) {
        for (happened, what) in [
            (a.emptied, "emptied"),
            (a.put_back, "put back"),
            (a.asked, "asked"),
        ] {
            if happened {
                log.push(format!("{key} {what}"));
            }
        }
        if let Some(value) = &a.set {
            log.push(format!("{key} = {value:?}"));
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let (form, log) = (&mut self.state, &mut self.log);
        form.about(self.weapon);
        let a = Field::new("name", "Name").text(ui, form, &self.name);
        Self::told(log, "name", &a);
        if let Some(name) = a.set {
            self.name = name;
        }
        let mut field = Field::new("damage", "Damage").from(Chip::new("From May 2003"));
        if let Some(was) = self.was {
            field = field.was(was.to_string());
        }
        let a = field.whole(ui, form, self.damage, &Whole::new().within(0..=500));
        Self::told(log, "damage", &a);
        if let Some(damage) = a.set {
            self.was.get_or_insert(self.damage);
            self.damage = damage;
        }
        if a.put_back {
            self.damage = self.was.take().unwrap_or(self.damage);
        }
        let a = Field::new("speed", "Speed").number(ui, form, self.speed, &Real::new().unit("s"));
        Self::told(log, "speed", &a);
        if let Some(speed) = a.set {
            self.speed = speed;
        }
        let a = Field::new("limit", "Limit")
            .optional()
            .nothing("no limit")
            .whole(ui, form, self.limit, &Whole::new());
        Self::told(log, "limit", &a);
        if a.emptied {
            self.limit = None;
        }
        self.limit = a.set.or(self.limit);
        let a = Field::new("sold", "Sold in shops").yes_no(ui, form, self.sold);
        Self::told(log, "sold", &a);
        self.sold = a.set.unwrap_or(self.sold);
        let a = Field::new("kind", "Kind").one_of(ui, form, self.kind, &KINDS);
        Self::told(log, "kind", &a);
        self.kind = a.set.unwrap_or(self.kind);
        let a = Field::new("traits", "Traits").flags(ui, form, self.traits, &TRAITS);
        Self::told(log, "traits", &a);
        self.traits = a.set.unwrap_or(self.traits);
        let a = Field::new("words", "What is read").long_text(ui, form, &self.words);
        Self::told(log, "words", &a);
        if let Some(words) = a.set {
            self.words = words;
        }
        let a = Field::new("number", "Number")
            .locked()
            .whole(ui, form, 30_001, &Whole::new());
        Self::told(log, "number", &a);
    }
}

fn someone() -> Person<Form> {
    Person::new([460.0, 420.0], Form::new(), Form::draw)
}

#[test]
fn a_value_is_taken_with_enter_and_not_before() {
    let mut p = someone();
    p.click("Damage").type_text("31");
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    assert!(p.it.state.is_typing());
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["damage = 31"]);
    // The keyboard stays, and what is typed next takes the value's place.
    p.type_text("32\n");
    assert_eq!(p.it.log, ["damage = 31", "damage = 32"]);
}

#[test]
fn tab_takes_the_value_and_leads_to_the_next_line() {
    let mut p = someone();
    p.click("Name").type_text("Iron Axe\t40\t0.75\t12\t");
    assert_eq!(
        p.it.log,
        [
            "name = \"Iron Axe\"",
            "damage = 40",
            "speed = 0.75",
            "limit = 12"
        ]
    );
    // The next is yes or no: a space changes it. Shift+Tab leads back.
    p.key(Key::Space).key_with(Modifiers::SHIFT, Key::Tab);
    p.type_text("13\n");
    assert_eq!(p.it.log[4..], ["sold = true", "limit = 13"]);
}

#[test]
fn a_press_elsewhere_takes_it_too() {
    let mut p = someone();
    p.click("Damage").type_text("31").click("Speed");
    assert_eq!(p.it.log, ["damage = 31"]);
    p.type_text("2");
    p.click_at(egui::pos2(230.0, 410.0));
    assert_eq!(p.it.log, ["damage = 31", "speed = 2.0"]);
}

#[test]
fn escape_brings_back_what_was_there() {
    let mut p = someone();
    p.click("Damage").type_text("31").key(Key::Escape);
    assert_eq!(p.told("Damage"), ["24"]);
    p.key(Key::Enter);
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    // A second one leaves the line.
    p.key(Key::Escape).type_text("5\n");
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
}

#[test]
fn what_isnt_a_value_stays_and_a_line_says_why() {
    let mut p = someone();
    p.click("Damage").type_text("900\n");
    assert!(p.it.log.is_empty());
    assert!(p.reads("must be from 0 to 500"));
    assert_eq!(p.told("Damage"), ["900"]);
    // Also when the line is left; and it is taken once it is right.
    p.click("Name");
    assert!(p.reads("must be from 0 to 500"));
    p.click("Damage").type_text("90\n");
    assert_eq!(p.it.log, ["damage = 90"]);
    assert!(!p.reads("must be from 0 to 500"));
}

#[test]
fn a_click_chooses_the_text_and_the_next_one_a_place_in_it() {
    let mut p = someone();
    p.click("Name").type_text("Bow\n");
    assert_eq!(p.it.name, "Bow");
    let end = p.all("Name").last().unwrap().right_center();
    p.click("Damage").wait(1.0);
    p.click("Name").wait(1.0);
    p.click_at(end - egui::vec2(20.0, 0.0)).type_text("man\n");
    assert_eq!(p.it.name, "Bowman");
}

#[test]
fn a_changed_value_can_be_put_back() {
    let mut p = someone();
    assert!(!p.sees("Revert"));
    p.click("Damage").type_text("31\n");
    assert!(p.sees("was 24"));
    p.click("Revert");
    assert_eq!(p.it.log, ["damage = 31", "damage put back"]);
    assert_eq!(p.it.damage, 24);
    assert!(!p.sees("Revert") && !p.sees("was 24"));
}

#[test]
fn an_optional_value_can_be_emptied_and_another_cant() {
    let mut p = someone();
    p.click("Limit")
        .type_text("7\n")
        .key(Key::Delete)
        .key(Key::Enter);
    assert_eq!(p.it.log, ["limit = 7", "limit emptied"]);
    p.click("Damage").key(Key::Delete).key(Key::Enter);
    assert_eq!(p.it.log.len(), 2, "an empty damage is no value");
}

#[test]
fn what_is_typed_for_one_thing_never_lands_in_another() {
    let mut p = someone();
    p.click("Damage").type_text("31");
    p.it.weapon = 2;
    p.it.damage = 7;
    p.key(Key::Enter);
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    assert_eq!(p.told("Damage"), ["7"]);
}

#[test]
fn a_value_that_changes_meanwhile_is_shown_unless_something_is_typed() {
    let mut p = someone();
    p.click("Damage");
    p.it.damage = 50;
    p.move_to(egui::pos2(1.0, 1.0));
    assert_eq!(p.told("Damage"), ["50"]);
}

#[test]
fn one_of_many_is_found_by_typing() {
    let mut p = someone();
    p.click("Kind").type_text("bow");
    assert!(p.sees("Crossbow") && p.sees("Bow") && !p.sees("Mace"));
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.log, ["kind = 2"]);
    assert_eq!(p.told("Kind"), ["Crossbow"]);
    // The line has the keyboard again: typing opens it, and Tab takes what was found and goes on.
    p.type_text("mac\t");
    assert_eq!(p.it.log, ["kind = 2", "kind = 4"]);
    p.key(Key::ArrowDown);
    assert!(p.sees("Two-handed"), "the next line opens now");
}

#[test]
fn escape_leaves_the_name_as_it_was_and_a_press_elsewhere_takes_the_one_that_was_typed() {
    let mut p = someone();
    p.click("Kind").type_text("cross").key(Key::Escape);
    p.click("Kind").click("Name");
    assert!(p.it.log.is_empty(), "nothing was typed: {:?}", p.it.log);
    assert_eq!(p.told("Kind"), ["Axe"]);
    p.click("Kind").type_text("cross").click("Name");
    assert_eq!(p.it.log, ["kind = 2"]);
    // What no name has is told.
    assert!(p.it.state.lost().is_empty());
    p.click("Kind").type_text("crossed").click("Name");
    assert_eq!(p.it.log, ["kind = 2"]);
    let lost = p.it.state.lost();
    assert_eq!((&*lost[0].name, &*lost[0].text), ("Kind", "crossed"));
    // Nor does a press say which of several it is.
    p.click("Kind").type_text("bow").click("Name");
    assert_eq!(p.it.log, ["kind = 2"]);
    assert_eq!(&*p.it.state.lost()[0].text, "bow");
    p.click("Kind").type_text("bow").key(Key::Tab);
    assert_eq!(p.it.log, ["kind = 2", "kind = 1"]);
}

#[test]
fn another_click_on_a_value_closes_its_names_and_a_double_click_opens_them() {
    let mut p = someone();
    p.click("Kind").click("Kind");
    assert!(!p.sees("Crossbow"));
    // The line has the keyboard: a letter opens them again, and the others follow it.
    p.type_text("cross\n");
    assert_eq!(p.it.log, ["kind = 2"]);
    p.double_click("Kind").type_text("mac\n");
    assert_eq!(p.it.log[1..], ["kind = 4"]);
    // What was ticked is taken by it.
    p.click("Traits").click("Burns").click("Traits");
    assert_eq!(p.it.log[2..], ["traits = 65"]);
}

#[test]
fn flags_are_taken_together_and_keep_the_bits_without_a_name() {
    let mut p = someone();
    assert_eq!(p.told("Traits"), ["0x40"]);
    p.click("Traits")
        .click("Freezes")
        .click("Two-handed")
        .click("Freezes");
    p.click("Burns");
    assert!(p.ticked("Two-handed") && p.ticked("Burns") && !p.ticked("Freezes"));
    assert!(p.it.log.is_empty(), "nothing before the names are closed");
    p.click("Name");
    assert_eq!(p.it.log, [format!("traits = {}", 64 | 12 | 1)]);
    assert_eq!(p.told("Traits"), ["Burns, Two-handed, 0x40"]);
}

#[test]
fn a_button_takes_the_flags_and_leaves_their_line_the_keyboard() {
    let mut p = someone();
    p.click("Traits").click("Burns").click("From May 2003");
    assert_eq!(p.it.log, ["traits = 65", "damage asked"]);
    assert!(!p.sees("Freezes"), "the names are closed");
    p.key(Key::ArrowDown);
    assert!(
        p.sees("Freezes"),
        "the line has the keyboard and opens them"
    );
}

#[test]
fn a_long_text_has_lines_and_is_taken_with_ctrl_enter() {
    let mut p = someone();
    p.click("What is read").key_with(CTRL, Key::A);
    p.type_text("One.\nTwo.");
    assert!(p.it.log.is_empty());
    p.key_with(CTRL, Key::Enter);
    assert_eq!(p.it.words, "One.\nTwo.");
    p.type_text("Three.").key(Key::Escape).click("Name");
    assert_eq!(p.it.words, "One.\nTwo.");
}

#[test]
fn a_brief_text_is_taken_with_enter_and_shift_enter_begins_a_line() {
    struct Brief(String, FormState, bool);
    let draw = |it: &mut Brief, ui: &mut Ui| {
        let mut field = Field::new("words", "Says").brief();
        if std::mem::take(&mut it.2) {
            // Something is typed in the very frame the keyboard comes.
            field = field.focus();
        }
        if let Some(text) = field.long_text(ui, &mut it.1, &it.0).set {
            it.0 = text;
        }
    };
    let it = Brief("Good day.".to_owned(), FormState::default(), false);
    let mut p = Person::new([400.0, 200.0], it, draw);
    p.it.2 = true;
    let keys = p.strokes(Key::Exclamationmark, Some("!"));
    p.frame(keys);
    p.settle().type_text("!").key(Key::Enter);
    assert_eq!(p.it.0, "Good day.!!");
    p.key_with(Modifiers::SHIFT, Key::Enter).type_text("Bye.\n");
    assert_eq!(p.it.0, "Good day.!!\nBye.");
}

#[test]
fn a_locked_value_can_be_copied_but_not_typed_into() {
    let mut p = someone();
    p.click("Number").type_text("5\n").key_with(CTRL, Key::A);
    p.key_with(CTRL, Key::C);
    assert_eq!(p.copied(), "30001");
    assert!(p.it.log.is_empty());
}

#[test]
fn a_locked_value_says_what_it_was_and_cant_be_put_back() {
    let draw = |log: &mut Vec<String>, ui: &mut Ui| {
        let mut form = FormState::default();
        let field = Field::new("damage", "Damage").was("4").locked();
        let a = field.whole(ui, &mut form, 6, &Whole::new());
        Form::told(log, "damage", &a);
    };
    let mut p = Person::new([460.0, 420.0], Vec::new(), draw);
    assert!(p.sees("was 4") && !p.sees("Revert"));
    p.click("Damage")
        .key_with(CTRL.plus(Modifiers::SHIFT), Key::Backspace);
    assert!(p.it.is_empty(), "{:?}", p.it);
}

#[test]
fn where_a_value_is_from_can_be_asked() {
    let mut p = someone();
    p.click("From May 2003");
    assert_eq!(p.it.log, ["damage asked"]);
}
