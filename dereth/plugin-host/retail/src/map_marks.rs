//! The plugins' points and lines on the retail client's map (`overlay.map`), a shown journey's
//! line among them, placed as the map places its own markers.
//!
//! - **Placement.** A place's map coordinates go across the area the map's markers go on as the
//!   map puts its own: `left + trunc((ew × 10 + 1024) × width / 2048)` across and
//!   `top + trunc((2047 − (ns × 10 + 1024)) × height / 2048)` down, the area's width and height
//!   counted inclusive of both edges; then from the corner of what holds the markers on the
//!   screen.
//! - **Off the map:** a place indoors (no map coordinates) or outside the area.
//! - **Drawn** as the plugins' marks are on every interface's map
//!   ([`dereth_plugin_ui::marks::map_glyphs`]): a point a square of four pixels, a line a band of
//!   them between its points, the label over the first; none while the map is not shown.

use dereth_client_sdk::plugins::overlay::{Kind, Overlays};
use dereth_client_sdk::plugins::places;
use dereth_plugin_ui::marks::MapMark;
use dereth_plugin_ui::Glyph;

/// The client's map as it stands this frame: where what holds its markers starts on the screen,
/// the area its markers go on (left, top, right, bottom, inclusive, from that corner), and
/// whether it is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPanel {
    pub origin: (i32, i32),
    pub area: (i32, i32, i32, i32),
    pub shown: bool,
}

/// Where map coordinates `(ns, ew)` fall on the screen on `map`; none off the area.
#[must_use]
pub fn map_point(map: &MapPanel, ns: f64, ew: f64) -> Option<(i32, i32)> {
    let (x0, y0, x1, y1) = map.area;
    if x1 < x0 || y1 < y0 {
        return None;
    }
    // In doubles, multiplied then added, as the map does.
    #[allow(clippy::suboptimal_flops)] // LINT-OK: two separate roundings, as the map does.
    let biased = |v: f64| v * 10.0 + 1024.0;
    let (w, h) = (f64::from(x1 - x0 + 1), f64::from(y1 - y0 + 1));
    let x = x0 + dereth_client_sdk::num::to_i32_f64(biased(ew) * w / 2048.0);
    let y = y0 + dereth_client_sdk::num::to_i32_f64((2047.0 - biased(ns)) * h / 2048.0);
    ((x0..=x1).contains(&x) && (y0..=y1).contains(&y))
        .then_some((map.origin.0 + x, map.origin.1 + y))
}

/// The map coordinates `(ns, ew)` of the screen's pixel `(x, y)` on `map`: the middle of the
/// pixel, so a place told there is drawn on that pixel ([`map_point`]); none off the area its
/// markers go on, or where that is off the world.
#[must_use]
pub fn map_place(map: &MapPanel, x: i32, y: i32) -> Option<(f64, f64)> {
    let (x0, y0, x1, y1) = map.area;
    let (x, y) = (x - map.origin.0, y - map.origin.1);
    if x1 < x0 || y1 < y0 || !(x0..=x1).contains(&x) || !(y0..=y1).contains(&y) {
        return None;
    }
    let (w, h) = (f64::from(x1 - x0 + 1), f64::from(y1 - y0 + 1));
    let ew = ((f64::from(x - x0) + 0.5) * 2048.0 / w - 1024.0) / 10.0;
    let ns = (2047.0 - (f64::from(y - y0) + 0.5) * 2048.0 / h - 1024.0) / 10.0;
    places::from_coords(ns, ew, 0.0).map(|_| (ns, ew))
}

/// Every plugin's points and lines on the map this frame, as the interfaces' maps take them.
#[must_use]
pub fn map_marks(overlays: &Overlays) -> Vec<MapMark> {
    overlays
        .markers
        .iter()
        .filter(|m| m.kind == Kind::Map)
        .map(|m| MapMark {
            points: m.points.iter().filter_map(places::coords).collect(),
            line: m.line,
            label: m.label.clone(),
            color: m.color,
        })
        .collect()
}

/// The points and lines on `map` (shown or not: the caller asks).
#[must_use]
pub fn map_glyphs(marks: &[MapMark], map: &MapPanel) -> Vec<Glyph> {
    dereth_plugin_ui::marks::map_glyphs(marks, &|ns, ew| map_point(map, ns, ew))
}

/// One thing a test looks at on the map: what it is, where it falls on the screen (none off the
/// map), and its colour.
pub type MapLook = (String, Option<(i32, i32)>, u32);

