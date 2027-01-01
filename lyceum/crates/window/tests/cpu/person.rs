//! What a person does, and what a frame asks of its window.

use egui::{
    pos2, Area, Button, CursorIcon, Key, Modifiers, PointerButton, ScrollArea, TextEdit,
    ViewportCommand,
};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_window::Offscreen;

use crate::program::{open, Program};

#[test]
fn text_is_typed_copied_cut_and_pasted() {
    let mut window = open(String::new(), |text, ui, _| {
        ui.add(TextEdit::singleline(text).hint_text("A name"));
    });
    window.click("A name").type_text("Ashen Glaive");
    assert_eq!(window.app().it, "Ashen Glaive");
    window
        .key_with(Modifiers::COMMAND, Key::A)
        .key_with(Modifiers::COMMAND, Key::C);
    assert_eq!(window.copied(), "Ashen Glaive");
    let by_word = if cfg!(target_os = "macos") {
        Modifiers::ALT
    } else {
        Modifiers::COMMAND
    };
    window
        .key(Key::End)
        .key_with(by_word | Modifiers::SHIFT, Key::ArrowLeft)
        .key_with(Modifiers::COMMAND, Key::X);
    assert_eq!(window.copied(), "Glaive");
    assert_eq!(window.app().it, "Ashen ");
    window.paste("Spear\r\n");
    assert_eq!(window.app().it.trim_end(), "Ashen Spear");
}

#[test]
fn a_click_is_one_of_its_own_and_never_the_second_of_two() {
    let mut window = open(TableState::default(), |state, ui, _| {
        let columns = [Column::new("damage", "Damage")];
        Table::new("weapons", &columns, 9)
            .editable()
            .show(ui, state, |row, _| Cell::new(row.to_string()));
    });
    window.click("Damage, row 4").click("Damage, row 4");
    assert!(!window.app().it.is_typing());
    window.double_click("Damage, row 4");
    assert!(window.app().it.is_typing());
}

#[test]
#[should_panic(expected = "There are: Damage | Damage kind | Add")]
fn a_script_that_finds_nothing_is_told_what_there_is_and_the_likeliest_first() {
    let mut window = open((), |(), ui, _| {
        for name in ["Add", "Damage", "Damage kind"] {
            let _ = ui.button(name);
        }
    });
    window.click("Damage dealt");
}

/// Two buttons, a list that is open over the second, and how often each of the three was pressed.
fn covered() -> Offscreen<Program<[u32; 3]>> {
    open([0; 3], |[weight, damage, listed], ui, _| {
        *weight += u32::from(ui.button("Weight").clicked());
        let under = ui.button("Damage");
        *damage += u32::from(under.clicked());
        if *listed == 0 {
            let list = Area::new("list".into()).fixed_pos(under.rect.min);
            list.show(ui.ctx(), |ui| {
                *listed += u32::from(ui.button("Weight").clicked());
            });
        }
    })
}

#[test]
#[should_panic(expected = "\"Damage\" lies under something else that is open, with: Weight")]
fn what_no_person_could_press_is_not_pressed_by_its_name() {
    covered().click("Damage");
}

/// Buttons of 40 points in a part of 100: the third is cut off, and the fourth out of sight.
fn scrolled() -> Offscreen<Program<Vec<usize>>> {
    open(Vec::new(), |pressed, ui, _| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
            for n in 1..=9 {
                let words = format!("Button {n}");
                if ui.add_sized([80.0, 40.0], Button::new(words)).clicked() {
                    pressed.push(n);
                }
            }
        });
    })
}

#[test]
#[should_panic(expected = "\"Button 4\" is out of sight")]
fn what_has_to_be_scrolled_to_first_is_not_pressed_by_its_name() {
    scrolled().click("Button 4");
}

#[test]
fn what_is_cut_off_is_pressed_where_it_is_seen() {
    let mut window = scrolled();
    window.click("Button 3").click("Button 1");
    assert_eq!(window.app().it, [3, 1]);
}

#[test]
fn what_is_open_is_pressed_first_and_then_what_is_in_the_window() {
    let mut window = covered();
    assert!(window.has("Damage"));
    window.click("Weight");
    assert_eq!(window.app().it, [0, 0, 1]);
    window.click("Weight").click("Damage");
    assert_eq!(window.app().it, [1, 1, 1]);
}

