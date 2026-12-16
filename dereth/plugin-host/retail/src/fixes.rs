//! The client fixes: changes to the retail client's own code that mend faults of the client's,
//! each a switch of its own. A fix is bytes of the client's code changed at start, before the
//! client runs, at the places the hook table names (its `patch` and `patch-set` entries, grouped by
//! the fix).
//!
//! - **The switches:** each fix's default, then the player's own file in the host's settings
//!   folder, then the starter's `--fix <name>=on|off` for that start: the table, its defaults and
//!   the file are the start's ([`dereth_retail_start::fixes`]), so the launcher's checkboxes and the
//!   host read the same.
//! - **The plan:** for each fix switched on, each of its sites is patched when it holds the client's
//!   own bytes, left as it is when it holds the fix already (ours, or another patcher's), and left
//!   alone, with a line in the host's log, when it holds anything else ([`plan`]). A fix switched
//!   off changes nothing. `full-screen-fallback` is [`crate::fullscreen`]'s, `view-fit`
//!   [`crate::viewfit`]'s, and `close-on-disconnect` and `fellowship-withdrawal` the host's own
//!   frames'.
//!
//! The palette fix follows the leak eriknihlen found and published (see `THIRD-PARTY.md`).

use crate::image::{patch_set_states, patch_state, Image, PatchState};
use crate::table::{Kind, Table};

pub use dereth_retail_start::fixes::{known, parse_switch, Fix, Switches, FILE, FIXES};

/// The patches a test asks for, not fixes of the player's: `start-behind` (the starter's
/// `--start-behind`) has a test's client make its window hidden, show it first at its normal size
/// but not in use, and never bring it forward itself. Never in a player's client.
pub const TEST_PATCHES: &[&str] = &[START_BEHIND];

/// The group of `--start-behind`'s patches.
pub const START_BEHIND: &str = "start-behind";

/// A test's watch on its client's window (with `--start-behind`): the hook on the window's own
/// handling of its messages, which notes when it is made active or shown.
pub const WINDOW_WATCH: &str = "game-window-messages";

/// `table` without the window watch's hook, as the host arms it for anything but a test's client
/// kept behind.
pub fn leave_out_window_watch(table: &mut Table) {
    table.entries.retain(|e| e.name != WINDOW_WATCH);
}

/// The hooks of the fixes that work by hooking the client rather than changing its bytes, each
/// with its fix: written only when the fix is on at start.
pub const FIX_HOOKS: &[(&str, &str)] = &[
    ("full-screen-fallback", "make-device-call"),
    ("full-screen-fallback", "reset-device-call"),
];

/// `table` without the hooks of the fixes `switches` has off ([`FIX_HOOKS`]), as the host arms it.
pub fn leave_out_switched_off(table: &mut Table, switches: &Switches) {
    table.entries.retain(|e| {
        FIX_HOOKS
            .iter()
            .all(|&(fix, hook)| e.name != hook || switches.is_on(fix))
    });
}

/// The shapes a patch set's places may have, by name.
pub const SHAPES: &[&str] = &[SIGNED_REMAINDER_BY_FOUR];

/// The padding of a packing or unpacking cursor to four bytes, as the client's compiler made it
/// from a signed remainder: a mask of the address with its sign bit kept (`and` with `0x80000003`),
/// within twelve bytes a skip of the fix-up for a non-negative result (`jns`), the fix-up of a
/// negative one on the same register (`dec`, `or -4`, `inc`), perhaps a `pop`, and a jump on
/// zero, past the padding. Its top byte is the mask's last.
pub const SIGNED_REMAINDER_BY_FOUR: &str = "signed-remainder-by-four";

/// Whether `name` is a shape the host knows.
#[must_use]
pub fn known_shape(name: &str) -> bool {
    SHAPES.contains(&name)
}

/// Where in `code` (which starts at the place) the shape `shape` keeps the byte its patch set
/// changes; none when the place hasn't that shape. The byte itself is not looked at.
#[must_use]
pub fn shape_byte(shape: &str, code: &[u8]) -> Option<usize> {
    match shape {
        SIGNED_REMAINDER_BY_FOUR => remainder_mask_top(code),
        _ => None,
    }
}

