//! Where a person's pieces of work on a world are, in their folder for it: `work/<name>.toml` is
//! one, `work/<name>.at` says which folder of the world it is of, `work/<name>.writing` is there
//! while it is written into the world's files, and `got/<name>/` has the file it came in, when
//! someone else sent it. The pictures and models they name are in `art/`, each once.
//!
//! The folder goes by what the world is known as, and there may be more than one folder of the same
//! world: a copy kept aside, or one's own beside a release. A piece of work is of the one it was
//! begun in, and goes with that when it is moved ([`Whose`]).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::brought::Store;
use crate::repository::home;
use crate::writing::replace;

/// The file someone sent, in the folder of the piece of work it became.
const CAME: &str = "change.world-change.zip";

/// Beside it, when nobody sent it: it was made of the person's own copy of a world.
pub const OWN: &str = "from-my-copy";

/// The names of the pieces of work in `folder`, the one changed last first.
#[must_use]
pub fn names(folder: &Path) -> Vec<String> {
    let there = std::fs::read_dir(folder.join("work")).into_iter().flatten();
    let mut out: Vec<(SystemTime, String)> = there
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let name = name.strip_suffix(".toml")?.to_owned();
            let changed = e.metadata().and_then(|m| m.modified());
            Some((changed.unwrap_or(SystemTime::UNIX_EPOCH), name))
        })
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out.into_iter().map(|n| n.1).collect()
}

/// The names of the pieces of work in `folder` in the order in which one of them is opened: `last`,
/// the one that was open last, then the one changed last.
#[must_use]
pub fn in_turn(folder: &Path, last: &str) -> Vec<String> {
    let mut all = names(folder);
    if let Some(at) = all.iter().position(|n| n == last) {
        all[..=at].rotate_right(1);
    }
    all
}

/// The file of the piece of work `name` in `folder`.
#[must_use]
pub fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join("work").join(format!("{name}.toml"))
}

/// The file that the piece of work `name` in `folder` was sent in, when someone else sent it.
#[must_use]
pub fn came(folder: &Path, name: &str) -> PathBuf {
    folder.join("got").join(name).join(CAME)
}

/// Whether the change in the file at `came` was made of the person's own copy: nobody sent it.
#[must_use]
pub fn is_own(came: &Path) -> bool {
    came.with_file_name(OWN).is_file()
}

/// Where the pictures and models are kept that the pieces of work in `folder` name.
#[must_use]
pub fn art(folder: &Path) -> Store {
    Store::at(folder.join("art"))
}

/// The same for the piece of work in `file`: one of a person's folder, or one that lies anywhere, of
/// which they are in a folder beside it that is called as it is.
#[must_use]
pub fn art_of(file: &Path) -> Store {
    match file.parent().filter(|p| p.ends_with("work")) {
        Some(work) => art(work.parent().unwrap_or(Path::new("."))),
        None => art_beside(file),
    }
}

/// The folder beside `file` for what it alone names. One that is sent isn't called as the piece of
/// work it was made of, which may lie beside it and has its own there.
#[must_use]
pub fn art_beside(file: &Path) -> Store {
    if file.extension().is_none_or(|e| e == "toml") {
        return Store::at(file.with_extension("art"));
    }
    let mut name = file.as_os_str().to_os_string();
    name.push(".art");
    Store::at(name.into())
}

/// The note of the piece of work `name` in `folder` that is being written into the world's files.
#[must_use]
pub fn note(folder: &Path, name: &str) -> PathBuf {
    folder.join("work").join(format!("{name}.writing"))
}

/// The note of the piece of work `name` in `folder` that is being taken out of the world's files
/// again.
#[must_use]
pub fn undoing(folder: &Path, name: &str) -> PathBuf {
    folder.join("work").join(format!("{name}.undoing"))
}

/// The file that says which folder of the world the piece of work in `file` is of.
#[must_use]
pub fn place(file: &Path) -> PathBuf {
    file.with_extension("at")
}

/// Of which folder of a world a piece of work is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Of this one.
    Here,
    /// Of this one, which had this name then: it was moved, or that one is gone.
    Moved(PathBuf),
    /// Of another one, which is there still or may be again.
    Other(PathBuf),
}

/// Of which folder the piece of work in `file` is, for who works on the world in the folder `root`.
/// One that doesn't say is of this one.
#[must_use]
pub fn whose(file: &Path, root: &Path) -> Whose {
    let Ok(at) = std::fs::read_to_string(place(file)) else {
        return Whose::Here;
    };
    let at = PathBuf::from(at);
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if at == root || (real(&at).is_some() && real(&at) == real(root)) {
        return Whose::Here;
    }
    let key = |root: &Path| home(&root.join("world.toml")).key;
    if at.join("world.toml").is_file() {
        // Another world may have that folder by now.
        return match key(&at) == key(root) {
            true => Whose::Other(at),
            false => Whose::Moved(at),
        };
    }
    match may_come_back(&at) {
        true => Whose::Other(at),
        false => Whose::Moved(at),
    }
}

/// Whether the folder at `path`, which isn't there, may only be on a drive that isn't.
fn may_come_back(path: &Path) -> bool {
    let there = path.ancestors().skip(1).find(|p| p.is_dir());
    let Some(there) = there.filter(|p| !p.as_os_str().is_empty()) else {
        // Not even its drive is.
        return true;
    };
    let drives = ["/", "/mnt", "/media", "/run/media", "/Volumes"].map(Path::new);
    let of = there.parent().unwrap_or(there);
    drives.contains(&there) || [drives[2], drives[3]].contains(&of)
}

