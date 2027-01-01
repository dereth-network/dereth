//! Things that changed, those that changed alike told as one: what a month did, or what one of the
//! person's changes did.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use egui::Ui;
use lyceum_annals::made::Made;
use lyceum_annals::patterns::{alike, Alike, Changed, Shape};
use lyceum_annals::shapes::Sayer;
use lyceum_annals::tell::{count_of, number};
use lyceum_annals::{ItemId, NameId, Read, State, Type, ValueId, View};
use lyceum_widgets::list::{Entry, List, ListState};
use lyceum_widgets::{Icon, Mark};

use super::{Among, Page};
use crate::doer::Picture;
use crate::draw;
use crate::panel::{Now, Wish};
use crate::taste;

/// What things that changed are held against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Than {
    /// What the month before had of them.
    Before,
    /// What the world has of them without the person's changes.
    Without,
}

/// Things that changed, a line for those that changed alike.
pub(crate) struct Groups {
    picture: Arc<Picture>,
    /// The month they are told of; what changed in another says so.
    at: usize,
    than: Than,
    all: Vec<Changed>,
    /// The type of each of them, where its kind has types.
    types: Vec<Option<ValueId>>,
    lines: Vec<Line>,
    /// What the lines say, those that were looked at.
    said: RefCell<HashMap<usize, (String, String)>>,
    /// How many are new, changed and taken out.
    pub counts: [usize; 3],
}

impl std::fmt::Debug for Groups {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Groups")
            .field("at", &self.at)
            .field("lines", &self.lines.len())
            .finish_non_exhaustive()
    }
}

/// Things that changed alike, or a heading over some of them.
enum Line {
    Head(&'static str, usize),
    /// A thing that was made, by itself.
    Made(Box<Made>, Alike),
    /// Things that are new or taken out, of this type of their kind.
    Whole(Mark, Option<String>, Alike),
    /// Things that changed alike, with the type of all of them when they are of one.
    Alike(Option<String>, Alike),
}

impl Line {
    fn len(&self) -> usize {
        match self {
            Self::Head(..) => 0,
            Self::Made(_, a) | Self::Whole(_, _, a) | Self::Alike(_, a) => a.which.len(),
        }
    }

    /// The things it is about; none for a heading.
    fn alike(&self) -> Option<&Alike> {
        match self {
            Self::Head(..) => None,
            Self::Made(_, a) | Self::Whole(_, _, a) | Self::Alike(_, a) => Some(a),
        }
    }

    fn mark(&self) -> Mark {
        match self {
            Self::Whole(mark, ..) => *mark,
            Self::Made(..) => Mark::New,
            Self::Alike(..) | Self::Head(..) => Mark::Changed,
        }
    }
}

/// Things that changed alike, in words.
pub(crate) struct Told<'g> {
    pub mark: Mark,
    pub words: String,
    pub more: String,
    pub alike: &'g Alike,
}

impl Groups {
    /// `all`, each with what the field `type` of it reads, told of the month at `at`; those that
    /// were `made` one by one, each held against what it was made like.
    pub fn new(
        picture: &Arc<Picture>,
        at: usize,
        than: Than,
        all: Vec<(Changed, Option<ValueId>)>,
        made: Vec<Made>,
    ) -> Self {
        let (all, types) = all.into_iter().unzip();
        let mut out = Self {
            picture: Arc::clone(picture),
            at,
            than,
            all,
            types,
            lines: Vec::new(),
            said: RefCell::default(),
            counts: [0; 3],
        };
        out.lay(made);
        out
    }

    /// Puts what changed alike under its heading, the most first.
    fn lay(&mut self, made: Vec<Made>) {
        let view = self.picture.view();
        let (mut new, mut gone, mut other) = (Vec::new(), Vec::new(), Vec::new());
        let mut made: HashMap<ItemId, Made> = made.into_iter().map(|m| (m.item(), m)).collect();
        for mut a in alike(&view, &self.all) {
            match a.shape[..] {
                [Shape::New] => {
                    a.which.retain(|n| {
                        let Some(m) = made.remove(&self.all[*n].item) else {
                            return true;
                        };
                        let one = Alike {
                            which: vec![*n],
                            shape: vec![Shape::New],
                            ..a
                        };
                        new.push(Line::Made(Box::new(m), one));
                        false
                    });
                    if !a.which.is_empty() {
                        new.extend(self.by_type(&view, a, Mark::New));
                    }
                }
                [Shape::Gone] => gone.extend(self.by_type(&view, a, Mark::Gone)),
                _ => other.push(Line::Alike(self.one_type(&view, &a), a)),
            }
        }
        let count = |lines: &[Line]| lines.iter().map(Line::len).sum::<usize>();
        self.counts = [count(&new), count(&other), count(&gone)];
        for (words, mut lines) in [("Added", new), ("Changed", other), ("Removed", gone)] {
            if lines.is_empty() {
                continue;
            }
            lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
            self.lines.push(Line::Head(words, count(&lines)));
            self.lines.append(&mut lines);
        }
        // One heading over all there is says nothing.
        if self.than == Than::Without {
            let heads = self.lines.iter().filter(|l| l.len() == 0).count();
            if heads == 1 {
                self.lines.remove(0);
            }
        }
    }

