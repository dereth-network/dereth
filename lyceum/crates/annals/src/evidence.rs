//! Where what a world says of a thing is from, in words: the row's own word on it, or its pack's
//! where the row says nothing, or the world on file's where that is what says it.
//!
//! A world's rows give their reasons to whoever keeps its files: *dated: its page names the patch.
//! https://…*. What is read here is how sure that is, the reason, and the pages it names.

use std::collections::HashSet;

use dereth_pack::provenance::{Provenance, Source};
use rayon::prelude::*;

use crate::compile::{Does, NONE};
use crate::draft::View;
use crate::run::Read;
use crate::store::{layer_place, ItemId, NameId, RowId, ValueId};

/// How a world knows that something is of the month it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sure {
    /// A page or a file of the time names it.
    Dated,
    /// Its number is between two whose months are known.
    ByNumber,
    /// It goes with what it is used by or with.
    Guess,
    /// The same, by what is right less often.
    Weak,
}

/// How a reason begins that says how sure it is, which goes without saying then; one that begins as
/// another does is before it.
const BEGINS: [(&str, Sure); 4] = [
    ("inferred, weak", Sure::Weak),
    ("inferred", Sure::Guess),
    ("by id", Sure::ByNumber),
    ("dated", Sure::Dated),
];

/// What a reason says somewhere that is less sure than it begins, or doesn't begin so.
const WITHIN: [(&str, Sure); 7] = [
    ("dated by wcid", Sure::ByNumber),
    ("dated by placement", Sure::ByNumber),
    ("by cell file", Sure::Dated),
    ("dated by", Sure::Dated),
    ("inferred", Sure::Guess),
    ("estimated", Sure::Guess),
    ("reconstructed", Sure::Guess),
];

/// How a reason begins for a value that is only there because there has to be one: nobody knows the
/// real one.
const STAND_IN: &str = "stand-in:";

impl Sure {
    /// In a word or two.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Dated => "documented",
            Self::ByNumber => "by ID",
            Self::Guess => "guess",
            Self::Weak => "weak guess",
        }
    }

    /// What it was called before, which a question may still ask for.
    const fn before(self) -> &'static str {
        match self {
            Self::Dated => "dated",
            Self::ByNumber => "by its number",
            Self::Guess => "a guess",
            Self::Weak => "a weak guess",
        }
    }

    /// What that means, as a sentence.
    #[must_use]
    pub const fn means(self) -> &'static str {
        match self {
            Self::Dated => "A web page or file from that time confirms this month.",
            Self::ByNumber => {
                "Its ID is between two IDs whose months are known. Almost always right."
            }
            Self::Guess => {
                "Guessed from the content that uses it or is placed near it. Usually right, but \
                 worth checking."
            }
            Self::Weak => "There's little evidence for this month. Worth checking.",
        }
    }

    /// Whether someone who knows better could well set it right.
    #[must_use]
    pub const fn is_guess(self) -> bool {
        matches!(self, Self::Guess | Self::Weak)
    }
}

/// Words, and the page they lead to.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Phrase {
    pub text: String,
    pub to: Option<String>,
}

impl Phrase {
    /// Words that lead nowhere.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            to: None,
        }
    }
}

/// Where something a world says is from.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Evidence {
    /// How sure its month is, where the reason says.
    pub sure: Option<Sure>,
    /// The reason; empty where the world gives none.
    pub says: Vec<Phrase>,
    /// Whose copy of the game has it so, or who wrote it.
    pub from: String,
}

impl Evidence {
    /// What `prov` says; `pack`, what its pack is for, stands in for a reason it doesn't give.
    #[must_use]
    pub fn of(prov: &Provenance, pack: &str) -> Self {
        let note = prov.note.as_deref().unwrap_or(pack);
        let (sure, note) = sure_of(note);
        Self {
            sure,
            says: phrases(note),
            from: from(prov),
        }
    }

    /// Whether `word`, in small letters, is anywhere in it.
    fn has(&self, word: &str) -> bool {
        let has = |t: &str| t.to_lowercase().contains(word);
        let sure = self.sure.is_some_and(|s| {
            let mut begins = BEGINS.iter().chain(&WITHIN).filter(|b| b.1 == s);
            let called = [s.word(), s.before()].iter().any(|c| c.contains(word));
            called || begins.any(|b| b.0.contains(word))
        });
        let mut says = self.says.iter();
        let says = says.any(|p| has(&p.text) || p.to.as_deref().is_some_and(has));
        sure || has(&self.from) || says
    }
}

/// How sure `note` says it is, and the rest of it.
fn sure_of(note: &str) -> (Option<Sure>, &str) {
    let note = note.trim();
    let small = note.to_lowercase();
    let within = || WITHIN.iter().find(|w| small.contains(w.0)).map(|w| w.1);
    for (begins, sure) in BEGINS {
        let Some(rest) = note.strip_prefix(begins) else {
            continue;
        };
        if rest.starts_with([':', ';', ',']) {
            return (Some(sure), rest.trim_start_matches([':', ';', ',', ' ']));
        }
    }
    (within(), note)
}

