//! A world that begins at a month of another one: read as a copy of that one would be, and written in
//! its own months alone.

use lyceum_annals::change::About;
use lyceum_annals::repository::home;
use lyceum_annals::save::write;
use lyceum_annals::{Annals, Work};

use super::drafts::open;
use crate::changes::works::{all, at, reads, set, small};
use crate::scratch::Scratch;

/// A new world over the small one's third month, and a whole copy of that one cut there.
fn begun() -> (Scratch, Scratch, Scratch) {
    let (other, _) = small();
    let own = Scratch::new("own");
    let copy = Scratch::new("copy");
    let text = |within: &str| std::fs::read_to_string(other.path().join(within)).unwrap();
    let head =
        text("world.toml").replace("name = \"small\"\n", "key = \"small\"\ntitle = \"Small\"\n");
    other.put("world.toml", &head);
    copy.put("world.toml", &head.replace("2001-04-d", "2001-04-mine"));
    copy.put("base/things.toml", &text("base/things.toml"));
    for id in ["2001-01-a", "2001-02-b", "2001-03-c"] {
        for file in ["patch.toml", "packs/rows/things.toml"] {
            let within = format!("patches/{id}/{file}");
            copy.put(&within, &text(&within));
        }
    }
    let link = toml::Value::from(other.path().join("world.toml").to_str().unwrap());
    own.put(
        "world.toml",
        &format!("format_version = 1\nkey = \"own\"\ntitle = \"Own\"\nlineage = [\"2001-04-mine\"]\n\n[from]\nworld = {link}\nkey = \"small\"\ntitle = \"Small\"\nmonth = \"2001-03-c\"\n"),
    );
    for s in [&own, &copy] {
        s.put(
            "patches/2001-04-mine/patch.toml",
            "id = \"2001-04-mine\"\ntitle = \"Mine\"\ndate = \"2001-04-01\"\nafter = \"2001-03-c\"\npacks = [\"rows\"]\n",
        );
        s.put(
            "patches/2001-04-mine/packs/rows/things.toml",
            "[[thing]]\nid = 2\nint.power = 99\n",
        );
    }
    (other, own, copy)
}

fn work(a: &Annals, month: &str) -> Result<Work, String> {
    let mut w = Work::default();
    w.act_on(a, at(month, set("thing 1", &[("price", Some("3.5"))])))?;
    Ok(w)
}

#[test]
fn it_reads_as_a_copy_of_the_other_world_would_in_every_month() {
    let (_other, own, copy) = begun();
    let (own, copy) = (open(&own), open(&copy));
    let ids = |a: &Annals| a.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&own), ids(&copy));
    let none = Work::default();
    assert_eq!(all(&none.over(&own)), all(&none.over(&copy)));
    let others: Vec<bool> = own.layers.iter().map(|l| l.others).collect();
    assert_eq!(others, [true, true, true, true, false]);
    assert!(copy.layers.iter().all(|l| !l.others));
}

#[test]
fn a_change_goes_into_its_own_month_and_none_into_the_others() {
    let (other, own, _) = begun();
    let a = open(&own);
    let why = work(&a, "2001-03-c").unwrap_err();
    assert_eq!(
        why,
        "2001-03-c (March 2001) belongs to Small. Make the change in Mine (April 2001)"
    );
    let w = work(&a, "2001-04-mine").unwrap();
    let files = w.over(&a).files().unwrap();
    write(&files).unwrap();
    let b = open(&own);
    let none = Work::default();
    assert_eq!(
        reads(&none.over(&b), "thing 1", "price", 4).as_deref(),
        Some("3.5")
    );
    assert_eq!(
        reads(&none.over(&b), "thing 1", "price", 3).as_deref(),
        Some("12.5")
    );
    // The other world is as it was.
    let o = open(&other);
    assert_eq!(
        reads(&none.over(&o), "thing 1", "price", 4).as_deref(),
        Some("12.5")
    );
}

#[test]
fn it_is_known_by_its_own_name_and_credited_to_nobody_until_it_says_so() {
    let (other, own, _) = begun();
    other.put(
        "base/pack.toml",
        "name = \"base\"\nauthors = [\"The Others\"]\n",
    );
    // What its new pack says when a change makes one.
    let (month, patch) = ("2001-04-mine", "patches/2001-04-mine/patch.toml");
    let text = std::fs::read_to_string(own.path().join(patch)).unwrap();
    own.put(patch, &text.replace("[\"rows\"]", "[]"));
    let made = |a: &Annals| {
        let w = work(a, month).unwrap();
        let files = w.over(a).files().unwrap();
        let pack = files.iter().find(|f| f.0.ends_with("pack.toml"));
        pack.unwrap().1.clone().unwrap()
    };
    let a = open(&own);
    let said = made(&a);
    assert!(!said.contains("authors"), "{said}");
    let sent = About::default().sent(&home(&a.world));
    assert_eq!(sent.world, "own");
    let text = std::fs::read_to_string(own.path().join("world.toml")).unwrap();
    own.put("world.toml", &format!("authors = [\"Me\"]\n{text}"));
    let said = made(&open(&own));
    assert!(said.contains("authors = [\"Me\"]"), "{said}");
}
