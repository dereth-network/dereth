//! A field's value as the annals keep it: bytes that say it, the same bytes for the same value, so
//! that two values are compared by their names alone and a list is walked without being copied.

use std::cmp::Ordering;

/// A value read where it is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val<'a> {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(&'a str),
    /// A day or a time, as TOML writes it.
    Time(&'a str),
    List(List<'a>),
    Table(Table<'a>),
}

/// A list of values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List<'a>(&'a [u8]);

impl List<'_> {
    /// The one with nothing in it.
    pub(crate) const NONE: Self = Self(&[]);
}

/// Values by name, in the order of their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table<'a>(&'a [u8]);

const INT: u8 = 1;
const FLOAT: u8 = 2;
const FALSE: u8 = 3;
const TRUE: u8 = 4;
const TEXT: u8 = 5;
const TIME: u8 = 6;
const LIST: u8 = 7;
const TABLE: u8 = 8;

/// `v` as the annals keep it, put after `out`.
pub fn encode(v: &toml::Value, out: &mut Vec<u8>) {
    match v {
        toml::Value::Integer(i) => {
            out.push(INT);
            out.extend(i.to_le_bytes());
        }
        toml::Value::Float(f) => {
            out.push(FLOAT);
            out.extend(f.to_bits().to_le_bytes());
        }
        toml::Value::Boolean(b) => out.push(if *b { TRUE } else { FALSE }),
        toml::Value::String(s) => {
            out.push(TEXT);
            out.extend(s.as_bytes());
        }
        toml::Value::Datetime(d) => {
            out.push(TIME);
            out.extend(d.to_string().as_bytes());
        }
        toml::Value::Array(a) => {
            out.push(LIST);
            for v in a {
                part(out, |out| encode(v, out));
            }
        }
        toml::Value::Table(t) => {
            out.push(TABLE);
            let mut keys: Vec<&String> = t.keys().collect();
            keys.sort_unstable();
            for k in keys {
                part(out, |out| out.extend(k.as_bytes()));
                part(out, |out| encode(&t[k], out));
            }
        }
    }
}

/// The list whose entries are kept as `entries`, as the annals keep it.
#[must_use]
pub fn list_of(entries: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![LIST];
    for e in entries {
        part(&mut out, |out| out.extend(*e));
    }
    out
}

/// What `write` puts after `out`, its length before it.
fn part(out: &mut Vec<u8>, write: impl FnOnce(&mut Vec<u8>)) {
    let at = out.len();
    out.extend([0; 4]);
    write(out);
    let n = crate::intern::small(out.len() - at - 4);
    out[at..at + 4].copy_from_slice(&n.to_le_bytes());
}

/// The first part of `b`, and what is after it.
fn split(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let (n, rest) = b.split_at_checked(4)?;
    rest.split_at_checked(u32::from_le_bytes(n.try_into().ok()?) as usize)
}

fn text(b: &[u8]) -> &str {
    std::str::from_utf8(b).unwrap_or_default()
}

impl<'a> Val<'a> {
    /// The value kept as `b` ([`encode`]).
    #[must_use]
    pub fn read(b: &'a [u8]) -> Self {
        let (tag, rest) = b.split_first().unwrap_or((&FALSE, &[]));
        let word = || u64::from_le_bytes(rest.try_into().unwrap_or_default());
        match *tag {
            INT => Self::Int(word().cast_signed()),
            FLOAT => Self::Float(f64::from_bits(word())),
            TEXT => Self::Text(text(rest)),
            TIME => Self::Time(text(rest)),
            LIST => Self::List(List(rest)),
            TABLE => Self::Table(Table(rest)),
            t => Self::Bool(t == TRUE),
        }
    }

    #[must_use]
    pub fn int(self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(i),
            _ => None,
        }
    }

    /// A number, whole or not.
    #[must_use]
    pub fn number(self) -> Option<f64> {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Self::Int(i) => Some(i as f64),
            Self::Float(f) => Some(f),
            _ => None,
        }
    }

    #[must_use]
    pub fn str(self) -> Option<&'a str> {
        match self {
            Self::Text(s) => Some(s),
            _ => None,
        }
    }

    #[must_use]
    pub fn list(self) -> Option<List<'a>> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }

    #[must_use]
    pub fn table(self) -> Option<Table<'a>> {
        match self {
            Self::Table(t) => Some(t),
            _ => None,
        }
    }

    /// The value as TOML holds it.
    #[must_use]
    pub fn to_toml(self) -> toml::Value {
        match self {
            Self::Int(i) => toml::Value::Integer(i),
            Self::Float(f) => toml::Value::Float(f),
            Self::Bool(b) => toml::Value::Boolean(b),
            Self::Text(s) => toml::Value::String(s.to_owned()),
            Self::Time(s) => s
                .parse()
                .map_or_else(|_| toml::Value::String(s.to_owned()), toml::Value::Datetime),
            Self::List(l) => toml::Value::Array(l.iter().map(Self::to_toml).collect()),
            Self::Table(t) => {
                toml::Value::Table(t.iter().map(|(k, v)| (k.to_owned(), v.to_toml())).collect())
            }
        }
    }

    /// Whether two values are equal as numbers and text are: a list's in order, a table's by name.
    #[must_use]
    pub fn same(self, other: Self) -> bool {
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::List(a), Self::List(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.same(b))
            }
            (Self::Table(a), Self::Table(b)) => {
                a.iter().count() == b.iter().count()
                    && a.iter()
                        .zip(b.iter())
                        .all(|((k, a), (l, b))| k == l && a.same(b))
            }
            (a, b) => a == b,
        }
    }

    /// Two values in the order a sorted column shows them: numbers, then text without regard to
    /// case, then the rest.
    #[must_use]
    pub fn order(self, other: Self) -> Ordering {
        let rank = |v: Self| match v {
            Self::Int(_) | Self::Float(_) => 0,
            Self::Bool(_) => 1,
            Self::Text(_) | Self::Time(_) => 2,
            Self::List(_) => 3,
            Self::Table(_) => 4,
        };
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a.cmp(&b),
            (Self::Bool(a), Self::Bool(b)) => a.cmp(&b),
            (Self::Text(a), Self::Text(b)) => caseless(a, b),
            (Self::Time(a), Self::Time(b)) => a.cmp(b),
            (Self::List(a), Self::List(b)) => a.len().cmp(&b.len()),
            (a, b) => match (a.number(), b.number()) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                _ => rank(a).cmp(&rank(b)),
            },
        }
    }

    /// Whether the value holds a number that equals one written otherwise, or isn't equal to
    /// itself: the two zeros, and what is no number.
    pub(crate) fn odd(self) -> bool {
        match self {
            Self::Float(f) => f.is_nan() || (f == 0.0 && f.is_sign_negative()),
            Self::List(l) => l.iter().any(Self::odd),
            Self::Table(t) => t.iter().any(|(_, v)| v.odd()),
            _ => false,
        }
    }
}

