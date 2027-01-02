//! The web client's developer runner: builds the browser client and serves it on this machine.
//!
//! **Depends on** `wasm-bindgen-cli-support` (the bindgen step, as a library pinned to the web
//! client's own `wasm-bindgen`), `dereth-dat` and `dereth-launch` for the retail data files' names,
//! and `ctrlc`.
//! **Used by** developers, through `cargo xtask web` or `cargo run -p dereth-web-dev`; no crate
//! depends on it. It runs `cargo` to build the web client and, for a server that speaks only UDP,
//! the web relay.
//!
//! **Must never** listen anywhere but loopback: it serves the player's own retail data files with
//! `--dat-dir` and `--classic-dat-dir`, and those never leave this machine. It is a developer convenience, not a
//! deployment tool (the web client's `DEPLOY.md` is that).
//!
//! ```text
//! dereth-web-dev [--dev] [--no-build | --build-only] [--port 8080] [--dat-dir <dir>] [--classic-dat-dir <dir>] [--auberean-dat-dir <dir>] [--server <url | host:port>] [--www <dir>] [--hub <url>]
//! ```
//!
//! - It builds the page's three modules for `wasm32-unknown-unknown` (the `web-release` profile, or
//!   `release` with `--dev`, which keeps function names for stack traces): the launcher's
//!   (`dereth-web-front`, into `www/pkg-front/`), Dereth's (`dereth-web`, into `www/pkg/`) and
//!   Auberean's (`auberean-web`, into `www/pkg-auberean/`), each with its bindgen step. It
//!   copies the Horizon interface's art beside Dereth's module into `www/pkg/horizon/` (neither
//!   game's module carries it; each game's worker fetches it from there), copies the launcher's art the front page wears (both
//!   realms' paintings and portals, the emblems, and the two typefaces with their licences) into `www/assets/`, copies
//!   the launcher's own page into `www/` beside the web page's files, and serves `www/` at
//!   `http://127.0.0.1:<port>/`.
//!   `--build-only` stops after the build, for a deployment.
//! - With `--dat-dir`, it also serves the retail data files from that folder at `/dats/<name>`,
//!   with byte ranges, for the worker's development reader: the four of the later set, and
//!   `portal.dat` and `cell.dat` from before Throne of Destiny when the folder holds them.
//!   `--classic-dat-dir` names another folder for those two, as the desktop client's switch does.
//!   `--auberean-dat-dir` serves an Asheron's Call 2 install at `/auberean-dats/<name>` the same way.
//!   A connection stays open for the next request, so the reader's thousands of small reads share
//!   one rather than each opening its own.
//! - With `--server`, it prints the page's address with the server filled in: a `ws://` or `wss://`
//!   URL is an Empyrean's WebSocket endpoint and is used as it is; a `host:port` is a server that
//!   speaks only UDP, for which it builds and starts `dereth-web-relay` on `127.0.0.1:9180`.
//! - With `--www`, it serves that folder, a web client built before (a release's files, or a
//!   release candidate's), in place of `www/`, and builds nothing.
//! - With `--hub`, it prints the page's address with another hub's world list named (`hub=`): the
//!   address of its `/v1/servers`, such as a hub run on a copy of the registry to try a release.
//!
//! The pages use no `SharedArrayBuffer`, so no cross-origin isolation headers are sent. A page
//! opened with `?echo=1` posts its log lines to `/log`, and the runner prints them.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

/// Whether `name` is one of the retail data files the worker's development reader asks for: one of
/// the later set's four.
fn is_dat_name(name: &str) -> bool {
    dereth_dat::ModernDat::ALL
        .iter()
        .any(|d| d.file_name() == name)
}

/// Whether `name` is one of the two files of the set from before Throne of Destiny.
fn is_classic_dat_name(name: &str) -> bool {
    dereth_dat::ClassicDat::ALL
        .iter()
        .any(|d| d.file_name() == name)
}

/// The files of an Asheron's Call 2 install the worker's development reader asks for.
fn auberean_client_names() -> Vec<&'static str> {
    dereth_launch::auberean::set_file_names()
}

/// Where `dereth-web-relay` listens when the runner starts it.
const RELAY_LISTEN: &str = "127.0.0.1:9180";

/// The Horizon interface's art, relative to the workspace: the files the module does not carry,
/// served beside it.
const HORIZON_ART: &str = "dereth/client/crates/horizon-art/pieces";

/// The desktop launcher's art, relative to the workspace: the front page wears the part of it that
/// is Dereth's (its paintings, its emblem and the typefaces), copied into `www/assets/`.
const LAUNCHER_ART: &str = "launcher/assets";

/// The desktop launcher's page, relative to the workspace: the front page runs it.
const LAUNCHER_PAGE: &str = "launcher/ui";

/// The files of the launcher's page the front page runs, each with its name in `www/`. Its stylesheet
/// names the typefaces relative to itself, so it goes beside `assets/`. The shell keeps a name of its
/// own: `www/index.html` is the web page's.
const LAUNCHER_PAGE_FILES: &[(&str, &str)] = &[
    ("sessions.js", "sessions.js"),
    ("ace.js", "ace.js"),
    ("app.js", "app.js"),
    ("style.css", "style.css"),
    ("index.html", "launcher.html"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Server {
    /// An Empyrean's WebSocket URL, given to the page as it is.
    Url(String),
    /// A server that speaks only UDP, reached through the relay.
    Udp(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    dev: bool,
    build: bool,
    serve: bool,
    port: u16,
    dat_dir: Option<PathBuf>,
    classic_dat_dir: Option<PathBuf>,
    auberean_dat_dir: Option<PathBuf>,
    server: Option<Server>,
    /// A folder of a web client built before, served in place of `www/`.
    www: Option<PathBuf>,
    /// Another hub's world list, named in the page's address.
    hub: Option<String>,
}

fn usage() -> ! {
    eprintln!(
        "usage: dereth-web-dev [--dev] [--no-build | --build-only] [--port 8080] [--dat-dir <dir>] [--classic-dat-dir <dir>] [--auberean-dat-dir <dir>] [--server <ws(s)://url | host:port>] [--www <dir>] [--hub <url>] | --print-env"
    );
    std::process::exit(2);
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        dev: false,
        build: true,
        serve: true,
        port: 8080,
        dat_dir: None,
        classic_dat_dir: None,
        auberean_dat_dir: None,
        server: None,
        www: None,
        hub: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--dev" => o.dev = true,
            "--no-build" => o.build = false,
            "--build-only" => o.serve = false,
            "--port" => o.port = value()?.parse().map_err(|e| format!("{a}: {e}"))?,
            "--dat-dir" => o.dat_dir = Some(PathBuf::from(value()?)),
            "--classic-dat-dir" => o.classic_dat_dir = Some(PathBuf::from(value()?)),
            "--auberean-dat-dir" => o.auberean_dat_dir = Some(PathBuf::from(value()?)),
            "--server" => o.server = Some(server(value()?)?),
            "--www" => o.www = Some(PathBuf::from(value()?)),
            "--hub" => o.hub = Some(value()?.clone()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if o.www.is_some() {
        if !o.serve {
            return Err("--www serves a client built before: there is nothing to build".to_owned());
        }
        // A folder built before is served as it is: the build writes into `www/`, not there.
        o.build = false;
    }
    Ok(o)
}

/// A `--server` value: a WebSocket URL, or a `host:port` for the relay.
fn server(value: &str) -> Result<Server, String> {
    if value.starts_with("ws://") || value.starts_with("wss://") {
        return Ok(Server::Url(value.to_owned()));
    }
    match value.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && port.parse::<u16>().is_ok() => {
            Ok(Server::Udp(value.to_owned()))
        }
        _ => Err(format!(
            "--server {value}: give a ws:// or wss:// URL, or a UDP server as host:port"
        )),
    }
}

/// The workspace root: this crate is `tools/web-dev` in it. Not canonicalised, so the paths this
/// prints read as typed (a canonical path on Windows carries the `\\?\` prefix).
fn workspace() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| manifest.join("../.."), Path::to_path_buf)
}

/// Where cargo puts what it builds: `CARGO_TARGET_DIR` when it is set (relative to the workspace,
/// as cargo reads it), else the workspace's `target`.
fn target_dir(ws: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .filter(|d| !d.is_empty())
        .map_or_else(|| ws.join("target"), |d| ws.join(d))
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|e| format!("{cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?}: {status}"))
    }
}

