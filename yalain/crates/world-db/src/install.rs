//! The install a compile reads, from its records: templates and their qualities, the property
//! list, the generator profiles' names, store templates' sales (and who each is for) and quests' definitions (saved
//! states, read with the script library's names for their fields, and what the quest's package sets
//! it up to be: done once, for whom), and optionally the language file's text for the tables'
//! reading labels.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};

use auberean_assets::entity::Entity;
use auberean_assets::script::{Qualities, ScriptState};
use auberean_assets::strings::{EnumMap, StringTable};
use auberean_assets::Context;
use auberean_script::graph::{Body, Graph, PackedObject};
use auberean_script::library::Library;
use auberean_script::native_object::{Item, NativeObject};
use auberean_script::opcode::{length, low_byte, signed, tag_of};
use auberean_script::value::{join, tag, FunctionId};
use yalain_content::props::{TAKING_QUEST, TAKING_STATUS};
use yalain_content::stores::SaleGate;
use yalain_content::talk::Words;
use yalain_content::{FactIds, Prop, Props, FACT_NAMES};

use crate::compile::{FailsOn, Install, InstallSale, QuestDefinition};

/// The generator-profile names' enumeration (loot profiles among them).
pub const PROFILE_NAMES: u32 = 0x2300_0100;

/// The quests' names' enumeration.
pub const QUEST_NAMES: u32 = 0x2300_0090;

/// A record reader: a record's bytes by id.
pub type Records<'a> = Box<dyn Fn(u32) -> Option<Vec<u8>> + 'a>;

/// What finds the saved states that define quests, for a caller that has read them all anyway:
/// each with its quest ([`quest_of_state`]), ascending by state. Asked when a row first names no
/// state.
pub type QuestStates<'a> = Box<dyn Fn() -> Vec<(u32, u32)> + 'a>;

/// An install, read from its portal file's records (and its language file's, for labels).
#[allow(missing_debug_implementations)]
pub struct DatInstall<'a> {
    portal: Records<'a>,
    local: Option<Records<'a>>,
    ctx: Context,
    lib: &'a Library,
    profiles: BTreeMap<u32, String>,
    states: Vec<u32>,
    found: Option<QuestStates<'a>>,
    quests: OnceCell<HashMap<u32, u32>>,
    quest_names: OnceCell<HashMap<String, u32>>,
    strings: RefCell<HashMap<u32, Option<StringTable>>>,
    // A compile reads one template's chain many times (describing, examining, checking): each
    // entity and qualities record is decoded once.
    entities: RefCell<HashMap<u32, Option<Entity>>>,
    qualities: RefCell<HashMap<u32, Option<Qualities>>>,
}

impl<'a> DatInstall<'a> {
    /// An install from its portal file's records, its decoding context, its script library (read by
    /// the caller, which may share it), and the ids of its saved states (`0x6F...`, searched for a
    /// quest's definition when a row names no state).
    ///
    /// # Errors
    /// The profile names do not read.
    pub fn new(
        portal: Records<'a>,
        ctx: Context,
        lib: &'a Library,
        states: Vec<u32>,
    ) -> Result<Self, String> {
        let bytes = portal(PROFILE_NAMES).ok_or("the install has no generator profile names")?;
        let names: EnumMap = auberean_assets::decode(PROFILE_NAMES, &bytes, &ctx)
            .map_err(|e| format!("{PROFILE_NAMES:08X}: {e}"))?;
        Ok(Self {
            portal,
            local: None,
            ctx,
            lib,
            profiles: names.names.into_iter().collect(),
            states,
            found: None,
            quests: OnceCell::new(),
            quest_names: OnceCell::new(),
            strings: RefCell::new(HashMap::new()),
            entities: RefCell::new(HashMap::new()),
            qualities: RefCell::new(HashMap::new()),
        })
    }

    /// Take the quests' saved states from `found` rather than searching the states one by one.
    #[must_use]
    pub fn with_quest_states(mut self, found: QuestStates<'a>) -> Self {
        self.found = Some(found);
        self
    }

    /// Read labels from a language file's records.
    #[must_use]
    pub fn with_text(mut self, local: Records<'a>) -> Self {
        self.local = Some(local);
        self
    }

    fn decode<T: auberean_assets::Decode>(&self, id: u32) -> Option<T> {
        let bytes = (self.portal)(id)?;
        auberean_assets::decode(id, &bytes, &self.ctx).ok()
    }

