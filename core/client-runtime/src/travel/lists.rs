//! The lists a world publishes, its portals and its places, read over the game connection
//! ([`ListReading`]).
//!
//! A server that publishes them says so after its interrogation (`0xF7EF`), and the client asks
//! for one part at a time (`0xF7F4`): the next is asked for once the last has come (`0xF7F5`), at
//! most [`PARTS_A_SECOND`] a second, so a list on its way never has more than one part on the line
//! with the game's own messages. The first question names the copy the client kept, and a list
//! that has not changed since is one short answer.
//!
//! The reading holds no clock and no connection: the host sends what [`ListReading::ask`] gives
//! and hands back each answer ([`ListReading::answer`]). [`Kept`] is where the copies are kept.
//! Unpacking a list, checking it, reading its text and the files is done off the frame
//! ([`Errands`]); what is left to the frame is taking the [`Table`] in.

use std::collections::VecDeque;
use std::path::PathBuf;

use dereth_navigation::{PlaceStore, PortalStore};

use dereth_dat::overlay::record_hash;
use dereth_protocol::admin::{WorldList, WorldListAnswer, WorldListQuery, WorldListStatus};

/// The parts asked for in a second at most.
pub const PARTS_A_SECOND: f64 = 20.0;
/// How many seconds a question goes unanswered before it is asked again: a server drops one that
/// comes as the character enters or leaves the world.
pub const ANSWER_WITHIN: f64 = 15.0;
/// How many seconds until a list the server has not made yet, or asked for too soon, is asked for
/// again, and how many times in all before it is given up.
pub const AGAIN: f64 = 3.0;
pub const TRIES: u32 = 100;
/// The longest list taken, packed and as text: many times the longest world's.
pub const MOST_PACKED: usize = 8 << 20;
pub const MOST_TEXT: u32 = 64 << 20;

/// What came of asking for a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got {
    pub list: WorldList,
    /// The list as it was sent; `None`: it is the copy the client kept.
    pub sent: Option<Packed>,
}

/// A list as the server sent it, its parts joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packed {
    sha256: [u8; 32],
    size: u32,
    bytes: Vec<u8>,
}

impl Packed {
    /// Its text.
    ///
    /// # Errors
    /// It does not unpack to the list the server named.
    pub fn text(&self) -> Result<String, String> {
        let text =
            dereth_dat::inflate_zlib(&self.bytes, self.size as usize).map_err(|e| e.to_string())?;
        if record_hash(&text) != self.sha256 {
            return Err("its bytes are not the list the server named".into());
        }
        String::from_utf8(text).map_err(|_| "it is not text".into())
    }
}

/// One list being read.
#[derive(Debug, Clone)]
struct Reading {
    list: WorldList,
    kept: Option<[u8; 32]>,
    /// The list the parts are of, once the first has come: its hash, its text's length and how
    /// many parts there are.
    of: Option<([u8; 32], u32, u32)>,
    /// The parts that have come, joined, and how many.
    packed: Vec<u8>,
    parts: u32,
    tries: u32,
}

impl Reading {
    fn restart(&mut self) {
        self.of = None;
        self.packed.clear();
        self.parts = 0;
    }

    fn question(&self) -> WorldListQuery {
        WorldListQuery {
            list: self.list,
            index: self.parts,
            sha256: self
                .of
                .map(|(hash, ..)| hash)
                .or(self.kept)
                .unwrap_or_default(),
        }
    }
}

/// Reading a world's published lists, one after the other.
#[derive(Debug, Clone, Default)]
pub struct ListReading {
    /// The lists still to read, the one being read first.
    left: VecDeque<Reading>,
    /// The question asked and not yet answered, and when it was.
    asked: Option<(WorldListQuery, f64)>,
    /// When the next may be asked.
    next_at: f64,
}

impl ListReading {
    /// The reading of every list, `kept` giving the hash of the copy kept of each, if any.
    pub fn new(mut kept: impl FnMut(WorldList) -> Option<[u8; 32]>) -> Self {
        Self {
            left: WorldList::ALL
                .into_iter()
                .map(|list| Reading {
                    list,
                    kept: kept(list),
                    of: None,
                    packed: Vec::new(),
                    parts: 0,
                    tries: 0,
                })
                .collect(),
            asked: None,
            next_at: f64::NEG_INFINITY,
        }
    }

