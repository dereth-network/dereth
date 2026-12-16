//! The `plugin-conformance` command.
//!
//! ```text
//! dereth-plugin-conformance run [options] -- <host command and its arguments, one {endpoint}>
//! dereth-plugin-conformance run [options] --host-endpoint <endpoint file>
//! dereth-plugin-conformance list [--cases <folder>] [--profile <a,b>]
//! dereth-plugin-conformance check <report.json> [--cases <folder>] [--claims <claims.toml>]
//! ```
//!
//! A host the runner starts is handed the path of the endpoint file to write where its command
//! says `{endpoint}`: `-- dereth-headless --conformance {endpoint}`.
//!
//! `run` options: `--cases <folder>` (the cases' folder: `docs/plugins/conformance` where the
//! working folder has it, else the one in the tree the runner was built from),
//! `--profile <a,b>` (the profiles to run; the host's claimed ones by default), `--case
//! <profile/name or profile/*>` (again for more), `--out <report.json>`, `--summary <report.txt>`
//! (the summary is printed as well), `--hang-limit <seconds>` (a guard against a host that hangs,
//! 600 by default; never what decides a case), `--fresh-host` (a host started anew for each case,
//! with a host command), and `--claims <claims.toml>` (the host's claims: their profiles are run
//! unless `--profile` names others, and the run passes where its report backs them, a claimed
//! profile left incomplete only for what they say the fixture lacks). `check`
//! reads a report back and checks it against the suite, and against the claims when given,
//! running nothing. Each exits 0 when all is well, 1 when it is not, and 2 for a mistake in the
//! command.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use crate::case::{case_dirs, profiles, read_case_as_is};
use crate::report::{run_suite, Options, Report};
use crate::run::Fixture;
use crate::socket::{FreshHost, SocketFixture, START_WAIT};
use crate::verify::Claims;

const USAGE: &str =
    "usage: dereth-plugin-conformance run [--cases DIR] [--profile A,B] [--case ID]... \
[--out FILE] [--summary FILE] [--hang-limit SECONDS] [--claims FILE] \
(--host-endpoint FILE | [--fresh-host] -- HOST COMMAND... {endpoint} ...)
       dereth-plugin-conformance list [--cases DIR] [--profile A,B]
       dereth-plugin-conformance check REPORT [--cases DIR] [--claims FILE]";

/// Run the command with `args` (without the program's name): its exit code.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    match command(args) {
        Ok(code) => code,
        Err(Usage(why)) => {
            eprintln!("{why}\n{USAGE}");
            2
        }
    }
}

struct Usage(String);

