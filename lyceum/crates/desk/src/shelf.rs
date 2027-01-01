//! The pieces of work a person has on one world. Each is changes of its own, sent for itself: one
//! can wait for its answer while the next is begun.
//!
//! In the person's folder for the world, `work/<name>.toml` is a piece of work, `sent/<name>/` the
//! files made of it to be sent, and `done/` what is over: written into the world, or put away. A
//! window has one piece of work open, and no other window opens that one meanwhile.
//!
//! A change someone else sent, for the person who keeps the world, is a piece of work as well, told
//! from their own by `got/<name>/`: there is the file as it came, and the answer that is made to
//! it. The answers to what they sent themselves are kept beside that in `sent/<name>/`.
//!
//! `work/<name>.writing` is there while a piece is written into the world's files, and until it is
//! put away: one that was written is never opened again to be done a second time (`settle`).
//!
//! A piece is of the folder of the world it was begun in (`work/<name>.at`): in a copy of that one
//! it is told of, and opened only when the person says that it is to be of the copy from then on.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lyceum_annals::brought::Store;
use lyceum_annals::change::{new_id, About};
use lyceum_annals::merges;
use lyceum_annals::pieces::{self, came, file, is_own, names, place, whose, Whose, OWN};
use lyceum_annals::tell::count;
use lyceum_annals::writing::{forget, replace, resume, Ended};
use lyceum_annals::{parcel, Annals, Answer, Change};

use crate::world::World;

/// How the name of an answer's file ends.
const ANSWER: &str = ".world-answer.zip";

/// Which piece of work a window opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Which {
    /// The one that was open last, else the one that was changed last, else a new one.
    #[default]
    Last,
    /// A new one.
    New,
    /// The one with this name.
    This(String),
    /// The same, which is of this folder of the world from now on, whichever it was of.
    Here(String),
    /// The one that had this name when it was put away, to be gone on with.
    Back(String),
}

/// A piece of work, as far as a list of them tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Piece {
    /// What its file is called, without the ending.
    pub name: String,
    /// What the person calls it; nothing when they never said.
    pub title: String,
    /// How many changes it has.
    pub changes: usize,
    /// The months they are done in, by their ids, in order.
    pub months: Vec<String>,
    /// Someone else sent it.
    pub received: bool,
    /// The other folder of the world it is of, when it isn't of this one.
    pub other: Option<PathBuf>,
}

impl Piece {
    /// The piece `name` whose file says `change`, `received` from someone else or not.
    fn of(name: &str, change: &Change, received: bool) -> Self {
        let acts = change.work.get("act").and_then(toml::Value::as_array);
        let acts = acts.map_or(&[][..], Vec::as_slice);
        let month = |a: &toml::Value| Some(a.get("month")?.as_str()?.to_owned());
        let mut months: Vec<String> = acts.iter().filter_map(month).collect();
        months.sort();
        months.dedup();
        Self {
            name: name.to_owned(),
            title: change.about.title.trim().to_owned(),
            changes: acts.len(),
            months,
            received,
            other: None,
        }
    }

    /// What it is called in a list: its title, or what is in it.
    #[must_use]
    pub fn words(&self, world: &World) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        let changes = count(self.changes, "change");
        match &self.months[..] {
            [] => changes,
            [one] => {
                let at = world.annals.layer(one).and_then(|at| world.months.get(at));
                format!("{changes} in {}", at.map_or(one, |m| &m.name))
            }
            more => format!("{changes} in {}", count(more.len(), "month")),
        }
    }
}

/// What the piece of work `name` in `folder` says.
fn read(folder: &Path, name: &str) -> Result<Change, String> {
    read_at(&file(folder, name))
}

fn read_at(path: &Path) -> Result<Change, String> {
    let said = |e: String| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| said(e.to_string()))?;
    Change::of_text(&text).map_err(said)
}

/// Every piece of work in the person's `folder`, the one changed last first, for who works on the
/// world in the folder `root`.
#[must_use]
pub fn all(folder: &Path, root: &Path) -> Vec<Piece> {
    let there = names(folder).into_iter();
    there
        .map(|name| {
            let received = is_received(folder, &name);
            let other = match whose(&file(folder, &name), root) {
                Whose::Other(at) => Some(at),
                _ => None,
            };
            let piece = match read(folder, &name) {
                Ok(change) => Piece::of(&name, &change, received),
                // One that can't be read is there all the same, and says why when it is opened.
                Err(_) => Piece {
                    title: name.clone(),
                    name,
                    received,
                    ..Piece::default()
                },
            };
            Piece { other, ..piece }
        })
        .collect()
}

