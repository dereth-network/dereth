//! Someone sent a change. Whoever keeps the world opens it, sees what it does and what is lost,
//! takes some of it and leaves the rest with a word, writes it into the world and answers; and
//! whoever sent it reads the answer.

use std::path::PathBuf;

use egui::{Key, Modifiers};
use lyceum_annals::change::{About, Terms};
use lyceum_annals::timeline::Seen;
use lyceum_annals::{script, Answer, Change, Far, Read as _, Say, Work};
use lyceum_desk::{Desk, Opening, Page};

use crate::small::{
    acts, at, damage, explain, open, open_as, opening, opening_characters, press, put, read, reads,
    rest, seven, write, Scratch, Window, FORGED,
};

/// What is sent in most of these.
const BLADES: &str = "\
in January 2001
see https://example.org/the-notes

# Sharper blades
for kind:thing type = Blade
because the smiths say so
Damage + 1

# A hammer
new thing 40 like thing 1
because one was in the picture
Name = Hammer
Damage = 3

# The smith has no axes any more
for thing 3
Wares: remove { class = 1 }
";

/// The file of the change `text` says, made over the world in `s` by someone else.
pub fn made(s: &Scratch, text: &str, about: About) -> Vec<u8> {
    let annals = read(s, &Far::default()).expect("the world");
    let mut work = Work::by(&about.credit);
    script::add(&annals, &mut work, None, text).expect("the changes");
    let change = Change::of(&annals, &work, about);
    change.file().expect("a file")
}

pub fn about(title: &str) -> About {
    About {
        id: "wc-1".to_owned(),
        revision: 1,
        title: title.to_owned(),
        credit: "Ada".to_owned(),
        commit: "0123456789abcdef".to_owned(),
        terms: Some(Terms {
            license: "MIT".to_owned(),
            text: "I may contribute this change.".to_owned(),
            agreed: "2020-02-02".to_owned(),
        }),
        ..About::default()
    }
}

/// A file that someone sent, where such files are.
pub fn came(s: &Scratch, name: &str, bytes: &[u8]) -> PathBuf {
    let folder = s.path().join("came");
    std::fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join(name);
    std::fs::write(&path, bytes).expect("the file");
    path
}

/// The world in `s` with what `text` says opened as someone else's.
fn sent(s: &Scratch, text: &str) -> Window {
    sent_to(s, text, opening(s))
}

/// The same, opened as `opening` says.
fn sent_to(s: &Scratch, text: &str, opening: Opening) -> Window {
    write(s);
    let file = made(s, text, about("Blades"));
    let path = came(s, "blades.world-change.zip", &file);
    let mut w = open_as(Opening {
        file: Some(path),
        ..opening
    });
    rest(&mut w);
    w
}

/// The line of the review that begins so.
pub fn line(w: &Window, begins: &str) -> String {
    let names = w.names();
    let found = names.iter().find(|n| n.starts_with(begins));
    found
        .unwrap_or_else(|| panic!("{begins:?} isn't in {names:?}"))
        .clone()
}

pub fn go(w: &mut Window, begins: &str) {
    let name = line(w, begins);
    w.click(name.as_str());
    rest(w);
}

/// How many verdicts there are of each change.
pub fn said(w: &Window) -> Vec<Vec<(Say, usize)>> {
    let room = w.app().room().expect("the world is open");
    let of = |a: &lyceum_annals::Act| {
        let all = a.verdicts.iter();
        all.map(|v| (v.say, v.things.len())).collect()
    };
    room.picture().work.acts().map(of).collect()
}

pub fn room(w: &Window) -> &lyceum_desk::Room {
    w.app().room().expect("the world is open")
}

#[test]
fn what_was_sent_is_read_from_what_is_lost_on() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    assert_eq!(
        room(&w).at(),
        FORGED,
        "it begins in the month of the change"
    );
    assert!(w.has("By Ada (not verified) · based on world version 012345678"));
    assert!(w.has("Nothing decided yet"));
    w.resize([1600, 2000], 1.0);
    rest(&mut w);
    let place = |begins: &str| w.all(&line(&w, begins))[0].min.y;
    let lines = [
        "Everything: Blades",
        "Removed or unused",
        "Ada the Smith (thing 3) loses entries from Wares",
        "Changes",
        "Sharper blades",
        "A hammer",
        "The smith has no axes any more",
        "Related but not changed",
        "How long changes last",
    ];
    let places = lines.map(place);
    assert!(places.is_sorted(), "{places:?}");
}

