//! The steps of a [`Fetch`] run on a computer: its archives and files on the disk, and a thread for
//! each connection of a download. The requests are still the caller's ([`Net`]), so this crate
//! brings no HTTP client.
//!
//! What is got goes in a folder of its own ([`Place`]), which holds [`INCOMPLETE`] until every file
//! is in and checked. The archives are kept in another until all are unpacked, so a download
//! stopped part way goes on from where it stopped the next time.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::disk::why as io;
use crate::fetch::{refused, unreached};
use crate::sources::safe_path;
use crate::{CaptureSource, DownloadEnd, Fetch, Next, Progress, Step, INCOMPLETE};

/// The folder in a library its archives are kept in while they are got.
pub const DOWNLOADS: &str = "downloads";

/// The folder in a library a host's captures are kept in, each in a folder of its id: single data
/// files a past month of the game is built from, never a data set of the library's own.
pub const CAPTURES: &str = "captures";

/// What the host answered a request to its API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Body(String),
    /// A proof-of-work challenge (its `X-Hashcash` header), to answer and ask again.
    Challenge(String),
    /// An HTTP status other than 200.
    Status(u16),
}

/// The requests a download makes: a program's go over HTTPS; a test's answers its own.
pub trait Net: Send + Sync {
    /// POST `body` to `url`, with the answer to a challenge when there is one.
    ///
    /// # Errors
    /// The request failed: why, or nothing when it is only that there is no connection.
    fn post(&self, url: &str, body: &str, hashcash: Option<&str>) -> Result<Answer, String>;

    /// GET `url`, handing each piece of the body to `piece` until it answers false. Answers the
    /// HTTP status.
    ///
    /// # Errors
    /// The connection failed: why, or nothing when it is only that there is none any more.
    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String>;
}

/// Where a set is got: its folder in a library, and the folder its archives are kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub set: PathBuf,
    pub archives: PathBuf,
}

impl Place {
    /// Set `id`'s place in the library folder `library`.
    #[must_use]
    pub fn in_library(library: &Path, id: &str) -> Place {
        Place {
            set: library.join(id),
            archives: library.join(DOWNLOADS),
        }
    }

    /// Capture `id`'s place in the library folder `library`.
    #[must_use]
    pub fn for_capture(library: &Path, id: &str) -> Place {
        Place {
            set: library.join(CAPTURES).join(id),
            archives: library.join(DOWNLOADS),
        }
    }

    /// Has the place to this program alone until what it gives is dropped. The file it locks stays,
    /// for one that is removed can be locked twice.
    fn alone(&self) -> Result<File, String> {
        let name = self.set.file_name().unwrap_or_default().to_string_lossy();
        let path = self.archives.join(format!(".{name}.lock"));
        let lock = std::fs::create_dir_all(&self.archives).and_then(|()| {
            let mut options = OpenOptions::new();
            options.create(true).truncate(false).write(true).open(&path)
        });
        let lock = lock.map_err(|e| io("write", &path, &e))?;
        match lock.try_lock() {
            Err(TryLockError::WouldBlock) => {
                let why = "Another program is downloading these files. Try again when it is done.";
                Err(why.to_owned())
            }
            // A disk that has no locks is used all the same.
            Ok(()) | Err(TryLockError::Error(_)) => Ok(lock),
        }
    }

    /// The bytes already kept of each archive of `names`, for a [`Fetch`] to go on from.
    #[must_use]
    pub fn kept(&self, names: &[String]) -> Vec<u64> {
        names
            .iter()
            .map(|n| {
                std::fs::metadata(self.archives.join(n))
                    .map(|m| m.len())
                    .unwrap_or(0)
            })
            .collect()
    }
}

/// Whether the folder `captures` holds the capture `source` whole ([`capture_file`]).
#[must_use]
pub fn capture_held(captures: &Path, source: &CaptureSource) -> bool {
    capture_file(captures, source).is_some()
}