/// Whether someone else sent the piece of work `name` in `folder`.
fn is_received(folder: &Path, name: &str) -> bool {
    let file = came(folder, name);
    file.is_file() && !is_own(&file)
}

/// Whether the piece of work `name` in `folder` is one of the world in the folder `root`.
fn is_here(folder: &Path, name: &str, root: &Path) -> bool {
    !matches!(whose(&file(folder, name), root), Whose::Other(_))
}

/// How much of a piece of work a world has by now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Landed {
    /// How many of the things it changes the world says as it left them,
    pub things: usize,
    /// of so many.
    pub of: usize,
}

impl Landed {
    /// Whether the world has all of it.
    #[must_use]
    pub fn is_all(self) -> bool {
        self.of > 0 && self.things == self.of
    }
}

/// How much the world of `annals` has by now of the pieces of work in the person's `folder`, by
/// their names: of those that were sent and are still as they were then.
#[must_use]
pub fn landed(folder: &Path, annals: &Annals) -> BTreeMap<String, Landed> {
    let of = |name: String| {
        let now = read(folder, &name).ok()?;
        let (_, sent) = sent(&sends(folder, &name), &now.about)?;
        let (things, of) = sent.landed(annals);
        // What was done since is in no file but its own.
        (sent.work == now.work).then_some((name, Landed { things, of }))
    };
    let names = names(folder).into_iter();
    let here = names.filter(|name| is_here(folder, name, annals.root()));
    here.filter_map(of).collect()
}

/// The file last made to be sent of the piece of work that is `about` now, when it is still in
/// `folder`, and what it says.
pub(crate) fn sent(folder: &Path, about: &About) -> Option<(PathBuf, Change)> {
    if about.revision == 0 {
        return None;
    }
    let path = folder.join(about.file_name());
    let made = Change::read(&std::fs::read(&path).ok()?).ok()?;
    let same = (&made.about.id, made.about.revision) == (&about.id, about.revision);
    same.then_some((path, made))
}

// ---- what comes from others ----------------------------------------------------------------------

/// What a file is that someone sent.
#[derive(Debug, Default)]
pub(crate) struct Arrived {
    /// The piece of work it is, or is about, to be opened; none for the answer to one that isn't
    /// here any more.
    pub piece: Option<String>,
    /// What it says, when it is an answer.
    pub answer: Option<Answer>,
}

/// Takes the file at `path`, which someone sent, into the person's `folder`: a change becomes a
/// piece of work, unless it is one there already, and an answer goes beside what it answers.
///
/// # Errors
/// What is neither, or can't be read or kept, as a sentence.
pub(crate) fn arrive(folder: &Path, root: &Path, path: &Path) -> Result<Arrived, String> {
    let bytes = parcel::bytes(path)?;
    if Answer::is_in(&bytes) {
        let answer = Answer::read(&bytes)?;
        let piece = answered(folder, &answer);
        if let Some(name) = &piece {
            replace(&sends(folder, name).join(answer.file_name()), &bytes)?;
        }
        return Ok(Arrived {
            piece: piece.filter(|name| file(folder, name).is_file()),
            answer: Some(answer),
        });
    }
    let change = Change::read(&bytes)?;
    let acts = change.work.get("act").and_then(toml::Value::as_array);
    if acts.is_none_or(Vec::is_empty) {
        return Err("it contains no changes".to_owned());
    }
    let there = inside(&folder.join("got")).into_iter().find(|name| {
        let same = std::fs::read(came(folder, name)).is_ok_and(|b| b == bytes);
        same && file(folder, name).is_file() && is_here(folder, name, root)
    });
    // Never what it calls itself: that may be anything.
    let name = there.map_or_else(|| received(folder, new_id(), change, &bytes), Ok)?;
    Ok(Arrived {
        piece: Some(name),
        answer: None,
    })
}

