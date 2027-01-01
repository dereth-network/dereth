//! EmoteScript (`.es`): what a creature or a thing says and does, written as text.
//!
//! ```text
//! Use:                                        when: a set, with what it is about after the colon
//!     - TurnToTarget                          what is done, line by line
//!     - Delay: 1, Tell: Hello, and welcome!   some of its numbers may go before it
//!     - InqQuest: CowTip                      a question
//!         QuestSuccess:                       what is done on its answer, further in
//!             - Give: Pack Cow (33965), 2     a name may go before a number
//!         QuestFailure:
//!             - Goto: refuse
//! GotoSet: refuse, Probability: 25%
//!     - Say: No.
//! ```
//!
//! What a set or an action is about goes after its colon in the order of [`slots`], or as
//! `Name: value` in any. A question that has no name is given one of what it asks, as the world's
//! rows name theirs, so its answers find it.

use std::collections::{BTreeMap, BTreeSet};

use lyceum_annals::taken::Remark;
use serde_json::Value as J;
use toml::{Table, Value as T};

use super::Names;

/// What is said after the colon, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Slot {
    /// All of the rest, as it is: what is said.
    Text(&'static str),
    /// The name of a quest, an event, a signal or a set.
    Named,
    /// A number or its name, in this field.
    Of(&'static str),
    /// The same, which may be left out; the server then does what it does without.
    May(&'static str),
    /// A share: `50%` or `0.5`.
    Share(&'static str),
    /// The least and the most: `1-5`, or the least alone.
    Range(&'static str, &'static str),
    /// The number of a weenie, after its name or alone.
    Class,
    Spell,
    /// `0x12340001 [1 2 3] 1 0 0 0`; the cell is said only when this is `true`.
    Place(bool),
    /// `1 0 0 0`, or a point of the compass.
    Facing,
    /// What a question is called; without, it is given a name.
    Asked,
}

use Slot::{Asked, Class, Facing, May, Named, Of, Place, Range, Share, Spell, Text};

/// What goes after the colon of an action; `None` for one that isn't known how to be written.
fn slots(action: &str) -> Option<&'static [Slot]> {
    Some(match action {
        "Act" | "AdminSpam" | "BLog" | "DirectBroadcast" | "FellowBroadcast" | "LocalBroadcast"
        | "PopUp" | "Say" | "Tell" | "TellFellow" | "TextDirect" | "WorldBroadcast" => {
            &[Text("message")]
        }
        "EraseMyQuest" | "EraseQuest" | "Goto" | "InqEvent" | "InqFellowQuest" | "InqMyQuest"
        | "InqQuest" | "LocalSignal" | "StampFellowQuest" | "StampMyQuest" | "StampQuest"
        | "StartEvent" | "StopEvent" | "UpdateFellowQuest" | "UpdateMyQuest" | "UpdateQuest" => {
            &[Named]
        }
        "Activate" | "CloseMe" | "DeleteSelf" | "Generate" | "KillSelf" | "LockFellow"
        | "OpenMe" | "RemoveVitaePenalty" | "ResetHomePosition" | "StartBarber"
        | "TurnToTarget" => &[],
        "InqContractsFull" => &[Asked],
        "AddCharacterTitle" => &[Of("amount")],
        "AddContract" | "RemoveContract" | "UntrainSkill" => &[Of("stat")],
        "AwardLevelProportionalSkillXP" => {
            &[Of("stat"), Share("percent"), Range("min_64", "max_64")]
        }
        "AwardLevelProportionalXP" => &[Share("percent"), Range("min_64", "max_64")],
        "AwardLuminance" | "AwardNoShareXP" | "AwardXP" | "SpendLuminance" => &[Of("amount_64")],
        "AwardSkillPoints" | "DecrementIntStat" | "IncrementIntStat" => {
            &[Of("stat"), May("amount")]
        }
        "AwardSkillXP" | "SetIntStat" => &[Of("stat"), Of("amount")],
        "SetBoolStat" => &[Of("stat"), May("amount")],
        "SetInt64Stat" => &[Of("stat"), Of("amount_64")],
        "AwardTrainingCredits" => &[May("amount")],
        "InflictVitaePenalty" => &[Of("amount")],
        "CastSpell" | "CastSpellInstant" | "PetCastSpellOnOwner" | "TeachSpell" => &[Spell],
        "CreateTreasure" => &[Of("wealth_rating")],
        "DecrementMyQuest" | "DecrementQuest" | "IncrementMyQuest" | "IncrementQuest" => {
            &[Named, May("amount")]
        }
        "SetMyQuestCompletions"
        | "SetQuestCompletions"
        | "SetQuestBitsOn"
        | "SetQuestBitsOff"
        | "SetMyQuestBitsOn"
        | "SetMyQuestBitsOff"
        | "InqQuestBitsOn"
        | "InqQuestBitsOff"
        | "InqMyQuestBitsOn"
        | "InqMyQuestBitsOff" => &[Named, Of("amount")],
        "ForceMotion" | "Motion" => &[Of("motion")],
        "PhysScript" => &[Of("p_script")],
        "Sound" => &[Of("sound")],
        "Give" | "TakeItems" => &[Class, May("stack_size")],
        "InqOwnsItems" => &[Class, May("stack_size"), Asked],
        "InqPackSpace" => &[May("amount"), Asked],
        "InqAttributeStat"
        | "InqRawAttributeStat"
        | "InqSecondaryAttributeStat"
        | "InqRawSecondaryAttributeStat"
        | "InqSkillStat"
        | "InqRawSkillStat"
        | "InqIntStat" => &[Of("stat"), Range("min", "max"), Asked],
        "InqInt64Stat" => &[Of("stat"), Range("min_64", "max_64"), Asked],
        "InqFloatStat" => &[Of("stat"), Range("min_dbl", "max_dbl"), Asked],
        "InqBoolStat" | "InqSkillTrained" | "InqSkillSpecialized" => &[Of("stat"), Asked],
        "InqStringStat" => &[Of("stat"), Text("test_string"), Asked],
        "InqFellowNum" | "InqNumCharacterTitles" => &[Range("min", "max"), Asked],
        "InqQuestSolves" | "InqMyQuestSolves" => &[Named, Range("min", "max")],
        "InqYesNo" => &[Text("test_string"), Asked],
        "Move" => &[Place(false)],
        "MoveHome" => &[],
        "MoveToPos" | "SetSanctuaryPosition" | "TeleportTarget" => &[Place(true)],
        "Turn" => &[Facing],
        _ => return None,
    })
}

/// Whether what is further in under this action is done on its answer.
fn asks(action: &str) -> bool {
    action.starts_with("Inq") || action.starts_with("Update") || action == "Goto"
}

/// What a script says.
#[derive(Debug)]
pub(super) struct Script {
    /// Its sets, as a row has them.
    pub sets: Vec<T>,
    pub remarks: Vec<Remark>,
    /// The names questions were given here.
    pub named: Vec<String>,
}

pub(super) fn read(names: &Names<'_>, text: &str) -> Script {
    let mut to = Reads {
        names,
        sets: Vec::new(),
        open: Vec::new(),
        asked: BTreeSet::new(),
        named: Vec::new(),
        remarks: Vec::new(),
    };
    for (n, line) in text.lines().enumerate() {
        to.line(n + 1, line);
    }
    to.same_twice();
    let sets = to.sets.into_iter().map(Set::row).collect();
    Script {
        sets,
        remarks: to.remarks,
        named: to.named,
    }
}

/// How far in a line begins, with a tab for up to four.
fn indent(line: &str) -> usize {
    let mut at = 0;
    for c in line.chars() {
        match c {
            '\t' => at = at / 4 * 4 + 4,
            c if c.is_whitespace() => at += 1,
            _ => break,
        }
    }
    at
}

/// `s` with nothing but its letters and digits, in lower case.
pub(super) fn plain(s: &str) -> String {
    let all = s.chars().filter(|c| c.is_alphanumeric());
    all.flat_map(char::to_lowercase).collect()
}

/// A set that was read.
#[derive(Debug)]
struct Set {
    line: usize,
    row: Table,
    /// The line of the question it answers, when it stands under one.
    answers: Option<usize>,
    actions: Vec<(usize, Table)>,
}

impl Set {
    fn row(self) -> T {
        let mut row = self.row;
        if !self.actions.is_empty() {
            let all = self.actions.into_iter().map(|(_, a)| T::Table(a));
            row.insert("action".into(), T::Array(all.collect()));
        }
        T::Table(row)
    }
}

/// What the lines further in belong to.
#[derive(Clone, Copy, Debug)]
enum Under {
    Set(usize),
    /// A set that wasn't read: what is under it isn't either. The remark of it.
    Lost(usize),
    /// The same of an action, whose answers begin further in than it.
    Unasked(usize),
}

struct Reads<'a> {
    names: &'a Names<'a>,
    sets: Vec<Set>,
    open: Vec<(usize, Under)>,
    /// What the questions are called.
    asked: BTreeSet<String>,
    /// Those that were given them here, as they are written.
    named: Vec<String>,
    remarks: Vec<Remark>,
}

/// What was said after a colon: in order, and by name.
#[derive(Debug, Default)]
struct Said {
    order: Vec<String>,
    named: BTreeMap<&'static str, String>,
}

/// What can be said by name, and its field.
const NAMED: [(&str, &str); 31] = [
    ("probability", "probability"),
    ("style", "style"),
    ("substyle", "substyle"),
    ("quest", "quest"),
    ("vendortype", "vendor_type"),
    ("minhealth", "min_health"),
    ("maxhealth", "max_health"),
    ("delay", "delay"),
    ("extent", "extent"),
    ("message", "message"),
    ("teststring", "test_string"),
    ("stat", "stat"),
    ("amount", "amount"),
    ("amount64", "amount_64"),
    ("percent", "percent"),
    ("min64", "min_64"),
    ("max64", "max_64"),
    ("minfloat", "min_dbl"),
    ("maxfloat", "max_dbl"),
    ("stacksize", "stack_size"),
    ("palette", "palette"),
    ("shade", "shade"),
    ("spellid", "spell_id"),
    ("objcellid", "obj_cell_id"),
    ("originx", "origin_x"),
    ("originy", "origin_y"),
    ("originz", "origin_z"),
    ("anglesw", "angles_w"),
    ("anglesx", "angles_x"),
    ("anglesy", "angles_y"),
    ("anglesz", "angles_z"),
];

/// The field `word` names, of a set or of an action whose range is `range`.
fn field(word: &str, range: Option<(&'static str, &'static str)>) -> Option<&'static str> {
    let word = plain(word);
    match (word.as_str(), range) {
        ("min", Some((min, _))) => Some(min),
        ("max", Some((_, max))) => Some(max),
        _ => NAMED.iter().find(|n| n.0 == word).map(|n| n.1),
    }
}

