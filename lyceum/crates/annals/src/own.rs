//! What a person has changed in their own copy of a world, found from the copy and the release it
//! was made from: the piece of work that makes the one of the other.
//!
//! Work that is still in the editor is done again over a newer release by itself ([`crate::work`]).
//! What was written into a copy's files is only rows among the world's, and the next release has
//! none of it. Here it becomes acts once more, and has all that acts have: done over the new
//! release, a list that both changed keeps both, and where someone else has made something else of
//! a field the person says which of the two stands.
//!
//! The acts are found by looking at things, not by reading files: where a thing reads otherwise in
//! the copy it is made to read so, and is looked at again, month by month, until the release with
//! the acts done is the copy. What no act makes so is told ([`Own::left`]), and so is what isn't
//! rows at all ([`beside`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use dereth_pack::begun;
use dereth_pack::store::{DiskStore, SourceStore as _};
use rayon::prelude::*;

use crate::change::{About, Change};
use crate::repository::{home, key};
use crate::run::Read;
use crate::store::{Annals, ItemId};
use crate::tell::number;
use crate::timeline::Timeline;
use crate::value::Val;
use crate::work::{Act, Turn, What, Work};

/// What a person has changed in their own copy of a world.
#[derive(Clone, Debug, Default)]
pub struct Own {
    /// It, done over the release the copy was made from.
    pub work: Work,
    /// The things no act makes read as the copy has them, each with the first month it doesn't.
    pub left: Vec<(String, String)>,
}

/// A field through the months: each layer that says it, and what it reads from there on.
type Steps<'a> = Vec<(usize, Option<Val<'a>>)>;

/// A thing as somebody reads it, in every month. What only says when a row was written is no part
/// of it.
#[derive(Default)]
struct Life<'a> {
    line: Timeline,
    fields: BTreeMap<&'a str, Steps<'a>>,
}

impl<'a> Life<'a> {
    fn of<R: Read>(read: &'a R, item: Option<ItemId>) -> Self {
        let Some(item) = item else {
            return Self::default();
        };
        let line = Timeline::of(read, item, read.annals().layers.len().saturating_sub(1));
        let steps = |s: &crate::timeline::Step| {
            let value = s.value.map(|v| read.value(v));
            (usize::from(s.layer), value)
        };
        let fields = line.fields.iter();
        let fields = fields.map(|(n, all)| (read.name(*n), all.iter().map(steps).collect()));
        Self {
            fields: fields.collect(),
            line,
        }
    }

    /// What `field` reads at layer `at`, and the layer that says so.
    fn step(&self, field: &str, at: usize) -> Option<(usize, Option<Val<'a>>)> {
        let steps = self.fields.get(field)?;
        steps.iter().take_while(|s| s.0 <= at).last().copied()
    }

    fn reads(&self, field: &str, at: usize) -> Option<Val<'a>> {
        self.step(field, at)?.1
    }

    /// The last layer up to `at` that made the thing be there, or not.
    fn since(&self, at: usize) -> Option<usize> {
        let all = self.line.present.iter().map(|p| usize::from(p.0));
        all.take_while(|l| *l <= at).last()
    }

    /// The layers that say something of it.
    fn layers(&self) -> impl Iterator<Item = usize> + '_ {
        let there = self.line.present.iter().map(|p| usize::from(p.0));
        there.chain(self.fields.values().flatten().map(|s| s.0))
    }

    /// The fields that read otherwise to `other` at layer `at`; `None` when only one of the two
    /// has the thing there.
    fn apart(&self, other: &Self, at: usize) -> Option<Vec<String>> {
        let there = [self, other].map(|l| l.line.present_at(at));
        if there[0] != there[1] {
            return None;
        }
        if !there[0] {
            return Some(Vec::new());
        }
        let names: BTreeSet<&str> = self
            .fields
            .keys()
            .chain(other.fields.keys())
            .copied()
            .collect();
        let differs = |n: &&str| match (self.reads(n, at), other.reads(n, at)) {
            (Some(a), Some(b)) => !a.same(b),
            (a, b) => a.is_some() != b.is_some(),
        };
        let all = names.into_iter().filter(differs);
        Some(all.map(str::to_owned).collect())
    }

    /// The first layer after `after` that makes it read otherwise than to `other`.
    fn parts(&self, other: &Self, after: Option<usize>) -> Option<usize> {
        let layers: BTreeSet<usize> = self.layers().chain(other.layers()).collect();
        let mut all = layers.into_iter().filter(|l| after.is_none_or(|a| *l > a));
        all.find(|l| self.apart(other, *l).is_none_or(|d| !d.is_empty()))
    }
}

