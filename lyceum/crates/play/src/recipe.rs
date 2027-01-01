//! A recipe: what a character that a world is tried with is, as a file of its own holds it
//! (`<Name>.toml`): a level, a profession, the gear it carries, and what a player chooses beyond
//! that. It never holds a rank or a raised value: the server works those out from the data files,
//! as a player of that level bought them. Both editors read and write it.

use std::collections::BTreeMap;

use dereth_progression::extras::{Luminous, Mastery};
use dereth_progression::gear::Slot;
use dereth_progression::order::{Gear, Item, Order, SlotOrder, ORDER_VERSION};
use dereth_progression::{Archetype, Extras, Plan, Tables};
use serde::{Deserialize, Serialize};

/// The version of a recipe file this editor writes.
pub const RECIPE_VERSION: u32 = 2;

/// What gear a recipe asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GearChoice {
    /// None: the character keeps what it has.
    None,
    /// What a new character of its skills is given.
    Starter,
    /// Loot like what the place drops, or a character of its level hunts.
    #[default]
    Level,
    /// A tier up, the best of more rolls, and jewelry, a cloak and a trinket.
    Better,
    /// Loot of the recipe's tier.
    Tier,
}

/// One gear slot as the recipe asks for it: rolled again some times, or filled with a weenie (by
/// symbol or server class number) in place of loot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSlot {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub roll: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weenie: Option<String>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's signature
const fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Where Play As puts the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    /// On the floor of the camera's cell, or the ground under it.
    #[default]
    Camera,
    /// In front of the selected object, on its floor.
    Selected,
    /// Where the dungeon's portals drop it.
    Entrance,
    /// Where it was left: no teleport.
    Left,
}

impl Start {
    /// Every start, as the tab offers them.
    pub const ALL: [Self; 4] = [Self::Camera, Self::Selected, Self::Entrance, Self::Left];

    /// Its words' key in the text.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Camera => "character_gear.start_camera",
            Self::Selected => "character_gear.start_selected",
            Self::Entrance => "character_gear.start_entrance",
            Self::Left => "character_gear.start_left",
        }
    }

    fn is_camera(&self) -> bool {
        *self == Self::Camera
    }
}

/// A character's gender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gender {
    #[default]
    Male,
    Female,
}

impl Gender {
    /// Its id in the creation table.
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Self::Male => dereth_progression::gender::MALE,
            Self::Female => dereth_progression::gender::FEMALE,
        }
    }
}

/// The heritages a player can be of, by their ids, each by the name the creation table has for it:
/// the one a recipe keeps.
pub const HERITAGES: [(u32, &str); 11] = [
    (1, "Aluvian"),
    (2, "Gharu'ndim"),
    (3, "Sho"),
    (4, "Viamontian"),
    (5, "Umbraen"),
    (6, "Gear"),
    (7, "Tumerok"),
    (8, "Lugian"),
    (9, "Empyrean"),
    (10, "Penumbraen"),
    (11, "Undead"),
];

/// Heritage `id`'s name as the game shows it to players: the creation table's own name `name`,
/// but for the one it names by its kind (`Gear`) and the Olthoi spitter (`OlthoiAcid`). A recipe
/// keeps the table's name.
#[must_use]
pub fn heritage_title(id: u32, name: &str) -> String {
    match id {
        dereth_progression::heritage::GEARKNIGHT => "Gear Knight".to_owned(),
        dereth_progression::heritage::OLTHOI_ACID => "Olthoi Spitter".to_owned(),
        _ => name.to_owned(),
    }
}

/// An item a recipe gives, by symbol (`pack:name`) or server class number, and how many.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeItem {
    pub weenie: String,
    #[serde(default = "one")]
    pub count: u32,
}

const fn one() -> u32 {
    1
}

const fn yes() -> bool {
    true
}

