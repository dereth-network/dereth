//! Worlds made by chance, and changes of them made by chance: the world a draft shows is the one
//! its files hold once it is saved.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::lineage::LayerDef;
use lyceum_annals::{
    Annals, Draft, Event, Hand, ItemId, Read, Ripple, Schema, State, Timeline, View,
};

use crate::scratch::Scratch;
use crate::toy::{self, Chance};

/// An item's fields by name, each its value and the layer that set it; `None`: it isn't there.
pub type Shown = Option<BTreeMap<String, (String, u16)>>;

pub fn open(s: &Scratch) -> Annals {
    let schema = Schema::of_text(toy::SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&s.path().join("world.toml")).unwrap();
    let known = |l: &LayerDef| Ok(s.path().join("known").join(&l.id));
    let a = Annals::open(&lineage, schema, None, &known).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// Every item a toy world or a change of one can name.
pub fn names() -> Vec<String> {
    (1..=7)
        .map(|n| format!("thing {n}"))
        .chain((1..=5).map(|n| format!("spot {n:#06X}")))
        .collect()
}

pub fn shown(read: &impl Read, item: Option<ItemId>, at: usize) -> Shown {
    let s: State = read.state(item?, at);
    s.present.then(|| {
        s.fields
            .iter()
            .map(|f| {
                let value = read.value(f.value).to_toml().to_string();
                (read.name(f.name).to_owned(), (value, f.layer))
            })
            .collect()
    })
}

/// The whole world at every layer.
pub fn world(
    read: &impl Read,
    item: &dyn Fn(&str) -> Option<ItemId>,
) -> Vec<BTreeMap<String, Shown>> {
    (0..read.annals().layers.len())
        .map(|at| {
            names()
                .into_iter()
                .map(|n| {
                    let s = shown(read, item(&n), at);
                    (n, s)
                })
                .collect()
        })
        .collect()
}

/// Some fields of `item` by chance, each a value or none; with what names it, `whole`.
fn fields(c: &mut Chance, item: &str) -> Vec<(&'static str, Option<toml::Value>)> {
    let n = i64::from_str_radix(item.rsplit([' ', 'x']).next().unwrap(), 16).unwrap();
    let mut out: Vec<(&str, Option<toml::Value>)> = Vec::new();
    let some = |c: &mut Chance, v: toml::Value| (!c.once_in(4)).then_some(v);
    if item.starts_with("thing") {
        out.push(("id", Some(n.into())));
        for f in ["int.a", "int.b", "int.c"] {
            if c.once_in(2) {
                let v = i64::try_from(c.below(3)).unwrap();
                out.push((f, some(c, v.into())));
            }
        }
        if c.once_in(3) {
            let v = format!("name {}", c.below(3));
            out.push(("name", some(c, v.into())));
        }
        if c.once_in(2) {
            let wares: Vec<toml::Value> = (0..c.below(4))
                .map(|_| {
                    let class: i64 = [0, 1, 2, 7, 9][c.below(5)];
                    toml::Value::Table([("class".to_owned(), class.into())].into_iter().collect())
                })
                .collect();
            out.push(("wares", some(c, wares.into())));
        }
    } else {
        out.push(("guid", Some(n.into())));
        let cell = i64::try_from((c.below(2) + 1) << 16 | 1).unwrap();
        out.push(("cell", Some(cell.into())));
        if c.once_in(2) {
            let v = i64::try_from(c.below(3)).unwrap();
            out.push(("class", some(c, v.into())));
        }
    }
    out
}

/// What each kind of edit was tried, and how often.
pub type Tried = BTreeMap<&'static str, usize>;

/// One edit of some item at some layer.
pub fn edit(c: &mut Chance, a: &Annals, d: &mut Draft, tried: &mut Tried) {
    let all = names();
    let name = &all[c.below(all.len())];
    let item = d.item(a, name).unwrap();
    let at = c.below(a.layers.len());
    let hand = Hand::default();
    let was = shown(
        &View {
            annals: a,
            draft: d,
        },
        Some(item),
        at,
    );
    let mut did = |what| *tried.entry(what).or_default() += 1;
    match c.below(8) {
        0..=3 => {
            let want = fields(c, name);
            let carried = c.once_in(2);
            let done = if carried {
                let ids: Vec<_> = want
                    .iter()
                    .map(|(n, v)| (d.name(a, n).unwrap(), v.as_ref().map(|v| d.value(a, v))))
                    .collect();
                d.change(a, item, at, &ids, hand)
            } else {
                d.set(a, item, at, &want, hand)
            };
            if done.is_err() {
                did("refused");
                return;
            }
            did(if carried { "changed" } else { "set" });
            let what = if carried { "changed" } else { "set" };
            let now = shown(
                &View {
                    annals: a,
                    draft: d,
                },
                Some(item),
                at,
            )
            .unwrap_or_else(|| panic!("{name} at {at}, {what} {want:?}, isn't there"));
            for (n, v) in &want {
                assert_eq!(
                    now.get(*n).map(|f| f.0.clone()),
                    v.as_ref().map(ToString::to_string),
                    "{name} {n} at {at}"
                );
            }
            // Nothing else of it moved.
            for (n, f) in was.iter().flatten() {
                if !want.iter().any(|w| w.0 == n) {
                    assert_eq!(now.get(n).map(|f| &f.0), Some(&f.0), "{name} {n} at {at}");
                }
            }
        }
        4 => {
            let out = if c.once_in(2) {
                d.remove(a, item, at, hand)
            } else {
                d.take_out(a, item, at, hand)
            };
            if out.is_ok() {
                did("removed");
                let now = shown(
                    &View {
                        annals: a,
                        draft: d,
                    },
                    Some(item),
                    at,
                );
                assert_eq!(now, None, "{name} at {at}");
            }
        }
        5 => {
            did("put back");
            if c.once_in(2) {
                // What takes it out there may be said to win.
                let _ = d.put_back(a, item, at, hand);
            } else {
                d.forget(a, item, at);
            }
        }
        6 => {
            if d.bring(a, item, at, hand).is_ok() {
                did("brought");
                let v = View {
                    annals: a,
                    draft: d,
                };
                let t = Timeline::of(&v, item, a.layers.len() - 1);
                // It comes then, or with a known world that has it before.
                let first = usize::from(t.first().unwrap());
                let known = first == 0 || a.layers[first].checkpoint;
                assert!(
                    first == at || (first < at && known),
                    "{name} from {first}, not {at}"
                );
            }
        }
        _ => {
            let field = c.once_in(2).then(|| d.name(a, "int.a").unwrap());
            if d.hold(a, item, at, field, hand).is_ok() {
                did("held");
            }
        }
    }
}

/// A thing changed and changed back by hand leaves no trace, in the world or in the draft.
fn there_and_back(seed: u64) -> usize {
    let s = Scratch::new("back");
    toy::world_of(seed, 8, &s, false);
    let a = open(&s);
    let before = world(&a, &|n| a.item(n));
    let mut c = Chance::new(seed ^ 0x3C3C);
    let mut tried = 0;
    for _ in 0..12 {
        let all = names();
        let name = &all[c.below(all.len())];
        let at = c.below(a.layers.len());
        let Some(item) = a.item(name).filter(|i| a.state(*i, at).present) else {
            continue;
        };
        let mut d = Draft::default();
        let want: Vec<_> = fields(&mut c, name)
            .iter()
            .map(|(n, v)| (d.name(&a, n).unwrap(), v.as_ref().map(|v| d.value(&a, v))))
            .collect();
        let was = a.state(item, at);
        let back: Vec<_> = want
            .iter()
            .map(|(n, _)| (*n, was.get(*n).map(|s| s.value)))
            .collect();
        for want in [&want, &back] {
            if c.once_in(2) {
                d.change(&a, item, at, want, Hand::default()).unwrap();
            } else {
                d.set_ids(&a, item, at, want, Hand::default()).unwrap();
            }
        }
        // Both ways alike, or one only set there: what later layers repeat was left alone.
        let view = View {
            annals: &a,
            draft: &d,
        };
        let now = world(&view, &|n| view.item(n));
        let said = format!("seed {seed}: {name} at {at}, {want:?}");
        assert_eq!(now[at], before[at], "{said}");
        if d.steps().count() == 2 && now == before {
            let left: Vec<_> = d.spots().map(|s| (s, d.at(&view, s))).collect();
            assert!(
                d.is_empty(),
                "{said}: {left:?} {:?}",
                d.answers().collect::<Vec<_>>()
            );
            tried += 1;
        }
    }
    tried
}

#[test]
fn what_is_changed_back_by_hand_leaves_no_trace() {
    let tried: usize = std::thread::scope(|s| {
        let runs: Vec<_> = (0..8)
            .map(|t| {
                s.spawn(move || {
                    (0..40)
                        .map(|n| there_and_back(1 + t + n * 8))
                        .sum::<usize>()
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).sum()
    });
    assert!(tried > 300, "{tried}");
}

/// How a change moves an item, worked out layer by layer.
fn moved(a: &impl Read, b: &impl Read, item: ItemId) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for at in 0..a.annals().layers.len() {
        let (x, y) = (shown(a, Some(item), at), shown(b, Some(item), at));
        match (x, y) {
            (None, None) => {}
            (Some(_), None) => out.push((at, "gone".to_owned())),
            (None, Some(_)) => out.push((at, "there".to_owned())),
            (Some(x), Some(y)) => {
                let names: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
                for n in names {
                    let (v, w) = (x.get(n).map(|f| &f.0), y.get(n).map(|f| &f.0));
                    if v != w {
                        out.push((at, format!("{n}: {v:?} -> {w:?}")));
                    }
                }
            }
        }
    }
    out.sort();
    out
}

fn ripples(a: &impl Read, b: &impl Read, item: ItemId) -> Vec<(usize, String)> {
    let r = Ripple::of(a, b, item, a.annals().layers.len() - 1);
    let mut out = Vec::new();
    for (from, to, has) in &r.present {
        for at in *from..=*to {
            let what = if *has { "there" } else { "gone" };
            out.push((usize::from(at), what.to_owned()));
        }
    }
    for s in &r.spans {
        let say = |v: Option<lyceum_annals::ValueId>| v.map(|v| b.value(v).to_toml().to_string());
        let (was, now) = (say(s.was), say(s.now));
        for at in s.from..=s.to {
            let n = b.name(s.field);
            out.push((
                usize::from(at),
                format!("{n}: {:?} -> {:?}", was.as_ref(), now.as_ref()),
            ));
        }
    }
    out.sort();
    out
}

/// What checkpoints of the world leave open, each by its layer, item and field.
fn open_drift(a: &Annals) -> BTreeSet<(u16, String, Option<String>)> {
    let mut out = BTreeSet::new();
    for n in names() {
        let Some(item) = a.item(&n) else { continue };
        a.fold_item(item, a.layers.len() - 1, &mut State::default(), &mut |e| {
            if let Event::Drift {
                layer,
                name,
                settled: None,
                ..
            } = e
            {
                out.insert((layer, n.clone(), name.map(|f| a.name(f).to_owned())));
            }
        });
    }
    out
}

/// A world of `seed`, changed by chance, saved and opened again; undone, and done again.
fn alike(seed: u64) -> Tried {
    let s = Scratch::new("draft");
    toy::world_of(seed, 8, &s, false);
    let a = open(&s);
    let mut d = Draft::default();
    d.by = "a tester".into();
    let mut c = Chance::new(seed ^ 0xA5A5);
    let mut tried = Tried::new();
    let before = world(&a, &|n| a.item(n));
    for _ in 0..(2 + c.below(14)) {
        let was = format!(
            "{:?}\n{:?}",
            d.spots().collect::<Vec<_>>(),
            d.answers().collect::<Vec<_>>()
        );
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            edit(&mut c, &a, &mut d, &mut tried);
        }));
        assert!(done.is_ok(), "seed {seed}, after {was}");
    }
    let view = View {
        annals: &a,
        draft: &d,
    };
    let now = world(&view, &|n| view.item(n));
    for n in names() {
        let Some(item) = view.item(&n).filter(|i| a.item(&n) == Some(*i)) else {
            continue;
        };
        assert_eq!(
            ripples(&a, &view, item),
            moved(&a, &view, item),
            "seed {seed}: {n}"
        );
    }
    // Saved, and opened again.
    let files = view.files().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    let texts: Vec<_> = files
        .keys()
        .map(|p| (p.clone(), std::fs::read_to_string(p).ok()))
        .collect();
    assert_eq!(a.apart, seed % 2 == 1);
    if a.apart {
        // What programs wrote is as it was.
        for p in files.keys() {
            let name = p.file_name().unwrap().to_string_lossy();
            let own = ["world.toml", "patch.toml", "drift.toml"].contains(&name.as_ref());
            let theirs = p
                .components()
                .any(|c| c.as_os_str().to_string_lossy().ends_with("-edits"));
            assert!(own || theirs, "seed {seed}: {}", p.display());
        }
    }
    lyceum_annals::save::write(&files).unwrap();
    let b = open(&s);
    let again = world(&b, &|n| b.item(n));
    for (at, (x, y)) in now.iter().zip(&again).enumerate() {
        assert_eq!(x, y, "seed {seed}, layer {at}");
    }
    // No checkpoint is left with a question of the draft's.
    assert!(open_drift(&b).is_subset(&open_drift(&a)), "seed {seed}");
    for (p, t) in texts {
        match t {
            Some(t) => std::fs::write(p, t).unwrap(),
            None => std::fs::remove_file(p).unwrap(),
        }
    }
    // Undone, it is the world it was; done again, the world it became.
    let steps = d.steps().count();
    while d.undo().is_some() {}
    assert!(d.is_empty(), "seed {seed}");
    let view = View {
        annals: &a,
        draft: &d,
    };
    assert!(view.files().unwrap().is_empty());
    assert_eq!(
        world(&view, &|n| view.item(n)),
        before,
        "seed {seed}: undone"
    );
    while d.redo().is_some() {}
    assert_eq!(d.steps().count(), steps);
    let view = View {
        annals: &a,
        draft: &d,
    };
    assert_eq!(
        world(&view, &|n| view.item(n)),
        now,
        "seed {seed}: done again"
    );
    assert_eq!(view.files().unwrap(), files, "seed {seed}: the same files");
    tried
}

/// Behaviour: edit-content.changes.the-world-shown-is-the-one-its-saved-files-hold
#[test]
fn a_draft_shows_the_world_its_files_will_hold() {
    const THREADS: u64 = 8;
    let mut tried = Tried::new();
    let runs: Vec<Tried> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..THREADS)
            .map(|t| {
                s.spawn(move || {
                    (0..60)
                        .map(|n| alike(1 + t + n * THREADS))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    for (what, n) in runs.into_iter().flatten() {
        *tried.entry(what).or_default() += n;
    }
    for what in ["set", "changed", "removed", "put back", "brought", "held"] {
        assert!(
            tried.get(what).is_some_and(|n| *n > 100),
            "{what}: {tried:?}"
        );
    }
}
