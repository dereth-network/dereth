//! The hook table: the places in the client this host hooks, reads or calls, read from the one
//! file that holds them ([`TABLE`]).
//!
//! [`Table::parse`] reads the file and holds it to its rules: every name unique and in kebab-case
//! behavior words, no number in a `what`, a signature at least as long as what a detour moves, and
//! every entry the host uses ([`USED`]) present with the kind, convention and arguments the host's
//! code calls it with, and every byte patch one of the client fixes' ([`crate::fixes`]), leaving
//! the bytes it changes open in its signature. A redirect is one of the client fixes' too, and its
//! signature holds the call it replaces.

use std::collections::BTreeMap;
use std::fmt;

/// The table for the client this host runs in.
pub const TABLE: &str = include_str!("../hooks/acclient-00.00.11.6096.toml");

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Our code runs first at a function's entry.
    Detour,
    /// A function of the client's the host calls.
    Call,
    /// A value of the client's the host reads.
    Read,
    /// Bytes of the client's code the host changes at start, for one of its client fixes.
    Patch,
    /// The same change at many places of one shape, for one of its client fixes: each place is
    /// recognized by its shape (`shape`), and the byte the shape names is changed.
    PatchSet,
    /// A call of the client's sent to the host's code instead, for one of its client fixes: the
    /// call's bytes (`from`) are changed at start to the same arguments pushed (`to`), then a call
    /// of the host's function, which takes them off as the client's callee did.
    Redirect,
}

/// How a function is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    /// Arguments on the stack, the caller takes them off.
    Cdecl,
    /// The object in a register, the arguments on the stack, the function takes them off.
    Thiscall,
    /// Arguments on the stack, the function takes them off.
    Stdcall,
}

/// One byte of a signature: a byte that must be there, or any byte.
pub type Pattern = Vec<Option<u8>>;

/// Where a read's value is named: an instruction of a signed function holds its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub address: u32,
    /// The byte offset, from `address`, of the four bytes that hold the read's address.
    pub operand: u32,
    pub signature: Pattern,
}

/// A patch's bytes: where they are from the entry's address, what the client has there, what the
/// fix writes, and other bytes that mean the site is fixed already (by another patcher).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchBytes {
    pub at: u32,
    pub from: Vec<u8>,
    pub to: Vec<u8>,
    pub also_fixed: Vec<Vec<u8>>,
}

/// One entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// `core`, the capability the entry backs, or the client fix a patch is part of.
    pub group: String,
    pub address: u32,
    /// What a detour moves aside: its first bytes.
    pub steal: usize,
    /// The bytes at `address` (empty for a read, which its anchor checks).
    pub signature: Pattern,
    pub convention: Option<Convention>,
    /// The 4-byte arguments on the stack, besides the object it is called on.
    pub arguments: Option<u32>,
    pub anchor: Option<Anchor>,
    /// A read's fields: their offsets in what it points to.
    pub fields: BTreeMap<String, u32>,
    /// A read's named values.
    pub values: BTreeMap<String, u32>,
    /// Where a value of a read is named: an instruction of a signed function holds it at its
    /// operand, so the value is checked against the client too.
    pub value_anchors: BTreeMap<String, Anchor>,
    /// A patch's bytes; a patch set's, with `at` unused (its shape says where).
    pub patch: Option<PatchBytes>,
    /// A patch set's places, in order, and the shape each has.
    pub sites: Vec<u32>,
    pub shape: Option<String>,
    pub what: String,
}

impl Entry {
    /// Whether the host stays off without it.
    #[must_use]
    pub fn is_core(&self) -> bool {
        self.group == "core"
    }

    /// Field `name` of a read.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<u32> {
        self.fields.get(name).copied()
    }

    /// Value `name` of a read.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<u32> {
        self.values.get(name).copied()
    }
}

/// The client the table is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientId {
    /// Its file version's four numbers.
    pub version: [u16; 4],
    pub image_base: u32,
    pub image_size: u32,
    pub link_stamp: u32,
}

/// The whole table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub client: ClientId,
    pub entries: Vec<Entry>,
}

/// What the host's code expects of an entry it uses: its name, kind, convention and arguments.
#[derive(Debug, Clone, Copy)]
pub struct Use {
    pub name: &'static str,
    pub kind: Kind,
    pub convention: Option<Convention>,
    pub arguments: Option<u32>,
}

