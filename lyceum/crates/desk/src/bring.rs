//! The records a world makes of its own artwork, as they are with a person's changes in: what the
//! months' files are given to lie over them, and the numbers new ones get. How a record is made of a
//! row is known by [`dereth_artwork`].

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use dereth_artwork::own::{self, Own, PackFiles, WorldLock};
use dereth_artwork::symbol::Kind;
use dereth_pack::error::Error;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::EraId;
use lyceum_annals::brought::{Numbers, Place, Says, Store};
use lyceum_annals::{Act, View, What, Work};
use lyceum_dats::{File, Months};

use crate::doer::Picture;
use crate::files::There;
use crate::world::World;

/// What is wrong in a file of the world's own artwork: why, and where, as far as that is known. The
/// line is counted from one; nought is all of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    pub file: PathBuf,
    pub line: usize,
    pub why: String,
}

impl Fault {
    pub fn of(e: &Error) -> Self {
        let (file, line, why) = match e {
            Error::Source { at, why } => (at.file.clone(), at.line, why.clone()),
            Error::Io { path, why } => (path.clone(), 0, why.clone()),
            other => (PathBuf::new(), 0, other.to_string()),
        };
        Self { file, line, why }
    }
}

/// A world's own artwork, and what of it doesn't read.
#[derive(Debug, Default)]
pub(crate) struct Laid {
    pub own: Own,
    pub wrong: Vec<Fault>,
}

impl World {
    /// The artwork and the land the world brings of its own, as they are saved. They are read the
    /// first time, and when the land was saved since, so that is no question for a frame.
    pub(crate) fn own(&self) -> Arc<Laid> {
        self.artwork(|| {
            let world = &self.annals.world;
            let Ok(lineage) = lyceum_annals::repository::lineage(world) else {
                return Laid::default();
            };
            let (own, wrong) = Own::of_world(&lineage, world);
            Laid {
                own,
                wrong: wrong.iter().map(Fault::of).collect(),
            }
        })
    }

    /// The same as `view` has it, whose new files are in `store`.
    fn own_with(&self, view: &View<'_>, store: Option<&Store>) -> Laid {
        let saved = self.own();
        let (mut own, mut wrong) = (saved.own.clone(), saved.wrong.clone());
        let annals = view.annals;
        for (layer, pack, files) in view.anew(store) {
            let pack = view.pack(pack);
            let files = files.into_iter().map(|(path, b)| (path, Arc::from(b)));
            let files = PackFiles::new(&pack.dir, files.collect());
            wrong.retain(|w| !w.file.starts_with(&pack.dir));
            let update = &annals.layers[usize::from(layer)].id;
            let more = own.put_what_reads(update, &pack.name, files);
            wrong.extend(more.iter().map(Fault::of));
        }
        own.lock = lock(view, &own.lock);
        Laid { own, wrong }
    }
}

impl Picture {
    /// The artwork the world brings of its own, with the changes in. No question for a frame.
    pub(crate) fn own(&self) -> Arc<Laid> {
        self.made.own(self.world.land(), || {
            let store = self.world.store.get();
            self.world.own_with(&self.view(), store)
        })
    }
}

/// Something that is wrong with the world's own artwork in a month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Flaw {
    /// The file it is in, where that is one a pack brings.
    pub place: Option<Place>,
    /// What its row is called there, when it is in one.
    pub name: Option<String>,
    /// Why, and where in the file.
    pub said: String,
}

/// What is wrong with the artwork `picture` has in the month at `at`: what doesn't read, and what no
/// record can be made of over the month's files, when those are here. No question for a frame.
pub(crate) fn wrong(picture: &Picture, months: Option<&Months>, at: usize) -> Vec<Flaw> {
    let view = picture.view();
    let mut all = picture.own().wrong.clone();
    if let Some(Ok(Some(brought))) = months.map(|m| m.brought(at)) {
        all.extend(brought.wrong.iter().map(Fault::of));
    }
    let places = view.places(usize::MAX);
    let mut out: Vec<Flaw> = Vec::new();
    for fault in all {
        let is = |p: &&Place| view.pack(p.pack).dir.join(&p.path) == fault.file;
        let place = places.iter().find(is).cloned();
        // What a later month brings isn't wrong before it does.
        if place.as_ref().is_some_and(|p| usize::from(p.layer) > at) {
            continue;
        }
        let text = place.as_ref().and_then(|p| match view.brought(p) {
            Ok(Some(Says::Text(text))) => Some(text),
            _ => None,
        });
        let name = text.and_then(|t| row_at(&t, fault.line));
        let file = place.as_ref().map(|p| p.path.clone());
        let file = file.unwrap_or_else(|| fault.file.display().to_string());
        let said = match (file.is_empty(), fault.line) {
            (true, _) => fault.why,
            (false, 0) => format!("{} ({file})", fault.why),
            (false, line) => format!("{} ({file}, line {line})", fault.why),
        };
        let one = Flaw { place, name, said };
        if !out.contains(&one) {
            out.push(one);
        }
    }
    out
}

