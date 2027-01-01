//! What someone sent, read once and told in the order of what whoever keeps the world must not
//! miss: what needs an answer, what is lost, what it does by reason and by pattern, what it leaves
//! alone, and how long it holds.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use lyceum_annals::change::{Did, Otherwise};
use lyceum_annals::characters::touches;
use lyceum_annals::lost::{lost, Loss, Lost};
use lyceum_annals::made::made;
use lyceum_annals::patterns::{Alike, Changed, Common, Odd, Shape};
use lyceum_annals::related::{related, Related};
use lyceum_annals::shapes::Sayer;
use lyceum_annals::tell::{
    and_files, artwork, count, count_of, ended, files_of, number, said, who,
};
use lyceum_annals::{
    wrongs, Act, Fault, ItemId, NameId, Open, Read, Reason, Say, State, Sum, Turn, ValueId,
    Verdict, View, What,
};
use lyceum_widgets::Mark;

use super::changes::few;
use super::groups::{type_of, Groups, Than, Told};
use crate::before::Before;
use crate::doer::Picture;
use crate::draw;
use crate::judged::{self, Among, Judged, Standing};
use crate::theirs::Theirs;

/// So many ways in which things of one change changed are told one by one.
const WAYS: usize = 14;
/// So many of the things that do otherwise than most are named.
const NAMED: usize = 5;

/// What someone sent, and the lines that tell it.
#[derive(Debug)]
pub(crate) struct Reading {
    /// The world with all of it in.
    pub base: Arc<Picture>,
    pub sum: Sum,
    pub lines: Vec<Line>,
    pub faults: Vec<Vec<Fault>>,
    /// What each value was for the sender that someone has changed in the world since.
    pub since: HashMap<(ItemId, NameId), Turn>,
    /// What the things are that were made, in words.
    pub made: HashMap<ItemId, String>,
    /// What was said of it the last time it came.
    pub before: Before,
    /// All it does something to.
    of: HashSet<ItemId>,
}

/// A line of it.
#[derive(Debug, Default)]
pub(crate) struct Line {
    pub words: String,
    pub more: String,
    pub mark: Option<Mark>,
    /// It is over the lines below it, and nothing by itself.
    pub head: bool,
    /// How far in it is: a part of the one above that is less so.
    pub deep: u8,
    /// What there is to know before something is said of it.
    pub about: String,
    /// What of the changes it is about, of which something can be said.
    pub parts: Vec<Part>,
    /// The things it is about, where the changes don't touch them.
    pub others: Vec<ItemId>,
    pub shows: Shows,
    /// It can't be done here: it can be left, and it can be asked about.
    pub refused: bool,
    /// The world has all of it already.
    pub there: bool,
    /// What was said of it the last time it came, when something was.
    pub before: Option<Said>,
}

/// What was said of a line the last time it came.
#[derive(Debug)]
pub(crate) struct Said {
    /// In a word or two; nothing, when it was taken: that is no news.
    pub short: Option<&'static str>,
    /// In full, with what is answered.
    pub words: String,
}

/// What is shown of the things of a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Shows {
    /// What was done to each, in words.
    #[default]
    Words,
    /// These fields of each, as they were and as they are; one that became another with both.
    Fields(Vec<(NameId, NameId)>),
    /// The value it was for the sender, what they made it, and what it is in the world now.
    Since(NameId),
    /// What is wrong, by the place of the faults.
    Fault(usize),
    /// What each is, and which of the things that were changed it names.
    Names,
    /// What each is.
    What,
}

/// Some of what one of the changes did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub act: usize,
    /// Places among what it did; `None`, all of it.
    pub which: Option<Vec<usize>>,
    pub field: Option<NameId>,
    /// It is a question of its own: that all of the change is taken doesn't answer it.
    pub own: bool,
}

/// One thing of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub item: ItemId,
    pub at: usize,
    /// The change that did it, and its place among what that did.
    pub share: Option<(usize, usize)>,
    /// The field it is about, when the line is about one.
    pub field: Option<NameId>,
    /// Its place among the faults of the line.
    pub n: usize,
}

impl Part {
    pub fn all(act: usize) -> Self {
        Self {
            act,
            which: None,
            field: None,
            own: false,
        }
    }
}

impl Reading {
    pub fn of(theirs: &Theirs) -> Self {
        let base = &theirs.base;
        let view = base.view();
        let work = &base.work;
        let (sum, refs) = (base.sum().clone(), base.refs());
        let faults = base.faults().to_vec();
        let related = related(&view, refs, work, &sum);
        let mut out = Self {
            base: Arc::clone(base),
            lines: Vec::new(),
            faults: Vec::new(),
            since: HashMap::new(),
            made: HashMap::new(),
            before: Before::of(&theirs.earlier, theirs.about(), work),
            of: sum.things().into_iter().collect(),
            sum,
        };
        // What nothing gives any more is lost, and what nothing gives yet is a question.
        let lost = |f: &Fault| wrongs::is_loss(&view, f);
        let (ungiven, faults): (Vec<_>, Vec<_>) = faults.into_iter().partition(lost);
        let mut writer = Writer {
            base,
            view,
            by_did: by_did(&out.sum),
            otherwise: &theirs.otherwise,
            out: &mut out,
        };
        writer.whole();
        writer.characters();
        writer.last_round();
        writer.asks(faults);
        writer.lost(ungiven);
        writer.does();
        writer.there();
        writer.related(&related);
        writer.holds();
        for l in &mut out.lines {
            l.words = one(&l.words);
            l.more = one(&l.more);
        }
        // Of all of it, one by one is enough.
        for n in 1..out.lines.len() {
            out.lines[n].before = out.last_round(&out.lines[n].parts);
        }
        out
    }

    /// What the change `act` did to one thing.
    pub fn changed(&self, (act, n): (usize, usize)) -> &Changed {
        &self.sum.acts[act][n].changed
    }

    /// The things of `parts`, a row for each of what each change did.
    pub fn rows(&self, line: &Line) -> Vec<Row> {
        if let Shows::Fault(i) = line.shows {
            let of = by_item(&self.sum);
            let all = self.faults[i].iter().enumerate();
            let row = |(n, f): (usize, &Fault)| Row {
                item: f.item,
                at: usize::from(f.months.first().unwrap_or(0)),
                share: share_of(&self.sum, &of, f),
                field: f.field,
                n,
            };
            return all.map(row).collect();
        }
        let mut out = Vec::new();
        for p in &line.parts {
            let all = &self.sum.acts[p.act];
            let row = |n: usize| Row {
                item: all[n].changed.item,
                at: all[n].changed.at,
                share: Some((p.act, n)),
                field: p.field,
                n: 0,
            };
            match &p.which {
                Some(which) => out.extend(which.iter().map(|n| row(*n))),
                None => out.extend((0..all.len()).map(row)),
            }
        }
        let first = self.sum.did.first().map_or(0, |d| d.changed.at);
        out.extend(line.others.iter().map(|i| Row {
            item: *i,
            at: first,
            share: None,
            field: None,
            n: 0,
        }));
        out
    }