/// `text` cut at its commas: not at those inside brackets or quotes, or between the thousands of a
/// number.
fn cut(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut one) = (Vec::new(), String::new());
    let (mut deep, mut quoted) = (0_usize, false);
    for (i, c) in chars.iter().enumerate() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' if !quoted => deep += 1,
            ')' | ']' if !quoted => deep = deep.saturating_sub(1),
            _ => {}
        }
        if *c == ',' && deep == 0 && !quoted && !is_thousands(&chars, i) {
            out.push(std::mem::take(&mut one));
        } else {
            one.push(*c);
        }
    }
    out.push(one);
    let mut out: Vec<String> = out.iter().map(|s| s.trim().to_owned()).collect();
    if out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

/// Whether the comma at `i` is between the thousands of a number: `1,000,000`.
fn is_thousands(all: &[char], i: usize) -> bool {
    let digit = |c: Option<&char>| c.is_some_and(char::is_ascii_digit);
    let after = all[i + 1..].iter().take_while(|c| c.is_ascii_digit());
    if after.take(4).count() != 3 {
        return false;
    }
    let mut at = i;
    // No number that is meant has more: a long list of them isn't gone through for each comma.
    for _ in 0..8 {
        let mut digits = 0;
        while digits < 4 && at > 0 && digit(all.get(at - 1)) {
            at -= 1;
            digits += 1;
        }
        let more = at > 0 && all[at - 1] == ',';
        match digits {
            3 if more => at -= 1,
            1..=3 if !more => return true,
            _ => return false,
        }
    }
    false
}

