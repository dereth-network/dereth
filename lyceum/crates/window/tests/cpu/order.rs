//! What a person does while the program is busy comes in at once, and nothing of it is lost or ends
//! up elsewhere.

use egui::accesskit::Role;
use egui::{pos2, Key, Modifiers};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::palette::{Command, Palette, PaletteState};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::value::Whole;
use lyceum_window::{At, Offscreen};

use crate::program::{open, Program};

/// A weapon's form.
#[derive(Default)]
struct Form {
    state: FormState,
    damage: i64,
    weight: i64,
}

fn form() -> Offscreen<Program<Form>> {
    open(Form::default(), |form, ui, _| {
        let kind = Whole::new();
        for (name, value) in [("Damage", &mut form.damage), ("Weight", &mut form.weight)] {
            let answer = Field::new(name, name).whole(ui, &mut form.state, *value, &kind);
            if let Some(set) = answer.set {
                *value = set;
            }
        }
    })
}

fn field(name: &str) -> At {
    At::role(Role::TextInput, name)
}

/// Weapons in a table, and what can be done with them.
#[derive(Default)]
struct Weapons {
    table: TableState,
    palette: PaletteState,
    /// The values that were typed, by their rows.
    typed: Vec<(usize, String)>,
    done: Vec<&'static str>,
}

fn weapons() -> Offscreen<Program<Weapons>> {
    open(Weapons::default(), |it, ui, _| {
        let columns = [Column::new("damage", "Damage")];
        let typed = &it.typed;
        let answer =
            Table::new("weapons", &columns, 40)
                .editable()
                .show(ui, &mut it.table, |row, _| {
                    let last = typed.iter().rev().find(|(r, _)| *r == row);
                    last.map_or(Cell::new("0"), |(_, text)| Cell::new(text.clone()))
                });
        for e in answer.edits.into_iter().flat_map(|e| e.cells) {
            it.typed.push((e.row, e.text));
        }
        let commands = [Command::new("find", "Find a weapon")];
        let ctx = ui.ctx().clone();
        if Palette::new(&commands)
            .show(&ctx, &mut it.palette)
            .is_some()
        {
            it.done.push("find");
        }
    })
}

#[test]
fn what_is_typed_before_a_click_stays_where_it_was_typed() {
    let mut window = form();
    window.click(field("Damage")).busy(|w| {
        w.type_text("35").click(field("Weight")).type_text("7\n");
    });
    let it = &window.app().it;
    assert_eq!((it.damage, it.weight), (35, 7));

    let mut window = weapons();
    window.click("Damage, row 2").busy(|w| {
        w.type_text("35").click("Damage, row 9").type_text("7\n");
    });
    let typed = &window.app().it.typed;
    assert_eq!(*typed, [(1, "35".to_owned()), (8, "7".to_owned())]);
}

#[test]
fn what_is_typed_before_a_tab_stays_where_it_was_typed() {
    let mut window = form();
    window.click(field("Damage")).busy(|w| {
        w.type_text("5\t6\t");
    });
    let it = &window.app().it;
    assert_eq!((it.damage, it.weight), (5, 6));
}

#[test]
fn a_quick_click_is_one() {
    let mut window = open(ListState::default(), |state, ui, _| {
        List::new("creatures", 9).show(ui, state, |row| Entry::new(format!("Creature {row}")));
    });
    window.busy(|w| {
        w.click("Creature 5");
    });
    assert_eq!(window.app().it.cursor(), 5);
}

#[test]
fn a_press_is_where_it_was_made_and_with_the_keys_that_were_held_then() {
    let mut window = weapons();
    let (from, to) = (pos2(60.0, 60.0), pos2(60.0, 200.0));
    window.click("Damage, row 1").busy(|w| {
        w.hold(Modifiers::SHIFT).move_to(from);
        w.press(egui::PointerButton::Primary)
            .hold(Modifiers::NONE)
            .release(egui::PointerButton::Primary)
            .move_to(to);
    });
    let chosen = window.app().it.table.chosen_rows();
    assert_eq!(chosen, [(0, 1)], "the block grew to where the press was");
}

#[test]
fn what_is_typed_after_a_shortcut_goes_where_the_shortcut_leads() {
    let mut window = weapons();
    window.click("Damage, row 2").busy(|w| {
        w.key_with(Modifiers::COMMAND, Key::K).type_text("find\n");
    });
    let it = &window.app().it;
    assert_eq!(it.done, ["find"]);
    assert!(it.typed.is_empty(), "{:?}", it.typed);
}