    /// Whether every list has been read or given up.
    #[must_use]
    pub fn done(&self) -> bool {
        self.left.is_empty()
    }

    /// The question to send now, at `now` (seconds, on any clock that only goes forward).
    pub fn ask(&mut self, now: f64) -> Option<WorldListQuery> {
        if now < self.next_at || self.asked.is_some_and(|(_, at)| now < at + ANSWER_WITHIN) {
            return None;
        }
        // Each question past the first of a part counts as a try, so a server that offers its
        // lists and never answers is not asked for ever.
        if self.asked.take().is_some() && self.tried_too_often() {
            return self.ask(now);
        }
        let query = self.left.front()?.question();
        self.asked = Some((query, now));
        self.next_at = now + 1.0 / PARTS_A_SECOND;
        Some(query)
    }

    /// Counts one more try of the list being read; past its last it is given up, and `true`.
    fn tried_too_often(&mut self) -> bool {
        let Some(r) = self.left.front_mut() else {
            return true;
        };
        r.tries += 1;
        let over = r.tries >= TRIES;
        if over {
            tracing::warn!(
                target: "travel",
                "the server's list of its {:?} did not come",
                r.list
            );
            self.left.pop_front();
        }
        over
    }

    /// Takes in `answer`, come at `now`: a list once it is whole. An answer to anything but the
    /// question asked last is passed over.
    ///
    /// # Errors
    /// The parts are not one list's; it is given up, and the next is read.
    pub fn answer(&mut self, now: f64, answer: &WorldListAnswer) -> Result<Option<Got>, String> {
        let asked = self
            .asked
            .is_some_and(|(q, _)| (q.list, q.index) == (answer.list, answer.index));
        let Some(r) = self.left.front_mut().filter(|_| asked) else {
            return Ok(None);
        };
        self.asked = None;
        match answer.status {
            WorldListStatus::NotYet | WorldListStatus::TooSoon => {
                self.next_at = now + AGAIN;
                self.tried_too_often();
                Ok(None)
            }
            WorldListStatus::Changed => {
                r.restart();
                self.tried_too_often();
                Ok(None)
            }
            WorldListStatus::Unchanged => {
                let list = r.list;
                let kept = r.kept.is_some();
                self.left.pop_front();
                Ok(kept.then_some(Got { list, sent: None }))
            }
            WorldListStatus::Part => {
                let whole = Self::part(r, answer);
                if matches!(whole, Ok(None)) {
                    return Ok(None);
                }
                let list = r.list;
                self.left.pop_front();
                whole
                    .map(|sent| {
                        sent.map(|p| Got {
                            list,
                            sent: Some(p),
                        })
                    })
                    .map_err(|why| format!("the server's list of its {list:?}: {why}"))
            }
        }
    }

    /// Joins the part `a` to `r`'s: the list once it is the last.
    fn part(r: &mut Reading, a: &WorldListAnswer) -> Result<Option<Packed>, String> {
        let of = *r.of.get_or_insert((a.sha256, a.size, a.count));
        if of != (a.sha256, a.size, a.count) {
            return Err("a part of another list".into());
        }
        let (sha256, size, count) = of;
        if a.bytes.is_empty() || size > MOST_TEXT || r.packed.len() + a.bytes.len() > MOST_PACKED {
            return Err("an empty part, or a list longer than any".into());
        }
        r.packed.extend_from_slice(&a.bytes);
        r.parts += 1;
        if r.parts < count {
            return Ok(None);
        }
        Ok(Some(Packed {
            sha256,
            size,
            bytes: std::mem::take(&mut r.packed),
        }))
    }
}

/// A published list, read: one copy for every client in the process that reads the same text.
#[derive(Debug, Clone)]
pub enum Table {
    Portals(std::sync::Arc<PortalStore>),
    Places(std::sync::Arc<PlaceStore>),
}

impl Table {
    /// The list in `text`, told by its first line.
    ///
    /// # Errors
    /// The text is neither.
    pub fn of(text: &str) -> Result<Self, String> {
        if text.starts_with("dereth-places-store") {
            dereth_assets::shared::read(0, text.as_bytes(), || PlaceStore::from_text(text))
                .map(Self::Places)
                .map_err(|e| e.to_string())
        } else {
            dereth_assets::shared::read(0, text.as_bytes(), || PortalStore::from_text(text))
                .map(Self::Portals)
                .map_err(|e| e.to_string())
        }
    }
}

