//! Run the desktop client, Tank and Navigator on a disposable loopback Empyrean world.

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::plugin_world::{bin, client_env, Account, Server};
use crate::util::{self, workspace_root};

mod companion;
mod dungeon;
mod market;
mod recording;
use companion::Suit;
use dungeon::Dungeon;

const USAGE: &str = "cargo xtask tank-trial [academy|fellowship|market|market-towns|market-hunt|market-loot|mite-tunnels|--dungeon NAME_OR_CELL] [--interface modern|horizon] [--seconds N] [--window|--minimized] [--profile-plugins] [--record FILE.jsonl] [--logs DIR]
  Dungeon options: [--style auto|1h|dual|2h|bow|crossbow|atlatl|war|drain|harm|void] [--summon] [--verify-combat|--verify-auto] [--buffbot|--silent-bot|--full-bot] [--town-bot] [--repeat-dispel] [--mortal] [--armor] [--heavy WEAPON,DEFENSE] [--life-magic] [--refill-tapers|--refill-tinctures] [--at-drop] [--bare] [--xp N] [--tier 1|2|3]
  [--classic DIR]: a world before Throne of Destiny, its cell and portal files in DIR (with EMPYREAN_TEST_WORLD_PACK for it)";
const ACCOUNT: &str = "tanktrial";
const BOT: &str = "bufftrial";

/// Only the trial's own server receives these commands. The Academy character
/// keeps its normal starting gear. Spell kits include a focus, tapers and scarabs.
/// Higher tiers pair the skill increases with stronger weapons and ammunition.
fn equipment(style: &str, tier: u8, tapers: u32) -> Result<String, String> {
    let index = match tier {
        1..=3 => usize::from(tier - 1),
        _ => return Err(USAGE.into()),
    };
    let gear = match style {
        "auto" => "",
        // Both hands use Finesse, the weapon skill the dual hunter actually trains.
        "1h" => ["", "@ci 45551;", "@ci 29492;"][index],
        "dual" => [
            "@ci 352;@ci 352;",
            "@ci 45551;@ci 45535;",
            "@ci 29492;@ci 28065;",
        ][index],
        // Training Spadone, Atlan Two Handed Sword and Chitin Cracker. The
        // ordinary low and middle Spadones are destroyed on death.
        "2h" => ["@ci 41512;", "@ci 46105;", "@ci 42662;"][index],
        "bow" => [
            "@ci 306;@ci 300 200;",
            "@ci 6927;@ci 5304 200;",
            "@ci 6966;@ci 5309 200;",
        ][index],
        "crossbow" => [
            "@ci 312;@ci 305 200;",
            "@ci 6999;@ci 3747 200;",
            "@ci 7038;@ci 5318 200;",
        ][index],
        "atlatl" => [
            "@ci 12463;@ci 12464 200;",
            "@ci 23543;@ci 12464 200;",
            "@ci 23534;@ci 24550 200;",
        ][index],
        "war" | "void" => {
            // Levels II to VI of the bolt, each with its scarab: iron, copper, silver; then gold
            // and pyreal.
            let (focus, first, higher) = if style == "war" {
                (15271, 27, [81, 82, 83, 84, 85])
            } else {
                (43173, 5349, [5350, 5351, 5352, 5353, 5354])
            };
            let levels = [0, 3, 5][index];
            let mut kit =
                format!("@ci 2472;@ci {focus};@ci 20631 {tapers};@ci 691 100;@addspell {first};");
            for (spell, scarab) in higher.iter().zip([689, 686, 688, 687, 690]).take(levels) {
                kit.push_str(&format!("@addspell {spell};@ci {scarab} 100;"));
            }
            return Ok(kit);
        }
        "drain" | "harm" => {
            // A mortal caster can advance past Harm I long before it can cast VI.
            let life = format!(
                "@ci 2472;@ci 15270;@ci 20631 {tapers};@ci 691 100;@ci 686 100;@ci 690 100;"
            );
            let harm = "@addspell 7;@addspell 1173;@addspell 1176;";
            let recovery = "@addspell 1179;@addspell 1676;";
            let drain = if style == "drain" {
                "@addspell 1237;@addspell 1239;@addspell 1249;@addspell 1251;@addspell 1260;@addspell 1262;"
            } else {
                ""
            };
            return Ok(format!("{life}{harm}{recovery}{drain}"));
        }
        _ => return Err(USAGE.into()),
    };
    Ok(gear.to_owned())
}

/// Automatic hunters train for the expected attack without selecting
/// it in Tank. Give archers two spare launchers without adding their ammo.
fn spare_launchers(style: &str) -> Result<&'static str, String> {
    match style {
        "auto" => Err("--verify-auto needs the expected attack in --style".into()),
        "bow" => Ok("@ci 312;@ci 12463;"),
        "crossbow" => Ok("@ci 306;@ci 12463;"),
        "atlatl" => Ok("@ci 306;@ci 312;"),
        _ => Ok(""),
    }
}

/// The optional Life Magic kit shares the attack caster's wand and
/// components. A fighter needs a wand as well as the primary weapon.
fn hunter_gear(style: &str, tier: u8, life_magic: bool, refill: bool) -> Result<String, String> {
    if refill && !matches!(style, "war" | "void" | "drain" | "harm") {
        return Err("--refill-tapers needs --style war, void, drain or harm".into());
    }
    let mut kit = equipment(style, tier, if refill { 50 } else { 200 })?;
    if !life_magic {
        return Ok(kit);
    }
    let life = matches!(style, "harm" | "drain");
    let fighter = !life && !matches!(style, "war" | "void");
    if !life {
        kit.push_str("@ci 15270;"); // Foci of Verdancy
    }
    if fighter {
        kit.push_str("@ci 2472;@ci 20631 200;");
    }
    // Heal Self, Revitalize Self and Stamina to Mana Self at levels I, III and VI.
    for (scarab, spells) in [
        (691, [6, 1177, 1676]),
        (686, [1158, 1179, 1678]),
        (690, [1161, 1182, 1681]),
    ]
    .into_iter()
    .take(usize::from(tier))
    {
        if fighter {
            kit.push_str(&format!("@ci {scarab} 100;"));
        }
        for spell in spells {
            // Life hunters already have two recovery spells.
            if !life || !matches!(spell, 1179 | 1676) {
                kit.push_str(&format!("@addspell {spell};"));
            }
        }
    }
    Ok(kit)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Refill {
    Tapers,
    Tinctures,
}

impl Refill {
    fn order(self) -> &'static str {
        match self {
            Self::Tapers => "/tank buy 200 Prismatic Taper @ Archmage Cindrue",
            Self::Tinctures => "/tank buy 25 Stamina Tincture @ Thelnoth Cort the Healer",
        }
    }

    fn observer(self) -> String {
        let stock = match self {
            Self::Tapers => r#"20631, "tapers", 200"#,
            Self::Tinctures => r#"27326, "tinctures", 25"#,
        };
        include_str!("tank_trial/refill.lua").replace("$STOCK", stock)
    }
}

fn potions(bare: bool, refill: Option<Refill>) -> &'static str {
    if bare {
        ""
    } else if refill == Some(Refill::Tinctures) {
        "@ci 377 25;@ci 27326 6;@ci 379 15;"
    } else {
        "@ci 377 25;@ci 378 15;@ci 379 15;"
    }
}

