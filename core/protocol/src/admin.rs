//! Family: admin, character progression, personal queries — `docs/networking/messages/12-admin-and-misc.md`
//! plus the **DDD** dat-patching set.
//!
//! **The DDD correction.** The community catalogue calls `0xF7EB DDD_EndDDDMessage` the
//! client-to-server end-of-patching message. It is not: the end message is **`0xF7EA` in both
//! directions** (the sender builds one with type `0xF7EA`, and the receive path dispatches a
//! received `0xF7EA` to the same handler), and `0xF7EB` is a
//! separate **received-only** "patching pending, wait" message the client turns into
//! `DDD_PatchtimePending`. ACE agrees.
//!
//! **The plugin-audit correction.** The catalogue gives the three `Admin_QueryPlugin*` messages
//! empty payloads. All three carry payloads, and `0x02B3` unpacks **five** strings — the fifth has
//! no name in the client. The handler is a folded stub so the strings are
//! dropped, but a rebuild must still consume them or the cursor is left in the wrong place.
//!
//! DDD messages are framed by an `Archive`, not by `PackObj`: the cache wraps
//! each blob in a transient archive in unpacking mode, which is **not word-aligned**, so nothing in
//! this half of the file aligns.

use crate::archive::{Reader, Writer};
use crate::error::MessageError;
use crate::opcodes::Opcode;
use crate::Message;
use dereth_primitives::ObjectId;

// ---------------------------------------------------------------------------------------------
// 1. Character progression
// ---------------------------------------------------------------------------------------------

/// The four `Train_*` game actions: two dwords each, 12 bytes with the sub-type.
macro_rules! train_action {
    ($(#[$m:meta])* $name:ident, $op:ident, $a:ident, $b:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct $name {
            pub $a: u32,
            pub $b: u32,
        }

        impl Message for $name {
            const OPCODE: Opcode = Opcode::$op;

            fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
                Ok(Self { $a: r.u32()?, $b: r.u32()? })
            }

            fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
                w.u32(self.$a);
                w.u32(self.$b);
                Ok(())
            }
        }
    };
}

train_action!(
    /// `0x0044 Train_TrainAttribute2nd`.
    TrainAttribute2nd,
    TRAIN_TRAIN_ATTRIBUTE2ND,
    vital_id,
    xp_spent
);
train_action!(
    /// `0x0045 Train_TrainAttribute`.
    TrainAttribute,
    TRAIN_TRAIN_ATTRIBUTE,
    attribute_id,
    xp_spent
);
train_action!(
    /// `0x0046 Train_TrainSkill`.
    TrainSkill,
    TRAIN_TRAIN_SKILL,
    skill_id,
    xp_spent
);
train_action!(
    /// `0x0047 Train_TrainSkillAdvancementClass`.
    TrainSkillAdvancementClass,
    TRAIN_TRAIN_SKILL_ADVANCEMENT_CLASS,
    skill_id,
    credits_spent
);

// ---------------------------------------------------------------------------------------------
// 2. Personal queries
// ---------------------------------------------------------------------------------------------

/// `0x01C2 Character_QueryAge` and `0x01C4 Character_QueryBirth` (C2S). Target 0 means self.
macro_rules! query_target {
    ($(#[$m:meta])* $name:ident, $op:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct $name { pub target: ObjectId }
        impl Message for $name {
            const OPCODE: Opcode = Opcode::$op;
            fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
                Ok(Self { target: ObjectId(r.u32()?) })
            }
            fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
                w.u32(self.target.0);
                Ok(())
            }
        }
    };
}

query_target!(
    /// `0x01C2 Character_QueryAge` (`/age`).
    CharacterQueryAge,
    CHARACTER_QUERY_AGE
);
query_target!(
    /// `0x01C4 Character_QueryBirth` (`/birth`). There is **no dedicated response**: the server
    /// answers with an ordinary `Communication_TextboxString`.
    CharacterQueryBirth,
    CHARACTER_QUERY_BIRTH
);

/// `0x01C3 Character_QueryAgeResponse` (S2C). An empty target name means "self".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharacterQueryAgeResponse {
    pub target_name: String,
    /// Formatted server-side in the `1mo 1d 1h 1m 1s` form.
    pub age: String,
}

impl Message for CharacterQueryAgeResponse {
    const OPCODE: Opcode = Opcode::CHARACTER_QUERY_AGE_RESPONSE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            target_name: r.pstring()?,
            age: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.pstring(&self.target_name)?;
        w.pstring(&self.age)
    }
}

empty_message!(
    /// `0x01E9 Character_RequestPing` (`/ping`) — measures the round trip in the *game-event* layer,
    /// not the transport's own echo.
    CharacterRequestPing,
    CHARACTER_REQUEST_PING
);
empty_message!(
    /// `0x01EA Character_ReturnPing`.
    CharacterReturnPing,
    CHARACTER_RETURN_PING
);

// ---------------------------------------------------------------------------------------------
// 3. Consent and permission lists
// ---------------------------------------------------------------------------------------------

empty_message!(
    /// `0x0216 Character_ClearPlayerConsentList` (`/consent clear`).
    CharacterClearPlayerConsentList,
    CHARACTER_CLEAR_PLAYER_CONSENT_LIST
);
empty_message!(
    /// `0x0217 Character_DisplayPlayerConsentList` (`/consent list`).
    CharacterDisplayPlayerConsentList,
    CHARACTER_DISPLAY_PLAYER_CONSENT_LIST
);
string_message!(
    /// `0x0218 Character_RemoveFromPlayerConsentList` (`/consent remove <name>`).
    CharacterRemoveFromPlayerConsentList,
    CHARACTER_REMOVE_FROM_PLAYER_CONSENT_LIST,
    name
);
string_message!(
    /// `0x0219 Character_AddPlayerPermission` (`/permit add <name>`).
    CharacterAddPlayerPermission,
    CHARACTER_ADD_PLAYER_PERMISSION,
    name
);
string_message!(
    /// `0x021A Character_RemovePlayerPermission` (`/permit remove <name>`).
    ///
    /// **`0x021A`, not `0x0220`.** The client writes `0x021A` and ACE's
    /// `GameActionType.RemovePlayerPermission` agrees; the catalogue's `0x0220` is a documentation
    /// error. See `docs/CORRECTIONS.md`.
    CharacterRemovePlayerPermission,
    CHARACTER_REMOVE_PLAYER_PERMISSION,
    name
);

/// `0x0140 Character_AbuseLogRequest` (C2S).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharacterAbuseLogRequest {
    /// The reported character.
    pub target: String,
    /// Always 1.
    pub status: u32,
    pub complaint: String,
}

impl Message for CharacterAbuseLogRequest {
    const OPCODE: Opcode = Opcode::CHARACTER_ABUSE_LOG_REQUEST;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            target: r.pstring()?,
            status: r.u32()?,
            complaint: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.pstring(&self.target)?;
        w.u32(self.status);
        w.pstring(&self.complaint)
    }
}

// ---------------------------------------------------------------------------------------------
// 5. The Decal plugin audit — all three carry payloads
// ---------------------------------------------------------------------------------------------

/// `0x02AE Admin_QueryPluginList` (S2C) — **carries a context dword**, which the catalogue omits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdminQueryPluginList {
    pub context: u32,
}

impl Message for AdminQueryPluginList {
    const OPCODE: Opcode = Opcode::ADMIN_QUERY_PLUGIN_LIST;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self { context: r.u32()? })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.context);
        Ok(())
    }
}

/// `0x02AF Admin_QueryPluginListResponse` (C2S) — the context echoed back with the plugin list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminQueryPluginListResponse {
    pub context: u32,
    pub plugin_list: String,
}

impl Message for AdminQueryPluginListResponse {
    const OPCODE: Opcode = Opcode::ADMIN_QUERY_PLUGIN_LIST_RESPONSE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            context: r.u32()?,
            plugin_list: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.context);
        w.pstring(&self.plugin_list)
    }
}

/// `0x02B1 Admin_QueryPlugin` (S2C) — **a context dword and a name**, which the catalogue omits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminQueryPlugin {
    pub context: u32,
    pub plugin_name: String,
}

impl Message for AdminQueryPlugin {
    const OPCODE: Opcode = Opcode::ADMIN_QUERY_PLUGIN;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            context: r.u32()?,
            plugin_name: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.context);
        w.pstring(&self.plugin_name)
    }
}

/// `0x02B2 Admin_QueryPluginResponse` (C2S) — the client's own answer about one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminQueryPluginResponseSend {
    pub context: u32,
    pub success: i32,
    pub name: String,
    pub author: String,
    pub email: String,
    pub webpage: String,
}

impl Message for AdminQueryPluginResponseSend {
    const OPCODE: Opcode = Opcode::ADMIN_QUERY_PLUGIN_RESPONSE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            context: r.u32()?,
            success: r.i32()?,
            name: r.pstring()?,
            author: r.pstring()?,
            email: r.pstring()?,
            webpage: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.context);
        w.i32(self.success);
        w.pstring(&self.name)?;
        w.pstring(&self.author)?;
        w.pstring(&self.email)?;
        w.pstring(&self.webpage)
    }
}

/// `0x02B3 Admin_QueryPluginResponse` (S2C) — **five strings**.
///
/// The handler unpacks five
/// consecutive strings; the catalogue says the payload is empty. The handler is an empty
/// stub so the strings are dropped, but the cursor must still be advanced past all five.
/// The fifth has no name in the client.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminQueryPluginResponseRecv {
    pub name: String,
    pub author: String,
    pub email: String,
    pub webpage: String,
    // the fifth string's meaning is unknown. It is
    // decoded and named `unknown5`; a capture from an admin session would settle it.
    pub unknown5: String,
}