    /// Whether the change does something to `item`.
    pub fn touches(&self, item: ItemId) -> bool {
        self.of.contains(&item)
    }

    /// Tells `each` of every one of `parts` with the things it is of by their names.
    fn each<T>(&self, parts: &[Part], mut each: impl FnMut(judged::Part<'_>) -> T) -> Vec<T> {
        let view = self.base.view();
        let tell = |p: &Part| {
            let all = &self.sum.acts[p.act];
            let name = |n: usize| view.item_name(all[n].changed.item);
            let mut things: Vec<&str> = match &p.which {
                Some(which) => which.iter().map(|n| name(*n)).collect(),
                None => (0..all.len()).map(name).collect(),
            };
            things.sort_unstable();
            things.dedup();
            each(judged::Part {
                act: p.act,
                things: &things,
                whole: p.which.is_none() && p.field.is_none(),
                field: p.field.map(|f| view.name(f)),
                own: p.own,
            })
        };
        parts.iter().map(tell).collect()
    }

    /// What is said of `parts`.
    pub fn standing(&self, judged: &Judged, parts: &[Part]) -> Standing {
        let mut out = Standing::default();
        for s in self.each(parts, |p| judged.standing(p)) {
            out.join(&s);
        }
        out
    }

    /// The word that was said with `say` of `parts`; `None`, several.
    pub fn why(&self, judged: &Judged, parts: &[Part], say: Say) -> Option<String> {
        let all = self.each(parts, |p| {
            let any = judged.standing(p).said[place(say)] > 0;
            any.then(|| judged.why(p, say))
        });
        let mut all = all.into_iter().flatten();
        let first = all.next().unwrap_or_else(|| Some(String::new()))?;
        all.all(|w| w.as_ref() == Some(&first)).then_some(first)
    }

    /// What is to be said for `say` to be what is said of those `among` `parts`.
    pub fn say(
        &self,
        judged: &Judged,
        parts: &[Part],
        among: Among,
        say: Say,
        why: &str,
    ) -> Vec<(usize, Verdict)> {
        let all = self.each(parts, |p| judged.say(p, among, say, why));
        all.into_iter().flatten().collect()
    }

    /// Of `parts`, each all of a change, what may be taken with the rest: not what was left or asked
    /// the last time it came, as long as nothing is said of it now. Whether there is some of that.
    pub fn rest(&self, judged: &Judged, parts: &[Part]) -> (Vec<Part>, bool) {
        let view = self.base.view();
        let (mut out, mut waits) = (Vec::new(), false);
        for p in parts {
            let all = &self.sum.acts[p.act];
            let name = |n: &usize| view.item_name(all[*n].changed.item);
            let of = judged.act(p.act);
            let said = |item: &str| of.is_some_and(|of| of.of(item, None).is_some());
            let is = |n: &usize| said(name(n)) || !self.before.waits(p.act, name(n));
            let which: Vec<usize> = (0..all.len()).filter(is).collect();
            let whole = of.is_some_and(|of| of.whole().is_some());
            if which.len() < all.len() || all.is_empty() && !whole && self.before.waits_whole(p.act)
            {
                waits = true;
                if !which.is_empty() {
                    let which = Some(which);
                    out.push(Part { which, ..p.clone() });
                }
            } else {
                out.push(p.clone());
            }
        }
        (out, waits)
    }

    /// What is to be said for what was left the last time it came to be left again for the same
    /// reason, where nothing is said of it now: of changes that do what they did then, and for the
    /// reason they gave then.
    pub fn left_again(&self, judged: &Judged) -> Vec<(usize, Verdict)> {
        let (view, before) = (self.base.view(), &self.before);
        let same =
            |n: &usize| !self.sum.is_over(*n) && !before.is_changed(*n) && !before.is_said_anew(*n);
        let mut out = Vec::new();
        for n in (0..self.sum.acts.len()).filter(same) {
            let all = before.said.act(n).into_iter().flat_map(|of| of.iter());
            for v in all.filter(|v| v.say == Say::Leave) {
                let has = |k: &usize| {
                    v.things
                        .contains(view.item_name(self.sum.acts[n][*k].changed.item))
                };
                let which = (0..self.sum.acts[n].len()).filter(has);
                let part = Part {
                    which: (!v.things.is_empty()).then(|| which.collect()),
                    field: v.field.as_deref().and_then(|f| view.name_id(f)),
                    ..Part::all(n)
                };
                if part.which.as_ref().is_some_and(Vec::is_empty) {
                    continue;
                }
                let parts = [part];
                if self.standing(judged, &parts).unsaid > 0 {
                    out.extend(self.say(judged, &parts, Among::Unsaid, Say::Leave, &v.why));
                }
            }
        }
        out
    }

    /// What was said of `parts` the last time they came, and what is answered to it; nothing, when
    /// nothing was.
    fn last_round(&self, parts: &[Part]) -> Option<Said> {
        let before = &self.before;
        if before.is_none() {
            return None;
        }
        let s = self.standing(&before.said, parts);
        if s.unsaid == s.all() {
            return None;
        }
        let because = |say: Say| match self.why(&before.said, parts, say) {
            Some(why) => quoted(&why),
            None => String::new(),
        };
        let mut said = match s.whole() {
            Some(Say::Take) => "You accepted this in your last review".to_owned(),
            Some(Say::Leave) => match because(Say::Leave) {
                why if why.is_empty() => "You rejected this in your last review".to_owned(),
                why => format!("You rejected this in your last review: {why}"),
            },
            Some(Say::Ask) => match because(Say::Ask) {
                why if why.is_empty() => "You asked about this in your last review".to_owned(),
                why => format!("You asked in your last review: {why}"),
            },
            None => format!("In your last review: {}", super::review::said(&s)),
        };
        let changed = parts.iter().any(|p| before.is_changed(p.act));
        let answers = self.answers(parts);
        if !answers.is_empty() {
            said.push_str(&format!(". The author answered: {}", answers.join(", ")));
        }
        if changed {
            said.push_str(". The author has changed it since");
        } else if parts.iter().any(|p| before.is_said_anew(p.act)) {
            said.push_str(". The author has changed the reason since");
        } else if answers.is_empty() && s.said[place(Say::Ask)] > 0 {
            said.push_str(". The author hasn't answered");
        }
        let short = match s.whole() {
            Some(Say::Leave) => Some("Rejected before"),
            Some(Say::Ask) if answers.is_empty() => Some("Asked before"),
            Some(Say::Ask) => Some("Answered"),
            Some(Say::Take) | None => None,
        };
        let words = one(&said);
        Some(Said { short, words })
    }

    /// What is answered to what was asked of `parts` the last time.
    fn answers(&self, parts: &[Part]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        self.each(parts, |p| {
            for (n, v, reply) in &self.before.asked {
                let field = p.field.is_none() || v.field.is_none() || p.field == v.field.as_deref();
                let about = v.things.is_empty() || p.things.iter().any(|t| v.things.contains(*t));
                let reply = quoted(reply);
                if *n == p.act && field && about && !reply.is_empty() && !out.contains(&reply) {
                    out.push(reply);
                }
            }
        });
        out
    }

    /// What is to be said no more for nothing to be said of just `parts`.
    pub fn unsay(&self, judged: &Judged, parts: &[Part]) -> Vec<(usize, Verdict)> {
        let all = self.each(parts, |p| judged.unsay(p));
        all.into_iter().flatten().collect()
    }

    /// The reason that is given for all of `line`: that of its changes, or of everything that was
    /// sent; `None` when there are several.
    pub fn reason(&self, line: &Line) -> Option<Reason> {
        let work = &self.base.work;
        let whole = work.reason();
        let mut all = line.parts.iter().filter_map(|p| {
            let why = &work.act(p.act)?.why;
            Some(if *why == Reason::default() {
                &whole
            } else {
                why
            })
        });
        let first = all.next().unwrap_or(&whole);
        all.all(|w| w == first).then(|| first.clone())
    }

    /// The fields a list of the things of `line` shows first, by their whole names.
    pub fn fields(&self, line: &Line) -> Vec<String> {
        const MOST: usize = 6;
        let view = self.base.view();
        let mut out: Vec<NameId> = match &line.shows {
            Shows::Fields(all) => all.iter().flat_map(|(a, b)| [*a, *b]).collect(),
            Shows::Since(f) => vec![*f],
            Shows::Fault(i) => self.faults[*i].iter().filter_map(|f| f.field).collect(),
            Shows::Words => line.parts.iter().filter_map(|p| p.field).collect(),
            Shows::Names | Shows::What => Vec::new(),
        };
        let mut seen = Vec::new();
        out.retain(|f| {
            let new = !seen.contains(f);
            seen.push(*f);
            new
        });
        out.iter()
            .take(MOST)
            .map(|f| view.name(*f).to_owned())
            .collect()
    }
}

/// Where the verdicts [`Standing::said`] counts of are.
pub(crate) fn place(say: Say) -> usize {
    Say::ALL.iter().position(|s| *s == say).unwrap_or(0)
}

/// `text` as somebody said it, to stand in a sentence; nothing, when they said nothing.
fn quoted(text: &str) -> String {
    match text.trim() {
        "" => String::new(),
        text => format!("“{}”", text.strip_suffix('.').unwrap_or(text)),
    }
}

/// `text` on one line, with nothing in it that isn't seen: it may be a stranger's.
fn one(text: &str) -> String {
    let text = lyceum_annals::parcel::prose(text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whose each of [`Sum::did`] is: the change, and the place among what that did.
fn by_did(sum: &Sum) -> Vec<Vec<(usize, usize)>> {
    let mut out = vec![Vec::new(); sum.did.len()];
    for (act, all) in sum.acts.iter().enumerate() {
        for (n, p) in all.iter().enumerate() {
            out[p.of].push((act, n));
        }
    }
    out
}

/// The same, by the thing.
fn by_item(sum: &Sum) -> HashMap<ItemId, Vec<(usize, usize)>> {
    let mut out: HashMap<ItemId, Vec<(usize, usize)>> = HashMap::new();
    for (act, all) in sum.acts.iter().enumerate() {
        for (n, p) in all.iter().enumerate() {
            out.entry(p.changed.item).or_default().push((act, n));
        }
    }
    out
}

/// What of the changes `f` is of: what changed its field, else what changed the thing.
fn share_of(
    sum: &Sum,
    of: &HashMap<ItemId, Vec<(usize, usize)>>,
    f: &Fault,
) -> Option<(usize, usize)> {
    let all = of.get(&f.item)?;
    let turns = |(act, n): &&(usize, usize)| {
        let mut fields = sum.acts[*act][*n].changed.fields.iter();
        fields.any(|c| Some(c.0) == f.field)
    };
    all.iter().rfind(turns).or(all.last()).copied()
}

/// Lays out the lines.
struct Writer<'a> {
    base: &'a Arc<Picture>,
    view: View<'a>,
    by_did: Vec<Vec<(usize, usize)>>,
    otherwise: &'a [Otherwise],
    out: &'a mut Reading,
}

impl Writer<'_> {
    /// `all` under `title`, which is what `about` says.
    fn put(&mut self, title: &str, about: &str, all: Vec<Line>) {
        if all.is_empty() {
            return;
        }
        self.out.lines.push(Line {
            words: title.to_owned(),
            about: about.to_owned(),
            head: true,
            ..Line::default()
        });
        self.out.lines.extend(all);
    }

    /// The month at `at`, as a person says it.
    fn month(&self, at: usize) -> &str {
        self.base.world.months.get(at).map_or("", |m| &m.name)
    }

    fn sayer(&self) -> Sayer<'_> {
        Sayer {
            view: &self.view,
            words: &self.base.words,
            marked: false,
        }
    }

