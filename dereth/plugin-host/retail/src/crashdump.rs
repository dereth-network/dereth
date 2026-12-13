//! A test's crash dumps (`--crash-dump`, only with `--test`): when the client crashes with the host
//! in it, a small dump of the process for the test to look at, and a line in the host's log saying
//! what the fault was and where.
//!
//! - **Where:** the host's settings folder, under [`DIR`], one file a crash ([`file_name`]); the
//!   newest [`KEEP`] are kept, older ones removed at the next start ([`to_remove`]).
//! - **What a dump holds** ([`DUMP_FLAGS`]): the threads, their registers and their stacks, the
//!   modules loaded and unloaded, and the fault. Not the process's own parameters (its command
//!   line, which carries the account's password, and its environment), not its data sections and
//!   not its heap: as little as a look at the fault needs.
//! - **The line** ([`describe`]): the fault by name, and where it was, as a module and an offset
//!   into it ([`place`]).
//! - **Nothing else changes:** the host's filter is the process's last word on a fault no one else
//!   handled, and it hands the fault on to the filter that was there before it.
//!
//! Test-only for now: a player-facing dump would first need the password off the client's command
//! line.

/// The folder of dumps, in the host's settings folder.
pub const DIR: &str = "crashes";

/// How many dumps are kept.
pub const KEEP: usize = 5;

/// What a dump holds: the threads with their stacks and registers, the modules, and the fault
/// (the normal dump), the modules once loaded and let go, and each thread's times and start.
/// Left out, each on purpose: the process's and its threads' own blocks (which hold the command
/// line and the environment), the data sections, the memory pointed to from the stacks, the
/// handles, and the whole memory.
pub const DUMP_FLAGS: u32 = NORMAL | WITH_UNLOADED_MODULES | WITH_THREAD_INFO;

/// The kinds of dump, as the system's dump writer numbers them.
pub const NORMAL: u32 = 0x0000_0000;
pub const WITH_DATA_SEGS: u32 = 0x0000_0001;
pub const WITH_FULL_MEMORY: u32 = 0x0000_0002;
pub const WITH_HANDLE_DATA: u32 = 0x0000_0004;
pub const WITH_UNLOADED_MODULES: u32 = 0x0000_0020;
pub const WITH_INDIRECTLY_REFERENCED_MEMORY: u32 = 0x0000_0040;
pub const WITH_PROCESS_THREAD_DATA: u32 = 0x0000_0100;
pub const WITH_PRIVATE_READ_WRITE_MEMORY: u32 = 0x0000_0200;
pub const WITH_FULL_MEMORY_INFO: u32 = 0x0000_0800;
pub const WITH_THREAD_INFO: u32 = 0x0000_1000;

/// A dump's file name, from the local time it was written and the process's number:
/// `acclient-20261207-153000-1234.dmp`, so that names sort by time.
#[must_use]
pub fn file_name(time: (u16, u16, u16, u16, u16, u16), pid: u32) -> String {
    let (y, mo, d, h, mi, s) = time;
    format!("acclient-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}-{pid}.dmp")
}

/// Whether `name` is one of the dumps' file names.
fn is_dump(name: &str) -> bool {
    name.starts_with("acclient-")
        && name.ends_with(".dmp")
        && name["acclient-".len()..name.len() - ".dmp".len()]
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-')
}

/// Of the files `names` in the folder of dumps, the dumps to remove so the newest [`KEEP`] stay;
/// any other file is left.
#[must_use]
pub fn to_remove(names: &[String]) -> Vec<String> {
    let mut dumps: Vec<&String> = names.iter().filter(|n| is_dump(n)).collect();
    dumps.sort();
    let old = dumps.len().saturating_sub(KEEP);
    dumps.into_iter().take(old).cloned().collect()
}

/// Where `at` is: `name+0x…` in the module loaded at `module` (its base and file name), or the
/// bare address in none.
#[must_use]
pub fn place(at: usize, module: Option<(usize, &str)>) -> String {
    match module {
        Some((base, name)) if at >= base => format!("{name}+{:#x}", at - base),
        _ => format!("{at:#010x} (in no module)"),
    }
}

/// The fault `code` at `at` (with the fault's own `information`, and the module it is in), as the
/// host's log says it.
#[must_use]
pub fn describe(
    code: u32,
    information: &[usize],
    at: usize,
    module: Option<(usize, &str)>,
) -> String {
    let what = match code {
        0xC000_0005 => {
            let how = match information.first() {
                Some(0) => "reading",
                Some(1) => "writing",
                Some(8) => "running code at",
                _ => "at",
            };
            match information.get(1) {
                Some(address) => format!("access violation {how} {address:#010x}"),
                None => "access violation".to_owned(),
            }
        }
        0xC000_00FD => "stack overflow".to_owned(),
        0xC000_001D => "illegal instruction".to_owned(),
        0xC000_0096 => "privileged instruction".to_owned(),
        0xC000_0094 => "integer divide by zero".to_owned(),
        0xC000_0095 => "integer overflow".to_owned(),
        0xC000_0374 => "heap corruption".to_owned(),
        0x8000_0003 => "breakpoint".to_owned(),
        other => format!("exception {other:#010x}"),
    };
    format!("crash: {what} at {}", place(at, module))
}

/// A rehearsal of a crash, for a test: on a thread of its own, a fault the host makes and handles
/// itself, its dump written as the host's filter writes one; where it went.
#[cfg(all(windows, target_arch = "x86"))]
pub use crate::windows::crash::rehearse;