/// Whether two texts are the same but for case.
#[must_use]
pub fn same_text(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (!a.is_ascii() && a.to_lowercase() == b.to_lowercase())
}

/// Text in order without regard to case, and with it where that is all that differs.
#[must_use]
pub fn caseless(a: &str, b: &str) -> Ordering {
    let lower = |s: &str| {
        s.bytes()
            .map(|c| c.to_ascii_lowercase())
            .collect::<Vec<u8>>()
    };
    let quick = a
        .bytes()
        .map(|c| c.to_ascii_lowercase())
        .zip(b.bytes().map(|c| c.to_ascii_lowercase()))
        .find(|(x, y)| x != y);
    match quick {
        Some((x, y)) => x.cmp(&y),
        None => lower(a).len().cmp(&lower(b).len()).then_with(|| a.cmp(b)),
    }
}

impl<'a> List<'a> {
    /// Its values, in order.
    pub fn iter(self) -> impl Iterator<Item = Val<'a>> {
        self.parts().map(Val::read)
    }

    /// Each value as it is kept, in order.
    pub fn parts(self) -> impl Iterator<Item = &'a [u8]> {
        let mut rest = self.0;
        std::iter::from_fn(move || {
            let (v, r) = split(rest)?;
            rest = r;
            Some(v)
        })
    }

    #[must_use]
    pub fn len(self) -> usize {
        self.parts().count()
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn get(self, i: usize) -> Option<Val<'a>> {
        self.iter().nth(i)
    }
}

