//! A weenie as JSON, in the form Lifestoned gave it, which the server tools write too: its
//! properties as lists of `key` and `value`, and the rest of it by the names below.

use std::collections::BTreeMap;

use dereth_pack::records::item_from;
use lyceum_annals::taken::{File, Remark, Taken};
use serde_json::{Map, Value as J};
use toml::{Table, Value as T};

use super::{in_form, short, WEENIE};
use crate::content::Schema;

/// The lists of `key` and `value`, and the map of a row each is.
const LISTS: [(&str, &str); 8] = [
    ("boolStats", "bool"),
    ("intStats", "int"),
    ("int64Stats", "int64"),
    ("floatStats", "float"),
    ("stringStats", "string"),
    ("didStats", "did"),
    ("iidStats", "iid"),
    ("posStats", "position"),
];

/// What the file says of itself, and what it says a second time for those who look through many.
const ITSELF: [&str; 13] = [
    "wcid",
    "weenieType",
    "changelog",
    "userChangeSummary",
    "lastModified",
    "modifiedBy",
    "isDone",
    "weenieClassId",
    "weenieTypeId",
    "name",
    "iconId",
    "itemType",
    "_hashCode",
];

/// The lists of a row the form has no place for.
const UNSAID: [&str; 4] = ["anim_part", "event_filter", "palette", "texture_map"];

/// The numbers of an action, and the fields of a row they are.
const ACTION: [(&str, &str); 25] = [
    ("type", "type"),
    ("delay", "delay"),
    ("extent", "extent"),
    ("motion", "motion"),
    ("msg", "message"),
    ("teststring", "test_string"),
    ("min", "min"),
    ("max", "max"),
    ("min64", "min_64"),
    ("max64", "max_64"),
    ("fmin", "min_dbl"),
    ("fmax", "max_dbl"),
    ("stat", "stat"),
    ("display", "display"),
    ("amount", "amount"),
    ("amount64", "amount_64"),
    ("heroxp64", "hero_xp_64"),
    ("percent", "percent"),
    ("spellid", "spell_id"),
    ("wealth_rating", "wealth_rating"),
    ("treasure_class", "treasure_class"),
    ("treasure_type", "treasure_type"),
    ("pscript", "p_script"),
    ("sound", "sound"),
    ("classID", "weenie_class_id"),
];

const SET: [(&str, &str); 7] = [
    ("category", "category"),
    ("probability", "probability"),
    ("style", "style"),
    ("substyle", "substyle"),
    ("quest", "quest"),
    ("classID", "weenie_class_id"),
    ("vendorType", "vendor_type"),
];

/// A thing that is given, taken, carried or asked for.
const GOODS: [(&str, &str); 6] = [
    ("wcid", "weenie_class_id"),
    ("palette", "palette"),
    ("shade", "shade"),
    ("destination", "destination_type"),
    ("stack_size", "stack_size"),
    ("try_to_bond", "try_to_bond"),
];

const SPAWN: [(&str, &str); 10] = [
    ("type", "weenie_class_id"),
    ("delay", "delay"),
    ("initCreate", "init_create"),
    ("maxNum", "max_create"),
    ("whenCreate", "when_create"),
    ("whereCreate", "where_create"),
    ("probability", "probability"),
    ("ptid", "palette_id"),
    ("shade", "shade"),
    ("stackSize", "stack_size"),
];

const SKILL: [(&str, &str); 6] = [
    ("level_from_pp", "level_from_pp"),
    ("last_used_time", "last_used_time"),
    ("init_level", "init_level"),
    ("pp", "pp"),
    ("resistance_of_last_check", "resistance_at_last_check"),
    ("sac", "sac"),
];

const LEVELS: [(&str, &str); 4] = [
    ("cp_spent", "cp_spent"),
    ("level_from_cp", "level_from_cp"),
    ("init_level", "init_level"),
    ("current", "current_level"),
];

const PAGE: [(&str, &str); 5] = [
    ("authorID", "author_id"),
    ("authorName", "author_name"),
    ("authorAccount", "author_account"),
    ("ignoreAuthor", "ignore_author"),
    ("pageText", "page_text"),
];

