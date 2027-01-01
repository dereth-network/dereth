//! What a person may mean by the part of a question they are typing: the fields there are, the
//! words a field's values are told by, the kinds and the things a term can name. So a question
//! ([`crate::ask`]) is found out by typing it.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

use crate::ask::{after_not, compared, some_words, value, word_end, When, KEYS};
use crate::atlas::{Atlas, Site};
use crate::meaning::fold;
use crate::run::Read;
use crate::schema::Schema;
use crate::store::ItemId;
use crate::tell::{count, number};
use crate::typing::{Around, Counts, Offer};
use crate::words::{Spot, Words};

/// What may stand in the place of a part of a question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// The part, by its bytes: one of these takes its place.
    pub range: Range<usize>,
    /// The likeliest first.
    pub meant: Vec<Meant>,
    /// What is typed there says nothing by itself: whoever goes on means the likeliest.
    pub begun: bool,
}

/// Something a person may mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meant {
    /// What they read.
    pub text: String,
    /// What is typed for it.
    pub plain: String,
    /// A few words on it.
    pub note: String,
    /// The thing it names, when it names one.
    pub item: Option<ItemId>,
}

impl Meant {
    pub(crate) fn new(
        text: impl Into<String>,
        plain: impl Into<String>,
        note: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            plain: plain.into(),
            note: note.into(),
            item: None,
        }
    }

    /// A value, typed as `plain`: with the name of the thing it is, or how many read so.
    pub(crate) fn value(o: &Offer, plain: String, read: &impl Read) -> Self {
        let note = match (o.item, o.many) {
            (Some(i), _) => read.item_name(i).to_owned(),
            (None, Some(n @ 1..)) => number(n as usize),
            (None, _) => String::new(),
        };
        Self {
            item: o.item,
            ..Self::new(&o.text, plain, note)
        }
    }
}

/// A part of a question is offered fields from so many letters on: before, everything is one.
const LETTERS: usize = 2;

/// The world a question is typed for, as it is at a layer.
#[derive(Debug)]
pub struct Asking<'a, R> {
    pub read: &'a R,
    pub words: &'a Words,
    pub at: usize,
    /// At most so many are offered.
    pub most: usize,
    /// How many things have what, where that is counted: the most used comes first.
    pub counts: Option<&'a dyn Counts>,
    /// The places of the layer that have a name, where they are known.
    pub places: Option<&'a Atlas>,
}

