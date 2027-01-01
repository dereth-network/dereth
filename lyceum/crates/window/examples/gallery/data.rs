//! A small world made up for the gallery: weapons, creatures and what every month did to them.

use lyceum_widgets::months::Month;
use lyceum_widgets::table::Column;
use lyceum_widgets::value::Whole;
use lyceum_widgets::Mark;

/// Numbers that look like chance and are the same every time.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D)
    }

    fn below(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % below as u64).unwrap_or(0)
    }

    fn between(&mut self, from: i64, to: i64) -> i64 {
        let span = usize::try_from(to - from + 1).unwrap_or(1);
        from + i64::try_from(self.below(span)).unwrap_or(0)
    }

    fn one_of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
}

pub const KINDS: [&str; 8] = [
    "Sword", "Axe", "Mace", "Dagger", "Spear", "Staff", "Bow", "Crossbow",
];

const MAKES: [&str; 24] = [
    "Copper",
    "Iron",
    "Rimewood",
    "Blackthorn",
    "Tidewater",
    "Ember",
    "Saltglass",
    "Marrow",
    "Hollow",
    "Gilded",
    "Rusted",
    "Moonlit",
    "Bramble",
    "Stormcut",
    "Ashen",
    "Quarry",
    "Verdigris",
    "Oathbound",
    "Wayfarer's",
    "Pilgrim's",
    "Harvest",
    "Lantern",
    "Riverborn",
    "Winter",
];

const NAMES: [[&str; 5]; 8] = [
    ["Sword", "Longblade", "Falchion", "Saber", "Broadsword"],
    ["Axe", "Hatchet", "Cleaver", "Greataxe", "Splitter"],
    ["Mace", "Maul", "Cudgel", "Flanged Mace", "Hammer"],
    ["Dagger", "Dirk", "Stiletto", "Knife", "Fang"],
    ["Spear", "Pike", "Harpoon", "Partisan", "Lance"],
    ["Staff", "Quarterstaff", "Crook", "Rod", "Walking Stick"],
    ["Bow", "Longbow", "Shortbow", "Recurve", "Hunting Bow"],
    [
        "Crossbow",
        "Arbalest",
        "Hand Crossbow",
        "Siege Crossbow",
        "Repeater",
    ],
];

const ENDS: [&str; 14] = [
    "of the Fen",
    "of Embers",
    "of Long Nights",
    "of the Ninth Gate",
    "of Quiet Water",
    "of the Drowned King",
    "of Splinters",
    "of Dawn",
    "of the Orchard",
    "of Low Tide",
    "of the Cartographer",
    "of Thirst",
    "of the Old Road",
    "of Mending",
];

pub const MATERIALS: [&str; 24] = [
    "Ash wood",
    "Bone",
    "Brass",
    "Bronze",
    "Cherry wood",
    "Copper",
    "Coral",
    "Ebony",
    "Flint",
    "Glass",
    "Gold",
    "Horn",
    "Iron",
    "Ivory",
    "Leather",
    "Oak",
    "Obsidian",
    "Pewter",
    "Quartz",
    "Silver",
    "Slate",
    "Steel",
    "Tin",
    "Yew",
];

pub const TRAITS: [(&str, u64); 10] = [
    ("Two-handed", 0x01),
    ("Can be thrown", 0x02),
    ("Burns", 0x04),
    ("Freezes", 0x08),
    ("Poisoned", 0x10),
    ("Glows in the dark", 0x20),
    ("Can't be sold", 0x40),
    ("Stays after death", 0x80),
    ("One to a person", 0x100),
    ("Hums near water", 0x200),
];

