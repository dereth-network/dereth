//! An open world, and everything a person does in it.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use egui::{Align, CornerRadius, Key, Layout, Modifiers, Rect, Ui};
use lyceum_annals::repository::{Whose, RELEASE};
use lyceum_annals::tell::{number, said};
use lyceum_annals::{Act, Annals, Answer, ItemId, Read, What};
use lyceum_foundry::months::Getting;
use lyceum_play::{Seen, Tried};
use lyceum_widgets::months::{self, Month, Months, MonthsState};
use lyceum_widgets::palette::{Command, Palette, PaletteState};
use lyceum_widgets::second_press;
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::strokes;
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::toast::Toasts;
use lyceum_widgets::{Chip, Icon, Mark};
use lyceum_window::{Frame, Waker};

use crate::art::Sort;
use crate::away::Away;
use crate::census::Counted;
use crate::center::Center;
use crate::desk::{At, Land, Lands, Opening, Reveals, Shared};
use crate::doer::{Doer, Kept, News, Order, Picture, Wrote};
use crate::draw;
use crate::files::Files;
use crate::hands::{Hands, Part};
use crate::hangs::{Hangs, Stood};
use crate::icons::choose::Choose;
use crate::icons::{Icons, ICON};
use crate::job::{Jobs, Slot};
use crate::judged::Judged;
use crate::left::{Keeper, Left, Tab};
use crate::map::sight::{Go, Sight};
use crate::missing;
use crate::new_update::{Did, NewUpdate};
use crate::outing::Outing;
use crate::page::change::others;
use crate::page::list::Listing;
use crate::page::look::part;
use crate::page::roll::rolls;
use crate::page::talk::script;
use crate::page::{
    borrow, look, model, play, texture, Among, Asked, Leaf, Looked, Making, Page, Recipe, Rules,
};
use crate::panel::{Now, Sent, Things, Wish};
use crate::pick;
use crate::playing::{Ask, Glance, Player};
use crate::shape::{self, Shapes};
use crate::shelf::{self, Landed, Piece, Which};
use crate::side::form::{can_choose_icon, Form};
use crate::side::nav::{Nav, NEW};
use crate::status::{became, Said};
use crate::taste::Taste;
use crate::trip::Choice;
use crate::verbs::Verb;
use crate::watch::Watch;
use crate::whereabouts::Whereabouts;
use crate::world::World;

/// How long a frame waits for what the person just did: most of it is done by then, and is seen
/// in the frame after.
const PATIENCE: Duration = Duration::from_millis(8);

/// How high the line is that tells what to know of the world first.
const NOTICE: f32 = 30.0;

/// How wide the end of the strip of months is, where an update is added.
const NEW_UPDATE: f32 = 132.0;

/// How wide what ends that line is, which puts it away.
const DISMISS: f32 = 80.0;

/// Something that makes another room of this one.
#[derive(Debug)]
pub(crate) enum Turn {
    /// Another piece of work is to be open.
    Work(Which),
    /// This file is, which someone sent.
    File(PathBuf),
    /// What the person wrote into their own copy of a world is, which was made from a release: the
    /// files of the two.
    Own(PathBuf, PathBuf),
    /// What the world's later months need is to be got, and this is told how far it is.
    Get(Arc<Getting>),
    /// The piece of work is put away: the next is to be open.
    Away,
    /// The merge of this one into the world's files is to be taken back.
    Unmerge(String),
    /// Only a part of the changes is in the world's files.
    Halfway,
    /// The changes are in the world's files, which say more now than what was read of them.
    Wrote(Wrote),
    /// An update is to be added to the world: its name and its month.
    Update(String, String),
    /// The world is to be read again.
    Read,
    /// So it is, because its files are others by now than those the changes were made over.
    Again,
}

/// What a message offers to take back.
struct Offer {
    /// The picture that has it as the last thing done.
    revision: u64,
    /// The change it made; `None` when it became a part of one that was there.
    act: Option<Act>,
}

/// The world as it was before the changes, for as long as the person holds down what shows it.
#[derive(Default)]
struct Before {
    /// The button for it is held down.
    pressed: bool,
    shown: Option<Arc<Picture>>,
}

/// Something of the world the person should know before they go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notice {
    /// Another program wrote into it since it was read.
    Changed,
    /// Files of it can't be read.
    Unread,
    /// It has all they did.
    Landed,
    /// Its months stop before the last.
    Stopped,
    /// The world it starts from is at another release now.
    Moved,
}

/// That the world this one starts from is at another release now, when it is.
fn moved(annals: &Annals) -> Option<String> {
    annals.begun.as_ref()?.moved()
}

/// What the person is asked before it is done.
#[derive(Clone, Debug)]
enum Question {
    /// The piece of work with this name, which is of another folder of the world, is to be of this
    /// one from now on.
    Here(String),
    /// The one that is open is put away, though the world doesn't have it.
    Away,
}

/// An open world.
pub struct Room {
    world: Arc<World>,
    picture: Arc<Picture>,
    doer: Doer,
    jobs: Jobs,
    months: MonthsState,
    /// The month that would be shown, by its id, while it isn't here and nobody went to another;
    /// with none said, the last.
    awaits: Option<String>,
    away: Away,
    /// The months the person changed something in.
    yours: Vec<bool>,
    things: Things,
    hands: Hands,
    /// A thing is being made: what is typed is for it.
    makes: bool,
    center: Center,
    nav: Nav,
    form: Form,
    files: Files,
    hangs: Hangs,
    icons: RefCell<Icons>,
    shapes: RefCell<Shapes>,
    sight: RefCell<Sight>,
    panes: Panes,
    taste: Taste,
    /// What the person chooses from at the moment.
    pick: Option<pick::Open>,
    /// Or from pictures, by how they look.
    pictures: Option<Choose>,
    /// Or how a thing looks, from pictures of it.
    shaping: Option<shape::choose::Choose>,
    /// The parts a look of the world's own can have, to choose from.
    parts: Option<Box<part::Choose>>,
    palette: PaletteState,
    toasts: Toasts,
    /// What each message offers to take back.
    offers: HashMap<u64, Offer>,
    /// Of every order that isn't answered, whether it is told of loudly.
    loud: VecDeque<bool>,
    status: Option<Said>,
    census: Counted,
    sent: Sent,
    /// What is said by now of what someone sent.
    judged: Judged,
    before: Before,
    /// Where files that someone sent mostly are.
    looks: Vec<PathBuf>,
    /// How files that people share are read.
    shared: Option<Shared>,
    /// The piece of work that is open, by its name, and the person's others.
    piece: String,
    others: Vec<Piece>,
    /// How much of these the world has by now.
    landed: Slot<(), BTreeMap<String, Landed>>,
    turn: Option<Turn>,
    /// Whether what the world's later months need can be got, and how far it is while it is.
    gets: bool,
    getting: Option<Arc<Getting>>,
    /// What the person has seen of it.
    known: Vec<Notice>,
    /// How often the person came back to the window, what its files were found to be then when they
    /// aren't those that were read, and what of that they will see to later.
    returns: u64,
    changed: Slot<u64, Option<u64>>,
    later: Option<u64>,
    /// Whether the program that edits land saved, what the world's packs were found to be when it
    /// was read again for that, and whether that didn't work.
    watch: Option<Watch>,
    grown: Option<u64>,
    unread: bool,
    question: Option<Question>,
    /// What is asked for a new update of the world.
    adds: Option<NewUpdate>,
    /// What was said of the changes not being kept.
    unkept: Vec<String>,
    /// The person was told so when they closed the window, and may close it all the same.
    pub(crate) closes: bool,
    /// There are pieces of work that are over.
    olds: bool,
    reveal: Option<Reveals>,
    lands: Option<Lands>,
    /// The way to the game, where months can be played, and what there is to see of it.
    outing: Option<Outing>,
    glance: Option<Glance>,
    /// The person's folder, where the view is kept between starts.
    folder: Option<PathBuf>,
    keeper: Keeper,
}

impl std::fmt::Debug for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Room")
            .field("picture", &self.picture)
            .field("thing", &self.thing())
            .finish_non_exhaustive()
    }
}