    /// All of them in words, without the headings.
    pub fn told(&self) -> impl Iterator<Item = Told<'_>> {
        let lines = self.lines.iter().enumerate();
        lines.filter_map(|(i, l)| {
            let (words, more) = self.words(i);
            let (mark, alike) = (l.mark(), l.alike()?);
            Some(Told {
                mark,
                words,
                more,
                alike,
            })
        })
    }

    /// Shows them as a list; a press on a line goes to the thing it is about, or lists them.
    pub fn show(&self, ui: &mut Ui, id: &str, state: &mut ListState, now: &Now<'_>, empty: &str) {
        let answer = List::new(id, self.len())
            .two_lines()
            .icons()
            .empty(empty)
            .show(ui, state, |i| self.entry(i));
        now.hands.first(answer.response.id);
        if answer.response.clicked() || answer.opened.is_some() {
            self.press(ui, now, state.cursor());
        }
    }

    /// How many lines there are.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Line `i` was pressed.
    pub fn press(&self, ui: &Ui, now: &Now<'_>, i: usize) {
        let Some(l) = self.lines.get(i) else {
            return;
        };
        let Some(a) = l.alike() else { return };
        let items: Vec<ItemId> = a.which.iter().map(|n| self.all[*n].item).collect();
        if let [one] = items[..] {
            now.wish(Wish::Choose(one));
            return;
        }
        let page = Page::of(Among {
            title: self.words(i).0,
            items,
            fields: self.fields(a),
            ..Among::default()
        });
        let beside = ui.input(|i| i.modifiers.command);
        now.wish(if beside {
            Wish::Beside(page)
        } else {
            Wish::Open(page)
        });
    }

    /// The type of the thing `n` of those that changed, by its word.
    fn type_of(&self, view: &View<'_>, n: usize) -> Option<String> {
        let schema = &view.annals.schema;
        let Some(Type::Name(of)) = schema.type_of(view.kind_of(self.all[n].item), "type", &[])
        else {
            return None;
        };
        let words = schema.meaning.named(of)?;
        let v = view.value(self.types[n]?);
        let value = v.int().or_else(|| words.value(v.str()?))?;
        Some(words.word(value))
    }

    /// The type of all the things of `a`, when they are of one.
    fn one_type(&self, view: &View<'_>, a: &Alike) -> Option<String> {
        let first = self.types[a.which[0]]?;
        let same = |n: &usize| self.types[*n].is_some_and(|t| view.same(t, first));
        a.which
            .iter()
            .all(same)
            .then(|| self.type_of(view, a.which[0]))?
    }

    /// The things of `a`, all new or all taken out, by their types.
    fn by_type(&self, view: &View<'_>, a: Alike, mark: Mark) -> Vec<Line> {
        let mut by: BTreeMap<Option<String>, Vec<usize>> = BTreeMap::new();
        for n in &a.which {
            by.entry(self.type_of(view, *n)).or_default().push(*n);
        }
        by.into_iter()
            .map(|(word, which)| Line::Whole(mark, word, Alike { which, ..a.clone() }))
            .collect()
    }

    /// The fields `a` is about, by their whole names.
    pub fn fields(&self, a: &Alike) -> Vec<String> {
        let view = self.picture.view();
        let mut out: Vec<String> = Vec::new();
        for s in &a.shape {
            let of = match s {
                Shape::New | Shape::Gone => &[][..],
                Shape::Given(f) | Shape::Other(f) | Shape::Taken(f) => &[*f][..],
                Shape::Becomes(f, g) => &[*f, *g][..],
                Shape::Entries { field, .. } => &[*field][..],
            };
            out.extend(of.iter().map(|f| view.name(*f).to_owned()));
        }
        out
    }

    /// The first of the things of `a` before and after.
    fn states(&self, view: &View<'_>, a: &Alike) -> [State; 2] {
        let one = &self.all[a.which[0]];
        let was = match self.than {
            Than::Before => (one.at.checked_sub(1))
                .map_or_else(State::default, |before| view.state(one.item, before)),
            Than::Without => view.annals.state(one.item, one.at),
        };
        [was, view.state(one.item, one.at)]
    }

    /// What line `i` says: how many of what did what, and who they are.
    fn words(&self, i: usize) -> (String, String) {
        if let Some(said) = self.said.borrow().get(&i) {
            return said.clone();
        }
        let view = self.picture.view();
        let schema = &view.annals.schema;
        let when = |a: &Alike| {
            let month = self.picture.world.months.get(a.at);
            let month = month.filter(|_| a.at != self.at);
            month.map_or_else(String::new, |m| format!(" in {}", m.name))
        };
        let out = match &self.lines[i] {
            Line::Head(words, n) => (format!("{words} ({})", number(*n)), String::new()),
            Line::Made(m, a) => self.made(&view, m, &when(a)),
            Line::Whole(mark, of, a) => {
                let who = count_of(schema, a.which.len(), a.kind, of.as_deref());
                let does = match mark {
                    Mark::New => "added",
                    _ => "removed",
                };
                let when = when(a);
                (format!("{who} {does}{when}"), self.who(a))
            }
            Line::Alike(of, a) => {
                let say = Sayer {
                    view: &view,
                    words: &self.picture.words,
                    marked: false,
                };
                let (did, values) = say.brief(a, &self.all, &self.states(&view, a));
                let n = a.which.len();
                let who = if n == 1 {
                    let one = &self.all[a.which[0]];
                    self.picture.words.title(&view, one.item, one.at)
                } else {
                    count_of(schema, n, a.kind, of.as_deref())
                };
                let more = match (values.is_empty(), n) {
                    (false, _) => values,
                    (true, 1) => String::new(),
                    (true, _) => self.who(a),
                };
                (format!("{who}{}: {did}", when(a)), more)
            }
        };
        self.said.borrow_mut().insert(i, out.clone());
        out
    }

    /// The first of the things of `a` by name, and how many more there are.
    fn who(&self, a: &Alike) -> String {
        const FEW: usize = 6;
        let view = self.picture.view();
        let gone = a.shape[..] == [Shape::Gone];
        let words = &self.picture.words;
        let mut out: Vec<String> = Vec::new();
        for n in &a.which {
            let c = &self.all[*n];
            let title = match (gone, self.than) {
                (true, Than::Without) => lyceum_annals::tell::called(&view, words, c.item, c.at),
                (true, Than::Before) => words.title(&view, c.item, c.at.saturating_sub(1)),
                (false, _) => words.title(&view, c.item, c.at),
            };
            if !out.contains(&title) {
                out.push(title);
            }
            if out.len() == FEW {
                break;
            }
        }
        let more = a.which.len().saturating_sub(out.len());
        let more = if more == 0 {
            String::new()
        } else {
            format!(" and {} more", number(more))
        };
        format!("{}{more}", out.join(", "))
    }

    pub fn entry(&self, i: usize) -> Entry<'static> {
        let (words, who) = self.words(i);
        let e = Entry::new(words);
        match &self.lines[i] {
            Line::Head(..) => e.head(),
            l => e.second(who).icon(Icon::of(l.mark())),
        }
    }

    /// What a thing that was made is: like which, where it is had from, and what is otherwise, what
    /// a list of its sort shows first before the rest.
    fn made(&self, view: &View<'_>, m: &Made, when: &str) -> (String, String) {
        let schema = &view.annals.schema;
        let words = &self.picture.words;
        let title = words.title(view, m.item(), m.differs.at);
        let like = m.like.map(|(l, at)| words.title(view, l, at));
        let like = match like {
            Some(l) if l == title => String::new(),
            Some(l) => format!(", copied from {l}"),
            None => ", created from scratch".to_owned(),
        };
        let say = Sayer {
            view,
            words,
            marked: false,
        };
        let kind = view.kind_of(m.item());
        let of = view.name_id("type").and_then(|n| {
            let value = view.state(m.item(), m.differs.at).get(n)?.value;
            let Some(Type::Name(of)) = schema.type_of(kind, "type", &[]) else {
                return None;
            };
            Some(schema.meaning.named(of)?.word(view.value(value).int()?))
        });
        let first = taste::first(&schema.kinds[usize::from(kind)].name, of.as_deref());
        let first: Vec<String> = (first.iter())
            .filter_map(|said| schema.field_of(kind, said))
            .collect();
        let mut said = m.said(&say);
        said.sort_by_key(|(f, _)| first.iter().position(|o| o == f).unwrap_or(first.len()));
        let from = match m.had_from(&say) {
            from if from.is_empty() && m.stands(view) => None,
            from if from.is_empty() => Some("unused so far".to_owned()),
            from => Some(format!("comes from {from}")),
        };
        let all = from.into_iter().chain(said.into_iter().map(|s| s.1));
        (
            format!("{title} added{when}{like}"),
            draw::capital(&all.collect::<Vec<_>>().join("; ")),
        )
    }
}

/// What the field `type` of the thing that changed as `c` says reads, or read before it was taken
/// out, in the world with the changes and in the one without.
pub(crate) fn type_of(view: &View<'_>, c: &Changed, name: Option<NameId>) -> Option<ValueId> {
    let name = name?;
    let now = view.state(c.item, c.at).get(name).map(|s| s.value);
    now.or_else(|| Some(view.annals.state(c.item, c.at).get(name)?.value))
}
