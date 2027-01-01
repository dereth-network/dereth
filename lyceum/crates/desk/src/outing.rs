//! What a room does to have its month played: what the person asks for waits until all that it takes
//! is known, the changes done, the things that come along and where something stands.

use std::rc::Rc;
use std::sync::Arc;

use lyceum_annals::stands::Point;
use lyceum_annals::{Atlas, ItemId};
use lyceum_play::Who;

use crate::cast;
use crate::doer::Picture;
use crate::draw;
use crate::job::{Jobs, Slot};
use crate::panel::{Now, Wish};
use crate::pick::{choices, Pick};
use crate::playing::{Ask, Did, Glance, Going, Player};
use crate::stands::{self, Stand};
use crate::thing::Thing;
use crate::trip::{Choice, Trip};
use crate::trying::Tryout;

/// The way of a room to the game.
#[derive(Debug)]
pub(crate) struct Outing {
    player: Rc<Player>,
    /// What the person said of what comes along.
    pub choice: Choice,
    trip: Slot<Into, Arc<Trip>>,
    stands: Slot<(ItemId, u64, usize), Vec<(Point, usize)>>,
    /// What waits to be done.
    asked: Option<Ask>,
    /// The talk that waits to be tried.
    talk: Option<Box<Tryout>>,
    /// What the character couldn't be asked last, when the person was told of it.
    refused: Option<String>,
    /// Whether the page for it was shown when it was looked at last.
    shown: bool,
    /// Why nothing came of what was asked last, as the person was told, and of which picture.
    not: Option<(u64, String)>,
}

/// Which picture a trip is into, which month of it, and what was taken along.
type Into = (u64, usize, Vec<String>);

/// Where something can be met, as far as that is known.
enum Met {
    Waits,
    At(Stand),
    Many(Vec<Stand>, Vec<String>),
    Nowhere,
}

impl Outing {
    pub fn new(player: Rc<Player>, choice: Choice) -> Self {
        Self {
            player,
            choice,
            trip: Slot::default(),
            stands: Slot::default(),
            asked: None,
            talk: None,
            refused: None,
            shown: false,
            not: None,
        }
    }

    /// Whether something waits to be done.
    pub fn is_waiting(&self) -> bool {
        self.asked.is_some() || self.talk.is_some()
    }

    /// Has `what` done as soon as it can be, in the place of what still waits.
    pub fn ask(&mut self, what: Ask) {
        match what {
            Ask::Talk(talk) => self.talk = Some(talk),
            what => self.asked = Some(what),
        }
    }

    /// Asks for what the month at `at` of `picture` is played with; whether it is known.
    fn want(&mut self, jobs: &Jobs, picture: &Arc<Picture>, at: usize) -> bool {
        let key = (picture.revision, at, self.choice.added().to_vec());
        let (picture, added) = (Arc::clone(picture), key.2.clone());
        let of = move || Arc::new(Trip::of(&picture, at, &added));
        self.trip.want(jobs, &key, of);
        self.trip.has(&key)
    }

    /// What there is to see of the game, and with what the month at `at` is played when the page
    /// for that is `shown`.
    pub fn glance(
        &mut self,
        (jobs, piece): (&Jobs, &str),
        picture: &Arc<Picture>,
        at: usize,
        shown: bool,
    ) -> Glance {
        if shown {
            self.want(jobs, picture, at);
        }
        let of = self.trip.key().is_some_and(|k| k.1 == at);
        let trip = self.trip.get().filter(|_| of).cloned();
        let glance = self.player.glance(picture, piece, trip);
        // Another program may have made one since the page was shown last.
        if shown && !self.shown {
            self.player.cast.look_again();
        }
        self.shown = shown;
        let id = &picture.world.annals.layers[at].id;
        self.player
            .cast
            .goes((glance.seen.turn, glance.seen.stage.clone()));
        Glance {
            cast: self.player.cast.members(id),
            usual: self.player.cast.has_usual(id),
            ..glance
        }
    }

