//! Dumps of an ACE server's databases, made from the databases themselves. They are only read.

use std::path::{Path, PathBuf};

use super::config::Databases;
use crate::steps::Steps;

/// The three dump files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dumps {
    pub auth: PathBuf,
    pub shard: PathBuf,
    pub world: PathBuf,
}

/// Dumps `databases`, those of the ACE in the folder `ace`, into the empty folder `into`.
pub(crate) fn dump(
    _databases: &Databases,
    _ace: &Path,
    _into: &Path,
    _steps: &Steps,
) -> Result<Dumps, String> {
    Err("Dump the three databases, and name the files with --auth, --shard and --world.".to_owned())
}

/// Whether a server answers at the address ACE's settings give it.
pub(crate) fn is_running(_host: &str, _port: u16) -> bool {
    false
}
