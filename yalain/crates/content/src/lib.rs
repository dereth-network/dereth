//! The server's content pack: the objects with behavior the world places, each described from its
//! template in the data files and placed where the recorded sessions saw it (or where an author put
//! it), every row naming where it came from.
//!
//! **Depends on** the record decoders (`auberean-assets`), for describing a template. **Used by**
//! the game server (`yalain-world`), which reads a pack at start, and the server executable
//! (`yalain`), which builds one.
//!
//! A pack is a list of [`ContentObject`]s. Each says *what* the object is, described from its
//! template in the data files ([`describe`]: the entity template's chain and its qualities record
//! give the look, the script package, the effect it enters the world with, its scale and its
//! physics words), and *where* it stands, from a placement (the recorded sessions, or an author).
//! Every row keeps both provenances, so a placement or a description can always be traced back
//! and an authored one told from an evidenced one.
//!
//! The text form ([`ContentPack::to_text`], [`ContentPack::from_text`]) is tab-separated, one
//! object per line, so a pack can be read, compared and edited by hand.
//!
//! **Must never** do I/O: a pack is text in and text out, and a description is made from records
//! the caller decoded.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use auberean_assets::entity::Entity;
use auberean_assets::property::PropertyValue;
use auberean_assets::script::Qualities;

pub mod allegiance;
pub mod consignments;
pub mod crafts;
pub mod creature_rows;
pub mod defenses;
pub mod effect_rules;
pub mod escorts;
pub mod events;
pub mod fought;
pub mod gathering;
pub mod guards;
pub mod halls;
pub mod hazards;
pub mod heroes;
pub mod item_rows;
pub mod kingdoms;
pub mod levers;
pub mod locks;
pub mod loot;
pub mod movement;
pub mod offerings;
pub mod plants;
pub mod pools;
pub mod popups;
pub mod props;
pub mod quests;
pub mod rounds;
pub mod shifting;
pub mod spawns;
pub mod stores;
pub mod story;
pub mod talk;
pub mod tallies;
pub mod treasure_effects;
pub mod treasure_looks;
pub mod treasure_tables;
pub mod treasure_words;
pub mod untraining;
pub mod vitals;
pub mod wanting;
pub mod worn_table;

pub use locks::{Lock, LockTable};
pub use loot::{ChestTreasure, CorpseFind, DeathTreasure, Dropper, LootProfile, LootTable};
pub use movement::{CampMoves, Movement, MovementOverrides, MovementType, Route};
pub use props::{CorpseRot, CreatureStats, Prop, Props};
pub use quests::QuestTable;
pub use spawns::{Camp, SpawnTable};
pub use stores::StoreTable;
pub use story::StoryTable;
pub use talk::{TalkTable, Words};

/// A template the world makes objects of while it runs (a creature, a corpse, an item): how its
/// objects look and are described, what examining one shows, and its design values.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub id: u32,
    pub description: Description,
    pub facts: Facts,
    pub props: Props,
}

/// The craft skills and recipes a new character starts with (their saved states).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CraftStart {
    pub skills: Vec<u32>,
    pub recipes: Vec<u32>,
    /// What each butchery profile yields.
    pub butchery: Vec<ButcheryYields>,
    /// What gathering tools yield when they were not made, by template.
    pub tool_yields: std::collections::BTreeMap<u32, u32>,
}

/// A butchery profile's materials (their templates) and each one's share, and the share of cuts
/// that find nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ButcheryYields {
    pub profile: u32,
    pub items: Vec<u32>,
    pub weights: Vec<u32>,
    pub empty: u32,
}

/// What the world database says of a weapon creatures wield beyond its template: of the
/// creatures whose template asks two of it, the share given two (the rest one); the stance it is
/// fought with when its template sets none.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WeaponRule {
    pub two_share: Option<f32>,
    pub stance: Option<u32>,
}

/// What a creature's death effect makes around its killer, or an item's use effect around its user,
/// in place of what the install can say: creatures, or a portal; or what the death of a creature of
/// a template makes, at a place or where it died.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeathSpawn {
    /// The template of what it makes (0 for a row that starts an event).
    pub template: u32,
    /// How many it tries to make.
    pub count: u32,
    /// The chance that each is made.
    pub chance: f32,
    /// Where each is made, in meters from the killer, as the killer faces.
    pub offset: [f32; 2],
    /// How long each stands, in seconds, where it doesn't stay until killed (a portal: until the
    /// server stops).
    pub lasts: Option<f32>,
    /// The kingdom a player must be of to use a portal it makes, as a description's faction names
    /// it; none, the kingdom the portal's template requires, if any.
    pub kingdom: Option<u32>,
    /// Where each stands, for a creature's own row: a place of the world, in place of its offset
    /// from where the creature died.
    pub at: Option<Place>,
    /// Where a portal it makes leads, in place of its template's destination.
    pub to: Option<Place>,
    /// The name what it makes is shown and examined by, in place of its template's.
    pub name: Option<Words>,
    /// The event (its key) the death starts for `lasts` seconds, in place of making anything.
    pub event: Option<String>,
}

impl DeathSpawn {
    /// The key a creature's own row is found by among the effects' rows: its template, written
    /// `0x` and eight hex digits.
    #[must_use]
    pub fn of_creature(template: u32) -> String {
        format!("0x{template:08X}")
    }

    /// The key a row made only for killers of one kingdom is found by: its effect's or its
    /// creature's key, then `@` and the kingdom, as a description's faction names it.
    #[must_use]
    pub fn for_killers_of(key: &str, kingdom: u32) -> String {
        format!("{key}@{kingdom}")
    }

    /// The key of one of several rows of an effect or a creature (or of its rows for a kingdom's
    /// killers): that key, then `#` and the row's own name.
    #[must_use]
    pub fn named(key: &str, name: &str) -> String {
        format!("{key}#{name}")
    }
}

/// Whom a kind of pet tends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetWhom {
    Owner,
    OwnersPets,
}

/// How a kind of pet tends: whom, with what effect (at the pet's level), how often in seconds, and
/// the share of whole health below which it does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetTends {
    pub whom: PetWhom,
    pub effect: u32,
    pub every: f64,
    pub below: f32,
}

/// A contract's terms, or those of a pet only items make: its class of pet, how long it stays in
/// seconds, its level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetHire {
    pub class: u32,
    pub seconds: f64,
    pub level: f32,
}

