// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Entity/Enum/Properties/PropertyDataId.cs

use super::EnumNames;
use crate::enums::*;

impl PropertyDataId {
    /// The enum this property's values are of, as ACE names them for display.
    // ACE: PropertyDataIdExtensions.GetValueEnumName
    #[must_use]
    pub fn value_enum(self) -> Option<EnumNames> {
        Some(match self {
            PropertyDataId::ActivationAnimation
            | PropertyDataId::InitMotion
            | PropertyDataId::UseTargetAnimation
            | PropertyDataId::UseTargetFailureAnimation
            | PropertyDataId::UseTargetSuccessAnimation
            | PropertyDataId::UseUserAnimation => EnumNames::of::<MotionCommand>(),
            PropertyDataId::PhysicsScript | PropertyDataId::RestrictionEffect => {
                EnumNames::of::<PlayScript>()
            }
            PropertyDataId::ActivationSound | PropertyDataId::UseSound => EnumNames::of::<Sound>(),
            PropertyDataId::Spell
            | PropertyDataId::DeathSpell
            | PropertyDataId::ProcSpell
            | PropertyDataId::RedSurgeSpell
            | PropertyDataId::BlueSurgeSpell
            | PropertyDataId::YellowSurgeSpell => EnumNames::of::<SpellId>(),
            PropertyDataId::ItemSkillLimit | PropertyDataId::ItemSpecializedOnly => {
                EnumNames::of::<Skill>()
            }
            PropertyDataId::PCAPRecordedParentLocation => EnumNames::of::<ParentLocation>(),
            PropertyDataId::PCAPRecordedDefaultScript => EnumNames::of::<MotionCommand>(),
            // The treasure types too: ACE's source has `// todo` for them.
            _ => return None,
        })
    }

    /// The name of `value` in the enum this property holds, for display.
    // ACE: PropertyDataIdExtensions.GetValueEnumName
    pub fn get_value_enum_name(self, value: u32) -> Option<String> {
        // `System.Enum.GetName(typeof(E), value)` with ACE's `uint` argument.
        self.value_enum()?.name(i64::from(value)).map(str::to_owned)
    }

    // ACE: PropertyDataIdExtensions.IsHexData
    pub fn is_hex_data(self) -> bool {
        match self {
            PropertyDataId::AccountHouseId
            | PropertyDataId::AlternateCurrency
            | PropertyDataId::AugmentationCreateItem
            | PropertyDataId::AugmentationEffect
            | PropertyDataId::BlueSurgeSpell
            | PropertyDataId::DeathSpell
            | PropertyDataId::DeathTreasureType
            | PropertyDataId::HouseId
            | PropertyDataId::ItemSkillLimit
            | PropertyDataId::ItemSpecializedOnly
            | PropertyDataId::InventoryTreasureType
            | PropertyDataId::LastPortal
            | PropertyDataId::LinkedPortalOne
            | PropertyDataId::LinkedPortalTwo
            | PropertyDataId::OlthoiDeathTreasureType
            | PropertyDataId::OriginalPortal
            | PropertyDataId::PhysicsScript
            | PropertyDataId::ProcSpell
            | PropertyDataId::RedSurgeSpell
            | PropertyDataId::RestrictionEffect
            | PropertyDataId::ShopTreasureType
            | PropertyDataId::Spell
            | PropertyDataId::SpellComponent
            | PropertyDataId::UseCreateItem
            | PropertyDataId::UseSound
            | PropertyDataId::VendorsClassId
            | PropertyDataId::WieldedTreasureType
            | PropertyDataId::YellowSurgeSpell => false,

            x if x >= PropertyDataId::PCAPRecordedWeenieHeader => false,

            _ => true,
        }
    }
}
