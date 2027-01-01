//! What the values in a world's rows say, as the server's tools have it at run time (the schema's
//! members beside its `rows`): which enum a number is of, which fields name another item and how,
//! what a person calls an item, and which of an enum's values the game has only with a system of
//! its own. The annals know no game; every rule of one here is read, not written.
//!
//! What isn't there, or isn't understood, is left out: with an older server's schema the annals say
//! less, and nothing wrong.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use dereth_pack::records::{parts, Given, Part, Slot};
use serde_json::Value as Json;

use crate::odds::Odds;
use crate::schema::Kind;
use crate::scores::Scores;
use crate::value::{encode, Table, Val};

/// What a world's values say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meaning {
    enums: BTreeMap<String, Enum>,
    /// The properties of each type, by their numbers.
    properties: BTreeMap<String, Enum>,
    /// The kind of row, and the map of it, whose keys are the properties of each type.
    maps: BTreeMap<String, (u8, String)>,
    /// By kind of row, by its place.
    kinds: Vec<Says>,
    /// The tests of a rule of the world anything here asks, each once.
    rules: Vec<(String, Want)>,
    /// By enum, the values the game hasn't always had, each with the test of the months it has.
    exists: BTreeMap<String, BTreeMap<i64, usize>>,
    /// By kind of row, by its place, the fields that work in the months the game hasn't their value.
    kept: Vec<BTreeSet<String>>,
    /// Items the server makes with no row that says so.
    made: BTreeSet<String>,
    /// Each era's own rules, by the names of the rules row's fields, as the annals keep values.
    eras: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    /// What the server goes by where neither a world nor its era says.
    server: BTreeMap<String, Vec<u8>>,
}

/// What a kind of row's values say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Says {
    places: Vec<Place>,
    /// The places in the field called so.
    exact: HashMap<String, Vec<usize>>,
    /// The places in any field of the table called so.
    any: HashMap<String, Vec<usize>>,
    /// What a person calls an item, the first whose fields the row sets.
    pub titles: Vec<Title>,
    pub echoes: Vec<Echo>,
    /// The tables a person says as one number.
    pub scores: Scores,
    /// What one says and does to a player.
    pub talks: Option<Talks>,
    /// The lists whose entries are drawn, by their fields, and how likely each is.
    pub odds: HashMap<String, Odds>,
    /// How a treasure of the kind is rolled.
    pub rolls: Option<Rolls>,
    pub stands: Option<Stands>,
    pub leads: Option<Leads>,
    /// When one of the kind trades with people where it stands.
    pub trades: Option<Vec<Test>>,
    /// For a kind whose items are there for nothing unless something gives them: when one is so.
    pub given: Option<Vec<Test>>,
    /// The field without which one of the kind has no model, and can't be in the game.
    pub body: Option<String>,
    /// What one is only half made without.
    pub needs: Vec<Need>,
    /// The field with the name the game finds one by, which no two of the kind may share.
    pub own_name: Option<String>,
    /// Which of the kind the game makes characters from.
    pub characters: Option<Characters>,
}

/// The things of a kind that the game makes the characters of people from, by the names it finds
/// them by, in small letters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Characters {
    players: BTreeSet<String>,
    /// Those of the people who run the server.
    staff: BTreeSet<String>,
    /// The fields that give a character powers over others.
    pub powers: BTreeSet<String>,
}

impl Characters {
    fn read(c: &Json) -> Option<Self> {
        let all = |of: &str| -> Option<BTreeSet<String>> {
            let all = c[of].as_array()?.iter();
            all.map(|n| n.as_str().map(str::to_owned)).collect()
        };
        Some(Self {
            players: all("players")?,
            staff: all("staff")?,
            powers: all("powers")?,
        })
    }

    /// Whose characters are made from the thing the game finds by `name`: staff's, or (`false`)
    /// players'; nobody's, mostly.
    #[must_use]
    pub fn whose(&self, name: &str) -> Option<bool> {
        let name = name.to_lowercase();
        let staff = self.staff.contains(&name);
        (staff || self.players.contains(&name)).then_some(staff)
    }
}

/// Something a thing is only half made without.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    /// The field it is in, or the table one entry of which will do.
    pub field: String,
    is_table: bool,
    /// What the field has to be; without, anything will do.
    want: Option<Want>,
    /// When one needs it.
    when: Vec<Test>,
    /// What spares one of it: a field that is written to be one of these. One left out isn't.
    unless: Vec<(String, Vec<Plain>)>,
    /// What is wrong with one without it, and with several: `{field}` is what the field is called.
    pub says: [String; 2],
}

impl Need {
    /// The fields it looks at, or the starts of their names.
    pub(crate) fn asks(&self, name: &str) -> bool {
        let own = match self.is_table {
            true => self.is_in(name),
            false => name == self.field,
        };
        let spares = self.unless.iter().any(|(f, _)| f == name);
        own || spares || self.when.iter().any(|t| t.field() == Some(name))
    }

    /// Whether the field `name` is an entry of its table.
    fn is_in(&self, name: &str) -> bool {
        let rest = name.strip_prefix(self.field.as_str());
        self.is_table && rest.is_some_and(|r| r.starts_with('.'))
    }

    /// Whether a thing lacks it whose fields `row` gives, and that has the fields `names`.
    pub(crate) fn is_lacked<'r, 'n>(
        &self,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        mut names: impl Iterator<Item = &'n str>,
    ) -> bool {
        if !self.when.iter().all(|t| t.holds(None, row, &|_| false)) {
            return false;
        }
        let is = |f: &str, any: &[Plain]| row(f).is_some_and(|v| any.iter().any(|p| p.val() == v));
        if self.unless.iter().any(|(f, any)| is(f, any)) {
            return false;
        }
        let v = row(&self.field);
        let has = match (&self.want, self.is_table) {
            (_, true) => names.any(|n| self.is_in(n)),
            (Some(want), _) => want.takes(v),
            (None, _) => v.is_some(),
        };
        !has
    }
}

/// The values at one path of a kind's rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The way to them from their field's value.
    way: Vec<Step>,
    /// Whether the name of the field itself is the value: a table's key.
    pub key: bool,
    /// What one says: the first of these whose tests hold.
    pub(crate) says: Vec<Saying>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// Each entry of a list.
    Each,
    /// Each value of a table.
    Any,
    Name(String),
}

/// A step taken on the way to a value: an entry of a list, or a name in a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hop<'a> {
    Entry(usize),
    Under(&'a str),
}

/// Something a value may say, and when it does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Saying {
    pub what: What,
    pub when: Vec<Test>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum What {
    /// A value of the enum: its number, or its name where the row holds text.
    Enum(String),
    /// The number of a property of the type.
    Property(String),
    /// A value of the property of the type `of` whose number is in the field `at` beside it.
    ValueOf { of: String, at: Beside },
    /// An item, by its name.
    Names(Naming),
}

/// A field beside a value: in the table it is in, or of its row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Beside {
    Here(String),
    Row(String),
}

/// How a value names an item.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Naming {
    /// Its name, in each form it may have: the item is the first of these the world has.
    pub forms: Vec<Form>,
    /// Where text's name ends.
    until: Option<char>,
    /// Only these values, each standing for another.
    stand_for: Option<BTreeMap<i64, i64>>,
    /// Names there need be no item of.
    pub known: BTreeSet<String>,
    /// What the row and the item named must write the same.
    pub alike: Option<String>,
    /// Whether the item is had from here.
    pub gives: bool,
    /// Whether nothing is wrong with a name no item has.
    pub loose: bool,
    /// Whether the server refuses a world where no item has the name.
    pub refused: bool,
    /// The enum whose words say what stands there where the world has no such item.
    pub own: Option<String>,
    /// Of a cell, where the point in it is said.
    pub point: Option<PointOf>,
}

/// Where the point is said that is meant in a cell: in one field, a list of three numbers, or in
/// three, one for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PointOf {
    List(String),
    Each([String; 3]),
}

impl PointOf {
    fn read(s: &Json) -> Option<Self> {
        if let Some(field) = s.as_str() {
            return Some(Self::List(field.to_owned()));
        }
        let all = s.as_array()?.iter();
        let all: Vec<String> = all.filter_map(Json::as_str).map(str::to_owned).collect();
        Some(Self::Each(all.try_into().ok()?))
    }

