//! A world repository's words for the shared pack format, enough to read its lineage: the annals
//! take the rows' own words from the schema, so an item is whatever text names one there.

use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use dereth_pack::begun;
use dereth_pack::land;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use dereth_pack::symbol::{Numbering, SymbolKind};
use dereth_pack::Dialect;

use crate::own::MADE_FROM;

/// The dialect the annals read a world file in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repository;

/// What the dialect's symbols name: nothing, for the annals number nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unnamed {}

impl fmt::Display for Unnamed {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl SymbolKind for Unnamed {
    const KINDS: &'static [Self] = &[];

    fn kind_name(self) -> &'static str {
        match self {}
    }

    fn numbering(self) -> Numbering {
        match self {}
    }

    fn written_in_hex(self) -> bool {
        match self {}
    }
}

impl Dialect for Repository {
    const GAME: &'static str = dereth_pack::DEFAULT_GAME;
    const PRODUCT: &'static str = "Lyceum";
    const BUILD_COMMAND: &'static str = "empyrean-import world build";
    const ITEM_FORMS: &'static str = "<kind> <name>, such as weenie 654";
    const NAMES_LINEAGE: bool = true;
    const READS_RESTORES: bool = false;
    type Kind = Unnamed;
    /// An era's name: which there are is the server's to say.
    type Era = ();

    fn era(_: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn item(text: &str, _: &[&str]) -> Option<String> {
        let t = text.trim();
        (!t.is_empty()).then(|| t.to_owned())
    }
}

/// The layers of the world whose file is `world_toml`.
///
/// # Errors
/// A world file, patch or checkpoint that doesn't read.
pub fn lineage(world_toml: &Path) -> Result<Lineage, String> {
    Lineage::read_world_file::<Repository>(&DiskStore, world_toml).map_err(|e| e.to_string())
}

fn table(file: &Path) -> Option<toml::Table> {
    std::fs::read_to_string(file).ok()?.parse().ok()
}

/// Whose a world is, by the files beside it: what may be done with changes to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Whose {
    /// The person's own: it starts from a month of another, was copied from a release, or stands on
    /// land of its own. Changes are saved into it.
    Own,
    /// An official release as it was fetched. Other worlds may read their months from it, and the
    /// next release takes its place: changes are only sent for review.
    Release,
    /// Nothing says: a repository's checkout, for one. Whoever keeps it may merge changes into it.
    #[default]
    Unsaid,
}

/// Why changes aren't written into a release.
pub const RELEASE: &str = "This is an official release. Send your changes for review, or make a \
                           world of your own.";

/// Whose the world whose file is `world_toml` is.
#[must_use]
pub fn whose(world_toml: &Path) -> Whose {
    let root = world_toml.parent().unwrap_or(Path::new(""));
    let text = std::fs::read_to_string(world_toml).unwrap_or_default();
    let own = begun::from_of(&text).is_some()
        || root.join(MADE_FROM).is_file()
        || land::is_own(world_toml);
    if own {
        Whose::Own
    } else if begun::release_of(&DiskStore, root).is_some() {
        Whose::Release
    } else {
        Whose::Unsaid
    }
}

/// What a world says to whoever changes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Home {
    /// What it is known by ([`key`]).
    pub key: String,
    /// What it is called; nothing when it says no title.
    pub title: String,
    /// What a change of it is given under; `None` for a world that names no terms.
    pub license: Option<License>,
    /// The page where a change is handed in, if there is one.
    pub form: Option<String>,
    /// The place on Discord where one may be posted instead: an invitation, or a channel.
    pub discord: Option<String>,
    /// The commit its files are of, when they are checked out from a repository.
    pub commit: Option<String>,
    /// Whose it is.
    pub whose: Whose,
}

/// The terms a world is under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct License {
    /// Its short name: `AGPL-3.0`.
    pub id: String,
    /// Its name in a sentence: `the GNU Affero General Public License version 3`.
    pub name: String,
}

/// The file beside a world's that says where a change of it goes, and under what terms.
const HANDED_IN: &str = "contributing.toml";

