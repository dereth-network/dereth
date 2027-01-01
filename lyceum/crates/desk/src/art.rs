//! The artwork of a world's own: the looks, textures and models its packs bring for the game's data
//! files, by what a person calls them, and the changes that make and change them.
//!
//! Each is one file of its pack's `records/`, named as it is, so that what is done to one is undone
//! by itself. What the rows in it mean to the game is known elsewhere; here is only whose they are,
//! what they are called and which number each has.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dereth_artwork::borrow::NAMED;
use dereth_artwork::symbol::Kind;
use lyceum_annals::brought::{Borrows, Numbers, Place, Says, RECORDS};
use lyceum_annals::tell::untitled;
use lyceum_annals::{Act, Record, View, What};
use lyceum_foundry::clothing_edit::{self as edit, Named};
use lyceum_looks::start::name_of;
use serde::{Deserialize, Serialize};

pub(crate) mod users;

use crate::bring::number;
use crate::doer::Picture;

/// What a person can have of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    Look,
    Texture,
    Model,
    /// A picture items are seen as in a pack.
    Icon,
    /// A look borrowed from another month: it has no list of its own, and is among the looks.
    Borrowed,
}

impl Sort {
    /// Those a person makes.
    pub const ALL: [Self; 4] = [Self::Look, Self::Texture, Self::Model, Self::Icon];

    /// The list its rows are in, and what the lockfile calls the records they make.
    const fn row(self) -> (&'static str, &'static str) {
        match self {
            Self::Look => ("clothing", "clothing"),
            Self::Texture => ("surface-texture", "surface-texture"),
            Self::Model => ("model", "setup"),
            Self::Icon => ("render-surface", "render-surface"),
            // Which of its records it goes by follows from what it has.
            Self::Borrowed => ("borrowed", ""),
        }
    }
}

/// One of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    pub sort: Sort,
    pub place: Place,
    /// What its row is called in the file, and what a person calls it.
    pub name: String,
    pub title: String,
    /// The number of its record: nothing for one put there by hand that hasn't one yet.
    pub id: Option<u32>,
    pub text: Arc<str>,
    /// Where it is from, when it is borrowed.
    pub lent: Option<Lent>,
}

/// Where a borrowed look is from, and what it is for the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lent {
    /// The month, by its id.
    pub from: String,
    /// The numbers its records have there.
    pub named: Vec<u32>,
    /// The numbers they have here, by their kinds.
    pub ids: BTreeMap<Kind, u32>,
}

impl Lent {
    /// What the row `row` says, whose records have the `numbers` under the name `symbol`.
    fn of(row: &toml::Value, numbers: &Numbers, symbol: &str) -> Option<Self> {
        let named = row.get("records")?.as_array()?.iter();
        let named = named.filter_map(|id| u32::try_from(id.as_integer()?).ok());
        let id = |kind: &Kind| Some((*kind, *numbers.get(kind.name())?.get(symbol)?));
        Some(Self {
            from: row.get("from")?.as_str()?.to_owned(),
            named: named.collect(),
            ids: NAMED.iter().filter_map(id).collect(),
        })
    }

    /// The record it goes by where one is asked for: its clothing, else its model.
    fn first(&self) -> Option<u32> {
        let of = |kind| self.ids.get(&kind).copied();
        of(Kind::Clothing).or_else(|| of(Kind::Setup))
    }
}

/// All there are.
#[derive(Debug, Default)]
pub(crate) struct Art {
    all: Vec<Own>,
}

/// What a record of the pack `pack` with the name `name` is called in the whole world.
pub(crate) fn symbol(pack: &str, name: &str) -> String {
    format!("{pack}:{name}")
}