/// The copy kept of a list: its text's hash and what it holds.
#[derive(Debug, Clone)]
pub struct KeptCopy {
    pub sha256: [u8; 32],
    pub table: Table,
}

/// Work on a world's list that is not the frame's to do.
#[derive(Debug)]
pub enum Errand {
    /// Read the copy kept of it.
    Kept(WorldList),
    /// Unpack it, read it, and keep it.
    Sent(WorldList, Packed),
}

/// What an errand brought.
#[derive(Debug)]
pub enum Did {
    /// The copy kept, if there is one that reads.
    Kept(WorldList, Option<Box<KeptCopy>>),
    /// The list sent, or why it does not read.
    Sent(WorldList, Result<Box<Table>, String>),
}

/// The errands of one world's lists, done off the frame: on a thread of their own where there are
/// threads, else one step in each frame.
#[derive(Debug)]
pub struct Errands {
    world: String,
    kept: Option<Kept>,
    /// What the threads brought; dropped with the errands, so an earlier connection's never
    /// reaches the next.
    #[cfg(not(target_arch = "wasm32"))]
    did: (std::sync::mpsc::Sender<Did>, std::sync::mpsc::Receiver<Did>),
    #[cfg(target_arch = "wasm32")]
    steps: VecDeque<Step>,
    left: usize,
}

/// One step of an errand; each leaves the next.
#[derive(Debug)]
enum Step {
    Start(Errand),
    /// Read a list's text, of this hash when it is a copy kept.
    Read(WorldList, String, Option<[u8; 32]>),
    /// Keep a list's text.
    Keep(WorldList, String),
}

impl Step {
    /// Does the step: the step after it, and what the errand brought.
    fn done(self, world: &str, kept: Option<&Kept>) -> (Option<Self>, Option<Did>) {
        match self {
            Self::Start(Errand::Kept(list)) => match kept.and_then(|k| k.read(world, list)) {
                Some(text) => {
                    let sha256 = record_hash(text.as_bytes());
                    (Some(Self::Read(list, text, Some(sha256))), None)
                }
                None => (None, Some(Did::Kept(list, None))),
            },
            Self::Start(Errand::Sent(list, packed)) => match packed.text() {
                Ok(text) => (Some(Self::Read(list, text, None)), None),
                Err(why) => (None, Some(Did::Sent(list, Err(why)))),
            },
            Self::Read(list, text, Some(sha256)) => {
                let copy = Table::of(&text).ok();
                let copy = copy.map(|table| Box::new(KeptCopy { sha256, table }));
                (None, Some(Did::Kept(list, copy)))
            }
            Self::Read(list, text, None) => match Table::of(&text) {
                Ok(table) => (
                    Some(Self::Keep(list, text)),
                    Some(Did::Sent(list, Ok(Box::new(table)))),
                ),
                Err(why) => (None, Some(Did::Sent(list, Err(why)))),
            },
            Self::Keep(list, text) => {
                if let Some(kept) = kept {
                    kept.write(world, list, &text);
                }
                (None, None)
            }
        }
    }
}

impl Errands {
    /// For the lists of `world`, their copies in `kept`.
    #[must_use]
    pub fn new(world: String, kept: Option<Kept>) -> Self {
        Self {
            world,
            kept,
            #[cfg(not(target_arch = "wasm32"))]
            did: std::sync::mpsc::channel(),
            #[cfg(target_arch = "wasm32")]
            steps: VecDeque::new(),
            left: 0,
        }
    }

