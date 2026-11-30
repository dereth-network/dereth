//! Rows written as the world database writes them: data ids in hexadecimal, places in meters,
//! provenance as an inline table, one `[[kind]]` table a row.

use toml_edit::{Array, InlineTable, Item, Table, Value};
use yalain_world_db::rows::{
    At, Camp, Clearing, Gate, Landing, Object, ObjectKind, Place, Prov, Route, StrRef,
};

fn parse(text: &str) -> Value {
    text.parse::<Value>()
        .unwrap_or_else(|_| Value::from(text.to_string()))
}

/// A data id, as `0x47002224`.
#[must_use]
pub fn hex(v: u32) -> Value {
    parse(&format!("0x{v:08X}"))
}

/// A world id, as `0x4077B70000000001`.
#[must_use]
pub fn hex64(v: u64) -> Value {
    parse(&format!("0x{v:016X}"))
}

/// A number of meters or degrees, to four places, without trailing zeros.
#[must_use]
pub fn number_text(v: f32) -> String {
    let mut s = format!("{:.4}", f64::from(v));
    while s.ends_with('0') && !s.ends_with(".0") {
        s.pop();
    }
    if s == "-0.0" {
        s = "0.0".into();
    }
    s
}

/// A number, as [`number_text`] writes it.
#[must_use]
pub fn number(v: f32) -> Value {
    parse(&number_text(v))
}

/// A point `[x, y, z]`, z `"ground"` where it is the land's height.
#[must_use]
pub fn point(at: At) -> Value {
    let z = at.z.map_or_else(|| "\"ground\"".to_string(), number_text);
    parse(&format!(
        "[{}, {}, {z}]",
        number_text(at.x),
        number_text(at.y)
    ))
}

fn quat(q: [f32; 4]) -> Value {
    parse(&format!(
        "[{}, {}, {}, {}]",
        number_text(q[0]),
        number_text(q[1]),
        number_text(q[2]),
        number_text(q[3])
    ))
}

fn strref(r: StrRef) -> Value {
    parse(&format!(
        "{{ table = 0x{:08X}, string = 0x{:08X} }}",
        r.table, r.string
    ))
}

fn ids(v: &[u32]) -> Value {
    let mut a = Array::new();
    for id in v {
        a.push(hex(*id));
    }
    Value::Array(a)
}

/// A provenance as an inline table.
#[must_use]
pub fn prov(p: &Prov) -> Value {
    let mut t = InlineTable::new();
    t.insert("from", Value::from(p.source.word()));
    if let Some(e) = &p.evidence {
        t.insert("evidence", Value::from(e.as_str()));
    }
    if let Some(r) = &p.reference {
        t.insert("ref", Value::from(r.as_str()));
    }
    if let Some(c) = p.confidence {
        t.insert("confidence", Value::from(c.word()));
    }
    if !p.sample.is_empty() {
        let mut s = InlineTable::new();
        for (k, n) in &p.sample {
            s.insert(k, Value::from(i64::from(*n)));
        }
        t.insert("sample", Value::InlineTable(s));
    }
    if let Some(r) = p.record {
        t.insert("record", hex(r));
    }
    if let Some(r) = &p.rule {
        t.insert("rule", Value::from(r.as_str()));
    }
    if let Some(b) = &p.by {
        t.insert("by", Value::from(b.as_str()));
    }
    if let Some(n) = &p.note {
        t.insert("note", Value::from(n.as_str()));
    }
    if !p.fields.is_empty() {
        let mut f = InlineTable::new();
        for (k, v) in &p.fields {
            f.insert(k, prov(v));
        }
        t.insert("fields", Value::InlineTable(f));
    }
    Value::InlineTable(t)
}

fn put(t: &mut Table, key: &str, v: Value) {
    t.insert(key, Item::Value(v));
}

/// A reference to a row of another pack: `pack:key`, unless it names a pack already.
#[must_use]
pub fn qualified(reference: &str, pack: &str) -> String {
    if reference.contains(':') {
        reference.to_string()
    } else {
        format!("{pack}:{reference}")
    }
}

