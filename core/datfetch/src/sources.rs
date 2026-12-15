//! The data sets on offer and where each is kept: a JSON document, so the links can be changed
//! without a release of anything that reads it. The one built in is `sources.json` at the crate's
//! root. Beside the sets it lists whole client installs, each a folder of an archive taken whole,
//! and single captures: one data file as a player's client held it at some time, which a host
//! builds a past month of the game from.

use serde::{Deserialize, Serialize};

use crate::archive::Format;
use crate::mega::{FileRef, LinkError};

/// The document's version this reader understands.
pub const VERSION: u32 = 1;

/// The built-in list.
pub const BUILT_IN: &str = include_str!("../sources.json");

/// Every data set on offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalogue {
    pub version: u32,
    /// Where a player can read how to get the files by hand, for when a download cannot be had.
    pub guide: String,
    pub sets: Vec<SetSource>,
    /// The client installs on offer, each a client's whole folder with its data files beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installs: Vec<InstallSource>,
    /// The single data files on offer, each a capture of one file at one time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captures: Vec<CaptureSource>,
}

/// The data files a capture can be of.
pub const CAPTURE_FILES: &[&str] = &[
    "portal.dat",
    "cell.dat",
    "client_portal.dat",
    "client_cell_1.dat",
];

/// One data file as a player's client held it at some time: the portal or the cell file of the
/// pair before Throne of Destiny or of the later files. A capture of the cell file holds only what
/// that client was sent, unless it is `whole`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSource {
    /// Its id, also the name of the folder it is kept in.
    pub id: String,
    /// Where the archive keeps it, as it names it.
    pub label: String,
    /// Which data file it is ([`CAPTURE_FILES`]).
    pub file: String,
    /// The iteration it reports: the header's for a file before Throne of Destiny, the newest of
    /// its list for a later one.
    pub iteration: u32,
    /// Whether it holds the whole file, not only what one client was sent.
    #[serde(default)]
    pub whole: bool,
    /// Its one archive, holding the file.
    pub archives: Vec<ArchiveSource>,
}

/// Which files a set is: Asheron's Call's four later ones, or its pair from before Throne of
/// Destiny; or Asheron's Call 2's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetKind {
    Modern,
    Classic,
    Auberean,
}

/// The iteration counts the set's files report; any may be left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Iterations {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portal: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highres: Option<u32>,
}

/// One data set on offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSource {
    /// Its id, also the name of the folder it is kept in.
    pub id: String,
    /// What the player is shown.
    pub label: String,
    pub kind: SetKind,
    /// The page that links to its files, for the player who wants to see where they come from.
    pub page: String,
    pub iterations: Iterations,
    pub archives: Vec<ArchiveSource>,
}

/// One client install on offer: the folder an archive holds it in, taken whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallSource {
    /// Its id, also the name of the folder it is kept in.
    pub id: String,
    /// What the player is shown.
    pub label: String,
    /// The page that links to its files, for the player who wants to see where they come from.
    pub page: String,
    pub archives: Vec<ArchiveSource>,
}

/// One archive of a set or an install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveSource {
    pub format: Format,
    /// Its size in bytes: a link that answers another size has changed, and is not used.
    pub size: u64,
    /// Where it is kept: tried in order until one answers.
    pub mirrors: Vec<Mirror>,
    /// The files taken out of it; anything else in it is left. Of an archive taken by its
    /// `folder`, the files checked by their hashes, by their paths below that folder.
    pub files: Vec<FileSource>,
    /// An install's folder in the archive, taken whole: every file under it is kept at its path
    /// below it, each checked by the archive's own checksum, and `files` by their hashes too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The bytes the files under `folder` take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpacked: Option<u64>,
    /// Whether the set is whole without it: when it cannot be had, the set ends without its files.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

/// A link to an archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mirror {
    pub link: String,
    /// The file's own key, for a file in a shared folder (whose link carries only the folder's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Mirror {
    pub fn file(&self) -> Result<FileRef, LinkError> {
        FileRef::parse(&self.link, self.key.as_deref())
    }
}

/// A file the set ends with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSource {
    /// Its name, as the client opens it; the archive member of that name (in any folder of it).
    /// In an archive taken by its folder, its path below that folder, `/`-separated.
    pub name: String,
    pub size: u64,
    /// Its SHA-256, lowercase hex. Without one, the archive's own checksum is the only check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Why a list could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueError(pub String);

