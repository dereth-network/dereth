//! The thread a person's changes belong to. It does what they ask, one thing after another, and
//! answers each with a new [`Picture`]: a typed value is in the picture before the frame that
//! typed it is over, and a rule over five thousand things keeps nobody waiting.
//!
//! It keeps them on disk as one of the person's pieces of work ([`crate::shelf`]).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lyceum_annals::change::{did_to, new_id, About};
use lyceum_annals::repository::{Whose, RELEASE};
use lyceum_annals::rounds::begin_alike;
use lyceum_annals::writing::replace;
use lyceum_annals::{
    save, Act, Answer, Change, Checked, Holds, ItemId, Reason, Unwritten, Verdict, View, Words,
    Work,
};
use lyceum_window::Waker;
use rayon::prelude::*;

use crate::bring::numbered;
use crate::files::There;
use crate::left::Left;
use crate::made::Made;
use crate::page::Page;
use crate::shelf::{self, Held, Piece, Which};
use crate::theirs::Theirs;
use crate::world::World;

/// How long nothing is asked before the changes are kept on disk.
const REST: Duration = Duration::from_millis(400);

/// How long after they couldn't be kept that is tried again.
pub const TRIES: Duration = Duration::from_secs(5);

/// The world with a person's changes in, as one thing they did left it. It never changes: the next
/// thing they do makes another.
#[derive(Debug)]
pub struct Picture {
    pub world: Arc<World>,
    pub work: Work,
    /// What the changes are called together, and whose they are.
    pub about: Arc<About>,
    /// What someone sent, when the first of the changes are theirs.
    pub theirs: Option<Arc<Theirs>>,
    /// What things are called with the changes in.
    pub words: Arc<Words>,
    pub(crate) made: Arc<Made>,
    /// Which picture it is: a later one has a higher number.
    pub revision: u64,
}

/// The numbers of the pictures without the changes begin here.
const WITHOUT: u64 = 1 << 63;

impl Picture {
    /// The changes were made of the person's own copy: there is nobody to ask or to answer.
    #[must_use]
    pub fn is_own(&self) -> bool {
        self.theirs.as_ref().is_some_and(|t| t.own)
    }

    pub(crate) fn of(
        world: &Arc<World>,
        work: &Work,
        about: &Arc<About>,
        theirs: Option<Arc<Theirs>>,
        revision: u64,
    ) -> Self {
        let work = work.clone();
        let words = world.annals.words().with(&work.over(&world.annals));
        Self {
            world: Arc::clone(world),
            work,
            about: Arc::clone(about),
            theirs,
            words: Arc::new(words),
            made: Arc::default(),
            revision,
        }
    }

    /// The world with the changes in.
    #[must_use]
    pub fn view(&self) -> View<'_> {
        self.work.over(&self.world.annals)
    }

    /// The world with only the changes before the one with the number `n` in.
    #[must_use]
    pub fn before(&self, n: usize) -> Self {
        let work = self.work.before(n);
        Self::of(&self.world, &work, &self.about, None, self.revision)
    }

    /// The world without any of the changes, as it is beside this.
    #[must_use]
    pub fn without(&self) -> Self {
        let revision = self.revision | WITHOUT;
        Self::of(
            &self.world,
            &self.work.emptied(),
            &self.about,
            None,
            revision,
        )
    }
}

/// Something a person asks of their changes.
#[derive(Clone, Debug)]
pub enum Order {
    /// Do this.
    Do(Act),
    /// Do this in the place of the last thing done: a hand still moving.
    Again(Act),
    Undo,
    Redo,
    /// Put this in the place of the change with this number.
    Change(usize, Act),
    /// Leave the changes with these numbers out.
    Drop(Vec<usize>),
    /// Make the changes with these numbers one.
    Join(Vec<usize>),
    /// Say which stands of fields someone else has changed too, each by its change, its thing and
    /// its name: the person's, or (`false`) theirs.
    Settle(Vec<(usize, String, String)>, bool),
    /// Call each of these changes so, and give it this reason.
    Explain(Vec<(usize, String, Reason)>),
    /// The reason of every change that gives none of its own.
    Say(Reason),
    /// What the changes are called together, and whose they are.
    About(Box<About>),
    /// Say these of changes someone sent, each of the change with its number.
    Judge(Vec<(usize, Verdict)>),
    /// Say nothing of these any more.
    Unjudge(Vec<(usize, Verdict)>),
    /// Say this to all of what someone sent.
    Reply(String),
    /// Make the file that answers what someone sent.
    Answer,
    /// Make the file to send; one that isn't finished says nothing of what was agreed to.
    Save {
        finished: bool,
    },
    /// Write the changes into the world's own files. Nothing is done after that: the world is to
    /// be read again. What the person hasn't `seen` that is wrong with them is told first
    /// ([`News::Asks`]), and nothing is written.
    Write {
        seen: bool,
    },
    /// Put the piece of work away, with those that are over. Nothing is done to it after that.
    Away,
    /// Keep the changes on disk at once, and tell this whether they are.
    Keep(Sender<Result<(), String>>),
}