/// The module's compiler flags that keep the building machine's folders out of it. Panic messages
/// name their source files, and the standard library's and the registry's crates are named by
/// full paths, which hold the builder's home folder; these name them `/rustc` and `/cargo`
/// instead. The workspace's own files are already named relative to it.
fn remap_flags() -> Vec<String> {
    let mut flags = Vec::new();
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    if let Ok(out) = Command::new(rustc).args(["--print", "sysroot"]).output() {
        let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if out.status.success() && !sysroot.is_empty() {
            flags.push(format!("--remap-path-prefix={sysroot}=/rustc"));
        }
    }
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|home| PathBuf::from(home).join(".cargo"))
        });
    if let Some(home) = cargo_home {
        flags.push(format!("--remap-path-prefix={}=/cargo", home.display()));
    }
    flags
}

/// `flags` as a `--config` value for the WebAssembly target's compiler flags.
fn target_rustflags(flags: &[String]) -> String {
    let quoted: Vec<String> = flags.iter().map(|f| format!("'{f}'")).collect();
    format!(
        "target.wasm32-unknown-unknown.rustflags=[{}]",
        quoted.join(", ")
    )
}

/// The zig the plugin engine's browser build needs, and how to get it.
const ZIG_NEEDED: &str =
    "the web client's plugin engine is C++ built for the browser with zig 0.15 or \
     later; install it (Windows: `winget install --exact --id zig.zig`; macOS: `brew install zig`; \
     Linux: https://ziglang.org/download/) and put it on the path, or name it with ZIG";

/// zig's library folder, from `zig env`: where its C and C++ headers and its copies of the LLVM
/// runtime sources are.
fn zig_lib_dir(zig: &str) -> Result<PathBuf, String> {
    let out = Command::new(zig)
        .arg("env")
        .output()
        .map_err(|e| format!("{ZIG_NEEDED} (running `{zig}`: {e})"))?;
    zig_env_lib_dir(zig, &String::from_utf8_lossy(&out.stdout))
}

/// The library folder in `zig env`'s output `text`, once its version is 0.15 or later. zig 0.15
/// prints a ZON struct (`.lib_dir = "…"`); older ones print JSON (`"lib_dir": "…"`), and are refused
/// by their version.
fn zig_env_lib_dir(zig: &str, text: &str) -> Result<PathBuf, String> {
    let field = |name: &str| {
        text.lines()
            .find(|l| {
                let key = l.trim_start().trim_start_matches(['.', '"']);
                key.starts_with(name)
                    && key[name.len()..]
                        .trim_start_matches('"')
                        .trim_start()
                        .starts_with(['=', ':'])
            })
            .and_then(|l| l.split_once(['=', ':']).map(|(_, v)| v))
            .and_then(|v| v.split('"').nth(1))
            .map(|v| v.replace("\\\\", "\\"))
    };
    let version =
        field("version").ok_or_else(|| format!("`{zig} env` names no version; {ZIG_NEEDED}"))?;
    let mut parts = version
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    if (major, minor) < (0, 15) {
        return Err(format!("`{zig}` is zig {version}; {ZIG_NEEDED}"));
    }
    let dir = field("lib_dir").ok_or_else(|| format!("`{zig} env` names no lib_dir"))?;
    Ok(PathBuf::from(dir))
}

/// zig as the C build is told to run it, ahead of `clang` or `ar`: named without a final `.exe`,
/// which the program is found by all the same. The C build reads a command whose first word ends
/// in `.exe` as that program alone, dropping the words after it.
fn zig_command(zig: &str) -> &str {
    let cut = zig.len().saturating_sub(4);
    if zig.is_char_boundary(cut) && zig[cut..].eq_ignore_ascii_case(".exe") {
        &zig[..cut]
    } else {
        zig
    }
}

/// The plugin engine's C++ compiler flags for the browser. Its own assertions are off (`NDEBUG`),
/// as in any optimised build of it: each names its source file by the full path it was compiled
/// from, which holds the builder's home folder.
const LUAU_CXXFLAGS: &[&str] = &[
    "--target=wasm32-wasi",
    "-Os",
    "-DNDEBUG",
    "-nostdinc",
    "-fwasm-exceptions",
    "-mllvm",
    "-wasm-enable-sjlj",
    "-D_LIBCPP_ABI_VERSION=1",
    "-D_LIBCPP_ABI_NAMESPACE=__1",
    "-D_LIBCPP_HAS_THREADS=0",
    "-D_LIBCPP_HAS_MUSL_LIBC=1",
    "-D_LIBCPP_HAS_FILESYSTEM=0",
    "-D_LIBCPP_HAS_MONOTONIC_CLOCK=1",
    "-D_LIBCPP_HAS_LOCALIZATION=0",
    "-D_LIBCPP_HAS_NO_STD_MODULES",
    "-D_LIBCPP_PSTL_BACKEND_SERIAL",
    "-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_NONE",
    "-D_LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS=0",
];

