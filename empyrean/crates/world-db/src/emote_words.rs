//! What a person calls the parts of what someone does and says: when it is, and what is done then.
//! *Them* is whoever it happens with, *it* the one that does it. A test goes on with the part
//! called yes or no.

use empyrean_entity::enums::{EmoteCategory, EmoteType};

/// When it is done.
const WHEN: &[(EmoteCategory, &str)] = &[
    (EmoteCategory::Refuse, "Refuses an item"),
    (EmoteCategory::Vendor, "Keeps shop"),
    (EmoteCategory::Death, "Dies"),
    (EmoteCategory::Portal, "Is gone through"),
    (EmoteCategory::HeartBeat, "Now and then"),
    (EmoteCategory::Give, "Is given an item"),
    (EmoteCategory::Use, "Is used"),
    (EmoteCategory::Activation, "Is activated"),
    (EmoteCategory::Generation, "Appears"),
    (EmoteCategory::PickUp, "Is picked up"),
    (EmoteCategory::Drop, "Is dropped"),
    (EmoteCategory::QuestSuccess, "Quest yes"),
    (EmoteCategory::QuestFailure, "Quest no"),
    (EmoteCategory::Taunt, "Has attacked"),
    (EmoteCategory::WoundedTaunt, "Is wounded"),
    (EmoteCategory::KillTaunt, "Kills someone"),
    (EmoteCategory::NewEnemy, "Sees a new enemy"),
    (EmoteCategory::Scream, "Notices someone"),
    (EmoteCategory::Homesick, "Is too far from home"),
    (EmoteCategory::ReceiveCritical, "Takes a critical hit"),
    (EmoteCategory::ResistSpell, "Resists a spell"),
    (EmoteCategory::TestSuccess, "Test yes"),
    (EmoteCategory::TestFailure, "Test no"),
    (EmoteCategory::HearChat, "Hears someone say"),
    (EmoteCategory::Wield, "Is wielded"),
    (EmoteCategory::UnWield, "Is put away"),
    (EmoteCategory::EventSuccess, "Event yes"),
    (EmoteCategory::EventFailure, "Event no"),
    (EmoteCategory::TestNoQuality, "Test of what is not there"),
    (EmoteCategory::QuestNoFellow, "Quest without a fellowship"),
    (EmoteCategory::TestNoFellow, "Test without a fellowship"),
    (EmoteCategory::GotoSet, "Part to go on with"),
    (EmoteCategory::NumFellowsSuccess, "Number of fellows yes"),
    (EmoteCategory::NumFellowsFailure, "Number of fellows no"),
    (
        EmoteCategory::NumCharacterTitlesSuccess,
        "Number of titles yes",
    ),
    (
        EmoteCategory::NumCharacterTitlesFailure,
        "Number of titles no",
    ),
    (EmoteCategory::ReceiveLocalSignal, "Hears a signal"),
    (EmoteCategory::ReceiveTalkDirect, "Is told"),
];