/// The columns of the weapons.
pub fn columns() -> Vec<Column<'static>> {
    vec![
        Column::new("name", "Name").width(218.0),
        Column::new("number", "Number").numbers().width(74.0),
        Column::new("kind", "Kind").width(86.0),
        Column::new("damage", "Damage")
            .numbers()
            .width(78.0)
            .hint("The most one blow does."),
        Column::new("variance", "Variance")
            .numbers()
            .width(80.0)
            .hint("How much weaker than the strongest the weakest blow is."),
        Column::new("speed", "Speed").numbers().width(66.0),
        Column::new("reach", "Reach").numbers().width(66.0),
        Column::new("weight", "Weight").numbers().width(76.0),
        Column::new("value", "Value").numbers().width(80.0),
        Column::new("skill", "Skill needed").numbers().width(100.0),
        Column::new("level", "Level needed").numbers().width(104.0),
        Column::new("material", "Material").width(104.0),
        Column::new("from", "Where from").width(150.0),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weapon {
    pub name: String,
    pub kind: usize,
    /// Damage, variance, speed, reach, weight, value, skill needed, level needed.
    pub numbers: [i64; 8],
    pub material: usize,
    /// The creature that carries it.
    pub carrier: usize,
    pub traits: u64,
    pub sold: bool,
    pub words: String,
    pub mark: Option<Mark>,
    /// As it was before this month, if it is another now.
    pub first: Option<Box<Weapon>>,
    /// The person changed it, not the month.
    pub yours: bool,
    /// Since when its values are what they are.
    pub since: &'static str,
}

impl Weapon {
    pub fn number(row: usize) -> usize {
        30_000 + row
    }

    /// The numbers there can be in a column.
    pub fn numbers_of(column: usize) -> Option<Whole<'static>> {
        let any = Whole::new();
        Some(match column {
            3 => any.within(0..=500),
            4 => any.unit("%").within(0..=100),
            5 | 6 => any.within(0..=100),
            7 => any.unit("lb").within(0..=20_000),
            8 => any.within(0..=1_000_000),
            9 => any.within(0..=600),
            10 => any.within(0..=275),
            _ => return None,
        })
    }

    /// Changes it, and remembers what it was before the month.
    pub fn change(&mut self, change: impl FnOnce(&mut Weapon)) {
        let first = self.first.take();
        let first = first.unwrap_or_else(|| Box::new(self.clone()));
        change(self);
        // Who changed it makes no difference to what it is.
        self.yours = first.yours;
        let other = *first != *self;
        self.yours = other;
        self.first = other.then_some(first);
    }

    /// Puts back everything that was changed.
    pub fn put_back(&mut self) {
        if let Some(first) = self.first.take() {
            *self = *first;
        }
    }

    /// What a part of it was before this month, if it is another now.
    pub fn was<T: Copy + PartialEq>(&self, part: impl Fn(&Weapon) -> T) -> Option<T> {
        let first = part(self.first.as_ref()?);
        (first != part(self)).then_some(first)
    }

    /// Sets a cell to what was typed, which was checked before.
    pub fn set(&mut self, column: usize, typed: &str) {
        self.change(|w| match column {
            0 => typed.clone_into(&mut w.name),
            2 => w.kind = place(&KINDS, typed).unwrap_or(w.kind),
            11 => w.material = place(&MATERIALS, typed).unwrap_or(w.material),
            _ => {
                let value = Self::numbers_of(column).and_then(|n| n.read(typed).ok());
                let number = &mut w.numbers[column - 3];
                *number = value.unwrap_or(*number);
            }
        });
    }
}

/// The place of a name among others.
pub fn place(names: &[&str], typed: &str) -> Option<usize> {
    names
        .iter()
        .position(|n| n.eq_ignore_ascii_case(typed.trim()))
}

pub fn weapons(count: usize) -> Vec<Weapon> {
    let mut d = Dice::new(7);
    (0..count)
        .map(|i| {
            let kind = d.below(KINDS.len());
            let mut name = format!("{} {}", d.one_of(&MAKES), d.one_of(&NAMES[kind]));
            if d.below(3) == 0 {
                name = format!("{name} {}", d.one_of(&ENDS));
            }
            let level = d.between(0, 24) * 5;
            let numbers = [
                4 + level / 3 + d.between(0, 12),
                d.between(10, 60),
                d.between(15, 70),
                d.between(6, 24),
                d.between(4, 120) * 10,
                (level + 1) * d.between(12, 60),
                level * 2 + d.between(0, 30),
                level,
            ];
            let mark = match d.below(26) {
                0 => Some(Mark::New),
                3 if i % 2 == 0 => Some(Mark::Gone),
                4 if i % 3 == 0 => Some(Mark::Later),
                _ => None,
            };
            let mut before = numbers;
            if mark.is_none() && d.below(9) == 0 {
                before[0] -= d.between(2, 4);
                if d.below(2) == 0 {
                    before[5] = numbers[5] / 2 + d.between(1, 90);
                }
            }
            let mut weapon = Weapon {
                name,
                kind,
                numbers,
                material: d.below(MATERIALS.len()),
                carrier: i * 7 % CREATURES.len(),
                traits: if d.below(3) == 0 {
                    1 << d.below(10) | 1 << d.below(10)
                } else {
                    0
                },
                sold: d.below(4) == 0,
                words: "Forged for the wardens of the salt road, who carried its like for forty \
                        winters. The grip is worn smooth."
                    .to_owned(),
                mark,
                first: None,
                yours: i % 17 == 8 && (mark.is_some() || before != numbers),
                since: d.one_of(&["Nov 1999", "Feb 2001", "Oct 2001", "Dec 2002"]),
            };
            if before != numbers {
                let numbers = before;
                weapon.first = Some(Box::new(Weapon {
                    numbers,
                    yours: false,
                    ..weapon.clone()
                }));
            }
            weapon
        })
        .collect()
}