/// Says that the piece of work in `file` is of the world in the folder `root`.
///
/// # Errors
/// A file that can't be written.
pub fn is_of(file: &Path, root: &Path) -> Result<(), String> {
    replace(&place(file), root.to_string_lossy().as_bytes())
}

/// Where a person left off, in their `folder`: what was open, among other things.
#[must_use]
pub fn left(folder: &Path) -> PathBuf {
    folder.join("desk.json")
}

/// Whether a piece of work in `folder` is only partly in the files of the world in the folder
/// `root`, or partly taken out of them.
#[must_use]
pub fn halfway(folder: &Path, root: &Path) -> bool {
    let there = std::fs::read_dir(folder.join("work")).into_iter().flatten();
    let mut notes = there.flatten().map(|e| e.path()).filter(|p| {
        let ending = p.extension().and_then(|e| e.to_str());
        matches!(ending, Some("writing" | "undoing"))
    });
    notes.any(|note| !matches!(whose(&note, root), Whose::Other(_)))
}

/// The piece of work a person is at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Last {
    /// The file of their own; none when they have none that isn't in the world's files yet.
    pub own: Option<PathBuf>,
    /// They have one open that someone else sent, which is not theirs.
    pub sent: bool,
    /// The files of the others of their own, which aren't in the world's files either.
    pub others: Vec<PathBuf>,
}

/// The piece of work of their own that the person whose `folder` it is was at last in the world in
/// the folder `root`.
#[must_use]
pub fn last(folder: &Path, root: &Path) -> Last {
    let left = std::fs::read(left(folder)).ok();
    let left: Option<serde_json::Value> = left.and_then(|b| serde_json::from_slice(&b).ok());
    let last = left.as_ref().and_then(|l| l.get("piece")?.as_str());
    let mut out = Last::default();
    for name in in_turn(folder, last.unwrap_or_default()) {
        let file = file(folder, &name);
        // What is said there is in the world's files, or is on its way there; or it is of another
        // folder of the world.
        if note(folder, &name).exists() || matches!(whose(&file, root), Whose::Other(_)) {
            continue;
        }
        let came = came(folder, &name);
        let own = !came.is_file() || is_own(&came);
        match out.own {
            None if own => out.own = Some(file),
            Some(_) if own => out.others.push(file),
            None => out.sent = true,
            Some(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: which of a person's pieces of work they are at)
    use super::*;

    #[test]
    fn a_person_is_at_the_piece_of_their_own_that_was_open_last() {
        let dir = std::env::temp_dir().join(format!("lyceum-pieces-{}", std::process::id()));
        let put = |path: &Path, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let root = dir.join("world");
        assert_eq!(last(&dir, &root), Last::default(), "nothing is there");
        for name in ["one", "two", "theirs", "mine-again", "in-the-world"] {
            put(&file(&dir, name), "format = 1\n");
        }
        for name in ["theirs", "mine-again"] {
            put(&came(&dir, name), "");
        }
        put(&came(&dir, "mine-again").with_file_name(OWN), "");
        put(&note(&dir, "in-the-world"), "");
        let open = |name: &str| {
            put(&left(&dir), &format!("{{\"piece\": \"{name}\"}}"));
            last(&dir, &root)
        };
        let own = |name: &str| Some(file(&dir, name));
        for name in ["one", "two", "mine-again"] {
            let there = open(name);
            assert_eq!((there.own, there.sent), (own(name), false));
            // The others of their own are told of, which are three with one that was made again.
            assert_eq!(there.others.len(), 2, "{:?}", there.others);
        }
        // One that someone sent is passed over, and told of.
        let there = open("theirs");
        assert!(there.sent);
        assert!(there.own.is_some_and(|f| f != file(&dir, "theirs")));
        // So is one that is in the world's files already.
        assert_ne!(open("in-the-world").own, own("in-the-world"));
        // One of another folder of the world, which is there, is no piece of work of this one.
        let other = dir.join("other");
        put(&other.join("world.toml"), "");
        is_of(&file(&dir, "one"), &other).unwrap();
        let there = open("one");
        assert!(there.own.is_some_and(|f| f != file(&dir, "one")));
        assert_eq!(there.others.len(), 1, "{:?}", there.others);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_piece_of_work_is_of_the_folder_it_was_begun_in_and_goes_with_it() {
        let dir = std::env::temp_dir().join(format!("lyceum-whose-{}", std::process::id()));
        let world = |name: &str, key: &str| {
            let root = dir.join(name);
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("world.toml"), format!("key = \"{key}\"\n")).unwrap();
            root
        };
        let (one, copy) = (world("one", "a"), world("copy", "a"));
        let piece = file(&dir, "piece");
        assert_eq!(whose(&piece, &one), Whose::Here, "it doesn't say");
        is_of(&piece, &one).unwrap();
        assert_eq!(whose(&piece, &one), Whose::Here);
        assert_eq!(whose(&piece, &copy), Whose::Other(one.clone()));
        // The folder is another world's by now, or has another name.
        world("one", "b");
        assert_eq!(whose(&piece, &copy), Whose::Moved(one.clone()));
        std::fs::rename(&one, dir.join("two")).unwrap();
        assert_eq!(whose(&piece, &copy), Whose::Moved(one));
        // One on a drive that isn't there may come back.
        let away = Path::new("/media/no-such-drive/world");
        is_of(&piece, away).unwrap();
        assert_eq!(whose(&piece, &copy), Whose::Other(away.to_owned()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
