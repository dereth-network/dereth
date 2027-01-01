//! Behaviour: none (tooling: the data files of a world's months)
use std::sync::Arc;

use dereth_datfetch::INCOMPLETE;
use lyceum_dats::{Places, State, Whose};

use crate::toy::{Host, World};

/// The world's files with a way to its captures' host, none of which are at hand.
fn away(world: &World) -> (Places, Arc<Host>) {
    let host = world.host();
    let places = Places {
        captures: Vec::new(),
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    };
    (places, host)
}

/// Behaviour: edit-content.files.nothing-is-downloaded-until-it-is-asked-for
#[test]
fn nothing_is_got_until_a_person_asks_for_it() {
    let world = World::new("dats-asks");
    let (places, host) = away(&world);
    let months = world.months(places);
    let bytes = world.packed("portal-old") + world.packed("cell-old");
    assert_eq!(months.state(0), State::Needs { bytes });
    months.want(&[0, 1, 2, 3, 4]);
    months.wait();
    assert_eq!(
        months.nearest(0).unwrap().1,
        Whose::Pair(dereth_dat::ContainerEra::Classic)
    );
    assert_eq!(host.asked(), 0);
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
    // Two archives, each asked about once and got once.
    assert_eq!(host.asked(), 4);
    // The next month needs only what the first hadn't.
    let bytes = world.packed("portal-new") + world.packed("cell-some");
    assert_eq!(months.state(1), State::Needs { bytes });
    // What was got is read, and isn't kept beside what was read of it.
    // The empty files that keep two programs from getting the same one stay.
    let left = |name: &str| {
        let all = std::fs::read_dir(world.at(name)).unwrap().flatten();
        let locks = |e: &std::fs::DirEntry| e.path().extension().is_some_and(|x| x == "lock");
        all.filter(|e| !locks(e)).count()
    };
    assert_eq!((left("store/got"), left("store/downloads")), (0, 0));
}

#[test]
fn a_month_that_was_got_is_the_one_that_is_made_of_captures_at_hand() {
    let world = World::new("dats-same");
    let (places, _) = away(&world);
    let got = world.months(Places {
        store: world.at("got"),
        ..places
    });
    got.get(2);
    got.wait();
    let made = world.months(world.places());
    made.want(&[2]);
    made.wait();
    let [got, made] = [got, made].map(|m| m.own(2).unwrap().unwrap());
    for file in lyceum_dats::File::ALL {
        assert_eq!(crate::toy::all(&got, file), crate::toy::all(&made, file));
    }
}

#[test]
fn a_capture_s_file_is_found_by_the_archive_s_name_for_it_and_by_its_plain_one() {
    for renamed in [false, true] {
        let mut world = World::new("dats-names");
        let captures = world.at("captures");
        for source in &mut world.catalogue.captures {
            let folder = captures.join(&source.id);
            let theirs = format!("As the archive has it {}", source.file);
            if renamed {
                std::fs::rename(folder.join(&source.file), folder.join(&theirs)).unwrap();
            }
            source.archives[0].files[0].name = theirs;
        }
        let months = world.months(world.places());
        months.want(&[2]);
        months.wait();
        assert!(months.own(2).unwrap().is_some(), "{renamed}");
    }
}

#[test]
fn what_couldnt_be_got_is_said_and_can_be_tried_again() {
    let world = World::new("dats-again");
    let (places, host) = away(&world);
    let months = world.months(places);
    host.lose(true);
    months.get(0);
    months.wait();
    let State::Failed(why) = months.state(0) else {
        panic!("{:?}", months.state(0));
    };
    assert!(!why.is_empty());
    // It isn't tried over and over, nor is another month's trouble this one's.
    assert!(matches!(months.state(4), State::Needs { .. }));
    host.lose(false);
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
}

#[test]
fn a_disk_without_room_costs_no_download() {
    let world = World::new("dats-room");
    let (places, host) = away(&world);
    let months = world.months(places);
    // Where what is read of the captures goes can't be written.
    let versions = world.at("store/records");
    std::fs::create_dir_all(&versions).unwrap();
    months.get(0);
    months.wait();
    assert!(matches!(months.state(0), State::Failed(_)));
    std::fs::remove_dir(&versions).unwrap();
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
    // Two archives, each asked about once and got once.
    assert_eq!(host.asked(), 4);
}