pub struct Creature {
    pub name: &'static str,
    pub kind: &'static str,
    pub about: String,
    pub mark: Option<Mark>,
    pub color: [u8; 3],
}

const CREATURES: [(&str, &str); 26] = [
    ("Ash Hound", "Beast"),
    ("Bog Lantern", "Spirit"),
    ("Bristle Ox", "Beast"),
    ("Cave Heron", "Bird"),
    ("Cinder Moth", "Insect"),
    ("Clay Sentry", "Construct"),
    ("Drowned Squire", "Undead"),
    ("Dune Crawler", "Insect"),
    ("Fen Hag", "Folk"),
    ("Gate Warden", "Construct"),
    ("Glass Spider", "Insect"),
    ("Gloomback Toad", "Beast"),
    ("Harvest Wight", "Undead"),
    ("Ice Jackal", "Beast"),
    ("Kelp Serpent", "Beast"),
    ("Lantern Moth", "Insect"),
    ("Marsh Boar", "Beast"),
    ("Mire Stalker", "Beast"),
    ("Moss Giant", "Giant"),
    ("Quarry Imp", "Imp"),
    ("Root Golem", "Construct"),
    ("Salt Raven", "Bird"),
    ("Stoneback Turtle", "Beast"),
    ("Tallow Wisp", "Spirit"),
    ("Thorn Dancer", "Folk"),
    ("Tide Shade", "Spirit"),
];

/// What many of a kind of creature are called.
pub fn kinds_of(kind: &str) -> String {
    match kind {
        "Folk" | "Undead" => kind.to_owned(),
        _ => format!("{kind}s"),
    }
}

pub fn creatures() -> Vec<Creature> {
    let mut d = Dice::new(11);
    CREATURES
        .iter()
        .map(|(name, kind)| {
            let level = d.between(1, 26) * 5;
            let place = d.one_of(&["the Fen", "Low Tide", "the Ninth Gate", "the Old Road"]);
            Creature {
                name,
                kind,
                about: format!("{kind}, level {level}, near {place}"),
                mark: match d.below(9) {
                    0 => Some(Mark::New),
                    1 => Some(Mark::Changed),
                    2 => Some(Mark::Gone),
                    3 => Some(Mark::Later),
                    _ => None,
                },
                color: [
                    u8::try_from(d.between(70, 190)).unwrap_or(0),
                    u8::try_from(d.between(80, 170)).unwrap_or(0),
                    u8::try_from(d.between(70, 190)).unwrap_or(0),
                ],
            }
        })
        .collect()
}

/// A hundred and sixty-seven months, from the end of 1999 on.
pub fn months() -> Vec<Month<'static>> {
    let mut d = Dice::new(5);
    (0..167u16)
        .map(|i| {
            let at = 10 + i;
            let (year, month) = (1999 + at / 12, u8::try_from(at % 12 + 1).unwrap_or(1));
            let quiet = d.between(20, 900);
            let changed = match i {
                0 => 9_800,
                63 => 7_400,
                166 => 5_100,
                _ if d.below(9) == 0 => quiet * 5,
                _ => quiet,
            };
            Month {
                called: None,
                year,
                month,
                changed: u32::try_from(changed).unwrap_or(0),
                special: match i {
                    63 => Some("the Long Winter".into()),
                    166 => Some("the last month".into()),
                    _ => None,
                },
                yours: matches!(i, 42 | 45 | 60),
                here: matches!(i, 0 | 23 | 42 | 71 | 118),
            }
        })
        .collect()
}
