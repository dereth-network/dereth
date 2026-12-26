//! Behaviour: none (this client's own world map, not a behaviour of the retail client)

use std::sync::Arc;

use dereth_map_picture::Rows as _;

use super::*;

/// A world of sea over these terrains, each height-table step four metres.
fn world(names: &[&str]) -> MapGrid {
    let mut heights = [0.0; 256];
    for (i, h) in heights.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a table index.
        let step = i as f32;
        *h = step * 4.0;
    }
    MapGrid::new(names.iter().map(|n| (*n).to_owned()).collect(), heights)
}

/// Land over the vertices `x`, `y`, its terrain and height-table index by vertex.
fn land(
    grid: &mut MapGrid,
    x: std::ops::Range<usize>,
    y: std::ops::Range<usize>,
    at: impl Fn(usize, usize) -> (u8, u8),
) {
    for vx in x {
        for vy in y.clone() {
            let (kind, height) = at(vx, vy);
            grid.set((vx, vy), kind, height, false);
        }
    }
}

/// Vertex `(x, y)`'s own pixel, red, green and blue.
fn pixel(map: &WorldMap, (x, y): (usize, usize)) -> [u8; 3] {
    let p = map.window((CELL_PX * x + 1, CELL_PX * (LAST - y) + 1), (1, 1));
    [p.bgra[2], p.bgra[1], p.bgra[0]]
}

/// The mean color of the thirteen vertices' width about vertex `(x, y)`: the ground has a grain,
/// which evens out over it.
fn mean(map: &WorldMap, (x, y): (usize, usize)) -> [f64; 3] {
    let side = 13 * CELL_PX;
    let at = (CELL_PX * (x - 6), CELL_PX * (LAST - y - 6));
    let p = map.window(at, (side, side));
    let mut sum = [0.0; 3];
    for px in p.bgra.as_chunks::<4>().0 {
        for c in 0..3 {
            sum[c] += f64::from(px[2 - c]);
        }
    }
    #[allow(clippy::cast_precision_loss)] // LINT-OK: a few hundred pixels.
    sum.map(|c| c / (side * side) as f64)
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 9.0)
}

/// Whether a pixel is water: bluer than it is red.
fn watery(p: [u8; 3]) -> bool {
    p[2] > p[0].saturating_add(15)
}

const NAMES: [&str; 4] = ["WaterDeepSea", "Snow", "Unheard Of", "Grassland"];
const SNOW: u8 = 1;
const UNHEARD: u8 = 2;
const GRASS: u8 = 3;

#[test]
fn each_terrain_is_drawn_in_its_name_s_colour_whatever_its_index() {
    let mut grid = world(&NAMES);
    land(&mut grid, 400..460, 400..440, |x, _| match x {
        ..420 => (SNOW, 10),
        420..440 => (UNHEARD, 10),
        _ => (GRASS, 10),
    });
    let map = grid.prepare();
    assert!(
        near(mean(&map, (410, 420)), [204.0, 203.0, 198.0]),
        "Snow's"
    );
    assert!(
        near(mean(&map, (430, 420)), [128.0, 128.0, 128.0]),
        "no name: gray"
    );
    assert!(
        near(mean(&map, (450, 420)), [112.0, 114.0, 48.0]),
        "Grassland's"
    );
}

#[test]
fn a_slope_facing_the_north_west_light_is_lighter_and_one_facing_away_darker() {
    let mut grid = world(&NAMES);
    let rise = |from: usize, x: usize| u8::try_from(x.abs_diff(from)).unwrap_or(0);
    land(&mut grid, 400..440, 400..440, |x, _| (GRASS, rise(400, x)));
    land(&mut grid, 500..540, 400..440, |x, _| (GRASS, rise(540, x)));
    land(&mut grid, 600..640, 400..440, |x, _| {
        (if x < 620 { GRASS } else { SNOW }, 20)
    });
    let map = grid.prepare();
    let (east, west, flat) = (
        mean(&map, (420, 420)),
        mean(&map, (520, 420)),
        mean(&map, (610, 420)),
    );
    assert!(
        near(flat, [112.0, 114.0, 48.0]),
        "flat: its own color {flat:?}"
    );
    assert!(
        east.iter().zip(&flat).all(|(a, b)| a > b),
        "rising to the east it faces the light: {east:?}"
    );
    assert!(
        west.iter().zip(&flat).all(|(a, b)| a < b),
        "rising to the west it faces away: {west:?}"
    );
}