impl std::fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the list of data sets could not be read: {}", self.0)
    }
}

impl std::error::Error for CatalogueError {}

impl Catalogue {
    /// The list built in.
    #[must_use]
    pub fn built_in() -> Catalogue {
        // Checked by this crate's tests; a broken one is a build that never shipped.
        Catalogue::parse(BUILT_IN).unwrap_or_else(|_| Catalogue {
            version: VERSION,
            guide: String::new(),
            sets: Vec::new(),
            installs: Vec::new(),
            captures: Vec::new(),
        })
    }

    /// Read a list, and check everything in it can be used: a version this understands, links
    /// that read, ids that can be folder names, file names that stay in their folder, and
    /// well-formed hashes.
    pub fn parse(text: &str) -> Result<Catalogue, CatalogueError> {
        let c: Catalogue = serde_json::from_str(text).map_err(|e| CatalogueError(e.to_string()))?;
        if c.version != VERSION {
            return Err(CatalogueError(format!(
                "version {} (this reads {VERSION})",
                c.version
            )));
        }
        for set in &c.sets {
            check_id(&set.id)?;
            check_archives(&set.id, &set.archives, false)?;
        }
        for install in &c.installs {
            check_id(&install.id)?;
            check_archives(&install.id, &install.archives, true)?;
            if c.sets.iter().any(|s| s.id == install.id) {
                return Err(CatalogueError(format!("{}: a set's id", install.id)));
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for capture in &c.captures {
            check_id(&capture.id)?;
            check_archives(&capture.id, &capture.archives, false)?;
            if !CAPTURE_FILES.contains(&capture.file.as_str()) {
                return Err(CatalogueError(format!(
                    "{}: no data file {:?}",
                    capture.id, capture.file
                )));
            }
            let files: Vec<&FileSource> = capture.archives.iter().flat_map(|a| &a.files).collect();
            if capture.archives.len() != 1 || files.len() != 1 || files[0].sha256.is_none() {
                return Err(CatalogueError(format!(
                    "{}: a capture is one archive holding its one file, with its hash",
                    capture.id
                )));
            }
            let taken = c.sets.iter().any(|s| s.id == capture.id)
                || c.installs.iter().any(|s| s.id == capture.id);
            if taken || !ids.insert(capture.id.as_str()) {
                return Err(CatalogueError(format!("{}: an id twice", capture.id)));
            }
        }
        Ok(c)
    }

    /// The capture with id `id`.
    #[must_use]
    pub fn capture(&self, id: &str) -> Option<&CaptureSource> {
        self.captures.iter().find(|s| s.id == id)
    }

    /// The set with id `id`.
    #[must_use]
    pub fn set(&self, id: &str) -> Option<&SetSource> {
        self.sets.iter().find(|s| s.id == id)
    }

    /// The install with id `id`.
    #[must_use]
    pub fn install(&self, id: &str) -> Option<&InstallSource> {
        self.installs.iter().find(|s| s.id == id)
    }
}

/// An id that can be a folder's name.
fn check_id(id: &str) -> Result<(), CatalogueError> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(CatalogueError(format!("id {id:?}")))
    }
}

/// A path below a folder that stays below it: names of letters, digits, spaces and `_.-`, none
/// of them `.` or `..`, joined by `/`.
pub(crate) fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.starts_with(' ')
                && !part.ends_with(' ')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" _.-".contains(&b))
        })
}