    /// How many things of `kind` there are.
    fn many(&self, n: usize, kind: u8) -> String {
        count_of(&self.view.annals.schema, n, kind, None)
    }

    /// The first of `all` by name.
    fn who(&self, all: &[(ItemId, usize)]) -> String {
        who(&self.view, &self.base.words, all)
    }

    /// The parts that are the shares `all`, those of one change together.
    fn parts(all: impl IntoIterator<Item = (usize, usize)>, field: Option<NameId>) -> Vec<Part> {
        let mut by: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (act, n) in all {
            by.entry(act).or_default().push(n);
        }
        by.into_iter()
            .map(|(act, which)| Part {
                act,
                which: Some(which),
                field,
                own: false,
            })
            .collect()
    }

    /// All of it, as one line.
    fn whole(&mut self) {
        let work = &self.base.work;
        let about = &self.base.about;
        let title = about.title.trim();
        let acts = work.acts().len();
        let does: Vec<usize> = (0..acts).filter(|n| !self.out.sum.is_over(*n)).collect();
        // Where there is something to decide; or all of it, when there isn't.
        let own = |n: &usize| does.is_empty() || does.contains(n);
        let all = work.acts().enumerate().filter(|(n, _)| own(n));
        let months: BTreeSet<&str> = all.map(|(_, a)| a.month.as_str()).collect();
        let place = match months.first() {
            Some(m) if months.len() == 1 => {
                let at = self.view.annals.layer(m);
                at.map_or_else(|| (*m).to_owned(), |at| self.month(at).to_owned())
            }
            _ => count(months.len(), "month"),
        };
        let things = and_files(self.out.sum.things().len(), files_of(work));
        let there = count(acts - does.len(), "change");
        let more = match (does.len(), acts - does.len()) {
            (0, _) => format!("Already in the world: {there} in {place}"),
            (n, 0) => format!("{} to {things} in {place}", count(n, "change")),
            (n, _) => format!(
                "{} to {things} in {place}, plus {there} already in the world",
                count(n, "change")
            ),
        };
        let line = Line {
            words: if title.is_empty() {
                "Everything".to_owned()
            } else {
                format!("Everything: {title}")
            },
            more,
            parts: does.into_iter().map(Part::all).collect(),
            ..Line::default()
        };
        self.out.lines.push(line);
    }