/// A number as people write one: `0x54`, `1,000`, `25 000`, `-1.5`.
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().map(f64::from);
    }
    for between in [',', ' '] {
        let mut parts = t.split(between);
        let first = parts.next()?.trim_start_matches('-');
        let rest: Vec<&str> = parts.collect();
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
        let is = !rest.is_empty()
            && (1..=3).contains(&first.len())
            && digits(first)
            && rest.iter().all(|r| r.len() == 3 && digits(r));
        if is {
            return t.replace(between, "").parse().ok();
        }
    }
    let good = t.chars().all(|c| c.is_ascii_digit() || "+-.".contains(c));
    t.parse().ok().filter(|_| good)
}

fn whole(text: &str) -> Option<i64> {
    let t = text.trim();
    if let Ok(n) = t.parse() {
        return Some(n);
    }
    #[allow(clippy::cast_possible_truncation)] // it is whole and small enough
    let of = |f: f64| (f.fract() == 0.0 && f.abs() < 9e15).then_some(f as i64);
    number(t).and_then(of)
}

/// A share: `50%` is 0.5.
fn share(text: &str) -> Option<f64> {
    match text.trim().strip_suffix('%') {
        Some(p) => number(p).map(|p| p / 100.0),
        None => number(text),
    }
}

/// `1-5` as its two ends; what has one is the least alone.
fn ends(text: &str) -> (&str, Option<&str>) {
    let from = text.char_indices().skip(1);
    let mut dashes = from.filter(|(i, c)| {
        *c == '-'
            && text[..*i]
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit() || c == '%')
    });
    match dashes.next() {
        Some((i, _)) => (text[..i].trim(), Some(text[i + 1..].trim())),
        None => (text.trim(), None),
    }
}

