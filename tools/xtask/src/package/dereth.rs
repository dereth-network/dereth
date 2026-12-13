//! `cargo xtask package dereth`: Dereth's release files (the launcher, with the client inside it),
//! built the same way on a contributor's machine and in the release workflow.
//!
//! ```text
//! cargo xtask package dereth --launcher <dir> [--target <triple>]... [--out <dir>] [--allow-dirty] [--moltenvk <dir>]
//! cargo xtask package dereth --build-only [--target <triple>]... [--allow-dirty]
//! cargo xtask package dereth --gather <dir>
//! ```
//!
//! `--build-only` builds the client, the tool, the art tool and the relay for each target as packaging builds
//! them, and nothing else: a release job runs it while the launcher's release is still being made,
//! so the packaging after it finds them built.
//!
//! For each target (the host's own by default; each builds on its own operating system) it builds
//! the client with cargo and puts it in the launcher's release file for the launcher version in
//! the tree, from the folder `--launcher` names ([`super::launcher::take`]); nothing else is taken
//! in its place. It writes into `<target dir>/package/dereth-<version>/` (or `--out`):
//!
//! | system | the release file |
//! |---|---|
//! | Windows | `dereth-<v>-windows-x86_64.zip`: `dereth.exe`, `dereth-client.exe`, `dereth-plugin.exe`, `dereth-art.exe`, `empyrean-relay.exe` and the notices, under `dereth-<v>/` |
//! | macOS | `Dereth-<v>-macos-<arch>.app.tar.gz`: `Dereth.app`, the client, the tool, the art tool and the relay in `Contents/MacOS`, MoltenVK in `Contents/Frameworks` |
//! | Linux | `Dereth-<v>-linux-x86_64.AppImage`, the client, the tool, the art tool and the relay inside it |
//!
//! The plugin author's tool, `dereth-plugin`, comes inside each one beside the client
//! ([`tool_in_release`]), so a player who installed Dereth has it. Beside the release file it is
//! also a file of its own for the same platform ([`tool_file_name`]):
//! `dereth-plugin-<v>-<platform>.zip` on Windows, `.tar.gz` on macOS and Linux, `dereth-plugin` and
//! its notices under `dereth-plugin-<v>/`. A plugin repository's workflows download that one from
//! the release its pin names and check it against `SHA256SUMS`.
//!
//! The art tool, `dereth-art`, comes inside each one beside the client too ([`art_in_release`]):
//! the launcher runs it to build the AC2 look from the player's own Asheron's Call 2 files.
//!
//! The relay, `empyrean-relay`, comes inside each one beside the client too ([`relay_in_release`]):
//! the launcher starts it to play a world that speaks another wire format. It is Empyrean's program,
//! at Empyrean's version, under Empyrean's license and not Dereth's, and nothing of Dereth links it:
//! it stays a program of its own, with its own license and notice beside it ([`RELAY_NOTICES`]).
//!
//! With an update-signing key in the environment ([`sign`]) the launcher's file is signed, and
//! the signature goes into its platform's piece of `latest.json`, `latest-<platform>.json`: the
//! updater reads the signature there, so no separate signature file is written. Each target's
//! lines of `MANIFEST.txt` go in `<file>.manifest`. Then the index is written over the folder:
//! `MANIFEST.txt`, `release.json`, `latest.json` (only when every launcher file is signed) and
//! `SHA256SUMS`. `--gather <dir>` builds nothing: it checks the
//! files already in `<dir>` (every runner's, in the release workflow) and writes the index over
//! them.
//!
//! **Plugins:** a release carries none. A player installs Dereth's plugins from its plugin source
//! ([`super::plugins`]), as anyone's, through the launcher.
//!
//! **The dat guard.** Only named files are copied, and the deny scan runs over what was staged and
//! again over each written archive: a file that is not on the package's list, a game data file or
//! anything named like one, a link, or a file over the cap fails the package. An AppImage is one
//! file whose inside only the launcher's own build fills; its binaries are checked as built.
//! A file that names one of this machine's folders (the checkout, the target folder, the home
//! folder or cargo's) fails it too: the builds rename those folders, and the launcher's
//! configuration names its files relative to the app's folder ([`bundle_config`]).
//!
//! **macOS** needs MoltenVK's macOS release unpacked (`--moltenvk <dir>` or `DERETH_MOLTENVK_DIR`):
//! its `libMoltenVK.dylib` goes into the bundle, and its licence into the notices. The bundle is
//! signed ad hoc unless an Apple identity is given ([`mac_signing`]).

use std::path::{Path, PathBuf};
use std::process::Command;

use super::archive::{self, Member};
use super::guard::{self, Entry, Kind};
use super::headers;
use super::notice;
use super::sign::{self, Signer};
use super::targets::{self, Os, Target};
use super::version::{self, Product};
use super::{build_facts, read, sha256_hex, write, BuildFacts};
use crate::util::{target_dir, workspace_root};

/// The licences of everything `manifest`'s package is built from for `target`, as cargo-about's
/// page, written as `<name>.html` in `dir`.
pub(super) fn licence_page(
    ws: &Path,
    manifest: &str,
    target: Target,
    dir: &Path,
    name: &str,
) -> Result<String, String> {
    about_page(
        ws,
        (ABOUT_CONFIG, ABOUT_TEMPLATE),
        manifest,
        target,
        dir,
        name,
    )
}

/// [`licence_page`], with cargo-about's configuration and template named as `about`.
pub(super) fn about_page(
    ws: &Path,
    about: (&str, &str),
    manifest: &str,
    target: Target,
    dir: &Path,
    name: &str,
) -> Result<String, String> {
    let (config, template) = about;
    let out = dir.join(format!("{name}.html"));
    let out_arg = out.display().to_string();
    run_in(
        ws,
        "cargo",
        &[
            "about",
            "generate",
            "--locked",
            "--fail",
            "-m",
            manifest,
            "-c",
            config,
            "--target",
            target.triple,
            "-o",
            &out_arg,
            template,
        ],
        &[],
        &[],
    )?;
    Ok(String::from_utf8_lossy(&read(&out)?).into_owned())
}

/// The launcher's Tauri app, a workspace of its own.
pub const LAUNCHER_DIR: &str = "launcher";

/// cargo-about's configuration and template for Dereth.
const ABOUT_CONFIG: &str = "dereth/about.toml";
const ABOUT_TEMPLATE: &str = "dereth/about.hbs";

/// The typefaces the package carries: (typeface, what carries it and for what, its licence).
pub const FONTS: &[(&str, &str, &str)] = &[
    (
        "Cinzel",
        "The launcher's page is set in Cinzel, which the launcher carries",
        "launcher/assets/fonts/OFL-Cinzel.txt",
    ),
    (
        "EB Garamond",
        "The launcher's page is set in EB Garamond, which the launcher carries",
        "launcher/assets/fonts/OFL-EBGaramond.txt",
    ),
    (
        "Liberation",
        "The classic interface's text is drawn in the Liberation fonts (Liberation Serif, Mono and\n\
         Sans, version 2.1.5), which the client carries",
        "dereth/client/crates/classic-fonts/fonts/OFL.txt",
    ),
];

/// The notices every package carries beside its programs.
pub const NOTICES: &[&str] = &["LICENSE", "NOTICE.txt", "THIRD-PARTY-LICENSES.html"];

/// No single file of a Dereth package is larger than this: the AppImage carries the web view's
/// libraries. The smallest retail data file is hundreds of megabytes more.
pub const FILE_CAP: u64 = 320 << 20;

/// Where MoltenVK's unpacked macOS release is, when `--moltenvk` does not say.
pub const MOLTENVK_ENV: &str = "DERETH_MOLTENVK_DIR";

/// The public repository the release files are downloaded from, when the default is not it.
pub const SOURCE_URL_ENV: &str = "DERETH_BUILD_SOURCE_URL";

/// The macOS bundle's name.
pub const LAUNCHER_APP: &str = "Dereth.app";

/// The plugin author's tool, released beside the launcher for each platform.
pub const TOOL: &str = "dereth-plugin";

/// The tool's crate, by its manifest.
const TOOL_MANIFEST: &str = "tools/plugin/Cargo.toml";

/// The art tool the launcher runs to build the AC2 look, by its package and program.
pub const ART: &str = "dereth-art";

/// The art tool's crate, by its manifest.
const ART_MANIFEST: &str = "tools/art/Cargo.toml";

/// Where the art tool is in the release file for `target`, beside the client: below the archive's
/// folder on Windows and macOS, among the AppImage's programs on Linux.
pub fn art_in_release(target: Target) -> String {
    match target.os {
        Os::Windows => format!("{ART}{}", target.exe_suffix()),
        Os::Mac => format!("Contents/MacOS/{ART}"),
        Os::Linux => ART.to_owned(),
    }
}

/// The relay the launcher starts for a world of another wire format, by its package and program.
pub const RELAY: &str = "empyrean-relay";

/// The relay's crate, by its manifest.
const RELAY_MANIFEST: &str = "empyrean/relay/Cargo.toml";

/// cargo-about's configuration and template for the relay: Empyrean's, as its own package has.
const RELAY_ABOUT: (&str, &str) = ("empyrean/about.toml", "empyrean/about.hbs");

/// The relay's license and notice in a package, under names of their own: `LICENSE` and
/// `NOTICE.txt` are Dereth's.
pub const RELAY_NOTICES: &[&str] = &["LICENSE-empyrean-relay", "NOTICE-empyrean-relay.txt"];

/// The license the relay's own package carries, by its place in the tree.
const RELAY_LICENSE: &str = "empyrean/LICENSE";

/// Where the relay is in the release file for `target`, beside the client: below the archive's
/// folder on Windows and macOS, among the AppImage's programs on Linux.
pub fn relay_in_release(target: Target) -> String {
    match target.os {
        Os::Windows => format!("{RELAY}{}", target.exe_suffix()),
        Os::Mac => format!("Contents/MacOS/{RELAY}"),
        Os::Linux => RELAY.to_owned(),
    }
}

