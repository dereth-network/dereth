//! What a world's months are called: retail's by their dates, those of a world on a land of its own
//! so that two of one month are told apart.

use lyceum_annals::words::month;
use lyceum_annals::Annals;

use super::drafts::open;
use crate::scratch::Scratch;

const LAND: &str = "[land]\nland_format = 1\nrecipes = \"recipes.tsv\"\n";

/// A world of two patches in one month and one in the next, with `more` in its file.
fn world(more: &str) -> (Scratch, Annals) {
    let s = Scratch::new("names");
    let patches = [
        ("2026-12-dawn", "Dawn", "2026-12-01"),
        ("2026-12-coast", "Coast", "2026-12-20"),
        ("2027-01-frost", "Frost", "2027-01-15"),
    ];
    let list = patches.map(|p| format!("\"{}\"", p.0)).join(", ");
    let head =
        format!("format_version = 1\nkey = \"names\"\npacks = [\"base\"]\nlineage = [{list}]\n");
    s.put("world.toml", &(head + more));
    s.put("base/things.toml", "[[thing]]\nid = 1\nname = \"Bow\"\n");
    let mut after = "";
    for (id, title, date) in patches {
        let text = format!("id = \"{id}\"\ntitle = \"{title}\"\ndate = \"{date}\"\nafter = \"{after}\"\npacks = []\n");
        s.put(&format!("patches/{id}/patch.toml"), &text);
        after = id;
    }
    let a = open(&s);
    (s, a)
}

fn names(a: &Annals) -> Vec<String> {
    a.layers.iter().map(month).collect()
}

#[test]
fn a_world_on_retail_s_land_begins_at_launch_and_goes_by_dates() {
    let (_s, a) = world("");
    let dates = ["Launch", "December 2026", "December 2026", "January 2027"];
    assert_eq!(names(&a), dates);
    assert!(!a.own_land);
}

#[test]
fn a_world_on_its_own_land_begins_at_its_base_and_two_patches_of_a_month_go_by_title() {
    let (_s, a) = world(LAND);
    assert_eq!(names(&a), ["Base", "Dawn", "Coast", "January 2027"]);
    assert!(a.own_land);
    for (said, at) in [
        ("Base", 0),
        ("Launch", 0),
        ("Coast", 2),
        ("2026-12-dawn", 1),
    ] {
        assert_eq!(a.layer_called(said), Ok(at), "{said}");
    }
}

#[test]
fn a_world_that_begins_in_one_on_its_own_land_is_on_that_land_too() {
    let (other, _) = world(LAND);
    let own = Scratch::new("names-own");
    let link = toml::Value::from(other.path().join("world.toml").to_str().unwrap());
    own.put(
        "world.toml",
        &format!("format_version = 1\nkey = \"own\"\nlineage = [\"2027-02-mine\"]\n[from]\nworld = {link}\nkey = \"names\"\nmonth = \"2026-12-coast\"\n"),
    );
    own.put(
        "patches/2027-02-mine/patch.toml",
        "id = \"2027-02-mine\"\ntitle = \"Mine\"\ndate = \"2027-02-01\"\nafter = \"2026-12-coast\"\npacks = []\n",
    );
    let a = open(&own);
    assert_eq!(names(&a), ["Base", "Dawn", "Coast", "February 2027"]);
    assert!(a.own_land);
}
