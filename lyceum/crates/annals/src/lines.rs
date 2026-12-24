//! What a rule does ([`Deed`]), said in words: a line for each thing it does, in the words the
//! program itself tells what a month did.
//!
//! ```text
//! Weapon Skill = Heavy Weapons        the field reads so; of `nothing`, it has none
//! no Icon                             the same as `Icon = nothing`
//! Wield Skill Type = the Weapon Skill as another field of the thing does
//! Damage × 1.1 + 2, at least 1        a number, reckoned: also * / -, and `at most`
//! Damage as in January 2012           as it reads in another month
//! Weapon Skill: Axe, Mace become Light Weapons; Sword becomes Heavy Weapons
//!                                     old values and new ones
//! Weapon Type by Weapon Skill: Bow becomes Bow
//!                                     old values of another field, and new ones
//! Skill: Axe, Mace become Light Weapons; highest Level stays
//!                                     the entries of a table by other names
//! Name: Sword becomes Heavy Weapon    words of a text
//! Name: whole "Old Sword" becomes "New Sword"
//!                                     a text that is just so
//! Create list: add { weenie = Door }; take out { weenie = Drum, shade = 0 }
//!                                     entries of a list
//! Create list: { weenie = Drum } becomes { weenie = Harp }
//!                                     what such an entry has instead; the rest of it stays
//! take out                            the thing itself
//! bring                               a thing that comes later comes already
//! ```
//!
//! Fields and values are said as a question says them ([`crate::ask`]). A value with a comma, a
//! semicolon or a word of these lines in it stands in quotes. What a line reads as is said again
//! in the same words ([`Lines::said`]).

mod offers;

use std::collections::BTreeSet;

use crate::ask::{number, Ask};
use crate::draft::View;
use crate::meaning::{fold, folds_to, spaced, Enum};
use crate::rule::Deed;
use crate::schema::Type;
use crate::typing::Counts;
use crate::value::{encode, Val};
use crate::words::{month, Spot, Words};

/// Reads and says the lines of a rule about one sort of thing, in one month.
#[derive(Clone, Debug)]
pub struct Lines<'a> {
    view: &'a View<'a>,
    words: &'a Words,
    /// What the rule is about, by its places among the kinds.
    kinds: Vec<u8>,
    at: usize,
    counts: Option<&'a dyn Counts>,
}

/// A field a line is about.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Of {
    kind: u8,
    /// Its whole name, or the name of a table.
    name: String,
    /// The way on into its value, as the rows name it.
    path: Vec<String>,
    table: bool,
}

/// What stands between a field and what is said of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    Is,
    Reckon,
    AsIn,
    Colon,
}

impl<'a> Lines<'a> {
    /// The lines of a rule about what `of` asks for, in the month at `at`.
    #[must_use]
    pub fn new(view: &'a View<'a>, words: &'a Words, of: &Ask, at: usize) -> Self {
        let all = 0..view.annals.schema.kinds.len();
        let all: BTreeSet<u8> = all.filter_map(|k| u8::try_from(k).ok()).collect();
        Self {
            view,
            words,
            kinds: of.kinds().unwrap_or(all).into_iter().collect(),
            at,
            counts: None,
        }
    }

    /// What is offered while one is typed ([`Self::part`]) is told by `counts` how much it is used.
    #[must_use]
    pub fn counted(mut self, counts: Option<&'a dyn Counts>) -> Self {
        self.counts = counts;
        self
    }

    /// What each line of `text` that says anything does, with its place among all of them.
    #[must_use]
    pub fn read(&self, text: &str) -> Vec<(usize, Result<Vec<Deed>, String>)> {
        let lines = text.lines().enumerate();
        let some = lines.filter(|(_, l)| !l.trim().is_empty());
        some.map(|(n, l)| (n, self.line(l))).collect()
    }

