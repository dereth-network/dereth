//! Offers for the part of a question that is typed.

use std::cell::RefCell;

use egui::{Key, Ui};
use lyceum_widgets::find::Words;
use lyceum_widgets::question::{Offers, Question, QuestionState};
use lyceum_widgets::Offer;

use super::{kinds, CTRL};
use crate::common::Person;

/// A question of words, the first of a pair before its colon: `kind:Bow changed`.
struct Window {
    text: String,
    state: QuestionState,
    /// Whether the program has offers.
    offers: bool,
    /// What the program was asked for: the text, and where in it.
    asked: RefCell<Vec<(String, usize)>>,
    /// What happened, in order.
    log: Vec<String>,
    /// The program gives the question the keyboard.
    find: bool,
    /// What the offers are made of.
    of: u64,
    /// The first one is chosen, and `gone` is a whole question.
    first: bool,
    /// The program says of what is typed that it says nothing by itself.
    begun: bool,
}

/// What may begin a word, and what may come after `kind:`.
fn offers(text: &str, at: usize) -> Offers<'static> {
    let start = text[..at].rfind(' ').map_or(0, |space| space + 1);
    let end = text[at..].find(' ').map_or(text.len(), |space| at + space);
    let word = &text[start..at];
    if let Some(kind) = word.strip_prefix("kind:") {
        return Offers {
            range: start + 5..end,
            list: kinds(kind),
            begun: false,
        };
    }
    let words = ["kind:", "changed", "gone"];
    let near = Words::new(word).among(words);
    Offers {
        range: start..end,
        list: near.into_iter().map(|i| Offer::new(words[i])).collect(),
        begun: false,
    }
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        let ask = |text: &str, at: usize| {
            self.asked.borrow_mut().push((text.to_owned(), at));
            let mut offers = offers(text, at);
            if self.first {
                offers.list = vec![Offer::new("changed "), Offer::new("gone").whole()];
            }
            offers.begun = self.begun;
            if self.of > 0 {
                offers.list.insert(0, Offer::new("newer"));
            }
            offers
        };
        let mut question = Question::new("find").hint("Find a weapon").of(self.of);
        if self.first {
            question = question.first();
        }
        if self.offers {
            question = question.offers(&ask);
        }
        let answer = question.show(ui, &mut self.text, &mut self.state);
        if answer.response.changed() {
            self.log.push(format!("typed {}", self.text));
        }
        if answer.asked {
            self.log.push(format!("asked {}", self.text));
        }
        if std::mem::take(&mut self.find) {
            answer.response.request_focus();
            ui.ctx().request_repaint();
        }
        if ui.button("Repair").has_focus() {
            self.log.push("repair has it".to_owned());
        }
    }

    /// What happened since the last time.
    fn log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
}

fn someone() -> Person<Window> {
    let window = Window {
        text: String::new(),
        state: QuestionState::default(),
        offers: true,
        asked: RefCell::default(),
        log: Vec::new(),
        find: false,
        of: 0,
        first: false,
        begun: false,
    };
    Person::new([700.0, 500.0], window, Window::draw)
}

#[test]
fn the_chosen_one_takes_the_place_of_its_part_and_what_comes_next_is_offered() {
    let mut p = someone();
    p.click("Find a weapon");
    assert!(p.offers().is_empty(), "nothing is typed");
    p.type_text("ki");
    assert_eq!(p.it.log(), ["typed k", "typed ki"]);
    assert_eq!(p.offers(), ["kind:"]);
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.log(), ["typed kind:"], "it isn't asked yet");
    assert_eq!(p.offers().len(), 10, "all kinds");
    assert_eq!(p.chosen(), None);
    p.type_text("bo").key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(
        p.it.log(),
        ["typed kind:b", "typed kind:bo", "typed kind:Bow"]
    );
    assert!(p.offers().is_empty(), "that part is done");
    p.type_text(" ch").key(Key::ArrowDown).key(Key::Tab);
    assert_eq!(p.it.log().last().unwrap(), "typed kind:Bow changed");
    p.key(Key::Enter);
    assert_eq!(p.it.log(), ["asked kind:Bow changed"]);
}

#[test]
fn a_part_in_the_middle_is_replaced_and_the_typing_goes_on_behind_it() {
    let mut p = someone();
    p.it.text = "kind:Bow changed".to_owned();
    p.click("Find a weapon").key(Key::Home);
    for _ in 0..8 {
        p.key(Key::ArrowRight);
    }
    assert!(p.offers().is_empty(), "walking opens nothing");
    p.key(Key::ArrowDown);
    assert_eq!(p.offers(), ["Bow", "Crossbow"]);
    assert_eq!(p.chosen(), Some("Bow"));
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.text, "kind:Crossbow changed");
    p.type_text("s");
    assert_eq!(p.it.text, "kind:Crossbows changed");
}

