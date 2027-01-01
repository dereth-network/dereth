//! What a creature comes to in the game: its vitals and skills with what its attributes add by the
//! world's own tables.

use dereth_assets::tables::{Attribute2ndTable, SkillFormula, SkillTable};
use dereth_rules::creature::{attribute_share, is_usable};
use lyceum_foundry::content::SqlDoc;

use super::collections::{self, TableRow, ATTRIBUTES};
use super::EditorApp;

/// The tables of the files that say what attributes add.
const VITAL_FORMULAS: u32 = 0x0E00_0003;
const SKILL_FORMULAS: u32 = 0x0E00_0004;

/// A creature's attributes, with the tables that say what they add.
#[derive(Debug, Default)]
pub struct Sums {
    /// Each by its number, with the levels it is raised by.
    attributes: Vec<(u32, u32)>,
    vitals: Option<Attribute2ndTable>,
    skills: Option<SkillTable>,
}

/// A number of a row: what it is before its attributes add anything, and with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sum {
    /// The levels it is raised by, besides the one it starts at.
    pub raised: i64,
    pub share: i64,
    pub total: i64,
}

impl Sum {
    fn of(row: Option<&TableRow>, raised: &str, share: u32) -> Self {
        let raised = row.map_or(0, |r| whole(r, raised));
        let start = row.map_or(0, |r| whole(r, "init_Level"));
        let share = i64::from(share);
        Self {
            raised,
            share,
            total: start.saturating_add(raised).saturating_add(share),
        }
    }

    /// What it starts at when it comes to `total`; `None` when what is added is more already.
    #[must_use]
    pub fn start(&self, total: i64) -> Option<i64> {
        let start = total.checked_sub(self.added())?;
        (start >= 0).then_some(start)
    }

    /// What is added to what it starts at.
    #[must_use]
    pub fn added(&self) -> i64 {
        self.raised.saturating_add(self.share)
    }

    /// It as Definition says it: the total, and what of it is its own where that is less.
    #[must_use]
    pub fn words(&self, t: &crate::text::Table) -> String {
        if self.share == 0 {
            return self.total.to_string();
        }
        let own = self.total - self.share;
        t.fill(
            "collections.total_words",
            &[("total", &self.total), ("own", &own)],
        )
    }
}

fn whole(row: &TableRow, column: &str) -> i64 {
    #[allow(clippy::cast_possible_truncation)] // a level
    let n = row.number(column).unwrap_or(0.0) as i64;
    n
}

impl Sums {
    /// Of the creature `doc`, by these tables.
    #[must_use]
    pub fn of(doc: &SqlDoc, vitals: Option<Attribute2ndTable>, skills: Option<SkillTable>) -> Self {
        let level = |r: &TableRow| {
            let level = whole(r, "init_Level").saturating_add(whole(r, "level_From_C_P"));
            Some((
                u32::try_from(whole(r, "type")).ok()?,
                u32::try_from(level).ok()?,
            ))
        };
        let attributes = collections::rows_of(doc, ATTRIBUTES);
        Self {
            attributes: attributes.iter().filter_map(level).collect(),
            vitals,
            skills,
        }
    }

    fn share(&self, formula: &SkillFormula) -> u32 {
        attribute_share(formula, |n| {
            let has = self.attributes.iter().find(|(ty, _)| *ty == n);
            has.map_or(0, |(_, level)| *level)
        })
    }

    /// The most of the vital `ty`, whose row is `row`; `None` when no table says what is added.
    #[must_use]
    pub fn vital(&self, ty: u32, row: Option<&TableRow>) -> Option<Sum> {
        let table = self.vitals.as_ref()?;
        let formula = match ty {
            1 => &table.health,
            3 => &table.stamina,
            5 => &table.mana,
            _ => return None,
        };
        Some(Sum::of(row, "level_From_C_P", self.share(formula)))
    }

    /// The level of the skill `ty`, whose row is `row`; `None` when no table has the skill.
    #[must_use]
    pub fn skill(&self, ty: u32, row: &TableRow) -> Option<Sum> {
        let skill = self.skills.as_ref()?.skills.get(&ty)?;
        let training = u32::try_from(whole(row, "s_a_c")).unwrap_or(0);
        let share = match is_usable(skill, training) {
            true => self.share(&skill.formula),
            false => 0,
        };
        Some(Sum::of(Some(row), "level_From_P_P", share))
    }
}