    // ---- what every character will have ------------------------------------------------------------

    /// What is changed of the things the game makes characters from: it is about everybody who will
    /// play, and nobody is to come upon it among the rest.
    fn characters(&mut self) {
        let (view, words) = (&self.view, &self.base.words);
        let line = |(n, did): (usize, &Did)| {
            let c = &did.changed;
            let it = touches(view, c)?;
            let (title, powers) = it.said(view, words, c.item, c.at);
            let more = joined(&powers, &it.rest(view, words, c));
            Some(Line {
                words: title,
                more: joined(&more, &format!("In {}", self.month(c.at))),
                mark: Some(Mark::Ask),
                parts: Self::parts(self.by_did[n].iter().copied(), None),
                shows: match c.there {
                    (true, true) => {
                        let fields = it.fields(view, c).into_iter();
                        Shows::Fields(fields.map(|f| (f, f)).collect())
                    }
                    _ => Shows::What,
                },
                ..Line::default()
            })
        };
        let lines: Vec<Line> = (self.out.sum.did.iter().enumerate())
            .filter_map(line)
            .collect();
        self.put(
            "Player characters",
            "New characters are made from these weenies, so each of them gets these changes.",
            lines,
        );
    }

    // ---- what was said the last time ---------------------------------------------------------------

    /// What was left and what was asked the last time it came, and what is answered.
    fn last_round(&mut self) {
        let (view, words) = (&self.view, &self.base.words);
        let work = &self.base.work;
        let before = &self.out.before;
        let titled = |a: &Act| said(view, words, a).replace('`', "");
        let mut lines = Vec::new();
        for (n, act) in work.acts().enumerate() {
            let Some(of) = before.said.act(n).filter(|_| !self.out.sum.is_over(n)) else {
                continue;
            };
            for v in of.iter().filter(|v| v.say != Say::Take) {
                let all = self.out.sum.acts[n].iter().enumerate();
                let of = all.filter(|(_, p)| v.things.contains(view.item_name(p.changed.item)));
                let which: Vec<usize> = of.map(|(k, _)| k).collect();
                if which.is_empty() && !v.is_whole() {
                    continue;
                }
                let field = v.field.as_deref().and_then(|f| view.name_id(f));
                let part = Part {
                    act: n,
                    which: (!v.is_whole()).then_some(which),
                    field,
                    own: false,
                };
                let title = match &part.which {
                    None => titled(act),
                    Some(which) => {
                        let who = which.iter().map(|k| (n, *k)).collect::<Vec<_>>();
                        format!("{}: {}", titled(act), self.first(&who, &[]))
                    }
                };
                let parts = vec![part];
                lines.push(Line {
                    words: title,
                    more: self
                        .out
                        .last_round(&parts)
                        .map_or_else(String::new, |s| s.words),
                    mark: Some(super::review::word(v.say).1),
                    refused: work.refused(n).is_some(),
                    parts,
                    ..Line::default()
                });
            }
        }
        for (act, v, reply) in &before.gone {
            let (why, reply) = (quoted(&v.why), quoted(reply));
            let mut more = match (v.say, why.is_empty()) {
                (Say::Ask, true) => "You asked about this in your last review".to_owned(),
                (Say::Ask, false) => format!("You asked in your last review: {why}"),
                (_, true) => "You rejected this in your last review".to_owned(),
                (_, false) => format!("You rejected this in your last review: {why}"),
            };
            if !reply.is_empty() {
                more.push_str(&format!(". The author answered: {reply}"));
            }
            lines.push(Line {
                words: format!("{}: no longer included", titled(act)),
                more,
                mark: Some(super::review::word(v.say).1),
                ..Line::default()
            });
        }
        for r in &before.others {
            lines.push(Line {
                words: format!("The author answered: {}", quoted(&r.text)),
                more: format!("Your question, according to the file: {}", quoted(&r.asked)),
                mark: Some(Mark::Ask),
                about: "The file says you asked this, but Lyceum has no record of it.".to_owned(),
                ..Line::default()
            });
        }
        self.put(
            "From your last review",
            "What you rejected or asked about last time, with the author's answers. “Accept the \
             Rest” skips these: decide them yourself.",
            lines,
        );
    }

    // ---- what needs an answer ----------------------------------------------------------------------

