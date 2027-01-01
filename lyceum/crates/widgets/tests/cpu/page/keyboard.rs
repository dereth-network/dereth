//! Who has the keyboard: the table keeps it while a button is pressed or something lies over the
//! window for a moment, and a line of a form leaves the program the keys it has no use for.

use egui::{pos2, Event, Key, Modifiers, PointerButton, Rect, Ui, UiBuilder};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::menu;
use lyceum_widgets::palette::{Command, Palette, PaletteState};
use lyceum_widgets::strokes;
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::toast::Toasts;

use crate::common::{event, Person};

const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// A weapon's name, a table of damages below it, and empty ground below that.
struct Window {
    /// The table is drawn before the name: which of two widgets comes first must make no
    /// difference.
    table_first: bool,
    form: FormState,
    table: TableState,
    palette: PaletteState,
    toasts: Toasts,
    /// The names it had, the one it has now last.
    names: Vec<String>,
    /// Which weapon the name is of.
    weapon: u32,
    /// What was asked for last isn't there yet.
    waits: bool,
    /// What there is to go to will be otherwise in a moment.
    behind: bool,
    /// What happened, in order.
    log: Vec<String>,
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        if self.table_first {
            self.damages(ui);
            self.name(ui);
        } else {
            self.name(ui);
            self.damages(ui);
        }
        let command = Modifiers::COMMAND;
        let commands = [
            Command::new("keep", "Keep your changes").keys(command, Key::S),
            Command::new("undo", "Undo").keys(command, Key::Z),
        ];
        let ctx = ui.ctx().clone();
        if let Some(i) = Palette::new(&commands).show(&ctx, &mut self.palette) {
            self.log.push(commands[i].name().to_owned());
            if i == 1 && self.names.len() > 1 {
                self.names.pop();
            }
        }
        if self.waits {
            strokes::hold(&ctx);
        }
        if self.behind {
            strokes::hold_steps(&ctx);
        }
        if self.toasts.show(&ctx).is_some() {
            self.log.push("undone".to_owned());
        }
    }

    fn name(&mut self, ui: &mut Ui) {
        self.form.about(self.weapon);
        let name = self.names.last().cloned().unwrap_or_default();
        let answer = Field::new("name", "Name").text(ui, &mut self.form, &name);
        if let Some(name) = answer.set {
            self.log.push(format!("name = {name}"));
            self.names.push(name);
        }
        if ui.button("Repair").clicked() {
            self.log.push("repaired".to_owned());
        }
    }

    fn damages(&mut self, ui: &mut Ui) {
        let room = Rect::from_min_max(pos2(0.0, 80.0), pos2(700.0, 300.0));
        let columns = [Column::new("damage", "Damage")];
        let mut lower = ui.new_child(UiBuilder::new().max_rect(room));
        let answer = Table::new("weapons", &columns, 40).editable().show(
            &mut lower,
            &mut self.table,
            |row, _| Cell::new(row.to_string()),
        );
        for e in answer.edits.into_iter().flat_map(|e| e.cells) {
            self.log.push(format!("{} = {}", e.row + 1, e.text));
        }
        menu::on(&answer.response, |ui| {
            if ui.button("Take out here").clicked() {
                self.log.push("taken out".to_owned());
            }
            if ui.button("Sharpen").clicked() {
                self.log.push("sharpened".to_owned());
            }
        });
        if ui.input(|i| i.key_pressed(Key::F6)) {
            answer.response.request_focus();
        }
    }
}

fn someone() -> Person<Window> {
    someone_with(false)
}

fn someone_with(table_first: bool) -> Person<Window> {
    let window = Window {
        table_first,
        form: FormState::default(),
        table: TableState::default(),
        palette: PaletteState::default(),
        toasts: Toasts::default(),
        names: vec!["Axe".to_owned()],
        weapon: 1,
        waits: false,
        behind: false,
        log: Vec::new(),
    };
    Person::new([700.0, 500.0], window, Window::draw)
}

