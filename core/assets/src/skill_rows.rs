//! A world's own skills: `[[skill]]` rows, each setting fields of one skill of the skill table
//! ([`SkillTable`], `0x0E000004`), adding one or taking one out, applied over the table the files
//! hold. A world builder compiles a world's rows into the table it writes, and a server lays the
//! table it serves from the rows a world's pack carries: both read a row and apply it here, so the
//! two make the same table of the same rows.
//!
//! ```toml
//! [[skill]]
//! skill = "Melee Defense"      # a skill by the files' name, spaces and case aside
//! trained_cost = 4
//! specialized_cost = 8
//!
//! [[skill]]
//! id = 1                       # a skill the table lacks, by its number
//! like = "Heavy Weapons"       # optional: a new skill starts as a copy of this one
//! name = "Axe"
//! formula = { attributes = ["Strength", "Coordination"], divisor = 3 }
//! # also: description, icon, category, chargen_use, min_level, upper_bound, lower_bound,
//! # learn_mod; remove = true takes a skill out; prov is where it came from
//! ```

use std::collections::BTreeMap;

use crate::tables::{SkillBase, SkillFormula, SkillTable};

/// The skill table's record.
pub const SKILL_TABLE: u32 = 0x0E00_0004;

/// The fields a row can set, by the names a world builder gives them, in the order a row's are
/// applied.
pub const FIELDS: [&str; 13] = [
    "like",
    "name",
    "description",
    "icon",
    "trained-cost",
    "specialized-cost",
    "category",
    "chargen-use",
    "min-level",
    "formula",
    "upper-bound",
    "lower-bound",
    "learn-mod",
];

/// The attribute numbers formulas use.
const ATTRIBUTES: [(&str, u32); 6] = [
    ("strength", 1),
    ("endurance", 2),
    ("quickness", 3),
    ("coordination", 4),
    ("focus", 5),
    ("self", 6),
];

/// A name as the tables compare names: lowercase, with no spaces.
#[must_use]
pub fn key_of(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A skill's formula as a row writes it: `(multiplier × first + multiplier × second + add) /
/// divisor`, rounded; each multiplier 1 when none is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formula {
    pub attributes: Vec<String>,
    pub multipliers: Option<Vec<u32>>,
    pub add: u32,
    pub divisor: u32,
}

impl Formula {
    /// The formula as the table keeps it.
    ///
    /// # Errors
    /// More than two attributes, a name that is no attribute, or multipliers that don't match the
    /// attributes one for one.
    pub fn skill_formula(&self) -> Result<SkillFormula, String> {
        if self.attributes.len() > 2 {
            return Err("a formula has at most two attributes".into());
        }
        let mut attrs = [0u32; 2];
        for (i, a) in self.attributes.iter().enumerate() {
            attrs[i] = ATTRIBUTES
                .iter()
                .find(|(n, _)| *n == key_of(a))
                .map(|(_, v)| *v)
                .ok_or_else(|| {
                    format!(
                        "{a:?} is not an attribute: Strength, Endurance, Quickness, Coordination, Focus or Self"
                    )
                })?;
        }
        let mut mult = [0u32; 2];
        match &self.multipliers {
            Some(m) if m.len() != self.attributes.len() => {
                return Err("a formula has one multiplier for each attribute".into());
            }
            Some(m) => mult[..m.len()].copy_from_slice(m),
            None => {
                for m in mult.iter_mut().take(self.attributes.len()) {
                    *m = 1;
                }
            }
        }
        Ok(SkillFormula {
            w: self.add,
            x: mult[0],
            y: mult[1],
            z: self.divisor,
            attr1: attrs[0],
            attr2: attrs[1],
        })
    }

    /// The formula a row's `formula = { ... }` writes.
    ///
    /// # Errors
    /// Anything but such a table: an unknown key, a value of the wrong kind, no divisor.
    pub fn from_toml(v: &toml::Value) -> Result<Self, String> {
        let t = v
            .as_table()
            .ok_or("a formula is { attributes, multipliers, add, divisor }")?;
        let mut f = Self {
            attributes: Vec::new(),
            multipliers: None,
            add: 0,
            divisor: 0,
        };
        let mut divisor = None;
        for (k, v) in t {
            match k.as_str() {
                "attributes" => {
                    f.attributes = strings(v).ok_or("a formula's attributes are names")?;
                }
                "multipliers" => {
                    f.multipliers = Some(numbers(v).ok_or("a formula's multipliers are numbers")?);
                }
                "add" => f.add = number(v).ok_or("a formula's add is a number")?,
                "divisor" => divisor = Some(number(v).ok_or("a formula's divisor is a number")?),
                _ => return Err(format!("a formula has no {k:?}")),
            }
        }
        f.divisor = divisor.ok_or("a formula names its divisor")?;
        Ok(f)
    }
}

