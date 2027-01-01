//! Behaviour: none (the launcher's download of a data set, or the retail client's install, from
//! the community's archive: tooling around the client, run against a host made in the test).

use std::io::Write as _;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use dereth_datfetch::testing::{host, Hosted};
use sha2::{Digest, Sha256};

use super::downloads::INCOMPLETE;
use super::*;

/// The archive's host as the test runs it: one file, its API answer and its bytes, with how many
/// bytes each download sends before it stops.
struct FakeHost {
    file: Hosted,
    cut_after: Mutex<Option<u64>>,
    gets: Mutex<Vec<String>>,
}

impl Net for FakeHost {
    fn post(&self, _url: &str, _body: &str, _hashcash: Option<&str>) -> Result<Answer, String> {
        Ok(Answer::Body(self.file.api_reply(&format!(
            "https://gfs.example/dl/{}",
            self.file.handle
        ))))
    }

    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        self.gets.lock().unwrap().push(url.to_owned());
        // `<url>/<from>-<to>`: the range still to come.
        let range = url.rsplit('/').next().unwrap();
        let (from, to) = range.split_once('-').unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        let mut end = to + 1;
        if let Some(cut) = self.cut_after.lock().unwrap().take() {
            end = end.min(from + usize::try_from(cut).unwrap());
        }
        for chunk in self.file.cipher[from..end].chunks(4093) {
            let mut bytes = chunk.to_vec();
            if !piece(&mut bytes) {
                break;
            }
        }
        Ok(200)
    }
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A Launch pair, zipped and kept by the host, and the list that offers it.
fn launch_pair(dir: &Path) -> (FakeHost, Catalogue) {
    let made = dir.join("made");
    dereth_launch::testing::write_classic_set(&made, 105, 67);
    let portal = std::fs::read(made.join("portal.dat")).unwrap();
    let cell = std::fs::read(made.join("cell.dat")).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("Launch/portal.dat", &portal), ("Launch/cell.dat", &cell)] {
        w.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        w.write_all(bytes).unwrap();
    }
    // Something else in the archive, stored, so a download of it comes in many pieces.
    let mut x = 0x2545_f491_u32;
    let noise: Vec<u8> = (0..96 * 1024)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x.to_le_bytes()[0]
        })
        .collect();
    w.start_file(
        "Launch/readme.bin",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )
    .unwrap();
    w.write_all(&noise).unwrap();
    let archive = w.finish().unwrap().into_inner();
    let file = host("AbCdEfGh", "launch.zip", &archive, 3);
    let list = serde_json::json!({
        "version": 1,
        "guide": "https://www.accpp.net/manual-installation",
        "sets": [{
            "id": "launch",
            "label": "Launch",
            "kind": "classic",
            "page": "https://www.accpp.net/archive",
            "iterations": { "portal": 105, "cell": 67 },
            "archives": [{
                "format": "zip",
                "size": archive.len(),
                "mirrors": [{ "link": file.link() }],
                "files": [
                    { "name": "portal.dat", "size": portal.len(), "sha256": sha(&portal) },
                    { "name": "cell.dat", "size": cell.len(), "sha256": sha(&cell) }
                ]
            }]
        }]
    });
    let catalogue = Catalogue::parse(&list.to_string()).unwrap();
    (
        FakeHost {
            file,
            cut_after: Mutex::new(None),
            gets: Mutex::new(Vec::new()),
        },
        catalogue,
    )
}

#[test]
fn a_set_is_downloaded_unpacked_checked_and_its_folder_left_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let (source, kind) = super::source(&catalogue, "launch").unwrap();
    let place = Place::in_library(&dir.path().join("library"), "launch");
    let seen = Mutex::new(Vec::new());
    let end = run(source, kind, &place, &net, &AtomicBool::new(false), &|p| {
        seen.lock().unwrap().push(p.stage)
    });
    assert_eq!(end, End::Done(None));
    assert!(!place.set.join(INCOMPLETE).exists(), "the folder is whole");
    let files = read_set(SetKind::Classic, &place.set);
    assert_eq!(datset::pair_of(&files), Some(datset::ClassicPair::Of1999));
    assert!(
        std::fs::read_dir(&place.archives)
            .unwrap()
            .flatten()
            .all(|e| e.file_name().to_string_lossy().starts_with('.')),
        "the archive goes once it is unpacked"
    );
    assert!(seen.lock().unwrap().contains(&Stage::Downloading));
}

