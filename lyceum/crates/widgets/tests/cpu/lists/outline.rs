//! Lines that are put in, taken out and moved, and opened to change their parts.

use egui::{Key, Modifiers, PointerButton, ScrollArea, Ui};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::outline::{Ask, Gap, Line, Outline, OutlineState};
use lyceum_widgets::question::Offers;
use lyceum_widgets::theme::Mark;
use lyceum_widgets::Offer;

use crate::common::{event, Person};

/// What a line can be: things to sell, and what a person can do in a talk.
const THINGS: [&str; 5] = ["Lamp", "Lantern", "Oil", "Rope", "Tinderbox"];
const DEEDS: [&str; 3] = ["Tell", "Wait", "Wave"];
const HEADS: [&str; 3] = ["Asked", "Given", "Seen"];

#[derive(Clone, Debug, Default, PartialEq)]
struct Item {
    label: &'static str,
    text: String,
    head: bool,
    gone: bool,
    ways: &'static [&'static str],
}

fn thing(text: &str) -> Item {
    Item {
        text: text.to_owned(),
        ..Item::default()
    }
}

/// A program with lines: it does what it is asked for so many frames later.
#[derive(Default)]
struct Shop {
    lines: Vec<Item>,
    heads: bool,
    locked: bool,
    wrapped: bool,
    state: OutlineState,
    form: FormState,
    /// How many frames it needs, and what it does then.
    slow: usize,
    todo: Option<(usize, Ask)>,
    asked: Vec<Ask>,
    /// It is drawn elsewhere in the last frame before that is done.
    moves: bool,
    /// The lines whose parts were drawn, one for each frame.
    opened: Vec<usize>,
}

impl Shop {
    fn of(things: &[&str]) -> Self {
        Self {
            lines: things.iter().map(|t| thing(t)).collect(),
            ..Self::default()
        }
    }

    /// Two parts of a talk: what is done when somebody asks, and when they give something.
    fn talk() -> Self {
        let head = |text: &str| Item {
            head: true,
            ..thing(text)
        };
        let deed = |label, text: &str| Item {
            label,
            ..thing(text)
        };
        Self {
            lines: vec![
                head("Asked"),
                deed("Tell", "Good day."),
                deed("Wait", "2 s"),
                head("Given"),
                deed("Tell", "Thank you."),
            ],
            heads: true,
            ..Self::default()
        }
    }

    fn texts(&self) -> Vec<&str> {
        self.lines.iter().map(|l| &*l.text).collect()
    }

    fn act(&mut self, ask: Ask) {
        let last = self.lines.len();
        match ask {
            Ask::Add(gap, text) => {
                let (deed, rest) = text.split_once(' ').unwrap_or((&text, ""));
                let known: &[&str] = if gap.head { &HEADS } else { &DEEDS };
                let new = match (self.heads, known.iter().find(|k| **k == deed)) {
                    (false, _) if THINGS.contains(&&*text) => thing(&text),
                    (true, Some(_)) if gap.head => Item {
                        head: true,
                        ..thing(deed)
                    },
                    (true, Some(label)) => Item {
                        label,
                        ..thing(rest)
                    },
                    _ => return self.state.refuse(format!("nothing is called {text}")),
                };
                let at = if gap.last {
                    last
                } else {
                    gap.after.map_or(0, |n| n + 1)
                };
                self.lines.insert(at, new);
                self.state.added(at);
            }
            Ask::Take(rows) | Ask::Cut(rows) => {
                for n in rows.iter().rev() {
                    self.lines.remove(*n);
                }
                self.state.go_to(rows[0]);
            }
            Ask::Again(rows) => {
                let end = rows.last().unwrap() + 1;
                let same: Vec<Item> = rows.iter().map(|n| self.lines[*n].clone()).collect();
                self.lines.splice(end..end, same);
                self.state.choose(end, end + rows.len() - 1);
            }
            Ask::Move(rows, down) => {
                let (first, end) = (rows[0], rows.last().unwrap() + 1);
                if down && end < last {
                    self.lines[first..=end].rotate_right(1);
                    self.state.choose(first + 1, end);
                } else if !down && first > 0 {
                    self.lines[first - 1..end].rotate_left(1);
                    self.state.choose(first - 1, end - 2);
                }
            }
            Ask::PutBack(rows) => rows.into_iter().for_each(|n| self.lines[n].gone = false),
            Ask::Paste(gap, text) => {
                let at = gap.after.map_or(0, |n| n + 1);
                self.lines.splice(at..at, text.lines().map(thing));
            }
            Ask::Copy(_) | Ask::Go(_) | Ask::GoTo(..) | Ask::Through(_) => {}
        }
    }
}

