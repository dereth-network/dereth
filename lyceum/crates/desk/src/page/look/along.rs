//! What goes on the other bodies of a look with what is done to a part on one: a man's coat is
//! another model than a woman's, with other textures on it.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::motion::ObjectEffect;
use lyceum_foundry::clothing_edit as edit;
use lyceum_looks::start;

use super::{part, put_by, Facts, Key, Looking, BODY, GROUND};
use crate::art::{Names, Own};
use crate::panel::Now;
use crate::shape::Given;

/// What goes with a texture of a part on the other bodies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Along {
    /// The bodies, each with the texture that goes with it there.
    pub others: Vec<(u32, u32)>,
    /// Those where nothing does, by what a person calls them.
    pub but: Vec<String>,
}

/// The same of each texture of the part `.1`, by the texture, as the facts of `.0` have it.
pub(super) type Goes = (Key, Option<u32>);

/// Some look, as the file it is in and the look it is a copy of say it.
#[derive(Clone, Copy)]
pub(super) struct Worn<'a> {
    pub names: &'a Names,
    pub text: &'a str,
    pub name: &'a str,
    pub like: Option<u32>,
}

impl Worn<'_> {
    /// What it puts on part `part` of the body `setup`; nothing where that is bare, or what is there
    /// isn't in the game's files.
    pub fn puts(self, given: &Given, setup: u32, part: u32) -> Option<ObjectEffect> {
        let body = self.names.called(BODY, setup);
        match edit::part(Some(self.text), self.name, &body, part) {
            Some(change) => put_by(self.names, part, &change),
            None => self.stock(given, setup, part),
        }
    }

    /// The same of the look it is a copy of.
    fn stock(self, given: &Given, setup: u32, part: u32) -> Option<ObjectEffect> {
        part::put(given, self.like?, setup, part)
    }

    /// What goes with each of the textures of part `part` of the body `setup` on `others`.
    fn along(
        self,
        given: &Given,
        (setup, part): (u32, u32),
        others: &[(u32, String)],
    ) -> BTreeMap<u32, Along> {
        // While the model is the one the game puts there, so are the textures that tell them apart.
        let plain = |setup| {
            let now = self.puts(given, setup, part)?;
            let stock = self.stock(given, setup, part);
            let stock = stock.filter(|s| s.object_id == now.object_id);
            Some(stock.unwrap_or(now))
        };
        let Some(here) = plain(setup) else {
            return BTreeMap::new();
        };
        let store = given.wardrobe.store();
        let others: Vec<_> = others
            .iter()
            .map(|(s, name)| (*s, name, plain(*s)))
            .collect();
        let goes = |old: u32| {
            let mut out = Along::default();
            for (setup, name, there) in &others {
                let there = there.as_ref();
                match there.and_then(|there| start::goes_with(store, &here, old, there)) {
                    Some(old) => out.others.push((*setup, old)),
                    None => out.but.push((*name).clone()),
                }
            }
            (old, out)
        };
        let all = start::textures(store, here.object_id.0);
        all.into_iter().map(goes).collect()
    }
}

impl Facts {
    /// The bodies that get what is done on the one that is seen: none where that is no body but the
    /// thing as it lies on the ground, which is another model altogether.
    pub(super) fn others(&self) -> impl Iterator<Item = &(u32, String)> {
        let lies = |b: &&(u32, String)| b.1 == GROUND;
        let on_ground = self
            .bodies
            .iter()
            .filter(lies)
            .any(|b| Some(b.0) == self.setup);
        let all = self.bodies.iter().filter(move |b| !on_ground && !lies(b));
        all.filter(|b| Some(b.0) != self.setup)
    }
}

impl Looking {
    /// What goes on the other bodies with the texture `old` of the part that is chosen: nothing
    /// until that is known.
    pub(super) fn along(
        &mut self,
        now: &Now<'_>,
        (own, facts): (&Own, &Facts),
        given: Option<&Arc<Given>>,
        old: u32,
    ) -> Option<Along> {
        if !self.every {
            return Some(Along::default());
        }
        let key = (*self.facts.key()?, self.part);
        let (given, setup, part) = (Arc::clone(given?), facts.setup?, self.part?);
        let others: Vec<(u32, String)> = facts.others().cloned().collect();
        let (own, like) = (own.clone(), facts.like);
        let picture = Arc::clone(now.picture);
        self.along.want(now.jobs, &key, move || {
            let worn = Worn {
                names: &Names::of(&picture.view(), own.place.pack),
                text: &own.text,
                name: &own.name,
                like,
            };
            Arc::new(worn.along(&given, (setup, part), &others))
        });
        let all = self.along.get().filter(|_| self.along.has(&key))?;
        all.get(&old).cloned()
    }
}

/// That what is laid on a part isn't laid on the bodies `but`, as a person reads it.
pub(in crate::page) fn not_on(but: &[String]) -> String {
    const MOST: usize = 3;
    let first = but[..but.len().min(MOST)].join(", ");
    let on = match but.len().saturating_sub(MOST) {
        0 => first,
        more => format!("{first} and {more} more"),
    };
    format!("Not changed on {on}: that part is different there.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bodies_are_named_and_the_rest_counted() {
        let all = [
            "Human Female",
            "Empyrean Male",
            "Undead Male",
            "Lugian Male",
        ];
        let all = all.map(str::to_owned);
        assert_eq!(
            not_on(&all[..1]),
            "Not changed on Human Female: that part is different there."
        );
        assert_eq!(
            not_on(&all),
            "Not changed on Human Female, Empyrean Male, Undead Male and 1 more: that part is \
             different there."
        );
    }

    #[test]
    fn what_is_done_on_a_body_is_not_done_to_the_thing_on_the_ground() {
        let all = [(1, "Human Male"), (2, GROUND), (3, "Human Female")];
        let on = |setup| Facts {
            bodies: all.map(|(s, name)| (s, name.to_owned())).to_vec(),
            setup: Some(setup),
            ..Facts::default()
        };
        let others = |setup| -> Vec<u32> { on(setup).others().map(|b| b.0).collect() };
        assert_eq!(
            (others(1), others(3), others(2)),
            (vec![3], vec![1], vec![])
        );
    }
}