/// The name of the row that the line `line` of `text` is in, counted from one.
fn row_at(text: &str, line: usize) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let begins = |l: &&str| l.trim_start().starts_with("[[") && !l.contains('.');
    let first = (0..line.min(lines.len()))
        .rev()
        .find(|n| begins(&lines[*n]))?;
    let row = lines[first + 1..].iter().take_while(|l| !begins(l));
    let mut named = row.filter_map(|l| {
        let value = l.trim_start().strip_prefix("name")?.trim_start();
        let value = value.strip_prefix('=')?.trim();
        Some(value.split('"').nth(1)?.to_owned())
    });
    named.next()
}

/// The lockfile `saved` with the numbers `view` has in place of its own, and where what the changes
/// borrow is beside what it says of that.
fn lock(view: &View<'_>, saved: &WorldLock) -> WorldLock {
    let mut out = WorldLock::default();
    for (name, at) in saved.all_borrowed() {
        out.borrow_from(name, at.clone());
    }
    for (name, at) in view.borrowed() {
        out.borrow_from(&name, at);
    }
    // Those of its land are given by another program, which may have saved since.
    for (symbol, id) in saved.of(Kind::Cell) {
        out.insert(Kind::Cell, symbol, id);
    }
    for (kind, all) in &view.numbers() {
        let Some(kind) = Kind::parse(kind).filter(|k| *k != Kind::Cell) else {
            continue;
        };
        for (symbol, id) in all {
            out.insert(kind, symbol, *id);
        }
    }
    out
}

/// The number the record `symbol` of the kind `kind` has in the world of `view`, or gets.
///
/// # Errors
/// There are no more to be had.
pub(crate) fn number(view: &View<'_>, kind: &str, symbol: &str) -> Result<u32, String> {
    let kind = Kind::parse(kind).ok_or("no such record")?;
    let mut lock = lock(view, &WorldLock::default());
    own::number(&mut lock, [(kind, symbol)]).map_err(|e| e.to_string())?;
    lock.get(kind, symbol).ok_or_else(|| "no number".to_owned())
}

/// Gives every new record that `act` makes a number, which it carries from then on; `work` is what
/// was done before it. Some follow from what the month's files have.
///
/// # Errors
/// What is asked can't be done, or the files it needs aren't there.
pub(crate) fn numbered(
    world: &World,
    work: &Work,
    files: &There,
    mut act: Act,
) -> Result<Act, String> {
    if !act.what.files(None) {
        return Ok(act);
    }
    let annals = &world.annals;
    let mut then = work.clone();
    then.act_on(annals, act.clone())?;
    let view = then.over(annals);
    let mut own = world.own_with(&view, world.store.get()).own;
    let had = own.lock.clone();
    let at = annals.layer(&act.month).unwrap_or(0);
    let month = match own.needs_files(&act.month) {
        true => files.get().and_then(|m| m.own(at).ok().flatten()),
        false => None,
    };
    let lender = files.get().map(|m| m.lender(&own, &act.month));
    let done = month.zip(lender).map(|(month, lender)| {
        let era = match month.era() {
            ContainerEra::Classic => EraId::Infiltration,
            ContainerEra::Modern => EraId::Eor,
        };
        let below = |id| Some((month.read(File::Portal, id)?, 1));
        let others = |file: &_, id| lender.read(file, id);
        own.number(&act.month, era, &below, &others)
    });
    // What stops the records from being made is told where they are listed: it is no reason to
    // leave the others without a number.
    if !matches!(done, Some(Ok(()))) {
        own.number_plain().map_err(|e| e.to_string())?;
    }
    let mut new = Numbers::new();
    for kind in Kind::ALL {
        for (symbol, id) in own.lock.of(kind) {
            if had.get(kind, symbol).is_none() {
                let of: &mut BTreeMap<_, _> = new.entry(kind.name().to_owned()).or_default();
                of.insert(symbol.to_owned(), id);
            }
        }
    }
    give(&mut act.what, &mut new);
    Ok(act)
}

/// Puts `new` into the first file that `what` writes.
fn give(what: &mut What, new: &mut Numbers) {
    match what {
        What::File {
            now: Some(_),
            numbers,
            ..
        } => {
            for (kind, all) in std::mem::take(new) {
                numbers.entry(kind).or_default().extend(all);
            }
        }
        What::Several(all) => all.iter_mut().for_each(|w| give(w, new)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (which row of a file a line is in)
    use super::row_at;

    #[test]
    fn a_line_is_in_the_row_that_begins_before_it() {
        let text = "[[clothing]]\nname = \"one\"\nlike = 1\n\n[[clothing]]\n\
                    title = \"Two\"\nname = \"two\"\n[[clothing.part]]\npart = 1\n";
        let at = |line| row_at(text, line);
        assert_eq!(at(1).as_deref(), Some("one"));
        assert_eq!(at(3).as_deref(), Some("one"));
        assert_eq!(at(5).as_deref(), Some("two"));
        assert_eq!(at(9).as_deref(), Some("two"));
        assert_eq!(at(0), None);
    }
}
