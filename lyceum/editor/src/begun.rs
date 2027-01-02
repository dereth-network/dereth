//! What a world that starts from a month of another stands on: that month's data files. They are
//! made from the last client's files and what was kept of the month's own, as Edit Content has them,
//! and laid as an overlay over the files they are made from, which is how the editor reads a land.
//!
//! Where they are made already the world opens on them at once. Else a small window says what is
//! missing or how far it is, and the editor is started again once they are there.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, PoisonError};

use dereth_desktop::Product as _;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use lyceum_annals::store::called;
use lyceum_dats::{Laid, Months, Places, State};
use lyceum_desk::{lack, lack_borrowed, Act};
use lyceum_foundry::own::Own;
use lyceum_foundry::repo::Repository;
use lyceum_window::{run, App, Frame, Options, Picture, Setup, Waker};

use crate::text::Table;
use crate::{world_home, Lyceum};

/// The data files of the month a world's newest update is played on.
#[derive(Clone)]
pub struct Files {
    months: Arc<Months>,
    /// Which of the world's months it is, and what a person calls it.
    at: usize,
    month: String,
}

impl std::fmt::Debug for Files {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Files")
            .field("at", &self.at)
            .field("month", &self.month)
            .finish_non_exhaustive()
    }
}

/// Whether the world whose file is `world` starts from a month of another.
#[must_use]
pub fn is_begun(world: &Path) -> bool {
    let text = std::fs::read_to_string(world).unwrap_or_default();
    dereth_pack::begun::from_of(&text).is_some()
}

impl Files {
    /// Those of the world whose file is `world`, made from what is in `folders` or beside one of
    /// them; `wake` is called whenever it is otherwise with them. `None` for a world that starts
    /// from no other, or has no update of its own yet.
    ///
    /// # Errors
    /// A world that doesn't read.
    pub fn of(
        world: &Path,
        folders: &[PathBuf],
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Option<Self>, String> {
        let world = std::path::absolute(world).unwrap_or_else(|_| world.to_owned());
        let lineage = Lineage::read_world_file::<Repository>(&DiskStore, &world)
            .map_err(|e| e.to_string())?;
        let home = world.parent().unwrap_or(Path::new("."));
        let own = lineage.layers.iter().rposition(|l| l.world == home);
        let Some(at) = own.filter(|_| lineage.begun.is_some()) else {
            return Ok(None);
        };
        let layers: Vec<PathBuf> = lineage.layers.iter().map(|l| l.files.clone()).collect();
        let (cache, kept) = (world_home::cache(), world_home::kept(&world));
        let places = Places::new(&world, folders, &cache, &kept);
        let months = Months::new(&layers, places, wake);
        // What it brings is made here, but for what it borrows: that is in other months' files. A
        // row that doesn't read is said when its pack is opened.
        let (own, _) = Own::of_world(&lineage, &world);
        if own.borrows(&lineage.layers[at].id).next().is_some() {
            months.bring(own);
        }
        Ok(Some(Self {
            months: Arc::new(months),
            at,
            month: called(&lineage.layers, false).swap_remove(at),
        }))
    }

    /// Where they are, when they are here or can be made from what is here without anybody waiting
    /// long; `None` when a person is to be told ([`Self::show`]). With `waits` they are made however
    /// long it takes.
    ///
    /// # Errors
    /// With `waits`, what they lack.
    pub fn laid(&self, waits: bool) -> Result<Option<Laid>, String> {
        if waits {
            self.months.want(&[self.at]);
            self.months.wait();
        } else if self.months.state(self.at) != State::Own || self.waits_for_borrowed() {
            return Ok(None);
        }
        match self.months.overlay(self.at) {
            Ok(laid) => Ok(Some(laid)),
            Err(_) if !waits => Ok(None),
            Err(state) => Err(self.said(&state)),
        }
    }

    /// Whether files that the world borrows from can be got, or are on their way. Those that can't
    /// be had keep nobody from the land.
    fn waits_for_borrowed(&self) -> bool {
        let state = self.months.borrowed(self.at);
        matches!(state, Some(State::Getting { .. }))
            || matches!(state, Some(State::Needs { .. })) && self.months.can_get()
    }

    /// Why they aren't to be had.
    fn said(&self, state: &State) -> String {
        let why = lack(&self.months, self.at, &self.month).map(|s| s.words);
        why.unwrap_or_else(|| match state {
            State::Failed(why) | State::Never(why) => why.clone(),
            other => format!("{}'s data files: {other:?}", self.month),
        })
    }
}

/// A window that says what the month's files lack, gets them when it is told to, and closes once
/// they are there. Whether they are.
///
/// # Errors
/// A world that doesn't read, or no window.
pub fn wait_for(world: &Path, folders: &[PathBuf], words: &Table) -> Result<bool, String> {
    let there = Arc::new(Mutex::new(false));
    let tell = Arc::clone(&there);
    let (world, folders) = (world.to_owned(), folders.to_vec());
    let options = Options {
        title: Lyceum::TITLE.to_owned(),
        icon: Picture::read(Lyceum::ICON_PNG).ok(),
        size: [560.0, 220.0],
        least: [420.0, 200.0],
        ..Options::default()
    };
    let title = words.get("begun.title").to_owned();
    let close = words.get("begun.close").to_owned();
    let ready = words.get("begun.ready").to_owned();
    run(options, move |setup: &mut Setup<'_>| {
        lyceum_widgets::theme::put_on(setup.ctx);
        let waker = setup.waker.clone();
        let wakes = waker.clone();
        let files = Files::of(&world, &folders, move || wakes.wake())?;
        let files = files.ok_or("this world starts from no month")?;
        Ok(Waiting {
            files,
            waker,
            laying: None,
            failed: None,
            there: tell,
            words: [title, close, ready],
        })
    })?;
    let there = *there.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(there)
}

