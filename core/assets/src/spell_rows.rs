//! A world's own spells: `[[spell]]` rows, each changing fields of one spell the spell table
//! ([`SpellTable`], `0x0E00000E`) holds; a spell is changed, never added. A world builder compiles a
//! world's rows into the table it writes, and a server lays the table it serves from the rows a
//! world's pack carries: both read a row and apply it here, so the two make the same table of the
//! same rows.
//!
//! ```toml
//! [[spell]]
//! id = 6                       # a spell by its number (names are shared: one name, several spells)
//! name = "Mend Self I"
//! mana = 10
//! # also: description, school, icon, category, bitfield, range_constant, range_mod, power,
//! # economy_mod, formula_version, component_loss, duration (seconds, for a spell that runs out),
//! # components (up to eight), caster_effect, target_effect, fizzle_effect, recovery_interval,
//! # recovery_amount, display_order, mana_mod; prov is where it came from
//! ```

use crate::tables::SpellTable;

/// The spell table's record.
pub const SPELL_TABLE: u32 = 0x0E00_000E;

/// The fields a row can set, by the names a world builder gives them, in the order a row's are
/// applied.
pub const FIELDS: [&str; 22] = [
    "name",
    "description",
    "school",
    "icon",
    "category",
    "bitfield",
    "mana",
    "range-constant",
    "range-mod",
    "power",
    "economy-mod",
    "formula-version",
    "component-loss",
    "duration",
    "components",
    "caster-effect",
    "target-effect",
    "fizzle-effect",
    "recovery-interval",
    "recovery-amount",
    "display-order",
    "mana-mod",
];

/// One `[[spell]]` row: the spell it changes, by its number, and the fields it sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpellRow {
    pub id: u32,
    pub name: Option<String>,
    pub description: Option<String>,
    pub school: Option<u32>,
    pub icon: Option<u32>,
    pub category: Option<u32>,
    pub bitfield: Option<u32>,
    pub mana: Option<i32>,
    pub range_constant: Option<f32>,
    pub range_mod: Option<f32>,
    pub power: Option<i32>,
    pub economy_mod: Option<f32>,
    pub formula_version: Option<u32>,
    pub component_loss: Option<f32>,
    pub duration: Option<f64>,
    pub components: Option<Vec<u32>>,
    pub caster_effect: Option<u32>,
    pub target_effect: Option<u32>,
    pub fizzle_effect: Option<u32>,
    pub recovery_interval: Option<f64>,
    pub recovery_amount: Option<f32>,
    pub display_order: Option<i32>,
    pub mana_mod: Option<i32>,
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

