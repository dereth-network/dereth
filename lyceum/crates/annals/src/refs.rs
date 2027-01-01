//! Who names what: which items say another's name, in which field and in which months, so that
//! "what uses this?" is answered at once for anything a world has ever had ([`Refs::uses`]), and
//! so is what an item names itself ([`Refs::names`]).
//!
//! What a value names is read as the schema says ([`crate::meaning`]). The index has every name any
//! row of any month says, an item's or not: a name no item has is found as well, and so is one that
//! rows share and none sets, such as a landblock's. Of a world with a change in, only what the
//! change touches is read again ([`Refs::with`]).

use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::compile::kind_of;
use crate::draft::View;
use crate::intern::{small, Interned};
use crate::meaning::{Meaning, Naming};
use crate::months::Months;
use crate::run::Read;
use crate::said::{Asked, Pick};
use crate::store::{layer_place, Annals, ItemId, NameId};
use crate::systems::Rules;
use crate::track::Track;
use crate::value::Val;
use crate::words::Words;

/// Who names what in a world, in every month.
#[derive(Clone, Debug)]
pub struct Refs {
    base: Arc<Base>,
    rules: Arc<Rules>,
    over: Arc<Over>,
}

/// Who names what in the world as its files have it.
#[derive(Debug)]
struct Base {
    /// Where its rows name something, and where they say what the game hasn't always had.
    asked: Asked,
    dated: Asked,
    rules: Arc<Rules>,
    /// How many items it has.
    items: u32,
    /// Names rows say that no item has, their places after the items'.
    strange: Interned,
    /// Where each name's posts start; one more than there are names.
    starts: Vec<u32>,
    posts: Vec<Post>,
    /// The first run of months each item is there, and those of the items that come back.
    there: Vec<(u16, u16)>,
    again: HashMap<u32, Months>,
}

/// What a change makes otherwise.
#[derive(Debug, Default)]
struct Over {
    /// The items read again, each with the months it is there.
    there: HashMap<ItemId, Months>,
    /// Names neither the items nor the base's strange ones have, their places after those.
    strange: Interned,
    /// What those items name, by the places of the names.
    posts: Vec<(u32, Post)>,
}

/// One item that says a name in one field, for a run of months.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Post {
    by: u32,
    field: u16,
    how: u16,
    from: u16,
    until: u16,
}

/// The one named is had from there.
const GIVES: u16 = 1;
/// The value may name another as well: the one the world has says which.
const EITHER: u16 = 2;

/// A field of an item that names another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Use {
    pub item: ItemId,
    pub field: NameId,
    /// Whether the other is had from it: sold, dropped, made, worn, placed or cast.
    pub gives: bool,
}

/// Something an item names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub field: NameId,
    /// The way to the value that says it: `create_list[3].weenie_class_id`.
    pub path: String,
    pub name: String,
    /// The item called so, when a row has ever set it.
    pub item: Option<ItemId>,
    /// Whether the world has it that month.
    pub there: bool,
    /// Whether something is wrong when it hasn't. Nothing is with a name things share, such as a
    /// landblock's, nor with one the server knows, or does without.
    pub needed: bool,
    pub gives: bool,
    /// What a person calls it.
    pub title: String,
}

/// Each name the values of `item`, tracked in `track`, may say, with the kind of item called so.
fn posts<R: Read>(
    read: &R,
    asked: &Asked,
    rules: &Rules,
    item: ItemId,
    track: &Track,
    put: &mut impl FnMut(Option<u8>, &str, Post),
) {
    let mut name = String::new();
    asked.each(read, rules, item, track, None, &mut |s| {
        let Some(naming) = s.saying.naming() else {
            return;
        };
        let gives = if naming.gives { GIVES } else { 0 };
        let either = if naming.forms.len() > 1 { EITHER } else { 0 };
        for (n, form) in naming.forms.iter().enumerate() {
            if naming.name(n, s.value, &mut name) {
                let post = Post {
                    by: item.0,
                    field: s.field.0,
                    how: gives | either,
                    from: s.from,
                    until: s.until,
                };
                put(form.kind, &name, post);
            }
        }
    });
}