    /// What one line does: mostly one thing, of words in a text one for each that is replaced.
    ///
    /// # Errors
    /// What in it can't be read, as a sentence.
    pub fn line(&self, line: &str) -> Result<Vec<Deed>, String> {
        let line = line.trim();
        let low = line.to_lowercase();
        if ["take out", "take it out", "take them out"].contains(&low.as_str()) {
            return Ok(vec![Deed::TakeOut]);
        }
        if ["bring", "bring it", "bring them", "bring here"].contains(&low.as_str()) {
            return Ok(vec![Deed::Bring]);
        }
        if low.starts_with("no ") {
            let of = self.field(&line[3..])?;
            return Ok(vec![Deed::Set {
                field: self.own(&line[3..], &of),
                to: None,
            }]);
        }
        let still = [" becomes", " become"].iter().any(|w| low.ends_with(w));
        if still || !cuts(line, &[" becomes ", " become "]).is_empty() {
            return self.becomes(line);
        }
        let Some((head, sign, rest)) = self.head(line) else {
            let end = cuts(line, &["=", ":", "×", "*", "/", " + ", " - "]);
            let (at, mark) = end.first().copied().unwrap_or((line.len(), ""));
            let name = line[..at].trim();
            return Err(match self.field(by(name).0) {
                Ok(_) if mark == ":" => format!("{line} becomes what?"),
                Ok(_) => format!("{line}: what of it? Say for example {name} = 5"),
                Err(why) => why,
            });
        };
        let of = self.field(head).or_else(|_| self.table(head))?;
        let field = self.own(head, &of);
        let one = match sign {
            Sign::Is => self.is(&of, field, rest)?,
            Sign::Reckon => reckoned(field, rest)?,
            Sign::AsIn => {
                let layer = self.view.annals.layer_called(rest)?;
                let month = self.view.annals.layers[layer].id.clone();
                Deed::As { field, month }
            }
            Sign::Colon => self.entries(&of, field, rest)?,
        };
        Ok(vec![one])
    }