/// `[[object]]`; `to` as given (qualify it first when the row moves to another pack).
#[must_use]
pub fn object(o: &Object, to: Option<&str>, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(o.key.as_str()));
    put(
        &mut t,
        "kind",
        Value::from(match o.kind {
            ObjectKind::Npc => "npc",
            ObjectKind::Static => "static",
        }),
    );
    if let Some(id) = o.id {
        put(&mut t, "id", hex64(id));
    }
    put(&mut t, "template", hex(o.template));
    if let Some(c) = o.cell {
        put(&mut t, "cell", hex(c));
    }
    put(&mut t, "at", point(o.at));
    if let Some(q) = o.rotation {
        put(&mut t, "rotation", quat(q));
    } else if let Some(h) = o.heading {
        put(&mut t, "heading", number(h));
    }
    if let Some(s) = o.scale {
        put(&mut t, "scale", number(s));
    }
    if let Some(n) = o.name {
        put(&mut t, "name", strref(n));
    }
    if let Some(n) = &o.name_text {
        put(&mut t, "name_text", Value::from(n.as_str()));
    }
    if let Some(to) = to {
        put(&mut t, "to", Value::from(to));
    }
    if !o.landings.is_empty() {
        put(&mut t, "landings", landings(&o.landings));
    }
    if let Some(scene) = o.scene {
        put(&mut t, "scene", hex(scene));
    }
    if o.locked {
        put(&mut t, "locked", Value::from(true));
    }
    if let Some(k) = o.lock {
        put(&mut t, "lock", hex(k));
    }
    if let Some(r) = &o.route {
        put(&mut t, "route", Value::from(r.as_str()));
        if o.route_start != 0 {
            put(&mut t, "route_start", Value::from(i64::from(o.route_start)));
        }
        if o.route_backward {
            put(&mut t, "route_direction", Value::from("backward"));
        }
    }
    if let Some((quest, gate)) = o.requires {
        let mut g = InlineTable::new();
        g.insert("quest", hex(quest));
        match gate {
            Gate::Done => g.insert("done", Value::from(true)),
            Gate::UnderWay => g.insert("underway", Value::from(true)),
            Gate::Phase(n) => g.insert("phase", Value::from(i64::from(n))),
            Gate::Had => g.insert("had", Value::from(true)),
        };
        put(&mut t, "requires", Value::InlineTable(g));
    }
    if let Some(level) = o.min_level {
        put(&mut t, "min_level", Value::from(i64::from(level)));
    }
    if o.hero {
        put(&mut t, "hero", Value::from(true));
    }
    if let Some(kingdom) = o.kingdom {
        put(&mut t, "kingdom", Value::from(i64::from(kingdom)));
    }
    if o.recall {
        put(&mut t, "recall", Value::from(true));
    }
    if o.summon {
        put(&mut t, "summon", Value::from(true));
    }
    if let Some(e) = &o.event {
        put(&mut t, "event", Value::from(e.as_str()));
    }
    put(&mut t, "prov", prov(p));
    t
}

fn landings(ls: &[Landing]) -> Value {
    let mut a = Array::new();
    for l in ls {
        let mut t = InlineTable::new();
        t.insert("cell", hex(l.cell));
        t.insert("at", point(l.at));
        if let Some(h) = l.heading {
            t.insert("heading", number(h));
        }
        if let Some(s) = l.seen {
            t.insert("seen", Value::from(i64::from(s)));
        }
        a.push(Value::InlineTable(t));
    }
    Value::Array(a)
}

/// A camp's `spots`: each one's cell and point.
#[must_use]
pub fn spots(spots: &[(u32, At)]) -> Value {
    let mut a = Array::new();
    for (cell, at) in spots {
        let mut s = InlineTable::new();
        s.insert("cell", hex(*cell));
        s.insert("at", point(*at));
        a.push(Value::InlineTable(s));
    }
    Value::Array(a)
}