impl<R: Read> Asking<'_, R> {
    /// What may be meant by the part of `text` that is typed, when that ends at the byte `to`.
    #[must_use]
    pub fn part(&self, text: &str, to: usize) -> Part {
        let to = (0..=to.min(text.len()))
            .rev()
            .find(|n| text.is_char_boundary(*n));
        let head = &text[..to.unwrap_or(0)];
        let mut from = 0;
        loop {
            let rest = &head[from..];
            let start = head.len() - rest.trim_start().len();
            let term = &head[start..];
            let not = after_not(term).or_else(|| term.strip_prefix('-'));
            let (start, term) = not.map_or((start, term), |t| (head.len() - t.len(), t));
            let (values, typing) = if let Some(key) = keyed(term) {
                let from = key.len() + 1;
                (from, self.value_of_key(&key, &term[from..]))
            } else if let Some((name, _, _, r)) = compared(term, self.schema()) {
                (term.len() - r.len(), self.value_of(name, r))
            } else if let Some(next) = self.next(term) {
                from = start + next;
                continue;
            } else {
                return self.words(start, term);
            };
            match typing {
                Typing::Here(part) => {
                    let by = start + values;
                    let range = by + part.range.start..by + part.range.end;
                    return Part { range, ..part };
                }
                Typing::Past(end) => from = start + values + end,
            }
        }
    }

    fn schema(&self) -> &Schema {
        &self.read.annals().schema
    }

    /// Where the first word of `term` is over, when something after it is asked with a key or a
    /// comparison.
    fn next(&self, term: &str) -> Option<usize> {
        let after = |at: usize| {
            let (_, rest) = value(&term[at..]);
            let rest = rest.trim_start_matches(',').trim_start();
            (!rest.is_empty()).then(|| term.len() - rest.len())
        };
        let mut at = after(0)?;
        let first = at;
        loop {
            let t = &term[at..];
            let t = after_not(t).unwrap_or(t);
            if keyed(t).is_some() || compared(t, self.schema()).is_some() {
                return Some(first);
            }
            at = after(at)?;
        }
    }

    /// The value typed after a comparison of the field called `name`, or where those there end.
    fn value_of(&self, name: &str, text: &str) -> Typing {
        let known = self.schema().values_called(name);
        let is = |t: &str| known.iter().any(|e| e.value(t).is_some());
        let begins = |t: &str| {
            let t = fold(t);
            let all = known.iter().flat_map(|e| e.iter());
            all.map(|(_, _, word)| fold(word))
                .any(|w| w.len() > t.len() && w.starts_with(&t))
        };
        let (range, whole) = match last(text, &is, &begins) {
            Ok(typed) => typed,
            Err(end) => return Typing::Past(end),
        };
        let fields = self.schema().fields_called(name);
        let mut out: Vec<Meant> = Vec::new();
        for (f, path) in fields {
            let spot = Spot {
                path: &path,
                ..Spot::whole(f.kind, &f.name)
            };
            let around = Around {
                row: &|_| None,
                at: self.at,
                counts: self.counts,
                most: self.most,
            };
            for o in (self.words).offers(self.read, spot, whole, around) {
                let one = Meant::value(&o, quoted(&o.text, &is), self.read);
                if !out.iter().any(|m| m.plain == one.plain) {
                    out.push(one);
                }
            }
            if out.len() >= self.most {
                break;
            }
        }
        out.truncate(self.most);
        Typing::Here(Part {
            range,
            meant: out,
            begun: !known.is_empty() && !is(whole),
        })
    }

    /// The value typed after `key:`, or where those there end.
    fn value_of_key(&self, key: &str, text: &str) -> Typing {
        let field = matches!(key, "has" | "no");
        let is = |t: &str| field && self.schema().is_field(t);
        let begins = |t: &str| field && t.contains(' ') && !self.fields(t, true).is_empty();
        let (range, typed) = match last(text, &is, &begins) {
            Ok(typed) => typed,
            Err(end) => return Typing::Past(end),
        };
        let like = |word: &str| fold(word).starts_with(&fold(typed));
        let mut out: Vec<Meant> = match key {
            "kind" => (self.schema().kinds.iter())
                .filter(|k| like(&k.word) || like(&k.name))
                .map(|k| Meant::new(&k.word, &k.name, ""))
                .collect(),
            "is" => (When::ALL.into_iter())
                .filter(|w| like(w.word()) || like(w.key()))
                .map(|w| Meant::new(w.word(), w.word(), about(w)))
                .collect(),
            "has" | "no" if !typed.is_empty() => self
                .fields(typed, true)
                .into_iter()
                .map(|(word, note)| Meant::new(&word, &word, note))
                .collect(),
            "uses" if fold(typed).len() >= LETTERS => self.things(typed),
            "in" => {
                let all = self.places.into_iter();
                let all = all.flat_map(|a| a.like(typed, self.most));
                all.map(|s| Meant::new(s.title(), s.said(), about_place(s)))
                    .collect()
            }
            _ => Vec::new(),
        };
        out.truncate(self.most);
        Typing::Here(Part {
            range,
            meant: out,
            begun: !is(typed),
        })
    }

    /// What the words `term`, which start at `start`, may begin to say.
    fn words(&self, start: usize, term: &str) -> Part {
        let nothing = Part {
            range: start + term.len()..start + term.len(),
            ..Part::default()
        };
        if term.is_empty() {
            let meant = if start == 0 { keys("") } else { Vec::new() };
            return Part { meant, ..nothing };
        }
        if term.contains('"') {
            return nothing;
        }
        // The most of the last words that begin a field's.
        let mut at = 0;
        while at < term.len() {
            let words = &term[at..];
            let mut meant = if at == term.trim_end().rfind(' ').map_or(0, |s| s + 1) {
                keys(words)
            } else {
                Vec::new()
            };
            if fold(words).len() >= LETTERS {
                let fields = self.fields(words, false).into_iter();
                meant.extend(fields.map(|(word, note)| {
                    let plain = format!("{word} = ");
                    Meant::new(word, plain, note)
                }));
            }
            if !meant.is_empty() {
                meant.truncate(self.most);
                let range = start + at..start + term.len();
                return Part {
                    range,
                    meant,
                    begun: false,
                };
            }
            let end = at + word_end(&term[at..]).max(1);
            at = term.len() - term.get(end..).unwrap_or("").trim_start().len();
        }
        nothing
    }

    fn fields(&self, typed: &str, any: bool) -> Vec<(String, String)> {
        let kinds = 0..u8::try_from(self.schema().kinds.len()).unwrap_or(u8::MAX);
        let kinds: Vec<u8> = kinds.collect();
        fields(self.schema(), &kinds, typed, any, self.counts)
    }

    /// The things with a name of their own whose title has `typed` in it, those of the month first.
    fn things(&self, typed: &str) -> Vec<Meant> {
        let kinds = 0..u8::try_from(self.schema().kinds.len()).unwrap_or(u8::MAX);
        let named = kinds.filter(|k| self.schema().names_by(*k).is_some());
        let named: Vec<u8> = named.collect();
        let all = (self.words).find(self.read, &named, typed, self.at, self.most);
        let one = |i: &ItemId| {
            let name = self.read.item_name(*i);
            let title = self.words.title(self.read, *i, self.at);
            Meant {
                item: Some(*i),
                ..Meant::new(title, format!("\"{name}\""), name)
            }
        };
        all.iter().map(one).collect()
    }
}