impl Own {
    /// What the copy `now` of a world has otherwise than the release `was` it was made from.
    ///
    /// # Errors
    /// Two that aren't of the same months.
    pub fn of(was: &Annals, now: &Annals) -> Result<Self, String> {
        months(was, now)?;
        let all = |a: &Annals| -> Vec<String> {
            let kinds = (0_u8..).zip(&a.schema.kinds).map(|(k, _)| k);
            let items = kinds.flat_map(|k| a.of_kind(k).to_vec());
            items.map(|i| a.item_name(i).to_owned()).collect()
        };
        let mut names = all(was);
        names.extend(all(now).into_iter().filter(|n| was.item(n).is_none()));
        let first = |(n, name): (usize, &String)| {
            let lives = (Life::of(was, was.item(name)), Life::of(now, now.item(name)));
            lives.0.parts(&lives.1, None).map(|at| (at, n))
        };
        // Month by month, as a person would have done it; in a month as the release lists them.
        let mut due: BTreeSet<(usize, usize)> =
            names.par_iter().enumerate().filter_map(first).collect();
        let touched: BTreeSet<usize> = due.iter().map(|d| d.1).collect();
        let mut out = Self::default();
        while let Some((at, n)) = due.pop_first() {
            let copy = Life::of(now, now.item(&names[n]));
            while make_so(&mut out.work, was, &copy, &names[n], at) {}
            let view = out.work.over(was);
            let life = Life::of(&view, view.item(&names[n]));
            due.extend(life.parts(&copy, Some(at)).map(|at| (at, n)));
        }
        let left = |work: &Work| -> Vec<(String, String)> {
            let view = work.over(was);
            let still = |n: &usize| {
                let name = &names[*n];
                let copy = Life::of(now, now.item(name));
                let at = Life::of(&view, view.item(name)).parts(&copy, None)?;
                Some((name.clone(), was.layers[at].id.clone()))
            };
            touched.iter().filter_map(still).collect()
        };
        out.left = left(&out.work);
        let fewer = together(was, &out.work);
        if left(&fewer) == out.left {
            out.work = fewer;
        }
        Ok(out)
    }
}

/// What an act does, as far as acts are put together by it: its month, the kind of the thing, and the
/// fields it sets; none when it takes the thing out.
type Alike = (String, Option<u8>, Option<Vec<String>>);

/// `work` with what is done alike to several things of a month as one act: a price changed on a
/// hundred bows was one idea, and reads as one.
fn together(was: &Annals, work: &Work) -> Work {
    let mut times: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let one = |act: &'_ Act| act.what.item().map(str::to_owned);
    let names: Vec<Option<String>> = work.acts().map(one).collect();
    for (act, name) in work.acts().zip(&names) {
        *times
            .entry((&act.month, name.as_deref().unwrap_or("")))
            .or_default() += 1;
    }
    let mut acts: Vec<Act> = Vec::new();
    let mut places: BTreeMap<Alike, usize> = BTreeMap::new();
    for (act, name) in work.acts().zip(&names) {
        let name = name.as_deref().unwrap_or("");
        let fields = match &act.what {
            What::Set { fields, .. } => Some(fields.iter().map(|t| t.field.clone()).collect()),
            _ => None,
        };
        let alike = matches!(act.what, What::Set { .. } | What::TakeOut { .. });
        // Of several acts on one thing in a month, each counts on those before it.
        if !alike || times[&(act.month.as_str(), name)] > 1 {
            acts.push(act.clone());
            continue;
        }
        let kind = crate::compile::kind_of(&was.schema, name);
        let place = *places
            .entry((act.month.clone(), kind, fields))
            .or_insert(acts.len());
        match acts.get_mut(place) {
            None => acts.push(act.clone()),
            Some(first) => {
                let what = std::mem::take(&mut first.what);
                let mut all = match what {
                    What::Several(all) => all,
                    one => vec![one],
                };
                all.push(act.what.clone());
                first.what = What::Several(all);
            }
        }
    }
    let mut out = Work::default();
    for act in acts {
        // One that does nothing now is found by what reads otherwise after it.
        let _ = out.act_on(was, act);
    }
    out
}

