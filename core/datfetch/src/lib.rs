//! Getting a base data set, or a whole client install, from the community's archive for the
//! player, with no network and no files in it: the archive's public links, the transfer's
//! decryption and checks, unpacking, and the files' verification.
//!
//! **Depends on** no crate of this workspace: `serde` and `serde_json` for the list of sets,
//! `base64`, `aes` and `sha2` for the archive host's keys, encryption and checks, `crc32fast`,
//! `flate2` and `lzma-rust2` for unpacking zip and 7z archives. **Used by** the launcher's
//! knowledge (`dereth-launch`), for the sets the Library offers and the last check of one, and
//! the front ends that run the steps: the launcher's window, `empyrean-import world host`, and the
//! web client's front page (`dereth-web-front`), which gets a set into the browser's own storage, and
//! the editor's months (`lyceum-dats`), which are made of the captures; what plays them
//! (`lyceum-play`) has the words for a full disk from it.
//!
//! **Must never** reach a network itself, nor a file but in its `files` module: the caller does
//! every request and every read and write the steps ask for, so the same steps run in a browser and
//! on a desktop. With the feature `files`, that module does the reads and writes for a program with
//! a disk and threads, given the requests.
//!
//! [`sources`] is the list of data sets on offer and where each archive is kept (built in, and
//! replaceable by a newer list, read the same way), and beside them the whole client installs the
//! launcher can get, each an archive's folder taken whole; [`mega`] is the archive host's public
//! links, its API's request and answer, and the file's decryption and MAC; [`archive`] reads zip
//! and 7z archives from the ranges it asks for; [`fetch`] drives getting one set or install
//! through all of it, step by step; [`disk`] is what a person reads when a disk is full.

pub mod archive;
pub mod disk;
pub mod fetch;
#[cfg(feature = "files")]
pub mod files;
pub mod mega;
pub mod sources;

pub use fetch::{DownloadEnd, Failure, FailureKind, Fetch, Next, Progress, Stage, Step, Write};
pub use sources::{CaptureSource, Catalogue, InstallSource, SetSource};

/// The file that marks a folder as not yet whole: every file is in and checked once it is gone.
pub const INCOMPLETE: &str = ".incomplete";

#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub mod testing;

#[cfg(test)]
mod tests;