/// Takes the `change` that was made of a person's own copy of the world into their `folder`, as
/// [`arrive`] does; one made of the same before is the same piece of work.
///
/// # Errors
/// As [`arrive`].
pub(crate) fn brought(folder: &Path, root: &Path, change: &Change) -> Result<Arrived, String> {
    let there = inside(&folder.join("got")).into_iter().find(|name| {
        let before = || Change::read(&std::fs::read(came(folder, name)).ok()?).ok();
        let there = file(folder, name).is_file() && is_here(folder, name, root);
        there && before().is_some_and(|b| b.work == change.work)
    });
    let make = || {
        let name = new_id();
        replace(&came(folder, &name).with_file_name(OWN), b"")?;
        received(folder, name, change.clone(), &change.file()?)
    };
    let name = there.map_or_else(make, Ok)?;
    Ok(Arrived {
        piece: Some(name),
        answer: None,
    })
}

/// `change`, whose file is `bytes`, as the new piece of work `name` in the person's `folder`.
fn received(folder: &Path, name: String, change: Change, bytes: &[u8]) -> Result<String, String> {
    change.carried.keep(&pieces::art(folder))?;
    replace(&came(folder, &name), bytes)?;
    replace(&file(folder, &name), change.received().text().as_bytes())?;
    Ok(name)
}

/// The person's own piece of work that `answer` is about, by its name: one they go on with, else
/// one that is over.
fn answered(folder: &Path, answer: &Answer) -> Option<String> {
    let id = answer.about.id.as_str();
    let own = |name: &String| {
        !came(folder, name).is_file() && read(folder, name).is_ok_and(|c| c.about.id == id)
    };
    // What is over has the name it had, which is what it was sent under.
    let over = || inside(&folder.join("sent")).into_iter().find(|n| n == id);
    let mut names = names(folder).into_iter();
    names.find(own).or_else(over).filter(|_| !id.is_empty())
}

/// The last answer there is in `folder` to the piece of work called `name` that is `about` now:
/// that to the newest revision.
pub(crate) fn answer_to(folder: &Path, name: &str, about: &About) -> Option<Answer> {
    let there = std::fs::read_dir(sends(folder, name)).into_iter().flatten();
    let paths = there.flatten().map(|e| e.path());
    let answers = paths.filter(|p| p.to_string_lossy().ends_with(ANSWER));
    let read = |p: PathBuf| Answer::read(&parcel::bytes(&p).ok()?).ok();
    let own = answers.filter_map(read).filter(|a| a.about.id == about.id);
    own.max_by_key(|a| a.about.revision)
}

/// What became of the change that is `about` each time it came before to the person whose `folder`
/// it is, the first first: the piece of work with what they said of it, open still or over. `own`
/// is the one it became this time. What revision this one says it is hides none of them.
pub(crate) fn before(folder: &Path, own: &str, about: &About) -> Vec<Change> {
    let there = ["work", "done"].map(|of| std::fs::read_dir(folder.join(of)));
    let there = there.into_iter().flatten().flatten().flatten();
    let read = |e: std::fs::DirEntry| {
        let name = e.file_name().to_string_lossy().into_owned();
        // One that is over is called what it was, and by its name at the end.
        if !name.strip_suffix(".toml")?.ends_with(own) {
            let text = std::fs::read_to_string(e.path()).ok()?;
            // Most are something else, which is seen without reading them.
            let change = text
                .contains(&about.id)
                .then(|| Change::of_text(&text).ok());
            let changed = e.metadata().and_then(|m| m.modified());
            return Some((changed.unwrap_or(SystemTime::UNIX_EPOCH), change??));
        }
        None
    };
    let same = |c: &Change| c.about.id == about.id;
    let said = |c: &Change| c.each().iter().any(|a| !a.verdicts.is_empty());
    if about.id.is_empty() {
        return Vec::new();
    }
    let all = there.filter_map(read);
    let mut all: Vec<_> = all.filter(|(_, c)| same(c) && said(c)).collect();
    all.sort_by_key(|(changed, c)| (c.about.revision, *changed));
    all.into_iter().map(|(_, c)| c).collect()
}

/// The names of what is in the folder at `path`.
fn inside(path: &Path) -> Vec<String> {
    let there = std::fs::read_dir(path).into_iter().flatten().flatten();
    let names = there.map(|e| e.file_name().to_string_lossy().into_owned());
    names.collect()
}

// ---- where they are ------------------------------------------------------------------------------

