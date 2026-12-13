# AGENTS.md: working in the Dereth Network workspace

Rules for any agent (or person) working in this repository. Read [CONTRIBUTING.md](CONTRIBUTING.md) next: it has the
checks, the test tiers, the game-data variables, the test anchors and the commit rules in full. This page is the
short list of what is easy to get wrong.

## What this is

One Cargo workspace for rebuilding Asheron's Call and Asheron's Call 2:
- **Dereth**, the AC1 client, and **Empyrean**, the AC1 server (a Rust port of ACE, AGPL-3.0-only);
- **Lyceum**, the AC1 world builder;
- **Auberean**, **Yalain** and **Athenaeum**: AC2's client, server and world builder;
- the shared crates in `core/`, the tools in `tools/` (`cargo xtask`), the behavior spec in `docs/` and the
  recorded sessions in `fixtures/`.

Each crate's license is in its `Cargo.toml`. Code ported from ACE stays AGPL: never move it into an MIT crate.

## Before you report work

- **`cargo xtask check`**: the crates you changed, their tests, clippy over them and their dependents, and the
  fast rules (formatting, the comment and test lints, the seams). Before a pull request, `cargo xtask ci tier0`,
  which is what CI runs.
- **Tests run in the `test-release` profile** (`cargo test --profile test-release -p <crate>`); the dev profile is for
  chasing one failure.
- **Run only what you touched** of the data and GPU tiers. GPU tests use the hardware GPU, never a software
  renderer for routine runs.

## Tests are claims

- A test's name says the behavior it proves, and it carries its anchor (`/// Behaviour: <id>` for the client, `ACE:`,
  `Vectors:` or `Divergence:` for the server; CONTRIBUTING.md has the rules). `cargo xtask test-lint` is a hard check.
- **Tests never depend on timing.** CI runs on slow, loaded machines. Inject a clock instead of reading the wall
  clock, and wait for events, not sleeps. Test limits and rates with a fake clock, or as "spend until the first
  refusal, at least N", never "exactly N" against a real clock. Share no ports, files or state between tests.
  Timeouts only guard against hangs.
- A behavior change comes with the test that pins it, and the test fails without the change.
- **The game's data files are never part of this repository.** Tests that need them read your copies through the
  variables CONTRIBUTING.md lists, and their targets declare their tier's `required-features`.

## Seams (`cargo xtask seams`)

- The runtime, the SDK and the headless client speak **actions**, never device input.
- `client-contract` depends only on primitives.
- Rendering sits behind `Presentation`; `SimPresentation` is the device-free world.
- The scene and the client shell reach no platform; the platform arrives through the shell's host trait.
- **The web client is a real target:** nothing in `core` touches the platform, and `core` builds for
  `wasm32-unknown-unknown` (except the crates `cargo xtask seams` lists with their reasons). Networking is sans-IO.
- Logging is `tracing` in `core` and the clients; the servers use `log`.

## Writing

- **Comments, messages and commit text describe behavior:** no planning labels (task ids, ticket or milestone
  names) and no pointers to documents outside this repository. `cargo xtask comment-lint` enforces it.
- **Commit messages** are one plain line, `area: what changed` or `fix: what was wrong`
  (`web: add render scale option`); a short body only when the reason isn't obvious.
- **`CHANGES.md`:** a change a player or operator notices gets one short line in plain words
  ("Web: new render scale option."). A follow-up to the same feature changes that line instead of adding one.
  Test-only and tooling-only changes get none.
- **American English** in everything new (behavior, color, center).
- **Line endings are LF**, except `*.cmd` and `*.bat` (CRLF); `cargo xtask line-endings --tree` checks.
- **Generated files** (`dereth/DIVERGENCES.md`, `empyrean/DIVERGENCES.md`, `empyrean/ACE-BUGS.md`) are regenerated,
  never edited by hand.
- **New client divergences are named, not numbered:** `CD-` and a short lowercase name (`CD-camera-follows-slope`),
  after the numbered ones in alphabetical order. The register's own test enforces it.
- **What a player reads is plain and short:** labels, options and messages say the thing and stop.