fn number<T: TryFrom<i64>>(v: &toml::Value) -> Option<T> {
    v.as_integer().and_then(|i| T::try_from(i).ok())
}

fn float(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) => Some(*f),
        #[allow(clippy::cast_precision_loss)]
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

fn strings(v: &toml::Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn numbers(v: &toml::Value) -> Option<Vec<u32>> {
    v.as_array()?.iter().map(number).collect()
}

/// One `[[skill]]` row: the skill it is of (its number, or its name), the fields it sets, and
/// whether it takes the skill out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkillRow {
    pub skill: Option<String>,
    pub id: Option<u32>,
    pub like: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon: Option<u32>,
    pub trained_cost: Option<i32>,
    pub specialized_cost: Option<i32>,
    pub category: Option<u32>,
    pub chargen_use: Option<i32>,
    pub min_level: Option<u32>,
    pub formula: Option<Formula>,
    pub upper_bound: Option<f64>,
    pub lower_bound: Option<f64>,
    pub learn_mod: Option<f64>,
    pub remove: bool,
}

impl SkillRow {
    /// The row a `[[skill]]` table writes. Its `prov`, where it came from, is not the table's.
    ///
    /// # Errors
    /// A key a skill has no field for, or a value of the wrong kind.
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut r = Self::default();
        for (k, v) in t {
            let k = k.as_str();
            let bad = || format!("a skill's {k} is not of its kind");
            let text = || v.as_str().map(str::to_owned).ok_or_else(bad);
            match k {
                "skill" => r.skill = Some(text()?),
                "id" => r.id = Some(number(v).ok_or_else(bad)?),
                "like" => r.like = Some(text()?),
                "name" => r.name = Some(text()?),
                "description" => r.description = Some(text()?),
                "icon" => r.icon = Some(number(v).ok_or_else(bad)?),
                "trained_cost" => r.trained_cost = Some(number(v).ok_or_else(bad)?),
                "specialized_cost" => r.specialized_cost = Some(number(v).ok_or_else(bad)?),
                "category" => r.category = Some(number(v).ok_or_else(bad)?),
                "chargen_use" => r.chargen_use = Some(number(v).ok_or_else(bad)?),
                "min_level" => r.min_level = Some(number(v).ok_or_else(bad)?),
                "formula" => r.formula = Some(Formula::from_toml(v)?),
                "upper_bound" => r.upper_bound = Some(float(v).ok_or_else(bad)?),
                "lower_bound" => r.lower_bound = Some(float(v).ok_or_else(bad)?),
                "learn_mod" => r.learn_mod = Some(float(v).ok_or_else(bad)?),
                "remove" => r.remove = v.as_bool().ok_or_else(bad)?,
                "prov" => {}
                _ => return Err(format!("a skill has no field {k:?}")),
            }
        }
        Ok(r)
    }

    /// The `[[skill]]` rows of a records file, in the order it writes them; its other rows are
    /// other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a skill row that does not read, said with its place among them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let Some(rows) = file.get("skill") else {
            return Ok(Vec::new());
        };
        let rows = rows
            .as_array()
            .ok_or("skill is a list of rows, [[skill]]")?;
        rows.iter()
            .enumerate()
            .map(|(n, r)| {
                r.as_table()
                    .ok_or_else(|| "a [[skill]] row is a table".to_owned())
                    .and_then(Self::from_toml)
                    .map_err(|e| format!("skill row {}: {e}", n + 1))
            })
            .collect()
    }

    /// Each field of [`FIELDS`] the row sets.
    #[must_use]
    pub fn fields(&self) -> Vec<&'static str> {
        let set = [
            self.like.is_some(),
            self.name.is_some(),
            self.description.is_some(),
            self.icon.is_some(),
            self.trained_cost.is_some(),
            self.specialized_cost.is_some(),
            self.category.is_some(),
            self.chargen_use.is_some(),
            self.min_level.is_some(),
            self.formula.is_some(),
            self.upper_bound.is_some(),
            self.lower_bound.is_some(),
            self.learn_mod.is_some(),
        ];
        FIELDS
            .iter()
            .zip(set)
            .filter_map(|(f, s)| s.then_some(*f))
            .collect()
    }
}