#[test]
fn what_is_stopped_is_got_no_further() {
    let world = World::new("dats-stop");
    let (places, host) = away(&world);
    let months = world.months(places);
    months.get(0);
    months.stop();
    months.wait();
    // However far it was: what is still lacking is lacking, and nobody goes on getting it.
    assert!(!matches!(
        months.state(0),
        State::Getting { .. } | State::Failed(_)
    ));
    let asked = host.asked();
    months.want(&[0]);
    months.wait();
    assert_eq!(host.asked(), asked);
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
}

#[test]
fn a_file_that_isnt_the_capture_it_says_is_never_read() {
    let world = World::new("dats-other");
    // A whole, sound data file, but another's.
    std::fs::copy(world.capture("cell-some"), world.capture("cell-old")).unwrap();
    let host = world.host();
    let months = world.months(Places {
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    });
    months.want(&[0]);
    months.wait();
    let bytes = world.packed("cell-old");
    assert_eq!(months.state(0), State::Needs { bytes });
    // The file is the person's, so it is left where it is.
    assert!(world.capture("cell-old").is_file());
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
}

#[test]
fn a_month_that_was_damaged_is_made_again() {
    let world = World::new("dats-damaged");
    let months = world.months(world.places());
    months.want(&[0]);
    months.wait();
    drop(months);
    let kept: Vec<_> = std::fs::read_dir(world.at("store/months"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(kept.len(), 1);
    std::fs::write(kept[0].path(), b"ly-mont1 and then nonsense").unwrap();
    let months = world.months(world.places());
    // It is found out when it is opened: the nearest there are are shown, and it is made anew.
    assert!(matches!(months.nearest(0).unwrap().1, Whose::Pair(_)));
    assert!(matches!(months.state(0), State::Making { .. }));
    months.want(&[0]);
    months.wait();
    assert_eq!(months.nearest(0).unwrap().1, Whose::Own);
}

#[test]
fn what_another_program_got_meanwhile_is_taken_and_not_got_again() {
    let world = World::new("dats-meanwhile");
    let (places, host) = away(&world);
    let library = world.at("library");
    let captures = library.join("captures");
    let places = Places {
        captures: vec![captures.clone()],
        ..places
    };
    let months = world.months(places);
    std::fs::create_dir_all(&library).unwrap();
    // One is still being written, by whoever gets it.
    let marker = world.at("captures").join("cell-old").join(INCOMPLETE);
    std::fs::write(&marker, "").unwrap();
    std::fs::rename(world.at("captures"), &captures).unwrap();
    months.look_again();
    let bytes = world.packed("cell-old");
    assert_eq!(months.state(0), State::Needs { bytes });
    std::fs::remove_file(captures.join("cell-old").join(INCOMPLETE)).unwrap();
    // Asked for before anyone looked again.
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
    assert_eq!(host.asked(), 0);
    // They are that program's, and stay.
    assert!(captures.join("portal-old").is_dir() && captures.join("cell-old").is_dir());
}

#[test]
fn a_capture_that_doesnt_read_isnt_taken_again() {
    let world = World::new("dats-broken");
    let (places, host) = away(&world);
    let captures = world.at("captures");
    let of_portal = std::fs::read_dir(captures.join("portal-old")).unwrap();
    for file in of_portal {
        std::fs::write(file.unwrap().path(), "no data file").unwrap();
    }
    let places = Places {
        captures: vec![captures],
        ..places
    };
    let months = world.months(places);
    let bytes = world.packed("portal-old");
    months.want(&[0]);
    months.wait();
    for _ in 0..2 {
        assert_eq!(months.state(0), State::Needs { bytes });
        months.look_again();
        months.wait();
    }
    months.get(0);
    months.wait();
    assert_eq!(months.state(0), State::Own);
    assert_eq!(host.asked(), 2);
}
