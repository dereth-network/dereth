//! A draft written into the world's files: each row it changes in the file that holds it, or the
//! file its kind's new rows go in; what it answers checkpoints in their lists of acknowledged
//! drift, and one line there for each pack of people's edits that gives way to them; the packs it
//! adds, and which packs win over which. Files are changed in place: other rows, comments, and the
//! lines of a row that stay the same are kept, so what is reviewed is what was changed.
//!
//! Nothing is written over what someone else wrote: a row that no longer says in its file what it
//! said when the annals read it refuses the whole save.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use dereth_pack::borrowed::BORROWED;
use dereth_pack::lineage::{Ack, Take};
use rayon::prelude::*;

use crate::brought::{self, Numbers, RECORDS};
use crate::compile::{Does, NONE};
use crate::draft::{Question, Spot, View};
use crate::edit::Win;
use crate::rows::{fields, file_of, is_plain_name, row_of, Rows};
use crate::run::{By, Event, Read, State};
use crate::store::{layer_place, names_item, ItemId, Pack, Row, RowId, ValueId};
use crate::writing::on_disk;

/// Files as they are to be: each its path and its text, or (`None`) that it goes.
pub type Files = BTreeMap<PathBuf, Option<String>>;

/// The file of a pack that takes items away.
pub const REMOVALS: &str = "remove.toml";

/// The file of a checkpoint that acknowledges its drift.
const DRIFT: &str = "drift.toml";

/// What a checkpoint's line for a pack of people's edits notes.
const GIVES_WAY: &str = "manual changes apply until this month, where the reference world has a \
                         different value";

/// What a row says: the fields it sets, and those it unsets.
type Says = (BTreeMap<String, toml::Value>, BTreeSet<String>);

/// The world's lockfile, and what one that is new begins with.
pub(crate) const LOCK: &str = "world.lock";
const LOCK_SAYS: &str = "# The numbers of this world's own records. Keep it with world.toml: what \
                         names a record names it by its number.\n";

/// One change of one file.
struct Edit<'a> {
    item: &'a str,
    kind: &'a str,
    /// What the file says of the item now: a row's words, that it takes it away, or nothing.
    was: Word,
    now: Word,
    prov: Option<toml::Value>,
}

/// What a file says of an item.
#[derive(Clone, Debug, PartialEq)]
enum Word {
    Nothing,
    Row(Says),
    Removes,
}

