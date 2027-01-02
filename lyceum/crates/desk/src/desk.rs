//! The program in the window: a world being opened, and then the room to work in it.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use egui::{vec2, Context, CornerRadius, Label, Rect, RichText, Ui, ViewportCommand};
use lyceum_annals::repository::Whose;
use lyceum_annals::tell::{count, number};
use lyceum_annals::{taken, Annals, Answer, Far, Own, View, Words};
use lyceum_dats::Places;
use lyceum_foundry::dresser::Dresser;
use lyceum_foundry::months::{Getting, Step};
use lyceum_foundry::update;
use lyceum_widgets::theme::{self, Look};
use lyceum_window::{App, Frame, Gpu, Painter, Setup, Waker};

use crate::doer::{Kept, Picture, Wrote};
use crate::draw;
use crate::hangs::Stood;
use crate::job::spare_the_window;
use crate::page::Page;
use crate::playing::{Player, Playing};
use crate::room::{Room, Turn};
use crate::shelf::{arrive, brought, settle, unmerge, Arrived, Which};
use crate::world::World;

/// Reads a world, and tells how far it is meanwhile.
pub type Reads = Arc<dyn Fn(&Far) -> Result<Annals, String> + Send + Sync>;

/// Reads the months of the world whose file this is.
pub type Others = Arc<dyn Fn(&Path, &Far) -> Result<Annals, String> + Send + Sync>;

/// Gets what the later months of the world whose file this is need and this computer hasn't.
pub type Gets = Arc<dyn Fn(&Path, &Getting) -> Result<(), String> + Send + Sync>;

/// Shows a file in its folder, in the system's own program for folders.
pub type Reveals = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// How many seconds a world is being opened before it is told how far it is: most are there
/// sooner.
const SOON: f64 = 0.5;

/// How a world is opened. It takes a moment, and is done where the window doesn't wait for it.
pub struct Opening {
    /// What it is called while it is opened.
    pub name: String,
    /// Reads it: at the start, and again when something was written into its files.
    pub open: Reads,
    /// Reads another world, by its file: a person's own copy of an older release, and that release.
    pub others: Others,
    /// Gets what it lacks when its months stop ([`Annals::stopped`]); without, only that they do is
    /// said.
    pub gets: Option<Gets>,
    /// The world's folder.
    pub root: PathBuf,
    /// Where the person's changes, and where they left off, are kept between starts.
    pub folder: Option<PathBuf>,
    /// Where the data files of its months are had from, for the land the map shows and for what
    /// each month changed in them. Without, the map shows what stands over nothing.
    pub files: Option<Places>,
    /// How long after the changes couldn't be kept that is tried again ([`TRIES`](crate::TRIES)).
    pub tries: Duration,
    /// How a file is shown in its folder; without, only its name is.
    pub reveal: Option<Reveals>,
    /// A file someone sent, to be opened with the world: a change, or the answer to one.
    pub file: Option<PathBuf>,
    /// The folders where files that someone sent mostly are.
    pub looks: Vec<PathBuf>,
    /// Who is asked what a creature wears.
    pub dresser: Arc<Dresser>,
    /// How files are read that people share what they made in; without, none can be taken in.
    pub shared: Option<Shared>,
    /// What its months are played with; without, nothing is said of playing them.
    pub play: Option<Playing>,
    /// What other programs ask to be shown, from the start on; whoever asks wakes the window.
    pub asked: Option<Receiver<At>>,
    /// What edits the land and the dungeons of a world that begins at a month of another.
    pub lands: Option<Lands>,
    /// How often it is looked at whether that program saved ([`WATCHES`](crate::WATCHES)).
    pub watches: Duration,
}

/// A place of the land that another program is to show: a landblock, and where in it, in its own
/// meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Land {
    pub block: u16,
    pub at: Option<[f64; 2]>,
}

/// Has the program that edits land show a place of it; whether its window was open already.
pub type Lands = Arc<dyn Fn(&Land) -> Result<bool, String> + Send + Sync>;

