//! Checking a published report: that it is a whole and true record of the suite it names, and that
//! it backs the claims its host makes.
//!
//! A report is checked against the suite without running anything: its hash is the suite's, every
//! case of each profile it ran is in it once with the header the suite gives it now, every case the
//! host's description selects out is skipped for that reason, and its profiles' counts and
//! verdicts are what its cases add up to. A host's **claims** (`claims.toml`, committed with the
//! host) name the API version and the profiles it passes, and each case it may skip in them, with
//! the reason; a report backs them when each such profile passes, its skips are exactly the ones
//! the claims list, and the host described itself as claiming those profiles at that version.

use std::path::Path;

use serde_json::Value;

use crate::case::{case_dirs, read_case};
use crate::json::description_of;
use crate::report::{
    select, suite_hash, tally, world_of, CaseRecord, ProfileRecord, ProfileVerdict, Report,
};
use crate::run::Verdict;
use crate::version::Version;

impl Report {
    /// A report from its JSON form ([`Report::json`]).
    ///
    /// # Errors
    /// It is not a report's shape.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let count = |v: &Value, k: &str| {
            v[k].as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| format!("a profile's {k} is a count"))
        };
        let host = description_of(&v["host"]).map_err(|e| e.to_string())?;
        let mut cases = Vec::new();
        for c in v["cases"].as_array().ok_or("a report lists its cases")? {
            let reason = text(c, "reason");
            let verdict = match c["result"].as_str() {
                Some("pass") => Verdict::Pass,
                Some("fail") => Verdict::Fail(
                    c["diffs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                ),
                Some("error") => Verdict::Error(reason),
                Some("skip") => match reason.strip_prefix("the fixture lacks ") {
                    Some(need) => Verdict::Lacks(need.to_owned()),
                    None => Verdict::Skip(reason),
                },
                other => return Err(format!("{}: no result {other:?}", text(c, "case"))),
            };
            cases.push(CaseRecord {
                case: text(c, "case"),
                profile: text(c, "profile"),
                since: c["since"].as_str().map(str::to_owned),
                needs: c["needs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                world: c["world"].as_str().map(str::to_owned),
                verdict,
                wall_s: c["wall_s"].as_f64().unwrap_or(0.0),
            });
        }
        let mut profiles = Vec::new();
        for p in v["profiles"]
            .as_array()
            .ok_or("a report lists its profiles")?
        {
            let verdict = match p["verdict"].as_str() {
                Some("passes") => ProfileVerdict::Passes,
                Some("fails") => ProfileVerdict::Fails,
                Some("incomplete") => ProfileVerdict::Incomplete,
                Some("not claimed") => ProfileVerdict::NotClaimed,
                Some("not run") => ProfileVerdict::NotRun,
                other => return Err(format!("{}: no verdict {other:?}", text(p, "profile"))),
            };
            profiles.push(ProfileRecord {
                profile: text(p, "profile"),
                cases: count(p, "cases")?,
                passed: count(p, "passed")?,
                failed: count(p, "failed")?,
                errors: count(p, "errors")?,
                skipped: count(p, "skipped")?,
                lacking: count(p, "lacking")?,
                verdict,
            });
        }
        Ok(Self {
            runner: text(v, "runner"),
            suite: text(&v["suite"], "path"),
            suite_hash: text(&v["suite"], "hash"),
            host,
            cases,
            profiles,
        })
    }

    /// What is wrong with the report as a record of the suite under `suite`: each problem. Empty
    /// for a report that is whole and true.
    #[must_use]
    pub fn problems(&self, suite: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let hash = suite_hash(suite);
        if hash != self.suite_hash {
            out.push(format!(
                "the suite's files are not the ones run: its hash is {hash}, the report's {}",
                self.suite_hash
            ));
        }
        for p in &self.profiles {
            let dirs = match case_dirs(suite, &p.profile) {
                Ok(d) => d,
                Err(e) => {
                    out.push(e.to_string());
                    continue;
                }
            };
            let ran: Vec<CaseRecord> = self
                .cases
                .iter()
                .filter(|c| c.profile == p.profile)
                .cloned()
                .collect();
            let claimed = self.host.profiles.contains(&p.profile);
            // Run, unless the report says it was left out, or it is neither claimed nor run.
            let listed = p.verdict != ProfileVerdict::NotRun
                && !(p.verdict == ProfileVerdict::NotClaimed && ran.is_empty());
            if !listed && !ran.is_empty() {
                out.push(format!(
                    "{}: left out of the run, but it has cases in it",
                    p.profile
                ));
            }
            let want = tally(&p.profile, dirs.len(), claimed, listed, &ran);
            if !same_counts(&want, p) {
                out.push(format!(
                    "{}: its counts and verdict are not what its cases add up to ({} {}/{}, said {} {}/{})",
                    p.profile,
                    want.verdict.name(),
                    want.passed,
                    want.cases,
                    p.verdict.name(),
                    p.passed,
                    p.cases
                ));
            }
            if !listed {
                continue;
            }
            for dir in &dirs {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let id = format!("{}/{name}", p.profile);
                let records: Vec<&CaseRecord> = ran.iter().filter(|c| c.case == id).collect();
                let [record] = records[..] else {
                    out.push(format!(
                        "{id}: in the report {} times, not once",
                        records.len()
                    ));
                    continue;
                };
                let Ok(case) = read_case(dir) else {
                    if !matches!(record.verdict, Verdict::Error(_)) {
                        out.push(format!(
                            "{id}: the suite cannot read it, but the report ran it"
                        ));
                    }
                    continue;
                };
                let header = case.header.as_ref();
                let since = header.map(|h| h.since.to_string());
                let needs = header.map(|h| h.needs.clone()).unwrap_or_default();
                if record.since != since || record.needs != needs {
                    out.push(format!("{id}: its header is not the suite's"));
                }
                let world = world_of(&case, &self.host);
                if record.world.as_deref() != world {
                    out.push(format!(
                        "{id}: run in {:?}, but on this host it runs in {world:?}",
                        record.world
                    ));
                }
                match (select(&case, &self.host), &record.verdict) {
                    (Some(want), got) if &want != got => out.push(format!(
                        "{id}: the host's description selects it out ({want:?}), but the report says {got:?}"
                    )),
                    (None, Verdict::Skip(why)) => out.push(format!(
                        "{id}: skipped ({why}), but the host's description selects it to run"
                    )),
                    _ => {}
                }
            }
            for c in &ran {
                if !dirs.iter().any(|d| d.ends_with(&c.case)) {
                    out.push(format!("{}: no such case in the suite", c.case));
                }
            }
        }
        out
    }
}

fn same_counts(a: &ProfileRecord, b: &ProfileRecord) -> bool {
    (
        a.cases, a.passed, a.failed, a.errors, a.skipped, a.lacking, a.verdict,
    ) == (
        b.cases, b.passed, b.failed, b.errors, b.skipped, b.lacking, b.verdict,
    )
}

/// What a host claims of the suite: the API version, the profiles it passes, each case it may skip
/// in them, with the reason, and what its fixture lacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
    /// The host's name, as it describes itself.
    pub host: String,
    /// The API version it claims them at.
    pub api: Version,
    /// The profiles it passes.
    pub profiles: Vec<String>,
    /// The cases it may skip in them: each `profile/name` and the reason the run gives.
    pub skips: Vec<(String, String)>,
    /// What its fixture lacks, as a case's header names its needs: a claimed profile whose cases
    /// are left out for these alone, every other case of it passing, is as the host claims it,
    /// though the report calls it incomplete.
    pub lacks: Vec<String>,
}

