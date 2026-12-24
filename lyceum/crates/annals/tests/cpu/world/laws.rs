//! The rules of the game a world is played by, month after month, against a world's files read by
//! hand: who says what each is, and how long a change of one holds.

use lyceum_annals::laws::{self, Says};
use lyceum_annals::{Act, Annals, End, Law, Read, Sum, Timeline, Turn, Val, What, Work};

use crate::scratch::Scratch;
use crate::words::names::made;

const SYSTEMS: [&str; 2] = ["features.new_crafts", "features.trade"];

fn on(law: &Law<'_>, at: usize) -> bool {
    matches!(law.at(at).value, Some(Val::Bool(true)))
}

fn law<'v>(all: &'v [Law<'v>], name: &str) -> &'v Law<'v> {
    all.iter().find(|l| l.name == name).expect("a rule")
}

/// What the world's own row says of `name` in each month.
fn own(read: &impl Read, name: &str) -> Vec<Option<bool>> {
    let months = 0..read.annals().layers.len();
    let Some((item, name)) = laws::item(read).zip(read.find_name(name)) else {
        return months.map(|_| None).collect();
    };
    let at = |at| {
        let s = read.state(item, at);
        let f = s.get(name).filter(|_| s.present)?;
        Some(matches!(read.value(f.value), Val::Bool(true)))
    };
    months.map(at).collect()
}

/// Whether a row of layer `at`'s own packs says anything of `name`.
fn speaks(a: &Annals, name: &str, at: usize) -> bool {
    let (Some(item), Some(name)) = (laws::item(a), a.find_name(name)) else {
        return false;
    };
    let life = Timeline::of(a, item, a.layers.len() - 1);
    let mut steps = life.fields.get(&name).into_iter().flatten();
    steps.any(|s| usize::from(s.layer) == at && s.row.is_some_and(|r| !a.is_known(r)))
}

#[test]
fn every_rule_is_in_every_month_what_the_world_the_patches_or_the_era_say() {
    let (mut by_world, mut by_patch, mut by_era, mut by_none) = (0, 0, 0, 0);
    for seed in 0..60 {
        let s = Scratch::new(&format!("laws-{seed}"));
        let (a, switches) = made(seed, &s);
        let all = laws::all(&a);
        for name in SYSTEMS {
            let (l, own) = (law(&all, name), own(&a, name));
            let system = name.strip_prefix("features.").expect("a system");
            for (at, row) in own.iter().enumerate() {
                let want = row.unwrap_or_else(|| switches.on(system, at));
                assert_eq!(on(l, at), want, "seed {seed}: {name} in {at}");
                let step = l.at(at);
                assert_eq!(step.says == Says::World, row.is_some(), "seed {seed}: {at}");
                match step.says {
                    Says::World => by_world += 1,
                    Says::Patch => by_patch += 1,
                    Says::Era => by_era += 1,
                    Says::Server => by_none += 1,
                }
                // Since when, what it was, and what comes next, looked up month by month.
                let same = |k: &usize| {
                    on(l, *k) == want && l.at(*k).value.is_some() == step.value.is_some()
                };
                let since = (0..=at).rev().take_while(same).last();
                assert_eq!(Some(l.since(at)), since, "seed {seed}: {name} in {at}");
                let was = at.checked_sub(1).filter(|k| !same(k));
                assert_eq!(l.was(at).is_some(), was.is_some());
                let next = (at + 1..own.len()).find(|k| !same(k));
                assert_eq!(l.next(at).map(|s| usize::from(s.from)), next);
            }
        }
    }
    assert!(by_world > 50 && by_patch > 50 && by_era > 50 && by_none > 5);
}

/// The world of `a` with the rule `name` set to `now` at `at`, as a person sets it.
fn set(a: &Annals, at: usize, name: &str, now: bool) -> Work {
    let mut work = Work::by("someone");
    let turn = Turn {
        field: name.to_owned(),
        was: own(a, name)[at].map(Into::into),
        now: Some(now.into()),
        since: None,
    };
    let what = What::Set {
        item: "rules".to_owned(),
        fields: vec![turn],
    };
    let act = Act {
        month: a.layers[at].id.clone(),
        what,
        ..Act::default()
    };
    for act in laws::parts(a, at, act) {
        work.act_on(a, act).expect("it is done");
    }
    work
}

#[test]
fn a_rule_a_person_sets_holds_until_the_world_has_news_of_it() {
    /// Worlds in which the world's own row says what the person did, and a world on file comes
    /// after that.
    const AGREED: [u64; 5] = [92, 94, 98, 126, 199];
    let (mut ended, mut held, mut past, mut spans) = (0, 0, 0, 0);
    for seed in (0..60).chain(AGREED) {
        let s = Scratch::new(&format!("laws-set-{seed}"));
        let (a, _) = made(seed, &s);
        let all = laws::all(&a);
        let there: Vec<usize> = (0..a.layers.len())
            .filter(|at| laws::item(&a).is_some_and(|i| a.state(i, *at).present))
            .collect();
        for name in SYSTEMS {
            let was = law(&all, name);
            for at in there.iter().copied() {
                let mine = !on(was, at);
                let work = set(&a, at, name, mine);
                let view = work.over(&a);
                let after = laws::all(&view);
                let now = law(&after, name);
                assert_eq!(on(now, at), mine, "seed {seed}: {name} set in {at}");
                for k in 0..at {
                    assert_eq!(on(now, k), on(was, k), "seed {seed}: {name} before {at}");
                }
                let news = was.next(at).map(|s| usize::from(s.from));
                let (said, says) = (own(&a, name), own(&view, name));
                for k in news.into_iter().flat_map(|n| n..a.layers.len()) {
                    assert_eq!(
                        on(now, k),
                        on(was, k),
                        "seed {seed}: {name}, {k} after {at}"
                    );
                    // And the world's own row says no more of it than it did.
                    assert_eq!(says[k], said[k], "seed {seed}: {name}, {k} after {at}");
                    ended += 1;
                }
                // It is one change of that rule, whatever row says it where.
                let sum = Sum::of(&view, &work);
                for d in &sum.did {
                    assert_eq!(d.changed.there, (true, true));
                    let mut fields = d.changed.fields.iter();
                    assert!(fields.all(|f| view.name(f.0) == name));
                }
                spans += usize::from(sum.did.len() == 1);
                if let Some(n) = news {
                    let until: Vec<End> = sum.holds(Some(0)).until.into_keys().collect();
                    let last = until.iter().filter_map(|e| e.at()).max();
                    assert!(
                        last.is_some_and(|l| l <= n),
                        "seed {seed}: {name}: {until:?}"
                    );
                }
                // Until then it holds, or a row of a layer's own has spoken again: that a world on
                // file has no word on the rules is no news of any.
                let mut theirs = false;
                for k in at..news.unwrap_or(a.layers.len()) {
                    if on(now, k) != mine && !theirs {
                        assert!(speaks(&a, name, k), "seed {seed}: {name}, {at} to {k}");
                        theirs = true;
                    }
                    assert_eq!(on(now, k), mine != theirs, "seed {seed}: {name}, {k}");
                    held += usize::from(!theirs);
                    past += usize::from(!theirs && k > at && a.layers[k].checkpoint);
                }
            }
        }
    }
    let all = format!("{ended} ended, {held} held, {past} past a world on file, {spans} alone");
    assert!(
        ended > 100 && held > 100 && past > 20 && spans > 100,
        "{all}"
    );
    eprintln!("{all}");
}
