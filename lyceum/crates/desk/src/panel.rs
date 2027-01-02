//! What a panel is given, and what it asks for.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use egui::Ui;
use lyceum_annals::stands::Point;
use lyceum_annals::typing::Counts;
use lyceum_annals::{laws, Act, Answer, ItemId, Schema, View, What};
use lyceum_play::Who;
use lyceum_widgets::{theme, Look};

use crate::cast;
use crate::census::Census;
use crate::desk::{Land, Shared};
use crate::doer::{Order, Picture, Saved, Wrote};
use crate::draw;
use crate::files::Files;
use crate::hands::Hands;
use crate::hangs::Hangs;
use crate::icons::{choose, Icons};
use crate::job::Jobs;
use crate::judged::Judged;
use crate::map::sight::Sight;
use crate::page::look::part;
use crate::page::{Among, Page};
use crate::pick::Pick;
use crate::playing::{Ask, Glance};
use crate::shape::Shapes;
use crate::shelf::{Landed, Piece, Which};
use crate::taste::Taste;
use crate::thing::Thing;
use crate::trip::Choice;
use crate::world::World;

/// The world as it stands while a frame is laid out.
#[derive(Debug)]
pub struct Now<'a> {
    pub world: &'a World,
    pub picture: &'a Arc<Picture>,
    /// What things are read from: the same, or the world without the changes while the person wants
    /// to see that.
    pub shown: &'a Arc<Picture>,
    pub jobs: &'a Jobs,
    /// The month being worked in.
    pub at: usize,
    /// The thing at the right, when there is one.
    pub thing: Option<ItemId>,
    /// What there is in the month, counted, as far as it is: the last month's until then.
    pub census: Option<&'a Census>,
    /// Where the keys go.
    pub(crate) hands: &'a Hands,
    pub(crate) taste: &'a Taste,
    pub(crate) things: &'a Things,
    /// The data files of the months.
    pub(crate) files: &'a Files,
    /// What doesn't stand on the ground any more since that was changed.
    pub(crate) hangs: &'a Hangs,
    /// The game's icons, made of them.
    pub(crate) icons: &'a RefCell<Icons>,
    /// What things look like in the world, drawn from them.
    pub(crate) shapes: &'a RefCell<Shapes>,
    /// The world as the maps share it.
    pub(crate) sight: &'a RefCell<Sight>,
    pub(crate) sent: &'a Sent,
    /// What is said by now of what someone sent.
    pub(crate) judged: &'a Judged,
    /// Where files that someone sent mostly are.
    pub(crate) looks: &'a [PathBuf],
    /// How files that people share are read, where they can be.
    pub(crate) shared: Option<&'a Shared>,
    /// The person's other pieces of work, and how much of each the world has by now, once that was
    /// looked at.
    pub(crate) others: &'a [Piece],
    /// Whether there are some that are over.
    pub(crate) olds: bool,
    /// The folder they are all in.
    pub(crate) folder: Option<&'a Path>,
    pub(crate) landed: Option<&'a BTreeMap<String, Landed>>,
    /// The same of the one that is open, as long as nothing was done to it since it was sent.
    pub(crate) taken: Option<Landed>,
    /// What there is to see of the game; nothing where months can't be played.
    pub(crate) play: Option<&'a Glance>,
    /// Whether there is a program to edit land with.
    pub(crate) lands: bool,
    /// What the person said of what comes along into it.
    pub(crate) along: Option<&'a Choice>,
    /// Whether something the person asked for isn't done yet.
    pub(crate) waits: bool,
    pub(crate) wishes: RefCell<Vec<Wish>>,
}