impl Message for AdminQueryPluginResponseRecv {
    const OPCODE: Opcode = Opcode::ADMIN_QUERY_PLUGIN_RESPONSE_RECV;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            name: r.pstring()?,
            author: r.pstring()?,
            email: r.pstring()?,
            webpage: r.pstring()?,
            unknown5: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.pstring(&self.name)?;
        w.pstring(&self.author)?;
        w.pstring(&self.email)?;
        w.pstring(&self.webpage)?;
        w.pstring(&self.unknown5)
    }
}

// ---------------------------------------------------------------------------------------------
// 6-7. Admin data dumps and Environs
// ---------------------------------------------------------------------------------------------

/// The admin account-data and player-data rows — the same shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminRow {
    pub name: String,
    pub bookie_id: u32,
}

/// `0xF7CA Admin_ReceiveAccountData` and `0xF7CB Admin_ReceivePlayerData` (S2C).
///
/// The client parses these and does nothing: the target method is an empty `return 0`
/// stub, and the GM panel that consumed them was removed before this build.
macro_rules! admin_data_dump {
    ($(#[$m:meta])* $name:ident, $op:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Default)]
        pub struct $name {
            pub context: u32,
            pub rows: Vec<AdminRow>,
        }

        impl Message for $name {
            const OPCODE: Opcode = Opcode::$op;

            fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
                Ok(Self {
                    context: r.u32()?,
                    rows: r.packed_list(|r| {
                        Ok(AdminRow { name: r.pstring()?, bookie_id: r.u32()? })
                    })?,
                })
            }

            fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
                w.u32(self.context);
                w.packed_list(&self.rows, |w, row| {
                    w.pstring(&row.name)?;
                    w.u32(row.bookie_id);
                    Ok(())
                })
            }
        }
    };
}

admin_data_dump!(
    /// `0xF7CA Admin_ReceiveAccountData`.
    AdminReceiveAccountData,
    ADMIN_RECEIVE_ACCOUNT_DATA
);
admin_data_dump!(
    /// `0xF7CB Admin_ReceivePlayerData`.
    AdminReceivePlayerData,
    ADMIN_RECEIVE_PLAYER_DATA
);

empty_message!(
    /// `0xF7CC Admin_SendAdminGetServerVersion` (C2S, **Control queue**) — four bytes, no
    /// `OrderedActionHeader`. The response arrives as text.
    AdminSendAdminGetServerVersion,
    ADMIN_SEND_ADMIN_GET_SERVER_VERSION
);

/// `0xF7D9 Admin_SendAdminRestoreCharacter` (C2S, **Control queue**).
///
/// The client always passes two empty strings, so in practice the
/// body is `[guid][""][""]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminSendAdminRestoreCharacter {
    pub iid: ObjectId,
    pub restored_char_name: String,
    pub account_to_restore_to: String,
}

impl Message for AdminSendAdminRestoreCharacter {
    const OPCODE: Opcode = Opcode::ADMIN_SEND_ADMIN_RESTORE_CHARACTER;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            iid: ObjectId(r.u32()?),
            restored_char_name: r.pstring()?,
            account_to_restore_to: r.pstring()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.iid.0);
        w.pstring(&self.restored_char_name)?;
        w.pstring(&self.account_to_restore_to)
    }
}

/// `0xEA60 Admin_Environs` (S2C) — the GM "set the mood" message, one dword.
///
/// Values 0..=6 and 9999 set the landscape override; **101–124 (`0x65`–`0x7C`) play a one-shot UI
/// sound instead** and leave the landscape alone; anything else is ignored. The table is in
/// `docs/networking/messages/12-admin-and-misc.md` §4 and belongs to the renderer, not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdminEnvirons {
    pub environ_option: i32,
}

impl AdminEnvirons {
    /// Whether this value plays a sound rather than changing the landscape.
    #[must_use]
    pub fn is_sound_cue(option: i32) -> bool {
        (0x65..=0x7C).contains(&option)
    }
}

impl Message for AdminEnvirons {
    const OPCODE: Opcode = Opcode::ADMIN_ENVIRONS;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            environ_option: r.i32()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.i32(self.environ_option);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// DDD — the dat-patching set, on queue 5
// ---------------------------------------------------------------------------------------------

/// A mostly-consecutive integer set — `int32 iterations` then a run-length list of `int32`s read until
/// the accumulated count reaches it.
///
/// A positive value counts one iteration; a negative value `x` counts `|x| - 1`. Cross-checked
/// against ACE's `ReadCMostlyConsecutiveIntSet`, which is the only reader of this structure that
/// exists outside the client.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MostlyConsecutiveIntSet {
    pub iterations: i32,
    pub ints: Vec<i32>,
}

impl MostlyConsecutiveIntSet {
    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let iterations = r.i32()?;
        let mut ints = Vec::new();
        let mut counted = 0i32;
        while counted != iterations {
            let x = r.i32()?;
            counted = counted.wrapping_add(if x < 0 {
                x.wrapping_abs().wrapping_sub(1)
            } else {
                1
            });
            ints.push(x);
            if ints.len() * 4 > r.remaining() + ints.len() * 4 {
                break;
            }
            if r.remaining() == 0 && counted != iterations {
                return Err(MessageError::UnexpectedEof {
                    at: r.blob_offset(),
                    needed: 4,
                    available: 0,
                });
            }
        }
        Ok(Self { iterations, ints })
    }

    fn write(&self, w: &mut Writer) {
        w.i32(self.iterations);
        for v in &self.ints {
            w.i32(*v);
        }
    }
}

/// `PTaggedIterationList` — the **type dword first**, then the id dword, then the set.
///
/// Types: 0 portal, 1 cell and language, `HiFi` highres. Ids: 1 portal and highres, 2 cell,
/// 3 language. ACE's own switch on the *second* dword being 1/2/3 settles the order of the two
/// halves of the `u64`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaggedIterationList {
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    pub iterations: MostlyConsecutiveIntSet,
}

impl TaggedIterationList {
    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            dat_file_type: r.u32()?,
            dat_file_id: r.u32()?,
            iterations: MostlyConsecutiveIntSet::read(r)?,
        })
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.dat_file_type);
        w.u32(self.dat_file_id);
        self.iterations.write(w);
    }
}

/// `0xF7E5 DDD_InterrogationMessage` (S2C).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddInterrogation {
    pub servers_region: u32,
    pub name_rule_language: u32,
    /// Bit `0x4` asks the client to open `client_highres.dat`.
    pub product_id: u32,
    pub supported_languages: Vec<u32>,
}

impl DddInterrogation {
    /// Product-id bit `4` makes the client load the high-resolution dat on interrogation.
    pub const PRODUCT_HIGHRES: u32 = 0x4;
}

impl Message for DddInterrogation {
    const OPCODE: Opcode = Opcode::DDD_INTERROGATION_MESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            servers_region: r.u32()?,
            name_rule_language: r.u32()?,
            product_id: r.u32()?,
            supported_languages: r.packed_list(Reader::u32)?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.servers_region);
        w.u32(self.name_rule_language);
        w.u32(self.product_id);
        w.packed_list(&self.supported_languages, |w, v| {
            w.u32(*v);
            Ok(())
        })
    }
}

/// `0xF7E6 DDD_InterrogationResponseMessage` (C2S).
///
/// `iters_without_keys` is a second iteration list that is empty in every observed session;
/// ACE reads only the first and then skips the rest.
///
/// **The overlay extension** (this client's and Empyrean's alone). The retail client sends
/// `flags` as 0, and a server reads nothing after the first list. A client that keeps a world's
/// records in an overlay over its locked files sets [`Self::FLAG_OVERLAY`] and follows the flags
/// with the base files it holds ([`OverlayBase`]); a server that knows the extension answers it
/// with a [`DddOverlayManifest`] and the world's cell records in its patch, and any other server
/// reads the message as a retail one. A client that also sets [`Self::FLAG_RECORDS`] checks a base
/// the manifest names by its records itself, so a server may send it an overlay made over the same
/// records in another layout.
///
/// A client that keeps one overlay for each world it plays at an address answers with the
/// iteration lists of the world it played there last, and sets [`Self::FLAG_WORLD`] to say which
/// world that is ([`OverlayBase::world`], the last of the bases). A server that knows the flag and
/// is another world names itself ([`DddOverlayManifest`]) and asks again (`0xF7E5`), and the client
/// answers from that world's own overlay. The world rides among the bases so that a server that
/// reads the extension but not this flag reads the message as before.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddInterrogationResponse {
    pub client_language: u32,
    pub iters_with_keys: Vec<TaggedIterationList>,
    pub iters_without_keys: Vec<TaggedIterationList>,
    pub flags: u32,
    /// The base files the client holds, sent only with [`Self::FLAG_OVERLAY`]; with
    /// [`Self::FLAG_WORLD`], the world's entry last.
    pub overlay_bases: Vec<OverlayBase>,
}