impl<'a> Table<'a> {
    /// Its values and their names, in the order of the names.
    pub fn iter(self) -> impl Iterator<Item = (&'a str, Val<'a>)> {
        self.parts().map(|(k, v)| (k, Val::read(v)))
    }

    /// Each value as it is kept, with its name, in the order of the names.
    pub fn parts(self) -> impl Iterator<Item = (&'a str, &'a [u8])> {
        let mut rest = self.0;
        std::iter::from_fn(move || {
            let (k, r) = split(rest)?;
            let (v, r) = split(r)?;
            rest = r;
            Some((text(k), v))
        })
    }

    #[must_use]
    pub fn get(self, name: &str) -> Option<Val<'a>> {
        self.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(text: &str) -> (toml::Value, Vec<u8>) {
        let t: toml::Table = format!("v = {text}").parse().unwrap();
        let mut b = Vec::new();
        encode(&t["v"], &mut b);
        (t["v"].clone(), b)
    }

    #[test]
    fn a_value_comes_back_as_it_was() {
        for text in [
            "0",
            "-1",
            "9223372036854775807",
            "0.5",
            "-0.0",
            "true",
            "false",
            "\"\"",
            "\"Ulgrim's \\\"stein\\\"\"",
            "2003-06-10",
            "2003-06-10T12:00:00Z",
            "[]",
            "[1, 2.5, \"three\"]",
            "[{ class = 1, stack = 2 }, { class = 3 }]",
            "{}",
            "{ b = 1, a = { c = [true] } }",
        ] {
            let (v, b) = kept(text);
            assert_eq!(Val::read(&b).to_toml(), v, "{text}");
        }
    }

    #[test]
    fn a_table_is_kept_by_its_names_whatever_order_they_are_written_in() {
        assert_eq!(kept("{ a = 1, b = 2 }").1, kept("{ b = 2, a = 1 }").1);
        assert_ne!(kept("{ a = 1, b = 2 }").1, kept("{ a = 2, b = 1 }").1);
    }

    #[test]
    fn a_list_and_a_table_are_walked_where_they_are_kept() {
        let (_, b) = kept("[{ class = 7, stack = 2 }, { class = 9 }]");
        let l = Val::read(&b).list().unwrap();
        assert_eq!(l.len(), 2);
        let classes: Vec<i64> = l
            .iter()
            .filter_map(|e| e.table()?.get("class")?.int())
            .collect();
        assert_eq!(classes, [7, 9]);
        assert!(l.get(1).unwrap().table().unwrap().get("stack").is_none());
        assert!(l.get(2).is_none());
    }

    #[test]
    fn the_two_zeros_are_one_number_written_two_ways() {
        let ((_, a), (_, b)) = (kept("0.0"), kept("-0.0"));
        assert_ne!(a, b);
        assert!(Val::read(&a).same(Val::read(&b)));
        assert!(Val::read(&b).odd() && !Val::read(&a).odd());
        let ((_, a), (_, b)) = (kept("[{ x = 0.0 }]"), kept("[{ x = -0.0 }]"));
        assert!(Val::read(&a).same(Val::read(&b)));
        let (_, n) = kept("nan");
        assert!(!Val::read(&n).same(Val::read(&n)) && Val::read(&n).odd());
    }

    #[test]
    fn a_column_sorts_numbers_then_text_without_case() {
        let mut texts = ["\"b\"", "\"A\"", "2", "1.5", "\"a\"", "\"ab\""].map(|t| kept(t).1);
        texts.sort_by(|a, b| Val::read(a).order(Val::read(b)));
        let shown: Vec<String> = texts
            .iter()
            .map(|b| Val::read(b).to_toml().to_string())
            .collect();
        assert_eq!(shown, ["1.5", "2", "\"A\"", "\"a\"", "\"ab\"", "\"b\""]);
    }
}
