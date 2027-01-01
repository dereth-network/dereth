//! Shows a file in its folder, in the program the system has for folders.

use std::path::Path;
use std::process::{Command, Stdio};

/// Opens the folder `file` is in, and points at the file where the system can do that.
///
/// # Errors
/// The system has no such program, or it doesn't start.
pub fn reveal(file: &Path) -> Result<(), String> {
    let mut shows = command(file);
    shows.stdin(Stdio::null());
    shows.stdout(Stdio::null()).stderr(Stdio::null());
    let said = |e: std::io::Error| format!("couldn't open the folder of {}: {e}", file.display());
    let mut started = shows.spawn().map_err(said)?;
    // It is waited for, or it would stay behind as one that has ended and isn't gone.
    let waits = move || drop(started.wait());
    let thread = std::thread::Builder::new().name("lyceum folder".to_owned());
    thread.spawn(waits).map(drop).map_err(said)
}

#[cfg(windows)]
fn command(file: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut shows = Command::new(Path::new(&root).join("explorer.exe"));
    // The name stands in quotes after the comma, in one word with it. No name has a quote in it.
    shows.raw_arg(format!("/select,\"{}\"", file.display()));
    shows
}

#[cfg(target_os = "macos")]
fn command(file: &Path) -> Command {
    let mut shows = Command::new("/usr/bin/open");
    shows.arg("-R").arg(file);
    shows
}

#[cfg(not(any(windows, target_os = "macos")))]
fn command(file: &Path) -> Command {
    let mut shows = Command::new("xdg-open");
    shows.arg(file.parent().unwrap_or(file));
    shows
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_a_space_or_a_comma_is_one_name() {
        let shows = command(Path::new(r"C:\Lyceum\sent\axes, sharper.zip"));
        let args: Vec<_> = shows.get_args().collect();
        assert_eq!(args, [r#"/select,"C:\Lyceum\sent\axes, sharper.zip""#]);
    }
}