impl DddInterrogationResponse {
    /// The client keeps the world's records in an overlay and takes the overlay manifest.
    pub const FLAG_OVERLAY: u32 = 0x0000_0001;
    /// The client takes a manifest that names each base by its records too
    /// ([`OverlayFileManifest::base_records`]), and checks its own files against them.
    pub const FLAG_RECORDS: u32 = 0x0000_0002;
    /// The iteration lists are those of one world's overlay, which [`OverlayBase::world`] names.
    pub const FLAG_WORLD: u32 = 0x0000_0004;
    /// The client can take the patch as a stream over TCP ([`DddBulkOffer`]); a server that
    /// knows no such stream patches it as before.
    pub const FLAG_BULK: u32 = 0x0000_0008;
    /// The client asks what the character's items make together ([`RecipeQuery`]); a server
    /// that answers such questions says so with [`ExtensionOffer`].
    pub const FLAG_RECIPES: u32 = 0x0000_0010;
    /// The client names a world's towns and landmarks on its maps by the world's own places
    /// document ([`WorldPlaces`]); a server whose world has one sends it.
    pub const FLAG_PLACES: u32 = 0x0000_0020;
    /// The client joins a world's manifest sent in parts ([`DddOverlayManifest::part`]); a
    /// server sends any other client its manifest in one message.
    pub const FLAG_MANIFEST_PARTS: u32 = 0x0000_0040;
    /// The client joins a record sent in parts ([`DddDataPart`]); a server sends any other client
    /// each record in one `0xF7E2`.
    pub const FLAG_RECORD_PARTS: u32 = 0x0000_0080;
    /// The client, playing over the server's WebSocket endpoint, can take the patch as a stream
    /// over a second connection to that endpoint ([`DddBulkOffer`], whose port it ignores); a
    /// server that serves no such stream patches it as before.
    pub const FLAG_BULK_WEB: u32 = 0x0000_0100;
    /// The client shows a patch coming in while whoever serves it is still receiving it
    /// ([`DddOverlayManifest::still_coming`]); any other client hears of it once it can be served.
    pub const FLAG_STILL_COMING: u32 = 0x0000_0200;
    /// The client takes the lists a world publishes, its portals and its places, over this
    /// connection ([`WorldListQuery`]); a server that publishes them says so with
    /// [`ExtensionOffer`].
    pub const FLAG_LISTS: u32 = 0x0000_0400;
    /// The client takes the world's manifest at the head of the patch stream
    /// ([`BULK_VERSION_MANIFEST`]); a server sends any other client its manifest over this
    /// connection. Set only with [`Self::FLAG_BULK`] or [`Self::FLAG_BULK_WEB`], and with
    /// [`Self::FLAG_MANIFEST_PARTS`].
    pub const FLAG_MANIFEST_STREAM: u32 = 0x0000_0800;

    /// The world the iteration lists are of, by [`OverlayBase::world`]'s hash, when the client
    /// names one.
    #[must_use]
    pub fn world(&self) -> Option<[u8; 32]> {
        if self.flags & Self::FLAG_OVERLAY == 0 || self.flags & Self::FLAG_WORLD == 0 {
            return None;
        }
        self.overlay_bases
            .iter()
            .rev()
            .find(|b| (b.dat_file_type, b.dat_file_id) == OverlayBase::WORLD)
            .map(|b| b.fingerprint)
    }
}

/// One base file a client holds, by the file's wire pair and its fingerprint (the SHA-256 of its
/// header and directory: its layout).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayBase {
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    pub fingerprint: [u8; 32],
}

impl OverlayBase {
    /// The wire pair of the entry that names a world rather than a file: `"Wrld"` read as a
    /// little-endian dword, and 0. No data file answers to it.
    pub const WORLD: (u32, u32) = (u32::from_le_bytes(*b"Wrld"), 0);

    /// The entry naming the world whose iteration lists the answer carries, by `hash`, the SHA-256
    /// of the world's name.
    #[must_use]
    pub fn world(hash: [u8; 32]) -> Self {
        Self {
            dat_file_type: Self::WORLD.0,
            dat_file_id: Self::WORLD.1,
            fingerprint: hash,
        }
    }
}

fn read_hash(r: &mut Reader<'_>) -> Result<[u8; 32], MessageError> {
    let mut h = [0u8; 32];
    h.copy_from_slice(r.bytes(32)?);
    Ok(h)
}

impl Message for DddInterrogationResponse {
    const OPCODE: Opcode = Opcode::DDD_INTERROGATION_RESPONSE_MESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let client_language = r.u32()?;
        let iters_with_keys = r.packed_list(TaggedIterationList::read)?;
        let iters_without_keys = r.packed_list(TaggedIterationList::read)?;
        let flags = r.u32()?;
        let overlay_bases = if flags & Self::FLAG_OVERLAY != 0 {
            r.packed_list(|r| {
                Ok(OverlayBase {
                    dat_file_type: r.u32()?,
                    dat_file_id: r.u32()?,
                    fingerprint: read_hash(r)?,
                })
            })?
        } else {
            Vec::new()
        };
        Ok(Self {
            client_language,
            iters_with_keys,
            iters_without_keys,
            flags,
            overlay_bases,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.client_language);
        w.packed_list(&self.iters_with_keys, |w, l| {
            l.write(w);
            Ok(())
        })?;
        w.packed_list(&self.iters_without_keys, |w, l| {
            l.write(w);
            Ok(())
        })?;
        w.u32(self.flags);
        if self.flags & Self::FLAG_OVERLAY != 0 {
            w.packed_list(&self.overlay_bases, |w, b| {
                w.u32(b.dat_file_type);
                w.u32(b.dat_file_id);
                w.bytes(&b.fingerprint);
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// One revision block of a [`DddBeginDdd`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PatchRevision {
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    pub iteration: u32,
    pub ids_to_download: Vec<u32>,
    pub ids_to_purge: Vec<u32>,
}

/// `0xF7E7 DDD_BeginDDDMessage` (S2C).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddBeginDdd {
    /// Total bytes of patch to expect. The client subtracts the records it already received during
    /// interrogation before reporting the figure to the UI.
    pub data_expected: u32,
    pub revisions: Vec<PatchRevision>,
}

impl Message for DddBeginDdd {
    const OPCODE: Opcode = Opcode::DDD_BEGIN_DDDMESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let data_expected = r.u32()?;
        let revisions = r.packed_list(|r| {
            Ok(PatchRevision {
                dat_file_type: r.u32()?,
                dat_file_id: r.u32()?,
                iteration: r.u32()?,
                ids_to_download: r.packed_list(Reader::u32)?,
                ids_to_purge: r.packed_list(Reader::u32)?,
            })
        })?;
        Ok(Self {
            data_expected,
            revisions,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.data_expected);
        w.packed_list(&self.revisions, |w, m| {
            w.u32(m.dat_file_type);
            w.u32(m.dat_file_id);
            w.u32(m.iteration);
            w.packed_list(&m.ids_to_download, |w, v| {
                w.u32(*v);
                Ok(())
            })?;
            w.packed_list(&m.ids_to_purge, |w, v| {
                w.u32(*v);
                Ok(())
            })
        })
    }
}

/// `0xF7E2 DDD_DataMessage` (S2C).
///
/// The client reads: the `u64` dat-file id (type dword then id dword), the `QualifiedDataID`
/// (`Type` then `ID`, 8-aligned), the iteration, the compressed flag, then a version dword, a size dword and the payload.
///
// the archive's object serialiser is the helper that
// serialises the compressed flag and its width was not identified; ACE writes a **one-byte** bool there
// and the archive is not word-aligned, so a byte is consistent with both. Everything downstream of
// this field shifts if it is really a dword. ACE's DDD patching is off by default, so no local test
// exercises it — a capture from a server with `DDD.EnableDATPatching` on would settle it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddData {
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    /// The qualified data id's type.
    pub resource_type: u32,
    /// The qualified data id's id.
    pub resource_id: u32,
    pub iteration: u32,
    /// One byte; see the note above.
    pub compressed: u8,
    pub version: u32,
    /// The declared size, which ACE writes as `payload.len() + 4`.
    pub data_size: u32,
    pub data: Vec<u8>,
}

impl Message for DddData {
    const OPCODE: Opcode = Opcode::DDD_DATA_MESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            dat_file_type: r.u32()?,
            dat_file_id: r.u32()?,
            resource_type: r.u32()?,
            resource_id: r.u32()?,
            iteration: r.u32()?,
            compressed: r.u8()?,
            version: r.u32()?,
            data_size: r.u32()?,
            data: r.rest().to_vec(),
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.dat_file_type);
        w.u32(self.dat_file_id);
        w.u32(self.resource_type);
        w.u32(self.resource_id);
        w.u32(self.iteration);
        w.u8(self.compressed);
        w.u32(self.version);
        w.u32(self.data_size);
        w.bytes(&self.data);
        Ok(())
    }
}

/// `0xF7F3 DDD_DataPartMessage` (S2C, queue 5): not a retail message. One part of a record whose
/// `0xF7E2` is too long to send whole, sent in parts only to a client that set
/// [`DddInterrogationResponse::FLAG_RECORD_PARTS`]. Each part names the record (the data file's
/// wire pair and the record's id), its index from 0 of `count`, and carries its share of the
/// record's `0xF7E2` body: the parts joined in index order are that body, which the client takes as
/// the [`DddData`] it is, once every part has come.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddDataPart {
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    pub resource_id: u32,
    pub index: u32,
    pub count: u32,
    /// This part's share of the record's `0xF7E2` body: the rest of the message.
    pub bytes: Vec<u8>,
}

impl Message for DddDataPart {
    const OPCODE: Opcode = Opcode::DDD_DATA_PART;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            dat_file_type: r.u32()?,
            dat_file_id: r.u32()?,
            resource_id: r.u32()?,
            index: r.u32()?,
            count: r.u32()?,
            bytes: r.rest().to_vec(),
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.dat_file_type);
        w.u32(self.dat_file_id);
        w.u32(self.resource_id);
        w.u32(self.index);
        w.u32(self.count);
        w.bytes(&self.bytes);
        Ok(())
    }
}