/// A thing another program asks to be shown, and the month it is seen in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct At {
    /// The thing, as the world's rows name it: `weenie 12`. Without, only the window comes forward.
    pub item: Option<String>,
    /// The month's layer, by its id.
    pub month: Option<String>,
}

impl std::fmt::Debug for Opening {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opening")
            .field("name", &self.name)
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// What the files at some paths, and in the folders among them, say in the month at a place.
pub type Takes =
    Arc<dyn Fn(&View<'_>, &Words, usize, &[PathBuf]) -> Result<Vec<Given>, String> + Send + Sync>;

/// A file that was given, and what it says or why it can't be read.
pub type Given = (PathBuf, Result<taken::File, String>);

/// The files people share what they made in, for a game that has some.
#[derive(Clone)]
pub struct Shared {
    /// What such files are, in a few words: `spreadsheets`.
    pub sorts: String,
    /// What goes in the place of what a thing has, or after it, when a file says only a part of
    /// the thing: `Its notes go`.
    pub goes: String,
    /// The ends of their names.
    pub ends: Vec<String>,
    pub read: Takes,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("ends", &self.ends)
            .finish_non_exhaustive()
    }
}

impl Shared {
    /// Whether `path` is such a file by its name, or a folder, which may have some in it.
    #[must_use]
    pub fn is_one(&self, path: &Path) -> bool {
        let end = path.extension().map(|e| e.to_string_lossy());
        let named = |e: &str| self.ends.iter().any(|x| x.eq_ignore_ascii_case(e));
        path.is_dir() || end.is_some_and(|e| named(&e))
    }
}

/// What a thread of its own has made ready for the window.
enum Came {
    /// A world, with a piece of work open on it.
    Work(Arc<World>, Box<Kept>),
    /// The world that is open, read again. The piece of work that is open is still to be put over
    /// it, for more may have been done to it since. With it the id of the update that was just added
    /// to the world, if one was.
    Again(Arc<World>, Option<String>),
    /// An update was added to the world, which couldn't be read again, and why.
    Unread(String),
    /// What the later months of the world that is open need isn't got: the person stopped it.
    Stopped,
    /// A file someone sent, which is about the piece of work that is open; or it is the answer to
    /// one that isn't here any more.
    Here(Option<Box<Answer>>),
}

/// What is on its way.
struct Coming {
    place: Arc<Mutex<Option<Result<Came, String>>>>,
    far: Arc<Far>,
    /// When it was begun, in the window's time.
    since: f64,
}

enum State {
    /// What is said until there is a world.
    Opening(String),
    Failed(String),
    Open(Box<Room>),
}

/// The world editor's workspace, as a program in a window.
pub struct Desk {
    state: State,
    /// What is on its way; the room that is open stays until it is there.
    coming: Option<Coming>,
    opening: Opening,
    /// What plays months, whichever room is open. What is played ends after the window is gone.
    player: Option<Rc<Player>>,
    /// What was written into the world's files, until it is read again.
    wrote: Option<Wrote>,
    /// The world is read again because it is another by now than when it was opened.
    moved: bool,
    /// What to say once the next piece of work is open.
    says: Option<String>,
    /// The piece of work whose merge is being undone.
    unmerges: Option<String>,
    /// What was asked to be shown, until it is.
    shows: Option<At>,
    /// What stands on the ground, as far as it was seen.
    stood: Stood,
    waker: Waker,
    ctx: Context,
}

impl std::fmt::Debug for Desk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Desk")
            .field("opening", &self.opening)
            .finish_non_exhaustive()
    }
}

impl Desk {
    /// Begins to open a world; the window shows that it does until it is there.
    ///
    /// # Errors
    /// No thread to be had.
    pub fn new(setup: &mut Setup<'_>, mut opening: Opening) -> Result<Self, String> {
        theme::put_on(setup.ctx);
        spare_the_window();
        let player = opening.play.take();
        let player = player.map(|p| Rc::new(Player::new(p, setup.waker)));
        let mut desk = Self {
            player,
            state: State::Opening(format!("Opening {}…", opening.name)),
            coming: None,
            opening,
            wrote: None,
            moved: false,
            stood: Stood::default(),
            says: None,
            unmerges: None,
            shows: None,
            waker: setup.waker.clone(),
            ctx: setup.ctx.clone(),
        };
        desk.read(None)?;
        Ok(desk)
    }