impl SpellRow {
    /// The row a `[[spell]]` table writes. Its `prov`, where it came from, is not the table's.
    ///
    /// # Errors
    /// A key a spell has no field for, a value of the wrong kind, or no number.
    #[allow(clippy::cast_possible_truncation)]
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut r = Self::default();
        let mut id = None;
        for (k, v) in t {
            let k = k.as_str();
            let bad = || format!("a spell's {k} is not of its kind");
            let f32_ = || float(v).map(|f| f as f32).ok_or_else(bad);
            match k {
                "id" => id = Some(number(v).ok_or_else(bad)?),
                "name" => r.name = Some(v.as_str().ok_or_else(bad)?.to_owned()),
                "description" => r.description = Some(v.as_str().ok_or_else(bad)?.to_owned()),
                "school" => r.school = Some(number(v).ok_or_else(bad)?),
                "icon" => r.icon = Some(number(v).ok_or_else(bad)?),
                "category" => r.category = Some(number(v).ok_or_else(bad)?),
                "bitfield" => r.bitfield = Some(number(v).ok_or_else(bad)?),
                "mana" => r.mana = Some(number(v).ok_or_else(bad)?),
                "range_constant" => r.range_constant = Some(f32_()?),
                "range_mod" => r.range_mod = Some(f32_()?),
                "power" => r.power = Some(number(v).ok_or_else(bad)?),
                "economy_mod" => r.economy_mod = Some(f32_()?),
                "formula_version" => r.formula_version = Some(number(v).ok_or_else(bad)?),
                "component_loss" => r.component_loss = Some(f32_()?),
                "duration" => r.duration = Some(float(v).ok_or_else(bad)?),
                "components" => {
                    r.components = Some(
                        v.as_array()
                            .and_then(|a| a.iter().map(number).collect())
                            .ok_or_else(bad)?,
                    );
                }
                "caster_effect" => r.caster_effect = Some(number(v).ok_or_else(bad)?),
                "target_effect" => r.target_effect = Some(number(v).ok_or_else(bad)?),
                "fizzle_effect" => r.fizzle_effect = Some(number(v).ok_or_else(bad)?),
                "recovery_interval" => r.recovery_interval = Some(float(v).ok_or_else(bad)?),
                "recovery_amount" => r.recovery_amount = Some(f32_()?),
                "display_order" => r.display_order = Some(number(v).ok_or_else(bad)?),
                "mana_mod" => r.mana_mod = Some(number(v).ok_or_else(bad)?),
                "prov" => {}
                _ => return Err(format!("a spell has no field {k:?}")),
            }
        }
        r.id = id.ok_or("a spell row names its spell by its number (id)")?;
        Ok(r)
    }

    /// The `[[spell]]` rows of a records file, in the order it writes them; its other rows are
    /// other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a spell row that does not read, said with its place among them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let Some(rows) = file.get("spell") else {
            return Ok(Vec::new());
        };
        let rows = rows
            .as_array()
            .ok_or("spell is a list of rows, [[spell]]")?;
        rows.iter()
            .enumerate()
            .map(|(n, r)| {
                r.as_table()
                    .ok_or_else(|| "a [[spell]] row is a table".to_owned())
                    .and_then(Self::from_toml)
                    .map_err(|e| format!("spell row {}: {e}", n + 1))
            })
            .collect()
    }

    /// Each field of [`FIELDS`] the row sets.
    #[must_use]
    pub fn fields(&self) -> Vec<&'static str> {
        let set = [
            self.name.is_some(),
            self.description.is_some(),
            self.school.is_some(),
            self.icon.is_some(),
            self.category.is_some(),
            self.bitfield.is_some(),
            self.mana.is_some(),
            self.range_constant.is_some(),
            self.range_mod.is_some(),
            self.power.is_some(),
            self.economy_mod.is_some(),
            self.formula_version.is_some(),
            self.component_loss.is_some(),
            self.duration.is_some(),
            self.components.is_some(),
            self.caster_effect.is_some(),
            self.target_effect.is_some(),
            self.fizzle_effect.is_some(),
            self.recovery_interval.is_some(),
            self.recovery_amount.is_some(),
            self.display_order.is_some(),
            self.mana_mod.is_some(),
        ];
        FIELDS
            .iter()
            .zip(set)
            .filter_map(|(f, s)| s.then_some(*f))
            .collect()
    }

    /// Whether the row applies over `table`: a spell it has, a duration only for one that runs
    /// out, and at most eight components.
    ///
    /// # Errors
    /// What does not apply, as a sentence.
    pub fn check(&self, table: &SpellTable) -> Result<(), String> {
        let Some(s) = table.spells.get(&self.id) else {
            return Err(format!(
                "the spell table has no spell {}; a spell is changed, not added",
                self.id
            ));
        };
        if self.duration.is_some() && s.duration.is_none() {
            return Err(format!(
                "spell {} does not run out: it has no duration",
                self.id
            ));
        }
        if self.components.as_ref().is_some_and(|c| c.len() > 8) {
            return Err("a spell has at most eight components".into());
        }
        Ok(())
    }
}