/// `0xF7E3 DDD_RequestDataMessage` (C2S) — one `QualifiedDataID`, 8 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DddRequestData {
    pub resource_type: u32,
    pub resource_id: u32,
}

impl Message for DddRequestData {
    const OPCODE: Opcode = Opcode::DDD_REQUEST_DATA_MESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            resource_type: r.u32()?,
            resource_id: r.u32()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.resource_type);
        w.u32(self.resource_id);
        Ok(())
    }
}

/// `0xF7E4 DDD_ErrorMessage` (S2C).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DddError {
    pub resource_type: u32,
    pub resource_id: u32,
    pub error: u32,
}

impl Message for DddError {
    const OPCODE: Opcode = Opcode::DDD_ERROR_MESSAGE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            resource_type: r.u32()?,
            resource_id: r.u32()?,
            error: r.u32()?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.resource_type);
        w.u32(self.resource_id);
        w.u32(self.error);
        Ok(())
    }
}

/// One record of a world's overlay, as a [`DddOverlayManifest`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayRecord {
    pub id: u32,
    /// The revision that brought it.
    pub iteration: u32,
    /// Its size once inflated.
    pub size: u32,
    /// The SHA-256 of its inflated bytes.
    pub sha256: [u8; 32],
}

/// One deletion of a world's overlay: `id` alone when `mask` is 0, else every id whose bits under
/// `mask` are `id`'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverlayTombstone {
    pub id: u32,
    pub mask: u32,
    /// The revision that deleted it.
    pub iteration: u32,
}

/// One file's part of a [`DddOverlayManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayFileManifest {
    /// The file's wire pair, as [`TaggedIterationList`] names it.
    pub dat_file_type: u32,
    pub dat_file_id: u32,
    /// The base file the overlay was made against: its name, fingerprint and iteration count.
    pub base_name: String,
    pub base_fingerprint: [u8; 32],
    /// The base file's records (the SHA-256 over each record's id, size and bytes), by which a file
    /// laid out otherwise is still the base. Sent only to a client that set
    /// [`DddInterrogationResponse::FLAG_RECORDS`], and only for an overlay that names them; it
    /// follows the flags dword, whose bit 1 says it is there.
    pub base_records: Option<[u8; 32]>,
    /// How many iterations the base carries. A relay to a server that sends only what is newer than
    /// the client says it holds names the iteration the client said here: past the base's own, with
    /// [`Self::exact_iterations`] and no [`Self::base_records`], [`Self::records`] is what is new
    /// since that iteration rather than all the overlay holds.
    pub base_iterations: u32,
    /// The overlay's iteration list is the world's whole list, reported as it is, rather than
    /// revisions over the base's (a world that numbers its iterations its own way).
    pub exact_iterations: bool,
    /// The overlay's revisions (with `exact_iterations`, the world's whole list).
    pub revisions: Vec<u32>,
    pub records: Vec<OverlayRecord>,
    pub tombstones: Vec<OverlayTombstone>,
}

/// A file's flag in a [`DddOverlayManifest`]: the overlay's iterations are the world's own list.
const MANIFEST_EXACT_ITERATIONS: u32 = 1;
/// A file's flag in a [`DddOverlayManifest`]: the base's records follow the flags.
const MANIFEST_BASE_RECORDS: u32 = 2;

/// `0xF7EC DDD_OverlayManifestMessage` (S2C), on queue 5: the overlay extension's own message,
/// outside the retail client's `0xF7E2..=0xF7EB` dispatch, sent only to a client that set
/// [`DddInterrogationResponse::FLAG_OVERLAY`], before its `0xF7E7`. It names the world, the base
/// each file's overlay was made against, and every record and deletion the overlay holds, so the
/// client can refuse an overlay made against another base and check every record it is sent. It
/// also goes ahead of a second `0xF7E5` to a client whose answer named another world
/// ([`DddInterrogationResponse::FLAG_WORLD`]); from a world that keeps no overlay it is then empty:
/// no name and no files. And a relay that collects a world's patch before it can name it says so
/// far ahead of the manifest itself ([`Self::still_coming`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddOverlayManifest {
    /// The world the overlay belongs to, as the world names itself.
    pub world_key: String,
    /// The bytes the patch will send, or, with no files, those a relay has still to receive.
    pub total_bytes: u32,
    pub files: Vec<OverlayFileManifest>,
    /// Which part this is of a manifest too long for one message, sent in parts only to a client
    /// that set [`DddInterrogationResponse::FLAG_MANIFEST_PARTS`]; `None` for a whole manifest.
    /// It follows the files, and a whole manifest ends without it.
    pub part: Option<ManifestPart>,
}

/// Where one part of a [`DddOverlayManifest`] sent in parts belongs: its index from 0, of
/// `count`. Each part names the world and carries some of the files' records and deletions; a file
/// whose records run on into a later part is named again there, and its revisions come once, in
/// the first part that names it. The client joins the parts, which may arrive in any order, once
/// it holds all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ManifestPart {
    pub index: u32,
    pub count: u32,
}

impl DddOverlayManifest {
    /// The bytes of a patch that a relay has still to receive before it can serve it, when that is
    /// what this says: it names the world and no file. The first says how large the patch is and
    /// each later one less; the manifest itself follows once nothing is left. Sent only to a client
    /// that set [`DddInterrogationResponse::FLAG_STILL_COMING`].
    #[must_use]
    pub fn still_coming(&self) -> Option<u32> {
        (!self.world_key.is_empty() && self.files.is_empty() && self.part.is_none())
            .then_some(self.total_bytes)
            .filter(|left| *left != 0)
    }
}

impl Message for DddOverlayManifest {
    const OPCODE: Opcode = Opcode::DDD_OVERLAY_MANIFEST;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let world_key = r.pstring()?;
        let total_bytes = r.u32()?;
        let files = r.packed_list(|r| {
            let dat_file_type = r.u32()?;
            let dat_file_id = r.u32()?;
            let base_name = r.pstring()?;
            let base_fingerprint = read_hash(r)?;
            let base_iterations = r.u32()?;
            let flags = r.u32()?;
            let base_records = if flags & MANIFEST_BASE_RECORDS != 0 {
                Some(read_hash(r)?)
            } else {
                None
            };
            Ok(OverlayFileManifest {
                dat_file_type,
                dat_file_id,
                base_name,
                base_fingerprint,
                base_records,
                base_iterations,
                exact_iterations: flags & MANIFEST_EXACT_ITERATIONS != 0,
                revisions: r.packed_list(Reader::u32)?,
                records: r.packed_list(|r| {
                    Ok(OverlayRecord {
                        id: r.u32()?,
                        iteration: r.u32()?,
                        size: r.u32()?,
                        sha256: read_hash(r)?,
                    })
                })?,
                tombstones: r.packed_list(|r| {
                    Ok(OverlayTombstone {
                        id: r.u32()?,
                        mask: r.u32()?,
                        iteration: r.u32()?,
                    })
                })?,
            })
        })?;
        // A part says which it is after the files; a whole manifest ends with them.
        let part = if r.remaining() >= 8 {
            Some(ManifestPart {
                index: r.u32()?,
                count: r.u32()?,
            })
        } else {
            None
        };
        Ok(Self {
            world_key,
            total_bytes,
            files,
            part,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.pstring(&self.world_key)?;
        w.u32(self.total_bytes);
        w.packed_list(&self.files, |w, f| {
            w.u32(f.dat_file_type);
            w.u32(f.dat_file_id);
            w.pstring(&f.base_name)?;
            w.bytes(&f.base_fingerprint);
            w.u32(f.base_iterations);
            let mut flags = 0;
            if f.exact_iterations {
                flags |= MANIFEST_EXACT_ITERATIONS;
            }
            if f.base_records.is_some() {
                flags |= MANIFEST_BASE_RECORDS;
            }
            w.u32(flags);
            if let Some(records) = &f.base_records {
                w.bytes(records);
            }
            w.packed_list(&f.revisions, |w, v| {
                w.u32(*v);
                Ok(())
            })?;
            w.packed_list(&f.records, |w, x| {
                w.u32(x.id);
                w.u32(x.iteration);
                w.u32(x.size);
                w.bytes(&x.sha256);
                Ok(())
            })?;
            w.packed_list(&f.tombstones, |w, t| {
                w.u32(t.id);
                w.u32(t.mask);
                w.u32(t.iteration);
                Ok(())
            })
        })?;
        if let Some(part) = self.part {
            w.u32(part.index);
            w.u32(part.count);
        }
        Ok(())
    }
}

/// `0xF7ED DDD_BulkOfferMessage` (S2C, queue 5): not a retail message. Sent after `0xF7E7` to a client that set
/// [`DddInterrogationResponse::FLAG_BULK`], in place of the patch's `0xF7E2`s: the client connects
/// to `port` over TCP at the server's address, sends [`BULK_MAGIC`], [`BULK_VERSION`] and
/// `token`, and reads the records as [`DddData`] bodies, each behind its length as a `u32`, until
/// a length of 0. A client that cannot take the stream answers [`DddBulkDecline`], and the
/// server sends what is still pending as `0xF7E2`s. A client that set
/// [`DddInterrogationResponse::FLAG_MANIFEST_STREAM`] may be offered a stream of
/// [`BULK_VERSION_MANIFEST`], which carries the world's manifest too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DddBulkOffer {
    /// The server's TCP port for the stream.
    pub port: u32,
    /// Single use: the stream it opens carries this session's patch and nothing else.
    pub token: [u8; 16],
    /// The records the stream will carry.
    pub records: u32,
    /// The bytes of their [`DddData::data`], as the stream sends them.
    pub bytes: u64,
    /// The stream's version, which the client's hello repeats. [`BULK_VERSION`] goes unsaid: the
    /// offer then ends before it.
    pub version: u32,
}

