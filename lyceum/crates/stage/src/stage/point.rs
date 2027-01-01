//! The pointer's side of the view: what a point of the picture shows, and what lies under a place
//! of the world.

use dereth_primitives::Vec3;
use glam::{DVec2, DVec3};

use super::Stage;
use crate::card::Seen;
use crate::land::BLOCK;
use crate::lens::{landblock, outdoors, world, Lens, Ray};
use crate::look::{Cut, Look, Place};
use crate::pick::{meets, Hit};
use crate::source::Layer;
use crate::thing::{Record, What};

/// How far above a place its floor may be, in meters: a thing stands a little in the ground as
/// often as on it.
const SUNK: f64 = 0.6;
/// How level a face is that something can stand on: the height of its normal.
pub(super) const LEVEL: f32 = 0.6;

impl Stage {
    /// The camera and size of the picture last drawn.
    #[must_use]
    pub fn lens(&self) -> Option<Lens> {
        let (look, size) = self.last.as_ref()?;
        Some(Lens::new(&look.camera, *size))
    }

    /// Whether the host's device is an imaginary one, as some tests run on: it draws nothing, so
    /// the pointer finds nothing, and there is only where things stand to go by.
    #[must_use]
    pub fn is_imaginary(&self) -> bool {
        self.card.is_imaginary()
    }

    /// What the picture last drawn shows at the point `at`, counted from its upper left corner,
    /// and where in the world that is.
    #[must_use]
    pub fn pick(&self, at: [u32; 2]) -> Option<Hit> {
        let (look, size) = self.last.as_ref()?;
        if at[0] >= size[0] || at[1] >= size[1] {
            return None;
        }
        let lens = Lens::new(&look.camera, *size);
        let Seen { id, at, depth } = self.card.find_one(at)?;
        let ray = lens.ray(at);
        let number = id & 0x0FFF_FFFF;
        // LINT-OK: a landblock's number.
        #[allow(clippy::cast_possible_truncation)]
        let block = number as u16;
        match id >> 28 {
            1 => {
                let (point, normal) = self
                    .land
                    .meets(&ray, &look.cut)
                    .unwrap_or_else(|| (lens.place(at, depth), glam::Vec3::Z));
                Some(on_land(point, normal))
            }
            3 => {
                let mut middle = Vec3::new(BLOCK / 2.0, BLOCK / 2.0, 0.0);
                middle.z = self.land.ground(block, middle.x, middle.y).0;
                Some(Hit {
                    what: counted(number),
                    ..on_land(world(u32::from(block) << 16, middle), glam::Vec3::Z)
                })
            }
            _ => {
                let (what, record) = self.book.at(number.checked_sub(1)?)?;
                let model = self.kept.model(record.model());
                let seen = lens.place(at, depth);
                let far = (seen - ray.from).dot(ray.toward);
                let hair = 0.01 / lens.points_a_meter(seen);
                let met = meets(&ray, far, hair, record, self.kept.triangles(record.model()));
                let (point, normal) = met.unwrap_or_else(|| {
                    // Its marker, which stands for the whole of it.
                    let origin = record.place(Vec3::ZERO);
                    let reach = f64::from(record.size * (model.radius + 1.0)) * 2.0;
                    let near = model.count > 0 && seen.distance(origin) < reach;
                    (if near { seen } else { origin }, glam::Vec3::Z)
                });
                Some(if record.cell & 0xFFFF >= 0x100 {
                    hit(what, record.cell, point, normal)
                } else {
                    Hit {
                        what,
                        ..on_land(point, normal)
                    }
                })
            }
        }
    }

    /// What a pointer means that is at the point `at` of the picture last drawn, or a little
    /// beside it: of the host's things and the marks that count some of them the one that shows
    /// nearest to it, up to `reach` points away.
    #[must_use]
    pub fn pick_near(&self, at: [u32; 2], reach: u32) -> Option<What> {
        let (_, size) = self.last.as_ref()?;
        if at[0] >= size[0] || at[1] >= size[1] {
            return None;
        }
        let near = self.card.find_near(at, reach).into_iter();
        let mut near = near.filter_map(|id| {
            let number = id & 0x0FFF_FFFF;
            match id >> 28 {
                0 => {
                    let what = self.book.at(number.checked_sub(1)?)?.0;
                    matches!(what, What::Thing(_)).then_some(what)
                }
                3 => Some(counted(number)),
                _ => None,
            }
        });
        near.next()
    }