#[test]
fn what_is_done_to_what_characters_are_made_from_is_said_first_and_whether_it_gives_powers() {
    let change = "in January 2001\n\n\
                  # Blades\nfor thing 1\nDamage = 9\nStuck = true\n\n\
                  # A sword\nfor thing 2\nDamage = 11\n\n\
                  # The smith\nfor thing 3\nStuck = true\n";
    let s = Scratch::new();
    let mut w = sent_to(&s, change, opening_characters(&s));
    w.resize([1600, 2000], 1.0);
    rest(&mut w);
    let player = "Short Axe (thing 1): gives new player characters special powers";
    let staff = "Long Sword (thing 2): new staff characters are made from this";
    let order = [
        "Everything: Blades",
        "Player characters",
        player,
        staff,
        "Changes",
    ];
    let places = order.map(|begins| w.all(&line(&w, begins))[0].min.y);
    assert!(places.is_sorted(), "{places:?}");
    let names = w.names();
    for more in [
        "Turns on Bool: Stuck. Changes Int: Damage. In January 2001",
        "Changes Int: Damage. In January 2001",
    ] {
        assert!(names.iter().any(|n| n.ends_with(more)), "{names:?}");
    }
    // Nobody is made from the smith.
    let lines = names
        .iter()
        .filter(|n| n.contains(" characters ") && n.contains("thing "));
    assert_eq!(lines.count(), 2, "{names:?}");

    // Where nothing is changed of what they are made from, nothing is said of it.
    let s = Scratch::new();
    let change = "in January 2001\n\n# The smith\nfor thing 3\nStuck = true\n";
    let w = sent_to(&s, change, opening_characters(&s));
    assert!(!w.names().iter().any(|n| n.contains("characters")));
}

#[test]
fn a_line_is_taken_left_or_asked_and_the_next_is_gone_to() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
    go(&mut w, "Sharper blades");
    w.key(Key::A);
    rest(&mut w);
    assert_eq!(said(&w), [vec![(Say::Take, 0)], vec![], vec![]]);
    assert!(w.has("1 of 3 changes decided"), "{:?}", w.names());
    // It went on to the hammer, which is left, and is told why with nothing pressed between.
    w.key(Key::R)
        .type_text("There is one already.")
        .key(Key::Enter);
    rest(&mut w);
    let view = room(&w).picture().view();
    let hammer = view.item("thing 40").map(|i| view.state(i, FORGED).present);
    assert_ne!(hammer, Some(true), "it isn't in the world");
    w.key(Key::Q).type_text("Who has them now?").key(Key::Enter);
    rest(&mut w);
    assert_eq!(
        said(&w),
        [
            vec![(Say::Take, 0)],
            vec![(Say::Leave, 0)],
            vec![(Say::Ask, 0)]
        ]
    );
    let work = &room(&w).picture().work;
    let why = |n: usize| {
        work.act(n)
            .and_then(|a| a.verdicts.whole())
            .map(|v| v.why.clone())
    };
    assert_eq!(
        [why(1), why(2)].map(Option::unwrap_or_default),
        ["There is one already.", "Who has them now?"]
    );
    let words = "All decided: 1 accepted, 1 rejected, 1 asked about";
    assert!(w.has(words), "{:?}", w.names());
    // What the page tells of is what was sent, whatever is said of it.
    line(&w, "Ada the Smith (thing 3) loses entries from Wares");
    // And all of it can be undone.
    for _ in 0..5 {
        w.key_with(Modifiers::COMMAND, Key::Z);
        rest(&mut w);
    }
    assert!(w.has("Nothing decided yet"), "{:?}", w.names());
    assert_eq!(said(&w), [const { vec![] }; 3]);
}

