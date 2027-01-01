//! What the thread that draws has at hand: the device, what is on it, and how the body that is
//! looked at came to stand as it does.

use std::sync::Arc;

use dereth_animation::MotionCommand;
use dereth_dat::RetailDatStore;
use dereth_primitives::TextureData;
use dereth_render::device::Backend;

use super::{Done, Drawn, Files, Job, Picture, Seen, View, FRONT, GROUND};
use crate::drawer::Drawer;
use crate::motions::{choices, stances, Choices, Stands};

/// How wide and high a device's first picture may be before it has to be opened anew for it.
const ROOM: u32 = 256;

/// The longest a body goes on from one view to the next, in seconds: one that wasn't looked at for a
/// while goes on from where it was.
const LONGEST: f64 = 0.25;

/// What the thread has at hand.
#[derive(Default)]
pub(super) struct Hand {
    drawer: Option<(u32, Drawer)>,
    clock: Option<f64>,
    /// The number of the last asking that was done, and whether there was no way to it.
    asked: Option<u64>,
    refused: bool,
    stances: Arc<Vec<MotionCommand>>,
    choices: Arc<Choices>,
    /// How the body stood when these were worked out.
    of: Option<Stands>,
}

/// What draws `store`'s models, on the first of the systems this was built for that opens.
fn open(store: &Arc<RetailDatStore>) -> Result<Drawer, String> {
    let mut first = None;
    for backend in Backend::compiled() {
        match Drawer::open(Arc::clone(store), backend, ROOM) {
            Ok(d) => return Ok(d.on(GROUND)),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or_else(|| "this build has nothing to draw with".to_owned()))
}

impl Hand {
    fn drawer(&mut self, (n, store): &Files) -> Result<&mut Drawer, String> {
        match &mut self.drawer {
            Some((of, _)) if of == n => {}
            Some((of, drawer)) => {
                drawer.turn_to(store);
                *of = *n;
                self.of = None;
            }
            none => *none = Some((*n, open(store)?)),
        }
        self.drawer
            .as_mut()
            .map(|d| &mut d.1)
            .ok_or_else(String::new)
    }

    pub fn draws(&mut self, files: &Files, job: Job) -> Result<Done, String> {
        let drawer = self.drawer(files)?;
        match job {
            Job::Small(small) => {
                let picture = match (small.of)() {
                    Some(b) => drawer.small(&b, FRONT, small.side)?,
                    None => None,
                };
                Ok(Done::Drawn(Drawn {
                    files: files.0,
                    key: small.key,
                    picture: picture.and_then(red_first),
                }))
            }
            Job::View(view) => self.sees(files.0, view).map(|s| Done::Seen(Box::new(s))),
        }
    }

    fn sees(&mut self, files: u32, view: View) -> Result<Seen, String> {
        let Some((_, drawer)) = &mut self.drawer else {
            return Err(String::new());
        };
        let stands = drawer.stand(&view.body, view.heading)?;
        let mut picture = None;
        if stands {
            // What was asked before this body was looked at is asked of it once.
            let is_new = self.asked.replace(view.ask.0) != Some(view.ask.0);
            if is_new {
                self.refused = !drawer.ask(&view.ask.1);
            }
            // The time before it was asked isn't time it did that for.
            let since = self.clock.map_or(0.0, |c| view.clock - c);
            if since > 0.0 && !is_new {
                drawer.go_on(since.min(LONGEST))?;
            }
            picture = drawer.view(view.pitch, view.nearer, view.size)?;
        }
        self.clock = Some(view.clock);
        let now = drawer.stands_as().filter(|_| stands);
        // What it does once isn't told from how it stood before by what it can do.
        let of = now.map(|s| Stands { action: None, ..s });
        if of.is_none() || of != self.of {
            let table = of.and_then(|of| Some((of, drawer.motions()?)));
            let (all, can) = table.map_or_else(Default::default, |(of, table)| {
                (stances(&table), choices(&table, of))
            });
            (self.stances, self.choices, self.of) = (Arc::new(all), Arc::new(can), of);
        }
        Ok(Seen {
            files,
            picture: picture.and_then(red_first),
            stands: now,
            stances: Arc::clone(&self.stances),
            choices: Arc::clone(&self.choices),
            refused: self.refused,
            view,
        })
    }
}

/// `t` as the window takes pictures.
fn red_first(mut t: TextureData) -> Option<Picture> {
    let mut rgba = t.levels.drain(..).next()?;
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Some(Picture {
        size: [t.width, t.height],
        rgba,
    })
}
