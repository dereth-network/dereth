//! What a screen reader is told of the things that the widgets draw themselves.

use std::collections::HashMap;

use egui::accesskit::Role;
use egui::{Context, RawInput, Ui};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::months::{Month, Months, MonthsState};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::theme;

/// Everything with a name in one frame, and what kind of thing it is a part of.
fn parts(draw: impl FnMut(&mut Ui)) -> Vec<(String, Role)> {
    let ctx = Context::default();
    theme::put_on(&ctx);
    ctx.enable_accesskit();
    let mut out = ctx.run_ui(RawInput::default(), draw);
    let tree = out.platform_output.accesskit_update.take().unwrap();
    out.drop_without_applying_deltas();
    let mut wholes = HashMap::new();
    for (_, whole) in &tree.nodes {
        for part in whole.children() {
            let other = wholes.insert(*part, whole.role());
            assert_eq!(other, None, "a thing is a part of one other");
        }
    }
    let named =
        |(id, n): &(_, egui::accesskit::Node)| Some((n.label()?.to_owned(), *wholes.get(id)?));
    tree.nodes.iter().filter_map(named).collect()
}

#[test]
fn what_a_widget_draws_itself_is_a_part_of_it() {
    let all = parts(|ui| {
        let months = [Month {
            year: 1999,
            month: 11,
            ..Month::default()
        }];
        Months::new("months", &months).show(ui, &mut MonthsState::default());
        ui.columns(2, |ui| {
            let entry = |row| match row {
                0 => Entry::new("Polearms").head(),
                _ => Entry::new("Ashen Glaive"),
            };
            List::new("kinds", 2).show(&mut ui[0], &mut ListState::default(), entry);
            let columns = [Column::new("damage", "Damage")];
            Table::new("weapons", &columns, 1).show(
                &mut ui[1],
                &mut TableState::default(),
                |_, _| Cell::new("24"),
            );
        });
    });
    for (part, whole) in [
        ("Nov 1999", Role::Slider),
        ("Polearms", Role::List),
        ("Ashen Glaive", Role::List),
        ("24", Role::Table),
    ] {
        assert!(
            all.contains(&(part.to_owned(), whole)),
            "{part} is none of the parts of the {whole:?}: {all:?}"
        );
    }
}
