//! A question asked of the world as it stands at a layer, in one line of text. The search box, a
//! rule and the command line all ask it the same way.
//!
//! ```text
//! lost light                       words of a thing's title, or its number
//! weenie 273                       a thing by its own name
//! kind:spell,weenie                what it is
//! is:new,changed                   how it stands to the layer: new, changed, out, earlier, later,
//!                                  gone, mine
//! Weapon skill = Axe, Sword        a field: = != < <= > >= ~ (like, with *); a list is any of them
//! Level = 100..150                 a number between two
//! skill.Sword.init_level > 200     a part of a field; of a list, any entry's
//! name:light  level:50             the same as `Name ~ "*light*"`, and as `Level = 50`
//! has:Damage  no:Icon              whether it has the field, or any of a table
//! uses:Axe  uses:"spell 2059"      what names a thing, or says a value
//! says:"old friend"                text anywhere in it
//! why:guess                        the reason given for what the layer says of it
//! in:A9B4                          the landblock it stands in
//! in:"Glenden Wood"                the place it stands in, by its name in that month
//! -name~"*(broken)*"  not broken   not
//! ```
//!
//! What a question asks is all so at once: an *and* between two parts says nothing more.
//!
//! A field is named by its words, its whole name or its last part, and a value by its word or its
//! number, all without regard to case and spaces. Words before a comparison are the field's as far
//! as they name one: `lost Weapon skill = Axe` is what is called *lost* and whose *Weapon Skill* is
//! *Axe*. Asked nothing of when, a question is about the things the world has at the layer. Asked
//! nothing of a kind, it is about every kind; but words are looked for among the things that have
//! names of their own, not among the thousands of places where such a thing stands.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::meaning::spaced;
use crate::schema::Schema;
use crate::timeline::Seen;

/// A question.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub terms: Vec<Term>,
}

/// One thing that must be so (`not`: that must not be).
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub not: bool,
    pub is: Is,
}

/// What can be asked of a thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Is {
    /// Its title has this in it, or it is its number, or its own name (`weenie 273`).
    Called(String),
    /// It is of one of these kinds, by their places in the schema.
    Kind(BTreeSet<u8>),
    /// It stands so to the layer.
    When(BTreeSet<When>),
    /// A field of it compares so to any of these.
    Field(String, Op, Vec<Operand>),
    /// It has the field.
    Has(String),
    /// It names the thing called so, or says the value called so.
    Uses(String),
    /// Text anywhere in it has this in it.
    Says(String),
    /// The reason given for what the layer says of it, or who that is from, has this in it.
    Why(String),
    /// It stands in one of these parts of the land.
    In(BTreeSet<Land>),
}

/// A part of the land, as a question names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Land {
    Block(u16),
    /// The place called so in the month ([`crate::Atlas`]).
    Place(String),
}

impl std::fmt::Display for Land {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Block(b) => write!(f, "{b:04X}"),
            Self::Place(name) => f.write_str(name),
        }
    }
}

/// How a thing stands to the layer it is seen from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum When {
    New,
    Changed,
    /// Taken out at the layer.
    Out,
    Earlier,
    Later,
    Gone,
    /// The draft changes it, at any layer.
    Mine,
}

impl When {
    pub const ALL: [Self; 7] = [
        Self::New,
        Self::Changed,
        Self::Out,
        Self::Earlier,
        Self::Later,
        Self::Gone,
        Self::Mine,
    ];

    /// How a question says it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Changed => "changed",
            Self::Out => "out",
            Self::Earlier => "earlier",
            Self::Later => "later",
            Self::Gone => "gone",
            Self::Mine => "mine",
        }
    }

    /// The one a thing seen so is.
    #[must_use]
    pub const fn of(seen: Seen) -> Option<Self> {
        match seen {
            Seen::New => Some(Self::New),
            Seen::Changed => Some(Self::Changed),
            Seen::Removed => Some(Self::Out),
            Seen::Earlier(_) => Some(Self::Earlier),
            Seen::Later(_) => Some(Self::Later),
            Seen::Gone(_) => Some(Self::Gone),
            Seen::Never => None,
        }
    }
}

/// How a field is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Is,
    IsNot,
    Below,
    AtMost,
    Above,
    AtLeast,
    Like,
    Unlike,
}

