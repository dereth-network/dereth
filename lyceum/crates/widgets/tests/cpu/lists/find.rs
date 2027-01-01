//! Finding by typing.

use lyceum_widgets::find::Words;

/// The names that fit, the nearest first.
fn found<'a>(typed: &str, names: &[&'a str]) -> Vec<&'a str> {
    let words = Words::new(typed);
    let mut near: Vec<_> = names
        .iter()
        .filter_map(|n| Some((words.distance(n)?, *n)))
        .collect();
    near.sort_by_key(|(d, _)| *d);
    near.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn every_word_has_to_be_there_in_any_order() {
    let names = [
        "Copper Axe",
        "Axe of the Fen",
        "Copper Dagger",
        "Relaxed Ox",
    ];
    assert_eq!(found("axe cop", &names), ["Copper Axe"]);
    assert_eq!(found("FEN", &names), ["Axe of the Fen"]);
    assert_eq!(found("", &names).len(), 4);
    assert_eq!(found("sword", &names), [""; 0]);
}

#[test]
fn a_text_that_begins_with_it_comes_first_and_then_a_word_that_does() {
    let names = ["Relaxed Ox", "Copper Axe", "Axe of the Fen", "Axe"];
    assert_eq!(
        found("axe", &names),
        ["Axe", "Axe of the Fen", "Copper Axe", "Relaxed Ox"]
    );
}

#[test]
fn the_nearest_of_many_names_come_first() {
    let names = ["Relaxed Ox", "Copper Axe", "Fen Hag", "Axe"];
    assert_eq!(Words::new("ax").among(names), [3, 1, 0]);
    assert_eq!(Words::new("").among(names), [0, 1, 2, 3], "as they come");
    assert!(Words::new("sword").among(names).is_empty());
}

#[test]
fn names_that_stand_in_an_order_of_their_own_keep_it() {
    let names = ["March 2003", "May 2003", "Dismay", "May 2004", "June 2003"];
    assert_eq!(Words::new("2003").in_order(names), [0, 1, 4]);
    assert_eq!(Words::new("2003").among(names), [1, 4, 0]);
    // One that begins with it is still before one that only has the letters.
    assert_eq!(Words::new("may").in_order(names), [1, 3, 2]);
}

#[test]
fn quotes_around_words_mean_nothing() {
    assert_eq!(Words::new("\"copper axe\""), Words::new("copper axe"));
    assert_eq!(Words::new("\"cop"), Words::new("cop"));
    assert!(Words::new("\"").is_empty());
}

#[test]
fn the_places_are_where_a_word_begins_if_one_does() {
    let spots = |typed: &str, text: &str| -> Vec<(usize, usize)> {
        let spots = Words::new(typed).spots(text);
        spots.into_iter().map(|r| (r.start, r.end)).collect()
    };
    assert_eq!(spots("ax", "Relax, Axe"), [(7, 9)]);
    assert_eq!(spots("lax", "Relax, Axe"), [(2, 5)]);
    assert_eq!(spots("fen axe", "Axe of the Fen"), [(0, 3), (11, 14)]);
    // One over the other is one place, and letters of more than a byte are counted as such.
    assert_eq!(spots("cop copper", "Copper"), [(0, 6)]);
    assert_eq!(spots("über", "Die ÜBERfahrt"), [(4, 9)]);
}