/// The environment the plugin engine's C++ (the Luau VM) is built in for the browser: zig's clang
/// for the compiler, aimed at WebAssembly with its exception handling, zig's C++ library headers,
/// and the engine's own runtime archive (`luaurt`, which the engine's build script makes) in place
/// of a C++ standard library.
fn luau_env(zig: &str) -> Result<Vec<(String, String)>, String> {
    Ok(luau_vars(zig, &zig_lib_dir(zig)?))
}

/// [`luau_env`] for the zig named `zig`, whose library folder is `z`.
fn luau_vars(zig: &str, z: &Path) -> Vec<(String, String)> {
    let dir = |p: &str| z.join(p).display().to_string();
    let cxxflags = LUAU_CXXFLAGS.join(" ");
    let includes = [
        "libcxx/include",
        "libcxxabi/include",
        "include",
        "libc/include/wasm-wasi-musl",
        "libc/include/generic-musl",
        "libc/include/wasm32-wasi-any",
        "libc/include/any-wasi-any",
    ]
    .map(dir)
    // The platform's path separator, as Luau's build reads the list (`std::env::split_paths`).
    .join(if cfg!(windows) { ";" } else { ":" });
    let named = zig_command(zig);
    let clang = format!("{named} clang");
    vec![
        ("CXX_wasm32_unknown_unknown".into(), clang.clone()),
        ("CC_wasm32_unknown_unknown".into(), clang),
        ("AR_wasm32_unknown_unknown".into(), format!("{named} ar")),
        ("CXXSTDLIB_wasm32_unknown_unknown".into(), "luaurt".into()),
        ("LUAU_CXXFLAGS".into(), cxxflags),
        ("LUAU_INCLUDE_DIRS".into(), includes),
        ("ZIG".into(), zig.to_owned()),
    ]
}

/// `vars` as `KEY=VALUE` lines, one each.
fn env_lines(vars: &[(String, String)]) -> String {
    vars.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
}

/// The web client's modules, each loaded only when it is wanted: (its package, the file cargo
/// writes, the folder under `www/` its bindings go in, whether it holds the plugin engine's C++).
const MODULES: &[(&str, &str, &str, bool)] = &[
    (
        "dereth-web-front",
        "dereth_web_front.wasm",
        "pkg-front",
        false,
    ),
    ("dereth-web", "dereth_web.wasm", "pkg", true),
    ("auberean-web", "auberean_web.wasm", "pkg-auberean", false),
];

/// Builds one module and runs the bindgen step into its folder under `www/`. A module apart from
/// the others keeps each under the most a static host serves as one file, and a page that plays one
/// game never fetches the other's.
fn build_module(
    ws: &Path,
    dev: bool,
    (package, wasm, folder, cpp): (&str, &str, &str, bool),
) -> Result<(), String> {
    let profile = if dev { "release" } else { "web-release" };
    let mut cargo = Command::new(env!("CARGO"));
    cargo.current_dir(ws);
    if cpp {
        let zig = std::env::var("ZIG").unwrap_or_else(|_| "zig".to_owned());
        cargo.envs(luau_env(&zig)?);
    }
    // A compiler cache named in `RUSTC_WRAPPER` would be put in front of zig too, and cannot run
    // it, so the WebAssembly build runs without one.
    run(cargo.env_remove("RUSTC_WRAPPER").args([
        "build",
        "--profile",
        profile,
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        package,
        "--config",
        &target_rustflags(&remap_flags()),
    ]))?;
    let wasm = target_dir(ws)
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join(wasm);
    let out = ws.join("dereth").join("web").join("www").join(folder);
    let mut bindgen = wasm_bindgen_cli_support::Bindgen::new();
    bindgen
        .input_path(&wasm)
        .web(true)
        .map_err(|e| e.to_string())?
        .typescript(false)
        // The module's own URL as the loader's default, as the command-line tool writes it: the
        // worker calls `init()` with no argument.
        .omit_default_module_path(false)
        .remove_name_section(!dev);
    bindgen
        .generate(&out)
        .map_err(|e| format!("bindgen {}: {e}", wasm.display()))
}

/// Builds the modules, runs the bindgen step into `www/`, and puts the Horizon interface's art
/// beside Dereth's.
fn build(ws: &Path, dev: bool) -> Result<(), String> {
    for module in MODULES {
        build_module(ws, dev, *module)?;
    }
    let www = ws.join("dereth").join("web").join("www");
    copy_horizon_art(&ws.join(HORIZON_ART), &www.join("pkg").join("horizon"))?;
    copy_launcher_art(&ws.join(LAUNCHER_ART), &www.join("assets"))?;
    copy_launcher_page(&ws.join(LAUNCHER_PAGE), &www)
}

/// Copies the launcher's page from `from` (the launcher's `ui/`) into `to` (`www/`), which gets a
/// `.gitignore` that ignores those copies and itself: the page's home is the launcher's folder.
fn copy_launcher_page(from: &Path, to: &Path) -> Result<(), String> {
    let mut ignored = String::from("/.gitignore\n");
    for (source, name) in LAUNCHER_PAGE_FILES {
        let (src, dst) = (from.join(source), to.join(name));
        std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        ignored.push_str(&format!("/{name}\n"));
    }
    let target = to.join(".gitignore");
    std::fs::write(&target, ignored).map_err(|e| format!("{}: {e}", target.display()))
}

/// Copies the launcher's art the front page wears from `from` (the launcher's `assets/`) into `to`
/// (`www/assets/`), in place of what `to` held: both realms' paintings (`background/<realm>/`) with
/// their list (`backgrounds.json`, as the launcher's build writes it), the realms' portals, the
/// network's emblem and each realm's, and the fonts with their licences. `to` gets a `.gitignore` that ignores it whole: the art's home is
/// the launcher's folder.
fn copy_launcher_art(from: &Path, to: &Path) -> Result<(), String> {
    fn at(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
        move |e| format!("{}: {e}", p.display())
    }
    let copy_files = |dir: &str, keep: &dyn Fn(&str) -> bool| -> Result<Vec<String>, String> {
        let (src, dst) = (from.join(dir), to.join(dir));
        std::fs::create_dir_all(&dst).map_err(at(&dst))?;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&src).map_err(at(&src))? {
            let entry = entry.map_err(at(&src))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().map_err(at(&src))?.is_file() && keep(&name) {
                let target = dst.join(&name);
                std::fs::copy(entry.path(), &target).map_err(at(&target))?;
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    };
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(at(to))?;
    }
    std::fs::create_dir_all(to).map_err(at(to))?;
    std::fs::write(to.join(".gitignore"), "*\n").map_err(at(to))?;
    let mut lists = Vec::new();
    for realm in ["dereth", "auberean"] {
        let paintings = copy_files(&format!("background/{realm}"), &|n| n.ends_with(".webp"))?;
        let names: Vec<String> = paintings
            .iter()
            .map(|n| format!("\"{realm}/{n}\""))
            .collect();
        lists.push(format!("\"{realm}\":[{}]", names.join(",")));
    }
    copy_files("emblem", &|n| n == "dereth.webp" || n == "network.webp")?;
    copy_files("portal", &|n| n.ends_with(".webp"))?;
    copy_files("fonts", &|n| n.ends_with(".ttf") || n.ends_with(".txt"))?;
    let json = format!("{{{}}}", lists.join(","));
    let target = to.join("backgrounds.json");
    std::fs::write(&target, json).map_err(at(&target))
}

