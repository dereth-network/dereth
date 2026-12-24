//! `dereth-network-hub`: run the hub, or manage its registry.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dereth_network_hub::community;
use dereth_network_hub::operators::Approval;
use dereth_network_hub::registry::{ImportOptions, Registration, Registry};
use dereth_network_hub::server::{self, HubConfig};
use dereth_network_hub::settings::Setting;
use dereth_network_protocol::Federation;

const USAGE: &str = "\
dereth-network-hub -- the Dereth Network's hub and world registry

  dereth-network-hub serve [--listen <addr>] [--insecure-listen] [--run-for <secs>]
                           [--trusted-proxy <ip or cidr>]... [--trusted-proxies-file <file>]...
                           [--client-address-header <name>] [--proxy-hops <n>]
                           [--deny-fetch <ip or cidr>]... [--deny-fetch-file <file>]...
                           [--treestats-url <url> | --no-treestats]
                           [--public-url <url>] [--site-origin <origin>]... [--admin <discord id>]...
                           [--discord-client-id <id>] [--discord-client-secret-file <path>]
                           [--discord-bot-token-file <path>] [--discord-poll-secs <n>]
                           [--approvals-per-day <n>] [--min-account-age-days <n>]
                           [--pending-days <n>]
                           [--wire-log <file>]    one line per link frame: its type, never its body
  dereth-network-hub --version
  dereth-network-hub --registry-schema            the registry schema this build reads
  dereth-network-hub self-update --check|--apply [--policy patch|minor] [--source <url>]
                                                  install a newer release over this binary
  dereth-network-hub register <server.json>       print the new world and its key (once)
  dereth-network-hub update <server.json>         replace a managed world's registration
  dereth-network-hub list                         every world, pending ones included
  dereth-network-hub federation <slug> on|off|unset
  dereth-network-hub phase-group <slug> <group>|--clear
                                                  put a world in a phase group (2 to 12 of a-z,
                                                  0-9 and inner hyphens), or in none: worlds phase
                                                  only within one group, every world in none in
                                                  one together; a serving hub takes it within a
                                                  second
  dereth-network-hub phasing [on|off] [--per-second <n>]
                                                  whether the hub phases at all, for every world,
                                                  and the messages of it a second each world is
                                                  sent, and sends (1 to 10): a serving hub takes
                                                  both within a second, but a linked world sends
                                                  as before until it links again
  dereth-network-hub claim <slug> \"<the ownership evidence you reviewed>\"
  dereth-network-hub verify <slug> \"<the evidence you reviewed>\"
                                                  vouch that a registered world runs at its
                                                  endpoint: verified as a proof verifies it
  dereth-network-hub rotate-key <slug>            a new key; the old one stops working
  dereth-network-hub revoke-key <slug>
  dereth-network-hub import-community <Servers.xml> | --fetch [--url <url>]
                     [--apply] [--skip-conflicts] [--retire-after <n>] [--summary]
                                                  a dry run unless --apply
  dereth-network-hub export-community             the registry as a community list
  dereth-network-hub audit <slug>                 a world's last 100 registry events
  dereth-network-hub backup <file>                a consistent copy of the registry, while it runs
  dereth-network-hub table-counts                 each table's rows, read without migrating the file
  dereth-network-hub defang-copy --this-is-a-copy [--keep <discord id>]...
                                                  for a copy alone: drop every Discord mirror, every
                                                  sign-in and link code, and every person's links
                                                  but the kept ones', so a hub on it reaches no one
  dereth-network-hub reports [--all]              the open reports (every one with --all)
  dereth-network-hub report <id> dismiss|revoke \"<note>\"   revoke: federation off, key revoked, locked
  dereth-network-hub unlock <slug>                lift a revocation's lock
  dereth-network-hub remove <slug>                remove a world for good, freeing its slug
  dereth-network-hub rename <slug> <new slug>     rename a world; everything of it follows
  dereth-network-hub fix-slugs [--apply]          rename the unclaimed community listings whose
                                                  slugs cannot join the network; a dry run
                                                  unless --apply
  dereth-network-hub directory remove <Name@world>   take a character out of the directory and
                                                  hold it out for 30 days; its world is told,
                                                  and its log says so
  dereth-network-hub unlist|relist <slug>         take a world out of the public lists, or back
  dereth-network-hub assign <slug> <discord id>   hand a managed world to an operator
  dereth-network-hub operators                    every operator
  dereth-network-hub end-sessions                 end every sign-in (after a restore); all sign in again
  dereth-network-hub disable-operator <discord id>, enable-operator <discord id>

  --db <path>       the registry (default: hub.sqlite, or DERETH_HUB_DB)
  --domain <name>   the registry's web domain (default: dereth.network)
  --public-url <url>, --site-origin <origin>   the hub's own address and its site's
                    (default: https://hub.<domain> and https://<domain>)

A world's game endpoint is never the domain itself, hub.<domain>, api.<domain>, or the host of
--public-url or a --site-origin. Any other name under the domain is the hub operator's: allowed
from the command line and for an --admin, refused for every other operator and in an import. A
world's links point at --public-url and the first --site-origin, so give these to every command
(or set DERETH_HUB_PUBLIC_URL and DERETH_HUB_SITE_ORIGINS) when they are not the defaults.

`serve` listens on 127.0.0.1:8650 unless --listen names another address. The hub speaks plain
HTTP and ws://, so an address other than loopback is refused unless a TLS proxy in front of it is
named with --trusted-proxy, or --insecure-listen says the keys may travel in the clear. A public
hub needs a proxy that also holds each request until its head has arrived. A key is printed once
and only its digest is kept: store it on the world's server.

Behind proxies, name each (Cloudflare's ranges too) with --trusted-proxy, or list them one to a
line in a --trusted-proxies-file (# starts a comment); --proxy-hops is how many proxies a request
crosses (1, the default, for the hub's own reverse proxy; 2 for Cloudflare and then it), and the
client is read that many entries from the right of X-Forwarded-For; --client-address-header
is x-forwarded-for (the default) or cf-connecting-ip. --treestats-url is where a world with
nothing better has its player count read from, TreeStats' public counts unless named, and
--no-treestats reads none. --deny-fetch (and --deny-fetch-file, one
range to a line) names ranges a verification page is never read from, whatever else allows them:
list the hub's own public address, its IPv6 prefix and its local network. The operator API (world operators signing in
with Discord) is on when --public-url (the hub's own address, DERETH_HUB_PUBLIC_URL), a
--site-origin (DERETH_HUB_SITE_ORIGINS, comma-separated) and --discord-client-id
(DERETH_HUB_DISCORD_CLIENT_ID) are given; the client secret is read from the environment variable
DERETH_HUB_DISCORD_CLIENT_SECRET, or the file --discord-client-secret-file names, never from the
command line. --admin (DERETH_HUB_ADMINS) names the Discord ids that may use the admin routes
and register game endpoints under the domain.
The Discord broker (rooms mirrored into Discord servers' channels and, with sign-in on, tells into
a person's Discord direct messages, with no setting to turn on, with its replies back, and
the bot's /dn command, with which a person speaks in a world's mirror as its own character) is on when the application's bot token is given: from the
environment variable DERETH_HUB_DISCORD_BOT_TOKEN, or the file --discord-bot-token-file names,
never from the command line. It is never logged. The admins mirror the Global room and network
channels, and set the picture the mirrored lines show, through the admin routes; each world's
operator mirrors its own rooms, and the Global room, through the operator API. While a reply to a
tell is awaited, the hub reads the person's direct messages every --discord-poll-secs (3). Discord
sends the /dn command's uses to <public url>/v1/discord/interactions, the application's
Interactions Endpoint URL in Discord's developer portal; the hub registers the command at start.
The hub's settings are the registry's, and its admins change them through the admin routes (the
site's Hub settings), at once: the hub's ceiling on worlds joining the network a day, above each
operator's own 3 (500); how old a Discord account must be to register or claim a world (30 days);
and how long a registered world may wait to be verified before it is removed and its slug freed
(14 days). --approvals-per-day, --min-account-age-days and --pending-days, which set them before,
seed the registry while it holds no value yet; after that the registry's value holds, and a flag
that differs is ignored, with a line in the log naming both. These three flags are to be removed
in a later minor release.

`import-community` reads the community list from a file, or with --fetch from the community
repository (or --url), at most 2 MiB within 30 seconds; a list that does not arrive or does not
read changes nothing. --skip-conflicts applies everything but the conflicts and refused records,
and names them. An applied import counts, for each unclaimed listing the list no longer holds,
the imports in a row it has been missing from, and after --retire-after of them (3) takes it out
of the public lists; it is listed again when it returns. --summary prints one line of counts in
place of the plan.
`self-update` lists the hub's releases (the GitHub repository this build came from, or --source:
https://github.com/<owner>/<name>, or a mirror of its releases API) and takes the newest its
--policy allows: patch (this build's major and minor version, and only a release whose binary
reads the same registry schema) or minor (this major version; the default). A major release, a
pre-release and one that failed here before are never installed. --check says what would be
installed and why the others would not be; --apply downloads this platform's archive, refuses it
unless its SHA-256 is the one the release's SHA256SUMS lists (the only check: releases are not
signed), runs the new binary, which must name the release's version and read this registry, backs
the registry up beside it, and moves this binary aside as <name>.previous-v<version> and the new one
into its place. It needs write access to the binary's folder, and starts or stops nothing: restart
the hub to run the new binary. It exits 0 when a release was (or, with --check, would be)
installed, 3 when none is to be, and 1 when it refused or failed.
For development only: --allow-loopback (loopback endpoints, pages and community lists), --discord-api,
--discord-authorize (a stand-in for Discord, for sign-in and the broker alike).";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("dereth-network-hub: {e}");
            ExitCode::FAILURE
        }
    }
}

/// What `--version` prints: the program and its version.
fn version_line() -> String {
    format!("dereth-network-hub {}", env!("CARGO_PKG_VERSION"))
}

fn take(args: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == flag) {
        None => Ok(None),
        Some(i) => {
            if i + 1 >= args.len() {
                return Err(format!("{flag} needs a value"));
            }
            let v = args.remove(i + 1);
            args.remove(i);
            Ok(Some(v))
        }
    }
}

fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    match args.iter().position(|a| a == flag) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

/// Whether the hub may listen on `listen`: loopback always; any other address only behind a TLS
/// proxy (`proxied`) or when the operator says the keys may travel in the clear (`insecure`).
fn check_listen(listen: std::net::SocketAddr, proxied: bool, insecure: bool) -> Result<(), String> {
    if listen.ip().is_loopback() || proxied {
        return Ok(());
    }
    if insecure {
        server::log(
            "warn",
            &format!(
                "listening on {listen}, which is not loopback, with no TLS proxy named: world keys travel in the clear"
            ),
        );
        return Ok(());
    }
    Err(format!(
        "--listen {listen} is not loopback: name the TLS proxy in front of the hub with --trusted-proxy, or pass --insecure-listen"
    ))
}

/// A value from the command line, or else the environment.
fn flag_or_env(args: &mut Vec<String>, flag: &str, var: &str) -> Result<Option<String>, String> {
    Ok(take(args, flag)?.or_else(|| std::env::var(var).ok().filter(|v| !v.trim().is_empty())))
}

/// An origin: `http(s)://host[:port]`, nothing after it.
fn check_origin(o: &str) -> Result<String, String> {
    let o = o.trim().trim_end_matches('/');
    let ok = (o.starts_with("https://") || o.starts_with("http://"))
        && o.split_once("://")
            .is_some_and(|(_, h)| !h.is_empty() && !h.contains(['/', '?', '#', '@']));
    if ok {
        Ok(o.to_ascii_lowercase())
    } else {
        Err(format!("{o}: an origin, https://host[:port]"))
    }
}

/// The hub's public URL and its site's origins, from the command line or else the environment:
/// the serving hub's own, and the names every command keeps worlds' endpoints off and links to.
fn web_names(args: &mut Vec<String>) -> Result<(Option<String>, Vec<String>), String> {
    let mut public_url = None;
    if let Some(u) = flag_or_env(args, "--public-url", "DERETH_HUB_PUBLIC_URL")? {
        dereth_network_hub::fetch::Url::parse(&u).map_err(|e| format!("--public-url {u}: {e}"))?;
        public_url = Some(u.trim_end_matches('/').to_owned());
    }
    let mut origins = Vec::new();
    while let Some(o) = take(args, "--site-origin")? {
        origins.push(check_origin(&o)?);
    }
    if origins.is_empty() {
        if let Ok(list) = std::env::var("DERETH_HUB_SITE_ORIGINS") {
            for o in list.split(',').filter(|o| !o.trim().is_empty()) {
                origins.push(check_origin(o)?);
            }
        }
    }
    Ok((public_url, origins))
}

