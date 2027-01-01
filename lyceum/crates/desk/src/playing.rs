//! The month a person plays in the real game while they work on it: what is played, how far it is,
//! and what became of the month since. It goes on whatever is shown in the window, and whichever
//! piece of work is open.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use lyceum_annals::{whole, Act, ItemId};
use lyceum_play::{Play, Programs, Rows, Seen, Stage, Wanted, Who};
use lyceum_window::Waker;

use crate::cast::{Cast, Member};
use crate::doer::Picture;
use crate::stands::Stand;
use crate::trip::Trip;
use crate::trying::{Heard, Talks, Tryout};
use crate::world::World;

/// What the months of a world are played with.
#[derive(Clone)]
pub struct Playing {
    /// The programs that make a month ready, open its world and are the game.
    pub programs: Arc<dyn Programs>,
    /// The world's file.
    pub world: PathBuf,
    /// The folder the played months are kept in.
    pub folder: PathBuf,
    /// The folder of the person's own characters; without one they have none.
    pub characters: Option<PathBuf>,
}

impl std::fmt::Debug for Playing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Playing")
            .field("world", &self.world)
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// What a person asks of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The month that is worked in, as it is by now; whether files that aren't on this computer
    /// may be downloaded for it.
    Month { fetch: bool },
    /// The person's own character of this name made anew in the month that is worked in: at once
    /// when it is played there, else when it is next.
    Reset(String),
    /// The same, their character at this place.
    At(Stand),
    /// This thing in it: taken along, or where it stands.
    See(ItemId),
    /// The game, which was closed, once more.
    Again,
    /// No more of it.
    Stop,
    /// What comes of a talk with a character, without the game.
    Talk(Box<Tryout>),
}

/// Plays months for the window, one at a time. Whichever room is open, it is the same.
#[derive(Debug)]
pub(crate) struct Player {
    play: Play,
    pub talks: Talks,
    pub cast: Cast,
    given: Playing,
    /// What was asked for last, unless it was stopped.
    of: RefCell<Option<Rc<Played>>>,
}

/// A month that is played, as it was when it was asked for.
#[derive(Debug)]
pub(crate) struct Played {
    /// The world as it was read, and the piece of work that was open.
    world: Weak<World>,
    piece: String,
    /// The month, by its place in that world, and what it is called.
    pub at: usize,
    id: String,
    pub month: String,
    acts: Vec<Act>,
    pub who: Who,
    /// What came along, by the classes' numbers, and what each is called.
    along: Vec<(u32, String)>,
    /// Where the character was put last.
    to: RefCell<Option<Stand>>,
    turn: Cell<u64>,
    /// When the game was asked for last.
    since: Cell<Instant>,
    /// What was counted of the changes since, for the last picture it was counted for.
    count: RefCell<(Weak<Picture>, usize)>,
}

impl Played {
    /// Whether it is of `world`, with the piece of work called `piece`.
    fn is_of(&self, world: &Arc<World>, piece: &str) -> bool {
        std::ptr::eq(self.world.as_ptr(), Arc::as_ptr(world)) && self.piece == piece
    }

    /// How many changes make the month another by now.
    fn count(&self, picture: &Arc<Picture>) -> usize {
        let mut count = self.count.borrow_mut();
        if !std::ptr::eq(count.0.as_ptr(), Arc::as_ptr(picture)) {
            let annals = &picture.world.annals;
            let n = picture.work.since(annals, &self.acts, self.at);
            *count = (Arc::downgrade(picture), n);
        }
        count.1
    }

    /// What the class with the number `class`, which came along, is called.
    pub fn called(&self, class: u32) -> String {
        let of = self.along.iter().find(|a| a.0 == class);
        of.map_or_else(|| class.to_string(), |a| a.1.clone())
    }
}

/// The month that is worked in, as it is to be played.
pub(crate) struct Going<'a> {
    pub picture: &'a Arc<Picture>,
    pub piece: &'a str,
    pub at: usize,
    /// The character, with what comes along.
    pub who: Who,
    pub along: Vec<(u32, String)>,
}

/// What there is to see of the game while a frame is laid out.
#[derive(Debug)]
pub(crate) struct Glance {
    pub seen: Seen,
    /// What is played; nothing when nothing is.
    pub of: Option<Rc<Played>>,
    /// Whether that is of the world and the piece of work that are open.
    pub ours: bool,
    /// How many changes were made to its month since.
    pub since: usize,
    /// What the person takes along, once that is known.
    pub trip: Option<Arc<Trip>>,
    /// Where what happened in the month's world is written down, once something did.
    pub log: Option<PathBuf>,
    /// The last talk that was tried.
    pub heard: Heard,
    /// The person's own characters, and what became of them in the month; nothing where they can't
    /// have any.
    pub cast: Option<Rc<Vec<Member>>>,
    /// Whether the character everybody has was made in the month.
    pub usual: bool,
}

impl Glance {
    /// Whether the month at `at` is the one that is played.
    pub fn is_here(&self, at: usize) -> bool {
        self.ours && self.of.as_ref().is_some_and(|p| p.at == at)
    }

    /// Whether it is being made or played, or can be gone on with at once.
    pub fn is_on(&self) -> bool {
        self.seen.stage.busy() || self.seen.stage.served()
    }

    /// How long it takes already, for something that is going on.
    pub fn takes(&self) -> Option<Duration> {
        let of = self.of.as_ref()?;
        self.seen.stage.busy().then(|| of.since.get().elapsed())
    }
}

