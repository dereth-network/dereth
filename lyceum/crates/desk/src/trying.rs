//! Talks with the characters of the month a person works in, and draws of its loot tables, tried
//! without the game: what was asked last, how far it is, and what became of the month since.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use lyceum_annals::{laws, whole, Act, ItemId, Val};
use lyceum_play::{Ask, Question, Talk, Tried, Tries};
use lyceum_window::Waker;

use crate::doer::Picture;
use crate::playing::{artwork, Playing};
use crate::trip::{END, HIGHEST};
use crate::world::World;

/// What a person asks of a thing: what comes of a talk with a character, what a loot table gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tryout {
    pub item: ItemId,
    pub asks: Ask,
    /// Whether files that aren't on this computer may be downloaded for it.
    pub fetch: bool,
}

/// Tries things for the window. Whichever room is open, it is the same.
#[derive(Debug)]
pub(crate) struct Talks {
    tries: Tries,
    given: Playing,
    of: RefCell<Option<Rc<Asked>>>,
    mark: Cell<u64>,
}

/// What was asked for, and the month as it was then.
#[derive(Debug)]
pub(crate) struct Asked {
    world: Weak<World>,
    piece: String,
    /// The month, by its place in that world.
    pub at: usize,
    acts: Vec<Act>,
    /// The world as it was, from which the lines that ran are told.
    pub picture: Arc<Picture>,
    pub item: ItemId,
    pub asks: Ask,
    /// The level the person chose, which the month may not have.
    pub level: u32,
    turn: u64,
    /// What was counted of the changes since, for the last picture it was counted for.
    count: Cell<(u64, usize)>,
}

/// What there is to see of the last of them while a frame is laid out.
#[derive(Clone, Debug, Default)]
pub(crate) struct Heard {
    /// How far it is.
    pub tried: Tried,
    /// What was asked, when that was in the world and the piece of work that are open.
    pub of: Option<Rc<Asked>>,
    /// How many changes were made to its month since.
    pub since: usize,
}

impl Asked {
    /// The talk, when it was one.
    pub fn talk(&self) -> Option<&Talk> {
        match &self.asks {
            Ask::Talk(talk) => Some(talk),
            Ask::Roll { .. } => None,
        }
    }
}

impl Heard {
    /// What was asked of `item` in the month at `at`, when the last was one.
    pub fn with(&self, item: ItemId, at: usize) -> Option<&Rc<Asked>> {
        self.of.as_ref().filter(|a| a.item == item && a.at == at)
    }
}

impl Talks {
    pub fn new(given: Playing, waker: &Waker) -> Self {
        let (programs, folder) = (Arc::clone(&given.programs), given.folder.join("tries"));
        let waker = waker.clone();
        Self {
            tries: Tries::new(programs, folder, Arc::new(move || waker.wake())),
            given,
            of: RefCell::default(),
            mark: Cell::new(0),
        }
    }

    /// How many changes make the month at `at` another than it was for `asked`, when that was in
    /// the same world and piece of work.
    fn since(asked: &Asked, picture: &Arc<Picture>, piece: &str) -> Option<usize> {
        let world = Arc::as_ptr(&picture.world);
        if !std::ptr::eq(asked.world.as_ptr(), world) || asked.piece != piece {
            return None;
        }
        let (revision, count) = asked.count.get();
        if revision == picture.revision {
            return Some(count);
        }
        let annals = &picture.world.annals;
        let count = picture.work.since(annals, &asked.acts, asked.at);
        asked.count.set((picture.revision, count));
        Some(count)
    }

    pub fn heard(&self, picture: &Arc<Picture>, piece: &str) -> Heard {
        let of = self.of.borrow().clone();
        let since = of.as_ref().and_then(|a| Self::since(a, picture, piece));
        let (Some(asked), Some(since)) = (of, since) else {
            return Heard::default();
        };
        let mut tried = self.tries.tried();
        if tried.turn != asked.turn {
            // It wasn't come to yet.
            tried = Tried {
                stage: lyceum_play::Stage::Writing,
                ..Tried::default()
            };
        }
        Heard {
            tried,
            of: Some(asked),
            since,
        }
    }

    /// Tries `what` in the month at `at` of `picture`.
    pub fn ask(&self, picture: &Arc<Picture>, piece: &str, at: usize, what: Tryout) {
        let last = self.of.borrow().clone();
        let same = |a: &Rc<Asked>| a.at == at && Self::since(a, picture, piece) == Some(0);
        if !last.as_ref().is_some_and(same) {
            self.mark.set(self.mark.get() + 1);
        }
        let world = &picture.world;
        let view = picture.view();
        let highest = laws::called(&view, HIGHEST).at(at).value;
        let highest = highest.and_then(Val::int).and_then(|n| n.try_into().ok());
        let mut asks = what.asks;
        let mut level = 0;
        if let Ask::Talk(talk) = &mut asks {
            level = talk.who.level;
            talk.who.level = level.min(highest.unwrap_or(END));
        }
        let now = Arc::clone(picture);
        let turn = self.tries.ask(Question {
            world: self.given.world.clone(),
            month: world.annals.layers[at].id.clone(),
            rows: Box::new(move |dir| whole::write(&now.view(), at, dir).map(|_| ())),
            artwork: artwork(picture, at),
            mark: self.mark.get(),
            asks: asks.clone(),
            fetch: what.fetch,
        });
        *self.of.borrow_mut() = Some(Rc::new(Asked {
            world: Arc::downgrade(world),
            piece: piece.to_owned(),
            at,
            acts: picture.work.acts().cloned().collect(),
            picture: Arc::clone(picture),
            item: what.item,
            asks,
            level,
            turn,
            count: Cell::new((picture.revision, 0)),
        }));
    }
}