/// What `text` says, each page it names by the page's own name.
fn phrases(text: &str) -> Vec<Phrase> {
    const BEGINS: &str = "https://";
    let mut out: Vec<Phrase> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(BEGINS) {
        out.push(Phrase::plain(&rest[..at]));
        let end = rest[at..].find(char::is_whitespace);
        let page = ends(&rest[at..end.map_or(rest.len(), |e| at + e)]);
        out.push(Phrase {
            text: name_of(page),
            to: Some(page.to_owned()),
        });
        rest = &rest[at + page.len()..];
    }
    out.push(Phrase::plain(rest));
    out.retain(|p| !p.text.is_empty());
    if let Some(first) = out.first_mut().filter(|p| p.to.is_none()) {
        let mut letters = first.text.chars();
        if let Some(c) = letters.next() {
            first.text = c.to_uppercase().chain(letters).collect();
        }
    }
    out
}

/// The page `text` begins with, without what ends the sentence or the brackets it stands in.
fn ends(text: &str) -> &str {
    let mut page = text;
    loop {
        let count = |c| page.matches(c).count();
        match page.chars().last() {
            Some('.' | ',' | ';' | ':' | '"' | '>' | '`' | '\'') => {}
            Some(')') if count(')') > count('(') => {}
            _ => return page,
        }
        page = &page[..page.len() - 1];
    }
}

/// What a page is called, by its address: the last of its way, or whose it is.
fn name_of(page: &str) -> String {
    let way = page.split("://").nth(1).unwrap_or(page);
    let way = way.split(['?', '#']).next().unwrap_or(way);
    let last = way.trim_end_matches('/').rsplit('/').next();
    last.unwrap_or(way).replace('_', " ").replace("%27", "'")
}

/// Whose word `prov` is.
fn from(prov: &Provenance) -> String {
    let some = |all: &[Option<&str>]| all.iter().flatten().copied().collect::<Vec<_>>().join(" ");
    match prov.source {
        Source::Snapshot => some(&[prov.origin.as_deref(), prov.revision.as_deref()]),
        Source::Dat => "The game's DAT files".to_owned(),
        Source::Capture => match prov.confidence {
            Some(c) => format!("Measured in recorded gameplay, {} confidence", c.word()),
            None => "Measured in recorded gameplay".to_owned(),
        },
        Source::Derived => match &prov.rule {
            Some(rule) => format!("Calculated by the rule {rule}"),
            None => "Calculated by a rule".to_owned(),
        },
        Source::Authored => prov.by.clone().unwrap_or_default(),
    }
}

