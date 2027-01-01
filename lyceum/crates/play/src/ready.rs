//! A month made ready in a folder by the server's import tool, and the server's settings there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml_edit::{table, value, DocumentMut, Item};

use crate::whole;

/// What making a month ready takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosting {
    /// The world's file, and the month's id.
    pub world: PathBuf,
    pub month: String,
    /// The folder of every row of the month.
    pub rows: PathBuf,
    /// The folder of the world's own artwork that isn't saved, if there is any.
    pub artwork: Option<PathBuf>,
    /// The folder it is made in, which may host it already.
    pub out: PathBuf,
    /// Where the server listens on the loopback.
    pub port: u16,
    /// Whether data files that aren't on this computer may be downloaded.
    pub fetch: bool,
}

/// How a month that is ready is served and joined: what the import tool says last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Joining {
    /// The server's configuration.
    pub config: PathBuf,
    pub host: String,
    pub port: u16,
    /// Whether this computer has the end-of-retail data files, which the game draws its interface
    /// from.
    pub end_of_retail: bool,
    /// The game's switches for the month's data files and its rules.
    pub client: Vec<String>,
}

/// Why a month isn't ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unready {
    /// Files that aren't on this computer: each a line for the person.
    Missing(Vec<String>),
    /// Why, as the tool says it.
    Why(String),
}

/// The import tool's command line that makes a month ready, its data files looked for in `files`
/// too, and those it downloads kept in `keep`.
pub(crate) fn switches(
    h: &Hosting,
    files: &[PathBuf],
    keep: Option<&Path>,
) -> Vec<std::ffi::OsString> {
    let mut out: Vec<std::ffi::OsString> = ["world", "host", &h.month, "--json"]
        .map(Into::into)
        .to_vec();
    let port = format!("127.0.0.1:{}", h.port);
    for (switch, of) in [
        ("--world", h.world.as_os_str()),
        ("--rows", h.rows.as_os_str()),
        ("--out", h.out.as_os_str()),
        ("--listen", port.as_ref()),
    ] {
        out.extend([switch.into(), of.to_owned()]);
    }
    if let Some(artwork) = &h.artwork {
        out.extend(["--artwork".into(), artwork.into()]);
    }
    out.extend(looked_in(files, keep));
    // How far a download is, or none.
    out.push(if h.fetch { "--progress" } else { "--offline" }.into());
    out
}

/// The switches that have the import tool look for data files in `files` too, and in `keep`, where
/// those it downloads are kept.
fn looked_in(files: &[PathBuf], keep: Option<&Path>) -> Vec<std::ffi::OsString> {
    let mut out: Vec<std::ffi::OsString> = Vec::new();
    // A folder is one of data files or of captures: the tool finds what is in it.
    for f in files {
        for switch in ["--dats", "--captures"] {
            out.extend([switch.into(), f.into()]);
        }
    }
    if let Some(keep) = keep {
        out.extend(["--keep".into(), keep.into()]);
    }
    out
}

/// The import tool's command line that says whether the game has the end-of-retail files for the
/// month `month` of `world`, which are looked for where making the month ready looks for them.
pub(crate) fn asks_end_of_retail(
    (world, month): (&Path, &str),
    files: &[PathBuf],
    keep: Option<&Path>,
) -> Vec<std::ffi::OsString> {
    let mut out: Vec<std::ffi::OsString> = ["world", "host", month, "--end-of-retail", "--world"]
        .map(Into::into)
        .to_vec();
    out.push(world.into());
    out.extend(looked_in(files, keep));
    out
}

/// What the import tool answers to that: `said` and `complained` are its two outputs, `well` whether
/// it ended well.
pub(crate) fn heard_end_of_retail(
    well: bool,
    said: &str,
    complained: &str,
) -> Result<bool, String> {
    #[derive(Deserialize)]
    struct Has {
        end_of_retail: bool,
    }
    if !well {
        return Err(plainly(complained));
    }
    let has: Has = last_line(said)?;
    Ok(has.end_of_retail)
}

/// The import tool's last line, which is for a program.
fn last_line<T: serde::de::DeserializeOwned>(said: &str) -> Result<T, String> {
    let last = said.trim_end().lines().next_back().unwrap_or_default();
    serde_json::from_str(last).map_err(|e| format!("couldn't read the import tool's output: {e}"))
}

/// What the import tool `complained` of, without its own name.
fn plainly(complained: &str) -> String {
    let why = complained.trim();
    let names = ["empyrean-import world: ", "empyrean-import: "];
    let why = names
        .iter()
        .find_map(|n| why.strip_prefix(n))
        .unwrap_or(why);
    if why.is_empty() {
        "the import tool stopped without an error message".to_owned()
    } else {
        why.to_owned()
    }
}

