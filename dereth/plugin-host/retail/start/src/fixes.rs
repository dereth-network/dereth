//! The client fixes' switches: which fixes there are, whether each is on when nothing says
//! otherwise, and the player's file of them in the host's settings folder.
//!
//! Each fix's default ([`FIXES`]), then the player's own file ([`FILE`], one line a fix:
//! `palette-leak = true`), then the starter's `--fix <name>=on|off` for that start. What each fix
//! changes in the client is the host's.
//!
//! | fix | default | what it mends |
//! |---|---|---|
//! | `palette-leak` | on | every modified palette (the colors of creatures, armor and items) took one reference too many and was never let go: memory the client loses all the time it runs |
//! | `shared-data` | on | a second client couldn't start beside a first: the client refused to run while another did, and it shared its data files for reading only, while it opened them for writing too. The fix lets it run and shares them for reading and writing, keeping the client's own choice of access (`-rodat`) |
//! | `large-address` | on | the client pads what it packs and unpacks to four bytes by a signed remainder of the address, which pads four bytes too far for anything above two gigabytes, where the client may be given memory: the fix takes the remainder unsigned |
//! | `close-on-disconnect` | off | the screen the client shows when its server is gone waits for a press forever: with the fix, the host ends the client, as its own close does, five seconds into that screen (once more at twenty-five, then it gives up and says so) |
//! | `full-screen-fallback` | on | where the system refuses the client the screen to itself (exclusive full screen), the client gave up with a graphics error and quit: with the fix, the graphics device is made or reset the same size in a window instead, which the client places over the whole screen |
//! | `view-fit` | on | after the display shrank (another client taking the screen smaller, or a smaller mode), the 3D view shrank with it and stayed small, saved with the character: with the fix, the host keeps the view as it was before a shrink it saw, for the character, and puts it back when the display is that size again; a view the player sized is left alone |
//! | `fellowship-withdrawal` | on | the client left a fellowship invitation's box up after the server took the invitation back, so a later click answered nothing and later invitations got no box: with the fix, the host closes that invitation's box when the server takes it back, and nothing is sent |

use std::collections::BTreeMap;
use std::path::Path;

/// One client fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fix {
    /// Its name, in the player's file and the starter's `--fix`.
    pub name: &'static str,
    /// Whether it is on when nothing says otherwise.
    pub on: bool,
    /// What it does, as a player reads it beside its checkbox.
    pub label: &'static str,
}

/// Each fix, in the order they are listed.
pub const FIXES: &[Fix] = &[
    Fix {
        name: "palette-leak",
        on: true,
        label: "Fix the palette memory leak",
    },
    Fix {
        name: "large-address",
        on: true,
        label: "Fix memory use above 2 GB",
    },
    Fix {
        name: "shared-data",
        on: true,
        label: "Allow more than one client",
    },
    // Not a change to the client's code: the host's own frames.
    Fix {
        name: "close-on-disconnect",
        on: false,
        label: "Close when the server is gone",
    },
    Fix {
        name: "full-screen-fallback",
        on: true,
        label: "Use a window when full screen fails",
    },
    Fix {
        name: "view-fit",
        on: true,
        label: "Keep the 3D view's size",
    },
    // Not a change to the client's code: the host's own frames.
    Fix {
        name: "fellowship-withdrawal",
        on: true,
        label: "Close expired fellowship invitations",
    },
];

/// The player's file of switches, in the host's settings folder.
pub const FILE: &str = "client-fixes.toml";

/// Whether `name` is one of the fixes.
#[must_use]
pub fn known(name: &str) -> bool {
    FIXES.iter().any(|f| f.name == name)
}

/// Which fixes are on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switches {
    on: BTreeMap<&'static str, bool>,
}

impl Default for Switches {
    /// Each fix at its default.
    fn default() -> Self {
        Self {
            on: FIXES.iter().map(|f| (f.name, f.on)).collect(),
        }
    }
}

impl Switches {
    /// The switches as the player's file `text` sets them, from the defaults: each line
    /// `name = true` or `name = false`. What the file gets wrong (a fix it doesn't know, a value
    /// that isn't true or false, a file that doesn't read) leaves the default, and is answered as
    /// lines for the host's log.
    #[must_use]
    pub fn read(text: &str) -> (Self, Vec<String>) {
        let mut s = Self::default();
        let mut said = Vec::new();
        let doc: toml::Table = match text.parse() {
            Ok(d) => d,
            Err(e) => {
                said.push(format!(
                    "client fixes: {FILE} does not read, so every fix is at its default: {e}"
                ));
                return (s, said);
            }
        };
        for (name, v) in &doc {
            match v.as_bool() {
                _ if !known(name) => {
                    said.push(format!("client fixes: {FILE}: there is no client fix called {name}"));
                }
                Some(on) => {
                    let _ = s.set(name, on);
                }
                None => said.push(format!(
                    "client fixes: {FILE}: {name} is neither true nor false, so it is left at its default"
                )),
            }
        }
        (s, said)
    }

