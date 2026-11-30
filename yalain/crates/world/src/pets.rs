//! Pets: the creatures a player's skills summon to fight beside it, their orders and their end.
//!
//! **What makes what** is the world's: a `[[pet]]` row names the template, flags and fighting numbers
//! of what an effect or a contract makes, a `[[pet_limit]]` row what a skill allows. The class, the
//! lifetime and the icon are the effect's and the skill's own, what a pet can do its template's
//! skills. A pet effect with no row tells its user the summoning fails, and the operator's log why.
//!
//! **Summoned** as a summoning skill's use ends: the player is told of its new pet (its id, its
//! kind's name, the skill's icon, and its data: no time left in the world, its class, its flags),
//! and the pet appears two meters from its owner, naming it as its summoner, moving at 1.75 times
//! the faster of its kind's own velocity scale and its owner's. Its level is its owner's rating in
//! the skill; its vigor twenty times that (or its kind's own for each level), its health its kind's
//! at that level. It is of its
//! owner's kingdom (an owner in none: the neutral one), in its description and its physics type,
//! and passes through what its owner would where it stands: its owner's movement ethereality for
//! the pet's own landblock, with a bit of its own; walking into a landblock of another status, it
//! tells everyone who knows it its new one. A summoning skill
//! is refused (the client writes "You have too many pets to use that skill.") to an owner who has
//! as many live pets of a class as the skill allows; a pet counts toward every class it shares a bit
//! with, and others do not count. Aimed at a creature, its pet appears beside it and goes after it.
//! Outdoors a pet is set down on the ground where it appears, or is put beside its owner, unless
//! its owner stands on something above the ground there, whose height it takes; indoors it takes
//! its owner's height, or that of what it was aimed at.
//!
//! **Its aura**: a skill of its template's that puts an aura on its user has the pet hold that aura
//! from as it appears, pulsing at its level: at once, soon after, then a couple of minutes apart.
//! Its pulses reach its owner and its owner's fellows within the aura's range of the pet, as records
//! from the pet, and never put on anything that harms. Those records go when the pet does.
//!
//! **What it keeps up**: a skill of its template's aimed at itself or at its summoner, and never at
//! a monster, that puts on only what lasts and harms no one, it uses on itself or its owner (in the
//! world, alive, out of portal space and within the skill's reach) whenever that one no longer holds
//! it from the pet, in place of an attack, cast at its level. No one else is reached.
//!
//! **Effects on it**: a skill aimed at pets lands on its user's own, of the class it names, and never
//! harms it. What it leaves there can open one of the pet's attacks and bar another, as each attack
//! says. A pet whose template's skills include no attack takes no order to attack and fights nothing.
//!
//! **Orders** (the pet window's, and `/pet`): a mode is echoed back, pet and mode, and kept; a
//! name is kept in the written form of names and shown as "Name (kind)", to the owner as the pet's
//! name and to everyone as the pet's own (nothing new is shown when the name is the one it has);
//! an attack sends every pet after the target unless the target is more than 32 m from the owner
//! ("You are too far away from the target to order your pets to attack it."), with no answer; a
//! return calls every pet back, dropping its fight until it is with its owner again; a death order
//! (one pet, or all) kills the pet. Attacks and returns run up a debt of a second each that drains
//! a second a second: one ordered with more than five seconds owed is refused ("You have executed
//! too many pet commands recently. ...", with the debt past five as the wait). A heal has every
//! pet that tends its owner tend it, whatever its health, and a buff every pet that keeps a buff on
//! its owner put it on again, though the owner still holds it: each once, as soon as its own wait
//! allows (its turn to tend, its next swing), with no answer; a pet that does neither for its owner
//! takes no notice. An order a pet still waiting takes is spent when its wait is over, whether or
//! not it could then reach its owner.
//!
//! **Behavior**, by the pet's mode (a new pet supports its owner): every three seconds a pet not
//! fighting plans its way to three meters from where its owner then stands (so it trails a running
//! owner), and one more than 100 m away is put beside its owner; a supporting pet takes on what its
//! owner attacks (and, fighting another, turns to it about two times in three), a protective one
//! what goes after its owner, a self-defending one what strikes
//! it, each only a creature it sees ([`crate::ai::sees`]). A pet that goes into a fight while still
//! on its way to its owner is told its kind's own speed as it does. In a fight it closes to its
//! attacks' reach and attacks about once a second, with one of its attacks that reach its target,
//! all alike or as its kind weighs them, only while it sees its target: out of its sight it closes
//! in (a pet that stays waits), and with no way to it lets it go five seconds on. Its missile at a
//! creature gone out of its sight as it flies meets what stands between them and misses; after a
//! missile that did not land (its target gone, or out of its sight) it draws among all its attacks,
//! and closes in to use one drawn that does not reach. A
//! creature a pet strikes fights the pet: at once when it fought nothing, and turning from another
//! three times in five. What its skill puts on a target goes on what its strike reaches, cast by the
//! pet at its level, on a creature its owner may harm and on nothing else; of a change over time its
//! strikes keep one running. A skill with no blow that makes another pet it fires at what it takes
//! on, at the skill's own pace, while its owner may have more. A pet whose kind ends on its strike
//! (a trap) attacks once: it ends as that strike lands, after what the strike carries, hit or not.
//! An attack whose targets include its user and whose hook has an area is used where the pet stands,
//! wherever its target is: it falls on the creatures its owner may harm within its radius of the pet,
//! and as it lands its skill's user effects go on the pet, which attacks again only after. A pet whose
//! kind pays its attacks' vigor uses only those it can pay for, its vigor coming back at its kind's
//! rate; with none it can pay for, it waits.
//!
//! **Players.** A pet fights a player only as its owner may harm that player
//! ([`crate::combat::may_attack_player`], its owner standing in for it): a supporting pet one its
//! owner hurts, a protective one a player that hurts its owner, a self-defending one a player that
//! hurts it (2017: a pet struck by a player struck back, 69 told as PK damage). It fights one with
//! its strikes alone, as it fights a creature, and its hit is the pet's at its level less the
//! player's armor against it, a third of what is left, as a player's hit on another is
//! ([`crate::pvp`]), told and kept as PK damage, its owner's; so is its harm toward kingdom points,
//! and its kill of a player ([`crate::pk_points`]). Its skills put nothing on a player.
//!
//! **The end**: killed, ordered to die, or with its owner's death (in the owner's death tick), the
//! pet falls as a creature does and is taken off its owner's list, in one tick (its physics type
//! as it dies its own, kingdom and all, with the dead bit); its corpse comes a
//! second and a half later and its body leaves three seconds after that. An owner leaving the
//! world takes its pets out of the world with it (nothing more sent to the owner). A pet goes with
//! its owner through portals, except one that stays where it is made.

use std::collections::{BTreeMap, HashMap};

use auberean_protocol::physics::ObjectPosition;
use auberean_protocol::physics::Scale as ScaleEvent;
use auberean_protocol::quality::VisualQuality;
use auberean_protocol::text::StringInfo;
use auberean_protocol::types::ObjectStamp;
use auberean_protocol::ServerMessage;
use auberean_script::args::Arg;
use auberean_script::native_object::TextInfo;
pub use yalain_content::{PetHire, PetKind, PetTends, PetWhom};
use yalain_net::{ConnId, ServerNet};
use yalain_store::{Store, StoredPosition};

use crate::calls::Value;
use crate::graph::{Builder, Slot};
use crate::missiles::AttackSkill;
use crate::rules::Outcome;
use crate::things::{Creature, Kind, Mode, Thing};
use crate::{progress, session, Clock, Server};

/// The pets' calls.
pub mod function {
    /// The server's: a pet added to the player's list, one removed, its mode, its name.
    pub const ADD: u32 = 0x8200_001B;
    pub const REMOVE: u32 = 0x8200_001A;
    pub const UPDATE_MODE: u32 = 0x8200_0035;
    pub const UPDATE_NAME: u32 = 0x8200_0034;
    /// The client's: attack a target, come back, take a mode, die (0: all pets), take a name,
    /// heal its owner, buff its owner.
    pub const ATTACK: u32 = 0x8212_0041;
    pub const RETURN: u32 = 0x8212_0038;
    pub const MODE: u32 = 0x8212_0037;
    pub const DIE: u32 = 0x8212_003B;
    pub const NAME: u32 = 0x8212_003A;
    pub const HEAL: u32 = 0x8212_0046;
    pub const BUFF: u32 = 0x8212_003F;
}

/// The texts of pets (string id, table).
pub mod text {
    pub const TOO_FAR: (u32, u32) = (0x795F_14C6, 0x2500_000B);
    pub const TOO_MANY: (u32, u32) = (0x0B95_CBF8, 0x2500_000B);
    /// The seconds to wait, a variable of the too-many text (a number shown with one digit).
    pub const WAIT_VAR: u32 = 0xA926_6C50;
    pub const WAIT_DIGITS: u16 = 1;
    /// "Name (kind)": the chosen name and the kind's name.
    pub const NAMED: (u32, u32) = (0xBA35_9CD7, 0x2500_0011);
    pub const NAME_VAR: u32 = 0x9274_24E8;
    pub const KIND_VAR: u32 = 0xAC50_A4E8;
    /// "The summoning fails."
    pub const SUMMONING_FAILS: (u32, u32) = (0xA5AC_6CBF, 0x2500_0CE5);
    /// "That pet name is too long."
    pub const NAME_TOO_LONG: (u32, u32) = (0x9353_92A2, 0x2500_000B);
    /// "That pet name is not allowed."
    pub const NAME_NOT_ALLOWED: (u32, u32) = (0x3C48_5626, 0x2500_000B);
}

/// Why a summoning skill is refused: its user has as many pets of the class as it allows.
pub const TOO_MANY_PETS: u32 = 30_042;

/// The package of a pet's data, and the time left in the world it carries (none: -1).
pub const PET_DATA: u16 = 0x12C;
pub const NO_TIME_LEFT: f64 = -1.0;

/// The visual quality of an object's name.
pub const NAME_QUALITY: u32 = 256;

/// A pet's velocity scale over the faster of its kind's and its owner's (2017: 1.75 times; the
/// Lasher, whose kind's is 2, 3.5 on every object made).
pub const VELOCITY_FACTOR: f32 = 1.75;
/// A pet's acceleration scale over its velocity scale (2017: 0.857, 22,006 of 22,011 moves).
pub const ACCELERATION_FACTOR: f32 = 6.0 / 7.0;

/// How far from its owner a pet appears, in meters (2017: a median 2.0 for every kind).
pub const APPEARS_AWAY: f32 = 2.0;

/// How far above the ground under it an owner stands on something there (a bridge, a roof), in
/// meters, so that a pet set down beside it takes its height (2017: of 33 pets made outdoors on a
/// slope, 28 owners within 0.05 m of the ground, whose pets stood on the ground, 27 of them within
/// 0.3 m; 5 owners 3.6 m or more above it, whose pets took their height to 0.14 m).
pub const ON_SOMETHING: f32 = 1.0;

/// The template property of a kind's own velocity scale.
pub const KIND_VELOCITY: &str = yalain_content::props::creature_property::VELOCITY_SCALE;

/// A pet's vigor per level of its summoner's rating (2017: exactly 20 times, 4 of 4).
pub const VIGOR_PER_LEVEL: i32 = 20;

/// How many pets an owner may have at once whatever its skills allow, so a skill that allows any
/// number stays within reason. This server's own: 2017 shows no owner near it.
pub const MOST_PETS: usize = 16;

/// The flags of what a pet does by itself.
pub mod flag {
    /// It takes on what goes after its owner.
    pub const DEFEND_MASTER: u32 = 0x4;
    /// It takes on what its owner attacks.
    pub const SUPPORT_MASTER: u32 = 0x8;
    /// It fights back what strikes it.
    pub const SELF_DEFENDING: u32 = 0x10;
    /// It takes on, unbidden, the nearest creature within its reach.
    pub const AGGRESSIVE: u32 = 0x20;
    /// Taking on creatures unbidden, it picks the weakest within its reach (Opportunistic).
    pub const OPPORTUNISTIC: u32 = 0x1000;
    /// Taking on creatures unbidden, it picks the strongest within its reach (Courageous).
    pub const COURAGEOUS: u32 = 0x2000;
    /// It is put beside its owner when too far.
    pub const TELEPORT_TO_MASTER: u32 = 0x40;
    /// The flags a mode sets.
    pub const BEHAVIOR: u32 = 0x703C;
}

/// The behavior flags of a mode (the client's own table of modes).
#[must_use]
pub fn mode_flags(mode: u32) -> u32 {
    match mode {
        0x4000_0001 => 0x4,
        0x4000_0002 => 0x8,
        0x4000_0003 => 0xC,
        0x4000_0004 => 0x14,
        0x4000_0006 => 0x18,
        0x20 => 0x38,
        0x1000 => 0x1030,
        0x2000 => 0x2030,
        0x4000 => 0x4000,
        m if m & 0x20 != 0 => 0x20,
        _ => 0,
    }
}

/// What a pet has been told to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Keep near its owner and take on what its mode has it take on.
    Follow,
    /// Come back to its owner, leaving any fight, until it is with it again.
    Return,
}

/// How long a pet must have neither seen its target nor found a way to it for it to let the target
/// be, in seconds (authored: long enough for a few more searches, a second apart).
pub const NO_WAY_GIVE_UP_AFTER: f64 = 5.0;

/// One pet.
#[derive(Debug, Clone, PartialEq)]
pub struct Pet {
    pub id: u64,
    /// Its owner (a character id).
    pub owner: u64,
    pub template: u32,
    pub class: u32,
    /// Its flags: what it does by itself (its mode's), and the rest its kind's.
    pub flags: u32,
    /// Its mode, as last set (0: never set).
    pub mode: u32,
    /// The name its owner gave it, in the written form.
    pub name: Option<String>,
    pub order: Order,
    /// When it next plans its way to its owner (world seconds), and where it is going.
    pub next_plan: f64,
    pub goal: Option<StoredPosition>,
    /// Its kind's pet effect.
    pub effect: u32,
    /// What its owner last hurt, which a supporting pet takes on.
    pub assist: Option<u64>,
    /// When it may next tend.
    pub next_tend: f64,
    /// Its owner has ordered it to tend it, or to put its buff on it again, and it has not yet.
    pub asked_tend: bool,
    pub asked_buff: bool,
    /// Its last missile did not land: its target was gone by then, or the ground stood between them.
    pub missed: bool,
    /// The attack it is closing in to use, drawn when it was out of that attack's reach.
    pub closing: Option<u32>,
    /// For a pet that pays its attacks' vigor: when it last paid, and the vigor it had left (none:
    /// it has never paid, and is full).
    pub vigor: Option<(f64, f32)>,
    /// What it turns to from the creature it fights, its owner having hurt that, and when (world
    /// seconds): its next think.
    pub turn_to: Option<(u64, f64)>,
}

/// Every pet in the world, each owner's debt of orders, and the kinds of pet the world makes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pets {
    pub by_id: BTreeMap<u64, Pet>,
    /// Each owner's debt of orders in seconds, as of a world second.
    pub owed: HashMap<u64, (f64, f64)>,
    /// Pets told of whose summoning failed, by their owners (taken off the owner's list as the use
    /// ends).
    pub failed: BTreeMap<u64, u64>,
    /// What each pet not yet out goes after as it appears.
    pub goes_after: BTreeMap<u64, u64>,
    /// The kinds of pet, by the effect (or the contract's template) that names them.
    pub kinds: BTreeMap<u32, PetKind>,
    /// What each summoning skill allows its user: as many as this of pets of these classes. A pet
    /// counts toward every listed class it shares a bit of class with.
    pub limits: BTreeMap<u32, Vec<(usize, u32)>>,
}

impl Pets {
    /// A world's rows become the kinds and limits it knows, in place of all it knew before: the kinds
    /// its `[[pet]]` rows, by the effect (or the contract's template) that names them, the limits its
    /// `[[pet_limit]]` rows. A world with no `[[pet]]` rows makes no pets.
    pub fn take_world_rows(
        &mut self,
        kinds: impl IntoIterator<Item = PetKind>,
        limits: impl IntoIterator<Item = (u32, Vec<(usize, u32)>)>,
    ) {
        self.kinds = kinds.into_iter().map(|k| (k.effect, k)).collect();
        self.limits = limits.into_iter().collect();
    }