/// `[[camp]]`; `parent` as given.
#[must_use]
pub fn camp(c: &Camp, parent: Option<&str>, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(c.key.as_str()));
    if let Some(cell) = c.cell {
        put(&mut t, "cell", hex(cell));
    }
    put(&mut t, "at", point(c.at));
    put(&mut t, "radius", number(c.radius));
    if !c.spots.is_empty() {
        put(&mut t, "spots", spots(&c.spots));
    }
    put(&mut t, "population", Value::from(i64::from(c.population)));
    #[allow(clippy::cast_possible_truncation)]
    put(&mut t, "regen", number(c.regen as f32));
    let mut a = Array::new();
    for (tpl, w) in &c.spawns {
        let mut s = InlineTable::new();
        s.insert("template", hex(*tpl));
        s.insert("weight", Value::from(i64::from(*w)));
        a.push(Value::InlineTable(s));
    }
    put(&mut t, "spawns", Value::Array(a));
    if let Some(v) = c.profile {
        put(&mut t, "profile", parse(&format!("0x{v:X}")));
    }
    if let Some(n) = &c.profile_name {
        put(&mut t, "profile_name", Value::from(n.as_str()));
    }
    if let Some(parent) = parent {
        put(&mut t, "parent", Value::from(parent));
    }
    let m = &c.moves;
    if let Some(k) = m.kind {
        put(&mut t, "movement", Value::from(k.word()));
    }
    if let Some(w) = m.wanders {
        put(&mut t, "wanders", Value::from(w));
    }
    for (name, v) in [
        ("wander_range", m.wander_range),
        ("wander_chance", m.wander_chance),
        ("homesick", m.homesick),
        ("perception", m.perception),
    ] {
        if let Some(v) = v {
            put(&mut t, name, number(v));
        }
    }
    if let Some(d) = m.uses_doors {
        put(&mut t, "uses_doors", Value::from(d));
    }
    if let Some(r) = &c.route {
        put(&mut t, "route", Value::from(r.as_str()));
        if c.route_start != 0 {
            put(&mut t, "route_start", Value::from(i64::from(c.route_start)));
        }
        if c.route_backward {
            put(&mut t, "route_direction", Value::from("backward"));
        }
    }
    if let Some(n) = c.name {
        put(&mut t, "name", strref(n));
    }
    if let Some(e) = &c.event {
        put(&mut t, "event", Value::from(e.as_str()));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[route]]`.
#[must_use]
pub fn route(r: &Route, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(r.key.as_str()));
    let mut a = Array::new();
    for w in &r.waypoints {
        let mut s = InlineTable::new();
        s.insert("cell", hex(w.cell));
        s.insert("at", point(w.at));
        if let Some(rest) = w.rest {
            #[allow(clippy::cast_possible_truncation)]
            s.insert("rest", number(rest as f32));
        }
        a.push(Value::InlineTable(s));
    }
    put(&mut t, "waypoints", Value::Array(a));
    put(&mut t, "shape", Value::from(r.shape.word()));
    put(&mut t, "gait", Value::from(r.gait.word()));
    if let Some(v) = r.speed {
        put(&mut t, "speed", number(v));
    }
    if r.rest > 0.0 {
        #[allow(clippy::cast_possible_truncation)]
        put(&mut t, "rest", number(r.rest as f32));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[clearing]]`.
#[must_use]
pub fn clearing(c: &Clearing, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(c.key.as_str()));
    put(&mut t, "at", point(At { z: None, ..c.at }));
    if let Some(r) = c.radius {
        put(&mut t, "radius", number(r));
    }
    if let Some([x, y]) = c.size {
        let mut a = Array::new();
        a.push(number(x));
        a.push(number(y));
        put(&mut t, "size", Value::Array(a));
    }
    if let Some(h) = c.heading {
        put(&mut t, "heading", number(h));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[keeper]]`.
#[must_use]
pub fn keeper(k: &yalain_world_db::rows::Keeper, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "template", hex(k.template));
    if let Some(s) = k.store {
        put(&mut t, "store", hex(s));
    }
    if let Some(s) = &k.shop {
        put(&mut t, "shop", Value::from(s.as_str()));
    }
    if let Some(g) = k.greeting {
        put(&mut t, "greeting", strref(g));
    }
    if let Some(g) = &k.greeting_text {
        put(&mut t, "greeting_text", Value::from(g.as_str()));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[store]]`.