    /// The point, in what `field` gives for the names of the fields it is in. A number that isn't
    /// said is nought.
    pub fn of<'v>(&self, field: &dyn Fn(&str) -> Option<Val<'v>>) -> Option<[f64; 3]> {
        match self {
            Self::List(name) => {
                let all: Vec<f64> = field(name)?.list()?.iter().map_while(Val::number).collect();
                all.try_into().ok()
            }
            Self::Each(names) => {
                let number = |name: &String| field(name).and_then(Val::number);
                Some(names.each_ref().map(|name| number(name).unwrap_or(0.0)))
            }
        }
    }
}

/// A way an item's name is written: a value between two texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Form {
    /// The kind of item called so; `None` for a name rows share and none sets.
    pub kind: Option<u8>,
    before: String,
    /// How the value is written, as a pattern's slot says it.
    shift: u32,
    spec: String,
    after: String,
}

/// Something asked of a row before a meaning is its value's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Test {
    Field(Beside, Want),
    /// A rule of the world, by its place in [`Meaning::rules`].
    Rule(usize),
}

/// What a test wants a value to be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Want {
    Is(Vec<Plain>),
    Not(Vec<Plain>),
    Has(i64),
    Lacks(i64),
}

/// A value of the schema's, as a row may hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Plain {
    Number(i64),
    Text(String),
    Bool(bool),
}

/// Text with a row's fields in it, for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Title(pub Vec<Piece>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Text(String),
    /// What a person calls the item the field names.
    TitleOf(String),
    /// What a person calls the field's value.
    WordOf(String),
    /// The field's value, as a slot of these writes it.
    Field {
        field: String,
        index: Option<usize>,
        shift: u32,
        spec: String,
    },
}

/// A field whose text says the title of the item another field names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Echo {
    pub field: String,
    pub of: String,
    /// Words either may leave unsaid, as [`fold`] has them.
    pub apart: BTreeSet<String>,
    pub when: Vec<Test>,
}

/// Where a kind's rows say what one says and does to a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talks {
    /// The list with it.
    pub field: String,
    /// The kind of item a player's quests are, by its place.
    pub quests: Option<u8>,
}

/// How what a treasure makes is drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rolls {
    /// The kind, by its place, that is rolled instead of it where one has the same number.
    pub after: Option<u8>,
    /// What it may make in turn, each with a chance and an amount of its own.
    pub gives: Vec<Gives>,
}

/// Some things a treasure may make: the fields that say how likely, in percent, and how many, and
/// what they are, one and several of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gives {
    pub chance: String,
    pub least: String,
    pub most: String,
    pub what: [String; 2],
}

impl Rolls {
    fn read(doc: &Json, kinds: &[Kind]) -> Option<Self> {
        doc.as_object()?;
        let gives = doc["gives"].as_array().into_iter().flatten();
        let gives = gives.filter_map(|g| {
            let text = |f: &str| g[f].as_str().map(str::to_owned);
            let what = |i: usize| g["what"][i].as_str().map(str::to_owned);
            Some(Gives {
                chance: text("chance")?,
                least: text("least")?,
                most: text("most")?,
                what: [what(0)?, what(1)?],
            })
        });
        Some(Self {
            after: (0..)
                .zip(kinds)
                .find(|(_, k)| doc["after"].as_str() == Some(&k.name))
                .map(|k| k.0),
            gives: gives.collect(),
        })
    }
}

/// Where a kind's rows stand, and what stands there: two of one at one spot are one too many.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stands {
    pub cell: String,
    pub at: String,
    pub what: String,
    /// Of the item that stands there, when two may share a spot.
    pub unless: Vec<Test>,
}

/// How the items of a kind lead to a place and say what it is called.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Leads {
    /// One says itself where to.
    To {
        /// The field with the place, and what of it is the cell and the point in it.
        field: String,
        cell: String,
        at: String,
        names: PlaceNames,
    },
    /// One leads where the class does whose number it has in this field, and is called what the
    /// place is.
    As(String),
    /// One says where to go from what stands as a class: the one that has the number it has in the
    /// field `of` in its own field `by`. The place is called what the class is, with that number.
    From {
        of: String,
        by: String,
        cell: String,
        point: PointOf,
    },
    /// One takes whoever it is used on to its own cell and point, when it is of one of these sorts:
    /// its rows don't say of which it is, but the client's files do.
    Sends {
        cell: String,
        point: PointOf,
        sorts: Vec<i64>,
        names: PlaceNames,
    },
}

/// What of the title of a thing that leads to a place is the place's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlaceNames {
    /// Words that may stand before it and behind it: of each, the first that do are left out.
    before: Vec<Vec<String>>,
    after: Vec<Vec<String>>,
    /// Words with which something else begins, such as from where one is sent.
    until: Vec<Vec<String>>,
    /// Words that say a way, and no place: what has one has no name of a place.
    ways: BTreeSet<String>,
}

impl PlaceNames {
    fn read(s: &Json) -> Self {
        let all = |f: &str| {
            let all = s[f].as_array().into_iter().flatten();
            let words = |t: &str| t.split_whitespace().map(fold).collect();
            all.filter_map(Json::as_str).map(words).collect()
        };
        let ways: Vec<Vec<String>> = all("ways");
        Self {
            before: all("before"),
            after: all("after"),
            until: all("until"),
            ways: ways.into_iter().flatten().collect(),
        }
    }

    /// The name of the place in `title`, when it has one.
    pub fn of(&self, title: &str) -> Option<String> {
        let words: Vec<&str> = title.split_whitespace().collect();
        let folded: Vec<String> = words.iter().map(|w| fold(w)).collect();
        let (mut from, mut to) = (0, words.len());
        if let Some(b) = self.before.iter().find(|b| folded.starts_with(b)) {
            from = b.len();
        }
        let mut ends =
            (from..to).filter(|i| self.until.iter().any(|u| folded[*i..].starts_with(u)));
        to = ends.next().unwrap_or(to);
        if let Some(a) = self.after.iter().find(|a| folded[from..to].ends_with(a)) {
            to -= a.len();
        }
        if folded[from..to].iter().any(|w| self.ways.contains(w)) {
            return None;
        }
        let name = words[from..to].join(" ");
        Some(name.trim_end_matches('.').to_owned()).filter(|n| !n.is_empty())
    }
}

/// The enums whose values people know by the names rows write: what an emote is done for, and what
/// it does. They're found by their other words too.
const KNOWN: [&str; 2] = ["EmoteCategory", "EmoteType"];
/// How such a word ends for what the server does nothing for.
const IDLE: &str = " with no effect";

/// An enum's values, each with the name rows write and the word a person reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Enum {
    /// Whether a value is any set of them, each a bit or several.
    pub flags: bool,
    values: BTreeMap<i64, (String, String)>,
    /// What else a value is called, where its word is its name.
    also: BTreeMap<i64, String>,
    /// The values by their names and words, as [`fold`] has them.
    found: HashMap<String, i64>,
}

impl Enum {
    /// One that goes by the names rows write.
    fn known(values: &Json, words: &Json) -> Self {
        let mut out = Self::read(values, words, false);
        for (v, (name, word)) in &mut out.values {
            let shown = match word.ends_with(IDLE) {
                true => format!("{name} (no effect)"),
                false => name.clone(),
            };
            out.found.entry(fold(&shown)).or_insert(*v);
            out.also.insert(*v, std::mem::replace(word, shown));
        }
        out
    }

    fn read(values: &Json, words: &Json, flags: bool) -> Self {
        let mut out = Self {
            flags,
            ..Self::default()
        };
        for (n, name) in values.as_object().into_iter().flatten() {
            let (Ok(v), Some(name)) = (n.parse(), name.as_str()) else {
                continue;
            };
            let word = words[n.as_str()]
                .as_str()
                .map_or_else(|| spaced(name), str::to_owned);
            out.values.insert(v, (name.to_owned(), word));
        }
        // Of two values of one word, the first is the one it finds; a name finds its own.
        for (v, (_, word)) in out.values.iter().rev() {
            out.found.insert(fold(word), *v);
        }
        for (v, (name, _)) in &out.values {
            out.found.insert(fold(name), *v);
        }
        out
    }

    /// Every value, and what a person calls it.
    pub fn all(&self) -> impl Iterator<Item = (i64, &str)> {
        self.values.iter().map(|(v, (_, word))| (*v, word.as_str()))
    }

    /// The name of `value` as rows write it, when one of them is called so.
    #[must_use]
    pub fn name(&self, value: i64) -> Option<&str> {
        self.values.get(&value).map(|v| v.0.as_str())
    }

