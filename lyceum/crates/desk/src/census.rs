//! How many of a world's things a month brings, changes and takes out, by what they are: the
//! numbers beside every name in the list at the left. And how many have which field in it, and
//! which word there: what is offered first where one is typed. A change moves the numbers of the
//! things it touches; the world isn't counted again.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use lyceum_annals::ask::When;
use lyceum_annals::timeline::Seen;
use lyceum_annals::typing::Counts as Used;
use lyceum_annals::{Annals, ItemId, NameId, Read, State, Type, View};
use rayon::prelude::*;

use crate::doer::Picture;
use crate::job::{Jobs, Slot};
use crate::thing::value;

/// How many things stand so to a month, in the order of [`When::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts([u32; 7]);

impl Counts {
    /// How many stand so.
    #[must_use]
    pub fn of(&self, when: When) -> u32 {
        self.0[when as usize]
    }

    /// How many the world has in the month.
    #[must_use]
    pub fn here(&self) -> u32 {
        self.of(When::New) + self.of(When::Changed) + self.of(When::Earlier)
    }

    fn turn(&mut self, when: Option<When>, by: bool) {
        if let Some(w) = when {
            let n = &mut self.0[w as usize];
            *n = if by { *n + 1 } else { n.saturating_sub(1) };
        }
    }

    pub(crate) fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += b;
        }
    }
}

/// The things of a world counted as they stand to a month.
#[derive(Clone, Debug)]
pub struct Census {
    pub at: usize,
    /// The picture they were counted in.
    pub picture: Arc<Picture>,
    /// By kind.
    pub kinds: Vec<Counts>,
    /// Of a kind whose things are of types, by the type's value.
    pub types: BTreeMap<(u8, i64), Counts>,
    /// How many things of each kind have a field in the month, by the field's place.
    have: Vec<Vec<u32>>,
    /// How many have a value there, of the fields whose values are words.
    read: HashMap<(u8, NameId, i64), u32>,
    /// Which those fields are, by kind.
    words: Arc<Vec<Vec<bool>>>,
}

/// The field that says the type of a kind's things, when it is one of a few words.
const TYPE: &str = "type";

impl Census {
    #[must_use]
    pub fn of(picture: &Arc<Picture>, at: usize) -> Self {
        let view = picture.view();
        let annals = view.annals;
        let kinds = annals.schema.kinds.len();
        let all = (0..kinds).filter_map(|k| u8::try_from(k).ok());
        let mut items: Vec<ItemId> = all.flat_map(|k| annals.of_kind(k)).copied().collect();
        items.extend(view.draft.made(annals));
        let words = Arc::new(words_of(annals));
        let empty = || Self {
            at,
            picture: Arc::clone(picture),
            kinds: vec![Counts::default(); kinds],
            types: BTreeMap::new(),
            have: vec![Vec::new(); kinds],
            read: HashMap::new(),
            words: Arc::clone(&words),
        };
        let parts: Vec<Self> = items
            .par_chunks(4096)
            .map(|run| {
                let mut out = empty();
                let mut state = State::default();
                for item in run {
                    out.count(&view, *item, &mut state, true);
                }
                out
            })
            .collect();
        parts.into_iter().fold(empty(), |mut all, part| {
            for (a, b) in all.kinds.iter_mut().zip(&part.kinds) {
                a.add(b);
            }
            for (t, b) in &part.types {
                all.types.entry(*t).or_default().add(b);
            }
            for (a, b) in all.have.iter_mut().zip(&part.have) {
                a.resize(a.len().max(b.len()), 0);
                for (a, b) in a.iter_mut().zip(b) {
                    *a += b;
                }
            }
            for (v, n) in &part.read {
                *all.read.entry(*v).or_default() += n;
            }
            all
        })
    }

    /// Takes `item` as it stands in `view` in (`by`) or out.
    fn count(&mut self, view: &View<'_>, item: ItemId, state: &mut State, by: bool) {
        if !view.knows(item) {
            return;
        }
        let seen = Seen::of(view, item, self.at);
        let when = When::of(seen);
        let kind = view.kind_of(item);
        self.kinds[usize::from(kind)].turn(when, by);
        let Some(stands) = seen.stands(self.at) else {
            return;
        };
        view.fold_item(item, stands, state, &mut |_| {});
        if stands == self.at {
            self.count_fields(view, kind, state, by);
        }
        let types = view.annals.schema.type_of(kind, TYPE, &[]);
        let Some(Type::Name(of)) = types else {
            return;
        };
        let v = value(view, state, TYPE);
        let named = view.annals.schema.meaning.named(of);
        let n = v.and_then(|v| v.int().or_else(|| named?.value(v.str()?)));
        if let Some(n) = n {
            self.types.entry((kind, n)).or_default().turn(when, by);
        }
    }