    fn asks(&mut self, faults: Vec<Fault>) {
        let (view, words) = (&self.view, &self.base.words);
        let work = &self.base.work;
        let mut all = Vec::new();
        let mut since: BTreeMap<(usize, usize, NameId), Vec<(usize, usize)>> = BTreeMap::new();
        let of = by_item(&self.out.sum);
        for o in self.out.sum.open(view, work) {
            match &o {
                Open::Refused { act, why } => all.push(Line {
                    words: work
                        .act(*act)
                        .map(|a| said(view, words, a))
                        .unwrap_or_default()
                        .replace('`', ""),
                    more: format!("Can't be applied: {why}"),
                    mark: Some(Mark::Ask),
                    about: "The world no longer matches what this change expects, so it can't be \
                            applied. Reject it, or ask the author to redo it."
                        .to_owned(),
                    parts: vec![Part::all(*act)],
                    refused: true,
                    ..Line::default()
                }),
                Open::Since {
                    act,
                    at,
                    item,
                    turn,
                } => {
                    let Some((i, f)) = view.item(item).zip(view.name_id(&turn.field)) else {
                        continue;
                    };
                    let shares = of.get(&i).into_iter().flatten();
                    let own = shares.filter(|s| s.0 == *act).copied();
                    since.entry((*act, *at, f)).or_default().extend(own);
                    self.out.since.insert((i, f), turn.clone());
                }
                Open::Wrong { .. } => {
                    let (words, more) = o.said(view, words);
                    all.push(Line {
                        words,
                        more,
                        mark: Some(Mark::Ask),
                        ..Line::default()
                    });
                }
            }
        }
        for ((_, at, field), mut shares) in since {
            shares.sort_unstable();
            shares.dedup();
            let Some(first) = shares.first() else {
                continue;
            };
            let c = self.out.changed(*first).clone();
            let (kind, name) = (view.kind_of(c.item), view.name(field));
            let called = words.field(view, kind, name, at);
            let turn = &self.out.since[&(c.item, field)];
            let reads = |v: &Option<toml::Value>| words.reads(view, c.item, at, name, v.as_ref());
            let was = turn.since.as_ref().filter(|s| s.was.is_some());
            let was = was.map(|s| format!("it was {}, ", reads(&s.was)));
            let values = format!(
                "{}this change makes it {}, but the world now has {}",
                was.unwrap_or_default(),
                reads(&turn.now),
                reads(&turn.was)
            );
            let one = shares.len() == 1;
            let who = if one {
                lyceum_annals::tell::called(view, words, c.item, at)
            } else {
                self.many(shares.len(), kind)
            };
            all.push(Line {
                words: format!("{who}: {called} also changed in the world"),
                more: if one {
                    draw::capital(&values)
                } else {
                    let title = words.title(view, c.item, at);
                    format!("{title}: {values}")
                },
                mark: Some(Mark::Ask),
                about: "The world changed after this was made. Accept to use the author's value. \
                        Reject to keep the world's current value."
                    .to_owned(),
                parts: Self::parts(shares, Some(field))
                    .into_iter()
                    .map(|p| Part { own: true, ..p })
                    .collect(),
                shows: Shows::Since(field),
                ..Line::default()
            });
        }
        all.extend(self.otherwise(&of));
        all.extend(self.faults(faults, &of, true));
        self.put(
            "Needs attention",
            "Only conflicts and changes that can't be applied have to be resolved. The rest is \
             worth checking: different results here than the author saw, and problems these \
             changes cause.",
            all,
        );
    }

    /// What comes out otherwise in this world than it did in the sender's.
    fn otherwise(&self, of: &HashMap<ItemId, Vec<(usize, usize)>>) -> Vec<Line> {
        /// Of a sort and a change: which of what was sent it is, and things it has nothing of.
        type Sorted = BTreeMap<(u8, usize), (Vec<(usize, usize)>, Vec<ItemId>)>;
        let mut by = Sorted::new();
        for o in self.otherwise {
            let Otherwise { theirs, here, .. } = o;
            let sort = match (theirs, here) {
                (None, _) => 0,
                (Some(_), Some(_)) => 1,
                (Some(_), None) => 2,
            };
            let act = here.as_ref().or(theirs.as_ref()).and_then(|c| c.act);
            let Some(item) = self.view.item(&o.item) else {
                continue;
            };
            let (shares, items) = by.entry((sort, act.unwrap_or(0))).or_default();
            let shared = of.get(&item).into_iter().flatten();
            let at = self.view.annals.layer(&o.month);
            let own = |s: &&(usize, usize)| {
                act.is_none_or(|a| a == s.0) && Some(self.out.changed(**s).at) == at
            };
            let before = shares.len();
            shares.extend(shared.filter(own).copied());
            if shares.len() == before {
                items.push(item);
            }
        }
        let words = &self.base.words;
        let line = |((sort, act), (shares, others)): ((u8, usize), (Vec<_>, Vec<ItemId>))| {
            let n = shares.len() + others.len();
            let title = self.base.work.act(act).map(|a| said(&self.view, words, a));
            let title = title.unwrap_or_default().replace('`', "");
            let things = count(n, "entry");
            let (said, about) = match sort {
                0 => (
                    format!("Also affects {things} that the author didn't see: {title}"),
                    "In this world, the change also applies to these. In the author's copy, it \
                     didn't.",
                ),
                1 => (
                    format!(
                        "{things} {} out different here: {title}",
                        if n == 1 { "comes" } else { "come" }
                    ),
                    "The result depends on values that differ between this world and the author's \
                     copy.",
                ),
                _ => (
                    format!(
                        "{things} {} changed here: {title}",
                        if n == 1 { "isn't" } else { "aren't" }
                    ),
                    "The change applied to these in the author's copy. In this world they're \
                     different, or no longer exist.",
                ),
            };
            Line {
                words: said,
                more: self.first(&shares, &others),
                mark: Some(Mark::Ask),
                about: about.to_owned(),
                parts: Self::parts(shares, None),
                others,
                ..Line::default()
            }
        };
        by.into_iter().map(line).collect()
    }

    /// The first of some things by name: those of the changes, and others.
    fn first(&self, shares: &[(usize, usize)], others: &[ItemId]) -> String {
        let changed = shares.iter().map(|s| {
            let c = self.out.changed(*s);
            (c.item, c.at)
        });
        let last = self.base.world.last();
        let all = changed.chain(others.iter().map(|i| (*i, last)));
        self.who(&all.collect::<Vec<_>>())
    }