/// What is done. Of what the server does nothing for, it says so.
const DOES: &[(EmoteType, &str)] = &[
    (EmoteType::Act, "Acting text"),
    (EmoteType::AwardXP, "Give experience"),
    (EmoteType::Give, "Give an item"),
    (EmoteType::MoveHome, "Go home"),
    (EmoteType::Motion, "Motion"),
    (EmoteType::Move, "Walk a way from home"),
    (EmoteType::PhysScript, "Show an effect"),
    (EmoteType::Say, "Say"),
    (EmoteType::Sound, "Make a sound"),
    (EmoteType::Tell, "Tell them"),
    (EmoteType::Turn, "Turn"),
    (EmoteType::TurnToTarget, "Turn to them"),
    (EmoteType::TextDirect, "Show them text"),
    (EmoteType::CastSpell, "Cast a spell"),
    (EmoteType::Activate, "Activate what it is linked to"),
    (EmoteType::WorldBroadcast, "Show the whole world text"),
    (EmoteType::LocalBroadcast, "Show all around text"),
    (EmoteType::DirectBroadcast, "Show them a message"),
    (EmoteType::CastSpellInstant, "Cast a spell at once"),
    (EmoteType::UpdateQuest, "Note a quest if it is time"),
    (EmoteType::InqQuest, "Ask for a quest done lately"),
    (EmoteType::StampQuest, "Note a quest"),
    (EmoteType::StartEvent, "Start an event"),
    (EmoteType::StopEvent, "Stop an event"),
    (EmoteType::BLog, "Write in the log"),
    (EmoteType::AdminSpam, "Tell the admins"),
    (EmoteType::TeachSpell, "Teach a spell"),
    (EmoteType::AwardSkillXP, "Give experience in a skill"),
    (EmoteType::AwardSkillPoints, "Give ranks in a skill"),
    (EmoteType::InqQuestSolves, "Ask how often a quest was done"),
    (EmoteType::EraseQuest, "Forget a quest"),
    (EmoteType::DecrementQuest, "Count a quest down"),
    (EmoteType::IncrementQuest, "Count a quest up"),
    (EmoteType::AddCharacterTitle, "Give a title"),
    (EmoteType::InqBoolStat, "Ask for a yes or no"),
    (EmoteType::InqIntStat, "Ask for a number"),
    (EmoteType::InqFloatStat, "Ask for a fraction"),
    (EmoteType::InqStringStat, "Ask for a text"),
    (EmoteType::InqAttributeStat, "Ask for an attribute"),
    (
        EmoteType::InqRawAttributeStat,
        "Ask for an attribute without spells",
    ),
    (EmoteType::InqSecondaryAttributeStat, "Ask for a vital"),
    (
        EmoteType::InqRawSecondaryAttributeStat,
        "Ask for a vital without spells",
    ),
    (EmoteType::InqSkillStat, "Ask for a skill"),
    (EmoteType::InqRawSkillStat, "Ask for a skill without spells"),
    (EmoteType::InqSkillTrained, "Ask if a skill is trained"),
    (
        EmoteType::InqSkillSpecialized,
        "Ask if a skill is specialized",
    ),
    (EmoteType::AwardTrainingCredits, "Give skill credits"),
    (EmoteType::InflictVitaePenalty, "Give a vitae penalty"),
    (
        EmoteType::AwardLevelProportionalXP,
        "Give experience by level",
    ),
    (
        EmoteType::AwardLevelProportionalSkillXP,
        "Give experience in a skill by level",
    ),
    (EmoteType::InqEvent, "Ask if an event is on"),
    (EmoteType::ForceMotion, "Have them make a motion"),
    (EmoteType::SetIntStat, "Set a number"),
    (EmoteType::IncrementIntStat, "Raise a number"),
    (EmoteType::DecrementIntStat, "Lower a number"),
    (EmoteType::CreateTreasure, "Give random loot"),
    (EmoteType::ResetHomePosition, "Make this place its home"),
    (
        EmoteType::InqFellowQuest,
        "Ask for a quest of the fellowship",
    ),
    (EmoteType::InqFellowNum, "Ask how many fellows there are"),
    (
        EmoteType::UpdateFellowQuest,
        "Note a quest of the fellowship if it is time",
    ),
    (
        EmoteType::StampFellowQuest,
        "Note a quest of the fellowship",
    ),
    (EmoteType::AwardNoShareXP, "Give experience to them alone"),
    (
        EmoteType::SetSanctuaryPosition,
        "Set where they come back to life",
    ),
    (EmoteType::TellFellow, "Tell the fellowship"),
    (EmoteType::FellowBroadcast, "Show the fellowship a message"),
    (EmoteType::LockFellow, "Lock the fellowship"),
    (EmoteType::Goto, "Go on with a part"),
    (EmoteType::PopUp, "Show them a window"),
    (EmoteType::SetBoolStat, "Set a yes or no"),
    (
        EmoteType::SetQuestCompletions,
        "Set how often a quest was done",
    ),
    (
        EmoteType::InqNumCharacterTitles,
        "Ask how many titles they have",
    ),
    (EmoteType::Generate, "Bring forth what it generates"),
    (EmoteType::PetCastSpellOnOwner, "Cast a spell on its owner"),
    (EmoteType::TakeItems, "Take items"),
    (EmoteType::InqYesNo, "Ask them yes or no"),
    (EmoteType::InqOwnsItems, "Ask if they have items"),
    (EmoteType::DeleteSelf, "Vanish"),
    (EmoteType::KillSelf, "Die"),
    (
        EmoteType::UpdateMyQuest,
        "Note a quest of its own if it is time",
    ),
    (
        EmoteType::InqMyQuest,
        "Ask for a quest of its own done lately",
    ),
    (EmoteType::StampMyQuest, "Note a quest of its own"),
    (
        EmoteType::InqMyQuestSolves,
        "Ask how often a quest of its own was done",
    ),
    (EmoteType::EraseMyQuest, "Forget a quest of its own"),
    (EmoteType::DecrementMyQuest, "Count a quest of its own down"),
    (EmoteType::IncrementMyQuest, "Count a quest of its own up"),
    (
        EmoteType::SetMyQuestCompletions,
        "Set how often a quest of its own was done",
    ),
    (EmoteType::MoveToPos, "Walk to a place"),
    (EmoteType::LocalSignal, "Send a signal"),
    (EmoteType::InqPackSpace, "Ask for room in their pack"),
    (EmoteType::RemoveVitaePenalty, "Take the vitae penalty away"),
    (EmoteType::SetEyeTexture, "Set their eyes with no effect"),
    (
        EmoteType::SetEyePalette,
        "Set the color of their eyes with no effect",
    ),
    (EmoteType::SetNoseTexture, "Set their nose with no effect"),
    (
        EmoteType::SetNosePalette,
        "Set the color of their nose with no effect",
    ),
    (EmoteType::SetMouthTexture, "Set their mouth with no effect"),
    (
        EmoteType::SetMouthPalette,
        "Set the color of their mouth with no effect",
    ),
    (EmoteType::SetHeadObject, "Set their hair with no effect"),
    (
        EmoteType::SetHeadPalette,
        "Set the color of their hair with no effect",
    ),
    (EmoteType::TeleportTarget, "Teleport them"),
    (EmoteType::TeleportSelf, "Teleport itself with no effect"),
    (EmoteType::StartBarber, "Open the barber window"),
    (EmoteType::InqQuestBitsOn, "Ask if bits of a quest are on"),
    (EmoteType::InqQuestBitsOff, "Ask if bits of a quest are off"),
    (
        EmoteType::InqMyQuestBitsOn,
        "Ask if bits of a quest of its own are on",
    ),
    (
        EmoteType::InqMyQuestBitsOff,
        "Ask if bits of a quest of its own are off",
    ),
    (EmoteType::SetQuestBitsOn, "Turn bits of a quest on"),
    (EmoteType::SetQuestBitsOff, "Turn bits of a quest off"),
    (
        EmoteType::SetMyQuestBitsOn,
        "Turn bits of a quest of its own on",
    ),
    (
        EmoteType::SetMyQuestBitsOff,
        "Turn bits of a quest of its own off",
    ),
    (EmoteType::UntrainSkill, "Untrain a skill"),
    (
        EmoteType::SetAltRacialSkills,
        "Set the other skills of their heritage with no effect",
    ),
    (EmoteType::SpendLuminance, "Take luminance"),
    (EmoteType::AwardLuminance, "Give luminance"),
    (EmoteType::InqInt64Stat, "Ask for a large number"),
    (EmoteType::SetInt64Stat, "Set a large number"),
    (EmoteType::OpenMe, "Open"),
    (EmoteType::CloseMe, "Close"),
    (EmoteType::SetFloatStat, "Set a fraction"),
    (EmoteType::AddContract, "Give a contract"),
    (EmoteType::RemoveContract, "Take a contract"),
    (
        EmoteType::InqContractsFull,
        "Ask if their contracts are full",
    ),
    (EmoteType::Enlightenment, "Enlighten them"),
];

