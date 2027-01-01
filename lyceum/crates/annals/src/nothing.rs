//! A question that finds nothing: which part of it leaves nothing, and what near it finds some.

use std::collections::HashSet;
use std::ops::Range;

use crate::ask::{Ask, Is, Term, When};
use crate::asking::quoted;
use crate::draft::View;
use crate::store::ItemId;

/// What is told of a question that finds nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nothing {
    /// The first part of the question, as it is typed, that nothing of what the others find is so
    /// of; empty when all of it is so of something, only not in the month.
    pub part: String,
    /// What is left of the question when each part is left out that leaves nothing.
    pub but: Option<Near>,
    /// Questions that find some, the nearest first: that one is among them.
    pub near: Vec<Near>,
}

/// A question near another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Near {
    /// It, as it is typed.
    pub text: String,
    /// How many things it finds.
    pub finds: usize,
    pub how: How,
}

/// How a question differs from the one it is near.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Less is asked.
    Less,
    /// A word is looked for anywhere in a thing's text, not only in what it is called.
    Says,
    /// A word is looked for among what things name, and what their fields read.
    Uses,
    /// The same is asked of another month's.
    When(When),
}

/// How many parts of a question are tried without the others: more are a sentence.
const MOST: usize = 8;

impl Nothing {
    /// What there is to tell of the question `text`, asked at layer `at` of all things or of
    /// `among`, which finds nothing. Many questions are asked for it, each of all of them.
    #[must_use]
    pub fn of(text: &str, view: &View<'_>, at: usize, among: Option<&[ItemId]>) -> Self {
        let asked = Asked {
            text,
            parts: Ask::parts(text, &view.annals.schema).unwrap_or_default(),
            view,
            at,
            among,
        };
        let near = asked.whenever();
        if !near.is_empty() {
            return Self {
                near,
                ..Self::default()
            };
        }
        let all: Vec<usize> = (0..asked.parts.len()).collect();
        let (mut kept, mut but, mut worst) = (Vec::new(), None, None);
        for n in all.iter().copied().take(MOST) {
            kept.push(n);
            match asked.only(&kept) {
                Some(near) => but = Some(near),
                None => {
                    kept.pop();
                    worst.get_or_insert(n);
                }
            }
        }
        let Some(worst) = worst else {
            return Self::default();
        };
        let mut near = asked.words(worst);
        near.extend(but.clone());
        if all.len() > 1 && all.len() <= MOST {
            let others = all.iter().filter(|n| **n != worst);
            let others = others.filter_map(|n| {
                let rest: Vec<usize> = all.iter().copied().filter(|a| a != n).collect();
                asked.only(&rest).filter(|near| Some(near) != but.as_ref())
            });
            near.extend(others);
        }
        Self {
            part: asked.said(worst).to_owned(),
            but,
            near,
        }
    }
}

/// A question that was asked.
struct Asked<'a> {
    text: &'a str,
    parts: Vec<(Term, Range<usize>)>,
    view: &'a View<'a>,
    at: usize,
    among: Option<&'a [ItemId]>,
}

impl Asked<'_> {
    /// The part at `n` as it was typed.
    fn said(&self, n: usize) -> &str {
        &self.text[self.parts[n].1.clone()]
    }

    /// The question `text`, when it finds some.
    fn near(&self, text: String, how: How) -> Option<Near> {
        let ask = Ask::read(&text, &self.view.annals.schema).ok()?;
        if ask.terms.iter().all(|t| t.not) {
            // Nearly everything is not something.
            return None;
        }
        let finds = match self.among {
            None => ask.find(self.view, self.at).len(),
            Some(items) => {
                // Of things that are named each is meant whenever it is there, unless it is asked.
                let says_when = ask.terms.iter().any(|t| matches!(t.is, Is::When(_)));
                let mine: HashSet<ItemId> = self.view.draft.items().into_iter().collect();
                let all = ask.look_among(self.view, self.at, items).into_iter();
                all.filter(|(i, seen)| !says_when || ask.when(*seen, mine.contains(i)))
                    .count()
            }
        };
        (finds > 0).then_some(Near { text, finds, how })
    }

    /// The question asked of what comes later, was taken out or is gone: of those of a month,
    /// when it doesn't say when itself.
    fn whenever(&self) -> Vec<Near> {
        let schema = &self.view.annals.schema;
        let says_when = self.parts.iter().any(|p| matches!(p.0.is, Is::When(_)));
        let Some(ask) = Ask::read(self.text, schema).ok().filter(|_| !says_when) else {
            return Vec::new();
        };
        if self.among.is_some() {
            return Vec::new();
        }
        let all = ask.look(self.view, self.at);
        if all.iter().any(|(_, seen)| ask.when(*seen, false)) {
            return Vec::new();
        }
        let near = [When::Later, When::Out, When::Gone].map(|when| {
            let is = |seen: &&(ItemId, _)| When::of(seen.1) == Some(when);
            let finds = all.iter().filter(is).count();
            let text = Ask::with_when(self.text, schema, &[when])?;
            let how = How::When(when);
            (finds > 0).then_some(Near { text, finds, how })
        });
        near.into_iter().flatten().collect()
    }

    /// The question of these parts alone, when it finds some.
    fn only(&self, parts: &[usize]) -> Option<Near> {
        let said: Vec<&str> = parts.iter().map(|n| self.said(*n)).collect();
        self.near(said.join(" "), How::Less)
    }

    /// The question with the word at `n` looked for elsewhere than in what things are called:
    /// together with the words beside it when these say more, or else by itself.
    fn words(&self, n: usize) -> Vec<Near> {
        let word = |n: usize| match &self.parts.get(n)?.0 {
            Term {
                not: false,
                is: Is::Called(w),
            } => Some(w.as_str()),
            _ => None,
        };
        if word(n).is_none() {
            return Vec::new();
        }
        let first = (0..n).rev().take_while(|i| word(*i).is_some()).last();
        let last = (n..).take_while(|i| word(*i).is_some()).last();
        let run = first.unwrap_or(n)..last.unwrap_or(n) + 1;
        let with = |run: Range<usize>, key: &str, how: How| {
            let words: Vec<&str> = run.clone().filter_map(word).collect();
            let words = format!("{key}:{}", quoted(&words.join(" "), &|_| false));
            let before = (0..run.start).map(|n| self.said(n));
            let after = (run.end..self.parts.len()).map(|n| self.said(n));
            let all: Vec<&str> = before.chain([words.as_str()]).chain(after).collect();
            self.near(all.join(" "), how)
        };
        // What a thing names is called by its whole name, which begins somewhere.
        let mut names = (n + 1..=run.end.min(n + MOST)).rev();
        let uses = names.find_map(|end| with(n..end, "uses", How::Uses));
        let says = with(run, "says", How::Says).or_else(|| with(n..n + 1, "says", How::Says));
        says.into_iter().chain(uses).collect()
    }
}
