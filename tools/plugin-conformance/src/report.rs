//! Running the suite on a host: which cases it runs, and the report of how each went.

use std::path::Path;
use std::time::Instant;

use serde_json::{json, Value};

use crate::case::{case_dirs, profiles, read_case, Case, Scenario};
use crate::run::{run_case_in, AnyWorld, Description, Fixture, Verdict};

/// What of the suite to run.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The profiles to run; the host's claimed ones when `None`.
    pub profiles: Option<Vec<String>>,
    /// The cases to run, each `profile/name` or `profile/*`; every case of the profiles when empty.
    pub cases: Vec<String>,
}

/// Whether a case is run on a host, and why not.
///
/// In order, the first rule that applies decides: a case pinning an API version newer than the
/// host's is skipped, and one whose behavior a version the host implements has retired; one
/// for another game; one whose plugin requires a capability the host does not offer, unless what
/// it expects is that refusal (`status = "absent"`) or it sets up what the host offers itself
/// (`api`, `extensions`, `later`, `audio` or `retail_ui` in its `[host]`); one expecting that
/// refusal on a host that offers everything its plugin requires; one
/// needing what the host's fixture lacks ([`Verdict::Lacks`]). Every other case runs.
#[must_use]
pub fn select(case: &Case, host: &Description) -> Option<Verdict> {
    let h = case.header.as_ref()?;
    if !host.api.covers(h.since) {
        return Some(Verdict::Skip(format!(
            "newer than the host: since {}",
            h.since
        )));
    }
    if let Some(until) = h.until {
        if !until.covers(host.api) {
            return Some(Verdict::Skip(format!("retired: until {until}")));
        }
    }
    if h.game != "any" && h.game != host.game {
        return Some(Verdict::Skip(format!("for {}", h.game)));
    }
    let refusal = case.expect.get("status").and_then(Value::as_str) == Some("absent");
    let offers_own = OFFERING_KEYS.iter().any(|k| case.host.contains_key(*k));
    let required = required(case);
    if !refusal && !offers_own {
        if let Some(c) = required.iter().find(|c| !host.offers(c)) {
            return Some(Verdict::Skip(format!("not offered: {c}")));
        }
    }
    // A case whose expectation is the refusal of a plugin requiring what the host lacks pins
    // nothing on a host that offers all of it.
    if refusal && !offers_own && !required.is_empty() && required.iter().all(|c| host.offers(c)) {
        return Some(Verdict::Skip(format!(
            "offered: {}, whose lack the case is about",
            required.join(", ")
        )));
    }
    if let Some(need) = h.needs.iter().find(|n| !host.supports(n)) {
        return Some(Verdict::Lacks(need.clone()));
    }
    None
}

/// The keys of a case's `[host]` that set up what the host offers: the API version it claims,
/// its extensions, what it takes as added later, its sound and the game's own panels. A case with
/// one sets its host up itself, so a capability its plugin requires is not looked for in the
/// host's own description; one with only other keys (`also`, `policy`, `store_quota`) is held to it.
const OFFERING_KEYS: &[&str] = &["api", "extensions", "later", "audio", "retail_ui"];

/// The capabilities the case's plugin requires (`[capabilities] required`).
fn required(case: &Case) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(case.dir.join("plugin.toml")) else {
        return Vec::new();
    };
    let Ok(t) = toml::from_str::<toml::Table>(&text) else {
        return Vec::new();
    };
    t.get("capabilities")
        .and_then(|c| c.get("required"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// How one case went.
#[derive(Debug, Clone)]
pub struct CaseRecord {
    /// The case, `profile/name`.
    pub case: String,
    /// Its profile.
    pub profile: String,
    /// The API version since which it pins its behavior.
    pub since: Option<String>,
    /// What it needs of a host.
    pub needs: Vec<String>,
    /// The world it runs in on this host ([`world_of`]): `scripted`, `live`, `pregame` or
    /// `replay`, or none for the host's frames alone.
    pub world: Option<String>,
    /// How it went.
    pub verdict: Verdict,
    /// The seconds it took, by the wall clock: for the report alone, never a verdict.
    pub wall_s: f64,
}

/// What a host's run of a profile says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileVerdict {
    /// Every case it ran passed, and none was left out for what the fixture lacks.
    Passes,
    /// A case failed, or the host failed on one.
    Fails,
    /// None failed, but the fixture lacks what some case needs: a host cannot pass a profile by
    /// leaving its hard parts out.
    Incomplete,
    /// The host does not claim it.
    NotClaimed,
    /// The host claims it, but this run left it out (`--profile`, `--case`).
    NotRun,
}

impl ProfileVerdict {
    /// Its name in a report.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Passes => "passes",
            Self::Fails => "fails",
            Self::Incomplete => "incomplete",
            Self::NotClaimed => "not claimed",
            Self::NotRun => "not run",
        }
    }
}