    /// Rows take their place among the kinds and limits it knows, beside those it has.
    pub fn read_rows(
        &mut self,
        kinds: impl IntoIterator<Item = PetKind>,
        limits: impl IntoIterator<Item = (u32, Vec<(usize, u32)>)>,
    ) {
        self.kinds.extend(kinds.into_iter().map(|k| (k.effect, k)));
        self.limits.extend(limits);
    }

    /// The kind of pet an effect summons, when the world knows it.
    #[must_use]
    pub fn kind_of(&self, effect: u32) -> Option<&PetKind> {
        self.kinds.get(&effect)
    }

    /// Is an item of this template a contract that hires a mercenary? (A kind only items' uses make
    /// has terms too, and is none.)
    #[must_use]
    pub fn is_contract(&self, template: u32) -> bool {
        self.kinds
            .get(&template)
            .is_some_and(|k| k.hire.is_some() && k.item_effects.is_empty())
    }

    /// The pets of an owner, in the order they were summoned.
    #[must_use]
    pub fn of(&self, owner: u64) -> Vec<u64> {
        self.by_id
            .values()
            .filter(|p| p.owner == owner)
            .map(|p| p.id)
            .collect()
    }

    /// Is this object a pet?
    #[must_use]
    pub fn is_pet(&self, id: u64) -> bool {
        self.by_id.contains_key(&id)
    }

    /// How many live pets an owner has that share a bit of these classes.
    #[must_use]
    pub fn of_class(&self, owner: u64, classes: u32) -> usize {
        self.by_id
            .values()
            .filter(|p| p.owner == owner && p.class & classes != 0)
            .count()
    }
}

/// A pet's data: no time left in the world, its class, its flags.
fn pet_data(class: u32, flags: u32) -> Arg {
    let mut b = Builder::new();
    b.object(
        PET_DATA,
        &[Slot::Time(NO_TIME_LEFT), Slot::Int(class), Slot::Int(flags)],
    );
    Arg::Object(b.graph())
}

/// The call telling a player of a new pet: its id, its name, its icon, its data.
#[must_use]
pub fn added(pet: u64, name: TextInfo, icon: u32, class: u32, flags: u32) -> ServerMessage {
    session::call(
        function::ADD,
        &[
            pet_data(class, flags),
            Arg::Int(icon),
            crate::chat::text_arg(name),
            Arg::LongInt(pet),
        ],
    )
    .expect("a pet packs")
}

/// The call taking a pet off its owner's list.
#[must_use]
pub fn removed(pet: u64) -> ServerMessage {
    session::call(function::REMOVE, &[Arg::LongInt(pet)]).expect("a pet packs")
}

/// The call telling a player its pet's mode.
#[must_use]
pub fn mode_update(pet: u64, mode: u32) -> ServerMessage {
    session::call(function::UPDATE_MODE, &[Arg::Int(mode), Arg::LongInt(pet)]).expect("packs")
}

/// The call telling a player its pet's name.
#[must_use]
pub fn name_update(pet: u64, name: TextInfo) -> ServerMessage {
    session::call(
        function::UPDATE_NAME,
        &[crate::chat::text_arg(name), Arg::LongInt(pet)],
    )
    .expect("a name packs")
}

/// The name a pet's template gives it, as a text reference (string id, table): the one its
/// description is given, else the template's own (the pet list names the kind by it).
#[must_use]
pub fn template_name(t: &yalain_content::Template) -> Option<(u32, u32)> {
    t.description.name.or(t.facts.name)
}

/// A pet's name as shown: "Name (kind)", the chosen name as it is written, the kind's name.
#[must_use]
pub fn shown_name(chosen: &str, kind: (u32, u32)) -> TextInfo {
    let literal = TextInfo {
        has_literal: 1,
        literal: Some(chosen.encode_utf16().collect()),
        ..TextInfo::default()
    };
    progress::text_with(
        text::NAMED,
        vec![
            progress::nested(text::KIND_VAR, progress::text(kind)),
            progress::nested(text::NAME_VAR, literal),
        ],
    )
}

/// The written form of a name a player gives its pet (the written form of names: trimmed, each
/// letter a capital after anything but a letter and small after a letter).
#[must_use]
pub fn written(typed: &str) -> String {
    let units: Vec<u16> = typed.encode_utf16().collect();
    let (w, _) = auberean_text::names::format_for_audience(&units);
    String::from_utf16_lossy(&w)
}

/// A string reference as an object's name carries it (its nested references and literals).
#[must_use]
pub fn string_info(t: &TextInfo) -> StringInfo {
    use auberean_protocol::text::{Variable, VariableValue, WideString};
    use auberean_script::native_object::VariableValue as V;
    StringInfo {
        string_id: t.string_id,
        table_id: t.table,
        variable_count: i16::try_from(t.count).unwrap_or(0),
        has_literal: t.has_literal,
        literal: t.literal.clone().map(WideString),
        variables: t
            .variables
            .iter()
            .filter_map(|v| {
                let value = match &v.value {
                    V::Nested(n) => VariableValue::Nested(Box::new(string_info(n))),
                    V::Word(w) => VariableValue::Word(*w),
                    V::Long(l) => VariableValue::Long(*l),
                    _ => return None,
                };
                Some(Variable {
                    id: v.id,
                    kind: v.kind,
                    value,
                })
            })
            .collect(),
    }
}

/// The world connection of a character in the world.
fn conn_of<S: Store>(s: &Server<S>, character: u64) -> Option<ConnId> {
    s.players
        .iter()
        .find(|(_, p)| p.character == character)
        .map(|(c, _)| *c)
}

/// Is a skill's use refused because its user has as many pets of a class as it allows?
#[must_use]
pub fn too_many<S: Store>(s: &Server<S>, owner: u64, skill: u32, effects: &[u32]) -> bool {
    let summons = effects.iter().any(|e| {
        matches!(
            s.effect_table.get(*e).map(|d| &d.kind),
            Some(crate::effect_defs::Kind::Pet { .. })
        )
    });
    if !summons {
        return false;
    }
    let limited = s.pets.limits.get(&skill).is_some_and(|limits| {
        limits
            .iter()
            .any(|(most, classes)| s.pets.of_class(owner, *classes) >= *most)
    });
    limited || s.pets.of(owner).len() >= MOST_PETS
}

/// The skills a player can train that summon what the world has no kind of pet for.
#[must_use]
pub fn skills_with_no_kind<S: Store>(s: &Server<S>) -> Vec<u32> {
    let trainable = s
        .skill_table
        .skills
        .iter()
        .filter(|(_, d)| d.flags & 1 != 0);
    trainable
        .filter(|(_, d)| {
            d.usage.as_ref().is_some_and(|u| {
                u.user_effects.iter().chain(&u.target_effects).any(|e| {
                    matches!(
                        s.effect_table.get(*e).map(|d| &d.kind),
                        Some(crate::effect_defs::Kind::Pet { .. })
                    ) && s.pets.kind_of(*e).is_none()
                })
            })
        })
        .map(|(id, _)| *id)
        .collect()
}

/// A summoning: of which skill and effect, at what rating.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summoning {
    pub skill: u32,
    pub effect: u32,
    pub rating: f32,
    /// Where it is made (none: before its owner), and what it goes after at once.
    pub at: Option<StoredPosition>,
    pub after: Option<u64>,
}

/// A summoning skill's use ends with its pet effect: the player is told of each new pet, which
/// appears with [`appear`] once the use's end is told. A summoning that can't make what it names
/// is told as one that fails. Returns the pets.
pub fn summon<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    what: Summoning,
    clock: Clock,
) -> Vec<u64> {
    let (class, seconds) = match s.effect_table.get(what.effect).map(|d| d.kind.clone()) {
        Some(crate::effect_defs::Kind::Pet { class, lifetime }) => (
            class,
            lifetime.at(what.rating).filter(|x| *x > 0.0).map(f64::from),
        ),
        _ => return Vec::new(),
    };
    let icon = s.skill_table.skills.get(&what.skill).map_or(0, |d| d.icon);
    let Some(kind) = s.pets.kind_of(what.effect).cloned() else {
        tracing::warn!(
            skill = what.skill,
            effect = format_args!("{:08X}", what.effect),
            "a summoning names a pet this world has no [[pet]] row for: it fails"
        );
        s.unhandled
            .note(format!("a pet effect {:08X} with no row", what.effect));
        return vec![fails(s, net, world, (0, 0), (icon, class, 0))];
    };
    let owner_at = s.players.get(&world).map(|p| p.position);
    let spot = what.at.or_else(|| {
        (kind.made > 1)
            .then(|| owner_at.map(|o| beside(&o)))
            .flatten()
    });
    // Set down beside its owner, or beside what it was aimed at.
    let by = owner_at.filter(|_| what.at.is_none());
    let mut made = Vec::new();
    for n in 0..kind.made {
        let at = spot.map(|at| set_down(s, around(&at, n, kind.made), by.as_ref()));
        let about = (class, icon, seconds);
        let pet = summon_kind(s, net, world, &kind, about, (what.rating, at), clock);
        made.extend(pet);
    }
    if let Some(target) = what.after {
        s.pets.goes_after.extend(made.iter().map(|p| (*p, target)));
    }
    made
}

/// A quest's escort of a kind appears for a player, of a class and with an icon, at a level, to
/// stay until its quest no longer wants it; it is set down beside its player, and appears with
/// [`appear`]. None where its kind can't be made there (its template no creature, or it can't be
/// set down indoors), with nothing told.
pub fn escort<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kind: &PetKind,
    (class, icon): (u32, u32),
    level: f32,
    clock: Clock,
) -> Option<u64> {
    let owner_at = s.players.get(&world).map(|p| p.position)?;
    let at = beside_owner(s, &owner_at);
    let creature = s
        .catalog
        .get(kind.template)
        .and_then(|t| yalain_content::CreatureStats::from_props(&t.props))
        .is_some();
    if !creature || (kind.outdoors_only && crate::presence::indoors(at.cell)) {
        tracing::warn!(
            template = format_args!("{:08X}", kind.template),
            "an escort's template can't be made a creature here: nothing follows"
        );
        return None;
    }
    summon_kind(
        s,
        net,
        world,
        kind,
        (class, icon, None),
        (level, Some(at)),
        clock,
    )
}

/// Told of, then "The summoning fails.", and taken off the list as the use ends (2017: 8 of 8).
fn fails<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    name: (u32, u32),
    (icon, class, flags): (u32, u32, u32),
) -> u64 {
    let owner = s.players.get(&world).map_or(0, |p| p.character);
    let id = s.things.new_id();
    progress::private(
        net,
        world,
        &added(id, progress::text(name), icon, class, flags),
    );
    progress::private(
        net,
        world,
        &crate::chat::show_text(1, progress::text(text::SUMMONING_FAILS)),
    );
    s.pets.failed.insert(id, owner);
    id
}

/// One of `of` places about a spot (the spot itself when it is the only one).
fn around(at: &StoredPosition, n: u32, of: u32) -> StoredPosition {
    if of < 2 {
        return *at;
    }
    #[allow(clippy::cast_precision_loss)]
    let a = (n as f32) * std::f32::consts::TAU / (of as f32);
    let (dx, dy) = (
        MADE_AROUND * dereth_primitives::num::math::sinf(a),
        MADE_AROUND * dereth_primitives::num::math::cosf(a),
    );
    moved(at, dx, dy)
}

/// A spot so far off another, in its cell or the outdoor cell it falls in.
fn moved(at: &StoredPosition, dx: f32, dy: f32) -> StoredPosition {
    let (cell, x, y) = if crate::presence::indoors(at.cell) {
        (at.cell, at.origin[0] + dx, at.origin[1] + dy)
    } else {
        crate::spawn::outdoor(at.cell >> 16, at.origin[0] + dx, at.origin[1] + dy)
    };
    StoredPosition {
        cell,
        origin: [x, y, at.origin[2]],
        rotation: at.rotation,
    }
}

/// How far from their spot pets made together stand, in meters (their effect's own number).
pub const MADE_AROUND: f32 = 2.0;

/// A pet of a kind appears for a player: of a class, with an icon, for so many seconds when it does
/// not stay until it is killed. Returns the pet.
fn summon_kind<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kind: &PetKind,
    (class, icon, seconds): (u32, u32, Option<f64>),
    (rating, place): (f32, Option<StoredPosition>),
    clock: Clock,
) -> Option<u64> {
    let (owner, owner_at) = s.players.get(&world).map(|p| (p.character, p.position))?;
    let name = s
        .catalog
        .get(kind.template)
        .and_then(template_name)
        .unwrap_or_default();
    let level = dereth_primitives::num::to_i32(rating.round()).max(1);
    let made = s.catalog.get(kind.template).cloned().and_then(|template| {
        let mut props = template.props.clone();
        props.set(
            yalain_content::props::creature_property::LEVEL,
            yalain_content::Prop::Int(i64::from(level)),
        );
        let stats = yalain_content::CreatureStats::from_props(&props)?;
        Some((template, props, stats))
    });
    let at = place.unwrap_or_else(|| beside_owner(s, &owner_at));
    if made.is_none() {
        tracing::warn!(
            template = format_args!("{:08X}", kind.template),
            "a summoning's template is not one the world describes as a creature: it fails"
        );
    }
    let Some((template, props, mut stats)) =
        made.filter(|_| !kind.outdoors_only || !crate::presence::indoors(at.cell))
    else {
        return Some(fails(s, net, world, name, (icon, class, kind.flags)));
    };
    if let Some(h) = kind.health_at(level) {
        stats.max_health = h.max(stats.max_health);
    }
    if let Some(p) = s.players.get(&world) {
        stats.max_health = dereth_primitives::num::to_i32_f64(
            (f64::from(stats.max_health) * crate::combat_perks::pet_health(s, p)).round(),
        );
    }
    stats.max_vigor = kind.vigor_per_level.unwrap_or(VIGOR_PER_LEVEL) * level;
    let own = props.float(KIND_VELOCITY).unwrap_or(1.0);
    let velocity = VELOCITY_FACTOR * own.max(crate::effects::player_speed(s, world).0);
    let id = s.things.new_id();
    progress::private(
        net,
        world,
        &added(id, progress::text(name), icon, class, kind.flags),
    );
    let now = clock.local.0;
    let mut t = Thing::of(id, &template, Kind::Creature);
    t.at = Some(at);
    if let Some((k, ethereal)) = of_owners_kingdom(s, owner, at.cell) {
        t.kingdom = Some(k);
        t.description.numbers[PHYSICS] =
            t.description.numbers[PHYSICS] & !KINGDOM_BITS | crate::kingdoms::bit(k);
        t.description.numbers[ETHEREAL] = ethereal;
    }
    t.heading_motion = u32::from(crate::world::heading_of_rotation(owner_at.rotation)) << 24
        | crate::world::IDLE_MOTION;
    t.max_health = stats.max_health;
    t.health = stats.max_health;
    t.max_vigor = stats.max_vigor;
    t.vigor = stats.max_vigor;
    t.fresh = true;
    t.summoner = Some(owner);
    t.velocity_scale = Some(velocity);
    t.creature = Some(Creature {
        stats,
        camp: None,
        home: at,
        mode: Mode::Idle,
        target: None,
        next_attack: now,
        next_wander: f64::INFINITY,
        next_idle: f64::INFINITY,
        moving_to: None,
        wander_to: None,
        blocked: 0,
        way: crate::ai::Way::default(),
        damage_by: Vec::new(),
        taken_by: Vec::new(),
        unreached: Vec::new(),
        ranged: false,
        closing: None,
        barred: Vec::new(),
        next_look: f64::INFINITY,
        lost_since: None,
        sight: None,
        joining: None,
        opening: None,
        harm: Vec::new(),
        taunts: Vec::new(),
        considered: f64::NEG_INFINITY,
        target_since: now,
        kin_helped: None,
        weapons: Vec::new(),
        weapon_count: 1,
        patrol: None,
        actions: 0,
        in_sight: Vec::new(),
        victory_until: None,
        idle_until: f64::NEG_INFINITY,
        after_idle: None,
        last_blow: f64::NEG_INFINITY,
        next_vigor_step: f64::NEG_INFINITY,
        home_after: f64::NEG_INFINITY,
        lost_interest: Vec::new(),
    });
    let holds = held_auras(s, &t);
    s.things.insert(t);
    s.pets.by_id.insert(
        id,
        Pet {
            id,
            owner,
            template: kind.template,
            class,
            flags: kind.flags,
            mode: 0,
            name: None,
            order: Order::Follow,
            next_plan: now + PLAN_EVERY,
            goal: None,
            effect: kind.effect,
            assist: None,
            next_tend: now,
            asked_tend: false,
            asked_buff: false,
            missed: false,
            closing: None,
            vigor: None,
            turn_to: None,
        },
    );
    if let Some(seconds) = seconds {
        s.after(clock, seconds, crate::Timer::PetExpires { pet: id });
    }
    for aura in holds {
        let pulse = crate::Timer::PetAura {
            pet: id,
            aura,
            second: true,
        };
        s.after(clock, 0.0, pulse);
    }
    Some(id)
}