/// A new skill with nothing copied: no formula, usable untrained, a non-weapon skill.
#[must_use]
pub fn new_skill(name: &str) -> SkillBase {
    SkillBase {
        description: String::new(),
        name: name.to_owned(),
        icon: 0,
        trained_cost: 0,
        specialized_cost: 0,
        category: 2,
        chargen_use: 1,
        min_level: 1,
        formula: SkillFormula {
            w: 0,
            x: 0,
            y: 0,
            z: 0,
            attr1: 0,
            attr2: 0,
        },
        upper_bound: 0.0,
        lower_bound: 0.0,
        learn_mod: 1.0,
    }
}

/// The names the rows give new skills, by number: a row may name a skill another row numbers.
#[must_use]
pub fn numbered_names(rows: &[&SkillRow]) -> BTreeMap<String, u32> {
    rows.iter()
        .filter_map(|r| Some((key_of(r.name.as_deref()?), r.id?)))
        .collect()
}

impl SkillTable {
    /// The skill named `name` (spaces and case aside).
    #[must_use]
    pub fn skill_named(&self, name: &str) -> Option<u32> {
        let want = key_of(name);
        self.skills
            .iter()
            .find(|(_, s)| !s.name.trim().is_empty() && key_of(&s.name) == want)
            .map(|(id, _)| *id)
    }

    /// The skill `row` is of: its number, else its name among the table's and those the rows
    /// number (`named`).
    ///
    /// # Errors
    /// A name the table and the rows don't have, or a row naming neither.
    pub fn skill_of_row(
        &self,
        row: &SkillRow,
        named: &BTreeMap<String, u32>,
    ) -> Result<u32, String> {
        match (row.id, &row.skill) {
            (Some(id), _) => Ok(id),
            (None, Some(name)) => self
                .skill_named(name)
                .or_else(|| named.get(&key_of(name)).copied())
                .ok_or_else(|| {
                    format!("the skill table has no skill {name:?}; a new skill is given its number (id)")
                }),
            (None, None) => Err("a skill row names its skill (skill) or its number (id)".into()),
        }
    }

    /// Set field `field` ([`FIELDS`]) of skill `id` to `row`'s, the skill made first when the
    /// table lacks it: a copy of the skill `row` is `like` in `below` (the table before any row),
    /// named `row`'s name, else a new skill of `row`'s name.
    ///
    /// # Errors
    /// A new skill with neither a skill to start from nor a name, a `like` the table below lacks,
    /// or a formula that doesn't read.
    pub fn set_skill_field(
        &mut self,
        id: u32,
        field: &str,
        row: &SkillRow,
        below: &SkillTable,
    ) -> Result<(), String> {
        if let std::collections::btree_map::Entry::Vacant(slot) = self.skills.entry(id) {
            let start = match &row.like {
                Some(like) => {
                    let from = below.skill_named(like).ok_or_else(|| {
                        format!("the skill table has no skill {like:?} to start from")
                    })?;
                    let mut s = below.skills[&from].clone();
                    if let Some(name) = &row.name {
                        s.name.clone_from(name);
                    }
                    s
                }
                None => {
                    let Some(name) = &row.name else {
                        return Err(format!("skill {id} is new: it has a name"));
                    };
                    new_skill(name)
                }
            };
            slot.insert(start);
        }
        let formula = match (field, &row.formula) {
            ("formula", Some(f)) => Some(f.skill_formula()?),
            _ => None,
        };
        let s = self.skills.get_mut(&id).expect("made above");
        match field {
            "name" => {
                if let Some(v) = &row.name {
                    s.name.clone_from(v);
                }
            }
            "description" => {
                if let Some(v) = &row.description {
                    s.description.clone_from(v);
                }
            }
            "icon" => s.icon = row.icon.unwrap_or(s.icon),
            "trained-cost" => s.trained_cost = row.trained_cost.unwrap_or(s.trained_cost),
            "specialized-cost" => {
                s.specialized_cost = row.specialized_cost.unwrap_or(s.specialized_cost);
            }
            "category" => s.category = row.category.unwrap_or(s.category),
            "chargen-use" => s.chargen_use = row.chargen_use.unwrap_or(s.chargen_use),
            "min-level" => s.min_level = row.min_level.unwrap_or(s.min_level),
            "formula" => s.formula = formula.unwrap_or(s.formula),
            "upper-bound" => s.upper_bound = row.upper_bound.unwrap_or(s.upper_bound),
            "lower-bound" => s.lower_bound = row.lower_bound.unwrap_or(s.lower_bound),
            "learn-mod" => s.learn_mod = row.learn_mod.unwrap_or(s.learn_mod),
            _ => {}
        }
        Ok(())
    }

