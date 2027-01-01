//! The rules of the game a month is played by: read, looked for and changed.

use egui::Key;
use lyceum_annals::laws;
use lyceum_desk::{Page, Rules};

use crate::small::{
    at, got, on_file, open, reads, rest, ruled, write, Scratch, Window, FORGED, HARVESTED,
};

/// The rows of the rules, which stand by their sorts and their names: the first is the most wares.
const NEW_CRAFTS: usize = 2;
const TRADE: usize = 3;
const HAGGLING: usize = 4;

/// What the rule `name` is in each month, with the changes in.
fn law(w: &Window, name: &str) -> [String; 4] {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = laws::all(&view);
    let law = all.iter().find(|l| l.name == name).expect("a rule");
    [0, 1, 2, 3].map(|at| {
        let v = law.at(at).value.map(lyceum_annals::Val::to_toml);
        v.map_or_else(String::new, |v| v.to_string())
    })
}

/// `text` typed for the rule in the row `row`, in the month of the forge.
fn type_in(w: &mut Window, row: usize, text: &str) {
    let cell = format!("Jan 2001, row {row}");
    w.click(cell.as_str()).type_text(text).key(Key::Enter);
    rest(w);
}

fn open_ruled(s: &Scratch, own: bool) -> Window {
    write(s);
    ruled(s, own);
    open(s)
}

#[test]
fn a_month_says_how_many_rules_it_changed_and_shows_them() {
    let s = Scratch::new();
    let mut w = open_ruled(&s, true);
    at(&mut w, FORGED, &Page::Month);
    assert!(!w
        .names()
        .iter()
        .any(|n| n.contains("era features / rules changed")));
    at(&mut w, HARVESTED, &Page::Month);
    w.click("2 era features / rules changed");
    rest(&mut w);
    assert!(w.has("Trade") && w.has("Haggling"));
    assert!(!w.has("New crafts"));
    // Words, not what the rows write.
    assert!(w.has("Hard haggling") && w.has("yes"));
}

#[test]
fn the_world_says_how_it_knows_that_a_patch_turned_a_system() {
    let s = Scratch::new();
    let w = open_ruled(&s, true);
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let known = |name: &str| {
        let law = laws::called(&view, name);
        let known = |s| laws::known(view.annals, name, s).cloned();
        law.steps.iter().map(known).collect::<Vec<_>>()
    };
    let harvest = laws::Known {
        sure: "dated".to_owned(),
        page: "https://example.org/harvest".to_owned(),
        notes: "The market opens.".to_owned(),
    };
    assert_eq!(known("features.trade"), [None, Some(harvest)]);
    assert_eq!(known("features.new_crafts"), [None]);
    assert!(known("formulas.haggling").iter().all(Option::is_none));
}

#[test]
fn a_rule_typed_holds_until_the_world_has_news_of_it() {
    for own in [true, false] {
        let s = Scratch::new();
        let mut w = open_ruled(&s, own);
        at(&mut w, FORGED, &Page::Game(Rules::All));
        assert_eq!(
            law(&w, "features.trade"),
            ["false", "false", "true", "true"]
        );
        type_in(&mut w, TRADE, "yes");
        // The patch turns it on by itself a month later: there the world's own row stops saying it.
        assert_eq!(law(&w, "features.trade"), ["false", "true", "true", "true"]);
        let says = |at| reads(&w, "rules", "features.trade", at).map(|v| v.to_string());
        assert_eq!(
            [0, 1, 2, 3].map(says),
            [None, Some("true".into()), None, None]
        );
        // How people haggle the harvest's own rows say.
        type_in(&mut w, HAGGLING, "hard");
        let hard = "\"hard\"";
        assert_eq!(law(&w, "formulas.haggling"), ["\"none\"", hard, hard, hard]);
        // One nothing says anything of again is so for good.
        type_in(&mut w, NEW_CRAFTS, "yes");
        assert_eq!(
            law(&w, "features.new_crafts"),
            ["false", "true", "true", "true"]
        );
        // As it was before is no change.
        let says = |w: &Window| {
            let room = w.app().room().expect("the world is open");
            room.picture().work.text().contains("new_crafts")
        };
        assert!(says(&w));
        type_in(&mut w, NEW_CRAFTS, "no");
        assert!(!says(&w));
        assert_eq!(law(&w, "features.new_crafts"), ["false"; 4]);
    }
}

#[test]
fn a_rule_typed_holds_past_a_world_on_file_and_says_where_it_ends() {
    let s = Scratch::new();
    write(&s);
    ruled(&s, true);
    on_file(&s);
    got(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Game(Rules::All));
    // That file has no word on what the game is played by: it is the server's own from there on.
    assert_eq!(law(&w, "most_wares"), ["12", "12", "10", "10"]);
    type_in(&mut w, NEW_CRAFTS, "yes");
    assert_eq!(
        law(&w, "features.new_crafts"),
        ["false", "true", "true", "true"]
    );
    assert!(w.has("Applies in all later months."), "{:?}", w.names());
    // The patch brings trade by itself. All that is said of when the change ends says that.
    type_in(&mut w, TRADE, "yes");
    let ends = "Applies until February 2001, when the game changes it to yes.";
    assert!(w.has(ends), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Changes);
    assert!(w.has("1 entry · applies until February 2001, when this change ends"));
    w.click("The world's rules: Features: trade");
    rest(&mut w);
    assert!(w.has("1 entry until February 2001, when the change ends"));
    assert!(w.has("the game changes it to yes"), "{:?}", w.names());
}

#[test]
fn what_nobody_says_anything_of_is_there_for_who_looks_for_it() {
    let s = Scratch::new();
    let mut w = open_ruled(&s, true);
    at(&mut w, HARVESTED, &Page::Game(Rules::All));
    assert!(!w.has("Greeting"));
    w.click("Search rules").type_text("greet");
    rest(&mut w);
    assert!(w.has("Greeting") && !w.has("Trade"));
}