/// The auras a pet holds from as it appears: those its template's skills put on their user.
pub(crate) fn held_auras<S: Store>(s: &Server<S>, t: &Thing) -> Vec<u32> {
    let Some(stats) = t.creature.as_ref().map(|c| &c.stats) else {
        return Vec::new();
    };
    stats
        .skills
        .iter()
        .filter_map(|(skill, _)| s.skill_table.skills.get(skill))
        .filter_map(|d| d.usage.as_ref())
        .flat_map(|u| u.user_effects.iter().copied())
        .filter(|e| crate::effects::is_aura(s, *e))
        .collect()
}

/// An aura a pet holds pulses, and pulses again a while later, for as long as the pet is alive.
pub fn aura_pulses<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    (pet, aura, second): (u64, u32, bool),
    clock: Clock,
) {
    let Some(owner) = s.pets.by_id.get(&pet).map(|p| p.owner) else {
        return;
    };
    let Some(t) = s.things.get(pet).filter(|t| t.alive()) else {
        return;
    };
    let Some(at) = t.at else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let level = t.creature.as_ref().map_or(1.0, |c| c.stats.level as f32);
    crate::effects::pet_pulses(s, net, (pet, owner, at), aura, level, clock);
    let next = crate::effects::next_pet_pulse(s, second);
    let pulse = crate::Timer::PetAura {
        pet,
        aura,
        second: false,
    };
    s.after(clock, next, pulse);
}

/// The pets an item's use makes, in the order it names them, each with the item's spellcraft for it:
/// an effect a kind of pet lists among its items' effects, and the install's pet effect a name of
/// the item's stands for when a kind of pet is that effect's.
#[must_use]
pub fn made_by_use<S: Store>(
    s: &Server<S>,
    template: u32,
    props: &yalain_content::Props,
) -> Vec<(u32, f32)> {
    let (name, after) = crate::item_use::USED;
    let listed = (1..=8).filter_map(|i| {
        let named = props.text(&format!("{name}{i}"))?;
        let kind = s
            .pets
            .kinds
            .values()
            .find(|k| k.item_effects.iter().any(|e| e == named))?;
        let spellcraft = props.float(&format!("{name}{i}{after}")).unwrap_or(1.0);
        Some((kind.effect, spellcraft))
    });
    let own = s
        .item_uses
        .get(&template)
        .into_iter()
        .flatten()
        .filter(|e| {
            matches!(
                s.effect_table.get(e.state).map(|d| &d.kind),
                Some(crate::effect_defs::Kind::Pet { .. })
            ) && s.pets.kind_of(e.state).is_some()
        })
        .map(|e| (e.state, e.spellcraft));
    listed.chain(own).collect()
}

/// The summoning skill whose limits a pet made by other means keeps to: one whose use makes the same
/// pet and the world lists limits for (none: the kind's own).
fn summoned_by<S: Store>(s: &Server<S>, effect: u32) -> u32 {
    s.pets
        .limits
        .keys()
        .copied()
        .find(|skill| {
            s.skill_table
                .skills
                .get(skill)
                .and_then(|d| d.usage.as_ref())
                .is_some_and(|u| {
                    u.user_effects.contains(&effect) || u.target_effects.contains(&effect)
                })
        })
        .unwrap_or(0)
}

/// An item's use makes its pet for its user, at the item's spellcraft, as the pet's own effect
/// does: of its class, for its lifetime, within the limits of a skill that makes it (else its
/// kind's) and where it may stand. A kind only items make, whose row's effect is no pet effect of
/// the install, is made on its row's terms: their class, lifetime and level. Returns
/// the pet, or `None` (told "The summoning fails.") when none could be made.
pub fn made_by_item<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    (effect, spellcraft, icon): (u32, f32, u32),
    clock: Clock,
) -> Option<u64> {
    let owner = s.players.get(&world).map(|p| p.character)?;
    let made = match s.effect_table.get(effect).map(|d| d.kind.clone()) {
        Some(crate::effect_defs::Kind::Pet { class, lifetime })
            if !too_many(s, owner, summoned_by(s, effect), &[effect]) =>
        {
            let seconds = lifetime.at(spellcraft).filter(|x| *x > 0.0).map(f64::from);
            s.pets.kind_of(effect).cloned().and_then(|kind| {
                summon_kind(
                    s,
                    net,
                    world,
                    &kind,
                    (class, icon, seconds),
                    (spellcraft, None),
                    clock,
                )
            })
        }
        // A kind only items make, its row's effect no pet effect of the install: on its row's terms.
        None if s.pets.of(owner).len() < MOST_PETS => s
            .pets
            .kind_of(effect)
            .filter(|k| !k.item_effects.is_empty())
            .cloned()
            .and_then(|kind| {
                let terms = kind.hire?;
                summon_kind(
                    s,
                    net,
                    world,
                    &kind,
                    (terms.class, icon, Some(terms.seconds)),
                    (terms.level, None),
                    clock,
                )
            }),
        _ => None,
    };
    let Some(pet) = made else {
        progress::private(
            net,
            world,
            &crate::chat::show_text(1, progress::text(text::SUMMONING_FAILS)),
        );
        return None;
    };
    appear(s, net, pet);
    Some(pet)
}

/// May a player hire on this contract now? Its mercenary's template must make a pet, and the player
/// be in the world, alive and out of portal space.
#[must_use]
pub fn may_hire<S: Store>(s: &Server<S>, world: ConnId, contract: u32) -> bool {
    let makes = s
        .pets
        .kind_of(contract)
        .filter(|k| k.hire.is_some())
        .and_then(|k| s.catalog.get(k.template))
        .is_some_and(|t| yalain_content::CreatureStats::from_props(&t.props).is_some());
    makes
        && s.players
            .get(&world)
            .is_some_and(|p| !crate::combat::is_dead(p) && p.dying.is_none() && p.trip.is_none())
}

/// A contract in a player's pack is carried out: the mercenary appears, the one before it goes, and
/// the contract is used up. When it can't be, the contract stays and the player is told: nothing
/// is lost, and using the contract tries again. Returns whether it hired.
pub fn hire<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    contract: u32,
    clock: Clock,
) -> bool {
    let kind = may_hire(s, world, contract)
        .then(|| s.pets.kind_of(contract).cloned())
        .flatten();
    let icon = s
        .catalog
        .get(contract)
        .and_then(|t| t.props.word("Icon"))
        .unwrap_or(0);
    let hired = kind.and_then(|k| {
        let terms = k.hire?;
        let about = (terms.class, icon, Some(terms.seconds));
        summon_kind(s, net, world, &k, about, (terms.level, None), clock)
            .map(|id| (id, terms.class))
    });
    let Some((hired, class)) = hired else {
        progress::private(
            net,
            world,
            &crate::chat::show_text(1, progress::text(text::SUMMONING_FAILS)),
        );
        return false;
    };
    let owner = s.players.get(&world).map_or(0, |p| p.character);
    for old in s.pets.of(owner) {
        let is_hired = s.pets.by_id.get(&old).is_some_and(|p| p.class == class);
        if old != hired && is_hired {
            expires(s, net, old);
        }
    }
    appear(s, net, hired);
    crate::inventory::take_from_pack(s, net, world, contract);
    true
}

/// A pet that tends does so, when its time has come and someone it tends needs it (or its owner
/// ordered it to, whatever its health), at its level. The order is spent as its time comes.
fn tend<S: Store>(s: &mut Server<S>, net: &mut ServerNet, pet: &Pet, clock: Clock) {
    let Some(tends) = s.pets.kind_of(pet.effect).and_then(|k| k.tends) else {
        return;
    };
    let now = clock.local.0;
    if now < pet.next_tend {
        return;
    }
    let asked = pet.asked_tend;
    if asked {
        if let Some(p) = s.pets.by_id.get_mut(&pet.id) {
            p.asked_tend = false;
        }
    }
    let low = |n: i32, of: i32| {
        #[allow(clippy::cast_precision_loss)]
        let share = n as f32 / of.max(1) as f32;
        share < tends.below
    };
    let on = match tends.whom {
        PetWhom::Owner => s
            .players
            .iter()
            .find(|(_, p)| p.character == pet.owner && !crate::combat::is_dead(p))
            .filter(|(_, p)| {
                asked
                    || low(
                        crate::quals::int(&p.qualities, crate::player::quality::HEALTH)
                            .unwrap_or(0),
                        crate::effects::own_greatest(s, p, crate::player::quality::HEALTH_MAX),
                    )
            })
            .map(|(c, _)| crate::effects::On::Player(*c)),
        PetWhom::OwnersPets => s
            .pets
            .of(pet.owner)
            .into_iter()
            .filter(|id| *id != pet.id)
            .find(|id| {
                s.things
                    .get(*id)
                    .is_some_and(|t| t.alive() && low(t.health, t.max_health))
            })
            .map(crate::effects::On::Creature),
    };
    let Some(on) = on else {
        return;
    };
    if let Some(p) = s.pets.by_id.get_mut(&pet.id) {
        p.next_tend = now + tends.every;
    }
    #[allow(clippy::cast_precision_loss)]
    let spellcraft = s
        .things
        .get(pet.id)
        .and_then(|t| t.creature.as_ref())
        .map_or(1.0, |c| c.stats.level as f32);
    crate::effects::apply_on(
        s,
        net,
        on,
        tends.effect,
        crate::effects::Cast {
            caster: pet.owner,
            spellcraft,
            ..crate::effects::Cast::default()
        },
        clock,
    );
}

/// The kinds of target a skill names that tell whom a pet's help reaches: its user, a monster, and
/// its user's summoner.
pub mod aim {
    pub const SELF: u32 = 0x1;
    pub const MONSTER: u32 = 0x80;
    pub const SUMMONER: u32 = 0x100_0000;
}

/// The skills of a pet's template it keeps up on its friends: aimed at itself or at its summoner and
/// never at a monster, putting on only what lasts and harms no one.
fn kept_up<S: Store>(s: &Server<S>, id: u64) -> Vec<(u32, crate::skills::Usage)> {
    let Some(stats) = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map(|c| &c.stats)
    else {
        return Vec::new();
    };
    let kindly = |state: &u32| {
        s.effect_table
            .get(*state)
            .is_some_and(|d| d.lasts() && d.internal_flags & crate::effect_defs::HARMFUL == 0)
    };
    stats
        .skills
        .iter()
        .filter_map(|(skill, _)| {
            let u = s.skill_table.skills.get(skill)?.usage.as_ref()?;
            let friends = u.valid_targets & (aim::SELF | aim::SUMMONER) != 0
                && u.valid_targets & aim::MONSTER == 0;
            (friends && !u.target_effects.is_empty() && u.target_effects.iter().all(kindly))
                .then(|| (*skill, u.clone()))
        })
        .collect()
}

/// Does what a pet put on someone still run there?
fn holds_from<S: Store>(s: &Server<S>, on: crate::effects::On, state: u32, pet: u64) -> bool {
    crate::effects::records_of(s, on)
        .iter()
        .any(|e| e.state == state && e.caster == pet)
}

/// A pet keeps up what its skills put on its friends: when its turn has come, on itself (its skill
/// aimed at its user) or its owner (aimed at its summoner: in the world, alive, out of portal space
/// and within the skill's reach of it), one that no longer holds it from the pet. It is told as the
/// pet's use of the skill on that friend, and cast by the pet at its level. Ordered to buff its
/// owner, it puts what it keeps on its owner on it first, held or not; the order is spent as its
/// turn comes.
fn keep_up<S: Store>(s: &mut Server<S>, net: &mut ServerNet, pet: &Pet, clock: Clock) {
    let id = pet.id;
    let now = clock.local.0;
    let Some((at, level, due)) = s.things.get(id).and_then(|t| {
        let c = t.creature.as_ref()?;
        Some((t.at?, c.stats.level, now >= c.next_attack))
    }) else {
        return;
    };
    if !due {
        return;
    }
    let asked = pet.asked_buff;
    if asked {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.asked_buff = false;
        }
    }
    let owner = s
        .players
        .iter()
        .find(|(_, p)| p.character == pet.owner)
        .filter(|(_, p)| p.trip.is_none() && p.dying.is_none() && !crate::combat::is_dead(p))
        .map(|(c, p)| (*c, p.character, p.position));
    let mut skills = kept_up(s, id);
    if asked {
        skills.sort_by_key(|(_, u)| u.valid_targets & aim::SUMMONER == 0);
    }
    for (skill, u) in skills {
        // Each friend, and whether its buff goes on again though it holds it.
        let mut friends = Vec::new();
        if u.valid_targets & aim::SELF != 0 {
            let on = crate::effects::On::Creature(id);
            friends.push((on, id, u.behavior_self[0], false));
        }
        if u.valid_targets & aim::SUMMONER != 0 {
            if let Some((world, character, there)) = owner {
                if crate::presence::distance(&at, &there).is_some_and(|d| d <= u.max_range) {
                    let on = crate::effects::On::Player(world);
                    friends.push((on, character, u.behavior_other[0], asked));
                }
            }
        }
        if asked {
            friends.sort_by_key(|f| !f.3);
        }
        let Some((on, target, behavior, again)) = friends.into_iter().find(|(on, _, _, again)| {
            *again || u.target_effects.iter().any(|e| !holds_from(s, *on, *e, id))
        }) else {
            continue;
        };
        if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
            c.next_attack = now + ATTACK_SECONDS;
        }
        let swing = crate::combat::Swing {
            skill,
            behavior,
            time_scale: crate::combat::CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1),
            target,
            outcome: Outcome::Hit,
            damage: 0,
            back: 0,
        };
        let mut st = crate::combat::story(s, crate::combat::Attacker::Thing(id), swing);
        if let ServerMessage::DoStory(e) = &mut st {
            e.action.bits = crate::missiles::SPECIAL;
        }
        crate::combat::to_all_seeing(s, net, id, &st);
        #[allow(clippy::cast_precision_loss)]
        let cast = crate::effects::Cast {
            caster: id,
            spellcraft: level as f32,
            ..crate::effects::Cast::default()
        };
        for state in &u.target_effects {
            if again || !holds_from(s, on, *state, id) {
                crate::effects::apply_on(s, net, on, *state, cast, clock);
            }
        }
        return;
    }
}

/// A pet's description's numbers its kingdom sets: its physics type and its movement ethereality
/// (their low words); the kingdoms' bits in them.
const PHYSICS: usize = 0;
const ETHEREAL: usize = 2;
const KINGDOM_BITS: i32 = 0x3C00_0000;

/// The bit a pet's movement ethereality carries beside its owner's.
pub const ETHEREAL_BIT: i32 = 0x4000_0000;

/// What a pet takes of its owner's kingdom where it stands in `cell`: the kingdom (the owner's as
/// it counts), and the movement ethereality, the owner's for the status of the pet's landblock
/// with the owner's permissions (a pet is never protected: an owner's protection leaves its pets
/// as they were), with the pet's own bit. `None` when the owner is not in the world.
#[must_use]
pub fn of_owners_kingdom<S: Store>(s: &Server<S>, owner: u64, cell: u32) -> Option<(u32, i32)> {
    let p = s.players.values().find(|p| p.character == owner)?;
    let q = crate::quals::read(&p.qualities);
    let (allow, _) = crate::kingdoms::permissions_of(&q);
    let area = crate::kingdoms::status_at(&s.content.conflict, s.cfg.ruleset, cell);
    let status = crate::kingdoms::status_with(area, allow, false);
    let k = crate::kingdoms::counted(crate::kingdoms::of_qualities(&q));
    Some((
        k,
        crate::kingdoms::ethereality(status, Some(k)) | ETHEREAL_BIT,
    ))
}

