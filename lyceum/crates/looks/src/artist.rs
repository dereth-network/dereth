//! A thread that draws what a window shows of a look, so that the window never waits for a picture.
//!
//! It draws one body that is looked at ([`Artist::look_at`]), of which only the newest that was
//! asked for is drawn, and small pictures to choose from ([`Artist::pictures`]) while there is
//! nothing to do for that. It wakes the window with each. With nothing asked of it, it draws
//! nothing; and nothing is opened before the first is asked.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use dereth_animation::MotionCommand;
use dereth_dat::RetailDatStore;

use crate::dress::Body;
use crate::motions::{Ask, Choices, Stands};
use hand::Hand;

#[cfg(any(feature = "vulkan", feature = "wgpu", feature = "d3d12"))]
#[path = "hand.rs"]
mod hand;

/// How often in a row something is tried before it is left.
const TRIES: u32 = 3;

/// How far a body is turned, in degrees, to be seen from its front and a little aside. Every small
/// picture is.
pub const FRONT: f32 = 200.0;

/// The pitch it is seen with, in degrees: from a little above. And the steepest it can be seen with,
/// from above or below.
pub const ABOVE: f32 = -24.0;
pub const STEEP: f32 = 89.0;

/// How far a body turns, in degrees, for each point the pointer is drawn.
const TURN: f32 = 0.8;

/// The heading and the pitch of a body that was seen with these, once the pointer was drawn `across`
/// and `down`: what is near goes where the pointer does.
#[must_use]
pub fn drag((heading, pitch): (f32, f32), [across, down]: [f32; 2]) -> (f32, f32) {
    (
        (heading - across * TURN).rem_euclid(360.0),
        (pitch - down * TURN).clamp(-STEEP, STEEP),
    )
}

/// The color of a picture where nothing is, `[r, g, b]`: a gray that dark armor stands out from.
pub const GROUND: [u8; 3] = [62, 67, 75];

/// Files to draw from, by the number the window has them by.
pub type Files = (u32, Arc<RetailDatStore>);

/// A body as someone looks at it.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub body: Body,
    /// How far it is turned, in degrees; the pitch it is seen with, from above when that is less than
    /// nothing; and how many times nearer it is than all of it is framed.
    pub heading: f32,
    pub pitch: f32,
    pub nearer: f32,
    /// How wide and high the picture is, in pixels.
    pub size: [u32; 2],
    /// The time of day where it stands, in seconds: it moves as long as this goes on.
    pub clock: f64,
    /// What was last asked of it, by the number of the asking: each is done once.
    pub ask: (u64, Ask),
}

/// A picture's pixels, red first.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Picture").field(&self.size).finish()
    }
}

/// What came of a view.
#[derive(Clone, Debug)]
pub struct Seen {
    /// The files it was drawn from.
    pub files: u32,
    pub view: View,
    /// Nothing when the files have no such model.
    pub picture: Option<Picture>,
    /// How the body stands, and what it can do from there; nothing for one that doesn't move.
    pub stands: Option<Stands>,
    pub stances: Arc<Vec<MotionCommand>>,
    pub choices: Arc<Choices>,
    /// It had no way to what was last asked of it.
    pub refused: bool,
}

/// A small picture to be drawn.
#[derive(Clone)]
pub struct Small {
    /// What tells it from others.
    pub key: u64,
    /// Its side, in pixels.
    pub side: u32,
    /// What it is of, which is asked beside the window; nothing for a look that has no model.
    pub of: Arc<dyn Fn() -> Option<Body> + Send + Sync>,
    /// The files it is drawn from, when they are others than it is asked for with.
    pub files: Option<Files>,
}

impl std::fmt::Debug for Small {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Small")
            .field("key", &self.key)
            .field("side", &self.side)
            .finish_non_exhaustive()
    }
}

/// A small picture that was drawn, by the key it was asked for with; nothing when the files have no
/// such model.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub files: u32,
    pub key: u64,
    pub picture: Option<Picture>,
}