/// A kind of pet: what an effect (or a contract's template) makes, and how it fights and ends.
#[derive(Debug, Clone, PartialEq)]
pub struct PetKind {
    /// The pet effect that names it, or the template of the contract that hires it.
    pub effect: u32,
    pub template: u32,
    /// The flags of a pet's data as its owner is told them.
    pub flags: u32,
    /// Its greatest health at levels, where known (between them the line, beyond them held).
    pub health: Vec<(i32, i32)>,
    /// Its armor against a creature's hit at levels, where known (between them the line, beyond
    /// them held). None known: a creature's hit on it goes by its level's share.
    pub armor: Vec<(i32, i32)>,
    /// What a hit of it takes: `per_level_squared` times its level squared, varied by `variance`
    /// either side, less the target's armor; the share of its strikes that land.
    pub per_level_squared: f32,
    pub variance: f32,
    pub lands: f32,
    /// Hits a swing on its one target.
    pub hits: u32,
    /// Whom it tends, when it does.
    pub tends: Option<PetTends>,
    /// It stays where it is made (it never follows; it takes on what comes within its reach).
    pub stays: bool,
    /// Its missile lands on every creature this near where it falls (0: on its target alone).
    pub area: f32,
    /// Its strikes taunt: the creature may turn on it. Whether they harm is its skill's.
    pub taunts: bool,
    /// It ends as its first strike lands, what the strike carries landing first.
    pub ends_on_strike: bool,
    /// The attack it uses where it stands as it is killed, on every creature within its area, before
    /// it falls; never one it uses alive.
    pub death_attack: Option<u32>,
    /// Its greatest vigor for each level (none: the pets' own).
    pub vigor_per_level: Option<i32>,
    /// It pays its attacks' vigor, which comes back this much a second (none: its attacks cost it
    /// nothing).
    pub vigor_per_second: Option<f32>,
    /// It cannot be set down indoors ("The summoning fails.").
    pub outdoors_only: bool,
    /// The attacks it uses and how often each, by skill and weight: these alone, of those that
    /// reach its target, drawn by their weights. None listed: every attack its template names,
    /// all alike.
    pub attacks: Vec<(u32, u32)>,
    /// Its corpse after its death, in seconds (none: its body leaves without one).
    pub corpse_after: Option<f64>,
    /// How many of it its effect makes at once.
    pub made: u32,
    /// A contract's terms, when a contract hires it; or, for a kind only items make whose effect is
    /// no pet effect of the install, what it is made on.
    pub hire: Option<PetHire>,
    /// The effects an item's use may name, held by no install, that make this pet as its own
    /// effect does.
    pub item_effects: Vec<String>,
}

impl PetKind {
    /// How long after it dies a pet's corpse comes, in seconds (2017: a median 1.5 s after it is
    /// taken off the list).
    pub const CORPSE_AFTER: f64 = 1.5;

    #[must_use]
    pub fn new(effect: u32, template: u32, flags: u32, health: &[(i32, i32)]) -> Self {
        Self {
            effect,
            template,
            flags,
            health: health.to_vec(),
            armor: Vec::new(),
            per_level_squared: 0.05,
            variance: 0.35,
            lands: 0.8,
            hits: 1,
            tends: None,
            stays: false,
            area: 0.0,
            taunts: false,
            ends_on_strike: false,
            death_attack: None,
            vigor_per_level: None,
            vigor_per_second: None,
            outdoors_only: false,
            attacks: Vec::new(),
            corpse_after: Some(Self::CORPSE_AFTER),
            made: 1,
            hire: None,
            item_effects: Vec::new(),
        }
    }

    #[must_use]
    pub const fn hits_for(mut self, per_level_squared: f32, variance: f32, lands: f32) -> Self {
        self.per_level_squared = per_level_squared;
        self.variance = variance;
        self.lands = lands;
        self
    }

    #[must_use]
    pub const fn hits_a_swing(mut self, hits: u32) -> Self {
        self.hits = hits;
        self
    }

    #[must_use]
    pub const fn tending(mut self, tends: PetTends) -> Self {
        self.tends = Some(tends);
        self
    }

    #[must_use]
    pub const fn hired(mut self, hire: PetHire) -> Self {
        self.hire = Some(hire);
        self
    }

    #[must_use]
    pub const fn staying(mut self) -> Self {
        self.stays = true;
        self
    }

    #[must_use]
    pub const fn landing_on_all_within(mut self, area: f32) -> Self {
        self.area = area;
        self
    }

    #[must_use]
    pub const fn taunting(mut self) -> Self {
        self.taunts = true;
        self
    }

    #[must_use]
    pub const fn outdoors_only(mut self) -> Self {
        self.outdoors_only = true;
        self
    }

    #[must_use]
    pub const fn corpse(mut self, after: Option<f64>) -> Self {
        self.corpse_after = after;
        self
    }

    #[must_use]
    pub const fn made(mut self, made: u32) -> Self {
        self.made = made;
        self
    }

    /// Its greatest health at a level, when known.
    #[must_use]
    pub fn health_at(&self, level: i32) -> Option<i32> {
        at_level(&self.health, level)
    }

    /// Its armor at a level, when known.
    #[must_use]
    pub fn armor_at(&self, level: i32) -> Option<i32> {
        at_level(&self.armor, level)
    }
}

/// A number given at levels, lowest first, at a level: between two the line, beyond the first and
/// last held; none when no level is given.
fn at_level(points: &[(i32, i32)], level: i32) -> Option<i32> {
    let (first, last) = (points.first()?, points.last()?);
    if level <= first.0 {
        return Some(first.1);
    }
    if level >= last.0 {
        return Some(last.1);
    }
    points.windows(2).find_map(|w| {
        let ((l0, h0), (l1, h1)) = (w[0], w[1]);
        (level >= l0 && level <= l1).then(|| h0 + (h1 - h0) * (level - l0) / (l1 - l0).max(1))
    })
}

