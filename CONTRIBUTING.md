# Contributing

## Which checks to run, and when

There is one command for each moment, and each covers the client and the server alike, of both
games:

| When | Command | Needs | Takes (warm) |
|---|---|---|---|
| While working, before each commit | `cargo xtask check` | nothing; zig when the web client's build changed | 1-2 minutes |
| Before pushing or opening a PR | `cargo xtask ci tier0` | nothing | about 3 minutes |
| When a test might lean on data you have | `cargo xtask ci no-data` | nothing | a few minutes |
| With the retail data | `cargo xtask ci tier1` | the dats, `world.pack`, ACE's world dump and each era's world database; Asheron's Call 2's data files and capture index (below) | about 20 minutes |
| On hardware | `cargo xtask ci tier2` | a graphics device and the dats | -- |

**One game.** Each of these covers Asheron's Call (Dereth, Empyrean, Lyceum, the shared crates and
the tools) and Asheron's Call 2 (Auberean, Yalain and Athenaeum: the `auberean-*`, `yalain`,
`yalain-*` and `athenaeum-*` crates). `--game dereth` or `--game auberean` limits one to a single game's
crates (`cargo xtask ci tier1 --game dereth`); `--game all` is the default. `cargo xtask build
--game auberean` builds one game's products and tools. The formatting check, the
lints and the source rules read the whole repository whatever the filter. `cargo xtask ci auberean`
is `ci tier1 --game auberean`.

- **`check`** runs clippy and the tests of the crates you changed since your branch left its base
  (`--base <ref>` to compare with another branch, `-p <crate>` to name crates instead), clippy over
  the crates that depend on them, and the fast rules: formatting, the comment and test lints, the
  seams, the crate headers. The base is the nearest of `main` and `landed` (local or on `origin`),
  your branch's upstream when it tracks another branch, and the branches named in
  `XTASK_BASE_CANDIDATES` (separated by spaces): the one your branch has the fewest commits beyond.
  When a crate the web client builds changed, it also runs CI's clippy over the browser clients
  for `wasm32-unknown-unknown`, which needs zig 0.15 or later on the path (or named by `ZIG`), as
  building the web client does; without it the check fails and says how to install it. The launcher
  app (`launcher/`) is a workspace of its own: when a file of it, or a crate it takes in, changed,
  the check runs its clippy and its tests too, in its folder. It never runs
  the tests on a graphics device: for a changed crate that has them, it prints the command.
  A crate's tests behind a feature of its own run too when they need no data, device or server:
  add the feature to `TEST_FEATURES` in `tools/xtask/src/check.rs`. Its last lines say when none of
  a changed crate's tests ran, and when nothing was compared because the base is the branch itself.
- **`ci tier0` is exactly what CI runs. Run it before you push.** It builds everything, runs every
  test that needs no game data, clippy with every warning an error (over the tests that need the
  game data too: clippy only reads them), every rule and the documentation check. CI runs the build,
  the tests and clippy on every system (macOS in a workflow of its own, which leaves `main` to the
  releases) and the rules and the documentation check once, on Linux;
  `--only build,test,clippy,docs,rules` runs those parts alone. So documentation on code only Windows
  or macOS compiles is checked when you run `ci tier0` on that system, not by GitHub's CI.
- **`ci no-data`** runs the tests as CI runs them on a machine with your data: every variable naming
  data emptied, an empty per-user cache and `--no-fail-fast`, then a list of everything that failed.
  A test that reaches for data it did not declare passes for you and fails here.
- **`ci tier1`** runs every crate's data tier and the server's real-content tests, then
  Asheron's Call 2's crates' tests and its data tiers. A game whose data is not found reports its
  rows as NO-ORACLE and the run fails; the other game's rows still run. Without one game's data,
  run the other alone with `--game`.
- **`ci tier2`** runs the tests that draw on a real graphics device and the comparisons against
  the original game.

