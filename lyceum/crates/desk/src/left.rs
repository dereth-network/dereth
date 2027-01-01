//! Where a person left off, as it is kept between starts.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lyceum_annals::{ItemId, Read, What};
use lyceum_widgets::split::Panes;
use serde::{Deserialize, Serialize};

use crate::art::Sort;
use crate::doer::Picture;
use crate::map::eye::Stood;
use crate::page::{Asked, Inside, Life, Looked, Making, Many, Page, Recipe, Rules, Stand};
use crate::taste::Taste;
use crate::trip::Choice;

/// Where a person left off.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Left {
    /// The piece of work that was open, by its name.
    pub piece: String,
    /// The month they worked in, by its id.
    pub month: String,
    /// What their tabs showed; one without is the month's own page.
    pub tabs: Vec<Option<Tab>>,
    pub tab: usize,
    /// The thing they looked at in each, by its name.
    pub things: Vec<String>,
    /// Where they looked at the map.
    pub stood: Option<Stood>,
    pub panes: Panes,
    pub dark: Option<bool>,
    pub taste: Taste,
    /// What they take along into a month they play.
    pub along: Choice,
}

impl Left {
    fn file(folder: &Path) -> PathBuf {
        lyceum_annals::pieces::left(folder)
    }

    /// What was kept of it in the person's `folder`.
    pub fn read(folder: &Path) -> Self {
        let kept = std::fs::read(Self::file(folder)).ok();
        let left = kept.and_then(|b| serde_json::from_slice(&b).ok());
        left.unwrap_or_default()
    }

    fn write(&self, folder: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = lyceum_annals::writing::replace(&Self::file(folder), text.as_bytes());
        }
    }

    /// The pages of the tabs, now that the piece of work called `piece` is open, and the thing
    /// that is looked at in each.
    pub fn pages(&self, picture: &Picture, piece: &str) -> Vec<(Page, Option<ItemId>)> {
        let same = self.piece == piece;
        let page = |t: &Option<Tab>| t.as_ref()?.page(picture, same);
        let pages = self.tabs.iter().map(|t| page(t).unwrap_or(Page::Month));
        let view = picture.view();
        let things = self.things.iter().map(|t| view.item(t));
        let things = things.chain(std::iter::repeat(None));
        pages.zip(things).collect()
    }
}

impl Left {
    /// Where the person was on each of the pages.
    pub fn stands(&self) -> impl Iterator<Item = Option<Stand>> + '_ {
        self.tabs.iter().map(|t| match t {
            Some(Tab::Other(Other::Look { stand, .. })) => stand.clone(),
            _ => None,
        })
    }
}

/// How many seconds a person stays with something before it is kept that they are there: what goes
/// by isn't, and every letter typed would be a file written.
const STAYS: f64 = 2.0;

/// What of where a person is makes it worth to be kept again: the month, the things, the pages of
/// the tabs and which is shown.
type Here = (usize, Vec<Option<ItemId>>, (Vec<Page>, usize));

/// Keeps where a person is while they work: a program that is stopped, or a computer, has them
/// there again.
#[derive(Debug, Default)]
pub(crate) struct Keeper {
    /// Where they are, since when by the window's clock, and whether that is kept.
    here: Option<(Here, f64, bool)>,
    /// How often it was kept, and the last that is on disk: a slow one never takes the place of
    /// one that came after it.
    turn: u64,
    written: Arc<Mutex<u64>>,
}

impl Keeper {
    /// Whether it is time to keep that they are `here`. It has the window look again when it is.
    pub fn is_due(&mut self, ctx: &egui::Context, here: Here) -> bool {
        let now = ctx.input(|i| i.time);
        match &mut self.here {
            Some((was, since, kept)) if *was == here => {
                let left = *since + STAYS - now;
                if !*kept && left > 0.0 {
                    ctx.request_repaint_after(Duration::from_secs_f64(left));
                }
                let due = !*kept && left <= 0.0;
                *kept |= due;
                due
            }
            // The first is where they were when it was kept last.
            of => {
                *of = Some((here, now, of.is_none()));
                if of.as_ref().is_some_and(|h| !h.2) {
                    ctx.request_repaint_after(Duration::from_secs_f64(STAYS));
                }
                false
            }
        }
    }

    /// Keeps `left` in `folder`, on a thread beside the window, which has nothing to show of it.
    pub fn write_beside(&mut self, folder: &Path, left: Left) {
        let write = self.next(folder, left);
        // With no thread to be had it is kept the next time.
        let _ = std::thread::Builder::new()
            .name("lyceum view".to_owned())
            .spawn(write);
    }

    /// Keeps it now.
    pub fn write(&mut self, folder: &Path, left: Left) {
        self.next(folder, left)();
    }

    fn next(&mut self, folder: &Path, left: Left) -> impl FnOnce() + Send + 'static {
        self.turn += 1;
        let (turn, written, folder) = (self.turn, Arc::clone(&self.written), folder.to_owned());
        move || {
            let mut last = written.lock().unwrap_or_else(PoisonError::into_inner);
            if *last < turn {
                left.write(&folder);
                *last = turn;
            }
        }
    }
}

/// What a tab shows, as it is kept: a list by its question alone.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Tab {
    List(String),
    Other(Other),
    /// Of a program that knows more kinds of them than this one.
    Unknown(serde_json::Value),
}