    /// Sets off on `errand`; what it brings comes from [`Self::poll`].
    pub fn send(&mut self, errand: Errand) {
        self.left += 1;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let unstarted = match &errand {
                Errand::Kept(list) => Did::Kept(*list, None),
                Errand::Sent(list, _) => {
                    Did::Sent(*list, Err("no thread started to read it".into()))
                }
            };
            let (world, kept, did) = (self.world.clone(), self.kept.clone(), self.did.0.clone());
            let spawned = std::thread::Builder::new()
                .name("world lists".to_owned())
                .spawn(move || {
                    let mut step = Some(Step::Start(errand));
                    while let Some(s) = step {
                        let (next, brought) = s.done(&world, kept.as_ref());
                        if let Some(d) = brought {
                            let _ = did.send(d);
                        }
                        step = next;
                    }
                });
            if spawned.is_err() {
                let _ = self.did.0.send(unstarted);
            }
        }
        #[cfg(target_arch = "wasm32")]
        self.steps.push_back(Step::Start(errand));
    }

    /// Whether every errand has brought what it went for, and nothing of one is left to the
    /// frame.
    #[must_use]
    pub fn done(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if !self.steps.is_empty() {
            return false;
        }
        self.left == 0
    }

    /// What an errand brought, when one has since the last frame.
    pub fn poll(&mut self) -> Option<Did> {
        #[cfg(not(target_arch = "wasm32"))]
        let brought = self.did.1.try_recv().ok();
        #[cfg(target_arch = "wasm32")]
        let brought = self.steps.pop_front().and_then(|step| {
            let (next, brought) = step.done(&self.world, self.kept.as_ref());
            if let Some(next) = next {
                self.steps.push_front(next);
            }
            brought
        });
        if brought.is_some() {
            self.left -= 1;
        }
        brought
    }
}

/// Where the copies of the worlds' lists are kept: a file for each world and list in a folder of
/// the client's cache ([`crate::platform::files::cache_dir`]).
#[derive(Debug, Clone)]
pub struct Kept {
    dir: PathBuf,
}

/// The files kept at most: past them all are let go of, and each world's come again when it is
/// next played.
const MOST_FILES: usize = 128;

impl Kept {
    /// The client's own cache's; `None` where it keeps none.
    #[must_use]
    pub fn in_cache() -> Option<Self> {
        Some(Self::in_folder(
            crate::platform::files::cache_dir()?.join("world-lists"),
        ))
    }