/// `posts` in order, those that go on where another ends made one with it.
fn joined(posts: &mut Vec<(u32, Post)>) {
    posts.par_sort_unstable();
    posts.dedup_by(|b, a| {
        let same = |p: &(u32, Post)| (p.0, p.1.by, p.1.field, p.1.how);
        let on = same(a) == same(b) && b.1.from <= a.1.until;
        if on {
            a.1.until = a.1.until.max(b.1.until);
        }
        on
    });
}

impl Base {
    fn of(annals: &Annals, rules: Arc<Rules>) -> Self {
        #[derive(Default)]
        struct Part {
            posts: Vec<(u32, Post)>,
            strange: Interned,
            there: Vec<(u16, u16)>,
            again: Vec<(u32, Months)>,
        }
        let asked = Asked::of(annals, Pick::Names);
        let count = small(annals.len());
        let items: Vec<u32> = (0..count).collect();
        let parts: Vec<Part> = items
            .par_chunks(1 << 12)
            .map(|items| {
                let mut out = Part::default();
                let mut track = Track::default();
                let mut own = Vec::new();
                for item in items.iter().map(|i| ItemId(*i)) {
                    let kind = annals.kind_of(item);
                    track.of(annals, item, |n| asked.wants(kind, n));
                    out.there
                        .push(track.there.first().copied().unwrap_or_default());
                    if track.there.len() > 1 {
                        out.again.push((item.0, track.months()));
                    }
                    posts(
                        annals,
                        &asked,
                        &rules,
                        item,
                        &track,
                        &mut |kind, name, post| {
                            let item = kind.and_then(|k| annals.item_of(k, name));
                            let at = item.map_or_else(
                                || count + out.strange.intern(name.as_bytes()),
                                |item| item.0,
                            );
                            own.push((at, post));
                        },
                    );
                    joined(&mut own);
                    out.posts.append(&mut own);
                }
                out
            })
            .collect();
        let mut strange = Interned::default();
        let to: Vec<Vec<u32>> = parts.iter().map(|p| strange.absorb(&p.strange)).collect();
        let all = || {
            parts.iter().zip(&to).flat_map(|(p, to)| {
                p.posts.iter().map(move |(at, post)| {
                    let at = match at.checked_sub(count) {
                        Some(s) => count + to[s as usize],
                        None => *at,
                    };
                    (at as usize, *post)
                })
            })
        };
        let mut starts = vec![0_u32; count as usize + strange.len() + 1];
        for (at, _) in all() {
            starts[at + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let total = starts.last().copied().unwrap_or_default() as usize;
        let mut next = starts.clone();
        let mut by_name = vec![Post::NONE; total];
        for (at, post) in all() {
            by_name[next[at] as usize] = post;
            next[at] += 1;
        }
        Self {
            asked,
            dated: Asked::of(annals, Pick::Dated),
            rules,
            items: count,
            strange,
            starts,
            posts: by_name,
            there: parts.iter().flat_map(|p| &p.there).copied().collect(),
            again: parts.into_iter().flat_map(|p| p.again).collect(),
        }
    }
}

impl Post {
    const NONE: Self = Self {
        by: 0,
        field: 0,
        how: 0,
        from: 0,
        until: 0,
    };
}

impl Refs {
    /// Who names what in the world of `annals`.
    #[must_use]
    pub fn of(annals: &Annals) -> Self {
        let rules = Arc::new(Rules::of(annals));
        Self {
            base: Arc::new(Base::of(annals, Arc::clone(&rules))),
            rules,
            over: Arc::default(),
        }
    }

    /// Who names what in the world of `view`: as here, whose annals it is a change of, but for the
    /// things the change touches. Work done again after every change, of those things alone.
    #[must_use]
    pub fn with(&self, view: &View<'_>) -> Self {
        let mut items = view.draft.items();
        let rules = match Rules::item(view) {
            Some(own) if items.contains(&own) => Arc::new(Rules::of(view)),
            _ => Arc::clone(&self.base.rules),
        };
        if rules != self.base.rules {
            // What hangs on the world's rules says something else now.
            items.extend(self.base.asked.hanging(view.annals));
            items.sort_unstable();
            items.dedup();
        }
        // Of each item: when it is there, what it names that the index knows, and what it doesn't.
        type Own = (ItemId, Months, Vec<(u32, Post)>, Vec<(String, Post)>);
        let asked = &self.base.asked;
        let read: Vec<Own> = items
            .par_iter()
            .with_min_len(16)
            .map_init(Track::default, |track, item| {
                let kind = view.kind_of(*item);
                track.of(view, *item, |n| asked.wants(kind, n));
                let (mut known, mut new) = (Vec::new(), Vec::new());
                posts(
                    view,
                    asked,
                    &rules,
                    *item,
                    track,
                    &mut |kind, name, post| match self.base.place(view.annals, kind, name) {
                        Some(at) => known.push((at, post)),
                        None => new.push((name.to_owned(), post)),
                    },
                );
                (*item, track.months(), known, new)
            })
            .collect();
        let mut over = Over::default();
        for (item, there, known, new) in read {
            over.posts.extend(known);
            for (name, post) in new {
                let at = self.base.names() + over.strange.intern(name.as_bytes());
                over.posts.push((at, post));
            }
            over.there.insert(item, there);
        }
        joined(&mut over.posts);
        Self {
            base: Arc::clone(&self.base),
            rules,
            over: Arc::new(over),
        }
    }

    /// Who names what without the change.
    pub(crate) fn before(&self) -> Self {
        Self {
            base: Arc::clone(&self.base),
            rules: Arc::clone(&self.base.rules),
            over: Arc::default(),
        }
    }

    /// How much the index holds: names, the times one is said, and bytes.
    #[must_use]
    pub fn sizes(&self) -> [usize; 3] {
        let b = &self.base;
        let bytes = b.posts.len() * size_of::<Post>()
            + b.starts.len() * 4
            + b.there.len() * 4
            + b.strange.size()
            + b.strange.len() * 12;
        [b.starts.len() - 1, b.posts.len(), bytes]
    }

    pub(crate) fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Where rows name something, and where they say what the game hasn't always had.
    pub(crate) fn asked(&self) -> (&Asked, &Asked) {
        (&self.base.asked, &self.base.dated)
    }

    /// The items of which something else may be wrong when the world's rules change.
    pub(crate) fn hanging(&self, annals: &Annals) -> Vec<ItemId> {
        let mut out = self.base.asked.hanging(annals);
        out.extend(self.base.dated.asking(annals));
        out
    }

    /// The months the game has the value `value` of the enum `of`; `None` when it always has.
    pub(crate) fn in_game(&self, meaning: &Meaning, of: &str, value: i64) -> Option<&Months> {
        meaning.exists(of, value).map(|t| self.rules.months(t))
    }

    /// Whether the game has the value called `name` of the enum `of` in the month at `at`. One
    /// that nothing is known of counts as had.
    #[must_use]
    pub fn game_has(&self, meaning: &Meaning, of: &str, name: &str, at: usize) -> bool {
        let value = meaning.named(of).and_then(|e| e.value(name));
        value
            .and_then(|v| self.in_game(meaning, of, v))
            .is_none_or(|months| months.has(at))
    }

    /// The months the world has `item`.
    #[must_use]
    pub fn there(&self, item: ItemId) -> Months {
        let changed = self.over.there.get(&item).cloned();
        changed.unwrap_or_else(|| self.there_by_itself(item))
    }

    /// The months the world has `item` by its files alone, without what a change makes of it.
    #[must_use]
    pub fn there_by_itself(&self, item: ItemId) -> Months {
        match self.base.there.get(item.0 as usize) {
            Some((from, until)) => match self.base.again.get(&item.0) {
                Some(all) => all.clone(),
                None => Months::run(*from, *until),
            },
            None => Months::NONE,
        }
    }

    /// Everything that names `item` in the month at `at`, whether or not the world has it then:
    /// each field that does, once.
    #[must_use]
    pub fn uses<R: Read>(&self, read: &R, item: ItemId, at: usize) -> Vec<Use> {
        self.uses_of(read, read.item_name(item), at)
    }

    /// [`Refs::uses`], by name: an item's, one that things share and none is called by, such as
    /// `landblock A9B4`, or one no row has ever set.
    #[must_use]
    pub fn uses_of<R: Read>(&self, read: &R, name: &str, at: usize) -> Vec<Use> {
        let kind = kind_of(&read.annals().schema, name);
        let layer = layer_place(at);
        let posts: Vec<&Post> = self
            .posts(self.place(read.annals(), kind, name))
            .filter(|p| p.from <= layer && layer < p.until)
            .collect();
        let real = |p: &Post| p.how & EITHER == 0 || self.says(read, p, name, at);
        let mut out: Vec<Use> = posts
            .par_iter()
            .with_min_len(256)
            .filter(|p| real(p))
            .map(|p| Use {
                item: ItemId(p.by),
                field: NameId(p.field),
                gives: p.how & GIVES != 0,
            })
            .collect();
        out.sort_unstable();
        // A field that gives it and names it besides gives it.
        out.dedup_by(|b, a| {
            let same = (a.item, a.field) == (b.item, b.field);
            a.gives |= same && b.gives;
            same
        });
        out
    }

    /// Everything that says `value` of the enum `of` in the month at `at`, whatever the field it
    /// says it in: who uses the skill `Axe`. Of a set of flags, what has it among others.
    ///
    /// Nothing is kept of these: everything that may say one is read as it stands that month.
    #[must_use]
    pub fn saying<R: Read>(&self, read: &R, of: &str, value: i64, at: usize) -> Vec<Use> {
        let annals = read.annals();
        let meaning = &annals.schema.meaning;
        let flags = meaning.named(of).is_some_and(|e| e.flags) && value != 0;
        let asked = Asked::of(annals, Pick::Of(of.to_owned()));
        let made = (small(annals.len())..)
            .map(ItemId)
            .take_while(|i| read.knows(*i));
        let mut items = asked.asking(annals);
        items.extend(made);
        let says = |track: &mut Track, item: &ItemId| {
            let mut out: Vec<Use> = Vec::new();
            let kind = read.kind_of(*item);
            track.at_layer(read, *item, at, |n| asked.wants(kind, n));
            asked.each(read, &self.rules, *item, track, None, &mut |s| {
                let said = meaning.enum_value(s.saying, s.value);
                let is = |v: i64| v == value || (flags && v & value == value);
                if said.is_some_and(|(e, v)| e == of && is(v)) {
                    out.push(Use {
                        item: *item,
                        field: s.field,
                        gives: false,
                    });
                }
            });
            out.dedup();
            out
        };
        let there = items.par_iter().with_min_len(64);
        let there = there.filter(|i| self.there(**i).has(at));
        let mut out: Vec<Use> = there
            .map_init(Track::default, says)
            .flatten_iter()
            .collect();
        out.par_sort_unstable();
        out
    }

    /// The ways to the values with which `used` names the item called `name` in the month at `at`.
    #[must_use]
    pub fn ways<R: Read>(&self, read: &R, used: &Use, name: &str, at: usize) -> Vec<String> {
        let mut out = Vec::new();
        self.month(
            read,
            used.item,
            at,
            Some(used.field),
            &mut |s, called, _, _| {
                if called == name {
                    out.push(s.path(read));
                }
            },
        );
        out
    }

    /// What `item` names in the month at `at`, in the order of its fields.
    #[must_use]
    pub fn names<R: Read>(&self, read: &R, words: &Words, item: ItemId, at: usize) -> Vec<Named> {
        let mut out = Vec::new();
        self.month(read, item, at, None, &mut |s, name, item, there| {
            let Some(naming) = s.saying.naming() else {
                return;
            };
            out.push(Named {
                field: s.field,
                path: s.path(read),
                name: name.to_owned(),
                item,
                there,
                needed: naming.needs(name),
                gives: naming.gives,
                title: item.map_or_else(|| name.to_owned(), |i| words.title(read, i, at)),
            });
        });
        out
    }

    /// What `item` can't be without in the month at `at`, of what the world has then: each once.
    pub(crate) fn needs<R: Read>(&self, read: &R, item: ItemId, at: usize) -> Vec<ItemId> {
        let mut out = Vec::new();
        self.month(read, item, at, None, &mut |s, name, item, there| {
            let needed = s.saying.naming().is_some_and(|n| n.needs(name));
            if let Some(i) = item.filter(|i| needed && there && !out.contains(i)) {
                out.push(i);
            }
        });
        out
    }

    /// Each value of `item` that names something in the month at `at`, with the name it is of those
    /// it may be, the item called so, and whether that is there; of the field `only` alone, if any.
    fn month<R: Read>(
        &self,
        read: &R,
        item: ItemId,
        at: usize,
        only: Option<NameId>,
        see: &mut impl FnMut(&crate::said::Said<'_, '_>, &str, Option<ItemId>, bool),
    ) {
        let asked = &self.base.asked;
        let kind = read.kind_of(item);
        let mut track = Track::default();
        track.at_layer(read, item, at, |n| asked.wants(kind, n));
        asked.each(read, &self.rules, item, &track, only, &mut |s| {
            if let Some(naming) = s.saying.naming() {
                let run = Months::run(s.from, s.until);
                self.named(read, naming, s.value, run, &mut |name, item, there, _| {
                    see(s, name, item, there);
                });
            }
        });
    }

    /// What `naming` makes of `v` in the months `run`: the first of its names whose item the world
    /// has, with the months it is that one; and for those the world has none, the first of all.
    pub(crate) fn named<R: Read>(
        &self,
        read: &R,
        naming: &Naming,
        v: Val<'_>,
        run: Months,
        see: &mut impl FnMut(&str, Option<ItemId>, bool, &Months),
    ) {
        let mut name = String::new();
        let mut left = run;
        for (n, form) in naming.forms.iter().enumerate() {
            if !naming.name(n, v, &mut name) {
                return;
            }
            let Some(item) = form.kind.and_then(|k| read.find_item(k, &name)) else {
                continue;
            };
            let there = self.there(item);
            let here = left.and(&there);
            if !here.is_empty() {
                see(&name, Some(item), true, &here);
                left = left.less(&there);
            }
            if left.is_empty() {
                return;
            }
        }
        if naming.name(0, v, &mut name) {
            let item = naming.forms[0].kind.and_then(|k| read.find_item(k, &name));
            see(&name, item, false, &left);
        }
    }

    /// Whether the item of `post` names the one called `name` in the month at `at`, when its value
    /// may name another.
    fn says<R: Read>(&self, read: &R, post: &Post, name: &str, at: usize) -> bool {
        let mut is = false;
        let field = Some(NameId(post.field));
        self.month(read, ItemId(post.by), at, field, &mut |_, called, _, _| {
            is |= called == name;
        });
        is
    }

    /// The items that name `item` in any month.
    pub(crate) fn holders<R: Read>(&self, read: &R, item: ItemId) -> Vec<ItemId> {
        self.posts_of(read, item).map(|p| ItemId(p.by)).collect()
    }

    /// The items that give `item` in any month, or another in its stead: whichever the world has.
    pub(crate) fn givers_of_either<R: Read>(&self, read: &R, item: ItemId) -> Vec<ItemId> {
        let either = |p: &&Post| p.how == GIVES | EITHER;
        let posts = self.posts_of(read, item).filter(either);
        posts.map(|p| ItemId(p.by)).collect()
    }

    fn posts_of<R: Read>(&self, read: &R, item: ItemId) -> impl Iterator<Item = &Post> {
        let (kind, name) = (read.kind_of(item), read.item_name(item));
        self.posts(self.place(read.annals(), Some(kind), name))
    }

    /// The items of the kind at `kind` whose field `field` says `name`, a name things share, in
    /// any month, each once.
    pub(crate) fn sharers<R: Read>(
        &self,
        read: &R,
        name: &str,
        kind: u8,
        field: &str,
    ) -> Vec<ItemId> {
        let field = read.find_name(field).map(|n| n.0);
        let posts = self.posts(self.place(read.annals(), None, name));
        let own = posts.filter(|p| Some(p.field) == field);
        let mut out: Vec<ItemId> = own.map(|p| ItemId(p.by)).collect();
        out.retain(|i| read.kind_of(*i) == kind);
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The months of `left` in which nothing but `item` itself gives it.
    pub(crate) fn ungiven<R: Read>(&self, read: &R, item: ItemId, mut left: Months) -> Months {
        let name = read.item_name(item);
        let gives = |p: &&Post| p.how & GIVES != 0 && p.by != item.0;
        for post in self.posts_of(read, item).filter(gives) {
            if left.is_empty() {
                break;
            }
            if post.how & EITHER == 0 {
                left = left.less(&Months::run(post.from, post.until));
                continue;
            }
            // Which it names hangs on which the world has.
            let asked = &self.base.asked;
            let by = ItemId(post.by);
            let kind = read.kind_of(by);
            let mut track = Track::default();
            track.of(read, by, |n| asked.wants(kind, n));
            let field = Some(NameId(post.field));
            asked.each(read, &self.rules, by, &track, field, &mut |s| {
                let Some(naming) = s.saying.naming().filter(|n| n.gives) else {
                    return;
                };
                let run = Months::run(s.from, s.until);
                self.named(
                    read,
                    naming,
                    s.value,
                    run,
                    &mut |called, _, there, months| {
                        if there && called == name {
                            left = left.less(months);
                        }
                    },
                );
            });
        }
        left
    }

    /// The posts of the name at `place`, but those of the things a change touches: those as the
    /// change has them.
    fn posts(&self, place: Option<u32>) -> impl Iterator<Item = &Post> {
        let (base, over) = place.map_or((&[][..], &[][..]), |p| {
            let i = p as usize;
            let base = match (self.base.starts.get(i), self.base.starts.get(i + 1)) {
                (Some(a), Some(b)) => &self.base.posts[*a as usize..*b as usize],
                _ => &[],
            };
            let all = &self.over.posts;
            let from = all.partition_point(|o| o.0 < p);
            let len = all[from..].partition_point(|o| o.0 == p);
            (base, &all[from..from + len])
        });
        let touched = &self.over.there;
        let left = move |p: &&Post| touched.is_empty() || !touched.contains_key(&ItemId(p.by));
        base.iter().filter(left).chain(over.iter().map(|o| &o.1))
    }

    /// The place of the name `name`, of an item of `kind` or of none, when anything says it.
    fn place(&self, annals: &Annals, kind: Option<u8>, name: &str) -> Option<u32> {
        self.base
            .place(annals, kind, name)
            .or_else(|| Some(self.base.names() + self.over.strange.find(name.as_bytes())?))
    }
}

impl Base {
    /// How many names there are places for.
    fn names(&self) -> u32 {
        small(self.starts.len() - 1)
    }

    /// The place of the name `name`, of an item of `kind` or of none, when a row of the files says
    /// it.
    fn place(&self, annals: &Annals, kind: Option<u8>, name: &str) -> Option<u32> {
        let item = kind.and_then(|k| annals.item_of(k, name));
        item.map(|i| i.0)
            .or_else(|| Some(self.items + self.strange.find(name.as_bytes())?))
    }
}