    fn graph(&self, id: u32) -> Option<Graph> {
        let st: ScriptState = self.decode(id)?;
        Graph::decode(&st.graph, self.lib).ok()
    }

    fn text(&self, string: u32, table: u32) -> Option<String> {
        self.entry(table, string, |e| {
            e.strings.iter().flatten().next().cloned()
        })
        .flatten()
    }

    /// What `read` makes of a token's entry in a table of the language file, when the table holds
    /// the token.
    fn entry<T>(
        &self,
        table: u32,
        token: u32,
        read: impl FnOnce(&auberean_assets::strings::StringEntry) -> T,
    ) -> Option<T> {
        let local = self.local.as_ref()?;
        let mut cache = self.strings.borrow_mut();
        let t = cache.entry(table).or_insert_with(|| {
            let bytes = local(table)?;
            auberean_assets::decode::<StringTable>(table, &bytes, &self.ctx).ok()
        });
        t.as_ref()?
            .entries
            .iter()
            .find(|e| e.token == token)
            .map(read)
    }

    /// Whether the language file writes a string reference as the client does: its table holds the
    /// token and, where the token's entry sends it on to a table of its own, that table holds the
    /// token too. `None` when there is no language file to tell.
    pub fn writes(&self, string: u32, table: u32) -> Option<bool> {
        self.local.as_ref()?;
        Some(match self.entry(table, string, |e| e.table) {
            None => false,
            Some(0) => true,
            Some(own) => self.entry(own, string, |_| ()).is_some(),
        })
    }

    fn quest_names(&self) -> &HashMap<String, u32> {
        self.quest_names.get_or_init(|| {
            self.decode::<EnumMap>(QUEST_NAMES)
                .map_or_else(HashMap::new, |m| {
                    m.names.into_iter().map(|(v, n)| (n, v)).collect()
                })
        })
    }

    /// A quest's id by its name in the install's enumeration.
    fn quest_named(&self, name: &str) -> Option<u32> {
        self.quest_names().get(name).copied()
    }

    /// A quest's name in the install's enumeration.
    fn name_of_quest(&self, id: u32) -> Option<&str> {
        self.quest_names()
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(n, _)| n.as_str())
    }

    fn quest_states(&self) -> &HashMap<u32, u32> {
        self.quests.get_or_init(|| {
            let found = self.found.as_ref().map_or_else(
                || {
                    let quest = |&id: &u32| Some((id, quest_of_state(self.lib, &self.graph(id)?)?));
                    self.states.iter().filter_map(quest).collect()
                },
                |found| found(),
            );
            let mut out = HashMap::new();
            for (state, quest) in found {
                out.entry(quest).or_insert(state);
            }
            out
        })
    }
}