/// The nine that have levels, the map each is in, and its name there.
const BODY: [(&str, &str, &str); 9] = [
    ("strength", "attribute", "Strength"),
    ("endurance", "attribute", "Endurance"),
    ("coordination", "attribute", "Coordination"),
    ("quickness", "attribute", "Quickness"),
    ("focus", "attribute", "Focus"),
    ("self", "attribute", "Self"),
    ("health", "vital", "MaxHealth"),
    ("stamina", "vital", "MaxStamina"),
    ("mana", "vital", "MaxMana"),
];

/// The sets of a list that is nothing but emotes, as EmoteScript's own tool writes one, and what
/// there is to tell of it.
pub(super) fn emotes(schema: &Schema, sets: &[J]) -> Result<(Vec<T>, Vec<Remark>), String> {
    if !sets.iter().any(|s| s.get("category").is_some()) {
        return Err("the file contains no weenie".to_owned());
    }
    let mut to = Reads {
        kind: kind(schema)?,
        remarks: Vec::new(),
    };
    let group = Map::from_iter([("value".to_owned(), J::Array(sets.to_vec()))]);
    let said = Map::from_iter([("emoteTable".to_owned(), J::Array(vec![J::Object(group)]))]);
    Ok((to.emotes(&said), to.remarks))
}

/// A weenie's row, as the server describes it.
fn kind(schema: &Schema) -> Result<&J, String> {
    let kind = schema.rows.as_ref().and_then(|r| r.get(WEENIE));
    kind.ok_or_else(|| "the server's tools are too old for this version of Lyceum".to_owned())
}

pub(super) fn read(schema: &Schema, said: &J) -> Result<File, String> {
    let said = said.as_object().ok_or("the file contains no weenie")?;
    let class = said.get("wcid").filter(|w| !w.is_null());
    let class = class.and_then(|w| whole(w).ok());
    let class = class.ok_or("the file contains no weenie: wcid is missing")?;
    let kind = kind(schema)?;
    let mut to = Reads {
        kind,
        remarks: Vec::new(),
    };
    let row = to.weenie(said, class);
    let name = row.get("string").and_then(|s| s.get("Name"));
    let name = name.and_then(T::as_str).unwrap_or_default();
    let mut unsaid: BTreeMap<_, _> = UNSAID.map(|f| (f.to_owned(), None)).into();
    unsaid.insert("class_name".into(), Some(T::String(called(class, name))));
    let form = kind["item"].as_str().unwrap_or_default();
    Ok(File {
        things: vec![Taken {
            kind: WEENIE.to_owned(),
            item: Some(item_from(form, &row)?),
            row: in_form(schema, &row)?,
            whole: true,
            unsaid,
            ..Taken::default()
        }],
        remarks: to.remarks,
    })
}

/// What a class is called in the world's rows: its number and its name.
fn called(class: i64, name: &str) -> String {
    let plain = name.chars().filter(char::is_ascii_alphanumeric);
    let plain: String = plain.map(|c| c.to_ascii_lowercase()).collect();
    let all = format!("ace{class}-{plain}");
    all.trim_end_matches('-').to_owned()
}

/// What `of` says under `key`; nothing where it has no such key.
fn said_in<'j>(of: &'j Map<String, J>, key: &str) -> &'j J {
    of.get(key).unwrap_or(&J::Null)
}

/// A whole number, however it is written.
fn whole(v: &J) -> Result<i64, String> {
    let wrong = || format!("{v} isn't a whole number");
    match v {
        J::Number(n) => {
            #[allow(clippy::cast_possible_truncation)] // it is whole and small enough
            let of = |f: f64| (f.fract() == 0.0 && f.abs() < 9e15).then_some(f as i64);
            n.as_i64()
                .or_else(|| n.as_f64().and_then(of))
                .ok_or_else(wrong)
        }
        J::Bool(b) => Ok(i64::from(*b)),
        J::String(s) => s.trim().parse().map_err(|_| wrong()),
        _ => Err(wrong()),
    }
}

