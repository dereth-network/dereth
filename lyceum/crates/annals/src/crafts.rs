//! What is made by using one thing on another: which kinds of row say so and with which fields, who
//! is used with what, and how likely it works.
//!
//! The schema says which rows these are (its `crafts` member). A recipe says what it takes and what
//! comes of it, when it works and when it doesn't; a pair says which thing used on which other is
//! that recipe. One recipe may have thousands of pairs, and most have one.

use std::collections::BTreeSet;

use dereth_primitives::num::math;
use serde_json::Value as Json;

use crate::draft::View;
use crate::refs::Refs;
use crate::run::{Read, State};
use crate::schema::Schema;
use crate::stands::value;
use crate::store::ItemId;
use crate::value::Val;
use crate::work::{Turn, What};

/// How a game's rows say what is made of what.
#[derive(Clone, Debug, PartialEq)]
pub struct Crafts {
    /// The kind of row that is a recipe, by its place in the schema.
    pub recipe: u8,
    pub pair: Pairs,
    /// The fields with the skill it is tried with, and how hard it is.
    pub skill: String,
    pub difficulty: String,
    /// How much one point of skill more helps.
    pub steep: f64,
    /// The fields without which it always works.
    pub sure_without: Vec<String>,
    /// The field that says the difficulty is reckoned from the two things instead.
    pub reckons: Option<String>,
    pub works: End,
    pub fails: End,
    /// The lists of what a recipe is refused for.
    pub refused: Vec<String>,
    /// The list of what else it does.
    pub does: Option<String>,
}

/// The kind of row that says what a recipe is used with and on, and its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairs {
    pub kind: u8,
    pub recipe: String,
    pub with: String,
    pub on: String,
}

/// The fields that say what comes of a try that ends one way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub makes: String,
    pub many: String,
    pub says: String,
    pub with: Used,
    pub on: Used,
}

/// The fields that say how one of the two things is used up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    pub chance: String,
    pub many: String,
    pub says: String,
}

/// One thing used on another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pair {
    pub item: ItemId,
    /// The numbers of the two things.
    pub with: i64,
    pub on: i64,
}

/// How a recipe is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Try {
    /// It always works.
    Sure,
    /// It is this hard for one with the skill.
    Hard(i64),
    /// How hard it is hangs on the two things.
    Reckoned,
}

fn text(v: &Json, field: &str) -> Option<String> {
    v[field].as_str().map(str::to_owned)
}

impl Used {
    fn read(v: &Json) -> Option<Self> {
        Some(Self {
            chance: text(v, "chance")?,
            many: text(v, "many")?,
            says: text(v, "says")?,
        })
    }

    #[must_use]
    pub fn fields(&self) -> [&str; 3] {
        [&self.chance, &self.many, &self.says]
    }
}

impl End {
    fn read(v: &Json) -> Option<Self> {
        Some(Self {
            makes: text(v, "makes")?,
            many: text(v, "many")?,
            says: text(v, "says")?,
            with: Used::read(&v["with"])?,
            on: Used::read(&v["on"])?,
        })
    }
}

impl Crafts {
    /// What the schema document `doc` says of it, `kind` giving a kind's place by its name; `None`
    /// when it says nothing, or too little.
    pub(crate) fn read(doc: &Json, kind: impl Fn(&str) -> Option<u8>) -> Option<Self> {
        let (c, pair) = (&doc["crafts"], &doc["crafts"]["pair"]);
        let fields = |of: &str| {
            let all = c[of].as_array().into_iter().flatten();
            all.filter_map(|f| Some(f.as_str()?.to_owned())).collect()
        };
        Some(Self {
            recipe: kind(c["recipe"].as_str()?)?,
            pair: Pairs {
                kind: kind(pair["kind"].as_str()?)?,
                recipe: text(pair, "recipe")?,
                with: text(pair, "with")?,
                on: text(pair, "on")?,
            },
            skill: text(c, "skill")?,
            difficulty: text(c, "difficulty")?,
            steep: c["steep"].as_f64().filter(|s| *s > 0.0)?,
            sure_without: fields("sure_without"),
            reckons: text(c, "reckons"),
            works: End::read(&c["works"])?,
            fails: End::read(&c["fails"])?,
            refused: fields("refused"),
            does: text(c, "does"),
        })
    }

    /// What the recipe `item` is used with and on in the month at `at`, by the things' numbers.
    #[must_use]
    pub fn pairs(&self, view: &View<'_>, refs: &Refs, item: ItemId, at: usize) -> Vec<Pair> {
        let uses = refs.uses(view, item, at).into_iter();
        let all: BTreeSet<ItemId> = uses
            .map(|u| u.item)
            .filter(|i| view.kind_of(*i) == self.pair.kind)
            .collect();
        let mut out: Vec<Pair> = all
            .into_iter()
            .filter_map(|i| self.pair_of(view, i, at))
            .collect();
        out.sort_unstable_by_key(|p| (p.with, p.on, p.item));
        out
    }

    /// The pair `item` as it is in the month at `at`; `None` for one that isn't there.
    #[must_use]
    pub fn pair_of(&self, view: &View<'_>, item: ItemId, at: usize) -> Option<Pair> {
        let state = view.state(item, at);
        let number = |f: &str| value(view, &state, f)?.int();
        if !state.present {
            return None;
        }
        Some(Pair {
            item,
            with: number(&self.pair.with)?,
            on: number(&self.pair.on)?,
        })
    }