    /// The switches the player's file in the settings folder `folder` sets: every default when
    /// there is no file.
    #[must_use]
    pub fn read_in(folder: &Path) -> (Self, Vec<String>) {
        std::fs::read_to_string(folder.join(FILE))
            .map_or_else(|_| (Self::default(), Vec::new()), |text| Self::read(&text))
    }

    /// Fix `name` on or off.
    ///
    /// # Errors
    /// No fix is called `name`.
    pub fn set(&mut self, name: &str, on: bool) -> Result<(), String> {
        match self.on.iter_mut().find(|(n, _)| **n == name) {
            Some((_, v)) => {
                *v = on;
                Ok(())
            }
            None => Err(format!("there is no client fix called {name}")),
        }
    }

    /// Fix `name` alone on, every other off (a fix there isn't leaves them all off).
    #[must_use]
    pub fn only(name: &str) -> Self {
        let mut s = Self::default();
        for v in s.on.values_mut() {
            *v = false;
        }
        let _ = s.set(name, true);
        s
    }

    /// Whether fix `name` is on; never for a fix there isn't.
    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.on.get(name).copied().unwrap_or(false)
    }
}

/// The player's file `text` (none when there is no file) with fix `name` switched `on`: the rest
/// of what it says is kept.
///
/// # Errors
/// No fix is called `name`, or the file there is doesn't read (it is not written over).
pub fn switched(text: Option<&str>, name: &str, on: bool) -> Result<String, String> {
    if !known(name) {
        return Err(format!("there is no client fix called {name}"));
    }
    let mut doc: toml::Table = text
        .unwrap_or_default()
        .parse()
        .map_err(|e| format!("{FILE} does not read, so it is left as it is: {e}"))?;
    doc.insert(name.to_owned(), toml::Value::Boolean(on));
    toml::to_string(&doc).map_err(|e| e.to_string())
}

/// Switch fix `name` `on` in the player's file in the settings folder `folder`, which is made
/// when there is none.
///
/// # Errors
/// As [`switched`], or the file can't be read or written.
pub fn switch_in(folder: &Path, name: &str, on: bool) -> Result<(), String> {
    let file = folder.join(FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let text = switched(text.as_deref(), name, on)?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// The starter's `--fix` value, `<name>=on` or `<name>=off`, as the fix and whether it is on.
///
/// # Errors
/// No fix is called that, or the value is neither `on` nor `off`.
pub fn parse_switch(text: &str) -> Result<(String, bool), String> {
    let (name, value) = text
        .split_once('=')
        .ok_or_else(|| format!("--fix {text}: give it as <name>=on or <name>=off"))?;
    if !known(name) {
        let names: Vec<&str> = FIXES.iter().map(|f| f.name).collect();
        return Err(format!(
            "--fix {text}: there is no client fix called {name} (the fixes: {})",
            names.join(", ")
        ));
    }
    match value {
        "on" => Ok((name.to_owned(), true)),
        "off" => Ok((name.to_owned(), false)),
        _ => Err(format!("--fix {text}: {value} is neither on nor off")),
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the client fixes' defaults and the player's file of them).

    use super::*;

    /// Every fix is on to begin with except closing on a lost server.
    #[test]
    fn every_fix_is_on_by_default_but_closing_on_a_lost_server() {
        let s = Switches::default();
        for f in FIXES {
            assert_eq!(
                s.is_on(f.name),
                f.name != "close-on-disconnect",
                "{}",
                f.name
            );
            assert!(!f.label.is_empty());
        }
        assert!(!s.is_on("faster"));
    }

    /// A switch written to the player's file reads back as set, the file's other lines are kept,
    /// and a fix never switched stays at its default.
    #[test]
    fn a_switch_written_to_the_players_file_reads_back_and_keeps_the_rest() {
        let text = switched(None, "close-on-disconnect", true).unwrap();
        let (s, said) = Switches::read(&text);
        assert!(said.is_empty(), "{said:?}");
        assert!(s.is_on("close-on-disconnect"));
        assert!(s.is_on("view-fit"), "never switched: its default");
        let text = switched(Some(&text), "view-fit", false).unwrap();
        let (s, _) = Switches::read(&text);
        assert!(s.is_on("close-on-disconnect"), "kept");
        assert!(!s.is_on("view-fit"));
        let text = switched(Some("note = \"mine\"\n"), "palette-leak", false).unwrap();
        assert!(text.contains("note = \"mine\""), "{text}");
        assert!(switched(None, "faster", true)
            .unwrap_err()
            .contains("no client fix called faster"));
        assert!(switched(Some("= ="), "view-fit", true)
            .unwrap_err()
            .contains("left as it is"));
    }

    /// The file is made in the settings folder when there is none, and read from there.
    #[test]
    fn the_players_file_is_made_in_the_settings_folder() {
        let dir =
            std::env::temp_dir().join(format!("dereth-retail-start-fixes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Switches::read_in(&dir), (Switches::default(), Vec::new()));
        switch_in(&dir, "shared-data", false).unwrap();
        let (s, said) = Switches::read_in(&dir);
        assert!(said.is_empty(), "{said:?}");
        assert!(!s.is_on("shared-data"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