/// [`SIGNED_REMAINDER_BY_FOUR`]: the offset of the mask's top byte.
fn remainder_mask_top(code: &[u8]) -> Option<usize> {
    let (register, mask) = match code {
        [0x25, ..] => (0, 1),
        [0x81, m, ..] if m & 0xF8 == 0xE0 => (m & 7, 2),
        _ => return None,
    };
    if code.get(mask..mask + 3)? != [0x03, 0x00, 0x00] {
        return None;
    }
    let after = mask + 4;
    let skip = (after..=after + 12).find(|&k| code.get(k..k + 2) == Some(&[0x79, 0x05][..]))?;
    let fix_up = [
        0x48 + register,
        0x83,
        0xC8 + register,
        0xFC,
        0x40 + register,
    ];
    if code.get(skip + 2..skip + 7)? != fix_up {
        return None;
    }
    let mut next = skip + 7;
    if (0x58..=0x5F).contains(code.get(next)?) {
        next += 1;
    }
    match code.get(next..next + 2)? {
        [0x74, _] | [0x0F, 0x84] => Some(mask + 3),
        _ => None,
    }
}

/// Every place in `code` (starting at address `base`) that has shape `shape` with byte `stock`
/// where the shape keeps it: what a patch set of that shape should list.
#[must_use]
pub fn find_shape(shape: &str, code: &[u8], base: u32, stock: u8) -> Vec<u32> {
    (0..code.len())
        .filter(|&i| shape_byte(shape, &code[i..]).is_some_and(|b| code[i + b] == stock))
        .filter_map(|i| u32::try_from(i).ok().map(|i| base.wrapping_add(i)))
        .collect()
}

/// The most lines a fix writes about places it left alone; the rest are counted.
const LEFT_ALONE_LINES: usize = 8;

/// The fixes' patches for one client: the bytes to write, each at its address, and the lines that
/// say what each fix did, for the host's log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Planned {
    pub writes: Vec<(u32, Vec<u8>)>,
    pub log: Vec<String>,
}

/// What the fixes `switches` turns on would change in the client `image`, from `table`'s patches:
/// a site holding the client's own bytes is written; one already fixed (by this host, or another
/// patcher's bytes the table knows) is left as it is; one holding anything else, or whose signature
/// doesn't match, is left alone and said. A fix switched off writes nothing.
#[must_use]
pub fn plan(image: &Image<'_>, table: &Table, switches: &Switches) -> Planned {
    plan_groups(
        image,
        table,
        FIXES.iter().map(|f| (f.name, switches.is_on(f.name))),
    )
}

/// The patches of a test's own group `group` ([`TEST_PATCHES`]), by the fixes' rules.
#[must_use]
pub fn plan_test(image: &Image<'_>, table: &Table, group: &str) -> Planned {
    plan_groups(image, table, [(group, true)])
}

/// [`plan`] over `groups`, each on or off, in order.
fn plan_groups<'a>(
    image: &Image<'_>,
    table: &Table,
    groups: impl IntoIterator<Item = (&'a str, bool)>,
) -> Planned {
    let mut out = Planned::default();
    for (fix, on) in groups {
        if !on {
            out.log.push(format!("client fix {fix}: off"));
            continue;
        }
        // A fix of the host's own frames or hooks, not the client's code, has nothing to plan.
        if !table
            .entries
            .iter()
            .any(|e| e.group == fix && matches!(e.kind, Kind::Patch | Kind::PatchSet))
        {
            out.log.push(format!("client fix {fix}: on"));
            continue;
        }
        let (mut patched, mut fixed, mut alone) = (0, 0, 0);
        let mut said = 0;
        let mut left = |out: &mut Planned, what: String| {
            if said < LEFT_ALONE_LINES {
                out.log.push(format!(
                    "client fix {fix}: {what} does not hold the bytes it expects, and is left alone"
                ));
            }
            said += 1;
        };
        for e in table.entries.iter().filter(|e| e.group == fix) {
            let Some(p) = &e.patch else {
                continue;
            };
            let places: Vec<(String, Option<(u32, PatchState)>)> = match e.kind {
                Kind::Patch => vec![(
                    e.name.clone(),
                    patch_state(image, e).map(|s| (e.address.wrapping_add(p.at), s)),
                )],
                Kind::PatchSet => patch_set_states(image, e)
                    .into_iter()
                    .map(|(site, state)| (format!("{} at {site:#010x}", e.name), state))
                    .collect(),
                _ => continue,
            };
            for (what, state) in places {
                match state {
                    Some((at, PatchState::Stock)) => {
                        out.writes.push((at, p.to.clone()));
                        patched += 1;
                    }
                    Some((_, PatchState::Patched | PatchState::FixedElsewhere)) => {
                        // A patch's own line; a patch set's many places are only counted.
                        if e.kind == Kind::Patch {
                            out.log.push(format!(
                                "client fix {fix}: {what} is fixed already, and left as it is"
                            ));
                        }
                        fixed += 1;
                    }
                    None => {
                        left(&mut out, what);
                        alone += 1;
                    }
                }
            }
        }
        if alone > LEFT_ALONE_LINES {
            out.log.push(format!(
                "client fix {fix}: {} more left alone",
                alone - LEFT_ALONE_LINES
            ));
        }
        out.log.push(format!(
            "client fix {fix}: on, {patched} patched, {fixed} fixed already, {alone} left alone"
        ));
    }
    out
}