impl Art {
    pub fn of(view: &View<'_>) -> Self {
        let places = view.places(usize::MAX);
        if places.is_empty() {
            return Self::default();
        }
        let numbers = view.numbers();
        let mut all = Vec::new();
        for place in places.iter().filter(|p| p.path.starts_with(RECORDS)) {
            // One that can't be read is told of by whoever makes the records.
            let Ok(Some(Says::Text(text))) = view.brought(place) else {
                continue;
            };
            let Ok(rows) = text.parse::<toml::Table>() else {
                continue;
            };
            let text: Arc<str> = text.into();
            // A picture a texture is made of is no icon.
            let textures = rows.get("surface-texture").and_then(toml::Value::as_array);
            let levels = textures.into_iter().flatten();
            let levels = levels.filter_map(|t| t.get("levels")?.as_array());
            let levels: BTreeSet<&str> = levels.flatten().filter_map(toml::Value::as_str).collect();
            for sort in Sort::ALL.into_iter().chain([Sort::Borrowed]) {
                let (row, kind) = sort.row();
                let rows = rows.get(row).and_then(toml::Value::as_array);
                for r in rows.into_iter().flatten() {
                    let text_of = |k: &str| r.get(k).and_then(toml::Value::as_str);
                    let Some(name) = text_of("name") else {
                        continue;
                    };
                    if sort == Sort::Icon && levels.contains(name) {
                        continue;
                    }
                    let pack = &view.pack(place.pack).name;
                    let called = symbol(pack, name);
                    let id = numbers.get(kind).and_then(|n| n.get(&called)).copied();
                    let lent = match sort {
                        Sort::Borrowed => Lent::of(r, &numbers, &called),
                        _ => None,
                    };
                    all.push(Own {
                        sort,
                        place: place.clone(),
                        name: name.to_owned(),
                        title: text_of("title").map_or_else(|| untitled(name), str::to_owned),
                        id: id.or_else(|| lent.as_ref()?.first()),
                        text: Arc::clone(&text),
                        lent,
                    });
                }
            }
        }
        all.sort_by_cached_key(|o| (o.sort, o.title.to_lowercase(), o.name.clone()));
        Self { all }
    }

    /// The one of `sort` with the number `id`.
    pub fn numbered(&self, sort: Sort, id: u32) -> Option<&Own> {
        self.all.iter().find(|o| o.sort == sort && o.id == Some(id))
    }

    /// The month from which `record` is in the game's files for one of these: none, when it is of
    /// none.
    pub fn since(&self, record: Record) -> Option<u16> {
        let Record::Portal(id) = record else {
            return None;
        };
        let is = |o: &&Own| match &o.lent {
            Some(lent) => lent.ids.values().any(|n| *n == id),
            None => o.id == Some(id),
        };
        let of = self.all.iter().filter(is);
        of.map(|o| o.place.layer).min()
    }

    /// Those of `sort`, by what they are called.
    pub fn sorted(&self, sort: Sort) -> impl Iterator<Item = &Own> {
        self.all.iter().filter(move |o| o.sort == sort)
    }

    /// What can be chosen where a record of the kind `kind` is asked for, which those of `sort` have,
    /// each with what it is called: those, and what is borrowed with such a record.
    pub fn offers(&self, sort: Sort, kind: Kind) -> impl Iterator<Item = (u32, &str)> {
        self.all.iter().filter_map(move |o| {
            let id = match &o.lent {
                Some(lent) => lent.ids.get(&kind).copied(),
                None => o.id.filter(|_| o.sort == sort),
            };
            Some((id?, o.title.as_str()))
        })
    }

    /// What the record `id` came with, when it is borrowed.
    pub fn borrowed(&self, id: u32) -> Option<&Lent> {
        let mut all = self.all.iter().filter_map(|o| o.lent.as_ref());
        all.find(|l| l.ids.values().any(|n| *n == id))
    }

    /// Those in the list of `sort`, by what they are called: what is borrowed is among the looks.
    pub fn listed(&self, sort: Sort) -> Vec<&Own> {
        let with = |o: &&Own| o.sort == sort || (sort == Sort::Look && o.lent.is_some());
        let mut all: Vec<&Own> = self.all.iter().filter(with).collect();
        all.sort_by_cached_key(|o| o.title.to_lowercase());
        all
    }

    /// The one in the file at `place` with the name `name`.
    pub fn named(&self, place: &Place, name: &str) -> Option<&Own> {
        let is = |o: &&Own| o.place == *place && o.name == name;
        self.all.iter().find(is)
    }
}

/// A new one of a person's own: what it is named, and the file it is in.
pub(crate) struct New {
    pub name: String,
    pub path: String,
}

