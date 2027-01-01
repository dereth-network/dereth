//! Panes and their borders.

use egui::{vec2, Rect, Ui};
use lyceum_widgets::split::{Panes, Split};

use crate::common::Person;

/// Three panes side by side, the middle one taking the rest.
#[derive(Default)]
struct Window {
    panes: Panes,
    places: Vec<(String, Rect)>,
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        self.places.clear();
        let places = &mut self.places;
        Split::across()
            .pane("list", 200.0)
            .rest("table")
            .pane("form", 300.0)
            .show(ui, &mut self.panes, |ui, name| {
                places.push((name.to_owned(), ui.max_rect()));
            });
    }

    /// How wide the panes are.
    fn wide(&self) -> Vec<f32> {
        self.places.iter().map(|(_, r)| r.width()).collect()
    }
}

fn someone(width: f32) -> Person<Window> {
    Person::new([width, 400.0], Window::default(), Window::draw)
}

#[test]
fn the_middle_takes_what_the_others_leave() {
    let p = someone(1010.0);
    assert_eq!(p.it.wide(), [200.0, 500.0, 300.0]);
    let narrow = someone(500.0);
    let wide = narrow.it.wide();
    assert_eq!(wide.iter().sum::<f32>(), 490.0, "{wide:?}");
    assert!(wide.iter().all(|w| *w >= 80.0), "none is lost: {wide:?}");
}

#[test]
fn a_border_sizes_the_pane_beside_it_and_a_double_click_puts_it_back() {
    let mut p = someone(1010.0);
    let border = p.at("border of list");
    p.drag(border, border + vec2(60.0, 0.0));
    assert_eq!(p.it.wide(), [260.0, 440.0, 300.0]);
    let border = p.at("border of form");
    p.drag(border, border + vec2(60.0, 0.0));
    assert_eq!(p.it.wide(), [260.0, 500.0, 240.0]);
    p.wait(1.0).double_click("border of form");
    assert_eq!(p.it.wide(), [260.0, 440.0, 300.0]);
    // Drawn over another pane it stops at the least that one needs.
    let border = p.at("border of list");
    p.wait(1.0).drag(border, border - vec2(500.0, 0.0));
    assert_eq!(p.it.wide()[0], 80.0);
}

#[test]
fn a_border_stops_where_the_middle_has_its_least() {
    let mut p = someone(1010.0);
    let border = p.at("border of list");
    p.drag(border, border + vec2(700.0, 0.0));
    assert_eq!(p.it.wide(), [540.0, 160.0, 300.0], "the form is left alone");
}

#[test]
fn a_closed_pane_gives_its_room_and_has_its_size_when_it_opens_again() {
    let mut p = someone(1010.0);
    let border = p.at("border of form");
    p.drag(border, border - vec2(50.0, 0.0));
    p.it.panes.open("form", false);
    assert!(!p.it.panes.is_open("form"));
    let kept = serde_json::to_string(&p.it.panes).unwrap();
    p.move_to(egui::pos2(10.0, 10.0));
    assert_eq!(p.it.wide(), [200.0, 805.0]);

    let mut p = someone(1010.0);
    p.it.panes = serde_json::from_str(&kept).unwrap();
    p.it.panes.open("form", true);
    p.move_to(egui::pos2(10.0, 10.0));
    assert_eq!(p.it.wide(), [200.0, 450.0, 350.0]);
}