    /// What is wrong, a line for things that are wrong alike: `asks`, or that are lost.
    fn faults(
        &mut self,
        all: Vec<Fault>,
        of: &HashMap<ItemId, Vec<(usize, usize)>>,
        asks: bool,
    ) -> Vec<Line> {
        let mut out = Vec::new();
        for alike in few(wrongs::gathered(&self.view, all)) {
            let (words, when) =
                wrongs::said(&self.view, self.base.refs(), &self.base.words, &alike);
            let mut by: BTreeMap<(usize, Option<NameId>), Vec<usize>> = BTreeMap::new();
            let mut others = Vec::new();
            for f in &alike {
                match share_of(&self.out.sum, of, f) {
                    Some((act, n)) => {
                        let mut own = self.out.sum.acts[act][n].changed.fields.iter();
                        let own = own.any(|c| Some(c.0) == f.field);
                        let field = f.field.filter(|_| own);
                        by.entry((act, field)).or_default().push(n);
                    }
                    None => others.push(f.item),
                }
            }
            let parts = by.into_iter().map(|((act, field), which)| Part {
                act,
                which: Some(which),
                field,
                own: false,
            });
            out.push(Line {
                words,
                more: match alike.len() {
                    1 => draw::capital(&when),
                    _ => {
                        let items: Vec<ItemId> = alike.iter().map(|f| f.item).collect();
                        format!("{}, {when}", self.first(&[], &items))
                    }
                },
                mark: Some(if asks { Mark::Ask } else { Mark::Gone }),
                about: if asks {
                    "The change causes this problem, or doesn't fix it. You can still accept it."
                } else {
                    "After this change, nothing gives, sells, drops, crafts or places these."
                }
                .to_owned(),
                parts: parts.collect(),
                others,
                shows: Shows::Fault(self.out.faults.len()),
                ..Line::default()
            });
            self.out.faults.push(alike);
        }
        out
    }

    // ---- what is lost ------------------------------------------------------------------------------

    fn lost(&mut self, ungiven: Vec<Fault>) {
        let name = self.view.name_id("type");
        let (view, words) = (&self.view, &self.base.words);
        let types = |item: ItemId, at: usize, with: bool| {
            let state = if with {
                view.state(item, at)
            } else {
                view.annals.state(item, at)
            };
            word_of(view, view.kind_of(item), &state, name)
        };
        let all = lost(view, self.base.refs(), words, &self.out.sum, &types);
        let mut lines: Vec<Line> = all.iter().map(|l| self.loss(l)).collect();
        let of = by_item(&self.out.sum);
        lines.extend(self.faults(ungiven, &of, false));
        self.put(
            "Removed or unused",
            "What the world loses: removed content, list entries, values and placements, and \
             content that becomes unused.",
            lines,
        );
    }

    fn loss(&self, l: &Loss) -> Line {
        let sum = &self.out.sum;
        let (field, shows) = match &l.what {
            Lost::Entries { field, .. } | Lost::Value { field, .. } => {
                (Some(*field), Shows::Fields(vec![(*field, *field)]))
            }
            Lost::Things { .. } | Lost::Place { .. } => (None, Shows::What),
        };
        let shares = l.which.iter().flat_map(|n| &self.by_did[*n]).copied();
        let own = shares.filter(|s| {
            let mut fields = self.out.changed(*s).fields.iter();
            field.is_none_or(|f| fields.any(|c| c.0 == f))
        });
        let parts = Self::parts(own, field);
        let (words, what) = l.said(&self.sayer(), sum);
        let who = l.which.iter().map(|n| (sum.did[*n].changed.item, l.at));
        let who: Vec<(ItemId, usize)> = who.collect();
        let named = who.len() == 1 && !matches!(l.what, Lost::Place { .. });
        let more = if named {
            format!("In {}", self.month(l.at))
        } else {
            self.who(&who)
        };
        Line {
            words,
            more: joined(&draw::capital(&what), &more),
            mark: Some(Mark::Gone),
            parts,
            shows,
            ..Line::default()
        }
    }

    // ---- what it does ------------------------------------------------------------------------------

    fn does(&mut self) {
        let work = &self.base.work;
        // Those with a name of their own are told by it, the rest by the reason they share.
        let mut by: Vec<(Option<&Reason>, Vec<usize>)> = Vec::new();
        for (n, act) in work.acts().enumerate() {
            if work.refused(n).is_some() || self.out.sum.is_over(n) {
                continue;
            }
            let why = act.title.trim().is_empty().then_some(&act.why);
            match by.iter_mut().find(|b| why.is_some() && b.0 == why) {
                Some((_, all)) => all.push(n),
                None => by.push((why, vec![n])),
            }
        }
        let mut lines = Vec::new();
        for (why, acts) in by {
            let mut told: Vec<(usize, Groups)> = Vec::new();
            for n in acts {
                let g = self.groups(n);
                told.push((n, g));
            }
            match (why, &told[..]) {
                (None, [(n, g)]) => self.titled(*n, g, &mut lines),
                _ => self.untitled(why, &told, &mut lines),
            }
        }
        self.put(
            "Changes",
            "Everything that was sent, grouped by reason. Entries that change the same way share \
             a line. Exceptions are listed by name.",
            lines,
        );
    }

    /// What the world has already as the changes make it: nothing of that is done again.
    fn there(&mut self) {
        let sum = &self.out.sum;
        let line = |n: usize| {
            let act = self.base.work.act(n)?;
            let others: Vec<ItemId> = sum.there[n].iter().copied().collect();
            let at = self.view.annals.layer(&act.month)?;
            let who: Vec<(ItemId, usize)> = others.iter().map(|i| (*i, at)).collect();
            let things = count(who.len(), "entry");
            Some(Line {
                words: said(&self.view, &self.base.words, act).replace('`', ""),
                more: joined(&format!("{things} in {}", self.month(at)), &self.who(&who)),
                mark: Some(Mark::Later),
                about: "The world already has these values. Nothing to decide.".to_owned(),
                others,
                shows: Shows::What,
                there: true,
                ..Line::default()
            })
        };
        let all = (0..sum.acts.len()).filter(|n| sum.is_there(*n));
        let lines: Vec<Line> = all.filter_map(line).collect();
        self.put(
            "Already in the world",
            "Merged before, or added in some other way. It won't be applied again, and you don't \
             have to decide anything.",
            lines,
        );
        let idle = (0..self.out.sum.acts.len()).filter(|n| self.out.sum.is_idle(*n));
        let line = |n: usize| Line {
            words: self.base.work.act(n).map_or_else(String::new, |act| {
                said(&self.view, &self.base.words, act).replace('`', "")
            }),
            more: "Completely overridden by another of these changes".to_owned(),
            mark: Some(Mark::Later),
            about: "Nothing to decide, unless you reject the change that overrides it. Then this \
                    one takes effect."
                .to_owned(),
            parts: vec![Part::all(n)],
            ..Line::default()
        };
        let lines: Vec<Line> = idle.map(line).collect();
        self.put(
            "No effect",
            "Changes that are overridden by others in the same change set.",
            lines,
        );
    }