/// Sees to the pieces of work in `folder` when the world in the folder `root` is about to be read:
/// those of a folder that has this name now are of this one, and what was being written into its
/// files or taken out of them when the program was stopped is ended. What there is to say of it.
pub(crate) fn settle(folder: &Path, root: &Path) -> Vec<String> {
    let mut said = come_along(folder, root);
    for name in noted(folder, "writing") {
        let note = pieces::note(folder, &name);
        if !is_here(folder, &name, root) {
            continue;
        }
        // Another window has it, and sees to it.
        let Ok(Some(held)) = Held::one(folder, root, &name) else {
            continue;
        };
        if !held.file().is_file() {
            // All was seen to but this.
            let _ = merges::keep(folder, &name);
            continue;
        }
        let change = read(folder, &name).unwrap_or_default();
        let title = called(&change.about);
        match resume(&note, root) {
            Ok(Some(Ended::Written(others))) => {
                let mut words = format!("{title} has been merged");
                if let [first, ..] = &others[..] {
                    let n = count(others.len(), "file");
                    let first = first.display();
                    words = format!(
                        "{words}, except for its changes to {n} that someone else edited since, \
                         such as {first}"
                    );
                }
                match held.put_away(&change.about, None) {
                    Ok(_) => said.push(format!("{words}.")),
                    Err(why) => said.push(format!("{words}. It couldn't be archived: {why}")),
                }
            }
            Ok(_) => {}
            Err(why) => said.push(format!(
                "{title} was only partly merged, and the rest couldn't be saved: {why}"
            )),
        }
    }
    for name in noted(folder, "undoing") {
        let note = pieces::undoing(folder, &name);
        if file(folder, &name).is_file() && Over::find(folder, &name).is_none() {
            // All was seen to but this.
            merges::undone(folder, &name);
            continue;
        }
        let Some(over) = Over::find(folder, &name).filter(|o| o.is_here(root)) else {
            continue;
        };
        let Ok(Some(held)) = Held::one(folder, root, &name) else {
            continue;
        };
        let title = called(&read_at(&over.file).unwrap_or_default().about);
        match resume(&note, root) {
            Ok(Some(Ended::Written(_))) => said.push(match held.take_back(&over) {
                Ok(()) => format!("The merge of {title} has been undone."),
                Err(why) => format!("The merge of {title} has been undone, but {why}"),
            }),
            Ok(_) => {}
            Err(why) => said.push(format!(
                "The merge of {title} was only partly undone, and the rest couldn't be saved: {why}"
            )),
        }
    }
    said
}

/// What a piece of work that is `about` this is called in a sentence.
fn called(about: &About) -> String {
    match about.title.trim() {
        "" => "An untitled change set".to_owned(),
        title => format!("“{title}”"),
    }
}

/// The names of the pieces of work in `folder` that have a note with this `ending`.
fn noted(folder: &Path, ending: &str) -> Vec<String> {
    let there = inside(&folder.join("work")).into_iter();
    let name = |file: String| Some(file.strip_suffix(ending)?.strip_suffix('.')?.to_owned());
    there.filter_map(name).collect()
}

/// Has the pieces of work of a folder that isn't there any more be of the one at `root`, and says
/// of those to go on with that they are.
fn come_along(folder: &Path, root: &Path) -> Vec<String> {
    let mut from = BTreeMap::<PathBuf, Vec<String>>::new();
    for name in names(folder) {
        let file = file(folder, &name);
        if !place(&file).exists() {
            let _ = pieces::is_of(&file, root);
        }
        if let Whose::Moved(at) = whose(&file, root) {
            if pieces::is_of(&file, root).is_ok() {
                let about = read(folder, &name).unwrap_or_default().about;
                from.entry(at).or_default().push(called(&about));
            }
        }
    }
    for over in Over::all(folder) {
        if let Whose::Moved(_) = whose(&over.file, root) {
            let _ = pieces::is_of(&over.file, root);
        }
    }
    let one = |(at, titles): (PathBuf, Vec<String>)| {
        let at = at.display();
        match &titles[..] {
            [one] => format!("{one} was started in {at}. That folder is gone, so it's here now."),
            more => format!(
                "{} were started in {at}. That folder is gone, so they're here now.",
                count(more.len(), "change set")
            ),
        }
    };
    from.into_iter().map(one).collect()
}

// ---- those that are over -------------------------------------------------------------------------

/// A piece of work that is over, as far as a list of them tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Over {
    /// What it is, by the name it had.
    pub piece: Piece,
    /// It is in the world's files; else it was only put away.
    pub merged: bool,
    /// When it was over.
    pub when: SystemTime,
    /// The file it is in.
    pub file: PathBuf,
}