impl Own {
    /// It as a change called `title`, to be done over another release of the world of `was`.
    #[must_use]
    pub fn change(&self, was: &Annals, title: &str) -> Change {
        let about = About {
            title: title.to_owned(),
            ..About::default().sent(&home(&was.world))
        };
        Change::of(was, &self.work, about)
    }

    /// What of the copy `now` isn't in it, for the person to see to, as sentences.
    ///
    /// # Errors
    /// As [`beside`].
    pub fn told(&self, was: &Annals, now: &Annals) -> Result<Vec<String>, String> {
        const FEW: usize = 5;
        let some = |all: Vec<String>| {
            let more = all.len().saturating_sub(FEW);
            let few = all.into_iter().take(FEW).collect::<Vec<_>>().join(", ");
            match more {
                0 => few,
                more => format!("{few} and {} more", number(more)),
            }
        };
        let mut out = Vec::new();
        if !self.left.is_empty() {
            let left = self
                .left
                .iter()
                .map(|(item, month)| format!("{item} from {month} onward"));
            let left = some(left.collect());
            out.push(format!("Your changes to these can't be imported: {left}"));
        }
        let files = beside(was, now)?;
        if !files.is_empty() {
            let files = some(files.iter().map(|f| f.display().to_string()).collect());
            out.push(format!(
                "These files in your copy can't be imported. Copy them yourself: {files}"
            ));
        }
        Ok(out)
    }
}

/// That `was` and `now` have the same months.
fn months(was: &Annals, now: &Annals) -> Result<(), String> {
    let ids = |a: &Annals| -> Vec<String> { a.layers.iter().map(|l| l.id.clone()).collect() };
    let (a, b) = (ids(was), ids(now));
    let only = |a: &[String], b: &[String]| a.iter().find(|l| !b.contains(l)).cloned();
    if let Some(l) = only(&b, &a) {
        return Err(format!(
            "your copy has {l}, but the release doesn't. Either your copy was made from a \
             different release, or you added that month yourself, which can't be imported."
        ));
    }
    if let Some(l) = only(&a, &b) {
        return Err(format!(
            "the release has {l}, but your copy doesn't. Your copy was made from a different \
             release."
        ));
    }
    match a == b {
        true => Ok(()),
        false => {
            Err("the months in your copy are in a different order than in the release".to_owned())
        }
    }
}

/// Do something to the thing `name` by which it reads more as in the `copy` at layer `at`; whether
/// there was anything to do, and it was done.
fn make_so(work: &mut Work, was: &Annals, copy: &Life<'_>, name: &str, at: usize) -> bool {
    // How far from the copy it is: that it is there or isn't comes before how it reads.
    let far = |work: &Work| {
        let view = work.over(was);
        let life = Life::of(&view, view.item(name));
        life.apart(copy, at).map_or(usize::MAX, |d| d.len())
    };
    let is = far(work);
    if is == 0 {
        return false;
    }
    let ways = {
        let view = work.over(was);
        ways(was, &Life::of(&view, view.item(name)), copy, name, at)
    };
    ways.into_iter().any(|(at, what)| {
        let act = Act {
            month: was.layers[at].id.clone(),
            what,
            ..Act::default()
        };
        match work.act_on(was, act) {
            Ok(true) if far(work) < is => true,
            Ok(true) => {
                work.undo(was);
                false
            }
            Ok(false) | Err(_) => false,
        }
    })
}

