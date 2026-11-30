//! Quests the world runs: each quest's definition as its journal shows it (name, description, icon,
//! the journal entry of each of its phases, the challenge, how long it lasts, when it may be taken again, the
//! experience it pays), whether it is hidden (kept but never shown), the effects each kind of update
//! puts on the player, and the steps that move it on (what triggers each, what the giver says, the
//! update it makes, what it pays and gives). Every row says where it came from.
//!
//! The text form is tab-separated, one row per line, the first column saying which kind of row:
//!
//! - `quest`: id, name `string:table` (or `=` and literal text, where the install can't write the
//!   definition's own), description `string:table`, icon, play-effect flag (0/1),
//!   journal entries `string:table` by phase joined by `,`, challenge, duration in seconds (0 for
//!   none), retry wait in seconds, completion experience, can-be-cancelled flag, provenance; then,
//!   optionally, the hidden flag (0/1), the update effects (`KIND:STATE`, the update's kind and
//!   the effect's saved state, `@SPELLCRAFT` after it where its record's spellcraft isn't 1, joined
//!   by `,`), the phases' subquests (`PHASE:ANY:QUEST/QUEST...`,
//!   ANY 1 when one of them is enough, joined by `,`), the least level it is given at (0 for any),
//!   whether it fails when its player dies (0/1), whether it is given only once (0/1), how a kill's
//!   move on it reaches the killer's fellows (added up: 1 it does, 2 only those near the killer's
//!   level, 4 only those near the killer), the range each phase is counted in from the first
//!   (joined by `,`; empty: every phase's is 1), the one phase its duration runs in (0 or left out:
//!   all of them), the wait after a cancel in seconds (empty: the rule's), whether it fails when its
//!   player leaves the world (0/1), whether it fails when its player is taken through portal
//!   space (0/1), whether its duration runs on the calendar (0/1) and whether it runs out as it is
//!   given (0/1);
//! - `step`: quest, the phase it needs (0: the quest not under way), the trigger (`use:TEMPLATE`,
//!   `useon:ITEM:TARGET`, `give:ITEM:TARGET`, `arrive:TEMPLATE`, `take:TEMPLATE`, `kill:TEMPLATE`, `done:QUEST`, `given:QUEST`), the giver's line
//!   (`string:table`, `=` and literal text, or empty), the update (`bestow`, `advance:N`, `complete`), experience, items
//!   given (templates joined by `,`), provenance; then, optionally, what else it requires (other
//!   quests at a phase, done or free to be given: `QUEST:N`, `QUEST:done` or `QUEST:free`, joined by `,`), the items it takes from
//!   the pack (templates joined by `,`), where it takes the player (`CELL:X:Y:Z:HEADING`; an item's
//!   use on an object makes the update on arrival), its effects (saved states joined by `,`), the text shown after them
//!   (`string:table`), whether its update is made for the player's fellows too (0/1), and for a
//!   give how many of the item it wants (empty for whatever is given), the levels it is for
//!   (`LEAST:MOST`), the share of a level it pays, for a give that makes its player a hero, the
//!   transformation (`SECONDS:FX/FX...:BEHAVIOR:STRING:TABLE:NAME`, hex but the seconds, empty
//!   parts for none), the chance it runs when it may (empty: always), whether its effects tell no
//!   line (0/1), the recipes it teaches (joined by `,`), its key among its quest's steps, whether
//!   each of its player's fellows goes where it sends the player (0/1), whether it runs out of
//!   turn (0/1), the skills it trains (their numbers, joined by `,`) and how its effects are put
//!   on (`SPELLCRAFT:SECONDS`, below);
//! - `give`: what a person or an object does with an item given it that moves no quest: the template
//!   given to, the item's template (empty: any item), how many of it it wants (empty: whatever is
//!   given), the items given back (templates joined by `,`, a count after `x`), its effects (saved
//!   states joined by `,`), the text shown after them (`string:table`), what the person or the object plays
//!   (an effect's id, or empty), what it requires (as a step), provenance; then, optionally, whether
//!   its effects tell no line (0/1) and how its effects are put on (`SPELLCRAFT:SECONDS`, below).
//!
//! How a step's or a give's effects are put on is the spellcraft their records are put on at and
//! how long each record lasts in place of its effect's own duration, an empty part for spellcraft
//! 1 and the effect's own duration.

use std::fmt::Write as _;

use crate::talk::Words;

