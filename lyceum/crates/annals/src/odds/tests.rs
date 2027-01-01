//! What a list says of how likely its entries are, read as percentages and written back.

use serde_json::json;
use toml::Value;

use super::{percent, Chance, Odds};
use crate::meaning::{Test, Want};

fn list(text: &str) -> Vec<Value> {
    let t: toml::Table = format!("l = {text}").parse().expect("a list");
    t["l"].as_array().expect("a list").clone()
}

fn odds(doc: &serde_json::Value) -> Odds {
    let tests = |all: &serde_json::Value| {
        let all = all.as_array().into_iter().flatten();
        let one = |t: &serde_json::Value| {
            let field = t["field"].as_str()?.to_owned();
            let bit = t["has"].as_i64()?;
            Some(Test::Field(
                crate::meaning::Beside::Here(field),
                Want::Has(bit),
            ))
        };
        all.map(one).collect()
    };
    Odds::read(doc, tests).expect("odds")
}

fn totals() -> Odds {
    odds(&json!({ "in": "p", "as": "totals" }))
}

fn in_sets() -> Odds {
    let when = json!([{ "field": "to", "has": 8 }]);
    odds(&json!({ "in": "s", "as": "sets", "when": when, "makes": "of" }))
}

fn nested() -> Odds {
    odds(
        &json!({ "in": "p", "as": "nested", "starts": "first", "holds": "holds",
                  "goes_on": "on", "makes": "of" }),
    )
}

/// Each entry as a person reads it, with its set.
fn read(odds: &Odds, list: &[Value]) -> Vec<String> {
    let draws = odds.draws(list);
    let one = |d: &super::Drawn| {
        let chance = d.chance.map_or_else(|| "-".to_owned(), |c| c.to_string());
        let set = d.set.map_or_else(String::new, |s| format!(" of {s}"));
        let nothing = if d.nothing { " nothing" } else { "" };
        format!("{chance}{set}{nothing}")
    };
    draws.entries.iter().map(one).collect()
}

fn part(list: &[Value], name: &str) -> Vec<f64> {
    let of = |e: &Value| e.get(name).and_then(Value::as_float);
    list.iter().map(|e| of(e).unwrap_or(f64::NAN)).collect()
}

#[test]
fn running_totals_read_as_shares_and_keep_the_others_right() {
    let odds = totals();
    let mut l = list("[{ p = 0.25 }, { p = 0.5 }, { p = -1.0 }, { p = 1.0 }]");
    assert_eq!(read(&odds, &l), ["25%", "25%", "Always", "50%"]);
    odds.set(&mut l, 3, Chance::Percent(80.0)).unwrap();
    assert_eq!(read(&odds, &l), ["10%", "10%", "Always", "80%"]);
    assert_eq!(part(&l, "p"), [0.1, 0.2, -1.0, 1.0]);
    // What a person reads there already changes nothing, however long the number is.
    let mut thirds = list("[{ p = 0.3333333 }, { p = 0.6666667 }, { p = 1.0 }]");
    let was = thirds.clone();
    let chance = Chance::read("33.33").unwrap();
    odds.set(&mut thirds, 0, chance).unwrap();
    assert_eq!(thirds, was);
    odds.set(&mut l, 0, Chance::Always).unwrap();
    assert_eq!(read(&odds, &l), ["Always", "11.11%", "Always", "88.89%"]);
}

#[test]
fn an_entry_of_running_totals_goes_in_and_out_and_moves_with_its_share() {
    let odds = totals();
    let mut l = list("[{ n = 1, p = 0.25 }, { n = 2, p = 1.0 }]");
    odds.swap(&mut l, 0, 1).unwrap();
    assert_eq!(part(&l, "p"), [0.75, 1.0]);
    assert_eq!(l[0]["n"].as_integer(), Some(2));
    odds.put(&mut l, 1, list("[{ n = 3, p = 0.9 }]"));
    assert_eq!(read(&odds, &l), ["50%", "33.33%", "16.67%"]);
    odds.take(&mut l, 1);
    assert_eq!(read(&odds, &l), ["75%", "25%"]);
    odds.put(&mut l, 0, list("[{ n = 4, p = -1.0 }]"));
    assert_eq!(read(&odds, &l), ["Always", "75%", "25%"]);
}