/// A download stopped part way keeps what it downloaded, and the next try asks only for the rest.
#[test]
fn a_stopped_download_goes_on_from_where_it_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let (source, kind) = super::source(&catalogue, "launch").unwrap();
    let place = Place::in_library(&dir.path().join("library"), "launch");
    let cancel = AtomicBool::new(false);
    *net.cut_after.lock().unwrap() = Some(1000);
    // The connection closes early: the download is tried again from byte 1000, and finishes.
    let end = run(source, kind, &place, &net, &cancel, &|_| {});
    assert_eq!(end, End::Done(None));
    let gets = net.gets.lock().unwrap().clone();
    assert_eq!(gets.len(), 2, "{gets:?}");
    assert!(gets[1].contains("/1000-"), "{gets:?}");
}

/// Stopped by the player, a download ends at once, its folder is removed and its archive kept.
#[test]
fn a_cancelled_download_leaves_no_set_and_keeps_its_archive() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let (source, kind) = super::source(&catalogue, "launch").unwrap();
    let place = Place::in_library(&dir.path().join("library"), "launch");
    let cancel = AtomicBool::new(false);
    let end = run(source, kind, &place, &net, &cancel, &|p| {
        if p.stage == Stage::Downloading && p.done > 0 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(end, End::Cancelled);
    assert!(!place.set.exists(), "no half a set");
    let kept = std::fs::metadata(place.archives.join(&source.archive_names()[0]))
        .unwrap()
        .len();
    assert!(kept > 0, "what was downloaded is kept");
}

/// Files that are not what the list says are refused, and leave nothing for the Library.
#[test]
fn a_set_whose_files_are_not_the_ones_listed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let text =
        serde_json::to_string(&catalogue)
            .unwrap()
            .replacen("\"portal\":105", "\"portal\":102", 1);
    let catalogue = Catalogue::parse(&text).unwrap();
    let (source, kind) = super::source(&catalogue, "launch").unwrap();
    let place = Place::in_library(&dir.path().join("library"), "launch");
    let end = run(source, kind, &place, &net, &AtomicBool::new(false), &|_| {});
    assert!(
        matches!(&end, End::Failed(why) if why.contains("not 102")),
        "{end:?}"
    );
    assert!(!place.set.exists());
}

/// Through the launcher: the set downloaded joins its Library as one the launcher made, and the
/// snapshot says it is done.
#[test]
fn a_downloaded_set_joins_the_library_as_one_the_launcher_made() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let b = Backend::new(
        dereth_launch::folders::Folders::single(dir.path().join("state")),
        Vec::new(),
        None,
        Box::new(dereth_launch::vault::MemoryVault::default()),
        "memory",
        None,
    );
    let shared: Shared = Arc::new(Mutex::new(b));
    let worker = Backend::start_get_dats(&shared, Arc::new(net), &catalogue, "launch").unwrap();
    worker.join().unwrap();
    let b = crate::backend::lock(&shared);
    let snap = b.snapshot();
    assert_eq!(
        snap.downloads.status.as_ref().map(|s| s.stage),
        Some("done")
    );
    let set = snap
        .state
        .dat_sets
        .iter()
        .find(|s| s.kind == SetKind::Classic)
        .expect("the set is in the Library");
    assert!(set.created_by_launcher);
    assert_eq!(set.pair(), Some(datset::ClassicPair::Of1999));
}

