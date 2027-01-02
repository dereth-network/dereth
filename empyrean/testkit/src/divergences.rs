//! The server divergence register: where Empyrean deliberately behaves differently from ACE.
//!
//! A divergence is a **choice**, not a defect and not a part of ACE still to be ported: ACE's
//! behaviour is known, the server does something else on purpose, and the row says what. A place
//! where the server keeps an ACE defect on purpose is not a divergence; those are listed in
//! `ACE-BUGS.md`.
//!
//! Each [`Divergence`] has a stable id, and the code at a divergence's site cites it (a
//! `DIVERGE:` comment, a test module's `Divergence:` anchor). The first ones are numbered, `V1`
//! to [`LAST_NUMBERED`]; every later one is named, `V-` and a short lowercase name joined by
//! hyphens, so changes made on separate branches never compete for the next number. Named
//! entries follow the numbered ones in alphabetical order, so two branches that each add one
//! insert them at different places. A new row is added in the same change as the code it
//! describes.
//!
//! Each entry is a headline, in words a player or an operator would recognise, with the tests
//! that pin it. A row that was too small to note is retired: its headline starts `Retired`, and
//! its id stays so that code citing it still resolves.
//!
//! The public list, `empyrean/DIVERGENCES.md`, is generated from this table, and [`render`] is
//! compared against it by this module's own test, so the file cannot drift from the register.
//! Rewriting it is a deliberate act: run this module's tests with [`REWRITE_VAR`] set.

use std::path::Path;

/// One deliberate difference from ACE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divergence {
    /// `V` and a number up to [`LAST_NUMBERED`], or `V-` and a lowercase name joined by hyphens
    /// for every later one. Stable: an id is never reused.
    pub id: &'static str,
    /// One of [`KINDS`]; a numbered row may keep a kind it was published with before the six
    /// were settled ([`EARLIER_KINDS`]), and the oldest retirements have none (empty).
    pub kind: &'static str,
    /// What the server does differently, in one plain sentence.
    pub headline: &'static str,
    /// The tests that pin it, as Markdown: each test's path in backticks, as
    /// `package::target::module::test` (a `module::*` names a whole suite). Empty when none do.
    pub tests: &'static str,
}

/// The kinds of divergence.
pub const KINDS: [&str; 6] = ["retail", "arch", "fix", "brand", "dereth", "era"];

/// Kinds that numbered rows were published with before [`KINDS`] were settled. No new row uses
/// one.
pub const EARLIER_KINDS: &[&str] = &[
    "ace",
    "arch/forced",
    "arch/forced/log",
    "arch/log",
    "arch/retail",
    "file name",
    "forced",
    "forced/arch",
    "log",
    "perf/arch",
    "retail/arch",
    "robustness",
];

/// The headline prefix of a retired row.
pub const RETIRED: &str = "Retired";

/// The last numbered divergence. Every divergence after it is named, never numbered.
pub const LAST_NUMBERED: u32 = 601;

/// Numbers up to [`LAST_NUMBERED`] that no row was ever given.
pub static UNUSED: &[u32] = &[
    275, 307, 328, 329, 346, 347, 348, 349, 353, 354, 355, 356, 357, 358, 359, 433, 521, 549,
];

/// The environment variable that rewrites the published list instead of comparing it.
pub const REWRITE_VAR: &str = "DERETH_TEST_GOLDEN";

/// Where the published list lives, relative to this crate's manifest.
pub const PUBLISHED: &str = "../DIVERGENCES.md";

impl Divergence {
    /// Whether the row is retired: too small to note, kept so code citing it resolves.
    #[must_use]
    pub fn retired(&self) -> bool {
        self.headline.starts_with(RETIRED)
    }

    /// The row's number, if it is numbered rather than named.
    #[must_use]
    pub fn number(&self) -> Option<u32> {
        let digits = self.id.strip_prefix('V')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    }
}

/// Whether `id` is a named divergence's id: `V-` and lowercase letters and digits in words
/// joined by single hyphens, beginning with a letter.
#[must_use]
pub fn is_named_id(id: &str) -> bool {
    id.strip_prefix("V-").is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_lowercase())
            && name.split('-').all(|word| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    })
}

/// Look one divergence up by id.
#[must_use]
pub fn lookup(id: &str) -> Option<&'static Divergence> {
    DIVERGENCES.iter().find(|d| d.id == id)
}

/// The published list, as Markdown.
#[must_use]
pub fn render() -> String {
    let commit = &empyrean_common::vectors::ACE_COMMIT[..8];
    let mut out = format!(
        "# Deliberate divergences from ACE

Empyrean is a port of [ACE](https://github.com/ACEmulator/ACE) (at commit `{commit}`), and this is
the list of places where it deliberately behaves differently. The code names a row by its id: a
number for the first ones (`V336`), and `V-` and a short name for every later one. Each row has
one of six kinds:

- **retail**: Empyrean follows the retail client and server, or the crates it shares with the
  Dereth client, where ACE does not;
- **arch**: forced by Rust or by the server's architecture, with no observable difference intended;
- **fix**: an ACE defect deliberately not ported;
- **brand**: Empyrean's own name, commands, sites and tracker where ACE named ACEmulator;
- **dereth**: a feature for the Dereth client, used only with a client that asks for it; a
  retail client keeps ACE's behaviour;
- **era**: a rule of an earlier era than the end of retail, chosen by `[era] profile` in
  `empyrean.toml`; the end of retail (the default) keeps ACE's behaviour.

A retired row was too small to note; its id stays so that code citing it still resolves.

This file is generated from the register in `empyrean-testkit` (`src/divergences.rs`); edit the
register, not this file, and rewrite it with
`{REWRITE_VAR}=1 cargo test -p empyrean-testkit --lib divergences`.

| id | kind | divergence | tests |
|---|---|---|---|
"
    );
    for d in DIVERGENCES {
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            d.id,
            or_dash(d.kind),
            d.headline,
            or_dash(d.tests)
        ));
    }
    out
}

/// An empty cell is published as `-`.
fn or_dash(s: &str) -> &str {
    if s.is_empty() {
        "-"
    } else {
        s
    }
}

/// Every `V` id cited in the Rust sources under `dir`, with the file citing it: `V` and digits,
/// or `V-` and a lowercase name, standing as a word of its own.
#[must_use]
pub fn cited_ids(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "target") {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let file = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            for id in ids_in(&text) {
                out.push((file.clone(), id));
            }
        }
    }
    out.sort();
    out
}

/// The `V` ids in `text`: `V` and digits, or `V-` and a lowercase word and more words joined by
/// single hyphens, with no letter, digit or underscore just before or after.
fn ids_in(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'V' || (i > 0 && word(bytes[i - 1])) {
            i += 1;
            continue;
        }
        let digits = bytes[i + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let end = if digits > 0 {
            i + 1 + digits
        } else if bytes.get(i + 1) == Some(&b'-')
            && bytes.get(i + 2).is_some_and(u8::is_ascii_lowercase)
        {
            let mut end = i + 2;
            loop {
                end += bytes[end..]
                    .iter()
                    .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                    .count();
                let next_word = bytes.get(end) == Some(&b'-')
                    && bytes
                        .get(end + 1)
                        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
                if !next_word {
                    break;
                }
                end += 1;
            }
            end
        } else {
            i += 1;
            continue;
        };
        if bytes.get(end).is_none_or(|&b| !word(b)) {
            out.push(text[i..end].to_owned());
        }
        i = end;
    }
    out
}