/// Back from another page the list has the keys again, where it was left.
#[test]
fn whoever_comes_back_to_a_review_goes_on_with_its_keys() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    go(&mut w, "Sharper blades");
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.key_with(Modifiers::ALT, Key::ArrowLeft);
    rest(&mut w);
    w.key(Key::A);
    rest(&mut w);
    assert_eq!(said(&w), [vec![(Say::Take, 0)], vec![], vec![]]);
    // The next line is gone to, and arrows go on from there.
    w.key(Key::ArrowDown).key(Key::A);
    rest(&mut w);
    assert_eq!(
        said(&w),
        [vec![(Say::Take, 0)], vec![], vec![(Say::Take, 0)]]
    );
}

#[test]
fn one_thing_and_one_value_are_decided_in_the_table() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    go(&mut w, "Sharper blades");
    let at_the_right = |w: &Window| {
        let view = room(w).picture().view();
        room(w).thing().map(|t| view.item_name(t).to_owned())
    };
    // The short axe, as a whole.
    w.click("Name, row 1");
    rest(&mut w);
    assert_eq!(at_the_right(&w).as_deref(), Some("thing 1"));
    w.key(Key::R).type_text("Not this one.");
    w.key(Key::Enter);
    rest(&mut w);
    // The next is gone to, here and at the right.
    assert_eq!(at_the_right(&w).as_deref(), Some("thing 2"));
    assert_eq!(damage(&w, "thing 1"), [4, 6, 6, 6].map(Some));
    assert_eq!(damage(&w, "thing 2")[FORGED], Some(10));
    // Of the next only its damage is asked.
    w.click("Int: Damage, row 2")
        .key(Key::Q)
        .type_text("So much?");
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 2")[FORGED], Some(9));
    let work = &room(&w).picture().work;
    let all = &work.act(0).expect("the first").verdicts;
    assert_eq!(all.own("thing 1", None).map(|v| v.say), Some(Say::Leave));
    let own = all.own("thing 2", Some("int.Damage"));
    assert_eq!(
        own.map(|v| (v.say, v.why.as_str())),
        Some((Say::Ask, "So much?"))
    );
    // Taking the rest takes neither.
    press(&mut w, "Accept the Rest");
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(6));
    assert_eq!(damage(&w, "thing 2")[FORGED], Some(9));
    assert!(w.has("All decided: 2 accepted, 1 mixed"), "{:?}", w.names());
    // With Shift all of the line is, whatever was said of some of it.
    go(&mut w, "Sharper blades");
    w.key(Key::A);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(6), "{:?}", w.names());
    w.key_with(Modifiers::SHIFT, Key::A);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(7));
    assert_eq!(damage(&w, "thing 2")[FORGED], Some(10));
}

#[test]
fn a_value_can_be_taken_as_another() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    press(&mut w, "Accept the Rest");
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Damage, row 3").type_text("9").key(Key::Enter);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Review);
    go(&mut w, "Sharper blades");
    assert!(w.has("6 → 9"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    assert!(says(&w, "Damage: 9, sent as 7"), "{:?}", w.names());
}

/// The smith goes on selling what is no more.
const NO_SWORD: &str = "\
in January 2001
# No swords any more
for thing 2
because nobody wants them
take it out

# A hammer
new thing 40 like thing 1
because one was in the picture
Name = Hammer
";

#[test]
fn what_the_server_would_refuse_is_said_before_it_is_written() {
    let s = Scratch::new();
    let mut w = sent(&s, NO_SWORD);
    press(&mut w, "Accept the Rest");
    at(&mut w, FORGED, &Page::Send);
    let refused = "The server can't load the world because of it.";
    assert!(says(&w, refused), "{:?}", w.names());
    assert!(
        says(&w, "After this merge the server can't load the world"),
        "{:?}",
        w.names()
    );
    // It can be written all the same, when it is meant.
    press(&mut w, "Merge into World…");
    assert!(w.has("Merge Anyway") && !w.has("Merge"), "{:?}", w.names());
    // Where it is wrong stands apart from what may be so.
    press(&mut w, "Show");
    assert!(
        says(&w, "Errors that stop the server from loading"),
        "{:?}",
        w.names()
    );
    // Left, there is nothing to refuse.
    at(&mut w, FORGED, &Page::Review);
    go(&mut w, "No swords any more");
    w.key_with(Modifiers::SHIFT, Key::R).key(Key::Enter);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Send);
    assert!(!says(&w, "can't load"), "{:?}", w.names());
}

