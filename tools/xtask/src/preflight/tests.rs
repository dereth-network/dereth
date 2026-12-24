//! Behaviour: none (tooling: the preflight and ship commands, over a fake setup).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::config::{Config, Kind, Os, Place};
use super::machine::{self, Machine, Service};
use super::plan::{self, Bump, Product};
use super::steps::{self, Ledger, Stage};
use super::{edit, run, setup, ship, Options, Repo};

/// A machine kept in memory: its files (by path, `/` between names), its services, the files on
/// the machines it reaches over ssh, and a record of everything done.
#[derive(Debug, Default)]
struct Fake {
    files: BTreeMap<String, String>,
    remote: BTreeMap<String, String>,
    services: BTreeMap<String, Service>,
    /// What a command answers, by the start of its line (`program args...`, `ssh host command`,
    /// with a PowerShell script as its text, or `service name state`).
    replies: Vec<(String, Result<String, String>)>,
    log: Vec<String>,
    /// Each command sent over ssh as it was sent, by host.
    sent: Vec<(String, String)>,
    /// Each PowerShell script sent over ssh, as its text, by host.
    scripts: Vec<(String, String)>,
    pid: u32,
    /// The repository's files, by path from its root: what `git worktree add` checks out.
    tree: BTreeMap<String, String>,
    /// What each address answers over HTTP, in turn, the last again and again; an address not here
    /// answers as a dev hub that runs, with every world linked ([`Fake::http`]).
    http: BTreeMap<String, Vec<Result<String, String>>>,
    /// The ports something here listens on already.
    taken: BTreeSet<u16>,
    /// The files on other machines (`host:path`) the account that signs in there may not write:
    /// ones root put there.
    locked: BTreeSet<String>,
    /// Each command of a Linux script done, as `host: command`, the tests of an `if` left out.
    shelled: Vec<String>,
    /// What GitHub's API answers each address with, in turn, the last again and again; a page of
    /// check runs not here answers with every check passed ([`green`]).
    github: BTreeMap<String, Vec<Result<machine::GitHubAnswer, String>>>,
    /// The milliseconds the fake has paused for: its clock is [`T0`] and these.
    paused_ms: u64,
}

/// The fake's clock when nothing has paused, in seconds since 1970.
const T0: u64 = 1_792_990_000;

/// The dev hub's world list as it answers once it runs.
const WORLD_LIST: &str = r#"{"data": [], "nextOffset": null}"#;

/// The dev hub's answer when the dev worlds' slugs (Empyrean's `dev`, ACE's `acedev`) are linked.
const ALL_LINKED: &str = r#"{"hub": "dereth-network-hub", "worlds": [
    {"slug": "dev", "name": "Dev", "online": true},
    {"slug": "acedev", "name": "ACE Dev", "online": true}]}"#;

fn key(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

impl Fake {
    fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.replace('\\', "/"), text.to_owned());
        self
    }

    fn tracked(mut self, path: &str, text: &str) -> Self {
        self.tree.insert(path.to_owned(), text.to_owned());
        self
    }

    fn there(mut self, at: &str, text: &str) -> Self {
        self.remote.insert(at.to_owned(), text.to_owned());
        self
    }

    /// `at`, on another machine, made one the account there may not write.
    fn root_owned(mut self, at: &str) -> Self {
        self.locked.insert(at.to_owned());
        self
    }

    /// What `url` answers over HTTP, each answer in turn, the last again and again.
    fn http(mut self, url: &str, answers: &[Result<&str, &str>]) -> Self {
        self.http.insert(
            url.to_owned(),
            answers
                .iter()
                .map(|a| a.map(str::to_owned).map_err(str::to_owned))
                .collect(),
        );
        self
    }

    /// What GitHub's API answers `url` with, each answer in turn, the last again and again.
    fn github(mut self, url: &str, answers: Vec<Result<machine::GitHubAnswer, String>>) -> Self {
        self.github.insert(url.to_owned(), answers);
        self
    }

    /// The fake's clock, in seconds since 1970.
    fn clock(&self) -> u64 {
        T0 + self.paused_ms / 1000
    }

    /// `start`'s answer, which wins over any given before.
    fn reply(mut self, start: &str, answer: Result<&str, &str>) -> Self {
        self.replies.insert(
            0,
            (
                start.to_owned(),
                answer.map(str::to_owned).map_err(str::to_owned),
            ),
        );
        self
    }

    fn answer(&self, line: &str) -> Result<String, String> {
        self.replies
            .iter()
            .find(|(start, _)| line.starts_with(start.as_str()))
            .map_or(Ok(String::new()), |(_, a)| a.clone())
    }

    fn get(&self, path: &str) -> Option<&str> {
        self.files.get(&path.replace('\\', "/")).map(String::as_str)
    }

    fn at_remote(&self, at: &str) -> Option<&str> {
        self.remote.get(at).map(String::as_str)
    }

    /// The record, each path spelled with `/` whatever this system spells it with.
    fn record(&self) -> Vec<String> {
        self.log.iter().map(|l| l.replace('\\', "/")).collect()
    }

    /// The record's lines that start with `start`.
    fn done(&self, start: &str) -> Vec<String> {
        self.record()
            .into_iter()
            .filter(|l| l.starts_with(start))
            .collect()
    }

    /// Where in the record the first line starting with `start` is.
    fn at(&self, start: &str) -> usize {
        self.record()
            .iter()
            .position(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("never done: {start}\n{:#?}", self.record()))
    }

    /// Where in the record the last line starting with `start` is.
    fn last(&self, start: &str) -> usize {
        self.record()
            .iter()
            .rposition(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("never done: {start}\n{:#?}", self.record()))
    }

    /// One line of a shell script sent to `host`, done to the files there: the few commands the
    /// preflight's Linux scripts use, each path quoted, and `if` with its tests (`[ -e 'path' ]`,
    /// `[ -w 'path' ]`, either with `!`, joined by `&&`), `elif` and `else`.
    fn shell(&mut self, host: &str, line: &str) -> Result<(), String> {
        if let Some(body) = line.strip_prefix("if ") {
            let body = body.strip_suffix("; fi").expect("an if ends with fi");
            // Each branch: its test (none for `else`) and its commands.
            let mut branches: Vec<(Option<String>, Vec<String>)> = Vec::new();
            let mut test = None;
            for (i, part) in body.split("; ").enumerate() {
                if i == 0 {
                    test = Some(part.to_owned());
                } else if let Some(c) = part.strip_prefix("then ") {
                    branches.push((test.take(), vec![c.to_owned()]));
                } else if let Some(t) = part.strip_prefix("elif ") {
                    test = Some(t.to_owned());
                } else if let Some(c) = part.strip_prefix("else ") {
                    branches.push((None, vec![c.to_owned()]));
                } else {
                    branches
                        .last_mut()
                        .expect("a branch")
                        .1
                        .push(part.to_owned());
                }
            }
            for (test, commands) in branches {
                if test.is_none_or(|t| self.holds(host, &t)) {
                    for c in commands {
                        self.shell(host, &c)?;
                    }
                    break;
                }
            }
            return Ok(());
        }
        self.shelled.push(format!("{host}: {line}"));
        let words: Vec<&str> = line
            .split('\'')
            .enumerate()
            .flat_map(|(i, part)| {
                if i % 2 == 1 {
                    vec![part]
                } else {
                    part.split_whitespace().collect()
                }
            })
            .collect();
        let at = |p: &str| format!("{host}:{p}");
        match words.as_slice() {
            ["rm", "-rf" | "-f", p] => {
                let p = at(p);
                self.remote
                    .retain(|k, _| *k != p && !k.starts_with(&format!("{p}/")));
                self.locked.remove(&p);
                Ok(())
            }
            ["mkdir", "-p", _] => Ok(()),
            ["cp", "-a", from, to] | ["cp", from, to] => {
                let (from, to) = (at(from), at(to));
                if self.locked.contains(&to) {
                    return Err(format!(
                        "cp: cannot create regular file '{to}': Permission denied"
                    ));
                }
                let copied: Vec<(String, String)> = self
                    .remote
                    .iter()
                    .filter_map(|(k, t)| {
                        if *k == from {
                            Some((to.clone(), t.clone()))
                        } else {
                            k.strip_prefix(&format!("{from}/"))
                                .map(|rest| (format!("{to}/{rest}"), t.clone()))
                        }
                    })
                    .collect();
                if copied.is_empty() {
                    return Err(format!("cp: cannot stat {from}"));
                }
                self.remote.extend(copied);
                Ok(())
            }
            ["chmod", "--reference", like, file] => {
                for p in [like, file] {
                    if !self.remote.contains_key(&at(p)) {
                        return Err(format!("chmod: cannot stat {p}"));
                    }
                }
                Ok(())
            }
            ["mv", "-f", from, to] => {
                let (from, to) = (at(from), at(to));
                let text = self
                    .remote
                    .remove(&from)
                    .ok_or_else(|| format!("mv: cannot stat {from}"))?;
                self.remote.insert(to.clone(), text);
                // The file renamed in is the account's own.
                self.locked.remove(&to);
                Ok(())
            }
            other => panic!("a command the fake does not know: {other:?}"),
        }
    }

    /// Whether the test `test` of an `if` holds on `host`.
    fn holds(&self, host: &str, test: &str) -> bool {
        let one = regex::Regex::new(r"^\[ (! )?-(e|w) '([^']*)' \]$").expect("a pattern");
        test.split(" && ").all(|t| {
            let c = one
                .captures(t)
                .unwrap_or_else(|| panic!("a test the fake does not know: {t}"));
            let there = self.on(host, &c[3]);
            let holds = match &c[2] {
                "e" => there,
                _ => there && !self.locked.contains(&format!("{host}:{}", &c[3])),
            };
            holds != c.get(1).is_some()
        })
    }

    /// Whether `path` is on `host`.
    fn on(&self, host: &str, path: &str) -> bool {
        let p = format!("{host}:{path}");
        self.remote
            .keys()
            .any(|k| *k == p || k.starts_with(&format!("{p}/")))
    }

    /// The PowerShell scripts sent to `host`, in order.
    fn scripts_on(&self, host: &str) -> Vec<&str> {
        self.scripts
            .iter()
            .filter(|(h, _)| h == host)
            .map(|(_, s)| s.as_str())
            .collect()
    }
}

impl Machine for Fake {
    fn run(
        &mut self,
        _dir: Option<&Path>,
        program: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<String, String> {
        let line = format!("{program} {}", args.join(" "));
        if program == "git" && args.len() >= 4 && args[0] == "worktree" && args[1] == "add" {
            let at = key(Path::new(&args[3]));
            let checked_out: Vec<(String, String)> = self
                .tree
                .iter()
                .map(|(p, t)| (format!("{at}/{p}"), t.clone()))
                .collect();
            self.files.extend(checked_out);
        }
        if program == "dotnet" {
            // The mod's build leaves its assembly, which says what ACE it was built against.
            let ace = args
                .iter()
                .find_map(|a| a.strip_prefix("-p:AceDirectory="))
                .map(|a| key(Path::new(a)))
                .unwrap_or_default();
            if let Some(i) = args.iter().position(|a| a == "-o") {
                let out = key(Path::new(&args[i + 1]));
                self.files.insert(
                    format!("{out}/Dereth.Network.dll"),
                    format!("mod built against {ace}"),
                );
            }
        }
        let env: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        self.log.push(if env.is_empty() {
            line.clone()
        } else {
            format!("{line} [{}]", env.join(" "))
        });
        self.answer(&line)
    }

    fn probe(&mut self, program: &str, args: &[String]) -> Result<String, String> {
        let line = format!("{program} {}", args.join(" "));
        self.log.push(format!("probe {line}"));
        self.answer(&line)
    }

    fn ssh(&mut self, host: &str, command: &str) -> Result<String, String> {
        self.sent.push((host.to_owned(), command.to_owned()));
        let shown = match machine::script_of(command) {
            Some(script) => {
                self.scripts.push((host.to_owned(), script.clone()));
                script
            }
            None => command.to_owned(),
        };
        let line = format!("ssh {host} {shown}");
        self.log.push(line.clone());
        let answer = self.answer(&line)?;
        if let Some(script) = command.strip_prefix("set -e\n") {
            for l in script.lines() {
                self.shell(host, l)?;
            }
        }
        Ok(answer)
    }

    fn fetch(&mut self, host: &str, remote: &str, local: &Path) -> Result<(), String> {
        self.log
            .push(format!("fetch {host}:{remote} {}", key(local)));
        let from = format!("{host}:{remote}");
        let to = key(local);
        let copied: Vec<(String, String)> = self
            .remote
            .iter()
            .filter_map(|(p, t)| {
                if *p == from {
                    Some((to.clone(), t.clone()))
                } else {
                    p.strip_prefix(&format!("{from}/"))
                        .map(|rest| (format!("{to}/{rest}"), t.clone()))
                }
            })
            .collect();
        if copied.is_empty() {
            return Err(format!("no {remote} on {host}"));
        }
        self.files.extend(copied);
        Ok(())
    }

    fn send(&mut self, host: &str, local: &Path, remote: &str) -> Result<(), String> {
        let from = key(local);
        self.log.push(format!("send {from} {host}:{remote}"));
        let to = format!("{host}:{remote}");
        if self.locked.contains(&to) {
            return Err(format!("scp: {remote}: Permission denied"));
        }
        let copied: Vec<(String, String)> = self
            .files
            .iter()
            .filter_map(|(p, t)| {
                if *p == from {
                    Some((to.clone(), t.clone()))
                } else {
                    p.strip_prefix(&format!("{from}/"))
                        .map(|rest| (format!("{to}/{rest}"), t.clone()))
                }
            })
            .collect();
        if copied.is_empty() {
            return Err(format!("nothing to send at {from}"));
        }
        self.remote.extend(copied);
        Ok(())
    }

    fn spawn(
        &mut self,
        program: &str,
        args: &[String],
        _env: &[(String, String)],
        _log: &Path,
    ) -> Result<u32, String> {
        self.pid += 1;
        self.log.push(format!("spawn {program} {}", args.join(" ")));
        Ok(100 + self.pid)
    }

    fn kill(&mut self, pid: u32) -> Result<(), String> {
        self.log.push(format!("kill {pid}"));
        Ok(())
    }

    fn read(&mut self, path: &Path) -> Result<String, String> {
        self.files
            .get(&key(path))
            .cloned()
            .ok_or_else(|| format!("no file {}", key(path)))
    }

    fn write(&mut self, path: &Path, text: &str) -> Result<(), String> {
        self.log.push(format!("write {}", key(path)));
        self.files.insert(key(path), text.to_owned());
        Ok(())
    }

    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        let (from, to) = (key(from), key(to));
        self.log.push(format!("copy {from} {to}"));
        let copied: Vec<(String, String)> = self
            .files
            .iter()
            .filter_map(|(p, t)| {
                if *p == from {
                    Some((to.clone(), t.clone()))
                } else {
                    p.strip_prefix(&format!("{from}/"))
                        .map(|rest| (format!("{to}/{rest}"), t.clone()))
                }
            })
            .collect();
        if copied.is_empty() {
            return Err(format!("nothing at {from}"));
        }
        self.files.extend(copied);
        Ok(())
    }

    fn exists(&mut self, path: &Path) -> bool {
        let p = key(path);
        self.files
            .keys()
            .any(|k| *k == p || k.starts_with(&format!("{p}/")))
    }

    fn remove(&mut self, path: &Path) -> Result<(), String> {
        let p = key(path);
        self.files
            .retain(|k, _| *k != p && !k.starts_with(&format!("{p}/")));
        Ok(())
    }

    fn service(&mut self, name: &str, to: Service) -> Result<(), String> {
        self.log.push(format!("service {name} {to:?}"));
        if let Some((_, Err(e))) = self
            .replies
            .iter()
            .find(|(start, _)| *start == format!("service {name} {to:?}"))
        {
            return Err(e.clone());
        }
        self.services.insert(name.to_owned(), to);
        Ok(())
    }

    fn get(&mut self, url: &str) -> Result<String, String> {
        self.log.push(format!("get {url}"));
        match self.http.get_mut(url) {
            Some(answers) if answers.len() > 1 => answers.remove(0),
            Some(answers) => answers
                .first()
                .cloned()
                .unwrap_or_else(|| Err("no answer".to_owned())),
            None if url.ends_with("/v1/servers") => Ok(WORLD_LIST.to_owned()),
            None if url.ends_with("/v1/network") => Ok(ALL_LINKED.to_owned()),
            None => Err(format!("{url}: no answer")),
        }
    }

    fn port_taken(&mut self, port: u16) -> bool {
        self.taken.contains(&port)
    }

    fn pause(&mut self, ms: u64) {
        self.log.push(format!("pause {ms}"));
        self.paused_ms += ms;
    }

    fn github(&mut self, url: &str) -> Result<machine::GitHubAnswer, String> {
        self.log.push(format!("github {url}"));
        match self.github.get_mut(url) {
            Some(answers) if answers.len() > 1 => answers.remove(0),
            Some(answers) => answers
                .first()
                .cloned()
                .unwrap_or_else(|| Err("no answer".to_owned())),
            None if url.contains("/check-runs?") => Ok(ok(&green())),
            None => Err(format!("{url}: no answer")),
        }
    }

    fn now(&mut self) -> u64 {
        self.clock()
    }
}

/// A registry key, as the hub makes them: `drth_` and 43 characters of base64url.
fn registry_key() -> String {
    format!("drth_{}", "Ab-_9".repeat(9).split_at(43).0)
}

const SETUP: &str = r#"
work_dir = 'D:\preflight'

[hub]
ssh = "owner@vps.example.org"
remote_db = "/srv/hub/hub.sqlite"
public_url = "https://dev-hub.example.org"
site_origins = ["https://dev-site.example.org"]
admins = ["1001"]
discord_client_id = "555"
discord_client_secret_file = 'D:\secrets\dev-client-secret.txt'
discord_bot_token_file = 'D:\secrets\dev-bot-token.txt'
tunnel = "dev-hub"

[[machine]]
name = "vm"
ssh = "owner@vm.example.org"
os = "linux"

[[world]]
name = "emp"
kind = "empyrean"
service = "EmpyreanDev"
dir = 'D:\worlds\emp'

[[world]]
name = "ace"
kind = "ace"
service = "AceDev"
dir = 'D:\ACE\Server'
depends_on = "MariaDB"
key_file = 'D:\secrets\ace.key'

[[world]]
name = "vm"
kind = "empyrean"
machine = "vm"
service = "empyrean"
dir = "/srv/emp"
optional = true
"#;

/// Nothing on this machine: a Windows machine with both kinds of world, in folders with spaces
/// and a quote in their names, and a Linux machine whose glibc is older.
const REMOTE: &str = r#"
work_dir = 'D:\preflight'

[hub]
ssh = "owner@vps.example.org"
remote_db = "/srv/hub/hub.sqlite"
public_url = "https://dev-hub.example.org"
admins = ["1001"]

[[machine]]
name = "world-box"
ssh = "owner@world-box"
os = "windows"

[[machine]]
name = "world-vm"
ssh = "owner@world-vm"
os = "linux"
target = "x86_64-unknown-linux-gnu.2.28"

[[world]]
name = "box-emp"
kind = "empyrean"
machine = "world-box"
service = "EmpyreanDev"
dir = "C:\\Worlds\\Bob's Empyrean Dev"

[[world]]
name = "box-ace"
kind = "ace"
machine = "world-box"
service = "ACEDev"
dir = 'D:\Games\ACE Server\Server'
depends_on = "MariaDB"
mariadb_dir = 'D:\Games\ACE Server\mariadb'
mariadb_ini = 'D:\Games\ACE Server\my.ini'
key_file = 'D:\keys\ace.key'

[[world]]
name = "infiltration"
kind = "empyrean"
machine = "world-vm"
service = "empyrean"
dir = "/srv/empyrean"
"#;

/// The local ACE world added to [`REMOTE`].
const LOCAL_ACE: &str = r#"
[[world]]
name = "ace"
kind = "ace"
service = "AceDev"
dir = 'D:\ACE\Server'
"#;

fn cfg() -> Config {
    Config::parse(SETUP).expect("the example parses")
}

fn remote_cfg() -> Config {
    Config::parse(REMOTE).expect("the remote example parses")
}

const EMP_TOML: &str = "[server]\nworld_name = \"Dev\"\n\n[federation]\nenabled = true\nhub_url = \"wss://hub.dereth.network\"\nslug = \"dev\"\n\n[database]\nshard_db_path = \"./shard.db\"\n";
const ACE_SETTINGS: &str = "{\n  \"Slug\": \"acedev\"\n}\n";

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The dev setup and the worktree's files as a run finds them.
fn fake() -> Fake {
    Fake::default()
        .tracked(
            "Cargo.toml",
            "[workspace]\nmembers = [\"core/primitives\", \"empyrean/server\", \"empyrean/crates/world\", \"network/hub\"]\n",
        )
        .tracked("empyrean/server/Cargo.toml", "[package]\nname = \"empyrean-server\"\nversion = \"0.3.1\"\n")
        .tracked("empyrean/crates/world/Cargo.toml", "[package]\nname = \"empyrean-world\"\nversion = \"0.3.1\"\n")
        .tracked("network/hub/Cargo.toml", "[package]\nname = \"dereth-network-hub\"\nversion = \"0.2.1\"\n")
        .tracked("network/ace-mod/Dereth.Network/Meta.json", "{\n  \"Version\": \"0.1.2\"\n}\n")
        .tracked(
            "network/ace-mod/Dereth.Network/Dereth.Network.csproj",
            "<Project>\n  <PropertyGroup>\n    <Version>0.1.2</Version>\n  </PropertyGroup>\n</Project>\n",
        )
        .reply(
            "rustup target list --installed",
            Ok("x86_64-pc-windows-msvc\nx86_64-unknown-linux-gnu\n"),
        )
        .reply("dotnet --list-sdks", Ok("8.0.414 [C:\\Program Files\\dotnet\\sdk]\n10.0.401 [C:\\Program Files\\dotnet\\sdk]\n"))
        .file(&format!("D:/preflight/target/release/{}", exe("dereth-network-hub")), "hub 0.2.2-rc.1")
        .file(&format!("D:/preflight/target/release/{}", exe("empyrean-server")), "empyrean 0.3.2-rc.1")
        .file(
            "D:/preflight/target/x86_64-unknown-linux-gnu/release/empyrean-server",
            "empyrean 0.3.2-rc.1 for linux",
        )
        .file("D:/secrets/dev-client-secret.txt", "the dev client secret\n")
        .file("D:/secrets/dev-bot-token.txt", "the dev bot token\n")
        .file("D:/secrets/ace.key", &format!("{}\r\n", registry_key()))
        .file("D:/worlds/emp/empyrean-server.exe", "empyrean 0.3.1")
        .file("D:/worlds/emp/empyrean.toml", EMP_TOML)
        .file("D:/worlds/emp/shard.db", "the shard")
        .file("D:/ACE/Server/ACE.Server.dll", "ACE.Server")
        .file("D:/ACE/Server/Mods/Dereth.Network/Dereth.Network.dll", "mod 0.1.2")
        .file("D:/ACE/Server/Mods/Dereth.Network/Settings.json", ACE_SETTINGS)
        .there(
            "owner@vm.example.org:/srv/emp/empyrean-server",
            "empyrean 0.3.1 for linux",
        )
        .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML)
}

/// [`fake`], with the other machines' files: each Windows world's configuration as its staging
/// script leaves it to be copied down, the ACE server's assemblies there, and the Linux world's
/// configuration.
fn remote_fake() -> Fake {
    fake()
        .reply(
            "ssh owner@world-box # box-ace on world-box: its registry key's file looked at",
            Ok("a key\r\n"),
        )
        .there("owner@world-box:.dereth-preflight/box-emp/config", EMP_TOML)
        .there(
            "owner@world-box:.dereth-preflight/box-ace/config",
            ACE_SETTINGS,
        )
        .there(
            "owner@world-box:.dereth-preflight/box-ace/ace/ACE.Server.dll",
            "ACE.Server",
        )
        .there("owner@world-vm:/srv/empyrean/empyrean.toml", EMP_TOML)
        .there(
            "owner@world-vm:/srv/empyrean/empyrean-server",
            "empyrean 0.3.1 for linux",
        )
}

fn repo(products: &[Product]) -> Repo {
    Repo {
        branch: "release".to_owned(),
        commit: "c0ffee0000000000000000000000000000000001".to_owned(),
        dirty: Vec::new(),
        products: products.iter().copied().collect(),
        own: products.iter().copied().collect(),
        versions: [
            (Product::Hub, "0.2.1"),
            (Product::Ace, "0.1.2"),
            (Product::Empyrean, "0.3.1"),
            (Product::Dereth, "0.4.3"),
            (Product::Lyceum, "0.1.0"),
        ]
        .into_iter()
        .map(|(p, v)| (p, v.to_owned()))
        .collect(),
        bumps: [(
            Product::Hub,
            (Bump::Patch, "the registry's schema is unchanged".to_owned()),
        )]
        .into_iter()
        .collect(),
        published: [
            (Product::Hub, "0.2.1"),
            (Product::Ace, "0.1.2"),
            (Product::Empyrean, "0.3.1"),
            (Product::Dereth, "0.4.3"),
            (Product::Lyceum, "0.1.0"),
        ]
        .into_iter()
        .map(|(p, v)| (p, v.to_owned()))
        .collect(),
    }
}

/// A fake whose candidate hub answers its two counts in turn.
struct Counting {
    inner: Fake,
    counts: Vec<String>,
}

impl Machine for Counting {
    fn run(
        &mut self,
        dir: Option<&Path>,
        program: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<String, String> {
        let out = self.inner.run(dir, program, args, env)?;
        if args.last().is_some_and(|a| a == "table-counts") && !self.counts.is_empty() {
            return Ok(self.counts.remove(0));
        }
        if args.iter().any(|a| a == "defang-copy") {
            return Ok("dev.sqlite: 1 Discord mirror(s) taken out".to_owned());
        }
        Ok(out)
    }
    fn probe(&mut self, program: &str, args: &[String]) -> Result<String, String> {
        self.inner.probe(program, args)
    }
    fn ssh(&mut self, host: &str, command: &str) -> Result<String, String> {
        self.inner.ssh(host, command)
    }
    fn fetch(&mut self, host: &str, remote: &str, local: &Path) -> Result<(), String> {
        self.inner.fetch(host, remote, local)
    }
    fn send(&mut self, host: &str, local: &Path, remote: &str) -> Result<(), String> {
        self.inner.send(host, local, remote)
    }
    fn spawn(
        &mut self,
        program: &str,
        args: &[String],
        env: &[(String, String)],
        log: &Path,
    ) -> Result<u32, String> {
        self.inner.spawn(program, args, env, log)
    }
    fn kill(&mut self, pid: u32) -> Result<(), String> {
        self.inner.kill(pid)
    }
    fn read(&mut self, path: &Path) -> Result<String, String> {
        self.inner.read(path)
    }
    fn write(&mut self, path: &Path, text: &str) -> Result<(), String> {
        self.inner.write(path, text)
    }
    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        self.inner.copy(from, to)
    }
    fn exists(&mut self, path: &Path) -> bool {
        self.inner.exists(path)
    }
    fn remove(&mut self, path: &Path) -> Result<(), String> {
        self.inner.remove(path)
    }
    fn service(&mut self, name: &str, to: Service) -> Result<(), String> {
        self.inner.service(name, to)
    }
    fn get(&mut self, url: &str) -> Result<String, String> {
        Machine::get(&mut self.inner, url)
    }
    fn port_taken(&mut self, port: u16) -> bool {
        self.inner.port_taken(port)
    }
    fn pause(&mut self, ms: u64) {
        self.inner.pause(ms);
    }
    fn github(&mut self, url: &str) -> Result<machine::GitHubAnswer, String> {
        Machine::github(&mut self.inner, url)
    }
    fn now(&mut self) -> u64 {
        self.inner.now()
    }
}