/// The operator API's settings: on when the hub's public URL, a site origin and a Discord client
/// id are all given (the secret comes from the environment or a file).
fn operator_api(args: &mut Vec<String>, config: &mut HubConfig) -> Result<(), String> {
    while let Some(a) = take(args, "--admin")? {
        config.admins.push(a);
    }
    if config.admins.is_empty() {
        if let Ok(list) = std::env::var("DERETH_HUB_ADMINS") {
            config.admins = list
                .split(',')
                .map(|a| a.trim().to_owned())
                .filter(|a| !a.is_empty())
                .collect();
        }
    }
    config.approvals_per_day = setting_flag(args, Setting::ApprovalsPerDay)?;
    config.min_account_age_days = setting_flag(args, Setting::MinAccountAgeDays)?;
    config.pending_days = setting_flag(args, Setting::PendingDays)?;
    config.loopback_allowed = take_flag(args, "--allow-loopback");
    let secret_file = take(args, "--discord-client-secret-file")?;
    let api = take(args, "--discord-api")?;
    let authorize = take(args, "--discord-authorize")?;
    broker(args, config, api.as_deref())?;
    if let Some(id) = flag_or_env(args, "--discord-client-id", "DERETH_HUB_DISCORD_CLIENT_ID")? {
        let mut d = dereth_network_hub::discord::Discord::new(id, secret_file.as_deref())?;
        if let Some(a) = api {
            d.api = a.trim_end_matches('/').to_owned();
        }
        if let Some(a) = authorize {
            d.authorize = a;
        }
        config.discord = Some(d);
    }
    let on =
        config.discord.is_some() && config.public_url.is_some() && !config.site_origins.is_empty();
    if config.discord.is_some() && !on {
        return Err(
            "the operator API needs --public-url and --site-origin as well as the Discord client"
                .into(),
        );
    }
    if on {
        server::log(
            "info",
            &format!(
                "operator API on: sign-in returns to {}; {} admin(s)",
                config.site_origins[0],
                config.admins.len()
            ),
        );
    }
    if config.loopback_allowed {
        server::log(
            "warn",
            "--allow-loopback: loopback endpoints and pages are accepted (development only)",
        );
    }
    Ok(())
}

/// The value a flag of `serve` gives one of the hub's settings, within the setting's bounds, which
/// seeds the registry's own while it holds none.
fn setting_flag(args: &mut Vec<String>, setting: Setting) -> Result<Option<u64>, String> {
    let Some(flag) = setting.flag() else {
        return Ok(None);
    };
    take(args, flag)?
        .map(|n| setting.parse_flag(&n))
        .transpose()
}

/// What `serve` says of arguments it does not take: the flags among them, never a value, which
/// could be a secret given where none is read.
fn unexpected(args: &[String]) -> String {
    let flags: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| a.starts_with("--") && a.len() <= 64)
        .collect();
    let values = args.len() - flags.len();
    format!(
        "serve: unexpected {}{}; secrets are read from the environment or a file, never the command line",
        if flags.is_empty() {
            "arguments".to_owned()
        } else {
            flags.join(", ")
        },
        if values > 0 {
            format!(" (and {values} value(s), not shown)")
        } else {
            String::new()
        }
    )
}

/// The Discord broker's settings: on when the application's bot token is given, from the
/// environment or a file (never the command line).
fn broker(args: &mut Vec<String>, config: &mut HubConfig, api: Option<&str>) -> Result<(), String> {
    let token_file = take(args, "--discord-bot-token-file")?;
    let poll = take(args, "--discord-poll-secs")?
        .map(|n| match n.parse::<u64>() {
            Ok(secs) if (1..=3_600).contains(&secs) => Ok(Duration::from_secs(secs)),
            _ => Err(format!("--discord-poll-secs {n}: 1 to 3600")),
        })
        .transpose()?;
    let token = dereth_network_hub::discord::secret_of(
        std::env::var("DERETH_HUB_DISCORD_BOT_TOKEN").ok(),
        token_file.as_deref(),
    )?;
    let Some(token) = token else {
        if token_file.is_some() {
            return Err("--discord-bot-token-file: the file holds no token".into());
        }
        if poll.is_some() {
            return Err("--discord-poll-secs needs the Discord broker: give the bot token (DERETH_HUB_DISCORD_BOT_TOKEN, or --discord-bot-token-file)".into());
        }
        return Ok(());
    };
    let mut b = dereth_network_hub::broker::Broker::new(token);
    if let Some(a) = api {
        b.api = a.trim_end_matches('/').to_owned();
    }
    if let Some(p) = poll {
        b.poll = p;
    }
    if let Some(site) = config.site_origins.first() {
        b.site.clone_from(site);
    }
    config.broker = Some(b);
    Ok(())
}

fn read_json(path: &str) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