/// The third says otherwise of all that the first does, and the second makes more of what the last
/// one brings.
const OVER: &str = "\
in January 2001
# Dearer axes
for thing 1
Value = 11

# A hammer
new thing 40 like thing 1
Name = Hammer

# Axes for a song
for thing 1
Value = 2

# The hammer hits hard
for kind:thing name = Hammer
Damage = 20
";

#[test]
fn a_change_of_what_another_brings_is_looked_at_and_one_without_effect_asks_nothing() {
    let s = Scratch::new();
    let mut w = sent(&s, OVER);
    assert!(says(&w, "No effect"), "{:?}", w.names());
    for begins in ["A hammer", "Axes for a song", "The hammer hits hard"] {
        go(&mut w, begins);
        w.key_with(Modifiers::SHIFT, Key::A);
        rest(&mut w);
    }
    assert!(w.has("All decided: 3 accepted"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    assert!(
        says(&w, "3 changes accepted, 1 with no effect"),
        "{:?}",
        w.names()
    );
    // Without the one that says otherwise of it, the first does something: that is to be decided.
    at(&mut w, FORGED, &Page::Review);
    go(&mut w, "Axes for a song");
    w.key_with(Modifiers::SHIFT, Key::R).key(Key::Enter);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Send);
    assert!(
        says(&w, "1 change isn't fully decided yet"),
        "{:?}",
        w.names()
    );
}

/// The second change is about whatever is a blade when the first is done.
const MOVES: &str = "\
in January 2001
# The axe is a smith
for thing 1
Type = Smith

# Blades hit harder
for kind:thing type = Blade
Damage * 10
";

#[test]
fn leaving_a_part_says_what_it_moves_in_another() {
    let s = Scratch::new();
    let mut w = sent(&s, MOVES);
    let moved = "it now also changes Short Axe (3 entries, 2 when sent)";
    assert!(!says(&w, moved), "{:?}", w.names());
    go(&mut w, "The axe is a smith");
    w.key(Key::R).key(Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(60));
    // It is said when it happens, and stays at the line.
    let news = format!("This affects another change, Blades hit harder: {moved}");
    assert!(says(&w, &news), "{:?}", w.names());
    go(&mut w, "Blades hit harder");
    let words = format!("Because of your other decisions, {moved}.");
    assert!(w.has(&words), "{:?}", w.names());
    w.key(Key::A);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Send);
    assert!(
        says(
            &w,
            "1 change affects different entries than it did when sent"
        ),
        "{:?}",
        w.names()
    );
    let told = "Because of the other decisions, it now also changes Short Axe (thing 1) (3 \
                entries, 2 when sent)";
    assert!(says(&w, told), "{:?}", w.names());
    // Taken after all, it does what it did.
    at(&mut w, FORGED, &Page::Review);
    go(&mut w, "The axe is a smith");
    w.key_with(Modifiers::SHIFT, Key::A);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(6));
    let news = "Blades hit harder has its original effect again";
    assert!(w.has(news), "{:?}", w.names());
    w.click("Blades hit harder");
    rest(&mut w);
    assert!(!says(&w, "your other decisions"), "{:?}", w.names());
}

/// Whether some line of what is shown has `words` in it.
pub fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

#[test]
fn the_world_without_the_change_is_seen_while_a_key_is_held() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    let axe = |w: &Window| (w.has("7"), w.has("6"));
    assert_eq!(axe(&w), (true, false), "{:?}", w.names());
    w.hold_key(Key::F6, true);
    rest(&mut w);
    assert!(w.has("Changes hidden"), "{:?}", w.names());
    assert_eq!(axe(&w), (false, true), "{:?}", w.names());
    // Nothing is changed meanwhile.
    let n = acts(&w);
    w.click("Damage, row 3").type_text("9").key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), n);
    w.hold_key(Key::F6, false);
    rest(&mut w);
    assert_eq!(axe(&w), (true, false), "{:?}", w.names());
}

