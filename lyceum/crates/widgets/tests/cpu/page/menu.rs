//! Menus, and boxes to tick in them and outside.

use egui::{Key, Ui};
use lyceum_widgets::menu;
use lyceum_widgets::tick::tick;

use crate::common::Person;

/// A thing with a menu, and a box beside it.
#[derive(Default)]
struct Boar {
    kept: bool,
    tame: bool,
    shown: bool,
    done: Vec<&'static str>,
}

impl Boar {
    fn draw(&mut self, ui: &mut Ui) {
        let thing = ui.button("Marsh Boar");
        let picked = menu::on(&thing, |ui| {
            let mut picked = None;
            if ui.button("Take out here").clicked() {
                picked = Some("taken out");
            }
            tick(ui, &mut self.kept, "Keep it for good");
            tick(ui, &mut self.tame, "Tame");
            menu::submenu(ui, "Make another", |ui| {
                if ui.button("Like this one").clicked() {
                    picked = Some("another");
                }
            });
            picked
        });
        self.done.extend(picked.flatten());
        tick(ui, &mut self.shown, "Show what was taken out");
    }
}

fn someone() -> Person<Boar> {
    Person::new([500.0, 400.0], Boar::default(), Boar::draw)
}

const LINES: [&str; 4] = ["Take out here", "Keep it for good", "Tame", "Make another"];

#[test]
fn a_box_is_ticked_by_a_press_and_by_the_space_bar() {
    let mut p = someone();
    let name = "Show what was taken out";
    assert!(!p.ticked(name));
    p.click(name);
    assert!(p.it.shown && p.ticked(name));
    // The thing with the menu is the first stop, the box the second.
    p.key(Key::Tab).key(Key::Tab).key(Key::Space);
    assert!(!p.it.shown && !p.ticked(name));
}

#[test]
fn the_lines_of_a_menu_are_as_wide_as_it_and_leave_no_gap() {
    let mut p = someone();
    p.right_click("Marsh Boar");
    let lines = LINES.map(|l| p.all(l)[0]);
    for two in lines.windows(2) {
        assert_eq!(two[0].x_range(), two[1].x_range());
        assert_eq!(two[0].max.y, two[1].min.y);
    }
}

#[test]
fn a_menu_stays_for_the_next_box_and_goes_when_something_is_chosen() {
    let mut p = someone();
    p.right_click("Marsh Boar").click("Keep it for good");
    p.click("Tame");
    assert!(p.it.kept && p.it.tame && p.sees("Take out here"));
    p.click("Take out here");
    assert_eq!(p.it.done, ["taken out"]);
    assert!(!p.sees("Tame"));
}

#[test]
fn a_line_opens_another_menu_and_what_is_chosen_there_closes_both() {
    let mut p = someone();
    p.right_click("Marsh Boar");
    p.move_to(p.at("Make another"));
    p.click("Like this one");
    assert_eq!(p.it.done, ["another"]);
    assert!(!p.sees("Take out here") && !p.sees("Like this one"));
}

#[test]
fn a_press_elsewhere_closes_a_menu_also_from_a_box() {
    let mut p = someone();
    p.right_click("Marsh Boar").click("Tame");
    p.click_at(egui::pos2(450.0, 350.0));
    assert!(!p.sees("Tame"));
}