    /// The field `line` starts with, what comes after it, and the rest.
    fn head<'l>(&self, line: &'l str) -> Option<(&'l str, Sign, &'l str)> {
        let marks = ["=", ":", "×", "*", "/", " + ", " - ", " as in "];
        for (at, mark) in cuts(line, &marks) {
            let (head, rest) = (line[..at].trim(), line[at + mark.len()..].trim());
            let entries = ["add ", "take out "];
            let sign = match mark {
                "=" => Sign::Is,
                " as in " => Sign::AsIn,
                ":" if entries.iter().any(|w| begins(rest, w)) => Sign::Colon,
                // The first of a table's name and its entry's.
                ":" => continue,
                _ => Sign::Reckon,
            };
            let known = self.field(head).is_ok() || (mark == " as in " && self.table(head).is_ok());
            if known {
                let rest = if sign == Sign::Reckon {
                    line[at..].trim()
                } else {
                    rest
                };
                return Some((head, sign, rest));
            }
        }
        None
    }

    /// `field` reads as `text` says, or as another field.
    fn is(&self, of: &Of, field: String, text: &str) -> Result<Deed, String> {
        for the in ["the ", "same as "] {
            if begins(text, the) {
                if let Ok(from) = self.field(&text[the.len()..]) {
                    let from = self.own(&text[the.len()..], &from);
                    return Ok(Deed::Copy { field, from });
                }
            }
        }
        if text.is_empty() {
            return Err(format!("{} = what?", self.name(&field)));
        }
        let to = match text.to_lowercase().as_str() {
            "nothing" | "none" => None,
            _ => Some(self.meant(of, text)?.0),
        };
        Ok(Deed::Set { field, to })
    }

    /// `Create list: add …; take out …`.
    fn entries(&self, of: &Of, field: String, text: &str) -> Result<Deed, String> {
        let schema = &self.view.annals.schema;
        let each = schema.type_of(of.kind, &of.name, &of.path);
        if !matches!(each, Some(Type::List(..))) {
            return Err(format!("{} is no list", self.name(&field)));
        }
        let (mut put, mut take) = (Vec::new(), Vec::new());
        for part in pieces(text, &[";"]) {
            let (to, rest) = if begins(part, "add ") {
                (&mut put, &part[4..])
            } else if begins(part, "take out ") {
                (&mut take, &part[9..])
            } else {
                return Err(format!("say what to add or to take out, not {part}"));
            };
            for e in pieces(rest, &[","]) {
                to.push(self.entry(of, e)?);
            }
        }
        Ok(Deed::Entries { field, put, take })
    }

    /// An entry of the list `of`: `{ weenie = Door, shade = 0.5 }`, or a value by itself.
    fn entry(&self, of: &Of, text: &str) -> Result<toml::Value, String> {
        let Some(inside) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) else {
            // Typed for the whole list, it is a list of one.
            return Ok(match self.value(of, text)? {
                toml::Value::Array(mut one) if one.len() == 1 => one.remove(0),
                v => v,
            });
        };
        let schema = &self.view.annals.schema;
        let mut out = toml::Table::new();
        for part in pieces(inside, &[","]) {
            let (name, v) = part
                .split_once('=')
                .ok_or_else(|| format!("{part}: say it as weenie = Door"))?;
            let name = name.trim();
            let way = schema.way(of.kind, &of.name, &[fold(name)]);
            let way = way.ok_or_else(|| format!("an entry has no {name}"))?;
            let own = self.named(of.kind, &of.name, &way);
            let inside = Of {
                path: own.clone(),
                ..of.clone()
            };
            let v = self.value(&inside, v.trim())?;
            out.insert(own.last().cloned().unwrap_or_default(), v);
        }
        Ok(out.into())
    }

    /// Entries of the list `of` that get other parts.
    fn swap(&self, of: &Of, field: String, pairs: &[(Vec<&str>, &str)]) -> Result<Deed, String> {
        let mut list = Vec::new();
        for (old, new) in pairs {
            let to = self.entry(of, new)?;
            for o in old {
                let from = self.entry(of, o)?;
                if from.is_table() != to.is_table() {
                    return Err(format!("{o} and {new}: an entry can't become such a one"));
                }
                list.push((from, to.clone()));
            }
        }
        Ok(Deed::Swap { field, list })
    }

    /// A line that says what becomes what.
    fn becomes(&self, line: &str) -> Result<Vec<Deed>, String> {
        let (head, rest) = (cuts(line, &[":"]).into_iter())
            .map(|(at, _)| (line[..at].trim(), line[at + 1..].trim()))
            .find(|(head, _)| {
                let (own, by) = by(head);
                self.field(own).or_else(|_| self.table(own)).is_ok()
                    && by.is_none_or(|b| self.field(b).is_ok())
            })
            .ok_or_else(|| {
                let at = cuts(line, &[":"]).first().map(|c| c.0);
                let head = at.map(|at| by(line[..at].trim()).0);
                match head.map(|h| self.field(h)) {
                    Some(Err(why)) => why,
                    _ => "say of which field: Weapon Skill: Axe becomes Light Weapons".to_owned(),
                }
            })?;
        let (own, by) = by(head);
        let mut pairs: Vec<(Vec<&str>, &str)> = Vec::new();
        let mut best = None;
        for part in pieces(rest, &[";"]) {
            let Some((at, mark)) = cuts(part, &[" becomes ", " become "]).into_iter().next() else {
                // `highest Level stays`
                if [" becomes", " become"].iter().any(|w| part.ends_with(w)) {
                    return Err(format!("{part} what?"));
                }
                let words = part.strip_suffix(" stays").map(str::trim);
                let words = words.filter(|w| begins(w, "highest ") && best.is_none());
                best = Some(words.ok_or_else(|| format!("{part}: becomes what?"))?[8..].trim());
                continue;
            };
            let old = pieces(&part[..at], &[","]);
            let new = part[at + mark.len()..].trim();
            if old.is_empty() || new.is_empty() {
                return Err(format!("{part}: say what becomes what"));
            }
            pairs.push((old, new));
        }
        if by.is_none() {
            if let Ok(of) = self.table(own) {
                return self.rename(&of, &pairs, best).map(|d| vec![d]);
            }
        }
        if let Some(best) = best {
            return Err(format!(
                "highest {best} stays: only the entries of a table can become one"
            ));
        }
        let of = self.field(own)?;
        let field = self.own(own, &of);
        if by.is_none() && matches!(self.type_of(&of), Some(Type::List(..))) {
            return self.swap(&of, field, &pairs).map(|d| vec![d]);
        }
        let from = by
            .map(|b| Ok::<_, String>((self.field(b)?, b)))
            .transpose()?;
        let text = matches!(self.type_of(&of), Some(Type::Text));
        let whole = |t: &str| begins(t, "whole ");
        if text && from.is_none() && !pairs.iter().flat_map(|p| &p.0).any(|o| whole(o)) {
            let each = pairs
                .iter()
                .flat_map(|(old, new)| old.iter().map(|o| (*o, *new)));
            return Ok(each
                .map(|(old, new)| Deed::Words {
                    field: field.clone(),
                    old: plain(old),
                    new: plain(new),
                })
                .collect());
        }
        let read = from.as_ref().map_or(&of, |f| &f.0);
        let mut sense: Option<(&str, &str)> = None;
        let mut olds = Vec::new();
        for old in pairs.iter().map(|p| &p.0) {
            let mut all = Vec::new();
            for o in old {
                let o = if whole(o) { o[6..].trim() } else { o };
                let (value, is) = self.meant(read, o)?;
                match (sense, is) {
                    (Some((a, one)), Some(other)) if one != other => {
                        let (a_word, b_word) = (spaced(one), spaced(other));
                        let why = format!("{a} is a word of {a_word}, and {o} of {b_word}");
                        return Err(format!("{why}: say them in lines of their own"));
                    }
                    (None, Some(is)) => sense = Some((o, is)),
                    _ => {}
                }
                all.push(value);
            }
            olds.push(all);
        }
        let mut list = Vec::new();
        for (old, (_, new)) in olds.into_iter().zip(&pairs) {
            // What it becomes is of the same sort as what it was.
            let own = sense.filter(|_| from.is_none()).map(|s| s.1);
            let own = own.and_then(|s| self.senses(&of).into_iter().find(|e| e.0 == s));
            let new = match own.map(|(_, e)| (e, e.value(&plain(new)))) {
                Some((_, Some(v))) => v.into(),
                Some((e, None)) => {
                    return Err(e.never(&self.view.annals.schema.called(&of.name), new))
                }
                None => self.meant(&of, new)?.0,
            };
            list.extend(old.into_iter().map(|o| (o, new.clone())));
        }
        Ok(vec![Deed::Trade {
            field,
            by: from.map(|(f, said)| self.own(said, &f)),
            sense: sense.map(|s| s.1.to_owned()),
            list,
        }])
    }

    /// Entries of the table `of` by other names.
    fn rename(
        &self,
        of: &Of,
        pairs: &[(Vec<&str>, &str)],
        best: Option<&str>,
    ) -> Result<Deed, String> {
        let schema = &self.view.annals.schema;
        let keys = schema.entries_of(of.kind, &of.name);
        let key = |text: &str| -> Result<String, String> {
            let text = plain(text);
            let Some(keys) = keys else {
                return Ok(text);
            };
            let name = keys.value(&text).and_then(|v| keys.name(v));
            name.map(str::to_owned)
                .ok_or_else(|| keys.never(&schema.word(&of.name), &text))
        };
        let mut list = Vec::new();
        for (old, new) in pairs {
            let new = key(new)?;
            for o in old {
                list.push((key(o)?, new.clone()));
            }
        }
        // Which of two that come to one stays: said, or by the first part that is a number.
        let one = format!("{}.x", of.name);
        let parts = || {
            let of = schema.type_of(of.kind, &one, &[]).into_iter();
            of.flat_map(Type::parts)
        };
        let best = match best {
            Some(said) => {
                let way = schema.way(of.kind, &one, &[fold(said)]);
                let way = way.ok_or_else(|| {
                    format!("an entry of {} has no {said}", schema.word(&of.name))
                })?;
                let mut names = parts().map(|p| p.0);
                names.find(|n| way.first().is_some_and(|w| folds_to(n, w)))
            }
            None => {
                let mut all = parts();
                all.find(|p| matches!(p.1, Type::Whole | Type::Real))
                    .map(|p| p.0)
            }
        };
        Ok(Deed::Rename {
            table: of.name.clone(),
            list,
            best: best.unwrap_or_default().to_owned(),
        })
    }

    // ---- names -----------------------------------------------------------------------------------

    /// The field a person calls `said`, of the things the rule is about.
    fn field(&self, said: &str) -> Result<Of, String> {
        self.look(said, false)
    }

    /// The table a person calls `said`.
    fn table(&self, said: &str) -> Result<Of, String> {
        self.look(said, true)
    }

    fn look(&self, said: &str, table: bool) -> Result<Of, String> {
        let schema = &self.view.annals.schema;
        let said = said.trim();
        let all = schema.fields_called(said);
        let found = (all.iter()).find(|(f, _)| f.table == table && self.kinds.contains(&f.kind));
        match found {
            Some((f, path)) => Ok(Of {
                kind: f.kind,
                name: f.name.clone(),
                path: self.named(f.kind, &f.name, path),
                table,
            }),
            None if all.is_empty() => Err(format!("nothing has a field called {said}")),
            None => {
                let kinds: Vec<String> = (self.kinds.iter().take(3))
                    .map(|k| schema.kinds[usize::from(*k)].name.replace('_', " "))
                    .collect();
                Err(format!("a {} has no {said}", kinds.join(" or a ")))
            }
        }
    }

    /// The names the rows have for the parts `path`, as [`fold`] has them, leads through.
    fn named(&self, kind: u8, name: &str, path: &[String]) -> Vec<String> {
        let schema = &self.view.annals.schema;
        let each = path.iter().enumerate().map(|(n, step)| {
            let of = schema.type_of(kind, name, &path[..n]);
            let of = of.map(|t| t.each().unwrap_or(t));
            let mut parts = of.into_iter().flat_map(Type::parts).map(|p| p.0);
            let own = parts.find(|p| folds_to(p, step));
            own.map_or_else(|| step.clone(), str::to_owned)
        });
        each.collect()
    }

    /// The name a deed keeps for the field `of`, which was called `said`: its own whole one, where
    /// that is all that was meant.
    fn own(&self, said: &str, of: &Of) -> String {
        let all = self.view.annals.schema.fields_called(said.trim());
        let mut mine = (all.iter()).filter(|(f, _)| self.kinds.contains(&f.kind) && !f.table);
        if mine.any(|(f, _)| f.name != of.name) {
            return said.trim().to_owned();
        }
        std::iter::once(&of.name)
            .chain(&of.path)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(".")
    }

    fn type_of(&self, of: &Of) -> Option<Type<'_>> {
        let path: Vec<String> = of.path.iter().map(|p| fold(p)).collect();
        (self.view.annals.schema).type_of(of.kind, &of.name, &path)
    }

    /// What a line calls the field a deed names `field`.
    fn name(&self, field: &str) -> String {
        let schema = &self.view.annals.schema;
        let Ok(of) = self.field(field).or_else(|_| self.table(field)) else {
            return field.to_owned();
        };
        let mut words = vec![schema.word(&of.name)];
        words.extend(of.path.iter().map(|p| schema.word(p).to_lowercase()));
        let said = words.join(" ");
        // Only where it is read as the same.
        let again = if of.table {
            self.table(&said)
        } else {
            self.field(&said)
        };
        if again.as_ref() == Ok(&of) && (of.table || self.own(&said, &of) == field) {
            said
        } else {
            field.to_owned()
        }
    }

    // ---- values ----------------------------------------------------------------------------------

    /// The enums a number in the field `of` is of only beside other fields, each with its name.
    fn senses(&self, of: &Of) -> Vec<(&'a str, &'a Enum)> {
        if of.path.is_empty() {
            let meaning = &self.view.annals.schema.meaning;
            meaning.senses(of.kind, &of.name)
        } else {
            Vec::new()
        }
    }

    /// The value a person means by `text` in the field `of`, and the enum it is a word of where
    /// that is so only beside what other fields say.
    fn meant(&self, of: &Of, text: &str) -> Result<(toml::Value, Option<&'a str>), String> {
        self.value(of, text).map(|v| (v, None)).or_else(|why| {
            let text = plain(text);
            let all = self.senses(of).into_iter();
            let all: Vec<(&str, i64)> = all
                .filter_map(|(n, e)| Some((n, e.value(&text)?)))
                .collect();
            let Some((sense, value)) = all.first().copied() else {
                return Err(why);
            };
            if all.iter().all(|a| a.1 == value) {
                return Ok((value.into(), Some(sense)));
            }
            let all = all.iter().map(|(n, v)| format!("{v} as a {}", spaced(n)));
            let all: Vec<String> = all.collect();
            Err(format!("{text} is {}: say the number", all.join(" and ")))
        })
    }

    /// The value a person means by `text` in the field `of`; of a list, in one of its entries.
    fn value(&self, of: &Of, text: &str) -> Result<toml::Value, String> {
        let path: Vec<String> = of.path.iter().map(|p| fold(p)).collect();
        let spot = Spot {
            path: &path,
            ..Spot::whole(of.kind, &of.name)
        };
        let bare = plain(text);
        let text = if bare.is_empty() { "\"\"" } else { &bare };
        let value = (self.words).typed(self.view, spot, text, &|_| None, self.at)?;
        value.ok_or_else(|| format!("{} = what?", of.name))
    }

    /// What is typed for `v` in the field `of`; `sense` is the enum it is said to be of.
    fn typed(&self, of: &Of, v: &toml::Value, sense: Option<&str>) -> String {
        if let toml::Value::Integer(n) = v {
            let mut all = self.senses(of);
            all.retain(|(name, e)| e.name(*n).is_some() && sense.is_none_or(|s| s == *name));
            if let [(_, e)] = &all[..] {
                let word = quoted(&e.word(*n));
                if self.meant(of, &word).is_ok_and(|a| a.0 == *v) {
                    return word;
                }
            }
        }
        let path: Vec<String> = of.path.iter().map(|p| fold(p)).collect();
        let spot = Spot {
            path: &path,
            ..Spot::whole(of.kind, &of.name)
        };
        let mut kept = Vec::new();
        encode(v, &mut kept);
        let read = Val::read(&kept);
        let text = match v {
            toml::Value::String(t) => t.clone(),
            // A thing by its name, and by its number, which is what is kept.
            toml::Value::Integer(n) => {
                let word = (self.words).shown(self.view, spot, read, &|_| None, self.at);
                match word.item {
                    Some(_) => format!("{} ({n})", word.text),
                    None => (self.words).plain(self.view, spot, read, &|_| None),
                }
            }
            _ => (self.words).plain(self.view, spot, read, &|_| None),
        };
        match v {
            toml::Value::Array(_) | toml::Value::Table(_) => text,
            _ => quoted(&text),
        }
    }

    // ---- said again ------------------------------------------------------------------------------

    /// The line that reads as `deed`.
    #[must_use]
    pub fn said(&self, deed: &Deed) -> String {
        let of = |field: &str| {
            let of = self.field(field).or_else(|_| self.table(field));
            of.unwrap_or_else(|_| Of {
                kind: self.kinds.first().copied().unwrap_or_default(),
                name: field.to_owned(),
                path: Vec::new(),
                table: false,
            })
        };
        match deed {
            Deed::TakeOut => "take out".to_owned(),
            Deed::Bring => "bring".to_owned(),
            Deed::Set { field, to: None } => format!("{} = nothing", self.name(field)),
            Deed::Set {
                field,
                to: Some(to),
            } => format!(
                "{} = {}",
                self.name(field),
                self.typed(&of(field), to, None)
            ),
            Deed::Copy { field, from } => {
                format!("{} = the {}", self.name(field), self.name(from))
            }
            Deed::As { field, month: id } => {
                let layer = self.view.annals.layer(id);
                let said = layer.map(|l| month(&self.view.annals.layers[l]));
                let same = |m: &String| self.view.annals.layer_called(m).ok() == layer;
                let said = said.filter(same).unwrap_or_else(|| id.clone());
                format!("{} as in {said}", self.name(field))
            }
            Deed::Reckon {
                field,
                times,
                plus,
                least,
                most,
            } => {
                let mut out = self.name(field);
                #[allow(clippy::float_cmp)] // just as it was read
                let neutral = (*times == 1.0, *plus == 0.0);
                if !neutral.0 || neutral.1 {
                    out.push_str(&format!(" × {times}"));
                }
                if *plus < 0.0 {
                    out.push_str(&format!(" - {}", -plus));
                } else if !neutral.1 {
                    out.push_str(&format!(" + {plus}"));
                }
                for (word, n) in [("at least", least), ("at most", most)] {
                    if let Some(n) = n {
                        out.push_str(&format!(", {word} {n}"));
                    }
                }
                out
            }
            Deed::Trade {
                field,
                by,
                sense,
                list,
            } => {
                let sense = sense.as_deref();
                let to = of(field);
                let from = by.as_deref().map(of);
                let whole = from.is_none() && matches!(self.type_of(&to), Some(Type::Text));
                let own = sense.filter(|_| from.is_none());
                let old = |v: &toml::Value| {
                    let said = self.typed(from.as_ref().unwrap_or(&to), v, sense);
                    if whole {
                        format!("whole {said}")
                    } else {
                        said
                    }
                };
                let pairs = list.iter().map(|(a, b)| (old(a), self.typed(&to, b, own)));
                let by = by.as_deref().map(|b| format!(" by {}", self.name(b)));
                format!(
                    "{}{}: {}",
                    self.name(field),
                    by.unwrap_or_default(),
                    together(pairs)
                )
            }
            Deed::Rename { table, list, best } => {
                let of = of(table);
                let schema = &self.view.annals.schema;
                let keys = schema.entries_of(of.kind, &of.name);
                let word = |name: &String| {
                    let e: Option<(&Enum, i64)> = keys.and_then(|e| Some((e, e.value(name)?)));
                    let word = e.map(|(e, v)| (e.word(v), e.value(&e.word(v)) == Some(v)));
                    quoted(&word.filter(|w| w.1).map_or_else(|| name.clone(), |w| w.0))
                };
                let pairs = list.iter().map(|(a, b)| (word(a), word(b)));
                let mut out = format!("{}: {}", self.name(table), together(pairs));
                if !best.is_empty() {
                    out.push_str(&format!("; highest {} stays", schema.word(best)));
                }
                out
            }
            Deed::Words { field, old, new } => {
                format!(
                    "{}: {} becomes {}",
                    self.name(field),
                    quoted(old),
                    quoted(new)
                )
            }
            Deed::Entries { field, put, take } => {
                let of = of(field);
                let all = |all: &[toml::Value]| -> String {
                    let each = all.iter().map(|e| self.entry_said(&of, e));
                    each.collect::<Vec<_>>().join(", ")
                };
                let mut said = Vec::new();
                if !put.is_empty() {
                    said.push(format!("add {}", all(put)));
                }
                if !take.is_empty() {
                    said.push(format!("take out {}", all(take)));
                }
                format!("{}: {}", self.name(field), said.join("; "))
            }
            Deed::Swap { field, list } => {
                let of = of(field);
                let said = |e| self.entry_said(&of, e);
                let pairs = list.iter().map(|(a, b)| (said(a), said(b)));
                format!("{}: {}", self.name(field), together(pairs))
            }
        }
    }

    fn entry_said(&self, of: &Of, e: &toml::Value) -> String {
        let Some(t) = e.as_table() else {
            return self.typed(of, e, None);
        };
        let schema = &self.view.annals.schema;
        let parts = t.iter().map(|(k, v)| {
            let inside = Of {
                path: [&of.path[..], std::slice::from_ref(k)].concat(),
                ..of.clone()
            };
            let word = schema.word(k).to_lowercase();
            let way = schema.way(of.kind, &of.name, &[fold(&word)]);
            let same = way.is_some_and(|w| w.last().is_some_and(|w| folds_to(k, w)));
            let name = if same { word } else { k.clone() };
            format!("{name} = {}", self.typed(&inside, v, None))
        });
        format!("{{ {} }}", parts.collect::<Vec<_>>().join(", "))
    }
}