#[test]
fn a_block_that_is_drawn_past_the_edge_grows_for_as_long_as_the_button_is_held() {
    let last = |seconds: f64| {
        let mut window = open(TableState::default(), |state, ui, _| {
            let columns = [Column::new("damage", "Damage")];
            Table::new("weapons", &columns, 100_000)
                .show(ui, state, |row, _| Cell::new(row.to_string()));
        });
        let from = window.find("Damage, row 4").unwrap().center();
        window.move_to(from).press(PointerButton::Primary);
        window.move_to(pos2(from.x, 1000.0)).wait(seconds);
        window.release(PointerButton::Primary);
        assert_eq!(window.app().it.chosen_rows()[0].0, 3);
        window.app().it.chosen_rows()[0].1
    };
    let (short, long) = (last(0.0), last(2.0));
    assert!(short > 40 && long > 2 * short, "{short}, {long}");
}

#[test]
fn what_is_offered_is_found_before_a_thing_of_the_same_name_below_it() {
    let cells = vec!["Crossbow".to_owned(); 9];
    let mut window = open((cells, TableState::default()), |(cells, state), ui, _| {
        let columns = [Column::new("kind", "Kind")];
        let answer = Table::new("rack", &columns, cells.len())
            .editable()
            .offers(&|_, _, _| vec!["Bow".into(), "Crossbow".into()])
            .show(ui, state, |row, _| Cell::new(cells[row].clone()));
        for edit in answer.edits.into_iter().flat_map(|e| e.cells) {
            cells[edit.row] = edit.text;
        }
    });
    window.click("Kind, row 4").type_text("b").click("Crossbow");
    assert_eq!(window.app().it.0, vec!["Crossbow"; 9]);
    window.type_text("b").click("Bow").type_text("b");
    window.click("Crossbow");
    assert_eq!(window.app().it.1.cursor(), (3, 0), "no cell was pressed");
    assert_eq!(window.app().it.0[3], "Crossbow");
}

#[test]
fn a_program_s_own_keys_work_with_what_is_held() {
    let mut window = open(0, |sent, ui, _| {
        let keys = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        if ui.input_mut(|i| i.consume_shortcut(&keys)) {
            *sent += 1;
        }
    });
    window.key(Key::S);
    assert_eq!(window.app().it, 0);
    window.key_with(Modifiers::COMMAND, Key::S);
    assert_eq!(window.app().it, 1);
}

#[test]
fn a_link_is_opened_the_title_is_set_and_the_pointer_has_its_shape() {
    let mut window = open(String::new(), |text, ui, _| {
        ui.hyperlink_to("What the marks mean", "https://example.org/marks");
        ui.add(TextEdit::singleline(text).hint_text("A name"));
        if ui.button("Go to May").clicked() {
            let title = ViewportCommand::Title("The Shattered Coast, May".to_owned());
            ui.ctx().send_viewport_cmd(title);
        }
    });
    window.move_to("A name");
    assert_eq!(window.cursor(), CursorIcon::Text);
    window.click("What the marks mean");
    assert_eq!(window.links(), ["https://example.org/marks"]);
    assert_eq!(window.cursor(), CursorIcon::PointingHand);
    window.click("Go to May");
    assert_eq!(window.title(), "The Shattered Coast, May");
    assert_eq!(window.cursor(), CursorIcon::Default);
}

#[test]
fn the_program_can_have_something_copied_cut_and_pasted() {
    let mut window = open(String::from("Ember Ward"), |text, ui, _| {
        ui.add(TextEdit::singleline(text));
        for (key, command) in [
            (Key::F1, ViewportCommand::RequestCopy),
            (Key::F2, ViewportCommand::RequestCut),
            (Key::F3, ViewportCommand::RequestPaste),
        ] {
            if ui.input(|i| i.key_pressed(key)) {
                ui.ctx().send_viewport_cmd(command);
            }
        }
    });
    window
        .click("Ember Ward")
        .key_with(Modifiers::COMMAND, Key::A);
    window.key(Key::F1);
    assert_eq!(window.copied(), "Ember Ward");
    window.key(Key::F2);
    assert_eq!(window.app().it, "");
    window.key(Key::F3).key(Key::F3);
    assert_eq!(window.app().it, "Ember WardEmber Ward");
}

#[test]
fn what_a_person_made_larger_stays_so_in_a_window_of_another_size() {
    let mut window = open((), |(), ui, _| {
        ui.label("Weight");
    });
    let small = window.find("Weight").expect("it is shown").width();
    window.key_with(Modifiers::COMMAND, Key::Plus);
    assert!(window.ctx().zoom_factor() > 1.0);
    window.resize([700, 500], 1.0);
    assert!(window.ctx().zoom_factor() > 1.0);
    let points = window.find("Weight").expect("it is shown").width();
    assert!((points - small).abs() <= 1.0, "as wide in points");
}
