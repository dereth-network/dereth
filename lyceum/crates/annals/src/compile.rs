//! One layer's packs read into a compact form, and that form kept in a file, so a layer is read
//! from its thousands of small files once and then only when they change.

use std::path::PathBuf;

use dereth_pack::records::RowKinds;
use rayon::prelude::*;

use crate::far::Far;
use crate::intern::{small, Interned};
use crate::schema::Schema;
use crate::value::encode;
use crate::writing::told;

/// A pack's folders the world builder keeps for itself, which hold no rows.
const BUILDER_FOLDERS: [&str; 3] = ["records", "edits", "art"];

/// The files of a pack that hold no rows: its header and the rows' meta file.
const NOT_ROWS: [&str; 2] = ["pack.toml", "world-db.toml"];

/// No value: a field a row unsets, or a row that says nothing of where it came from.
pub(crate) const NONE: u32 = u32::MAX;

/// What a row does to its item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Does {
    /// It is the item as a known world has it, all of it.
    Snapshot = 0,
    /// It sets some fields and unsets others.
    Edits = 1,
    /// It takes the item away.
    Removes = 2,
}

/// One row, its names those of the table it is held with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowOf {
    pub item: u32,
    /// Its fields: the first's place, and how many.
    pub first: u32,
    pub count: u32,
    pub prov: u32,
    pub file: u32,
    pub line: u32,
    pub pack: u16,
    pub does: Does,
}

/// A layer read: its rows in the order its packs load, and what they say.
#[derive(Clone, Debug, Default)]
pub(crate) struct Compiled {
    pub packs: Interned,
    /// Files, by their paths in their packs.
    pub files: Interned,
    /// Items, each its kind's place and then its name.
    pub items: Interned,
    pub names: Interned,
    pub values: Interned,
    pub rows: Vec<RowOf>,
    pub field_names: Vec<u32>,
    /// [`NONE`] for a field the row unsets.
    pub field_values: Vec<u32>,
    /// What didn't read, as lines.
    pub problems: Vec<String>,
    /// How many files couldn't be read at all, whatever is in them: another program had them, say.
    pub unread: usize,
}

/// A file of rows to read: its pack's place, its path in the pack, and what tells it changed.
#[derive(Clone, Debug)]
pub(crate) struct RowFile {
    pack: u16,
    within: String,
    path: PathBuf,
    stamp: [u64; 2],
}

/// Every file of rows under the packs `dirs`, in load order: by pack, then by path.
pub(crate) fn list(dirs: &[PathBuf]) -> Result<Vec<RowFile>, String> {
    let mut out = Vec::new();
    for (n, dir) in dirs.iter().enumerate() {
        let pack = u16::try_from(n).map_err(|_| "too many packs in one layer")?;
        let from = out.len();
        let mut todo = vec![(dir.clone(), String::new())];
        while let Some((d, within)) = todo.pop() {
            let read = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
            for e in read {
                let e = e.map_err(|e| format!("{}: {e}", d.display()))?;
                let name = e.file_name().to_string_lossy().into_owned();
                let kind = e.file_type().map_err(|e| format!("{}: {e}", d.display()))?;
                if kind.is_dir() {
                    if !(within.is_empty() && BUILDER_FOLDERS.contains(&name.as_str())) {
                        todo.push((e.path(), format!("{within}{name}/")));
                    }
                } else if name.ends_with(".toml")
                    && !(within.is_empty() && NOT_ROWS.contains(&name.as_str()))
                {
                    let m = e.metadata().map_err(|e| format!("{}: {e}", d.display()))?;
                    out.push(RowFile {
                        pack,
                        within: format!("{within}{name}"),
                        path: e.path(),
                        stamp: told(&m),
                    });
                }
            }
        }
        out[from..].sort_by(|a, b| a.within.cmp(&b.within));
    }
    Ok(out)
}

