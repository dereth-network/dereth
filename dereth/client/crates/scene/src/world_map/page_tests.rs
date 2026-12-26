//! Behaviour: none (this client's own drawing of the world, not a behavior of the retail client)

use super::super::MapGrid;
use super::*;

/// The whole world on a page of `size`.
fn whole(size: (usize, usize)) -> Page {
    Page {
        world: MapFrame {
            west: -102.4,
            south: -102.5,
            side: 204.8,
        },
        size,
    }
}

/// Grassland over the vertices `from..to` each way, in the deep sea, with a rise at one corner:
/// a dead-flat patch of one ground is taken for a placeholder and left out.
fn island(from: usize, to: usize) -> MapGrid {
    let mut heights = [0.0; 256];
    heights[1] = 0.5;
    let mut grid = MapGrid::new(
        vec!["WaterDeepSea".to_owned(), "Grassland".to_owned()],
        heights,
    );
    for x in from..to {
        for y in from..to {
            grid.set((x, y), 1, u8::from((x, y) == (from, from)), false);
        }
    }
    grid
}

fn mean(p: &Pixels, (x0, y0): (usize, usize), side: usize) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for y in y0..y0 + side {
        for x in x0..x0 + side {
            let at = (y * p.width as usize + x) * 4;
            for (s, c) in sum.iter_mut().zip(&p.bgra[at..at + 3]) {
                *s += f64::from(*c);
            }
        }
    }
    sum.map(|s| s / f64::from(u32::try_from(side * side).unwrap_or(1)))
}

/// A small page has the colors of the large map: the coast's softness and the grid's lines, a
/// pixel wide at least on any drawing, do not wash over the land and the sea.
#[test]
fn a_page_keeps_the_colors_of_the_whole_map() {
    let map = island(500, 1500).prepare();
    let page = map.page(whole((242, 251)));
    let large = map.whole(super::super::OVERVIEW);
    // The same squares of the land and of the open sea on each: the middle, and off the coast.
    for (at, large_at, is_land) in [((110, 114), (940, 940), true), ((8, 110), (68, 940), false)] {
        let (a, b) = (mean(&page, at, 20), mean(&large, large_at, 160));
        assert_eq!(a[1] > a[0], is_land, "{at:?}: {a:?}");
        for (a, b) in a.iter().zip(&b) {
            assert!((a - b).abs() <= 6.0, "{at:?}: {a} for {b}");
        }
    }
}

/// Past the world's edge a page shows the sea there, and every pixel of it is drawn.
#[test]
fn a_page_past_the_worlds_edge_shows_the_sea() {
    let map = island(20, 60).prepare();
    let page = map.page(Page {
        world: MapFrame {
            west: -110.0,
            south: -110.0,
            side: 20.0,
        },
        size: (50, 40),
    });
    assert_eq!((page.width, page.height), (50, 40));
    assert_eq!(page.bgra.len(), 50 * 40 * 4);
    assert!(page.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0xFF));
    let corner = &page.bgra[(39 * 50) * 4..][..3];
    assert!(corner[0] > corner[2], "sea in the corner: {corner:?}");
}

/// A page drawn a row at a time, as where there are no threads, is the page drawn by many.
#[test]
fn a_page_is_drawn_alike_a_row_at_a_time_or_all_at_once() {
    let map = island(900, 1000).prepare();
    let page = Page {
        world: MapFrame {
            west: -14.0,
            south: -13.0,
            side: 7.0,
        },
        size: (61, 47),
    };
    let mut drawing = Drawing::new(page);
    while drawing.row(&map) {}
    assert_eq!(drawing.done().bgra, map.page(page).bgra);
}

/// The keeper draws the page asked for and no other, once: the land is the same picture until
/// another page is asked for, which has none until it is drawn, and none is kept with no page.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_keeper_keeps_the_land_of_the_page_that_is_shown() {
    let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let mut keeper = PageKeeper::default();
    assert!(keeper.keep(&store, None, None).is_none());
    let ready = |keeper: &mut PageKeeper, page| {
        keeper.keep(&store, Some(page), None);
        keeper.finish();
        let land = keeper.keep(&store, Some(page), None).expect("the land");
        Arc::clone(land.picture)
    };
    let first = ready(&mut keeper, whole((40, 50)));
    assert_eq!((first.width, first.height), (40, 50));
    let again = keeper
        .keep(&store, Some(whole((40, 50))), None)
        .expect("the land");
    assert!(Arc::ptr_eq(&first, again.picture));
    let other = ready(&mut keeper, whole((30, 30)));
    assert_eq!((other.width, other.height), (30, 30));
    assert!(keeper.keep(&store, None, None).is_none());
    assert!(keeper.whole.is_none() && keeper.world.is_none() && keeper.asked.is_none());
}

/// Zoomed in, the page keeps what it showed until the part asked for is drawn, and says which part
/// it shows; the whole is there at once when it is asked for again, without being drawn again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_part_zoomed_in_on_shows_once_it_is_drawn_and_the_whole_at_once() {
    let store = Arc::new(dereth_dat::testing::open_store().expect("the retail dats"));
    let mut keeper = PageKeeper::default();
    let page = whole((60, 60));
    let part = |west| MapFrame {
        west,
        south: 20.0,
        side: 40.0,
    };
    let (one, two) = (part(10.0), part(20.0));
    assert!(keeper.keep(&store, Some(page), None).is_none());
    keeper.finish();
    let land = keeper
        .keep(&store, Some(page), Some(one))
        .expect("the land");
    assert_eq!(land.zoom, None, "the whole until the part is drawn");
    let all = Arc::clone(land.picture);
    keeper.finish();
    let land = keeper
        .keep(&store, Some(page), Some(one))
        .expect("the land");
    assert_eq!(land.zoom, Some(one));
    assert_eq!((land.picture.width, land.picture.height), (60, 60));
    assert_ne!(land.picture.bgra, all.bgra);
    let land = keeper
        .keep(&store, Some(page), Some(two))
        .expect("the land");
    assert_eq!(
        land.zoom,
        Some(one),
        "the last part until the next is drawn"
    );
    let land = keeper.keep(&store, Some(page), None).expect("the land");
    assert!(land.zoom.is_none() && Arc::ptr_eq(land.picture, &all));
    assert!(keeper.places().0.iter().any(|p| p.name == "Holtburg"));
}