fn draw(shop: &mut Shop, ui: &mut Ui) {
    if let Some((left, ask)) = shop.todo.take() {
        if left == 0 {
            shop.act(ask);
        } else {
            shop.todo = Some((left - 1, ask));
            ui.ctx().request_repaint();
        }
    }
    let heads = shop.heads;
    let offers = |gap: &Gap, text: &str, at: usize| {
        let known: &[&str] = match (heads, gap.head) {
            (false, _) => &THINGS,
            (true, true) => &HEADS,
            (true, false) => &DEEDS,
        };
        let is = |k: &&&str| k.to_lowercase().starts_with(&text[..at].to_lowercase());
        let offer = |k: &&'static str| match (heads, gap.head) {
            (true, false) => Offer::new(*k).value(format!("{k} ")),
            _ => Offer::new(*k).whole(),
        };
        Offers {
            range: 0..at,
            list: known.iter().filter(is).map(offer).collect(),
            begun: false,
        }
    };
    let place = shop.moves && matches!(shop.todo, Some((0, _)));
    let lines = shop.lines.clone();
    let lines: Vec<Line<'_>> = lines.iter().map(line).collect();
    let mut outline = Outline::new("wares", &lines)
        .adds("Add a thing", &offers)
        .busy(shop.todo.is_some())
        .empty("Nothing is sold here.");
    if shop.heads {
        outline = outline.heads("When something else happens");
    }
    if shop.locked {
        outline = outline.locked();
    }
    if shop.wrapped {
        outline = outline.wrapped();
    }
    let (items, form, opened) = (&mut shop.lines, &mut shop.form, &mut shop.opened);
    let area = ScrollArea::vertical().auto_shrink(false);
    let show = |ui: &mut Ui| {
        area.show(ui, |ui| {
            outline.show(ui, &mut shop.state, |ui, n, comes| {
                opened.push(n);
                let mut field = Field::new("text", "Text");
                if comes {
                    field = field.focus();
                }
                let set = field.text(ui, form, &items[n].text).set;
                if let Some(text) = set {
                    items[n].text = text;
                }
            })
        })
    };
    let answer = ui.push_id(place, show).inner;
    if let Some(ask) = answer.inner.ask {
        shop.asked.push(ask.clone());
        if shop.slow == 0 {
            shop.act(ask);
        } else {
            shop.todo = Some((shop.slow, ask));
        }
        ui.ctx().request_repaint();
    }
}

fn line(item: &Item) -> Line<'_> {
    let mut line = Line::new(&*item.text).label(item.label);
    if item.head {
        line = line.head();
    }
    if item.gone {
        line = line.mark(Mark::Gone);
    }
    line.leads_to(item.ways.iter().map(|w| (*w).to_owned()).collect())
}

