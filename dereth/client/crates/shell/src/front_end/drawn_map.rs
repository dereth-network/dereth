//! The drawn map on the map pages: the land drawn for the interface that is shown, handed to what
//! draws that interface once it is ready ([`dereth_client_contract::options::drawn_map`]).

use std::sync::Arc;

use dereth_client_contract::options::interface::Interface;
use dereth_client_contract::panels::map::{MapFrame, MapZoom};
use dereth_primitives::num::math;
use dereth_scene::world_map::page::{Page, PageKeeper};
use dereth_scene::world_map::Pixels;

use super::*;

/// The land drawn for the map page, and what was last handed to the modern interface's drawer.
#[derive(Debug, Default)]
pub(crate) struct DrawnMap {
    pub(super) keeper: PageKeeper,
    /// The page the land is for.
    page: Option<Page>,
    pub(super) hand: MapHand,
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

/// How much a notch of the wheel zooms, as on Horizon's map.
const WHEEL_STEP: f64 = 1.25;

/// How far the pointer goes with the button down, in pixels, before the press is a drag.
const DRAG: f64 = 4.0;

/// What becomes of one of the window's events over the drawn map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MapInput {
    /// It is the interface's, as it would be without the drawn map.
    Pass,
    /// It zoomed or moved the map, or may yet.
    Kept,
    /// The button is let go without a drag: the press kept until now is the interface's, and then
    /// its release.
    Click,
}

/// The left button held down on the drawn map.
#[derive(Debug, Clone, Copy)]
struct Hold {
    /// Where the pointer was when the map last followed it: where it was pressed until it drags.
    at: (f64, f64),
    dragging: bool,
}

/// A map page's drawn map as the player looks at it: the part zoomed in on, and a drag of it.
#[derive(Debug, Default)]
pub(super) struct MapHand {
    /// The part of the world the player asked for; `None` for the whole.
    zoom: Option<MapFrame>,
    hold: Option<Hold>,
}

impl MapHand {
    /// Answer `event` on a page showing `whole` on the screen's `land` (`(x, y, w, h)`), the
    /// pointer at `at` and `over` it with nothing between.
    fn event(
        &mut self,
        whole: MapFrame,
        (x, y, w, h): (i32, i32, i32, i32),
        (at, over): ((f64, f64), bool),
        event: &dereth_input::host::HostEvent,
    ) -> MapInput {
        use dereth_input::host::HostEvent;
        use dereth_input::keys::MouseButton;
        let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
        let now = self.zoom.unwrap_or(whole);
        match event {
            HostEvent::MouseWheel { notches } if over => {
                let about = ((at.0 - f64::from(x)) / w, (at.1 - f64::from(y)) / h);
                self.look(
                    whole,
                    now.zoomed(whole, about, math::pow(WHEEL_STEP, f64::from(*notches))),
                );
                MapInput::Kept
            }
            HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed: true,
            } if over => {
                self.hold = Some(Hold {
                    at,
                    dragging: false,
                });
                MapInput::Kept
            }
            HostEvent::CursorMoved { x, y } => {
                if let Some(hold) = &mut self.hold {
                    let by = (x - hold.at.0, y - hold.at.1);
                    if hold.dragging || math::hypot(by.0, by.1) >= DRAG {
                        *hold = Hold {
                            at: (*x, *y),
                            dragging: true,
                        };
                        self.look(whole, now.dragged(whole, (by.0 / w, by.1 / h)));
                    }
                }
                // The interface still follows the pointer.
                MapInput::Pass
            }
            HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed: false,
            } => match self.hold.take() {
                Some(hold) if hold.dragging => MapInput::Kept,
                Some(_) => MapInput::Click,
                None => MapInput::Pass,
            },
            _ => MapInput::Pass,
        }
    }

    fn look(&mut self, whole: MapFrame, part: MapFrame) {
        self.zoom = (part.side < whole.side).then_some(part);
    }
}