/// The templates the world makes objects of, by id, and the names of the generator profiles
/// (loot profiles among them) by value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub templates: BTreeMap<u32, Template>,
    pub profiles: BTreeMap<u32, String>,
    /// The icons of the item templates whose looks give one: each layer, its picture and color.
    pub icons: BTreeMap<u32, Vec<[u32; 3]>>,
    /// What the appearance tables of those items do to an icon, by table: its base tables first.
    pub icon_tables: BTreeMap<u32, Vec<IconTable>>,
    /// The bodies of the templates whose looks give one: the radius and height of the look's
    /// cylinder (before the object's own scale).
    pub bodies: BTreeMap<u32, [f32; 2]>,
    /// What the templates of a class that says so are wielded as (their implement kinds).
    pub implements: BTreeMap<u32, u32>,
    /// The still turn rates of the templates whose looks give one, in degrees a second: what their
    /// motion descriptions give on the ground in peace.
    pub still_turns: BTreeMap<u32, f32>,
}

impl Catalog {
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Template> {
        self.templates.get(&id)
    }

    /// Add a template.
    pub fn insert(&mut self, t: Template) {
        self.templates.insert(t.id, t);
    }

    /// Give the templates that name nothing the names and pages a world's rows give them, the
    /// properties an item is examined by and the facts anything else is: what a template names
    /// itself stands.
    pub fn name_unnamed(&mut self, names: &BTreeMap<u32, item_rows::NameAndPage>) {
        for (id, (name, page)) in names {
            let Some(t) = self.templates.get_mut(id) else {
                continue;
            };
            for (key, text) in [("Name", Some(*name)), ("Description", *page)] {
                if let Some((string, table)) = text {
                    t.props
                        .values
                        .entry(key.to_string())
                        .or_insert(Prop::Str(string, table));
                }
            }
            t.facts = t.facts.named_by(&t.props);
        }
    }

    /// The name of a generator profile's value.
    #[must_use]
    pub fn profile_name(&self, value: u32) -> Option<&str> {
        self.profiles.get(&value).map(String::as_str)
    }
}

/// What kind of object a row places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A creature a generator would keep alive (placed where one stood; it does not move yet).
    Creature,
    /// A person of the world: a storekeeper, a quest giver, a guard.
    Npc,
    /// An object of the world with a fixed id of its own: a sign, a portal, a lifestone.
    Static,
}

impl Kind {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Creature => "creature",
            Self::Npc => "npc",
            Self::Static => "static",
        }
    }

    fn from_word(s: &str) -> Option<Self> {
        Some(match s {
            "creature" => Self::Creature,
            "npc" => Self::Npc,
            "static" => Self::Static,
            _ => return None,
        })
    }
}

/// What an object is, from its template.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    /// The script package its object runs as.
    pub package: u32,
    /// Its look: the visual description it is drawn from.
    pub look: u32,
    /// The effect it shows as it enters the world (0 for none).
    pub enter_fx: u32,
    /// Its scale, when the template sets one.
    pub scale: Option<f32>,
    /// A name the server gives it, as a text reference (string id, table id). The client names
    /// an object from its template when the server gives none; the 2017 servers named some
    /// objects of one template each their own way (a portal by where it leads), so a name comes
    /// with a placement, not from the template.
    pub name: Option<(u32, u32)>,
    /// The name it is shown with, as literal text, in place of its template's.
    pub name_text: Option<String>,
    /// The physics type, the movement ethereality and the placement ethereality, each as its low
    /// and high word.
    pub numbers: [i32; 6],
    /// Which records it was read from.
    pub source: String,
}

/// A place in the world: a cell, a point in its landblock and a rotation (scalar first).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub cell: u32,
    pub origin: [f32; 3],
    pub rotation: [f32; 4],
}

impl Place {
    /// The place as text: the cell in hex, then the point and the rotation, `:` between.
    #[must_use]
    pub fn to_text(&self) -> String {
        let [x, y, z] = self.origin;
        let [qw, qx, qy, qz] = self.rotation;
        format!("{:08X}:{x}:{y}:{z}:{qw}:{qx}:{qy}:{qz}", self.cell)
    }

    /// Read a place's text.
    ///
    /// # Errors
    /// Not eight parts, or a part that does not read.
    pub fn from_text(s: &str) -> Result<Self, String> {
        let p: Vec<&str> = s.split(':').collect();
        if p.len() != 8 {
            return Err(format!("a place is cell:x:y:z:qw:qx:qy:qz, not {s}"));
        }
        let f = |i: usize| float(p[i]);
        Ok(Self {
            cell: hex32(p[0])?,
            origin: [f(1)?, f(2)?, f(3)?],
            rotation: [f(4)?, f(5)?, f(6)?, f(7)?],
        })
    }
}

/// What examining an object shows of its template: its name and description (string references:
/// string id, table), level, greatest health and vigor, the kingdom it belongs to, whether it is
/// a group monster, the level a player needs to use it; and of a placed portal, what may be
/// recalled to it ([`portal`] flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Facts {
    pub name: Option<(u32, u32)>,
    pub description: Option<(u32, u32)>,
    pub level: Option<i32>,
    pub max_health: Option<i32>,
    pub max_vigor: Option<i32>,
    pub faction: Option<u32>,
    pub group: bool,
    pub min_level: Option<i32>,
    /// A placed portal's flags: whether a player's portal recall returns to where it leads, and
    /// whether a summoned portal opens to it.
    pub portal: u32,
    /// A placed object only a hero may use.
    pub hero: bool,
    /// The kingdom a player must be of to use a placed object, as a description's faction names it.
    pub kingdom: Option<u32>,
    /// Its chain of entities names it nothing: its name is one its qualities record or its row
    /// holds, the one its script gives it.
    pub entities_unnamed: bool,
}

/// A portal's flags.
pub mod portal {
    /// A player who used it may recall to where it leads.
    pub const RECALL: u32 = 0x1;
    /// A player who used it may summon a portal to where it leads.
    pub const SUMMON: u32 = 0x2;
}