/// The fake with the real hub's backup there to copy down, and the candidate's two counts: before
/// it migrates the copy, and after.
fn counting(mut f: Fake) -> Counting {
    f.remote.insert(
        "owner@vps.example.org:/tmp/dereth-preflight-hub.sqlite".to_owned(),
        "the registry".to_owned(),
    );
    Counting {
        inner: f,
        counts: vec![
            "operators 2\nservers 3".to_owned(),
            "operators 2\nservers 3\nworld_rooms 0".to_owned(),
        ],
    }
}

fn preflight(m: &mut Counting, products: &[Product], with: &[&str]) -> Result<(), String> {
    run(
        m,
        &cfg(),
        Path::new("D:/repo"),
        &repo(products),
        &Options {
            with: with.iter().map(|s| (*s).to_owned()).collect(),
            dry_run: false,
        },
    )
}

/// A preflight of every product on `setup`.
fn preflight_on(m: &mut Counting, setup: &Config) -> Result<(), String> {
    run(
        m,
        setup,
        Path::new("D:/repo"),
        &repo(&[Product::Hub, Product::Ace, Product::Empyrean]),
        &Options::default(),
    )
}

fn ledger(m: &mut Counting) -> Ledger {
    Ledger::load(m, Path::new("D:\\preflight")).expect("a ledger")
}

/// What every script sent to a Windows machine starts with, after the line that says what it does.
const SETTINGS: &str =
    "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\n";

const STOP_EMPYREAN: &str = r#"$service = 'EmpyreanDev'
if (-not ((sc.exe query $service) -match 'STOPPED')) {
  sc.exe stop $service | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "sc stop $service failed ($LASTEXITCODE)" }
}
$until = (Get-Date).AddMinutes(1)
while (-not ((sc.exe query $service) -match 'STOPPED')) {
  if ((Get-Date) -gt $until) { throw "$service did not stop within a minute" }
  Start-Sleep -Milliseconds 500
}
"#;

const START_EMPYREAN: &str = r#"$service = 'EmpyreanDev'
if (-not ((sc.exe query $service) -match 'RUNNING')) {
  sc.exe start $service | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "sc start $service failed ($LASTEXITCODE)" }
}
$until = (Get-Date).AddMinutes(1)
while (-not ((sc.exe query $service) -match 'RUNNING')) {
  if ((Get-Date) -gt $until) { throw "$service did not start within a minute" }
  Start-Sleep -Milliseconds 500
}
"#;

/// The Empyrean world's folder on the Windows machine, as a PowerShell literal spells it.
const BOX_EMP: &str = r"C:\Worlds\Bob''s Empyrean Dev";
/// The ACE world's mod folder there.
const BOX_MOD: &str = r"D:\Games\ACE Server\Server\Mods\Dereth.Network";

/// The scripts the Empyrean world on the Windows machine is sent by a first preflight, in order.
fn box_emp_preflight_scripts() -> [String; 3] {
    let d = BOX_EMP;
    let dbs = format!(
        "@('{d}\\shard.db', '{d}\\shard.db-wal', '{d}\\shard.db-shm', '{d}\\auth.db', '{d}\\auth.db-wal', '{d}\\auth.db-shm')"
    );
    [
        format!(
            "# box-emp on world-box: stopped, and its configuration staged
{SETTINGS}{STOP_EMPYREAN}$stage = Join-Path $HOME '.dereth-preflight\\box-emp'
if (Test-Path -LiteralPath $stage) {{ Remove-Item -LiteralPath $stage -Recurse -Force }}
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item -LiteralPath '{d}\\empyrean.toml' -Destination (Join-Path $stage 'config')
"
        ),
        format!(
            "# box-emp on world-box: its files as they are, kept beside it
{SETTINGS}$backup = '{d}\\.preflight-backup'
if (Test-Path -LiteralPath $backup) {{ Remove-Item -LiteralPath $backup -Recurse -Force }}
New-Item -ItemType Directory -Force -Path (Join-Path $backup 'db') | Out-Null
Copy-Item -LiteralPath '{d}\\empyrean-server.exe' -Destination (Join-Path $backup 'replaced') -Recurse
Copy-Item -LiteralPath '{d}\\empyrean.toml' -Destination (Join-Path $backup 'config')
foreach ($file in {dbs}) {{
  if (Test-Path -LiteralPath $file) {{ Copy-Item -LiteralPath $file -Destination (Join-Path $backup 'db') }}
}}
"
        ),
        format!(
            "# box-emp on world-box: the build and its configuration put in place, and started
{SETTINGS}$stage = Join-Path $HOME '.dereth-preflight\\box-emp'
Copy-Item -LiteralPath (Join-Path $stage 'build') -Destination '{d}\\empyrean-server.exe' -Force
Copy-Item -LiteralPath (Join-Path $stage 'config') -Destination '{d}\\empyrean.toml' -Force
Remove-Item -LiteralPath $stage -Recurse -Force
{START_EMPYREAN}"
        ),
    ]
}

/// The script that puts the Empyrean world on the Windows machine back.
fn box_emp_restore_script() -> String {
    let d = BOX_EMP;
    let dbs = format!(
        "@('{d}\\shard.db', '{d}\\shard.db-wal', '{d}\\shard.db-shm', '{d}\\auth.db', '{d}\\auth.db-wal', '{d}\\auth.db-shm')"
    );
    format!(
        "# box-emp on world-box: put back as it was before the preflight
{SETTINGS}{STOP_EMPYREAN}$backup = '{d}\\.preflight-backup'
Copy-Item -LiteralPath (Join-Path $backup 'replaced') -Destination '{d}\\empyrean-server.exe' -Recurse -Force
Copy-Item -LiteralPath (Join-Path $backup 'config') -Destination '{d}\\empyrean.toml' -Force
foreach ($file in {dbs}) {{
  $kept = Join-Path (Join-Path $backup 'db') (Split-Path -Leaf $file)
  if (Test-Path -LiteralPath $kept) {{ Copy-Item -LiteralPath $kept -Destination $file -Force }}
  elseif (Test-Path -LiteralPath $file) {{ Remove-Item -LiteralPath $file -Force }}
}}
{START_EMPYREAN}Remove-Item -LiteralPath $backup -Recurse -Force
"
    )
}

#[test]
fn the_setup_file_names_the_hub_and_the_worlds_and_refuses_what_it_cannot_use() {
    let c = cfg();
    assert_eq!(c.remote, "origin");
    assert_eq!(c.github_repo, "dereth-network/dereth");
    assert_eq!(c.hub.listen, "127.0.0.1:8650");
    assert_eq!(c.dev_hub_link(), "wss://dev-hub.example.org");
    assert_eq!(c.worlds[1].kind, Kind::Ace);
    assert_eq!(
        c.release_ace_dir().as_deref(),
        Some(Path::new("D:\\ACE\\Server"))
    );
    assert_eq!(c.worlds[0].config_file(), "D:\\worlds\\emp\\empyrean.toml");
    assert_eq!(
        c.worlds[1].config_file(),
        "D:\\ACE\\Server\\Mods\\Dereth.Network\\Settings.json"
    );
    assert_eq!(c.worlds[2].replaced(), "/srv/emp/empyrean-server");
    let names = |with: &[String]| -> Vec<String> {
        c.worlds_for(with)
            .expect("worlds")
            .iter()
            .map(|w| w.name.clone())
            .collect()
    };
    assert_eq!(
        names(&[]),
        ["emp", "ace"],
        "an optional world only when asked"
    );
    assert_eq!(names(&["vm".to_owned()]), ["emp", "ace", "vm"]);
    assert!(c.worlds_for(&["nowhere".to_owned()]).is_err());

    for (bad, why) in [
        (format!("{SETUP}\nsurprise = 1\n"), "an unknown setting"),
        (
            SETUP.replace("discord_client_id = \"555\"\n", ""),
            "a secret with no client id",
        ),
        (
            SETUP.replace("https://dev-hub", "ftp://dev-hub"),
            "a public address that is not https",
        ),
        (
            SETUP.replace("name = \"ace\"", "name = \"emp\""),
            "two worlds of one name",
        ),
    ] {
        assert!(Config::parse(&bad).is_err(), "{why}");
    }

    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    assert_eq!(
        super::config::default_path(&env(&[("APPDATA", "C:\\Users\\o\\AppData\\Roaming")]), true),
        Some(
            Path::new("C:\\Users\\o\\AppData\\Roaming")
                .join("Dereth")
                .join("preflight.toml")
        )
    );
    assert_eq!(
        super::config::default_path(
            &env(&[("DERETH_PREFLIGHT", "E:\\p.toml"), ("APPDATA", "C:\\x")]),
            true
        ),
        Some(Path::new("E:\\p.toml").to_path_buf())
    );
    assert_eq!(
        super::config::default_path(&env(&[("HOME", "/home/o")]), false),
        Some(Path::new("/home/o/.config/dereth/preflight.toml").to_path_buf())
    );
}

#[test]
fn a_world_names_the_machine_it_runs_on_and_that_machine_says_what_it_runs() {
    let c = remote_cfg();
    let places: Vec<(&str, Option<(Os, &str)>)> = c
        .worlds
        .iter()
        .map(|w| {
            (
                w.name.as_str(),
                match w.place() {
                    Place::Here => None,
                    Place::Windows(h) | Place::Linux(h) => Some((h.os, h.ssh.as_str())),
                },
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            ("box-emp", Some((Os::Windows, "owner@world-box"))),
            ("box-ace", Some((Os::Windows, "owner@world-box"))),
            ("infiltration", Some((Os::Linux, "owner@world-vm"))),
        ],
        "two worlds share a machine"
    );
    // Each machine spells its own paths.
    assert_eq!(
        c.worlds[0].config_file(),
        "C:\\Worlds\\Bob's Empyrean Dev\\empyrean.toml"
    );
    assert_eq!(
        c.worlds[0].replaced(),
        "C:\\Worlds\\Bob's Empyrean Dev\\empyrean-server.exe"
    );
    assert_eq!(
        c.worlds[1].config_file(),
        "D:\\Games\\ACE Server\\Server\\Mods\\Dereth.Network\\Settings.json"
    );
    assert_eq!(c.worlds[2].config_file(), "/srv/empyrean/empyrean.toml");
    assert_eq!(c.machines[0].account(), Some("owner"));
    assert_eq!(c.machines[1].target(), "x86_64-unknown-linux-gnu.2.28");
    assert_eq!(cfg().machines[0].target(), "x86_64-unknown-linux-gnu");
    assert_eq!(
        steps::rust_target("x86_64-unknown-linux-gnu.2.28"),
        "x86_64-unknown-linux-gnu"
    );
    assert_eq!(
        steps::rust_target("aarch64-unknown-linux-gnu"),
        "aarch64-unknown-linux-gnu"
    );
    assert_eq!(
        c.release_ace_dir().as_deref(),
        Some(
            Path::new("D:\\preflight")
                .join("ace")
                .join("box-ace")
                .as_path()
        ),
        "with no ACE world here, the copy of the other's assemblies"
    );

    for (bad, why) in [
        (
            REMOTE.replace("machine = \"world-vm\"", "machine = \"nowhere\""),
            "no such machine",
        ),
        (
            REMOTE.replace(
                "os = \"windows\"",
                "os = \"windows\"\ntarget = \"x86_64-pc-windows-gnu\"",
            ),
            "a target for a Windows machine, whose builds are this one's",
        ),
        (
            REMOTE.replace(
                "kind = \"ace\"\nmachine = \"world-box\"",
                "kind = \"ace\"\nmachine = \"world-vm\"",
            ),
            "an ACE world on Linux",
        ),
        (
            REMOTE.replace("name = \"box-emp\"", "name = \"box emp\""),
            "a world's name with a space, which goes in paths",
        ),
        (
            REMOTE.replace("name = \"world-vm\"", "name = \"world-box\""),
            "two machines of one name",
        ),
        (
            REMOTE.replace("os = \"linux\"", "os = \"plan9\""),
            "an unknown system",
        ),
    ] {
        assert!(Config::parse(&bad).is_err(), "{why}");
    }

    // A setup file written before nothing was built on a world's machine says what to do now.
    let old = "work_dir = 'D:\\p'\n[hub]\nssh = \"h\"\nremote_db = \"/d\"\npublic_url = \"https://x\"\n\n[[world]]\nname = \"vm\"\nkind = \"empyrean\"\nservice = \"empyrean\"\ndir = \"/srv/emp\"\nssh = \"owner@vm\"\nbuild = \"cargo build\"\nbinary = \"/home/o/empyrean-server\"\n";
    let e = Config::parse(old).expect_err("refused");
    assert!(
        e.contains("vm: `build` and `binary` are gone")
            && e.contains("cargo zigbuild")
            && e.contains("Take them out"),
        "{e}"
    );
    assert!(e.contains("vm: a world names its machine"), "{e}");
}

#[test]
fn a_change_belongs_to_the_products_built_from_its_package_and_each_takes_its_release() {
    let packages: Vec<(String, String)> = [
        ("dereth-primitives", "core/primitives"),
        ("dereth-network-protocol", "network/protocol"),
        ("dereth-network-hub", "network/hub"),
        ("empyrean-world", "empyrean/crates/world"),
        ("empyrean-server", "empyrean/server"),
        ("dereth-client", "dereth/client"),
        ("dereth-launch", "launcher/crates/launch"),
    ]
    .iter()
    .map(|(n, d)| ((*n).to_owned(), (*d).to_owned()))
    .collect();
    let set = |names: &[&str]| {
        names
            .iter()
            .map(|n| (*n).to_owned())
            .collect::<BTreeSet<_>>()
    };
    let depends: BTreeMap<Product, BTreeSet<String>> = [
        (
            Product::Hub,
            set(&[
                "dereth-network-hub",
                "dereth-network-protocol",
                "dereth-primitives",
            ]),
        ),
        (
            Product::Empyrean,
            set(&[
                "empyrean-server",
                "empyrean-world",
                "dereth-network-protocol",
                "dereth-primitives",
            ]),
        ),
        (
            Product::Dereth,
            set(&["dereth-client", "dereth-primitives", "dereth-launch"]),
        ),
    ]
    .into_iter()
    .collect();
    let of = |paths: &[&str]| {
        let changed: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
        plan::products_of(&changed, &packages, &depends, &BTreeMap::new())
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert_eq!(of(&["network/hub/src/core.rs"]), [Product::Hub]);
    assert_eq!(
        of(&["network/protocol/src/lib.rs"]),
        [Product::Hub, Product::Empyrean]
    );
    assert_eq!(
        of(&["network/ace-mod/Dereth.Network/Core/Wire.cs"]),
        [Product::Ace]
    );
    assert_eq!(
        of(&["core/primitives/src/lib.rs"]),
        [Product::Hub, Product::Empyrean, Product::Dereth]
    );
    assert_eq!(
        of(&["launcher/ui/app.js", "launcher/crates/launch/src/pad.rs"]),
        [Product::Launcher, Product::Dereth]
    );
    assert_eq!(
        of(&["docs/network/03-world-behaviour.md", "README.md"]),
        [] as [Product; 0]
    );
    // A lock file by itself is no product's: the crates that moved in it say whose it is.
    assert_eq!(
        of(&["Cargo.lock", "launcher/Cargo.lock"]),
        [] as [Product; 0]
    );
    let moved: BTreeMap<Product, Vec<String>> =
        [(Product::Hub, vec!["serde 1.0.210 -> 1.0.214".to_owned()])].into();
    assert_eq!(
        plan::products_of(&["Cargo.lock".to_owned()], &packages, &depends, &moved)
            .into_iter()
            .collect::<Vec<_>>(),
        [Product::Hub]
    );
    // Lyceum is released for its own folder's changes, the sample it carries among them, and not
    // for the client's drawing it is built on.
    assert_eq!(of(&["lyceum/editor/src/start.rs"]), [Product::Lyceum]);
    assert_eq!(of(&["lyceum/sample/world.lock"]), [Product::Lyceum]);
    assert_eq!(
        of(&[
            "lyceum/crates/foundry/src/lib.rs",
            "core/primitives/src/lib.rs"
        ]),
        [
            Product::Hub,
            Product::Empyrean,
            Product::Dereth,
            Product::Lyceum
        ]
    );
    assert!(Product::ALL.contains(&Product::Lyceum));
    assert_eq!(Product::Lyceum.command_name(), "lyceum");
    assert_eq!(plan::lyceum_bump().0, Bump::Patch);
    // The web client carries Dereth's version: a change to it alone is a Dereth release, and the
    // plan says so.
    assert_eq!(of(&["dereth/web/www/play.js"]), [Product::Dereth]);
    assert_eq!(of(&["dereth\\web\\src\\front.rs"]), [Product::Dereth]);
    let web_alone = |paths: &[&str]| {
        let changed: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
        plan::web_alone(&changed, &packages, &depends, &BTreeMap::new())
    };
    assert!(web_alone(&["dereth/web/www/play.js", "docs/x.md"]));
    let client_moved: BTreeMap<Product, Vec<String>> =
        [(Product::Dereth, vec!["wgpu 27.0.0 -> 27.0.1".to_owned()])].into();
    assert!(
        !plan::web_alone(
            &["dereth/web/www/play.js".to_owned(), "Cargo.lock".to_owned()],
            &packages,
            &depends,
            &client_moved
        ),
        "the client's crates moved too"
    );
    assert!(!web_alone(&[
        "dereth/web/www/play.js",
        "dereth/client/src/main.rs"
    ]));
    assert!(!web_alone(&["core/primitives/src/lib.rs"]), "the client's");
    assert!(!web_alone(&["docs/x.md"]), "no Dereth release at all");
    let (bump, why) = plan::dereth_bump(true);
    assert_eq!(bump, Bump::Patch);
    assert!(
        why.starts_with("the web client's changes alone: it carries Dereth's version"),
        "{why}"
    );
    assert!(plan::dereth_bump(false)
        .1
        .contains("the web client's changes"));

    assert_eq!(
        plan::next_version("0.3.1", Bump::Patch).as_deref(),
        Ok("0.3.2")
    );
    assert_eq!(
        plan::next_version("0.3.1", Bump::Minor).as_deref(),
        Ok("0.4.0")
    );
    assert_eq!(
        plan::next_version("0.4.0-rc.2", Bump::Minor).as_deref(),
        Ok("0.4.0")
    );
    // A tree set ahead to the next minor release ships it, not a patch past it.
    assert_eq!(
        plan::next_version("0.5.0-dev", Bump::Patch).as_deref(),
        Ok("0.5.0")
    );
    assert_eq!(
        plan::hub_schema("x\npub const SCHEMA_VERSION: i64 = 10;\n"),
        Some(10)
    );
    assert_eq!(plan::hub_bump(Some(10), Some(11)).0, Bump::Minor);
    assert_eq!(plan::hub_bump(Some(10), Some(10)).0, Bump::Patch);
    assert_eq!(
        plan::empyrean_bump(Some("it migrates the shard")).0,
        Bump::Minor
    );
    let (bump, why) = plan::yalain_bump(Some("its world database goes from v0.37.0 to v0.38.0"));
    assert_eq!(bump, Bump::Minor);
    assert!(why.contains("v0.38.0"), "{why}");
    assert_eq!(plan::yalain_bump(None).0, Bump::Patch);

    let mut stamped = BTreeMap::new();
    assert_eq!(
        plan::stamp(Product::Hub, "0.2.2", &mut stamped),
        "0.2.2-rc.1"
    );
    assert_eq!(
        plan::stamp(Product::Hub, "0.2.2", &mut stamped),
        "0.2.2-rc.2"
    );
    assert_eq!(
        plan::stamp(Product::Empyrean, "0.2.2", &mut stamped),
        "0.2.2-rc.1",
        "each product its own"
    );
}

/// A lock file's text: each crate as (name, version, from crates.io, its dependency entries).
fn lock_text(crates: &[(&str, &str, bool, &[&str])]) -> String {
    let mut text = "# This file is automatically @generated by Cargo.\nversion = 4\n".to_owned();
    for (name, version, registry, deps) in crates {
        text.push_str(&format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
        ));
        if *registry {
            text.push_str(
                "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
                 checksum = \"0000\"\n",
            );
        }
        if !deps.is_empty() {
            text.push_str("dependencies = [\n");
            for d in *deps {
                text.push_str(&format!(" \"{d}\",\n"));
            }
            text.push_str("]\n");
        }
    }
    text
}

/// The main workspace's lock at `main`: the hub, Empyrean and the client over shared crates, two
/// versions of `getrandom` side by side.
fn main_lock() -> Vec<(&'static str, &'static str, bool, &'static [&'static str])> {
    vec![
        ("dereth-primitives", "0.4.6", false, &["serde"]),
        (
            "dereth-network-hub",
            "0.3.1",
            false,
            &["dereth-primitives", "getrandom 0.2.15", "rusqlite"],
        ),
        (
            "empyrean-server",
            "0.3.4",
            false,
            &["dereth-primitives", "getrandom 0.3.1", "ureq"],
        ),
        (
            "dereth-client",
            "0.4.6",
            false,
            &["dereth-primitives", "wgpu"],
        ),
        ("dereth-launch", "0.4.6", false, &["serde"]),
        ("serde", "1.0.210", true, &[]),
        ("getrandom", "0.2.15", true, &[]),
        ("getrandom", "0.3.1", true, &[]),
        ("rusqlite", "0.37.0", true, &[]),
        ("ureq", "3.1.0", true, &[]),
        ("wgpu", "27.0.0", true, &[]),
    ]
}

/// The moves `lock_moves` finds when only the main workspace's lock changed, from `before` to
/// `after`.
fn moves(before: &str, after: &str) -> BTreeMap<Product, Vec<String>> {
    let (before, after) = (before.to_owned(), after.to_owned());
    plan::lock_moves(
        &["Cargo.lock".to_owned()],
        &move |lock| {
            assert_eq!(lock, "Cargo.lock");
            (before.clone(), after.clone())
        },
        &BTreeMap::new(),
    )
    .expect("both locks read")
}

#[test]
fn a_lock_change_counts_only_for_the_products_whose_crates_moved() {
    let before = lock_text(&main_lock());

    // A crate only the client is built from: Dereth's release alone, and the reason is the crate.
    let mut lock = main_lock();
    lock.iter_mut().find(|c| c.0 == "wgpu").expect("wgpu").1 = "27.0.1";
    let found = moves(&before, &lock_text(&lock));
    assert_eq!(found.keys().copied().collect::<Vec<_>>(), [Product::Dereth]);
    assert_eq!(found[&Product::Dereth], ["wgpu 27.0.0 -> 27.0.1"]);

    // A crate every product is built from: each of them, each with its reason.
    let mut lock = main_lock();
    lock.iter_mut().find(|c| c.0 == "serde").expect("serde").1 = "1.0.214";
    let found = moves(&before, &lock_text(&lock));
    assert_eq!(
        found.keys().copied().collect::<Vec<_>>(),
        [Product::Hub, Product::Empyrean, Product::Dereth]
    );
    assert_eq!(
        plan::moves_why(&found[&Product::Hub]),
        "its dependencies moved: serde 1.0.210 -> 1.0.214"
    );

    // Of two versions of one crate, only the one a product is built from counts for it.
    let mut lock = main_lock();
    lock.iter_mut()
        .find(|c| c.0 == "getrandom" && c.1 == "0.3.1")
        .expect("getrandom 0.3")
        .1 = "0.3.4";
    lock.iter_mut()
        .find(|c| c.0 == "empyrean-server")
        .expect("server")
        .3 = &["dereth-primitives", "getrandom 0.3.4", "ureq"];
    let found = moves(&before, &lock_text(&lock));
    assert_eq!(
        found.keys().copied().collect::<Vec<_>>(),
        [Product::Empyrean]
    );
    assert_eq!(found[&Product::Empyrean], ["getrandom 0.3.1 -> 0.3.4"]);

    // New workspace crates and the crates they bring, which no product is built from yet: none.
    let mut lock = main_lock();
    lock.extend([
        (
            "dereth-plugin-host",
            "0.1.0",
            false,
            &["dereth-primitives", "mlua"][..],
        ),
        ("mlua", "0.12.1", false, &["bstr", "serde"][..]),
        ("bstr", "1.12.0", true, &[][..]),
    ]);
    assert_eq!(moves(&before, &lock_text(&lock)), BTreeMap::new());

    // Once the client uses them, they are Dereth's: the crate it now pins from crates.io is said
    // as added. The path crates are their folders' to say (`products_of`).
    lock.iter_mut()
        .find(|c| c.0 == "dereth-client")
        .expect("client")
        .3 = &["dereth-primitives", "dereth-plugin-host", "wgpu"];
    let found = moves(&before, &lock_text(&lock));
    assert_eq!(found.keys().copied().collect::<Vec<_>>(), [Product::Dereth]);
    assert_eq!(found[&Product::Dereth], ["bstr 1.12.0 (added)"]);

    // A release's own version moves in the lock with its manifest: that is no crate moving.
    let mut lock = main_lock();
    for c in lock.iter_mut().filter(|c| !c.2) {
        c.1 = "0.9.9";
    }
    assert_eq!(moves(&before, &lock_text(&lock)), BTreeMap::new());

    // A crate a product no longer uses is said as removed.
    let mut lock = main_lock();
    lock.retain(|c| c.0 != "rusqlite");
    lock.iter_mut()
        .find(|c| c.0 == "dereth-network-hub")
        .expect("hub")
        .3 = &["dereth-primitives", "getrandom 0.2.15"];
    let found = moves(&before, &lock_text(&lock));
    assert_eq!(found[&Product::Hub], ["rusqlite 0.37.0 (removed)"]);
    assert_eq!(found.len(), 1);

    // An unchanged lock moves nothing, and a lock that is not among the changed files is not read.
    assert_eq!(moves(&before, &before), BTreeMap::new());
    let unread = plan::lock_moves(
        &["network/hub/src/core.rs".to_owned()],
        &|_| panic!("no lock changed"),
        &BTreeMap::new(),
    )
    .expect("nothing to read");
    assert!(unread.is_empty());
    assert!(plan::lock_moves(
        &["Cargo.lock".to_owned()],
        &|_| { (before.clone(), "[[package]]\nname = 3".to_owned()) },
        &BTreeMap::new()
    )
    .is_err());
}

#[test]
fn the_launchers_own_lock_is_weighed_for_the_launcher_alone() {
    let launcher = |tauri: &str| {
        lock_text(&[
            (
                "dereth-launcher",
                "0.4.6",
                false,
                &["dereth-launch", "tauri"],
            ),
            ("dereth-launch", "0.4.6", false, &["serde"]),
            ("tauri", tauri, true, &["serde"]),
            ("serde", "1.0.210", true, &[]),
        ])
    };
    let found = plan::lock_moves(
        &["launcher/Cargo.lock".to_owned()],
        &|lock| {
            assert_eq!(lock, "launcher/Cargo.lock");
            (launcher("2.8.0"), launcher("2.9.1"))
        },
        &BTreeMap::new(),
    )
    .expect("both locks read");
    assert_eq!(
        found.keys().copied().collect::<Vec<_>>(),
        [Product::Launcher]
    );
    assert_eq!(found[&Product::Launcher], ["tauri 2.8.0 -> 2.9.1"]);
    // A launcher lock that is new on the branch is all added.
    let found = plan::lock_moves(
        &["launcher/Cargo.lock".to_owned()],
        &|_| (String::new(), launcher("2.9.1")),
        &BTreeMap::new(),
    )
    .expect("both locks read");
    assert_eq!(
        found[&Product::Launcher],
        ["serde 1.0.210 (added)", "tauri 2.9.1 (added)"]
    );
    // A crate taken from a git commit instead names where it is from.
    let from_git = launcher("2.9.1").replace(
        "name = \"tauri\"\nversion = \"2.9.1\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"",
        "name = \"tauri\"\nversion = \"2.9.1\"\nsource = \"git+https://example.org/tauri#0123abc\"",
    );
    let found = plan::lock_moves(
        &["launcher/Cargo.lock".to_owned()],
        &|_| (launcher("2.9.1"), from_git.clone()),
        &BTreeMap::new(),
    )
    .expect("both locks read");
    assert_eq!(
        found[&Product::Launcher],
        ["tauri 2.9.1 -> 2.9.1 (git+https://example.org/tauri#0123abc)"]
    );

    let many: Vec<String> = (1..=6).map(|i| format!("c{i} 1.0.0 -> 1.0.1")).collect();
    assert_eq!(
        plan::moves_why(&many),
        "its dependencies moved: c1 1.0.0 -> 1.0.1, c2 1.0.0 -> 1.0.1, c3 1.0.0 -> 1.0.1, \
         c4 1.0.0 -> 1.0.1 and 2 more"
    );
}

