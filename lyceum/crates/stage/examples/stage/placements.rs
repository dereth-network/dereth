//! Every placement of a world as the view's things: where each stands and what it is, for each
//! stretch of months it stands so.

use std::collections::HashMap;
use std::path::Path;

use dereth_pack::lineage::LayerDef;
use dereth_primitives::{DataId, Frame, Quat, Vec3};
use lyceum_annals::{Annals, Event, Lacks, Read, Schema, State, Val, ValueId};
use lyceum_stage::{Edge, Thing};
use rayon::prelude::*;

/// How a placement's class looks: its model, its size, and the kind this example tells apart.
#[derive(Clone, Copy)]
struct Class {
    model: Option<DataId>,
    size: f32,
    kind: u8,
}

/// The kinds, with a name and a marker's color for each.
pub const KINDS: [(&str, [u8; 3]); 7] = [
    ("other", [190, 190, 190]),
    ("creature", [214, 96, 78]),
    ("person", [240, 196, 84]),
    ("way", [150, 120, 230]),
    ("item", [96, 186, 120]),
    ("house hook", [120, 130, 140]),
    ("unseen", [232, 128, 176]),
];
pub const HOOK: u8 = 5;
const UNSEEN: u8 = 6;

/// The world of `world` with the rows of its layers at hand.
pub fn open(world: &Path, schema: &Path, cache: &Path, known: &Path) -> Result<Annals, String> {
    let text = std::fs::read_to_string(schema).map_err(|e| e.to_string())?;
    let lineage = lyceum_annals::repository::lineage(world)?;
    let snapshot = |l: &LayerDef| {
        Some(known.join(&l.id))
            .filter(|p| p.is_dir())
            .ok_or_else(|| Lacks::missing("its rows aren't at hand"))
    };
    Annals::open(&lineage, Schema::of_text(&text)?, Some(cache), &snapshot)
}

/// Every stretch of months a placement stands unchanged, as a thing.
pub fn things(a: &Annals) -> Vec<Thing> {
    let classes = classes(a);
    let kind = a.schema.kind("placement").expect("placements");
    let names = ["cell", "at", "rotation", "class"].map(|n| a.name_id(n).expect("a field"));
    let last = a.layers.len() - 1;
    a.of_kind(kind)
        .par_iter()
        .map_init(State::default, |state, &item| {
            let mut out: Vec<Thing> = Vec::new();
            let mut now: Option<([Option<ValueId>; 4], u16, bool)> = None;
            let close = |now: &([Option<ValueId>; 4], u16, bool), last: u16, goes_on: bool| {
                let mut t = thing(a, &classes, now.0)?;
                (t.first, t.last) = (now.1, last);
                let edge = |on| if on { Edge::Otherwise } else { Edge::Nothing };
                (t.before, t.after) = (edge(now.2), edge(goes_on));
                Some(t)
            };
            a.fold_item(item, last, state, &mut |e| match e {
                Event::Made { layer } => now = Some(([None; 4], layer, false)),
                Event::Set { now: s, .. } => {
                    let (Some(i), Some(v)) = (names.iter().position(|n| *n == s.name), &mut now)
                    else {
                        return;
                    };
                    if v.0[i] == Some(s.value) {
                        return;
                    }
                    if v.1 < s.layer {
                        out.extend(close(v, s.layer - 1, true));
                        (v.1, v.2) = (s.layer, true);
                    }
                    v.0[i] = Some(s.value);
                }
                Event::Removed { layer, .. } => {
                    if let Some(v) = now.take().filter(|v| v.1 < layer) {
                        out.extend(close(&v, layer - 1, false));
                    }
                }
                _ => {}
            });
            if let Some(v) = now {
                out.extend(close(&v, u16::MAX, false));
            }
            out
        })
        .flatten()
        .collect()
}

fn thing(
    a: &Annals,
    classes: &HashMap<i64, Class>,
    [cell, at, rotation, class]: [Option<ValueId>; 4],
) -> Option<Thing> {
    let numbers = |v: Option<ValueId>| -> Option<Vec<f32>> {
        #[allow(clippy::cast_possible_truncation)]
        let numbers = a
            .value(v?)
            .list()?
            .iter()
            .map(|v| v.number().map(|n| n as f32));
        numbers.collect()
    };
    let at = numbers(at)?;
    let turn = numbers(rotation).unwrap_or_else(|| vec![1.0, 0.0, 0.0, 0.0]);
    let class = classes.get(&a.value(class?).int()?).copied()?;
    Some(Thing {
        cell: u32::try_from(a.value(cell?).int()?).ok()?,
        frame: Frame::new(
            Vec3::new(at[0], at[1], at[2]),
            Quat::new(turn[0], turn[1], turn[2], turn[3]),
        ),
        size: class.size,
        model: class.model,
        kind: class.kind,
        ..Thing::default()
    })
}

/// Every class of the world as it last was.
fn classes(a: &Annals) -> HashMap<i64, Class> {
    let kind = a.schema.kind("weenie").expect("classes");
    let name = |n: &str| a.name_id(n);
    let (setup, scale) = (name("did.Setup"), name("float.DefaultScale"));
    // What the game never shows says so with this.
    let unseen = name("bool.Visibility");
    let (sort, attackable) = (name("type"), name("bool.Attackable"));
    let last = a.layers.len() - 1;
    let found = a.at(a.of_kind(kind), last, |item, s| {
        let get = |n: Option<_>| Some(a.value(s.get(n?)?.value));
        let number = a.item_name(item).rsplit(' ').next()?.parse().ok()?;
        let sort = match get(sort) {
            Some(Val::Text(t)) => t.to_owned(),
            Some(Val::Int(i)) => i.to_string(),
            _ => String::new(),
        };
        let unseen = get(unseen) == Some(Val::Bool(true));
        let kind = match sort.as_str() {
            _ if unseen => UNSEEN,
            "Creature" | "Cow" | "10" | "15" if get(attackable) == Some(Val::Bool(false)) => 2,
            "Creature" | "Cow" | "10" | "15" => 1,
            "Vendor" | "12" => 2,
            "Portal" | "HousePortal" | "Door" | "7" | "57" | "19" => 3,
            "Hook" | "63" => HOOK,
            "Chest" | "Clothing" | "MeleeWeapon" | "Food" | "Key" | "Book" | "20" | "2" | "6"
            | "18" | "22" | "8" => 4,
            _ => 0,
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let class = Class {
            model: get(setup)
                .and_then(Val::int)
                .filter(|_| !unseen)
                .map(|i| DataId(i as u32)),
            size: get(scale).and_then(Val::number).map_or(1.0, |s| s as f32),
            kind,
        };
        Some((number, class))
    });
    found.into_iter().collect()
}
