//! A person's changes told in words, for whoever reads them before they go in: what needs an
//! answer first, then what they make wrong and what is lost, then what each act does, things that
//! changed alike as one line, and how long it all holds. As Markdown, for a terminal, an issue or a
//! commit.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::answer::Answer;
use crate::ask::Ask;
use crate::change::{About, Otherwise};
use crate::draft::{How, Reason, View};
use crate::faults::Fault;
use crate::lines::Lines;
use crate::lost::{lost, Loss};
use crate::made::{made, Made};
use crate::parcel::{is_hidden, line as line_of, prose};
use crate::patterns::{alike, Alike, Changed, Shape};
use crate::refs::Refs;
use crate::rule::Rule;
use crate::run::Read;
use crate::schema::Schema;
use crate::shapes::Sayer;
use crate::store::{Annals, ItemId, ValueId};
use crate::sum::{Open, Sum};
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
    words: Words,
    refs: Refs,
    work: &'a Work,
    moved: &'a [Moved],
    otherwise: &'a [Otherwise],
    sum: Sum,
    /// What has to be settled before it goes in.
    open: Vec<Open>,
    /// What it makes wrong.
    faults: Vec<Fault>,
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
    let ends = |e: &str| one.ends_with(e);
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
    let own = || own.map_or_else(String::new, |k| k.name.replace('_', " "));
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
    out.join(", ")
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

