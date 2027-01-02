//! The command line.
//!
//! ```text
//! lyceum-editor <world.toml> [--dats <dir>] [--classic-dats <dir>] [--ac2-dats <dir>] [--pack <name>]
//!               [--landblock <XXYY> [--at <X,Y>]]
//!               [--weenies <sql> | --no-weenies] [--schema <json>] [--thumbnails <dir>]
//!               [--repo <world.toml>] [--on <overlay>]
//!               [--radius <n>]
//!               [--empyrean <dir>] [--live-dir <dir>] [--live] [--keep <dir>]
//!               [--renderer vulkan|d3d12|wgpu]
//!               [--headless] [--size <w>x<h>] [--frames <n>] [--script <file>]
//!               [--capture-at <frame>:<png>]...
//! lyceum-editor --months <world.toml> [--open <file>] [--empyrean <dir>] [--databases <dir>]
//!     [--dats <dir>]…
//! lyceum-editor --write-text [<toml>] [--overwrite]
//! ```
//!
//! - `--months`: opens the world, or the one in the folder named, at any of its months, in the
//!   workspace its content is changed and sent for review in ([`crate::months`]). `--databases` is
//!   the folder of world databases, the import tool's own otherwise. Each `--dats` is a folder of
//!   data files, of either layout, or of captures of them, for the land its map shows; it needs
//!   none. `--open` is a file that someone sent: a change to the world, to look through, or the
//!   answer to one that was sent.
//! - `--dats`: the player's data files (the later set); the folder the client would find otherwise.
//!   For a world that starts from a month of another it may be given more than once, as `--months`
//!   takes it: what the month's files are made from is looked for in all of them.
//! - `--classic-dats`: the files from before Throne of Destiny (`portal.dat`, `cell.dat`), which an
//!   Infiltration world is built on, when they are not beside the later ones.
//! - `--keep`: the folder Edit Content, opened from the editor, keeps what it downloads in.
//! - `--ac2-dats`: the player's Asheron's Call 2 install, which the AC2 dungeon kits a world's packs ask
//!   for (`[[ac2-kit]]`) are made from.
//! - `--pack`: the pack edits are written into; the world's last otherwise.
//! - `--landblock`: where the camera starts; the first landblock the world's packs edit otherwise.
//!   `--at` is a place in it, in its own meters.
//! - `--weenies`: ACE SQL (an export or a dump) naming the server's own weenies' setups and names,
//!   so a spawn of one is drawn and the model browser names the models they are drawn with. The
//!   newest world database `empyrean-import fetch` keeps in the user's cache folder otherwise, read
//!   while the editor runs; `--no-weenies` reads none.
//! - `--schema`: the server's names for the weenie forms, as `empyrean-import schema` writes them;
//!   otherwise written by that tool when it stands beside the editor, else the forms show numbers.
//! - `--thumbnails`: the folder the model browser's pictures are kept in; the user's cache folder
//!   otherwise.
//! - `--repo`: a world repository (Empyrean's world of layers) the Rows tab opens on, its newest
//!   layer's weenies edited.
//! - `--on`: the land a world repository opened as the world is built over, the converter's
//!   overlay its `[land]` pins; remembered for the repository once it is.
//! - `--radius`: how many landblocks either side are drawn (2 by default).
//! - `--empyrean`: the folder of the server's programs (`empyrean-server`, `empyrean-import`), for
//!   the editor's own world and the forms' names; beside the editor otherwise.
//! - `--live-dir`: the persistent playtest folder; `.playtest/world` beside the world otherwise.
//!   Its world database is made from the server's SQL that
//!   `--weenies` names (or the one in the user's cache). `--live` starts that world as the editor
//!   opens.
//! - `--headless`: no window; the frames are drawn off screen on the machine's graphics card.
//!   `--frames` ends the run, `--script` runs a list of edits and pointer events by frame
//!   ([`crate::script`]), and `--capture-at` writes the frame drawn then as a PNG.
//! - `--text`: the file the editor's text is read from; `lyceum-text.toml` in its settings folder
//!   otherwise.
//! - `--write-text`: writes every piece of the editor's built-in text to `lyceum-text.toml` in its
//!   settings folder, or to the file named, and starts nothing; a file already there is kept
//!   unless `--overwrite` is given.