    /// Everything that shows in the picture last drawn between two corners of a box, in the
    /// order of [`What`]. Ground and counts are not among it.
    #[must_use]
    pub fn pick_box(&self, a: [u32; 2], b: [u32; 2]) -> Vec<What> {
        let Some((_, size)) = &self.last else {
            return Vec::new();
        };
        let from = [0, 1].map(|i| a[i].min(b[i]).min(size[i] - 1));
        let to = [0, 1].map(|i| a[i].max(b[i]).min(size[i] - 1) + 1);
        let slots = self.card.find_all(from, to, self.book.records().len());
        let mut out: Vec<What> = slots
            .into_iter()
            .filter_map(|s| Some(self.book.at(s)?.0))
            .collect();
        out.sort_unstable();
        out
    }

    /// How high the land lies at `at`, east and north in world meters, and which way it faces
    /// there: what a thing moved over it comes to stand on. Nothing where there is no land, and
    /// until it is read.
    #[must_use]
    pub fn ground(&self, at: DVec2) -> Option<(f32, Vec3)> {
        let side = f64::from(BLOCK) * 255.0;
        let (block, p) = landblock(at.extend(0.0));
        let on = at.min_element() >= 0.0 && at.max_element() < side && self.land.has(block);
        let (height, n) = self.land.ground(block, p.x, p.y);
        on.then(|| (height, Vec3::new(n.x, n.y, n.z)))
    }

    /// Where the line of the point `at` of the last picture, from its upper left corner, first
    /// comes to something level to stand on: a room's floor or the land, whatever else is before
    /// it, where the look's cut leaves it.
    #[must_use]
    pub fn surface(&self, at: DVec2) -> Option<Hit> {
        let (look, size) = self.last.as_ref()?;
        let lens = Lens::new(&look.camera, *size);
        let ray = lens.ray(at);
        let land = (look.place == Place::Outdoors)
            .then(|| self.land.meets(&ray, &look.cut))
            .flatten();
        let block = match (look.place, land) {
            (Place::Dungeon(block), _) => block,
            (Place::Outdoors, Some((at, _))) => landblock(at).0,
            // Cut away, the land leaves what is before a flat camera.
            (Place::Outdoors, None) if lens.flat => landblock(ray.meets(lens.eye, lens.ahead)?).0,
            (Place::Outdoors, None) => return None,
        };
        let far = |p: DVec3| (p - ray.from).dot(ray.toward);
        let floor = self.floor(&ray, block, |p| self.leaves(look, p));
        match (floor, land) {
            (Some((cell, p, n)), land) if land.is_none_or(|l| far(p) < far(l.0) + 0.05) => {
                Some(hit(What::Room { cell }, cell, p, n))
            }
            (_, Some((p, n))) => Some(on_land(p, n)),
            _ => None,
        }
    }

    /// What something at `at` stands on: the floor of a room of the place last shown, or the
    /// land; and in which cell it is there. Nothing where there is neither below it.
    #[must_use]
    pub fn under(&self, at: DVec3) -> Option<Hit> {
        let (look, _) = self.last.as_ref()?;
        let ray = Ray {
            from: at + DVec3::Z * SUNK,
            toward: DVec3::NEG_Z,
        };
        let land = (look.place == Place::Outdoors)
            .then(|| self.land.meets(&ray, &Cut::default()))
            .flatten();
        let block = match look.place {
            Place::Dungeon(block) => block,
            Place::Outdoors => landblock(at).0,
        };
        let floor = self.floor(&ray, block, |_| true);
        match (floor, land) {
            (Some((cell, p, n)), land) if land.is_none_or(|l| p.z > l.0.z - 0.05) => {
                Some(hit(What::Room { cell }, cell, p, n))
            }
            (_, Some((p, n))) => Some(on_land(p, n)),
            _ => None,
        }
    }