/// A pet has moved into another cell: when the landblock it stands in now calls for another
/// movement ethereality, it takes it, and every client that knows the pet is told.
pub fn settle_ethereality<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    let Some(owner) = s.pets.by_id.get(&id).map(|p| p.owner) else {
        return;
    };
    let Some(cell) = s.things.get(id).and_then(|t| t.at).map(|a| a.cell) else {
        return;
    };
    let Some((_, want)) = of_owners_kingdom(s, owner, cell) else {
        return;
    };
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    if t.description.numbers[ETHEREAL] == want {
        return;
    }
    t.description.numbers[ETHEREAL] = want;
    let m = ServerMessage::UpdateIntVisual(VisualQuality {
        object: crate::inventory::visual(s, id),
        quality: crate::kingdoms::quality::ETHEREALITY,
        value: want,
    });
    crate::combat::to_all_seeing(s, net, id, &m);
}

/// A pet's lifetime is over: taken off its owner's list and out of the world at once, with no
/// fall and no corpse (2017: the rift at 60.0 s, 50 of 77; Living Armor at 1,200.0 s).
pub fn expires<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    let Some(pet) = s.pets.by_id.remove(&id) else {
        return;
    };
    if let Some(world) = conn_of(s, pet.owner) {
        progress::private(net, world, &removed(id));
    }
    crate::effects::pet_pulses_end(s, net, id);
    crate::death::vanish(s, net, id);
}

/// A place two meters in front of a player (2017: every kind, 107 of 112 Lasher creates more than
/// 1.5 m ahead along the owner's heading, none behind).
fn beside(at: &StoredPosition) -> StoredPosition {
    let h = crate::world::heading_of_rotation(at.rotation);
    let a = (f32::from(h) * 360.0 / 255.0).to_radians();
    moved(
        at,
        APPEARS_AWAY * dereth_primitives::num::math::sinf(a),
        APPEARS_AWAY * dereth_primitives::num::math::cosf(a),
    )
}

/// [`beside`] its owner, set down there.
fn beside_owner<S: Store>(s: &Server<S>, owner_at: &StoredPosition) -> StoredPosition {
    set_down(s, beside(owner_at), Some(owner_at))
}

/// Where a pet set down at a spot stands: outdoors on the ground there (2017: 243 of 252 pets made
/// outdoors within 0.3 m of it), unless it is set down beside an owner standing on something above
/// the ground ([`ON_SOMETHING`]), at whose height it stays; indoors, and where the ground is not
/// known, at the spot's own height.
fn set_down<S: Store>(
    s: &Server<S>,
    at: StoredPosition,
    owner: Option<&StoredPosition>,
) -> StoredPosition {
    if crate::presence::indoors(at.cell) {
        return at;
    }
    let ground = |p: &StoredPosition| s.ground.as_ref().and_then(|g| g.height(p.cell, p.origin));
    let on_something = owner.is_some_and(|o| {
        !crate::presence::indoors(o.cell)
            && ground(o).is_some_and(|z| o.origin[2] > z + ON_SOMETHING)
    });
    match ground(&at) {
        Some(z) if !on_something => StoredPosition {
            origin: [at.origin[0], at.origin[1], z],
            ..at
        },
        _ => at,
    }
}

/// A summoned pet appears to those who see it, once its summoner's use has ended, and goes after
/// what it was summoned at; one whose summoning failed is taken off its owner's list instead.
pub fn appear<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    if let Some(owner) = s.pets.failed.remove(&id) {
        if let Some(world) = conn_of(s, owner) {
            progress::private(net, world, &removed(id));
        }
        return;
    }
    crate::presence::thing_appears(s, net, id);
    if let Some(target) = s.pets.goes_after.remove(&id) {
        take_on(s, net, id, target);
    }
}

/// The client's orders to its pets.
pub fn request<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    function: u32,
    v: &[Value],
    clock: Clock,
) {
    let Some(owner) = s.players.get(&world).map(|p| p.character) else {
        return;
    };
    let long = |i: usize| -> Option<u64> {
        v.iter()
            .filter_map(|x| match x {
                Value::Long(l) => Some(*l),
                _ => None,
            })
            .nth(i)
    };
    // An attack order from a rider is refused, with its own text.
    if function == function::ATTACK && crate::mounts::refuses_pet_order(s, net, world) {
        return;
    }
    if matches!(function, function::ATTACK | function::RETURN) {
        if let Some(wait) = owe(s, owner, clock.local.0) {
            let t = progress::text_with(
                text::TOO_MANY,
                vec![auberean_script::native_object::Variable {
                    id: text::WAIT_VAR,
                    kind: 4,
                    value: auberean_script::native_object::VariableValue::Double(
                        f64::from(wait).to_bits(),
                        text::WAIT_DIGITS,
                    ),
                }],
            );
            progress::private(net, world, &crate::chat::show_text(1, t));
            return;
        }
    }
    match function {
        function::MODE => {
            let (Some(Value::Int(mode)), Some(pet)) = (v.first(), long(0)) else {
                s.unhandled.note("a pet's mode that does not read");
                return;
            };
            let mode = *mode;
            let Some(p) = s.pets.by_id.get_mut(&pet).filter(|p| p.owner == owner) else {
                return;
            };
            p.mode = mode;
            p.flags = p.flags & !flag::BEHAVIOR | mode_flags(mode);
            progress::private(net, world, &mode_update(pet, mode));
        }
        function::NAME => {
            let typed = v.iter().find_map(|x| match x.root() {
                Some(crate::calls::Node::Text(t)) => Some(t.clone()),
                _ => None,
            });
            let (Some(typed), Some(pet)) = (typed, long(0)) else {
                s.unhandled.note("a pet's name that does not read");
                return;
            };
            rename(s, net, world, owner, pet, &typed);
        }
        function::DIE => {
            let pet = long(0).unwrap_or(0);
            let pets: Vec<u64> = s
                .pets
                .of(owner)
                .into_iter()
                .filter(|p| pet == 0 || *p == pet)
                .collect();
            for p in pets {
                dies(s, net, p, 0, clock);
            }
        }
        function::ATTACK => {
            let Some(target) = long(0) else {
                s.unhandled.note("a pet's attack that does not read");
                return;
            };
            order_attack(s, net, world, owner, target);
        }
        function::RETURN => {
            for id in s.pets.of(owner) {
                if let Some(p) = s.pets.by_id.get_mut(&id) {
                    p.order = Order::Return;
                    p.next_plan = clock.local.0;
                    p.assist = None;
                }
                calm(s, net, id);
            }
        }
        function::HEAL => ask(s, net, owner, true, clock),
        function::BUFF => ask(s, net, owner, false, clock),
        _ => {}
    }
}

/// A heal or a buff order: each of the owner's pets that tends its owner, or keeps a buff
/// on it, does so as soon as its own wait allows, at once when it is not waiting; the others take
/// no notice.
fn ask<S: Store>(s: &mut Server<S>, net: &mut ServerNet, owner: u64, heal: bool, clock: Clock) {
    for id in s.pets.of(owner) {
        let Some(effect) = s.pets.by_id.get(&id).map(|p| p.effect) else {
            continue;
        };
        let takes = if heal {
            s.pets
                .kind_of(effect)
                .and_then(|k| k.tends)
                .is_some_and(|t| t.whom == PetWhom::Owner)
        } else {
            kept_up(s, id)
                .iter()
                .any(|(_, u)| u.valid_targets & aim::SUMMONER != 0)
        };
        let Some(p) = s.pets.by_id.get_mut(&id).filter(|_| takes) else {
            continue;
        };
        if heal {
            p.asked_tend = true;
        } else {
            p.asked_buff = true;
        }
        let pet = p.clone();
        if !s.things.get(id).is_some_and(Thing::alive) {
            continue;
        }
        if heal {
            tend(s, net, &pet, clock);
        } else {
            keep_up(s, net, &pet, clock);
        }
    }
}

/// The debt of orders above which one is refused, and what each order adds to it, in seconds
/// (2017: 1,732 of 1,732 orders kept to it; each refusal's wait the debt after it less five, 6 of
/// 6 within 0.09 s).
pub const ORDERS_OWED: f64 = 5.0;
pub const ORDER_COST: f64 = 1.0;

/// An order runs up its owner's debt (refused or not); refused (the seconds to wait) when the
/// debt before it is above the limit. The debt drains a second a second.
fn owe<S: Store>(s: &mut Server<S>, owner: u64, now: f64) -> Option<f32> {
    let (debt, at) = s.pets.owed.get(&owner).copied().unwrap_or((0.0, now));
    let before = (debt - (now - at)).max(0.0);
    let after = before + ORDER_COST;
    s.pets.owed.insert(owner, (after, now));
    #[allow(clippy::cast_possible_truncation)]
    (before > ORDERS_OWED).then_some((after - ORDERS_OWED) as f32)
}

/// The longest name a pet may take, in UTF-16 units. The servers refused every recorded name of 27
/// or more (11 of 11, up to 47) and took every one of 13 or less; none between was asked for.
pub const MOST_NAME_UNITS: usize = 26;

/// What its owner is told when a pet can't take this name, written as the server keeps it: one too
/// long, or one with anything but letters of any alphabet, spaces, apostrophes and hyphens (digits
/// were refused, 3 names of 3; an accented letter and a space were taken).
#[must_use]
pub fn name_refused(name: &str) -> Option<(u32, u32)> {
    if name.encode_utf16().count() > MOST_NAME_UNITS {
        return Some(text::NAME_TOO_LONG);
    }
    let allowed = |c: char| c.is_alphabetic() || matches!(c, ' ' | '\'' | '-');
    (name.is_empty() || !name.chars().all(allowed)).then_some(text::NAME_NOT_ALLOWED)
}

/// A pet renamed: kept in the written form, its owner told "Name (kind)" as its name and everyone
/// who sees it shown the same; nothing new shown when it is the name it has. A name it can't take
/// changes nothing, and its owner is told why.
fn rename<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    owner: u64,
    pet: u64,
    typed: &str,
) {
    let name = written(typed);
    let Some(p) = s.pets.by_id.get_mut(&pet).filter(|p| p.owner == owner) else {
        return;
    };
    if let Some(why) = name_refused(&name) {
        let told = crate::chat::show_text(1, progress::text(why));
        progress::private(net, world, &told);
        return;
    }
    let template = p.template;
    let same = p.name.as_deref() == Some(name.as_str());
    p.name = Some(name.clone());
    let kind = s
        .catalog
        .get(template)
        .and_then(template_name)
        .unwrap_or_default();
    let shown = shown_name(&name, kind);
    progress::private(net, world, &name_update(pet, shown.clone()));
    if same {
        return;
    }
    let as_info = string_info(&shown);
    if let Some(t) = s.things.get_mut(pet) {
        t.named = Some(as_info.clone());
    }
    let m = ServerMessage::UpdateStringInfoVisual(VisualQuality {
        object: crate::inventory::visual(s, pet),
        quality: NAME_QUALITY,
        value: as_info,
    });
    crate::combat::to_all_seeing(s, net, pet, &m);
}

/// How far from its owner an attack order's target may be, in meters (2017: 650 of 662 accepted
/// within 32.1 m, 146 of 150 refused beyond it, owner to target).
pub const ATTACK_RANGE: f32 = 32.0;

/// An attack order: every pet of the owner after the target, unless the target is too far from
/// the owner.
fn order_attack<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    owner: u64,
    target: u64,
) {
    let Some(at) = s
        .things
        .get(target)
        .filter(|t| t.alive())
        .and_then(|t| t.at)
    else {
        return;
    };
    let Some(from) = s.players.get(&world).map(|p| p.position) else {
        return;
    };
    if let Err(err) = crate::combat::may_attack_thing(s, world, target) {
        progress::private(net, world, &crate::combat::failed(err));
        return;
    }
    let range = ATTACK_RANGE
        + s.players
            .get(&world)
            .map_or(0.0, |p| crate::combat_perks::command_range(s, p));
    if crate::presence::distance(&from, &at).is_none_or(|d| d > range) {
        progress::private(
            net,
            world,
            &crate::chat::show_text(1, progress::text(text::TOO_FAR)),
        );
        return;
    }
    for id in s.pets.of(owner) {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.order = Order::Follow;
        }
        take_on(s, net, id, target);
    }
}

/// A pet takes on a target: its combat mode (when it was at peace), its target.
fn take_on<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, target: u64) {
    if never_attacks(s, id) {
        return;
    }
    let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) else {
        return;
    };
    if c.mode == Mode::Dead || c.target == Some(target) {
        return;
    }
    let fresh = c.mode != Mode::Chasing;
    c.mode = Mode::Chasing;
    c.target = Some(target);
    if fresh {
        crate::combat::creature_engages(s, net, id, target);
    }
    let open = s
        .pets
        .by_id
        .get_mut(&id)
        .and_then(|p| p.goal.take())
        .is_some();
    // A move to its owner still under way ends with the fight: its kind's own speed, right after
    // its fighting mode (2017: 324 of 380 such entries, the kind's own 332 of 332, after the mode
    // 355 of 405).
    if fresh && open {
        let own = kind_velocity(s, id);
        tell_speed(s, net, id, VELOCITY_FACTOR * own);
    }
}

/// A pet out of a fight: at peace.
fn calm<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) else {
        return;
    };
    c.target = None;
    if c.mode != Mode::Chasing {
        return;
    }
    c.mode = Mode::Idle;
    crate::combat::creature_calms(s, net, id);
}

/// How long after it dies a pet's corpse comes, in seconds (2017: a median 1.5 s after it is taken
/// off the list).
pub const CORPSE_AFTER: f64 = 1.5;

/// A pet dies (killed by `killer`, ordered, or with its owner: 0): killed, it first uses its kind's
/// death attack, if it has one; it falls as a creature does, then it is taken off its owner's list,
/// in one tick (2017, by the order sent: its dead flag and its death before the removal 253 of
/// 253); its corpse comes after.
pub fn dies<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, killer: u64, clock: Clock) {
    if killer != 0 {
        death_attack(s, net, id, clock);
    }
    let Some(pet) = s.pets.by_id.remove(&id) else {
        return;
    };
    crate::effects::pet_pulses_end(s, net, id);
    if let Some(t) = s.things.get_mut(id) {
        t.health = 0;
        if let Some(c) = t.creature.as_mut() {
            c.mode = Mode::Dead;
            c.target = None;
        }
    }
    let pose = crate::death::falls(s, net, id, clock);
    if let Some(world) = conn_of(s, pet.owner) {
        progress::private(net, world, &removed(id));
    }
    crate::escorts::died(s, net, id, clock);
    match s.pets.kind_of(pet.effect).and_then(|k| k.corpse_after) {
        Some(after) => s.after(
            clock,
            after,
            crate::Timer::Corpse {
                creature: id,
                killer,
                pose,
                after,
            },
        ),
        // No corpse: the body leaves as long after as a corpse's body would.
        None => s.after(clock, NO_CORPSE_LEAVES_AFTER, crate::Timer::Vanish { id }),
    }
}

/// How long after its death a pet that leaves no corpse is gone, in seconds (2017: the rift
/// 3.23-3.31 s, 21 of 21 killed).
pub const NO_CORPSE_LEAVES_AFTER: f64 = 3.27;

/// An owner dies: its pets die with it, in its death tick.
pub fn owner_dies<S: Store>(s: &mut Server<S>, net: &mut ServerNet, owner: u64, clock: Clock) {
    for id in s.pets.of(owner) {
        dies(s, net, id, 0, clock);
    }
}

/// An owner leaves the world: its pets leave it too (nothing more is sent to the owner).
pub fn owner_leaves<S: Store>(s: &mut Server<S>, net: &mut ServerNet, owner: u64) {
    for id in s.pets.of(owner) {
        s.pets.by_id.remove(&id);
        crate::effects::pet_pulses_end(s, net, id);
        crate::death::vanish(s, net, id);
    }
    s.pets.owed.remove(&owner);
    crate::escorts::owner_leaves(s, owner);
}