/// Check a set's or an install's archives: links that read, file names it can write, and
/// well-formed hashes. A set's files are data files by their names alone; an install's archives
/// are each taken by a folder, their files paths below it.
fn check_archives(
    id: &str,
    archives: &[ArchiveSource],
    install: bool,
) -> Result<(), CatalogueError> {
    if archives.is_empty() {
        return Err(CatalogueError(format!("{id}: no archives")));
    }
    for a in archives {
        if a.mirrors.is_empty() || a.files.is_empty() {
            return Err(CatalogueError(format!(
                "{id}: an archive with no links or no files"
            )));
        }
        for m in &a.mirrors {
            m.file()
                .map_err(|e| CatalogueError(format!("{id}: {}: {e}", m.link)))?;
        }
        let fits = if install {
            a.folder.as_deref().is_some_and(safe_path) && a.unpacked.is_some()
        } else {
            a.folder.is_none() && a.unpacked.is_none()
        };
        if !fits {
            return Err(CatalogueError(format!(
                "{id}: an install's archive is taken by a folder, with its size unpacked; a set's never is"
            )));
        }
        for f in &a.files {
            let name_ok = if install {
                safe_path(&f.name)
            } else {
                !f.name.is_empty()
                    && f.name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
                    && f.name.to_ascii_lowercase().ends_with(".dat")
            };
            if !name_ok {
                return Err(CatalogueError(format!("{id}: file name {:?}", f.name)));
            }
            if let Some(h) = &f.sha256 {
                if h.len() != 64
                    || !h
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return Err(CatalogueError(format!(
                        "{id}: {}: a SHA-256 of 64 lowercase hex digits",
                        f.name
                    )));
                }
            }
        }
    }
    Ok(())
}

impl ArchiveSource {
    /// The bytes what it is taken for takes: its folder's files, or the files listed.
    #[must_use]
    pub fn out_bytes(&self) -> u64 {
        self.unpacked
            .unwrap_or_else(|| self.files.iter().map(|f| f.size).sum())
    }
}

/// The most storage getting `archives` takes at once: every archive is kept until its files are
/// unpacked, then removed, so the peak is the last archive beside all the files.
fn peak_of(archives: &[ArchiveSource]) -> u64 {
    let mut files = 0u64;
    let mut peak = 0u64;
    for a in archives {
        peak = peak.max(files + a.size + a.out_bytes());
        files += a.out_bytes();
    }
    peak
}

/// The name each archive of `id` is kept under while it is downloaded and unpacked.
fn names_of(id: &str, archives: &[ArchiveSource]) -> Vec<String> {
    archives
        .iter()
        .enumerate()
        .map(|(i, a)| format!("{id}-{}.{}", i + 1, a.format.extension()))
        .collect()
}

impl InstallSource {
    /// The bytes downloaded: every archive.
    #[must_use]
    pub fn download_bytes(&self) -> u64 {
        self.archives.iter().map(|a| a.size).sum()
    }

    /// The bytes the install takes once unpacked.
    #[must_use]
    pub fn install_bytes(&self) -> u64 {
        self.archives.iter().map(ArchiveSource::out_bytes).sum()
    }

    /// The most storage getting it takes at once: the last archive beside every file.
    #[must_use]
    pub fn peak_bytes(&self) -> u64 {
        peak_of(&self.archives)
    }

    /// The name each archive is kept under while it is downloaded and unpacked.
    #[must_use]
    pub fn archive_names(&self) -> Vec<String> {
        names_of(&self.id, &self.archives)
    }
}

impl CaptureSource {
    /// The bytes downloaded.
    #[must_use]
    pub fn download_bytes(&self) -> u64 {
        self.archives.iter().map(|a| a.size).sum()
    }

    /// The name its archive is kept under while it is downloaded and unpacked.
    #[must_use]
    pub fn archive_names(&self) -> Vec<String> {
        names_of(&self.id, &self.archives)
    }

    /// The file it ends with, as the archive names it.
    #[must_use]
    pub fn file_name(&self) -> Option<&str> {
        self.archives
            .first()
            .and_then(|a| a.files.first())
            .map(|f| f.name.as_str())
    }
}

impl SetSource {
    /// The bytes downloaded: every archive.
    #[must_use]
    pub fn download_bytes(&self) -> u64 {
        self.archives.iter().map(|a| a.size).sum()
    }

    /// The bytes the set's files take once unpacked.
    #[must_use]
    pub fn set_bytes(&self) -> u64 {
        self.archives
            .iter()
            .flat_map(|a| &a.files)
            .map(|f| f.size)
            .sum()
    }

    /// The most storage getting it takes at once: every archive is kept until its files are
    /// unpacked, then removed, so the peak is the last archive beside all the files.
    #[must_use]
    pub fn peak_bytes(&self) -> u64 {
        peak_of(&self.archives)
    }

    /// The name each archive is kept under while it is downloaded and unpacked.
    #[must_use]
    pub fn archive_names(&self) -> Vec<String> {
        names_of(&self.id, &self.archives)
    }

