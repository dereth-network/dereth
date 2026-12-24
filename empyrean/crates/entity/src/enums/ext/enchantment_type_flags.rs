// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Database/SQLFormatters/World/SpellSQLWriter.cs
//! Not ACE's file: what an enchantment's key is a number of, by the kind of stat it changes. ACE's
//! enchantment manager reads it so, and its SQL writer labels it so.

use super::EnumNames;
use crate::enums::*;

impl EnchantmentTypeFlags {
    /// Each kind of stat an enchantment changes one of, with the enum its key is read as: the
    /// first whose bit the enchantment has.
    // ACE: SpellSQLWriter.CreateSQLINSERTStatement (stat_Mod_Key)
    pub const STAT_KEYS: [(Self, EnumNames); 5] = [
        (Self::Skill, EnumNames::of::<Skill>()),
        (Self::Attribute, EnumNames::of::<PropertyAttribute>()),
        (Self::SecondAtt, EnumNames::of::<PropertyAttribute2nd>()),
        (Self::Int, EnumNames::of::<PropertyInt>()),
        (Self::Float, EnumNames::of::<PropertyFloat>()),
    ];
}
