//! What a pack brings besides its rows: records of its own for the game's data files, as text in its
//! `records/`, and what they are made from, a picture or a model, in its `art/`.
//!
//! Nothing here knows what such a file means. A change of one says the whole file, before and
//! after: a person makes one thing in one file, so what is taken back, and what another program has
//! changed meanwhile, is told apart by thing.
//!
//! A picture is too large to be said in a change. It says the picture's SHA-256, by which the bytes
//! are kept beside the person's work ([`Store`]); they never change, so nothing is lost by taking
//! back a change that names them.
//!
//! A record has a number. It is given when the record is made, and the change that makes it says it
//! ([`Numbers`]): what else names the record names it by that.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use dereth_pack::borrowed::Borrowed;
use sha2::{Digest as _, Sha256};

use crate::draft::{Draft, Hand, Refused, View};
use crate::rows::is_plain_name;
use crate::store::{layer_place, Annals};

/// The folders of a pack that hold what it brings.
pub const RECORDS: &str = "records";
pub const ART: &str = "art";

/// How large a file of [`ART`] may be.
pub const LARGEST: u64 = 32 << 20;

/// Where a file that a pack brings is: the pack, by its place, and the file's path in it, its parts
/// joined by `/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub layer: u16,
    pub pack: u16,
    pub path: String,
}

/// What such a file says.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Says {
    Text(String),
    /// The bytes with this SHA-256, in hexadecimal.
    Bytes(String),
}

/// The numbers records have, by what kind of record they are and what they are called.
pub type Numbers = BTreeMap<String, BTreeMap<String, u32>>;

/// Where what the world borrows from another month is, by what it is called.
pub type Borrows = BTreeMap<String, Borrowed>;

/// What a draft makes of a file: what it says, or that there is none, the numbers of what is in
/// it, and where what it borrows is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brought {
    pub says: Option<Says>,
    pub numbers: Numbers,
    pub borrowed: Borrows,
}