/// However steep a slope faces away from the light, its ground can still be told: no darker than
/// half its color on the flat.
#[test]
fn the_steepest_slope_away_from_the_light_is_not_black() {
    let mut grid = world(&NAMES);
    land(&mut grid, 400..408, 400..440, |x, _| {
        (GRASS, u8::try_from((407 - x) * 36).unwrap_or(0))
    });
    land(&mut grid, 500..540, 400..440, |x, _| {
        (GRASS, u8::try_from(x % 2).unwrap_or(0) + 20)
    });
    let map = grid.prepare();
    let steep = pixel(&map, (404, 420));
    assert!(steep[0] < 112 && steep[1] < 114, "in shade: {steep:?}");
    assert!(steep[0] >= 56 && steep[1] >= 57, "not black: {steep:?}");
}

/// The sea is light along the shore and darker away from it, with a ring round the coast; a lake,
/// whose shores are near on every side, has no ring.
#[test]
fn the_sea_darkens_from_the_shore_and_only_the_sea_has_rings() {
    let mut grid = world(&NAMES);
    let hilly = |x: usize, y: usize| (GRASS, u8::try_from((x + y) % 7).unwrap_or(0));
    land(&mut grid, 1000..1100, 1000..1100, hilly);
    // A lake in the middle of it, thirty landcells across.
    for x in 1035..1065 {
        for y in 1035..1065 {
            grid.set((x, y), 0, 0, false);
        }
    }
    let map = grid.prepare();
    let blue = |x: usize| pixel(&map, (x, 1053));
    let (shore, sea, deep) = (blue(1102), blue(1128), blue(1200));
    assert!(
        shore[1] > sea[1] && sea[1] > deep[1],
        "{shore:?} {sea:?} {deep:?}"
    );
    // A ring: somewhere on the way out the water grows lighter again.
    let lighter = |mut at: std::ops::Range<usize>| at.any(|x| blue(x + 1)[1] > blue(x)[1] + 2);
    assert!(lighter(1102..1112), "a ring in the sea");
    assert!(!lighter(1037..1048), "none in the lake");
}

/// The grid is a faint line every five units, through 0E and 0N, over whatever is there.
#[test]
fn a_faint_grid_line_is_drawn_every_five_units_through_0e_and_0n() {
    let map = world(&NAMES).prepare();
    let at = |x: usize, y: usize| {
        let p = map.window((x, y), (1, 1));
        [p.bgra[2], p.bgra[1], p.bgra[0]]
    };
    let sea = at(3135, 137);
    assert_eq!(sea, draw::open_sea());
    for (x, y) in [
        (3060, 137),
        (3210, 137),
        (2910, 4000),
        (100, 3063),
        (100, 2913),
    ] {
        let on = at(x, y);
        assert!(on[2] < sea[2], "({x}, {y}) {on:?}");
        assert!(on[2] > sea[2] / 2, "faint: ({x}, {y}) {on:?}");
    }
    assert_eq!(at(3063, 137), sea);
    assert_eq!(at(100, 3066), sea);
}

/// A map page's picture has the open sea in its one color, which is how the pages find a world's
/// land on it.
#[test]
fn the_open_sea_of_a_page_s_picture_is_plain() {
    let map = island();
    let page = map.page_overview();
    let at = |x: usize, y: usize| {
        let i = (y * OVERVIEW + x) * 4;
        [page.bgra[i + 2], page.bgra[i + 1], page.bgra[i]]
    };
    // Off the grid lines, a few landcells from the island and across the world from it.
    for (x, y) in [(730, 330), (1480, 1480), (1910, 1130)] {
        assert_eq!(at(x, y), sea_colour(), "({x}, {y})");
    }
}