/// What tells a layer's files, read under `schema`, from any other's.
pub(crate) fn stamp(schema: &Schema, packs: &[String], files: &[RowFile]) -> u64 {
    let mut b = Vec::with_capacity(files.len() * 64);
    b.extend(schema.reads().as_bytes());
    for p in packs {
        b.extend(p.as_bytes());
        b.push(0);
    }
    for f in files {
        b.extend(f.pack.to_le_bytes());
        b.extend(f.within.as_bytes());
        b.push(0);
        for s in f.stamp {
            b.extend(s.to_le_bytes());
        }
    }
    // Two passes of the same hash from different starts: sixty-four bits of it.
    let mut t = Interned::default();
    t.intern(&b);
    b.push(1);
    t.intern(&b);
    let h = t.parts().2;
    u64::from(h[0]) << 32 | u64::from(h[1])
}

/// The rows of `files`, of the packs called `packs`; `snapshot` when they are a known world's,
/// each item whole. `far` is told of each that was read.
pub(crate) fn compile(
    schema: &Schema,
    packs: &[String],
    files: &[RowFile],
    snapshot: bool,
    far: &Far,
) -> Compiled {
    // Files in runs, each read with tables of its own, then the runs put together in order.
    let runs: Vec<Compiled> = files
        .par_chunks(256)
        .map(|run| {
            let mut c = Compiled::default();
            for p in packs {
                c.packs.intern(p.as_bytes());
            }
            for f in run {
                match std::fs::read_to_string(&f.path) {
                    Ok(text) => read_file(schema, f, &text, snapshot, &mut c),
                    Err(e) => {
                        c.problems.push(format!("{}: {e}", f.path.display()));
                        c.unread += 1;
                    }
                }
            }
            far.read(run.len());
            c
        })
        .collect();
    let mut runs = runs.into_iter();
    let mut out = runs.next().unwrap_or_default();
    for r in runs {
        out.absorb(&r);
    }
    out
}

impl Compiled {
    /// `other`'s rows after these.
    fn absorb(&mut self, other: &Self) {
        let packs = self.packs.absorb(&other.packs);
        let files = self.files.absorb(&other.files);
        let items = self.items.absorb(&other.items);
        let names = self.names.absorb(&other.names);
        let values = self.values.absorb(&other.values);
        let to = |v: u32| if v == NONE { NONE } else { values[v as usize] };
        let first = small(self.field_names.len());
        self.field_names
            .extend(other.field_names.iter().map(|n| names[*n as usize]));
        self.field_values
            .extend(other.field_values.iter().map(|v| to(*v)));
        self.rows.extend(other.rows.iter().map(|r| RowOf {
            item: items[r.item as usize],
            first: first + r.first,
            prov: to(r.prov),
            file: files[r.file as usize],
            pack: u16::try_from(packs[usize::from(r.pack)]).unwrap_or(u16::MAX),
            ..*r
        }));
        self.problems.extend(other.problems.iter().cloned());
        self.unread += other.unread;
    }

    fn item(&mut self, kind: u8, name: &str, buf: &mut Vec<u8>) -> u32 {
        buf.clear();
        buf.push(kind);
        buf.extend(name.as_bytes());
        self.items.intern(buf)
    }

    fn value(&mut self, v: &toml::Value, buf: &mut Vec<u8>) -> u32 {
        buf.clear();
        encode(v, buf);
        self.values.intern(buf)
    }
}

/// The lines of each `[[kind]]` header of a file, in order.
fn header_lines(text: &str) -> Vec<(&str, u32)> {
    text.lines()
        .zip(1..)
        .filter_map(|(line, n)| {
            let (kind, _) = line.trim().strip_prefix("[[")?.split_once("]]")?;
            Some((kind.trim(), n))
        })
        .collect()
}