/// Copies every file of the Horizon interface's art in `from` into `to`, in place of what `to`
/// held, so a file the art no longer has is not served.
fn copy_horizon_art(from: &Path, to: &Path) -> Result<(), String> {
    fn at(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
        move |e| format!("{}: {e}", p.display())
    }
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(at(to))?;
    }
    std::fs::create_dir_all(to).map_err(at(to))?;
    for entry in std::fs::read_dir(from).map_err(at(from))? {
        let entry = entry.map_err(at(from))?;
        if entry.file_type().map_err(at(from))?.is_file() {
            let target = to.join(entry.file_name());
            std::fs::copy(entry.path(), &target).map_err(at(&target))?;
        }
    }
    Ok(())
}

/// Builds and starts the relay for `server`, for a page served from this machine.
fn start_relay(ws: &Path, server: &str) -> Result<Child, String> {
    run(Command::new(env!("CARGO")).current_dir(ws).args([
        "build",
        "--release",
        "-p",
        "dereth-web-relay",
    ]))?;
    let exe = target_dir(ws)
        .join("release")
        .join(format!("dereth-web-relay{}", std::env::consts::EXE_SUFFIX));
    Command::new(&exe)
        .args(["--server", server, "--listen", RELAY_LISTEN])
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))
}

/// The page's address, with the data source, the server and another hub's world list filled in.
fn page_url(port: u16, dats: bool, server: Option<&str>, hub: Option<&str>) -> String {
    let mut params = Vec::new();
    if dats {
        params.push("dats=http".to_owned());
    }
    if let Some(s) = server {
        params.push(format!("server={}", percent_encode(s)));
    }
    if let Some(h) = hub {
        params.push(format!("hub={}", percent_encode(h)));
    }
    let query = if params.is_empty() {
        String::new()
    } else {
        format!("?{}", params.join("&"))
    };
    format!("http://127.0.0.1:{port}/{query}")
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The content type for a file under `www/`.
fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("css") => "text/css; charset=utf-8",
        Some("webp") => "image/webp",
        Some("ttf") => "font/ttf",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The folders the data files are served from: the later set's, and the older set's when it is
/// another.
#[derive(Debug, Clone, Default)]
struct DatDirs {
    later: Option<PathBuf>,
    classic: Option<PathBuf>,
    /// Asheron's Call 2's install, served apart: its portal file has the name of the older set's.
    auberean: Option<PathBuf>,
}

/// What a request path names: a file under `www/`, or one of the data files. `None` for anything
/// else, and for a data file when no folder was given.
fn resolve(www: &Path, dats: &DatDirs, path: &str) -> Option<PathBuf> {
    let path = path.split('?').next().unwrap_or("");
    if let Some(name) = path.strip_prefix("/auberean-dats/") {
        let known = auberean_client_names().contains(&name);
        return dats
            .auberean
            .as_ref()
            .filter(|_| known)
            .map(|d| d.join(name))
            .filter(|p| p.is_file());
    }
    if let Some(name) = path.strip_prefix("/dats/") {
        // A file the folder does not hold is not found, so the page reads it as absent.
        let dir = if is_dat_name(name) {
            dats.later.as_ref()
        } else if is_classic_dat_name(name) {
            dats.classic.as_ref().or(dats.later.as_ref())
        } else {
            None
        };
        return dir.map(|d| d.join(name)).filter(|p| p.is_file());
    }
    let rel = if path == "/" {
        "index.html"
    } else {
        path.trim_start_matches('/')
    };
    if rel.split('/').any(|part| part == ".." || part.is_empty()) {
        return None;
    }
    let target = www.join(rel);
    let canon = target.canonicalize().ok()?;
    (canon.starts_with(www) && canon.is_file()).then_some(canon)
}

/// The byte range a `Range` header asks for within `size` bytes: `Ok(None)` for the whole file,
/// `Err` for a range that cannot be served.
fn range(header: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.and_then(|h| h.strip_prefix("bytes=")) else {
        return Ok(None);
    };
    let (start, end) = spec.split_once('-').ok_or(())?;
    let start: u64 = start.parse().map_err(|_| ())?;
    let end = if end.is_empty() {
        size.saturating_sub(1)
    } else {
        end.parse::<u64>()
            .map_err(|_| ())?
            .min(size.saturating_sub(1))
    };
    if start > end || start >= size {
        return Err(());
    }
    Ok(Some((start, end)))
}

/// One request: its method and path, and the headers the runner reads.
#[derive(Debug, Default)]
struct Request {
    method: String,
    path: String,
    range: Option<String>,
    length: u64,
    /// Whether the connection closes after the answer: the client asked, or speaks HTTP/1.0
    /// without asking to keep it.
    close: bool,
}

/// The next request on a connection, or `None` once the client has closed it.
fn read_request(reader: &mut impl BufRead) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let mut request = Request {
        method: parts.next().unwrap_or("").to_owned(),
        path: parts.next().unwrap_or("/").to_owned(),
        ..Request::default()
    };
    let old = parts.next() == Some("HTTP/1.0");
    let mut connection = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':') {
            let (k, v) = (k.trim(), v.trim());
            if k.eq_ignore_ascii_case("range") {
                request.range = Some(v.to_owned());
            } else if k.eq_ignore_ascii_case("content-length") {
                request.length = v.parse().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("connection") {
                connection = Some(v.to_ascii_lowercase());
            }
        }
    }
    request.close = match connection.as_deref() {
        Some("close") => true,
        Some("keep-alive") => false,
        _ => old,
    };
    Ok(Some(request))
}