/// `text` without the quotes that are around all of it.
fn bare(text: &str) -> String {
    let t = text.trim();
    let inside = t.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    let inside = inside.filter(|i| !i.contains('"'));
    inside.unwrap_or(t).to_owned()
}

/// The number of a thing that may have its name before it: `Pack Cow (33965)`.
fn class(text: &str) -> Option<i64> {
    let t = text.trim();
    let inside = t.strip_suffix(')').and_then(|t| t.rsplit_once('('));
    let n = whole(inside.map_or(t, |(_, n)| n))?;
    u32::try_from(n).ok().map(i64::from)
}

/// The turn that faces a point of the compass.
fn facing(text: &str) -> Option<[f64; 4]> {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    // A turn is from north, and to the left.
    Some(match plain(text).as_str() {
        "n" | "north" => [1.0, 0.0, 0.0, 0.0],
        "w" | "west" => [half, 0.0, 0.0, half],
        "s" | "south" => [0.0, 0.0, 0.0, 1.0],
        "e" | "east" => [half, 0.0, 0.0, -half],
        _ => return None,
    })
}

impl Said {
    /// What `text` says; `range` is the fields of the action's range.
    fn read(text: &str, range: Option<(&'static str, &'static str)>) -> Self {
        let mut out = Self::default();
        for part in cut(text) {
            let named = |sep: char| {
                let (word, v) = part.split_once(sep)?;
                Some((field(word, range)?, v.trim().to_owned()))
            };
            // `Shade 0.5` is written without its colon too.
            let loose = || named(' ').filter(|(_, v)| number(v).is_some());
            if let Some((field, v)) = named(':').or_else(loose) {
                out.named.insert(field, v);
            } else if let Some((stat, v)) = part.split_once('=') {
                out.order.push(stat.trim().to_owned());
                out.order.push(v.trim().to_owned());
            } else {
                out.order.push(part);
            }
        }
        out
    }
}