/// The rows of one file, put after `out`'s.
fn read_file(schema: &Schema, f: &RowFile, text: &str, snapshot: bool, out: &mut Compiled) {
    let table: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            out.problems
                .push(format!("{}: {}", f.path.display(), e.message()));
            return;
        }
    };
    let file = out.files.intern(f.within.as_bytes());
    let headers = header_lines(text);
    let mut buf = Vec::new();
    let mut key = String::new();
    for (kind_name, value) in &table {
        let mut lines = headers.iter().filter(|(k, _)| k == kind_name).map(|h| h.1);
        let Some(rows) = value.as_array() else {
            out.problems.push(format!(
                "{}: {kind_name} isn't a table of rows ([[{kind_name}]])",
                f.path.display()
            ));
            continue;
        };
        for row in rows {
            let line = lines.next().unwrap_or(0);
            let Some(row) = row.as_table() else {
                out.problems.push(format!(
                    "{}:{line}: a [[{kind_name}]] row isn't a table",
                    f.path.display()
                ));
                continue;
            };
            let read = if kind_name == "remove" {
                removal(schema, f, file, line, row, out, &mut buf)
            } else {
                one(
                    schema, f, file, line, kind_name, row, snapshot, out, &mut buf, &mut key,
                )
            };
            if let Err(why) = read {
                out.problems
                    .push(format!("{}:{line}: {why}", f.path.display()));
            }
        }
    }
}

/// A `[[remove]]` row: one row for each item it takes away.
fn removal(
    schema: &Schema,
    f: &RowFile,
    file: u32,
    line: u32,
    row: &toml::Table,
    out: &mut Compiled,
    buf: &mut Vec<u8>,
) -> Result<(), String> {
    let one = row.get("item").into_iter();
    let many = row.get("items").and_then(toml::Value::as_array);
    let prov = row.get("prov").map_or(NONE, |p| out.value(p, buf));
    for text in many.into_iter().flatten().chain(one) {
        let text = text.as_str().ok_or("`items` must be a list of names")?;
        let name = schema.removal(text)?;
        let kind =
            kind_of(schema, &name).ok_or_else(|| format!("{text:?} isn't a valid item name"))?;
        let item = out.item(kind, &name, buf);
        out.rows.push(RowOf {
            item,
            first: small(out.field_names.len()),
            count: 0,
            prov,
            file,
            line,
            pack: f.pack,
            does: Does::Removes,
        });
    }
    Ok(())
}

/// The kind of the item called `name`, in its one form.
pub(crate) fn kind_of(schema: &Schema, name: &str) -> Option<u8> {
    let word = name.split(' ').next()?;
    let at = schema
        .kinds
        .iter()
        .position(|k| k.item.split(' ').next() == Some(word))?;
    u8::try_from(at).ok()
}

/// A row of `kind_name`.
#[allow(clippy::too_many_arguments)] // where the row is, what it says, and the two buffers reused
fn one(
    schema: &Schema,
    f: &RowFile,
    file: u32,
    line: u32,
    kind_name: &str,
    row: &toml::Table,
    snapshot: bool,
    out: &mut Compiled,
    buf: &mut Vec<u8>,
    key: &mut String,
) -> Result<(), String> {
    let kind = schema
        .kind(kind_name)
        .ok_or_else(|| format!("there's no kind of row called {kind_name}"))?;
    let name = schema.name(kind, row)?;
    let unset = match row.get("remove_fields") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .and_then(|a| a.iter().map(toml::Value::as_str).collect())
            .ok_or("`remove_fields` must be a list of names")?,
    };
    let item = out.item(kind, &name, buf);
    let first = small(out.field_names.len());
    let folds = &schema.kinds[usize::from(kind)].folds;
    let mut put = |out: &mut Compiled, name: &str, v: Option<&toml::Value>| {
        let n = out.names.intern(name.as_bytes());
        let v = v.map_or(NONE, |v| out.value(v, buf));
        out.field_names.push(n);
        out.field_values.push(v);
    };
    for (k, v) in row {
        match v {
            _ if matches!(k.as_str(), "prov" | "remove_fields") => {}
            toml::Value::Table(t) if folds.contains(k) => {
                for (sk, sv) in t {
                    key.clear();
                    key.push_str(k);
                    key.push('.');
                    key.push_str(sk);
                    put(out, key, Some(sv));
                }
            }
            _ => put(out, k, Some(v)),
        }
    }
    for name in unset {
        // A field a row both sets and unsets is set.
        let n = out.names.intern(name.as_bytes());
        if !out.field_names[first as usize..].contains(&n) {
            out.field_names.push(n);
            out.field_values.push(NONE);
        }
    }
    let prov = row.get("prov").map_or(NONE, |p| out.value(p, buf));
    out.rows.push(RowOf {
        item,
        first,
        count: small(out.field_names.len()) - first,
        prov,
        file,
        line,
        pack: f.pack,
        does: if snapshot {
            Does::Snapshot
        } else {
            Does::Edits
        },
    });
    Ok(())
}