/// A coast that climbs one vertex in three is drawn as the slope it stands for, not as steps: its
/// edge keeps within seven tenths of a landcell across the slope, where steps would take one whole.
#[test]
fn a_coast_that_steps_across_the_vertices_is_drawn_as_a_slope() {
    let mut grid = world(&NAMES);
    land(&mut grid, 900..1000, 900..1000, |x, y| {
        (
            if y < 920 + (x - 900) / 3 { GRASS } else { 0 },
            u8::try_from((x + y) % 5).unwrap_or(0),
        )
    });
    let map = grid.prepare();
    let px = CELL_PX * FINE;
    // The edge's height up each column of pixels, in landcells.
    let (left, top) = (915 * px, (LAST - 960) * px);
    let part = map.window_at(FINE, (left, top), (60 * px, 50 * px));
    let width = part.width as usize;
    #[allow(clippy::cast_precision_loss)] // LINT-OK: a few hundred pixels.
    let edge: Vec<f64> = (0..width)
        .map(|x| {
            let down = (0..part.height as usize)
                .find(|y| {
                    let i = (y * width + x) * 4;
                    !watery([part.bgra[i + 2], part.bgra[i + 1], part.bgra[i]])
                })
                .expect("land below the sea");
            down as f64 / px as f64 + x as f64 / px as f64 / 3.0
        })
        .collect();
    let (low, high) = edge.iter().fold((f64::MAX, f64::MIN), |(low, high), e| {
        (low.min(*e), high.max(*e))
    });
    assert!(high - low < 0.7, "{low} to {high}");
}

/// A stream one vertex wide runs unbroken, across the vertices' corners as well as along them.
#[test]
fn a_stream_a_vertex_wide_is_drawn_unbroken() {
    let mut grid = world(&NAMES);
    let hilly = |x: usize, y: usize| (GRASS, u8::try_from((x + y) % 7).unwrap_or(0));
    land(&mut grid, 900..1000, 900..1000, hilly);
    for i in 0..30 {
        grid.set((920 + i, 920 + i), 0, 0, false);
        grid.set((950 + i, 949), 0, 0, false);
    }
    let map = grid.prepare();
    let px = CELL_PX * FINE;
    let wet = |x: f64, y: f64| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        // LINT-OK: within the picture.
        let at = |v: f64| ((v + 0.5) * px as f64) as usize;
        #[allow(clippy::cast_precision_loss)] // LINT-OK: 2040.
        let p = map.window_at(FINE, (at(x), at(LAST as f64 - y)), (1, 1));
        watery([p.bgra[2], p.bgra[1], p.bgra[0]])
    };
    // But for its very ends, which are rounded.
    for step in 4..112u32 {
        let i = f64::from(step) / 4.0;
        assert!(wet(920.0 + i, 920.0 + i), "across the corners at {i}");
        assert!(wet(950.0 + i, 949.0), "along at {i}");
    }
}

#[test]
fn placeholder_land_is_left_out_and_real_land_kept() {
    let mut grid = world(&NAMES);
    let hilly = |x: usize, y: usize| (GRASS, u8::try_from((x + y) % 7).unwrap_or(0));
    // At the world's west edge.
    land(&mut grid, 0..20, 500..520, hilly);
    // Where the far north's first placeholder desert stands, 77.5E 78.5N.
    land(&mut grid, 1795..1820, 1805..1830, hilly);
    // All one terrain, dead flat.
    land(&mut grid, 800..830, 800..830, |_, _| (SNOW, 30));
    // Kept: flat but of two terrains, one terrain over hills, and a flat islet.
    land(&mut grid, 900..930, 800..830, |x, _| {
        (if x < 915 { SNOW } else { GRASS }, 30)
    });
    land(&mut grid, 1000..1030, 800..830, hilly);
    land(&mut grid, 1100..1108, 800..810, |_, _| (SNOW, 30));
    let dropped = grid.clone().drop_placeholder_land();
    let why: Vec<Why> = dropped.iter().map(|d| d.why).collect();
    assert_eq!(why, [Why::Edge, Why::Flat, Why::Desert], "{dropped:?}");
    assert_eq!(dropped[1].vertices, 900);
    assert!(
        (dropped[2].south_west.0 - 77.55).abs() < 1e-6,
        "{dropped:?}"
    );
    let map = grid.prepare();
    for gone in [(10, 510), (1807, 1817), (815, 815)] {
        assert!(watery(pixel(&map, gone)), "{gone:?}");
    }
    for kept in [(905, 815), (1015, 815), (1104, 805)] {
        assert!(!watery(pixel(&map, kept)), "{kept:?}");
    }
}