impl Facts {
    /// The facts as text: `key=value` pairs, `;` between.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = Vec::new();
        let r = |(s, t): (u32, u32)| format!("{s:08X}:{t:08X}");
        if let Some(n) = self.name {
            out.push(format!("name={}", r(n)));
        }
        if let Some(n) = self.description {
            out.push(format!("description={}", r(n)));
        }
        for (k, v) in [
            ("level", self.level),
            ("health", self.max_health),
            ("vigor", self.max_vigor),
            ("minlevel", self.min_level),
        ] {
            if let Some(v) = v {
                out.push(format!("{k}={v}"));
            }
        }
        if let Some(f) = self.faction {
            out.push(format!("faction={f:X}"));
        }
        if self.group {
            out.push("group=1".into());
        }
        if self.portal != 0 {
            out.push(format!("portal={:X}", self.portal));
        }
        if self.hero {
            out.push("hero=1".into());
        }
        if let Some(k) = self.kingdom {
            out.push(format!("kingdom={k:X}"));
        }
        if self.entities_unnamed {
            out.push("unnamed=1".into());
        }
        out.join(";")
    }

    /// Read the facts' text.
    ///
    /// # Errors
    /// A pair that does not read.
    pub fn from_text(s: &str) -> Result<Self, String> {
        let mut f = Self::default();
        for pair in s.split(';').filter(|p| !p.is_empty()) {
            let (k, v) = pair
                .split_once('=')
                .ok_or_else(|| format!("a fact is key=value, not {pair}"))?;
            let r = |v: &str| -> Result<(u32, u32), String> {
                let (a, b) = v
                    .split_once(':')
                    .ok_or_else(|| format!("a reference is string:table, not {v}"))?;
                Ok((hex32(a)?, hex32(b)?))
            };
            let int = |v: &str| v.parse::<i32>().map_err(|e| format!("{v}: {e}"));
            match k {
                "name" => f.name = Some(r(v)?),
                "description" => f.description = Some(r(v)?),
                "level" => f.level = Some(int(v)?),
                "health" => f.max_health = Some(int(v)?),
                "vigor" => f.max_vigor = Some(int(v)?),
                "minlevel" => f.min_level = Some(int(v)?),
                "faction" => f.faction = Some(hex32(v)?),
                "group" => f.group = v == "1",
                "portal" => f.portal = hex32(v)?,
                "hero" => f.hero = v == "1",
                "kingdom" => f.kingdom = Some(hex32(v)?),
                "unnamed" => f.entities_unnamed = v == "1",
                other => return Err(format!("an unknown fact {other}")),
            }
        }
        Ok(f)
    }
}

/// The property ids [`facts`] reads, as the data's property list numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FactIds {
    pub name: u32,
    pub description: u32,
    pub level: u32,
    pub max_health: u32,
    pub max_vigor: u32,
    pub faction: u32,
    pub group: u32,
    pub min_level: u32,
}

/// The property names [`FactIds`] stands for, in its field order.
pub const FACT_NAMES: [&str; 8] = [
    "Name",
    "Description",
    "GameplayStatistics_Level",
    "GameplayStatistics_MaxHealth",
    "GameplayStatistics_MaxVigor",
    "AI_FactionMembership",
    "NPC_IsGroupMonster",
    "Usage_MinLevel",
];

/// A template's facts: the first value of each property along its chain of entities (a derived
/// template overrides its parent).
#[must_use]
pub fn facts(template: u32, entity: &dyn Fn(u32) -> Option<Entity>, ids: &FactIds) -> Facts {
    let mut f = Facts::default();
    let mut did = template;
    for _ in 0..CHAIN_LIMIT {
        let Some(e) = entity(did) else { break };
        for p in e.properties.iter().flat_map(|c| c.iter()) {
            let int = |v: &PropertyValue| match v {
                PropertyValue::Integer(i) => Some(*i),
                PropertyValue::Enum(e) => Some(e.cast_signed()),
                _ => None,
            };
            let text = |v: &PropertyValue| match v {
                PropertyValue::StringInfo { info, .. } => Some((info.token, info.table.0)),
                _ => None,
            };
            if p.id == ids.name && f.name.is_none() {
                f.name = text(&p.value);
            } else if p.id == ids.description && f.description.is_none() {
                f.description = text(&p.value);
            } else if p.id == ids.level && f.level.is_none() {
                f.level = int(&p.value);
            } else if p.id == ids.max_health && f.max_health.is_none() {
                f.max_health = int(&p.value);
            } else if p.id == ids.max_vigor && f.max_vigor.is_none() {
                f.max_vigor = int(&p.value);
            } else if p.id == ids.faction && f.faction.is_none() {
                f.faction = int(&p.value).map(i32::cast_unsigned);
            } else if p.id == ids.min_level && f.min_level.is_none() {
                f.min_level = int(&p.value);
            } else if p.id == ids.group {
                if let PropertyValue::Bool(b) = p.value {
                    f.group |= b;
                }
            }
        }
        match (e.kind, e.object) {
            (Some(entity_kind::DERIVED), Some(o)) => did = o,
            (Some(entity_kind::CLASS), Some(o)) if o >> 24 == ENTITY_TOP => did = o,
            _ => break,
        }
    }
    f
}

impl Facts {
    /// With the name and page its properties hold where its chain of entities says none: some
    /// templates keep theirs only in their qualities record.
    #[must_use]
    pub fn named_by(mut self, props: &Props) -> Self {
        let text = |name: &str| match props.get(name) {
            Some(Prop::Str(string, table)) => Some((*string, *table)),
            _ => None,
        };
        self.name = self.name.or_else(|| text("Name"));
        self.description = self.description.or_else(|| text("Description"));
        self
    }

    /// With the name and page its qualities record holds where its chain of entities says none.
    #[must_use]
    pub fn named_by_qualities(self, q: Option<&Qualities>) -> Self {
        let entities_unnamed = self.name.is_none();
        Self {
            entities_unnamed,
            ..self.named_by(&Props::default().with_places_of(q))
        }
    }
}

/// One object of the pack: what it is and where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentObject {
    /// The world's id for a static object, which keeps it; `None` for one the server numbers.
    pub object: Option<u64>,
    /// The entity template.
    pub template: u32,
    pub description: Description,
    pub cell: u32,
    /// Where in the cell's landblock.
    pub origin: [f32; 3],
    /// The rotation, scalar first (w, x, y, z).
    pub rotation: [f32; 4],
    pub kind: Kind,
    /// A name to read the pack by (the template's English name, when the builder knew it).
    pub label: String,
    /// Where the placement came from.
    pub placed: String,
    /// Where using it takes a player (a portal's destination), if anywhere.
    pub destination: Option<Place>,
    /// What examining it shows of its template.
    pub facts: Facts,
    /// The route a placed person walks, the waypoint it sets out toward and which way it goes on
    /// (its settings unused).
    pub walks: Option<crate::movement::CampMoves>,
    /// The quest a player must hold, and where, to use it (a portal its placed instance keeps
    /// closed), over its template's.
    pub gate: Option<QuestGate>,
}

