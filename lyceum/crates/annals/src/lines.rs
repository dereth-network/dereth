//! What a rule does ([`Deed`]), said in words: a line for each thing it does, in the words the
//! program itself tells what a month did.
//!
//! ```text
//! Weapon Skill = Heavy Weapons        the field reads so; of `none`, it has none
//! remove Icon                         the same as `Icon = none`
//! Wield Skill Type = same as Weapon Skill
//!                                     as another field of the thing does
//! Damage × 1.1 + 2, at least 1        a number, reckoned: also * / -, and `at most`
//! Damage = same as in January 2012    as it reads in another month
//! Weapon Skill: Axe, Mace → Light Weapons; Sword → Heavy Weapons
//!                                     old values and new ones; typed `->`
//! Weapon Type based on Weapon Skill: Bow → Bow
//!                                     old values of another field, and new ones
//! Skill: Axe, Mace → Light Weapons; keep highest Level
//!                                     the entries of a table by other names
//! Name: Sword → Heavy Weapon          words of a text
//! Emote: recieve → receive            words of every text in a list of what someone says and does
//! Name: whole "Old Sword" → "New Sword"
//!                                     a text that is just so
//! Create list: add { weenie = Door }; remove { weenie = Drum, shade = 0 }
//!                                     entries of a list
//! Create list: { weenie = Drum } → { weenie = Harp }
//!                                     what such an entry has instead; the rest of it stays
//! remove                              the thing itself
//! move to this month                  a thing that comes later comes already
//! ```
//!
//! Lines in the words used before are read too, and said again in these: `Axe becomes Sword`,
//! `Icon = nothing`, `no Icon`, `= the Weapon Skill`, `Damage as in January 2012`,
//! `Weapon Type by Weapon Skill`, `highest Level stays`, `take out` and `bring`.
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
use crate::tell::a_or_an;
use crate::typing::Counts;
use crate::value::{encode, Val};
use crate::words::{month, Spot, Words};