/// The file of the capture `source` in the folder `captures`, when that holds it whole: its own
/// folder is there, no download left it unfinished, and it holds the file, by the name the archive
/// gives it (`CELL.DAT`) or by the data file's plain one (`cell.dat`), as a person may have put it
/// there.
#[must_use]
pub fn capture_file(captures: &Path, source: &CaptureSource) -> Option<PathBuf> {
    let dir = captures.join(&source.id);
    if dir.join(INCOMPLETE).exists() {
        return None;
    }
    let names = source.file_name().into_iter().chain([&*source.file]);
    names.map(|n| dir.join(n)).find(|f| f.is_file())
}

/// How many folders below one that a person named its data files may be.
pub const DEPTH: usize = 2;

/// The folder a set of data files has a world's own land in, where the land is a part of it.
const OVERLAY: &str = "overlay";

/// The folders a set of data files is looked for in, in order: `dir`, and those up to `depth` below
/// it. One that isn't whole yet is none, nor is what lies below one whose name begins with a dot,
/// where a program makes what it hasn't finished.
#[must_use]
pub fn data_folders(dir: &Path, depth: usize) -> Vec<PathBuf> {
    let whole = !dir.join(INCOMPLETE).exists();
    let mut all: Vec<PathBuf> = whole.then(|| dir.to_path_buf()).into_iter().collect();
    if depth > 0 {
        let hidden = |p: &Path| {
            let name = p.file_name().unwrap_or_default();
            name.to_string_lossy().starts_with('.')
        };
        let mut below = entries(dir);
        below.retain(|p| p.is_dir() && !hidden(p));
        below.sort_unstable();
        all.extend(below.iter().flat_map(|d| data_folders(d, depth - 1)));
    }
    all
}

/// The folders a world's own land is looked for in, among the `folders` of data files: each of
/// them, and the land that is a part of it.
pub fn land_folders(folders: &[PathBuf]) -> impl Iterator<Item = PathBuf> + '_ {
    let all = folders.iter().flat_map(|f| [f.join(OVERLAY), f.clone()]);
    all.filter(|f| !f.join(INCOMPLETE).exists())
}

/// The largest image file taken.
const LARGEST_IMAGE: usize = 16 << 20;

/// Whether `bytes` have the SHA-256 `sha256`, in lowercase hex.
fn is(bytes: &[u8], sha256: &str) -> bool {
    use sha2::{Digest as _, Sha256};
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        let _ = write!(hex, "{b:02x}");
    }
    hex == sha256
}

/// The image file of this SHA-256 in the folder `captures`, where [`image`] keeps it.
#[must_use]
pub fn image_held(captures: &Path, sha256: &str) -> Option<PathBuf> {
    let path = captures.join(sha256).join("image.jpg");
    std::fs::read(&path)
        .is_ok_and(|b| is(&b, sha256))
        .then_some(path)
}

/// The image file at `url` with this SHA-256, kept among the captures in the folder `captures`, in
/// a folder of its SHA-256. One there is never asked for again.
///
/// The address and the SHA-256 come with a world, so they are trusted with nothing: only HTTPS is
/// asked, a file too large is left where it is, and one that isn't the file named isn't kept.
///
/// # Errors
/// Why there is no such file, in words.
pub fn image(captures: &Path, url: &str, sha256: &str, net: &dyn Net) -> Result<PathBuf, String> {
    // It names a folder, so it can be nothing but one.
    let named = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if !url.starts_with("https://") || !named {
        return Err("only a file named by its SHA-256, over HTTPS, is got".into());
    }
    if let Some(path) = image_held(captures, sha256) {
        return Ok(path);
    }
    let mut bytes = Vec::new();
    let status = net.get(url, &mut |piece| {
        bytes.extend_from_slice(piece);
        bytes.len() <= LARGEST_IMAGE
    });
    let status = status.map_err(|e| unreached(&e))?;
    if status != 200 {
        return Err(refused(status));
    }
    if bytes.len() > LARGEST_IMAGE {
        return Err("it is too large".into());
    }
    if !is(&bytes, sha256) {
        return Err("the file there is not the one named".into());
    }
    let dir = captures.join(sha256);
    let path = dir.join("image.jpg");
    // Written aside first, so a write cut short never stands as the file.
    let part = dir.join("image.part");
    std::fs::create_dir_all(&dir)
        .and_then(|()| File::create(&part))
        .and_then(|mut f| f.write_all(&bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&part, &path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            io("write", &path, &e)
        })?;
    Ok(path)
}