/// A `cargo metadata` answer for a workspace of `members`: each package as its name, its folder
/// under `/w` for a path crate (none for one from crates.io), and its dependencies as `name`,
/// `name:build`, `name:dev` or `name:normal+dev`.
fn metadata(members: &[&str], packages: &[(&str, Option<&str>, &[&str])]) -> serde_json::Value {
    use serde_json::{json, Value};
    const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
    let id = |name: &str| match packages.iter().find(|p| p.0 == name).and_then(|p| p.1) {
        Some(dir) => format!("path+file:///w/{dir}#{name}@0.1.0"),
        None => format!("{CRATES_IO}#{name}@1.0.0"),
    };
    let listed: Vec<Value> = packages
        .iter()
        .map(|(name, dir, _)| {
            json!({
                "name": name,
                "id": id(name),
                "source": if dir.is_some() { Value::Null } else { json!(CRATES_IO) },
                "manifest_path": match dir {
                    Some(d) => format!("/w/{d}/Cargo.toml"),
                    None => format!("/home/me/.cargo/registry/src/index/{name}-1.0.0/Cargo.toml"),
                },
            })
        })
        .collect();
    let nodes: Vec<Value> = packages
        .iter()
        .map(|(name, _, deps)| {
            let deps: Vec<Value> = deps
                .iter()
                .map(|d| {
                    let (dep, kinds) = d.split_once(':').unwrap_or((d, "normal"));
                    let kinds: Vec<Value> = kinds
                        .split('+')
                        .map(|k| {
                            let kind = if k == "normal" { Value::Null } else { json!(k) };
                            json!({ "kind": kind, "target": null })
                        })
                        .collect();
                    json!({ "name": dep.replace('-', "_"), "pkg": id(dep), "dep_kinds": kinds })
                })
                .collect();
            json!({ "id": id(name), "deps": deps })
        })
        .collect();
    json!({
        "packages": listed,
        "workspace_members": members.iter().map(|m| id(m)).collect::<Vec<_>>(),
        "resolve": { "nodes": nodes },
    })
}

/// The main workspace and the launcher's, as `cargo metadata` reads them: the hub, Empyrean's
/// server and import tool, and the client, the web client and the launcher, over shared crates,
/// a vendored crate, and crates only tests are built with; and Asheron's Call 2's client and
/// server over a core crate of their own.
fn workspaces() -> plan::Built {
    let main = metadata(
        &[
            "auberean-client",
            "yalain",
            "auberean-dat",
            "dereth-network-hub",
            "empyrean-server",
            "empyrean-import",
            "empyrean-relay",
            "empyrean-content",
            "empyrean-testkit",
            "dereth-client-runtime",
            "dereth-client",
            "dereth-web",
            "dereth-web-front",
            "auberean-web",
            "dereth-launch",
            "dereth-primitives",
        ],
        &[
            (
                "auberean-client",
                Some("auberean/client"),
                &["auberean-dat"],
            ),
            ("yalain", Some("yalain/server"), &["auberean-dat"]),
            ("auberean-dat", Some("core/auberean-dat"), &[]),
            (
                "dereth-network-hub",
                Some("network/hub"),
                &["dereth-primitives", "tempfile:dev"],
            ),
            (
                "empyrean-server",
                Some("empyrean/server"),
                &[
                    "dereth-primitives",
                    "embed-resource:build",
                    "empyrean-testkit:dev",
                ],
            ),
            (
                "empyrean-import",
                Some("empyrean/import"),
                &["empyrean-content"],
            ),
            (
                "empyrean-relay",
                Some("empyrean/relay"),
                &["dereth-primitives"],
            ),
            (
                "empyrean-content",
                Some("empyrean/crates/content"),
                &["dereth-primitives"],
            ),
            (
                "empyrean-testkit",
                Some("empyrean/testkit"),
                &["dereth-client-runtime"],
            ),
            (
                "dereth-client-runtime",
                Some("core/client-runtime"),
                &["dereth-primitives", "symphonia"],
            ),
            (
                "dereth-client",
                Some("dereth/client"),
                &["dereth-client-runtime", "dereth-launch", "mlua"],
            ),
            ("dereth-web", Some("dereth/web"), &["dereth-client-runtime"]),
            (
                "dereth-web-front",
                Some("dereth/web/front"),
                &["dereth-launch"],
            ),
            ("auberean-web", Some("auberean/web"), &["auberean-dat"]),
            (
                "dereth-launch",
                Some("launcher/crates/launch"),
                &["dereth-primitives"],
            ),
            ("mlua", Some("vendor/mlua"), &["bstr"]),
            (
                "dereth-primitives",
                Some("core/primitives"),
                &["serde", "proptest:dev"],
            ),
            ("serde", None, &[]),
            ("tempfile", None, &[]),
            ("embed-resource", None, &[]),
            ("symphonia", None, &[]),
            ("bstr", None, &[]),
            ("proptest", None, &[]),
        ],
    );
    let launcher = metadata(
        &["dereth-launcher"],
        &[
            (
                "dereth-launcher",
                Some("launcher"),
                &["dereth-launch:normal+dev", "tauri", "tempfile:dev"],
            ),
            (
                "dereth-launch",
                Some("launcher/crates/launch"),
                &["dereth-primitives"],
            ),
            ("dereth-primitives", Some("core/primitives"), &["serde"]),
            ("tauri", None, &["serde"]),
            ("serde", None, &[]),
            ("tempfile", None, &[]),
        ],
    );
    plan::Built::read(
        &[("Cargo.lock", main), ("launcher/Cargo.lock", launcher)],
        Path::new("/w"),
    )
}

/// The main workspace's lock, as `workspaces` resolves it.
fn workspace_lock() -> Vec<(&'static str, &'static str, bool, &'static [&'static str])> {
    vec![
        (
            "dereth-network-hub",
            "0.3.1",
            false,
            &["dereth-primitives", "tempfile"],
        ),
        (
            "empyrean-server",
            "0.3.4",
            false,
            &["dereth-primitives", "embed-resource", "empyrean-testkit"],
        ),
        ("empyrean-import", "0.3.4", false, &["empyrean-content"]),
        ("empyrean-relay", "0.3.4", false, &["dereth-primitives"]),
        ("empyrean-content", "0.3.4", false, &["dereth-primitives"]),
        (
            "empyrean-testkit",
            "0.3.4",
            false,
            &["dereth-client-runtime"],
        ),
        (
            "dereth-client-runtime",
            "0.0.0",
            false,
            &["dereth-primitives", "symphonia"],
        ),
        (
            "dereth-client",
            "0.4.6",
            false,
            &["dereth-client-runtime", "dereth-launch", "mlua"],
        ),
        ("dereth-web", "0.4.6", false, &["dereth-client-runtime"]),
        ("dereth-web-front", "0.4.6", false, &["dereth-launch"]),
        ("auberean-web", "0.1.2", false, &["auberean-dat"]),
        ("dereth-launch", "0.4.6", false, &["dereth-primitives"]),
        ("mlua", "0.12.1", false, &["bstr"]),
        ("dereth-primitives", "0.0.0", false, &["proptest", "serde"]),
        ("serde", "1.0.210", true, &[]),
        ("tempfile", "3.20.0", true, &[]),
        ("embed-resource", "3.0.5", true, &[]),
        ("symphonia", "0.5.4", true, &[]),
        ("bstr", "1.12.0", true, &[]),
        ("proptest", "1.7.0", true, &[]),
    ]
}

#[test]
fn a_product_is_built_from_what_it_ships_through_normal_and_build_dependencies_alone() {
    let built = workspaces();
    let set = |names: &[&str]| {
        names
            .iter()
            .map(|n| (*n).to_owned())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        built.depends,
        [
            (
                Product::Hub,
                set(&["dereth-network-hub", "dereth-primitives"])
            ),
            (
                Product::Empyrean,
                set(&[
                    "empyrean-server",
                    "empyrean-import",
                    "empyrean-relay",
                    "empyrean-content",
                    "dereth-primitives"
                ])
            ),
            (
                Product::Launcher,
                set(&["dereth-launcher", "dereth-launch", "dereth-primitives"])
            ),
            (
                Product::Dereth,
                set(&[
                    "empyrean-relay",
                    "dereth-client",
                    "dereth-client-runtime",
                    "dereth-web",
                    "dereth-web-front",
                    "auberean-web",
                    "auberean-dat",
                    "dereth-launch",
                    "dereth-primitives",
                    "mlua"
                ])
            ),
            (Product::Auberean, set(&["auberean-client", "auberean-dat"])),
            (Product::Yalain, set(&["yalain", "auberean-dat"])),
        ]
        .into()
    );
    assert_eq!(
        built.dev_only,
        [
            ("dereth-launcher", set(&["tempfile"])),
            ("dereth-network-hub", set(&["tempfile"])),
            ("dereth-primitives", set(&["proptest"])),
            ("empyrean-server", set(&["empyrean-testkit"])),
        ]
        .map(|(p, s)| (p.to_owned(), s))
        .into()
    );
    assert!(built
        .packages
        .contains(&("mlua".to_owned(), "vendor/mlua".to_owned())));
    assert!(built
        .packages
        .contains(&("dereth-launcher".to_owned(), "launcher".to_owned())));
    assert!(
        built.packages.iter().all(|(n, _)| n != "serde"),
        "a crate from crates.io has no folder here"
    );
    assert_eq!(built.missing, []);
    // A shipped package no workspace holds is said, not passed over.
    let short = plan::Built::read(
        &[(
            "Cargo.lock",
            metadata(
                &["empyrean-server"],
                &[("empyrean-server", Some("empyrean/server"), &[])],
            ),
        )],
        Path::new("/w"),
    );
    assert!(short
        .missing
        .contains(&(Product::Empyrean, "empyrean-import")));

    let of = |path: &str| {
        plan::products_of(
            &[path.to_owned()],
            &built.packages,
            &built.depends,
            &BTreeMap::new(),
        )
        .into_iter()
        .collect::<Vec<_>>()
    };
    // Empyrean's release ships its import tool, and what the tool is built from.
    assert_eq!(of("empyrean/import/src/main.rs"), [Product::Empyrean]);
    assert_eq!(
        of("empyrean/crates/content/src/lib.rs"),
        [Product::Empyrean]
    );
    // A crate only tests are built with ships in nothing, nor does what only it brings.
    assert_eq!(of("empyrean/testkit/src/lib.rs"), [] as [Product; 0]);
    assert_eq!(of("core/client-runtime/src/audio.rs"), [Product::Dereth]);
    assert_eq!(
        of("empyrean/relay/src/main.rs"),
        [Product::Empyrean, Product::Dereth],
        "the relay comes with both"
    );
    // A vendored crate outside the workspace is its users'.
    assert_eq!(of("vendor/mlua/src/lua.rs"), [Product::Dereth]);
    assert_eq!(
        of("launcher/crates/launch/src/pad.rs"),
        [Product::Launcher, Product::Dereth]
    );
    assert_eq!(
        of("core/primitives/src/lib.rs"),
        [
            Product::Hub,
            Product::Empyrean,
            Product::Launcher,
            Product::Dereth
        ]
    );
    // Asheron's Call 2's core is its client's, its server's and the web client's, whose one release
    // carries both games; the world builder is released for its own folder, as Lyceum is.
    assert_eq!(
        of("core/auberean-dat/src/lib.rs"),
        [Product::Dereth, Product::Auberean, Product::Yalain]
    );
    // Auberean's browser module is released with the web client alone.
    assert_eq!(of("auberean/web/src/browser.rs"), [Product::Dereth]);
    assert_eq!(of("yalain/server/src/main.rs"), [Product::Yalain]);
    assert_eq!(of("athenaeum/editor/src/main.rs"), [Product::Athenaeum]);

    // What the release packaging builds for Empyrean is what Empyrean ships.
    assert_eq!(
        Product::Empyrean
            .ships()
            .iter()
            .map(|(_, p)| *p)
            .collect::<Vec<_>>(),
        crate::package::binaries().collect::<Vec<_>>()
    );
}

#[test]
fn a_crate_moving_under_a_dev_dependency_alone_releases_nothing() {
    let built = workspaces();
    let before = lock_text(&workspace_lock());
    let moved = |name: &str, to: &'static str| {
        let mut lock = workspace_lock();
        lock.iter_mut().find(|c| c.0 == name).expect("a crate").1 = to;
        let after = lock_text(&lock);
        plan::lock_moves(
            &["Cargo.lock".to_owned()],
            &|_| (before.clone(), after.clone()),
            &built.dev_only,
        )
        .expect("both locks read")
        .into_keys()
        .collect::<Vec<_>>()
    };
    // Only tests are built with these.
    assert_eq!(moved("tempfile", "3.23.0"), [] as [Product; 0]);
    assert_eq!(moved("proptest", "1.8.0"), [] as [Product; 0]);
    // Empyrean reaches it only through its test kit; the client is built with it.
    assert_eq!(moved("symphonia", "0.5.5"), [Product::Dereth]);
    // A build dependency builds the release.
    assert_eq!(moved("embed-resource", "3.0.6"), [Product::Empyrean]);
    // Under the vendored crate.
    assert_eq!(moved("bstr", "1.13.1"), [Product::Dereth]);
    assert_eq!(
        moved("serde", "1.0.214"),
        [Product::Hub, Product::Empyrean, Product::Dereth]
    );
}

#[test]
fn a_worlds_hub_setting_is_changed_alone_and_put_back_as_it_was() {
    let (t, old) = edit::empyrean_hub(EMP_TOML, "wss://dev-hub.example.org").expect("edited");
    assert_eq!(old.as_deref(), Some("wss://hub.dereth.network"));
    assert_eq!(
        t,
        EMP_TOML.replace("wss://hub.dereth.network", "wss://dev-hub.example.org")
    );
    assert_eq!(
        edit::empyrean_hub_back(&t, old.as_deref()).expect("back"),
        EMP_TOML
    );

    let unset = "[server]\nworld_name = \"Dev\"\n\n[federation]\nenabled = true\n\n[database]\n";
    let (t, old) = edit::empyrean_hub(unset, "wss://dev").expect("edited");
    assert_eq!(old, None);
    assert!(
        t.contains("[federation]\nenabled = true\nhub_url = \"wss://dev\"\n\n[database]"),
        "{t}"
    );
    assert_eq!(edit::empyrean_hub_back(&t, None).expect("back"), unset);

    let (t, _) = edit::empyrean_hub("[server]\n", "wss://dev").expect("edited");
    assert_eq!(t, "[server]\n\n[federation]\nhub_url = \"wss://dev\"\n");

    let (j, old) = edit::ace_hub(ACE_SETTINGS, "wss://dev-hub.example.org").expect("edited");
    assert_eq!(old, None);
    let v: serde_json::Value = serde_json::from_str(&j).expect("json");
    assert_eq!(v["HubUrl"], "wss://dev-hub.example.org");
    assert_eq!(v["Slug"], "acedev");
    assert!(
        v.get("AllowLocalWs").is_none(),
        "only for a hub on this machine"
    );
    let (j2, _) = edit::ace_hub(ACE_SETTINGS, "ws://127.0.0.1:8650").expect("edited");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&j2).expect("json")["AllowLocalWs"],
        true
    );
    let back: serde_json::Value =
        serde_json::from_str(&edit::ace_hub_back(&j, None).expect("back")).expect("json");
    assert_eq!(
        back,
        serde_json::from_str::<serde_json::Value>(ACE_SETTINGS).expect("json")
    );
    // An empty settings file sets nothing (a dry run reads the copy it did not make as one).
    let (j3, old) = edit::ace_hub("", "wss://dev").expect("edited");
    assert_eq!(old, None);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&j3).expect("json")["HubUrl"],
        "wss://dev"
    );
}

#[test]
fn a_preflight_builds_the_candidates_runs_the_dev_hub_on_a_defanged_copy_and_installs_each_world() {
    let mut m = counting(fake());
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    let f = &m.inner;

    // The builds, in a worktree of the commit, stamped as candidates.
    assert!(
        f.at("git worktree add --detach D:/preflight/src c0ffee")
            < f.at("cargo build --release -p dereth-network-hub")
    );
    assert!(f
        .get("D:/preflight/src/network/hub/Cargo.toml")
        .is_some_and(|t| t.contains("version = \"0.2.2-rc.1\"")));
    assert!(f
        .get("D:/preflight/src/empyrean/crates/world/Cargo.toml")
        .is_some_and(|t| t.contains("0.3.2-rc.1")));
    assert!(f.done("cargo build --release -p empyrean-server").len() == 1);
    assert!(f.done("dotnet").is_empty(), "the mod did not change");
    assert!(
        f.last("git worktree remove --force D:/preflight/src")
            > f.at("cargo build --release -p empyrean-server")
    );

    // The dev hub: the real registry backed up there, copied down, counted, migrated and defanged,
    // and served with the dev application, behind the tunnel.
    let backup = f.at("ssh owner@vps.example.org rm -f /tmp/dereth-preflight-hub.sqlite && dereth-network-hub --db /srv/hub/hub.sqlite backup /tmp/dereth-preflight-hub.sqlite");
    let fetched = f.at("fetch owner@vps.example.org:/tmp/dereth-preflight-hub.sqlite");
    let defanged = f.at(&format!(
        "D:/preflight/builds/network-hub-0.2.2-rc.1/{} --db D:/preflight/hub/dev.sqlite defang-copy --this-is-a-copy --keep 1001",
        exe("dereth-network-hub")
    ));
    let served = f.at("spawn ");
    assert!(
        backup < fetched && fetched < defanged && defanged < served,
        "{:#?}",
        f.log
    );
    let serve = f.done("spawn ")[0].clone();
    for part in [
        "--public-url https://dev-hub.example.org",
        "serve --listen 127.0.0.1:8650",
        "--admin 1001",
        "--discord-client-id 555",
        "--discord-client-secret-file D:/secrets/dev-client-secret.txt",
        "--discord-bot-token-file D:/secrets/dev-bot-token.txt",
    ] {
        assert!(serve.contains(part), "{part} in {serve}");
    }
    assert_eq!(
        f.done("spawn cloudflared"),
        ["spawn cloudflared tunnel --url http://127.0.0.1:8650 run dev-hub"]
    );
    assert!(
        f.done("ssh owner@vps.example.org rm -f /tmp/dereth-preflight-hub.sqlite")
            .len()
            == 2,
        "and the backup there removed"
    );

    // Empyrean's world: stopped, backed up with its database, the candidate in place, pointed at
    // the dev hub, started.
    let stop = f.at("service EmpyreanDev Stopped");
    let kept = f.at("copy D:/worlds/emp/empyrean-server.exe D:/preflight/backups/emp/replaced");
    let start = f.at("service EmpyreanDev Running");
    assert!(stop < kept && kept < start);
    assert_eq!(
        f.get("D:/preflight/backups/emp/db/shard.db"),
        Some("the shard")
    );
    assert_eq!(
        f.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.2-rc.1")
    );
    assert_eq!(
        f.get("D:/worlds/emp/empyrean.toml"),
        Some(
            EMP_TOML
                .replace("wss://hub.dereth.network", "wss://dev-hub.example.org")
                .as_str()
        )
    );
    // ACE's world: its mod unchanged, pointed at the dev hub.
    assert_eq!(
        f.get("D:/ACE/Server/Mods/Dereth.Network/Dereth.Network.dll"),
        Some("mod 0.1.2")
    );
    assert!(f
        .get("D:/ACE/Server/Mods/Dereth.Network/Settings.json")
        .is_some_and(|t| t.contains("\"HubUrl\": \"wss://dev-hub.example.org\"")));
    assert_eq!(f.services.get("AceDev"), Some(&Service::Running));
    // The optional world on the Linux machine is not touched, and no tool for it asked after.
    assert!(f.done("ssh owner@vm.example.org").is_empty());
    assert!(f.done("probe").is_empty());

    let l = ledger(&mut m);
    assert_eq!(l.stage, Stage::Preflighted);
    assert_eq!(
        l.commit.as_deref(),
        Some("c0ffee0000000000000000000000000000000001")
    );
    let releases: Vec<(Product, &str, &str)> = l
        .releases
        .iter()
        .map(|r| (r.product, r.version.as_str(), r.candidate.as_str()))
        .collect();
    assert_eq!(
        releases,
        [
            (Product::Hub, "0.2.2", "0.2.2-rc.1"),
            (Product::Empyrean, "0.3.2", "0.3.2-rc.1")
        ]
    );
    assert_eq!(
        l.hub.as_ref().map(|h| (h.pid, h.tunnel)),
        Some((101, Some(102)))
    );
    assert!(
        l.counts
            .contains(&("world_rooms".to_owned(), None, Some(0))),
        "{:?}",
        l.counts
    );
    assert!(l.counts.contains(&("servers".to_owned(), Some(3), Some(3))));
    let worlds: Vec<(&str, Option<&str>, Option<&str>)> = l
        .worlds
        .iter()
        .map(|w| {
            (
                w.name.as_str(),
                w.original_hub.as_deref(),
                w.version.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        worlds,
        [
            ("emp", Some("wss://hub.dereth.network"), Some("0.3.2-rc.1")),
            ("ace", None, None)
        ]
    );
    let summary = steps::summary(&cfg(), &l);
    assert!(summary.contains("emp: runs 0.3.2-rc.1"), "{summary}");
    assert!(
        summary.contains("cargo xtask preflight rollback"),
        "{summary}"
    );
}

#[test]
fn a_second_preflight_stamps_the_next_candidate_and_keeps_the_first_backups_and_hub() {
    let mut m = counting(fake());
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    m.inner.files.insert(
        format!("D:/preflight/target/release/{}", exe("empyrean-server")),
        "empyrean 0.3.2-rc.2".to_owned(),
    );
    m.counts = vec![String::new(), String::new()];
    let backups_before = m
        .inner
        .done("copy D:/worlds/emp/empyrean-server.exe D:/preflight/backups")
        .len();
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("again");
    let f = &m.inner;
    assert_eq!(
        f.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.2-rc.2")
    );
    assert_eq!(
        f.done("copy D:/worlds/emp/empyrean-server.exe D:/preflight/backups")
            .len(),
        backups_before,
        "the files as they were before any preflight stay the backup"
    );
    assert_eq!(
        f.get("D:/preflight/backups/emp/replaced"),
        Some("empyrean 0.3.1")
    );
    assert_eq!(
        f.done("kill"),
        ["kill 102", "kill 101"],
        "the first dev hub and its tunnel stopped"
    );
    let l = ledger(&mut m);
    assert_eq!(l.releases[1].candidate, "0.3.2-rc.2");
    assert_eq!(
        l.worlds[0].original_hub.as_deref(),
        Some("wss://hub.dereth.network"),
        "not the dev hub's"
    );
}

#[test]
fn a_rollback_puts_every_world_back_from_its_backup_and_stops_the_dev_hub() {
    let mut m = counting(fake());
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    m.inner
        .files
        .insert("D:/worlds/emp/shard.db".into(), "migrated".into());
    m.inner
        .files
        .insert("D:/worlds/emp/shard.db-wal".into(), "a log since".into());
    let mut l = ledger(&mut m);
    steps::rollback(&mut m, &cfg(), &mut l).expect("rolled back");
    let f = &m.inner;
    assert_eq!(
        f.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.1")
    );
    assert_eq!(f.get("D:/worlds/emp/empyrean.toml"), Some(EMP_TOML));
    assert_eq!(f.get("D:/worlds/emp/shard.db"), Some("the shard"));
    assert_eq!(f.get("D:/worlds/emp/shard.db-wal"), None);
    assert_eq!(
        f.get("D:/ACE/Server/Mods/Dereth.Network/Settings.json"),
        Some(ACE_SETTINGS)
    );
    assert!(f.last("service AceDev Running") > f.last("copy D:/preflight/backups/ace/config"));
    assert!(
        f.last("kill 102") > f.last("service EmpyreanDev Running"),
        "the worlds first, then the dev hub"
    );
    assert_eq!(l.stage, Stage::Idle);
    assert!(l.worlds.is_empty() && l.hub.is_none() && l.commit.is_none());
}

#[test]
fn a_run_cut_short_keeps_what_it_did_so_that_it_can_be_rolled_back() {
    let mut f = fake();
    f.replies.push((
        "service AceDev Stopped".to_owned(),
        Err("access denied".to_owned()),
    ));
    let mut m = counting(f);
    let e = preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect_err("stopped");
    assert!(
        e.contains("ace: access denied") && e.contains("rollback"),
        "{e}"
    );
    let l = ledger(&mut m);
    assert_eq!(l.stage, Stage::Preflighted);
    assert_eq!(
        l.worlds.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
        ["emp"]
    );
    assert!(l.hub.is_some());

    // Cut short with the candidate in place: the world is recorded, so a rollback puts it back.
    let mut m = counting(fake().reply(
        "service EmpyreanDev Running",
        Err("the service did not start"),
    ));
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect_err("stopped");
    assert_eq!(
        m.inner.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.2-rc.1")
    );
    let mut l = ledger(&mut m);
    assert_eq!(
        l.worlds.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
        ["emp"]
    );
    m.inner.replies.clear();
    steps::rollback(&mut m, &cfg(), &mut l).expect("rolled back");
    assert_eq!(
        m.inner.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.1")
    );
}

#[test]
fn a_preflight_runs_on_a_clean_branch_alone() {
    let mut m = counting(fake());
    let mut r = repo(&[Product::Hub]);
    r.branch = "HEAD".to_owned();
    let o = Options::default();
    assert!(
        run(&mut m, &cfg(), Path::new("D:/repo"), &r, &o).is_err_and(|e| e.contains("detached"))
    );
    r.branch = "release".to_owned();
    r.dirty = vec!["M network/hub/src/core.rs".to_owned()];
    assert!(
        run(&mut m, &cfg(), Path::new("D:/repo"), &r, &o).is_err_and(|e| e.contains("uncommitted"))
    );
    assert!(m.inner.log.is_empty(), "nothing done");
}

/// The releases a ship cut, as (product, version), in order.
type Cuts = std::rc::Rc<std::cell::RefCell<Vec<(Product, String)>>>;

/// A stand-in for `cargo xtask release`'s own steps, run in this process: it records each release
/// it is asked to cut, and fails `failing`'s.
fn cutter(
    cuts: &Cuts,
    failing: Option<Product>,
) -> impl FnMut(Product, &str) -> Result<(), String> {
    let cuts = cuts.clone();
    move |product, version| {
        cuts.borrow_mut().push((product, version.to_owned()));
        if failing == Some(product) {
            return Err("packaging failed; no tag was made".to_owned());
        }
        Ok(())
    }
}

/// The logs tier 0 was run with, one for each run.
type Runs = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

/// `ship` as it runs with no option given.
const SHIP: ship::Options = ship::Options {
    dry_run: false,
    skip_checks: false,
    allow_failing: false,
    local_tier0: false,
};
/// `ship --dry-run`.
const DRY: ship::Options = ship::Options {
    dry_run: true,
    ..SHIP
};
/// `ship --local-tier0`.
const LOCAL: ship::Options = ship::Options {
    local_tier0: true,
    ..SHIP
};

/// The commit the ship tests preflighted.
const COMMIT: &str = "c0ffee0000000000000000000000000000000001";

/// CI's jobs, as `.github/workflows/ci.yml` and `ci-macos.yml` name them (GitHub adds to tier 0's
/// the name of the job in `tier0.yml`).
const CI_JOBS: [&str; 7] = [
    "tier0 (windows-latest)",
    "tier0 (ubuntu-latest)",
    "tier0 (macos-latest)",
    "rules and docs",
    "network (windows-latest)",
    "network (ubuntu-latest)",
    "web (wasm32)",
];

/// The page of CI's job `name` on GitHub, as a check run gives it.
fn job_page(name: &str) -> String {
    let i = CI_JOBS.iter().position(|j| *j == name).expect("a CI job");
    format!(
        "https://github.com/dereth-network/dereth/actions/runs/40100000000/job/{}",
        120_800_000_000_u64 + i as u64
    )
}

/// A page of check runs as GitHub's API answers it, with the fields it gives each (its app's
/// trimmed): CI's jobs on [`COMMIT`], each one queued, running or finished as `state` says of
/// its name (a status, and a conclusion once it is completed).
fn check_runs(state: &dyn Fn(&str) -> (&'static str, Option<&'static str>)) -> String {
    let runs: Vec<String> = CI_JOBS
        .iter()
        .map(|name| {
            let (status, conclusion) = state(name);
            let page = job_page(name);
            let id = page.rsplit('/').next().expect("an id").to_owned();
            let quoted =
                |v: Option<&str>| v.map_or_else(|| "null".to_owned(), |v| format!("\"{v}\""));
            let done = (status == "completed").then_some("2026-10-26T14:31:40Z");
            format!(
                r#"{{
      "id": {id},
      "name": "{name}",
      "node_id": "CR_kwDOUeCjls8AAAAcHJ{id}",
      "head_sha": "{COMMIT}",
      "external_id": "8de31b95-263a-596f-be41-{id}",
      "url": "https://api.github.com/repos/dereth-network/dereth/check-runs/{id}",
      "html_url": "{page}",
      "details_url": "{page}",
      "status": "{status}",
      "conclusion": {conclusion},
      "started_at": "2026-10-26T14:02:11Z",
      "completed_at": {done},
      "output": {{
        "title": null,
        "summary": null,
        "text": null,
        "annotations_count": 0,
        "annotations_url": "https://api.github.com/repos/dereth-network/dereth/check-runs/{id}/annotations"
      }},
      "check_suite": {{
        "id": 108556938400
      }},
      "app": {{
        "id": 15368,
        "client_id": "Iv1.05c79e9ad1f6bdfa",
        "slug": "github-actions",
        "name": "GitHub Actions"
      }},
      "pull_requests": []
    }}"#,
                conclusion = quoted(conclusion),
                done = quoted(done),
            )
        })
        .collect();
    format!(
        "{{\n  \"total_count\": {},\n  \"check_runs\": [\n    {}\n  ]\n}}\n",
        runs.len(),
        runs.join(",\n    ")
    )
}

