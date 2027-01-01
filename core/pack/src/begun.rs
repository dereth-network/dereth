//! A world that begins at a month of another: the link its world file has in place of packs of
//! its own.
//!
//! ```toml
//! # world.toml
//! format_version = 1
//! key = "my-dereth"
//! title = "My Dereth"
//! lineage = ["2003-07-first-update"]  # its own patches, over that month
//!
//! [from]
//! key = "empyrean-world"           # the other world's key
//! title = "Dereth"                 # what it is called, when it says
//! release = "v0.3.0"               # its release, when it was fetched as one
//! month = "2003-06-heart-of-woe"   # the last of its layers that is part of this world
//! world = "../dereth/world.toml"   # its file, for two worlds kept side by side; a relative path is
//!                                  # from this one
//! ```
//!
//! Most worlds don't say `world`: a world's folder is given to others as it is, and where the other
//! world is on one computer is nothing to them. That is kept outside it ([`crate::origins`]), and
//! looked up there when `world` isn't said, or isn't there ([`start`]).
//!
//! Every layer up to that month is read where it is, in the other world's folder, and never
//! written ([`crate::lineage::LayerDef::world`] says whose each is). The era, the base's date and
//! data files, and all else a world file says of its base are the other world's too
//! ([`crate::lineage::Lineage::base_file`]). A patch of its own that names no data files is played
//! on those of the layer below it.
//!
//! The other world may be put at another release meanwhile. This one is then read over that, and
//! says so ([`Begun::moved`]).

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Loc};
use crate::store::SourceStore;

/// The other world a world begins in, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begun {
    /// This world's file.
    pub at: PathBuf,
    /// The other world's file.
    pub world: PathBuf,
    /// The key it had.
    pub key: String,
    /// What it was called; its key when it didn't say.
    pub title: String,
    /// The release it was, when it was fetched as one.
    pub release: Option<String>,
    /// The last of its layers that is part of this world, by its id.
    pub month: String,
    /// The release it is now, when it was fetched as one.
    pub now: Option<String>,
}

/// The `[from]` of a world file, as it is written.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FromRow {
    /// The other world's file, absolute or from the folder of this one's, when it says.
    pub world: Option<PathBuf>,
    /// Its key.
    pub key: String,
    /// What it is called, when it says.
    pub title: Option<String>,
    /// Its release (`v0.3.0`), when it was fetched as one.
    pub release: Option<String>,
    /// The layer it begins at, by its id: `base` for the first.
    pub month: String,
}

/// What the text of a world file says of the world it begins in: `None` for a world that begins in
/// none, and for a text that doesn't read. Nothing else is looked at, so it says it too when that
/// world isn't there. One on another computer is none ([`local`]).
#[must_use]
pub fn from_of(text: &str) -> Option<FromRow> {
    #[derive(Deserialize)]
    struct Head {
        from: Option<FromRow>,
    }
    let from = toml::from_str::<Head>(text).ok()?.from;
    let on_this = |p: &PathBuf| local(Path::new(""), p).is_ok();
    from.filter(|f| f.world.as_ref().is_none_or(on_this))
}

/// What a world file says of the world it begins in ([`from_of`]), and where that one's file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub row: FromRow,
    /// `None` when nothing says where; whether it is there is another matter.
    pub world: Option<PathBuf>,
}

/// What the text `text` of the world file at `path` says of the world it begins in, and where that
/// one is; `None` as [`from_of`].
#[must_use]
pub fn start(store: &dyn SourceStore, path: &Path, text: &str) -> Option<Start> {
    let row = from_of(text)?;
    let world = find(store, path, text, &row).ok()?;
    Some(Start { row, world })
}

/// The file of the world that `row`, of the world file at `path` whose text is `text`, names: where
/// that says, when it is there; else where the user's computer has it ([`crate::origins`]), when it
/// is there. Of two that aren't, the one that is said.
fn find(
    store: &dyn SourceStore,
    path: &Path,
    text: &str,
    row: &FromRow,
) -> Result<Option<PathBuf>, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let said = row.world.as_ref().map(|w| local(dir, w)).transpose()?;
    let said = said.map(|w| plain(&w));
    let is = |w: &PathBuf| store.is_file(w) && !is_another(store, w, &row.key);
    if said.as_ref().is_some_and(is) {
        return Ok(said);
    }
    let own = toml::from_str::<Named>(text).ok().and_then(|n| n.key);
    let kept = store.origin(path, own.as_deref().unwrap_or_default(), &row.key);
    let there = kept.as_ref().is_some_and(is);
    Ok(if there { kept } else { said.or(kept) })
}