    /// The open world, once it is there.
    #[must_use]
    pub fn room(&self) -> Option<&Room> {
        match &self.state {
            State::Open(room) => Some(room),
            _ => None,
        }
    }

    /// The open world, to be shown otherwise.
    pub fn room_mut(&mut self) -> Option<&mut Room> {
        match &mut self.state {
            State::Open(room) => Some(room),
            _ => None,
        }
    }

    /// Why the world couldn't be opened, when it couldn't.
    #[must_use]
    pub fn failed(&self) -> Option<&str> {
        match &self.state {
            State::Failed(why) => Some(why),
            _ => None,
        }
    }

    /// Whether something is on its way that the window will show when it is there.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        self.coming.is_some()
    }

    // ---- what is done on a thread of its own -------------------------------------------------------

    /// Has `make` make something ready.
    fn begin(
        &mut self,
        make: impl FnOnce(&Far) -> Result<Came, String> + Send + 'static,
    ) -> Result<(), String> {
        let (place, far) = (Arc::new(Mutex::new(None)), Arc::new(Far::default()));
        let (there, told) = (Arc::clone(&place), Arc::clone(&far));
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("lyceum opening".to_owned())
            .spawn(move || {
                let made = std::panic::AssertUnwindSafe(|| make(&told));
                let made = std::panic::catch_unwind(made).unwrap_or_else(|_| {
                    Err("Something went wrong while loading the world. \
                                             Restart Lyceum to try again."
                        .to_owned())
                });
                *there.lock().unwrap_or_else(PoisonError::into_inner) = Some(made);
                waker.wake();
            })
            .map_err(|e| format!("Couldn't start loading the world: {e}"))?;
        self.coming = Some(Coming {
            place,
            far,
            since: self.ctx.input(|i| i.time),
        });
        Ok(())
    }

    /// Reads the world, and the piece of work the person had open last; or the one named `undo`,
    /// once its merge into the world is taken back.
    fn read(&mut self, undo: Option<String>) -> Result<(), String> {
        let (open, folder) = (Arc::clone(&self.opening.open), self.opening.folder.clone());
        let root = self.opening.root.clone();
        let file = self.opening.file.take();
        self.begin(move |far| {
            let folder = folder.as_deref();
            let mut said = Vec::new();
            let mut undone = None;
            if let (Some(folder), Some(name)) = (folder, undo) {
                match unmerge(folder, &root, &name) {
                    Ok(()) => undone = Some(name),
                    Err(why) => said.push(format!("Couldn't undo the merge: {why}")),
                }
            }
            // What was being written when the program was stopped is a part of the world.
            said.extend(folder.map(|f| settle(f, &root)).unwrap_or_default());
            let world = Arc::new(World::new(open(far)?));
            let mut kept = file.and_then(|file| {
                let kept = with(folder, &file, &world);
                kept.map_err(|why| said.push(draw::capital(&why))).ok()
            });
            if let Some(name) = undone {
                let open = Kept::read(folder, &Which::This(name), &world);
                kept = open
                    .map_err(|why| said.push(draw::capital(&why)))
                    .ok()
                    .or(kept);
            }
            if kept.is_none() {
                kept = Some(Kept::read(folder, &Which::Last, &world)?);
            }
            let mut kept = kept.unwrap_or_default();
            said.append(&mut kept.said);
            kept.said = said;
            Ok(Came::Work(world, Box::new(kept)))
        })
    }

    /// Opens another piece of work on `world`, once the one that is open is `kept`.
    fn take(
        &mut self,
        world: Arc<World>,
        which: Which,
        kept: Option<Receiver<Result<(), String>>>,
    ) -> Result<(), String> {
        let folder = self.opening.folder.clone();
        self.begin(move |_| {
            if let Some(kept) = kept {
                let gone = || "your changes couldn't be saved".to_owned();
                kept.recv().map_err(|_| gone())??;
            }
            let kept = Kept::read(folder.as_deref(), &which, &world)?;
            Ok(Came::Work(world, Box::new(kept)))
        })
    }

    /// Goes on over `world`, the same that was read anew, with the piece of work `which` that `was`
    /// open: also with what of it can be undone.
    fn take_anew(
        &mut self,
        world: Arc<World>,
        which: Which,
        was: Option<Arc<Picture>>,
    ) -> Result<(), String> {
        let folder = self.opening.folder.clone();
        self.begin(move |_| {
            let mut kept = Kept::read(folder.as_deref(), &which, &world)?;
            if let Some(was) = was {
                let before = (&was.world.annals, &was.work);
                kept.work.go_on(&world.annals, before);
            }
            Ok(Came::Work(world, Box::new(kept)))
        })
    }

    /// Opens the file at `path`, which someone sent, over the world of the room that is open.
    fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let folder = self.opening.folder.clone();
        let root = self.opening.root.clone();
        self.arrives(move |_| Ok((came(folder.as_deref(), &root, &path)?, Vec::new())))
    }

    /// Does again over the world of the room that is open what the person wrote into their own
    /// `copy` of one, which was made from `release`.
    fn bring(&mut self, copy: PathBuf, release: PathBuf) -> Result<(), String> {
        let others = Arc::clone(&self.opening.others);
        let (folder, root) = (self.opening.folder.clone(), self.opening.root.clone());
        self.arrives(move |far| {
            let folder = folder.ok_or("there's no folder to save them in")?;
            let (was, now) = (others(&release, far)?, others(&copy, far)?);
            let own = Own::of(&was, &now)?;
            let left = own.told(&was, &now)?;
            let change = own.change(&was, "My changes");
            if change.came.is_empty() {
                let mut why = vec!["your copy has no changes that can be imported".to_owned()];
                why.extend(left);
                return Err(why.join(". "));
            }
            Ok((brought(&folder, &root, &change)?, left))
        })
    }

    /// Opens over the world of the room that is open what `take` puts on the shelf, and says what
    /// there is to say of it.
    fn arrives(
        &mut self,
        take: impl FnOnce(&Far) -> Result<(Arrived, Vec<String>), String> + Send + 'static,
    ) -> Result<(), String> {
        let State::Open(room) = &mut self.state else {
            return Ok(());
        };
        let here = room.piece().to_owned();
        let (world, kept) = (Arc::clone(room.world()), room.keep());
        let folder = self.opening.folder.clone();
        self.begin(move |far| {
            let (came, mut said) = take(far)?;
            let Some(name) = came.piece.filter(|name| *name != here) else {
                return Ok(Came::Here(came.answer.map(Box::new)));
            };
            let gone = || "your changes couldn't be saved".to_owned();
            kept.recv().map_err(|_| gone())??;
            let mut kept = Kept::read(folder.as_deref(), &Which::This(name), &world)?;
            if let Some(answer) = came.answer {
                kept.answered(answer);
            }
            kept.said.append(&mut said);
            Ok(Came::Work(world, Box::new(kept)))
        })
    }

    /// Reads the world again, once what its later months need is there (`gets`), which is stopped by
    /// what it is given.
    fn read_again(&mut self, gets: Option<(Gets, PathBuf, Arc<Getting>)>) -> Result<(), String> {
        let open = Arc::clone(&self.opening.open);
        self.begin(move |far| {
            if let Some((gets, world, getting)) = gets {
                match gets(&world, &getting) {
                    Err(_) if getting.is_stopped() => return Ok(Came::Stopped),
                    got => got?,
                }
                getting.tell(Step::Here);
            }
            Ok(Came::Again(Arc::new(World::new(open(far)?)), None))
        })
    }

    /// Adds the update `title` of `month` to the world whose file is `world`, which is the one that is
    /// open, and reads it again.
    fn add_update(&mut self, world: PathBuf, title: String, month: String) -> Result<(), String> {
        let open = Arc::clone(&self.opening.open);
        self.begin(move |far| {
            let id = update::add(&world, &title, &month)?;
            Ok(match open(far) {
                Ok(annals) => Came::Again(Arc::new(World::new(annals)), Some(id)),
                Err(why) => Came::Unread(why),
            })
        })
    }

    /// Shows what another program asked for last, once the world is there. A thing the world lacks
    /// may have been written into it since: then it is read again first.
    fn show_asked(&mut self) {
        let asked = self.opening.asked.as_ref();
        if let Some(at) = asked.and_then(|asked| asked.try_iter().last()) {
            self.shows = Some(at);
            self.ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if self.coming.is_some() {
            return;
        }
        let State::Open(room) = &mut self.state else {
            return;
        };
        let Some(at) = self.shows.take() else {
            return;
        };
        let Some(lacks) = room.show(&at) else {
            return;
        };
        if room.world().annals.is_as_read() {
            room.say(format!(
                "The world has no {lacks} yet. Save it in Edit Land & Dungeons first."
            ));
        } else if self.read_again(None).is_ok() {
            self.shows = Some(at);
        }
    }

    /// Takes in what has been made ready.
    fn take_in(&mut self, frame: &mut Frame<'_>) {
        let there = |c: &Coming| {
            let mut place = c.place.lock().unwrap_or_else(PoisonError::into_inner);
            place.take()
        };
        let Some(made) = self.coming.as_ref().and_then(there) else {
            return;
        };
        self.coming = None;
        let next = made.and_then(|made| match made {
            Came::Work(world, kept) => {
                let player = self.player.as_ref();
                Room::new(
                    &world,
                    *kept,
                    (&self.opening, player, &self.stood),
                    &self.waker,
                    &self.ctx,
                )
                .map(Some)
            }
            Came::Stopped => {
                if let State::Open(room) = &mut self.state {
                    room.got_nothing();
                }
                Ok(None)
            }
            Came::Unread(why) => {
                if let State::Open(room) = &mut self.state {
                    room.added_unread(&why);
                }
                Ok(None)
            }
            Came::Here(answer) => {
                if let State::Open(room) = &mut self.state {
                    room.arrived(answer.map(|a| *a));
                }
                Ok(None)
            }
            Came::Again(world, added) => {
                let (mut which, mut was) = (Which::Last, None);
                if let State::Open(room) = &mut self.state {
                    room.leave(&self.ctx);
                    // The room has the piece of work until all that was done to it is kept: what
                    // can't be is nowhere but here.
                    let gone = || "your changes couldn't be saved".to_owned();
                    room.keep().recv().map_err(|_| gone())??;
                    room.put_away(frame);
                    which = match room.piece() {
                        "" => Which::Last,
                        name => Which::This(name.to_owned()),
                    };
                    was = Some(Arc::clone(room.picture()));
                }
                if let Some(id) = added {
                    let at = world.annals.layer(&id).map(|at| &world.months[at]);
                    self.says =
                        at.map(|m| format!("Added {}. You are now in {}.", m.title, m.name));
                    let month = Some(id);
                    self.shows = Some(At { item: None, month });
                }
                self.state = State::Opening(format!("Opening {}…", self.opening.name));
                self.take_anew(world, which, was).map(|()| None)
            }
        });
        match next {
            Ok(None) => {}
            Ok(Some(mut room)) => {
                if let Some(wrote) = self.wrote.take() {
                    room.show_written(wrote);
                }
                if self
                    .unmerges
                    .take()
                    .is_some_and(|name| room.piece() == name)
                {
                    room.open(&Page::Changes);
                    room.says("Merge undone. Your changes are back in the list.");
                }
                if std::mem::take(&mut self.moved) {
                    room.look_again();
                }
                if let Some(words) = self.says.take() {
                    room.says(&words);
                }
                let title = format!("{} – Lyceum", room.world().name);
                self.ctx.send_viewport_cmd(ViewportCommand::Title(title));
                // The piece of work that is open now is the last, whatever happens.
                room.leave(&self.ctx);
                if let State::Open(before) = &mut self.state {
                    before.put_away(frame);
                }
                self.state = State::Open(Box::new(room));
            }
            Err(why) => {
                self.moved = false;
                (self.says, self.unmerges) = (None, None);
                match &mut self.state {
                    State::Open(room) => room.stays(&why),
                    _ => self.state = State::Failed(why),
                }
            }
        }
    }

    /// Does what the room can't do by itself.
    fn turn(&mut self, turn: Turn, frame: &mut Frame<'_>) {
        let State::Open(room) = &mut self.state else {
            return;
        };
        let done = match turn {
            Turn::Work(which) => {
                // They find this one again as they leave it, and all of it on the shelf.
                room.leave(&self.ctx);
                let picture = room.picture();
                let had = which == Which::New && picture.work.acts().len() > 0;
                self.says = had.then(|| match picture.theirs {
                    Some(_) if !picture.is_own() => {
                        "New change set started. The changes you were reviewing are under Sent to \
                         you."
                            .to_owned()
                    }
                    _ => {
                        "New change set started. Your earlier changes are under Other change sets."
                            .to_owned()
                    }
                });
                let (world, kept) = (Arc::clone(room.world()), room.keep());
                self.take(world, which, Some(kept))
            }
            Turn::File(path) => {
                room.leave(&self.ctx);
                self.open(path)
            }
            Turn::Own(copy, release) => {
                room.leave(&self.ctx);
                self.bring(copy, release)
            }
            Turn::Get(getting) => match self.opening.gets.clone() {
                Some(gets) => {
                    let world = room.world().annals.world.clone();
                    self.read_again(Some((gets, world, getting)))
                }
                None => Ok(()),
            },
            Turn::Update(title, month) => {
                let world = room.world().annals.world.clone();
                self.add_update(world, title, month)
            }
            Turn::Read => self.read_again(None),
            Turn::Again => {
                self.moved = true;
                self.read_again(None)
            }
            Turn::Wrote(wrote) => {
                // The files say more than what was read of them.
                room.leave(&self.ctx);
                room.put_away(frame);
                self.wrote = Some(wrote);
                let words = match room.world().home.whose {
                    Whose::Own => "Saved. Reloading the world…",
                    _ => "Changes merged. Reloading the world…",
                };
                self.state = State::Opening(words.to_owned());
                self.read(None)
            }
            Turn::Halfway => {
                // What the files say now is seen when they are read, and the rest is written then.
                room.leave(&self.ctx);
                room.put_away(frame);
                self.state = State::Opening("Reloading the world…".to_owned());
                self.read(None)
            }
            Turn::Away => {
                self.says =
                    Some("Archived. You can restore it from the list of change sets.".to_owned());
                let world = Arc::clone(room.world());
                self.take(world, Which::Last, None)
            }
            Turn::Unmerge(name) => {
                room.leave(&self.ctx);
                let gone = || Err("your changes couldn't be saved".to_owned());
                match room.keep().recv().unwrap_or_else(|_| gone()) {
                    Ok(()) => {
                        room.put_away(frame);
                        let words = "Undoing the merge…";
                        self.state = State::Opening(words.to_owned());
                        self.unmerges = Some(name.clone());
                        self.read(Some(name))
                    }
                    Err(why) => Err(why),
                }
            }
        };
        if let Err(why) = done {
            match &mut self.state {
                State::Open(room) => room.stays(&why),
                _ => self.state = State::Failed(why),
            }
        }
        self.ctx.request_repaint();
    }

    // ---- what is seen until there is a world -------------------------------------------------------

    /// What is said while there is no world: that it is being opened and how far it is, or why it
    /// can't be.
    fn wait(&self, ui: &mut Ui) -> bool {
        let mut again = false;
        let look = Look::of(ui);
        let rect = ui.max_rect();
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.panel);
        let size = vec2(rect.width().min(620.0), 160.0);
        let mut ui = draw::area(ui, Rect::from_center_size(rect.center(), size));
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.vertical_centered(|ui| match &self.state {
            State::Opening(words) => {
                draw::say(ui, words, theme::title(), look.text);
                self.how_far(ui, look);
            }
            State::Failed(why) => {
                draw::say(ui, "Couldn't open the world", theme::title(), look.text);
                let why = RichText::new(draw::capital(why)).font(theme::text());
                ui.add(Label::new(why.color(look.ask.ink)).wrap());
                again = ui.button("Try Again").clicked();
            }
            State::Open(_) => {}
        });
        again
    }

    /// How far the world is that is being opened, when it takes longer than a moment.
    fn how_far(&self, ui: &mut Ui, look: &Look) {
        let Some(coming) = &self.coming else { return };
        let left = coming.since + SOON - ui.input(|i| i.time);
        if left > 0.0 {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        let (read, all) = coming.far.files();
        if all == 0 {
            return;
        }
        let (_, bar) = ui.allocate_space(vec2(360.0, 4.0));
        let round = CornerRadius::same(2);
        ui.painter().rect_filled(bar, round, look.edge);
        #[allow(clippy::cast_precision_loss)] // a bar has some hundred steps
        let part = read as f32 / all as f32;
        let done = Rect::from_min_size(bar.min, vec2(bar.width() * part, bar.height()));
        ui.painter().rect_filled(done, round, look.accent);
        let words = if read < all {
            let what = format!("Loaded {} of {}.", number(read), count(all, "file"));
            format!("{what} This is only slow the first time.")
        } else {
            "Almost done…".to_owned()
        };
        draw::weak(ui, words);
    }
}

