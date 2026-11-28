//! What the Dereth launcher knows, with no window, no renderer and no operating system in it.
//!
//! **Depends on** the transport crate (`dereth-transport`), for the server-tracker login that asks
//! a server whether it is up, the primitives crate (`dereth-primitives`), for the client's era
//! table, the data-file crate (`dereth-dat`), for a dat's identity and iterations in either
//! layout, the pack crate (`dereth-pack`), for a world repository's land by format and recipe, the client's contract (`dereth-client-contract`), for the client's preferences file
//! and the interface it names, the client's input crate (`dereth-input`), for a pad's state as
//! the client reads it, the plugin packages crate (`dereth-plugin-package`), for the plugins it
//! installs and the lists of the sources it installs them from, the art pack source list
//! (`dereth-art-catalog`) and the asset formats (`dereth-assets`), for the art packs it installs
//! and the packed file each is, and the plugin interface
//! (`dereth-plugin-api`), for the client's plugin API version and plugins' versions, the
//! plugin template (`dereth-plugin-template`), for which folders of a plugin repository hold its
//! plugins, and Asheron's Call 2's friends stream (`auberean-friends`), for the greeting that asks
//! a world whether it serves its friends service and for the friends ticket, and the community
//! archive's fetching crate (`dereth-datfetch`), for the data sets the Library downloads, and the
//! place package builder (`dereth-places`, over `dereth-world-places`), for the portals and places
//! of a world's era. **Used by** the launcher's window, the Tauri app in `launcher` (a
//! workspace of its own), and the web client's front page (`dereth-web-front`).
//!
//! **Must never** reach for a window, a web view, a GPU or the network, or name a platform API:
//! it reads and writes files (a dat, an executable, its own state and folders), because a launcher
//! on any platform must, and nothing else.
//!
//! The launcher's job is to get a player from "a folder of files, or nothing at all" to "in the
//! world I chose, with the right client and the right dats", and to catch every mismatch it can
//! **before** the client connects. This crate is that job, as data and pure functions:
//!
//! | module | what it knows |
//! |---|---|
//! | [`world`] | a registry entry, read tolerantly: which clients a world accepts, which dats it expects |
//! | [`serverlist`] | the community's world list, and its day-old copy |
//! | [`listing`] | the world list a launcher shows, read and kept alike in every launcher |
//! | [`hubstatus`] | whether each world is up and how many are on, as the hub has it from the world's heartbeat |
//! | [`direct`] | how a browser reaches a world itself, and the rule for the addresses a launcher connects to |
//! | [`known`] | the worlds that run a client of their own, by list id: logon, files, rules |
//! | [`worlds`] | the worlds a launcher shows, each with what it said of itself and what the player chose |
//! | [`eras`] | the eras and systems a world can play, as the launcher names them; a world that does not say plays the end of retail |
//! | [`dat`] | a dat's iteration number, read straight off disk in a few small reads |
//! | [`datset`] | a Modern set (the four later dats, identified by iterations) or a Classic one (`portal.dat` and `cell.dat`) |
//! | [`install`] | which client build a folder holds, by the executable's hash and a manifest |
//! | [`library`] | the one retail client, and the dat sets, as the player adds them |
//! | [`choices`] | which clients and dat sets a world may be played with |
//! | [`mod@check`] | the pre-launch check: what the world would refuse, and the fix for each |
//! | [`launch`] | the command line per client and server, a form of it that is safe to log, and what the client is told about the world |
//! | [`copy`] | a private dat set, copied from the shared one |
//! | [`discord`] | what Discord shows while a game the launcher started is running, and the frames that say it to the Discord app |
//! | [`downloads`] | the data sets the Library downloads from the community's archive, and the last check of one |
//! | [`state`] | `launcher-state.json`: the retail client, sets, accounts, favourites, per-world choices |
//! | [`folders`] | where the state and the private sets live on each system, and the one-time move there |
//! | [`interface`] | the interface every world starts in until the player changes it there in game, asked for once |
//! | [`pad`] | a pad on the launcher's page: what each button does there, and which control a move reaches |
//! | [`releases`] | which of the repository's GitHub releases the launcher updates from, on its channel, never to an older launcher |
//! | [`defaults`] | what a package tells its launcher: the realm a first run opens in, and the channel it updates from |
//! | [`components`] | the servers, the world builders and the game client a package does not carry, fetched when asked: which release, which file, and its checksum |
//! | [`auberean`] | Auberean's realm: the player's Asheron's Call 2 install and its check, and the command lines of a world on this computer and of the client |
//! | [`swap`] | putting a downloaded release in place of the running one, where no installer does |
//! | [`desktop`] | the Linux desktop entries that give the launcher's window and the client's their icons |
//! | [`vault`] | the seam to the operating system's secret store; passwords live nowhere else, but for those earlier launchers made up for Asheron's Call 2 accounts in a file of their own when there was no store |
//! | [`registry`] | the signed snapshot, and which source is trusted for which fields |
//! | [`status`] | Empyrean's public status document |
//! | [`probe`] | whether any server is up, asked with the server-tracker login |
//! | [`local`] | the worlds already running on this computer, recognized from their processes, and where each keeps its configuration, data and logs, and an Empyrean world's admin channel |
//! | [`outside`] | asking the Dereth Network's hub to try a hosted world from outside, and its answer |
//! | [`plugins`] | the plugins it installs for the Dereth client: the sources it reads them from, what each lists, installing and updating them |
//! | [`art`] | the art packs it installs for the Dereth client: their sources, installing and updating them, and the order they are drawn in |
//! | [`ac2_look`] | the AC2 look, an art pack it builds from the player's own Asheron's Call 2 files: its parts, where it is kept, and when it is built again |
//! | [`newdereth`] | the New Dereth data set, built from the player's own Asheron's Call 2 files: how it is asked for, where it is kept, and when it is built again |
//! | [`join`] | a join link (`dereth://join?...`, or the site's page for it): a world to add, and the scheme's registration |
//!
//! The launcher's window is one front end over this. The web client's front page is another: it
//! builds for `wasm32-unknown-unknown` and reaches files only where a caller hands it a path, so a
//! page uses the same list, table, matching and command words through its own storage.

#![forbid(unsafe_code)]

pub mod ac2_look;
pub mod art;
pub mod auberean;
pub mod built_in;
pub mod check;
pub mod choices;
pub mod components;
pub mod copy;
pub mod dat;
pub mod datset;
pub mod defaults;
pub mod desktop;
pub mod direct;
pub mod discord;
pub mod downloads;
pub mod eras;
pub mod folders;
pub mod hubstatus;
pub mod install;
pub mod interface;
pub mod join;
pub mod known;
pub mod launch;
pub mod library;
pub mod listing;
pub mod local;
pub mod newdereth;
pub mod outside;
pub mod pad;
pub mod places;
pub mod plugins;
pub mod probe;
pub mod registry;
pub mod relayed;
pub mod releases;
pub mod serverlist;
pub mod state;
pub mod status;
pub mod swap;
pub mod vault;
pub mod world;
pub mod worlds;

#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub mod testing;

pub use check::{check, CheckId, CheckInput, Finding, Fix, Report, RunningClient, Verdict};
pub use datset::{DatOrigin, DatRole, DatSet, Iterations, SetKind};
pub use install::{ClientKind, Installation};
pub use launch::{plan, LaunchPlan, LaunchRequest};
pub use state::{Account, Favourite, LauncherState, WorldPrefs};
pub use vault::Vault;
pub use world::{Emulator, World, WorldState};