impl Room {
    /// Opens `world` with the person's changes `yours`, and where they left off.
    ///
    /// # Errors
    /// No thread to be had.
    pub(crate) fn new(
        world: &Arc<World>,
        mut yours: Kept,
        (opening, player, stood): (&Opening, Option<&Rc<Player>>, &Stood),
        waker: &Waker,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        let left = std::mem::take(&mut yours.left);
        if let Some(dark) = left.dark {
            ctx.set_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
        }
        // What someone sent is seen first where it begins; one's own work, where one left it.
        let sent = yours.work.received() > 0 && left.month.is_empty();
        let begins = yours.work.acts().next().filter(|_| sent).map(|a| &a.month);
        let asked = begins.unwrap_or(&left.month);
        let at = world.annals.layer(asked);
        // The month that is to be shown, when it is among those that aren't here.
        let awaits = (world.annals.stopped.is_some() && at.is_none()).then(|| asked.clone());
        let at = at.unwrap_or(world.last());
        let sent = Sent {
            saved: yours.saved.clone(),
            answered: None,
            answer: yours.answer.clone(),
            wrote: None,
            reveals: opening.reveal.is_some(),
        };
        let moved = yours.moved;
        let opens = yours.opens.take();
        let said = std::mem::take(&mut yours.said);
        let piece = yours.held.as_ref().map_or("", |h| &h.name).to_owned();
        let along = match left.piece == piece {
            true => left.along.clone(),
            false => Choice::default(),
        };
        let others = std::mem::take(&mut yours.others);
        let files = Files::new(
            opening.files.clone(),
            Arc::clone(&opening.others),
            opening.gets.clone(),
            world.land(),
        );
        let (doer, picture) =
            Doer::start(world, yours, files.shared(), opening.tries, waker.clone())?;
        let mut center = Center::new(&left.pages(&picture, &piece));
        center.stand(left.stands());
        center.go_to(left.tab);
        if let Some(page) = &opens {
            center.open(page);
        }
        let mut out = Self {
            yours: Vec::new(),
            world: Arc::clone(world),
            doer,
            jobs: Jobs::new(waker),
            months: MonthsState::at(at),
            awaits,
            away: Away::default(),
            things: Things::default(),
            hands: Hands::default(),
            makes: false,
            center,
            nav: Nav::default(),
            form: Form::default(),
            files,
            hangs: Hangs::new(stood),
            icons: RefCell::default(),
            shapes: RefCell::new(Shapes::new(Arc::clone(&opening.dresser))),
            sight: RefCell::new(Sight::new(left.stood)),
            panes: left.panes,
            taste: left.taste,
            pick: None,
            pictures: None,
            shaping: None,
            parts: None,
            palette: PaletteState::default(),
            toasts: Toasts::default(),
            offers: HashMap::new(),
            loud: VecDeque::new(),
            status: None,
            census: Counted::default(),
            sent,
            judged: Judged::new(&picture.work),
            before: Before::default(),
            looks: opening.looks.clone(),
            shared: opening.shared.clone(),
            piece,
            others,
            landed: Slot::default(),
            turn: None,
            gets: opening.gets.is_some(),
            getting: None,
            known: Vec::new(),
            returns: 0,
            changed: Slot::default(),
            later: None,
            watch: Watch::of(world, opening.watches, waker),
            grown: None,
            unread: false,
            question: None,
            adds: None,
            unkept: Vec::new(),
            closes: false,
            olds: opening.folder.as_deref().is_some_and(shelf::has_olds),
            reveal: opening.reveal.clone(),
            lands: opening.lands.clone(),
            outing: player.map(|p| Outing::new(Rc::clone(p), along)),
            glance: None,
            folder: opening.folder.clone(),
            keeper: Keeper::default(),
            picture,
        };
        out.yours = out.months_of_yours();
        for words in said {
            out.toasts.warn(words);
        }
        if moved > 0 {
            let what = lyceum_annals::tell::count(moved, "value");
            out.toasts.warn(format!(
                "The world files changed {what} that you also edited. Check Your Changes for \
                 conflicts."
            ));
        }
        Ok(out)
    }

    /// The world as the window shows it.
    #[must_use]
    pub fn picture(&self) -> &Arc<Picture> {
        &self.picture
    }

    /// The page that is shown.
    #[must_use]
    pub fn page(&self) -> Page {
        self.center.page()
    }

    /// The month being worked in, by its place.
    #[must_use]
    pub fn at(&self) -> usize {
        self.months.now
    }

    /// Whether everything that was asked for is done.
    #[must_use]
    pub fn is_done(&self) -> bool {
        let doer = self.doer.waits() || self.doer.tells();
        let asks = self.outing.as_ref().is_some_and(Outing::is_waiting);
        let files = &self.files;
        let works = doer || asks || self.jobs.busy() || files.is_busy();
        let looks = self.icons.borrow().is_busy(files) || self.shapes.borrow().is_busy(files);
        !works && !looks && !self.sight.borrow().is_busy(files)
    }

    /// Whether the program that edits land added to the world's own packs since they were read.
    #[must_use]
    pub fn is_outgrown(&self) -> bool {
        self.watch.as_ref().and_then(Watch::grown).is_some()
    }

    /// What tells the land of the world's own updates as it was last seen to be saved.
    #[must_use]
    pub fn land(&self) -> u64 {
        self.world.land()
    }

    /// How far the month is that the person plays; nothing where months can't be played.
    #[must_use]
    pub fn played(&self) -> Option<&Seen> {
        self.glance.as_ref().map(|g| &g.seen)
    }

    /// How far the last talk is that was tried in this world.
    #[must_use]
    pub fn tried(&self) -> Option<&Tried> {
        let heard = &self.glance.as_ref()?.heard;
        heard.of.as_ref().map(|_| &heard.tried)
    }

    /// The device was lost, and there is another.
    pub(crate) fn device(&mut self) {
        self.sight.get_mut().renew();
        self.icons.get_mut().renew();
        self.shapes.get_mut().renew();
    }

    /// Lets go of what it has on the graphics card.
    pub(crate) fn put_away(&mut self, frame: &mut Frame<'_>) {
        self.sight.get_mut().put_away(frame);
    }

    /// Whether the last frame drew anything of its own.
    pub(crate) fn drew(&mut self) -> bool {
        self.sight.get_mut().drew()
    }

    /// Goes to a page. The keys are for that, then.
    pub fn open(&mut self, page: &Page) {
        self.center.open(page);
        self.hands.go(Part::Page);
    }

    /// Works in the month at `at`.
    pub fn go_to(&mut self, at: usize) {
        self.months.now = at.min(self.world.last());
        self.awaits = None;
        self.things.forget();
    }

    /// Shows what another program asked for: the thing in a list and at the right, in the month it is
    /// seen in. Answers the thing's name when the world has none of that name.
    pub(crate) fn show(&mut self, at: &At) -> Option<String> {
        if let Some(month) = at.month.as_deref().and_then(|m| self.world.annals.layer(m)) {
            self.go_to(month);
        }
        let name = at.item.as_ref()?;
        let Some(item) = self.picture.view().item(name) else {
            return Some(name.clone());
        };
        self.open(&Page::list(name.as_str()));
        self.choose(item);
        None
    }

    /// Tells the person something.
    pub(crate) fn say(&mut self, words: String) {
        self.toasts.say(words);
    }

    /// Shows a thing at the right.
    pub fn choose(&mut self, item: ItemId) {
        self.center.choose(Some(item));
    }

    /// The thing at the right.
    #[must_use]
    pub fn thing(&self) -> Option<ItemId> {
        self.center.thing()
    }

    /// The world it is of.
    #[must_use]
    pub fn world(&self) -> &Arc<World> {
        &self.world
    }

    /// The piece of work that is open, by its name; none when nothing is kept.
    #[must_use]
    pub fn piece(&self) -> &str {
        &self.piece
    }

    /// The person's other pieces of work.
    #[must_use]
    pub fn others(&self) -> &[Piece] {
        &self.others
    }

    /// Has the changes kept at once; what is given back is told when they are, or why they can't be.
    pub(crate) fn keep(&mut self) -> Receiver<Result<(), String>> {
        let (tell, kept) = mpsc::channel();
        self.order(Order::Keep(tell), false);
        kept
    }

    /// What is to be done that makes another room of this one, once.
    pub(crate) fn turn(&mut self) -> Option<Turn> {
        self.turn.take()
    }

    /// Nothing came of it, and why: the room stays as it is.
    pub(crate) fn stays(&mut self, why: &str) {
        self.got_nothing();
        (self.later, self.unread) = (None, true);
        if let Some(adds) = self.adds.as_mut().filter(|a| a.makes()) {
            adds.failed(why);
            return;
        }
        self.toasts.warn(draw::capital(why));
    }

    /// An update was added to the world, which couldn't be read again: it isn't asked for twice.
    pub(crate) fn added_unread(&mut self, why: &str) {
        self.adds = None;
        self.stays(&format!(
            "the update was added, but the world couldn't be reloaded: {why}"
        ));
    }

    /// Nothing is being got for it any more.
    pub(crate) fn got_nothing(&mut self) {
        self.getting = None;
    }

    /// Says `words` at the window's edge.
    pub(crate) fn says(&mut self, words: &str) {
        self.toasts.say(words);
    }

    /// The changes aren't kept, and why: said until they are ([`Self::kept`]).
    pub(crate) fn lost(&mut self, why: &str) {
        let words = draw::capital(why);
        self.toasts.warn(words.clone());
        self.unkept.push(words);
    }

    /// Whether the person is told that their changes aren't kept.
    #[must_use]
    pub fn is_unkept(&self) -> bool {
        !self.unkept.is_empty()
    }

    fn kept(&mut self) {
        self.closes = false;
        for words in self.unkept.drain(..) {
            self.toasts.take_back(&words);
        }
    }

    /// The world was read again when the person had it written, for it is another by now.
    pub(crate) fn look_again(&mut self) {
        self.toasts.warn(
            "The world files changed after you opened them, so they were reloaded and nothing was \
             merged. Check your changes, then merge again.",
        );
        self.open(&Page::Send);
    }

    /// Tells of what was written into the world's files before it was opened.
    pub(crate) fn show_written(&mut self, wrote: Wrote) {
        let own = self.world.home.whose == Whose::Own && wrote.answer.is_none();
        let files = wrote.folders.iter().map(|f| f.1).sum();
        self.sent.wrote = Some(wrote);
        if own {
            // They go on with what they were at.
            let files = lyceum_annals::tell::count(files, "file");
            self.toasts.say(format!("Saved. Changed {files}."));
        } else {
            self.open(&Page::Written);
        }
    }

    /// A file someone sent was opened that is about the piece of work that is open here, or about
    /// none there is: the change it is of, or the `answer`.
    pub(crate) fn arrived(&mut self, answer: Option<Answer>) {
        let page = match answer {
            Some(answer) => {
                self.sent.answer = Some(Arc::new(answer));
                Page::Answer
            }
            None => Page::Review,
        };
        self.open(&page);
    }

    fn months_of_yours(&self) -> Vec<bool> {
        let mut out = vec![false; self.world.months.len()];
        for act in self.picture.work.acts() {
            if let Some(at) = self.world.annals.layer(&act.month) {
                out[at] = true;
            }
        }
        out
    }

    // ---- what comes in ---------------------------------------------------------------------------