#[test]
fn a_change_that_joins_two_groups_is_refused() {
    let odds = totals();
    let mut l = list("[{ p = 0.5 }, { p = 1.0 }, { p = 0.2 }, { p = 1.0 }]");
    let was = l.clone();
    assert_eq!(
        read(&odds, &l),
        ["25% of 0", "25% of 0", "10% of 1", "40% of 1"]
    );
    let why = odds.set(&mut l, 2, Chance::Percent(80.0)).unwrap_err();
    assert!(why.contains("merge set 2 into set 1"), "{why}");
    assert_eq!(l, was);
}

#[test]
fn a_set_is_filled_up_with_nothing_and_the_next_one_stays_as_it_is() {
    let odds = in_sets();
    let mut l = list(
        "[{ to = 1, of = 9, s = 0.4 }, { to = 9, of = 1, s = 0.25 }, { to = 9, s = 0.75 }, \
         { to = 9, of = 2, s = 0.1 }]",
    );
    let now = ["Always", "25% of 0", "75% of 0 nothing", "10% of 1"];
    assert_eq!(read(&odds, &l), now);
    assert_eq!(odds.draws(&l).rests, [0.0, 90.0]);
    odds.set(&mut l, 1, Chance::Percent(40.0)).unwrap();
    assert_eq!(part(&l, "s"), [0.4, 0.4, 0.6, 0.1]);
    odds.set(&mut l, 3, Chance::Percent(5.0)).unwrap();
    assert_eq!(l.len(), 4, "the last set needs no entry for nothing");
    assert!(odds.set(&mut l, 2, Chance::Percent(10.0)).is_err());
    // What was made always is drawn: beside the last set, as long as that has room.
    l.push(list("[{ to = 1, of = 3 }]").remove(0));
    odds.set(&mut l, 4, Chance::Percent(50.0)).unwrap();
    assert_eq!(l[4]["to"].as_integer(), Some(9));
    assert_eq!(read(&odds, &l)[3..], ["5% of 1", "50% of 1"]);
    let why = odds.set(&mut l, 3, Chance::Percent(51.0)).unwrap_err();
    assert_eq!(why, "the others in its set leave 50% at most");
    odds.set(&mut l, 1, Chance::Always).unwrap();
    assert_eq!(read(&odds, &l), ["Always", "Always", "5% of 0", "50% of 0"]);
    assert!(l[1].get("s").is_none());
}

#[test]
fn an_entry_put_between_two_sets_is_one_of_its_own() {
    let odds = in_sets();
    let mut l =
        list("[{ to = 8, of = 1, s = 1.0 }, { to = 1, of = 2 }, { to = 8, of = 3, s = 1.0 }]");
    odds.set(&mut l, 1, Chance::Percent(30.0)).unwrap();
    let now = ["100% of 0", "30% of 1", "70% of 1 nothing", "100% of 2"];
    assert_eq!(read(&odds, &l), now);
    assert!(
        odds.swap(&mut l, 0, 1).is_err(),
        "it would be in another set"
    );
    odds.take(&mut l, 1);
    assert_eq!(read(&odds, &l), ["100% of 0", "100% of 1"]);
}