/// The plugin author's tool's release file for `target`: a zip on Windows, a tarball elsewhere.
pub fn tool_file_name(target: Target, version: &str) -> String {
    let ext = if target.os == Os::Windows {
        "zip"
    } else {
        "tar.gz"
    };
    format!("{TOOL}-{version}-{}.{ext}", target.platform_name())
}

/// The one top-level folder of the tool's archive.
pub fn tool_root(version: &str) -> String {
    format!("{TOOL}-{version}")
}

/// Where the tool is in the release file for `target`, beside the client: below the archive's
/// folder on Windows and macOS, among the AppImage's programs on Linux.
pub fn tool_in_release(target: Target) -> String {
    match target.os {
        Os::Windows => format!("{TOOL}{}", target.exe_suffix()),
        Os::Mac => format!("Contents/MacOS/{TOOL}"),
        Os::Linux => TOOL.to_owned(),
    }
}

/// The files the tool's archive holds below its folder: the program and the notices.
pub fn tool_contents(target: Target) -> Vec<String> {
    let mut out = vec![format!("{TOOL}{}", target.exe_suffix())];
    out.extend(NOTICES.iter().map(|n| (*n).to_owned()));
    out.sort();
    out
}

/// The release file for `target`: the launcher, with the client inside it.
pub fn release_file_name(target: Target, version: &str) -> String {
    let p = target.platform_name();
    match target.os {
        Os::Windows => format!("dereth-{version}-{p}.zip"),
        Os::Mac => format!("Dereth-{version}-{p}.app.tar.gz"),
        Os::Linux => format!("Dereth-{version}-{p}.AppImage"),
    }
}

/// The one top-level folder of the release file's archive; `None` for the AppImage, which is no
/// archive.
pub fn archive_root(target: Target, version: &str) -> Option<String> {
    match target.os {
        Os::Windows => Some(format!("dereth-{version}")),
        Os::Mac => Some(LAUNCHER_APP.to_owned()),
        Os::Linux => None,
    }
}

/// The files the release file's archive holds below its top-level folder: those it must hold, and
/// those it may (what the bundler writes on some machines and not others). Empty for the AppImage.
/// The launcher's macOS bundle configuration, which names the icon the bundler copies into the
/// bundle.
const LAUNCHER_MACOS_CONFIG: &str = include_str!("../../../../launcher/tauri.macos.conf.json");

/// The `.icns` icon in the launcher's macOS bundle, by the name the bundler gives it there: the
/// file name of the one the launcher's configuration lists, so renaming the icon never leaves the
/// deny scan refusing it.
pub fn launcher_icns() -> String {
    let config: serde_json::Value = serde_json::from_str(LAUNCHER_MACOS_CONFIG).unwrap_or_default();
    config["bundle"]["icon"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .find(|path| path.ends_with(".icns"))
        .and_then(|path| path.rsplit('/').next())
        .unwrap_or("icon.icns")
        .to_owned()
}

/// What the launcher's macOS bundle holds of each game client's icon, which a client's own bundle
/// wears: below the bundle, as `tauri.macos.conf.json` lays them out.
pub fn client_icons() -> Vec<String> {
    let config: serde_json::Value = serde_json::from_str(LAUNCHER_MACOS_CONFIG).unwrap_or_default();
    config["bundle"]["macOS"]["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("Resources/clients/"))
        .map(|name| format!("Contents/{name}"))
        .collect()
}

pub fn contents(target: Target) -> (Vec<String>, Vec<String>) {
    let exe = target.exe_suffix();
    let own = |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).to_owned()).collect() };
    let notices_in =
        |dir: &str| -> Vec<String> { NOTICES.iter().map(|n| format!("{dir}{n}")).collect() };
    let mut required = Vec::new();
    let mut optional = Vec::new();
    match target.os {
        Os::Linux => {}
        Os::Windows => {
            required.push(format!("dereth{exe}"));
            required.push(format!("dereth-client{exe}"));
            required.push(tool_in_release(target));
            required.push(art_in_release(target));
            required.push(relay_in_release(target));
            required.push(super::friends_dll::FILE.to_owned());
            required.push(super::retail_host_dll::FILE.to_owned());
            required.extend(notices_in(""));
            required.extend(own(RELAY_NOTICES));
            // NVIDIA's DLSS library and its license, where the package carries them.
            optional.extend(own(&[notice::DLSS_LIBRARY, notice::DLSS_LICENSE]));
        }
        Os::Mac => {
            required.extend(own(&[
                "Contents/Info.plist",
                "Contents/MacOS/dereth",
                "Contents/MacOS/dereth-client",
                "Contents/Frameworks/libMoltenVK.dylib",
            ]));
            required.push(format!("Contents/Resources/{}", super::friends_dll::FILE));
            required.push(tool_in_release(target));
            required.push(art_in_release(target));
            required.push(relay_in_release(target));
            required.extend(notices_in("Contents/Resources/"));
            required.extend(
                RELAY_NOTICES
                    .iter()
                    .map(|n| format!("Contents/Resources/{n}")),
            );
            optional.extend(own(&[
                "Contents/PkgInfo",
                "Contents/Resources/Assets.car",
                "Contents/_CodeSignature/CodeResources",
            ]));
            optional.push(format!("Contents/Resources/{}", launcher_icns()));
            optional.extend(client_icons());
        }
    }
    required.sort();
    optional.sort();
    (required, optional)
}

/// The windowed programs in the release file's archive, which the header checks read; the tool, a
/// console program, is checked as one ([`tool_in_release`]).
pub fn programs(target: Target) -> Vec<String> {
    let exe = target.exe_suffix();
    let dir = if target.os == Os::Mac {
        "Contents/MacOS/"
    } else {
        ""
    };
    vec![
        format!("{dir}dereth{exe}"),
        format!("{dir}dereth-client{exe}"),
    ]
}

/// The name of a target's piece of `latest.json`.
pub fn piece_name(target: Target) -> String {
    format!("latest-{}.json", target.updater_platform())
}

/// What a file of a Dereth release folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asset {
    /// The release file: the launcher, with the client inside it.
    Launcher(Target),
    /// The plugin author's tool for a platform.
    Tool(Target),
    /// One file's lines of `MANIFEST.txt`.
    ManifestPart,
    /// One platform's entry of `latest.json`.
    Piece(Target),
    /// A file the index writes, replaced on every run.
    Index,
}

/// The index files.
const INDEX_FILES: &[&str] = &["SHA256SUMS", "release.json", "MANIFEST.txt", "latest.json"];

/// Classify a file of the release folder, or refuse it: the folder holds this version's release
/// files, their manifest parts and `latest.json` pieces, and the index.
pub fn classify(name: &str, version: &str) -> Result<Asset, String> {
    if INDEX_FILES.contains(&name) {
        return Ok(Asset::Index);
    }
    for triple in targets::DERETH_TRIPLES {
        let t = targets::find(triple)?;
        if name == piece_name(t) {
            return Ok(Asset::Piece(t));
        }
        let file = release_file_name(t, version);
        if name == file {
            return Ok(Asset::Launcher(t));
        }
        if name == format!("{file}.manifest") {
            return Ok(Asset::ManifestPart);
        }
        let tool = tool_file_name(t, version);
        if name == tool {
            return Ok(Asset::Tool(t));
        }
        if name == format!("{tool}.manifest") {
            return Ok(Asset::ManifestPart);
        }
    }
    Err(format!(
        "`{name}` is not a file of the Dereth {version} release (a launcher file, the plugin \
         author's tool, either's .manifest, a latest-<platform>.json piece or the index)"
    ))
}

/// The options of one `package dereth` run.
#[derive(Debug, Default)]
struct Options {
    targets: Vec<String>,
    out: Option<PathBuf>,
    gather: Option<PathBuf>,
    allow_dirty: bool,
    moltenvk: Option<PathBuf>,
    launcher: Option<PathBuf>,
    build_only: bool,
}

pub const USAGE: &str = "usage: cargo xtask package dereth --launcher <dir> [--target <triple>]... [--out <dir>] [--allow-dirty] [--moltenvk <dir>]
       cargo xtask package dereth --build-only [--target <triple>]... [--allow-dirty]
       cargo xtask package dereth --gather <dir>";

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value\n{USAGE}"))
        };
        match a.as_str() {
            "--target" => o.targets.push(value()?),
            "--out" => o.out = Some(PathBuf::from(value()?)),
            "--gather" => o.gather = Some(PathBuf::from(value()?)),
            "--moltenvk" => o.moltenvk = Some(PathBuf::from(value()?)),
            "--launcher" => o.launcher = Some(PathBuf::from(value()?)),
            "--build-only" => o.build_only = true,
            "--allow-dirty" => o.allow_dirty = true,
            other => return Err(format!("unexpected argument `{other}`\n{USAGE}")),
        }
    }
    if o.build_only
        && (o.gather.is_some() || o.out.is_some() || o.moltenvk.is_some() || o.launcher.is_some())
    {
        return Err(format!(
            "--build-only packages nothing: it takes no --gather, --out, --moltenvk or --launcher\n{USAGE}"
        ));
    }
    if o.gather.is_some()
        && (!o.targets.is_empty()
            || o.out.is_some()
            || o.moltenvk.is_some()
            || o.launcher.is_some())
    {
        return Err(format!(
            "--gather builds nothing: it takes no --target, --out, --moltenvk or --launcher\n{USAGE}"
        ));
    }
    Ok(o)
}

