//! Name the commit the library is built from, as `DERETH_BUILD_COMMIT`: the one a release build
//! is handed, else the checkout's `HEAD`, else `unknown`. The host's log names it first, and the
//! library exports it as `build` for the launcher to read from the file.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=DERETH_BUILD_COMMIT");
    if std::env::var_os("DERETH_BUILD_COMMIT").is_some() {
        return;
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let git = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(here)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (out.status.success() && !text.is_empty()).then_some(text)
    };
    let Some(commit) = git(&["rev-parse", "--short=12", "HEAD"]) else {
        println!("cargo:rustc-env=DERETH_BUILD_COMMIT=unknown");
        return;
    };
    // `HEAD`, its log (written whenever `HEAD` moves, a commit on its branch too), the branch it
    // names and the packed branches, where each is a file.
    let branch = git(&["symbolic-ref", "-q", "HEAD"]);
    for name in ["HEAD", "logs/HEAD", "packed-refs"]
        .into_iter()
        .map(str::to_owned)
        .chain(branch)
    {
        if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
            let path = here.join(path);
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    println!("cargo:rustc-env=DERETH_BUILD_COMMIT={commit}");
}