/// A player to play as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub version: u32,
    pub level: u32,
    /// A built-in archetype's id.
    pub archetype: String,
    #[serde(default)]
    pub gear: GearChoice,
    /// The tier, when the gear is of a chosen tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
    /// Buffed as it enters.
    #[serde(default = "yes")]
    pub buffed: bool,
    /// The level of its buffs; by its level when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buff_level: Option<u32>,
    /// The seed its gear is rolled with.
    #[serde(default)]
    pub seed: u64,
    /// The heritage, by the data files' name; Aluvian when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heritage: Option<String>,
    #[serde(default, skip_serializing_if = "is_male")]
    pub gender: Gender,
    /// The innate split, in place of the archetype's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub innate: Option<[u32; 6]>,
    /// The skills to specialize and train, most wanted first, in place of the archetype's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specialized: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trained: Option<Vec<String>>,
    /// How the ranks are shared, in place of the archetype's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<BTreeMap<String, u32>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<RecipeItem>,
    /// The kit it carries, by id: by its archetype when not given, `none` for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<String>,
    /// The gear slots rolled again, or filled with a chosen weenie.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<Slot, RecipeSlot>,
    /// Where Play As puts it.
    #[serde(default, skip_serializing_if = "Start::is_camera")]
    pub start: Start,
    /// The augmentations it bought with experience, by id, and how many; the heritage's free one
    /// is held besides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub augmentations: BTreeMap<String, u32>,
    /// Whether it can earn luminance (from level 200), and the auras it bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub luminance: Option<Luminous>,
    /// The titles it holds, by id, the one shown first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<u32>,
    /// The quests it has solved, by name, and how many times.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quests: BTreeMap<String, u32>,
    /// The quests that grant skill credits, solved as far as its level allows.
    #[serde(default, skip_serializing_if = "is_false")]
    pub quest_credits: bool,
    /// Its summoning mastery; none when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summoning_mastery: Option<Mastery>,
    /// Played as an administrator, which monsters leave alone; otherwise an ordinary player.
    #[serde(default, skip_serializing_if = "is_false")]
    pub admin: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip test takes a reference
fn is_male(g: &Gender) -> bool {
    *g == Gender::Male
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip test takes a reference
const fn is_false(b: &bool) -> bool {
    !*b
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            version: RECIPE_VERSION,
            level: 1,
            archetype: "melee-heavy".into(),
            gear: GearChoice::Level,
            tier: None,
            buffed: true,
            buff_level: None,
            seed: 1,
            heritage: None,
            gender: Gender::Male,
            innate: None,
            specialized: None,
            trained: None,
            weights: None,
            items: Vec::new(),
            kit: None,
            slots: BTreeMap::new(),
            start: Start::Camera,
            augmentations: BTreeMap::new(),
            luminance: None,
            titles: Vec::new(),
            quests: BTreeMap::new(),
            quest_credits: false,
            summoning_mastery: None,
            admin: false,
        }
    }
}

impl Recipe {
    /// What its player chose: its archetype's plan, with its own innate split, skill lists and
    /// shares where it has them.
    ///
    /// # Errors
    /// An archetype Lyceum does not have.
    pub fn plan(&self) -> Result<Plan, String> {
        let mut plan = Archetype::named(&self.archetype)
            .ok_or_else(|| format!("There is no archetype {:?}.", self.archetype))?
            .plan;
        if let Some(innate) = self.innate {
            plan.innate = innate;
        }
        if let Some(s) = &self.specialized {
            plan.specialized.clone_from(s);
        }
        if let Some(s) = &self.trained {
            plan.trained.clone_from(s);
        }
        if let Some(w) = &self.weights {
            plan.weights.clone_from(w);
        }
        Ok(plan)
    }

    /// Change its plan with `edit`: from then on the recipe holds the whole of what it changed
    /// (all its skills, its innate split or its shares) rather than the archetype's.
    ///
    /// # Errors
    /// An archetype Lyceum does not have.
    pub fn edit_plan(&mut self, edit: impl FnOnce(&mut Plan)) -> Result<(), String> {
        let before = self.plan()?;
        let mut plan = before.clone();
        edit(&mut plan);
        if plan.innate != before.innate {
            self.innate = Some(plan.innate);
        }
        if plan.specialized != before.specialized || plan.trained != before.trained {
            self.specialized = Some(plan.specialized);
            self.trained = Some(plan.trained);
        }
        if plan.weights != before.weights {
            self.weights = Some(plan.weights);
        }
        Ok(())
    }

    /// Back to its archetype's own choices: its innate split, skills and shares.
    pub fn reset_plan(&mut self) {
        self.innate = None;
        self.specialized = None;
        self.trained = None;
        self.weights = None;
    }

    /// Whether its choices are its archetype's own.
    #[must_use]
    pub fn plan_is_archetypes(&self) -> bool {
        self.innate.is_none()
            && self.specialized.is_none()
            && self.trained.is_none()
            && self.weights.is_none()
    }

    /// Its heritage's id: the heritage it names, else Aluvian.
    ///
    /// # Errors
    /// A heritage these tables do not offer.
    pub fn heritage_id(&self, t: &Tables<'_>) -> Result<u32, String> {
        match &self.heritage {
            None => Ok(dereth_progression::heritage::ALUVIAN),
            Some(name) => t
                .heritage_named(name)
                .ok_or_else(|| format!("The data files have no heritage {name}.")),
        }
    }

    /// Take `own`'s choices: its archetype, heritage, gender, innate split, skills and shares.
    pub fn take(&mut self, own: &OwnArchetype) {
        self.archetype.clone_from(&own.archetype);
        self.heritage.clone_from(&own.heritage);
        self.gender = own.gender;
        self.innate = Some(own.innate);
        self.specialized = Some(own.specialized.clone());
        self.trained = Some(own.trained.clone());
        self.weights = Some(own.weights.clone());
    }