/// Behaviour: edit-content.review.what-is-accepted-is-merged-and-the-author-gets-an-answer
#[test]
fn a_review_ends_with_the_answer_and_the_change_in_the_world() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    at(&mut w, FORGED, &Page::Send);
    assert!(
        w.has("3 changes aren't fully decided yet"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Merge into World…");
    assert!(!w.has("Merge"));
    at(&mut w, FORGED, &Page::Review);
    go(&mut w, "A hammer");
    w.key(Key::R)
        .type_text("There is one already.")
        .key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Accept the Rest");
    press(&mut w, "Finish Review");
    put(&mut w, "Message", "Thank you!");
    press(&mut w, "Save Review");
    let name = "blades.world-answer.zip";
    assert!(w.has(name), "{:?}", w.names());
    press(&mut w, "Merge into World…");
    w.wait_for("the files to be known", |d: &Desk| !d.is_waiting());
    assert!(
        says(&w, "This will change 3 files in January 2001."),
        "{:?}",
        w.names()
    );
    let message = "January 2001: Blades\n\nNot included: A hammer.\n\nCo-authored-by: Ada\n";
    assert!(w.has(message), "{:?}", w.names());
    w.click("Merge");
    w.wait_for("the world to be read again", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().work.acts().len() == 0)
    });
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
    let hammer = |w: &Window| reads(w, "thing 40", "int.Damage", FORGED);
    assert_eq!(hammer(&w), None);
    let words = format!("Your review is saved as {name}. Send it back to the author.");
    assert!(w.has(&words), "{:?}", w.names());
    // It is over: neither here nor among the other work.
    assert!(!w.has("Sent to you"), "{:?}", w.names());
}

#[test]
fn whoever_sent_it_reads_the_answer() {
    let s = Scratch::new();
    write(&s);
    s.put(
        "small/contributing.toml",
        "form = \"https://example.org/new\"\n",
    );
    // One person changes the axe and sends that.
    let mut w = open(&s);
    seven(&mut w);
    at(&mut w, FORGED, &Page::Send);
    put(&mut w, "Name", "Sharper axes");
    explain(&mut w, "Ada says so");
    press(
        &mut w,
        "I have the right to contribute these changes to this world.",
    );
    press(&mut w, "Save Change File");
    let sent = s.path().join("own/sent").join(room(&w).piece());
    let file = std::fs::read(sent.join("sharper-axes.world-change.zip")).expect("the file");
    drop(w);
    // Another keeps the world, and asks.
    let path = came(&s, "sharper-axes.world-change.zip", &file);
    let mut keeper = open_as(lyceum_desk::Opening {
        folder: Some(s.path().join("keeper")),
        ..opening(&s)
    });
    keeper.drop_file(path);
    keeper.wait_for("the file to be opened", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().theirs.is_some())
    });
    rest(&mut keeper);
    go(&mut keeper, "Everything: Sharper axes");
    keeper
        .key(Key::Q)
        .type_text("Seven? Where?")
        .key(Key::Enter);
    rest(&mut keeper);
    at(&mut keeper, FORGED, &Page::Send);
    press(&mut keeper, "Save Review");
    let got = s.path().join("keeper/got").join(room(&keeper).piece());
    let answer = std::fs::read(got.join("sharper-axes.world-answer.zip")).expect("the answer");
    assert_eq!(Answer::read(&answer).expect("an answer").acts.len(), 1);
    drop(keeper);
    // The first drops it on their window: it is about what they sent.
    let path = came(&s, "sharper-axes.world-answer.zip", &answer);
    let mut w = open(&s);
    w.drop_file(path);
    rest(&mut w);
    assert!(w.has("Review of Sharper axes"), "{:?}", w.names());
    assert!(w.has("Questions for you (1)") && w.has("1 entry asked about"));
    line(&w, "“Seven? Where?”");
    // It is there still when they come back, and a file made after it is newer.
    drop(w);
    let mut w = open(&s);
    press(&mut w, "Review Results");
    assert!(w.has("Questions for you (1)"));
    at(&mut w, FORGED, &Page::Send);
    press(&mut w, "View Review Results");
    assert!(w.has("Questions for you (1)"));
    at(&mut w, FORGED, &Page::Send);
    explain(&mut w, "Ada says so, on page 7");
    press(&mut w, "Save Change File");
    press(&mut w, "Review Results");
    line(&w, "This review is for an earlier version.");
}