impl Over {
    /// The files of all of them in `folder`, and the name each had.
    fn files(folder: &Path) -> impl Iterator<Item = (String, PathBuf)> {
        let done = folder.join("done");
        inside(&done).into_iter().filter_map(move |file| {
            // It is called what it was, and by its name at the end.
            let name = file.strip_suffix(".toml")?;
            let at = name.rfind("wc-")?;
            Some((name[at..].to_owned(), done.join(&file)))
        })
    }

    fn of(folder: &Path, (name, file): (String, PathBuf)) -> Option<Self> {
        let change = read_at(&file).ok()?;
        let when = std::fs::metadata(&file).and_then(|m| m.modified());
        Some(Self {
            piece: Piece::of(&name, &change, is_received(folder, &name)),
            // What came of it is said where it was written into the world.
            merged: !change.came.is_empty() || merges::has(folder, &name),
            when: when.unwrap_or(SystemTime::UNIX_EPOCH),
            file,
        })
    }

    /// All of them in the person's `folder`, the last first.
    pub fn all(folder: &Path) -> Vec<Self> {
        let mut all: Vec<Self> = Self::files(folder)
            .filter_map(|f| Self::of(folder, f))
            .collect();
        all.sort_by(|a, b| (b.when, &b.piece.name).cmp(&(a.when, &a.piece.name)));
        all
    }

    /// The one that had this name.
    fn find(folder: &Path, name: &str) -> Option<Self> {
        let mut files = Self::files(folder);
        Self::of(folder, files.find(|f| f.0 == name)?)
    }

    /// Whether it is of the world in the folder `root`.
    pub fn is_here(&self, root: &Path) -> bool {
        !matches!(whose(&self.file, root), Whose::Other(_))
    }
}

/// Takes the piece of work `name` out of the world's files again, to be gone on with. The world is
/// to be read after this, also when it can't be.
///
/// # Errors
/// One that isn't there any more or is open elsewhere, and as [`merges::undo`].
pub(crate) fn unmerge(folder: &Path, root: &Path, name: &str) -> Result<(), String> {
    let (held, over) = again(folder, root, name)?;
    merges::undo(folder, name, root).map_err(|why| why.to_string())?;
    held.take_back(&over)
}

/// Whether there are pieces of work in `folder` that are over.
pub(crate) fn has_olds(folder: &Path) -> bool {
    Over::files(folder).next().is_some()
}

/// The piece of work `name` that is over, held to be gone on with.
fn again(folder: &Path, root: &Path, name: &str) -> Result<(Held, Over), String> {
    let over = Over::find(folder, name).filter(|_| !file(folder, name).exists());
    let over = over.ok_or("that change set isn't in the list anymore")?;
    let held = Held::one(folder, root, name)?;
    Ok((held.ok_or(ELSEWHERE)?, over))
}

/// Why a piece of work that another window has open isn't opened.
const ELSEWHERE: &str = "that change set is open in another window";

/// The folder of the files made to be sent of the piece of work `name` in `folder`.
fn sends(folder: &Path, name: &str) -> PathBuf {
    folder.join("sent").join(name)
}

/// A piece of work that is open here. No other window opens it until this is let go of, which the
/// system sees to also when the program breaks down.
#[derive(Debug)]
pub(crate) struct Held {
    folder: PathBuf,
    /// The world's folder.
    root: PathBuf,
    pub name: String,
    /// The file beside the piece of work that is locked meanwhile. It can't be the piece's own:
    /// that is another file whenever it was kept.
    lock: Option<File>,
}

/// Makes something of a piece of work and what it says; it says nothing when it is new.
type Make<'a, T> = &'a dyn Fn(&Held, Option<Change>) -> Result<T, String>;

