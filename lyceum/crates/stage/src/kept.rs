//! The models a view keeps: their corners and faces in two long rows, just as the card has them,
//! and where each model's are.
//!
//! The rows are the card's to draw from and the view's own to pick with. A model that changes
//! stays where it is when it fits there, as nearly all do from one month's files to another's,
//! and is put at their end otherwise. Nothing else ever moves, so a change costs what it touches.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use dereth_primitives::{DataId, Vec3};

use crate::color::Mask;
use crate::mesh::{Corner, Face, Mesh, RoomShape};

/// The place of the model of a thing that has none, which is always a marker. The place before
/// it is an empty slot's.
pub(crate) const NONE: u32 = 1;

/// Room for the corners and for the faces of a world's models, some 600,000, and of those that
/// some other months' files bring, so that no picture waits while their rows grow.
const WORLD: usize = 1 << 21;

/// Parts of a row this many bytes apart are written as one: the gap costs less than another
/// write.
const GAP: usize = 1024;

/// What a model is made from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    /// A setup or a part of the data files.
    Model(DataId),
    Room(RoomShape),
}

/// A model as the card keeps it, 32 bytes. One without faces is drawn as a marker.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct Model {
    pub center: [f32; 3],
    pub radius: f32,
    /// Its first face, how many hide what is behind them, and how many there are.
    pub first: u32,
    pub solid: u32,
    pub count: u32,
    /// The color of the whole.
    pub tone: u32,
}

/// What a view knows of a model besides.
#[derive(Debug, Default)]
struct Known {
    /// What it is made from; nothing for the first two.
    shape: Option<Shape>,
    /// Its places in the rows of corners and faces, which it needn't fill.
    corners: Range<usize>,
    faces: Range<usize>,
    /// [`Mesh::print`], once it is read.
    print: Option<u64>,
    /// The portal records it was read from, there or not.
    from: Box<[DataId]>,
}

/// Every model of a view.
#[derive(Debug)]
pub(crate) struct Kept {
    models: Twin<Model>,
    known: Vec<Known>,
    places: HashMap<Shape, u32>,
    corners: Twin<Corner>,
    /// Their corners and masks named by their places in the whole rows.
    faces: Twin<Face>,
    /// Every mask a face has, after one that none has. They are few, and kept for good.
    masks: Twin<Mask>,
    mask_places: HashMap<Arc<Mask>, u32>,
    /// The most bytes the card can keep of a row.
    most: usize,
}

/// What the card must still be told of.
pub(crate) struct News<'a> {
    pub models: Part<'a, Model>,
    pub corners: Part<'a, Corner>,
    pub faces: Part<'a, Face>,
    pub masks: Part<'a, Mask>,
}

/// A row, and the parts of it that changed.
pub(crate) type Part<'a, T> = (&'a [T], Vec<Range<usize>>);

/// A row just as the card has it, but for what the card must still be told of.
#[derive(Debug)]
struct Twin<T> {
    all: Vec<T>,
    changed: Vec<Range<usize>>,
}

impl<T: Pod> Twin<T> {
    /// A row of `first` empty records, that needn't grow for `room` of them.
    fn new(first: usize, room: usize) -> Self {
        let mut all = Vec::with_capacity(room);
        all.resize(first, T::zeroed());
        Self {
            all,
            changed: std::iter::once(0..first).collect(),
        }
    }

    /// A place for `n` records: `held` if they fit there, or one at the end, twice as long as
    /// that, so that what grows again and again leaves few gaps.
    fn place(&self, held: &Range<usize>, n: usize) -> Range<usize> {
        if n <= held.len() {
            return held.clone();
        }
        let end = self.all.len();
        end..end + n.max(2 * held.len())
    }

    /// Put `new` at the beginning of `place`.
    fn put(&mut self, place: &Range<usize>, new: impl IntoIterator<Item = T>) {
        if self.all.len() < place.end {
            self.all.resize(place.end, T::zeroed());
        }
        let mut n = 0;
        for (to, new) in self.all[place.clone()].iter_mut().zip(new) {
            *to = new;
            n += 1;
        }
        self.changed.push(place.start..place.start + n);
    }