/// What the import tool says last of a month whose files aren't here, when they can all be
/// downloaded.
#[derive(Deserialize)]
struct Lacks {
    missing: Bytes,
}

#[derive(Deserialize)]
struct Bytes {
    bytes: u64,
}

/// A line of the import tool about a download: of what, and how many bytes of it are in.
#[derive(Deserialize)]
struct Got {
    what: String,
    done: u64,
}

/// The bytes downloaded so far, as the import tool's lines tell of each download.
#[derive(Default)]
pub(crate) struct Tally {
    now: BTreeMap<String, u64>,
    /// Those of files that are through: a download of several counts each from nothing.
    through: u64,
}

impl Tally {
    /// All of them after `line`; `None` for a line about something else.
    pub(crate) fn hear(&mut self, line: &str) -> Option<u64> {
        let Got { what, done } = serde_json::from_str(line).ok()?;
        let was = self.now.insert(what, done);
        self.through += was.filter(|was| *was > done).unwrap_or_default();
        Some(self.through + self.now.values().sum::<u64>())
    }
}

/// What the tool's words mean: `said` and `complained` are its two outputs, `well` whether it
/// ended well.
pub(crate) fn heard(well: bool, said: &str, complained: &str) -> Result<Joining, Unready> {
    if well {
        return last_line(said).map_err(Unready::Why);
    }
    if let Ok(Lacks { missing }) = last_line(said) {
        let size = missing.bytes.div_ceil(1_000_000);
        let what = format!("The game's data files from that time ({size} MB)");
        return Err(Unready::Missing(vec![what]));
    }
    if let Some((_, missing)) = complained.split_once(" can't be hosted yet:") {
        let missing = missing.lines().map(str::trim).filter(|l| !l.is_empty());
        return Err(Unready::Missing(missing.map(str::to_owned).collect()));
    }
    Err(Unready::Why(plainly(complained)))
}

