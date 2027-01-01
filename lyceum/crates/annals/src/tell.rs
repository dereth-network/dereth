//! A person's changes told in words, for whoever reads them before they go in: what needs an
//! answer first, then what they make wrong and what is lost, then what each act does, things that
//! changed alike as one line, and how long it all holds. As Markdown, for a terminal, an issue or a
//! commit.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::answer::Answer;
use crate::ask::Ask;
use crate::brought::{Says, RECORDS};
use crate::change::{About, Otherwise};
use crate::draft::{How, Reason, View};
use crate::faults::Fault;
use crate::lines::Lines;
use crate::lost::{lost, Loss};
use crate::made::{made, Made};
use crate::parcel::{is_hidden, line as line_of, prose};
use crate::patterns::{alike, shape, Alike, Changed, Shape};
use crate::refs::Refs;
use crate::rule::Rule;
use crate::run::Read;
use crate::schema::Schema;
use crate::shapes::Sayer;
use crate::store::{Annals, ItemId, ValueId};
use crate::sum::{Open, Sum};
use crate::systems::RULES;
use crate::value::Val;
use crate::words::{month, Words};
use crate::work::{Act, Moved, What, Work};
use crate::wrongs;

/// How many things, values or lines of one sort are told one by one.
pub(crate) const FEW: usize = 4;
/// How many things a line names.
const NAMED: usize = 5;
const LINES: usize = 40;

/// How many fields of a thing that was made are told.
const FIELDS: usize = 24;
/// How long what an act does is at most, where it is what the act is called.
const LETTERS: usize = 110;

/// What a change does to a world, ready to be told.
#[derive(Debug)]
pub struct Told<'a> {
    view: View<'a>,
    words: Cow<'a, Words>,
    refs: Cow<'a, Refs>,
    work: &'a Work,
    moved: &'a [Moved],
    otherwise: &'a [Otherwise],
    sum: Cow<'a, Sum>,
    /// What has to be settled before it goes in.
    open: Vec<Open>,
    /// What it makes wrong.
    faults: Cow<'a, [Fault]>,
}