/// A quest a use needs: the quest, and the status it must be at, written as a template's
/// `Usage_RequiredQuestStatus` is (completed `0x30000000`; under way `0x10000000`, with the phase
/// in the low bits when one is needed; [`QuestGate::HAD`]: failed, completed or under way).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestGate {
    pub quest: u32,
    pub status: u32,
}

impl QuestGate {
    /// The status a gate names when any of failed, completed or under way will do.
    pub const HAD: u32 = 0;

    /// The gate as text: the quest and the status in hex, `:` between.
    #[must_use]
    pub fn to_text(&self) -> String {
        format!("{:08X}:{:08X}", self.quest, self.status)
    }

    /// Read a gate's text.
    ///
    /// # Errors
    /// Not two parts, or a part that does not read.
    pub fn from_text(s: &str) -> Result<Self, String> {
        let (q, st) = s
            .split_once(':')
            .ok_or_else(|| format!("{s}: a gate is quest:status"))?;
        Ok(Self {
            quest: hex32(q)?,
            status: hex32(st)?,
        })
    }
}

impl ContentObject {
    /// The landblock it stands in.
    #[must_use]
    pub const fn landblock(&self) -> u16 {
        (self.cell >> 16) as u16
    }
}

/// The world's objects, and the kind of player conflict its landblocks allow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContentPack {
    pub objects: Vec<ContentObject>,
    /// The landblocks that allow player conflict of some kind; any other is a peace area. Not part
    /// of the text form: the world database's areas fill it.
    pub conflict: BTreeMap<u16, Conflict>,
    /// The world's scheduled events and what they gate. Not part of the text form: the world
    /// database's events fill it.
    pub events: events::EventTable,
    /// The world's tallies and what fills, waits on and says them. Not part of the text form: the
    /// world database's tallies fill it.
    pub tallies: tallies::TallyTable,
    /// The creatures quest steps set to follow their players. Not part of the text form: the
    /// world database's steps fill it.
    pub escorts: escorts::EscortTable,
    /// The steps and gives that wait on a player's craft skills. Not part of the text form: the
    /// world database's steps and gives fill it.
    pub craft_gates: crafts::CraftGates,
    /// The steps and gives that wait on their player having an untraining under way. Not part of
    /// the text form: the world database's steps and gives fill it.
    pub untraining_gates: untraining::UntrainingGates,
    /// The steps and gives that run only for heroes. Not part of the text form: the world
    /// database's steps and gives fill it.
    pub hero_gates: heroes::HeroGates,
    /// The steps and gives that wait on their player having fought a camp's last creature to die.
    /// Not part of the text form: the world database's steps and gives fill it.
    pub fought_gates: fought::FoughtGates,
    /// The gives that move no quest and take any item of a class: the class (a script package, by
    /// number) of each, by the give's place among the quest table's gives. Not part of the text
    /// form: the world database's gives fill it.
    pub class_gives: BTreeMap<usize, u32>,
    /// The effects quest steps put on the item given them, as they hand it back: by the step's
    /// quest and key. Not part of the text form: the world database's steps fill it.
    pub given_effects: BTreeMap<(u32, String), Vec<u32>>,
    /// The quest steps that run for a player at most once in so many seconds by the calendar: the
    /// seconds, by the step's quest and key. Not part of the text form: the world database's steps
    /// fill it.
    pub step_waits: BTreeMap<(u32, String), u32>,
    /// The quest steps that pause before they say or do anything: the pause in milliseconds, by the
    /// step's quest and key. Not part of the text form: the world database's steps fill it.
    pub step_pauses: BTreeMap<(u32, String), u32>,
    /// The quests that go with another quest's holder (the fellows protecting the one who carries
    /// it): each such companion quest, by the quest it goes with. As a player's quest of that id is
    /// done, its companions under way of the player's and of each of its fellows in the world are
    /// done; as it fails or is cancelled, they fail. Not part of the text form: the world
    /// database's quests fill it.
    pub companions: BTreeMap<u32, Vec<u32>>,
    /// The levers whose pulls open doors. Not part of the text form: the world database's levers
    /// fill it.
    pub levers: levers::LeverTable,
    /// The objects that take a set of items and then open the way for a while. Not part of the
    /// text form: the world database's offerings fill it.
    pub offerings: offerings::OfferingTable,
    /// The objects usable only while every creature of a camp is dead. Not part of the text form:
    /// the world database's guarded rows fill it.
    pub guards: guards::GuardTable,
    /// The devices creatures come to attack. Not part of the text form: the world database's
    /// defense rows fill it.
    pub defenses: defenses::DefenseTable,
    /// The placed objects of which one stands at a time, moving on after each use. Not part of the
    /// text form: the world database's shifting rows fill it.
    pub shifting: shifting::ShiftTable,
    /// The placed objects that each want one item of a set, drawn at random. Not part of the text
    /// form: the world database's wanting rows fill it.
    pub wanting: wanting::WantTable,
    /// The allegiance halls' binding stones. Not part of the text form: the world database's hall
    /// rows fill it.
    pub halls: halls::HallTable,
    /// The creatures that go round places one at a time. Not part of the text form: the world
    /// database's round rows fill it.
    pub rounds: rounds::RoundTable,
    /// The placed objects and spots that harm a player who uses one or comes within its reach. Not
    /// part of the text form: the world database's hazard rows fill it.
    pub hazards: hazards::HazardTable,
    /// What each vital regains while its character is out of the world. Not part of the text form:
    /// the world database's away regeneration rows fill it.
    pub away_regen: vitals::AwayRegens,
    /// What an oath of allegiance asks besides what every oath does. Not part of the text form: the
    /// world database's oath row fills it.
    pub allegiance_oath: allegiance::Oath,
    /// How many consignments a player holds at one broker. Not part of the text form: the world
    /// database's consignments row fills it.
    pub consignments: consignments::Consignments,
}

/// The kind of player conflict a place allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Conflict {
    /// No player may fight another.
    #[default]
    Peace,
    /// Players of different kingdoms may fight, neutral players stay out of it.
    Controlled,
    /// Players of different kingdoms may fight.
    KingdomVsKingdom,
    /// Any player may fight any other.
    FreeForAll,
}