**DLSS.** A Windows client built from a checkout upscales with FSR until NVIDIA's DLSS library is
beside it. `cargo xtask dlss` fetches the library once, at the commit the release pins
(`dereth/client/dlss.env`), into the client's per-user cache
(`%LOCALAPPDATA%\Dereth\dlss\<commit>`), and every Windows build of the client then copies it
beside the executable in the target folder; `DERETH_DLSS_DIR` names another folder to take it from.
A build never downloads it.

`cargo xtask` with no arguments lists these and every single check. Each prints a pass/fail table;
a check that could not run says why and is never counted as a pass.

## Tests

Every command builds and runs the tests in the **`test-release` profile**: optimised, with debug
assertions and overflow checks kept on, so the tests run at release speed and a `debug_assert!` or an
overflow still fails them. `--debug` on any `cargo xtask` command selects the unoptimised dev profile,
for investigating one failure. A hand-typed command takes the same profile:
`cargo test --profile test-release -p <crate>`.

A crate's integration tests are one binary per tier (`cpu`, `dat`, `gpu`); [README.md](README.md#test-tiers)
explains them. A `dat`, `corpus`, `gpu` or `live` target declares `required-features` (`cargo xtask
tier-targets` checks), so a workspace test run on a machine without its data leaves it out.

**Your own retail data.** The game's data files and `world.pack` are never part of this repository
and never shipped with it; the tests that need them read your copies through variables that only
tests read (no program does):

- `DERETH_TEST_DAT_DIR`: the folder holding `client_portal.dat`, `client_cell_1.dat`,
  `client_highres.dat` and `client_local_English.dat`. There is no default. Set it in your environment,
  or once for every build in a checkout with an `[env]` entry in a `.cargo/config.toml` above the
  workspace (`DERETH_TEST_DAT_DIR = { value = "<folder>", relative = true }` for a path relative to
  the folder holding that `.cargo/`).
- `EMPYREAN_TEST_WORLD_PACK`: a `world.pack` built with `empyrean-import` (see
  [empyrean/SETUP.md](empyrean/SETUP.md); default: `world.pack` at the top of the checkout). It must
  be built from the pinned release's dump: the tests refuse any other, naming the command that
  rebuilds it (`cargo run -p empyrean-import -- fetch --world patches --pack --out world.pack`). An Infiltration pack
  is held to its own pinned dump the same way.
- `EMPYREAN_WORLD_SQL`: ACE's world-database dump, for the importer's real-dump tests (default: the
  pinned release in the per-user cache that `cargo run -p empyrean-import -- fetch --world patches`
  downloads it into). The `empyrean-world` release the Dereth worlds' tests read (pinned in
  `empyrean/crates/common/src/test_paths.rs`) is fetched with `fetch --world dereth-launch --version
  <it>` (and `dereth-infiltration`, `dereth-eor`).

The tests of the older eras read four more, also with no default unless noted:

- `DERETH_TEST_PRETOD_DAT_DIR`: the February 2005 `portal.dat` and `cell.dat`, from before Throne of
  Destiny.
- `DERETH_TEST_DAT_CAPTURES_DIR`: older data files, one folder per capture date (`1999-10-09/`, …),
  each holding that date's `portal.dat` and `cell.dat` or `client_*.dat`.
- `DERETH_CLASSIC_PORTAL`: a `portal.dat` from before Throne of Destiny (the February 2005 one does),
  which the classic interface's tests draw from.
- `EMPYREAN_TEST_INFILTRATION_PACK`: a `world.pack` for the Infiltration era, built with
  `cargo run -p empyrean-import -- fetch --world 16py --pack --out world.pack.infiltration` (default:
  `world.pack.infiltration` at the top of the checkout). Without it, `ci tier1` reports the
  real-content rows that read it as NO-ORACLE.
- `EMPYREAN_TEST_INFILTRATION_SQL` and `EMPYREAN_TEST_LAUNCH_SQL`: the February 2005 world's dump
  and the Launch world's SQL (`empyrean-world`'s base), which the era places tests build each era's
  places from (default: the
  per-user world-database cache, where `cargo run -p dereth-places -- fetch --era infiltration` and
  `--era launch` keep them).