/// What a test looks at on the map: each mark's points (and a line's middles between them), by
/// its label, where each falls on the screen (none off the map), in its colour.
#[must_use]
pub fn map_looks(overlays: &Overlays, map: &MapPanel) -> Vec<MapLook> {
    let mut out = Vec::new();
    for m in overlays.markers.iter().filter(|m| m.kind == Kind::Map) {
        let label = if m.label.is_empty() {
            "(no label)".to_owned()
        } else {
            m.label.clone()
        };
        let color = m.color & 0xFF_FFFF;
        // Indoors a place has no map coordinates: off the map.
        let at: Vec<Option<(i32, i32)>> = m
            .points
            .iter()
            .map(|p| places::coords(p).and_then(|(ns, ew)| map_point(map, ns, ew)))
            .collect();
        for (i, p) in at.iter().enumerate() {
            out.push((format!("{label} point {}", i + 1), *p, color));
            if m.line {
                if let (Some(a), Some(Some(b))) = (p, at.get(i + 1)) {
                    out.push((
                        format!("{label} line {}", i + 1),
                        Some(((a.0 + b.0) / 2, (a.1 + b.1) / 2)),
                        color,
                    ));
                }
            }
        }
    }
    out
}

/// A test's look at the map's points and lines as drawn, by the frame read back after them
/// (`after`): each drawn where its pixel has its colour, hidden where something else is there, or
/// off the map.
#[must_use]
pub fn map_seen(looks: &[MapLook], after: &(u32, u32, Vec<u8>)) -> Vec<String> {
    looks
        .iter()
        .map(|(what, at, color)| {
            match at.and_then(|(x, y)| Some((u32::try_from(x).ok()?, u32::try_from(y).ok()?))) {
                Some(p) => {
                    let got = crate::draw::colours_at(after, &[p])[0];
                    format!(
                        "map: look: {what} {} at {},{}",
                        if got == Some(*color) {
                            "drawn"
                        } else {
                            "hidden"
                        },
                        p.0,
                        p.1
                    )
                }
                None => format!("map: look: {what} off the map"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{map_place, map_point, MapPanel};

    const MAP: MapPanel = MapPanel {
        origin: (500, 100),
        area: (6, 8, 247, 258),
        shown: true,
    };

    #[test]
    fn a_place_goes_on_the_map_as_the_map_places_its_own_markers() {
        // The middle of the world: 1024 tenths in, of 2048 across 242 and down 251 pixels.
        assert_eq!(
            map_point(&MAP, 0.0, 0.0),
            Some((500 + 6 + 121, 100 + 8 + 125))
        );
        // Holtburg (42.5N 33.8E): north is up, east is right.
        let (x, y) = map_point(&MAP, 42.5, 33.8).expect("on the map");
        assert_eq!((x - 500, y - 100), (6 + 160, 8 + 73));
        // Past the world's edge: off the map.
        assert_eq!(map_point(&MAP, 0.0, 103.0), None);
        assert_eq!(map_point(&MAP, -103.0, 0.0), None);
    }

    #[test]
    fn a_press_on_the_map_is_the_place_a_marker_there_is_drawn_on() {
        // Every pixel of the area, told as a place, goes back on that pixel; only the outermost,
        // past the world's edge, is no place.
        let mut told = 0;
        for y in (100 + 8..=100 + 258).step_by(7) {
            for x in (500 + 6..=500 + 247).step_by(5) {
                if let Some((ns, ew)) = map_place(&MAP, x, y) {
                    assert_eq!(map_point(&MAP, ns, ew), Some((x, y)), "{x},{y}");
                    told += 1;
                } else {
                    assert!(
                        x <= 500 + 6 + 1
                            || x >= 500 + 247 - 1
                            || y <= 100 + 8 + 1
                            || y >= 100 + 258 - 1,
                        "{x},{y} is inside the world"
                    );
                }
            }
        }
        assert!(told > 1000, "{told}");
        // Holtburg's pixel is near Holtburg.
        let (ns, ew) = map_place(&MAP, 500 + 6 + 160, 100 + 8 + 73).expect("on the map");
        assert!(
            (ns - 42.5).abs() < 0.5 && (ew - 33.8).abs() < 0.5,
            "{ns} {ew}"
        );
        // Off the area: its margin and past it.
        assert_eq!(map_place(&MAP, 500 + 5, 100 + 100), None);
        assert_eq!(map_place(&MAP, 500 + 100, 100 + 259), None);
    }
}
