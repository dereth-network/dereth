//! Behaviour: none (this client's own map pages' picture of a world whose land is its own)

use super::*;
use dereth_assets::world::CellLandblock;
use dereth_primitives::DataId;

/// The window's own placement of a marker of no size at map coordinates `(ew, ns)`.
fn place(bx: MarkerBox, ew: f64, ns: f64) -> (i64, i64) {
    let biased = |c: f64| c * 10.0 + 1024.0;
    #[allow(clippy::cast_possible_truncation)]
    let x = bx.x0 as i64 + (biased(ew) * bx.w() / 2048.0) as i64;
    #[allow(clippy::cast_possible_truncation)]
    let y = bx.y0 as i64 + ((2047.0 - biased(ns)) * bx.h() / 2048.0) as i64;
    (x, y)
}

/// The map coordinates a player in global land cell `(lx, ly)` is shown at.
fn coords(lx: i64, ly: i64) -> (f64, f64) {
    (
        (lx - 1024) as f64 * 0.1 + 0.5,
        (ly - 1024) as f64 * 0.1 + 0.5,
    )
}

#[test]
fn a_player_marker_lands_on_the_box_pixel_that_shows_its_cell() {
    let bx = SHIPPED;
    for lx in (0..2040).step_by(7) {
        for ly in (0..2040).step_by(11) {
            let (ew, ns) = coords(lx, ly);
            let (x, y) = place(bx, ew, ns);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, y) = (x as usize, y as usize);
            if !bx.holds(x, y) {
                continue;
            }
            let ((e0, e1), (n0, n1)) = bx.cells_of(x, y);
            // The cell's middle lies in the span the pixel shows, give or take the half
            // cell a marker can stand from its cell's middle.
            let (cx, cy) = (lx as f64 + 0.5, ly as f64 + 0.5);
            assert!(e0 - 0.5 <= cx && cx <= e1 + 0.5, "east {lx}: {e0}..{e1}");
            assert!(n0 - 0.5 <= cy && cy <= n1 + 0.5, "north {ly}: {n0}..{n1}");
        }
    }
}

/// The box is the one the map window's note binding gives its picture.
#[test]
fn the_shipped_box_is_the_map_windows_own() {
    let area = dereth_ui_screens::mapradar::map::SHIPPED_NOTE_BINDING.2;
    let at = |v: i32| usize::try_from(v).expect("on the picture");
    assert_eq!(
        SHIPPED,
        MarkerBox {
            x0: at(area.x0),
            x1: at(area.x1),
            y0: at(area.y0),
            y1: at(area.y1),
        }
    );
}

/// Land taking a fifth of the world's width is shown by the pages stretched five times, and
/// AC2's land about 1.4 times; the picture is made twice as large again as that, for an
/// interface drawn twice as large: AC2's four times. Land filling the world is made twice its
/// size; no more than the most however small the land.
#[test]
fn the_picture_is_made_twice_as_large_as_the_pages_stretch_the_land() {
    assert_eq!(enlargement(4374.0, 6123.0), 4, "AC2's land");
    assert_eq!(enlargement(3100.0, 6123.0), 4, "1.98 times, rounded up");
    assert_eq!(enlargement(3000.0, 6123.0), 6, "2.04 times, rounded up");
    assert_eq!(enlargement(6123.0, 6123.0), 2);
    assert_eq!(enlargement(1224.6, 6123.0), MOST_ENLARGED);
    assert_eq!(enlargement(10.0, 6123.0), MOST_ENLARGED);
    assert_eq!(enlargement(0.0, 6123.0), 2);
}

/// An enlarged picture's box is the same part of it: each of the box's pixels the block of
/// pixels it became, so the land under each is the same.
#[test]
fn an_enlarged_box_covers_the_pixels_its_pixels_became() {
    let bx = SHIPPED.scaled(5);
    assert_eq!((bx.x0, bx.x1, bx.y0, bx.y1), (30, 1239, 40, 1294));
    let (a, b) = (SHIPPED.cells_of(100, 100), bx.cells_of(500, 500));
    assert!((a.0 .0 - b.0 .0).abs() < 1e-9 && (a.1 .1 - b.1 .1).abs() < 1e-9);
    assert_eq!(SHIPPED.scaled(1), SHIPPED);
}

/// Enlarging keeps a plain picture plain and its size times the enlargement, and blends
/// across an edge rather than stepping.
#[test]
fn an_enlarged_picture_is_k_times_the_size_and_blended() {
    let (w, h) = (4, 2);
    // The left half black, the right half white.
    let rgb: Vec<u8> = (0..w * h)
        .flat_map(|i| [if i % w < 2 { 0 } else { 255 }; 3])
        .collect();
    let big = enlarge(&rgb, (w, h), 4);
    assert_eq!(big.len(), w * 4 * h * 4 * 3);
    let at = |x: usize, y: usize| big[(y * w * 4 + x) * 3];
    assert_eq!(at(0, 0), 0);
    assert_eq!(at(15, 7), 255);
    let edge: Vec<u8> = (4..12).map(|x| at(x, 3)).collect();
    assert!(edge.windows(2).all(|p| p[0] <= p[1]), "{edge:?}");
    assert!(edge.iter().any(|&v| v > 0 && v < 255), "blended: {edge:?}");
}