/// The file at `path`, which someone sent, taken into the person's `folder`.
fn came(folder: Option<&Path>, root: &Path, path: &Path) -> Result<Arrived, String> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    let came = match folder {
        Some(folder) => arrive(folder, root, path),
        None => Err("there's no folder to save it in".to_owned()),
    };
    came.map_err(|why| format!("Couldn't open {name}: {why}"))
}

/// The piece of work that the file at `path` is, or is about; the last that was open for the answer
/// to one that isn't here any more.
fn with(folder: Option<&Path>, path: &Path, world: &Arc<World>) -> Result<Kept, String> {
    let came = came(folder, world.annals.root(), path)?;
    let which = came.piece.map_or(Which::Last, Which::This);
    let mut kept = Kept::read(folder, &which, world)?;
    if let Some(answer) = came.answer {
        kept.answered(answer);
    }
    Ok(kept)
}

/// What a person who closes the window is told when their changes aren't kept: the answer to
/// whether they are. No answer comes when what keeps them broke down.
fn unsaved(kept: Result<Result<(), String>, RecvError>) -> Option<String> {
    let gone = || Err("your changes couldn't be saved".to_owned());
    let why = kept.unwrap_or_else(|_| gone()).err()?;
    Some(format!(
        "{why}. Close again to discard your unsaved changes."
    ))
}