/// Whether the world file `world` is of another world than the one whose key is `key`: one that
/// doesn't read isn't known to be.
#[must_use]
pub fn is_another(store: &dyn SourceStore, world: &Path, key: &str) -> bool {
    let text = store.read_to_string(world).ok();
    let named = text.and_then(|t| toml::from_str::<Named>(&t).ok());
    named.is_some_and(|n| n.key.as_deref() != Some(key))
}

/// The path a world file writes as `written`, from the folder `dir`. One that names another computer
/// (`\\server\share`) or a device is refused: a world from a stranger would have this computer sign in
/// there as soon as it is looked at.
///
/// # Errors
/// Such a path, as a sentence.
pub fn local(dir: &Path, written: impl AsRef<Path>) -> Result<PathBuf, String> {
    let path = written.as_ref();
    let written = path.to_string_lossy();
    if written.starts_with(['/', '\\']) && written[1..].starts_with(['/', '\\']) {
        return Err(format!(
            "{written} is on another computer: a world names only folders on this one"
        ));
    }
    Ok(dir.join(path))
}

/// The file beside a fetched world's that says which release it is.
const FETCHED: &str = ".dereth-fetched.json";

#[derive(Deserialize)]
struct Fetched {
    release: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    key: Option<String>,
}

/// The release the world in the folder `root` was fetched as; `None` for one that wasn't.
#[must_use]
pub fn release_of(store: &dyn SourceStore, root: &Path) -> Option<String> {
    let text = store.read_to_string(&root.join(FETCHED)).ok()?;
    serde_json::from_str::<Fetched>(&text).ok()?.release
}

/// `path` without the folders it goes into and out of again: `a/b/../c` is `a/c`.
#[must_use]
pub fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        let back = part == Component::ParentDir;
        if back && matches!(out.components().next_back(), Some(Component::Normal(_))) {
            out.pop();
        } else if part != Component::CurDir {
            out.push(part);
        }
    }
    out
}

/// What somebody can do whose other world isn't where it was.
const FIND_IT: &str = "Open this world from Dereth Network, which looks for it, or add world = \
                       \"<path of its world.toml>\" under [from]";

impl Begun {
    /// What the `[from]` of the world file at `path` says, and which release is there now.
    pub(crate) fn of(
        store: &dyn SourceStore,
        path: &Path,
        text: &str,
        row: FromRow,
    ) -> Result<Self, Error> {
        let at = Loc::new(path, 0);
        let world = find(store, path, text, &row).map_err(|why| Error::source(&at, why))?;
        let title = row.title.unwrap_or_else(|| row.key.clone());
        let whose = format!("this world starts from {title}, {}", row.month);
        let Some(world) = world else {
            let what = "and nothing says where that is on this computer";
            return Err(Error::source(&at, format!("{whose}, {what}. {FIND_IT}")));
        };
        let folder = world.parent().unwrap_or(Path::new("."));
        let Ok(text) = store.read_to_string(&world) else {
            return Err(Error::source(
                &at,
                format!("{whose}, which isn't in {}. {FIND_IT}", folder.display()),
            ));
        };
        let there = toml::from_str::<Named>(&text).map_err(|e| Error::toml(&world, &text, &e))?;
        if there.key.as_deref() != Some(row.key.as_str()) {
            return Err(Error::source(
                &at,
                format!(
                    "{whose}, but another world is in {}. {FIND_IT}",
                    folder.display()
                ),
            ));
        }
        let now = release_of(store, folder);
        Ok(Self {
            at: path.to_path_buf(),
            world,
            key: row.key,
            title,
            release: row.release,
            month: row.month,
            now,
        })
    }

    /// That the other world is at another release than when this one was begun, in a sentence;
    /// `None` when it isn't, or doesn't say.
    #[must_use]
    pub fn moved(&self) -> Option<String> {
        let (was, now) = (self.release.as_ref()?, self.now.as_ref()?);
        (was != now).then(|| {
            format!(
                "This world was started from {} {was}, which is now {now}.",
                self.title
            )
        })
    }
}