use std::path::PathBuf;

use dereth_primitives::EraId;

/// The command line, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub world: PathBuf,
    pub dats: Option<PathBuf>,
    /// Every folder of data files that was named.
    pub folders: Vec<PathBuf>,
    /// The folder Edit Content keeps what it downloads in, when it is opened from here.
    pub keep: Option<PathBuf>,
    /// The files from before Throne of Destiny, when they are not beside the later ones.
    pub classic_dats: Option<PathBuf>,
    /// The player's Asheron's Call 2 install, which the AC2 dungeon kits a world asks for are made
    /// from.
    pub ac2: Option<PathBuf>,
    pub pack: Option<String>,
    pub landblock: Option<u16>,
    /// Where in it, in its own meters.
    pub at: Option<[f64; 2]>,
    pub weenies: Option<PathBuf>,
    /// The server's names for the weenie forms (`empyrean-import schema`'s file).
    pub schema: Option<PathBuf>,
    /// A world repository the Rows tab opens on, and whose weenies are edited.
    pub repo: Option<PathBuf>,
    /// The land a world repository opened as the world is built over: its converted overlay.
    pub on: Option<PathBuf>,
    /// The era of the files the world is built on, when it isn't the world's file that says it.
    pub era: Option<EraId>,
    /// Whether to read the server database in the user's cache when `weenies` names none.
    pub server_database: bool,
    pub thumbnails: Option<PathBuf>,
    pub radius: u32,
    /// The editor's own world: the server's programs, its world database, its folder, whether it
    /// starts at once, and the client that plays it.
    pub empyrean: Option<PathBuf>,
    pub live_dir: Option<PathBuf>,
    pub live: bool,
    /// The file the editor's text is read from, in place of the one beside its settings.
    pub text: Option<PathBuf>,
    pub renderer: Option<String>,
    pub headless: bool,
    pub size: (u32, u32),
    pub frames: Option<u64>,
    pub script: Option<PathBuf>,
    pub captures: Vec<(u64, PathBuf)>,
}

/// How long a windowed editor's frame may spend building the landscape, in milliseconds.
pub const STREAM_BUDGET_MS: u32 = 4;

/// The usage line, for a command line that does not read.
pub const USAGE: &str = "\
lyceum-editor <world.toml> [--dats <dir>] [--classic-dats <dir>] [--pack <name>]
              [--landblock <XXYY> [--at <X,Y>]] [--weenies <sql> | --no-weenies] [--schema <json>] [--thumbnails <dir>]
              [--radius <n>] [--empyrean <dir>] [--live-dir <dir>] [--live] [--keep <dir>]
              [--text <toml>] [--renderer vulkan|d3d12|wgpu] [--headless]
              [--size <w>x<h>]
              [--frames <n>] [--script <file>] [--capture-at <frame>:<png>]...";

/// `--months`'s command line: the world whose months are opened, the server's programs, and the
/// folder of world databases when it isn't the import tool's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Months {
    pub world: PathBuf,
    pub empyrean: Option<PathBuf>,
    pub databases: Option<PathBuf>,
    /// Folders of the game's data files, or of captures of them, for the land the map shows, before
    /// those the editor knows of.
    pub dats: Vec<PathBuf>,
    /// The folder that data files downloaded to play a month stay in, when it isn't the import tool's
    /// own.
    pub keep: Option<PathBuf>,
    /// A file someone sent, opened with the world: a change to look through, or an answer to one.
    pub open: Option<PathBuf>,
    /// The thing that is shown first, as the world's rows name it (`weenie 12`), and the month it is
    /// seen in, by its layer's id.
    pub at: lyceum_desk::At,
}