/// GitHub's answer when no check run has started on the commit yet.
const NO_CHECKS: &str = "{\n  \"total_count\": 0,\n  \"check_runs\": []\n}\n";

/// Every CI job passed.
fn green() -> String {
    check_runs(&|_| ("completed", Some("success")))
}

/// A page of check runs where the job `name` is as `status` and `conclusion` say, and every
/// other job passed.
fn but(name: &'static str, status: &'static str, conclusion: Option<&'static str>) -> String {
    check_runs(&move |n| {
        if n == name {
            (status, conclusion)
        } else {
            ("completed", Some("success"))
        }
    })
}

/// A 200 answer of GitHub's with `body`, and calls enough left this hour.
fn ok(body: &str) -> machine::GitHubAnswer {
    machine::GitHubAnswer {
        status: 200,
        body: body.to_owned(),
        remaining: Some(57),
        reset: Some(T0 + 3_000),
        retry_after: None,
    }
}

/// GitHub's answer when the hour's calls made with no token are spent, given back at `reset`.
fn spent(reset: u64) -> machine::GitHubAnswer {
    machine::GitHubAnswer {
        status: 403,
        body: concat!(
            r#"{"message":"API rate limit exceeded for 203.0.113.9. (But here's the good news: "#,
            r#"Authenticated requests get a higher rate limit. Check out the documentation for "#,
            r#"more details.)","documentation_url":"https://docs.github.com/rest/overview/"#,
            r#"resources-in-the-rest-api#rate-limiting"}"#
        )
        .to_owned(),
        remaining: Some(0),
        reset: Some(reset),
        retry_after: None,
    }
}

/// The first page of [`COMMIT`]'s check runs, as the API is asked for it.
fn runs_url() -> String {
    super::ci::check_runs_url("dereth-network/dereth", COMMIT, 1)
}

/// [`COMMIT`]'s checks, as [`super::ci::await_checks`] asks GitHub for them on `f` and takes
/// them: what it answers, and each line it said while it waited.
fn ci_on(f: &mut Fake, allow_failing: bool, once: bool) -> (Result<String, String>, Vec<String>) {
    let mut said = Vec::new();
    let r = super::ci::await_checks(
        f,
        &cfg().github_repo,
        COMMIT,
        allow_failing,
        once,
        &mut |l| said.push(l.to_owned()),
    );
    (r, said)
}

/// `ship` of what `l` preflighted, on `f`, its releases cut by `cut`, and tier 0 a stand-in that
/// records each run in `runs` and passes when `passes`.
fn ship_with(
    f: &mut Fake,
    l: &mut Ledger,
    cut: &mut ship::Cut<'_>,
    runs: &Runs,
    passes: bool,
    opts: ship::Options,
) -> Result<(), String> {
    let runs = runs.clone();
    let mut tier0 = move |log: &Path| {
        runs.borrow_mut().push(key(log));
        Ok(passes)
    };
    ship::ship(f, &cfg(), Path::new("D:/repo"), cut, &mut tier0, l, &opts)
}

/// A ship of the commit preflighted on the branch `release` (`commit`), of `products`, where the
/// branch is at `here` here and `there` on the remote, and main is behind it when `ancestor`.
fn shipping(products: &[Product], here: &str, there: &str, ancestor: bool) -> (Fake, Ledger) {
    let commit = "c0ffee0000000000000000000000000000000001";
    let mut f = Fake::default()
        .reply("git rev-parse refs/heads/release", Ok(here))
        .reply("git rev-parse --verify --quiet origin/release", Ok(there))
        .reply("git rev-parse main", Ok("beef"))
        .reply("git rev-parse dereth-v0.4.4^{commit}", Ok("d00d\n"));
    if !ancestor {
        f = f.reply("git merge-base --is-ancestor", Err("not an ancestor"));
    }
    let mut l = Ledger {
        stage: Stage::Preflighted,
        commit: Some(commit.to_owned()),
        branch: Some("release".to_owned()),
        pushed: Some(commit.to_owned()),
        ..Ledger::default()
    };
    let mut stamped = BTreeMap::new();
    l.releases = super::releases(&repo(products), &mut stamped).expect("releases");
    (f, l)
}

#[test]
fn ship_fast_forwards_main_to_exactly_the_preflighted_commit_and_releases_each_product() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let products = [Product::Hub, Product::Empyrean];
    let runs = Runs::default();
    let ship = |f: &mut Fake, l: &mut Ledger, cuts: &Cuts, dry_run: bool| {
        ship_with(
            f,
            l,
            &mut cutter(cuts, None),
            &runs,
            true,
            if dry_run { DRY } else { SHIP },
        )
    };
    let cuts = Cuts::default();

    let (mut f, mut l) = shipping(&products, "feed", commit, true);
    let e = ship(&mut f, &mut l, &cuts, false).expect_err("refused");
    assert!(e.starts_with("release has moved"), "{e}");
    assert!(f.done("git checkout").is_empty() && cuts.borrow().is_empty());

    let (mut f, mut l) = shipping(&products, commit, "feed", true);
    let e = ship(&mut f, &mut l, &cuts, false).expect_err("refused");
    assert!(e.starts_with("origin/release has moved"), "{e}");
    assert!(f.done("git checkout").is_empty() && cuts.borrow().is_empty());

    // A branch never pushed is checked here alone.
    let (mut f, mut l) = shipping(&products, commit, "", true);
    ship(&mut f, &mut l, &cuts, true).expect("not on the remote");

    let (mut f, mut l) = shipping(&products, commit, commit, false);
    let e = ship(&mut f, &mut l, &cuts, false).expect_err("refused");
    assert!(e.contains("cannot be fast-forwarded"), "{e}");

    let (mut f, mut l) = shipping(&products, commit, commit, true);
    ship(&mut f, &mut l, &cuts, true).expect("a dry run");
    assert!(
        f.done("git checkout").is_empty() && cuts.borrow().is_empty(),
        "a dry run changes nothing"
    );
    assert_eq!(l.stage, Stage::Preflighted);

    let (mut f, mut l) = shipping(&products, commit, commit, true);
    ship(&mut f, &mut l, &cuts, false).expect("shipped");
    assert!(f.at("git fetch origin") < f.at("git checkout main"));
    assert!(f.at("git checkout main") < f.at(&format!("git merge --ff-only {commit}")));
    assert_eq!(
        *cuts.borrow(),
        [
            (Product::Hub, "0.2.2".to_owned()),
            (Product::Empyrean, "0.3.2".to_owned())
        ],
        "each release cut in this process, in the ledger's order"
    );
    // Not one through a cargo child: its build of this program could not replace it while it
    // runs.
    assert!(
        f.record().iter().all(|l| !l.starts_with("cargo")),
        "{:#?}",
        f.record()
    );
    assert!(f.done("git tag").is_empty(), "no web client without Dereth");
    assert_eq!(l.stage, Stage::Shipped);
    assert!(ship(&mut f, &mut l, &cuts, false).is_err_and(|e| e.contains("shipped already")));
    let mut idle = Ledger::default();
    assert!(
        ship(&mut f, &mut idle, &cuts, false).is_err_and(|e| e.contains("nothing is preflighted"))
    );

    // A release that fails stops the ship there, and says which.
    let cuts = Cuts::default();
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    let e = ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, Some(Product::Hub)),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect_err("stopped");
    assert!(
        e.starts_with("releasing network-hub 0.2.2: packaging failed"),
        "{e}"
    );
    assert_eq!(cuts.borrow().len(), 1, "nothing after it");
    assert_eq!(l.stage, Stage::Preflighted);
}

#[test]
fn ship_pushes_main_and_each_release_tag_in_one_atomic_push_the_web_tag_with_dereths() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let runs = Runs::default();
    let ship = |f: &mut Fake, l: &mut Ledger, cuts: &Cuts, dry_run: bool| {
        ship_with(
            f,
            l,
            &mut cutter(cuts, None),
            &runs,
            true,
            if dry_run { DRY } else { SHIP },
        )
    };
    let cuts = Cuts::default();
    let (mut f, mut l) = shipping(&[Product::Empyrean, Product::Dereth], commit, commit, true);
    ship(&mut f, &mut l, &cuts, false).expect("shipped");
    assert_eq!(
        *cuts.borrow(),
        [
            (Product::Empyrean, "0.3.2".to_owned()),
            (Product::Dereth, "0.4.4".to_owned())
        ]
    );
    assert_eq!(
        f.done("git tag"),
        ["git tag -a dereth-web-v0.4.4 -m Dereth (Web) 0.4.4 d00d"],
        "on the commit Dereth's release tag names"
    );
    assert!(f.at("git rev-parse dereth-v0.4.4^{commit}") < f.at("git tag -a dereth-web-v0.4.4"));
    assert_eq!(
        f.done("git push"),
        [
            "git push --atomic origin main empyrean-v0.3.2",
            "git push --atomic origin main dereth-v0.4.4 dereth-web-v0.4.4",
        ],
        "each release's main and tags in one push, after the web tag is made"
    );
    assert!(f.at("git tag -a dereth-web-v0.4.4") < f.at("git push --atomic origin main dereth-v"));
    assert!(l.shipped.web);
    assert_eq!(l.shipped.released, [Product::Empyrean, Product::Dereth]);

    // A web tag already there, here or on the remote, stops the ship before anything moves.
    for (at, reply) in [
        (
            "git rev-parse --verify --quiet refs/tags/dereth-web-v0.4.4",
            "b0a7\n",
        ),
        (
            "git ls-remote --tags origin refs/tags/dereth-web-v0.4.4",
            "b0a7\trefs/tags/dereth-web-v0.4.4\n",
        ),
    ] {
        let cuts = Cuts::default();
        let (f, mut l) = shipping(&[Product::Dereth], commit, commit, true);
        let mut f = f.reply(at, Ok(reply));
        let e = ship(&mut f, &mut l, &cuts, false).expect_err("refused");
        assert!(e.contains("dereth-web-v0.4.4 is there already"), "{e}");
        assert!(f.done("git checkout").is_empty() && cuts.borrow().is_empty());
    }
}

/// What a red tier 0 leaves in its log: a test binary's failures, among everything else it said.
const RED_TIER0: &str = "\
running 3 tests
test plan::tests::a_patch ... ok
test plan::tests::the_hub_takes_a_minor_release ... FAILED
test plan::tests::the_mod_takes_a_patch ... FAILED

failures:

---- plan::tests::the_hub_takes_a_minor_release stdout ----
thread 'plan::tests::the_hub_takes_a_minor_release' panicked at src/plan.rs:9:5:
assertion failed

failures:
    plan::tests::the_hub_takes_a_minor_release
    plan::tests::the_mod_takes_a_patch

test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out

error: test failed, to rerun pass `-p xtask --bin xtask`

CI tier 0 -- no data (before pushing; public CI)
";

#[test]
fn ship_runs_tier0_here_with_local_tier0_alone_once_before_main_moves_and_keeps_its_log() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let products = [Product::Hub, Product::Empyrean, Product::Dereth];

    // Without --local-tier0, CI's tier 0 stands for it: none is run here.
    let cuts = Cuts::default();
    let runs = Runs::default();
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP).expect("shipped");
    assert!(runs.borrow().is_empty(), "{:?}", runs.borrow());
    assert!(f.done("git checkout release").is_empty());
    assert_eq!(l.shipped.tier0, None);
    assert_eq!(cuts.borrow().len(), 3);

    let cuts = Cuts::default();
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, LOCAL).expect("shipped");
    assert_eq!(
        *runs.borrow(),
        ["D:/preflight/tier0.log"],
        "once for three releases, its output in the work folder"
    );
    assert_eq!(cuts.borrow().len(), 3);
    // On the preflighted branch, which is the commit, before main is checked out and moved.
    assert!(f.at("git checkout release") < f.at("git checkout main"));
    assert_eq!(l.shipped.tier0.as_deref(), Some(commit));
    // After CI is taken: what tier 0 here adds is a check of this machine too.
    assert!(f.at("github ") < f.at("git checkout release"));

    // A dry run does not run it.
    let runs = Runs::default();
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    let dry_local = ship::Options {
        local_tier0: true,
        ..DRY
    };
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &runs,
        true,
        dry_local,
    )
    .expect("a dry run");
    assert!(runs.borrow().is_empty());

    // A red tier 0 stops the ship before anything moves, and names the tests that failed and
    // where its whole output is.
    let cuts = Cuts::default();
    let runs = Runs::default();
    let (f, mut l) = shipping(&products, commit, commit, true);
    let mut f = f.file("D:/preflight/tier0.log", RED_TIER0);
    let e = ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &runs,
        false,
        LOCAL,
    )
    .expect_err("stopped")
    .replace('\\', "/");
    assert_eq!(
        e,
        "tier 0 failed on c0ffee0000; nothing is shipped.\n\
         The tests that failed:\n    \
         plan::tests::the_hub_takes_a_minor_release\n    \
         plan::tests::the_mod_takes_a_patch\n\
         Its whole output is in D:/preflight/tier0.log"
    );
    assert!(f.done("git checkout main").is_empty() && f.done("git merge --ff-only").is_empty());
    assert!(cuts.borrow().is_empty());
    assert_eq!(l.shipped, steps::Shipped::default());
    assert_eq!(l.stage, Stage::Preflighted);
}

#[test]
fn a_ship_that_stopped_carries_on_from_the_next_release_and_tags_the_web_client_once() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let products = [Product::Hub, Product::Empyrean, Product::Dereth];
    let cuts = Cuts::default();
    let runs = Runs::default();

    // Stopped on its second release: the first is recorded, and saved, as it was cut.
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    let e = ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, Some(Product::Empyrean)),
        &runs,
        true,
        LOCAL,
    )
    .expect_err("stopped");
    assert!(
        e.starts_with("releasing empyrean 0.3.2: packaging failed"),
        "{e}"
    );
    assert_eq!(l.shipped.released, [Product::Hub]);
    assert_eq!(l.shipped.main.as_deref(), Some("beef"));
    assert_eq!(l.stage, Stage::Preflighted);
    assert_eq!(
        Ledger::load(&mut f, Path::new("D:\\preflight")).expect("saved"),
        l
    );
    let stopped = l.clone();

    // Still refused when the branch moved since the preflight, or main since the ship stopped.
    let (mut moved, _) = shipping(&products, "feed", commit, true);
    let e = ship_with(
        &mut moved,
        &mut stopped.clone(),
        &mut cutter(&cuts, None),
        &runs,
        true,
        SHIP,
    )
    .expect_err("refused");
    assert!(e.starts_with("release has moved"), "{e}");
    let (moved, _) = shipping(&products, commit, commit, true);
    let mut moved = moved.reply("git rev-parse main", Ok("f00d")).reply(
        "git log --format=%s beef..main",
        Ok("fix: something else\n"),
    );
    let e = ship_with(
        &mut moved,
        &mut stopped.clone(),
        &mut cutter(&cuts, None),
        &runs,
        true,
        SHIP,
    )
    .expect_err("refused");
    assert!(
        e.starts_with("main has moved since this ship stopped"),
        "{e}"
    );
    assert_eq!(cuts.borrow().len(), 2, "nothing cut by either");

    // Carried on: the rest released, CI not asked and tier 0 not run again, main not moved
    // again, the web tag made.
    assert_eq!(f.done("github ").len(), 1);
    ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, LOCAL).expect("shipped");
    assert_eq!(
        *cuts.borrow(),
        [
            (Product::Hub, "0.2.2".to_owned()),
            (Product::Empyrean, "0.3.2".to_owned()),
            (Product::Empyrean, "0.3.2".to_owned()),
            (Product::Dereth, "0.4.4".to_owned()),
        ]
    );
    assert_eq!(runs.borrow().len(), 1);
    assert_eq!(
        f.done("github ").len(),
        1,
        "past the checks once main moved"
    );
    assert_eq!(f.done("git merge --ff-only").len(), 1);
    assert_eq!(f.done("git tag").len(), 1);
    assert_eq!(l.stage, Stage::Shipped);

    // A release that stopped after its version commit is carried on from it: main is past where
    // the ship left it by that release's own commits, by either name a release gives them.
    for subjects in [
        "Empyrean 0.3.2\n",
        "Empyrean 0.3.2: its upgrade fixture\nEmpyrean 0.3.2: its changes\n",
    ] {
        let cuts = Cuts::default();
        let (f, _) = shipping(&products, commit, commit, true);
        let mut f = f
            .reply("git rev-parse main", Ok("f00d"))
            .reply("git log --format=%s beef..main", Ok(subjects));
        let mut l = stopped.clone();
        ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP).expect("carried on");
        assert_eq!(
            *cuts.borrow(),
            [
                (Product::Empyrean, "0.3.2".to_owned()),
                (Product::Dereth, "0.4.4".to_owned()),
            ]
        );
    }

    // Stopped after Dereth's release and the web client's tag: carried on, the tag is not asked
    // after or made again.
    let cuts = Cuts::default();
    let (mut f, mut l) = shipping(&[Product::Dereth, Product::Lyceum], commit, commit, true);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, Some(Product::Lyceum)),
        &runs,
        true,
        SHIP,
    )
    .expect_err("stopped");
    assert!(l.shipped.web);
    let mut f = f.reply(
        "git rev-parse --verify --quiet refs/tags/dereth-web-v0.4.4",
        Ok("b0a7\n"),
    );
    ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP).expect("shipped");
    assert_eq!(f.done("git tag").len(), 1, "{:#?}", f.record());
    assert_eq!(
        cuts.borrow().last(),
        Some(&(Product::Lyceum, "0.1.1".to_owned()))
    );
}

#[test]
fn a_ship_stopped_at_its_push_pushes_what_it_made_once_and_cuts_nothing_again() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let products = [Product::Empyrean, Product::Dereth];
    let runs = Runs::default();
    let push = "git push --atomic origin main dereth-v0.4.4 dereth-web-v0.4.4";

    // The push of Dereth's release fails: Empyrean's, pushed before it, is recorded, and Dereth's
    // and the web client's are not.
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&products, commit, commit, true);
    let mut f = f.reply(push, Err("the remote end hung up unexpectedly"));
    let e = ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP)
        .expect_err("stopped");
    assert!(
        e.starts_with(
            "pushing main dereth-v0.4.4 dereth-web-v0.4.4: the remote end hung up unexpectedly"
        ),
        "{e}"
    );
    assert_eq!(f.done("git push").len(), 2);
    assert_eq!(l.shipped.released, [Product::Empyrean]);
    assert!(!l.shipped.web);
    assert_eq!(l.stage, Stage::Preflighted);
    assert_eq!(
        Ledger::load(&mut f, Path::new("D:\\preflight")).expect("saved"),
        l
    );
    let stopped = l.clone();

    // Carried on with main on Dereth's release commit, its tag and the web client's made here:
    // neither cut nor tagged again, and what the remote lacks is pushed, all of it in one push.
    let resumed = |remote: &str| {
        let (f, _) = shipping(&products, commit, commit, true);
        f.reply("git rev-parse main", Ok("d00d"))
            .reply("git log --format=%s beef..main", Ok("Dereth 0.4.4\n"))
            .reply(
                "git rev-parse --verify --quiet refs/tags/dereth-v0.4.4^{commit}",
                Ok("d00d\n"),
            )
            .reply(
                "git rev-parse --verify --quiet refs/tags/dereth-web-v0.4.4^{commit}",
                Ok("d00d\n"),
            )
            .reply(
                "git ls-remote origin refs/heads/main refs/tags/dereth-v0.4.4 \
                 refs/tags/dereth-web-v0.4.4",
                Ok(remote),
            )
    };
    for remote in [
        // Nothing of it.
        "beef\trefs/heads/main\n",
        // Not all of it: an earlier push cannot have been this one.
        "d00d\trefs/heads/main\nb0a7\trefs/tags/dereth-v0.4.4\n",
    ] {
        let cuts = Cuts::default();
        let mut f = resumed(remote);
        let mut l = stopped.clone();
        ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP).expect("shipped");
        assert!(cuts.borrow().is_empty(), "{:?}", cuts.borrow());
        assert!(f.done("git tag").is_empty(), "{:#?}", f.record());
        assert_eq!(f.done("git push"), [push], "{remote}");
        assert_eq!(l.shipped.released, [Product::Empyrean, Product::Dereth]);
        assert!(l.shipped.web);
        assert_eq!(l.shipped.main.as_deref(), Some("d00d"));
        assert_eq!(l.stage, Stage::Shipped);
    }

    // Stopped after the push went through but before it was recorded: the remote has it all, so
    // it is recorded and not pushed again.
    let cuts = Cuts::default();
    let mut f = resumed(
        "d00d\trefs/heads/main\nb0a7\trefs/tags/dereth-v0.4.4\nb0a8\trefs/tags/dereth-web-v0.4.4\n",
    );
    let mut l = stopped.clone();
    ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP).expect("shipped");
    assert!(cuts.borrow().is_empty() && f.done("git tag").is_empty());
    assert!(f.done("git push").is_empty(), "{:#?}", f.record());
    assert_eq!(l.shipped.released, [Product::Empyrean, Product::Dereth]);
    assert!(l.shipped.web);
    assert_eq!(l.stage, Stage::Shipped);

    // A release tag here this ship did not make, on another commit than main's, stops it before
    // anything is cut, tagged or pushed.
    let cuts = Cuts::default();
    let mut f = resumed("")
        .reply(
            "git rev-parse --verify --quiet refs/tags/dereth-v0.4.4^{commit}",
            Ok("0dd0\n"),
        )
        .reply(
            "git rev-parse --verify --quiet refs/tags/dereth-web-v0.4.4^{commit}",
            Ok(""),
        );
    let mut l = stopped.clone();
    let e = ship_with(&mut f, &mut l, &mut cutter(&cuts, None), &runs, true, SHIP)
        .expect_err("refused");
    assert!(
        e.contains("the tag dereth-v0.4.4 is here already, on 0dd0"),
        "{e}"
    );
    assert!(cuts.borrow().is_empty() && f.done("git tag").is_empty());
    assert!(f.done("git push").is_empty());
    assert_eq!(l.shipped, stopped.shipped);
}

#[test]
fn ship_says_how_to_send_each_tag_it_made_again_on_its_own() {
    let commit = "c0ffee0000000000000000000000000000000001";
    let products = [Product::Hub, Product::Empyrean, Product::Dereth];
    let runs = Runs::default();
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&Cuts::default(), None),
        &runs,
        true,
        SHIP,
    )
    .expect("shipped");
    assert_eq!(
        ship::tag_resends(&l, &cfg().remote).as_deref(),
        Some(
            "If GitHub did not start the release workflows (it makes no tag events when one push \
             carries more than three tags), send each tag again on its own: run the mirror after \
             each command, so that it carries each tag to GitHub alone:\n\
             git push origin :refs/tags/network-hub-v0.2.2\n\
             git push origin refs/tags/network-hub-v0.2.2\n\
             git push origin :refs/tags/empyrean-v0.3.2\n\
             git push origin refs/tags/empyrean-v0.3.2\n\
             git push origin :refs/tags/dereth-v0.4.4\n\
             git push origin refs/tags/dereth-v0.4.4\n\
             git push origin :refs/tags/dereth-web-v0.4.4\n\
             git push origin refs/tags/dereth-web-v0.4.4"
        )
    );

    // Stopped after its first release: that one's alone.
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    let cut = &mut cutter(&Cuts::default(), Some(Product::Empyrean));
    ship_with(&mut f, &mut l, cut, &runs, true, SHIP).expect_err("stopped");
    assert_eq!(
        ship::tag_resends(&l, &cfg().remote).as_deref(),
        Some(
            "If GitHub did not start the release workflows (it makes no tag events when one push \
             carries more than three tags), send each tag again on its own: run the mirror after \
             each command, so that it carries each tag to GitHub alone:\n\
             git push origin :refs/tags/network-hub-v0.2.2\n\
             git push origin refs/tags/network-hub-v0.2.2"
        )
    );

    // Stopped before any: none.
    let (mut f, mut l) = shipping(&products, commit, commit, true);
    let cut = &mut cutter(&Cuts::default(), Some(Product::Hub));
    ship_with(&mut f, &mut l, cut, &runs, true, SHIP).expect_err("stopped");
    assert_eq!(ship::tag_resends(&l, &cfg().remote), None);
}