#[test]
fn a_click_takes_one_and_the_typing_goes_on() {
    let mut p = someone();
    p.click("Find a weapon").type_text("g").click("changed");
    assert_eq!(p.it.text, "changed");
    p.type_text(" kind:bo").click("Crossbow").type_text("\n");
    assert_eq!(p.it.log().last().unwrap(), "asked changed kind:Crossbow");
}

#[test]
fn a_double_click_takes_one_and_none_of_those_that_come_next() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ki");
    let first = p.at("kind:");
    p.double_click_at(first);
    assert_eq!(p.it.text, "kind:");
    let next = p.offered();
    assert!(next.iter().any(|(_, place, _)| place.contains(first)));
    // A click of its own takes one of those.
    p.click_at(first);
    assert_eq!(p.it.text, "kind:Axe");
}

#[test]
fn keys_that_come_one_right_after_the_other_are_meant_for_what_the_last_one_did() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ki");
    for key in [Key::ArrowDown, Key::Tab] {
        p.frame(p.strokes(key, None));
    }
    p.settle();
    assert_eq!(p.it.text, "kind:");
    p.key_with(CTRL, Key::A).key(Key::Delete);
    p.frame(p.strokes(Key::X, Some("x")));
    p.frame(p.strokes(Key::Escape, None));
    p.settle();
    assert_eq!(p.it.text, "");
    p.type_text("g");
    assert_eq!(p.it.text, "g", "the keyboard is in it");
}

#[test]
fn without_a_chosen_one_enter_asks_and_tab_goes_on() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ch\n");
    assert_eq!(p.it.log().last().unwrap(), "asked ch");
    assert!(p.offers().is_empty(), "it is asked");
    p.type_text("a").key(Key::Tab);
    assert!(p.offers().is_empty());
    assert_eq!(p.it.log().last().unwrap(), "repair has it");
    assert_eq!(p.it.text, "cha");
}

#[test]
fn a_part_that_is_typed_to_its_end_is_asked_as_it_is() {
    let mut p = someone();
    p.click("Find a weapon").type_text("kind:Bow");
    assert_eq!(p.chosen(), Some("Bow"));
    p.key(Key::Enter);
    assert_eq!(p.it.log().last().unwrap(), "asked kind:Bow");
    p.type_text(" gone").key(Key::Tab);
    assert_eq!(p.it.log().last().unwrap(), "repair has it");
}

#[test]
fn escape_closes_the_offers_then_empties_the_question_then_leaves() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ki").key(Key::ArrowDown);
    p.it.log();
    p.key(Key::Escape);
    assert!(p.offers().is_empty());
    assert_eq!(p.it.text, "ki");
    p.key(Key::Escape);
    assert_eq!(p.it.log(), ["typed "]);
    assert!(p.offers().is_empty());
    p.key(Key::Escape).type_text("ki");
    assert!(p.it.log().is_empty(), "nobody has the keyboard");
}

#[test]
fn an_empty_question_offers_what_may_begin_it_when_down_is_pressed() {
    let mut p = someone();
    p.click("Find a weapon").key(Key::ArrowDown);
    assert_eq!(p.offers(), ["kind:", "changed", "gone"]);
    p.key(Key::Escape).type_text("g").click("Clear");
    assert!(p.offers().is_empty());
    p.type_text("g").key(Key::Backspace);
    assert!(p.offers().is_empty());
    assert_eq!(p.it.text, "");
}

#[test]
fn the_program_is_asked_when_the_text_or_the_place_in_it_is_another() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ki");
    let asked = |p: &Person<Window>| p.it.asked.take();
    let ki = |at| ("ki".to_owned(), at);
    assert_eq!(asked(&p), [("k".to_owned(), 1), ki(2)]);
    p.wait(1.0).key(Key::ArrowDown);
    assert!(asked(&p).is_empty());
    p.key(Key::ArrowLeft);
    assert_eq!(asked(&p), [ki(1)]);
    // Closed, they don't open by themselves.
    p.key(Key::Escape).key(Key::ArrowLeft);
    assert!(asked(&p).is_empty());
}