/// `cargo xtask package dereth ...` (the arguments after `dereth`).
pub fn package(args: &[String]) -> i32 {
    let options = match parse_options(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let ws = workspace_root();
    let result = match &options.gather {
        Some(dir) => gather(&ws, dir, options.allow_dirty),
        None => {
            let triples = if options.targets.is_empty() {
                match super::host_triple() {
                    Ok(h) => vec![h],
                    Err(e) => {
                        eprintln!("package: {e}");
                        return 1;
                    }
                }
            } else {
                options.targets.clone()
            };
            if options.build_only {
                build_programs(&ws, &triples, options.allow_dirty)
            } else {
                build_packages(
                    &ws,
                    &triples,
                    options.out.as_deref(),
                    options.allow_dirty,
                    options.moltenvk.as_deref(),
                    options.launcher.as_deref(),
                )
            }
        }
    };
    match result {
        Ok(dir) => {
            println!(
                "\npackage: done; the release files are in {}",
                dir.display()
            );
            0
        }
        Err(e) => {
            eprintln!("\npackage: FAILED\n{e}");
            1
        }
    }
}

/// The build facts, with the repository the release files are downloaded from.
fn dereth_facts(ws: &Path, allow_dirty: bool) -> Result<BuildFacts, String> {
    let mut facts = build_facts(ws, allow_dirty)?;
    if let Ok(url) = std::env::var(SOURCE_URL_ENV) {
        if !url.trim().is_empty() {
            facts.source_url = url.trim().trim_end_matches('/').to_owned();
        }
    }
    Ok(facts)
}

/// MoltenVK's dylib and licence in its unpacked macOS release: `dir` is the release's top-level
/// `MoltenVK` folder, or the folder that holds it.
pub fn moltenvk_files(dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    for base in [dir.to_path_buf(), dir.join("MoltenVK")] {
        let dylib = base.join("MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib");
        let licence = base.join("LICENSE");
        if dylib.is_file() && licence.is_file() {
            return Ok((dylib, licence));
        }
    }
    Err(format!(
        "{} is not MoltenVK's unpacked macOS release (MoltenVK-macos.tar from \
         https://github.com/KhronosGroup/MoltenVK/releases): no \
         MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib and LICENSE in it",
        dir.display()
    ))
}

/// Whether `bytes` begin as a Mach-O library: 64-bit, or universal.
pub fn is_macho_library(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0xCF, 0xFA, 0xED, 0xFE] | [0xCA, 0xFE, 0xBA, 0xBE])
    )
}

pub(super) fn succeeds(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Build, check and write every target's files, then the index. The folder they are in. The
/// retail client's friends library is `friends_dll` when given, else built here
/// ([`super::friends_dll::find`]).
pub fn build_packages(
    ws: &Path,
    triples: &[String],
    out: Option<&Path>,
    allow_dirty: bool,
    moltenvk: Option<&Path>,
    launcher: Option<&Path>,
) -> Result<PathBuf, String> {
    let version = Product::Dereth.version(ws)?;
    version::parse_release_version(&version)?;
    let launcher_version = Product::Launcher.version(ws)?;
    version::parse_release_version(&launcher_version)?;
    // Everything a host lacks is said before anything is built.
    let host = super::host();
    let mut plans = Vec::new();
    let mut refusals = Vec::new();
    for triple in triples {
        match targets::find_dereth(triple).and_then(|t| targets::plan_dereth(t, &host).map(|()| t))
        {
            Ok(t) => plans.push(t),
            Err(e) => refusals.push(format!("  {triple}: {e}")),
        }
    }
    if !succeeds("cargo", &["about", "--version"]) {
        refusals.push(
            "  cargo-about is not installed, or does not run on this host; it writes THIRD-PARTY-LICENSES.html: \
             `cargo install --locked cargo-about --features cli`"
                .to_owned(),
        );
    }
    if launcher.is_none() {
        refusals.push(format!("  {}", no_launcher_given(&launcher_version)));
    }
    let appimagetool = if plans.iter().any(|t| t.os == Os::Linux) {
        match super::desktop::appimagetool() {
            Ok(t) => Some(t),
            Err(e) => {
                refusals.push(format!("  {e}"));
                None
            }
        }
    } else {
        None
    };
    let dlss = if plans.iter().any(|t| t.os == Os::Windows) {
        // A release, built where GitHub's runners build it, always carries the library.
        let release = std::env::var_os("GITHUB_ACTIONS").is_some_and(|v| v == "true");
        match dlss_files(std::env::var_os(DLSS_DIR_ENV).map(PathBuf::from), release) {
            Ok(d) => d,
            Err(e) => {
                refusals.push(format!("  {e}"));
                None
            }
        }
    } else {
        None
    };
    match &dlss {
        _ if !plans.iter().any(|t| t.os == Os::Windows) => {}
        Some((dll, _)) => println!("package: the Windows package carries {}", dll.display()),
        // Named but refused: the refusal says why.
        None if std::env::var_os(DLSS_DIR_ENV).is_some() => {}
        None => println!(
            "package: the Windows client is built with DLSS and carries no NVIDIA library ({DLSS_DIR_ENV} \
             is not set)"
        ),
    }
    let mut moltenvk_found = None;
    if plans.iter().any(|t| t.os == Os::Mac) {
        let dir = moltenvk
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(MOLTENVK_ENV).map(PathBuf::from));
        match dir {
            Some(d) => match moltenvk_files(&d) {
                Ok(files) => moltenvk_found = Some(files),
                Err(e) => refusals.push(format!("  {e}")),
            },
            None => refusals.push(format!(
                "  a macOS package carries MoltenVK: unpack MoltenVK-macos.tar from \
                 https://github.com/KhronosGroup/MoltenVK/releases and pass --moltenvk <dir> \
                 (or set {MOLTENVK_ENV})"
            )),
        }
    }
    if !refusals.is_empty() {
        return Err(format!(
            "this host cannot package what was asked:\n{}",
            refusals.join("\n")
        ));
    }
    let signer = Signer::from_env()?;
    match &signer {
        Some(_) => println!(
            "package: the launcher's update files are signed ({})",
            sign::KEY_VAR
        ),
        None => println!(
            "package: NOT SIGNED: {} is not set, so the launcher's files get no update signature \
             and no latest.json is written; a release needs the key",
            sign::KEY_VAR
        ),
    }
    let facts = dereth_facts(ws, allow_dirty)?;
    let base = target_dir().join("package");
    let out_dir = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| base.join(format!("dereth-{version}")));
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let launcher = launcher.ok_or_else(|| no_launcher_given(&launcher_version))?;
    for target in plans {
        println!(
            "\n=== dereth {version} (the launcher {launcher_version}) for {}",
            target.triple
        );
        let stage = launcher_stage(&base, target);
        fresh_dir(&stage)?;
        let taken =
            super::launcher::take(launcher, target, &launcher_version, &stage.join("launcher"))?;
        let job = Job {
            ws,
            target,
            facts: &facts,
            version: &version,
            launcher_version: &launcher_version,
            out_dir: &out_dir,
            stage: &stage,
            signer: signer.as_ref(),
            moltenvk: moltenvk_found.as_ref(),
            dlss: dlss.as_ref(),
            library: &taken.library,
            appimagetool: appimagetool.as_deref(),
        };
        job.run(&taken)?;
    }
    write_index(ws, &out_dir, &version, &facts)?;
    Ok(out_dir)
}

/// `--build-only`: the client, the tool, the art tool and the relay for each of `triples`, built as
/// [`build_packages`] builds them, so that its builds then find them built. Where they are staged.
pub fn build_programs(ws: &Path, triples: &[String], allow_dirty: bool) -> Result<PathBuf, String> {
    let version = Product::Dereth.version(ws)?;
    version::parse_release_version(&version)?;
    let launcher_version = Product::Launcher.version(ws)?;
    let host = super::host();
    let mut plans = Vec::new();
    for triple in triples {
        plans.push(
            targets::find_dereth(triple)
                .and_then(|t| targets::plan_dereth(t, &host).map(|()| t))
                .map_err(|e| format!("{triple}: {e}"))?,
        );
    }
    let facts = dereth_facts(ws, allow_dirty)?;
    let base = target_dir().join("package");
    for target in plans {
        println!("\n=== dereth {version}'s programs for {}", target.triple);
        let stage = launcher_stage(&base, target);
        fresh_dir(&stage)?;
        let job = Job {
            ws,
            target,
            facts: &facts,
            version: &version,
            launcher_version: &launcher_version,
            out_dir: &stage,
            stage: &stage,
            signer: None,
            moltenvk: None,
            dlss: None,
            library: Path::new(""),
            appimagetool: None,
        };
        job.build_client()?;
        job.build_tool()?;
        job.build_art()?;
        job.build_relay()?;
    }
    Ok(base.join("stage"))
}

/// The client's features past its defaults on `target`: DLSS on Windows, the only place its
/// library loads. Without NVIDIA's library beside the client its DLSS modes draw with FSR.
pub fn client_features(target: Target) -> Vec<&'static str> {
    if target.os == Os::Windows {
        vec!["--features", "dlss"]
    } else {
        Vec::new()
    }
}

/// The folder a Windows package takes NVIDIA's DLSS files from: the SDK's `lib/Windows_x86_64/rel`
/// files the client loads ([`notice::DLSS_LIBRARY`]) and the SDK's `LICENSE.txt`, as the release
/// workflow fetches them at a pinned commit of NVIDIA's repository.
pub const DLSS_DIR_ENV: &str = "DERETH_DLSS_DIR";