#[test]
fn an_entry_put_into_a_set_is_as_likely_as_it_was_where_there_is_room() {
    let odds = in_sets();
    let mut l =
        list("[{ to = 8, of = 1, s = 0.5 }, { to = 8, s = 0.5 }, { to = 8, of = 3, s = 1.0 }]");
    odds.put(&mut l, 1, list("[{ to = 8, of = 4, s = 0.2 }]"));
    let now = ["50% of 0", "20% of 0", "30% of 0 nothing", "100% of 1"];
    assert_eq!(read(&odds, &l), now);
    odds.put(&mut l, 1, list("[{ to = 8, of = 5, s = 0.6 }]"));
    let shares = read(&odds, &l);
    assert_eq!(shares[1], "33.33% of 0");
    assert_eq!(shares.last().unwrap(), "100% of 1");
    // Behind the last, which is full, it begins a set.
    let end = l.len();
    odds.put(&mut l, end, list("[{ to = 8, of = 6, s = 0.02 }]"));
    assert_eq!(read(&odds, &l).last().unwrap(), "2% of 2");
}

#[test]
fn a_set_in_a_set_is_told_with_what_it_is_drawn_with() {
    let odds = nested();
    let mut l = list(
        "[{ of = 1, p = 0.5, first = true, holds = true }, { of = 2, p = 0.4, first = true }, \
         { of = 3, p = 0.5, on = true }, { of = 4, p = 0.3 }]",
    );
    assert_eq!(
        read(&odds, &l),
        ["50% of 0", "40% of 1", "50% of 0", "30% of 2"]
    );
    let draws = odds.draws(&l);
    assert_eq!(draws.entries[1].under, Some(0));
    assert_eq!(draws.rests, [0.0, 60.0, 70.0]);
    // The set after a full one goes on being one though that is full no longer.
    odds.set(&mut l, 2, Chance::Percent(10.0)).unwrap();
    assert_eq!(l[3]["first"].as_bool(), Some(true));
    assert_eq!(
        read(&odds, &l),
        ["50% of 0", "40% of 1", "10% of 0", "30% of 2"]
    );
    assert!(odds.set(&mut l, 2, Chance::Percent(60.0)).is_err());
    assert!(odds.set(&mut l, 2, Chance::Always).is_err());
    let mut flat = list("[{ of = 1, p = 0.5, first = true }, { of = 2, p = 0.2 }, { of = 3, p = 0.1, first = true }]");
    odds.take(&mut flat, 0);
    assert_eq!(flat[0]["first"].as_bool(), Some(true));
    assert_eq!(read(&odds, &flat), ["20% of 0", "10% of 1"]);
}

#[test]
fn entries_that_go_on_with_a_set_are_one_choice_and_a_set_after_what_one_holds_is_its_own() {
    let odds = nested();
    // A bow or a crossbow, each with its ammunition; then a blade; then a shield.
    let mut l = list(
        "[{ of = 1, p = 0.2, first = true, holds = true }, { of = 2, p = 1.0, first = true }, \
         { of = 3, p = 0.4, first = true, on = true, holds = true }, \
         { of = 4, p = 1.0, first = true }, { of = 5, p = 0.5, first = true }, { of = 6, p = 0.46 }, \
         { of = 7, p = 0.75, first = true }]",
    );
    let now = [
        "20% of 0",
        "100% of 1",
        "40% of 0",
        "100% of 2",
        "50% of 3",
        "46% of 3",
        "75% of 4",
    ];
    assert_eq!(read(&odds, &l), now);
    let draws = odds.draws(&l);
    let under: Vec<_> = draws.entries.iter().map(|d| d.under).collect();
    let (bow, crossbow) = (Some(0), Some(2));
    assert_eq!(under, [None, bow, None, crossbow, None, None, None]);
    assert_eq!(draws.rests, [40.0, 0.0, 0.0, 4.0, 25.0]);
    // The crossbow has room for what the bow leaves, and changing it changes nothing else.
    assert!(odds.set(&mut l, 2, Chance::Percent(90.0)).is_err());
    odds.set(&mut l, 2, Chance::Percent(80.0)).unwrap();
    assert_eq!(
        read(&odds, &l)[..3],
        ["20% of 0", "100% of 1", "80% of 0"],
        "one of the two, always"
    );
    assert_eq!(read(&odds, &l)[4..], now[4..]);
}