impl Op {
    /// The operators as text, a longer one before what it starts with.
    const WORDS: [(&'static str, Self); 8] = [
        ("!=", Self::IsNot),
        ("!~", Self::Unlike),
        ("<=", Self::AtMost),
        (">=", Self::AtLeast),
        ("=", Self::Is),
        ("~", Self::Like),
        ("<", Self::Below),
        (">", Self::Above),
    ];

    #[must_use]
    pub fn word(self) -> &'static str {
        Self::WORDS
            .iter()
            .find(|(_, o)| *o == self)
            .map_or("", |w| w.0)
    }

    /// How a person says it.
    const fn said(self) -> &'static str {
        match self {
            Self::Is => "is",
            Self::IsNot => "is not",
            Self::Below => "is below",
            Self::AtMost => "is at most",
            Self::Above => "is above",
            Self::AtLeast => "is at least",
            Self::Like => "is like",
            Self::Unlike => "is not like",
        }
    }
}

/// What a field is compared with.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    /// A number, a word, a title: as written.
    One(String),
    /// Between two numbers, both in it.
    Between(f64, f64),
}

/// A number as a person writes it, in tens or (`0x`) in sixteens.
#[must_use]
pub fn number(text: &str) -> Option<f64> {
    if let Some(i) = whole(text) {
        #[allow(clippy::cast_precision_loss)] // compared with fields, which are as loose
        return Some(i as f64);
    }
    text.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// A whole number as a person writes it, in tens or (`0x`) in sixteens.
#[must_use]
pub fn whole(text: &str) -> Option<i64> {
    let (minus, t) = text.strip_prefix('-').map_or((false, text), |t| (true, t));
    let i = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        Some(h) => i64::from_str_radix(h, 16).ok()?,
        None => t.parse().ok()?,
    };
    Some(if minus { -i } else { i })
}

/// Yes or no as a person writes it.
#[must_use]
pub fn yes(text: &str) -> Option<bool> {
    let is = |all: [&str; 2]| all.iter().any(|w| w.eq_ignore_ascii_case(text));
    if is(["yes", "true"]) {
        return Some(true);
    }
    is(["no", "false"]).then_some(false)
}

/// The words a term is asked with before a colon.
pub(crate) const KEYS: [&str; 8] = ["kind", "is", "has", "no", "uses", "says", "why", "in"];
/// What stands between a field and its value where a person writes them as one word.
const COLON: &str = ":";
/// How many words a field or a value may be of.
const MOST: usize = 8;

impl Ask {
    /// The question `text` asks.
    ///
    /// # Errors
    /// A kind or a word of when there is none of, a value a field never has, or a comparison with
    /// nothing, as a sentence.
    pub fn read(text: &str, schema: &Schema) -> Result<Self, String> {
        let terms = Self::parts(text, schema)?.into_iter().map(|p| p.0);
        Ok(Self {
            terms: terms.collect(),
        })
    }

    /// The terms of the question `text`, each with where it stands in it.
    ///
    /// # Errors
    /// As [`Ask::read`].
    pub fn parts(text: &str, schema: &Schema) -> Result<Vec<(Term, Range<usize>)>, String> {
        let mut out = Vec::new();
        let mut rest = text.trim_start();
        while !rest.is_empty() {
            if !out.is_empty() {
                if let Some(r) = after_word(rest, "and") {
                    rest = r;
                    continue;
                }
                if after_word(rest, "or").is_some() {
                    return Err(OR.to_owned());
                }
            }
            let (not, r) = after_not(rest).map_or((false, rest), |r| (true, r));
            // `no:x` is not having it.
            let no = r.get(..3).is_some_and(|k| k.eq_ignore_ascii_case("no:"));
            let (is, r) = term(r, schema)?;
            let term = Term {
                not: not != (no && matches!(is, Is::Has(_))),
                is,
            };
            out.push((term, text.len() - rest.len()..text.len() - r.len()));
            rest = r.trim_start();
        }
        Ok(out)
    }

    /// The question `text`, asked of the things that stand to the layer in one of these ways and
    /// not in the ways it says itself; of none, whatever it says of when is left out. `None` when
    /// it is no question.
    #[must_use]
    pub fn with_when(text: &str, schema: &Schema, when: &[When]) -> Option<String> {
        let mut out = Vec::new();
        if !when.is_empty() {
            let words: Vec<&str> = when.iter().map(|w| w.word()).collect();
            out.push(format!("is:{}", words.join(",")));
        }
        for (term, at) in Self::parts(text, schema).ok()? {
            if !matches!(term.is, Is::When(_)) {
                out.push(text[at].to_owned());
            }
        }
        Some(out.join(" "))
    }