/// NVIDIA's DLSS library and the SDK's license, in `dir` ([`DLSS_DIR_ENV`]). A development build
/// of the library is named the same and must never ship, so a folder named `dev` is refused.
/// Without a folder: nothing, unless `required` (a release build), which refuses.
pub fn dlss_files(
    dir: Option<PathBuf>,
    required: bool,
) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let Some(dir) = dir else {
        return if required {
            Err(format!(
                "a release's Windows package carries NVIDIA's DLSS library: set {DLSS_DIR_ENV} to a \
                 folder holding {} and the SDK's LICENSE.txt",
                notice::DLSS_LIBRARY
            ))
        } else {
            Ok(None)
        };
    };
    if dir
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("dev"))
    {
        return Err(format!(
            "{DLSS_DIR_ENV} names {}: the SDK's development library must never ship; take the \
             files from its rel folder",
            dir.display()
        ));
    }
    let dll = dir.join(notice::DLSS_LIBRARY);
    let license = dir.join("LICENSE.txt");
    for f in [&dll, &license] {
        if !f.is_file() {
            return Err(format!("{DLSS_DIR_ENV}: {} is not a file", f.display()));
        }
    }
    Ok(Some((dll, license)))
}

/// What a package with a client says when it wasn't given the launcher's release files.
pub(crate) fn no_launcher_given(version: &str) -> String {
    format!(
        "a game's package holds the launcher {version}, the version in this tree: get its release \
         with `cargo xtask package launcher --fetch <dir>`, or build one with `cargo xtask package \
         launcher --out <dir>`, and pass --launcher <dir>"
    )
}

/// `--gather <dir>`: check the files there and write the index over them.
fn gather(ws: &Path, dir: &Path, allow_dirty: bool) -> Result<PathBuf, String> {
    let version = Product::Dereth.version(ws)?;
    let facts = dereth_facts(ws, allow_dirty)?;
    write_index(ws, dir, &version, &facts)?;
    Ok(dir.to_path_buf())
}

/// The plugin engine's compiler flags in a release build: its assertions off.
pub const LUAU_RELEASE_FLAGS: &str = "-DNDEBUG";

/// The environment a release build runs with: the build stamp, the repository the launcher looks
/// for its updates in (the one the release files are downloaded from), and the flags that keep
/// local paths out of the binaries. On Windows the C runtime is linked in, so neither program needs a
/// Visual C++ redistributable, and the linker writes no time.
///
/// The plugin engine's C++ is built as any optimised build of it is, without its own assertions
/// ([`LUAU_RELEASE_FLAGS`]): each names its source file by the full path it was compiled from,
/// which holds the builder's home folder, and the compiler's path remapping reaches only Rust.
pub fn build_env(ws: &Path, facts: &BuildFacts, target: Target) -> Vec<(String, String)> {
    let mut flags: Vec<String> = super::local_remaps(ws)
        .iter()
        .map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display()))
        .collect();
    if target.os == Os::Windows {
        flags.push("-Ctarget-feature=+crt-static".to_owned());
        flags.push("-Clink-arg=/Brepro".to_owned());
    }
    let mut env = vec![
        ("CARGO_ENCODED_RUSTFLAGS".to_owned(), flags.join("\u{1f}")),
        ("SOURCE_DATE_EPOCH".to_owned(), facts.epoch.to_string()),
        ("DERETH_BUILD_COMMIT".to_owned(), facts.commit.clone()),
        ("DERETH_BUILD_TARGET".to_owned(), target.triple.to_owned()),
        (SOURCE_URL_ENV.to_owned(), facts.source_url.clone()),
        ("LUAU_CXXFLAGS".to_owned(), LUAU_RELEASE_FLAGS.to_owned()),
    ];
    if target.os == Os::Mac {
        env.push((
            "MACOSX_DEPLOYMENT_TARGET".to_owned(),
            format!("{}.{}", targets::MACOS_FLOOR.0, targets::MACOS_FLOOR.1),
        ));
    }
    if target.os == Os::Linux {
        env.push(super::LINUX_STRIP.map(str::to_owned).into());
    }
    env
}

/// Run `program` in `dir`, with `env` added and `remove` taken out of the environment.
pub(super) fn run_in(
    dir: &Path,
    program: &str,
    args: &[&str],
    env: &[(String, String)],
    remove: &[&str],
) -> Result<(), String> {
    println!("$ {program} {}", args.join(" "));
    let mut cmd = Command::new(program);
    cmd.args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(dir);
    for r in remove {
        cmd.env_remove(r);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("{program} could not be run: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed ({status})", args.join(" ")))
    }
}

pub(super) fn mkdir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

pub(super) fn fresh_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    mkdir(dir)
}

pub(super) fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        mkdir(parent)?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))
}

/// Whether a file on disk is executable (always false where there is no such bit).
pub(super) fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The crates `cargo tree` says the package in `manifest` is built from, for `target`.
pub(super) fn crates_of(
    ws: &Path,
    manifest: &str,
    package: &str,
    target: Target,
) -> Result<Vec<notice::Crate>, String> {
    let tree = Command::new("cargo")
        .args([
            "tree",
            "--locked",
            "-e",
            "normal",
            "--target",
            target.triple,
        ])
        .args(["--manifest-path", manifest, "-p", package])
        .args(["--prefix", "none", "--format", "{p}|{l}"])
        .current_dir(ws)
        .output()
        .map_err(|e| format!("cargo tree could not be run: {e}"))?;
    if !tree.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            String::from_utf8_lossy(&tree.stderr)
        ));
    }
    Ok(notice::parse_cargo_tree(&String::from_utf8_lossy(
        &tree.stdout,
    )))
}

/// The launcher as this package builds it for `target`, with everything that build takes in:
/// stand-ins for Dereth's client and tool ([`Job::stand_ins`]), Dereth's notices written, and the
/// launcher built with the Tauri CLI from the same configuration and environment, in the staging
/// folder `stage`. The launcher's own package and Auberean's start from this, and both take the
/// client and the tool out again ([`super::auberean`]).
pub(crate) struct BuiltLauncher {
    /// `dereth.exe` on Windows, `Dereth.app` on macOS, the AppImage on Linux.
    pub bundle: PathBuf,
    /// The retail client's friends library. A package needs it apart from the launcher only on
    /// Windows, where it's a file beside the launcher's.
    pub library: PathBuf,
    /// Asheron's Call's retail host library ([`super::retail_host_dll`]), beside the launcher on
    /// Windows; none elsewhere, where the retail client isn't started.
    pub retail_host: Option<PathBuf>,
}

/// The staging folder a target's launcher is built in, under the packages' folder `base`: the
/// same for Dereth's package and Auberean's, because the launcher's configuration names the files
/// beside it relative to its own folder, and those names are built into the program.
pub(crate) fn launcher_stage(base: &Path, target: Target) -> PathBuf {
    base.join("stage").join(format!("dereth-{}", target.triple))
}

/// Build the launcher for `target` exactly as [`build_packages`] does, at Dereth's `version`, in
/// [`launcher_stage`], with the retail client's friends library `library` beside it on macOS and
/// Linux, and the retail host library `retail_host` on Windows ([`BuiltLauncher`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_launcher_as_dereth(
    ws: &Path,
    target: Target,
    facts: &BuildFacts,
    version: &str,
    stage: &Path,
    moltenvk: Option<&(PathBuf, PathBuf)>,
    library: &Path,
    retail_host: Option<&Path>,
) -> Result<BuiltLauncher, String> {
    let job = Job {
        ws,
        target,
        facts,
        version,
        launcher_version: version,
        out_dir: stage,
        stage,
        signer: None,
        moltenvk,
        dlss: None,
        library,
        appimagetool: None,
    };
    fresh_dir(stage)?;
    let (client, tool) = job.stand_ins()?;
    let notices = job.notices()?;
    let bundle = job.build_launcher(&client, &tool, &notices)?;
    Ok(BuiltLauncher {
        bundle,
        library: library.to_path_buf(),
        retail_host: retail_host.map(Path::to_path_buf),
    })
}

/// The build facts of a launcher build, with the repository it updates from: what
/// [`build_packages`] builds with.
pub(crate) fn launcher_facts(ws: &Path, allow_dirty: bool) -> Result<BuildFacts, String> {
    dereth_facts(ws, allow_dirty)
}

/// One target's build.
struct Job<'a> {
    ws: &'a Path,
    target: Target,
    facts: &'a BuildFacts,
    version: &'a str,
    /// The version of the launcher in the package, which its update signature is made for.
    launcher_version: &'a str,
    out_dir: &'a Path,
    /// This target's staging folder, made anew.
    stage: &'a Path,
    signer: Option<&'a Signer>,
    /// MoltenVK's dylib and licence (macOS).
    moltenvk: Option<&'a (PathBuf, PathBuf)>,
    /// NVIDIA's DLSS library and its license, when the Windows package carries them.
    dlss: Option<&'a (PathBuf, PathBuf)>,
    /// The retail client's friends library, checked ([`super::friends_dll`]).
    library: &'a Path,
    /// The AppImage packer, for a Linux package.
    appimagetool: Option<&'a str>,
}