    /// The recipe `item` belongs to, as the month at `at` has it: itself when it is one, a pair's.
    #[must_use]
    pub fn recipe_of(&self, view: &View<'_>, item: ItemId, at: usize) -> Option<ItemId> {
        let kind = view.kind_of(item);
        if kind == self.recipe {
            return Some(item);
        }
        if kind != self.pair.kind {
            return None;
        }
        let of = value(view, &view.state(item, at), &self.pair.recipe)?.int()?;
        view.item(&view.annals.schema.numbered(self.recipe, of)?)
    }

    /// The pairs `item` has to do with in the month at `at`: those it is used in, with or on, and
    /// those of the recipes that make it.
    #[must_use]
    pub fn about(&self, view: &View<'_>, refs: &Refs, item: ItemId, at: usize) -> Vec<ItemId> {
        let mut out: BTreeSet<ItemId> = BTreeSet::new();
        for u in refs.uses(view, item, at) {
            let kind = view.kind_of(u.item);
            let field = view.name(u.field);
            if kind == self.pair.kind {
                out.insert(u.item);
            } else if kind == self.recipe
                && [&self.works, &self.fails].iter().any(|e| e.makes == field)
            {
                out.extend(self.pairs(view, refs, u.item, at).iter().map(|p| p.item));
            }
        }
        out.into_iter().collect()
    }

    /// How the recipe that stands as `state` is tried.
    #[must_use]
    pub fn tried(&self, view: &View<'_>, state: &State) -> Try {
        let number = |f: &str| value(view, state, f).and_then(Val::int).unwrap_or(0);
        if self.reckons.as_deref().is_some_and(|f| number(f) > 0) {
            return Try::Reckoned;
        }
        if self.sure_without.iter().any(|f| number(f) == 0) {
            return Try::Sure;
        }
        Try::Hard(number(&self.difficulty))
    }

    /// How often somebody with so much skill has it work, when it is `hard`: from 0 to 1. The curve
    /// is the one the community wiki gives for a skill check
    /// (<https://loresraat.org/wiki/Skill_Check?oldid=513858>).
    #[allow(clippy::cast_precision_loss)] // a skill is a small number
    #[must_use]
    pub fn chance(&self, skill: i64, hard: i64) -> f64 {
        let over = skill.saturating_sub(hard) as f64;
        1.0 - 1.0 / (1.0 + math::exp(self.steep * over))
    }

    /// The least skill that has it work at least so often, `often` being more than 0 and less than
    /// 1. Never less than none.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small numbers
    #[must_use]
    pub fn skill_for(&self, often: f64, hard: i64) -> i64 {
        let over = math::log(often / (1.0 - often)) / self.steep;
        // What is reckoned back from a chance may miss its whole number by a hair.
        ((hard as f64 + over - 1e-6).ceil() as i64).max(0)
    }

    /// What makes `with` used on `on` be the recipe `recipe`, all by their numbers.
    ///
    /// # Errors
    /// A schema whose pairs go by something else.
    pub fn add(&self, schema: &Schema, recipe: i64, with: i64, on: i64) -> Result<What, String> {
        let fields = [
            (&self.pair.recipe, recipe),
            (&self.pair.with, with),
            (&self.pair.on, on),
        ];
        let row = fields.map(|(f, n)| (f.clone(), toml::Value::Integer(n)));
        let item = schema.name(self.pair.kind, &row.iter().cloned().collect())?;
        Ok(What::Make {
            item,
            like: None,
            fields: row.map(turn).into(),
        })
    }

    /// What makes a new recipe that always works: `with` used on `on` makes one of `makes`, and
    /// uses both of them up. And the number of the recipe.
    ///
    /// # Errors
    /// A schema whose recipes don't go by a number.
    pub fn invent(
        &self,
        view: &View<'_>,
        (with, on): (i64, i64),
        makes: i64,
    ) -> Result<(What, i64), String> {
        let none = || "there's no free ID for a new recipe".to_owned();
        let schema = &view.annals.schema;
        let number = view.new_number(self.recipe).ok_or_else(none)?;
        let item = schema.numbered(self.recipe, number).ok_or_else(none)?;
        let int = |f: &str, n: i64| (f.to_owned(), toml::Value::Integer(n));
        let mut fields = vec![int(&self.works.makes, makes), int(&self.works.many, 1)];
        // Were it made to fail, it would use them up as most do.
        for used in [&self.works, &self.fails]
            .into_iter()
            .flat_map(|e| [&e.with, &e.on])
        {
            fields.push((used.chance.clone(), toml::Value::Float(1.0)));
            fields.push(int(&used.many, 1));
        }
        let mut seen = BTreeSet::new();
        fields.retain(|f| seen.insert(f.0.clone()));
        fields.extend(
            schema.kinds[usize::from(self.recipe)]
                .keys
                .first()
                .map(|k| int(k, number)),
        );
        let recipe = What::Make {
            item,
            like: None,
            fields: fields.into_iter().map(turn).collect(),
        };
        let pair = self.add(schema, number, with, on)?;
        Ok((What::Several(vec![recipe, pair]), number))
    }
}

/// The field `f` coming to be `v`.
fn turn((f, v): (String, toml::Value)) -> Turn {
    Turn {
        field: f,
        now: Some(v),
        ..Turn::default()
    }
}
