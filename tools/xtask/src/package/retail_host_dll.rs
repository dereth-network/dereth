//! Asheron's Call's retail host library, `dereth_plugin_host_retail.dll`, which the launcher's
//! Windows packages carry beside the launcher (`package launcher`, `package dereth` and
//! `package auberean`): the launcher starts the retail client with it loaded.
//!
//! ```text
//! cargo xtask package retail-host-dll [--out <dir>] [--allow-dirty]
//! ```
//!
//! **Built on Windows only.** The retail client is a 32-bit Windows program, so the library is
//! `i686-pc-windows-msvc`, with the C runtime linked in, built with the release environment the
//! launcher is built with. Only a Windows host links it. `package retail-host-dll` builds and
//! checks it and writes it to `<dir>` (`<target dir>/package/retail-host-dll` by default); a
//! launcher package takes that file with `--retail-host-dll <file>` (or [`ENV`]), and a Windows
//! host that is given none builds it itself. The launcher's release workflow builds it once, on
//! Windows, beside the friends library ([`super::friends_dll`]).
//!
//! **The check.** A 32-bit x86 Windows DLL that imports no Visual C++ runtime and exports the
//! host's `start`.
//!
//! **No starter.** The launcher links the start itself; the starter program is the live
//! harness's, and no package carries it.
//!
//! **In a working build.** `cargo xtask build` on Windows, for Asheron's Call (`--game dereth` or
//! both games), and so `cargo xtask run`, builds it too, in release, where a launcher built in the
//! checkout looks for it (`<target dir>/i686-pc-windows-msvc/release`), so a retail start runs the
//! host of the tree just built ([`build_for_checkout`]).

use std::path::{Path, PathBuf};

use super::dereth::{self, copy, mkdir, run_in};
use super::headers;
use super::targets::{self, Os};
use super::{read, sha256_hex, BuildFacts};
use crate::util::{target_dir, workspace_root};

/// The library's file name, as cargo writes it and beside the launcher.
pub const FILE: &str = dereth_retail_start::HOST_LIBRARY;

/// Its package.
pub const PACKAGE: &str = "dereth-plugin-host-retail";

/// The target it is built for: the retail client's.
pub const TRIPLE: &str = "i686-pc-windows-msvc";

/// The variable naming a library already built, for a host that cannot build one.
pub const ENV: &str = "DERETH_RETAIL_HOST_DLL";

pub const USAGE: &str = "usage: cargo xtask package retail-host-dll [--out <dir>] [--allow-dirty]";

/// The header check: a 32-bit x86 Windows DLL that imports no Visual C++ runtime and exports
/// `start`. What it read, or what is wrong.
pub fn check(bytes: &[u8]) -> Result<String, Vec<String>> {
    let pe = headers::parse_pe(bytes).map_err(|e| vec![e])?;
    let mut problems = Vec::new();
    let start = dereth_retail_start::pe::start_offset(bytes);
    if let Err(why) = &start {
        problems.push(why.clone());
    }
    let runtime: Vec<&str> = pe
        .imports
        .iter()
        .filter(|i| headers::is_c_runtime_dll(i))
        .map(String::as_str)
        .collect();
    if !runtime.is_empty() {
        problems.push(format!(
            "imports the Visual C++ runtime ({}); the C runtime must be linked statically \
             (+crt-static)",
            runtime.join(", ")
        ));
    }
    match start {
        Ok(at) if problems.is_empty() => Ok(format!(
            "PE32 i386 DLL, start at {at:#x}; imports {}",
            pe.imports.join(", ")
        )),
        _ => Err(problems),
    }
}

/// Why this host cannot have the library for a Windows package, if it cannot: one is given
/// (`given`, or [`ENV`]), or this host is Windows with the target installed.
pub fn refusal(given: Option<&Path>, host: &targets::Host) -> Option<String> {
    if given.is_some() || std::env::var_os(ENV).is_some_and(|v| !v.is_empty()) {
        return None;
    }
    if host.os != Some(Os::Windows) {
        return Some(format!(
            "a Windows launcher package carries the retail host library ({FILE}), which only a \
             Windows host builds: build it there with `cargo xtask package retail-host-dll`, then \
             pass --retail-host-dll <file> (or set {ENV})"
        ));
    }
    match &host.installed {
        Some(installed) if !installed.iter().any(|t| t == TRIPLE) => Some(format!(
            "the retail host library ({FILE}) is built for {TRIPLE}, which is not installed: \
             `rustup target add {TRIPLE}`"
        )),
        _ => None,
    }
}