#[allow(clippy::too_many_lines)]
fn run(mut args: Vec<String>) -> Result<ExitCode, String> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    if args == ["--version"] {
        println!("{}", version_line());
        return Ok(ExitCode::SUCCESS);
    }
    if args == ["--registry-schema"] {
        println!("{}", dereth_network_hub::registry::SCHEMA_VERSION);
        return Ok(ExitCode::SUCCESS);
    }
    let db = take(&mut args, "--db")?
        .or_else(|| std::env::var("DERETH_HUB_DB").ok())
        .unwrap_or_else(|| "hub.sqlite".into());
    let domain = take(&mut args, "--domain")?.unwrap_or_else(|| "dereth.network".into());
    let (public_url, site_origins) = web_names(&mut args)?;
    let open = || {
        let mut r = Registry::open(&db, &domain, Box::new(std::time::SystemTime::now))
            .map_err(|e| e.to_string())?;
        r.set_web(public_url.as_deref(), &site_origins);
        Ok::<_, String>(r)
    };
    if args.is_empty() {
        return Err(USAGE.into());
    }
    let command = args.remove(0);
    let arg = |i: usize| {
        args.get(i)
            .cloned()
            .ok_or_else(|| format!("{command}: missing argument\n\n{USAGE}"))
    };
    match command.as_str() {
        "serve" => {
            let mut config = HubConfig {
                db: db.clone(),
                domain: domain.clone(),
                public_url: public_url.clone(),
                site_origins: site_origins.clone(),
                ..HubConfig::default()
            };
            if let Some(l) = take(&mut args, "--listen")? {
                config.listen = l.parse().map_err(|e| format!("--listen {l}: {e}"))?;
            }
            while let Some(p) = take(&mut args, "--trusted-proxy")? {
                config.trusted_proxies.push(p.parse()?);
            }
            while let Some(path) = take(&mut args, "--trusted-proxies-file")? {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                let ranges = dereth_network_hub::forwarded::read_ranges(&text)
                    .map_err(|e| format!("{path}: {e}"))?;
                config.trusted_proxies.extend(ranges);
            }
            if let Some(h) = take(&mut args, "--client-address-header")? {
                config.client_header = h.parse()?;
            }
            config.treestats_url =
                if take_flag(&mut args, "--no-treestats") {
                    None
                } else {
                    Some(take(&mut args, "--treestats-url")?.unwrap_or_else(|| {
                        dereth_network_hub::population::TREESTATS_URL.to_owned()
                    }))
                };
            while let Some(p) = take(&mut args, "--deny-fetch")? {
                config.deny_fetch.push(p.parse()?);
            }
            while let Some(path) = take(&mut args, "--deny-fetch-file")? {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                let ranges = dereth_network_hub::forwarded::read_ranges(&text)
                    .map_err(|e| format!("{path}: {e}"))?;
                config.deny_fetch.extend(ranges);
            }
            if let Some(n) = take(&mut args, "--proxy-hops")? {
                config.proxy_hops = n
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=8).contains(n))
                    .ok_or_else(|| format!("--proxy-hops {n}: 1 to 8"))?;
            }
            operator_api(&mut args, &mut config)?;
            config.wire_log = take(&mut args, "--wire-log")?.map(std::path::PathBuf::from);
            let insecure = take_flag(&mut args, "--insecure-listen");
            let run_for = take(&mut args, "--run-for")?
                .map(|s| s.parse::<f64>().map_err(|e| format!("--run-for {s}: {e}")))
                .transpose()?;
            if !args.is_empty() {
                return Err(unexpected(&args));
            }
            check_listen(config.listen, !config.trusted_proxies.is_empty(), insecure)?;
            let running = server::start(config).map_err(|e| e.to_string())?;
            let stop = Arc::new(AtomicBool::new(false));
            let s = Arc::clone(&stop);
            ctrlc::set_handler(move || s.store(true, Ordering::SeqCst))
                .map_err(|e| e.to_string())?;
            let started = std::time::Instant::now();
            while !stop.load(Ordering::SeqCst)
                && run_for.is_none_or(|r| started.elapsed().as_secs_f64() < r)
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            server::log("info", "stopping");
            running.shutdown();
            Ok(ExitCode::SUCCESS)
        }
        "register" => {
            let r = Registration::from_json(&read_json(&arg(0)?)?).map_err(|e| e.message)?;
            let (server, key) = open()?.register(&r).map_err(|e| e.message)?;
            println!(
                "{}",
                pretty(&serde_json::json!({ "server": server, "key": key }))
            );
            eprintln!("Save the key securely; it cannot be retrieved later.");
            Ok(ExitCode::SUCCESS)
        }
        "update" => {
            let r = Registration::from_json(&read_json(&arg(0)?)?).map_err(|e| e.message)?;
            println!("{}", pretty(&open()?.update(&r).map_err(|e| e.message)?));
            Ok(ExitCode::SUCCESS)
        }
        "list" => {
            println!(
                "{}",
                pretty(&serde_json::Value::Array(
                    open()?.everything().map_err(|e| e.message)?
                ))
            );
            Ok(ExitCode::SUCCESS)
        }
        "reports" => {
            let all = take_flag(&mut args, "--all");
            println!("{}", pretty(&open()?.reports(all).map_err(|e| e.message)?));
            Ok(ExitCode::SUCCESS)
        }
        "report" => {
            let out = open()?
                .resolve_report(
                    &arg(0)?,
                    &arg(1)?,
                    &args.get(2).cloned().unwrap_or_default(),
                    None,
                )
                .map_err(|e| e.message)?;
            println!("{}", pretty(&out));
            Ok(ExitCode::SUCCESS)
        }
        "unlock" => {
            open()?.unlock(&arg(0)?).map_err(|e| e.message)?;
            println!("{}: unlocked", arg(0)?);
            Ok(ExitCode::SUCCESS)
        }
        "remove" => {
            open()?.remove(&arg(0)?).map_err(|e| e.message)?;
            println!("{}: removed", arg(0)?);
            Ok(ExitCode::SUCCESS)
        }
        "rename" => {
            let r = open()?.rename(&arg(0)?, &arg(1)?).map_err(|e| e.message)?;
            println!("{} is now {}", r.from, r.to);
            if r.has_key {
                println!(
                    "Its key still works under the new slug; `rotate-key {}` gives a fresh one.",
                    r.to
                );
            }
            match r.approval {
                Some(Approval::Approved) => {
                    println!("It was verified, so it joins the network: federation is on.");
                }
                Some(a) => println!(
                    "Approval onto the network: {}; its federation flag stays unset.",
                    a.word()
                ),
                None => {}
            }
            println!(
                "A serving hub closes a link still open under {} within a second; the world links again once its server names {}.",
                r.from, r.to
            );
            Ok(ExitCode::SUCCESS)
        }
        "fix-slugs" => {
            let apply = take_flag(&mut args, "--apply");
            if !args.is_empty() {
                return Err(format!(
                    "fix-slugs: unexpected {args:?}

{USAGE}"
                ));
            }
            let plan = open()?.fix_slugs(apply).map_err(|e| e.message)?;
            println!(
                "{}",
                pretty(&serde_json::json!({ "applied": apply, "plan": plan }))
            );
            let count = |a: &str| plan.iter().filter(|f| f.action == a).count();
            eprintln!(
                "{}{} renamed, {} kept, {} conflicts",
                if apply { "" } else { "dry run: " },
                count("rename"),
                count("keep"),
                count("conflict")
            );
            Ok(ExitCode::SUCCESS)
        }
        "directory" => {
            if arg(0)? != "remove" {
                return Err(format!("directory: remove <Name@world>\n\n{USAGE}"));
            }
            let address = arg(1)?;
            let was = open()?.take_down(&address).map_err(|e| e.message)?;
            println!(
                "{address}: {} the directory, and held out for {} days",
                if was {
                    "taken out of"
                } else {
                    "not listed; held out of"
                },
                dereth_network_hub::directory::HOLD_DAYS
            );
            Ok(ExitCode::SUCCESS)
        }
        "unlist" | "relist" => {
            let listed = command == "relist";
            open()?
                .set_listed(&arg(0)?, listed)
                .map_err(|e| e.message)?;
            println!("{}: {command}ed", arg(0)?);
            Ok(ExitCode::SUCCESS)
        }
        "assign" => {
            open()?.assign(&arg(0)?, &arg(1)?).map_err(|e| e.message)?;
            println!(
                "{} now belongs to the operator with Discord id {}",
                arg(0)?,
                arg(1)?
            );
            Ok(ExitCode::SUCCESS)
        }
        "operators" => {
            println!("{}", pretty(&open()?.operators().map_err(|e| e.message)?));
            Ok(ExitCode::SUCCESS)
        }
        "end-sessions" => {
            let n = open()?.end_all_sessions().map_err(|e| e.message)?;
            println!("{n} session(s) ended; every operator and person signs in again");
            Ok(ExitCode::SUCCESS)
        }
        "disable-operator" | "enable-operator" => {
            let disable = command == "disable-operator";
            open()?
                .set_operator_disabled(&arg(0)?, disable)
                .map_err(|e| e.message)?;
            println!(
                "{}: {}",
                arg(0)?,
                if disable {
                    "disabled; its sessions have ended"
                } else {
                    "enabled"
                }
            );
            Ok(ExitCode::SUCCESS)
        }
        "federation" => {
            let flag: Federation = arg(1)?
                .parse()
                .map_err(|()| "federation: on, off or unset".to_owned())?;
            open()?
                .set_federation(&arg(0)?, flag)
                .map_err(|e| e.message)?;
            println!("{}: federation {flag}", arg(0)?);
            Ok(ExitCode::SUCCESS)
        }
        "phase-group" => {
            let slug = arg(0)?;
            let group = match arg(1)?.as_str() {
                "--clear" => None,
                g => Some(g.to_owned()),
            };
            open()?
                .set_phase_group(&slug, group.as_deref())
                .map_err(|e| e.message)?;
            match group {
                Some(g) => println!("{slug}: phase group {g}"),
                None => println!("{slug}: in no phase group"),
            }
            Ok(ExitCode::SUCCESS)
        }
        "phasing" => {
            let mut changes = Vec::new();
            if let Some(n) = take(&mut args, "--per-second")? {
                let n = Setting::PhasingPerSecond
                    .parse_flag(&n)
                    .map_err(|_| format!("--per-second {n}: a whole number from 1 to 10"))?;
                changes.push((Setting::PhasingPerSecond, n));
            }
            match args.as_slice() {
                [] => {}
                [word] if word == "on" || word == "off" => {
                    changes.push((Setting::Phasing, u64::from(word == "on")));
                }
                _ => return Err(format!("phasing: on or off\n\n{USAGE}")),
            }
            let registry = open()?;
            registry
                .set_settings(&changes, None)
                .map_err(|e| e.message)?;
            let set = |s| registry.setting(s).map_err(|e| e.message);
            println!(
                "phasing: {}, {} messages a second to each world, and from each as it next links",
                if set(Setting::Phasing)? == 0 {
                    "off"
                } else {
                    "on"
                },
                set(Setting::PhasingPerSecond)?
            );
            Ok(ExitCode::SUCCESS)
        }
        "claim" => {
            let (server, key) = open()?.claim(&arg(0)?, &arg(1)?).map_err(|e| e.message)?;
            println!(
                "{}",
                pretty(&serde_json::json!({ "server": server, "key": key }))
            );
            eprintln!("Save the key securely. The review is recorded in the audit log.");
            Ok(ExitCode::SUCCESS)
        }
        "verify" => {
            let slug = arg(0)?;
            let approval = open()?.vouch(&slug, &arg(1)?).map_err(|e| e.message)?;
            match approval {
                Some(a) => println!(
                    "{slug}: verified by the hub's operator; approval onto the network: {}",
                    a.word()
                ),
                None => println!(
                    "{slug}: verified by the hub's operator; it has no owner, so its federation flag is unchanged"
                ),
            }
            eprintln!("The evidence is recorded in the audit log.");
            Ok(ExitCode::SUCCESS)
        }
        "rotate-key" => {
            println!("{}", open()?.rotate_key(&arg(0)?).map_err(|e| e.message)?);
            eprintln!("The previous key no longer works. Save the new key securely.");
            Ok(ExitCode::SUCCESS)
        }
        "revoke-key" => {
            open()?.revoke_key(&arg(0)?).map_err(|e| e.message)?;
            println!("Key revoked.");
            Ok(ExitCode::SUCCESS)
        }
        "import-community" => {
            let apply = take_flag(&mut args, "--apply");
            let skip_conflicts = take_flag(&mut args, "--skip-conflicts");
            let summary_only = take_flag(&mut args, "--summary");
            let fetch = take_flag(&mut args, "--fetch");
            let any_address = take_flag(&mut args, "--allow-loopback");
            let url = take(&mut args, "--url")?;
            let retire_after = match take(&mut args, "--retire-after")? {
                None => 3,
                Some(n) => n
                    .parse::<u32>()
                    .map_err(|e| format!("--retire-after {n}: {e}"))?,
            };
            let xml = match (fetch || url.is_some(), args.as_slice()) {
                (true, []) => {
                    let url = url.as_deref().unwrap_or(community::COMMUNITY_LIST_URL);
                    let rule: dereth_network_hub::fetch::AddressRule = if any_address {
                        dereth_network_hub::discord::any_address
                    } else {
                        dereth_network_hub::fetch::is_public
                    };
                    community::fetch_list(url, rule)
                        .map_err(|e| format!("community import: {e}; nothing changed"))?
                }
                (false, [path]) => {
                    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?
                }
                _ => {
                    return Err(format!(
                        "import-community: a file, or --fetch, and no more\n\n{USAGE}"
                    ))
                }
            };
            let input = community::parse(&xml)
                .map_err(|e| format!("community import: {e}; nothing changed"))?;
            if apply && input.entries.is_empty() && input.errors.is_empty() {
                // An empty list is far likelier a fault than every world gone at once.
                return Err("community import: the list holds no records; nothing changed".into());
            }
            if !input.errors.is_empty() && !skip_conflicts {
                for (n, name, why) in &input.errors {
                    eprintln!("record {n} ({name}): {why}");
                }
                return Err("Some records are invalid. Nothing was imported; correct the file and preview again.".into());
            }
            if !summary_only {
                for (n, name, why) in &input.errors {
                    eprintln!("record {n} ({name}): refused: {why}");
                }
                for (n, name, what) in &input.warnings {
                    eprintln!("record {n} ({name}): {what}");
                }
            }
            let options = ImportOptions {
                apply,
                skip_conflicts,
                retire_after: (retire_after > 0).then_some(retire_after),
                also_on_list: input.refused_ids.clone(),
            };
            let plan = open()?
                .import_community_with(&input.entries, &options)
                .map_err(|e| e.message)?;
            let line = community::summary(&plan, &input.errors);
            if summary_only {
                println!("{}{line}", if apply { "" } else { "dry run: " });
            } else {
                println!(
                    "{}",
                    pretty(&serde_json::json!({ "applied": apply, "plan": plan }))
                );
                eprintln!("{line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        "export-community" => {
            let all = open()?.all().map_err(|e| e.message)?;
            print!("{}", dereth_network_hub::community::thwarg_xml(&all));
            Ok(ExitCode::SUCCESS)
        }
        "audit" => {
            println!(
                "{}",
                pretty(&open()?.audit(&arg(0)?).map_err(|e| e.message)?)
            );
            Ok(ExitCode::SUCCESS)
        }
        "self-update" => self_update(&mut args, &db),
        "table-counts" => {
            let counts = dereth_network_hub::registry::table_counts(std::path::Path::new(&db))
                .map_err(|e| e.message)?;
            for (table, rows) in counts {
                println!("{table} {rows}");
            }
            Ok(ExitCode::SUCCESS)
        }
        "defang-copy" => {
            if !take_flag(&mut args, "--this-is-a-copy") {
                return Err(format!(
                    "defang-copy: only for a copy of a registry; say so with --this-is-a-copy

{USAGE}"
                ));
            }
            let mut keep = Vec::new();
            while let Some(id) = take(&mut args, "--keep")? {
                keep.push(id);
            }
            if !args.is_empty() {
                return Err(format!(
                    "defang-copy: unexpected {args:?}

{USAGE}"
                ));
            }
            let d = open()?.defang_copy(&keep).map_err(|e| e.message)?;
            println!(
                "{db}: {} Discord mirror(s), {} link(s) of persons not kept, {} sign-in(s) and {} link code(s) taken out",
                d.mirrors, d.links, d.sessions, d.codes
            );
            Ok(ExitCode::SUCCESS)
        }
        "backup" => {
            let to = arg(0)?;
            open()?.backup(&to).map_err(|e| e.message)?;
            println!("{db} copied to {to}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other:?}\n\n{USAGE}")),
    }
}