/// Something a panel asks for, granted when the frame is laid out.
#[derive(Debug)]
pub enum Wish {
    /// Show this thing at the right.
    Choose(ItemId),
    /// Work in this month.
    Month(usize),
    /// Show this month for what is looked at: the person is told, and has a way back.
    See(usize),
    /// Show this page in the place of the one that is shown.
    Open(Page),
    /// Show this page in a tab of its own.
    Beside(Page),
    /// Show where these stand on the map, or for classes what stands as one of them.
    Map(Among),
    /// Show these landblocks on the map.
    Land(Vec<u16>),
    /// Show the rooms of this landblock on the map.
    Rooms(u16),
    /// Show what of the month doesn't stand on the ground any more.
    OffGround,
    /// Show this point of the world on the map, marked with what it is called.
    Spot(Point, String),
    /// Edit the land there, in the program that does.
    EditLand(Land),
    /// Show on the map where characters start.
    Starts,
    /// Have the pointer put down one of this class on the map.
    Put(ItemId),
    /// Back to the page before, or ahead to the one after.
    Back,
    Ahead,
    /// A change: `loud` ones are told of at the window's edge, with a way to undo them.
    Order {
        order: Box<Order>,
        loud: bool,
    },
    /// Have the person type what they look for.
    Find,
    /// Let the person choose one of these.
    Pick(Pick),
    /// Have a line in the form of the chosen thing for this field, which it hasn't yet.
    Add(String),
    /// Let the person choose a picture for this field of the chosen thing, by how they look.
    Pictures(String),
    /// Let the person choose what a look of the world's own puts on a part of a body.
    Part(Box<part::Choose>),
    /// Let the person choose the icon of colors of a look of the world's own.
    Icon(Box<choose::Choose>),
    /// Have the body at the top of the form do this.
    Moves(lyceum_looks::Ask),
    /// Have the lists of this sort of thing show these fields, or what they show by themselves.
    Columns(String, Option<Vec<String>>),
    /// Put this text on the clipboard.
    Copy(String),
    /// Show this file in its folder.
    Reveal(PathBuf),
    /// Open this page in the person's browser.
    Browse(String),
    /// Put the piece of work that is open away; the person is asked when the world lacks it.
    Away,
    /// Save the changes into the world, which is the person's own.
    Save,
    /// Ask for a new update of the world, which is the person's own.
    NewUpdate,
    /// Take the merge of this piece of work back, and go on with it.
    Unmerge(String),
    /// Have another piece of work open.
    Work(Which),
    /// Open this file, which someone sent.
    File(PathBuf),
    /// Do again what the person wrote into their own `copy` of the world, which was made from
    /// `release`; each is a world's file.
    Own {
        copy: PathBuf,
        release: PathBuf,
    },
    /// Get what the world's later months need.
    Get,
    /// Play the month that is worked in, or do something to the game that is on.
    Play(Ask),
    /// Months are played as this one from here on.
    Who(Who),
    /// Something is to be done with the person's own characters.
    Cast(cast::Do),
    /// Have these come along when one is, by their own names.
    Along(Vec<String>),
    /// Have this, which would come along, stay here or not.
    Leave(String, bool),
    /// Say that something is so, or that something went wrong.
    Say(String),
    Warn(String),
    /// Say no longer that this went wrong.
    TakeBack(String),
}

/// What has become of the changes outside the window.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    /// The file last made of them to be sent.
    pub saved: Option<Arc<Saved>>,
    /// The file last made to answer whoever sent them.
    pub answered: Option<PathBuf>,
    /// What whoever keeps the world answered to them.
    pub answer: Option<Arc<Answer>>,
    /// The last that were written into the world's files.
    pub wrote: Option<Wrote>,
    /// Whether a file can be shown in its folder.
    pub reveals: bool,
}

/// Things that were looked at, as they stand: a frame looks at the same ones as the last.
#[derive(Debug, Default)]
pub(crate) struct Things {
    of: RefCell<HashMap<ItemId, Option<Rc<Thing>>>>,
}

/// How many things are kept before they are let go of: many times what a window shows.
const KEPT: usize = 4096;

impl Things {
    /// The changes or the month are others now.
    pub fn forget(&self) {
        self.of.borrow_mut().clear();
    }
}