/// `--months`'s usage line.
pub const MONTHS_USAGE: &str = "lyceum-editor --months <world.toml> [--open <file that was sent>] \
     [--empyrean <dir>] [--databases <dir>] [--dats <dir>]… [--keep <dir>] \
     [--at <thing>] [--month <layer>]";

/// The switch that has the program be the game a month is played in.
pub const GAME: &str = "--game";

/// What the program can be started with, when `argv` (without its name) asks for that. The game it
/// is started as has a command line of its own.
#[must_use]
pub fn help(argv: &[String]) -> Option<String> {
    let game = argv.first().is_some_and(|a| a == GAME);
    let asked = argv.iter().any(|a| a == "--help" || a == "-h");
    (asked && !game).then(|| format!("{MONTHS_USAGE}\n{USAGE}"))
}

/// Read `argv` (without the program's name) as `--months`'s; `None` when it does not ask for them.
///
/// # Errors
/// A `--months` command line with anything else in it, or no world.
pub fn months(argv: &[String]) -> Option<Result<Months, String>> {
    argv.iter()
        .any(|a| a == "--months")
        .then(|| read_months(argv).map_err(|e| format!("{e}\n{MONTHS_USAGE}")))
}

fn read_months(argv: &[String]) -> Result<Months, String> {
    let mut m = Months::default();
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            let next = it.next().map(PathBuf::from);
            next.ok_or_else(|| format!("{arg} takes a value"))
        };
        match arg.as_str() {
            "--months" => {}
            "--empyrean" => m.empyrean = Some(value()?),
            "--databases" => m.databases = Some(value()?),
            "--dats" => m.dats.push(value()?),
            "--keep" => m.keep = Some(value()?),
            "--open" => m.open = Some(value()?),
            "--at" => m.at.item = Some(value()?.to_string_lossy().into_owned()),
            "--month" => m.at.month = Some(value()?.to_string_lossy().into_owned()),
            other if other.starts_with("--") => {
                return Err(format!("{other} does not go with --months"));
            }
            _ if !m.world.as_os_str().is_empty() => return Err("one world".into()),
            other => m.world = PathBuf::from(other),
        }
    }
    if m.world.as_os_str().is_empty() {
        return Err("which world?".into());
    }
    if m.world.is_dir() {
        m.world.push("world.toml");
    }
    Ok(m)
}

/// `--write-text`'s command line: where to write the built-in text (the settings folder's file when
/// it names none), and whether a file already there is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteText {
    pub to: Option<PathBuf>,
    pub overwrite: bool,
}

/// `--write-text`'s usage line.
pub const WRITE_TEXT_USAGE: &str = "lyceum-editor --write-text [<toml>] [--overwrite]";

/// Read `argv` (without the program's name) as `--write-text`'s; `None` when it does not ask for
/// the text to be written.
///
/// # Errors
/// A `--write-text` command line with anything else in it.
pub fn write_text(argv: &[String]) -> Option<Result<WriteText, String>> {
    if !argv.iter().any(|a| a == "--write-text") {
        return None;
    }
    let mut w = WriteText {
        to: None,
        overwrite: false,
    };
    for arg in argv {
        match arg.as_str() {
            "--write-text" => {}
            "--overwrite" => w.overwrite = true,
            other if other.starts_with("--") => {
                return Some(Err(format!(
                    "{other} does not go with --write-text\n{WRITE_TEXT_USAGE}"
                )));
            }
            other => {
                if w.to.replace(PathBuf::from(other)).is_some() {
                    return Some(Err(format!("one file\n{WRITE_TEXT_USAGE}")));
                }
            }
        }
    }
    Some(Ok(w))
}

/// The command line `argv` without the place to start at: the editor then starts where it was left.
#[must_use]
pub fn left_there(argv: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--landblock" | "--at" => drop(it.next()),
            _ => out.push(arg.clone()),
        }
    }
    out
}