/// Things are kept by name, and fields too: their numbers are others when the world is read again.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Other {
    Map(String),
    Game(Rules),
    Inside {
        thing: String,
        field: String,
    },
    Life {
        thing: String,
        field: Option<String>,
    },
    Rule {
        of: String,
        lines: String,
        only: Option<(String, BTreeSet<String>)>,
        but: BTreeSet<String>,
        /// The number of the change it is, when it was done.
        act: Option<usize>,
    },
    Make {
        kind: Option<String>,
        like: Option<String>,
    },
    Recipe {
        /// None: one that is to be made.
        of: Option<String>,
    },
    Changes {},
    Play {},
    Wrong {},
    Artwork(Sort),
    /// A thing's look, or one of the world's own by its month, its pack, its file there and its
    /// name.
    Look {
        thing: Option<String>,
        own: Option<[String; 4]>,
        /// Where the person was on it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand: Option<Stand>,
    },
}

impl Tab {
    /// What is kept of `page`, with where the person is on it; nothing of one that is only for a
    /// while.
    pub fn of(page: Page, stand: Option<Stand>, picture: &Picture) -> Option<Self> {
        let view = picture.view();
        let name = |item| view.item_name(item).to_owned();
        Some(Self::Other(match page {
            Page::List(a) if a.among.is_none() => return Some(Self::List(a.text)),
            Page::Map(a) if a.among.is_none() => Other::Map(a.text),
            Page::Game(which) => Other::Game(which),
            Page::Inside(i) => Other::Inside {
                thing: name(i.item),
                field: i.field,
            },
            Page::Life(l) => Other::Life {
                thing: name(l.item),
                field: l.field,
            },
            Page::Rule(m) => Other::Rule {
                of: m.of,
                lines: m.lines,
                only: m.only.map(Arc::unwrap_or_clone),
                but: m.but,
                act: m.act,
            },
            Page::Make(m) => Other::Make {
                kind: m.kind.map(|k| {
                    let kinds = &view.annals.schema.kinds;
                    kinds[usize::from(k)].name.clone()
                }),
                like: m.like.map(name),
            },
            Page::Recipe(of) => Other::Recipe {
                of: match of {
                    Recipe::Of(item) => Some(name(item)),
                    Recipe::New(_) => None,
                },
            },
            Page::Changes => Other::Changes {},
            Page::Play => Other::Play {},
            Page::Wrong => Other::Wrong {},
            Page::Art(sort) => Other::Artwork(sort),
            Page::Look(Looked::Of(item)) => Other::Look {
                thing: Some(name(item)),
                own: None,
                stand,
            },
            Page::Look(Looked::Own(place, called)) => {
                let month = view.annals.layers[usize::from(place.layer)].id.clone();
                let pack = view.pack(place.pack).name.clone();
                Other::Look {
                    thing: None,
                    own: Some([month, pack, place.path, called]),
                    stand,
                }
            }
            _ => return None,
        }))
    }

    /// The page; `None` when what it is about isn't in the world any more. `same`: the piece of
    /// work is open that was open then, so that the numbers of its changes mean the same.
    fn page(&self, picture: &Picture, same: bool) -> Option<Page> {
        let view = picture.view();
        let other = match self {
            Self::List(text) => return Some(Page::list(text)),
            Self::Other(other) => other.clone(),
            Self::Unknown(_) => return None,
        };
        Some(match other {
            Other::Map(text) => Page::Map(Asked { text, among: None }),
            Other::Game(which) => Page::Game(which),
            Other::Inside { thing, field } => Page::Inside(Inside {
                item: view.item(&thing)?,
                field,
                entry: None,
            }),
            Other::Life { thing, field } => Page::Life(Life {
                item: view.item(&thing)?,
                field,
            }),
            Other::Rule {
                of,
                lines,
                only,
                but,
                act,
            } => {
                let rule = |n: &usize| {
                    let act = picture.work.act(*n);
                    same && act.is_some_and(|a| matches!(a.what, What::Rule(_)))
                };
                Page::Rule(Many {
                    of,
                    lines,
                    only: only.map(Arc::new),
                    but,
                    act: act.filter(rule),
                })
            }
            Other::Make { kind, like } => {
                let kinds = &view.annals.schema.kinds;
                let kind = kind.and_then(|k| kinds.iter().position(|o| o.name == k));
                Page::Make(Making {
                    kind: kind.and_then(|k| u8::try_from(k).ok()),
                    like: like.and_then(|l| view.item(&l)),
                })
            }
            Other::Recipe { of } => Page::Recipe(match of {
                Some(of) => Recipe::Of(view.item(&of)?),
                None => Recipe::New(None),
            }),
            Other::Changes {} => Page::Changes,
            Other::Play {} => Page::Play,
            Other::Wrong {} => Page::Wrong,
            Other::Artwork(sort) => Page::Art(sort),
            Other::Look { thing, own, .. } => Page::Look(match (thing, own) {
                (Some(thing), _) => Looked::Of(view.item(&thing)?),
                (None, Some([month, pack, path, called])) => {
                    let layer = view.annals.layer(&month)?;
                    let all = view.places(layer).into_iter();
                    let mut all = all.filter(|p| usize::from(p.layer) == layer && p.path == path);
                    let place = all.find(|p| view.pack(p.pack).name == pack)?;
                    Looked::Own(place, called)
                }
                (None, None) => return None,
            }),
        })
    }
}