/// Some of `all`, and how many more there are.
pub(crate) fn some(all: &[String], most: usize) -> String {
    if all.len() <= most {
        return all.join(", ");
    }
    let rest = number(all.len() - most);
    format!("{} and {rest} more", all[..most].join(", "))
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

/// What `act` is called: its title, or in one that has none what it does.
#[must_use]
pub fn said(view: &View<'_>, words: &Words, act: &Act) -> String {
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
            What::Make { item, .. } => format!("{}, new", name(item)),
            What::TakeOut { item } => format!("{}, taken out", name(item)),
            What::PutBack { item } => format!("{}, as the months before have it", name(item)),
            What::Bring { item } => format!("{}, brought from a later month", name(item)),
            What::Hold { item, field } => {
                let of = of(item, field);
                format!("{}, kept past the world on file{of}", name(item))
            }
            What::Yield { item, field } => {
                let of = of(item, field);
                format!("{}, as the world on file has it{of}", name(item))
            }
            What::Rule(r) => cut(&deeds(view, words, r, at).join(". "), LETTERS),
            What::Several(all) => {
                let first = all.first().map(|w| does(view, words, at, w));
                match all.len() {
                    0 | 1 => first.unwrap_or_else(|| "Nothing".to_owned()),
                    n => format!(
                        "{} and {}",
                        first.unwrap_or_default(),
                        count(n - 1, "more change")
                    ),
                }
            }
        }
    }
    if act.title.is_empty() {
        let at = view.annals.layer(&act.month).unwrap_or(0);
        does(view, words, at, &act.what)
    } else {
        act.title.clone()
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
            faults,
            words,
            refs,
            sum,
            view,
            work,
            moved,
            otherwise,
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
            "A change of the world"
        } else {
            &about.title
        };
        let _ = writeln!(out, "# {title}\n");
        let mut by = Vec::new();
        for (what, v) in [
            ("by", &about.credit),
            ("account", &about.account),
            ("made with", &about.made_with),
            ("on release", &about.release),
            ("on commit", &about.commit),
        ] {
            if !v.is_empty() {
                by.push(format!("{what} {v}"));
            }
        }
        if about.revision > 1 {
            by.push(format!("sent {} times", about.revision));
        }
        if let Some(t) = &about.terms {
            by.push(format!("under {}, agreed {}", t.license, t.agreed));
        }
        if !by.is_empty() {
            let _ = writeln!(out, "{}\n", by.join("; "));
        }
        let _ = writeln!(
            out,
            "{} by {}.",
            count(self.sum.things().len(), "thing"),
            count(self.work.acts().len(), "change")
        );
        let why = because(&self.work.reason());
        if !why.is_empty() {
            let _ = writeln!(out, "{why}");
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
                (Some(_), None) => "the change does nothing to it here, and did where it was made",
                (None, Some(_)) => "the change reaches it here, and didn't where it was made",
                _ => "it comes out otherwise here than where the change was made",
            };
            all.push(format!("{} in {}: {what}", o.item, o.month));
        }
        listed(out, "Needs an answer", &all);
        let both: Vec<String> = self
            .moved
            .iter()
            .filter(|m| m.both)
            .map(|m| {
                format!(
                    "{} `{}`: changed here since too; both changes are in",
                    m.item, m.turn.field
                )
            })
            .collect();
        listed(out, "Look at", &both);
    }

    /// What it makes wrong; what nothing gives any more is told with what is lost.
    fn wrong(&self, out: &mut String) {
        let asks = self
            .faults
            .iter()
            .filter(|f| !wrongs::is_loss(&self.view, f));
        listed(out, "Makes wrong", &self.faulty(asks.cloned().collect()));
    }

    /// What is wrong, things that are wrong alike as one line.
    fn faulty(&self, all: Vec<Fault>) -> Vec<String> {
        let line = |all: Vec<Fault>| {
            let (what, when) = wrongs::said(&self.view, &self.refs, &self.words, &all);
            let at = |f: &Fault| (f.item, usize::from(f.months.first().unwrap_or(0)));
            let who: Vec<_> = all.iter().map(at).collect();
            format!("{what}, {when}{}", self.who(&who))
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
        listed(out, "What is lost", &all);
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
        let _ = writeln!(out, "{}: {}.", month, count(things.len(), "thing"));
        let why = because(&act.why);
        if !why.is_empty() {
            let _ = writeln!(out, "{why}");
        } else if because(&self.work.reason()).is_empty() {
            let _ = writeln!(out, "No reason is given.");
        }
        if let (What::Rule(r), Some(at)) = (&act.what, at) {
            self.rule(r, at, out);
        }
        let all = alike(&self.view, &mine);
        if !all.is_empty() {
            out.push('\n');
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
                count(rest, "thing"),
                number(all.len() - LINES)
            );
        }
    }

    /// Which things a rule is about and what it does to them, as they are typed.
    fn rule(&self, r: &Rule, at: usize, out: &mut String) {
        let _ = write!(out, "\nEvery thing found by `{}`", r.of);
        if !r.only.is_empty() {
            let _ = write!(out, ", among {} chosen", number(r.only.len()));
        }
        if !r.but.is_empty() {
            let _ = write!(out, ", but for {}", number(r.but.len()));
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
            Some((l, at)) => format!("like {}", self.called(l, at)),
            None => "like nothing there was".to_owned(),
        };
        let who = self.called(m.item(), m.differs.at);
        let _ = writeln!(out, "- {who}: new, {like}");
        let said = m.said(&say);
        for (_, words) in said.iter().take(FIELDS) {
            let _ = writeln!(out, "  - {words}");
        }
        if said.len() > FIELDS {
            let more = number(said.len() - FIELDS);
            let _ = writeln!(out, "  - and {more} other fields");
        }
        if said.is_empty() {
            let _ = writeln!(out, "  - nothing is otherwise");
        }
        let _ = match m.had_from(&say).as_str() {
            "" => writeln!(out, "  - nothing gives, sells, drops, makes or places it"),
            from => writeln!(out, "  - had from {from}"),
        };
    }

    /// Things that changed alike, as one line and who they are.
    fn group(&self, a: &Alike, all: &[Changed], when: &str, out: &mut String) {
        let kind = &self.view.annals.schema.kinds[usize::from(a.kind)].name;
        let kind = kind.replace('_', " ");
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
        let (n, who) = (count(a.which.len(), &kind), who.join(", "));
        let _ = writeln!(out, "- {n}{when}: {shapes}\n  {who}{more}");
    }

    /// How long what it does holds.
    fn holds(&self, out: &mut String) {
        let all = self.sum.holds(None);
        let said = all.said(|l| self.month(l)).into_iter().map(|l| l.0);
        listed(out, "How long it holds", &said.collect::<Vec<_>>());
    }

    /// What a commit of it says: the month it is done in, or that it is the world in several, and
    /// what it is; and of a change someone sent, what of it isn't over yet by the `answer` to it.
    #[must_use]
    pub fn message(&self, about: &About, answer: Option<&Answer>) -> String {
        let done = || self.work.acts().filter(|a| !a.verdicts.leaves_all());
        let first = done().next().map(|a| said(&self.view, &self.words, a));
        let title = [about.title.clone(), first.unwrap_or_default()];
        let title = title.into_iter().find(|t| !t.is_empty());
        let title = title.unwrap_or_else(|| "what people changed".to_owned());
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