    /// How much of the change `n` the world has already, when it is some of it.
    fn partly(&self, n: usize) -> String {
        match self.out.sum.there[n].len() {
            0 => String::new(),
            more => format!("{} more already in the world", number(more)),
        }
    }

    /// What the change `n` did, things that changed alike together.
    fn groups(&mut self, n: usize) -> Groups {
        let view = &self.view;
        let of = view.name_id("type");
        let parts = self.out.sum.acts[n].iter();
        let all = parts.map(|p| (p.changed.clone(), type_of(view, &p.changed, of)));
        let act = self.base.work.act(n);
        let at = act.and_then(|a| view.annals.layer(&a.month)).unwrap_or(0);
        let new = act.map(|a| made(view, self.base.refs(), &a.what, at));
        let new = new.unwrap_or_default();
        let items: Vec<ItemId> = new.iter().map(lyceum_annals::made::Made::item).collect();
        let groups = Groups::new(self.base, at, Than::Without, all.collect(), new);
        let acts = &self.out.sum.acts[n];
        for t in groups.told() {
            if let [one] = t.alike.which[..] {
                let item = acts[one].changed.item;
                if items.contains(&item) {
                    self.out.made.insert(item, joined(&t.words, &t.more));
                }
            }
        }
        groups
    }

    /// A change with a name of its own.
    fn titled(&self, n: usize, g: &Groups, lines: &mut Vec<Line>) {
        let act = self.base.work.act(n);
        let title = act.map(|a| said(&self.view, &self.base.words, a));
        let mark = act.and_then(|a| super::changes::mark(&a.what));
        let told: Vec<Told<'_>> = g.told().collect();
        let mut line = Line {
            words: title.unwrap_or_default().replace('`', ""),
            mark: mark.or(Some(Mark::Changed)),
            about: self.rule(n),
            parts: vec![Part::all(n)],
            ..Line::default()
        };
        match &told[..] {
            [] => {
                let art = act.map(|a| artwork(&a.what)).unwrap_or_default();
                line.more = match art.is_empty() {
                    true => "No effect on the world".to_owned(),
                    false => art.join(", "),
                };
                lines.push(line);
            }
            [one] => {
                line.more = joined(&joined(&one.words, &one.more), &self.partly(n));
                line.shows = shows(one.alike);
                lines.push(line);
                self.odd(n, one, 1, lines);
            }
            all => {
                let things = self.out.sum.acts[n].len();
                let ways = format!(
                    "{}, changed in {} different ways",
                    count(things, "entry"),
                    number(all.len())
                );
                line.more = joined(&ways, &self.partly(n));
                lines.push(line);
                self.ways(n, all, lines);
            }
        }
    }

    /// Changes without a name of their own, which give one reason, or none.
    fn untitled(&self, why: Option<&Reason>, told: &[(usize, Groups)], lines: &mut Vec<Line>) {
        let things: usize = told.iter().map(|t| self.out.sum.acts[t.0].len()).sum();
        let whole = self.base.work.reason();
        let text = why.map(|w| w.text.trim()).filter(|t| !t.is_empty());
        let words = match text {
            Some(text) => format!("“{text}”"),
            None if whole.text.trim().is_empty() => "No reason given".to_owned(),
            None => "Same reason as the change set".to_owned(),
        };
        let acts = told
            .iter()
            .filter_map(|t| Some((t.0, self.base.work.act(t.0)?)));
        let art: Vec<(usize, Vec<String>)> = acts.map(|(n, a)| (n, artwork(&a.what))).collect();
        let files: BTreeSet<&str> = (art.iter().flat_map(|a| &a.1))
            .map(String::as_str)
            .collect();
        lines.push(Line {
            words,
            more: format!(
                "{} to {}",
                count(told.len(), "change"),
                and_files(things, files.len())
            ),
            mark: Some(Mark::Changed),
            parts: told.iter().map(|t| Part::all(t.0)).collect(),
            ..Line::default()
        });
        for (n, g) in told {
            let all: Vec<Told<'_>> = g.told().collect();
            self.ways(*n, &all, lines);
            for words in art.iter().filter(|a| a.0 == *n).flat_map(|a| &a.1) {
                lines.push(Line {
                    words: words.clone(),
                    mark: Some(Mark::Changed),
                    deep: 1,
                    parts: vec![Part::all(*n)],
                    ..Line::default()
                });
            }
        }
    }