impl Conflict {
    /// The status the client is told of (1 to 4).
    #[must_use]
    pub const fn status(self) -> u32 {
        match self {
            Self::Peace => 1,
            Self::Controlled => 2,
            Self::KingdomVsKingdom => 3,
            Self::FreeForAll => 4,
        }
    }

    /// Its word, as the world database writes it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Peace => "peace",
            Self::Controlled => "controlled",
            Self::KingdomVsKingdom => "kingdom-vs-kingdom",
            Self::FreeForAll => "free-for-all",
        }
    }

    /// The kind a word names.
    #[must_use]
    pub fn from_word(w: &str) -> Option<Self> {
        [
            Self::Peace,
            Self::Controlled,
            Self::KingdomVsKingdom,
            Self::FreeForAll,
        ]
        .into_iter()
        .find(|c| c.word() == w)
    }
}

/// Property ids of the entity templates (the property list's own numbers).
pub mod property {
    /// The physical object an entity is drawn as (an entity whose object is a visual description).
    pub const LOOK: u32 = 0x4100_020B;
    /// The entity's scale.
    pub const SCALE: u32 = 0x4100_0219;
    /// The effect an object shows as it enters the world.
    pub const ENTER_FX: u32 = 0x4100_0290;
}

/// Entity kinds along a template's chain.
pub mod entity_kind {
    /// A drawable entity: its object is a visual description.
    pub const DRAWABLE: u32 = 0x4000_0001;
    /// A class template: its object is the script package.
    pub const CLASS: u32 = 0x4000_0002;
    /// A template derived from another: its object is the parent template.
    pub const DERIVED: u32 = 0x4000_0007;
}

/// The top byte of an entity template's id, and of a visual description's.
pub const ENTITY_TOP: u32 = 0x47;
pub const VISUAL_DESC_TOP: u32 = 0x1F;

/// The qualities' data id naming an object's body: the drawable entity it is drawn as.
pub const BODY: u32 = 1;

/// A template's qualities record: the entity id with `0x81` in its top byte.
#[must_use]
pub const fn qualities_id(template: u32) -> u32 {
    0x8100_0000 | (template & 0x00FF_FFFF)
}

const CHAIN_LIMIT: usize = 16;

/// Describe a template from the data files: walk its chain of entities from the template to its
/// class (the first value of each property found wins, so a derived template overrides its
/// parent; a class may lead on to another class), take the look from the drawable entity the
/// chain names (or, when it names none, the body the template's qualities record names), the
/// package from the last class, and the physics words from the qualities record.
///
/// # Errors
/// The template, an entity of its chain or its look is missing, or the chain never reaches a
/// class.
pub fn describe(
    template: u32,
    entity: &dyn Fn(u32) -> Option<Entity>,
    qualities: &dyn Fn(u32) -> Option<Qualities>,
) -> Result<Description, String> {
    let mut did = template;
    let mut look_entity = None;
    let mut enter_fx = None;
    let mut scale = None;
    let mut package = None;
    for _ in 0..CHAIN_LIMIT {
        let e = entity(did).ok_or_else(|| format!("entity {did:08X} is missing"))?;
        for p in e.properties.iter().flat_map(|c| c.iter()) {
            match (p.id, &p.value) {
                (property::LOOK, PropertyValue::DataFile(d)) => {
                    look_entity.get_or_insert(d.0);
                }
                (property::ENTER_FX, PropertyValue::Enum(v)) => {
                    enter_fx.get_or_insert(*v);
                }
                (property::SCALE, PropertyValue::Float(v)) => {
                    scale.get_or_insert(*v);
                }
                _ => {}
            }
        }
        match e.kind {
            Some(entity_kind::DERIVED) => {
                did = e
                    .object
                    .ok_or_else(|| format!("entity {did:08X} derives from nothing"))?;
            }
            // A class may name another class entity rather than its package.
            Some(entity_kind::CLASS) => match e.object {
                Some(o) if o >> 24 == ENTITY_TOP => did = o,
                o => {
                    package = o;
                    break;
                }
            },
            other => {
                return Err(format!(
                    "entity {did:08X} of kind {other:?} ends the chain of {template:08X}"
                ))
            }
        }
    }
    let package = package.ok_or_else(|| format!("the chain of {template:08X} reaches no class"))?;
    let q = qualities(qualities_id(template));
    // A template whose chain names no look (a class template placed as it is) is drawn as the
    // body its qualities record names.
    let body = q.as_ref().and_then(|q| {
        q.data_ids
            .iter()
            .find(|(k, _)| *k == BODY)
            .map(|(_, d)| d.0)
    });
    let look_did = look_entity
        .or(body)
        .ok_or_else(|| format!("{template:08X} names no look"))?;
    // The body may be a visual description itself rather than an entity drawn as one.
    let look = if look_did >> 24 == VISUAL_DESC_TOP {
        look_did
    } else {
        entity(look_did).and_then(|e| e.object).ok_or_else(|| {
            format!("the look entity {look_did:08X} of {template:08X} has no visual description")
        })?
    };
    let d = q.as_ref().and_then(|q| q.description.as_ref());
    let word = |v: Option<i32>| v.unwrap_or(0);
    let numbers = d.map_or([0; 6], |d| {
        [
            word(d.physics_type_low),
            word(d.physics_type_high),
            word(d.movement_ethereal_low),
            word(d.movement_ethereal_high),
            word(d.placement_ethereal_low),
            word(d.placement_ethereal_high),
        ]
    });
    let mut source = format!("dat entity {template:08X}, look {look_did:08X}");
    if q.is_some() {
        let _ = write!(source, ", qualities {:08X}", qualities_id(template));
    }
    Ok(Description {
        name_text: None,
        package,
        look,
        enter_fx: enter_fx.unwrap_or(0),
        scale,
        name: None,
        numbers,
        source,
    })
}

/// The pack's columns, in order.
pub const COLUMNS: [&str; NCOLS] = [
    "object",
    "template",
    "cell",
    "x",
    "y",
    "z",
    "qw",
    "qx",
    "qy",
    "qz",
    "kind",
    "label",
    "package",
    "look",
    "enter_fx",
    "scale",
    "name",
    "numbers",
    "placed",
    "described",
    "destination",
    "facts",
    "route",
    "gate",
    "name_text",
];