impl Job<'_> {
    fn run(&self, launcher: &BuiltLauncher) -> Result<(), String> {
        let client = self.build_client()?;
        let tool = self.build_tool()?;
        let art = self.build_art()?;
        let relay = self.build_relay()?;
        let notices = self.notices()?;
        match self.target.os {
            Os::Windows => {
                let mut members = vec![
                    ("dereth.exe".to_owned(), launcher.bundle.clone()),
                    ("dereth-client.exe".to_owned(), client),
                    (tool_in_release(self.target), tool.clone()),
                    (art_in_release(self.target), art),
                    (relay_in_release(self.target), relay),
                    (
                        super::friends_dll::FILE.to_owned(),
                        launcher.library.clone(),
                    ),
                    (
                        super::retail_host_dll::FILE.to_owned(),
                        launcher
                            .retail_host
                            .clone()
                            .ok_or("the Windows launcher has no retail host library beside it")?,
                    ),
                ];
                members.extend(
                    NOTICES
                        .iter()
                        .chain(RELAY_NOTICES)
                        .map(|n| ((*n).to_owned(), notices.join(n))),
                );
                if let Some((dll, license)) = self.dlss {
                    members.push((notice::DLSS_LIBRARY.to_owned(), dll.clone()));
                    members.push((notice::DLSS_LICENSE.to_owned(), license.clone()));
                }
                self.write_archive(&members)
            }
            Os::Linux => {
                self.write_appimage(&launcher.bundle, &client, &tool, &art, &relay, &notices)
            }
            Os::Mac => self.write_app(&launcher.bundle, &client, &tool, &art, &relay, &notices),
        }?;
        self.package_tool(&tool)
    }

    /// macOS: the launcher's bundle with the client, the tool, the art tool, the relay, MoltenVK and
    /// this package's
    /// notices put in, and the whole signed again: what's added is signed first, then the bundle over
    /// it.
    fn write_app(
        &self,
        launcher: &Path,
        client: &Path,
        tool: &Path,
        art: &Path,
        relay: &Path,
        notices: &Path,
    ) -> Result<(), String> {
        let app = self.stage.join("tree").join(LAUNCHER_APP);
        fresh_dir(&app)?;
        super::auberean::copy_tree(launcher, &app)?;
        let (dylib, _) = self.moltenvk.ok_or("a macOS package needs MoltenVK")?;
        let client_in = "Contents/MacOS/dereth-client".to_owned();
        let tool_in = tool_in_release(self.target);
        let art_in = art_in_release(self.target);
        let relay_in = relay_in_release(self.target);
        let library_in = "Contents/Frameworks/libMoltenVK.dylib".to_owned();
        for (from, name) in [
            (client, &client_in),
            (tool, &tool_in),
            (art, &art_in),
            (relay, &relay_in),
            (dylib.as_path(), &library_in),
        ] {
            copy(from, &app.join(name))?;
            super::auberean::set_executable(&app.join(name))?;
        }
        for n in NOTICES.iter().chain(RELAY_NOTICES) {
            copy(&notices.join(n), &app.join("Contents/Resources").join(n))?;
        }
        let identity = std::env::var("APPLE_SIGNING_IDENTITY").ok();
        for args in super::auberean::codesign_runs_of(
            &app.display().to_string(),
            identity.as_deref(),
            &[
                library_in.clone(),
                tool_in.clone(),
                art_in.clone(),
                relay_in.clone(),
                client_in.clone(),
            ],
        ) {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            run_in(self.stage, "codesign", &refs, &[], &[])?;
        }
        self.write_bundle(&app)
    }

    /// The plugin author's tool, built with cargo in the workspace as the client is, and staged as
    /// the client is: it goes into the release file beside the client, and into a file of its own.
    fn build_tool(&self) -> Result<PathBuf, String> {
        self.build_console_program(TOOL)
    }

    /// Stand-ins for the client and the tool, staged where [`Self::build_client`] and
    /// [`Self::build_tool`] stage them, for a launcher whose package takes both out again: the
    /// launcher's bundle needs a program at each of their names, and nothing of the launcher's
    /// program depends on what is there. Each is a copy of this program, which runs on the target
    /// (a package builds on its own system), so the bundle's tools take it as the program it names.
    fn stand_ins(&self) -> Result<(PathBuf, PathBuf), String> {
        let this = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
        let t = self.target;
        let mut staged = Vec::new();
        for name in ["dereth-client", TOOL] {
            let at = self
                .stage
                .join("bin")
                .join(format!("{name}-{}{}", t.triple, t.exe_suffix()));
            copy(&this, &at)?;
            staged.push(at);
        }
        let tool = staged.pop().ok_or("no tool")?;
        let client = staged.pop().ok_or("no client")?;
        Ok((client, tool))
    }

    /// The art tool, built with cargo in the workspace as the client is, and staged as the client
    /// is: it goes into the release file beside the client.
    fn build_art(&self) -> Result<PathBuf, String> {
        self.build_console_program(ART)
    }

    /// The relay, built with cargo in the workspace as the client is, and staged as the client is:
    /// it goes into the release file beside the client.
    fn build_relay(&self) -> Result<PathBuf, String> {
        self.build_console_program(RELAY)
    }

    /// A console program of the workspace, built and staged.
    fn build_console_program(&self, package: &str) -> Result<PathBuf, String> {
        let t = self.target;
        let env = build_env(self.ws, self.facts, t);
        run_in(
            self.ws,
            "cargo",
            &[
                "build",
                "--locked",
                "--release",
                "-p",
                package,
                "--target",
                t.triple,
            ],
            &env,
            &[],
        )?;
        let exe = format!("{package}{}", t.exe_suffix());
        let built = target_dir().join(t.triple).join("release").join(&exe);
        let staged =
            self.stage
                .join("bin")
                .join(format!("{package}-{}{}", t.triple, t.exe_suffix()));
        copy(&built, &staged)?;
        Ok(staged)
    }

    /// The tool's header, checked as a console program's: its line for the manifest.
    fn check_tool(&self, bytes: &[u8]) -> Result<String, String> {
        self.check_console_program(TOOL, bytes)
    }

    /// A console program's header: its line for the manifest.
    fn check_console_program(&self, name: &str, bytes: &[u8]) -> Result<String, String> {
        let t = self.target;
        headers::check_console_app(bytes, t, targets::DERETH_GLIBC_FLOOR).map_err(|problems| {
            format!(
                "the header check refused {name} for {}:\n  {}",
                t.triple,
                problems.join("\n  ")
            )
        })
    }

    /// The plugin author's tool, `dereth-plugin` (built at `tool`), as a release file of its own
    /// beside the launcher's: its header checked as a console program's, and archived with its
    /// notices ([`tool_archive`]).
    fn package_tool(&self, tool: &Path) -> Result<(), String> {
        let t = self.target;
        let exe = format!("{TOOL}{}", t.exe_suffix());
        let program = read(tool)?;
        let described = self.check_tool(&program)?;
        println!("  {exe}: {described}");
        let about = self.stage.join("tool-about");
        mkdir(&about)?;
        let licenses = licence_page(self.ws, TOOL_MANIFEST, t, &about, TOOL)?;
        let crates = crates_of(self.ws, "Cargo.toml", TOOL, t)?;
        let mit = String::from_utf8_lossy(&read(&self.ws.join("LICENSE"))?).into_owned();
        let notice = notice::tool_notice(&notice::ToolFacts {
            version: self.version,
            target: t.triple,
            commit: &self.facts.commit,
            source_url: &self.facts.source_url,
            crates: &crates,
            mit_license: &mit,
        });
        let members = tool_members(t, program, &mit, &notice, &licenses);
        let named: Vec<(&str, &[u8])> = members
            .iter()
            .map(|m| (m.name.as_str(), m.bytes.as_slice()))
            .collect();
        self.refuse_machine_folders(&self.stage.join(TOOL), &named)?;
        let bytes = tool_archive(t, self.version, &members, self.facts.epoch)?;
        let file = tool_file_name(t, self.version);
        let path = self.out_dir.join(&file);
        write(&path, &bytes)?;
        check_tool_archive(&path, t, self.version)?;
        println!(
            "  {}: {} bytes, sha256 {}",
            path.display(),
            bytes.len(),
            sha256_hex(&bytes)
        );
        let lines: Vec<(String, Vec<u8>, String)> = members
            .into_iter()
            .map(|m| {
                let d = if m.name == exe {
                    described.clone()
                } else {
                    String::new()
                };
                (m.name, m.bytes, d)
            })
            .collect();
        self.write_manifest(&file, &lines)
    }

    /// The client, built with cargo in the workspace.
    fn build_client(&self) -> Result<PathBuf, String> {
        let env = build_env(self.ws, self.facts, self.target);
        let mut args = vec![
            "build",
            "--locked",
            "--release",
            "-p",
            "dereth-client",
            "--target",
            self.target.triple,
        ];
        args.extend(client_features(self.target));
        run_in(self.ws, "cargo", &args, &env, &[])?;
        let built = target_dir()
            .join(self.target.triple)
            .join("release")
            .join(format!("dereth-client{}", self.target.exe_suffix()));
        // A copy of its own, so a later build in the same target folder cannot change what this
        // package holds.
        let staged = self.stage.join("bin").join(format!(
            "dereth-client-{}{}",
            self.target.triple,
            self.target.exe_suffix()
        ));
        copy(&built, &staged)?;
        Ok(staged)
    }

    /// `LICENSE`, `NOTICE.txt` and `THIRD-PARTY-LICENSES.html`, and the relay's license and notice:
    /// the folder they are written in.
    fn notices(&self) -> Result<PathBuf, String> {
        let t = self.target;
        let launcher_manifest = format!("{LAUNCHER_DIR}/Cargo.toml");
        let mut all_crates = crates_of(self.ws, &launcher_manifest, "dereth-launcher", t)?;
        all_crates.extend(crates_of(self.ws, "Cargo.toml", "dereth-client", t)?);
        all_crates.extend(crates_of(self.ws, "Cargo.toml", TOOL, t)?);
        all_crates.extend(crates_of(self.ws, "Cargo.toml", ART, t)?);
        all_crates.sort();
        all_crates.dedup();
        let mit = String::from_utf8_lossy(&read(&self.ws.join("LICENSE"))?).into_owned();
        let mut fonts = Vec::new();
        for (name, carried, path) in FONTS {
            fonts.push((
                *name,
                *carried,
                String::from_utf8_lossy(&read(&self.ws.join(path))?).into_owned(),
            ));
        }
        let moltenvk = match self.moltenvk {
            Some((_, licence)) => Some(String::from_utf8_lossy(&read(licence)?).into_owned()),
            None => None,
        };

        let about = self.stage.join("about");
        mkdir(&about)?;
        let page = |manifest: &str, name: &str| licence_page(self.ws, manifest, t, &about, name);
        let exe = t.exe_suffix();
        let launcher_page = page(&launcher_manifest, "dereth")?;
        let client_page = page("dereth/client/Cargo.toml", "dereth-client")?;
        let tool_page = page(TOOL_MANIFEST, TOOL)?;
        let art_page = page(ART_MANIFEST, ART)?;
        let relay_page = about_page(self.ws, RELAY_ABOUT, RELAY_MANIFEST, t, &about, RELAY)?;

        let dir = self.stage.join("notices");
        mkdir(&dir)?;
        let text = notice::dereth_notice(&notice::DerethFacts {
            version: self.version,
            target: t.triple,
            commit: &self.facts.commit,
            source_url: &self.facts.source_url,
            crates: &all_crates,
            mit_licence: &mit,
            fonts: &fonts,
            moltenvk_licence: moltenvk.as_deref(),
            dlss: match (t.os, self.dlss) {
                (Os::Windows, Some(_)) => notice::Dlss::Carried,
                (Os::Windows, None) => notice::Dlss::Supported,
                _ => notice::Dlss::None,
            },
        });
        write(&dir.join("NOTICE.txt"), text.as_bytes())?;
        write(&dir.join("LICENSE"), mit.as_bytes())?;
        let [relay_license, relay_notice] = RELAY_NOTICES else {
            return Err("the relay has a license and a notice".to_owned());
        };
        write(
            &dir.join(relay_license),
            &read(&self.ws.join(RELAY_LICENSE))?,
        )?;
        let ac1999 =
            String::from_utf8_lossy(&read(&self.ws.join(super::AC1999_NOTICE))?).into_owned();
        let relay_text = notice::relay_notice(&notice::RelayFacts {
            version: &Product::Empyrean.version(self.ws)?,
            target: t.triple,
            commit: &self.facts.commit,
            source_url: &self.facts.source_url,
            dereth_version: self.version,
            crates: &crates_of(self.ws, "Cargo.toml", RELAY, t)?,
            mit_license: &mit,
            ac1999_notice: &ac1999,
        });
        write(&dir.join(relay_notice), relay_text.as_bytes())?;
        let client_name = format!("dereth-client{exe}");
        let launcher_name = format!("dereth{exe}");
        let tool_name = format!("{TOOL}{exe}");
        let art_name = format!("{ART}{exe}");
        let relay_name = format!("{RELAY}{exe}");
        let pages = [
            (launcher_name.as_str(), launcher_page),
            (client_name.as_str(), client_page),
            (tool_name.as_str(), tool_page),
            (art_name.as_str(), art_page),
            (relay_name.as_str(), relay_page),
        ];
        write(
            &dir.join("THIRD-PARTY-LICENSES.html"),
            notice::splice_licence_pages(&pages)?.as_bytes(),
        )?;
        Ok(dir)
    }

    /// The launcher, built with the Tauri CLI: `dereth.exe` on Windows, `Dereth.app` on macOS
    /// (with the client, the tool and MoltenVK inside), the AppImage on Linux (with the client and
    /// the tool inside).
    fn build_launcher(
        &self,
        client: &Path,
        tool: &Path,
        notices: &Path,
    ) -> Result<PathBuf, String> {
        let t = self.target;
        let tauri_dir = self.ws.join(LAUNCHER_DIR);
        let cargo_target = target_dir().join("launcher");
        let release = cargo_target.join(t.triple).join("release");
        let bundle_dir = release.join("bundle");
        if bundle_dir.exists() {
            std::fs::remove_dir_all(&bundle_dir)
                .map_err(|e| format!("{}: {e}", bundle_dir.display()))?;
        }
        // What the release adds to the app's configuration: the client and the tool beside the
        // launcher (the bundler takes each as `<name>-<target>` and drops the suffix), the notices,
        // and on macOS
        // MoltenVK, signed with the bundle ([`mac_signing`]). The launcher carries its whole
        // configuration inside it, so these are named relative to the app's folder, never by
        // where this machine keeps them ([`bundle_config`]).
        let client_base = client
            .parent()
            .unwrap_or(Path::new("."))
            .join("dereth-client");
        let tool_base = tool.parent().unwrap_or(Path::new(".")).join(TOOL);
        let mut bundle = bundle_config(
            t,
            &tauri_dir,
            &[&client_base, &tool_base],
            notices,
            self.library,
        )?;
        if t.os == Os::Mac {
            let (dylib, _) = self.moltenvk.ok_or("a macOS launcher needs MoltenVK")?;
            let identity = std::env::var("APPLE_SIGNING_IDENTITY").ok();
            bundle["macOS"] = mac_signing(relative_to(&tauri_dir, dylib)?, identity.as_deref());
        }
        // On Windows the whole C runtime is linked in (`crt-static`, as the client links it),
        // rather than the app builder's own mix of a static Visual C++ runtime over the system's
        // dynamic one.
        let config = serde_json::json!({
            "bundle": bundle,
            "build": { "windows": { "staticVCRuntime": false } },
        });
        let config_path = self.stage.join("tauri-release.json");
        write(
            &config_path,
            serde_json::to_string_pretty(&config)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )?;
        let config_arg = config_path.display().to_string();
        let mut args = vec![
            "tauri",
            "build",
            "--ci",
            "--target",
            t.triple,
            "--config",
            &config_arg,
        ];
        match t.os {
            Os::Windows => args.push("--no-bundle"),
            Os::Mac => args.extend(["--bundles", "app"]),
            Os::Linux => args.extend(["--bundles", "appimage"]),
        }
        args.extend(["--", "--locked"]);
        let mut env = build_env(self.ws, self.facts, t);
        env.push((
            "CARGO_TARGET_DIR".to_owned(),
            cargo_target.display().to_string(),
        ));
        // The bundler signs nothing itself: the release's signatures are made below, from the
        // files as they are published.
        run_in(
            &tauri_dir,
            "cargo",
            &args,
            &env,
            &[sign::KEY_VAR, sign::PASSWORD_VAR],
        )?;
        match t.os {
            Os::Windows => Ok(release.join("dereth.exe")),
            Os::Mac => Ok(bundle_dir.join("macos").join(LAUNCHER_APP)),
            Os::Linux => {
                let dir = bundle_dir.join("appimage");
                let found: Vec<PathBuf> = std::fs::read_dir(&dir)
                    .map_err(|e| format!("{}: {e}", dir.display()))?
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "AppImage"))
                    .collect();
                match found.as_slice() {
                    [one] => Ok(one.clone()),
                    _ => Err(format!(
                        "expected one AppImage in {}, found {}",
                        dir.display(),
                        found.len()
                    )),
                }
            }
        }
    }

    /// Check a program for the target, by its name in a package.
    fn check_program(&self, name: &str, bytes: &[u8]) -> Result<String, String> {
        headers::check_app_binary(bytes, self.target, targets::DERETH_GLIBC_FLOOR).map_err(
            |problems| {
                format!(
                    "the header check refused {name} for {}:\n  {}",
                    self.target.triple,
                    problems.join("\n  ")
                )
            },
        )
    }

    /// A flat archive of `members` (name in the package, file on disk), scanned, checked,
    /// written and scanned again.
    fn write_archive(&self, members: &[(String, PathBuf)]) -> Result<(), String> {
        let root = archive_root(self.target, self.version).ok_or("not an archive")?;
        let stage = self.stage.join(&root);
        fresh_dir(&stage)?;
        for (name, from) in members {
            copy(from, &stage.join(name))?;
        }
        self.finish_tree(&stage, &root)
    }

    /// A bundle on disk, archived as it is.
    fn write_bundle(&self, app: &Path) -> Result<(), String> {
        let root = archive_root(self.target, self.version).ok_or("not an archive")?;
        self.finish_tree(app, &root)
    }

    /// Scan the folder `dir`, check its programs, archive it under `root`, scan the archive, sign
    /// it, and write its manifest lines.
    fn finish_tree(&self, dir: &Path, root: &str) -> Result<(), String> {
        let t = self.target;
        let (required, optional) = contents(t);
        let staged = guard::staged_entries(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let findings = guard::scan_tree(&staged, &required, &optional, FILE_CAP);
        if !findings.is_empty() {
            return Err(format!(
                "the deny scan refused {}:\n  {}",
                dir.display(),
                findings.join("\n  ")
            ));
        }
        let mut described = Vec::new();
        for name in programs(t) {
            let d = self.check_program(&name, &read(&dir.join(&name))?)?;
            println!("  {name}: {d}");
            described.push((name, d));
        }
        let tool = tool_in_release(t);
        let d = self.check_tool(&read(&dir.join(&tool))?)?;
        println!("  {tool}: {d}");
        described.push((tool, d));
        for (name, at) in [(ART, art_in_release(t)), (RELAY, relay_in_release(t))] {
            let d = self.check_console_program(name, &read(&dir.join(&at))?)?;
            println!("  {at}: {d}");
            described.push((at, d));
        }
        if t.os == Os::Mac {
            let name = "Contents/Frameworks/libMoltenVK.dylib";
            if !is_macho_library(&read(&dir.join(name))?) {
                return Err(format!("{name} is not a Mach-O library"));
            }
        }
        let mut members = Vec::new();
        for e in &staged {
            if e.kind == Kind::File {
                let path = dir.join(&e.path);
                members.push(Member {
                    name: e.path.clone(),
                    bytes: read(&path)?,
                    executable: executable(&path)
                        || programs(t).contains(&e.path)
                        || e.path == tool_in_release(t)
                        || e.path == art_in_release(t)
                        || e.path == relay_in_release(t),
                });
            }
        }
        let named: Vec<(&str, &[u8])> = members
            .iter()
            .map(|m| (m.name.as_str(), m.bytes.as_slice()))
            .collect();
        self.refuse_machine_folders(dir, &named)?;
        let bytes = if t.os == Os::Windows {
            archive::zip_bytes(root, &members, self.facts.epoch)?
        } else {
            archive::tar_gz_bytes(root, &members, self.facts.epoch)?
        };
        let file = release_file_name(t, self.version);
        let path = self.out_dir.join(&file);
        write(&path, &bytes)?;
        check_archive(&path, t, self.version)?;
        println!(
            "  {}: {} bytes, sha256 {}",
            path.display(),
            bytes.len(),
            sha256_hex(&bytes)
        );
        let lines: Vec<(String, Vec<u8>, String)> = members
            .into_iter()
            .map(|m| {
                let d = described
                    .iter()
                    .find(|(n, _)| *n == m.name)
                    .map_or(String::new(), |(_, d)| d.clone());
                (m.name, m.bytes, d)
            })
            .collect();
        self.write_manifest(&file, &lines)?;
        self.sign_launcher(&file, &bytes)
    }

    /// The AppImage, as the bundler wrote it, with the programs that went into it checked.
    fn write_appimage(
        &self,
        launcher: &Path,
        client: &Path,
        tool: &Path,
        art: &Path,
        relay: &Path,
        notices: &Path,
    ) -> Result<(), String> {
        let t = self.target;
        let file = release_file_name(t, self.version);
        let [relay_license, relay_notice] = RELAY_NOTICES else {
            return Err("the relay has a license and a notice".to_owned());
        };
        let packed = super::auberean::repack_appimage(&super::auberean::AppImageRepack {
            ws: self.ws,
            target: t,
            facts: self.facts,
            stage: self.stage,
            appimagetool: self.appimagetool,
            appimage: launcher,
            added: &[
                ("dereth-client", client, true),
                (TOOL, tool, true),
                (ART, art, true),
                (RELAY, relay, true),
                (relay_license, &notices.join(relay_license), false),
                (relay_notice, &notices.join(relay_notice), false),
            ],
            notices,
            file: &file,
        })?;
        let appimage = packed.file.as_path();
        let mut lines = Vec::new();
        for (name, path) in [
            ("dereth", packed.launcher.as_path()),
            ("dereth-client", client),
        ] {
            let bytes = read(path)?;
            let d = self.check_program(name, &bytes)?;
            println!("  {name}: {d}");
            lines.push((name.to_owned(), bytes, d));
        }
        let bytes = read(tool)?;
        let d = self.check_tool(&bytes)?;
        println!("  {}: {d}", tool_in_release(t));
        lines.push((tool_in_release(t), bytes, d));
        for (name, path, at) in [
            (ART, art, art_in_release(t)),
            (RELAY, relay, relay_in_release(t)),
        ] {
            let bytes = read(path)?;
            let d = self.check_console_program(name, &bytes)?;
            println!("  {at}: {d}");
            lines.push((at, bytes, d));
        }
        // The AppImage compresses what it holds, so its programs are looked at as built.
        let named: Vec<(&str, &[u8])> = lines
            .iter()
            .map(|(n, b, _)| (n.as_str(), b.as_slice()))
            .collect();
        self.refuse_machine_folders(appimage, &named)?;
        let bytes = read(appimage)?;
        let findings = check_appimage(&file, &bytes);
        if !findings.is_empty() {
            return Err(format!(
                "the deny scan refused {}:\n  {}",
                appimage.display(),
                findings.join("\n  ")
            ));
        }
        let path = self.out_dir.join(&file);
        write(&path, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        println!(
            "  {}: {} bytes, sha256 {}",
            path.display(),
            bytes.len(),
            sha256_hex(&bytes)
        );
        lines.insert(0, (String::new(), bytes.clone(), "AppImage".to_owned()));
        self.write_manifest(&file, &lines)?;
        self.sign_launcher(&file, &bytes)
    }

    /// Refuse the package at `what` when any of `files` (name in the package, contents) names one
    /// of this machine's folders: the checkout, the target folder, the home folder or cargo's.
    fn refuse_machine_folders(&self, what: &Path, files: &[(&str, &[u8])]) -> Result<(), String> {
        let folders = guard::local_folders(self.ws);
        let findings: Vec<String> = files
            .iter()
            .flat_map(|(name, bytes)| {
                guard::local_paths_in(bytes, &folders)
                    .into_iter()
                    .map(move |f| format!("{name}: names this machine's folder {f}"))
            })
            .collect();
        if findings.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the deny scan refused {}:\n  {}",
                what.display(),
                findings.join("\n  ")
            ))
        }
    }

    /// `<file>.manifest`: each member's size, SHA-256 and what the header check read.
    fn write_manifest(
        &self,
        file: &str,
        lines: &[(String, Vec<u8>, String)],
    ) -> Result<(), String> {
        let mut text = String::new();
        for (name, bytes, d) in lines {
            let shown = if name.is_empty() {
                file.to_owned()
            } else {
                format!("{file}/{name}")
            };
            text.push_str(&format!(
                "{}\t{shown}\t{}\t{}\t{d}\n",
                self.target.triple,
                bytes.len(),
                sha256_hex(bytes)
            ));
        }
        write(
            &self.out_dir.join(format!("{file}.manifest")),
            text.as_bytes(),
        )
    }

    /// With a key: the launcher file's signature, verified as the launcher's updater verifies it,
    /// in this platform's piece of `latest.json`. Without one, no piece, and one left from an
    /// earlier run is removed.
    fn sign_launcher(&self, file: &str, bytes: &[u8]) -> Result<(), String> {
        let t = self.target;
        let piece_path = self.out_dir.join(piece_name(t));
        let Some(signer) = self.signer else {
            let _ = std::fs::remove_file(&piece_path);
            return Ok(());
        };
        let signature = signer.sign(bytes, file, self.launcher_version, self.facts.epoch)?;
        let public_key = launcher_public_key(self.ws)?;
        sign::verify(bytes, &signature, &public_key, self.launcher_version).map_err(|e| {
            format!(
                "the update signature of {file} does not verify against the launcher's public key \
                 (plugins.updater.pubkey): {e}; is {} the launcher's key?",
                sign::KEY_VAR
            )
        })?;
        let url = download_url(&self.facts.source_url, self.version, file);
        let piece = sign::platform_piece(&t.updater_platform(), &url, &signature);
        write(
            &piece_path,
            serde_json::to_string_pretty(&piece)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )?;
        println!("  {file}: signed; {} written", piece_name(t));
        Ok(())
    }
}