impl Default for DddBulkOffer {
    fn default() -> Self {
        Self {
            port: 0,
            token: [0; 16],
            records: 0,
            bytes: 0,
            version: BULK_VERSION,
        }
    }
}

/// What a client sends on [`DddBulkOffer`]'s stream before anything comes back.
pub const BULK_MAGIC: [u8; 4] = *b"DBLK";
/// The stream's version, after [`BULK_MAGIC`]: each frame is a record, a [`DddData`] body behind
/// its length.
pub const BULK_VERSION: u32 = 1;
/// The version of a stream that carries the world's manifest ahead of its records: each frame is
/// a whole message behind its length, its opcode and its body, [`DddOverlayManifest`] (whole or
/// in parts) or [`DddData`].
pub const BULK_VERSION_MANIFEST: u32 = 2;

/// What one frame of a patch stream carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkFrame {
    Record(Box<DddData>),
    Manifest(Box<DddOverlayManifest>),
}

impl BulkFrame {
    /// The frame `frame` (what follows its length) of a stream of `version`.
    ///
    /// # Errors
    /// The body does not read, or a [`BULK_VERSION_MANIFEST`] frame is of another message.
    pub fn read(version: u32, frame: &[u8]) -> Result<Self, MessageError> {
        if version == BULK_VERSION {
            return Ok(Self::Record(Box::new(crate::read_body(frame)?)));
        }
        let mut r = Reader::new(frame);
        let opcode = r.u32()?;
        let body = &frame[4..];
        if opcode == DddOverlayManifest::OPCODE.0 {
            Ok(Self::Manifest(Box::new(crate::read_body(body)?)))
        } else if opcode == DddData::OPCODE.0 {
            Ok(Self::Record(Box::new(crate::read_body(body)?)))
        } else {
            Err(MessageError::InvalidValue {
                field: "patch stream frame's opcode",
                value: u64::from(opcode),
            })
        }
    }
}

impl Message for DddBulkOffer {
    const OPCODE: Opcode = Opcode::DDD_BULK_OFFER;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let port = r.u32()?;
        let mut token = [0u8; 16];
        token.copy_from_slice(r.bytes(16)?);
        Ok(Self {
            port,
            token,
            records: r.u32()?,
            bytes: r.u64()?,
            version: if r.remaining() >= 4 {
                r.u32()?
            } else {
                BULK_VERSION
            },
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.port);
        w.bytes(&self.token);
        w.u32(self.records);
        w.u64(self.bytes);
        if self.version != BULK_VERSION {
            w.u32(self.version);
        }
        Ok(())
    }
}

/// `0xF7EE DDD_BulkDeclineMessage` (C2S, queue 5): not a retail message. A client that could not
/// finish [`DddBulkOffer`]'s stream names the records it still waits for, by
/// `(dat_file_type, dat_file_id, id)`, and the server sends those as `0xF7E2`s; a long list may
/// come as several messages. An empty list declines the whole offer: the client takes no stream,
/// and the server sends every record the offer held.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DddBulkDecline {
    pub pending: Vec<(u32, u32, u32)>,
    /// The client still lacks the manifest a stream of [`BULK_VERSION_MANIFEST`] was to bring,
    /// and the server sends it over this connection. Said only when it is so: the message
    /// otherwise ends with the list.
    pub manifest: bool,
}

impl DddBulkDecline {
    /// The records one message names at most; a client splits a longer list.
    pub const MOST: usize = 1024;
}

impl Message for DddBulkDecline {
    const OPCODE: Opcode = Opcode::DDD_BULK_DECLINE;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            pending: r.packed_list(|r| Ok((r.u32()?, r.u32()?, r.u32()?)))?,
            manifest: r.remaining() >= 4 && r.u32()? != 0,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.packed_list(&self.pending, |w, (t, f, id)| {
            w.u32(*t);
            w.u32(*f);
            w.u32(*id);
            Ok(())
        })?;
        if self.manifest {
            w.u32(1);
        }
        Ok(())
    }
}

/// `0xF7EF ExtensionOffer` (S2C, queue 5): not a retail message. What a server answers beyond the
/// patch, sent once after the interrogation to a client that set
/// [`DddInterrogationResponse::FLAG_RECIPES`], or [`DddInterrogationResponse::FLAG_LISTS`] of a
/// server that publishes its lists. Each bit answers its own flag: a client sends no
/// [`RecipeQuery`] to a server that has not offered [`Self::RECIPES`], and no [`WorldListQuery`]
/// to one that has not offered [`Self::LISTS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtensionOffer {
    pub flags: u32,
}

impl ExtensionOffer {
    /// The server answers [`RecipeQuery`].
    pub const RECIPES: u32 = 0x0000_0001;
    /// The server publishes its lists and answers [`WorldListQuery`].
    pub const LISTS: u32 = 0x0000_0002;
}

impl Message for ExtensionOffer {
    const OPCODE: Opcode = Opcode::EXTENSION_OFFER;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self { flags: r.u32()? })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.flags);
        Ok(())
    }
}

/// `0xF7F2 WorldPlaces` (S2C, queue 5): not a retail message. The world's own places document,
/// the text its overlay folder holds beside the data files, whose towns and landmarks the maps
/// name in place of the game's map's notes. Sent once after the interrogation, by a world that
/// has such a document, to a client that set [`DddInterrogationResponse::FLAG_PLACES`]: a client
/// the server patches has the world's data files but not that document.
///
/// The document is a dword byte count, then that many bytes of UTF-8, padded to four bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldPlaces {
    pub document: String,
}

impl Message for WorldPlaces {
    const OPCODE: Opcode = Opcode::WORLD_PLACES;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        let len = r.u32()? as usize;
        if len > r.remaining() {
            return Err(MessageError::LengthOverrun {
                field: "places document",
                len,
                available: r.remaining(),
            });
        }
        let document =
            String::from_utf8(r.bytes(len)?.to_vec()).map_err(|e| MessageError::InvalidValue {
                field: "places document",
                value: e.utf8_error().valid_up_to() as u64,
            })?;
        r.align4()?;
        Ok(Self { document })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        let len = u32::try_from(self.document.len()).map_err(|_| MessageError::Unencodable {
            field: "places document",
            reason: "document longer than 4 GiB",
        })?;
        w.u32(len);
        w.bytes(self.document.as_bytes());
        w.align4();
        Ok(())
    }
}

/// One of the lists a world publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(u32)]
pub enum WorldList {
    /// Where each placed portal stands and leads.
    #[default]
    Portals = 1,
    /// Its lifestones, vendors, people, towns and landmarks.
    Places = 2,
}

impl WorldList {
    /// Both, in the order a client asks for them.
    pub const ALL: [Self; 2] = [Self::Portals, Self::Places];

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        match r.u32()? {
            1 => Ok(Self::Portals),
            2 => Ok(Self::Places),
            v => Err(MessageError::InvalidValue {
                field: "world list",
                value: u64::from(v),
            }),
        }
    }
}

/// `0xF7F4 WorldListQuery` (C2S, queue 5): not a retail message. Asks a server that offered
/// [`ExtensionOffer::LISTS`] for one part of one of its lists. The client asks for a part at a
/// time, the next once the last has come, so a list is never more than one part ahead of the
/// game's own messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldListQuery {
    pub list: WorldList,
    /// The part, from 0.
    pub index: u32,
    /// The SHA-256 of the list's text: for part 0, of the copy the client kept (zeros for none),
    /// which the server need not send again; for a later part, of the list the parts are of.
    pub sha256: [u8; 32],
}

impl Message for WorldListQuery {
    const OPCODE: Opcode = Opcode::WORLD_LIST_QUERY;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            list: WorldList::read(r)?,
            index: r.u32()?,
            sha256: read_hash(r)?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.list as u32);
        w.u32(self.index);
        w.bytes(&self.sha256);
        Ok(())
    }
}

/// How a [`WorldListAnswer`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum WorldListStatus {
    /// It carries the part asked for.
    #[default]
    Part = 0,
    /// The copy the client kept is the list.
    Unchanged = 1,
    /// The server has not made its lists yet: ask again in a while.
    NotYet = 2,
    /// Asked for too much too fast: ask again in a while.
    TooSoon = 3,
    /// There is no such part of that list, which may have changed since its first part: start
    /// again from part 0.
    Changed = 4,
}

/// `0xF7F5 WorldListAnswer` (S2C, queue 5): not a retail message. The answer to a
/// [`WorldListQuery`]. The list is a text in the form the client's own stores are in, packed as a
/// zlib stream and cut into `count` parts: joined in order they are the stream, whose text has
/// `size` bytes and the hash `sha256`. Every answer but a [`WorldListStatus::Part`] carries zeros
/// and no bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldListAnswer {
    pub list: WorldList,
    pub index: u32,
    pub status: WorldListStatus,
    pub count: u32,
    pub size: u32,
    pub sha256: [u8; 32],
    /// This part's share of the stream: the rest of the message.
    pub bytes: Vec<u8>,
}

impl WorldListAnswer {
    /// The answer `status` to `query`, with no part.
    #[must_use]
    pub fn without_part(query: &WorldListQuery, status: WorldListStatus) -> Self {
        Self {
            list: query.list,
            index: query.index,
            status,
            count: 0,
            size: 0,
            sha256: [0; 32],
            bytes: Vec::new(),
        }
    }
}