impl Order {
    /// Only goes back or forth among what was done, which does no harm however often.
    pub(crate) const fn is_step(&self) -> bool {
        matches!(self, Self::Undo | Self::Redo)
    }
}

/// Something the thread has to say.
#[derive(Clone, Debug)]
pub enum News {
    /// The changes are others now.
    Changed {
        picture: Arc<Picture>,
        /// The things that may read otherwise.
        touched: Vec<ItemId>,
        order: Order,
    },
    /// The order was done, and nothing is otherwise.
    Nothing(Order),
    /// The order can't be done, and why.
    Refused(Order, String),
    /// What becomes of the last thing done.
    Became(Became),
    /// The file to send is there.
    Saved(Arc<Saved>),
    /// The file that answers what someone sent is there.
    Answered(PathBuf),
    /// The changes are in the world's files.
    Wrote(Wrote),
    /// Something is wrong with the changes that the person is to see first: nothing was written.
    Asks,
    /// The world's files are others than those that were read: nothing was written.
    Moved,
    /// Only a part of the changes is in the world's files: nothing more is done here.
    Halfway,
    /// The piece of work is put away.
    Away,
    /// The changes can't be kept on disk, and why.
    NotKept(String),
    /// They are on disk now, after they couldn't be.
    Kept,
}

/// What becomes of a change: how long it holds, and what it makes wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Became {
    /// The number of the change.
    pub act: usize,
    pub holds: Holds,
    pub checked: Checked,
}

/// A file made to be sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    pub finished: bool,
    /// What it says of the changes, as they read in the world that is open.
    pub about: About,
    pub work: toml::Table,
}

/// Changes that were written into a world's files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wrote {
    /// The piece of work they were.
    pub name: String,
    pub title: String,
    /// The folders of the world files were written in, and how many in each.
    pub folders: Vec<(String, usize)>,
    /// What a commit of them says.
    pub message: String,
    /// Where the changes themselves are kept from here on.
    pub kept: Option<PathBuf>,
    /// The answer to whoever sent them.
    pub answer: Option<PathBuf>,
}

/// A person's changes as they left them.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub work: Work,
    pub about: About,
    /// What someone sent, when the first of the changes are theirs.
    pub theirs: Option<Arc<Theirs>>,
    /// The file last made of them to be sent, and the last answer to one.
    pub saved: Option<Arc<Saved>>,
    pub answer: Option<Arc<Answer>>,
    /// How many values they set read otherwise now than when they did.
    pub moved: usize,
    /// The piece of work they are, open here; without a folder of the person's there is none.
    pub held: Option<Held>,
    /// The person's other pieces of work.
    pub others: Vec<Piece>,
    /// What the person is to know of their other pieces of work.
    pub said: Vec<String>,
    /// The page to begin at, when that isn't where they left off.
    pub opens: Option<Page>,
    pub left: Left,
}

