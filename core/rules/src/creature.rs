//! What a creature's vitals and skills come to when a server makes it of its row: with what its
//! attributes add; and how a spell it knows is written.
//!
//! A row holds a creature's own part of a number. The files' tables say what the attributes add to
//! it ([`SkillFormula`](dereth_assets::tables::SkillFormula)), and they say it differently from era
//! to era.

use dereth_assets::tables::{SkillBase, SkillFormula};

use crate::attributes::skill_formula_calculate;

/// What the attributes add by `formula`, as the client works it out for a character
/// ([`skill_formula_calculate`]). `attribute` gives an attribute by its number.
#[must_use]
pub fn attribute_share(formula: &SkillFormula, attribute: impl Fn(u32) -> u32) -> u32 {
    let of = |n: u32| if n == 0 { 0 } else { attribute(n) };
    skill_formula_calculate(formula, of(formula.attr1), of(formula.attr2)).unwrap_or(0)
}

/// Whether the attributes add to `skill` in a creature that has it at `training` (1 untrained,
/// 2 trained, 3 specialized): as in a character, from the training the skill asks for on.
#[must_use]
pub fn is_usable(skill: &SkillBase, training: u32) -> bool {
    training >= skill.min_level
}

/// The likelihood, 0 to 1, that a page of a spell book is written with: what it has over 2.
/// Anything below 2 is no likelihood but the start of an older form of the page.
#[must_use]
pub fn casting_likelihood(written: f64) -> Option<f64> {
    (written >= 2.0).then_some(written - 2.0)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a server's arithmetic, as a world builder shows it before it is served)

    use super::*;

    fn formula(x: u32, z: u32, attr1: u32, attr2: u32) -> SkillFormula {
        SkillFormula {
            w: 0,
            x,
            y: u32::from(attr2 != 0),
            z,
            attr1,
            attr2,
        }
    }

    /// Attribute 1 is 10, attribute 2 is 55, attribute 3 is 30.
    fn attribute(n: u32) -> u32 {
        [0, 10, 55, 30].get(n as usize).copied().unwrap_or(0)
    }

    #[test]
    fn attributes_add_their_share_rounded_half_up() {
        assert_eq!(attribute_share(&formula(1, 2, 2, 0), attribute), 28);
        assert_eq!(attribute_share(&formula(1, 1, 2, 0), attribute), 55);
        assert_eq!(attribute_share(&formula(1, 3, 1, 3), attribute), 13);
        // One attribute twice, as Dual Wield has it.
        assert_eq!(attribute_share(&formula(1, 3, 3, 3), attribute), 20);
        // Switched off, whatever attribute it names.
        assert_eq!(attribute_share(&formula(0, 1, 2, 0), attribute), 0);
    }

    #[test]
    fn a_likelihood_is_what_a_page_has_over_two() {
        assert!((casting_likelihood(2.05).expect("the form there is now") - 0.05).abs() < 1e-9);
        assert_eq!(casting_likelihood(2.0), Some(0.0));
        assert_eq!(casting_likelihood(1.06), None);
        assert_eq!(casting_likelihood(0.0), None);
    }
}
