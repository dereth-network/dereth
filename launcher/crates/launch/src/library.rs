//! The library: the one retail client, and the dat sets.
//!
//! The player points the launcher at folders. A folder holding `acclient.exe` becomes the retail
//! client (there is only ever one: a second replaces the first), a folder holding the four later
//! dats becomes a Modern set, and one holding `portal.dat` and `cell.dat` a Classic set, whichever
//! year's pair it is; the Dereth client can be given any of them, a Classic set on the worlds
//! whose era its iterations suit ([`crate::choices::pair_suits`]). A retail install is usually a
//! client and a Modern set: its dats go into the library too, so the Dereth client can use them. A
//! folder may hold both kinds of set.
//!
//! The Dereth client is not added: it ships beside the launcher, and [`dereth_client`] reads it.
//!
//! Auberean's realm has a library of its own, kept apart in the same file
//! ([`crate::state::AubereanSettings`]): the retail client `AC2client.exe` and Asheron's Call 2's
//! data sets, read by [`crate::auberean::read_folder`] and added here by the same rules.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::datset::{
    scan_classic_dir, scan_dir, DatOrigin, DatRole, DatSet, SetKind, CLASSIC_FILES, SHARED_SET_ID,
};
use crate::install::{identify_dereth, identify_retail, Installation};
use crate::state::LauncherState;
use crate::world::Game;

/// What a folder the player pointed at holds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FolderFind {
    /// Which game's library the folder was read for: Asheron's Call's (`acclient.exe`, Modern and
    /// Classic sets) or Asheron's Call 2's (`AC2client.exe`, its one kind of set).
    #[serde(default)]
    pub game: Game,
    pub folder: String,
    /// A retail client, when the folder holds `acclient.exe`.
    pub retail: Option<Installation>,
    /// The Modern set, when the folder holds any of the four later dats.
    pub dats: Option<DatSet>,
    /// The Classic set, when the folder holds both `portal.dat` and `cell.dat`.
    #[serde(default)]
    pub classic: Option<DatSet>,
    pub error: Option<String>,
}

/// Read a folder: whether it holds the retail client, and which dats. A download the launcher has
/// not finished holds neither, whatever is in it so far.
pub fn read_folder(path: &Path, state: &LauncherState) -> FolderFind {
    if path.join(crate::downloads::INCOMPLETE).exists() {
        return FolderFind {
            game: Game::Dereth,
            folder: path.display().to_string(),
            retail: None,
            dats: None,
            classic: None,
            error: Some("This folder is a download that did not finish.".into()),
        };
    }
    let retail = identify_retail(path, "retail").ok();
    let files = scan_dir(path);
    // A Modern set is the portal, cell and language files, with the high-resolution file when it
    // has one (the client plays without it); a Classic set both of its pair.
    let modern_missing: Vec<&str> = DatRole::ALL
        .iter()
        .filter(|r| **r != DatRole::Highres && !files.iter().any(|f| f.role == **r))
        .map(|r| r.file_name())
        .collect();
    let classic_files = scan_classic_dir(path);
    let classic_missing: Vec<&str> = CLASSIC_FILES
        .iter()
        .filter(|(r, _)| !classic_files.iter().any(|f| f.role == *r))
        .map(|(_, name)| *name)
        .collect();
    let dats = modern_missing.is_empty().then(|| DatSet {
        id: state.new_id("d"),
        path: path.to_path_buf(),
        kind: SetKind::Modern,
        origin: DatOrigin::Unassigned,
        files: files.clone(),
        last_patched_by_server: None,
        created_by_launcher: false,
    });
    let classic = classic_missing.is_empty().then(|| DatSet {
        // Its own prefix, so it never takes the Modern set's id from the same reading.
        id: state.new_id("c"),
        path: path.to_path_buf(),
        kind: SetKind::Classic,
        origin: DatOrigin::Unassigned,
        files: classic_files.clone(),
        last_patched_by_server: None,
        created_by_launcher: false,
    });
    // What is wrong with the data files, when no whole set of either kind is here: a part of a
    // set names what it lacks. The retail client is not spoken of: whether one is wanted is the
    // front end's to say.
    let error = (dats.is_none() && classic.is_none()).then(|| {
        if !files.is_empty() {
            format!(
                "This folder has only some of the Modern data files: {} {} missing.",
                modern_missing.join(", "),
                if modern_missing.len() == 1 {
                    "is"
                } else {
                    "are"
                }
            )
        } else if !classic_files.is_empty() {
            format!(
                "This folder has {} but no {}: Classic data files come as a pair.",
                classic_files[0].file_name,
                classic_missing.join(", ")
            )
        } else {
            "No data files in this folder: a Modern set is client_portal.dat, client_cell_1.dat \
             and client_local_English.dat (with client_highres.dat when there is one), a \
             Classic set portal.dat and cell.dat."
                .to_owned()
        }
    });
    FolderFind {
        game: Game::Dereth,
        folder: path.display().to_string(),
        retail,
        dats,
        classic,
        error,
    }
}