    /// The row, and what changed since this was last asked.
    fn news(&mut self) -> Part<'_, T> {
        self.changed.sort_unstable_by_key(|r| r.start);
        let mut runs: Vec<Range<usize>> = Vec::new();
        for part in self.changed.drain(..).filter(|r| !r.is_empty()) {
            match runs.last_mut() {
                Some(run) if part.start <= run.end + GAP / size_of::<T>() => {
                    run.end = run.end.max(part.end);
                }
                _ => runs.push(part),
            }
        }
        (&self.all, runs)
    }
}

impl Kept {
    /// Room for no model yet, on a card that can keep `most` bytes in a row.
    pub fn new(most: usize) -> Self {
        let none = || Known {
            print: Some(0),
            ..Known::default()
        };
        Self {
            models: Twin::new(2, 0),
            known: vec![none(), none()],
            places: HashMap::new(),
            corners: Twin::new(0, WORLD),
            faces: Twin::new(0, WORLD),
            masks: Twin::new(1, 0),
            mask_places: HashMap::new(),
            most,
        }
    }

    /// The place of the model `shape`, and whether it is new here and must be read.
    pub fn place(&mut self, shape: &Shape) -> (u32, bool) {
        if let Some(&at) = self.places.get(shape) {
            return (at, false);
        }
        let i = self.known.len();
        // LINT-OK: a world has some tens of thousands of models.
        #[allow(clippy::cast_possible_truncation)]
        let at = i as u32;
        self.models.put(&(i..i + 1), [Model::default()]);
        self.known.push(Known {
            shape: Some(shape.clone()),
            ..Known::default()
        });
        self.places.insert(shape.clone(), at);
        (at, true)
    }

    /// Every model's place, and what it is made from.
    pub fn shapes(&self) -> impl Iterator<Item = (u32, &Shape)> {
        (0..)
            .zip(&self.known)
            .filter_map(|(at, k)| Some((at, k.shape.as_ref()?)))
    }

    /// The models that weren't read yet, and those read from a record that `is_other`: their
    /// places, and what they are made from.
    pub fn other_with(&self, is_other: impl Fn(DataId) -> bool) -> Vec<(u32, Shape)> {
        self.shapes()
            .filter(|(at, _)| {
                let known = &self.known[*at as usize];
                known.print.is_none() || known.from.iter().any(|id| is_other(*id))
            })
            .map(|(at, shape)| (at, shape.clone()))
            .collect()
    }

    /// Know that the model at `at` was read from the portal records `from`.
    pub fn made_from(&mut self, at: u32, from: Box<[DataId]>) {
        self.known[at as usize].from = from;
    }

    /// What the model at `at` is made from.
    pub fn shape(&self, at: u32) -> Option<&Shape> {
        self.known.get(at as usize)?.shape.as_ref()
    }

    /// Keep `mesh` as the model at `at`; nothing when the files have none. Says whether that
    /// changed the model. One there is no room for on the card stays a marker.
    pub fn put(&mut self, at: u32, mesh: Option<&Mesh>) -> bool {
        let i = at as usize;
        let empty = Mesh::default();
        let mesh = mesh.unwrap_or(&empty);
        let known = &mut self.known[i];
        if known.print.replace(mesh.print).unwrap_or(0) == mesh.print {
            return false;
        }
        let corners = self.corners.place(&known.corners, mesh.corners.len());
        let faces = self.faces.place(&known.faces, mesh.faces.len());
        let masks = self.masks.all.len() + mesh.masks.len();
        let fits = |end: usize, each: usize| end * each <= self.most;
        if !fits(corners.end, size_of::<Corner>())
            || !fits(faces.end, size_of::<Face>())
            || !fits(masks, size_of::<Mask>())
        {
            self.models.put(&(i..i + 1), [Model::default()]);
            return true;
        }
        let masks: Vec<u32> = std::iter::once(0)
            .chain(mesh.masks.iter().map(|m| {
                *self.mask_places.entry(Arc::clone(m)).or_insert_with(|| {
                    let end = self.masks.all.len();
                    self.masks.put(&(end..end + 1), [**m]);
                    // LINT-OK: a world has some hundreds of them.
                    #[allow(clippy::cast_possible_truncation)]
                    let at = end as u32;
                    at
                })
            }))
            .collect();
        // LINT-OK: a row is at most 4 GiB, 20 bytes each.
        #[allow(clippy::cast_possible_truncation)]
        let (base, first, solid, count) = (
            corners.start as u32,
            faces.start as u32,
            mesh.solid as u32,
            mesh.faces.len() as u32,
        );
        self.models.put(
            &(i..i + 1),
            [Model {
                center: [mesh.center.x, mesh.center.y, mesh.center.z],
                radius: mesh.radius,
                first,
                solid,
                count,
                tone: u32::from_le_bytes(mesh.tone),
            }],
        );
        self.corners.put(&corners, mesh.corners.iter().copied());
        self.faces
            .put(&faces, mesh.faces.iter().map(|f| f.moved(base, &masks)));
        known.corners = corners;
        known.faces = faces;
        true
    }

