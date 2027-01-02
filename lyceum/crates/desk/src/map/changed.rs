//! The land a month changed in the client's files, place by place: what was done to each, where it
//! is when it is too small to be seen, and the way from one to the next.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use dereth_primitives::Vec3;
use egui::{Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Ui, WidgetInfo, WidgetType};
use glam::DVec3;
use lyceum_annals::stands::Point;
use lyceum_annals::tell::number;
use lyceum_annals::Atlas;
use lyceum_dats::{Did, LandDid, Month, Tally};
use lyceum_stage::{world, Place};
use lyceum_widgets::theme::{self, DARK};
use lyceum_widgets::{Icon, Mark};
use rayon::prelude::*;

use super::eye::Stood;
use super::over::{chip, said};
use super::{Brings, Map, Scene};
use crate::page::records::does;
use crate::stands::coordinates;

/// A landblock's side, in meters.
const SIDE: f64 = 192.0;
/// A place smaller than this in the picture, in the window's points, has a ring around it.
const SMALL: f32 = 26.0;
/// How far from its middle a ring is, and how near another one is to share it.
const RING: f32 = 9.0;
const NEAR: f32 = 20.0;

/// Landblocks side by side that the month changed the land of, or one whose rooms alone it did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub blocks: Vec<u16>,
    pub did: LandDid,
}

/// All the land a month changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// Its landblocks, in order; those of which something is another, not only written anew.
    pub blocks: Vec<u16>,
    /// What was done to each of them.
    dids: Vec<LandDid>,
    /// Where they are: on the land first, the largest place before the others, then rooms.
    pub areas: Vec<Area>,
}

impl Changed {
    /// What `did`, of the file of the land, says; told from the files of the month and of the one
    /// before it, as far as those are here.
    pub fn of(did: &Did, months: Option<(&Month, &Month)>) -> Self {
        let ids = [&did.new, &did.changed, &did.gone].into_iter();
        // LINT-OK: the high half of a cell's number.
        #[allow(clippy::cast_possible_truncation)]
        let all: BTreeSet<u16> = ids
            .flat_map(|n| n.iter())
            .map(|id| (id.raw() >> 16) as u16)
            .collect();
        let one = |b: u16| (b, LandDid::of(did, b, months));
        let all: Vec<u16> = all.into_iter().collect();
        let all = all.into_par_iter().map(one);
        Self::made(all.filter(|a| !a.1.is_nothing()).collect())
    }

    /// What was done to each of these landblocks, which are in order.
    pub(crate) fn made(all: Vec<(u16, LandDid)>) -> Self {
        let (blocks, dids): (Vec<u16>, Vec<LandDid>) = all.into_iter().unzip();
        let areas = areas(&blocks, &dids);
        Self {
            blocks,
            dids,
            areas,
        }
    }

    /// The landblocks with what was done to each.
    pub(crate) fn all(&self) -> impl Iterator<Item = (u16, LandDid)> + '_ {
        self.blocks.iter().copied().zip(self.dids.iter().copied())
    }

    /// What was done to the landblock `block`.
    pub fn did(&self, block: u16) -> Option<&LandDid> {
        let i = self.blocks.binary_search(&block).ok()?;
        self.dids.get(i)
    }
}

/// The places `blocks` make, with what was done to each.
fn areas(blocks: &[u16], dids: &[LandDid]) -> Vec<Area> {
    let mut open: BTreeSet<u16> = BTreeSet::new();
    let mut out = Vec::new();
    for (block, did) in blocks.iter().zip(dids) {
        if did.is_open() {
            open.insert(*block);
        } else {
            // The landblocks of dungeons lie side by side, and have nothing to do with each other.
            out.push(Area {
                blocks: vec![*block],
                did: *did,
            });
        }
    }
    while let Some(first) = open.pop_first() {
        let mut all = vec![first];
        let mut next = 0;
        while let Some(block) = all.get(next).copied() {
            next += 1;
            let [x, y] = block.to_be_bytes().map(i32::from);
            for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                let beside = [x + dx, y + dy].map(u8::try_from);
                if let [Ok(x), Ok(y)] = beside {
                    all.extend(open.take(&u16::from_be_bytes([x, y])));
                }
            }
        }
        all.sort_unstable();
        let mut did = LandDid::default();
        for block in &all {
            if let Ok(i) = blocks.binary_search(block) {
                did.add(&dids[i]);
            }
        }
        out.push(Area { blocks: all, did });
    }
    out.sort_by_key(|a| {
        let open = a.did.is_open();
        let size = if open { a.blocks.len() } else { 0 };
        (
            !open,
            Reverse(size),
            Reverse(a.did.rooms.all()),
            a.blocks[0],
        )
    });
    out
}