impl App for Desk {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        self.take_in(frame);
        self.show_asked();
        let State::Open(room) = &mut self.state else {
            if self.wait(ui) {
                self.state = State::Opening(format!("Opening {}…", self.opening.name));
                if let Err(why) = self.read(None) {
                    self.state = State::Failed(why);
                }
            }
            return;
        };
        room.ui(ui, frame);
        if let Some(turn) = room.turn() {
            self.turn(turn, frame);
        }
    }

    fn draw(&mut self, _: &Gpu, _: &mut wgpu::CommandEncoder) -> bool {
        // The map draws when the frame is laid out, by a hand of its own.
        self.room_mut().is_some_and(Room::drew)
    }

    fn device(&mut self, _: &Gpu, _: &mut Painter) {
        if let Some(room) = self.room_mut() {
            room.device();
        }
    }

    fn closing(&mut self) -> bool {
        let State::Open(room) = &mut self.state else {
            return true;
        };
        room.leave(&self.ctx);
        let Some(why) = unsaved(room.keep().recv()) else {
            return true;
        };
        if !room.closes {
            room.lost(&why);
            self.ctx.request_repaint();
        }
        std::mem::replace(&mut room.closes, true)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what a person who closes the window is told)
    use super::*;

    #[test]
    fn who_closes_the_window_is_told_when_nobody_can_say_that_the_changes_are_kept() {
        assert_eq!(unsaved(Ok(Ok(()))), None);
        let full = unsaved(Ok(Err("the disk is full".to_owned())));
        assert!(full.is_some_and(|w| w.starts_with("the disk is full. ")));
        assert!(unsaved(Err(RecvError)).is_some());
    }
}
