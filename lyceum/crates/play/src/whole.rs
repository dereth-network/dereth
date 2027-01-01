//! Files that are there whole or not at all.

use std::fs::File;
use std::io::{Result, Write as _};
use std::path::Path;

/// Makes `text` what the file at `path` holds: all of it, or what was there stays. It is on the
/// disk before it takes the other's place, or the file would be empty when the power goes.
pub(crate) fn replace(path: &Path, text: &str) -> Result<()> {
    let mut new = path.file_name().unwrap_or_default().to_os_string();
    new.push(".new");
    let new = path.with_file_name(new);
    let on_disk = |mut f: File| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    };
    let written = File::create(&new).and_then(on_disk);
    let done = written.and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}