    /// The names of the files the set ends with.
    #[must_use]
    pub fn file_names(&self) -> Vec<String> {
        self.archives
            .iter()
            .flat_map(|a| &a.files)
            .map(|f| f.name.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the list of data sets the community's archive holds, and its sizes).
    use super::*;

    /// The built-in list reads, and offers the end-of-retail set, the February 2005 pair, the
    /// Launch pair and Asheron's Call 2's end-of-retail set, with the iterations the launcher
    /// matches them by.
    #[test]
    fn the_built_in_list_reads() {
        let c = Catalogue::parse(BUILT_IN).unwrap();
        assert_eq!(c.guide, "https://www.accpp.net/manual-installation");
        let eor = c.set("end-of-retail").unwrap();
        assert_eq!(eor.kind, SetKind::Modern);
        assert_eq!(
            (
                eor.iterations.portal,
                eor.iterations.cell,
                eor.iterations.local
            ),
            (Some(2072), Some(982), Some(994))
        );
        assert_eq!(
            eor.file_names(),
            [
                "client_portal.dat",
                "client_cell_1.dat",
                "client_local_English.dat",
                "client_highres.dat"
            ]
        );
        // The high-resolution textures come in an archive of their own, which the set is whole
        // without.
        assert_eq!(
            eor.archives.iter().map(|a| a.optional).collect::<Vec<_>>(),
            [false, true]
        );
        let feb = c.set("infiltration").unwrap();
        assert_eq!(feb.kind, SetKind::Classic);
        assert_eq!(
            (feb.iterations.portal, feb.iterations.cell),
            (Some(2112), Some(1593))
        );
        assert_eq!(feb.file_names(), ["portal.dat", "cell.dat"]);
        assert_eq!(
            feb.archive_names(),
            ["infiltration-1.7z", "infiltration-2.7z"]
        );
        let launch = c.set("launch").unwrap();
        assert_eq!(launch.kind, SetKind::Classic);
        assert_eq!(
            (launch.iterations.portal, launch.iterations.cell),
            (Some(102), Some(67))
        );
        assert_eq!(launch.file_names(), ["portal.dat", "cell.dat"]);
        let ac2 = c.set("auberean-end-of-retail").unwrap();
        assert_eq!(ac2.kind, SetKind::Auberean);
        assert_eq!(
            ac2.file_names(),
            [
                "portal.dat",
                "cell_1.dat",
                "local_English.dat",
                "highres.dat"
            ]
        );
        assert!(
            c.sets
                .iter()
                .flat_map(|s| s.archives.iter().flat_map(|a| &a.files))
                .all(|f| f.sha256.is_some()),
            "every file is checked by its hash"
        );
        assert_eq!(Catalogue::built_in(), c);
        // A list from before installs reads, with none.
        let before = BUILT_IN
            .split("\n  ],\n  \"installs\"")
            .next()
            .unwrap()
            .to_owned()
            + "\n  ]\n}\n";
        assert!(Catalogue::parse(&before).unwrap().installs.is_empty());
    }

    /// The storage a set needs at its peak is the most any archive takes beside the files unpacked
    /// up to it: the last archive beside every file, or an earlier, larger one beside its own.
    #[test]
    fn peak_storage_is_the_last_archive_beside_the_files() {
        let c = Catalogue::built_in();
        let eor = c.set("end-of-retail").unwrap();
        assert_eq!(
            eor.peak_bytes(),
            507_898_112 + 926_941_184 + 348_127_232 + 1_048_576
        );
        let feb = c.set("infiltration").unwrap();
        assert_eq!(feb.peak_bytes(), feb.set_bytes() + 33_566_695);
    }

    /// The built-in list offers the end-of-retail client's install: its archive's folder `1`
    /// taken whole, its program checked by the SHA-256 of acclient 00.00.11.6096, and its data
    /// files by theirs; getting it needs the archive beside the whole install.
    #[test]
    fn the_built_in_list_offers_the_end_of_retail_client() {
        let c = Catalogue::built_in();
        let i = c.install("acclient-6096").unwrap();
        assert!(c.set("acclient-6096").is_none(), "not a data set");
        let [a] = &i.archives[..] else {
            panic!("one archive")
        };
        assert_eq!(
            (a.format, a.folder.as_deref(), a.size),
            (Format::SevenZip, Some("1"), 409_983_186)
        );
        assert_eq!(
            a.mirrors[0].file().unwrap().handle,
            "nt1g2TBT",
            "the 2018-05-28 install"
        );
        let exe = a.files.iter().find(|f| f.name == "acclient.exe").unwrap();
        assert_eq!(
            exe.sha256.as_deref(),
            Some("f512d6c494015d2afbff43d0cb98aa6b9d8c9d27e5deab73178eba35d88e6f6e")
        );
        assert!(a.files.iter().all(|f| f.sha256.is_some()));
        assert_eq!(i.download_bytes(), 409_983_186);
        assert_eq!(i.install_bytes(), 1_442_465_134);
        assert_eq!(i.peak_bytes(), 409_983_186 + 1_442_465_134);
        assert_eq!(i.archive_names(), ["acclient-6096-1.7z"]);
    }

    /// The list offers the captures a past month is built from: each of a data file it names,
    /// one archive holding that file with its hash, and every id once.
    #[test]
    fn the_built_in_list_offers_captures_of_each_data_file() {
        let c = Catalogue::built_in();
        assert!(c.captures.len() >= 150, "{} captures", c.captures.len());
        let cd = c
            .capture("cell-1999-10-09")
            .expect("the retail CD's cell file");
        assert_eq!(
            (cd.file.as_str(), cd.iteration, cd.whole),
            ("cell.dat", 67, true)
        );
        assert_eq!(cd.file_name(), Some("cell.dat"));
        assert_eq!(cd.archive_names(), ["cell-1999-10-09-1.7z"]);
        assert_eq!(cd.download_bytes(), cd.archives[0].size);
        let partial = c
            .capture("cell-1999-10-31")
            .expect("the end of beta's cell file");
        assert!(!partial.whole);
        for file in CAPTURE_FILES {
            assert!(c.captures.iter().any(|x| x.file == *file), "{file}");
        }
    }

    /// A capture of no data file it knows, one without its file's hash, or with an id already
    /// taken is refused.
    #[test]
    fn refuses_a_capture_it_cannot_use() {
        let good = BUILT_IN;
        for (from, to) in [
            ("\"file\": \"cell.dat\"", "\"file\": \"acclient.exe\""),
            (
                "\"sha256\": \"35de0c9b111e6f073d15a3656ab54d7d018d625c1586d543cf82e637856124c4\"",
                "\"sha256\": null",
            ),
            ("\"id\": \"cell-1999-10-31\"", "\"id\": \"cell-1999-10-09\""),
            ("\"id\": \"cell-1999-10-31\"", "\"id\": \"infiltration\""),
        ] {
            assert!(good.contains(from), "{from}");
            assert!(
                Catalogue::parse(&good.replacen(from, to, 1)).is_err(),
                "{to}"
            );
        }
    }

    /// A list with a link that does not read, a bad id, a bad hash or another version is refused;
    /// so is an install's path that leaves its folder, an install's archive not taken by a folder,
    /// and a set's archive that is.
    #[test]
    fn refuses_a_list_it_cannot_use() {
        let good = BUILT_IN;
        for (from, to) in [
            ("\"version\": 1", "\"version\": 2"),
            ("\"id\": \"end-of-retail\"", "\"id\": \"../up\""),
            (
                "https://mega.nz/file/Q98n0BiR#",
                "https://example.com/file/Q98n0BiR#",
            ),
            (
                "dc6e500ba22e6b186db7171e3f3345238b6444c85d798adc85e550973b8d12e4",
                "DC6E",
            ),
            ("\"name\": \"cell.dat\"", "\"name\": \"../cell.dat\""),
            (
                "\"name\": \"acclient.exe\"",
                "\"name\": \"../acclient.exe\"",
            ),
            ("\"folder\": \"1\"", "\"folder\": \"1/..\""),
            ("\"folder\": \"1\",", ""),
            (
                "\"optional\": true,",
                "\"optional\": true, \"folder\": \"x\", \"unpacked\": 1,",
            ),
            ("\"id\": \"acclient-6096\"", "\"id\": \"launch\""),
        ] {
            assert!(good.contains(from), "{from}");
            assert!(
                Catalogue::parse(&good.replacen(from, to, 1)).is_err(),
                "{to}"
            );
        }
    }
}