#[test]
fn finish_after_a_ship_that_stopped_installs_what_was_released_and_names_the_rest() {
    let mut m = counting(fake());
    preflight(
        &mut m,
        &[Product::Hub, Product::Ace, Product::Empyrean],
        &[],
    )
    .expect("preflighted");
    let mut l = ledger(&mut m);
    l.shipped.released = vec![Product::Hub, Product::Ace];
    l.shipped.main = Some("beef".to_owned());
    l.save(&mut m, Path::new("D:\\preflight")).expect("saved");

    // A new preflight would lose what is left to release.
    let e = preflight(&mut m, &[Product::Empyrean], &[]).expect_err("refused");
    assert!(e.contains("shipped partway"), "{e}");

    m.inner = std::mem::take(&mut m.inner).reply("git rev-parse main", Ok("beef\n"));
    let before = m.inner.log.len();
    let said = super::finish(&mut m, &cfg(), Path::new("D:/repo")).expect("finished");
    let f = &m.inner;
    let done = &f.record()[before..];
    assert!(done.contains(&"git worktree add --detach D:/preflight/src beef".to_owned()));
    // The mod's final build, from main, in the ACE world; no Empyrean build, never tagged.
    let mods: Vec<&String> = done
        .iter()
        .filter(|l| l.starts_with("dotnet build"))
        .collect();
    assert!(
        mods.len() == 1 && mods[0].contains("network-ace-0.1.3-ace"),
        "{mods:#?}"
    );
    assert!(
        done.iter().all(|l| !l.contains("empyrean-server")),
        "{done:#?}"
    );
    assert_eq!(
        f.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.2-rc.1"),
        "it keeps its candidate"
    );
    assert_eq!(
        f.get("D:/worlds/emp/empyrean.toml"),
        Some(EMP_TOML),
        "its own hub again"
    );
    assert_eq!(f.services.get("EmpyreanDev"), Some(&Service::Running));
    assert_eq!(
        f.done("kill").len(),
        2,
        "the dev hub and its tunnel stopped"
    );
    assert!(
        said.ends_with(
            "Not released, so no final build of it is installed:\n  \
             empyrean 0.3.2 (emp keeps its candidate 0.3.2-rc.1)"
        ),
        "{said}"
    );
    let l = ledger(&mut m);
    assert_eq!(l.stage, Stage::Idle);
    assert_eq!(l.shipped, steps::Shipped::default());
    assert!(l.worlds.is_empty() && l.releases.is_empty());

    // Nothing shipped yet: nothing to finish.
    let mut m = counting(fake());
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    let e = super::finish(&mut m, &cfg(), Path::new("D:/repo")).expect_err("refused");
    assert!(e.starts_with("nothing is shipped to finish"), "{e}");
}

#[test]
fn play_web_says_when_its_port_is_taken_and_starts_nothing() {
    let mut m = counting(web_fake());
    preflight(&mut m, &[Product::Hub, Product::Dereth], &[]).expect("preflighted");
    let l = ledger(&mut m);
    m.inner.taken.insert(8080);
    let e = super::play_web(&mut m, &cfg(), &l, Path::new("D:/repo"), 8080).expect_err("taken");
    assert_eq!(
        e,
        "port 8080 is in use on this machine: give another with `--port <n>`"
    );
    assert!(m
        .inner
        .done("cargo build --release -p dereth-web-dev")
        .is_empty());
    assert_eq!(
        m.inner.done("spawn ").len(),
        2,
        "only the dev hub and its tunnel"
    );
    super::play_web(&mut m, &cfg(), &l, Path::new("D:/repo"), 8081).expect("another port");
}

#[test]
fn finish_installs_the_final_builds_points_each_world_back_and_stops_the_dev_hub() {
    let mut m = counting(fake());
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    let mut l = ledger(&mut m);
    l.stage = Stage::Shipped;
    m.inner.files.insert(
        "D:/preflight/builds/empyrean-0.3.2/empyrean-server.exe".into(),
        "empyrean 0.3.2".into(),
    );
    let mut builds = steps::Builds::default();
    builds.empyrean.insert(
        None,
        steps::Build {
            version: "0.3.2".into(),
            path: Path::new("D:/preflight/builds/empyrean-0.3.2/empyrean-server.exe").to_path_buf(),
        },
    );
    steps::finish(&mut m, &cfg(), &builds, &mut l).expect("finished");
    let f = &m.inner;
    assert_eq!(
        f.get("D:/worlds/emp/empyrean-server.exe"),
        Some("empyrean 0.3.2")
    );
    assert_eq!(
        f.get("D:/worlds/emp/empyrean.toml"),
        Some(EMP_TOML),
        "its own hub again"
    );
    let ace: serde_json::Value = serde_json::from_str(
        f.get("D:/ACE/Server/Mods/Dereth.Network/Settings.json")
            .expect("settings"),
    )
    .expect("json");
    assert!(
        ace.get("HubUrl").is_none(),
        "it named none, the network's hub: {ace}"
    );
    assert_eq!(f.services.get("EmpyreanDev"), Some(&Service::Running));
    assert!(f.done("kill").len() == 2);
    assert_eq!(l.stage, Stage::Idle);
    assert!(l.worlds.is_empty());
}

#[test]
fn the_setup_script_here_grants_the_services_makes_the_ace_service_the_tunnel_and_the_secret_files()
{
    let scripts = setup::scripts(
        &cfg(),
        "C:\\Users\\o\\AppData\\Roaming\\Dereth\\preflight.toml",
        None,
    )
    .expect("no Windows machine needs a key");
    assert_eq!(
        scripts.iter().map(|s| s.file.as_str()).collect::<Vec<_>>(),
        ["setup.ps1", "setup-vm.sh"]
    );
    let text = &scripts[0].text;
    for want in [
        "Grant-StartStop 'EmpyreanDev'",
        "Grant-StartStop 'AceDev'",
        "nssm install 'AceDev' 'dotnet' 'ACE.Server.dll'",
        "nssm set 'AceDev' AppDirectory 'D:\\ACE\\Server'",
        "nssm set 'AceDev' DependOnService 'MariaDB'",
        "throw ('There is no service ' + 'MariaDB' + ' for ' + 'ace' + ' to wait for: name its mariadb_dir",
        "}\n$keyFile = 'D:\\secrets\\ace.key'\n",
        "Where-Object { $_ -and -not $_.StartsWith('DERETH_NETWORK_KEY=') }",
        "$program = 'D:\\worlds\\emp\\empyrean-server.exe'\n$rule = 'dereth-world-emp'\n",
        "$program = (Get-ItemProperty -LiteralPath 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\AceDev\\Parameters' -Name Application).Application",
        "$rule = 'dereth-world-ace'\n",
        "'cloudflared' tunnel route dns 'dev-hub' 'dev-hub.example.org'",
        "if (-not (Test-Path $cert)) { throw \"No Cloudflare login at ${cert}: run 'cloudflared tunnel login'",
        "if ($LASTEXITCODE -ne 0) { throw \"cloudflared tunnel create failed ($LASTEXITCODE)\" }",
        "if ($LASTEXITCODE -ne 0) { throw \"cloudflared tunnel route dns failed ($LASTEXITCODE)\" }",
        "icacls 'D:\\secrets\\dev-bot-token.txt' /inheritance:r",
        "(A;;RPWPLCLORC;;;$sid)",
        "rustup target add 'x86_64-unknown-linux-gnu'",
        "icacls 'D:\\worlds\\emp' /grant \"${Account}:(OI)(CI)M\"",
        "icacls 'D:\\ACE\\Server\\Mods\\Dereth.Network\\Settings.json' /grant \"${Account}:M\"",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    assert!(
        !text.contains("Grant-StartStop 'empyrean'"),
        "the Linux world's unit is not a Windows service"
    );
    assert!(
        text.contains("${Service}:"),
        "a variable before a colon is spelled as PowerShell reads it"
    );
    assert!(scripts[1]
        .text
        .contains("\"$systemctl stop empyrean, $systemctl start empyrean\""));
}

#[test]
fn the_setup_file_the_releasing_notes_show_is_one_the_preflight_reads() {
    let notes = include_str!("../../../../network/RELEASING.md");
    let start = notes.find("```toml\n").expect("an example") + "```toml\n".len();
    let example = &notes[start..start + notes[start..].find("```").expect("its end")];
    let c = Config::parse(example).expect("the example is a setup file");
    /// A world: its name, what it runs, its machine and what that runs, and whether it is optional.
    type Shown<'a> = (&'a str, Kind, Option<(&'a str, Os)>, bool);
    let worlds: Vec<Shown<'_>> = c
        .worlds
        .iter()
        .map(|w| {
            let on = match w.place() {
                Place::Here => None,
                Place::Windows(h) | Place::Linux(h) => Some((h.name.as_str(), h.os)),
            };
            (w.name.as_str(), w.kind, on, w.optional)
        })
        .collect();
    assert_eq!(
        worlds,
        [
            (
                "empyrean",
                Kind::Empyrean,
                Some(("world-box", Os::Windows)),
                false
            ),
            ("ace", Kind::Ace, Some(("world-box", Os::Windows)), false),
            (
                "infiltration",
                Kind::Empyrean,
                Some(("world-vm", Os::Linux)),
                true
            ),
        ]
    );
}

#[test]
fn a_world_on_a_linux_machine_takes_empyrean_built_here_with_zigbuild_copied_over() {
    let vm = "owner@vm.example.org";
    let at = |p: &str| format!("{vm}:{p}");
    let mut f = fake();
    f.remote.insert(at("/srv/emp/shard.db"), "the shard".into());
    // A world stopped after a crash: its log holds what the database has not taken in yet.
    f.remote
        .insert(at("/srv/emp/shard.db-wal"), "the shard's log".into());
    let mut m = counting(f);
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &["vm"]).expect("preflighted");
    let f = &m.inner;
    // Built here for the machine's target, and for this machine's world.
    assert_eq!(
        f.done("cargo zigbuild"),
        ["cargo zigbuild --release -p empyrean-server --target x86_64-unknown-linux-gnu [CARGO_TARGET_DIR=D:/preflight/target]"]
    );
    assert_eq!(f.done("cargo build --release -p empyrean-server").len(), 1);
    assert!(f.at("probe cargo-zigbuild --version") < f.at("git worktree add"));

    // The exact commands, a backup beside the world taking each database's log and shared memory
    // when they are there.
    let b = "/srv/emp/.preflight-backup";
    let dbs = [
        "shard.db",
        "shard.db-wal",
        "shard.db-shm",
        "auth.db",
        "auth.db-wal",
        "auth.db-shm",
    ];
    let backup = format!(
        "set -e\nrm -rf '{b}'\nmkdir -p '{b}/db'\ncp -a '/srv/emp/empyrean-server' '{b}/replaced'\ncp -a '/srv/emp/empyrean.toml' '{b}/config'\n{}",
        dbs.iter()
            .map(|d| format!("if [ -e '/srv/emp/{d}' ]; then cp -a '/srv/emp/{d}' '{b}/db/{d}'; fi\n"))
            .collect::<String>()
    );
    // Each file copied up beside the one it replaces, then copied over it, or renamed over it
    // when the account may not write it.
    let put = |l: &str| {
        format!(
            "if [ -e '{l}' ] && [ ! -w '{l}' ]; then chmod --reference '{l}' '{l}.preflight-new'; \
             mv -f '{l}.preflight-new' '{l}'; else cp '{l}.preflight-new' '{l}'; \
             rm -f '{l}.preflight-new'; fi\n"
        )
    };
    let place = format!(
        "set -e\n{}{}",
        put("/srv/emp/empyrean-server"),
        put("/srv/emp/empyrean.toml")
    );
    let sent: Vec<&str> = f
        .sent
        .iter()
        .filter(|(h, _)| h == vm)
        .map(|(_, c)| c.as_str())
        .collect();
    assert_eq!(
        sent,
        [
            "sudo -n systemctl stop empyrean",
            backup.as_str(),
            place.as_str(),
            "sudo -n systemctl start empyrean"
        ]
    );
    let kept = f.at(&format!("ssh {vm} set -e\nrm -rf '{b}'"));
    let copied = f.at(&format!(
        "send D:/preflight/builds/empyrean-0.3.2-rc.1-x86_64-unknown-linux-gnu/empyrean-server {vm}:/srv/emp/empyrean-server.preflight-new"
    ));
    let config = f.at(&format!(
        "send D:/preflight/remote/vm.toml {vm}:/srv/emp/empyrean.toml.preflight-new"
    ));
    let placed = f.at(&format!("ssh {vm} {place}"));
    assert!(kept < copied && copied < config && config < placed);
    assert!(
        f.shelled.iter().all(|c| !c.contains("mv ")),
        "files the account may write are copied over, keeping their owner: {:#?}",
        f.shelled
    );
    assert_eq!(
        f.at_remote(&at("/srv/emp/empyrean-server")),
        Some("empyrean 0.3.2-rc.1 for linux"),
        "the zigbuild's server, not this machine's"
    );
    for left in [
        "/srv/emp/empyrean-server.preflight-new",
        "/srv/emp/empyrean.toml.preflight-new",
    ] {
        assert_eq!(f.at_remote(&at(left)), None, "{left}");
    }
    assert_eq!(
        f.at_remote(&at(&format!("{b}/db/shard.db-wal"))),
        Some("the shard's log")
    );
    assert_eq!(
        f.at_remote(&at("/srv/emp/empyrean.toml")),
        Some(
            EMP_TOML
                .replace("wss://hub.dereth.network", "wss://dev-hub.example.org")
                .as_str()
        )
    );
    assert!(
        f.sent
            .iter()
            .all(|(_, c)| !c.contains("cargo") && !c.contains("git")),
        "nothing is built on a world's machine: {:#?}",
        f.sent
    );

    // The world runs a while: its database migrates, and files are made that were not there.
    for (p, t) in [
        ("/srv/emp/shard.db", "migrated"),
        ("/srv/emp/shard.db-wal", "the migration's log"),
        ("/srv/emp/shard.db-shm", "made since"),
        ("/srv/emp/auth.db", "made since"),
    ] {
        m.inner.remote.insert(at(p), t.into());
    }
    let mut l = ledger(&mut m);
    assert_eq!(
        l.worlds
            .iter()
            .find(|w| w.name == "vm")
            .map(|w| w.databases.clone()),
        Some(vec![
            "/srv/emp/shard.db".to_owned(),
            "/srv/emp/auth.db".to_owned()
        ])
    );
    let before = m.inner.sent.len();
    steps::rollback(&mut m, &cfg(), &mut l).expect("rolled back");
    let f = &m.inner;
    // Each file copied back over the one there, or, when the account may not write it, copied
    // beside it and renamed over it; a database file the backup lacks taken out.
    let put_back = |k: &str, l: &str| {
        format!(
            "[ -e '{l}' ] && [ ! -w '{l}' ]; then cp '{k}' '{l}.preflight-new'; \
             chmod --reference '{l}' '{l}.preflight-new'; mv -f '{l}.preflight-new' '{l}'; \
             else cp '{k}' '{l}'"
        )
    };
    let restore = format!(
        "set -e\nif {}; fi\nif {}; fi\n{}",
        put_back(&format!("{b}/replaced"), "/srv/emp/empyrean-server"),
        put_back(&format!("{b}/config"), "/srv/emp/empyrean.toml"),
        dbs.iter()
            .map(|d| format!(
                "if [ ! -e '{b}/db/{d}' ]; then rm -f '/srv/emp/{d}'; elif {}; fi\n",
                put_back(&format!("{b}/db/{d}"), &format!("/srv/emp/{d}"))
            ))
            .collect::<String>()
    );
    let removed = format!("set -e\nrm -rf '{b}'\n");
    assert_eq!(
        f.sent[before..]
            .iter()
            .map(|(_, c)| c.as_str())
            .collect::<Vec<_>>(),
        [
            "sudo -n systemctl stop empyrean",
            restore.as_str(),
            "sudo -n systemctl start empyrean",
            removed.as_str(),
        ],
        "the backup removed once the world runs"
    );
    // Everything as it was before the preflight, the log included; what was made since gone.
    for (p, t) in [
        ("/srv/emp/empyrean-server", Some("empyrean 0.3.1 for linux")),
        ("/srv/emp/empyrean.toml", Some(EMP_TOML)),
        ("/srv/emp/shard.db", Some("the shard")),
        ("/srv/emp/shard.db-wal", Some("the shard's log")),
        ("/srv/emp/shard.db-shm", None),
        ("/srv/emp/auth.db", None),
    ] {
        assert_eq!(f.at_remote(&at(p)), t, "{p}");
    }
    assert!(!f.on(vm, b), "the backup is gone");
    assert!(l.worlds.is_empty());
}

#[test]
fn a_linux_world_whose_files_root_replaced_is_installed_and_rolled_back_by_renaming_over_them() {
    // Root put the server and the configuration there since the setup: the account may write the
    // folder they are in, but not them.
    let vm = "owner@vm.example.org";
    let at = |p: &str| format!("{vm}:{p}");
    let (server, config) = ("/srv/emp/empyrean-server", "/srv/emp/empyrean.toml");
    let f = fake().root_owned(&at(server)).root_owned(&at(config));
    let mut m = counting(f);
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &["vm"]).expect("preflighted");
    // Each renamed over, given the mode of what it replaces, and never copied onto.
    let renamed_over = |f: &Fake, from: usize| {
        let shelled = &f.shelled[from..];
        for l in [server, config] {
            for c in [
                format!("{vm}: chmod --reference '{l}' '{l}.preflight-new'"),
                format!("{vm}: mv -f '{l}.preflight-new' '{l}'"),
            ] {
                assert!(shelled.contains(&c), "{c}: {shelled:#?}");
            }
            assert!(
                !shelled.iter().any(
                    |c| c.starts_with(&format!("{vm}: cp ")) && c.ends_with(&format!(" '{l}'"))
                ),
                "{l} copied onto: {shelled:#?}"
            );
            assert_eq!(f.at_remote(&at(&format!("{l}.preflight-new"))), None);
        }
    };
    renamed_over(&m.inner, 0);
    let f = &m.inner;
    assert_eq!(
        f.at_remote(&at(server)),
        Some("empyrean 0.3.2-rc.1 for linux")
    );
    assert_eq!(
        f.at_remote(&at(config)),
        Some(
            EMP_TOML
                .replace("wss://hub.dereth.network", "wss://dev-hub.example.org")
                .as_str()
        )
    );

    // Root puts them there again before the rollback, which renames the backup's over them.
    m.inner.locked.extend([at(server), at(config)]);
    let mut l = ledger(&mut m);
    let before = m.inner.shelled.len();
    steps::rollback(&mut m, &cfg(), &mut l).expect("rolled back");
    renamed_over(&m.inner, before);
    let f = &m.inner;
    assert_eq!(f.at_remote(&at(server)), Some("empyrean 0.3.1 for linux"));
    assert_eq!(f.at_remote(&at(config)), Some(EMP_TOML));
    assert!(l.worlds.is_empty());
}

#[test]
fn missing_build_tools_stop_a_run_before_anything_is_built_or_stopped() {
    let refused = |f: Fake| {
        let mut m = counting(f);
        let e =
            preflight(&mut m, &[Product::Hub, Product::Empyrean], &["vm"]).expect_err("refused");
        let f = m.inner;
        assert!(
            f.record().iter().all(|l| l.starts_with("probe ")),
            "only asked: {:#?}",
            f.record()
        );
        e
    };
    let e = refused(fake().reply(
        "cargo-zigbuild --version",
        Err("error: no such command: `zigbuild`"),
    ));
    assert!(
        e.contains("cargo zigbuild: `cargo install --locked cargo-zigbuild`")
            && e.contains("Nothing was built or stopped"),
        "{e}"
    );
    let e = refused(
        fake()
            .reply("zig version", Err("not found"))
            .reply("python3 -m ziglang version", Err("No module named ziglang")),
    );
    assert!(e.contains("zig, which cargo zigbuild runs"), "{e}");
    let e = refused(fake().reply(
        "rustup target list --installed",
        Ok("x86_64-pc-windows-msvc\n"),
    ));
    assert!(
        e.contains("`rustup target add x86_64-unknown-linux-gnu`"),
        "{e}"
    );

    // Zig from Python's package is zig enough.
    let mut m = counting(
        fake()
            .reply("zig version", Err("not found"))
            .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML),
    );
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &["vm"]).expect("preflighted");
    // With Empyrean unchanged, nothing is built for Linux, and nothing asked.
    let mut m = counting(
        fake()
            .reply("cargo-zigbuild --version", Err("no zigbuild"))
            .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML),
    );
    preflight(&mut m, &[Product::Hub], &["vm"]).expect("preflighted");
    assert!(m.inner.done("probe").is_empty());
}

#[test]
fn the_ace_mod_needs_the_dotnet_10_sdk_here_asked_before_anything_is_built_or_stopped() {
    let mut m = counting(fake().reply(
        "dotnet --list-sdks",
        Ok("8.0.414 [C:\\Program Files\\dotnet\\sdk]\n"),
    ));
    let e = preflight(&mut m, &[Product::Ace], &[]).expect_err("refused");
    assert!(
        e.contains("the .NET 10 SDK, which builds the ACE mod")
            && e.contains("Nothing was built or stopped"),
        "{e}"
    );
    assert!(
        m.inner.record().iter().all(|l| l.starts_with("probe ")),
        "only asked: {:#?}",
        m.inner.record()
    );
    // Without the mod in the run, the SDK is not asked about.
    let mut m = counting(fake().reply("dotnet --list-sdks", Ok("")));
    preflight(&mut m, &[Product::Hub], &[]).expect("preflighted");
    assert!(m.inner.done("probe dotnet").is_empty());
}

#[test]
fn an_ace_worlds_mods_folder_may_sit_beside_its_server() {
    let beside = Config::parse(&REMOTE.replace(
        "dir = 'D:\\Games\\ACE Server\\Server'\n",
        "dir = 'D:\\Games\\ACE Server\\Server'\nmods_dir = 'D:\\Games\\ACE Server\\Mods'\n",
    ))
    .expect("parses");
    let w = beside
        .worlds
        .iter()
        .find(|w| w.name == "box-ace")
        .expect("the ACE world");
    assert_eq!(w.mod_dir(), "D:\\Games\\ACE Server\\Mods\\Dereth.Network");
    assert_eq!(
        w.config_file(),
        "D:\\Games\\ACE Server\\Mods\\Dereth.Network\\Settings.json"
    );
    let usual = remote_cfg();
    let w = usual
        .worlds
        .iter()
        .find(|w| w.name == "box-ace")
        .expect("the ACE world");
    assert_eq!(
        w.mod_dir(),
        "D:\\Games\\ACE Server\\Server\\Mods\\Dereth.Network"
    );
}

#[test]
fn a_worlds_file_is_named_by_either_slash_whatever_this_machine_uses() {
    assert_eq!(steps::last_part("D:\\worlds\\emp\\shard.db"), "shard.db");
    assert_eq!(
        steps::last_part("D:\\worlds\\emp/db/auth.db-wal"),
        "auth.db-wal"
    );
    assert_eq!(steps::last_part("/srv/emp/shard.db-shm"), "shard.db-shm");
    assert_eq!(steps::last_part("shard.db"), "shard.db");
}

#[test]
fn the_mod_is_not_built_against_a_folder_with_no_ace_server_in_it() {
    let mut f = fake();
    f.remove(Path::new("D:/ACE/Server/ACE.Server.dll"))
        .expect("removed");
    let mut m = counting(f);
    let e = preflight(&mut m, &[Product::Ace], &[]).expect_err("refused");
    assert!(
        e.contains("ace: there is no ACE.Server.dll in D:")
            && e.contains("the world's `dir` is the folder that holds its server's ACE.Server.dll"),
        "{e}"
    );
    assert!(m.inner.done("dotnet build").is_empty());
}

#[test]
fn a_failed_build_says_what_the_build_said_and_keeps_its_worktree() {
    let msbuild = "  Determining projects to restore...\n\
                   D:\\preflight\\src\\x.csproj : error NETSDK1045: The current .NET SDK does not support targeting .NET 10.0.\n\
                   D:\\preflight\\src\\x.csproj : error NETSDK1045: The current .NET SDK does not support targeting .NET 10.0.\n\
                   Build FAILED.\n";
    let text = machine::failure_text("", msbuild);
    assert_eq!(
        text,
        "D:\\preflight\\src\\x.csproj : error NETSDK1045: The current .NET SDK does not support targeting .NET 10.0."
    );
    assert_eq!(
        machine::failure_text("", "one\ntwo\n"),
        "one\ntwo",
        "with no error line, the end of the output"
    );
    assert_eq!(machine::failure_text("fatal: no", ""), "fatal: no");

    let mut m = counting(fake().reply("dotnet build", Err("dotnet build failed: error CS0246")));
    let e = preflight(&mut m, &[Product::Ace], &[]).expect_err("the mod's build fails");
    assert!(
        e.contains("error CS0246") && e.contains("is kept at D:"),
        "{e}"
    );
    assert_eq!(
        m.inner.done("git worktree remove").len(),
        1,
        "only a left-behind worktree is removed, before the build"
    );
}

#[test]
fn the_command_a_windows_machine_is_sent_is_powershell_given_the_script_encoded() {
    // As PowerShell itself encodes it: UTF-16, in base64.
    assert_eq!(
        super::machine::powershell("Get-Item -LiteralPath 'C:\\A B'"),
        "powershell -NoProfile -NonInteractive -EncodedCommand RwBlAHQALQBJAHQAZQBtACAALQBMAGkAdABlAHIAYQBsAFAAYQB0AGgAIAAnAEMAOgBcAEEAIABCACcA"
    );
    let script = "# x\r\nCopy-Item -LiteralPath 'C:\\Bob''s Wörld\\a b' | Out-Null; \"$HOME\" & echo %PATH%\n";
    assert_eq!(
        super::machine::script_of(&super::machine::powershell(script)).as_deref(),
        Some(script)
    );
    assert_eq!(super::machine::script_of("sudo -n systemctl stop x"), None);
    // PowerShell given an encoded command reports its errors as CLIXML; they read as lines.
    let clixml = "#< CLIXML\r\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><MS><PR N=\"Record\"><AV>Preparing modules for first use.</AV></PR></MS></Obj><S S=\"Error\">Copy-Item : Cannot find path 'C:\\a &amp; b' because it does not exist._x000D__x000A_</S><S S=\"Error\">At line:3 char:1_x000D__x000A_</S></Objs>";
    assert_eq!(
        super::machine::plain_errors(clixml),
        "Copy-Item : Cannot find path 'C:\\a & b' because it does not exist.\nAt line:3 char:1"
    );
    assert_eq!(
        super::machine::plain_errors(" sudo: a password is required\n"),
        "sudo: a password is required"
    );

    let (m, r) = remote_preflight(remote_fake());
    r.expect("preflighted");
    let first = m
        .inner
        .sent
        .iter()
        .find(|(h, _)| h == "owner@world-box")
        .map(|(_, c)| c.clone())
        .expect("sent");
    assert_eq!(
        first,
        super::machine::powershell(m.inner.scripts_on("owner@world-box")[0]),
        "each script is sent as it is encoded"
    );
}

/// A first preflight of every product on [`REMOTE`].
fn remote_preflight(f: Fake) -> (Counting, Result<(), String>) {
    let mut m = counting(f);
    let r = preflight_on(&mut m, &remote_cfg());
    (m, r)
}