/// An owner has come out of portal space somewhere else: its pets are put beside it there.
pub fn owner_arrives<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, time: f64) {
    let Some((owner, at)) = s.players.get(&world).map(|p| (p.character, p.position)) else {
        return;
    };
    for id in s.pets.of(owner) {
        let effect = s.pets.by_id.get(&id).map_or(0, |p| p.effect);
        if s.pets.kind_of(effect).is_some_and(|k| k.stays) {
            continue;
        }
        calm(s, net, id);
        let to = beside_owner(s, &at);
        relocate(s, net, id, to, time);
    }
}

/// Put a pet somewhere else at once: the clients that held it and do not see the new place see it
/// leave; those that see the new place are told of it there.
fn relocate<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    to: StoredPosition,
    time: f64,
) {
    if let Some(p) = s.pets.by_id.get_mut(&id) {
        p.goal = None;
    }
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    let (instance, stamp) = (t.instance, t.position_stamp.wrapping_add(1));
    let leave = ServerMessage::ObjectLeaves(auberean_protocol::physics::ObjectEvent {
        sender: ObjectStamp {
            id,
            instance_stamp: instance,
            other_stamp: 0,
        },
        action: auberean_protocol::physics::Leave { stamp },
    })
    .encode();
    for (conn, p) in &mut s.players {
        if !crate::presence::in_view(&p.position, to.cell, to.origin) {
            if let Some(seen) = p.known.remove(&id) {
                net.send_ephemeral(
                    *conn,
                    auberean_protocol::queue::EVENT,
                    seen.position_stream,
                    leave.clone(),
                );
            }
        }
    }
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    t.at = Some(to);
    t.position_stamp = t.position_stamp.wrapping_add(1);
    if let Some(c) = t.creature.as_mut() {
        c.home = to;
    }
    let m = ObjectPosition {
        sender: ObjectStamp {
            id,
            instance_stamp: t.instance,
            other_stamp: 0,
        },
        time,
        cell: to.cell,
        origin: auberean_primitives::Vec3::new(to.origin[0], to.origin[1], to.origin[2]),
        heading_motion: t.heading_motion,
        flags: 0x4,
        position_stamp: t.position_stamp,
        ..ObjectPosition::default()
    };
    crate::presence::thing_moves(s, net, id, &m, true);
}

/// How often a pet not fighting plans its way to its owner, in seconds (2017: its moves 3.0 s
/// apart, then 6 and 9); how short of its owner it stops (2017: a Lasher a median 3.7 m from a
/// still owner, the others 2.7-3.4 m); how far away it is put beside its owner (2017: 87 jumps from
/// a median 105 m, 74-120 m as the 3 s plan saw it).
pub const PLAN_EVERY: f64 = 3.0;
pub const STOPS_SHORT: f32 = 3.0;
pub const TOO_FAR: f32 = 100.0;
/// How near its owner a pet called back is with it again, in meters.
pub const BACK_WITH: f32 = 5.0;

/// How far from its owner a pet looks for what its mode has it take on, in meters.
pub const ASSIST_RANGE: f32 = 40.0;

/// Every pet acts.
pub fn step<S: Store>(s: &mut Server<S>, net: &mut ServerNet, clock: Clock) {
    let ids: Vec<u64> = s.pets.by_id.keys().copied().collect();
    for id in ids {
        if let Some(pet) = s.pets.by_id.get(&id).cloned() {
            act(s, net, &pet, clock);
        }
    }
}

fn act<S: Store>(s: &mut Server<S>, net: &mut ServerNet, pet: &Pet, clock: Clock) {
    let id = pet.id;
    let now = clock.local.0;
    let Some((world, owner_at)) = s
        .players
        .iter()
        .find(|(_, p)| p.character == pet.owner)
        .map(|(c, p)| (*c, p.position))
    else {
        return;
    };
    let Some(at) = s.things.get(id).filter(|t| t.alive()).and_then(|t| t.at) else {
        return;
    };
    tend(s, net, pet, clock);
    keep_up(s, net, pet, clock);
    let away = crate::presence::distance(&at, &owner_at);
    let mut order = pet.order;
    if order == Order::Return && away.is_some_and(|d| d <= BACK_WITH) {
        order = Order::Follow;
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.order = Order::Follow;
        }
    }
    // A turn to what its owner now hurts comes at its time; the creature is taken on if it still
    // stands.
    if let Some((to, _)) = pet.turn_to.filter(|(_, t)| now >= *t) {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.turn_to = None;
        }
        if s.things.get(to).is_some_and(Thing::alive) {
            if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
                c.target = Some(to);
                c.lost_since = None;
            }
        }
    }
    let fighting = if order == Order::Return || never_attacks(s, id) {
        None
    } else {
        let current = s
            .things
            .get(id)
            .and_then(|t| t.creature.as_ref())
            .and_then(|c| c.target)
            .filter(|t| {
                if s.things.get(*t).is_some_and(Thing::alive) {
                    crate::combat::may_attack_thing(s, world, *t).is_ok()
                } else {
                    player_foe(s, pet, *t).is_some()
                }
            });
        current.or_else(|| unbidden(s, pet, &at))
    };
    if let Some(t) = fighting {
        take_on(s, net, id, t);
        fight(s, net, id, t, clock);
        return;
    }
    calm(s, net, id);
    if s.pets.kind_of(pet.effect).is_some_and(|k| k.stays) {
        return;
    }
    if now >= pet.next_plan {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.next_plan = now + PLAN_EVERY;
        }
        if crate::escorts::too_far(s, net, id, away, clock) {
            return;
        }
        if away.is_none_or(|d| d > TOO_FAR) && pet.flags & flag::TELEPORT_TO_MASTER != 0 {
            let to = beside_owner(s, &owner_at);
            relocate(s, net, id, to, net.game_time(clock.local));
            return;
        }
        if away.is_some_and(|d| d > STOPS_SHORT) {
            plan(s, net, world, id, &at, &owner_at);
        }
    }
    let goal = s.pets.by_id.get(&id).and_then(|p| p.goal);
    if let Some(goal) = goal {
        if crate::presence::distance(&at, &goal).is_none_or(|d| d <= crate::ai::ARRIVED) {
            if let Some(p) = s.pets.by_id.get_mut(&id) {
                p.goal = None;
            }
            // Arrived: its kind's own speed, told even when unchanged.
            let own = kind_velocity(s, id);
            tell_speed(s, net, id, VELOCITY_FACTOR * own);
        } else {
            let speed = run_speed(s, id);
            crate::ai::step_toward(s, net, id, &goal, speed, 0.0, crate::ai::RUNNING, clock);
        }
    }
}

/// A pet plans its way to its owner: a point short of where its owner stands now. Setting off from
/// standing, its speed is told to those who see it (the faster of its kind's and its owner's);
/// a plan made while it runs tells nothing.
fn plan<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    id: u64,
    at: &StoredPosition,
    owner_at: &StoredPosition,
) {
    let (dx, dy, _) = crate::ai::offset(at, owner_at);
    let flat = (dx * dx + dy * dy).sqrt().max(f32::EPSILON);
    let back = STOPS_SHORT.min(flat) / flat;
    let goal = StoredPosition {
        cell: owner_at.cell,
        origin: [
            owner_at.origin[0] - dx * back,
            owner_at.origin[1] - dy * back,
            owner_at.origin[2],
        ],
        rotation: owner_at.rotation,
    };
    if crate::presence::distance(at, &goal).is_some_and(|d| d <= crate::ai::ARRIVED) {
        // Already where it would go: it stays standing.
        return;
    }
    let running = s.pets.by_id.get(&id).is_some_and(|p| p.goal.is_some());
    if let Some(p) = s.pets.by_id.get_mut(&id) {
        p.goal = Some(goal);
    }
    if running {
        return;
    }
    let own = kind_velocity(s, id);
    let v = VELOCITY_FACTOR * own.max(crate::effects::player_speed(s, world).0);
    tell_speed(s, net, id, v);
}

/// A pet's kind's own velocity scale.
fn kind_velocity<S: Store>(s: &Server<S>, id: u64) -> f32 {
    s.things
        .get(id)
        .and_then(|t| s.catalog.get(t.template))
        .and_then(|t| t.props.float(KIND_VELOCITY))
        .unwrap_or(1.0)
}

/// Tell those who see a pet its velocity scale, then its acceleration scale.
fn tell_speed<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, v: f32) {
    if let Some(t) = s.things.get_mut(id) {
        t.velocity_scale = Some(v);
    }
    let sender = crate::inventory::visual(s, id);
    let velocity = ServerMessage::VelocityScale(auberean_protocol::physics::ObjectEvent {
        sender,
        action: ScaleEvent(v),
    });
    crate::combat::to_all_seeing(s, net, id, &velocity);
    let sender = crate::inventory::visual(s, id);
    let acceleration = ServerMessage::AccelerationScale(auberean_protocol::physics::ObjectEvent {
        sender,
        action: ScaleEvent(v * ACCELERATION_FACTOR),
    });
    crate::combat::to_all_seeing(s, net, id, &acceleration);
}

/// A pet's running speed: a creature's of its scale, times its velocity scale over a creature's
/// own (1.75).
fn run_speed<S: Store>(s: &Server<S>, id: u64) -> f32 {
    let scale = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map_or(1.0, |c| c.stats.scale);
    crate::ai::RUN_SPEED * scale * VELOCITY_FACTOR
}

/// How far from its owner a supporting pet may be and still join its owner's fight, in meters
/// (2017: 6 of 24 joined beyond it, 814 of 932 within).
pub const JOINS_WITHIN: f32 = 40.0;
/// How far an aggressive pet looks for a creature to take on, in meters (every class pet's
/// perception; 2017: the nearest creature within it in 59 of 79 unprovoked fights).
pub const AGGRESSIVE_REACH: f32 = 40.0;

/// What a pet takes on by itself, by its mode, of the creatures it sees: supporting, what its owner
/// last hurt, unless it is more than 40 m from its owner; protective, a creature going after its
/// owner; aggressive, the nearest creature within its reach (40 m; a pet that stays, its
/// missile's), an opportunistic pet the lowest in level of them and a courageous one the highest,
/// the nearest of those (Turbine, March 2005: opportunistic pets prefer weaker foes, courageous ones
/// stronger; 2017 holds one clear choice among several creatures by an opportunistic pet, which
/// took the lower in level, also the nearer, and none by a courageous one).
fn unbidden<S: Store>(s: &mut Server<S>, pet: &Pet, at: &StoredPosition) -> Option<u64> {
    for mode in [flag::SUPPORT_MASTER, flag::DEFEND_MASTER, flag::AGGRESSIVE] {
        if pet.flags & mode == 0 {
            continue;
        }
        let mut seen = None;
        for t in unbidden_by(s, pet, at, mode) {
            if sees_thing(s, at, t) {
                seen = Some(t);
                break;
            }
        }
        if seen.is_some() || mode == flag::AGGRESSIVE {
            return seen;
        }
    }
    None
}

/// What a pet would take on in one of its modes, nearest first, whether or not it sees it.
fn unbidden_by<S: Store>(s: &Server<S>, pet: &Pet, at: &StoredPosition, mode: u32) -> Vec<u64> {
    let Some(p) = s.players.values().find(|p| p.character == pet.owner) else {
        return Vec::new();
    };
    let alive_creature = |t: u64| {
        s.things
            .get(t)
            .is_some_and(|x| x.alive() && x.creature.is_some() && !s.pets.is_pet(t))
    };
    let fit = |t: u64| {
        alive_creature(t)
            && s.things
                .get(t)
                .and_then(|x| x.at)
                .and_then(|a| crate::presence::distance(&a, at))
                .is_some_and(|d| d <= ASSIST_RANGE)
    };
    let nearest = |mut v: Vec<(f32, u64)>| {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|(_, id)| id).collect::<Vec<u64>>()
    };
    match mode {
        flag::SUPPORT_MASTER => {
            let near_owner =
                crate::presence::distance(&p.position, at).is_some_and(|d| d <= JOINS_WITHIN);
            let fit_player = |t: u64| {
                player_foe(s, pet, t)
                    .and_then(|c| s.players.get(&c))
                    .and_then(|q| crate::presence::distance(&q.position, at))
                    .is_some_and(|d| d <= ASSIST_RANGE)
            };
            pet.assist
                .filter(|t| near_owner && (fit(*t) || fit_player(*t)))
                .into_iter()
                .collect()
        }
        flag::DEFEND_MASTER => nearest(
            s.things
                .by_id
                .values()
                .filter(|t| fit(t.id))
                .filter(|t| {
                    t.creature
                        .as_ref()
                        .is_some_and(|c| c.mode == Mode::Chasing && c.target == Some(pet.owner))
                })
                .filter_map(|t| crate::presence::distance(&t.at?, at).map(|d| (d, t.id)))
                .collect(),
        ),
        _ => {
            let reach = if s.pets.kind_of(pet.effect).is_some_and(|k| k.stays) {
                reach_of(s, pet.id)
            } else {
                AGGRESSIVE_REACH
            };
            // Opportunistic prefers the weakest, Courageous the strongest; then the nearest.
            let by_level = |level: i32| {
                if pet.flags & flag::OPPORTUNISTIC != 0 {
                    level
                } else if pet.flags & flag::COURAGEOUS != 0 {
                    -level
                } else {
                    0
                }
            };
            let mut v: Vec<(i32, f32, u64)> = s
                .things
                .by_id
                .values()
                .filter(|t| t.id != pet.id && alive_creature(t.id))
                .filter_map(|t| {
                    crate::presence::distance(&t.at?, at).map(|d| (by_level(t.level()), d, t.id))
                })
                .filter(|(_, d, _)| *d <= reach)
                .collect();
            v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            v.into_iter().map(|(_, _, id)| id).collect()
        }
    }
}

/// Does what stands at `at` see thing `t`?
fn sees_thing<S: Store>(s: &mut Server<S>, at: &StoredPosition, t: u64) -> bool {
    let there = s.things.get(t).and_then(|x| x.at).or_else(|| {
        s.players
            .values()
            .find(|p| p.character == t)
            .map(|p| p.position)
    });
    let Some(there) = there else {
        return false;
    };
    crate::ai::sees(s.ground.as_deref(), s.walls.as_mut(), at, &there)
}

/// How far a pet's attacks reach: the farthest of them and of what it fires at.
fn reach_of<S: Store>(s: &Server<S>, id: u64) -> f32 {
    let fired = fires(s, id).map_or(0.0, |f| f.reach);
    attacks(s, id)
        .iter()
        .map(|o| attack_reach(&o.attack))
        .fold(crate::ai::MELEE_REACH.max(fired), f32::max)
}

/// A skill a pet fires rather than strikes with: no blow of its own, its target effects making
/// another pet the world knows the kind of beside what it is fired at.
#[derive(Debug, Clone, Copy)]
struct Fires {
    skill: u32,
    reach: f32,
    every: f64,
}

/// What a pet fires, when its template's skills name something it does.
fn fires<S: Store>(s: &Server<S>, id: u64) -> Option<Fires> {
    let stats = &s.things.get(id)?.creature.as_ref()?.stats;
    stats.skills.iter().find_map(|(skill, _)| {
        let d = s.skill_table.skills.get(skill)?;
        let u = d.usage.as_ref()?;
        let makes = u.target_effects.iter().any(|e| {
            matches!(
                s.effect_table.get(*e).map(|x| &x.kind),
                Some(crate::effect_defs::Kind::Pet { .. })
            ) && s.pets.kind_of(*e).is_some()
        });
        (makes && u.behavior_other[0] == 0).then_some(Fires {
            skill: *skill,
            reach: u.max_range,
            every: f64::from(u.recovery),
        })
    })
}

/// How far one attack reaches: its skill's own greatest range, missile or not, and at least a
/// blow's reach (2017: the Sand Warrior's skill of 20 m, which throws nothing, 859 of its 878
/// attacks on a target more than 4 m off, 696 of them from 8 m or more).
fn attack_reach(a: &AttackSkill) -> f32 {
    a.max_range.max(crate::ai::MELEE_REACH)
}