/// Add what a folder held to the library of the game it was read for ([`FolderFind::game`]). Its
/// retail client replaces the one before; its sets join the library, or update the set of the same
/// kind already there for the same folder. The first set of each kind added is that kind's
/// default; the player can make another one the default later
/// ([`LauncherState::set_default_set`]).
pub fn add_find(s: &mut LauncherState, find: FolderFind) {
    let game = find.game;
    if let Some(retail) = find.retail {
        *s.retail_mut(game) = Some(retail);
    }
    for mut set in find.dats.into_iter().chain(find.classic) {
        let same = |d: &DatSet| d.path == set.path && d.kind == set.kind;
        if let Some(existing) = s.sets(game).iter().find(|d| same(d)) {
            set.id = existing.id.clone();
            set.origin = existing.origin.clone();
        } else {
            // Ids come from the folder's reading; one taken since (by the other kind's set from
            // the same reading, say) is replaced.
            if s.sets(game).iter().any(|d| d.id == set.id) {
                set.id = s.new_id(match set.kind {
                    SetKind::Classic => "c",
                    SetKind::Modern => "d",
                    SetKind::Auberean => "a",
                });
            }
            if !s
                .sets(game)
                .iter()
                .any(|d| d.kind == set.kind && d.origin == DatOrigin::Shared)
            {
                set.origin = DatOrigin::Shared;
                if set.kind == SetKind::Modern && s.dat_set(SHARED_SET_ID).is_none() {
                    set.id = SHARED_SET_ID.into();
                }
            }
        }
        let sets = s.sets_mut(game);
        sets.retain(|d| !same(d));
        let id = set.id.clone();
        sets.push(set);
        // A set removed before and added again is the same set to what was saved with it.
        s.reclaim(&id);
    }
}

/// The Dereth client at `exe`, if it is there. `recorded` is the version the launcher noted when it
/// copied or downloaded that program, which names a client that carries no version of its own.
pub fn dereth_client(exe: &Path, recorded: Option<&str>) -> Option<Installation> {
    identify_dereth(exe)
        .ok()
        .map(|d| d.or_recorded_version(recorded))
}