/// Every divergence: the numbered ones in their published order, then the named ones in
/// alphabetical order.
pub static DIVERGENCES: &[Divergence] = &[
    Divergence {
        id: "V1",
        kind: "retail",
        headline: "Physics is the shared crates the Dereth client uses, which follow the retail \
                   client, not ACE's own physics.",
        tests: "",
    },
    Divergence {
        id: "V2",
        kind: "arch",
        headline: "The dat files are read by the shared readers the client uses.",
        tests: "",
    },
    Divergence {
        id: "V3",
        kind: "arch",
        headline: "World content comes from a pack file and characters live in SQLite; no \
                   external database server is needed.",
        tests: "",
    },
    Divergence {
        id: "V4",
        kind: "fix",
        headline: "Console commands run on the world thread, which removes a data race.",
        tests: "",
    },
    Divergence {
        id: "V5",
        kind: "arch",
        headline: "Landblock-group multithreading (off by default in ACE) is not ported; the \
                   world always runs serially.",
        tests: "",
    },
    Divergence {
        id: "V6",
        kind: "arch",
        headline: "Physics collisions are reported as notices after each object's update rather \
                   than as callbacks inside it.",
        tests: "",
    },
    Divergence {
        id: "V7",
        kind: "arch",
        headline: "Retired: a Rust keyword rename (`Self` to `Self_`) with no observable \
                   difference.",
        tests: "",
    },
    Divergence {
        id: "V8",
        kind: "arch",
        headline: "Attribute lookups that ACE does by reflection are generated per attribute.",
        tests: "",
    },
    Divergence {
        id: "V9",
        kind: "arch",
        headline: "Retired: a static field ACE never changes is a constant; no observable \
                   difference.",
        tests: "",
    },
    Divergence {
        id: "V10",
        kind: "arch",
        headline: "A missing dat file stops the server at start instead of failing at first use.",
        tests: "",
    },
    Divergence {
        id: "V11",
        kind: "arch",
        headline: "A dat record that is absent is reported as absent instead of as an empty \
                   object.",
        tests: "",
    },
    Divergence {
        id: "V12",
        kind: "arch",
        headline: "The cell dat is always loaded.",
        tests: "",
    },
    Divergence {
        id: "V13",
        kind: "arch",
        headline: "Logging uses the `log` crate and configuration errors are returned as errors.",
        tests: "",
    },
    Divergence {
        id: "V14",
        kind: "arch",
        headline: "Every time read goes through an injected clock, so tests can control time.",
        tests: "",
    },
    Divergence {
        id: "V15",
        kind: "arch",
        headline: "Random numbers come from a seeded generator, so a run can be reproduced.",
        tests: "",
    },
    Divergence {
        id: "V16",
        kind: "fix",
        headline: "Text is formatted as en-US on every thread, whatever the host's locale.",
        tests: "",
    },
    Divergence {
        id: "V17",
        kind: "arch",
        headline: "A malformed configuration (a duplicate key, a null where text is expected) is \
                   an error.",
        tests: "",
    },
    Divergence {
        id: "V18",
        kind: "arch",
        headline: "Retired: .NET's DateTime kind is not modelled; ACE only compares times.",
        tests: "",
    },
    Divergence {
        id: "V19",
        kind: "arch",
        headline: "Each session's random numbers are seeded and its network statistics are per \
                   session.",
        tests: "",
    },
    Divergence {
        id: "V20",
        kind: "arch",
        headline: "Sessions are worked serially, in slot order, instead of in parallel.",
        tests: "",
    },
    Divergence {
        id: "V21",
        kind: "arch",
        headline: "UDP binds one host without address reuse, and datagrams over 1024 bytes are \
                   dropped on every OS.",
        tests: "",
    },
    Divergence {
        id: "V22",
        kind: "retail",
        headline: "Inbound packets go through the client's own stricter parser.",
        tests: "",
    },
    Divergence {
        id: "V23",
        kind: "arch",
        headline: "Retired: loot tables are public so other crates can use them; no observable \
                   difference.",
        tests: "",
    },
    Divergence {
        id: "V24",
        kind: "arch",
        headline: "Retired: dictionary literals are static sorted maps with the same order; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V25",
        kind: "arch",
        headline: "Retired: a Rust keyword rename (`crate` to `crate_`) with no observable \
                   difference.",
        tests: "",
    },
    Divergence {
        id: "V26",
        kind: "arch",
        headline: "Retired: a loot-table check that only affects a log line sums in floats.",
        tests: "",
    },
    Divergence {
        id: "V27",
        kind: "arch",
        headline: "Retired: C# `ref`, `out` and null become Rust references and options with the \
                   same values.",
        tests: "",
    },
    Divergence {
        id: "V28",
        kind: "arch",
        headline: "A repeating action rebuilds its body on each pass; the order is unchanged.",
        tests: "",
    },
    Divergence {
        id: "V29",
        kind: "arch",
        headline: "The delayed-action sequence counter belongs to the world, not the process.",
        tests: "",
    },
    Divergence {
        id: "V30",
        kind: "arch",
        headline: "Timers read the tick's clock snapshot rather than the live clock.",
        tests: "",
    },
    Divergence {
        id: "V31",
        kind: "arch",
        headline: "Retired: an invalid-delay warning goes to the log instead of the console.",
        tests: "",
    },
    Divergence {
        id: "V32",
        kind: "arch",
        headline: "Lock parameters on the biota and property helpers are dropped, as the world is \
                   single-threaded.",
        tests: "",
    },
    Divergence {
        id: "V33",
        kind: "arch",
        headline: "Retired: a landblock id hashes consistently with its equality, which ACE never \
                   relies on.",
        tests: "",
    },
    Divergence {
        id: "V34",
        kind: "fix",
        headline: "A character's copy of its weenie's shared lists is copy-on-write, so changing \
                   a character never changes the cached weenie.",
        tests: "",
    },
    Divergence {
        id: "V35",
        kind: "arch",
        headline: "Retired: helpers return copies instead of shared objects; the values are the \
                   same.",
        tests: "",
    },
    Divergence {
        id: "V36",
        kind: "arch",
        headline: "A message's session state is checked on the world thread, when the network \
                   hands it over.",
        tests: "",
    },
    Divergence {
        id: "V37",
        kind: "arch",
        headline: "A session is split into a transport half and a game half that each hold its \
                   state.",
        tests: "",
    },
    Divergence {
        id: "V38",
        kind: "arch",
        headline: "Error and unhandled-opcode counters are added.",
        tests: "",
    },
    Divergence {
        id: "V39",
        kind: "arch",
        headline: "Shutdown wakes each blocked socket receive before joining it.",
        tests: "",
    },
    Divergence {
        id: "V40",
        kind: "arch",
        headline: "Retired: reading a position returns a copy; the values are the same.",
        tests: "",
    },
    Divergence {
        id: "V41",
        kind: "arch",
        headline: "Retired: setting a position stores a copy; the values are the same.",
        tests: "",
    },
    Divergence {
        id: "V42",
        kind: "arch",
        headline: "Retired: the workmanship getter's write is visible in its signature; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V43",
        kind: "arch",
        headline: "A failing world-loop stage is logged and the loop continues instead of ending \
                   the world thread.",
        tests: "",
    },
    Divergence {
        id: "V44",
        kind: "arch",
        headline: "The network is pumped at the top of each world-loop iteration.",
        tests: "",
    },
    Divergence {
        id: "V45",
        kind: "arch",
        headline: "Shutdown is a state machine polled by the world loop rather than a thread of \
                   its own.",
        tests: "",
    },
    Divergence {
        id: "V46",
        kind: "fix",
        headline: "Ctrl-C shuts down gracefully, saving players, instead of exiting at once.",
        tests: "",
    },
    Divergence {
        id: "V47",
        kind: "arch",
        headline: "A missing configuration file means defaults, not an interactive setup.",
        tests: "",
    },
    Divergence {
        id: "V48",
        kind: "arch",
        headline: "The cancelled-shutdown message shows UTC instead of local time.",
        tests: "",
    },
    Divergence {
        id: "V49",
        kind: "arch",
        headline: "Content lookups return rows in the same order ACE's database returns them.",
        tests: "",
    },
    Divergence {
        id: "V50",
        kind: "arch",
        headline: "Retired: the points-of-interest cache is returned as a sorted copy; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V51",
        kind: "arch",
        headline: "Retired: database rows carry no back-references to their parents; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V52",
        kind: "arch",
        headline: "Retired: concurrent caches are maps behind a mutex with the same behaviour.",
        tests: "",
    },
    Divergence {
        id: "V53",
        kind: "arch",
        headline: "Character saves rewrite a biota's rows in one savepoint instead of tracking \
                   changes.",
        tests: "",
    },
    Divergence {
        id: "V54",
        kind: "arch",
        headline: "Retired: lock parameters on the shard helpers are dropped in favour of owned \
                   snapshots.",
        tests: "",
    },
    Divergence {
        id: "V55",
        kind: "fix",
        headline: "Save callbacks run on the world thread after the batch commits, so an \
                   acknowledged save is never lost; a save that finds the disk full is tried once \
                   more on its own and, as in ACE, disconnects its player if it fails again; any \
                   other failed commit stops the writer.",
        tests: "`empyrean-store::all::persistence::disk_full::a_disk_full_batch_tries_each_job_once_alone_and_reports_the_ones_that_still_fail_false`, \
                `empyrean-store::all::persistence::disk_full::a_save_that_fails_on_a_full_disk_logs_aces_two_failure_lines_and_nothing_more`, \
                `empyrean-store::all::persistence::disk_full::a_transaction_lost_for_another_reason_stops_the_writer_and_nothing_is_written_outside_it`, \
                `empyrean-store::all::persistence::database_thread::a_failed_commit_stops_the_writer_and_reports_false`",
    },
    Divergence {
        id: "V56",
        kind: "arch",
        headline: "Each database read returns a fresh copy, and saving a character always upserts.",
        tests: "",
    },
    Divergence {
        id: "V57",
        kind: "arch",
        headline: "Retired: a rename changes the snapshot and the world's own copy; the result is \
                   the same.",
        tests: "",
    },
    Divergence {
        id: "V58",
        kind: "arch",
        headline: "Parallel loops run sequentially in a fixed order (an item, then its contents).",
        tests: "",
    },
    Divergence {
        id: "V59",
        kind: "arch",
        headline: "Retired: a saved row's id is written back only to the database thread's copy; \
                   the same rows are written.",
        tests: "",
    },
    Divergence {
        id: "V60",
        kind: "arch",
        headline: "The database's biota count is exact rather than estimated.",
        tests: "",
    },
    Divergence {
        id: "V61",
        kind: "arch",
        headline: "The banned-accounts list shows UTC.",
        tests: "",
    },
    Divergence {
        id: "V62",
        kind: "arch",
        headline: "Configuration and the clock are carried by the database backend so it can be \
                   tested.",
        tests: "",
    },
    Divergence {
        id: "V63",
        kind: "arch",
        headline: "Retired: an unused conversion takes the content model's weenie type; ACE never \
                   calls it.",
        tests: "",
    },
    Divergence {
        id: "V64",
        kind: "arch",
        headline: "The database schema is SQLite's, with ACE's text collation reimplemented and \
                   .NET ticks for times.",
        tests: "",
    },
    Divergence {
        id: "V65",
        kind: "arch",
        headline: "A failing action or delay is logged and counted and the world goes on, instead \
                   of ending the process.",
        tests: "",
    },
    Divergence {
        id: "V66",
        kind: "arch",
        headline: "The world pack's path is a configuration setting (`WorldPackPath`, default \
                   `./world.pack`).",
        tests: "",
    },
    Divergence {
        id: "V67",
        kind: "arch",
        headline: "A missing or invalid world pack is logged and the server boots with no \
                   content, instead of retrying.",
        tests: "",
    },
    Divergence {
        id: "V68",
        kind: "arch",
        headline: "Retired: a rotation-fix warning names the object by its stored name; it only \
                   affects a log line.",
        tests: "",
    },
    Divergence {
        id: "V69",
        kind: "arch",
        headline: "Retired: object constructors take the object and a read-only view of the \
                   world; the result is the same.",
        tests: "",
    },
    Divergence {
        id: "V70",
        kind: "arch",
        headline: "A generator becomes available when the clock reaches its time, not only after \
                   it, because the clock is frozen for a tick.",
        tests: "",
    },
    Divergence {
        id: "V71",
        kind: "arch",
        headline: "Each generator profile holds its own copy of its settings, so capping one \
                   never writes back.",
        tests: "",
    },
    Divergence {
        id: "V72",
        kind: "arch",
        headline: "Entering a cell is handled after a placement or update, on a cell change.",
        tests: "",
    },
    Divergence {
        id: "V73",
        kind: "retail",
        headline: "Only the moving object reports a collision, as in the retail client's physics.",
        tests: "",
    },
    Divergence {
        id: "V74",
        kind: "arch",
        headline: "The last physics update time is kept with the physics body.",
        tests: "",
    },
    Divergence {
        id: "V75",
        kind: "arch",
        headline: "Retired: the destruction queue is keyed by handle; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V76",
        kind: "arch",
        headline: "A duplicate object id is refused and logged instead of overwriting.",
        tests: "",
    },
    Divergence {
        id: "V77",
        kind: "arch",
        headline: "The world is built on the world thread; start-up steps run there in ACE's \
                   order.",
        tests: "",
    },
    Divergence {
        id: "V78",
        kind: "arch",
        headline: "A destroyed object leaves the world at once; values ACE reads from it later \
                   are captured first.",
        tests: "",
    },
    Divergence {
        id: "V79",
        kind: "arch",
        headline: "The id manager reads the database directly at boot instead of queuing and \
                   waiting.",
        tests: "",
    },
    Divergence {
        id: "V80",
        kind: "arch",
        headline: "Login and the player load run on the world thread in shard order, not in \
                   parallel.",
        tests: "",
    },
    Divergence {
        id: "V81",
        kind: "arch",
        headline: "A session's game half is cleaned up once its transport is gone and its player \
                   is offline.",
        tests: "",
    },
    Divergence {
        id: "V82",
        kind: "arch",
        headline: "Lower-casing ignores the host's culture.",
        tests: "",
    },
    Divergence {
        id: "V83",
        kind: "arch",
        headline: "Removing an object destroys its physics body; what ACE later reads from the \
                   old body is kept until a new one exists.",
        tests: "",
    },
    Divergence {
        id: "V84",
        kind: "log",
        headline: "An aborted landblock load is logged.",
        tests: "",
    },
    Divergence {
        id: "V85",
        kind: "arch",
        headline: "The starter gear is compiled in rather than read from a file at start.",
        tests: "",
    },
    Divergence {
        id: "V86",
        kind: "arch",
        headline: "Character creation draws from the seeded random generator.",
        tests: "",
    },
    Divergence {
        id: "V87",
        kind: "arch",
        headline: "Server properties start filled with ACE's defaults and are refreshed by the \
                   world loop.",
        tests: "",
    },
    Divergence {
        id: "V88",
        kind: "arch",
        headline: "Two property-manager edge cases that throw in ACE (a resync before start-up, a \
                   bad container setting) are harmless.",
        tests: "",
    },
    Divergence {
        id: "V89",
        kind: "arch",
        headline: "Retired: enchantment registry entries are copies; the values are the same.",
        tests: "",
    },
    Divergence {
        id: "V90",
        kind: "arch",
        headline: "Retired: vital enchantment caches are keyed by the vital, which is equivalent.",
        tests: "",
    },
    Divergence {
        id: "V91",
        kind: "arch",
        headline: "Retired: spell sets are memoised per dat manager and spells hold copies; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V92",
        kind: "retail",
        headline: "Landscape height comes from the shared crate's formula; no numeric difference \
                   was found.",
        tests: "",
    },
    Divergence {
        id: "V93",
        kind: "arch/log",
        headline: "A missing starter-gear file aborts start-up before the world exists, and each \
                   landblock load is logged.",
        tests: "",
    },
    Divergence {
        id: "V94",
        kind: "arch",
        headline: "Retired: creature attributes, vitals and skills are handles returning copies; \
                   the values are the same.",
        tests: "",
    },
    Divergence {
        id: "V95",
        kind: "retail",
        headline: "Movement parameters use the retail client's defaults; gameplay moves use \
                   retail's parameters for each kind of move.",
        tests: "",
    },
    Divergence {
        id: "V96",
        kind: "retail",
        headline: "ACE's two server-side additions to move-to (arriving \"in range while \
                   closing\", a heading snap after a corrective turn) are absent; retail's \
                   move-to applies.",
        tests: "",
    },
    Divergence {
        id: "V97",
        kind: "retail",
        headline: "Landing or leaving the ground re-applies interpreted movement, and target \
                   updates are computed every step, as retail does.",
        tests: "",
    },
    Divergence {
        id: "V98",
        kind: "arch",
        headline: "Motion-done and move-to notices are delivered right after the physics call \
                   that raised them.",
        tests: "",
    },
    Divergence {
        id: "V99",
        kind: "arch",
        headline: "A missing movement manager or object is a no-op instead of an exception.",
        tests: "",
    },
    Divergence {
        id: "V100",
        kind: "arch",
        headline: "Retired: a new player's items are staged in the world's store; the result is \
                   the same.",
        tests: "",
    },
    Divergence {
        id: "V101",
        kind: "arch",
        headline: "A container's contents are generated by whoever inserts it, not by its \
                   constructor.",
        tests: "",
    },
    Divergence {
        id: "V102",
        kind: "arch",
        headline: "Objects are removed explicitly from the store instead of being collected.",
        tests: "",
    },
    Divergence {
        id: "V103",
        kind: "log",
        headline: "Retired: two armour and treasure debug lines go to the log instead of the \
                   console.",
        tests: "",
    },
    Divergence {
        id: "V104",
        kind: "arch/log",
        headline: "Retired: spell formulas hold copies, projectile caches are per thread and \
                   diagnostics go to the log; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V105",
        kind: "arch",
        headline: "Retired: a creature's damage history is held in a different struct; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V106",
        kind: "arch",
        headline: "Loot generation returns the items and the caller puts them in the world.",
        tests: "",
    },
    Divergence {
        id: "V107",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V108",
        kind: "arch",
        headline: "Swapping loot tables at runtime (`LootSwap`) is not ported; the tables are \
                   fixed at build time.",
        tests: "",
    },
    Divergence {
        id: "V109",
        kind: "file name",
        headline: "`/testlootgen` names its CSV files by the world clock's UTC time.",
        tests: "",
    },
    Divergence {
        id: "V110",
        kind: "log",
        headline: "Retired: loot diagnostics name items by their stored name; it only affects log \
                   lines.",
        tests: "",
    },
    Divergence {
        id: "V111",
        kind: "forced",
        headline: "A dropped item's slide is committed through the shared physics' public \
                   placement call.",
        tests: "",
    },
    Divergence {
        id: "V112",
        kind: "arch",
        headline: "Merging a whole stack into another does not send a create message for the \
                   destroyed source.",
        tests: "",
    },
    Divergence {
        id: "V113",
        kind: "arch",
        headline: "Inventory actions hold object ids; unused new split or give objects are \
                   removed from the world.",
        tests: "",
    },
    Divergence {
        id: "V114",
        kind: "arch",
        headline: "Retired: a creature's body-part table is rebuilt from the cached weenie \
                   instead of a static cache; same result.",
        tests: "",
    },
    Divergence {
        id: "V115",
        kind: "arch",
        headline: "Retired: skill arguments name their creature by id; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V116",
        kind: "arch",
        headline: "Retired: the combat type is declared in another file; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V117",
        kind: "arch",
        headline: "Asking whether a player with no physics body is jumping answers no instead of \
                   throwing.",
        tests: "",
    },
    Divergence {
        id: "V118",
        kind: "retail",
        headline: "Attack hooks come from the shared animation crate.",
        tests: "",
    },
    Divergence {
        id: "V119",
        kind: "forced",
        headline: "A new character's spellbook filters are stored as all on (16383), the value \
                   ACE's database reads back.",
        tests: "",
    },
    Divergence {
        id: "V120",
        kind: "arch",
        headline: "Saving a character copies it into the session rather than sharing one object.",
        tests: "",
    },
    Divergence {
        id: "V121",
        kind: "arch",
        headline: "A logged-off player and their possessions are removed from the world once the \
                   session lets go.",
        tests: "",
    },
    Divergence {
        id: "V122",
        kind: "forced",
        headline: "Logoff log lines show UTC.",
        tests: "",
    },
    Divergence {
        id: "V123",
        kind: "arch",
        headline: "A creature's attack target is held by id; a target gone from the world reads \
                   as none.",
        tests: "",
    },
    Divergence {
        id: "V124",
        kind: "arch",
        headline: "Retired: the missing-attack-frames warning and the awareness range are kept \
                   per thread and computed per read; same values.",
        tests: "",
    },
    Divergence {
        id: "V125",
        kind: "arch/log",
        headline: "Retired: a creature's return home uses the shared placement and its \
                   diagnostics go to the log.",
        tests: "",
    },
    Divergence {
        id: "V126",
        kind: "ace",
        headline: "Superseded by V310.",
        tests: "",
    },
    Divergence {
        id: "V127",
        kind: "retail",
        headline: "A server-side position update keeps the transition's velocity and collisions \
                   but does not commit its contact plane.",
        tests: "",
    },
    Divergence {
        id: "V128",
        kind: "arch/retail",
        headline: "Requested positions are kept only for players, and physics steps use the \
                   shared crate's quanta.",
        tests: "",
    },
    Divergence {
        id: "V129",
        kind: "retail/arch",
        headline: "The \"colliding with environment\" latch is not kept in the server's \
                   transition path.",
        tests: "",
    },
    Divergence {
        id: "V130",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V131",
        kind: "arch",
        headline: "Retired: queued emotes hold the object's id and a copy of its emote set; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V132",
        kind: "arch",
        headline: "An emote target destroyed between actions reads as none from the next action \
                   on.",
        tests: "",
    },
    Divergence {
        id: "V133",
        kind: "arch/log",
        headline: "A created treasure item that cannot be given is removed from the world, and \
                   debug output goes to the log.",
        tests: "",
    },
    Divergence {
        id: "V134",
        kind: "arch",
        headline: "Console commands are looked up and run on the world thread; a chat command \
                   before start-up is dropped and logged.",
        tests: "",
    },
    Divergence {
        id: "V135",
        kind: "arch/forced",
        headline: "A few console edge cases ACE throws or spins on (end of input, a bad setting) \
                   end quietly.",
        tests: "",
    },
    Divergence {
        id: "V136",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V137",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V138",
        kind: "arch",
        headline: "Retired: the magic state takes the player as an argument and is always on one \
                   thread; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V139",
        kind: "arch",
        headline: "Vendor items are held by id in the world store, and a bought service item is \
                   removed after use.",
        tests: "",
    },
    Divergence {
        id: "V140",
        kind: "arch",
        headline: "Retired: vendor stack sizes and a new player's coin value are held and summed \
                   elsewhere; same values.",
        tests: "",
    },
    Divergence {
        id: "V141",
        kind: "retail",
        headline: "A vendor's closeness check uses the shared crate's cylinder distance.",
        tests: "",
    },
    Divergence {
        id: "V142",
        kind: "arch",
        headline: "Retired: a player's attack queue and combat table are set up on first use; \
                   same values.",
        tests: "",
    },
    Divergence {
        id: "V143",
        kind: "arch",
        headline: "The projectile radius cache is per world thread, and a spent projectile leaves \
                   the world store.",
        tests: "",
    },
    Divergence {
        id: "V144",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V145",
        kind: "arch",
        headline: "Retired: a player's next use time lives in another struct; no observable \
                   difference.",
        tests: "",
    },
    Divergence {
        id: "V146",
        kind: "arch",
        headline: "The squelch list is built during player construction; a player with no \
                   character record gets an empty one.",
        tests: "",
    },
    Divergence {
        id: "V147",
        kind: "arch",
        headline: "Retired: the chat packet lives in the world crate and its send is two \
                   functions; no observable difference.",
        tests: "",
    },
    Divergence {
        id: "V148",
        kind: "arch",
        headline: "Retired: a portal checked for use requirements is put in the store for that \
                   call only; same result.",
        tests: "",
    },
    Divergence {
        id: "V149",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V150",
        kind: "arch",
        headline: "Reading fellowship members from read-only callers skips dropped members, and \
                   the mana cost counts live members.",
        tests: "",
    },
    Divergence {
        id: "V151",
        kind: "forced",
        headline: "Server text shows UTC times, server status reports what Rust can see, and the \
                   shard-cache line is not written.",
        tests: "",
    },
    Divergence {
        id: "V152",
        kind: "forced",
        headline: "`/movetome` shows a general failure when placement fails, and `/telepoi` sorts \
                   names with its own culture-aware comparison.",
        tests: "",
    },
    Divergence {
        id: "V153",
        kind: "arch",
        headline: "Objects that `/morph` and `/create` build go straight into the world store and \
                   are removed when unused.",
        tests: "",
    },
    Divergence {
        id: "V154",
        kind: "arch",
        headline: "Retired: a player's possessions are loaded right after the player joins the \
                   world instead of in its constructor; same result.",
        tests: "",
    },
    Divergence {
        id: "V155",
        kind: "arch",
        headline: "A destroyed object a container still lists stays in the world store, marked \
                   destroyed, until the container lets go.",
        tests: "",
    },
    Divergence {
        id: "V156",
        kind: "arch",
        headline: "Allegiances are held by id in the world store and replaced on a rebuild.",
        tests: "",
    },
    Divergence {
        id: "V157",
        kind: "arch/forced/log",
        headline: "Allegiance walks collect their nodes before acting, chat filters are read \
                   once, and names sort with a culture-aware comparison.",
        tests: "",
    },
    Divergence {
        id: "V158",
        kind: "arch",
        headline: "A recipe never writes to an object it has destroyed; what its messages need is \
                   captured first, so they read as ACE's.",
        tests: "",
    },
    Divergence {
        id: "V159",
        kind: "arch",
        headline: "Retired: a crafted item that does not fit is removed from the world and a \
                   recipe lookup writes nothing; same result.",
        tests: "",
    },
    Divergence {
        id: "V160",
        kind: "arch",
        headline: "Retired: a door's motion check compares values, and an item a use cannot place \
                   is removed from the world; same result.",
        tests: "",
    },
    Divergence {
        id: "V161",
        kind: "arch",
        headline: "Retired: confirmations are one struct with a type, and a trade's move-to holds \
                   the partner by id; same result.",
        tests: "",
    },
    Divergence {
        id: "V162",
        kind: "arch",
        headline: "A recycled object id still held by an object is never reissued, so two objects \
                   never share one id.",
        tests: "",
    },
    Divergence {
        id: "V163",
        kind: "arch/forced",
        headline: "`/loadalllandblocks` runs on the world thread, and command-created objects are \
                   removed when unused (`/forcegc` is no longer a command, V553).",
        tests: "",
    },
    Divergence {
        id: "V164",
        kind: "forced",
        headline: "Content-browsing admin commands list in content order, `/setproperty` reports \
                   only the error type, and times are UTC.",
        tests: "",
    },
    Divergence {
        id: "V165",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V166",
        kind: "arch/log",
        headline: "Retired: chess matches live in a world store and pieces are tagged by kind; no \
                   observable difference.",
        tests: "",
    },
    Divergence {
        id: "V167",
        kind: "arch",
        headline: "Each house is loaded once per id and reused, and a held house that left the \
                   world is reloaded.",
        tests: "",
    },
    Divergence {
        id: "V168",
        kind: "arch",
        headline: "Reading a house (appraisal, its root) has no side effects, and a deleted \
                   guest's removal is saved with the house.",
        tests: "",
    },
    Divergence {
        id: "V169",
        kind: "perf/arch",
        headline: "House ids are found only on landblocks holding a house, so start-up takes \
                   seconds instead of minutes.",
        tests: "",
    },
    Divergence {
        id: "V170",
        kind: "arch",
        headline: "Changing an object's weenie class only logs, as content is read-only; a pet \
                   stops ticking once destroyed.",
        tests: "",
    },
    Divergence {
        id: "V171",
        kind: "arch",
        headline: "The performance monitor and the dat-download handlers use an injected clock \
                   and configuration.",
        tests: "",
    },
    Divergence {
        id: "V172",
        kind: "arch",
        headline: "The dat-download manager's work runs on the world thread once the world \
                   exists; its log line keeps ACE's place.",
        tests: "",
    },
    Divergence {
        id: "V173",
        kind: "arch/forced",
        headline: "Database fix commands and offline tools read through the SQLite store with \
                   ACE's filters, in object-id order.",
        tests: "",
    },
    Divergence {
        id: "V174",
        kind: "forced/arch",
        headline: "Database commands are deterministic: the emote hash is FNV-1a, there are no \
                   console waits, and times are UTC.",
        tests: "",
    },
    Divergence {
        id: "V175",
        kind: "arch",
        headline: "A queued removal's messages are captured when queued; an object destroyed \
                   before the action sends nothing.",
        tests: "",
    },
    Divergence {
        id: "V176",
        kind: "arch",
        headline: "A dying creature's equipped items stay in the store until it is destroyed, and \
                   a bodiless player knows no objects.",
        tests: "",
    },
    Divergence {
        id: "V177",
        kind: "arch",
        headline: "Superseded by V333.",
        tests: "",
    },
    Divergence {
        id: "V178",
        kind: "arch",
        headline: "Indoor cells are rebuilt from the physics land on each call instead of being \
                   cached for the process's life.",
        tests: "",
    },
    Divergence {
        id: "V179",
        kind: "arch",
        headline: "Retired: a creature's wield list and treasure are created right after it joins \
                   the world; the same draws.",
        tests: "",
    },
    Divergence {
        id: "V180",
        kind: "arch",
        headline: "Barrier entry is answered through the shared transition's entry-restriction \
                   hook, evaluated just before each move.",
        tests: "",
    },
    Divergence {
        id: "V181",
        kind: "arch",
        headline: "Configuration is found as `empyrean.toml` (or `Config.js`) in the working \
                   directory or beside the executable, or named with `--config`.",
        tests: "",
    },
    Divergence {
        id: "V182",
        kind: "arch",
        headline: "Objects a teleporting player sees are delayed as in ACE, but one destroyed \
                   during the delay is skipped.",
        tests: "",
    },
    Divergence {
        id: "V183",
        kind: "arch",
        headline: "The event manager starts before the world loop instead of racing the first \
                   landblock loads.",
        tests: "",
    },
    Divergence {
        id: "V184",
        kind: "arch",
        headline: "Retired: the spell-component table is built from the world's dats per call; \
                   same table.",
        tests: "",
    },
    Divergence {
        id: "V185",
        kind: "retail",
        headline: "Retired: the direct-visibility probe has the creature it looks for as its target, \
                   as in ACE.",
        tests: "",
    },
    Divergence {
        id: "V186",
        kind: "arch",
        headline: "Build information comes from compile-time variables set by a release build.",
        tests: "",
    },
    Divergence {
        id: "V187",
        kind: "arch",
        headline: "Retired: an unused onboarding timer is a plain struct with its interval.",
        tests: "",
    },
    Divergence {
        id: "V188",
        kind: "arch",
        headline: "An object's debug dump prints its header lines only, since there is no \
                   reflection.",
        tests: "",
    },
    Divergence {
        id: "V189",
        kind: "arch",
        headline: "ACE's model-mesh code is not ported; ACE never calls it.",
        tests: "",
    },
    Divergence {
        id: "V190",
        kind: "arch",
        headline: "Hot-swapping loot tables is not ported; the tables are compiled in.",
        tests: "",
    },
    Divergence {
        id: "V191",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V192",
        kind: "arch",
        headline: "Spell-cast recording stamps the tick's UTC time.",
        tests: "",
    },
    Divergence {
        id: "V193",
        kind: "arch",
        headline: "Retired: an advocate item that cannot be given leaves the world store; same \
                   result.",
        tests: "",
    },
    Divergence {
        id: "V194",
        kind: "retail",
        headline: "Missiles pass through every candidate as in the retail client, not ACE's \
                   two-way rule.",
        tests: "",
    },
    Divergence {
        id: "V195",
        kind: "",
        headline: "Retired.",
        tests: "",
    },
    Divergence {
        id: "V196",
        kind: "arch",
        headline: "A projectile gone from the world counts as having reported its hit.",
        tests: "",
    },
    Divergence {
        id: "V198",
        kind: "retail",
        headline: "Terrain height uses the shared crate's polygon plane; it matches ACE's to \
                   within 3 ULPs.",
        tests: "",
    },
    Divergence {
        id: "V199",
        kind: "arch",
        headline: "Retired: a container's contents are generated when it joins the world; same \
                   items, same order.",
        tests: "",
    },
    Divergence {
        id: "V200",
        kind: "arch",
        headline: "Retired: creating an object in the world draws its id from the world's guid \
                   manager; same result.",
        tests: "",
    },
    Divergence {
        id: "V197",
        kind: "arch",
        headline: "Retired: deleting a selected object builds its delete message just before the \
                   delete; the bytes are the same.",
        tests: "",
    },
    Divergence {
        id: "V201",
        kind: "arch",
        headline: "Fellowships and chess matches no one refers to are dropped from the world \
                   store at the next creation.",
        tests: "",
    },
    Divergence {
        id: "V202",
        kind: "arch",
        headline: "A target destroyed between the swing and the strike reads as dead and takes no \
                   damage.",
        tests: "",
    },
    Divergence {
        id: "V203",
        kind: "arch",
        headline: "An object whose world entry fails is removed from the world with its body and \
                   contents; its id is not recycled.",
        tests: "",
    },
    Divergence {
        id: "V204",
        kind: "arch",
        headline: "An offline player holds its own copy of the biota and takes the player's final \
                   one at logoff.",
        tests: "",
    },
    Divergence {
        id: "V205",
        kind: "arch",
        headline: "A wielded item takes a copy of its wielder's position rather than sharing it.",
        tests: "",
    },
    Divergence {
        id: "V206",
        kind: "arch",
        headline: "A death's drop message is built from details remembered before the items are \
                   destroyed, so the death always completes.",
        tests: "",
    },
    Divergence {
        id: "V207",
        kind: "arch",
        headline: "A missile launch queued by a creature destroyed since is dropped.",
        tests: "",
    },
    Divergence {
        id: "V208",
        kind: "arch",
        headline: "The content importer stamps times from `empyrean-import --now`, so a pack \
                   build is reproducible.",
        tests: "",
    },
    Divergence {
        id: "V209",
        kind: "arch",
        headline: "A failing SQL file stops the content build, which writes nothing.",
        tests: "",
    },
    Divergence {
        id: "V210",
        kind: "arch",
        headline: "Content SQL runs against the content overlay, and a failing file changes \
                   nothing.",
        tests: "",
    },
    Divergence {
        id: "V211",
        kind: "arch",
        headline: "Content files are imported in case-insensitive path order and written as LF \
                   SQL with no labels.",
        tests: "",
    },
    Divergence {
        id: "V212",
        kind: "arch",
        headline: "Retired: the content writers are per thread and a generator's children are \
                   read before it is destroyed; same result.",
        tests: "",
    },
    Divergence {
        id: "V213",
        kind: "arch",
        headline: "`/nudge` uses the shared placement and reports a general failure, and times \
                   are UTC.",
        tests: "",
    },
    Divergence {
        id: "V214",
        kind: "arch",
        headline: "The content overlay and base SQL are configuration settings \
                   (`WorldOverlayPath`, `WorldBaseSql`, `WorldBasePatches`).",
        tests: "",
    },
    Divergence {
        id: "V215",
        kind: "arch",
        headline: "GDLE and Lifestoned files are loaded in path order.",
        tests: "",
    },
    Divergence {
        id: "V216",
        kind: "arch",
        headline: "Lifestoned files with equal creation times load in path order.",
        tests: "",
    },
    Divergence {
        id: "V217",
        kind: "arch",
        headline: "A GDLE event or spell with no name imports with an empty name.",
        tests: "",
    },
    Divergence {
        id: "V218",
        kind: "arch",
        headline: "Exported quest names sort in ordinal order.",
        tests: "",
    },
    Divergence {
        id: "V219",
        kind: "arch",
        headline: "A player whose body has left the world reads as not jumping and not moving.",
        tests: "",
    },
    Divergence {
        id: "V220",
        kind: "arch",
        headline: "A missile weapon destroyed while its projectile flies stays in the store until \
                   the projectile lands.",
        tests: "",
    },
    Divergence {
        id: "V221",
        kind: "fix",
        headline: "A character with no level stops the level-up loop instead of hanging the world \
                   thread.",
        tests: "",
    },
    Divergence {
        id: "V222",
        kind: "arch",
        headline: "A rare sine and cosine fallback is correctly rounded, so every host gets the \
                   same bits.",
        tests: "",
    },
    Divergence {
        id: "V223",
        kind: "arch",
        headline: "The trajectory solver uses portable `pow`, `acos` and `cos`, so every host \
                   gets the same bits.",
        tests: "",
    },
    Divergence {
        id: "V224",
        kind: "retail",
        headline: "Burden and experience-rank rules come from the shared rules crate.",
        tests: "",
    },
    Divergence {
        id: "V225",
        kind: "retail",
        headline: "Vendor prices are worked out as the client's window shows them: the unit value \
                   times the count, in double precision.",
        tests: "`empyrean-world::all::inventory::vendors::vendor_prices_agree_with_dereth_rules` \
                (no longer ignored), \
                `empyrean-world::all::inventory::vendors::buy_cost_is_retail_within_ace_rounding`, \
                `empyrean-world::all::inventory::vendors::sell_cost_is_retail_within_ace_rounding`, \
                `empyrean-world::all::inventory::vendors::a_stack_is_priced_per_unit_times_count_as_the_client_does`",
    },
    Divergence {
        id: "V226",
        kind: "retail",
        headline: "A fellowship's experience shares are the client's table, so a full fellowship \
                   shares 0.3111 each, not 0.30.",
        tests: "",
    },
    Divergence {
        id: "V227",
        kind: "retail",
        headline: "Character names are checked against the taboo table with the retail glob \
                   matcher.",
        tests: "`empyrean-world::all::players::chargen::the_shared_taboo_matcher_refuses_what_aces_regex_refuses`",
    },
    Divergence {
        id: "V228",
        kind: "ace",
        headline: "Superseded by V311.",
        tests: "",
    },
    Divergence {
        id: "V229",
        kind: "ace",
        headline: "ACE's equip-mask composites are kept; the Gear Knight wield check uses \
                   retail's clothing and armour set.",
        tests: "",
    },
    Divergence {
        id: "V230",
        kind: "retail",
        headline: "Jump height and jump speed are computed as the retail client computes them.",
        tests: "",
    },
    Divergence {
        id: "V231",
        kind: "retail",
        headline: "Encumbrance capacity saturates instead of wrapping.",
        tests: "",
    },
    Divergence {
        id: "V232",
        kind: "retail",
        headline: "Strings on the wire are Windows-1252 with a byte count, as the client sends \
                   them, so accents and curly quotes survive; a login password whose length is \
                   written as 0, as OpenAC writes it, is read as ACE reads it.",
        tests: "`empyrean-common::all::dotnet::numerics::read_string16l_reads_the_clients_packed_string`, \
                `empyrean-world::all::net::dispatch::read_string16l_reads_the_clients_packed_string` \
                (empyrean-common, empyrean-world), \
                `empyrean-net::all::net::login_request::passwords_of_any_length_read_as_the_client_sends_them`, \
                `empyrean-common::all::dotnet::numerics::read_string32l_reads_the_counted_bytes_when_the_length_is_zero`, \
                `empyrean-net::all::net::login_request::a_password_sent_with_a_zero_length_as_openac_sends_it_reads_as_ace_reads_it`",
    },
    Divergence {
        id: "V233",
        kind: "retail",
        headline: "Jumping is blocked during the retail client's spell windups (Purple 01–10, \
                   Sanctuary and the cast telegraph).",
        tests: "",
    },
    Divergence {
        id: "V234",
        kind: "retail",
        headline: "A public string update writes the object before the property, so renames show \
                   at once instead of after a relog.",
        tests: "`empyrean-world::all::net::messages::public_update_string_round_trips_through_the_client_protocol` \
                (no longer ignored); the identity tests expect ACE's bytes with the two dwords \
                swapped \
                (`empyrean-world::all::net::protocol_identity::the_ported_builders_write_aces_bytes_and_dereth_protocol_reads_and_rewrites_them`)",
    },
    Divergence {
        id: "V235",
        kind: "retail",
        headline: "Superseded by V293.",
        tests: "",
    },
    Divergence {
        id: "V236",
        kind: "retail",
        headline: "Known-type data ids use the two-byte form only below 0x4000, as the client's \
                   packer does.",
        tests: "",
    },
    Divergence {
        id: "V237",
        kind: "retail",
        headline: "A data id the client cannot express is logged as a content error and sent as \
                   none; oversized counts are logged.",
        tests: "`empyrean-world::all::net::messages::a_known_type_data_id_the_retail_packer_refuses_is_logged_and_sent_as_none`, \
                `empyrean-world::all::net::messages::a_clothing_sub_palette_held_as_an_offset_reaches_the_client_as_its_palette`, \
                `empyrean-world::all::net::serialization::object_descriptions_match_aces_writers` \
                (ACE's synthetic vector objects, icon 0x7FFF and palettes and textures \
                0x1001–0x1003, 0xABCD, now refuse none)",
    },
    Divergence {
        id: "V238",
        kind: "retail",
        headline: "The channel list is one count-prefixed list for the highest role, and an empty \
                   one for a player with none.",
        tests: "`empyrean-world::all::net::messages::channel_index_writes_exactly_one_list`",
    },
    Divergence {
        id: "V239",
        kind: "retail",
        headline: "Retired: ACE now does what the client does here, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V240",
        kind: "retail",
        headline: "An account-banned message always carries its reason, empty if none, so the ban \
                   dialog appears.",
        tests: "`empyrean-world::all::net::messages::account_banned_counts_seconds_from_the_tick_clock`",
    },
    Divergence {
        id: "V241",
        kind: "retail",
        headline: "A string of 65,535 units or more is written in the client's long form.",
        tests: "`empyrean-world::all::net::messages::a_long_string_is_written_in_the_clients_long_form`",
    },
    Divergence {
        id: "V242",
        kind: "fix",
        headline: "A taken character name is answered once, not twice.",
        tests: "`empyrean-world::all::players::chargen::a_taken_name_is_answered_name_in_use_once` \
                (empyrean-world), the testkit chargen scenario",
    },
    Divergence {
        id: "V243",
        kind: "fix",
        headline: "Retired: ACE has since fixed the same defect, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V244",
        kind: "retail",
        headline: "Enlightenment adds to skills and maximum health only when it is positive, as \
                   the client computes it.",
        tests: "`empyrean-world::all::players::stats::creature_and_player_stats_match_ace`, \
                `empyrean-world::all::players::stats::enchanted_stats_match_ace` (negative cases \
                expect the gated values), \
                `empyrean-world::all::players::stats::player_stats_agree_with_dereth_client_model`",
    },
    Divergence {
        id: "V245",
        kind: "retail",
        headline: "Luminance skill augmentations add only when positive, so a negative count \
                   cannot wrap a skill.",
        tests: "as V244",
    },
    Divergence {
        id: "V246",
        kind: "retail",
        headline: "The burden bonus from augmentations is capped at five, as the client computes \
                   it.",
        tests: "`empyrean-world::all::inventory::player_inventory::burden_arithmetic_matches_ace`, \
                `empyrean-world::all::inventory::containers::encumbrance_capacity_above_five_augs_agrees_with_the_client` \
                (no longer ignored)",
    },
    Divergence {
        id: "V247",
        kind: "retail",
        headline: "Pack and container capacities are read signed, as the client reads them: 255 \
                   is unlimited and 128–254 leaves no room.",
        tests: "`empyrean-world::all::inventory::containers::main_pack_free_slots_agree_with_dereth_client_model` \
                now agrees for every byte",
    },
    Divergence {
        id: "V248",
        kind: "retail",
        headline: "A character name outside 1 to 32 characters is refused as corrupt.",
        tests: "`empyrean-world::all::players::chargen::a_name_outside_one_to_thirty_two_characters_is_answered_corrupt`",
    },
    Divergence {
        id: "V249",
        kind: "retail",
        headline: "Character-creation skill credits are counted as the creation wizard counts \
                   them, and an unnamed skill is refused.",
        tests: "`empyrean-world::all::players::chargen::skill_zero_and_unnamed_skills_cannot_refund_credits`",
    },
    Divergence {
        id: "V250",
        kind: "retail",
        headline: "Of two equal enchantments in one category, the later wins, as retail's \
                   registry chooses.",
        tests: "`empyrean-world::all::magic::enchantments::equal_start_time_ties_choose_the_later_entry`",
    },
    Divergence {
        id: "V251",
        kind: "retail",
        headline: "Additive and multiplicative enchantments of one category compete with each \
                   other, as in retail.",
        tests: "`empyrean-world::all::magic::enchantments::mixed_categories_choose_the_same_winner_as_the_client`",
    },
    Divergence {
        id: "V252",
        kind: "fix",
        headline: "Retired: ACE has since fixed the same defect, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V253",
        kind: "fix",
        headline: "Each strike of a multi-strike monster swing uses its own body part.",
        tests: "`empyrean-world::all::monsters::monster_ai::each_strike_of_a_swing_uses_its_own_body_part`",
    },
    Divergence {
        id: "V254",
        kind: "retail",
        headline: "Delete-object and teleport messages are padded as Turbine's server padded \
                   them; the bytes are unchanged.",
        tests: "",
    },
    Divergence {
        id: "V255",
        kind: "retail",
        headline: "The allegiance update-done event follows each member's own age update and the \
                   login update, as retail sent it.",
        tests: "`empyrean-world::all::social::allegiance::allegiance_update_done_rides_the_members_own_age_update`, \
                `empyrean-world::all::social::allegiance::update_request_login_notices_and_offline_passup`",
    },
    Divergence {
        id: "V256",
        kind: "retail",
        headline: "A fellowship full update carries the fellowship locks table, as retail's did; \
                   the bytes are unchanged.",
        tests: "`empyrean-world::all::social::fellowship::the_full_update_decodes_with_dereth_protocol`",
    },
    Divergence {
        id: "V257",
        kind: "retail",
        headline: "Every move-to uses walk/run threshold 15 and the retail flag word for its kind \
                   of move.",
        tests: "`empyrean-world::all::movement::move_to_parameters::*`",
    },
    Divergence {
        id: "V258",
        kind: "fix",
        headline: "A new fellow's update carries the share-loot flag in its share-loot field.",
        tests: "",
    },
    Divergence {
        id: "V259",
        kind: "fix",
        headline: "Stamina and mana ticks flag a fellow vital update, so fellows' bars no longer \
                   go stale.",
        tests: "`empyrean-world::all::players::stats::regeneration_ticks_match_ace`",
    },
    Divergence {
        id: "V260",
        kind: "fix",
        headline: "An object returning to view cancels its pending forget, so its updates keep \
                   coming.",
        tests: "`empyrean-world::all::physics::server_physics::an_object_back_in_view_is_taken_off_the_forget_queue`",
    },
    Divergence {
        id: "V261",
        kind: "fix",
        headline: "Allegiance chat boots and gags survive an allegiance rebuild (until a restart).",
        tests: "`empyrean-world::all::social::allegiance::chat_gags_and_boots_survive_a_rebuild`",
    },
    Divergence {
        id: "V262",
        kind: "fix",
        headline: "An approved vassal who swears leaves the approved list.",
        tests: "`empyrean-world::all::social::allegiance::an_approved_vassal_who_swears_leaves_the_approved_list`, \
                `empyrean-world::all::social::allegiance::locking_approving_and_banning`",
    },
    Divergence {
        id: "V263",
        kind: "fix",
        headline: "Booting an offline allegiance member completes even before the allegiance has \
                   been rebuilt.",
        tests: "`empyrean-world::all::social::allegiance::booting_an_offline_member_never_linked_since_start_up`",
    },
    Divergence {
        id: "V264",
        kind: "fix",
        headline: "A sender squelched by several fellows sees their fellowship chat line once.",
        tests: "`empyrean-world::all::social::fellowship::a_sender_squelched_by_fellows_gets_one_fellow_echo`",
    },
    Divergence {
        id: "V265",
        kind: "fix",
        headline: "A monarch speaking on the patron or co-vassals channel gets an echo instead of \
                   a dropped line.",
        tests: "`empyrean-world::all::social::allegiance::a_monarch_on_the_patron_or_covassals_channel_gets_its_echo_and_no_one_hears_it`",
    },
    Divergence {
        id: "V266",
        kind: "fix",
        headline: "A gagged player's tell gets the gag message and no \"You tell\" echo.",
        tests: "`empyrean-world::all::social::chat::talk_direct_echo_is_withheld_from_a_gagged_sender_but_kept_for_a_squelched_one`",
    },
    Divergence {
        id: "V267",
        kind: "retail",
        headline: "Client packet keys are checked with the client's own receive window: each \
                   sequence takes the next key, and a duplicate is refused.",
        tests: "`empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_5_percent_loss`, \
                `empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_10_percent_loss`, \
                `empyrean-net::all::net::client_checksum_keys::a_nak_and_its_retransmission_decrypt_under_the_parked_key`, \
                `empyrean-net::all::net::client_checksum_keys::a_damaged_packet_keeps_its_key_for_the_resend`, \
                `dereth-transport::lib::session::tests::accept_parks_the_key_of_a_failed_packet_for_its_resend`",
    },
    Divergence {
        id: "V268",
        kind: "fix",
        headline: "A repeated login request from the same session no longer aborts the login.",
        tests: "`empyrean-net::all::net::session_lifecycle::a_repeated_login_request_does_not_abort_the_login`, \
                `empyrean-net::all::net::session_lifecycle::another_login_from_the_same_endpoint_is_not_a_copy`, \
                `empyrean-net::all::net::handshake::a_lost_connect_request_is_recovered_by_the_server_timer`, \
                `empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_5_percent_loss`, \
                `empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_10_percent_loss` \
                (the login under loss, reordering and duplication, answered 2.5 s late)",
    },
    Divergence {
        id: "V269",
        kind: "fix",
        headline: "A wrong client version (or a shutdown before login) is refused in the form a \
                   client can read before connecting, so it shows the version dialog.",
        tests: "`empyrean-net::all::net::login_request::a_wrong_client_version_is_refused_in_the_form_a_client_reads_before_connecting`, \
                `empyrean-net::all::net::login_request::shutdown_disconnects_every_session`",
    },
    Divergence {
        id: "V270",
        kind: "fix",
        headline: "Every client header section is parsed and hashed, so an unexpected section no \
                   longer drops the whole packet.",
        tests: "`empyrean-net::all::net::optional_header_sections::an_echo_response_beside_an_ack_and_a_fragment_is_taken`, \
                `empyrean-net::all::net::optional_header_sections::a_net_error_disconnect_ends_the_session`, \
                `empyrean-net::all::net::optional_header_sections::every_client_sent_section_verifies_on_a_session`, \
                `empyrean-net::all::net::optional_header_sections::every_section_kind_the_shared_writer_builds_verifies_on_the_server`",
    },
    Divergence {
        id: "V271",
        kind: "fix",
        headline: "A message whose length is a multiple of 448 gets a full last fragment, so \
                   datagrams stay retail-sized.",
        tests: "`empyrean-net::all::net::timers_resend_and_routing::message_fragment_counts_and_tail_sizes`",
    },
    Divergence {
        id: "V272",
        kind: "fix",
        headline: "Damage and drain chat lines report the amount taken, not the amount rolled.",
        tests: "`empyrean-world::all::magic::spellcasting::a_drain_bolt_that_empties_the_pool_reports_what_it_took`",
    },
    Divergence {
        id: "V273",
        kind: "retail",
        headline: "Armour with no nether multiplier counts as 1.0 against nether damage, as \
                   retail's appraisals showed.",
        tests: "`empyrean-world::all::combat::creature_combat::armour_without_a_nether_multiplier_counts_as_one_against_nether`",
    },
    Divergence {
        id: "V274",
        kind: "retail",
        headline: "A member who left a locked fellowship can be recruited back for 15 minutes, as \
                   the lock message says, not 10.",
        tests: "`empyrean-world::all::social::fellowship::a_locked_fellowship_takes_back_only_recent_departures`",
    },
    Divergence {
        id: "V277",
        kind: "retail",
        headline: "A player's age updates every 4 to 6 seconds, drawn afresh each time, as retail \
                   sent them.",
        tests: "`empyrean-world::all::social::allegiance::allegiance_update_done_rides_the_members_own_age_update`, \
                `empyrean-testkit::all::login::enter_world::the_age_is_sent_every_four_to_six_seconds_from_the_first_heartbeat`",
    },
    Divergence {
        id: "V276",
        kind: "retail",
        headline: "Equal-power enchantments rank by start time, then the later entry; level-8 \
                   auras and set spells get no special key.",
        tests: "`empyrean-world::all::magic::enchantments::level_eight_aura_ties_follow_start_time`, \
                `empyrean-world::all::magic::enchantments::equal_power_cross_set_ties_choose_the_later_entry`, \
                `empyrean-entity::all::entity::enchantment_registry::equal_power_cross_set_tie_goes_to_the_later_entry`, \
                `empyrean-entity::all::entity::enchantment_registry::level_8_aura_self_spells_follow_the_generic_rule`",
    },
    Divergence {
        id: "V278",
        kind: "retail",
        headline: "A player forgets an object 21 seconds after it leaves view, and one returning \
                   after that is created afresh.",
        tests: "`empyrean-world::all::physics::server_physics::an_object_out_of_view_is_forgotten_at_21_seconds_not_before`, \
                `empyrean-world::all::physics::server_physics::an_object_back_in_view_is_taken_off_the_forget_queue`, \
                `empyrean-world::all::physics::server_physics::objects_leaving_view_are_queued_then_forgotten_after_21_seconds`",
    },
    Divergence {
        id: "V279",
        kind: "retail",
        headline: "The fellowship lock table is written in hash-bucket order, as retail wrote it.",
        tests: "`dereth-protocol::lib::social::tests::locks_are_written_in_bucket_order_and_held_order_within_a_bucket`, \
                `dereth-protocol::lib::social::tests::a_locked_full_update_from_the_retail_captures_round_trips`, \
                `empyrean-world::all::net::serialization::structures_match_aces_writers`",
    },
    Divergence {
        id: "V280",
        kind: "retail",
        headline: "A player's heartbeat comes every 4 to 6 seconds, and health regeneration and \
                   per-beat timers scale with the time since the last beat.",
        tests: "`empyrean-world::all::players::stats::a_players_heartbeat_comes_every_four_to_six_seconds`, \
                `empyrean-world::all::players::stats::a_players_health_step_scales_with_elapsed_and_stamina_and_mana_do_not`, \
                `empyrean-world::all::players::stats::a_players_average_regeneration_matches_aces_fixed_five_seconds`, \
                `empyrean-world::all::players::stats::a_players_per_beat_timers_track_real_elapsed_time`, \
                `empyrean-world::all::social::allegiance::allegiance_update_done_rides_the_members_own_age_update`, \
                `empyrean-testkit::all::login::enter_world::the_age_is_sent_every_four_to_six_seconds_from_the_first_heartbeat`; \
                `empyrean-world::all::players::stats::regeneration_ticks_match_ace` replays ACE's \
                vectors at 5 s elapsed",
    },
    Divergence {
        id: "V281",
        kind: "retail",
        headline: "The allegiance update request's on/off flag is honoured as the player's \
                   subscription to allegiance updates.",
        tests: "`empyrean-world::all::social::allegiance::the_ticks_allegiance_update_done_follows_the_members_subscription` \
                Superseded in part by V289: retail had no periodic AllegianceUpdate; a changed \
                view is sent on the tick in place of the Done",
    },
    Divergence {
        id: "V282",
        kind: "retail",
        headline: "The server re-sends the connect request every second until the client answers, \
                   and ignores repeated login requests.",
        tests: "`empyrean-net::all::net::handshake::the_connect_request_is_re_sent_every_second_until_the_connect_response`, \
                `empyrean-net::all::net::handshake::the_connect_request_re_sends_stop_at_the_auth_timeout`, \
                `empyrean-net::all::net::handshake::a_lost_connect_request_is_recovered_by_the_server_timer`, \
                `empyrean-net::all::net::session_lifecycle::a_repeated_login_request_does_not_abort_the_login`, \
                `empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_5_percent_loss`, \
                `empyrean-net::all::net::client_checksum_keys::login_and_play_complete_at_10_percent_loss`",
    },
    Divergence {
        id: "V283",
        kind: "retail",
        headline: "The server accepts client packets from sessions numbered 256 and above.",
        tests: "`empyrean-net::all::net::optional_header_sections::a_client_id_of_300_is_accepted_by_the_server` \
                (empyrean-net sections), \
                `dereth-transport::lib::wire::packet::tests::only_the_client_parser_limits_rec_id`, \
                `dereth-transport::lib::wire::header::tests::a_server_accepts_any_client_rec_id`, \
                `dereth-transport::lib::wire::header::tests::rec_id_must_fit_the_receiver_table` \
                (dereth-transport)",
    },
    Divergence {
        id: "V284",
        kind: "retail",
        headline: "A tell to a player who squelches the sender is echoed normally with no \"has \
                   you squelched\" notice.",
        tests: "`empyrean-world::all::social::chat::talk_direct_echo_is_withheld_from_a_gagged_sender_but_kept_for_a_squelched_one`, \
                `empyrean-world::all::social::chat::a_character_squelch_is_added_widened_narrowed_and_removed_with_aces_messages`, \
                `empyrean-world::all::social::chat::an_account_squelch_blocks_every_character_of_the_account`",
    },
    Divergence {
        id: "V285",
        kind: "retail",
        headline: "Allegiance pass-up from a vassal uses retail's formula, including time sworn, \
                   with no cap on loyalty.",
        tests: "`empyrean-world::all::social::allegiance::stargren_tithes_as_recorded` \
                (364,000,000 XP tithe 227,030,934), \
                `empyrean-world::all::social::allegiance::russet_tithes_as_recorded` (160,000 XP \
                tithe 80,618), \
                `empyrean-world::all::social::allegiance::effective_loyalty_rounds_to_nearest`, \
                `empyrean-world::all::social::allegiance::effective_loyalty_is_not_capped`, \
                `empyrean-world::all::social::allegiance::pass_through_is_five_and_a_half_percent_of_effective_loyalty`, \
                `empyrean-world::all::social::allegiance::the_chain_passes_through_at_the_retail_rate`, \
                `empyrean-world::all::social::allegiance::the_hierarchy_record_carries_the_times_sworn`, \
                `empyrean-world::all::social::allegiance::do_pass_xp_matches_ace` (ACE's recorded \
                vassal tithe kept as the record on the shared direct step), \
                `empyrean-testkit::all::social::allegiance::swear_pass_xp_relog_and_break` \
                (empyrean-testkit: the stamps saved, the record's age after a relog)",
    },
    Divergence {
        id: "V286",
        kind: "retail",
        headline: "Object updates and deletes go to every player in the object's landblock and \
                   its neighbours, as retail broadcast them; in a dungeon or a cellar only to \
                   players who can see its room. A teleport's position also reaches the players \
                   around its destination.",
        tests: "`empyrean-world::all::physics::server_physics::an_update_reaches_every_player_in_the_3x3_landblocks_known_or_not`, \
                `empyrean-world::all::physics::server_physics::a_create_broadcast_stays_with_the_players_who_know_the_object`, \
                `empyrean-world::all::physics::server_physics::a_delete_reaches_players_in_the_reach_who_never_knew_or_forgot_the_object`, \
                `empyrean-world::all::physics::server_physics::a_door_opened_out_of_sight_in_a_dungeon_is_not_told_to_the_player`, \
                `empyrean-world::all::physics::server_physics::a_door_opened_while_the_player_was_out_of_its_sight_is_told_as_they_come_back`, \
                `empyrean-world::all::physics::server_physics::an_object_that_walks_out_of_sight_in_a_dungeon_is_followed_one_position_further`, \
                `empyrean-world::all::physics::server_physics::a_delete_in_a_dungeon_reaches_a_player_who_still_knows_the_object`, \
                `empyrean-world::all::physics::server_physics::a_cellar_and_the_land_above_it_are_not_told_of_each_other`, \
                `empyrean-world::all::physics::server_physics::a_ranged_motion_broadcast_reaches_players_in_range_who_do_not_know_the_object`, \
                `empyrean-world::all::physics::server_physics::a_ranged_broadcast_goes_to_the_known_players_within_range`, \
                `empyrean-world::all::physics::server_physics::a_ranged_broadcast_does_not_reach_a_player_in_range_who_was_never_sent_the_speaker`, \
                `empyrean-testkit::all::movement::player_movement::a_teleporter_reaches_a_watcher_who_went_ahead_at_its_destination`; \
                re-pinned: \
                `empyrean-testkit::all::objects::object_tracking::visibility::a_player_who_forgot_the_object_still_gets_its_delete`",
    },
    Divergence {
        id: "V287",
        kind: "retail",
        headline: "A player is created the objects in a round window of outdoor cells around them \
                   (and in the rooms they can see), as retail decides. One still known on a \
                   return is not created again; the player is sent the updates they missed.",
        tests: "`empyrean-world::all::physics::server_physics::the_outdoor_create_set_is_the_round_cell_window_across_landblock_edges`, \
                `empyrean-world::all::physics::server_physics::rooms_seen_outside_are_created_at_landblock_reach_with_the_diagonal_near_side_test`, \
                `empyrean-world::all::physics::server_physics::cellars_and_dungeons_follow_the_visible_cell_list`, \
                `empyrean-world::all::physics::server_physics::an_object_in_the_window_beyond_112_5_m_is_created`, \
                `empyrean-world::all::physics::server_physics::an_object_walking_into_a_standing_players_window_is_created`, \
                `empyrean-world::all::physics::server_physics::a_monster_outside_the_window_still_targets_and_is_in_the_players_view`, \
                `empyrean-world::all::physics::server_physics::a_player_who_follows_another_is_sent_the_state_they_took_on_while_apart`, \
                `empyrean-world::all::physics::server_physics::an_update_missed_of_an_object_since_forgotten_is_not_sent_beside_its_create`; \
                re-pinned: \
                `empyrean-world::all::physics::server_physics::a_player_sees_objects_in_ace_order_and_the_clamp_holds_back_far_ones` \
                (2 creates, was 3), empyrean-testkit \
                `empyrean-testkit::all::world::teleport_arrival::*` (expected_in_view is the \
                create set, departures by the known objects; real-content, not run here: no \
                world.pack)",
    },
    Divergence {
        id: "V288",
        kind: "retail",
        headline: "A client's request to redescribe an object it knows is answered with a fresh \
                   create message, as retail answered.",
        tests: "`empyrean-world::all::physics::server_physics::a_known_object_is_answered_with_a_create_to_the_asker_only`, \
                `empyrean-world::all::physics::server_physics::an_object_never_sent_is_not_answered_even_in_the_players_landblock`, \
                `empyrean-world::all::physics::server_physics::a_forgotten_object_is_not_answered`, \
                `empyrean-world::all::physics::server_physics::held_contained_wielded_and_traded_items_are_answered` \
                (empyrean-world `empyrean-world::all::physics::*`), \
                `empyrean-testkit::all::login::enter_world::asking_for_a_known_object_brings_its_create_back` \
                (empyrean-testkit `empyrean-testkit::all::login::enter_world::*`: the wire round \
                trip through the test client)",
    },
    Divergence {
        id: "V289",
        kind: "retail",
        headline: "A changed allegiance view is sent as an allegiance update on the heartbeat, in \
                   place of the update-done.",
        tests: "`empyrean-world::all::social::allegiance::a_subscribed_members_changed_view_replaces_the_ticks_done_with_the_update`, \
                `empyrean-world::all::social::allegiance::an_unsubscribed_member_is_pushed_changes_off_the_tick_at_most_every_30_s`, \
                `empyrean-world::all::social::allegiance::an_unnamed_allegiances_name_time_is_the_current_time` \
                An unnamed allegiance also sends an empty name, as retail did (ACE sent the \
                monarch's); the client only stores the field",
    },
    Divergence {
        id: "V290",
        kind: "fix",
        headline: "A client's dat iteration list is read as the client writes it, and a file of \
                   unknown type no longer ends the session.",
        tests: "empyrean-world \
                `empyrean-world::all::net::ddd::the_iteration_list_is_read_as_the_client_writes_it`, \
                `empyrean-world::all::net::ddd::the_iteration_file_is_sent_with_the_type_the_client_gives_it`, \
                `empyrean-world::all::net::ddd::get_missing_iterations_and_begin_ddd_match_ace`, \
                `empyrean-world::all::net::ddd::a_skinned_body_is_sent_as_a_render_mesh_without_an_unknown_type_line`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::dat_patching::a_client_with_only_the_latest_iteration_is_patched_to_the_end`, \
                `empyrean-testkit::all::login::dat_patching::a_client_with_only_the_latest_iteration_is_booted_when_patching_is_off`; \
                dereth-client \
                `dereth-client::dat::net::dat_patch_apply::the_servers_iteration_list_counts_as_delivered_and_is_not_written`.",
    },
    Divergence {
        id: "V291",
        kind: "fix",
        headline: "Treasure carried in a creature's inventory leaves it before going onto the \
                   corpse, so looted items stay live.",
        tests: "`empyrean-world::all::content::loot::world_treasure::inventory_treasure_moves_to_the_corpse_and_outlives_the_creature` \
                (unit), \
                `empyrean-world::all::content::loot::retail_creature_loot::inventory_treasure_creatures_leave_live_loot_on_their_corpses` \
                (real content, the five weenies); both failed before the fix (the corpse's items \
                were destroyed)",
    },
    Divergence {
        id: "V292",
        kind: "fix",
        headline: "Gear Knights and Tumeroks trained in Light Weapons get their starting training \
                   weapon.",
        tests: "`empyrean-world::all::players::chargen::the_starter_gear_table_is_what_aces_deserializer_builds`",
    },
    Divergence {
        id: "V293",
        kind: "retail",
        headline: "Attack notifications carry eight-byte conditions, as both ACE and retail send \
                   them.",
        tests: "",
    },
    Divergence {
        id: "V294",
        kind: "retail",
        headline: "The contract tracker message is padded to retail's 48 bytes with zeros.",
        tests: "",
    },
    Divergence {
        id: "V295",
        kind: "fix",
        headline: "The account's house is found with the same owner lookup the login uses.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::housing::housing::an_alt_recalls_to_the_account_house` \
                (an alt recalls to the account's house after a normal login; with its slot \
                emptied the lookup still finds the house, which failed before the fix; with \
                house_per_char on, none; an account with no house, none)",
    },
    Divergence {
        id: "V296",
        kind: "retail",
        headline: "Giving or trading a unique the receiver cannot hold gets the client's own \
                   \"You cannot pick up more of that item!\" error.",
        tests: "`empyrean-world::all::inventory::trade::add_to_trade_refuses_summoned_pets_uniques_and_missing_items`",
    },
    Divergence {
        id: "V297",
        kind: "fix",
        headline: "Awarding skill points raises the skill by that many ranks.",
        tests: "`empyrean-world::all::content::emotes::award_skill_points_raises_the_skill_by_that_many_ranks`",
    },
    Divergence {
        id: "V298",
        kind: "fix",
        headline: "A turned portal with a relative destination sends players out with the \
                   destination's whole rotation.",
        tests: "`empyrean-world::all::world::landblocks::a_turned_portal_takes_its_relative_destinations_whole_rotation`",
    },
    Divergence {
        id: "V299",
        kind: "retail",
        headline: "Allegiance pass-up to a patron uses retail's formula, so the patron's share \
                   grows with its vassals' time sworn.",
        tests: "`empyrean-world::all::social::allegiance::effective_leadership_fits_the_recorded_sessions` \
                (13 patrons, e.g. Ferah Palacost L 240 -> E 321, Celeth L 145 -> E 177), \
                `empyrean-world::all::social::allegiance::effective_leadership_is_not_capped` \
                (Archie Summons L 448 -> E 515; 8 vassals count as 4), \
                `empyrean-world::all::social::allegiance::the_patron_gain_rounds_from_the_tithe` \
                (12 single tithes to the unit, e.g. R(321) x 6,153 = 4,604), \
                `empyrean-world::all::social::allegiance::cheleth_passes_through_per_event` \
                (received 4,384,998 + 4,631,968, tithed 97,141 at Loyalty E 57), \
                `empyrean-world::all::social::allegiance::the_chain_passes_through_at_the_retail_rate`, \
                `empyrean-world::all::social::allegiance::do_pass_xp_matches_ace`",
    },
    Divergence {
        id: "V300",
        kind: "retail",
        headline: "The jump action is read in the client's 56-byte layout.",
        tests: "`empyrean-world::all::net::action_decode::a_jump_reads_the_clients_56_byte_pack_and_nothing_after_it` \
                (the 56-byte body decodes extent, velocity, position and sequences, ends exactly \
                at the body's end, and the dispatch makes that one read)",
    },
    Divergence {
        id: "V301",
        kind: "retail",
        headline: "Retired: ACE now does what the client does here, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V302",
        kind: "retail",
        headline: "Turbine chat reads the client's packed character count, including its \
                   four-byte form.",
        tests: "`empyrean-world::all::social::chat::the_turbine_chat_length_reads_the_clients_packed_form` \
                (0, 0x7F, 0x80, 0x3FFF, 0x4000, 0x4001, 0x12345 against dereth-protocol's \
                writer), \
                `empyrean-world::all::social::chat::a_general_message_of_0x4000_characters_or_more_reads_whole`",
    },
    Divergence {
        id: "V303",
        kind: "retail",
        headline: "The login request's \"account to log in as\" is read only when its flag is set.",
        tests: "empyrean-net \
                `empyrean-net::all::net::login_request::account_to_login_as_is_read_only_when_the_flag_says_it_is_there` \
                (without the flag and the field the request parses; with both, the field is read \
                and the password still reads right)",
    },
    Divergence {
        id: "V304",
        kind: "fix",
        headline: "Deleting a character the client cannot find in its list is refused instead of \
                   going unanswered.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::login::account_login::a_delete_of_a_slot_outside_the_list_is_refused` \
                (slot -1: the CharacterError Delete and nothing else; no character marked)",
    },
    Divergence {
        id: "V305",
        kind: "fix",
        headline: "A new object's physics body takes the weenie's stored state bits (missile, \
                   align-path, cloaked and the rest), and a static weenie gets a static body.",
        tests: "`empyrean-world::all::physics::server_physics::body_state::a_new_body_gets_the_calculated_physics_state`",
    },
    Divergence {
        id: "V306",
        kind: "retail",
        headline: "An en passant capture is reported to the mover as en passant.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::games::chess::an_en_passant_capture_is_reported_as_en_passant`, \
                `empyrean-testkit::all::games::chess::blacks_en_passant_capture_is_reported_as_en_passant`",
    },
    Divergence {
        id: "V308",
        kind: "fix",
        headline: "A monster past 112.5 m targets a player that already knows it.",
        tests: "`empyrean-world::all::physics::server_physics::past_the_initial_clamp_a_monster_targets_only_a_player_that_knows_it`",
    },
    Divergence {
        id: "V309",
        kind: "fix",
        headline: "A player's first legacy chess game is counted.",
        tests: "`empyrean-world::all::content::chess::lifecycle::a_legacy_game_counts_a_first_game_as_lost`",
    },
    Divergence {
        id: "V310",
        kind: "retail",
        headline: "Cylinder distance is the shared crate's, so a body directly below another on a \
                   ledge is the gap away, not touching.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_monster_directly_below_a_player_on_a_ledge_is_the_gap_away`, \
                `empyrean-world::all::monsters::monster_ai::cylinder_distance_is_the_shared_crates`",
    },
    Divergence {
        id: "V311",
        kind: "retail",
        headline: "Chess follows the client's rules: illegal moves are refused as the client \
                   refuses them, checkmate ends the game, and the AI plays for its own side.",
        tests: "empyrean-world \
                `empyrean-world::all::content::chess::the_fools_mate_is_checkmate`, \
                `empyrean-world::all::content::chess::castling_through_an_attacked_empty_square_is_refused`, \
                `empyrean-world::all::content::chess::castling_rights_follow_the_rooks`, \
                `empyrean-world::all::content::chess::undo_puts_back_the_side_to_move_the_castling_rights_and_a_promoted_pawn`, \
                `empyrean-world::all::content::chess::an_ai_playing_white_takes_a_free_queen`, \
                `empyrean-world::all::content::chess::the_ai_plays_only_the_clients_legal_moves` \
                (both sides against the client's rules at every ply); the ACE replays \
                `empyrean-world::all::content::chess::chess_logic_games_replay_ace`, \
                `empyrean-world::all::content::chess::chess_logic_games_directed_replay_ace`, \
                `empyrean-world::all::content::chess::chess_logic_scripted_replay_ace` (ACE's \
                record while it agrees with the client's rules, the client's rules at every ply) \
                and \
                `empyrean-world::all::content::chess::chess_ai_complex_and_minimax_on_aces_positions`; \
                empyrean-testkit \
                `empyrean-testkit::all::games::chess::two_players_play_the_fools_mate_and_the_game_ends_in_checkmate`, \
                `empyrean-testkit::all::games::chess::an_illegal_move_is_refused_with_the_clients_reason`",
    },
    Divergence {
        id: "V312",
        kind: "retail",
        headline: "`/age` answers in retail's form: months, days, hours, minutes and always \
                   seconds.",
        tests: "`empyrean-world::all::net::dispatch::calculate_age_message_is_retails` (every \
                full answer quoted from the captures, at the seconds it spells out), \
                `empyrean-world::all::players::character_options_and_queries::requests::query_age_answers_with_the_age`",
    },
    Divergence {
        id: "V313",
        kind: "retail",
        headline: "Nine ring, wave and bomb weenies, and a few other projectiles, fly in retail's \
                   physics state; the content is corrected as it is read.",
        tests: "`empyrean-world::all::magic::spellcasting::a_wave_piece_flies_in_retails_live_state`, \
                `empyrean-world::all::magic::spellcasting::dark_vortex_and_lightning_volley_fly_as_on_retail`, \
                `empyrean-world::all::magic::spellcasting::the_nether_projectiles_have_retails_gravity`, \
                `empyrean-content::lib::corrections::tests::*`; real content: \
                `empyrean-world::all::physics::server_physics::retail_projectiles::launched_projectiles_carry_retails_in_flight_state`",
    },
    Divergence {
        id: "V314",
        kind: "retail",
        headline: "A spell projectile keeps the align-path and scripted-collision bits its weenie \
                   stores for flight, as retail flew them.",
        tests: "`empyrean-world::all::magic::spellcasting::a_ring_piece_keeps_its_stored_scripted_collision`, \
                `empyrean-world::all::magic::spellcasting::a_projectile_stored_without_align_path_keeps_it_off`; \
                real content: \
                `empyrean-world::all::physics::server_physics::retail_projectiles::launched_projectiles_carry_retails_in_flight_state`",
    },
    Divergence {
        id: "V315",
        kind: "fix",
        headline: "Buying or selling is refused when the vendor is closed, out of reach, or \
                   outside its value range.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::inventory::vendors::a_vendor_out_of_reach_closed_or_out_of_its_value_range_is_refused`",
    },
    Divergence {
        id: "V316",
        kind: "fix",
        headline: "A monster's item that cannot be worn goes back into its inventory, so it \
                   reaches the corpse.",
        tests: "`empyrean-world::all::inventory::containers::a_monsters_armor_that_cannot_be_worn_stays_in_its_inventory`",
    },
    Divergence {
        id: "V317",
        kind: "fix",
        headline: "Retired: ACE has since fixed the same defect, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V318",
        kind: "fix",
        headline: "Rotating to face an object on exactly the same spot keeps the rotation instead \
                   of making it NaN.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::inventory::trade::opening_a_trade_on_the_partners_exact_spot_keeps_the_rotation`",
    },
    Divergence {
        id: "V319",
        kind: "fix",
        headline: "Chat listen filters and disable switches apply to the room the message goes \
                   to, and an Olthoi player leaving the Olthoi channel is told.",
        tests: "`empyrean-world::all::social::chat::a_by_name_request_is_routed_by_its_chat_type`, \
                `empyrean-world::all::social::chat::an_olthoi_player_is_told_it_left_the_olthoi_channel`",
    },
    Divergence {
        id: "V320",
        kind: "fix",
        headline: "Squelching a character already squelched through an account squelch keeps the \
                   account squelch, and a one-channel unsquelch is saved.",
        tests: "`empyrean-world::all::social::chat::an_account_squelch_blocks_every_character_of_the_account`, \
                `empyrean-world::all::social::chat::a_character_squelch_is_added_widened_narrowed_and_removed_with_aces_messages`",
    },
    Divergence {
        id: "V321",
        kind: "fix",
        headline: "The resend cache's age wraps by a full 65,536 seconds.",
        tests: "empyrean-net \
                `empyrean-net::all::net::timers_resend_and_routing::the_resend_cache_age_wraps_by_a_full_turn`",
    },
    Divergence {
        id: "V322",
        kind: "fix",
        headline: "A deleted guest is left out of a house's access list, and revoking an offline \
                   player's permission is answered.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::housing::housing::a_deleted_guest_is_left_out_of_the_access_list`, \
                `empyrean-world::all::players::death_xp::revoking_a_permit_of_a_player_not_online_is_answered`",
    },
    Divergence {
        id: "V323",
        kind: "fix",
        headline: "A blow or death that lands after a player's logoff save is still saved.",
        tests: "`empyrean-world::all::world::object_lifetime::lifetime::release_hands_the_offline_player_the_players_final_biota`",
    },
    Divergence {
        id: "V324",
        kind: "retail",
        headline: "The shared physics treats a restricted cell with no gate keeper as closed \
                   without running the restriction handler, as the client does.",
        tests: "dereth-physics \
                `dereth-physics::cpu::host::host_seams::an_absent_gate_keeper_closes_the_cell_without_the_restriction_handler`",
    },
    Divergence {
        id: "V325",
        kind: "fix",
        headline: "A target that has logged off is no target: a spell launches forward with no \
                   target and a missile is not fired.",
        tests: "empyrean-world \
                `empyrean-world::all::monsters::monster_ai::a_missile_monster_does_not_shoot_at_a_target_that_left_the_world`, \
                `empyrean-world::all::monsters::monster_ai::a_missile_monster_does_not_release_at_a_target_that_left_during_the_windup`; \
                empyrean-testkit \
                `empyrean-testkit::all::combat::player_combat::no_arrow_is_fired_at_a_target_that_left_the_world_during_the_windup`, \
                `empyrean-testkit::all::magic::war_bolt::a_bolt_at_a_logged_off_player_flies_straight_ahead`, \
                `empyrean-testkit::all::combat::logged_off_targets::a_missile_at_a_logged_off_player_aims_at_the_bodys_cell_zero_frame`",
    },
    Divergence {
        id: "V326",
        kind: "retail",
        headline: "The shared chess rules follow the retail client's order of refusals, its \
                   checkmate search and its en passant tests.",
        tests: "dereth-rules \
                `dereth-rules::lib::chess::tests::castling_refusals_come_in_the_clients_order`, \
                `dereth-rules::lib::chess::tests::the_clients_refusal_codes_for_a_move_a_piece_cannot_make`, \
                `dereth-rules::lib::chess::tests::an_en_passant_capture_that_opens_the_kings_rank_is_a_self_check`, \
                `dereth-rules::lib::chess::tests::a_check_only_an_en_passant_capture_answers_is_checkmate`, \
                `dereth-rules::lib::chess::tests::a_check_is_answered_by_a_block_a_capture_or_a_step`; \
                dereth-client-model \
                `dereth-client-model::lib::minigame::tests::a_promotion_keeps_the_pawns_check_bits_and_adds_the_queens`; \
                empyrean-world \
                `empyrean-world::all::content::chess::castling_rights_follow_the_rooks` (a castle \
                towards an opponent's bishop on the rook's corner: BadMoveWouldCollide); \
                empyrean-testkit \
                `empyrean-testkit::all::games::chess::an_illegal_move_is_refused_with_the_clients_reason` \
                (BadMoveDirection)",
    },
    Divergence {
        id: "V327",
        kind: "retail",
        headline: "The fletching item-type bit is the client's 0x1000000, and eight weenies take \
                   the item type retail sent.",
        tests: "empyrean-entity \
                `empyrean-entity::all::shared::shared_sets::item_type_matches_the_rules_item_type` \
                (no difference left), \
                `empyrean-entity::all::entity::enum_vectors::enum_alias_order_and_names_match_dotnet`; \
                empyrean-command \
                `empyrean-command::all::commands::developer_commands::echoflags_matches_ace`; \
                empyrean-content \
                `empyrean-content::lib::corrections::tests::the_brewmasters_pieces_and_two_neighbours_read_with_retails_item_type`; \
                empyrean-world \
                `empyrean-world::all::players::death_xp::death_items_sort_halve_and_draw_in_aces_order`, \
                real content \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::corrected_items_are_created_with_retails_item_type`",
    },
    Divergence {
        id: "V330",
        kind: "fix",
        headline: "With `persist_movement` on, a motion in an unchanged stance keeps the previous \
                   sidestep and turn.",
        tests: "`empyrean-world::all::combat::creature_combat::persisted_movement_keeps_the_sidestep_and_turn_when_the_stance_is_unchanged`",
    },
    Divergence {
        id: "V331",
        kind: "retail",
        headline: "Target-selection and combat eat and drink motion commands use the final \
                   client's numbering.",
        tests: "empyrean-entity \
                `empyrean-entity::all::shared::shared_equality::motion_command_names_and_values_match_the_client_table` \
                (every name both sides share has the client's id), \
                `empyrean-entity::all::shared::shared_sets::motion_command_matches_the_client_table` \
                (only Invalid differs); empyrean-world \
                `empyrean-world::all::net::serialization::a_motion_items_raw_index_reads_as_the_clients_command`",
    },
    Divergence {
        id: "V332",
        kind: "fix",
        headline: "The server's own movement simulation runs a player at their encumbered run \
                   rate.",
        tests: "`empyrean-world::all::players::stats_in_the_world::inq_run_rate_applies_the_players_burden_as_get_run_rate_does`",
    },
    Divergence {
        id: "V333",
        kind: "retail",
        headline: "`/birth` prints US Eastern time with the 2007 daylight-saving rule, whatever \
                   the host's zone.",
        tests: "`empyrean-world::all::players::character_options_and_queries::requests::query_birth_prints_us_eastern_with_the_2007_dst_rule_for_every_year` \
                (every quoted answer, the four gap births, the changeover hours), \
                `empyrean-world::all::players::character_options_and_queries::requests::query_birth_answers_with_the_date_of_birth`",
    },
    Divergence {
        id: "V334",
        kind: "retail",
        headline: "A house's restriction effect is sent as the description's script and no object \
                   sends its default script there.",
        tests: "empyrean-world \
                `empyrean-world::all::net::serialization::the_descriptions_script_is_data_id_44_and_the_default_script_data_id_30`, \
                `empyrean-world::all::content::housing::a_houses_create_object_carries_its_restriction_effect_as_the_description_script`, \
                `empyrean-world::all::net::serialization::object_descriptions_match_aces_writers` \
                (transformed), real content \
                `empyrean-world::all::net::public_description_mirror::the_servers_create_object_description_against_the_clients_property_mirror` \
                (the data-id-44 category gone)",
    },
    Divergence {
        id: "V335",
        kind: "retail",
        headline: "Nalicana (wcid 43398) has retail's icon.",
        tests: "empyrean-content \
                `empyrean-content::lib::corrections::tests::nalicana_reads_with_retails_icon`; \
                real content `empyrean-world::all::content::world_pack_corrections::*` (every \
                correction matches the pack)",
    },
    Divergence {
        id: "V336",
        kind: "retail",
        headline: "A ranged monster out of range runs a random distance towards its target and \
                   attacks from there, as retail's did; it is a server option, on by default.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_missile_monster_beyond_its_range_closes_to_a_drawn_distance_and_shoots`, \
                `empyrean-world::all::monsters::monster_ai::a_caster_beyond_its_spell_range_closes_to_a_drawn_distance_and_casts`, \
                `empyrean-world::all::monsters::monster_ai::with_the_option_on_a_melee_monster_still_chases_stickily`, \
                `empyrean-world::all::monsters::monster_ai::spell_range_is_uncapped_with_the_option_and_capped_at_seventy_five_without`, \
                `empyrean-world::all::monsters::monster_ai::a_missile_monster_keeps_its_range_turns_and_shoots` \
                (within range: no move); option off: \
                `empyrean-world::all::monsters::monster_ai::with_the_option_off_a_missile_monster_beyond_its_range_switches_to_melee`, \
                `empyrean-world::all::monsters::monster_ai::with_the_option_off_a_caster_beyond_its_spell_range_chases_stickily`; \
                `empyrean-world::all::world::server_properties::default_tables_match_aces_in_order_with_descriptions` \
                (the added option after ACE's)",
    },
    Divergence {
        id: "V337",
        kind: "retail",
        headline: "Default physics scripts stored in the old numbering are shifted to the \
                   end-of-retail numbering when weenies are read.",
        tests: "empyrean-content \
                `empyrean-content::lib::corrections::tests::the_play_script_shift_rule_reads_retails_default_script`, \
                `empyrean-content::lib::corrections::tests::the_play_script_shift_rule_keeps_to_what_was_observed`; \
                real content \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::every_recorded_script_shift_is_read_without_changing_the_pack` \
                (the 132, and the finding's wcids)",
    },
    Divergence {
        id: "V338",
        kind: "retail",
        headline: "Four emote motions stored in the old numbering are shifted to the \
                   end-of-retail numbering, and nine monsters' taunt plays retail's level-up \
                   script.",
        tests: "empyrean-content \
                `empyrean-content::lib::corrections::tests::the_emote_motion_rule_reads_retails_command`, \
                `empyrean-content::lib::corrections::tests::the_emote_motion_rule_covers_a_style_and_counts_what_it_changes`, \
                `empyrean-content::lib::corrections::tests::the_taunt_scripts_read_with_retails_level_up`, \
                `empyrean-content::lib::corrections::tests::a_taunt_entry_is_stale_when_its_action_changed_or_is_gone`; \
                empyrean-world \
                `empyrean-world::all::movement::turning_and_position_broadcast::a_corrected_emote_motion_is_the_command_broadcast`; \
                real content \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::every_recorded_emote_correction_is_applied_and_other_fields_are_preserved` \
                (the 4 values, the 9 entries, the unchanged rows and data id 44)",
    },
    Divergence {
        id: "V339",
        kind: "brand",
        headline: "Player-visible text that named ACE (the login welcome, the dat warnings, the \
                   help texts, the version line) names Empyrean and dereth.network.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::net::small_handlers_in_world::friends_old_and_server_version_answer_with_a_line` \
                (welcome, FriendsOld, version line), \
                `empyrean-testkit::all::login::dat_patching::a_client_missing_iterations_is_booted_when_patching_is_off`, \
                `empyrean-testkit::all::login::dat_patching::a_client_with_newer_dats_is_booted`, \
                `empyrean-testkit::all::commands::advocate_account_help_commands_in_chat::a_player_reads_the_help`, \
                `empyrean-testkit::all::commands::player_commands_in_chat::player_commands_in_chat_get_aces_replies`; \
                empyrean-command \
                `empyrean-command::all::commands::account_advocate_help_commands::acehelp_from_the_console_matches_ace`, \
                `empyrean-command::all::commands::account_advocate_help_commands::acecommands_from_the_console_matches_ace` \
                and empyrean-world \
                `empyrean-world::all::world::server_properties::default_tables_match_aces_in_order_with_descriptions`, \
                `empyrean-world::all::world::server_properties::cache_script_matches_ace_through_list_properties` \
                (ACE's vectors through empyrean_common::vectors::brand_ruled; empyrean-common \
                `empyrean-common::all::dotnet::net10_vectors::brand_rules_each_hit_a_vector`). \
                Not covered: the boot reason and the skill-content message (text only)",
    },
    Divergence {
        id: "V340",
        kind: "fix",
        headline: "The corpse limit no longer fails a death when no corpse can be shortened.",
        tests: "`empyrean-world::all::players::death_xp::corpse_limit::a_corpse_over_the_limit_is_added_when_none_can_be_shortened`",
    },
    Divergence {
        id: "V341",
        kind: "fix",
        headline: "A yes/no emote that cannot ask runs its failure branch, and an object with no \
                   activation text says nothing and carries on.",
        tests: "`empyrean-world::all::content::emotes::activation_failures::a_yes_no_question_that_cannot_be_sent_runs_the_failure_set`, \
                `empyrean-world::all::content::emotes::activation_failures::talk_without_activation_talk_says_nothing`",
    },
    Divergence {
        id: "V342",
        kind: "fix",
        headline: "An attribute transfer refusal names the right attribute, a hotspot draws its \
                   cycle time once, and a refused book edit is reported as refused.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::interactions::augmentation_devices::devices::an_attribute_transfer_device_refusal_names_the_attribute_at_its_maximum`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_draws_its_cycle_time_once_when_touched`, \
                empyrean-testkit \
                `empyrean-testkit::all::interactions::world_object_uses::uses::a_player_writes_reads_and_deletes_book_pages`",
    },
    Divergence {
        id: "V343",
        kind: "fix",
        headline: "A saved object is not saved again until it changes.",
        tests: "`empyrean-world::all::persistence::saves_and_logout::save_biota_writes_the_cached_positions_stamps_the_save_and_snapshots_the_biota`",
    },
    Divergence {
        id: "V344",
        kind: "fix",
        headline: "The pending-shutdown notice puts separators only between parts that are there.",
        tests: "`empyrean-world::all::world::world_loop::shutdown_notice_text_separates_only_the_parts_that_are_there`",
    },
    Divergence {
        id: "V345",
        kind: "fix",
        headline: "The `cloak_min_proc` setting is read under the name it is registered with.",
        tests: "`empyrean-world::all::combat::creature_combat::cloak_proc_floor::the_cloak_min_proc_setting_is_the_floor_of_the_proc_chance`",
    },
    Divergence {
        id: "V350",
        kind: "retail",
        headline: "Retired: ACE now does what the client does here, so the code is a plain port \
                   again.",
        tests: "",
    },
    Divergence {
        id: "V351",
        kind: "retail",
        headline: "Vendor buy and sell requests are read in the client's layout.",
        tests: "`empyrean-world::all::net::dispatch::buy_and_sell_read_the_clients_layout`",
    },
    Divergence {
        id: "V352",
        kind: "retail",
        headline: "Animation and attack-frame timings are the client's playback times.",
        tests: "`empyrean-world::all::physics::server_physics::motion::*`, dereth-animation \
                `dereth-animation::lib::seq::update::tests::play_time_and_fired_frames_match_the_update_loop`",
    },
    Divergence {
        id: "V360",
        kind: "fix",
        headline: "`/faction` sends its private updates to the player alone.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::developer_commands_in_chat::faction_sends_its_private_updates_to_the_player_alone`",
    },
    Divergence {
        id: "V361",
        kind: "fix",
        headline: "Command parsing handles an unclosed quote, sudo of raw commands and hex player \
                   ids correctly.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::command_parsing::parse_command_matches_ace` \
                (ACE's vectors, the fixed cases checked as ACE's less the repeated words), \
                `empyrean-command::all::commands::command_manager::resolve_finds_online_players_and_cuts_at_either_iid`; \
                empyrean-testkit \
                `empyrean-testkit::all::commands::player_commands_in_chat::a_sudoed_raw_command_gets_its_raw_line`",
    },
    Divergence {
        id: "V362",
        kind: "fix",
        headline: "Several admin and developer commands do what their messages say instead of \
                   throwing or printing the wrong value.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::developer_commands_in_chat::admin_command_fall_throughs_and_wrong_messages_are_fixed` \
                (delete, regen, monsterspell, de_n, modifyvital, vendordump), \
                `empyrean-testkit::all::commands::developer_commands_in_chat::telexyz_setposition_teletype_and_teledungeon`, \
                `empyrean-testkit::all::commands::admin_commands_in_chat::an_admin_teleports_to_a_player_and_to_a_named_location` \
                (telepoi list); empyrean-command \
                `empyrean-command::all::commands::admin_commands::an_event_that_cannot_start_says_so_on_the_console`, \
                `empyrean-command::all::commands::account_advocate_help_commands::bestow_name_parsing_matches_ace` \
                (ACE's vectors, the name now the words before the level). Not covered by a test: \
                fumble (an adjacent landblock), qst fellow list (a fellowship), rename (a \
                character missing from its account), contract (a contract table in the dats)",
    },
    Divergence {
        id: "V363",
        kind: "fix",
        headline: "`set-characteraccess` works, a forced delete of an online character reports \
                   success, and dat exports stop after printing their usage.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::fix_and_account_commands::set_characteraccess_sets_the_characters_permission_flags`, \
                `empyrean-command::all::commands::admin_commands::a_dat_export_with_the_wrong_parameter_count_prints_its_usage_and_stops`; \
                empyrean-testkit \
                `empyrean-testkit::all::commands::advocate_account_help_commands_in_chat::an_admin_deletes_an_online_character`",
    },
    Divergence {
        id: "V364",
        kind: "fix",
        headline: "The content authoring commands' export and import defects (folder renames, \
                   missing fields, NULL splices) are fixed.",
        tests: "empyrean-content's ACE vector suites \
                (`empyrean-content::all::export::export_sql::*`, \
                `empyrean-content::all::export::export_sql_unused_writers::*`, \
                `empyrean-import::all::import::import_json::*`, \
                `empyrean-content::all::export::export_json::*`, \
                `empyrean-import::all::import::patch_applier::*`) now accept exactly these \
                differences from ACE's output (as_ace_wrote, the named cases), and \
                `empyrean-content::all::export::export_sql_unused_writers::null_fields_are_filled_outside_strings_and_comments_only`, \
                `empyrean-content::all::export::export_sql_unused_writers::a_characters_gameplay_options_are_written_as_a_binary_literal`; \
                empyrean-command \
                `empyrean-command::all::commands::account_advocate_help_commands::content_folders_swap_only_their_own_level`, \
                `empyrean-command::all::commands::account_advocate_help_commands::a_sql_file_type_is_read_past_blank_lines`",
    },
    Divergence {
        id: "V365",
        kind: "fix",
        headline: "Several operator fix commands, `/reportbug`'s trim and the orphan purge do \
                   what they say.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::fix_and_account_commands::verify_attributes_renews_the_free_reset_only_for_a_redistributed_player`, \
                `empyrean-command::all::commands::fix_and_account_commands::verify_clothing_wield_level_fixes_an_item_with_some_of_the_rows`, \
                `empyrean-command::all::commands::fix_and_account_commands::database_queue_info_and_the_perf_test_report_from_the_console`, \
                `empyrean-command::all::persistence::shard_offline_tools::purge_orphaned_biotas_purges_each_kind_of_orphan`; \
                empyrean-testkit \
                `empyrean-testkit::all::commands::player_commands_in_chat::reportbug_builds_aces_url` \
                (ACE's handler called directly, since Empyrean's reportbug replaced it in the \
                table, V367). **Converged with upstream** for the reportbug trim: ACE fixed the \
                same at e0f9ce83.",
    },
    Divergence {
        id: "V366",
        kind: "brand",
        headline: "IOUs are signed Empyrean, and IOUs signed ACEmulator still redeem.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::developer_commands_in_chat::inventory_commands_create_items_in_the_pack` \
                (the signature, and both authors accepted, others not)",
    },
    Divergence {
        id: "V367",
        kind: "brand",
        headline: "`/reportbug` shows the Dereth issue tracker's address and sends nothing about \
                   the player.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::player_commands_in_chat::reportbug_points_at_the_issue_tracker`, \
                `empyrean-testkit::all::commands::player_commands_in_chat::reportbug_builds_aces_url` \
                (ACE's handler, called directly); empyrean-command \
                `empyrean-command::all::commands::empyrean_commands::reportbug_is_empyrean_s_in_ace_s_slot`, \
                `empyrean-command::all::commands::empyrean_commands::reportbug_points_at_the_issue_tracker`",
    },
    Divergence {
        id: "V368",
        kind: "brand",
        headline: "`@emphelp`, `@empcommands` and `@empversion` are added; ACE's names still work.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::empyrean_commands::empyrean_s_names_are_ace_s_commands`, \
                `empyrean-command::all::commands::empyrean_commands::both_names_answer_on_the_console`, \
                `empyrean-command::all::commands::command_parsing::the_command_table_matches_aces_for_these_handler_files` \
                (ACE's other rows unchanged); empyrean-testkit \
                `empyrean-testkit::all::commands::advocate_account_help_commands_in_chat::a_player_reads_the_help`, \
                `empyrean-testkit::all::commands::player_commands_in_chat::player_commands_in_chat_get_aces_replies`; \
                empyrean-world \
                `empyrean-world::all::world::server_properties::default_tables_match_aces_in_order_with_descriptions` \
                (via brand_ruled)",
    },
    Divergence {
        id: "V369",
        kind: "brand",
        headline: "The console, start-up log and environment variables name Empyrean, and there \
                   is no container special case.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::command_manager::a_console_line_is_parsed_on_the_console_thread_and_run_on_the_world_thread` \
                (banner and prompt), \
                `empyrean-command::all::commands::command_manager::the_interactive_console_key_turns_the_prompt_off` \
                (V373 replaced the variables with a key); empyrean-server \
                `empyrean-server::all::config::dat_directory::*` (default and lookup order), \
                `empyrean-server::all::config::config_discovery::empyrean_toml_example_is_the_generated_defaults`, \
                `empyrean-server::all::boot::database_manager::*` and \
                `empyrean-server::all::boot::world_pack::*` constant-name tests; empyrean-world \
                `empyrean-world::all::world::server_properties::the_content_folder_has_no_container_special_case`. \
                Not covered: the log lines (text only)",
    },
    Divergence {
        id: "V370",
        kind: "brand",
        headline: "`@forcelogoff` and `@propertydump` texts name Empyrean and the Dereth issue \
                   tracker.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::developer_commands_in_chat::forcelogoff_boots_a_player_and_reports_the_path`, \
                `empyrean-testkit::all::commands::developer_commands_in_chat::the_last_appraised_monster_is_inspected_and_edited` \
                (the propertydump header)",
    },
    Divergence {
        id: "V371",
        kind: "brand",
        headline: "JSON exports are signed Empyrean.",
        tests: "empyrean-content \
                `empyrean-content::all::export::export_json::weenies_export_as_ace_exports_them`, \
                `empyrean-content::all::export::export_json::append_metadata_carries_an_existing_file_over` \
                and the other content_export_json comparisons (ACE's vectors through \
                empyrean_common::vectors::brand_ruled)",
    },
    Divergence {
        id: "V372",
        kind: "brand",
        headline: "The world name defaults to Empyrean, and the stored property descriptions name \
                   Empyrean.",
        tests: "empyrean-common \
                `empyrean-common::all::config::config_js_reader::class_defaults_match_ace`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::account_login::a_good_login_reaches_the_character_list_with_the_accounts_characters` \
                (the world name sent), \
                `empyrean-testkit::all::server::server_properties::the_server_starts_open_and_initialised_as_program_main_leaves_it`, \
                `empyrean-testkit::all::harness::test_server_stores::configuration::a_test_configuration_does_not_leak_into_parallel_servers`; \
                empyrean-world \
                `empyrean-world::all::world::server_properties::default_tables_match_aces_in_order_with_descriptions` \
                and \
                `empyrean-world::all::world::server_properties::cache_script_matches_ace_through_list_properties` \
                (via brand_ruled)",
    },
    Divergence {
        id: "V373",
        kind: "arch",
        headline: "`empyrean.toml` is the only configuration; `Config.js` is converted once, \
                   ACE's unported settings are removed, and no environment variable is read.",
        tests: "empyrean-common `empyrean-common::all::config::toml_config::*` (every kept key, \
                `empyrean-common::all::config::toml_config::removed_keys_and_sections_warn_once_and_load`, \
                the converter on ACE's own Config.js.example), \
                `empyrean-common::all::config::config_js_reader::aces_removed_settings_are_ignored`; \
                empyrean-server `empyrean-server::all::config::config_discovery::*` (discovery, \
                `empyrean-server::all::config::config_discovery::write_config_from_converts_aces_config_js_once`, \
                `empyrean-server::all::config::config_discovery::startup_with_only_a_config_js_fails_with_the_converter_message`, \
                `empyrean-server::all::config::config_discovery::the_server_ignores_the_removed_environment_variables`, \
                `empyrean-server::all::config::config_discovery::log_level_names_the_five_levels`), \
                `empyrean-server::all::status::status_endpoint::address_from_the_command_line_or_the_configuration`; \
                empyrean-command \
                `empyrean-command::all::commands::command_manager::the_interactive_console_key_turns_the_prompt_off`; \
                empyrean-content \
                `empyrean-content::all::content::content_clock::the_overlay_default_clock_ignores_source_date_epoch`, \
                `empyrean-import::all::import::content_clock::the_importer_ignores_source_date_epoch_and_honours_now`",
    },
    Divergence {
        id: "V374",
        kind: "arch",
        headline: "ACE's mod loader, auto-updaters and physics caches are not carried.",
        tests: "",
    },
    Divergence {
        id: "V375",
        kind: "arch",
        headline: "Every configuration path resolves against the configuration file's folder, \
                   with `~` as the home directory.",
        tests: "empyrean-common `empyrean-common::all::config::config_paths::*` (~, ~/x, ~\\x, \
                ~user/x, no home, absolute, relative to the config's folder, no config: the \
                working directory, the search order); empyrean-server \
                `empyrean-server::all::config::dat_directory::*` (empty: config folder then \
                beside the executable; relative; ~; absolute), \
                `empyrean-server::all::boot::world_pack::the_default_pack_is_also_found_beside_the_executable_a_written_one_is_not`, \
                `empyrean-server::all::boot::world_pack::a_relative_overlay_resolves_beside_the_config`, \
                `empyrean-server::all::boot::database_manager::database_paths_come_from_the_config_then_the_default`, \
                `empyrean-server::all::config::config_discovery::relative_paths_resolve_beside_the_config_file_not_the_working_directory` \
                (the binary started from another working directory creates shard.db beside its \
                --config file), \
                `empyrean-server::all::config::config_discovery::write_config_from_converts_aces_config_js_once` \
                (the converter's note)",
    },
    Divergence {
        id: "V376",
        kind: "arch",
        headline: "The server offers its source, as the AGPL asks: in the login welcome, with \
                   `@source`, in the version report and in the status endpoint.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::net::small_handlers_in_world::friends_old_and_server_version_answer_with_a_line` \
                (the welcome with the default address and no separate source line; the version \
                report's last line), \
                `empyrean-testkit::all::login::enter_world::a_created_character_enters_the_world_with_aces_messages_in_aces_order` \
                (one welcome F7E0, as ACE), \
                `empyrean-testkit::all::commands::player_commands_in_chat::source_names_the_licence_and_the_source` \
                (default and configured); empyrean-server \
                `empyrean-server::all::status::status_endpoint::status_json_is_exact_and_escaped`, \
                `empyrean-server::all::status::status_endpoint::the_configured_source_url_is_reported`; \
                empyrean-common \
                `empyrean-common::all::config::config_js_reader::source_url_overrides_the_compiled_default` \
                (the welcome with a configured address)",
    },
    Divergence {
        id: "V377",
        kind: "retail",
        headline: "`fellow_kt_killer` defaults to false, so fellows in range share kill-task \
                   credit as retail did.",
        tests: "empyrean-world \
                `empyrean-world::all::social::fellowship::a_kill_task_credit_is_shared_with_fellows_in_range` \
                (default: shared; set true: not)",
    },
    Divergence {
        id: "V378",
        kind: "arch",
        headline: "A console command's reply always prints to the console, whatever the log \
                   level, and the prompt is redrawn after log lines.",
        tests: "empyrean-command \
                `empyrean-command::all::commands::console_prompt::a_console_commands_reply_does_not_depend_on_the_log_level`, \
                `empyrean-command::all::commands::console_prompt::a_line_printed_above_the_prompt_redraws_the_half_typed_line`, \
                `empyrean-command::all::commands::console_prompt::a_prompt_line_that_fills_its_row_is_redrawn_cleanly`, \
                `empyrean-command::all::commands::console_prompt::the_prompt_line_edits_and_recalls`; \
                empyrean-server \
                `empyrean-server::all::config::console_end_to_end::a_console_reply_is_written_at_log_level_error`, \
                `empyrean-server::all::config::console_end_to_end::a_non_interactive_console_prints_no_prompt`",
    },
    Divergence {
        id: "V379",
        kind: "retail",
        headline: "Item experience curves are the client's, so the level an item shows matches \
                   the server's.",
        tests: "empyrean-world \
                `empyrean-world::all::vectors::formulas::experience_system_item_level_to_total_xp`, \
                `empyrean-world::all::vectors::formulas::experience_system_item_total_xp_to_level`, \
                `empyrean-world::all::vectors::formulas::item_xp_fixed_plus_base_and_undef_agree_with_dereth_rules`, \
                `empyrean-world::all::vectors::formulas::item_xp_fixed_and_scales_with_level_agree_with_dereth_rules`",
    },
    Divergence {
        id: "V380",
        kind: "retail",
        headline: "The number of Prismatic Tapers comes from the most powerful scarab, as the \
                   client shows it.",
        tests: "empyrean-world \
                `empyrean-world::all::magic::spell_effects::foci_formula_agrees_with_dereth_client_model`, \
                `empyrean-world::all::magic::spell_effects::real_content::spell_formulas_match_ace_on_retail_dats` \
                (ACE's record with retail's taper count wherever the two rules part; exactly 45), \
                `empyrean-world::all::magic::spell_effects::real_content::foci_formula_matches_single_scarab_spells_on_retail_dats`",
    },
    Divergence {
        id: "V381",
        kind: "retail",
        headline: "A caster's elemental bonus against players is reduced by 0.25, as the client's \
                   examine panel shows.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::creature_combat::caster_elemental_pvp_modifier_agrees_with_the_client`",
    },
    Divergence {
        id: "V382",
        kind: "retail",
        headline: "The inscription response is written in the client's layout.",
        tests: "empyrean-world \
                `empyrean-world::all::net::messages::inscription_response_round_trips_through_the_client_protocol`, \
                `empyrean-world::all::net::messages::inscription_response_and_contain_id_read_the_objects_properties`",
    },
    Divergence {
        id: "V383",
        kind: "arch",
        headline: "ACE's direct console writes go through the server log, levelled and filterable.",
        tests: "empyrean-common \
                `empyrean-common::lib::dotnet::console::tests::a_console_write_is_a_log_record_on_the_console_target`",
    },
    Divergence {
        id: "V384",
        kind: "retail",
        headline: "The default second options word includes hearing PK deaths, as the 6096 client \
                   assumes.",
        tests: "empyrean-entity \
                `empyrean-entity::lib::enums::ext::character_option::tests::the_default_second_option_word_hears_pk_deaths`, \
                `empyrean-entity::all::shared::shared_equality::character_options2_default_is_the_player_modules`",
    },
    Divergence {
        id: "V385",
        kind: "arch",
        headline: "The server can update itself from its releases, off by default, within a patch \
                   or minor policy, checked by SHA-256 and rolled back on failure. A launcher can \
                   separately stage verified releases for the next stop/start, approve a declared \
                   minor or major upgrade, and restore the retained binaries and character \
                   database snapshot after a failed or interrupted update.",
        tests: "empyrean-server `empyrean-server::all::update::selection::*`, \
                `empyrean-server::all::update::install_from_loopback::*` (patch and minor \
                installs from a loopback release, checksum and declaration mismatches refused, a \
                failed trial rolled back), `empyrean-server::all::update::running_server::*` \
                (with real-content: the real server's countdown, install and restart, \
                cancel-shutdown installing nothing, a failing new build rolled back to the old \
                server); empyrean-store `empyrean-store::all::persistence::upgrades::*` (the \
                backup before an install). Linux and macOS's in-place restart is not run by the \
                tests on Windows",
    },
    Divergence {
        id: "V386",
        kind: "era",
        headline: "On an Infiltration world, a new character starts outdoors in the chosen town, \
                   with recalls enabled.",
        tests: "empyrean-world \
                `empyrean-world::all::players::chargen::an_infiltration_character_starts_outdoors_in_its_town_with_recalls_enabled`, \
                `empyrean-world::all::players::chargen::an_end_of_retail_character_starts_in_the_starter_area_with_recalls_disabled`, \
                `empyrean-world::all::players::chargen::real_content::a_character_created_in_each_town_starts_where_the_packs_era_says`; \
                empyrean-common \
                `empyrean-common::lib::era::tests::infiltration_starts_outdoors_by_town_and_caps_at_126`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::era_world::era_real::a_new_character_enters_the_packs_era_world_and_moves`",
    },
    Divergence {
        id: "V387",
        kind: "era",
        headline: "Pack-only loot rerolls missing items. Magic uses the nearest available level \
                   up to the one rolled and skips spells missing from the world or its data files.",
        tests: "empyrean-world \
                `empyrean-world::all::content::loot::a_rolled_weenie_the_world_lacks_is_rolled_again_only_under_the_pack_only_rule`, \
                `empyrean-world::all::content::loot::pack_only_gems_stay_plain_when_the_world_has_no_spells`, \
                `empyrean-world::all::content::loot::pack_only_loot_needs_both_spell_records_and_never_raises_the_level`, \
                `empyrean-world::all::content::loot::a_world_without_a_types_weenies_drops_nothing_of_it_under_the_pack_only_rule`, \
                `empyrean-world::all::content::loot::real_content::loot_rolled_under_the_packs_era_creates_every_item_of_tiers_1_to_6` \
                (on both packs; ACE's loot vectors unchanged on the end-of-retail pack)",
    },
    Divergence {
        id: "V388",
        kind: "era",
        headline: "The world pack records its era, and the server refuses a pack built for \
                   another era.",
        tests: "empyrean-server \
                `empyrean-server::all::boot::database_manager::a_pack_built_for_another_era_aborts_and_one_built_for_the_configured_era_passes`, \
                `empyrean-server::all::boot::world_pack::the_start_up_corrections_line_counts_what_applies`; \
                empyrean-import \
                `empyrean-import::all::import::pack_era::a_pack_records_the_era_it_was_built_for_and_the_dumps_lineage`, \
                `empyrean-import::all::import::pack_era::an_unknown_era_or_an_era_outside_a_build_is_a_usage_error`, \
                `empyrean-import::all::import::pack_era::a_pack_with_an_era_this_build_does_not_know_is_refused`, \
                `empyrean-import::all::import::world_data_tools::empyrean_import_corrections_exits_0_on_content_built_for_another_era`; \
                empyrean-content \
                `empyrean-content::lib::corrections::tests::the_entries_apply_only_to_end_of_retail_content_and_the_rules_to_every_era`",
    },
    Divergence {
        id: "V389",
        kind: "era",
        headline: "On an Infiltration world, the character list says the account has no Throne of \
                   Destiny, so the client caps levels at 126 and offers only the original \
                   heritages.",
        tests: "empyrean-world \
                `empyrean-world::all::net::messages::character_list_sends_the_eras_throne_of_destiny_flag`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::era_world::era_real::a_new_character_enters_the_packs_era_world_and_moves`",
    },
    Divergence {
        id: "V390",
        kind: "era",
        headline: "On an Infiltration world, the level cap is 126.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_level_cap_stops_advancement_below_the_tables_last_level`",
    },
    Divergence {
        id: "V391",
        kind: "era",
        headline: "The February 2005 `portal.dat` and `cell.dat` can be served, read in their own \
                   layouts and motion numbering.",
        tests: "empyrean-world \
                `empyrean-world::all::motion::era_motions::on_the_february_2005_dats_the_logout_lasts_its_own_departure`, \
                `empyrean-world::all::motion::era_motions::on_the_february_2005_dats_sitting_has_its_cycle_and_its_way_in`, \
                `empyrean-world::all::net::era_motion_wire::an_older_world_sends_the_logout_and_an_atlatl_stance_as_its_own_indices`, \
                `empyrean-world::all::net::era_motion_wire::a_queued_command_the_older_numbering_lacks_is_left_out`, \
                `empyrean-world::all::net::era_motion_wire::an_older_clients_motion_state_and_actions_are_read_into_the_final_numbering`; \
                empyrean-dat \
                `empyrean-dat::all::dat::pre_tod_dats::the_february_2005_dats_open_with_their_header_iterations_and_era_tables`, \
                `empyrean-dat::all::dat::pre_tod_dats::every_february_2005_body_enters_the_world_at_every_starter_area`, \
                `empyrean-dat::all::dat::pre_tod_dats::a_body_enters_a_february_2005_dungeon_cell`; \
                empyrean-world \
                `empyrean-world::all::players::chargen::an_infiltration_starter_area_named_as_a_listed_area_starts_exactly_there`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::era_world::era_real::a_new_character_enters_holtburg_on_the_february_2005_dats_and_moves`",
    },
    Divergence {
        id: "V392",
        kind: "era",
        headline: "On an Infiltration world, character creation allows only the 36 skills and \
                   three heritages of February 2005.",
        tests: "empyrean-world \
                `empyrean-world::all::players::chargen::an_infiltration_character_may_not_train_a_skill_from_after_the_2012_consolidation`, \
                `empyrean-world::all::players::chargen::an_infiltration_world_answers_a_later_heritage_pending_with_a_popup`; \
                empyrean-common \
                `empyrean-common::lib::era::tests::infiltration_creation_rules_are_the_february_2005_tables`; \
                empyrean-testkit \
                `empyrean-testkit::all::login::era_world::era_real::a_new_character_enters_holtburg_on_the_february_2005_dats_and_moves`",
    },
    Divergence {
        id: "V393",
        kind: "era",
        headline: "On an Infiltration world, there are no ratings.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_without_ratings_reads_every_rating_as_none` \
                (over ACE's rating vectors)",
    },
    Divergence {
        id: "V394",
        kind: "era",
        headline: "On an Infiltration world, assessing a creature shows no armour levels or \
                   ratings.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_before_assessed_armor_levels_shows_none`, \
                `empyrean-world::all::players::assessing::a_monster_assessed_successfully_shows_its_bodys_armor_levels`",
    },
    Divergence {
        id: "V395",
        kind: "era",
        headline: "On an Infiltration world, the old weapon skills are used as they are, and an \
                   empty-handed player fights with Unarmed Combat.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::a_players_old_weapon_skill_is_its_own_before_the_consolidation`, \
                `empyrean-world::all::monsters::era_weapon_skill::a_creature_before_the_consolidation_attacks_with_its_highest_old_melee_skill`, \
                `empyrean-world::all::combat::player_combat::an_era_before_the_consolidation_uses_the_older_melee_damage`",
    },
    Divergence {
        id: "V396",
        kind: "era",
        headline: "On an Infiltration world, a character cannot swear to a lower-level patron.",
        tests: "empyrean-world \
                `empyrean-world::all::social::allegiance::an_era_refuses_an_oath_to_a_lower_level_patron`",
    },
    Divergence {
        id: "V397",
        kind: "era",
        headline: "On an Infiltration world, weapon item spells stay on the item instead of being \
                   cast on the wielder as auras.",
        tests: "empyrean-world \
                `empyrean-world::all::magic::enchantments::an_era_before_the_auras_casts_no_item_spell_on_the_wielder`",
    },
    Divergence {
        id: "V398",
        kind: "era",
        headline: "On an Infiltration world, there are no pre-order gifts and no rares.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::login::enter_world::a_first_login_in_an_era_without_the_gifts_receives_none`, \
                empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_without_rares_rolls_none_on_a_kill`",
    },
    Divergence {
        id: "V399",
        kind: "era",
        headline: "On an Infiltration world, four property defaults follow the era \
                   (`corpse_destroy_pyreals`, `item_dispel`, `vendor_shop_uses_generator`, \
                   `allow_fast_chug`).",
        tests: "empyrean-world \
                `empyrean-world::all::world::server_properties::an_eras_property_defaults_replace_aces_and_the_database_still_wins`",
    },
    Divergence {
        id: "V400",
        kind: "era",
        headline: "On an Infiltration world, vitae is worked off on the older, cheaper curve, \
                   capped at 12,500 experience a point.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_before_throne_of_destiny_prices_vitae_by_the_older_curve`",
    },
    Divergence {
        id: "V401",
        kind: "era",
        headline: "On an Infiltration world, multiplicative weapon-speed spells (Rockslide) \
                   change weapon speed.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_with_multiplicative_weapon_speed_scales_the_weapon_by_it`",
    },
    Divergence {
        id: "V402",
        kind: "era",
        headline: "On an Infiltration world, melee damage uses the older rules: daggers take \
                   Coordination, and unarmed attacks add Unarmed Combat skill / 20.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_before_the_consolidation_uses_the_older_melee_damage`",
    },
    Divergence {
        id: "V403",
        kind: "era",
        headline: "Retired: creatures' war spells do full damage in every era, as in ACE.",
        tests: "",
    },
    Divergence {
        id: "V404",
        kind: "era",
        headline: "On an Infiltration world, a shield guards in any stance at its full level, \
                   with no Shield skill.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_before_the_shield_skill_counts_a_shield_in_full_in_any_stance`",
    },
    Divergence {
        id: "V405",
        kind: "era",
        headline: "On an Infiltration world, a death drops level / 10 items (plus 0 to 2) instead \
                   of level / 20.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_before_the_halving_drops_a_tenth_of_the_level_in_items`",
    },
    Divergence {
        id: "V406",
        kind: "era",
        headline: "On an Infiltration world, unassigned experience is capped at 4,294,967,295.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_before_throne_of_destiny_caps_unassigned_experience_at_32_bits`",
    },
    Divergence {
        id: "V407",
        kind: "era",
        headline: "On an Infiltration world, there is no dual wield.",
        tests: "empyrean-world \
                `empyrean-world::all::inventory::player_inventory::an_era_without_dual_wield_refuses_a_weapon_in_the_off_hand`",
    },
    Divergence {
        id: "V408",
        kind: "era",
        headline: "On an Infiltration world, there are no weapon masteries.",
        tests: "empyrean-world \
                `empyrean-world::all::combat::player_combat::an_era_without_masteries_gives_no_heritage_bonus`, \
                `empyrean-world::all::players::chargen::an_infiltration_character_gets_the_eras_starter_gear_and_no_innate_augmentation`",
    },
    Divergence {
        id: "V409",
        kind: "era",
        headline: "On an Infiltration world, new characters get that era's starter gear.",
        tests: "empyrean-world \
                `empyrean-world::all::players::chargen::an_infiltration_character_gets_the_eras_starter_gear_and_no_innate_augmentation`",
    },
    Divergence {
        id: "V410",
        kind: "era",
        headline: "On a Launch or Infiltration world, a first login opens the Welcome Letter \
                   instead of the training halls' popup.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::login::enter_world::a_first_login_in_an_era_with_the_welcome_letter_opens_it`",
    },
    Divergence {
        id: "V411",
        kind: "era",
        headline: "On an Infiltration world, there are no innate augmentations.",
        tests: "empyrean-world \
                `empyrean-world::all::players::chargen::an_infiltration_character_gets_the_eras_starter_gear_and_no_innate_augmentation`",
    },
    Divergence {
        id: "V412",
        kind: "era",
        headline: "On an Infiltration world, weapons, armour, jewelry, clothing, food and pyreals \
                   drop by that era's tables.",
        tests: "empyrean-world \
                `empyrean-world::all::content::loot::the_infiltration_loot_scripts_compile_over_six_tiers`, \
                `empyrean-world::all::content::loot::an_infiltration_weapon_roll_names_its_eras_script_and_is_never_two_handed`, \
                `empyrean-world::all::content::loot_pools::a_world_says_whether_its_weapons_have_missile_and_magic_defense`, \
                `empyrean-world::all::content::loot_pools::a_world_can_keep_an_earlier_eras_amounts_of_loot_with_the_end_of_retails_tables`, \
                `empyrean-world::all::content::loot_pools::an_earlier_eras_amounts_of_loot_leave_coalesced_mana_and_aetheria_as_common`, \
                `empyrean-world::all::content::loot::an_infiltration_armor_roll_is_one_of_its_eras_kinds`, \
                `empyrean-world::all::content::loot::an_infiltration_pyreal_drop_is_its_eras_tier_range`, \
                real-content \
                `empyrean-world::all::content::loot::real_content::every_infiltration_weapon_drop_is_an_old_skill_weapon_the_world_has`",
    },
    Divergence {
        id: "V413",
        kind: "era",
        headline: "On an Infiltration world, creature drops scale by tier and chests are fuller, \
                   as that era's loot did.",
        tests: "empyrean-world \
                `empyrean-world::all::content::loot::an_infiltration_creature_and_chest_drop_by_their_eras_profiles`, \
                real-content \
                `empyrean-world::all::content::loot::real_content::every_infiltration_weapon_drop_is_an_old_skill_weapon_the_world_has` \
                (the item-count rule)",
    },
    Divergence {
        id: "V414",
        kind: "era",
        headline: "On the February 2005 dats, the dat check compares only the portal and cell \
                   iterations, and a client missing iterations is booted.",
        tests: "empyrean-world real-content \
                `empyrean-world::all::net::ddd::real_content::a_server_on_the_february_2005_dats_admits_a_client_drawing_that_world`; \
                dereth-client-runtime \
                `dereth-client-runtime::lib::app::tests::a_client_drawing_the_february_2005_world_answers_ddd_with_that_worlds_iterations`",
    },
    Divergence {
        id: "V415",
        kind: "era",
        headline: "On the February 2005 dats, which have no component map, spell components are \
                   found from the world's component weenies.",
        tests: "empyrean-world real-content \
                `empyrean-world::all::magic::spellcasting::real_content_components::the_worlds_component_weenies_name_the_same_weenies_the_dats_map`, \
                `empyrean-world::all::magic::spellcasting::real_content_components::on_the_february_2005_dats_each_component_a_spell_uses_is_found_as_its_weenie`",
    },
    Divergence {
        id: "V416",
        kind: "era",
        headline: "On an Infiltration world, magic loot follows that era: lower spell levels, \
                   fewer and smaller cantrips, and that era's scrolls.",
        tests: "empyrean-world \
                `empyrean-world::all::content::loot::the_infiltration_spell_and_scroll_levels_are_its_eras`, \
                `empyrean-world::all::content::loot::infiltration_cantrips_are_minor_or_major_and_its_casters_spells_its_own`, \
                real-content \
                `empyrean-world::all::content::loot::real_content::every_infiltration_magic_item_carries_its_eras_magic`",
    },
    Divergence {
        id: "V417",
        kind: "arch",
        headline: "Combat mode changes that wait on an animation run in the order they were asked \
                   for, so a weapon swap in combat ends in the right stance.",
        tests: "empyrean-testkit `empyrean-testkit::all::combat::combat_mode_swap::*` (the swaps \
                with a live server's clock drift between the unwield and the wield)",
    },
    Divergence {
        id: "V418",
        kind: "era",
        headline: "A world's systems, its later heritages among them, are its era's table with \
                   its `[era]` settings over it, and the server tells the client which it has and \
                   which heritages it offers.",
        tests: "empyrean-common \
                `empyrean-common::lib::era::tests::the_era_configuration_turns_systems_on_and_off_over_the_profile`, \
                `empyrean-common::all::config::toml_config::the_era_section_turns_systems_on_and_off`; \
                empyrean-server \
                `empyrean-server::all::status::status_endpoint::the_status_names_the_era_its_systems_the_dats_and_the_client_versions`; \
                `empyrean-server::all::status::status_endpoint::the_status_lists_the_heritages_a_new_character_may_be`; \
                `empyrean-common::lib::era::tests::an_eras_heritages_follow_its_heritage_systems_unless_the_world_names_its_own`",
    },
    Divergence {
        id: "V419",
        kind: "era",
        headline: "A world without secure trade refuses to open one.",
        tests: "empyrean-world \
                `empyrean-world::all::inventory::trade::a_world_without_trade_refuses_opening_one`",
    },
    Divergence {
        id: "V420",
        kind: "era",
        headline: "A world without housing or apartments refuses buying, renting and entering the \
                   houses it lacks and recalling to them. The mansion recall, the list of houses \
                   for sale and allegiance storage can each be left out as well.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::housing::housing::a_world_without_housing_refuses_the_cottage_and_an_early_one_the_later_house_commands`",
    },
    Divergence {
        id: "V421",
        kind: "era",
        headline: "A world without tinkering refuses salvaging and tinkering recipes.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::crafting::recipes_tinkering_salvage::a_world_without_tinkering_refuses_salvaging_and_tinkering_recipes`",
    },
    Divergence {
        id: "V422",
        kind: "era",
        headline: "A world without cantrips rolls none onto loot.",
        tests: "empyrean-world real-content \
                `empyrean-world::all::content::loot::real_content::a_world_without_cantrips_rolls_none_onto_loot`",
    },
    Divergence {
        id: "V423",
        kind: "era",
        headline: "A world without chess refuses joining a game.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::games::chess::a_world_without_chess_refuses_joining_a_game`",
    },
    Divergence {
        id: "V424",
        kind: "era",
        headline: "A world without aetheria refuses sigil slots and raising aetheria.",
        tests: "empyrean-world \
                `empyrean-world::all::inventory::player_inventory::a_world_without_aetheria_cloaks_or_trinkets_refuses_their_slots`; \
                empyrean-testkit \
                `empyrean-testkit::all::interactions::world_object_uses::uses::a_world_without_aetheria_reveals_no_sigil`",
    },
    Divergence {
        id: "V425",
        kind: "era",
        headline: "A world without luminance awards and spends none.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::luminance::a_world_without_luminance_awards_and_spends_none`",
    },
    Divergence {
        id: "V426",
        kind: "era",
        headline: "A world without the contract tracker takes on no contracts.",
        tests: "empyrean-world \
                `empyrean-world::all::content::quests::a_world_without_contracts_or_titles_takes_none_on_and_grants_none`",
    },
    Divergence {
        id: "V427",
        kind: "era",
        headline: "A world without titles grants and shows none.",
        tests: "empyrean-world \
                `empyrean-world::all::content::quests::a_world_without_contracts_or_titles_takes_none_on_and_grants_none`",
    },
    Divergence {
        id: "V428",
        kind: "era",
        headline: "A world without cloaks or trinkets refuses those slots.",
        tests: "empyrean-world \
                `empyrean-world::all::inventory::player_inventory::a_world_without_aetheria_cloaks_or_trinkets_refuses_their_slots`",
    },
    Divergence {
        id: "V429",
        kind: "era",
        headline: "An item worn in a slot the world lacks comes off into the pack at login.",
        tests: "empyrean-world \
                `empyrean-world::all::inventory::player_inventory::at_login_an_item_in_a_slot_the_world_lacks_goes_to_the_pack`",
    },
    Divergence {
        id: "V430",
        kind: "retail",
        headline: "A character-creation body wears the creation table's bare parts, so a new 2005 \
                   character has bare arms, not mail.",
        tests: "empyrean-world `empyrean-world::all::players::bare_body::*` (3)",
    },
    Divergence {
        id: "V431",
        kind: "arch",
        headline: "A character screen message (`server.character_screen_message`, or a welcome by \
                   default) follows the character list.",
        tests: "empyrean-world \
                `empyrean-world::all::players::login::the_character_screen_message_follows_the_character_list_and_defaults_to_a_welcome`; \
                empyrean-common \
                `empyrean-common::all::config::config_js_reader::the_character_screen_message_is_read_from_the_toml_file`",
    },
    Divergence {
        id: "V432",
        kind: "era",
        headline: "A successful formula test learns its spell after normal cast checks; known \
                   successful tests are acknowledged too.",
        tests: "`empyrean-world::all::magic::spellcasting::real_content_components::a_research_formula_names_the_spell_whose_formula_it_is`, \
                `empyrean-world::all::magic::spellcasting::research_teaches_only_after_a_successful_cast_and_acknowledges_known_success`",
    },
    Divergence {
        id: "V434",
        kind: "era",
        headline: "On an Infiltration world, experience keeps arriving at level 126 up to a \
                   32-bit cap.",
        tests: "empyrean-world \
                `empyrean-world::all::players::death_xp::an_era_before_throne_of_destiny_keeps_earning_at_the_level_cap_up_to_32_bit_counts`",
    },
    Divergence {
        id: "V435",
        kind: "era",
        headline: "On a world with the oath cost, swearing after a break from a patron costs \
                   unassigned experience.",
        tests: "empyrean-world \
                `empyrean-world::all::social::allegiance::an_era_charges_an_oath_after_a_break_from_a_patron`",
    },
    Divergence {
        id: "V436",
        kind: "era",
        headline: "On a world with the oath cost, breaking from one's patron counts a break.",
        tests: "empyrean-world \
                `empyrean-world::all::social::allegiance::an_era_charges_an_oath_after_a_break_from_a_patron`",
    },
    Divergence {
        id: "V437",
        kind: "dereth",
        headline: "A client that keeps data overlays is sent the world's overlay manifest and its \
                   cell records in the patch, and is refused when its base files hold other \
                   records than the overlay was made against; a client without overlays that \
                   lacks the world's overlay is told to play it with Dereth; a client that \
                   answers for another world is told this one's name and asked again. A player \
                   who built a world's land joins over it and is sent only what the server serves \
                   over it, even with patching off; a land built again holding other content is \
                   sent to a player who holds the land before.",
        tests: "empyrean-world \
                `empyrean-world::all::net::dat_overlay::a_client_that_keeps_overlays_is_sent_the_manifest_the_records_and_the_deletions`, \
                `empyrean-world::all::net::dat_overlay::a_client_holding_another_base_is_refused_with_the_reason_and_one_without_overlays_as_ace_does`, \
                `empyrean-world::all::net::dat_overlay::a_february_2005_world_with_an_overlay_patches_a_client_that_keeps_overlays`, \
                `empyrean-world::all::net::dat_overlay::a_client_that_keeps_overlays_is_sent_its_records_at_the_overlays_rate`, \
                `empyrean-world::all::net::dat_overlay::a_client_that_checks_records_is_patched_over_files_laid_out_otherwise`, \
                `empyrean-world::all::net::dat_overlay::a_client_without_overlays_missing_the_worlds_overlay_is_told_to_play_it_with_dereth`, \
                `empyrean-world::all::net::dat_overlay::a_client_patched_to_one_publish_is_patched_to_the_next_and_reads_exactly_the_new_world`, \
                `empyrean-world::all::net::dat_overlay::a_february_2005_world_published_again_patches_a_client_from_one_publish_to_the_next`, \
                `empyrean-dat::all::dat::pre_tod_dats::an_overlay_over_the_february_2005_files_is_not_taken_for_another_version`, \
                `empyrean-world::all::net::dat_overlay::two_worlds_taking_turns_at_one_address_each_keep_their_data_and_going_back_sends_nothing`, \
                `empyrean-world::all::net::dat_overlay::a_player_who_built_the_servers_land_is_sent_only_what_is_served_over_it`, \
                `empyrean-world::all::net::dat_overlay::a_land_built_again_with_other_content_reaches_a_player_who_holds_the_land_before`, \
                `empyrean-testkit::all::login::dat_patching::the_patch_window_carries_what_a_message_cost_past_its_budget`, \
                `empyrean-testkit::all::login::dat_patching::a_large_record_holds_the_next_back_by_its_size_over_udp_and_not_over_a_stream`, \
                `empyrean-net::all::net::login_request::a_session_whose_datagrams_come_over_a_stream_is_marked_so`",
    },
    Divergence {
        id: "V438",
        kind: "dereth",
        headline: "A world can be served as base data files plus an overlay of its own changes.",
        tests: "empyrean-world \
                `empyrean-world::all::net::dat_overlay::a_client_that_keeps_overlays_is_sent_the_manifest_the_records_and_the_deletions`; \
                empyrean-common `empyrean-common::all::config::toml_config::every_kept_key_parses`",
    },
    Divergence {
        id: "V439",
        kind: "era",
        headline: "On an Infiltration world, a weapon or caster enchantment cast on oneself or \
                   another creature goes to that creature's wielded weapon or caster, never onto \
                   the creature.",
        tests: "empyrean-world \
                `empyrean-world::all::magic::enchantments::an_era_weapon_enchantment_cast_on_oneself_goes_to_the_wielded_weapon`",
    },
    Divergence {
        id: "V440",
        kind: "era",
        headline: "A spell research test is judged in order: an unspeakable formula is an \
                   impossible spell path, a wrong target is an incorrect target type, a formula \
                   that is no spell of yours fizzles, and your own formula is cast.",
        tests: "empyrean-world \
                `empyrean-world::all::magic::spellcasting::a_formula_test_is_judged_legality_then_target_then_match_or_fizzle`",
    },
    Divergence {
        id: "V441",
        kind: "retail",
        headline: "A spell refused its target names the target, not the spell.",
        tests: "empyrean-world \
                `empyrean-world::all::magic::spellcasting::a_spell_refused_its_target_names_the_target_and_not_the_spell`",
    },
    Divergence {
        id: "V442",
        kind: "dereth",
        headline: "A launcher can ask a world on its game port whether it is open, how many are \
                   on, its era, month and systems, its software and its name, with no login, \
                   through a two-step token exchange that other servers ignore; `[status] \
                   udp_ping` turns it off.",
        tests: "empyrean-net \
                `empyrean-net::all::net::status_ping::a_hello_gets_a_token_and_the_ask_with_it_gets_the_status_without_a_session`, \
                `empyrean-net::all::net::status_ping::an_ask_without_a_token_or_with_a_stale_one_gets_nothing`, \
                `empyrean-net::all::net::status_ping::the_excess_over_the_rate_limit_gets_nothing`, \
                `empyrean-net::all::net::status_ping::with_the_ping_off_or_not_set_up_or_on_the_other_port_nothing_is_said`; \
                empyrean-testkit \
                `empyrean-testkit::all::net::status_ping_in_world::the_world_loop_keeps_the_status_pings_state_and_players_current`; \
                empyrean-common `empyrean-common::all::config::toml_config::every_kept_key_parses`",
    },
    Divergence {
        id: "V443",
        kind: "arch",
        headline: "The cell dat's furniture, landblock objects and scenery block the creatures \
                   and missiles the server moves, as in ACE, and objects the world database \
                   stands on a dais or a platform stay on it; a landblock is not loaded early \
                   because one of the 34 landblock objects that reach across a landblock edge \
                   stands on its neighbour, and an unloaded landblock's objects no longer block \
                   its neighbour.",
        tests: "`empyrean-world::all::physics::dat_statics::real_content::each_sample_landblock_gets_the_static_bodies_ace_gives_it`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_static_reaching_into_a_landblock_loaded_after_its_own_is_registered_there_then`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_landblocks_static_bodies_go_when_it_unloads_and_come_back_when_it_loads`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_portal_recorded_on_its_dais_stays_on_it`",
    },
    Divergence {
        id: "V444",
        kind: "fix",
        headline: "A character pending deletion is listed with the seconds left until it is \
                   deleted, where ACE always sends 1.",
        tests: "empyrean-world \
                `empyrean-world::all::net::messages::character_list_sends_the_seconds_left_until_a_pending_deletion`, \
                `empyrean-world::all::net::messages::character_list_serializes_deletion_times_and_server_options`, \
                empyrean-testkit \
                `empyrean-testkit::all::login::account_login::delete_then_restore_then_the_deletion_timer`",
    },
    Divergence {
        id: "V445",
        kind: "fix",
        headline: "Objects the world database places stand where it records them wherever the \
                   cell dat's statics alone would move them or keep them out, where ACE slides \
                   them up to 4 m away or leaves them out: 25 portals stand on their stones and \
                   platforms, and the 86 objects ACE does not create are there, among them the \
                   portal to Samsur in its dungeon and 61 large waterfalls.",
        tests: "empyrean-world \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_object_recorded_inside_a_static_with_no_room_near_stands_where_recorded`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_portal_recorded_on_its_stone_plinth_stands_on_it`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_portal_put_where_it_is_recorded_stays_there`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_object_recorded_above_the_floor_still_steps_down_onto_it`, \
                `empyrean-world::all::physics::dat_statics::real_content::an_object_made_in_play_inside_a_static_with_no_room_near_is_not_created`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_portal_set_down_on_its_dais_a_hair_off_its_record_keeps_that_placement`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_object_placed_a_hair_off_its_record_in_an_overlapping_cell_keeps_that_cell`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_object_recorded_where_a_neighbouring_landblocks_static_reaches_stands_there`",
    },
    Divergence {
        id: "V446",
        kind: "fix",
        headline: "Scenery that the landscape sets at a slight pitch is posed as the client draws \
                   it, keeping its pitch at every heading, where ACE leans it sideways or pitches \
                   it the other way by up to 4.4 degrees: 11,961 large rock formations and 564 \
                   smaller objects meet creatures and missiles where a player sees them.",
        tests: "empyrean-world \
                `empyrean-world::all::physics::dat_statics::real_content::a_pitched_scenery_rock_keeps_its_pitch_when_turned_to_its_heading`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_pitched_scenery_cylinder_object_keeps_its_pitch_rather_than_leaning_sideways`, \
                `empyrean-world::all::physics::dat_statics::a_rolled_scene_object_turned_to_a_heading_keeps_its_forward_axis_level`",
    },
    Divergence {
        id: "V447",
        kind: "dereth",
        headline: "With the Dereth Network on, a tell to `Name@world` reaches a character on \
                   another world through the hub, a reply comes back by name or by the stand-in \
                   id the remote sender was shown under, and the sender sees the echo and errors \
                   a local tell gives; a tell to a linked character who is not playing, from its \
                   own world too, reaches its player's Discord while the character is on the \
                   network, unless the character's squelches or the operator's blocks would have \
                   stopped it.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::federation::tells::a_tell_to_an_address_reaches_the_other_world_and_the_sender_sees_the_echo`, \
                `empyrean-testkit::all::federation::tells::a_reply_goes_back_by_name_and_by_the_stand_in_id`, \
                `empyrean-testkit::all::federation::tells::a_stand_in_id_is_the_same_for_every_tell_from_one_identity`, \
                `empyrean-testkit::all::federation::tells::a_tell_nobody_can_take_answers_character_not_available`, \
                `empyrean-testkit::all::federation::tells::a_character_off_the_network_is_told_how_to_join_and_nothing_leaves_the_world`, \
                `empyrean-testkit::all::federation::tells::a_remote_line_reaches_the_client_only_after_the_text_rules`, \
                `empyrean-testkit::all::federation::tells::an_away_recipient_still_gets_the_tell_and_the_sender_gets_the_away_message`, \
                `empyrean-testkit::all::federation::tells::this_worlds_own_address_for_a_character_is_a_local_tell`, \
                `empyrean-testkit::all::federation::tells::a_tell_to_a_world_not_on_the_network_says_so`, \
                `empyrean-testkit::all::federation::tells::with_the_network_off_an_address_is_not_found_as_in_ace`, \
                `empyrean-testkit::all::federation::tells::an_away_answer_is_always_shown_as_the_recipients_away_line`, \
                `empyrean-testkit::all::federation::tells::once_every_stand_in_id_is_given_a_new_correspondent_is_not_shown_under_anothers`, \
                `empyrean-testkit::all::federation::tells::a_world_is_held_to_its_pace_of_tells_to_one_character_even_by_a_hub_that_does_not`, \
                `empyrean-testkit::all::federation::tells::a_world_flooding_another_with_tells_for_ten_minutes_holds_up_neither_its_players_nor_its_answers`, \
                `empyrean-testkit::all::federation::tells::a_hub_that_does_not_pace_a_flooding_world_holds_up_neither_this_worlds_tells_nor_others_answers`, \
                `empyrean-testkit::all::federation::tells::a_pace_refusal_tells_another_world_nothing_a_delivered_tell_would_not`, \
                `empyrean-testkit::all::federation::tells::a_tell_from_a_world_out_of_new_names_is_answered_rate_limited_not_offline`, \
                `empyrean-testkit::all::federation::tells::a_tell_the_network_holds_back_tells_the_sender_it_is_the_worlds_share`, \
                `empyrean-testkit::all::federation::tells::an_away_text_longer_than_the_wire_takes_is_cut_to_it_and_the_sender_still_sees_the_away_line`, \
                `empyrean-testkit::all::federation::tells::a_tell_a_hub_hands_on_from_this_worlds_own_address_is_refused_and_shown_to_no_one`, \
                `empyrean-testkit::all::federation::conformance::empyrean_passes_every_world_check`, \
                `empyrean-testkit::all::federation::reach::a_tell_to_a_character_away_goes_to_its_persons_discord_once_its_world_says_so_and_a_reply_comes_back`, \
                `empyrean-testkit::all::federation::reach::a_teller_or_a_world_the_character_squelches_does_not_reach_its_persons_discord`, \
                `empyrean-testkit::all::federation::reach::a_world_or_teller_the_operator_blocks_does_not_reach_a_characters_persons_discord`, \
                `empyrean-testkit::all::federation::reach::a_character_the_world_lacks_one_online_one_off_the_network_and_another_worlds_are_not_reachable_alike`, \
                `empyrean-testkit::all::federation::reach::a_yes_is_held_to_the_worlds_pace_of_tells_to_the_character_and_answers_owed_are_bounded_and_never_queued`, \
                `empyrean-testkit::all::federation::reach::a_tell_to_a_character_away_reaches_its_persons_direct_messages_through_a_real_hub_and_the_reply_comes_back`, \
                `empyrean-testkit::all::instruments::network_two_worlds::run::network_two_worlds`, \
                `empyrean-testkit::all::federation::reach::anyone_reaches_a_linked_characters_persons_discord_a_stranger_included`, \
                `empyrean-testkit::all::federation::reach::a_tell_by_name_from_the_characters_own_world_reaches_its_persons_discord_and_the_reply_comes_back`, \
                `empyrean-testkit::all::federation::reach::a_tell_from_the_characters_own_world_is_held_back_by_the_squelches_it_kept_as_it_left`, \
                `empyrean-testkit::all::federation::reach::a_tell_by_name_to_a_character_online_unlinked_or_from_a_sender_off_the_network_stays_the_worlds_own`",
    },
    Divergence {
        id: "V448",
        kind: "dereth",
        headline: "With the Dereth Network on, a friend on another world is a friends-panel row \
                   under its stand-in id, shown online while it is on the network on its home \
                   world, unless that world blocks the watcher or the character appears offline, \
                   with the online and offline lines; every character of a linked character's \
                   person friends is listed the same way while it is online, and comes online as \
                   their person; a person lists up to 1,000 friends across the network, each \
                   friends panel showing 100 of them, online first, and adding one past that is \
                   answered with a plain line, not the client's full-list error; `@dn off` pauses \
                   a linked character's link until `@dn on`.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::federation::friends::a_remote_friend_is_a_row_under_its_stand_in_id_shown_online_as_its_world_says`, \
                `empyrean-testkit::all::federation::friends::dn_friends_add_and_remove_do_what_the_friends_panel_does`, \
                `empyrean-testkit::all::federation::friends::a_friend_logging_off_and_on_again_is_seen_by_the_other_world`, \
                `empyrean-testkit::all::federation::friends::a_character_on_the_network_shows_online_to_anyone_who_lists_it`, \
                `empyrean-testkit::all::federation::friends::removing_a_remote_friend_removes_its_row_by_its_stand_in_id`, \
                `empyrean-testkit::all::federation::friends::the_full_friends_list_at_login_carries_the_remote_friends`, \
                `empyrean-testkit::all::federation::friends::a_friend_who_is_logged_off_or_has_never_logged_in_is_watched_and_the_world_runs_on`, \
                `empyrean-testkit::all::federation::friends::each_watcher_sees_only_what_the_home_world_shows_it_and_its_answer_to_one_is_not_anothers`, \
                `empyrean-testkit::all::federation::friends::a_watch_is_answered_alike_for_a_character_off_the_network_a_blocked_watcher_and_a_name_the_world_lacks`, \
                `empyrean-testkit::all::federation::friends::clearing_the_friends_list_stops_watching_and_changes_nothing_a_former_friend_sees`, \
                `empyrean-testkit::all::federation::friends::another_world_cannot_make_this_one_keep_watchers_or_presence_without_end`, \
                `empyrean-testkit::all::federation::friends::a_flood_of_presence_answers_does_not_hold_up_a_tell`, \
                `empyrean-testkit::all::federation::friends::a_character_lists_at_most_the_clients_own_number_of_remote_friends`, \
                `empyrean-testkit::all::federation::friends::one_character_with_a_crowd_of_watchers_cannot_push_out_anothers_presence`, \
                `empyrean-testkit::all::federation::friends::appearing_offline_shows_a_character_offline_to_its_friends_on_other_worlds`, \
                `empyrean-testkit::all::federation::friends::a_friends_world_flipping_its_answer_is_shown_at_a_pace_and_then_its_latest_state`, \
                `empyrean-testkit::all::federation::friends::a_world_sending_watches_past_its_share_is_answered_only_its_share`, \
                `empyrean-testkit::all::federation::friends::watch_floods_from_many_worlds_do_not_hold_up_a_real_friends_presence`, \
                `empyrean-testkit::all::federation::persons::a_person_friends_characters_are_listed_watched_and_gone_at_logout`, \
                `empyrean-testkit::all::federation::persons::a_character_listed_through_person_friends_comes_online_as_its_person_and_is_mutual`, \
                `empyrean-testkit::all::federation::persons::a_character_the_view_no_longer_names_leaves_the_friends_panel`, \
                `empyrean-testkit::all::federation::persons::removing_a_row_a_person_friend_listed_removes_the_person_friend`, \
                `empyrean-testkit::all::federation::persons::friends_listed_through_persons_are_never_kept_past_a_restart`, \
                `empyrean-testkit::all::federation::persons::dn_off_takes_the_rows_a_person_friend_listed_out_of_the_panel`, \
                `empyrean-testkit::all::federation::persons::a_view_is_taken_only_for_this_worlds_own_characters_on_the_network`, \
                `empyrean-testkit::all::federation::persons::a_character_made_under_a_linked_characters_name_is_not_its_persons`, \
                `empyrean-testkit::all::federation::persons::clearing_the_friends_list_removes_every_person_friend_however_many`, \
                `empyrean-testkit::all::federation::friends::invented_friends_added_and_removed_leave_no_stand_in_id_once_unused_for_a_day`, \
                `empyrean-testkit::all::federation::friends::the_stand_in_table_keeps_at_most_its_cap_of_ids_nothing_names`, \
                `empyrean-testkit::all::federation::persons::a_linked_characters_friend_is_its_persons_and_an_unlinked_ones_its_own`, \
                `empyrean-testkit::all::federation::persons::linking_carries_a_characters_friends_to_its_person_and_lists_each_once`, \
                `empyrean-testkit::all::federation::persons::unlinking_hands_a_characters_friends_back_to_it`, \
                `empyrean-testkit::all::federation::persons::a_person_view_brings_only_its_worlds_share_of_new_stand_in_ids`, \
                `empyrean-testkit::all::federation::persons::dn_off_pauses_a_linked_characters_link_and_dn_on_resumes_it`, \
                `empyrean-testkit::all::federation::persons::adding_a_friend_past_the_persons_limit_is_refused_with_a_plain_line`",
    },
    Divergence {
        id: "V449",
        kind: "dereth",
        headline: "With the Dereth Network on, the cross-world Global room is carried in the chat \
                   room the hub keeps for the world, seeded from `[federation] global_room` until \
                   it holds one and moved on the hub's operator page or with `@dn admin global`, \
                   and `@dng <text>` (`@dn global <text>`) speaks in it from anywhere; the \
                   world's own rooms are mirrored into Discord as its operator sets them on the \
                   hub, where a player's `/dn say` speaks as one of their own linked characters \
                   under the room's own rules, shown marked `(Discord)` here and on other worlds, \
                   and a name given with that mark names the character; a channel is a tell \
                   address `name@channel` whose lines reach every other member.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::federation::rooms::a_global_room_line_reaches_the_other_worlds_listeners_under_the_speakers_address`, \
                `empyrean-testkit::all::federation::rooms::a_speaker_off_the_network_is_heard_only_on_its_own_world`, \
                `empyrean-testkit::all::federation::rooms::a_channel_is_joined_by_invitation_and_a_tell_to_it_reaches_the_other_members`, \
                `empyrean-testkit::all::federation::rooms::a_tell_to_a_channel_from_a_non_member_is_refused`, \
                `empyrean-testkit::all::federation::rooms::a_room_line_nobody_here_hears_gives_its_speaker_no_stand_in_id`, \
                `empyrean-testkit::all::federation::rooms::a_world_inventing_names_brings_only_so_many_new_stand_in_ids`, \
                `empyrean-testkit::all::federation::rooms::a_room_the_operator_has_turned_off_carries_no_line_from_another_world`, \
                `empyrean-testkit::all::federation::rooms::a_character_too_new_for_the_operator_sends_no_room_line_and_no_channel_request`, \
                `empyrean-testkit::all::federation::rooms::a_world_is_held_to_its_pace_of_room_lines_even_by_a_hub_that_does_not`, \
                `empyrean-testkit::all::federation::rooms::a_line_the_hub_holds_back_tells_its_speaker_it_is_the_worlds_share_of_the_room`, \
                `empyrean-testkit::all::federation::rooms::channel_lines_and_invitations_from_a_hub_that_does_not_pace_them_are_held_to_a_tells_pace`, \
                `empyrean-testkit::all::federation::discord_rooms::a_line_in_a_room_the_hub_mirrors_goes_to_discord_alone_under_the_speakers_address`, \
                `empyrean-testkit::all::federation::discord_rooms::a_room_the_hub_does_not_mirror_for_the_world_sends_nothing`, \
                `empyrean-testkit::all::federation::discord_rooms::the_worlds_own_room_shows_no_line_the_hub_hands_it`, \
                `empyrean-testkit::all::federation::discord_rooms::a_room_a_hub_answers_it_does_not_mirror_keeps_its_lines_here_for_a_minute_telling_nobody`, \
                `empyrean-testkit::all::federation::discord_rooms::a_line_for_discord_is_held_to_the_rooms_rules_and_its_speaker_told_of_discord`, \
                `empyrean-testkit::all::federation::rooms::dng_and_dn_global_reach_the_other_worlds_and_show_here_in_the_carrying_room`, \
                `empyrean-testkit::all::federation::rooms::dng_on_a_world_that_carries_no_global_room_says_so_and_sends_nothing`, \
                `empyrean-testkit::all::federation::rooms::dng_is_held_to_the_rooms_rules`, \
                `empyrean-testkit::all::federation::say::a_line_said_from_discord_is_shown_marked_under_the_characters_own_id_and_sent_on_marked`, \
                `empyrean-testkit::all::federation::say::a_character_not_online_still_says_a_line_from_discord_and_is_told_nothing`, \
                `empyrean-testkit::all::federation::say::a_line_from_discord_in_one_of_the_worlds_own_rooms_goes_to_discord_alone_marked`, \
                `empyrean-testkit::all::federation::say::a_line_from_another_world_said_from_discord_is_shown_marked`, \
                `empyrean-testkit::all::federation::say::a_line_from_discord_is_refused_with_the_reason_and_nothing_is_shown_or_sent`, \
                `empyrean-testkit::all::federation::say::an_olthoi_players_line_from_discord_is_refused_online_or_not`, \
                `empyrean-testkit::all::federation::say::a_line_said_from_discord_is_written_to_the_rooms_chat_log_as_the_characters_marked_line`, \
                `empyrean-testkit::all::federation::say::a_line_from_discord_by_a_banned_accounts_character_is_refused`, \
                `empyrean-testkit::all::federation::say::lines_from_discord_are_held_to_the_characters_pace_of_room_lines`, \
                `empyrean-testkit::all::federation::discord_rooms::a_room_the_hub_stops_mirroring_stops_at_once_and_goes_again_once_mirrored`, \
                `empyrean-testkit::all::federation::setup::a_world_seeds_its_global_room_once_and_the_hubs_room_holds_after`, \
                `empyrean-testkit::all::federation::setup::the_world_carries_the_global_room_where_the_hub_says_at_once`, \
                `empyrean-testkit::all::federation::setup::the_operators_dn_admin_global_asks_the_hub_and_says_where_the_room_is_now`, \
                `empyrean-testkit::all::federation::setup::a_world_keeps_its_rooms_across_a_restart_and_starts_right_without_the_hub`, \
                `empyrean-testkit::all::federation::setup::a_name_given_with_the_discord_mark_names_the_character_without_it`; \
                empyrean-common \
                `empyrean-common::all::config::toml_config::the_global_rooms_setting_is_written_only_when_set_and_discord_mirrors_is_not_read`; \
                empyrean-server \
                `empyrean-server::lib::federation_link::tests::the_settings_global_room_is_roleplay_unless_named_and_none_when_empty`",
    },
    Divergence {
        id: "V450",
        kind: "dereth",
        headline: "With the Dereth Network on, a player can squelch a character or a whole world \
                   on another world, and the operator can block either for everyone.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::federation::squelch::a_squelched_remote_character_is_not_heard_and_sees_only_its_echo`, \
                `empyrean-testkit::all::federation::squelch::squelching_a_world_silences_every_character_of_it`, \
                `empyrean-testkit::all::federation::squelch::an_operator_block_refuses_a_world_for_everyone_and_looks_like_no_one_is_there`, \
                `empyrean-testkit::all::federation::squelch::squelching_a_channel_leaves_it`, \
                `empyrean-testkit::all::federation::squelch::an_operator_block_hides_this_worlds_characters_from_the_blocked_worlds_watches`, \
                `empyrean-testkit::all::federation::squelch::an_invitation_reaches_only_a_character_its_inviter_may_reach`, \
                `empyrean-testkit::all::federation::squelch::a_block_made_while_mutual_friends_are_online_shows_each_offline_to_the_other_at_once`, \
                `empyrean-testkit::all::federation::squelch::lifting_a_block_shows_mutual_friends_to_each_other_again`, \
                `empyrean-testkit::all::federation::squelch::a_character_never_watches_a_friend_on_a_blocked_world`, \
                `empyrean-testkit::all::federation::squelch::lifting_a_block_shows_a_watcher_the_character_does_not_list_what_it_may_see_again`, \
                `empyrean-testkit::all::federation::squelch::a_character_squelches_at_most_so_many_remote_characters_and_worlds`",
    },
    Divergence {
        id: "V451",
        kind: "dereth",
        headline: "With `[federation]` turned on, the world links to a Dereth Network hub; \
                   players put each character on the network with `@dn on`, where anyone there \
                   sees it online, tells it and finds its profile in the network's directory, and \
                   take it off at once with `@dn off`, which tells a linked character its Discord \
                   link is paused until `@dn on`, and a player who asks the hub's site to forget \
                   them has each of their linked characters taken off the network and told so; \
                   `@dn help` lists the commands one line each; the operator's `@dn admin block` \
                   blocks a world or a character, with nothing after it shows the blocks and the \
                   network's state, and `@dn admin global` moves the Global room; with \
                   `[federation]` off, `@dn`, `@dn admin block`, `unblock` and `global` still \
                   answer, saying the world is not on the network; `@dn link` gives a link that \
                   links a character to its player's Discord account. A `[federation]` setting \
                   the world cannot serve stops the server at start-up, and `discord_mirrors`, no \
                   longer read, is named once in the log.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::federation::link::dn_on_puts_one_character_on_the_network_for_anyone_to_see_and_reach_and_dn_off_takes_it_off`, \
                `empyrean-testkit::all::federation::persons::dn_link_asks_the_hub_for_a_code_for_the_character_and_shows_the_link_that_carries_it`, \
                `empyrean-testkit::all::federation::persons::a_character_linked_on_the_site_while_online_is_told_and_its_status_says_so`, \
                `empyrean-testkit::all::federation::link::derethnetwork_is_dn_spelled_out_and_dn_admin_is_the_operators_alone`, \
                `empyrean-testkit::all::federation::link::dn_verify_is_an_admins_and_hands_the_token_to_the_host_never_waiting_on_the_hub`, \
                `empyrean-testkit::all::federation::link::a_tell_sent_while_the_hub_is_away_goes_when_it_returns_within_the_minute`, \
                `empyrean-testkit::all::federation::link::a_tell_the_hub_never_takes_is_dropped_after_a_minute_and_the_sender_told`, \
                `empyrean-testkit::all::federation::link::a_world_that_goes_away_shows_its_characters_offline_without_a_line`, \
                `empyrean-testkit::all::federation::link::a_hub_lost_for_good_answers_a_waiting_tell_that_the_world_is_unreachable`, \
                `empyrean-testkit::all::federation::link::a_burst_of_watches_at_a_reconnect_is_paced_under_the_hubs_limit`, \
                `empyrean-testkit::all::federation::link::an_operator_cannot_rename_a_character_to_an_address_while_the_network_is_on`, \
                `empyrean-testkit::all::federation::link::a_tell_the_link_lost_on_its_way_goes_again_when_the_link_is_back`, \
                `empyrean-testkit::all::federation::link::a_tell_the_hub_holds_for_a_returning_world_is_not_given_up_on_first`, \
                `empyrean-testkit::all::federation::link::a_tell_answered_while_the_senders_link_was_down_is_shown_to_the_sender_as_answered`, \
                `empyrean-testkit::all::federation::friends::invented_friends_added_and_removed_leave_no_stand_in_id_once_unused_for_a_day`, \
                `empyrean-testkit::all::federation::friends::the_stand_in_table_keeps_at_most_its_cap_of_ids_nothing_names`, \
                `empyrean-testkit::all::federation::squelch::with_the_network_off_dn_admin_blocks_nothing_and_says_so`, \
                `empyrean-testkit::all::federation::directory::a_character_on_the_network_is_published_at_once_with_its_page_and_dn_off_takes_it_out`, \
                `empyrean-testkit::all::federation::directory::an_allegiance_goes_under_a_key_of_the_worlds_own_with_its_name_only_once_its_monarch_names_it`, \
                `empyrean-testkit::all::federation::directory::a_patron_is_named_on_its_vassals_page_once_it_is_on_the_network`, \
                `empyrean-testkit::all::federation::directory::a_listed_character_renamed_is_listed_under_its_new_name_and_one_deleted_is_taken_out`, \
                `empyrean-testkit::all::federation::directory::a_character_the_hubs_operator_takes_down_is_told_once_and_sent_no_more_until_its_next_login`, \
                `empyrean-testkit::all::federation::directory::a_listing_the_hub_has_not_answered_survives_a_restart_and_goes_after_the_welcome`, \
                `empyrean-testkit::all::federation::directory::the_age_alone_goes_only_with_another_change_or_at_logout_and_its_option_turned_on_at_once`, \
                `empyrean-testkit::all::federation::verify::a_world_verifies_in_game_by_answering_a_real_hubs_challenge_from_another_address`, \
                `empyrean-testkit::all::federation::verify::a_hub_challenge_is_answered_only_while_dn_verify_waits_once_for_each_nonce`, \
                `empyrean-testkit::all::federation::verify::a_world_with_the_network_off_drops_the_hubs_challenge`, \
                `empyrean-testkit::all::federation::link::dn_help_is_one_line_per_command_and_the_removed_commands_are_gone`, \
                `empyrean-testkit::all::federation::conformance::empyrean_passes_every_world_check`; \
                empyrean-server \
                `empyrean-server::lib::federation_link::tests::dn_verify_goes_to_the_hubs_verification_route_with_the_worlds_key`, \
                `empyrean-server::lib::federation_link::tests::a_verification_answer_is_a_line_for_whoever_typed_it`, \
                `dereth-network-link::lib::tests::a_hub_address_is_wss_or_loopback_ws`, \
                `empyrean-server::lib::federation_link::tests::a_store_it_cannot_read_is_refused_rather_than_started_over`, \
                `empyrean-server::lib::federation_link::tests::the_store_is_saved_with_its_next_stand_in_id_moved_on`, \
                `empyrean-server::lib::federation_link::tests::ids_given_faster_than_the_save_pace_are_never_given_again_after_a_crash`, \
                `empyrean-server::lib::federation_link::tests::a_copy_for_the_writer_shares_the_table_and_every_record_and_keeps_what_it_was_handed`, \
                `empyrean-server::lib::federation_link::tests::one_pump_hands_the_world_at_most_its_budget_of_frames`, \
                `dereth-network-link::lib::tests::a_hub_sending_faster_than_the_world_takes_its_frames_loses_the_link`, \
                `empyrean-server::lib::federation_link::tests::while_dn_verify_waits_the_pump_posts_back_the_challenge_its_game_port_heard`, \
                `empyrean-server::all::config::config_discovery::a_federation_setting_that_cannot_be_served_stops_start_up`; \
                empyrean-net \
                `empyrean-net::all::net::hub_challenge::a_hub_challenge_on_the_game_port_is_kept_for_the_world_and_never_answered`, \
                `empyrean-net::all::net::hub_challenge::with_the_network_off_a_hub_challenge_is_dropped_as_aces_packet_reader_drops_it`; \
                empyrean-world \
                `empyrean-world::all::players::chargen::a_name_holding_the_network_separator_is_banned_only_while_the_network_is_on`, \
                `empyrean-world::lib::federation::commands::tests::help_is_one_plain_line_per_command`; \
                empyrean-command \
                `empyrean-command::all::commands::empyrean_commands::the_network_commands_are_rows_of_their_own_after_aces`; \
                empyrean-common \
                `empyrean-common::all::config::toml_config::every_kept_key_parses`, \
                `empyrean-common::all::config::toml_config::the_global_rooms_old_setting_name_is_an_error_naming_the_new_one`",
    },
    Divergence {
        id: "V452",
        kind: "dereth",
        headline: "A developer can have a running world read its data overlay again and build \
                   landblocks again from it, with the places the world sets itself, with \
                   `reload-dat-overlay`, which a world builder runs after each change it writes.",
        tests: "`empyrean-world::all::physics::dat_statics::real_content::a_landblock_built_again_over_a_new_overlay_stands_its_statics_where_that_overlay_puts_them`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_loaded_landblock_built_again_makes_its_objects_again_over_the_new_statics`, \
                `empyrean-command::all::commands::empyrean_commands::reload_dat_overlay_answers_on_the_console_and_takes_landblocks_as_xxyy`; \
                `empyrean-command::all::commands::empyrean_commands::overlay_revision_rejection_names_the_exact_revision_and_keeps_the_world`; \
                `empyrean-world::all::world::served_layer::a_reload_of_the_overlay_keeps_the_dungeon_the_world_uses_and_its_start_list`",
    },
    Divergence {
        id: "V453",
        kind: "dereth",
        headline: "The console can make a playtest character a believable player of a chosen \
                   level and heritage, with gear, a kit, augmentations, titles and quests, \
                   preview its gear before making it, make one new, restore it from a backup that \
                   keeps its character record, export it to a character file, and move and buff \
                   one in the world whatever its access level.",
        tests: "`empyrean-command::all::commands::playtest_character::*`, \
                `empyrean-command::all::commands::playtest_extras::*`, \
                `empyrean-command::all::commands::playtest_gear::*`, \
                `empyrean-command::all::commands::character_file::*`, \
                `empyrean-world::all::magic::enchantments::the_consoles_buffs_reach_a_player_whose_own_sentinel_buff_casts_nothing`, \
                `empyrean-world::all::players::login::a_character_enters_at_its_accounts_access_level_an_admins_body_on_a_players_account_attackable`",
    },
    Divergence {
        id: "V454",
        kind: "fix",
        headline: "Clean client exits release the account after player cleanup and queued saves, \
                   allowing immediate relogin without the final-packet delay.",
        tests: "`empyrean-testkit::all::login::account_login::*`, \
                `empyrean-net::all::net::session_lifecycle::*`",
    },
    Divergence {
        id: "V455",
        kind: "dereth",
        headline: "The console's new `save-world` command saves every player and the world now, \
                   as a clean shutdown does, without stopping it, and says `Saved.` once it is \
                   written.",
        tests: "`empyrean-command::all::commands::empyrean_commands::save_world_saves_now_and_says_saved_once_the_database_has_answered`",
    },
    Divergence {
        id: "V456",
        kind: "dereth",
        headline: "A world takes console commands and shows its console to programs on the same \
                   computer that can read the secret in its folder, such as the launcher, unless \
                   `admin_channel = false`.",
        tests: "`empyrean-server::all::status::admin_channel::the_channel_writes_where_it_listens_and_a_new_secret_in_the_servers_folder_and_removes_them`, \
                `empyrean-server::all::status::admin_channel::a_connection_that_does_not_begin_with_the_secret_is_closed_without_a_word`, \
                `empyrean-server::all::status::admin_channel::with_the_secret_a_program_reads_the_console_and_its_commands_reach_the_world`, \
                `empyrean-server::all::status::admin_channel::at_most_four_programs_are_connected_at_once`, \
                `empyrean-server::all::config::admin_channel_end_to_end::a_service_world_takes_commands_and_sends_its_log_over_its_admin_channel`",
    },
    Divergence {
        id: "V457",
        kind: "fix",
        headline: "A house added to a world after retail, which the retail table of root houses \
                   does not list, finds its root house by its links (the house of its id that \
                   holds the slumlord) instead of answering for itself.",
        tests: "`empyrean-world::all::content::housing::a_house_the_retail_table_does_not_list_answers_to_the_house_of_its_id_holding_its_slumlord`",
    },
    Divergence {
        id: "V458",
        kind: "arch",
        headline: "With publishing switched on, the status endpoint also serves the world's \
                   portal table, where each placed portal leads and its level limits, and its \
                   places, where its lifestones, portals, vendors and people stand, or the towns \
                   and landmarks a world's own data or its era names instead; the status document \
                   names both.",
        tests: "empyrean-server \
                `empyrean-server::all::status::portal_table::the_portal_table_lists_placed_portals_in_order_with_land_cells_limits_and_escaped_names`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::portals_are_not_served_unless_publishing_is_on`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::published_portals_are_served_as_tab_separated_values`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::the_portal_table_is_built_off_the_endpoint_and_answered_as_not_ready_until_it_is`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::the_places_list_lifestones_portals_vendors_and_people_but_no_monster_or_hidden_thing`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::the_places_read_as_the_clients_place_store_every_one_published`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::the_places_are_served_and_the_status_document_names_both_documents`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::a_worlds_own_places_are_published_in_place_of_its_places`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::without_its_own_places_file_a_world_publishes_only_its_places`; \
                empyrean-server \
                `empyrean-server::all::status::places_real_content::the_real_worlds_places_are_its_lifestones_portals_vendors_and_people`; \
                empyrean-server \
                `empyrean-server::all::status::portal_table::an_era_that_names_its_own_places_publishes_its_towns_and_landmarks_as_the_worlds_own_names`; \
                empyrean-server \
                `empyrean-server::all::status::era_places_real_content::an_infiltration_worlds_server_names_its_eras_towns_as_its_own_and_an_end_of_retail_worlds_does_not`. \
                A client patched in session gets the names a converted world's overlay folder \
                gives its towns and landmarks",
    },
    Divergence {
        id: "V459",
        kind: "dereth",
        headline: "With `allow_character_import` turned on, the console's `import-character` \
                   brings a character exported from another Empyrean world into an account, with \
                   new object ids, after checking its era, its classes and its stats.",
        tests: "`empyrean-command::all::commands::character_file::*`, \
                `empyrean-store::all::persistence::character_file::*`",
    },
    Divergence {
        id: "V460",
        kind: "dereth",
        headline: "The console can import a loot table into a running world, and draw one without \
                   making anything, for a world builder's live loop.",
        tests: "empyrean-testkit::all::commands::treasure_commands::*",
    },
    Divergence {
        id: "V461",
        kind: "era",
        headline: "The Launch profile loses unspent creation credits and has no skill alteration, \
                   augmentation purchases, PK Lite or Marketplace recall; a world can turn each \
                   back on.",
        tests: "`empyrean-common::lib::era::tests::launch_has_its_caps_skills_heritages_and_none_of_the_later_actions`; \
                `empyrean-common::lib::era::tests::launch_configuration_turns_later_actions_and_rules_on_one_by_one`; \
                `empyrean-world::all::players::chargen::launch_discards_only_validated_creation_remainders_and_saves_the_result`; \
                `empyrean-testkit::all::interactions::launch_gates::skills_and_recalls::*`; \
                `empyrean-testkit::all::interactions::launch_gates::augmentations::*`",
    },
    Divergence {
        id: "V462",
        kind: "dereth",
        headline: "The importer prepares reproducible ac1999 world-base candidates with explicit \
                   unsupported-content records.",
        tests: "`empyrean-import::all::import::world_base::*`, \
                `empyrean-world::all::world::launch_content::play::*`",
    },
    Divergence {
        id: "V463",
        kind: "dereth",
        headline: "Recipes may require current health, stamina or mana before use, while their \
                   existing outcome modifications apply the costs.",
        tests: "`empyrean-content::all::content::recipe_vitals::*`; \
                `empyrean-import::all::import::world_base::supported_vital_costs_are_restored_only_in_the_empyrean_extension`; \
                `empyrean-world::all::content::crafting::recipe_vital_thresholds_accept_exact_values_and_reject_each_shortfall`; \
                `empyrean-world::all::content::crafting::recipe_completion_rechecks_depleted_vitals_without_spending_resources`; \
                `empyrean-world::all::content::crafting::successful_recipe_charges_vital_costs_once`; \
                `empyrean-world::all::content::crafting::failed_recipe_does_not_charge_success_only_vital_costs`; \
                `empyrean-world::all::content::crafting::recipe_without_vital_requirements_preserves_legacy_behavior`",
    },
    Divergence {
        id: "V464",
        kind: "era",
        headline: "Launch War and Life projectiles cannot critically hit, and player War Magic \
                   projectile damage has no skill bonus.",
        tests: "`empyrean-common::lib::era::tests::launch_disables_later_original_school_magic_bonuses_independently_of_monster_scaling`; \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::*`",
    },
    Divergence {
        id: "V465",
        kind: "era",
        headline: "Launch grants no post-death lifestone immunity or one-hour minimum lifetime \
                   for new nonempty player corpses.",
        tests: "`empyrean-common::lib::era::tests::launch_has_no_lifestone_immunity_while_later_eras_keep_it`; \
                `empyrean-world::all::players::death_xp::launch_lifestone::*`; \
                `empyrean-world::all::magic::spellcasting::launch_lifestone_flags_do_not_resist_spells_or_stop_projectile_damage`; \
                `empyrean-world::all::players::death_xp::launch_corpse_decay::*`",
    },
    Divergence {
        id: "V466",
        kind: "dereth",
        headline: "Worlds built from ac1999 generate loot from their imported six-group source \
                   profiles, including their item mutations, colors, spells and activation \
                   requirements.",
        tests: "`empyrean-content::all::content::source_loot::*`; \
                `empyrean-world::all::content::source_loot::*`; \
                `empyrean-import::all::import::world_base::*`; \
                `empyrean-testkit::all::commands::treasure_commands::*`; \
                `empyrean-server::all::boot::database_manager::launch_startup_refuses_missing_source_policy_and_local_loot_dependencies`",
    },
    Divergence {
        id: "V467",
        kind: "era",
        headline: "Launch grants a source-reconstructed starter kit and formula supplies, \
                   preserving later-era kits.",
        tests: "`empyrean-world::all::players::chargen::launch_starters::*`",
    },
    Divergence {
        id: "V468",
        kind: "era",
        headline: "Launch Life Magic transfers waste overflow rather than reduce their source \
                   cost.",
        tests: "`empyrean-world::all::magic::spell_effects::launch_transfers::*`",
    },
    Divergence {
        id: "V469",
        kind: "era",
        headline: "Launch item enchantments require selecting individual items instead of \
                   targeting a character to enchant equipped gear.",
        tests: "`empyrean-common::lib::era::tests::launch_item_redirection_is_separate_from_item_spell_auras`; \
                `empyrean-world::all::magic::enchantments::launch_targeting::*`",
    },
    Divergence {
        id: "V470",
        kind: "era",
        headline: "Launch has no attribute-derived stamina, regeneration and resistance benefits; \
                   a world can turn them on.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::*`",
    },
    Divergence {
        id: "V471",
        kind: "era",
        headline: "Launch component burning has no direct casting-skill discount; exact launch \
                   and fizzle rates remain unverified.",
        tests: "`empyrean-common::lib::era::tests::launch_component_burn_has_no_direct_skill_discount`; \
                `empyrean-world::all::magic::spellcasting::launch_component_burn::*`",
    },
    Divergence {
        id: "V472",
        kind: "era",
        headline: "In Launch, @lifestone kills the character (it became a recall in April 2002), \
                   and there is no @die or PK arena recall.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::deaths_and_arenas::*`; \
                `dereth-client-runtime::lib::interaction::tests::launch_lifestone_asks_to_kill_the_character_and_sends_only_on_yes`",
    },
    Divergence {
        id: "V473",
        kind: "era",
        headline: "In Launch, dagger damage scales with Strength, as it did until March 2000.",
        tests: "`empyrean-world::all::combat::player_combat::launch_daggers_take_strength_and_later_daggers_coordination`; \
                `empyrean-common::lib::era::tests::launch_plays_its_own_dated_formulas`",
    },
    Divergence {
        id: "V474",
        kind: "era",
        headline: "In Launch, every death loses half the coins carried and at least one item, \
                   worn ones included.",
        tests: "`empyrean-world::all::players::death_xp::launch_death_rules::launch_deaths_lose_coins_and_items_at_every_level`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::a_launch_death_at_level_one_loses_the_most_valuable_item_wielded_or_not`",
    },
    Divergence {
        id: "V475",
        kind: "era",
        headline: "In Launch, a character has at most two corpses in the world; a third makes the \
                   oldest decay and drop its items. Infiltration and later worlds have no limit, \
                   where retail had one.",
        tests: "`empyrean-world::all::players::death_xp::launch_death_rules::a_third_launch_corpse_makes_the_oldest_decay_and_leave_its_items`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::a_saved_corpse_on_a_landblock_not_loaded_counts_and_decays_when_it_loads`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::later_eras_keep_a_third_corpse_and_its_elders`",
    },
    Divergence {
        id: "V476",
        kind: "era",
        headline: "Launch gives the killer 15 seconds and keeps empty corpses. Later worlds can \
                   reserve loot for 30 or 90 seconds and change when unclaimed items disappear.",
        tests: "`empyrean-world::all::players::death_xp::launch_death_rules::launch_monster_corpses_lie_ninety_seconds_and_leave_their_loot`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::a_launch_monster_leaves_even_low_centered_loot_on_the_ground`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::a_launch_monster_corpse_is_its_killers_for_fifteen_seconds`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::the_thirty_second_lock_outlasts_the_change_to_five_minute_corpses_and_then_triples`; \
                `empyrean-world::all::players::death_xp::launch_death_rules::launch_empty_corpses_last_their_full_time`",
    },
    Divergence {
        id: "V477",
        kind: "era",
        headline: "A world will not start on data files from another era than its own unless its \
                   operator allows it.",
        tests: "`empyrean-server::all::config::dat_identity::*`; \
                `empyrean-common::all::config::toml_config::the_era_section_can_allow_other_data_files`",
    },
    Divergence {
        id: "V478",
        kind: "era",
        headline: "In Launch, players cannot permit others to loot their corpses, as before April \
                   2001.",
        tests: "`empyrean-world::all::players::death_xp::launch_corpse_notices_and_permits::*`",
    },
    Divergence {
        id: "V479",
        kind: "era",
        headline: "In Launch, a death does not tell the player where the corpse lies, as before \
                   May 2001.",
        tests: "`empyrean-world::all::players::death_xp::launch_corpse_notices_and_permits::a_launch_death_does_not_tell_where_the_corpse_lies`",
    },
    Divergence {
        id: "V480",
        kind: "era",
        headline: "In Launch, allegiances have no message of the day or broadcasts, as before \
                   June 2001.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::allegiance_administration::*`",
    },
    Divergence {
        id: "V481",
        kind: "era",
        headline: "In Launch, an oath of allegiance binds at once, without asking the patron, as \
                   before March 2002.",
        tests: "`empyrean-testkit::all::social::allegiance::a_launch_oath_binds_without_asking_the_patron`",
    },
    Divergence {
        id: "V482",
        kind: "era",
        headline: "In Launch, no one can be booted from an allegiance, as before April 2002.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::allegiance_administration::*`",
    },
    Divergence {
        id: "V483",
        kind: "era",
        headline: "In Launch, allegiances have no officers, bans or booting from the allegiance \
                   room, as before May 2004; before May 2006 they have no officer titles, lock or \
                   gag.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::allegiance_administration::*`",
    },
    Divergence {
        id: "V484",
        kind: "era",
        headline: "Before May 2006, allegiances cannot be named.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::allegiance_administration::*`",
    },
    Divergence {
        id: "V485",
        kind: "era",
        headline: "In Launch, every fellowship shares experience by level and takes only those within \
                   ten levels of its leader, as before December 2000.",
        tests: "`empyrean-world::all::social::fellowship::an_early_fellowship_shares_by_level_and_takes_those_within_ten_levels`, \
                `empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_fellowship_shares_experience_whatever_its_founder_asks`",
    },
    Divergence {
        id: "V486",
        kind: "era",
        headline: "In Launch, a trade note sells at 10% over its value and cashes in full only at \
                   the vendor that sold it.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_trade_note_cashes_in_full_only_at_its_issuer`",
    },
    Divergence {
        id: "V487",
        kind: "era",
        headline: "In Launch, appraising a guarded item takes the appraisal skill for its kind, \
                   as before May 2002.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_appraisal_of_a_guarded_item_needs_the_skill`",
    },
    Divergence {
        id: "V488",
        kind: "era",
        headline: "In Launch, war spells deal the damage their 1999 descriptions state.",
        tests: "`empyrean-world::all::world::launch_content::spell_ranges::*`",
    },
    Divergence {
        id: "V489",
        kind: "era",
        headline: "In Launch, no fellowship shares loot.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_fellowship_shares_no_loot_whatever_its_founder_saved`",
    },
    Divergence {
        id: "V490",
        kind: "era",
        headline: "In Launch, every fellowship invitation asks.",
        tests: "`empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_invitation_asks_whatever_the_invited_player_saved`",
    },
    Divergence {
        id: "V491",
        kind: "era",
        headline: "In Launch, a fellowship can't be opened or handed to another leader, and ends when \
                   its leader leaves.",
        tests: "`empyrean-world::all::social::fellowship::a_fellowship_ends_with_its_leader_before_leadership_could_pass_on`, \
                `empyrean-testkit::all::interactions::launch_gates::fellowships_appraisal_and_notes::a_launch_fellowship_cannot_be_opened`",
    },
    Divergence {
        id: "V492",
        kind: "era",
        headline: "In Launch, allegiances have no chat room.",
        tests: "`empyrean-testkit::all::social::allegiance::a_launch_world_has_no_allegiance_chat_room`",
    },
    Divergence {
        id: "V493",
        kind: "era",
        headline: "In Launch, a skill specialized at creation starts at rank 10 as free \
                   experience.",
        tests: "`empyrean-world::all::players::chargen::launch_starters::a_launch_creation_bonus_is_experience_worth_its_ranks`",
    },
    Divergence {
        id: "V494",
        kind: "era",
        headline: "In Launch, a spell's allowed targets come from its formula.",
        tests: "`empyrean-world::all::magic::spellcasting::an_item_spell_tested_on_what_its_formula_admits_ends_and_the_player_can_cast_again`",
    },
    Divergence {
        id: "V495",
        kind: "era",
        headline: "In Launch, a character logs out with the lifestone gesture.",
        tests: "`empyrean-world::all::physics::motion::a_character_logs_out_with_the_lifestone_gesture_on_a_table_without_a_logout_gesture`",
    },
    Divergence {
        id: "V496",
        kind: "era",
        headline: "The configuration file sets how many characters an account holds. Without it, \
                   every era has 11, where retail began with five.",
        tests: "`empyrean-world::all::world::server_properties::an_account_holds_eleven_characters_in_every_era_unless_the_operator_says_otherwise`",
    },
    Divergence {
        id: "V497",
        kind: "era",
        headline: "On a world whose files number sounds and effects differently, the right \
                   records play.",
        tests: "`empyrean-world::all::world::effect_numbers::a_world_speaks_the_numbers_its_own_later_files_hold`",
    },
    Divergence {
        id: "V498",
        kind: "era",
        headline: "Before September 2005, the game's chat rooms don't exist.",
        tests: "`empyrean-world::all::net::messages::a_world_without_chat_rooms_uses_none_unless_the_network_room_needs_one`",
    },
    Divergence {
        id: "V499",
        kind: "era",
        headline: "In Launch, the first login's welcome popup is empty: the Welcome Letter \
                   greets a new character instead.",
        tests: "`empyrean-world::all::world::server_properties::a_launch_world_has_no_first_login_welcome_unless_the_operator_writes_one`",
    },
    Divergence {
        id: "V500",
        kind: "era",
        headline: "In Launch, weapon hits skip a creature's innate resistance.",
        tests: "`empyrean-world::all::world::launch_content::play::a_launch_skulker_takes_a_weapons_hit_without_its_innate_resistances`",
    },
    Divergence {
        id: "V501",
        kind: "era",
        headline: "In Launch, creatures pay experience by their level.",
        tests: "`empyrean-world::all::world::launch_content::play::a_launch_creature_pays_the_level_curve_unless_it_sets_its_own`",
    },
    Divergence {
        id: "V502",
        kind: "era",
        headline: "In Launch, a spell weakens as you repeat it and recovers with time.",
        tests: "`empyrean-world::all::magic::spellcasting::a_successful_cast_spends_its_spells_charge_tells_the_client_and_lasts_by_it`",
    },
    Divergence {
        id: "V503",
        kind: "era",
        headline: "In Launch, spells grow weaker the more the whole world casts them.",
        tests: "`empyrean-world::all::magic::spellcasting::a_successful_cast_spends_the_worlds_value_and_says_how_strong_the_magic_felt`",
    },
    Divergence {
        id: "V504",
        kind: "era",
        headline: "A world can turn portal storms on.",
        tests: "",
    },
    Divergence {
        id: "V505",
        kind: "era",
        headline: "In Launch, spell rules work with the 1999 data's categories.",
        tests: "`empyrean-world::all::world::launch_content::spell_ranges::a_launch_spell_is_read_by_the_later_category_and_stacks_by_its_own`",
    },
    Divergence {
        id: "V506",
        kind: "era",
        headline: "In Launch, items have no wield requirements.",
        tests: "`empyrean-world::all::world::launch_content::play::a_launch_lugian_mace_is_wielded_at_any_skill`",
    },
    Divergence {
        id: "V507",
        kind: "robustness",
        headline: "A wield requirement on a stat the character lacks refuses the item.",
        tests: "`empyrean-world::all::inventory::player_inventory::a_wield_requirement_on_a_missing_stat_counts_it_as_zero`",
    },
    Divergence {
        id: "V508",
        kind: "robustness",
        headline: "A world that runs no pass for `server.watchdog_seconds` stops with a failure, \
                   so it can be restarted.",
        tests: "`empyrean-world::all::world::world_watch::a_world_that_runs_no_pass_for_the_limit_is_stopped_once`, \
                `empyrean-world::all::world::world_watch::a_world_still_running_passes_is_not_stopped_and_its_end_ends_the_watch`, \
                `empyrean-world::all::world::world_watch::only_looks_in_a_row_at_a_running_world_count`, \
                `empyrean-world::all::world::world_loop::the_world_loop_counts_its_passes_and_ends_the_watch_when_it_stops`",
    },
    Divergence {
        id: "V509",
        kind: "era",
        headline: "In Launch, a spell's tapers are the account's own.",
        tests: "`empyrean-dat::lib::file_types::spell_table::target_type_tests::a_table_naming_no_formula_versions_takes_the_first`, \
                `empyrean-dat::lib::file_types::spell_table::target_type_tests::a_table_naming_a_formula_version_keeps_them`",
    },
    Divergence {
        id: "V510",
        kind: "dereth",
        headline: "Joining the network turns on listening to the room that carries Global.",
        tests: "`empyrean-testkit::all::federation::rooms::joining_the_network_turns_on_the_global_room_and_turning_it_off_stays_off`, \
                `empyrean-testkit::all::federation::rooms::a_character_already_listening_joins_with_nothing_more_said`, \
                `empyrean-testkit::all::federation::rooms::joining_on_a_world_that_carries_no_global_room_turns_nothing_on`",
    },
    Divergence {
        id: "V511",
        kind: "era",
        headline: "In Launch, a missile loses attack skill as its target nears the limit of the \
                   weapon's reach. In Infiltration it loses less, and only past half the outdoor \
                   radar's range.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_shot_loses_14_percent_of_its_skill_at_85_percent_of_reach_and_half_at_the_limit`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_long_shot_has_less_attack_skill`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_players_long_shot_has_less_attack_skill`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_shot_at_half_its_reach_keeps_nearly_all_its_skill`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_arrow_records_the_range_it_left_the_bow_at`, \
                `empyrean-world::all::monsters::monster_ai::a_long_shot_at_the_end_of_retail_keeps_all_its_attack_skill`, \
                `empyrean-world::all::monsters::monster_ai::the_reduced_penalty_starts_at_half_the_radar_and_ends_at_a_fifth`, \
                `empyrean-world::all::monsters::monster_ai::an_infiltration_long_shot_pays_the_reduced_penalty`",
    },
    Divergence {
        id: "V512",
        kind: "era",
        headline: "In Launch, enchantments last longer the higher their level.",
        tests: "`empyrean-world::all::magic::launch_spell_fixes::a_launch_enchantment_lasts_by_its_level`, \
                `empyrean-world::all::magic::launch_spell_fixes::a_launch_war_spell_keeps_the_tables_duration`, \
                `empyrean-world::all::magic::launch_spell_fixes::only_launch_changes_the_tables_numbers`, \
                `empyrean-world::all::magic::launch_spell_fixes::a_launch_world_leaves_the_table_it_read_alone`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixes_change_the_durations_of_1123_enchantments_in_the_1999_table`, \
                `empyrean-world::all::world::launch_content::spell_fixes::a_world_whose_overlay_carries_the_fixed_table_plays_every_spell_as_the_fixes_do`",
    },
    Divergence {
        id: "V513",
        kind: "era",
        headline: "In Launch, harm and drain spells on others reach less far, and portal spells \
                   are harder to cast.",
        tests: "`empyrean-world::all::magic::launch_spell_fixes::a_launch_harm_or_drain_on_another_reaches_less_far`, \
                `empyrean-world::all::magic::launch_spell_fixes::launch_portal_spells_and_rejuvenation_vi_have_more_power`, \
                `empyrean-world::all::magic::launch_spell_fixes::only_launch_changes_the_tables_numbers`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixes_shorten_the_range_of_36_spells_in_the_1999_table`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixes_raise_the_power_of_6_spells_in_the_1999_table`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixes_leave_every_spells_name_text_formula_and_mana_as_the_1999_table_has_them`, \
                `empyrean-world::all::world::launch_content::spell_fixes::a_world_whose_overlay_carries_the_fixed_table_plays_every_spell_as_the_fixes_do`, \
                `empyrean-world::all::world::launch_content::spell_fixes::an_overlay_table_without_the_rule_fixes_plays_differently_from_the_fixes`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixed_table_changes_7_formulas_5_texts_and_the_codes_numbers`",
    },
    Divergence {
        id: "V514",
        kind: "era",
        headline: "In Launch, Imperil Other can be resisted.",
        tests: "`empyrean-world::all::magic::launch_spell_fixes::launch_imperil_other_is_resistable_at_every_level`, \
                `empyrean-world::all::magic::launch_spell_fixes::only_launch_changes_the_tables_numbers`, \
                `empyrean-world::all::world::launch_content::spell_fixes::the_fixes_make_6_spells_of_the_1999_table_resistable`, \
                `empyrean-world::all::world::launch_content::spell_fixes::a_world_whose_overlay_carries_the_fixed_table_plays_every_spell_as_the_fixes_do`",
    },
    Divergence {
        id: "V515",
        kind: "era",
        headline: "In Launch, a thrown weapon's speed and reach come from the thrower's Strength \
                   and the weapon's weight.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_stronger_character_throws_a_light_weapon_farther`, \
                `empyrean-world::all::monsters::monster_ai::a_heavier_weapon_falls_shorter_and_nothing_under_burden_15_flies_farther`, \
                `empyrean-world::all::monsters::monster_ai::a_throw_reaches_at_least_3_meters_and_at_most_80`, \
                `empyrean-world::all::monsters::monster_ai::a_lugian_throws_its_boulder_far_past_what_a_player_can`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_throwers_speed_and_reach_come_from_its_strength_and_the_weapons_burden`, \
                `empyrean-world::all::monsters::monster_ai::a_stack_of_thrown_weapons_flies_as_far_as_one_of_them`, \
                `empyrean-world::all::monsters::monster_ai::a_strength_enchantment_throws_farther`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_is_refused_past_its_own_reach`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monster_measures_its_range_by_its_throw`, \
                `empyrean-world::all::monsters::monster_ai::the_long_range_penalty_measures_a_throw_by_the_throwers_reach`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_real_throw_carries_its_share_of_its_own_reach`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_throw_flies_at_nine_tenths_of_the_throwers_speed_and_stops_at_its_limit`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_thrown_weapon_shows_the_examiners_own_range`, \
                `empyrean-world::all::monsters::monster_ai::outside_launch_a_throw_keeps_aces_numbers_whatever_the_strength`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_bow_ignores_strength`",
    },
    Divergence {
        id: "V516",
        kind: "era",
        headline: "In Launch, missiles fly at 0.9 of their speed, or 1.25 with Use Fast Missiles, \
                   on a flatter long arc, and reach no less far.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_launch_missile_leaves_at_0_9_of_its_speed_or_1_25_with_use_fast_missiles`, \
                `empyrean-world::all::monsters::monster_ai::outside_launch_a_missile_keeps_aces_speeds`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_bow_and_throw_reach_as_far_at_either_speed`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_shot_at_99_percent_of_reach_has_an_arc_at_the_slow_speed`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_arc_lands_on_a_still_target_in_distance_over_speed`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_arc_lands_where_a_moving_target_will_be`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_arc_at_a_target_it_cannot_catch_flies_at_where_it_is`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_leads_a_moving_target_only_with_the_option_and_a_monster_always`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monster_shoots_at_90_percent_of_reach_and_not_past_it`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_throw_flies_at_nine_tenths_of_the_throwers_speed_and_stops_at_its_limit`",
    },
    Divergence {
        id: "V517",
        kind: "era",
        headline: "In Launch, a missile's stamina comes from its weapon: 2 for a bow, 3 for a \
                   crossbow or atlatl, and a throw's from its weight and any shield; a shooter \
                   short of it lands with half its skill.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_throw_costs_its_burden_over_140_rounded_and_at_least_1`, \
                `empyrean-world::all::monsters::monster_ai::a_shield_adds_its_burden_over_900_600_or_300_by_the_third_of_the_bar`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_throw_pays_for_one_item_whatever_the_stack_weighs`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_bow_shot_costs_2_and_a_crossbow_or_atlatl_shot_3`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_players_shot_takes_its_launchers_cost_from_stamina`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_short_of_stamina_for_a_shot_still_shoots_and_is_told_so`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_shot_takes_its_launchers_cost_and_flies_when_it_cannot_pay`, \
                `empyrean-world::all::monsters::monster_ai::outside_launch_a_shot_pays_aces_stamina_and_a_monsters_nothing`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_players_throw_takes_its_cost_from_stamina`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_with_exactly_the_cost_is_not_short_of_stamina`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_short_of_stamina_still_throws_and_is_told_so`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_throw_takes_its_cost_and_flies_when_it_cannot_pay`, \
                `empyrean-world::all::monsters::monster_ai::a_throw_short_of_stamina_arrives_with_half_its_throwers_skill`, \
                `empyrean-world::all::monsters::monster_ai::outside_launch_a_throw_pays_aces_stamina_and_arrives_with_all_its_skill`, \
                `empyrean-common::lib::era::tests::only_launch_charges_a_missile_by_its_weapon`",
    },
    Divergence {
        id: "V518",
        kind: "era",
        headline: "In Launch, a missile shot with very little skill behind it can go wild, \
                   veering aside, and the shooter is told it misfired.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_shot_goes_wild_by_the_skill_behind_it`, \
                `empyrean-world::all::monsters::monster_ai::a_wild_shot_turns_aside_at_its_ground_speed_and_rises_by_its_loft`, \
                `empyrean-world::all::monsters::monster_ai::a_shot_goes_wild_by_the_skill_it_will_hit_with`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_player_with_no_skill_sends_half_its_shots_wild_and_is_told_so`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monster_with_little_skill_sends_shots_wild_unannounced`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_archer_with_skill_does_not_send_shots_wild`, \
                `empyrean-world::all::monsters::monster_ai::outside_launch_no_shot_goes_wild`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_players_real_shot_can_go_wild`, \
                `empyrean-world::all::monsters::monster_ai::a_launch_monsters_real_shot_can_go_wild`, \
                `empyrean-common::lib::era::tests::only_launch_scatters_a_missile`",
    },
    Divergence {
        id: "V519",
        kind: "dereth",
        headline: "A Dereth client is sent a world's data patch over one stream when it asks and \
                   can reach it (over TCP, or in the browser over a second WebSocket), with the \
                   world's manifest ahead of the records when it takes it there, and as before \
                   when it cannot.",
        tests: "`empyrean-world::all::net::bulk_patch::a_client_that_asks_is_offered_the_patch_as_a_stream_that_opens_once`, \
                `empyrean-world::all::net::bulk_patch::a_client_that_does_not_ask_is_patched_over_udp_as_before`, \
                `empyrean-world::all::net::bulk_patch::a_world_with_the_stream_off_patches_a_client_that_asks_as_before`, \
                `empyrean-world::all::net::bulk_patch::what_a_client_declines_goes_over_udp_once_however_it_is_split`, \
                `empyrean-world::all::net::bulk_patch::an_offer_nobody_collects_goes_over_udp`, \
                `empyrean-world::all::net::bulk_patch::the_overlay_a_client_takes_holds_the_same_bytes_whichever_way_its_records_came`, \
                `empyrean-world::all::net::bulk_patch::an_overlay_record_is_compressed_once_and_every_client_is_sent_that_copy`, \
                `empyrean-world::all::net::bulk_patch::a_client_that_takes_the_manifest_from_the_stream_reads_it_there_ahead_of_every_record`, \
                `empyrean-world::all::net::bulk_patch::a_client_that_does_not_take_the_manifest_from_the_stream_is_served_as_before`, \
                `empyrean-world::all::net::bulk_patch::a_client_that_lacks_the_streams_manifest_is_sent_it_over_udp_once_ahead_of_its_records`, \
                `empyrean-world::all::net::bulk_patch::a_manifest_whose_stream_is_not_collected_not_offered_or_off_goes_over_udp`, \
                `empyrean-world::all::net::bulk_patch_load::a_connection_past_the_cap_is_closed_unread_and_its_token_still_opens_the_stream_later`, \
                `empyrean-world::all::net::bulk_patch_load::many_clients_at_once_stay_within_the_cap_and_every_thread_ends`, \
                `empyrean-world::all::net::bulk_patch_load::a_ticket_opens_once_only_with_its_token_and_from_its_sessions_address`, \
                `empyrean-world::all::net::bulk_patch_load::a_connection_that_never_says_hello_is_closed`, \
                `empyrean-world::lib::managers::bulk_patch::tests::a_client_whose_socket_fills_mid_stream_is_waited_for_and_takes_every_byte_once`, \
                `empyrean-world::lib::managers::bulk_patch::tests::a_client_that_takes_nothing_for_the_whole_bound_is_dropped`, \
                `empyrean-world::lib::managers::bulk_patch::tests::any_other_socket_error_ends_the_stream_at_once`, \
                `empyrean-relay::lib::exchange_tests::exchange::a_client_asking_for_the_patch_as_a_stream_is_served_as_before`, \
                `empyrean-world::all::net::bulk_patch::a_client_over_the_websocket_is_offered_the_stream_only_when_the_endpoint_serves_it`, \
                `empyrean-world::lib::managers::bulk_patch::tests::a_hello_over_the_websocket_takes_the_tcp_streams_bytes_and_opens_its_ticket_once`, \
                `empyrean-world::lib::managers::bulk_patch::tests::a_hello_from_another_address_opens_nothing_and_leaves_the_ticket`, \
                `empyrean-world::lib::managers::bulk_patch::tests::what_is_no_hello_takes_no_stream_and_past_the_cap_a_ticket_is_kept`, \
                `empyrean-server::all::websocket::patch_stream::the_websocket_stream_carries_the_tcp_streams_bytes_and_its_ticket_opens_once`, \
                `empyrean-server::all::websocket::patch_stream::the_websocket_stream_carries_the_manifest_ahead_of_the_records_as_the_tcp_stream_does`, \
                `empyrean-server::all::websocket::patch_stream::a_ticket_opens_over_the_websocket_only_from_its_sessions_address`, \
                `empyrean-server::all::websocket::patch_stream::a_connection_whose_hello_is_none_is_closed_and_holds_no_stream`",
    },
    Divergence {
        id: "V520",
        kind: "dereth",
        headline: "Retired: a world on the October 31, 1999 data files patched a Dereth player on \
                   the retail CD's files up to them; Launch's month is now built from the February \
                   2005 files, so every player gets the same records.",
        tests: "",
    },
    Divergence {
        id: "V522",
        kind: "era",
        headline: "`@god` and `@ungod` work on a character of an earlier era, restoring every \
                   skill it had.",
        tests: "`empyrean-command::all::commands::admin_commands::a_february_2005_character_returns_from_god_mode_with_every_skill_and_its_credits`, \
                `empyrean-command::all::commands::admin_commands::a_god_state_missing_a_vital_or_of_another_length_is_refused`",
    },
    Divergence {
        id: "V523",
        kind: "fix",
        headline: "Fixed a vendor purchase whose price passed the largest it can cost going \
                   through for a small one.",
        tests: "`empyrean-testkit::all::inventory::vendors::a_buy_whose_price_passes_the_largest_is_refused`",
    },
    Divergence {
        id: "V524",
        kind: "fix",
        headline: "A monster's missile damages the creature it hit, not whoever the monster \
                   turned on while it flew.",
        tests: "`empyrean-world::all::monsters::monster_ai::a_monsters_arrow_damages_what_it_hit_after_the_monster_turns_on_another`",
    },
    Divergence {
        id: "V525",
        kind: "robustness",
        headline: "One object whose tick fails is logged and retried a few seconds later, and the \
                   rest of the world keeps ticking.",
        tests: "`empyrean-testkit::all::harness::object_tick_panics::a_panicking_heartbeat_is_caught_alone_and_its_heartbeat_goes_on`",
    },
    Divergence {
        id: "V526",
        kind: "fix",
        headline: "Fixed accounts being able to create more characters than the server's slot \
                   limit.",
        tests: "`empyrean-testkit::all::login::character_creation::an_account_at_its_slot_cap_is_refused_a_new_character`, \
                `empyrean-testkit::all::login::character_creation::creates_sent_together_cannot_pass_the_slot_cap`",
    },
    Divergence {
        id: "V527",
        kind: "fix",
        headline: "Fixed a server crash right after a give, trade or purchase duplicating or \
                   losing items.",
        tests: "`empyrean-testkit::all::inventory::player_inventory::a_split_give_saves_the_givers_stack_with_the_new_one`, \
                `empyrean-testkit::all::inventory::trade::a_traded_item_is_saved_with_an_owner_throughout`",
    },
    Divergence {
        id: "V528",
        kind: "robustness",
        headline: "Logins and new accounts from one address are limited, set by two new server \
                   properties.",
        tests: "`empyrean-testkit::all::login::account_login::an_address_past_its_login_limit_is_refused_before_any_account_work`, \
                `empyrean-testkit::all::login::account_login::an_address_past_its_new_account_limit_creates_no_more`",
    },
    Divergence {
        id: "V529",
        kind: "robustness",
        headline: "Fixed a use while trading that could leave the client waiting for an answer.",
        tests: "`empyrean-testkit::all::inventory::trade::a_use_of_a_missing_object_while_trading_is_answered`",
    },
    Divergence {
        id: "V530",
        kind: "robustness",
        headline: "A client that hangs up while its character loads no longer leaves a broken \
                   player in the world.",
        tests: "`empyrean-testkit::all::login::enter_world::a_session_that_hangs_up_while_its_character_loads_enters_no_player`",
    },
    Divergence {
        id: "V531",
        kind: "fix",
        headline: "Fixed wielded items meant to be destroyed on death surviving it.",
        tests: "`empyrean-world::all::players::death_xp::items_bonded_to_be_destroyed_on_death_are_destroyed_wielded_or_not`",
    },
    Divergence {
        id: "V532",
        kind: "robustness",
        headline: "Fixed players stranded, or objects next to them missing, after arriving \
                   somewhere quiet.",
        tests: "`empyrean-world::all::world::landblocks::a_landblock_holding_a_player_is_not_unloaded`, \
                `empyrean-world::all::world::landblocks::the_landblocks_around_an_arriving_player_are_woken_at_once`, \
                `empyrean-world::all::world::landblocks::a_landblock_next_to_one_holding_a_player_is_not_unloaded`",
    },
    Divergence {
        id: "V533",
        kind: "fix",
        headline: "Fixed a way to send a chat line to every player past their chat settings.",
        tests: "`empyrean-testkit::all::chat::chat_between_players::a_turbine_chat_message_to_room_zero_reaches_nobody`",
    },
    Divergence {
        id: "V534",
        kind: "retail",
        headline: "Creatures recorded on towers and platforms over steep ground now appear, as \
                   they did in retail.",
        tests: "`empyrean-world::all::world::spawning::real_content::spawns_on_structures_over_steep_ground_enter_the_world`",
    },
    Divergence {
        id: "V535",
        kind: "retail",
        headline: "Salvaging says which items weren't suitable, and when it fails, as retail did.",
        tests: "`empyrean-testkit::all::crafting::recipes_tinkering_salvage::salvaging_names_the_unsuitable_items_and_sends_one_result_to_a_message`, \
                `empyrean-world::all::net::messages::salvage_result_bonus_is_the_salvage_augmentation_times_25`",
    },
    Divergence {
        id: "V536",
        kind: "retail",
        headline: "Training a skill no longer prints a line in chat.",
        tests: "`empyrean-world::all::players::stats::training_a_skill_costs_credits_and_reports_them`",
    },
    Divergence {
        id: "V537",
        kind: "retail",
        headline: "Closing a trade no longer shows an extra error line.",
        tests: "`empyrean-world::all::inventory::trade::closing_clears_both_sides_unless_a_transfer_is_in_progress`, \
                `empyrean-world::all::inventory::trade::entering_combat_closes_the_trade_on_both_sides`",
    },
    Divergence {
        id: "V538",
        kind: "retail",
        headline: "Healing with no stamina left now says you're too tired.",
        tests: "`empyrean-world::all::content::object_use::healing_with_no_stamina_left_is_refused_too_tired`",
    },
    Divergence {
        id: "V539",
        kind: "retail",
        headline: "Adding a friend now answers in retail's words.",
        tests: "`empyrean-world::all::content::quests::scenario::quests_friends_titles_and_contracts_survive_a_log_out_and_back_in`",
    },
    Divergence {
        id: "V540",
        kind: "retail",
        headline: "A melee attack that can't reach its target now gives up within a second or two \
                   instead of fifteen.",
        tests: "`empyrean-testkit::all::combat::player_combat::cant_get_there::a_melee_approach_that_makes_no_progress_cant_get_there`, \
                `empyrean-testkit::all::combat::player_combat::cant_get_there::the_players_own_movement_ends_a_melee_approach_as_one_that_cant_get_there`",
    },
    Divergence {
        id: "V541",
        kind: "retail",
        headline: "Melee approaches and monster chases carry retail's stopping and giving-up \
                   distances; monsters stop at their own reach.",
        tests: "`empyrean-world::all::movement::move_to_parameters::the_melee_approach_charge_and_chase_carry_retails_distances`, \
                `empyrean-world::all::monsters::monster_ai::an_unarmed_monsters_chase_stops_between_its_scale_and_twice_it_drawn_afresh`, \
                `empyrean-world::all::monsters::monster_ai::a_scaled_monsters_chase_reach_scales_with_it`, \
                `empyrean-world::all::monsters::monster_ai::a_monster_with_a_measured_weapon_stretches_its_chase_by_the_weapons_factor`",
    },
    Divergence {
        id: "V542",
        kind: "retail",
        headline: "Examining a player now always shows their Enlightenment.",
        tests: "`empyrean-testkit::all::objects::appraisal::a_players_appraisal_carries_its_enlightenment_even_at_none`",
    },
    Divergence {
        id: "V543",
        kind: "retail",
        headline: "A charge that goes too far ends the attack with the same reason it gives.",
        tests: "`empyrean-testkit::all::combat::player_combat::charged_too_far::a_charge_that_went_too_far_ends_the_attack_with_its_error`",
    },
    Divergence {
        id: "V544",
        kind: "retail",
        headline: "A jump reaches other players without an empty movement update before it.",
        tests: "`empyrean-testkit::all::movement::player_movement::jump_alone::a_running_jump_reaches_others_and_the_jumper_as_the_jump_alone`",
    },
    Divergence {
        id: "V545",
        kind: "retail",
        headline: "Doors open and close by their motion alone, with no separate state message.",
        tests: "`empyrean-world::all::content::object_use::a_door_opens_and_closes_by_its_motions_alone`",
    },
    Divergence {
        id: "V546",
        kind: "retail",
        headline: "A level I spell's cast sends no windup motion of any kind before its gesture.",
        tests: "`empyrean-world::all::magic::spellcasting::a_scarab_with_no_windup_gesture_sends_nothing_before_the_cast_gesture`, \
                `empyrean-world::all::magic::spellcasting::a_player_killers_cast_sends_nothing_for_a_scarab_with_no_windup_gesture`, \
                `empyrean-world::all::magic::spellcasting::a_fizzled_research_formula_sends_nothing_for_a_scarab_with_no_windup_gesture`, \
                `empyrean-world::all::magic::spellcasting::a_scarab_with_a_windup_gesture_still_sends_its_windup_action`, \
                `empyrean-world::all::magic::spellcasting::real_content_components::a_level_one_spell_sends_nothing_but_a_turn_before_its_cast_gesture`, \
                `empyrean-world::all::magic::spellcasting::a_scarab_whose_windup_gesture_is_no_command_sends_nothing_before_the_cast_gesture`",
    },
    Divergence {
        id: "V547",
        kind: "retail",
        headline: "Character creation refuses a character that leaves a free skill untrained, \
                   which the retail client never sends.",
        tests: "`empyrean-world::all::players::chargen::a_create_that_leaves_a_free_skill_below_trained_is_refused`",
    },
    Divergence {
        id: "V548",
        kind: "retail",
        headline: "Outdoors, players are sent the position of a player outside their round window \
                   of outdoor cells only when it enters a new cell, as retail's server did.",
        tests: "`empyrean-testkit::all::movement::position_cadence::far_observers::outdoors_an_observer_outside_the_window_gets_a_players_position_only_in_a_new_cell`, \
                `empyrean-testkit::all::movement::position_cadence::far_observers::the_window_is_round_in_cells_not_a_distance`, \
                `empyrean-testkit::all::movement::position_cadence::far_observers::an_observer_whose_window_the_player_enters_gets_every_position_again`, \
                `empyrean-testkit::all::movement::position_cadence::far_observers::indoors_an_observer_who_can_see_the_room_gets_every_position_however_far`",
    },
    Divergence {
        id: "V550",
        kind: "retail",
        headline: "The server moves every player itself between their reports, as retail's did, \
                   sending the players around a moving player's position each second and the \
                   player its own every half second; it moves the player's body to each report \
                   through the world's collision as retail's server did and sends back a player \
                   whose report it can reach neither from there nor from the player's last report \
                   (options turn each of these off); movement \
                   reports that are not numbers are ignored. Running stops through a teleport \
                   even if more movement arrives before the player materializes.",
        tests: "`empyrean-world::all::movement::player_movement::a_player_whose_body_is_in_no_cell_is_put_back_by_the_next_report`, \
                `empyrean-testkit::all::combat::player_combat::a_report_during_the_run_to_an_attacked_creature_is_not_swept_against_it`, \
                `empyrean-world::all::movement::player_movement::with_server_movement_a_climb_up_a_steep_hillside_is_not_snapped_back`, \
                `empyrean-world::all::movement::player_movement::with_server_movement_a_report_floating_high_above_the_ground_is_snapped_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::others_get_where_the_server_has_moved_a_running_player_each_second`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_standing_still_sends_no_heartbeat`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::with_its_option_on_the_player_gets_where_the_server_has_moved_it_every_half_second`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::by_default_a_player_running_60_m_gets_its_own_position_every_half_second`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_the_sweep_cannot_reach_sends_the_player_back_to_where_the_sweep_stopped`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_sweep_is_not_held_by_a_wall_the_body_slid_along_before`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_reached_from_the_last_one_is_taken_though_the_body_ran_on_past_the_turn`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_taken_puts_the_body_on_the_ground_where_it_is_now`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_body_in_the_air_takes_the_report_unswept`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::the_sweep_comes_half_a_second_after_the_report`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_the_sweep_reaches_is_taken_with_nothing_sent_to_the_player`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_turn_in_place_is_taken`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_far_across_open_land_is_taken_however_far`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_running_body_blocked_and_then_put_past_the_block_runs_on`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::reports_sent_before_the_client_took_the_forced_position_are_ignored`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::by_default_a_report_the_sweep_cannot_reach_sends_the_player_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::with_the_correction_off_a_report_the_sweep_cannot_reach_is_taken_and_heartbeats_go_on`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::with_server_movement_off_nobody_is_brought_back_or_sent_a_heartbeat`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_that_is_not_a_number_is_ignored_and_a_blocked_report_after_it_still_sends_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_move_to_state_that_is_not_a_number_is_ignored`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_client_that_falls_silent_mid_run_is_followed_into_the_next_landblock`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_teleport_taken_while_running_leaves_the_body_standing_at_the_destination`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_running_report_still_on_the_way_at_a_teleport_does_not_restart_the_runner_at_arrival`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_client_standing_where_a_teleport_put_it_beside_an_npc_is_never_sent_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_sent_where_there_is_no_room_stands_there_and_walks_out_but_not_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_pressed_against_a_creature_never_gets_through_it`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_report_while_walking_a_move_to_is_taken_wherever_it_is`, \
                `empyrean-testkit::all::movement::player_movement::with_motion_correction_on_a_speed_hack_sends_the_player_back`, \
                `empyrean-testkit::all::combat::player_combat::a_player_who_walked_into_another_cell_can_shoot`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::an_honest_client_running_and_turning_through_holtburg_is_never_sent_back`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::an_honest_client_running_and_turning_through_the_academy_is_never_sent_back`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::an_honest_client_climbing_an_uneven_spiral_stair_is_never_sent_back`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_client_claiming_to_be_30_m_under_holtburg_is_sent_back_to_the_ground`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_hunter_stays_beside_the_life_stone_after_dying_on_the_run`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_player_who_is_not_a_player_killer_killed_mid_run_stops_on_the_server_at_once`; \
                re-pinned: `empyrean-testkit::all::combat::missiles_on_real_content::real::*` (a \
                turn to the target turns the body), \
                `empyrean-testkit::all::login::playable_loop::journey_real::a_new_character_plays_from_chargen_to_relog` \
                (the corpse within 2 m of where the player stood, was 1 m; the bot attacks from \
                1.6 m, outside the drudge, as the placement keeps it), \
                `empyrean-world::all::players::death_xp::vitae_after_a_player_death` and \
                `empyrean-world::all::social::fellowship::*` (their players have a live Strength, \
                which a motion played on the body reads for the run rate), \
                `empyrean-testkit::all::interactions::world_object_uses::uses::a_tableless_pk_players_use_waits_as_aces_does_until_the_next_use` \
                (its client turns it away from the altar before the use that has to turn it), \
                `empyrean-testkit::all::inventory::player_inventory::picking_up_an_item_on_the_ground_walks_to_it_then_picks_it_up` \
                (the player is sent where its body moved, then the pickup's position)",
    },
    Divergence {
        id: "V551",
        kind: "retail",
        headline: "A spell's windup gesture is sent as an action, as the retail client expects, \
                   not as a movement command.",
        tests: "`empyrean-world::all::magic::spellcasting::a_casts_windup_is_sent_as_an_action_with_no_forward_command`, \
                `empyrean-world::all::magic::spellcasting::a_player_killers_windup_is_sent_as_an_action_with_no_forward_command`",
    },
    Divergence {
        id: "V552",
        kind: "era",
        headline: "Corpses and chests on worlds built from ac1999 list their loot with weapons \
                   and armor first and valuables last.",
        tests: "`empyrean-world::all::content::source_loot::an_ac1999_corpse_lists_its_loot_in_the_order_it_was_made`, \
                `empyrean-world::all::content::source_loot::a_container_is_given_ac1999_loot_last_first`",
    },
    Divergence {
        id: "V553",
        kind: "fix",
        headline: "ACE commands that do nothing on this server (.NET garbage collection, retail \
                   server-farm and Decal plugin commands, ACE's empty placeholders, unported dat \
                   exports) are left out of the command table, and others carry descriptions, \
                   usage, flags or a parameter count of Empyrean's own.",
        tests: "`empyrean-command::all::commands::empyrean_commands::the_command_table_s_edits_are_ace_s_rows_changed_on_purpose`, \
                `empyrean-command::all::commands::command_parsing::the_command_table_matches_aces_for_these_handler_files`, \
                `empyrean-command::all::commands::developer_commands::developer_console_lines_run_on_the_world_thread`",
    },
    Divergence {
        id: "V554",
        kind: "fix",
        headline: "Commands that crashed silently on a missing account, house, spawn, enchantment \
                   list or loot tier say what is missing, `@teleallto` takes a name of several \
                   words, and the object-list inspection commands and `@lostest` answer in the \
                   caller's chat instead of the server console.",
        tests: "`empyrean-command::all::commands::fix_and_account_commands::accounts_are_created_and_changed_from_the_console`, \
                `empyrean-command::all::commands::account_advocate_help_commands::testlootgen_without_a_tier_says_so_on_the_console`, \
                `empyrean-testkit::all::commands::developer_commands_in_chat::object_maintenance_dumps_go_to_the_caller`, \
                `empyrean-testkit::all::commands::developer_commands_in_chat::commands_missing_what_they_need_say_so_in_chat`, \
                `empyrean-testkit::all::commands::developer_commands_in_chat::teleallto_takes_a_name_of_several_words`",
    },
    Divergence {
        id: "V555",
        kind: "fix",
        headline: "`@smite` with no name says when the creature it would smite is gone or already \
                   dead, instead of doing nothing.",
        tests: "`empyrean-testkit::all::commands::admin_commands_in_chat::smite_says_so_when_the_monster_it_last_killed_is_still_the_selection`, \
                `empyrean-testkit::all::commands::admin_commands_in_chat::smite_on_a_monster_already_dead_says_so_and_does_not_kill_it_again`",
    },
    Divergence {
        id: "V556",
        kind: "arch",
        headline: "Fixed a use that could leave the client waiting when its object vanished first.",
        tests: "`empyrean-testkit::all::interactions::use_objects::a_use_carried_out_after_its_item_is_gone_is_still_done`",
    },
    Divergence {
        id: "V557",
        kind: "retail",
        headline: "A failed assessment no longer shows a creature's faction, society rank or \
                   ratings, and a successful one shows any creature's armor levels, its natural \
                   armor included, unless all are zero.",
        tests: "`empyrean-world::all::players::assessing::a_failed_assessment_shows_no_faction_society_rank_or_rating`, \
                `empyrean-world::all::players::assessing::a_failed_assessment_of_a_player_hides_its_faction_and_society_rank`, \
                `empyrean-world::all::players::assessing::a_monster_assessed_successfully_shows_its_bodys_armor_levels`, \
                `empyrean-world::all::players::assessing::a_successful_assessment_leaves_out_armor_levels_that_are_all_zero`",
    },
    Divergence {
        id: "V558",
        kind: "retail",
        headline: "Pets can fail to be assessed, as any creature can.",
        tests: "`empyrean-world::all::players::assessing::a_pet_is_assessed_by_the_same_roll_as_any_creature`",
    },
    Divergence {
        id: "V559",
        kind: "retail",
        headline: "On an end-of-retail world, creatures have the Deception and body armor retail \
                   gave them, and summoned pets their tier's Deception, read from data tables.",
        tests: "`empyrean-content::lib::corrections::tests::a_creature_reads_with_retails_deception`, \
                `empyrean-content::lib::corrections::tests::a_deception_entry_applies_only_over_the_stored_value`, \
                `empyrean-content::lib::corrections::tests::the_deception_tables_read_every_class_once`, \
                `empyrean-content::lib::corrections::tests::every_pet_of_a_measured_tier_takes_its_tiers_deception`, \
                `empyrean-content::lib::corrections::tests::a_creature_reads_with_retails_body_armor`, \
                `empyrean-content::lib::corrections::tests::a_body_armor_entry_applies_only_over_the_stored_body`, \
                `empyrean-content::lib::corrections::tests::the_body_armor_table_reads_every_class_once`, \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::creatures_read_with_retails_deception`, \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::creatures_read_with_retails_body_armor`, \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::a_crystal_golem_assessed_shows_no_armor_levels`, \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::every_recorded_correction_applies_and_is_reported`",
    },
    Divergence {
        id: "V560",
        kind: "arch",
        headline: "Fixed a quest stamp being lost when the object giving it deletes itself first.",
        tests: "`empyrean-world::all::content::emotes::a_set_that_deletes_its_object_still_stamps_the_quest_after_it`, \
                `empyrean-world::all::content::object_use::an_item_that_gives_and_deletes_itself_still_gives_its_gift`",
    },
    Divergence {
        id: "V561",
        kind: "fix",
        headline: "An arrow reaches a creature that runs through it as it catches up with you, \
                   instead of flying on into the ground.",
        tests: "`empyrean-testkit::all::combat::missiles_on_real_content::real::arrows_reach_a_chasing_holtburg_drudge_that_lunges_through_them`, \
                `empyrean-world::all::monsters::monster_ai::an_arrow_that_appears_inside_its_target_hits_it`",
    },
    Divergence {
        id: "V562",
        kind: "retail",
        headline: "Falling hurts as it did in retail, from about one and a half times your own \
                   jump speed.",
        tests: "`empyrean-world::all::movement::player_movement::a_landing_hurts_by_retails_chance_past_one_and_a_half_jump_speeds`, \
                `empyrean-world::all::movement::player_movement::a_landing_that_hurts_takes_retails_measured_amount`, \
                `empyrean-world::all::movement::player_movement::a_hard_landing_takes_retails_amount_for_the_players_jump`, \
                `empyrean-world::all::movement::player_movement::a_landing_in_the_band_hurts_by_the_servers_draw`, \
                `empyrean-world::all::physics::server_physics::falling_damage::a_landing_is_hurt_by_the_speed_of_the_fall_not_by_the_bodys_velocity`, \
                `empyrean-world::all::physics::server_physics::falling_damage::a_hard_landing_reaches_falling_damage_through_the_weenie_object`",
    },
    Divergence {
        id: "V563",
        kind: "dereth",
        headline: "A world whose land lies over its dungeons can say so, and then a dungeon's \
                   rooms keep their house rules and their own chat range under the land.",
        tests: "`empyrean-world::all::world::landblocks::an_apartment_under_land_keeps_its_house_rules_only_on_a_world_whose_land_lies_over_its_dungeons`, \
                `empyrean-world::all::world::landblocks::a_retail_dungeon_is_a_dungeon_in_every_cell_either_way`, \
                `empyrean-world::all::world::landblocks::the_range_filters_keep_a_dungeon_under_land_apart_from_the_land_only_on_such_a_world`, \
                `empyrean-server::all::config::world_rules::*`",
    },
    Divergence {
        id: "V564",
        kind: "dereth",
        headline: "A world's own starting areas start new characters where the world puts them, \
                   with recalls on.",
        tests: "`empyrean-world::all::players::chargen::a_worlds_own_starter_area_starts_and_instantiates_there_with_recalls_enabled`",
    },
    Divergence {
        id: "V565",
        kind: "dereth",
        headline: "A world can say it places its own things, and then nothing from the world \
                   database is placed in it; what it places itself it lists in its own placements \
                   table, with the weenies of its own the world database has none of.",
        tests: "`empyrean-content::all::content::world_database::a_world_that_places_its_own_things_reads_none_of_the_packs_placements_and_keeps_the_rest`; \
                `empyrean-content::all::content::overlay::a_world_that_places_its_own_things_still_places_what_its_overlay_adds`; \
                `empyrean-world::all::world::landblocks::a_world_that_places_its_own_things_spawns_none_of_the_world_databases_on_loading`; \
                `empyrean-server::all::config::world_rules::the_overlays_world_file_says_the_world_places_its_own_things`; \
                `empyrean-server::all::status::portal_table::a_world_that_places_its_own_things_publishes_only_its_own_places_and_no_portals`; \
                `empyrean-content::all::content::world_database::a_worlds_own_placements_are_in_their_landblocks_with_their_links_when_the_pack_places_nothing`; \
                `empyrean-server::all::config::world_rules::the_overlays_placements_file_is_read_beside_its_rules_and_none_is_none`; \
                `empyrean-content::all::content::world_database::a_worlds_own_weenie_is_its_base_with_its_own_properties_and_leaves_the_base_as_it_was`; \
                `empyrean-content::all::content::world_database::a_worlds_own_weenie_on_a_class_id_the_database_has_or_a_base_it_has_not_is_refused`; \
                `empyrean-server::all::config::world_rules::the_overlays_weenies_file_is_read_beside_its_placements_and_none_is_none`; \
                `empyrean-world::all::content::object_use::a_worlds_own_door_closes_after_the_reset_interval_its_own_row_gives`; \
                `empyrean-content::all::content::world_database::a_worlds_own_placements_read_again_for_a_landblock_leave_the_others_as_they_were`; \
                `empyrean-world::all::world::landblocks::a_worlds_own_placements_read_again_for_a_landblock_built_again_follow_the_overlay`. \
                The placements table: Arwic's vault needs its two portals in every generation of \
                the converted world, with no content overlay to import into; the weenies table: \
                the converted world's own buildings need a door that is AC1's door in a look of \
                their own",
    },
    Divergence {
        id: "V566",
        kind: "dereth",
        headline: "A Dereth client can ask what the items its character holds make together, and \
                   the chance of each.",
        tests: "`empyrean-world::all::net::bulk_patch::a_client_that_asks_for_recipe_answers_is_offered_them_and_one_that_does_not_is_not`, \
                `empyrean-testkit::all::crafting::recipe_query::a_query_names_each_recipe_among_the_characters_own_items_once_a_second`",
    },
    Divergence {
        id: "V567",
        kind: "retail",
        headline: "A portal or lifestone tie is confirmed with the client's own message, as \
                   retail confirmed it.",
        tests: "`empyrean-world::all::magic::spellcasting::a_tie_that_takes_is_confirmed_with_retails_error_code_and_no_chat_line`",
    },
    Divergence {
        id: "V568",
        kind: "era",
        headline: "A New Dereth world's calendar starts at Leafcull 1, 498 P.Y., the moment it \
                   launches; the other eras keep ACE's.",
        tests: "`empyrean-world::all::world::calendar::a_new_dereth_world_launches_on_leafcull_1_498_py_and_a_day_later_it_is_leafcull_2`, \
                `empyrean-world::all::world::calendar::a_new_dereth_world_is_not_started_without_its_launch`, \
                `empyrean-world::all::world::calendar::the_retail_eras_keep_aces_start_of_game_time`, \
                `empyrean-common::lib::era::tests::new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar`, \
                `empyrean-common::lib::calendar::tests::a_world_files_calendar_starts_at_its_starts_at_else_the_month_its_base_opens`, \
                `empyrean-server::all::boot::world_pack::a_new_dereth_world_without_launched_at_starts_at_the_calendar_its_pack_carries`, \
                `empyrean-server::all::boot::world_pack::the_operators_launched_at_wins_over_the_calendar_start_the_pack_carries`",
    },
    Divergence {
        id: "V569",
        kind: "era",
        headline: "A New Dereth world's own people, creatures and portals appear on the converted \
                   land it is built for.",
        tests: "`empyrean-server::all::config::world_rules::a_land_that_places_its_own_things_keeps_only_the_placements_of_a_world_made_for_it`, \
                `empyrean-common::lib::era::tests::new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar`",
    },
    Divergence {
        id: "V570",
        kind: "era",
        headline: "New Dereth's starting towns come from the world's own data, and character \
                   creation lists them.",
        tests: "`empyrean-world::all::players::chargen::a_new_dereth_character_starts_at_the_worlds_own_starting_area`, \
                `empyrean-world::all::players::chargen::a_character_starts_at_the_starting_area_it_chose_of_the_worlds_own_table`, \
                `empyrean-common::lib::era::tests::new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar`, \
                `dereth-assets::lib::tables::tests::a_worlds_own_starting_areas_are_its_creation_tables`, \
                `lyceum-foundry::cpu::world::publish::a_world_with_its_own_starting_areas_serves_a_creation_table_listing_them`, \
                `empyrean-world::all::world::served_layer::a_reload_of_the_overlay_keeps_the_dungeon_the_world_uses_and_its_start_list`",
    },
    Divergence {
        id: "V571",
        kind: "era",
        headline: "Retired: New Dereth plays the end of retail's consolidated weapon skills, as \
                   ACE does.",
        tests: "",
    },
    Divergence {
        id: "V572",
        kind: "era",
        headline: "New Dereth's random loot draws only on the items its world holds.",
        tests: "`empyrean-common::lib::era::tests::new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar`",
    },
    Divergence {
        id: "V573",
        kind: "era",
        headline: "New Dereth characters are Aluvian, Gharu'ndim, Sho, Viamontian or Empyrean.",
        tests: "`empyrean-common::lib::era::tests::new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar`",
    },
    Divergence {
        id: "V574",
        kind: "era",
        headline: "A world can carry its own rules in its pack; the operator's `[era]` settings \
                   win over them.",
        tests: "`empyrean-common::lib::world_rules::tests::a_worlds_rules_lie_over_its_eras_and_leave_the_rest_as_the_era_has_it`, \
                `empyrean-common::lib::world_rules::tests::the_operators_era_keys_win_over_the_worlds_rules`, \
                `empyrean-common::lib::world_rules::tests::a_name_the_server_doesnt_know_is_refused`, \
                `empyrean-server::all::config::world_rules::a_worlds_rules_are_its_eras_with_its_packs_over_them_and_the_operators_keys_over_those`, \
                `empyrean-world-db::lib::tests::the_worlds_rules_row_names_its_skills_and_a_patch_sets_one_field_over_the_bases`",
    },
    Divergence {
        id: "V575",
        kind: "era",
        headline: "A world's own weapon skills keep their costs and formulas.",
        tests: "`empyrean-dat::all::dat::dat_manager::a_skill_table_carrying_a_retired_skill_keeps_its_own_and_gets_the_rest`",
    },
    Divergence {
        id: "V576",
        kind: "era",
        headline: "On worlds built from ac1999 the death message names a lost item with its \
                   material, such as \"Gold Gorget\".",
        tests: "`empyrean-world::all::players::death_xp::a_launch_drop_message_names_a_lost_item_with_its_material`",
    },
    Divergence {
        id: "V577",
        kind: "retail",
        headline: "Outdoor encounters spawn only where retail's world leaves a spot for one, at \
                   that spot, once: no longer at every row's grid point, and never twice on a \
                   landblock edge. What they make faces the way that spot does, not north.",
        tests: "`dereth-terrain::lib::scenery::tests::a_server_slot_is_a_scene_object_the_client_never_grows`, \
                `dereth-terrain::lib::scenery::tests::a_server_slot_is_turned_as_a_tree_in_its_place_would_be`, \
                `dereth-terrain::lib::scenery::tests::a_slot_on_a_shared_edge_belongs_to_the_landblock_its_point_lands_in`, \
                `empyrean-world::all::world::encounter_slots::an_encounter_stands_at_its_slots_placed_point_and_turn_not_at_its_vertex`, \
                `empyrean-world::all::world::encounter_slots::an_edge_vertex_row_fires_once_in_the_landblock_that_holds_its_slot`, \
                `empyrean-world::all::world::encounter_slots::a_row_whose_vertex_has_no_slot_fires_nowhere`, \
                `empyrean-world::all::world::encounter_slots::real_content::on_the_end_of_retail_dats_a_slot_is_turned_as_what_stood_there_on_retail`, \
                `empyrean-world::all::world::encounter_slots::real_content::on_the_end_of_retail_dats_aces_rows_fire_only_where_a_slot_survives`, \
                `empyrean-world::all::world::launch_content::encounters::on_the_launch_world_a_row_fires_only_where_a_slot_survives`, \
                `empyrean-world::all::world::terrain::an_encounter_in_a_cell_with_a_building_is_destroyed`",
    },
    Divergence {
        id: "V578",
        kind: "dereth",
        headline: "A Dereth client the world patches is sent the world's own place names for its \
                   maps.",
        tests: "`empyrean-world::all::net::dat_overlay::a_world_naming_its_own_places_sends_them_to_a_client_it_patches_whose_maps_name_its_towns`, \
                `empyrean-world::all::net::dat_overlay::a_world_without_a_places_document_sends_a_client_none`",
    },
    Divergence {
        id: "V579",
        kind: "era",
        headline: "A world without character restore refuses to restore a deleted character.",
        tests: "`empyrean-world::all::players::chargen::a_world_without_character_restore_refuses_restoring_a_deleted_character`",
    },
    Divergence {
        id: "V580",
        kind: "era",
        headline: "A world without squelch filters squelches whole characters and local chat only.",
        tests: "`empyrean-world::all::social::chat::a_world_without_squelch_filters_squelches_whole_characters_and_local_chat_only`",
    },
    Divergence {
        id: "V581",
        kind: "era",
        headline: "A world without multi-strike attacks swings double and triple strike weapons \
                   once.",
        tests: "`empyrean-testkit::all::combat::player_combat::a_world_without_multi_strike_attacks_swings_a_double_strike_sword_once`",
    },
    Divergence {
        id: "V582",
        kind: "era",
        headline: "A world without salvaging salvages one material at a time, with the tinkering \
                   skills alone.",
        tests: "`empyrean-testkit::all::crafting::recipes_tinkering_salvage::a_world_without_salvaging_salvages_one_material_with_the_tinkering_skill`",
    },
    Divergence {
        id: "V583",
        kind: "dereth",
        headline: "A world with a scenery layer grows its trees, rocks and plants from the layer, \
                   as the Dereth client does, and gives its small decorations (frills) no body; \
                   worlds without one keep ACE's scenery.",
        tests: "`empyrean-world::all::physics::scenery_layer::real_content::a_layer_worlds_scenery_bodies_are_the_clients_layer_scenery_but_its_frills`, \
                `empyrean-world::all::physics::scenery_layer::real_content::a_creature_or_a_missile_meets_a_tree_the_layer_grows`",
    },
    Divergence {
        id: "V584",
        kind: "era",
        headline: "A world without a later skill (Two Handed Combat, Void Magic, Shield, \
                   Recklessness, Sneak Attack, Dirty Fighting or Summoning) refuses training it \
                   or starting with it.",
        tests: "`empyrean-world::all::players::chargen::a_world_without_a_later_skills_system_refuses_a_character_trained_in_it`, \
                `empyrean-world::all::players::stats::a_world_without_a_later_skills_system_refuses_training_it`",
    },
    Divergence {
        id: "V585",
        kind: "dereth",
        headline: "A server refuses to start when its world numbers the world's placements \
                   otherwise than the world its saved houses were saved on, so no house moves \
                   onto another place.",
        tests: "`empyrean-server::all::boot::world_pack::a_server_refuses_a_shard_whose_saved_house_its_worlds_checkpoint_re_keys`, \
                `empyrean-server::all::boot::world_pack::empyrean_worlds_released_layers_load_in_their_eras_and_check_a_shard_by_their_keys`, \
                `empyrean-store::lib::saved_placements::tests::a_shard_numbered_by_a_worlds_keys_is_refused_on_a_world_without_them_where_its_houses_differ`, \
                `empyrean-store::lib::saved_placements::tests::a_shard_is_refused_on_a_world_that_re_keys_a_saved_house_until_it_is_numbered_by_the_world`",
    },
    Divergence {
        id: "V586",
        kind: "retail",
        headline: "A hit is marked reckless only when the attacker is reckless, as on retail, not \
                   when only the defender is.",
        tests: "`empyrean-world::all::combat::creature_combat::a_reckless_players_own_hit_carries_the_recklessness_condition`, \
                `empyrean-world::all::combat::creature_combat::a_hit_on_a_reckless_defender_carries_no_recklessness_condition`",
    },
    Divergence {
        id: "V587",
        kind: "retail",
        headline: "New characters are spread over a starting town's spots, as in retail; a world \
                   gives an area several spots with `Start: <area> #2` points.",
        tests: "`empyrean-world::all::players::chargen::a_new_character_starts_at_each_of_its_starter_areas_places_over_many_creations`, \
                `empyrean-world::all::players::chargen::a_starter_area_of_one_place_always_starts_there`, \
                `empyrean-world::all::players::chargen::choosing_a_start_spot_leaves_aces_own_draws_as_they_were`, \
                `empyrean-world::all::players::chargen::a_worlds_starting_area_of_several_points_starts_at_each_of_them`, \
                `dereth-assets::lib::tables::tests::several_points_of_one_starting_area_are_one_area_with_several_spots`, \
                `dereth-assets::lib::tables::tests::a_starting_areas_name_is_its_points_less_a_spot_number`, \
                `lyceum-foundry::cpu::world::publish::a_world_with_its_own_starting_areas_serves_a_creation_table_listing_them`",
    },
    Divergence {
        id: "V588",
        kind: "era",
        headline: "Worlds can define their own loot pools, spells and mutations.",
        tests: "`empyrean-world::all::content::loot_pools::a_worlds_own_pool_is_what_drops_of_its_kind_at_its_tier_by_weight`, \
                `empyrean-world::all::content::loot_pools::a_world_without_a_pool_of_the_kind_and_tier_rolls_as_aces_tables_do`, \
                `empyrean-world::all::content::loot_pools::a_treasure_types_group_draws_its_kinds_from_the_worlds_own_mix`, \
                `empyrean-world::all::content::loot_pools::a_mix_can_give_a_kind_the_tier_its_items_are_drawn_and_made_at`, \
                `empyrean-world::all::content::loot_pools::a_pools_weapon_keeps_its_type_and_one_the_world_cant_make_is_left_out`, \
                `empyrean-world::all::content::loot_pools::a_pools_weapon_is_made_with_the_script_its_entry_names`, \
                `empyrean-world::all::content::loot_pools::a_retired_skills_weapon_takes_its_own_skills_aptitude_in_an_older_world`, \
                `empyrean-content::lib::loot_pools::tests::an_entrys_script_is_one_for_its_weapon_type_and_only_weapons_and_casters_have_one`, \
                `empyrean-world::all::content::ace_loot_rows::the_infiltration_eras_pools_as_rows_drop_what_its_tables_drop`, \
                `empyrean-world::all::content::loot_pools::an_entry_for_a_heritage_drops_only_for_that_heritage`, \
                `empyrean-world-db::lib::tests::a_worlds_loot_pools_and_mixes_are_files_by_their_keys_and_a_patch_replaces_a_pools_classes`, \
                `empyrean-import::bin::world::tests::a_worlds_loot_pools_are_carried_in_its_pack_and_sql_and_a_pool_naming_no_class_fails_its_check`, \
                `empyrean-world::all::content::loot_spells::a_worlds_own_spell_selection_is_what_its_code_enchants_with_by_weight`, \
                `empyrean-world::all::content::loot_spells::a_code_the_world_leaves_out_is_aces_draw_for_draw`, \
                `empyrean-world::all::content::loot_spells::a_worlds_own_families_set_their_spells_levels`, \
                `empyrean-world::all::content::loot_spells::a_worlds_own_cantrips_are_drawn_for_their_kind_and_no_other`, \
                `empyrean-world::all::content::loot_spells::a_pool_entrys_spell_code_goes_with_what_drops_from_it`, \
                `empyrean-content::lib::loot_pools::tests::spell_and_cantrip_families_have_their_levels_and_a_known_code_or_kind`, \
                `empyrean-world-db::lib::tests::a_worlds_spell_selections_and_cantrips_are_files_and_name_spells_the_world_has`, \
                `empyrean-import::bin::world::tests::a_worlds_spell_selections_and_cantrips_are_carried_in_its_pack_and_sql`, \
                `empyrean-world::all::content::loot_spells::a_worlds_own_mutation_script_stands_in_for_aces_of_its_name`, \
                `empyrean-world::all::content::loot_spells::aces_spell_selections_and_cantrips_as_rows_draw_what_aces_tables_draw`, \
                `empyrean-world-db::lib::tests::world_check_refuses_a_broken_script_and_a_melee_weapon_with_no_script`, \
                `empyrean-world-db::lib::tests::a_worlds_own_mutation_script_is_a_file_by_its_name`, \
                `empyrean-content::lib::loot_pools::tests::a_mutation_script_has_a_scripts_name_and_some_text`",
    },
    Divergence {
        id: "V589",
        kind: "fix",
        headline: "A character holding a contract the world doesn't have loads without it instead \
                   of crashing, and keeps it for a world that has it.",
        tests: "`empyrean-world::all::content::quests::a_character_holding_a_contract_the_world_lacks_loads_and_is_sent_its_known_contracts_only`, \
                `empyrean-world::all::content::quests::a_contract_the_world_lacks_is_logged_once_as_its_character_loads`, \
                `empyrean-world::all::content::quests::a_contract_the_world_lacks_is_abandoned_without_a_tracker_sent`",
    },
    Divergence {
        id: "V590",
        kind: "fix",
        headline: "A message too long for the network's fragment count is refused with an error \
                   in the log, instead of being sent broken, and a player whose data patch is too \
                   large to begin is told so.",
        tests: "`empyrean-net::all::net::fragmentation::a_message_past_65535_fragments_is_not_sent_and_the_one_behind_it_still_goes`, \
                `empyrean-testkit::all::login::dat_patching::a_client_whose_patch_cannot_begin_in_one_message_is_booted_and_told_why`",
    },
    Divergence {
        id: "V591",
        kind: "dereth",
        headline: "A world's data manifest too long for one message goes to Dereth in parts.",
        tests: "`empyrean-world::all::net::ddd::a_long_overlay_manifest_goes_in_parts_only_to_a_client_that_joins_them`, \
                `empyrean-world::all::net::ddd::a_manifest_too_long_for_one_message_goes_only_in_parts`, \
                `dereth-protocol::lib::admin::tests::the_overlay_manifest_round_trips`, \
                `dereth-client-runtime::lib::ddd::tests::a_manifest_sent_in_parts_is_taken_once_every_part_has_come_in_any_order`",
    },
    Divergence {
        id: "V592",
        kind: "fix",
        headline: "A character whose start spot or saved place has no room to stand is placed at \
                   the next start spot or the server's fallback, instead of being stuck in portal \
                   space.",
        tests: "`empyrean-testkit::all::login::enter_world::a_new_character_whose_start_takes_no_body_stands_at_the_next_place_and_logs_in`, \
                `empyrean-testkit::all::login::enter_world::a_new_character_whose_start_spot_takes_no_body_stands_at_another_spot_of_its_area`, \
                `empyrean-world::all::monsters::monster_ai::player_awareness::check_monsters_by_a_player_with_no_body_wakes_nothing`",
    },
    Divergence {
        id: "V593",
        kind: "retail",
        headline: "Monsters swing and reload at their own weapon's speed, and faster unarmed, as \
                   in retail, where ACE gave every monster one default weapon speed.",
        tests: "`empyrean-world::all::monsters::swing_speed::an_unarmed_monster_swings_at_its_quickness_alone`, \
                `empyrean-world::all::monsters::swing_speed::a_quick_unarmed_monster_swings_faster_than_aces_default_weapon_allows`, \
                `empyrean-world::all::monsters::swing_speed::an_unarmed_monster_reaches_the_fastest_swing_from_quickness_150`, \
                `empyrean-world::all::monsters::swing_speed::an_armed_monster_swings_at_its_own_weapons_speed`, \
                `empyrean-world::all::monsters::swing_speed::a_monster_archer_reloads_at_its_own_launchers_speed`, \
                `empyrean-world::all::monsters::swing_speed::a_players_attack_speed_is_unchanged`",
    },
    Divergence {
        id: "V594",
        kind: "retail",
        headline: "Monsters' bodies move in frames of about 47 ms, as the client steps its own \
                   physics, not once per 0.2 s tick. A monster that falls out of every room is \
                   destroyed in that update; ACE steps an awake one elsewhere without looking, \
                   and it stays out of reach.",
        tests: "`empyrean-world::all::physics::server_frames::a_monster_that_falls_out_of_every_room_is_destroyed`, \
                `empyrean-world::all::physics::server_frames::a_creature_on_a_1_64_s_wake_steps_every_third_wake_by_the_time_that_passed`, \
                `empyrean-world::all::physics::server_frames::a_late_second_wake_past_1_30_s_steps_the_body_by_the_time_that_passed`, \
                `empyrean-world::all::physics::server_frames::a_world_loop_running_every_millisecond_lands_frames_about_47_ms_apart`, \
                `empyrean-world::all::physics::server_frames::a_long_gap_between_frames_is_cut_into_0_2_s_steps`, \
                `empyrean-world::all::physics::server_frames::the_tyrants_move_to_arrives_sooner_stepped_in_frames_than_once_a_tick`",
    },
    Divergence {
        id: "V595",
        kind: "fix",
        headline: "A data file that would compress too small for the client to accept is sent \
                   uncompressed.",
        tests: "`empyrean-world::all::net::dat_overlay::a_tiny_record_is_stored_at_the_first_login_and_not_sent_again_at_the_next`, \
                `empyrean-world::all::net::dat_overlay::a_tiny_record_of_a_worlds_own_files_is_stored_and_not_sent_again_at_the_next_login`",
    },
    Divergence {
        id: "V596",
        kind: "dereth",
        headline: "A world's own skills, experience table, spells, creature types, contracts and \
                   character creation, from its packs' rows, are served to its clients and played \
                   by its server, whoever hosts it.",
        tests: "`empyrean-world::all::world::served_layer::a_worlds_own_contracts_are_served_over_its_lands_table_in_layer_order`, \
                `empyrean-world::all::content::quests::a_worlds_own_contract_is_sent_as_a_tracker_when_its_npc_hands_it_out`, \
                `empyrean-import::bin::world::tests::a_worlds_table_rows_ride_in_its_pack_in_layer_order`, \
                `empyrean-import::bin::world::tests::a_pack_that_comes_to_carry_its_table_rows_is_released_again`, \
                `dereth-assets::lib::contract_rows::tests::rows_add_change_and_take_out_contracts_in_order`, \
                `dereth-assets::lib::contract_rows::tests::a_row_that_does_not_apply_is_refused_and_says_why`, \
                `empyrean-world::all::world::served_layer::a_worlds_own_skills_are_served_over_its_lands_skill_table`, \
                `empyrean-import::bin::world::tests::a_worlds_skill_rows_ride_in_its_pack_with_its_contracts`, \
                `dereth-assets::lib::skill_rows::tests::rows_change_add_and_take_out_skills_in_order`, \
                `dereth-assets::lib::skill_rows::tests::a_row_that_does_not_apply_is_refused_and_says_why`, \
                `dereth-assets::lib::table_rows::tests::a_files_served_rows_are_kept_and_each_rows_fields_named`, \
                `empyrean-world::all::world::served_layer::a_worlds_own_experience_table_is_served_and_played_by`, \
                `empyrean-import::bin::world::tests::a_worlds_experience_rows_ride_in_its_pack`, \
                `dereth-assets::lib::xp_rows::tests::rows_cut_or_grow_the_curve_and_set_levels_and_lists`, \
                `dereth-assets::lib::xp_rows::tests::a_curve_that_does_not_stand_is_refused_and_says_why`, \
                `empyrean-world::all::world::served_layer::a_worlds_own_spells_are_served_over_its_lands_spell_table`, \
                `empyrean-import::bin::world::tests::a_worlds_spell_rows_ride_in_its_pack`, \
                `dereth-assets::lib::spell_rows::tests::rows_change_a_spells_fields_in_order`, \
                `dereth-assets::lib::spell_rows::tests::a_row_that_does_not_apply_is_refused_and_says_why`, \
                `empyrean-world::all::world::served_layer::a_worlds_own_creature_types_are_served_over_its_lands_names`, \
                `empyrean-import::bin::world::tests::a_worlds_creature_type_rows_ride_in_its_pack`, \
                `dereth-assets::lib::creature_type_rows::tests::rows_rename_add_and_take_out_types`, \
                `dereth-assets::lib::creature_type_rows::tests::a_row_that_does_not_apply_is_refused_and_says_why`, \
                `empyrean-world::all::world::served_layer::a_worlds_own_character_creation_is_served_under_its_starting_areas`, \
                `empyrean-import::bin::world::tests::a_worlds_creation_rows_ride_in_its_pack`, \
                `dereth-assets::lib::creation_rows::tests::rows_change_areas_heritages_skills_and_templates`, \
                `dereth-assets::lib::creation_rows::tests::the_last_row_stands_and_a_heritage_taken_out_goes_last`, \
                `dereth-assets::lib::creation_rows::tests::a_row_that_does_not_apply_is_refused_and_says_why`",
    },
    Divergence {
        id: "V597",
        kind: "dereth",
        headline: "A data record too long for one message goes to Dereth in parts, and a client \
                   that cannot take parts is told why it cannot be patched.",
        tests: "`empyrean-testkit::all::login::dat_patching::a_long_record_goes_in_parts_only_to_a_client_that_joins_them`, \
                `empyrean-testkit::all::login::dat_patching::a_client_that_joins_no_parts_is_booted_and_told_why_when_a_record_is_too_long_to_send`, \
                `dereth-protocol::lib::admin::tests::a_record_part_round_trips`, \
                `dereth-client-runtime::lib::ddd::tests::a_record_sent_in_parts_is_taken_whole_once_every_part_has_come_in_any_order`",
    },
    Divergence {
        id: "V598",
        kind: "fix",
        headline: "@teledungeon passes over dungeons this world's data doesn't have and takes the \
                   next match.",
        tests: "empyrean-testkit \
                `empyrean-testkit::all::commands::developer_commands_in_chat::teledungeon_passes_over_a_destination_the_dats_lack`, \
                `empyrean-testkit::all::commands::developer_commands_in_chat::telexyz_setposition_teletype_and_teledungeon` \
                (by landblock, past a portal into a missing cell)",
    },
    Divergence {
        id: "V599",
        kind: "fix",
        headline: "A character who logs out and comes straight back stays online and in the \
                   world, and nothing still pending from before reaches it; a player killer who \
                   has left holds up no one else's log-off.",
        tests: "`empyrean-testkit::all::login::death_during_logout::a_character_killed_while_logging_out_and_back_before_the_gesture_ends_stays_in_the_world`, \
                `empyrean-testkit::all::login::death_during_logout::a_character_killed_while_logging_out_and_back_before_the_gesture_ends_can_change_stance`, \
                `empyrean-testkit::all::login::death_during_logout::a_character_that_logs_out_leaves_the_world_when_its_gesture_ends`, \
                `empyrean-testkit::all::login::death_during_logout::a_character_logged_in_normally_changes_stance`, \
                `empyrean-testkit::all::login::returned_character::a_delayed_player_killer_log_off_does_not_log_off_the_character_back_in_the_world`, \
                `empyrean-testkit::all::login::returned_character::a_final_log_off_left_for_a_departed_character_does_not_force_off_the_one_back`, \
                `empyrean-testkit::all::login::returned_character::the_legacy_chess_game_does_not_count_for_a_character_that_logged_off_and_came_back`, \
                `empyrean-testkit::all::login::returned_character::the_legacy_chess_game_sends_no_end_to_a_character_that_dropped_and_came_back`, \
                `empyrean-testkit::all::login::returned_character::a_lifestone_does_not_bind_a_character_that_logged_off_during_the_binding_and_came_back`, \
                `empyrean-testkit::all::login::returned_character::a_lifestone_binding_that_ends_while_its_character_is_leaving_the_world_is_out_of_reach`, \
                `empyrean-testkit::all::login::returned_character::a_bindstone_does_not_bind_for_a_character_that_logged_off_during_the_binding_and_came_back`, \
                `empyrean-testkit::all::login::returned_character::a_bindstone_binding_that_ends_while_its_character_is_leaving_the_world_is_out_of_reach`, \
                `empyrean-testkit::all::login::returned_character::an_npcs_reward_after_a_delay_does_not_reach_a_character_that_logged_off_and_came_back`, \
                `empyrean-testkit::all::login::returned_character::an_items_emotes_begun_before_its_character_logged_off_end_with_the_departed_item`, \
                `empyrean-testkit::all::login::logout_gap::a_delayed_player_killer_log_off_whose_character_left_does_not_hold_up_the_next`",
    },
    Divergence {
        id: "V600",
        kind: "fix",
        headline: "An attack on a player who logs out while the power bar refills ends at once \
                   instead of leaving the attacker walking.",
        tests: "`empyrean-testkit::all::combat::logged_off_melee::an_attack_that_waited_on_the_power_bar_ends_when_its_target_logged_out`",
    },
    Divergence {
        id: "V601",
        kind: "arch",
        headline: "A body that collides by its parts' shapes, such as a door, is posed in its \
                   current animation frame, as ACE's part array poses it; the shared physics body \
                   asks the server's motion for the frame when it is attached, after each step \
                   and after each motion, so a closed door collides closed and not in its model's \
                   partly open resting pose.",
        tests: "`empyrean-world::all::physics::hub_doors::real_content::a_closed_facility_hub_door_stops_a_body_alike_from_both_faces`, \
                `empyrean-world::all::physics::hub_doors::real_content::a_facility_hub_door_opened_and_closed_again_stops_a_body_alike_from_both_faces`",
    },
    Divergence {
        id: "V-admin-without-its-weenie",
        kind: "fix",
        headline: "An administrator or sentinel can't be attacked in a world that has no weenie of \
                   one, as the months before February 2005 have none. ACE makes such a character of \
                   the human's weenie, which monsters attack.",
        tests: "`empyrean-world::all::players::chargen::an_administrator_made_where_the_world_has_no_weenie_of_one_cant_be_attacked`, \
                `empyrean-world::all::players::login::a_character_enters_at_its_accounts_access_level_an_admins_body_on_a_players_account_attackable`, \
                `empyrean-command::all::commands::playtest_character::real::an_administrator_made_again_where_the_world_has_no_weenie_of_one_cant_be_attacked`",
    },
    Divergence {
        id: "V-appraised-protection-without-ceiling",
        kind: "retail",
        headline: "Looking at armor shows its whole protection with the spells on it, past \
                   2.0 too, as retail did; a fight still stops at 2.0. ACE shows no more than \
                   2.0.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::a_world_can_let_banes_raise_protection_past_two`",
    },
    Divergence {
        id: "V-arrival-finds-room",
        kind: "retail",
        headline: "A player sent somewhere, or logging in somewhere, that something solid stands \
                   on is told the free place beside it that its body is given, as retail's server \
                   told it; ACE told the client the spot itself. With no room within 4 m the \
                   player stands on the spot.",
        tests: "`empyrean-testkit::all::movement::position_cadence::server_movement::a_player_sent_where_a_creature_stands_is_told_the_free_place_its_body_was_given`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_sent_to_a_free_spot_is_told_that_spot_to_the_last_digit`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_sent_onto_another_is_set_aside_only_where_the_two_can_fight`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_sent_where_there_is_no_room_stands_there_and_walks_out_but_not_back`, \
                `empyrean-testkit::all::movement::position_cadence::server_movement::a_player_logging_in_where_a_creature_stands_is_told_the_free_place_its_body_was_given`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_client_standing_where_a_teleport_put_it_beside_an_npc_is_never_sent_back`, \
                `empyrean-testkit::all::movement::server_movement_on_real_content::real::a_player_sent_onto_a_life_stone_is_told_a_place_beside_it_and_walks_off`",
    },
    Divergence {
        id: "V-creature-drain-resistances",
        kind: "retail",
        headline: "A Destroyer Grievver lets a quarter of a health or mana drain through, as \
                   retail's did, where ACE's data has 70%, and a Crystal Golem all of a health \
                   drain, where ACE's has none, so Martyr's Hecatomb and Curse of Raven Fury hurt \
                   it too. The content is corrected as it is read, on end-of-retail worlds only.",
        tests: "`empyrean-content::lib::corrections::tests::two_creatures_read_with_retails_drain_resistances`, \
                `empyrean-content::lib::corrections::tests::a_world_that_stores_another_drain_resistance_keeps_it`, \
                `empyrean-world::all::magic::spell_effects::drain_resistance::a_destroyer_grievver_gives_little_and_a_crystal_golem_all_of_its_health_drain`, \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::a_life_projectile_hurts_a_crystal_golem`",
    },
    Divergence {
        id: "V-creature-settles-on-its-spot",
        kind: "retail",
        headline: "A creature the world database puts on an exact spot, itself or through a \
                   spawner, that finds no room there is let down onto it from 5 cm above, as a \
                   scattered one is. Its spot is where retail's had come to rest, touching a ramp \
                   or uneven ground beside it. ACE doesn't create it: at the end of retail that \
                   leaves out about 280 creatures indoors.",
        tests: "`empyrean-world::all::physics::dat_statics::real_content::a_spawners_creature_whose_spot_it_does_not_fit_comes_down_onto_it`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_creature_whose_spot_it_does_not_fit_comes_down_onto_it`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_creature_made_in_play_where_it_does_not_fit_is_not_created`",
    },
    Divergence {
        id: "V-daily-backup",
        kind: "dereth",
        headline: "The server backs up its players and accounts once a day while it runs, and when \
                   the console's new `backup-world` asks. `empyrean-server backup` lists the \
                   backups and restores one. `daily_backup = false` turns the daily one off.",
        tests: "`empyrean-server::all::boot::world_backup::*`, \
                `empyrean-store::all::persistence::world_backups::*`, \
                `empyrean-command::all::commands::empyrean_commands::backup_world_saves_first_then_asks_for_the_backup_and_says_how_it_went`",
    },
    Divergence {
        id: "V-drain-resistance-after-cap",
        kind: "retail",
        headline: "At the end of retail and on New Dereth a target's drain resistance counts after \
                   the spell's cap and the room in the caster's pool, on what is taken and on what \
                   is given back, each cut down to whole points. ACE lowers the share first, so a \
                   resistant target with a large pool still gives the whole cap; the earlier eras \
                   keep that.",
        tests: "`empyrean-world::all::magic::spell_effects::drain_resistance::*`, \
                `empyrean-common::lib::era::tests::the_end_of_retail_and_new_dereth_count_drain_resistance_after_the_cap`",
    },
    Divergence {
        id: "V-early-banes-without-ceiling",
        kind: "era",
        headline: "A world can let banes raise armor's protection past 2.0, as until August 2002.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::a_world_can_let_banes_raise_protection_past_two`",
    },
    Divergence {
        id: "V-early-chain-passup",
        kind: "era",
        headline: "A world can pass 9% to 44% of a vassal's experience to its patron and 30% to \
                   94% of that on up the chain, as until February 2004.",
        tests: "`empyrean-world::all::social::allegiance::a_chain_of_patrons_passes_most_experience_on_before_february_2004`, \
                `empyrean-world::all::social::allegiance::a_world_can_pass_experience_far_up_a_chain`",
    },
    Divergence {
        id: "V-early-evades-without-training",
        kind: "era",
        headline: "A world can let Endurance save the stamina of an evade without the defense \
                   trained, as until December 2003.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::a_world_can_let_an_untrained_defense_save_the_stamina_of_an_evade`",
    },
    Divergence {
        id: "V-early-fellowship-distance",
        kind: "era",
        headline: "A world can share fellowship experience to 48 map units and beyond and between \
                   dungeons, as until January 2004, and cut rewards by distance too, as until \
                   February 2004.",
        tests: "`empyrean-world::all::social::fellowship::a_world_can_share_fellowship_experience_far_and_between_dungeons`, \
                `empyrean-world::all::social::fellowship::a_reward_reaches_a_distant_fellow_unless_the_world_shares_it_by_distance`",
    },
    Divergence {
        id: "V-early-fellowship-without-bonus",
        kind: "era",
        headline: "A world can split experience evenly among fellows, 50% each for two, as until \
                   November 2001, where two take 75% each since.",
        tests: "`empyrean-world::all::social::fellowship::a_world_can_split_experience_evenly_among_fellows`",
    },
    Divergence {
        id: "V-early-mansion-owners-swear",
        kind: "era",
        headline: "A world can let the owner of a mansion swear to someone else, as until \
                   December 2002.",
        tests: "`empyrean-world::all::social::allegiance::a_world_can_let_a_mansion_owner_swear`",
    },
    Divergence {
        id: "V-early-mansion-recall-without-villas",
        kind: "era",
        headline: "A world can keep the mansion recall from villas, as until June 2003.",
        tests: "`empyrean-world::all::social::allegiance::a_world_can_keep_the_mansion_recall_from_villas`",
    },
    Divergence {
        id: "V-early-missile-speed-penalty",
        kind: "era",
        headline: "A world can take 50% of a missile's attack skill at full speed, as until May \
                   2004, where it is 40% since.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::a_world_can_charge_missiles_half_their_skill_at_full_speed`",
    },
    Divergence {
        id: "V-early-nine-fellows-share",
        kind: "era",
        headline: "A world can share 30% among a fellowship of nine, as until February 2002, where it \
                   is 31% since.",
        tests: "`empyrean-world::all::social::fellowship::a_world_can_share_thirty_percent_among_nine`",
    },
    Divergence {
        id: "V-early-people-keep-gifts",
        kind: "era",
        headline: "A world can let those who take gifts keep an item they have no answer for, as until \
                   November 2001.",
        tests: "`empyrean-testkit::all::emotes::npc_emotes::a_world_can_let_people_keep_what_they_have_no_answer_for`",
    },
    Divergence {
        id: "V-early-player-killers-leave",
        kind: "era",
        headline: "A world can say when a player killer waits to log out, and which portals and \
                   recalls are open just after a battle, which 2002 and 2003 changed.",
        tests: "`empyrean-world::all::persistence::saves_and_logout::a_world_can_say_when_a_player_killer_waits_to_log_out`, \
                `empyrean-world::all::movement::player_movement::a_world_can_say_how_a_player_killer_leaves_a_battle`",
    },
    Divergence {
        id: "V-early-player-regeneration",
        kind: "era",
        headline: "A world can slow a player's health and stamina regeneration, as until November 2001.",
        tests: "`empyrean-world::all::players::stats::a_world_can_slow_a_players_regeneration`",
    },
    Divergence {
        id: "V-early-resisted-spells-train",
        kind: "era",
        headline: "A world can let a resisted spell train its caster, as until March 2000.",
        tests: "`empyrean-world::all::magic::spellcasting::launch_projectiles::a_world_can_train_the_caster_of_a_resisted_spell`",
    },
    Divergence {
        id: "V-early-spells-without-slayer",
        kind: "era",
        headline: "A world can leave a weapon's slayer bonus out of spell damage, as until August 2002.",
        tests: "`empyrean-world::all::magic::spellcasting::launch_projectiles::a_world_can_leave_the_slayer_bonus_out_of_spells`",
    },
    Divergence {
        id: "V-early-thrown-weapons-without-shield",
        kind: "era",
        headline: "A world can keep thrown weapons and shields from being held together, as until \
                   December 2001.",
        tests: "`empyrean-world::all::inventory::player_inventory::a_world_can_keep_thrown_weapons_and_shields_apart`",
    },
    Divergence {
        id: "V-first-tinkering-effects",
        kind: "era",
        headline: "A world can give tinkering the smaller effects it began with in July 2002, which \
                   October 2002 raised.",
        tests: "`empyrean-world::all::content::crafting::a_world_can_give_tinkering_its_first_smaller_effects`",
    },
    Divergence {
        id: "V-fresh-clock-when-sent-again",
        kind: "retail",
        headline: "A lost packet that is sent again carries the server's time as it is then, and \
                   counts anew how long an echo was held, as retail's server did. ACE repeats what \
                   the packet first said, so the client's clock goes back by the packet's age.",
        tests: "`empyrean-net::all::net::timers_resend_and_routing::a_packet_sent_again_carries_the_time_of_the_resend`",
    },
    Divergence {
        id: "V-gearcraft-augmentation",
        kind: "era",
        headline: "An augmentation gem can specialize Gearcraft, once, as one of 2010 did. ACE has no \
                   such kind of gem, and no item of its data is one.",
        tests: "`empyrean-testkit::all::interactions::heritage_skills::the_gearcraft_gem_specializes_a_trained_gearcraft_once`",
    },
    Divergence {
        id: "V-ground-loot",
        kind: "fix",
        headline: "When a monster leaves no corpse, its loot clears the floor even if the center \
                   of its collision sphere lies below its origin.",
        tests: "`empyrean-world::all::players::death_xp::launch_death_rules::a_low_centered_item_dropped_directly_clears_the_floor`",
    },
    Divergence {
        id: "V-heritage-training",
        kind: "era",
        headline: "Before weapon consolidation, a skill reset leaves the training a character gets \
                   free from its heritage. The temple returns credits for paid Arcane Lore and \
                   counts Gearcraft specialization as an augmentation.",
        tests: "`empyrean-testkit::all::interactions::gems_and_enlightenment::uses::a_gem_and_a_full_reset_leave_the_skills_the_heritage_starts_with`, \
                `empyrean-world::all::players::chargen::a_heritage_weapon_is_required_until_the_old_weapon_skills_retire`",
    },
    Divergence {
        id: "V-hotspot-reach",
        kind: "retail",
        headline: "A hotspot goes on hitting whoever stands inside its shape at its own size, or \
                   inside its collision mesh, as retail's did. After the first touch ACE \
                   measures every hotspot at its setup's size and knows no meshes, so a large \
                   one hits only in its middle.",
        tests: "`empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_larger_than_its_setup_hits_over_its_whole_size`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_smaller_than_its_setup_hits_only_inside_its_own_size`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_at_its_setups_size_reaches_as_far_as_its_setup`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_very_large_hotspot_hits_in_land_cells_its_setup_would_not_reach`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_hits_across_a_landblock_edge`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_with_a_collision_mesh_hits_by_the_mesh`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_lets_go_of_whoever_walks_out_between_two_cycles`",
    },
    Divergence {
        id: "V-hotspot-stands-as-recorded",
        kind: "retail",
        headline: "A hot spot of the world database that has no free room, with its sphere half in \
                   the floor or a wall, stands where it is recorded, as retail's did. ACE doesn't \
                   create it: at the end of retail that leaves out 819 hot spots, all indoors. One \
                   that finds room is placed as ACE places it.",
        tests: "`empyrean-world::all::physics::dat_statics::real_content::a_world_database_hotspot_the_room_refuses_is_created_where_it_is_recorded`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_hotspot_with_room_near_is_placed_there`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_hotspot_under_gravity_settles_on_its_floor_and_stays`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_world_database_portal_recorded_in_a_wall_is_not_created`, \
                `empyrean-world::all::physics::dat_statics::real_content::a_hotspot_made_in_play_half_in_the_floor_is_not_created`",
    },
    Divergence {
        id: "V-hotspot-without-a-cycle-hits-once",
        kind: "retail",
        headline: "A hotspot whose cycle time is 0, such as Frore's blast of cold or a palisade's \
                   stakes, hits a creature once as it steps in, as retail's did, and again only \
                   after it has left. ACE raises the time to a second and hits every second.",
        tests: "`empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_without_a_cycle_time_hits_once_for_each_step_in`, \
                `empyrean-world::all::content::object_use::hotspot_cycle::a_hotspot_with_a_cycle_time_hits_again_each_cycle`",
    },
    Divergence {
        id: "V-house-before-its-visitors",
        kind: "fix",
        headline: "A player who logs in in a house, or is sent to one, on a landblock being loaded for \
                   them finds the house already there, so whoever may enter it comes back where they \
                   logged off. A stranger in a closed house is sent to the lifestone. ACE makes the \
                   house a moment after the player and lets anyone stand in the cell they are placed in.",
        tests: "`empyrean-testkit::all::housing::housing::whoever_may_enter_a_house_comes_back_in_it_on_a_landblock_loaded_for_them`, \
                `empyrean-testkit::all::housing::housing::a_cell_whose_house_is_missing_sends_its_player_to_the_lifestone`, \
                `empyrean-testkit::all::housing::housing::an_owner_sent_home_to_a_landblock_not_loaded_is_set_down_in_the_house`",
    },
    Divergence {
        id: "V-house-boot-spots",
        kind: "dereth",
        headline: "Homes using the same exit share its location without sharing ownership.",
        tests: "`empyrean-world::all::persistence::saves_and_logout::two_houses_share_a_boot_spot_without_sharing_storage_or_ownership`",
    },
    Divergence {
        id: "V-layer-migrations",
        kind: "dereth",
        headline: "A layer can replace items, refund them for pyreals or update known spells. \
                   Changes to Appraisal, specialization, Salvaging and weapon skills can update \
                   training and refund credits or experience. Saved positions can move with rooms. \
                   The shard applies each change once at login and tells the player why. A change \
                   added later to a layer a character has already played in still reaches it.",
        tests: "`empyrean-world::all::inventory::world_migrations::*`, \
                `empyrean-testkit::all::login::enter_world::a_character_enters_with_what_its_worlds_layers_made_of_its_things_and_the_shard_keeps_it`, \
                `empyrean-testkit::all::login::enter_world::a_panic_in_a_logins_migration_costs_the_character_nothing_and_stops_no_other_save`, \
                `empyrean-testkit::all::login::enter_world::a_character_whose_migration_could_not_be_written_is_logged_off_as_it_was`, \
                `empyrean-store::all::persistence::shard_migrations::a_character_from_before_version_3_has_no_migrated_layer_and_one_recorded_is_kept`, \
                `empyrean-import::bin::world::tests::a_layer_that_only_migrates_characters_things_has_a_pack_of_its_own`, \
                `empyrean-content::all::content::world_migrations::a_worlds_migrations_ride_in_its_pack_in_lineage_order`",
    },
    Divergence {
        id: "V-long-messages-paced",
        kind: "fix",
        headline: "A message longer than 2 MiB, such as a world's list of 300,000 records, goes out \
                   at 1 MiB a second, with no more on the way than the client can ask for again, so \
                   it arrives over a line that loses a lot or goes quiet. What follows it on its \
                   queue waits for it; the other queues don't. ACE sends any length at once, and \
                   the login then waits for good.",
        tests: "`empyrean-net::all::net::long_messages::a_long_message_arrives_at_the_pace_over_a_line_that_loses_nothing`, \
                `empyrean-net::all::net::long_messages::a_long_message_arrives_over_a_line_that_goes_quiet`, \
                `empyrean-net::all::net::long_messages::a_long_message_keeps_its_pace_over_a_line_that_always_loses_some`, \
                `empyrean-net::all::net::long_messages::a_long_message_waits_with_a_window_unacknowledged`, \
                `empyrean-net::all::net::long_messages::only_the_messages_behind_a_long_one_on_its_queue_wait_for_it`, \
                `empyrean-net::all::net::long_messages::a_message_up_to_the_limit_goes_at_once_and_so_does_any_over_a_stream`, \
                `empyrean-testkit::all::login::dat_patching::a_record_sent_at_the_long_messages_pace_costs_a_patch_no_more_than_its_size`",
    },
    Divergence {
        id: "V-loot-heritage",
        kind: "era",
        headline: "A world can say how much of its magic loot is for one heritage: until April 2010 \
                   only that heritage can use it, for less Arcane Lore, and from then on anyone can.",
        tests: "`empyrean-world::all::content::loot_heritage::a_world_without_the_rule_rolls_nothing_for_a_heritage`, \
                `empyrean-world::all::content::loot_heritage::a_kind_of_loot_is_for_a_heritage_as_often_as_its_row_says`, \
                `empyrean-world::all::content::loot_heritage::an_item_drawn_for_a_heritage_is_for_that_one_and_others_draw`, \
                `empyrean-world::all::content::loot_heritage::aces_tables_say_whose_item_they_gave`, \
                `empyrean-world::all::content::loot_heritage::an_item_for_a_heritage_asks_for_a_quarter_of_its_spellcraft_less`, \
                `empyrean-world::all::content::loot_heritage::exceptional_loot_asks_for_less_and_for_no_heritage`, \
                `empyrean-world::all::content::loot_heritage::the_roll_takes_its_chance_and_weights_to_the_last_number`, \
                `empyrean-world::all::content::loot_heritage::an_assessment_names_the_heritage_as_the_first_clients_and_the_later_ones_read_it`, \
                `empyrean-world::all::content::source_loot::a_world_can_say_which_of_launchs_loot_is_for_a_heritage`, \
                `empyrean-common::lib::world_rules::tests::loot_for_one_heritage_is_a_worlds_choice`, \
                `empyrean-content::lib::loot_pools::tests::a_kind_of_loot_is_for_a_heritage_at_a_chance_and_draws_from_some`, \
                `empyrean-world-db::lib::tests::whose_a_kind_of_loot_may_be_is_a_file_by_its_kind`, \
                `empyrean-import::bin::world::tests::a_worlds_spell_selections_and_cantrips_are_carried_in_its_pack_and_sql`",
    },
    Divergence {
        id: "V-loot-weight",
        kind: "retail",
        headline: "What a piece of loot loses of its kind's weight goes by its tier alone, in steps \
                   of a tenth: 5 to 15% at tiers 1 and 2, and from tier 6 on 15 to 55%, for armor, \
                   shields and weapons alike, as recorded at the end of retail. ACE takes up to half \
                   off a weapon and three quarters off armor, goes on past tier 6, and leaves shields \
                   whole. In a world of an earlier month it is inferred.",
        tests: "`empyrean-world::all::content::loot_weight::loot_loses_weight_in_steps_that_go_by_its_tier_alone`, \
                `empyrean-world::all::content::loot_weight::better_treasure_loses_weight_more_often_and_no_more_of_it`",
    },
    Divergence {
        id: "V-magic-criticals-by-month",
        kind: "era",
        headline: "Until July 2004 a projectile spell's critical hit adds half the spell's least \
                   damage, and a caster's imbues are weaker. The chance with nothing to raise it \
                   is 2% in August 2002 and 5% from November.",
        tests: "`empyrean-common::lib::era::tests::launch_has_the_first_magic_criticals_and_february_2005_the_last`, \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::a_war_spells_critical_adds_half_its_least_damage_until_july_2004`, \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::a_bare_spells_critical_chance_is_2_percent_then_5`, \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::a_casters_imbues_grow_from_150_skill_to_400_until_july_2004`",
    },
    Divergence {
        id: "V-masked-weapon-amounts",
        kind: "retail",
        headline: "A weapon that strikes critically more often or harder, or cleaves armor or \
                   resistances, says so without the amount, as retail's did. ACE sends the \
                   amount.",
        tests: "`empyrean-world::all::players::assessing_things::a_weapons_special_strikes_are_told_without_their_amounts`",
    },
    Divergence {
        id: "V-modifyskill-without-the-skill",
        kind: "fix",
        headline: "`@modifyskill` on a player who doesn't have the skill says so, where ACE's \
                   command fails with no answer.",
        tests: "`empyrean-command::all::commands::admin_commands::modifyskill_on_a_player_without_the_skill_says_so`",
    },
    Divergence {
        id: "V-moonstone-mana",
        kind: "era",
        headline: "A world can say how much maximum mana moonstone adds: 100 at first, 250 from August \
                   2003, 500 from May 2011.",
        tests: "`empyrean-world::all::content::crafting::a_world_can_say_what_moonstone_adds`",
    },
    Divergence {
        id: "V-natural-resistance-by-month",
        kind: "era",
        headline: "A world can let natural resistances reduce Hollow damage, as in April and May \
                   2002, and keep drain resistance to health drains, as until June 2003.",
        tests: "`empyrean-world::all::combat::player_combat::endurance::a_world_can_let_natural_resistances_reduce_hollow_damage`, \
                `empyrean-world::all::combat::player_combat::endurance::a_world_can_keep_drain_resistance_to_health_drains`",
    },
    Divergence {
        id: "V-offers-close-after-15-seconds",
        kind: "retail",
        headline: "An offer of fellowship or allegiance nobody answers closes after 15 seconds, and \
                   the player it was made to is told so as well as the one who made it. An answer \
                   after that says nothing.",
        tests: "`empyrean-world::all::inventory::trade::timeouts_follow_the_type`, \
                `empyrean-world::all::social::fellowship::the_confirmation_popup_adds_declines_and_expires`, \
                `empyrean-world::all::social::allegiance::an_unanswered_offer_is_aborted_as_a_timeout`, \
                `empyrean-testkit::all::social::allegiance::an_unanswered_offer_times_out`",
    },
    Divergence {
        id: "V-one-answer-pays-once",
        kind: "retail",
        headline: "While a player's yes/no question is open, whoever asks such questions is too busy \
                   for that player's gifts and starts nothing more for them. The question closes \
                   after 10 seconds as a no, and an answer counts though the one who asked is busy.",
        tests: "`empyrean-testkit::all::emotes::npc_emotes::someone_waiting_for_an_answer_takes_no_gift_and_pays_once`, \
                `empyrean-testkit::all::emotes::npc_emotes::a_yes_no_question_left_open_is_a_no_after_ten_seconds`, \
                `empyrean-testkit::all::emotes::npc_emotes::an_answer_counts_while_the_one_who_asked_is_busy`",
    },
    Divergence {
        id: "V-one-description",
        kind: "retail",
        headline: "A thing with a long description is sent without its short one, as retail \
                   did. ACE sends both.",
        tests: "`empyrean-world::all::players::assessing_things::a_short_description_is_sent_only_without_a_long_one`",
    },
    Divergence {
        id: "V-one-time-drops",
        kind: "dereth",
        headline: "A world can limit a creature trophy to one drop per shard. The shard records \
                   it before it drops and remembers it after a restart or a change of layer.",
        tests: "`empyrean-world::all::content::loot::world_treasure::only_the_first_corpse_on_a_shard_receives_a_one_time_drop`, \
                `empyrean-store::all::persistence::shard_migrations::a_drop_is_claimed_once_across_connections_and_restarts_of_an_upgraded_shard`, \
                `empyrean-store::all::persistence::shard_migrations::rolling_back_a_batch_leaves_a_one_time_drop_available`",
    },
    Divergence {
        id: "V-only-changed-settings-are-stored",
        kind: "fix",
        headline: "A shard stores only the server properties an operator changed, so the rest \
                   follow the server's own defaults, and `resetproperty` puts one back to its \
                   default. The first start after a shard stored every default deletes those \
                   rows and lists the ones it keeps.",
        tests: "`empyrean-world::all::world::server_properties::a_fresh_shard_stores_no_setting`, \
                `empyrean-world::all::world::server_properties::an_operators_change_is_one_row_and_reset_deletes_it`, \
                `empyrean-world::all::world::server_properties::the_first_start_deletes_stored_defaults_and_lists_the_rest`, \
                `empyrean-command::all::commands::empyrean_commands::resetproperty_puts_a_changed_property_back_to_its_default_at_once`",
    },
    Divergence {
        id: "V-open-lock-difficulty",
        kind: "retail",
        headline: "A door or chest that can lock tells how hard its lock is to pick while it \
                   is unlocked too, as retail did. ACE leaves it out.",
        tests: "`empyrean-world::all::players::assessing_things::an_open_lock_still_tells_its_difficulty`",
    },
    Divergence {
        id: "V-phasing",
        kind: "dereth",
        headline: "With `[federation] phasing` on, players of linked worlds who stand where this \
                   world's players stand are shown there as untouchable players who walk, jump, \
                   hold what they wield, play effects and speak, and this world's players in \
                   theirs; `@dn phase off` takes a character out, `dn admin phase off` the world.",
        tests: "`empyrean-testkit::all::federation::phase::*`, \
                `empyrean-world::lib::federation::phase::*`, \
                `empyrean-server::lib::federation_link::tests::the_phasing_settings_are_read_and_one_the_world_cannot_serve_keeps_phasing_off`, \
                `empyrean-server::all::config::config_discovery::a_phasing_setting_that_cannot_be_served_keeps_phasing_off_and_stops_nothing`, \
                `empyrean-common::all::config::toml_config::every_kept_key_parses`, \
                `empyrean-common::all::config::toml_config::a_phasing_setting_of_the_wrong_kind_keeps_only_phasing_off`, \
                `empyrean-testkit::all::federation::conformance::empyrean_passes_every_world_check`",
    },
    Divergence {
        id: "V-plurals-add-an-s",
        kind: "retail",
        headline: "An item or creature with no plural name of its own is counted with an `s` added, \
                   whatever its name ends in: `Boness`, `Phalanxs`, `Exarchs`.",
        tests: "`empyrean-common::all::ace_common::common_helpers::a_plural_adds_an_s_whatever_the_name_ends_in`",
    },
    Divergence {
        id: "V-questions-close-on-the-server",
        kind: "fix",
        headline: "A question about a craft, a skill, an attribute or an augmentation that nobody \
                   answers is closed by the server itself. ACE waits for the client to refuse it, \
                   which the client doesn't do when another question came after it, and then no \
                   question of that kind can be asked until the player's next login.",
        tests: "`empyrean-world::all::content::crafting::an_unanswered_craft_question_makes_room_for_the_next`, \
                `empyrean-testkit::all::emotes::npc_emotes::a_question_left_open_behind_another_can_be_asked_again`",
    },
    Divergence {
        id: "V-remembered-events",
        kind: "dereth",
        headline: "A world can mark an event whose state the server remembers when a script or an \
                   operator changes it, so a restart leaves it as it was. A later month that \
                   changes the event or forgets it ends that, and so does `event clear`.",
        tests: "`empyrean-testkit::all::emotes::server_quests::a_restart_keeps_the_counts_the_claims_and_the_remembered_events`, \
                `empyrean-testkit::all::emotes::server_quests::a_later_month_ends_what_it_forgets_and_nothing_else`, \
                `empyrean-testkit::all::emotes::server_quests::a_month_that_changes_the_events_row_ends_what_was_remembered`, \
                `empyrean-testkit::all::emotes::server_quests::an_operator_starts_and_clears_a_remembered_event_from_the_console`, \
                `empyrean-store::all::persistence::shard_migrations::a_shard_of_any_version_keeps_the_servers_quests_claims_and_events`, \
                `empyrean-content::all::content::server_marks::marks_ride_beside_rows_that_are_packed_as_before`, \
                `empyrean-world-db::lib::tests::the_check_refuses_a_mark_that_cannot_work_and_a_remembered_event_that_never_ends`",
    },
    Divergence {
        id: "V-rewards-to-the-last-point",
        kind: "retail",
        headline: "Experience and luminance are paid to the last point however large the reward, and \
                   a trinket's bonus drops its fraction.",
        tests: "`empyrean-world::all::players::death_xp::a_large_reward_is_paid_to_the_last_point`",
    },
    Divergence {
        id: "V-second-heritage-skills",
        kind: "era",
        headline: "A world's rows can give a heritage a second set of free skills, which an NPC swaps \
                   a character to and back, with what it spent on them returned. ACE has the NPC's \
                   action and does nothing on it; without such rows neither does Empyrean.",
        tests: "`empyrean-testkit::all::interactions::heritage_skills::a_swap_gives_the_second_set_and_a_swap_back_leaves_everything_as_it_was`, \
                `empyrean-testkit::all::interactions::heritage_skills::a_swap_returns_what_was_spent_on_the_skills_of_either_set_and_on_no_other`, \
                `empyrean-testkit::all::interactions::heritage_skills::a_reset_after_a_swap_keeps_the_second_sets_skills_and_lowers_the_first_sets`, \
                `empyrean-testkit::all::interactions::heritage_skills::a_world_without_second_sets_or_with_consolidated_weapon_skills_swaps_nothing`, \
                `empyrean-command::all::commands::fix_and_account_commands::verify_skill_credits_takes_the_second_heritage_sets_skills_as_free`, \
                `empyrean-world::all::inventory::world_migrations::a_character_on_the_second_set_has_that_sets_skills_taken_back_and_the_first_sets_refunded`, \
                `empyrean-world::all::world::served_layer::a_heritages_second_set_is_no_part_of_the_creation_table_served`",
    },
    Divergence {
        id: "V-server-quests",
        kind: "dereth",
        headline: "A world can mark a quest that only the first players on the server may do, or \
                   one that everyone's solves add up for. A claim is written before anything is \
                   handed out, `qst server` lists and erases, and \
                   `first_on_server_per_character` gives each character one instead.",
        tests: "`empyrean-testkit::all::emotes::server_quests::only_the_first_player_gets_what_only_the_first_may_have`, \
                `empyrean-testkit::all::emotes::server_quests::nobody_takes_two_of_what_the_first_few_may_have`, \
                `empyrean-testkit::all::emotes::server_quests::a_claim_is_in_the_shard_before_its_reward_and_the_player_after_it`, \
                `empyrean-testkit::all::emotes::server_quests::a_claim_the_shard_cannot_write_hands_out_nothing`, \
                `empyrean-testkit::all::emotes::server_quests::an_item_for_the_first_is_refused_to_the_next_with_a_line_of_the_servers`, \
                `empyrean-testkit::all::emotes::server_quests::whoever_has_one_of_the_first_few_items_is_told_so_at_the_second`, \
                `empyrean-testkit::all::emotes::server_quests::an_item_that_does_not_fit_leaves_its_quest_to_the_next`, \
                `empyrean-testkit::all::emotes::server_quests::an_operator_can_give_each_character_what_only_the_first_may_have`, \
                `empyrean-testkit::all::emotes::server_quests::erasing_a_characters_quest_leaves_the_servers_count`, \
                `empyrean-testkit::all::emotes::server_quests::everyones_solves_add_up`, \
                `empyrean-testkit::all::emotes::server_quests::a_restart_keeps_the_counts_the_claims_and_the_remembered_events`, \
                `empyrean-testkit::all::emotes::server_quests::an_operator_lists_and_erases_what_the_server_has_done_from_the_console`, \
                `empyrean-testkit::all::emotes::server_quests::an_operator_sets_what_everyone_does_together_and_nothing_else`, \
                `empyrean-testkit::all::emotes::server_quests::erasing_a_claim_takes_the_stamp_off_a_character_who_is_away`, \
                `empyrean-store::all::persistence::shard_migrations::a_shard_of_any_version_keeps_the_servers_quests_claims_and_events`, \
                `empyrean-world-db::lib::tests::a_quest_counted_for_the_server_and_a_remembered_event_are_marked_on_their_rows`",
    },
    Divergence {
        id: "V-shots-lead-along-the-ground",
        kind: "fix",
        headline: "An arrow or a war spell at a creature that has just climbed a step is aimed at \
                   it, where ACE's goes over its head.",
        tests: "`empyrean-world::all::monsters::monster_ai::an_arrow_at_a_creature_that_has_just_climbed_a_step_is_not_aimed_over_its_head`, \
                `empyrean-testkit::all::magic::war_bolt::a_bolt_at_a_player_who_has_just_climbed_a_step_is_not_aimed_over_their_head`, \
                `empyrean-testkit::all::combat::missiles_on_real_content::real::arrows_reach_a_chasing_holtburg_drudge_that_lunges_through_them`",
    },
    Divergence {
        id: "V-skill-bonus-of-damage-rolled",
        kind: "era",
        headline: "Before Throne of Destiny, a caster's skill adds a share of the damage the spell \
                   rolled, not of its least damage.",
        tests: "`empyrean-common::lib::era::tests::launch_has_the_first_magic_criticals_and_february_2005_the_last`, \
                `empyrean-world::all::magic::spellcasting::launch_projectiles::the_war_skill_bonus_is_a_share_of_the_damage_rolled_through_february_2005`",
    },
    Divergence {
        id: "V-skill-credits-by-the-world",
        kind: "fix",
        headline: "The skill credit check counts what each level gives by the world's own table, \
                   where ACE always counts by the end of retail's.",
        tests: "`empyrean-command::all::commands::fix_and_account_commands::verify_skill_credits_counts_by_the_worlds_own_levels`, \
                `empyrean-command::all::commands::playtest_character::real::the_end_of_retails_levels_give_the_credits_ace_lists`",
    },
    Divergence {
        id: "V-slippery-death-items",
        kind: "era",
        headline: "At Launch, items that always drop on death count toward the usual loss. \
                   Dark Thaw makes them extra drops.",
        tests: "`empyrean-world::all::players::death_xp::launch_death_rules::a_slippery_key_counts_toward_death_loss_until_dark_thaw`",
    },
    Divergence {
        id: "V-specialization-limit",
        kind: "era",
        headline: "Skill alteration and credit checks use the world's specialization limit. \
                   It starts at 50 credits, rises to 64 and reaches 70 at Master of Arms.",
        tests: "`empyrean-common::lib::world_rules::tests::the_specialization_limit_is_a_nonnegative_count_of_credits`, \
                `empyrean-testkit::all::interactions::gems_and_enlightenment::uses::the_gem_counts_the_full_specialization_against_the_worlds_limit`",
    },
    Divergence {
        id: "V-stamina-and-mana-drain-share",
        kind: "retail",
        headline: "Drain Stamina and Drain Mana Other I to III take 25% of the target's pool, as \
                   retail's did, where ACE's data has 10, 15 and 20%; the content is corrected as \
                   it is read, on end-of-retail worlds only.",
        tests: "`empyrean-content::lib::corrections::tests::the_low_stamina_and_mana_drains_take_a_quarter_of_the_pool`, \
                `empyrean-content::lib::corrections::tests::a_world_that_stores_another_drain_share_keeps_it`",
    },
    Divergence {
        id: "V-starter-items",
        kind: "dereth",
        headline: "A world can change the starting items for a skill and heritage while keeping the era's spells.",
        tests: "`empyrean-world::all::players::chargen::a_world_can_change_the_starting_kit_and_equip_an_older_weapon_skill`, \
                `empyrean-world-db::lib::tests::a_patch_can_replace_starter_items_for_named_skills_and_heritages`",
    },
    Divergence {
        id: "V-streaks-skip-windup",
        kind: "era",
        headline: "A world can cast streaks with no wind-up before its spell table marks them, as \
                   retail did from January 2003.",
        tests: "`empyrean-world::all::magic::launch_spell_fixes::a_world_can_cast_its_streaks_without_a_windup`",
    },
    Divergence {
        id: "V-trade-accept-names-the-items",
        kind: "retail",
        headline: "Accepting a trade counts only for the items the player saw. If the other side \
                   changed something a moment before, the player is told \"Trade confirmation \
                   failed...\" and has to accept again, as on retail. ACE takes the accept.",
        tests: "`empyrean-world::all::inventory::trade::an_accept_of_another_trade_than_the_one_on_the_table_is_refused`, \
                `empyrean-testkit::all::inventory::trade::an_accept_that_crosses_a_change_is_refused`",
    },
    Divergence {
        id: "V-tried-conversations",
        kind: "dereth",
        headline: "The console can try a conversation for a world builder: what a character says \
                   and does to a player of a chosen level, quests and items. It is tried in a \
                   world of its own, and nothing of it is kept.",
        tests: "`empyrean-command::all::commands::conversation::*`",
    },
    Divergence {
        id: "V-umbraen-void-clothing",
        kind: "fix",
        headline: "An Umbraen woman's void body wears what her usual body does, as in retail. ACE \
                   has a typing error in that body's number. Nothing in the game has it today.",
        tests: "`empyrean-world::all::players::void_body::an_umbraen_womans_void_body_wears_the_armor_her_usual_one_does`",
    },
    Divergence {
        id: "V-weapon-attack-skills",
        kind: "retail",
        headline: "Eighteen weapons attack with the skill retail's did, seven with Heavy, two with \
                   Light and nine with Finesse Weapons, where ACE's data still has a melee skill \
                   retired in 2012 and so uses the player's best one. Seventeen of them also have \
                   the kind of weapon retail showed, such as sword or dagger, which ACE's data \
                   leaves out: assessing one shows it, a heritage's mastery goes by it as it did \
                   by the old skill, and Weapon Tailoring Kits, which refused these weapons, now \
                   take them. The content is corrected as it is read, on end-of-retail worlds \
                   only; a weapon made before keeps its old skill and gets no kind.",
        tests: "`empyrean-content::lib::corrections::tests::eighteen_weapons_read_with_retails_attack_skill`, \
                `empyrean-content::lib::corrections::tests::a_world_that_stores_another_weapon_skill_keeps_it`, \
                `empyrean-world::all::combat::player_combat::a_starter_knife_is_fought_with_at_finesse_weapons`, \
                `empyrean-world::all::combat::player_combat::a_starter_knife_is_still_a_dagger_to_a_heritages_mastery`, \
                `empyrean-world::all::content::crafting::a_weapon_that_reads_with_its_kind_can_be_tailored`, \
                `empyrean-world::all::content::world_pack_corrections::recorded_content_real::real_content::eighteen_weapons_are_made_with_retails_attack_skill`",
    },
    Divergence {
        id: "V-wielded-sets",
        kind: "fix",
        headline: "Creatures carry weapons and shields as often as they did in retail. In a \
                   creature's table of weapons, the bows and blades that are one choice are rolled \
                   as one, so it gets one of them, and what is listed after a bow's own arrows is \
                   rolled whether it got the bow or not. ACE rolls each bow apart, so a creature can \
                   get none or several, and gives the rest only with the last bow.",
        tests: "`empyrean-world::all::inventory::wielded_sets::items_that_continue_a_set_are_one_choice_with_it`, \
                `empyrean-world::all::inventory::wielded_sets::a_set_after_a_bows_arrows_does_not_hang_on_the_bow`, \
                `empyrean-world::all::inventory::wielded_sets::a_set_that_reaches_a_full_share_starts_a_new_roll_at_the_next_item`, \
                `empyrean-world::all::inventory::wielded_sets::a_table_of_bows_blades_and_a_shield_gives_each_its_own_share`, \
                `empyrean-world::all::inventory::wielded_sets::items_that_continue_a_set_with_nothing_nested_before_them_are_given_too`",
    },
    Divergence {
        id: "V-world-lists",
        kind: "dereth",
        headline: "A world that publishes its portals and places sends them to a Dereth client \
                   that asks, over the game connection.",
        tests: "`empyrean-world::all::net::world_lists::only_a_client_that_takes_the_lists_is_told_the_world_publishes_them`, \
                `empyrean-world::all::net::world_lists::a_client_that_does_not_take_the_lists_is_sent_the_same_by_a_world_that_publishes_them`, \
                `empyrean-world::all::net::world_lists::a_client_reads_both_lists_whole_and_a_kept_copy_is_one_short_answer`, \
                `empyrean-world::all::net::world_lists::a_part_of_a_list_that_changed_or_one_past_its_end_is_answered_start_again`, \
                `empyrean-world::all::net::world_lists::lists_not_made_yet_are_asked_for_again_and_come_once_they_are`, \
                `empyrean-world::all::net::world_lists::a_session_is_sent_so_many_parts_a_second_and_no_more`, \
                `empyrean-world::all::net::world_lists::a_world_that_publishes_no_lists_does_not_answer_for_them`, \
                `empyrean-testkit::all::net::world_lists_in_world::a_character_in_the_world_is_answered_for_the_worlds_lists`",
    },
    Divergence {
        id: "V-world-rares",
        kind: "era",
        headline: "A world can say which items each tier of rares drops; the tiers it leaves out \
                   drop ACE's.",
        tests: "`empyrean-world::all::content::loot::a_world_can_say_which_rares_a_tier_drops`, \
                `empyrean-world-db::lib::tests::a_patch_sets_the_rare_rate_and_one_tier_of_rares_at_a_time`",
    },
];

