//! The rows of a table that stand out: the ones the program names, whatever their marks are.

use egui::{Color32, Context, RawInput, Shape, Theme};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::theme::{self, Look, Mark, DARK, LIGHT};

/// The marks of the first rows.
const MARKS: [Option<Mark>; 6] = [
    None,
    Some(Mark::New),
    None,
    Some(Mark::Changed),
    None,
    Some(Mark::Gone),
];

/// What lies under the rows of a table with these washed, from the top: colors as wide as a row.
fn grounds(dark: bool, washed: Option<&dyn Fn(usize) -> bool>) -> Vec<Color32> {
    let ctx = Context::default();
    theme::put_on(&ctx);
    ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
    let columns = [Column::new("name", "Name").width(300.0)];
    let marks = |row: usize| MARKS[row];
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let mut table = Table::new("weapons", &columns, MARKS.len()).marks(&marks);
        if let Some(washed) = washed {
            table = table.washed(washed);
        }
        table.show(ui, &mut TableState::default(), |row, _| {
            Cell::new(row.to_string())
        });
    });
    let shapes = out.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Rect(r) if r.rect.width() > 300.0 && r.rect.height() == theme::ROW => {
            Some((r.rect.min.y, r.fill))
        }
        _ => None,
    });
    let mut all: Vec<_> = shapes.collect();
    out.drop_without_applying_deltas();
    all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    all.into_iter().map(|(_, fill)| fill).collect()
}

fn light(look: &Look, mark: Mark) -> Color32 {
    look.tone(mark).wash.gamma_multiply(0.55)
}

#[test]
fn a_mark_alone_washes_no_row() {
    assert_eq!(grounds(false, None), []);
}

#[test]
fn a_washed_row_has_the_color_of_its_mark() {
    for (dark, look) in [(false, &LIGHT), (true, &DARK)] {
        let some = |row: usize| row == 1 || row == 4;
        let colors = [Mark::New, Mark::Changed].map(|m| light(look, m));
        assert_eq!(grounds(dark, Some(&some)), colors);
        assert_eq!(grounds(dark, Some(&|_| true)).len(), MARKS.len());
    }
}