impl Message for WorldListAnswer {
    const OPCODE: Opcode = Opcode::WORLD_LIST_ANSWER;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            list: WorldList::read(r)?,
            index: r.u32()?,
            status: match r.u32()? {
                0 => WorldListStatus::Part,
                1 => WorldListStatus::Unchanged,
                2 => WorldListStatus::NotYet,
                3 => WorldListStatus::TooSoon,
                4 => WorldListStatus::Changed,
                v => {
                    return Err(MessageError::InvalidValue {
                        field: "world list status",
                        value: u64::from(v),
                    })
                }
            },
            count: r.u32()?,
            size: r.u32()?,
            sha256: read_hash(r)?,
            bytes: r.rest().to_vec(),
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.list as u32);
        w.u32(self.index);
        w.u32(self.status as u32);
        w.u32(self.count);
        w.u32(self.size);
        w.bytes(&self.sha256);
        w.bytes(&self.bytes);
        Ok(())
    }
}

/// `0xF7F0 RecipeQuery` (C2S, queue 5): not a retail message. What `items` (objects the character
/// holds, at most [`Self::MOST`]) make used on one another; the server answers with a
/// [`RecipeAnswer`] of the same `request`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecipeQuery {
    pub request: u32,
    pub items: Vec<u32>,
}

impl RecipeQuery {
    /// The items one query names at most.
    pub const MOST: usize = 64;
}

impl Message for RecipeQuery {
    const OPCODE: Opcode = Opcode::RECIPE_QUERY;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            request: r.u32()?,
            items: r.packed_list(|r| r.u32())?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.request);
        w.packed_list(&self.items, |w, id| {
            w.u32(*id);
            Ok(())
        })
    }
}

/// How a [`RecipeAnswer`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum RecipeAnswerStatus {
    /// The matches are every recipe among the items the character holds.
    #[default]
    Answered = 0,
    /// Asked again too soon: nothing was looked up.
    TooSoon = 1,
    /// Some of the items are not the character's: nothing was looked up.
    NotHeld = 2,
}

impl RecipeAnswerStatus {
    fn from_raw(v: u32) -> Self {
        match v {
            1 => Self::TooSoon,
            2 => Self::NotHeld,
            _ => Self::Answered,
        }
    }
}

/// One recipe a [`RecipeAnswer`] names: `source` used on `target` (both of the query's items).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecipeMatch {
    pub source: u32,
    pub target: u32,
    pub recipe: u32,
    /// The skill the recipe checks (0: none), and its difficulty.
    pub skill: u32,
    pub difficulty: u32,
    /// The character's chance of success now, 0 to 1.
    pub chance: f32,
    /// What success makes: its kind, its name and how many.
    pub makes_wcid: u32,
    pub makes_name: String,
    pub makes_count: u32,
    /// What a failure destroys: [`Self::FAIL_SOURCE`], [`Self::FAIL_TARGET`].
    pub fails: u32,
}

impl RecipeMatch {
    /// A failure destroys the source.
    pub const FAIL_SOURCE: u32 = 0x1;
    /// A failure destroys the target.
    pub const FAIL_TARGET: u32 = 0x2;
}

/// `0xF7F1 RecipeAnswer` (S2C, queue 5): not a retail message. The answer to the [`RecipeQuery`]
/// of the same `request`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecipeAnswer {
    pub request: u32,
    pub status: RecipeAnswerStatus,
    pub matches: Vec<RecipeMatch>,
}

impl Message for RecipeAnswer {
    const OPCODE: Opcode = Opcode::RECIPE_ANSWER;

    fn read(r: &mut Reader<'_>) -> Result<Self, MessageError> {
        Ok(Self {
            request: r.u32()?,
            status: RecipeAnswerStatus::from_raw(r.u32()?),
            matches: r.packed_list(|r| {
                Ok(RecipeMatch {
                    source: r.u32()?,
                    target: r.u32()?,
                    recipe: r.u32()?,
                    skill: r.u32()?,
                    difficulty: r.u32()?,
                    chance: r.f32()?,
                    makes_wcid: r.u32()?,
                    makes_name: r.pstring()?,
                    makes_count: r.u32()?,
                    fails: r.u32()?,
                })
            })?,
        })
    }

    fn write(&self, w: &mut Writer) -> Result<(), MessageError> {
        w.u32(self.request);
        w.u32(self.status as u32);
        w.packed_list(&self.matches, |w, m| {
            w.u32(m.source);
            w.u32(m.target);
            w.u32(m.recipe);
            w.u32(m.skill);
            w.u32(m.difficulty);
            w.f32(m.chance);
            w.u32(m.makes_wcid);
            w.pstring(&m.makes_name)?;
            w.u32(m.makes_count);
            w.u32(m.fails);
            Ok(())
        })
    }
}

empty_message!(
    /// `0xF7EA DDD_OnEndDDD` — **the end-of-patching message, in both directions**.
    ///
    /// The client both receives it through the end-DDD handler and sends it back with
    /// type `0xF7EA`.
    DddEndDdd,
    DDD_ON_END_DDD
);