- `DERETH_TEST_WORLD_DATABASES`: the folder holding the three eras' world databases, which the
  Navigator's acceptance per era (`dereth-navigation`'s `eras` target, a harness of the `physics`
  gate) builds each era's places from, with `DERETH_TEST_PRETOD_DAT_DIR` and the `1999-10-09`
  capture for the older eras' data files. Default: the per-user world-database cache Empyrean's
  import shares. Fetch them once (about 60 MB of `empyrean-world`'s zips; 310 MB of the pinned
  databases while its releases don't zip them):
  `cargo run -p dereth-places -- fetch --era eor`, then `--era infiltration` and `--era launch`.
  Without any of them, `ci tier1` reports the `physics` gate NO-ORACLE, naming each one missing.

Asheron's Call 2's tests (`auberean`, `yalain`, `athenaeum` and `core/auberean-*`) read two of
their own, also with no default; `cargo xtask ci tier1` runs its data tiers with them
([auberean/README.md](auberean/README.md#testing)):

- `AUBEREAN_TEST_DAT_DIR`: the end-of-retail data files, as retail left them in January 2017 (which
  the September 2013 client reads).
- `AUBEREAN_TEST_CAPTURE_INDEX`: the capture index of recorded sessions.

**Test data in the tree.** `fixtures/` holds the shared recordings, the packet captures and the
message corpus reassembled from them, which the client's and the server's tests both read.
`empyrean/fixtures/vectors/` holds ACE's answers to the server's test questions, produced by running
ACE's own code, so they stay with the server.

## Behaviours, divergences and test anchors

A claim about what the client does is a row of the **behaviour registry**
(`dereth/testkit/src/behaviours/`): an id, a sentence, and the evidence it rests on.
`dereth/DIVERGENCES.md` lists where this client knowingly differs from the original and is generated
from the registry; `empyrean/DIVERGENCES.md` lists where the server knowingly differs from ACE and is
generated from the table in `empyrean/testkit/src/divergences.rs`.

A **test anchor** says which claim a test proves, and `cargo xtask test-lint` requires one. A client
integration test carries `/// Behaviour: <id>` naming a registry row (a module that proves no
behaviour says `//! Behaviour: none (<why>)`); a server test module carries `ACE:` (the ACE source it
holds the port to), `Vectors:` (the recorded ACE answers it replays) or `Divergence:` (the id of the
divergence it pins). Tests are named for what they prove, and an `#[ignore]` says why.

Asheron's Call 2's claims are rows of its own registry (`auberean/testkit/src/behaviours/`), and every
one of its tests carries an anchor or sits in a file that says `//! Behaviour: none (<why>)`. An item
that ports a function of its retail client carries that function's opaque id as a comment of its own
(`// D2-04211`), and `not_ported!("D2-04211")` marks one not written yet.

## Releases

Empyrean is released with two commands: `cargo xtask release empyrean <version>` sets the version,
runs the checks and tags the release, and pushing the tag starts the release workflow, which drafts
the GitHub release. `cargo xtask package empyrean` builds the same archives locally.
[empyrean/RELEASING.md](empyrean/RELEASING.md) describes the whole flow.

Dereth (the launcher, with the client inside it) is released the same way:
`cargo xtask release dereth <version>` and a pushed `dereth-v<version>` tag, whose workflow drafts
the release; once published, it is the one launchers update from.
`cargo xtask package dereth` builds this host's release files locally.
[launcher/RELEASING.md](launcher/RELEASING.md) describes the whole flow.

Lyceum (the world builder's editor and its `lyceum` command) is released the same way:
`cargo xtask release lyceum <version>` and a pushed `lyceum-v<version>` tag, whose workflow drafts
the release. `cargo xtask package lyceum` builds this host's release files locally.
[lyceum/RELEASING.md](lyceum/RELEASING.md) describes the whole flow.

Asheron's Call 2's three products, Auberean (the client, released with the launcher beside it, as
Dereth's is), Yalain (the server) and Athenaeum (the world builder, with Yalain and Auberean beside
its editor), are released the same way, each on tags of its own: `cargo xtask release auberean|yalain|athenaeum <version>` and a pushed
`<product>-v<version>` tag, whose workflow drafts the release; the release also runs
`cargo xtask ci tier1 --game auberean` when Asheron's Call 2's data is found.
`cargo xtask package auberean|yalain|athenaeum` builds this host's release files locally.
[auberean/RELEASING.md](auberean/RELEASING.md) describes the whole flow.

The Dereth Network's hub and ACE mod are released the same way, each on tags of its own:
`cargo xtask release network-hub <version>` (a pushed `network-hub-v<version>` tag) and
`cargo xtask release network-ace <version>` (`network-ace-v<version>`). They keep no change log;
their workflows write the release notes from the commits.
[network/RELEASING.md](network/RELEASING.md) describes the whole flow.

### Counting from the last published release

A release counts from the last one players got: its product's newest **published** release on
GitHub, never a draft or a pre-release. `cargo xtask release`, `release-notes`, `preflight` and
`ship` read GitHub's list of releases for it (read only, with no token unless
`DERETH_PUBLISH_TOKEN` or `GITHUB_TOKEN` is set). A version tagged after it whose draft was never
published brought players nothing, so:

- **Highlights.** A final release folds the `CHANGES.md` section of each such version, oldest
  first, then the Unreleased section, into its own dated section, removes their headings, and says
  so: `0.4.25, 0.5.0 and 0.5.1 were never published; their notes go into 0.5.2.` Lines stay as they
  were written; only a line repeated word for word is dropped, and the "No changes of its own" line
  when other lines say what changed. Lyceum's and Asheron's Call 2's releases count the folded
  lines as their highlights.
- **All changes** lists every commit since the last published release's tag.
- **Upgrade declaration.** Empyrean's and Yalain's `release.json` measure their `upgrade` block
  from it too: its `previous` and `kind`, migrations and world data, and the `releases.toml`
  entries of the versions never published since, folded in. An `upgrades_from` no published
  release could take is refused. Without GitHub's list it counts from the newest tag, and says so.
- **What ships.** `preflight` and `ship` release such a product even when the branch did not
  change it, at the next patch past its newest tag (a tag is never used twice). The plan says why,
  e.g. `not published since 0.5.11 (0.5.12, 0.5.13 and 0.5.14 never were)`. The launcher is
  released before the games, so a launcher released this way is the one their packages hold.
- When GitHub can't be read, they refuse rather than guess. `cargo xtask release` and
  `release-notes` take `--since <tag>` to name the release to count from.

Once a release's draft is made, its workflow's `old-drafts` job deletes that product's older drafts:
only drafts, only that product's tags (`dereth-v` is not `dereth-web-v`), only older versions,
pre-releases among them. Their tags stay, and a published release is never deleted.
`cargo xtask stale-drafts <tag>` picks them and changes nothing itself; the job deletes each by
its id. A failure there never fails the release.

## Publishing the drafts

The release workflows leave drafts. `cargo xtask publish drafts` publishes them, instead of each
being published by hand on GitHub:

```
cargo xtask publish drafts [<tag>...] [--wait] [--repo <owner/name>] [--yes]
```

- It takes our products' drafts (`dereth-v`, `dereth-web-v`, `empyrean-v`, `lyceum-v`, `auberean-v`,
  `yalain-v`, `athenaeum-v`, `network-hub-v`, `network-ace-v`), or only the tags named, and skips any
  that isn't whole: no `SHA256SUMS` yet, a file it lists is missing, or a file still uploading.
- Only Dereth's final release becomes "Latest". Every other product, and every pre-release, doesn't.
- A draft older than another release of its product, a draft or a published one, is never
  published: it was abandoned, and the newer release's notes hold its changes. With no tags named
  it is skipped and named (`skipped dereth-v0.5.1: an older draft than dereth-v0.5.2`); a tag named
  that is one is refused, and nothing is published. A newer pre-release never holds back a final
  release.
- `--wait` stays until the tags named (else those on `main`'s head) are published, asking again every
  minute, and stops naming any release workflow that failed.
- Without `--yes` it says what it would publish and changes nothing. It needs a token, as `publish`
  does (`DERETH_PUBLISH_TOKEN`, else `GITHUB_TOKEN`).

## Announcing releases on Discord

When a release is published, the `announce.yml` workflow posts its section of the product's
`CHANGES.md` to that product's Discord channel. It pins the new post and unpins the product's older
one, which the new post links to. Pre-releases are not announced, and nor are the products that keep
no change log (the network's and the web client). Running the workflow by hand with a tag announces
that release. A release already announced is not posted again. A failed announcement shows as a
warning in the run's summary; it never fails the release.

```
cargo xtask announce <product> <version> | --tag <tag> [--release-url <url>] [--dry-run]
```

`--dry-run` prints the post and sends nothing.

The setup, once, in the GitHub repository's settings:

- **A bot of its own.** Make a Discord application with a bot, and add it to the server. In each
  changelog channel it needs View Channel, Send Messages, Read Message History and Pin Messages.
- **The secret `DISCORD_RELEASE_TOKEN`:** the bot's token.
- **A variable per product, `DISCORD_CHANNEL_<PRODUCT>`,** holding its channel's id. The products are
  `DERETH`, `EMPYREAN`, `LYCEUM`, `LAUNCHER`, `AUBEREAN`, `YALAIN` and `ATHENAEUM`. A product without
  its variable is not announced. Several products can share one channel: each post's heading names its
  product, and each keeps its own newest post pinned.

GitHub starts no workflow from a release published with a workflow's own token. Announce such a release
by running the workflow by hand.

## Releasing without GitHub Actions

When the release workflows cannot run, `cargo xtask publish` makes the same GitHub release from
builds made on the maintainers' own machines: one Windows, one macOS and one Linux machine. It
talks to GitHub's REST API over HTTPS itself; no `gh` CLI is needed. The release it makes is the
one the workflow drafts from the same tag: the same files, labels, `SHA256SUMS`, `MANIFEST.txt`,
`release.json`, `latest.json` and `web.json`, the same title and notes, and the same pre-release
and "Latest" rules.

```
cargo xtask publish dereth|empyrean|web|lyceum <version> --upload <dir> [--repo <owner/name>] [--yes]
cargo xtask publish dereth|empyrean|web|lyceum <version> --finish [--repo <owner/name>] [--yes]
cargo xtask publish dereth|empyrean|web|lyceum <version> --publish [--repo <owner/name>] [--yes]
```

**Every run is a dry run unless it is given `--yes`:** it reads what it needs, prints what it
would create, upload, replace or remove, and changes nothing. Run each step once without `--yes`,
read what it says, then again with it. The repository is `dereth-network/dereth` unless `--repo`
(or `DERETH_BUILD_SOURCE_URL` / `EMPYREAN_BUILD_SOURCE_URL`, which the packages are built for)
names another; the files must have been built for the repository they are published to.

### The three steps

1. **`--upload <dir>`**, on each machine, after `cargo xtask package <product> --out <dir>`. It
   checks the folder first: every file in it belongs to the release, every release file passes the
   data guard again, every Dereth launcher file is signed and its signature verifies against the
   launcher's key, and the files were built from the commit the tag names on GitHub, which must be
   on `main`. Then it creates the **draft** release for the tag if there is none yet, and adds the
   folder's files to it, labelled as the workflow labels them. A file the draft already has with
   the same SHA-256 is skipped, so an upload can be run again after a failure. A file of the same
   name with other bytes refuses the whole upload before anything is sent: two machines built
   different files, or a file was rebuilt (delete the draft's copy on GitHub if the new one is
   right). The folder's own `SHA256SUMS`, `MANIFEST.txt`, `release.json` and `latest.json` describe
   only that machine's files and stay behind. Besides the downloads, each machine uploads each
   file's lines of `MANIFEST.txt` (`<file>.manifest`) and, for Dereth, its platform's entry of
   `latest.json` (`latest-<platform>.json`): the **staging** files, which the next step merges and
   the last removes.
2. **`--finish`**, once, on any one machine, from a clean checkout of the tag with the tags
   fetched. It checks the draft holds everything the workflow's release would, and if anything
   is missing it lists each missing file by name (and what it is, such as a platform's update
   signature) and stops. Otherwise it downloads every machine's files (into `publish/<tag>/files/`
   in the target folder), checks each against the SHA-256 GitHub states, writes the merged
   `SHA256SUMS`, `MANIFEST.txt`, `release.json` and `latest.json` over them with the code the
   workflow runs (`cargo xtask package <product> --gather`: every archive scanned again, every
   update signature verified again; for the web client, its bundle scanned and its `web.json`
   checked against it), and adds those to the draft, replacing any older copy. It sets the title
   and the description: the release notes (`cargo xtask release-notes`, kept beside the files as
   `publish/<tag>/release-notes.md`), then the workflow's downloads text. **The release stays a
   draft.** Running it again changes only what differs, the description included, so edit the
   notes on GitHub after the last `--finish`. A dry run downloads the files too, to say what it
   would write.
3. **`--publish`**, after reviewing the draft as each `RELEASING.md` says. It checks the draft is
   finished (every file there, its notes written, its `SHA256SUMS` listing exactly the release's
   files with the SHA-256 each has; a file uploaded after `--finish` asks for `--finish` again),
   removes the staging files, and publishes it: a version with a pre-release suffix (`-rc.1`) as
   a pre-release, which is never "Latest"; a final Dereth or Empyrean release as the
   repository's "Latest"; the web client's release never as "Latest". Nothing is published
   without this step.

Nothing here makes or pushes a tag. The tag comes first, as for the workflows
(`cargo xtask release <product> <version> --push`; the web client's `dereth-web-v<version>` by
hand), and every step refuses a tag that is not on GitHub.

### The token

Each step reads a GitHub token from `DERETH_PUBLISH_TOKEN` (or `GITHUB_TOKEN`). Make a
**fine-grained** personal access token (GitHub: Settings, Developer settings, Personal access
tokens, Fine-grained tokens) for the one repository, with **Contents: Read and write** and nothing
else, and a short expiry. Set it in the shell for the session only, never in a file in the
checkout:

```
# PowerShell
$env:DERETH_PUBLISH_TOKEN = [Net.NetworkCredential]::new("", (Read-Host "token" -AsSecureString)).Password
# bash or zsh
read -rs DERETH_PUBLISH_TOKEN && export DERETH_PUBLISH_TOKEN
```

The token is sent to `api.github.com` and `uploads.github.com` in the `Authorization` header and
nowhere else: it is never printed, logged or written, and a download's redirect to GitHub's file
storage does not carry it. Without a token, `--upload` checks the folder alone (a useful first
run), and `--finish` and `--publish` refuse.

### The launcher's update-signing key

Dereth's launcher files are signed on the machine that builds them, by `cargo xtask package
dereth`, from the same two variables the workflow's secrets fill: `TAURI_SIGNING_PRIVATE_KEY`
(the path of the key file `cargo tauri signer generate` wrote, or its base64) and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Keep the key file and its password in a password manager or
on an encrypted disk, outside every checkout; copy the file to a build machine only for the build
and set both variables for that shell only. Never commit it, and never paste it into a command
line that is logged. Every installed launcher trusts only this key's public half, so a lost key
means launchers stop updating at the last release it signed. `package` verifies each signature
against the launcher's public key as soon as it signs; `--upload` refuses an unsigned launcher
file, and `--finish` verifies every signature again before it writes `latest.json`.

### Each product, end to end

Before starting, on every machine: a checkout of the tag with its whole history and tags
(`git fetch --tags`, `git checkout <tag>`; a shallow clone is refused), the build tools its
`RELEASING.md` lists, and the token. Each `package` command below writes into `dist/`.

**Dereth** (tag `dereth-v<version>`), with the signing key set on each machine:

| machine | builds | command |
|---|---|---|
| Windows | `x86_64-pc-windows-msvc` | `cargo xtask package dereth --launcher <dir> --out dist` |
| macOS | `aarch64-apple-darwin` | `cargo xtask package dereth --launcher <dir> --target aarch64-apple-darwin --moltenvk <dir> --out dist` |
| Linux (Ubuntu 22.04) | `x86_64-unknown-linux-gnu` | `cargo xtask package dereth --launcher <dir> --out dist` |

`--launcher` names a folder holding the launcher's release files: `cargo xtask package launcher --fetch <dir>` gets them.

On each machine in turn, `cargo xtask publish dereth <version> --upload dist`, then the same with
`--yes`. Then on one of them, `cargo xtask publish dereth <version> --finish`, and with `--yes`;
review the draft (four launcher files, `latest.json`, `SHA256SUMS`, `MANIFEST.txt`,
`release.json`); then `cargo xtask publish dereth <version> --publish --yes`. The Linux build's
glibc is the oldest the release runs on, so build it on Ubuntu 22.04.

**Empyrean** (tag `empyrean-v<version>`): first, on each machine, the server's tests as the
workflow runs them, `cargo test --locked --profile test-release -p 'empyrean-*'`.

| machine | builds | command |
|---|---|---|
| Windows | `x86_64-pc-windows-msvc` | `cargo xtask package empyrean --out dist` |
| macOS | `aarch64-apple-darwin` | `cargo xtask package empyrean --target aarch64-apple-darwin --out dist` |
| Linux | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | `cargo xtask package empyrean --target x86_64-unknown-linux-gnu --target aarch64-unknown-linux-gnu --out dist` |

Then `cargo xtask publish empyrean <version> --upload dist` (and `--yes`) on each, `--finish` on
one, review the draft (five archives, `SHA256SUMS`, `MANIFEST.txt`, `release.json`), and
`--publish --yes`. The Linux archives are linked against glibc 2.28 by `cargo zigbuild` on any
Linux host. `--finish` writes `release.json` with the upgrade declaration, which reads the earlier
`empyrean-v*` tags, so fetch them first.

**The web client** (tag `dereth-web-v<version>`, the version Dereth carries) is one machine's
work, any of the three with the `wasm32-unknown-unknown` target installed:

```
cargo xtask package web --tag dereth-web-v<version> --out dist-web
cargo xtask publish web <version> --upload dist-web --yes
cargo xtask publish web <version> --finish --yes
cargo xtask publish web <version> --publish --yes
```

(each first without `--yes`). Its description is Dereth's notes for the version.

The workflows also smoke-run each packaged program's `--version`; run them yourself on each
machine before uploading (unpack the archive and run `dereth-client --version`, `empyrean-server
--version`), as each `RELEASING.md` describes.

## Documentation

The crates are not published to crates.io, so there is no docs.rs. Build the API documentation
locally with `cargo doc --workspace --no-deps --document-private-items --open`. (`cargo xtask doc`
is a check that the documentation's links and comments stay correct, not a way to read it.)

## Commits

- Comments, messages and commit text describe behaviour. They carry no planning labels (task ids,
  ticket or milestone names) and no pointers to documents outside this repository;
  `cargo xtask comment-lint` and `test-lint` enforce it.
- The code is rustfmt-clean (`cargo fmt --all`).
- A behaviour change comes with the test that pins it; a refactor keeps the same tests green and
  says which.
