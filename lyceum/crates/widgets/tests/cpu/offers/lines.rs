//! Several lines to ask for something in: with offers for the part that is typed, and a word on
//! each that can't be read.

use std::cell::RefCell;

use egui::{Key, Ui};
use lyceum_widgets::lines::Lines;
use lyceum_widgets::question::{Offers, QuestionState};
use lyceum_widgets::Offer;

use super::{kinds, CTRL, SHIFT};
use crate::common::Person;

/// A box for lines such as `Kind = Bow`.
struct Window {
    text: String,
    state: QuestionState,
    asked: RefCell<usize>,
    log: Vec<String>,
}

/// A field begins a line, and behind the sign stands a kind of weapon.
fn offers(text: &str, at: usize) -> Offers<'static> {
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let typed = &text[start..at];
    if let Some(sign) = typed.find("= ") {
        let from = start + sign + 2;
        return Offers {
            range: from..at,
            list: kinds(&text[from..at]),
            begun: false,
        };
    }
    let fields = ["Kind", "Material"].into_iter();
    let like = fields.filter(|f| f.to_lowercase().starts_with(&typed.to_lowercase()));
    Offers {
        range: start..at,
        list: like
            .map(|f| Offer::new(f).value(format!("{f} = ")))
            .collect(),
        begun: false,
    }
}

/// The lines that say nothing of a field there is.
fn wrong(text: &str) -> Vec<(usize, &'static str)> {
    let lines = text.lines().enumerate();
    let some = lines.filter(|(_, l)| !l.trim().is_empty());
    let known = |l: &str| ["Kind = ", "Material = "].iter().any(|f| l.starts_with(f));
    let wrong = some.filter(|(_, l)| !known(l));
    wrong.map(|(n, _)| (n, "no field is called so")).collect()
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        let asked = &self.asked;
        let ask = |text: &str, at: usize| {
            *asked.borrow_mut() += 1;
            offers(text, at)
        };
        let wrong = wrong(&self.text);
        let lines = Lines::new("rule").hint("Say what changes");
        let lines = lines.offers(&ask).wrong(&wrong);
        let answer = lines.show(ui, &mut self.text, &mut self.state);
        if answer.asked {
            self.log.push(format!("asked {:?}", self.text));
        }
        if ui.button("Repair").has_focus() {
            self.log.push("repair has it".to_owned());
        }
    }

    fn log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
}

fn someone() -> Person<Window> {
    someone_at("")
}

fn someone_at(text: &str) -> Person<Window> {
    let window = Window {
        text: text.to_owned(),
        state: QuestionState::default(),
        asked: RefCell::default(),
        log: Vec::new(),
    };
    Person::new([700.0, 500.0], window, Window::draw)
}

#[test]
fn enter_begins_the_next_line_and_ctrl_enter_asks() {
    let mut p = someone();
    p.click("Say what changes")
        .type_text("Kind = Bow\nMaterial = Oak\n");
    assert_eq!(p.it.text, "Kind = Bow\nMaterial = Oak\n");
    assert!(p.it.log().is_empty());
    p.key_with(CTRL, Key::Enter);
    assert_eq!(p.it.log(), ["asked \"Kind = Bow\\nMaterial = Oak\\n\""]);
    assert!(p.offers().is_empty());
}

#[test]
fn the_part_that_is_typed_is_offered_in_whichever_line_it_is() {
    let mut p = someone();
    p.click("Say what changes").type_text("k");
    assert_eq!(p.offers(), ["Kind"]);
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.text, "Kind = ");
    assert_eq!(p.offers().len(), 10, "what comes next is offered at once");
    p.type_text("cr").key(Key::ArrowDown).key(Key::Tab);
    assert_eq!(p.it.text, "Kind = Crossbow");
    // Nothing is chosen: Enter is the next line's.
    p.type_text("\nm");
    assert_eq!(p.it.text, "Kind = Crossbow\nm");
    assert_eq!(p.offers(), ["Material"]);
    let below = p.offered()[0].1;
    assert!(below.min.y > p.written(&p.it.text)[0].max.y);
    p.click("Material").type_text("Oak");
    assert_eq!(p.it.text, "Kind = Crossbow\nMaterial = Oak");
}