    /// The kinds a thing must be of; `None` when the question doesn't say.
    #[must_use]
    pub fn kinds(&self) -> Option<BTreeSet<u8>> {
        let mut said: Option<BTreeSet<u8>> = None;
        for t in self.terms.iter().filter(|t| !t.not) {
            if let Is::Kind(k) = &t.is {
                said = Some(match said {
                    Some(s) => s.intersection(k).copied().collect(),
                    None => k.clone(),
                });
            }
        }
        said
    }

    /// The fields it asks of, as they were written.
    pub fn fields(&self) -> impl Iterator<Item = &str> {
        self.terms.iter().filter_map(|t| match &t.is {
            Is::Field(f, ..) | Is::Has(f) => Some(f.as_str()),
            _ => None,
        })
    }

    /// Whether a thing that stands to the layer as `seen`, the draft's or not, is one the question
    /// is about, as far as it says when.
    #[must_use]
    pub fn when(&self, seen: Seen, mine: bool) -> bool {
        let mut said = false;
        let all = self.terms.iter().all(|t| match &t.is {
            Is::When(w) => {
                said |= !t.not;
                let is = When::of(seen).is_some_and(|s| w.contains(&s))
                    || (mine && w.contains(&When::Mine));
                is != t.not
            }
            _ => true,
        });
        all && (said || matches!(seen, Seen::New | Seen::Changed | Seen::Earlier(_)))
    }
}

impl Term {
    /// The term as a person reads it: `Weapon Skill is Axe or Sword`.
    #[must_use]
    pub fn said(&self, schema: &Schema) -> String {
        let any = |all: &mut dyn Iterator<Item = String>| all.collect::<Vec<_>>().join(" or ");
        let not = |text: String| {
            if self.not {
                format!("not {text}")
            } else {
                text
            }
        };
        match &self.is {
            Is::Called(w) => not(format!("“{w}”")),
            Is::Kind(all) => not(any(&mut all.iter().filter_map(|k| {
                Some(schema.kinds.get(usize::from(*k))?.name.replace('_', " "))
            }))),
            Is::When(all) => not(any(&mut all.iter().map(|w| w.word().to_owned()))),
            Is::Field(f, op, all) => {
                let values = schema.values_called(f);
                let word = |o: &Operand| match o {
                    Operand::One(t) => {
                        match values.iter().find_map(|e| Some(e.word(e.value(t)?))) {
                            Some(w) if !matches!(op, Op::Like | Op::Unlike) => w,
                            _ => t.clone(),
                        }
                    }
                    Operand::Between(a, b) => format!("{a} to {b}"),
                };
                let said = format!(
                    "{} {} {}",
                    schema.called(f),
                    op.said(),
                    any(&mut all.iter().map(word))
                );
                not(said)
            }
            Is::Has(f) if self.not => format!("has no {}", schema.called(f)),
            Is::Has(f) => format!("has {}", schema.called(f)),
            Is::Uses(what) => not(format!("uses {what}")),
            Is::Says(what) => not(format!("says “{what}”")),
            Is::Why(what) => not(format!("is there for “{what}”")),
            Is::In(all) => not(format!("in {}", any(&mut all.iter().map(Land::to_string)))),
        }
    }
}

/// What is said of a question with *or* in it.
const OR: &str = "“or” is said by a comma between values, as in  Weapon skill = Axe, Sword; \
                  a name with it stands in quotes";

/// What stands after the word `word`, when `text` begins with it and goes on.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let begins = text.get(..word.len())?.eq_ignore_ascii_case(word);
    let rest = &text[word.len()..];
    let next = rest.trim_start();
    (begins && next.len() < rest.len() && !next.is_empty()).then_some(next)
}

/// What `text` says *not* of, when it begins so: with the word, or with a sign right before it.
pub(crate) fn after_not(text: &str) -> Option<&str> {
    match text.strip_prefix('-') {
        Some(r) => (!r.is_empty() && !r.starts_with(char::is_whitespace)).then_some(r),
        None => after_word(text, "not"),
    }
}