#[cfg(test)]
mod tests {
    //! Behaviour: none (the server's register of its departures from ACE, and its published list)

    use super::*;
    use std::collections::BTreeSet;

    /// Ids in the sources that are not citations: a test that plants an id no row has, to see it
    /// change a digest. Each is the file, relative to the server's directory, and the id.
    const NOT_CITATIONS: &[(&str, &str)] = &[("crates/content/src/corrections.rs", "V999")];

    /// This module's own file, which holds every id.
    const THIS_FILE: &str = "testkit/src/divergences.rs";

    /// Whether this run rewrites the published list rather than comparing it.
    fn rewriting() -> bool {
        std::env::var_os(REWRITE_VAR).is_some_and(|v| v != "0" && !v.is_empty())
    }

    /// What is wrong with the ids of `rows`, in order: an id listed twice, a number past
    /// [`LAST_NUMBERED`], a number after a named row, a badly formed name, a name out of
    /// alphabetical order.
    fn order_problems(rows: &[Divergence]) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for d in rows {
            if !seen.insert(d.id) {
                out.push(format!("{} is listed twice", d.id));
            }
        }
        let first_named = rows
            .iter()
            .position(|d| d.number().is_none())
            .unwrap_or(rows.len());
        let (numbered, named) = rows.split_at(first_named);
        for d in numbered {
            if d.number().is_some_and(|n| n == 0 || n > LAST_NUMBERED) {
                out.push(format!(
                    "{} is past the last numbered, V{LAST_NUMBERED}",
                    d.id
                ));
            }
        }
        for d in named {
            if !is_named_id(d.id) {
                out.push(format!(
                    "{} is neither numbered before every named row nor a name: `V-` and \
                     lowercase words joined by hyphens",
                    d.id
                ));
            }
        }
        for pair in named.windows(2) {
            if pair[0].id >= pair[1].id {
                out.push(format!(
                    "the named divergences stand in alphabetical order: {} before {}",
                    pair[1].id, pair[0].id
                ));
            }
        }
        out
    }

    /// **Every id is numbered or named, once, in order.** The numbered ones are exactly `V1` to
    /// [`LAST_NUMBERED`] less the numbers never given ([`UNUSED`]), in the order they were
    /// published; the named ones follow them, in alphabetical order.
    #[test]
    fn every_divergence_is_numbered_or_named_in_order() {
        let problems = order_problems(DIVERGENCES);
        assert!(problems.is_empty(), "{problems:#?}");
        let have: BTreeSet<u32> = DIVERGENCES.iter().filter_map(Divergence::number).collect();
        let want: BTreeSet<u32> = (1..=LAST_NUMBERED)
            .filter(|n| !UNUSED.contains(n))
            .collect();
        assert_eq!(
            have, want,
            "the numbered divergences are V1 to the last numbered, less the numbers never given"
        );
    }

    /// The order check refuses a named row out of alphabetical order, a numbered row after a
    /// named one, a number past the last numbered, a badly formed name and an id listed twice.
    #[test]
    fn a_misnamed_or_misordered_row_is_refused() {
        let problems = |ids: &[&str]| {
            let rows: Vec<Divergence> = ids
                .iter()
                .map(|&id| Divergence {
                    id: Box::leak(id.to_owned().into_boxed_str()),
                    kind: "fix",
                    headline: "A headline.",
                    tests: "",
                })
                .collect();
            order_problems(&rows)
        };
        assert_eq!(
            problems(&["V1", "V3", "V2", "V-alpha", "V-beta"]),
            Vec::<String>::new()
        );
        let past = format!("V{}", LAST_NUMBERED + 1);
        for bad in [
            &["V1", "V-beta", "V-alpha"][..],
            &["V1", "V-alpha", "V2"],
            &["V1", &past],
            &["V1", "V-Alpha"],
            &["V1", "V-alpha_beta"],
            &["V1", "V-alpha", "V-alpha"],
            &["V1", "V1"],
        ] {
            assert!(!problems(bad).is_empty(), "{bad:?} passes");
        }
    }

    /// A named id is `V-` and lowercase words of letters and digits joined by single hyphens,
    /// beginning with a letter; a number is not a name.
    #[test]
    fn a_named_id_is_lowercase_words_joined_by_hyphens() {
        for id in ["V-portal-storms", "V-x2-loot", "V-chess"] {
            assert!(is_named_id(id), "{id}");
        }
        for id in [
            "V602",
            "V-602",
            "V-Portal-storms",
            "V-portal--storms",
            "V-portal-",
            "V-",
            "portal-storms",
            "V-portal_storms",
            "V-2x-loot",
        ] {
            assert!(!is_named_id(id), "{id}");
        }
    }

    /// Every row has one of the six kinds; a numbered row may keep an earlier kind, and only the
    /// oldest retirements have none.
    #[test]
    fn every_row_has_a_kind() {
        for d in DIVERGENCES {
            let earlier = d.number().is_some()
                && (EARLIER_KINDS.contains(&d.kind) || (d.kind.is_empty() && d.retired()));
            assert!(
                KINDS.contains(&d.kind) || earlier,
                "{} has the kind {:?}, which is none of {KINDS:?}",
                d.id,
                d.kind
            );
        }
    }

    /// Every row is one table row: no cell holds a pipe or a line break, every row has a
    /// headline, and a retired row lists no tests.
    #[test]
    fn every_row_is_one_table_row_with_a_headline() {
        for d in DIVERGENCES {
            for (what, text) in [
                ("kind", d.kind),
                ("headline", d.headline),
                ("tests", d.tests),
            ] {
                assert!(
                    !text.contains('|') && !text.contains('\n'),
                    "{}'s {what} would break the table: {text:?}",
                    d.id
                );
            }
            assert!(!d.headline.trim().is_empty(), "{} has no headline", d.id);
            assert!(
                !d.retired() || d.tests.is_empty(),
                "{} is retired but lists tests",
                d.id
            );
        }
    }

    /// **Every id the server's code cites is a row of the register**, so a citation can't name a
    /// divergence that was never written down.
    #[test]
    fn every_id_the_server_cites_is_in_the_register() {
        let server = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let cited = cited_ids(&server);
        assert!(
            cited.len() > 1000,
            "only {} citations found under {}",
            cited.len(),
            server.display()
        );
        let missing: Vec<_> = cited
            .iter()
            .filter(|(file, id)| {
                file != THIS_FILE
                    && lookup(id).is_none()
                    && !NOT_CITATIONS.contains(&(file.as_str(), id.as_str()))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "ids cited that the register does not hold: {missing:?}"
        );
    }

    /// The citation scan takes `V` and digits or `V-` and a name as a word of its own, and
    /// nothing longer or embedded.
    #[test]
    fn a_citation_is_a_v_id_standing_alone() {
        assert_eq!(
            ids_in("DIVERGE: V459. (V553) see V-portal-storms, V-x2-loot."),
            ["V459", "V553", "V-portal-storms", "V-x2-loot"]
        );
        assert_eq!(
            ids_in("V2V3 AV4 V4a V_5 V- V-Name x_V6"),
            Vec::<String>::new()
        );
        assert_eq!(ids_in("V7-"), ["V7"]);
        assert_eq!(ids_in("V-tail-"), ["V-tail"]);
    }

    /// **The published list is what the register generates.** A changed row or a new divergence
    /// changes the file, and the change is a diff to read; with [`REWRITE_VAR`] set the file is
    /// rewritten instead.
    #[test]
    fn the_published_list_is_what_the_register_generates() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PUBLISHED);
        let want = render();
        if rewriting() {
            std::fs::write(&path, want.as_bytes())
                .unwrap_or_else(|e| panic!("rewriting {}: {e}", path.display()));
            return;
        }
        let have = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} did not load: {e}", path.display()))
            .replace("\r\n", "\n");
        assert!(
            have == want,
            "{} is not what the register generates; rewrite it with {REWRITE_VAR}=1 and read the \
             diff",
            path.display()
        );
    }
}