/// What `of` is called, when it is one that is for people.
#[must_use]
pub fn when(of: EmoteCategory) -> Option<String> {
    let word = WHEN.iter().find(|w| w.0 == of);
    word.map(|w| w.1.to_owned())
}

/// What `of` is called, when it is one that is for people.
#[must_use]
pub fn does(of: EmoteType) -> Option<String> {
    let word = DOES.iter().find(|w| w.0 == of);
    word.map(|w| w.1.to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use empyrean_entity::enums::AceEnum;

    use super::*;

    /// Each value of `E` but the invalid one has a word of its own, which can be typed in a line
    /// among others.
    fn each_has_its_own<E: AceEnum + PartialEq>(word: fn(E) -> Option<String>, invalid: E) {
        let mut seen = BTreeSet::new();
        for (value, name) in E::MEMBERS.iter().zip(E::MEMBER_NAMES) {
            let word = word(*value);
            assert_eq!(word.is_none(), *value == invalid, "{name}");
            let Some(word) = word else { continue };
            let plain = |c: char| c.is_ascii_alphabetic() || c == ' ';
            assert!(word.chars().all(plain), "{name}: {word}");
            assert!(
                seen.insert(word.to_lowercase()),
                "{name}: {word} is there twice"
            );
        }
    }

    #[test]
    fn every_emote_has_a_word_of_its_own() {
        each_has_its_own(when, EmoteCategory::Invalid);
        each_has_its_own(does, EmoteType::Invalid);
    }
}