/// Read `argv` (without the program's name).
///
/// # Errors
/// A command line that does not read, with the reason.
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args {
        world: PathBuf::new(),
        dats: None,
        folders: Vec::new(),
        keep: None,
        classic_dats: None,
        ac2: None,
        pack: None,
        landblock: None,
        at: None,
        weenies: None,
        schema: None,
        repo: None,
        on: None,
        era: None,
        server_database: true,
        thumbnails: None,
        radius: 2,
        empyrean: None,
        live_dir: None,
        live: false,
        text: None,
        renderer: None,
        headless: false,
        size: (1920, 1080),
        frames: None,
        script: None,
        captures: Vec::new(),
    };
    let mut world = None;
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} takes a value"))
        };
        match arg.as_str() {
            "--dats" => a.folders.push(PathBuf::from(value(arg)?)),
            "--classic-dats" => a.classic_dats = Some(PathBuf::from(value(arg)?)),
            "--ac2-dats" => a.ac2 = Some(PathBuf::from(value(arg)?)),
            "--pack" => a.pack = Some(value(arg)?),
            "--landblock" => {
                let v = value(arg)?;
                a.landblock = Some(
                    u16::from_str_radix(&v, 16)
                        .ok()
                        .filter(|_| v.len() == 4)
                        .ok_or_else(|| format!("{v:?} is not a landblock: four hex digits"))?,
                );
            }
            "--at" => {
                let v = value(arg)?;
                let all: Option<Vec<f64>> = v.split(',').map(|n| n.trim().parse().ok()).collect();
                let at = all.and_then(|all| <[f64; 2]>::try_from(all).ok());
                a.at = Some(at.ok_or_else(|| format!("{v:?} is not a place: X,Y in meters"))?);
            }
            "--weenies" => a.weenies = Some(PathBuf::from(value(arg)?)),
            "--no-weenies" => a.server_database = false,
            "--schema" => a.schema = Some(PathBuf::from(value(arg)?)),
            "--repo" => a.repo = Some(PathBuf::from(value(arg)?)),
            "--keep" => a.keep = Some(PathBuf::from(value(arg)?)),
            "--on" => a.on = Some(PathBuf::from(value(arg)?)),
            "--thumbnails" => a.thumbnails = Some(PathBuf::from(value(arg)?)),
            "--radius" => {
                let v = value(arg)?;
                a.radius = v
                    .parse()
                    .ok()
                    .filter(|r| (1..=8).contains(r))
                    .ok_or_else(|| format!("--radius is 1 to 8, not {v}"))?;
            }
            "--empyrean" => a.empyrean = Some(PathBuf::from(value(arg)?)),
            "--live-dir" => a.live_dir = Some(PathBuf::from(value(arg)?)),
            "--live" => a.live = true,
            "--text" => a.text = Some(PathBuf::from(value(arg)?)),
            "--renderer" => a.renderer = Some(value(arg)?),
            "--headless" => a.headless = true,
            "--size" => {
                let v = value(arg)?;
                let (w, h) = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|(w, h): &(u32, u32)| {
                        (64..=8192).contains(w) && (64..=8192).contains(h)
                    })
                    .ok_or_else(|| format!("--size is <width>x<height>, not {v}"))?;
                a.size = (w, h);
            }
            "--frames" => {
                let v = value(arg)?;
                a.frames = Some(v.parse().map_err(|_| format!("--frames {v}"))?);
            }
            "--script" => a.script = Some(PathBuf::from(value(arg)?)),
            "--capture-at" => {
                let v = value(arg)?;
                let (n, path) = v
                    .split_once(':')
                    .and_then(|(n, p)| Some((n.parse::<u64>().ok()?, p)))
                    .filter(|(_, p)| !p.is_empty())
                    .ok_or_else(|| format!("--capture-at is <frame>:<png>, not {v}"))?;
                a.captures.push((n, PathBuf::from(path)));
            }
            other if other.starts_with("--") => return Err(format!("{other} is not a switch")),
            other => {
                if world.replace(PathBuf::from(other)).is_some() {
                    return Err("one world file".into());
                }
            }
        }
    }
    a.world = world.ok_or("which world: lyceum-editor <world.toml>")?;
    let whole = |d: &&PathBuf| dereth_dat::holds_modern_dats(d);
    let dats = a.folders.iter().find(whole).or(a.folders.first());
    a.dats = dats.cloned();
    if !a.headless && (a.frames.is_some() || a.script.is_some() || !a.captures.is_empty()) {
        return Err("--frames, --script and --capture-at are for a --headless run".into());
    }
    Ok(a)
}