#[test]
fn what_someone_sent_is_opened_from_where_such_files_are() {
    let s = Scratch::new();
    write(&s);
    let file = made(&s, BLADES, about("Blades"));
    came(&s, "blades.world-change (1).zip", &file);
    came(&s, "holiday.zip", b"PK");
    let mut w = open(&s);
    seven(&mut w);
    w.key_with(Modifiers::COMMAND, Key::O);
    rest(&mut w);
    assert!(!w.has("holiday.zip"), "{:?}", w.names());
    w.double_click("blades.world-change (1).zip");
    w.wait_for("the file to be opened", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().theirs.is_some())
    });
    rest(&mut w);
    line(&w, "Everything: Blades");
    // Their own work waits beside it, as it was.
    press(&mut w, "1 change in January 2001");
    assert!(acts(&w) == 1 && w.has("Sent to you") && w.has("Blades"));
    // Opened again it is the same review, not another.
    press(&mut w, "Blades");
    go(&mut w, "A hammer");
    w.key(Key::A);
    rest(&mut w);
    let path = s.path().join("came/blades.world-change (1).zip");
    w.drop_file(path);
    rest(&mut w);
    assert_eq!(said(&w)[1], [(Say::Take, 0)]);
}

#[test]
fn a_strangers_link_opens_when_it_is_pressed_and_only_a_page_does() {
    let s = Scratch::new();
    let text = "\
in January 2001
# Sharper blades
for kind:thing type = Blade
because so it was
see https://example.org/page
see file:///C:/Windows/notepad.exe
Damage + 1
";
    let mut w = sent(&s, text);
    go(&mut w, "Sharper blades");
    assert_eq!(w.links(), [""; 0]);
    w.click("file:///C:/Windows/notepad.exe");
    rest(&mut w);
    assert_eq!(w.links(), [""; 0]);
    w.click("https://example.org/page");
    rest(&mut w);
    assert_eq!(w.links(), ["https://example.org/page"]);
}

#[test]
fn a_review_that_nothing_happens_to_is_neither_run_nor_drawn() {
    let s = Scratch::new();
    let mut w = sent(&s, BLADES);
    go(&mut w, "Sharper blades");
    w.wait(5.0);
    let before = w.counts();
    w.wait(60.0);
    assert_eq!((w.counts() - before).run, 0);
}

#[test]
fn a_file_that_cant_be_opened_says_so_and_leaves_all_as_it_is() {
    let s = Scratch::new();
    write(&s);
    let path = came(&s, "bad.world-change.zip", b"PK\x03\x04 and no more");
    let mut w = open(&s);
    seven(&mut w);
    w.drop_file(path);
    rest(&mut w);
    line(&w, "Couldn't open bad.world-change.zip: ");
    assert_eq!((acts(&w), damage(&w, "thing 1")[FORGED]), (1, Some(7)));
    assert!(!w.has("Sent to you"));
}

