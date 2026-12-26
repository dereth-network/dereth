//! The drawn map on a map page: the part of the world a page's picture shows, drawn from the land
//! at the page's own size, for a page to lay inside its frame in place of the game's own map.
//!
//! Each interface's page shows a square of the world on a rectangle of its picture ([`Page`]), as
//! its marks and its coordinates measure it, so a place falls on the same spot of either map.
//! [`PageKeeper`] keeps the land drawn for the page that is shown, and draws it again for another
//! page or another world.

use std::sync::Arc;

use dereth_client_contract::panels::map::MapFrame;
use dereth_dat::RetailDatStore;
use dereth_map_picture::build::OffFrame;
use dereth_map_picture::{Pixels, Rows as _};

use super::{at, draw, Stage, Steps, WorldMap, FINE, SIDE, VERTS};

/// The part of a map page's picture that shows the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    /// The square of the world it shows.
    pub world: MapFrame,
    /// How many pixels across and down it is drawn.
    pub size: (usize, usize),
}

/// How many pixels of the drawing each way go into one of a page's: enough to smooth it, and few
/// enough that a road, drawn a pixel wide or more, still shows.
const SMOOTH: f64 = 3.0;

impl Page {
    /// The drawing the page's pixels are taken from: the whole picture's side.
    fn side(&self) -> usize {
        // LINT-OK: a page of a few hundred pixels and a world of a few hundred units.
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let side = (self.size.0 as f64 * SMOOTH * units() / self.world.side) as usize;
        side.clamp(1, SIDE * FINE)
    }

    /// For each of `n` pixels, the drawing's pixels under it, first and past the last: `lo` the
    /// first pixel's near edge and `step` a pixel's width, both in the drawing's pixels, of
    /// `side`. A pixel off the drawing takes the edge's.
    fn spans(n: usize, lo: f64, step: f64, side: usize) -> Vec<(usize, usize)> {
        // LINT-OK: held inside the drawing.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let hold = |v: f64| (v.round().max(0.0) as usize).min(side);
        (0..n)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)] // LINT-OK: a page's pixel.
                let near = i as f64 * step + lo;
                let from = hold(near).min(side - 1);
                (from, hold(near + step).max(from + 1))
            })
            .collect()
    }
}

/// The whole picture's side in map units.
fn units() -> f64 {
    #[allow(clippy::cast_precision_loss)] // LINT-OK: 2041.
    let units = VERTS as f64 / 10.0;
    units
}

/// A page being drawn, a row at a time.
struct Drawing {
    page: Page,
    side: usize,
    across: Vec<(usize, usize)>,
    down: Vec<(usize, usize)>,
    out: Vec<u8>,
}

impl Drawing {
    fn new(page: Page) -> Self {
        let side = page.side();
        // The drawing's pixels in a map unit. The whole picture's west edge is the first vertex's
        // own coordinate, and its north edge as far past the last one as a vertex is across.
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a picture's side.
        let px = side as f64 / units();
        let (w, h) = page.size;
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a page's size.
        let (wide, high) = (
            page.world.side * px / w.max(1) as f64,
            page.world.side * px / h.max(1) as f64,
        );
        let west = (page.world.west - at(0)) * px;
        let north = (at(0) + units() - page.world.south - page.world.side) * px;
        Self {
            page,
            side,
            across: Page::spans(w, west, wide, side),
            down: Page::spans(h, north, high, side),
            out: Vec::with_capacity(w * h * 4),
        }
    }