/// The fields of `kinds` whose words begin with `typed`, then those one of whose words does, each
/// with what has it; `any`, or only those with a value of one word. Those more things have come
/// first, where that is counted.
pub(crate) fn fields(
    schema: &Schema,
    kinds: &[u8],
    typed: &str,
    any: bool,
    counts: Option<&dyn Counts>,
) -> Vec<(String, String)> {
    let typed = fold(typed);
    let mut all: BTreeMap<(bool, String), (Vec<u8>, Option<u32>)> = BTreeMap::new();
    for k in kinds {
        let mut names = schema.fields_of(*k);
        names.retain(|n| !schema.is_noted(n) && !n.ends_with(".Undef"));
        for name in names {
            let word = schema.word_in(*k, &name);
            let first = fold(&word).starts_with(&typed);
            let later = || word.split(' ').any(|w| fold(w).starts_with(&typed));
            if !first && !later() {
                continue;
            }
            let one = || {
                let of = schema.type_of(*k, &name, &[]);
                of.is_some_and(|t| t.each().is_none() && t.parts().next().is_none())
            };
            if any || one() {
                let (kinds, many) = all.entry((!first, word)).or_default();
                if !kinds.contains(k) {
                    kinds.push(*k);
                }
                if let Some(n) = counts.and_then(|c| c.have(*k, &name)) {
                    *many = Some(many.unwrap_or(0) + n);
                }
            }
        }
    }
    type Key = (bool, Reverse<Option<u32>>, bool, usize);
    let mut out: Vec<(Key, String, String)> = all
        .into_iter()
        .map(|((later, word), (kinds, many))| {
            let kind = |k: u8| schema.kinds[usize::from(k)].word.clone();
            let note = match (&kinds[..], many) {
                ([k], Some(n @ 1..)) => count(n as usize, &kind(*k)),
                ([k], _) => kind(*k),
                (_, Some(n @ 1..)) => count(n as usize, "entry"),
                (all, _) => format!("{} kinds", all.len()),
            };
            // What the things others are one of have is asked for the most.
            let main = schema.classes().is_some_and(|c| kinds.contains(&c));
            ((later, Reverse(many), !main, word.len()), word, note)
        })
        .collect();
    out.sort();
    out.into_iter()
        .map(|(_, word, note)| (word, note))
        .collect()
}