#[test]
fn an_entry_that_goes_on_past_a_full_set_begins_one_that_stays_when_the_other_changes() {
    let odds = nested();
    let mut l = list(
        "[{ of = 1, p = 0.6, first = true, holds = true }, { of = 2, p = 1.0, first = true }, \
         { of = 3, p = 0.4, first = true, on = true }, { of = 4, p = 0.5, on = true }, \
         { of = 5, p = 0.3 }]",
    );
    let now = ["60% of 0", "100% of 1", "40% of 0", "50% of 2", "30% of 2"];
    assert_eq!(read(&odds, &l), now);
    odds.set(&mut l, 2, Chance::Percent(10.0)).unwrap();
    assert_eq!(read(&odds, &l)[2..], ["10% of 0", "50% of 2", "30% of 2"]);
    assert!(l[3]["first"].as_bool() == Some(true) && l[3].get("on").is_none());
    // The first after what one holds taken out: the next goes on in its place.
    let mut l = list(
        "[{ of = 1, p = 0.5, first = true, holds = true }, { of = 2, p = 1.0, first = true }, \
         { of = 3, p = 0.2, first = true, on = true }, { of = 4, p = 0.1 }]",
    );
    odds.take(&mut l, 2);
    assert_eq!(read(&odds, &l), ["50% of 0", "100% of 1", "10% of 0"]);
}

#[test]
fn a_set_another_follows_under_the_same_entry_stays_full() {
    let odds = nested();
    let mut l = list(
        "[{ of = 1, p = 0.5, first = true, holds = true }, { of = 2, p = 0.6, first = true }, \
         { of = 3, p = 0.4 }, { of = 4, p = 0.3 }]",
    );
    let now = ["50% of 0", "60% of 1", "40% of 1", "30% of 2"];
    assert_eq!(read(&odds, &l), now);
    assert_eq!(odds.draws(&l).entries[3].under, Some(0));
    let why = odds.set(&mut l, 1, Chance::Percent(50.0)).unwrap_err();
    assert!(why.contains("must stay at 100%"), "{why}");
    assert_eq!(read(&odds, &l), now, "nothing changed");
    odds.set(&mut l, 3, Chance::Percent(20.0)).unwrap();
    assert_eq!(read(&odds, &l)[3], "20% of 2");
}

#[test]
fn a_weight_is_a_share_of_all_and_only_it_changes() {
    let odds = odds(&json!({ "in": "w", "as": "weights" }));
    let mut l = list("[{ w = 10000 }, { w = 30000 }]");
    assert_eq!(read(&odds, &l), ["25%", "75%"]);
    odds.set(&mut l, 0, Chance::Percent(50.0)).unwrap();
    assert_eq!(l, list("[{ w = 30000 }, { w = 30000 }]"));
    let mut small = list("[{ w = 1 }, { w = 2 }]");
    let why = odds.set(&mut small, 0, Chance::Percent(5.0)).unwrap_err();
    assert!(why.contains("nearest is 0%"), "{why}");
    assert!(odds.set(&mut small, 0, Chance::Percent(100.0)).is_err());
}

#[test]
fn a_percentage_is_read_as_people_type_it() {
    let of = |t: &str| Chance::read(t).ok();
    assert_eq!(of("25"), Some(Chance::Percent(25.0)));
    assert_eq!(of(" 2,5 % "), Some(Chance::Percent(2.5)));
    assert_eq!(of("always"), Some(Chance::Always));
    for none in ["", "0", "-1", "101", "x"] {
        assert_eq!(of(none), None, "{none}");
    }
    assert_eq!(percent(12.5), "12.5%");
    assert_eq!(percent(0.0625), "0.0625%");
    assert_eq!(percent(0.000_001), "< 0.0001%");
}