/// A profile's run.
#[derive(Debug, Clone)]
pub struct ProfileRecord {
    /// The profile.
    pub profile: String,
    /// Its cases in the suite.
    pub cases: usize,
    /// How many passed, failed, were the host's errors, were skipped, and were left out for what
    /// the fixture lacks.
    pub passed: usize,
    /// See [`ProfileRecord::passed`].
    pub failed: usize,
    /// See [`ProfileRecord::passed`].
    pub errors: usize,
    /// See [`ProfileRecord::passed`].
    pub skipped: usize,
    /// See [`ProfileRecord::passed`].
    pub lacking: usize,
    /// What it says of the host.
    pub verdict: ProfileVerdict,
}

/// A run of the suite on a host.
#[derive(Debug, Clone)]
pub struct Report {
    /// The runner's version.
    pub runner: String,
    /// The suite's folder, and a hash of every file in it.
    pub suite: String,
    /// See [`Report::suite`].
    pub suite_hash: String,
    /// The host, as it described itself.
    pub host: Description,
    /// Each case run or skipped, in profile and name order.
    pub cases: Vec<CaseRecord>,
    /// Each profile of the suite.
    pub profiles: Vec<ProfileRecord>,
}

impl Report {
    /// Whether the run passes: every profile the host claims passes, and no case of a profile it
    /// was asked to run but does not claim failed or was left out.
    #[must_use]
    pub fn passes(&self) -> bool {
        self.profiles.iter().all(|p| match p.verdict {
            ProfileVerdict::Passes | ProfileVerdict::NotRun => true,
            ProfileVerdict::NotClaimed => p.failed + p.errors + p.lacking == 0,
            ProfileVerdict::Fails | ProfileVerdict::Incomplete => false,
        })
    }
}

/// Run the suite under `suite` on `fixture`'s host, as `options` says.
///
/// # Errors
/// The host cannot describe itself, or the suite's folder cannot be read.
pub fn run_suite(
    fixture: &mut dyn Fixture,
    suite: &Path,
    options: &Options,
) -> Result<Report, String> {
    let host = fixture
        .describe()
        .map_err(|e| format!("the host could not describe itself: {e:?}"))?;
    let mut cases = Vec::new();
    let mut records = Vec::new();
    for profile in profiles(suite).map_err(|e| e.to_string())? {
        let claimed = host.profiles.contains(&profile);
        let listed = match &options.profiles {
            Some(asked) => asked.contains(&profile),
            None => claimed,
        };
        let dirs = case_dirs(suite, &profile).map_err(|e| e.to_string())?;
        let in_suite = dirs.len();
        let first = cases.len();
        if listed {
            for dir in dirs {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let id = format!("{profile}/{name}");
                if !options.cases.is_empty() && !options.cases.iter().any(|c| matches(c, &id)) {
                    continue;
                }
                let started = Instant::now();
                let (verdict, since, needs, world) = match read_case(&dir) {
                    Err(e) => (Verdict::Error(e.to_string()), None, Vec::new(), None),
                    Ok(case) => {
                        let header = case.header.clone();
                        let verdict = select(&case, &host).unwrap_or_else(|| {
                            run_case_in(fixture, &case, AnyWorld::for_host(&host)).verdict
                        });
                        (
                            verdict,
                            header.as_ref().map(|h| h.since.to_string()),
                            header.map(|h| h.needs).unwrap_or_default(),
                            world_of(&case, &host).map(str::to_owned),
                        )
                    }
                };
                cases.push(CaseRecord {
                    case: id,
                    profile: profile.clone(),
                    since,
                    needs,
                    world,
                    verdict,
                    wall_s: started.elapsed().as_secs_f64(),
                });
            }
        }
        // A profile none of whose cases `--case` names was left out of the run.
        let listed = listed && (options.cases.is_empty() || cases.len() > first);
        records.push(tally(&profile, in_suite, claimed, listed, &cases[first..]));
    }
    Ok(Report {
        runner: env!("CARGO_PKG_VERSION").to_owned(),
        suite: suite.display().to_string(),
        suite_hash: suite_hash(suite),
        host,
        cases,
        profiles: records,
    })
}

/// The world `case` runs in on a host so described: `scripted`, `live` (a case in any world on a
/// host with no scripted world), `pregame` or `replay`; none for the host's frames alone.
#[must_use]
pub fn world_of(case: &Case, host: &Description) -> Option<&'static str> {
    match case.scenario {
        Scenario::Frames => None,
        Scenario::Replay { .. } => Some("replay"),
        Scenario::Scripted { .. } => Some("scripted"),
        Scenario::Pregame { .. } => Some("pregame"),
        Scenario::Any { .. } => Some(match AnyWorld::for_host(host) {
            AnyWorld::Scripted => "scripted",
            AnyWorld::Live => "live",
        }),
    }
}