/// What writes the artwork of the month at `at` that isn't saved; `None` when all of it is.
pub(crate) fn artwork(picture: &Arc<Picture>, at: usize) -> Option<Rows> {
    if !whole::has_artwork(&picture.view(), at) {
        return None;
    }
    let now = Arc::clone(picture);
    Some(Box::new(move |dir| {
        whole::write_artwork(&now.view(), at, dir, now.world.store.get())
    }))
}

impl Player {
    pub fn new(given: Playing, waker: &Waker) -> Self {
        let (programs, folder) = (Arc::clone(&given.programs), given.folder.clone());
        let waker = waker.clone();
        Self {
            talks: Talks::new(given.clone(), &waker),
            cast: Cast::new(given.characters.clone(), folder.clone()),
            play: Play::new(programs, folder, Arc::new(move || waker.wake())),
            given,
            of: RefCell::default(),
        }
    }

    /// What there is to see for `picture`, in which the piece of work called `piece` is.
    pub fn glance(&self, picture: &Arc<Picture>, piece: &str, trip: Option<Arc<Trip>>) -> Glance {
        let of = self.of.borrow().clone();
        let seen = self.play.seen();
        let seen = match &of {
            // What was stopped takes a moment to end, and what comes after it to begin.
            None => Seen::default(),
            Some(p) if p.turn.get() != seen.turn => Seen {
                stage: Stage::Writing,
                since: p.since.get(),
                ..Seen::default()
            },
            Some(_) => seen,
        };
        let ours = (of.as_ref()).is_some_and(|p| p.is_of(&picture.world, piece));
        let since = of.as_ref().filter(|_| ours).map_or(0, |p| p.count(picture));
        let log = of.as_ref().filter(|_| {
            let mut took = seen.took.iter();
            took.any(|t| t.0 == Stage::Making)
        });
        Glance {
            log: log.map(|p| self.given.folder.join(&p.id).join("server.log")),
            seen,
            of,
            ours,
            since,
            trip,
            heard: self.talks.heard(picture, piece),
            cast: None,
            usual: false,
        }
    }

    /// Whether what is played, or about to be, is `going` as it is.
    fn is(&self, going: &Going<'_>) -> bool {
        let of = self.of.borrow();
        let Some(p) = of.as_ref() else { return false };
        let glance = self.glance(going.picture, going.piece, None);
        glance.is_on()
            && glance.is_here(going.at)
            && glance.since == 0
            && going.who.is_still(&p.who)
    }

    /// Plays `going`, its character put `to` a place. When it is played as it is already, the
    /// character is only put there, in the game opened again if it was closed; but not when it is
    /// to be made `anew`.
    pub fn play(&self, going: Going<'_>, to: Option<Stand>, fetch: bool, anew: bool) -> Did {
        if !anew && self.is(&going) {
            let of = self.of.borrow().clone();
            let closed = self.play.seen().stage == Stage::Left;
            if let (Some(p), true) = (&of, closed) {
                p.since.set(Instant::now());
            }
            return match to {
                Some(to) => {
                    self.play.go(to.place);
                    if let Some(p) = &of {
                        *p.to.borrow_mut() = Some(to);
                    }
                    Did::Went
                }
                None if closed => {
                    self.play.again();
                    Did::Again
                }
                None => Did::Nothing,
            };
        }
        let Going {
            picture, at, who, ..
        } = going;
        let world = &picture.world;
        // The month made again goes on where the character was put last, not where it has died
        // since.
        let last = self.of.borrow().clone();
        let last = last.filter(|p| p.at == at && p.is_of(world, going.piece));
        let to = to.or_else(|| last.and_then(|p| p.to.borrow().clone()));
        let id = world.annals.layers[at].id.clone();
        let (now, said) = (Arc::clone(picture), Arc::clone(picture));
        let turn = self.play.play(Wanted {
            world: self.given.world.clone(),
            month: id.clone(),
            rows: Box::new(move |dir| whole::write(&now.view(), at, dir).map(|_| ())),
            artwork: artwork(picture, at),
            says: Box::new(move |class| {
                let view = said.view();
                let item = view.item(&format!("weenie {class}"));
                item.map_or_else(String::new, |i| whole::text(&view, i, at))
            }),
            who: who.clone(),
            place: to.as_ref().map(|t| t.place),
            fetch,
        });
        let played = Played {
            world: Arc::downgrade(world),
            piece: going.piece.to_owned(),
            at,
            id,
            month: world.months[at].name.clone(),
            acts: picture.work.acts().cloned().collect(),
            who,
            along: going.along,
            to: RefCell::new(to),
            turn: Cell::new(turn),
            since: Cell::new(Instant::now()),
            count: RefCell::new((Arc::downgrade(picture), 0)),
        };
        let month = played.month.clone();
        *self.of.borrow_mut() = Some(Rc::new(played));
        Did::Began(month)
    }

    /// Opens the game again, as the month is played: it was closed.
    pub fn again(&self) {
        if let Some(p) = &*self.of.borrow() {
            p.since.set(Instant::now());
        }
        self.play.again();
    }

    pub fn stop(&self) {
        *self.of.borrow_mut() = None;
        self.play.stop();
    }
}

/// What came of it when a month was to be played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Did {
    /// The month called so is being made ready.
    Began(String),
    /// The character is put at the place.
    Went,
    /// The game is opened again.
    Again,
    /// It is played as it is.
    Nothing,
}