/// The window's program.
struct Waiting {
    files: Files,
    waker: Waker,
    /// The overlay is being written.
    laying: Option<Receiver<Result<Laid, State>>>,
    /// Why it couldn't be.
    failed: Option<String>,
    there: Arc<Mutex<bool>>,
    /// Its heading, the button that closes it, and what is said while the overlay is written.
    words: [String; 3],
}

impl Waiting {
    /// Goes on with what needs nobody's word; whether everything is there.
    fn goes_on(&mut self) -> bool {
        let Files { months, at, .. } = &self.files;
        match months.state(*at) {
            State::Making { .. } if !months.is_wanted(*at) => months.want(&[*at]),
            State::Own if self.files.waits_for_borrowed() => {}
            State::Own if self.laying.is_none() && self.failed.is_none() => {
                let (tell, laying) = channel();
                let (months, at, waker) = (Arc::clone(months), *at, self.waker.clone());
                let lays = move || {
                    let _ = tell.send(months.overlay(at));
                    waker.wake();
                };
                match std::thread::Builder::new().spawn(lays) {
                    Ok(_) => self.laying = Some(laying),
                    Err(e) => self.failed = Some(e.to_string()),
                }
            }
            _ => {}
        }
        match self.laying.as_ref().and_then(|l| l.try_recv().ok()) {
            Some(Ok(_)) => return true,
            Some(Err(state)) => {
                self.laying = None;
                self.failed = Some(self.files.said(&state));
            }
            None => {}
        }
        false
    }

    /// What is said, how far it is where that is known, and what can be done about it.
    fn says(&self) -> (String, Option<f32>, Option<Act>) {
        let Files { months, at, month } = &self.files;
        if let Some(why) = &self.failed {
            return (why.clone(), None, Some(Act::Again));
        }
        // LINT-OK: a progress bar is a few hundred pixels long.
        #[allow(clippy::cast_precision_loss)]
        let part = |done: u64, of: u64| Some(done as f32 / of.max(1) as f32);
        let borrowed = self.files.waits_for_borrowed();
        let state = match months.state(*at) {
            State::Own if borrowed => months.borrowed(*at).unwrap_or(State::Own),
            state => state,
        };
        let far = match state {
            State::Getting { done, of } => part(done, of),
            State::Making { done, of } => part(done as u64, of as u64),
            _ => None,
        };
        let lacks = lack(months, *at, month);
        let borrowed = || {
            borrowed
                .then(|| lack_borrowed(months, *at, month))
                .flatten()
        };
        match lacks.or_else(borrowed) {
            Some(said) => (said.words, far, said.act.filter(|a| *a != Act::Make)),
            None => (self.words[2].replace("{month}", month), None, None),
        }
    }
}

impl App for Waiting {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame<'_>) {
        if self.goes_on() {
            *self.there.lock().unwrap_or_else(PoisonError::into_inner) = true;
            frame.close();
        }
        let (words, far, act) = self.says();
        egui::Frame::new().inner_margin(20.0).show(ui, |ui| {
            ui.heading(&self.words[0]);
            ui.add_space(8.0);
            ui.label(words);
            ui.add_space(8.0);
            if let Some(far) = far {
                ui.add(egui::ProgressBar::new(far));
                ui.add_space(8.0);
            }
            ui.horizontal(|ui| {
                if let Some(act) = act {
                    if ui.button(act.words()).clicked() {
                        self.failed = None;
                        act.on(&self.files.months, self.files.at, &[self.files.at]);
                    }
                }
                if ui.button(&self.words[1]).clicked() {
                    frame.close();
                }
            });
        });
    }
}
