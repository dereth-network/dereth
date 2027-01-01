//! Command lines: what to run, from where, and with which arguments.
//!
//! A [`LaunchPlan`] never holds the password. It holds a placeholder where the password goes, so
//! the plan can be logged, shown and tested freely, and the secret is put in only at the moment of
//! spawning ([`LaunchPlan::argv`]). The redacted form ([`LaunchPlan::redacted`]) is the only form
//! that may reach a log.
//!
//! The forms, per client and server:
//!
//! | client | form |
//! |---|---|
//! | Dereth | `dereth-client.exe -a <account> -v <password> -h <host> -p <port> --dat-dir <dir> [--classic-dat-dir <dir>] [--overlay-address <host>:<port>] [--world-status <url>] [--nav-hints <dir>] [--world-base <set>] [--era <era>] [--era-features <version>:<bits>] [--heritages <n,n,...>] [--logon-version <string>] [--world-profile <name>]` |
//! | retail, ACE or Empyrean | `acclient.exe -a <account> -v <password> -h <host>:<port>` |
//! | retail, GDLE | `acclient.exe -h <host> -p <port> -a <account>:<password>` |
//!
//! A retail client runs from its own folder and reads the dats beside it. The Dereth client runs
//! from its own folder too, and reads the dat set it is given, and the Classic set when it is
//! given one ([`crate::choices::dat_dirs`] decides which). When the world names the era it
//! plays, the Dereth client is told it, and the systems the world has with it, so its screens show
//! that world's systems from the start. The systems go as the shared bitfield
//! (`dereth_primitives::EraFeatureBits`): the world's whole set, the era's table with what the
//! world turned on or off over it. A world whose status lists the heritages a new character may
//! be names them too. A world that names no era plays the end of retail, and the
//! client is told nothing: it plays the end of retail from the later files its world is drawn
//! from. A world that runs a client of its own
//! ([`crate::known`]) also names the set its world is drawn from, the logon version its server
//! accepts and the rules its client played by. A world whose status the launcher may read is
//! named by its status's address, where the client finds what the server publishes of its world.
//! A world played through a relay on this computer names its server's own address too, which the
//! client keeps the world's files under while it connects to the relay.

use std::path::PathBuf;

use dereth_primitives::{EraFeatureBits, EraFeatureOverrides, EraId};

use crate::install::{ClientKind, Installation};
use crate::world::{Emulator, World};

/// The world's whole set of systems as the bitfield the Dereth client reads: its era's table (the
/// end of retail's when it names none) with [`World::era_features`] over it. `None` when nobody
/// said its systems, or what was said does not read.
fn era_feature_bits(world: &World) -> Option<EraFeatureBits> {
    let text = world
        .era_features
        .as_deref()
        .filter(|f| !f.trim().is_empty())?;
    let (overrides, _unknown) = EraFeatureOverrides::parse(text).ok()?;
    let era = world
        .era
        .as_deref()
        .and_then(EraId::parse)
        .unwrap_or_default();
    Some(EraFeatureBits::of(overrides.apply(era.features())))
}

/// One argument, or a placeholder for a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Plain(String),
    /// The password, alone.
    Password,
    /// `<account>:<password>`, GDLE's form.
    AccountAndPassword(String),
    /// The friends ticket of an Asheron's Call 2 world's friends service for this account and the
    /// password ([`crate::auberean::friends_ticket`]).
    FriendsTicket(String),
}

/// Everything needed to start a client, minus the password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub exe: PathBuf,
    pub working_dir: PathBuf,
    pub args: Vec<Arg>,
}

/// What the plan is built from.
#[derive(Debug, Clone)]
pub struct LaunchRequest<'a> {
    pub world: &'a World,
    pub install: &'a Installation,
    /// Whether the install is the world's own copy of a retail client, which the world may write
    /// into ([`crate::choices::writes_retail_files`]).
    pub writable: bool,
    pub account: &'a str,
    /// The dats the Dereth client should open. Ignored for a retail client, which reads the dats
    /// beside it.
    pub dat_dir: Option<PathBuf>,
    /// The Classic set (`portal.dat`, `cell.dat`) for the Dereth client, when it is not in
    /// `dat_dir`. Ignored for a retail client.
    pub classic_dat_dir: Option<PathBuf>,
    /// Operator-supplied arguments, placed first.
    pub extra_args: &'a [String],
    /// Where the caller wrote the world's plugin policy document, when the entry carries it
    /// inline; a policy published at a URL is passed as the URL.
    pub plugin_policy_file: Option<PathBuf>,
    /// The plugin packages the launcher installed, offered to the Dereth client, which loads each
    /// the first time it sees it, until the player unticks it
    /// ([`crate::plugins::Shelf::offered_packages`]).
    pub plugins: Vec<PathBuf>,
    /// The art packs the player turned on, in the order they are drawn: a later one wins where two
    /// replace the same thing ([`crate::art::Shelf::stack`]).
    pub art_packs: Vec<PathBuf>,
    /// The interface every world starts in until the player changes it there in game
    /// ([`crate::interface::default_of`]); `None` while the player has chosen none.
    pub interface: Option<crate::interface::Interface>,
    /// The place package of the world's era ([`crate::places`]), when one is built: the Dereth
    /// client's travel takes it in as hints.
    pub nav_hints: Option<PathBuf>,
    /// The lands this computer built (New Dereth's data set), each handed to the Dereth client as
    /// a `--dat-overlay` in order: the client starts a world on one of them from it, so its server
    /// sends only what it serves over the land.
    pub dat_overlays: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// The world lists no address to connect to.
    NoEndpoint,
    /// The Dereth client was given no dat set.
    NoDats,
    /// The client plays Asheron's Call 2, whose plans are [`crate::auberean`]'s.
    OtherGame,
}