/// How a download ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// Every file is in its folder and checked; the folder is whole. The line says which optional
    /// files it is without.
    Done(Option<String>),
    Failed(String),
    Cancelled,
}

/// What a download is run with.
pub struct Run<'a> {
    pub place: &'a Place,
    pub net: &'a dyn Net,
    /// Set to stop it; its archives are kept.
    pub cancel: &'a AtomicBool,
    /// Told how far it has got.
    pub report: &'a (dyn Fn(Progress) + Sync),
    /// Told of an optional archive it goes on without, for the log.
    pub without: &'a dyn Fn(&str),
    /// The last check of the folder, once every file is in, before it is left whole.
    pub check: &'a dyn Fn(&Path) -> Result<(), String>,
}

impl std::fmt::Debug for Run<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// A download in progress, shared by its connections: each piece is decrypted and written while
/// the lock is held, so the archive is written in order.
struct Downloading<'a> {
    fetch: &'a mut Fetch,
    file: File,
    /// Why writing failed, which stops every connection.
    failed: Option<String>,
    pieces: u32,
}

fn hold<'a, 'b>(state: &'a Mutex<Downloading<'b>>) -> std::sync::MutexGuard<'a, Downloading<'b>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One connection of a download: it gets the ranges the fetch hands it until none is left.
fn connection(
    state: &Mutex<Downloading<'_>>,
    path: &Path,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
) {
    loop {
        if cancel.load(Ordering::Relaxed) || hold(state).failed.is_some() {
            return;
        }
        let next = hold(state).fetch.next_range();
        let (id, got) = match next {
            Next::Range { id, url, .. } => {
                let got = net.get(&url, &mut |bytes| {
                    if cancel.load(Ordering::Relaxed) {
                        return false;
                    }
                    let mut s = hold(state);
                    if s.failed.is_some() {
                        return false;
                    }
                    let Some(writes) = s.fetch.range_piece(id, bytes) else {
                        return false;
                    };
                    for (at, bytes) in writes {
                        let written = s
                            .file
                            .seek(SeekFrom::Start(at))
                            .and_then(|_| s.file.write_all(&bytes));
                        if let Err(e) = written {
                            s.failed = Some(io("write", path, &e));
                            return false;
                        }
                    }
                    s.pieces += 1;
                    if s.pieces.is_multiple_of(8) {
                        report(s.fetch.progress());
                    }
                    true
                });
                (id, got)
            }
            Next::Wait => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Next::Finished => return,
        };
        hold(state).fetch.range_ended(
            id,
            &match got {
                Ok(200) => DownloadEnd::Ended,
                Ok(s) => DownloadEnd::Status(s),
                Err(e) => DownloadEnd::Failed(e),
            },
        );
    }
}

/// Tells `fetch` what its question to the API brought.
pub(crate) fn tell(fetch: &mut Fetch, reply: Result<Answer, String>) {
    match reply {
        Ok(Answer::Body(b)) => fetch.api_reply(Ok(&b)),
        Ok(Answer::Challenge(_)) => fetch.api_refused(None),
        Ok(Answer::Status(s)) => fetch.api_refused(Some(s)),
        Err(e) => fetch.api_reply(Err(&e)),
    }
}

/// What is in the folder `dir`.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.map(|e| e.path()).collect()
}

/// What the mark of a folder that isn't whole begins with.
pub(crate) const LISTS: &str = "This folder isn't whole yet. A download puts these files in it:";

/// The mark of a folder that isn't whole ([`INCOMPLETE`]), which lists the files a download puts
/// there. Nothing but those is ever taken away again: whatever else is there is somebody's own.
struct Mark {
    file: PathBuf,
    /// Whether it lists them. One that an earlier version left doesn't: nobody knows what is
    /// whole beside it, so it stays until everything is in.
    lists: bool,
    ours: Vec<PathBuf>,
}