/// The first bytes of a kept layer: what it is, and the form it is in.
const MAGIC: &[u8; 8] = b"annals\x00\x01";

impl Compiled {
    /// The layer as a file keeps it, under the stamp of what it was read from.
    pub(crate) fn to_bytes(&self, stamp: u64) -> Vec<u8> {
        let mut b = Vec::with_capacity(
            self.values.size() + self.items.size() + self.field_names.len() * 8 + (1 << 16),
        );
        b.extend(MAGIC);
        b.extend(stamp.to_le_bytes());
        for t in [
            &self.packs,
            &self.files,
            &self.items,
            &self.names,
            &self.values,
        ] {
            let (bytes, ends, hashes) = t.parts();
            put_bytes(&mut b, bytes);
            put_words(&mut b, ends.iter().copied(), ends.len());
            put_words(&mut b, hashes.iter().copied(), hashes.len());
        }
        let rows = self.rows.iter().flat_map(|r| {
            [
                r.item,
                r.first,
                r.count,
                r.prov,
                r.file,
                r.line,
                u32::from(r.pack) << 8 | r.does as u32,
            ]
        });
        put_words(&mut b, rows, self.rows.len() * 7);
        put_words(
            &mut b,
            self.field_names.iter().copied(),
            self.field_names.len(),
        );
        put_words(
            &mut b,
            self.field_values.iter().copied(),
            self.field_values.len(),
        );
        put_bytes(&mut b, self.problems.join("\n").as_bytes());
        b
    }