    /// Takes what a thing of `kind` has in the month, as `state` says it, in or out.
    fn count_fields(&mut self, view: &View<'_>, kind: u8, state: &State, by: bool) {
        let turn = |n: &mut u32| *n = if by { *n + 1 } else { n.saturating_sub(1) };
        let words = Arc::clone(&self.words);
        let words = &words[usize::from(kind)];
        let have = &mut self.have[usize::from(kind)];
        for f in &state.fields {
            let at = f.name.place();
            if have.len() <= at {
                have.resize(at + 1, 0);
            }
            turn(&mut have[at]);
            if words.get(at) == Some(&true) {
                if let Some(v) = view.value(f.value).int() {
                    turn(self.read.entry((kind, f.name, v)).or_default());
                }
            }
        }
    }

    /// Counts anew what of the things `touched` stands otherwise in `picture`.
    pub fn follow(&mut self, picture: &Arc<Picture>, touched: &[ItemId]) {
        let was = Arc::clone(&self.picture);
        let mut state = State::default();
        let (before, after) = (was.view(), picture.view());
        for item in touched {
            self.count(&before, *item, &mut state, false);
            self.count(&after, *item, &mut state, true);
        }
        self.picture = Arc::clone(picture);
    }

    /// Of all the world's things together.
    #[must_use]
    pub fn all(&self) -> Counts {
        let mut out = Counts::default();
        for k in &self.kinds {
            out.add(k);
        }
        out
    }
}

impl Used for Census {
    fn have(&self, kind: u8, field: &str) -> Option<u32> {
        let name = self.picture.view().name_id(field);
        let all = self.have.get(usize::from(kind))?;
        Some(name.map_or(0, |n| all.get(n.place()).copied().unwrap_or(0)))
    }

    fn read(&self, kind: u8, field: &str, value: i64) -> Option<u32> {
        let name = self.picture.view().name_id(field)?;
        let words = self.words.get(usize::from(kind))?;
        let is = words.get(name.place()) == Some(&true);
        is.then(|| self.read.get(&(kind, name, value)).copied().unwrap_or(0))
    }
}

/// Of each kind, whether the values of a field are words, one for each of them: by the place of the
/// field's name.
fn words_of(annals: &Annals) -> Vec<Vec<bool>> {
    let schema = &annals.schema;
    let kinds = (0_u8..).zip(&schema.kinds);
    let of = |kind: u8| {
        let all = annals.field_names();
        all.map(|(_, name)| schema.is_worded(kind, name)).collect()
    };
    kinds.map(|(k, _)| of(k)).collect()
}

/// So many things are counted again in the frame that shows them changed. Of more, the world is.
const AT_ONCE: usize = 100;

/// So many of a person's last steps can be caught up with.
const STEPS: usize = 64;

/// The census of the month being worked in, as far as it is taken.
#[derive(Debug, Default)]
pub(crate) struct Counted {
    of: Slot<(usize, u64), Census>,
    /// Goes up whenever the world is to be counted again.
    again: u64,
    /// What each of the last pictures touched of the one before it, by its number.
    steps: VecDeque<(u64, Vec<ItemId>)>,
    /// Nothing is known of what the pictures up to this one touched.
    until: u64,
}

impl Counted {
    /// Has the month at `at` counted, unless it is, and what it says kept to `picture`.
    pub fn want(&mut self, jobs: &Jobs, picture: &Arc<Picture>, at: usize) {
        self.count(jobs, picture, at);
        let key = (at, self.again);
        let there = self.of.get_mut().filter(|c| c.at == at);
        let Some(c) = there.filter(|c| c.picture.revision != picture.revision) else {
            return;
        };
        let from = c.picture.revision;
        let late = self.steps.iter().filter(|s| s.0 > from);
        let mut touched: Vec<ItemId> = late.flat_map(|s| &s.1).copied().collect();
        touched.sort_unstable();
        touched.dedup();
        if from >= self.until && touched.len() <= AT_ONCE {
            c.follow(picture, &touched);
        } else if self.of.has(&key) {
            self.again += 1;
            self.count(jobs, picture, at);
        }
    }

    fn count(&mut self, jobs: &Jobs, picture: &Arc<Picture>, at: usize) {
        let now = Arc::clone(picture);
        let job = move || Census::of(&now, at);
        self.of.want(jobs, &(at, self.again), job);
    }

    /// The changes are `picture` now, which `touched` these things.
    pub fn follow(&mut self, picture: &Picture, touched: &[ItemId]) {
        if touched.len() > AT_ONCE {
            self.steps.clear();
            self.until = picture.revision;
            return;
        }
        self.steps.push_back((picture.revision, touched.to_vec()));
        if self.steps.len() > STEPS {
            self.until = self.steps.pop_front().map_or(self.until, |s| s.0);
        }
    }

    /// The last there is, which is of the month before while this one is counted.
    pub fn get(&self) -> Option<&Census> {
        self.of.get()
    }
}
