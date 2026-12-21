//! The equipment slots of Dereth's plugin API (`game.slots`): each bit of the game's location mask
//! a plugin reads on an object, where it is worn or wielded (`obj.slot`) or where it may go (its
//! int property 9), by name, and the groups of them a plugin most often tests.

/// A slot's name and its bit (or, for a group, its bits), in the order the API lists them.
pub const EQUIPMENT_SLOTS: &[(&str, u32)] = &[
    ("head_wear", 1 << 0),
    ("chest_wear", 1 << 1),
    ("abdomen_wear", 1 << 2),
    ("upper_arm_wear", 1 << 3),
    ("lower_arm_wear", 1 << 4),
    ("hand_wear", 1 << 5),
    ("upper_leg_wear", 1 << 6),
    ("lower_leg_wear", 1 << 7),
    ("foot_wear", 1 << 8),
    ("chest_armor", 1 << 9),
    ("abdomen_armor", 1 << 10),
    ("upper_arm_armor", 1 << 11),
    ("lower_arm_armor", 1 << 12),
    ("upper_leg_armor", 1 << 13),
    ("lower_leg_armor", 1 << 14),
    ("neck_wear", 1 << 15),
    ("wrist_wear_left", 1 << 16),
    ("wrist_wear_right", 1 << 17),
    ("finger_wear_left", 1 << 18),
    ("finger_wear_right", 1 << 19),
    ("melee_weapon", 1 << 20),
    ("shield", 1 << 21),
    ("missile_weapon", 1 << 22),
    ("missile_ammo", 1 << 23),
    ("held", 1 << 24),
    ("two_handed", 1 << 25),
    ("trinket", 1 << 26),
    ("cloak", 1 << 27),
    ("sigil_one", 1 << 28),
    ("sigil_two", 1 << 29),
    ("sigil_three", 1 << 30),
    // Groups.
    ("armor", ARMOR),
    ("clothing", CLOTHING),
    ("wearable", CLOTHING | ARMOR),
    ("weapon", (1 << 20) | (1 << 22) | (1 << 25)),
];

/// The six armor slots.
const ARMOR: u32 = ((1 << 6) - 1) << 9;
/// The nine clothing slots and the cloak.
const CLOTHING: u32 = ((1 << 9) - 1) | (1 << 27);

/// The bits of the slot or group `name`, if there is one.
#[must_use]
pub fn slot(name: &str) -> Option<u32> {
    EQUIPMENT_SLOTS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, bits)| *bits)
}