    /// The layer a file kept under `stamp`; `None` for another's, or one that doesn't read.
    pub(crate) fn from_bytes(b: &[u8], stamp: u64) -> Option<Self> {
        let rest = b.strip_prefix(MAGIC)?.strip_prefix(&stamp.to_le_bytes())?;
        let mut r = Kept(rest);
        let mut table = || Interned::of_parts(r.bytes()?.to_vec(), r.words()?, r.words()?);
        let (packs, files, items, names, values) =
            (table()?, table()?, table()?, table()?, table()?);
        let rows = r
            .words()?
            .as_chunks::<7>()
            .0
            .iter()
            .map(|w| {
                Some(RowOf {
                    item: w[0],
                    first: w[1],
                    count: w[2],
                    prov: w[3],
                    file: w[4],
                    line: w[5],
                    pack: u16::try_from(w[6] >> 8).ok()?,
                    does: match w[6] & 0xFF {
                        0 => Does::Snapshot,
                        1 => Does::Edits,
                        2 => Does::Removes,
                        _ => return None,
                    },
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let (field_names, field_values) = (r.words()?, r.words()?);
        let problems = std::str::from_utf8(r.bytes()?)
            .ok()?
            .lines()
            .map(str::to_owned)
            .collect();
        let sound = field_names.len() == field_values.len()
            && field_names.iter().all(|n| (*n as usize) < names.len())
            && field_values
                .iter()
                .all(|v| *v == NONE || (*v as usize) < values.len())
            && rows.iter().all(|r| {
                (r.item as usize) < items.len()
                    && (r.file as usize) < files.len()
                    && usize::from(r.pack) < packs.len()
                    && (r.prov == NONE || (r.prov as usize) < values.len())
                    && r.first as usize + r.count as usize <= field_names.len()
            });
        sound.then_some(Self {
            packs,
            files,
            items,
            names,
            values,
            rows,
            field_names,
            field_values,
            problems,
            unread: 0,
        })
    }
}

fn put_bytes(b: &mut Vec<u8>, bytes: &[u8]) {
    b.extend((bytes.len() as u64).to_le_bytes());
    b.extend(bytes);
}

fn put_words(b: &mut Vec<u8>, words: impl Iterator<Item = u32>, count: usize) {
    b.extend((count as u64 * 4).to_le_bytes());
    for w in words {
        b.extend(w.to_le_bytes());
    }
}

/// What is left to read of a kept layer.
struct Kept<'a>(&'a [u8]);

impl<'a> Kept<'a> {
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let (n, rest) = self.0.split_at_checked(8)?;
        let n = usize::try_from(u64::from_le_bytes(n.try_into().ok()?)).ok()?;
        let (b, rest) = rest.split_at_checked(n)?;
        self.0 = rest;
        Some(b)
    }

    fn words(&mut self) -> Option<Vec<u32>> {
        Some(
            self.bytes()?
                .as_chunks::<4>()
                .0
                .iter()
                .map(|w| u32::from_le_bytes(*w))
                .collect(),
        )
    }
}

/// The names of the packs whose folders are `dirs`.
pub(crate) fn pack_names(dirs: &[PathBuf]) -> Vec<String> {
    dirs.iter()
        .map(|d| {
            d.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect()
}

/// Some packs of one layer, whose rows are to be read.
#[derive(Clone, Debug)]
pub(crate) struct Packs {
    /// The layer, by its place.
    pub layer: usize,
    pub dirs: Vec<PathBuf>,
    /// They are a known world's, each item whole.
    pub known: bool,
    /// Where what is read of them is kept.
    pub cache: Option<PathBuf>,
}

/// Rows that are there, or the files they are to be read from.
#[derive(Debug)]
pub(crate) enum Found {
    /// What was kept, of the files as they are.
    Kept(Box<Compiled>),
    Files(Vec<RowFile>, u64),
}

impl Packs {
    /// Looks whether what is kept of the packs will do; and what tells their files, as they are,
    /// from any others.
    pub fn find(&self, schema: &Schema) -> Result<(Found, u64), String> {
        let files = list(&self.dirs)?;
        let stamp = stamp(schema, &pack_names(&self.dirs), &files);
        let kept = self.cache.as_ref().and_then(|p| std::fs::read(p).ok());
        let kept = kept.and_then(|b| Compiled::from_bytes(&b, stamp));
        let found = match kept {
            Some(c) => Found::Kept(Box::new(c)),
            None => Found::Files(files, stamp),
        };
        Ok((found, stamp))
    }

    /// The rows, from the files when nothing of them was kept, and kept from then on.
    pub fn read(&self, schema: &Schema, found: Found, far: &Far) -> Compiled {
        let (files, stamp) = match found {
            Found::Kept(c) => return *c,
            Found::Files(files, stamp) => (files, stamp),
        };
        let c = compile(schema, &pack_names(&self.dirs), &files, self.known, far);
        // What couldn't be read now may be the next time: nothing is kept without it.
        if let Some(p) = self.cache.as_ref().filter(|_| c.unread == 0) {
            // A cache that can't be written costs the next opening its time, nothing else.
            let part = p.with_extension("part");
            let written = std::fs::write(&part, c.to_bytes(stamp));
            if written.and_then(|()| std::fs::rename(&part, p)).is_err() {
                let _ = std::fs::remove_file(&part);
            }
        }
        c
    }

    /// The rows of each of `all`, what told their files ([`Packs::find`]), and how many of these
    /// had to be read. `far` is told of those.
    pub fn rows(
        schema: &Schema,
        all: &[Self],
        far: &Far,
    ) -> Result<(Vec<(Compiled, u64)>, usize), String> {
        let found = all.par_iter().map(|p| p.find(schema));
        let found = found.collect::<Result<Vec<_>, String>>()?;
        let (found, stamps): (Vec<Found>, Vec<u64>) = found.into_iter().unzip();
        let files = found.iter().map(|f| match f {
            Found::Kept(_) => 0,
            Found::Files(files, _) => files.len(),
        });
        far.expect(files.sum());
        let afresh = |f: &&Found| matches!(f, Found::Files(..));
        let afresh = found.iter().filter(afresh).count();
        let read = found.into_par_iter().zip(all);
        let rows: Vec<Compiled> = read.map(|(f, p)| p.read(schema, f, far)).collect();
        Ok((rows.into_iter().zip(stamps).collect(), afresh))
    }
}
