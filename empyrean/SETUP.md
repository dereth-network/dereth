# Setting up an Empyrean server

This guide takes you from nothing to a running Empyrean shard that players can log in to, and
covers keeping it up to date and moving over from ACE.

Empyrean (`empyrean-server`) is a port of ACE, the Asheron's Call server emulator. It is one
executable with no database server to install: the world's content is a read-only file you build
once (`world.pack`), and accounts and characters live in two SQLite files the server creates.

Contents:

1. [What you need](#1-what-you-need)
2. [Build the world database](#2-build-the-world-database)
3. [Configure](#3-configure)
4. [Run](#4-run)
5. [Connect a client](#5-connect-a-client)
6. [Keeping up to date](#6-keeping-up-to-date)
7. [Migrating from ACE](#7-migrating-from-ace)
8. [Troubleshooting](#8-troubleshooting)

---

## 1. What you need

| What | Where it comes from |
| --- | --- |
| The retail dat files: `client_portal.dat`, `client_cell_1.dat`, `client_highres.dat`, `client_local_English.dat` | Your own Asheron's Call client install. The project ships none, and never will. |
| `empyrean-server` and `empyrean-import` (`.exe` on Windows) | A release package, or built from source (below). |
| The world database | Dereth's own world releases ([empyrean-world](https://github.com/dereth-network/empyrean-world)), which `empyrean-import fetch` downloads for you (section 2). ACE-World's SQL release stays a choice for the end of retail. |

A release package holds the two binaries, this guide, `README.md`, `DIVERGENCES.md`, `ACE-BUGS.md`,
`empyrean.toml.example`, `LICENSE`, `NOTICE.txt` (which names the exact source commit the release
was built from) and `THIRD-PARTY-LICENSES.html`. It holds no game data. `empyrean-server --version`
names the version and commit of the binary you have.

### Building from source

The server's crates are members of a Cargo workspace. Install a current stable Rust toolchain
(https://rustup.rs), then from the workspace root (the folder holding the top-level `Cargo.toml`):

```
cargo build --profile server-release -p empyrean-server -p empyrean-import
```

The binaries land in `target/server-release/` under the workspace root. `--release` works too
(into `target/release/`), without the server's link-time optimisation.

On macOS, released binaries are not notarised. If Gatekeeper blocks them, run once:

```
xattr -d com.apple.quarantine empyrean-server empyrean-import
```

---

## 2. Build the world database

The server reads its world (every creature, item, spawn, quest and recipe) from `world.pack`.

### 2.1 The one command

```
empyrean-import fetch --pack
```

This downloads the end of retail's world from Dereth's own world releases
(https://github.com/dereth-network/empyrean-world, the release this server build was tested
against), checks it against the SHA-256 its manifest gives, and writes `world.pack` in the current
folder. `--era launch` or `--era infiltration` takes that era's world instead, from the same
releases. The release and its pack are kept in the cache folder below.

### 2.1.1 ACE-World's world database

ACE-World's SQL release stays a choice for the end of retail (`--world patches`), and the February
2005 world for Infiltration (`--world 16py`). The project does not distribute ACE's packs: you
download the release and build your own. ACE-World's data is licensed AGPL-3.0 by its authors.

```
empyrean-import fetch --world patches --pack
```

This downloads the ACE-World release this server build was tested against from
https://github.com/ACEmulator/ACE-World-16PY-Patches/releases, checks the download's SHA-256
against the value built into `empyrean-import`, unzips it, keeps the dump in a cache folder, and
builds `world.pack` (and `world.pack.report.json`) in the current folder. It needs an internet
connection once; a release already in the cache is not downloaded again. A SHA-256 that does not
match stops it with an error, and nothing is cached.

The cache is a per-user folder, so every copy of the server on the machine shares it:

| System | Cache folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\Empyrean\world-database` |
| macOS | `~/Library/Caches/Empyrean/world-database` |
| Linux | `$XDG_CACHE_HOME/empyrean/world-database`, else `~/.cache/empyrean/world-database` |

It holds one `ACE-World-Database-v0.9.<n>.sql` per release fetched (about 150 MB each). The
options:

| Option | What it does |
| --- | --- |
| `--pack` | build `world.pack` from the dump once it is fetched |
| `--out <world.pack>`, `--report <report.json>` | with `--pack`: where the pack and its report go |
| `--version <n>` | fetch release `v<n>` (for example `--version 0.9.294`) instead |
| `--latest` | fetch the newest release, and print its tag and SHA-256 |
| `--dir <folder>` | cache the dump in `<folder>` instead |

Without `--pack` it only fetches, and prints where the dump is. For `--version` and `--latest`
the download is checked against the SHA-256 GitHub publishes for the asset.

**By hand**, if the machine cannot reach GitHub: on the releases page, expand "Assets" under the
release, download `ACE-World-Database-v0.9.<n>.sql.zip`, and unzip it (`unzip` on Linux and macOS,
`Expand-Archive` in PowerShell, or Explorer's "Extract all"). With the GitHub CLI
(https://cli.github.com), `gh release download --repo ACEmulator/ACE-World-16PY-Patches --pattern
"ACE-World-Database-*.sql.zip"` takes the latest release. You get one file,
`ACE-World-Database-v0.9.<n>.sql`; build the pack from it as in 2.2.

### 2.2 Build the pack

`fetch --pack` does this for you. By hand, or from a dump you already have:

```
empyrean-import --sql ACE-World-Database-v0.9.<n>.sql --out world.pack
```

It takes a few seconds and writes two files:

- `world.pack`: the world database the server reads. It never changes once built; the server
  checks its structure and content hash every time it starts.
- `world.pack.report.json`: what went in: rows read per table, records per pack table, the
  content hash, and (when you give content patches) what each input file added, replaced and
  deleted. `unknown_tables` and `unread_columns` should both be empty; if not, the release changed
  ACE's database schema and this server build does not read the new parts yet.

The build is deterministic: the same inputs always give the same pack and content hash.

**Your own content.** If you keep content changes as ACE-style SQL files (one object per file, a
`DELETE` then its `INSERT`s) or ACE's JSON exports, bake them in over the release; later inputs win
over earlier ones:

```
empyrean-import --sql ACE-World-Database-v0.9.<n>.sql --patches my-content/sql --json my-content/json --out world.pack
```

A folder means every `.sql` (or `.json`) file beneath it, in sorted path order. A statement that
fails stops the build and names the file and line; no pack is written.
`--now "YYYY-MM-DD HH:MM:SS"` sets the timestamp written wherever ACE would stamp the current
time (default 2000-01-01 00:00:00).

### 2.3 Verify it

The server corrects a small number of values in ACE's data as it reads them (each correction is
built into the server binary). Check that they all meet the pack:

```
empyrean-import --corrections world.pack
```

It lists every correction as `applies`, `stale` or `absent`, and exits with status 0 when every
entry applies. On the ACE-World release a server build was tested against, all of them should
apply. On a newer release, a `stale` or `absent` entry usually means ACE changed that value
itself; the server still starts, and logs the entry as a warning.

---

## 3. Configure

### 3.1 Lay out a folder

The simplest layout is one folder holding everything:

```
empyrean/
  empyrean-server        (empyrean-server.exe on Windows)
  empyrean-import
  empyrean.toml
  world.pack
```

The dat files can stay in your client install; `empyrean.toml` points at them.

### 3.2 Write `empyrean.toml`

`empyrean.toml` is the server's only configuration. Every key is optional; a key left out keeps its
default. A minimal file:

```toml
[server]
world_name = "My World"
# The folder that holds the four dat files.
dat_files_directory = 'C:\Games\AC'   # Windows (single quotes: backslashes as written)
# dat_files_directory = "~/ac-client"  # Linux or macOS
world_pack_path = "./world.pack"
log_level = "info"
# The status endpoint; leave it out to keep it off.
status_address = "127.0.0.1:9100"

[server.network]
host = "0.0.0.0"
port = 9000
```

Every key, with its default and the ACE setting it stands for (or "Empyrean only"), is in
`empyrean.toml.example`. The sections are `[server]`, `[server.network]`, `[server.accounts]`,
`[[server.preloaded_landblocks]]`, `[database]`, `[offline]` and `[ddd]`. Two ways to get a
complete, commented file to edit (either one):

```
cp empyrean.toml.example empyrean.toml           # the shipped example
empyrean-server --write-config empyrean.toml     # or: the configuration the server would use now
```

`--write-config` never overwrites an existing file.

In a double-quoted TOML string, write each backslash twice (`"C:\\Games\\AC"`); a single-quoted
string takes them as they are but cannot contain a `'` (for a folder like `Asheron's Call`, use
a double-quoted string: `"C:\\Games\\Asheron's Call"`). A key the server does not know is logged
as a warning and ignored.

### 3.3 How paths are read

Every path in `empyrean.toml` (`dat_files_directory`, `world_pack_path`, `world_overlay_path`,
`world_base_sql`, `world_base_patches`, `shard_db_path`, `auth_db_path`) follows one rule:

- a leading `~` is your home folder (`~user/...` is not expanded);
- an absolute path is used as written;
- a relative path is relative to **the folder `empyrean.toml` is in**, not to where the server was
  started from (running on the defaults, with no file, it is the working directory).

Two defaults also search: an empty `dat_files_directory` and the default `world_pack_path`
(`./world.pack`) are looked for beside `empyrean.toml`, then beside `empyrean-server`. At
`log_level = "info"` the server logs where every path resolved (`Paths: ...` lines).

### 3.4 Which file the server reads

- Without options, the server reads `empyrean.toml` from the working directory, else from beside
  `empyrean-server`, and logs which one it read. With neither, it runs on the defaults and warns.
- `--config <path>` names the file; it must exist.
- **No environment variables** are read. Everything is a key in `empyrean.toml`, apart from
  `--config`, `--status <ip>:<port>` (overrides `status_address`) and `--run-for <seconds>` on the
  command line.

### 3.5 Firewall

The server listens on **two UDP ports**: `port` and `port + 1` (9000 and 9001 by default). Open
both, inbound, for UDP. Nothing else needs to be open to players; the status endpoint in
particular should not be.

A world with a data overlay also listens on **TCP** `port` (or `[dat_overlay] bulk_port`), where
the Dereth client takes its data patch as one stream. Open it, inbound, for TCP; a client that
cannot reach it is patched over UDP instead, only more slowly. `[dat_overlay] bulk = false` turns
it off. The browser takes the same stream through the WebSocket endpoint, so it needs no port of
its own.

With the WebSocket endpoint on ([4.7](#47-websocket-browser-clients)), open its TCP port too when
it serves `wss://` itself. Behind a reverse proxy, open only the proxy's port (443), and keep the
endpoint on loopback or a private address that only the proxy can reach.

---

## 4. Run

### 4.1 First start

From the folder with `empyrean.toml`:

```
./empyrean-server            # Linux or macOS
.\empyrean-server.exe        # Windows
```

On its first start the server creates `shard.db` (characters, their items and the server
properties) and `auth.db` (accounts) at the paths in `[database]` (default: beside
`empyrean.toml`). They are SQLite files; SQLite also keeps `-wal` and `-shm` files beside them
while the server runs. With `log_level = "info"` the start-up lines show the paths, the world
pack's content hash and the corrections that apply.

The server refuses to start without usable dat files or a usable `world.pack`, and says where it
looked (see [Troubleshooting](#8-troubleshooting)).

### 4.2 Accounts and your admin account

Accounts are created on first login by default: a player logs in with a new name and password,
and the account is made with them (`[server.accounts] allow_auto_account_creation = true`). A new
account gets `default_access_level` (0, Player).

**The first account is the admin.** While `auth.db` holds no admin account, the server warns at
start-up, and the next account created becomes an Admin (level 5), however it is created. So on
a fresh server, the simplest route is to log in first with the account you want to be admin.

To create or promote accounts from the server console (console commands are typed without `@`):

```
accountcreate <name> <password> 5        # a new admin account
set-accountaccess <name> 5               # promote an existing account
set-accountpassword <name> <newpassword>
accountget <name>
```

Access levels are 0 Player, 1 Advocate, 2 Sentinel, 3 Envoy, 4 Developer, 5 Admin (a number or the
name). An admin can use the same commands in game with `@`. If you turn off
`allow_auto_account_creation`, create each player's account with `accountcreate`.

### 4.3 The console

When the server runs in a terminal, it reads commands at the `empyrean>> ` prompt:

- `empcommands` lists the commands (ACE's `acecommands` works too), and `emphelp` gives help
  (ACE's `acehelp`).
- `exit` shuts the server down cleanly. Ctrl-C does the same; a second Ctrl-C exits at once,
  **without saving**.
- `save-world` saves every player and what the world keeps (houses, what is stored in them,
  everything a clean shutdown saves) now, and keeps the world running. It says `Saved.` once the
  database has written it all.
- `backup-world` does what `save-world` does, then backs up the players and accounts (6.3).
- `config-write [<path>] [-f]` writes the configuration in use as a commented `empyrean.toml`.
- `import-character <file> <account> [<new name>]` brings a character exported from another
  Empyrean world (a `.empyrean-character` file, as Lyceum's Characters tab writes one) into an
  account here, under a new name if its own is taken. It is off until you set
  `allow_character_import = true` under `[server.accounts]`. The character must be of this world's
  era, every kind of object it holds must be in this world's database, and its stats must add up
  as a player's do, or it is refused. Its items' own properties are not checked, and a playtest
  character was made, not earned: import only characters you trust. An administrator's character
  brought into a player's account becomes a player's.
- `import-treasure <death|wielded> <id>` imports a loot table's file from the content folder
  (`sql/treasure_death/00037.sql` and the like), and the world draws from the new rows at once.
- `roll-treasure <id> [times]` draws a loot table (its death treasure, else its wielded treasure)
  up to 1000 times and lists what each draw made. Nothing it makes enters the world.
- `try-conversation <asked.json> <answered.json>` tries what a character says and does to a player
  of a chosen level, quests and items, as Lyceum asks it to, and writes what came of it. It is
  tried in a world of its own, and nothing of it is kept.

**The admin channel.** A program on the same computer can use the console too, which is how the
Dereth launcher passes commands to a world it did not start, a service among them. At each start
the server listens on loopback, on a port the system picks, and writes the address and a new
random secret to `admin-channel.json` in its folder (the configuration's, else the working
directory); it removes the file when it stops. A program that reads the file connects, sends the
secret as its first line, then sends console commands, one a line, and reads what the console
shows, replies and log lines, as JSON lines (`{"line": "..."}`). A connection that does not begin
with the secret is closed without a word, and at most four are connected at once.

So whoever can read the world's folder can type console commands, as whoever can read it can read
its databases. On Linux and macOS the file is readable by the server's own user alone; on Windows
it has the folder's permissions, so keep a world that runs as a service in a folder only its
administrators can read. `[server] admin_channel = false` turns the channel off: no port, no file.

### 4.4 Logs

The server logs to standard error, at `[server] log_level`: `error`, `warn`, `info` (the default),
`debug` or `trace`. To keep a log file, redirect standard
error (`./empyrean-server 2>> empyrean.log`), or let a service manager collect it (below). Anything
the port does not do yet is logged once as `not ported: ACE: <name>`. The lines ACE writes straight
to its console (quest and contract bookkeeping, loot-table loading, cast records) are ordinary log
lines here, under the target `console`, so the level filters them like any other; at `debug` and
`trace`, where each line names its source, they read `console: ...`.

### 4.5 Running as a service

A service has no terminal, so turn the console off:

```toml
[server]
interactive_console = false
```

Stop the server with Ctrl-C, or on Linux and macOS with SIGINT, SIGTERM or SIGHUP; it then saves and shuts down.
A second interrupt exits at once.

**Linux (systemd).** Create the dedicated `empyrean` user and give it the install folder (it
writes the databases and their backups there, and an update replaces the binaries there):

```sh
sudo useradd --system --home-dir /opt/empyrean --shell /usr/sbin/nologin empyrean
sudo chown -R empyrean:empyrean /opt/empyrean
```

Without the user, the unit fails at once with `status=217/USER`. An example unit,
`/etc/systemd/system/empyrean.service`, for a server installed in `/opt/empyrean`:

```ini
[Unit]
Description=Empyrean server
After=network-online.target
Wants=network-online.target

[Service]
User=empyrean
ExecStart=/opt/empyrean/empyrean-server --config /opt/empyrean/empyrean.toml
TimeoutStopSec=120
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

Then `systemctl daemon-reload`, `systemctl enable --now empyrean`, and read the log with
`journalctl -u empyrean`. Because relative paths follow `empyrean.toml`, the service needs no
`WorkingDirectory`.

**Windows.** Windows cannot run a console program as a service by itself. Use a service wrapper
that starts `empyrean-server.exe --config <path>\empyrean.toml`, stops it with Ctrl-C, and captures
its standard error to a file; or run it in a terminal that stays open. Keep
`interactive_console = false` whenever there is no one at a console.

A server that updates itself (6.4) restarts into the new release inside the same service on
either system; nothing else needs configuring.

### 4.6 The status endpoint

With `status_address` set (or `--status <ip>:<port>`), the server answers:

- `GET /health`: `200 ok` while the world responds, otherwise `503`, for a monitor or a health
  check;
- `GET /status` (also `GET /v1/world`, the address a launcher's world registry names): the same,
  with a JSON body (world name, version, uptime, connections, players online, the world data's
  content hash and corrections digest, the era and the month the world plays and the systems it
  has, the dats' iterations and whether the server patches them, and the client versions it
  admits).

It has **no authentication**. Bind it to `127.0.0.1` (or a private network) and do not open its port
in the firewall.

With `publish_portals = true` (off by default), Dereth clients are sent the world's portals and places
as they play, for their maps and for plugins that plan routes; that needs no status endpoint. It shows
every portal, those meant to be found too. The endpoint then also answers `GET /portals` with the world's
placed portals, their destinations and level limits, as a tab-separated table that clients use to
route through portals, and `GET /places` with its lifestones, portals, vendors and people, which
clients draw on their maps; `/status` names both (`portals`, `places`). The formats are in
`empyrean/README.md`, "The portal table" and "The places".

With the WebSocket endpoint on, `/status` also reports `websocket_url`, the URL browser clients
connect to (`null` when the endpoint is off). A web page on an origin in
`server.websocket.allowed_origins` may read `/status` too, so it can find that URL; no other page can.

**The status ping**, unlike the endpoint, is on by default and needs no address of its own: a
launcher asks on the game port itself, in two small datagrams, whether the world is open, how
many are on, its era, month and systems, the server software and the world's name. The first step is
answered with a short-lived token only, never more bytes than it was sent, and the second must
carry that token from the same address, so the server cannot be used to flood a third party. Each
address may ask a few times a minute (`[status] hellos_per_minute`, `asks_per_minute`, 4 each by
default) and the server sends at most `replies_per_second` replies (50); the excess is dropped and
counted in the log once a minute. `[status] udp_ping = false` turns it off, and the server then
ignores it as ACE does. The datagrams are described in `docs/networking/06-status-ping.md`.

### 4.7 WebSocket: browser clients

A browser cannot send UDP. With `[server.websocket]` enabled, the server also accepts each game
datagram as one WebSocket message, so the web client connects to it directly. Nothing else changes:
the same packets, the same sessions and the same world. The frame is described in
`docs/networking/05-websocket-frame.md`. It is off by default, and a server without it behaves
exactly as before.

**The connection must be encrypted.** The game protocol is not: its key stream only keys the
checksums, and the login carries the account's password. A browser on an `https://` page also
cannot open a plain `ws://` connection to another machine. So:

- **`wss://` served by the server itself:** set `tls_certificate` and `tls_private_key` to PEM
  files (a certificate chain and its key, from any certificate authority). The server does not
  obtain certificates itself.
- **Behind a reverse proxy that terminates TLS** (nginx, Caddy, Cloudflare): the endpoint speaks
  plain `ws://` to the proxy. Keep it on loopback, or set `behind_tls_proxy = true` when the proxy
  is on another machine and only the proxy can reach the endpoint.
- **Plain `ws://` on any other address is refused:** the server stops at start-up and says why.

The settings:

| Key | Default | What it does |
|---|---|---|
| `enabled` | `false` | Listen for WebSocket connections. |
| `listen` | `"0.0.0.0:9443"` | The address and port. |
| `tls_certificate`, `tls_private_key` | empty | PEM files for `wss://`. |
| `behind_tls_proxy` | `false` | A proxy in front terminates TLS. |
| `trusted_proxies` | `[]` | Proxies whose `X-Forwarded-For` names the client. |
| `allowed_origins` | `[]` | The web pages allowed to connect, by origin; empty refuses every page. |
| `maximum_connections_per_ip_address` | `4` | Connections open at once from one client; `-1` is unlimited. |
| `idle_timeout` | `60` | Seconds without a message before a connection is closed. |
| `public_url` | empty | The URL reported on `/status`; empty derives it from `listen`. |

When a connection closes, however it closes, the log-off the client handed over in advance is
delivered for it, so a player who closes the tab leaves the world at once. The per-address session
limit of `[server.network]` applies to WebSocket players as to UDP ones.

#### Serving `wss://` directly

```toml
[server.websocket]
enabled = true
listen = "0.0.0.0:9443"
tls_certificate = "/etc/empyrean/fullchain.pem"
tls_private_key = "/etc/empyrean/privkey.pem"
allowed_origins = ["https://play.example.org"]
```

Players' pages connect to `wss://play.example.org:9443/`. Open TCP 9443 in the firewall.

#### Behind nginx

This is the recommended setup when nginx (or another web server) already serves your site with a
certificate. nginx terminates TLS and forwards the WebSocket to the endpoint on loopback:

```toml
[server.websocket]
enabled = true
listen = "127.0.0.1:9180"
trusted_proxies = ["127.0.0.1"]
allowed_origins = ["https://play.example.org"]
public_url = "wss://play.example.org/ws"
```

```nginx
map $http_upgrade $connection_upgrade {
    default upgrade;
    ''      close;
}

server {
    listen 443 ssl;
    server_name play.example.org;
    ssl_certificate     /etc/letsencrypt/live/play.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/play.example.org/privkey.pem;

    location /ws {
        proxy_pass http://127.0.0.1:9180;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $connection_upgrade;
        proxy_set_header Host $host;
        # The client's address, for the per-address limits and the log. The server believes it
        # only from trusted_proxies, and takes the last address, the one nginx added.
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        # Longer than idle_timeout, so the server, not nginx, decides when a quiet connection ends.
        proxy_read_timeout 120s;
        proxy_send_timeout 120s;
        proxy_buffering off;
    }
}
```

Keep the proxy's read timeout longer than `idle_timeout`. Without `X-Forwarded-For` (or without
`trusted_proxies`) every player appears to come from nginx's address, and the per-address limits
count them all as one.

**The world's update in the browser.** When the world serves its data patch as a stream
(`[dat_overlay] bulk`, on by default), the endpoint serves it to the web client too, on a second
connection at the game's URL with `/patch` after its path (`wss://play.example.org/ws/patch`
above). The `location` above already passes it; a proxy that passes only one exact path must pass
that one as well. There is nothing else to open or set: these connections count against
`bulk_streams`, and a client that cannot open one is patched the slower way.

If nginx runs on another machine, listen on a private address, set `behind_tls_proxy = true` and
`trusted_proxies` to nginx's address, and let only nginx reach the port.

#### Behind Cloudflare

Cloudflare proxies WebSocket connections on every plan:
- Give the web client's host a **proxied** DNS record.
- Set SSL/TLS to **Full (strict)**, so the hop from Cloudflare to your server is encrypted and its
  certificate checked as well. The server, or the nginx in front of it, needs a certificate
  Cloudflare trusts: a Cloudflare Origin CA certificate, or one from a public authority.

Things to know:
- **Idle timeout.** Cloudflare closes a WebSocket that has been idle for about **100 seconds**.
  Keep `idle_timeout` below that; the default of 60 is. A playing client is never that quiet.
- **UDP is not proxied.** Cloudflare carries HTTP and WebSocket only, never the game's UDP. Players
  on the desktop client need a separate, **unproxied** DNS record (or the server's address) for UDP
  `port` and `port + 1`.
- **Client addresses.** The server trusts `X-Forwarded-For` only from the addresses in
  `trusted_proxies`, and Cloudflare connects from many. Put nginx in front and restore the
  visitor's address there (`real_ip_header CF-Connecting-IP;` with Cloudflare's ranges in
  `set_real_ip_from`). nginx then passes it on as above.

#### Finding the endpoint

A launcher or the web client finds the URL at `GET /status` (`websocket_url`). Without a status
endpoint, the URL is `wss://<host>:<port>/`, or wherever the proxy serves it (`public_url`).

With the Dereth Network on (`[federation]`), the world tells its hub the URL too, and the hub's
list names it while the world is linked, so the web client reaches the world directly without the
player adding it. Set `[server] status_public_url` to where players reach `/status` from outside
(`https://play.example.org/status`) and the hub lists that as well. The hub takes only a `wss://`
URL (an `https://` one for the status), or a plain one to `127.0.0.1` for a world and its players
on one machine.

---

## 5. Connect a client

Players need their own Asheron's Call client with the same dat files. Point the client at the
server's address and its **first** port (`port`, 9000 by default).

The retail client (`acclient.exe`) and the Dereth client take the account, the password and the
server on the command line:

```
acclient.exe -a <account> -v <password> -h <server address>:9000
```

Launchers made for ACE servers work the same way: add a server with the host and port.

- On the same machine, the address is `127.0.0.1`.
- On a home network, use the server's LAN address.
- Over the internet, use your public address or a DNS name, and forward UDP `port` and `port + 1`
  on your router to the server, and TCP `port` for a world with a data overlay
  ([3.5](#35-firewall)).

The first login with a new name creates the account (when auto-creation is on), as in
[4.2](#42-accounts-and-your-admin-account).

The web client (in a browser) connects to the server's WebSocket URL instead, when the server has
the endpoint on ([4.7](#47-websocket-browser-clients)). It reaches a server without the endpoint
(ACE, GDLE, or Empyrean with it off) through `dereth-web-relay`, which the player runs on their own
machine.

---

## 6. Keeping up to date

### 6.1 A new ACE-World release

ACE-World publishes new releases from time to time. Build a new pack beside the old one, compare,
and swap:

1. Fetch the new release: `empyrean-import fetch --latest` (section 2.1) prints its tag and where
   the dump is.
2. Build the new release alone, and with your content if you have any:
   ```
   empyrean-import --sql ACE-World-Database-v0.9.<new>.sql --out ace-new.pack
   empyrean-import --sql ACE-World-Database-v0.9.<new>.sql --patches my-content/sql --out world-new.pack
   ```
   Check that `unknown_tables` and `unread_columns` in the report are empty.
3. See what upstream changed, and which of those changes meet your own content or the server's
   corrections (`ace-old.pack` is the previous release built alone):
   ```
   empyrean-import --check ace-old.pack ace-new.pack --fields --overlap my-content/sql --sql ACE-World-Database-v0.9.<new>.sql --report upstream-diff.json
   ```
   For each overlap, decide whether your file still wins or should take upstream's fix.
4. Check the corrections against the new pack:
   ```
   empyrean-import --corrections world-new.pack
   ```
5. Stop the server, back up (6.3), point `world_pack_path` at `world-new.pack` (or rename it to
   `world.pack`), and start. Keep the old pack until you are happy with the new one.

Without your own content, steps 2 and 3 reduce to building `world-new.pack` and, if you like,
`empyrean-import --check world.pack world-new.pack` to see what changed.

Existing characters keep their items unless a layer names a migration. Check a layered pack
against a backup of the shard with `empyrean-import world cutover --pack world-new.pack --shard
shard-backup.db` before switching. It lists owned houses that the new pack doesn't have: keep them in
your content, or have their owners abandon them first.

#### Comparing a run of patches

To test the packs from the base through a particular patch, give the build a new
folder. Without `--layer` it includes the entire lineage.

```text
empyrean-import world build --world world.toml --each months --layer 2000-01-dark-thaw
```

Open `months/base/world.pack` or `months/<layer>/world.pack` for any included patch.
This includes drafts and months with no changed rows. A month can have its own
character migrations even when the world looks the same. The checks and optional
data files are the same as for a single pack. A failed build leaves the folder
absent. For a running shard, prepare the matching client files and check a backup
before changing packs.

#### Preparing a restored month

`empyrean-import world host` does all of this for you, from a copy of the empyrean-world repository:
see [MONTHS.md](MONTHS.md). By hand:

For a layer with a `restore.toml`, build the world and client files together in a **new**
folder. Use a stable world key for the whole run on one base pair. For example, to start
with the base layer and then move to the next patch, run each build when you need it.

```text
empyrean-import world build --world world.toml --layer base --stage launch --world-key winter --dats <base-folder> --captures <captures>
empyrean-import world build --world world.toml --layer 1999-12-sudden-season --stage december --world-key winter --dats <base-folder> --captures <captures> --previous launch/overlay --shard <shard-backup.db>
```

Each folder holds `world.pack` and the `overlay` the build checked it against.
`--previous` points to the overlay the server actually served, even if you skipped a patch.
Keep using it when the new layer names both base files and has no `restore.toml`.
The new overlay sends the originals back to returning players and removes earlier additions.
The optional `--shard` checks a backup for saved placements the new pack would renumber.
If either check fails, the build leaves the destination absent. The command does not change
the running server, its configuration or the shard.

Stop the server and back up the databases before switching. Point `server.world_pack_path`
and `dat_overlay.path` at the two outputs together. Keep the previous folder and matching
backup. Starting on an older pack does not undo item migrations. A change of base pair
needs a new key and an initial build. Keep the files local.

#### Updating only the restored client files

Keep the world's key and the last overlay the server actually served. Clients remember which
revisions of each data file they have for that key. Building two months independently gives
both the same first revision over the base, so a returning client can miss the second month.

```text
empyrean-import restore --recipe <next-month/restore.toml> --dats <base-folder> --captures <captures> --world-key <same-key> --previous <served-overlay> --out <new-overlay>
```

The first month omits `--previous`. For each update, use a new output folder. The command
checks the key and base files, keeps unchanged records in their previous revisions, and
assigns new revisions to changes and deletions. It also works when returning to a previous
month. Use that month's recipe with the currently served overlay as `--previous`.

Use the corresponding pack for that layer and follow the same backup and switch procedure.

### 6.2 A new server release

Stop the server, back up (6.3), replace `empyrean-server` and `empyrean-import`, and start.
Database schema changes are applied automatically: each time the server opens `shard.db` and
`auth.db`, it applies any migrations the files have not had yet, all of a file's in one transaction.
There is no separate upgrade step.

- **Automatic backups.** Before it migrates a file, the server copies it beside itself with
  SQLite's online backup, as `shard.db.backup-shard-v<from>-v<to>-<UTC timestamp>` (and
  `auth.db.backup-auth-v…`). The copy needs as much free disk as the file is large; the log says
  how much before it starts. If it fails (a full disk, no write permission), nothing is migrated
  and the server stops with the reason. Until it is whole its name ends in `.partial`, and one a
  crash cut short is removed before the next copy starts. Only the newest three backups of each file are
  kept, and the daily ones (6.3) are not counted among them. Nothing is copied when there is nothing to migrate.
- **Going back.** An older server refuses a database a newer release has upgraded, naming both
  schema versions and the newest backup it can read. To go back, run the newer release again, or stop the
  server and copy the backup over `shard.db` (or `auth.db`), deleting its `-wal` and `-shm` files.
  Play since the upgrade is lost.
- **The world pack.** A release that changes the pack's format refuses the old `world.pack` and
  prints the exact command that rebuilds it (from the dump `empyrean-import fetch` cached, when it
  is there). Add the `--patches` and `--json` inputs you built the old pack with. The importer
  keeps the pack it replaces as `world.pack.backup-<UTC timestamp>` (the newest three).
- **The configuration.** A key `empyrean.toml` has that the server does not know is a warning
  naming it, not an error. A key a release renames keeps working under its old name, with a
  warning, for that release; rename it before the next.

Read the release notes for anything that needs a new pack (a new release is usually tested
against a particular ACE-World release).

After replacing the binaries, run `empyrean-import --corrections world.pack` again: the
corrections are part of the server binary and can change between releases.

Every release says what upgrading to it involves in its `release.json`: the database migrations,
whether `world.pack` must be rebuilt, configuration keys renamed, removed or newly required, and
the oldest version that can upgrade straight to it. A patch release (`0.1.0` to `0.1.1`) never
changes any of these. `empyrean-server update --check` reads them for you (6.4), and the server
can install releases by itself.

### 6.3 Backups

Everything that changes as people play is in `shard.db` and `auth.db`. `world.pack` can be rebuilt
from its inputs; keep the dump and your content files so you can.

**The server backs both up once a day** while it runs, without holding up the world. The copies are
beside the files, as `shard.db.backup-daily-<UTC timestamp>` and `auth.db.backup-daily-<UTC timestamp>`:

```toml
[database]
daily_backup = true    # false turns it off
backup_time = "4:00"   # by this computer's clock
backups_kept = 7       # the oldest is removed once a new one is made
```

- A server that wasn't running at that time makes the day's backup a minute after it starts.
- Each copy is checked before it gets its name. The log says how large it is and how much room all
  of them take.
- When the disk has too little room, the log says so and that day has no backup. 256 MiB more than
  the copy needs must be free.
- `backup-world` on the console makes one now. It counts as one of the seven.
- They are on the same disk as the world. Copy them to another computer now and then.

**To restore one,** stop the server, then:

```
empyrean-server backup --list
empyrean-server backup --restore daily-20270101T120000Z
```

Characters and accounts go back to how they were then. The ones it replaces are kept as a backup too,
named `before-restore-<UTC timestamp>`, which can be restored the same way. The newest three of those
are kept. Use `--config` when `empyrean.toml` is in another folder. In the Dereth launcher, both are
on the world's page, under Backups.

**Your own copies.** With the server stopped, copy `shard.db` and `auth.db`, with any `-wal` and `-shm`
files beside them. While it runs, copy a daily backup, or use SQLite's online backup:

```
sqlite3 shard.db ".backup 'shard-backup.db'"
sqlite3 auth.db  ".backup 'auth-backup.db'"
```

**Reading `shard.db` with another program:**

- While the server runs, what it saved last is in `shard.db-wal`. A copy of `shard.db` without that
  file misses it. A backup has everything in one file.
- Names are stored with a sort order of the server's own, which other programs don't know: they
  stop with `no such collation sequence`. Add `COLLATE NOCASE` where you compare or sort names:
  `SELECT id, name FROM character WHERE name = 'asheron' COLLATE NOCASE;`

Take a backup before every upgrade of the server or the world pack.

### 6.4 Automatic updates

The server can keep itself up to date, within limits you set, and undo an update that does not
come up. It is off until you turn it on:

```toml
[server]
update = "patch"          # "off" (the default), "patch" or "minor"
update_check_hours = 6    # how often it looks
update_warning_seconds = 300   # the in-game countdown before it restarts
```

| `update` | What it installs by itself |
|---|---|
| `"off"` | Nothing. |
| `"patch"` | Patch releases of the version it runs (`0.1.0` to `0.1.3`). These change nothing but the binaries: no migration, no new pack, no configuration change. |
| `"minor"` | Also minor releases of the same major version (`0.1.3` to `0.2.0`), with their database migrations and world-pack rebuilds. |

Never installed by itself, only reported in the log: a major release, a pre-release, a release
that needs a configuration key you must set, a release that needs `world.pack` rebuilt when
`server.world_base_sql` does not name the dump it was built from (with `server.world_base_patches`
for your patches), a release that cannot be upgraded to straight from the version you run (the
intermediate one is installed first, on a later check), and a release that already failed here.

**What happens.** A minute after start-up, and then every `update_check_hours`, the server asks
GitHub for the releases of the repository it was built from (the address `--version` prints),
or of the one `update_source` names: another GitHub repository (`https://github.com/<owner>/<name>`),
or a mirror that serves GitHub's releases API for one (`https://<host>/repos/<owner>/<name>`).
When one qualifies, with the world still running, it:

1. downloads this platform's archive, `release.json` and `SHA256SUMS`, and refuses the release if
   a SHA-256 does not match. That is the only check of where the files came from: releases are
   not signed, so the log says the release was checked by SHA-256 only;
2. unpacks it into `.empyrean-update/` beside the server, runs the new `empyrean-server` once to
   confirm it runs on this machine and is what the release declares, and, for a release that needs
   one, builds the new `world.pack` with the new importer;
3. starts ACE's shutdown countdown (`update_warning_seconds`), which players see as the usual
   shutdown broadcasts (also written to the log). `@cancelshutdown` cancels the update too; the
   next check tries again;
4. when the countdown ends and everything is saved: backs up `shard.db` and `auth.db`
   (`shard.db.backup-update-v<old>-v<new>-<UTC timestamp>`, the newest three kept), moves each
   replaced file aside as `<name>.previous-v<old>`, puts the new files (and the new pack) in
   place, and starts the new server for a health check: it must open and migrate the databases,
   load the world, open its listeners and report itself ready;
5. passes: the new server starts for real. Fails: the old files, the old pack and the backed-up
   databases are put back, the failure is logged and recorded in `.empyrean-update/state.json`
   (so that release is not tried again automatically), and the old server starts again.

A server stopped with Ctrl-C or a signal while an update waits installs nothing.

**The folder must be writable** by the account the server runs as: the updater renames and
writes the binaries beside `empyrean-server`, and writes `.empyrean-update/`.

**Running as a service.** The server restarts itself into the new release; nothing needs to be
configured for it:

- **Linux and macOS (systemd, launchd, or by hand):** the server process replaces itself with the
  new binary (`exec`), keeping its process ID, so systemd sees the same main process keep running
  and `journalctl -u empyrean` shows the whole update. The unit in 4.5 works as it is.
- **Windows (a service wrapper, or a terminal):** Windows cannot replace a running process, so the
  old process starts the new server as its child, in the same console, and waits for it; the
  wrapper still sees its process running. Later updates go through the same waiting process,
  which starts each new release in turn, so the service never runs more than the waiting process
  and the server. Stopping the service stops the new server as usual (the
  Ctrl-C reaches it through the shared console; a wrapper that ends the process tree ends both).
  The waiting process holds no files, ports or databases, and is gone the next time the service is
  restarted. Console input reaches the new server: a terminal is read by the new server itself,
  and input from a pipe or a file is passed on to it by the waiting process.

**By hand**, with any `update` setting:

```
empyrean-server update --check [--config empyrean.toml] [--policy patch|minor]
empyrean-server update --apply [--config empyrean.toml] [--policy patch|minor]
```

`--check` lists every newer release, says why each would or would not be installed, and what
installing the chosen one involves (migrations, pack rebuild, configuration changes). `--apply`
does steps 1 to 5 on a **stopped** server (it refuses while the server's game port is in use) and
leaves the server stopped, so you or the service manager start it. Without `--policy`, the
policy is `update`, or `minor` when `update` is `"off"`. Majors and pre-releases are installed by
hand as in 6.2.

---

## 7. Migrating from ACE

`empyrean-import ace` moves an ACE server to Empyrean: its accounts with their passwords, its
characters, items, houses and allegiances, its world with your changes, and its settings. It reads
dumps of ACE's three databases and makes a new folder to start the server from. ACE and its databases
stay as they are, so you can go back to ACE, or try the move as often as you like.

### 7.1 Dump ACE's databases

Stop ACE first (`shutdown` in its console), so that everything its players did is saved. Then, with
the `mysqldump` of your MySQL or the `mariadb-dump` of your MariaDB:

```
mysqldump -u root -p --single-transaction --result-file=ace_auth.sql ace_auth
mysqldump -u root -p --single-transaction --result-file=ace_shard.sql ace_shard
mysqldump -u root -p --single-transaction --result-file=ace_world.sql ace_world
```

Use `--result-file`, not `>`: PowerShell's `>` damages the file. The dumps hold your players'
password hashes and addresses, so keep them to yourself.

Where MySQL's or MariaDB's own programs are on this computer, the command can make the dumps itself:
give it only `--config`, and it reads the databases your `Config.js` names. In the commands below,
leave out `--auth`, `--shard` and `--world` then.

If you haven't updated ACE for a while, do that first. The newest ACE repairs some of the players'
items when it starts, and Empyrean doesn't:

1. Back up the three databases.
2. Unpack the newest ACE into a new folder, and copy your `Config.js` there.
3. In that `Config.js`, under `Offline`, set `AutoApplyDatabaseUpdates` to `true` and
   `AutoUpdateWorldDatabase` to `false`. With `true`, ACE puts its newest world in place of yours, and
   your own changes to it are gone.
4. Start that ACE, wait until it says `World is now open`, and stop it with `shutdown`.
5. Dump the databases, and use this folder's `Config.js` in the commands below.

`empyrean-import ace` says so when it finds databases that an older ACE left.

### 7.2 Look first

```
empyrean-import ace --auth ace_auth.sql --shard ace_shard.sql --world ace_world.sql --config Config.js --check --report report.txt
```

This makes nothing. It says:

- how many accounts, characters, items, houses and allegiances would move;
- which ACE-World release the world is, and how many changes you made to it (the report file lists
  each). It compares with the release as it was published, and downloads that when it isn't here;
  `--offline` leaves the count out;
- the settings you changed. The others follow Empyrean's defaults, and the report names those whose
  default is another here;
- what stays behind: mods, and tables and columns that aren't ACE's;
- **what needs your yes**: whatever somebody would lose, and each name that has to change. Empyrean
  takes some names for the same that MySQL holds apart, such as `Strasse` and `Straße`. The older
  character keeps the name and the younger one gets `II` after it; the younger account logs in with
  `-2` after its name.

Without `--config` the settings in `Config.js`, such as the world's name and port, don't move, and
mods aren't looked for.

### 7.3 Move

The same command with `--out` and a new folder in place of `--check`:

```
empyrean-import ace --auth ace_auth.sql --shard ace_shard.sql --world ace_world.sql --config Config.js --out my-server
```

When something needs your yes, it stops and makes nothing. Add `--yes` to go on. The folder then has:

| File | What |
|---|---|
| `empyrean.toml` | the settings of `Config.js` |
| `world.pack` | your world |
| `auth.db`, `shard.db` | the accounts and the characters |
| `world.sql` | the world's dump, which in-game content editing and later releases build on |
| `moved-from-ace.txt` | the report, with every name that changed |

Check `dat_files_directory` in `empyrean.toml`, then start the server:

```
empyrean-server --config my-server/empyrean.toml
```

`--name`, `--listen <address>[:<port>]` and `--dats <folder>` set the world's name, where it listens
and the data files' folder in place of what `Config.js` says. On another computer than ACE's, give
`--dats`: the server doesn't start without the game's data files. `--json` and `--progress` are for a
program that runs the command.

Tell the players whose names changed. And leave ACE off: what is done there after the dumps doesn't
come along, and a second move makes another folder.

Empyrean has no settings for mods, threading, the MySQL connections or ACE's own updates. The top of
the new `empyrean.toml` lists those your `Config.js` had. To convert only a `Config.js`, without
moving a server:

```
empyrean-server --write-config --from Config.js --out empyrean.toml
```

Content you kept as SQL or JSON files outside ACE's database, and want in a world built from a
release instead, goes in with `--patches` and `--json` (section 2). In-game content editing
(`@import-sql`, `@createinst`, `@nudge` and the rest) works in a moved server as it did in ACE: the
edits go to `overlay.sqlite` beside the pack. To bake them into a new pack:

```
empyrean-import --sql my-server/world.sql --overlay my-server/overlay.sqlite --out new-world.pack
```

### 7.4 What behaves differently from ACE

What an ACE shard notices when it moves over:

- **Commands.** `@emphelp`, `@empcommands` and `@empversion` are the help, command-list and version
  commands; ACE's `@acehelp`, `@acecommands` and `@aceversion` keep working. `@reportbug` (when
  `reportbug_enabled` is on) shows the project's issue tracker and sends nothing about the player.
- **Console.** The prompt is `empyrean>> ` (ACE's was `ACE >> `): a script that waits for ACE's
  prompt must change. `ACE_NONINTERACTIVE_CONSOLE` is not read: set `interactive_console = false`.
  A console command's reply goes to standard output whatever the log level (ACE logged it at Info).
- **No environment variables and no container special case.** `DOTNET_RUNNING_IN_CONTAINER` is not
  read and `content_folder` is no longer forced to `/ace/Content`: set it and the paths as on any
  install.
- **Paths** resolve against the folder `empyrean.toml` is in, not the working directory (3.3).
- **Server properties.** The shard stores only the properties you changed (`/modifybool` and the
  rest); every other one follows the server's own default, and `/resetproperty <name>` puts a changed
  one back to it. `/showprops` lists them all.
- **Stored text.** The first time the server opens a shard it points the DAT-warning messages
  (`dat_older_warning_msg`, `dat_newer_warning_msg`) at https://dereth.network and rewords two
  property descriptions, but only where the shard still holds ACE's own text.
- **IOUs** issued by ACE (signed `ACEmulator`) are still redeemed; new ones are signed `Empyrean`.
- **The source offer.** The login welcome and `@source` tell players where the server's source is.
  The AGPL asks whoever runs a *modified* version for network users to offer them the modified
  source: publish your changes and set `[server] source_url` to where they are. An unmodified
  release needs no setting.
- **Not ported:** mods, the threading options, and the automatic world-database and server updates.
  Anything else unported that the server reaches is logged once as `not ported: ACE: <name>`.
- **Deliberate differences** in game behaviour are listed, with their reasons, in
  `DIVERGENCES.md`.

---

## 8. Troubleshooting

Set `log_level = "info"` first: the start-up lines then show which configuration file was read and
where every path resolved.

| Message or symptom | Cause and fix |
| --- | --- |
| `DatManager initialization failed: <folder>: ...` | The dat files could not be opened in `<folder>`. Set `dat_files_directory` to the folder that holds all four (`client_portal.dat`, `client_cell_1.dat`, `client_highres.dat`, `client_local_English.dat`). An empty value means beside `empyrean.toml`, then beside the server. |
| `No usable world database at <path>` | There is no `world.pack` there, or it is damaged or from an incompatible build. Build it with `empyrean-import fetch --pack` (section 2), put it beside `empyrean.toml` or the server, or set `world_pack_path`. |
| `<path> is ACE's Config.js, which Empyrean does not read` | A `Config.js` was found and no `empyrean.toml`. Convert it (section 7.3). |
| `Configuration file <path> does not exist.` | `--config` names a missing file. |
| `empyrean-import fetch: ... could not reach ...` | No connection to GitHub (or a proxy in `HTTPS_PROXY` that does not answer). Try again, or download the release by hand (section 2.1). |
| `empyrean-import fetch: ... does not match ...` | The download's SHA-256 is not the expected one; nothing was cached. Try again; if it persists, the release asset changed, so report it. |
| `Configuration: unknown key ...` or `... is not read` | A misspelt key, or an ACE setting Empyrean does not have. The server ignores it and starts. |
| `Unable to open the database: ...` | `shard.db` or `auth.db` cannot be created or opened: check the folder exists and is writable by the server's user, and that no other server is using the same files. |
| `Unable to bind the listeners: ...` | The UDP port or `port + 1` is in use (another server running?) or `host` is not an address of this machine. |
| `Authentication Database does not contain any admin accounts...` | A warning, not an error: the next account created becomes Admin (section 4.2). |
| The server starts, but clients cannot connect | Check both UDP ports in the firewall and on the router, and that the client points at `port`, not `port + 1`. |
| `World database: corrections ... stale` | The pack is from a different ACE-World release than the server was tested with; the server runs. See 2.3. |
| `command prompt disabled - console input stream was closed` | The console is on but there is no terminal (a service, or input redirected). Harmless; set `interactive_console = false` to leave the console off. |

Logs go to standard error: the terminal, the file you redirect it to, or your service manager's
journal.


## Serving a converted world

A converted world is a data overlay built from your own installs: `dereth-art newdereth-world`
builds New Dereth's land, Asheron's Call 2's landmass in Asheron's Call's formats
([tools/art/AC2-WORLD.md](../tools/art/AC2-WORLD.md) says how). Serve it by naming its folder:

```toml
[dat_overlay]
path = "ac2-world/overlay"
patching = true
```

The server reads the world's own rules from the folder's `world.toml` and its places from the
portal overlay, and streams the overlay to each Dereth client the first time it joins. Open the TCP
port for that stream ([3.5](#35-firewall)). The overlay holds the game's files' content, so never
share or publish it.

A world of source format 2 names its land by format and recipe, and its overlay's world by the
land's number. A player whose launcher built that same land joins over it and is sent only the
world's own records, even with patching off; one on another land is sent the land with
`patching = true`, and is refused, told which side is behind, with it off
([docs/formats/52-converted-land.md](../docs/formats/52-converted-land.md)).

A world served from its `world.pack` over a land needs no publish for what the pack says of the
world's own data: the server makes it at start and lays it over the land in `served-overlay`, beside
the configuration file, and sends it to players with the rest. That is the game's tables as the
world's own table rows change them (its skills, its experience table, its spells, its creature
types' names, its contracts, so its quests show in the Journal, and its character creation), the
character-creation list of the world's starting towns, and the AC1 dungeons the world places
things in.

A world's author checks it on its land with the folder `lyceum publish` writes:

```text
empyrean-import world check --world world.toml --dats <AC1 install> --land <published>/overlay
```

Besides the world's own checks, it finds each record the world names that the land lacks, and tries
every portal's destination as the server puts a player there: one inside something, under the
ground, in no room or in the air is said with the nearest place a person stands.

With `--report <file>` it also writes every destination it tried into the file as JSON, those where
a person stands too: each with its verdict (stood, slid, lifted, in the air, refused, buried or no
room), the nearest place a person stands when it isn't one, and every row that sends a player there,
with the patch, pack, file and line it is written in.

## A world's own rules

A world built from a world repository (`empyrean-import world build`) may carry rules of its own
in its `world.pack`: the level cap, where new characters start, the heritages and skills they may
take, loot and starter gear, any of the era's systems and formula settings, and defaults for the
server's properties. The server starts from the era's rules (`[era] profile`), lays the world's
over them, then your `[era]` keys over those: yours win. The log says when a pack carries rules.

`weapon_defense_bonuses = false` in a world's `rules.toml` is for a world before April 2004: its
random weapons have no missile or magic defense bonus, and its casters no melee defense.

`starter_components = 5` is for a world with Launch's starter gear from October 2001 on: a new
character with a magic skill gets five of each component its first spells need, not one.

`loot_amounts = "infiltration"` keeps February 2005's amounts of loot with other `loot_rules`: how
many items creatures and chests give, how many pyreals, and what armor is worth. Without it a
world has the amounts of its `loot_rules`. Coalesced mana and aetheria drop as often either way.
A world with `loot_rules = "ac1999"` has its own generator's amounts, whatever this says.

`loot_heritage = "requirement"` is for a world before April 2010: some of its magic loot can be used
by a character of one heritage only, and asks for less Arcane Lore. With `"exceptional"`, for a
world from then on, the same loot asks for no heritage. Either way the world's `loot_heritage` rows
say how much of its loot, as below. Without the rule no loot is rolled for it.

## A world's own loot pools

A world built from a world repository may also carry loot of its own. A creature's or chest's
treasure type says how many items drop, how likely each group is (items, magic items, mundane
items), the tier, and, for each group, a numbered mix of the kinds of item it draws from. Each kind
is then drawn from a pool: the classes it can be at that tier. The server's own mixes and pools are
ACE's, by AC1 class number. A world replaces any of them with rows:

```toml
# loot_pool/3-weapon.toml: the weapons a tier 3 treasure type drops
[[loot_pool]]
kind = "Weapon"
tier = 3
[[loot_pool.entry]]
class = 1000123
weapon_type = "Sword"
weight = 3
[[loot_pool.entry]]
class = 1000124
weapon_type = "Bow"
heritage = "Sho"

# loot_mix/2601-magicitem.toml: what a treasure type naming 2601 for its magic items draws
[[loot_mix]]
group = "MagicItem"
selection = 2601
[[loot_mix.entry]]
kind = "Weapon"
weight = 2
[[loot_mix.entry]]
kind = "Jewelry"
```

- **A pool** is a kind (ACE's names: `Weapon`, `Armor`, `Clothing`, `Jewelry`, `Gem`, `ArtObject`,
  `Caster`, `ManaStone`, `Consumable`, `HealKit`, `Lockpick`, `SpellComponent`, `Cloak`,
  `PetDevice`, ...) at a tier from 1 to 8, and its classes, each with a weight (1 when left out).
  A weapon names its `weapon_type` (`Sword`, `TwoHandedSpear`, `Bow`, `Caster`, ...) and armor its
  `armor_type` (`Chainmail`, `Covenant`, ...): it is made with that type's mutations, as ACE makes
  its own. An entry with a `heritage` (Aluvian, Gharundim, Sho or Viamontian) drops only when the
  item's heritage, rolled from the treasure type's heritage chances, is that one, unless the pool
  has nothing for that heritage.
- **A mix** is a group (`Item`, `MagicItem` or `MundaneItem`) and the number a treasure type names
  for it in that group's column, with its kinds and their weights. A kind may have a `tier`: its
  items are then drawn from that tier's pool, and a weapon made by that tier's column of its
  mutation scripts, in place of the treasure type's tier. A chest and a creature of one tier can
  so drop different weapons.
- What a world leaves out stays ACE's: a world with neither drops exactly as before. Scrolls are
  made from their spells, so they have no pool.

A weapon's entry may also name a `script`, the mutation script its damage, wields and bonuses come
from. The scripts are those of the weapons before the skills of 2012, by kind: `axe`, `dagger`,
`dagger_ms`, `mace`, `spear`, `staff`, `sword`, `sword_ms`, `unarmed`, `bow`, `bow_short`,
`crossbow`, `crossbow_light`, `atlatl`, `atlatl_regular`, and `caster`, which a `Caster` pool's
entries may name too (`_ms` is a weapon that strikes twice). Without one a weapon takes the
end-of-retail script of its skill:

```toml
[[loot_pool.entry]]
class = 350
weapon_type = "Sword"
script = "sword"
```

`empyrean-world-db loot-rows <empty folder>` writes ACE's own pools, mixes, spell selections and
cantrips as these rows, for a world to start from and edit; with `--rules infiltration`, February
2005's.

A world's loot may also be enchanted with spells of its own:

```toml
# loot_spells/6.toml: the enchantments of an item whose spell selection code is 6
[[loot_spells]]
code = 6
[[loot_spells.entry]]
levels = [1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007]
weight = 2

# loot_cantrips/melee.toml: the cantrips a melee weapon draws
[[loot_cantrips]]
kind = "Melee"
[[loot_cantrips.entry]]
levels = [2000, 2001, 2002, 2003]
```

- **A spell selection** replaces ACE's for its code: each family is a spell at each of its eight
  levels, and the level an item gets is rolled as ACE rolls one.
- **Cantrips** replace ACE's for one kind of item (`Armor`, which is armor, clothing and jewelry
  with an armor level; `Melee`, `Missile`, `Caster` or `Jewelry`): each family is a cantrip at its
  four levels.
- A pool's entry may give `spell_code = <n>`: what drops from it takes that spell selection code in
  place of the one ACE works out from the item.

In a world whose rules ask for it (`loot_heritage`, above), magic loot may be for one heritage:

```toml
# loot_heritage/weapon.toml: a third of the magic weapons
[[loot_heritage]]
kind = "Weapon"
chance = 33
[[loot_heritage.draw]]
heritage = "Aluvian"
[[loot_heritage.draw]]
heritage = "Sho"
weight = 2
```

- **A row** is a kind of item, one of `Weapon`, `Caster` (every weapon that casts), `Armor`,
  `Clothing`, `Jewelry` (crowns too) and `ArtObject`, with the chance out of a hundred. A kind
  without a row is never for a heritage, nor is a gem.
- **Whose** it is: the heritage it was drawn for, when its pool's entry names one or ACE's table is
  one heritage's, as a yumi's or an Amuli coat's. Anything else is one of the `draw`s', by weight
  (1 when left out).
- Such an item asks for a quarter of its spellcraft less Arcane Lore. ACE's formula is otherwise
  unchanged.
- With `loot_rules = "ac1999"` and no `loot_heritage` rule, a quarter of all magic loot but gems is
  for a heritage, as that generator has it.

Loot is made with mutation scripts (a weapon's damage, an armor's level, a caster's mana, ...), in
ACE's script language. A world may hold its own, by the name loot asks for, read in place of ACE's
of that name:

```toml
# loot_mutation/casters.caster.txt.toml
[[loot_mutation]]
script = "Casters.caster.txt"
text = """
Caster Mutation #1:
Tier chances: 1, 0, 0, 0, 0, 0, 0, 0
    - Chance: 100%:
        ManaConversionMod = 0.02
"""
```

`empyrean-import world check` refuses a pool naming a class the world has no weenie of, a spell
family naming a spell the world doesn't have, a mutation script with a line it can't read, and a
melee weapon in a pool whose weapon skill and type name a script neither the world nor ACE has. A melee
weapon whose weapon skill and type name none of ACE's melee mutations is left out of its pool when
the server starts dropping loot, and the log says so.

## Launcher-managed updates

A launcher-managed host disables the independent updater and stages verified downloads with
`empyrean-server managed-update stage --config <file> --candidate <directory> --index <release.json>`.
This local control interface trusts the caller to check the download first. The launcher checks
the archive and `release.json` against the release's `SHA256SUMS`, as `update` does. `check` accepts the
same inputs without staging; `status` reports the prepared update and `cancel` discards it.
Every control returns a JSON response with `ok` and either `result` or `error`.

Only compatible patches stage automatically. Other releases need `--approve <exact-version>`.
A release stages when the installed version can upgrade straight to it (its `upgrades_from` is
the installed version or older), even when the release before it was never published. Pass the
`release.json` of every published release it skips with `--skipped <release.json>`, once each:
their configuration changes are checked with its own, and one that declares nothing about
upgrading refuses it. Required configuration changes are refused; world-pack changes need the
configured source SQL for rebuilding.

With the world stopped, `managed-update apply --config <file>` backs up databases and affected
files, installs the release and trial-starts it. A failed trial restores the backup. An interrupted
transaction restores before another start is allowed. `managed-update rollback --config <file>`
restores the retained previous version and databases, discarding progress made since that backup.
Keep `.empyrean-update` with the runtime until its recovery data is no longer needed.

## Launch profile

`[era] profile = "launch"` plays the world as it was in November 1999. Its rules and content are
still being checked against 1999, so the server logs a warning at start, and nothing certifies a
Launch world as complete. Use a separate shard and a `world.pack` built for `launch`; the pack may
hold incomplete content for testing.

**What it sets.** The three original heritages and the 35 original skills, a level cap of 126, and
total and unassigned experience held to 4,294,967,295. Skill costs and the experience curves come
from the world's data files, so use the 1999 set: the server reads each file's iteration at start
and does not start a Launch world on other files (the February 2005 or end-of-retail ones, say)
unless `any_dat_files = true` is set in `[era]`; it logs the files it found either way. Characters start where character creation puts
them, with recalls enabled, and get a starter kit and fixed starting spells (there were no spell
credits). The pinned ac1999 source the kit comes from targets November 23, 1999, so its quantities
are a reconstruction.

**Systems, actions and rules.** Launch has spell research and the allegiance oath's experience cost,
and none of the later systems, actions or rules in the `[era]` table: no lifestone protection, no
creation-credit carry-over (unspent credits are lost), no skill alteration, augmentation purchases,
PK Lite, Marketplace or PK arena recalls, no Endurance benefits, no War and Life Magic criticals or
War Magic skill bonus, and no component-burn skill discount; transfer spells cost their source in
full even when the target is full, item spells cast on a character do not land on its equipment,
and player corpses have no hour minimum. Nor does it have corpse permits (`@permit`, `@consent`),
corpse coordinates after a death, the allegiance message of the day, oath confirmation (an oath
binds at once), booting, officers, locks, bans or allegiance names, or fellowships that keep their
experience; trade notes sell at 10% over their value and cash in full only at the vendor that sold
them, and appraising a guarded item takes the appraisal skill for its kind. Each is a key in `[era]` (`pk_lite = true`,
`endurance_benefits = true`, ...), so a world can turn any of them back on; the status document
announces the world's whole set, and the Dereth client follows it. A player who asks for something
the world lacks is told "This world has no ...".

**`@lifestone` and `@die`.** Without `lifestone_recall`, `@lifestone` is a death, as it was until April
2002: the Dereth client asks "Do you really want to kill your character?", and the server kills the
character at once, with an ordinary corpse, vitae and return to the lifestone. There is no `@die`.

**Combat.** The weapon skills before 2012 and shields before the Shield skill. Daggers take their
damage bonus from Strength (from March 2000 it came from Coordination). The Strength coefficient,
weapon speeds and creature projectile damage stay as they are elsewhere: the period notes change them
without giving numbers.

**Death and corpses.** Every death loses half the coins carried and `level / 10` items (at least one,
and up to two more above level 10), worn items among them; the relief of levels 1 to 35 came in May
2002. A player corpse lasts five minutes a level. A character has at most two corpses in the world: a
third makes the oldest decay and leave its items on the ground, at once if its landblock is loaded,
when it loads otherwise. A monster's corpse lies 90 seconds, is its killer's for the first 15, and
leaves its unclaimed loot on the ground when it decays. An empty corpse lasts its full time.

**Loot.** A world base built from ac1999 carries its own loot generator, which the server uses for its
death treasure.

**ac1999's data patches.** ac1999 patches its 1999 files and sends the changed records to its
players: spells that last by their level, a Banderling that moves when it casts, and so on. A Launch
world can serve the same records to Dereth players as a data overlay, built on your own machine from
your own files and one ac1999 commit:

```
empyrean-import ac1999 dat-overlay --revision <40-character commit> --base <folder holding the 1999 portal.dat and cell.dat> --out dat-overlay --world-key "<world name>"
```

```toml
[dat_overlay]
path = "dat-overlay"
```

The overlay holds records from the game's files, so never share or publish it. Without one, the server
applies the spell changes itself and a Banderling casts standing still. `dereth/empyrean/import/AC1999.md`
says what each patch does, and which it leaves out unless `--with-events` asks for them.

**Existing characters.** Start Launch with a fresh shard. Characters brought back from a later
era keep their items and skills. Moving forward within a layered world applies the item migrations
the world names. Check a backup first, especially when changing eras. This does not convert
every character to the new rules.

Empyrean speaks the end-of-retail protocol even at Launch. Dereth uses the 1999 protocol when
connecting to ac1999's own servers.