/// The free stretches of the address space below `below`, of those `free` (each a base and a
/// size), as whole multiples of `granularity` (the system's allocation granularity), as they are
/// to be reserved so that the client is given memory above it: a test's way to show the client
/// at addresses only a long session reaches.
#[must_use]
pub fn low_reservations(free: &[(u32, u32)], granularity: u32, below: u32) -> Vec<(u32, u32)> {
    let g = granularity.max(1);
    free.iter()
        .filter_map(|&(base, size)| {
            let start = base.checked_add(g - 1)? / g * g;
            let end = base.saturating_add(size).min(below) / g * g;
            (end > start).then(|| (start, end - start))
        })
        .collect()
}

/// The table's entries of the palette count, armed only for a test that asks for it (the
/// starter's `--count-palettes`), never in a player's client.
pub const PALETTE_COUNT: &[&str] = &["palette-made", "palette-let-go"];

/// `table` without the palette count's entries, as a player's client arms it (and a test's that
/// doesn't ask for the count).
pub fn leave_out_palette_count(table: &mut Table) {
    table
        .entries
        .retain(|e| !PALETTE_COUNT.contains(&e.name.as_str()));
}

/// How often the palette count is said in the host's log, in seconds.
pub const PALETTE_LINE_EVERY: f64 = 60.0;

/// A test's count of the palettes the client's two modified-palette makers make, and of those it
/// lets go, to show the palette fix at work: without it, none is ever let go.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteCount {
    /// Where the palettes' maker returns to in each of the two modified-palette makers.
    copy_return: u32,
    swaps_return: u32,
    copies: u64,
    swapped: u64,
    freed: u64,
    /// The palettes made and not yet let go.
    live: std::collections::BTreeSet<u32>,
    next_line: Option<f64>,
}

impl PaletteCount {
    /// A count of the palettes made where the maker returns to `copy_return` (a copy) or
    /// `swaps_return` (one with swaps applied).
    #[must_use]
    pub fn new(copy_return: u32, swaps_return: u32) -> Self {
        Self {
            copy_return,
            swaps_return,
            copies: 0,
            swapped: 0,
            freed: 0,
            live: std::collections::BTreeSet::new(),
            next_line: None,
        }
    }

    /// The client makes palette `palette`, its maker to return to `returns_to`: counted when
    /// that is one of the two modified-palette makers, and kept until it is let go.
    pub fn made(&mut self, palette: u32, returns_to: u32) {
        if returns_to == self.copy_return {
            self.copies += 1;
        } else if returns_to == self.swaps_return {
            self.swapped += 1;
        } else {
            return;
        }
        self.live.insert(palette);
    }

    /// Whether `palette` is one counted and not yet let go: only such a one is read.
    #[must_use]
    pub fn tracked(&self, palette: u32) -> bool {
        self.live.contains(&palette)
    }

    /// The client lets go of a reference to `palette`, whose count of references was `count`
    /// before: freed when that was the last.
    pub fn let_go(&mut self, palette: u32, count: u32) {
        if count == 1 && self.live.remove(&palette) {
            self.freed += 1;
        }
    }

    /// The count, as the host's log says it.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "palettes: made {}+{}, freed {}, live {}",
            self.copies,
            self.swapped,
            self.freed,
            self.live.len()
        )
    }

    /// The line, when [`PALETTE_LINE_EVERY`] has passed since the last (the first at `now`).
    pub fn due(&mut self, now: f64) -> Option<String> {
        match self.next_line {
            Some(next) if now < next => None,
            _ => {
                self.next_line = Some(now + PALETTE_LINE_EVERY);
                Some(self.line())
            }
        }
    }
}