/// A map with something on it, as the tests below compare its pictures.
fn island() -> WorldMap {
    let mut grid = world(&NAMES);
    land(&mut grid, 300..700, 1500..1900, |x, y| {
        (
            if (x / 13 + y / 17) % 2 == 0 {
                SNOW
            } else {
                GRASS
            },
            u8::try_from((x * 7 + y * 3) % 61).unwrap_or(0),
        )
    });
    for x in 350..650 {
        grid.set((x, 1700), GRASS, 5, true);
    }
    grid.prepare()
}

/// The island's land takes vertices 300..700 across and 1500..1900 up: the frame is a square about
/// it with the margin, inside the picture.
#[test]
fn the_map_frames_a_world_s_land_with_a_margin_about_it() {
    let frame = island().frame();
    // The land's pixels: 900 to 2100 across, 423 to 1623 down.
    let side = 1200.0 * (1.0 + 2.0 * FRAME_MARGIN);
    assert!((frame.side - side).abs() < 1e-9, "{frame:?}");
    assert!((frame.x - (1500.0 - side / 2.0)).abs() < 1e-9, "{frame:?}");
    assert!((frame.y - (1023.0 - side / 2.0)).abs() < 1e-9, "{frame:?}");
    assert_eq!(world(&NAMES).prepare().frame(), Square::WHOLE, "no land");
}

/// The map pages take their frame from the same land by the same rule as the map's picture, the
/// placeholder land left out of both, and say it in map coordinates: a square of the picture is
/// the square of the world its vertices stand on.
#[test]
fn the_map_pages_frame_a_world_as_the_map_s_picture_does() {
    let mut grid = world(&NAMES);
    land(&mut grid, 300..700, 1500..1900, |x, y| {
        (GRASS, u8::try_from((x + y) % 7).unwrap_or(0))
    });
    // A placeholder: flat land of one terrain, a landblock and more.
    land(&mut grid, 1500..1520, 300..320, |_, _| (SNOW, 0));
    let picture = grid.clone().prepare().frame();
    assert_eq!(grid.frame(), picture);
    let side = 1200.0 * (1.0 + 2.0 * FRAME_MARGIN);
    assert!((picture.side - side).abs() < 1e-9, "{picture:?}");
    // The whole picture is the world from the first vertex's coordinates to past the last's.
    let whole = Square::WHOLE.coords();
    assert!((whole.west - at(0)).abs() < 1e-9 && (whole.south - at(0)).abs() < 1e-9);
    assert!((whole.side - 204.1).abs() < 1e-9, "{whole:?}");
    // The land: vertex 300 across is drawn from pixel 900, vertex 1899 up from pixel 423 down,
    // and vertex 1500 up down to pixel 1623.
    let land_only = Square {
        x: 900.0,
        y: 423.0,
        side: 1200.0,
    }
    .coords();
    assert!((land_only.west - at(300)).abs() < 1e-9, "{land_only:?}");
    assert!((land_only.south - at(1500)).abs() < 1e-9, "{land_only:?}");
    assert!((land_only.side - 40.0).abs() < 1e-9, "{land_only:?}");
}