#[derive(Default)]
struct Desk {
    files: Option<Files>,
    view: Option<View>,
    small: VecDeque<Small>,
    works: bool,
    /// The small picture that is being drawn.
    on: Option<u64>,
    ends: bool,
    seen: Option<Seen>,
    drawn: Vec<Drawn>,
    problem: Option<String>,
}

type Shared = Arc<(Mutex<Desk>, Condvar)>;

fn hold(shared: &Shared) -> MutexGuard<'_, Desk> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What wakes the window.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The thread, and what it is asked for.
pub struct Artist {
    shared: Shared,
    thread: Option<JoinHandle<()>>,
    wake: Wake,
    /// The view that was last asked for, with the files it is of.
    asked: Option<(u32, View)>,
    /// The body that was last looked at, which the problem there is is about.
    tried: Option<(u32, Body)>,
}

impl std::fmt::Debug for Artist {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Artist")
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}

impl Artist {
    /// One that calls `wake` whenever something is drawn.
    #[must_use]
    pub fn new(wake: Wake) -> Self {
        Self {
            shared: Shared::default(),
            thread: None,
            wake,
            asked: None,
            tried: None,
        }
    }

    /// Looks at `view` of `files` from here on, or at nothing. Whether that is something else than
    /// what was asked for last.
    pub fn look_at(&mut self, files: &Files, view: Option<View>) -> bool {
        let asked = view.map(|v| (files.0, v));
        if self.asked == asked {
            return false;
        }
        self.asked.clone_from(&asked);
        let mut desk = hold(&self.shared);
        if let Some((_, view)) = &asked {
            if !self.tried(files, &view.body) {
                self.tried = Some((files.0, view.body.clone()));
                if desk.problem.take().is_some() {
                    // That thread ended. Another body may be drawn all the same.
                    self.thread = None;
                }
            }
        }
        desk.view = asked.map(|a| a.1);
        desk.files = Some(files.clone());
        let any = desk.view.is_some();
        drop(desk);
        if any {
            self.begin();
        }
        true
    }

    /// Draws these small pictures of `files`, the first first. Those that were asked for before and
    /// aren't among them are left; one that is being drawn, or wasn't taken yet, isn't drawn again.
    pub fn pictures(&mut self, files: &Files, small: Vec<Small>) {
        let any = !small.is_empty();
        let mut desk = hold(&self.shared);
        let is = |s: &Small| {
            let of = s.files.as_ref().map_or(files.0, |f| f.0);
            let there = desk.drawn.iter().any(|d| (d.files, d.key) == (of, s.key));
            there || desk.on == Some(s.key)
        };
        desk.small = small.into_iter().filter(|s| !is(s)).collect();
        desk.files = Some(files.clone());
        drop(desk);
        if any {
            self.begin();
        }
    }

    /// What was drawn since this was asked last.
    pub fn take(&mut self) -> (Option<Seen>, Vec<Drawn>) {
        let mut desk = hold(&self.shared);
        (desk.seen.take(), std::mem::take(&mut desk.drawn))
    }

    /// Whether something that was asked for isn't drawn yet, or wasn't taken.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        let desk = hold(&self.shared);
        let asked = desk.view.is_some() || !desk.small.is_empty() || desk.works;
        desk.seen.is_some() || !desk.drawn.is_empty() || (asked && desk.problem.is_none())
    }

    /// Why `body` of `files` can't be drawn, which was looked at.
    #[must_use]
    pub fn problem(&self, files: &Files, body: &Body) -> Option<String> {
        let tried = self.tried(files, body);
        hold(&self.shared).problem.clone().filter(|_| tried)
    }

    fn tried(&self, files: &Files, body: &Body) -> bool {
        let tried = self.tried.as_ref();
        tried.is_some_and(|t| t.0 == files.0 && t.1 == *body)
    }

    fn begin(&mut self) {
        self.shared.1.notify_one();
        if self.thread.is_some() {
            return;
        }
        let (shared, wake) = (Arc::clone(&self.shared), Arc::clone(&self.wake));
        let thread = std::thread::Builder::new().name("lyceum looks".to_owned());
        let works = move || {
            let mut hand = Hand::default();
            works(&shared, &*wake, |files, job, again| {
                if again {
                    // Another device may do what a lost one can't.
                    hand = Hand::default();
                }
                hand.draws(files, job)
            });
        };
        match thread.spawn(works) {
            Ok(t) => self.thread = Some(t),
            Err(e) => hold(&self.shared).problem = Some(e.to_string()),
        }
    }
}