/// The owner of a pet hurt a creature (at world second `now`): its supporting pets take it on
/// (2017: they joined at the owner's first hit that took health, in that same tick, 422 of 677
/// timed); one fighting another turns to it now and then ([`FOLLOWS_OWNER`]), not at once but at its
/// next think, up to [`PLAN_EVERY`] later, fighting on until then.
pub fn owner_hurt<S: Store>(s: &mut Server<S>, owner: u64, creature: u64, now: f64) {
    if s.pets.is_pet(creature) {
        return;
    }
    let mut turned = Vec::new();
    for p in s.pets.by_id.values_mut() {
        if p.owner == owner && p.order == Order::Follow {
            if p.assist != Some(creature) && p.flags & flag::SUPPORT_MASTER != 0 {
                turned.push(p.id);
            }
            p.assist = Some(creature);
        }
    }
    // A supporting pet fighting another than what its owner now hurts may turn to it.
    for id in turned {
        let fights_another = s
            .things
            .get(id)
            .and_then(|t| t.creature.as_ref())
            .is_some_and(|c| c.mode == Mode::Chasing && c.target.is_some_and(|t| t != creature));
        if fights_another && s.rng.chance(FOLLOWS_OWNER) {
            let after = f64::from(s.rng.unit()) * PLAN_EVERY;
            if let Some(p) = s.pets.by_id.get_mut(&id) {
                p.turn_to = Some((creature, now + after));
            }
        }
    }
}

/// The chance a supporting pet turns from the creature it fights to another its owner turns to and
/// hurts (2017: of the recorded players' own pets fighting a creature still alive 8 s on, those
/// whose mode supports their owner went next at the owner's new one within 8 s 53 times of 79, a
/// median 2.0 s after the owner's first attack on it). The turn waits for the pet's next think: of 37
/// such turns, 17 struck the old creature once to five times more first, the last of those up to
/// 2.5 s after the owner's first hit, and the first blow on the new one came 0.2 s to 6.4 s after it,
/// its run there included.
pub const FOLLOWS_OWNER: f32 = 0.67;

/// The world connection of a player a pet may fight: one in the world, out of portal space and
/// alive, not its owner, whom its owner may harm ([`crate::combat::may_attack_player`]), when the pet
/// has a strike to fight it with.
fn player_foe<S: Store>(s: &Server<S>, pet: &Pet, target: u64) -> Option<ConnId> {
    if target == pet.owner || player_strikes(s, pet.id).is_empty() {
        return None;
    }
    let owner = conn_of(s, pet.owner)?;
    let them = conn_of(s, target)?;
    s.players
        .get(&them)
        .filter(|p| p.trip.is_none() && p.dying.is_none() && !crate::combat::is_dead(p))?;
    crate::combat::may_attack_player(s, owner, them)
        .is_ok()
        .then_some(them)
}

/// The attacks a pet fights a player with: its strikes, never a missile nor one used where it
/// stands; one whose template names no skills at all strikes as a creature does.
fn player_strikes<S: Store>(s: &Server<S>, id: u64) -> Vec<Open> {
    let names_none = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .is_some_and(|c| c.stats.skills.is_empty());
    if names_none {
        return vec![Open {
            attack: crate::missiles::CREATURE_ATTACKS[0],
            weight: 1,
            asks: false,
        }];
    }
    attacks(s, id)
        .into_iter()
        .filter(|o| !o.attack.missile && at_itself(s, o.attack.skill).is_none())
        .collect()
}

/// A player has hurt another (`by` itself, or a pet of its, `behind` the player it counts as):
/// the attacking player's supporting pets take on what it hurt, and the hurt player's defending
/// pets take on a player that hurt it, each as its own fights allow.
pub fn player_hurt<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    (by, behind): (u64, u64),
    hurt: u64,
    now: f64,
) {
    owner_hurt(s, behind, hurt, now);
    if by != behind {
        return;
    }
    let defenders: Vec<u64> = s
        .pets
        .by_id
        .values()
        .filter(|p| {
            p.owner == hurt && p.order == Order::Follow && p.flags & flag::DEFEND_MASTER != 0
        })
        .map(|p| p.id)
        .collect();
    for id in defenders {
        defends_against(s, net, id, by);
    }
}

/// A player has hurt a pet: a self-defending one, fighting nothing, takes it on, as its own fights
/// allow.
pub fn hurt_by_player<S: Store>(s: &mut Server<S>, net: &mut ServerNet, pet: u64, by: u64) {
    if s.pets
        .by_id
        .get(&pet)
        .is_some_and(|p| p.order == Order::Follow && p.flags & flag::SELF_DEFENDING != 0)
    {
        defends_against(s, net, pet, by);
    }
}

/// A pet fighting nothing takes on a player, when it may fight it.
fn defends_against<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, player: u64) {
    let free = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .is_some_and(|c| c.target.is_none());
    let may = s
        .pets
        .by_id
        .get(&id)
        .is_some_and(|p| player_foe(s, p, player).is_some());
    if free && may {
        take_on(s, net, id, player);
    }
}

/// A pet fights a player: as it fights a creature ([`fight`]), with its strikes alone. Out of its
/// sight it closes in and gives up five seconds on with no way to the player; out of reach it
/// closes in; in reach it strikes when its next attack is due.
fn fight_player<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    clock: Clock,
) {
    let Some(there) = s
        .players
        .values()
        .find(|p| p.character == target)
        .map(|p| p.position)
    else {
        return;
    };
    let Some(at) = s.things.get(id).and_then(|t| t.at) else {
        return;
    };
    let Some(kind) = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| s.pets.kind_of(p.effect))
        .cloned()
    else {
        return;
    };
    let now = clock.local.0;
    let d = crate::presence::distance(&at, &there).unwrap_or(f32::MAX);
    if !sees_thing(s, &at, target) {
        let lost = s
            .things
            .get_mut(id)
            .and_then(|t| t.creature.as_mut())
            .is_some_and(|c| {
                if kind.stays || c.way.no_way {
                    now - *c.lost_since.get_or_insert(now) >= NO_WAY_GIVE_UP_AFTER
                } else {
                    c.lost_since = None;
                    false
                }
            });
        if lost {
            if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
                c.target = None;
                c.lost_since = None;
            }
            if let Some(p) = s.pets.by_id.get_mut(&id) {
                p.assist = p.assist.filter(|a| *a != target);
            }
            return;
        }
        if !kind.stays {
            let speed = run_speed(s, id);
            crate::ai::step_toward(s, net, id, &there, speed, 0.0, crate::ai::RUNNING, clock);
        }
        return;
    }
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.lost_since = None;
    }
    let open = payable(s, id, &player_strikes(s, id), now);
    if open.is_empty() {
        return;
    }
    let reach = open
        .iter()
        .map(|o| attack_reach(&o.attack))
        .fold(crate::ai::MELEE_REACH, f32::max);
    if d > reach {
        if !kind.stays {
            let speed = run_speed(s, id);
            crate::ai::step_toward(
                s,
                net,
                id,
                &there,
                speed,
                reach * 0.8,
                crate::ai::RUNNING,
                clock,
            );
        }
        return;
    }
    if !kind.stays {
        crate::ai::face(s, net, id, &there, clock);
    }
    let due = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .is_some_and(|c| now >= c.next_attack);
    if !due {
        return;
    }
    let Some(skill) = pick(s, &open, d) else {
        return;
    };
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.next_attack = now + ATTACK_SECONDS;
    }
    pay(s, id, skill.skill, now);
    let lands = strike_player(s, net, id, target, skill, &kind, clock);
    if kind.ends_on_strike {
        spent(s, id, lands, clock);
    }
}

/// A pet strikes a player in reach: one story with a result for each of its hits. A hit is the
/// pet's at its level, then as a player's hit on another: the target's armor against the pet off,
/// a third of what is left, its owner's and the target's kingdom perks; it lands as the blow
/// reaches the player, told as PK damage too. Returns how long until it lands, in seconds.
fn strike_player<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    skill: AttackSkill,
    kind: &PetKind,
    clock: Clock,
) -> f64 {
    let (Some(them), Some(owner)) = (
        conn_of(s, target),
        s.pets.by_id.get(&id).and_then(|p| conn_of(s, p.owner)),
    ) else {
        return 0.0;
    };
    let from = s.things.get(id).and_then(|t| t.at);
    let time_scale = crate::combat::CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1);
    let harms = harms(s, skill.skill);
    let mut rolls = Vec::new();
    for _ in 0..kind.hits.max(1) {
        let (outcome, raw) = roll_on_player(s, id, kind, harms);
        let hit = crate::pvp::hit_from(s, owner, them, from.as_ref(), raw);
        let harm = if outcome.landed() {
            crate::effects::answer_harm(s, crate::effects::On::Player(them), hit, true)
        } else {
            crate::effects::Harm::default()
        };
        rolls.push((outcome, harm));
    }
    let swing = |(outcome, harm): (Outcome, crate::effects::Harm)| crate::combat::Swing {
        skill: skill.skill,
        behavior: skill.behavior,
        time_scale,
        target,
        outcome,
        damage: harm.left,
        back: harm.back,
    };
    let mut st = crate::combat::story(s, crate::combat::Attacker::Thing(id), swing(rolls[0]));
    if let ServerMessage::DoStory(e) = &mut st {
        e.action.bits = if strikes_as_basic(skill.skill) {
            crate::combat::BASIC_SWING
        } else {
            crate::missiles::SPECIAL
        };
        for r in rolls.iter().skip(1) {
            e.action.hooks.push(swing(*r).hook());
        }
    }
    crate::combat::pk_harm(s, &mut st, target, clock.local.0);
    crate::combat::to_all_seeing(s, net, id, &st);
    let played = crate::timings::of_thing(s, id, skill.behavior);
    let lands = crate::timings::lands(&played, 1, time_scale);
    for (outcome, harm) in rolls {
        if outcome.landed() {
            s.after(
                clock,
                lands,
                crate::Timer::PetStrikeLandsOnPlayer {
                    pet: id,
                    target: them,
                    harm,
                },
            );
        }
    }
    lands
}

/// How a pet's hit on a player comes out, and its damage before the player's armor.
fn roll_on_player<S: Store>(
    s: &mut Server<S>,
    id: u64,
    kind: &PetKind,
    harms: bool,
) -> (Outcome, i32) {
    if !harms {
        return (Outcome::Miss, 0);
    }
    if !s.rng.chance(kind.lands) {
        return (Outcome::Evade, 0);
    }
    let level = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map_or(1, |c| c.stats.level);
    let hit = pet_hit(&mut s.rng, kind, level, 0);
    let by = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| s.players.values().find(|q| q.character == p.owner))
        .map_or(1.0, |p| crate::combat_perks::pet_damage(s, p));
    (
        Outcome::Hit,
        dereth_primitives::num::to_i32_f64((f64::from(hit) * by).round()),
    )
}

/// The player a hit counts as by: a player itself, or a pet's owner.
#[must_use]
pub fn player_behind<S: Store>(s: &Server<S>, by: u64) -> Option<u64> {
    if s.players.values().any(|p| p.character == by) {
        return Some(by);
    }
    s.pets.by_id.get(&by).map(|p| p.owner)
}

/// How often a pet attacks, in seconds (2017: the Lasher a median 1.18 s on one target).
pub const ATTACK_SECONDS: f64 = 1.18;

/// A pet fights its target: within its attacks' reach it attacks, else it closes in (a pet that
/// stays only turns to it, and waits).
fn fight<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, target: u64, clock: Clock) {
    if s.things.get(target).is_none() {
        fight_player(s, net, id, target, clock);
        return;
    }
    let Some(there) = s.things.get(target).and_then(|t| t.at) else {
        return;
    };
    let Some(at) = s.things.get(id).and_then(|t| t.at) else {
        return;
    };
    let Some(kind) = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| s.pets.kind_of(p.effect))
        .cloned()
    else {
        return;
    };
    let d = crate::presence::distance(&at, &there).unwrap_or(f32::MAX);
    // Out of its sight it attacks nothing: it closes in, and gives up after five seconds with no
    // way to its target (a pet that stays never has one).
    if !sees_thing(s, &at, target) {
        let now = clock.local.0;
        let lost = s
            .things
            .get_mut(id)
            .and_then(|t| t.creature.as_mut())
            .is_some_and(|c| {
                if kind.stays || c.way.no_way {
                    now - *c.lost_since.get_or_insert(now) >= NO_WAY_GIVE_UP_AFTER
                } else {
                    c.lost_since = None;
                    false
                }
            });
        if lost {
            if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
                c.target = None;
                c.lost_since = None;
            }
            if let Some(p) = s.pets.by_id.get_mut(&id) {
                p.assist = p.assist.filter(|a| *a != target);
            }
            return;
        }
        if !kind.stays {
            let speed = run_speed(s, id);
            crate::ai::step_toward(s, net, id, &there, speed, 0.0, crate::ai::RUNNING, clock);
        }
        return;
    }
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.lost_since = None;
    }
    if let Some(f) = fires(s, id) {
        let due = s
            .things
            .get(id)
            .and_then(|t| t.creature.as_ref())
            .is_some_and(|c| clock.local.0 >= c.next_attack);
        if due && d <= f.reach {
            if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
                c.next_attack = clock.local.0 + f.every;
            }
            leaves(s, net, id, target, f.skill, clock);
        }
        return;
    }
    let all = attacks(s, id);
    let open = payable(s, id, &all, clock.local.0);
    if open.is_empty() && !all.is_empty() {
        // It can pay for none of its attacks: it waits for its vigor.
        return;
    }
    let reach = open
        .iter()
        .map(|o| attack_reach(&o.attack))
        .fold(crate::ai::MELEE_REACH, f32::max);
    // Closing in to use an attack drawn out of its reach: on until it reaches.
    let closing = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| p.closing)
        .and_then(|skill| open.iter().find(|o| o.attack.skill == skill))
        .map(|o| o.attack);
    if closing.is_none() {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.closing = None;
        }
    }
    if let Some(a) = closing.filter(|a| d > attack_reach(a)) {
        let speed = run_speed(s, id);
        crate::ai::step_toward(
            s,
            net,
            id,
            &there,
            speed,
            attack_reach(&a) * 0.8,
            crate::ai::RUNNING,
            clock,
        );
        return;
    }
    let where_it_stands = open.iter().any(|o| at_itself(s, o.attack.skill).is_some());
    if d > reach && !where_it_stands {
        if kind.stays {
            return;
        }
        let speed = run_speed(s, id);
        crate::ai::step_toward(
            s,
            net,
            id,
            &there,
            speed,
            reach * 0.8,
            crate::ai::RUNNING,
            clock,
        );
        return;
    }
    if !kind.stays {
        crate::ai::face(s, net, id, &there, clock);
    }
    let due = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .is_some_and(|c| clock.local.0 >= c.next_attack);
    if !due {
        return;
    }
    let skill = if let Some(a) = closing {
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.closing = None;
            p.missed = false;
        }
        a
    } else if let Some(a) = closes_for(s, id, &open, d, kind.stays) {
        // Its last missile did not land, and it drew an attack that does not reach: it closes in.
        if let Some(p) = s.pets.by_id.get_mut(&id) {
            p.closing = Some(a.skill);
        }
        return;
    } else {
        // A pet whose template names no skills at all strikes as a creature does.
        pick(s, &open, d).unwrap_or(crate::missiles::CREATURE_ATTACKS[0])
    };
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.next_attack = clock.local.0 + ATTACK_SECONDS;
    }
    pay(s, id, skill.skill, clock.local.0);
    let lands = if let Some(radius) = at_itself(s, skill.skill) {
        let lands = blast(s, net, id, target, (skill, radius), &kind, clock);
        // It attacks again only once what it used where it stands has landed.
        if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
            c.next_attack = c.next_attack.max(clock.local.0 + lands);
        }
        lands
    } else if skill.missile {
        launch(s, net, id, target, skill, d, clock)
    } else {
        let lands = strike(s, net, id, target, skill, &kind, clock);
        // A strike that does damage taunts as it lands; one that does none, as it is struck.
        if kind.taunts && !harms(s, skill.skill) {
            leaves(s, net, id, target, skill.skill, clock);
            taunted(s, net, target, id, clock);
        }
        lands
    };
    if kind.ends_on_strike {
        spent(s, id, lands, clock);
    }
}

/// A pet that ends on its strike has struck: it attacks no more, and ends as its strike lands. Its
/// end comes after what the strike carries, which lands first in the same moment.
fn spent<S: Store>(s: &mut Server<S>, id: u64, lands: f64, clock: Clock) {
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.next_attack = f64::INFINITY;
    }
    s.after(clock, lands, crate::Timer::PetSpent { pet: id });
}