/// A set another program downloaded into the launcher's library is one of the Library's: by its own
/// name, and not downloaded again. One that isn't whole yet, or isn't what its folder says, isn't.
#[test]
fn a_set_another_program_downloaded_into_the_library_is_known() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = launch_pair(dir.path());
    let (source, kind) = super::source(&catalogue, "launch").unwrap();
    let shared = backend(dir.path());
    let library = crate::backend::lock(&shared).library_folder();
    let place = Place::in_library(&library, "launch");
    let end = run(source, kind, &place, &net, &AtomicBool::new(false), &|_| {});
    assert_eq!(end, End::Done(None));
    let gets = net.gets.lock().unwrap().len();
    let known = |shared: &Shared| {
        let mut b = crate::backend::lock(shared);
        b.add_others_downloads(&catalogue);
        b.snapshot().state.dat_sets
    };

    std::fs::write(place.set.join(INCOMPLETE), "").unwrap();
    assert!(known(&shared).is_empty(), "it is still being downloaded");
    std::fs::remove_file(place.set.join(INCOMPLETE)).unwrap();
    let sets = known(&shared);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].path, place.set);
    assert_eq!(sets[0].pair(), Some(datset::ClassicPair::Of1999));
    // Asked again it is the same one, and the Library doesn't download it a second time.
    assert_eq!(known(&shared), sets);
    let net = Arc::new(net);
    let again = Backend::start_get_dats(&shared, net.clone(), &catalogue, "launch");
    assert!(again.unwrap_err().contains("in your Library already"));
    assert_eq!(net.gets.lock().unwrap().len(), gets);
    let held = |shared: &Shared| crate::backend::lock(shared).offers(&catalogue)[0].held;
    assert!(held(&shared));

    // Removed there, its files go as those of a set the launcher downloaded do.
    crate::backend::lock(&shared)
        .delete_set(&sets[0].id)
        .unwrap();
    assert!(!place.set.exists() && known(&shared).is_empty());
    assert!(!held(&shared), "it can be downloaded again");
    // A folder of that name with something else in it is left alone.
    std::fs::create_dir_all(&place.set).unwrap();
    std::fs::write(place.set.join("notes.txt"), "mine").unwrap();
    assert!(known(&shared).is_empty());
}

use crate::backend::{Backend, Shared};
use std::sync::Arc;

fn backend(dir: &Path) -> Shared {
    Arc::new(Mutex::new(Backend::new(
        dereth_launch::folders::Folders::single(dir.join("state")),
        Vec::new(),
        None,
        Box::new(dereth_launch::vault::MemoryVault::default()),
        "memory",
        None,
    )))
}

/// An install's archive, as the community's archive keeps one: the install in its folder `1`, with
/// its program and the files under it, kept by the host; and the list that offers it.
fn install_of(files: &[(String, Vec<u8>)]) -> (FakeHost, Catalogue) {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    w.add_directory("1/", zip::write::SimpleFileOptions::default())
        .unwrap();
    for (name, bytes) in files {
        w.start_file(
            format!("1/{name}"),
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        w.write_all(bytes).unwrap();
    }
    let archive = w.finish().unwrap().into_inner();
    let file = host("InStall1", "install.zip", &archive, 4);
    let exe = &files.iter().find(|(n, _)| n == "acclient.exe").unwrap().1;
    let list = serde_json::json!({
        "version": 1,
        "guide": "https://www.accpp.net/manual-installation",
        "sets": [],
        "installs": [{
            "id": "acclient-6096",
            "label": "acclient 00.00.11.6096",
            "page": "https://www.accpp.net/archive",
            "archives": [{
                "format": "zip",
                "size": archive.len(),
                "folder": "1",
                "unpacked": files.iter().map(|(_, b)| b.len()).sum::<usize>(),
                "mirrors": [{ "link": file.link() }],
                "files": [{ "name": "acclient.exe", "size": exe.len(), "sha256": sha(exe) }]
            }]
        }]
    });
    let catalogue = Catalogue::parse(&list.to_string()).unwrap();
    (
        FakeHost {
            file,
            cut_after: Mutex::new(None),
            gets: Mutex::new(Vec::new()),
        },
        catalogue,
    )
}

/// A downloaded install whose `acclient.exe` is the file its list names, but not acclient
/// 00.00.11.6096, is refused, says why, and leaves no folder to be taken for an install.
#[test]
fn a_downloaded_install_with_another_acclient_is_refused_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = install_of(&[
        (
            "acclient.exe".into(),
            b"MZ not the end-of-retail client".to_vec(),
        ),
        ("Plugins/helper.dll".into(), b"MZ a library".to_vec()),
    ]);
    let install = catalogue.install("acclient-6096").unwrap();
    let place = Place::in_library(&dir.path().join("library"), &install.id);
    let end = run_install(install, &place, &net, &AtomicBool::new(false), &|_| {});
    assert!(
        matches!(&end, End::Failed(why) if why.contains("not acclient 00.00.11.6096")),
        "{end:?}"
    );
    assert!(!place.set.exists(), "nothing half made");
}