struct Trial<'a> {
    window: bool,
    minimized: bool,
    profile: bool,
    seconds: u32,
    dungeon: Option<&'a str>,
    market: Option<market::Route>,
    fellowship: bool,
    at_drop: bool,
    repeat_dispel: bool,
    interface: Option<&'a str>,
    /// Expected combat action, independently of the setting sent to Tank.
    style: &'a str,
    setting: &'a str,
    gear: String,
    summon: bool,
    verify_combat: bool,
    buffbot: bool,
    silent: Option<Suit>,
    town_bot: bool,
    mortal: bool,
    armor: &'static [u32],
    life_magic: bool,
    heavy: Option<(u16, u16)>,
    refill: Option<Refill>,
    /// The mortal hunter carries no potions.
    bare: bool,
    /// The mortal hunter's experience, in place of the default for its kind.
    xp: Option<u64>,
    /// How strong the mortal hunter is: 1 a new character, 2 and 3 stronger in vitals,
    /// attributes and skills.
    tier: u8,
    /// The classic pair (cell and portal) a world from before Throne of Destiny is played on.
    classic: Option<PathBuf>,
}

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help") {
        println!("{USAGE}\nSet DERETH_TEST_DAT_DIR and EMPYREAN_TEST_WORLD_PACK first.");
        return 0;
    }
    match trial(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("tank-trial: {e}");
            1
        }
    }
}

fn data(name: &str) -> Result<PathBuf, String> {
    let path = std::env::var_os(name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("set {name} before running the trial"))?;
    std::path::absolute(path).map_err(|e| format!("{name}: {e}"))
}

fn trial(args: &[String]) -> Result<(), String> {
    let mut window = false;
    let mut minimized = false;
    let mut profile =
        std::env::var_os("DERETH_PLUGIN_PROFILE").is_some_and(|v| !v.is_empty() && v != "0");
    let mut record = None;
    let mut logs = None;
    let mut seconds = None;
    let mut dungeon = None;
    let mut market = None;
    let mut fellowship = false;
    let mut at_drop = false;
    let mut repeat_dispel = false;
    let mut interface = None;
    let mut style = "auto";
    let mut summon = false;
    let mut verify_combat = false;
    let mut verify_auto = false;
    let mut buffbot = false;
    let mut silent = None;
    let mut town_bot = false;
    let mut mortal = false;
    let mut armor: &[u32] = &[];
    let mut life_magic = false;
    let mut heavy = None;
    let mut refill = None;
    let mut bare = false;
    let mut xp = None;
    let mut tier = 1;
    let mut classic = None;
    let mut args = args.iter();
    while let Some(word) = args.next() {
        match word.as_str() {
            "fellowship" if dungeon.is_none() => {
                fellowship = true;
                dungeon = Some(None);
            }
            "academy" | "market" | "market-towns" | "market-hunt" | "market-loot"
                if dungeon.is_none() =>
            {
                market = match word.as_str() {
                    "market" => Some(market::Route::Eastham),
                    "market-towns" => Some(market::Route::Towns),
                    "market-hunt" => Some(market::Route::Hunt),
                    "market-loot" => Some(market::Route::Loot),
                    _ => None,
                };
                dungeon = Some(None);
            }
            "--interface" if interface.is_none() => {
                interface = Some(match args.next().map(String::as_str) {
                    Some("modern") => "Modern",
                    Some("horizon") => "Horizon",
                    _ => return Err(USAGE.into()),
                });
            }
            "mite-tunnels" | "mite-hole" if dungeon.is_none() => {
                dungeon = Some(Some(word.as_str()))
            }
            "--dungeon" if dungeon.is_none() => {
                let name = args
                    .next()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or(USAGE)?;
                dungeon = Some(Some(name));
            }
            "--window" | "--minimized" if !window => {
                window = true;
                minimized = word == "--minimized";
            }
            "--profile-plugins" => profile = true,
            "--verify-combat" => verify_combat = true,
            "--verify-auto" => {
                verify_auto = true;
                verify_combat = true;
                mortal = true;
            }
            "--record" if record.is_none() => {
                let name = args
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or(USAGE)?;
                record = Some(Path::new(name));
            }
            "--logs" if logs.is_none() => {
                let name = args
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or(USAGE)?;
                logs = Some(PathBuf::from(name));
            }
            "--style" => style = args.next().ok_or(USAGE)?,
            "--summon" => summon = true,
            "--buffbot" | "--silent-bot" | "--full-bot" if !buffbot => {
                buffbot = true;
                silent = match word.as_str() {
                    "--silent-bot" => Some(Suit::Basic),
                    "--full-bot" => Some(Suit::Full),
                    _ => None,
                };
            }
            "--town-bot" => town_bot = true,
            "--at-drop" => at_drop = true,
            "--repeat-dispel" => repeat_dispel = true,
            "--mortal" => mortal = true,
            "--armor" => {
                // Superior Helmet, Greater Amuli Shadow Coat and Leggings,
                // Platemail Gauntlets and Sollerets.
                armor = &[1518, 6600, 6606, 57, 107];
                mortal = true;
            }
            "--heavy" => {
                let (weapon, defense) = args
                    .next()
                    .and_then(|s| s.split_once(','))
                    .ok_or("--heavy needs base Heavy Weapons and Melee Defense, e.g. 383,348")?;
                heavy = Some((
                    weapon
                        .parse::<u16>()
                        .ok()
                        .filter(|&n| n >= 325)
                        .ok_or("the trial sword requires base Heavy Weapons 325 or higher")?,
                    defense
                        .parse::<u16>()
                        .map_err(|_| "--heavy needs a base Melee Defense skill")?,
                ));
                mortal = true;
                verify_combat = true;
            }
            "--life-magic" => {
                life_magic = true;
                mortal = true;
            }
            "--refill-tapers" | "--refill-tinctures" => {
                if refill.is_some() {
                    return Err("choose one refill order for the trial".into());
                }
                refill = Some(if word == "--refill-tinctures" {
                    Refill::Tinctures
                } else {
                    Refill::Tapers
                });
                town_bot = true;
                verify_combat = true;
                mortal = true;
            }
            "--bare" => bare = true,
            "--classic" => {
                let dir = args.next().ok_or("--classic needs a folder")?;
                classic = Some(std::path::absolute(dir).map_err(|e| e.to_string())?);
            }
            "--xp" => {
                xp = Some(
                    args.next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .ok_or("--xp needs a number")?,
                );
            }
            "--tier" => {
                tier = args
                    .next()
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|t| (1..=3).contains(t))
                    .ok_or("--tier needs 1, 2 or 3")?;
            }
            "--seconds" => {
                seconds = Some(
                    args.next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|&n| n >= 10)
                        .ok_or("--seconds needs at least 10 seconds for setup and login")?,
                );
            }
            _ => return Err(USAGE.into()),
        }
    }
    if bare && refill == Some(Refill::Tinctures) {
        return Err("--refill-tinctures needs starting tinctures, leave out --bare".into());
    }
    let short_tapers = refill == Some(Refill::Tapers);
    let mut gear = if heavy.is_some() {
        if !matches!(style, "auto" | "1h") {
            return Err("--heavy uses a one-handed sword".into());
        }
        style = "1h";
        let mut gear = hunter_gear("auto", tier, life_magic, short_tapers)?;
        gear.push_str("@ci 46094;");
        gear
    } else {
        hunter_gear(style, tier, life_magic, short_tapers)?
    };
    if verify_auto {
        gear.push_str(spare_launchers(style)?);
    }
    buffbot |= town_bot;
    let dungeon = dungeon.flatten();
    if repeat_dispel && (dungeon.is_none() || !town_bot || silent.is_none()) {
        return Err(
            "use --repeat-dispel with a dungeon, --town-bot and --silent-bot or --full-bot".into(),
        );
    }
    if at_drop && (buffbot || dungeon.is_none()) {
        return Err(
            "use --at-drop with a dungeon and no buffbot to verify starting in place".into(),
        );
    }
    if dungeon.is_none() && (style != "auto" || summon || verify_combat || buffbot || mortal) {
        return Err(
            "use mite-tunnels or --dungeon for --style, --summon, --verify-combat, --buffbot, --silent-bot, --full-bot, --town-bot, --mortal, --armor, --heavy, --life-magic, --refill-tapers or --refill-tinctures. Academy uses normal starter equipment."
                .into(),
        );
    }
    // A dungeon or a market hunt without --mortal is a strong finite hunter, trained as --mortal
    // trains it at tier 3, not a god-mode character. The run's length stays the unboosted one.
    let given_mortal = mortal;
    if !mortal && (dungeon.is_some() || market.is_some_and(market::Route::hunts)) {
        mortal = true;
        tier = 3;
    }
    // The market hunt is armed with a two-handed weapon; train the skill that uses it.
    if market.is_some_and(market::Route::hunts) && style == "auto" {
        style = "2h";
    }
    let trial = Trial {
        window,
        minimized,
        profile,
        fellowship,
        at_drop,
        repeat_dispel,
        seconds: seconds.unwrap_or(match (buffbot, given_mortal) {
            _ if fellowship => 40,
            _ if refill.is_some() => 1380,
            _ if repeat_dispel => 900,
            _ if town_bot => 660,
            _ if market == Some(market::Route::Loot) => 720,
            _ if market == Some(market::Route::Hunt) => 540,
            _ if market == Some(market::Route::Towns) => 360,
            _ if market.is_some() => 150,
            (true, true) => 540,
            (false, false) => 90,
            _ => 180,
        }),
        dungeon,
        market,
        interface,
        style,
        setting: if verify_auto { "auto" } else { style },
        gear,
        summon,
        verify_combat,
        buffbot,
        silent,
        town_bot,
        mortal,
        armor,
        life_magic,
        heavy,
        refill,
        bare,
        xp,
        tier,
        classic,
    };
    let dats = data("DERETH_TEST_DAT_DIR")?;
    if !dats.is_dir() || !data("EMPYREAN_TEST_WORLD_PACK")?.is_file() {
        return Err("check DERETH_TEST_DAT_DIR and EMPYREAN_TEST_WORLD_PACK".into());
    }
    let ws = workspace_root();
    if !util::run(
        &ws,
        "cargo",
        &[
            "build",
            "--profile",
            "test-release",
            "-p",
            "dereth-client",
            "-p",
            "empyrean-server",
        ],
    ) {
        return Err("could not build the client and server".into());
    }
    let file = record.map(recording::create).transpose()?;
    let nonce = RandomState::new().hash_one(std::process::id());
    let dir = std::env::temp_dir().join(format!("dereth-trial-{nonce:x}"));
    fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = play(&dir, &dats, &trial, file);
    if let Some(to) = &logs {
        keep_logs(&dir, to);
    }
    if let Err(e) = fs::remove_dir_all(&dir) {
        eprintln!("Could not remove {}: {e}", dir.display());
    }
    result
}