    /// What a person calls `value`: of a set of flags, each of them. The number, when it is none.
    #[must_use]
    pub fn word(&self, value: i64) -> String {
        // A row holds the highest of 32 bits as the sign of a number.
        let value = if i32::try_from(value).is_ok() && value < 0 {
            value & 0xFFFF_FFFF
        } else {
            value
        };
        if let Some((_, word)) = self.values.get(&value) {
            return word.clone();
        }
        if !self.flags || value <= 0 {
            return value.to_string();
        }
        let mut left = value;
        let mut words = Vec::new();
        for (v, (_, word)) in self.values.iter().rev() {
            if *v > 0 && left & v == *v {
                left -= v;
                words.push(word.clone());
            }
        }
        words.reverse();
        if left != 0 {
            words.push(left.to_string());
        }
        words.join(", ")
    }

    /// The value a person calls `text`: by its word or its name, whatever its case and spaces, by
    /// many of it (`Bows`), or by its number; of a set of flags, the ones between commas together.
    #[must_use]
    pub fn value(&self, text: &str) -> Option<i64> {
        let one = |t: &str| {
            let t = t.trim();
            let said = fold(t);
            self.found
                .get(&said)
                .or_else(|| self.found.get(said.strip_suffix('s')?))
                .copied()
                .or_else(|| t.parse().ok())
                .or_else(|| i64::from_str_radix(t.strip_prefix("0x")?, 16).ok())
        };
        one(text).or_else(|| {
            (self.flags && text.contains(',')).then(|| {
                text.split(',')
                    .map(one)
                    .try_fold(0, |all, v| Some(all | v?))
            })?
        })
    }

    /// The words a person most likely means by `text`, which none is called: those that take the
    /// fewest letters to put right.
    #[must_use]
    pub fn near(&self, text: &str) -> Vec<&str> {
        let said: Vec<char> = fold(text).chars().collect();
        let most = said.len().div_ceil(4);
        let far = |word: &str| -> usize {
            // How many letters lie between what was typed and any start of the word.
            let mut row: Vec<usize> = (0..=said.len()).collect();
            let mut least = said.len();
            for (n, w) in word.chars().enumerate() {
                let mut last = std::mem::replace(&mut row[0], n + 1);
                for (i, c) in said.iter().enumerate() {
                    let with = last + usize::from(*c != w);
                    last = row[i + 1];
                    row[i + 1] = with.min(last + 1).min(row[i] + 1);
                }
                // A start says less than the whole word.
                least = least.min(row[said.len()]);
            }
            least * 4 + word.chars().count().abs_diff(said.len()).min(3)
        };
        let all = self.values.values().map(|(_, word)| word.as_str());
        let mut all: Vec<(usize, &str)> = all.map(|w| (far(&fold(w)), w)).collect();
        all.sort_unstable();
        all.dedup();
        let best = all.first().map_or(0, |b| b.0);
        if best / 4 > most || said.is_empty() {
            return Vec::new();
        }
        let near = all.into_iter().take_while(|w| w.0 == best);
        near.map(|w| w.1).collect()
    }

    /// What there is to say to one who calls a value of `field` `text`, which none is called.
    #[must_use]
    pub(crate) fn never(&self, field: &str, text: &str) -> String {
        let near = self.near(text);
        let near = &near[..near.len().min(3)];
        match near.split_last() {
            None => format!("{text} isn't a valid {field}"),
            Some((last, [])) => format!("{text} isn't a valid {field}. Did you mean {last}?"),
            Some((last, more)) => format!(
                "{text} isn't a valid {field}. Did you mean {} or {last}?",
                more.join(", ")
            ),
        }
    }

    /// What else `value` is called, by which it can be looked for.
    #[must_use]
    pub fn also(&self, value: i64) -> Option<&str> {
        self.also.get(&value).map(String::as_str)
    }

    /// Every value, in order, with its name and its word.
    pub fn iter(&self) -> impl Iterator<Item = (i64, &str, &str)> {
        self.values
            .iter()
            .map(|(v, (name, word))| (*v, name.as_str(), word.as_str()))
    }
}

/// `text` as it is looked for: its letters and digits, without regard to case.
#[must_use]
pub fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether [`fold`] makes `folded` of `text`, without making it.
#[must_use]
pub fn folds_to(text: &str, folded: &str) -> bool {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .eq(folded.chars())
}

/// A name written together, as words: `MissileWeapons` is `Missile Weapons`. What is in words
/// already stays as it is.
#[must_use]
pub fn spaced(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, now) in c.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| c[b]);
        let starts = match before {
            Some(b) if !b.is_alphanumeric() => false,
            // The last of several capitals starts the word it is written with.
            Some(b) if now.is_uppercase() => {
                !b.is_uppercase() || c.get(i + 1).is_some_and(|a| a.is_lowercase())
            }
            Some(b) => now.is_ascii_digit() && b.is_alphabetic(),
            None => false,
        };
        if starts {
            out.push(' ');
        }
        out.push(if *now == '_' { ' ' } else { *now });
    }
    out
}

impl Plain {
    fn read(v: &Json) -> Option<Self> {
        match v {
            Json::Bool(b) => Some(Self::Bool(*b)),
            Json::Number(n) => n.as_i64().map(Self::Number),
            Json::String(s) => Some(Self::Text(s.clone())),
            _ => None,
        }
    }

    /// The value as the annals read one.
    pub(crate) fn val(&self) -> Val<'_> {
        match self {
            Self::Number(n) => Val::Int(*n),
            Self::Text(t) => Val::Text(t),
            Self::Bool(b) => Val::Bool(*b),
        }
    }

    /// Whether `v` is it; a field left out is 0, no and empty.
    fn is(&self, v: Option<Val<'_>>) -> bool {
        match (self, v) {
            (_, Some(v)) => self.val() == v,
            (Self::Number(n), None) => *n == 0,
            (Self::Text(t), None) => t.is_empty(),
            (Self::Bool(b), None) => !b,
        }
    }
}

impl Want {
    fn read(t: &Json) -> Option<Self> {
        let all =
            |v: &Json| -> Option<Vec<Plain>> { v.as_array()?.iter().map(Plain::read).collect() };
        if let Some(v) = t.get("is") {
            return all(v).map(Self::Is);
        }
        if let Some(v) = t.get("not") {
            return all(v).map(Self::Not);
        }
        if let Some(v) = t.get("has") {
            return v.as_i64().map(Self::Has);
        }
        t.get("lacks")?.as_i64().map(Self::Lacks)
    }

    /// Whether `v`, a field's value or `None` of one left out, is wanted.
    pub(crate) fn takes(&self, v: Option<Val<'_>>) -> bool {
        let bits = || v.and_then(Val::int).unwrap_or(0);
        match self {
            Self::Is(any) => any.iter().any(|p| p.is(v)),
            Self::Not(none) => !none.iter().any(|p| p.is(v)),
            Self::Has(b) => bits() & b != 0,
            Self::Lacks(b) => bits() & b == 0,
        }
    }
}

impl Naming {
    /// The name `v` gives an item in the form at `form`, written to `out`; `false` for a value that
    /// names nothing: 0, empty text, or one that isn't of those that mean something here.
    pub(crate) fn name(&self, form: usize, v: Val<'_>, out: &mut String) -> bool {
        out.clear();
        let given = match v {
            Val::Int(0) => return false,
            Val::Int(n) => match &self.stand_for {
                Some(all) => match all.get(&n) {
                    Some(n) => Given::Number(*n),
                    None => return false,
                },
                None => Given::Number(n),
            },
            Val::Text(t) => {
                let t = self.until.map_or(t, |c| t.split(c).next().unwrap_or(t));
                if t.trim().is_empty() {
                    return false;
                }
                Given::Text(t)
            }
            _ => return false,
        };
        self.forms[form].write(given, out)
    }

