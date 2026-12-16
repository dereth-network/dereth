//! The runner's own tests, with no data file: reading a case, playing it through a fixture of the
//! test's own, in the runner's process or over the plugin connection, checking and reporting.
//!
//! Behaviour: none (the runner's reading, selecting, checking and reporting; what a host does is
//! pinned by the conformance cases themselves, run through it)

mod runner;