#[allow(clippy::too_many_lines)] // the options, then one arm a command
fn command(args: &[String]) -> Result<i32, Usage> {
    let (verb, rest) = args
        .split_first()
        .ok_or_else(|| Usage("no command".to_owned()))?;
    let (opts, host_cmd) = match rest.iter().position(|a| a == "--") {
        Some(i) => (&rest[..i], rest[i + 1..].to_vec()),
        None => (rest, Vec::new()),
    };
    let mut cases = PathBuf::from(crate::CASES_DIR);
    if !cases.is_dir() {
        cases = crate::built_suite();
    }
    let mut options = Options::default();
    let mut out = None;
    let mut summary = None;
    let mut endpoint = None;
    let mut hang = Duration::from_secs(600);
    let mut claims = None;
    let mut fresh = false;
    let mut report = None;
    let mut it = opts.iter();
    while let Some(o) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| Usage(format!("{o} takes a value")))
        };
        match o.as_str() {
            "--cases" => cases = PathBuf::from(value()?),
            "--profile" => {
                options.profiles = Some(value()?.split(',').map(str::to_owned).collect());
            }
            "--case" => options.cases.push(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--summary" => summary = Some(PathBuf::from(value()?)),
            "--host-endpoint" => endpoint = Some(PathBuf::from(value()?)),
            "--claims" => claims = Some(PathBuf::from(value()?)),
            "--fresh-host" => fresh = true,
            path if verb == "check" && report.is_none() && !path.starts_with("--") => {
                report = Some(PathBuf::from(path));
            }
            "--hang-limit" => {
                let s = value()?;
                hang = Duration::from_secs(
                    s.parse()
                        .map_err(|_| Usage(format!("--hang-limit {s}: whole seconds")))?,
                );
            }
            other => return Err(Usage(format!("no option {other}"))),
        }
    }
    let claims = match claims.map(|p| Claims::read(&p)) {
        None => None,
        Some(Ok(c)) => Some(c),
        Some(Err(e)) => {
            eprintln!("{e}");
            return Ok(1);
        }
    };
    match verb.as_str() {
        "list" => Ok(list(&cases, options.profiles.as_deref())),
        "check" => {
            let path = report.ok_or_else(|| Usage("check takes a report".to_owned()))?;
            Ok(check(&path, &cases, claims.as_ref()))
        }
        "run" => {
            if options.profiles.is_none() {
                options.profiles = claims.as_ref().map(|c| c.profiles.clone());
            }
            let fixture: Result<Box<dyn Fixture>, String> = match (endpoint, host_cmd.is_empty()) {
                (Some(file), true) if !fresh => SocketFixture::attach(&file).map(|mut f| {
                    f.set_hang_limit(Some(hang));
                    Box::new(f) as Box<dyn Fixture>
                }),
                (None, false) if fresh => Ok(Box::new(FreshHost::new(host_cmd, Some(hang)))),
                (None, false) => SocketFixture::start(&host_cmd, START_WAIT).map(|mut f| {
                    f.set_hang_limit(Some(hang));
                    Box::new(f) as Box<dyn Fixture>
                }),
                _ => {
                    return Err(Usage(
                        "run takes a host command after -- or --host-endpoint, not both \
                         (--fresh-host only with a command)"
                            .to_owned(),
                    ))
                }
            };
            let mut fixture = match fixture {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("the host: {e}");
                    return Ok(1);
                }
            };
            let report = match run_suite(fixture.as_mut(), &cases, &options) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("{e}");
                    return Ok(1);
                }
            };
            drop(fixture);
            let mut text = report.summary();
            let unbacked = claims
                .as_ref()
                .map(|c| c.problems(&report))
                .unwrap_or_default();
            for p in &unbacked {
                let _ = writeln!(text, "CLAIM {p}");
            }
            if let (Some(c), true) = (&claims, unbacked.is_empty()) {
                let _ = writeln!(text, "the claims are backed: {}", c.profiles.join(", "));
            }
            let _ = std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes());
            let mut wrote = Ok(());
            if let Some(path) = out {
                let json = serde_json::to_string_pretty(&report.json()).unwrap_or_default();
                wrote = wrote.and(std::fs::write(&path, json + "\n"));
            }
            if let Some(path) = summary {
                wrote = wrote.and(std::fs::write(&path, &text));
            }
            if let Err(e) = wrote {
                eprintln!("the report: {e}");
                return Ok(1);
            }
            let passes = claims
                .as_ref()
                .map_or_else(|| report.passes(), |c| c.run_passes(&report));
            Ok(i32::from(!passes))
        }
        other => Err(Usage(format!("no command {other}"))),
    }
}

/// Check the report at `path` against the suite and the claims: each problem printed, 0 when there
/// is none.
fn check(path: &std::path::Path, suite: &std::path::Path, claims: Option<&Claims>) -> i32 {
    let report = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string()))
        .and_then(|v| Report::from_json(&v));
    let report = match report {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return 1;
        }
    };
    let mut problems = report.problems(suite);
    if let Some(c) = claims {
        problems.extend(
            c.problems(&report)
                .into_iter()
                .map(|p| format!("claim: {p}")),
        );
    }
    for p in &problems {
        println!("{p}");
    }
    if problems.is_empty() {
        println!(
            "{}: whole and true for {} ({}){}",
            path.display(),
            suite.display(),
            report.suite_hash,
            if claims.is_some() {
                ", and it backs the claims"
            } else {
                ""
            }
        );
    }
    i32::from(!problems.is_empty())
}

/// Print each case of the suite (of the profiles asked): its id, its version since, and what it
/// needs; an unsound case says what is wrong with it.
fn list(suite: &std::path::Path, asked: Option<&[String]>) -> i32 {
    use std::io::Write as _;
    let mut code = 0;
    let mut out = std::io::stdout().lock();
    // A reader that stops reading (`| head`) ends the listing, quietly.
    macro_rules! say {
        ($($a:tt)*) => {
            if writeln!(out, $($a)*).is_err() {
                return code;
            }
        };
    }
    let all = match profiles(suite) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    for profile in all {
        if asked.is_some_and(|a| !a.contains(&profile)) {
            continue;
        }
        for dir in case_dirs(suite, &profile).unwrap_or_default() {
            match read_case_as_is(&dir) {
                Ok(c) => {
                    let problems = c.problems();
                    if let (Some(h), true) = (&c.header, problems.is_empty()) {
                        say!("{}\t{}\t{}", c.id(), h.since, h.needs.join(" "));
                    } else {
                        code = 1;
                        say!("{}\tUNSOUND\t{}", c.id(), problems.join("; "));
                    }
                }
                Err(e) => {
                    code = 1;
                    say!("{}\tUNSOUND\t{e}", dir.display());
                }
            }
        }
    }
    code
}
