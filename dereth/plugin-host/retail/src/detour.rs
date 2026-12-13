//! The detour writer, over bytes: what to write at a function's entry so our code runs first, the
//! trampoline that runs what was moved aside and goes on into the function, and the bytes to put
//! back. Only making the pages writable and flushing the instruction cache are the platform's.
//!
//! A site that already starts with a jump belongs to another tool that got there first. The writer
//! refuses it, and does not chain behind the other tool: the host stays off for that entry.

/// A 5-byte relative jump.
const JMP: u8 = 0xE9;
/// A 5-byte relative call.
const CALL: u8 = 0xE8;
/// A 2-byte relative jump.
const JMP_SHORT: u8 = 0xEB;
/// An indirect jump (`FF 25`) through a pointer.
const JMP_INDIRECT: [u8; 2] = [0xFF, 0x25];
/// What fills the moved bytes after our jump.
const NOP: u8 = 0x90;
/// A jump's length.
pub const JUMP_LEN: usize = 5;
/// A jump's length, as an address offset.
const JUMP_LEN_U32: u32 = 5;

/// Why a site is not hooked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetourError {
    /// Another tool's jump is already there.
    AlreadyHooked,
    /// The bytes there are not the signature's.
    NotTheSignature,
    /// Fewer bytes to move than a jump takes, or more than the signature fixes.
    BadSteal,
}

impl std::fmt::Display for DetourError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AlreadyHooked => "another tool already hooks it",
            Self::NotTheSignature => "its bytes are not the ones the table gives",
            Self::BadSteal => "what it moves aside is not a whole fixed run of its signature",
        })
    }
}

/// One detour, planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub site: u32,
    /// What was at the site: put back to undo the detour.
    pub original: Vec<u8>,
    /// What goes at the site: a jump to our code, then fill.
    pub at_site: Vec<u8>,
    /// Where the trampoline goes.
    pub trampoline_at: u32,
    /// The trampoline: the moved bytes, then a jump back into the function after them.
    pub trampoline: Vec<u8>,
}

/// A relative jump from `from` to `to`.
#[must_use]
pub fn jump(from: u32, to: u32) -> [u8; JUMP_LEN] {
    let rel = to.wrapping_sub(from.wrapping_add(JUMP_LEN_U32));
    let r = rel.to_le_bytes();
    [JMP, r[0], r[1], r[2], r[3]]
}

/// A relative call from `from` to `to`.
#[must_use]
pub fn call(from: u32, to: u32) -> [u8; JUMP_LEN] {
    let mut c = jump(from, to);
    c[0] = CALL;
    c
}

/// A redirect at `site`, which holds `current`: where the client has `from` there, `to` (the same
/// arguments pushed) and then a call of `hook`, which returns to just after `from`, where the
/// client's own call returned. The client's callee is never called by these bytes; `hook` calls it
/// itself if it will.
///
/// # Errors
/// The bytes there are not `from`, or `to` and a call don't fill exactly `from`'s room.
pub fn redirect(
    site: u32,
    current: &[u8],
    from: &[u8],
    to: &[u8],
    hook: u32,
) -> Result<Patch, DetourError> {
    if to.len() + JUMP_LEN != from.len() {
        return Err(DetourError::BadSteal);
    }
    if current.get(..from.len()) != Some(from) {
        return Err(DetourError::NotTheSignature);
    }
    let call_at = site.wrapping_add(u32::try_from(to.len()).map_err(|_| DetourError::BadSteal)?);
    let mut at_site = to.to_vec();
    at_site.extend_from_slice(&call(call_at, hook));
    Ok(Patch {
        site,
        original: from.to_vec(),
        at_site,
        trampoline_at: 0,
        trampoline: Vec::new(),
    })
}

/// Whether `bytes` start with a jump.
#[must_use]
pub fn starts_with_jump(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(&JMP | &JMP_SHORT)) || bytes.starts_with(&JMP_INDIRECT)
}

/// The detour at `site`, whose bytes are `current`: our code at `hook`, the trampoline at
/// `trampoline_at`, the first `steal` bytes moved there. `signature` is the table's for the site;
/// the moved bytes must all be fixed bytes of it (a byte it leaves open names another place
/// relative to where it is, and cannot move).
///
/// # Errors
/// [`DetourError`].
pub fn plan(
    site: u32,
    current: &[u8],
    signature: &[Option<u8>],
    steal: usize,
    hook: u32,
    trampoline_at: u32,
) -> Result<Patch, DetourError> {
    if starts_with_jump(current) {
        return Err(DetourError::AlreadyHooked);
    }
    if steal < JUMP_LEN || steal > signature.len() || signature[..steal].iter().any(Option::is_none)
    {
        return Err(DetourError::BadSteal);
    }
    if !crate::table::matches(signature, current) {
        return Err(DetourError::NotTheSignature);
    }
    let mut at_site = jump(site, hook).to_vec();
    at_site.resize(steal, NOP);
    let mut trampoline = current[..steal].to_vec();
    trampoline.extend_from_slice(&jump(
        trampoline_at.wrapping_add(u32::try_from(steal).map_err(|_| DetourError::BadSteal)?),
        site.wrapping_add(u32::try_from(steal).map_err(|_| DetourError::BadSteal)?),
    ));
    Ok(Patch {
        site,
        original: current[..steal].to_vec(),
        at_site,
        trampoline_at,
        trampoline,
    })
}