    /// Whether `look` leaves something at `at` in the picture.
    fn leaves(&self, look: &Look, at: DVec3) -> bool {
        let over = look
            .cut
            .above_ground
            .filter(|_| look.place == Place::Outdoors);
        look.cut.has(at)
            && over.is_none_or(|over| {
                let (block, p) = landblock(at);
                p.z - self.land.ground(block, p.x, p.y).0 <= over
            })
    }

    /// Where `ray` first meets a floor of the rooms of `block` that `counts`: the room's cell,
    /// the place, and which way it faces.
    fn floor(
        &self,
        ray: &Ray,
        block: u16,
        counts: impl Fn(DVec3) -> bool,
    ) -> Option<(u32, DVec3, glam::Vec3)> {
        let mut best: Option<(f64, (u32, DVec3, glam::Vec3))> = None;
        for room in self.rooms(block) {
            if !self.comes_by(ray, room) {
                continue;
            }
            for face in self.kept.triangles(room.model()) {
                let met = meets(ray, 0.0, 1e-4, room, std::iter::once(face));
                let Some((p, n)) = met.filter(|(p, n)| n.z > LEVEL && counts(*p)) else {
                    continue;
                };
                let far = (p - ray.from).dot(ray.toward);
                if best.as_ref().is_none_or(|b| far < b.0) {
                    best = Some((far, (room.cell, p, n)));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Whether `ray` comes near enough to `room` to meet any of it.
    fn comes_by(&self, ray: &Ray, room: &Record) -> bool {
        let model = self.kept.model(room.model());
        let [x, y, z] = model.center;
        let off = room.place(Vec3::new(x, y, z)) - ray.from;
        let aside = off - ray.toward * off.dot(ray.toward);
        aside.length() < f64::from(model.radius * room.size) + 0.1
    }

    /// The rooms of `block` that stand, those of its houses and the last dungeon's.
    pub(super) fn rooms(&self, block: u16) -> impl Iterator<Item = &Record> {
        [Layer::Housed, Layer::Dungeon]
            .into_iter()
            .filter_map(move |layer| self.own.get(&(block, layer)))
            .flatten()
            .filter(|w| matches!(w, What::Room { .. }))
            .filter_map(|w| self.book.record(*w))
    }

    /// Whether the room `cell` belongs to a building of the land, by what is read so far; the
    /// others are a dungeon's.
    #[must_use]
    pub fn is_housed(&self, cell: u32) -> bool {
        // LINT-OK: the two halves of a cell's number.
        #[allow(clippy::cast_possible_truncation)]
        let (block, room) = ((cell >> 16) as u16, cell as u16);
        self.housed.get(&block).is_some_and(|r| r.contains(&room))
    }
}

/// The mark a picture has for `number`: that of a landblock, or of its dungeon.
const fn counted(number: u32) -> What {
    // LINT-OK: a landblock's number, and above it whether the dungeon is meant.
    #[allow(clippy::cast_possible_truncation)]
    let block = number as u16;
    if number >> 16 == 0 {
        What::Count { block }
    } else {
        What::Dungeon { block }
    }
}

/// What is met at `at` on something that faces `normal`, in the room `cell`.
fn hit(what: What, cell: u32, at: DVec3, normal: glam::Vec3) -> Hit {
    let at = (at - world(cell, Vec3::ZERO)).as_vec3();
    Hit {
        what,
        cell,
        at: Vec3::new(at.x, at.y, at.z),
        normal: Vec3::new(normal.x, normal.y, normal.z),
    }
}

/// The same on the land.
fn on_land(at: DVec3, normal: glam::Vec3) -> Hit {
    let (cell, at) = outdoors(at);
    Hit {
        what: What::Ground {
            // LINT-OK: a cell's landblock is its high half.
            #[allow(clippy::cast_possible_truncation)]
            block: (cell >> 16) as u16,
        },
        cell,
        at,
        normal: Vec3::new(normal.x, normal.y, normal.z),
    }
}