/// What may make the thing `name` read at layer `at` as it does in the `copy`, `life` being how it
/// is so far: the likeliest first, each with the layer it is done at.
fn ways(
    was: &Annals,
    life: &Life<'_>,
    copy: &Life<'_>,
    name: &str,
    at: usize,
) -> Vec<(usize, What)> {
    let (item, on_file) = (name.to_owned(), was.layers[at].checkpoint);
    let hold = |field: Option<String>| What::Hold {
        item: item.clone(),
        field,
    };
    let yields = |field: Option<String>| What::Yield {
        item: item.clone(),
        field,
    };
    let mut out = Vec::new();
    let Some(fields) = life.apart(copy, at) else {
        let first = |l: &Life<'_>| l.line.first().map(usize::from);
        if on_file {
            // It is there, or gone, for longer than the world on file has it: since the last month
            // that said so again, or one before that.
            let since = copy.since(at).unwrap_or(at);
            let said: BTreeSet<usize> = copy.layers().filter(|l| (since..at).contains(l)).collect();
            out.extend(said.into_iter().rev().map(|l| (l, hold(None))));
            out.push((at, yields(None)));
        }
        if copy.line.present_at(at) {
            if at > 0 && life.line.present_at(at - 1) {
                out.push((at, What::PutBack { item: item.clone() }));
            }
            if first(life).is_some_and(|l| l > at) {
                out.push((at, What::Bring { item: item.clone() }));
            }
            // One that was there before and comes back is as it stood last, but for these.
            let names: BTreeSet<&str> = copy
                .fields
                .keys()
                .chain(life.fields.keys())
                .copied()
                .collect();
            let turns = names.iter().map(|f| turn(f, copy.reads(f, at)));
            let fields: Vec<Turn> = turns.collect();
            let again = What::Make {
                item: item.clone(),
                like: Some(item.clone()),
                fields: fields.clone(),
            };
            let fields = fields.into_iter().filter(|t| t.now.is_some()).collect();
            let like = None;
            out.push((at, What::Make { item, like, fields }));
            out.push((at, again));
        } else {
            let later = first(copy).filter(|l| *l > at && first(life) == Some(at));
            out.extend(later.map(|l| (l, What::Bring { item: item.clone() })));
            out.push((at, What::TakeOut { item }));
        }
        return out;
    };
    if on_file {
        let mut held: BTreeMap<usize, Vec<What>> = BTreeMap::new();
        for f in &fields {
            let since = copy.step(f, at).map(|s| s.0).filter(|l| *l < at);
            if let Some(l) = since {
                held.entry(l).or_default().push(hold(Some(f.clone())));
            }
        }
        out.extend(held.into_iter().map(|(l, all)| (l, What::Several(all))));
        out.extend(fields.iter().map(|f| (at, yields(Some(f.clone())))));
    }
    let turns = fields.iter().map(|f| turn(f, copy.reads(f, at)));
    let fields = turns.collect();
    out.push((at, What::Set { item, fields }));
    out
}

fn turn(field: &str, now: Option<Val<'_>>) -> Turn {
    Turn {
        field: field.to_owned(),
        now: now.map(Val::to_toml),
        ..Turn::default()
    }
}

// ---- what isn't rows -----------------------------------------------------------------------------

/// What a patch says of its packs, which comes with the rows a change is written in.
const PACKS: [&str; 2] = ["packs", "override"];

/// What a world's file says of whose it is, which a copy says for itself.
const NAMES: [&str; 2] = ["key", "title"];

/// The file beside a copy's own that says which release it was made from.
pub const MADE_FROM: &str = "made-from.toml";

/// The release a copy says it was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeFrom {
    /// Which one it is, as whoever made it calls it; empty when the copy doesn't say.
    pub version: String,
    /// The file of the release as it was, in the folder it was kept in; `None` when nothing says
    /// where that is. Whether it is still there is another matter.
    pub world: Option<PathBuf>,
}

