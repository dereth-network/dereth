//! Going from one set of data files to another.

use std::sync::Arc;

use glam::DVec2;

use super::{Dungeon, Stage};
use crate::files::{Changed, Files};
use crate::land::BLOCK;
use crate::lens::Lens;
use crate::reader::Want;
use crate::source::{Layer, Read, Source};

/// What of the files must be read before the view shows them.
#[derive(Debug)]
pub(super) enum Behind {
    All,
    /// These records, and what they are part of.
    Only(Changed),
}

/// What changed of a landblock.
struct Touched {
    block: u16,
    land: bool,
    info: bool,
    rooms: bool,
}

impl Stage {
    /// Show the world of `files` from now on, whatever they have. What was read before stays
    /// until the new is ready, and what turns out to be the same isn't sent to the card again:
    /// each record and model by itself, the land as a whole.
    pub fn read(&mut self, files: Arc<dyn Files>) {
        self.turn_to(Source::new(files));
        self.behind = Behind::All;
        self.unread = self
            .kept
            .shapes()
            .map(|(at, shape)| (at, shape.clone()))
            .collect();
        self.ask_for_all();
        self.ask_for_dungeon();
        self.ask_for_growth(|_| true);
    }

    /// Show the world of `files`, which have nothing but `changed` otherwise than the ones it
    /// shows now: another month's. It is what [`Self::read`] does, but only those records are
    /// read, and what they are part of, the nearest to the camera first.
    pub fn change(&mut self, files: Arc<dyn Files>, changed: &Changed) {
        let busy = self.busy();
        let changed = match &self.behind {
            Behind::Only(before) if busy => before.with(changed),
            Behind::All if busy => return self.read(files),
            _ => changed.clone(),
        };
        let Some((source, seeds)) = self.source.after(Arc::clone(&files), &changed) else {
            return self.read(files);
        };
        self.turn_to(source);
        self.unread = self.kept.other_with(|id| changed.portal(id));
        let blocks = self.touched(&changed);
        let land: Vec<u16> = blocks.iter().filter(|t| t.land).map(|t| t.block).collect();
        if !land.is_empty() {
            let (was, line) = (Arc::clone(&self.land), self.card.line());
            self.ask(Want::Now, move |s| s.land_of(&was, &land, &line));
        }
        for &Touched { block, info, .. } in &blocks {
            if info {
                self.ask(Want::Next, move |s| s.standing_on(block));
            }
        }
        for t in &blocks {
            let block = t.block;
            if t.info || t.rooms && self.housed.contains_key(&block) {
                self.ask(Want::Later, move |s| s.rooms(block, Layer::Housed));
            }
            if (t.info || t.rooms) && !busy && self.looks_into(block) {
                self.ask_for_dungeon();
            }
        }
        if busy {
            // They may have been on their way.
            self.ask_for_dungeon();
        }
        let grounds = |b: u16| {
            let at = blocks.iter().find(|t| t.block == b);
            at.is_some_and(|t| t.land || t.info)
        };
        self.ask_for_growth(|b| busy || !seeds || grounds(b));
        self.behind = Behind::Only(changed);
    }

    /// Read from `source` from now on. What was read of the one before is no use, but what was to
    /// go still goes.
    fn turn_to(&mut self, source: Source) {
        let old = std::mem::replace(&mut self.source, Arc::new(source));
        self.reader.restart();
        self.reader.let_go(old);
        let goes = |r: &Read| matches!(r, Read::Layer(_, _, found, _) if found.is_empty());
        self.read.retain(goes);
    }

    fn ask_for_dungeon(&mut self) {
        if let Some(block) = self.dungeon.as_ref().map(Dungeon::block) {
            self.ask(Want::Now, move |s| s.rooms(block, Layer::Dungeon));
        }
    }

    /// Ask again for what grows on the landblocks near the camera, of those that `which` names.
    fn ask_for_growth(&mut self, which: impl Fn(u16) -> bool) {
        let grown: Vec<u16> = self.grown.iter().copied().filter(|b| which(*b)).collect();
        for block in grown {
            self.ask(Want::Later, move |s| s.growth(block));
        }
    }

    /// The landblocks `changed` has records of, the nearest to the camera first.
    fn touched(&self, changed: &Changed) -> Vec<Touched> {
        // LINT-OK: the high half of a cell's number.
        #[allow(clippy::cast_possible_truncation)]
        let block = |id: &dereth_primitives::DataId| (id.0 >> 16) as u16;
        let blocks = changed.cell.chunk_by(|a, b| block(a) == block(b));
        let mut out: Vec<Touched> = blocks
            .map(|ids| {
                let any = |of: &dyn Fn(u32) -> bool| ids.iter().any(|id| of(id.0 & 0xFFFF));
                Touched {
                    block: block(&ids[0]),
                    land: any(&|n| n == 0xFFFF),
                    info: any(&|n| n == 0xFFFE),
                    rooms: any(&|n| n < 0xFFFE),
                }
            })
            .collect();
        if let Some((look, size)) = &self.last {
            let eye = Lens::new(&look.camera, *size).eye.truncate() / f64::from(BLOCK);
            let far = |b: u16| {
                let at = DVec2::new(f64::from(b >> 8), f64::from(b & 0xFF)) + 0.5;
                at.distance_squared(eye)
            };
            out.sort_by(|a, b| far(a.block).total_cmp(&far(b.block)));
        }
        out
    }
}