/// What stands between an old value and a new one: as it is said and typed, and as it was before.
const BECOMES: [&str; 6] = [" → ", " -> ", " becomes ", " become ", "→", "->"];
/// What a value begins with that is the same as in another month.
const AS_IN: &str = "same as in ";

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
        match low.as_str() {
            "remove" | "take out" | "take it out" | "take them out" => {
                return Ok(vec![Deed::TakeOut])
            }
            "move to this month" | "bring" | "bring it" | "bring them" | "bring here" => {
                return Ok(vec![Deed::Bring])
            }
            _ => {}
        }
        if let Some(said) = removed(line) {
            match self.field(said) {
                Ok(of) => {
                    return Ok(vec![Deed::Set {
                        field: self.own(said, &of),
                        to: None,
                    }])
                }
                Err(why) if signs(line).is_empty() => return Err(why),
                // A field's own name can begin so: `No Corpse = yes`.
                Err(_) => {}
            }
        }
        if is_open(line) || !cuts(line, &BECOMES).is_empty() {
            return self.becomes(line);
        }
        let Some((head, sign, rest)) = self.head(line) else {
            let end = signs(line);
            let (at, mark) = end.first().copied().unwrap_or((line.len(), ""));
            let name = line[..at].trim();
            return Err(match self.field(by(name).0) {
                Ok(_) if mark == ":" => format!("{line} is missing “->” and a new value"),
                Ok(_) => format!("{line} is incomplete. Enter a value, such as {name} = 5"),
                Err(why) => why,
            });
        };
        let of = self.field(head).or_else(|_| self.table(head))?;
        let field = self.own(head, &of);
        let one = match sign {
            Sign::Is => self.is(&of, field, rest)?,
            Sign::Reckon => reckoned(field, rest)?,
            Sign::AsIn => self.as_in(field, rest)?,
            Sign::Colon => self.entries(&of, field, rest)?,
        };
        Ok(vec![one])
    }

    /// The field `line` starts with, what comes after it, and the rest.
    fn head<'l>(&self, line: &'l str) -> Option<(&'l str, Sign, &'l str)> {
        for (at, mark) in signs(line) {
            let (head, rest) = (line[..at].trim(), line[at + mark.len()..].trim());
            let entries = ["add ", "remove ", "take out "];
            let sign = match mark {
                "=" => Sign::Is,
                " as in " => Sign::AsIn,
                ":" if entries.iter().any(|w| begins(rest, w)) => Sign::Colon,
                // The first of a table's name and its entry's.
                ":" => continue,
                _ => Sign::Reckon,
            };
            // Of a whole table, only what it is in another month can be said.
            let as_in = mark == " as in " || (mark == "=" && begins(rest, AS_IN));
            let known = self.field(head).is_ok() || (as_in && self.table(head).is_ok());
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

    /// `field` reads as it does in the month `said`.
    fn as_in(&self, field: String, said: &str) -> Result<Deed, String> {
        let layer = self.view.annals.layer_called(said)?;
        let month = self.view.annals.layers[layer].id.clone();
        Ok(Deed::As { field, month })
    }

    /// `field` reads as `text` says, or as another field, or as in another month.
    fn is(&self, of: &Of, field: String, text: &str) -> Result<Deed, String> {
        for the in ["same as ", "the "] {
            if begins(text, the) {
                if let Ok(from) = self.field(&text[the.len()..]) {
                    let from = self.own(&text[the.len()..], &from);
                    return Ok(Deed::Copy { field, from });
                }
            }
        }
        if begins(text, AS_IN) {
            return self.as_in(field, text[AS_IN.len()..].trim());
        }
        if text.is_empty() {
            return Err(format!("{} needs a value", self.name(&field)));
        }
        let to = match text.to_lowercase().as_str() {
            "none" | "nothing" => None,
            _ => Some(self.meant(of, text)?.0),
        };
        Ok(Deed::Set { field, to })
    }

    /// `Create list: add …; remove …`.
    fn entries(&self, of: &Of, field: String, text: &str) -> Result<Deed, String> {
        let schema = &self.view.annals.schema;
        let each = schema.type_of(of.kind, &of.name, &of.path);
        if !matches!(each, Some(Type::List(..))) {
            return Err(format!("{} isn't a list", self.name(&field)));
        }
        let (mut put, mut take) = (Vec::new(), Vec::new());
        for part in pieces(text, &[";"]) {
            let (to, rest) = if begins(part, "add ") {
                (&mut put, &part["add ".len()..])
            } else if begins(part, "remove ") {
                (&mut take, &part["remove ".len()..])
            } else if begins(part, "take out ") {
                (&mut take, &part["take out ".len()..])
            } else {
                return Err(format!("{part} must start with “add” or “remove”"));
            };
            for e in pieces(rest, &[","]) {
                to.push(self.entry(of, e)?);
            }
        }
        Ok(Deed::Entries { field, put, take })
    }

    /// What is said where the entries of the list `of` have no part called `name`: what they have.
    fn no_part(&self, of: &Of, name: &str) -> String {
        let schema = &self.view.annals.schema;
        let list = schema.type_of(of.kind, &of.name, &[]);
        let each = list.map(|t| t.each().unwrap_or(t));
        let parts = each.into_iter().flat_map(Type::parts);
        let mut words: Vec<String> = parts.map(|p| schema.word(p.0)).collect();
        words.sort_unstable();
        words.dedup();
        match words.is_empty() {
            true => format!("an entry has no field called {name}"),
            false => format!(
                "an entry has no field called {name}. Its fields: {}",
                words.join(", ")
            ),
        }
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
                .ok_or_else(|| format!("{part} isn't valid. Write it as weenie = Door"))?;
            let name = name.trim();
            let way = schema.way(of.kind, &of.name, &[fold(name)]);
            let way = way.ok_or_else(|| self.no_part(of, name))?;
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
                    return Err(format!(
                        "{o} can't become {new}: one is a whole entry, the other a \
                                        single value"
                    ));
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
                    _ => "start with a field, as in  Weapon Skill: Axe -> Light Weapons".to_owned(),
                }
            })?;
        let (own, by) = by(head);
        let mut pairs: Vec<(Vec<&str>, &str)> = Vec::new();
        let mut best = None;
        for part in pieces(rest, &[";"]) {
            let mark = cuts(part, &BECOMES).into_iter().next();
            if is_open(part) && mark.is_none_or(|(at, m)| part[at + m.len()..].is_empty()) {
                return Err(format!("{part} needs a new value"));
            }
            let Some((at, mark)) = mark else {
                let one = kept(part).filter(|_| best.is_none());
                let missing = || format!("{part} is missing “->” and a new value");
                best = Some(one.ok_or_else(missing)?);
                continue;
            };
            let old = pieces(&part[..at], &[","]);
            let new = part[at + mark.len()..].trim();
            if old.is_empty() || new.is_empty() {
                return Err(format!("{part}: enter a value before and after “->”"));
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
                "“keep highest {best}” only works when renaming the entries of a table"
            ));
        }
        let of = self.field(own)?;
        let field = self.own(own, &of);
        let whole = |t: &str| begins(t, "whole ");
        // A list of what has texts in it: words of those, or entries that become others.
        let inside = by.is_none() && matches!(self.type_of(&of), Some(Type::List(..))) && {
            let entry = |t: &str| t.starts_with('{') || whole(t);
            let mut all = pairs.iter().flat_map(|(old, new)| old.iter().chain([new]));
            let schema = &self.view.annals.schema;
            !all.any(|t| entry(t)) && !schema.texts_in(of.kind, &of.name, &of.path).is_empty()
        };
        if by.is_none() && !inside && matches!(self.type_of(&of), Some(Type::List(..))) {
            return self.swap(&of, field, &pairs).map(|d| vec![d]);
        }
        let from = by
            .map(|b| Ok::<_, String>((self.field(b)?, b)))
            .transpose()?;
        let text = inside || matches!(self.type_of(&of), Some(Type::Text));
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
                        let why = format!("{a} is a {a_word} value and {o} is a {b_word} value");
                        return Err(format!("{why}. Put them on separate lines."));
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
                    return Err(e.never(&self.view.annals.schema.word_in(of.kind, &of.name), new))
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
                    format!(
                        "an entry of {} has no field called {said}",
                        schema.word(&of.name)
                    )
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
            None if all.is_empty() => Err(format!("there's no field called {said}")),
            None => {
                let kinds: Vec<String> = (self.kinds.iter().take(3))
                    .map(|k| a_or_an(&schema.kinds[usize::from(*k)].word))
                    .collect();
                Err(format!("{} has no field called {said}", kinds.join(" or ")))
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
        // Nor where another kind calls its field of that name otherwise.
        let meant = |k: &u8| all.iter().any(|(f, _)| f.kind == *k);
        let schema = &self.view.annals.schema;
        let mut others = self.kinds.iter().filter(|k| !meant(k));
        if others.any(|k| schema.can_have(*k, &of.name)) {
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
        let mut words = vec![schema.word_in(of.kind, &of.name)];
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
            let all = all.iter().map(|(n, v)| format!("{v} ({})", spaced(n)));
            let all: Vec<String> = all.collect();
            Err(format!(
                "{text} can mean {}. Enter the number.",
                all.join(" and ")
            ))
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
        value.ok_or_else(|| format!("{} needs a value", of.name))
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
            Deed::TakeOut => "remove".to_owned(),
            Deed::Bring => "move to this month".to_owned(),
            Deed::Set { field, to: None } => format!("{} = none", self.name(field)),
            Deed::Set {
                field,
                to: Some(to),
            } => format!(
                "{} = {}",
                self.name(field),
                self.typed(&of(field), to, None)
            ),
            Deed::Copy { field, from } => {
                format!("{} = same as {}", self.name(field), self.name(from))
            }
            Deed::As { field, month: id } => {
                let layer = self.view.annals.layer(id);
                let said = layer.map(|l| month(&self.view.annals.layers[l]));
                let same = |m: &String| self.view.annals.layer_called(m).ok() == layer;
                let said = said.filter(same).unwrap_or_else(|| id.clone());
                format!("{} = {AS_IN}{said}", self.name(field))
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
                let by = by.as_deref().map(|b| format!(" based on {}", self.name(b)));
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
                    out.push_str(&format!("; keep highest {}", schema.word(best)));
                }
                out
            }
            Deed::Words { field, old, new } => {
                format!("{}: {} → {}", self.name(field), quoted(old), quoted(new))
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
                    said.push(format!("remove {}", all(take)));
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

/// The field a line removes: `remove Icon`, or `no Icon` as it was said before.
fn removed(line: &str) -> Option<&str> {
    let word = ["remove ", "no "].into_iter().find(|w| begins(line, w))?;
    Some(&line[word.len()..])
}

/// `keep highest Level`, or `highest Level stays` as it was said before: what is compared.
fn kept(text: &str) -> Option<&str> {
    const KEEP: [&str; 2] = ["keep highest ", "highest "];
    if begins(text, KEEP[0]) {
        return Some(text[KEEP[0].len()..].trim());
    }
    let before = text.strip_suffix(" stays")?.trim();
    begins(before, KEEP[1]).then(|| before[KEEP[1].len()..].trim())
}

/// Whether `text` ends where the new value of an old one goes.
fn is_open(text: &str) -> bool {
    let low = text.trim_end().to_lowercase();
    [" becomes", " become", "→", "->"]
        .iter()
        .any(|w| low.ends_with(w))
}

/// `Weapon Type based on Weapon Skill`: a field, and the one whose value is looked at.
fn by(head: &str) -> (&str, Option<&str>) {
    let now = cuts(head, &[" based on "]);
    let before = || cuts(head, &[" by "]);
    match now.first().or(before().first()) {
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
    let each = all.iter();
    let each = each.map(|(old, new)| format!("{} → {new}", old.join(", ")));
    each.collect::<Vec<_>>().join("; ")
}

/// Where the signs stand that a line may have behind its field, and which. An x, or the word, is
/// one only before a number: no keyboard has the sign itself.
fn signs(line: &str) -> Vec<(usize, &'static str)> {
    let all = [
        "=", ":", "×", "*", "/", " + ", " - ", " as in ", " x", " times ",
    ];
    let mut out = cuts(line, &all);
    out.retain(|(at, mark)| {
        let after = line[at + mark.len()..].trim_start();
        !matches!(*mark, " x" | " times ") || after.starts_with(numeral)
    });
    out
}

/// What a number that is reckoned with begins with.
fn numeral(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

/// A sum with the sign wherever an x or the word stands for it.
fn crossed(sum: &str) -> String {
    let each = sum.split_whitespace().map(|word| {
        let after = word.strip_prefix(['x', 'X']);
        match after.filter(|a| a.is_empty() || a.starts_with(numeral)) {
            Some(after) => format!("×{after}"),
            None if word.eq_ignore_ascii_case("times") => "×".to_owned(),
            None => word.to_owned(),
        }
    });
    each.collect::<Vec<_>>().join(" ")
}

/// `× 1.1 + 2, at least 1, at most 90`, of `field`; `+ 10%` is a tenth more.
fn reckoned(field: String, text: &str) -> Result<Deed, String> {
    let mut parts = text.split(',').map(str::trim);
    let sum = crossed(parts.next().unwrap_or_default());
    let (mut times, mut plus) = (1.0, 0.0);
    let mut rest = sum.as_str();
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
        let part = said.strip_suffix('%').map(str::trim_end);
        let n = part.unwrap_or(said);
        let n = number(n).ok_or_else(|| format!("{n} isn't a number"))?;
        let (mark, n) = match (mark, part) {
            (_, None) => (mark, n),
            ('+', _) => ('×', (100.0 + n) / 100.0),
            ('-', _) => ('×', (100.0 - n) / 100.0),
            _ => (mark, n / 100.0),
        };
        match mark {
            '×' | '*' => (times, plus) = (times * n, plus * n),
            #[allow(clippy::float_cmp)] // nothing is divided by just nought
            '/' if n == 0.0 => return Err("can't divide by 0".to_owned()),
            '/' => (times, plus) = (times / n, plus / n),
            '+' => plus += n,
            '-' => plus -= n,
            _ => {
                return Err(format!(
                    "{rest} isn't a valid calculation. Write it as × 1.1 + 2"
                ))
            }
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
            return Err(format!("{part} isn't valid. Use at least 1, or at most 90"));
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
        || BECOMES.iter().any(|w| format!(" {low} ").contains(w))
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