    /// Does what waits when it can be, for a person who is `there` where it is all seen, or else is
    /// told of it.
    pub fn settle(&mut self, now: &Now<'_>, piece: &str, there: bool) {
        // Since something changed it may stand somewhere.
        let changed = |(revision, _): &mut (u64, String)| *revision != now.picture.revision;
        if let Some((_, words)) = self.not.take_if(changed) {
            now.wish(Wish::TakeBack(words));
        }
        if let Some(ask) = self.asked.take() {
            self.asked = self.grant(now, piece, there, ask);
        }
        if let Some(talk) = self.talk.take_if(|_| !now.waits) {
            (self.player.talks).ask(now.picture, piece, now.at, *talk);
        }
        let refused = now.play.and_then(|p| p.seen.refused.clone());
        if refused != self.refused {
            if let Some(why) = refused.as_ref().filter(|_| !there) {
                now.wish(Wish::Warn(format!("That didn't work in the game: {why}")));
            }
            self.refused = refused;
        }
    }

    /// Does `ask`; what is given back waits for something.
    fn grant(&mut self, now: &Now<'_>, piece: &str, there: bool, ask: Ask) -> Option<Ask> {
        // It was about something else.
        if let Some((_, words)) = self.not.take() {
            now.wish(Wish::TakeBack(words));
        }
        match ask {
            Ask::Stop => self.player.stop(),
            Ask::Again => self.player.again(),
            _ if now.waits => return Some(ask),
            _ => return self.go(now, piece, there, ask),
        }
        None
    }

    fn go(&mut self, now: &Now<'_>, piece: &str, there: bool, ask: Ask) -> Option<Ask> {
        if !self.want(now.jobs, now.picture, now.at) {
            let key = (now.picture.revision, now.at, self.choice.added().to_vec());
            if self.trip.is_broken(&key) {
                let words = "Couldn't prepare your changes for the game.";
                now.wish(Wish::Warn(words.to_owned()));
                return None;
            }
            return Some(ask);
        }
        let trip = Arc::clone(self.trip.get()?);
        let (mut to, mut carried) = (None, None);
        match &ask {
            Ask::At(stand) => to = Some(stand.clone()),
            Ask::See(item) => {
                let thing = Thing::of(now.picture, *item, now.at)?;
                if thing.carries && thing.is_here() {
                    if trip.along(&self.choice).all(|c| c.item != *item) {
                        // One that was added and still isn't along never will be.
                        if self.choice.added().first() == Some(&thing.own) {
                            return None;
                        }
                        self.choice.add(&thing.own);
                        return self.go(now, piece, there, ask);
                    }
                    carried = Some(thing.title);
                } else {
                    match self.met(now, &thing) {
                        Met::Waits => return Some(ask),
                        Met::At(stand) => to = Some(stand),
                        Met::Many(all, names) => {
                            now.wish(Wish::Pick(choose(all, names)));
                            return None;
                        }
                        Met::Nowhere => {
                            let month = now.month(now.at);
                            let words =
                                format!("{} isn't placed anywhere in {month}.", thing.title);
                            self.not = Some((now.picture.revision, words.clone()));
                            now.wish(Wish::Warn(words));
                            return None;
                        }
                    }
                }
            }
            Ask::Reset(name) => {
                let id = &now.world.annals.layers[now.at].id;
                if let Err(why) = self.player.cast.reset(id, name) {
                    now.wish(Wish::Warn(draw::capital(&why)));
                    return None;
                }
                let is_played = now.play.is_some_and(|p| {
                    let of = p.of.as_ref().filter(|_| p.is_on() && p.is_here(now.at));
                    of.is_some_and(|p| p.who.name() == name)
                });
                if !is_played {
                    let month = now.month(now.at);
                    let words = format!("{name} starts over the next time you play {month}.");
                    now.wish(Wish::Say(words));
                    return None;
                }
            }
            Ask::Month { .. } | Ask::Again | Ask::Stop | Ask::Talk(_) => {}
        }
        let who = self.who(now, &trip);
        // What goes on as it was left is given nothing.
        if let (Some(own), Some(thing)) = (who.own.as_ref().filter(|o| o.goes_on), &carried) {
            let class = trip.things.iter().find(|c| ask == Ask::See(c.item));
            let all = self
                .player
                .cast
                .members(&now.world.annals.layers[now.at].id);
            let made = all
                .as_ref()
                .and_then(|a| a.iter().find(|m| m.name == own.name));
            let made = made.and_then(|m| m.made.as_ref());
            let has = |c: u32| made.is_some_and(|m| m.items.iter().any(|i| i.class == c));
            if class.is_some_and(|c| !has(c.class)) {
                let words = format!(
                    "{} was already created in this month. Reset it on the Play page to include \
                     {thing}.",
                    own.name
                );
                now.wish(Wish::Warn(words));
                return None;
            }
        }
        let along: Vec<(u32, String)> = trip
            .along(&self.choice)
            .map(|c| (c.class, c.title.clone()))
            .collect();
        let going = Going {
            picture: now.picture,
            piece,
            at: now.at,
            who,
            along,
        };
        let place = to.as_ref().map(|t| t.name.clone());
        let did = self.player.play(
            going,
            to,
            ask == Ask::Month { fetch: true },
            matches!(ask, Ask::Reset(_)),
        );
        let words = said(&did, place, carried);
        if let Some(words) = words.filter(|_| !there) {
            now.wish(Wish::Say(words));
        }
        None
    }