/// A quest's definition.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestDef {
    pub id: u32,
    /// Its name: the definition's string reference, or literal text standing in for one the
    /// install's text can't write.
    pub name: Words,
    pub description: (u32, u32),
    pub icon: u32,
    pub play_fx: bool,
    /// The journal entry of each phase, from the first.
    pub journals: Vec<(u32, u32)>,
    pub challenge: i32,
    pub duration: f64,
    /// Its duration runs on the calendar, its player in the world or not (else only while its
    /// player is in the world).
    pub duration_by_calendar: bool,
    /// It runs out as it is given: given, it fails at once, its wait to be given again from then.
    pub ends_as_given: bool,
    /// The one phase its duration runs in, from when that phase comes (0: all, from its giving).
    pub timed_phase: u32,
    pub retry: f64,
    /// The wait after a cancel before it may be taken again, in seconds, where its row names one
    /// (none: the rule's).
    pub cancel_wait: Option<f64>,
    pub xp: u64,
    pub cancellable: bool,
    pub placed: String,
    /// Kept for the player but never shown: in no journal, no update told.
    pub hidden: bool,
    /// The effects an update puts on the player, by the update's kind (bestow, a phase's advance,
    /// complete, fail): the kind, the effect's saved state and the spellcraft its record puts it
    /// on at, in order.
    pub effects: Vec<(u32, u32, f32)>,
    /// The phases that are done by doing other quests (subquests), each phase's in its order.
    pub subquests: Vec<Subquests>,
    /// The least level a player is given it at (0: any).
    pub min_level: i32,
    /// Whether it fails when its player dies.
    pub fails_on_death: bool,
    /// Whether it fails when its player leaves the world (logs off, its client goes away).
    pub fails_on_logout: bool,
    /// Whether it fails when its player is taken through portal space (a portal, a recall, a
    /// door, a shard, a trip a use or an effect sends it on).
    pub fails_on_teleport: bool,
    /// Whether it is given only once: done, it is never given again (else it is given again once
    /// its wait is over, at once when it has none). The install's setup of the quest says so; a
    /// world's row may say otherwise.
    pub once: bool,
    /// How a kill's move on it reaches the killer's fellows.
    pub fellows: Fellows,
    /// The range each phase is counted in, from the first (empty, or a phase past its end: 1). A
    /// kill moves only a phase of the range its creature's death names, and ends the quest from a
    /// last phase of that range; a phase of another range waits for something else (a phase that
    /// reads "return to" someone, or one that is given an item).
    pub ranges: Vec<u32>,
    /// Given only to heroes.
    pub hero_only: bool,
    /// How its completion's experience is worked out, beyond its own amount.
    pub pay: CompletionPay,
    /// A quest a player is to have at a status to be given it: the status as its update names it (a
    /// status, or under way at a phase).
    pub required: Option<(u32, u32)>,
}

impl QuestDef {
    /// The range a phase is counted in (1 where the definition names none).
    #[must_use]
    pub fn range(&self, phase: u32) -> u32 {
        phase
            .checked_sub(1)
            .and_then(|i| self.ranges.get(usize::try_from(i).ok()?))
            .copied()
            .unwrap_or(1)
    }

    /// Its last phase waits for something other than a move on to end it: its range isn't 1.
    #[must_use]
    pub fn last_waits(&self) -> bool {
        let last = u32::try_from(self.journals.len()).unwrap_or(u32::MAX);
        self.range(last) != 1
    }
}

/// A status a required quest is to be in when its setup names none: completed.
pub const COMPLETED: u32 = 0x3000_0000;

/// How a quest's completion works out its experience, beyond an amount of its own.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CompletionPay {
    /// It pays this share of what the player's level takes to reach the next, in place of an amount
    /// (0: it pays its amount).
    pub share: f32,
    /// A share pays at least this (0: no such limit).
    pub least: u64,
    /// A share pays at most this (0: no such limit).
    pub most: u64,
    /// A share pays at most this share of what this level takes to reach the next.
    pub most_at_level: Option<(f32, i32)>,
    /// It is paid whole, whatever its challenge against the player's level.
    pub flat: bool,
    /// What it adds to the player's quest rating, every time, whatever the player's level.
    pub points: u32,
}

impl CompletionPay {
    fn word(&self) -> String {
        let (most_share, most_level) = self.most_at_level.unwrap_or((0.0, 0));
        format!(
            "{}:{}:{}:{most_share}:{most_level}:{}:{}",
            self.share,
            self.least,
            self.most,
            u8::from(self.flat),
            self.points
        )
    }

    fn of_word(w: &str) -> Result<Self, String> {
        let c: Vec<&str> = w.split(':').collect();
        let [share, least, most, most_share, most_level, flat, points] = c[..] else {
            return Err(format!("a completion's pay has seven parts, not {w}"));
        };
        fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
            s.parse().map_err(|_| format!("{s} is not a number"))
        }
        let most_share: f32 = num(most_share)?;
        let most_level: i32 = num(most_level)?;
        Ok(Self {
            share: num(share)?,
            least: num(least)?,
            most: num(most)?,
            most_at_level: (most_level != 0).then_some((most_share, most_level)),
            flat: flat == "1",
            points: num(points)?,
        })
    }
}

/// How a kill's or a take's move on a quest reaches the killer's or the taker's fellows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fellows {
    /// It reaches them.
    pub shared: bool,
    /// Only those near the killer's level.
    pub near_level: bool,
    /// Only those near the killer.
    pub near_by: bool,
}

impl Fellows {
    fn word(self) -> u8 {
        u8::from(self.shared) | u8::from(self.near_level) << 1 | u8::from(self.near_by) << 2
    }

    fn of_word(w: u8) -> Self {
        Self {
            shared: w & 1 != 0,
            near_level: w & 2 != 0,
            near_by: w & 4 != 0,
        }
    }
}

/// A phase of a quest done by doing other quests: given with the phase, kept hidden, the phase
/// moving on once all of them (or one, for `any`) are done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subquests {
    pub phase: u32,
    pub quests: Vec<u32>,
    pub any: bool,
}

/// What moves a quest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// Using an object of a template (a person, a stone, an item held).
    Use(u32),
    /// Using a held item of a template on an object of another (a glyph on a vault).
    UseOn(u32, u32),
    /// Giving an item of a template to a person or an object of another (an item dragged onto it).
    Give(u32, u32),
    /// Giving an item of any template of a class (a script package, by number: the template's own
    /// or one it derives from) to a person or an object of a template; the item is handed back.
    GiveClass(u32, u32),
    /// Arriving through a portal of a template.
    Arrive(u32),
    /// Arriving through one placed portal: its template, and the object's own id.
    ArriveFrom(u32, u64),
    /// Taking an item of a template.
    Take(u32),
    /// Killing a creature of a template.
    Kill(u32),
    /// Killing a creature of a template that one camp made: its template, and the camp's row in the
    /// spawn table (from 0).
    KillIn(u32, u32),
    /// A creature of a template dying within some meters of the player, whoever kills it: its
    /// template, and the meters.
    KillNear(u32, u32),
    /// A creature of a template hurt within some meters of the player, whoever hurts it: its
    /// template, and the meters.
    HurtNear(u32, u32),
    /// Completing a quest.
    Done(u32),
    /// Being given a quest, shown or hidden.
    Given(u32),
}