impl Claims {
    /// Claims from their TOML: `host`, `api`, `profiles`, `lacks`, and `[[skip]]` tables of
    /// `case` and `reason`.
    ///
    /// # Errors
    /// It is not TOML of that shape.
    pub fn parse(text: &str) -> Result<Self, String> {
        let t: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let s = |k: &str| {
            t.get(k)
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("the claims name their {k}"))
        };
        let strings = |v: Option<&toml::Value>| -> Vec<String> {
            v.and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        let mut skips = Vec::new();
        for skip in t
            .get("skip")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            let field = |k: &str| {
                skip.get(k)
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("a claimed skip names its {k}"))
            };
            skips.push((field("case")?, field("reason")?));
        }
        Ok(Self {
            host: s("host")?.to_owned(),
            api: Version::parse(s("api")?).ok_or("the claims' api is a version")?,
            profiles: strings(t.get("profiles")),
            skips,
            lacks: strings(t.get("lacks")),
        })
    }

    /// Claims from their file.
    ///
    /// # Errors
    /// It cannot be read, or is not claims.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Where `report` does not back these claims: each problem. Empty where it backs them.
    #[must_use]
    pub fn problems(&self, report: &Report) -> Vec<String> {
        let mut out = Vec::new();
        let h = &report.host;
        if h.host != self.host || h.api != self.api {
            out.push(format!(
                "the claims are {}'s at {}, the report {}'s at {}",
                self.host, self.api, h.host, h.api
            ));
        }
        let mut described = h.profiles.clone();
        described.sort();
        let mut claimed = self.profiles.clone();
        claimed.sort();
        if described != claimed {
            out.push(format!(
                "the host describes itself as claiming {described:?}, the claims {claimed:?}"
            ));
        }
        let lacked = |need: &str| {
            report.cases.iter().any(|c| {
                self.profiles.contains(&c.profile)
                    && matches!(&c.verdict, Verdict::Lacks(n) if n == need)
            })
        };
        for need in &self.lacks {
            if !lacked(need) {
                out.push(format!(
                    "{need}: claimed lacking, but no case of the claimed profiles was left out for it"
                ));
            }
        }
        for p in &self.profiles {
            match report.profiles.iter().find(|r| &r.profile == p) {
                Some(r) if r.verdict == ProfileVerdict::Passes => {}
                // Incomplete only for what the host says its fixture lacks.
                Some(r) if r.verdict == ProfileVerdict::Incomplete => {
                    for c in report.cases.iter().filter(|c| &c.profile == p) {
                        if let Verdict::Lacks(need) = &c.verdict {
                            if !self.lacks.contains(need) {
                                out.push(format!(
                                    "{}: left out for {need}, which the claims do not say the \
                                     fixture lacks",
                                    c.case
                                ));
                            }
                        }
                    }
                }
                Some(r) => out.push(format!(
                    "{p}: claimed, but its verdict is {}",
                    r.verdict.name()
                )),
                None => out.push(format!("{p}: claimed, but no such profile was run")),
            }
        }
        for c in report
            .cases
            .iter()
            .filter(|c| self.profiles.contains(&c.profile))
        {
            let listed = self.skips.iter().find(|(id, _)| *id == c.case);
            match (&c.verdict, listed) {
                (Verdict::Skip(why), Some((_, reason))) if why == reason => {}
                (Verdict::Skip(why), Some((_, reason))) => out.push(format!(
                    "{}: skipped ({why}), but claimed skipped for {reason}",
                    c.case
                )),
                (Verdict::Skip(why), None) => {
                    out.push(format!("{}: skipped ({why}) and not claimed so", c.case));
                }
                (_, Some(_)) => out.push(format!(
                    "{}: claimed skipped, but the run did not skip it",
                    c.case
                )),
                _ => {}
            }
        }
        out
    }

    /// Whether `report`'s run passes as these claims say: they are backed ([`Self::problems`]),
    /// and every profile the host does not claim that the run ran passed whole.
    #[must_use]
    pub fn run_passes(&self, report: &Report) -> bool {
        self.problems(report).is_empty()
            && report
                .profiles
                .iter()
                .filter(|p| !self.profiles.contains(&p.profile))
                .all(|p| match p.verdict {
                    ProfileVerdict::Passes | ProfileVerdict::NotRun => true,
                    ProfileVerdict::NotClaimed => p.failed + p.errors + p.lacking == 0,
                    ProfileVerdict::Fails | ProfileVerdict::Incomplete => false,
                })
    }
}