impl Drop for Artist {
    fn drop(&mut self) {
        // It ends after the picture it is on.
        hold(&self.shared).ends = true;
        self.shared.1.notify_one();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// One thing to draw.
#[cfg_attr(
    not(any(feature = "vulkan", feature = "wgpu", feature = "d3d12")),
    allow(dead_code) // a build that draws nothing has no use for them
)]
#[derive(Clone)]
enum Job {
    View(View),
    Small(Small),
}

/// Does what is asked for, one after the other, with `draws`: which is told whether it draws the same
/// `again` because it couldn't. What it still can't is left, and said if it was looked at; then
/// this ends.
fn works(
    shared: &Shared,
    wake: &(dyn Fn() + Send + Sync),
    mut draws: impl FnMut(&Files, Job, bool) -> Result<Done, String>,
) {
    let mut failed = 0;
    loop {
        let mut desk = hold(shared);
        (desk.works, desk.on) = (false, None);
        let (files, job) = loop {
            if desk.ends {
                return;
            }
            let job = match desk.view.take() {
                Some(v) => Some(Job::View(v)),
                None => desk.small.pop_front().map(Job::Small),
            };
            let own = match &job {
                Some(Job::Small(small)) => small.files.clone(),
                _ => None,
            };
            if let (Some(files), Some(job)) = (own.or_else(|| desk.files.clone()), job) {
                break (files, job);
            }
            desk = shared.1.wait(desk).unwrap_or_else(PoisonError::into_inner);
        };
        desk.works = true;
        if let Job::Small(small) = &job {
            desk.on = Some(small.key);
        }
        drop(desk);
        let done = draws(&files, job.clone(), failed > 0);
        let mut desk = hold(shared);
        match done {
            Ok(done) => {
                failed = 0;
                match done {
                    Done::Seen(seen) => desk.seen = Some(*seen),
                    Done::Drawn(drawn) => desk.drawn.push(drawn),
                }
            }
            Err(why) => {
                tracing::warn!("a look isn't drawn: {why}");
                failed += 1;
                match job {
                    // Unless there is a newer one.
                    Job::View(v) if failed < TRIES => desk.view = desk.view.take().or(Some(v)),
                    Job::View(_) => {
                        (desk.problem, desk.works) = (Some(why), false);
                        drop(desk);
                        wake();
                        return;
                    }
                    Job::Small(s) if failed < TRIES => desk.small.push_front(s),
                    Job::Small(s) => {
                        failed = 0;
                        desk.drawn.push(Drawn {
                            files: files.0,
                            key: s.key,
                            picture: None,
                        });
                    }
                }
            }
        }
        drop(desk);
        wake();
    }
}

#[cfg_attr(
    not(any(feature = "vulkan", feature = "wgpu", feature = "d3d12")),
    allow(dead_code) // a build that draws nothing has no use for them
)]
enum Done {
    Seen(Box<Seen>),
    Drawn(Drawn),
}

/// A build that draws nothing says so.
#[cfg(not(any(feature = "vulkan", feature = "wgpu", feature = "d3d12")))]
mod hand {
    use super::{Done, Files, Job};

    #[derive(Default)]
    pub(super) struct Hand;

