//! Icons as they are drawn.

use dereth_primitives::DataId;
use egui::Rect;
use lyceum_desk::Page;
use lyceum_window::{Gpu, Needs};

use crate::files::{before, of, picture};
use crate::small::{at, open_with, write, Scratch, Window, FORGED, HARVESTED};
use crate::toy::Toy;

const AXE: u32 = 0x0600_1111;
const RED: [u8; 3] = [200, 40, 40];
const BLUE: [u8; 3] = [40, 40, 200];

/// How many points in `rect` are of this color.
fn points(w: &Window, rect: Rect, color: [u8; 3]) -> usize {
    let picture = w.picture().expect("the card gives it back");
    // LINT-OK: points in the picture.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [x0, y0, x1, y1] = [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(|v| v as u32);
    let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    let is = |(x, y): &(u32, u32)| {
        let point = picture.at(*x, *y);
        point.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 8)
    };
    all.filter(is).count()
}

#[test]
fn a_thing_is_seen_with_the_icon_the_files_of_the_month_have() {
    let gpu = Gpu::alone(&Needs::default()).expect("this test needs a graphics card");
    let s = Scratch::new();
    write(&s);
    let rows = std::fs::read_to_string(s.path().join("small/base/rows.toml")).expect("the rows");
    let named = "string.Name = \"Short Axe\"\n";
    let rows = rows.replace(named, &format!("{named}did.Icon = {AXE}\n"));
    s.put("small/base/rows.toml", &rows);
    // The same picture is blue until the harvest, and red from then on.
    let village = |color| {
        let mut toy = Toy::village();
        toy.put_portal(DataId(AXE), picture(DataId(AXE), 32, color));
        toy
    };
    let mut places = of(&s, &village(RED));
    before(&s, &mut places, &village(BLUE));
    let mut w = open_with(&gpu, &s, Some(places));
    for (month, is, isnt) in [(FORGED, BLUE, RED), (HARVESTED, RED, BLUE), (0, BLUE, RED)] {
        at(&mut w, month, &Page::list("kind:thing"));
        // The names are in order: the short axe is the last.
        let last = if month == FORGED { 4 } else { 3 };
        let row = |n: usize| w.find(&format!("Name, row {n}")).expect("a thing");
        let near = points(&w, row(last), is);
        assert!(near > 300, "{near} points in the month {month}");
        assert_eq!(points(&w, row(last), isnt), 0, "{month}");
        assert_eq!(points(&w, row(last - 1), is), 0, "it has none");
    }
}