#[test]
fn an_empyrean_world_on_another_windows_machine_is_stopped_backed_up_given_the_build_made_here_and_started(
) {
    let (mut m, r) = remote_preflight(remote_fake());
    r.expect("preflighted");
    let f = &m.inner;
    let scripts: Vec<&str> = f
        .scripts_on("owner@world-box")
        .into_iter()
        .filter(|s| s.starts_with("# box-emp "))
        .collect();
    assert_eq!(scripts, box_emp_preflight_scripts());
    // Its configuration down, the build and the edited configuration up, between the scripts.
    let staged = f.at("ssh owner@world-box # box-emp on world-box: stopped");
    let fetched = f.at("fetch owner@world-box:.dereth-preflight/box-emp/config D:/preflight/remote/box-emp/empyrean.toml");
    let kept = f.at("ssh owner@world-box # box-emp on world-box: its files as they are");
    let build = f.at(&format!(
        "send D:/preflight/builds/empyrean-0.3.2-rc.1/{} owner@world-box:.dereth-preflight/box-emp/build",
        exe("empyrean-server")
    ));
    let config = f.at("send D:/preflight/remote/box-emp/empyrean.toml owner@world-box:.dereth-preflight/box-emp/config");
    let placed = f.at(
        "ssh owner@world-box # box-emp on world-box: the build and its configuration put in place",
    );
    assert!(
        staged < fetched && fetched < kept && kept < build && build < config && config < placed
    );
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-emp/build"),
        Some("empyrean 0.3.2-rc.1"),
        "this machine's build"
    );
    // Pointed at the dev hub's public address, which the tunnel carries, not where it listens.
    let config = f
        .at_remote("owner@world-box:.dereth-preflight/box-emp/config")
        .expect("sent");
    assert_eq!(
        config,
        EMP_TOML.replace("wss://hub.dereth.network", "wss://dev-hub.example.org")
    );
    assert!(!config.contains("127.0.0.1"));
    assert!(f.done("service").is_empty(), "no service here");
    assert!(f.done("cargo zigbuild").len() == 1);

    let l = ledger(&mut m);
    let w = &l.worlds[0];
    assert_eq!(
        (
            w.name.as_str(),
            w.original_hub.as_deref(),
            w.version.as_deref(),
            w.backup.as_str()
        ),
        (
            "box-emp",
            Some("wss://hub.dereth.network"),
            Some("0.3.2-rc.1"),
            "C:\\Worlds\\Bob's Empyrean Dev\\.preflight-backup"
        )
    );
    assert_eq!(
        w.databases,
        [
            "C:\\Worlds\\Bob's Empyrean Dev\\shard.db",
            "C:\\Worlds\\Bob's Empyrean Dev\\auth.db"
        ]
    );
    let summary = steps::summary(&remote_cfg(), &l);
    assert!(
        summary.contains("box-emp: runs 0.3.2-rc.1")
            && summary.contains(".preflight-backup on world-box"),
        "{summary}"
    );

    // A second preflight keeps the first backup.
    m.counts = vec![String::new(), String::new()];
    preflight_on(&mut m, &remote_cfg()).expect("again");
    assert_eq!(
        m.inner
            .scripts_on("owner@world-box")
            .iter()
            .filter(|s| s.starts_with("# box-emp on world-box: its files as they are"))
            .count(),
        1
    );
}

#[test]
fn each_ace_world_takes_the_mod_built_against_its_own_ace_server() {
    let setup = Config::parse(&format!("{REMOTE}{LOCAL_ACE}")).expect("parses");
    let mut m = counting(remote_fake());
    preflight_on(&mut m, &setup).expect("preflighted");
    let f = &m.inner;
    // The other machine's server's assemblies, copied here first, after its key file is looked
    // at.
    assert_eq!(
        f.scripts_on("owner@world-box")[1],
        format!(
            "# box-ace on world-box: its ACE server's assemblies staged, for the mod's build
{SETTINGS}if (-not (Test-Path -LiteralPath (Join-Path 'D:\\Games\\ACE Server\\Server' 'ACE.Server.dll'))) {{ throw ('There is no ACE.Server.dll in ' + 'D:\\Games\\ACE Server\\Server' + ': the world''s dir is the folder that holds it.') }}
$stage = Join-Path $HOME '.dereth-preflight\\box-ace\\ace'
if (Test-Path -LiteralPath $stage) {{ Remove-Item -LiteralPath $stage -Recurse -Force }}
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Get-ChildItem -LiteralPath 'D:\\Games\\ACE Server\\Server' -Filter '*.dll' -File | Copy-Item -Destination $stage
"
        )
    );
    let fetched =
        f.at("fetch owner@world-box:.dereth-preflight/box-ace/ace D:/preflight/ace/box-ace");
    assert_eq!(
        f.done("dotnet build"),
        [
            "dotnet build D:/preflight/src/network/ace-mod/Dereth.Network/Dereth.Network.csproj -c Release -p:AceDirectory=D:/ACE/Server -o D:/preflight/builds/network-ace-0.1.3-rc.1-ace/Dereth.Network",
            "dotnet build D:/preflight/src/network/ace-mod/Dereth.Network/Dereth.Network.csproj -c Release -p:AceDirectory=D:/preflight/ace/box-ace -o D:/preflight/builds/network-ace-0.1.3-rc.1-box-ace/Dereth.Network",
        ]
    );
    assert!(fetched < f.at("dotnet build"));
    // Each world runs the one built against its own server.
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-ace/build/Dereth.Network.dll"),
        Some("mod built against D:/preflight/ace/box-ace")
    );
    assert_eq!(
        f.get("D:/ACE/Server/Mods/Dereth.Network/Dereth.Network.dll"),
        Some("mod built against D:/ACE/Server")
    );
    // The mod's build copied over its folder there, keeping its settings; then started.
    let place = f
        .scripts_on("owner@world-box")
        .into_iter()
        .find(|s| s.starts_with("# box-ace on world-box: the build"))
        .expect("placed")
        .to_owned();
    let start = START_EMPYREAN.replace("'EmpyreanDev'", "'ACEDev'");
    assert_eq!(
        place,
        format!(
            "# box-ace on world-box: the build and its configuration put in place, and started
{SETTINGS}$stage = Join-Path $HOME '.dereth-preflight\\box-ace'
New-Item -ItemType Directory -Force -Path '{BOX_MOD}' | Out-Null
Get-ChildItem -LiteralPath (Join-Path $stage 'build') | Copy-Item -Destination '{BOX_MOD}' -Recurse -Force
Copy-Item -LiteralPath (Join-Path $stage 'config') -Destination '{BOX_MOD}\\Settings.json' -Force
Remove-Item -LiteralPath $stage -Recurse -Force
{start}"
        )
    );
    let settings: serde_json::Value = serde_json::from_str(
        f.at_remote("owner@world-box:.dereth-preflight/box-ace/config")
            .expect("sent"),
    )
    .expect("json");
    assert_eq!(settings["HubUrl"], "wss://dev-hub.example.org");
    assert_eq!(settings["Slug"], "acedev");
    // Its backup holds the mod's folder and settings, and no database.
    let kept = f
        .scripts_on("owner@world-box")
        .into_iter()
        .find(|s| s.starts_with("# box-ace on world-box: its files"))
        .expect("kept")
        .to_owned();
    assert!(
        kept.contains(&format!(
            "Copy-Item -LiteralPath '{BOX_MOD}' -Destination (Join-Path $backup 'replaced') -Recurse"
        )) && !kept.contains("foreach"),
        "{kept}"
    );
}

#[test]
fn a_setup_with_nothing_here_drives_a_windows_machine_and_a_linux_one_and_builds_nothing_there() {
    let (mut m, r) = remote_preflight(remote_fake());
    r.expect("preflighted");
    let f = &m.inner;
    assert!(f.done("service").is_empty(), "nothing here is touched");
    assert_eq!(
        f.done("cargo zigbuild"),
        ["cargo zigbuild --release -p empyrean-server --target x86_64-unknown-linux-gnu.2.28 [CARGO_TARGET_DIR=D:/preflight/target]"],
        "the glibc floor given as zigbuild spells it"
    );
    assert!(f
        .done("copy D:/preflight/target/x86_64-unknown-linux-gnu/release/empyrean-server D:/preflight/builds/empyrean-0.3.2-rc.1-x86_64-unknown-linux-gnu.2.28/empyrean-server")
        .len()
        == 1);
    assert_eq!(
        f.at_remote("owner@world-vm:/srv/empyrean/empyrean-server"),
        Some("empyrean 0.3.2-rc.1 for linux")
    );
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-emp/build"),
        Some("empyrean 0.3.2-rc.1")
    );
    for (host, command) in &f.sent {
        let shown = super::machine::readable(command);
        for never in ["cargo", "dotnet", "git ", "zig"] {
            assert!(
                !shown.contains(never),
                "nothing is built on {host}: {shown}"
            );
        }
    }
    // The Linux world over systemd, the Windows ones over PowerShell.
    assert_eq!(
        f.done("ssh owner@world-vm sudo"),
        [
            "ssh owner@world-vm sudo -n systemctl stop empyrean",
            "ssh owner@world-vm sudo -n systemctl start empyrean"
        ]
    );
    assert_eq!(f.scripts_on("owner@world-vm"), [] as [&str; 0]);
    let labels: Vec<&str> = f
        .scripts_on("owner@world-box")
        .into_iter()
        .map(|s| s.lines().next().unwrap_or_default())
        .collect();
    assert_eq!(
        labels,
        [
            "# box-ace on world-box: its registry key's file looked at",
            "# box-ace on world-box: its ACE server's assemblies staged, for the mod's build",
            "# box-emp on world-box: stopped, and its configuration staged",
            "# box-emp on world-box: its files as they are, kept beside it",
            "# box-emp on world-box: the build and its configuration put in place, and started",
            "# box-ace on world-box: stopped, and its configuration staged",
            "# box-ace on world-box: its files as they are, kept beside it",
            "# box-ace on world-box: the build and its configuration put in place, and started",
        ]
    );
    // The dev hub stays here, reached through the tunnel's address.
    assert_eq!(f.done("spawn ").len(), 1, "the dev hub, here");
    for at in [
        "owner@world-box:.dereth-preflight/box-emp/config",
        "owner@world-vm:/srv/empyrean/empyrean.toml",
    ] {
        let text = f.at_remote(at).expect("sent");
        assert!(
            text.contains("hub_url = \"wss://dev-hub.example.org\"") && !text.contains("127.0.0.1"),
            "{at}: {text}"
        );
    }

    // Rolled back, the last first: the Linux world, then each Windows one from its backup there.
    let mut l = ledger(&mut m);
    let scripts_before = m.inner.scripts.len();
    steps::rollback(&mut m, &remote_cfg(), &mut l).expect("rolled back");
    let f = &m.inner;
    let restores: Vec<String> = f.scripts[scripts_before..]
        .iter()
        .map(|(_, s)| s.clone())
        .collect();
    let mod_restore = format!(
        "# box-ace on world-box: put back as it was before the preflight
{SETTINGS}{stop}$backup = 'D:\\Games\\ACE Server\\Server\\.preflight-backup'
if (Test-Path -LiteralPath '{BOX_MOD}') {{ Remove-Item -LiteralPath '{BOX_MOD}' -Recurse -Force }}
Copy-Item -LiteralPath (Join-Path $backup 'replaced') -Destination '{BOX_MOD}' -Recurse -Force
Copy-Item -LiteralPath (Join-Path $backup 'config') -Destination '{BOX_MOD}\\Settings.json' -Force
{start}Remove-Item -LiteralPath $backup -Recurse -Force
",
        stop = STOP_EMPYREAN.replace("'EmpyreanDev'", "'ACEDev'"),
        start = START_EMPYREAN.replace("'EmpyreanDev'", "'ACEDev'"),
    );
    assert_eq!(restores, [mod_restore, box_emp_restore_script()]);
    assert!(
        f.at("ssh owner@world-vm set -e\nif [ -e '/srv/empyrean/empyrean-server' ]")
            < f.last("ssh owner@world-box # box-ace on world-box: put back")
    );
    assert_eq!(l.stage, Stage::Idle);
    assert!(l.worlds.is_empty());
}

#[test]
fn a_run_cut_short_partway_through_a_world_on_another_machine_is_rolled_back_from_its_backup() {
    // The build is in place there, but the world does not start.
    let (mut m, r) = remote_preflight(remote_fake().reply(
        "ssh owner@world-box # box-emp on world-box: the build and its configuration put in place",
        Err("EmpyreanDev did not start within a minute"),
    ));
    let e = r.expect_err("stopped");
    assert!(
        e.contains("box-emp: EmpyreanDev did not start") && e.contains("rollback"),
        "{e}"
    );
    let mut l = ledger(&mut m);
    assert_eq!(
        l.worlds
            .iter()
            .map(|w| (w.name.as_str(), w.backup.as_str()))
            .collect::<Vec<_>>(),
        [(
            "box-emp",
            "C:\\Worlds\\Bob's Empyrean Dev\\.preflight-backup"
        )],
        "recorded once its backup was whole"
    );
    assert!(
        m.inner
            .scripts_on("owner@world-box")
            .iter()
            .all(|s| !s.starts_with("# box-ace on world-box: stopped")),
        "the next world untouched"
    );
    steps::rollback(&mut m, &remote_cfg(), &mut l).expect("rolled back");
    assert_eq!(
        m.inner.scripts_on("owner@world-box").last().copied(),
        Some(box_emp_restore_script().as_str())
    );
    assert!(l.worlds.is_empty() && l.stage == Stage::Idle);

    // Stopped before its backup was whole: nothing to put back, so it is not recorded.
    let (mut m, r) = remote_preflight(remote_fake().reply(
        "ssh owner@world-box # box-emp on world-box: stopped",
        Err("access denied"),
    ));
    r.expect_err("stopped");
    let mut l = ledger(&mut m);
    assert!(l.worlds.is_empty());
    let before = m.inner.scripts.len();
    steps::rollback(&mut m, &remote_cfg(), &mut l).expect("rolled back");
    assert_eq!(m.inner.scripts.len(), before, "nothing sent");
}

#[test]
fn finish_copies_the_final_builds_to_the_other_machines_and_points_each_world_back() {
    let (mut m, r) = remote_preflight(remote_fake());
    r.expect("preflighted");
    let mut l = ledger(&mut m);
    l.stage = Stage::Shipped;
    let made = [
        (
            format!(
                "D:/preflight/builds/empyrean-0.3.2/{}",
                exe("empyrean-server")
            ),
            "empyrean 0.3.2",
        ),
        (
            "D:/preflight/builds/empyrean-0.3.2-x86_64-unknown-linux-gnu.2.28/empyrean-server"
                .to_owned(),
            "empyrean 0.3.2 for linux",
        ),
        (
            "D:/preflight/builds/network-ace-0.1.3-box-ace/Dereth.Network/Dereth.Network.dll"
                .to_owned(),
            "mod 0.1.3",
        ),
    ];
    for (path, text) in &made {
        m.inner.files.insert(path.clone(), (*text).to_owned());
    }
    let build = |version: &str, path: &str| steps::Build {
        version: version.to_owned(),
        path: Path::new(path).to_path_buf(),
    };
    let mut builds = steps::Builds::default();
    builds.empyrean.insert(None, build("0.3.2", &made[0].0));
    builds.empyrean.insert(
        Some("x86_64-unknown-linux-gnu.2.28".to_owned()),
        build("0.3.2", &made[1].0),
    );
    builds.mods.insert(
        "box-ace".to_owned(),
        build(
            "0.1.3",
            "D:/preflight/builds/network-ace-0.1.3-box-ace/Dereth.Network",
        ),
    );
    let scripts_before = m.inner.scripts.len();
    let sent_before = m.inner.sent.len();
    steps::finish(&mut m, &remote_cfg(), &builds, &mut l).expect("finished");
    let f = &m.inner;
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-emp/build"),
        Some("empyrean 0.3.2")
    );
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-emp/config"),
        Some(EMP_TOML),
        "its own hub again"
    );
    assert_eq!(
        f.at_remote("owner@world-box:.dereth-preflight/box-ace/build/Dereth.Network.dll"),
        Some("mod 0.1.3")
    );
    let settings: serde_json::Value = serde_json::from_str(
        f.at_remote("owner@world-box:.dereth-preflight/box-ace/config")
            .expect("sent"),
    )
    .expect("json");
    assert!(settings.get("HubUrl").is_none(), "{settings}");
    assert_eq!(
        f.at_remote("owner@world-vm:/srv/empyrean/empyrean-server"),
        Some("empyrean 0.3.2 for linux")
    );
    assert_eq!(
        f.at_remote("owner@world-vm:/srv/empyrean/empyrean.toml"),
        Some(EMP_TOML)
    );
    let labels: Vec<&str> = f.scripts[scripts_before..]
        .iter()
        .map(|(_, s)| s.lines().next().unwrap_or_default())
        .collect();
    assert_eq!(
        labels,
        [
            "# box-emp on world-box: stopped, and its configuration staged",
            "# box-emp on world-box: the build and its configuration put in place, and started",
            "# box-ace on world-box: stopped, and its configuration staged",
            "# box-ace on world-box: the build and its configuration put in place, and started",
        ],
        "no backup taken again"
    );
    assert!(f.sent[sent_before..]
        .iter()
        .all(|(_, c)| !super::machine::readable(c).contains("cargo")));
    assert_eq!(l.stage, Stage::Idle);
    assert!(l.worlds.is_empty());
}

#[test]
fn the_setup_writes_a_script_for_each_machine() {
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample owner@preflight";
    let scripts = setup::scripts(&remote_cfg(), "D:\\p.toml", Some(key)).expect("scripts");
    let files: Vec<&str> = scripts.iter().map(|s| s.file.as_str()).collect();
    assert_eq!(
        files,
        ["setup.ps1", "setup-world-box.ps1", "setup-world-vm.sh"]
    );
    let text = |f: &str| {
        scripts
            .iter()
            .find(|s| s.file == f)
            .map(|s| s.text.clone())
            .expect("a script")
    };

    // This machine: the tools that build for the Linux machine, and no world's service.
    let here = text("setup.ps1");
    for want in [
        "winget install --exact --id zig.zig",
        "cargo install --locked cargo-zigbuild",
        "rustup target add 'x86_64-unknown-linux-gnu'",
        "rustup target add 'wasm32-unknown-unknown'",
        "winget install --exact --id Microsoft.DotNet.SDK.10",
        "# world-box: run setup-world-box.ps1 there, once.",
        "# world-vm: run setup-world-vm.sh there, once.",
    ] {
        assert!(here.contains(want), "{want}\n{here}");
    }
    assert!(!here.contains("Grant-StartStop '"), "{here}");

    // The Windows machine: its ssh server, this machine's key, and its worlds' services.
    let windows = text("setup-world-box.ps1");
    for want in [
        "param([string]$Account = 'owner')",
        "Add-WindowsCapability -Online -Name $capability.Name",
        "Set-Service -Name sshd -StartupType Automatic",
        "New-NetFirewallRule -Name 'OpenSSH-Server-In-TCP'",
        &format!("$key = '{key}'"),
        "ssh\\administrators_authorized_keys",
        ".ssh\\authorized_keys",
        "icacls $keys /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F'",
        "Grant-StartStop 'EmpyreanDev'",
        "Grant-StartStop 'ACEDev'",
        "nssm install 'ACEDev' 'dotnet' 'ACE.Server.dll'",
        "nssm set 'ACEDev' AppDirectory 'D:\\Games\\ACE Server\\Server'",
        "nssm set 'ACEDev' DependOnService 'MariaDB'",
        "$mariadbd = Join-Path 'D:\\Games\\ACE Server\\mariadb' 'bin\\mariadbd.exe'",
        "throw 'MariaDB is running in a window: stop it, then run this again.'",
        "nssm install 'MariaDB' $mariadbd",
        "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\MariaDB\\Parameters' -Name AppParameters -Value '--defaults-file=\"D:\\Games\\ACE Server\\my.ini\" --console'",
        "$dbHome = Split-Path 'D:\\Games\\ACE Server\\my.ini' -Parent",
        "nssm set 'MariaDB' AppDirectory $dbHome",
        "nssm set 'MariaDB' AppStdout (Join-Path $dbHome 'mariadb.log')",
        "nssm set 'MariaDB' AppStderr (Join-Path $dbHome 'mariadb.log')",
        "nssm set 'MariaDB' AppStopMethodConsole 60000",
        "Start-Service -Name 'MariaDB'",
        "(A;;RPWPLCLORC;;;$sid)",
    ] {
        assert!(windows.contains(want), "{want}\n{windows}");
    }
    // The key is set whether the script made the service or it was there before: after the block
    // that makes it, never inside it. Only DERETH_NETWORK_KEY is replaced; the service's other
    // environment entries are kept, and the key is never shown.
    let key_block = "  nssm set 'ACEDev' DependOnService 'MariaDB'
}
$keyFile = 'D:\\keys\\ace.key'
if (-not (Test-Path -LiteralPath $keyFile -PathType Leaf)) { throw \"There is no key file at $keyFile\" }
$key = (Get-Content -LiteralPath $keyFile -Raw).Trim()
$params = 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ACEDev\\Parameters'
$extra = @((Get-ItemProperty -LiteralPath $params -Name AppEnvironmentExtra -ErrorAction SilentlyContinue).AppEnvironmentExtra | Where-Object { $_ -and -not $_.StartsWith('DERETH_NETWORK_KEY=') })
Set-ItemProperty -LiteralPath $params -Name AppEnvironmentExtra -Type MultiString -Value ([string[]]($extra + \"DERETH_NETWORK_KEY=$key\"))
Write-Host ('ACEDev' + ': its registry key is set from ' + $keyFile + ', its other environment kept; it takes the key when it next starts')
";
    assert!(windows.contains(key_block), "{key_block}\n{windows}");
    assert!(
        !windows.contains("Write-Host $key") && !windows.contains("Write-Host \"$key"),
        "the key is never shown"
    );
    // Each world's program may be reached from the network: Empyrean's server, and the dotnet the
    // ACE world's service runs, as that machine finds it; the rule is brought up to date when it
    // is there.
    let firewall = |program: &str, world: &str| {
        format!(
            "{program}
$rule = 'dereth-world-{world}'
if (Get-NetFirewallRule -Name $rule -ErrorAction SilentlyContinue) {{
  Set-NetFirewallRule -Name $rule -Program $program -Direction Inbound -Action Allow -Enabled True
}} else {{
  New-NetFirewallRule -Name $rule -DisplayName 'Dereth world {world}' -Program $program -Direction Inbound -Action Allow | Out-Null
}}
Write-Host ('{world}' + ': ' + $program + ' may be reached from the network')
"
        )
    };
    for rule in [
        firewall(
            &format!("$program = '{BOX_EMP}\\empyrean-server.exe'"),
            "box-emp",
        ),
        firewall(
            "$program = (Get-ItemProperty -LiteralPath 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ACEDev\\Parameters' -Name Application).Application
if (-not [System.IO.Path]::IsPathRooted($program)) { $program = (Get-Command $program -CommandType Application | Select-Object -First 1).Source }",
            "box-ace",
        ),
    ] {
        assert!(windows.contains(&rule), "{rule}\n{windows}");
    }
    assert!(!windows.contains("systemctl") && !windows.contains("cloudflared"));
    // The account may change each world's folder; an ACE world's mod folder and settings too.
    let check = "if ($LASTEXITCODE -ne 0) { throw \"icacls failed ($LASTEXITCODE)\" }";
    for block in [
        format!(
            "Grant-StartStop 'EmpyreanDev'\nicacls '{BOX_EMP}' /grant \"${{Account}}:(OI)(CI)M\"\n{check}\n"
        ),
        format!(
            "Grant-StartStop 'ACEDev'\nicacls 'D:\\Games\\ACE Server\\Server' /grant \"${{Account}}:(OI)(CI)M\"\n{check}\nicacls '{BOX_MOD}' /grant \"${{Account}}:(OI)(CI)M\"\n{check}\nicacls '{BOX_MOD}\\Settings.json' /grant \"${{Account}}:M\"\n{check}\n"
        ),
    ] {
        assert!(windows.contains(&block), "{block}\n{windows}");
    }

    // The Linux machine: the sudoers line, checked before it is put in place, and the account's
    // write access to the world's folder, and to what the world writes there later.
    let setfacl = "command -v setfacl >/dev/null || { echo \"setfacl is missing: install the acl package, then run this again\" >&2; exit 1; }\n";
    let folder = "setfacl -R -m \"u:$account:rwX\" '/srv/empyrean'\nsetfacl -R -d -m \"u:$account:rwX\" '/srv/empyrean'\n";
    let linux = text("setup-world-vm.sh");
    assert!(linux.contains(setfacl) && linux.contains(folder), "{linux}");
    assert!(
        linux.find(setfacl) < linux.find("printf "),
        "setfacl is there before anything is changed"
    );
    for want in [
        "account=\"${1:-owner}\"",
        "printf '%s ALL=(root) NOPASSWD: %s\\n' \"$account\" \"$systemctl stop empyrean, $systemctl start empyrean\" > \"$rule.new\"",
        "visudo -cf \"$rule.new\"",
        "mv \"$rule.new\" \"$rule\"",
    ] {
        assert!(linux.contains(want), "{want}\n{linux}");
    }
    assert!(linux.find("visudo") < linux.find("mv "));

    // The key must be a public key, and there must be one for a Windows machine.
    assert!(setup::scripts(&remote_cfg(), "D:\\p.toml", None).is_err());
    assert_eq!(setup::public_key(&format!("{key}\n")).as_deref(), Ok(key));
    for private in [
        "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\n",
        "-----BEGIN OPENSSH PRIVATE KEY----- b3BlbnNzaC1rZXktdjEAAAAA -----END OPENSSH PRIVATE KEY-----",
    ] {
        assert_eq!(
            setup::public_key(private),
            Err("this is a private key; give its .pub file".to_owned())
        );
    }
    assert!(setup::public_key("hello").is_err());
    assert!(
        setup::public_key(&format!("{key}\n{key}")).is_err(),
        "one key"
    );
}

#[test]
fn a_dry_run_shows_the_steps_on_another_windows_machine_and_changes_nothing() {
    // Only Windows machines: a Linux one would have the dry run ask for zigbuild.
    let setup = Config::parse(
        &REMOTE
            .replace("D:\\preflight", "Z:\\no-such-preflight\\work")
            .split("[[world]]\nname = \"infiltration\"")
            .next()
            .expect("the setup")
            .replace(
                "[[machine]]\nname = \"world-vm\"\nssh = \"owner@world-vm\"\nos = \"linux\"\ntarget = \"x86_64-unknown-linux-gnu.2.28\"\n",
                "",
            ),
    )
    .expect("parses");
    assert!(setup
        .worlds
        .iter()
        .all(|w| matches!(w.place(), Place::Windows(_))));
    // A machine of its own, with the tools a preflight needs: never the one the test runs on.
    run(
        &mut super::machine::DryRun(fake()),
        &setup,
        Path::new("Z:/no-such-repo"),
        &repo(&[Product::Hub, Product::Ace, Product::Empyrean]),
        &Options {
            with: Vec::new(),
            dry_run: true,
        },
    )
    .expect("a dry run");
}

/// Where the dev hub of [`SETUP`] and [`REMOTE`] answers, on this machine.
const DEV_LIST: &str = "http://127.0.0.1:8650/v1/servers";
const DEV_NETWORK: &str = "http://127.0.0.1:8650/v1/network";

/// The record's lines that start with any of `starts`.
fn touched(f: &Fake, starts: &[&str]) -> Vec<String> {
    f.record()
        .into_iter()
        .filter(|l| starts.iter().any(|s| l.starts_with(s)))
        .collect()
}

#[test]
fn what_the_setup_file_names_is_checked_before_anything_and_every_problem_said_at_once() {
    // The bot token's file is not there, the client secret's is empty, the Discord application has
    // no site to return to, and the ACE world's key file holds something that is not a key; the
    // Linux world's builds lack cargo zigbuild.
    let not_a_key = "drth_not-a-whole-key";
    let mut f = fake()
        .file("D:/secrets/dev-client-secret.txt", "  \r\n")
        .file("D:/secrets/ace.key", not_a_key)
        .reply("cargo-zigbuild --version", Err("no zigbuild"));
    f.remove(Path::new("D:/secrets/dev-bot-token.txt"))
        .expect("removed");
    let setup =
        Config::parse(&SETUP.replace("site_origins = [\"https://dev-site.example.org\"]\n", ""))
            .expect("parses");
    let mut m = counting(f);
    let e = run(
        &mut m,
        &setup,
        Path::new("D:/repo"),
        &repo(&[Product::Hub, Product::Empyrean]),
        &Options {
            with: vec!["vm".to_owned()],
            dry_run: false,
        },
    )
    .expect_err("refused");
    for want in [
        "The builds made here need tools this machine lacks:\n  cargo zigbuild",
        "The setup file names what is not there or will not do:",
        "the dev Discord application's client secret, `discord_client_secret_file` (D:\\secrets\\dev-client-secret.txt): the file is empty",
        "the dev Discord bot's token, `discord_bot_token_file` (D:\\secrets\\dev-bot-token.txt): there is no such file",
        "`discord_client_id` without `site_origins`: the hub refuses a Discord application",
        "ace: its `key_file` (D:\\secrets\\ace.key): it holds no registry key",
        "Nothing was built or stopped.",
    ] {
        assert!(e.contains(want), "{want}\n{e}");
    }
    assert!(
        !e.contains(not_a_key),
        "a key file's text is never shown: {e}"
    );
    assert!(
        touched(
            &m.inner,
            &["git", "cargo", "ssh", "service", "spawn", "get"]
        )
        .is_empty(),
        "only asked: {:#?}",
        m.inner.record()
    );

    // A key file with nothing in it, and one that is not there.
    for (text, why) in [
        (Some(" \n"), "the file is empty"),
        (None, "there is no such file"),
    ] {
        let mut f = fake();
        match text {
            Some(t) => f = f.file("D:/secrets/ace.key", t),
            None => f.remove(Path::new("D:/secrets/ace.key")).expect("removed"),
        }
        let mut m = counting(f);
        let e = preflight(&mut m, &[Product::Hub], &[]).expect_err("refused");
        assert!(
            e.contains(&format!(
                "ace: its `key_file` (D:\\secrets\\ace.key): {why}"
            )),
            "{e}"
        );
    }
}

#[test]
fn a_key_file_on_another_windows_machine_is_looked_at_there_and_its_key_never_leaves_it() {
    // Not there: said with the machine, before anything is built or stopped.
    let (m, r) = remote_preflight(remote_fake().reply(
        "ssh owner@world-box # box-ace on world-box: its registry key's file looked at",
        Ok("missing\r\n"),
    ));
    let e = r.expect_err("refused");
    assert!(
        e.contains(
            "box-ace: its `key_file` (D:\\keys\\ace.key on world-box): there is no such file"
        ),
        "{e}"
    );
    let f = &m.inner;
    let scripts = f.scripts_on("owner@world-box");
    assert_eq!(scripts.len(), 1, "nothing else is sent: {scripts:#?}");
    assert_eq!(
        scripts[0],
        format!(
            "# box-ace on world-box: its registry key's file looked at
{SETTINGS}$file = 'D:\\keys\\ace.key'
if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {{ 'missing'; return }}
$text = Get-Content -LiteralPath $file -Raw
if ($null -eq $text -or $text.Trim() -eq '') {{ 'empty'; return }}
if ($text.Trim() -cmatch '^drth_[A-Za-z0-9_-]{{43}}$') {{ 'a key' }} else {{ 'not a key' }}
"
        ),
        "it answers a word, never the key"
    );
    assert!(touched(f, &["git", "cargo", "service", "spawn", "send", "fetch"]).is_empty());

    // A machine that cannot be reached is said too, before anything.
    let (_, r) = remote_preflight(remote_fake().reply(
        "ssh owner@world-box # box-ace on world-box: its registry key's file looked at",
        Err("ssh: connect to host world-box port 22: Connection timed out"),
    ));
    let e = r.expect_err("refused");
    assert!(
        e.contains("box-ace: its `key_file` (D:\\keys\\ace.key on world-box): could not be looked at: ssh: connect")
            && e.contains("Nothing was built or stopped"),
        "{e}"
    );
}

#[test]
fn a_dev_hub_that_never_answers_stops_the_run_before_any_world_is_touched_with_its_log() {
    let mut m = counting(
        fake()
            .http(DEV_LIST, &[Err("connection refused")])
            .file(
                "D:/preflight/hub/hub.log",
                "starting\nerror: the operator API needs --public-url and --site-origin as well as the Discord client\n",
            ),
    );
    let e = preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect_err("stopped");
    for want in [
        "The dev hub did not answer at http://127.0.0.1:8650/v1/servers in 30 seconds",
        "(the last try: connection refused)",
        "so no world was touched, and it is stopped",
        "The end of its log,",
        "error: the operator API needs --public-url and --site-origin",
    ] {
        assert!(e.contains(want), "{want}\n{e}");
    }
    let f = &m.inner;
    assert_eq!(
        f.done(&format!("get {DEV_LIST}")).len(),
        steps::HUB_TRIES as usize,
        "a bounded number of tries"
    );
    assert_eq!(
        f.done("pause"),
        vec![format!("pause {}", steps::HUB_PAUSE_MS); steps::HUB_TRIES as usize - 1]
    );
    assert!(f.done("service").is_empty(), "no world is touched");
    assert!(f.done("get http://127.0.0.1:8650/v1/network").is_empty());
    assert_eq!(
        f.done("kill"),
        ["kill 102", "kill 101"],
        "the dev hub stopped"
    );
    let l = ledger(&mut m);
    assert!(l.hub.is_none() && l.worlds.is_empty());

    // Answering on the third try, with its list: the worlds follow.
    let mut m = counting(fake().http(
        DEV_LIST,
        &[
            Err("connection refused"),
            Ok("<html>starting</html>"),
            Ok(WORLD_LIST),
        ],
    ));
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("preflighted");
    let f = &m.inner;
    assert_eq!(f.done(&format!("get {DEV_LIST}")).len(), 3);
    assert!(f.last(&format!("get {DEV_LIST}")) < f.at("service EmpyreanDev Stopped"));
    assert!(f.at("spawn cloudflared") < f.at(&format!("get {DEV_LIST}")));

    // When an earlier preflight's worlds link to it, the message says how to put them back.
    m.inner.http.insert(
        DEV_LIST.to_owned(),
        vec![Err("connection refused".to_owned())],
    );
    m.counts = vec![String::new(), String::new()];
    let e = preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect_err("stopped");
    assert!(
        e.contains("The worlds an earlier preflight installed still link to the dev hub: `cargo xtask preflight rollback` puts them back."),
        "{e}"
    );
}

#[test]
fn each_world_is_watched_for_at_the_dev_hub_and_one_that_never_links_is_named_with_its_log() {
    let none = r#"{"hub": "dereth-network-hub", "worlds": [
        {"slug": "dev", "name": "Dev", "online": false},
        {"slug": "acedev", "name": "ACE Dev", "online": false}]}"#;
    let empyrean_only = r#"{"hub": "dereth-network-hub", "worlds": [
        {"slug": "dev", "name": "Dev", "online": true},
        {"slug": "acedev", "name": "ACE Dev", "online": false}]}"#;
    // The run goes on to its end, and asks a bounded number of times.
    let mut m = counting(fake().http(DEV_NETWORK, &[Ok(none), Ok(empyrean_only)]));
    preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect("not stopped");
    let f = &m.inner;
    assert_eq!(
        f.done(&format!("get {DEV_NETWORK}")).len(),
        steps::LINK_TRIES as usize
    );
    assert!(f.at(&format!("get {DEV_NETWORK}")) > f.last("service AceDev Running"));
    let pauses = f.done(&format!("pause {}", steps::LINK_PAUSE_MS)).len();
    assert_eq!(pauses, steps::LINK_TRIES as usize - 1);

    // What the run says of it.
    let setup = cfg();
    let worlds: Vec<(&super::config::World, Option<String>)> = setup
        .worlds
        .iter()
        .take(2)
        .zip([Some("dev".to_owned()), Some("acedev".to_owned())])
        .collect();
    let mut f = fake().http(DEV_NETWORK, &[Ok(none), Ok(empyrean_only)]);
    let links = steps::await_links(&mut f, &setup, &worlds);
    assert_eq!(
        links
            .iter()
            .map(|l| (l.world.as_str(), l.linked))
            .collect::<Vec<_>>(),
        [("emp", true), ("ace", false)]
    );
    let said = steps::links_summary(&setup, &links);
    for want in [
        "Linked to the dev hub: emp.\n",
        "NOT LINKED to the dev hub after 3 minutes, so offline on the network: ace.\n",
        "  ace (as acedev): read ACE's log, D:\\ACE\\Server\\ACE_Log.txt on this machine\n",
        "  and the dev hub's log, D:",
    ] {
        assert!(said.contains(want), "{want}\n{said}");
    }

    // Every world linked at the first ask: asked once, no wait.
    let mut f = fake();
    let links = steps::await_links(&mut f, &setup, &worlds);
    assert!(links.iter().all(|l| l.linked));
    assert_eq!(f.done("get").len(), 1);
    assert!(f.done("pause").is_empty());
    assert_eq!(
        steps::links_summary(&setup, &links),
        "Linked to the dev hub: emp, ace.\n"
    );

    // A world that names no slug cannot link: it is not waited for, and the run says why.
    let mut f = fake();
    let unnamed = vec![
        (worlds[0].0, None),
        (worlds[1].0, Some("acedev".to_owned())),
    ];
    let links = steps::await_links(&mut f, &setup, &unnamed);
    assert_eq!(f.done("get").len(), 1, "the other linked at once");
    let said = steps::links_summary(&setup, &links);
    assert!(
        said.contains(
            "  emp: its configuration (D:\\worlds\\emp\\empyrean.toml) names no slug to link as"
        ),
        "{said}"
    );

    // The log to read on another machine.
    let remote = remote_cfg();
    let away: Vec<(&super::config::World, Option<String>)> = remote
        .worlds
        .iter()
        .map(|w| (w, Some("dev".to_owned())))
        .collect();
    let mut f = fake().http(DEV_NETWORK, &[Ok(none)]);
    let said = steps::links_summary(&remote, &steps::await_links(&mut f, &remote, &away));
    for want in [
        "  box-emp (as dev): read Empyrean's log, the error output of its service EmpyreanDev on world-box",
        "  box-ace (as dev): read ACE's log, D:\\Games\\ACE Server\\Server\\ACE_Log.txt on world-box",
        "  infiltration (as dev): read Empyrean's log, `journalctl -u empyrean` on world-vm",
    ] {
        assert!(said.contains(want), "{want}\n{said}");
    }
}