/// Copy the trial's logs (the clients', the server's and the plugins' own) to `to`, flattened.
fn keep_logs(dir: &Path, to: &Path) {
    fn walk(from: &Path, root: &Path, to: &Path) {
        let Ok(entries) = fs::read_dir(from) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, root, to);
            } else if path
                .extension()
                .is_some_and(|x| x == "log" || x == "txt" || x == "json")
            {
                let name = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace(['/', '\\'], "_");
                let _ = fs::copy(&path, to.join(name));
            }
        }
    }
    if let Err(e) = fs::create_dir_all(to) {
        eprintln!("Could not keep the logs in {}: {e}", to.display());
        return;
    }
    walk(dir, dir, to);
}

fn play(dir: &Path, dats: &Path, trial: &Trial<'_>, file: Option<fs::File>) -> Result<(), String> {
    // The server reads the world's own pair; the client the modern set beside it.
    let server_dats = trial.classic.as_deref().unwrap_or(dats);
    let password = format!("{:016x}", RandomState::new().hash_one(ACCOUNT));
    let account = Account {
        name: ACCOUNT,
        password: &password,
        admin: trial.dungeon.is_some() || trial.market.is_some() || trial.fellowship,
    };
    let server = if trial.buffbot || trial.fellowship {
        let bot = Account {
            name: BOT,
            password: &password,
            admin: true,
        };
        Server::with_accounts(
            &dir.join("server"),
            server_dats,
            &[account, bot],
            !trial.fellowship,
        )?
    } else if trial.dungeon.is_some() || trial.market.is_some() {
        Server::with_accounts(&dir.join("server"), server_dats, &[account], true)?
    } else {
        Server::start(&dir.join("server"), server_dats, account)?
    };
    let outside = (trial.mortal || trial.buffbot) && !trial.town_bot && !trial.at_drop;
    let mut dungeon = trial
        .dungeon
        .map(|name| Dungeon::resolve(server.port, name, outside))
        .transpose()?;
    if let Some(place) = dungeon.as_mut().filter(|_| trial.town_bot) {
        // Beside the Holtburg Life Stone. Both legs use the world's
        // transport routes once the hunt starts.
        place.bot = "0xA9B40019 [85 11.8 94.005]".into();
    }
    let policy = dir.join("world-policy.toml");
    fs::write(
        &policy,
        "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
    )
    .map_err(|e| e.to_string())?;
    let plugins = workspace_root().join("dereth/plugins");
    let monitor = dir.join("client/settings/plugin-data/network.dereth.tank/monitor");
    let launch = |bot: bool, prep: &str, linger: u32, visible: bool| -> Result<Command, String> {
        let preparing = prep.ends_with("/trial-prepare");
        let (account, character, plugin, root) = if bot && preparing {
            (
                BOT,
                "Bufftester",
                prepare_fixture(dir, trial, true)?,
                dir.join("bot"),
            )
        } else if bot {
            let plugin = if trial.fellowship {
                plugins.join("tank")
            } else if let Some(suit) = trial.silent {
                silent_fixture(dir, suit)?
            } else {
                plugins.join("buffbot")
            };
            (BOT, "Bufftester", plugin, dir.join("bot"))
        } else if preparing {
            (
                ACCOUNT,
                "Tanktester",
                prepare_fixture(dir, trial, false)?,
                dir.to_owned(),
            )
        } else {
            (ACCOUNT, "Tanktester", plugins.join("tank"), dir.to_owned())
        };
        let mut cmd = Command::new(bin("dereth-client"));
        cmd.envs(client_env(&root)?)
            .current_dir(root)
            .arg("--dat-dir")
            .arg(dats)
            .args(
                trial
                    .classic
                    .iter()
                    .flat_map(|c| [std::ffi::OsStr::new("--classic-dat-dir"), c.as_os_str()]),
            )
            .arg("-h")
            .arg(format!("127.0.0.1:{}", server.port))
            .args([
                "-a",
                account,
                "-v",
                &password,
                "--enter-world",
                "-r",
                character,
            ])
            .arg("--linger")
            .arg(linger.to_string())
            .arg("--plugins")
            .arg(plugin)
            .arg("--plugin-policy")
            .arg(&policy)
            .arg("--nav-prep")
            .arg(prep);
        // The Lua profiler writes its tables to the plugin debug log.
        if trial.profile && !preparing {
            cmd.env("DERETH_PLUGIN_PROFILE", "1")
                .args(["--log", "info,dereth::plugin=debug"]);
        }
        if preparing && (trial.town_bot || trial.market.is_some_and(market::Route::hunts)) {
            cmd.arg("--world-status")
                .arg(format!("http://127.0.0.1:{}/status", server.port));
        }
        if !bot && !preparing {
            cmd.arg("--plugins").arg(plugins.join("navigator"));
            if trial.verify_combat && prep.starts_with("/tank") {
                let refill_block = dungeon
                    .as_ref()
                    .filter(|_| trial.refill.is_some())
                    .map(|d| d.block);
                cmd.arg("--plugins")
                    .arg(combat_fixture(dir, trial, refill_block)?);
            }
            if (trial.buffbot
                || trial.mortal
                || trial.at_drop
                || trial
                    .market
                    .is_some_and(|route| route != market::Route::Eastham))
                && prep.starts_with("/tank")
            {
                cmd.arg("--world-status")
                    .arg(format!("http://127.0.0.1:{}/status", server.port));
                if let Some(place) = dungeon.as_ref().filter(|_| trial.buffbot) {
                    cmd.arg("--plugins").arg(refresh_fixture(
                        dir,
                        place.block,
                        trial.silent,
                        trial.repeat_dispel,
                    )?);
                }
            }
        }
        if !visible {
            cmd.args(["--headless", "--real-time"]);
        } else if trial.minimized {
            cmd.arg("--minimize-on-enter");
        }
        Ok(cmd)
    };
    if let Some(interface) = trial.interface {
        client_env(dir)?;
        fs::write(
            dir.join("client/settings/UserPreferences.ini"),
            format!("[UI]\r\nInterface={interface}\r\n"),
        )
        .map_err(|e| e.to_string())?;
        println!("Requested the {interface} interface.");
    }
    if trial.fellowship {
        let log = dir.join("leader.log");
        let prep =
            "@modifybool player_config_command true;@teleloc 0xA9B40019 [85 11.8 94.005] 1 0 0 0;/tank monitor on;/tank set AutoFellowManagement true;/tank fellow create Hunters";
        let mut leader = Client::start(
            launch(true, prep, trial.seconds.saturating_add(180), false)?,
            &log,
        )?;
        let status = dir.join("bot/client/settings/plugin-data/network.dereth.tank/monitor");
        let start = Instant::now();
        while !snapshot(&status).is_some_and(|row| row["leading"] == true) {
            leader.running()?;
            if start.elapsed() > Duration::from_secs(120) {
                return Err("Bufftester did not create a fellowship".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        println!("Bufftester leads the fellowship. Tanktester will request an invitation.");
        // The server saves @config immediately. This client receives the
        // updated character options on its next login.
        let options = "@config IgnoreFellowshipRequests off;@config AutoAcceptFellowRequest off";
        watch(
            launch(false, options, 15, false)?,
            &monitor,
            &dir.join("options.log"),
            15,
            None,
        )?;
        let prep =
            "@teleloc 0xA9B40019 [83 11.8 94.005] 1 0 0 0;/tank monitor on;/tank join Bufftester";
        let observed = watch(
            launch(false, prep, trial.seconds, trial.window)?,
            &monitor,
            &dir.join("client.log"),
            trial.seconds,
            file,
        )?;
        check_log(&log)?;
        leader.running()?;
        if !observed.joined {
            return Err("Tanktester did not join Bufftester's fellowship".into());
        }
        println!("Tanktester joined Bufftester's fellowship.");
        return Ok(());
    }
    if let Some(route) = trial.market {
        let hunt = route.hunts();
        if hunt {
            println!("Learning the Holtburg lifestone recall for a refill during a patrol.");
            watch(
                launch(false, "@grantxp 500000000;/trial-prepare", 60, false)?,
                &monitor,
                &dir.join("lifestone.log"),
                60,
                None,
            )?;
            check_preparation(dir)?;
        }
        println!("Preparing a shopping trip with five merchants.");
        watch(
            launch(false, &market::prepare(dir, route)?, 15, false)?,
            &monitor,
            &dir.join("setup.log"),
            15,
            None,
        )?;
        if let Some(prep) = route.register() {
            println!("Remembering the Eastham shops and placing the shopper in Holtburg.");
            watch(
                launch(false, &prep, 15, false)?,
                &monitor,
                &dir.join("eastham.log"),
                15,
                None,
            )?;
        }
        let mut cmd = launch(false, &route.start(), trial.seconds, trial.window)?;
        cmd.arg("--plugins").arg(market::observer(dir, route)?);
        let log = dir.join("client.log");
        let child = Client::start(cmd, &log)?;
        observe(
            child,
            &monitor,
            trial.seconds,
            file,
            (!hunt).then_some("the vendor trip is done"),
            trial.minimized,
        )
        .and(check_log(&log))?;
        let last = snapshot(&monitor).ok_or("no report from Tank")?;
        return market::check(dir, &last);
    }
    let mut companion = None;
    if let Some(place) = &dungeon {
        let gear = &trial.gear;
        let device = if trial.summon { "@ci 48890;" } else { "" };
        if trial.buffbot {
            println!(
                "Setting up a buffbot {}. The hunter will lose its buffs on patrol.",
                if trial.town_bot {
                    "in Holtburg".into()
                } else {
                    format!("outside {}", place.name)
                }
            );
            // Trained and raised as a strong caster, in a login of its own before the one that
            // sets it up.
            watch(
                launch(true, "@grantxp 5000000000;/trial-prepare", 60, false)?,
                &monitor,
                &dir.join("bot-prepare.log"),
                60,
                None,
            )
            .map_err(|e| format!("buffbot preparation failed: {e}"))?;
            check_prepared(&dir.join("bot"), "buffbot")?;
            let prep = trial.silent.unwrap_or(Suit::Basic).prepare(&place.bot);
            watch(
                launch(true, &prep, 16, false)?,
                &monitor,
                &dir.join("bot-setup.log"),
                16,
                None,
            )
            .map_err(|e| format!("buffbot setup failed: {e}"))?;
        }
        let (prep, seconds) = {
            println!("Training a hunter with finite stats and supplies.");
            let armor = trial
                .armor
                .iter()
                .map(|id| format!("@ci {id};"))
                .collect::<String>();
            let xp = trial.xp.unwrap_or(if trial.life_magic && trial.summon {
                50_000_000_000_u64
            } else if trial.summon || trial.life_magic {
                5_000_000_000
            } else {
                500_000_000
            });
            (
                format!(
                    "@grantxp {xp};{gear}{device}{armor}{}/trial-prepare",
                    potions(trial.bare, trial.refill)
                ),
                if trial.town_bot {
                    75
                } else if trial.armor.is_empty() {
                    25
                } else {
                    40
                },
            )
        };
        watch(
            launch(false, &prep, seconds, false)?,
            &monitor,
            &dir.join("setup.log"),
            seconds,
            None,
        )
        .map_err(|e| format!("hunter setup failed: {e}"))?;
        if trial.mortal || trial.town_bot {
            check_preparation(dir)?;
        }
        if let Some(refill) = trial.refill {
            println!("Registering the supply shop in Holtburg before starting the hunt.");
            let order = format!(
                "@heal;{};/tank set RestockAt 20;@teleloc 0xA9B40019 [83 11.8 94.005] 1 0 0 0",
                refill.order()
            );
            for (name, prep) in [
                (
                    "supplies",
                    "@ci 273 25000;@teleloc 0xA9B40016 [64 125 66.005] 1 0 0 0",
                ),
                ("shop", order.as_str()),
            ] {
                watch(
                    launch(false, prep, 15, false)?,
                    &monitor,
                    &dir.join(format!("{name}.log")),
                    15,
                    None,
                )?;
            }
        }
        if trial.buffbot {
            let log = dir.join("buffbot.log");
            // Its post is written where it keeps it: a `/buffbot post` typed with the teleport
            // there would take the place it stood before. The teleport is made again here, as a
            // login can start elsewhere (a death in the setup's logout leaves it at its
            // lifestone), and the entrance's guards cleared again.
            if trial.silent.is_none() {
                keep_post(&dir.join("bot"), &place.bot)?;
            }
            let cmd = launch(
                true,
                &format!(
                    "@heal;@teleloc {} 1 0 0 0;@smite all;/buffbot on",
                    place.bot
                ),
                trial.seconds.saturating_add(180),
                false,
            )?;
            let mut bot = Client::start(cmd, &log)?;
            bot.wait_until_ready(&log)?;
            companion = Some(bot);
        }
    } else {
        println!("Starting at the Training Academy with a fresh player.");
    }
    let settings = if dungeon.is_some() {
        format!(
            "/tank set EnableBuffing false;/tank set CombatStyle {};/tank set SummonPets {};{}",
            trial.setting,
            trial.summon,
            // The trial's hunter is bound in the Academy: a death there must not end the hunt.
            if trial.mortal {
                "/tank set LeaveAcademy true;"
            } else {
                ""
            }
        )
    } else {
        String::new()
    };
    // Leaving the character at the entrance during logout exposes an
    // undefended hunter to the sentries before Tank can observe the fight.
    let mut setup = String::from("/tank monitor on;");
    if let Some(place) = dungeon.as_ref().filter(|_| trial.mortal) {
        setup.push_str("@heal;");
        if !trial.town_bot {
            setup.push_str(&format!("@teleloc {} 1 0 0 0;", place.hunter));
        }
    }
    setup.push_str(&format!("{settings}/tank;/nav;"));
    if let Some(suit) = trial.silent {
        setup.push_str(suit.settings());
    }
    if trial.buffbot {
        // The mortal hunter is still portaling. Resolve the name when
        // the bot comes into view and learn where to come back to.
        setup.push_str(if trial.mortal {
            "/tank set Buffbot Bufftester;"
        } else {
            "/tank buffbot set Bufftester;"
        });
    }
    if let Some(place) = dungeon
        .as_ref()
        .filter(|_| trial.buffbot || trial.mortal || trial.at_drop)
    {
        setup.push_str(&format!("/tank hunt {}", place.target));
    } else {
        setup.push_str("/tank patrol start");
    }
    let result = watch(
        launch(false, &setup, trial.seconds, trial.window)?,
        &monitor,
        &dir.join("client.log"),
        trial.seconds,
        file,
    );
    if let Some(mut bot) = companion {
        check_log(&dir.join("buffbot.log"))?;
        bot.running()?;
    }
    let observed = result?;
    let last = snapshot(&monitor).ok_or("no report from Tank")?;
    if last["phase"] != "offline" {
        return Err("Tank did not mark the trial character offline at logout".into());
    }
    println!(
        "Logged out. {} requests, {} kills, {} deaths, {} pets, {} patrol points reached, {} skipped.",
        last["attacks"], last["kills"], last["deaths"], last["summons"], last["reached"], last["skipped"]
    );
    if let Some(rooms) = last["rooms"].as_u64() {
        println!("Visited {} of {rooms} reachable rooms.", last["visited"]);
    }
    println!(
        "Server reports cover {} weapon hits for {} damage and {} spell hits for {} damage. {} heals, {} recharges, {} rests, {} retreats.",
        last["hits"], last["damage"], last["spell_hits"], last["spell_damage"],
        last["heals"], last["recharges"], last["rests"], last["retreats"]
    );
    if trial.verify_combat {
        let witness = dir.join("client/settings/plugin-data/network.dereth.trial-combat");
        let request = fs::read_to_string(witness.join("attack.txt")).ok();
        let pet = fs::read_to_string(witness.join("pet.txt")).ok();
        combat_observed(
            trial.style,
            request.as_deref(),
            trial.summon,
            pet.as_deref(),
        )?;
        if trial.refill.is_some() {
            let proof = fs::read_to_string(witness.join("refill.txt")).unwrap_or_default();
            if !proof.starts_with("resumed: ") || last["bought"].as_u64().unwrap_or_default() == 0 {
                return Err(format!(
                    "the hunter did not refill its supplies and attack again: {proof}"
                ));
            }
            println!("{proof}");
        }
    }
    if trial.mortal && last["health_max"].as_u64().unwrap_or_default() < 100 {
        return Err("the trial character did not receive its health increase".into());
    }
    if trial.mortal && last["deaths"].as_u64().unwrap_or_default() > 0 {
        return Err("the hunter died during the trial".into());
    }
    if trial.buffbot {
        println!(
            "{} successful buffbot visits, {} buffs received.",
            last["buff_visits"], last["bot_buffs"]
        );
        if let Some(suit) = trial.silent {
            suit.check(dir, &last)?;
            if trial.repeat_dispel {
                observed.check_bypass(&last)?;
                println!("Marked the repeated buff loss and continued the patrol.");
            }
        }
        match last["buff_visits"].as_u64().unwrap_or_default() {
            0 => return Err("no buffs received from Bufftester. Check the trial's arrival and first encounter.".into()),
            1 => return Err("missing the second buffbot visit. Check the return route or give the hunt more time.".into()),
            _ => {}
        }
    }
    if let Some(place) = &dungeon {
        if trial.at_drop {
            check_drop(&last, &place.target)?;
            println!("Started the hunt inside {} without a journey.", place.name);
        }
        if last["cell"].as_u64().map(|c| c >> 16) != Some(u64::from(place.block)) {
            return Err(format!(
                "the character did not finish in {} (0x{:04X})",
                place.name, place.block
            ));
        }
    }
    if last["points"].as_u64().unwrap_or_default() == 0 {
        return Err("no patrol reported. Check the starting room and the world data.".into());
    }
    if last["style"] != trial.setting {
        return Err(format!(
            "expected style {}, got {}",
            trial.setting, last["style"]
        ));
    }
    Ok(())
}

fn check_drop(row: &Value, target: &str) -> Result<(), String> {
    if row["hunt"] != target || row["journey_starts"] != 0 {
        return Err(format!(
            "expected a hunt at {target} without travel, got {} and {} journeys",
            row["hunt"], row["journey_starts"]
        ));
    }
    Ok(())
}

fn combat_observed(
    style: &str,
    attack: Option<&str>,
    summon: bool,
    pet: Option<&str>,
) -> Result<(), String> {
    let Some((actual, gear)) = attack.and_then(|line| line.split_once(' ')) else {
        return Err(format!("no {style} attack with matching equipment was observed. Check the hunter's gear, skills and supplies."));
    };
    if actual == "auto"
        || equipment(actual, 1, 200).is_err()
        || gear.trim().is_empty()
        || (style != "auto" && actual != style)
    {
        return Err(format!("the observed attack did not match {style}"));
    }
    println!("Observed {actual} attack with {gear}.");
    if summon {
        if pet != Some("seen") {
            return Err("no summoned pet was seen with the hunter as its owner".into());
        }
        println!("Observed the hunter's summoned pet.");
    }
    Ok(())
}

/// A separate observer sees the actual outgoing requests and worn slots.
fn combat_fixture(
    dir: &Path,
    trial: &Trial<'_>,
    refill_block: Option<u32>,
) -> Result<PathBuf, String> {
    let path = dir.join("combat");
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    fs::write(
        path.join("plugin.toml"),
        r#"id = "network.dereth.trial-combat"
name = "Trial combat observer"
version = "1.0.0"
api = "0.17"
entry = "main.lua"
contexts = ["world"]
[permissions]
"messages" = "Checks which attacks the trial hunter sends."
[capabilities]
required = ["messages"]
"#,
    )
    .map_err(|e| e.to_string())?;
    if let Some(refill) = trial.refill {
        fs::write(path.join("refill.lua"), refill.observer()).map_err(|e| e.to_string())?;
    }
    fs::write(
        path.join("main.lua"),
        include_str!("tank_trial/combat.lua")
            .replace(
                "$REFILL_BLOCK",
                &refill_block.unwrap_or_default().to_string(),
            )
            .replace("$STYLE", trial.style)
            .replace("$ARMOR", &armor_list(trial))
            .replace("$HEAVY", &trial.heavy.is_some().to_string())
            .replace("$SUMMON", &trial.summon.to_string()),
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

fn snapshot(monitor: &Path) -> Option<Value> {
    let path = fs::read_dir(monitor)
        .ok()?
        .flatten()
        .find(|e| e.path().extension().is_some_and(|s| s == "json"))?;
    serde_json::from_slice(&fs::read(path.path()).ok()?).ok()
}

fn armor_list(trial: &Trial<'_>) -> String {
    trial
        .armor
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Keep `place` (`0x<cell> [x y z]`) as the post in the Buffbot store of the client whose folder
/// is `root`, which its setup login wrote.
fn keep_post(root: &Path, place: &str) -> Result<(), String> {
    let (cell, rest) = place
        .split_once(' ')
        .ok_or_else(|| format!("not a place: {place}"))?;
    let cell = u32::from_str_radix(cell.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
    let xyz: Vec<f64> = rest
        .trim_matches(|c| c == '[' || c == ']' || c == ' ')
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{place}: {e}"))?;
    let [x, y, z] = xyz[..] else {
        return Err(format!("not a place: {place}"));
    };
    let stores = root.join("client/settings/plugin-store/network.dereth.buffbot");
    // Until the plugin saves something, there is no store: start the character's, as the
    // client names it (the world, the account and the bot's administrator name).
    fs::create_dir_all(&stores).map_err(|e| format!("{}: {e}", stores.display()))?;
    let first = stores.join(format!("character_Conformance_{BOT}__Bufftester.json"));
    if !first.exists() {
        fs::write(&first, "{}").map_err(|e| e.to_string())?;
    }
    let mut kept = false;
    for entry in fs::read_dir(&stores).map_err(|e| format!("{}: {e}", stores.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let character = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("character_") && n.ends_with(".json"));
        if !character {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut store: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        store["buffbot_post"] =
            serde_json::json!({ "cell": cell, "x": x, "y": y, "z": z, "heading": 0.0 });
        fs::write(&path, store.to_string()).map_err(|e| e.to_string())?;
        kept = true;
    }
    if kept {
        Ok(())
    } else {
        Err(format!("no Buffbot store in {}", stores.display()))
    }
}

fn check_preparation(dir: &Path) -> Result<(), String> {
    check_prepared(dir, "hunter")
}

/// Whether the preparation of the client whose folder is `dir` (`who` in the error) said ready.
fn check_prepared(dir: &Path, who: &str) -> Result<(), String> {
    let result = fs::read_to_string(
        dir.join("client/settings/plugin-data/network.dereth.trial-prepare/result.txt"),
    )
    .map_err(|e| format!("{who} preparation did not finish: {e}"))?;
    if result != "ready" {
        return Err(format!("{who} preparation failed: {result}"));
    }
    Ok(())
}

/// Prepare skills and lifestone before hunting. A separate login makes
/// the server's changed attributes visible before combat begins.
fn prepare_fixture(dir: &Path, trial: &Trial<'_>, companion: bool) -> Result<PathBuf, String> {
    let path = dir.join(if companion { "prepare-bot" } else { "prepare" });
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    fs::write(
        path.join("plugin.toml"),
        r#"id = "network.dereth.trial-prepare"
name = "Trial preparation"
version = "1.0.0"
api = "0.17"
entry = "main.lua"
contexts = ["world"]
[permissions]
"act.interactive" = "Trains the disposable hunter and uses the Life Stone in town."
"chat.send" = "Sets up the hunter on the trial server."
"auto.nav" = "Walks the disposable character to the Holtburg Life Stone."
"auto.craft" = "Equips the trial armor and leaves spare arrows in the Academy for empty bow tests."
"auto.trade" = "Returns the Academy Exit Token to Jonathan on the trial server."
[capabilities]
required = ["nav.journey"]
"#,
    )
    .map_err(|e| e.to_string())?;
    let code = include_str!("tank_trial/mortal.lua")
        .replace("$COMPANION", &companion.to_string())
        .replace("$STYLE", trial.style)
        .replace("$MORTAL", &trial.mortal.to_string())
        .replace(
            "$EMPTY_BOW",
            &(trial.setting == "auto"
                && matches!(trial.style, "crossbow" | "atlatl")
                && trial.tier < 3)
                .to_string(),
        )
        .replace("$LIFE", &trial.life_magic.to_string())
        .replace("$ARMOR", &armor_list(trial))
        .replace(
            "$TOWN",
            &(trial.town_bot || trial.market.is_some_and(market::Route::hunts)).to_string(),
        )
        .replace("$SUMMON", if trial.summon { "true" } else { "false" })
        .replace(
            "$HEAVY",
            &trial.heavy.map_or_else(
                || "nil".to_owned(),
                |(w, d)| format!("{{ [44] = {w}, [6] = {d} }}"),
            ),
        )
        .replace("$TIER", &trial.tier.to_string());
    fs::write(path.join("main.lua"), code).map_err(|e| e.to_string())?;
    Ok(path)
}

/// A second client that can read requests and cast spells but cannot reply in chat.
fn silent_fixture(dir: &Path, suit: Suit) -> Result<PathBuf, String> {
    let path = dir.join("silent");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    fs::write(
        path.join("plugin.toml"),
        r#"id = "network.dereth.trial-silent"
name = "Trial companion"
version = "1.0.0"
api = "0.17"
entry = "main.lua"
contexts = ["world"]
[permissions]
"read.chat.private" = "Receives the trial hunter's request."
"auto.support" = "Casts spells on the trial hunter."
"#,
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        path.join("main.lua"),
        include_str!("tank_trial/silent.lua").replace("$SPELLS", &suit.list()),
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Only the disposable hunter loads this fixture. A dispel after reaching the
/// first few patrol points exercises an actual renewal without waiting for expiry.
fn refresh_fixture(
    dir: &Path,
    block: u32,
    silent: Option<Suit>,
    repeat_dispel: bool,
) -> Result<PathBuf, String> {
    let path = dir.join("refresh");
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    fs::write(
        path.join("plugin.toml"),
        r#"id = "network.dereth.trial-refresh"
name = "Trial refresh"
version = "1.0.0"
api = "0.17"
entry = "main.lua"
contexts = ["world"]
[permissions]
"plugins.call" = "Checks when Tank has begun its patrol."
"chat.send" = "Removes trial buffs to test the return journey."
[capabilities]
required = ["status"]
"#,
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        path.join("main.lua"),
        include_str!("tank_trial/refresh.lua")
            .replace("$REPEAT", &repeat_dispel.to_string())
            .replace("$BLOCK", &block.to_string())
            .replace("$SPELLS", &silent.map(Suit::list).unwrap_or_default()),
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Stop each child before removing its private settings, including on an early exit.
struct Client(Child);

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Client {
    fn start(mut cmd: Command, log: &Path) -> Result<Self, String> {
        let out = fs::File::create(log).map_err(|e| e.to_string())?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        cmd.stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .spawn()
            .map(Self)
            .map_err(|e| e.to_string())
    }

    fn running(&mut self) -> Result<(), String> {
        if let Some(status) = self.0.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("the second client exited early with {status}"));
        }
        Ok(())
    }

    fn wait_until_ready(&mut self, log: &Path) -> Result<(), String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(150) {
            self.running()?;
            if fs::read_to_string(log)
                .is_ok_and(|text| text.contains("--nav-prep: \"/buffbot on\""))
            {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err("the buffbot never entered the world".into())
    }
}

/// The server can remove the member from the fellowship at logout.
#[derive(Default)]
struct Observed {
    joined: bool,
    trap_at: Option<(u64, u64)>,
}

impl Observed {
    fn check_bypass(&self, last: &Value) -> Result<(), String> {
        let Some((start, kills)) = self.trap_at else {
            return Err("Tank did not mark the repeated buff loss".into());
        };
        if last["buff_visits"].as_u64().unwrap_or(0) < 3
            || last["reached"].as_u64().unwrap_or(0) <= start
            || last["kills"].as_u64().unwrap_or(0) <= kills
        {
            return Err("expected a third buffbot visit, more patrol points and a kill after the repeated buff loss".into());
        }
        Ok(())
    }
}

/// Display progress during the run. Totals depend on the world's spawns and the character.
fn watch(
    cmd: Command,
    monitor: &Path,
    log: &Path,
    linger: u32,
    file: Option<fs::File>,
) -> Result<Observed, String> {
    let minimized = cmd.get_args().any(|a| a == "--minimize-on-enter");
    let child = Client::start(cmd, log)?;
    // Keep the budget warnings and measurements even if the hunt ended early.
    let observed = observe(child, monitor, linger, file, None, minimized);
    let log = check_log(log);
    let observed = observed?;
    log?;
    Ok(observed)
}

fn observe(
    mut child: Client,
    monitor: &Path,
    linger: u32,
    mut file: Option<fs::File>,
    expected_stop: Option<&str>,
    minimized: bool,
) -> Result<Observed, String> {
    let mut observed = Observed::default();
    let mut hidden_since = None;
    let mut hidden_for = 0;
    let mut gap = 0;
    let mut last_sample = None;
    let start = Instant::now();
    let mut previous = String::new();
    let status = loop {
        let status = child.0.try_wait().map_err(|e| e.to_string())?;
        if let Some(row) = snapshot(monitor) {
            if row["window"] == "minimized" {
                if let Some(t) = row["time"].as_u64() {
                    let start = hidden_since.get_or_insert(t);
                    hidden_for = hidden_for.max(t.saturating_sub(*start));
                    gap = gap.max(row["update_gap"].as_u64().unwrap_or(0));
                }
            } else {
                hidden_since = None;
            }
            if let Some(output) = &mut file {
                recording::append(output, &mut last_sample, &row)?;
            }
            let mut line = format!("{}  HP {}/{}  Stamina {}/{}  Mana {}/{}  {}  Patrol {}/{}  Reached {}  Stuck {}  Attacks {}  Kills {}  Deaths {}",
                row["state"].as_str().unwrap_or("?"), row["health"], row["health_max"],
                row["stamina"], row["stamina_max"], row["mana"], row["mana_max"],
                row["pause_reason"].as_str().or(row["target"].as_str()).unwrap_or("-"),
                row["waypoint"].as_u64().unwrap_or_default(), row["points"], row["reached"], row["stuck"], row["attacks"], row["kills"], row["deaths"]);
            if let Some(rooms) = row["rooms"].as_u64() {
                line.push_str(&format!("  Rooms {}/{rooms}", row["visited"]));
            }
            if let Some(n) = row["retreats"].as_u64().filter(|n| *n > 0) {
                line.push_str(&format!("  Retreats {n}"));
            }
            if let Some(n) = row["damage_6s"].as_u64().filter(|n| *n > 0) {
                line.push_str(&format!("  Took {n} in 6s"));
                if let Some(name) = row["last_attacker"].as_str() {
                    line.push_str(&format!("  Last hit by {name}"));
                }
                if let Some(n) = row["nearby"].as_u64() {
                    line.push_str(&format!("  Nearby {n}"));
                }
            }
            if let Some(n) = row["fellows"].as_u64() {
                observed.joined |= n == 2 && row["leading"] == false;
                line.push_str(&format!("  Fellowship {n}/9"));
            }
            if row["trap_count"].as_u64().is_some_and(|n| n > 0) {
                if observed.trap_at.is_none() {
                    observed.trap_at = row["reached"].as_u64().zip(row["kills"].as_u64());
                }
                line.push_str(&format!("  Buff loss spots {}", row["trap_count"]));
            }
            if let Some(stage) = row["vendor_stage"].as_str() {
                line.push_str(&format!(
                    "  Vendor {}/{} {} {stage}",
                    row["vendor_stop"],
                    row["vendor_stops"],
                    row["vendor"].as_str().unwrap_or("?")
                ));
            }
            if let Some(stage) = row["buffbot_stage"].as_str() {
                line.push_str(&format!("  Buffbot {stage}  Buffs {}", row["bot_buffs"]));
                if let Some(need) = row["buff_expected"].as_u64().filter(|&n| n > 0) {
                    line.push_str(&format!("  Ready {}/{need}", row["buff_ready"]));
                }
            }
            if let Some(error) = row["destination_error"].as_str().filter(|s| !s.is_empty()) {
                return Err(format!("Tank could not start a patrol: {error}"));
            }
            if let Some(error) = row["stopped"].as_str() {
                if row["state"] == "Stopped" && !error.is_empty() && Some(error) != expected_stop {
                    return Err(format!("Tank stopped: {error}"));
                }
                line.push_str(&format!("  {error}"));
            }
            if let Some(attack) = row["last_attack"].as_str() {
                line.push_str(&format!("  {attack}"));
            }
            if let Some(other) = row["offhand"].as_str() {
                line.push_str(&format!(" + {other}"));
            }
            if row["summon"] == true {
                let pet = row["pet"]
                    .as_str()
                    .or(row["pet_status"].as_str())
                    .unwrap_or("-");
                line.push_str(&format!("  Pet {pet}"));
            }
            if line != previous {
                println!("{:>4}s  {line}", start.elapsed().as_secs());
                previous = line;
            }
        }
        if let Some(status) = status {
            break status;
        }
        if start.elapsed().as_secs() > u64::from(linger) + 180 {
            return Err("the client did not exit".into());
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    if !status.success() {
        return Err(format!("the client exited with {status}"));
    }
    if minimized {
        if hidden_for == 0 {
            return Err("Tank did not report continued updates while minimized".into());
        }
        println!(
            "Tank reported {hidden_for} seconds minimized. Longest reported update gap: {gap} s."
        );
    }
    Ok(observed)
}

fn check_log(log: &Path) -> Result<(), String> {
    let output = fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut failed = false;
    for line in output.lines() {
        if let Some((id @ ("tank" | "navigator" | "buffbot"), summary)) = line
            .split_once("dereth::plugin: network.dereth.")
            .and_then(|(_, s)| s.split_once(": profile over "))
        {
            println!("{id} over {summary}");
            continue;
        }
        if !(line.contains("ERROR")
            || line.contains("budget")
            || line.contains("suspended")
            || line.contains("WARN") && line.contains("plugin"))
        {
            continue;
        }
        eprintln!("{line}");
        if line.contains("network.dereth.")
            && (line.contains("suspended") || line.contains("over its time budget"))
        {
            failed = true;
        }
    }
    if failed {
        return Err("a plugin ran over budget or was suspended during the trial".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_loop_with_no_further_kills_does_not_prove_the_hunter_got_past_a_trigger() {
        let mut observed = Observed::default();
        let mut row = serde_json::json!({"buff_visits":3, "reached":96, "kills":3});
        assert!(observed.check_bypass(&row).is_err());
        observed.trap_at = Some((4, 3));
        assert!(observed.check_bypass(&row).is_err());
        row["kills"] = 4.into();
        assert!(observed.check_bypass(&row).is_ok());
        row["buff_visits"] = 2.into();
        assert!(observed.check_bypass(&row).is_err());
        row["buff_visits"] = 3.into();
        row["reached"] = 4.into();
        assert!(observed.check_bypass(&row).is_err());
    }

    #[test]
    fn a_life_magic_trial_brings_one_wand_and_the_components_for_its_restoring_spells() {
        for style in ["void", "war", "harm", "drain", "2h", "crossbow", "dual"] {
            for tier in 1..=3 {
                let kit = hunter_gear(style, tier, true, false).unwrap();
                let original = equipment(style, tier, 200).unwrap();
                assert_eq!(hunter_gear(style, tier, false, false).unwrap(), original);
                assert!(kit.starts_with(&original));
                for command in [
                    "@ci 2472;",
                    "@ci 15270;",
                    "@ci 20631 200;",
                    "@ci 691 100;",
                    "@addspell 6;",
                    "@addspell 1676;",
                ] {
                    assert_eq!(kit.matches(command).count(), 1, "{style} {tier} {command}");
                }
                for (level, scarab, spells) in
                    [(2, 686, [1158, 1179, 1678]), (3, 690, [1161, 1182, 1681])]
                {
                    if tier >= level {
                        assert_eq!(kit.matches(&format!("@ci {scarab} 100;")).count(), 1);
                        for id in spells {
                            assert_eq!(kit.matches(&format!("@addspell {id};")).count(), 1);
                        }
                    } else {
                        assert!(!kit.contains(&format!("@addspell {};", spells[0])));
                    }
                }
            }
        }
    }

    #[test]
    fn the_hunter_starts_one_tincture_above_the_point_where_it_calls_on_the_healer() {
        let order = Refill::Tinctures;
        let kit = potions(false, Some(order));
        assert!(kit.contains("@ci 27326 6;"));
        assert!(!kit.contains("@ci 378 "));
        assert!(order
            .order()
            .contains("25 Stamina Tincture @ Thelnoth Cort the Healer"));
        assert!(order.observer().contains(r#"27326, "tinctures", 25"#));
        assert!(!order.observer().contains("$STOCK"));
    }

    #[test]
    fn a_tincture_trial_needs_the_starting_doses_and_a_single_refill_order() {
        let bad = |other: &str| {
            trial(&[
                "--dungeon".into(),
                "Tusker Armory".into(),
                "--style".into(),
                "1h".into(),
                "--refill-tinctures".into(),
                other.into(),
            ])
            .unwrap_err()
        };
        assert_eq!(
            bad("--bare"),
            "--refill-tinctures needs starting tinctures, leave out --bare"
        );
        assert_eq!(
            bad("--refill-tapers"),
            "choose one refill order for the trial"
        );
    }

    #[test]
    fn a_refill_trial_starts_with_enough_tapers_to_hunt_but_less_than_the_order() {
        for style in ["war", "void", "harm", "drain"] {
            let kit = hunter_gear(style, 3, true, true).unwrap();
            assert_eq!(kit.matches("@ci 20631 ").count(), 1);
            assert!(kit.contains("@ci 20631 50;"));
        }
        assert!(hunter_gear("bow", 3, true, true).is_err());
    }

    #[test]
    fn starting_at_the_drop_requires_the_selected_hunt_and_no_travel_attempts() {
        let target = "Tusker Barracks";
        let mut status = serde_json::json!({"hunt":target});
        assert!(check_drop(&status, target).is_err());
        status["journey_starts"] = 0.into();
        assert!(check_drop(&status, target).is_ok());
        assert!(check_drop(&status, "Tusker Holding").is_err());
        status["journey_starts"] = 1.into();
        assert!(check_drop(&status, target).is_err());
    }

    #[test]
    fn the_automatic_archer_kit_adds_all_three_launchers_and_one_ammunition_type() {
        assert!(spare_launchers("auto").is_err());
        assert!(spare_launchers("dual").unwrap().is_empty());
        for (style, ammo) in [("bow", 300), ("crossbow", 305), ("atlatl", 12464)] {
            let kit = equipment(style, 1, 200).unwrap() + spare_launchers(style).unwrap();
            for launcher in [306, 312, 12463] {
                assert_eq!(kit.matches(&format!("@ci {launcher};")).count(), 1);
            }
            assert!(kit.contains(&format!("@ci {ammo} 200;")));
            assert_eq!(kit.matches("@ci ").count(), 4);
        }
    }

    #[test]
    fn a_configured_style_alone_cannot_pass_combat_verification() {
        for (mode, attack, pet, observed, passes) in [
            ("dual", None, false, None, false),
            ("dual", Some("1h Training Sword"), false, None, false),
            ("dual", Some("dual Sword + Dagger"), true, None, false),
            (
                "dual",
                Some("dual Sword + Dagger"),
                true,
                Some("seen"),
                true,
            ),
            ("auto", Some("bow Bow + Arrow"), false, None, true),
            ("auto", Some("auto Wand"), false, None, false),
            ("auto", Some("unknown Wand"), false, None, false),
            ("war", Some("war "), false, None, false),
            (
                "void",
                Some("war Wand casting Flame Bolt I"),
                false,
                None,
                false,
            ),
            (
                "drain",
                Some("harm Wand casting Harm Other VI"),
                false,
                None,
                false,
            ),
        ] {
            assert_eq!(
                combat_observed(mode, attack, pet, observed).is_ok(),
                passes,
                "{mode} {attack:?}"
            );
        }
    }
}