#[test]
fn a_button_a_menu_and_a_message_leave_the_keyboard_with_the_table() {
    let mut p = someone();
    p.click("Damage, row 3").click("Repair").type_text("7\n");
    assert_eq!(p.it.log, ["repaired", "3 = 7"]);
    p.right_click("Damage, row 5").click("Take out here");
    p.type_text("8\n");
    assert_eq!(p.it.log[2..], ["taken out", "5 = 8"]);
    p.it.toasts.undoable("a value was typed");
    p.wait(0.1).type_text("9").click("Undo").type_text("10\n");
    assert_eq!(p.it.log[4..], ["6 = 9", "undone", "6 = 10"]);
}

#[test]
fn an_open_menu_has_the_keys_and_goes_with_escape() {
    let mut p = someone();
    p.click("Damage, row 5").right_click("Damage, row 5");
    p.key(Key::Delete);
    assert!(p.it.log.is_empty() && !p.all("Take out here").is_empty());
    p.key(Key::Escape);
    assert!(p.all("Take out here").is_empty());
    p.type_text("8\n");
    assert_eq!(p.it.log, ["5 = 8"]);
}

#[test]
fn the_keys_open_the_menu_of_the_cursors_row_and_go_through_it() {
    let mut p = someone();
    p.click("Damage, row 5").key_with(SHIFT, Key::F10);
    let line = p.all("Take out here")[0];
    let row = p.all("Damage, row 5")[0];
    assert!((line.min.y - row.max.y).abs() < 12.0, "{line:?}, {row:?}");
    p.key(Key::Enter);
    assert_eq!(p.it.log, ["taken out"]);
    assert!(p.all("Take out here").is_empty());
    // The keyboard is with the table again, whose arrows are its own at once.
    p.key(Key::ArrowDown).type_text("8\n");
    assert_eq!(p.it.log[1..], ["6 = 8"]);
    // The line below, and around to the first; and all of it typed before a frame came.
    let strokes = [Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::Enter];
    let mut events = vec![event(Key::F10, SHIFT, true)];
    events.extend(strokes.map(|k| event(k, Modifiers::NONE, true)));
    events.extend(p.strokes(Key::Num9, Some("9")));
    p.frame(events);
    p.settle().key(Key::Enter);
    assert_eq!(p.it.log[2..], ["sharpened", "7 = 9"]);
    // Escape leaves everything as it is.
    p.key_with(SHIFT, Key::F10).key(Key::Escape);
    assert!(p.all("Take out here").is_empty());
    p.type_text("3\n");
    assert_eq!(p.it.log[4..], ["8 = 3"]);
    // What is half typed is taken first.
    p.type_text("4").key_with(SHIFT, Key::F10).key(Key::Enter);
    assert_eq!(p.it.log[5..], ["9 = 4", "taken out"]);
}

#[test]
fn a_menu_the_pointer_opened_is_gone_through_with_the_arrows() {
    let mut p = someone();
    p.right_click("Damage, row 5");
    p.key(Key::ArrowUp).key(Key::Enter);
    assert_eq!(p.it.log, ["sharpened"]);
    p.type_text("8\n");
    assert_eq!(p.it.log[1..], ["5 = 8"]);
}

#[test]
fn a_double_click_on_a_line_of_a_menu_leaves_what_lies_below_it_alone() {
    let mut p = someone();
    p.right_click("Damage, row 5");
    let line = p.all("Take out here")[0];
    let over = p.all("Damage, row 6")[0];
    let at = line.intersect(over).center();
    assert!(line.contains(at) && over.contains(at), "{line:?}, {over:?}");
    p.double_click_at(at).type_text("8\n");
    assert_eq!(p.it.log, ["taken out", "5 = 8"]);
}

#[test]
fn a_button_takes_what_is_typed_in_a_line_and_leaves_it_the_keyboard() {
    let mut p = someone();
    p.click("Name").type_text("Bow").click("Repair");
    assert_eq!(p.it.log, ["name = Bow", "repaired"]);
    p.type_text("Spear\n");
    assert_eq!(p.it.log[2..], ["name = Spear"]);
}

