//! A line whose value was changed: the value keeps its room, and under it stands what it was.

use egui::{pos2, vec2, Key, Modifiers, Rect, ScrollArea, Ui, UiBuilder};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::{Chip, Mark};

use crate::common::Person;

const BACK: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};
const SHORT: &str = "February 2005";
const LONG: &str = "Until May 2014, then 12";
const STORY: &str =
    "Forged for the wardens of the salt road, who carried its like for forty winters.";

struct Line {
    name: &'static str,
    value: String,
    was: Option<String>,
    from: Chip<'static>,
    long: bool,
    short: bool,
}

/// A form as wide as the test wants it, with these lines.
struct Form {
    state: FormState,
    width: f32,
    /// It scrolls, and is so high.
    high: Option<f32>,
    lines: Vec<Line>,
    log: Vec<String>,
}

impl Form {
    fn draw(&mut self, ui: &mut Ui) {
        let high = self.high.unwrap_or(2000.0);
        let room = Rect::from_min_size(pos2(10.0, 10.0), vec2(self.width, high));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(room));
        if self.high.is_none() {
            return self.lines(&mut ui);
        }
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut ui, |ui| self.lines(ui));
    }

    fn lines(&mut self, ui: &mut Ui) {
        for l in &mut self.lines {
            let mut field = Field::new(l.name, l.name).from(l.from.clone());
            if let Some(was) = &l.was {
                field = field.was(was.clone());
            }
            if l.short {
                field = field.short();
            }
            let answer = if l.long {
                field.long_text(ui, &mut self.state, &l.value)
            } else {
                field.text(ui, &mut self.state, &l.value)
            };
            if let Some(value) = answer.set {
                self.log.push(format!("{} = {value}", l.name));
                l.value = value;
            }
            if answer.put_back {
                self.log.push(format!("{} put back", l.name));
                l.value = l.was.take().unwrap();
            }
            if answer.asked {
                self.log.push(format!("{} asked", l.name));
            }
        }
    }
}

fn line(name: &'static str, value: &str, was: Option<&str>, from: Chip<'static>) -> Line {
    Line {
        name,
        value: value.to_owned(),
        was: was.map(str::to_owned),
        from,
        long: false,
        short: false,
    }
}

fn someone(lines: Vec<Line>) -> Person<Form> {
    let form = Form {
        state: FormState::default(),
        width: 400.0,
        high: None,
        lines,
        log: Vec::new(),
    };
    Person::new([460.0, 600.0], form, Form::draw)
}

/// The box a line's value is in.
fn value(p: &Person<Form>, name: &str) -> Rect {
    p.all(name)[0]
}

/// The one place where these words are written.
#[track_caller]
fn written(p: &Person<Form>, words: &str) -> Rect {
    let all = p.written(words);
    assert_eq!(all.len(), 1, "{words:?}: {all:?}");
    all[0]
}

#[test]
fn beside_an_amount_there_is_room_for_where_it_is_from() {
    let one = || {
        [
            line("Strength", "30", None, Chip::new(LONG)),
            line("Name", "Ada", None, Chip::new(SHORT)),
        ]
    };
    let mut p = someone(one().into());
    p.frame(Vec::new());
    let (long, below) = (value(&p, "Strength"), written(&p, LONG));
    assert!(below.min.y >= long.max.y);
    let [mut amount, name] = one();
    amount.short = true;
    let mut p = someone(vec![amount, name]);
    p.frame(Vec::new());
    let (short, beside) = (value(&p, "Strength"), written(&p, LONG));
    assert!(short.width() < long.width() && short.min.x.total_cmp(&long.min.x).is_eq());
    assert!(beside.min.x > short.max.x && beside.max.x <= 410.0);
    assert!((beside.center().y - short.center().y).abs() < 2.0);
    // The others' stand where they did, and the line takes no more room.
    assert!(value(&p, "Name").min.y < long.max.y + 6.0);
    assert!(written(&p, SHORT).min.x > beside.min.x);
}

fn changed() -> Chip<'static> {
    Chip::brief(Mark::Changed)
}