/// The names in use in the pack a new file of the month at `at` goes to, and that pack's own: `pack`,
/// or the one people write in there.
fn home(view: &View<'_>, (at, pack): (usize, Option<u16>)) -> (Option<String>, BTreeSet<String>) {
    let pack = pack.or_else(|| view.last_home(at));
    let in_it = |p: &&Place| Some(p.pack) == pack && usize::from(p.layer) == at;
    let places = view.places(at);
    let files = places.iter().filter(in_it).filter_map(|p| {
        let name = p.path.rsplit('/').next()?;
        Some(name.rsplit_once('.')?.0.to_owned())
    });
    let name = pack.map(|p| view.pack(p).name.clone());
    (name, files.collect())
}

/// What the file of a texture's dye areas has after its name.
const DYES: &str = "-dye";

impl New {
    /// The file where dyes color it.
    pub fn dyes(&self) -> String {
        format!("art/{}{DYES}.png", self.name)
    }

    /// One called `words` in the month `to`, and there in the pack it says, or the one people write
    /// in.
    ///
    /// # Errors
    /// Words without a letter or a digit in them, as a sentence.
    pub fn called(view: &View<'_>, to: (usize, Option<u16>), words: &str) -> Result<Self, String> {
        let stem = name_of(words);
        if stem.is_empty() {
            return Err("The name needs a letter or a digit".to_owned());
        }
        let (_, taken) = home(view, to);
        let mut name = stem.clone();
        for n in 2.. {
            // A texture may have its dye areas beside it.
            if !taken.contains(&name) && !taken.contains(&format!("{name}{DYES}")) {
                break;
            }
            name = format!("{stem}-{n}");
        }
        let path = format!("{RECORDS}/{name}.toml");
        Ok(Self { name, path })
    }

    /// The number its record gets, among those of `sort`: the one the name had before, else one that
    /// is free.
    ///
    /// # Errors
    /// There are no more.
    pub fn number(&self, view: &View<'_>, at: usize, sort: Sort) -> Result<(u32, Numbers), String> {
        let (_, kind) = sort.row();
        let (pack, _) = home(view, (at, None));
        let pack = pack.unwrap_or_else(|| view.next_pack(at));
        let symbol = symbol(&pack, &self.name);
        let id = number(view, kind, &symbol)?;
        let of = BTreeMap::from([(symbol, id)]);
        Ok((id, BTreeMap::from([(kind.to_owned(), of)])))
    }
}

/// The records of the world's own by their names, as the files of a pack name them.
pub(crate) struct Names {
    numbers: Numbers,
    pack: String,
}

impl Names {
    /// As the pack at `pack` names them.
    pub fn of(view: &View<'_>, pack: u16) -> Self {
        Self {
            numbers: view.numbers(),
            pack: view.pack(pack).name.clone(),
        }
    }

    /// As the pack names them where a new file of the month at `at` goes.
    pub fn at_home(view: &View<'_>, at: usize) -> Self {
        let pack = home(view, (at, None)).0;
        Self {
            numbers: view.numbers(),
            pack: pack.unwrap_or_else(|| view.next_pack(at)),
        }
    }

    /// The number of the record of the kind `kind` that is called `name`.
    pub fn id(&self, kind: &str, name: &Named) -> Option<u32> {
        let symbol = match name {
            Named::Id(id) => return Some(*id),
            Named::Symbol(s) if s.contains(':') => s.clone(),
            Named::Symbol(s) => symbol(&self.pack, s),
        };
        self.numbers.get(kind)?.get(&symbol).copied()
    }

    /// What the record `id` of the kind `kind` is called: by its name, when it is the world's own.
    pub fn called(&self, kind: &str, id: u32) -> Named {
        let all = self.numbers.get(kind).into_iter().flatten();
        let Some((symbol, _)) = all.into_iter().find(|n| *n.1 == id) else {
            return Named::Id(id);
        };
        let here = symbol.split_once(':').filter(|s| s.0 == self.pack);
        Named::Symbol(here.map_or(symbol.as_str(), |s| s.1).to_owned())
    }
}

/// How often a text in `v` is just `what`, but for what rows are called.
fn says(v: &toml::Value, what: &str) -> usize {
    match v {
        toml::Value::String(s) => usize::from(s == what),
        toml::Value::Array(all) => all.iter().map(|v| says(v, what)).sum(),
        toml::Value::Table(all) => {
            let all = all.iter().filter(|(k, _)| *k != "name" && *k != "title");
            all.map(|(_, v)| says(v, what)).sum()
        }
        _ => 0,
    }
}