/// The term `text` starts with, and the rest of it.
fn term<'a>(text: &'a str, schema: &Schema) -> Result<(Is, &'a str), String> {
    let end = word_end(text);
    if let Some(r) = text[end..].strip_prefix(':') {
        let key = text[..end].to_lowercase();
        if KEYS.contains(&key.as_str()) {
            return keyed(&key, r, schema);
        }
    }
    if let Some((name, w, op, r)) = compared(text, schema) {
        let known = schema.values_called(name);
        let (all, r) = values(r, &|t| known.iter().any(|e| e.value(t).is_some()));
        if all.is_empty() {
            return Err(format!("{name} {w} what?"));
        }
        if w == COLON && schema.is_text(name) {
            let has = |t: String| if t.contains('*') { t } else { format!("*{t}*") };
            let all = all.into_iter().map(|t| Operand::One(has(t))).collect();
            return Ok((Is::Field(name.to_owned(), Op::Like, all), r));
        }
        let all: Vec<Operand> = all.into_iter().map(operand).collect();
        if matches!(op, Op::Is | Op::IsNot) && schema.has_only_words(name) {
            // One that no value of the field is called is a slip, and would find nothing.
            let strange = all.iter().find_map(|o| match o {
                Operand::One(t) if !known.iter().any(|e| e.value(t).is_some()) => Some(t),
                _ => None,
            });
            if let Some(t) = strange {
                // Of several enums, one that has a word like it.
                let of = known.iter().find(|e| !e.near(t).is_empty());
                let of = of.or(known.first());
                let field = schema.called(name);
                return Err(of.map_or_else(String::new, |e| e.never(&field, t)));
            }
        }
        return Ok((Is::Field(name.to_owned(), op, all), r));
    }
    if text.starts_with('"') {
        let (word, rest) = value(text);
        return Ok((Is::Called(word), rest));
    }
    // A plain word, with whatever stands in it; or the two of a thing's own name.
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let next = rest.trim_start();
    let of = |k: &crate::schema::Kind| {
        let first = k.item.split(' ').next();
        first.is_some_and(|f| f.eq_ignore_ascii_case(word))
    };
    if next.starts_with(|c: char| c.is_ascii_digit()) && schema.kinds.iter().any(of) {
        let end = next.find(char::is_whitespace).unwrap_or(next.len());
        return Ok((Is::Called(format!("{word} {}", &next[..end])), &next[end..]));
    }
    Ok((Is::Called(word.to_owned()), rest))
}

/// Where the word `text` starts with ends: at a space or a mark a question is written with.
pub(crate) fn word_end(text: &str) -> usize {
    text.find(|c: char| c.is_whitespace() || ":=!<>~\"".contains(c))
        .unwrap_or(text.len())
}

/// The field `text` starts with, the comparison after it, and the rest: the words up to a
/// comparison when they name a field, or the one word right before it whatever it is.
pub(crate) fn compared<'a>(
    text: &'a str,
    schema: &Schema,
) -> Option<(&'a str, &'static str, Op, &'a str)> {
    let compares = |at: usize| {
        let r = &text[at..];
        let (w, op) = Op::WORDS.iter().find(|(w, _)| r.starts_with(w))?;
        Some((*w, *op, &r[w.len()..]))
    };
    let space = |at: usize| at + text[at..].len() - text[at..].trim_start().len();
    if let Some(t) = text.strip_prefix('"') {
        // A field's name in quotes.
        let (name, _) = t.split_once('"')?;
        let (w, op, r) = compares(space(name.len() + 2))?;
        return Some((name, w, op, r));
    }
    let mut at = 0;
    for n in 0..MOST {
        let end = at + word_end(&text[at..]);
        if end == at || (n > 0 && after_not(&text[at..]).is_some()) {
            return None;
        }
        let next = space(end);
        if let Some((w, op, r)) = compares(next) {
            let name = &text[..end];
            return (n == 0 || schema.is_field(name)).then_some((name, w, op, r));
        }
        let colon = text[end..].strip_prefix(COLON);
        let colon = colon.filter(|r| !r.is_empty() && !r.starts_with(char::is_whitespace));
        if let Some(r) = colon {
            let name = &text[..end];
            return schema.is_field(name).then_some((name, COLON, Op::Is, r));
        }
        // An entry of a table, as it is told: *Skill: Run*.
        let table = || schema.fields_called(&text[..end]).iter().any(|f| f.0.table);
        if text[end..].starts_with(": ") && table() {
            at = space(end + 1);
            continue;
        }
        if next == end || next == text.len() {
            return None;
        }
        at = next;
    }
    None
}