/// The update a step makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    Bestow,
    Advance(u32),
    Complete,
    /// Fails it, from any phase but none.
    Fail,
    /// Moves it nowhere: the step only says, gives and sends.
    Nothing,
}

/// What a step requires of another quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Under way at this phase.
    Phase(u32),
    /// Done.
    Done,
    /// Free to be given: never had, or its wait to be taken again over.
    Free,
    /// Failed (a step failed it, or its time ran out), not given again since; for a step of a quest
    /// under way, given since that quest was.
    Failed,
    /// Never completed: not done now, nor done before it was given again.
    NeverDone,
}

/// A place a step takes the player to: a cell, a point in its landblock, a heading (degrees
/// clockwise from north times 255/360).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub cell: u32,
    pub origin: [f32; 3],
    pub heading: u8,
}

/// A room of a row of like rooms: where a player lands in it, and the cell its creature stands in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub place: Place,
    pub holds: u32,
}

/// One step of a quest.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Its name among its quest's steps (empty for one no row makes).
    pub key: String,
    pub quest: u32,
    /// The phase the quest must be at (0: not under way).
    pub needs: u32,
    pub trigger: Trigger,
    /// What the person used says.
    pub tell: Option<Words>,
    pub update: Update,
    pub xp: u64,
    pub gives: Vec<u32>,
    /// How many of each item given, in order (1 when left out).
    pub counts: Vec<u32>,
    /// The effects it puts on the player (their saved states), and a text shown after them.
    pub effects: Vec<u32>,
    pub text: Option<(u32, u32)>,
    /// The recipes it teaches the player.
    pub recipes: Vec<u32>,
    /// The skills it trains the player for good, as an effect's grant of a skill does.
    pub skills: Vec<u32>,
    pub placed: String,
    /// Other quests it requires, at a phase or done.
    pub requires: Vec<(u32, Need)>,
    /// The items it takes from the pack.
    pub takes: Vec<u32>,
    /// Where it takes the player: an item's use on an object makes its update on arrival; a use of a
    /// person or an object, a give to one and a take before the trip.
    pub to: Option<Place>,
    /// The races it is for (none: every race).
    pub races: Vec<u32>,
    /// Its effects come after its update, not before it.
    pub effects_last: bool,
    /// When its giving is refused (its quest under way, or its wait to be taken again not over),
    /// it still says its line and the player is told the refusal.
    pub told_refused: bool,
    /// Its effects tell no line of their own (a recipe or a skill they grant is granted in silence);
    /// its text is still told.
    pub effects_quiet: bool,
    /// How its effects are put on.
    pub effects_cast: EffectsCast,
    /// Its update is made for each of the player's fellows as well (a hoard's key opens the hoard
    /// to the whole fellowship).
    pub fellows: bool,
    /// For a give, exactly how many of the item it wants; any other count is refused and handed
    /// back. With none it runs for whatever is given, and takes all of it.
    pub wants: Option<u32>,
    /// The levels it is for, the least and the most (none: every level).
    pub levels: Option<(i32, i32)>,
    /// It pays this share of what the player's level takes to reach the next, whole.
    pub xp_share: f32,
    /// For a give, it makes its player a hero, after this transformation.
    pub transforms: Option<Transformation>,
    /// The chance it runs each time it may, above 0 and at most 1 (none: every time).
    pub chance: Option<f32>,
    /// Where it takes the player, the player's fellows in the world go too, wherever they are.
    pub to_fellows: bool,
    /// It runs out of turn: when its quest is under way at a phase other than `needs`, the update
    /// `Nothing` (a use of a stop of a course in the wrong order answered).
    pub out_of_turn: bool,
}

/// A give's step that makes its player a hero: the gift kept at once and these appearances and
/// this behavior played on the player, the step run when its time is through, the player then a
/// hero and told a text that may name it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transformation {
    /// How long after the give's answer the step runs.
    pub seconds: f64,
    pub fx: Vec<u32>,
    pub behavior: Option<u32>,
    /// What the new hero is told (string id, table), and the variable its name fills (0: none).
    pub text: Option<(u32, u32)>,
    pub name: u32,
}

impl Transformation {
    fn word(&self) -> String {
        let fx = self
            .fx
            .iter()
            .map(|f| format!("{f:08X}"))
            .collect::<Vec<_>>()
            .join("/");
        let behavior = self
            .behavior
            .map_or_else(String::new, |b| format!("{b:08X}"));
        let (string, table) = self.text.map_or_else(
            || (String::new(), String::new()),
            |(s, t)| (format!("{s:08X}"), format!("{t:08X}")),
        );
        format!(
            "{}:{fx}:{behavior}:{string}:{table}:{:08X}",
            self.seconds, self.name
        )
    }

