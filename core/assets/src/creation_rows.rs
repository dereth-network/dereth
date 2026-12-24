//! A world's own character creation: `[[starter-area]]`, `[[heritage]]`, `[[heritage-skill]]` and
//! `[[heritage-template]]` rows, applied over the creation table ([`CharGen`], `0x0E000002`) the
//! files hold. A world builder compiles a world's rows into the table it writes, and a server lays
//! the table it serves from the rows a world's pack carries: both read a row, name what it sets and
//! apply it here, so the two make the same table of the same rows.
//!
//! ```toml
//! [[starter-area]]
//! name = "Hollow Keep"             # an area by its name; a name the table lacks is a new area
//! at = [{ cell = 0xA9B4001F, at = [84, 12, "ground"], heading = 90 }]   # its places
//! heritages = "all"                # or a list of heritages offered it; remove = true takes it out
//!
//! [[heritage]]
//! heritage = "Aluvian"
//! skill_credits = 52               # also attribute_credits; remove = true takes it out
//!
//! [[heritage-skill]]
//! heritage = "Aluvian"
//! skill = "Dagger"                 # a skill the heritage starts with, and its costs
//! trained_cost = 2
//! specialized_cost = 6             # a skill new to the heritage gives both; remove = true
//! second = true                    # of the heritage's second set, which a server swaps for the
//!                                  # skills it starts with; no table a client reads holds it
//!
//! [[heritage-template]]
//! heritage = "Aluvian"
//! name = "Bow Hunter"              # a template by its name; a new name is a new template
//! strength = 30                    # also icon, title, the other attributes, trained, specialized
//! trained = ["Melee Defense"]
//! ```
//!
//! Each field a row sets is an item that two rows can both set ([`CreationRow::items`]); of those,
//! the one that stands is applied ([`CharGen::apply_creation_fields`]): the starter areas first,
//! then the heritages' credits, skills and templates, then the heritages taken out.

use std::collections::BTreeMap;

use crate::contract_rows::Place;
use crate::skill_rows::key_of;
use crate::tables::{CharGen, CharGenTemplate, StarterArea};

/// The creation table's record.
pub const CREATION_TABLE: u32 = 0x0E00_0002;

/// The kinds of row of character creation, in the order a records file's are read.
pub const KINDS: [&str; 4] = [
    "starter-area",
    "heritage",
    "heritage-skill",
    "heritage-template",
];

/// The skill a name names, by its number; `None` for a name the skill table lacks.
pub type SkillOf<'a> = &'a dyn Fn(&str) -> Option<u32>;
/// The ground's height under landblock meters `x`, `y` of outdoor cell `cell`.
pub type GroundOf<'a> = &'a dyn Fn(u32, f32, f32) -> Option<f32>;

/// `[[starter-area]]`: an area by its name, its places, the heritages offered it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StarterAreaRow {
    pub name: String,
    pub heritages: Option<toml::Value>,
    pub at: Option<Vec<Place>>,
    pub remove: bool,
}

/// `[[heritage]]`: a heritage's credits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeritageRow {
    pub heritage: String,
    pub attribute_credits: Option<u32>,
    pub skill_credits: Option<u32>,
    pub remove: bool,
}

/// `[[heritage-skill]]`: a skill a heritage starts with, and its costs; or one of its second set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeritageSkillRow {
    pub heritage: String,
    pub skill: String,
    pub trained_cost: Option<i32>,
    pub specialized_cost: Option<i32>,
    /// Whether the skill is of the heritage's second set ([`CharGen::second_skills`]).
    pub second: bool,
    pub remove: bool,
}

/// The heritages' second sets: by a heritage's key, its skills with their costs to train and to
/// specialize.
pub type SecondSkills = BTreeMap<u32, Vec<(u32, i32, i32)>>;

/// The skills Heavy, Light, Finesse and Missile Weapons replaced, by their keys ([`key_of`]). A
/// later skill table doesn't name them, and a second set still does.
const FORMER_WEAPON_SKILLS: [(&str, u32); 10] = [
    ("axe", 1),
    ("bow", 2),
    ("crossbow", 3),
    ("dagger", 4),
    ("mace", 5),
    ("spear", 9),
    ("staff", 10),
    ("sword", 11),
    ("thrownweapons", 12),
    ("unarmedcombat", 13),
];

/// `[[heritage-template]]`: one of a heritage's templates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeritageTemplateRow {
    pub heritage: String,
    pub name: String,
    pub icon: Option<u32>,
    pub title: Option<u32>,
    /// Strength, endurance, coordination, quickness, focus and self ([`ATTRIBUTES`]).
    pub attributes: [Option<u32>; 6],
    pub trained: Option<Vec<String>>,
    pub specialized: Option<Vec<String>>,
    pub remove: bool,
}