#[test]
fn an_empty_line_offers_nothing_until_it_is_asked_to() {
    let mut p = someone();
    p.click("Say what changes");
    assert!(p.offers().is_empty());
    p.type_text("Kind = Bow\n");
    assert!(p.offers().is_empty());
    p.key(Key::Enter);
    assert_eq!(p.it.text, "Kind = Bow\n\n", "Enter is a new line's");
    p.key(Key::ArrowDown);
    assert_eq!(p.offers(), ["Kind", "Material"], "from the last line down");
    p.key(Key::Escape);
    assert!(p.offers().is_empty());
    // Elsewhere Down leads on in the text.
    p.key(Key::ArrowUp).key(Key::ArrowUp).key(Key::ArrowDown);
    assert!(p.offers().is_empty());
    p.key_with(CTRL, Key::Space);
    assert_eq!(p.offers(), ["Kind", "Material"]);
    p.key(Key::ArrowDown).key(Key::Enter).type_text("Axe");
    assert_eq!(p.it.text, "Kind = Bow\nKind = Axe\n");
}

#[test]
fn a_line_that_cant_be_read_says_so_where_it_is() {
    let mut p = someone_at("Kind = Bow\nWeigth = 3\nMaterial = Oak\nEdge = 1");
    let why = p.written("no field is called so");
    assert_eq!(why.len(), 2);
    assert!(p.sees("Line 2: no field is called so"));
    assert!(p.sees("Line 4: no field is called so"));
    let text = p.written(&p.it.text)[0];
    assert!(text.y_range().contains(why[0].center().y));
    assert!(why[0].max.y < why[1].min.y);
    // It is gone with what was wrong.
    p.click_at(why[0].right_center() + egui::vec2(20.0, 0.0));
    p.key(Key::Home).key_with(SHIFT, Key::End);
    p.type_text("Kind = Axe");
    assert_eq!(
        p.it.text,
        "Kind = Bow\nKind = Axe\nMaterial = Oak\nEdge = 1"
    );
    assert_eq!(p.written("no field is called so").len(), 1);
}

#[test]
fn many_lines_scroll_and_stay_in_the_box() {
    let mut p = someone();
    p.click("Say what changes");
    let high = |p: &Person<Window>| p.all("Repair")[0].min.y;
    let three = high(&p);
    p.type_text("Kind = Bow\nKind = Bow\nKind = Bow");
    assert_eq!(high(&p), three, "room for three from the first");
    p.type_text("\nKind = Bow");
    let four = high(&p);
    assert!(four > three);
    for _ in 0..20 {
        p.type_text("\nKind = Bow");
    }
    let nine = high(&p);
    assert!((nine - four - 5.0 * (four - three)).abs() < 1.0);
    // The offers stand at the line that is typed, not where it would be without the edge.
    p.type_text("\nm");
    let offer = p.offered()[0].1;
    assert!(offer.min.y > nine - 30.0, "{offer:?} {nine}");
}

#[test]
fn without_a_chosen_one_tab_goes_on_and_escape_leaves() {
    let mut p = someone();
    p.click("Say what changes").type_text("k").key(Key::Tab);
    assert_eq!(p.it.log().last().unwrap(), "repair has it");
    assert_eq!(p.it.text, "k");
    p.key_with(SHIFT, Key::Tab).type_text("i");
    assert_eq!(p.it.text, "ki", "it goes on where the text ends");
    p.key(Key::Escape).key(Key::Escape).type_text("n");
    assert_eq!(p.it.text, "ki", "nobody has the keyboard");
}

#[test]
fn the_program_is_asked_once_for_what_is_typed() {
    let mut p = someone();
    p.click("Say what changes").type_text("ki");
    assert_eq!(p.it.asked.take(), 2);
    p.wait(1.0).key(Key::ArrowDown);
    assert_eq!(p.it.asked.take(), 0);
}
