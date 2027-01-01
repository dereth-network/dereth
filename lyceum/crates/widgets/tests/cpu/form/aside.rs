//! What is said under a value, and what can be pressed there.

use egui::Ui;
use lyceum_widgets::aside;
use lyceum_widgets::field::{Field, FormState};

use crate::common::Person;

#[derive(Default)]
struct Form {
    state: FormState,
    words: String,
    pressed: usize,
}

impl Form {
    fn draw(&mut self, ui: &mut Ui) {
        Field::new("cell", "Cell").text(ui, &mut self.state, "0x10100001");
        let pressed = aside(ui, &self.state, &self.words, "Show on Map");
        self.pressed += usize::from(pressed);
    }
}

fn someone(words: &str) -> Person<Form> {
    let form = Form {
        words: words.to_owned(),
        ..Form::default()
    };
    Person::new([460.0, 120.0], form, Form::draw)
}

#[test]
fn it_begins_under_the_value_and_is_pressed() {
    let mut p = someone("Oak Hill");
    let (value, words) = (p.written("0x10100001")[0], p.written("Oak Hill")[0]);
    assert!((value.min.x - words.min.x).abs() < 1.0 && value.max.y <= words.min.y);
    let link = p.written("Show on Map")[0];
    p.click_at(words.center());
    assert_eq!(p.it.pressed, 0, "the words are only read");
    p.click_at(link.center());
    assert_eq!(p.it.pressed, 1);
}

#[test]
fn what_is_pressed_is_whole_however_long_the_words_are() {
    let long = "The Hall of the Seventeen Kings of the Northern Mountains, 72.8N, 73.3W";
    let mut p = someone(long);
    let link = p.written("Show on Map")[0];
    assert!(link.max.x <= 460.0, "{link:?}");
    p.click_at(link.center());
    assert_eq!(p.it.pressed, 1);
    // Without words it is where they would be.
    let p = someone("");
    let (value, link) = (p.written("0x10100001")[0], p.written("Show on Map")[0]);
    assert!((value.min.x - link.min.x).abs() < 1.0);
}