/// `v` as a value of the type `ty` of the server's; `None` where it says nothing.
fn typed(ty: &J, v: &J) -> Result<Option<T>, String> {
    if v.is_null() {
        return Ok(None);
    }
    Ok(Some(match ty.as_str() {
        Some("float") => match v {
            J::Number(n) => T::Float(short(n.as_f64().unwrap_or_default())),
            J::String(s) if s.trim().parse::<f64>().is_ok_and(f64::is_finite) => {
                T::Float(s.trim().parse().unwrap_or_default())
            }
            _ => return Err(format!("{v} isn't a number")),
        },
        Some("text") => match v {
            J::String(s) => T::String(s.clone()),
            _ => return Err(format!("{v} isn't text")),
        },
        Some("bool") => match v {
            J::Bool(b) => T::Boolean(*b),
            v => match whole(v)? {
                0 => T::Boolean(false),
                1 => T::Boolean(true),
                _ => return Err(format!("{v} isn't yes or no")),
            },
        },
        // A number that has a name is given its name later.
        _ => T::Integer(whole(v)?),
    }))
}

/// Whether every number in `v` is 0: a place that writers of such files give what has none.
fn is_nowhere(v: &J) -> bool {
    match v {
        J::Object(o) => o.values().all(is_nowhere),
        J::Null => true,
        v => v.as_f64() == Some(0.0),
    }
}

struct Reads<'a> {
    /// A weenie's row, as the server describes it.
    kind: &'a J,
    remarks: Vec<Remark>,
}