/// Where a release file is downloaded from.
pub fn download_url(source_url: &str, version: &str, file: &str) -> String {
    format!(
        "{}/releases/download/{}/{file}",
        source_url.trim_end_matches('/'),
        Product::Dereth.tag_for(version)
    )
}

/// The launcher's update-signing public key, from its configuration.
pub(crate) fn launcher_public_key(ws: &Path) -> Result<String, String> {
    let conf = ws.join(LAUNCHER_DIR).join("tauri.conf.json");
    sign::launcher_public_key(&String::from_utf8_lossy(&read(&conf)?))
}

/// What the deny scan finds in an AppImage: its name, the data-file header, the cap, and that it
/// is an executable at all.
pub fn check_appimage(name: &str, bytes: &[u8]) -> Vec<String> {
    let mut findings = Vec::new();
    if let Some(why) = guard::name_finding(name) {
        findings.push(format!("{name}: {why}"));
    }
    if guard::has_dat_magic(&bytes[..bytes.len().min(guard::HEAD_LEN)]) {
        findings.push(format!("{name}: carries the game's data-file header"));
    }
    if bytes.len() as u64 > FILE_CAP {
        findings.push(format!(
            "{name}: {} bytes, over the {FILE_CAP} byte cap for one file",
            bytes.len()
        ));
    }
    if bytes.get(..4) != Some(b"\x7fELF") {
        findings.push(format!("{name}: not an executable (no ELF header)"));
    }
    findings
}