    /// The kinds of row whose items it names, each with the place of its form.
    pub(crate) fn kinds(&self) -> impl Iterator<Item = (usize, u8)> + '_ {
        let all = self.forms.iter().enumerate();
        all.filter_map(|(n, f)| Some((n, f.kind?)))
    }

    /// The number that names the item called `name` in the form at `form`: [`Naming::name`] the
    /// other way around. `None` where text does, or a number that says more than the name.
    pub(crate) fn number(&self, form: usize, name: &str) -> Option<i64> {
        let f = self.forms.get(form).filter(|f| f.shift == 0)?;
        let own = name.strip_prefix(&f.before)?.strip_suffix(&f.after)?;
        let n = if f.spec.ends_with(['X', 'x']) {
            let digits = own.strip_prefix("0x").or(own.strip_prefix("0X"));
            i64::from_str_radix(digits.unwrap_or(own), 16).ok()?
        } else {
            own.parse().ok()?
        };
        match &self.stand_for {
            Some(all) => all.iter().find(|(_, v)| **v == n).map(|(k, _)| *k),
            None => Some(n),
        }
    }

    /// Whether a value names its item in the form at `form` and says no more than that.
    pub(crate) fn is_whole(&self, form: usize) -> bool {
        self.forms.get(form).is_some_and(|f| f.shift == 0)
    }

    /// Whether something is wrong when the world has nothing called `name`: not with a name that
    /// rows share, nor with one the server knows, or does without.
    pub(crate) fn needs(&self, name: &str) -> bool {
        self.forms.iter().any(|f| f.kind.is_some()) && !self.loose && !self.known.contains(name)
    }

    /// Whether `v` is one of the values that name something here.
    fn takes(&self, v: Val<'_>) -> bool {
        match (&self.stand_for, v) {
            (Some(all), Val::Int(n)) => all.contains_key(&n),
            (Some(_), _) => false,
            (None, _) => true,
        }
    }
}

impl Place {
    /// Each value of the place in its field's value `v`: with the table it is in, when that is
    /// inside the field, and the steps that led to it.
    pub(crate) fn each<'a>(
        &self,
        v: Val<'a>,
        see: &mut impl FnMut(Val<'a>, Option<Table<'a>>, &[Hop<'a>]),
    ) {
        fn go<'a>(
            way: &[Step],
            v: Val<'a>,
            table: Option<Table<'a>>,
            hops: &mut Vec<Hop<'a>>,
            see: &mut impl FnMut(Val<'a>, Option<Table<'a>>, &[Hop<'a>]),
        ) {
            let Some((step, rest)) = way.split_first() else {
                return see(v, table, hops);
            };
            match step {
                Step::Each => {
                    for (i, e) in v.list().into_iter().flat_map(|l| l.iter().enumerate()) {
                        hops.push(Hop::Entry(i));
                        go(rest, e, table, hops, see);
                        hops.pop();
                    }
                }
                Step::Any => {
                    for (k, e) in v.table().into_iter().flat_map(Table::iter) {
                        hops.push(Hop::Under(k));
                        go(rest, e, v.table(), hops, see);
                        hops.pop();
                    }
                }
                Step::Name(n) => {
                    if let Some(e) = v.table().and_then(|t| t.get(n)) {
                        go(rest, e, v.table(), hops, see);
                    }
                }
            }
        }
        go(&self.way, v, None, &mut Vec::new(), see);
    }

    /// The way to a value of the place in the field `field`, by the steps that led to it:
    /// `emote[2].action[5].message`.
    pub(crate) fn path(&self, field: &str, hops: &[Hop<'_>]) -> String {
        let mut out = field.to_owned();
        let mut hops = hops.iter();
        for step in &self.way {
            match step {
                Step::Name(n) => {
                    out.push('.');
                    out.push_str(n);
                }
                Step::Each | Step::Any => match hops.next() {
                    Some(Hop::Entry(i)) => out.push_str(&format!("[{i}]")),
                    Some(Hop::Under(k)) => {
                        out.push('.');
                        out.push_str(k);
                    }
                    None => {}
                },
            }
        }
        out
    }

    /// Whether its values are their fields' own: not in a list or a table inside them.
    pub(crate) fn is_whole(&self) -> bool {
        self.way.is_empty()
    }

    /// Whether its values are where `path`, names as [`fold`] has them, leads in their field's
    /// value: into a table by name, into every entry of a list.
    pub(crate) fn leads(&self, path: &[String]) -> bool {
        let steps = self.way.iter().filter(|s| **s != Step::Each);
        let mut names = path.iter();
        let mut is = |step: &Step| match (step, names.next()) {
            (Step::Name(n), Some(said)) => folds_to(n, said),
            (Step::Any, Some(_)) => true,
            _ => false,
        };
        for step in steps {
            if !is(step) {
                return false;
            }
        }
        names.next().is_none()
    }

    /// Whether whatever a value of it says is a value of an enum's.
    pub(crate) fn is_of_enums(&self) -> bool {
        let of = |s: &Saying| matches!(s.what, What::Enum(_) | What::Property(_));
        self.says.iter().all(of)
    }

    /// Whether a value of it may be a property's: then it says what the property's own do.
    pub(crate) fn is_property(&self) -> bool {
        let of = |s: &Saying| matches!(s.what, What::ValueOf { .. });
        self.says.iter().any(of)
    }

    /// Whether a value of it may say something `pick` takes, a property's value as the property's
    /// own would.
    pub(crate) fn may(&self, meaning: &Meaning, pick: &dyn Fn(&What) -> bool) -> bool {
        self.says.iter().any(|s| match &s.what {
            What::ValueOf { of, .. } => {
                let map = meaning.maps.get(of);
                let kind = map.and_then(|(k, _)| meaning.kind(*k));
                let own = kind.into_iter().zip(map).flat_map(|(k, (_, map))| {
                    let inside = move |f: &str| f.split_once('.').is_some_and(|(m, _)| m == map);
                    let exact = k.exact.iter().filter(move |(f, _)| inside(f));
                    exact.flat_map(|(_, p)| p).filter_map(|p| k.places.get(*p))
                });
                own.flat_map(|p| &p.says).any(|s| pick(&s.what))
            }
            what => pick(what),
        })
    }

    /// The other fields of its row that what it says of a value hangs on.
    pub(crate) fn asks_row(&self) -> impl Iterator<Item = &str> {
        self.says.iter().flat_map(|s| {
            let stat = match &s.what {
                What::ValueOf { at, .. } => Some(at),
                _ => None,
            };
            let tests = s.when.iter().filter_map(|t| match t {
                Test::Field(f, _) => Some(f),
                Test::Rule(_) => None,
            });
            stat.into_iter().chain(tests).filter_map(|f| match f {
                Beside::Row(f) => Some(f.as_str()),
                Beside::Here(_) => None,
            })
        })
    }

    /// The tests of a rule of the world that what it says of a value hangs on.
    pub(crate) fn asks_rules(&self) -> impl Iterator<Item = usize> + '_ {
        let all = self.says.iter().flat_map(|s| &s.when);
        all.filter_map(|t| match t {
            Test::Rule(n) => Some(*n),
            Test::Field(..) => None,
        })
    }

    /// What `v`, in the table `beside`, says, in a row whose fields `row` gives where the rule
    /// tests `rule` says hold do.
    pub(crate) fn said<'r>(
        &self,
        v: Val<'_>,
        beside: Option<Table<'_>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        rule: &dyn Fn(usize) -> bool,
    ) -> Option<&Saying> {
        self.says
            .iter()
            .find(|s| s.takes(v) && s.when.iter().all(|t| t.holds(beside, row, rule)))
    }
}

impl Saying {
    /// Whether `v` is a value it says something of.
    pub(crate) fn takes(&self, v: Val<'_>) -> bool {
        match &self.what {
            What::Names(n) => n.takes(v),
            _ => true,
        }
    }

    /// How it names an item, when that is what it says.
    pub(crate) fn naming(&self) -> Option<&Naming> {
        match &self.what {
            What::Names(n) => Some(n),
            _ => None,
        }
    }
}

impl Beside {
    /// The field's number, in the table `here` or the row whose fields `row` gives.
    pub(crate) fn int<'r>(
        &self,
        here: Option<Table<'_>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
    ) -> Option<i64> {
        match self {
            Self::Here(f) => here?.get(f)?.int(),
            Self::Row(f) => row(f)?.int(),
        }
    }
}

impl Test {
    /// The field of the row it asks of.
    pub(crate) fn field(&self) -> Option<&str> {
        match self {
            Self::Field(Beside::Row(f), _) => Some(f),
            _ => None,
        }
    }

    /// The part it asks of beside the value, in the same entry.
    pub(crate) fn here(&self) -> Option<&str> {
        match self {
            Self::Field(Beside::Here(f), _) => Some(f),
            _ => None,
        }
    }

    /// The bit it wants a part beside the value to have, and that part.
    pub(crate) fn bit(&self) -> Option<(&str, i64)> {
        match self {
            Self::Field(Beside::Here(f), Want::Has(bit)) => Some((f, *bit)),
            _ => None,
        }
    }