/// The retail client's own dats, as a set, for the check: a retail client plays with nothing else.
pub fn retail_dats(retail: &Installation) -> DatSet {
    DatSet {
        id: "retail".into(),
        path: retail.path.clone(),
        kind: SetKind::Modern,
        origin: DatOrigin::Unassigned,
        files: scan_dir(&retail.path),
        last_patched_by_server: None,
        created_by_launcher: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datset::tests::{fake_set, tmp};
    use crate::datset::Iterations;
    use crate::install::ClientKind;

    #[test]
    fn a_retail_folder_becomes_the_retail_client_and_its_dats_the_shared_set() {
        let d = tmp("lib-retail");
        fake_set(&d, Iterations::END_OF_RETAIL);
        std::fs::write(d.join("acclient.exe"), b"MZ").unwrap();
        let mut s = LauncherState::default();
        let find = read_folder(&d, &s);
        assert_eq!(
            find.retail.as_ref().map(|r| r.kind),
            Some(ClientKind::Retail)
        );
        add_find(&mut s, find);
        assert_eq!(s.retail.as_ref().unwrap().path, d);
        assert_eq!(s.shared_set().unwrap().path, d);

        // Adding the same folder again changes nothing but refreshes it.
        let again = read_folder(&d, &s);
        add_find(&mut s, again);
        assert_eq!(s.dat_sets.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A folder the launcher is still downloading into, or one a download left unfinished, is
    /// neither a retail client nor a set, whatever it holds so far.
    #[test]
    fn an_unfinished_download_is_not_read_as_an_install() {
        let d = tmp("lib-unfinished");
        fake_set(&d, Iterations::END_OF_RETAIL);
        std::fs::write(d.join("acclient.exe"), b"MZ").unwrap();
        std::fs::write(d.join(crate::downloads::INCOMPLETE), b"").unwrap();
        let find = read_folder(&d, &LauncherState::default());
        assert!(find.retail.is_none() && find.dats.is_none() && find.classic.is_none());
        assert!(find.error.unwrap().contains("did not finish"));
        std::fs::remove_file(d.join(crate::downloads::INCOMPLETE)).unwrap();
        assert!(read_folder(&d, &LauncherState::default()).retail.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_modern_folder_without_the_high_resolution_file_is_still_a_set() {
        let d = tmp("lib-no-highres");
        fake_set(
            &d,
            Iterations {
                highres: None,
                ..Iterations::END_OF_RETAIL
            },
        );
        let s = LauncherState::default();
        let find = read_folder(&d, &s);
        assert!(find.error.is_none(), "{:?}", find.error);
        let set = find.dats.expect("a Modern set");
        assert!(set.files.iter().all(|f| f.role != DatRole::Highres));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn there_is_only_ever_one_retail_client() {
        let (a, b) = (tmp("lib-a"), tmp("lib-b"));
        let mut s = LauncherState::default();
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("acclient.exe"), b"MZ").unwrap();
            let find = read_folder(d, &s);
            add_find(&mut s, find);
        }
        assert_eq!(s.retail.as_ref().unwrap().path, b);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// A set removed and added again with the same files takes its place in what was saved with
    /// it, and one with other files does not.
    #[test]
    fn a_set_added_again_with_the_same_files_takes_the_removed_ones_place() {
        let (a, b) = (tmp("lib-again-a"), tmp("lib-again-b"));
        fake_set(&a, Iterations::END_OF_RETAIL);
        let older = Iterations {
            portal: Some(2000),
            ..Iterations::END_OF_RETAIL
        };
        fake_set(&b, older);
        let mut s = LauncherState::default();
        let find = read_folder(&a, &s);
        add_find(&mut s, find);
        let id = s.dat_sets[0].id.clone();
        s.favourites.push(crate::state::Favourite {
            id: "f1".into(),
            name: None,
            world_slug: "w".into(),
            account: "p".into(),
            client: crate::install::ClientKind::Dereth,
            dat_set_id: Some(id.clone()),
            classic_set_id: None,
        });
        s.remove_set(&id);
        assert_eq!(s.forgotten_sets.len(), 1);
        // Other files are another set: what was saved stays as it was.
        let find = read_folder(&b, &s);
        add_find(&mut s, find);
        assert_eq!(s.favourites[0].dat_set_id.as_deref(), Some(id.as_str()));
        // The same files, from another folder, are the set removed.
        let copy = tmp("lib-again-copy");
        fake_set(&copy, Iterations::END_OF_RETAIL);
        let find = read_folder(&copy, &s);
        add_find(&mut s, find);
        let again = s
            .dat_sets
            .iter()
            .find(|d| d.path == copy)
            .unwrap()
            .id
            .clone();
        assert_ne!(again, id);
        assert_eq!(s.favourites[0].dat_set_id.as_deref(), Some(again.as_str()));
        assert!(s.forgotten_sets.is_empty(), "taken once");
        for d in [a, b, copy] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_1999_pair_and_a_2005_pair_are_both_classic_sets_each_offered_to_its_own_worlds() {
        use crate::dat::testdat::pre_tod;
        let (old, feb) = (tmp("lib-original"), tmp("lib-feb2005"));
        for (d, portal, cell) in [(&old, 105, 67), (&feb, 2112, 1593)] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("portal.dat"), pre_tod(false, portal)).unwrap();
            std::fs::write(d.join("cell.dat"), pre_tod(true, cell)).unwrap();
        }
        let mut s = LauncherState::default();
        let find = read_folder(&old, &s);
        let c = find.classic.as_ref().unwrap();
        assert_eq!(c.kind, SetKind::Classic);
        assert_eq!(c.pair(), Some(crate::datset::ClassicPair::Of1999));
        add_find(&mut s, find);
        let find = read_folder(&feb, &s);
        let c = find.classic.as_ref().unwrap();
        assert_eq!(c.kind, SetKind::Classic);
        assert_eq!(c.pair(), Some(crate::datset::ClassicPair::February2005));
        add_find(&mut s, find);
        assert_eq!(s.default_set(SetKind::Classic).unwrap().path, old);
        let mut w = crate::world::World::new("w", "W");
        let offered = |w: &crate::world::World| {
            crate::choices::classic_sets_for(&s, w)
                .into_iter()
                .map(|d| d.path)
                .collect::<Vec<_>>()
        };
        w.era = Some("launch".into());
        assert_eq!(offered(&w), std::slice::from_ref(&feb));
        w.era = Some("infiltration".into());
        assert_eq!(offered(&w), std::slice::from_ref(&feb));
        w.era = Some("launch".into());
        w.relayed = true;
        assert_eq!(offered(&w), std::slice::from_ref(&old));
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(&feb);
    }

    #[test]
    fn a_classic_pair_is_a_classic_set_with_its_own_default_beside_a_modern_one() {
        let d = tmp("lib-classic");
        fake_set(&d, Iterations::END_OF_RETAIL);
        std::fs::write(d.join("portal.dat"), b"p").unwrap();
        std::fs::write(d.join("cell.dat"), b"c").unwrap();
        let mut s = LauncherState::default();
        let find = read_folder(&d, &s);
        let (m, c) = (find.dats.clone().unwrap(), find.classic.clone().unwrap());
        assert_eq!((m.kind, c.kind), (SetKind::Modern, SetKind::Classic));
        assert_ne!(m.id, c.id);
        add_find(&mut s, find);
        assert_eq!(s.dat_sets.len(), 2, "one folder, both kinds");
        assert_eq!(s.shared_set().unwrap().id, SHARED_SET_ID);
        assert_eq!(s.default_set(SetKind::Classic).unwrap().path, d);

        // A second Classic folder joins without taking the default.
        let other = tmp("lib-classic-2");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("portal.dat"), b"p").unwrap();
        std::fs::write(other.join("cell.dat"), b"c").unwrap();
        let find = read_folder(&other, &s);
        assert!(find.dats.is_none() && find.error.is_none());
        add_find(&mut s, find);
        assert_eq!(s.dat_sets.len(), 3);
        assert_eq!(s.default_set(SetKind::Classic).unwrap().path, d);
        assert!(
            s.dat_sets
                .iter()
                .map(|x| &x.id)
                .collect::<std::collections::HashSet<_>>()
                .len()
                == 3,
            "every id is its own"
        );

        // Adding the first folder again refreshes both of its sets.
        let again = read_folder(&d, &s);
        add_find(&mut s, again);
        assert_eq!(s.dat_sets.len(), 3);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn a_modern_set_needs_its_language_file_and_no_data_folder_asks_for_acclient() {
        let s = LauncherState::default();
        // Without the language file: not a set, and the missing one is named.
        let d = tmp("lib-three");
        fake_set(
            &d,
            Iterations {
                local: None,
                ..Iterations::END_OF_RETAIL
            },
        );
        let find = read_folder(&d, &s);
        assert!(find.dats.is_none());
        let e = find.error.unwrap();
        assert!(e.contains("client_local_English.dat is missing"), "{e}");
        assert!(!e.contains("acclient"), "{e}");

        // A Classic pair alone is a set, with nothing said about a client.
        let c = tmp("lib-pair-only");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("portal.dat"), b"p").unwrap();
        std::fs::write(c.join("cell.dat"), b"c").unwrap();
        let find = read_folder(&c, &s);
        assert!(find.classic.is_some() && find.dats.is_none() && find.retail.is_none());
        assert_eq!(find.error, None);

        // Nothing at all: the data files are named, the client is not.
        let e = tmp("lib-nothing");
        std::fs::create_dir_all(&e).unwrap();
        let msg = read_folder(&e, &s).error.unwrap();
        assert!(
            msg.contains("client_portal.dat") && msg.contains("portal.dat and cell.dat"),
            "{msg}"
        );
        assert!(!msg.contains("acclient"), "{msg}");
        for x in [d, c, e] {
            let _ = std::fs::remove_dir_all(&x);
        }
    }

    #[test]
    fn half_a_classic_pair_is_named_as_half() {
        let d = tmp("lib-half");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("cell.dat"), b"c").unwrap();
        let find = read_folder(&d, &LauncherState::default());
        assert!(find.classic.is_none());
        assert!(
            find.error
                .as_deref()
                .unwrap()
                .contains("cell.dat but no portal.dat"),
            "{:?}",
            find.error
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_of_dats_alone_is_a_set_and_not_a_client() {
        let d = tmp("lib-dats");
        fake_set(&d, Iterations::END_OF_RETAIL);
        let mut s = LauncherState::default();
        let find = read_folder(&d, &s);
        assert!(find.retail.is_none() && find.dats.is_some());
        add_find(&mut s, find);
        assert!(s.retail.is_none());
        assert_eq!(s.dat_sets.len(), 1);
        assert!(
            s.shared_set().is_some(),
            "the first set added is the default"
        );

        // A second set is not the default until the player says so.
        let other = tmp("lib-dats-2");
        fake_set(&other, Iterations::END_OF_RETAIL);
        let find = read_folder(&other, &s);
        let id = find.dats.as_ref().unwrap().id.clone();
        add_find(&mut s, find);
        assert_eq!(s.shared_set().unwrap().path, d);
        assert!(s.set_default_set(&id));
        assert_eq!(s.shared_set().unwrap().path, other);
        assert_eq!(
            s.dat_sets
                .iter()
                .filter(|x| x.origin == DatOrigin::Shared)
                .count(),
            1
        );
        let _ = std::fs::remove_dir_all(&other);
        let empty = tmp("lib-empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(read_folder(&empty, &s).error.is_some());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&empty);
    }
}