const NCOLS: usize = 25;

fn hex32(s: &str) -> Result<u32, String> {
    u32::from_str_radix(s, 16).map_err(|e| format!("{s}: {e}"))
}

fn float(s: &str) -> Result<f32, String> {
    s.parse::<f32>().map_err(|e| format!("{s}: {e}"))
}

impl ContentPack {
    /// The pack as text: a header line, then one tab-separated line per object.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = COLUMNS[..NCOLS].join("\t");
        out.push('\n');
        for o in &self.objects {
            let d = &o.description;
            let _ = writeln!(
                out,
                "{}\t{:08X}\t{:08X}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:X}\t{:08X}\t{:08X}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                o.object.map(|i| format!("{i:016X}")).unwrap_or_default(),
                o.template,
                o.cell,
                o.origin[0],
                o.origin[1],
                o.origin[2],
                o.rotation[0],
                o.rotation[1],
                o.rotation[2],
                o.rotation[3],
                o.kind.word(),
                o.label.replace(['\t', '\n'], " "),
                d.package,
                d.look,
                d.enter_fx,
                d.scale.map(|s| s.to_string()).unwrap_or_default(),
                d.name.map(|(s, t)| format!("{s:08X}:{t:08X}")).unwrap_or_default(),
                d.numbers.iter().map(|n| format!("{n:X}")).collect::<Vec<_>>().join(","),
                o.placed.replace(['\t', '\n'], " "),
                d.source.replace(['\t', '\n'], " "),
                o.destination.map(|p| p.to_text()).unwrap_or_default(),
                o.facts.to_text(),
                o.walks.as_ref().map(crate::movement::CampMoves::route_text).unwrap_or_default(),
                o.gate.map(|g| g.to_text()).unwrap_or_default(),
                d.name_text.as_deref().unwrap_or_default().replace(['\t', '\n'], " "),
            );
        }
        out
    }

    /// Read a pack's text.
    ///
    /// # Errors
    /// A line without its columns, or a value that does not read.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut objects = Vec::new();
        for (n, line) in text.lines().enumerate().skip(1) {
            if line.trim().is_empty() {
                continue;
            }
            let c: Vec<&str> = line.split('\t').collect();
            // A pack written before destinations, facts, routes, gates and names had fewer columns.
            if !(NCOLS - 5..=NCOLS).contains(&c.len()) {
                return Err(format!("line {}: {} columns, not {NCOLS}", n + 1, c.len()));
            }
            let at = |e: String| format!("line {}: {e}", n + 1);
            let numbers: Vec<i32> = c[17]
                .split(',')
                .map(|s| {
                    u32::from_str_radix(s, 16)
                        .map(u32::cast_signed)
                        .map_err(|e| format!("{s}: {e}"))
                })
                .collect::<Result<_, _>>()
                .map_err(at)?;
            let numbers: [i32; 6] = numbers
                .try_into()
                .map_err(|_| at("six physics words".into()))?;
            let name = if c[16].is_empty() {
                None
            } else {
                let (s, t) = c[16]
                    .split_once(':')
                    .ok_or_else(|| at("a name is string:table".into()))?;
                Some((hex32(s).map_err(at)?, hex32(t).map_err(at)?))
            };
            objects.push(ContentObject {
                object: if c[0].is_empty() {
                    None
                } else {
                    Some(u64::from_str_radix(c[0], 16).map_err(|e| at(e.to_string()))?)
                },
                template: hex32(c[1]).map_err(at)?,
                cell: hex32(c[2]).map_err(at)?,
                origin: [
                    float(c[3]).map_err(at)?,
                    float(c[4]).map_err(at)?,
                    float(c[5]).map_err(at)?,
                ],
                rotation: [
                    float(c[6]).map_err(at)?,
                    float(c[7]).map_err(at)?,
                    float(c[8]).map_err(at)?,
                    float(c[9]).map_err(at)?,
                ],
                kind: Kind::from_word(c[10]).ok_or_else(|| at(format!("kind {}", c[10])))?,
                label: c[11].to_string(),
                description: Description {
                    name_text: c.get(24).filter(|n| !n.is_empty()).map(|n| (*n).to_owned()),
                    package: hex32(c[12]).map_err(at)?,
                    look: hex32(c[13]).map_err(at)?,
                    enter_fx: hex32(c[14]).map_err(at)?,
                    scale: if c[15].is_empty() {
                        None
                    } else {
                        Some(float(c[15]).map_err(at)?)
                    },
                    name,
                    numbers,
                    source: c[19].to_string(),
                },
                placed: c[18].to_string(),
                destination: match c.get(20) {
                    Some(t) if !t.is_empty() => Some(Place::from_text(t).map_err(at)?),
                    _ => None,
                },
                facts: match c.get(21) {
                    Some(t) => Facts::from_text(t).map_err(at)?,
                    None => Facts::default(),
                },
                walks: match c.get(22) {
                    Some(t) if !t.is_empty() => {
                        Some(crate::movement::CampMoves::from_text("", t).map_err(at)?)
                    }
                    _ => None,
                },
                gate: match c.get(23) {
                    Some(t) if !t.is_empty() => Some(QuestGate::from_text(t).map_err(at)?),
                    _ => None,
                },
            });
        }
        Ok(Self {
            objects,
            conflict: BTreeMap::new(),
            events: events::EventTable::default(),
            tallies: tallies::TallyTable::default(),
            escorts: escorts::EscortTable::default(),
            craft_gates: crafts::CraftGates::default(),
            untraining_gates: untraining::UntrainingGates::default(),
            hero_gates: heroes::HeroGates::default(),
            fought_gates: fought::FoughtGates::default(),
            class_gives: BTreeMap::new(),
            given_effects: BTreeMap::new(),
            step_waits: BTreeMap::new(),
            step_pauses: BTreeMap::new(),
            companions: BTreeMap::new(),
            levers: levers::LeverTable::default(),
            offerings: offerings::OfferingTable::default(),
            guards: guards::GuardTable::default(),
            shifting: shifting::ShiftTable::default(),
            wanting: wanting::WantTable::default(),
            halls: halls::HallTable::default(),
            rounds: rounds::RoundTable::default(),
            defenses: defenses::DefenseTable::default(),
            hazards: hazards::HazardTable::default(),
            away_regen: vitals::AwayRegens::default(),
            allegiance_oath: allegiance::Oath::default(),
            consignments: consignments::Consignments::default(),
        })
    }

    /// The objects standing within `radius` landblocks of a landblock (a square), in pack order.
    pub fn near(
        &self,
        landblock: u16,
        radius: u8,
    ) -> impl Iterator<Item = (usize, &ContentObject)> + '_ {
        let (x, y) = (i32::from(landblock >> 8), i32::from(landblock & 0xFF));
        let r = i32::from(radius);
        self.objects.iter().enumerate().filter(move |(_, o)| {
            let lb = o.landblock();
            ((i32::from(lb >> 8)) - x).abs() <= r && ((i32::from(lb & 0xFF)) - y).abs() <= r
        })
    }
}