/// What was done, as a person reads it: `terrain height and roads changed, 2 buildings added`.
pub(crate) fn says(did: &LandDid) -> String {
    let mut out: Vec<String> = Vec::new();
    let ground = [
        (did.heights > 0, "terrain height"),
        (did.kinds > 0, "terrain type"),
        (did.roads > 0, "roads"),
        (did.growth > 0, "plants and rocks"),
        (did.ground, "terrain"),
        (did.stands, "buildings or objects"),
    ];
    let such: Vec<&str> = ground.iter().filter(|g| g.0).map(|g| g.1).collect();
    out.extend(such.split_last().map(|(last, all)| match all {
        [] => format!("{last} changed"),
        all => format!("{} and {last} changed", all.join(", ")),
    }));
    let mut tell = |all: Tally, names: (&str, &str)| {
        let sorts = [
            (all.new, Mark::New),
            (all.changed, Mark::Changed),
            (all.gone, Mark::Gone),
        ];
        let some = sorts.into_iter().filter(|s| s.0 > 0);
        out.extend(some.map(|(n, mark)| does(n, names, mark)));
    };
    tell(did.buildings, ("building", "buildings"));
    tell(did.objects, ("object", "objects"));
    tell(did.rooms, ("room", "rooms"));
    out.join(", ")
}

impl Area {
    /// Its corners in the world, to the south-west and the north-east.
    fn corners(&self) -> (DVec3, DVec3) {
        let far = Vec3::new(192.0, 192.0, 0.0);
        let at = |b: &u16, at: Vec3| world(u32::from(*b) << 16, at);
        let low = self.blocks.iter().map(|b| at(b, Vec3::ZERO));
        let high = self.blocks.iter().map(|b| at(b, far));
        (
            low.reduce(DVec3::min).unwrap_or_default(),
            high.reduce(DVec3::max).unwrap_or_default(),
        )
    }

    /// What it is called where `place` is shown: by the named place it is at, or by its landblock.
    fn name(&self, names: Option<&Atlas>, scene: &Scene<'_>, place: Place) -> String {
        let own = self.blocks[0];
        // Rooms may be a house's too.
        let deep = place == Place::Dungeon(own) || names.is_some_and(|n| n.is_dungeon(own));
        if deep && !self.did.is_open() {
            return scene.dungeon(own);
        }
        self.called(names)
    }

    /// The same of one on the land.
    pub(crate) fn called(&self, names: Option<&Atlas>) -> String {
        let (low, high) = self.corners();
        let center = (low + high) * 0.5;
        // The landblocks nearest to its middle first.
        let mut blocks = self.blocks.clone();
        let middle = |b: &u16| world(u32::from(*b) << 16, Vec3::new(96.0, 96.0, 0.0));
        blocks.sort_by(|a, b| {
            let far = |b| middle(b).distance_squared(center);
            far(a).total_cmp(&far(b))
        });
        let point = |b: &u16| Point {
            cell: u32::from(*b) << 16 | 1,
            at: [SIDE * 0.5, SIDE * 0.5, 0.0],
        };
        let site = names.and_then(|n| blocks.iter().find_map(|b| n.near(point(b))));
        let first = blocks[0];
        match (site, blocks.len()) {
            (Some(site), 1) => format!("Near {}, landblock {first:04X}", site.name),
            (Some(site), n) => format!("Near {}, {} landblocks", site.name, number(n)),
            (None, 1) => format!("Landblock {first:04X} at {}", coordinates(center)),
            (None, n) => format!("{} landblocks near {}", number(n), coordinates(center)),
        }
    }

    /// Its name and what was done to it.
    fn title(&self, scene: &Scene<'_>, place: Place) -> String {
        let name = self.name(scene.names, scene, place);
        format!("{name}: {}", says(&self.did))
    }
}

impl Map {
    /// The place the person went to last, when it is one of this month's.
    fn stop(&self, scene: &Scene<'_>) -> Option<usize> {
        let land = scene.land?;
        let (at, i) = self.stop?;
        (at == scene.now.at && i < land.areas.len()).then_some(i)
    }