impl Patch {
    /// Write the detour into `memory`, which starts at address `base`.
    ///
    /// # Panics
    /// `memory` does not hold the site.
    pub fn apply(&self, memory: &mut [u8], base: u32) {
        let at = (self.site - base) as usize;
        memory[at..at + self.at_site.len()].copy_from_slice(&self.at_site);
    }

    /// Put the site back as it was, in `memory` from `base`.
    ///
    /// # Panics
    /// `memory` does not hold the site.
    pub fn undo(&self, memory: &mut [u8], base: u32) {
        let at = (self.site - base) as usize;
        memory[at..at + self.original.len()].copy_from_slice(&self.original);
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the detour writer's own rules, over bytes: what it writes, moves and refuses)

    use super::{jump, plan, DetourError, JUMP_LEN};

    /// Addresses of a made-up program, nowhere near the client's.
    const BASE: u32 = 0x1000_0000;
    const HOOK: u32 = 0x2000_0000;
    const TRAMPOLINE: u32 = 0x3000_0000;

    fn sig(bytes: &[u8]) -> Vec<Option<u8>> {
        bytes.iter().copied().map(Some).collect()
    }

    /// A made-up function: 7 bytes of whole instructions, then more.
    const FUNCTION: [u8; 12] = [
        0x53, 0x56, 0x8B, 0xF1, 0x8A, 0x46, 0x10, 0x57, 0x33, 0xFF, 0x33, 0xDB,
    ];

    #[test]
    fn a_detour_jumps_to_the_hook_and_its_trampoline_runs_the_moved_bytes_then_goes_back() {
        let site = BASE + 0x40;
        let p = plan(site, &FUNCTION, &sig(&FUNCTION), 7, HOOK, TRAMPOLINE).expect("planned");
        assert_eq!(p.at_site[..JUMP_LEN], jump(site, HOOK));
        assert_eq!(p.at_site[JUMP_LEN..], [0x90, 0x90]);
        assert_eq!(p.trampoline[..7], FUNCTION[..7]);
        assert_eq!(p.trampoline[7..], jump(TRAMPOLINE + 7, site + 7));
        assert_eq!(p.original, FUNCTION[..7]);
        // The jump's target, worked out from its bytes, is the hook.
        let rel = u32::from_le_bytes([p.at_site[1], p.at_site[2], p.at_site[3], p.at_site[4]]);
        assert_eq!(site.wrapping_add(5).wrapping_add(rel), HOOK);
    }

    #[test]
    fn applying_writes_only_the_moved_bytes_and_undoing_restores_them() {
        let mut memory = vec![0xCC; 0x100];
        memory[0x40..0x40 + FUNCTION.len()].copy_from_slice(&FUNCTION);
        let before = memory.clone();
        let p = plan(BASE + 0x40, &FUNCTION, &sig(&FUNCTION), 7, HOOK, TRAMPOLINE).unwrap();
        p.apply(&mut memory, BASE);
        assert_eq!(memory[0x40..0x47], p.at_site[..]);
        assert_eq!(memory[..0x40], before[..0x40]);
        assert_eq!(memory[0x47..], before[0x47..]);
        p.undo(&mut memory, BASE);
        assert_eq!(memory, before);
    }

    #[test]
    fn a_site_another_tool_already_jumps_from_is_refused_not_chained() {
        for first in [
            &[0xE9, 1, 2, 3, 4, 0x46, 0x10][..],
            &[0xEB, 0x10, 0x8B, 0xF1, 0x8A, 0x46, 0x10],
            &[0xFF, 0x25, 1, 2, 3, 4, 0x10],
        ] {
            let mut bytes = FUNCTION;
            bytes[..first.len()].copy_from_slice(first);
            assert_eq!(
                plan(BASE, &bytes, &sig(&FUNCTION), 7, HOOK, TRAMPOLINE),
                Err(DetourError::AlreadyHooked)
            );
        }
    }

    #[test]
    fn bytes_that_are_not_the_signature_are_refused() {
        let mut bytes = FUNCTION;
        bytes[9] ^= 0xFF;
        assert_eq!(
            plan(BASE, &bytes, &sig(&FUNCTION), 7, HOOK, TRAMPOLINE),
            Err(DetourError::NotTheSignature)
        );
    }

    #[test]
    fn moving_fewer_bytes_than_a_jump_or_an_open_byte_is_refused() {
        assert_eq!(
            plan(BASE, &FUNCTION, &sig(&FUNCTION), 4, HOOK, TRAMPOLINE),
            Err(DetourError::BadSteal)
        );
        let mut open = sig(&FUNCTION);
        open[3] = None;
        assert_eq!(
            plan(BASE, &FUNCTION, &open, 7, HOOK, TRAMPOLINE),
            Err(DetourError::BadSteal)
        );
        assert_eq!(
            plan(BASE, &FUNCTION, &sig(&FUNCTION[..6]), 7, HOOK, TRAMPOLINE),
            Err(DetourError::BadSteal)
        );
    }
}