/// What a profile's case records say of it: their counts, and its verdict for a host that claims
/// it (`claimed`) or not, run (`listed`) or left out. `in_suite` is how many cases the suite holds
/// for it.
#[must_use]
pub fn tally(
    profile: &str,
    in_suite: usize,
    claimed: bool,
    listed: bool,
    cases: &[CaseRecord],
) -> ProfileRecord {
    let mut rec = ProfileRecord {
        profile: profile.to_owned(),
        cases: in_suite,
        passed: 0,
        failed: 0,
        errors: 0,
        skipped: 0,
        lacking: 0,
        verdict: ProfileVerdict::NotClaimed,
    };
    for c in cases {
        match &c.verdict {
            Verdict::Pass => rec.passed += 1,
            Verdict::Fail(_) => rec.failed += 1,
            Verdict::Error(_) => rec.errors += 1,
            Verdict::Skip(_) => rec.skipped += 1,
            Verdict::Lacks(_) => rec.lacking += 1,
        }
    }
    rec.verdict = if !claimed {
        ProfileVerdict::NotClaimed
    } else if !listed {
        ProfileVerdict::NotRun
    } else if rec.failed + rec.errors > 0 {
        ProfileVerdict::Fails
    } else if rec.lacking > 0 {
        ProfileVerdict::Incomplete
    } else {
        ProfileVerdict::Passes
    };
    rec
}

/// Whether `pattern` (`profile/name`, or `profile/*` for every case of a profile) names `id`.
fn matches(pattern: &str, id: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => id.starts_with(prefix),
        None => pattern == id,
    }
}

/// A hash of every file under the suite's folder, by its path and its bytes: 64-bit FNV-1a, as
/// 16 hexadecimal digits. Two runs of the same suite say the same.
#[must_use]
pub fn suite_hash(suite: &Path) -> String {
    let mut files = Vec::new();
    let mut dirs = vec![suite.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if let Ok(rel) = p.strip_prefix(suite) {
                files.push((rel.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
    files.sort();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (rel, path) in &files {
        eat(rel.as_bytes());
        eat(&[0]);
        eat(&std::fs::read(path).unwrap_or_default());
        eat(&[0]);
    }
    format!("{h:016x}")
}

impl Report {
    /// The report as JSON: the runner, the suite, the host's description, a record per case and
    /// one per profile.
    #[must_use]
    pub fn json(&self) -> Value {
        let cases: Vec<Value> = self
            .cases
            .iter()
            .map(|c| {
                let (result, why, diffs) = match &c.verdict {
                    Verdict::Pass => ("pass", None, Vec::new()),
                    Verdict::Fail(d) => ("fail", None, d.clone()),
                    Verdict::Error(e) => ("error", Some(e.clone()), Vec::new()),
                    Verdict::Skip(s) => ("skip", Some(s.clone()), Vec::new()),
                    Verdict::Lacks(n) => {
                        ("skip", Some(format!("the fixture lacks {n}")), Vec::new())
                    }
                };
                json!({ "case": c.case, "profile": c.profile, "since": c.since, "needs": c.needs,
                        "world": c.world, "result": result, "reason": why, "diffs": diffs,
                        "wall_s": c.wall_s })
            })
            .collect();
        let profiles: Vec<Value> = self
            .profiles
            .iter()
            .map(|p| {
                json!({ "profile": p.profile, "cases": p.cases, "passed": p.passed,
                        "failed": p.failed, "errors": p.errors, "skipped": p.skipped,
                        "lacking": p.lacking, "verdict": p.verdict.name() })
            })
            .collect();
        json!({
            "runner": self.runner,
            "suite": { "path": self.suite, "hash": self.suite_hash },
            "host": crate::json::description_json(&self.host),
            "cases": cases,
            "profiles": profiles,
        })
    }

    /// The report for a person: the host, a line per profile, then each failure with its
    /// differences and each case the host failed on.
    #[must_use]
    pub fn summary(&self) -> String {
        use std::fmt::Write as _;
        let h = &self.host;
        let mut s = format!(
            "{} {}, API {}, {} clock, suite {} ({}), runner {}\n",
            h.host,
            h.version,
            h.api,
            h.clock.name(),
            self.suite,
            self.suite_hash,
            self.runner
        );
        let live = self
            .cases
            .iter()
            .filter(|c| c.world.as_deref() == Some("live"))
            .count();
        if live > 0 {
            let _ = writeln!(s, "{live} cases in a live world");
        }
        for p in &self.profiles {
            let ran = p.passed + p.failed + p.errors;
            let _ = write!(s, "{:<14}{:<12}", p.profile, p.verdict.name());
            if ran + p.skipped + p.lacking > 0 {
                let _ = write!(s, "{}/{}", p.passed, ran);
                if p.skipped > 0 {
                    let _ = write!(s, "  ({} skipped)", p.skipped);
                }
                if p.lacking > 0 {
                    let _ = write!(s, "  ({} the fixture lacks)", p.lacking);
                }
            }
            s.push('\n');
        }
        for c in &self.cases {
            match &c.verdict {
                Verdict::Fail(d) => {
                    let _ = writeln!(s, "\nFAIL  {}\n{}", c.case, d.join("\n"));
                }
                Verdict::Error(e) => {
                    let _ = writeln!(s, "\nERROR {}: {e}", c.case);
                }
                _ => {}
            }
        }
        s
    }
}