    fn of_word(w: &str) -> Result<Self, String> {
        let c: Vec<&str> = w.split(':').collect();
        let [seconds, fx, behavior, string, table, name] = c[..] else {
            return Err(format!("a transformation has six parts, not {w}"));
        };
        Ok(Self {
            seconds: seconds
                .parse()
                .map_err(|_| format!("{seconds} is not a number"))?,
            fx: fx
                .split('/')
                .filter(|x| !x.is_empty())
                .map(hex)
                .collect::<Result<_, _>>()?,
            behavior: optional(behavior, hex)?,
            text: match (optional(string, hex)?, optional(table, hex)?) {
                (Some(s), Some(t)) => Some((s, t)),
                _ => None,
            },
            name: optional(name, hex)?.unwrap_or(0),
        })
    }
}

/// How a step or a give puts its effects on the player: the spellcraft they are put on at (none: 1)
/// and how long each record lasts, in seconds, in place of its effect's own duration (none: the
/// effect's own).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EffectsCast {
    pub spellcraft: Option<f32>,
    pub lasts: Option<f32>,
}

impl EffectsCast {
    /// The spellcraft the effects are put on at.
    #[must_use]
    pub fn spellcraft(self) -> f32 {
        self.spellcraft.unwrap_or(1.0)
    }

    fn word(self) -> String {
        match (self.spellcraft, self.lasts) {
            (None, None) => String::new(),
            (a, b) => format!(
                "{}:{}",
                a.map_or_else(String::new, |x| x.to_string()),
                b.map_or_else(String::new, |x| x.to_string())
            ),
        }
    }

    fn of_word(w: &str) -> Result<Self, String> {
        if w.is_empty() {
            return Ok(Self::default());
        }
        let (a, b) = w
            .split_once(':')
            .ok_or_else(|| format!("effects put on as {w}, not SPELLCRAFT:SECONDS"))?;
        let part = |x: &str| -> Result<Option<f32>, String> {
            if x.is_empty() {
                Ok(None)
            } else {
                x.parse()
                    .map(Some)
                    .map_err(|_| format!("{x} is not a number"))
            }
        };
        Ok(Self {
            spellcraft: part(a)?,
            lasts: part(b)?,
        })
    }
}

/// What a person or an object does with an item given it that moves no quest (a toll, a donation,
/// an offering, a filled bucket): it keeps the item, says its lines, and gives what it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Give {
    /// The template of the person or the object given to.
    pub to: u32,
    /// The template of the item given (none: any item).
    pub item: Option<u32>,
    /// Exactly how many of the item it wants (none: whatever is given, all of it taken).
    pub wants: Option<u32>,
    pub gives: Vec<u32>,
    /// How many of each item given, in order (1 when left out).
    pub counts: Vec<u32>,
    /// The effects it puts on the player (their saved states), and a text shown after them.
    pub effects: Vec<u32>,
    pub text: Option<(u32, u32)>,
    /// Its effects tell no line of their own; its text is still told.
    pub effects_quiet: bool,
    /// How its effects are put on.
    pub effects_cast: EffectsCast,
    /// What the person or the object plays as it takes the item.
    pub fx: Option<u32>,
    /// The quests it requires, at a phase or done.
    pub requires: Vec<(u32, Need)>,
    pub placed: String,
}

/// Every quest, step and give that moves no quest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuestTable {
    pub quests: Vec<QuestDef>,
    pub steps: Vec<Step>,
    pub gives: Vec<Give>,
    /// Rows of like rooms: a step leading to one of a row's rooms leads to one of them.
    pub rooms: Vec<Vec<Room>>,
}

fn hex(s: &str) -> Result<u32, String> {
    u32::from_str_radix(s, 16).map_err(|e| format!("{s}: {e}"))
}

/// A column's value, if it holds one.
fn optional<T>(s: &str, read: impl Fn(&str) -> Result<T, String>) -> Result<Option<T>, String> {
    if s.is_empty() {
        Ok(None)
    } else {
        read(s).map(Some)
    }
}

/// What a row requires of other quests: `QUEST:N`, `QUEST:done`, `QUEST:free`, `QUEST:failed` or
/// `QUEST:never`, joined by `,`.
fn requirements(s: &str) -> Result<Vec<(u32, Need)>, String> {
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(|x| {
            let (q, n) = x
                .split_once(':')
                .ok_or_else(|| format!("a requirement is QUEST:N, not {x}"))?;
            let need = match n {
                "done" => Need::Done,
                "free" => Need::Free,
                "failed" => Need::Failed,
                "never" => Need::NeverDone,
                _ => Need::Phase(num(n)?),
            };
            Ok((hex(q)?, need))
        })
        .collect()
}

fn subquests(s: &str) -> Result<Subquests, String> {
    let mut f = s.splitn(3, ':');
    let (Some(phase), Some(any), Some(list)) = (f.next(), f.next(), f.next()) else {
        return Err(format!(
            "a phase's subquests are PHASE:ANY:QUEST/QUEST, not {s}"
        ));
    };
    Ok(Subquests {
        phase: num(phase)?,
        quests: list
            .split('/')
            .filter(|x| !x.is_empty())
            .map(hex)
            .collect::<Result<_, _>>()?,
        any: any == "1",
    })
}

fn pair(s: &str) -> Result<(u32, u32), String> {
    let (a, b) = s
        .split_once(':')
        .ok_or_else(|| format!("a string reference is string:table, not {s}"))?;
    Ok((hex(a)?, hex(b)?))
}

/// An update's effect, `KIND:STATE`, with `@SPELLCRAFT` after it where that isn't 1.
fn update_effect(s: &str) -> Result<(u32, u32, f32), String> {
    let (effect, at) = match s.split_once('@') {
        Some((e, a)) => (e, num(a)?),
        None => (s, 1.0),
    };
    let (kind, state) = pair(effect)?;
    Ok((kind, state, at))
}

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    s.parse::<T>().map_err(|e| format!("{s}: {e}"))
}