impl Own {
    /// Calls it `title`.
    ///
    /// # Errors
    /// Its file isn't TOML.
    pub fn called(&self, view: &View<'_>, title: &str) -> Result<Act, String> {
        let (row, _) = self.sort.row();
        let text = edit::call(Some(&self.text), row, &self.name, title)?;
        Ok(self.change(view, text))
    }

    /// Takes it out of the world, with the files of its pack that only it is made of.
    ///
    /// # Errors
    /// A file of its pack isn't TOML.
    pub fn gone(&self, view: &View<'_>) -> Result<Act, String> {
        const PICTURES: &str = "render-surface";
        let parse = |text: &str| text.parse::<toml::Table>().map_err(|e| e.to_string());
        let rows = parse(&self.text)?;
        let named = |list: &str, name: &str| {
            let all = rows.get(list).and_then(toml::Value::as_array);
            let mut all = all.into_iter().flatten();
            let is = |r: &&toml::Value| r.get("name").and_then(toml::Value::as_str) == Some(name);
            all.find(is).cloned()
        };
        let (list, _) = self.sort.row();
        let mut text = match self.sort {
            Sort::Look => edit::delete(Some(&self.text), &self.name)?,
            _ => edit::remove(Some(&self.text), list, &self.name)?,
        };
        let mut gone = vec![named(list, &self.name).ok_or("It isn't there any more.")?];
        // What the rest of its pack says.
        let mut rest = Vec::new();
        for p in view.places(usize::MAX) {
            let other = p.pack == self.place.pack && p != self.place;
            if other && p.path.starts_with(RECORDS) {
                if let Ok(Some(Says::Text(text))) = view.brought(&p) {
                    rest.push(toml::Value::Table(parse(&text)?));
                }
            }
        }
        let is_free = |text: &Option<String>, what: &str| -> Result<bool, String> {
            let own = toml::Value::Table(parse(text.as_deref().unwrap_or(""))?);
            Ok(says(&own, what) == 0 && rest.iter().all(|r| says(r, what) == 0))
        };
        let levels = gone[0]
            .get("levels")
            .and_then(toml::Value::as_array)
            .cloned();
        for level in levels.iter().flatten().filter_map(toml::Value::as_str) {
            if let Some(row) = named(PICTURES, level) {
                if is_free(&text, level)? {
                    text = edit::remove(text.as_deref(), PICTURES, level)?;
                    gone.push(row);
                }
            }
        }
        let mut all = vec![self.change(view, text.clone()).what];
        for file in gone.iter().flat_map(files) {
            if is_free(&text, file)? {
                all.push(What::File {
                    path: file.to_owned(),
                    was: None,
                    now: None,
                    numbers: Numbers::new(),
                    borrowed: Borrows::new(),
                });
            }
        }
        let sort = match self.sort {
            Sort::Look => "look",
            Sort::Texture => "texture",
            Sort::Model => "model",
            Sort::Icon => "icon",
            Sort::Borrowed => "borrowed look",
        };
        Ok(Act {
            title: format!("Remove {sort}: {}", self.title),
            what: What::Several(all),
            ..self.change(view, None)
        })
    }

    /// What makes its file say `text`; without one it is gone.
    pub fn change(&self, view: &View<'_>, text: Option<String>) -> Act {
        let layer = &view.annals.layers[usize::from(self.place.layer)];
        Act {
            month: layer.id.clone(),
            pack: Some(view.pack(self.place.pack).name.clone()),
            what: What::File {
                path: self.place.path.clone(),
                was: None,
                now: text.map(Says::Text),
                numbers: Numbers::new(),
                borrowed: Borrows::new(),
            },
            ..Act::default()
        }
    }
}

/// The files of its pack that the row `row` names.
fn files(row: &toml::Value) -> impl Iterator<Item = &str> {
    let all = row.as_table().into_iter().flat_map(toml::Table::values);
    let all = all.filter_map(toml::Value::as_str);
    all.filter(|s| s.starts_with("art/"))
}

impl Picture {
    /// The artwork of the world's own, with the changes in.
    pub(crate) fn art(&self) -> &Art {
        self.made.art(&self.view())
    }
}