/// A quest's name in the install's enumeration as words: the leading `Quest` and underscores
/// left out, and a word begun at each capital after a small letter or a digit, at the last capital
/// of a run of them before a small letter, and where a number begins or ends
/// (`Quest_MarshTerrorMustBeStopped`: "Marsh Terror Must Be Stopped", `QuestTOMortal`: "TO
/// Mortal", `Quest_DeadlyDummy60`: "Deadly Dummy 60"). `None` for a name with nothing after it.
#[must_use]
pub fn spoken_name(name: &str) -> Option<String> {
    let rest: Vec<char> = name.strip_prefix("Quest").unwrap_or(name).chars().collect();
    let mut out = String::new();
    for (i, &c) in rest.iter().enumerate() {
        if c == '_' {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        let before = i.checked_sub(1).map(|j| rest[j]);
        let after = rest.get(i + 1).copied();
        let begins = before.is_some_and(|b| {
            (c.is_uppercase() && (b.is_lowercase() || b.is_ascii_digit()))
                || (c.is_uppercase() && b.is_uppercase() && after.is_some_and(char::is_lowercase))
                || (c.is_ascii_digit() && b.is_alphabetic())
                || (c.is_alphabetic() && b.is_ascii_digit())
        });
        if begins && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(c);
    }
    let out = out.trim_end().to_string();
    (!out.is_empty()).then_some(out)
}

/// The quest a saved state defines, when it defines one: the enumeration value of a state with
/// quest phases.
#[must_use]
pub fn quest_of_state(lib: &Library, g: &Graph) -> Option<u32> {
    let nav = Nav::new(lib, g);
    let root = g.root().and_then(|r| nav.object(r))?;
    nav.field(root, "m_questPhaseInfo")?;
    nav.field(root, "mEnum")
}

impl Install for DatInstall<'_> {
    fn entity(&self, id: u32) -> Option<Entity> {
        if let Some(e) = self.entities.borrow().get(&id) {
            return e.clone();
        }
        let e: Option<Entity> = self.decode(id);
        self.entities.borrow_mut().insert(id, e.clone());
        e
    }

    fn qualities(&self, id: u32) -> Option<Qualities> {
        if let Some(q) = self.qualities.borrow().get(&id) {
            return q.clone();
        }
        let q: Option<Qualities> = self.decode(id);
        self.qualities.borrow_mut().insert(id, q.clone());
        q
    }

    fn fact_ids(&self) -> FactIds {
        let id = |name: &str| {
            self.ctx
                .properties()
                .and_then(|l| l.names.names.iter().find(|(_, n)| n == name))
                .map_or(0, |(v, _)| *v)
        };
        let n = FACT_NAMES;
        FactIds {
            name: id(n[0]),
            description: id(n[1]),
            level: id(n[2]),
            max_health: id(n[3]),
            max_vigor: id(n[4]),
            faction: id(n[5]),
            group: id(n[6]),
            min_level: id(n[7]),
        }
    }

    fn property_name(&self, id: u32) -> Option<String> {
        self.ctx
            .properties()
            .and_then(|l| l.names.name(id))
            .map(str::to_string)
    }

    fn profile_name(&self, value: u32) -> Option<String> {
        self.profiles.get(&value).cloned()
    }

    fn store_sales(&self, store: u32) -> Option<Vec<InstallSale>> {
        let g = self.graph(store)?;
        let nav = Nav::new(self.lib, &g);
        let root = nav.object(g.root()?)?;
        let mut out = Vec::new();
        for item in nav.items(nav.field(root, "m_sales")?)? {
            let o = nav.object(item.reference()?)?;
            out.push(InstallSale {
                ordinal: nav.field(o, "m_uiOrdinal")?,
                product: nav.field(o, "m_didProduct")?,
                cost: f32::from_bits(nav.field(o, "m_fCost")?),
                currency: nav.field(o, "m_didTrade")?,
            });
        }
        Some(out)
    }

    fn store_gates(&self, store: u32) -> (Vec<(u32, SaleGate)>, bool) {
        let read = || -> Option<(Vec<(u32, SaleGate)>, bool)> {
            let g = self.graph(store)?;
            let nav = Nav::new(self.lib, &g);
            let root = nav.object(g.root()?)?;
            // The store's first flag: it hides the sales a player may not have.
            let hides = nav.field(root, "m_uiFlags").is_some_and(|f| f & 1 != 0);
            let mut out = Vec::new();
            for item in nav.items(nav.field(root, "m_sales")?)? {
                let o = nav.object(item.reference()?)?;
                let quests = nav
                    .field(o, "m_requiredQuests")
                    .and_then(|h| nav.entries(h))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(k, v)| match (k, v) {
                        (Item::Word(q), Item::Word(st)) => Some((q, st)),
                        _ => None,
                    })
                    .collect();
                let gate = SaleGate {
                    race: nav.field(o, "m_race").unwrap_or(0),
                    level: nav.field(o, "m_uiLevel").unwrap_or(0),
                    quests,
                };
                if gate != SaleGate::default() {
                    out.push((nav.field(o, "m_uiOrdinal")?, gate));
                }
            }
            Some((out, hides))
        };
        read().unwrap_or_default()
    }

    fn quest_definition(&self, state: Option<u32>, id: u32) -> Option<QuestDefinition> {
        let state = match state {
            Some(s) => s,
            None => *self.quest_states().get(&id)?,
        };
        let g = self.graph(state)?;
        let nav = Nav::new(self.lib, &g);
        let root = nav.object(g.root()?)?;
        if nav.field(root, "mEnum")? != id {
            return None;
        }
        let text = |field: &str| -> Option<(u32, u32)> {
            match nav.native(nav.field(root, field)?)? {
                NativeObject::TextInfo(t) => Some((t.string_id, t.table)),
                _ => None,
            }
        };
        let mut phases = Vec::new();
        let mut subquests = Vec::new();
        let mut ranges = Vec::new();
        for (k, v) in nav.entries(nav.field(root, "m_questPhaseInfo")?)? {
            let Item::Word(phase) = k else { continue };
            let o = nav.object(v.reference()?)?;
            let j = match nav.native(nav.field(o, "m_siJournalEntry")?)? {
                NativeObject::TextInfo(t) => (t.string_id, t.table),
                _ => (0, 0),
            };
            phases.push((phase, j));
            ranges.push((phase, nav.field(o, "m_uiPhaseRange").unwrap_or(1)));
            // The quests the phase is done by, in their order.
            let quests: Vec<u32> = nav
                .field(o, "m_listSubquests")
                .and_then(|f| nav.items(f))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|i| match i {
                    Item::Word(q) => Some(q),
                    _ => None,
                })
                .collect();
            if !quests.is_empty() {
                subquests.push(yalain_content::quests::Subquests {
                    phase,
                    quests,
                    any: nav.field(o, "m_bSubquestAny").unwrap_or(0) != 0,
                });
            }
        }
        phases.sort_by_key(|(p, _)| *p);
        ranges.sort_by_key(|(p, _)| *p);
        subquests.sort_by_key(|p| p.phase);
        // The effects each kind of update puts on: a list of effect records by the kind.
        let mut effects = Vec::new();
        let by_kind = nav
            .field(root, "m_questUpdateEffects")
            .and_then(|f| nav.entries(f))
            .unwrap_or_default();
        for (k, v) in by_kind {
            let (Item::Word(kind), Some(list)) = (k, v.reference()) else {
                continue;
            };
            for r in nav.items(list).unwrap_or_default() {
                let Some(rec) = r.reference().and_then(|r| nav.object(r)) else {
                    continue;
                };
                let Some(state) = nav.field(rec, "m_effect").and_then(|e| nav.state_of(e)) else {
                    continue;
                };
                // The spellcraft the record puts its effect on at (what a craft experience
                // reward pays grows with it).
                let spellcraft = nav.field(rec, "m_fSpellcraft").map_or(1.0, f32::from_bits);
                effects.push((kind, state, spellcraft));
            }
        }
        effects.sort_by_key(|(k, _, _)| *k);
        // Each phase's range: a kill moves a phase of the range its death names alone (Rat-Smasher's
        // Tanglefoot Vermin the ten phases of range 1, its Dank Vermin the ten of range 2), and a
        // phase of a range no kill names waits for something else (its journal says so: "Return to
        // ...", "Report ...", "Return the Tiny Wooden Talisman"). Kept only where some phase's
        // isn't 1.
        let ranges: Vec<u32> = if ranges.iter().all(|(_, r)| *r == 1) {
            Vec::new()
        } else {
            ranges.into_iter().map(|(_, r)| r).collect()
        };
        let setup = setup_of(self.lib, root.package_id());
        // A name the language file can't write (its text was never shipped with the install) is
        // said as the quest's own name in the enumeration, in words.
        let (string, table) = text("m_siLongName")?;
        let name = match self.writes(string, table) {
            Some(false) => self
                .name_of_quest(id)
                .and_then(spoken_name)
                .map_or(Words::Ref(string, table), Words::Literal),
            _ => Words::Ref(string, table),
        };
        Some(QuestDefinition {
            state,
            name,
            description: text("m_siDescription")?,
            icon: nav.field(root, "m_didIcon")?,
            play_fx: nav.field(root, "m_bPlayFXOnUpdate").unwrap_or(0) != 0,
            journals: phases.into_iter().map(|(_, j)| j).collect(),
            effects,
            subquests,
            once: setup.once,
            fellows: setup.fellows,
            ranges,
            min_level: setup.min_level,
            hero_only: setup.hero_only,
            monarch_only: setup.monarch_only,
            fails: setup.fails,
            xp: setup.xp,
            pay: setup.pay,
            // The status to be in; one naming no status is to be completed, as an item's is.
            required: setup.required.as_deref().and_then(|name| {
                let status = setup
                    .required_status
                    .unwrap_or(yalain_content::quests::COMPLETED);
                Some((self.quest_named(name)?, status))
            }),
        })
    }

    fn label(&self, template: u32) -> String {
        let props = Props::of(template, &|id| self.entity(id), &|id| {
            self.property_name(id)
        });
        match props.get("Name") {
            Some(yalain_content::Prop::Str(s, t)) => self.text(*s, *t).unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn string(&self, string: u32, table: u32) -> Option<String> {
        self.text(string, table)
    }

    fn variables(&self, string: u32, table: u32) -> Option<Vec<u32>> {
        self.local.as_ref()?;
        Some(
            self.entry(table, string, |e| e.variables.clone())
                .unwrap_or_default(),
        )
    }
}

/// The calls a quest's setup makes to say how many times it may be done, and how a kill's move on
/// it reaches the killer's fellows.
const SET_SOLUTIONS: &str = "Quest::SetMaxNumberOfSolutions";
const SET_SHARED: u32 = 0x01A7_000D;
const SET_NEAR_LEVEL: u32 = 0x01A7_008B;
const SET_NEAR_BY: u32 = 0x01A7_0078;

/// The calls a quest's setup makes to say who may be given it: the least level, heroes only, and a
/// quest (by its name) and the status it is to be in.
const SET_LEAST_LEVEL: u32 = 0x01A7_003D;
const SET_HERO_ONLY: u32 = 0x01A7_009A;
const SET_REQUIRED_NAMED: u32 = 0x01A7_0091;
const SET_REQUIRED_STATUS: u32 = 0x01A7_001B;
const SET_MONARCH_ONLY: u32 = 0x01A7_0057;

/// The calls a quest's setup makes to say what fails it: its player's death, its leaving the world,
/// its being taken through portal space.
const SET_FAILS_ON_DEATH: u32 = 0x01A7_0011;
const SET_FAILS_ON_LOGOUT: u32 = 0x01A7_004A;
const SET_FAILS_ON_TELEPORT: u32 = 0x01A7_0068;

/// The calls a quest's setup makes to say what its completion pays: an amount, or a share of what
/// the player's level takes to reach the next, with what limits that, and whether the amount is
/// paid whole whatever the quest's challenge; and what it adds to the player's quest rating.
const SET_XP: u32 = 0x01A7_0021;
const SET_XP_SHARE: u32 = 0x01A7_00B4;
const SET_XP_LEAST: u32 = 0x01A7_0099;
const SET_XP_MOST: u32 = 0x01A7_0088;
const SET_XP_MOST_AT_LEVEL: u32 = 0x01A7_006D;
const SET_XP_FLAT: u32 = 0x01A7_0061;
const SET_POINTS: u32 = 0x01A7_0024;

/// What a quest's package sets up beyond its definition.
#[derive(Debug, Clone, Default, PartialEq)]
struct Setup {
    /// Done once: the literal 1 passed to [`SET_SOLUTIONS`]. Any other value (the globals' -1, any
    /// number) or no such call: it may be done again (2017: of the quests whose setup says 1, 0 of
    /// 49 were given again; of the others, 50 were).
    once: bool,
    /// How a kill's move on it reaches the killer's fellows; a setup with no such call shares
    /// nothing, and a call with no limit named limits nothing.
    fellows: yalain_content::quests::Fellows,
    /// The least level a player is given it at (0: any).
    min_level: i32,
    /// Given only to heroes.
    hero_only: bool,
    /// For the monarch of an allegiance alone.
    monarch_only: bool,
    /// What fails it: its player's death, its leaving the world, its being taken through portal
    /// space; a setup that says nothing of one is not failed by it.
    fails: FailsOn,
    /// What its completion pays: an amount, or how a share works out.
    xp: u64,
    pay: yalain_content::quests::CompletionPay,
    /// The name of a quest a player is to have at a status to be given it.
    required: Option<String>,
    required_status: Option<u32>,
}

/// A quest package's `Setup` (its own, else the nearest of its bases') read for its literals.
fn setup_of(lib: &Library, package: u32) -> Setup {
    let mut at = lib.export_of(package);
    let mut guard = 0;
    while let Some(i) = at {
        let Some(p) = lib.packages.get(i) else {
            return Setup::default();
        };
        if let Some(f) = p.functions.iter().find(|f| f.name == "Setup") {
            let Some(offset) = f.offset else {
                return Setup::default();
            };
            let start = (offset / 4) as usize;
            let end = start + (f.size / 4) as usize;
            return read_setup(lib, start, end.min(lib.code.len()));
        }
        at = p.parent;
        guard += 1;
        if guard > lib.packages.len() {
            return Setup::default();
        }
    }
    Setup::default()
}

/// The setters' literals in the code in `start..end`: each call reads the literal pushed before it.
fn read_setup(lib: &Library, start: usize, end: usize) -> Setup {
    let mut out = Setup::default();
    // The last literal pushed, cleared by anything else that puts a value on the stack.
    let mut literal: Option<i64> = None;
    // Likewise the last string literal.
    let mut text: Option<String> = None;
    // Likewise the last float literal, which a whole number pushed after it leaves alone.
    let mut float: Option<f32> = None;
    let mut at = start;
    while at < end {
        let word = lib.code[at];
        match low_byte(word) {
            // A small literal; a literal in the next word.
            0x03 | 0x83 => literal = Some(i64::from(signed(word))),
            0x02 if tag_of(word) == tag::FLOAT => {
                literal = None;
                float = lib.code.get(at + 1).map(|v| f32::from_bits(*v));
            }
            0x02 => literal = lib.code.get(at + 1).map(|v| i64::from(*v)),
            // A long literal: the high word, then the low.
            0x82 => {
                literal = match (lib.code.get(at + 1), lib.code.get(at + 2)) {
                    (Some(hi), Some(lo)) => Some(join(*lo, *hi).cast_signed()),
                    _ => None,
                };
            }
            // A string literal.
            0x08 => {
                literal = None;
                text = lib
                    .code
                    .get(at + 1)
                    .and_then(|n| lib.literals.get(*n as usize))
                    .map(|units| String::from_utf16_lossy(units));
            }
            // The receiver pushed for the call leaves the argument alone.
            0x23 => {}
            // A call: the one that sets a value reads the literal pushed before it.
            0x0B | 0x4F | 0x51 | 0x53 => {
                let id = lib.code.get(at + 1).copied().unwrap_or(0);
                match id & 0x7FFF_FFFF {
                    SET_SHARED => out.fellows.shared = literal == Some(1),
                    SET_NEAR_LEVEL => out.fellows.near_level = literal == Some(1),
                    SET_NEAR_BY => out.fellows.near_by = literal == Some(1),
                    SET_LEAST_LEVEL => {
                        out.min_level = literal.and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
                    }
                    SET_HERO_ONLY => out.hero_only = literal == Some(1),
                    SET_REQUIRED_NAMED => out.required.clone_from(&text),
                    SET_REQUIRED_STATUS => {
                        out.required_status = literal.and_then(|v| u32::try_from(v).ok());
                    }
                    SET_MONARCH_ONLY => out.monarch_only = literal == Some(1),
                    SET_FAILS_ON_DEATH => out.fails.death = literal == Some(1),
                    SET_FAILS_ON_LOGOUT => out.fails.logout = literal == Some(1),
                    SET_FAILS_ON_TELEPORT => out.fails.teleport = literal == Some(1),
                    SET_XP => out.xp = amount(literal),
                    SET_XP_SHARE => out.pay.share = float.unwrap_or(0.0),
                    SET_XP_LEAST => out.pay.least = amount(literal),
                    SET_XP_MOST => out.pay.most = amount(literal),
                    SET_XP_MOST_AT_LEVEL => {
                        out.pay.most_at_level =
                            float.zip(literal.and_then(|v| i32::try_from(v).ok()));
                    }
                    SET_XP_FLAT => out.pay.flat = literal == Some(1),
                    SET_POINTS => {
                        out.pay.points = literal.and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
                    }
                    _ => {
                        if lib.function_name(FunctionId(id)).as_deref() == Some(SET_SOLUTIONS) {
                            out.once = literal == Some(1);
                        }
                    }
                }
                literal = None;
                text = None;
                float = None;
            }
            _ => {
                literal = None;
                text = None;
                float = None;
            }
        }
        at += length(&lib.code, at).unwrap_or(1);
    }
    out
}

/// The calls a template's class makes that say what its properties would, and the property each
/// says: a weapon's damage, variance, vigor and speed; its value; a garment's and a shield's armor
/// and delay; its least level, race and the skills it needs; the quest and its status that taking it
/// asks; how long a creature's corpse lasts; whether it is bound to whoever holds it; the key it
/// carries; whether its use destroys it; the generator profile a chest's contents come from.
const CLASS_SETTERS: [(u32, &str); 22] = [
    (0x019E_000D, "Weapon_Damage"),
    (0x019E_000E, "Weapon_Variance"),
    (0x019E_001E, "Weapon_VigorCost"),
    (0x019E_0017, "Weapon_Speed"),
    (0x0172_004C, "Item_Value"),
    (0x0180_000E, "Item_ArmorLevel"),
    (0x019D_000F, "Item_ArmorLevel"),
    (0x0180_0009, "Item_CombatDelay"),
    (0x019D_000C, "Item_CombatDelay"),
    (0x0172_00EA, "Usage_MinLevel"),
    (0x0172_0001, "Usage_RequiredRace"),
    (0x0172_0011, "Usage_RequiredSkill1"),
    (0x0172_0012, "Usage_RequiredSkill2"),
    (0x0172_00AC, TAKING_QUEST),
    (0x0172_00B0, TAKING_STATUS),
    (0x00B7_004D, "NPC_BaseRotTime"),
    (0x00B7_00C2, "NPC_MaxAcceleratedRotTime"),
    (0x00B7_0098, "NPC_MinAcceleratedRotTime"),
    (0x0172_005D, ATTUNABLE),
    (0x0172_008A, KEY_ID),
    (0x0172_0035, DESTROYED_ON_USE),
    (0x0137_0013, "GeneratorProfile"),
];

/// The key a key's or a glyph's class gives it.
const KEY_ID: &str = "Lock_KeyID";

/// Destroyed by its use: a truth either way, as [`ATTUNABLE`].
const DESTROYED_ON_USE: &str = "Item_IsDestroyOnUse";

/// Bound to whoever holds it: a truth a class says either way, so a subclass's "no" stands over its
/// base's "yes".
const ATTUNABLE: &str = "Item_IsAttunable";

/// The library's call that turns a name into its enumeration's value.
const LOOK_UP_NAME: u32 = 0x0023_0003;

/// What the code of an item's class literally says of its properties, the class's own over its bases',
/// for a template that names them nowhere else (2017: the weapons that keep what their class says,
/// damage and variance, 3 of 3 exactly). Within one class its later start-up's word stands: what
/// the server's own start-up says over what both sides' says, over its constructor's.
#[must_use]
pub fn class_properties(lib: &Library, package: u32) -> Vec<(&'static str, Prop)> {
    let mut out: Vec<(&'static str, Prop)> = Vec::new();
    let mut at = lib.export_of(package);
    let mut guard = 0;
    while let Some(i) = at {
        let Some(p) = lib.packages.get(i) else {
            break;
        };
        let mut own: Vec<(&'static str, Prop)> = Vec::new();
        for phase in ["constructor", "ClientServerInit", "ServerOnlyInit"] {
            for f in p.functions.iter().filter(|f| f.name == phase) {
                let Some(offset) = f.offset else {
                    continue;
                };
                let start = (offset / 4) as usize;
                let end = (start + (f.size / 4) as usize).min(lib.code.len());
                for (name, value) in class_literals(lib, start, end) {
                    own.retain(|(n, _)| *n != name);
                    own.push((name, value));
                }
            }
        }
        for (name, value) in own {
            if !out.iter().any(|(n, _)| *n == name) {
                out.push((name, value));
            }
        }
        at = p.parent;
        guard += 1;
        if guard > lib.packages.len() {
            break;
        }
    }
    out
}

/// The class setters' literals in the code in `start..end`, each call reading the literal pushed
/// before it.
fn class_literals(lib: &Library, start: usize, end: usize) -> Vec<(&'static str, Prop)> {
    let mut out = Vec::new();
    let mut literal: Option<Prop> = None;
    // The last string literal, and the last name looked up in an enumeration: a class keeps the
    // value it looks up in a local and passes that to the setter, so the name is kept until a
    // setter or another call takes it.
    let mut text: Option<String> = None;
    let mut named: Option<String> = None;
    let mut at = start;
    while at < end {
        let word = lib.code[at];
        match low_byte(word) {
            0x03 | 0x83 => literal = Some(Prop::Int(i64::from(signed(word)))),
            0x02 if tag_of(word) == tag::FLOAT => {
                literal = lib
                    .code
                    .get(at + 1)
                    .map(|v| Prop::Float(f32::from_bits(*v)));
            }
            0x02 => literal = lib.code.get(at + 1).map(|v| Prop::Int(i64::from(*v))),
            0x08 => {
                literal = None;
                text = lib
                    .code
                    .get(at + 1)
                    .and_then(|n| lib.literals.get(*n as usize))
                    .map(|units| String::from_utf16_lossy(units));
            }
            0x23 => {}
            0x0C | 0x50 | 0x52 | 0x54 => {
                let id = lib.code.get(at + 1).copied().unwrap_or(0);
                named = if id & 0x7FFF_FFFF == LOOK_UP_NAME {
                    text.take()
                } else {
                    None
                };
                literal = None;
                text = None;
            }
            0x0B | 0x4F | 0x51 | 0x53 => {
                let id = lib.code.get(at + 1).copied().unwrap_or(0);
                let called = id & 0x7FFF_FFFF;
                let named = named.take();
                text = None;
                if let Some((_, name)) = CLASS_SETTERS.iter().find(|(s, _)| *s == called) {
                    match (*name, literal.take()) {
                        // The quest, by the name looked up for it.
                        (TAKING_QUEST, None) => {
                            if let Some(n) = named {
                                out.push((*name, Prop::Text(n)));
                            }
                        }
                        // A truth, either way.
                        (ATTUNABLE | DESTROYED_ON_USE, Some(Prop::Int(i))) => {
                            out.push((*name, Prop::Bool(i != 0)));
                        }
                        // A quest's status and a key are enumerations' values.
                        (TAKING_STATUS | KEY_ID, Some(Prop::Int(i))) => {
                            out.push((*name, Prop::Word(u32::try_from(i).unwrap_or(0))));
                        }
                        // A class that sets its value at nothing is worth nothing, whatever its
                        // bases set.
                        ("Item_Value", Some(Prop::Int(0))) => out.push((*name, Prop::Int(0))),
                        // Any other zero says nothing: its template isn't armor, or any race's.
                        (_, Some(Prop::Int(0)) | None) => {}
                        // A race is a set of flags, and a skill a skill's number, not amounts.
                        (
                            "Usage_RequiredRace" | "Usage_RequiredSkill1" | "Usage_RequiredSkill2",
                            Some(Prop::Int(i)),
                        ) => {
                            out.push((*name, Prop::Word(u32::try_from(i).unwrap_or(0))));
                        }
                        (_, Some(v)) => out.push((*name, v)),
                    }
                }
                literal = None;
            }
            _ => literal = None,
        }
        at += length(&lib.code, at).unwrap_or(1);
    }
    out
}

/// An amount of experience a literal names; none for no literal or a negative one.
fn amount(literal: Option<i64>) -> u64 {
    literal.and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
}

/// Reading a saved state's graph by the library's names for its fields.
struct Nav<'g> {
    lib: &'g Library,
    by_id: HashMap<u32, &'g PackedObject>,
    singletons: HashMap<u32, u32>,
}

impl<'g> Nav<'g> {
    fn new(lib: &'g Library, g: &'g Graph) -> Self {
        let mut by_id = HashMap::new();
        let mut singletons = HashMap::new();
        for (id, e) in g.ids.iter().zip(&g.entries) {
            match &e.body {
                Body::Object(o) => {
                    by_id.insert(*id, o);
                }
                Body::Singleton(state) => {
                    singletons.insert(*id, *state);
                }
                _ => {}
            }
        }
        Self {
            lib,
            by_id,
            singletons,
        }
    }

    /// The saved state a reference names: a singleton's, or an object's own.
    fn state_of(&self, id: u32) -> Option<u32> {
        self.singletons
            .get(&id)
            .copied()
            .or_else(|| self.object(id).map(|o| o.state))
    }

    fn object(&self, id: u32) -> Option<&'g PackedObject> {
        self.by_id.get(&id).copied()
    }

    fn field(&self, o: &PackedObject, name: &str) -> Option<u32> {
        let pkg = self.lib.package_name(o.package_id());
        let frame = self.lib.frame(&pkg)?;
        let m = frame.members.iter().find(|m| m.name == name)?;
        o.slots.get(usize::try_from(m.slot).ok()?).copied()
    }

    fn native(&self, id: u32) -> Option<&'g NativeObject> {
        self.object(id)?.native.as_ref()
    }

    fn items(&self, id: u32) -> Option<Vec<Item>> {
        match self.native(id)? {
            NativeObject::Sequence { items, .. } => Some(items.clone()),
            _ => None,
        }
    }

    fn entries(&self, id: u32) -> Option<Vec<(Item, Item)>> {
        match self.native(id)? {
            NativeObject::Hash(h) => Some(h.entries().copied().collect()),
            _ => None,
        }
    }
}
