//! Changes written one after the other in a plain text: what each is called, the things it is
//! about, why, and what becomes of them, in the words the window takes and tells.
//!
//! ```text
//! in February 2012                                for every change, when it stands before them
//! see https://example.org/the-notes
//!
//! # Bows and crossbows need Missile Weapons       what the change is called
//! for kind:weenie Weapon Skill = Bow, Crossbow    the things it is about, as a question
//! except weenie 273, weenie 274                   the ones it leaves alone
//! because the notes say so                        why
//! Weapon Type based on Weapon Skill: Bow -> Bow;  what is done to each, a line for each thing
//!     Crossbow -> Crossbow                        (one that starts with spaces goes on)
//! Weapon Skill = Missile Weapons
//!
//! # A hammer
//! new weenie 45113 copied from weenie 40123       a thing that is made, like another or alone
//! Name = Hammer
//!
//! # The blade is sold two months earlier
//! for is:later weenie 6353
//! move to this month, with related content        and whatever gives it, where that stands, and
//! ```                                             what any of them needs
//!
//! Also `until May 2012`, the month at which a change ends, and `keep in reference worlds`, where a
//! world on file has it otherwise. What is done is read as [`crate::lines`] reads it, in the world
//! as the changes before it leave it. A change of the game's rules (`for kind:rules`) holds until
//! the world has news of each ([`crate::laws`]).
//!
//! The words used before are read too: `but` for `except`, `like` for `copied from`, `stays past
//! the world on file`, and `with what belongs to it`.

use std::collections::BTreeSet;

use crate::along::Along;
use crate::ask::Ask;
use crate::draft::{How, Reason, View};
use crate::laws;
use crate::lines::Lines;
use crate::rule::{Deed, Rule};
use crate::store::{Annals, ItemId};
use crate::work::{Act, Id, Turn, What, Work};

/// What can't be read or done, and the line of the text it is in, counted from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub line: usize,
    pub why: String,
}

/// A change of the text that was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Did {
    pub title: String,
    /// The place of its first act among the work's, and how many it is.
    pub acts: (usize, usize),
    /// How many things it changes; none when all of them read so already.
    pub things: usize,
}

/// A line of the text, those that go on with it in it, and its number.
type Line = (usize, String);

/// Where a change that stays says it is kept.
const KEEP: &str = "in reference worlds";
/// What it said before that it stays past.
const STAYS: &str = "past the world on file";

/// The words that lines about a change begin with, before those that say what it does.
const HEADS: [&str; 10] = [
    "for", "new", "in", "until", "keep", "stays", "because", "see", "except", "but",
];

/// How the line ends that brings things with all that belongs to them: now, and before.
const ALONG: [&str; 3] = [
    "with related content",
    "with what belongs to it",
    "with what belongs to them",
];

/// One change as it is written.
#[derive(Clone, Debug, Default)]
struct Part {
    title: Option<Line>,
    of: Option<Line>,
    new: Option<Line>,
    but: Vec<Line>,
    month: Option<Line>,
    until: Option<Line>,
    stays: bool,
    why: Vec<String>,
    links: Vec<String>,
    does: Vec<Line>,
    /// Whether what belongs to the things comes with them.
    along: bool,
}

