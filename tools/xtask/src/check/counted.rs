//! `cargo test`, shown as it runs and counted crate by crate, so a run in which none of a crate's
//! tests ran is not taken for one in which they passed.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Command;

use super::norm;

/// What a run of `cargo test` did.
pub(super) struct Run {
    pub(super) ok: bool,
    /// The tests that ran, passed or failed, in each crate; an ignored test did not run.
    pub(super) ran: BTreeMap<String, u64>,
}

/// Run `cargo test` with `args` in `dir`, printing what it prints. `dirs` is each crate's
/// normalised directory.
pub(super) fn run(dir: &Path, args: &[&str], dirs: &[(String, String)]) -> Run {
    // Cargo's messages say which crate a test binary is of; its own output names only the file.
    let mut argv = vec!["test", "--message-format=json-render-diagnostics"];
    argv.extend(args);
    println!("$ cargo {}", argv.join(" "));
    let mut count = Count::new(dirs);
    let ok = shown(dir, &argv, &mut count).unwrap_or_else(|e| {
        eprintln!("failed to run cargo: {e}");
        false
    });
    Run { ok, ran: count.ran }
}

/// Run cargo, its two outputs on one pipe so that their lines keep their order.
fn shown(dir: &Path, argv: &[&str], count: &mut Count) -> std::io::Result<bool> {
    let (reader, writer) = std::io::pipe()?;
    // The command holds the pipe's writing end, and is dropped here for the reading to end.
    let mut child = Command::new("cargo")
        .args(argv)
        .current_dir(dir)
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn()?;
    for line in BufReader::new(reader).split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        if count.line(line.trim_end_matches('\r')) {
            println!("{line}");
        }
    }
    Ok(child.wait()?.success())
}

/// The count, taken from the run's lines in order.
struct Count<'a> {
    dirs: &'a [(String, String)],
    /// The crate of each test binary, by its file name, and of each library, by its name.
    binaries: BTreeMap<String, String>,
    libraries: BTreeMap<String, String>,
    /// The crate whose tests are running.
    current: Option<String>,
    ran: BTreeMap<String, u64>,
}

impl<'a> Count<'a> {
    fn new(dirs: &'a [(String, String)]) -> Self {
        Self {
            dirs,
            binaries: BTreeMap::new(),
            libraries: BTreeMap::new(),
            current: None,
            ran: BTreeMap::new(),
        }
    }

    /// Take in one line; whether it is one to show (cargo's messages are not).
    fn line(&mut self, line: &str) -> bool {
        if line.starts_with("{\"reason\":") {
            if let Ok(message) = serde_json::from_str(line) {
                self.message(&message);
                return false;
            }
        }
        let text = line.trim_start();
        if let Some(rest) = text.strip_prefix("Running ") {
            let binary = rest.rsplit_once('(').and_then(|(_, p)| p.strip_suffix(')'));
            if let Some(binary) = binary {
                self.current = self.binaries.get(file_name(binary)).cloned();
            }
        } else if let Some(library) = text.strip_prefix("Doc-tests ") {
            self.current = self.libraries.get(library).cloned();
        } else if let (Some(result), Some(krate)) =
            (text.strip_prefix("test result: "), &self.current)
        {
            *self.ran.entry(krate.clone()).or_default() += ran(result);
        }
        true
    }

    /// Take in one of cargo's messages: what a built file is, and of which crate.
    fn message(&mut self, message: &serde_json::Value) {
        let Some(manifest) = message["manifest_path"].as_str() else {
            return;
        };
        let dir = Path::new(manifest).parent().unwrap_or(Path::new(""));
        let dir = norm(&dir.to_string_lossy());
        let Some((krate, _)) = self.dirs.iter().find(|(_, d)| *d == dir) else {
            return;
        };
        if let Some(binary) = message["executable"].as_str() {
            self.binaries
                .insert(file_name(binary).to_owned(), krate.clone());
        } else if let Some(library) = message["target"]["name"].as_str() {
            self.libraries
                .insert(library.replace('-', "_"), krate.clone());
        }
    }
}

/// The last part of a path, whichever way its slashes lean.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The tests that ran, of a result line's counts (`ok. 3 passed; 0 failed; 1 ignored; ...`).
fn ran(result: &str) -> u64 {
    result
        .split(['.', ';'])
        .filter_map(|part| part.trim().split_once(' '))
        .filter(|(_, what)| ["passed", "failed"].contains(what))
        .filter_map(|(n, _)| n.parse::<u64>().ok())
        .sum()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (developer tooling)

    use super::*;

    /// **Each crate's tests are counted as its own**, two crates' targets of one name apart, its
    /// doc tests with them and its ignored tests not; cargo's messages are not shown.
    #[test]
    fn a_runs_tests_are_counted_for_the_crate_each_binary_is_of() {
        let dirs =
            [("a-one", "/w/a"), ("b", "/w/b"), ("c", "/w/c")].map(|(n, d)| (n.to_owned(), norm(d)));
        let mut count = Count::new(&dirs);
        let mut shown = Vec::new();
        for line in [
            r#"{"reason":"compiler-artifact","manifest_path":"/w/a/Cargo.toml","target":{"name":"a-one"},"executable":null}"#,
            r#"{"reason":"compiler-artifact","manifest_path":"/w/a/Cargo.toml","target":{"name":"cpu"},"executable":"/w/target/deps/cpu-11"}"#,
            r#"{"reason":"compiler-artifact","manifest_path":"/w/b/Cargo.toml","target":{"name":"cpu"},"executable":"C:\\w\\target\\deps\\cpu-22.exe"}"#,
            r#"{"reason":"compiler-artifact","manifest_path":"/else/Cargo.toml","target":{"name":"cpu"},"executable":"/else/cpu-33"}"#,
            r#"{"reason":"build-finished","success":true}"#,
            "     Running tests/cpu/main.rs (target/deps/cpu-11)",
            "test result: FAILED. 3 passed; 1 failed; 2 ignored; 0 measured; 9 filtered out; finished in 0.10s",
            r"     Running tests\cpu\main.rs (target\deps\cpu-22.exe)",
            "test result: ok. 0 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            "     Running tests/cpu/main.rs (target/deps/cpu-33)",
            "test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            "   Doc-tests a_one",
            "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        ] {
            if count.line(line) {
                shown.push(line);
            }
        }
        assert_eq!(
            count.ran,
            BTreeMap::from([("a-one".to_owned(), 6), ("b".to_owned(), 0)])
        );
        assert_eq!(shown.len(), 8, "{shown:?}");
    }
}