impl<H: Host> ClientShell<H> {
    /// Keep the drawn map ready while the player has chosen it and is in the world, and say on the
    /// view whether the page shows it, and the part of it the player has zoomed in on: until it is
    /// drawn the page shows the game's own. The page opens on the whole of it each time.
    pub(super) fn follow_drawn_map(&mut self, cx: &mut Cx<'_, H>) {
        let face = self.shown_interface();
        let wanted = dereth_client_contract::options::drawn_map::chosen()
            && cx.hud().player_body
            && self.map_frame.settled();
        let page = wanted
            .then(|| page_of(face, cx.hud().era.map_frame))
            .flatten();
        if self.drawn_map.page != page || self.map_land((0.0, 0.0)).is_none() {
            self.drawn_map.page = page;
            self.drawn_map.hand = MapHand::default();
        }
        let map = &mut self.drawn_map;
        let land = map.keeper.keep(cx.store(), page, map.hand.zoom);
        let (land, shown) = match land {
            Some(land) => (Some(Arc::clone(land.picture)), land.zoom),
            None => (None, None),
        };
        let taken = if face == Interface::Classic {
            match (self.classic.active_mut(), &land) {
                (Some(ui), Some(land)) => ui.take_drawn_land(cx, land),
                _ => false,
            }
        } else {
            self.hand_on_land(cx, land.as_ref());
            land.is_some()
        };
        let places = &self.drawn_map.keeper;
        let era = &mut cx.hud_mut().era;
        era.drawn_map = taken;
        let shown = shown.filter(|_| taken);
        if era.map_zoom.as_ref().map(|z| z.shown) != shown {
            era.map_zoom = shown.map(|shown| MapZoom {
                shown,
                places: places.places(),
            });
        }
    }

    /// Hand the modern interface's drawer the land its page shows, once for each.
    fn hand_on_land(&mut self, cx: &mut Cx<'_, H>, land: Option<&Arc<Pixels>>) {
        let handed = &mut self.drawn_map.handed;
        let Some(land) = land else {
            *handed = None;
            return;
        };
        if handed.as_ref().is_some_and(|had| Arc::ptr_eq(had, land)) {
            return;
        }
        cx.present_mut().set_drawn_picture(
            dereth_client_runtime::assets::MAP_PICTURE,
            Arc::new(dereth_primitives::TextureData {
                width: land.width,
                height: land.height,
                format: dereth_primitives::TextureFormat::Bgra8,
                levels: vec![land.bgra.clone()],
            }),
        );
        *handed = Some(Arc::clone(land));
    }

    /// Where on screen the shown interface's map page shows the world, `(x, y, w, h)`, while it
    /// does, and whether the pointer at `at` is over it with nothing of the interface's between.
    pub(super) fn map_land(&self, at: (f32, f32)) -> Option<((i32, i32, i32, i32), bool)> {
        if let Some(ui) = self.classic.active() {
            use dereth_primitives::num::to_i32;
            return ui.map_land((to_i32(at.0), to_i32(at.1)));
        }
        if self.horizon.active {
            return None;
        }
        use dereth_ui_screens::mapradar::map::{child, SHIPPED_NOTE_BINDING};
        let ui = &self.modern.ui.as_ref()?.ui;
        let image = ui
            .get_child_recursive(ui.root(), child::MAP_IMAGE)
            .filter(|h| ui.is_visible(*h))?;
        let (b, area) = (ui.screen_box(image), SHIPPED_NOTE_BINDING.2);
        let land = (
            b.x0 + area.x0,
            b.y0 + area.y0,
            area.x1 - area.x0 + 1,
            area.y1 - area.y0 + 1,
        );
        let over = plugins::modern_map_at(ui, None, at.0, at.1).is_some();
        Some((land, over))
    }