/// The term `key:` and what `text` starts with, and the rest of it.
fn keyed<'a>(key: &str, text: &'a str, schema: &Schema) -> Result<(Is, &'a str), String> {
    let is_field = |t: &str| schema.is_field(t);
    let has = matches!(key, "has" | "no");
    let (all, rest) = values(text, if has { &is_field } else { &|_| false });
    let Some(first) = all.first() else {
        return Err(format!("{key}: what?"));
    };
    let one = || match all.len() {
        1 => Ok(first.clone()),
        _ => Err(format!("{key}: one at a time")),
    };
    let is = match key {
        "kind" => all
            .iter()
            .map(|k| {
                schema
                    .kind_said(k)
                    .ok_or_else(|| format!("there is no kind of thing called {k}"))
            })
            .collect::<Result<_, _>>()
            .map(Is::Kind)?,
        "is" => all
            .iter()
            .map(|w| {
                let is = |o: &When| o.word() == w.to_lowercase();
                When::ALL.into_iter().find(is).ok_or_else(|| {
                    let words: Vec<&str> = When::ALL.iter().map(|w| w.word()).collect();
                    format!("is:{w} means nothing; say one of {}", words.join(", "))
                })
            })
            .collect::<Result<_, _>>()
            .map(Is::When)?,
        "uses" => Is::Uses(one()?),
        "says" => Is::Says(one()?),
        "why" => Is::Why(one()?),
        "in" => all
            .iter()
            .map(|b| {
                land(b).ok_or_else(|| {
                    format!("in:{b} is no landblock; one is written in four digits, as in:A9B4")
                })
            })
            .collect::<Result<_, _>>()
            .map(Is::In)?,
        _ => Is::Has(one()?),
    };
    Ok((is, rest))
}

/// The part of the land a person means: a landblock by its number, or a place by its name. What is
/// written like a number is one.
fn land(text: &str) -> Option<Land> {
    let bare = text.strip_prefix("0x").unwrap_or(text);
    let digits = bare.chars().all(|c| c.is_ascii_hexdigit());
    let is_number = digits && bare.contains(|c: char| c.is_ascii_digit());
    match landblock(text) {
        Some(block) => Some(Land::Block(block)),
        None => (!is_number).then(|| Land::Place(text.to_owned())),
    }
}

/// The landblock a person writes as `A9B4`, or as a cell in it, `0xA9B40123`.
fn landblock(text: &str) -> Option<u16> {
    let t = text.strip_prefix("0x").unwrap_or(text);
    let block = match t.len() {
        4 => t,
        8 => t.get(..4)?,
        _ => return None,
    };
    u16::from_str_radix(block, 16).ok()
}

/// The values, commas between them, `text` starts with, and the rest of it: each in quotes, or as
/// many words as `is` takes together, or one.
fn values<'a>(text: &'a str, is: &dyn Fn(&str) -> bool) -> (Vec<String>, &'a str) {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        let from = rest.trim_start();
        let (v, r) = some_words(from, is).unwrap_or_else(|| value(from));
        if v.is_empty() && r.len() == from.len() {
            return (out, rest);
        }
        out.push(v);
        rest = r;
        match rest.trim_start().strip_prefix(',') {
            Some(r) => rest = r,
            None => return (out, rest),
        }
    }
}

/// The most words `text` starts with that `is` takes together, when that is more than one.
pub(crate) fn some_words<'a>(
    text: &'a str,
    is: &dyn Fn(&str) -> bool,
) -> Option<(String, &'a str)> {
    if text.starts_with('"') {
        return None;
    }
    let line = &text[..text.find([',', '"']).unwrap_or(text.len())];
    let mut ends = Vec::new();
    let mut at = 0;
    while ends.len() < MOST && at < line.len() {
        let end = at
            + line[at..]
                .find(char::is_whitespace)
                .unwrap_or(line.len() - at);
        ends.push(end);
        at = end + line[end..].len() - line[end..].trim_start().len();
    }
    let end = ends.into_iter().skip(1).rev().find(|e| is(&line[..*e]))?;
    Some((line[..end].to_owned(), &text[end..]))
}

/// The value `text` starts with, in quotes or to the next space or comma, and the rest.
pub(crate) fn value(text: &str) -> (String, &str) {
    if let Some(t) = text.strip_prefix('"') {
        let (word, rest) = t.split_once('"').unwrap_or((t, ""));
        return (word.to_owned(), rest);
    }
    let end = text
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(text.len());
    (text[..end].to_owned(), &text[end..])
}

fn operand(text: String) -> Operand {
    if let Some((a, b)) = text.split_once("..") {
        if let (Some(a), Some(b)) = (number(a), number(b)) {
            return Operand::Between(a, b);
        }
    }
    Operand::One(text)
}