/// A pet's strike has landed and it ends on its strike: it dies as if ordered to.
pub fn strike_ends<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, clock: Clock) {
    if s.things.get(id).is_some_and(Thing::alive) {
        dies(s, net, id, 0, clock);
    }
}

/// How a pet's strike on a creature comes out, and what it takes: a share of strikes land (none
/// critical); a hit takes its kind's number times the pet's level squared, varied either side,
/// less the creature's armor, at least 1 (2017: Lasher hits 200 x U(0.5, 1.5) at levels 52-54,
/// armor a point a point; no criticals in about 30,800 pet strikes). A skill that does no damage
/// takes nothing (2017: the Taunt Orb's, 50 of 50 results with no health taken; Living Armor's,
/// which leaves the same taunt and does damage, 247 hits that took health).
fn roll<S: Store>(
    s: &mut Server<S>,
    id: u64,
    target: u64,
    kind: &PetKind,
    harms: bool,
) -> (Outcome, i32) {
    if !harms {
        return (Outcome::Miss, 0);
    }
    if !s.rng.chance(kind.lands) {
        return (Outcome::Evade, 0);
    }
    let level = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map_or(1, |c| c.stats.level);
    let armor = s
        .things
        .get(target)
        .and_then(|t| t.creature.as_ref())
        .map_or(0, |c| c.stats.armor);
    let hit = pet_hit(&mut s.rng, kind, level, armor);
    let by = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| s.players.values().find(|q| q.character == p.owner))
        .map_or(1.0, |p| crate::combat_perks::pet_damage(s, p));
    let hit = dereth_primitives::num::to_i32_f64((f64::from(hit) * by).round());
    (Outcome::Hit, hit)
}

/// What a pet's strike comes to once the creature's effects have watched it.
fn answered<S: Store>(
    s: &mut Server<S>,
    target: u64,
    outcome: Outcome,
    damage: i32,
) -> crate::effects::Harm {
    if outcome.landed() {
        crate::effects::answer_harm(s, crate::effects::On::Creature(target), damage, false)
    } else {
        crate::effects::Harm::default()
    }
}

/// A pet's hit at its level on a creature of this armor.
#[must_use]
pub fn pet_hit(rng: &mut crate::rng::Rng, kind: &PetKind, level: i32, armor: i32) -> i32 {
    #[allow(clippy::cast_precision_loss)]
    let l = level.max(1) as f32;
    let base = kind.per_level_squared * l * l;
    let v = rng.between(1.0 - kind.variance, 1.0 + kind.variance);
    #[allow(clippy::cast_precision_loss)]
    let hit = base * v - armor as f32;
    dereth_primitives::num::to_i32(hit.round()).max(1)
}

/// A pet's armor against a creature's hit: its kind's at its level, when its kind gives one.
#[must_use]
pub fn armor_of<S: Store>(s: &Server<S>, id: u64) -> Option<f32> {
    let kind = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| s.pets.kind_of(p.effect))?;
    let level = s.things.get(id).map_or(1, Thing::level);
    #[allow(clippy::cast_precision_loss)]
    kind.armor_at(level).map(|a| a as f32)
}

/// Is a pet's strike told as a basic attack? By the skill, each always one way or the other, and
/// nothing in its definition tells which (2017, pets on creatures, with the flag: 490 13,839, 491
/// 13,413, 1098 376, 1023 288, 1845 18, 1846 15, 492 7, 1818 3; without it: 848 14,149, 865 13,271,
/// 838 4,335, 847 415, 1024 26).
#[must_use]
pub const fn strikes_as_basic(skill: u32) -> bool {
    matches!(skill, 490 | 491 | 492 | 1023 | 1098 | 1818 | 1845 | 1846)
}

/// A pet strikes a creature in reach: one story of the pet's with a result for each of its hits,
/// and one for each other creature its skill's area reaches (with the basic-attack flag by its
/// skill), the hits landing together as its blow reaches the creatures. Returns how long until
/// they land, in seconds.
fn strike<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    skill: AttackSkill,
    kind: &PetKind,
    clock: Clock,
) -> f64 {
    let clock_free = crate::combat::CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1);
    let harms = harms(s, skill.skill);
    let mut rolls = Vec::new();
    for _ in 0..kind.hits.max(1) {
        let (outcome, damage) = roll(s, id, target, kind, harms);
        rolls.push((target, outcome, answered(s, target, outcome, damage)));
    }
    for t in also_reached(s, id, target, skill.skill) {
        let (outcome, damage) = roll(s, id, t, kind, harms);
        rolls.push((t, outcome, answered(s, t, outcome, damage)));
    }
    let swing =
        |(target, outcome, harm): (u64, Outcome, crate::effects::Harm)| crate::combat::Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: clock_free,
            target,
            outcome,
            damage: harm.left,
            back: harm.back,
        };
    let mut st = crate::combat::story(s, crate::combat::Attacker::Thing(id), swing(rolls[0]));
    if let ServerMessage::DoStory(e) = &mut st {
        e.action.bits = if strikes_as_basic(skill.skill) {
            crate::combat::BASIC_SWING
        } else {
            crate::missiles::SPECIAL
        };
        for r in rolls.iter().skip(1) {
            e.action.hooks.push(swing(*r).hook());
        }
    }
    crate::combat::to_all_seeing(s, net, id, &st);
    let played = crate::timings::of_thing(s, id, skill.behavior);
    let lands = crate::timings::lands(&played, 1, clock_free);
    for (target, outcome, harm) in rolls {
        if outcome.landed() {
            s.after(
                clock,
                lands,
                crate::Timer::ThingStrikeLands {
                    by: id,
                    target,
                    skill: skill.skill,
                    harm,
                },
            );
        } else if outcome == Outcome::Evade {
            evaded_by(s, net, target, id, clock);
        }
    }
    lands
}

/// Does a pet's skill do damage: not one its definition marks as doing none (a skill the server has
/// no definition of does).
fn harms<S: Store>(s: &Server<S>, skill: u32) -> bool {
    s.skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.as_ref())
        .is_none_or(|u| u.ui_flags & crate::skill_use::ui_flag::NON_DAMAGING == 0)
}

/// The other creatures a pet's strike reaches besides its target: for a skill whose hook has an area,
/// every live creature whose body is within its radius of the target's that the pet's owner may
/// harm, never a pet (2017: the Wax Statue's skill reaches 30 m and falls on all within 10 m of what
/// it strikes, as its hook's area says).
fn also_reached<S: Store>(s: &Server<S>, pet: u64, target: u64, skill: u32) -> Vec<u64> {
    let radius = s
        .skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.as_ref())
        .and_then(|u| {
            u.hooks
                .iter()
                .filter(|h| h.flags & crate::skill_use::hook_flag::AREA != 0)
                .map(|h| h.radius)
                .reduce(f32::max)
        })
        .unwrap_or(0.0);
    if radius <= 0.0 {
        return Vec::new();
    }
    let Some(world) = s.pets.by_id.get(&pet).and_then(|p| conn_of(s, p.owner)) else {
        return Vec::new();
    };
    let Some(there) = s.things.get(target).and_then(|t| t.at) else {
        return Vec::new();
    };
    let body = crate::reach::body_of(s, target);
    crate::skill_use::area_targets(s, world, &there, body, radius)
        .into_iter()
        .filter(|t| *t != target && *t != pet && !s.pets.is_pet(*t))
        .collect()
}

/// A pet's missile flies at this many meters a second, loosed at its throw's hook (2017: the Lasher's
/// impact a windup over the time scale + distance / 59 m/s after its throw, 2,110 throws).
pub const MISSILE_SPEED: f32 = 59.0;

/// A pet throws its missile: the throw's story now (the pet's, naming its target), the landing
/// told by what it lands on after the flight. Returns the flight, in seconds.
fn launch<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    skill: AttackSkill,
    distance: f32,
    clock: Clock,
) -> f64 {
    let ts = crate::combat::CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1);
    let mut st = crate::combat::story(
        s,
        crate::combat::Attacker::Thing(id),
        crate::combat::Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: ts,
            target,
            outcome: Outcome::Hit,
            damage: 0,
            back: 0,
        },
    );
    if let ServerMessage::DoStory(e) = &mut st {
        e.action.bits = crate::missiles::SPECIAL;
        let mut missile = auberean_protocol::types::StoryHook {
            bits: crate::missiles::MISSILE_HOOK,
            target,
            ..auberean_protocol::types::StoryHook::default()
        };
        missile.numbers[1] = 1;
        e.action.hooks.truncate(1);
        e.action.hooks.push(missile);
    }
    crate::combat::to_all_seeing(s, net, id, &st);
    let played = crate::timings::of_thing(s, id, skill.behavior);
    let flight = played.hook(1) / ts + distance / MISSILE_SPEED;
    s.after(
        clock,
        f64::from(flight),
        crate::Timer::PetMissile {
            pet: id,
            target,
            skill,
        },
    );
    f64::from(flight)
}

/// A pet's missile lands: what it lands on tells the landing, a result for its target and, for a
/// missile that falls on all near (the rift's), for every creature that near.
pub fn lands<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    pet: u64,
    target: u64,
    skill: AttackSkill,
    clock: Clock,
) {
    let Some(kind) = s
        .pets
        .by_id
        .get(&pet)
        .and_then(|p| s.pets.kind_of(p.effect))
        .cloned()
    else {
        return;
    };
    let Some(there) = s
        .things
        .get(target)
        .filter(|t| t.alive())
        .and_then(|t| t.at)
    else {
        if let Some(p) = s.pets.by_id.get_mut(&pet) {
            p.missed = true;
        }
        return;
    };
    // Whether it landed, as the pet's next attack reads it: its target was in its sight or not. One
    // out of its sight it does not reach: the missile meets what stands between them, and misses.
    let from = s.things.get(pet).and_then(|t| t.at);
    let blocked = from
        .is_some_and(|from| !crate::ai::sees(s.ground.as_deref(), s.walls.as_mut(), &from, &there));
    if let Some(p) = s.pets.by_id.get_mut(&pet) {
        p.missed = blocked;
    }
    let mut hit = vec![target];
    if kind.area > 0.0 && !blocked {
        hit.extend(
            s.things
                .by_id
                .values()
                .filter(|t| t.id != target && t.alive() && t.creature.is_some())
                .filter(|t| !s.pets.is_pet(t.id) && s.players.values().all(|p| p.character != t.id))
                .filter(|t| {
                    t.at.and_then(|a| crate::presence::distance(&a, &there))
                        .is_some_and(|d| d <= kind.area)
                })
                .map(|t| t.id),
        );
    }
    let mut hooks = Vec::new();
    let mut landed = Vec::new();
    let mut evaded = Vec::new();
    for t in hit {
        let (outcome, damage) = if blocked {
            (Outcome::Miss, 0)
        } else {
            roll(s, pet, t, &kind, harms(s, skill.skill))
        };
        let harm = answered(s, t, outcome, damage);
        hooks.push(
            crate::combat::Swing {
                skill: skill.skill,
                behavior: skill.behavior,
                time_scale: 1.0,
                target: t,
                outcome,
                damage: harm.left,
                back: harm.back,
            }
            .hook(),
        );
        if outcome.landed() {
            landed.push((t, harm));
        } else if outcome == Outcome::Evade {
            evaded.push(t);
        }
    }
    let told = ServerMessage::DoStory(auberean_protocol::physics::ObjectEvent {
        sender: crate::inventory::visual(s, target),
        action: auberean_protocol::types::PhysicsStory {
            bits: crate::missiles::SPECIAL_ARRIVAL,
            attacker: pet,
            skill: skill.skill,
            hooks,
            ..auberean_protocol::types::PhysicsStory::default()
        },
    });
    crate::combat::to_all_seeing(s, net, target, &told);
    for (t, harm) in landed {
        struck_by_pet(s, net, t, (pet, skill.skill), harm.left, clock);
        crate::effects::harm_back(s, net, pet, t, harm.back, clock);
    }
    for t in evaded {
        evaded_by(s, net, t, pet, clock);
    }
}

/// A creature a pet taunted may turn on it, as on a pet that strikes it.
fn taunted<S: Store>(s: &mut Server<S>, net: &mut ServerNet, target: u64, pet: u64, clock: Clock) {
    turn_on_pet(s, net, target, pet, clock);
}

/// Does this pet never attack: its template names skills, and none of them attacks, whatever is on
/// it?
fn never_attacks<S: Store>(s: &Server<S>, id: u64) -> bool {
    let Some(stats) = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map(|c| &c.stats)
    else {
        return false;
    };
    !stats.skills.is_empty()
        && fires(s, id).is_none()
        && stats.skills.iter().all(|(skill, rating)| {
            crate::missiles::attack_skill(&s.skill_table, *skill, *rating).is_none()
        })
}

/// One of a pet's attacks open to it now: the attack, its weight in the draw, and whether it asks
/// for an effect on the pet.
#[derive(Debug, Clone, Copy)]
struct Open {
    attack: AttackSkill,
    weight: u32,
    asks: bool,
}

/// A pet's attacks: its template's skills that attack, as the effects on it allow (what its owner
/// put on it may open one and bar another), those its kind lists alone with their weights (a kind
/// that lists none: all, alike), never the one its kind uses as it is killed.
fn attacks<S: Store>(s: &Server<S>, id: u64) -> Vec<Open> {
    let Some(stats) = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map(|c| &c.stats)
    else {
        return Vec::new();
    };
    let kind = s.pets.by_id.get(&id).and_then(|p| s.pets.kind_of(p.effect));
    let listed = kind.map(|k| k.attacks.as_slice()).unwrap_or_default();
    let at_death = kind.and_then(|k| k.death_attack);
    let weight = |skill: u32| {
        if listed.is_empty() {
            Some(1)
        } else {
            listed.iter().find(|(k, _)| *k == skill).map(|(_, w)| *w)
        }
    };
    let on = crate::effects::records_of(s, crate::effects::On::Creature(id));
    let carries = |state: &u32| on.iter().any(|e| e.state == *state);
    let usage = |skill: u32| {
        s.skill_table
            .skills
            .get(&skill)
            .and_then(|d| d.usage.as_ref())
    };
    stats
        .skills
        .iter()
        .filter(|(skill, _)| {
            Some(*skill) != at_death
                && usage(*skill).is_none_or(|u| {
                    u.required_effects.iter().all(carries) && !u.barring_effects.iter().any(carries)
                })
        })
        .filter_map(|(skill, rating)| {
            Some(Open {
                attack: crate::missiles::attack_skill(&s.skill_table, *skill, *rating)?,
                weight: weight(*skill)?,
                asks: usage(*skill).is_some_and(|u| !u.required_effects.is_empty()),
            })
        })
        .collect()
}

/// The attack a pet uses at this attack: of its attacks that reach its target (one used where the
/// pet stands reaching it wherever it is; one that asks for
/// an effect on the pet before any other), one drawn by their weights (2017, by a pet's attacks in
/// reach of where its target stood: the Sand Warrior's three alike within 4 m, 313, 338 and 336;
/// the Sand Fiend's two 6,747 and 6,397; the Vindicator's two 3,197 and 3,122; the Avenger's two
/// 3,019 and 3,175).
fn pick<S: Store>(s: &mut Server<S>, open: &[Open], distance: f32) -> Option<AttackSkill> {
    let near: Vec<&Open> = open
        .iter()
        .filter(|o| distance <= attack_reach(&o.attack) || at_itself(s, o.attack.skill).is_some())
        .collect();
    let asks = near.iter().any(|o| o.asks);
    let from: Vec<&Open> = near.into_iter().filter(|o| o.asks || !asks).collect();
    #[allow(clippy::cast_precision_loss)]
    let i = s.rng.weighted(from.iter().map(|o| o.weight as f32))?;
    from.get(i).map(|o| o.attack)
}