/// Land near the picture's corner is framed inside the picture; land across nearly all of it is
/// framed by the whole picture.
#[test]
fn a_frame_stays_inside_the_picture_and_land_across_it_is_the_whole() {
    let corner = land_frame(Some([10.0, 30.0, 610.0, 430.0]));
    assert_eq!((corner.x, corner.y), (0.0, 0.0), "{corner:?}");
    assert!((corner.side - 600.0 * 1.08).abs() < 1e-9);
    let far = land_frame(Some([5900.0, 5950.0, 6120.0, 6110.0]));
    assert!(
        (far.x + far.side - Square::WHOLE.side).abs() < 1e-9,
        "{far:?}"
    );
    assert!(
        (far.y + far.side - Square::WHOLE.side).abs() < 1e-9,
        "{far:?}"
    );
    assert_eq!(
        land_frame(Some([100.0, 400.0, 5800.0, 5000.0])),
        Square::WHOLE
    );
    assert_eq!(land_frame(None), Square::WHOLE);
}

#[test]
fn the_tiles_are_the_picture_cut_up_at_either_size_and_the_last_are_short() {
    let map = island();
    for (times, col, row) in [(1, 2, 1), (FINE, 6, 4)] {
        let tile = map.tile(times, (col, row));
        assert_eq!((tile.width, tile.height), (512, 512));
        let across = map.window_at(times, (col * 512 + 256, row * 512), (512, 4));
        for r in 0..4 {
            let row = &tile.bgra[(r * 512 + 256) * 4..(r * 512 + 512) * 4];
            assert_eq!(row, &across.bgra[r * 2048..r * 2048 + 1024], "row {r}");
        }
        let last = SIDE * times / TILE;
        let corner = map.tile(times, (last, last));
        let rest = u32::try_from(SIDE * times - last * TILE).unwrap_or(0);
        assert_eq!((corner.width, corner.height), (rest, rest));
    }
}

/// The picture shows the same place at the same spot whatever size it is drawn at: a snowfield's
/// edges stand at the same share of the way across, to within a pixel and the coast's outline.
#[test]
fn a_place_stands_on_the_same_spot_at_every_size() {
    let mut grid = world(&NAMES);
    land(&mut grid, 800..1200, 800..1200, |x, y| {
        (SNOW, u8::try_from((x + y) % 5).unwrap_or(0))
    });
    let map = grid.prepare();
    for side in [500, 1024, OVERVIEW, SIDE] {
        let picture = map.whole(side);
        // Landcell 1095 up, between two grid lines.
        let row = (VERTS - 1096) * side / VERTS;
        let row = &picture.bgra[row * side * 4..][..side * 4];
        let snow: Vec<usize> = (row.as_chunks::<4>().0.iter())
            .enumerate()
            .filter(|(_, p)| p[2] > 150)
            .map(|(x, _)| x)
            .collect();
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a few thousand pixels.
        let cells = |x: usize| (x as f64 + 0.5) * VERTS as f64 / side as f64 - 0.5;
        let (first, last) = (cells(snow[0]), cells(snow[snow.len() - 1]));
        #[allow(clippy::cast_precision_loss)] // LINT-OK: as above.
        let pixel = VERTS as f64 / side as f64;
        assert!((first - 799.5).abs() < pixel + 1.0, "{side}: {first}");
        assert!((last - 1199.5).abs() < pixel + 1.0, "{side}: {last}");
    }
}

/// Built a slice of a frame at a time the overview is what it is drawn whole.
#[test]
fn the_overview_is_drawn_alike_in_bands_or_whole() {
    let map = island();
    let overview = map.overview();
    assert_eq!((overview.width, overview.height), (2048, 2048));
    let sheet = map.sheet(OVERVIEW);
    for row in [300, 301, 450] {
        let mut alone = vec![0; OVERVIEW * 4];
        sheet.draw_row(row, 0, &mut alone);
        assert_eq!(alone, overview.bgra[row * OVERVIEW * 4..][..OVERVIEW * 4]);
    }
}