impl MadeFrom {
    /// What the copy in the folder `copy` says of it, if anything. Where the release is isn't in
    /// the copy but in the user's own folder ([`dereth_pack::origins`]); one from before that says it
    /// itself.
    #[must_use]
    pub fn of(copy: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(copy.join(MADE_FROM)).ok()?;
        let says: toml::Table = text.parse().ok()?;
        let of = |key: &str| says.get(key).and_then(toml::Value::as_str);
        let said = of("folder").and_then(|f| begun::local(Path::new(""), f).ok());
        let said = said.map(|f| f.join("world.toml"));
        let kept = || {
            let world = copy.join("world.toml");
            DiskStore.origin(&world, &key(&world).unwrap_or_default(), of("world")?)
        };
        let world = said.clone().filter(|w| w.is_file());
        Some(Self {
            version: of("version").unwrap_or_default().to_owned(),
            world: world.or_else(kept).or(said),
        })
    }

    #[must_use]
    pub fn is_here(&self) -> bool {
        self.world.as_ref().is_some_and(|w| w.is_file())
    }
}

/// The files of the copy `now` that aren't rows and that the release `was` hasn't got, or has
/// otherwise, or that are gone: no piece of work has them, so a person takes them along by hand.
/// Each is its path within the world.
///
/// # Errors
/// A folder or a file that can't be read.
pub fn beside(was: &Annals, now: &Annals) -> Result<Vec<PathBuf>, String> {
    let (a, b) = (others(was)?, others(now)?);
    let differs = |file: &&PathBuf| -> Result<bool, String> {
        if !(a.contains(*file) && b.contains(*file)) {
            return Ok(true);
        }
        let read = |root: &Path| {
            let path = root.join(file);
            std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let (x, y) = (read(was.root())?, read(now.root())?);
        let but: &[&str] = match file.file_name().and_then(|n| n.to_str()) {
            Some("patch.toml") => &PACKS,
            Some("world.toml") => &NAMES,
            _ => return Ok(x != y),
        };
        Ok(x != y && without(&x, but) != without(&y, but))
    };
    let all: Vec<&PathBuf> = a.union(&b).collect();
    let differ = all.par_iter().map(|f| Ok((differs(f)?, *f)));
    let differ: Vec<(bool, &PathBuf)> = differ.collect::<Result<_, String>>()?;
    let differ = differ.into_iter().filter(|d| d.0);
    Ok(differ.map(|d| d.1.clone()).collect())
}

/// What a file says, but for the `keys`.
fn without(text: &[u8], keys: &[&str]) -> Option<toml::Table> {
    let mut all: toml::Table = std::str::from_utf8(text).ok()?.parse().ok()?;
    for key in keys {
        all.remove(*key);
    }
    Some(all)
}

/// The files in the folder of a world that hold none of its rows, nor what comes with them.
fn others(annals: &Annals) -> Result<BTreeSet<PathBuf>, String> {
    let rows: HashSet<PathBuf> = annals.files_of_rows().into_iter().collect();
    let edits: HashSet<PathBuf> = (annals.packs.iter())
        .filter(|p| p.name.ends_with(crate::edit::EDITS))
        .map(|p| p.dir.join("pack.toml"))
        .collect();
    let (root, mut out) = (annals.root(), BTreeSet::new());
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        let said = |e: std::io::Error| format!("{}: {e}", folder.display());
        for entry in std::fs::read_dir(&folder).map_err(said)? {
            let entry = entry.map_err(said)?;
            let (path, name) = (entry.path(), entry.file_name());
            // A repository's own, and what a system leaves in every folder.
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type().map_err(said)?.is_dir() {
                folders.push(path);
            } else if !rows.contains(&path)
                && !edits.contains(&path)
                && name != "drift.toml"
                && name != MADE_FROM
            {
                out.extend(path.strip_prefix(root).ok().map(Path::to_owned));
            }
        }
    }
    Ok(out)
}