/// The library for a package, checked and staged in `stage`: the one given (`given`, or
/// [`ENV`]), else built here.
pub fn find(
    ws: &Path,
    facts: &BuildFacts,
    given: Option<&Path>,
    stage: &Path,
) -> Result<PathBuf, String> {
    let given = given.map(Path::to_path_buf).or_else(|| {
        std::env::var_os(ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    });
    let from = match given {
        Some(file) => file,
        None => build(ws, facts)?,
    };
    let bytes = read(&from)?;
    let described = check(&bytes).map_err(|problems| {
        format!(
            "the header check refused {}:\n  {}",
            from.display(),
            problems.join("\n  ")
        )
    })?;
    println!("  {FILE}: {described}; sha256 {}", sha256_hex(&bytes));
    mkdir(stage)?;
    let staged = stage.join(FILE);
    copy(&from, &staged)?;
    Ok(staged)
}

/// Build the library with the release environment (the C runtime linked in, local paths
/// remapped, no link time): where cargo wrote it.
fn build(ws: &Path, facts: &BuildFacts) -> Result<PathBuf, String> {
    let windows = targets::find_dereth("x86_64-pc-windows-msvc")?;
    let mut env = dereth::build_env(ws, facts, windows);
    for (k, v) in &mut env {
        if k == "DERETH_BUILD_TARGET" {
            TRIPLE.clone_into(v);
        }
    }
    run_in(
        ws,
        "cargo",
        &[
            "build",
            "--locked",
            "--release",
            "-p",
            PACKAGE,
            "--lib",
            "--target",
            TRIPLE,
        ],
        &env,
        &[],
    )
    .map_err(|e| format!("{e}; is {TRIPLE} installed? `rustup target add {TRIPLE}`"))?;
    Ok(target_dir().join(TRIPLE).join("release").join(FILE))
}

/// After `cargo xtask build` on Windows: the library built in release for [`TRIPLE`] with the C
/// runtime linked in, and checked, where a launcher built in the checkout looks for it. Where it
/// is.
pub fn build_for_checkout() -> Result<PathBuf, String> {
    if let Some(why) = refusal(None, &super::host()) {
        return Err(why);
    }
    let env = [(
        "CARGO_ENCODED_RUSTFLAGS".to_owned(),
        "-Ctarget-feature=+crt-static".to_owned(),
    )];
    run_in(
        &workspace_root(),
        "cargo",
        &[
            "build",
            "--release",
            "-p",
            PACKAGE,
            "--lib",
            "--target",
            TRIPLE,
        ],
        &env,
        &[],
    )?;
    let built = checkout_library(&target_dir());
    let described = check(&read(&built)?).map_err(|problems| {
        format!(
            "the header check refused {}:\n  {}",
            built.display(),
            problems.join("\n  ")
        )
    })?;
    println!("  {FILE}: {described}");
    Ok(built)
}

/// Where the build for the checkout's launcher is, in the target directory `target`.
pub(super) fn checkout_library(target: &Path) -> PathBuf {
    target.join(TRIPLE).join("release").join(FILE)
}

/// `cargo xtask package retail-host-dll ...` (the arguments after `retail-host-dll`).
pub fn package(args: &[String]) -> i32 {
    let mut out = None;
    let mut allow_dirty = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => match it.next() {
                Some(v) => out = Some(PathBuf::from(v)),
                None => {
                    eprintln!("--out needs a value\n{USAGE}");
                    return 2;
                }
            },
            "--allow-dirty" => allow_dirty = true,
            other => {
                eprintln!("unexpected argument `{other}`\n{USAGE}");
                return 2;
            }
        }
    }
    let ws = workspace_root();
    let result = (|| {
        if let Some(why) = refusal(None, &super::host()) {
            return Err(why);
        }
        let facts = dereth::launcher_facts(&ws, allow_dirty)?;
        let dir = out.unwrap_or_else(|| target_dir().join("package").join("retail-host-dll"));
        mkdir(&dir)?;
        find(&ws, &facts, None, &dir)
    })();
    match result {
        Ok(file) => {
            println!("\npackage: done; the library is {}", file.display());
            0
        }
        Err(e) => {
            eprintln!("\npackage: FAILED\n{e}");
            1
        }
    }
}