impl Reads<'_> {
    fn left(&mut self, line: usize, what: &str, why: impl Into<String>) {
        self.remarks.push(Remark::left(line, what, why));
    }

    fn named(&self, of: &str, word: &str) -> Option<&str> {
        let all = self.names.schema.enums.get(of)?;
        let mut all = all.iter().filter(|(n, _)| **n != 0);
        let found = all.find(|(_, name)| name.eq_ignore_ascii_case(word));
        found.map(|(_, name)| name.as_str())
    }

    fn line(&mut self, n: usize, line: &str) {
        let (at, said) = (indent(line), line.trim());
        if said.is_empty() {
            return;
        }
        let (dash, said) = match said.strip_prefix('-') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, said),
        };
        let (word, rest) = said.split_once(':').unwrap_or((said, ""));
        let when = self.named("EmoteCategory", word.trim()).map(str::to_owned);
        match when.filter(|_| !dash) {
            Some(when) => {
                self.open.retain(|o| o.0 < at);
                self.set(n, at, &when, rest.trim());
            }
            None => {
                let ends = |o: &(usize, Under)| match o.1 {
                    Under::Unasked(_) => o.0 >= at,
                    _ => o.0 > at,
                };
                while self.open.last().is_some_and(ends) {
                    self.open.pop();
                }
                match self.open.last().map(|o| o.1) {
                    Some(Under::Set(set)) => self.action((n, at), set, said),
                    Some(Under::Lost(why) | Under::Unasked(why)) => self.lost(why),
                    None => {
                        let why = "not under a line that starts an emote set, such as Use:";
                        self.left(n, said, why);
                    }
                }
            }
        }
    }

    /// One more line goes with the remark at `why`.
    fn lost(&mut self, why: usize) {
        let r = &mut self.remarks[why];
        let first = r.why.split(MORE).next().unwrap_or_default().to_owned();
        let n = r.why.split(MORE).nth(1).and_then(|m| m.split(' ').next());
        let n = n.and_then(|n| n.parse::<usize>().ok()).unwrap_or(0) + 1;
        let lines = if n == 1 { "line" } else { "lines" };
        r.why = format!("{first}{MORE}{n} {lines} under it");
    }

    // ---- when --------------------------------------------------------------------------------------

    fn set(&mut self, line: usize, at: usize, when: &str, rest: &str) {
        let row = match self.open.last().map(|o| o.1) {
            Some(Under::Lost(why) | Under::Unasked(why)) => {
                self.lost(why);
                self.open.push((at, Under::Lost(why)));
                return;
            }
            Some(Under::Set(of)) => self.when(when, rest, Some(of)),
            None => self.when(when, rest, None),
        };
        match row {
            Ok((row, answers)) => {
                self.open.push((at, Under::Set(self.sets.len())));
                let actions = Vec::new();
                self.sets.push(Set {
                    line,
                    row,
                    answers,
                    actions,
                });
            }
            Err(why) => {
                self.open.push((at, Under::Lost(self.remarks.len())));
                self.left(line, when, why);
            }
        }
    }

    /// The fields of a set, and the line of the question of the set at `of` it answers.
    fn when(
        &mut self,
        when: &str,
        rest: &str,
        of: Option<usize>,
    ) -> Result<(Table, Option<usize>), String> {
        let said = Said::read(rest, None);
        let mut row = Table::new();
        row.insert("category".into(), T::String(when.to_owned()));
        row.insert("probability".into(), T::Float(1.0));
        let mut answers = None;
        let about = said.order.join(", ");
        match when {
            "Give" | "Refuse" => {
                let n = class(&about).ok_or("the WCID of the given item is missing")?;
                row.insert("weenie_class_id".into(), T::Integer(n));
            }
            "Vendor" => {
                let v = self.number("emote[].vendor_type", "", &about)?;
                row.insert("vendor_type".into(), T::Integer(v));
            }
            "QuestSuccess"
            | "QuestFailure"
            | "QuestNoFellow"
            | "TestSuccess"
            | "TestFailure"
            | "TestNoQuality"
            | "TestNoFellow"
            | "EventSuccess"
            | "EventFailure"
            | "GotoSet"
            | "NumFellowsSuccess"
            | "NumFellowsFailure"
            | "NumCharacterTitlesSuccess"
            | "NumCharacterTitlesFailure"
                if about.is_empty() =>
            {
                let last = of.and_then(|s| self.sets[s].actions.last());
                let why = "not under a question. Indent it under one, or name the question.";
                let (line, last) = last.ok_or(why)?;
                let asks = last["type"].as_str().is_some_and(asks);
                let name = last.get("message").filter(|_| asks).ok_or(why)?;
                row.insert("quest".into(), name.clone());
                answers = Some(*line);
            }
            "QuestSuccess"
            | "QuestFailure"
            | "QuestNoFellow"
            | "TestSuccess"
            | "TestFailure"
            | "TestNoQuality"
            | "TestNoFellow"
            | "EventSuccess"
            | "EventFailure"
            | "GotoSet"
            | "NumFellowsSuccess"
            | "NumFellowsFailure"
            | "NumCharacterTitlesSuccess"
            | "NumCharacterTitlesFailure"
            | "HearChat"
            | "ReceiveTalkDirect"
            | "ReceiveLocalSignal" => {
                if !about.is_empty() {
                    row.insert("quest".into(), T::String(bare(&about)));
                }
            }
            _ if about.is_empty() => {}
            _ => return Err(format!("unknown value {about}")),
        }
        for (field, v) in &said.named {
            let v = match *field {
                "probability" | "min_health" | "max_health" => {
                    T::Float(share(v).ok_or_else(|| format!("{v} isn't a number or percentage"))?)
                }
                "style" | "substyle" => {
                    T::Integer(self.number(&format!("emote[].{field}"), "", v)?)
                }
                "quest" => T::String(bare(v)),
                "vendor_type" => T::Integer(self.number("emote[].vendor_type", "", v)?),
                f => return Err(format!("emote sets have no field called {f}")),
            };
            row.insert((*field).to_owned(), v);
        }
        Ok((row, answers))
    }

    // ---- what --------------------------------------------------------------------------------------

    fn action(&mut self, (line, at): (usize, usize), set: usize, said: &str) {
        match self.done(said) {
            Ok((mut row, notes)) => {
                let n = self.sets[set].actions.len();
                row.insert("order".into(), T::Integer(n.try_into().unwrap_or(0)));
                let what = row["type"].as_str().unwrap_or_default().to_owned();
                for why in notes {
                    self.remarks.push(Remark::look(line, what.as_str(), why));
                }
                self.sets[set].actions.push((line, row));
            }
            Err(why) => {
                let what = said.split_once(':').map_or(said, |(w, _)| w);
                // What answers it is lost with it.
                self.open.push((at, Under::Unasked(self.remarks.len())));
                self.left(line, what, why);
            }
        }
    }

    /// The action `said` says, and what is to be looked at of it.
    fn done(&mut self, said: &str) -> Result<(Table, Vec<String>), String> {
        let mut row = Table::new();
        row.insert("extent".into(), T::Float(1.0));
        let mut said = said;
        // `Delay: 1, Tell: Hello.`
        let (what, rest) = loop {
            let (word, rest) = said.split_once(':').unwrap_or((said, ""));
            if let Some(what) = self.named("EmoteType", word.trim()) {
                break (what.to_owned(), rest.trim());
            }
            let first = field(word, None).filter(|f| ["delay", "extent"].contains(f));
            let first = first.and_then(|f| Some((f, rest.split_once(',')?)));
            let Some((f, (v, more))) = first else {
                return Err("unknown emote".to_owned());
            };
            let v = number(v).ok_or_else(|| format!("{} isn't a number", v.trim()))?;
            row.insert(f.to_owned(), T::Float(v));
            said = more.trim_start();
        };
        let slots = slots(&what);
        let slots = slots.ok_or("this emote can't be imported. Add it in the list of emotes.")?;
        row.insert("type".into(), T::String(what.clone()));
        let range = slots.iter().find_map(|s| match s {
            Range(a, b) => Some((*a, *b)),
            _ => None,
        });
        let mut notes = Vec::new();
        // What is said has commas and colons of its own.
        let said = match slots.first() {
            Some(Text(f)) => {
                if rest.is_empty() {
                    return Err("the text is missing".to_owned());
                }
                row.insert((*f).to_owned(), T::String(bare(rest)));
                Said::default()
            }
            _ => Said::read(rest, range),
        };
        for (f, v) in &said.named {
            let v = self.value(&what, f, v)?;
            row.insert((*f).to_owned(), v);
        }
        let mut order = said.order.iter().peekable();
        for slot in slots {
            self.slot(&what, *slot, &mut order, &mut row, &mut notes)?;
        }
        if let Some(more) = order.next() {
            return Err(format!("unknown value {more}"));
        }
        Ok((row, notes))
    }

    fn slot<'s>(
        &mut self,
        what: &str,
        slot: Slot,
        order: &mut std::iter::Peekable<impl Iterator<Item = &'s String>>,
        row: &mut Table,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        match slot {
            Text(f) if row.contains_key(f) => {}
            Text(f) => {
                let v = order.next().ok_or("the text is missing")?;
                row.insert(f.to_owned(), T::String(bare(v)));
            }
            Named => {
                if !row.contains_key("message") {
                    let v = order.next().ok_or("the name is missing")?;
                    row.insert("message".into(), T::String(bare(v)));
                }
            }
            Of(f) | May(f) | Share(f) if row.contains_key(f) => {}
            Of(f) => {
                let v = order
                    .next()
                    .ok_or_else(|| format!("the {} is missing", spaced(f)))?;
                row.insert(f.to_owned(), self.value(what, f, v)?);
            }
            May(f) => match order.next_if(|v| self.value(what, f, v).is_ok()) {
                Some(v) => drop(row.insert(f.to_owned(), self.value(what, f, v)?)),
                // Without a number of them it is one of them, as the world's rows are.
                None if f == "stack_size" => {}
                None => notes.push(format!("the {} is missing and stays empty", spaced(f))),
            },
            Share(f) => {
                let v = order.next().ok_or("the percentage is missing")?;
                let v = share(v).ok_or_else(|| format!("{v} isn't a number or percentage"))?;
                row.insert(f.to_owned(), T::Float(v));
            }
            Range(min, max) => self.range(what, (min, max), order, row)?,
            Class => {
                let v = order.next().ok_or("the WCID is missing")?;
                let n =
                    class(v).ok_or_else(|| format!("{v} has no WCID. Enter the WCID instead."))?;
                row.insert("weenie_class_id".into(), T::Integer(n));
            }
            Spell => {
                if !row.contains_key("spell_id") {
                    let v = order.next().ok_or("the spell is missing")?;
                    row.insert("spell_id".into(), T::Integer(self.spell(v)?));
                }
            }
            Place(with_cell) => place(with_cell, order.next(), row)?,
            Facing => {
                if !row.contains_key("angles_w") {
                    turned(order.next(), row)?;
                }
            }
            Asked => self.asked(what, order.next(), row),
        }
        Ok(())
    }

    fn range<'s>(
        &mut self,
        what: &str,
        (min, max): (&str, &str),
        order: &mut std::iter::Peekable<impl Iterator<Item = &'s String>>,
        row: &mut Table,
    ) -> Result<(), String> {
        let solves = matches!(what, "InqQuestSolves" | "InqMyQuestSolves");
        if !row.contains_key(min) && !row.contains_key(max) {
            let is = |v: &&String| share(ends(v).0).is_some();
            let Some(v) = order.next_if(is) else {
                return match what.starts_with("Inq") {
                    true => Err(
                        "the amount is missing. Enter a number such as 5, or a range such as 1-5."
                            .to_owned(),
                    ),
                    false => Ok(()),
                };
            };
            let (a, b) = ends(v);
            let one = |f: &str, v: &str| self.value(what, f, v);
            let a = one(min, a)?;
            row.insert(min.to_owned(), a);
            if let Some(b) = b {
                row.insert(max.to_owned(), one(max, b)?);
            }
        }
        if solves {
            // As the world's rows name them: `CowTipCounter@300`, `CowTipCounter@1-5`.
            let name = row["message"].as_str().unwrap_or_default();
            if !name.contains('@') {
                let name = format!("{name}@{}", between(row, (min, max)));
                row.insert("message".into(), T::String(name));
            }
        }
        Ok(())
    }

    /// Gives a question the name `said`, or one of what it asks that no other has.
    fn asked(&mut self, what: &str, said: Option<&String>, row: &mut Table) {
        if row.contains_key("message") {
            return;
        }
        if let Some(said) = said {
            row.insert("message".into(), T::String(bare(said)));
            return;
        }
        let stat = row.get("stat").and_then(T::as_integer);
        let stat = stat.and_then(|n| self.word(what, "stat", n));
        let class = row.get("weenie_class_id").and_then(T::as_integer);
        let mut name = match (class, stat) {
            (Some(n), _) => format!("OwnsItem-{n}"),
            (None, Some(stat)) => stat,
            (None, None) => what.strip_prefix("Inq").unwrap_or(what).to_owned(),
        };
        if what == "InqYesNo" {
            what.clone_into(&mut name);
        }
        for (min, max) in [("min", "max"), ("min_64", "max_64"), ("min_dbl", "max_dbl")] {
            if row.contains_key(min) || row.contains_key(max) {
                name = format!("{name}_{}", between(row, (min, max)));
            }
        }
        let mut n = 1;
        let mut one = name.clone();
        while !self.asked.insert(one.to_lowercase()) {
            n += 1;
            one = format!("{name}_{n}");
        }
        self.named.push(one.clone());
        row.insert("message".into(), T::String(one));
    }

    // ---- numbers -----------------------------------------------------------------------------------

    /// The value `text` is in the field `f` of the action `what`.
    fn value(&self, what: &str, f: &str, text: &str) -> Result<T, String> {
        let ty = &self.names.schema.rows.as_ref().map_or(&J::Null, |r| {
            &r["weenie"]["lists"]["emote"]["lists"]["action"]["fields"][f]
        });
        let text = text.trim();
        Ok(match ty.as_str() {
            Some("text") => T::String(bare(text)),
            Some("float") => T::Float(share(text).ok_or_else(|| format!("{text} isn't a number"))?),
            None => return Err(format!("emotes have no field called {f}")),
            _ if f == "amount" && what == "SetBoolStat" => match plain(text).as_str() {
                "true" | "1" => T::Integer(1),
                "false" | "0" => T::Integer(0),
                _ => return Err(format!("{text} isn't true or false")),
            },
            _ => T::Integer(self.number(&format!("emote[].action[].{f}"), what, text)?),
        })
    }

    /// The names of the numbers at `path`, for an action of the type `what`.
    fn names_at(&self, path: &str, what: &str) -> Option<&BTreeMap<u32, String>> {
        let schema = self.names.schema;
        let all = schema.meanings.get("weenie")?.as_array()?;
        let mut all = all.iter().filter(|m| m["path"] == path);
        all.find_map(|m| {
            let when = m.get("when").and_then(J::as_array);
            let is = when.is_none_or(|w| {
                w.iter().all(|w| {
                    let of = w["is"].as_array();
                    of.is_some_and(|of| of.iter().any(|i| i == what))
                })
            });
            if !is {
                return None;
            }
            let of = |k: &str| m.get(k).and_then(J::as_str);
            of("enum")
                .and_then(|e| schema.enums.get(e))
                .or_else(|| schema.properties.get(of("property")?))
        })
    }

    /// The name of the number `n` in the field `f` of an action.
    fn word(&self, what: &str, f: &str, n: i64) -> Option<String> {
        let names = self.names_at(&format!("emote[].action[].{f}"), what)?;
        names.get(&u32::try_from(n).ok()?).cloned()
    }

    /// The number `text` is or names at `path`.
    fn number(&self, path: &str, what: &str, text: &str) -> Result<i64, String> {
        if let Some(n) = whole(text) {
            return Ok(n);
        }
        let short = path.rsplit('.').next().unwrap_or(path);
        let wrong = || format!("unknown {} “{text}”", spaced(short));
        // `Motion.Wave`, `PropertyInt.NumDeaths`.
        let word = text.rsplit('.').next().unwrap_or(text);
        let names = self.names_at(path, what).ok_or_else(wrong)?;
        let word = plain(word);
        let mut all = names.iter().filter(|(_, n)| plain(n) == word);
        let found = all.next().filter(|_| !word.is_empty());
        found.map(|(n, _)| i64::from(*n)).ok_or_else(wrong)
    }

    fn spell(&self, text: &str) -> Result<i64, String> {
        if let Some(n) = whole(text) {
            return Ok(n);
        }
        let found = (self.names.spell)(&bare(text));
        found.ok_or_else(|| format!("no single spell is named “{text}”. Enter its ID."))
    }

    /// Tells of questions the server can't tell apart: they have one name, and more than one of them
    /// has answers under it.
    fn same_twice(&mut self) {
        let mut asked: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for s in &self.sets {
            if let (Some(line), Some(name)) = (s.answers, s.row.get("quest")) {
                let when = s.row["category"].as_str().unwrap_or_default();
                let name = name.as_str().unwrap_or_default().to_lowercase();
                asked
                    .entry(format!("{when}\n{name}"))
                    .or_default()
                    .insert(line);
            }
        }
        let mut told = BTreeSet::new();
        for lines in asked.values().filter(|l| l.len() > 1) {
            let first = lines.first().copied().unwrap_or_default();
            for line in lines.iter().skip(1).filter(|l| told.insert(**l)) {
                let why = format!(
                    "the question in line {first} has the same name, so the server can mix up their \
                     answers. Give one a different name, such as Name@2."
                );
                self.remarks.push(Remark::look(*line, "a question", why));
            }
        }
        let empty = self.sets.iter().filter(|s| s.actions.is_empty());
        let empty = empty.map(|s| {
            let when = s.row["category"].as_str().unwrap_or_default();
            Remark::look(s.line, when, "no emotes under it")
        });
        self.remarks.extend(empty);
        self.remarks.sort_by_key(|r| r.line);
    }
}