/// `Weapon Type by Weapon Skill`: a field, and the one whose value is looked at.
fn by(head: &str) -> (&str, Option<&str>) {
    match cuts(head, &[" by "]).first() {
        Some((at, mark)) => (head[..*at].trim(), Some(head[at + mark.len()..].trim())),
        None => (head, None),
    }
}

/// Old and new, the old ones that become the same together.
fn together(pairs: impl Iterator<Item = (String, String)>) -> String {
    let mut all: Vec<(Vec<String>, String)> = Vec::new();
    for (old, new) in pairs {
        match all.iter_mut().find(|a| a.1 == new) {
            Some(a) => a.0.push(old),
            None => all.push((vec![old], new)),
        }
    }
    let each = all.iter().map(|(old, new)| {
        let does = if old.len() == 1 { "becomes" } else { "become" };
        format!("{} {does} {new}", old.join(", "))
    });
    each.collect::<Vec<_>>().join("; ")
}

/// `× 1.1 + 2, at least 1, at most 90`, of `field`.
fn reckoned(field: String, text: &str) -> Result<Deed, String> {
    let mut parts = text.split(',').map(str::trim);
    let sum = parts.next().unwrap_or_default();
    let (mut times, mut plus) = (1.0, 0.0);
    let mut rest = sum;
    while !rest.is_empty() {
        let mark = rest.chars().next().unwrap_or_default();
        let after = rest[mark.len_utf8()..].trim_start();
        // To the next mark; a minus right before a number is the number's.
        let end = after
            .char_indices()
            .skip(1)
            .find(|(_, c)| "×*/+-".contains(*c))
            .map_or(after.len(), |(at, _)| at);
        let said = after[..end].trim();
        let n = number(said).ok_or_else(|| format!("{said} isn't a number"))?;
        match mark {
            '×' | '*' => (times, plus) = (times * n, plus * n),
            #[allow(clippy::float_cmp)] // nothing is divided by just nought
            '/' if n == 0.0 => return Err("nothing can be divided by 0".to_owned()),
            '/' => (times, plus) = (times / n, plus / n),
            '+' => plus += n,
            '-' => plus -= n,
            _ => return Err(format!("{rest}: say it as × 1.1 + 2")),
        }
        rest = after[end..].trim_start();
    }
    let (mut least, mut most) = (None, None);
    for part in parts {
        let (to, said) = if begins(part, "at least ") {
            (&mut least, &part[9..])
        } else if begins(part, "at most ") {
            (&mut most, &part[8..])
        } else {
            return Err(format!("{part}: say at least 1, or at most 90"));
        };
        *to = Some(number(said.trim()).ok_or_else(|| format!("{said} isn't a number"))?);
    }
    Ok(Deed::Reckon {
        field,
        times,
        plus,
        least,
        most,
    })
}