#[test]
fn the_box_runs_west_to_east_and_north_to_south() {
    let bx = SHIPPED;
    let ((w0, _), (_, n_top)) = bx.cells_of(bx.x0, bx.y0);
    let ((_, e1), (s0, _)) = bx.cells_of(bx.x1, bx.y1);
    assert!(w0 < 0.0 && e1 > 2040.0, "{w0} {e1}");
    assert!(n_top > 2040.0 && s0 < 0.0, "{n_top} {s0}");
    // Spans tile the box with no gap.
    assert_eq!(
        bx.cells_of(bx.x0, bx.y0).0 .1,
        bx.cells_of(bx.x0 + 1, bx.y0).0 .0
    );
    assert_eq!(
        bx.cells_of(bx.x0, bx.y0).1 .0,
        bx.cells_of(bx.x0, bx.y0 + 1).1 .1
    );
}

#[test]
fn the_overview_shows_the_south_west_corner_at_its_bottom_left() {
    let (x, y) = overview_at(0.0, 0.0, 2041, 2048);
    assert!(x.abs() < 1.0 && (y - 2047.0).abs() < 1.0, "{x} {y}");
    let (x, y) = overview_at(2040.0, 2040.0, 2041, 2048);
    assert!((x - 2047.0).abs() < 1.0 && y.abs() < 1.0, "{x} {y}");
}

#[test]
fn only_the_box_is_redrawn_and_it_shows_the_land_under_it() {
    // A 2048-pixel overview, the world's east half red, west half blue.
    let side = 2048;
    let mut ov = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let k = (y * side + x) * 4;
            if x >= side / 2 {
                ov[k + 2] = 255;
            } else {
                ov[k] = 255;
            }
        }
    }
    let (w, h) = (257, 267);
    let retail = vec![7u8; w * h * 3];
    let out = compose(&retail, (w, h), SHIPPED, &ov, side, 2041);
    let at = |x: usize, y: usize| &out[(y * w + x) * 3..(y * w + x) * 3 + 3];
    assert_eq!(at(0, 0), [7, 7, 7]);
    assert_eq!(at(250, 100), [7, 7, 7]);
    assert_eq!(at(10, 100), [0, 0, 255]);
    assert_eq!(at(240, 100), [255, 0, 0]);
}

/// The terrains the drawn worlds below are made of, by index.
const NAMES: [&str; 2] = ["WaterDeepSea", "Grassland"];
const GRASS: u16 = 1;

/// The game's own picture at its shipped size, 24-bit color: a parchment brown, a column of a
/// darker one every 16 pixels so its enlargement shows.
fn game_picture() -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (257usize, 267usize);
    let rgb: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            if (i % w) % 16 == 0 {
                [120, 90, 50]
            } else {
                [200, 170, 120]
            }
        })
        .collect();
    let bgr: Vec<u8> = rgb.chunks(3).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let record = RenderSurface {
        id: dereth_client_runtime::assets::MAP_PICTURE,
        data_category: 6,
        width: 257,
        height: 267,
        format: PFID_R8G8B8,
        image_size: 0,
        data_offset: 0,
        default_palette_id: None,
    }
    .encode(&bgr);
    (record, rgb)
}

/// A world of sea, each height-table step two meters, with grassland over the landblocks
/// `blocks` (east, north), its heights gently rising and falling so none of it is a flat
/// placeholder.
fn world(blocks: &[(std::ops::Range<usize>, std::ops::Range<usize>)]) -> MapGrid {
    let mut heights = [0.0; 256];
    for (i, h) in heights.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a table index.
        let step = i as f32;
        *h = step * 2.0;
    }
    let mut grid = MapGrid::new(NAMES.iter().map(|n| (*n).to_owned()).collect(), heights);
    for (east, north) in blocks {
        for bx in east.clone() {
            for by in north.clone() {
                let mut land = CellLandblock {
                    id: DataId(0xFFFF),
                    lbi_exists: 0,
                    terrain: [GRASS << 2; 81],
                    height: [0; 81],
                    dense: None,
                };
                // Vertex `i` is `i / 9` east and `i % 9` north into the block.
                let wave = |v: usize| (v % 32).abs_diff(16);
                for (i, h) in land.height.iter_mut().enumerate() {
                    let (x, y) = (bx * 8 + i / 9, by * 8 + i % 9);
                    *h = u8::try_from(20 + (wave(x) + wave(y)) / 4).unwrap_or(0);
                }
                grid.add_landblock((bx, by), &land);
            }
        }
    }
    grid
}

