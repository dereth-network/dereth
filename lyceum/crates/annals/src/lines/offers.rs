//! What a person may mean by the part of a line they are typing: the fields of what the rule is
//! about, what can be said of each, and the words its values are told by. So the lines are found
//! out by typing them.

use super::{begins, by, cuts, quoted, Lines, Of};
use crate::asking::{fields, Meant, Part};
use crate::meaning::fold;
use crate::schema::Type;
use crate::typing;
use crate::words::{month, Spot};

/// Where the part that is typed begins in its line, and what may be meant by it.
type Typed = (usize, Vec<Meant>);

impl Lines<'_> {
    /// What may be meant by the part of `text` that is typed, when that ends at the byte `to`: of
    /// the line there, at most `most`.
    #[must_use]
    pub fn part(&self, text: &str, to: usize, most: usize) -> Part {
        let ends = (0..=to.min(text.len())).rev();
        let to = ends.into_iter().find(|n| text.is_char_boundary(*n));
        let to = to.unwrap_or(0);
        let start = text[..to].rfind('\n').map_or(0, |n| n + 1);
        let (from, mut meant) = self.typing(&text[start..to], most);
        meant.truncate(most);
        Part {
            range: start + from..to,
            meant,
        }
    }

    fn typing(&self, line: &str, most: usize) -> Typed {
        let first = after(line, 0);
        if begins(&line[first..], "no ") {
            let from = after(line, first + 3);
            return (from, self.fields(&line[from..], most, |word, _| word));
        }
        // The last sign that stands behind something the rule's things have.
        let marks = ["=", ":", "×", "*", "/", " + ", " - ", " as in "];
        for (at, mark) in cuts(line, &marks).into_iter().rev() {
            let (head, from) = (&line[..at], after(line, at + mark.len()));
            let typed = match mark {
                "=" => self
                    .field(head)
                    .ok()
                    .map(|of| self.reads_as(&of, line, from, most)),
                " as in " => {
                    let known = self.field(head).or_else(|_| self.table(head));
                    known.ok().map(|_| (from, self.months(&line[from..])))
                }
                ":" => {
                    let (own, by) = by(head);
                    let of = self.field(own).or_else(|_| self.table(own));
                    let by = by.map(|b| self.field(b)).transpose();
                    let known = of.ok().zip(by.ok());
                    known.map(|(of, by)| self.colon(&of, by.as_ref(), line, from, most))
                }
                _ => (self.field(head).ok()).map(|_| bounds(line, from)),
            };
            if let Some(typed) = typed {
                return typed;
            }
        }
        // `Weapon Type by Weapon Skill:`
        if let Some((at, mark)) = cuts(line, &[" by "]).into_iter().next_back() {
            if self.field(&line[..at]).is_ok() {
                let from = after(line, at + mark.len());
                let all = self.fields(&line[from..], most, |word, _| format!("{word}: "));
                return (from, all);
            }
        }
        (first, self.start(&line[first..], most))
    }

    /// The first words of a line: what is done to a thing, or a field and what can be said of it.
    fn start(&self, typed: &str, most: usize) -> Vec<Meant> {
        const DEEDS: [(&str, &str); 3] = [
            ("take out", "the thing itself, from this month on"),
            ("bring", "what comes later comes already"),
            ("no ", "a field it has no more"),
        ];
        let mut out = self.forms(typed);
        let likes = DEEDS.iter().filter(|d| begun(typed, d.0));
        out.extend(likes.map(|(does, note)| Meant::new(does.trim(), *does, *note)));
        if typed.trim().is_empty() {
            return out;
        }
        // One whose forms are there already needn't be named again.
        let whole = |word: &str| fold(word) == fold(typed);
        let mut all = self.fields(typed, most, |word, of| match of {
            Some(Type::List(..)) | None => format!("{word}: "),
            // Of a value with parts, one of them is said next.
            Some(Type::Table(_)) => format!("{word} "),
            Some(_) => format!("{word} = "),
        });
        all.retain(|m| !whole(&m.text));
        out.extend(all);
        out
    }

    /// What can be said of the field `typed` names, as far as its own words don't say it yet.
    fn forms(&self, typed: &str) -> Vec<Meant> {
        // The longest name there is in it, and what is typed of the rest.
        let ends = typed.char_indices().rev().filter(|(_, c)| *c == ' ');
        let mut ends = std::iter::once(typed.len()).chain(ends.map(|(at, _)| at));
        let known = ends.find_map(|end| {
            let of = self
                .field(&typed[..end])
                .or_else(|_| self.table(&typed[..end]));
            Some((of.ok()?, typed[end..].trim_start()))
        });
        let Some((of, rest)) = known.filter(|_| !typed.trim().is_empty()) else {
            return Vec::new();
        };
        let whole = std::iter::once(&of.name).chain(&of.path);
        let name = self.name(&whole.map(String::as_str).collect::<Vec<_>>().join("."));
        let kind = self.type_of(&of);
        let number = matches!(kind, Some(Type::Whole | Type::Real)) && !self.is_told(&of);
        let list = matches!(kind, Some(Type::List(..)));
        let parts = kind.filter(|t| !of.table && matches!(t, Type::Table(_)));
        // How a line goes on, what of it is typed, and what it says.
        let mut all: Vec<(String, String, &str)> = Vec::new();
        let mut put = |goes: &str, more: &str, note| {
            all.push((format!("{goes}{more}"), goes.to_owned(), note));
        };
        if of.table {
            put(": ", "… become …", "its entries by other names");
        } else if list {
            put(": add ", "…", "entries it has besides");
            put(": take out ", "…", "entries it has no more");
            if matches!(self.type_of(&of).and_then(Type::each), Some(Type::Table(_))) {
                put(": { ", "… } becomes { … }", "what an entry has instead");
            }
        } else if parts.is_none() {
            put(" = ", "…", "it reads so");
            if number {
                put(" × ", "…", "a number, reckoned; also + and -");
            }
            put(": ", "… becomes …", "old values and new ones");
            put(" by ", "…: … becomes …", "by what another field reads");
        }
        put(" as in ", "…", "as it reads in another month");
        let rest = rest.to_lowercase();
        let goes_on = |g: &(String, String, &str)| g.1.trim_start().starts_with(&rest);
        let said = all.into_iter().filter(goes_on);
        let mut out: Vec<Meant> = said
            .map(|(text, plain, note)| {
                Meant::new(format!("{name}{text}"), format!("{name}{plain}"), note)
            })
            .collect();
        // Of a value with parts, each of them is a field of its own.
        let schema = &self.view.annals.schema;
        let parts = parts.into_iter().flat_map(Type::parts);
        let parts = parts.map(|p| schema.word(p.0).to_lowercase());
        let parts = parts.filter(|p| fold(p).starts_with(&fold(&rest)));
        let parts: Vec<Meant> = parts
            .map(|p| {
                let field = format!("{name} {p}");
                Meant::new(field.clone(), format!("{field} = "), "")
            })
            .collect();
        out.splice(0..0, parts);
        out
    }

    /// What is typed at `from` for the field `of` to read as.
    fn reads_as(&self, of: &Of, line: &str, from: usize, most: usize) -> Typed {
        let typed = &line[from..];
        for the in ["the ", "same as "] {
            if begins(typed, the) {
                let from = after(line, from + the.len());
                return (from, self.fields(&line[from..], most, |word, _| word));
            }
        }
        let mut out = self.values(of, typed, most.saturating_sub(2));
        let more = [
            ("nothing", "nothing", "it has the field no more"),
            ("the …", "the ", "as another of its fields reads"),
        ];
        let begun = more.iter().filter(|m| begun(typed, m.1));
        out.extend(begun.map(|(text, plain, note)| Meant::new(*text, *plain, *note)));
        (from, out)
    }

    /// What is typed at `from`, after the colon behind `of`: old and new values, those of `by`
    /// when they are looked at; or entries of a list.
    fn colon(&self, of: &Of, by: Option<&Of>, line: &str, from: usize, most: usize) -> Typed {
        let (first, from) = (from, last(line, from, &[";"]));
        let typed = &line[from..];
        let list = matches!(self.type_of(of), Some(Type::List(..)));
        if list && !of.table && by.is_none() {
            const DOES: [(&str, &str); 3] = [
                ("add ", "entries it has besides"),
                ("take out ", "entries it has no more"),
                ("{ ", "what an entry has instead"),
            ];
            if typed.starts_with('{') {
                let new = cuts(typed, &[" becomes ", " become "]).into_iter().next();
                if let Some((at, mark)) = new {
                    let from = after(line, from + at + mark.len());
                    return self.entry_typed(of, line, from, most);
                }
                let Some(end) = typed.rfind('}') else {
                    return self.entry_typed(of, line, from, most);
                };
                let end = from + end + 1;
                let from = after(line, end);
                let more = begins("becomes", line[from..].trim_end());
                let gap = if from == end { " " } else { "" };
                let next = format!("{gap}becomes {{ ");
                let next = more.then(|| Meant::new("becomes", next, "and then what"));
                return (from, next.into_iter().collect());
            }
            let each = self.type_of(of).and_then(Type::each);
            let parts = matches!(each, Some(Type::Table(_)));
            // A line does the one or the other, all through.
            let does = match line[first..from].trim_start() {
                "" if parts => &DOES[..],
                before if before.starts_with('{') => &DOES[2..],
                _ => &DOES[..2],
            };
            return match does.iter().find(|d| begins(typed, d.0)) {
                Some((does, _)) => self.entry_typed(of, line, from + does.len(), most),
                None => {
                    let begun = does.iter().filter(|d| begun(typed, d.0));
                    (
                        from,
                        begun
                            .map(|(does, n)| Meant::new(does.trim(), *does, *n))
                            .collect(),
                    )
                }
            };
        }
        // What becomes of an old value.
        if let Some((at, mark)) = cuts(typed, &[" becomes ", " become "]).into_iter().next() {
            let from = after(line, from + at + mark.len());
            return (from, self.told(of, &line[from..], most));
        }
        let (first, from) = (from, last(line, from, &[","]));
        let typed = &line[from..];
        if of.table && begins(typed, "highest ") {
            let from = after(line, from + "highest ".len());
            return (from, self.stays(of, &line[from..]));
        }
        let old = by.unwrap_or(of);
        // A whole value, and then what becomes of it.
        let becomes = if from == first { "becomes " } else { "become " };
        for (at, _) in typed.char_indices().rev().filter(|(_, c)| *c == ' ') {
            let (value, rest) = (&typed[..at], typed[at..].trim_start());
            if !value.trim().is_empty() && begun(rest, becomes) && self.is_one(old, value) {
                let from = line.len() - rest.len();
                return (
                    from,
                    vec![Meant::new(becomes.trim(), becomes, "and then what")],
                );
            }
        }
        let mut out = self.told(old, typed, most.saturating_sub(1));
        if !typed.trim().is_empty() && self.is_one(old, typed) {
            let whole = |m: &Meant| fold(&m.text) == fold(bare(typed));
            let value = match out.iter().position(whole) {
                Some(at) => out.remove(at).plain,
                None => typed.trim().to_owned(),
            };
            let goes_on = format!("{value} {becomes}");
            out.insert(0, Meant::new(format!("{goes_on}…"), goes_on, ""));
        }
        let text = matches!(self.type_of(old), Some(Type::Text));
        if text && !typed.is_empty() && begun(typed, "whole ") {
            out.push(Meant::new("whole", "whole ", "a text that is just so"));
        }
        // Another begins after the first.
        let second = line[..first].trim_end().ends_with(';') && from == first;
        if of.table && second && begun(typed, "highest ") {
            let note = "which of two that become the same";
            let at = if typed.is_empty() { out.len() } else { 0 };
            out.insert(at, Meant::new("highest … stays", "highest ", note));
        }
        (from, out)
    }

    /// An entry that is typed at `from` after `add` or `take out`.
    fn entry_typed(&self, of: &Of, line: &str, from: usize, most: usize) -> Typed {
        let from = last(line, from, &[","]);
        let typed = &line[from..];
        let schema = &self.view.annals.schema;
        let each = self.type_of(of).and_then(Type::each);
        let Some(parts @ Type::Table(_)) = each else {
            return (from, self.values(of, typed, most));
        };
        let named = |typed: &str, open: &str| -> Vec<Meant> {
            let all = parts.parts().filter(|p| !schema.is_noted(p.0));
            let words = all.map(|p| schema.word(p.0).to_lowercase());
            let like = words.filter(|w| fold(w).starts_with(&fold(typed)));
            like.map(|w| Meant::new(w.clone(), format!("{open}{w} = "), ""))
                .collect()
        };
        if !typed.starts_with('{') {
            return (from, named(typed, "{ "));
        }
        if typed.trim_end().ends_with('}') {
            return (line.len(), Vec::new());
        }
        let from = last(line, from + 1, &[","]);
        let typed = &line[from..];
        let Some((name, value)) = typed.split_once('=') else {
            return (from, named(typed, ""));
        };
        let from = line.len() - value.trim_start().len();
        let Some(way) = schema.way(of.kind, &of.name, &[fold(name)]) else {
            return (from, Vec::new());
        };
        let part = Of {
            path: self.named(of.kind, &of.name, &way),
            ..of.clone()
        };
        let typed = &line[from..];
        let mut out = self.values(&part, typed, most.saturating_sub(2));
        if !typed.trim().is_empty() && self.is_one(&part, typed) {
            // The value is whole: the entry is closed, or goes on.
            out.retain(|m| fold(&m.text) != fold(bare(typed)));
            let value = typed.trim();
            let ways = [(" }", "that is all of it"), (", ", "and more of it")];
            let ways = ways.map(|(goes_on, note)| {
                let plain = format!("{value}{goes_on}");
                Meant::new(plain.trim_end(), plain.clone(), note)
            });
            out.splice(0..0, ways);
        }
        (from, out)
    }

    /// The part of a table's entries by which one of two stays.
    fn stays(&self, of: &Of, typed: &str) -> Vec<Meant> {
        let schema = &self.view.annals.schema;
        let one = format!("{}.x", of.name);
        let each = schema.type_of(of.kind, &one, &[]).into_iter();
        let parts = each.flat_map(Type::parts);
        let words = parts.map(|p| schema.word(p.0).to_lowercase());
        let like = words.filter(|w| fold(w).starts_with(&fold(typed)));
        like.map(|w| Meant::new(w.clone(), format!("{w} stays"), ""))
            .collect()
    }

    /// The words of the values of `of`, or, of a table, of what its entries are called.
    fn told(&self, of: &Of, typed: &str, most: usize) -> Vec<Meant> {
        if !of.table {
            return self.values(of, typed, most);
        }
        let keys = self.view.annals.schema.entries_of(of.kind, &of.name);
        let have = |key: i64| {
            let name = keys.and_then(|e| e.name(key))?;
            let entry = format!("{}.{name}", of.name);
            self.counts?.have(of.kind, &entry)
        };
        let all = keys.into_iter();
        let all = all.flat_map(|e| typing::words(e, bare(typed), &have));
        all.take(most)
            .map(|o| Meant::value(&o, quoted(&o.plain), self.view))
            .collect()
    }

    /// The values of `of` a person may mean by `typed`.
    fn values(&self, of: &Of, typed: &str, most: usize) -> Vec<Meant> {
        let path: Vec<String> = of.path.iter().map(|p| fold(p)).collect();
        let spot = Spot {
            path: &path,
            ..Spot::whole(of.kind, &of.name)
        };
        let around = typing::Around {
            row: &|_| None,
            at: self.at,
            counts: self.counts,
            most,
        };
        let all = (self.words).offers(self.view, spot, bare(typed), around);
        // Nothing typed names a thing.
        let (words, things): (Vec<_>, Vec<_>) = all.into_iter().partition(|o| o.item.is_none());
        let things = things.into_iter().filter(|_| !typed.trim().is_empty());
        // Words it has only beside other fields; how many read so isn't known by the number alone.
        let own = self.senses(of).into_iter().flat_map(|(_, e)| {
            let all = typing::words(e, bare(typed), &|_| None).into_iter();
            all.filter(|o| {
                let again = self.meant(of, &quoted(&o.plain)).map(|m| m.0);
                e.value(&o.plain).map(toml::Value::from) == again.ok()
            })
        });
        let all = words.into_iter().chain(own).chain(things);
        all.take(most)
            .map(|o| {
                // A thing by its name, and by its number too where others are called so.
                let plain = match (o.item, self.value(of, &quoted(&o.text))) {
                    (None, _) => quoted(&o.plain),
                    (Some(_), Ok(_)) => quoted(&o.text),
                    (Some(_), Err(_)) => quoted(&format!("{} ({})", o.text, o.plain)),
                };
                Meant::value(&o, plain, self.view)
            })
            .collect()
    }

    /// Whether the values of `of` are told by words, or by the things they name.
    fn is_told(&self, of: &Of) -> bool {
        let path: Vec<String> = of.path.iter().map(|p| fold(p)).collect();
        let spot = Spot {
            path: &path,
            ..Spot::whole(of.kind, &of.name)
        };
        let sort = self.words.sort(self.view, spot, &|_| None);
        !matches!(sort, typing::Sort::Value) || !self.senses(of).is_empty()
    }

    /// Whether `text` is a whole value of `of`.
    fn is_one(&self, of: &Of, text: &str) -> bool {
        // A quote that isn't closed goes on.
        let mut quoted = false;
        let mut last = ' ';
        for c in text.chars() {
            quoted ^= c == '"' && last != '\\';
            last = c;
        }
        if quoted {
            return false;
        }
        if of.table {
            let keys = self.view.annals.schema.entries_of(of.kind, &of.name);
            return keys.is_some_and(|e| e.value(super::plain(text).trim()).is_some());
        }
        self.meant(of, text).is_ok()
    }

    /// The months a person may mean by `typed`, those near this one first.
    fn months(&self, typed: &str) -> Vec<Meant> {
        let annals = self.view.annals;
        let typed = typed.trim().to_lowercase();
        let all = annals.layers.iter().enumerate();
        let mut found: Vec<((u8, usize), Meant)> = all
            .filter(|(at, _)| *at != self.at)
            .filter_map(|(at, l)| {
                let name = month(l);
                let title = l.title.to_lowercase();
                let rank = if name.to_lowercase().starts_with(&typed) {
                    0
                } else if title.split(' ').any(|w| w.starts_with(&typed)) {
                    1
                } else if title.contains(&typed) || l.id.contains(&typed) {
                    2
                } else {
                    return None;
                };
                let own = annals.layer_called(&name) == Ok(at);
                let plain = if own { name.clone() } else { l.id.clone() };
                let meant = Meant::new(name, plain, l.title.clone());
                Some(((rank, at.abs_diff(self.at)), meant))
            })
            .collect();
        found.sort_by_key(|f| f.0);
        found.into_iter().map(|f| f.1).collect()
    }

    /// The fields of what the rule is about that `typed` may name; what is typed for one is what
    /// `plain` makes of its words and of what its values are.
    fn fields(
        &self,
        typed: &str,
        most: usize,
        plain: impl Fn(String, Option<Type<'_>>) -> String,
    ) -> Vec<Meant> {
        let schema = &self.view.annals.schema;
        if fold(typed).is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (word, note) in fields(schema, &self.kinds, typed, true, self.counts) {
            if out.len() >= most {
                break;
            }
            let Ok(of) = self.field(&word) else { continue };
            let kind = self.type_of(&of).or(Some(Type::Text));
            // Of one kind, that needn't be said of each.
            let note = if self.kinds.len() == 1 && self.counts.is_none() {
                String::new()
            } else {
                note
            };
            out.push(Meant::new(word.clone(), plain(word, kind), note));
        }
        out
    }
}

