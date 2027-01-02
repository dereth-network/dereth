//! The land that a world's own updates change, which is edited by another program: which landblocks
//! there are, and whether that program saved since. What is done to them is none of the annals'.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

use crate::store::Annals;
use crate::writing::now;

/// The folder of a pack that says how land is changed, and the one in it with a file for each
/// landblock, by its number.
const EDITS: &str = "edits";
const LANDBLOCKS: &str = "landblocks";

/// A landblock that one of the world's own updates changes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Landblock {
    pub block: u16,
    /// What the dungeon is called that the update builds there, when it builds one.
    pub dungeon: Option<String>,
}

/// The files in the folder `dir` and in those in it, in order.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                _ => out.push(e.path()),
            }
        }
    }
    out.sort();
    out
}

impl Annals {
    /// The folders of the packs that are the world's own.
    fn own_packs(&self) -> impl Iterator<Item = &Path> {
        let own = |p: &&crate::store::Pack| !self.layers[p.layer].others;
        self.packs.iter().filter(own).map(|p| p.dir.as_path())
    }

    /// What tells the land of the world's own updates as it is saved now from any other.
    #[must_use]
    pub fn land(&self) -> u64 {
        let mut out = DefaultHasher::new();
        for dir in self.own_packs() {
            for file in files(&dir.join(EDITS)) {
                (now(&file), file).hash(&mut out);
            }
        }
        out.finish()
    }

    /// What tells what the world's own updates consist of, their rows and the artwork they bring,
    /// from others, when that isn't what was read any more: another program moved a placement, say,
    /// or added a pack.
    #[must_use]
    pub fn outgrown(&self) -> Option<u64> {
        let own = self.layers.iter().filter(|l| !l.others);
        let own: Vec<&Path> = own.map(|l| l.dir.as_path()).collect();
        let is_own = |path: &Path| own.iter().any(|dir| path.starts_with(dir));
        let mut same = true;
        let mut out = DefaultHasher::new();
        let headers = self.stood.headers.iter();
        for (path, was) in headers.filter(|(path, _)| is_own(path)) {
            let now = now(path);
            same &= now == *was;
            now.hash(&mut out);
        }
        let rows = self.stood.rows.iter();
        for (dirs, was) in rows.filter(|(dirs, _)| dirs.iter().all(|d| is_own(d))) {
            let now = self.rows(dirs);
            same &= now == Some(*was);
            now.hash(&mut out);
        }
        for (dir, was) in self.stood.brought.iter().filter(|(dir, _)| is_own(dir)) {
            let now = crate::brought::files(dir);
            same &= now == *was;
            now.hash(&mut out);
        }
        (!same).then(|| out.finish())
    }

    /// The landblocks that the update at `layer` changes, as it is saved now; none of another
    /// world's. It reads each one's file.
    #[must_use]
    pub fn landblocks(&self, layer: usize) -> Vec<Landblock> {
        let Some(l) = self.layers.get(layer).filter(|l| !l.others) else {
            return Vec::new();
        };
        let mut out: Vec<Landblock> = Vec::new();
        for pack in &self.packs[l.packs.clone()] {
            for file in files(&pack.dir.join(EDITS).join(LANDBLOCKS)) {
                if let Some(one) = landblock(&file) {
                    match out.iter_mut().find(|o| o.block == one.block) {
                        Some(had) => had.dungeon = one.dungeon.or(had.dungeon.take()),
                        None => out.push(one),
                    }
                }
            }
        }
        out.sort();
        out
    }
}

/// The landblock that `file` is of. One that doesn't read counts too: who makes the land says why.
fn landblock(file: &Path) -> Option<Landblock> {
    let name = file.file_stem()?.to_str().filter(|n| n.len() == 4)?;
    let is_toml = file.extension().is_some_and(|e| e == "toml");
    let block = u16::from_str_radix(name, 16).ok().filter(|_| is_toml)?;
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let all: toml::Table = text.parse().unwrap_or_default();
    let dungeon = all.get("dungeon").and_then(|d| d.get("name")?.as_str());
    Some(Landblock {
        block,
        dungeon: dungeon.map(str::to_owned),
    })
}