impl Held {
    /// The piece of work `which` says, of those in the person's `folder`, and what `make` makes of
    /// what it says, which is nothing for a new one; `last` is the one that was open last. One that
    /// can't be opened is told of in `said` and left as it is, unless it is the one asked for. The
    /// world is in the folder `root`.
    ///
    /// # Errors
    /// The one that is asked for is open in another window or can't be opened, or the folder can't
    /// be written to.
    pub fn take<T>(
        (folder, root): (&Path, &Path),
        which: &Which,
        last: &str,
        make: Make<'_, T>,
        said: &mut Vec<String>,
    ) -> Result<(Self, T), String> {
        let new = || {
            let new = Self::one(folder, root, &new_id())?;
            let new = new.ok_or_else(|| "couldn't create a change set".to_owned())?;
            pieces::is_of(&new.file(), root)?;
            let made = make(&new, None)?;
            Ok((new, made))
        };
        let open = |held: Self| {
            if let Whose::Other(at) = whose(&held.file(), root) {
                return Err(format!("it was started in {}", at.display()));
            }
            if held.note().exists() {
                return Err("it's already merged".to_owned());
            }
            let there = held.file().is_file();
            let change = there.then(|| read(folder, &held.name)).transpose()?;
            let made =
                make(&held, change).map_err(|e| format!("{}: {e}", held.file().display()))?;
            Ok((held, made))
        };
        match which {
            Which::New => new(),
            Which::This(name) => match Self::one(folder, root, name)? {
                Some(held) => open(held),
                None => Err(ELSEWHERE.to_owned()),
            },
            Which::Back(name) => {
                let (held, over) = again(folder, root, name)?;
                held.take_back(&over)?;
                open(held)
            }
            Which::Here(name) => {
                let held = Self::one(folder, root, name)?.ok_or(ELSEWHERE)?;
                if !held.file().is_file() {
                    return Err("that change set isn't in the list anymore".to_owned());
                }
                pieces::is_of(&held.file(), root)?;
                open(held)
            }
            Which::Last => {
                let all = pieces::in_turn(folder, last).into_iter();
                for name in all.filter(|name| is_here(folder, name, root)) {
                    let Some(held) = Self::one(folder, root, &name)? else {
                        continue;
                    };
                    let written = held.note().exists();
                    match open(held) {
                        Ok(opened) => return Ok(opened),
                        // That was said when it was seen to.
                        Err(_) if written => {}
                        Err(why) => said.push(format!(
                            "A change set couldn't be opened and was left as it is: {why}"
                        )),
                    }
                }
                new()
            }
        }
    }

    /// The one with this name, unless another window has it.
    fn one(folder: &Path, root: &Path, name: &str) -> Result<Option<Self>, String> {
        let path = Self::beside(folder, name);
        let said = |e: std::io::Error| format!("{}: {e}", path.display());
        std::fs::create_dir_all(folder.join("work")).map_err(said)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(said)?;
        let lock = match lock.try_lock() {
            Ok(()) => Some(lock),
            Err(TryLockError::WouldBlock) => return Ok(None),
            // A disk that knows no locks: then nobody can say that it is open elsewhere.
            Err(TryLockError::Error(_)) => None,
        };
        Ok(Some(Self {
            folder: folder.to_owned(),
            root: root.to_owned(),
            name: name.to_owned(),
            lock,
        }))
    }

    fn beside(folder: &Path, name: &str) -> PathBuf {
        folder.join("work").join(format!("{name}.open"))
    }

    /// The file the piece of work is kept in.
    pub fn file(&self) -> PathBuf {
        file(&self.folder, &self.name)
    }

    /// The folder of the files made of it to be sent.
    pub fn sent(&self) -> PathBuf {
        sends(&self.folder, &self.name)
    }

    /// The file it was sent in, when someone else sent it.
    pub fn came(&self) -> Option<PathBuf> {
        Some(came(&self.folder, &self.name)).filter(|f| f.is_file())
    }

    /// Where the answer to it is kept that is called `name`.
    pub fn answer(&self, name: &str) -> PathBuf {
        self.folder.join("got").join(&self.name).join(name)
    }

    /// The last answer to it, when it is the person's own and was sent.
    pub fn answered(&self, about: &About) -> Option<Answer> {
        answer_to(&self.folder, &self.name, about)
    }

    /// The file that says what of it is being written into the world's files.
    pub fn note(&self) -> PathBuf {
        pieces::note(&self.folder, &self.name)
    }

    /// Where the pictures and models it names are kept.
    pub fn art(&self) -> Store {
        pieces::art(&self.folder)
    }