/// The attack a pet closes in to use, if it does: only after its last missile did not land, and
/// never for one that stays; then one drawn among all its attacks by their weights (one that asks
/// for an effect on the pet before any other), which does not reach its target (2017, a Lasher's
/// throw from beyond 4 m: a bite followed 45 of the 117 whose missile was never told landing, 242 of
/// the 3,495 told landing).
fn closes_for<S: Store>(
    s: &mut Server<S>,
    id: u64,
    open: &[Open],
    distance: f32,
    stays: bool,
) -> Option<AttackSkill> {
    if stays || !s.pets.by_id.get(&id).is_some_and(|p| p.missed) {
        return None;
    }
    let asks = open.iter().any(|o| o.asks);
    let from: Vec<&Open> = open.iter().filter(|o| o.asks || !asks).collect();
    #[allow(clippy::cast_precision_loss)]
    let i = s.rng.weighted(from.iter().map(|o| o.weight as f32))?;
    let drawn = from.get(i)?.attack;
    if distance > attack_reach(&drawn) {
        return Some(drawn);
    }
    if let Some(p) = s.pets.by_id.get_mut(&id) {
        p.missed = false;
    }
    None
}

/// The radius of an attack used where the pet stands: one whose targets include its user and whose
/// hook has an area (none for any other).
fn at_itself<S: Store>(s: &Server<S>, skill: u32) -> Option<f32> {
    let u = s.skill_table.skills.get(&skill)?.usage.as_ref()?;
    if u.valid_targets & aim::SELF == 0 {
        return None;
    }
    u.hooks
        .iter()
        .filter(|h| h.flags & crate::skill_use::hook_flag::AREA != 0)
        .map(|h| h.radius)
        .reduce(f32::max)
        .filter(|r| *r > 0.0)
}

/// What an attack costs a pet in vigor, by its definition and the pet's greatest vigor.
fn vigor_cost<S: Store>(s: &Server<S>, id: u64, skill: u32) -> f32 {
    let max = s.things.get(id).map_or(0, |t| t.max_vigor);
    let Some(u) = s
        .skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.as_ref())
    else {
        return 0.0;
    };
    #[allow(clippy::cast_precision_loss)]
    let cost = crate::skill_use::vigor_cost(u, max, crate::skill_use::HeldVigor::default()) as f32;
    cost.max(0.0)
}

/// A pet's vigor now, for a pet whose kind pays its attacks' vigor: what it had left when it last
/// paid, and what has come back since at its kind's rate, at most its greatest (none for a kind that
/// pays nothing).
fn vigor_now<S: Store>(s: &Server<S>, id: u64, now: f64) -> Option<f32> {
    let pet = s.pets.by_id.get(&id)?;
    let rate = s.pets.kind_of(pet.effect)?.vigor_per_second?;
    #[allow(clippy::cast_precision_loss)]
    let max = s.things.get(id).map_or(0, |t| t.max_vigor) as f32;
    Some(match pet.vigor {
        None => max,
        #[allow(clippy::cast_possible_truncation)]
        Some((when, left)) => (left + rate * (now - when).max(0.0) as f32).min(max),
    })
}

/// The attacks a pet can pay for now: all of them, for a kind that pays nothing.
fn payable<S: Store>(s: &Server<S>, id: u64, open: &[Open], now: f64) -> Vec<Open> {
    let Some(vigor) = vigor_now(s, id, now) else {
        return open.to_vec();
    };
    open.iter()
        .filter(|o| vigor_cost(s, id, o.attack.skill) <= vigor)
        .copied()
        .collect()
}

/// A pet that pays its attacks' vigor pays for one.
fn pay<S: Store>(s: &mut Server<S>, id: u64, skill: u32, now: f64) {
    let Some(vigor) = vigor_now(s, id, now) else {
        return;
    };
    let left = (vigor - vigor_cost(s, id, skill)).max(0.0);
    if let Some(p) = s.pets.by_id.get_mut(&id) {
        p.vigor = Some((now, left));
    }
    if let Some(t) = s.things.get_mut(id) {
        t.vigor = dereth_primitives::num::to_i32(left.floor());
    }
}

/// A pet uses an attack where it stands: one story of the pet's, a result for each creature its
/// owner may harm within the attack's radius of the pet (never a pet; none when nothing is), the
/// hits landing together as the blow does; then its skill's user effects go on the pet. Returns how
/// long until they land, in seconds.
fn blast<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    (skill, radius): (AttackSkill, f32),
    kind: &PetKind,
    clock: Clock,
) -> f64 {
    let (rolls, clock_free) = blast_told(s, net, id, target, (skill, radius), kind, false);
    let played = crate::timings::of_thing(s, id, skill.behavior);
    let lands = crate::timings::lands(&played, 1, clock_free);
    for (target, outcome, harm) in rolls {
        if outcome.landed() {
            s.after(
                clock,
                lands,
                crate::Timer::ThingStrikeLands {
                    by: id,
                    target,
                    skill: skill.skill,
                    harm,
                },
            );
        } else if outcome == Outcome::Evade {
            evaded_by(s, net, target, id, clock);
        }
    }
    s.after(
        clock,
        lands,
        crate::Timer::PetUserEffects {
            pet: id,
            skill: skill.skill,
        },
    );
    lands
}

/// A pet's attack falls where it stands: on every creature its owner may harm within its radius of
/// the pet, never a pet, each rolled and the story told to all who see it. With `effects_land`, an
/// attack that does no damage of its own lands by the kind's share of strikes that land, for what
/// it leaves. Returns each roll and the story's time scale.
fn blast_told<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    (skill, radius): (AttackSkill, f32),
    kind: &PetKind,
    effects_land: bool,
) -> (Vec<(u64, Outcome, crate::effects::Harm)>, f32) {
    let reached = match (
        s.pets.by_id.get(&id).and_then(|p| conn_of(s, p.owner)),
        s.things.get(id).and_then(|t| t.at),
    ) {
        (Some(world), Some(at)) => {
            let body = crate::reach::body_of(s, id);
            crate::skill_use::area_targets(s, world, &at, body, radius)
                .into_iter()
                .filter(|t| *t != id && !s.pets.is_pet(*t))
                .collect()
        }
        _ => Vec::new(),
    };

    let clock_free = crate::combat::CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1);
    let harms = harms(s, skill.skill);
    let mut rolls = Vec::new();
    for t in reached {
        let (outcome, damage) = if effects_land && !harms {
            let lands = s.rng.chance(kind.lands);
            (if lands { Outcome::Hit } else { Outcome::Evade }, 0)
        } else {
            roll(s, id, t, kind, harms)
        };
        rolls.push((t, outcome, answered(s, t, outcome, damage)));
    }
    let swing =
        |(target, outcome, harm): (u64, Outcome, crate::effects::Harm)| crate::combat::Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: clock_free,
            target,
            outcome,
            damage: harm.left,
            back: harm.back,
        };
    let first =
        rolls
            .first()
            .copied()
            .unwrap_or((target, Outcome::Miss, crate::effects::Harm::default()));
    let mut st = crate::combat::story(s, crate::combat::Attacker::Thing(id), swing(first));
    if let ServerMessage::DoStory(e) = &mut st {
        e.action.bits = crate::missiles::SPECIAL;
        if rolls.is_empty() {
            e.action.hooks.clear();
        }
        for r in rolls.iter().skip(1) {
            e.action.hooks.push(swing(*r).hook());
        }
    }
    crate::combat::to_all_seeing(s, net, id, &st);
    (rolls, clock_free)
}

/// A pet killed uses the attack its kind names for its death where it stands, before it falls: on
/// every creature its owner may harm within the attack's area of the pet, landing at once where it
/// lands, its harm its owner's and its skill's target effects cast by the pet; one that does no
/// damage of its own lands by the kind's share of strikes that land, for what it leaves (2017: each
/// Taunt Orb killed in view, 11 of 11, used its blast as the killing blow came, a result for the
/// creature beside it, then fell).
fn death_attack<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, clock: Clock) {
    let Some((kind, owner)) = s
        .pets
        .by_id
        .get(&id)
        .and_then(|p| Some((s.pets.kind_of(p.effect)?.clone(), p.owner)))
    else {
        return;
    };
    let Some(skill) = kind.death_attack else {
        return;
    };
    let rating = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .and_then(|c| c.stats.skills.iter().find(|(k, _)| *k == skill))
        .map(|(_, r)| *r);
    let Some(attack) = rating.and_then(|r| crate::missiles::attack_skill(&s.skill_table, skill, r))
    else {
        return;
    };
    let radius = s
        .skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.as_ref())
        .and_then(|u| {
            u.hooks
                .iter()
                .filter(|h| h.flags & crate::skill_use::hook_flag::AREA != 0)
                .map(|h| h.radius)
                .reduce(f32::max)
        })
        .unwrap_or(0.0);
    let (rolls, _) = blast_told(s, net, id, 0, (attack, radius), &kind, true);
    for (target, outcome, harm) in rolls {
        if !outcome.landed() {
            continue;
        }
        if harm.left > 0 {
            let by = (owner, id, skill);
            crate::combat::hurt_creature_by_skill(s, net, target, by, harm.left, clock);
        }
        leaves(s, net, id, target, skill, clock);
    }
}

/// An attack a pet used where it stands has landed: its skill's user effects go on the pet, cast by
/// it at its level.
pub fn user_effects<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    pet: u64,
    skill: u32,
    clock: Clock,
) {
    if !s.things.get(pet).is_some_and(Thing::alive) {
        return;
    }
    let states = s
        .skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.as_ref())
        .map(|u| u.user_effects.clone())
        .unwrap_or_default();
    #[allow(clippy::cast_precision_loss)]
    let level = s
        .things
        .get(pet)
        .and_then(|t| t.creature.as_ref())
        .map_or(1.0, |c| c.stats.level as f32);
    for state in states {
        let cast = crate::effects::Cast {
            caster: pet,
            spellcraft: level,
            ..crate::effects::Cast::default()
        };
        crate::effects::apply_on(
            s,
            net,
            crate::effects::On::Creature(pet),
            state,
            cast,
            clock,
        );
    }
}

/// A pet's own effect takes its health: it is shown wounded, and with none left it dies as an
/// ordered pet does.
pub fn hurts_itself<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    damage: i32,
    clock: Clock,
) {
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let was = t.health as f32 / t.max_health.max(1) as f32;
    t.health = (t.health - damage).max(0);
    #[allow(clippy::cast_precision_loss)]
    let share = t.health as f32 / t.max_health.max(1) as f32;
    if t.health == 0 {
        dies(s, net, id, 0, clock);
        return;
    }
    crate::combat::wounded(s, net, id, share, was);
}

/// The chance a creature fighting another turns on a pet that strikes it (2017: 590 of 958).
pub const TURNS_ON_PET: f32 = 0.62;

/// A strike lands on a thing: a pet loses health (shown wounded at 80% or less, dying with none
/// left), and one that defends itself fights back what struck it when it fights nothing else; a
/// creature a pet struck is hurt as its owner's, and fights the pet (turning from another three
/// times in five); one another creature struck is hurt by that creature.
pub fn struck<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    target: u64,
    (by, skill): (u64, u32),
    damage: i32,
    clock: Clock,
) {
    if let Some(pet) = s.pets.by_id.get(&target).cloned() {
        let Some(t) = s.things.get_mut(target) else {
            return;
        };
        #[allow(clippy::cast_precision_loss)]
        let was = t.health as f32 / t.max_health.max(1) as f32;
        t.health = (t.health - damage).max(0);
        t.last_hurt = clock.local.0;
        #[allow(clippy::cast_precision_loss)]
        let share = t.health as f32 / t.max_health.max(1) as f32;
        if t.health == 0 {
            dies(s, net, target, by, clock);
            return;
        }
        crate::combat::wounded(s, net, target, share, was);
        let free = s
            .things
            .get(target)
            .and_then(|t| t.creature.as_ref())
            .is_some_and(|c| c.target.is_none());
        if free && pet.order == Order::Follow && pet.flags & flag::SELF_DEFENDING != 0 {
            take_on(s, net, target, by);
        }
        return;
    }
    if !s.pets.is_pet(by) {
        // A creature's strike on another: it is hurt by that creature, which no player is.
        crate::combat::hurt_creature_by_skill(s, net, target, (by, by, skill), damage, clock);
        return;
    }
    struck_by_pet(s, net, target, (by, skill), damage, clock);
}

/// A pet's hit lands on a creature: it is hurt as the pet's owner's, and fights the pet (turning
/// from another three times in five).
fn struck_by_pet<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    target: u64,
    (by, skill): (u64, u32),
    damage: i32,
    clock: Clock,
) {
    let Some(owner) = s.pets.by_id.get(&by).map(|p| p.owner) else {
        return;
    };
    crate::combat::hurt_creature_by_skill(s, net, target, (owner, by, skill), damage, clock);
    leaves(s, net, by, target, skill, clock);
    turn_on_pet(s, net, target, by, clock);
}

/// A creature evaded a pet's strike: it fights the pet as it would one that landed (2017: of
/// creatures at rest whose first strike from a pet was evaded, 6 of 28 went for the pet before any
/// strike of the pet's landed; 36 of 152 after a first strike that landed, before the pet's next
/// landed).
fn evaded_by<S: Store>(s: &mut Server<S>, net: &mut ServerNet, target: u64, by: u64, clock: Clock) {
    if !s.pets.is_pet(target) {
        turn_on_pet(s, net, target, by, clock);
    }
}

/// What a pet's strike leaves on the creature it reached: each of its skill's target effects, cast by
/// the pet at its level; one that summons makes its pet beside the creature, to go after it, unless
/// its owner has as many as it may. Only on a creature its owner may harm, and never on a pet or a
/// player.
fn leaves<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    pet: u64,
    target: u64,
    skill: u32,
    clock: Clock,
) {
    let Some(owner) = s.pets.by_id.get(&pet).map(|p| p.owner) else {
        return;
    };
    let Some(world) = conn_of(s, owner) else {
        return;
    };
    let Some(there) = s
        .things
        .get(target)
        .filter(|t| t.alive() && t.creature.is_some() && !s.pets.is_pet(target))
        .and_then(|t| t.at)
    else {
        return;
    };
    if crate::combat::may_attack_thing(s, world, target).is_err() {
        return;
    }
    let Some(u) = s
        .skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.usage.clone())
    else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let level = s
        .things
        .get(pet)
        .and_then(|t| t.creature.as_ref())
        .map_or(1.0, |c| c.stats.level as f32);
    for state in &u.target_effects {
        let summons = matches!(
            s.effect_table.get(*state).map(|d| &d.kind),
            Some(crate::effect_defs::Kind::Pet { .. })
        );
        if summons {
            if !too_many(s, owner, skill, &[*state]) {
                let aim = (Some(there), Some(target));
                crate::skill_use::summon_from(s, net, world, (&u, *state), level, aim, clock);
            }
            continue;
        }
        if piles_up(s, pet, target, *state) {
            continue;
        }
        let cast = crate::effects::Cast {
            caster: pet,
            spellcraft: level,
            ..crate::effects::Cast::default()
        };
        crate::effects::apply_on(
            s,
            net,
            crate::effects::On::Creature(target),
            *state,
            cast,
            clock,
        );
    }
}

/// Would this effect pile up on a creature: a change over time that the pet's last strike left, still
/// running? A pet's strikes keep one running rather than adding one each (2017: the Rift's fire at
/// the rate of one, whatever it landed in that time: a median 24 a second from strikes 0.94 s apart
/// at about level 49, where each of 10 s adds that rate).
fn piles_up<S: Store>(s: &Server<S>, pet: u64, target: u64, state: u32) -> bool {
    matches!(
        s.effect_table.get(state).map(|d| &d.kind),
        Some(crate::effect_defs::Kind::VitalOverTime { .. })
    ) && crate::effects::records_of(s, crate::effects::On::Creature(target))
        .iter()
        .any(|e| e.state == state && e.caster == pet)
}

/// A creature a pet struck or taunted fights the pet: at once when it fights nothing, turning from
/// another three times in five.
fn turn_on_pet<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    target: u64,
    by: u64,
    clock: Clock,
) {
    let Some(c) = s
        .things
        .get(target)
        .filter(|t| t.alive())
        .and_then(|t| t.creature.as_ref())
    else {
        return;
    };
    match (c.mode, c.target) {
        (Mode::Chasing, Some(t)) if t != by => {
            if s.rng.chance(TURNS_ON_PET) {
                if let Some(c) = s.things.get_mut(target).and_then(|t| t.creature.as_mut()) {
                    c.target = Some(by);
                    c.lost_since = None;
                }
            }
        }
        (Mode::Chasing, _) => {}
        _ => crate::ai::go_after(s, net, target, by, clock),
    }
}