impl Kept {
    /// The piece of work `which` says, of those in the person's `folder`, over `world`. Without a
    /// folder it begins with nothing.
    pub fn read(folder: Option<&Path>, which: &Which, world: &Arc<World>) -> Result<Self, String> {
        let annals = &world.annals;
        let left = folder.map(Left::read).unwrap_or_default();
        let mut said = Vec::new();
        let make = |held: Option<&Held>, change: Option<Change>| {
            let new = change.is_none();
            let change = change.unwrap_or_default();
            let came = held.and_then(Held::came);
            let theirs = || {
                let theirs = came.map(|file| Theirs::read(world, &file)).transpose();
                theirs.map(|t| t.map(Arc::new))
            };
            let theirs = theirs()?;
            // What of it the world has by now, as whoever sent it said when they did, isn't done
            // a second time.
            let sent = match &theirs {
                Some(t) => Some((Arc::clone(&t.came), t.base.work.acts().len())),
                None => held
                    .and_then(|h| shelf::sent(&h.sent(), &change.about))
                    .map(|(_, sent)| {
                        let alike = begin_alike(&sent.work, &change.work);
                        (Arc::new(sent.outcome(annals)), alike)
                    }),
            };
            let (came, sent) = sent.unwrap_or_default();
            let (work, moved) = match change.work.is_empty() {
                true => <_>::default(),
                false => Work::of_sent(annals, &change.work, &came, sent)?,
            };
            Ok((change, work, moved, theirs, new))
        };
        let (held, (kept, mut work, moved, theirs, new)) = match folder {
            Some(f) => {
                let make = |held: &Held, change| make(Some(held), change);
                let (held, made) =
                    Held::take((f, annals.root()), which, &left.piece, &make, &mut said)?;
                (Some(held), made)
            }
            None => (None, make(None, None)?),
        };
        let mut about = kept.about;
        // Who has said how they want to be named needn't say it again.
        if work.acts().len() == 0 && about.credit.is_empty() {
            about.credit.clone_from(&left.taste.credit);
        }
        work.sign(&about.credit);
        if about.id.is_empty() {
            let new = held.as_ref().filter(|_| new);
            about.id = new.map_or_else(new_id, |h| h.name.clone());
        }
        let sent = held.as_ref().and_then(|h| shelf::sent(&h.sent(), &about));
        let own = held.as_ref().filter(|_| theirs.is_none());
        let answer = own.and_then(|h| h.answered(&about)).map(Arc::new);
        let saved = sent.map(|(path, made)| Saved {
            path,
            finished: made.about.terms.is_some(),
            about: about.clone(),
            // The same changes read otherwise when the world has moved on, and are the same still.
            work: if made.work == kept.work {
                work.table()
            } else {
                made.work
            },
        });
        Ok(Self {
            work,
            saved: saved.map(Arc::new),
            answer,
            about,
            // Of what someone sent, its page says so.
            moved: if theirs.is_some() { 0 } else { moved.len() },
            opens: theirs.is_some().then_some(Page::Review),
            theirs,
            others: held.as_ref().map(Held::others).unwrap_or_default(),
            held,
            said,
            left,
        })
    }

    /// `answer` to it has come: that is what the person wants to see.
    pub fn answered(&mut self, answer: Answer) {
        self.answer = Some(Arc::new(answer));
        self.opens = Some(Page::Answer);
    }
}

/// Where the thread leaves what it has to say.
#[derive(Default)]
struct Post {
    held: Mutex<Letters>,
    came: Condvar,
}

#[derive(Default)]
struct Letters {
    news: VecDeque<News>,
    /// How many orders aren't answered.
    open: usize,
    /// What becomes of the last change is still to be said.
    telling: bool,
}

impl Post {
    fn hold(&self) -> MutexGuard<'_, Letters> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The thread a person's changes belong to, for as long as this is held.
pub struct Doer {
    orders: Option<Sender<Order>>,
    post: Arc<Post>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Doer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Doer")
            .field("waits", &self.waits())
            .finish_non_exhaustive()
    }
}

impl Doer {
    /// Starts it with the changes `kept` over `world`, which it keeps whenever they have changed.
    /// The first picture is there at once.
    ///
    /// # Errors
    /// No thread to be had.
    pub(crate) fn start(
        world: &Arc<World>,
        kept: Kept,
        files: There,
        tries: Duration,
        waker: Waker,
    ) -> Result<(Self, Arc<Picture>), String> {
        let Kept {
            work,
            about,
            theirs,
            saved,
            held,
            ..
        } = kept;
        if let Some(held) = &held {
            let _ = world.store.set(held.art());
        }
        let first = Arc::new(Picture::of(world, &work, &Arc::new(about), theirs, 0));
        let post = Arc::new(Post::default());
        let (orders, asked) = mpsc::channel();
        let mut worker = Worker {
            world: Arc::clone(world),
            work,
            last: Arc::clone(&first),
            held,
            saved,
            over: false,
            unkept: false,
            told: None,
            files,
            tries,
            post: Arc::clone(&post),
            waker,
        };
        let thread = std::thread::Builder::new()
            .name("lyceum changes".to_owned())
            .spawn(move || worker.run(&asked))
            .map_err(|e| format!("couldn't start editing: {e}"))?;
        let doer = Self {
            orders: Some(orders),
            post,
            thread: Some(thread),
        };
        Ok((doer, first))
    }