    /// Puts it with those that are over, called what `about` calls it, saying `text`, or what its
    /// file does; the file it is in from then on.
    pub fn put_away(&self, about: &About, text: Option<&str>) -> Result<PathBuf, String> {
        let title = about.file_name().replace(".world-change.zip", "");
        let done = self.folder.join("done");
        let to = done.join(format!("{title}-{}.toml", self.name));
        let file = self.file();
        let said = |e: std::io::Error| format!("{}: {e}", file.display());
        pieces::is_of(&to, &self.root)?;
        match text {
            Some(text) => replace(&to, text.as_bytes())?,
            None => replace(&to, &std::fs::read(&file).map_err(said)?)?,
        }
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(said(e)),
            _ => {}
        }
        forget(&place(&file));
        if self.note().exists() {
            // It was merged, and may be taken back.
            merges::keep(&self.folder, &self.name).unwrap_or_else(|_| forget(&self.note()));
        }
        Ok(to)
    }

    /// Has the piece of work `over`, which had this name, be one to go on with again.
    fn take_back(&self, over: &Over) -> Result<(), String> {
        let mut change = read_at(&over.file)?;
        // It isn't in the world's files.
        change.came.clear();
        pieces::is_of(&self.file(), &self.root)?;
        replace(&self.file(), change.text().as_bytes())?;
        forget(&over.file);
        forget(&place(&over.file));
        merges::undone(&self.folder, &self.name);
        Ok(())
    }

    /// The pieces of work beside this one.
    pub fn others(&self) -> Vec<Piece> {
        let mut out = all(&self.folder, &self.root);
        out.retain(|p| p.name != self.name);
        out
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.lock = None;
        // Its lock goes with a piece of work that is no more. Nobody else asks for that name.
        if !self.file().is_file() {
            forget(&place(&self.file()));
            let _ = std::fs::remove_file(Self::beside(&self.folder, &self.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A person's folder of its own for the test `name`, gone when it is over.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = format!("lyceum-shelf-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(dir);
            std::fs::create_dir_all(dir.join("work")).expect("a folder");
            Self(dir)
        }

        fn piece(&self, name: &str, text: &str) {
            std::fs::write(file(&self.0, name), text).expect("a piece of work");
        }

        fn there(&self) -> Vec<String> {
            let all = std::fs::read_dir(self.0.join("work")).expect("the folder");
            let names = all.map(|e| e.expect("a file").file_name());
            let mut out: Vec<String> = names.map(|n| n.to_string_lossy().into_owned()).collect();
            out.sort();
            out
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const TWO: &str = "format = 1\n\
        [[act]]\nmonth = \"2001-02-b\"\n[act.take_out]\nitems = [\"thing 1\"]\n\
        [[act]]\nmonth = \"2001-01-a\"\n[act.take_out]\nitems = [\"thing 2\"]\n";

    #[test]
    fn a_window_opens_what_was_open_last_and_no_two_open_the_same() {
        let f = Folder::new("two-windows");
        f.piece("one", TWO);
        f.piece("two", TWO);
        let take = |which: &Which, last: &str| {
            let opened = Held::take(
                (&f.0, Path::new("/world")),
                which,
                last,
                &|_, _| Ok(()),
                &mut Vec::new(),
            );
            opened.map(|(held, _)| held)
        };
        let first = take(&Which::Last, "one").expect("one is free");
        assert_eq!(first.name, "one");
        // The second window gets the other, and a third one a new one.
        let second = take(&Which::Last, "one").expect("two is free");
        assert_eq!(second.name, "two");
        let third = take(&Which::Last, "one").expect("a new one can always be had");
        assert!(third.name != "one" && third.name != "two");
        let two = Which::This("two".to_owned());
        assert!(take(&two, "").is_err());
        drop(second);
        assert_eq!(take(&two, "").expect("it is free again").name, "two");
        // Nothing stays of the new one, in which nothing was done.
        drop(third);
        assert_eq!(
            f.there(),
            ["one.open", "one.toml", "two.open", "two.toml"],
            "a lock stays beside what it is of"
        );
    }

    #[test]
    fn a_piece_of_work_is_told_by_its_title_or_by_what_is_in_it() {
        let f = Folder::new("told");
        f.piece("one", TWO);
        f.piece("bad", "format = 99\n");
        let mut all = all(&f.0, Path::new("/world"));
        all.sort_by(|a, b| a.name.cmp(&b.name));
        let [bad, one] = &all[..] else {
            panic!("two pieces of work, not {all:?}");
        };
        assert_eq!((bad.title.as_str(), bad.changes), ("bad", 0));
        assert_eq!((one.title.as_str(), one.changes), ("", 2));
        assert_eq!(one.months, ["2001-01-a", "2001-02-b"]);
    }
}