impl core::fmt::Display for PlanError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PlanError::NoEndpoint => write!(f, "this world has no address to connect to"),
            PlanError::NoDats => write!(f, "choose the data files for the Dereth client"),
            PlanError::OtherGame => write!(f, "Auberean plays Asheron's Call 2's worlds"),
        }
    }
}

impl std::error::Error for PlanError {}

fn plain(s: impl Into<String>) -> Arg {
    Arg::Plain(s.into())
}

/// What the Dereth client is told about the world it plays, whatever starts it: one description,
/// built from the world as the launcher shows it (its list row, the built-in table of worlds that
/// run a client of their own, and its status ping or document). The desktop launcher puts it on
/// the client's command line ([`plan`]); the web page hands the same words to the client in the
/// browser, which reads them with the same parser.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WorldLaunch {
    /// The data set the world is drawn from, which the player's files must hold.
    pub set: crate::datset::SetKind,
    /// `--world-base`: the set the world names for its world, when it names one.
    pub world_base: Option<String>,
    /// `--era`.
    pub era: Option<String>,
    /// `--era-features`: the world's whole set of systems as the shared bitfield.
    pub era_features: Option<String>,
    /// `--heritages`: the heritages a new character may be, when the world lists them.
    pub heritages: Option<String>,
    /// `--logon-version`, for a world whose server wants another than the end of retail's.
    pub logon_version: Option<String>,
    /// `--world-profile`: the rules the world's own client played by.
    pub world_profile: Option<String>,
}