#[test]
fn offers_made_of_something_else_by_now_take_the_place_of_the_old() {
    let mut p = someone();
    p.click("Find a weapon").type_text("g").key(Key::ArrowDown);
    assert_eq!(p.offers(), ["gone", "changed"]);
    p.it.asked.take();
    p.it.of = 1;
    p.frame(Vec::new());
    p.settle();
    assert_eq!(p.it.asked.take(), [("g".to_owned(), 1)]);
    assert_eq!(p.offers(), ["newer", "gone", "changed"]);
    assert_eq!(p.chosen(), Some("gone"), "the one they went to");
    // One that isn't there any more isn't chosen, and closed they stay so.
    p.key(Key::ArrowUp).key(Key::Escape);
    p.it.of = 2;
    p.frame(Vec::new());
    p.settle();
    assert!(p.offers().is_empty() && p.it.asked.take().is_empty());
}

#[test]
fn where_the_first_is_chosen_a_letter_and_enter_are_enough() {
    let mut p = someone();
    p.it.first = true;
    p.click("Find a weapon").key(Key::ArrowDown);
    assert_eq!(p.chosen(), None, "nothing is typed");
    p.type_text("c");
    assert_eq!(p.chosen(), Some("changed "));
    p.key(Key::Enter);
    assert_eq!(
        p.it.log(),
        ["typed c", "typed changed "],
        "more comes after it"
    );
    // A whole one is asked at once, taken with Enter or a click, and not with Tab.
    p.type_text("g").key(Key::ArrowDown).key(Key::Tab);
    assert_eq!(p.it.log(), ["typed changed g", "typed changed gone"]);
    p.key(Key::Enter);
    assert_eq!(p.it.log(), ["asked changed gone"]);
    p.type_text(" g").key(Key::ArrowDown).key(Key::Enter);
    let log = p.it.log();
    assert_eq!(
        log[2..],
        ["typed changed gone gone", "asked changed gone gone"]
    );
    p.type_text(" g").click("gone");
    assert_eq!(p.it.log().last().unwrap(), "asked changed gone gone gone");
}

#[test]
fn what_says_nothing_by_itself_is_the_likeliest_of_what_is_offered() {
    let mut p = someone();
    p.it.find = true;
    p.it.begun = true;
    p.frame(Vec::new());
    p.settle();
    // Nothing is chosen before something is typed.
    p.type_text("kind:").key(Key::Enter);
    assert_eq!(p.it.log().last().unwrap(), "asked kind:");
    p.type_text("bo").key(Key::Tab);
    let taken = p.it.text.clone();
    assert!(taken.len() > "kind:bo".len(), "{taken}");
    assert!(p.it.log().iter().all(|l| !l.starts_with("asked")));
}

#[test]
fn they_stand_below_the_part_they_are_for() {
    let mut p = someone();
    p.click("Find a weapon").type_text("g");
    let first = p.offered()[0].1;
    p.type_text("one kind:b");
    let second = p.offered()[0].1;
    assert!(second.min.x > first.min.x + 40.0, "{first:?}, {second:?}");
    assert_eq!(second.min.y, first.min.y);
}

#[test]
fn who_comes_with_the_keyboard_types_another_question() {
    let mut p = someone();
    p.it.text = "gone".to_owned();
    p.it.find = true;
    p.frame(Vec::new());
    p.settle();
    assert!(p.offers().is_empty());
    p.type_text("changed\n");
    assert_eq!(p.it.log().last().unwrap(), "asked changed");
    // A click is for a place in the one that is there.
    p.click("Repair").wait(1.0).click("Find a weapon");
    p.key(Key::End).type_text(" gone\n");
    assert_eq!(p.it.log().last().unwrap(), "asked changed gone");
    // And so does whoever comes a second time.
    p.click("Repair").wait(1.0);
    p.it.find = true;
    p.frame(Vec::new());
    p.settle();
    p.type_text("new\n");
    assert_eq!(p.it.log().last().unwrap(), "asked new");
}

#[test]
fn a_question_the_program_puts_there_opens_nothing() {
    let mut p = someone();
    p.click("Find a weapon").type_text("ki");
    p.it.text = "gone".to_owned();
    p.frame(Vec::new());
    p.settle();
    assert!(p.offers().is_empty());
}

#[test]
fn a_question_without_offers_is_a_line_of_text() {
    let mut p = someone();
    p.it.offers = false;
    p.click("Find a weapon").type_text("ki").key(Key::ArrowDown);
    p.key(Key::Enter);
    assert_eq!(p.it.log(), ["typed k", "typed ki", "asked ki"]);
    p.key_with(CTRL, Key::A).type_text("g").key(Key::Escape);
    assert_eq!(p.it.log(), ["typed g", "typed "]);
}