/// Answers with `status`, `headers` and `body`, saying whether the connection stays open for the
/// next request. A body's length is given unless `headers` give it.
fn respond(
    stream: &mut TcpStream,
    status: &str,
    headers: &[(&str, String)],
    body: &[u8],
    close: bool,
) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if !headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-length"))
    {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    let connection = if close { "close" } else { "keep-alive" };
    head.push_str(&format!(
        "Cache-Control: no-store\r\nConnection: {connection}\r\n\r\n"
    ));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Answers the requests on one connection, each in turn, until the client closes it or asks to.
/// One connection carries all of a page's reads: the worker's development reader makes thousands
/// of small ranged reads to open the data files, and a browser that had to open a connection for
/// each runs out of them.
fn serve_one(mut stream: TcpStream, www: &Path, dats: &DatDirs) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    while let Some(request) = read_request(&mut reader)? {
        answer(&mut stream, &mut reader, &request, www, dats)?;
        if request.close {
            break;
        }
    }
    Ok(())
}

/// Answers one request, reading its body from `reader`.
fn answer(
    stream: &mut TcpStream,
    reader: &mut impl Read,
    request: &Request,
    www: &Path,
    dats: &DatDirs,
) -> std::io::Result<()> {
    let (method, path, close) = (
        request.method.as_str(),
        request.path.as_str(),
        request.close,
    );
    // The page's log, echoed here when the page is opened with `?echo=1`.
    if method == "POST" && path == "/log" {
        let mut body = Vec::new();
        reader.take(request.length).read_to_end(&mut body)?;
        body.truncate(1 << 16);
        println!("page: {}", String::from_utf8_lossy(&body).trim_end());
        return respond(stream, "204 No Content", &[], b"", close);
    }
    let head_only = method == "HEAD";
    if method != "GET" && !head_only {
        // A body this runner does not read would be taken for the next request.
        return respond(stream, "405 Method Not Allowed", &[], b"", true);
    }
    let Some(target) = resolve(www, dats, path) else {
        return respond(stream, "404 Not Found", &[], b"not found\n", close);
    };
    if !path.starts_with("/dats/") && !path.starts_with("/auberean-dats/") {
        eprintln!("{method} {path}");
    }
    let mut file = std::fs::File::open(&target)?;
    let size = file.metadata()?.len();
    let (status, start, end) = match range(request.range.as_deref(), size) {
        Ok(None) => ("200 OK", 0, size.saturating_sub(1)),
        Ok(Some((s, e))) => ("206 Partial Content", s, e),
        Err(()) => {
            return respond(
                stream,
                "416 Range Not Satisfiable",
                &[("Content-Range", format!("bytes */{size}"))],
                b"",
                close,
            )
        }
    };
    let len = if size == 0 { 0 } else { end - start + 1 };
    let mut headers = vec![
        ("Content-Type", content_type(&target).to_owned()),
        ("Content-Length", len.to_string()),
        ("Accept-Ranges", "bytes".to_owned()),
    ];
    if status.starts_with("206") {
        headers.push(("Content-Range", format!("bytes {start}-{end}/{size}")));
    }
    let mut body = Vec::new();
    if !head_only && len > 0 {
        file.seek(SeekFrom::Start(start))?;
        body.resize(usize::try_from(len).unwrap_or(0), 0);
        file.read_exact(&mut body)?;
    }
    respond(stream, status, &headers, &body, close)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--print-env`: the environment the plugin engine's C++ is built in for the browser, as
    // `KEY=VALUE` lines, for a build that runs cargo itself (CI's clippy over the browser half).
    if args.iter().any(|a| a == "--print-env") {
        let zig = std::env::var("ZIG").unwrap_or_else(|_| "zig".to_owned());
        match luau_env(&zig) {
            Ok(env) => print!("{}", env_lines(&env)),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "dereth-web-dev [--dev] [--no-build | --build-only] [--port 8080] [--dat-dir <dir>] [--classic-dat-dir <dir>] [--auberean-dat-dir <dir>] [--server <ws(s)://url | host:port>] [--www <dir>] [--hub <url>]\n\n\
             Builds the web client into dereth/web/www/pkg and serves dereth/web/www on 127.0.0.1\n\
             (--build-only stops after the build). --dat-dir serves the retail data files from\n\
             that folder to the page (the four client_*.dat files, and portal.dat and cell.dat from\n\
             before Throne of Destiny when it holds them; --classic-dat-dir names another folder for\n\
             those two; --auberean-dat-dir an Asheron's Call 2 install); --server fills the page's server: a ws:// or wss:// URL as it is, a\n\
             host:port through dereth-web-relay on {RELAY_LISTEN}. --www serves a web client built\n\
             before from that folder, building nothing; --hub names another hub's world list (its\n\
             /v1/servers) in the page's address. --print-env prints the environment the plugin\n\
             engine's C++ is built in for the browser (zig's, from ZIG or the path), and stops."
        );
        return;
    }
    let options = parse_args(&args).unwrap_or_else(|e| {
        eprintln!("{e}");
        usage()
    });
    let ws = workspace();
    let www = options
        .www
        .clone()
        .unwrap_or_else(|| ws.join("dereth").join("web").join("www"));
    if !www.is_dir() {
        eprintln!(
            "{} is not here: there is no web client to serve",
            www.display()
        );
        std::process::exit(1);
    }
    if options.build {
        if let Err(e) = build(&ws, options.dev) {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
    if !options.serve {
        println!("built {}", www.display());
        return;
    }
    let canonical = |flag: &str, d: &PathBuf| {
        d.canonicalize().unwrap_or_else(|e| {
            eprintln!("{flag} {}: {e}", d.display());
            std::process::exit(1);
        })
    };
    let dats = DatDirs {
        later: options.dat_dir.as_ref().map(|d| canonical("--dat-dir", d)),
        classic: options
            .classic_dat_dir
            .as_ref()
            .map(|d| canonical("--classic-dat-dir", d)),
        auberean: options
            .auberean_dat_dir
            .as_ref()
            .map(|d| canonical("--auberean-dat-dir", d)),
    };

    let relay: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let url = match &options.server {
        Some(Server::Url(u)) => Some(u.clone()),
        Some(Server::Udp(addr)) => match start_relay(&ws, addr) {
            Ok(child) => {
                *relay
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(child);
                Some(format!("ws://{RELAY_LISTEN}/"))
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        None => None,
    };
    {
        let relay = Arc::clone(&relay);
        let _ = ctrlc::set_handler(move || {
            if let Some(mut child) = relay
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                let _ = child.kill();
                let _ = child.wait();
            }
            std::process::exit(0);
        });
    }

    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, options.port));
    let listener = TcpListener::bind(addr).unwrap_or_else(|e| {
        eprintln!("{addr}: {e}");
        std::process::exit(1);
    });
    let www = www.canonicalize().expect("www");
    println!(
        "serving {}{}",
        page_url(
            options.port,
            dats.later.is_some() || dats.classic.is_some(),
            url.as_deref(),
            options.hub.as_deref()
        ),
        [
            ("data files", options.dat_dir.as_ref()),
            ("older data files", options.classic_dat_dir.as_ref()),
        ]
        .iter()
        .filter_map(|(what, d)| d.map(|d| format!(" with the {what} in {}", d.display())))
        .collect::<String>()
    );
    for stream in listener.incoming().flatten() {
        let (www, dats) = (www.clone(), dats.clone());
        std::thread::spawn(move || {
            let _ = serve_one(stream, &www, &dats);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_websocket_url_is_used_as_it_is_and_an_address_goes_through_the_relay() {
        let o = parse_args(&args("--server wss://play.example.org/ws")).unwrap();
        assert_eq!(
            o.server,
            Some(Server::Url("wss://play.example.org/ws".to_owned()))
        );
        let o = parse_args(&args(
            "--server localhost:9000 --dev --port 8081 --classic-dat-dir old",
        ))
        .unwrap();
        assert_eq!(o.server, Some(Server::Udp("localhost:9000".to_owned())));
        assert!(o.dev && o.port == 8081);
        assert_eq!(o.classic_dat_dir, Some(PathBuf::from("old")));
        assert!(parse_args(&args("--server play.example.org")).is_err());
        assert!(parse_args(&args("--listen 0.0.0.0:8080")).is_err());
    }

    #[test]
    fn the_page_address_carries_the_data_source_the_server_and_another_hubs_list() {
        assert_eq!(page_url(8080, false, None, None), "http://127.0.0.1:8080/");
        assert_eq!(
            page_url(8080, true, Some("ws://127.0.0.1:9180/"), None),
            "http://127.0.0.1:8080/?dats=http&server=ws%3A%2F%2F127.0.0.1%3A9180%2F"
        );
        assert_eq!(
            page_url(
                8081,
                false,
                None,
                Some("https://dev-hub.example.org/v1/servers")
            ),
            "http://127.0.0.1:8081/?hub=https%3A%2F%2Fdev-hub.example.org%2Fv1%2Fservers"
        );
    }

    #[test]
    fn a_folder_built_before_is_served_as_it_is_and_nothing_is_built() {
        let o = parse_args(&args(
            "--www built --hub https://dev/v1/servers --port 8081",
        ))
        .unwrap();
        assert_eq!(o.www, Some(PathBuf::from("built")));
        assert!(!o.build && o.serve, "served, never built into");
        assert_eq!(o.hub.as_deref(), Some("https://dev/v1/servers"));
        assert!(
            parse_args(&args("--www built --build-only")).is_err(),
            "nothing to build"
        );
    }

    #[test]
    fn only_the_four_data_files_and_files_under_www_are_served() {
        let root = std::env::temp_dir().join(format!("web-dev-{}", std::process::id()));
        let (www, dats) = (root.join("www"), root.join("dats"));
        std::fs::create_dir_all(&www).unwrap();
        std::fs::create_dir_all(&dats).unwrap();
        std::fs::write(www.join("index.html"), "<p>").unwrap();
        std::fs::write(root.join("secret.txt"), "no").unwrap();
        let portal = dereth_dat::ModernDat::Portal;
        std::fs::write(portal.in_dir(&dats), "d").unwrap();
        std::fs::write(dats.join("other.dat"), "x").unwrap();
        let www = www.canonicalize().unwrap();
        let none = DatDirs::default();
        let later = DatDirs {
            later: Some(dats.clone()),
            ..DatDirs::default()
        };
        assert!(resolve(&www, &none, "/").is_some());
        assert!(resolve(&www, &none, "/index.html?x=1").is_some());
        assert!(resolve(&www, &none, "/../secret.txt").is_none());
        let url = format!("/dats/{}", portal.file_name());
        assert!(resolve(&www, &none, &url).is_none(), "no folder given");
        assert!(resolve(&www, &later, &url).is_some());
        assert!(resolve(&www, &later, "/dats/other.dat").is_none());
        assert!(resolve(&www, &later, "/dats/../secret.txt").is_none());
        // The older set's two files: from their own folder when one is named, else beside the
        // later ones, and only when they are there.
        let older = dereth_dat::ClassicDat::Portal;
        let older_url = format!("/dats/{}", older.file_name());
        assert!(
            resolve(&www, &later, &older_url).is_none(),
            "not beside them"
        );
        let classic = root.join("classic");
        std::fs::create_dir_all(&classic).unwrap();
        std::fs::write(older.in_dir(&classic), "o").unwrap();
        let both = DatDirs {
            later: Some(dats.clone()),
            classic: Some(classic.clone()),
            ..DatDirs::default()
        };
        assert_eq!(
            resolve(&www, &both, &older_url),
            Some(older.in_dir(&classic))
        );
        std::fs::write(older.in_dir(&dats), "o").unwrap();
        assert_eq!(resolve(&www, &later, &older_url), Some(older.in_dir(&dats)));
        // An Asheron's Call 2 install, from its own folder, and only its data files.
        let install = root.join("install");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("portal.dat"), "p").unwrap();
        std::fs::write(install.join("secret.dat"), "s").unwrap();
        let ac2 = DatDirs {
            auberean: Some(install.clone()),
            ..DatDirs::default()
        };
        assert!(resolve(&www, &later, "/auberean-dats/portal.dat").is_none());
        assert_eq!(
            resolve(&www, &ac2, "/auberean-dats/portal.dat"),
            Some(install.join("portal.dat"))
        );
        assert!(resolve(&www, &ac2, "/auberean-dats/secret.dat").is_none());
        assert!(resolve(&www, &ac2, "/auberean-dats/../secret.txt").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_folders_to_hide_are_passed_as_the_webassembly_targets_compiler_flags() {
        let flags = vec![
            r"--remap-path-prefix=C:\Users\me\.cargo=/cargo".to_owned(),
            "--remap-path-prefix=/home/me/.rustup/toolchains/stable=/rustc".to_owned(),
        ];
        assert_eq!(
            target_rustflags(&flags),
            r"target.wasm32-unknown-unknown.rustflags=['--remap-path-prefix=C:\Users\me\.cargo=/cargo', '--remap-path-prefix=/home/me/.rustup/toolchains/stable=/rustc']"
        );
        assert_eq!(
            target_rustflags(&[]),
            "target.wasm32-unknown-unknown.rustflags=[]"
        );
    }

    fn var<'a>(vars: &'a [(String, String)], name: &str) -> &'a str {
        vars.iter()
            .find(|(k, _)| k == name)
            .map_or("", |(_, v)| v.as_str())
    }

    #[test]
    fn zig_0_15_names_its_library_folder_in_its_zon_env() {
        let text = ".{\n    .zig_exe = \"C:\\\\z\\\\zig.exe\",\n    .lib_dir = \"C:\\\\z\\\\lib\",\n    \
                    .std_dir = \"C:\\\\z\\\\lib\\\\std\",\n    .version = \"0.15.2\",\n    .env = .{\n        \
                    .ZIG_LIB_DIR = null,\n    },\n}\n";
        assert_eq!(zig_env_lib_dir("zig", text), Ok(PathBuf::from(r"C:\z\lib")));
        let dev = "{\n \"lib_dir\": \"/opt/zig/lib\",\n \"version\": \"0.16.0-dev.1+abc\"\n}\n";
        assert_eq!(
            zig_env_lib_dir("zig", dev),
            Ok(PathBuf::from("/opt/zig/lib"))
        );
    }

    #[test]
    fn an_older_zig_is_refused_by_its_version_with_how_to_install_a_newer_one() {
        let text = "{\n \"zig_exe\": \"/usr/bin/zig\",\n \"lib_dir\": \"/usr/lib/zig\",\n \
                    \"std_dir\": \"/usr/lib/zig/std\",\n \"version\": \"0.14.1\"\n}\n";
        let e = zig_env_lib_dir("zig", text).expect_err("0.14 is too old");
        assert!(
            e.contains("zig 0.14.1") && e.contains("0.15 or later"),
            "{e}"
        );
        assert!(
            e.contains("winget install --exact --id zig.zig") && e.contains("brew install zig"),
            "{e}"
        );
    }

    #[test]
    fn a_missing_zig_says_how_to_install_it() {
        let e = zig_lib_dir("C:/no/such/zig.exe").expect_err("no zig there");
        assert!(e.contains("winget install --exact --id zig.zig"), "{e}");
        assert!(e.contains("name it with ZIG"), "{e}");
    }

    #[test]
    fn zig_named_with_its_exe_is_run_without_it_so_its_command_word_is_kept() {
        for (named, run) in [
            (r"C:\tools\zig\zig.exe", r"C:\tools\zig\zig"),
            ("C:/tools/zig/ZIG.EXE", "C:/tools/zig/ZIG"),
            ("zig", "zig"),
            ("/usr/local/bin/zig", "/usr/local/bin/zig"),
        ] {
            let vars = luau_vars(named, Path::new("lib"));
            assert_eq!(
                var(&vars, "CXX_wasm32_unknown_unknown"),
                format!("{run} clang")
            );
            assert_eq!(
                var(&vars, "CC_wasm32_unknown_unknown"),
                format!("{run} clang")
            );
            assert_eq!(var(&vars, "AR_wasm32_unknown_unknown"), format!("{run} ar"));
            assert_eq!(
                var(&vars, "ZIG"),
                named,
                "the engine's own build runs zig as named"
            );
        }
    }

    /// `--print-env` gives a build that runs cargo itself the same environment: one `KEY=VALUE`
    /// line for each variable, each value on its line whole.
    #[test]
    fn the_printed_environment_is_every_variable_on_a_line_of_its_own() {
        let vars = luau_vars("zig", Path::new("lib"));
        let lines: Vec<String> = env_lines(&vars).lines().map(str::to_owned).collect();
        assert_eq!(lines.len(), vars.len());
        for (k, v) in &vars {
            assert!(lines.contains(&format!("{k}={v}")), "{k}");
        }
    }

    /// The include folders are one list in the platform's own form, which Luau's build splits
    /// with `std::env::split_paths`: each folder comes back whole, on every system.
    #[test]
    fn the_include_folders_split_back_into_each_folder_on_this_system() {
        let vars = luau_vars("zig", Path::new("lib"));
        let dirs: Vec<PathBuf> = std::env::split_paths(var(&vars, "LUAU_INCLUDE_DIRS")).collect();
        assert_eq!(dirs.len(), 7, "{dirs:?}");
        assert!(dirs.iter().all(|d| d.starts_with("lib")), "{dirs:?}");
    }

    #[test]
    fn the_plugin_engine_is_built_for_the_browser_without_its_assertions() {
        let vars = luau_vars("zig", Path::new("lib"));
        assert!(
            var(&vars, "LUAU_CXXFLAGS")
                .split_whitespace()
                .any(|f| f == "-DNDEBUG"),
            "{vars:?}"
        );
    }

    #[test]
    fn the_horizon_art_is_copied_beside_the_module_in_place_of_what_was_there() {
        let root = std::env::temp_dir().join(format!("web-dev-horizon-{}", std::process::id()));
        let (from, to) = (root.join("pieces"), root.join("pkg").join("horizon"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("manifest.json"), "{}").unwrap();
        std::fs::write(from.join("atlas-1-0.png"), "png").unwrap();
        std::fs::write(to.join("atlas-9-0.png"), "gone").unwrap();
        copy_horizon_art(&from, &to).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&to)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["atlas-1-0.png", "manifest.json"]);
        assert_eq!(std::fs::read(to.join("manifest.json")).unwrap(), b"{}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_launchers_art_is_copied_as_the_front_page_wears_it_and_ignored_where_it_lands() {
        let root = std::env::temp_dir().join(format!("web-dev-launcher-{}", std::process::id()));
        let (from, to) = (root.join("assets"), root.join("www").join("assets"));
        for dir in [
            "background/dereth",
            "background/auberean",
            "emblem",
            "fonts",
            "portal",
        ] {
            std::fs::create_dir_all(from.join(dir)).unwrap();
        }
        for file in [
            "background/dereth/b.webp",
            "background/dereth/a.webp",
            "background/auberean/c.webp",
            "emblem/dereth.webp",
            "emblem/network.webp",
            "emblem/lyceum.webp",
            "fonts/Cinzel-var.ttf",
            "fonts/OFL-Cinzel.txt",
            "portal/dereth-ring.webp",
        ] {
            std::fs::write(from.join(file), file).unwrap();
        }
        std::fs::create_dir_all(to.join("old")).unwrap();
        std::fs::write(to.join("old").join("gone.webp"), "gone").unwrap();
        copy_launcher_art(&from, &to).unwrap();
        let mut copied = Vec::new();
        let mut walk = vec![to.clone()];
        while let Some(dir) = walk.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk.push(p);
                } else {
                    let rel = p
                        .strip_prefix(&to)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    copied.push(rel);
                }
            }
        }
        copied.sort();
        assert_eq!(
            copied,
            [
                ".gitignore",
                "background/auberean/c.webp",
                "background/dereth/a.webp",
                "background/dereth/b.webp",
                "backgrounds.json",
                "emblem/dereth.webp",
                "emblem/network.webp",
                "fonts/Cinzel-var.ttf",
                "fonts/OFL-Cinzel.txt",
                "portal/dereth-ring.webp",
            ]
        );
        assert_eq!(
            std::fs::read_to_string(to.join("backgrounds.json")).unwrap(),
            r#"{"dereth":["dereth/a.webp","dereth/b.webp"],"auberean":["auberean/c.webp"]}"#
        );
        assert_eq!(
            std::fs::read_to_string(to.join(".gitignore")).unwrap(),
            "*\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_launchers_page_is_copied_beside_the_web_pages_files_and_ignored_where_it_lands() {
        let root = std::env::temp_dir().join(format!("web-launcher-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("ui"), root.join("www"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        for file in LAUNCHER_PAGE_FILES
            .iter()
            .map(|(source, _)| *source)
            .chain(["demo.js"])
        {
            std::fs::write(from.join(file), file).unwrap();
        }
        // The web page's own shell stays: the launcher's lands under a name of its own.
        std::fs::write(to.join("index.html"), "the web page's").unwrap();
        copy_launcher_page(&from, &to).unwrap();
        let read = |name: &str| std::fs::read_to_string(to.join(name)).unwrap();
        assert_eq!(read("app.js"), "app.js");
        assert_eq!(read("style.css"), "style.css");
        assert_eq!(read("launcher.html"), "index.html");
        assert_eq!(read("index.html"), "the web page's");
        assert!(
            !to.join("demo.js").exists(),
            "the demo stays the launcher's"
        );
        let ignored = read(".gitignore");
        let ignored: Vec<&str> = ignored.lines().collect();
        assert_eq!(ignored[0], "/.gitignore");
        assert_eq!(ignored.len(), LAUNCHER_PAGE_FILES.len() + 1);
        assert!(ignored.contains(&"/app.js") && ignored.contains(&"/launcher.html"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_launchers_page_the_runner_copies_is_there() {
        for (source, _) in LAUNCHER_PAGE_FILES {
            assert!(workspace().join(LAUNCHER_PAGE).join(source).is_file());
        }
    }

    /// The launcher's page is several scripts that call each other, so the web page brings every one
    /// its shell names, the demo's stand-in aside, and loads them as the shell does.
    #[test]
    fn every_script_of_the_launchers_page_is_brought_to_the_web_page() {
        let shell = std::fs::read_to_string(workspace().join(LAUNCHER_PAGE).join("index.html"))
            .expect("the launcher's shell");
        let scripts: Vec<&str> = shell
            .split("<script src=\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .filter(|name| *name != "demo.js")
            .collect();
        assert!(scripts.len() > 1, "{scripts:?}");
        for script in scripts {
            assert!(
                LAUNCHER_PAGE_FILES.contains(&(script, script)),
                "{script} is not brought"
            );
        }
        let host = std::fs::read_to_string(workspace().join("dereth/web/www/host.js"))
            .expect("the web page's host");
        assert!(host.contains("shell.querySelectorAll('script[src]')"));
    }

    #[test]
    fn the_art_the_runner_copies_is_the_horizon_interface_s() {
        assert!(workspace()
            .join(HORIZON_ART)
            .join("manifest.json")
            .is_file());
    }

    #[test]
    fn a_byte_range_is_served_as_asked_and_a_bad_one_refused() {
        assert_eq!(range(None, 10), Ok(None));
        assert_eq!(range(Some("bytes=2-5"), 10), Ok(Some((2, 5))));
        assert_eq!(range(Some("bytes=2-"), 10), Ok(Some((2, 9))));
        assert_eq!(range(Some("bytes=8-100"), 10), Ok(Some((8, 9))));
        assert_eq!(range(Some("bytes=10-12"), 10), Err(()));
        assert_eq!(range(Some("bytes=5-2"), 10), Err(()));
    }

    /// One answer read off `reader`: its status line, its headers and its body.
    fn answer_on(reader: &mut impl BufRead) -> (String, Vec<String>, Vec<u8>) {
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            headers.push(line.trim().to_owned());
        }
        let length: usize = headers
            .iter()
            .find_map(|h| h.strip_prefix("Content-Length: "))
            .map_or(0, |n| n.parse().unwrap());
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).unwrap();
        (status.trim().to_owned(), headers, body)
    }

    /// The worker's development reader makes thousands of small ranged reads; a connection stays
    /// open after each answer for the next one, so they share it, and it closes when the client
    /// asks. An answer that is not found says how long it is, so the connection goes on after it.
    #[test]
    fn a_connection_stays_open_for_the_next_read_until_the_client_asks_to_close_it() {
        let root = std::env::temp_dir().join(format!("web-dev-keep-{}", std::process::id()));
        let (www, dats) = (root.join("www"), root.join("dats"));
        std::fs::create_dir_all(&www).unwrap();
        std::fs::create_dir_all(&dats).unwrap();
        let portal = dereth_dat::ModernDat::Portal;
        let bytes: Vec<u8> = (0..=255).collect();
        std::fs::write(portal.in_dir(&dats), &bytes).unwrap();
        let www = www.canonicalize().unwrap();
        let later = DatDirs {
            later: Some(dats),
            ..DatDirs::default()
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_one(stream, &www, &later)
        });

        let mut client = TcpStream::connect(at).unwrap();
        let mut reader = BufReader::new(client.try_clone().unwrap());
        let url = format!("/dats/{}", portal.file_name());
        let ask = |client: &mut TcpStream, range: &str, last: bool| {
            let close = if last { "Connection: close\r\n" } else { "" };
            write!(
                client,
                "GET {url} HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes={range}\r\n{close}\r\n"
            )
            .unwrap();
        };
        for (range, want) in [("0-15", 0..16), ("200-255", 200..256), ("16-31", 16..32)] {
            ask(&mut client, range, false);
            let (status, headers, body) = answer_on(&mut reader);
            assert_eq!(status, "HTTP/1.1 206 Partial Content");
            assert!(headers.iter().any(|h| h == "Connection: keep-alive"));
            assert_eq!(body, bytes[want]);
        }
        write!(client, "GET /missing HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let (status, _, body) = answer_on(&mut reader);
        assert_eq!(
            (status.as_str(), body.as_slice()),
            ("HTTP/1.1 404 Not Found", &b"not found\n"[..])
        );
        ask(&mut client, "32-47", true);
        let (status, headers, body) = answer_on(&mut reader);
        assert_eq!(status, "HTTP/1.1 206 Partial Content");
        assert!(headers.iter().any(|h| h == "Connection: close"));
        assert_eq!(body, bytes[32..48]);
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "closed after the last answer");
        server.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