const fn uses(
    name: &'static str,
    kind: Kind,
    convention: Option<Convention>,
    arguments: Option<u32>,
) -> Use {
    Use {
        name,
        kind,
        convention,
        arguments,
    }
}

/// Every entry the host's code uses, as it calls it.
pub const USED: &[Use] = &[
    uses(
        "frame-presented",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "drop-made",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "scene-drawn",
        Kind::Detour,
        Some(Convention::Cdecl),
        Some(0),
    ),
    uses(
        "game-viewport",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(4),
    ),
    uses("screen-now", Kind::Read, None, None),
    uses("sound-device", Kind::Read, None, None),
    uses("interface-sounds-on", Kind::Read, None, None),
    uses("sound-only-when-active", Kind::Read, None, None),
    uses("sound-voices", Kind::Read, None, None),
    uses("no-data-id", Kind::Read, None, None),
    uses(
        "sound-attenuation",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(4),
    ),
    uses(
        "sound-voice-start",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(3),
    ),
    uses("render-device", Kind::Read, None, None),
    uses("game-window", Kind::Read, None, None),
    uses("game-clock", Kind::Read, None, None),
    uses("input-manager", Kind::Read, None, None),
    uses("dialogs-on-screen", Kind::Read, None, None),
    uses("grouped-dialogs-on-screen", Kind::Read, None, None),
    uses(
        "line-typed",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses("say-line", Kind::Call, Some(Convention::Thiscall), Some(2)),
    uses(
        "print-chat-line",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(4),
    ),
    uses("chat-system", Kind::Call, Some(Convention::Cdecl), Some(0)),
    uses("ui-system", Kind::Call, Some(Convention::Cdecl), Some(0)),
    uses("make-text", Kind::Call, Some(Convention::Thiscall), Some(1)),
    uses("free-text", Kind::Call, Some(Convention::Thiscall), Some(0)),
    uses(
        "message-arrived",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "player-system",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(0),
    ),
    uses(
        "enter-world-as",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "leave-world",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses("end-client", Kind::Call, Some(Convention::Cdecl), Some(0)),
    uses(
        "question-taken-back",
        Kind::Call,
        Some(Convention::Stdcall),
        Some(2),
    ),
    uses(
        "fellowship-box-made",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "dialog-closed",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(1),
    ),
    uses(
        "game-window-messages",
        Kind::Detour,
        Some(Convention::Stdcall),
        Some(4),
    ),
    uses(
        "message-sending",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "next-action-number",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(0),
    ),
    uses(
        "return-action-number",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(0),
    ),
    uses(
        "send-game-action",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(2),
    ),
    uses(
        "select-object",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(2),
    ),
    uses("selected-object", Kind::Read, None, None),
    uses("use-object", Kind::Call, Some(Convention::Cdecl), Some(3)),
    uses(
        "examine-object",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(1),
    ),
    uses(
        "put-in-container",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(5),
    ),
    uses(
        "drop-on-ground",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(3),
    ),
    uses("merge-stacks", Kind::Call, Some(Convention::Cdecl), Some(3)),
    uses("split-amount", Kind::Read, None, None),
    uses("show-panel", Kind::Call, Some(Convention::Cdecl), Some(2)),
    uses(
        "close-vendor",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "combat-system",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(0),
    ),
    uses(
        "set-combat-mode",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "set-attack-height",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "release-attack",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "abort-attack",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses("cast-spell", Kind::Call, Some(Convention::Cdecl), Some(2)),
    uses("world-view", Kind::Read, None, None),
    uses("find-body", Kind::Call, Some(Convention::Cdecl), Some(1)),
    uses(
        "turn-to-heading",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "set-heading",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "set-autorun",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "hold-motion",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "hold-walk-key",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "camera-control",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "charge-jump",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses("jump", Kind::Call, Some(Convention::Thiscall), Some(1)),
    uses(
        "put-down-jump",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "player-moved",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "press-movement-key",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "set-option",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "confirmation-asked",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(3),
    ),
    uses(
        "plugin-list-asked",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "plugin-asked",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "palette-made",
        Kind::Detour,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "palette-let-go",
        Kind::Detour,
        Some(Convention::Cdecl),
        Some(1),
    ),
    uses("make-device-call", Kind::Redirect, None, Some(7)),
    uses("reset-device-call", Kind::Redirect, None, Some(2)),
    uses("ui-elements", Kind::Read, None, None),
    uses(
        "radar-panel",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses("map-panel", Kind::Call, Some(Convention::Thiscall), Some(1)),
    uses("item-list", Kind::Call, Some(Convention::Thiscall), Some(1)),
    uses("main-chat", Kind::Call, Some(Convention::Thiscall), Some(1)),
    uses(
        "floating-main-chat",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "element-shown",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "element-screen-left",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "element-screen-top",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "find-ui-element",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "display-width",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "display-height",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "view-resize",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses("view-move", Kind::Call, Some(Convention::Thiscall), Some(2)),
    uses(
        "force-display-size",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(3),
    ),
    uses(
        "catch-keys",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "stop-catching-keys",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(2),
    ),
    uses(
        "keys-of-action",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(3),
    ),
    uses("key-named", Kind::Call, Some(Convention::Thiscall), Some(2)),
    uses(
        "keys-clashing",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(3),
    ),
    uses("bind-key", Kind::Call, Some(Convention::Thiscall), Some(5)),
    uses(
        "unbind-key",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(4),
    ),
    uses(
        "key-rows-refreshed",
        Kind::Call,
        Some(Convention::Cdecl),
        Some(1),
    ),
    uses(
        "device-of-control",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
    uses(
        "typing-text",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(0),
    ),
    uses(
        "keyboard-message",
        Kind::Call,
        Some(Convention::Thiscall),
        Some(1),
    ),
];

/// Why a table was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableError(pub String);

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the hook table: {}", self.0)
    }
}

impl std::error::Error for TableError {}

fn err<T>(text: impl Into<String>) -> Result<T, TableError> {
    Err(TableError(text.into()))
}

/// A signature's text, `"8B 0D ?? ?? 90"`, as bytes.
///
/// # Errors
/// A token that is neither two hex digits nor `??`.
pub fn parse_pattern(text: &str) -> Result<Pattern, TableError> {
    text.split_whitespace()
        .map(|t| {
            if t == "??" {
                Ok(None)
            } else if t.len() == 2 {
                u8::from_str_radix(t, 16)
                    .map(Some)
                    .map_err(|_| TableError(format!("{t:?} is not a byte")))
            } else {
                err(format!("{t:?} is not a byte"))
            }
        })
        .collect()
}

/// Whether `bytes` start with `pattern`.
#[must_use]
pub fn matches(pattern: &[Option<u8>], bytes: &[u8]) -> bool {
    bytes.len() >= pattern.len()
        && pattern
            .iter()
            .zip(bytes)
            .all(|(p, b)| p.is_none_or(|p| p == *b))
}

fn is_kebab(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn u32_of(v: &toml::Value, what: &str) -> Result<u32, TableError> {
    v.as_integer()
        .and_then(|i| u32::try_from(i).ok())
        .map_or_else(|| err(format!("{what} is not a 32-bit number")), Ok)
}

fn str_of<'a>(t: &'a toml::Table, key: &str, what: &str) -> Result<&'a str, TableError> {
    t.get(key)
        .and_then(toml::Value::as_str)
        .map_or_else(|| err(format!("{what} has no {key}")), Ok)
}

fn numbers(t: &toml::Table, key: &str, what: &str) -> Result<BTreeMap<String, u32>, TableError> {
    let Some(v) = t.get(key) else {
        return Ok(BTreeMap::new());
    };
    let Some(m) = v.as_table() else {
        return err(format!("{what}'s {key} is not a table"));
    };
    m.iter()
        .map(|(k, v)| Ok((k.clone(), u32_of(v, &format!("{what}'s {key}.{k}"))?)))
        .collect()
}

fn version(text: &str) -> Result<[u16; 4], TableError> {
    let parts: Vec<u16> = text
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| TableError(format!("version {text:?} is not four numbers")))?;
    parts
        .try_into()
        .map_err(|_| TableError(format!("version {text:?} is not four numbers")))
}

fn entry(t: &toml::Table) -> Result<Entry, TableError> {
    let name = str_of(t, "name", "an entry")?.to_owned();
    let what_of = format!("entry {name}");
    let kind = match str_of(t, "kind", &what_of)? {
        "detour" => Kind::Detour,
        "call" => Kind::Call,
        "read" => Kind::Read,
        "patch" => Kind::Patch,
        "patch-set" => Kind::PatchSet,
        "redirect" => Kind::Redirect,
        k => {
            return err(format!(
                "{what_of}: kind {k:?} is not detour, call, read, patch, patch-set or redirect"
            ))
        }
    };
    let convention = match t.get("convention").and_then(toml::Value::as_str) {
        None => None,
        Some("cdecl") => Some(Convention::Cdecl),
        Some("thiscall") => Some(Convention::Thiscall),
        Some("stdcall") => Some(Convention::Stdcall),
        Some(c) => {
            return err(format!(
                "{what_of}: convention {c:?} is not cdecl, thiscall or stdcall"
            ))
        }
    };
    let sites = match t.get("sites") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .ok_or_else(|| TableError(format!("{what_of}'s sites is not a list")))?
            .iter()
            .map(|a| u32_of(a, &format!("{what_of}'s site")))
            .collect::<Result<Vec<_>, _>>()?,
    };
    // A patch set is where its first place is.
    let address = match (t.get("address"), sites.first()) {
        (Some(a), _) => u32_of(a, &format!("{what_of}'s address"))?,
        (None, Some(&first)) if kind == Kind::PatchSet => first,
        (None, _) => return err(format!("{what_of} has no address")),
    };
    let signature = match t.get("signature").and_then(toml::Value::as_str) {
        Some(s) => parse_pattern(s)?,
        None => Vec::new(),
    };
    let steal = match t.get("steal") {
        Some(v) => u32_of(v, &format!("{what_of}'s steal"))? as usize,
        None => 0,
    };
    let arguments = t
        .get("arguments")
        .map(|v| u32_of(v, &format!("{what_of}'s arguments")))
        .transpose()?;
    let anchor = match t.get("anchor") {
        None => None,
        Some(a) => Some(anchor_of(a, &format!("{what_of}'s anchor"))?),
    };
    let mut value_anchors = BTreeMap::new();
    if let Some(v) = t.get("value_anchors") {
        let v = v
            .as_table()
            .ok_or_else(|| TableError(format!("{what_of}'s value_anchors is not a table")))?;
        for (name, a) in v {
            value_anchors.insert(
                name.clone(),
                anchor_of(a, &format!("{what_of}'s anchor of its value {name}"))?,
            );
        }
    }
    let patch = if matches!(kind, Kind::Patch | Kind::PatchSet | Kind::Redirect) {
        let bytes = |key: &str| -> Result<Vec<u8>, TableError> {
            bytes_of(str_of(t, key, &what_of)?, &format!("{what_of}'s {key}"))
        };
        let also_fixed = match t.get("also_fixed") {
            None => Vec::new(),
            Some(v) => v
                .as_array()
                .ok_or_else(|| TableError(format!("{what_of}'s also_fixed is not a list")))?
                .iter()
                .map(|b| {
                    b.as_str()
                        .ok_or_else(|| {
                            TableError(format!("{what_of}'s also_fixed holds a non-text"))
                        })
                        .and_then(|b| bytes_of(b, &format!("{what_of}'s also_fixed")))
                })
                .collect::<Result<_, _>>()?,
        };
        Some(PatchBytes {
            at: match t.get("at") {
                Some(at) => u32_of(at, &format!("{what_of}'s at"))?,
                None if kind == Kind::PatchSet => 0,
                None => return err(format!("{what_of} has no at")),
            },
            from: bytes("from")?,
            to: bytes("to")?,
            also_fixed,
        })
    } else {
        None
    };
    let e = Entry {
        patch,
        sites,
        shape: t
            .get("shape")
            .and_then(toml::Value::as_str)
            .map(str::to_owned),
        group: str_of(t, "group", &what_of)?.to_owned(),
        what: str_of(t, "what", &what_of)?.to_owned(),
        fields: numbers(t, "fields", &what_of)?,
        values: numbers(t, "values", &what_of)?,
        value_anchors,
        name,
        kind,
        address,
        steal,
        signature,
        convention,
        arguments,
        anchor,
    };
    check_entry(&e)?;
    Ok(e)
}

/// An anchor: an instruction's `address`, its `signature`, and the `operand` offset of the four
/// bytes it names.
fn anchor_of(a: &toml::Value, at: &str) -> Result<Anchor, TableError> {
    let a = a
        .as_table()
        .ok_or_else(|| TableError(format!("{at} is not a table")))?;
    Ok(Anchor {
        address: u32_of(
            a.get("address")
                .ok_or_else(|| TableError(format!("{at} has no address")))?,
            at,
        )?,
        operand: u32_of(
            a.get("operand")
                .ok_or_else(|| TableError(format!("{at} has no operand")))?,
            at,
        )?,
        signature: parse_pattern(str_of(a, "signature", at)?)?,
    })
}

fn check_entry(e: &Entry) -> Result<(), TableError> {
    let n = &e.name;
    if let Some(v) = e.value_anchors.keys().find(|v| !e.values.contains_key(*v)) {
        return err(format!("entry {n} anchors a value it has not, {v}"));
    }
    if !is_kebab(n) {
        return err(format!("{n:?} is not a kebab-case name"));
    }
    if e.what.trim().is_empty() || e.what.contains(['\n', '\r']) {
        return err(format!("entry {n}'s what is not one line"));
    }
    if e.what.contains("0x") || e.what.contains("0X") {
        return err(format!("entry {n}'s what holds a number"));
    }
    match e.kind {
        Kind::Detour => {
            if e.steal < 5 {
                return err(format!(
                    "entry {n} moves {} bytes, under a jump's 5",
                    e.steal
                ));
            }
            if e.signature.len() < e.steal {
                return err(format!(
                    "entry {n}'s signature is shorter than what it moves"
                ));
            }
            if e.signature[..e.steal].iter().any(Option::is_none) {
                return err(format!(
                    "entry {n} moves a byte its signature leaves open, which cannot move"
                ));
            }
        }
        Kind::Call => {
            if e.signature.is_empty() {
                return err(format!("entry {n} has no signature"));
            }
        }
        Kind::Read => {
            if e.anchor.is_none() {
                return err(format!("entry {n} is a read with no anchor"));
            }
        }
        Kind::Patch => check_patch(e)?,
        Kind::PatchSet => check_patch_set(e)?,
        Kind::Redirect => check_redirect(e)?,
    }
    if !matches!(e.kind, Kind::Read | Kind::PatchSet) && e.signature.iter().flatten().count() < 8 {
        return err(format!("entry {n}'s signature fixes fewer than 8 bytes"));
    }
    Ok(())
}

/// A patch's rules: one of the client fixes', its bytes all the same length and not the same as
/// the client's, inside its signature, which leaves them open (so the signature matches the site
/// whether it is patched or not).
fn check_patch(e: &Entry) -> Result<(), TableError> {
    let n = &e.name;
    let Some(p) = &e.patch else {
        return err(format!("entry {n} is a patch with no bytes"));
    };
    if !crate::fixes::known(&e.group) && !crate::fixes::TEST_PATCHES.contains(&e.group.as_str()) {
        return err(format!(
            "entry {n}'s group {} is not one of the client fixes",
            e.group
        ));
    }
    let len = p.from.len();
    if len == 0 || p.to.len() != len || p.also_fixed.iter().any(|b| b.len() != len) {
        return err(format!("entry {n}'s patch bytes are not all one length"));
    }
    if p.to == p.from {
        return err(format!("entry {n}'s patch changes nothing"));
    }
    let span = p.at as usize..p.at as usize + len;
    match e.signature.get(span) {
        Some(open) if open.iter().all(Option::is_none) => Ok(()),
        Some(_) => err(format!(
            "entry {n}'s signature fixes the bytes its patch changes"
        )),
        None => err(format!("entry {n}'s patch is outside its signature")),
    }
}

/// A patch set's rules: one of the client fixes', a shape the host knows, one byte changed to
/// another, and its places in order, none twice.
fn check_patch_set(e: &Entry) -> Result<(), TableError> {
    let n = &e.name;
    let Some(p) = &e.patch else {
        return err(format!("entry {n} is a patch set with no bytes"));
    };
    if !crate::fixes::known(&e.group) {
        return err(format!(
            "entry {n}'s group {} is not one of the client fixes",
            e.group
        ));
    }
    if !e.shape.as_deref().is_some_and(crate::fixes::known_shape) {
        return err(format!("entry {n}'s shape is not one the host knows"));
    }
    if p.from.len() != 1 || p.to.len() != 1 || p.from == p.to || !p.also_fixed.is_empty() {
        return err(format!(
            "entry {n} must change one byte to another, and nothing else"
        ));
    }
    if e.sites.is_empty() || !e.sites.windows(2).all(|w| w[0] < w[1]) {
        return err(format!("entry {n}'s sites are not in order, each once"));
    }
    Ok(())
}

/// A redirect's rules: one of the client fixes', the arguments its host function takes, and its
/// bytes a call's room: the arguments pushed as before (`to`), then a 5-byte call, in exactly the
/// bytes it replaces (`from`), which its signature holds as they are.
fn check_redirect(e: &Entry) -> Result<(), TableError> {
    let n = &e.name;
    let Some(p) = &e.patch else {
        return err(format!("entry {n} is a redirect with no bytes"));
    };
    if !crate::fixes::known(&e.group) {
        return err(format!(
            "entry {n}'s group {} is not one of the client fixes",
            e.group
        ));
    }
    if e.arguments.is_none() || e.convention.is_some() {
        return err(format!(
            "entry {n} gives its host function's arguments, and no convention"
        ));
    }
    if !p.also_fixed.is_empty() || p.to.len() + crate::detour::JUMP_LEN != p.from.len() {
        return err(format!(
            "entry {n}'s bytes are not its pushes and a call in the room of what it replaces"
        ));
    }
    let span = p.at as usize..p.at as usize + p.from.len();
    match e.signature.get(span) {
        Some(held) if held.iter().zip(&p.from).all(|(h, b)| *h == Some(*b)) => Ok(()),
        Some(_) => err(format!(
            "entry {n}'s signature does not hold the call it replaces"
        )),
        None => err(format!("entry {n}'s call is outside its signature")),
    }
}

/// Bytes written as `"FF 40 24"`.
fn bytes_of(text: &str, what: &str) -> Result<Vec<u8>, TableError> {
    parse_pattern(text)?
        .into_iter()
        .map(|b| b.ok_or_else(|| TableError(format!("{what} leaves a byte open"))))
        .collect()
}

impl Table {
    /// The table in `text`, held to its rules.
    ///
    /// # Errors
    /// The text does not read, or breaks a rule.
    pub fn parse(text: &str) -> Result<Self, TableError> {
        let doc: toml::Table = text.parse().map_err(|e| TableError(format!("{e}")))?;
        let c = doc
            .get("client")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| TableError("no [client]".to_owned()))?;
        let num = |k: &str| {
            u32_of(
                c.get(k)
                    .ok_or_else(|| TableError(format!("[client] has no {k}")))?,
                &format!("[client] {k}"),
            )
        };
        let client = ClientId {
            version: version(str_of(c, "version", "[client]")?)?,
            image_base: num("image_base")?,
            image_size: num("image_size")?,
            link_stamp: num("link_stamp")?,
        };
        let entries = doc
            .get("entry")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| TableError("no [[entry]]".to_owned()))?
            .iter()
            .map(|v| {
                v.as_table()
                    .ok_or_else(|| TableError("an [[entry]] is not a table".to_owned()))
                    .and_then(entry)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen = std::collections::BTreeSet::new();
        for e in &entries {
            if !seen.insert(e.name.as_str()) {
                return err(format!("{} is named twice", e.name));
            }
        }
        let table = Self { client, entries };
        table.check_used()?;
        Ok(table)
    }

    /// The table this host is built with.
    ///
    /// # Errors
    /// As [`Table::parse`].
    pub fn built_in() -> Result<Self, TableError> {
        Self::parse(TABLE)
    }

    /// Leave value `value` of entry `entry` out: one the client was not found to use as the table
    /// says.
    pub fn leave_out_value(&mut self, entry: &str, value: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.name == entry) {
            e.values.remove(value);
            e.value_anchors.remove(value);
        }
    }

    /// Entry `name`.
    #[must_use]
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    fn check_used(&self) -> Result<(), TableError> {
        for u in USED {
            let Some(e) = self.entry(u.name) else {
                return err(format!("the host uses {}, which it lacks", u.name));
            };
            if e.kind != u.kind || e.convention != u.convention || e.arguments != u.arguments {
                return err(format!(
                    "the host calls {} as {:?} {:?} with {:?} arguments; the table says {:?} {:?} with {:?}",
                    u.name, u.kind, u.convention, u.arguments, e.kind, e.convention, e.arguments
                ));
            }
        }
        Ok(())
    }
}