    /// Takes in what the changes' thread says.
    fn hear(&mut self, news: News) {
        match news {
            News::Changed {
                picture,
                touched,
                order,
            } => {
                let loud = self.loud.pop_front().unwrap_or(false);
                let acts = self.picture.work.acts().len();
                self.picture = picture;
                self.judged.answered(&order);
                self.judged.follow(&self.picture.work);
                // It is made again of what there is now.
                self.before.shown = None;
                self.things.forget();
                self.census.follow(&self.picture, &touched);
                let sight = self.sight.get_mut();
                sight.follow(&self.picture, &touched);
                sight.answered();
                self.yours = self.months_of_yours();
                self.status = None;
                if let Order::About(_) = order {
                    (self.taste.credit).clone_from(&self.picture.about.credit);
                }
                let work = &self.picture.work;
                if let (Order::Do(act), true) = (&order, loud) {
                    let view = self.picture.view();
                    let mut words = said(&view, &self.picture.words, act).replace('`', "");
                    if touched.len() > 1 {
                        let n = lyceum_annals::tell::count(touched.len(), "entry");
                        words = format!("{n}: {words}");
                    }
                    let toast = self.toasts.undoable(words);
                    let own = work.acts().len() > acts;
                    let offer = Offer {
                        revision: self.picture.revision,
                        act: work.acts().next_back().filter(|_| own).cloned(),
                    };
                    self.offers.insert(toast, offer);
                }
                let picture = Arc::clone(&self.picture);
                self.center.forget(|t| picture.view().knows(t));
                if let Order::Do(act) = &order {
                    self.made(&act.what);
                }
            }
            News::Nothing(order) => {
                self.makes = false;
                self.judged.answered(&order);
                self.sight.get_mut().answered();
                let loud = self.loud.pop_front().unwrap_or(false);
                if loud && matches!(order, Order::Do(_)) {
                    self.toasts.say("Nothing to change.");
                }
            }
            News::Refused(order, why) => {
                self.makes = false;
                self.judged.answered(&order);
                self.sight.get_mut().answered();
                self.loud.pop_front();
                self.toasts.warn(draw::capital(&why));
            }
            News::Became(b) => {
                let said = became(&self.now(), &b);
                self.status = Some(said).filter(|s| !s.is_empty());
            }
            News::Saved(saved) => self.sent.saved = Some(saved),
            News::Answered(path) => self.sent.answered = Some(path),
            News::Wrote(wrote) => self.turn = Some(Turn::Wrote(wrote)),
            News::Asks => {
                self.open(&Page::Send);
                if let Leaf::Send(page) = self.center.leaf() {
                    page.merge();
                }
            }
            News::Moved => self.turn = Some(Turn::Again),
            News::Halfway => self.turn = Some(Turn::Halfway),
            News::Away => self.turn = Some(Turn::Away),
            // Who is closing the window was told already.
            News::NotKept(_) if self.closes => {}
            News::NotKept(why) => {
                self.kept();
                self.lost(&why);
            }
            News::Kept => self.kept(),
        }
    }

    /// What was done made a new thing: it is what the person goes on with, and its name before all.
    fn made(&mut self, what: &What) {
        let What::Make { item, like, .. } = what else {
            return;
        };
        self.makes = false;
        let view = self.picture.view();
        let Some(new) = view.item(item) else { return };
        let like = like.as_ref().and_then(|l| view.item(l));
        let named = view.annals.schema.names_by(view.kind_of(new)).is_some();
        self.center.made(new, like);
        // One that has no name is gone on with where it was made, unless that was only for it.
        if named || matches!(self.center.leaf(), Leaf::Make(_)) {
            self.panes.open("thing", true);
            self.form.begin(new);
            self.hands.go(Part::Thing);
        }
    }

    /// Has the program that edits land show `land`, and says so while that takes a moment.
    fn edit_land(&mut self, land: &Land) {
        match self.lands.as_ref().map(|open| open(land)) {
            None | Some(Ok(true)) => {}
            Some(Ok(false)) => self.toasts.say("Opening Edit Land & Dungeons…"),
            Some(Err(why)) => {
                let why = format!("Couldn't open Edit Land & Dungeons: {why}");
                self.toasts.warn(why);
            }
        }
    }

    fn order(&mut self, order: Order, loud: bool) {
        self.makes |= matches!(&order, Order::Do(act) if matches!(act.what, What::Make { .. }));
        self.judged.ask(&order);
        self.loud.push_back(loud);
        self.doer.ask(order);
    }

    /// Does what the panels asked for.
    fn grant(&mut self, ctx: &egui::Context, wishes: Vec<Wish>) {
        // The next line comes up where one was taken away, and another button where a page was: the
        // second press of a double click changes nothing.
        let second = second_press(ctx);
        let mut ordered = false;
        let any = !wishes.is_empty();
        let before = self.before.shown.is_some();
        for wish in wishes {
            match wish {
                Wish::Choose(item) => self.center.choose(Some(item)),
                Wish::Month(at) => self.go_to(at),
                Wish::See(at) => {
                    if self.away.go(self.months.now, at) {
                        self.toasts.say(format!(
                            "This change is in {}, so you're now viewing that month. Use the link \
                             at the top to go back.",
                            self.world.months[at].name
                        ));
                    }
                    self.go_to(at);
                }
                Wish::Open(page) => self.open(&page),
                Wish::Beside(page) => {
                    self.center.beside(&page);
                    self.hands.go(Part::Page);
                }
                Wish::Map(among) => self.show_on_map(among),
                Wish::Land(blocks) => {
                    self.sight.get_mut().go_to(Go::Land(blocks));
                    self.open_map();
                }
                Wish::OffGround => {
                    self.open(&Page::Wrong);
                    if let Leaf::Wrong(page) = self.center.leaf() {
                        page.off_the_ground();
                    }
                }
                Wish::Rooms(block) => {
                    self.sight.get_mut().go_to(Go::Rooms(block));
                    self.open_map();
                }
                Wish::Spot(point, name) => {
                    self.sight.get_mut().go_to(Go::Spot(point, name));
                    self.open_map();
                }
                Wish::EditLand(_) if second => {}
                Wish::EditLand(land) => self.edit_land(&land),
                Wish::Starts => {
                    self.sight.get_mut().go_to(Go::Starts);
                    self.open_map();
                }
                Wish::Put(item) => {
                    self.sight.get_mut().put(item);
                    self.open_map();
                }
                Wish::Back => {
                    self.center.back();
                    self.hands.go(Part::Page);
                }
                Wish::Ahead => {
                    self.center.ahead();
                    self.hands.go(Part::Page);
                }
                Wish::Order { .. } if before => self
                    .toasts
                    .say("The changes are hidden. Release “Hide Changes” or F6 to edit."),
                Wish::Order { order, .. } if second && !order.is_step() => {}
                // What stops it comes up where it was begun.
                Wish::Play(_) if second => {}
                Wish::Play(what) => {
                    if let Some(outing) = &mut self.outing {
                        outing.ask(what);
                    }
                }
                Wish::Who(who) => self.taste.who = who,
                Wish::Cast(what) => {
                    let done = self.outing.as_ref().map(|o| o.cast(what));
                    match done {
                        Some(Ok(Some(plays))) => self.taste.plays = plays,
                        Some(Ok(None)) | None => {}
                        Some(Err(why)) => self.toasts.warn(draw::capital(&why)),
                    }
                }
                Wish::Along(all) => {
                    if let Some(outing) = &mut self.outing {
                        all.iter().rev().for_each(|own| outing.choice.add(own));
                    }
                }
                Wish::Leave(own, stays) => {
                    if let Some(outing) = &mut self.outing {
                        outing.choice.leave(&own, stays);
                    }
                }
                Wish::Order { order, loud } => {
                    // What is said of what someone sent is seen before it is done.
                    ordered |= !matches!(*order, Order::Judge(_));
                    self.order(*order, loud);
                }
                Wish::Find => self.hands.go(Part::Find),
                Wish::Pick(p) => self.pick = Some(pick::Open::new(p)),
                Wish::Add(field) => {
                    if let Some(item) = self.thing() {
                        self.form.add(item, field);
                        self.panes.open("thing", true);
                        self.hands.go(Part::Thing);
                    }
                }
                Wish::Pictures(field) if shape::is_shape(&field) => {
                    let choose = |item| shape::choose::Choose::new(item, field);
                    self.shaping = self.thing().map(choose);
                }
                Wish::Part(choose) => self.parts = Some(choose),
                Wish::Icon(choose) => self.pictures = Some(*choose),
                Wish::Moves(ask) => self.shapes.get_mut().moves(ask),
                Wish::Pictures(field) => {
                    self.pictures = self.thing().map(|item| Choose::new(item, field));
                }
                Wish::Columns(sort, fields) => self.taste.choose(sort, fields),
                Wish::Copy(text) => ctx.copy_text(text),
                Wish::Reveal(path) => {
                    let shown = self.reveal.as_ref().map(|r| r(&path));
                    if let Some(Err(why)) = shown {
                        self.toasts.warn(draw::capital(&why));
                    }
                }
                Wish::Browse(page) => ctx.open_url(egui::OpenUrl::new_tab(page)),
                Wish::Work(Which::This(name))
                    if (self.others.iter()).any(|p| p.name == name && p.other.is_some()) =>
                {
                    self.question = Some(Question::Here(name));
                }
                Wish::Work(which) => self.turn = Some(Turn::Work(which)),
                Wish::Save if before => self
                    .toasts
                    .say("The changes are hidden. Release “Hide Changes” or F6 to edit."),
                Wish::Save if second => {}
                Wish::Save if self.form.is_typing() => self
                    .toasts
                    .warn("Not saved: a value you typed can't be used. Correct it first."),
                Wish::Save => self.order(Order::Write { seen: false }, false),
                Wish::NewUpdate if self.form.is_typing() => self
                    .toasts
                    .warn("A value you typed can't be used. Correct it first."),
                Wish::NewUpdate => self.adds = Some(NewUpdate::of(&self.world)),
                Wish::Unmerge(name) => self.turn = Some(Turn::Unmerge(name)),
                Wish::Away => {
                    let there = self.taken().is_some_and(Landed::is_all);
                    if there || self.picture.work.acts().len() == 0 {
                        self.order(Order::Away, false);
                    } else {
                        self.question = Some(Question::Away);
                    }
                }
                Wish::File(path) => {
                    let name = path.file_name().unwrap_or(path.as_os_str());
                    let name = name.to_string_lossy();
                    self.toasts.say(format!("Opening {name}…"));
                    self.turn = Some(Turn::File(path));
                }
                Wish::Own { copy, release } => {
                    self.toasts.say("Finding the changes in your copy…");
                    self.turn = Some(Turn::Own(copy, release));
                }
                Wish::Get if self.getting.is_none() => {
                    let getting = Arc::new(Getting::default());
                    self.getting = Some(Arc::clone(&getting));
                    self.turn = Some(Turn::Get(getting));
                }
                Wish::Get => {}
                Wish::Say(words) => self.toasts.say(words),
                Wish::Warn(words) => self.toasts.warn(words),
                Wish::TakeBack(words) => self.toasts.take_back(&words),
            }
        }
        if ordered {
            for n in self.doer.news(PATIENCE) {
                self.hear(n);
            }
        }
        if any {
            ctx.request_repaint();
        }
    }