    /// Asks for `order`, after those asked before it.
    pub fn ask(&self, order: Order) {
        self.post.hold().open += 1;
        let sent = self.orders.as_ref().is_some_and(|o| o.send(order).is_ok());
        if !sent {
            let mut held = self.post.hold();
            held.open -= 1;
            let why = "changes aren't being saved anymore. Restart Lyceum.".to_owned();
            held.news.push_back(News::NotKept(why));
        }
    }

    /// Whether something asked for isn't done yet, or there is news of it to hear.
    #[must_use]
    pub fn waits(&self) -> bool {
        let held = self.post.hold();
        held.open > 0 || !held.news.is_empty()
    }

    /// Whether it is still finding out what becomes of the last change, which is there already.
    #[must_use]
    pub fn tells(&self) -> bool {
        self.post.hold().telling
    }

    /// What there is to say, waiting at most `patience` until everything asked for is done.
    pub fn news(&self, patience: Duration) -> Vec<News> {
        let until = Instant::now() + patience;
        let mut held = self.post.hold();
        while held.open > 0 {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                break;
            };
            let woken = self.post.came.wait_timeout(held, left);
            held = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        held.news.drain(..).collect()
    }
}

impl Drop for Doer {
    /// Waits until everything asked for is done and kept.
    fn drop(&mut self) {
        self.orders = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The thread's own side.
struct Worker {
    world: Arc<World>,
    work: Work,
    /// The last picture made of it.
    last: Arc<Picture>,
    /// The piece of work they are; none when nothing is kept.
    held: Option<Held>,
    /// The file last made to be sent.
    saved: Option<Arc<Saved>>,
    /// The changes are in the world's files, or put away: there is nothing left to do here.
    over: bool,
    /// Something of the changes isn't on disk.
    unkept: bool,
    /// Why they can't be kept, as the person was told.
    told: Option<String>,
    /// The months' files, once there are any.
    files: There,
    /// How long after that it is tried again.
    tries: Duration,
    post: Arc<Post>,
    waker: Waker,
}

impl Worker {
    fn run(&mut self, orders: &Receiver<Order>) {
        // The changes are to be kept when nothing is asked for so long; and whose outcome nobody was
        // told yet.
        let mut rests = None;
        let mut untold: Option<(Option<usize>, Vec<ItemId>)> = None;
        let mut after = None;
        loop {
            let next = match after.take().map_or_else(|| orders.try_recv(), Ok) {
                Ok(order) => Ok(order),
                Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
                Err(TryRecvError::Empty) => {
                    if let Some((act, items)) = untold.take() {
                        self.tell(act, &items);
                        continue;
                    }
                    match rests {
                        Some(rest) => orders.recv_timeout(rest),
                        None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    }
                }
            };
            match next {
                Ok(Order::Judge(first)) => {
                    // What is to be done again for one verdict is done once for all that wait.
                    let mut all = vec![first];
                    after = loop {
                        match orders.try_recv() {
                            Ok(Order::Judge(next)) => all.push(next),
                            other => break other.ok(),
                        }
                    };
                    if self.judge(all) {
                        (rests, self.unkept, untold) = (Some(REST), true, None);
                    }
                }
                Ok(order) => {
                    let of = match order {
                        Order::Change(n, _) => Some(n),
                        _ => None,
                    };
                    if let Some(touched) = self.obey(order) {
                        (rests, self.unkept) = (Some(REST), true);
                        untold = Some((of, touched));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    rests = self.keep().is_err().then_some(self.tries);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = self.keep();
                    return;
                }
            }
        }
    }

    /// Does `order` and says so; the things that may read otherwise, when something changed.
    fn obey(&mut self, order: Order) -> Option<Vec<ItemId>> {
        if self.over {
            if let Order::Keep(kept) = &order {
                let _ = kept.send(Ok(()));
            }
            self.say(News::Nothing(order), true);
            return None;
        }
        match order {
            Order::Keep(ref kept) => {
                let _ = kept.send(self.keep());
                self.say(News::Nothing(order), true);
                return None;
            }
            Order::Save { finished } => return self.send(order, finished),
            Order::Answer => {
                let news = match self.answer() {
                    Ok(path) => News::Answered(path),
                    Err(why) => News::Refused(order, why),
                };
                let refused = matches!(news, News::Refused(..));
                self.say(news, refused);
                if !refused {
                    self.say(News::Nothing(Order::Answer), true);
                }
                return None;
            }
            // What was typed was no change.
            Order::Write { .. } if self.work.acts().len() == 0 => {}
            Order::Write { seen: false } if self.asks() => {
                self.say(News::Asks, false);
                self.say(News::Nothing(order), true);
                return None;
            }
            Order::Write { .. } | Order::Away => {
                let done = if matches!(order, Order::Away) {
                    self.away().map(|_| News::Away).map_err(Unwritten::Failed)
                } else {
                    self.write().map(News::Wrote)
                };
                let news = match done {
                    Ok(done) => {
                        self.over = true;
                        self.say(done, false);
                        News::Nothing(order)
                    }
                    Err(Unwritten::Moved) => {
                        self.say(News::Moved, false);
                        News::Nothing(order)
                    }
                    Err(Unwritten::Failed(why)) => News::Refused(order, why),
                    Err(Unwritten::Halfway(_)) => {
                        self.over = true;
                        self.say(News::Halfway, false);
                        News::Nothing(order)
                    }
                };
                self.say(news, true);
                return None;
            }
            _ => {}
        }
        let annals = &self.world.annals;
        let mut about = Arc::clone(&self.last.about);
        let work = &mut self.work;
        let last = |w: &Work| w.items_of(w.acts().len().saturating_sub(1));
        let done: Result<Option<Vec<ItemId>>, String> = match &order {
            Order::Do(act) => {
                let (n, before) = (work.acts().len(), last(work));
                let act = numbered(&self.world, work, &self.files, act.clone());
                let done = act.and_then(|act| work.act_on(annals, act));
                done.map(|did| {
                    // It may have become a part of the act before it, or undone that.
                    let mut touched = Vec::new();
                    if work.acts().len() >= n {
                        touched = last(work);
                    }
                    if work.acts().len() <= n {
                        touched.extend(before);
                    }
                    did.then_some(touched)
                })
            }
            Order::Again(act) => {
                let mut touched = last(work);
                work.act_again(annals, act.clone()).map(|did| {
                    if did {
                        touched.extend(last(work));
                    }
                    Some(touched)
                })
            }
            Order::Undo => Ok(work.undo(annals)),
            Order::Redo => Ok(work.redo(annals)),
            Order::Change(n, act) => {
                let mut touched = work.items_of(*n);
                work.change_act(annals, *n, act.clone()).map(|()| {
                    touched.extend(work.items_of(*n));
                    Some(touched)
                })
            }
            Order::Drop(all) => {
                let there = all.iter().any(|n| *n < work.acts().len());
                Ok(there.then(|| work.drop_acts(annals, all)))
            }
            Order::Join(all) => {
                let joined = work.join(annals, all);
                joined.map(|touched| (!touched.is_empty()).then_some(touched))
            }
            Order::Settle(all, mine) => Ok(Some(work.settle(annals, all, *mine))),
            Order::Unjudge(all) => Ok(Some(work.unjudge(annals, all))),
            Order::Reply(text) => {
                work.say_back(text);
                Ok(Some(Vec::new()))
            }
            Order::Explain(all) => {
                work.explain_all(all);
                Ok(Some(Vec::new()))
            }
            Order::Say(why) => {
                work.say(why.clone());
                Ok(Some(Vec::new()))
            }
            Order::About(now) => {
                about = Arc::new((**now).clone());
                work.sign(&about.credit);
                Ok(Some(Vec::new()))
            }
            Order::Save { .. }
            | Order::Answer
            | Order::Write { .. }
            | Order::Away
            // These are done together (`judge`).
            | Order::Judge(_)
            | Order::Keep(_) => Ok(None),
        };
        let (news, touched) = match done {
            Ok(Some(mut touched)) => {
                touched.sort_unstable();
                touched.dedup();
                (self.now(&about, touched.clone(), order), Some(touched))
            }
            Ok(None) => (News::Nothing(order), None),
            Err(why) => (News::Refused(order, why), None),
        };
        self.say(news, true);
        touched
    }

    /// Says verdicts of what someone sent, one after the other; whether there were any to say.
    fn judge(&mut self, mut all: Vec<Vec<(usize, Verdict)>>) -> bool {
        let Some(last) = all.pop().map(Order::Judge) else {
            return false;
        };
        let news = |order| News::Nothing(order);
        if self.over {
            let all = all.into_iter().map(Order::Judge).chain([last]);
            all.for_each(|order| self.say(news(order), true));
            return false;
        }
        let steps: Vec<&[(usize, Verdict)]> = (all.iter().map(Vec::as_slice))
            .chain([match &last {
                Order::Judge(all) => all.as_slice(),
                _ => &[],
            }])
            .collect();
        let touched = self.work.judge_each(&self.world.annals, &steps);
        drop(steps);
        for order in all {
            self.say(news(Order::Judge(order)), true);
        }
        let about = Arc::clone(&self.last.about);
        let news = self.now(&about, touched, last);
        self.say(news, true);
        true
    }

    /// The next picture, and that `order` made it.
    fn now(&mut self, about: &Arc<About>, touched: Vec<ItemId>, order: Order) -> News {
        let next = self.last.revision + 1;
        // What is only said of the changes leaves the world as it is.
        let says = matches!(
            order,
            Order::Say(_)
                | Order::About(_)
                | Order::Reply(_)
                | Order::Explain(_)
                | Order::Save { .. }
        );
        let now = if says {
            self.last.again(&self.work, about)
        } else {
            let theirs = self.last.theirs.clone();
            Picture::of(&self.world, &self.work, about, theirs, next)
        };
        self.last = Arc::new(now);
        News::Changed {
            picture: Arc::clone(&self.last),
            touched,
            order,
        }
    }

    /// Makes the file to send, unless it is there and nothing has changed since.
    fn send(&mut self, order: Order, finished: bool) -> Option<Vec<ItemId>> {
        if let Some(s) = &self.saved {
            let same = s.about == *self.last.about && s.work == self.work.table();
            if same && s.finished == finished && s.path.is_file() {
                let saved = Arc::clone(s);
                self.say(News::Saved(saved), false);
                self.say(News::Nothing(order), true);
                return None;
            }
        }
        match self.file(finished) {
            Ok(saved) => {
                let saved = Arc::new(saved);
                self.saved = Some(Arc::clone(&saved));
                let about = Arc::new(saved.about.clone());
                let news = self.now(&about, Vec::new(), order);
                self.say(News::Saved(saved), false);
                self.say(news, true);
                Some(Vec::new())
            }
            Err(why) => {
                self.say(News::Refused(order, why), true);
                None
            }
        }
    }

    /// The file to send, written.
    fn file(&self, finished: bool) -> Result<Saved, String> {
        if self.last.theirs.is_some() {
            return Err(
                "these are someone else's changes. You can review them, but not send them."
                    .to_owned(),
            );
        }
        if self.work.has_files() {
            return Err("your own looks and pictures can't be sent for review yet.".to_owned());
        }
        let held = self.held.as_ref();
        let held = held.ok_or("there's no folder to save it in")?;
        let about = self.last.about.sent(&self.world.home);
        let mut made = Change::of(&self.world.annals, &self.work, about.clone());
        if !finished {
            made.about.terms = None;
        }
        let path = held.sent().join(about.file_name());
        replace(&path, &made.file()?)?;
        Ok(Saved {
            path,
            finished,
            about,
            work: made.work,
        })
    }

    /// The file that answers what someone sent, written.
    fn answer(&self) -> Result<PathBuf, String> {
        let answer = self.last.answer().ok_or("there's nothing to review")?;
        self.keep_answer(&answer)
    }

    fn keep_answer(&self, answer: &Answer) -> Result<PathBuf, String> {
        let held = self.held.as_ref();
        let held = held.ok_or("there's no folder to save it in")?;
        let path = held.answer(&answer.file_name());
        replace(&path, &answer.file()?)?;
        Ok(path)
    }

    /// Whether something is wrong with the changes as they are: some can't be done or conflict with
    /// the world, or no server could be made of it with them in.
    fn asks(&self) -> bool {
        let told = self.last.told();
        !told.open().is_empty() || told.refused() > 0
    }

    /// Writes the changes into the world's files, and puts them away.
    fn write(&mut self) -> Result<Wrote, Unwritten> {
        // Before anything of the person's own is made over for it.
        if self.world.home.whose == Whose::Release {
            return Err(RELEASE.to_owned().into());
        }
        // What is written is what is kept of them: whoever ends this puts that away.
        self.keep()?;
        let held = self.held.as_ref();
        let held = held.ok_or_else(|| "there's no folder to save them in".to_owned())?;
        let annals = &self.world.annals;
        let about = &self.last.about;
        let answer = self.last.answer();
        let mut of = (**about).clone();
        if answer.is_none() {
            // Who keeps the world writes their own in, and needn't be thanked.
            of.credit.clear();
        }
        let message = self.last.told().message(&of, answer.as_ref());
        // First, for nothing is left to make it from once the changes are written.
        let path = answer.map(|a| self.keep_answer(&a)).transpose()?;
        // And with it what comes of them: when they are sent again, that is what the world has.
        let whole = Change {
            work: self.work.table(),
            ..Change::of(annals, &self.work, (**about).clone())
        };
        replace(&held.file(), whole.text().as_bytes())?;
        let files = self
            .work
            .over(annals)
            .write_with(&held.note(), Some(&held.art()))
            .inspect_err(|_| {
                if !held.note().exists() {
                    // Nothing of it is in the world.
                    let _ = replace(&held.file(), self.text().as_bytes());
                }
            })?;
        // From here on they are the world's. Kept as they are they would only be done again: when
        // they can't be put away now, that is seen to before the world is read.
        let kept = held.put_away(about, None).ok();
        Ok(Wrote {
            name: held.name.clone(),
            title: about.title.clone(),
            folders: save::folders(&files, annals.root()),
            message,
            kept,
            answer: path,
        })
    }

    /// Puts the piece of work with those that are over; the file it is in from then on.
    fn away(&self) -> Result<Option<PathBuf>, String> {
        let Some(held) = &self.held else {
            return Ok(None);
        };
        let text = self.text();
        held.put_away(&self.last.about, Some(&text)).map(Some)
    }

    /// Says what becomes of change `act`, or the last, which touched `items`.
    fn tell(&self, act: Option<usize>, items: &[ItemId]) {
        if items.is_empty() {
            return;
        }
        let view = self.last.view();
        let mut out = Became {
            act: act.unwrap_or(self.work.acts().len().saturating_sub(1)),
            ..Became::default()
        };
        let did: Vec<_> = items.par_iter().map(|i| did_to(&view, *i)).collect();
        let until = self.work.act(out.act).and_then(|a| a.until.as_ref());
        let until = until.and_then(|u| view.annals.layer(u));
        for d in did.iter().flatten() {
            let own = |l| Some(l) == until;
            out.holds.add(d.changed.item, &d.outlook, own);
        }
        out.checked = self.last.refs().check(&view, &self.last.words, items);
        self.say(News::Became(out), false);
    }

    /// The changes as they are kept.
    fn text(&self) -> String {
        let all = Change {
            about: (*self.last.about).clone(),
            work: self.work.table(),
            ..Change::default()
        };
        all.text()
    }

    /// Keeps what of the changes isn't on disk.
    fn keep(&mut self) -> Result<(), String> {
        let path = self.held.as_ref().map(Held::file);
        let Some(path) = path.filter(|_| self.unkept && !self.over) else {
            return Ok(());
        };
        let about = &self.last.about;
        let blank = self.work.acts().len() == 0
            && self.work.reason() == Reason::default()
            && (about.revision, about.title.trim()) == (0, "");
        let kept = if blank {
            // Nothing was done in it, or it was all undone.
            gone(&path)
        } else {
            replace(&path, self.text().as_bytes())
        };
        self.unkept = kept.is_err();
        let kept = kept.map_err(|why| format!("couldn't save your changes: {why}"));
        // It is said once, and once that it is over.
        let why = kept.as_ref().err().cloned();
        if self.told != why {
            self.told.clone_from(&why);
            self.say(why.map_or(News::Kept, News::NotKept), false);
        }
        kept
    }

    fn say(&self, news: News, answers: bool) {
        let mut held = self.post.hold();
        match &news {
            // Of what someone sent nothing more is told than its page does.
            News::Changed { touched, order, .. } => {
                held.telling = !touched.is_empty() && !matches!(order, Order::Judge(_));
            }
            News::Became(_) => held.telling = false,
            _ => {}
        }
        held.news.push_back(news);
        held.open -= usize::from(answers);
        drop(held);
        self.post.came.notify_all();
        self.waker.wake();
    }
}

/// The file at `path` taken away, if there is one.
fn gone(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}
