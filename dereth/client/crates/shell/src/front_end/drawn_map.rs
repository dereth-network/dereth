//! The drawn map on the map pages: the land drawn for the interface that is shown, handed to what
//! draws that interface once it is ready ([`dereth_client_contract::options::drawn_map`]).

use std::sync::Arc;

use dereth_client_contract::options::interface::Interface;
use dereth_client_contract::panels::map::MapFrame;
use dereth_scene::world_map::page::{Page, PageKeeper};
use dereth_scene::world_map::Pixels;

use super::*;

/// The land drawn for the map page, and what was last handed to the modern interface's drawer.
#[derive(Debug, Default)]
pub(crate) struct DrawnMap {
    pub(super) keeper: PageKeeper,
    handed: Option<Arc<Pixels>>,
}

/// The part of the world `face`'s map page shows, `frame` of it where the world's map is framed to
/// its land, and how large. None for Horizon, whose map is its own.
fn page_of(face: Interface, frame: Option<MapFrame>) -> Option<Page> {
    let (world, size) = match face {
        Interface::Modern | Interface::Fixed => {
            use dereth_ui_screens::mapradar::map::{PAGE_WORLD, SHIPPED_NOTE_BINDING};
            let area = SHIPPED_NOTE_BINDING.2;
            (PAGE_WORLD, (area.x1 - area.x0 + 1, area.y1 - area.y0 + 1))
        }
        Interface::Classic => {
            use dereth_classic_ui::panels::services::{LAND_AREA, PAGE_WORLD};
            (PAGE_WORLD, (LAND_AREA.2, LAND_AREA.3))
        }
        Interface::Horizon => return None,
    };
    let side = |v: i32| usize::try_from(v).unwrap_or(0);
    Some(Page {
        world: frame.unwrap_or(world),
        size: (side(size.0), side(size.1)),
    })
}

impl<H: Host> ClientShell<H> {
    /// Keep the drawn map ready while the player has chosen it and is in the world, and say on the
    /// view whether the page shows it: until it is drawn the page shows the game's own.
    pub(super) fn follow_drawn_map(&mut self, cx: &mut Cx<'_, H>) {
        let face = self.shown_interface();
        let wanted = dereth_client_contract::options::drawn_map::chosen()
            && cx.hud().player_body
            && self.map_frame.settled();
        let page = wanted
            .then(|| page_of(face, cx.hud().era.map_frame))
            .flatten();
        let land = self.drawn_map.keeper.keep(cx.store(), page).cloned();
        if face == Interface::Classic {
            let taken = match (self.classic.active_mut(), &land) {
                (Some(ui), Some(land)) => ui.take_drawn_land(cx, land),
                _ => false,
            };
            cx.hud_mut().era.drawn_map = taken;
            return;
        }
        cx.hud_mut().era.drawn_map = land.is_some();
        let Some(land) = land else {
            self.drawn_map.handed = None;
            return;
        };
        if !self
            .drawn_map
            .handed
            .as_ref()
            .is_some_and(|had| Arc::ptr_eq(had, &land))
        {
            cx.present_mut().set_drawn_picture(
                dereth_client_runtime::assets::MAP_PICTURE,
                Arc::new(dereth_primitives::TextureData {
                    width: land.width,
                    height: land.height,
                    format: dereth_primitives::TextureFormat::Bgra8,
                    levels: vec![land.bgra.clone()],
                }),
            );
            self.drawn_map.handed = Some(land);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_scene::world_map::MapGrid;

    /// Where `face`'s page marks `(ns, ew)`, from the corner of the part that shows the world.
    fn marked(face: Interface, frame: Option<MapFrame>, (ns, ew): (f64, f64)) -> (i32, i32) {
        if face == Interface::Classic {
            use dereth_classic_ui::panels::services::{page_marker, LAND_AREA};
            let (x, y) = page_marker(frame, ns, ew).expect("on the page");
            return (x - LAND_AREA.0, y - LAND_AREA.1);
        }
        use dereth_ui_screens::mapradar::map::{framed_marker, SHIPPED_NOTE_BINDING};
        let area = SHIPPED_NOTE_BINDING.2;
        let (x, y) = framed_marker(area, frame, ew, ns, (1, 1)).expect("on the page");
        (x - area.x0, y - area.y0)
    }

    /// On each interface's page an island of the drawn land lies where the page marks its middle,
    /// near a corner of the world as at its middle, on the whole world and on a part of it.
    ///
    /// Behaviour: map.drawn.lies-inside-the-game-s-frame-with-its-places-marked
    #[test]
    fn the_drawn_land_lies_where_each_page_marks_it() {
        let half = 25;
        // Land with a hill on it: a dead-flat patch of one ground is taken for a placeholder.
        let mut heights = [0.0; 256];
        heights[1] = 0.5;
        for middle in [(1020, 1020), (150, 180), (1850, 160), (1500, 1880)] {
            let mut grid = MapGrid::new(
                vec!["WaterDeepSea".to_owned(), "Grassland".to_owned()],
                heights,
            );
            for x in middle.0 - half..=middle.0 + half {
                for y in middle.1 - half..=middle.1 + half {
                    grid.set((x, y), 1, u8::from((x, y) == middle), false);
                }
            }
            let map = grid.prepare();
            let unit = |v: usize| f64::from(u32::try_from(v).unwrap_or(0)) / 10.0 - 101.95;
            let place = (unit(middle.1), unit(middle.0));
            let part = MapFrame {
                west: place.1 - 12.0,
                south: place.0 - 5.0,
                side: 20.0,
            };
            for face in [Interface::Modern, Interface::Fixed, Interface::Classic] {
                for frame in [None, Some(part)] {
                    let page = page_of(face, frame).expect("a page");
                    let land = map.page(page);
                    assert_eq!((land.width as usize, land.height as usize), page.size);
                    // The middle of the pixels that are greener than they are blue.
                    let (mut n, mut across, mut down) = (0.0, 0.0, 0.0);
                    for (i, p) in land.bgra.as_chunks::<4>().0.iter().enumerate() {
                        if p[1] > p[0] {
                            n += 1.0;
                            across += f64::from(u32::try_from(i % page.size.0).unwrap_or(0));
                            down += f64::from(u32::try_from(i / page.size.0).unwrap_or(0));
                        }
                    }
                    assert!(n > 20.0, "{face:?} {frame:?}: {n} pixels of land");
                    let (x, y) = marked(face, frame, place);
                    assert!(
                        (across / n - f64::from(x)).abs() <= 1.5
                            && (down / n - f64::from(y)).abs() <= 1.5,
                        "{face:?} {frame:?} {middle:?}: land at {}, {}, marked at {x}, {y}",
                        across / n,
                        down / n
                    );
                }
            }
        }
    }

    /// Horizon has no page of the game's to draw on.
    ///
    /// Behaviour: none (Horizon's map is its own)
    #[test]
    fn horizon_has_no_page() {
        assert_eq!(page_of(Interface::Horizon, None), None);
    }
}