    impl Hand {
        #[allow(clippy::unused_self, clippy::needless_pass_by_value)] // as the one that draws
        pub fn draws(&mut self, _: &Files, _: Job) -> Result<Done, String> {
            Err("this build has nothing to draw with".to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (what is done when a picture can't be drawn).

    use dereth_animation::parts::ObjDesc;
    use dereth_dat::{DatFile, DatWriter, MemoryFile};
    use dereth_primitives::DataId;

    use super::*;

    fn files() -> Files {
        let (path, kept) = (std::path::PathBuf::from("empty"), MemoryFile::default());
        let storage = Box::new(kept.clone());
        DatWriter::create_in(path.clone(), storage, 0x400, 1, 0, 0x4000).expect("made");
        let file = DatFile::from_storage(path, Box::new(kept)).expect("read");
        let store = RetailDatStore::open_with(file.base(), file.base(), file, None);
        (1, Arc::new(store))
    }

    fn view(setup: u32) -> View {
        let body = Body {
            setup: DataId(setup),
            objdesc: ObjDesc::default(),
            scale: 1.0,
            motions: None,
        };
        View {
            body,
            heading: 0.0,
            pitch: ABOVE,
            nearer: 1.0,
            size: [8, 8],
            clock: 0.0,
            ask: (0, Ask::Rest),
        }
    }

    fn seen(files: &Files, view: View) -> Done {
        Done::Seen(Box::new(Seen {
            files: files.0,
            view,
            picture: None,
            stands: None,
            stances: Arc::default(),
            choices: Arc::default(),
            refused: false,
        }))
    }

    fn small(key: u64) -> Small {
        let of = Arc::new(|| None);
        Small {
            key,
            side: 8,
            of,
            files: None,
        }
    }

    fn asked(view: Option<View>, small: Vec<Small>) -> Shared {
        let shared = Shared::default();
        let mut desk = hold(&shared);
        (desk.files, desk.view, desk.small) = (Some(files()), view, small.into());
        drop(desk);
        shared
    }

    #[test]
    fn a_view_that_failed_is_drawn_again_with_another_device() {
        let shared = asked(Some(view(1)), Vec::new());
        let mut tries = Vec::new();
        works(&shared, &|| {}, |files, job, again| {
            tries.push(again);
            if !again {
                return Err("the device is lost".to_owned());
            }
            hold(&shared).ends = true;
            let Job::View(view) = job else {
                panic!("no view");
            };
            Ok(seen(files, view))
        });
        assert_eq!(tries, [false, true]);
        let desk = hold(&shared);
        let body = desk.seen.as_ref().map(|s| s.view.body.setup);
        assert_eq!((body, &desk.problem), (Some(DataId(1)), &None));
    }

    #[test]
    fn a_view_that_never_works_is_said_of_its_body_and_of_no_other() {
        let mut artist = Artist::new(Arc::new(|| {}));
        let (files, one) = (files(), view(1));
        artist.tried = Some((files.0, one.body.clone()));
        let mut tries = 0;
        hold(&artist.shared).view = Some(one.clone());
        hold(&artist.shared).files = Some(files.clone());
        works(&artist.shared, &|| {}, |_, _, _| {
            tries += 1;
            Err("no".to_owned())
        });
        assert_eq!(tries, TRIES);
        let other = view(2);
        assert_eq!(artist.problem(&files, &one.body).as_deref(), Some("no"));
        assert_eq!(artist.problem(&files, &other.body), None);
        // Nobody looks at it while that is said, which stays so.
        artist.look_at(&files, None);
        assert!(artist.problem(&files, &one.body).is_some() && !artist.is_busy());
    }

    #[test]
    fn a_small_picture_that_never_works_is_left_and_the_next_is_drawn() {
        let shared = asked(None, vec![small(1), small(2)]);
        works(&shared, &|| {}, |files, job, _| {
            let Job::Small(small) = job else {
                panic!("no small picture");
            };
            if small.key == 1 {
                return Err("no".to_owned());
            }
            hold(&shared).ends = true;
            let picture = Some(Picture {
                size: [1, 1],
                rgba: vec![0; 4],
            });
            Ok(Done::Drawn(Drawn {
                files: files.0,
                key: small.key,
                picture,
            }))
        });
        let desk = hold(&shared);
        let drawn = desk.drawn.iter().map(|d| (d.key, d.picture.is_some()));
        assert_eq!(drawn.collect::<Vec<_>>(), [(1, false), (2, true)]);
        assert!(desk.problem.is_none());
    }
}