empty_message!(
    /// `0xF7EB DDD_EndDDDMessage` — **received only**, and it does *not* mean "end".
    ///
    /// The client turns it into a `DDD_PatchtimePending` DDD event: "patching pending, wait".
    /// It has no sender. The community catalogue's name for this opcode is the source of the whole
    /// confusion; see the module docs.
    DddPatchtimePending,
    DDD_END_DDDMESSAGE
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{round_trip, write_body};

    /// A manifest that names a world, no file and a number of bytes says a relay is still receiving
    /// the patch, and reads back so. The empty one of a world that keeps no overlay, the one that
    /// only names a world, one with a file and a part of one say nothing of the kind.
    #[test]
    fn a_manifest_of_no_files_says_how_much_of_a_patch_is_still_coming() {
        let named = DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 700,
            files: Vec::new(),
            part: None,
        };
        let back: DddOverlayManifest = round_trip(&write_body(&named).unwrap());
        assert_eq!(back.still_coming(), Some(700));
        for other in [
            DddOverlayManifest::default(),
            DddOverlayManifest {
                total_bytes: 0,
                ..named.clone()
            },
            DddOverlayManifest {
                files: vec![OverlayFileManifest::default()],
                ..named.clone()
            },
            DddOverlayManifest {
                part: Some(ManifestPart { index: 0, count: 2 }),
                ..named
            },
        ] {
            assert_eq!(other.still_coming(), None, "{other:?}");
        }
    }

    /// A row in
    /// `docs/CORRECTIONS.md`: all three `Admin_QueryPlugin*` messages
    /// carry payloads, and `0x02B3` unpacks five strings.
    #[test]
    fn the_query_plugin_messages_carry_payloads() {
        assert!(!write_body(&AdminQueryPluginList { context: 7 })
            .unwrap()
            .is_empty());
        assert!(!write_body(&AdminQueryPlugin {
            context: 7,
            plugin_name: "Decal".into()
        })
        .unwrap()
        .is_empty());

        let five = AdminQueryPluginResponseRecv {
            name: "Decal".into(),
            author: "A".into(),
            email: "a@example.com".into(),
            webpage: "http://example.com".into(),
            unknown5: "?".into(),
        };
        let bytes = write_body(&five).unwrap();
        let back: AdminQueryPluginResponseRecv = round_trip(&bytes);
        assert_eq!(back.unknown5, "?");

        // Reading only four strings would leave the fifth on the wire, which `expect_exhausted`
        // rejects — that is why the cursor must be advanced past all five.
        let mut r = Reader::body(&bytes);
        for _ in 0..4 {
            r.pstring().unwrap();
        }
        assert!(r.expect_exhausted().is_err());
    }

    /// The world an answer's iteration lists are of rides as the last of its bases, so a reader
    /// that knows the overlay extension and not the world reads the same message.
    #[test]
    fn the_world_an_answer_names_rides_among_its_bases() {
        let file = OverlayBase {
            dat_file_type: 0,
            dat_file_id: 1,
            fingerprint: [1; 32],
        };
        let mut answer = DddInterrogationResponse {
            client_language: 1,
            flags: DddInterrogationResponse::FLAG_OVERLAY | DddInterrogationResponse::FLAG_WORLD,
            overlay_bases: vec![file.clone(), OverlayBase::world([7; 32])],
            ..DddInterrogationResponse::default()
        };
        let back: DddInterrogationResponse = round_trip(&write_body(&answer).unwrap());
        assert_eq!(back, answer);
        assert_eq!(back.world(), Some([7; 32]));
        assert_eq!(
            back.overlay_bases[0], file,
            "the files come first, as before"
        );
        // Without the flag the entry is no world, and without the extension there is none.
        answer.flags = DddInterrogationResponse::FLAG_OVERLAY;
        assert_eq!(answer.world(), None);
        answer.flags = DddInterrogationResponse::FLAG_WORLD;
        assert_eq!(answer.world(), None);
    }

    /// The ddd end message is f7ea both ways.
    #[test]
    fn the_ddd_end_message_is_f7ea_both_ways() {
        assert_eq!(DddEndDdd::OPCODE.0, 0xF7EA);
        assert_eq!(DddPatchtimePending::OPCODE.0, 0xF7EB);
        assert!(write_body(&DddEndDdd).unwrap().is_empty());
        assert!(write_body(&DddPatchtimePending).unwrap().is_empty());
        // Both live on the database queue.
        for op in [DddEndDdd::OPCODE, DddPatchtimePending::OPCODE] {
            assert_eq!(
                op.info().unwrap().recv_queue,
                Some(dereth_primitives::NetQueue::ClientCache)
            );
        }
    }

    /// Oracle: ACE's `ReadCMostlyConsecutiveIntSet`, the only reader of this structure outside the
    /// client, cross-checked against the server-interrogation handler's iteration-list load.
    #[test]
    fn the_iteration_set_is_run_length_encoded() {
        // Three single iterations.
        let s = MostlyConsecutiveIntSet {
            iterations: 3,
            ints: vec![1, 2, 3],
        };
        let mut w = Writer::body();
        s.write(&mut w);
        let bytes = w.into_inner();
        let mut r = Reader::body(&bytes);
        assert_eq!(MostlyConsecutiveIntSet::read(&mut r).unwrap(), s);
        r.expect_exhausted().unwrap();

        // A negative value is a run: -5 accounts for four iterations, then one more single.
        let s = MostlyConsecutiveIntSet {
            iterations: 5,
            ints: vec![-5, 9],
        };
        let mut w = Writer::body();
        s.write(&mut w);
        let bytes = w.into_inner();
        let mut r = Reader::body(&bytes);
        assert_eq!(MostlyConsecutiveIntSet::read(&mut r).unwrap(), s);
        r.expect_exhausted().unwrap();
    }

    /// The type dword comes **first**. Oracle: ACE's `ReadPTaggedIterationList` and
    /// `GameMessageDDDDataMessage`, whose own switch on the second dword being 1/2/3 settles which
    /// half is which. An earlier reading had it the other way round.
    #[test]
    fn the_tagged_iteration_list_puts_the_type_first() {
        let l = TaggedIterationList {
            dat_file_type: 0,
            dat_file_id: 1, // portal
            iterations: MostlyConsecutiveIntSet {
                iterations: 0,
                ints: vec![],
            },
        };
        let mut w = Writer::body();
        l.write(&mut w);
        let bytes = w.into_inner();
        assert_eq!(
            u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            0,
            "type"
        );
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1, "id");
        let mut r = Reader::body(&bytes);
        assert_eq!(TaggedIterationList::read(&mut r).unwrap(), l);
        r.expect_exhausted().unwrap();
    }

    /// The interrogation exchange, which is the whole of DDD against ACE.
    #[test]
    fn the_interrogation_exchange_round_trips() {
        let ask = DddInterrogation {
            servers_region: 1,
            name_rule_language: 1,
            product_id: 1,
            supported_languages: vec![0, 1],
        };
        let bytes = write_body(&ask).unwrap();
        assert_eq!(bytes.len(), 24, "ACE budgets 28 bytes including the opcode");
        let _: DddInterrogation = round_trip(&bytes);

        let answer = DddInterrogationResponse {
            client_language: 1,
            iters_with_keys: vec![TaggedIterationList {
                dat_file_type: 0,
                dat_file_id: 1,
                iterations: MostlyConsecutiveIntSet {
                    iterations: 0,
                    ints: vec![],
                },
            }],
            iters_without_keys: vec![],
            flags: 0,
            overlay_bases: vec![],
        };
        let retail = write_body(&answer).unwrap();
        let _: DddInterrogationResponse = round_trip(&retail);

        // The overlay extension: the flag, then the bases the client holds after it. A retail
        // reader (ACE's, which reads the first list and nothing after it) sees the same leading
        // bytes.
        let extended = DddInterrogationResponse {
            flags: DddInterrogationResponse::FLAG_OVERLAY,
            overlay_bases: vec![OverlayBase {
                dat_file_type: 0,
                dat_file_id: 1,
                fingerprint: [9; 32],
            }],
            ..answer
        };
        let bytes = write_body(&extended).unwrap();
        assert_eq!(bytes[..retail.len() - 4], retail[..retail.len() - 4]);
        let back: DddInterrogationResponse = round_trip(&bytes);
        assert_eq!(back, extended);
        // A client that checks bases by their records says so in the same flags.
        let records = DddInterrogationResponse {
            flags: DddInterrogationResponse::FLAG_OVERLAY | DddInterrogationResponse::FLAG_RECORDS,
            ..extended
        };
        let back: DddInterrogationResponse = round_trip(&write_body(&records).unwrap());
        assert_eq!(back, records);
    }

    /// Behaviour: none (the world lists' question and answer's own round trips)
    #[test]
    fn a_world_lists_question_and_answer_round_trip() {
        let query = WorldListQuery {
            list: WorldList::Places,
            index: 3,
            sha256: [7; 32],
        };
        let bytes = write_body(&query).unwrap();
        assert_eq!(bytes.len(), 40);
        assert_eq!(round_trip::<WorldListQuery>(&bytes), query);
        assert_eq!(WorldListQuery::OPCODE.0, 0xF7F4);
        let part = WorldListAnswer {
            list: WorldList::Places,
            index: 3,
            status: WorldListStatus::Part,
            count: 9,
            size: 70_000,
            sha256: [7; 32],
            bytes: vec![1, 2, 3],
        };
        let bytes = write_body(&part).unwrap();
        assert_eq!(bytes.len(), 55, "the part's bytes end the message");
        assert_eq!(round_trip::<WorldListAnswer>(&bytes), part);
        assert_eq!(WorldListAnswer::OPCODE.0, 0xF7F5);
        for status in [
            WorldListStatus::Unchanged,
            WorldListStatus::NotYet,
            WorldListStatus::TooSoon,
            WorldListStatus::Changed,
        ] {
            let m = WorldListAnswer::without_part(&query, status);
            assert_eq!(round_trip::<WorldListAnswer>(&write_body(&m).unwrap()), m);
        }
        // A list or a status there is none of does not read.
        assert!(crate::read_body::<WorldListQuery>(&[0; 40]).is_err());
        let mut bad = write_body(&part).unwrap();
        bad[8] = 5;
        assert!(crate::read_body::<WorldListAnswer>(&bad).is_err());
    }

    /// Behaviour: none (the overlay manifest's own round trip)
    #[test]
    fn the_overlay_manifest_round_trips() {
        let m = DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 1234,
            files: vec![OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 2,
                base_name: "client_cell_1.dat".into(),
                base_fingerprint: [3; 32],
                base_records: None,
                base_iterations: 982,
                exact_iterations: false,
                revisions: vec![983],
                records: vec![OverlayRecord {
                    id: 0xA9B4_0100,
                    iteration: 983,
                    size: 40,
                    sha256: [4; 32],
                }],
                tombstones: vec![OverlayTombstone {
                    id: 0xA9B4_0101,
                    mask: 0,
                    iteration: 983,
                }],
            }],
            part: None,
        };
        let plain = write_body(&m).unwrap();
        let back: DddOverlayManifest = round_trip(&plain);
        assert_eq!(back, m);
        assert_eq!(DddOverlayManifest::OPCODE.0, 0xF7EC);
        // A base named by its records too: 32 more bytes after the flags, bit 1 of which says so.
        let mut named = m.clone();
        named.files[0].base_records = Some([5; 32]);
        let bytes = write_body(&named).unwrap();
        assert_eq!(bytes.len(), plain.len() + 32);
        let back: DddOverlayManifest = round_trip(&bytes);
        assert_eq!(back, named);
        // A part of a manifest sent in parts: its index and count after the files, 8 bytes that a
        // whole manifest goes without.
        let mut part = m.clone();
        part.part = Some(ManifestPart { index: 2, count: 5 });
        let bytes = write_body(&part).unwrap();
        assert_eq!(bytes.len(), plain.len() + 8);
        assert_eq!(bytes[..plain.len()], plain[..]);
        assert_eq!(&bytes[plain.len()..], &[2, 0, 0, 0, 5, 0, 0, 0]);
        let back: DddOverlayManifest = round_trip(&bytes);
        assert_eq!(back, part);
    }

    /// Behaviour: none (how a patch stream's frames are told apart)
    /// A stream of version 1 is records alone, without their opcode; in one that carries the
    /// manifest each frame's opcode says what it is, and one of another message does not read.
    #[test]
    fn a_patch_streams_frames_say_what_they_carry() {
        let record = DddData {
            dat_file_type: 1,
            dat_file_id: 2,
            resource_id: 0xA9B4_0100,
            data: vec![1, 2, 3, 4],
            data_size: 8,
            ..DddData::default()
        };
        let manifest = DddOverlayManifest {
            world_key: "a world".to_owned(),
            part: Some(ManifestPart { index: 1, count: 3 }),
            ..DddOverlayManifest::default()
        };
        let of = |m: &[u8]| BulkFrame::read(BULK_VERSION_MANIFEST, m);
        assert_eq!(
            BulkFrame::read(BULK_VERSION, &write_body(&record).unwrap()),
            Ok(BulkFrame::Record(Box::new(record.clone())))
        );
        assert_eq!(
            of(&crate::write_blob(&record).unwrap()),
            Ok(BulkFrame::Record(Box::new(record)))
        );
        assert_eq!(
            of(&crate::write_blob(&manifest).unwrap()),
            Ok(BulkFrame::Manifest(Box::new(manifest)))
        );
        assert!(of(&crate::write_blob(&DddBulkOffer::default()).unwrap()).is_err());
        assert!(of(&[1, 2]).is_err());
    }

    /// Behaviour: none (the bulk offer and decline's own round trips)
    #[test]
    fn the_bulk_offer_and_decline_round_trip() {
        let offer = DddBulkOffer {
            port: 9000,
            token: [7; 16],
            records: 7261,
            bytes: 0x1_2345_6789,
            version: BULK_VERSION,
        };
        let bytes = write_body(&offer).unwrap();
        assert_eq!(bytes.len(), 4 + 16 + 4 + 8, "version 1 goes unsaid");
        assert_eq!(round_trip::<DddBulkOffer>(&bytes), offer);
        let later = DddBulkOffer {
            version: BULK_VERSION_MANIFEST,
            ..offer
        };
        let bytes = write_body(&later).unwrap();
        assert_eq!(bytes.len(), 4 + 16 + 4 + 8 + 4);
        assert_eq!(round_trip::<DddBulkOffer>(&bytes), later);
        assert_eq!(DddBulkOffer::OPCODE.0, 0xF7ED);
        let decline = DddBulkDecline {
            pending: vec![(0, 1, 0x0600_1234), (1, 2, 0xA9B4_0100)],
            manifest: false,
        };
        let bytes = write_body(&decline).unwrap();
        assert_eq!(round_trip::<DddBulkDecline>(&bytes), decline);
        let lacking = DddBulkDecline {
            manifest: true,
            ..decline
        };
        let more = write_body(&lacking).unwrap();
        assert_eq!(more.len(), bytes.len() + 4, "said only when it is lacking");
        assert_eq!(round_trip::<DddBulkDecline>(&more), lacking);
        assert_eq!(DddBulkDecline::OPCODE.0, 0xF7EE);
    }

    /// The recipe extension's three messages read back as written, at their own opcodes, which no
    /// retail message uses.
    #[test]
    fn the_recipe_extensions_messages_round_trip() {
        let offer = ExtensionOffer {
            flags: ExtensionOffer::RECIPES,
        };
        assert_eq!(
            round_trip::<ExtensionOffer>(&write_body(&offer).unwrap()),
            offer
        );
        let query = RecipeQuery {
            request: 7,
            items: vec![0x8000_0001, 0x8000_0002],
        };
        assert_eq!(
            round_trip::<RecipeQuery>(&write_body(&query).unwrap()),
            query
        );
        let answer = RecipeAnswer {
            request: 7,
            status: RecipeAnswerStatus::Answered,
            matches: vec![RecipeMatch {
                source: 0x8000_0001,
                target: 0x8000_0002,
                recipe: 3,
                skill: 37,
                difficulty: 150,
                chance: 0.75,
                makes_wcid: 300,
                makes_name: "Deadly Arrow".into(),
                makes_count: 100,
                fails: RecipeMatch::FAIL_SOURCE | RecipeMatch::FAIL_TARGET,
            }],
        };
        assert_eq!(
            round_trip::<RecipeAnswer>(&write_body(&answer).unwrap()),
            answer
        );
        let refused = RecipeAnswer {
            request: 8,
            status: RecipeAnswerStatus::TooSoon,
            matches: Vec::new(),
        };
        assert_eq!(
            round_trip::<RecipeAnswer>(&write_body(&refused).unwrap()),
            refused
        );
        assert_eq!(
            (
                ExtensionOffer::OPCODE.0,
                RecipeQuery::OPCODE.0,
                RecipeAnswer::OPCODE.0
            ),
            (0xF7EF, 0xF7F0, 0xF7F1)
        );
        for op in [0xF7EF, 0xF7F0, 0xF7F1] {
            assert!(Opcode(op).info().is_none(), "{op:#x} is no retail message");
        }
    }

    /// The world's places document reads back as written, whatever its letters, at an opcode no
    /// retail message uses; a count past the message's end, or bytes that are not UTF-8, do not
    /// read.
    ///
    /// Behaviour: none (the world places message's own round trip)
    #[test]
    fn the_world_places_document_round_trips() {
        for document in [
            "",
            "dereth-places-store\t1\nworld\tNew Dereth\n",
            "Kehan \u{2014} Ayan Baqur",
        ] {
            let m = WorldPlaces {
                document: document.to_owned(),
            };
            let body = write_body(&m).unwrap();
            assert_eq!(body.len() % 4, 0, "padded");
            assert_eq!(round_trip::<WorldPlaces>(&body), m);
        }
        assert_eq!(WorldPlaces::OPCODE.0, 0xF7F2);
        assert!(Opcode(0xF7F2).info().is_none(), "no retail message");
        let mut long = 8u32.to_le_bytes().to_vec();
        long.extend_from_slice(b"abcd");
        assert!(crate::read_body::<WorldPlaces>(&long).is_err());
        let mut bad = 2u32.to_le_bytes().to_vec();
        bad.extend_from_slice(&[0xFF, 0xFE, 0, 0]);
        assert!(crate::read_body::<WorldPlaces>(&bad).is_err());
    }

    /// A part of a record sent in parts reads back as written: the record's file and id, its index
    /// and count, then its share of the record's body to the message's end, at an opcode no retail
    /// message uses.
    ///
    /// Behaviour: none (the record part message's own round trip)
    #[test]
    fn a_record_part_round_trips() {
        let part = DddDataPart {
            dat_file_type: 0,
            dat_file_id: 1,
            resource_id: 0x1300_0004,
            index: 3,
            count: 7,
            bytes: vec![1, 2, 3, 4, 5],
        };
        let body = write_body(&part).unwrap();
        assert_eq!(body.len(), 20 + 5);
        assert_eq!(&body[8..12], &0x1300_0004u32.to_le_bytes());
        assert_eq!(round_trip::<DddDataPart>(&body), part);
        assert_eq!(DddDataPart::OPCODE.0, 0xF7F3);
        assert!(Opcode(0xF7F3).info().is_none(), "no retail message");
    }

    #[test]
    fn the_rest_of_the_ddd_set_round_trips() {
        let _: DddBeginDdd = round_trip(
            &write_body(&DddBeginDdd {
                data_expected: 1024,
                revisions: vec![PatchRevision {
                    dat_file_type: 0,
                    dat_file_id: 1,
                    iteration: 5,
                    ids_to_download: vec![0x0100_0001],
                    ids_to_purge: vec![],
                }],
            })
            .unwrap(),
        );
        let _: DddData = round_trip(
            &write_body(&DddData {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_type: 1,
                resource_id: 0x0100_0001,
                iteration: 5,
                compressed: 1,
                version: 3,
                data_size: 8,
                data: vec![1, 2, 3, 4],
            })
            .unwrap(),
        );
        let _: DddRequestData = round_trip(
            &write_body(&DddRequestData {
                resource_type: 1,
                resource_id: 2,
            })
            .unwrap(),
        );
        let _: DddError = round_trip(
            &write_body(&DddError {
                resource_type: 1,
                resource_id: 2,
                error: 3,
            })
            .unwrap(),
        );
    }

    #[test]
    fn the_admin_and_progression_messages_round_trip() {
        let _: TrainSkill = round_trip(
            &write_body(&TrainSkill {
                skill_id: 22,
                xp_spent: 1000,
            })
            .unwrap(),
        );
        let _: TrainAttribute = round_trip(
            &write_body(&TrainAttribute {
                attribute_id: 1,
                xp_spent: 10,
            })
            .unwrap(),
        );
        let _: TrainAttribute2nd = round_trip(
            &write_body(&TrainAttribute2nd {
                vital_id: 1,
                xp_spent: 10,
            })
            .unwrap(),
        );
        let _: TrainSkillAdvancementClass = round_trip(
            &write_body(&TrainSkillAdvancementClass {
                skill_id: 22,
                credits_spent: 4,
            })
            .unwrap(),
        );
        let _: CharacterQueryAge = round_trip(
            &write_body(&CharacterQueryAge {
                target: ObjectId(0),
            })
            .unwrap(),
        );
        let _: CharacterQueryAgeResponse = round_trip(
            &write_body(&CharacterQueryAgeResponse {
                target_name: String::new(),
                age: "1mo 2d".into(),
            })
            .unwrap(),
        );
        assert!(write_body(&CharacterRequestPing).unwrap().is_empty());
        let _: CharacterRemovePlayerPermission = round_trip(
            &write_body(&CharacterRemovePlayerPermission { name: "Bob".into() }).unwrap(),
        );
        let _: CharacterAbuseLogRequest = round_trip(
            &write_body(&CharacterAbuseLogRequest {
                target: "Bob".into(),
                status: 1,
                complaint: "spam".into(),
            })
            .unwrap(),
        );
        let _: AdminQueryPluginListResponse = round_trip(
            &write_body(&AdminQueryPluginListResponse {
                context: 1,
                plugin_list: "Decal".into(),
            })
            .unwrap(),
        );
        let _: AdminQueryPluginResponseSend = round_trip(
            &write_body(&AdminQueryPluginResponseSend {
                context: 1,
                success: 1,
                name: "Decal".into(),
                author: "A".into(),
                email: "a@b".into(),
                webpage: "c".into(),
            })
            .unwrap(),
        );
        let _: AdminReceiveAccountData = round_trip(
            &write_body(&AdminReceiveAccountData {
                context: 0,
                rows: vec![AdminRow {
                    name: "bob".into(),
                    bookie_id: 1,
                }],
            })
            .unwrap(),
        );
        let _: AdminSendAdminRestoreCharacter = round_trip(
            &write_body(&AdminSendAdminRestoreCharacter {
                iid: ObjectId(1),
                restored_char_name: String::new(),
                account_to_restore_to: String::new(),
            })
            .unwrap(),
        );
        let _: AdminEnvirons =
            round_trip(&write_body(&AdminEnvirons { environ_option: 1 }).unwrap());
        assert!(AdminEnvirons::is_sound_cue(0x65));
        assert!(AdminEnvirons::is_sound_cue(0x7C));
        assert!(!AdminEnvirons::is_sound_cue(6));
        assert!(!AdminEnvirons::is_sound_cue(9999));
    }
}