impl Mark {
    /// That of the folder `set`, with what a download that was ended in the middle put there.
    fn of(set: &Path) -> Self {
        let file = set.join(INCOMPLETE);
        let before = match std::fs::read_to_string(&file) {
            Err(e) if e.kind() == ErrorKind::NotFound => LISTS.to_owned(),
            before => before.unwrap_or_default(),
        };
        let lists = before.starts_with(LISTS);
        let ours = before.lines().filter(|l| *l != LISTS && safe_path(l));
        let ours = ours.map(|l| set.join(l)).collect();
        Self { file, lists, ours }
    }

    /// Marks the folder, unless it is marked.
    fn put(&self) -> std::io::Result<()> {
        if self.file.exists() {
            return Ok(());
        }
        let mut file = File::create(&self.file)?;
        file.write_all(format!("{LISTS}\n").as_bytes())?;
        file.sync_all()
    }

    /// The files `names` are about to be written: they are listed first, on the disk, so that
    /// none is ever there that isn't.
    fn add(&mut self, names: &[String]) -> std::io::Result<()> {
        let set = self.file.parent().unwrap_or(&self.file);
        let mut file = OpenOptions::new().append(true).open(&self.file)?;
        // On a line of its own, even after one that was cut off.
        file.write_all(format!("\n{}\n", names.join("\n")).as_bytes())?;
        self.ours.extend(names.iter().map(|n| set.join(n)));
        file.sync_all()
    }

    /// Takes away what the download put there, and then the mark; the folder too, when nothing is
    /// left in it. While something of it is still there, the mark stays.
    fn take_back(&self) {
        let set = self.file.parent().unwrap_or(&self.file);
        for file in &self.ours {
            let _ = std::fs::remove_file(file);
            // An install's files are in folders of its own.
            for dir in file.ancestors().skip(1).take_while(|d| *d != set) {
                let _ = std::fs::remove_dir(dir);
            }
        }
        if self.lists && !self.ours.iter().any(|f| f.exists()) {
            let _ = std::fs::remove_file(&self.file);
            let _ = std::fs::remove_dir(set);
        }
    }
}