    /// Apply each of `rows` in order, as a world builder does when no two set one field
    /// otherwise: each row's skill taken out, or each field it sets set, a new skill made first
    /// from the table as it stood before the rows.
    ///
    /// # Errors
    /// The first row that does not apply, by its skill; the rows before it stay applied.
    pub fn apply_skill_rows(&mut self, rows: &[SkillRow]) -> Result<(), String> {
        let below = self.clone();
        let named = numbered_names(&rows.iter().collect::<Vec<_>>());
        for r in rows {
            let id = self.skill_of_row(r, &named)?;
            if r.remove {
                self.skills.remove(&id);
                continue;
            }
            for field in r.fields() {
                self.set_skill_field(id, field, r, &below)
                    .map_err(|e| format!("skill {id}: {e}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the skill rows a world builder and a server share)
    use super::*;
    use dereth_primitives::DataId;

    fn table() -> SkillTable {
        let mut melee = new_skill("Melee Defense");
        melee.trained_cost = 10;
        melee.specialized_cost = 20;
        melee.formula.z = 3;
        let mut heavy = new_skill("Heavy Weapons");
        heavy.category = 1;
        heavy.trained_cost = 6;
        SkillTable {
            id: DataId(SKILL_TABLE),
            buckets: 32,
            skills: [(6, melee), (44, heavy)].into_iter().collect(),
            order: Vec::new(),
        }
    }

    #[test]
    fn rows_change_add_and_take_out_skills_in_order() {
        let mut t = table();
        let rows = SkillRow::read_file(
            r#"
            [[skill]]
            skill = "melee defense"
            trained_cost = 4
            specialized_cost = 8
            prov = { from = "authored", by = "an-author" }

            [[skill]]
            id = 1
            like = "Heavy Weapons"
            name = "Axe"
            formula = { attributes = ["Strength", "Coordination"], divisor = 3 }

            [[skill]]
            skill = "Axe"
            trained_cost = 5

            [[contract]]
            id = 9
            "#,
        )
        .expect("rows");
        assert_eq!(rows.len(), 3, "the contract row is another table's");
        t.apply_skill_rows(&rows).expect("they apply");
        assert_eq!(
            (t.skills[&6].trained_cost, t.skills[&6].specialized_cost),
            (4, 8)
        );
        let axe = &t.skills[&1];
        assert_eq!(axe.name, "Axe");
        assert_eq!(axe.category, 1, "started from Heavy Weapons");
        assert_eq!(axe.trained_cost, 5, "a later row, naming the new skill");
        assert_eq!(
            (
                axe.formula.attr1,
                axe.formula.attr2,
                axe.formula.x,
                axe.formula.y,
                axe.formula.z
            ),
            (1, 4, 1, 1, 3)
        );
        t.apply_skill_rows(&SkillRow::read_file("[[skill]]\nid = 44\nremove = true\n").unwrap())
            .expect("taken out");
        assert!(!t.skills.contains_key(&44));
    }

    #[test]
    fn a_row_that_does_not_apply_is_refused_and_says_why() {
        for (text, said) in [
            (
                "[[skill]]\nskill = \"Lockpick\"\ntrained_cost = 1\n",
                "has no skill \"Lockpick\"",
            ),
            (
                "[[skill]]\nid = 99\ntrained_cost = 1\n",
                "skill 99 is new: it has a name",
            ),
            (
                "[[skill]]\nid = 99\nlike = \"Nothing\"\n",
                "no skill \"Nothing\" to start from",
            ),
            ("[[skill]]\ntrained_cost = 1\n", "names its skill"),
            (
                "[[skill]]\nid = 6\nformula = { attributes = [\"Luck\"], divisor = 3 }\n",
                "\"Luck\" is not an attribute",
            ),
        ] {
            let e = table()
                .apply_skill_rows(&SkillRow::read_file(text).expect(text))
                .expect_err(text);
            assert!(e.contains(said), "{e}");
        }
        for (text, said) in [
            ("[[skill]]\nid = 6\ncost = 1\n", "no field \"cost\""),
            (
                "[[skill]]\nid = 6\ntrained_cost = \"x\"\n",
                "not of its kind",
            ),
            (
                "[[skill]]\nid = 6\nformula = { attributes = [] }\n",
                "names its divisor",
            ),
        ] {
            let e = SkillRow::read_file(text).expect_err(text);
            assert!(e.contains(said), "{e}");
        }
    }
}