    /// One of the window's events, which nothing of the plugins' kept, at the drawn map: over it
    /// the wheel zooms, and a drag with the left button moves it. A press is kept until it is a
    /// drag or is let go, so a click is the interface's as it always was. Without the drawn map
    /// on the page, nothing is kept.
    pub(super) fn drawn_map_input(
        &mut self,
        cx: &Cx<'_, H>,
        event: &dereth_input::host::HostEvent,
    ) -> MapInput {
        let (Some(page), true) = (self.drawn_map.page, cx.hud().era.drawn_map) else {
            return MapInput::Pass;
        };
        let at = self.plugins.layer.input.mouse;
        let Some((land, over)) = self.map_land(at) else {
            return MapInput::Pass;
        };
        let at = (f64::from(at.0), f64::from(at.1));
        self.drawn_map
            .hand
            .event(page.world, land, (at, over), event)
    }

    /// The left button is up, or the window has lost it: whoever took its release, the drawn map
    /// is no longer held.
    pub(super) fn let_go_of_map(&mut self) {
        self.drawn_map.hand.hold = None;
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

    /// The left button's press and release on a page, and the pointer's moves between.
    fn play(
        hand: &mut MapHand,
        whole: MapFrame,
        at: (f64, f64),
        moves: &[(f64, f64)],
    ) -> (MapInput, MapInput) {
        use dereth_input::host::HostEvent;
        const LAND: (i32, i32, i32, i32) = (100, 50, 200, 200);
        let button = |pressed| HostEvent::MouseInput {
            button: dereth_input::keys::MouseButton::Left,
            pressed,
        };
        let press = hand.event(whole, LAND, (at, true), &button(true));
        let mut last = at;
        for &(x, y) in moves {
            let moved = HostEvent::CursorMoved { x, y };
            let taken = hand.event(whole, LAND, ((x, y), true), &moved);
            assert_eq!(taken, MapInput::Pass, "the interface follows the pointer");
            last = (x, y);
        }
        (
            press,
            hand.event(whole, LAND, (last, false), &button(false)),
        )
    }

    /// A press let go where it was, or as near as a hand holds still, is a click; one that moves
    /// further drags the map by as much, and is none. The whole map has nowhere to go.
    ///
    /// Behaviour: map.drawn.zooms-with-the-wheel-and-moves-with-a-drag
    #[test]
    fn a_press_is_a_click_until_the_pointer_moves_and_then_it_moves_the_map() {
        let whole = MapFrame {
            west: -100.0,
            south: -100.0,
            side: 200.0,
        };
        let part = MapFrame {
            west: 0.0,
            south: 0.0,
            side: 20.0,
        };
        let mut hand = MapHand {
            zoom: Some(part),
            hold: None,
        };
        let click = (MapInput::Kept, MapInput::Click);
        let drag = (MapInput::Kept, MapInput::Kept);
        assert_eq!(play(&mut hand, whole, (150.0, 90.0), &[]), click);
        assert_eq!(
            play(&mut hand, whole, (150.0, 90.0), &[(152.0, 91.0)]),
            click
        );
        assert_eq!(hand.zoom, Some(part));
        // Forty pixels right and twenty down, of two hundred that show twenty units.
        let moves = [(160.0, 90.0), (190.0, 110.0)];
        assert_eq!(play(&mut hand, whole, (150.0, 90.0), &moves), drag);
        let moved = hand.zoom.expect("still zoomed in");
        assert!((moved.west + 4.0).abs() < 1e-9 && (moved.south - 2.0).abs() < 1e-9);
        assert!((moved.side - 20.0).abs() < 1e-9);
        // As far as the world's edge and no further.
        play(&mut hand, whole, (150.0, 90.0), &[(9000.0, 90.0)]);
        assert!((hand.zoom.expect("zoomed in").west + 100.0).abs() < 1e-9);
        hand.zoom = None;
        assert_eq!(play(&mut hand, whole, (150.0, 90.0), &moves), drag);
        assert_eq!(hand.zoom, None);
    }

    /// Horizon has no page of the game's to draw on.
    ///
    /// Behaviour: none (Horizon's map is its own)
    #[test]
    fn horizon_has_no_page() {
        assert_eq!(page_of(Interface::Horizon, None), None);
    }
}