impl Reads<'_> {
    fn left(&mut self, what: impl Into<String>, why: impl Into<String>) {
        self.remarks.push(Remark::left(0, what, why));
    }

    /// The fields `names` gives names, of `from`, each of its type in `fields`; what `from` has
    /// besides them and `others` is told of. `of` is what they are said of.
    fn part(
        &mut self,
        of: &str,
        from: &Map<String, J>,
        names: &[(&str, &str)],
        fields: &J,
        others: &[&str],
    ) -> Table {
        let mut out = Table::new();
        for (key, v) in from {
            if others.contains(&key.as_str()) || key == "_hashCode" || v.is_null() {
                continue;
            }
            let Some((_, field)) = names.iter().find(|(k, _)| k == key) else {
                self.left(format!("{of}, {key}"), "unknown field");
                continue;
            };
            match typed(&fields[*field], v) {
                Ok(Some(v)) => drop(out.insert((*field).to_owned(), v)),
                Ok(None) => {}
                Err(why) => self.left(format!("{of}, {key}"), why),
            }
        }
        out
    }

    /// The entries of the list `key`, those marked as deleted told of and left out.
    fn entries<'j>(&mut self, said: &'j Map<String, J>, key: &str) -> Vec<&'j Map<String, J>> {
        let list = match said.get(key) {
            None | Some(J::Null) => return Vec::new(),
            Some(J::Array(list)) => list,
            Some(_) => {
                self.left(key, "not a list");
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        for (n, e) in list.iter().enumerate() {
            match e.as_object() {
                Some(e) if e.get("deleted") == Some(&J::Bool(true)) => {
                    self.left(format!("{key} {}", n + 1), "marked as deleted");
                }
                Some(e) => out.push(e),
                None => self.left(format!("{key} {}", n + 1), "not a valid entry"),
            }
        }
        out
    }

    fn weenie(&mut self, said: &Map<String, J>, class: i64) -> Table {
        let kind = self.kind;
        let mut row = Table::new();
        row.insert("class".into(), T::Integer(class));
        match said.get("weenieType").map(whole) {
            Some(Ok(n)) => drop(row.insert("type".into(), T::Integer(n))),
            _ => self.left("weenieType", "the weenie type is missing"),
        }
        for (key, map) in LISTS {
            let mut out = Table::new();
            for e in self.entries(said, key) {
                let (k, v) = (said_in(e, "key"), said_in(e, "value"));
                let Ok(k) = whole(k) else {
                    self.left(key, "an entry has no key");
                    continue;
                };
                let value = if map == "position" {
                    self.place(&format!("{key} {k}"), v)
                } else {
                    let ty = &kind["maps"][map]["value"];
                    typed(ty, v).unwrap_or_else(|why| {
                        self.left(format!("{key} {k}"), why);
                        None
                    })
                };
                if let Some(v) = value {
                    if out.insert(k.to_string(), v).is_some() {
                        let why = "given twice. The last one is used.";
                        let what = format!("{key} {k}");
                        self.remarks.push(Remark::look(0, what, why));
                    }
                }
            }
            put(&mut row, map, out);
        }
        Self::name(&mut row);
        self.levels(said, &mut row);
        self.parts(said, &mut row);
        self.lists(said, &mut row);
        let known = [
            "attributes",
            "body",
            "createList",
            "emoteTable",
            "skills",
            "spellbook",
            "generatorTable",
            "pageDataList",
        ];
        for (key, v) in said {
            let k = key.as_str();
            let is = known.contains(&k) || ITSELF.contains(&k);
            if !is && !LISTS.iter().any(|l| l.0 == k) && !v.is_null() {
                self.left(k, "unknown field");
            }
        }
        row
    }

    /// Its name by the name of that property: what its class is called after.
    fn name(row: &mut Table) {
        if let Some(T::Table(s)) = row.get_mut("string") {
            if let Some(name) = s.remove("1") {
                s.insert("Name".into(), name);
            }
        }
    }

    /// A place of `cell`, `at` and `rotation`.
    fn place(&mut self, of: &str, v: &J) -> Option<T> {
        let Some(o) = v.as_object() else {
            self.left(of, "it is no place");
            return None;
        };
        let numbers = |part: &str, names: &[&str]| -> Option<T> {
            let from = o.get("frame")?.get(part)?;
            let one = |n: &&str| Some(T::Float(short(from.get(*n)?.as_f64()?)));
            names
                .iter()
                .map(one)
                .collect::<Option<Vec<T>>>()
                .map(T::Array)
        };
        let cell = o.get("objcell_id").and_then(|c| whole(c).ok());
        let at = numbers("origin", &["x", "y", "z"]);
        let rotation = numbers("angles", &["w", "x", "y", "z"]);
        let (Some(cell), Some(at), Some(rotation)) = (cell, at, rotation) else {
            self.left(of, "the location is incomplete");
            return None;
        };
        let mut out = Table::new();
        out.insert("cell".into(), T::Integer(cell));
        out.insert("at".into(), at);
        out.insert("rotation".into(), rotation);
        Some(T::Table(out))
    }

    /// The numbers of the frame `frame`, and of its cell, put into `out` where `fields` has them.
    fn frame(&mut self, of: &str, (frame, cell): (&J, Option<&J>), fields: &J, out: &mut Table) {
        let mut one = |field: String, v: &J| {
            if fields.get(&field).is_none() {
                return;
            }
            match typed(&fields[&field], v) {
                Ok(Some(v)) => drop(out.insert(field, v)),
                Ok(None) => {}
                Err(why) => self.remarks.push(Remark::left(0, of, why)),
            }
        };
        if let Some(cell) = cell {
            one("obj_cell_id".into(), cell);
        }
        for (part, field, names) in [("origin", "origin", "xyz"), ("angles", "angles", "wxyz")] {
            for n in names.chars() {
                let v = frame.get(part).and_then(|p| p.get(n.to_string()));
                one(format!("{field}_{n}"), v.unwrap_or(&J::Null));
            }
        }
    }

    fn levels(&mut self, said: &Map<String, J>, row: &mut Table) {
        let Some(all) = said.get("attributes").and_then(J::as_object) else {
            return;
        };
        let kind = self.kind;
        for (key, v) in all {
            let Some((_, map, name)) = BODY.iter().find(|b| b.0 == key) else {
                if key != "_hashCode" && !v.is_null() {
                    let what = format!("attributes, {key}");
                    self.left(what, "unknown field");
                }
                continue;
            };
            let Some(v) = v.as_object() else { continue };
            let fields = &kind["maps"][*map]["value"]["fields"];
            let out = self.part(key, v, &LEVELS, fields, &[]);
            let into = row
                .entry(*map)
                .or_insert_with(|| T::Table(Table::new()))
                .as_table_mut();
            if let Some(into) = into {
                into.insert((*name).to_owned(), T::Table(out));
            }
        }
    }

    /// Its skills, its spells and the parts of its body.
    fn parts(&mut self, said: &Map<String, J>, row: &mut Table) {
        let kind = self.kind;
        let (mut skills, mut spells, mut body) = (Table::new(), Table::new(), Table::new());
        for e in self.entries(said, "skills") {
            let (Ok(k), Some(v)) = (whole(said_in(e, "key")), said_in(e, "value").as_object())
            else {
                self.left("skills", "an entry has no key or no value");
                continue;
            };
            let fields = &kind["maps"]["skill"]["value"]["fields"];
            let of = self.part(&format!("skill {k}"), v, &SKILL, fields, &[]);
            skills.insert(k.to_string(), T::Table(of));
        }
        for e in self.entries(said, "spellbook") {
            let chance = e.get("value").map(|v| &v["casting_likelihood"]);
            let chance = chance.map(|c| typed(&J::from("float"), c));
            let (Ok(k), Some(Ok(Some(chance)))) = (whole(said_in(e, "key")), chance) else {
                self.left("spellbook", "an entry has no key or no probability");
                continue;
            };
            spells.insert(k.to_string(), chance);
        }
        let table = said.get("body").and_then(J::as_object);
        for e in table.map_or_else(Vec::new, |b| self.entries(b, "body_part_table")) {
            let (Ok(k), Some(v)) = (whole(said_in(e, "key")), said_in(e, "value").as_object())
            else {
                self.left("body", "a body part has no key or no value");
                continue;
            };
            let of = format!("body part {k}");
            let fields = &kind["maps"]["body_part"]["value"]["fields"];
            let own = [("dtype", "d_type"), ("dval", "d_val"), ("dvar", "d_var")];
            let own = [&own[..], &[("bh", "bh")]].concat();
            let mut out = self.part(&of, v, &own, fields, &["acache", "bpsd"]);
            for inner in ["acache", "bpsd"] {
                let Some(o) = v.get(inner).and_then(J::as_object) else {
                    continue;
                };
                let low = |k: &String| (k.clone(), k.to_ascii_lowercase());
                let names: Vec<(String, String)> = o.keys().map(low).collect();
                let names: Vec<(&str, &str)> = names
                    .iter()
                    .filter(|(_, f)| fields.get(f).is_some())
                    .map(|(k, f)| (k.as_str(), f.as_str()))
                    .collect();
                out.extend(self.part(&of, o, &names, fields, &[]));
            }
            body.insert(k.to_string(), T::Table(out));
        }
        put(row, "skill", skills);
        put(row, "spell_book", spells);
        put(row, "body_part", body);
    }

    /// What it carries, says, makes, and has written in it.
    fn lists(&mut self, said: &Map<String, J>, row: &mut Table) {
        let kind = self.kind;
        let list = |name: &str| &kind["lists"][name]["fields"];
        let mut goods = Vec::new();
        for (n, e) in self.entries(said, "createList").into_iter().enumerate() {
            let of = format!("createList {}", n + 1);
            let e = self.part(&of, e, &GOODS, list("create_list"), &[]);
            goods.push(T::Table(e));
        }
        let mut spawns = Vec::new();
        let others = ["frame", "objcell_id", "slot", "deleted"];
        for (n, e) in self.entries(said, "generatorTable").into_iter().enumerate() {
            let of = format!("generatorTable {}", n + 1);
            let mut out = self.part(&of, e, &SPAWN, list("generator"), &others);
            if out.contains_key("weenie_class_id") {
                let frame = (said_in(e, "frame"), e.get("objcell_id"));
                self.frame(&of, frame, list("generator"), &mut out);
                spawns.push(T::Table(out));
            } else {
                self.left(of, "the WCID is missing");
            }
        }
        if let Some(book) = said.get("pageDataList").and_then(J::as_object) {
            let mut pages = Vec::new();
            for (n, p) in self.entries(book, "pages").into_iter().enumerate() {
                let of = format!("page {}", n + 1);
                let mut p = self.part(&of, p, &PAGE, list("book_page"), &[]);
                p.insert("page_id".into(), T::Integer(i64::try_from(n).unwrap_or(0)));
                pages.push(T::Table(p));
            }
            let names = [
                ("maxNumPages", "max_num_pages"),
                ("maxNumCharsPerPage", "max_num_chars_per_page"),
            ];
            let fields = &kind["tables"]["book"];
            let fields = fields.get("fields").unwrap_or(fields);
            let of = self.part("pageDataList", book, &names, fields, &["pages"]);
            row.insert("book".into(), T::Table(of));
            put_list(row, "book_page", pages);
        }
        put_list(row, "create_list", goods);
        put_list(row, "generator", spawns);
        let emotes = self.emotes(said);
        put_list(row, "emote", emotes);
    }

    /// Tells of an action about a thing that doesn't say which: many of the files that are shared
    /// have lost it.
    fn nothing(&mut self, of: &str, action: &Table) {
        let what = match action.get("type").and_then(T::as_integer) {
            Some(3) => "Give",
            Some(74) => "TakeItems",
            Some(76) => "InqOwnsItems",
            _ => return,
        };
        if !action.contains_key("weenie_class_id") {
            let why = "the file doesn't name the item. Choose it in the emotes.";
            let what = format!("{of}, {what}");
            self.remarks.push(Remark::look(0, what, why));
        }
    }

    fn emotes(&mut self, said: &Map<String, J>) -> Vec<T> {
        let list = &self.kind["lists"]["emote"];
        let actions = &list["lists"]["action"]["fields"];
        let mut out = Vec::new();
        for group in self.entries(said, "emoteTable") {
            for set in self.entries(group, "value") {
                let of = format!("emote set {}", out.len() + 1);
                let mut row = self.part(&of, set, &SET, &list["fields"], &["emotes"]);
                if !row.contains_key("category") {
                    match whole(group.get("key").unwrap_or(&J::Null)) {
                        Ok(n) => drop(row.insert("category".into(), T::Integer(n))),
                        Err(_) => {
                            self.left(of, "the category is missing");
                            continue;
                        }
                    }
                }
                row.entry("probability").or_insert(T::Float(1.0));
                let mut all = Vec::new();
                for (n, a) in self.entries(set, "emotes").into_iter().enumerate() {
                    let of = format!("{of}, action {}", n + 1);
                    let others = ["cprof", "mPosition", "frame"];
                    let mut one = self.part(&of, a, &ACTION, actions, &others);
                    if !one.contains_key("type") {
                        self.left(of, "the emote type is missing");
                        continue;
                    }
                    if let Some(goods) = a.get("cprof").and_then(J::as_object) {
                        one.extend(self.part(&of, goods, &GOODS, actions, &[]));
                    }
                    if let Some(place) = a.get("mPosition").filter(|p| !is_nowhere(p)) {
                        let frame = (&place["frame"], place.get("objcell_id"));
                        self.frame(&of, frame, actions, &mut one);
                    }
                    if let Some(frame) = a.get("frame").filter(|f| !is_nowhere(f)) {
                        self.frame(&of, (frame, None), actions, &mut one);
                    }
                    one.entry("extent").or_insert(T::Float(1.0));
                    self.nothing(&of, &one);
                    one.insert(
                        "order".into(),
                        T::Integer(all.len().try_into().unwrap_or(0)),
                    );
                    all.push(T::Table(one));
                }
                put_list(&mut row, "action", all);
                out.push(T::Table(row));
            }
        }
        out
    }
}

fn put(row: &mut Table, name: &str, of: Table) {
    if !of.is_empty() {
        row.insert(name.to_owned(), T::Table(of));
    }
}

fn put_list(row: &mut Table, name: &str, of: Vec<T>) {
    if !of.is_empty() {
        row.insert(name.to_owned(), T::Array(of));
    }
}