#[test]
fn a_press_on_another_field_takes_it_from_the_table() {
    for table_first in [false, true] {
        let mut p = someone_with(table_first);
        p.click("Damage, row 3").type_text("7");
        let name = p.all("Name").last().unwrap().center();
        p.move_to(name);
        let mut events = vec![Event::PointerButton {
            pos: name,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }];
        events.extend(p.strokes(Key::Num8, Some("8")));
        p.frame(events);
        p.settle();
        assert_eq!(p.it.log, ["3 = 7"]);
        p.button(PointerButton::Primary, false).type_text("Bow\n");
        assert_eq!(p.it.log[1..], ["name = Bow"], "nothing more in the table");
    }
}

#[test]
fn a_press_on_a_cell_takes_it_from_a_line() {
    for table_first in [false, true] {
        let mut p = someone_with(table_first);
        p.click("Name").type_text("Bow").click("Damage, row 3");
        assert_eq!(p.it.log, ["name = Bow"], "table first: {table_first}");
        p.type_text("7\n");
        assert_eq!(p.it.log[1..], ["3 = 7"], "table first: {table_first}");
    }
}

#[test]
fn a_press_on_empty_ground_takes_it_from_the_table() {
    let mut p = someone();
    p.click("Damage, row 3").click_at(pos2(350.0, 450.0));
    p.type_text("7\n");
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
}

#[test]
fn the_list_of_commands_gives_it_back() {
    let mut p = someone();
    p.click("Damage, row 3").key_with(CTRL, Key::K);
    p.type_text("undo").key(Key::Escape).type_text("7\n");
    assert_eq!(p.it.log, ["3 = 7"]);
    p.key_with(CTRL, Key::K).key_with(CTRL, Key::K);
    p.type_text("8\n");
    assert_eq!(p.it.log[1..], ["4 = 8"]);
    p.key_with(CTRL, Key::K).type_text("keep\n9\n");
    assert_eq!(p.it.log[2..], ["keep", "5 = 9"]);
}

#[test]
fn a_command_that_isnt_found_is_said_to_be_none() {
    let mut p = someone();
    p.key_with(CTRL, Key::K).type_text("zzz");
    let said = p.all("No results");
    assert!(said.iter().any(|r| r.height() > 10.0), "{said:?}");
}

#[test]
fn a_press_beside_the_list_of_commands_gives_it_to_what_is_there() {
    let mut p = someone();
    p.click("Name")
        .key_with(CTRL, Key::K)
        .click("Damage, row 7");
    p.type_text("7\n");
    assert_eq!(p.it.log, ["7 = 7"]);
}

#[test]
fn the_keys_of_a_command_leave_it_where_it_is() {
    let mut p = someone();
    p.click("Name").type_text("Bow").key_with(CTRL, Key::S);
    p.type_text("Spear\n");
    assert_eq!(p.it.log, ["name = Bow", "keep", "name = Spear"]);
    p.click("Damage, row 3").type_text("7");
    p.key_with(CTRL, Key::S).type_text("8\n");
    assert_eq!(p.it.log[3..], ["3 = 7", "keep", "3 = 8"]);
}

/// Egui's text fields cut what is chosen, or all to the line's end, with Ctrl+K.
#[test]
fn a_shortcut_changes_nothing_in_the_text_that_has_the_keyboard() {
    for key in [Key::K, Key::H, Key::U, Key::W] {
        let mut p = someone();
        p.click("Name").key_with(CTRL, key).click("Repair");
        assert_eq!(p.it.log, ["repaired"], "{key:?} in a form");
        let mut p = someone();
        p.click("Damage, row 3").key(Key::Enter).key_with(CTRL, key);
        p.click("Repair");
        assert_eq!(p.it.log, ["repaired"], "{key:?} in a cell");
    }
}

