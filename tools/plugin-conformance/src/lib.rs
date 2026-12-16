//! The conformance runner for Dereth's plugin API: it reads the conformance cases, plays each
//! through a host's fixture and checks what came out.
//!
//! **Depends on** `toml` to read a case, `serde_json` for what it hands a fixture and for its
//! reports, and the plugin connection (`dereth-plugin-process`, `dereth-plugin-remote`,
//! `dereth-plugin-api`'s values) to reach a host in a process of its own; nothing of any host's.
//! **Used by** each host's conformance tests: the test kit, with its plugin driver as the
//! fixture; and as the `dereth-plugin-conformance` command, by any host that serves its fixture
//! over the plugin connection (the headless client, the desktop client, the retail host).
//!
//! **Must never** depend on a host's crates: every host runs the same runner, so none can read a
//! case its own way.
//!
//! The cases are folders under `docs/plugins/conformance/<profile>/`, each a small plugin and an
//! `expect.toml` saying what it proves (`says`), what it is for and needs (`[case]`), what it runs
//! in (`[scenario]`), what happens (`[[step]]`) and what it must produce (`[expect]`);
//! `docs/plugins/conformance.md` describes them. This library reads them ([`read_case`],
//! [`cases`]), plays each through a host's [`Fixture`] ([`run_case`]) and checks what came out
//! ([`check()`]). A host writes only its fixture: setting up a scenario and taking each step in its
//! own way. Everything else is here, so every host's results mean the same.
//!
//! A host in a process of its own serves its fixture over the plugin connection: the runner
//! connects as a plugin does, with the mode `fixture` ([`socket`]). A host started for conformance
//! alone welcomes it.
//!
//! ```no_run
//! # fn fixture() -> Box<dyn dereth_plugin_conformance::Fixture> { unimplemented!() }
//! let suite = std::path::Path::new("docs/plugins/conformance");
//! let mut host = fixture();
//! for case in dereth_plugin_conformance::cases(suite, "core").expect("the core cases") {
//!     let run = dereth_plugin_conformance::run_case(host.as_mut(), &case);
//!     println!("{} {:?}", run.case, run.verdict);
//! }
//! ```

mod case;
mod check;
pub mod cli;
pub mod json;
pub mod needs;
mod outcome;
mod report;
mod run;
pub mod socket;
mod verify;
mod version;

pub use case::{
    case_dirs, cases, plugin_id, profiles, read_case, read_case_as_is, Budget, Case, CaseError,
    Header, Scenario, Side, Step, DEFAULT_CHARACTER, DEFAULT_GROUND, EXPECT_KEYS, GAMES,
    NOT_A_PLACE, PLAYER_STEPS, SERVER_STEPS, WORLD_TABLES,
};
pub use check::{check, PLACE_TOLERANCE};
pub use outcome::{Author, Event, EventKind, Outcome, Printed};
pub use report::{
    run_suite, select, suite_hash, tally, world_of, CaseRecord, Options, ProfileRecord,
    ProfileVerdict, Report,
};
pub use run::{
    run_case, run_case_in, AnyWorld, Begin, CaseRun, Clock, Description, Fixture, FixtureError,
    Verdict,
};
pub use verify::Claims;
pub use version::Version;

/// The conformance cases' folder, relative to the repository's root.
pub const CASES_DIR: &str = "docs/plugins/conformance";

/// The conformance cases' folder in the tree this runner was built from.
#[must_use]
pub fn built_suite() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(CASES_DIR)
}