/// Between why something wasn't read, and how many lines went with it.
const MORE: &str = "; also skips ";

/// A field's name as words.
fn spaced(field: &str) -> String {
    field.trim_end_matches("_64").replace('_', " ")
}

/// The ends of a range as a question's name says them.
fn between(row: &Table, (min, max): (&str, &str)) -> String {
    let of = |f: &str| {
        row.get(f).map(|v| match v {
            T::Float(f) => f.to_string(),
            v => v.to_string(),
        })
    };
    match (of(min), of(max)) {
        (Some(a), Some(b)) => format!("{a}-{b}"),
        (Some(a), None) => a,
        (None, b) => format!("-{}", b.unwrap_or_default()),
    }
}

/// The place `text` says, into `row`.
fn place(with_cell: bool, text: Option<&String>, row: &mut Table) -> Result<(), String> {
    let there = |row: &Table| {
        let all = ["origin_x", "origin_y", "origin_z"];
        all.iter().all(|f| row.contains_key(*f)) && (!with_cell || row.contains_key("obj_cell_id"))
    };
    let Some(text) = text else {
        return match there(row) {
            true => Ok(()),
            false => {
                Err("the location is missing. Write it as 0x12340001 [1 2 3] 1 0 0 0.".to_owned())
            }
        };
    };
    let wrong = || format!("{text} isn't a location. Write it as 0x12340001 [1 2 3] 1 0 0 0.");
    let (before, rest) = text.split_once('[').ok_or_else(wrong)?;
    let (at, turn) = rest.split_once(']').ok_or_else(wrong)?;
    let all = |s: &str| -> Option<Vec<f64>> {
        let of = s.split([' ', ',']).filter(|p| !p.is_empty());
        of.map(|p| p.parse().ok()).collect()
    };
    let (at, turn) = (
        all(at).filter(|a| a.len() == 3).ok_or_else(wrong)?,
        all(turn)
            .filter(|t| [0, 4].contains(&t.len()))
            .ok_or_else(wrong)?,
    );
    match (with_cell, before.trim()) {
        (true, cell) => {
            let cell = whole(cell).ok_or_else(wrong)?;
            row.insert("obj_cell_id".into(), T::Integer(cell));
        }
        (false, "") => {}
        (false, _) => return Err(wrong()),
    }
    for (n, v) in ["x", "y", "z"].iter().zip(at) {
        row.insert(format!("origin_{n}"), T::Float(v));
    }
    for (n, v) in ["w", "x", "y", "z"].iter().zip(turn) {
        row.insert(format!("angles_{n}"), T::Float(v));
    }
    Ok(())
}

/// The turn `text` says, into `row`.
fn turned(text: Option<&String>, row: &mut Table) -> Result<(), String> {
    let text = text.ok_or("the direction is missing. Use West or four numbers.")?;
    let all: Option<Vec<f64>> = text.split_whitespace().map(|p| p.parse().ok()).collect();
    let all = all.and_then(|a| <[f64; 4]>::try_from(a).ok());
    let all = all
        .or_else(|| facing(text))
        .ok_or_else(|| format!("unknown direction {text}. Use West or four numbers."))?;
    for (n, v) in ["w", "x", "y", "z"].iter().zip(all) {
        row.insert(format!("angles_{n}"), T::Float(v));
    }
    Ok(())
}