    pub(crate) fn holds<'r>(
        &self,
        beside: Option<Table<'_>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        rule: &dyn Fn(usize) -> bool,
    ) -> bool {
        match self {
            Self::Field(Beside::Here(f), want) => want.takes(beside.and_then(|t| t.get(f))),
            Self::Field(Beside::Row(f), want) => want.takes(row(f)),
            Self::Rule(n) => rule(*n),
        }
    }
}

impl Meaning {
    /// What the schema `doc` says of the values in the rows of `kinds`.
    pub(crate) fn read(doc: &Json, kinds: &[Kind]) -> Self {
        let strings = |v: &Json| -> BTreeSet<String> {
            let all = v.as_array().into_iter().flatten();
            all.filter_map(Json::as_str).map(str::to_owned).collect()
        };
        let object = |v: &Json| v.as_object().cloned().unwrap_or_default();
        let flags = strings(&doc["flags"]);
        let mut out = Self::default();
        for (name, values) in object(&doc["enums"]) {
            let words = &doc["words"][&name];
            let e = match KNOWN.contains(&name.as_str()) {
                true => Enum::known(&values, words),
                false => Enum::read(&values, words, flags.contains(&name)),
            };
            out.enums.insert(name, e);
        }
        for (name, values) in object(&doc["properties"]) {
            let e = Enum::read(&values, &Json::Null, false);
            out.properties.insert(name, e);
        }
        // Rules by their fields' whole names: a table's one by one.
        let ruled = |rules: &Json| {
            let mut own = BTreeMap::new();
            for (name, v) in object(rules) {
                let within = v.as_object().into_iter().flatten();
                let within = within.map(|(key, v)| (format!("{name}.{key}"), v));
                let itself = (!v.is_object()).then_some((name.clone(), &v));
                own.extend(within.chain(itself).filter_map(|(name, v)| {
                    let v = toml::Value::try_from(v).ok()?;
                    let mut kept = Vec::new();
                    encode(&v, &mut kept);
                    Some((name, kept))
                }));
            }
            own
        };
        for (era, rules) in object(&doc["rules"]["profiles"]) {
            out.eras.insert(era, ruled(&rules));
        }
        out.server = ruled(&serde_json::json!({ "properties": doc["rules"]["properties"] }));
        for (at, k) in (0_u8..).zip(kinds) {
            for (map, m) in object(&k.described["maps"]) {
                if let Some(of) = m["key"]["property"].as_str() {
                    out.maps.entry(of.to_owned()).or_insert((at, map));
                }
            }
        }
        out.kinds = kinds.iter().map(|k| out.of_kind(doc, k, kinds)).collect();
        for (e, values) in object(&doc["exists"]) {
            let mut own = BTreeMap::new();
            for (v, w) in object(&values) {
                let on = w.get("with").or_else(|| w.get("without"));
                if let (Ok(v), Some(system)) = (v.parse(), on.and_then(Json::as_str)) {
                    let want = Want::Is(vec![Plain::Bool(w.get("with").is_some())]);
                    own.insert(v, out.rule(&format!("features.{system}"), want));
                }
            }
            out.exists.insert(e, own);
        }
        let kept = |k: &Kind| {
            let fields = doc["kept"][&k.name].as_array().into_iter().flatten();
            fields.filter_map(|f| Some(f.as_str()?.to_owned()))
        };
        out.kept = kinds.iter().map(|k| kept(k).collect()).collect();
        for (pattern, numbers) in object(&doc["made"]) {
            let naming = Naming {
                forms: Form::read(&pattern, kinds).into_iter().collect(),
                ..Naming::default()
            };
            if naming.forms.is_empty() {
                continue;
            }
            let mut name = String::new();
            for n in numbers.as_array().into_iter().flatten() {
                if n.as_i64()
                    .is_some_and(|n| naming.name(0, Val::Int(n), &mut name))
                {
                    out.made.insert(name.clone());
                }
            }
        }
        out
    }

    fn of_kind(&mut self, doc: &Json, kind: &Kind, kinds: &[Kind]) -> Says {
        let mut out = Says::default();
        let mut last = "";
        for m in doc["meanings"][&kind.name].as_array().into_iter().flatten() {
            let Some(path) = m["path"].as_str() else {
                continue;
            };
            let (field, any, way) = way(path, kind);
            // One whose own table is the row's has the row's fields beside it.
            let inside = way.iter().any(|s| *s != Step::Each);
            let Some(saying) = self.saying(m, inside, kinds) else {
                continue;
            };
            if path == last {
                if let Some(p) = out.places.last_mut() {
                    p.says.push(saying);
                }
                continue;
            }
            last = path;
            let by = if any { &mut out.any } else { &mut out.exact };
            by.entry(field).or_default().push(out.places.len());
            out.places.push(Place {
                way,
                key: m["key"].as_bool().unwrap_or(false),
                says: vec![saying],
            });
        }
        let titles = doc["titles"][&kind.name].as_array().into_iter().flatten();
        out.titles = titles
            .filter_map(Json::as_str)
            .filter_map(Title::read)
            .collect();
        for e in doc["echoes"][&kind.name].as_array().into_iter().flatten() {
            let apart = e["apart"].as_array().into_iter().flatten();
            if let (Some(field), Some(of), Some(when)) = (
                e["field"].as_str(),
                e["of"].as_str(),
                self.tests(&e["when"], false),
            ) {
                out.echoes.push(Echo {
                    field: field.to_owned(),
                    of: of.to_owned(),
                    apart: apart.filter_map(Json::as_str).map(fold).collect(),
                    when,
                });
            }
        }
        out.scores = Scores::read(&doc["scores"][&kind.name]);
        let t = &doc["talks"][&kind.name];
        out.talks = t["in"].as_str().map(|field| Talks {
            field: field.to_owned(),
            quests: (0..)
                .zip(kinds)
                .find(|(_, k)| t["quests"].as_str() == Some(&k.name))
                .map(|k| k.0),
        });
        let odds = doc["odds"][&kind.name].as_object().into_iter().flatten();
        out.odds = odds
            .filter_map(|(field, o)| {
                let odds = Odds::read(o, |tests| self.tests(tests, true))?;
                Some((field.clone(), odds))
            })
            .collect();
        out.rolls = Rolls::read(&doc["rolls"][&kind.name], kinds);
        let s = &doc["stands"][&kind.name];
        let text = |f: &str| s[f].as_str().map(str::to_owned);
        if let (Some(cell), Some(at), Some(what), Some(unless)) = (
            text("cell"),
            text("at"),
            text("what"),
            self.tests(&s["unless"], false),
        ) {
            out.stands = Some(Stands {
                cell,
                at,
                what,
                unless,
            });
        }
        let p = &doc["places"][&kind.name];
        let text = |f: &str| p[f].as_str().map(str::to_owned);
        out.leads =
            if let (Some(field), Some(cell), Some(at)) = (text("to"), text("cell"), text("at")) {
                let names = PlaceNames::read(p);
                Some(Leads::To {
                    field,
                    cell,
                    at,
                    names,
                })
            } else if let (Some(of), Some(by), Some(cell), Some(point)) = (
                text("of"),
                text("by"),
                text("cell"),
                PointOf::read(&p["point"]),
            ) {
                Some(Leads::From {
                    of,
                    by,
                    cell,
                    point,
                })
            } else if let (Some(cell), Some(point), Some(sorts)) = (
                text("cell"),
                PointOf::read(&p["point"]),
                p["sorts"].as_array(),
            ) {
                Some(Leads::Sends {
                    cell,
                    point,
                    sorts: sorts.iter().filter_map(Json::as_i64).collect(),
                    names: PlaceNames::read(p),
                })
            } else {
                text("as").map(Leads::As)
            };
        out.trades = match p.get("trades") {
            Some(tests) => self.tests(tests, false),
            None => None,
        };
        out.given = match doc["given"].get(&kind.name) {
            Some(tests) => self.tests(tests, false),
            None => None,
        };
        let field = |of: &str| doc[of][&kind.name].as_str().map(str::to_owned);
        let needs = doc["needs"][&kind.name].as_array().into_iter().flatten();
        out.needs = needs.filter_map(|n| self.need(n)).collect();
        (out.body, out.own_name) = (field("bodies"), field("own_names"));
        out.characters = Characters::read(&doc["characters"][&kind.name]);
        out
    }