    /// Goes to the next place whose land the month changed, or `back` to the one before.
    pub(super) fn walk(&mut self, scene: &Scene<'_>, back: bool) {
        let Some(land) = scene.land else {
            // They are shown first.
            (self.land, self.stop) = (true, None);
            self.brings = Some(Brings::Changed);
            return;
        };
        let n = land.areas.len();
        if n == 0 {
            return;
        }
        let i = match (self.stop(scene), back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.go(scene, i);
    }

    /// Goes to place `i`.
    fn go(&mut self, scene: &Scene<'_>, i: usize) {
        let Some(area) = scene.land.and_then(|l| l.areas.get(i)) else {
            return;
        };
        self.land = true;
        self.stop = Some((scene.now.at, i));
        self.spot = None;
        self.brings = Some(if area.did.is_open() {
            Brings::Land(area.blocks.clone())
        } else {
            Brings::Rooms(area.blocks[0])
        });
    }

    /// Says over the picture, from `at` on, where the month changed the land, and leads from one
    /// place to the next.
    pub(super) fn says_changed(&mut self, ui: &Ui, scene: &Scene<'_>, place: Place, at: Pos2) {
        let Some(land) = scene.land.filter(|l| !l.areas.is_empty()) else {
            return;
        };
        let (back, next) = chip(ui, at, "Previous", Some(Icon::Left), None);
        let (on, next) = chip(ui, next, "Next", None, Some(Icon::Right));
        let n = land.areas.len();
        let words = match self.stop(scene) {
            Some(i) => {
                let next = said(ui, next, &format!("{} of {}", number(i + 1), number(n)));
                said(ui, next, &land.areas[i].title(scene, place));
                None
            }
            None if n == 1 => Some(land.areas[0].title(scene, place)),
            None => Some(format!("{} changed places", number(n))),
        };
        if let Some(words) = words {
            said(ui, next, &words);
        }
        let on = on.on_hover_text("Next changed place (N)");
        let back = back.on_hover_text("Previous changed place (Shift+N)");
        if on.clicked() || back.clicked() {
            self.takes = true;
            self.walk(scene, back.clicked());
        }
    }

    /// Rings around the places that are too small in the picture to be seen; a press on one leads
    /// there.
    pub(super) fn rings(
        &mut self,
        ui: &Ui,
        scene: &Scene<'_>,
        stood: &Stood,
        on: &dyn Fn(DVec3) -> Option<Pos2>,
    ) {
        let Some(land) = scene.land.filter(|_| stood.place == Place::Outdoors) else {
            return;
        };
        // Each with its places, those that would lie over one another together.
        let mut rings: Vec<(Pos2, Vec<usize>)> = Vec::new();
        for (i, area) in land.areas.iter().enumerate() {
            let (low, high) = area.corners();
            let (Some(a), Some(b), Some(center)) = (on(low), on(high), on((low + high) * 0.5))
            else {
                continue;
            };
            let size = (b - a).abs();
            if size.x.max(size.y) >= SMALL || !scene.rect.contains(center) {
                continue;
            }
            match rings.iter_mut().find(|r| r.0.distance(center) < NEAR) {
                Some(ring) => ring.1.push(i),
                None => rings.push((center, vec![i])),
            }
        }
        for (center, all) in rings {
            let far = if all.len() > 1 { RING + 2.0 } else { RING };
            let rect = Rect::from_center_size(center, egui::Vec2::splat(2.0 * far));
            let id = ui.id().with(("changed land", land.areas[all[0]].blocks[0]));
            let r = ui.interact(rect, id, Sense::click());
            let words = match all[..] {
                [i] => land.areas[i].title(scene, stood.place),
                _ => format!("{} changed places", number(all.len())),
            };
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
            let ink = if r.hovered() || r.has_focus() {
                Color32::WHITE
            } else {
                DARK.changed.ink
            };
            let painter = ui.painter();
            painter.circle_stroke(
                center,
                far,
                Stroke::new(4.0, Color32::from_black_alpha(130)),
            );
            painter.circle_stroke(center, far, Stroke::new(2.0, ink));
            if all.len() > 1 {
                let at = center + egui::vec2(far + 3.0, 0.0);
                let many = number(all.len());
                for (by, ink) in [(1.0, Color32::BLACK), (0.0, ink)] {
                    let at = at + egui::Vec2::splat(by);
                    painter.text(at, Align2::LEFT_CENTER, &many, theme::small_bold(), ink);
                }
            }
            let r = r.on_hover_text(format!("{words}. Click to zoom in."));
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.takes = true;
                match all[..] {
                    [i] => self.go(scene, i),
                    _ => {
                        let some = all.iter().flat_map(|i| land.areas[*i].blocks.iter());
                        self.brings = Some(Brings::Land(some.copied().collect()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the editor's map says of the land a month changed)
    use dereth_primitives::DataId;

    use super::*;

    #[test]
    fn landblocks_side_by_side_are_one_place_and_dungeons_are_each_their_own() {
        let all = |ids: &[u32]| ids.iter().copied().map(DataId).collect();
        let did = Did {
            new: all(&[0x0105_0100, 0x0106_0100, 0x0106_0101]),
            changed: all(&[
                0x1010_FFFF,
                0x2020_FFFF,
                0x2121_FFFE,
                0x2121_FFFF,
                0x2222_FFFF,
            ]),
            gone: all(&[]),
        };
        let changed = Changed::of(&did, None);
        let areas: Vec<_> = changed.areas.iter().map(|a| a.blocks.clone()).collect();
        assert_eq!(
            areas,
            [
                vec![0x2020, 0x2121, 0x2222],
                vec![0x1010],
                vec![0x0106],
                vec![0x0105]
            ]
        );
        assert_eq!(changed.blocks.len(), 6);
        let says = |i: usize| super::says(&changed.areas[i].did);
        assert_eq!(says(0), "terrain and buildings or objects changed");
        assert_eq!(says(2), "2 rooms added");
        assert!(changed.did(0x2121).is_some() && changed.did(0x3030).is_none());
    }
}