/// The SHA-256 of `bytes`, in hexadecimal.
#[must_use]
pub fn digest(bytes: &[u8]) -> String {
    let all = Sha256::digest(bytes);
    all.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `text` is what [`digest`] gives.
#[must_use]
pub fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `path`, when it is one of a file a pack can bring.
///
/// # Errors
/// Anything else, as a sentence: a change may be a stranger's.
pub fn path_of(path: &str) -> Result<&str, String> {
    let ends = |all: &[&str]| all.iter().any(|e| path.ends_with(e));
    let (folder, name) = path.split_once('/').unwrap_or_default();
    let known = match folder {
        // The rows of a pack are read from this folder alone, not from those in it.
        RECORDS => ends(&[".toml"]) && !name.contains('/'),
        ART => ends(&[".png", ".glb"]),
        _ => false,
    };
    match known && name.split('/').all(is_plain_name) {
        true => Ok(path),
        false => Err(format!("{path} isn't a file a pack can add")),
    }
}

/// The bytes that changes name, kept in one folder by their SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store(PathBuf);

impl Store {
    #[must_use]
    pub fn at(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// Where the bytes with the SHA-256 `sha256` are, when they are kept.
    #[must_use]
    pub fn path(&self, sha256: &str) -> PathBuf {
        self.0.join(sha256)
    }

    /// Keeps `bytes`; what they are named by.
    ///
    /// # Errors
    /// More than anybody may add, or a disk that doesn't take them.
    pub fn keep(&self, bytes: &[u8]) -> Result<String, String> {
        if bytes.len() as u64 > LARGEST {
            return Err(format!("it's larger than {} MB", LARGEST >> 20));
        }
        let name = digest(bytes);
        if self.read(&name).is_err() {
            crate::writing::replace(&self.path(&name), bytes)?;
        }
        Ok(name)
    }

    /// The bytes with the SHA-256 `sha256`.
    ///
    /// # Errors
    /// They aren't kept here, or what is there are others.
    pub fn read(&self, sha256: &str) -> Result<Vec<u8>, String> {
        if !is_digest(sha256) {
            return Err(format!("{sha256} isn't a SHA-256"));
        }
        let path = self.path(sha256);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        match digest(&bytes) == sha256 {
            true => Ok(bytes),
            false => Err(format!("{} is damaged", path.display())),
        }
    }
}

/// The files the pack in the folder `dir` brings, each by its path in it.
pub(crate) fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.join(RECORDS), dir.join(ART)];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push(path);
                continue;
            }
            let within = path.strip_prefix(dir).ok().map(Path::components);
            let parts = within.into_iter().flatten().filter_map(|c| match c {
                Component::Normal(name) => name.to_str(),
                _ => None,
            });
            let name = parts.collect::<Vec<_>>().join("/");
            if path_of(&name).is_ok() {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// What the file `path` of the pack in the folder `dir` says; `None` when there is none.
pub(crate) fn read(dir: &Path, path: &str) -> Result<Option<Says>, String> {
    let file = dir.join(path_of(path)?);
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    if !path.starts_with(RECORDS) {
        return Ok(Some(Says::Bytes(digest(&bytes))));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{} isn't text", file.display()))?;
    Ok(Some(Says::Text(text)))
}

/// The numbers the lockfile at `path` gives. One that isn't there gives none, nor does one that
/// can't be read: whoever writes in it says so.
pub(crate) fn numbers(path: &Path) -> Numbers {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: toml::Table = text.parse().unwrap_or_default();
    let of = |v: toml::Value| {
        let toml::Value::Table(all) = v else {
            return None;
        };
        let number = |(name, n): (String, toml::Value)| {
            let n = u32::try_from(n.as_integer()?).ok()?;
            Some((name, n))
        };
        Some(all.into_iter().filter_map(number).collect())
    };
    let kinds = all.into_iter();
    kinds.filter_map(|(k, v)| Some((k, of(v)?))).collect()
}

impl Annals {
    /// The files the world's own packs bring, by where they are. What other worlds bring that this
    /// one begins in is among them.
    pub fn brought(&self) -> impl Iterator<Item = &Place> + '_ {
        self.brought.iter()
    }
}

impl View<'_> {
    /// What the file at `place`, which a pack brings, says with the draft in; `None` when there is
    /// none.
    ///
    /// # Errors
    /// A file that can't be read.
    pub fn brought(&self, place: &Place) -> Result<Option<Says>, String> {
        match self.draft.brought.get(place) {
            Some(b) => Ok(b.says.clone()),
            None if self.annals.brought.contains(place) => {
                read(&self.pack(place.pack).dir, &place.path)
            }
            None => Ok(None),
        }
    }

    /// The numbers records have with the draft in: those of the world's lockfile, and those the
    /// draft gives.
    #[must_use]
    pub fn numbers(&self) -> Numbers {
        let mut out = self.annals.numbers.clone();
        for b in self.draft.brought.values() {
            for (kind, all) in &b.numbers {
                let of = out.entry(kind.clone()).or_default();
                of.extend(all.iter().map(|(name, n)| (name.clone(), *n)));
            }
        }
        out
    }

    /// Where what the draft borrows from other months is. What the world's lockfile says of others
    /// isn't among it.
    #[must_use]
    pub fn borrowed(&self) -> Borrows {
        let all = self.draft.brought.values().flat_map(|b| &b.borrowed);
        all.map(|(name, at)| (name.clone(), at.clone())).collect()
    }

    /// The packs of which the draft changes files, by their layers and numbers: each with all its
    /// files as they are then, by their paths. Bytes that aren't in the world yet are in `store`;
    /// those that aren't there either are left out.
    #[must_use]
    pub fn anew(&self, store: Option<&Store>) -> Vec<(u16, u16, BTreeMap<String, Vec<u8>>)> {
        let touched: BTreeSet<(u16, u16)> = self
            .draft
            .brought
            .keys()
            .map(|p| (p.layer, p.pack))
            .collect();
        let places = self.places(usize::MAX);
        let bytes = |p: &Place| match self.draft.brought.get(p).map(|b| &b.says) {
            None => std::fs::read(self.pack(p.pack).dir.join(&p.path)).ok(),
            Some(Some(Says::Text(text))) => Some(text.clone().into_bytes()),
            Some(Some(Says::Bytes(sha256))) => store?.read(sha256).ok(),
            Some(None) => None,
        };
        let all = touched.into_iter().map(|(layer, pack)| {
            let own = places.iter().filter(|p| (p.layer, p.pack) == (layer, pack));
            let files = own.filter_map(|p| Some((p.path.clone(), bytes(p)?)));
            (layer, pack, files.collect())
        });
        all.collect()
    }

    /// Where the files are that packs bring, up to layer `at`, with the draft in.
    #[must_use]
    pub fn places(&self, at: usize) -> BTreeSet<Place> {
        let changed = &self.draft.brought;
        let gone = |p: &Place| changed.get(p).is_some_and(|b| b.says.is_none());
        let mine = changed.keys();
        let all = self.annals.brought.iter().chain(mine);
        all.filter(|p| usize::from(p.layer) <= at && !gone(p))
            .cloned()
            .collect()
    }
}

impl Draft {
    /// The file `path` that the pack at `hand` brings, else the last of layer `at` that people
    /// write in, reads `now` from here on, and what is in it has the `numbers`. It must say `was`
    /// before, unless it is so already.
    ///
    /// # Errors
    /// A path no pack brings, or a file that says something else.
    pub(crate) fn set_file(
        &mut self,
        annals: &Annals,
        at: usize,
        (path, was): (&str, Option<&Says>),
        mut now: Brought,
        hand: Hand,
    ) -> Result<(), Refused> {
        let path = path_of(path)?.to_owned();
        self.step("a file", |d| {
            let view = View { annals, draft: d };
            let pack = match hand.pack.or_else(|| view.last_home(at)) {
                Some(p) => p,
                None if now.says.is_none() => return Ok(()),
                None => d.new_pack(annals, at)?,
            };
            let layer = layer_place(at);
            let place = Place { layer, pack, path };
            let view = View { annals, draft: d };
            let there = view.brought(&place)?;
            if there == now.says {
                return Ok(());
            }
            if there.as_ref() != was {
                let path = &place.path;
                return Err(match there {
                    Some(_) => format!("{path} was changed by something else"),
                    None => format!("{path} was removed by something else"),
                });
            }
            // What was given a number keeps it, however often its file is changed.
            let had = d.brought.get(&place);
            for (name, at) in had.into_iter().flat_map(|b| &b.borrowed) {
                let of = now.borrowed.entry(name.clone());
                of.or_insert_with(|| at.clone());
            }
            for (kind, all) in had.into_iter().flat_map(|b| &b.numbers) {
                let of = now.numbers.entry(kind.clone()).or_default();
                for (name, n) in all {
                    of.entry(name.clone()).or_insert(*n);
                }
            }
            d.bring_file(place, now);
            Ok(())
        })
    }
}