/// A template's attributes, by the names a row gives them, in the table's order.
pub const ATTRIBUTES: [&str; 6] = [
    "strength",
    "endurance",
    "coordination",
    "quickness",
    "focus",
    "self",
];

/// A row of character creation.
#[derive(Clone, Debug, PartialEq)]
pub enum CreationRow {
    Area(StarterAreaRow),
    Heritage(HeritageRow),
    HeritageSkill(HeritageSkillRow),
    Template(HeritageTemplateRow),
}

fn text(v: &toml::Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn number<T: TryFrom<i64>>(v: &toml::Value) -> Option<T> {
    v.as_integer().and_then(|i| T::try_from(i).ok())
}

fn names(v: &toml::Value) -> Option<Vec<String>> {
    v.as_array()?.iter().map(text).collect()
}

impl CreationRow {
    /// The row a table of kind `kind` ([`KINDS`]) writes. Its `prov`, where it came from, is not
    /// the table's.
    ///
    /// # Errors
    /// A key the kind has no field for, a value of the wrong kind, or no name of what it is of.
    pub fn from_toml(kind: &str, t: &toml::Table) -> Result<Self, String> {
        let get = |k: &str| t.get(k);
        let bad = |k: &str| format!("a {kind}'s {k} is not of its kind");
        let need = |k: &str| -> Result<String, String> {
            get(k)
                .map(|v| text(v).ok_or_else(|| bad(k)))
                .transpose()?
                .ok_or_else(|| format!("a {kind} row names its {k}"))
        };
        let opt = |k: &str| -> Result<Option<u32>, String> {
            get(k).map(|v| number(v).ok_or_else(|| bad(k))).transpose()
        };
        let cost = |k: &str| -> Result<Option<i32>, String> {
            get(k).map(|v| number(v).ok_or_else(|| bad(k))).transpose()
        };
        let list = |k: &str| -> Result<Option<Vec<String>>, String> {
            get(k).map(|v| names(v).ok_or_else(|| bad(k))).transpose()
        };
        let remove = get("remove")
            .map(|v| v.as_bool().ok_or_else(|| bad("remove")))
            .transpose()?
            .unwrap_or(false);
        let keys: &[&str] = match kind {
            "starter-area" => &["name", "heritages", "at"],
            "heritage" => &["heritage", "attribute_credits", "skill_credits"],
            "heritage-skill" => &[
                "heritage",
                "skill",
                "trained_cost",
                "specialized_cost",
                "second",
            ],
            "heritage-template" => &[
                "heritage",
                "name",
                "icon",
                "title",
                "strength",
                "endurance",
                "coordination",
                "quickness",
                "focus",
                "self",
                "trained",
                "specialized",
            ],
            _ => return Err(format!("{kind:?} is not a row of character creation")),
        };
        if let Some(k) = t
            .keys()
            .find(|k| !keys.contains(&k.as_str()) && !["remove", "prov"].contains(&k.as_str()))
        {
            return Err(format!("a {kind} has no field {k:?}"));
        }
        Ok(match kind {
            "starter-area" => Self::Area(StarterAreaRow {
                name: need("name")?,
                heritages: get("heritages").cloned(),
                at: get("at")
                    .map(|v| {
                        v.as_array()
                            .ok_or_else(|| bad("at"))?
                            .iter()
                            .map(Place::from_toml)
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .transpose()?,
                remove,
            }),
            "heritage" => Self::Heritage(HeritageRow {
                heritage: need("heritage")?,
                attribute_credits: opt("attribute_credits")?,
                skill_credits: opt("skill_credits")?,
                remove,
            }),
            "heritage-skill" => Self::HeritageSkill(HeritageSkillRow {
                heritage: need("heritage")?,
                skill: need("skill")?,
                trained_cost: cost("trained_cost")?,
                specialized_cost: cost("specialized_cost")?,
                second: match get("second") {
                    None => false,
                    Some(toml::Value::Boolean(true)) => true,
                    Some(_) => return Err(format!("a {kind}'s second is true, or left out")),
                },
                remove,
            }),
            _ => {
                let mut attributes = [None; 6];
                for (a, name) in attributes.iter_mut().zip(ATTRIBUTES) {
                    *a = opt(name)?;
                }
                Self::Template(HeritageTemplateRow {
                    heritage: need("heritage")?,
                    name: need("name")?,
                    icon: opt("icon")?,
                    title: opt("title")?,
                    attributes,
                    trained: list("trained")?,
                    specialized: list("specialized")?,
                    remove,
                })
            }
        })
    }

    /// The rows of character creation of a records file, each kind's in the order it writes them,
    /// the kinds in [`KINDS`]' order; its other rows are other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a row that does not read, said with its place among them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let mut out = Vec::new();
        for kind in KINDS {
            let Some(rows) = file.get(kind) else {
                continue;
            };
            let rows = rows
                .as_array()
                .ok_or_else(|| format!("{kind} is a list of rows, [[{kind}]]"))?;
            for (n, r) in rows.iter().enumerate() {
                let t = r
                    .as_table()
                    .ok_or_else(|| format!("a [[{kind}]] row is a table"))?;
                out.push(
                    Self::from_toml(kind, t).map_err(|e| format!("{kind} row {}: {e}", n + 1))?,
                );
            }
        }
        Ok(out)
    }

    /// Each field the row sets, as the item two rows can both set and its value: the item names
    /// what it is of (`starter-area <name>`, `heritage <heritage>`, `heritage-skill <heritage>
    /// <skill number>`, with `second` before the number for one of the second set,
    /// `heritage-template <heritage> <name>`, the names as [`key_of`] keys them) and ends in the
    /// field.
    ///
    /// # Errors
    /// A heritage `cg` lacks, or a skill `skill` does not know.
    pub fn items(&self, cg: &CharGen, skill: SkillOf<'_>) -> Result<Vec<(String, String)>, String> {
        let mut out = Vec::new();
        match self {
            Self::Area(a) => {
                let k = key_of(&a.name);
                if a.remove {
                    out.push((format!("starter-area {k} remove"), "true".into()));
                }
                if let Some(v) = &a.at {
                    out.push((format!("starter-area {k} at"), format!("{v:?}")));
                }
                if let Some(v) = &a.heritages {
                    out.push((format!("starter-area {k} heritages"), v.to_string()));
                }
            }
            Self::Heritage(h) => {
                let k = key_of(&cg.heritage_name(&h.heritage)?);
                if h.remove {
                    out.push((format!("heritage {k} remove"), "true".into()));
                }
                if let Some(v) = h.attribute_credits {
                    out.push((format!("heritage {k} attribute-credits"), v.to_string()));
                }
                if let Some(v) = h.skill_credits {
                    out.push((format!("heritage {k} skill-credits"), v.to_string()));
                }
            }
            Self::HeritageSkill(s) => {
                let k = key_of(&cg.heritage_name(&s.heritage)?);
                let k = if s.second {
                    format!(
                        "heritage-skill {k} second {}",
                        second_named(skill, &s.skill)?
                    )
                } else {
                    format!("heritage-skill {k} {}", skill_named(skill, &s.skill)?)
                };
                if s.remove {
                    out.push((format!("{k} remove"), "true".into()));
                }
                if let Some(v) = s.trained_cost {
                    out.push((format!("{k} trained-cost"), v.to_string()));
                }
                if let Some(v) = s.specialized_cost {
                    out.push((format!("{k} specialized-cost"), v.to_string()));
                }
            }
            Self::Template(t) => {
                let k = format!(
                    "heritage-template {} {}",
                    key_of(&cg.heritage_name(&t.heritage)?),
                    key_of(&t.name)
                );
                if t.remove {
                    out.push((format!("{k} remove"), "true".into()));
                }
                let mut fields = vec![("icon", t.icon), ("title", t.title)];
                fields.extend(ATTRIBUTES.into_iter().zip(t.attributes));
                for (name, v) in fields {
                    if let Some(v) = v {
                        out.push((format!("{k} {name}"), v.to_string()));
                    }
                }
                for (name, v) in [("trained", &t.trained), ("specialized", &t.specialized)] {
                    if let Some(v) = v {
                        for s in v {
                            skill_named(skill, s)?;
                        }
                        out.push((format!("{k} {name}"), format!("{v:?}")));
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The skill named `name`, by its number.
fn skill_named(skill: SkillOf<'_>, name: &str) -> Result<u32, String> {
    skill(name).ok_or_else(|| format!("the skill table has no skill {name:?}"))
}

/// A second set's skill: one the skill table names, or a weapon skill it no longer does.
fn second_named(skill: SkillOf<'_>, name: &str) -> Result<u32, String> {
    skill_named(skill, name).or_else(|e| {
        let key = key_of(name);
        FORMER_WEAPON_SKILLS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, id)| *id)
            .ok_or(e)
    })
}

impl CharGen {
    /// The second sets `rows` give the heritages, each field a row sets standing over an earlier
    /// row's. Applying the rows to the table ([`Self::apply_creation_rows`]) leaves them out.
    ///
    /// # Errors
    /// The place in `rows` of the first row that doesn't apply, and why: a heritage or a skill the
    /// tables lack, or a skill new to a second set without both its costs.
    pub fn second_skills(
        &self,
        rows: &[CreationRow],
        skill: SkillOf<'_>,
    ) -> Result<SecondSkills, (usize, String)> {
        let mut out = SecondSkills::new();
        for (n, row) in rows.iter().enumerate() {
            let CreationRow::HeritageSkill(s) = row else {
                continue;
            };
            if !s.second {
                continue;
            }
            let heritage = self.heritage_named(&s.heritage).map_err(|e| (n, e))?;
            let id = second_named(skill, &s.skill).map_err(|e| (n, e))?;
            let set = out.entry(heritage).or_default();
            let was = set.iter().position(|(k, _, _)| *k == id);
            if s.remove {
                if let Some(i) = was {
                    set.remove(i);
                }
                continue;
            }
            match (was, s.trained_cost, s.specialized_cost) {
                (Some(i), t, sp) => {
                    set[i].1 = t.unwrap_or(set[i].1);
                    set[i].2 = sp.unwrap_or(set[i].2);
                }
                (None, Some(t), Some(sp)) => set.push((id, t, sp)),
                _ => {
                    return Err((
                        n,
                        format!("{} is new to the second set: it has both costs", s.skill),
                    ));
                }
            }
        }
        out.retain(|_, set| !set.is_empty());
        Ok(out)
    }

    /// The table a character on its heritage's second set follows: each heritage of `second` has
    /// that set in place of the skills it trains for nothing.
    #[must_use]
    pub fn with_second_skills(&self, second: &SecondSkills) -> Self {
        let mut made = self.clone();
        for (heritage, set) in second {
            if let Some(g) = made.heritage_groups.get_mut(heritage) {
                g.skills
                    .retain(|(id, trained, _)| *trained != 0 && !set.iter().any(|s| s.0 == *id));
                g.skills.extend(set);
            }
        }
        made
    }

    /// The heritage named `name` (spaces and case aside), by its key.
    ///
    /// # Errors
    /// A name no heritage has, with the heritages there are.
    pub fn heritage_named(&self, name: &str) -> Result<u32, String> {
        let want = key_of(name);
        self.heritage_groups
            .iter()
            .find(|(_, h)| key_of(&h.name) == want)
            .map(|(k, _)| *k)
            .ok_or_else(|| {
                let known: Vec<&str> = self
                    .heritage_groups
                    .values()
                    .map(|h| h.name.as_str())
                    .collect();
                format!("{name:?} is not a heritage; the heritages are {known:?}")
            })
    }

    /// The heritage named `name`'s own name.
    fn heritage_name(&self, name: &str) -> Result<String, String> {
        let k = self.heritage_named(name)?;
        Ok(self.heritage_groups[&k].name.clone())
    }

    /// Apply the fields that stand, `won` (each the item [`CreationRow::items`] names and the row
    /// whose value stands for it, in the order the items were first set): the starter areas first
    /// (those taken out go, those named are changed or added, then each heritage is offered the
    /// areas the rows say), then the heritages' credits, skills and templates, then the heritages
    /// taken out, so what a row changed of one goes with it.
    ///
    /// # Errors
    /// The place in `won` of the first that does not apply, and why.
    #[allow(clippy::too_many_lines)]
    pub fn apply_creation_fields(
        &mut self,
        won: &[(&str, &CreationRow)],
        skill: SkillOf<'_>,
        ground: GroundOf<'_>,
    ) -> Result<(), (usize, String)> {
        let field_of = |item: &str| item.rsplit(' ').next().unwrap_or_default().to_owned();
        let at = |n: usize| move |e: String| (n, e);

        // Starter areas.
        let mut areas: Vec<(StarterArea, Option<usize>)> = self
            .starter_areas
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, a)| (a, Some(i)))
            .collect();
        let mut offered: Vec<(String, Option<toml::Value>, usize)> = Vec::new();
        for (n, (item, row)) in won.iter().enumerate() {
            let CreationRow::Area(a) = row else { continue };
            let k = key_of(&a.name);
            let found = areas.iter().position(|(x, _)| key_of(&x.name) == k);
            match field_of(item).as_str() {
                "remove" => {
                    let i = found.ok_or_else(|| {
                        (
                            n,
                            format!("there is no starter area {:?} to take out", a.name),
                        )
                    })?;
                    areas.remove(i);
                }
                "at" => {
                    let locations =
                        a.at.as_deref()
                            .unwrap_or_default()
                            .iter()
                            .map(|p| p.position(ground))
                            .collect::<Result<Vec<_>, _>>()
                            .map_err(at(n))?;
                    match found {
                        Some(i) => areas[i].0.locations = locations,
                        None => {
                            areas.push((
                                StarterArea {
                                    name: a.name.clone(),
                                    locations,
                                },
                                None,
                            ));
                            if a.heritages.is_none() {
                                offered.push((k.clone(), None, n));
                            }
                        }
                    }
                }
                "heritages" => offered.push((k.clone(), a.heritages.clone(), n)),
                _ => {}
            }
        }
        // The old index of each area to its new one.
        let remap: BTreeMap<u32, u32> = areas
            .iter()
            .enumerate()
            .filter_map(|(new, (_, old))| {
                Some((u32::try_from((*old)?).ok()?, u32::try_from(new).ok()?))
            })
            .collect();
        for h in self.heritage_groups.values_mut() {
            for list in [&mut h.primary_start_areas, &mut h.secondary_start_areas] {
                *list = list.iter().filter_map(|i| remap.get(i).copied()).collect();
            }
        }
        for (k, heritages, n) in offered {
            let Some(index) = areas.iter().position(|(a, _)| key_of(&a.name) == k) else {
                return Err((n, "a new starter area has its places (at)".into()));
            };
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let all: Vec<u32> = self.heritage_groups.keys().copied().collect();
            let offering: Vec<u32> = match &heritages {
                None => all,
                Some(toml::Value::String(s)) if s == "all" => all,
                Some(toml::Value::Array(list)) => list
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .ok_or_else(|| "a heritage is named".to_owned())
                            .and_then(|name| self.heritage_named(name))
                    })
                    .collect::<Result<_, _>>()
                    .map_err(at(n))?,
                Some(_) => {
                    return Err((n, "heritages is \"all\" or a list of heritages".into()));
                }
            };
            for (hk, h) in &mut self.heritage_groups {
                let has = h.primary_start_areas.contains(&index)
                    || h.secondary_start_areas.contains(&index);
                if offering.contains(hk) {
                    if !has {
                        h.primary_start_areas.push(index);
                    }
                } else {
                    h.primary_start_areas.retain(|i| *i != index);
                    h.secondary_start_areas.retain(|i| *i != index);
                }
            }
        }
        self.starter_areas = areas.into_iter().map(|(a, _)| a).collect();

        // Heritages: their credits, their skills' costs and their templates.
        for (n, (item, row)) in won.iter().enumerate() {
            let field = field_of(item);
            match row {
                CreationRow::Area(_) => {}
                CreationRow::Heritage(h) => {
                    let hk = self.heritage_named(&h.heritage).map_err(at(n))?;
                    let g = self.heritage_groups.get_mut(&hk).expect("named");
                    match field.as_str() {
                        "attribute-credits" => {
                            g.attribute_credits =
                                h.attribute_credits.unwrap_or(g.attribute_credits);
                        }
                        "skill-credits" => {
                            g.skill_credits = h.skill_credits.unwrap_or(g.skill_credits);
                        }
                        _ => {}
                    }
                }
                // The table a client reads has no second sets.
                CreationRow::HeritageSkill(s) if s.second => {}
                CreationRow::HeritageSkill(s) => {
                    let hk = self.heritage_named(&s.heritage).map_err(at(n))?;
                    let sk = skill_named(skill, &s.skill).map_err(at(n))?;
                    let g = self.heritage_groups.get_mut(&hk).expect("named");
                    let found = g.skills.iter().position(|(id, _, _)| *id == sk);
                    if field == "remove" {
                        if let Some(i) = found {
                            g.skills.remove(i);
                        }
                        continue;
                    }
                    let i = match found {
                        Some(i) => i,
                        None => {
                            let (Some(t), Some(sp)) = (s.trained_cost, s.specialized_cost) else {
                                return Err((
                                    n,
                                    format!(
                                        "{} is new to the heritage: it has both costs",
                                        s.skill
                                    ),
                                ));
                            };
                            g.skills.push((sk, t, sp));
                            g.skills.len() - 1
                        }
                    };
                    match field.as_str() {
                        "trained-cost" => g.skills[i].1 = s.trained_cost.unwrap_or(g.skills[i].1),
                        "specialized-cost" => {
                            g.skills[i].2 = s.specialized_cost.unwrap_or(g.skills[i].2);
                        }
                        _ => {}
                    }
                }
                CreationRow::Template(t) => {
                    let hk = self.heritage_named(&t.heritage).map_err(at(n))?;
                    let ids = |list: &Option<Vec<String>>| -> Result<Vec<u32>, (usize, String)> {
                        list.as_deref()
                            .unwrap_or_default()
                            .iter()
                            .map(|s| skill_named(skill, s).map_err(at(n)))
                            .collect()
                    };
                    let g = self.heritage_groups.get_mut(&hk).expect("named");
                    let k = key_of(&t.name);
                    let found = g.templates.iter().position(|x| key_of(&x.name) == k);
                    if field == "remove" {
                        match found {
                            Some(0) => {
                                return Err((
                                    n,
                                    "the first template (the player's own choice) stays".into(),
                                ));
                            }
                            Some(i) => {
                                g.templates.remove(i);
                            }
                            None => {}
                        }
                        continue;
                    }
                    let i = found.unwrap_or_else(|| {
                        g.templates.push(CharGenTemplate {
                            name: t.name.clone(),
                            icon: 0,
                            title: 0,
                            attributes: [10; 6],
                            normal_skills: Vec::new(),
                            primary_skills: Vec::new(),
                        });
                        g.templates.len() - 1
                    });
                    let x = &mut g.templates[i];
                    match field.as_str() {
                        "icon" => x.icon = t.icon.unwrap_or(x.icon),
                        "title" => x.title = t.title.unwrap_or(x.title),
                        "trained" => x.normal_skills = ids(&t.trained)?,
                        "specialized" => x.primary_skills = ids(&t.specialized)?,
                        f => {
                            if let Some(a) = ATTRIBUTES.iter().position(|a| *a == f) {
                                x.attributes[a] = t.attributes[a].unwrap_or(x.attributes[a]);
                            }
                        }
                    }
                }
            }
        }
        // Heritages taken out go last: what a row changed of one goes with it.
        for (n, (item, row)) in won.iter().enumerate() {
            if let (CreationRow::Heritage(h), true) = (row, item.ends_with(" remove")) {
                let hk = self.heritage_named(&h.heritage).map_err(at(n))?;
                if self.heritage_groups.len() == 1 {
                    return Err((n, "character creation keeps at least one heritage".into()));
                }
                self.heritage_groups.remove(&hk);
                self.heritage_order.retain(|k| *k != hk);
            }
        }
        Ok(())
    }

    /// Apply `rows` as a world builder does when no two set one item otherwise: each field a row
    /// sets ([`CreationRow::items`]), the last row's standing for each, in the order the items
    /// were first set ([`Self::apply_creation_fields`]).
    ///
    /// # Errors
    /// The place in `rows` of the first row that does not apply, and why.
    pub fn apply_creation_rows(
        &mut self,
        rows: &[CreationRow],
        skill: SkillOf<'_>,
        ground: GroundOf<'_>,
    ) -> Result<(), (usize, String)> {
        let mut order: Vec<String> = Vec::new();
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for (n, r) in rows.iter().enumerate() {
            for (item, _) in r.items(self, skill).map_err(|e| (n, e))? {
                if by.insert(item.clone(), n).is_none() {
                    order.push(item);
                }
            }
        }
        let won: Vec<(&str, &CreationRow)> =
            order.iter().map(|i| (i.as_str(), &rows[by[i]])).collect();
        self.apply_creation_fields(&won, skill, ground)
            .map_err(|(n, e)| (by[order[n].as_str()], e))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the character-creation rows a world builder and a server share)
    use super::*;
    use crate::tables::HeritageGroup;
    use dereth_primitives::{CellId, DataId, Frame, Position};

    /// Two heritages offered the land's one starter area, Aluvians starting with Dagger (skill 2)
    /// and a template of their own choice.
    fn table() -> CharGen {
        let heritage = |name: &str| HeritageGroup {
            description: None,
            name: name.to_owned(),
            icon: 0,
            setup: DataId(0),
            environment_setup: DataId(0),
            attribute_credits: 330,
            skill_credits: 50,
            primary_start_areas: vec![0],
            secondary_start_areas: vec![],
            skills: if name == "Aluvian" {
                vec![(2, 4, 8)]
            } else {
                vec![]
            },
            templates: vec![CharGenTemplate {
                name: "Custom".into(),
                icon: 0,
                title: 0,
                attributes: [10; 6],
                normal_skills: vec![],
                primary_skills: vec![],
            }],
            sex_order: vec![],
            template_presentations: BTreeMap::new(),
            sex_table_marker: 0,
            sexes: BTreeMap::new(),
        };
        CharGen {
            help_strings: vec![],
            id: DataId(CREATION_TABLE),
            second_data_id: DataId(0),
            starter_areas: vec![StarterArea {
                name: "Arwic".into(),
                locations: vec![Position {
                    cell: CellId(0x6398_002F),
                    frame: Frame::default(),
                }],
            }],
            hg_table_marker: 0,
            heritage_order: vec![1, 2],
            heritage_groups: BTreeMap::from([(1, heritage("Aluvian")), (2, heritage("Sho"))]),
        }
    }

    fn skill(name: &str) -> Option<u32> {
        match key_of(name).as_str() {
            "dagger" => Some(2),
            "meleedefense" => Some(6),
            _ => None,
        }
    }

    fn ground(_: u32, _: f32, _: f32) -> Option<f32> {
        Some(42.0)
    }

    #[test]
    fn rows_change_areas_heritages_skills_and_templates() {
        let mut cg = table();
        let rows = CreationRow::read_file(
            "[[starter-area]]\nname = \"Hollow Keep\"\nheritages = [\"Sho\"]\n\
             at = [{ cell = 0xA9B40001, at = [84, 12, \"ground\"], heading = 90 }]\n\n\
             [[starter-area]]\nname = \"arwic\"\nremove = true\n\n\
             [[heritage]]\nheritage = \"aluvian\"\nskill_credits = 52\n\n\
             [[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Melee Defense\"\n\
             trained_cost = 2\nspecialized_cost = 6\n\n\
             [[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Dagger\"\ntrained_cost = 3\n\n\
             [[heritage-template]]\nheritage = \"Sho\"\nname = \"Bow Hunter\"\nstrength = 30\n\
             trained = [\"Melee Defense\"]\n\n\
             [[heritage]]\nheritage = \"Sho\"\nskill_credits = 48\n\n[[skill]]\nid = 1\n",
        )
        .expect("rows");
        assert_eq!(rows.len(), 7, "the skill row is another table's");
        cg.apply_creation_rows(&rows, &skill, &ground)
            .expect("they apply");

        assert_eq!(cg.starter_areas.len(), 1, "Arwic out, Hollow Keep in");
        let keep = &cg.starter_areas[0];
        assert_eq!(keep.name, "Hollow Keep");
        assert_eq!(keep.locations[0].cell, CellId(0xA9B4_0001));
        assert!((keep.locations[0].frame.origin.z - 42.0).abs() < f32::EPSILON);
        let (aluvian, sho) = (&cg.heritage_groups[&1], &cg.heritage_groups[&2]);
        assert_eq!(
            aluvian.primary_start_areas,
            [] as [u32; 0],
            "only Sho is offered it"
        );
        assert_eq!(sho.primary_start_areas, [0]);
        assert_eq!((aluvian.skill_credits, sho.skill_credits), (52, 48));
        assert_eq!(aluvian.skills, [(2, 3, 8), (6, 2, 6)]);
        let hunter = &sho.templates[1];
        assert_eq!(
            (
                hunter.name.as_str(),
                hunter.attributes[0],
                hunter.attributes[1]
            ),
            ("Bow Hunter", 30, 10)
        );
        assert_eq!(hunter.normal_skills, [6]);
    }

    #[test]
    fn the_last_row_stands_and_a_heritage_taken_out_goes_last() {
        let mut cg = table();
        let rows = CreationRow::read_file(
            "[[heritage]]\nheritage = \"Sho\"\nskill_credits = 40\n\n\
             [[heritage]]\nheritage = \"Sho\"\nremove = true\n\n\
             [[heritage]]\nheritage = \"Aluvian\"\nskill_credits = 44\n\n\
             [[heritage]]\nheritage = \"Aluvian\"\nskill_credits = 46\n",
        )
        .expect("rows");
        cg.apply_creation_rows(&rows, &skill, &ground)
            .expect("they apply");
        assert_eq!(cg.heritage_order, [1]);
        assert_eq!(cg.heritage_groups[&1].skill_credits, 46);
    }

    #[test]
    fn a_second_set_stands_apart_from_the_table_and_takes_the_free_skills_place() {
        let mut cg = table();
        cg.heritage_groups.get_mut(&1).unwrap().skills = vec![(2, 0, 4), (6, 5, 9)];
        let before = cg.clone();
        let rows = CreationRow::read_file(
            "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Melee Defense\"\n\
             trained_cost = 0\nspecialized_cost = 3\nsecond = true\n\n\
             [[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Thrown Weapons\"\n\
             trained_cost = 0\nspecialized_cost = 6\nsecond = true\n\n\
             [[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Melee Defense\"\n\
             specialized_cost = 0\nsecond = true\n\n\
             [[heritage-skill]]\nheritage = \"Sho\"\nskill = \"Dagger\"\n\
             trained_cost = 0\nspecialized_cost = 4\nsecond = true\n\n\
             [[heritage-skill]]\nheritage = \"Sho\"\nskill = \"Dagger\"\n\
             second = true\nremove = true\n",
        )
        .expect("rows");
        cg.apply_creation_rows(&rows, &skill, &ground)
            .expect("they apply");
        assert_eq!(cg, before, "the table a client reads is as it was");
        let second = cg.second_skills(&rows, &skill).expect("sets");
        assert_eq!(
            second,
            SecondSkills::from([(1, vec![(6, 0, 0), (12, 0, 6)])]),
            "a later row's field stands, a skill the table no longer names keeps its number, and \
             a set with nothing left is none"
        );
        let made = cg.with_second_skills(&second);
        assert_eq!(made.heritage_groups[&1].skills, [(6, 0, 0), (12, 0, 6)]);
        assert_eq!(made.heritage_groups[&2], before.heritage_groups[&2]);
    }

    #[test]
    fn a_second_set_row_that_does_not_apply_is_refused_and_says_why() {
        for (text, said) in [
            (
                "heritage = \"Gharu\"\nskill = \"Dagger\"\ntrained_cost = 0\nspecialized_cost = 0",
                "\"Gharu\" is not a heritage",
            ),
            (
                "heritage = \"Sho\"\nskill = \"Juggling\"\ntrained_cost = 0\nspecialized_cost = 0",
                "no skill \"Juggling\"",
            ),
            (
                "heritage = \"Sho\"\nskill = \"Dagger\"\ntrained_cost = 0",
                "new to the second set: it has both costs",
            ),
        ] {
            let rows =
                CreationRow::read_file(&format!("[[heritage-skill]]\n{text}\nsecond = true\n"))
                    .expect(text);
            let e = table().second_skills(&rows, &skill).expect_err(text).1;
            assert!(e.contains(said), "{text}: {e}");
        }
        let e = CreationRow::read_file(
            "[[heritage-skill]]\nheritage = \"Sho\"\nskill = \"Dagger\"\nsecond = false\n",
        )
        .expect_err("second is true or left out");
        assert!(e.contains("second is true"), "{e}");
    }

    #[test]
    fn a_row_that_does_not_apply_is_refused_and_says_why() {
        for (text, said) in [
            ("[[heritage]]\nheritage = \"Gharu\"\nskill_credits = 1\n", "\"Gharu\" is not a heritage"),
            ("[[heritage-skill]]\nheritage = \"Sho\"\nskill = \"Juggling\"\ntrained_cost = 1\n", "no skill \"Juggling\""),
            ("[[heritage-skill]]\nheritage = \"Sho\"\nskill = \"Dagger\"\ntrained_cost = 1\n", "it has both costs"),
            ("[[heritage-template]]\nheritage = \"Sho\"\nname = \"Custom\"\nremove = true\n", "the first template"),
            ("[[starter-area]]\nname = \"Nowhere\"\nremove = true\n", "no starter area \"Nowhere\""),
            ("[[starter-area]]\nname = \"Nowhere\"\nheritages = \"all\"\n", "has its places"),
            ("[[heritage]]\nheritage = \"Sho\"\nremove = true\n\n[[heritage]]\nheritage = \"Aluvian\"\nremove = true\n", "at least one heritage"),
        ] {
            let e = table()
                .apply_creation_rows(&CreationRow::read_file(text).expect(text), &skill, &ground)
                .expect_err(text)
                .1;
            assert!(e.contains(said), "{text}: {e}");
        }
        for (text, said) in [
            (
                "[[heritage]]\nheritage = \"Sho\"\nluck = 1\n",
                "no field \"luck\"",
            ),
            ("[[heritage]]\nskill_credits = 1\n", "names its heritage"),
            (
                "[[starter-area]]\nname = \"x\"\nat = [{ cell = 1, at = [1, 2] }]\n",
                "a place is [x, y, z]",
            ),
        ] {
            let e = CreationRow::read_file(text).expect_err(text);
            assert!(e.contains(said), "{text}: {e}");
        }
    }
}