    /// Those in `dir`.
    #[must_use]
    pub fn in_folder(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// `list`'s file, for the world the travel knows as `world`.
    #[must_use]
    pub fn file(&self, world: &str, list: WorldList) -> PathBuf {
        let list = match list {
            WorldList::Portals => "portals",
            WorldList::Places => "places",
        };
        self.dir
            .join(format!("{}-{list}.tsv", super::file_name(world)))
    }

    /// The copy of `world`'s `list`, if there is one.
    #[must_use]
    pub fn read(&self, world: &str, list: WorldList) -> Option<String> {
        crate::platform::files::read_to_string(&self.file(world, list)).ok()
    }

    /// Keeps `text` as `world`'s `list`. One that can't be written is only fetched again.
    pub fn write(&self, world: &str, list: WorldList, text: &str) {
        use crate::platform::files;
        let path = self.file(world, list);
        let there = files::list(&self.dir).unwrap_or_default();
        if there.len() >= MOST_FILES && !there.contains(&path) {
            for f in there {
                let _ = files::remove_file(&f);
            }
        }
        if let Err(e) = files::make_dirs(&self.dir).and_then(|()| files::replace(&path, text)) {
            tracing::debug!("a world's list was not kept: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (how the client reads a world's lists: when it asks, what it takes)
    use super::*;

    /// `text` as a zlib stream of one stored block.
    fn packed(text: &str) -> Vec<u8> {
        let n = u16::try_from(text.len()).unwrap();
        let (mut a, mut b) = (1u32, 0u32);
        for c in text.bytes() {
            a = (a + u32::from(c)) % 65_521;
            b = (b + a) % 65_521;
        }
        let mut out = vec![0x78, 0x01, 0x01];
        out.extend(n.to_le_bytes());
        out.extend((!n).to_le_bytes());
        out.extend(text.bytes());
        out.extend((b << 16 | a).to_be_bytes());
        out
    }

    /// The answers a server gives for `text` in parts of at most `part` bytes.
    fn parts(list: WorldList, text: &str, part: usize) -> Vec<WorldListAnswer> {
        let packed = packed(text);
        let chunks: Vec<_> = packed.chunks(part).collect();
        chunks
            .iter()
            .enumerate()
            .map(|(i, bytes)| WorldListAnswer {
                list,
                index: u32::try_from(i).unwrap(),
                status: WorldListStatus::Part,
                count: u32::try_from(chunks.len()).unwrap(),
                size: u32::try_from(text.len()).unwrap(),
                sha256: record_hash(text.as_bytes()),
                bytes: bytes.to_vec(),
            })
            .collect()
    }

    fn none(_: WorldList) -> Option<[u8; 32]> {
        None
    }

    #[test]
    fn a_part_is_asked_for_once_the_last_has_come_and_no_faster_than_the_rate() {
        let text = "one two three four five six seven eight nine ten";
        let parts = parts(WorldList::Portals, text, 20);
        assert!(parts.len() > 2);
        let mut r = ListReading::new(none);
        assert_eq!(r.ask(0.0).map(|q| q.index), Some(0));
        assert_eq!(r.ask(1.0), None, "the first has not come");
        assert_eq!(r.answer(1.0, &parts[0]), Ok(None));
        let next = r.ask(1.0).expect("the next at once");
        assert_eq!((next.index, next.sha256), (1, parts[0].sha256));
        assert_eq!(r.answer(1.01, &parts[1]), Ok(None));
        assert_eq!(r.ask(1.01), None, "too soon after the last");
        assert_eq!(r.ask(1.06).map(|q| q.index), Some(2));
    }

    #[test]
    fn an_answer_to_another_question_is_passed_over_and_an_unanswered_one_asked_again() {
        let parts = parts(WorldList::Portals, "a list", 4);
        let mut r = ListReading::new(none);
        assert_eq!(r.answer(0.0, &parts[0]), Ok(None), "nothing asked");
        let first = r.ask(0.0);
        assert!(first.is_some());
        assert_eq!(r.answer(0.1, &parts[1]), Ok(None), "another part");
        assert_eq!(r.ask(ANSWER_WITHIN - 0.1), None);
        assert_eq!(r.ask(ANSWER_WITHIN), first, "the same again");
        // A server that never answers is let be.
        let mut now = ANSWER_WITHIN;
        let mut asked = 0;
        while !r.done() {
            now += ANSWER_WITHIN;
            asked += u32::from(r.ask(now).is_some());
            assert!(asked <= 2 * TRIES);
        }
        assert_eq!(r.ask(now + 100.0), None);
    }

    #[test]
    fn a_list_not_made_yet_is_asked_for_again_in_a_while() {
        let mut r = ListReading::new(none);
        for status in [WorldListStatus::NotYet, WorldListStatus::TooSoon] {
            let q = r.ask(10.0).expect("asked");
            let not_yet = WorldListAnswer::without_part(&q, status);
            assert_eq!(r.answer(10.0, &not_yet), Ok(None));
            assert_eq!(r.ask(10.0 + AGAIN - 0.1), None);
            let again = r.ask(10.0 + AGAIN).expect("asked again");
            assert_eq!(again, q);
            r = ListReading::new(none);
        }
    }

    #[test]
    fn a_list_that_changes_on_its_way_is_read_again_from_its_start() {
        let old = parts(WorldList::Portals, "the list as it was", 10);
        let new = parts(WorldList::Portals, "as it is", 100);
        let mut r = ListReading::new(none);
        r.ask(0.0);
        r.answer(0.0, &old[0]).unwrap();
        let q = r.ask(1.0).unwrap();
        r.answer(
            1.0,
            &WorldListAnswer::without_part(&q, WorldListStatus::Changed),
        )
        .unwrap();
        let q = r.ask(2.0).unwrap();
        assert_eq!((q.index, q.sha256), (0, [0; 32]));
        let got = r.answer(2.0, &new[0]).unwrap().expect("whole");
        let sent = got.sent.expect("sent, not kept");
        assert_eq!(sent.text().as_deref(), Ok("as it is"));
    }

    #[test]
    fn a_list_that_is_not_what_the_server_named_is_given_up_and_the_next_read() {
        let good = parts(WorldList::Portals, "the list", 100).remove(0);
        let damaged = |change: fn(&mut WorldListAnswer)| {
            let mut a = good.clone();
            change(&mut a);
            a
        };
        for bad in [
            damaged(|a| a.sha256[0] ^= 1),
            damaged(|a| a.bytes.clear()),
            damaged(|a| a.bytes[3] ^= 0xFF),
            damaged(|a| a.size += 1),
            damaged(|a| a.size = MOST_TEXT + 1),
        ] {
            let mut r = ListReading::new(none);
            r.ask(0.0);
            let reads = r.answer(0.0, &bad).and_then(|got| match got {
                Some(got) => got.sent.expect("sent").text().map(Some),
                None => Ok(None),
            });
            assert!(reads.is_err(), "{bad:?}");
            assert_eq!(r.ask(1.0).map(|q| q.list), Some(WorldList::Places));
        }
    }

    /// What `errand` brings, waited for.
    fn brings(errands: &mut Errands, errand: Errand) -> Did {
        errands.send(errand);
        let until = std::time::Duration::from_secs(60);
        let did = errands.did.1.recv_timeout(until).expect("it comes back");
        errands.left -= 1;
        did
    }

    #[test]
    fn a_list_sent_is_read_and_kept_and_the_copy_is_named_by_its_own_hash() {
        const TEXT: &str = "dereth-places-store\t1\nworld\tS\n\
place\ttown\tpublished\t-\tKehan\t0x76970012 54.000 38.000 58.350\t0\t0\t-\t-\n";
        let scratch = dereth_dat::testing::ScratchDir::new("world-lists-errands").unwrap();
        let kept = Kept::in_folder(scratch.path().join("lists"));
        let mut errands = Errands::new("S@h:9000".into(), Some(kept.clone()));
        let list = WorldList::Places;
        let Did::Kept(_, None) = brings(&mut errands, Errand::Kept(list)) else {
            panic!("nothing kept yet");
        };
        let packed = |text: &str| Packed {
            sha256: record_hash(text.as_bytes()),
            size: u32::try_from(text.len()).unwrap(),
            bytes: packed(text),
        };
        let Did::Sent(_, Ok(table)) = brings(&mut errands, Errand::Sent(list, packed(TEXT))) else {
            panic!("the list reads");
        };
        assert!(matches!(*table, Table::Places(t) if t.places().len() == 1));
        // The file is written after the list is handed over.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while kept.read("S@h:9000", list).is_none() {
            assert!(std::time::Instant::now() < until, "it is never kept");
            std::thread::yield_now();
        }
        let Did::Kept(_, Some(copy)) = brings(&mut errands, Errand::Kept(list)) else {
            panic!("the copy reads");
        };
        assert_eq!(copy.sha256, record_hash(TEXT.as_bytes()));
        // One that is no list is not kept, and a copy that is none is as if there were none.
        let bad = brings(
            &mut errands,
            Errand::Sent(WorldList::Portals, packed("no list")),
        );
        assert!(matches!(bad, Did::Sent(_, Err(_))));
        assert_eq!(kept.read("S@h:9000", WorldList::Portals), None);
        kept.write("S@h:9000", list, "no list");
        let none = brings(&mut errands, Errand::Kept(list));
        assert!(matches!(none, Did::Kept(_, None)));
        assert!(errands.done());
    }

    #[test]
    fn the_copies_are_kept_apart_by_world_and_list_and_a_damaged_one_reads_as_another_list() {
        let scratch = dereth_dat::testing::ScratchDir::new("world-lists-kept").unwrap();
        let kept = Kept::in_folder(scratch.path().join("lists"));
        assert_eq!(kept.read("A@h:9000", WorldList::Portals), None);
        kept.write("A@h:9000", WorldList::Portals, "a's portals");
        kept.write("A@h:9000", WorldList::Places, "a's places");
        kept.write("B@h:9000", WorldList::Portals, "b's portals");
        assert_eq!(
            kept.read("A@h:9000", WorldList::Portals).as_deref(),
            Some("a's portals")
        );
        assert_eq!(
            kept.read("A@h:9000", WorldList::Places).as_deref(),
            Some("a's places")
        );
        // The question names what the file holds now, so a damaged one is sent again.
        let file = kept.file("A@h:9000", WorldList::Portals);
        std::fs::write(file, "a's portals, damaged").unwrap();
        assert_eq!(
            kept.read("A@h:9000", WorldList::Portals).as_deref(),
            Some("a's portals, damaged")
        );
        // Past the most files kept, they make way.
        for n in 0..MOST_FILES {
            kept.write(&format!("W{n}@h:9000"), WorldList::Portals, "w");
        }
        let there = std::fs::read_dir(scratch.path().join("lists")).unwrap();
        assert!(there.count() <= MOST_FILES);
        let last = format!("W{}@h:9000", MOST_FILES - 1);
        assert!(kept.read(&last, WorldList::Portals).is_some());
    }
}
