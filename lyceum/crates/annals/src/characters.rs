//! The things the game makes the characters of people from. Whoever begins to play after one was
//! changed has the change in their character, and some of its fields give powers that are meant for
//! the people who run the server: whoever takes a change in is told of both.

use std::collections::BTreeSet;

use crate::draft::View;
use crate::patterns::Changed;
use crate::run::Read;
use crate::store::{ItemId, NameId};
use crate::tell::{called, commas, some, FEW};
use crate::value::Val;
use crate::words::Words;

/// What characters have from the thing they are made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// They are those of the people who run the server, not those of players.
    pub staff: bool,
    /// The fields of it that give them powers.
    pub powers: BTreeSet<String>,
}

/// What is done to a thing that characters are made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touched {
    /// As in [`Origin`].
    pub staff: bool,
    /// The fields that give powers now and didn't.
    pub powers: Vec<String>,
}

/// What characters have from `item` as it stands at layer `at`; `None` when they aren't made from
/// it, as from most things.
#[must_use]
pub fn origin<R: Read>(read: &R, item: ItemId, at: usize) -> Option<Origin> {
    if !read.knows(item) {
        return None;
    }
    let meaning = &read.annals().schema.meaning;
    let (own, characters) = meaning.characters(read.kind_of(item))?;
    let state = read.state(item, at);
    let value = |field: &str| {
        let field = state.get(read.find_name(field)?)?;
        Some(read.value(field.value))
    };
    let Some(Val::Text(name)) = value(own).filter(|_| state.present) else {
        return None;
    };
    let gives = |field: &&String| value(field) == Some(Val::Bool(true));
    Some(Origin {
        staff: characters.whose(name)?,
        powers: characters.powers.iter().filter(gives).cloned().collect(),
    })
}

/// What is done to a thing that was `before` what characters are made from, and is so `after`;
/// `None` when it is neither.
#[must_use]
pub fn touched(before: Option<&Origin>, after: Option<&Origin>) -> Option<Touched> {
    let staff = after.or(before)?.staff;
    let had = |power: &String| before.is_some_and(|b| b.staff == staff && b.powers.contains(power));
    let powers = after.into_iter().flat_map(|a| &a.powers);
    Some(Touched {
        staff,
        powers: powers.filter(|p| !had(p)).cloned().collect(),
    })
}

/// What `c`, which changed in `view`, does to a thing that characters are made from.
#[must_use]
pub fn touches(view: &View<'_>, c: &Changed) -> Option<Touched> {
    let before = origin(view.annals, c.item, c.at);
    touched(before.as_ref(), origin(view, c.item, c.at).as_ref())
}

impl Touched {
    /// That characters are made from `item`, which is so at layer `at` of `view`, and the powers it
    /// gives them.
    #[must_use]
    pub fn said(
        &self,
        view: &View<'_>,
        words: &Words,
        item: ItemId,
        at: usize,
    ) -> (String, String) {
        let called = called(view, words, item, at);
        let whose = match self.staff {
            true => "staff",
            false => "player",
        };
        if self.powers.is_empty() {
            let title = format!("{called}: new {whose} characters are made from this");
            return (title, String::new());
        }
        let kind = view.kind_of(item);
        let names = self.powers.iter().map(|f| words.field(view, kind, f, at));
        let names: Vec<String> = names.collect();
        (
            format!("{called}: gives new {whose} characters special powers"),
            format!("Turns on {}", commas(&names)),
        )
    }

    /// What else `c` changes of it, when it only changes it.
    #[must_use]
    pub fn rest(&self, view: &View<'_>, words: &Words, c: &Changed) -> String {
        if c.there != (true, true) {
            return String::new();
        }
        let kind = view.kind_of(c.item);
        let others = c.fields.iter().map(|f| view.name(f.0));
        let others = others.filter(|f| !self.powers.iter().any(|p| p == f));
        let names: Vec<String> = others.map(|f| words.field(view, kind, f, c.at)).collect();
        match names.is_empty() {
            true => names.concat(),
            false => format!("Changes {}", some(&names, FEW)),
        }
    }

    /// The fields `c` changes of it, those that give powers first.
    #[must_use]
    pub fn fields(&self, view: &View<'_>, c: &Changed) -> Vec<NameId> {
        let mut all: Vec<NameId> = c.fields.iter().map(|f| f.0).collect();
        all.sort_by_key(|f| !self.powers.iter().any(|p| p == view.name(*f)));
        all
    }
}
