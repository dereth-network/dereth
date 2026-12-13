//! The check that this is the client the table is for, over the client's image as it is mapped:
//! its image base, link stamp and size, its file version, then every entry's signature at its
//! address and every read's anchor. Nothing here writes; it reads bytes.
//!
//! A core entry that does not match keeps the host off ([`check`] fails). Any other entry that
//! does not match is left out ([`Checked::left_out`]).

use crate::table::{matches, Entry, Kind, Table};

/// The client's image as mapped: `bytes` from `base` on.
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    pub base: u32,
    pub bytes: &'a [u8],
}

impl<'a> Image<'a> {
    /// The `len` bytes at address `at`, when the image holds them.
    #[must_use]
    pub fn at(&self, at: u32, len: usize) -> Option<&'a [u8]> {
        let start = at.checked_sub(self.base)? as usize;
        self.bytes.get(start..start.checked_add(len)?)
    }

    fn u16_at(&self, offset: usize) -> Option<u16> {
        let b = self.bytes.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32_at(&self, offset: usize) -> Option<u32> {
        let b = self.bytes.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// What the image's headers say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headers {
    pub image_base: u32,
    pub image_size: u32,
    pub link_stamp: u32,
    /// The file version's four numbers, from its version resource.
    pub version: Option<[u16; 4]>,
}

/// Why the host stays off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The headers do not read as a 32-bit program.
    NotAProgram,
    /// Not the client the table is for: what differs.
    NotTheClient(String),
    /// A core entry does not match: its name.
    CoreEntry(String),
    /// A core entry's site cannot be hooked: its name, and why.
    Site { name: String, why: String },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAProgram => write!(f, "the client's image does not read as a 32-bit program"),
            Self::NotTheClient(why) => write!(f, "this isn't the client the host is for: {why}"),
            Self::CoreEntry(name) => write!(
                f,
                "the client does not hold what the host needs at {name}, so the host stays off"
            ),
            Self::Site { name, why } => {
                write!(f, "{name} cannot be hooked ({why}), so the host stays off")
            }
        }
    }
}

/// The resource directory's type of a version resource.
const VERSION_RESOURCE: u32 = 16;
/// The mark of a fixed file version record.
const FIXED_VERSION_MARK: u32 = 0xFEEF_04BD;

/// The headers of the image.
///
/// # Errors
/// The image does not read as a 32-bit program.
pub fn headers(image: &Image<'_>) -> Result<Headers, Refusal> {
    let pe = image.u32_at(0x3C).ok_or(Refusal::NotAProgram)? as usize;
    if image.bytes.get(..2) != Some(b"MZ") || image.bytes.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err(Refusal::NotAProgram);
    }
    let optional = pe + 24;
    if image.u16_at(optional) != Some(0x10B) {
        return Err(Refusal::NotAProgram);
    }
    let get = |o: usize| image.u32_at(o).ok_or(Refusal::NotAProgram);
    Ok(Headers {
        link_stamp: get(pe + 8)?,
        image_base: get(optional + 28)?,
        image_size: get(optional + 56)?,
        version: version(image, get(optional + 96 + 2 * 8)?),
    })
}