    /// The character the month that is worked in is played with.
    fn who(&self, now: &Now<'_>, trip: &Trip) -> Who {
        self.player.cast.look_again();
        let id = &now.world.annals.layers[now.at].id;
        let all = self.player.cast.members(id);
        trip.who(
            &cast::who(now, all.as_deref().map(Vec::as_slice)),
            &self.choice,
        )
    }

    /// Does `what` with the person's own characters: the one that is played from here on, when
    /// that is another.
    pub fn cast(&self, what: cast::Do) -> Result<Option<Option<String>>, String> {
        self.player.cast.grant(what)
    }

    /// Where `thing` can be met.
    fn met(&mut self, now: &Now<'_>, thing: &Thing) -> Met {
        let key = (thing.item, now.picture.revision, now.at);
        let (picture, item, at) = (Arc::clone(now.picture), thing.item, now.at);
        let of = move || stands::of(&picture, item, at);
        self.stands.want(now.jobs, &key, of);
        if !self.stands.has(&key) {
            return if self.stands.is_broken(&key) {
                Met::Nowhere
            } else {
                Met::Waits
            };
        }
        let all = self.stands.get().map_or(&[][..], Vec::as_slice);
        if let [(point, _)] = all {
            return Met::At(Stand {
                place: stands::place(*point),
                name: thing.title.clone(),
            });
        }
        if all.is_empty() {
            return Met::Nowhere;
        }
        let mut sight = now.sight.borrow_mut();
        let atlas: Option<&Atlas> = sight.atlas(now);
        if atlas.is_none() && now.jobs.busy() {
            return Met::Waits;
        }
        let stand = |(point, _): &(Point, usize)| Stand {
            place: stands::place(*point),
            name: format!("{}, {}", thing.title, stands::called(atlas, *point)),
        };
        let names = all.iter().map(|one| stands::offered(atlas, *one)).collect();
        Met::Many(all.iter().map(stand).collect(), names)
    }
}

/// Lets the person choose where to be put, among `all` with their `names`.
fn choose(all: Vec<Stand>, names: Vec<String>) -> Pick {
    Pick {
        asks: "It's placed in several locations. Which one do you want to go to?",
        all: choices(names.into_iter().map(|n| (n, String::new()))),
        then: Box::new(move |i| Wish::Play(Ask::At(all[i].clone()))),
    }
}

/// What a person is told who doesn't see it: at which `place` their character is, and which thing
/// was to be `carried`.
fn said(did: &Did, place: Option<String>, carried: Option<String>) -> Option<String> {
    let place = place.map(|p| format!(" at {p}")).unwrap_or_default();
    Some(match (did, carried) {
        (Did::Began(month), None) => format!("Starting {month}{place}…"),
        (Did::Began(month), Some(thing)) => {
            format!("Starting {month} with {thing} in your inventory…")
        }
        (Did::Went, _) => format!("Placing your character{place}…"),
        (Did::Again, _) => "Reopening the game…".to_owned(),
        (Did::Nothing, Some(thing)) => {
            format!(
                "{} is already in your inventory. If you lost it, reset your character on the Play \
                 page.",
                draw::capital(&thing)
            )
        }
        (Did::Nothing, None) => return None,
    })
}