/// The description of `world` for the client: [`WorldLaunch`].
#[must_use]
pub fn describe(world: &World) -> WorldLaunch {
    let some = |v: Option<&str>| v.filter(|s| !s.is_empty()).map(str::to_owned);
    WorldLaunch {
        set: crate::choices::required_set_for(world),
        // The client knows two bases, the later files and the older pair: a world that names the
        // 1999 pair (as one written when it was a kind of its own does) names the older pair.
        world_base: some(world.world_base.as_deref()).map(|b| {
            if b.eq_ignore_ascii_case("original") {
                "classic".to_owned()
            } else {
                b
            }
        }),
        era: some(world.era.as_deref()),
        era_features: era_feature_bits(world).map(|b| b.to_string()),
        heritages: world
            .heritages
            .as_ref()
            .filter(|h| !h.is_empty())
            .map(|h| h.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
        logon_version: some(world.logon_version.as_deref()),
        world_profile: some(world.world_profile.as_deref()),
    }
}

impl WorldLaunch {
    /// The description as the client's switches, each only when it is said.
    #[must_use]
    pub fn args(&self) -> Vec<String> {
        [
            ("--world-base", &self.world_base),
            ("--era", &self.era),
            ("--era-features", &self.era_features),
            ("--heritages", &self.heritages),
            ("--logon-version", &self.logon_version),
            ("--world-profile", &self.world_profile),
        ]
        .into_iter()
        .filter_map(|(switch, v)| v.as_ref().map(|v| [switch.to_owned(), v.clone()]))
        .flatten()
        .collect()
    }
}

/// The address of `world`'s status document when a launcher may read it
/// ([`crate::direct::is_status_url`]): where the Dereth client finds what the world's server
/// publishes (its portal table and its places), for its journeys and its map.
#[must_use]
pub fn world_status(world: &World) -> Option<&str> {
    world
        .status_url
        .as_deref()
        .filter(|u| crate::direct::is_status_url(u))
        .map(str::trim)
}

/// Build the command line for a launch.
pub fn plan(req: &LaunchRequest<'_>) -> Result<LaunchPlan, PlanError> {
    let ep = req.world.endpoint.as_ref().ok_or(PlanError::NoEndpoint)?;
    let mut args: Vec<Arg> = req.extra_args.iter().cloned().map(Arg::Plain).collect();
    let working_dir = req.install.path.clone();
    let exe = req.install.exe_path();
    if req.writable && req.install.kind == ClientKind::Retail {
        // That client only reads its data files unless it is told this.
        args.extend([plain("-rodat"), plain("off")]);
    }

    match req.install.kind {
        ClientKind::Dereth => {
            let dats = req.dat_dir.as_ref().ok_or(PlanError::NoDats)?;
            // A GDLE server reads the password whole only from GDLE's own form, as it does from
            // the retail client. A world played through the relay is reached through it instead,
            // and the relay reads the password from its own field.
            if req.world.emulator == Emulator::Gdle && req.world.upstream.is_none() {
                args.extend([plain("-a"), Arg::AccountAndPassword(req.account.to_owned())]);
            } else {
                args.extend([plain("-a"), plain(req.account), plain("-v"), Arg::Password]);
            }
            args.extend([
                plain("-h"),
                plain(ep.address.clone()),
                plain("-p"),
                plain(ep.port.to_string()),
                plain("--dat-dir"),
                plain(dats.display().to_string()),
            ]);
            if let Some(classic) = &req.classic_dat_dir {
                args.extend([
                    plain("--classic-dat-dir"),
                    plain(classic.display().to_string()),
                ]);
            }
            if let Some(server) = &req.world.upstream {
                args.extend([
                    plain("--overlay-address"),
                    plain(format!("{}:{}", server.address, server.port)),
                ]);
            }
            args.extend(
                crate::interface::args(&req.world.slug, req.interface)
                    .into_iter()
                    .map(Arg::Plain),
            );
            if let Some(status) = world_status(req.world) {
                args.extend([plain("--world-status"), plain(status)]);
            }
            if let Some(hints) = &req.nav_hints {
                args.extend([plain("--nav-hints"), plain(hints.display().to_string())]);
            }
            for land in &req.dat_overlays {
                args.extend([plain("--dat-overlay"), plain(land.display().to_string())]);
            }
            args.extend(describe(req.world).args().into_iter().map(Arg::Plain));
            // The world's plugin policy, for the client's plugin host to honour and show.
            let policy = req
                .world
                .plugin_policy_url()
                .map(str::to_owned)
                .or_else(|| {
                    req.plugin_policy_file
                        .as_ref()
                        .map(|f| f.display().to_string())
                });
            if let Some(p) = policy {
                args.extend([plain("--plugin-policy"), plain(p)]);
            }
            for p in &req.plugins {
                args.extend([plain("--offer-plugins"), plain(p.display().to_string())]);
            }
            for p in &req.art_packs {
                args.extend([plain("--art-pack"), plain(p.display().to_string())]);
            }
        }
        ClientKind::Auberean => return Err(PlanError::OtherGame),
        ClientKind::Retail if req.world.emulator == Emulator::Gdle => {
            args.extend([
                plain("-h"),
                plain(ep.address.clone()),
                plain("-p"),
                plain(ep.port.to_string()),
                plain("-a"),
                Arg::AccountAndPassword(req.account.to_owned()),
            ]);
        }
        ClientKind::Retail => {
            args.extend([
                plain("-a"),
                plain(req.account),
                plain("-v"),
                Arg::Password,
                plain("-h"),
                plain(format!("{}:{}", ep.address, ep.port)),
            ]);
        }
    }
    Ok(LaunchPlan {
        exe,
        working_dir,
        args,
    })
}

impl LaunchPlan {
    /// The real argument vector, with the password in place. For spawning only.
    pub fn argv(&self, password: &str) -> Vec<String> {
        self.args
            .iter()
            .map(|a| match a {
                Arg::Plain(s) => s.clone(),
                Arg::Password => password.to_owned(),
                Arg::AccountAndPassword(acct) => format!("{acct}:{password}"),
                Arg::FriendsTicket(acct) => {
                    crate::auberean::friends_ticket(acct, password).unwrap_or_default()
                }
            })
            .collect()
    }

    /// The command line with every secret replaced by `***`. The only form that may be logged.
    pub fn redacted(&self) -> String {
        let mut out = quote(&self.exe.display().to_string());
        for a in &self.args {
            out.push(' ');
            out.push_str(&match a {
                Arg::Plain(s) => quote(s),
                Arg::Password | Arg::FriendsTicket(_) => "***".into(),
                Arg::AccountAndPassword(acct) => format!("{}:***", quote(acct)),
            });
        }
        out
    }
}

fn quote(s: &str) -> String {
    if s.is_empty() || s.contains([' ', '\t', '"']) {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datset::Iterations;
    use crate::install::IdentifiedBy;
    use crate::world::Endpoint;

    fn world(emu: Emulator) -> World {
        let mut w = World::new("eulmore", "Eulmore");
        w.emulator = emu;
        w.endpoint = Some(Endpoint {
            address: "eulmore.example".into(),
            port: 19000,
            transport: None,
        });
        w
    }

    fn inst(kind: ClientKind) -> Installation {
        Installation {
            id: "i".into(),
            path: PathBuf::from("/games/ac"),
            exe: if kind == ClientKind::Dereth {
                "dereth-client.exe".into()
            } else {
                "acclient.exe".into()
            },
            kind,
            client_id: "x".into(),
            version: None,
            build_date: None,
            net_version: None,
            identified_by: IdentifiedBy::ExeSha256,
            modifications: vec![],
            multi_instance: true,
            own_dats: Iterations::default(),
            verified_at: None,
            manifest_result: None,
            downloaded: false,
        }
    }

    fn req<'a>(w: &'a World, i: &'a Installation) -> LaunchRequest<'a> {
        LaunchRequest {
            writable: false,
            world: w,
            install: i,
            account: "player",
            dat_dir: Some(PathBuf::from("/lib/eor")),
            classic_dat_dir: None,
            extra_args: &[],
            plugin_policy_file: None,
            plugins: Vec::new(),
            art_packs: Vec::new(),
            interface: None,
            nav_hints: None,
            dat_overlays: Vec::new(),
        }
    }

    /// Behaviour: none (tooling: the Dereth client is handed the place package of the world's era
    /// when the launcher has one, and a retail client never is)
    #[test]
    fn the_eras_place_package_reaches_the_dereth_client_and_never_retail() {
        let w = world(Emulator::Empyrean);
        let hints = |i: &Installation, package: Option<&str>| {
            let mut r = req(&w, i);
            r.nav_hints = package.map(PathBuf::from);
            let argv = plan(&r).unwrap().argv("x");
            argv.iter()
                .position(|a| a == "--nav-hints")
                .map(|at| argv[at + 1].clone())
        };
        let dereth = inst(ClientKind::Dereth);
        assert_eq!(hints(&dereth, None), None);
        assert_eq!(
            hints(&dereth, Some("/data/places/eor-v0.9.296")).as_deref(),
            Some("/data/places/eor-v0.9.296")
        );
        assert_eq!(
            hints(&inst(ClientKind::Retail), Some("/data/places/eor-v0.9.296")),
            None
        );
    }

    /// Behaviour: none (tooling: the Dereth client is handed the lands this computer built, each
    /// as a `--dat-overlay` in order, and a retail client never is)
    #[test]
    fn the_lands_built_here_reach_the_dereth_client_as_dat_overlays_and_never_retail() {
        let w = world(Emulator::Empyrean);
        let lands = |i: &Installation| {
            let mut r = req(&w, i);
            r.dat_overlays = vec![
                PathBuf::from("/lib/newdereth/overlay"),
                PathBuf::from("/lib/other/overlay"),
            ];
            let argv = plan(&r).unwrap().argv("x");
            assert!(!argv.iter().any(|a| a == "--local-land"), "{argv:?}");
            argv.iter()
                .enumerate()
                .filter(|(_, a)| *a == "--dat-overlay")
                .map(|(at, _)| argv[at + 1].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lands(&inst(ClientKind::Dereth)),
            ["/lib/newdereth/overlay", "/lib/other/overlay"]
        );
        assert!(lands(&inst(ClientKind::Retail)).is_empty());
    }

    /// The client knows the later files and the older pair: a world naming the 1999 pair as its
    /// base names the older pair.
    #[test]
    fn a_world_naming_the_1999_pair_as_its_base_tells_the_client_the_older_pair() {
        let mut w = world(Emulator::Empyrean);
        w.world_base = Some("original".into());
        assert_eq!(describe(&w).world_base.as_deref(), Some("classic"));
        w.world_base = Some("modern".into());
        assert_eq!(describe(&w).world_base.as_deref(), Some("modern"));
    }

    #[test]
    fn the_art_packs_turned_on_reach_the_dereth_client_in_their_order_and_never_retail() {
        let (w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        let mut r = req(&w, &i);
        r.art_packs = vec![
            PathBuf::from("/a/trees/current.dat"),
            PathBuf::from("/a/houses/current.dat"),
        ];
        let argv = plan(&r).unwrap().argv("x");
        assert!(argv.ends_with(&[
            "--art-pack".into(),
            "/a/trees/current.dat".into(),
            "--art-pack".into(),
            "/a/houses/current.dat".into()
        ]));
        let retail = inst(ClientKind::Retail);
        let mut r = req(&w, &retail);
        r.art_packs = vec![PathBuf::from("/a/trees/current.dat")];
        assert!(!plan(&r).unwrap().argv("x").contains(&"--art-pack".into()));
    }

    #[test]
    fn a_worlds_plugin_policy_reaches_the_dereth_client_as_a_url_or_the_file_it_was_written_to() {
        let (mut w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        w.plugin_policy = Some("https://eulmore.example/policy.toml".into());
        let p = plan(&req(&w, &i)).unwrap();
        assert!(p.argv("x").ends_with(&[
            "--plugin-policy".into(),
            "https://eulmore.example/policy.toml".into()
        ]));
        w.plugin_policy = Some("policy_version = 1".into());
        let mut r = req(&w, &i);
        assert!(!plan(&r)
            .unwrap()
            .argv("x")
            .contains(&"--plugin-policy".into()));
        r.plugin_policy_file = Some(PathBuf::from("/tmp/eulmore.toml"));
        assert!(plan(&r)
            .unwrap()
            .argv("x")
            .ends_with(&["--plugin-policy".into(), "/tmp/eulmore.toml".into()]));
    }

    #[test]
    fn a_worlds_status_reaches_the_dereth_client_when_a_launcher_may_read_it_and_never_retail() {
        let (mut w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        let status = |w: &World, i: &Installation| {
            let argv = plan(&req(w, i)).unwrap().argv("x");
            argv.iter()
                .position(|a| a == "--world-status")
                .map(|at| argv[at + 1].clone())
        };
        assert_eq!(status(&w, &i), None, "a world with no status");
        w.status_url = Some("https://eulmore.example/status".into());
        assert_eq!(
            status(&w, &i).as_deref(),
            Some("https://eulmore.example/status")
        );
        w.status_url = Some("http://127.0.0.1:9100/status".into());
        assert_eq!(
            status(&w, &i).as_deref(),
            Some("http://127.0.0.1:9100/status")
        );
        w.status_url = Some("http://eulmore.example/status".into());
        assert_eq!(status(&w, &i), None, "plain http to another machine");
        w.status_url = Some("https://eulmore.example/status".into());
        assert_eq!(status(&w, &inst(ClientKind::Retail)), None);
    }

    #[test]
    fn the_plugins_the_launcher_installed_are_offered_to_the_dereth_client_and_never_retail() {
        let (w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        let mut r = req(&w, &i);
        r.plugins = vec![
            PathBuf::from("/p/a/current.zip"),
            PathBuf::from("/p/b/current.zip"),
        ];
        let argv = plan(&r).unwrap().argv("x");
        // Offered, to be ticked in the client; never named to load.
        assert!(argv.ends_with(&[
            "--offer-plugins".into(),
            "/p/a/current.zip".into(),
            "--offer-plugins".into(),
            "/p/b/current.zip".into()
        ]));
        assert!(!argv.contains(&"--plugins".into()));
        let retail = inst(ClientKind::Retail);
        let mut r = req(&w, &retail);
        r.plugins = vec![PathBuf::from("/p/a/current.zip")];
        assert!(!plan(&r)
            .unwrap()
            .argv("x")
            .contains(&"--offer-plugins".into()));
    }

    #[test]
    fn the_dereth_client_gets_the_account_the_password_the_server_and_its_dat_set() {
        let (w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        let p = plan(&req(&w, &i)).unwrap();
        assert_eq!(
            p.argv("hunter2"),
            [
                "-a",
                "player",
                "-v",
                "hunter2",
                "-h",
                "eulmore.example",
                "-p",
                "19000",
                "--dat-dir",
                "/lib/eor",
                "--world-slug",
                "eulmore"
            ]
        );
        assert_eq!(p.working_dir, PathBuf::from("/games/ac"));
        let mut r = req(&w, &i);
        r.dat_dir = None;
        assert_eq!(plan(&r), Err(PlanError::NoDats));
    }

    #[test]
    fn what_the_client_is_told_about_the_world_is_the_tail_of_its_command_line() {
        let (mut w, i) = (world(Emulator::Gdle), inst(ClientKind::Dereth));
        assert!(describe(&w).args().is_empty(), "a world that says nothing");
        assert_eq!(describe(&w).set, crate::datset::SetKind::Modern);
        w.list_id = Some("394c58d0-885d-466b-b17f-d7e0b96fe3e2".into());
        crate::known::apply(&mut w);
        let d = describe(&w);
        assert_eq!(
            d.set,
            crate::datset::SetKind::Modern,
            "drawn from the later files"
        );
        assert_eq!(
            d.era_features.as_deref(),
            Some("10:0000dff7fefff700000ff801")
        );
        let words = d.args();
        assert_eq!(
            words[..4],
            ["--world-base", "modern", "--era", "infiltration"]
        );
        assert_eq!(
            words[6..],
            [
                "--logon-version",
                "1802",
                "--world-profile",
                "classicdereth"
            ]
        );
        let argv = plan(&req(&w, &i)).unwrap().argv("pw");
        assert_eq!(argv[argv.len() - words.len()..], words[..]);
    }

    #[test]
    fn the_dereth_client_is_told_the_era_the_world_plays() {
        let (mut w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        w.era = Some("infiltration".into());
        let argv = plan(&req(&w, &i)).unwrap().argv("pw");
        assert_eq!(argv[argv.len() - 2..], ["--era", "infiltration"]);
        // And the systems its status lists, as the whole set over the era's table: Infiltration's
        // `10:0000dff7fefff700000ff801` with trade off and aetheria on.
        w.era_features = Some("trade=false,aetheria=true".into());
        let argv = plan(&req(&w, &i)).unwrap().argv("pw");
        assert_eq!(
            argv[argv.len() - 4..],
            [
                "--era",
                "infiltration",
                "--era-features",
                "10:0002def7fefff700000ff801"
            ]
        );

        // And the Classic set, between the data folder and the era.
        let mut r = req(&w, &i);
        r.classic_dat_dir = Some(PathBuf::from("/lib/feb2005"));
        let argv = plan(&r).unwrap().argv("pw");
        assert_eq!(
            argv[9..],
            [
                "/lib/eor",
                "--classic-dat-dir",
                "/lib/feb2005",
                "--world-slug",
                "eulmore",
                "--era",
                "infiltration",
                "--era-features",
                "10:0002def7fefff700000ff801"
            ]
        );

        // A retail client has no such switches.
        let i = inst(ClientKind::Retail);
        let mut r = req(&w, &i);
        r.classic_dat_dir = Some(PathBuf::from("/lib/feb2005"));
        assert_eq!(
            plan(&r).unwrap().argv("pw"),
            ["-a", "player", "-v", "pw", "-h", "eulmore.example:19000"]
        );
        assert!(!plan(&req(&w, &i))
            .unwrap()
            .argv("pw")
            .contains(&"--era".to_owned()));
    }

    /// A world that names no era starts the Dereth client with nothing said of its era or systems,
    /// and the client plays the end of retail, with its systems, from the later files the world is
    /// drawn from.
    #[test]
    fn a_world_that_names_no_era_starts_the_dereth_client_on_the_end_of_retail() {
        use dereth_primitives::{ContainerEra, EraId};
        let (w, i) = (world(Emulator::Ace), inst(ClientKind::Dereth));
        let d = describe(&w);
        assert!(d.args().is_empty(), "{:?}", d.args());
        assert_eq!(d.set, crate::datset::SetKind::Modern);
        let argv = plan(&req(&w, &i)).unwrap().argv("pw");
        let cfg = dereth_client_runtime::config::Config::from_args_and_prefs_with(
            &argv,
            &dereth_client_runtime::config::Preferences::default(),
        )
        .unwrap();
        assert_eq!((cfg.era, cfg.world_base), (None, None));
        assert!(cfg.era_features.is_empty());
        // As the client's start-up reads it: the era of the files its world is drawn from.
        assert_eq!(
            dereth_client_contract::EraView::era_of_dats(ContainerEra::Modern),
            EraId::Eor
        );
    }

    /// The Dereth client is told the launcher's interface for every world and the world's name,
    /// which a change made in game is kept under; a retail client is told neither.
    #[test]
    fn the_dereth_client_is_told_the_default_interface_and_the_world_it_keeps_its_own_under() {
        use crate::interface::Interface;
        let (w, i) = (world(Emulator::Ace), inst(ClientKind::Dereth));
        let parse = |argv: &[String]| {
            dereth_client_runtime::config::Config::from_args_and_prefs_with(
                argv,
                &dereth_client_runtime::config::Preferences::default(),
            )
            .unwrap()
        };
        let cfg = parse(&plan(&req(&w, &i)).unwrap().argv("pw"));
        assert_eq!(
            (cfg.interface, cfg.world_slug.as_deref()),
            (None, Some("eulmore"))
        );
        for choice in crate::interface::OFFERED {
            let mut r = req(&w, &i);
            r.interface = Some(choice);
            let cfg = parse(&plan(&r).unwrap().argv("pw"));
            assert_eq!(cfg.interface, Some(choice));
            assert_eq!(cfg.world_slug.as_deref(), Some("eulmore"));
        }
        let retail = inst(ClientKind::Retail);
        let mut r = req(&w, &retail);
        r.interface = Some(Interface::Classic);
        let argv = plan(&r).unwrap().argv("pw");
        assert!(!argv.iter().any(|a| a.starts_with("--")), "{argv:?}");
    }

    /// The retail client may write into its data files only in a world's own copy of it.
    #[test]
    fn the_retail_client_opens_a_worlds_own_copy_to_write_into_it() {
        let (w, i) = (world(Emulator::Empyrean), inst(ClientKind::Retail));
        let mut r = req(&w, &i);
        assert!(!plan(&r).unwrap().argv("pw").contains(&"-rodat".to_owned()));
        r.writable = true;
        assert_eq!(plan(&r).unwrap().argv("pw")[..2], ["-rodat", "off"]);
        let dereth = inst(ClientKind::Dereth);
        r.install = &dereth;
        assert!(!plan(&r).unwrap().argv("pw").contains(&"-rodat".to_owned()));
    }

    /// A world's status document, read as the launcher reads it, reaches the Dereth client's era
    /// view through the command line: the era, and every system the document lists over that
    /// era's table.
    #[test]
    fn the_era_and_systems_a_status_announces_reach_the_dereth_clients_era_view() {
        use dereth_primitives::{EraFeatures, EraId};
        // An Infiltration world whose configuration turns aetheria on and trade off.
        let world_has = EraFeatures {
            aetheria: true,
            trade: false,
            ..EraId::Infiltration.features()
        };
        let listed: Vec<String> = world_has
            .iter()
            .map(|(name, on)| format!("\"{name}\":{on}"))
            .collect();
        let doc = format!(
            "{{\"world_open\":true,\"era\":\"infiltration\",\"features\":{{{}}}}}",
            listed.join(",")
        );
        let live = crate::status::parse_world_document(doc.as_bytes()).unwrap();
        let (mut w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        // As the launcher's world list takes them from the live status.
        w.era.clone_from(&live.era);
        w.era_features.clone_from(&live.era_features);
        let argv = plan(&req(&w, &i)).unwrap().argv("pw");
        let cfg = dereth_client_runtime::config::Config::from_args_and_prefs_with(
            &argv,
            &dereth_client_runtime::config::Preferences::default(),
        )
        .unwrap();
        // As the client's start-up hands them to its era view.
        let view = dereth_client_contract::EraView {
            era: cfg.era.expect("an announced era"),
            era_announced: true,
            announced_features: cfg.era_features,
            ..Default::default()
        };
        assert_eq!(view.era, EraId::Infiltration);
        assert_eq!(view.features(), world_has);
        assert_ne!(view.features(), EraId::Infiltration.features());
    }

    /// The heritages a world's status lists reach the Dereth client's creation through the
    /// command line, over its era's; a status that lists none leaves creation to the era's.
    #[test]
    fn the_heritages_a_status_lists_reach_the_dereth_clients_creation() {
        let creation = |doc: &str| {
            let live = crate::status::parse_world_document(doc.as_bytes()).unwrap();
            let (mut w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
            w.era.clone_from(&live.era);
            w.heritages.clone_from(&live.heritages);
            let argv = plan(&req(&w, &i)).unwrap().argv("pw");
            let cfg = dereth_client_runtime::config::Config::from_args_and_prefs_with(
                &argv,
                &dereth_client_runtime::config::Preferences::default(),
            )
            .unwrap();
            let view = dereth_client_contract::EraView {
                era: cfg.era.unwrap_or_default(),
                era_announced: cfg.era.is_some(),
                announced_heritages: cfg.heritages.clone(),
                ..Default::default()
            };
            (argv, view.creation_heritages())
        };
        // A New Dereth world whose rules allow a heritage its era doesn't.
        let (argv, offered) =
            creation(r#"{"world_open":true,"era":"newdereth","heritages":[1,2,3,4,6,9]}"#);
        assert!(
            argv.windows(2).any(|a| a == ["--heritages", "1,2,3,4,6,9"]),
            "{argv:?}"
        );
        assert_eq!(offered, Some(vec![1, 2, 3, 4, 6, 9]));
        // One that lists nothing: its era's.
        let (argv, offered) = creation(r#"{"world_open":true,"era":"newdereth"}"#);
        assert!(!argv.iter().any(|a| a == "--heritages"), "{argv:?}");
        assert_eq!(offered, Some(vec![1, 2, 3, 4, 9]));
        // An empty or broken list is no list.
        for list in ["[]", "[1,\"x\"]", "[0]"] {
            let doc = format!(r#"{{"world_open":true,"era":"infiltration","heritages":{list}}}"#);
            assert_eq!(creation(&doc).1, Some(vec![1, 2, 3]), "{list}");
        }
    }

    /// Each known world's whole command line for the Dereth client, as the community list and the
    /// launcher's table make the world.
    #[test]
    fn each_known_world_starts_the_dereth_client_with_its_base_era_systems_logon_and_profile() {
        let list = |id: &str, name: &str, emu: &str, host: &str, port: u16| {
            format!(
                "<ServerItem><id>{id}</id><name>{name}</name><emu>{emu}</emu>\
                 <server_host>{host}</server_host><server_port>{port}</server_port></ServerItem>"
            )
        };
        let xml = format!(
            "<ArrayOfServerItem>{}{}{}{}</ArrayOfServerItem>",
            list(
                "4db379b0-587a-4775-9b7f-879e0f15ba4b",
                "Dekarutide",
                "ACE",
                "dekaru.ac",
                9000
            ),
            list(
                "3f1f41ec-c7fd-4ed9-b47d-25b0d94219c1",
                "Unfamiliar Shores",
                "ACE",
                "74.50.118.178",
                9000
            ),
            list(
                "394C58D0-885D-466B-B17F-D7E0B96FE3E2",
                "Seedsow",
                "GDL",
                "serafino.ddns.net",
                9060
            ),
            list(
                "EEA962C0-CF9F-481E-9736-0EB058ACC1D8",
                "Snowreap",
                "GDL",
                "serafino.ddns.net",
                9070
            ),
        );
        use dereth_primitives::EraFeatures;
        let worlds = crate::serverlist::parse_servers_xml(xml.as_bytes()).unwrap();
        let i = inst(ClientKind::Dereth);
        let customdm_bits = EraFeatureBits::of(EraFeatures {
            cloaks: true,
            trinkets: true,
            ..EraFeatures::INFILTRATION
        })
        .to_string();
        let infiltration_bits = EraFeatureBits::of(EraFeatures::INFILTRATION).to_string();
        let ace: &[&str] = &["-a", "player", "-v", "pw"];
        let gdle: &[&str] = &["-a", "player:pw"];
        let expect = [
            (
                ace,
                "dekaru.ac",
                "9000",
                &customdm_bits,
                "c118",
                "classicace-customdm",
            ),
            (
                ace,
                "74.50.118.178",
                "9000",
                &customdm_bits,
                "c118",
                "classicace-customdm",
            ),
            (
                gdle,
                "serafino.ddns.net",
                "9060",
                &infiltration_bits,
                "1802",
                "classicdereth",
            ),
            (
                gdle,
                "serafino.ddns.net",
                "9070",
                &infiltration_bits,
                "1802",
                "classicdereth",
            ),
        ];
        for (w, (credentials, host, port, bits, logon, profile)) in worlds.iter().zip(expect) {
            let mut r = req(w, &i);
            r.dat_dir = Some(PathBuf::from("/lib/world"));
            let argv = plan(&r).unwrap().argv("pw");
            let (given, rest) = argv.split_at(credentials.len());
            assert_eq!(given, credentials, "{}", w.name);
            assert_eq!(
                rest,
                [
                    "-h",
                    host,
                    "-p",
                    port,
                    "--dat-dir",
                    "/lib/world",
                    "--world-slug",
                    w.slug.as_str(),
                    "--world-base",
                    "modern",
                    "--era",
                    "infiltration",
                    "--era-features",
                    bits.as_str(),
                    "--logon-version",
                    logon,
                    "--world-profile",
                    profile,
                ],
                "{}",
                w.name
            );
        }
        // And the client reads that command line back as the world's: its logon and its rules.
        let argv = plan(&req(&worlds[0], &i)).unwrap().argv("pw");
        let cfg = dereth_client_runtime::config::Config::from_args_and_prefs_with(
            &argv,
            &dereth_client_runtime::config::Preferences::default(),
        )
        .unwrap();
        assert_eq!(cfg.logon_version, "c118");
        assert_eq!(cfg.world_rules.burden_strength_bonus, 40);
        assert_eq!(
            cfg.world_base,
            Some(dereth_primitives::ContainerEra::Modern)
        );
        assert_eq!(cfg.era, Some(EraId::Infiltration));
    }

    /// Two launches through relays on different ports keep the world's files in one folder, the
    /// world's server's, while each client connects to its own relay; a world reached directly
    /// keeps them under the address it connects to.
    #[test]
    fn a_world_played_through_a_relay_keeps_one_overlay_folder_whatever_the_relays_port() {
        use dereth_client_runtime::world_overlay;
        let i = inst(ClientKind::Dereth);
        let client = |w: &World| {
            dereth_client_runtime::config::Config::from_args_and_prefs_with(
                &plan(&req(w, &i)).unwrap().argv("pw"),
                &dereth_client_runtime::config::Preferences::default(),
            )
            .unwrap()
        };
        let relayed = crate::relayed::RELAYED_WORLDS[0].to_world();
        let first = client(&crate::relayed::on_relay(relayed.clone(), 9400));
        let second = client(&crate::relayed::on_relay(relayed, 9402));
        assert_eq!(
            [
                (first.host.as_str(), first.port),
                (second.host.as_str(), second.port)
            ],
            [("127.0.0.1", 9400), ("127.0.0.1", 9402)],
            "each connects to its relay"
        );
        assert_eq!(
            world_overlay::server_folder_name(&first),
            "ac1999.cobradragon.com-9110"
        );
        assert_eq!(
            world_overlay::server_folder_name(&second),
            world_overlay::server_folder_name(&first)
        );
        assert_eq!(
            world_overlay::address_folder(&second),
            world_overlay::address_folder(&first)
        );

        let direct = client(&world(Emulator::Ace));
        assert_eq!(direct.overlay_address, None);
        assert_eq!(
            world_overlay::server_folder_name(&direct),
            "eulmore.example-19000"
        );
        let retail = inst(ClientKind::Retail);
        let relayed = crate::relayed::on_relay(crate::relayed::RELAYED_WORLDS[0].to_world(), 9400);
        let argv = plan(&req(&relayed, &retail)).unwrap().argv("pw");
        assert!(!argv.iter().any(|a| a.starts_with("--")), "{argv:?}");
    }

    #[test]
    fn retail_on_ace_and_empyrean_uses_the_host_port_form_and_its_own_folder() {
        for emu in [Emulator::Ace, Emulator::Empyrean, Emulator::Unknown] {
            let (w, i) = (world(emu), inst(ClientKind::Retail));
            let p = plan(&req(&w, &i)).unwrap();
            assert_eq!(
                p.argv("pw"),
                ["-a", "player", "-v", "pw", "-h", "eulmore.example:19000"],
                "{emu:?}"
            );
            assert_eq!(p.exe, PathBuf::from("/games/ac/acclient.exe"));
            assert_eq!(p.working_dir, PathBuf::from("/games/ac"));
        }
    }

    #[test]
    fn retail_on_gdle_uses_its_own_form() {
        let (w, i) = (world(Emulator::Gdle), inst(ClientKind::Retail));
        let p = plan(&req(&w, &i)).unwrap();
        assert_eq!(
            p.argv("pw"),
            ["-h", "eulmore.example", "-p", "19000", "-a", "player:pw"]
        );
    }

    /// The Dereth client gets GDLE's form on a GDLE world it reaches directly, and logs in with
    /// the account alone; through the relay it keeps the password switch.
    #[test]
    fn the_dereth_client_on_gdle_gets_the_account_and_password_as_one_unless_relayed() {
        let i = inst(ClientKind::Dereth);
        let client = |argv: &[String]| {
            dereth_client_runtime::config::Config::from_args_and_prefs_with(
                argv,
                &dereth_client_runtime::config::Preferences::default(),
            )
            .unwrap()
        };
        let p = plan(&req(&world(Emulator::Gdle), &i)).unwrap();
        let argv = p.argv("Pw");
        assert_eq!(argv[..4], ["-a", "player:Pw", "-h", "eulmore.example"]);
        assert!(
            p.redacted().contains("-a player:*** -h"),
            "{}",
            p.redacted()
        );
        let cfg = client(&argv);
        assert_eq!(
            (cfg.account.as_str(), cfg.vg_password.as_str()),
            ("player:pw", "")
        );
        assert_eq!(cfg.account_name(), "player");

        let relayed = crate::relayed::on_relay(crate::relayed::RELAYED_WORLDS[0].to_world(), 9400);
        assert_eq!(relayed.emulator, Emulator::Gdle);
        let argv = plan(&req(&relayed, &i)).unwrap().argv("Pw");
        assert_eq!(argv[..4], ["-a", "player", "-v", "Pw"]);
    }

    #[test]
    fn the_redacted_form_never_carries_the_password() {
        let (w, i) = (world(Emulator::Gdle), inst(ClientKind::Retail));
        assert!(plan(&req(&w, &i))
            .unwrap()
            .redacted()
            .ends_with("-a player:***"));
        let (w, i) = (world(Emulator::Empyrean), inst(ClientKind::Dereth));
        let shown = plan(&req(&w, &i)).unwrap().redacted();
        assert!(
            shown.contains("-v ***") && !shown.contains("hunter2"),
            "{shown}"
        );
    }

    #[test]
    fn operator_arguments_come_first_and_a_world_with_no_address_is_refused() {
        let (w, i) = (world(Emulator::Ace), inst(ClientKind::Retail));
        let extra = ["-usemem".to_owned()];
        let mut r = req(&w, &i);
        r.extra_args = &extra;
        assert_eq!(plan(&r).unwrap().argv("p")[0], "-usemem");

        let mut w = world(Emulator::Ace);
        w.endpoint = None;
        assert_eq!(plan(&req(&w, &i)), Err(PlanError::NoEndpoint));
    }

    #[test]
    fn paths_with_spaces_are_quoted_in_the_shown_form() {
        let (w, mut i) = (world(Emulator::Ace), inst(ClientKind::Retail));
        i.path = PathBuf::from("/Turbine/Asheron's Call");
        let shown = plan(&req(&w, &i)).unwrap().redacted();
        assert!(
            shown.starts_with("\"/Turbine/Asheron's Call") && shown.contains("acclient.exe\" "),
            "{shown}"
        );
    }
}