impl SpellTable {
    /// Set field `field` ([`FIELDS`]) of spell `row.id` to `row`'s; nothing for a spell the table
    /// lacks ([`SpellRow::check`] refuses it).
    pub fn set_spell_field(&mut self, field: &str, row: &SpellRow) {
        let Some(s) = self.spells.get_mut(&row.id) else {
            return;
        };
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
            "school" => s.school = row.school.unwrap_or(s.school),
            "icon" => s.icon = row.icon.unwrap_or(s.icon),
            "category" => s.category = row.category.unwrap_or(s.category),
            "bitfield" => s.bitfield = row.bitfield.unwrap_or(s.bitfield),
            "mana" => s.base_mana = row.mana.unwrap_or(s.base_mana),
            "range-constant" => {
                s.base_range_constant = row.range_constant.unwrap_or(s.base_range_constant);
            }
            "range-mod" => s.base_range_mod = row.range_mod.unwrap_or(s.base_range_mod),
            "power" => s.power = row.power.unwrap_or(s.power),
            "economy-mod" => s.spell_economy_mod = row.economy_mod.unwrap_or(s.spell_economy_mod),
            "formula-version" => {
                s.formula_version = row.formula_version.unwrap_or(s.formula_version)
            }
            "component-loss" => s.component_loss = row.component_loss.unwrap_or(s.component_loss),
            "duration" => {
                if let (Some(d), Some(v)) = (&mut s.duration, row.duration) {
                    d.0 = v;
                }
            }
            "components" => {
                if let Some(c) = &row.components {
                    s.comps.clone_from(c);
                }
            }
            "caster-effect" => s.caster_effect = row.caster_effect.unwrap_or(s.caster_effect),
            "target-effect" => s.target_effect = row.target_effect.unwrap_or(s.target_effect),
            "fizzle-effect" => s.fizzle_effect = row.fizzle_effect.unwrap_or(s.fizzle_effect),
            "recovery-interval" => {
                s.recovery_interval = row.recovery_interval.unwrap_or(s.recovery_interval);
            }
            "recovery-amount" => {
                s.recovery_amount = row.recovery_amount.unwrap_or(s.recovery_amount)
            }
            "display-order" => s.display_order = row.display_order.unwrap_or(s.display_order),
            "mana-mod" => s.mana_mod = row.mana_mod.unwrap_or(s.mana_mod),
            _ => {}
        }
    }

    /// Check and apply each of `rows` in order ([`SpellRow::check`], each field it sets).
    ///
    /// # Errors
    /// The first row that does not apply.
    pub fn apply_spell_rows(&mut self, rows: &[SpellRow]) -> Result<(), String> {
        for r in rows {
            r.check(self)?;
            for field in r.fields() {
                self.set_spell_field(field, r);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the spell rows a world builder and a server share)
    use super::*;
    use crate::tables::SpellBase;
    use dereth_primitives::DataId;

    fn table() -> SpellTable {
        let base = |name: &str, duration: Option<(f64, f32, f32)>| SpellBase {
            name: name.into(),
            description: String::new(),
            school: 4,
            icon: 0,
            category: 0,
            bitfield: 0,
            base_mana: 20,
            base_range_constant: 0.0,
            base_range_mod: 0.0,
            power: 1,
            spell_economy_mod: 1.0,
            formula_version: 1,
            component_loss: 0.0,
            meta_spell_type: if duration.is_some() { 1 } else { 2 },
            meta_spell_id: 0,
            duration,
            portal_lifetime: None,
            raw_comps: [0; 8],
            comp_key: 0,
            comps: vec![1, 2],
            caster_effect: 0,
            target_effect: 0,
            fizzle_effect: 0,
            recovery_interval: 0.0,
            recovery_amount: 0.0,
            display_order: 0,
            non_component_target_type: 0,
            mana_mod: 0,
        };
        SpellTable {
            id: DataId(SPELL_TABLE),
            spell_buckets: 32,
            spells: [
                (6, base("Heal Self I", None)),
                (2, base("Strength Self I", Some((1800.0, 0.0, 0.0)))),
            ]
            .into_iter()
            .collect(),
            spellset_bucket_index: 0,
            spellsets: std::collections::BTreeMap::new(),
            spellset_order: Vec::new(),
        }
    }

    #[test]
    fn rows_change_a_spells_fields_in_order() {
        let mut t = table();
        let rows = SpellRow::read_file(
            "[[spell]]\nid = 6\nname = \"Mend Self I\"\nmana = 10\ncomponents = [3, 4, 5]\n\n\
             [[spell]]\nid = 2\nduration = 3600\nrange_mod = 0.5\n\n[[skill]]\nid = 1\n",
        )
        .expect("rows");
        assert_eq!(rows.len(), 2, "the skill row is another table's");
        t.apply_spell_rows(&rows).expect("they apply");
        let heal = &t.spells[&6];
        assert_eq!(
            (heal.name.as_str(), heal.base_mana, heal.comps.as_slice()),
            ("Mend Self I", 10, &[3, 4, 5][..])
        );
        let strength = &t.spells[&2];
        assert_eq!(strength.duration, Some((3600.0, 0.0, 0.0)));
        assert!((strength.base_range_mod - 0.5).abs() < f32::EPSILON);
        assert_eq!(strength.base_mana, 20, "a field no row sets stands");
    }

    #[test]
    fn a_row_that_does_not_apply_is_refused_and_says_why() {
        for (text, said) in [
            (
                "[[spell]]\nid = 99\nmana = 1\n",
                "no spell 99; a spell is changed, not added",
            ),
            ("[[spell]]\nid = 6\nduration = 10\n", "does not run out"),
            (
                "[[spell]]\nid = 6\ncomponents = [1, 2, 3, 4, 5, 6, 7, 8, 9]\n",
                "at most eight",
            ),
        ] {
            let e = table()
                .apply_spell_rows(&SpellRow::read_file(text).expect(text))
                .expect_err(text);
            assert!(e.contains(said), "{e}");
        }
        for (text, said) in [
            ("[[spell]]\nid = 6\nmagic = 1\n", "no field \"magic\""),
            ("[[spell]]\nmana = 1\n", "by its number"),
            ("[[spell]]\nid = 6\nmana = \"x\"\n", "not of its kind"),
        ] {
            let e = SpellRow::read_file(text).expect_err(text);
            assert!(e.contains(said), "{e}");
        }
    }
}