    /// What `n` says a thing needs; `None` when it says it in a way the annals don't know.
    fn need(&mut self, n: &Json) -> Option<Need> {
        let says = |i: usize| n["says"][i].as_str().map(str::to_owned);
        let table = n["table"].as_str();
        let any =
            |v: &Json| -> Option<Vec<Plain>> { v.as_array()?.iter().map(Plain::read).collect() };
        let unless = n["unless"].as_object().into_iter().flatten();
        let unless = unless.map(|(f, v)| Some((f.clone(), any(v)?)));
        Some(Need {
            field: table.or_else(|| n["field"].as_str())?.to_owned(),
            is_table: table.is_some(),
            want: Want::read(n),
            when: self.tests(&n["when"], false)?,
            unless: unless.collect::<Option<_>>()?,
            says: [says(0)?, says(1)?],
        })
    }

    /// What `m` says a value says; `None` when it says it in a way the annals don't know.
    fn saying(&mut self, m: &Json, inside: bool, kinds: &[Kind]) -> Option<Saying> {
        let text = |f: &str| m[f].as_str().map(str::to_owned);
        let what = if let Some(e) = text("enum") {
            What::Enum(e)
        } else if let Some(p) = text("property") {
            What::Property(p)
        } else if let Some(of) = text("value_of") {
            What::ValueOf {
                of,
                at: beside(m["in"].as_str()?, inside),
            }
        } else {
            let known = m["known"].as_array().into_iter().flatten();
            What::Names(Naming {
                forms: m["names"]
                    .as_array()?
                    .iter()
                    .map(|p| Form::read(p.as_str()?, kinds))
                    .collect::<Option<_>>()?,
                until: m["until"].as_str().and_then(|c| c.chars().next()),
                stand_for: m["as"].as_object().map(|all| {
                    all.iter()
                        .filter_map(|(a, b)| Some((a.parse().ok()?, b.as_i64()?)))
                        .collect()
                }),
                known: known.filter_map(Json::as_str).map(str::to_owned).collect(),
                alike: text("alike"),
                gives: m["gives"].as_bool().unwrap_or(false),
                loose: m["loose"].as_bool().unwrap_or(false),
                refused: m["refused"].as_bool().unwrap_or(false),
                own: text("own"),
                point: PointOf::read(&m["point"]),
            })
        };
        Some(Saying {
            what,
            when: self.tests(&m["when"], inside)?,
        })
    }

    /// The tests in the list `all`; `None` when one is of a sort the annals don't know.
    fn tests(&mut self, all: &Json, inside: bool) -> Option<Vec<Test>> {
        let all = all.as_array().into_iter().flatten();
        all.map(|t| {
            let want = Want::read(t)?;
            if let Some(f) = t["field"].as_str() {
                return Some(Test::Field(beside(f, inside), want));
            }
            if let Some(f) = t["row"].as_str() {
                return Some(Test::Field(Beside::Row(f.to_owned()), want));
            }
            Some(Test::Rule(self.rule(t["rule"].as_str()?, want)))
        })
        .collect()
    }

    /// The place of the test that the rule `name` is as `want` says.
    fn rule(&mut self, name: &str, want: Want) -> usize {
        let test = (name.to_owned(), want);
        let at = self.rules.iter().position(|r| *r == test);
        at.unwrap_or_else(|| {
            self.rules.push(test);
            self.rules.len() - 1
        })
    }

    /// The enum called `name`.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Enum> {
        self.enums.get(name)
    }

    /// Every enum, by name.
    pub fn enums(&self) -> impl Iterator<Item = (&str, &Enum)> {
        self.enums.iter().map(|(name, e)| (name.as_str(), e))
    }

    /// The properties of the type `of`, by their numbers.
    #[must_use]
    pub fn properties(&self, of: &str) -> Option<&Enum> {
        self.properties.get(of)
    }

    /// The enums a value of `field`, a field of the kind at `kind`, may be of. Where it is more
    /// than one, the row's other fields say which.
    pub fn enums_of(&self, kind: u8, field: &str) -> impl Iterator<Item = (&Place, &Enum)> {
        self.places(kind, field).flat_map(move |p| {
            p.says.iter().filter_map(move |s| {
                let e = match &s.what {
                    What::Enum(e) => self.enums.get(e),
                    What::Property(t) => self.properties.get(t),
                    What::Names(n) => n.own.as_ref().and_then(|e| self.enums.get(e)),
                    What::ValueOf { .. } => None,
                };
                Some((p, e?))
            })
        })
    }

    /// The field that holds the property of the type `of` whose number is `n`, and the kind of row
    /// it is a field of.
    pub(crate) fn property(&self, of: &str, n: i64) -> Option<(u8, String)> {
        let (kind, map) = self.maps.get(of)?;
        let name = self.properties(of).and_then(|p| p.name(n));
        Some((
            *kind,
            name.map_or_else(|| format!("{map}.{n}"), |p| format!("{map}.{p}")),
        ))
    }

    /// Where an item of the kind at `kind` says what it says and does to a player.
    #[must_use]
    pub fn talks(&self, kind: u8) -> Option<&Talks> {
        self.kind(kind)?.talks.as_ref()
    }

    /// The field the game finds an item of the kind at `kind` by, and which of them it makes
    /// characters from.
    #[must_use]
    pub fn characters(&self, kind: u8) -> Option<(&str, &Characters)> {
        let own = self.kind(kind)?;
        Some((own.own_name.as_deref()?, own.characters.as_ref()?))
    }

    /// How likely the entries of the list `field` of an item of the kind at `kind` are, where they
    /// are drawn.
    #[must_use]
    pub fn odds(&self, kind: u8, field: &str) -> Option<&Odds> {
        self.kind(kind)?.odds.get(field)
    }

    /// How a treasure of the kind at `kind` is rolled, when it is one.
    #[must_use]
    pub fn rolls(&self, kind: u8) -> Option<&Rolls> {
        self.kind(kind)?.rolls.as_ref()
    }

    pub(crate) fn kind(&self, kind: u8) -> Option<&Says> {
        self.kinds.get(usize::from(kind))
    }

    /// The fields of the kind at `kind` that are looked at when another item is: where one stands,
    /// what is asked of one that stands somewhere or must be given, and what one must write as an
    /// item that names it does.
    pub(crate) fn beside(&self, kind: u8) -> Vec<&str> {
        let mut out = Vec::new();
        for (k, says) in (0_u8..).zip(&self.kinds) {
            let own = k == kind;
            let named = |n: &&Naming| own || n.forms.iter().any(|f| f.kind == Some(kind));
            let of = |places: &mut dyn Iterator<Item = &'_ Place>| {
                places
                    .flat_map(|p| &p.says)
                    .filter_map(Saying::naming)
                    .any(|n| named(&n))
            };
            if let Some(s) = &says.stands {
                if own {
                    out.extend([s.cell.as_str(), &s.at, &s.what]);
                }
                if of(&mut self.places(k, &s.what)) {
                    out.extend(s.unless.iter().filter_map(Test::field));
                }
            }
            if own {
                out.extend(says.given.iter().flatten().filter_map(Test::field));
            }
            let all = says.places.iter().flat_map(|p| &p.says);
            let alike = all.filter_map(Saying::naming).filter(named);
            let alike = alike.filter_map(|n| n.alike.as_deref()).flat_map(parts);
            out.extend(alike.filter_map(|p| match p {
                Ok(Part::Field(slot)) => Some(slot.field),
                _ => None,
            }));
        }
        out
    }

    /// Every place of the kind at `kind`.
    pub(crate) fn all_places(&self, kind: u8) -> &[Place] {
        self.kind(kind).map_or(&[], |k| &k.places)
    }

    /// The place at `at` of the kind at `kind`.
    pub(crate) fn place(&self, kind: u8, at: u16) -> Option<&Place> {
        self.all_places(kind).get(usize::from(at))
    }

    /// The places of the field `field` of the kind at `kind` whose values say something.
    pub(crate) fn places(&self, kind: u8, field: &str) -> impl Iterator<Item = &Place> {
        let own = self.kind(kind);
        self.places_at(kind, field)
            .filter_map(move |i| own?.places.get(i))
    }

    /// [`Meaning::places`], each by its number among its kind's.
    pub(crate) fn places_at(&self, kind: u8, field: &str) -> impl Iterator<Item = usize> + '_ {
        let own = self.kind(kind);
        let any = field.split_once('.').map(|(table, _)| table);
        let at = own.and_then(|k| k.exact.get(field));
        let any = own.and_then(|k| k.any.get(any?));
        at.into_iter().chain(any).flatten().copied()
    }

    /// The enums a number in the field `field` is of only beside what other fields of its row say:
    /// a skill, or an attribute, as the row asks for one or the other. Each with its name.
    pub(crate) fn senses(&self, kind: u8, field: &str) -> Vec<(&str, &Enum)> {
        let place = self.places(kind, field).find(|p| !p.key && p.is_whole());
        let says = place.into_iter().flat_map(|p| &p.says);
        let own = says.filter_map(|s| match &s.what {
            What::Enum(e) if !s.when.is_empty() => Some((e.as_str(), self.named(e)?)),
            _ => None,
        });
        own.collect()
    }

    /// Whether `v`, the whole of the field `field`, is a value of the enum called `sense` in a row
    /// whose fields `row` gives.
    pub(crate) fn is_in_sense<'r>(
        &self,
        (kind, field): (u8, &str),
        v: Val<'_>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        sense: &str,
    ) -> bool {
        let mut places = self.places(kind, field);
        let place = places.find(|p| !p.key && p.is_whole());
        let said = place.and_then(|p| p.said(v, None, row, &|_| false));
        said.is_some_and(|s| matches!(&s.what, What::Enum(e) if e == sense))
    }

    /// What `saying` comes to of a value of the table `beside` in a row whose fields `row` gives:
    /// itself, or of a property's value what that property's values say.
    pub(crate) fn comes_to<'m, 'r>(
        &'m self,
        saying: &'m Saying,
        v: Val<'_>,
        beside: Option<Table<'_>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        rule: &dyn Fn(usize) -> bool,
    ) -> Option<&'m Saying> {
        let What::ValueOf { of, at } = &saying.what else {
            return Some(saying);
        };
        let (kind, field) = self.property(of, at.int(beside, row)?)?;
        let mut own = self.places(kind, &field).filter(|p| !p.key && p.is_whole());
        // The other fields of a row that has the property aren't known here.
        let said = own.next()?.said(v, None, &|_| None, rule)?;
        (!matches!(said.what, What::ValueOf { .. })).then_some(said)
    }

    /// The enum or the properties `v` is a value of when `saying` is what it says, with its number.
    pub(crate) fn of_enum(&self, saying: &Saying, v: Val<'_>) -> Option<(&Enum, i64)> {
        match &saying.what {
            What::Enum(_) => {
                let (of, value) = self.enum_value(saying, v)?;
                Some((self.named(of)?, value))
            }
            What::Property(of) => Some((self.properties(of)?, v.int()?)),
            _ => None,
        }
    }

    /// The value of an enum `v` is when `saying` is what it says, by its number or its name: the
    /// enum's name, and the number.
    pub(crate) fn enum_value<'m>(&self, saying: &'m Saying, v: Val<'_>) -> Option<(&'m str, i64)> {
        let What::Enum(of) = &saying.what else {
            return None;
        };
        let value = v.int().or_else(|| self.named(of)?.value(v.str()?))?;
        Some((of, value))
    }

    /// The tests of the world's rules, each with the rule it is of.
    pub(crate) fn rules(&self) -> &[(String, Want)] {
        &self.rules
    }

    /// The rule `name` as the era `era` has it.
    pub(crate) fn era(&self, era: &str, name: &str) -> Option<Val<'_>> {
        self.eras.get(era)?.get(name).map(|v| Val::read(v))
    }

    /// The rule `name` as the server has it where nothing says otherwise.
    pub(crate) fn server(&self, name: &str) -> Option<Val<'_>> {
        self.server.get(name).map(|v| Val::read(v))
    }

    /// Every rule an era has something to say of, by its field's whole name.
    pub(crate) fn ruled(&self) -> impl Iterator<Item = &str> {
        self.eras
            .values()
            .flat_map(|e| e.keys().map(String::as_str))
    }

    /// The test of the months the game has the value `value` of the enum `name`, when it isn't
    /// always.
    pub(crate) fn exists(&self, name: &str, value: i64) -> Option<usize> {
        self.exists.get(name)?.get(&value).copied()
    }

    /// Whether the field `field` works also in the months the game hasn't its value.
    pub(crate) fn keeps(&self, kind: u8, field: &str) -> bool {
        self.kept
            .get(usize::from(kind))
            .is_some_and(|k| k.contains(field))
    }

    /// Whether the game hasn't always had every value of the enum `name`.
    pub(crate) fn is_dated(&self, name: &str) -> bool {
        self.exists.contains_key(name)
    }

    /// Whether the server makes the item called `name` with no row that says so.
    pub(crate) fn makes(&self, name: &str) -> bool {
        self.made.contains(name)
    }
}