impl EditorApp {
    /// What the creature `doc` comes to by the world's tables, its unsaved changes in.
    pub(super) fn sums(&self, doc: &SqlDoc) -> Sums {
        Sums::of(
            doc,
            self.table_now(VITAL_FORMULAS),
            self.table_now(SKILL_FORMULAS),
        )
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the editor says a creature comes to)

    use std::collections::BTreeMap;

    use dereth_assets::tables::SkillBase;
    use dereth_primitives::DataId;

    use super::collections::{vital_words, SKILLS, VITALS};
    use super::*;

    /// Endurance 101, raised by 10 levels, and self 60.
    const CREATURE: &str = "INSERT INTO `weenie_properties_attribute` (`object_Id`, `type`, `init_Level`, `level_From_C_P`, `c_P_Spent`)
VALUES (7, 2, 91, 10, 0)
     , (7, 6, 60, 0, 0);
INSERT INTO `weenie_properties_attribute_2nd` (`object_Id`, `type`, `init_Level`, `level_From_C_P`, `c_P_Spent`, `current_Level`)
VALUES (7, 1, 50, 5, 0, 106)
     , (7, 5, 0, 0, 0, 60);
INSERT INTO `weenie_properties_skill` (`object_Id`, `type`, `level_From_P_P`, `s_a_c`, `p_p`, `init_Level`, `resistance_At_Last_Check`, `last_Used_Time`)
VALUES (7, 15, 0, 3, 0, 40, 0, 0)
     , (7, 31, 0, 1, 0, 12, 0, 0)
     , (7, 99, 0, 3, 0, 8, 0, 0);
";

    fn by(attr1: u32, z: u32) -> SkillFormula {
        SkillFormula {
            w: 0,
            x: 1,
            y: 0,
            z,
            attr1,
            attr2: 0,
        }
    }

    fn sums(doc: &SqlDoc) -> Sums {
        let skill = |min_level, formula| SkillBase {
            description: String::new(),
            name: String::new(),
            icon: 0,
            trained_cost: 0,
            specialized_cost: 0,
            category: 1,
            chargen_use: 1,
            min_level,
            formula,
            upper_bound: 1.0,
            lower_bound: 0.0,
            learn_mod: 1.0,
        };
        let vitals = Attribute2ndTable {
            id: DataId(VITAL_FORMULAS),
            health: by(2, 2),
            stamina: by(2, 1),
            mana: by(6, 1),
        };
        let skills = SkillTable {
            id: DataId(SKILL_FORMULAS),
            buckets: 32,
            skills: BTreeMap::from([(15, skill(1, by(6, 7))), (31, skill(2, by(6, 4)))]),
            order: Vec::new(),
        };
        Sums::of(doc, Some(vitals), Some(skills))
    }

    #[test]
    fn a_vital_comes_to_its_start_its_levels_and_what_the_attributes_add() {
        let doc = SqlDoc::parse(CREATURE);
        let (sums, rows) = (sums(&doc), collections::rows_of(&doc, VITALS));
        let health = sums.vital(1, Some(&rows[0])).expect("the table has it");
        assert_eq!((health.raised, health.share, health.total), (5, 51, 106));
        // Typed, the total says what it starts at; what is added already is the least it can be.
        assert_eq!(health.start(200), Some(144));
        assert_eq!(health.start(56), Some(0));
        assert_eq!(health.start(55), None);
        // One it has no row for has what the attributes add.
        assert_eq!(sums.vital(3, None).map(|s| s.total), Some(101));

        let t = crate::text::Text::built_in().table();
        let names =
            ["vital_health", "vital_mana"].map(|k| t.get(&format!("fields.{k}")).to_owned());
        let [health, mana] = names;
        assert_eq!(
            vital_words(&doc, &sums, &t),
            format!("{health} 106 (55 its own), {mana} 60 (0 its own)")
        );
        // Without the tables, only what the rows say.
        assert_eq!(
            vital_words(&doc, &Sums::default(), &t),
            format!("{health} 50, {mana} 0")
        );
    }

    #[test]
    fn attributes_add_to_a_skill_that_is_trained_or_that_anybody_can_use() {
        let doc = SqlDoc::parse(CREATURE);
        let (sums, rows) = (sums(&doc), collections::rows_of(&doc, SKILLS));
        let total = |ty, i: usize| sums.skill(ty, &rows[i]).map(|s| s.total);
        assert_eq!(total(15, 0), Some(49));
        assert_eq!(total(31, 1), Some(12));
        // One that the world's files don't have.
        assert_eq!(total(99, 2), None);
    }
}