/// The file version in the version resource under the resource directory at `rva`.
fn version(image: &Image<'_>, rva: u32) -> Option<[u16; 4]> {
    if rva == 0 {
        return None;
    }
    let root = rva as usize;
    // A directory: 16 bytes, then its named and its numbered entries, 8 bytes each.
    let entries = |dir: usize| -> Option<Vec<(u32, u32)>> {
        let count = usize::from(image.u16_at(dir + 12)?) + usize::from(image.u16_at(dir + 14)?);
        (0..count)
            .map(|i| {
                Some((
                    image.u32_at(dir + 16 + 8 * i)?,
                    image.u32_at(dir + 20 + 8 * i)?,
                ))
            })
            .collect()
    };
    let subdir = |to: u32| (to & 0x8000_0000 != 0).then(|| root + (to & 0x7FFF_FFFF) as usize);
    let (_, by_type) = entries(root)?
        .into_iter()
        .find(|(id, _)| *id == VERSION_RESOURCE)?;
    let names = subdir(by_type)?;
    let (_, by_name) = *entries(names)?.first()?;
    let langs = subdir(by_name)?;
    let (_, leaf) = *entries(langs)?.first()?;
    if leaf & 0x8000_0000 != 0 {
        return None;
    }
    let data = root + leaf as usize;
    let at = image.u32_at(data)? as usize;
    let size = image.u32_at(data + 4)? as usize;
    let block = image.bytes.get(at..at.checked_add(size)?)?;
    let mark = FIXED_VERSION_MARK.to_le_bytes();
    let fixed = block.windows(4).position(|w| w == mark)?;
    let word = |o: usize| -> Option<u32> {
        let b = block.get(fixed + o..fixed + o + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let (high, low) = (word(8)?, word(12)?);
    let half = |v: u32, upper: bool| -> u16 {
        let h = if upper { v >> 16 } else { v & 0xFFFF };
        u16::try_from(h).unwrap_or(u16::MAX)
    };
    Some([
        half(high, true),
        half(high, false),
        half(low, true),
        half(low, false),
    ])
}

/// Whether `e` is where the table says, in `image`.
#[must_use]
pub fn entry_matches(image: &Image<'_>, e: &Entry) -> bool {
    match e.kind {
        Kind::Read => e.anchor.as_ref().is_some_and(|a| {
            image
                .at(a.address, a.signature.len())
                .is_some_and(|b| matches(&a.signature, b))
                && image
                    .at(a.address.wrapping_add(a.operand), 4)
                    .is_some_and(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == e.address)
        }),
        Kind::Detour | Kind::Call | Kind::Redirect => image
            .at(e.address, e.signature.len())
            .is_some_and(|b| matches(&e.signature, b)),
        Kind::Patch => patch_state(image, e).is_some(),
        Kind::PatchSet => patch_set_states(image, e).iter().any(|(_, s)| s.is_some()),
    }
}

/// The values of `e` whose anchor, in `image`, doesn't name them: each a value the client may
/// not use as the table says, to be left out.
#[must_use]
pub fn values_not_found(image: &Image<'_>, e: &Entry) -> Vec<String> {
    e.value_anchors
        .iter()
        .filter(|(name, a)| {
            let named = image
                .at(a.address, a.signature.len())
                .is_some_and(|b| matches(&a.signature, b))
                && image
                    .at(a.address.wrapping_add(a.operand), 4)
                    .is_some_and(|b| {
                        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])) == e.value(name)
                    });
            !named
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// Every value of `table` whose anchor doesn't name it in `image`: `(entry, value)`.
#[must_use]
pub fn table_values_not_found(
    image: &Image<'_>,
    table: &crate::table::Table,
) -> Vec<(String, String)> {
    table
        .entries
        .iter()
        .flat_map(|e| {
            values_not_found(image, e)
                .into_iter()
                .map(|v| (e.name.clone(), v))
        })
        .collect()
}

/// What a patch's site holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchState {
    /// The client's own bytes: the fix may change them.
    Stock,
    /// The fix's own bytes, already there.
    Patched,
    /// Another patcher's bytes for the same fix.
    FixedElsewhere,
}

/// What patch `e`'s site holds in `image`; none when its signature doesn't match or its bytes are
/// none the entry knows, so the site is left alone.
#[must_use]
pub fn patch_state(image: &Image<'_>, e: &Entry) -> Option<PatchState> {
    let p = e.patch.as_ref()?;
    let site = image.at(e.address, e.signature.len())?;
    if !matches(&e.signature, site) {
        return None;
    }
    let at = p.at as usize;
    let now = site.get(at..at + p.from.len())?;
    if now == p.from.as_slice() {
        Some(PatchState::Stock)
    } else if now == p.to.as_slice() {
        Some(PatchState::Patched)
    } else if p.also_fixed.iter().any(|b| now == b.as_slice()) {
        Some(PatchState::FixedElsewhere)
    } else {
        None
    }
}

/// What the check found: the entries that matched, and those left out with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub matched: Vec<String>,
    pub left_out: Vec<String>,
}

/// The whole check, in order: headers, then every entry.
///
/// # Errors
/// Not the client the table is for, or a core entry does not match.
pub fn check(image: &Image<'_>, table: &Table) -> Result<Checked, Refusal> {
    let h = headers(image)?;
    let c = &table.client;
    let mut differs = Vec::new();
    if image.base != c.image_base || h.image_base != c.image_base {
        differs.push("it is not loaded where the client loads");
    }
    if h.link_stamp != c.link_stamp {
        differs.push("its link stamp differs");
    }
    if h.image_size != c.image_size || image.bytes.len() < c.image_size as usize {
        differs.push("its image size differs");
    }
    if h.version != Some(c.version) {
        differs.push("its file version differs");
    }
    if !differs.is_empty() {
        return Err(Refusal::NotTheClient(differs.join("; ")));
    }
    let mut out = Checked {
        matched: Vec::new(),
        left_out: Vec::new(),
    };
    for e in &table.entries {
        if entry_matches(image, e) {
            out.matched.push(e.name.clone());
        } else if e.is_core() {
            return Err(Refusal::CoreEntry(e.name.clone()));
        } else {
            out.left_out.push(e.name.clone());
        }
    }
    Ok(out)
}