/// Whether `typed` is the beginning of `word`, and not all of it yet.
fn begun(typed: &str, word: &str) -> bool {
    typed.len() < word.len() && begins(word, typed)
}

/// The end of the blanks at `at`.
fn after(line: &str, at: usize) -> usize {
    line.len() - line[at..].trim_start().len()
}

/// Where the last piece begins of what stands at `from`, with `marks` between them.
fn last(line: &str, from: usize, marks: &[&str]) -> usize {
    let cut = cuts(&line[from..], marks).into_iter().next_back();
    after(line, cut.map_or(from, |(at, mark)| from + at + mark.len()))
}

/// `typed` without the quote it begins with.
fn bare(typed: &str) -> &str {
    typed.strip_prefix('"').unwrap_or(typed)
}

/// The bounds of a number that is reckoned at `from`, those that aren't set yet.
fn bounds(line: &str, from: usize) -> Typed {
    let at = last(line, from, &[","]);
    let all = [
        ("at least ", "it never gets lower"),
        ("at most ", "it never gets higher"),
    ];
    if at == from {
        return (line.len(), Vec::new());
    }
    let said = line[from..at].to_lowercase();
    let left = all.iter().filter(|b| !said.contains(b.0));
    let begun = left.filter(|b| begun(&line[at..], b.0));
    (
        at,
        begun
            .map(|(word, note)| Meant::new(word.trim(), *word, *note))
            .collect(),
    )
}