impl<'a> Now<'a> {
    /// The same, for a panel that shows one thing or place whole: all it reads is of the world that
    /// is shown.
    pub(crate) fn as_shown(&self) -> Self {
        Self {
            picture: self.shown,
            wishes: RefCell::default(),
            ..*self
        }
    }

    /// Whether the month that is worked in is one of the world this one starts from, which is only
    /// looked at here.
    #[must_use]
    pub fn is_others(&self) -> bool {
        self.world.annals.layers[self.at].others
    }

    /// Whether the land of the month that is worked in can be changed: it is one of the world's own
    /// updates over another's month.
    #[must_use]
    pub(crate) fn edits_land(&self) -> bool {
        self.lands && self.world.annals.begun.is_some() && !self.is_others()
    }

    /// Of a month that is only looked at, whose it is and where a change goes: the last month of
    /// the world's own, by a press.
    pub(crate) fn says_whose(&self, ui: &mut Ui) {
        let annals = &self.world.annals;
        let Some(begun) = annals.begun.as_ref().filter(|_| self.is_others()) else {
            return;
        };
        let ink = Look::of(ui).later.ink;
        let own = annals.layers.iter().rposition(|l| !l.others);
        let mut words = format!("{} is part of {}.", self.month(self.at), begun.title);
        if own.is_some() {
            words += " Make changes in";
        }
        draw::say(ui, words, theme::text(), ink);
        if let Some(own) = own {
            if draw::link(ui, self.month(own)).clicked() {
                self.wish(Wish::Month(own));
            }
        }
    }

    /// How many things have what in the month, once it is counted: for what is offered.
    #[must_use]
    pub fn counts(&self) -> Option<&'a dyn Counts> {
        let census = self.census.filter(|c| c.at == self.at)?;
        Some(census)
    }

    /// The world with the changes in.
    #[must_use]
    pub fn view(&self) -> View<'a> {
        self.picture.view()
    }

    #[must_use]
    pub fn schema(&self) -> &'a Schema {
        &self.world.annals.schema
    }

    /// `item` as it stands seen from the month being worked in; `None` for one that was made and
    /// is no more.
    #[must_use]
    pub fn look(&self, item: ItemId) -> Option<Rc<Thing>> {
        let mut of = self.things.of.borrow_mut();
        if let Some(t) = of.get(&item) {
            return t.clone();
        }
        if of.len() >= KEPT {
            of.clear();
        }
        let t = Thing::of(self.shown, item, self.at).map(Rc::new);
        of.insert(item, t.clone());
        t
    }

    /// Whether the world is about to be another than what is seen: something was asked of the
    /// changes that isn't done yet. What depends on how it is by then waits until it is.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        let order = |w: &Wish| matches!(w, Wish::Order { .. });
        self.waits || self.wishes.borrow().iter().any(order)
    }

    /// Asks for something.
    pub fn wish(&self, wish: Wish) {
        self.wishes.borrow_mut().push(wish);
    }

    /// Asks for `what` to be done in the month being worked in.
    pub fn act(&self, what: What, loud: bool) {
        let annals = &self.world.annals;
        let act = Act {
            month: annals.layers[self.at].id.clone(),
            what,
            ..Act::default()
        };
        // A rule of the game is held until the world has news of it, each for itself.
        for act in laws::parts(annals, self.at, act) {
            self.order(Order::Do(act), loud);
        }
    }

    /// Asks for something of the person's changes; a `loud` one is told of at the window's edge.
    pub fn order(&self, order: Order, loud: bool) {
        self.wish(Wish::Order {
            order: Box::new(order),
            loud,
        });
    }

    /// What a person calls the month at `at`.
    #[must_use]
    pub fn month(&self, at: usize) -> &'a str {
        self.world.months.get(at).map_or("", |m| m.name.as_str())
    }

    /// The same in a few letters: `Feb 2012`.
    #[must_use]
    pub fn short(&self, at: usize) -> &'a str {
        self.world.months.get(at).map_or("", |m| m.short.as_str())
    }
}