/// `self-update --check|--apply [--policy patch|minor] [--source <url>]`, for the registry `db`.
fn self_update(args: &mut Vec<String>, db: &str) -> Result<ExitCode, String> {
    use dereth_network_hub::self_update::{self as update, Source};
    let usage = "self-update --check|--apply [--policy patch|minor] [--source <url>]";
    let apply = match (take_flag(args, "--check"), take_flag(args, "--apply")) {
        (true, false) => false,
        (false, true) => true,
        _ => return Err(format!("{usage}: give --check or --apply")),
    };
    let policy = match take(args, "--policy")? {
        None => update::Policy::Minor,
        Some(p) => {
            update::parse_policy(&p).ok_or_else(|| format!("--policy {p}: patch or minor"))?
        }
    };
    let source = Source::parse(
        take(args, "--source")?
            .as_deref()
            .unwrap_or(update::SOURCE_URL),
    )?;
    if !args.is_empty() {
        return Err(format!("{usage}: unexpected {args:?}"));
    }
    let updater = update::for_this_binary(source, std::path::Path::new(db))?;
    let check = updater.check(policy)?;
    for line in update::describe(&updater, &check) {
        println!("{line}");
    }
    let nothing = ExitCode::from(update::NOTHING_TO_INSTALL);
    if !apply {
        return Ok(if check.selection.take.is_some() {
            ExitCode::SUCCESS
        } else {
            nothing
        });
    }
    match updater.apply(&check, &mut |line| println!("{line}"))? {
        None => Ok(nothing),
        Some(installed) => {
            println!(
                "Installed {} {} as {}; the previous binary is {}, and the registry's copy {}.",
                update::PROGRAM,
                installed.version,
                updater.binary.display(),
                installed.previous.display(),
                installed.backup.display()
            );
            println!("Restart the hub to run it.");
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec: hub: `--version` names the program and the version the release's tag carries.
    #[test]
    fn the_version_line_is_the_program_and_its_version() {
        assert_eq!(
            version_line(),
            format!("dereth-network-hub {}", env!("CARGO_PKG_VERSION"))
        );
        assert!(run(vec!["--version".into()]).is_ok());
    }

    /// Spec: hub: `end-sessions` ends every session in the registry, as a restore needs.
    #[test]
    fn end_sessions_ends_every_session_in_the_registry() {
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-end-sessions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite");
        let _ = std::fs::remove_file(&db);
        let db = db.to_str().expect("a path").to_owned();
        let tokens: Vec<String> = {
            let r = Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry");
            ["100", "200"]
                .iter()
                .map(|d| {
                    let op = r.signed_in(d, "Someone").expect("signed in");
                    r.new_session(&op).expect("a session")
                })
                .collect()
        };
        assert!(run(vec!["end-sessions".into(), "--db".into(), db.clone()]).is_ok());
        let r = Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
            .expect("a registry");
        for t in &tokens {
            assert_eq!(r.session(t).expect("asked"), None, "a session ended");
        }
        drop(r);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: `verify` on the command line vouches for an operator's world, recording the
    /// evidence, and refuses evidence too short to be any.
    #[test]
    fn verify_on_the_command_line_vouches_for_a_world() {
        assert!(USAGE.contains("verify <slug>"));
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        {
            let r = Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry");
            let op = r.signed_in("100", "Someone").expect("signed in");
            let world = Registration::from_json(&serde_json::json!({
                "slug": "vouched", "name": "Vouched", "ruleset": "PvE",
                "endpoint": { "mode": "manual", "address": "play.vouched.example", "port": 9000 },
                "emulator": { "family": "ACE" },
            }))
            .expect("a registration");
            r.register_for(&op, &world).expect("registered");
        }
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        assert!(run(s(&["verify", "vouched", "short", "--db", &db])).is_err());
        run(s(&[
            "verify",
            "vouched",
            "Saw it running on a call with its operator.",
            "--db",
            &db,
        ]))
        .expect("vouched");
        let r = Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
            .expect("a registry");
        let shown = r.server("vouched").expect("read").expect("there");
        assert_eq!(shown["ownership"]["state"], "managed", "{shown}");
        drop(r);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: registry: `phase-group` on the command line puts a world in a phase group, and
    /// `--clear` in none; a name that cannot name a group and a world the registry does not have
    /// are refused.
    #[test]
    fn phase_group_on_the_command_line_puts_a_world_in_a_group_or_none() {
        use dereth_network_hub::core::Directory as _;
        use dereth_network_hub::phase::Group;
        assert!(USAGE.contains("phase-group <slug> <group>|--clear"));
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-phase-group-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        let open = || {
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry")
        };
        let world = Registration::from_json(&serde_json::json!({
            "slug": "aa", "name": "World aa", "ruleset": "PvE",
            "endpoint": { "mode": "manual", "address": "192.0.2.1", "port": 9000 },
            "emulator": { "family": "ACE" },
        }))
        .expect("a registration");
        open().register(&world).expect("registered");
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        run(s(&["phase-group", "aa", "east", "--db", &db])).expect("set");
        assert_eq!(open().phase_group("aa"), Group::In("east".into()));
        assert!(run(s(&["phase-group", "aa", "East", "--db", &db])).is_err());
        assert!(run(s(&["phase-group", "zz", "east", "--db", &db])).is_err());
        assert!(
            run(s(&["phase-group", "aa", "--db", &db])).is_err(),
            "no group named"
        );
        assert_eq!(open().phase_group("aa"), Group::In("east".into()));
        run(s(&["phase-group", "aa", "--clear", "--db", &db])).expect("cleared");
        assert_eq!(open().phase_group("aa"), Group::None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: phasing: `phasing off` on the command line turns phasing off for the whole hub and
    /// `phasing on` turns it on again, and `--per-second` sets how many messages of it a second go
    /// to and from each world, each in the hub's settings log; it is on to start, at ten a second,
    /// and anything else is refused.
    #[test]
    fn phasing_on_the_command_line_turns_it_off_and_on_for_the_hub() {
        use dereth_network_hub::core::Directory as _;
        assert!(USAGE.contains("phasing [on|off] [--per-second <n>]"));
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-phasing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        let open = || {
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry")
        };
        let phasing = |word: &[&str]| {
            let given = [&["phasing"], word, &["--db", &db]].concat();
            run(given.into_iter().map(str::to_owned).collect())
        };
        let set = || {
            let set = open().phasing().expect("read");
            (set.on, set.pace.per_sec)
        };
        phasing(&[]).expect("asked");
        assert_eq!(set(), (true, 10.0), "on to start");
        phasing(&["off"]).expect("off");
        assert_eq!(set(), (false, 10.0));
        for bad in [
            &["0"][..],
            &["on", "off"],
            &["on", "--per-second", "0"],
            &["on", "--per-second", "11"],
            &["on", "--per-second"],
        ] {
            assert!(phasing(bad).is_err(), "{bad:?}");
        }
        assert_eq!(set(), (false, 10.0), "none of it");
        phasing(&["on", "--per-second", "5"]).expect("on, at half the pace");
        assert_eq!(set(), (true, 5.0));
        let log = open().settings_log(10).expect("the log");
        assert_eq!(log.len(), 3, "{log:?}");
        assert_eq!(log[2]["details"]["name"], "phasing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: `directory remove` on the command line takes a character out of the directory
    /// and holds it out, its world owing hearing so; a world the registry does not have is
    /// refused.
    #[test]
    fn directory_remove_on_the_command_line_takes_a_character_out() {
        use dereth_network_protocol::{Address, OffBy, Profile};
        assert!(USAGE.contains("directory remove <Name@world>"));
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-directory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        let eve = Address::parse("Eve@aa").expect("an address");
        let open = || {
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry")
        };
        {
            let r = open();
            let world = Registration::from_json(&serde_json::json!({
                "slug": "aa", "name": "World aa", "ruleset": "PvE",
                "endpoint": { "mode": "manual", "address": "192.0.2.1", "port": 9000 },
                "emulator": { "family": "ACE" },
            }))
            .expect("a registration");
            r.register(&world).expect("registered");
            r.set_federation("aa", Federation::On).expect("on");
            let profile = Profile {
                level: 10,
                heritage: 1,
                gender: 2,
                ..Profile::default()
            };
            r.listing(&eve, Some(&profile.clone().into()))
                .expect("listed");
            assert!(r.directory_character("Eve@aa").expect("asked").is_some());
        }
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        run(s(&["directory", "remove", "Eve@aa", "--db", &db])).expect("taken out");
        let r = open();
        assert_eq!(r.directory_character("Eve@aa").expect("asked"), None);
        assert_eq!(
            r.owed_offs("aa").expect("asked"),
            vec![(eve, OffBy::Operator)]
        );
        drop(r);
        assert!(run(s(&["directory", "remove", "Eve@zz", "--db", &db])).is_err());
        assert!(run(s(&["directory", "list", "--db", &db])).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: `rename` and `fix-slugs` on the command line: a rename moves the world and
    /// refuses a slug that cannot join the network; `fix-slugs` is a dry run unless applied.
    #[test]
    fn rename_and_fix_slugs_on_the_command_line() {
        assert!(
            USAGE.contains("rename <slug> <new slug>") && USAGE.contains("fix-slugs [--apply]")
        );
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        let open = || {
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry")
        };
        let world = |slug: &str| {
            Registration::from_json(&serde_json::json!({
                "slug": slug, "name": "A World", "ruleset": "PvE",
                "endpoint": { "mode": "manual", "address": "192.0.2.1", "port": 9000 },
                "emulator": { "family": "ACE" },
            }))
            .expect("a registration")
        };
        open()
            .register(&world("hollowtide-pk"))
            .expect("registered");
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        assert!(run(s(&[
            "rename",
            "hollowtide-pk",
            "hollowtide-pvp",
            "--db",
            &db
        ]))
        .is_err());
        run(s(&["fix-slugs", "--db", &db])).expect("a dry run");
        run(s(&["rename", "hollowtide-pk", "hollowtide", "--db", &db])).expect("renamed");
        let r = open();
        assert!(r.server("hollowtide").expect("read").is_some());
        assert!(r.server("hollowtide-pk").expect("read").is_none());
        drop(r);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: `register` on the command line puts a world under the hub's own domain, but
    /// never at the host of a `--site-origin` it is given.
    #[test]
    fn register_on_the_command_line_uses_the_domain_but_not_the_sites_host() {
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-domain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        let register = |slug: &str, address: &str| {
            let file = dir.join(format!("{slug}.json"));
            let world = serde_json::json!({
                "slug": slug, "name": "Test World", "ruleset": "PvE",
                "endpoint": { "mode": "manual", "address": address, "port": 9000 },
                "emulator": { "family": "ACE" },
            });
            std::fs::write(&file, world.to_string()).expect("written");
            run([
                "register",
                file.to_str().expect("a path"),
                "--db",
                &db,
                "--site-origin",
                "https://play.test",
            ]
            .map(str::to_owned)
            .to_vec())
        };
        assert!(register("test-one", "test1.dereth.network").is_ok());
        assert!(register("refused", "play.test").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A community list of the worlds `names`, each with an id of its own.
    fn list_of(names: &[&str]) -> String {
        let items: String = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                format!(
                    "<ServerItem><id>00000000-0000-4000-8000-{i:012}</id><name>{name}</name>\
                     <server_host>192.0.2.10</server_host><server_port>9000</server_port>\
                     <type>PvE</type></ServerItem>"
                )
            })
            .collect();
        format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><ArrayOfServerItem>{items}</ArrayOfServerItem>")
    }

    /// A stand-in for the list's host on loopback: answers one request with `status` and `body`.
    fn serve_once(status: u16, body: Vec<u8>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("an address");
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut head = Vec::new();
                let mut b = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&b[..n]),
                    }
                }
                let _ = write!(
                    s,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        format!("http://{addr}/Servers.xml")
    }

    /// Spec: hub: a fetched import whose list does not arrive or does not read changes nothing
    /// and counts as no run; one that reads counts.
    #[test]
    fn a_fetch_that_fails_changes_nothing() {
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-community-fetch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite");
        let _ = std::fs::remove_file(&db);
        let db = db.to_str().expect("a path").to_owned();
        let file = dir.join("Servers.xml");
        std::fs::write(&file, list_of(&["Alpha", "Beta"])).expect("written");
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        run(s(&[
            "import-community",
            file.to_str().expect("a path"),
            "--apply",
            "--db",
            &db,
        ]))
        .expect("imported");
        let fetched = |url: &str| {
            run(s(&[
                "import-community",
                "--fetch",
                "--url",
                url,
                "--allow-loopback",
                "--apply",
                "--skip-conflicts",
                "--retire-after",
                "1",
                "--summary",
                "--db",
                &db,
            ]))
        };
        let alpha_only = list_of(&["Alpha"]).into_bytes();
        let mut too_long = list_of(&["Alpha"]).into_bytes();
        too_long.resize(community::MAX_LIST_BYTES + 1, b' ');
        let dead = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            format!("http://{}/Servers.xml", l.local_addr().expect("an address"))
        };
        for (what, url) in [
            ("an error status", serve_once(500, alpha_only.clone())),
            ("a list too long", serve_once(200, too_long)),
            (
                "not a list",
                serve_once(200, b"<html>moved</html>".to_vec()),
            ),
            (
                "an empty list",
                serve_once(200, b"<ArrayOfServerItem/>".to_vec()),
            ),
            ("no answer", dead),
        ] {
            let e = fetched(&url).expect_err(what);
            assert!(e.contains("nothing changed"), "{what}: {e}");
        }
        let beta = || {
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry")
                .public_server("beta")
                .expect("asked")
        };
        let kept = beta().expect("still listed after five failed runs");
        assert!(kept["provenance"].is_object());
        fetched(&serve_once(200, alpha_only)).expect("a run");
        assert!(beta().is_none(), "the run that read counted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: an address other than loopback is refused unless a TLS proxy is named or the
    /// operator accepts keys in the clear.
    #[test]
    fn a_listen_address_other_than_loopback_needs_a_proxy_or_the_operators_word() {
        let lo: std::net::SocketAddr = "127.0.0.1:8650".parse().expect("an address");
        let any: std::net::SocketAddr = "0.0.0.0:8650".parse().expect("an address");
        assert!(check_listen(lo, false, false).is_ok());
        assert!(check_listen(any, false, false).is_err());
        assert!(check_listen(any, true, false).is_ok());
        assert!(check_listen(any, false, true).is_ok());
    }

    /// Spec: hub: a hub refuses to start on a registry whose schema is newer than the one it
    /// reads, so a binary put back after an update that moved the schema forward does not run on
    /// it.
    #[test]
    fn serve_refuses_a_registry_newer_than_it() {
        let dir = std::env::temp_dir().join(format!("dereth-hub-cli-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        drop(
            Registry::open(&db, "dereth.network", Box::new(std::time::SystemTime::now))
                .expect("a registry"),
        );
        let c = rusqlite::Connection::open(&db).expect("opened");
        c.pragma_update(
            None,
            "user_version",
            dereth_network_hub::registry::SCHEMA_VERSION + 1,
        )
        .expect("a newer schema");
        drop(c);
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        let e = run(s(&[
            "serve",
            "--listen",
            "127.0.0.1:0",
            "--run-for",
            "0",
            "--db",
            &db,
        ]))
        .expect_err("refused");
        assert!(e.contains("newer than this hub"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spec: hub: `self-update` exits 3 when no release is to be installed, with `--check` and
    /// with `--apply` alike, and refuses a command without exactly one of them or with a policy
    /// other than `patch` or `minor`.
    #[test]
    fn self_update_exits_3_when_there_is_nothing_to_install() {
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
        for bad in [
            &["self-update"][..],
            &["self-update", "--check", "--apply"],
            &["self-update", "--check", "--policy", "major"],
            &[
                "self-update",
                "--check",
                "--source",
                "https://gitlab.com/a/b",
            ],
        ] {
            assert!(run(s(bad)).is_err(), "{bad:?}");
        }
        let dir =
            std::env::temp_dir().join(format!("dereth-hub-cli-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let db = dir.join("hub.sqlite").to_str().expect("a path").to_owned();
        for mode in ["--check", "--apply"] {
            let older = format!(
                r#"[{{"tag_name": "network-hub-v0.0.1", "assets": []}}, {{"tag_name": "network-hub-v{}", "assets": []}}]"#,
                env!("CARGO_PKG_VERSION")
            );
            let url = serve_once(200, older.into_bytes());
            let mirror = url.replace("/Servers.xml", "/repos/someone/hub");
            let code = run(s(&[
                "self-update",
                mode,
                "--policy",
                "patch",
                "--source",
                &mirror,
                "--db",
                &db,
            ]))
            .expect("checked");
            assert_eq!(code, ExitCode::from(3), "{mode}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