/// What a person calls the field `name`, by its last part: `Weapon Skill` of `int.WeaponSkill`,
/// `Create list` of `create_list`.
#[must_use]
pub fn field_word(name: &str) -> String {
    let last = name.rsplit('.').next().unwrap_or(name);
    let mut out = spaced(last);
    if let Some(first) = out.get(..1) {
        let first = first.to_uppercase();
        out.replace_range(..1, &first);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Schema {
        Schema::of_text(
            r#"{
            "rows": {
                "weenie": {"item": "weenie {class}", "file": "w/{class}.toml", "key": ["class"],
                    "fields": { "class": "int" },
                    "maps": { "int": { "key": { "property": "int" }, "value": "int" },
                              "skill": { "key": { "name": "Skill" }, "fields": { "level": "int" } } },
                    "lists": { "create_list": { "fields": { "class": "int" } } } },
                "spell": {"item": "spell {id}", "file": "s/{id}.toml", "key": ["id"],
                    "fields": { "id": "int", "name": "text" } }
            },
            "properties": { "int": { "1": "ItemType", "25": "Level", "48": "WeaponSkill", "19": "Value" } },
            "enums": { "Skill": { "1": "Axe", "44": "HeavyWeapons", "45": "LightWeapons" },
                       "ItemType": { "1": "MeleeWeapon", "2": "Armor" } },
            "flags": ["ItemType"],
            "meanings": { "weenie": [
                { "path": "int.WeaponSkill", "enum": "Skill" },
                { "path": "int.ItemType", "enum": "ItemType" },
                { "path": "create_list[].class", "names": ["weenie {value}"] }
            ] }
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn a_kind_has_its_own_fields_its_lists_and_one_for_each_word_of_a_table() {
        let s = schema();
        let of = |kind| {
            let mut all = s.fields_of(s.kind(kind).unwrap());
            all.sort();
            all
        };
        let of_int = ["int.ItemType", "int.Level", "int.Value", "int.WeaponSkill"];
        let skills = ["skill.Axe", "skill.HeavyWeapons", "skill.LightWeapons"];
        let own = ["class", "create_list"];
        assert_eq!(of("weenie"), [&own[..], &of_int, &skills].concat());
        assert_eq!(of("spell"), ["id", "name"]);
        assert_eq!(s.fields_of(9), [""; 0]);
    }

    #[test]
    fn a_field_with_a_short_name_is_called_and_asked_for_by_a_plain_one() {
        let s = Schema::of_text(
            r#"{
            "rows": {
                "weenie": {"item": "weenie {class}", "file": "w/{class}.toml", "key": ["class"],
                    "fields": { "class": "int", "wcid": "int" },
                    "maps": { "skill": { "key": { "name": "Skill" },
                        "value": { "fields": { "init_level": "int", "pp": "int" } } },
                      "vital": { "key": { "name": "Vital" },
                        "value": { "fields": { "cp_spent": "int" } } } } }
            },
            "enums": { "Skill": { "1": "Axe" }, "Vital": { "1": "Health" } },
            "called": { "init_level": "level", "wcid": "weenie", "pp": "experience spent",
                "cp_spent": "experience spent" }
        }"#,
        )
        .unwrap();
        for (said, called) in [
            ("skill.Axe.init_level", "Level"),
            ("skill.Axe.level", "Level"),
            ("wcid", "Weenie"),
            ("skill.Axe.pp", "Experience spent"),
            ("class", "Class"),
        ] {
            assert_eq!(s.called(said), called, "{said}");
        }
        // One word may be two fields' in two tables: each is asked for in its own.
        for (said, whole, rest) in [
            ("skill.Axe.level", "skill.Axe", "initlevel"),
            ("Axe level", "skill.Axe", "initlevel"),
            ("skill.Axe.experience spent", "skill.Axe", "pp"),
            ("vital.Health.experience spent", "vital.Health", "cpspent"),
        ] {
            let found = s.fields_called(said);
            let found: Vec<_> = (found.iter())
                .map(|(f, p)| (&*f.name, p.join(".")))
                .collect();
            assert_eq!(found, [(whole, rest.to_owned())], "{said}");
        }
        let one = s.fields_called("weenie");
        assert_eq!(one[0].0.name, "wcid");
    }

    fn read(text: &str) -> Vec<Term> {
        Ask::read(text, &schema())
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .terms
    }

    fn term(is: Is) -> Term {
        Term { not: false, is }
    }

    fn called(w: &str) -> Term {
        term(Is::Called(w.to_owned()))
    }

    fn field(f: &str, op: Op, all: &[&str]) -> Term {
        let all = all.iter().map(|v| Operand::One((*v).to_owned())).collect();
        term(Is::Field(f.to_owned(), op, all))
    }

    #[test]
    fn a_question_reads_as_its_words_and_fields() {
        assert_eq!(read("lost  light"), [called("lost"), called("light")]);
        assert_eq!(read("\"lost light\""), [called("lost light")]);
        assert_eq!(read("  "), []);
        assert_eq!(
            read("old Weenie 273 weenie 5b 7 weenie"),
            [
                called("old"),
                called("Weenie 273"),
                called("weenie 5b"),
                called("7"),
                called("weenie")
            ]
        );
        assert_eq!(
            read("name = Bow, \"Thrown Weapons\" sword"),
            [
                field("name", Op::Is, &["Bow", "Thrown Weapons"]),
                called("sword")
            ]
        );
        assert_eq!(read("Level>=100"), [field("Level", Op::AtLeast, &["100"])]);
        assert_eq!(read("Level > -5"), [field("Level", Op::Above, &["-5"])]);
        assert_eq!(
            read("Level = 1..0x10"),
            [term(Is::Field(
                "Level".into(),
                Op::Is,
                vec![Operand::Between(1.0, 16.0)]
            ))]
        );
        assert_eq!(
            read("kind:spell -is:new,out"),
            [
                term(Is::Kind([0].into())),
                Term {
                    not: true,
                    is: Is::When([When::New, When::Out].into())
                }
            ]
        );
        // A name with a mark in it, and a dash alone, are words.
        assert_eq!(read("Ale: - "), [called("Ale:"), called("-")]);
        let has = |not| Term {
            not,
            is: Is::Has("Icon".into()),
        };
        assert_eq!(
            read("has:Icon -has:Icon no:Icon -no:Icon"),
            [has(false), has(true), has(true), has(false)]
        );
        assert_eq!(
            read("uses:\"spell 12\" says:friend in:A9B4,0x01020003"),
            [
                term(Is::Uses("spell 12".into())),
                term(Is::Says("friend".into())),
                term(Is::In([0xA9B4, 0x0102].map(Land::Block).into())),
            ]
        );
        let place = |name: &str| Land::Place(name.to_owned());
        assert_eq!(
            read("in:\"Glenden Wood\",0007 in:Face"),
            [
                term(Is::In([Land::Block(7), place("Glenden Wood")].into())),
                term(Is::In([Land::Block(0xFACE)].into())),
            ]
        );
        for (bad, why) in [
            ("kind:sword", "called sword"),
            ("is:old", "one of new"),
            ("Level >", "what?"),
            ("has:", "what?"),
            ("in:12", "no landblock"),
            ("in:A9B4000", "no landblock"),
            ("uses:Axe,Bow", "one at a time"),
        ] {
            let e = Ask::read(bad, &schema()).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn a_field_and_its_values_are_said_in_words() {
        let axe = |f: &str| field(f, Op::Is, &["axe"]);
        assert_eq!(read("Weapon skill = axe"), [axe("Weapon skill")]);
        assert_eq!(read("weapon  SKILL=axe"), [axe("weapon  SKILL")]);
        assert_eq!(read("\"weapon skill\" = axe"), [axe("weapon skill")]);
        assert_eq!(read("int.WeaponSkill = axe"), [axe("int.WeaponSkill")]);
        // As other searches have it, in one word; one of a text is had in it.
        assert_eq!(read("weapon skill:axe"), [axe("weapon skill")]);
        assert_eq!(
            read("name:bow,\"long sword\",*x Bow:short Ale: old:new"),
            [
                field("name", Op::Like, &["*bow*", "*long sword*", "*x"]),
                called("Bow:short"),
                called("Ale:"),
                called("old:new")
            ]
        );
        // As many words as name a field are the field's, and as many as name a value the value's.
        assert_eq!(
            read("lost weapon skill = heavy weapons, axe light Level > 5 sword"),
            [
                called("lost"),
                field("weapon skill", Op::Is, &["heavy weapons", "axe"]),
                called("light"),
                field("Level", Op::Above, &["5"]),
                called("sword")
            ]
        );
        assert_eq!(
            read("sword level > 5"),
            [called("sword"), field("level", Op::Above, &["5"])]
        );
        // Not across a word that says not.
        let mut not = field("skill", Op::Is, &["axe"]);
        not.not = true;
        assert_eq!(read("weapon -skill = axe"), [called("weapon"), not]);
        let mut not = axe("weapon skill");
        not.not = true;
        assert_eq!(read("-weapon skill = axe"), [not]);
        // In words; an *and* says nothing more, and neither is one where nothing follows.
        assert_eq!(read("not weapon skill = axe"), read("-weapon skill = axe"));
        assert_eq!(read("bow Not (broken)"), read("bow -(broken)"));
        assert_eq!(read("weapon not skill = axe"), read("weapon -skill = axe"));
        assert_eq!(read("bow and Level > 5"), read("bow Level > 5"));
        assert_eq!(read("bow and not Level > 5"), read("bow -Level > 5"));
        assert_eq!(
            read("weapon skill = axe and bow"),
            read("weapon skill = axe bow")
        );
        assert_eq!(read("and not"), [called("and"), called("not")]);
        assert_eq!(
            read("nothing android bow or"),
            read("\"nothing\" \"android\" bow \"or\"")
        );
        let or = Ask::read("bow or axe", &schema()).unwrap_err();
        assert!(or.contains("by a comma"), "{or}");
        assert_eq!(read("\"bow or axe\""), [called("bow or axe")]);
        let has = |f: &str| term(Is::Has(f.to_owned()));
        assert_eq!(
            read("has:weapon skill has:create list bow has:skill"),
            [
                has("weapon skill"),
                has("create list"),
                called("bow"),
                has("skill")
            ]
        );
        assert_eq!(read("kind:Weenies,spells"), [term(Is::Kind([0, 1].into()))]);
        // Flags together, between quotes.
        assert_eq!(
            read("item type = \"armor, melee weapon\""),
            [field("item type", Op::Is, &["armor, melee weapon"])]
        );
        for (bad, why) in [
            (
                "weapon skill = axxe",
                "Weapon Skill is never called axxe: do you mean Axe?",
            ),
            (
                "weapon skill = Hevy",
                "Weapon Skill is never called Hevy: do you mean Heavy Weapons?",
            ),
            (
                "item type != armour",
                "Item Type is never called armour: do you mean Armor?",
            ),
            ("item type = potion", "Item Type is never called potion"),
        ] {
            assert_eq!(Ask::read(bad, &schema()).unwrap_err(), why);
        }
        // One that is no word but a number, or that isn't compared as one, can be.
        assert_eq!(read("weapon skill = 9").len(), 1);
        assert_eq!(read("weapon skill ~ weap").len(), 1);
    }

    #[test]
    fn a_question_is_asked_of_another_when() {
        let schema = schema();
        let with = |text: &str, when: &[When]| Ask::with_when(text, &schema, when);
        for (text, when, now) in [
            ("sword", &[When::New][..], "is:new sword"),
            (
                "is:new  weapon skill = heavy weapons, axe -is:out sword",
                &[When::Changed, When::Mine],
                "is:changed,mine weapon skill = heavy weapons, axe sword",
            ),
            ("is:new \"old one\"", &[], "\"old one\""),
            ("", &[], ""),
        ] {
            assert_eq!(with(text, when).as_deref(), Some(now));
            // What it asks but for when is the same.
            let terms = |t: &str| {
                let mut all = Ask::read(t, &schema).unwrap().terms;
                all.retain(|t| !matches!(t.is, Is::When(_)));
                all
            };
            assert_eq!(terms(text), terms(now));
        }
        assert_eq!(with("is:old sword", &[]), None);
    }

    #[test]
    fn a_term_is_said_as_a_person_reads_it() {
        let schema = schema();
        for (text, said) in [
            (
                "weapon skill=axe,44",
                "Weapon Skill is Axe or Heavy Weapons",
            ),
            ("-Level = 1..5", "not Level is 1 to 5"),
            ("kind:spell,weenie", "spell or weenie"),
            ("-is:new", "not new"),
            ("no:create list", "has no Create list"),
            ("has:skill.axe", "has Axe"),
            ("light", "“light”"),
            ("uses:axe", "uses axe"),
            ("-in:A9B4", "not in A9B4"),
            ("says:hello", "says “hello”"),
            ("weapon skill ~ WEAP", "Weapon Skill is like WEAP"),
        ] {
            let ask = Ask::read(text, &schema).unwrap();
            assert_eq!(ask.terms[0].said(&schema), said, "{text}");
        }
    }
}
