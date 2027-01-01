//! Pictures to choose from.

use std::cell::Cell;

use egui::{pos2, Key, Modifiers, TextureId, Ui};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::sheet::{Group, Pictured, Sheet, SheetState};
use lyceum_widgets::Image;

use crate::common::Person;

const CTRL: Modifiers = Modifiers::CTRL;

/// A window with a field, and the sheet over it: 20 pictures of axes, and others.
struct Window {
    form: FormState,
    state: SheetState,
    others: usize,
    now: Option<usize>,
    /// The pictures are large ones.
    large: bool,
    /// What is typed isn't looked for yet.
    busy: bool,
    /// There is a link to others.
    more: bool,
    log: Vec<String>,
    asked: Cell<usize>,
}

impl Window {
    /// Which pictures are found: letters leave the axes alone, and an x nothing.
    fn count(&self) -> [usize; 2] {
        match self.state.typed() {
            "" => [20, self.others],
            "x" => [0, 0],
            _ => [20, 0],
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        self.asked.set(0);
        let a = Field::new("name", "Name").text(ui, &mut self.form, "Axe");
        self.log.extend(a.set.map(|t| format!("name = {t}")));
        let [axes, others] = self.count();
        let groups = [
            Group::new("On axes", axes),
            Group::new("On others", others),
            Group::new("On nothing", 0),
        ];
        let mut sheet = Sheet::new(&groups);
        if self.large {
            sheet = sheet.large();
        }
        let sheet = sheet
            .asks("Select an icon")
            .empty("There is none")
            .now(self.now)
            .busy(self.busy)
            .more(self.more.then_some("From elsewhere…"));
        let ctx = ui.ctx().clone();
        let chosen = sheet.show(&ctx, &mut self.state, |i| {
            self.asked.set(self.asked.get() + 1);
            Pictured {
                image: Image::from(TextureId::User(i as u64)),
                name: format!("Picture {i}").into(),
                note: format!("number {i}").into(),
            }
        });
        self.log.extend(chosen.map(|i| format!("chosen {i}")));
        if self.state.takes_more() {
            self.log.push("more".to_owned());
        }
    }
}

/// Someone who typed in the field and opened the sheet from there.
fn someone(others: usize, now: Option<usize>) -> Person<Window> {
    someone_with(others, now, false)
}

fn someone_with(others: usize, now: Option<usize>, large: bool) -> Person<Window> {
    let window = Window {
        form: FormState::default(),
        state: SheetState::default(),
        others,
        now,
        large,
        busy: false,
        more: false,
        log: Vec::new(),
        asked: Cell::new(0),
    };
    let mut p = Person::new([900.0, 700.0], window, Window::draw);
    p.click("Name");
    p.it.state.open();
    p.frame(Vec::new());
    p.settle();
    p
}

#[test]
fn only_the_pictures_in_view_are_asked_for() {
    let mut p = someone(100_000, None);
    // Fourteen side by side and at most ten rows of them, and the one that is told of.
    assert!(
        (100..=141).contains(&p.it.asked.get()),
        "{}",
        p.it.asked.get()
    );
    assert_eq!(p.pictures.len(), p.it.asked.get() - 1);
    p.key_with(CTRL, Key::End);
    assert_eq!(p.chosen(), Some("Picture 100019"));
    assert!(p.it.asked.get() <= 155, "{}", p.it.asked.get());
}

#[test]
fn a_link_to_others_closes_the_sheet_and_says_so_once() {
    let mut p = someone(3, None);
    p.it.more = true;
    p.frame(Vec::new());
    p.click("From elsewhere…");
    p.settle();
    assert!(!p.it.state.is_open());
    assert_eq!(p.it.log, ["more"]);
}

#[test]
fn arrows_go_from_picture_to_picture_over_the_titles_and_enter_takes_one() {
    let mut p = someone(30, None);
    assert!(p.reads("On axes") && p.reads("On others") && !p.reads("On nothing"));
    assert_eq!(p.chosen(), Some("Picture 0"));
    assert!(
        p.reads("Picture 0") && p.reads("number 0"),
        "it is told of below"
    );
    p.key(Key::ArrowRight).key(Key::ArrowRight);
    assert_eq!(p.chosen(), Some("Picture 2"));
    // The axes have a row of 14 and one of 6; then come the others.
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Picture 16"));
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Picture 22"));
    p.key(Key::ArrowUp).key(Key::ArrowUp);
    assert_eq!(p.chosen(), Some("Picture 2"));
    p.key(Key::ArrowUp).key(Key::ArrowLeft);
    assert_eq!(
        p.chosen(),
        Some("Picture 1"),
        "there is nothing above the first row"
    );
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["chosen 1"]);
    assert!(!p.it.state.is_open());
}

#[test]
fn large_pictures_stand_in_wider_rows_that_the_keys_and_the_pointer_follow() {
    let small = someone(30, None);
    let mut p = someone_with(30, None, true);
    let side = |p: &Person<Window>| p.pictures[0].1.width();
    assert!(side(&p) > side(&small) * 2.0);
    // Seven side by side: the axes have three rows of them, the last with six.
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Picture 7"));
    p.key(Key::ArrowDown).key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Picture 20"), "the first of the others");
    p.key_with(CTRL, Key::End);
    assert_eq!(p.chosen(), Some("Picture 49"));
    let last = p.at("Picture 49");
    p.click_at(last);
    assert_eq!(p.it.log, ["chosen 49"]);
}

#[test]
fn it_begins_with_the_one_it_is_now_in_view() {
    let p = someone(5000, Some(3000));
    assert_eq!(p.chosen(), Some("Picture 3000"));
}

#[test]
fn a_click_takes_the_picture_under_the_pointer() {
    let mut p = someone(30, None);
    p.move_to(p.at("Picture 7"));
    assert!(p.reads("Picture 7"), "it is told of before it is taken");
    p.click("Picture 7");
    assert_eq!(p.it.log, ["chosen 7"]);
}

#[test]
fn typing_finds_some_and_escape_goes_back_to_all_and_then_away() {
    let mut p = someone(30, None);
    p.key_with(CTRL, Key::End);
    p.type_text("a");
    assert_eq!(p.offered().len(), 20);
    assert_eq!(p.chosen(), Some("Picture 0"), "the nearest");
    p.key(Key::Backspace).type_text("x");
    assert!(p.reads("There is none"));
    p.key(Key::Enter);
    assert!(
        p.it.state.is_open() && p.it.log.is_empty(),
        "there is nothing to take"
    );
    p.key(Key::Escape);
    assert_eq!((p.it.state.typed(), p.offered().len()), ("", 50));
    p.key(Key::Escape);
    assert!(!p.it.state.is_open());
    // The keyboard is where it was: in the field, with all of it chosen.
    p.type_text("s").key(Key::Enter);
    assert_eq!(p.it.log, ["name = s"]);
}

#[test]
fn enter_waits_for_what_is_typed_to_be_looked_for() {
    let mut p = someone(30, None);
    p.key(Key::ArrowRight);
    p.it.busy = true;
    p.type_text("a").key(Key::Enter);
    assert!(p.it.log.is_empty(), "what is seen are those of before");
    p.it.busy = false;
    p.frame(Vec::new());
    assert_eq!(p.it.log, ["chosen 0"]);
}

#[test]
fn a_press_beside_it_closes_it() {
    let mut p = someone(30, None);
    p.click_at(pos2(20.0, 650.0));
    assert!(!p.it.state.is_open() && p.it.log.is_empty());
}