impl QuestTable {
    /// A quest's definition.
    #[must_use]
    pub fn quest(&self, id: u32) -> Option<&QuestDef> {
        self.quests.iter().find(|q| q.id == id)
    }

    /// The subquests a phase of a quest is done by, if it is.
    #[must_use]
    pub fn subquests(&self, quest: u32, phase: u32) -> Option<&Subquests> {
        self.quest(quest)?
            .subquests
            .iter()
            .find(|p| p.phase == phase && !p.quests.is_empty())
    }

    /// Every effect the quests' updates, the steps and the gives put on a player, by its saved
    /// state: what the start reads from the install, with the recipes they grant.
    pub fn effect_states(&self) -> impl Iterator<Item = u32> + '_ {
        self.steps
            .iter()
            .flat_map(|s| s.effects.iter().copied())
            .chain(
                self.quests
                    .iter()
                    .flat_map(|q| q.effects.iter().map(|(_, e, _)| *e)),
            )
            .chain(self.gives.iter().flat_map(|g| g.effects.iter().copied()))
    }

    /// Every recipe the table's steps teach by name.
    pub fn recipes_taught(&self) -> impl Iterator<Item = u32> + '_ {
        self.steps.iter().flat_map(|s| s.recipes.iter().copied())
    }

    /// The quests and phases a quest is a subquest of.
    pub fn parents(&self, sub: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.quests.iter().flat_map(move |q| {
            q.subquests
                .iter()
                .filter(move |p| p.quests.contains(&sub))
                .map(move |p| (q.id, p.phase))
        })
    }

    /// The table as text.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::from("# kind\tfields...\n");
        let r = |(a, b): (u32, u32)| format!("{a:08X}:{b:08X}");
        for q in &self.quests {
            let j = q
                .journals
                .iter()
                .map(|x| r(*x))
                .collect::<Vec<_>>()
                .join(",");
            let effects = q
                .effects
                .iter()
                .map(|(k, e, at)| {
                    if (*at - 1.0).abs() < f32::EPSILON {
                        format!("{k:08X}:{e:08X}")
                    } else {
                        format!("{k:08X}:{e:08X}@{at}")
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            let subs = q
                .subquests
                .iter()
                .map(|p| {
                    let list = p
                        .quests
                        .iter()
                        .map(|x| format!("{x:08X}"))
                        .collect::<Vec<_>>()
                        .join("/");
                    format!("{}:{}:{list}", p.phase, u8::from(p.any))
                })
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(
                out,
                "quest\t{:08X}\t{}\t{}\t{:08X}\t{}\t{j}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{effects}\t{subs}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                q.id,
                q.name.to_text(),
                r(q.description),
                q.icon,
                u8::from(q.play_fx),
                q.challenge,
                q.duration,
                q.retry,
                q.xp,
                u8::from(q.cancellable),
                q.placed,
                u8::from(q.hidden),
                q.min_level,
                u8::from(q.fails_on_death),
                u8::from(q.once),
                q.fellows.word(),
                q.ranges
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                u8::from(q.hero_only),
                q.required
                    .map_or_else(String::new, |(q, st)| format!("{q:08X}:{st:08X}")),
                q.pay.word(),
                q.timed_phase,
                q.cancel_wait.map_or_else(String::new, |w| w.to_string()),
                u8::from(q.fails_on_logout),
                u8::from(q.fails_on_teleport),
                u8::from(q.duration_by_calendar),
                u8::from(q.ends_as_given),
            );
        }
        for s in &self.steps {
            let trigger = match s.trigger {
                Trigger::Use(t) => format!("use:{t:08X}"),
                Trigger::UseOn(i, t) => format!("useon:{i:08X}:{t:08X}"),
                Trigger::Give(i, t) => format!("give:{i:08X}:{t:08X}"),
                Trigger::GiveClass(c, t) => format!("giveclass:{c:08X}:{t:08X}"),
                Trigger::Arrive(t) => format!("arrive:{t:08X}"),
                Trigger::ArriveFrom(t, o) => format!("arrivefrom:{t:08X}:{o:016X}"),
                Trigger::Take(t) => format!("take:{t:08X}"),
                Trigger::Kill(t) => format!("kill:{t:08X}"),
                Trigger::KillIn(t, c) => format!("killin:{t:08X}:{c}"),
                Trigger::KillNear(t, m) => format!("killnear:{t:08X}:{m}"),
                Trigger::HurtNear(t, m) => format!("hurtnear:{t:08X}:{m}"),
                Trigger::Done(q) => format!("done:{q:08X}"),
                Trigger::Given(q) => format!("given:{q:08X}"),
            };
            let update = match s.update {
                Update::Bestow => "bestow".to_string(),
                Update::Advance(n) => format!("advance:{n}"),
                Update::Complete => "complete".to_string(),
                Update::Fail => "fail".to_string(),
                Update::Nothing => "none".to_string(),
            };
            let gives = s
                .gives
                .iter()
                .enumerate()
                .map(|(i, g)| match s.counts.get(i).copied().unwrap_or(1) {
                    1 => format!("{g:08X}"),
                    n => format!("{g:08X}x{n}"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let effects = s
                .effects
                .iter()
                .map(|g| format!("{g:08X}"))
                .collect::<Vec<_>>()
                .join(",");
            let text = s.text.map_or_else(String::new, r);
            let recipes = s
                .recipes
                .iter()
                .map(|g| format!("{g:08X}"))
                .collect::<Vec<_>>()
                .join(",");
            let skills = s
                .skills
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let requires = s
                .requires
                .iter()
                .map(|(q, n)| match n {
                    Need::Phase(p) => format!("{q:08X}:{p}"),
                    Need::Done => format!("{q:08X}:done"),
                    Need::Free => format!("{q:08X}:free"),
                    Need::Failed => format!("{q:08X}:failed"),
                    Need::NeverDone => format!("{q:08X}:never"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let takes = s
                .takes
                .iter()
                .map(|g| format!("{g:08X}"))
                .collect::<Vec<_>>()
                .join(",");
            let to = s.to.map_or_else(String::new, |p| {
                format!(
                    "{:08X}:{}:{}:{}:{}",
                    p.cell, p.origin[0], p.origin[1], p.origin[2], p.heading
                )
            });
            let _ = writeln!(
                out,
                "step\t{:08X}\t{}\t{trigger}\t{}\t{update}\t{}\t{gives}\t{}\t{requires}\t{takes}\t{to}\t{effects}\t{text}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{recipes}\t{}\t{}\t{}\t{skills}\t{}",
                s.quest,
                s.needs,
                s.tell.as_ref().map(Words::to_text).unwrap_or_default(),
                s.xp,
                s.placed,
                u8::from(s.fellows),
                s.wants.map_or_else(String::new, |n| n.to_string()),
                s.levels
                    .map_or_else(String::new, |(a, b)| format!("{a}:{b}")),
                s.xp_share,
                s.transforms
                    .as_ref()
                    .map_or_else(String::new, Transformation::word),
                s.chance.map_or_else(String::new, |c| c.to_string()),
                u8::from(s.effects_quiet),
                s.key,
                u8::from(s.to_fellows),
                u8::from(s.out_of_turn),
                s.effects_cast.word(),
            );
        }
        for g in &self.gives {
            let gives = g
                .gives
                .iter()
                .enumerate()
                .map(|(i, x)| match g.counts.get(i).copied().unwrap_or(1) {
                    1 => format!("{x:08X}"),
                    n => format!("{x:08X}x{n}"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let effects = g
                .effects
                .iter()
                .map(|e| format!("{e:08X}"))
                .collect::<Vec<_>>()
                .join(",");
            let requires = g
                .requires
                .iter()
                .map(|(q, n)| match n {
                    Need::Phase(p) => format!("{q:08X}:{p}"),
                    Need::Done => format!("{q:08X}:done"),
                    Need::Free => format!("{q:08X}:free"),
                    Need::Failed => format!("{q:08X}:failed"),
                    Need::NeverDone => format!("{q:08X}:never"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(
                out,
                "give\t{:08X}\t{}\t{}\t{gives}\t{effects}\t{}\t{}\t{requires}\t{}\t{}\t{}",
                g.to,
                g.item.map_or_else(String::new, |i| format!("{i:08X}")),
                g.wants.map_or_else(String::new, |n| n.to_string()),
                g.text.map_or_else(String::new, r),
                g.fx.map_or_else(String::new, |f| format!("{f:08X}")),
                g.placed,
                u8::from(g.effects_quiet),
                g.effects_cast.word(),
            );
        }
        for row in &self.rooms {
            let rooms = row
                .iter()
                .map(|r| {
                    let p = r.place;
                    format!(
                        "{:08X}:{}:{}:{}:{}:{:08X}",
                        p.cell, p.origin[0], p.origin[1], p.origin[2], p.heading, r.holds
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(out, "rooms\t{rooms}");
        }
        out
    }

    /// Read a table's text.
    ///
    /// # Errors
    /// A row without its columns, or a value that does not read.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut t = Self::default();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |e: String| format!("line {}: {e}", n + 1);
            let c: Vec<&str> = line.split('\t').collect();
            match c[0] {
                "rooms" if c.len() == 2 => {
                    let row = c[1]
                        .split(',')
                        .map(|r| {
                            let f: Vec<&str> = r.split(':').collect();
                            if f.len() != 6 {
                                return Err(format!("a room is CELL:X:Y:Z:HEADING:HOLDS, not {r}"));
                            }
                            Ok(Room {
                                place: Place {
                                    cell: hex(f[0])?,
                                    origin: [num(f[1])?, num(f[2])?, num(f[3])?],
                                    heading: num(f[4])?,
                                },
                                holds: hex(f[5])?,
                            })
                        })
                        .collect::<Result<_, _>>()
                        .map_err(at)?;
                    t.rooms.push(row);
                }
                "quest" if (13..=30).contains(&c.len()) => t.quests.push(QuestDef {
                    id: hex(c[1]).map_err(at)?,
                    name: Words::from_text(c[2]).map_err(at)?,
                    description: pair(c[3]).map_err(at)?,
                    icon: hex(c[4]).map_err(at)?,
                    play_fx: c[5] == "1",
                    journals: c[6]
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(pair)
                        .collect::<Result<_, _>>()
                        .map_err(at)?,
                    challenge: num(c[7]).map_err(at)?,
                    duration: num(c[8]).map_err(at)?,
                    retry: num(c[9]).map_err(at)?,
                    xp: num(c[10]).map_err(at)?,
                    cancellable: c[11] == "1",
                    placed: c[12].to_string(),
                    hidden: c.get(13) == Some(&"1"),
                    effects: c
                        .get(14)
                        .copied()
                        .unwrap_or("")
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(update_effect)
                        .collect::<Result<_, _>>()
                        .map_err(at)?,
                    subquests: c
                        .get(15)
                        .copied()
                        .unwrap_or("")
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(subquests)
                        .collect::<Result<_, _>>()
                        .map_err(at)?,
                    min_level: match c.get(16) {
                        Some(v) if !v.is_empty() => num(v).map_err(at)?,
                        _ => 0,
                    },
                    fails_on_death: c.get(17) == Some(&"1"),
                    fails_on_logout: c.get(26) == Some(&"1"),
                    fails_on_teleport: c.get(27) == Some(&"1"),
                    duration_by_calendar: c.get(28) == Some(&"1"),
                    ends_as_given: c.get(29) == Some(&"1"),
                    once: c.get(18) == Some(&"1"),
                    fellows: match c.get(19) {
                        Some(v) if !v.is_empty() => Fellows::of_word(num(v).map_err(at)?),
                        _ => Fellows::default(),
                    },
                    ranges: c
                        .get(20)
                        .copied()
                        .unwrap_or("")
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(num)
                        .collect::<Result<_, _>>()
                        .map_err(at)?,
                    hero_only: c.get(21) == Some(&"1"),
                    required: match c.get(22) {
                        Some(v) if !v.is_empty() => Some(pair(v).map_err(at)?),
                        _ => None,
                    },
                    pay: match c.get(23) {
                        Some(v) if !v.is_empty() => CompletionPay::of_word(v).map_err(at)?,
                        _ => CompletionPay::default(),
                    },
                    timed_phase: match c.get(24) {
                        Some(v) if !v.is_empty() => num(v).map_err(at)?,
                        _ => 0,
                    },
                    cancel_wait: match c.get(25) {
                        Some(v) if !v.is_empty() => Some(num(v).map_err(at)?),
                        _ => None,
                    },
                }),
                "step" if (9..=27).contains(&c.len()) => {
                    let (kind, tpl) = c[3]
                        .split_once(':')
                        .ok_or_else(|| at(format!("a trigger is kind:template, not {}", c[3])))?;
                    let trigger = match kind {
                        "useon" | "give" | "giveclass" => {
                            let (i, t) = tpl.split_once(':').ok_or_else(|| {
                                at(format!("{kind} takes ITEM:TARGET, not {tpl}"))
                            })?;
                            let (i, t) = (hex(i).map_err(at)?, hex(t).map_err(at)?);
                            match kind {
                                "give" => Trigger::Give(i, t),
                                "giveclass" => Trigger::GiveClass(i, t),
                                _ => Trigger::UseOn(i, t),
                            }
                        }
                        "use" => Trigger::Use(hex(tpl).map_err(at)?),
                        "arrive" => Trigger::Arrive(hex(tpl).map_err(at)?),
                        "arrivefrom" => {
                            let (t, o) = tpl.split_once(':').ok_or_else(|| {
                                at(format!("arrivefrom takes TEMPLATE:OBJECT, not {tpl}"))
                            })?;
                            let o = u64::from_str_radix(o, 16)
                                .map_err(|e| at(format!("an object id: {e}")))?;
                            Trigger::ArriveFrom(hex(t).map_err(at)?, o)
                        }
                        "take" => Trigger::Take(hex(tpl).map_err(at)?),
                        "kill" => Trigger::Kill(hex(tpl).map_err(at)?),
                        "killin" => {
                            let (t, c) = tpl.split_once(':').ok_or_else(|| {
                                at(format!("killin takes TEMPLATE:CAMP, not {tpl}"))
                            })?;
                            let c = c.parse().map_err(|e| at(format!("a camp's row: {e}")))?;
                            Trigger::KillIn(hex(t).map_err(at)?, c)
                        }
                        "killnear" => {
                            let (t, m) = tpl.split_once(':').ok_or_else(|| {
                                at(format!("killnear takes TEMPLATE:METERS, not {tpl}"))
                            })?;
                            let m = m.parse().map_err(|e| at(format!("meters: {e}")))?;
                            Trigger::KillNear(hex(t).map_err(at)?, m)
                        }
                        "hurtnear" => {
                            let (t, m) = tpl.split_once(':').ok_or_else(|| {
                                at(format!("hurtnear takes TEMPLATE:METERS, not {tpl}"))
                            })?;
                            let m = m.parse().map_err(|e| at(format!("meters: {e}")))?;
                            Trigger::HurtNear(hex(t).map_err(at)?, m)
                        }
                        "done" => Trigger::Done(hex(tpl).map_err(at)?),
                        "given" => Trigger::Given(hex(tpl).map_err(at)?),
                        other => return Err(at(format!("a trigger of kind {other}"))),
                    };
                    let col = |i: usize| c.get(i).copied().unwrap_or("");
                    let requires = requirements(col(9)).map_err(at)?;
                    let takes = col(10)
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(hex)
                        .collect::<Result<_, _>>()
                        .map_err(at)?;
                    let to = if col(11).is_empty() {
                        None
                    } else {
                        let f: Vec<&str> = col(11).split(':').collect();
                        if f.len() != 5 {
                            return Err(at(format!(
                                "a place is CELL:X:Y:Z:HEADING, not {}",
                                col(11)
                            )));
                        }
                        Some(Place {
                            cell: hex(f[0]).map_err(at)?,
                            origin: [
                                num(f[1]).map_err(at)?,
                                num(f[2]).map_err(at)?,
                                num(f[3]).map_err(at)?,
                            ],
                            heading: num(f[4]).map_err(at)?,
                        })
                    };
                    let gifts: Vec<(u32, u32)> = c[7]
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(|x| match x.split_once('x') {
                            Some((g, n)) => Ok((hex(g)?, num(n)?)),
                            None => Ok((hex(x)?, 1)),
                        })
                        .collect::<Result<_, String>>()
                        .map_err(at)?;
                    let update = match c[5].split_once(':') {
                        Some(("advance", k)) => Update::Advance(num(k).map_err(at)?),
                        None if c[5] == "bestow" => Update::Bestow,
                        None if c[5] == "complete" => Update::Complete,
                        None if c[5] == "fail" => Update::Fail,
                        None if c[5] == "none" => Update::Nothing,
                        _ => return Err(at(format!("an update {}", c[5]))),
                    };
                    t.steps.push(Step {
                        key: col(22).to_string(),
                        quest: hex(c[1]).map_err(at)?,
                        needs: num(c[2]).map_err(at)?,
                        trigger,
                        tell: if c[4].is_empty() {
                            None
                        } else {
                            Some(Words::from_text(c[4]).map_err(at)?)
                        },
                        update,
                        xp: num(c[6]).map_err(at)?,
                        gives: gifts.iter().map(|(g, _)| *g).collect(),
                        counts: if gifts.iter().all(|(_, n)| *n == 1) {
                            Vec::new()
                        } else {
                            gifts.iter().map(|(_, n)| *n).collect()
                        },
                        effects: col(12)
                            .split(',')
                            .filter(|x| !x.is_empty())
                            .map(hex)
                            .collect::<Result<_, _>>()
                            .map_err(at)?,
                        text: if col(13).is_empty() {
                            None
                        } else {
                            Some(pair(col(13)).map_err(at)?)
                        },
                        recipes: col(21)
                            .split(',')
                            .filter(|x| !x.is_empty())
                            .map(hex)
                            .collect::<Result<_, _>>()
                            .map_err(at)?,
                        skills: col(25)
                            .split(',')
                            .filter(|x| !x.is_empty())
                            .map(num)
                            .collect::<Result<_, _>>()
                            .map_err(at)?,
                        placed: c[8].to_string(),
                        requires,
                        takes,
                        to,
                        races: Vec::new(),
                        effects_last: false,
                        told_refused: false,
                        effects_quiet: col(20) == "1",
                        effects_cast: EffectsCast::of_word(col(26)).map_err(at)?,
                        fellows: col(14) == "1",
                        wants: if col(15).is_empty() {
                            None
                        } else {
                            Some(num(col(15)).map_err(at)?)
                        },
                        levels: match col(16).split_once(':') {
                            Some((a, b)) => Some((
                                a.parse().map_err(|_| at(format!("a level {a}")))?,
                                b.parse().map_err(|_| at(format!("a level {b}")))?,
                            )),
                            None => None,
                        },
                        xp_share: if col(17).is_empty() {
                            0.0
                        } else {
                            col(17)
                                .parse()
                                .map_err(|_| at(format!("a share {}", col(17))))?
                        },
                        transforms: optional(col(18), Transformation::of_word).map_err(at)?,
                        chance: if col(19).is_empty() {
                            None
                        } else {
                            Some(
                                col(19)
                                    .parse()
                                    .map_err(|_| at(format!("a chance {}", col(19))))?,
                            )
                        },
                        to_fellows: col(23) == "1",
                        out_of_turn: col(24) == "1",
                    });
                }
                "give" if (10..=12).contains(&c.len()) => {
                    let gifts: Vec<(u32, u32)> = c[4]
                        .split(',')
                        .filter(|x| !x.is_empty())
                        .map(|x| match x.split_once('x') {
                            Some((g, n)) => Ok((hex(g)?, num(n)?)),
                            None => Ok((hex(x)?, 1)),
                        })
                        .collect::<Result<_, String>>()
                        .map_err(at)?;
                    t.gives.push(Give {
                        to: hex(c[1]).map_err(at)?,
                        item: optional(c[2], hex).map_err(at)?,
                        wants: optional(c[3], num).map_err(at)?,
                        gives: gifts.iter().map(|(g, _)| *g).collect(),
                        counts: if gifts.iter().all(|(_, n)| *n == 1) {
                            Vec::new()
                        } else {
                            gifts.iter().map(|(_, n)| *n).collect()
                        },
                        effects: c[5]
                            .split(',')
                            .filter(|x| !x.is_empty())
                            .map(hex)
                            .collect::<Result<_, _>>()
                            .map_err(at)?,
                        text: optional(c[6], pair).map_err(at)?,
                        effects_quiet: c.get(10) == Some(&"1"),
                        effects_cast: EffectsCast::of_word(c.get(11).copied().unwrap_or(""))
                            .map_err(at)?,
                        fx: optional(c[7], hex).map_err(at)?,
                        requires: requirements(c[8]).map_err(at)?,
                        placed: c[9].to_string(),
                    });
                }
                other => {
                    return Err(at(format!(
                        "a row of kind {other} with {} columns",
                        c.len()
                    )))
                }
            }
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the table's own list of the effects its rows name, on a hand-built table)
    use super::*;

    #[test]
    fn an_effect_only_a_give_names_is_among_the_effects_the_table_names() {
        let give = Give {
            to: 0x4700_31D9,
            item: Some(0x4700_31DA),
            wants: None,
            gives: Vec::new(),
            counts: Vec::new(),
            effects: vec![0x6F00_1DEF],
            text: None,
            effects_quiet: false,
            effects_cast: EffectsCast::default(),
            fx: None,
            requires: Vec::new(),
            placed: "authored for a test".into(),
        };
        let t = QuestTable {
            gives: vec![give],
            ..QuestTable::default()
        };
        assert_eq!(t.effect_states().collect::<Vec<_>>(), vec![0x6F00_1DEF]);
    }
}