/// What each place of patch set `e` holds in `image`: where its byte is and its state, or none
/// when the place hasn't the set's shape or its byte is none the entry knows (it is left alone).
#[must_use]
pub fn patch_set_states(image: &Image<'_>, e: &Entry) -> Vec<(u32, Option<(u32, PatchState)>)> {
    /// The longest the shape runs, from its place.
    const SHAPE_LEN: usize = 40;
    let (Some(p), Some(shape)) = (e.patch.as_ref(), e.shape.as_deref()) else {
        return e.sites.iter().map(|&s| (s, None)).collect();
    };
    e.sites
        .iter()
        .map(|&site| {
            let state = image.at(site, SHAPE_LEN).and_then(|code| {
                let at = crate::fixes::shape_byte(shape, code)?;
                let byte = code.get(at..=at)?;
                let state = if byte == p.from.as_slice() {
                    PatchState::Stock
                } else if byte == p.to.as_slice() {
                    PatchState::Patched
                } else {
                    return None;
                };
                Some((site.wrapping_add(u32::try_from(at).ok()?), state))
            });
            (site, state)
        })
        .collect()
}

/// The most bytes a function of the client's spans, for a direct call to hold the return address
/// before it.
const FUNCTION_SPAN: usize = 0x4000;

/// A call just before a return address in the client's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// A near call of the function at this address.
    Direct(usize),
    /// A call through memory or a register.
    Indirect,
    /// No call.
    None,
}

/// The call whose return address is `v`, reading the code before it with `byte(k)` (the byte `k`
/// before `v`): a near call, a call through memory (`[address]`, `[reg]` or `[reg + small]`), or a
/// call through a register.
pub fn call_before(byte: impl Fn(usize) -> u8, v: usize) -> Call {
    if byte(5) == 0xE8 {
        let rel = i32::from_le_bytes([byte(4), byte(3), byte(2), byte(1)]);
        return Call::Direct(v.wrapping_add_signed(rel as isize));
    }
    let indirect = (byte(6) == 0xFF && byte(5) == 0x15)
        || (byte(2) == 0xFF && byte(1) & 0xF8 == 0xD0)
        || (byte(2) == 0xFF && matches!(byte(1), 0x10..=0x13 | 0x16 | 0x17))
        || (byte(3) == 0xFF && matches!(byte(2), 0x50..=0x53 | 0x55..=0x57));
    if indirect {
        Call::Indirect
    } else {
        Call::None
    }
}

/// Whether a return address whose call is `call` goes on the chain `found` (nearest first): the
/// first must be the client's call into the system, through a pointer or an import; each further
/// one a direct call of the function holding the last found.
pub fn chained(found: &[usize], call: Call) -> bool {
    match (found.last(), call) {
        (None, Call::Indirect) => true,
        (Some(&inner), Call::Direct(target)) => target <= inner && inner - target < FUNCTION_SPAN,
        _ => false,
    }
}

/// Of the values on a stack that point into the client's code, nearest first, the chain of calls
/// a message came through, at most `most` long: see [`chained`]. `byte(a)` reads the client's
/// code at address `a`.
pub fn chain(
    values: impl IntoIterator<Item = usize>,
    byte: impl Fn(usize) -> u8,
    most: usize,
) -> Vec<usize> {
    chain_from(values, byte, most, |call| call == Call::Indirect)
}

/// As [`chain`], for code of the client's own that a hook stands in for: the nearest is a direct
/// call of `into` (the hooked function's place), each further one as there.
pub fn chain_into(
    values: impl IntoIterator<Item = usize>,
    byte: impl Fn(usize) -> u8,
    most: usize,
    into: usize,
) -> Vec<usize> {
    chain_from(values, byte, most, |call| call == Call::Direct(into))
}

fn chain_from(
    values: impl IntoIterator<Item = usize>,
    byte: impl Fn(usize) -> u8,
    most: usize,
    first: impl Fn(Call) -> bool,
) -> Vec<usize> {
    let mut found = Vec::new();
    for v in values {
        if found.len() == most {
            break;
        }
        let call = call_before(|k| byte(v - k), v);
        let goes_on = if found.is_empty() {
            first(call)
        } else {
            chained(&found, call)
        };
        if goes_on {
            found.push(v);
        }
    }
    found
}