    // ---- what is seen ----------------------------------------------------------------------------

    pub(crate) fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        for n in self.doer.news(Duration::ZERO) {
            self.hear(n);
        }
        let ctx = ui.ctx().clone();
        self.hands.begin(&ctx);
        self.look_before(&ctx);
        let shown = Arc::clone(self.before.shown.as_ref().unwrap_or(&self.picture));
        let sight = self.sight.get_mut();
        sight.begin(frame, &self.jobs, &shown);
        let icons = self.icons.get_mut();
        icons.begin(&ctx, &self.jobs, &self.files, self.months.now);
        self.shapes.get_mut().begin(&ctx, !frame.gpu.is_imaginary());
        let rect = ui.max_rect();
        let look = Look::of(ui);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.panel);
        let (top, rest) = draw::cut(rect, 36.0);
        let (strip, rest) = draw::cut(rest, months::HEIGHT);
        if let Some(folder) = &self.folder {
            let (folder, world) = (folder.clone(), Arc::clone(&self.world));
            let look = move || shelf::landed(&folder, &world.annals);
            self.landed.want(&self.jobs, &(), look);
        }
        self.take_in_what_grew(&ctx);
        let changed = self.is_changed(&ctx);
        let taken = self.taken();
        let annals = &self.world.annals;
        let tells = [
            (Notice::Changed, changed),
            (Notice::Unread, !annals.problems.is_empty()),
            (Notice::Landed, taken.is_some_and(Landed::is_all)),
            (Notice::Stopped, annals.stopped.is_some()),
            (Notice::Moved, moved(annals).is_some()),
        ];
        let tells = tells
            .into_iter()
            .find(|t| t.1 && !self.known.contains(&t.0));
        let tells_any = tells.is_some() || self.question.is_some();
        let (notice, rest) = draw::cut(rest, if tells_any { NOTICE } else { 0.0 });
        let (middle, bottom) = draw::cut(rest, rest.height() - 24.0);
        let mut wishes = self.look_at_the_game();
        wishes.append(&mut self.top(ui, top));
        wishes.extend(self.strip(ui, strip));
        if let Some(what) = self.question.clone() {
            wishes.extend(self.asks(ui, notice, what));
        } else if let Some((what, _)) = tells {
            wishes.extend(self.notice(ui, notice, what));
        }
        (self.census).want(&self.jobs, &self.picture, self.months.now);
        // What was said of a change isn't about another month, or another thing.
        let (at, thing) = (self.months.now, self.thing());
        self.status = self.status.take().filter(|s| s.is_of(at, thing));
        let now = Now {
            world: &self.world,
            picture: &self.picture,
            shown: &shown,
            jobs: &self.jobs,
            at: self.months.now,
            thing: self.thing(),
            hands: &self.hands,
            taste: &self.taste,
            things: &self.things,
            files: &self.files,
            hangs: &self.hangs,
            icons: &self.icons,
            shapes: &self.shapes,
            sight: &self.sight,
            census: self.census.get(),
            sent: &self.sent,
            judged: &self.judged,
            looks: &self.looks,
            shared: self.shared.as_ref(),
            others: &self.others,
            olds: self.olds,
            folder: self.folder.as_deref(),
            landed: self.landed.get(),
            taken,
            play: self.glance.as_ref(),
            lands: self.lands.is_some(),
            along: self.outing.as_ref().map(|o| &o.choice),
            waits: self.doer.waits(),
            wishes: RefCell::default(),
        };
        now.hangs.look(&now);
        // What is about one thing or place is all of the world that is shown.
        let then = now.as_shown();
        let mut middle = draw::area(ui, middle);
        let here = self.center.page();
        let whole = matches!(here, Page::Map(_) | Page::Inside(_));
        let (nav, center, form) = (&mut self.nav, &mut self.center, &mut self.form);
        Split::across()
            .pane("where", 230.0)
            .rest("page")
            .pane("thing", 430.0)
            .show(&mut middle, &mut self.panes, |ui, name| match name {
                "where" => (now.hands).show(ui, Part::Where, |ui| nav.show(ui, &now, &here)),
                "page" => now.hands.show(ui, Part::Page, |ui| {
                    center.show(ui, if whole { &then } else { &now });
                }),
                _ => now.hands.show(ui, Part::Thing, |ui| form.show(ui, &then)),
            });
        wishes.append(&mut now.wishes.into_inner());
        wishes.append(&mut then.wishes.into_inner());
        wishes.append(&mut self.bottom(ui, bottom));
        if let Some(mut pictures) = self.pictures.take() {
            let now = self.now();
            let open = pictures.show(&ctx, &now);
            wishes.append(&mut now.wishes.into_inner());
            self.pictures = open.then_some(pictures);
        } else if let Some(mut shaping) = self.shaping.take() {
            let now = self.now();
            let open = shaping.show(&ctx, &now);
            wishes.append(&mut now.wishes.into_inner());
            self.shaping = open.then_some(shaping);
        } else if let Some(mut parts) = self.parts.take() {
            let now = self.now();
            let open = parts.show(&ctx, &now);
            wishes.append(&mut now.wishes.into_inner());
            self.parts = open.then_some(parts);
        } else if let Some(adds) = &mut self.adds {
            match adds.show(&ctx) {
                Did::Asks => {}
                Did::Make(title, month) => self.turn = Some(Turn::Update(title, month)),
                Did::Cancel => self.adds = None,
            }
        } else if let Some(p) = &mut self.pick {
            let (wish, open) = p.show(&ctx);
            wishes.extend(wish);
            if !open {
                self.pick = None;
            }
        } else {
            wishes.append(&mut self.commands(&ctx, frame));
        }
        let icons = self.icons.get_mut();
        icons.end(&self.jobs, &self.files, self.months.now);
        self.shapes.get_mut().end(&self.jobs);
        if let Some(toast) = self.toasts.show(&ctx) {
            if let Some(offer) = self.offers.remove(&toast) {
                let work = &self.picture.work;
                let act = offer.act.as_ref();
                wishes.push(match act.and_then(|act| work.number_of(act)) {
                    _ if offer.revision == self.picture.revision => quiet(Order::Undo),
                    Some(n) => quiet(Order::Drop(vec![n])),
                    // It was taken back, or more was done to it.
                    None => Wish::Say(
                        "That change was edited or undone since. See Your Changes for the current \
                         list."
                            .to_owned(),
                    ),
                });
            }
        }
        self.grant(&ctx, wishes);
        self.dropped(&ctx);
        self.stay(&ctx);
        let pictures = self.pictures.is_some() || self.shaping.is_some() || self.parts.is_some();
        let picks = self.pick.is_some() || self.adds.is_some() || pictures;
        self.hands.settle(&ctx, picks || self.palette.is_open());
        if self.makes {
            strokes::hold(&ctx);
        }
        // What can be pressed there is only known once all is worked out that was typed: Enter and
        // Tab wait for that, and don't come to what stands there a moment before.
        let behind = self.jobs.take_behind() || self.doer.waits();
        if behind
            && matches!(
                self.center.page(),
                Page::Send | Page::Answer | Page::Rule(_)
            )
        {
            strokes::hold_steps(&ctx);
        }
        // What was just done shows in this frame.
        let thing = self.thing();
        if self.sight.get_mut().draw(frame, thing) {
            ctx.request_repaint();
        }
    }

    /// Shows the world without the changes while the person holds down what does that.
    fn look_before(&mut self, ctx: &egui::Context) {
        let wants = self.before.pressed || ctx.input(|i| i.key_down(Key::F6));
        if wants == self.before.shown.is_some() {
            return;
        }
        // What is being typed is taken first, as it is wherever else a field is left.
        if wants && ctx.text_edit_focused() {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            ctx.request_repaint();
            return;
        }
        self.before.shown = wants.then(|| Arc::new(self.picture.without()));
        let shown = self.before.shown.as_ref().unwrap_or(&self.picture);
        self.things.forget();
        let touched = self.picture.view().draft.items();
        self.sight.get_mut().follow(shown, &touched);
    }

    /// Opens a file that was let go of over the window, and says that this can be done with one
    /// that is held over it.
    fn dropped(&mut self, ctx: &egui::Context) {
        let (held, files) = ctx.input(|i| {
            let files = i.raw.dropped_files.iter();
            let files: Vec<PathBuf> = files.map(|f| f.path().to_owned()).collect();
            (!i.raw.hovered_files.is_empty(), files)
        });
        let shared = self.shared.as_ref();
        let shared = shared.is_some_and(|s| files.iter().all(|f| s.is_one(f)));
        match &files[..] {
            [] => {}
            [one] if texture::is_one(one) => {
                // It is for what the page is for that is open.
                let page = match self.center.leaf().page() {
                    Page::Icon(_, what) => Page::Icon(Some(one.clone()), what),
                    Page::Texture(_, lay) => Page::Texture(Some(one.clone()), lay),
                    _ => Page::Texture(Some(one.clone()), None),
                };
                self.grant(ctx, vec![Wish::Open(page)]);
            }
            [one] if model::is_one(one) => {
                let what = match self.center.leaf().page() {
                    Page::Model(_, what) => what,
                    _ => None,
                };
                let page = Page::Model(Some(one.clone()), what);
                self.grant(ctx, vec![Wish::Open(page)]);
            }
            more if shared => {
                let mut all = match self.center.leaf().page() {
                    Page::Take(before) => before,
                    _ => Vec::new(),
                };
                let new = more.iter().filter(|f| !all.contains(f));
                let new: Vec<PathBuf> = new.cloned().collect();
                all.extend(new);
                self.grant(ctx, vec![Wish::Open(Page::Take(all))]);
            }
            [one] => self.grant(ctx, vec![Wish::File(one.clone())]),
            _ => self.toasts.warn("Drop only one file at a time."),
        }
        if held {
            draw::over(ctx, "Drop to open");
        }
    }

    /// Goes to where `among` stand. Some classes are asked for, so that what stands as one of them
    /// stands out wherever it is.
    fn show_on_map(&mut self, among: Among) {
        self.sight.get_mut().go_to(Go::Things(among.items.clone()));
        let (view, schema) = (self.picture.view(), &self.world.annals.schema);
        let mut kinds = among.items.iter().map(|i| view.kind_of(*i));
        if kinds.any(|k| schema.stands(k).is_none()) {
            self.open(&Page::Map(Asked::of(among)));
        } else {
            self.open_map();
        }
    }

    /// Goes to a map, unless one is shown.
    fn open_map(&mut self) {
        if !matches!(self.center.leaf(), Leaf::Map(_)) {
            self.center.open(&Page::Map(Asked::default()));
        }
        self.hands.go(Part::Page);
    }

    /// Whether the changes are the person's, and saved into the world, which is theirs too.
    fn saves(&self) -> bool {
        self.world.home.whose == Whose::Own && self.picture.theirs.is_none()
    }

    /// Whether an update can be added at the end of the world: it is the person's own, and all its
    /// months are here.
    fn adds_updates(&self) -> bool {
        self.saves() && self.world.annals.stopped.is_none()
    }

    /// The line at the top: which world, which month, and the person's changes.
    fn top(&mut self, ui: &mut Ui, rect: Rect) -> Vec<Wish> {
        let mut wishes = Vec::new();
        let look = Look::of(ui);
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD + 4.0, 4.0)));
        ui.spacing_mut().item_spacing.x = 6.0;
        let m = &self.world.months[self.months.now];
        let works = self.away.works(self.months.now);
        let annals = &self.world.annals;
        // A month of the world this one starts from is only looked at.
        let others = annals.layers[self.months.now].others;
        let words = if others || works.is_some() {
            "Viewing"
        } else {
            "Editing"
        };
        draw::say(&mut ui, words, theme::text(), look.weak);
        draw::say(&mut ui, &m.name, theme::title(), look.text);
        if !m.title.is_empty() && m.title != m.name {
            draw::say(&mut ui, format!("· {}", m.title), theme::title(), look.weak);
        }
        let begun = annals.begun.as_ref().filter(|_| others);
        if let Some(begun) = begun {
            let words = format!("part of {}, can't be changed here", begun.title);
            draw::say(&mut ui, words, theme::text(), look.weak);
        }
        let back = works.or(others.then(|| self.world.last()));
        // Where the world goes no further than this, there is nothing to go back to.
        if let Some(works) = back.filter(|m| *m != self.months.now) {
            let words = format!("Back to {}", self.world.months[works].name);
            if draw::link(&mut ui, &words).clicked() {
                wishes.push(Wish::Month(works));
            }
        }
        let received = self.picture.theirs.is_some();
        let saves = self.saves();
        let before = self.before.shown.is_some();
        if before {
            let chip = Chip::new("Changes hidden").mark(Mark::Later);
            ui.add(chip.shape(Icon::Back));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let n = self.picture.work.acts().len();
            let (words, page) = match n {
                _ if received => ("Review".to_owned(), Page::Review),
                0 => ("Your Changes".to_owned(), Page::Changes),
                n => (format!("Your Changes ({n})"), Page::Changes),
            };
            let button = egui::Button::new(egui::RichText::new(words).font(theme::bold()));
            if ui.add(button).clicked() {
                wishes.push(Wish::Open(page));
            }
            if saves {
                // A value that is being typed is a change as soon as the button is pressed.
                let any = n > 0 || self.form.is_typing() || self.doer.waits();
                let r = draw::main_button(ui, "Save", any);
                if r.on_hover_text("Ctrl+S").clicked() && any {
                    wishes.push(Wish::Save);
                }
            }
            let held = n > 0 && {
                let r = draw::way(ui, "Hide Changes", before);
                r.is_pointer_button_down_on()
                    | r.on_hover_text("Hold to see the world without these changes (F6)")
                        .is_pointer_button_down_on()
            };
            if held != self.before.pressed {
                self.before.pressed = held;
                ui.ctx().request_repaint();
            }
            let (undo, redo) = self.picture.work.can();
            for (words, can, order, keys) in [
                ("Redo", redo, Order::Redo, "Ctrl+Y"),
                ("Undo", undo, Order::Undo, "Ctrl+Z"),
            ] {
                if draw::quiet_button(ui, words, can)
                    .on_hover_text(keys)
                    .clicked()
                    && can
                {
                    wishes.push(quiet(order));
                }
            }
            if draw::quiet_button(ui, "Commands", true)
                .on_hover_text("Ctrl+K")
                .clicked()
            {
                self.palette.open();
            }
            if let Some(glance) = &self.glance {
                wishes.append(&mut play::mark(ui, glance, &m.name));
            }
        });
        wishes
    }

    /// The months, and after the last of a world of the person's own what adds another.
    fn strip(&mut self, ui: &mut Ui, rect: Rect) -> Option<Wish> {
        let (mut rect, mut wish) = (rect, None);
        if self.adds_updates() {
            let (strip, side) = rect.split_left_right_at_x(rect.max.x - NEW_UPDATE);
            rect = strip;
            let size = egui::vec2(NEW_UPDATE - 2.0 * PAD, theme::ROW + 4.0);
            let at = Rect::from_center_size(side.center(), size);
            let button = egui::Button::new("+ New Update");
            wish = (ui.put(at, button).clicked()).then_some(Wish::NewUpdate);
        }
        let mut ui = draw::area(ui, rect);
        let now = self.now();
        let thing = now.thing.and_then(|t| now.look(t));
        let here = |at: usize| {
            thing.as_ref().is_some_and(|t| {
                let at = u16::try_from(at).unwrap_or(u16::MAX);
                let mut steps = t.life.fields.values().flatten();
                t.life.present.iter().any(|p| p.0 == at) || steps.any(|s| s.layer == at)
            })
        };
        let months: Vec<Month<'_>> = self
            .world
            .months
            .iter()
            .enumerate()
            .map(|(i, m)| Month {
                year: m.year,
                month: m.month,
                called: (i == 0).then(|| m.name.as_str().into()),
                changed: m.changed,
                special: match (m.on_file, m.title.as_str()) {
                    (true, title) => {
                        Some(format!("{title}, a reference world (complete data)").into())
                    }
                    (false, _) => None,
                },
                yours: self.yours.get(i).copied().unwrap_or(false),
                here: here(i),
            })
            .collect();
        let was = self.months.now;
        let (hands, at) = (&self.hands, &mut self.months);
        let answer = hands.show(&mut ui, Part::Months, |ui| {
            Months::new("months", &months).show(ui, at)
        });
        if answer.moved && self.months.now != was {
            self.things.forget();
            ui.ctx().request_repaint();
        }
        wish
    }

    fn now(&self) -> Now<'_> {
        Now {
            world: &self.world,
            picture: &self.picture,
            shown: self.before.shown.as_ref().unwrap_or(&self.picture),
            jobs: &self.jobs,
            at: self.months.now,
            thing: self.thing(),
            hands: &self.hands,
            taste: &self.taste,
            things: &self.things,
            files: &self.files,
            hangs: &self.hangs,
            icons: &self.icons,
            shapes: &self.shapes,
            sight: &self.sight,
            census: self.census.get(),
            sent: &self.sent,
            judged: &self.judged,
            looks: &self.looks,
            shared: self.shared.as_ref(),
            others: &self.others,
            olds: self.olds,
            folder: self.folder.as_deref(),
            landed: self.landed.get(),
            taken: self.taken(),
            play: self.glance.as_ref(),
            lands: self.lands.is_some(),
            along: self.outing.as_ref().map(|o| &o.choice),
            waits: self.doer.waits(),
            wishes: RefCell::default(),
        }
    }

    /// Does what was asked of the game as soon as it can be, and looks how far it is.
    fn look_at_the_game(&mut self) -> Vec<Wish> {
        let Some(mut outing) = self.outing.take() else {
            return Vec::new();
        };
        let there = matches!(self.center.leaf(), Leaf::Play(_));
        let now = self.now();
        outing.settle(&now, &self.piece, there);
        let wishes = now.wishes.into_inner();
        let with = (&self.jobs, self.piece.as_str());
        self.glance = Some(outing.glance(with, &self.picture, self.months.now, there));
        self.outing = Some(outing);
        wishes
    }

    /// How much the world has by now of the piece of work that is open, when it was sent and
    /// nothing was done to it since.
    fn taken(&self) -> Option<Landed> {
        let landed = self.landed.get().filter(|_| self.picture.revision == 0)?;
        landed.get(&self.piece).copied()
    }

    /// The line that asks the person something before it is done.
    fn asks(&mut self, ui: &mut Ui, rect: Rect, what: Question) -> Option<Wish> {
        let look = Look::of(ui);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.ask.wash);
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD + 4.0, 2.0)));
        ui.spacing_mut().item_spacing.x = 10.0;
        let (words, yes) = match what {
            Question::Here(_) => ("Use this change set here?", "Use Here"),
            Question::Away => (
                "Archive this change set? Its changes aren't in the world's files.",
                "Archive",
            ),
        };
        draw::say(&mut ui, words, theme::text(), look.text);
        let done = ui.button(yes).clicked();
        if done || ui.button("Cancel").clicked() {
            self.question = None;
        }
        done.then(|| match what {
            Question::Here(name) => Wish::Work(Which::Here(name)),
            Question::Away => quiet(Order::Away),
        })
    }

    /// The line that says what the person should know of the world before they go on.
    fn notice(&mut self, ui: &mut Ui, rect: Rect, what: Notice) -> Option<Wish> {
        let look = Look::of(ui);
        let ground = match what {
            Notice::Landed => look.new.wash,
            Notice::Changed | Notice::Unread | Notice::Stopped | Notice::Moved => look.ask.wash,
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, ground);
        let mut wish = None;
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD + 4.0, 2.0)));
        ui.spacing_mut().item_spacing.x = 10.0;
        match what {
            Notice::Changed => {
                self.changed(&mut ui, look);
                return None;
            }
            Notice::Unread => self.unread(&mut ui, look),
            Notice::Landed => {
                let words = "All of these changes are now in the world.";
                draw::say(&mut ui, words, theme::text(), look.text);
                if ui.button("Archive").clicked() {
                    wish = Some(quiet(Order::Away));
                }
            }
            Notice::Stopped => wish = self.stopped(&mut ui, look),
            Notice::Moved => {
                let words = moved(&self.world.annals).unwrap_or_default();
                draw::say(&mut ui, &words, theme::text(), look.text);
            }
        }
        if !(what == Notice::Stopped && self.getting.is_some())
            && draw::quiet_button(&mut ui, "Dismiss", true).clicked()
        {
            self.known.push(what);
        }
        wish
    }

    /// Whether another program wrote into the world since it was read, as far as is known: its files
    /// are looked at each time the person comes back to the window.
    fn is_changed(&mut self, ctx: &egui::Context) -> bool {
        let back = |e: &egui::Event| matches!(e, egui::Event::WindowFocused(true));
        if ctx.input(|i| i.events.iter().any(back)) {
            self.returns += 1;
        }
        if self.returns == 0 {
            return false;
        }
        let world = Arc::clone(&self.world);
        let look = move || world.annals.otherwise();
        self.changed.want(&self.jobs, &self.returns, look);
        let now = self.changed.get().copied().flatten();
        // What is being written here is no other program's.
        let other = now.is_some() && now != self.later && !self.doer.waits();
        // It is read again already.
        other && (self.grown.is_none() || self.unread)
    }

    /// Reads the world again when the program that edits land changed the rows of one of its updates,
    /// or added a pack or artwork: what was changed here stays. While the person types something or holds it, that
    /// waits.
    fn take_in_what_grew(&mut self, ctx: &egui::Context) {
        let Some(grown) = self.watch.as_ref().and_then(Watch::grown) else {
            return;
        };
        let types = self.form.is_typing() || lyceum_widgets::is_typed(ctx);
        let holds = types || ctx.input(|i| i.pointer.any_down());
        let waits = holds || self.doer.waits() || self.turn.is_some() || self.getting.is_some();
        if self.question.is_none() && !waits && self.grown != Some(grown) {
            (self.grown, self.unread) = (Some(grown), false);
            self.turn = Some(Turn::Read);
        }
    }

    /// That another program wrote into the world. What was changed here stays: it is looked at anew in
    /// the world as it is read again.
    fn changed(&mut self, ui: &mut Ui, look: &Look) {
        let words = "Another program changed this world.";
        draw::say(ui, words, theme::text(), look.text);
        let reload = ui.button("Reload").clicked();
        if reload {
            self.turn = Some(Turn::Read);
        }
        // Until it is changed once more.
        if draw::quiet_button(ui, "Later", true).clicked() || reload {
            self.later = self.changed.get().copied().flatten();
        }
    }

    /// That files of the world can't be read, and why the first can't.
    fn unread(&mut self, ui: &mut Ui, look: &Look) {
        let annals = &self.world.annals;
        let root = format!("{}{}", annals.root().display(), std::path::MAIN_SEPARATOR);
        let all: Vec<String> = annals
            .problems
            .iter()
            .map(|p| p.replace(&root, ""))
            .collect();
        let first = all.first().map_or("", String::as_str);
        let more = match all.len() {
            0 | 1 => String::new(),
            n => format!(" (and {} more)", lyceum_annals::tell::number(n - 1)),
        };
        if ui.button("Reload").clicked() {
            self.turn = Some(Turn::Read);
        }
        let words = format!("Some world files couldn't be read and were skipped. {first}{more}");
        cut_short(ui, look, &words).on_hover_text(all[..all.len().min(20)].join("\n"));
    }

    /// That some of the world's months aren't there, and how they can be got when what they need isn't
    /// on this computer; what is, and can't be read, comes no better from a download.
    fn stopped(&mut self, ui: &mut Ui, look: &Look) -> Option<Wish> {
        let mut wish = None;
        let stopped = self.world.annals.stopped.as_ref()?;
        let words = missing::words(stopped);
        let lacks = &stopped.lacks;
        if !lacks.missing {
            cut_short(ui, look, &words).on_hover_text(words);
            return None;
        }
        draw::say(ui, words, theme::text(), look.text).on_hover_text(&lacks.why);
        if let Some(getting) = &self.getting {
            missing::far(ui, getting);
        } else if self.gets && ui.button("Download").clicked() {
            wish = Some(Wish::Get);
        }
        wish
    }

    /// The line at the bottom: what became of the last change.
    fn bottom(&self, ui: &mut Ui, rect: Rect) -> Vec<Wish> {
        let now = self.now();
        let look = Look::of(ui);
        ui.painter().hline(
            rect.x_range(),
            rect.min.y,
            egui::Stroke::new(1.0, look.edge),
        );
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD + 4.0, 1.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let words = if self.doer.waits() || self.jobs.busy() {
                "Working…"
            } else {
                self.world.name.as_str()
            };
            draw::say(ui, words, theme::small(), look.faint);
            ui.add_space(PAD);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                self.said(ui, &now);
            });
        });
        now.wishes.into_inner()
    }

    /// What became of the last change, as much of it as there is room for, and what can be done
    /// about it.
    fn said(&self, ui: &mut Ui, now: &Now<'_>) {
        let Some(s) = &self.status else {
            return;
        };
        let look = Look::of(ui);
        let others_too = s.alone.map(|n| (n, "Apply change to more…"));
        let keep = s
            .keep
            .map(|(n, l)| (n, format!("Keep in {} Too", now.month(l))));
        let wide = |words: &str| {
            let said = ui
                .painter()
                .layout_no_wrap(words.to_owned(), theme::text(), look.accent);
            said.size().x + 4.0 + 2.0 * ui.spacing().item_spacing.x
        };
        let links = others_too.as_ref().map_or(0.0, |w| wide(w.1))
            + keep.as_ref().map_or(0.0, |w| wide(&w.1));
        let room = (ui.available_width() - links).max(0.0);
        let ink = if s.look { look.ask.ink } else { look.weak };
        ui.scope(|ui| {
            ui.set_max_width(room);
            if s.words.is_empty() {
                return;
            }
            let words = egui::RichText::new(&s.words).font(theme::text()).color(ink);
            // What there is no room for is told where the pointer rests on it.
            ui.add(egui::Label::new(words).selectable(false).truncate());
        });
        if let Some((n, words)) = others_too {
            ui.add_space(4.0);
            if draw::link(ui, words).clicked() {
                others(now, n);
            }
        }
        if let Some((n, words)) = keep {
            ui.add_space(4.0);
            let act = self.picture.work.act(n);
            if let Some(act) = act.filter(|_| draw::link(ui, &words).clicked()) {
                let act = Act {
                    stays: true,
                    ..act.clone()
                };
                now.order(Order::Change(n, act), false);
            }
        }
    }

    fn commands(&mut self, ctx: &egui::Context, frame: &mut Frame<'_>) -> Vec<Wish> {
        let ctrl = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let (undo, redo) = self.picture.work.can();
        let (back, ahead) = self.center.can();
        let thing = self.thing().and_then(|t| self.now().look(t));
        let when = |c: Command<'static>, can: bool, why: &'static str| {
            if can {
                c
            } else {
                c.not_now(why)
            }
        };
        let release = self.world.home.whose == Whose::Release;
        let artwork = look::why_not(&self.now());
        let one = thing.is_some();
        let received = self.picture.theirs.is_some();
        let (changes, send) = if received {
            ("View All Changes", "Finish Review")
        } else {
            ("View Your Changes", "Send for Review")
        };
        // In a list what is done is done to all that is chosen there, elsewhere to the one thing
        // that is looked at.
        let list = (self.center.list()).filter(|_| self.hands.at() != Part::Thing);
        let many = list.map_or(1, |l| l.many_chosen()).max(1);
        let one_can = |v: Verb| thing.as_ref().is_some_and(|t| v.can(t));
        let viewed = self.now().is_others();
        let can = |v: Verb| (many > 1 && !(viewed && v.changes())) || one_can(v);
        let not = |why: &'static str| match viewed {
            true => "This month can only be viewed",
            false => why,
        };
        let it = match many {
            1 => "Selection".to_owned(),
            _ => format!("{} Selected Entries", number(many)),
        };
        let mut all = vec![
            when(
                Command::new("undo", "Undo").keys(ctrl, Key::Z),
                undo,
                "Nothing to undo",
            ),
            when(
                Command::new("redo", "Redo").keys(ctrl, Key::Y),
                redo,
                "Nothing to redo",
            ),
            Command::new("changes", changes).keys(ctrl | shift, Key::Y),
            Command::new("send", send).keys(ctrl | shift, Key::S),
            when(
                if self.saves() {
                    Command::new("save", "Save")
                        .keys(ctrl, Key::S)
                        .also("merge write commit apply keep world files")
                } else {
                    Command::new("merge", "Merge into World…")
                        .also("save write commit apply keep world files")
                },
                !release
                    && (self.picture.work.acts().len() > 0
                        || self.saves() && (self.form.is_typing() || ctx.text_edit_focused())),
                if release { RELEASE } else { "No changes yet" },
            ),
            Command::new("open", "Open Change File or Review…").keys(ctrl, Key::O),
            when(
                Command::new("own", "Import from Older Copy…")
                    .also("release upgrade update new version merge rebase migrate own copy")
                    .tip("Get the changes you made in an older copy of this world"),
                !release,
                "Open your own world to import into it",
            ),
            when(
                Command::new("take", "Import Files…")
                    .also("add load open shared emotes script sql json"),
                self.shared.is_some(),
                "This world doesn't support importing files",
            ),
            when(
                Command::new("texture", "Import Texture…")
                    .also("add load own picture image png artwork"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("model", "Import Model…")
                    .also("add load own 3d mesh gltf glb artwork"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("import icon", "Import Icon…")
                    .also("add load own picture image png artwork"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("art looks", "Looks").also("your own artwork clothing armor"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("art textures", "Textures").also("your own artwork pictures images"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("art models", "Models").also("your own artwork 3d meshes"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("art icons", "Icons").also("your own artwork pictures images"),
                artwork.is_none(),
                artwork.unwrap_or_default(),
            ),
            when(
                Command::new("new work", "New Change Set").tip(NEW),
                self.picture.work.acts().len() > 0,
                "The current change set is empty",
            ),
            when(
                Command::new("away", "Archive Change Set"),
                self.picture.work.acts().len() > 0,
                "The current change set is empty",
            ),
            when(
                Command::new("shelf", "All Change Sets").also("archived merged restore undo old"),
                self.olds || !self.others.is_empty(),
                "There are no other change sets",
            ),
            Command::new("find", "Search")
                .keys(ctrl, Key::F)
                .also("find look for filter query"),
            Command::new("examples", "Search Syntax Help").also("how to filter query examples"),
            Command::new("again", "Refresh Page").keys(Modifiers::NONE, Key::F5),
            when(
                Command::new("many", "Bulk Edit…")
                    .keys(ctrl, Key::R)
                    .also("change many mass replace all every rule batch")
                    .tip("Change all the results of a search at once"),
                !viewed,
                not(""),
            ),
            Command::new("month", "Month Overview").keys(ctrl, Key::Num0),
            Command::new("game", "Era Features / Rules")
                .also("systems formulas starting characters"),
            Command::new("map", "Switch Between List and Map").keys(ctrl, Key::M),
            Command::new("next", "Next Month").keys(ctrl, Key::PageDown),
            Command::new("last", "Previous Month").keys(ctrl, Key::PageUp),
            when(
                Command::new("back", "Back").keys(Modifiers::ALT, Key::ArrowLeft),
                back,
                "No earlier page",
            ),
            when(
                Command::new("ahead", "Forward").keys(Modifiers::ALT, Key::ArrowRight),
                ahead,
                "No later page",
            ),
            Command::new("tab", "New Tab").keys(ctrl, Key::T),
            Command::new("close", "Close Tab").keys(ctrl, Key::W),
            Command::new("next tab", "Next Tab").keys(ctrl, Key::Tab),
            when(
                Command::new("uses", "Find References")
                    .keys(ctrl, Key::U)
                    .also("used by uses who where sells drops gives makes"),
                one,
                "Nothing selected",
            ),
            when(
                Command::new("show", format!("Show {it} on Map")).keys(ctrl | shift, Key::M),
                can(Verb::Show),
                "It isn't placed anywhere",
            ),
            when(
                Command::new("put", "Place on Map")
                    .keys(ctrl, Key::G)
                    .also("put spawn add another placement location ground"),
                one_can(Verb::Put),
                not("It can't be placed on the map"),
            ),
            when(
                Command::new("another", "Duplicate")
                    .keys(ctrl | shift, Key::D)
                    .also("copy clone make another like it"),
                one_can(Verb::Another),
                not("Nothing selected"),
            ),
            when(
                Command::new("make", "Create Content")
                    .keys(ctrl, Key::N)
                    .also("make new something add weenie"),
                !viewed,
                not(""),
            ),
            when(
                Command::new("recipes", "Show Recipes")
                    .also("craft cook cooking alchemy fletching tinker dye combine use on"),
                one_can(Verb::Recipes),
                "The selection can't have recipes",
            ),
            when(
                Command::new("new recipe", "New Recipe")
                    .also("craft cook combine create make add use on"),
                self.world.annals.schema.crafts.is_some() && !viewed,
                not("This world has no recipes"),
            ),
            when(
                Command::new("put back", format!("Revert {it} to Previous Month"))
                    .also("restore reset put back undo"),
                can(Verb::PutBack),
                not("Not changed this month"),
            ),
            when(
                Command::new("take out", format!("Remove {it} from This Month Onward"))
                    .keys(ctrl, Key::Delete)
                    .also("delete take out"),
                can(Verb::TakeOut),
                not("Not in this month"),
            ),
            when(
                Command::new("bring", format!("Move {it} to This Month"))
                    .also("bring earlier from later month"),
                can(Verb::Bring),
                not("Only for content added in a later month"),
            ),
            Command::new("wrong", "Possible Problems")
                .also("errors warnings issues mistakes faults check validate missing wrong"),
            Command::new("light", "Switch Light / Dark Theme").keys(ctrl | shift, Key::L),
            when(
                Command::new("field", "Add or Go to Field…")
                    .keys(ctrl | shift, Key::F)
                    .also("property value set new"),
                thing.as_ref().is_some_and(|t| t.can_edit()),
                not("Nothing selected in this month"),
            ),
            when(
                Command::new(
                    "to thing",
                    match self.hands.at() {
                        Part::Thing => "Focus Page",
                        _ => "Focus Details",
                    },
                )
                .keys(Modifiers::NONE, Key::F4)
                .also("form fields properties inspector right panel keyboard"),
                one,
                "Nothing selected",
            ),
            Command::new(
                "to where",
                match self.hands.at() {
                    Part::Where => "Focus Page",
                    _ => "Focus Sidebar",
                },
            )
            .keys(shift, Key::F4)
            .also("left panel navigation keyboard"),
            Command::new("where", "Show / Hide Sidebar").keys(ctrl, Key::B),
            Command::new("thing", "Show / Hide Details").keys(ctrl | shift, Key::B),
        ];
        if received {
            all.push(Command::new("review", "Review Changes Sent to You"));
        } else if self.sent.answer.is_some() {
            all.push(Command::new("answer", "View Review Results"));
        }
        if self.saves() && self.sent.wrote.is_some() {
            all.push(Command::new("unsave", "Undo Last Save").also("merge revert take back"));
        }
        if self.saves() {
            all.push(when(
                Command::new("new update", "New Update…")
                    .also("add create make month patch timeline")
                    .tip("Adds an update to your world, after its last month"),
                self.adds_updates(),
                "Some months of this world aren't on this computer",
            ));
        }
        if let Some(glance) = &self.glance {
            let month = &self.world.months[self.months.now].name;
            all.extend([
                Command::new("play", format!("Play {month}"))
                    .keys(ctrl, Key::P)
                    .also("game start run test try launch"),
                Command::new("player", "Set Up Test Character")
                    .also("game play level class profession inventory equipment items"),
                when(
                    Command::new("see", "View Selection in Game")
                        .keys(ctrl | shift, Key::P)
                        .also("play test try see"),
                    one_can(Verb::See),
                    "The selection can't be viewed in game",
                ),
                when(
                    Command::new("talk", "Test Conversation")
                        .also("play try talk npc emote script use give"),
                    thing
                        .as_deref()
                        .is_some_and(|t| script(&self.now(), t).is_some()),
                    "No weenie selected",
                ),
                when(
                    Command::new("roll", "Roll Loot Table")
                        .also("roll it treasure drop chance test try"),
                    thing
                        .as_deref()
                        .is_some_and(|t| rolls(&self.now(), t).is_some()),
                    "No loot table selected",
                ),
                when(
                    Command::new("along", format!("Add {it} to Starting Inventory")),
                    can(Verb::Along),
                    "The selection can't be carried",
                ),
                when(
                    Command::new("stop", "Stop Playing").also("game quit end exit"),
                    glance.of.is_some(),
                    "The game isn't running",
                ),
            ]);
        }
        if self.palette.is_open() {
            let (now, thing) = (self.now(), thing.as_deref());
            all.extend([when(
                Command::new("icon", "Change Icon…").also(
                    "picture image \
                                                                                    look",
                ),
                thing.is_some_and(|t| can_choose_icon(&now, t)),
                "The selection can't have an icon, or the DAT files are missing",
            )]);
            for (field, words, also) in shape::COMMANDS {
                all.push(when(
                    Command::new(format!("look {field}"), words).also(also),
                    thing.is_some_and(|t| now.can_choose_shape(t, field)),
                    "The selection has no such look, or the DAT files are missing",
                ));
            }
            all.push(when(
                Command::new("edit look", "Edit Look…")
                    .also("recolor dye colors parts textures clothing appearance"),
                thing.is_some_and(|t| look::can(&now, t)),
                "The selection can't have a look, or the DAT files are missing",
            ));
            all.push(when(
                Command::new("model for", "Import Model for Selection…")
                    .also("add own 3d mesh gltf glb artwork"),
                thing.is_some_and(|t| model::can(&now, t)),
                "The selection can't have a model, or the DAT files are missing",
            ));
            all.push(when(
                Command::new("borrow", "Borrow Look…")
                    .also("another month model clothing appearance picture"),
                thing.is_some_and(|t| borrow::can(&now, t)),
                "The selection can't borrow a look, or the DAT files are missing",
            ));
            all.extend([when(
                Command::new("leads", "Show Destination on Map").also("portal leads to place exit"),
                thing.is_some_and(|t| Whereabouts::of_thing(&now, t).is_some()),
                "The selection has no destination",
            )]);
            // Every month is a command, by its name and its title.
            for (i, m) in self.world.months.iter().enumerate() {
                let words = format!("{} {}", m.name, m.title);
                all.push(Command::new(format!("go {i}"), words).group("Go to"));
            }
            for (i, p) in self.others.iter().enumerate() {
                let words = p.words(&self.world);
                let group = if p.received {
                    "Sent to you"
                } else {
                    "Other change sets"
                };
                all.push(Command::new(format!("work {i}"), words).group(group));
            }
        }
        let mut wishes = Vec::new();
        let chosen = Palette::new(&all).show(ctx, &mut self.palette);
        wishes.extend(self.palette.refused().map(Wish::Warn));
        let Some(name) = chosen.map(|i| all[i].name().to_owned()) else {
            return wishes;
        };
        let mut verb = None;
        match name.as_str() {
            "undo" => wishes.push(quiet(Order::Undo)),
            "redo" => wishes.push(quiet(Order::Redo)),
            "changes" => wishes.push(Wish::Open(Page::Changes)),
            "send" => wishes.push(Wish::Open(Page::Send)),
            "merge" => {
                self.open(&Page::Send);
                if let Leaf::Send(page) = self.center.leaf() {
                    page.merge();
                }
            }
            "save" => wishes.push(Wish::Save),
            "new update" => wishes.push(Wish::NewUpdate),
            "unsave" => {
                if let Some(wrote) = &self.sent.wrote {
                    wishes.push(Wish::Unmerge(wrote.name.clone()));
                }
            }
            "open" => wishes.push(Wish::Open(Page::Arrive)),
            "own" => wishes.push(Wish::Open(Page::Own)),
            "take" => wishes.push(Wish::Open(Page::Take(Vec::new()))),
            "texture" => wishes.push(Wish::Open(Page::Texture(None, None))),
            "model" => wishes.push(Wish::Open(Page::Model(None, None))),
            "import icon" => wishes.push(Wish::Open(Page::Icon(None, None))),
            "art looks" => wishes.push(Wish::Open(Page::Art(Sort::Look))),
            "art textures" => wishes.push(Wish::Open(Page::Art(Sort::Texture))),
            "art models" => wishes.push(Wish::Open(Page::Art(Sort::Model))),
            "art icons" => wishes.push(Wish::Open(Page::Art(Sort::Icon))),
            "review" => wishes.push(Wish::Open(Page::Review)),
            "answer" => wishes.push(Wish::Open(Page::Answer)),
            "new work" => wishes.push(Wish::Work(Which::New)),
            "shelf" => wishes.push(Wish::Open(Page::Shelf)),
            "away" => wishes.push(Wish::Away),
            "make" => {
                let kind = thing.as_ref().map(|t| t.kind);
                let kind = kind.or_else(|| self.world.annals.schema.classes());
                let what = Making { kind, like: None };
                wishes.push(Wish::Open(Page::Make(what)));
            }
            "find" => wishes.push(Wish::Find),
            "examples" => wishes.push(Wish::Pick(crate::center::examples())),
            "again" => self.center.ask_again(),
            "many" => wishes.push(Wish::Open(self.center.many(&self.now()))),
            "month" => wishes.push(Wish::Open(Page::Month)),
            "game" => wishes.push(Wish::Open(Page::Game(Rules::All))),
            "map" => {
                self.center.swap();
                self.hands.go(Part::Page);
            }
            "next" => wishes.push(Wish::Month(self.months.now + 1)),
            "last" => wishes.push(Wish::Month(self.months.now.saturating_sub(1))),
            "back" => wishes.push(Wish::Back),
            "ahead" => wishes.push(Wish::Ahead),
            "tab" => wishes.extend([Wish::Beside(Page::Month), Wish::Find]),
            "close" => {
                self.center.close_this();
                self.hands.go(Part::Page);
            }
            "next tab" => {
                self.center.tab(1);
                self.hands.go(Part::Page);
            }
            "play" => wishes.extend([
                Wish::Open(Page::Play),
                Wish::Play(Ask::Month { fetch: false }),
            ]),
            "player" => wishes.push(Wish::Open(Page::Play)),
            "stop" => wishes.push(Wish::Play(Ask::Stop)),
            "wrong" => wishes.push(Wish::Open(Page::Wrong)),
            "talk" => {
                let item = thing.as_ref().map(|t| t.item);
                wishes.extend(item.map(|i| Wish::Open(Page::Talk(i))));
            }
            "roll" => {
                let item = thing.as_ref().map(|t| t.item);
                wishes.extend(item.map(|i| Wish::Open(Page::Roll(i))));
            }
            "see" => verb = Some(Verb::See),
            "along" => verb = Some(Verb::Along),
            "uses" => verb = Some(Verb::Uses),
            "recipes" => verb = Some(Verb::Recipes),
            "new recipe" => {
                let classes = self.world.annals.schema.classes();
                let with = thing.as_ref().filter(|t| Some(t.kind) == classes);
                let of = Recipe::New(with.map(|t| t.item));
                wishes.push(Wish::Open(Page::Recipe(of)));
            }
            "icon" => wishes.push(Wish::Pictures(ICON.to_owned())),
            "edit look" => {
                wishes.extend(
                    self.thing()
                        .map(|of| Wish::Open(Page::Look(Looked::Of(of)))),
                );
            }
            "model for" => {
                let what = self.thing().map(model::For::Thing);
                wishes.extend(what.map(|w| Wish::Open(Page::Model(None, Some(w)))));
            }
            "borrow" => wishes.extend(self.thing().map(|of| Wish::Open(Page::Borrow(of)))),
            look if look.starts_with("look ") => {
                wishes.push(Wish::Pictures(look["look ".len()..].to_owned()));
            }
            "leads" => {
                let now = self.now();
                let to = thing
                    .as_deref()
                    .and_then(|t| Whereabouts::of_thing(&now, t));
                if let Some(to) = to {
                    to.go(&now);
                }
                wishes.append(&mut now.wishes.into_inner());
            }
            "show" => verb = Some(Verb::Show),
            "put" => verb = Some(Verb::Put),
            "another" => verb = Some(Verb::Another),
            "put back" => verb = Some(Verb::PutBack),
            "take out" => verb = Some(Verb::TakeOut),
            "bring" => verb = Some(Verb::Bring),
            "light" => {
                let dark = ctx.global_style().visuals.dark_mode;
                ctx.set_theme(if dark {
                    egui::Theme::Light
                } else {
                    egui::Theme::Dark
                });
            }
            "field" => {
                let pick = thing.as_ref().map(|t| Form::fields(&self.now(), t));
                wishes.extend(pick.map(Wish::Pick));
            }
            "to thing" => self.turn_to("thing", Part::Thing),
            "to where" => self.turn_to("where", Part::Where),
            "where" | "thing" => self.panes.open(&name, !self.panes.is_open(&name)),
            other => {
                let after = |what: &str| other.strip_prefix(what)?.parse::<usize>().ok();
                wishes.extend(after("go ").map(Wish::Month));
                let work = after("work ").and_then(|i| self.others.get(i));
                wishes.extend(work.map(|p| Wish::Work(Which::This(p.name.clone()))));
            }
        }
        if let (Some(v), Some(t)) = (verb, thing) {
            let now = self.now();
            let list = self.center.list().filter(|_| many > 1);
            let all = match list.map(Listing::chosen) {
                Some(all) if all.contains(&t.item) => all,
                _ => vec![t.item],
            };
            v.does(&now, &all);
            wishes.append(&mut now.wishes.into_inner());
        }
        frame.waker.wake();
        wishes
    }

    /// Gives the keys to the pane called `name`, or back to the page when it has them.
    fn turn_to(&mut self, name: &str, part: Part) {
        if self.hands.at() == part {
            self.hands.go(Part::Page);
        } else {
            self.panes.open(name, true);
            self.hands.go(part);
        }
    }

    /// Keeps where the person is.
    pub(crate) fn leave(&mut self, ctx: &egui::Context) {
        let left = self.left(ctx);
        if let Some(folder) = &self.folder {
            self.keeper.write(folder, left);
        }
    }

    /// The same, once they have been there for a while.
    fn stay(&mut self, ctx: &egui::Context) {
        let here = (self.months.now, self.center.things(), self.center.pages());
        if self.folder.is_some() && self.keeper.is_due(ctx, here) {
            let left = self.left(ctx);
            if let Some(folder) = &self.folder {
                self.keeper.write_beside(folder, left);
            }
        }
    }

    /// Where the person is.
    fn left(&self, ctx: &egui::Context) -> Left {
        let (pages, tab) = self.center.pages();
        let view = self.picture.view();
        let works = self.away.works(self.months.now);
        let works = works.unwrap_or(self.months.now);
        // Nobody chose the month that is shown in place of one that isn't here.
        let month = (self.awaits.clone()).unwrap_or_else(|| {
            let layers = &self.world.annals.layers;
            layers[works].id.clone()
        });
        Left {
            piece: self.piece.clone(),
            month,
            things: (self.center.things().into_iter())
                .map(|t| t.map_or_else(String::new, |t| view.item_name(t).to_owned()))
                .collect(),
            tabs: (pages.into_iter().zip(self.center.stands()))
                .map(|(p, stand)| Tab::of(p, stand, &self.picture))
                .collect(),
            tab,
            stood: self.sight.borrow().last,
            panes: self.panes.clone(),
            dark: Some(ctx.global_style().visuals.dark_mode),
            taste: self.taste.clone(),
            along: (self.outing.as_ref()).map_or_else(Choice::default, |o| o.choice.kept()),
        }
    }
}

/// An order nothing is said of but by what it does.
fn quiet(order: Order) -> Wish {
    Wish::Order {
        order: Box::new(order),
        loud: false,
    }
}

/// Says `words` on a line that ends in [`DISMISS`], without those there is no room for.
fn cut_short(ui: &mut Ui, look: &Look, words: &str) -> egui::Response {
    let words = egui::RichText::new(words)
        .font(theme::text())
        .color(look.text);
    let wide = (ui.available_width() - DISMISS).max(0.0);
    let label = egui::Label::new(words).truncate();
    let cut = |ui: &mut Ui| {
        ui.set_max_width(wide);
        ui.add(label)
    };
    ui.scope(cut).inner
}