#[test]
fn a_worlds_slug_is_read_from_its_configuration() {
    assert_eq!(edit::slug(EMP_TOML, false).as_deref(), Some("dev"));
    assert_eq!(edit::slug(ACE_SETTINGS, true).as_deref(), Some("acedev"));
    assert_eq!(edit::slug("[federation]\nslug = \"\"\n", false), None);
    assert_eq!(edit::slug("[server]\n", false), None);
    assert_eq!(edit::slug("{}", true), None);
    assert_eq!(edit::slug("", true), None);
    assert!(steps::holds_key(&format!("{}\r\n", registry_key())));
    assert!(!steps::holds_key(&format!("{}x", registry_key())));
    assert!(!steps::holds_key(&registry_key().replace("drth_", "drth-")));
    assert!(!steps::holds_key(&registry_key().replace('A', "+")));
}

/// [`fake`], with the web client's crate and page in the tree, and its target installed.
fn web_fake() -> Fake {
    fake()
        .tracked(
            "dereth/web/Cargo.toml",
            "[package]\nname = \"dereth-web\"\nversion = \"0.4.3\"\n",
        )
        .tracked(
            "dereth/web/front/Cargo.toml",
            "[package]\nname = \"dereth-web-front\"\nversion = \"0.4.3\"\n",
        )
        .tracked("dereth/web/www/index.html", "<p>the page</p>")
        .reply(
            "rustup target list --installed",
            Ok("x86_64-pc-windows-msvc\nx86_64-unknown-linux-gnu\nwasm32-unknown-unknown\n"),
        )
}

#[test]
fn a_dereth_release_builds_the_web_client_as_a_candidate_and_play_web_serves_it_here_alone() {
    let mut m = counting(web_fake());
    preflight(&mut m, &[Product::Hub, Product::Dereth], &[]).expect("preflighted");
    let f = &m.inner;
    assert!(f
        .get("D:/preflight/src/dereth/web/Cargo.toml")
        .is_some_and(|t| t.contains("version = \"0.4.4-rc.1\"")));
    assert!(f
        .get("D:/preflight/src/dereth/web/front/Cargo.toml")
        .is_some_and(|t| t.contains("version = \"0.4.4-rc.1\"")));
    assert_eq!(
        f.done("cargo run"),
        ["cargo run --release -q -p dereth-web-dev -- --build-only [CARGO_TARGET_DIR=D:/preflight/target]"]
    );
    let built = f.at("cargo run --release -q -p dereth-web-dev");
    let copied =
        f.at("copy D:/preflight/src/dereth/web/www D:/preflight/builds/dereth-web-0.4.4-rc.1");
    assert!(built < copied && copied < f.last("git worktree remove"));
    assert_eq!(
        f.get("D:/preflight/builds/dereth-web-0.4.4-rc.1/index.html"),
        Some("<p>the page</p>")
    );
    assert!(f.at("probe rustup target list --installed") < f.at("git worktree add"));
    let l = ledger(&mut m);
    let summary = steps::summary(&cfg(), &l);
    assert!(
        summary.contains("the web client 0.4.4-rc.1 is in D:")
            && summary.contains("`cargo xtask preflight play --web` serves it"),
        "{summary}"
    );

    // Served on this machine alone, on the dev hub's world list; nothing opens it.
    let (pid, url) =
        super::play_web(&mut m, &cfg(), &l, Path::new("D:/repo"), 8081).expect("served");
    assert_eq!(
        url,
        "http://127.0.0.1:8081/?hub=https%3A%2F%2Fdev-hub.example.org%2Fv1%2Fservers"
    );
    let f = &m.inner;
    assert_eq!(f.done("cargo build --release -p dereth-web-dev").len(), 1);
    let spawned = f.done("spawn ");
    let runner = spawned.last().expect("the runner");
    assert!(
        runner.contains("dereth-web-dev")
            && runner.ends_with(" --www D:/preflight/builds/dereth-web-0.4.4-rc.1 --port 8081 --hub https://dev-hub.example.org/v1/servers"),
        "{runner}"
    );
    assert_eq!(pid, 103, "the runner, after the dev hub and its tunnel");

    // No Dereth release, no web client: what serves this checkout's instead.
    let mut m = counting(web_fake());
    preflight(&mut m, &[Product::Hub], &[]).expect("preflighted");
    assert!(m.inner.done("cargo run").is_empty());
    let l = ledger(&mut m);
    let e = super::play_web(&mut m, &cfg(), &l, Path::new("D:/repo"), 8080).expect_err("none");
    assert!(
        e.contains("this preflight built no web client")
            && e.contains("`cargo xtask web --hub https://dev-hub.example.org/v1/servers`"),
        "{e}"
    );
    assert_eq!(
        m.inner.done("spawn ").len(),
        2,
        "only the dev hub and its tunnel"
    );

    // Without the web client's target, nothing is built or stopped.
    let mut m = counting(web_fake().reply(
        "rustup target list --installed",
        Ok("x86_64-pc-windows-msvc\n"),
    ));
    let e = preflight(&mut m, &[Product::Hub, Product::Dereth], &[]).expect_err("refused");
    assert!(
        e.contains("the wasm32-unknown-unknown standard library: `rustup target add wasm32-unknown-unknown`"),
        "{e}"
    );
    assert!(m.inner.record().iter().all(|l| l.starts_with("probe ")));
}

#[test]
fn play_takes_the_web_client_and_its_port_or_nothing() {
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(super::parse_play(&args(&[])), Ok(None));
    assert_eq!(super::parse_play(&args(&["--web"])), Ok(Some(8080)));
    assert_eq!(
        super::parse_play(&args(&["--web", "--port", "9090"])),
        Ok(Some(9090))
    );
    assert!(super::parse_play(&args(&["--port", "9090"])).is_err());
    assert!(super::parse_play(&args(&["--web", "--port", "x"])).is_err());
    assert!(super::parse_play(&args(&["--launcher"])).is_err());
}

/// A preflight lists a Lyceum release when the branch changed `lyceum/`, and `ship` cuts it as
/// `cargo xtask release lyceum` does; one with no highlights in `lyceum/CHANGES.md` stops the
/// preflight before anything is built or stopped, as its release would stop `ship` halfway.
#[test]
fn a_lyceum_release_is_preflighted_and_shipped_and_needs_its_highlights_first() {
    let changes = "D:/repo/lyceum/CHANGES.md";
    let mut m = counting(
        fake()
            .file(changes, "# Lyceum changes\n\n## Unreleased\n")
            .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML),
    );
    let e = preflight(&mut m, &[Product::Hub, Product::Lyceum], &["vm"]).expect_err("refused");
    assert!(
        e.contains("lyceum/CHANGES.md") && e.contains("0.1.1"),
        "{e}"
    );
    assert!(
        m.inner.record().iter().all(|l| l.starts_with("probe ")),
        "only asked: {:#?}",
        m.inner.record()
    );

    let mut m = counting(
        fake()
            .file(
                changes,
                "# Lyceum changes\n\n## Unreleased\n\n- A start screen\n",
            )
            .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML),
    );
    preflight(&mut m, &[Product::Hub, Product::Lyceum], &["vm"]).expect("preflighted");
    let l = ledger(&mut m);
    assert!(
        l.releases
            .iter()
            .any(|r| r.product == Product::Lyceum && r.version == "0.1.1"),
        "{:?}",
        l.releases
    );
    assert!(
        m.inner
            .record()
            .iter()
            .all(|l| !l.contains("lyceum-editor") && !l.contains("package lyceum")),
        "no dev world runs it, so nothing of it is built here: {:#?}",
        m.inner.record()
    );

    let commit = "c0ffee0000000000000000000000000000000001";
    let cuts = Cuts::default();
    let (mut f, mut l) = shipping(&[Product::Hub, Product::Lyceum], commit, commit, true);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect("shipped");
    assert_eq!(
        *cuts.borrow(),
        [
            (Product::Hub, "0.2.2".to_owned()),
            (Product::Lyceum, "0.1.1".to_owned())
        ]
    );
    assert!(f.done("git tag").is_empty(), "no web client without Dereth");
}

/// The page of [`COMMIT`]'s checks on GitHub, as the messages name it.
fn checks_page() -> String {
    format!("https://github.com/dereth-network/dereth/commit/{COMMIT}/checks")
}

#[test]
fn a_preflight_pushes_its_commit_to_the_remotes_preflight_branch_for_the_mirror_before_it_builds() {
    let push = format!("git push --force origin {COMMIT}:refs/heads/preflight");
    let mut m = counting(web_fake());
    preflight(&mut m, &[Product::Hub, Product::Dereth], &[]).expect("preflighted");
    let f = &m.inner;
    assert_eq!(
        f.done("git push"),
        std::slice::from_ref(&push),
        "{:#?}",
        f.record()
    );
    // Once what the run needs is checked, before anything is built or stopped: CI runs while the
    // candidates build and the worlds are tried.
    assert!(f.last("probe ") < f.at(&push), "{:#?}", f.record());
    assert!(f.at(&push) < f.at("git worktree add"));
    assert!(f.at(&push) < f.at("ssh ") && f.at(&push) < f.at("service "));
    let l = ledger(&mut m);
    assert_eq!(l.pushed.as_deref(), Some(COMMIT));
    let summary = steps::summary(&cfg(), &l);
    assert!(
        summary.contains(&format!(
            "  pushed to origin's preflight branch: once the mirror carries it to GitHub, CI runs \
             on it ({}), and `cargo xtask ship` waits for that\n",
            checks_page()
        )),
        "{summary}"
    );
    // A rollback forgets it with the rest.
    let mut l = l;
    steps::rollback(&mut m, &cfg(), &mut l).expect("rolled back");
    assert_eq!(l.pushed, None);

    // A push that fails stops the run before anything is built or stopped.
    let mut m = counting(fake().reply("git push", Err("origin: Permission denied (publickey).")));
    let e = preflight(&mut m, &[Product::Hub, Product::Empyrean], &[]).expect_err("stopped");
    assert_eq!(
        e,
        format!(
            "{push}: origin: Permission denied (publickey).\nNothing was built or stopped. `cargo \
             xtask ship` waits for CI on the commit, which runs on it once it is pushed and \
             mirrored."
        )
    );
    assert!(
        touched(
            &m.inner,
            &["git worktree", "cargo", "ssh", "service", "spawn"]
        )
        .is_empty(),
        "{:#?}",
        m.inner.record()
    );
    assert_eq!(ledger(&mut m).pushed, None);

    // A dry run says what it would push, and pushes nothing.
    let mut f = fake();
    let said =
        super::ci::push(&mut f, Path::new("D:/repo"), &cfg().remote, COMMIT, true).expect("said");
    assert_eq!(
        said,
        format!(
            "would push {COMMIT} to origin's preflight branch, for the mirror to carry to GitHub \
             and CI to run on: {push}"
        )
    );
    assert!(f.record().is_empty());
    let mut m = counting(fake());
    run(
        &mut m,
        &cfg(),
        Path::new("D:/repo"),
        &repo(&[Product::Hub]),
        &Options {
            with: Vec::new(),
            dry_run: true,
        },
    )
    .expect("a dry run");
    assert!(m.inner.done("git push").is_empty());
    assert_eq!(ledger(&mut m).pushed, None, "nothing was pushed");

    // The setup file's remote is the one pushed to, and its `github_repo` the one whose CI is
    // read; a `github_repo` that is not `<owner>/<name>` is refused.
    let fork = Config::parse(&SETUP.replacen(
        "[hub]\n",
        "remote = \"forgejo\"\ngithub_repo = \"someone/dereth-fork\"\n\n[hub]\n",
        1,
    ))
    .expect("parses");
    let mut m = counting(fake());
    run(
        &mut m,
        &fork,
        Path::new("D:/repo"),
        &repo(&[Product::Hub]),
        &Options::default(),
    )
    .expect("preflighted");
    assert_eq!(
        m.inner.done("git push"),
        [format!(
            "git push --force forgejo {COMMIT}:refs/heads/preflight"
        )]
    );
    let mut f = Fake::default();
    let _ = super::ci::await_checks(&mut f, &fork.github_repo, COMMIT, false, true, &mut |_| {});
    assert_eq!(
        f.done("github "),
        [format!(
            "github {}",
            super::ci::check_runs_url("someone/dereth-fork", COMMIT, 1)
        )]
    );
    for bad in [
        "git@github.com:dereth-network/dereth.git",
        "https://github.com/dereth-network/dereth",
        "dereth-network",
        "dereth network/dereth",
    ] {
        let e = Config::parse(&SETUP.replacen(
            "[hub]\n",
            &format!("github_repo = \"{bad}\"\n\n[hub]\n"),
            1,
        ))
        .expect_err("refused");
        assert!(
            e.contains(&format!(
                "`github_repo` is {bad}: a GitHub repository's name, `<owner>/<name>`"
            )),
            "{e}"
        );
    }
    assert!(super::ci::repo_name("dereth-network/dereth"));
}

/// Nothing xtask runs or prints pushes to GitHub: the mirror carries what is pushed to the remote.
#[test]
fn nothing_the_preflight_or_ship_runs_or_prints_pushes_to_github() {
    let to_github = |line: &str| line.contains("github.com");
    // A preflight, its dry run's words, and a ship of every product, the web client's tag with it.
    let mut m = counting(web_fake());
    preflight(
        &mut m,
        &[Product::Hub, Product::Empyrean, Product::Dereth],
        &[],
    )
    .expect("preflighted");
    let mut said = vec![super::ci::push(
        &mut fake(),
        Path::new("D:/repo"),
        &cfg().remote,
        COMMIT,
        true,
    )
    .expect("said")];
    let (mut f, mut l) = shipping(
        &[Product::Hub, Product::Empyrean, Product::Dereth],
        COMMIT,
        COMMIT,
        true,
    );
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&Cuts::default(), None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect("shipped");
    said.push(ship::tag_resends(&l, &cfg().remote).expect("tags to send again"));
    let pushes: Vec<String> = m
        .inner
        .record()
        .into_iter()
        .chain(f.record())
        .filter(|l| l.starts_with("git push") || l.starts_with("ssh "))
        .collect();
    assert!(pushes
        .iter()
        .any(|l| l.starts_with("git push --force origin ")));
    assert!(pushes
        .iter()
        .any(|l| l.starts_with("git push --atomic origin main dereth-v")));
    for line in pushes.iter().chain(&said) {
        assert!(!to_github(line), "{line}");
    }
    // The only address of GitHub's xtask reads is its API's, asked and never pushed to.
    let asked: Vec<String> = f.done("github ");
    assert!(
        !asked.is_empty()
            && asked
                .iter()
                .all(|l| l.starts_with("github https://api.github.com/")),
        "{asked:?}"
    );
    // And no git address of GitHub's is anywhere in xtask's code to push to.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src];
    let mut seen = 0;
    while let Some(p) = files.pop() {
        if p.is_dir() {
            files.extend(
                std::fs::read_dir(&p)
                    .expect("a folder")
                    .map(|e| e.expect("an entry").path()),
            );
        } else if p.extension().is_some_and(|e| e == "rs") && !p.ends_with("preflight/tests.rs") {
            seen += 1;
            let text = std::fs::read_to_string(&p).expect("a source file");
            for git in ["git@github.com", "ssh://git@github.com", "github.com:"] {
                assert!(!text.contains(git), "{} names {git}", p.display());
            }
        }
    }
    assert!(seen > 10, "xtask's sources were read");
}

#[test]
fn ship_asks_github_for_the_checks_of_exactly_the_preflighted_commit_and_carries_on_when_all_passed(
) {
    // A job that was skipped counts as passed.
    let page = but("web (wasm32)", "completed", Some("skipped"));
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), vec![Ok(ok(&page))]);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect("shipped");
    assert_eq!(
        runs_url(),
        format!(
            "https://api.github.com/repos/dereth-network/dereth/commits/{COMMIT}/check-runs?per_page=100&page=1"
        )
    );
    assert_eq!(
        f.done("github "),
        [format!("github {}", runs_url())],
        "asked once, and not waited for"
    );
    assert!(f.done("pause").is_empty());
    // After the checks that the branch has not moved, and before anything moves.
    assert!(f.at("git rev-parse refs/heads/release") < f.at("github "));
    assert!(f.at("github ") < f.at("git checkout main"));
    assert_eq!(cuts.borrow().len(), 1);
    assert_eq!(l.stage, Stage::Shipped);

    // What it says of them: one line.
    let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(&page))]);
    let (r, said) = ci_on(&mut f, false, false);
    assert_eq!(
        r,
        Ok(format!(
            "CI passed on c0ffee0000: all 7 checks green ({}).",
            checks_page()
        ))
    );
    assert!(said.is_empty(), "{said:?}");

    // A branch that moved is refused before GitHub is asked.
    let (mut f, mut l) = shipping(&[Product::Hub], "feed", COMMIT, true);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect_err("refused");
    assert!(f.done("github ").is_empty());
}

#[test]
fn ship_refuses_at_once_when_a_check_failed_naming_each_with_its_page() {
    // macOS's tier 0 failed and Linux's network job was cancelled; the web job still runs.
    let page = check_runs(&|n| match n {
        "tier0 (macos-latest)" => ("completed", Some("failure")),
        "network (ubuntu-latest)" => ("completed", Some("cancelled")),
        "web (wasm32)" => ("in_progress", None),
        _ => ("completed", Some("success")),
    });
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub, Product::Dereth], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), vec![Ok(ok(&page))]);
    let e = ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect_err("refused");
    assert_eq!(
        e,
        format!(
            "CI failed on c0ffee0000; nothing is shipped. The checks that failed:\n  \
             tier0 (macos-latest): failure, {}\n  \
             network (ubuntu-latest): cancelled, {}\n\
             Still running:\n  \
             web (wasm32): in progress, {}\n\
             `cargo xtask ship --allow-failing` ships despite them.",
            job_page("tier0 (macos-latest)"),
            job_page("network (ubuntu-latest)"),
            job_page("web (wasm32)")
        )
    );
    assert!(f.done("pause").is_empty(), "not waiting for the rest");
    assert!(f.done("git checkout").is_empty() && f.done("git tag").is_empty());
    assert!(cuts.borrow().is_empty());
    assert_eq!(l.shipped, steps::Shipped::default());
    assert_eq!(l.stage, Stage::Preflighted);

    // Whatever else a finished check ended as is a failure too.
    for conclusion in ["timed_out", "action_required", "stale"] {
        let page = but("tier0 (windows-latest)", "completed", Some(conclusion));
        let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(&page))]);
        let (r, _) = ci_on(&mut f, false, false);
        let want = format!(
            "tier0 (windows-latest): {}, {}",
            conclusion.replace('_', " "),
            job_page("tier0 (windows-latest)")
        );
        assert!(r.as_ref().is_err_and(|e| e.contains(&want)), "{r:?}");
    }
}