impl Args {
    /// The era whose files the world is built on, as its `world.toml` names it; the end of
    /// retail's when the file does not read (the editor says why once it opens the world).
    #[must_use]
    pub fn world_era(&self) -> EraId {
        if let Some(era) = self.era {
            return era;
        }
        lyceum_foundry::world::World::read(&self.world).map_or(EraId::Eor, |w| w.era)
    }

    /// The world opened over the files of the month it starts from ([`crate::begun`]), which are
    /// in `laid`.
    #[must_use]
    pub fn over(self, laid: lyceum_dats::Laid) -> Self {
        let classic = laid.era == dereth_dat::ContainerEra::Classic;
        // The client's later files are had too where there are any, for what the earlier lack.
        let later = self
            .dats
            .clone()
            .filter(|d| dereth_dat::holds_modern_dats(d));
        Self {
            dats: Some(match classic {
                true => later.unwrap_or_else(|| laid.pair.clone()),
                false => laid.pair.clone(),
            }),
            classic_dats: classic.then_some(laid.pair),
            era: Some(if classic {
                EraId::Infiltration
            } else {
                EraId::Eor
            }),
            on: laid.overlay,
            ..self
        }
    }

    /// The client's own command line for the runtime under the editor: offline, no body, no game
    /// interface, no sound, the dats named and the world's era. The overlay folder is the
    /// editor's own, set once the world is open.
    #[must_use]
    pub fn runtime_argv(&self, landblock: u16) -> Vec<String> {
        let mut v: Vec<String> = [
            "--no-connect",
            "--no-character",
            "--no-ui",
            "--no-sound",
            "--landblock",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        v.push(format!("{landblock:04X}"));
        v.push("--land-radius".into());
        v.push((self.radius + 2).to_string());
        v.push("--scenery-radius".into());
        v.push(self.radius.to_string());
        if let Some(d) = &self.dats {
            v.push("--dat-dir".into());
            v.push(d.display().to_string());
        }
        if let Some(d) = &self.classic_dats {
            v.push("--classic-dat-dir".into());
            v.push(d.display().to_string());
        }
        let era = self.world_era();
        if era != EraId::Eor {
            v.push("--era".into());
            v.push(era.name().into());
        }
        if let Some(r) = &self.renderer {
            v.push("--renderer".into());
            v.push(r.clone());
        }
        if self.headless {
            v.push("--headless".into());
        } else {
            // In a window the landscape is built a few milliseconds a frame, nearest first, and
            // its textures' mip chains and its objects off the frame, as a connected client builds
            // it, so loading or rebuilding the world never stops the frame. A run off screen builds
            // everything at once, so what it captures is the same on every machine.
            v.push("--stream-budget-ms".into());
            v.push(STREAM_BUDGET_MS.to_string());
        }
        v
    }
}

/// The runtime's configuration for `args`, as a scripted run or a test makes it: no settings
/// folder, nothing installed. A windowed run takes `dereth_desktop::start`'s instead.
///
/// # Errors
/// A command line the client does not read.
pub fn runtime_config(args: &Args) -> Result<dereth_client_runtime::config::Config, String> {
    let argv = args.runtime_argv(args.landblock.unwrap_or(0xA9B4));
    dereth_client_runtime::config::Config::from_args_and_prefs_at(&argv, std::path::Path::new(""))
        .map_err(|e| e.detail)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's command line)
    use super::*;

    fn args(s: &[&str]) -> Result<Args, String> {
        parse(&s.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn help_tells_of_worlds_of_months_too_and_leaves_the_games_own_alone() {
        let help = |s: &[&str]| help(&s.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
        let told = help(&["--months", "w", "--help"]).unwrap();
        assert!(told.contains("--months <world.toml>") && told.contains("--headless"));
        assert_eq!(help(&["-h"]), Some(told));
        assert_eq!(help(&["w.toml"]), None);
        assert_eq!(help(&[GAME, "--help"]), None);
    }

    #[test]
    fn a_window_builds_the_world_a_little_each_frame_and_a_run_off_screen_all_at_once() {
        let windowed = args(&["w.toml"]).unwrap();
        let cfg = runtime_config(&windowed).unwrap();
        assert_eq!(
            cfg.scene_config().stream_budget,
            Some(std::time::Duration::from_millis(u64::from(
                STREAM_BUDGET_MS
            )))
        );
        let headless = args(&["w.toml", "--headless"]).unwrap();
        assert_eq!(
            runtime_config(&headless)
                .unwrap()
                .scene_config()
                .stream_budget,
            None
        );
    }

    #[test]
    fn a_scripted_run_reads_its_frames_captures_and_size() {
        let a = args(&[
            "world.toml",
            "--headless",
            "--size",
            "640x480",
            "--frames",
            "30",
            "--capture-at",
            "10:a.png",
            "--capture-at",
            "30:b.png",
            "--landblock",
            "A9B4",
        ])
        .unwrap();
        assert_eq!(a.world, PathBuf::from("world.toml"));
        assert_eq!(a.size, (640, 480));
        assert_eq!(a.frames, Some(30));
        assert_eq!(
            a.captures,
            [(10, PathBuf::from("a.png")), (30, PathBuf::from("b.png"))]
        );
        assert_eq!(a.landblock, Some(0xA9B4));
    }

    #[test]
    fn a_place_in_the_landblock_is_two_numbers() {
        let a = args(&["w.toml", "--landblock", "A9B4", "--at", "84.5, -3"]).unwrap();
        assert_eq!((a.landblock, a.at), (Some(0xA9B4), Some([84.5, -3.0])));
        for wrong in ["84.5", "1,2,3", "a,b", ""] {
            let why = args(&["w.toml", "--at", wrong]).unwrap_err();
            assert!(why.contains("is not a place"), "{why}");
        }
    }

    #[test]
    fn the_editor_starts_again_where_it_was_left() {
        let all = [
            "w.toml",
            "--landblock",
            "A9B4",
            "--live",
            "--at",
            "84.5,-3",
            "--keep",
            "k",
        ];
        let again = left_there(&all.map(str::to_owned));
        assert_eq!(again, ["w.toml", "--live", "--keep", "k"]);
        assert_eq!(left_there(&again), again);
    }

    #[test]
    fn a_world_is_opened_over_the_files_of_its_month() {
        use dereth_dat::{ContainerEra, ModernDat};
        let dir = std::env::temp_dir().join(format!("lyceum-args-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (kept, last) = (dir.join("kept"), dir.join("last"));
        for folder in [&kept, &last] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(ModernDat::Portal.in_dir(&last), "").unwrap();
        let name = |p: &PathBuf| p.to_str().unwrap().to_owned();
        let (kept_name, last_name) = (name(&kept), name(&last));
        let a = args(&["w.toml", "--dats", &kept_name, "--dats", &last_name]).unwrap();
        assert_eq!(a.folders, [kept, last.clone()]);
        // Whichever was named first, the last client's files are the player's.
        assert_eq!(a.dats.as_ref(), Some(&last));

        let pair = PathBuf::from("pair");
        let laid = |era, overlay: Option<&str>| lyceum_dats::Laid {
            pair: pair.clone(),
            era,
            overlay: overlay.map(PathBuf::from),
        };
        let early = a.clone().over(laid(ContainerEra::Classic, Some("over")));
        assert_eq!(
            (early.dats.as_ref(), early.classic_dats.as_ref()),
            (Some(&last), Some(&pair))
        );
        assert_eq!(
            (early.era, early.on),
            (Some(EraId::Infiltration), Some("over".into()))
        );
        let late = a.over(laid(ContainerEra::Modern, None));
        assert_eq!((late.dats, late.classic_dats), (Some(pair.clone()), None));
        assert_eq!((late.era, late.on), (Some(EraId::Eor), None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_takes_no_script_and_a_switch_it_does_not_know_is_refused() {
        assert!(args(&["w.toml", "--frames", "3"]).is_err());
        assert!(args(&["w.toml", "--fly"]).is_err());
        assert!(args(&[]).is_err());
    }

    #[test]
    fn writing_the_text_takes_a_file_and_an_overwrite_and_nothing_else() {
        let w = |s: &[&str]| write_text(&s.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
        assert_eq!(w(&["w.toml"]), None);
        assert_eq!(
            w(&["--write-text"]),
            Some(Ok(WriteText {
                to: None,
                overwrite: false
            }))
        );
        assert_eq!(
            w(&["--write-text", "mine.toml", "--overwrite"]),
            Some(Ok(WriteText {
                to: Some(PathBuf::from("mine.toml")),
                overwrite: true
            }))
        );
        assert!(matches!(
            w(&["--write-text", "a.toml", "b.toml"]),
            Some(Err(_))
        ));
        assert!(matches!(w(&["--write-text", "--headless"]), Some(Err(_))));
    }

    #[test]
    fn a_worlds_months_take_the_world_and_its_folders_and_nothing_else() {
        let m = |s: &[&str]| months(&s.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
        assert_eq!(m(&["w.toml"]), None);
        let whole = "--months w.toml --empyrean e --databases d --dats old --dats new --keep k \
                     --open c.zip";
        let whole: Vec<_> = whole.split(' ').collect();
        assert_eq!(
            m(&whole),
            Some(Ok(Months {
                world: PathBuf::from("w.toml"),
                empyrean: Some(PathBuf::from("e")),
                databases: Some(PathBuf::from("d")),
                dats: vec![PathBuf::from("old"), PathBuf::from("new")],
                keep: Some(PathBuf::from("k")),
                open: Some(PathBuf::from("c.zip")),
                at: lyceum_desk::At::default(),
            }))
        );
        // A folder means the world in it.
        let dir = std::env::temp_dir();
        let named = dir.display().to_string();
        let read = m(&[&named, "--months"]).expect("months").expect("a world");
        assert_eq!(read.world, dir.join("world.toml"));
        for wrong in [
            &["--months"][..],
            &["--months", "a.toml", "b.toml"],
            &["--months", "a.toml", "--radius", "3"],
            &["--months", "a.toml", "--dats"],
            &["--months", "a.toml", "--open"],
            &["--months", "a.toml", "--empyrean"],
            &["--months", "a.toml", "--keep"],
        ] {
            assert!(matches!(m(wrong), Some(Err(_))), "{wrong:?}");
        }
    }

    #[test]
    fn the_folder_for_what_edit_content_downloads_is_read() {
        let argv = ["w.toml", "--keep", "library"].map(str::to_owned);
        let read = parse(&argv).expect("it reads");
        assert_eq!(read.keep, Some(PathBuf::from("library")));
    }

    #[test]
    fn the_editors_own_world_reads_its_programs_folder() {
        let a = args(&[
            "w.toml",
            "--empyrean",
            "server",
            "--live-dir",
            "live",
            "--live",
        ])
        .unwrap();
        assert_eq!(a.empyrean, Some(PathBuf::from("server")));
        assert_eq!(a.live_dir, Some(PathBuf::from("live")));
        assert!(a.live);
        let b = args(&["w.toml"]).unwrap();
        assert!(!b.live && b.empyrean.is_none() && b.live_dir.is_none());
    }
}