impl Form {
    /// The form `pattern` writes names in, and the kind of row whose items are called so; `None`
    /// when it has another number of slots than one.
    fn read(pattern: &str, kinds: &[Kind]) -> Option<Self> {
        let word = |p: &str| p.split(' ').next().unwrap_or_default().to_owned();
        let kind = kinds.iter().position(|k| word(&k.item) == word(pattern));
        let (mut texts, mut slots) = (vec![String::new()], Vec::new());
        for p in parts(pattern) {
            match p.ok()? {
                Part::Text(t) => texts.last_mut()?.push_str(t),
                Part::Field(slot) => {
                    slots.push(slot);
                    texts.push(String::new());
                }
            }
        }
        let ([slot], [before, after]) = (&slots[..], &mut texts[..]) else {
            return None;
        };
        Some(Self {
            kind: kind.and_then(|k| u8::try_from(k).ok()),
            before: std::mem::take(before),
            shift: slot.shift,
            spec: slot.spec.to_owned(),
            after: std::mem::take(after),
        })
    }

    fn write(&self, value: Given<'_>, out: &mut String) -> bool {
        let slot = Slot {
            field: "",
            index: None,
            shift: self.shift,
            spec: &self.spec,
        };
        out.push_str(&self.before);
        let is = slot.write(value, out).is_ok();
        out.push_str(&self.after);
        is
    }
}

fn beside(field: &str, inside: bool) -> Beside {
    if inside {
        Beside::Here(field.to_owned())
    } else {
        Beside::Row(field.to_owned())
    }
}

/// The field the values at `path` are in, whether it is any of a table's, and the way to them from
/// its value.
fn way(path: &str, kind: &Kind) -> (String, bool, Vec<Step>) {
    let mut steps = Vec::new();
    for part in path.split('.') {
        let name = part.trim_end_matches("[]");
        steps.push(match name {
            "*" => Step::Any,
            _ => Step::Name(name.to_owned()),
        });
        steps.extend((0..(part.len() - name.len()) / 2).map(|_| Step::Each));
    }
    let mut steps = steps.into_iter();
    let Some(Step::Name(field)) = steps.next() else {
        return (String::new(), false, Vec::new());
    };
    if !kind.folds.contains(&field) {
        return (field, false, steps.collect());
    }
    match steps.next() {
        Some(Step::Name(key)) => (format!("{field}.{key}"), false, steps.collect()),
        _ => (field, true, steps.collect()),
    }
}

impl Title {
    fn read(pattern: &str) -> Option<Self> {
        parts(pattern)
            .map(|p| {
                Some(match p.ok()? {
                    Part::Text(t) => Piece::Text(t.to_owned()),
                    Part::Field(s) if s.spec == "title" => Piece::TitleOf(s.field.to_owned()),
                    Part::Field(s) if s.spec == "word" => Piece::WordOf(s.field.to_owned()),
                    Part::Field(s) => Piece::Field {
                        field: s.field.to_owned(),
                        index: s.index,
                        shift: s.shift,
                        spec: s.spec.to_owned(),
                    },
                })
            })
            .collect::<Option<_>>()
            .map(Self)
    }
}

/// `v` as a pattern's slot is given it.
pub(crate) fn given<'a>(v: Option<Val<'a>>) -> Given<'a> {
    match v {
        None => Given::Nothing,
        Some(Val::Int(n)) => Given::Number(n),
        Some(Val::Text(t)) => Given::Text(t),
        Some(_) => Given::Other,
    }
}

/// `pattern` written with the fields `get` gives; `None` when one isn't what its slot writes.
pub(crate) fn written<'a>(pattern: &str, get: &dyn Fn(&str) -> Option<Val<'a>>) -> Option<String> {
    let mut out = String::new();
    for p in parts(pattern) {
        match p.ok()? {
            Part::Text(t) => out.push_str(t),
            Part::Field(slot) => slot.write(given(entry(&slot, get)), &mut out).ok()?,
        }
    }
    Some(out)
}