/// The buildings a world's landblocks stand are drawn at their size and turned as they are, and
/// the pieces of a bridge that stand on its banks are bridge like those over the water.
#[test]
fn a_building_covers_its_model_s_ground_and_a_bridge_is_one_from_bank_to_bank() {
    let mut grid = world(&NAMES);
    let hilly = |x: usize, y: usize| (GRASS, u8::try_from((x + y) % 7).unwrap_or(0));
    land(&mut grid, 800..900, 800..900, hilly);
    for y in 800..900 {
        for x in 850..854 {
            grid.set((x, y), 0, 0, false);
        }
    }
    let (house, piece) = (1, 2);
    // A house 48 meters by 24, its middle 12 meters east of where it stands.
    grid.covers
        .insert(house, Covers([-12.0, -12.0], [36.0, 12.0]));
    grid.covers
        .insert(piece, Covers([-12.0, -12.0], [12.0, 12.0]));
    let turned = |degrees: f32| dereth_primitives::Quat::from_heading(degrees);
    // Landblock (102, 102) starts at landcell 816.
    grid.stand_building((102, 102), house, (96.0, 96.0), turned(0.0));
    grid.stand_building((103, 102), house, (96.0, 96.0), turned(90.0));
    // A row of pieces from two landcells west of the water to two east of it, and one standing elsewhere.
    for x in 0..8 {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: under eight.
        let at = (24.0 * x as f32, 120.0);
        grid.stand_building((106, 102), piece, at, turned(0.0));
    }
    grid.stand_building((104, 100), piece, (24.0, 24.0), turned(0.0));
    let ground = grid.footprints(&grid.water_kinds());
    let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    assert!(close(ground[0].middle, [820.5, 820.0]), "{:?}", ground[0]);
    assert!(close(ground[0].half, [1.0, 0.5]), "{:?}", ground[0]);
    // Turned a quarter its own east points north or south, and its middle with it.
    assert!(
        (ground[1].middle[0] - 828.0).abs() < 1e-3,
        "{:?}",
        ground[1]
    );
    assert!((ground[1].middle[1] - 820.0).abs() > 0.4, "{:?}", ground[1]);
    assert!(ground[1].east[0].abs() < 1e-3, "{:?}", ground[1]);
    assert!(!ground[0].over_water && !ground[1].over_water);
    let bridge: Vec<bool> = ground[2..10].iter().map(|b| b.over_water).collect();
    // Landcells 848 to 855, the water 850 to 853: a piece on each bank is part of it.
    let want = [false, true, true, true, true, true, true, false];
    assert_eq!(bridge, want);
    assert!(!ground[10].over_water, "one standing apart is not");
}