/// `n` as people write it: `10,096`.
#[must_use]
pub fn number(n: usize) -> String {
    let t = n.to_string();
    let mut out = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `n` of `one`: `1 thing`, `2,260 things`.
#[must_use]
pub fn count(n: usize, one: &str) -> String {
    let what = if n == 1 { one.to_owned() } else { many(one) };
    format!("{} {what}", number(n))
}

/// What many of `one` are called.
#[must_use]
pub fn many(one: &str) -> String {
    let low = one.to_lowercase();
    let ends = |e: &str| low.ends_with(e);
    match one.strip_suffix('y') {
        Some(stem) if !ends("ay") && !ends("ey") && !ends("oy") => format!("{stem}ies"),
        _ if ends("s") || ends("treasure") || ends("clothing") || ends("ammunition") => {
            one.to_owned()
        }
        _ if ends("x") || ends("ch") || ends("sh") => format!("{one}es"),
        _ => format!("{one}s"),
    }
}

/// How many things of a kind there are, or of the type `of` when they are of one:
/// `12 creatures`.
#[must_use]
pub fn count_of(schema: &Schema, n: usize, kind: u8, of: Option<&str>) -> String {
    let own = schema.kinds.get(usize::from(kind));
    // A world has them all in one.
    if n == 1 && own.is_some_and(|k| k.name == RULES) {
        return "the rules".to_owned();
    }
    let own = || own.map_or_else(String::new, |k| k.word.clone());
    count(n, &of.map_or_else(own, str::to_lowercase))
}

/// Things by their names, the first of them, and how many more there are.
#[must_use]
pub fn who(view: &View<'_>, words: &Words, all: &[(ItemId, usize)]) -> String {
    let names = all.iter().take(if all.len() == NAMED + 1 {
        NAMED + 1
    } else {
        NAMED
    });
    let mut out: Vec<String> = names.map(|(i, at)| called(view, words, *i, *at)).collect();
    // One more is named, not counted.
    let more = match all.len().saturating_sub(NAMED) {
        1 => 0,
        n => n,
    };
    let last = out.pop().unwrap_or_default();
    let last = match more {
        0 => last,
        n => format!("{last} and {} more", number(n)),
    };
    out.push(last);
    commas(&out)
}

/// `v` on one line, cut after `most` characters.
#[must_use]
pub fn short(read: &impl Read, v: ValueId, most: usize) -> String {
    cut(&line(read.value(v)), most)
}

pub(crate) fn line(v: Val<'_>) -> String {
    let text = v.to_toml().to_string().replace(['\n', '\r'], " ");
    if !text.contains(is_hidden) {
        return text;
    }
    // What isn't seen is said, so that no value looks like another.
    let seen = |c: char| match c {
        c if is_hidden(c) => c.escape_unicode().to_string(),
        c => c.to_string(),
    };
    text.chars().map(seen).collect()
}

pub(crate) fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// `word` with a capital first letter.
pub(crate) fn capital(word: &str) -> String {
    let mut all = word.chars();
    let first = all.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + all.as_str()
}

/// What a person calls what rows call `name`, when they gave it no name of their own.
#[must_use]
pub fn untitled(name: &str) -> String {
    capital(name.replace(['_', '-'], " ").trim())
}

/// Some of `all`, and how many more there are.
pub(crate) fn some(all: &[String], most: usize) -> String {
    if all.len() <= most {
        return commas(all);
    }
    let rest = number(all.len() - most);
    format!("{} and {rest} more", commas(&all[..most]))
}

/// `all` with commas between them, and no comma after a period one of them ends in.
pub(crate) fn commas(all: &[String]) -> String {
    let last = all.len().saturating_sub(1);
    let one = |(i, text): (usize, &String)| match i == last {
        true => text.clone(),
        false => format!("{}, ", unended(text)),
    };
    all.iter().enumerate().map(one).collect()
}

/// `text` without the one period it may end in, where something of ours follows it.
fn unended(text: &str) -> &str {
    let cut = text.strip_suffix('.').filter(|t| !t.ends_with('.'));
    cut.unwrap_or(text)
}

/// `word` after *a*, or after *an* where that is said.
pub(crate) fn a_or_an(word: &str) -> String {
    let an = word.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']);
    format!("{} {word}", if an { "an" } else { "a" })
}

/// `text` with a period at its end, which isn't the second one there.
#[must_use]
pub fn ended(text: &str) -> String {
    match text.ends_with('.') {
        true => text.to_owned(),
        false => format!("{text}."),
    }
}

/// `item` as it is called at layer `at` with the changes in, or was before they took it out, with
/// its own name.
#[must_use]
pub fn called(view: &View<'_>, words: &Words, item: ItemId, at: usize) -> String {
    let own = view.item_name(item);
    let mut name = words.title(view, item, at);
    if name == own && view.annals.knows(item) {
        name = view.annals.words().title(view.annals, item, at);
    }
    // The one thing of its kind, such as the world's own rules, has no number to tell it by.
    let kind = &view.annals.schema.kinds[usize::from(view.kind_of(item))];
    if name == own || own == kind.item {
        name
    } else {
        format!("{name} ({own})")
    }
}

/// What a rule does to each thing it finds, as a person types it: a line for each deed.
#[must_use]
pub fn deeds(view: &View<'_>, words: &Words, rule: &Rule, at: usize) -> Vec<String> {
    let ask = Ask::read(&rule.of, &view.annals.schema).unwrap_or_default();
    let lines = Lines::new(view, words, &ask, at);
    rule.deeds.iter().map(|d| lines.said(d)).collect()
}

/// What becomes of a thing that a month says nothing more of: one it brought isn't there.
fn put_back(view: &View<'_>, item: &str, at: usize) -> &'static str {
    let before = at.checked_sub(1).zip(view.item(item));
    if before.is_some_and(|(at, item)| view.state(item, at).present) {
        "reverted to the previous month"
    } else {
        "removed"
    }
}

/// What `all`, done as one, come to in few words: those that do the same told together, the most
/// first, one of a sort as `alone` tells it.
fn several(
    view: &View<'_>,
    words: &Words,
    at: usize,
    all: &[What],
    alone: &dyn Fn(&What) -> String,
) -> String {
    let mut by: Vec<(String, Vec<&What>)> = Vec::new();
    for w in all {
        let sort = match w {
            What::Set { fields, .. } => {
                let fields: Vec<&str> = fields.iter().map(|f| f.field.as_str()).collect();
                format!("changed {}", fields.join(" "))
            }
            What::Make { .. } => "added".to_owned(),
            What::TakeOut { .. } => "removed".to_owned(),
            What::PutBack { item } => put_back(view, item, at).to_owned(),
            What::Bring { .. } => "moved from a later month".to_owned(),
            What::Hold { .. } => "kept despite the reference world".to_owned(),
            What::Yield { .. } => "set to the reference world's value".to_owned(),
            What::File { .. } | What::Rule(_) | What::Several(_) => String::new(),
        };
        match by.iter_mut().find(|(s, _)| *s == sort && !sort.is_empty()) {
            Some((_, of)) => of.push(w),
            None => by.push((sort, vec![w])),
        }
    }
    by.sort_by_key(|(_, of)| std::cmp::Reverse(of.len()));
    let (sort, of) = by.swap_remove(0);
    let rest = all.len() - of.len();
    let first = if let [one] = of[..] {
        alone(one)
    } else {
        let mut titles: Vec<(String, usize)> = Vec::new();
        for item in of.iter().filter_map(|w| w.item()) {
            let title = view.item(item).map_or_else(
                || item.to_owned(),
                |i| {
                    let now = words.title(view, i, at);
                    if now == item && view.annals.knows(i) {
                        view.annals.words().title(view.annals, i, at)
                    } else {
                        now
                    }
                },
            );
            match titles.iter_mut().find(|t| t.0 == title) {
                Some(t) => t.1 += 1,
                None => titles.push((title, 1)),
            }
        }
        // What stands somewhere is called with where: `8 Rats in A9B4`.
        let who = |(title, n): &(String, usize)| match (n, title.rsplit_once(" in ")) {
            (1, _) => title.clone(),
            (n, Some((what, place))) => format!("{} in {place}", count(*n, what)),
            (n, None) => count(*n, title),
        };
        let who = some(&titles.iter().map(who).collect::<Vec<_>>(), 2);
        match of[0] {
            What::Set { item, fields } => {
                let kind = view.item(item).map(|i| view.kind_of(i));
                let all = fields.iter().map(|f| {
                    let said = kind.map(|k| words.field(view, k, &f.field, at));
                    format!("`{}`", said.unwrap_or_else(|| f.field.clone()))
                });
                format!("{who}: {}", some(&all.collect::<Vec<_>>(), FEW))
            }
            _ => format!("{who} {sort}"),
        }
    };
    match rest {
        0 => first,
        n => format!("{first}, and {}", count(n, "more change")),
    }
}

/// What a file of a pack that says `says` brings, as a person calls it: *Leather Coat (look)*.
/// `None` for what isn't the rows of a record.
fn record(says: &Says) -> Option<String> {
    let Says::Text(text) = says else { return None };
    let all: toml::Table = text.parse().ok()?;
    // What is one thing for a person may take rows of several kinds, and one of them has its title.
    let called = |key: &str| {
        let mut rows = all.iter().filter_map(|(kind, v)| Some((kind, v.get(0)?)));
        rows.find_map(|(kind, row)| Some((kind, row.get(key)?.as_str()?)))
    };
    let title = called("title").map(|(kind, title)| (kind, title.to_owned()));
    let (kind, called) = title.or_else(|| called("name").map(|(k, n)| (k, untitled(n))))?;
    let kind = match kind.as_str() {
        "clothing" | "borrowed" => "look",
        "model" => "model",
        "surface-texture" | "render-surface" => "texture",
        _ => "record",
    };
    // The file may be a stranger's.
    let called = cut(&line_of(&called), LETTERS);
    (!called.is_empty()).then(|| format!("{called} ({kind})"))
}

/// The files of packs that `what` changes.
fn files(what: &What) -> Vec<&What> {
    match what {
        What::File { .. } => vec![what],
        What::Several(all) => all.iter().flat_map(files).collect(),
        _ => Vec::new(),
    }
}

/// What `what` does with the artwork of a world's own: *Leather Coat (look) changed*. The picture or
/// the model of a record is named only where that isn't.
#[must_use]
pub fn artwork(what: &What) -> Vec<String> {
    let all: Vec<(bool, String)> = (files(what).into_iter())
        .filter_map(|f| match f {
            What::File { path, was, now, .. } => {
                let record = path.starts_with(RECORDS);
                Some((record, turned(path, was.as_ref(), now.as_ref())))
            }
            _ => None,
        })
        .collect();
    let any = all.iter().any(|f| f.0);
    let all = all.into_iter().filter(|f| f.0 || !any);
    all.map(|f| f.1).collect()
}

/// What becomes of the file at `path`, which said `was` and says `now`.
fn turned(path: &str, was: Option<&Says>, now: Option<&Says>) -> String {
    let done = match (was, now) {
        (None, _) => "added",
        (_, None) => "removed",
        _ => "changed",
    };
    let called = now.or(was).and_then(record);
    format!("{} {done}", called.unwrap_or_else(|| path.to_owned()))
}

/// How many files of artwork `work` changes.
#[must_use]
pub fn files_of(work: &Work) -> usize {
    let of = |a: &Act| {
        let paths = a.what.paths().into_iter();
        let all = paths.map(|p| (a.month.clone(), p.to_owned()));
        all.collect::<Vec<_>>()
    };
    work.acts().flat_map(of).collect::<BTreeSet<_>>().len()
}

/// How many entries and files there are: *1 entry and 2 files*.
#[must_use]
pub fn and_files(entries: usize, files: usize) -> String {
    match (entries, files) {
        (_, 0) => count(entries, "entry"),
        (0, _) => count(files, "file"),
        _ => format!("{} and {}", count(entries, "entry"), count(files, "file")),
    }
}

/// What `act` is called: its title, or in one that has none what it does.
#[must_use]
pub fn said(view: &View<'_>, words: &Words, act: &Act) -> String {
    if act.title.is_empty() {
        let at = view.annals.layer(&act.month).unwrap_or(0);
        does(view, words, at, &act.what)
    } else {
        act.title.clone()
    }
}

/// What `what` does, done in month `at`.
fn does(view: &View<'_>, words: &Words, at: usize, what: &What) -> String {
    let name = |item: &str| {
        let known = view.item(item);
        known.map_or_else(|| item.to_owned(), |i| called(view, words, i, at))
    };
    let field = |item: &str, f: &str| {
        let kind = view.item(item).map(|i| view.kind_of(i));
        let said = kind.map_or_else(|| f.to_owned(), |k| words.field(view, k, f, at));
        format!("`{said}`")
    };
    let of = |item: &str, f: &Option<String>| {
        let field = f.as_ref().map(|f| format!(": {}", field(item, f)));
        field.unwrap_or_default()
    };
    match what {
        What::Set { item, fields } => {
            let all: Vec<String> = fields.iter().map(|f| field(item, &f.field)).collect();
            format!("{}: {}", name(item), some(&all, FEW))
        }
        What::Make { item, .. } => format!("{} added", name(item)),
        What::TakeOut { item } => format!("{} removed", name(item)),
        What::PutBack { item } => {
            format!("{} {}", name(item), put_back(view, item, at))
        }
        What::Bring { item } => format!("{} moved from a later month", name(item)),
        What::Hold { item, field } => {
            let of = of(item, field);
            format!("{} kept despite the reference world{of}", name(item))
        }
        What::Yield { item, field } => {
            let of = of(item, field);
            format!("{} set to the reference world's value{of}", name(item))
        }
        What::File { path, was, now, .. } => turned(path, was.as_ref(), now.as_ref()),
        What::Rule(r) => cut(&deeds(view, words, r, at).join(". "), LETTERS),
        What::Several(all) => match &all[..] {
            [] => "No changes".to_owned(),
            [one] => does(view, words, at, one),
            all => several(view, words, at, all, &|w| does(view, words, at, w)),
        },
    }
}

impl<'a> Told<'a> {
    /// What `work` does to the world of `annals`, with what of it is otherwise there than when it
    /// was done.
    #[must_use]
    pub fn of(
        annals: &'a Annals,
        work: &'a Work,
        moved: &'a [Moved],
        otherwise: &'a [Otherwise],
    ) -> Self {
        let view = work.over(annals);
        let sum = Sum::of(&view, work);
        let words = annals.words().with(&view);
        let refs = annals.refs().with(&view);
        let faults = refs.check(&view, &words, &view.draft.items()).new;
        Self {
            open: sum.open(&view, work),
            faults: Cow::Owned(faults),
            words: Cow::Owned(words),
            refs: Cow::Owned(refs),
            sum: Cow::Owned(sum),
            view,
            work,
            moved,
            otherwise,
        }
    }

    /// The change that `work` is over `annals`, by what was found out of it before: what things are
    /// called and who names them with it in, what it comes to and what it makes wrong. All that
    /// stays so while something else is said of the same change.
    #[must_use]
    pub fn with(
        (annals, work): (&'a Annals, &'a Work),
        (words, refs): (&'a Words, &'a Refs),
        (sum, faults): (&'a Sum, &'a [Fault]),
    ) -> Self {
        let view = work.over(annals);
        Self {
            open: sum.open(&view, work),
            faults: Cow::Borrowed(faults),
            words: Cow::Borrowed(words),
            refs: Cow::Borrowed(refs),
            sum: Cow::Borrowed(sum),
            view,
            work,
            moved: &[],
            otherwise: &[],
        }
    }

    /// What it comes to.
    #[must_use]
    pub fn sum(&self) -> &Sum {
        &self.sum
    }

    /// What has to be settled before it goes in.
    #[must_use]
    pub fn open(&self) -> &[Open] {
        &self.open
    }

    /// What it makes wrong, which keeps it from nothing.
    #[must_use]
    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    /// How many things it makes wrong.
    #[must_use]
    pub fn wronged(&self) -> usize {
        self.wronged_by(|_| true)
    }

    /// How many things it makes wrong in a way that no server can be made of the world any more.
    #[must_use]
    pub fn refused(&self) -> usize {
        self.wronged_by(|f| f.is_refused(self.view.annals))
    }

    fn wronged_by(&self, is: impl Fn(&&Fault) -> bool) -> usize {
        let of = self.faults.iter().filter(is);
        of.map(|f| f.item).collect::<BTreeSet<_>>().len()
    }

    /// The acts nobody gives a reason for, by their places.
    #[must_use]
    pub fn unsaid(&self) -> Vec<usize> {
        let silent = |r: &Reason| r.text.trim().is_empty() && r.links.is_empty();
        if !silent(&self.work.reason()) {
            return Vec::new();
        }
        let acts = self.work.acts().enumerate();
        acts.filter(|(_, a)| silent(&a.why))
            .map(|(n, _)| n)
            .collect()
    }

    /// Whether nothing of it needs an answer: every act could be done, on a world that read as it
    /// did when they were, and the world still folds.
    #[must_use]
    pub fn answered(&self) -> bool {
        self.open.is_empty() && self.otherwise.is_empty()
    }

    /// A layer as a person says it, with its id.
    fn month(&self, at: usize) -> String {
        let l = &self.view.annals.layers[at];
        if l.title.is_empty() || l.title == l.id {
            l.id.clone()
        } else {
            format!("{} ({})", l.title, l.id)
        }
    }

    fn called(&self, item: ItemId, at: usize) -> String {
        called(&self.view, &self.words, item, at)
    }

    fn sayer(&self) -> Sayer<'_> {
        Sayer {
            view: &self.view,
            words: &self.words,
            marked: true,
        }
    }

    /// All of it, as Markdown.
    #[must_use]
    pub fn markdown(&self, about: &About) -> String {
        let mut out = String::new();
        self.head(about, &mut out);
        self.asks(&mut out);
        self.wrong(&mut out);
        self.lost(&mut out);
        for n in 0..self.work.acts().len() {
            self.act(n, &mut out);
        }
        self.holds(&mut out);
        prose(&out)
    }

    fn head(&self, about: &About, out: &mut String) {
        let title = if about.title.is_empty() {
            "Untitled change set"
        } else {
            &about.title
        };
        let _ = writeln!(out, "# {title}\n");
        let mut by = Vec::new();
        for (what, v) in [
            ("by", &about.credit),
            ("account", &about.account),
            ("made with", &about.made_with),
            ("based on release", &about.release),
            ("based on commit", &about.commit),
        ] {
            if !v.is_empty() {
                by.push(format!("{what} {v}"));
            }
        }
        if about.revision > 1 {
            by.push(format!("version {} of these changes", about.revision));
        }
        if let Some(t) = &about.terms {
            by.push(format!(
                "licensed under {}, agreed on {}",
                t.license, t.agreed
            ));
        }
        if !by.is_empty() {
            let _ = writeln!(out, "{}\n", by.join("; "));
        }
        let _ = writeln!(
            out,
            "{} to {}.",
            count(self.work.acts().len(), "change"),
            and_files(self.sum.things().len(), files_of(self.work))
        );
        let why = because(&self.work.reason());
        if !why.is_empty() {
            let _ = writeln!(out, "{why}");
        }
        if !about.replies.is_empty() {
            let _ = writeln!(out, "\n## Answers from the author\n");
        }
        for r in &about.replies {
            let (asked, text) = (r.asked.trim(), r.text.trim());
            let _ = writeln!(out, "- “{asked}” (change {}): {text}", r.act + 1);
        }
    }

    /// What needs an answer.
    fn asks(&self, out: &mut String) {
        let open = self.open.iter().map(|o| {
            let (what, more) = o.said(&self.view, &self.words);
            format!("{what}: {more}")
        });
        let mut all: Vec<String> = open.collect();
        for o in self.otherwise {
            let what = match (&o.theirs, &o.here) {
                (Some(_), None) => {
                    "the change has no effect on it here, but did in the author's \
                                    copy"
                }
                (None, Some(_)) => "the change affects it here, but didn't in the author's copy",
                _ => "the change has a different result here than in the author's copy",
            };
            all.push(format!("{} in {}: {what}", o.item, o.month));
        }
        listed(out, "Needs attention", &all);
        let both: Vec<String> = self
            .moved
            .iter()
            .filter(|m| m.both)
            .map(|m| {
                format!(
                    "{} `{}`: also changed in the world since. Both changes are included.",
                    m.item, m.turn.field
                )
            })
            .collect();
        listed(out, "Worth checking", &both);
    }

    /// What it makes wrong; what nothing gives any more is told with what is lost.
    fn wrong(&self, out: &mut String) {
        let asks = self
            .faults
            .iter()
            .filter(|f| !wrongs::is_loss(&self.view, f));
        let (refused, asks): (Vec<Fault>, _) =
            asks.cloned().partition(|f| f.is_refused(self.view.annals));
        let heading = "Errors that stop the server from loading";
        listed(out, heading, &self.faulty(refused));
        listed(out, "Warnings", &self.faulty(asks));
    }

    /// What is wrong, things that are wrong alike as one line.
    fn faulty(&self, all: Vec<Fault>) -> Vec<String> {
        let line = |all: Vec<Fault>| {
            let (what, when) = wrongs::said(&self.view, &self.refs, &self.words, &all);
            let at = |f: &Fault| (f.item, usize::from(f.months.first().unwrap_or(0)));
            let who: Vec<_> = all.iter().map(at).collect();
            format!("{what} ({when}){}", self.who(&who))
        };
        let all = wrongs::gathered(&self.view, all);
        all.into_iter().map(line).collect()
    }

    /// The first of several things on a line of their own; one is named already.
    fn who(&self, all: &[(ItemId, usize)]) -> String {
        match all.len() {
            0 | 1 => String::new(),
            _ => format!("\n  {}", who(&self.view, &self.words, all)),
        }
    }

    /// What the world had and has no more.
    fn lost(&self, out: &mut String) {
        let (say, sum) = (self.sayer(), &self.sum);
        let untyped = |_: ItemId, _: usize, _: bool| None;
        let all = lost(&self.view, &self.refs, &self.words, sum, &untyped);
        let one = all.iter().all(|l| l.at == all[0].at);
        let line = |l: &Loss| {
            let (words, more) = l.said(&say, sum);
            let when = match one {
                true => String::new(),
                false => format!(", in {}", self.month(l.at)),
            };
            let more = match more.as_str() {
                "" => more,
                _ => format!(": {more}"),
            };
            let who = l.which.iter().map(|n| (sum.did[*n].changed.item, l.at));
            format!("{words}{when}{more}{}", self.who(&who.collect::<Vec<_>>()))
        };
        let mut all: Vec<String> = all.iter().map(line).collect();
        let ungiven = self
            .faults
            .iter()
            .filter(|f| wrongs::is_loss(&self.view, f));
        all.extend(self.faulty(ungiven.cloned().collect()));
        listed(out, "Removed or unused", &all);
    }

    /// What act `n` does.
    fn act(&self, n: usize, out: &mut String) {
        let Some(act) = self.work.act(n) else { return };
        let mine: Vec<Changed> = (self.sum.acts[n].iter())
            .map(|p| p.changed.clone())
            .collect();
        let title = said(&self.view, &self.words, act);
        let _ = writeln!(out, "\n## {}. {title}\n", n + 1);
        let at = self.view.annals.layer(&act.month);
        let month = at.map_or_else(|| act.month.clone(), |m| self.month(m));
        let things: BTreeSet<ItemId> = mine.iter().map(|c| c.item).collect();
        let files = files(&act.what);
        let _ = writeln!(out, "{month}: {}.", and_files(things.len(), files.len()));
        let why = because(&act.why);
        if !why.is_empty() {
            let _ = writeln!(out, "{why}");
        } else if because(&self.work.reason()).is_empty() {
            let _ = writeln!(out, "No reason given.");
        }
        if let (What::Rule(r), Some(at)) = (&act.what, at) {
            self.rule(r, at, out);
        }
        let all = alike(&self.view, &mine);
        if !all.is_empty() || !files.is_empty() {
            out.push('\n');
        }
        for f in files.iter().take(LINES) {
            let told = does(&self.view, &self.words, at.unwrap_or(0), f);
            let _ = writeln!(out, "- {told}");
        }
        if files.len() > LINES {
            let _ = writeln!(out, "- {} more", count(files.len() - LINES, "file"));
        }
        // What was made is told by what it is like; that it is new is in the heading.
        let made = at.map_or_else(Vec::new, |at| made(&self.view, &self.refs, &act.what, at));
        for m in made.iter().take(LINES) {
            self.made(m, out);
        }
        if made.len() > LINES {
            let _ = writeln!(out, "- and {} more like these", number(made.len() - LINES));
        }
        let makes: BTreeSet<ItemId> = made.iter().map(Made::item).collect();
        let told = |a: &&Alike| {
            let new = |n: &usize| makes.contains(&mine[*n].item);
            !(a.shape[..] == [Shape::New] && a.which.iter().all(new))
        };
        let all: Vec<&Alike> = all.iter().filter(told).collect();
        for a in all.iter().take(LINES) {
            // What an act does mostly starts at its own month; what doesn't says when.
            let when = if Some(a.at) == at {
                String::new()
            } else {
                format!(", from {}", self.view.annals.layers[a.at].id)
            };
            self.group(a, &mine, &when, out);
        }
        if all.len() > LINES {
            let rest: usize = all[LINES..].iter().map(|a| a.which.len()).sum();
            let _ = writeln!(
                out,
                "- {} more, changed in {} other ways",
                count(rest, "entry"),
                number(all.len() - LINES)
            );
        }
    }

    /// Which things a rule is about and what it does to them, as they are typed.
    fn rule(&self, r: &Rule, at: usize, out: &mut String) {
        let _ = match (r.of.is_empty(), r.only.len()) {
            (true, 0) => write!(out, "\nAll content"),
            (true, n) => write!(out, "\n{}", count(n, "selected entry")),
            (false, 0) => write!(out, "\nAll results of `{}`", r.of),
            (false, n) => {
                let n = number(n);
                write!(out, "\nResults of `{}` among {n} selected entries", r.of)
            }
        };
        if !r.but.is_empty() {
            let _ = write!(out, ", except {}", number(r.but.len()));
        }
        let _ = writeln!(out, ":\n");
        for line in deeds(&self.view, &self.words, r, at) {
            let _ = writeln!(out, "    {line}");
        }
    }

    /// A thing that was made: what it was made like, what is otherwise, and where it is had from.
    fn made(&self, m: &Made, out: &mut String) {
        let say = self.sayer();
        let like = match m.like {
            Some((l, at)) => format!("copied from {}", self.called(l, at)),
            None => "created from scratch".to_owned(),
        };
        let who = self.called(m.item(), m.differs.at);
        let _ = writeln!(out, "- {who}: added, {like}");
        let said = m.said(&say);
        for (_, words) in said.iter().take(FIELDS) {
            let _ = writeln!(out, "  - {words}");
        }
        if said.len() > FIELDS {
            let more = number(said.len() - FIELDS);
            let _ = writeln!(out, "  - and {more} more");
        }
        if said.is_empty() {
            let _ = writeln!(out, "  - no differences");
        }
        let _ = match m.had_from(&say).as_str() {
            // What stands somewhere is there by itself.
            "" if m.stands(&self.view) => Ok(()),
            "" => writeln!(
                out,
                "  - unused: nothing gives, sells, drops, crafts or places it"
            ),
            from => writeln!(out, "  - comes from {from}"),
        };
    }

    /// Things that changed alike, as one line and who they are.
    fn group(&self, a: &Alike, all: &[Changed], when: &str, out: &mut String) {
        let kind = &self.view.annals.schema.kinds[usize::from(a.kind)].word;
        let one = all[a.which[0]].item;
        let states = [
            self.view.annals.state(one, a.at),
            self.view.state(one, a.at),
        ];
        let shapes = self.sayer().say(a, all, &states);
        let shapes = shapes.join("; ");
        if let [n] = &a.which[..] {
            let who = self.called(all[*n].item, all[*n].at);
            let _ = writeln!(out, "- {who}{when}: {shapes}");
            return;
        }
        let few = a.which.iter().take(FEW);
        let who: Vec<String> = few.map(|n| self.called(all[*n].item, all[*n].at)).collect();
        let more = match a.which.len().saturating_sub(FEW) {
            0 => String::new(),
            more => format!(" and {} more", number(more)),
        };
        let (n, who) = (count(a.which.len(), kind), who.join(", "));
        let _ = writeln!(out, "- {n}{when}: {shapes}\n  {who}{more}");
    }

    /// How long what it does holds.
    fn holds(&self, out: &mut String) {
        let all = self.sum.holds(None);
        let said = all.said(|l| self.month(l)).into_iter().map(|l| l.0);
        listed(out, "How long changes last", &said.collect::<Vec<_>>());
    }

    /// What a commit of it says: the month it is done in, or that it is the world in several, and
    /// what it is; and of a change someone sent, what of it isn't over yet by the `answer` to it.
    #[must_use]
    pub fn message(&self, about: &About, answer: Option<&Answer>) -> String {
        let done = || self.work.acts().filter(|a| !a.verdicts.leaves_all());
        let first = match done().nth(1) {
            Some(_) => self.in_all(),
            None => done().next().map(|a| said(&self.view, &self.words, a)),
        };
        let title = [about.title.clone(), first.unwrap_or_default()];
        let title = title.into_iter().find(|t| !t.is_empty());
        let title = title.unwrap_or_else(|| "changes".to_owned());
        let annals = self.view.annals;
        let at: BTreeSet<usize> = done().filter_map(|a| annals.layer(&a.month)).collect();
        let place = match at.first().filter(|l| at.len() == 1 && **l > 0) {
            Some(l) => month(&annals.layers[*l]),
            None => "world".to_owned(),
        };
        // Whoever sent it names nobody by what they write.
        let mut out = format!("{place}: {}", line_of(&title));
        let why = because(&self.work.reason());
        if !why.is_empty() {
            let _ = write!(out, "\n\n{}", unsigned(&why));
        }
        // What was sent says of itself what isn't all done.
        let left = answer.map(Answer::left_out).unwrap_or_default();
        if !left.is_empty() {
            let more = match left.len().saturating_sub(FEW) {
                0 => String::new(),
                more => format!("; and {} more", number(more)),
            };
            let first = left[..left.len().min(FEW)].join("; ");
            let _ = write!(out, "\n\nNot included: {}{more}.", line_of(&first));
        }
        let more = answer.map(Answer::follow_ups).unwrap_or_default();
        let more = more.iter().map(|f| format!("Follow-up: {}", line_of(f)));
        let by = (!about.credit.is_empty()).then(|| format!("Co-authored-by: {}", about.credit));
        let ends: Vec<String> = more.chain(by).collect();
        if !ends.is_empty() {
            let _ = write!(out, "\n\n{}", ends.join("\n"));
        }
        prose(&out)
    }
}

impl Told<'_> {
    /// What becomes of what by all that is done, in a few words: *Bow, Smith and 3 more changed*.
    fn in_all(&self) -> Option<String> {
        let mut items = BTreeSet::new();
        let mut names: Vec<String> = Vec::new();
        let (mut new, mut gone) = (true, true);
        for (act, parts) in self.work.acts().zip(&self.sum.acts) {
            if act.verdicts.leaves_all() {
                continue;
            }
            for did in parts.iter().map(|p| &self.sum.did[p.of].changed) {
                let shape = shape(&self.view, did);
                new &= shape[..] == [Shape::New] || items.contains(&did.item);
                gone &= shape[..] == [Shape::Gone];
                if items.insert(did.item) {
                    let name = self.words.title(&self.view, did.item, did.at);
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
        // One of artwork alone is called by that.
        let done = self.work.acts().filter(|a| !a.verdicts.leaves_all());
        for f in done
            .filter(|_| items.is_empty())
            .flat_map(|a| files(&a.what))
        {
            let What::File { was, now, .. } = f else {
                continue;
            };
            let Some(name) = now.as_ref().or(was.as_ref()).and_then(record) else {
                continue;
            };
            new &= was.is_none() || names.contains(&name);
            gone &= now.is_none();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let becomes = match (new, gone) {
            (true, false) => "added",
            (false, true) => "removed",
            _ => "changed",
        };
        let names = match names.len() {
            0..4 => {
                let last = names.pop()?;
                match names.is_empty() {
                    true => last,
                    false => format!("{} and {last}", commas(&names)),
                }
            }
            all => format!("{} and {} more", commas(&names[..2]), number(all - 2)),
        };
        Some(format!("{names} {becomes}"))
    }
}

/// `text` with no line that a commit takes for who made or signed it.
fn unsigned(text: &str) -> String {
    let by = |l: &str| {
        let word = l.trim_start().split(':').next().unwrap_or_default();
        l.contains(':') && word.to_lowercase().ends_with("-by")
    };
    let line = |l: &str| match by(l) {
        true => format!("> {l}"),
        false => l.to_owned(),
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// A reason as a sentence with how it is known, and its links.
fn because(r: &Reason) -> String {
    let mut out = r.text.trim().to_owned();
    if r.how != How::Unsaid {
        let _ = write!(
            out,
            "{}({})",
            if out.is_empty() { "" } else { " " },
            r.how.word()
        );
    }
    for l in &r.links {
        let _ = write!(out, "{}<{l}>", if out.is_empty() { "" } else { " " });
    }
    out
}

/// `all` under a heading, when there are any.
fn listed(out: &mut String, heading: &str, all: &[String]) {
    if all.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n## {heading}\n");
    for a in all.iter().take(LINES) {
        let _ = writeln!(out, "- {a}");
    }
    if all.len() > LINES {
        let _ = writeln!(out, "- and {} more", number(all.len() - LINES));
    }
}