fn person(shop: Shop) -> Person<Shop> {
    Person::new([500.0, 420.0], shop, draw)
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_few_letters_and_enter_add_a_line_and_the_next_is_typed_at_once() {
    let mut p = person(Shop::of(&["Oil"]));
    p.click("Oil").key(Key::Escape).type_text("la");
    assert_eq!(p.offers(), ["Lamp", "Lantern"]);
    assert_eq!(p.chosen(), Some("Lamp"));
    p.key(Key::Enter);
    assert_eq!(p.it.texts(), ["Oil", "Lamp"]);
    p.type_text("ro\nti\n");
    assert_eq!(p.it.texts(), ["Oil", "Lamp", "Rope", "Tinderbox"]);
    // With nothing typed Escape is back on the line that was put in last.
    p.key(Key::Escape).key(Key::Delete);
    assert_eq!(p.it.texts(), ["Oil", "Lamp", "Rope"]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn what_is_typed_while_the_program_is_at_work_is_for_the_lines_as_they_will_be() {
    let mut p = person(Shop::of(&["Oil"]));
    p.it.slow = 3;
    p.click("Oil").key(Key::Escape);
    let mut keys = Vec::new();
    for c in "la\nro\n".chars() {
        let text = c.to_string();
        let key = Key::from_name(&text).unwrap_or(Key::Enter);
        keys.extend(p.strokes(key, (c != '\n').then_some(&*text)));
        keys.push(event(key, Modifiers::NONE, false));
    }
    p.frame(keys);
    p.settle();
    assert_eq!(p.it.texts(), ["Oil", "Lamp", "Rope"]);

    // The same for the keys of the lines: two are taken out, not one line twice.
    p.key(Key::Escape);
    let gone = p.strokes(Key::Delete, None);
    p.frame(gone.iter().chain(&gone).cloned().collect());
    p.settle();
    assert_eq!(p.it.texts(), ["Oil"]);
    assert_eq!(p.it.asked[2..], [Ask::Take(vec![2]), Ask::Take(vec![1])]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn the_keyboard_comes_along_when_the_lines_are_drawn_elsewhere() {
    let mut p = person(Shop::of(&["Oil"]));
    (p.it.slow, p.it.moves) = (3, true);
    p.click("Oil").key(Key::Escape).type_text("la\n");
    assert_eq!(p.it.texts(), ["Oil", "Lamp"]);
    p.type_text("ro\n");
    assert_eq!(p.it.texts(), ["Oil", "Lamp", "Rope"]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn what_is_no_line_stays_to_be_typed_right_and_says_why() {
    let mut p = person(Shop::of(&[]));
    assert!(p.reads("Nothing is sold here."));
    p.click("Add a thing").type_text("lump\n");
    assert!(p.reads("nothing is called lump"), "{:?}", p.it.asked);
    assert!(p.it.lines.is_empty());
    p.key(Key::Backspace);
    assert!(!p.reads("nothing is called lump"));
    p.key(Key::Backspace).key(Key::Backspace).type_text("amp\n");
    assert_eq!(p.it.texts(), ["Lamp"]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn lines_are_taken_out_doubled_and_moved_with_the_keyboard() {
    let mut p = person(Shop::of(&["Lamp", "Oil", "Rope"]));
    p.click("Oil").key_with(Modifiers::ALT, Key::ArrowDown);
    assert_eq!(p.it.texts(), ["Lamp", "Rope", "Oil"]);
    // There is nowhere to go from the end.
    p.key_with(Modifiers::ALT, Key::ArrowDown);
    p.key_with(Modifiers::ALT, Key::ArrowUp);
    p.key_with(Modifiers::ALT, Key::ArrowUp);
    assert_eq!(p.it.texts(), ["Oil", "Lamp", "Rope"]);
    p.key_with(Modifiers::CTRL, Key::D);
    assert_eq!(p.it.texts(), ["Oil", "Oil", "Lamp", "Rope"]);
    p.key_with(Modifiers::SHIFT, Key::ArrowDown);
    p.key(Key::Delete);
    assert_eq!(p.it.texts(), ["Oil", "Rope"]);
    p.key_with(Modifiers::CTRL, Key::A).key(Key::Delete);
    assert!(p.it.lines.is_empty());
    // Nothing is left to be done with what isn't there.
    let asked = p.it.asked.len();
    p.key(Key::Delete).key_with(Modifiers::CTRL, Key::D);
    assert_eq!(p.it.asked.len(), asked);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn enter_leads_into_the_parts_of_a_line_and_escape_back() {
    let mut p = person(Shop::of(&["Lamp", "Oil"]));
    p.click("Oil").key(Key::Escape).key(Key::ArrowUp);
    assert!(!p.sees("Text"));
    p.key(Key::Enter);
    assert!(p.sees("Text"));
    p.key_with(Modifiers::CTRL, Key::A).type_text("Old lamp\n");
    assert_eq!(p.it.texts(), ["Old lamp", "Oil"]);
    // Out of the field, then the parts are closed, and then the keyboard is free.
    p.key(Key::Escape).key(Key::Escape);
    assert!(!p.sees("Text"));
    p.key(Key::Delete);
    assert_eq!(p.it.texts(), ["Oil"]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_press_opens_a_line_another_closes_it_and_two_lead_into_its_parts() {
    let mut p = person(Shop::of(&["Lamp", "Oil", "Rope"]));
    p.click("Oil");
    assert_eq!(p.it.opened.last(), Some(&1));
    p.click("Lamp");
    assert_eq!(p.it.opened.last(), Some(&0));
    p.click("Lamp");
    assert!(!p.sees("Text"));
    p.double_click("Rope").type_text("Thin rope\n");
    assert_eq!(p.it.texts(), ["Lamp", "Oil", "Thin rope"]);
    // Drawn over the lines the pointer chooses them.
    let (from, to) = (p.at("Lamp"), p.at("Oil"));
    p.drag(from, to);
    assert!(!p.sees("Text"));
    assert!(p.is_lit("Lamp") && p.is_lit("Oil") && !p.is_lit("Thin rope"));
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_line_that_is_gone_can_only_be_put_back_or_copied() {
    let mut shop = Shop::of(&["Lamp", "Oil", "Rope"]);
    shop.lines[1].gone = true;
    shop.lines[2].gone = true;
    let mut p = person(shop);
    p.click("Oil");
    assert!(!p.sees("Text"));
    p.key(Key::Delete).key_with(Modifiers::CTRL, Key::D);
    p.key_with(Modifiers::ALT, Key::ArrowUp);
    assert!(p.it.asked.is_empty());
    p.key_with(Modifiers::CTRL, Key::C);
    p.key(Key::Enter);
    let rope = p.button_of("Restore", "Rope");
    p.click_at(rope);
    let back = |n| Ask::PutBack(vec![n]);
    assert_eq!(p.it.asked, [Ask::Copy(vec![1]), back(1), back(2)]);
    assert!(!p.sees("Restore"));
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_talk_is_written_with_the_keyboard_alone() {
    let mut p = person(Shop::talk());
    p.click("Wait 2 s").key(Key::Escape);
    // A letter puts one in after the line; the deed is taken with Enter, what it is about typed
    // behind it.
    p.type_text("te\nCome in.\n");
    p.type_text("wav\n\n");
    let is = [
        "Asked",
        "Good day.",
        "2 s",
        "Come in.",
        "",
        "Given",
        "Thank you.",
    ];
    assert_eq!(p.it.texts(), is);
    // Enter with nothing typed: another part begins, after this one, and then its lines.
    p.key(Key::Enter)
        .type_text("se\n")
        .type_text("te\nI see you.\n");
    let is = [
        "Asked",
        "Good day.",
        "2 s",
        "Come in.",
        "",
        "Seen",
        "I see you.",
        "Given",
        "Thank you.",
    ];
    assert_eq!(p.it.texts(), is);
    let gap = |after, head, last| Gap {
        after: Some(after),
        head,
        last,
    };
    assert_eq!(
        p.it.asked[2],
        Ask::Add(gap(4, true, false), "Seen".to_owned())
    );
    // And again: there is nothing more to say.
    p.key(Key::Enter).key(Key::Enter);
    assert!(p.is_lit("Tell I see you."));
    // Past the last line is where the next part begins.
    p.key(Key::End).key(Key::ArrowDown).type_text("gi\n");
    assert_eq!(
        p.it.asked[4],
        Ask::Add(gap(8, true, true), "Given".to_owned())
    );
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_part_has_a_place_to_add_to_it() {
    let mut p = person(Shop::talk());
    p.click("Tell Thank you.")
        .click("Add a thing")
        .type_text("wai\n5 s\n");
    let is = ["Asked", "Good day.", "2 s", "Given", "Thank you.", "5 s"];
    assert_eq!(p.it.texts(), is);
    p.key(Key::Escape).click("Asked").click("Add a thing");
    p.type_text("wave\n\n");
    let is = [
        "Asked",
        "Good day.",
        "2 s",
        "",
        "Given",
        "Thank you.",
        "5 s",
    ];
    assert_eq!(p.it.texts(), is);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn what_was_copied_is_put_in_after_the_chosen_lines() {
    let mut p = person(Shop::of(&["Lamp", "Oil", "Rope"]));
    p.click("Lamp").key_with(Modifiers::SHIFT, Key::ArrowDown);
    p.paste("Bell\nBook");
    assert_eq!(p.it.texts(), ["Lamp", "Oil", "Bell", "Book", "Rope"]);
    p.key_with(Modifiers::CTRL, Key::X);
    assert_eq!(p.it.texts(), ["Bell", "Book", "Rope"]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn lines_that_are_only_read_open_and_change_nothing() {
    let mut shop = Shop::of(&["Lamp", "Oil"]);
    shop.locked = true;
    let mut p = person(shop);
    assert!(!p.sees("Add a thing"));
    p.click("Oil");
    assert!(p.sees("Text"));
    p.key(Key::Escape).type_text("la\n").key(Key::Escape);
    p.key(Key::Delete).key_with(Modifiers::ALT, Key::ArrowUp);
    p.key_with(Modifiers::CTRL, Key::C);
    assert_eq!(p.it.asked, [Ask::Copy(vec![1])]);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn of_many_lines_only_those_in_view_are_drawn() {
    let mut shop = Shop::of(&[]);
    shop.lines = (0..3000).map(|n| thing(&format!("Thing {n}"))).collect();
    shop.wrapped = true;
    let mut p = person(shop);
    let seen = |p: &Person<Shop>| (0..3000).filter(|n| p.reads(&format!("Thing {n}"))).count();
    assert!((17..=22).contains(&seen(&p)), "{}", seen(&p));
    p.click("Thing 3").key(Key::End);
    assert!(p.reads("Thing 2999"));
    assert!((17..=22).contains(&seen(&p)), "{}", seen(&p));
    // The parts of one that is out of view aren't drawn either.
    p.key(Key::Enter).key(Key::Escape);
    let before = p.it.opened.len();
    p.wheel(200.0).wait(1.0);
    let last = p.it.opened.len() - before;
    p.wheel(-1.0).wait(1.0);
    assert_eq!(p.it.opened.len() - before, last);
    // And an idle one runs nothing.
    let frames = p.frames;
    p.wait(20.0);
    assert_eq!(p.frames, frames);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_menu_is_about_the_line_it_is_opened_on() {
    let mut p = person(Shop::of(&["Lamp", "Oil", "Rope"]));
    p.click("Lamp").key_with(Modifiers::SHIFT, Key::ArrowDown);
    p.right_click("Oil");
    assert!(p.is_lit("Lamp") && p.is_lit("Oil"));
    p.right_click("Rope");
    assert!(p.is_lit("Rope") && !p.is_lit("Lamp"));
    let rope = p.at("Rope");
    p.move_to(rope).button(PointerButton::Primary, true);
    assert_eq!(p.it.state.chosen(), [2]);
    p.button(PointerButton::Primary, false);
}

/// Behaviour: none (tooling: the world editor's widgets)
#[test]
fn a_line_that_leads_to_several_places_asks_which_and_one_that_leads_to_one_goes_there() {
    let to = |text: &str, ways| Item {
        ways,
        ..thing(text)
    };
    let mut p = person(Shop {
        lines: vec![to("Oil", &["Mill"]), to("Rope", &["Pier", "Mine"])],
        ..Shop::default()
    });
    p.click("Oil").key(Key::Escape);
    p.key_with(Modifiers::CTRL, Key::Enter);
    assert_eq!(p.it.asked, [Ask::Go(0)]);
    // The keys: the menu opens with its first line chosen, and the lines have the keyboard after.
    p.key(Key::ArrowDown).key_with(Modifiers::CTRL, Key::Enter);
    assert!(p.sees("Pier") && p.sees("Mine"));
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.asked[1..], [Ask::GoTo(1, 1)]);
    assert!(!p.sees("Mine"));
    p.key(Key::ArrowUp).key_with(Modifiers::CTRL, Key::Enter);
    assert_eq!(p.it.asked[2..], [Ask::Go(0)]);
    // The pointer, which leaves the line for the menu.
    p.click("Rope").key(Key::Escape);
    p.click("Go to Rope").click("Pier");
    assert_eq!(p.it.asked[3..], [Ask::GoTo(1, 0)]);
    // Escape goes nowhere.
    p.key_with(Modifiers::CTRL, Key::Enter).key(Key::Escape);
    assert!(!p.sees("Pier"));
    assert_eq!(p.it.asked.len(), 4);
}