/// Stopped part way, an install's download keeps what it downloaded and leaves no folder; the next
/// try asks only for the rest.
#[test]
fn a_stopped_install_download_keeps_its_archive_and_no_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = install_of(&[("acclient.exe".into(), vec![7u8; 300_000])]);
    let install = catalogue.install("acclient-6096").unwrap();
    let place = Place::in_library(&dir.path().join("library"), &install.id);
    let cancel = AtomicBool::new(false);
    let end = run_install(install, &place, &net, &cancel, &|p| {
        if p.stage == Stage::Downloading && p.done > 0 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(end, End::Cancelled);
    assert!(!place.set.exists(), "no half an install");
    let kept = std::fs::metadata(place.archives.join(&install.archive_names()[0]))
        .unwrap()
        .len();
    assert!(kept > 0, "what was downloaded is kept");
    net.gets.lock().unwrap().clear();
    let _ = run_install(install, &place, &net, &AtomicBool::new(false), &|_| {});
    let gets = net.gets.lock().unwrap().clone();
    assert!(gets[0].contains(&format!("/{kept}-")), "{gets:?}");
}

/// The install is never started into a folder of that name the launcher did not leave unfinished,
/// nor without room on the disk for the archive beside the install; neither touches a file.
#[test]
fn an_install_download_leaves_a_folder_there_alone_and_needs_room() {
    let dir = tempfile::tempdir().unwrap();
    let (net, catalogue) = install_of(&[("acclient.exe".into(), b"MZ".to_vec())]);
    let shared = backend(dir.path());
    let net: Arc<dyn Net> = Arc::new(net);
    let library = crate::backend::lock(&shared).library_folder();
    let there = library.join("acclient-6096");
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(there.join("mine.txt"), b"the player's").unwrap();
    let install = catalogue.install("acclient-6096").unwrap();
    let why = Backend::start_get_install(&shared, net.clone(), install).unwrap_err();
    assert!(why.contains("is there already"), "{why}");
    assert_eq!(
        std::fs::read(there.join("mine.txt")).unwrap(),
        b"the player's"
    );
    // One that no disk has room for.
    std::fs::remove_dir_all(&there).unwrap();
    let mut huge = install.clone();
    huge.archives[0].unpacked = Some(u64::MAX / 4);
    let why = Backend::start_get_install(&shared, net, &huge).unwrap_err();
    assert!(why.contains("needs") && why.contains("GB free"), "{why}");
    assert!(!there.exists());
    assert!(crate::backend::lock(&shared)
        .snapshot()
        .downloads
        .status
        .is_none());
}

/// The end-of-retail install, when a run has it (`DERETH_TEST_DAT_DIR`), downloaded through the
/// launcher as the archive holds it: checked, it becomes the retail client, identified as acclient
/// 00.00.11.6096 with every file of its manifest matching, kept in the launcher's library.
#[test]
fn a_downloaded_end_of_retail_install_is_the_retail_client_when_present() {
    let real = dereth_dat::testing::dat_dir();
    if !real.join("acclient.exe").is_file() {
        return;
    }
    let build = dereth_launch::install::known_build_by_id("acclient-6096").unwrap();
    // The program and every file of its manifest; the data files are left out, for size.
    let files: Vec<(String, Vec<u8>)> = build
        .manifest
        .unwrap()
        .lines()
        .filter_map(|l| l.split_once(" *"))
        .map(|(_, path)| (path.to_owned(), std::fs::read(real.join(path)).unwrap()))
        .collect();
    let (net, catalogue) = install_of(&files);
    let dir = tempfile::tempdir().unwrap();
    let shared = backend(dir.path());
    let worker = Backend::start_get_install(
        &shared,
        Arc::new(net),
        catalogue.install("acclient-6096").unwrap(),
    )
    .unwrap();
    worker.join().unwrap();
    let b = crate::backend::lock(&shared);
    let snap = b.snapshot();
    assert_eq!(
        snap.downloads.status.as_ref().map(|s| s.stage),
        Some("done")
    );
    let retail = snap.state.retail.as_ref().expect("the retail client");
    assert_eq!(retail.client_id, "acclient-6096");
    assert_eq!(
        retail.identified_by,
        dereth_launch::install::IdentifiedBy::ManifestFull
    );
    assert_eq!(retail.path, b.library_folder().join("acclient-6096"));
    assert!(!retail.path.join(INCOMPLETE).exists());
}

/// One real download of the retail client's install the built-in list offers, from the community's
/// archive, into a folder of the runner's (`DERETH_TEST_GET_RETAIL_DIR`), checked as the launcher
/// checks it before use. Never run by default: it reaches the network, fetches about 410 MB and
/// writes about 1.4 GB.
#[test]
#[ignore = "downloads from the community's archive: DERETH_TEST_GET_RETAIL_DIR"]
fn the_real_retail_install_downloads_from_the_community_archive() {
    let dir = PathBuf::from(
        std::env::var("DERETH_TEST_GET_RETAIL_DIR").expect("DERETH_TEST_GET_RETAIL_DIR"),
    );
    let catalogue = Catalogue::built_in();
    let install = dereth_launch::downloads::retail_install(&catalogue).expect("on offer");
    let place = Place::in_library(&dir, &install.id);
    let began = std::time::Instant::now();
    let last = Mutex::new(Stage::Asking);
    let end = run_install(
        install,
        &place,
        &Https::new(),
        &AtomicBool::new(false),
        &|p| {
            let mut l = last.lock().unwrap();
            if *l != p.stage {
                eprintln!(
                    "{}: {} at {:.1} s",
                    install.id,
                    p.stage.name(),
                    began.elapsed().as_secs_f64()
                );
                *l = p.stage;
            }
        },
    );
    assert_eq!(end, End::Done(None));
    let inst = dereth_launch::install::check_downloaded_retail(&place.set, 0).unwrap();
    eprintln!(
        "{}: {}",
        inst.display_name(),
        inst.manifest_result.unwrap().summary()
    );
}

/// One real download of a set the built-in list offers, from the community's archive, into a
/// folder of the runner's: `DERETH_TEST_GET_DATS` names the set, `DERETH_TEST_GET_DATS_DIR` the
/// folder. Never run by default: it reaches the network and writes hundreds of megabytes.
#[test]
#[ignore = "downloads from the community's archive: DERETH_TEST_GET_DATS and DERETH_TEST_GET_DATS_DIR"]
fn a_real_set_downloads_from_the_community_archive() {
    let id = std::env::var("DERETH_TEST_GET_DATS").expect("DERETH_TEST_GET_DATS");
    let dir =
        PathBuf::from(std::env::var("DERETH_TEST_GET_DATS_DIR").expect("DERETH_TEST_GET_DATS_DIR"));
    let catalogue = Catalogue::built_in();
    let (source, kind) = super::source(&catalogue, &id).expect("a set on offer");
    let place = Place::in_library(&dir, &id);
    let last = Mutex::new(Stage::Asking);
    let began = std::time::Instant::now();
    let end = run(
        source,
        kind,
        &place,
        &Https::new(),
        &AtomicBool::new(false),
        &|p| {
            let mut l = last.lock().unwrap();
            if *l != p.stage {
                eprintln!(
                    "{id}: {} (archive {} of {}) at {:.1} s",
                    p.stage.name(),
                    p.archive,
                    p.archives,
                    began.elapsed().as_secs_f64()
                );
                *l = p.stage;
            }
        },
    );
    assert_eq!(end, End::Done(None));
    for f in read_set(kind, &place.set) {
        eprintln!(
            "{id}: {} {} bytes, iteration {:?}",
            f.file_name, f.size, f.iterations
        );
    }
}

/// One cell file captured at iteration `iteration`, zipped and kept by the host, and a list that
/// offers it as a capture listed at iteration `listed`.
fn one_capture(iteration: u32, listed: u32) -> (FakeHost, Catalogue) {
    let cell = dereth_dat::testing::classic_container(
        0x100,
        iteration,
        &[(0x0101_FFFF, vec![7; 252]), (0x0101_FFFE, vec![9; 16])],
    );
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    w.start_file(
        "CELL.DAT",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )
    .unwrap();
    w.write_all(&cell).unwrap();
    let archive = w.finish().unwrap().into_inner();
    let file = host("CaPtUrE1", "cell.zip", &archive, 5);
    let list = serde_json::json!({
        "version": 1,
        "guide": "https://www.accpp.net/manual-installation",
        "sets": [],
        "captures": [{
            "id": "cell-2002-06-07",
            "label": "2002-06-07 (Iteration 1335 - Complete)",
            "file": "cell.dat",
            "iteration": listed,
            "whole": true,
            "archives": [{
                "format": "zip",
                "size": archive.len(),
                "mirrors": [{ "link": file.link() }],
                "files": [{ "name": "CELL.DAT", "size": cell.len(), "sha256": sha(&cell) }]
            }]
        }]
    });
    let catalogue = Catalogue::parse(&list.to_string()).unwrap();
    (
        FakeHost {
            file,
            cut_after: Mutex::new(None),
            gets: Mutex::new(Vec::new()),
        },
        catalogue,
    )
}

/// A capture is got into its own folder under the library's captures, whole once its file reports
/// the iteration it is listed with; one that reports another is not kept.
#[test]
fn a_capture_is_downloaded_into_the_captures_folder_and_checked_by_its_iteration() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("library");
    let (net, catalogue) = one_capture(1335, 1335);
    let source = catalogue.capture("cell-2002-06-07").unwrap();
    assert!(!capture_held(&library, source));
    let place = Place::for_capture(&library, &source.id);
    assert_eq!(place.set, library.join("captures").join("cell-2002-06-07"));
    // Stopped, it isn't kept; else how far it is is told as it comes.
    let told = Mutex::new(Vec::new());
    let get = |stop| {
        let report = |p: Progress| told.lock().unwrap().push(p.total);
        get_capture(&library, &catalogue, &source.id, &net, &stop, &report)
    };
    assert!(get(AtomicBool::new(true)).is_err());
    assert!(!capture_held(&library, source));
    let file = get(AtomicBool::new(false)).unwrap();
    assert_eq!(file, place.set.join("CELL.DAT"));
    assert!(file.is_file() && capture_held(&library, source));
    let size = source.download_bytes();
    assert!(told.lock().unwrap().contains(&size));

    // What a person keeps in the folder stays when the download is stopped or fails.
    let mixed = tempfile::tempdir().unwrap();
    let library = mixed.path().join("library");
    let place = Place::for_capture(&library, &source.id);
    std::fs::create_dir_all(place.set.join("mine")).unwrap();
    std::fs::write(place.set.join("mine/notes.txt"), "mine").unwrap();
    let (wrong, listed) = one_capture(1334, 1335);
    let other = listed.capture("cell-2002-06-07").unwrap();
    for (source, net, stop) in [(source, &net, true), (other, &wrong, false)] {
        let end = run_capture(source, &place, net, &AtomicBool::new(stop), &|_| {});
        assert!(!matches!(end, End::Done(_)));
        let left: Vec<_> = std::fs::read_dir(&place.set).unwrap().collect();
        assert_eq!(left.len(), 1, "only the person's");
        assert!(place.set.join("mine/notes.txt").is_file());
    }

    let other = tempfile::tempdir().unwrap();
    let library = other.path().join("library");
    let (net, catalogue) = one_capture(1334, 1335);
    let source = catalogue.capture("cell-2002-06-07").unwrap();
    let place = Place::for_capture(&library, &source.id);
    let end = run_capture(source, &place, &net, &AtomicBool::new(false), &|_| {});
    assert!(
        matches!(&end, End::Failed(why) if why.contains("reports iteration 1334, not 1335")),
        "{end:?}"
    );
    assert!(!place.set.exists(), "nothing kept");
    assert!(!capture_held(&library, source));
}