#[must_use]
pub fn store(s: &yalain_world_db::rows::Store, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(s.key.as_str()));
    put(&mut t, "from", hex(s.from));
    put(&mut t, "name_text", Value::from(s.name_text.as_str()));
    if let Some(d) = &s.description_text {
        put(&mut t, "description_text", Value::from(d.as_str()));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[pet]]`.
#[must_use]
pub fn pet(r: &yalain_world_db::rows::Pet, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "effect", hex(r.effect));
    put(&mut t, "template", hex(r.template));
    put(&mut t, "flags", Value::from(i64::from(r.flags)));
    if r.stays {
        put(&mut t, "stays", Value::from(true));
    }
    if r.count != 1 {
        put(&mut t, "count", Value::from(i64::from(r.count)));
    }
    if !r.health.is_empty() {
        let mut a = Array::new();
        for (level, health) in &r.health {
            let mut i = toml_edit::InlineTable::new();
            i.insert("level", Value::from(i64::from(*level)));
            i.insert("health", Value::from(i64::from(*health)));
            a.push(Value::InlineTable(i));
        }
        put(&mut t, "health", Value::Array(a));
    }
    if !r.armor.is_empty() {
        let mut a = Array::new();
        for (level, armor) in &r.armor {
            let mut i = toml_edit::InlineTable::new();
            i.insert("level", Value::from(i64::from(*level)));
            i.insert("armor", Value::from(i64::from(*armor)));
            a.push(Value::InlineTable(i));
        }
        put(&mut t, "armor", Value::Array(a));
    }
    for (name, v) in [
        ("per_level_squared", r.per_level_squared),
        ("variance", r.variance),
        ("lands", r.lands),
        ("area", r.area),
        ("corpse_after", r.corpse_after),
        ("vigor_per_second", r.vigor_per_second),
    ] {
        if let Some(v) = v {
            put(&mut t, name, number(v));
        }
    }
    if let Some(v) = r.swing {
        put(&mut t, "swing", Value::from(i64::from(v)));
    }
    if let Some(v) = r.death_attack {
        put(&mut t, "death_attack", Value::from(i64::from(v)));
    }
    if let Some(v) = r.vigor_per_level {
        put(&mut t, "vigor_per_level", Value::from(i64::from(v)));
    }
    for (name, on) in [
        ("taunts", r.taunts),
        ("ends_on_strike", r.ends_on_strike),
        ("outdoors_only", r.outdoors_only),
        ("no_corpse", r.no_corpse),
    ] {
        if on {
            put(&mut t, name, Value::from(true));
        }
    }
    if !r.attacks.is_empty() {
        let mut a = Array::new();
        for (skill, weight) in &r.attacks {
            let mut i = toml_edit::InlineTable::new();
            i.insert("skill", Value::from(i64::from(*skill)));
            i.insert("weight", Value::from(i64::from(*weight)));
            a.push(Value::InlineTable(i));
        }
        put(&mut t, "attacks", Value::Array(a));
    }
    if let Some(v) = r.tends {
        let mut i = toml_edit::InlineTable::new();
        i.insert(
            "whom",
            Value::from(if v.pets { "owners-pets" } else { "owner" }),
        );
        i.insert("effect", hex(v.effect));
        i.insert("every", number(v.every));
        i.insert("below", number(v.below));
        put(&mut t, "tends", Value::InlineTable(i));
    }
    if let Some(v) = r.hire {
        let mut i = toml_edit::InlineTable::new();
        i.insert("class", hex(v.class));
        i.insert("seconds", number(v.seconds));
        i.insert("level", number(v.level));
        put(&mut t, "hire", Value::InlineTable(i));
    }
    if !r.item_effects.is_empty() {
        let a: Array = r
            .item_effects
            .iter()
            .map(|e| Value::from(e.as_str()))
            .collect();
        put(&mut t, "item_effects", Value::Array(a));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// `[[pet_limit]]`.
#[must_use]
pub fn pet_limit(r: &yalain_world_db::rows::PetLimit, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "skill", Value::from(i64::from(r.skill)));
    let mut a = Array::new();
    for (most, classes) in &r.limits {
        let mut i = toml_edit::InlineTable::new();
        i.insert("most", Value::from(i64::from(*most)));
        i.insert("classes", hex(*classes));
        a.push(Value::InlineTable(i));
    }
    put(&mut t, "limits", Value::Array(a));
    put(&mut t, "prov", prov(p));
    t
}

/// `[[place]]`.
#[must_use]
pub fn place(pl: &Place, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "key", Value::from(pl.key.as_str()));
    if let Some(c) = pl.cell {
        put(&mut t, "cell", hex(c));
    }
    put(&mut t, "at", point(pl.at));
    if let Some(q) = pl.rotation {
        put(&mut t, "rotation", quat(q));
    } else if let Some(h) = pl.heading {
        put(&mut t, "heading", number(h));
    }
    if !pl.named_by.is_empty() {
        put(&mut t, "named_by", ids(&pl.named_by));
    }
    if let Some(d) = &pl.destination {
        put(&mut t, "destination", Value::from(d.as_str()));
    }
    if let Some(r) = &pl.row {
        put(&mut t, "row", Value::from(r.as_str()));
    }
    if let Some(h) = pl.holds {
        put(&mut t, "holds", hex(h));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// A number of seconds or a share, as TOML writes a float: as read, nothing lost.
fn float(v: f64) -> Value {
    Value::from(v)
}

/// A number held to a float's precision, written as short as reads back the same.
fn single(v: f32) -> Value {
    parse(&format!("{v:?}"))
}

fn int(v: impl Into<i64>) -> Value {
    Value::from(v.into())
}

fn numbers(v: &[u32]) -> Value {
    Value::Array(v.iter().map(|n| int(*n)).collect())
}

fn inline<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    let mut t = InlineTable::new();
    for (k, v) in pairs {
        t.insert(k, v);
    }
    Value::InlineTable(t)
}

/// `[[quest]]`.
#[must_use]
pub fn quest(q: &yalain_world_db::rows::Quest, p: &Prov) -> Table {
    let mut t = Table::new();
    put(&mut t, "id", hex(q.id));
    if let Some(n) = &q.id_name {
        put(&mut t, "id_name", Value::from(n.as_str()));
    }
    if let Some(s) = q.state {
        put(&mut t, "state", hex(s));
    }
    if let Some(v) = q.challenge {
        put(&mut t, "challenge", int(v));
    }
    for (name, v) in [
        ("duration", q.duration),
        ("retry", q.retry),
        ("cancel_wait", q.cancel_wait),
        ("xp_share", q.xp_share),
    ] {
        if let Some(v) = v {
            put(&mut t, name, float(v));
        }
    }
    if let Some(v) = q.timed_phase {
        put(&mut t, "timed_phase", int(v));
    }
    for (name, v) in [
        ("xp", q.xp),
        ("xp_least", q.xp_least),
        ("xp_most", q.xp_most),
    ] {
        if let Some(v) = v {
            put(&mut t, name, int(i64::try_from(v).unwrap_or(i64::MAX)));
        }
    }
    for (name, v) in [
        ("xp_share_level", q.xp_share_level),
        ("min_level", q.min_level),
    ] {
        if let Some(v) = v {
            put(&mut t, name, int(v));
        }
    }
    if let Some(v) = q.qp {
        put(&mut t, "qp", int(v));
    }
    for (name, v) in [
        ("xp_whole", q.xp_whole),
        ("cancellable", q.cancellable),
        ("visible", q.visible),
        ("fails_on_death", q.fails_on_death),
        ("fails_on_logout", q.fails_on_logout),
        ("fails_on_teleport", q.fails_on_teleport),
        ("once", q.once),
        ("fellows", q.fellows),
    ] {
        if let Some(v) = v {
            put(&mut t, name, Value::from(v));
        }
    }
    for (name, on) in [
        ("duration_by_calendar", q.duration_by_calendar),
        ("ends_as_given", q.ends_as_given),
    ] {
        if on {
            put(&mut t, name, Value::from(true));
        }
    }
    if let Some(c) = q.companion_of {
        put(&mut t, "companion_of", hex(c));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// A step's trigger, as `{ use = T }` and the rest.
#[must_use]
pub fn trigger(tr: &yalain_world_db::rows::Trigger) -> Value {
    use yalain_world_db::rows::Trigger as T;
    match tr {
        T::Use(x) => inline([("use", hex(*x))]),
        T::UseOn(x, on) => inline([("use", hex(*x)), ("on", hex(*on))]),
        T::Give(x, to) => inline([("give", hex(*x)), ("to", hex(*to))]),
        T::GiveClass(c, to) => inline([("give_class", int(*c)), ("to", hex(*to))]),
        T::Arrive(x) => inline([("arrive", hex(*x))]),
        T::ArriveFrom(x, from) => inline([("arrive", hex(*x)), ("from", hex64(*from))]),
        T::Take(x) => inline([("take", hex(*x))]),
        T::Kill(x) => inline([("kill", hex(*x))]),
        T::KillIn(x, camp) => inline([("kill", hex(*x)), ("camp", Value::from(camp.as_str()))]),
        T::KillNear(x, m) => inline([("kill", hex(*x)), ("within", int(*m))]),
        T::HurtNear(x, m) => inline([("hurt", hex(*x)), ("within", int(*m))]),
        T::Done(q) => inline([("done", hex(*q))]),
        T::Given(q) => inline([("given", hex(*q))]),
    }
}

/// A step's `requires`: the quests it needs, then its events, tallies, kingdom, acts, crafts,
/// untraining, hero, orders of uses and camps fought; nothing when it requires nothing.
fn requires(s: &yalain_world_db::rows::Step) -> Option<Value> {
    use yalain_content::item_rows::SequenceNeed;
    use yalain_content::tallies::Holds;
    use yalain_world_db::rows::Need;
    let mut a = Array::new();
    for (q, need) in &s.requires {
        a.push(match need {
            Need::Phase(n) => inline([("quest", hex(*q)), ("phase", int(*n))]),
            Need::Done => inline([("quest", hex(*q)), ("done", Value::from(true))]),
            Need::NeverDone => inline([("quest", hex(*q)), ("done", Value::from(false))]),
            Need::Free => inline([("quest", hex(*q)), ("free", Value::from(true))]),
            Need::Failed => inline([("quest", hex(*q)), ("failed", Value::from(true))]),
        });
    }
    for e in &s.events {
        a.push(inline([("event", Value::from(e.as_str()))]));
    }
    for g in &s.tallies {
        let tally = Value::from(g.tally.as_str());
        a.push(match g.holds {
            Holds::Full => inline([("tally", tally), ("full", Value::from(true))]),
            Holds::NotFull => inline([("tally", tally), ("full", Value::from(false))]),
            Holds::AtLeast(n) => inline([("tally", tally), ("at_least", int(n))]),
            Holds::Below(n) => inline([("tally", tally), ("below", int(n))]),
        });
    }
    if let Some(k) = s.kingdom {
        let word = yalain_content::kingdoms::kingdom::word(k).unwrap_or_default();
        a.push(inline([("kingdom", Value::from(word))]));
    }
    for act in &s.acts {
        a.push(inline([("act", hex(*act))]));
    }
    for c in &s.crafts {
        let craft = match c.skills.as_slice() {
            [one] => hex(*one),
            many => ids(many),
        };
        a.push(inline([("craft", craft), ("at_least", int(c.at_least))]));
    }
    if s.untraining {
        a.push(inline([("untraining", Value::from(true))]));
    }
    if s.heroes {
        a.push(inline([("hero", Value::from(true))]));
    }
    for g in &s.sequences {
        let key = Value::from(g.key.as_str());
        a.push(match g.need {
            SequenceNeed::At(n) => inline([("sequence", key), ("at", int(n))]),
            SequenceNeed::Done => inline([("sequence", key), ("done", Value::from(true))]),
        });
    }
    for c in &s.fought {
        a.push(inline([("fought", Value::from(c.as_str()))]));
    }
    (!a.is_empty()).then_some(Value::Array(a))
}

/// `[[step]]`; the place it leads to as given (qualify it first when the row moves to another
/// pack).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn step(s: &yalain_world_db::rows::Step, p: &Prov) -> Table {
    use yalain_world_db::rows::Update;
    let mut t = Table::new();
    put(&mut t, "key", Value::from(s.key.as_str()));
    put(&mut t, "quest", hex(s.quest));
    put(&mut t, "needs", int(s.needs));
    put(&mut t, "trigger", trigger(&s.trigger));
    if let Some(r) = requires(s) {
        put(&mut t, "requires", r);
    }
    put(
        &mut t,
        "update",
        Value::from(match s.update {
            Update::Bestow => "bestow",
            Update::Advance => "advance",
            Update::Complete => "complete",
            Update::Fail => "fail",
            Update::Nothing => "none",
        }),
    );
    if let Some(v) = s.phase {
        put(&mut t, "phase", int(v));
    }
    if let Some(r) = s.tell {
        put(&mut t, "tell", strref(r));
    }
    if let Some(v) = &s.tell_text {
        put(&mut t, "tell_text", Value::from(v.as_str()));
    }
    if let Some(v) = s.xp {
        put(&mut t, "xp", int(i64::try_from(v).unwrap_or(i64::MAX)));
    }
    for (name, v) in [
        ("gives", &s.gives),
        ("effects", &s.effects),
        ("recipes", &s.recipes),
        ("takes", &s.takes),
        ("given_effects", &s.given_effects),
    ] {
        if !v.is_empty() {
            put(&mut t, name, ids(v));
        }
    }
    for (name, v) in [
        ("counts", &s.counts),
        ("skills", &s.skills),
        ("races", &s.races),
    ] {
        if !v.is_empty() {
            put(&mut t, name, numbers(v));
        }
    }
    if !s.gives_one_of.is_empty() {
        let a = s
            .gives_one_of
            .iter()
            .map(|(tpl, w)| inline([("template", hex(*tpl)), ("weight", int(*w))]))
            .collect();
        put(&mut t, "gives_one_of", Value::Array(a));
    }
    if let Some(r) = s.text {
        put(&mut t, "text", strref(r));
    }
    if let Some(v) = &s.to {
        put(&mut t, "to", Value::from(v.as_str()));
    }
    for (name, on) in [
        ("effects_last", s.effects_last),
        ("told_refused", s.told_refused),
        ("effects_quiet", s.effects_quiet),
        ("fellows", s.fellows),
        ("to_fellows", s.to_fellows),
        ("out_of_turn", s.out_of_turn),
    ] {
        if on {
            put(&mut t, name, Value::from(true));
        }
    }
    if let Some(v) = s.effects_cast.spellcraft {
        put(&mut t, "effects_spellcraft", single(v));
    }
    if let Some(v) = s.effects_cast.lasts {
        put(&mut t, "effects_lasts", single(v));
    }
    if let Some(v) = s.wants {
        put(&mut t, "wants", int(v));
    }
    for (name, v) in [("least_level", s.least_level), ("most_level", s.most_level)] {
        if let Some(v) = v {
            put(&mut t, name, int(v));
        }
    }
    for (name, v) in [
        ("xp_share", s.xp_share),
        ("chance", s.chance),
        ("pause", s.pause),
    ] {
        if let Some(v) = v {
            put(&mut t, name, float(v));
        }
    }
    if let Some(v) = s.again_after {
        put(&mut t, "again_after", int(v));
    }
    if let Some(x) = &s.transforms {
        let mut i = InlineTable::new();
        i.insert("seconds", float(x.seconds));
        if !x.fx.is_empty() {
            i.insert("fx", ids(&x.fx));
        }
        if let Some(b) = x.behavior {
            i.insert("behavior", hex(b));
        }
        if let Some((string, table)) = x.text {
            i.insert("text", strref(StrRef { table, string }));
            if x.name != 0 {
                i.insert("name", hex(x.name));
            }
        }
        put(&mut t, "transforms", Value::InlineTable(i));
    }
    if let Some(a) = &s.adds {
        put(
            &mut t,
            "adds",
            inline([("tally", Value::from(a.tally.as_str())), ("by", int(a.by))]),
        );
    }
    if let Some(e) = &s.escort {
        let mut i = InlineTable::new();
        i.insert("template", hex(e.template));
        if e.icon != 0 {
            i.insert("icon", hex(e.icon));
        }
        if let Some(u) = e.until {
            i.insert("until", int(u));
        }
        if let Some(f) = e.far {
            i.insert("far", single(f));
        }
        if e.portal_fails {
            i.insert("portal_fails", Value::from(true));
        }
        put(&mut t, "escort", Value::InlineTable(i));
    }
    if let Some(v) = s.permissions {
        let mut i = InlineTable::new();
        if v.grant != 0 {
            i.insert("grant", hex(v.grant));
        }
        if v.revoke != 0 {
            i.insert("revoke", hex(v.revoke));
        }
        put(&mut t, "permissions", Value::InlineTable(i));
    }
    put(&mut t, "prov", prov(p));
    t
}

/// A step written into another pack: the place it leads to named with the pack `pack` it was of,
/// unless it names one already. (Camps are named across packs by key alone.)
#[must_use]
pub fn qualified_step(s: &yalain_world_db::rows::Step, pack: &str) -> yalain_world_db::rows::Step {
    yalain_world_db::rows::Step {
        to: s.to.as_deref().map(|r| qualified(r, pack)),
        ..s.clone()
    }
}