#[test]
fn ship_waits_while_ci_runs_saying_each_jobs_state_as_it_changes_on_the_machines_clock() {
    let queued = check_runs(&|n| {
        if n.starts_with("tier0") {
            ("queued", None)
        } else {
            ("in_progress", None)
        }
    });
    let half = check_runs(&|n| match n {
        "tier0 (macos-latest)" => ("queued", None),
        "tier0 (windows-latest)" | "web (wasm32)" => ("in_progress", None),
        _ => ("completed", Some("success")),
    });
    let answers = || vec![Ok(ok(&queued)), Ok(ok(&half)), Ok(ok(&green()))];
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), answers());
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect("shipped");
    assert_eq!(f.done("github ").len(), 3);
    assert_eq!(
        f.done("pause"),
        ["pause 60000", "pause 60000"],
        "a minute apart, on the machine's clock"
    );
    assert!(f.last("github ") < f.at("git checkout main"));
    assert_eq!(cuts.borrow().len(), 1);

    // What it says while it waits: each job's state the first time, then each change alone.
    let mut f = Fake::default().github(&runs_url(), answers());
    let (r, said) = ci_on(&mut f, false, false);
    assert!(
        r.as_ref()
            .is_ok_and(|l| l.starts_with("CI passed on c0ffee0000: all 7 checks green")),
        "{r:?}"
    );
    assert_eq!(
        said,
        [
            format!(
                "Waiting for CI on c0ffee0000 ({}), for 180 minutes at most:",
                checks_page()
            ),
            "  tier0 (windows-latest): queued".to_owned(),
            "  tier0 (ubuntu-latest): queued".to_owned(),
            "  tier0 (macos-latest): queued".to_owned(),
            "  rules and docs: in progress".to_owned(),
            "  network (windows-latest): in progress".to_owned(),
            "  network (ubuntu-latest): in progress".to_owned(),
            "  web (wasm32): in progress".to_owned(),
            "  tier0 (windows-latest): in progress".to_owned(),
            "  tier0 (ubuntu-latest): success".to_owned(),
            "  rules and docs: success".to_owned(),
            "  network (windows-latest): success".to_owned(),
            "  network (ubuntu-latest): success".to_owned(),
        ]
    );

    // A dry run asks once and does not wait.
    let mut f = Fake::default().github(&runs_url(), answers());
    let (r, said) = ci_on(&mut f, false, true);
    assert_eq!(
        r,
        Ok(format!(
            "CI is still running on c0ffee0000: would wait for tier0 (windows-latest), tier0 \
             (ubuntu-latest), tier0 (macos-latest), rules and docs, network (windows-latest), network \
             (ubuntu-latest), web (wasm32) ({}).",
            checks_page()
        ))
    );
    assert!(said.is_empty() && f.done("pause").is_empty());
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), answers());
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        DRY,
    )
    .expect("a dry run");
    assert_eq!(f.done("github ").len(), 1);
    assert!(f.done("pause").is_empty() && f.done("git checkout").is_empty());
}

/// GitHub cancels a job it finds no Mac for, and `restart-macs.yml` starts it again once its run
/// has ended: `ship` does not refuse in between.
#[test]
fn ship_waits_ten_minutes_for_a_cancelled_mac_job_to_start_again() {
    let cancelled = but("tier0 (macos-latest)", "completed", Some("cancelled"));
    let again = but("tier0 (macos-latest)", "in_progress", None);
    let mut f = Fake::default().github(
        &runs_url(),
        vec![Ok(ok(&cancelled)), Ok(ok(&again)), Ok(ok(&green()))],
    );
    let (r, said) = ci_on(&mut f, false, false);
    assert!(
        r.as_ref()
            .is_ok_and(|l| l.starts_with("CI passed on c0ffee0000: all 7 checks green")),
        "{r:?}"
    );
    assert!(
        said.contains(&"  tier0 (macos-latest): cancelled, to be started again".to_owned()),
        "{said:?}"
    );

    // One that nothing starts again is a failed check ten minutes later.
    let answers = (0..=10).map(|_| Ok(ok(&cancelled))).collect();
    let mut f = Fake::default().github(&runs_url(), answers);
    let (r, _) = ci_on(&mut f, false, false);
    let e = r.expect_err("refused");
    assert!(
        e.contains("The checks that failed:\n  tier0 (macos-latest): cancelled, "),
        "{e}"
    );
    assert_eq!(f.done("pause").len(), 10, "a minute apart");

    // A dry run says it would wait.
    let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(&cancelled))]);
    let (r, _) = ci_on(&mut f, false, true);
    assert!(
        r.as_ref()
            .is_ok_and(|l| l.contains("would wait for tier0 (macos-latest) (")),
        "{r:?}"
    );

    // Another system's cancelled job, and a Mac's that failed, are refused at once.
    for page in [
        but("tier0 (windows-latest)", "completed", Some("cancelled")),
        but("tier0 (macos-latest)", "completed", Some("failure")),
    ] {
        let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(&page))]);
        ci_on(&mut f, false, false).0.expect_err("refused");
        assert!(f.done("pause").is_empty());
    }
}

#[test]
fn ship_waits_for_checks_not_started_yet_and_gives_up_when_none_ever_starts() {
    let mut f = Fake::default().github(
        &runs_url(),
        vec![Ok(ok(NO_CHECKS)), Ok(ok(NO_CHECKS)), Ok(ok(&green()))],
    );
    let (r, said) = ci_on(&mut f, false, false);
    assert!(r.is_ok_and(|l| l.starts_with("CI passed")));
    assert_eq!(
        said,
        [
            format!(
                "Waiting for CI on c0ffee0000 ({}), for 180 minutes at most:",
                checks_page()
            ),
            "  nothing has run on it on GitHub yet: has the mirror pushed `preflight`?".to_owned()
        ],
        "said once each"
    );
    assert_eq!(f.done("pause"), ["pause 60000", "pause 60000"]);

    // Not on GitHub yet ("No commit found": the mirror has not carried it there) is waited for
    // the same way.
    let not_there = machine::GitHubAnswer {
        status: 422,
        body: format!(r#"{{"message":"No commit found for SHA: {COMMIT}","status":"422"}}"#),
        ..machine::GitHubAnswer::default()
    };
    let mut f = Fake::default().github(&runs_url(), vec![Ok(not_there.clone()), Ok(ok(&green()))]);
    let (r, said) = ci_on(&mut f, false, false);
    assert!(r.is_ok_and(|l| l.starts_with("CI passed")));
    assert!(
        said.contains(
            &"  nothing has run on it on GitHub yet: has the mirror pushed `preflight`?".to_owned()
        ),
        "{said:?}"
    );
    assert_eq!(f.done("pause"), ["pause 60000"]);

    for answer in [ok(NO_CHECKS), not_there] {
        let mut f = Fake::default().github(&runs_url(), vec![Ok(answer)]);
        let (r, _) = ci_on(&mut f, false, false);
        assert_eq!(
            r,
            Err(format!(
                "Nothing has run on c0ffee0000 on GitHub in 15 minutes ({}); nothing is shipped. \
                 Has the mirror pushed `preflight`? `cargo xtask preflight` pushes the commit to \
                 that branch for the mirror to carry to GitHub; `--skip-checks` ships without CI.",
                checks_page()
            ))
        );
        assert_eq!(
            f.done("github ").len() as u64,
            super::ci::NONE_S / super::ci::POLL_S + 1
        );
    }
    let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(NO_CHECKS))]);
    let _ = ci_on(&mut f, false, false);
    assert_eq!(f.clock() - T0, super::ci::NONE_S);

    // A dry run says it would wait.
    let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(NO_CHECKS))]);
    assert_eq!(
        ci_on(&mut f, false, true).0,
        Ok(format!(
            "Nothing has run on c0ffee0000 on GitHub yet: has the mirror pushed `preflight`? \
             Would wait for it ({}).",
            checks_page()
        ))
    );
}

#[test]
fn ship_gives_up_when_ci_has_not_finished_within_the_bound_naming_what_still_runs() {
    let page = but("tier0 (macos-latest)", "queued", None);
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), vec![Ok(ok(&page))]);
    let e = ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        SHIP,
    )
    .expect_err("gave up");
    assert_eq!(
        e,
        format!(
            "CI has not finished on c0ffee0000 in 180 minutes ({}); nothing is shipped.\n\
             Still running:\n  tier0 (macos-latest): queued, {}\n\
             `cargo xtask ship` waits again; `--skip-checks` ships without waiting.",
            checks_page(),
            job_page("tier0 (macos-latest)")
        )
    );
    assert_eq!(
        f.done("github ").len() as u64,
        super::ci::BOUND_S / super::ci::POLL_S + 1
    );
    assert_eq!(
        f.clock() - T0,
        super::ci::BOUND_S,
        "the machine's clock alone"
    );
    assert!(f.done("git checkout").is_empty() && cuts.borrow().is_empty());
}

#[test]
fn ship_waits_out_githubs_limit_on_calls_and_spreads_the_calls_left_over_the_hour() {
    let running = but("tier0 (macos-latest)", "in_progress", None);
    let pauses = |answers: Vec<Result<machine::GitHubAnswer, String>>| {
        let mut f = Fake::default().github(&runs_url(), answers);
        let (r, said) = ci_on(&mut f, false, false);
        (r, said, f.done("pause"))
    };

    // Spent: asked again once the hour's calls are given back, ten minutes on.
    let (r, said, waits) = pauses(vec![
        Ok(ok(&running)),
        Ok(spent(T0 + 60 + 600)),
        Ok(ok(&green())),
    ]);
    assert!(r.is_ok_and(|l| l.starts_with("CI passed")));
    assert_eq!(waits, ["pause 60000", "pause 601000"]);
    assert!(
        said.contains(
            &"GitHub's hourly limit on calls is spent: asking again in 11 minutes, once it is \
              given back"
                .to_owned()
        ),
        "{said:?}"
    );

    // The hour's last call taken: the next waits for the hour to be given back.
    let mut last_call = ok(&running);
    last_call.remaining = Some(0);
    last_call.reset = Some(T0 + 300);
    let (r, _, waits) = pauses(vec![Ok(last_call), Ok(ok(&green()))]);
    assert!(r.is_ok());
    assert_eq!(waits, ["pause 301000"]);

    // Five calls left with fifty minutes of the hour to go: ten minutes apart.
    let mut few = ok(&running);
    few.remaining = Some(5);
    let (r, _, waits) = pauses(vec![Ok(few), Ok(ok(&green()))]);
    assert!(r.is_ok());
    assert_eq!(waits, ["pause 600000"]);

    // A limit on how fast calls come, which says how long to wait.
    let slow = machine::GitHubAnswer {
        status: 429,
        body: r#"{"message":"You have exceeded a secondary rate limit."}"#.to_owned(),
        retry_after: Some(120),
        ..machine::GitHubAnswer::default()
    };
    let (r, _, waits) = pauses(vec![Ok(slow), Ok(ok(&green()))]);
    assert!(r.is_ok());
    assert_eq!(waits, ["pause 121000"]);

    // Given back only after the wait would end: refused then, naming what still ran.
    let (r, _, waits) = pauses(vec![Ok(ok(&running)), Ok(spent(T0 + 60 + 4 * 3600))]);
    assert_eq!(
        r,
        Err(format!(
            "GitHub's hourly limit on calls is spent for 240 more minutes, past the 180 minutes \
             `ship` waits; nothing is shipped.\nStill running at the last ask:\n  \
             tier0 (macos-latest): in progress, {}\n`cargo xtask ship` asks again; \
             `--skip-checks` ships without asking.",
            job_page("tier0 (macos-latest)")
        ))
    );
    assert_eq!(waits, ["pause 60000"]);

    // No answer: asked again a minute on, and given up after three in a row.
    let (r, _, waits) = pauses(vec![Err("connection reset".into()), Ok(ok(&green()))]);
    assert!(r.is_ok());
    assert_eq!(waits, ["pause 60000"]);
    let (r, _, waits) = pauses(vec![Err("connection reset".into())]);
    assert_eq!(
        r,
        Err(
            "GitHub did not answer for the checks on c0ffee0000 (connection reset); nothing is \
             shipped. `cargo xtask ship` asks again; `--skip-checks` ships without asking."
                .to_owned()
        )
    );
    assert_eq!(waits.len(), super::ci::UNANSWERED as usize - 1);

    // A repository GitHub does not have stops at once.
    let unknown = machine::GitHubAnswer {
        status: 404,
        body: r#"{"message":"Not Found","status":"404"}"#.to_owned(),
        ..machine::GitHubAnswer::default()
    };
    let (r, _, waits) = pauses(vec![Ok(unknown)]);
    assert_eq!(
        r,
        Err(
            "GitHub answered 404 for the checks on c0ffee0000 in dereth-network/dereth: Not \
             Found\n`github_repo` in the setup file names the repository."
                .to_owned()
        )
    );
    assert!(waits.is_empty());
}

#[test]
fn github_is_asked_with_the_token_in_github_token_when_it_is_set_and_with_none_when_not() {
    assert_eq!(machine::TOKEN_VAR, "GITHUB_TOKEN");
    assert_eq!(
        machine::authorization(Some("ghp_abc123\n")).as_deref(),
        Some("Bearer ghp_abc123")
    );
    assert_eq!(machine::authorization(None), None);
    assert_eq!(machine::authorization(Some("  ")), None, "set but empty");
}

#[test]
fn ship_skip_checks_does_not_ask_ci_and_says_so() {
    let failed = but("tier0 (macos-latest)", "completed", Some("failure"));
    let skip = ship::Options {
        skip_checks: true,
        ..SHIP
    };
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), vec![Ok(ok(&failed))]);
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        skip,
    )
    .expect("shipped");
    assert!(f.done("github ").is_empty());
    assert_eq!(cuts.borrow().len(), 1);
    let l = shipping(&[Product::Hub], COMMIT, COMMIT, true).1;
    assert_eq!(
        ship::checks(&mut f, &cfg(), &l, COMMIT, &skip),
        Ok("CI is not asked (--skip-checks).".to_owned())
    );

    // A preflight that pushed nothing for CI (or another commit) is refused without it.
    for pushed in [None, Some("feed".to_owned())] {
        let (mut f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
        l.pushed = pushed;
        let e = ship_with(
            &mut f,
            &mut l,
            &mut cutter(&cuts, None),
            &Runs::default(),
            true,
            SHIP,
        )
        .expect_err("refused");
        assert_eq!(
            e,
            "the preflight did not push c0ffee0000 to origin's preflight branch, so no CI ran on \
             it for this ship: run `cargo xtask preflight` again, or ship with `--skip-checks` \
             (and `--local-tier0` for tier 0 here)"
        );
        assert!(f.done("github ").is_empty() && f.done("git checkout").is_empty());
        ship_with(
            &mut f,
            &mut l,
            &mut cutter(&cuts, None),
            &Runs::default(),
            true,
            skip,
        )
        .expect("shipped without it");
    }
}

#[test]
fn ship_allow_failing_waits_for_every_check_and_ships_despite_the_failed_ones_naming_each() {
    let failing = check_runs(&|n| match n {
        "tier0 (macos-latest)" => ("completed", Some("failure")),
        "web (wasm32)" => ("in_progress", None),
        _ => ("completed", Some("success")),
    });
    let failed = but("tier0 (macos-latest)", "completed", Some("failure"));
    let answers = || vec![Ok(ok(&failing)), Ok(ok(&failed))];
    let allow = ship::Options {
        allow_failing: true,
        ..SHIP
    };
    let cuts = Cuts::default();
    let (f, mut l) = shipping(&[Product::Hub], COMMIT, COMMIT, true);
    let mut f = f.github(&runs_url(), answers());
    ship_with(
        &mut f,
        &mut l,
        &mut cutter(&cuts, None),
        &Runs::default(),
        true,
        allow,
    )
    .expect("shipped");
    assert_eq!(f.done("github ").len(), 2, "the running one waited for");
    assert!(f.last("github ") < f.at("git checkout main"));
    assert_eq!(cuts.borrow().len(), 1);

    let mut f = Fake::default().github(&runs_url(), answers());
    let (r, _) = ci_on(&mut f, true, false);
    assert_eq!(
        r,
        Ok(format!(
            "CI failed on c0ffee0000; shipping despite it (--allow-failing):\n  tier0 \
             (macos-latest): failure, {}",
            job_page("tier0 (macos-latest)")
        ))
    );
    // Green is green with it too.
    let mut f = Fake::default().github(&runs_url(), vec![Ok(ok(&green()))]);
    assert!(ci_on(&mut f, true, false)
        .0
        .is_ok_and(|l| l.starts_with("CI passed")));
}

#[test]
fn ship_takes_its_options_and_refuses_skipping_the_checks_it_lets_fail() {
    let parse =
        |a: &[&str]| super::parse_ship(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(parse(&[]), Ok(SHIP));
    assert_eq!(
        parse(&["--local-tier0", "--allow-failing", "--dry-run"]),
        Ok(ship::Options {
            dry_run: true,
            skip_checks: false,
            allow_failing: true,
            local_tier0: true,
        })
    );
    assert_eq!(
        parse(&["--skip-checks", "--local-tier0"]),
        Ok(ship::Options {
            skip_checks: true,
            local_tier0: true,
            ..SHIP
        })
    );
    assert!(parse(&["--skip-checks", "--allow-failing"]).is_err());
    assert!(parse(&["--tier0"]).is_err_and(|e| e.starts_with("unexpected `--tier0`")));
}

#[test]
fn ship_reads_every_page_of_the_check_runs_and_a_failure_on_the_last_one_refuses() {
    // 101 checks: a full first page that passed, and one on the second that failed.
    let run = |id: u64, name: &str, conclusion: &str| {
        serde_json::json!({
            "id": id,
            "name": name,
            "head_sha": COMMIT,
            "html_url": format!("https://github.com/dereth-network/dereth/actions/runs/1/job/{id}"),
            "status": "completed",
            "conclusion": conclusion,
        })
    };
    let page = |runs: Vec<serde_json::Value>| {
        serde_json::json!({"total_count": 101, "check_runs": runs}).to_string()
    };
    let first = page(
        (0..100)
            .map(|i| run(i, &format!("job {i}"), "success"))
            .collect(),
    );
    let second = page(vec![run(100, "job 100", "failure")]);
    let second_url = super::ci::check_runs_url("dereth-network/dereth", COMMIT, 2);
    let mut f = Fake::default()
        .github(&runs_url(), vec![Ok(ok(&first))])
        .github(&second_url, vec![Ok(ok(&second))]);
    let (r, _) = ci_on(&mut f, false, false);
    assert!(
        r.as_ref().is_err_and(|e| e.contains(
            "  job 100: failure, https://github.com/dereth-network/dereth/actions/runs/1/job/100"
        )),
        "{r:?}"
    );
    assert_eq!(
        f.done("github "),
        [
            format!("github {}", runs_url()),
            format!("github {second_url}")
        ]
    );
}

/// The CI `ship` waits for keeps tier 0's dependency builds and its compiled libraries from the
/// runs on `preflight`, the branch a preflight pushes, and on `main`; no CI job may run longer than
/// `ship` waits; the release workflows keep nothing and build clean.
#[test]
fn ci_keeps_tier0s_builds_from_preflight_within_ships_wait_and_releases_build_clean() {
    let dir = crate::util::workspace_root().join(".github/workflows");
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).expect(f);
    let ci = read("ci.yml") + &read("ci-macos.yml") + &read("tier0.yml");
    let tier0 = read("tier0.yml");
    let cache =
        regex::Regex::new(r"uses: Swatinem/rust-cache@[0-9a-f]{40} # v\d").expect("a pattern");
    let at = |what: &str| {
        tier0
            .find(what)
            .unwrap_or_else(|| panic!("{what}\n{tier0}"))
    };
    let step = cache.find(&tier0).expect("tier0 keeps its builds").start();
    assert!(at("rustup override set") < step && step < at("run: cargo xtask ci tier0"));
    assert!(tier0.contains(&format!(
        "save-if: ${{{{ github.ref == 'refs/heads/main' || github.ref == 'refs/heads/{}' }}}}",
        super::ci::BRANCH
    )));
    assert!(tier0.contains(&format!(
        "SCCACHE_GHA_RW_MODE: ${{{{ (github.ref == 'refs/heads/main' || github.ref == 'refs/heads/{}') && 'READ_WRITE' || 'READ_ONLY' }}}}",
        super::ci::BRANCH
    )));
    assert_eq!(cache.find_iter(&ci).count(), 1, "tier0's alone");
    // Every job's own limit within the wait.
    let limits: Vec<u64> = ci
        .lines()
        .filter_map(|l| l.trim().strip_prefix("timeout-minutes: "))
        .map(|m| m.parse().expect("minutes"))
        .collect();
    assert!(limits.contains(&180), "{limits:?}");
    assert!(
        limits.iter().all(|m| m * 60 <= super::ci::BOUND_S),
        "{limits:?}"
    );
    // Releases build clean.
    let mut releases = 0;
    for e in std::fs::read_dir(&dir).expect("the workflows") {
        let name = e
            .expect("a workflow")
            .file_name()
            .to_string_lossy()
            .into_owned();
        if name.starts_with("release-") {
            releases += 1;
            let text = read(&name);
            assert!(
                !text.to_ascii_lowercase().contains("cache"),
                "{name} keeps a cache"
            );
        }
    }
    assert!(releases >= 6, "{releases} release workflows");
}

/// A change to the launcher's own app is the launcher's alone, and `ship` cuts the launcher before
/// the games, whose packages hold it.
#[test]
fn the_launcher_is_its_own_product_and_ships_before_the_games() {
    let of = |paths: &[&str]| {
        let changed: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
        plan::products_of(&changed, &[], &BTreeMap::new(), &BTreeMap::new())
            .into_iter()
            .collect::<Vec<_>>()
    };
    // The web client's page is made from the launcher's page and art, and only from those.
    assert_eq!(
        of(&["launcher/ui/app.js"]),
        [Product::Launcher, Product::Dereth]
    );
    assert_eq!(
        of(&["launcher/assets/fonts/a.woff2"]),
        [Product::Launcher, Product::Dereth]
    );
    assert_eq!(of(&["launcher/src/main.rs"]), [Product::Launcher]);
    assert_eq!(of(&["dereth/web/www/front.js"]), [Product::Dereth]);
    assert_eq!(of(&["auberean/web/src/lib.rs"]), [Product::Dereth]);
    let at = |p: Product| {
        Product::ALL
            .iter()
            .position(|x| *x == p)
            .expect("a product")
    };
    assert!(at(Product::Launcher) < at(Product::Dereth));
    assert!(at(Product::Launcher) < at(Product::Auberean));
    assert_eq!(Product::Launcher.command_name(), "launcher");
}

/// A Lyceum release whose own folder is unchanged, made only because crates it is built from
/// changed, is preflighted without highlights: `ship` writes the line saying so. With its own
/// folder changed the same empty section stops the preflight, as before.
#[test]
fn a_release_only_of_the_crates_a_product_is_built_from_needs_no_highlights_written() {
    let changes = "D:/repo/lyceum/CHANGES.md";
    let with_lyceum = || {
        counting(
            fake()
                .file(changes, "# Lyceum changes\n\n## Unreleased\n")
                .there("owner@vm.example.org:/srv/emp/empyrean.toml", EMP_TOML),
        )
    };
    let mut repo = repo(&[Product::Hub, Product::Lyceum]);
    repo.own.remove(&Product::Lyceum);
    let mut m = with_lyceum();
    run(
        &mut m,
        &cfg(),
        Path::new("D:/repo"),
        &repo,
        &Options {
            with: vec!["vm".to_owned()],
            dry_run: false,
        },
    )
    .expect("preflighted");
    assert!(
        ledger(&mut m)
            .releases
            .iter()
            .any(|r| r.product == Product::Lyceum && r.version == "0.1.1"),
        "Lyceum is still released"
    );

    let mut m = with_lyceum();
    let e = preflight(&mut m, &[Product::Hub, Product::Lyceum], &["vm"]).expect_err("refused");
    assert!(e.contains("lyceum/CHANGES.md"), "{e}");
}

/// A product with versions tagged since its last published release, never published, is named
/// with them, oldest first; one whose newest tag was published has none; a product tagged here
/// that GitHub lists no published release of is refused, not taken for a first release.
#[test]
fn a_product_tagged_since_its_last_published_release_names_what_was_never_published() {
    use crate::release::published::Listed;
    let tags = |t: &[&str]| t.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let release = |id: u64, tag: &str, draft: bool| Listed {
        id,
        tag: tag.to_owned(),
        draft,
        prerelease: false,
    };
    let list = [
        release(1, "athenaeum-v0.1.12", false),
        release(2, "athenaeum-v0.1.13", true),
        release(3, "network-hub-v0.3.11", false),
        release(4, "network-ace-v0.1.5", false),
    ];
    assert_eq!(
        super::published_state(
            Product::Athenaeum,
            &tags(&[
                "athenaeum-v0.1.11",
                "athenaeum-v0.1.12",
                "athenaeum-v0.1.13"
            ]),
            &list
        ),
        Ok((Some("0.1.12".to_owned()), tags(&["0.1.13"])))
    );
    // The hub's tags are its own: the mod's do not make it unpublished.
    assert_eq!(
        super::published_state(
            Product::Hub,
            &tags(&["network-hub-v0.3.10", "network-hub-v0.3.11"]),
            &list
        ),
        Ok((Some("0.3.11".to_owned()), Vec::new()))
    );
    assert!(super::published_state(Product::Lyceum, &tags(&["lyceum-v0.3.2"]), &list).is_err());
    assert_eq!(
        plan::unpublished_why(Some("0.5.11"), &tags(&["0.5.12", "0.5.13", "0.5.14"])),
        "not published since 0.5.11 (0.5.12, 0.5.13 and 0.5.14 never were)"
    );
    assert_eq!(
        plan::unpublished_why(Some("0.1.12"), &tags(&["0.1.13"])),
        "not published since 0.1.12 (0.1.13 never was)"
    );
}

/// A product released because it was never published since its last release takes the next patch
/// past its newest tag, for the reason it is released, beside the products the branch changed.
#[test]
fn a_product_never_published_since_is_released_at_the_next_patch_past_its_newest_tag() {
    let mut r = repo(&[Product::Empyrean]);
    r.products.insert(Product::Athenaeum);
    r.versions.insert(Product::Athenaeum, "0.1.13".to_owned());
    r.published.insert(Product::Athenaeum, "0.1.12".to_owned());
    r.bumps.insert(
        Product::Athenaeum,
        (
            Bump::Patch,
            plan::unpublished_why(Some("0.1.12"), &["0.1.13".to_owned()]),
        ),
    );
    let mut stamped = BTreeMap::new();
    let releases = super::releases(&r, &mut stamped).expect("releases");
    let athenaeum = releases
        .iter()
        .find(|x| x.product == Product::Athenaeum)
        .expect("released");
    assert_eq!(athenaeum.version, "0.1.14");
    assert_eq!(athenaeum.candidate, "0.1.14-rc.1");
    assert_eq!(
        athenaeum.why,
        "not published since 0.1.12 (0.1.13 never was)"
    );
    assert!(releases.iter().any(|x| x.product == Product::Empyrean));
}