/// How an address on Discord begins.
const DISCORD: [&str; 2] = ["https://discord.gg/", "https://discord.com/"];

/// Licenses by how their texts begin: each its first words, its short name and its name.
const LICENSES: [[&str; 3]; 3] = [
    [
        "gnu affero general public license version 3",
        "AGPL-3.0",
        "the GNU Affero General Public License version 3",
    ],
    [
        "gnu general public license version 3",
        "GPL-3.0",
        "the GNU General Public License version 3",
    ],
    ["mit license", "MIT", "the MIT License"],
];

/// What the world whose file is `world_toml` says to whoever changes it.
#[must_use]
pub fn home(world_toml: &Path) -> Home {
    let root = world_toml.parent().unwrap_or(Path::new(""));
    let said = table(&root.join(HANDED_IN)).unwrap_or_default();
    let text = |t: &toml::Table, k: &str| Some(t.get(k)?.as_str()?.trim().to_owned());
    let named = said.get("license").and_then(|l| {
        let l = l.as_table()?;
        Some(License {
            id: text(l, "id")?,
            name: text(l, "name")?,
        })
    });
    let world = table(world_toml).unwrap_or_default();
    Home {
        key: text(&world, "key").unwrap_or_default(),
        title: text(&world, "title").unwrap_or_default(),
        license: named.or_else(|| license(&root.join("LICENSE"))),
        form: text(&said, "form").filter(|f| f.starts_with("https://")),
        discord: text(&said, "discord").filter(|d| DISCORD.iter().any(|at| d.starts_with(at))),
        commit: commit(root),
        whose: whose(world_toml),
    }
}

/// The license whose text is in the file `path`.
fn license(path: &Path) -> Option<License> {
    let text = std::fs::read_to_string(path).ok()?;
    let start: Vec<&str> = text.split_whitespace().take(24).collect();
    let start = start.join(" ").to_lowercase();
    let known = LICENSES.iter().find(|l| start.starts_with(l[0]));
    let [_, id, name] = known.unwrap_or(&["", "", "the license in its LICENSE file"]);
    Some(License {
        id: (*id).to_owned(),
        name: (*name).to_owned(),
    })
}

/// The commit that is checked out in the repository whose files are in `root`.
fn commit(root: &Path) -> Option<String> {
    let read = |p: PathBuf| {
        let text = std::fs::read_to_string(p).ok()?;
        Some(text.trim().to_owned())
    };
    let is = |t: &String| t.len() >= 40 && t.bytes().all(|b| b.is_ascii_hexdigit());
    let mut own = root.join(".git");
    if own.is_file() {
        // One of several places a repository is checked out in: the file says where its own are.
        own = begun::local(root, read(own)?.strip_prefix("gitdir:")?.trim()).ok()?;
    }
    let head = read(own.join("HEAD"))?;
    let Some(name) = head.strip_prefix("ref:").map(str::trim) else {
        return Some(head).filter(is);
    };
    let shared =
        read(own.join("commondir")).map_or_else(|| Ok(own.clone()), |c| begun::local(&own, &c));
    let shared = shared.ok()?;
    let packed = || {
        let all = read(shared.join("packed-refs"))?;
        let mut lines = all.lines().filter_map(|l| l.split_once(' '));
        lines
            .find(|(_, n)| *n == name)
            .map(|(commit, _)| commit.to_owned())
    };
    let loose = [&own, &shared].into_iter().find_map(|d| read(d.join(name)));
    loose.or_else(packed).filter(is)
}

/// What the world whose file is `world_toml` is known by, wherever it is played or kept (`key`).
#[must_use]
pub fn key(world_toml: &Path) -> Option<String> {
    Some(table(world_toml)?.get("key")?.as_str()?.to_owned())
}

/// The classes the world whose file is `world_toml` gives things of its own (`[ids] classes`).
#[must_use]
pub fn own_classes(world_toml: &Path) -> Option<RangeInclusive<i64>> {
    let t = table(world_toml)?;
    match t.get("ids")?.get("classes")?.as_array()?.as_slice() {
        [a, b] => Some(a.as_integer()?..=b.as_integer()?),
        _ => None,
    }
}