/// The value the place `slot` is for.
pub(crate) fn entry<'a>(slot: &Slot<'_>, get: &dyn Fn(&str) -> Option<Val<'a>>) -> Option<Val<'a>> {
    let v = get(slot.field)?;
    match slot.index {
        Some(i) => v.list()?.get(i),
        None => Some(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Schema;

    fn schema() -> Schema {
        Schema::of_text(
            r#"{
            "rows": { "weenie": {
                "item": "weenie {class}", "file": "w/{class}.toml", "key": ["class"],
                "maps": { "int": { "key": { "property": "int" }, "value": "int" },
                          "spell_book": { "key": "int", "value": "float" } } } },
            "properties": { "int": { "45": "DamageType", "48": "WeaponSkill", "25": "Level" } },
            "enums": {
                "Skill": { "1": "Axe", "47": "MissileWeapons", "44": "HeavyWeapons" },
                "Damage": { "0": "Undef", "1": "Slash", "2": "Pierce", "3": "SlashPierce", "2147483648": "Prism" },
                "Motion": { "318767229": "BowDeep" }
            },
            "flags": ["Damage"],
            "words": { "Damage": { "1": "Slashing" } },
            "meanings": { "weenie": [
                { "path": "int.WeaponSkill", "enum": "Skill" },
                { "path": "int.DamageType", "enum": "Damage", "when": [{ "field": "int.Level", "not": [0] }] },
                { "path": "emote[].action[].stat", "property": "int" },
                { "path": "emote[].action[].min", "value_of": "int", "in": "stat" },
                { "path": "emote[].action[].motion", "enum": "Motion", "when": [{ "row": "int.Level", "is": [1] }] },
                { "path": "emote[].action[].motion", "names": ["weenie {value}"] },
                { "path": "emote[].odd", "enum": "Skill", "when": [{ "field": "a", "sort of": 3 }] },
                { "path": "spell_book.*", "key": true, "names": ["spell {value}"] },
                { "path": "create_list[].class", "names": ["weenie {value} of {value}"] }
            ] }
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn a_number_has_a_word_and_a_word_its_number() {
        let schema = schema();
        let m = &schema.meaning;
        let skill = m.named("Skill").unwrap();
        assert_eq!(skill.word(47), "Missile Weapons");
        assert_eq!(skill.name(47), Some("MissileWeapons"));
        assert_eq!((skill.word(9), skill.name(9)), ("9".to_owned(), None));
        for text in [
            "Missile Weapons",
            "missileweapons",
            " MISSILE weapons",
            "47",
            "0x2F",
        ] {
            assert_eq!(skill.value(text), Some(47), "{text}");
        }
        assert_eq!(
            (skill.value("Missile"), skill.value("Axe, 44")),
            (None, None)
        );
        // Flags are each of them, the largest that fit; the highest bit is a number below 0.
        let damage = m.named("Damage").unwrap();
        for (value, word) in [
            (0, "Undef"),
            (1, "Slashing"),
            (3, "Slash Pierce"),
            (2 | 4, "Pierce, 4"),
            (i64::from(i32::MIN), "Prism"),
            (i64::from(i32::MIN) + 1, "Slashing, Prism"),
        ] {
            assert_eq!(damage.word(value), word);
            assert_eq!(damage.value(word), Some(value & 0xFFFF_FFFF), "{word}");
        }
        assert_eq!(damage.value("slashing, PIERCE"), Some(3));
        assert_eq!(damage.value("slashing, piercing"), None);
        let all: Vec<_> = skill.iter().collect();
        assert_eq!(all[0], (1, "Axe", "Axe"));
        assert_eq!(all[2], (47, "MissileWeapons", "Missile Weapons"));
    }

    #[test]
    fn emotes_go_by_the_names_the_rows_write_and_are_found_by_their_other_words() {
        let values = serde_json::json!({ "21": "InqQuest", "7": "Use", "90": "SetEyeTexture" });
        let words = serde_json::json!({
            "21": "Ask for a quest done lately", "7": "Is used",
            "90": "Set their eyes with no effect",
        });
        let e = Enum::known(&values, &words);
        assert_eq!(
            (e.word(21).as_str(), e.name(21)),
            ("InqQuest", Some("InqQuest"))
        );
        assert_eq!(e.also(21), Some("Ask for a quest done lately"));
        for said in ["InqQuest", "inq quest", "ask for a quest done lately"] {
            assert_eq!(e.value(said), Some(21), "{said}");
        }
        // One the server does nothing for still says so.
        assert_eq!(e.word(90), "SetEyeTexture (no effect)");
        assert_eq!(e.value("SetEyeTexture (no effect)"), Some(90));
        let found = |text: &str| -> Vec<String> {
            let all = crate::typing::words(&e, text, &|_| None);
            all.into_iter().map(|o| o.text).collect()
        };
        assert_eq!(found("quest done"), ["InqQuest"]);
        assert_eq!(found("use"), ["Use"]);
    }

    #[test]
    fn a_name_written_together_is_words() {
        for (name, words) in [
            ("MissileWeapons", "Missile Weapons"),
            ("PKLite", "PK Lite"),
            ("ItemSkillLevelLimit2", "Item Skill Level Limit 2"),
            ("Vendor_Buy", "Vendor Buy"),
            ("Axe", "Axe"),
            ("", ""),
        ] {
            assert_eq!(spaced(name), words);
        }
    }

    #[test]
    fn a_value_says_what_its_row_makes_of_it() {
        let schema = schema();
        let m = &schema.meaning;
        let row = |level: i64| move |f: &str| (f == "int.Level").then_some(Val::Int(level));
        let word = |field: &str, v: i64, level: i64| m.word(0, field, Val::Int(v), &row(level));
        assert_eq!(word("int.WeaponSkill", 1, 0).as_deref(), Some("Axe"));
        assert_eq!(word("int.DamageType", 1, 5).as_deref(), Some("Slashing"));
        // A test that doesn't hold, and a field nothing is said of.
        assert_eq!(word("int.DamageType", 1, 0), None);
        assert_eq!(word("int.Level", 1, 0), None);
        assert_eq!(m.number(0, "int.WeaponSkill", "heavy weapons"), Some(44));
        assert_eq!(m.number(0, "int.Level", "heavy weapons"), None);
        let of: Vec<&str> = m
            .places(0, "emote")
            .map(|p| p.path("emote", &[]))
            .map(|p| {
                // One that asks in a way the annals don't know, and names with two slots, are left out.
                assert!(!p.contains("odd"), "{p}");
                "emote"
            })
            .collect();
        assert_eq!(of.len(), 3);
        assert_eq!(m.places(0, "create_list").count(), 0);
        assert!(m.places(0, "spell_book.12").next().unwrap().key);
    }

    #[test]
    fn a_value_inside_a_field_is_found_with_the_way_to_it() {
        let schema = schema();
        let m = &schema.meaning;
        let t: toml::Table =
            "emote = [{ odd = 1 }, { action = [{ stat = 48, min = 47, motion = 318767229 }, \
                              { stat = 25, min = 47, motion = 7 }] }]"
                .parse()
                .unwrap();
        let mut b = Vec::new();
        crate::value::encode(&t["emote"], &mut b);
        let v = Val::read(&b);
        let said = |level: i64| {
            let row = move |f: &str| (f == "int.Level").then_some(Val::Int(level));
            let mut out = Vec::new();
            for p in m.places(0, "emote") {
                p.each(v, &mut |v, beside, hops| {
                    let says = p.said(v, beside, &row, &|_| false).unwrap();
                    let mut name = String::new();
                    let word = m
                        .word_of(says, v, beside, &row)
                        .or_else(|| says.naming()?.name(0, v, &mut name).then(|| name.clone()));
                    out.push((p.path("emote", hops), word));
                });
            }
            out
        };
        let at = |n: usize, f: &str| format!("emote[1].action[{n}].{f}");
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(
            said(1),
            [
                (at(0, "stat"), some("Weapon Skill")),
                (at(1, "stat"), some("Level")),
                // A property's value says what that property's own do.
                (at(0, "min"), some("Missile Weapons")),
                (at(1, "min"), None),
                (at(0, "motion"), some("Bow Deep")),
                (at(1, "motion"), some("7")),
            ]
        );
        assert_eq!(said(2)[5], (at(1, "motion"), some("weenie 7")));
    }
}