/// Sets what a month played alone, over files that are here, needs otherwise in the server's
/// configuration `config`, and leaves the rest as it is. The folder of the month's own data files,
/// when it has some.
///
/// # Errors
/// A file that doesn't read, or can't be written.
pub fn settle(config: &Path) -> Result<Option<PathBuf>, String> {
    let said = |e: &dyn std::fmt::Display| format!("{}: {e}", config.display());
    let text = std::fs::read_to_string(config).map_err(|e| said(&e))?;
    let mut all: DocumentMut = text.parse().map_err(|e| said(&e))?;
    let mut set = |within: &str, key: &str, to: Item| {
        let within = all.entry(within).or_insert_with(table);
        if let Some(t) = within.as_table_like_mut() {
            t.insert(key, to);
        }
    };
    // The game reads the same files the server does, so none are sent to it, and what is only
    // needed to send them isn't made: that is most of the server's start.
    set("dat_overlay", "patching", value(false));
    // Towns are loaded when someone comes to them.
    set("server", "landblock_preloading", value(false));
    set("server", "update", value("off"));
    set("status", "udp_ping", value(false));
    let now = all.to_string();
    if now != text {
        // Whole or not at all: one cut short would keep the month from being played again.
        whole::replace(config, &now).map_err(|e| said(&e))?;
    }
    let own = all.get("dat_overlay").and_then(|t| t.get("path"));
    let own = own.and_then(Item::as_str).filter(|p| !p.is_empty());
    let dir = config.parent().unwrap_or(Path::new(""));
    Ok(own.map(|p| dir.join(p)))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a month being made, made ready to play)
    use super::*;

    #[test]
    fn the_tool_is_told_everything_and_may_download_only_when_it_may() {
        let mut h = Hosting {
            world: "w/world.toml".into(),
            month: "2012-02-master-of-arms".into(),
            rows: "rows".into(),
            artwork: None,
            out: "out".into(),
            port: 9100,
            fetch: false,
        };
        let line = |h: &Hosting| {
            let all = switches(h, &["files".into()], Some(Path::new("library")));
            all.join(" ".as_ref()).into_string().unwrap()
        };
        assert_eq!(
            line(&h),
            "world host 2012-02-master-of-arms --json --world w/world.toml --rows rows --out out \
             --listen 127.0.0.1:9100 --dats files --captures files --keep library --offline"
        );
        h.fetch = true;
        assert!(line(&h).ends_with("--captures files --keep library --progress"));
        h.artwork = Some("own".into());
        assert!(line(&h).contains("--listen 127.0.0.1:9100 --artwork own --dats files"));
    }

    #[test]
    fn the_end_of_retail_files_are_asked_for_in_the_folders_a_month_is_made_with() {
        let (files, keep) = (["a".into(), "b".into()], Some(Path::new("library")));
        let asked = asks_end_of_retail((Path::new("w/world.toml"), "2003-06"), &files, keep);
        let asked = asked.join(" ".as_ref()).into_string().unwrap();
        let folders = "--dats a --captures a --dats b --captures b --keep library";
        let line = "world host 2003-06 --end-of-retail --world w/world.toml";
        assert_eq!(asked, format!("{line} {folders}"));
        let h = Hosting {
            world: "w/world.toml".into(),
            month: "2003-06".into(),
            rows: "rows".into(),
            artwork: None,
            out: "out".into(),
            port: 9100,
            fetch: true,
        };
        let made = switches(&h, &files, keep).join(" ".as_ref());
        assert!(made.into_string().unwrap().contains(folders));

        let heard = heard_end_of_retail;
        assert_eq!(heard(true, "{\"end_of_retail\":false}\n", ""), Ok(false));
        assert_eq!(heard(true, "{\"end_of_retail\":true}\n", ""), Ok(true));
        assert!(heard(true, "usage", "").is_err());
        let why = heard(false, "", "empyrean-import world: there is no such month\n");
        assert_eq!(why, Err("there is no such month".to_owned()));
    }

    #[test]
    fn what_the_tool_says_is_how_to_join_what_is_missing_or_why() {
        let said = "Master of Arms\nBuilding ...\n{\"config\":\"a/empyrean.toml\",\"host\":\
                    \"127.0.0.1\",\"port\":9100,\"end_of_retail\":true,\"client\":[\"--era\",\"eor\"]}\n";
        let join = heard(true, said, "").unwrap();
        assert_eq!((join.port, join.end_of_retail), (9100, true));
        assert_eq!(join.client, ["--era", "eor"]);
        assert!(matches!(heard(true, "done", ""), Err(Unready::Why(_))));
        let missing =
            "empyrean-import: 2002-01 can't be hosted yet:\n  The capture a is not here.\n  \
                       Nor is b.\n";
        assert_eq!(
            heard(false, "Master", missing),
            Err(Unready::Missing(vec![
                "The capture a is not here.".into(),
                "Nor is b.".into()
            ]))
        );
        // What can all be downloaded is one line, with its size.
        let said = "Master\n{\"missing\":{\"bytes\":729000001}}\n";
        assert_eq!(
            heard(false, said, missing),
            Err(Unready::Missing(vec![
                "The game's data files from that time (730 MB)".into()
            ]))
        );
        let why = heard(false, "", "empyrean-import: the disk is full\n");
        assert_eq!(why, Err(Unready::Why("the disk is full".into())));
        let why = heard(false, "", "empyrean-import world: the disk is full\n");
        assert_eq!(why, Err(Unready::Why("the disk is full".into())));
        assert!(matches!(heard(false, "", ""), Err(Unready::Why(w)) if !w.is_empty()));
    }

    #[test]
    fn what_is_downloaded_is_counted_over_every_file() {
        let mut tally = Tally::default();
        let line = |what: &str, done: u64| {
            format!(r#"{{"step":"downloading","what":"{what}","done":{done},"total":null}}"#)
        };
        assert_eq!(tally.hear(&line("a", 5)), Some(5));
        assert_eq!(tally.hear(&line("a", 9)), Some(9));
        assert_eq!(tally.hear(r#"{"step":"unpacking","what":"a"}"#), None);
        assert_eq!(tally.hear("Base data files: here"), None);
        assert_eq!(tally.hear(&line("b", 2)), Some(11));
        // The next file of the first.
        assert_eq!(tally.hear(&line("a", 1)), Some(12));
        assert_eq!(tally.hear(&line("a", 4)), Some(15));
    }

    #[test]
    fn the_servers_settings_are_made_those_of_one_player_and_the_rest_is_kept() {
        let dir = std::env::temp_dir().join(format!("lyceum-play-settle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("empyrean.toml");
        let text = "# Mine\n[server]\nworld_name = \"W\"\nlandblock_preloading = true # why\n\n\
                    [dat_overlay]\npath = \"months/a/overlay\"\n";
        std::fs::write(&config, text).unwrap();
        // What has the file open reads all of what was there.
        let mut open = std::fs::File::open(&config).unwrap();
        assert_eq!(settle(&config).unwrap(), Some(dir.join("months/a/overlay")));
        let mut was = String::new();
        std::io::Read::read_to_string(&mut open, &mut was).unwrap();
        assert_eq!(was, text);
        drop(open);
        let now = std::fs::read_to_string(&config).unwrap();
        for part in [
            "# Mine",
            "world_name = \"W\"",
            "landblock_preloading = false",
            "patching = false",
            "udp_ping = false",
        ] {
            assert!(now.contains(part), "{part}: {now}");
        }
        // Twice is once.
        settle(&config).unwrap();
        assert_eq!(std::fs::read_to_string(&config).unwrap(), now);
        // A month over the base files as they are has none of its own.
        std::fs::write(&config, "[dat_overlay]\npath = \"\"\n").unwrap();
        assert_eq!(settle(&config).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
