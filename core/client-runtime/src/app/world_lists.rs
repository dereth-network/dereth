//! The lists the world publishes, its portals and its places, asked for over the game connection
//! (client divergence CD-world-lists) and taken into the travel, as those its status address names
//! are.
//!
//! A frame sends a question, joins a part or takes one list in, already read; reading the copies
//! kept, unpacking what was sent and writing it are done off the frame
//! ([`Errands`](crate::travel::Errands)).

use dereth_protocol::admin::{ExtensionOffer, WorldList, WorldListAnswer};

use super::*;
use crate::travel::{Did, Errand, Errands, Kept, KeptCopy, ListReading, Table};

/// Where the asking stands with the server the client is connected to.
#[derive(Debug, Default)]
pub(super) struct WorldLists {
    /// The server says it publishes its lists; one that has not said so is asked nothing.
    offered: bool,
    /// The work off the frame, once the world's name is known.
    errands: Option<Errands>,
    /// The copies kept, until the server says whether they are its lists.
    copies: Vec<(WorldList, Box<KeptCopy>)>,
    /// The reading, once the copies kept are read.
    reading: Option<ListReading>,
    /// The answers come since the travel last ran.
    came: Vec<WorldListAnswer>,
    /// Where the copies are kept; `None` keeps none.
    pub(super) kept: Option<Kept>,
}

impl WorldLists {
    /// Nothing asked yet, the copies kept in `kept`.
    pub(super) fn keeping(kept: Option<Kept>) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    /// A new connection: what its server publishes is not known yet.
    pub(super) fn connecting(&mut self) {
        *self = Self::keeping(self.kept.take());
    }

    /// The server's word on what it answers.
    pub(super) fn offered(&mut self, offer: &ExtensionOffer) {
        self.offered = offer.flags & ExtensionOffer::LISTS != 0;
    }

    /// An answer of the server's, for the travel's next frame.
    pub(super) fn answered(&mut self, answer: &WorldListAnswer) {
        if self.reading.is_some() {
            self.came.push(answer.clone());
        }
    }

    /// Whether there is anything to read or to take in.
    pub(super) fn at_work(&self) -> bool {
        self.offered
            && !(self.reading.as_ref().is_some_and(ListReading::done)
                && self.errands.as_ref().is_some_and(Errands::done))
    }

    /// Takes in the server's answers: a list, once it is whole, is unpacked off the frame, and
    /// one that is the copy kept is given to be taken in.
    fn heard(&mut self, now: f64) -> Option<(WorldList, Box<Table>)> {
        let reading = self.reading.as_mut()?;
        let mut same = None;
        for answer in std::mem::take(&mut self.came) {
            let got = match reading.answer(now, &answer) {
                Ok(Some(got)) => got,
                Ok(None) => continue,
                Err(why) => {
                    tracing::warn!(target: "travel", "{why}");
                    continue;
                }
            };
            if let Some(sent) = got.sent {
                if let Some(errands) = self.errands.as_mut() {
                    errands.send(Errand::Sent(got.list, sent));
                }
            } else if let Some(i) = self.copies.iter().position(|(l, _)| *l == got.list) {
                let (list, copy) = self.copies.swap_remove(i);
                same = Some((list, Box::new(copy.table)));
            }
        }
        same
    }

    /// One thing done off the frame: a list sent and read is given to be taken in, and once
    /// both kept copies are read the asking begins.
    fn brought(&mut self) -> Option<(WorldList, Box<Table>)> {
        let errands = self.errands.as_mut()?;
        let sent = match errands.poll()? {
            Did::Sent(list, Ok(table)) => Some((list, table)),
            Did::Sent(list, Err(why)) => {
                tracing::warn!(target: "travel", "the server's list of its {list:?}: {why}");
                None
            }
            Did::Kept(list, copy) => {
                self.copies.extend(copy.map(|c| (list, c)));
                None
            }
        };
        if self.reading.is_none() && errands.done() {
            let copies = &self.copies;
            self.reading = Some(ListReading::new(|list| {
                let kept = copies.iter().find(|(l, _)| *l == list)?;
                Some(kept.1.sha256)
            }));
        }
        sent
    }
}

impl<S: Shell> App<S> {
    /// Takes in what the server sent of the world's lists and asks for the next part, when it
    /// publishes them: once the world has named itself and the data patch is over, so neither
    /// waits on the other. At most one list is taken in in a frame.
    pub(super) fn read_world_lists(&mut self) {
        if !self.host_state.patch_finished || !self.world_lists.at_work() {
            return;
        }
        let Some(world) = self.travel_world() else {
            return;
        };
        let now = self.timer.local_time;
        let lists = &mut self.world_lists;
        if lists.errands.is_none() {
            let mut errands = Errands::new(world, lists.kept.clone());
            for list in WorldList::ALL {
                errands.send(Errand::Kept(list));
            }
            lists.errands = Some(errands);
            return;
        }
        let (table, how) = match lists.heard(now) {
            Some(same) => (Some(same), "as the copy kept"),
            None => (lists.brought(), "read"),
        };
        if let Some((list, table)) = table {
            tracing::info!(target: "travel", "the server's list of its {list:?}: {how}");
            // The travel lets go of what an earlier world published as it turns to this one.
            self.travel.note_world(&world);
            self.travel.take_published_table(*table);
        }
        let Some(reading) = self.world_lists.reading.as_mut() else {
            return;
        };
        if let Some(query) = reading.ask(now) {
            if let Some(link) = self.link.as_mut() {
                link.net.session.send_world_list_query(&query);
            }
        }
    }
}
