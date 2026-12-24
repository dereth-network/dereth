// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Entity/Enum/Properties/PropertyInt.cs

use super::EnumNames;
use crate::enums::*;

impl PropertyInt {
    /// The enum this property's values are of, as ACE names them for display.
    // ACE: PropertyIntExtensions.GetValueEnumName
    #[must_use]
    pub fn value_enum(self) -> Option<EnumNames> {
        Some(match self {
            PropertyInt::ActivationResponse => EnumNames::of::<ActivationResponse>(),
            PropertyInt::AetheriaBitfield => EnumNames::of::<AetheriaBitfield>(),
            PropertyInt::AttackHeight => EnumNames::of::<AttackHeight>(),
            PropertyInt::AttackType => EnumNames::of::<AttackType>(),
            PropertyInt::Attuned => EnumNames::of::<AttunedStatus>(),
            PropertyInt::AmmoType => EnumNames::of::<AmmoType>(),
            PropertyInt::Bonded => EnumNames::of::<BondedStatus>(),
            PropertyInt::ChannelsActive | PropertyInt::ChannelsAllowed => {
                EnumNames::of::<Channel>()
            }
            PropertyInt::CombatMode => EnumNames::of::<CombatMode>(),
            PropertyInt::DefaultCombatStyle | PropertyInt::AiAllowedCombatStyle => {
                EnumNames::of::<CombatStyle>()
            }
            PropertyInt::CombatUse => EnumNames::of::<CombatUse>(),
            PropertyInt::ClothingPriority => EnumNames::of::<CoverageMask>(),
            PropertyInt::CreatureType
            | PropertyInt::SlayerCreatureType
            | PropertyInt::FoeType
            | PropertyInt::FriendType => EnumNames::of::<CreatureType>(),
            PropertyInt::DamageType | PropertyInt::ResistanceModifierType => {
                EnumNames::of::<DamageType>()
            }
            PropertyInt::CurrentWieldedLocation | PropertyInt::ValidLocations => {
                EnumNames::of::<EquipMask>()
            }
            PropertyInt::EquipmentSetId => EnumNames::of::<EquipmentSet>(),
            PropertyInt::Gender => EnumNames::of::<Gender>(),
            PropertyInt::GeneratorDestructionType | PropertyInt::GeneratorEndDestructionType => {
                EnumNames::of::<GeneratorDestruct>()
            }
            PropertyInt::GeneratorTimeType => EnumNames::of::<GeneratorTimeType>(),
            PropertyInt::GeneratorType => EnumNames::of::<GeneratorType>(),
            PropertyInt::HeritageGroup | PropertyInt::HeritageSpecificArmor => {
                EnumNames::of::<HeritageGroup>()
            }
            PropertyInt::HookType => EnumNames::of::<HookType>(),
            PropertyInt::HouseType => EnumNames::of::<HouseType>(),
            PropertyInt::ImbuedEffect
            | PropertyInt::ImbuedEffect2
            | PropertyInt::ImbuedEffect3
            | PropertyInt::ImbuedEffect4
            | PropertyInt::ImbuedEffect5 => EnumNames::of::<ImbuedEffectType>(),
            PropertyInt::HookItemType
            | PropertyInt::ItemType
            | PropertyInt::MerchandiseItemTypes
            | PropertyInt::TargetType => EnumNames::of::<ItemType>(),
            PropertyInt::ItemXpStyle => EnumNames::of::<ItemXpStyle>(),
            PropertyInt::MaterialType => EnumNames::of::<MaterialType>(),
            PropertyInt::PaletteTemplate => EnumNames::of::<PaletteTemplate>(),
            PropertyInt::PhysicsState => EnumNames::of::<PhysicsState>(),
            PropertyInt::HookPlacement
            | PropertyInt::Placement
            | PropertyInt::PCAPRecordedPlacement => EnumNames::of::<Placement>(),
            PropertyInt::PortalBitmask => EnumNames::of::<PortalBitmask>(),
            PropertyInt::PlayerKillerStatus => EnumNames::of::<PlayerKillerStatus>(),
            PropertyInt::BoosterEnum => EnumNames::of::<PropertyAttribute2nd>(),
            PropertyInt::ShowableOnRadar => EnumNames::of::<RadarBehavior>(),
            PropertyInt::RadarBlipColor => EnumNames::of::<RadarColor>(),
            PropertyInt::WeaponSkill
            | PropertyInt::WieldSkillType
            | PropertyInt::WieldSkillType2
            | PropertyInt::WieldSkillType3
            | PropertyInt::WieldSkillType4
            | PropertyInt::AppraisalItemSkill => EnumNames::of::<Skill>(),
            PropertyInt::AccountRequirements => EnumNames::of::<SubscriptionStatus>(),
            PropertyInt::SummoningMastery => EnumNames::of::<SummoningMastery>(),
            PropertyInt::UiEffects => EnumNames::of::<UiEffects>(),
            PropertyInt::ItemUseable => EnumNames::of::<Usable>(),
            PropertyInt::WeaponType => EnumNames::of::<WeaponType>(),
            PropertyInt::WieldRequirements
            | PropertyInt::WieldRequirements2
            | PropertyInt::WieldRequirements3
            | PropertyInt::WieldRequirements4 => EnumNames::of::<WieldRequirement>(),
            PropertyInt::ArmorType => EnumNames::of::<ArmorType>(),
            PropertyInt::ParentLocation => EnumNames::of::<ParentLocation>(),
            PropertyInt::PlacementPosition => EnumNames::of::<Placement>(),
            PropertyInt::HouseStatus => EnumNames::of::<HouseStatus>(),
            PropertyInt::UseCreatesContractId => EnumNames::of::<ContractId>(),
            PropertyInt::Faction1Bits
            | PropertyInt::Faction2Bits
            | PropertyInt::Faction3Bits
            | PropertyInt::Hatred1Bits
            | PropertyInt::Hatred2Bits
            | PropertyInt::Hatred3Bits => EnumNames::of::<FactionBits>(),
            PropertyInt::UseRequiresSkill
            | PropertyInt::UseRequiresSkillSpec
            | PropertyInt::SkillToBeAltered => EnumNames::of::<Skill>(),
            PropertyInt::HookGroup => EnumNames::of::<HookGroupType>(),
            _ => return None,
        })
    }

    /// The name of `value` in the enum this property holds, for display.
    // ACE: PropertyIntExtensions.GetValueEnumName
    pub fn get_value_enum_name(self, value: i32) -> Option<String> {
        if self == PropertyInt::GeneratorStartTime || self == PropertyInt::GeneratorEndTime {
            return Some(unix_time_seconds_invariant(value));
        }
        // `System.Enum.GetName(typeof(E), value)` with ACE's `int` argument.
        self.value_enum()?.name(i64::from(value)).map(str::to_owned)
    }
}

/// `DateTimeOffset.FromUnixTimeSeconds(value).DateTime.ToString(CultureInfo.InvariantCulture)`:
/// the invariant culture's general pattern, `MM/dd/yyyy HH:mm:ss`, in UTC.
fn unix_time_seconds_invariant(value: i32) -> String {
    let secs = i64::from(value);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{m:02}/{d:02}/{y:04} {:02}:{:02}:{:02}",
        sod / 3600,
        sod / 60 % 60,
        sod % 60
    )
}