fn until(words: &'static str) -> Chip<'static> {
    Chip::new(words).mark(Mark::Later)
}

#[test]
fn a_changed_value_has_the_room_of_any_other() {
    let p = someone(vec![
        line("Name", "Copper Axe", None, Chip::new(SHORT)),
        line("Damage", "31", Some("24"), changed()),
        line("Speed", "40", Some("a good deal slower"), until(LONG)),
        line("Reach", "7", None, until(LONG)),
    ]);
    let [name, others @ ..] = ["Name", "Damage", "Speed", "Reach"].map(|n| value(&p, n));
    for other in others {
        assert_eq!(other.x_range(), name.x_range());
        assert_eq!(other.height(), name.height());
    }
    assert!(name.width() >= 150.0, "{name:?}");
}

#[test]
fn what_it_was_and_the_way_back_stand_under_the_value() {
    let p = someone(vec![
        line("Damage", "31", Some("24"), changed()),
        line("Speed", "40", None, Chip::new(SHORT)),
        line("Limit", "9", Some(""), Chip::new(SHORT)),
    ]);
    let (damage, was, back) = (value(&p, "Damage"), written(&p, "was 24"), p.at("Revert"));
    assert!(was.min.y >= damage.max.y && was.max.y <= value(&p, "Speed").min.y);
    // It begins where the value's own text does.
    assert_eq!(was.min.x, written(&p, "31").min.x);
    assert!(back.x > was.max.x && (back.y - was.center().y).abs() < 1.0);
    // Where it is from is beside the value, in every line at the same place.
    let (here, there) = (p.all("Changed")[0], p.all(SHORT)[0]);
    assert!(here.min.x > damage.max.x && (here.center().y - damage.center().y).abs() < 1.0);
    assert_eq!(here.min.x, there.min.x);
    assert!(p.reads("was none"));
}

#[test]
fn the_words_of_every_mark_and_month_fit_beside_the_value() {
    for words in Mark::ALL.map(Mark::brief) {
        if words == Mark::Ask.brief() {
            continue; // It is said of a value, not of where one is from.
        }
        let p = someone(vec![line("Speed", "40", None, Chip::new(words))]);
        assert!(p.at(words).y < value(&p, "Speed").max.y, "{words}");
    }
    for month in ["September 2005", "From Nov 2010"] {
        let p = someone(vec![line("Speed", "40", None, Chip::new(month))]);
        assert!(p.at(month).y < value(&p, "Speed").max.y, "{month}");
    }
}

#[test]
fn a_chip_without_room_at_the_side_stands_whole_under_the_value() {
    let mut p = someone(vec![
        line("Damage", "31", Some("24"), until(LONG)),
        line("Speed", "40", None, until(LONG)),
        line(
            "Reach",
            "7",
            None,
            Chip::new("As the oldest world on file has it"),
        ),
    ]);
    let chips = p.all(LONG);
    assert!((p.at("Revert").y - chips[0].center().y).abs() < 1.0);
    assert!(chips[0].min.x > p.all("Revert")[0].max.x);
    // One alone begins where the value's text does, and so do the words of a plain one.
    assert_eq!(chips[1].min.x, written(&p, "40").min.x);
    assert!(chips[1].min.y >= value(&p, "Speed").max.y);
    let plain = written(&p, "As the oldest world on file has it");
    assert_eq!(plain.min.x, written(&p, "7").min.x);
    for chip in chips {
        let words = p
            .written(LONG)
            .into_iter()
            .find(|w| chip.contains(w.center()));
        assert!(words.is_some_and(|w| chip.contains_rect(w)), "{chip:?}");
        p.click_at(chip.center());
    }
    assert_eq!(p.it.log, ["Damage asked", "Speed asked"]);
}

#[test]
fn what_is_too_long_is_cut_and_read_when_the_pointer_rests_on_it() {
    const THEN: &str = "Until September 2011, then a story that nobody has read to its end";
    let was = format!("was {STORY}");
    let mut p = someone(vec![
        line("Name", "Axe", Some(STORY), changed()),
        line("Words", "None", Some(STORY), until(THEN)),
        line("Story", STORY, None, Chip::new(SHORT)),
    ]);
    let end = 410.0;
    for words in [was.as_str(), THEN] {
        assert!(p.written(words).iter().all(|r| r.max.x < end), "{words}");
    }
    assert!(p.all("Revert").iter().all(|r| r.max.x <= end));
    // Two that are too long have half of the room each.
    let (cut, chip) = (p.all(&was)[1], p.all(THEN)[0]);
    assert!(
        (cut.width() - chip.width()).abs() < 12.0,
        "{cut:?} {chip:?}"
    );
    for (words, at) in [
        (was.as_str(), cut),
        (THEN, chip),
        (STORY, value(&p, "Story")),
    ] {
        let before = p.written(words).len();
        p.move_to(at.center()).wait(1.0);
        assert_eq!(p.written(words).len(), before + 1, "{words}");
        p.move_to(pos2(1.0, 1.0)).wait(1.0);
    }
    // What can be read is not said again, nor what is being typed in.
    p.move_to(p.all("Changed")[0].center()).wait(1.0);
    assert_eq!(p.written("Changed").len(), 1);
    p.move_to(value(&p, "Name").center()).wait(1.0);
    assert_eq!(p.written("Axe").len(), 1);
    p.click("Story").wait(1.0);
    assert_eq!(p.written(STORY).len(), 1);
}

#[test]
fn a_text_that_is_cut_is_whole_while_it_is_typed_in() {
    let mut p = someone(vec![
        line("Story", STORY, None, Chip::new(SHORT)),
        line("Name", "Copper Axe", None, Chip::new(SHORT)),
    ]);
    let room = value(&p, "Story").width();
    let cut = written(&p, STORY);
    assert!(cut.width() <= room, "{cut:?}");
    p.click("Story");
    let whole = written(&p, STORY);
    assert!(whole.width() > room, "{whole:?}");
    // Neither jumps.
    assert_eq!(whole.min, cut.min);
    let name = written(&p, "Copper Axe");
    p.key(Key::Tab);
    assert_eq!(written(&p, "Copper Axe"), name);
    assert_eq!(written(&p, STORY), cut);
}

#[test]
fn a_long_text_has_all_the_width_under_its_name() {
    let mut words = line("What is read", STORY, Some("Nothing yet."), changed());
    words.long = true;
    let p = someone(vec![line("Name", "Axe", None, Chip::new(SHORT)), words]);
    let (text, name) = (value(&p, "What is read"), written(&p, "What is read"));
    assert!(text.width() > 390.0, "{text:?}");
    assert!(name.max.y <= text.min.y);
    assert!((name.min.x - written(&p, STORY).min.x).abs() <= 1.0);
    let chip = p.all("Changed")[0];
    assert!((chip.center().y - name.center().y).abs() <= 1.0);
    let was = written(&p, "was Nothing yet.");
    assert!(was.min.y >= text.max.y && (was.min.x - name.min.x).abs() <= 1.0);
    assert!((p.at("Revert").y - was.center().y).abs() < 1.0);
}

#[test]
fn every_way_back_is_a_button_that_says_of_which_line() {
    let mut p = someone(vec![
        line("Damage", "31", Some("24"), changed()),
        line("Speed", "40", Some("35"), changed()),
    ]);
    p.click_at(p.button_of("Revert", "Speed"));
    assert_eq!(p.it.log, ["Speed put back"]);
    assert_eq!(p.all("Revert").len(), 1);
    p.click_at(p.button_of("Revert", "Damage"));
    assert_eq!(p.it.log[1..], ["Damage put back"]);
    assert!(!p.sees("Revert") && !p.sees("was 24"));
}

#[test]
fn tab_leads_from_value_to_value_and_keys_put_one_back() {
    let mut p = someone(vec![
        line("Damage", "31", Some("24"), changed()),
        line("Speed", "40", None, until(LONG)),
        line("Reach", "7", None, Chip::new(SHORT)),
    ]);
    p.click("Damage").type_text("32\t41\t8\n");
    assert_eq!(p.it.log, ["Damage = 32", "Speed = 41", "Reach = 8"]);
    // Where nothing was changed they do nothing.
    p.key_with(BACK, Key::Backspace);
    assert_eq!(p.it.log.len(), 3);
    // What is being typed is let go of.
    p.click("Damage")
        .type_text("99")
        .key_with(BACK, Key::Backspace);
    assert_eq!(p.it.log[3..], ["Damage put back"]);
    assert_eq!(p.told("Damage"), ["24"]);
    // The line has the keyboard still, and all of its value is chosen.
    p.type_text("25\n");
    assert_eq!(p.it.log[4..], ["Damage = 25"]);
}

#[test]
fn in_a_narrow_form_the_values_keep_their_room() {
    let lines = || {
        let mut words = line("What is read", STORY, Some(STORY), until(LONG));
        words.long = true;
        vec![
            line("Name", "Copper Axe", None, Chip::new(SHORT)),
            line("Damage", "31", Some("24"), until(LONG)),
            words,
        ]
    };
    let mut p = someone(lines());
    for width in (0u16..=400).rev().step_by(7) {
        p.it.width = f32::from(width);
        p.frame(Vec::new());
        p.settle();
        if width >= 20 {
            let name = value(&p, "Name");
            assert!(
                name.width() >= p.it.width.min(80.0) - 1.0,
                "{width}: {name:?}"
            );
            assert!(name.max.x <= 11.0 + p.it.width, "{width}: {name:?}");
        }
    }
}

#[test]
fn in_a_narrow_form_what_stands_under_a_value_takes_the_room_under_the_name() {
    let mut p = someone(vec![
        line("Damage", "31", Some("24"), until(LONG)),
        line("Speed", "40", None, until(LONG)),
        line("Reach", "7", Some("6"), Chip::new("Old")),
    ]);
    let wide = |p: &Person<Form>| {
        ["was 24", "Revert", LONG].map(|words| {
            let all = p.written(words).into_iter();
            all.map(|r| r.width()).collect::<Vec<_>>()
        })
    };
    let whole = wide(&p);
    p.it.width = 270.0;
    p.frame(Vec::new());
    p.settle();
    assert_eq!(wide(&p), whole);
    let begin = written(&p, "31").min.x;
    let (was, chips) = (written(&p, "was 24"), p.all(LONG));
    assert!(was.min.x < begin && was.min.x > 10.0, "{was:?}");
    assert!(chips.iter().all(|c| c.max.x <= 280.0), "{chips:?}");
    // Nothing goes farther left than it has to.
    assert!((chips[0].max.x - 280.0).abs() < 1.0, "{chips:?}");
    p.it.width = 310.0;
    p.frame(Vec::new());
    p.settle();
    assert_eq!(written(&p, "was 6").min.x, written(&p, "7").min.x);
}

#[test]
fn a_very_long_text_scrolls_in_its_box_and_the_place_that_is_typed_at_stays_in_view() {
    let story: Vec<String> = (1..=60).map(|i| format!("Line {i}.")).collect();
    let mut words = line("Story", &story.join("\n"), None, Chip::new(SHORT));
    words.long = true;
    let mut p = someone(vec![words, line("Name", "Axe", None, Chip::new(SHORT))]);
    let shown = value(&p, "Story");
    assert!(shown.height() < 300.0, "{shown:?}");
    let text = |p: &Person<Form>| written(p, &p.it.lines[0].value);
    let top = text(&p).min.y;
    p.click_at(shown.center()).wheel(-4.0);
    assert!(text(&p).min.y < top, "it scrolls");
    // Line by line: no one key goes to the end of a text on every system.
    for _ in 0..60 {
        p.key(Key::ArrowDown);
    }
    p.key(Key::End).type_text("!");
    p.key_with(Modifiers::CTRL, Key::Enter);
    assert!(p.it.lines[0].value.ends_with("Line 60.!"));
    let bottom = text(&p).max.y;
    assert!(bottom <= shown.max.y && bottom > shown.max.y - 20.0);
}

#[test]
fn a_form_that_scrolls_follows_a_text_that_grows() {
    let mut words = line("Story", "One.", None, Chip::new(SHORT));
    words.long = true;
    let mut lines: Vec<Line> = ["A", "B", "C", "D"]
        .map(|n| line(n, "1", None, Chip::new(SHORT)))
        .into();
    lines.push(words);
    let mut p = someone(lines);
    p.it.high = Some(200.0);
    p.settle();
    p.click("Story");
    p.type_text("\nTwo.\nThree.\nFour.\nFive.\nSix.\nSeven.\nEight.");
    let text = "One.\nTwo.\nThree.\nFour.\nFive.\nSix.\nSeven.\nEight.";
    let bottom = written(&p, text).max.y;
    assert!(bottom <= 210.0 && bottom > 180.0, "{bottom}");
}

#[test]
fn a_long_text_is_gone_on_with_after_it_is_taken() {
    let mut words = line("Story", "One.", None, Chip::new(SHORT));
    words.long = true;
    let mut p = someone(vec![line("Name", "Axe", None, Chip::new(SHORT)), words]);
    p.click("Name").key(Key::Tab).type_text(" Two.");
    p.key_with(Modifiers::CTRL, Key::Enter).type_text(" Three.");
    p.key_with(Modifiers::CTRL, Key::Enter);
    assert_eq!(p.it.log, ["Story = One. Two.", "Story = One. Two. Three."]);
}