impl Run<'_> {
    /// Run `fetch` into the place, until it is done, fails or is stopped. When it isn't left
    /// whole, what this download put there is removed, and what one that was ended in the middle
    /// did; so is the folder, unless somebody has anything else in it. Archives are kept. While
    /// another program gets the same files into the place, this fails and touches nothing.
    #[must_use]
    pub fn get(&self, fetch: Fetch) -> End {
        let set = &self.place.set;
        let _alone = match self.place.alone() {
            Ok(lock) => lock,
            Err(why) => return End::Failed(why),
        };
        let mut mark = Mark::of(set);
        let end = self.steps(fetch, &mut mark);
        if !matches!(end, End::Done(_)) {
            mark.take_back();
        }
        end
    }

    fn steps(&self, mut fetch: Fetch, mark: &mut Mark) -> End {
        let Run {
            place,
            net,
            cancel,
            report,
            check,
            ..
        } = *self;
        for dir in [&place.set, &place.archives] {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return End::Failed(io("make", dir, &e));
            }
        }
        let mut outputs: Vec<(String, File)> = Vec::new();
        // The archives that are unpacked: they stay until the whole set is in, or one that fails
        // would take with it what came of those before it.
        let mut unpacked = Vec::new();
        if let Err(e) = mark.put() {
            return End::Failed(io("write", &mark.file, &e));
        }
        loop {
            if cancel.load(Ordering::Relaxed) {
                return End::Cancelled;
            }
            let step = fetch.step();
            report(fetch.progress());
            match step {
                Step::Api {
                    url,
                    body,
                    after_ms,
                } => {
                    std::thread::sleep(Duration::from_millis(u64::from(after_ms)));
                    let reply = match net.post(&url, &body, None) {
                        Ok(Answer::Challenge(c)) => match crate::mega::hashcash(&c) {
                            Some(answer) => net.post(&url, &body, Some(&answer)),
                            // Another may be one that can be.
                            None => Ok(Answer::Challenge(c)),
                        },
                        other => other,
                    };
                    tell(&mut fetch, reply);
                }
                Step::Download {
                    archive,
                    from,
                    connections,
                    ..
                } => {
                    let path = place.archives.join(&archive);
                    let file = match OpenOptions::new()
                        .create(true)
                        .truncate(false)
                        .write(true)
                        .open(&path)
                    {
                        Ok(f) => f,
                        Err(e) => return End::Failed(io("write", &path, &e)),
                    };
                    if let Err(e) = file.set_len(from) {
                        return End::Failed(io("write", &path, &e));
                    }
                    let state = Mutex::new(Downloading {
                        fetch: &mut fetch,
                        file,
                        failed: None,
                        pieces: 0,
                    });
                    std::thread::scope(|s| {
                        for _ in 0..connections.max(1) {
                            s.spawn(|| connection(&state, &path, net, cancel, report));
                        }
                    });
                    let state = state.into_inner().unwrap_or_else(PoisonError::into_inner);
                    let mut file = state.file;
                    let _ = file.flush();
                    if let Some(e) = state.failed {
                        return End::Failed(e);
                    }
                    if cancel.load(Ordering::Relaxed) {
                        return End::Cancelled;
                    }
                }
                Step::Read {
                    archive,
                    offset,
                    len,
                } => {
                    let path = place.archives.join(&archive);
                    let mut buf = vec![0u8; usize::try_from(len).unwrap_or(0)];
                    let read = File::open(&path).and_then(|mut f| {
                        f.seek(SeekFrom::Start(offset))?;
                        f.read_exact(&mut buf)
                    });
                    if let Err(e) = read {
                        return End::Failed(io("read", &path, &e));
                    }
                    for w in fetch.read(&buf) {
                        let Some((_, out)) = outputs.iter_mut().find(|(n, _)| *n == w.file) else {
                            return End::Failed(format!("{} was not prepared", w.file));
                        };
                        if let Err(e) = out
                            .seek(SeekFrom::Start(w.offset))
                            .and_then(|_| out.write_all(&w.bytes))
                        {
                            return End::Failed(io("write", &place.set.join(&w.file), &e));
                        }
                    }
                }
                Step::Prepare { files } => {
                    if let Err(e) = mark.add(&files) {
                        return End::Failed(io("write", &mark.file, &e));
                    }
                    for name in files {
                        let path = place.set.join(&name);
                        // An install's files are in folders of its own.
                        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
                        match made.and_then(|()| File::create(&path)) {
                            Ok(f) => {
                                outputs.retain(|(n, _)| *n != name);
                                outputs.push((name, f));
                            }
                            Err(e) => return End::Failed(io("write", &path, &e)),
                        }
                    }
                    fetch.done();
                }
                Step::Remove { archive } => {
                    unpacked.push(place.archives.join(&archive));
                    fetch.done();
                }
                Step::Skip {
                    archive,
                    files,
                    message,
                } => {
                    (self.without)(&format!("{}: {message}", files.join(", ")));
                    let _ = std::fs::remove_file(place.archives.join(&archive));
                    outputs.retain(|(n, _)| !files.contains(n));
                    for f in &files {
                        let _ = std::fs::remove_file(place.set.join(f));
                    }
                    fetch.done();
                }
                Step::Done { note, .. } => {
                    // On the disk before they stand as whole, should the power go.
                    for (name, f) in &outputs {
                        if let Err(e) = f.sync_all() {
                            return End::Failed(io("write", &place.set.join(name), &e));
                        }
                    }
                    drop(outputs);
                    let checked = check(&place.set);
                    // Whether or not it is the set it should be: they would bring the same again.
                    for archive in unpacked {
                        let _ = std::fs::remove_file(archive);
                    }
                    if let Err(why) = checked {
                        return End::Failed(why);
                    }
                    if let Err(e) = std::fs::remove_file(&mark.file) {
                        return End::Failed(io("finish", &mark.file, &e));
                    }
                    return End::Done(note);
                }
                Step::Failed(f) => return End::Failed(f.message),
            }
        }
    }
}