#[test]
fn what_the_world_has_changed_since_is_a_question_of_its_own() {
    let s = Scratch::new();
    write(&s);
    let text =
        "in January 2001\n# Stronger\nfor thing 1\nbecause so it is\nValue = 11\nDamage = 9\n";
    let _ = text;
    // Said of the thing itself, not by a rule: what it was is known then.
    let mut w = open(&s);
    seven(&mut w);
    at(&mut w, FORGED, &Page::Send);
    put(&mut w, "Name", "Sharper axes");
    press(&mut w, "Save Draft");
    let sent = s.path().join("own/sent").join(room(&w).piece());
    let file = std::fs::read(sent.join("sharper-axes.world-change.zip")).expect("the file");
    drop(w);
    let rows = "[[thing]]\nclass = 1\nint.Damage = 8\n";
    s.put("small/patches/2001-01-forge/packs/own/rows.toml", rows);
    let path = came(&s, "axes.world-change.zip", &file);
    let mut w = open_as(lyceum_desk::Opening {
        folder: Some(s.path().join("keeper")),
        file: Some(path),
        ..opening(&s)
    });
    rest(&mut w);
    let ask = line(
        &w,
        "Short Axe (thing 1): Int: Damage also changed in the world",
    );
    // All of it taken leaves the question.
    press(&mut w, "Accept the Rest");
    let waits = "All decided: 1 accepted. 1 conflict to resolve";
    assert!(w.has(waits), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    assert!(w.has("1 change needs attention"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Review);
    w.click(ask.as_str());
    rest(&mut w);
    assert!(w.has("6") && w.has("7") && w.has("8"), "{:?}", w.names());
    w.key(Key::R).key(Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(8));
    line(&w, "All decided: ");
    at(&mut w, FORGED, &Page::Send);
    assert!(
        w.has("No conflicts with the current world"),
        "{:?}",
        w.names()
    );
}

#[test]
fn what_the_month_itself_brings_and_the_change_takes_out_is_taken_out() {
    let s = Scratch::new();
    write(&s);
    // The month after takes it out, and the one after that has it again.
    let rows =
        "[[thing]]\nclass = 4\ntype = \"Blade\"\nstring.Name = \"Broad Axe\"\nint.Value = 60\n";
    let quiet = "small/patches/2001-03-quiet";
    let patch = s.path().join(quiet).join("patch.toml");
    let patch = std::fs::read_to_string(patch).expect("the month");
    let patch = patch.replace("packs = []", "packs = [\"own\"]");
    s.put(&format!("{quiet}/patch.toml"), &patch);
    s.put(
        &format!("{quiet}/packs/own/pack.toml"),
        "name = \"own\"\nformat_version = 1\n",
    );
    s.put(&format!("{quiet}/packs/own/rows.toml"), rows);
    let text =
        "in January 2001\n# No broad axes\nfor thing 4\nbecause nobody had one\ntake it out\n";
    let file = made(&s, text, about("Axes"));
    let path = came(&s, "axes.world-change.zip", &file);
    let mut w = open_as(lyceum_desk::Opening {
        file: Some(path),
        ..opening(&s)
    });
    rest(&mut w);
    go(&mut w, "No broad axes");
    let item = room(&w).picture().view().item("thing 4").expect("the axe");
    let thing = lyceum_desk::thing::Thing::of(room(&w).picture(), item, FORGED);
    let thing = thing.expect("it is known");
    assert_eq!((thing.seen, thing.month), (Seen::Removed, FORGED));
    // It is told as the month has it on file, not as a later one does.
    assert!(
        w.has("Removed in January 2001, so it can't be edited in this month."),
        "{:?}",
        w.names()
    );
    assert!(w.has("14") && !w.has("60"), "{:?}", w.names());
    assert!(!w.has("Revert to Previous Month"), "{:?}", w.names());
}

#[test]
fn a_line_of_another_month_shows_that_and_there_is_a_way_back() {
    let s = Scratch::new();
    write(&s);
    let text = format!("{BLADES}\n# Dearer swords\nin February 2001\nfor thing 2\nValue = 40\n");
    let file = made(&s, &text, about("Blades"));
    let path = came(&s, "blades.world-change.zip", &file);
    let mut w = open(&s);
    at(&mut w, 3, &Page::Month);
    w.drop_file(path);
    w.wait_for("the file to be opened", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().theirs.is_some())
    });
    rest(&mut w);
    assert!(room(&w).at() == 3 && w.has("Editing"), "{:?}", w.names());
    // Each line is seen in its own month, and the person is told once.
    let told =
        "This change is in January 2001, so you're now viewing that month. Use the link at the \
         top to go back.";
    let back = "Back to March 2001";
    go(&mut w, "A hammer");
    assert_eq!(room(&w).at(), FORGED);
    assert!(
        w.has("Viewing") && w.has(back) && w.has(told),
        "{:?}",
        w.names()
    );
    go(&mut w, "Dearer swords");
    assert!(room(&w).at() == 2 && w.has(back), "{:?}", w.names());
    // They work where they did, also when the world is opened again.
    drop(w);
    let mut w = open(&s);
    assert_eq!(room(&w).at(), 3, "{:?}", w.names());
    go(&mut w, "A hammer");
    press(&mut w, back);
    assert!(
        room(&w).at() == 3 && w.has("Editing") && !w.has(back),
        "{:?}",
        w.names()
    );
    // One that they go to themselves is where they work.
    go(&mut w, "A hammer");
    at(&mut w, 2, &Page::Review);
    assert!(w.has("Editing") && !w.has(back), "{:?}", w.names());
}