/// FNV-1a over the pixels' red, green and blue.
fn rgb_hash(p: &Pixels) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for px in p.bgra.as_chunks::<4>().0 {
        for b in [px[2], px[1], px[0]] {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// The later data draws the same pictures on every machine, to the byte, and its land fills the
/// picture, so the map frames the whole of it.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_retail_data_draws_the_same_pictures_to_the_byte() {
    let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let built = MapBuild::start(Arc::clone(&store), true)
        .wait()
        .expect("the map builds");
    assert_eq!(
        rgb_hash(&built.map.tile(FINE, (23, 10))),
        0x0ef3_3bcd_23ce_9a95
    );
    let overview = built.overview.expect("the overview");
    assert_eq!(rgb_hash(&overview), 0xbf83_67ba_600b_006a);
    assert_eq!(built.map.frame(), Square::WHOLE);
    // The map pages' frame is the picture's, so they show the whole world as they always have.
    assert_eq!(FrameBuild::start(store).wait(), Ok(Square::WHOLE));
}

/// How long the map takes to build from each data set there is, and what it leaves out; with
/// `DERETH_WORLD_MAP_OUT` set, each overview is written there as a PNG.
#[test]
#[ignore = "an instrument: reads $DERETH_TEST_DAT_DIR and $DERETH_TEST_PRETOD_DAT_DIR"]
fn instrument_world_map_timings() {
    use web_time::Instant;
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let mut sets = Vec::new();
    if let Some(store) = dereth_dat::testing::open_store() {
        sets.push(("modern", store));
    }
    if dereth_dat::testing::classic_shortfall().is_none() {
        sets.push(("classic", dereth_dat::testing::open_classic_store_or_fail()));
    }
    assert!(!sets.is_empty(), "no data set to time");
    for (label, store) in sets {
        let store = Arc::new(store);
        let t = Instant::now();
        let built = MapBuild::start(Arc::clone(&store), true)
            .wait()
            .expect("the map builds");
        let first = ms(t);
        let t = Instant::now();
        let mut grid = MapGrid::read(&store).expect("read");
        let read = ms(t);
        let t = Instant::now();
        let dropped = grid.drop_placeholder_land();
        let placeholders = ms(t);
        let water = grid.water_kinds();
        let t = Instant::now();
        let distance = grid.shore_distance(&water);
        let shore = ms(t);
        let t = Instant::now();
        let light = grid.shading();
        let shading = ms(t);
        let blocks = grid.blocks;
        let map = WorldMap::new(grid, water, &distance, &light);
        let t = Instant::now();
        let overview = map.overview();
        let whole = ms(t);
        assert_eq!(overview, built.overview.clone().expect("overview"));
        let mut tiles = Vec::new();
        for (times, col, row) in [(1, 7, 5), (1, 8, 3), (FINE, 23, 10), (FINE, 21, 17)] {
            let t = Instant::now();
            std::hint::black_box(map.tile(times, (col, row)));
            tiles.push(format!("{times}-{col}-{row} {:.1}", ms(t)));
        }
        let t = Instant::now();
        let serial: Vec<u8> = (0..TILE)
            .flat_map(|r| {
                let mut row = vec![0; TILE * 4];
                map.sheet(SIDE).draw_row(5 * TILE + r, 7 * TILE, &mut row);
                row
            })
            .collect();
        let tile_serial = ms(t);
        assert_eq!(serial, map.tile(1, (7, 5)).bgra);
        eprintln!(
            "{label}: {} landblocks; first overview {first:.0} ms (read {read:.0}, placeholders \
             {placeholders:.0}, shore {shore:.0}, shading {shading:.0}, overview {whole:.0}); \
             tiles ms {tiles:?}, 1-7-5 on one thread {tile_serial:.1}; tile 3-23-10 {:#x}",
            blocks,
            rgb_hash(&map.tile(FINE, (23, 10)))
        );
        for d in &dropped {
            eprintln!("  left out {d:?}");
        }
        if let Some(dir) = std::env::var_os("DERETH_WORLD_MAP_OUT") {
            let path = std::path::Path::new(&dir).join(format!("world-map-{label}.png"));
            let file = std::fs::File::create(&path).expect("the PNG");
            let mut png = png::Encoder::new(std::io::BufWriter::new(file), 2048, 2048);
            png.set_color(png::ColorType::Rgb);
            let rgb: Vec<u8> = overview
                .bgra
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect();
            png.write_header()
                .and_then(|mut w| w.write_image_data(&rgb))
                .expect("written");
            eprintln!("  wrote {}", path.display());
        }
    }
}

/// The October 1999 data the game launched with: its 31 October `portal.dat` and 9 October
/// `cell.dat`, from the historical captures.
fn launch_store() -> RetailDatStore {
    let files = dereth_dat::testing::dat_captures_or_fail();
    let open = |folder: &str, name: &str| {
        let (_, _, path) = files
            .iter()
            .find(|(c, n, _)| c == folder && n == name)
            .unwrap_or_else(|| panic!("no capture {folder}/{name}"));
        dereth_dat::DatFile::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    RetailDatStore::open_classic_with(
        open("1999-10-31", "portal.dat"),
        open("1999-10-09", "cell.dat"),
    )
    .expect("the launch data opens")
}

/// The places a data set names, and how many of each kind.
fn places_of(store: &RetailDatStore) -> (Vec<Place>, [usize; 5]) {
    let places = MapGrid::read(store).expect("read").places();
    let mut counts = [0; 5];
    for p in &places {
        counts[match p.kind {
            PlaceKind::Town => 0,
            PlaceKind::Landmark => 1,
            PlaceKind::Cottage => 2,
            PlaceKind::Villa => 3,
            PlaceKind::Mansion => 4,
            other => panic!("the data names no {other:?}"),
        }] += 1;
    }
    (places, counts)
}

fn place<'a>(places: &'a [Place], name: &str) -> Option<&'a Place> {
    places.iter().find(|p| p.name == name)
}