impl Part {
    /// Takes a line that says something about the change; whether it is one.
    fn head(&mut self, line: &Line) -> Result<bool, Slip> {
        let (n, text) = line;
        let Some((word, rest)) = text.split_once(' ') else {
            return Ok(false);
        };
        let rest = (*n, rest.trim().to_owned());
        let once = |place: &mut Option<Line>| match place.replace(rest.clone()) {
            None => Ok(true),
            Some(first) => Err(slip(
                *n,
                format!(
                    "`{word}` is already on line {}. Start another change with a line `# Name of \
                     the change`",
                    first.0
                ),
            )),
        };
        match word {
            "for" => once(&mut self.of),
            "new" => once(&mut self.new),
            "in" => once(&mut self.month),
            "until" => once(&mut self.until),
            "keep" | "stays" if [KEEP, STAYS].contains(&&*rest.1) => {
                self.stays = true;
                Ok(true)
            }
            "keep" | "stays" => Err(slip(*n, format!("write it as `keep {KEEP}`"))),
            "because" => {
                self.why.push(rest.1);
                Ok(true)
            }
            "see" => {
                self.links.push(rest.1);
                Ok(true)
            }
            "except" | "but" => {
                let all = rest.1.split(',').map(|i| (*n, i.trim().to_owned()));
                self.but.extend(all);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Takes a line that says what is done.
    fn deed(&mut self, (n, mut text): Line) {
        let low = text.to_lowercase();
        let brings = ALONG.iter().find_map(|w| low.strip_suffix(w));
        if let Some(brings) = brings.map(|b| b.trim_end_matches([' ', ',']).to_owned()) {
            self.along = true;
            text = brings;
        }
        self.does.push((n, text));
    }

    /// The line it begins with.
    fn first(&self) -> usize {
        let all = [&self.title, &self.of, &self.new];
        let all = all.into_iter().flatten().chain(&self.does);
        all.map(|l| l.0).min().unwrap_or(1)
    }

    fn reason(&self, all: &Self) -> Reason {
        let why = if self.why.is_empty() {
            &all.why
        } else {
            &self.why
        };
        let links: Vec<String> = (all.links.iter().chain(&self.links)).cloned().collect();
        Reason {
            text: why.join(" "),
            how: if links.is_empty() {
                How::Unsaid
            } else {
                How::Documented
            },
            links,
        }
    }
}

fn slip(line: usize, why: impl Into<String>) -> Slip {
    let why = why.into();
    Slip { line, why }
}

/// The lines of `text` that say something, each with those that go on with it.
fn lines(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut open = false;
    for (n, line) in text.lines().enumerate() {
        let said = line.trim();
        if said.is_empty() {
            open = false;
            continue;
        }
        match out.last_mut() {
            Some(last) if open && line.starts_with([' ', '\t']) => {
                last.1.push(' ');
                last.1.push_str(said);
            }
            _ => out.push((n + 1, said.to_owned())),
        }
        open = true;
    }
    out
}

/// What `text` says of all its changes, and each of them.
fn parts(text: &str) -> Result<(Part, Vec<Part>), Slip> {
    let mut all = Part::default();
    let mut out: Vec<Part> = Vec::new();
    for line in lines(text) {
        if let Some(title) = line.1.strip_prefix('#') {
            out.push(Part {
                title: Some((line.0, title.trim().to_owned())),
                ..Part::default()
            });
            continue;
        }
        let Some(part) = out.last_mut() else {
            if !all.head(&line)? || all.of.is_some() || all.new.is_some() {
                let why = "a change must start with a line `# Name of the change`";
                return Err(slip(line.0, why));
            }
            continue;
        };
        // What is done is all that comes after the first line of it.
        if !part.does.is_empty() || !part.head(&line)? {
            part.deed(line);
        }
    }
    Ok((all, out))
}

/// Does every change `text` says, after those `work` has. One that finds everything as it makes it
/// isn't kept. `at` is the month of those that don't name theirs.
///
/// # Errors
/// The first thing in it that can't be read or done; `work` then has the changes before it.
pub fn add(
    annals: &Annals,
    work: &mut Work,
    at: Option<usize>,
    text: &str,
) -> Result<Vec<Did>, Slip> {
    let (all, parts) = parts(text)?;
    let month = |l: &Line| annals.layer_called(&l.1).map_err(|why| slip(l.0, why));
    let mut out = Vec::new();
    for p in &parts {
        let at = match p.month.as_ref().or(all.month.as_ref()) {
            Some(l) => month(l)?,
            None => at.ok_or_else(|| {
                let why = "no month given. Put `in February 2012` before the first change.";
                slip(p.first(), why)
            })?,
        };
        let until = p.until.as_ref().or(all.until.as_ref());
        let until = until.map(month).transpose()?;
        if until.is_some_and(|u| u <= at) {
            let line = p.until.as_ref().or(all.until.as_ref());
            let line = line.map_or(1, |l| l.0);
            return Err(slip(
                line,
                "the end month must be after the change's own month",
            ));
        }
        let until = until.map(|u| annals.layers[u].id.clone());
        let what = what(&work.over(annals), p, at)?;
        let (first, title) = (work.acts().len(), p.title.as_ref());
        let title = title.map(|t| t.1.clone()).unwrap_or_default();
        let act = |what| Act {
            id: Id::default(),
            month: annals.layers[at].id.clone(),
            until: until.clone(),
            stays: p.stays || all.stays,
            title: title.clone(),
            why: p.reason(&all),
            what,
            ..Act::default()
        };
        let acts = what.map(|w| laws::parts(annals, at, act(w)));
        for act in acts.into_iter().flatten() {
            let line = p.of.as_ref().or(p.new.as_ref());
            let line = line.map_or(1, |l| l.0);
            work.act_on(annals, act).map_err(|why| slip(line, why))?;
        }
        if p.along {
            bring_along(annals, work, (first, at)).map_err(|why| slip(p.first(), why))?;
        }
        let n = work.acts().len() - first;
        let things: BTreeSet<_> = (first..first + n).flat_map(|a| work.items_of(a)).collect();
        out.push(Did {
            title,
            acts: (first, n),
            things: things.len(),
        });
    }
    Ok(out)
}

/// Has all come to the month at `at` that belongs to what the acts of `work` from the one at `first`
/// on brought there, as one more act like that one.
fn bring_along(
    annals: &Annals,
    work: &mut Work,
    (first, at): (usize, usize),
) -> Result<(), String> {
    let view = work.over(annals);
    let all: BTreeSet<ItemId> = (first..work.acts().len())
        .flat_map(|n| work.items_of(n))
        .collect();
    let all: Vec<ItemId> = all.into_iter().collect();
    let along = Along::of(&view, &annals.refs().with(&view), &all, at);
    if along.more {
        return Err(
            "too much related content for one change. Move fewer entries at a time.".to_owned(),
        );
    }
    let what = along.acts(&view);
    let Some(like) = work.act(first).filter(|_| !what.is_empty()) else {
        return Ok(());
    };
    let act = Act {
        id: Id::default(),
        what: What::Several(what),
        ..like.clone()
    };
    work.act_on(annals, act).map(|_| ())
}

/// What `part` does in the month at `at`; nothing, when all of it is so already.
fn what(view: &View<'_>, part: &Part, at: usize) -> Result<Option<What>, Slip> {
    let schema = &view.annals.schema;
    let words = view.annals.words().with(view);
    let (of, ask) = match (&part.of, &part.new) {
        (Some(_), Some((n, _))) => {
            return Err(slip(*n, "a change can have `for` or `new`, not both"));
        }
        (Some(l), None) => {
            let ask = Ask::read(&l.1, schema).map_err(|why| slip(l.0, why))?;
            if ask.terms.is_empty() {
                return Err(slip(l.0, "`for` needs a search"));
            }
            if let Some(why) = ask.slips(view, at).into_iter().next() {
                return Err(slip(l.0, why));
            }
            (l, ask)
        }
        (None, Some(l)) => {
            // Its lines are about what is of its kind.
            let kind = l.1.split_whitespace().next().unwrap_or_default();
            let ask = Ask::read(&format!("kind:{kind}"), schema).map_err(|why| slip(l.0, why))?;
            (l, ask)
        }
        (None, None) => {
            let why = "nothing to change. Add `for` and a search, or `new` and what to create.";
            return Err(slip(part.first(), why));
        }
    };
    let read = Lines::new(view, &words, &ask, at);
    let mut deeds = Vec::new();
    for (n, line) in &part.does {
        let word = line.split(' ').next().unwrap_or_default();
        deeds.extend(read.line(line).map_err(|why| match HEADS.contains(&word) {
            true => slip(
                *n,
                format!("`{word}` must come before the lines that make changes"),
            ),
            false => slip(*n, why),
        })?);
    }
    if part.along && deeds.iter().any(|d| *d != Deed::Bring) {
        let n = part.does.first().map_or(of.0, |l| l.0);
        let why = "related content can only be moved with `move to this month`, and without \
                   other changes";
        return Err(slip(n, why));
    }
    if part.new.is_some() {
        return made(view, part, (of, at), deeds);
    }
    if deeds.is_empty() {
        return Err(slip(
            of.0,
            "no changes given. Add a line below it, such as `Damage = 5`",
        ));
    }
    let own = laws::kind(view.annals);
    if ask.kinds().is_some_and(|k| k.into_iter().eq(own)) {
        return ruled(view, part, deeds, at);
    }
    let mut but = BTreeSet::new();
    for (n, item) in &part.but {
        if view.item(item).is_none() {
            return Err(slip(*n, format!("{item} doesn't exist in any month")));
        }
        but.insert(item.clone());
    }
    Ok(Some(What::Rule(Rule {
        of: of.1.clone(),
        only: BTreeSet::new(),
        but,
        deeds,
    })))
}

/// The whole field of the kind at `kind` a deed names, and what it reads then.
fn set(view: &View<'_>, kind: u8, deed: Deed) -> Result<(String, Option<toml::Value>), String> {
    let Deed::Set { field, to } = deed else {
        return Err("only field values can be set here".to_owned());
    };
    let all = view.annals.schema.fields_called(&field);
    let mut mine = all.into_iter().filter(|(f, _)| f.kind == kind);
    match mine.next() {
        Some((f, path)) if path.is_empty() => Ok((f.name.clone(), to)),
        _ => Err(format!(
            "{field} can't be set here. Use the name of a whole field."
        )),
    }
}

/// The thing `line` names, made in the month at `at` with what `deeds` say of it.
fn made(
    view: &View<'_>,
    part: &Part,
    (line, at): (&Line, usize),
    deeds: Vec<Deed>,
) -> Result<Option<What>, Slip> {
    let mut like = [" copied from ", " like "].into_iter();
    let (item, like) = match like.find_map(|w| line.1.split_once(w)) {
        Some((item, like)) => (item.trim(), Some(like.trim().to_owned())),
        None => (line.1.as_str(), None),
    };
    let kind = item.split_whitespace().next().unwrap_or_default();
    let kind = view.annals.schema.kind_said(kind);
    let kind = kind.ok_or_else(|| {
        slip(
            line.0,
            format!(
                "{item} doesn't start with a known kind, \
                                                        such as weenie"
            ),
        )
    })?;
    let one = |d| {
        let (field, now) = set(view, kind, d)?;
        Ok(Turn {
            field,
            now,
            ..Turn::default()
        })
    };
    let n = part.does.first().map_or(line.0, |l| l.0);
    let fields: Result<Vec<Turn>, String> = deeds.into_iter().map(one).collect();
    let fields = fields.map_err(|why| slip(n, why))?;
    let what = What::Make {
        item: item.to_owned(),
        fields: view.named_apart(item, like.as_deref(), at, fields),
        like,
    };
    Ok(Some(what))
}

/// The game's rules as `deeds` say them.
fn ruled(view: &View<'_>, part: &Part, deeds: Vec<Deed>, at: usize) -> Result<Option<What>, Slip> {
    let n = part.does.first().map_or(1, |l| l.0);
    let kind = laws::kind(view.annals).unwrap_or_default();
    let mut turns = Vec::new();
    for d in deeds {
        let (field, now) = set(view, kind, d).map_err(|why| slip(n, why))?;
        turns.extend(laws::turn(view, at, &field, now));
    }
    Ok(laws::set(view, at, turns))
}