    /// Whether the model at `at` was read, whatever the files had for it.
    pub fn is_read(&self, at: u32) -> bool {
        self.known
            .get(at as usize)
            .is_some_and(|k| k.print.is_some())
    }

    /// The model at `at`.
    pub fn model(&self, at: u32) -> Model {
        self.models
            .all
            .get(at as usize)
            .copied()
            .unwrap_or_default()
    }

    /// The triangles of the model at `at`, in its own meters.
    pub fn triangles(&self, at: u32) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let m = self.model(at);
        let first = m.first as usize;
        let faces = &self.faces.all[first..first + m.count as usize];
        faces.iter().map(|f| {
            f.corners.map(|c| {
                let [x, y, z] = self.corners.all[c as usize].at;
                Vec3::new(x, y, z)
            })
        })
    }

    /// What the card must be told of since this was last asked; nothing when it knows it all.
    pub fn news(&mut self) -> Option<News<'_>> {
        self.is_changed().then(|| News {
            models: self.models.news(),
            corners: self.corners.news(),
            faces: self.faces.news(),
            masks: self.masks.news(),
        })
    }

    /// Whether there is anything to tell the card.
    pub fn is_changed(&self) -> bool {
        // Nothing changes but with a model.
        !self.models.changed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;

    /// A strip of `faces` triangles that starts at `x`.
    fn strip(x: f32, faces: u32) -> Mesh {
        let corners = (0..faces + 2).map(|i| {
            let (along, side) = (i / 2, i % 2);
            Corner {
                #[allow(clippy::cast_precision_loss)] // a few thousand
                at: [x + along as f32, side as f32, 0.0],
                normal: 0,
                spot: 0,
            }
        });
        let faces = (0..faces).map(|i| Face {
            corners: [i, i + 1, i + 2],
            color: i,
            mask: 0,
        });
        Mesh {
            corners: corners.collect(),
            solid: faces.len(),
            faces: faces.collect(),
            print: u64::from(x.to_bits()) + 1,
            ..Mesh::default()
        }
    }

    fn model(n: u32) -> Shape {
        Shape::Model(DataId(0x0100_0000 + n))
    }

    /// The triangles of the model at `at`, and those `mesh` has.
    fn both(kept: &Kept, at: u32, mesh: &Mesh) -> [Vec<[Vec3; 3]>; 2] {
        let corner = |c: u32| {
            let [x, y, z] = mesh.corners[c as usize].at;
            Vec3::new(x, y, z)
        };
        let its = mesh.faces.iter().map(|f| f.corners.map(corner));
        [kept.triangles(at).collect(), its.collect()]
    }

    #[test]
    fn a_model_is_asked_for_once_and_read_once() {
        let mut kept = Kept::new(usize::MAX);
        let (at, new) = kept.place(&model(1));
        assert!(new && !kept.is_read(at));
        assert_eq!(kept.place(&model(1)), (at, false));
        assert_eq!(kept.shape(at), Some(&model(1)));
        assert!(kept.put(at, Some(&strip(0.0, 4))));
        assert!(kept.is_read(at));
        kept.news();
        assert!(!kept.put(at, Some(&strip(0.0, 4))), "it is that already");
        assert!(kept.news().is_none());
        // One the files don't have is read as well, and changes nothing.
        let (at, _) = kept.place(&model(2));
        kept.news();
        assert!(!kept.put(at, None));
        assert!(kept.is_read(at) && !kept.is_changed());
    }

    /// Where the parts of a row that changed begin and end.
    fn parts<T>((_, changed): &Part<'_, T>) -> Vec<(usize, usize)> {
        changed.iter().map(|r| (r.start, r.end)).collect()
    }

    #[test]
    fn the_card_is_told_of_what_changed_and_of_nothing_else() {
        let mut kept = Kept::new(usize::MAX);
        for n in 0..3u16 {
            let (at, _) = kept.place(&model(n.into()));
            kept.put(at, Some(&strip(n.into(), 400)));
        }
        let news = kept.news().expect("three models");
        assert_eq!(parts(&news.models), [(0, 5)]);
        assert_eq!(parts(&news.corners), [(0, 1206)]);
        assert_eq!(parts(&news.faces), [(0, 1200)]);
        // A new one is put at the end, and one that changes stays where it is.
        let (new, _) = kept.place(&model(9));
        kept.put(new, Some(&strip(9.0, 2)));
        kept.put(3, Some(&strip(30.0, 200)));
        let news = kept.news().expect("one more, and one changed");
        assert_eq!(parts(&news.models), [(3, 6)]);
        assert_eq!(parts(&news.corners), [(402, 604), (1206, 1210)]);
        assert_eq!(parts(&news.faces), [(400, 600), (1200, 1202)]);
        assert!(kept.news().is_none());
    }

    #[test]
    fn a_model_changed_again_and_again_leaves_few_gaps_and_harms_no_other() {
        let mut kept = Kept::new(usize::MAX);
        let still = strip(-50.0, 300);
        let (busy, _) = kept.place(&model(1));
        let (fixed, _) = kept.place(&model(2));
        let mut last = Mesh::default();
        for n in 0..500u16 {
            last = strip(f32::from(n), u32::from(n) + 1);
            kept.put(busy, Some(&last));
            kept.put(fixed, Some(&still));
        }
        let news = kept.news().expect("both");
        assert!(news.faces.0.len() < 300 + 4 * 500, "{}", news.faces.0.len());
        for (at, mesh) in [(fixed, &still), (busy, &last)] {
            let [held, its] = both(&kept, at, mesh);
            assert_eq!(held, its);
        }
        // Gone for a month and back, it is where it was.
        let had = kept.model(busy);
        kept.put(busy, None);
        assert_eq!(kept.model(busy).count, 0);
        kept.put(busy, Some(&last));
        assert_eq!(kept.model(busy), had);
    }

    #[test]
    fn a_model_the_card_has_no_room_for_stays_a_marker() {
        let mut kept = Kept::new(20 * 1000);
        let (small, _) = kept.place(&model(1));
        let (large, _) = kept.place(&model(2));
        kept.put(small, Some(&strip(0.0, 500)));
        kept.put(large, Some(&strip(1.0, 600)));
        assert_eq!(kept.model(small).count, 500);
        assert_eq!(kept.model(large), Model::default());
        assert!(kept.is_read(large));
    }

    #[test]
    fn a_mask_two_models_share_is_kept_once() {
        let mut kept = Kept::new(usize::MAX);
        let mask = Arc::new(Mask::zeroed());
        for n in 0..2u16 {
            let mut mesh = strip(f32::from(n), 1);
            mesh.faces[0].mask = 1;
            // Read by two threads, it is there twice.
            mesh.masks.push(Arc::new(*mask));
            let (at, _) = kept.place(&model(n.into()));
            kept.put(at, Some(&mesh));
        }
        let news = kept.news().expect("two models");
        assert_eq!(news.masks.0.len(), 2, "after the one no face has");
        assert_eq!(
            news.faces.0.iter().map(|f| f.mask).collect::<Vec<_>>(),
            [1, 1]
        );
    }
}