impl View<'_> {
    /// Where the row named `row` is from, or its field `field`.
    #[must_use]
    pub fn evidence(&self, row: RowId, field: Option<NameId>) -> Evidence {
        let (r, _) = self.row(row);
        let layer = &self.annals.layers[usize::from(r.layer)];
        // The base's known world is a pack like others, whose rows say where they are from.
        if let Some(known) = layer.known.as_ref().filter(|_| r.does == Does::Snapshot) {
            return Evidence {
                says: vec![Phrase::plain("From the reference world")],
                from: known.clone(),
                ..Evidence::default()
            };
        }
        self.said_by(r.prov, r.pack, field)
    }

    /// Whether the row named `row` has only a stand-in in its field `field`, by its own word.
    pub(crate) fn is_stand_in(&self, row: RowId, field: NameId) -> bool {
        self.prov_of(self.row(row).0.prov).is_some_and(|p| {
            let of = p.fields.get(self.name(field)).unwrap_or(&p);
            let note = of.note.as_deref().unwrap_or_default();
            note.trim_start().starts_with(STAND_IN)
        })
    }

    /// What a row says itself of where it is from, by its `prov`.
    fn prov_of(&self, prov: u32) -> Option<Provenance> {
        let own = (prov != NONE).then(|| self.value(ValueId(prov)).to_toml())?;
        own.try_into().ok()
    }

    /// What the `prov` of a row of `pack` says of it, or of its field `field`.
    fn said_by(&self, prov: u32, pack: u16, field: Option<NameId>) -> Evidence {
        let pack = self.pack(pack);
        let own = self.prov_of(prov);
        let theirs = pack.prov();
        let about = pack.header.get("description").and_then(|d| d.as_str());
        let pack = theirs.note.as_deref().or(about).unwrap_or_default();
        let prov = own.unwrap_or_else(|| theirs.clone());
        let of_field = field.and_then(|f| prov.fields.get(self.name(f)));
        Evidence::of(of_field.unwrap_or(&prov), pack)
    }

    /// The things of which layer `at` says something with `word` in its reason, or in who it is
    /// from: what a person's changes there say of them among it.
    #[must_use]
    pub(crate) fn because(&self, at: usize, word: &str) -> HashSet<ItemId> {
        let (annals, word, layer) = (self.annals, word.to_lowercase(), layer_place(at));
        let kinds = (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let all: Vec<&[ItemId]> = kinds.map(|k| annals.of_kind(k)).collect();
        // Each thing with a reason of a row there: thousands share one.
        let rows: Vec<(ItemId, (u32, u16))> = all
            .into_par_iter()
            .flat_map(|items| items.par_chunks(4096))
            .flat_map_iter(|items| {
                items.iter().flat_map(|i| {
                    let rows = annals.rows_of(*i).iter();
                    let filed = |does| at == 0 || does != Does::Snapshot;
                    let here = rows.filter(move |r| r.layer == layer && filed(r.does));
                    here.map(|r| (*i, (r.prov, r.pack)))
                })
            })
            .collect();
        let mut reasons: Vec<(u32, u16)> = rows.iter().map(|r| r.1).collect();
        reasons.par_sort_unstable();
        reasons.dedup();
        let says = |r: &(u32, u16)| self.said_by(r.0, r.1, None).has(&word);
        let so: HashSet<(u32, u16)> = reasons.into_par_iter().filter(says).collect();
        let rows = rows.into_iter().filter(|r| so.contains(&r.1));
        let mut out: HashSet<ItemId> = rows.map(|r| r.0).collect();
        let mine: HashSet<ItemId> = self.draft.spots().map(|s| s.item).collect();
        out.extend(mine.into_iter().filter(|i| {
            let why = self.draft.why_any(*i, at);
            why.is_some_and(|w| {
                let r = self.draft.reason(w);
                let mut said = std::iter::once(&r.text).chain(&r.links);
                said.any(|t| t.to_lowercase().contains(&word))
            })
        }));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(note: &str) -> Evidence {
        let prov = Provenance {
            note: Some(note.to_owned()),
            ..Provenance::default()
        };
        Evidence::of(&prov, "what the pack is for")
    }

    /// What a reason says, a page as its name in brackets.
    fn says(e: &Evidence) -> String {
        let says = e.says.iter().map(|p| match p.to {
            Some(_) => format!("[{}]", p.text),
            None => p.text.clone(),
        });
        says.collect()
    }

    #[test]
    fn a_reason_is_how_sure_it_is_what_it_says_and_the_pages_it_names() {
        let e = note("dated: its page names it, and its number agrees. https://a.example/It_(b)");
        assert_eq!(e.sure, Some(Sure::Dated));
        assert_eq!(
            says(&e),
            "Its page names it, and its number agrees. [It (b)]"
        );
        assert_eq!(e.says[1].to.as_deref(), Some("https://a.example/It_(b)"));

        let e = note("dated: named on the patch's page (https://a.example/w/Master_of_Arms).");
        assert_eq!(says(&e), "Named on the patch's page ([Master of Arms]).");
        let e = note("dated by its page, with it: https://a.example/x, and https://b.example/.");
        assert_eq!(e.sure, Some(Sure::Dated));
        assert_eq!(
            says(&e),
            "Dated by its page, with it: [x], and [b.example]."
        );

        assert_eq!(note("inferred, weak: by its room").sure, Some(Sure::Weak));
        assert_eq!(note("inferred: with it").sure, Some(Sure::Guess));
        assert_eq!(note("by id: between two").sure, Some(Sure::ByNumber));
        // A question finds it by what it is called, and by what it was called before.
        for word in ["by id", "number", "between"] {
            assert!(note("by id: between two").has(word), "{word}");
            assert!(!note("dated: the page").has(word), "{word}");
        }
        assert_eq!(note("set again as the skill comes").sure, None);
        assert_eq!(note("datedness").sure, None, "a word that only begins so");
        // Where it says so later on, all of it is told.
        let e = note("dated by wcid, window 3: confidence high");
        assert_eq!(e.sure, Some(Sure::ByNumber));
        assert_eq!(says(&e), "Dated by wcid, window 3: confidence high");
        assert_eq!(note("month inferred from its room").sure, Some(Sure::Guess));
        assert!(note("").says.is_empty());
    }

    #[test]
    fn who_says_so_is_told_by_name_and_the_pack_stands_in_for_a_reason() {
        let read = |t: &str| {
            let prov: Provenance = toml::from_str::<toml::Table>(t).unwrap()["prov"]
                .clone()
                .try_into()
                .unwrap();
            Evidence::of(&prov, "Training weapons.")
        };
        let e = read("prov = { from = \"source\", source = \"Kept\", revision = \"v2\" }");
        assert_eq!(
            (says(&e).as_str(), e.from.as_str()),
            ("Training weapons.", "Kept v2")
        );
        assert!(read("prov = { from = \"authored\", by = \"Someone\" }").has("someone"));
        assert_eq!(
            read("prov = { from = \"dat\", record = 5 }").from,
            "The game's DAT files"
        );
    }
}