/// Each data set names the places it has built: the later data every house and all but one of
/// the game's map's places, the February 2005 data all but the three places built after it, and
/// the launch data no house and only the places it had; Holtburg is on Holtburg in each.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats and the historical captures: --features retail-dats"
)]
fn each_data_set_names_the_places_it_has_built() {
    let sets = [
        (
            "later",
            dereth_dat::testing::open_store().expect("the retail dats"),
        ),
        (
            "February 2005",
            dereth_dat::testing::open_classic_store_or_fail(),
        ),
        ("launch", launch_store()),
    ];
    let mut seen = Vec::new();
    for (label, store) in sets {
        let (places, counts) = places_of(&store);
        let holtburg = place(&places, "Holtburg").expect("Holtburg");
        assert!(
            (holtburg.ns - 42.2).abs() < 0.8 && (holtburg.ew - 33.5).abs() < 0.8,
            "{label}: {holtburg:?}"
        );
        let has = |name: &str| place(&places, name).is_some();
        seen.push((label, counts, has("Sanamar"), has("Ayan Baqur")));
    }
    assert_eq!(
        seen,
        [
            ("later", [33, 19, 2633, 576, 83], true, true),
            ("February 2005", [33, 16, 2633, 574, 82], false, true),
            ("launch", [28, 6, 0, 0, 0], false, false),
        ]
    );
}

/// **A road narrower than a land cell is drawn unbroken from a finer grid**: on a block cut three
/// vertex steps a cell side, a road running diagonally between the land cell corners (none of its
/// vertices a corner) marks the corners nearest it, a chain from one side of the block to the
/// other with no gap, where the corners' own road bits mark none.
#[test]
fn a_road_between_the_corners_of_a_finer_grid_is_drawn_unbroken() {
    use dereth_assets::world::DenseLand;
    let steps = 3;
    let side = 8 * steps + 1;
    let mut terrain = vec![0u16; side * side];
    // The road: vertex (i, i + 1), one step off the corners' diagonal.
    for i in 0..side - 1 {
        terrain[i * side + i + 1] |= 1;
    }
    let dense = DenseLand {
        steps,
        terrain: terrain.into_boxed_slice(),
        height: vec![0u8; side * side].into_boxed_slice(),
        split: vec![0u8; DenseLand::split_bytes(steps)].into_boxed_slice(),
        fine: DenseLand::no_fine(steps),
    };
    let land = CellLandblock::from_dense(dereth_primitives::DataId(0x0102_FFFF), 0, dense);
    assert!(
        (0..9).all(|x| (0..9).all(|y| land.road(x, y) == 0)),
        "no corner is on the road itself"
    );
    let mut grid = world(&["Grassland"]);
    grid.add_landblock((1, 2), &land);
    let marked: Vec<(usize, usize)> = (0..9)
        .flat_map(|x| (0..9).map(move |y| (x, y)))
        .filter(|&(x, y)| grid.road[(16 + y) * VERTS + 8 + x])
        .collect();
    // Every column of corners has one, and one within a corner of one in the next: no gap.
    for x in 0..8 {
        let joined = marked.iter().filter(|m| m.0 == x).any(|a| {
            marked
                .iter()
                .any(|b| b.0 == x + 1 && a.1.abs_diff(b.1) <= 1)
        });
        assert!(joined, "columns {x} and {}: {marked:?}", x + 1);
    }
    // A corner a neighboring block marks stays marked.
    let plain = CellLandblock::from_dense(
        dereth_primitives::DataId(0x0202_FFFF),
        0,
        DenseLand {
            steps,
            terrain: vec![0u16; side * side].into_boxed_slice(),
            height: vec![0u8; side * side].into_boxed_slice(),
            split: vec![0u8; DenseLand::split_bytes(steps)].into_boxed_slice(),
            fine: DenseLand::no_fine(steps),
        },
    );
    grid.add_landblock((2, 2), &plain);
    assert!(
        grid.road[(16 + 8) * VERTS + 16],
        "the shared corner keeps its road"
    );
}
