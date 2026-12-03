//! Every program the launcher starts is made here, so that none of them is given a maintainer's
//! GitHub token ([`TOKEN_VAR`]): a game's client runs plugins others wrote, and a server or a tool
//! has no use for it. [`command`] makes each one with the token taken out of the environment it
//! would inherit, and [`crate::components::command`], which most of them go through, starts from
//! it. Only the launcher itself keeps it, to stay on drafts: started again after it updates
//! ([`launcher_again`]), and as a hosted world's supervisor ([`launcher_as_host`]), whose world and
//! server then follow drafts too.
//!
//! A test fails on a `Command::new` anywhere else in the launcher. Two starts can't come through
//! here, and both are the launcher itself: Windows' elevation prompt runs it to install a service
//! or let an account control one (`ShellExecuteExW`, which takes no environment to change), and on
//! macOS and Linux Tauri starts it again after an update, with this one's environment and so the
//! token.

use std::ffi::OsStr;
use std::process::Command;

use crate::github::TOKEN_VAR;

/// The command that runs `program`, without the GitHub token in its environment.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env_remove(TOKEN_VAR);
    command
}

/// The command that starts the launcher at `exe` again once it has updated itself: the one program
/// that keeps the token, so a maintainer's launcher stays on drafts.
// Used on Windows: elsewhere Tauri starts the launcher again itself.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn launcher_again(exe: &std::path::Path) -> Command {
    Command::new(exe)
}

/// The command that starts the launcher's copy at `exe` as a hosted world's supervisor, which keeps
/// the token: its checks for the world's and its server's updates take drafts, as this launcher
/// does.
pub fn launcher_as_host(exe: &std::path::Path) -> Command {
    Command::new(exe)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the programs the launcher starts, and a maintainer's GitHub token kept from them).

    use std::path::{Path, PathBuf};

    use super::*;

    /// What `command` does with the token: `Some(None)` takes it out of the environment the
    /// program inherits, `None` leaves that environment as it is.
    fn token(command: &Command) -> Option<Option<&OsStr>> {
        command
            .get_envs()
            .find(|(name, _)| *name == OsStr::new(TOKEN_VAR))
            .map(|(_, value)| value)
    }

    #[test]
    fn a_program_the_launcher_starts_does_not_see_the_github_token() {
        assert_eq!(token(&command("auberean")), Some(None));
        // A program started through the components' command, as servers and tools are, alike.
        let server = crate::components::command(Path::new("empyrean-server"));
        assert_eq!(token(&server), Some(None));
    }

    #[test]
    fn the_launcher_started_again_after_an_update_keeps_the_github_token() {
        assert_eq!(token(&launcher_again(Path::new("dereth"))), None);
    }

    #[test]
    fn a_hosted_world_s_supervisor_keeps_the_github_token() {
        assert_eq!(token(&launcher_as_host(Path::new("dereth-host"))), None);
        // As a world is started: in the background, with its folder.
        let started = crate::hosts::supervisor(Path::new("dereth-host"), Path::new("world"));
        assert_eq!(token(&started), None);
        assert_eq!(started.get_program(), OsStr::new("dereth-host"));
        assert_eq!(
            started.get_args().next(),
            Some(OsStr::new("--run-host")),
            "it runs as the supervisor"
        );
    }

    /// The Rust sources under `dir`, into `out`.
    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("its entry").path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The places in `text` that make a command themselves, by line: a `Command::new` that is not
    /// the end of a longer name.
    fn own_commands(text: &str) -> Vec<usize> {
        const NEW: &str = "Command::new";
        text.lines()
            .enumerate()
            .filter(|(_, line)| {
                line.match_indices(NEW).any(|(at, _)| {
                    !line[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                })
            })
            .map(|(n, _)| n + 1)
            .collect()
    }

    #[test]
    fn a_longer_name_ending_in_command_is_not_a_command_made_elsewhere() {
        let text = "let a = PadCommand::new();\nlet b = std::process::Command::new(\"x\");\n";
        assert_eq!(own_commands(text), [2]);
        assert_eq!(own_commands("let c = Command::new(\"y\");"), [1]);
    }

    #[test]
    fn every_program_the_launcher_starts_is_made_here() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        sources(&root.join("src"), &mut files);
        for krate in std::fs::read_dir(root.join("crates")).expect("the launcher's crates") {
            let src = krate.expect("a crate").path().join("src");
            if src.is_dir() {
                sources(&src, &mut files);
            }
        }
        let here = root.join("src").join("spawn.rs");
        assert!(files.contains(&here), "the launcher's sources are read");
        let elsewhere: Vec<String> = files
            .iter()
            .filter(|file| **file != here)
            .flat_map(|file| {
                let text = std::fs::read_to_string(file).expect("a source file");
                let shown = file
                    .strip_prefix(root)
                    .unwrap_or(file)
                    .display()
                    .to_string();
                own_commands(&text)
                    .into_iter()
                    .map(move |line| format!("{shown}:{line}"))
            })
            .collect();
        assert!(
            elsewhere.is_empty(),
            "start these through crate::spawn::command, which keeps the GitHub token from them: {elsewhere:?}"
        );
    }
}