    /// Draw the next row; whether there was one.
    fn row(&mut self, map: &WorldMap) -> bool {
        let row = self.out.len() / (self.page.size.0 * 4).max(1);
        let Some(&(top, bottom)) = self.down.get(row) else {
            return false;
        };
        let (Some(&(first, _)), Some(&(_, last))) = (self.across.first(), self.across.last())
        else {
            return false;
        };
        let sheet: draw::Sheet<'_> = map.sheet(self.side);
        let mut drawn = vec![0u8; (last - first) * 4];
        let mut sums = vec![[0u32; 3]; self.across.len()];
        for y in top..bottom {
            sheet.draw_row(y, first, &mut drawn);
            for (sum, &(x0, x1)) in sums.iter_mut().zip(&self.across) {
                for p in drawn[(x0 - first) * 4..(x1 - first) * 4].as_chunks::<4>().0 {
                    for (s, c) in sum.iter_mut().zip(p) {
                        *s += u32::from(*c);
                    }
                }
            }
        }
        for (sum, &(x0, x1)) in sums.iter().zip(&self.across) {
            let n = u32::try_from((x1 - x0) * (bottom - top)).unwrap_or(1);
            let mean = |s: u32| u8::try_from((s + n / 2) / n).unwrap_or(u8::MAX);
            self.out
                .extend([mean(sum[0]), mean(sum[1]), mean(sum[2]), 0xFF]);
        }
        true
    }

    fn done(self) -> Pixels {
        Pixels::new(self.page.size, self.out)
    }
}

impl WorldMap {
    /// The part of the world `page` shows, at its size: each pixel the mean of the drawing's under
    /// it, and past the world's edge the sea there.
    #[must_use]
    pub fn page(&self, page: Page) -> Pixels {
        let mut drawing = Drawing::new(page);
        while drawing.row(self) {}
        drawing.done()
    }
}

/// The work of a page's land: the world read and prepared, then the page drawn.
struct PageSteps {
    page: Page,
    build: Steps,
    drawing: Option<(Arc<WorldMap>, Drawing)>,
}

impl dereth_map_picture::build::Steps for PageSteps {
    type Done = Pixels;

    fn step(&mut self) -> Option<Result<Pixels, String>> {
        if let Some((map, drawing)) = &mut self.drawing {
            if drawing.row(map) {
                return None;
            }
            return self.drawing.take().map(|(_, d)| Ok(d.done()));
        }
        match self.build.step()? {
            Ok(built) => {
                self.drawing = Some((built.map, Drawing::new(self.page)));
                None
            }
            Err(e) => Some(Err(e)),
        }
    }
}

/// The land drawn for the map page that is shown: worked out off the frame the first time a page
/// asks for it, and again for another page or another world's data. Only the page's own picture is
/// kept.
#[derive(Debug, Default)]
pub struct PageKeeper {
    /// The data and the page the land is for.
    asked: Option<(Arc<RetailDatStore>, Page)>,
    build: Option<OffFrame<PageSteps>>,
    land: Option<Arc<Pixels>>,
}

impl PageKeeper {
    /// The land of `store`'s world for `page`, once it is drawn; nothing with no page, and nothing
    /// where the data holds no world.
    pub fn keep(
        &mut self,
        store: &Arc<RetailDatStore>,
        page: Option<Page>,
    ) -> Option<&Arc<Pixels>> {
        let Some(page) = page else {
            *self = Self::default();
            return None;
        };
        let same = |(s, p): &(Arc<RetailDatStore>, Page)| Arc::ptr_eq(s, store) && *p == page;
        if !self.asked.as_ref().is_some_and(same) {
            let steps = PageSteps {
                page,
                build: Steps {
                    store: Arc::clone(store),
                    overview: false,
                    stage: Stage::Start,
                },
                drawing: None,
            };
            *self = Self {
                asked: Some((Arc::clone(store), page)),
                build: Some(OffFrame::start("map page", steps)),
                land: None,
            };
        }
        if let Some(done) = self.build.as_mut().and_then(OffFrame::poll) {
            self.done(done);
        }
        self.land.as_ref()
    }

    /// Wait for the land asked for, so that [`Self::keep`] next answers with it.
    pub fn finish(&mut self) {
        if let Some(build) = self.build.take() {
            self.done(build.wait());
        }
    }

    fn done(&mut self, done: Result<Pixels, String>) {
        self.build = None;
        match done {
            Ok(land) => self.land = Some(Arc::new(land)),
            Err(e) => tracing::warn!("the map page's land was not drawn: {e}"),
        }
    }
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
