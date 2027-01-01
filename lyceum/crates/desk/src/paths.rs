//! The line a page asks for a file or a folder in: its path is typed there, or it is chosen in the
//! system's own dialog.

use egui::{vec2, Button, Rect, Ui};
use lyceum_widgets::field::{Field, FormState};
use lyceum_window::{browse, Browse};

use crate::draw;
use crate::panel::{Now, Wish};

/// How wide the line gets, its button's place at the end among it.
pub(crate) const WIDEST: f32 = 820.0;
const BUTTON: f32 = 84.0;
const GAP: f32 = 8.0;

/// The line `field` of `form` with the path `is` in it, and a button that has the person choose
/// `what`. Each that was typed or chosen, as `read` takes it.
pub(crate) fn asked<T>(
    ui: &mut Ui,
    now: &Now<'_>,
    form: &mut FormState,
    (field, is): (Field<'_>, &str),
    what: Browse,
    read: impl Fn(&str) -> Result<T, String>,
) -> Vec<T> {
    let whole = ui.available_rect_before_wrap();
    let whole = whole.with_max_x(whole.max.x.min(whole.min.x + WIDEST));
    let mut line = draw::area(ui, whole.with_max_x(whole.max.x - BUTTON - GAP));
    let typed = field.text_as(&mut line, form, is, &read);
    let high = ui.spacing().interact_size.y;
    let line = line.min_rect();
    let place = Rect::from_min_size(
        egui::pos2(
            line.max.x + GAP,
            typed.response.rect.center().y - high / 2.0,
        ),
        vec2(BUTTON, high),
    );
    let id = ui.id().with(("browse", &what.title));
    let busy = now.is_busy();
    let button = ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            ui.add_sized(place.size(), Button::new("Browse…")).clicked()
        })
    });
    ui.advance_cursor_after_rect(line.union(place));
    if button.inner.inner {
        browse::ask(ui.ctx(), id, what);
    }
    let mut out: Vec<T> = typed.set.into_iter().collect();
    for path in browse::chosen(ui.ctx(), id).into_iter().flatten() {
        match read(&path.display().to_string()) {
            Ok(path) => out.push(path),
            Err(why) => now.wish(Wish::Warn(draw::capital(&why))),
        }
    }
    out
}