/// The icon a look gives: the icon layers of its visual description and of the descriptions it
/// extends, a layer of the nearer description taking the place of the same layer further up; in
/// layer order, each as its layer, picture and color.
#[must_use]
pub fn icon_layers(
    look: u32,
    visual: &dyn Fn(u32) -> Option<auberean_assets::visual::VisualDesc>,
) -> Vec<[u32; 3]> {
    let mut layers = BTreeMap::new();
    let mut did = look;
    for _ in 0..CHAIN_LIMIT {
        let Some(vd) = (did != 0).then(|| visual(did)).flatten() else {
            break;
        };
        for l in vd.icon.iter().flatten() {
            layers
                .entry(l.layer)
                .or_insert([l.layer, l.picture.0, l.shift_color.0]);
        }
        match vd.parent {
            Some(parent) => did = parent.0,
            None => break,
        }
    }
    layers.into_values().collect()
}

/// What one appearance table does to an icon: per key, its steps in order, each with the value it
/// starts at and the layers it changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IconTable {
    pub keys: Vec<(u32, Vec<IconStep>)>,
}

/// One step of an appearance key: the value it starts at, and the layers it changes (each its
/// layer, its picture and color, 0 for what it leaves alone).
pub type IconStep = (f32, Vec<[u32; 3]>);

/// What an appearance table and its base tables do to an icon, the base tables first. Those that
/// change no icon are left out.
#[must_use]
pub fn icon_tables(
    table: u32,
    appearance: &dyn Fn(u32) -> Option<auberean_assets::visual::Appearance>,
) -> Vec<IconTable> {
    fn gather(
        table: u32,
        appearance: &dyn Fn(u32) -> Option<auberean_assets::visual::Appearance>,
        out: &mut Vec<IconTable>,
        depth: usize,
    ) {
        let Some(t) = appearance(table) else {
            return;
        };
        if depth < CHAIN_LIMIT {
            for base in &t.base {
                gather(*base, appearance, out, depth + 1);
            }
        }
        let keys: Vec<(u32, Vec<IconStep>)> = t
            .keys
            .iter()
            .filter(|(_, sets)| sets.iter().any(|s| !s.icon_layers.is_empty()))
            .map(|(key, sets)| {
                let steps = sets
                    .iter()
                    .map(|s| {
                        let layers = s
                            .icon_layers
                            .iter()
                            .map(|l| [l.layer, l.picture.0, l.shift_color.0])
                            .collect();
                        (s.intensity, layers)
                    })
                    .collect();
                (*key, steps)
            })
            .collect();
        if !keys.is_empty() {
            out.push(IconTable { keys });
        }
    }
    let mut out = Vec::new();
    gather(table, appearance, &mut out, 0);
    out
}

/// An icon takes what an appearance key gives it at a value: in each table, the last step whose
/// value is not above it. A layer of the same number takes its picture and its color, when it has
/// them; else it goes in by its number.
pub fn apply_icon_value(icon: &mut Vec<[u32; 3]>, tables: &[IconTable], key: u32, value: f32) {
    for t in tables {
        let Some((_, steps)) = t.keys.iter().find(|(k, _)| *k == key) else {
            continue;
        };
        let picked = steps.iter().take_while(|(from, _)| value >= *from).last();
        for l in picked.iter().flat_map(|(_, layers)| layers) {
            if let Some(x) = icon.iter_mut().find(|x| x[0] == l[0]) {
                if l[1] != 0 {
                    x[1] = l[1];
                }
                if l[2] != 0 {
                    x[2] = l[2];
                }
            } else {
                let at = icon.iter().position(|x| x[0] > l[0]).unwrap_or(icon.len());
                icon.insert(at, *l);
            }
        }
    }
}

/// The root part groups of looks: a creature's or a player's, and an object's.
pub const ROOT_GROUPS: [u32; 2] = [0x8100_0001, 0x4000_0001];

/// The body a look gives: its root part group's setup's radius and height (`setup` reads them),
/// times the first scale up its chain of visual descriptions (its height's).
#[must_use]
pub fn look_body(
    look: u32,
    visual: &dyn Fn(u32) -> Option<auberean_assets::visual::VisualDesc>,
    setup: &dyn Fn(u32) -> Option<(f32, f32)>,
) -> Option<[f32; 2]> {
    let (root, z) = look_setup(look, visual)?;
    let (r, h) = setup(root)?;
    Some([r * z, h * z])
}

/// The setup a look's body is made of (its root part group's) and the first scale up its chain of
/// visual descriptions (its height's; 1 when none sets one).
#[must_use]
pub fn look_setup(
    look: u32,
    visual: &dyn Fn(u32) -> Option<auberean_assets::visual::VisualDesc>,
) -> Option<(u32, f32)> {
    let mut did = look;
    let mut scale = None;
    let mut root = None;
    for _ in 0..CHAIN_LIMIT {
        let Some(vd) = (did != 0).then(|| visual(did)).flatten() else {
            break;
        };
        if scale.is_none() {
            scale = vd.scale.map(|s| s.z);
        }
        if root.is_none() {
            root = vd
                .part_groups
                .iter()
                .flatten()
                .find(|(k, g)| ROOT_GROUPS.contains(k) && g.setup.is_some())
                .and_then(|(_, g)| g.setup);
        }
        match vd.parent {
            Some(parent) => did = parent.0,
            None => break,
        }
    }
    Some((root?.0, scale.unwrap_or(1.0)))
}
