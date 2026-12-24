//! Behaviour: none (how the data files number their scripts and sounds, told from their tables)
//! Fixture: the end-of-retail dats and the February 2005 set.

use dereth_dat::testing::{open_classic_store_or_fail, open_store_or_fail};
use dereth_world_data::effect_numbering::EffectNumbering;

#[test]
fn each_retail_set_is_told_by_its_own_human_tables() {
    assert_eq!(
        EffectNumbering::of_store(&open_store_or_fail()),
        EffectNumbering::LATER
    );
    assert_eq!(
        EffectNumbering::of_store(&open_classic_store_or_fail()),
        EffectNumbering::EARLIER
    );
}