/// Whether an RGB pixel is the grassland's rather than the sea's (or the sea's with a grid line
/// through it): the sea is bluer than it is green, the grassland far greener than blue.
fn grass(p: &[u8]) -> bool {
    u16::from(p[2]) + 20 < u16::from(p[1])
}

/// The box pixel of the drawn picture `d` (made `k` times as large) that shows global land cell
/// `(lx, ly)`.
fn shown_at(d: &Drawn, k: usize, (lx, ly): (f64, f64)) -> [u8; 3] {
    let bx = SHIPPED.scaled(k);
    for py in bx.y0..=bx.y1 {
        for px in bx.x0..=bx.x1 {
            let ((e0, e1), (n0, n1)) = bx.cells_of(px, py);
            if (e0..e1).contains(&lx) && (n0..n1).contains(&ly) {
                let at = (py * d.size.0 + px) * 3;
                return [d.rgb[at], d.rgb[at + 1], d.rgb[at + 2]];
            }
        }
    }
    panic!("no box pixel shows ({lx}, {ly})");
}

/// The drawn picture is the game's frame made as many times as large as its land asks, its pixels
/// outside the marker box the frame's own, and its record those pixels, blue first: the record
/// reads back as the picture drawn.
#[test]
fn a_drawn_picture_is_the_games_frame_enlarged_with_the_land_in_its_box() {
    let (game, rgb) = game_picture();
    // Land a fifth of the world across: the pages stretch it five times, so the picture is made
    // the most it is.
    let drawn = draw(&game, world(&[(100..150, 100..150)])).expect("drawn");
    let k = MOST_ENLARGED;
    assert_eq!(drawn.size, (257 * k, 267 * k));
    let frame = enlarge(&rgb, (257, 267), k);
    let bx = SHIPPED.scaled(k);
    let (w, h) = drawn.size;
    for y in (0..h).step_by(7) {
        for x in (0..w).step_by(5) {
            let at = (y * w + x) * 3;
            if !bx.holds(x, y) {
                assert_eq!(drawn.rgb[at..at + 3], frame[at..at + 3], "({x}, {y})");
            }
        }
    }
    let rs =
        RenderSurface::decode_payload(dereth_client_runtime::assets::MAP_PICTURE, &drawn.record)
            .expect("the record reads");
    assert_eq!((rs.width as usize, rs.height as usize), drawn.size);
    assert_eq!(rs.format, PFID_R8G8B8);
    let bgr = rs.payload(&drawn.record).expect("its pixels");
    let read: Vec<u8> = bgr.chunks(3).flat_map(|p| [p[2], p[1], p[0]]).collect();
    assert_eq!(read, drawn.rgb);
}

/// Land added to a world is drawn where a marker on it lands, and was sea there before: a new
/// island in the north shows on the picture drawn again, and the land that was there stays.
#[test]
fn new_land_is_drawn_where_its_markers_land() {
    let (game, _) = game_picture();
    let home = (60..140, 40..120);
    let before = draw(&game, world(std::slice::from_ref(&home))).expect("drawn");
    let after = draw(&game, world(&[home, (100..130, 200..230)])).expect("drawn");
    let k = |d: &Drawn| d.size.0 / 257;
    // The middle of the island, and of the land under it.
    let (island, land) = ((115.0 * 8.0, 215.0 * 8.0), (100.0 * 8.0, 80.0 * 8.0));
    assert!(!grass(&shown_at(&before, k(&before), island)), "sea before");
    assert!(grass(&shown_at(&after, k(&after), island)), "land after");
    assert!(grass(&shown_at(&before, k(&before), land)));
    assert!(grass(&shown_at(&after, k(&after), land)));
}

/// The same land draws the same picture, to the byte.
#[test]
fn the_same_land_draws_the_same_picture() {
    let (game, _) = game_picture();
    let blocks = [(60..140, 40..120)];
    assert_eq!(
        draw(&game, world(&blocks)).expect("drawn"),
        draw(&game, world(&blocks)).expect("drawn")
    );
}

/// Only a picture of 24-bit color is drawn over, and only a world with land.
#[test]
fn a_picture_of_another_format_or_a_world_with_no_land_is_refused() {
    let (game, _) = game_picture();
    let why = draw(&game, world(&[])).expect_err("no landblock");
    assert!(why.contains("no landblock"), "{why}");
    let mut other = game;
    // The pixel format, after the id, the category, the width and the height.
    other[16..20].copy_from_slice(&21u32.to_le_bytes());
    let why = draw(&other, world(&[(10..20, 10..20)])).expect_err("another format");
    assert!(why.contains("pixel format 21"), "{why}");
}