impl View<'_> {
    /// The files the draft changes, as they are with it in.
    ///
    /// # Errors
    /// A file that doesn't read, or one that says something else of an item than it did when the
    /// annals read it: what to do is to open the world again.
    pub fn files(&self) -> Result<Files, String> {
        self.files_over(&|p| match std::fs::read_to_string(p) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", p.display())),
        })
    }

    /// [`View::files`], each file's text now read by `now` (`None`: there is no such file).
    ///
    /// # Errors
    /// As [`View::files`], or what `now` refuses.
    pub fn files_over(
        &self,
        now: &(dyn Fn(&Path) -> Result<Option<String>, String> + Sync),
    ) -> Result<Files, String> {
        let schema = &self.annals.schema;
        let spots: Vec<Spot> = self.draft.spots().collect();
        let edits: Vec<Vec<(PathBuf, Edit<'_>)>> = spots
            .par_iter()
            .map(|s| self.edits(*s))
            .collect::<Result<_, String>>()?;
        let mut by_file: BTreeMap<PathBuf, Vec<Edit<'_>>> = BTreeMap::new();
        for (path, e) in edits.into_iter().flatten() {
            by_file.entry(path).or_default().push(e);
        }
        let by_file: Vec<(PathBuf, Vec<Edit<'_>>)> = by_file.into_iter().collect();
        let mut out: Files = by_file
            .par_iter()
            .map(|(path, edits)| {
                let at = |e: String| format!("{}: {e}", path.display());
                let text = now(path)?;
                let mut rows = Rows::read(schema, text.as_deref()).map_err(at)?;
                for e in edits {
                    if said(&rows, e) != e.was {
                        return Err(format!(
                            "{}: {} has changed since you opened the world. Reopen the world.",
                            path.display(),
                            e.item
                        ));
                    }
                    match &e.now {
                        Word::Row(s) => {
                            let row = written(schema, e.kind, s, e.prov.as_ref());
                            rows.set(e.kind, e.item, Some(&row)).map_err(at)?;
                        }
                        _ if matches!(e.was, Word::Row(_)) => {
                            rows.set(e.kind, e.item, None).map_err(at)?;
                        }
                        _ => {}
                    }
                    let gone = e.now == Word::Removes;
                    if gone != (e.was == Word::Removes) {
                        rows.removal(e.item, gone, e.prov.as_ref());
                    }
                }
                Ok((path.clone(), rows.text()))
            })
            .collect::<Result<_, String>>()?;
        self.layers(now, &mut out)?;
        self.drift(now, &mut out)?;
        self.records(now, &mut out)?;
        // What a stranger's change or world says may name a file, and none of another folder.
        let root = self.annals.root();
        let within = |p: &Path| {
            let mut parts = p.strip_prefix(root).ok()?.components();
            let plain = |c: Component<'_>| match c {
                Component::Normal(name) => name.to_str().is_some_and(is_plain_name),
                _ => false,
            };
            parts.all(plain).then_some(())
        };
        match out.keys().find(|p| within(p).is_none()) {
            Some(p) => Err(format!("{} isn't part of this world", p.display())),
            None => Ok(out),
        }
    }

    /// The changes of files that make `spot` what the draft has there.
    fn edits(&self, spot: Spot) -> Result<Vec<(PathBuf, Edit<'_>)>, String> {
        let schema = &self.annals.schema;
        let kind = schema.kinds[usize::from(self.kind_of(spot.item))]
            .name
            .as_str();
        let item = self.item_name(spot.item);
        let theirs: Vec<(&Row, RowId)> = self
            .annals
            .rows_of(spot.item)
            .iter()
            .zip(self.annals.first_row(spot.item)..)
            .filter(|(r, _)| r.layer == spot.layer && r.pack == spot.pack)
            .map(|(r, i)| (r, RowId(i)))
            .collect();
        let written = self.draft.at(self, spot).unwrap_or_default();
        let prov = written.as_ref().and_then(|w| w.prov.clone());
        let mut left = match written {
            None => Word::Nothing,
            Some(w) if w.removes => Word::Removes,
            Some(w) => Word::Row((w.set, w.unset.into_iter().collect())),
        };
        let mut out: Vec<(PathBuf, Edit<'_>)> = Vec::new();
        for (r, id) in theirs {
            let path = self.annals.file_of(r);
            let was = if r.does == Does::Removes {
                // A file that takes it away twice takes it away.
                if out
                    .iter()
                    .any(|(p, e)| *p == path && e.was == Word::Removes)
                {
                    continue;
                }
                Word::Removes
            } else {
                Word::Row(self.says(r, id))
            };
            // A row is changed where it is; one that is to say another kind of thing goes.
            let alike = matches!(
                (&was, &left),
                (Word::Row(_), Word::Row(_)) | (Word::Removes, Word::Removes)
            );
            let now = if alike {
                std::mem::replace(&mut left, Word::Nothing)
            } else {
                Word::Nothing
            };
            out.push((
                path,
                Edit {
                    item,
                    kind,
                    was,
                    now,
                    prov: prov.clone(),
                },
            ));
        }
        if left != Word::Nothing {
            let dir = &self.pack(spot.pack).dir;
            let path = if left == Word::Removes {
                dir.join(REMOVALS)
            } else {
                // Its file is named by the whole item: a change of it may leave out what names it.
                let whole: BTreeMap<String, toml::Value> = self
                    .state(spot.item, usize::from(spot.layer))
                    .fields
                    .iter()
                    .map(|f| (self.name(f.name).to_owned(), self.value(f.value).to_toml()))
                    .collect();
                let mut path = dir.clone();
                path.extend(file_of(schema, kind, &row_of(schema, kind, &whole))?.split('/'));
                path
            };
            out.push((
                path,
                Edit {
                    item,
                    kind,
                    was: Word::Nothing,
                    now: left,
                    prov,
                },
            ));
        }
        Ok(out)
    }

    /// What the annals' row `r` says.
    fn says(&self, r: &Row, id: RowId) -> Says {
        let mut out = Says::default();
        let (names, values) = self.annals.fields(r, id);
        for (n, v) in names.iter().zip(values) {
            let name = self.annals.name(crate::NameId(*n)).to_owned();
            if *v == NONE {
                out.1.insert(name);
            } else {
                out.0.insert(name, self.annals.value(ValueId(*v)).to_toml());
            }
        }
        out
    }

    /// What the draft changes of the layers' own files: the packs it adds, with their headers, and
    /// which packs win over which.
    fn layers(
        &self,
        now: &(dyn Fn(&Path) -> Result<Option<String>, String> + Sync),
        out: &mut Files,
    ) -> Result<(), String> {
        let mut used: BTreeSet<u16> = self.draft.spots().map(|s| s.pack).collect();
        used.extend(self.draft.brought().map(|(p, _)| p.pack));
        let mut packs: BTreeMap<u16, Vec<&Pack>> = BTreeMap::new();
        for (n, pack) in self.draft.packs(self.annals) {
            if used.contains(&n) {
                out.insert(pack.dir.join("pack.toml"), Some(pack.header.to_string()));
                packs.entry(layer_place(pack.layer)).or_default().push(pack);
            }
        }
        let mut wins: BTreeMap<u16, BTreeMap<Win, BTreeSet<&str>>> = BTreeMap::new();
        let at: BTreeSet<(ItemId, u16)> = self.draft.spots().map(|s| (s.item, s.layer)).collect();
        for (item, layer) in at {
            for w in self.wins(item, layer) {
                let of = wins.entry(layer).or_default().entry(w).or_default();
                of.insert(self.item_name(item));
            }
        }
        let layers: BTreeSet<u16> = packs.keys().chain(wins.keys()).copied().collect();
        for n in layers {
            let path = if n == 0 {
                self.annals.world.clone()
            } else {
                self.annals.layers[usize::from(n)].dir.join("patch.toml")
            };
            let at = |e: String| format!("{}: {e}", path.display());
            let text = now(&path)?.ok_or_else(|| at("file not found".to_owned()))?;
            let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| at(format!("{e}")))?;
            for pack in packs.get(&n).into_iter().flatten() {
                let list = doc
                    .entry("packs")
                    .or_insert(toml_edit::value(toml_edit::Array::new()))
                    .as_array_mut()
                    .ok_or_else(|| at("packs isn't a list".to_owned()))?;
                // Laid out as the list is: a line of its own where the others have one.
                let line = list.iter().last().map(|v| v.decor().clone()).filter(|d| {
                    let before = d.prefix().and_then(toml_edit::RawString::as_str);
                    before.is_some_and(|t| t.contains('\n'))
                });
                list.push(pack.name.as_str());
                if let (Some(d), Some(v)) = (line, list.iter_mut().last()) {
                    *v.decor_mut() = d;
                }
            }
            for (w, items) in wins.get(&n).into_iter().flatten() {
                let (pack, over) = (&self.pack(w.pack).name, &self.pack(w.over).name);
                win(&mut doc, pack, over, (!w.all).then_some(items)).map_err(at)?;
            }
            out.insert(path, Some(doc.to_string()));
        }
        Ok(())
    }

    /// The records packs bring of their own, and the numbers of new ones in the world's lockfile.
    fn records(
        &self,
        now: &(dyn Fn(&Path) -> Result<Option<String>, String> + Sync),
        out: &mut Files,
    ) -> Result<(), String> {
        for (place, b) in self.draft.brought() {
            // What isn't text is placed by itself ([`View::art`]).
            let text = match &b.says {
                Some(brought::Says::Text(t)) => Some(t.clone()),
                None if place.path.starts_with(RECORDS) => None,
                _ => continue,
            };
            out.insert(self.pack(place.pack).dir.join(&place.path), text);
        }
        let new = self
            .draft
            .brought()
            .any(|(_, b)| b.says.is_some() && !(b.numbers.is_empty() && b.borrowed.is_empty()));
        if new {
            let path = self.annals.root().join(LOCK);
            let text = self.lockfile(now(&path)?)?;
            out.insert(path, Some(text));
        }
        Ok(())
    }

    /// The world's lockfile, which says `text` now, with the numbers the draft gives in it.
    pub(crate) fn lockfile(&self, text: Option<String>) -> Result<String, String> {
        let mut numbers = Numbers::new();
        for (_, b) in self.draft.brought().filter(|(_, b)| b.says.is_some()) {
            for (kind, all) in &b.numbers {
                numbers.entry(kind.clone()).or_default().extend(all.clone());
            }
        }
        let path = self.annals.root().join(LOCK);
        let at = |e: String| format!("{}: {e}", path.display());
        let text = text.unwrap_or_else(|| LOCK_SAYS.to_owned());
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| at(format!("{e}")))?;
        for (kind, all) in numbers {
            let of = doc
                .entry(&kind)
                .or_insert_with(toml_edit::table)
                .as_table_like_mut()
                .ok_or_else(|| at(format!("{kind} isn't a table")))?;
            let mut taken: BTreeMap<i64, String> = of
                .iter()
                .filter_map(|(name, n)| Some((n.as_integer()?, name.to_owned())))
                .collect();
            for (name, n) in all {
                let n = i64::from(n);
                match taken.insert(n, name.clone()) {
                    Some(other) if other != name => {
                        return Err(at(format!("{other} has the number of {name}")));
                    }
                    Some(_) => continue,
                    None if of.contains_key(&name) => {
                        return Err(at(format!("{name} has another number")));
                    }
                    None => {}
                }
                let n: toml_edit::Value = format!("0x{n:08X}").parse().expect("a number");
                of.insert(&name, toml_edit::value(n));
            }
        }
        let mut parts = String::new();
        let brought = self.draft.brought().filter(|(_, b)| b.says.is_some());
        for (name, its) in brought.flat_map(|(_, b)| &b.borrowed) {
            if let Some(all) = doc.get_mut(BORROWED).and_then(|b| b.as_table_like_mut()) {
                all.remove(name);
            }
            parts += &its.part(name);
        }
        Ok(doc.to_string() + &parts)
    }

    /// The pictures and models packs bring that the draft changes, each by where it is in the
    /// world, and what its bytes are told by now; `None`, there is none any more.
    #[must_use]
    pub fn art(&self) -> Vec<(PathBuf, Option<String>)> {
        let all = self.draft.brought();
        let art = all.filter(|(p, _)| !p.path.starts_with(RECORDS));
        art.map(|(p, b)| {
            let says = b.says.as_ref().and_then(|s| match s {
                brought::Says::Bytes(sha256) => Some(sha256.clone()),
                brought::Says::Text(_) => None,
            });
            (self.pack(p.pack).dir.join(&p.path), says)
        })
        .collect()
    }

    /// The checkpoints' lists of acknowledged drift: what the draft answers put in, a line for each
    /// pack of people's edits that gives way, and what is no longer true taken out: what named an
    /// item the draft changed, and a line for such a pack that nothing needs.
    fn drift(
        &self,
        now: &(dyn Fn(&Path) -> Result<Option<String>, String> + Sync),
        out: &mut Files,
    ) -> Result<(), String> {
        let mut put: BTreeMap<u16, Vec<(Question, Take)>> = BTreeMap::new();
        for (q, t) in self.draft.answers() {
            put.entry(q.layer).or_default().push((q, t));
        }
        let items = self.draft.items();
        let all: Vec<_> = items
            .par_iter()
            .map(|i| (settled_by(self.annals, *i), settled_by(self, *i)))
            .collect();
        let mut stale: BTreeMap<u16, BTreeSet<(String, Option<String>)>> = BTreeMap::new();
        let mut give: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
        let mut used: BTreeSet<(u16, usize)> = BTreeSet::new();
        let mut gone = |layer: u16, a: &Ack| {
            let of = stale.entry(layer).or_default();
            of.insert((a.item.clone(), a.field.clone()));
        };
        for (before, after) in all {
            for (layer, i) in before.acks.difference(&after.acks) {
                let a = &self.annals.layers[usize::from(*layer)].acks.all[*i];
                if names_item(a) {
                    gone(*layer, a);
                }
            }
            used.extend(after.acks);
            for (layer, pack) in after.packs {
                give.entry(layer).or_default().insert(pack);
            }
        }
        // A line for a pack speaks for all of it, so all that people wrote in it is looked at.
        let touched: BTreeSet<u16> = self.draft.spots().map(|s| s.pack).collect();
        for pack in touched.into_iter().filter(|p| self.gives_way(*p)) {
            let name = &self.pack(pack).name;
            let lines: Vec<(u16, usize)> = self
                .annals
                .checkpoints
                .iter()
                .flat_map(|n| {
                    let acks = self.annals.layers[usize::from(*n)].acks.all.iter();
                    let its = acks
                        .enumerate()
                        .filter(|(_, a)| a.pack.as_ref() == Some(name));
                    its.map(|(i, _)| (*n, i)).collect::<Vec<_>>()
                })
                .collect();
            let changed: BTreeSet<ItemId> = items.iter().copied().collect();
            for i in self.annals.items_in(pack) {
                if !changed.contains(&i) {
                    let by = settled_by(self, i);
                    used.extend(by.acks);
                    for (layer, pack) in by.packs {
                        give.entry(layer).or_default().insert(pack);
                    }
                }
            }
            for (n, i) in lines.into_iter().filter(|l| !used.contains(l)) {
                gone(n, &self.annals.layers[usize::from(n)].acks.all[i]);
            }
        }
        let layers = put.keys().chain(stale.keys()).chain(give.keys());
        let layers: BTreeSet<u16> = layers.copied().collect();
        for layer in layers {
            let path = self.annals.layers[usize::from(layer)].dir.join(DRIFT);
            let text = now(&path)?.unwrap_or_default();
            let mut doc: toml_edit::DocumentMut = text
                .parse()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if doc.get("drift").is_none() {
                doc["drift"] = toml_edit::Item::ArrayOfTables(<_>::default());
            }
            let list = doc["drift"]
                .as_array_of_tables_mut()
                .ok_or_else(|| format!("{}: drift isn't a list of rows", path.display()))?;
            let named = |t: &toml_edit::Table| {
                let text = |k| {
                    t.get(k)
                        .and_then(toml_edit::Item::as_str)
                        .map(str::to_owned)
                };
                use dereth_pack::records::RowKinds;
                match (text("item"), text("pack")) {
                    (Some(item), _) => Some((
                        self.annals.schema.removal(&item).unwrap_or(item),
                        text("field"),
                    )),
                    (None, Some(pack)) => Some((format!("pack {pack}"), None)),
                    (None, None) => None,
                }
            };
            let gone = stale.remove(&layer).unwrap_or_default();
            list.retain(|t| named(t).is_none_or(|n| !gone.contains(&n)));
            for pack in give.remove(&layer).unwrap_or_default() {
                let mut t = toml_edit::Table::new();
                t["pack"] = toml_edit::value(self.pack(pack).name.as_str());
                t["take"] = toml_edit::value("snapshot");
                t["note"] = toml_edit::value(GIVES_WAY);
                list.push(t);
            }
            let there: HashMap<(String, Option<String>), usize> = list
                .iter()
                .enumerate()
                .filter_map(|(n, t)| Some((named(t)?, n)))
                .collect();
            for (q, take) in put.remove(&layer).unwrap_or_default() {
                let word = match take {
                    Take::Keep => "keep",
                    Take::Snapshot => "snapshot",
                };
                let name = (
                    self.item_name(q.item).to_owned(),
                    q.field.map(|f| self.name(f).to_owned()),
                );
                if let Some(t) = there.get(&name).and_then(|n| list.get_mut(*n)) {
                    t["take"] = toml_edit::value(word);
                    continue;
                }
                let mut t = toml_edit::Table::new();
                t["item"] = toml_edit::value(name.0);
                if let Some(f) = name.1 {
                    t["field"] = toml_edit::value(f);
                }
                t["take"] = toml_edit::value(word);
                if let Some(note) = self.note(q) {
                    t["note"] = toml_edit::value(note);
                }
                list.push(t);
            }
            if list.is_empty() {
                doc.remove("drift");
            }
            let text = doc.to_string();
            out.insert(path, (!text.trim().is_empty()).then_some(text));
        }
        Ok(())
    }

    /// Why the draft makes `q` a question: the reason of its nearest change of the item before it.
    fn note(&self, q: Question) -> Option<String> {
        let spots: Vec<Spot> = self.draft.spots_of(q.item).collect();
        let why = spots
            .iter()
            .rev()
            .filter(|s| s.layer <= q.layer)
            .find_map(|s| {
                let at = usize::from(s.layer);
                self.draft
                    .why(q.item, at, q.field)
                    .or_else(|| self.draft.why(q.item, at, None))
            })?;
        let text = self.draft.reason(why).text.trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Say in a layer's file `doc` that `pack` wins over `over`: of `items`, or of all both say.
fn win(
    doc: &mut toml_edit::DocumentMut,
    pack: &str,
    over: &str,
    items: Option<&BTreeSet<&str>>,
) -> Result<(), String> {
    let list = doc
        .entry("override")
        .or_insert(toml_edit::Item::ArrayOfTables(<_>::default()))
        .as_array_of_tables_mut()
        .ok_or("override isn't a list of rows")?;
    let says = |t: &toml_edit::Table, k: &str, v: &str| {
        t.get(k).and_then(toml_edit::Item::as_str) == Some(v)
    };
    if let Some(items) = items {
        // One that lists what the pack wins over the other is there: these are more of them.
        let theirs = list
            .iter_mut()
            .find(|t| says(t, "pack", pack) && says(t, "over", over))
            .and_then(|t| t.get_mut("items")?.as_array_mut());
        if let Some(theirs) = theirs {
            theirs.extend(items.iter().copied());
            return Ok(());
        }
    }
    let mut t = toml_edit::Table::new();
    if items.is_none() && !list.iter().any(|t| says(t, "pack", pack)) {
        t.decor_mut()
            .set_prefix("\n# Manual changes take priority.\n");
    }
    t["pack"] = toml_edit::value(pack);
    t["over"] = toml_edit::value(over);
    if let Some(items) = items {
        let items: toml_edit::Array = items.iter().copied().collect();
        t["items"] = toml_edit::value(items);
    }
    list.push(t);
    Ok(())
}

/// What settles the drifts of an item, each with its checkpoint.
#[derive(Default)]
struct SettledBy {
    /// The places of the acknowledgements it needs.
    acks: BTreeSet<(u16, usize)>,
    /// The packs of people's edits that give way.
    packs: BTreeSet<(u16, u16)>,
}

fn settled_by<R: Read>(read: &R, item: ItemId) -> SettledBy {
    let mut out = SettledBy::default();
    let last = read.annals().layers.len().saturating_sub(1);
    read.fold_item(item, last, &mut State::default(), &mut |e| {
        if let Event::Drift {
            layer,
            settled: Some(s),
            ..
        } = e
        {
            match s.by {
                By::Ack(a) => {
                    out.acks.insert((layer, a));
                }
                By::Pack(p) => {
                    out.packs.insert((layer, p));
                }
                By::Answer => {}
            }
        }
    });
    out
}

/// What the file being changed says of the item of `e`, as far as `e` is a change of it.
fn said(rows: &Rows<'_>, e: &Edit<'_>) -> Word {
    let taken = || {
        if rows.removes(e.item) {
            Word::Removes
        } else {
            Word::Nothing
        }
    };
    if e.was == Word::Removes || e.now == Word::Removes {
        return taken();
    }
    rows.row(e.item).map_or(Word::Nothing, |r| {
        let unset = r
            .get("remove_fields")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        Word::Row((fields(rows.schema(), e.kind, r), unset))
    })
}

/// A row that says `says`, its naming fields first.
fn written(
    schema: &crate::Schema,
    kind: &str,
    (set, unset): &Says,
    prov: Option<&toml::Value>,
) -> toml::Table {
    let body = row_of(schema, kind, set);
    let mut row = toml::Table::new();
    for k in schema.named(kind).map_or(&[][..], |k| &k.keys) {
        if let Some(v) = body.get(k) {
            row.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in body {
        row.entry(k).or_insert(v);
    }
    if !unset.is_empty() {
        let names = unset.iter().map(|n| toml::Value::String(n.clone()));
        row.insert("remove_fields".into(), toml::Value::Array(names.collect()));
    }
    if let Some(p) = prov {
        row.insert("prov".into(), p.clone());
    }
    row
}

/// The folders of `files` within `root`, up to a pack's (`patches/<month>/packs/<pack>`), each with
/// how many of them are in it.
#[must_use]
pub fn folders(files: &Files, root: &Path) -> Vec<(String, usize)> {
    const PACK: usize = 4;
    let mut out = BTreeMap::<String, usize>::new();
    for path in files.keys() {
        let within = path.strip_prefix(root).unwrap_or(path);
        let parts = within.parent().into_iter().flat_map(Path::components);
        let parts = parts.take(PACK).map(|c| c.as_os_str().to_string_lossy());
        let folder = parts.collect::<Vec<_>>().join("/");
        *out.entry(folder).or_default() += 1;
    }
    out.into_iter().collect()
}

/// Where the new text of the file `path` is until it takes its place.
pub(crate) fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// The folders that are made when `files` are written, each before those in it.
pub(crate) fn makes(files: &Files) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let texts = files.iter().filter(|(_, text)| text.is_some());
    for dir in texts.filter_map(|(p, _)| p.parent()) {
        let new = dir.ancestors().take_while(|d| !d.exists());
        out.extend(new.map(Path::to_owned));
    }
    out
}

/// `files` written: those that go are deleted. All of them, or none: each new text is written
/// beside its file first, and when one can't take its file's place, those that did give it back.
///
/// # Errors
/// A file that can't be written or deleted; then every one is as it was, unless its old text can't
/// be written either.
pub fn write(files: &Files) -> Result<(), String> {
    let at = |path: &Path, e: &std::io::Error| format!("{}: {e}", path.display());
    let texts = || files.par_iter().filter_map(|(p, t)| Some((p, t.as_ref()?)));
    let made = makes(files);
    let ready = texts().try_for_each(|(path, text)| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| at(dir, &e))?;
        }
        on_disk(&beside(path), text.as_bytes()).map_err(|e| at(path, &e))
    });
    let swept = |out: Result<(), String>| {
        if out.is_err() {
            texts().for_each(|(path, _)| drop(std::fs::remove_file(beside(path))));
            // Those that hold a file that couldn't be taken back stay.
            for dir in made.iter().rev() {
                let _ = std::fs::remove_dir(dir);
            }
        }
        out
    };
    swept(ready)?;
    let was: Vec<(&PathBuf, Option<Vec<u8>>)> = files
        .par_iter()
        .map(|(path, _)| match std::fs::read(path) {
            Ok(b) => Ok((path, Some(b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((path, None)),
            Err(e) => Err(at(path, &e)),
        })
        .collect::<Result<_, String>>()
        .or_else(|e| swept(Err(e)).map(|()| Vec::new()))?;
    let done = files.par_iter().try_for_each(|(path, text)| {
        let placed = match text {
            Some(_) => std::fs::rename(beside(path), path),
            None => std::fs::remove_file(path),
        };
        placed.map_err(|e| at(path, &e))
    });
    if done.is_err() {
        was.par_iter().for_each(|(path, was)| {
            // As carefully as the new ones: what can't be put back stays whole as it is.
            let _ = match was {
                Some(b) => on_disk(&beside(path), b).and_then(|()| {
                    std::fs::rename(beside(path), path).inspect_err(|_| {
                        let _ = std::fs::remove_file(beside(path));
                    })
                }),
                None => std::fs::remove_file(path),
            };
        });
    }
    swept(done)
}
