//! Values that are pictures: in a line of a form, in a cell of a table, before the entry of a list.

use egui::{Key, TextureId, Ui};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::value::Whole;
use lyceum_widgets::{Image, Offer};

use crate::common::Person;

const AXE: TextureId = TextureId::User(1);
/// How the number of it is written.
const NUMBER: &str = "100663296";

#[derive(Default)]
struct Form {
    state: FormState,
    /// What it looks like, where that is known.
    picture: Option<Image>,
    locked: bool,
    asked: usize,
    set: Vec<i64>,
}

impl Form {
    fn draw(&mut self, ui: &mut Ui) {
        let mut field = Field::new("icon", "Icon");
        if let Some(picture) = self.picture {
            field = field.picture(picture).pictures();
        }
        if self.locked {
            field = field.locked();
        }
        let a = field.whole(ui, &mut self.state, 0x0600_0000, &Whole::new());
        self.asked += usize::from(a.pictures);
        self.set.extend(a.set);
    }
}

fn someone(picture: Option<Image>, locked: bool) -> Person<Form> {
    let form = Form {
        picture,
        locked,
        ..Form::default()
    };
    Person::new([460.0, 120.0], form, Form::draw)
}

/// What the picture says it does when it is pressed.
const CHOOSE: &str = "Change Icon";

#[test]
fn a_press_on_a_values_picture_asks_for_others_and_one_beside_it_types() {
    let mut p = someone(Some(AXE.into()), false);
    let [(AXE, place)] = p.pictures[..] else {
        panic!("one picture: {:?}", p.pictures);
    };
    let number = p.written(NUMBER)[0];
    assert!(place.max.x < number.min.x, "it is before the number");
    p.click(CHOOSE);
    assert_eq!(p.it.asked, 1);
    assert!(!p.it.state.is_typing());
    p.click_at(number.center());
    p.key_with(egui::Modifiers::CTRL, Key::A);
    p.type_text("7").key(Key::Enter);
    assert_eq!((p.it.asked, &p.it.set[..]), (1, &[7][..]));
}

#[test]
fn down_asks_for_the_others_too() {
    let mut p = someone(Some(AXE.into()), false);
    p.key(Key::Tab).key(Key::ArrowDown);
    assert_eq!(p.it.asked, 1);
}

#[test]
fn a_picture_that_is_still_to_come_has_its_room() {
    let there = someone(Some(AXE.into()), false);
    let to_come = someone(Some(Image::default()), false);
    assert!(to_come.pictures.is_empty() && to_come.sees(CHOOSE));
    assert_eq!(there.written(NUMBER), to_come.written(NUMBER));
    let without = someone(None, false);
    assert!(without.written(NUMBER)[0].min.x < there.written(NUMBER)[0].min.x);
}

#[test]
fn a_locked_value_is_seen_and_no_other_can_be_chosen() {
    let mut p = someone(Some(AXE.into()), true);
    assert_eq!(p.pictures.len(), 1);
    assert!(!p.sees(CHOOSE));
    p.click_at(p.pictures[0].1.center());
    p.key(Key::ArrowDown);
    assert_eq!(p.it.asked, 0);
}

#[test]
fn one_of_a_few_names_has_its_picture_before_it_and_is_chosen_from_either() {
    #[derive(Default)]
    struct Color {
        state: FormState,
        asked: usize,
        set: Vec<usize>,
    }
    let draw = |c: &mut Color, ui: &mut Ui| {
        let field = Field::new("color", "Color").picture(AXE.into()).pictures();
        let a = field.one_of(ui, &mut c.state, Some(0), &["Gold", "Sea"]);
        c.asked += usize::from(a.pictures);
        c.set.extend(a.set);
    };
    let mut p = Person::new([460.0, 200.0], Color::default(), draw);
    let [(AXE, place)] = p.pictures[..] else {
        panic!("one picture: {:?}", p.pictures);
    };
    assert!(place.max.x < p.written("Gold")[0].min.x);
    p.click("Change Color");
    assert_eq!((p.it.asked, p.it.state.is_typing()), (1, false));
    let name = p.written("Gold")[0].center();
    p.click_at(name);
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!((p.it.asked, &p.it.set[..]), (1, &[1][..]));
}

/// The picture of the second of three things is still to come.
fn image(row: usize) -> Image {
    match row {
        1 => Image::default(),
        _ => Image::from(TextureId::User(row as u64)),
    }
}

fn table(state: &mut TableState, ui: &mut Ui) {
    let columns = [Column::new("name", "Name").width(160.0)];
    Table::new("things", &columns, 3).show(ui, state, |row, _| {
        Cell::new(format!("Thing {row}")).picture(image(row))
    });
}

fn list(state: &mut ListState, ui: &mut Ui) {
    let list = List::new("things", 3).icons();
    list.show(ui, state, |row| {
        Entry::new(format!("Thing {row}")).picture(image(row))
    });
}

/// Both pictures that are there are drawn, each before its text, and the texts are at one line.
fn in_line<T>(p: &Person<T>) {
    let places: Vec<_> = (0..3)
        .map(|row| p.written(&format!("Thing {row}"))[0])
        .collect();
    assert!(places.iter().all(|t| t.min.x == places[0].min.x));
    let drawn: Vec<TextureId> = p.pictures.iter().map(|p| p.0).collect();
    assert_eq!(drawn, [TextureId::User(0), TextureId::User(2)]);
    for ((_, picture), text) in p.pictures.iter().zip([places[0], places[2]]) {
        assert!(picture.max.x < text.min.x);
        assert!(picture.y_range().contains(text.center().y));
    }
}

#[test]
fn the_texts_beside_pictures_begin_at_one_line_whether_these_are_there_or_not() {
    in_line(&Person::new([460.0, 400.0], TableState::default(), table));
    in_line(&Person::new([460.0, 400.0], ListState::default(), list));
}

#[test]
fn what_is_offered_is_seen_before_its_name() {
    // Asked by what is typed for each, of which the second's is still to come.
    fn looks(typed: &str) -> Option<Image> {
        Some(image(typed.parse().ok()?))
    }
    fn offers(_: &str) -> Vec<Offer<'static>> {
        let one = |row: usize| Offer::new(format!("Thing {row}")).value(row.to_string());
        (0..3).map(one).collect()
    }
    let draw = |state: &mut FormState, ui: &mut Ui| {
        let line = Field::new("like", "Copy from");
        drop(line.offers(&offers).offered(&looks).text(ui, state, ""));
    };
    let mut p = Person::new([400.0, 300.0], FormState::default(), draw);
    p.click("Copy from").type_text("t");
    assert_eq!(p.offers(), ["Thing 0", "Thing 1", "Thing 2"]);
    in_line(&p);
}