#[test]
fn undo_is_the_text_s_while_something_is_typed_and_the_program_s_after() {
    let mut p = someone();
    p.click("Name").type_text("Bow").key_with(CTRL, Key::Z);
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    p.type_text("Bow\n").type_text("Mace\n");
    assert_eq!(p.it.log, ["name = Bow", "name = Mace"]);
    p.key_with(CTRL, Key::Z);
    assert_eq!(p.told("Name"), ["Bow"]);
    p.key_with(CTRL, Key::Z);
    assert_eq!(p.told("Name"), ["Axe"]);
    assert_eq!(p.it.log[2..], ["undo", "undo"]);
    p.click("Repair");
    assert_eq!(p.it.log[4..], ["repaired"], "nothing was typed meanwhile");
}

#[test]
fn undo_in_a_line_brings_nothing_of_another_thing() {
    let mut p = someone();
    p.click("Name").type_text("Bow\n");
    p.it.weapon = 2;
    p.it.names = vec!["Lantern Moth".to_owned()];
    p.move_to(pos2(350.0, 450.0)).key_with(CTRL, Key::Z);
    assert_eq!(p.told("Name"), ["Lantern Moth"]);
    p.click("Repair");
    assert!(
        !p.it.log.contains(&"name = Axe".to_owned()),
        "{:?}",
        p.it.log
    );
}

#[test]
fn the_program_gives_it_to_the_table() {
    let mut p = someone();
    p.click("Damage, row 3").click_at(pos2(350.0, 450.0));
    p.key(Key::F6).type_text("7\n");
    assert_eq!(p.it.log, ["3 = 7"]);
}

/// A slow frame has many strokes in it: each is for the place the ones before it led to.
#[test]
fn strokes_that_come_at_once_land_as_if_they_came_one_by_one() {
    let mut p = someone();
    p.click("Damage, row 3").click("Name");
    let mut events = Vec::new();
    for (key, text) in [
        (Key::B, Some("B")),
        (Key::Enter, None),
        (Key::F6, None),
        (Key::Num7, Some("7")),
        (Key::Enter, None),
        (Key::Num8, Some("8")),
        (Key::Enter, None),
    ] {
        events.extend(p.strokes(key, text));
    }
    p.frame(events);
    p.settle();
    assert_eq!(p.it.log, ["name = B", "3 = 7", "4 = 8"]);
}

#[test]
fn only_what_leads_elsewhere_waits_where_that_isnt_known_yet() {
    let mut p = someone();
    p.click("Name").key(Key::End);
    p.it.behind = true;
    p.frame(Vec::new());
    p.type_text("s").key(Key::Tab).key(Key::Space);
    // What is typed is seen, and the frames end.
    assert!(p.reads("Axes"));
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    p.it.behind = false;
    p.frame(Vec::new());
    p.settle();
    assert_eq!(p.it.log, ["name = Axes", "repaired"]);
}

#[test]
fn a_button_that_space_presses_is_the_one_it_was_pressed_on() {
    let mut p = someone();
    // Out of the name to the button below it, which Space presses before Tab leaves it.
    p.click("Name");
    let mut events = p.strokes(Key::Tab, None);
    events.extend(p.strokes(Key::Space, Some(" ")));
    events.extend(p.strokes(Key::Tab, None));
    p.frame(events);
    p.settle();
    assert_eq!(p.it.log, ["repaired"]);
}

#[test]
fn what_is_typed_waits_for_what_is_on_its_way() {
    let mut p = someone();
    p.click("Damage, row 3");
    p.it.waits = true;
    p.frame(Vec::new());
    let button = p.all("Repair")[0].center();
    p.type_text("7\n").move_to(button);
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    assert_eq!(p.ctx.input(|i| i.pointer.hover_pos()), Some(button));
    // It is all heard when that is there, in the order it was done.
    p.button(PointerButton::Primary, true)
        .button(PointerButton::Primary, false);
    assert!(p.it.log.is_empty(), "{:?}", p.it.log);
    p.it.waits = false;
    p.frame(Vec::new());
    p.frame(Vec::new());
    p.settle();
    assert_eq!(p.it.log, ["3 = 7", "repaired"]);
}
