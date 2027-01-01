//! The list of commands, and their keys.

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::palette::{Command, Palette, PaletteState, KEYS};

use crate::common::Person;

const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// A window with one field and the commands. What was done is told in order.
#[derive(Default)]
struct Window {
    form: FormState,
    state: PaletteState,
    log: Vec<String>,
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        let a = Field::new("name", "Name").text(ui, &mut self.form, "Axe");
        self.log.extend(a.set.map(|t| format!("name = {t}")));
        let command = Modifiers::COMMAND;
        let commands = [
            Command::new("save", "Keep your changes").keys(command, Key::S),
            Command::new("save-as", "Keep them elsewhere")
                .keys(command | SHIFT, Key::S)
                .also("copy export"),
            Command::new("undo", "Undo").keys(command, Key::Z),
            Command::new("next", "Next Month").group("Month"),
            Command::new("start", "Start the game").keys(Modifiers::NONE, Key::F5),
            Command::new("send", "Send for Review")
                .keys(command, Key::R)
                .not_now("nothing was changed"),
            Command::new("look", "Look for a word").keys(command, Key::G),
            Command::new("look-on", "Look on")
                .keys(command | SHIFT, Key::G)
                .not_now("nothing was looked for"),
        ];
        let ctx = ui.ctx().clone();
        let chosen = Palette::new(&commands).show(&ctx, &mut self.state);
        self.log
            .extend(chosen.map(|i| commands[i].name().to_owned()));
        self.log.extend(self.state.refused());
    }
}

fn someone() -> Person<Window> {
    Person::new([900.0, 600.0], Window::default(), Window::draw)
}

#[test]
fn ctrl_k_opens_it_and_typing_finds_a_command() {
    assert_eq!(KEYS.logical_key, Key::K);
    let mut p = someone();
    p.key_with(CTRL, Key::K);
    assert!(p.it.state.is_open());
    p.type_text("next");
    assert!(p.sees("Next Month") && !p.sees("Keep your changes"));
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["next"]);
    assert!(!p.it.state.is_open());
}

#[test]
fn a_command_is_found_by_other_words_a_person_has_for_it() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).type_text("export");
    assert!(p.sees("Keep them elsewhere") && !p.sees("Keep your changes"));
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["save-as"]);
}

/// What few want is there, but in nobody's way.
#[test]
fn one_that_few_want_is_found_after_the_others_unless_it_is_called_just_so() {
    let chosen = |typed: &str| {
        let mut p = Person::new(
            [900.0, 600.0],
            (PaletteState::default(), None),
            |(state, chosen), ui| {
                let all = [
                    Command::new("a", "Paint").late(),
                    Command::new("b", "Painted lately").also("color"),
                    Command::new("c", "Long tale").also("paint words"),
                    Command::new("d", "Tale").also("paint words color"),
                ];
                *chosen = (Palette::new(&all).show(&ui.ctx().clone(), state)).or(*chosen);
            },
        );
        p.it.0.open();
        p.frame(Vec::new());
        p.settle();
        p.type_text(typed);
        let first = p.sees("Paint");
        p.key(Key::Enter);
        (first, p.it.1)
    };
    assert_eq!(chosen("pain"), (true, Some(1)));
    assert_eq!(chosen("paint"), (true, Some(0)));
    // Of those found by other words the program says which is first.
    assert_eq!(chosen("words"), (false, Some(2)));
    assert_eq!(chosen("color"), (false, Some(1)));
}

/// The list can be of anything else that is chosen by a few letters.
#[test]
fn it_asks_what_the_program_has_it_ask() {
    let mut p = Person::new(
        [900.0, 600.0],
        (PaletteState::default(), None),
        |(state, chosen), ui| {
            let columns = ["Damage", "Speed"].map(|c| Command::new(c, c));
            let list = Palette::new(&columns).asks("Which column?");
            *chosen = list.show(&ui.ctx().clone(), state).or(*chosen);
        },
    );
    p.it.0.open();
    p.frame(Vec::new());
    p.settle();
    assert!(p.sees("Which column?"));
    p.type_text("nothing like it");
    assert!(p.reads("No results"));
    p.key_with(CTRL, Key::A).type_text("sp\n");
    assert_eq!(p.it.1, Some(1));
}

#[test]
fn what_was_done_last_comes_first_the_next_time() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).type_text("game\n");
    p.key_with(CTRL, Key::K).key(Key::Enter);
    assert_eq!(p.it.log, ["start", "start"]);
    let kept = serde_json::to_string(&p.it.state).unwrap();
    let mut p = someone();
    p.it.state = serde_json::from_str(&kept).unwrap();
    p.key_with(CTRL, Key::K).key(Key::Enter);
    assert_eq!(p.it.log, ["start"], "also after the program was closed");
}

#[test]
fn escape_and_a_press_beside_it_close_it() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).type_text("next").key(Key::Escape);
    assert!(!p.it.state.is_open());
    p.key_with(CTRL, Key::K).click_at(egui::pos2(30.0, 500.0));
    assert!(!p.it.state.is_open());
    p.key_with(CTRL, Key::K).key_with(CTRL, Key::K);
    assert!(!p.it.state.is_open());
    assert!(p.it.log.is_empty());
}

#[test]
fn a_press_on_a_command_does_it() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).click("Start the game");
    assert_eq!(p.it.log, ["start"]);
}

#[test]
fn what_cant_be_done_now_isnt() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).type_text("review\n");
    assert!(p.it.log.is_empty());
    assert!(p.it.state.is_open());
    assert!(p.reads("nothing was changed"));
}

#[test]
fn the_keys_of_a_command_do_it_and_the_ones_with_more_keys_go_first() {
    let mut p = someone();
    p.key_with(CTRL, Key::S)
        .key_with(CTRL | SHIFT, Key::S)
        .key(Key::F5);
    assert_eq!(p.it.log, ["save", "save-as", "start"]);
}

#[test]
fn what_is_typed_is_taken_before_a_command_is_done() {
    let mut p = someone();
    p.click("Name").type_text("Bow").key_with(CTRL, Key::S);
    assert_eq!(p.it.log, ["name = Bow", "save"]);
}

#[test]
fn a_text_that_is_typed_keeps_the_keys_it_has_a_use_for() {
    let mut p = someone();
    p.click("Name").type_text("Bow").key_with(CTRL, Key::Z);
    assert!(p.it.log.is_empty(), "undone in the field: {:?}", p.it.log);
    p.key(Key::Escape).key(Key::Escape).key_with(CTRL, Key::Z);
    assert_eq!(p.it.log, ["undo"]);
}

#[test]
fn keys_of_what_cant_be_done_now_say_why_and_do_nothing_else() {
    let mut p = someone();
    p.key_with(CTRL, Key::R);
    assert_eq!(p.it.log, ["Send for Review: nothing was changed"]);
    // Nor do they do what the keys without Shift are for.
    p.it.log.clear();
    p.key_with(CTRL | SHIFT, Key::G);
    assert_eq!(p.it.log, ["Look on: nothing was looked for"]);
    p.it.log.clear();
    p.key_with(CTRL, Key::G);
    assert_eq!(p.it.log, ["look"]);
}