    /// The ways in which the things of the change `n` changed, the most things first.
    fn ways(&self, n: usize, all: &[Told<'_>], lines: &mut Vec<Line>) {
        let most = if all.len() > WAYS + 1 {
            WAYS
        } else {
            all.len()
        };
        for t in &all[..most] {
            lines.push(Line {
                words: t.words.clone(),
                more: t.more.clone(),
                mark: Some(t.mark),
                deep: 1,
                parts: vec![Part {
                    act: n,
                    which: Some(t.alike.which.clone()),
                    field: None,
                    own: false,
                }],
                shows: shows(t.alike),
                ..Line::default()
            });
            self.odd(n, t, 2, lines);
        }
        let rest = &all[most..];
        if rest.is_empty() {
            return;
        }
        let which: Vec<usize> = rest.iter().flat_map(|t| &t.alike.which).copied().collect();
        let ways = number(rest.len());
        lines.push(Line {
            words: format!(
                "And {} changed in {ways} other ways",
                count(which.len(), "entry")
            ),
            more: rest
                .iter()
                .take(NAMED)
                .map(|t| t.words.as_str())
                .collect::<Vec<_>>()
                .join("; "),
            mark: Some(Mark::Changed),
            deep: 1,
            parts: vec![Part {
                act: n,
                which: Some(which),
                field: None,
                own: false,
            }],
            ..Line::default()
        });
    }

    /// The few things of `t`, which the change `n` did, that do otherwise than the rest, by name.
    fn odd(&self, n: usize, t: &Told<'_>, deep: u8, lines: &mut Vec<Line>) {
        let all: Vec<Changed> = (self.out.sum.acts[n].iter())
            .map(|p| p.changed.clone())
            .collect();
        for odd in t.alike.odd(&self.view, &all) {
            let (words, more) = self.oddly(t.alike, &odd, &all);
            lines.push(Line {
                words,
                more,
                mark: Some(Mark::Ask),
                deep,
                about: "Exceptions: these change differently from the rest.".to_owned(),
                parts: vec![Part {
                    act: n,
                    which: Some(odd.which.clone()),
                    field: None,
                    own: false,
                }],
                shows: Shows::Fields(vec![odd.fields]),
                ..Line::default()
            });
        }
    }

    /// What most of `a` have in common, how many don't, and what those do.
    fn oddly(&self, a: &Alike, odd: &Odd, all: &[Changed]) -> (String, String) {
        let say = self.sayer();
        let (was, now) = odd.fields;
        let field = say.field(a.kind, now, a.at);
        let few = odd.which.len();
        let rest = number(a.which.len() - few);
        let reads = |item: ItemId, name: NameId, v: Option<ValueId>, old: bool| {
            let Some(v) = v else {
                return "none".to_owned();
            };
            let state = if old {
                self.view.annals.state(item, a.at)
            } else {
                self.view.state(item, a.at)
            };
            let place = (a.kind, &state, a.at);
            let value = self.view.value(v);
            let name = self.view.name(name);
            self.base.read(&self.view, place, name, value).text
        };
        let but = if few == 1 {
            "1 different".to_owned()
        } else {
            format!("{} different", number(few))
        };
        let words = match odd.common {
            Common::Kept => format!("{field} unchanged for {rest}, {but}"),
            Common::To(v) => {
                let first = all[a.which[0]].item;
                format!(
                    "{field} set to {} for {rest}, {but}",
                    reads(first, now, Some(v), false)
                )
            }
            Common::More(by) if by < 0.0 => {
                format!("{field} decreased by {} for {rest}, {but}", -by)
            }
            Common::More(by) => format!("{field} increased by {by} for {rest}, {but}"),
            Common::Times(by) => format!("{field} multiplied by {by} for {rest}, {but}"),
        };
        let one = |n: &usize| {
            let c = &all[*n];
            let of = |f: NameId| c.fields.iter().find(|x| x.0 == f);
            let before = reads(c.item, was, of(was).and_then(|f| f.1), true);
            let after = reads(c.item, now, of(now).and_then(|f| f.2), false);
            let title = self.base.words.title(&self.view, c.item, c.at);
            format!("{title}: {before} → {after}")
        };
        let mut more: Vec<String> = odd.which.iter().take(NAMED).map(one).collect();
        if few > NAMED {
            more.push(format!("and {} more", number(few - NAMED)));
        }
        (words, more.join(", "))
    }

    /// What a rule finds and does, as it was typed.
    fn rule(&self, n: usize) -> String {
        let act = self.base.work.act(n);
        let at = act.and_then(|a| self.view.annals.layer(&a.month));
        let Some((What::Rule(r), at)) = act.map(|a| &a.what).zip(at) else {
            return String::new();
        };
        let deeds = lyceum_annals::tell::deeds(&self.view, &self.base.words, r, at);
        let but = match r.but.len() {
            0 => String::new(),
            n => format!(", except {}", number(n)),
        };
        let of = match r.of.is_empty() {
            true => "the selected entries".to_owned(),
            false => format!("all results for {}", r.of),
        };
        format!("Bulk edit of {of}{but}\n{}", deeds.join("\n"))
    }

    // ---- what it leaves, and how long it holds -----------------------------------------------------

    fn related(&mut self, all: &[Related]) {
        let words = &self.base.words;
        let line = |r: &Related| match r {
            Related::Left {
                act,
                at,
                items,
                but,
            } => {
                let title = self.base.work.act(*act).map(|a| said(&self.view, words, a));
                let title = title.unwrap_or_default().replace('`', "");
                let n = items.len();
                let but = match but {
                    0 => String::new(),
                    n => format!(" Excluded on purpose: {}.", number(*n)),
                };
                Line {
                    words: format!("{} found but left unchanged: {title}", count(n, "entry")),
                    more: self.first(&[], items),
                    about: format!(
                        "The bulk edit's search also finds these in {}, but the edit doesn't \
                         change them.{but}",
                        self.month(*at)
                    ),
                    others: items.clone(),
                    shows: Shows::What,
                    ..Line::default()
                }
            }
            Related::Names { kind, field, items } => {
                let n = items.len();
                let called = words.field(&self.view, *kind, field, self.base.world.last());
                Line {
                    words: format!(
                        "{} using changed content (field: {called})",
                        self.many(n, *kind)
                    ),
                    more: self.first(&[], items),
                    about: "These aren't changed themselves, but they refer to something that is."
                        .to_owned(),
                    others: items.clone(),
                    shows: Shows::Names,
                    ..Line::default()
                }
            }
        };
        let lines: Vec<Line> = all.iter().map(line).collect();
        self.put(
            "Related but not changed",
            "What a bulk edit finds but doesn't change, and what refers to changed content. None \
             of this is part of the change set.",
            lines,
        );
    }

    fn holds(&mut self) {
        let holds = self.out.sum.holds(None);
        let said = holds.said(|l| self.month(l).to_owned());
        let line = |(words, items): &(String, BTreeSet<ItemId>)| {
            let others: Vec<ItemId> = items.iter().copied().collect();
            Line {
                words: words.clone(),
                more: self.first(&[], &others),
                mark: Some(Mark::Later),
                others,
                shows: Shows::What,
                ..Line::default()
            }
        };
        let lines: Vec<Line> = said.iter().map(line).collect();
        self.put(
            "How long changes last",
            "How long each change applies, and which later months are changed too because they \
             repeated the old value.",
            lines,
        );
    }
}

/// Two sentences as one line.
fn joined(a: &str, b: &str) -> String {
    match (a, b) {
        (one, "") | ("", one) => one.to_owned(),
        _ => format!("{} {b}", ended(a)),
    }
}

/// The columns for things that changed alike.
fn shows(a: &Alike) -> Shows {
    let of = |s: &Shape| match s {
        Shape::New | Shape::Gone => None,
        Shape::Given(f) | Shape::Other(f) | Shape::Taken(f) => Some((*f, *f)),
        Shape::Becomes(f, g) => Some((*f, *g)),
        Shape::Entries { field, .. } => Some((*field, *field)),
    };
    let all: Option<Vec<_>> = a.shape.iter().map(of).collect();
    all.map_or(Shows::Words, Shows::Fields)
}

/// The word for the type of a thing of `kind` that stands as `state` has it.
pub(crate) fn word_of(
    view: &View<'_>,
    kind: u8,
    state: &State,
    name: Option<NameId>,
) -> Option<String> {
    let schema = &view.annals.schema;
    let Some(lyceum_annals::Type::Name(of)) = schema.type_of(kind, "type", &[]) else {
        return None;
    };
    let words = schema.meaning.named(of)?;
    let v = view.value(state.get(name?)?.value);
    let value = v.int().or_else(|| words.value(v.str()?))?;
    Some(words.word(value))
}