/// The members of the tool's archive for `target`: the program, then the license, the notice and
/// the third-party licenses' page.
pub fn tool_members(
    target: Target,
    program: Vec<u8>,
    mit: &str,
    notice: &str,
    licenses: &str,
) -> Vec<Member> {
    let text = |name: &str, body: &str| Member {
        name: name.to_owned(),
        bytes: body.as_bytes().to_vec(),
        executable: false,
    };
    vec![
        Member {
            name: format!("{TOOL}{}", target.exe_suffix()),
            bytes: program,
            executable: true,
        },
        text("LICENSE", mit),
        text("NOTICE.txt", notice),
        text("THIRD-PARTY-LICENSES.html", licenses),
    ]
}

/// The tool's archive: `members` under [`tool_root`], a zip on Windows and a tarball elsewhere,
/// each file dated `epoch`.
///
/// # Errors
/// The archive could not be written.
pub fn tool_archive(
    target: Target,
    version: &str,
    members: &[Member],
    epoch: i64,
) -> Result<Vec<u8>, String> {
    let root = tool_root(version);
    if target.os == Os::Windows {
        archive::zip_bytes(&root, members, epoch)
    } else {
        archive::tar_gz_bytes(&root, members, epoch)
    }
}

/// What the deny scan finds in the tool's archive, as read back: exactly [`tool_contents`], none
/// of them named like the game's data, carrying its header or over the cap for one file.
pub fn tool_findings(entries: &[Entry], target: Target) -> Vec<String> {
    guard::scan_tree(entries, &tool_contents(target), &[], FILE_CAP)
}

/// The deny scan of a written tool archive.
pub(crate) fn check_tool_archive(path: &Path, target: Target, version: &str) -> Result<(), String> {
    let entries = archive::archive_entries(path, &tool_root(version))?;
    let findings = tool_findings(&entries, target);
    if findings.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the deny scan refused {}:\n  {}",
            path.display(),
            findings.join("\n  ")
        ))
    }
}

/// The deny scan of a written release file.
pub(crate) fn check_archive(path: &Path, target: Target, version: &str) -> Result<(), String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let findings = match archive_root(target, version) {
        None => check_appimage(&name, &read(path)?),
        Some(root) => {
            let entries: Vec<Entry> = archive::archive_entries(path, &root)?;
            let (required, optional) = contents(target);
            guard::scan_tree(&entries, &required, &optional, FILE_CAP)
        }
    };
    if findings.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the deny scan refused {}:\n  {}",
            path.display(),
            findings.join("\n  ")
        ))
    }
}