/// Whether a value is typed at the end of a text, or something else is by now.
enum Typing {
    /// The value there, by its bytes, and what may be meant by it.
    Here(Part),
    /// The values are over here.
    Past(usize),
}

/// The word of `term` a key is, where a colon stands behind it.
fn keyed(term: &str) -> Option<String> {
    let end = word_end(term);
    let key = term[..end].to_lowercase();
    (term[end..].starts_with(':') && KEYS.contains(&key.as_str())).then_some(key)
}

/// The last of the values `text` starts with, when the text ends in it: its bytes, and it without
/// its quotes; else where they end. `is` knows values of several words, and `begins` says whether
/// a text is the beginning of one.
fn last<'t>(
    text: &'t str,
    is: &dyn Fn(&str) -> bool,
    begins: &dyn Fn(&str) -> bool,
) -> Result<(Range<usize>, &'t str), usize> {
    let mut rest = text;
    loop {
        let from = rest.trim_start();
        let start = text.len() - from.len();
        let whole = start..text.len();
        if from.is_empty() || (!from.starts_with('"') && !from.contains(',') && begins(from)) {
            return Ok((whole, from));
        }
        let (v, r) = some_words(from, is).unwrap_or_else(|| value(from));
        if let Some(r) = r.trim_start().strip_prefix(',').filter(|_| !v.is_empty()) {
            rest = r;
            continue;
        }
        if r.is_empty() {
            let bare = from.strip_prefix('"').unwrap_or(from);
            return Ok((whole, bare.strip_suffix('"').unwrap_or(bare)));
        }
        return Err(text.len() - r.len());
    }
}

/// The keys `typed` begins.
fn keys(typed: &str) -> Vec<Meant> {
    let typed = typed.trim().to_lowercase();
    let is = |key: &&(&str, &str)| key.0.starts_with(&typed);
    const ALL: [(&str, &str); 8] = [
        ("kind:", "kind of content"),
        ("is:", "status this month"),
        ("uses:", "uses or mentions this"),
        ("says:", "text contains this"),
        ("why:", "reason contains this"),
        ("has:", "has this field"),
        ("no:", "doesn't have this field"),
        ("in:", "placed in this location or landblock"),
    ];
    let all = ALL.iter().filter(is);
    all.map(|(key, note)| Meant::new(*key, *key, *note))
        .collect()
}

/// Where a place is, in a few words.
fn about_place(site: &Site) -> String {
    let sort = if site.is_inside() { "inside " } else { "" };
    format!("{sort}{:04X}", site.block())
}

/// What `when` asks for, in a few words.
const fn about(when: When) -> &'static str {
    match when {
        When::New => "added this month",
        When::Changed => "changed this month",
        When::Out => "removed this month",
        When::Earlier => "unchanged this month",
        When::Later => "added in a later month",
        When::Gone => "removed in an earlier month",
        When::Mine => "changed by you",
    }
}

/// `text` as a value of a question; `is` knows those of several words that need no quotes.
pub(crate) fn quoted(text: &str, is: &dyn Fn(&str) -> bool) -> String {
    let odd = |c: char| ",\"=!<>~:".contains(c);
    let bare = !text.starts_with('-') && !text.contains(odd);
    if bare && (is(text) || !text.contains(char::is_whitespace)) {
        return text.to_owned();
    }
    format!("\"{}\"", text.replace('"', ""))
}
