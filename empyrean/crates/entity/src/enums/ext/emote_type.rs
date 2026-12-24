// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Database/SQLFormatters/World/WeenieSQLWriter.cs
//! Not ACE's file: what an emote action's `stat` is a number of, by the action's type. ACE's emote
//! manager reads it so, and its SQL writer labels it so.

use super::EnumNames;
use crate::enums::*;

impl EmoteType {
    /// The enum an action of this type reads its `stat` as: a skill, or the properties of one
    /// type. `None` for an action that reads no `stat` as an enum's value.
    // ACE: WeenieSQLWriter.CreateSQLINSERTStatement (statLabel)
    #[must_use]
    pub fn stat_enum(self) -> Option<EnumNames> {
        Some(match self {
            EmoteType::AwardLevelProportionalSkillXP
            | EmoteType::AwardSkillPoints
            | EmoteType::AwardSkillXP
            | EmoteType::InqSkillStat
            | EmoteType::InqRawSkillStat
            | EmoteType::InqSkillTrained
            | EmoteType::InqSkillSpecialized
            | EmoteType::UntrainSkill => EnumNames::of::<Skill>(),
            EmoteType::DecrementIntStat
            | EmoteType::IncrementIntStat
            | EmoteType::InqIntStat
            | EmoteType::SetIntStat => EnumNames::of::<PropertyInt>(),
            EmoteType::InqAttributeStat | EmoteType::InqRawAttributeStat => {
                EnumNames::of::<PropertyAttribute>()
            }
            EmoteType::InqBoolStat | EmoteType::SetBoolStat => EnumNames::of::<PropertyBool>(),
            EmoteType::InqFloatStat | EmoteType::SetFloatStat => EnumNames::of::<PropertyFloat>(),
            EmoteType::InqInt64Stat | EmoteType::SetInt64Stat => EnumNames::of::<PropertyInt64>(),
            EmoteType::InqSecondaryAttributeStat | EmoteType::InqRawSecondaryAttributeStat => {
                EnumNames::of::<PropertyAttribute2nd>()
            }
            EmoteType::InqStringStat => EnumNames::of::<PropertyString>(),
            _ => return None,
        })
    }
}
