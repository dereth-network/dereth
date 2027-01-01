//! Questions asked of worlds made by chance answer what looking at every item does.

use std::collections::BTreeSet;

use lyceum_annals::timeline::Seen;
use lyceum_annals::{Annals, Ask, Draft, ItemId, Read, State, Timeline, View, When};

use crate::scratch::Scratch;
use crate::toy;
use crate::world::drafts::open;

/// The items of both kinds the world has ever had, each with its name.
fn all(a: &Annals) -> Vec<(ItemId, String)> {
    (0..2)
        .flat_map(|k| a.of_kind(k).iter().copied())
        .map(|i| (i, a.item_name(i).to_owned()))
        .collect()
}

/// What `question` finds at layer `at`, by name.
fn found(view: &View<'_>, question: &str, at: usize) -> BTreeSet<String> {
    let ask = Ask::read(question, &view.annals.schema).unwrap();
    let out = ask.find(view, at);
    let names: BTreeSet<String> = out.iter().map(|i| view.item_name(*i).to_owned()).collect();
    assert_eq!(names.len(), out.len(), "{question}: a thing found twice");
    names
}

/// A field of an item as a question sees it: its value as text.
fn text(a: &Annals, s: &State, field: &str) -> Option<String> {
    let v = a.value(s.get(a.name_id(field)?)?.value).to_toml();
    Some(v.as_str().map_or_else(|| v.to_string(), str::to_owned))
}

#[test]
fn what_a_question_leaves_out_for_nothing_is_told() {
    for seed in 1..=40 {
        let s = Scratch::new("idle");
        toy::world_of(seed, 4, &s, false);
        let a = open(&s);
        let draft = Draft::default();
        let view = View {
            annals: &a,
            draft: &draft,
        };
        let look = |text: &str, among: Option<&[ItemId]>| {
            let ask = Ask::read(text, &a.schema).unwrap();
            match among {
                Some(all) => ask.look_among(&view, 2, all).len(),
                None => ask.look(&view, 2).len(),
            }
        };
        let some: Vec<ItemId> = all(&a).into_iter().map(|i| i.0).step_by(2).collect();
        for among in [None, Some(&some[..])] {
            let text = "kind:thing not a = 1 not a = 77 not is:new";
            let ask = Ask::read(text, &a.schema).unwrap();
            let idle = ask.idle(&view, 2, among, look(text, among));
            let idle: Vec<String> = idle.iter().map(|t| t.said(&a.schema)).collect();
            let mut want = vec!["not a is 77".to_owned()];
            if look("kind:thing not a = 1", among) == look("kind:thing", among) {
                want.insert(0, "not a is 1".to_owned());
            }
            assert_eq!(idle, want, "seed {seed}");
        }
    }
}

#[test]
fn a_question_finds_what_looking_at_every_item_does() {
    let mut some = [0_usize; 15];
    for seed in 1..=60 {
        let s = Scratch::new("find");
        toy::world_of(seed, 6, &s, false);
        let a = open(&s);
        let draft = Draft::default();
        let view = View {
            annals: &a,
            draft: &draft,
        };
        let last = a.layers.len() - 1;
        for at in 0..=last {
            // What each question is, and whether an item as it stands is an answer to it.
            type Is<'a> = Box<dyn Fn(&str, &State) -> bool + 'a>;
            let int = |s: &State, f: &str| text(&a, s, f).and_then(|t| t.parse::<i64>().ok());
            let asks: [(&str, Is<'_>); 13] = [
                ("kind:thing,spot", Box::new(|_, _| true)),
                (
                    "kind:thing a = 1, 2",
                    Box::new(|n, s| {
                        n.starts_with("thing") && int(s, "int.a").is_some_and(|v| v == 1 || v == 2)
                    }),
                ),
                (
                    "kind:thing -INT.A=1",
                    Box::new(|n, s| n.starts_with("thing") && int(s, "int.a") != Some(1)),
                ),
                (
                    "kind:thing b >= 1 no:c",
                    Box::new(|n, s| {
                        n.starts_with("thing")
                            && int(s, "int.b").is_some_and(|v| v >= 1)
                            && int(s, "int.c").is_none()
                    }),
                ),
                (
                    "kind:thing has:int",
                    Box::new(|n, s| {
                        n.starts_with("thing")
                            && ["int.a", "int.b", "int.c"]
                                .iter()
                                .any(|f| int(s, f).is_some())
                    }),
                ),
                (
                    "wares.class = 2",
                    Box::new(|n, s| {
                        n.starts_with("thing")
                            && text(&a, s, "wares").is_some_and(|w| w.contains("class = 2"))
                    }),
                ),
                // Whatever is asked for but words is asked of every kind.
                ("", Box::new(|_, _| true)),
                ("-a=1", Box::new(|_, s| int(s, "int.a") != Some(1))),
                (
                    "name:E",
                    Box::new(|_, s| text(&a, s, "name").is_some_and(|t| t.contains('e'))),
                ),
                (
                    "kind:thing Number = 2..4",
                    Box::new(|n, s| {
                        n.starts_with("thing") && int(s, "id").is_some_and(|v| (2..=4).contains(&v))
                    }),
                ),
                (
                    "thing 2, 3,Thing 99 -a=1",
                    Box::new(|n, s| {
                        (n == "thing 2" || n == "thing 3") && int(s, "int.a") != Some(1)
                    }),
                ),
                ("class:1", Box::new(|_, s| int(s, "class") == Some(1))),
                (
                    "\"name 1\"",
                    Box::new(|n, s| {
                        n.starts_with("thing") && text(&a, s, "name").as_deref() == Some("name 1")
                    }),
                ),
            ];
            for (i, (question, is)) in asks.iter().enumerate() {
                let want: BTreeSet<String> = all(&a)
                    .into_iter()
                    .filter(|(item, name)| {
                        let s = a.state(*item, at);
                        s.present && is(name, &s)
                    })
                    .map(|(_, n)| n)
                    .collect();
                some[i] += want.len();
                assert_eq!(
                    found(&view, question, at),
                    want,
                    "seed {seed}, {at}: {question}"
                );
            }
            // How each stands to the layer is what its whole history says.
            for (item, name) in all(&a) {
                assert_eq!(
                    Seen::of(&a, item, at),
                    Timeline::of(&a, item, last).standing(at),
                    "seed {seed}, {at}: {name}"
                );
            }
            for (i, when) in [(13, When::New), (14, When::Later)] {
                let question = format!("is:{}", when.word());
                let want: BTreeSet<String> = all(&a)
                    .into_iter()
                    .filter(|(item, _)| {
                        When::of(Timeline::of(&a, *item, last).standing(at)) == Some(when)
                    })
                    .map(|(_, n)| n)
                    .collect();
                some[i] += want.len();
                assert_eq!(
                    found(&view, &question, at),
                    want,
                    "seed {seed}, {at}: {question}"
                );
            }
        }
    }
    assert!(some.iter().all(|n| *n > 50), "{some:?}");
}