/// Whether `text` begins with `word`, whatever its case.
fn begins(text: &str, word: &str) -> bool {
    let start = text.get(..word.len());
    start.is_some_and(|s| s.eq_ignore_ascii_case(word))
}

/// Where any of `marks` stands in `text` outside quotes and brackets, each with which it is: of two
/// at one place, the first of them.
fn cuts<'m>(text: &str, marks: &[&'m str]) -> Vec<(usize, &'m str)> {
    let mut out = Vec::new();
    let (mut quoted, mut deep, mut skip) = (false, 0_usize, false);
    for (at, c) in text.char_indices() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match c {
            '\\' if quoted => skip = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' | '[' => deep += 1,
            '}' | ']' => deep = deep.saturating_sub(1),
            _ if deep > 0 => {}
            _ => {
                let here = |m: &&&str| begins(&text[at..], m);
                out.extend(marks.iter().find(here).map(|m| (at, *m)));
            }
        }
    }
    out
}

/// The pieces of `text` between `marks` that stand outside quotes and brackets.
fn pieces<'t>(text: &'t str, marks: &[&str]) -> Vec<&'t str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, mark) in cuts(text, marks) {
        out.push(text[from..at].trim());
        from = at + mark.len();
    }
    out.push(text[from..].trim());
    out.retain(|p| !p.is_empty());
    out
}

/// `text` without the quotes it stands in.
fn plain(text: &str) -> String {
    let t = text.trim();
    let inside = t.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    let Some(inside) = inside else {
        return t.to_owned();
    };
    let mut out = String::with_capacity(inside.len());
    let mut all = inside.chars();
    while let Some(c) = all.next() {
        match (c, c == '\\') {
            (_, true) => match all.next() {
                Some('n') => out.push('\n'),
                Some(c) => out.push(c),
                None => out.push('\\'),
            },
            _ => out.push(c),
        }
    }
    out
}

/// `text` in quotes, where it would be read as something else without them.
fn quoted(text: &str) -> String {
    let low = text.to_lowercase();
    let strange = text.is_empty()
        || text.trim() != text
        || text.contains([',', ';', '"', '\\', '\n', '{', '}', '[', ']'])
        || [" becomes ", " become "].iter().any(|w| low.contains(w))
        || ["the ", "whole ", "same as "]
            .iter()
            .any(|w| low.starts_with(w))
        || ["nothing", "none"].contains(&low.as_str());
    if !strange {
        return text.to_owned();
    }
    let inside = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", inside.replace('\n', "\\n"))
}