/// The index over a release folder: every release file scanned again and every signature
/// verified again, then `MANIFEST.txt`, `release.json`, `latest.json` (when every launcher file
/// is signed) and `SHA256SUMS`.
pub(crate) fn write_index(
    ws: &Path,
    dir: &Path,
    version: &str,
    facts: &BuildFacts,
) -> Result<(), String> {
    let launcher_version = Product::Launcher.version(ws)?;
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut launchers = Vec::new();
    let mut tools = Vec::new();
    let mut parts = Vec::new();
    let mut pieces = Vec::new();
    let mut refused = Vec::new();
    for name in &names {
        match classify(name, version) {
            Ok(Asset::Launcher(t)) => launchers.push((name.clone(), t)),
            Ok(Asset::Tool(t)) => tools.push((name.clone(), t)),
            Ok(Asset::ManifestPart) => parts.push(name.clone()),
            Ok(Asset::Piece(t)) => pieces.push((name.clone(), t)),
            Ok(Asset::Index) => {}
            Err(e) => refused.push(e),
        }
    }
    if !refused.is_empty() {
        return Err(format!(
            "the release folder {} holds:\n  {}",
            dir.display(),
            refused.join("\n  ")
        ));
    }
    if launchers.is_empty() {
        return Err(format!(
            "no Dereth {version} release files in {}",
            dir.display()
        ));
    }
    for (name, t) in &launchers {
        check_archive(&dir.join(name), *t, version)?;
        if !tools.iter().any(|(_, tt)| tt == t) {
            return Err(format!(
                "{name} has no plugin author's tool beside it ({})",
                tool_file_name(*t, version)
            ));
        }
    }
    for (name, t) in &tools {
        check_tool_archive(&dir.join(name), *t, version)?;
        if !launchers.iter().any(|(_, lt)| lt == t) {
            return Err(format!("{name} has no launcher file beside it"));
        }
    }

    // latest.json: every launcher file signed, each signature good, one piece per platform.
    let public_key = launcher_public_key(ws)?;
    let mut piece_values = Vec::new();
    let mut unsigned = Vec::new();
    for (name, t) in &launchers {
        let piece = pieces.iter().find(|(_, pt)| pt == t);
        let Some((piece_file, _)) = piece else {
            unsigned.push(name.clone());
            continue;
        };
        let value: serde_json::Value = serde_json::from_slice(&read(&dir.join(piece_file))?)
            .map_err(|e| format!("{piece_file}: {e}"))?;
        let entry = &value[t.updater_platform()];
        let signature = entry["signature"]
            .as_str()
            .ok_or_else(|| format!("{piece_file} has no signature"))?;
        let url = entry["url"].as_str().unwrap_or_default();
        if url != download_url(&facts.source_url, version, name) {
            return Err(format!(
                "{piece_file} points at {url}, not at {}",
                download_url(&facts.source_url, version, name)
            ));
        }
        sign::verify(
            &read(&dir.join(name))?,
            signature,
            &public_key,
            &launcher_version,
        )
        .map_err(|e| format!("{name}: {e}"))?;
        piece_values.push(value);
    }
    for (piece_file, t) in &pieces {
        if !launchers.iter().any(|(_, lt)| lt == t) {
            return Err(format!("{piece_file} has no launcher file beside it"));
        }
    }
    let latest_path = dir.join("latest.json");
    let signed = unsigned.is_empty();
    if signed {
        // By the launcher's version: it's read only by installs from before the launcher had
        // releases of its own, which install this package to move to them.
        let latest = sign::merge_latest(
            &launcher_version,
            &format!("Dereth {version}"),
            &facts.iso_time(),
            &piece_values,
        )?;
        let mut json = serde_json::to_string_pretty(&latest).map_err(|e| e.to_string())?;
        json.push('\n');
        write(&latest_path, json.as_bytes())?;
    } else {
        let _ = std::fs::remove_file(&latest_path);
        println!(
            "\nNOT SIGNED: {} carries no update signature, so no latest.json was written; a \
             release needs {}",
            unsigned.join(", "),
            sign::KEY_VAR
        );
    }

    let mut manifest = format!(
        "# dereth {version}, commit {}\n# target\tfile\tsize\tsha256\theader\n",
        facts.commit
    );
    for p in &parts {
        manifest.push_str(&String::from_utf8_lossy(&read(&dir.join(p))?));
    }
    write(&dir.join("MANIFEST.txt"), manifest.as_bytes())?;

    let mut assets = Vec::new();
    for (name, t) in &launchers {
        let bytes = read(&dir.join(name))?;
        assets.push(serde_json::json!({
            "program": "launcher",
            "target": t.triple,
            "platform": t.updater_platform(),
            "file": name,
            "size": bytes.len(),
            "sha256": sha256_hex(&bytes),
            "signed": !unsigned.contains(name),
        }));
    }
    for (name, t) in &tools {
        let bytes = read(&dir.join(name))?;
        assets.push(serde_json::json!({
            "program": TOOL,
            "target": t.triple,
            "platform": t.updater_platform(),
            "file": name,
            "size": bytes.len(),
            "sha256": sha256_hex(&bytes),
        }));
    }
    let release = serde_json::json!({
        "schema": 1,
        "product": "dereth",
        "version": version,
        "tag": Product::Dereth.tag_for(version),
        "commit": facts.commit,
        "commit_time": facts.iso_time(),
        "source_url": facts.source_url,
        "prerelease": version::is_prerelease(version),
        "updates_signed": signed,
        "assets": assets,
    });
    let mut json = serde_json::to_string_pretty(&release).map_err(|e| e.to_string())?;
    json.push('\n');
    write(&dir.join("release.json"), json.as_bytes())?;

    let mut summed: Vec<String> = launchers
        .iter()
        .chain(&tools)
        .map(|(n, _)| n.clone())
        .collect();
    summed.extend(["MANIFEST.txt".to_owned(), "release.json".to_owned()]);
    if signed {
        summed.push("latest.json".to_owned());
    }
    summed.sort();
    let mut sums = String::new();
    for name in &summed {
        sums.push_str(&format!(
            "{}  {name}\n",
            sha256_hex(&read(&dir.join(name))?)
        ));
    }
    write(&dir.join("SHA256SUMS"), sums.as_bytes())?;
    println!("\nSHA256SUMS\n{sums}");
    Ok(())
}

/// The bundle section of the launcher's release configuration for `target`: the programs beside
/// the launcher (the client and the tool), each as the base name the bundler adds `-<target>` to,
/// and the notices.
///
/// The launcher is built with its whole configuration compiled in, so a folder named here is
/// carried by the program. Each is named relative to the app's folder `app_dir`, as the bundler
/// reads it, so no machine's folder is. On Windows the launcher is not bundled (the archive is
/// assembled from the files themselves, and the launcher finds the client beside it by name), so
/// neither is named at all. The retail client's friends library (`library`) is a resource beside
/// the notices: in the macOS bundle's `Contents/Resources`, where the launcher finds it, and in the
/// AppImage for a player who runs the retail client under Wine.
pub fn bundle_config(
    target: Target,
    app_dir: &Path,
    beside: &[&Path],
    notices: &Path,
    library: &Path,
) -> Result<serde_json::Value, String> {
    if target.os == Os::Windows {
        return Ok(serde_json::json!({ "createUpdaterArtifacts": false }));
    }
    let mut resources = serde_json::Map::new();
    for n in NOTICES {
        resources.insert(
            relative_to(app_dir, &notices.join(n))?,
            serde_json::Value::from(*n),
        );
    }
    resources.insert(
        relative_to(app_dir, library)?,
        serde_json::Value::from(super::friends_dll::FILE),
    );
    let programs = beside
        .iter()
        .map(|p| relative_to(app_dir, p))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::json!({
        "externalBin": programs,
        "resources": resources,
        "createUpdaterArtifacts": false,
    }))
}

/// `path` relative to the folder `base`, `/`-separated: `..` for each of `base`'s folders below
/// what the two share. Both are absolute; a path on another drive has no such name.
pub fn relative_to(base: &Path, path: &Path) -> Result<String, String> {
    use std::path::Component;
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (b, p) = (parts(base), parts(path));
    let same = |x: &str, y: &str| {
        if cfg!(windows) {
            x.eq_ignore_ascii_case(y)
        } else {
            x == y
        }
    };
    let shared = b.iter().zip(&p).take_while(|(x, y)| same(x, y)).count();
    if shared == 0 || !base.is_absolute() || !path.is_absolute() {
        return Err(format!(
            "{} has no name relative to {}",
            path.display(),
            base.display()
        ));
    }
    let mut out: Vec<&str> = vec![".."; b.len() - shared];
    out.extend(p[shared..].iter().map(String::as_str));
    Ok(out.join("/"))
}

/// The macOS signing the launcher's bundle gets, with MoltenVK among its frameworks.
///
/// With a Developer ID (`identity`, Tauri's `APPLE_SIGNING_IDENTITY`) the bundle and every
/// framework in it are signed with that identity under the hardened runtime: its library
/// validation admits MoltenVK because it now carries the same team. Without one the bundle is
/// signed ad hoc, and the hardened runtime stays off: an ad-hoc signature has no team, so library
/// validation would refuse MoltenVK, and the hardened runtime means nothing without notarisation.
pub fn mac_signing(framework: String, identity: Option<&str>) -> serde_json::Value {
    match identity
        .map(str::trim)
        .filter(|i| !i.is_empty() && *i != "-")
    {
        Some(id) => serde_json::json!({
            "frameworks": [framework],
            "signingIdentity": id,
            "hardenedRuntime": true,
        }),
        None => serde_json::json!({
            "frameworks": [framework],
            "signingIdentity": "-",
            "hardenedRuntime": false,
        }),
    }
}