    /// What its player gained beyond the build: augmentations, luminance, titles, quests and its
    /// summoning mastery.
    #[must_use]
    pub fn extras(&self) -> Extras {
        Extras {
            augmentations: self.augmentations.clone(),
            luminance: self.luminance.clone(),
            titles: self.titles.clone(),
            quests: self.quests.clone(),
            quest_credits: self.quest_credits,
            summoning_mastery: self.summoning_mastery,
        }
    }

    /// The level of the buffs it enters with: its own, else by its level (3 up to 14, 5 to 39, 6
    /// to 99, 7 to 179, then 8).
    #[must_use]
    pub fn spell_level(&self) -> u32 {
        self.buff_level.unwrap_or(match self.level {
            0..=14 => 3,
            15..=39 => 5,
            40..=99 => 6,
            100..=179 => 7,
            _ => 8,
        })
    }

    /// The recipe as its file holds it.
    ///
    /// # Errors
    /// Never in practice: every field writes.
    pub fn text(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }

    /// What identifies this recipe's character: a hash of the recipe as written, but for how it
    /// plays (where it starts, its buffs, and whether it is an administrator), which never needs
    /// the character made again.
    #[must_use]
    pub fn hash(&self) -> String {
        let made = Self {
            buffed: true,
            buff_level: None,
            start: Start::Camera,
            admin: false,
            ..self.clone()
        };
        let text = made.text().unwrap_or_default();
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in text.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{h:016x}")
    }

    /// The order the server makes the character from. `place_tier` is the tier the place drops,
    /// which gear for its level is never below; `class_of` turns an item's symbol into its class.
    ///
    /// # Errors
    /// An archetype Lyceum lacks, or an item that names no class.
    pub fn order(
        &self,
        place_tier: Option<u32>,
        class_of: impl Fn(&str) -> Option<u32>,
    ) -> Result<Order, String> {
        let gear = match self.gear {
            GearChoice::None => Gear::None,
            GearChoice::Starter => Gear::Starter,
            GearChoice::Level => Gear::Level,
            GearChoice::Better => Gear::Better,
            GearChoice::Tier => Gear::Tier(self.tier.unwrap_or(1).clamp(1, 8)),
        };
        let class = |w: &str| {
            w.trim()
                .parse::<u32>()
                .ok()
                .or_else(|| class_of(w.trim()))
                .ok_or_else(|| format!("No weenie is {w:?}."))
        };
        let slots = self
            .slots
            .iter()
            .map(|(slot, s)| {
                let class = s.weenie.as_deref().map(class).transpose()?;
                Ok((
                    *slot,
                    SlotOrder {
                        roll: s.roll,
                        class,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let items = self
            .items
            .iter()
            .map(|i| {
                Ok(Item {
                    class: class(&i.weenie)?,
                    count: i.count,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Order {
            version: ORDER_VERSION,
            hash: self.hash(),
            level: self.level,
            plan: self.plan()?,
            // The caller names them, from the tables (`Characters::body`).
            heritage: None,
            gender: None,
            gear,
            seed: self.seed,
            items,
            // The caller names them, from the kit (`EditorApp::character_order`).
            kit: Vec::new(),
            place_tier,
            slots,
            extras: self.extras(),
        })
    }
}

/// The version of an own archetype's file this editor writes.
pub const OWN_ARCHETYPE_VERSION: u32 = 1;

/// A builder's own archetype: what a recipe chose, without its level, gear or items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnArchetype {
    pub version: u32,
    /// The built-in archetype it was made from.
    pub archetype: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heritage: Option<String>,
    #[serde(default, skip_serializing_if = "is_male")]
    pub gender: Gender,
    pub innate: [u32; 6],
    #[serde(default)]
    pub specialized: Vec<String>,
    #[serde(default)]
    pub trained: Vec<String>,
    #[serde(default)]
    pub weights: BTreeMap<String, u32>,
}

impl OwnArchetype {
    /// What `recipe` chose, its archetype's choices and its own together.
    ///
    /// # Errors
    /// An archetype Lyceum does not have.
    pub fn of(recipe: &Recipe) -> Result<Self, String> {
        let plan = recipe.plan()?;
        Ok(Self {
            version: OWN_ARCHETYPE_VERSION,
            archetype: recipe.archetype.clone(),
            heritage: recipe.heritage.clone(),
            gender: recipe.gender,
            innate: plan.innate,
            specialized: plan.specialized,
            trained: plan.trained,
            weights: plan.weights,
        })
    }
}

/// Character names are also file names and console arguments.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    (3..=24).contains(&name.len())
        && name.trim() == name
        && name.chars().all(|c| c.is_ascii_alphabetic() || c == ' ')
        && !["CON", "PRN", "AUX", "NUL"].contains(&name.to_ascii_uppercase().as_str())
}
