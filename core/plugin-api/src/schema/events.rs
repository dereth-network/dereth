//! Every event's data: its fields, each one's type, and whether it is always there. The WIT
//! records, the Luau types and the spec's event tables (`docs/plugins/events.md`) are generated
//! from this table, and [`check`] holds an event the host built to it.
//!
//! Dereth's events are declared here, and Auberean's in [`auberean`]; [`Game::events`] gives a
//! game's.
//!
//! What a plugin is handed is a map with the declared fields. A field that may be nil is `null`
//! over JSON and absent in Lua; a field that is only sometimes there ([`Need::Sometimes`]) is
//! absent otherwise. The published shapes are open: a later API version may add fields to an
//! event, so a reader keeps what it does not know. [`check`] is strict, so the host can't add one
//! without declaring it.

use crate::event::Event;
use crate::game::Game;
use crate::value::Value;
use crate::version::ApiVersion;

pub mod auberean;

/// The type of an event's data, or of one of its fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Bool,
    /// A whole number.
    Int,
    /// A number, whole or not.
    Num,
    Str,
    /// Any value: what another plugin sent, an action's answer.
    Any,
    /// Bytes: a Luau `buffer`; over the socket, a byte attachment of the frame; for a compiled
    /// plugin, `null`, the bytes being answered by `events.bytes`.
    Bytes,
    /// Nothing: the data is nil.
    Nil,
    /// Nil, or the inner shape.
    Opt(&'static Shape),
    /// One of these words.
    Words(&'static [&'static str]),
    /// Any of these shapes.
    Either(&'static [Shape]),
    List(&'static Shape),
    /// A map from text keys to the inner shape.
    Dict(&'static Shape),
    /// A map with these fields.
    Record(&'static [Field]),
    /// A map with these fields, which may carry others the schema does not declare yet: [`check`]
    /// holds the fields declared and lets the rest by. Published as a [`Shape::Record`] is.
    Open(&'static [Field]),
    /// A map whose fields depend on one of them, a word ([`Union`]).
    Union(&'static Union),
    /// A shape several events share, by name.
    Named(&'static Named),
}

/// Whether a field is always in its map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Always,
    /// Only sometimes: its doc says when.
    Sometimes,
}

/// One field of a map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub name: &'static str,
    pub shape: Shape,
    pub need: Need,
    /// What it is, for the generated descriptions.
    pub doc: &'static str,
}

/// A map whose fields depend on its word `tag`: the `common` fields, and the fields of the variant
/// the word names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Union {
    pub tag: &'static str,
    pub common: &'static [Field],
    pub variants: &'static [Variant],
}

/// One variant of a [`Union`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variant {
    /// The word its tag holds.
    pub word: &'static str,
    pub fields: &'static [Field],
    pub doc: &'static str,
}

/// A shape several events share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Named {
    pub name: &'static str,
    pub doc: &'static str,
    pub shape: Shape,
}

/// How an event reaches a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Once the plugin subscribes to it.
    Subscribed,
    /// By the plugin it is about (its action, its window, the service it offers) without
    /// subscribing.
    Owner,
    /// By the plugin it is about without subscribing, and not a name a plugin subscribes to: the
    /// Lua API's own dispatch (its timers, commands and reloads) is built on it.
    Internal,
}

impl Heard {
    /// The word the frames' JSON Schema gives it (`x-heard`).
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Subscribed => "subscribed",
            Self::Owner => "owner",
            Self::Internal => "internal",
        }
    }
}

/// One event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventDef {
    /// Its name; `messages.<name>` stands for every decoded message of the stream.
    pub name: &'static str,
    /// What it tells, for the generated descriptions.
    pub doc: &'static str,
    pub data: Shape,
    pub heard: Heard,
    /// The contract version that added it ([`ApiVersion::FIRST_RELEASED`] for one the first
    /// released host had, whenever it came).
    pub since: ApiVersion,
}

impl EventDef {
    /// The same event, marked as added in `since`.
    #[must_use]
    pub const fn added(self, since: ApiVersion) -> Self {
        Self { since, ..self }
    }

    /// Its fields, when its data is a map.
    #[must_use]
    pub fn fields(&self) -> &'static [Field] {
        match self.data {
            Shape::Record(f) | Shape::Open(f) => f,
            Shape::Union(u) => u.common,
            _ => &[],
        }
    }
}

pub(super) const fn f(name: &'static str, shape: Shape, doc: &'static str) -> Field {
    Field {
        name,
        shape,
        need: Need::Always,
        doc,
    }
}

pub(super) const fn some(name: &'static str, shape: Shape, doc: &'static str) -> Field {
    Field {
        name,
        shape,
        need: Need::Sometimes,
        doc,
    }
}

const fn ev(name: &'static str, fields: &'static [Field], doc: &'static str) -> EventDef {
    EventDef {
        name,
        doc,
        data: Shape::Record(fields),
        heard: Heard::Subscribed,
        since: ApiVersion::FIRST_RELEASED,
    }
}

const fn own(name: &'static str, fields: &'static [Field], doc: &'static str) -> EventDef {
    EventDef {
        name,
        doc,
        data: Shape::Record(fields),
        heard: Heard::Owner,
        since: ApiVersion::FIRST_RELEASED,
    }
}

const fn v(word: &'static str, fields: &'static [Field], doc: &'static str) -> Variant {
    Variant { word, fields, doc }
}

const V0_8: ApiVersion = ApiVersion::new(0, 8);
const V0_9: ApiVersion = ApiVersion::new(0, 9);
const V0_10: ApiVersion = ApiVersion::new(0, 10);
const V0_16: ApiVersion = ApiVersion::new(0, 16);

pub(super) const INT: Shape = Shape::Int;
pub(super) const NUM: Shape = Shape::Num;
pub(super) const STR: Shape = Shape::Str;
pub(super) const BOOL: Shape = Shape::Bool;
pub(super) const OPT_INT: Shape = Shape::Opt(&Shape::Int);
pub(super) const OPT_STR: Shape = Shape::Opt(&Shape::Str);
pub(super) const INTS: Shape = Shape::List(&Shape::Int);
const ID: Field = f("id", INT, "");

const CONTEXTS: &[&str] = &["world", "pregame", "chargen"];

/// The session as `session.pregame` and `session.info()` give it.
#[rustfmt::skip]
pub(super) const SESSION: &[Field] = &[
    f("characters", Shape::List(&Shape::Record(&[f("id", INT, ""), f("name", STR, "")])), ""),
    f("world", OPT_STR, ""),
    f("account", OPT_STR, ""),
    f("phase", Shape::Words(&["offline", "connecting", "character_select", "entering", "in_world", "disconnected"]), ""),
    f("portal_space", BOOL, ""),
    f("context", Shape::Words(CONTEXTS), ""),
];

/// Each domain of the world's plugin policy, and `session`, to its rule.
pub(super) const RULES: Shape = Shape::Dict(&Shape::Words(&["allow", "interactive-only", "deny"]));
const BUTTONS: &[&str] = &["left", "right", "middle"];

/// The chat line kinds, types 0 to 26 in order.
pub const CHAT_KINDS: &[&str] = &[
    "default",
    "all_channels",
    "speech",
    "tell",
    "tell_sent",
    "system",
    "combat",
    "magic",
    "channel",
    "channel_sent",
    "social",
    "social_sent",
    "emote",
    "advancement",
    "abuse",
    "help",
    "appraisal",
    "spellcasting",
    "allegiance",
    "fellowship",
    "world_broadcast",
    "combat_enemy",
    "combat_self",
    "recall",
    "craft",
    "salvaging",
    "error",
];

/// A place in the world: a cell and a point in it, and the map's coordinates where it has them.
pub const PLACE: Named = Named {
    name: "place",
    doc: "a place in the world, as `world.object_moved` and the journeys give it",
    shape: Shape::Record(&[
        f("cell", INT, "the cell"),
        f("x", NUM, "metres within the cell's landblock"),
        f("y", NUM, ""),
        f("z", NUM, ""),
        f("heading", NUM, "degrees"),
        some(
            "ns",
            NUM,
            "north (positive) or south, on the map; outdoors only",
        ),
        some(
            "ew",
            NUM,
            "east (positive) or west, on the map; outdoors only",
        ),
    ]),
};

/// A place on the map, by its coordinates.
pub const COORDS: Named = Named {
    name: "coords",
    doc: "a place on the map, to a thousandth",
    shape: Shape::Record(&[f("ns", NUM, ""), f("ew", NUM, "")]),
};

/// A door a journey met.
pub const DOOR: Named = Named {
    name: "door",
    doc: "a door that stopped a journey ([a shut door](nav.md#a-shut-door))",
    shape: Shape::Record(&[
        f("object", INT, "the door"),
        f("name", OPT_STR, ""),
        f(
            "why",
            Shape::Words(&["locked", "no_answer", "no_lever", "lever_failed"]),
            "",
        ),
        f("resist", OPT_INT, "its lock's, once appraised"),
    ]),
};

const PLACE_S: Shape = Shape::Named(&PLACE);

const WALK: &[Field] = &[
    f("to", PLACE_S, ""),
    f("path", Shape::List(&PLACE_S), "the points walked through"),
];
const DOOR_LEG: &[Field] = &[f("object", INT, "the door"), f("to", PLACE_S, "")];
const PORTAL: &[Field] = &[
    f("name", STR, ""),
    f("from", PLACE_S, "where it stands"),
    f(
        "source",
        Shape::Words(&["hint", "published", "learned"]),
        "how it is known",
    ),
    some("class", INT, "its class, when known"),
    some("to", PLACE_S, "where it sends, when known"),
];
const RECALL: &[Field] = &[
    f("name", STR, ""),
    f(
        "recall",
        STR,
        "`spell <id>`, `lifestone`, `marketplace`, `house`, `mansion` or `allegiance`",
    ),
    f("to", PLACE_S, ""),
    some("item", INT, "the item used for it, when one is"),
];
const HAND_BACK: &[Field] = &[
    f("name", STR, ""),
    f("token", STR, ""),
    f("from", PLACE_S, ""),
    f("to", PLACE_S, ""),
];
const DROP: &[Field] = &[
    f("from", PLACE_S, ""),
    f("to", PLACE_S, ""),
    f("height", NUM, "metres"),
];

/// One leg of a journey.
pub const LEG: Named = Named {
    name: "leg",
    doc: "one leg of a journey ([nav](nav.md#journeys))",
    shape: Shape::Union(&Union {
        tag: "kind",
        common: &[],
        variants: &[
            v("walk", WALK, ""),
            v("door", DOOR_LEG, "a door opened on the way"),
            v("portal", PORTAL, ""),
            v("recall", RECALL, ""),
            v("hand_back", HAND_BACK, ""),
            v("drop", DROP, "a drop down from a height"),
        ],
    }),
};

/// One slot of the game's shortcut bar that holds something.
#[rustfmt::skip]
pub const SHORTCUT: Named = Named {
    name: "shortcut",
    doc: "a slot of the game's shortcut bar that holds something, as `toolbar.get` gives it",
    shape: Shape::Record(&[
        f("slot", INT, "1 to 18, as `character.set_shortcut` numbers them"),
        f("kind", Shape::Words(&["item", "spell"]), "what it holds: an object, or a spell alone"),
        f("item", OPT_INT, "the object; nil for a spell"),
        f("spell", OPT_INT, "the spell a shortcut of a spell names; nil for an object"),
        f("name", OPT_STR, "the object's name; nil while the client does not know it"),
        f("icon", OPT_INT, "the object's icon in the game's data"),
    ]),
};

/// The slots of the shortcut bar that hold something, in slot order.
pub const SHORTCUTS: Shape = Shape::List(&Shape::Named(&SHORTCUT));

/// The shapes several events share, in the order the spec lists them.
pub const NAMED: &[&Named] = &[&PLACE, &COORDS, &DOOR, &LEG, &SHORTCUT];

// The events every game's hosts deliver in the same shape.

#[rustfmt::skip]
const UI_CLICKED: EventDef = own("ui.clicked", &[f("window", STR, ""), f("id", STR, "")], "");

#[rustfmt::skip]
const UI_CLOSED: EventDef = own("ui.closed", &[f("window", STR, "")], "the player closed it, from its close box or the plugin bar");

#[rustfmt::skip]
const UI_OPENED: EventDef = own("ui.opened", &[f("window", STR, "")], "the player opened it from the plugin bar");

#[rustfmt::skip]
const ACTION_COMPLETED: EventDef = own("action.completed", &[
    ID,
    f("action", STR, "its name, `items.move`"),
    f("value", Shape::Any, "an appraisal's table, say; nil for most"),
], "");

#[rustfmt::skip]
const SERVICE_CALL: EventDef = own("service.call", &[
    ID,
    f("from", STR, "the calling plugin"),
    f("service", STR, ""),
    f("args", Shape::Any, ""),
    f("gesture", BOOL, "whether the call followed the player's gesture"),
], "a call to a service this plugin offers ([services.md](services.md)); the Lua interface answers it with the offered function");

/// The status board's event: a change of a value another plugin publishes.
pub const STATUS_CHANGED: &str = "status.changed";

#[rustfmt::skip]
const PLUGIN_LOADED: EventDef = ev("plugin.loaded", &[], "the plugin's entry file has run");

#[rustfmt::skip]
const CONTEXT_BEGIN: EventDef = ev("context.begin", &[
    f("context", Shape::Words(CONTEXTS), ""),
    f("previous", Shape::Opt(&Shape::Words(CONTEXTS)), "the context before; nil for a plugin just loaded"),
], "the plugin is now active");

#[rustfmt::skip]
const CONTEXT_END: EventDef = ev("context.end", &[
    f("context", Shape::Words(CONTEXTS), "the one it was active in"),
    f("next", Shape::Words(CONTEXTS), ""),
], "the plugin is no longer active, and has let go of the character");

/// The events of API 0.8 a plugin subscribes to, in the order the spec lists them.
#[rustfmt::skip]
pub const EVENTS: &[EventDef] = &[
    ev("session.pregame", SESSION, "the character list is up, after connecting and after each log-off; the same table as `session.info()`"),
    ev("session.login", &[
        f("id", INT, "the player's object id"),
        f("character", STR, "the character's name"),
    ], ""),
    ev("session.login_failed", &[
        f("code", INT, ""),
        f("reason", Shape::Words(&[
            "logon", "account_login", "server_crash", "logoff", "delete", "account_invalid",
            "account_missing", "enter_game_generic", "account_stressed", "character_in_world",
            "player_account_missing", "character_not_owned", "character_in_world_server",
            "old_character", "corrupt_character", "start_server_down", "could_not_place_character",
            "server_full", "character_locked", "subscription_expired", "other",
        ]), ""),
    ], "the server refused an entry (see [pre-game](pregame.md))"),
    ev("session.enter_world", &[ID], ""),
    ev("session.portal_enter", &[], "the character entered portal space (a teleport, or the arrival in the world at login)"),
    ev("session.portal_exit", &[], "the character has been placed at the teleport's destination"),
    ev("session.logout", &[], ""),
    ev("session.disconnect", &[], "the connection ended"),
    ev("session.world_policy", &[
        f("published", BOOL, ""),
        f("rules", RULES, "each domain and `session` to its rule"),
    ], ""),
    ev("world.object_created", &[
        ID,
        f("name", OPT_STR, ""),
        f("class", OPT_STR, "see [the Lua interface](api.md#objects)"),
    ], ""),
    ev("world.object_changed", &[
        ID,
        f("changed", Shape::List(&Shape::Words(&[
            "name", "stack", "value", "burden", "container", "wielder", "icon", "slot", "uses",
            "flags", "appraisal", "health",
        ])), "the keys whose value differs from the last frame's, in this order; `flags` is the public description's flags, `appraisal` a new appraisal, `health` a fellow's figures or a creature's appraisal"),
    ], "an object's first frame sets its baseline"),
    ev("world.object_moved", &[
        ID,
        f("position", PLACE_S, ""),
        f("moved", NUM, "metres from where it was last said to be"),
    ], "said when an object with a place in the world is a metre or more from where the last one put it; its first place sets the baseline, and an object taken into a container is forgotten"),
    ev("world.object_removed", &[ID], ""),
    ev("world.selection_changed", &[
        f("id", OPT_INT, "nil when nothing is selected"),
        f("previous", OPT_INT, ""),
        f("source", Shape::Words(SELECTION_SOURCES), "who changed it, from API 0.16: the client itself, the player with a key or the mouse, a plugin, or a sender the host cannot name"),
        some("plugin", STR, "from API 0.16, the id of the plugin whose action changed it, when one did"),
    ], ""),
    ev("character.vital", &[
        f("vital", Shape::Words(&["health", "stamina", "mana"]), ""),
        f("current", INT, ""),
        f("max", INT, ""),
        f("previous", INT, ""),
    ], ""),
    ev("character.xp", &[
        f("total", INT, ""),
        f("unassigned", INT, ""),
        f("gained", INT, "the change in `total`; 0 when only `unassigned` moved"),
    ], ""),
    ev("character.luminance", &[f("earned", INT, ""), f("max", INT, ""), f("gained", INT, "")], ""),
    ev("character.death", &[f("deaths", INT, "the character's count of deaths")], "the character died (its count of deaths rose)"),
    ev("character.enchantment_added", &[
        f("spell", INT, ""),
        f("name", STR, ""),
        f("remaining", Shape::Opt(&NUM), "seconds; nil when it does not run out"),
    ], ""),
    ev("character.enchantment_removed", &[f("spell", INT, ""), f("name", STR, "")], ""),
    ev("character.fellowship", &[
        f("change", Shape::Words(&["joined", "left", "changed"]), "`changed`: a fellow came or went, or the leader or the name changed"),
        f("name", OPT_STR, "nil once left"),
        f("members", INTS, "their ids"),
    ], "a fellow's vitals are `world.object_changed` with `health`, and `game.player.fellowship`"),
    ev("quests.changed", &[
        f("added", INTS, "contracts the character holds now and did not before"),
        f("updated", INTS, "contracts the server sent again: a stage or a timer changed, or was restated"),
        f("removed", INTS, "contracts no longer held: abandoned, or taken away by the server"),
    ], "after the change: `quests.list` answers the new list. Unlike the character's other values, the contracts the server sends at login are announced, as `added`. Needs `quests`").added(V0_10),
    ev("quests.flags_changed", &[
        f("state", Shape::Words(&["shared", "unavailable"]), "as `quests.flags()` now answers"),
    ], "the server's answer about the character's quest flags changed: a request answered, or the player's own `@myquests` naming a flag; `quests.flags()` reads it. Needs `quests.flags`").added(V0_10),
    ev("toolbar.changed", &[
        f("slots", SHORTCUTS, "every slot that holds something now, as `toolbar.get` gives them"),
    ], "a slot of the shortcut bar changed: something put in or taken out, by the player, a plugin or the server, or the bar arriving at login. Needs `toolbar`").added(V0_10),
    ev("inventory.container_opened", &[f("id", INT, "the corpse, chest or other container")], "its contents have arrived"),
    ev("inventory.container_closed", &[ID], ""),
    ev("inventory.item_added", &[ID, f("container", INT, "the player's id for the main pack and for what is worn")], ""),
    ev("inventory.item_removed", &[ID], ""),
    ev("inventory.item_moved", &[ID, f("container", INT, ""), f("previous", INT, "")], ""),
    ev("items.appraised", &[ID], "an appraisal arrived, whoever asked for it"),
    own("craft.confirm", &[
        f("question", INT, "answered with `act.confirm`"),
        f("item", INT, ""),
        f("target", INT, ""),
        f("text", STR, ""),
        some("chance", NUM, "the one the server gives, 0 to 1; absent when its text gives none"),
    ], "the server asks whether to go on with a combine this plugin sent (`act.use_on`), as it does when the character's craft dialog option is on. Only the plugin whose combine it is hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question about the player's own combine is the player's, and no plugin hears it"),
    own("game.confirm", &[
        f("question", INT, "answered with `act.confirm`"),
        f("type", Shape::Words(&["yes_no", "augmentation"]), "`augmentation` for using an augmentation"),
        f("after", Shape::Words(&["give", "use"]), ""),
        f("object", INT, "what the plugin gave to, or what it used"),
        f("text", STR, ""),
    ], "the server asks Yes or No after a give or a use this plugin sent (`items.give`, `act.use`, `act.use_on`), with nothing else given or used since. Only that plugin hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question after the player's own give or use is the player's, and no plugin hears it"),
    ev("social.question", &[
        f("question", INT, "answered with `social.answer`"),
        f("type", Shape::Words(&["fellowship", "allegiance", "yes_no"]), "`fellowship`: someone invites the character into their fellowship; `allegiance`: someone swears allegiance to it; `yes_no`: a Yes/No after the player's own give or use"),
        f("text", STR, ""),
    ], "the server puts a question to the character: the player is asked as the game always asks, and a plugin may answer too with `social.answer`; the first answer the client sends is the answer. A question about a plugin's own give, use or combine is never one of these").added(V0_16),
    ev("social.question_ended", &[
        f("question", INT, ""),
        f("by", Shape::Words(&["player", "plugin", "server"]), "`server` when the server took it back unanswered"),
        some("yes", BOOL, "the answer; absent when the server took it back"),
        some("plugin", STR, "the id of the plugin that answered, when one did"),
    ], "a question put to the character (`social.question`) ended: answered, or taken back by the server").added(V0_16),
    ev("commerce.vendor_opened", &[f("id", INT, "the vendor")], ""),
    ev("commerce.vendor_closed", &[ID], ""),
    ev("commerce.vendor_changed", &[ID], "the open vendor's list, rates or currency changed (the server sends its list again after a purchase or a sale); `vendor.info()` reads it").added(V0_9),
    ev("commerce.trade_opened", &[f("partner", INT, "")], ""),
    ev("commerce.trade_changed", &[f("partner", INT, "")], "an item was added or taken back, or either side accepted"),
    ev("commerce.trade_closed", &[], ""),
    ev("chat.line", &[
        f("line", INT, "its place among this frame's lines, from 0, for `chat.hide`"),
        f("text", STR, "the line as the chat window prints it, without a line break at either end"),
        f("kind", Shape::Either(&[Shape::Words(CHAT_KINDS), INT]), "below; the line's type number when it has no name"),
        f("type", INT, "the line's type number, which `kind` names"),
        f("window", INT, ""),
        f("prefix", OPT_STR, ""),
        some("action", INT, "on a line the client printed itself as it carried out a plugin's action (a spell's \"Casting\" line), or as it reported the server turning down that action's move, gift, wield or purchase of an item: that action's id, so a plugin knows its own action's lines from the player's"),
    ], ""),
    UI_CLICKED,

    own("ui.changed", &[f("window", STR, ""), f("id", STR, ""), f("value", Shape::Any, "the node's new value: text, a number or a boolean by its kind")], ""),
    own("ui.selected", &[
        f("window", STR, ""),
        f("id", STR, ""),
        f("rows", INTS, "the selected rows, from 1"),
        f("column", OPT_INT, "the list's column the pointer chose the row in, from 1; nil for a tab, or a row the pad chose"),
    ], ""),
    UI_CLOSED,

    UI_OPENED,

    own("ui.resized", &[
        f("window", STR, ""),
        f("width", INT, "character cells"),
        f("height", INT, "lines"),
    ], "the player let go of a resizable window's edge, corner or grip at this size, within the bounds the window declares"),
    own("ui.minimized", &[f("window", STR, "")], "the player rolled the window up to its title bar with its minimize button ([ui.md](ui.md#minimizing-a-window))"),
    own("ui.restored", &[f("window", STR, "")], "the player showed a rolled up window whole again with its minimize button"),
    own("ui.immediate.screen", &[
        f("width", NUM, "the area the plugin's windows of its own drawing are drawn in, in its logical pixels"),
        f("height", NUM, ""),
        f("scale", NUM, "the screen's pixels to one of them"),
    ], "told as the plugin becomes active and whenever it changes, without subscribing, on a host with `ui.immediate` ([immediate.md](immediate.md))").added(V0_8),
    own("ui.dropped", &[
        f("window", INT, "the window, its own number"),
        f("object", INT, "what was dropped"),
        f("x", NUM, "where, as the window's input gives places"),
        f("y", NUM, ""),
    ], "the player let go of a game object where one of the plugin's own windows is drawn; nothing happens in the game, on a host with `ui.drag` ([immediate.md](immediate.md#drags))").added(V0_10),
    own("ui.drag_ended", &[
        f("object", INT, ""),
        f("outcome", Shape::Words(&["host", "plugin", "cancelled"]), "the host's own drop took it, a plugin's window did, or it was given up"),
    ], "a drag the plugin started (`ui.drag`) ended").added(V0_10),
    EventDef {
        name: "ui.immediate.input",
        doc: "the player's pointer, keys and text on one of the plugin's own windows ([immediate.md](immediate.md#input))",
        data: Shape::Union(&IMMEDIATE_INPUT),
        heard: Heard::Owner,
        since: V0_8,
    },
    own("ui.canvas", &[
        f("window", STR, ""),
        f("id", STR, ""),
        f("x", NUM, "the pointer"),
        f("y", NUM, ""),
        f("wheel", NUM, "notches, up positive"),
        f("dx", NUM, "the drag this move"),
        f("dy", NUM, ""),
    ], "all in the canvas's own pixels: the wheel turned over a canvas declared `pointer = true`, or the pointer dragged across it ([ui.md](ui.md))"),
    ev("map.clicked", &[
        f("position", Shape::Named(&COORDS), "the place under the pointer"),
        f("button", Shape::Words(BUTTONS), ""),
        f("modifiers", Shape::Record(&[f("ctrl", BOOL, ""), f("shift", BOOL, ""), f("alt", BOOL, "")]), "each true while held"),
    ], "the player pressed the game's world map ([below](#clicks-on-the-map))"),
    ev("world.picked", &[
        f("object", INT, "the object under the pointer"),
    ], "the player picked an object in the world for the plugins, with the host's key for it; the selection is unchanged ([below](#picks-in-the-world))").added(V0_10),
    ACTION_COMPLETED,

    SERVICE_CALL,

    ev(STATUS_CHANGED, &[
        f("plugin", STR, "the plugin that publishes it"),
        f("key", STR, ""),
        f("value", Shape::Any, "its value at the end of the frame it changed in; nil when it was withdrawn"),
    ], "a value on the status board, of a plugin this one subscribes to, has changed: once for each key changed in a frame, at the next frame. Needs `status`").added(V0_16),

    own("action.failed", &[
        ID,
        f("action", STR, ""),
        f("reason", STR, "see [actions](actions.md#how-an-action-ends)"),
        some("door", Shape::Named(&DOOR), "for a journey a shut door stopped"),
        some("creature", Shape::Record(&[f("object", INT, "the creature"), f("name", STR, "")]), "for a journey a creature stopped ([nav](nav.md#a-creature-in-the-way))"),
    ], ""),
    own("nav.point_reached", &[
        f("id", INT, "the move along's promise"),
        f("index", INT, "of the point reached, from 1"),
    ], "a move along of this plugin's reached one of its points ([nav](nav.md#moving-along-a-path))"),
    own("nav.journey_planned", &[
        f("id", INT, "the journey's promise"),
        f("legs", Shape::List(&Shape::Named(&LEG)), ""),
        f("seconds", NUM, ""),
        some("reason", STR, "why it was planned again; absent the first time"),
    ], "a journey of this plugin's was planned ([nav](nav.md#journeys))"),
    EventDef {
        name: "nav.journey_leg",
        doc: "a leg of the journey began",
        data: Shape::Union(&JOURNEY_LEG),
        heard: Heard::Owner,
        since: ApiVersion::FIRST_RELEASED,
    },
    EventDef {
        name: "nav.journey_learned",
        doc: "what a use on the journey taught",
        data: Shape::Union(&LEARNED),
        heard: Heard::Owner,
        since: ApiVersion::FIRST_RELEASED,
    },
    own("peers.message", &[
        f("from", STR, "the sending client's character"),
        f("channel", STR, ""),
        f("data", Shape::Any, ""),
    ], "a message from this plugin in another client on the machine"),
    PLUGIN_LOADED,

    CONTEXT_BEGIN,

    CONTEXT_END,

    ev("frame.facts", &[
        f("time", Shape::Record(&[
            f("local", NUM, "the host's frame clock in seconds"),
            f("server", NUM, "the game's clock"),
        ]), ""),
        some("selection", OPT_INT, "the selected object's id"),
        some("player_place", Shape::Opt(&Shape::Record(&[
            f("cell", INT, ""), f("x", NUM, ""), f("y", NUM, ""), f("z", NUM, ""), f("heading", NUM, ""),
        ])), "as the client's own physics has it; nil with no body"),
        some("player_input", BOOL, "the player moved the character themselves this frame"),
        some("pick", OPT_INT, "the object under the pointer"),
        some("drag", Shape::Opt(&Shape::Record(&[
            f("object", INT, ""),
        ])), "the game object the player carries on the pointer, on a host with `ui.drag`"),
        some("window", Shape::Record(&[
            f("foreground", BOOL, ""), f("minimized", BOOL, ""), f("width", INT, ""), f("height", INT, ""),
        ]), ""),
        some("input", Shape::Record(&[
            f("text", BOOL, "the player is typing"),
            f("pointer", BOOL, "the pointer is over the interface"),
        ]), ""),
        some("camera", Shape::Opt(&Shape::Record(&[
            f("view", Shape::List(&NUM), "16 numbers"),
            f("projection", Shape::List(&NUM), "16 numbers"),
            f("viewport", Shape::Record(&[f("x", INT, ""), f("y", INT, ""), f("width", INT, ""), f("height", INT, "")]), ""),
        ])), ""),
        some("radar", Shape::Opt(&Shape::Record(&[
            f("x", INT, ""), f("y", INT, ""), f("width", INT, ""), f("height", INT, ""),
        ])), "the game's radar on the screen, in pixels; nil while the interface shows none"),
    ], "what the frame's messages do not say, last each frame, for a plugin that keeps its own copy of the game; each but `time` only when the host fills it ([the frame facts](#the-frame-facts)), and `pick`, `window`, `input`, `camera` and `radar` only where the host draws a window").added(V0_8),
];

const X: Field = f("x", NUM, "the pointer, in logical pixels");
const Y: Field = f("y", NUM, "");

const IMMEDIATE_INPUT: Union = Union {
    tag: "kind",
    common: &[f("window", INT, "the window, by its number")],
    variants: &[
        v("move", &[X, Y], ""),
        v("down", &[X, Y, f("button", Shape::Words(BUTTONS), "")], ""),
        v("up", &[X, Y, f("button", Shape::Words(BUTTONS), "")], ""),
        v(
            "wheel",
            &[X, Y, f("wheel", NUM, "notches, up positive")],
            "",
        ),
        v("left", &[], "the pointer left the window"),
        v(
            "key",
            &[
                f("key", STR, "the key's name"),
                f("down", BOOL, ""),
                f("ctrl", BOOL, ""),
                f("shift", BOOL, ""),
                f("alt", BOOL, ""),
            ],
            "",
        ),
        v("text", &[f("text", STR, "")], "text typed"),
        v("paste", &[f("text", STR, "")], "text pasted"),
        v("focus", &[], ""),
        v("blur", &[], ""),
    ],
};

const JOURNEY_LEG: Union = Union {
    tag: "kind",
    common: &[f("id", INT, ""), f("index", INT, "from 1")],
    variants: &[
        v("walk", WALK, ""),
        v(
            "door",
            &[
                f("object", INT, "the door"),
                f("to", PLACE_S, ""),
                f("name", OPT_STR, ""),
                f("resist", OPT_INT, "its lock's, once appraised"),
            ],
            "",
        ),
        v("portal", PORTAL, ""),
        v("recall", RECALL, ""),
        v("hand_back", HAND_BACK, ""),
        v("drop", DROP, ""),
    ],
};

const LEARNED: Union = Union {
    tag: "kind",
    common: &[ID],
    variants: &[
        v("portal", &[f("name", STR, ""), f("to", PLACE_S, "")], ""),
        v("refusal", &[f("name", STR, ""), f("reason", STR, "")], ""),
        v("recall", &[f("recall", STR, ""), f("to", PLACE_S, "")], ""),
    ],
};

/// The events that reach the plugin they are about without subscribing, which a plugin does not
/// subscribe to: a Lua plugin hears them through the Lua API (its timers, its commands, its
/// reload), a compiled or socket plugin as events.
#[rustfmt::skip]
pub const INTERNAL: &[EventDef] = &[
    EventDef {
        name: "command",
        doc: "the player typed a command the plugin claimed, or pressed a hotkey that runs one; a Lua plugin's `commands.add` function",
        data: Shape::Record(&[
            f("name", STR, "the verb"),
            f("args", STR, "the rest of the line"),
            f("words", Shape::List(&STR), "the rest, in words"),
        ]),
        heard: Heard::Internal,
        since: ApiVersion::FIRST_RELEASED,
    },
    EventDef {
        name: "task.timer",
        doc: "a timer came due; a Lua plugin's `task.every` or `task.after` function",
        data: Shape::Record(&[f("id", INT, "the timer")]),
        heard: Heard::Internal,
        since: ApiVersion::FIRST_RELEASED,
    },
    EventDef {
        name: "plugin.reload",
        doc: "the plugin was loaded again: its data is what `plugin.unload` answered",
        data: Shape::Any,
        heard: Heard::Internal,
        since: ApiVersion::FIRST_RELEASED,
    },
    EventDef {
        name: "plugin.unload",
        doc: "the plugin is about to be unloaded: what it answers is handed to the next load",
        data: Shape::Nil,
        heard: Heard::Internal,
        since: ApiVersion::FIRST_RELEASED,
    },
];

/// The message stream's events ([the message stream](messages.md)): its raw bytes, and each
/// message decoded, as `messages.<name>`.
#[rustfmt::skip]
pub const STREAM: &[EventDef] = &[
    EventDef {
        name: "messages.raw.received",
        doc: "a message the client received, as its bytes once reassembled, its type first and an ordered event's envelope kept",
        data: Shape::Bytes,
        heard: Heard::Subscribed,
        since: V0_8,
    },
    EventDef {
        name: "messages.raw.sent",
        doc: "a message the client sent, as its bytes",
        data: Shape::Bytes,
        heard: Heard::Subscribed,
        since: V0_8,
    },
    EventDef {
        name: "messages.<name>",
        doc: "a message, decoded: `messages.<name>` by its name or its type in hexadecimal, `messages.any` for every one",
        data: Shape::Record(&[
            f("name", STR, "its name, or `0x` and its type for one the table does not name"),
            f("opcode", INT, "its type"),
            f("dir", Shape::Words(&["received", "sent"]), ""),
            f("recipient", OPT_INT, "the object a wrapped game event was addressed to"),
            f("codec", OPT_STR, "the decoder that read it, or nil"),
            f("fields", Shape::Any, "the decoded message, its field names the decoder's own, versioned by `messages.version`; nil with no decoder"),
        ]),
        heard: Heard::Subscribed,
        since: ApiVersion::FIRST_RELEASED,
    },
];

/// Who changed the selection, as `world.selection_changed`'s `source` says it.
pub const SELECTION_SOURCES: &[&str] = &["client", "keyboard", "mouse", "plugin", "unknown"];

/// The event `name` is on `game`'s hosts, of any kind: one a plugin subscribes to, an internal
/// one, or one of the message stream's.
#[must_use]
pub fn def(game: Game, name: &str) -> Option<&'static EventDef> {
    let stream = game.stream();
    game.events()
        .chain(INTERNAL)
        .chain(stream.iter().take(2))
        .find(|e| e.name == name)
        .or_else(|| {
            name.strip_prefix("messages.")
                .filter(|rest| !rest.is_empty())
                .and_then(|_| stream.get(2))
        })
}

/// What is wrong with `e`'s data against the shape `game`'s schema declares for it, each a line
/// naming the event and the field; empty when it is as declared. Strict: a field the shape does not
/// declare is wrong too (but in a [`Shape::Open`] map), and an event the game does not declare.
#[must_use]
pub fn check(game: Game, e: &Event) -> Vec<String> {
    let mut out = Vec::new();
    match def(game, &e.name) {
        Some(d) => check_shape(&e.name, "data", &d.data, &e.data, &mut out),
        None => out.push(format!("{}: not one of {}'s events", e.name, game.title())),
    }
    out
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Nil => "nil",
        Value::Bool(_) => "a boolean",
        Value::Int(_) => "an integer",
        Value::Num(_) => "a number",
        Value::Str(_) => "text",
        Value::List(_) => "a list",
        Value::Map(_) => "a map",
        Value::Bytes(_) => "bytes",
    }
}

/// What is wrong with `v` against `s`, each a line naming `event` (what the value is: an event, an
/// operation) and the path to the field.
pub(super) fn check_shape(event: &str, path: &str, s: &Shape, v: &Value, out: &mut Vec<String>) {
    let mut wrong = |want: &str| {
        out.push(format!(
            "{event}: `{path}` is {}, where the schema says {want}",
            kind_of(v)
        ));
    };
    match (s, v) {
        (Shape::Any, _)
        | (Shape::Bool, Value::Bool(_))
        | (Shape::Int, Value::Int(_))
        | (Shape::Num, Value::Int(_) | Value::Num(_))
        | (Shape::Str, Value::Str(_))
        | (Shape::Bytes, Value::Bytes(_))
        | (Shape::Nil | Shape::Opt(_), Value::Nil) => {}
        (Shape::Opt(inner), _) => check_shape(event, path, inner, v, out),
        (Shape::Named(n), _) => check_shape(event, path, &n.shape, v, out),
        (Shape::Words(words), Value::Str(w)) => {
            if !words.contains(&w.as_str()) {
                out.push(format!(
                    "{event}: `{path}` is {w:?}, not one of the words the schema names"
                ));
            }
        }
        (Shape::Either(shapes), _) => {
            let fits = shapes.iter().any(|s| {
                let mut o = Vec::new();
                check_shape(event, path, s, v, &mut o);
                o.is_empty()
            });
            if !fits {
                wrong("one of several shapes");
            }
        }
        (Shape::List(inner), Value::List(items)) => {
            for (i, item) in items.iter().enumerate() {
                check_shape(event, &format!("{path}[{}]", i + 1), inner, item, out);
            }
        }
        (Shape::Dict(inner), Value::Map(m)) => {
            for (k, item) in m {
                check_shape(event, &format!("{path}.{k}"), inner, item, out);
            }
        }
        (Shape::Record(fields), Value::Map(_)) => record(event, path, &[fields], false, v, out),
        (Shape::Open(fields), Value::Map(_)) => record(event, path, &[fields], true, v, out),
        (Shape::Union(u), Value::Map(_)) => {
            let tag = v.get(u.tag);
            match u.variants.iter().find(|x| tag.as_str() == Some(x.word)) {
                Some(x) => {
                    let tag_field = [f(u.tag, STR, "")];
                    record(
                        event,
                        path,
                        &[&tag_field, u.common, x.fields],
                        false,
                        v,
                        out,
                    );
                }
                None => out.push(format!(
                    "{event}: `{path}.{}` is {}, not one of the variants the schema names",
                    u.tag,
                    tag.as_str()
                        .map_or_else(|| kind_of(tag).to_owned(), |t| format!("{t:?}"))
                )),
            }
        }
        (Shape::Bool, _) => wrong("a boolean"),
        (Shape::Int, _) => wrong("an integer"),
        (Shape::Num, _) => wrong("a number"),
        (Shape::Str | Shape::Words(_), _) => wrong("text"),
        (Shape::Bytes, _) => wrong("bytes"),
        (Shape::Nil, _) => wrong("nil"),
        (Shape::List(_), _) => wrong("a list"),
        (Shape::Dict(_) | Shape::Record(_) | Shape::Open(_) | Shape::Union(_), _) => {
            wrong("a map");
        }
    }
}

/// The fields of a map; one the parts do not declare is wrong unless the map is `open`.
fn record(
    event: &str,
    path: &str,
    parts: &[&[Field]],
    open: bool,
    v: &Value,
    out: &mut Vec<String>,
) {
    let Value::Map(m) = v else { return };
    let fields = || parts.iter().flat_map(|p| p.iter());
    for (k, item) in m {
        match fields().find(|x| x.name == k) {
            Some(x) if x.need == Need::Sometimes && item.is_nil() => {}
            Some(x) => check_shape(event, &format!("{path}.{k}"), &x.shape, item, out),
            None if open => {}
            None => out.push(format!(
                "{event}: `{path}.{k}` is a field the schema does not declare"
            )),
        }
    }
    for x in fields() {
        if x.need == Need::Always && !m.contains_key(x.name) {
            out.push(format!(
                "{event}: `{path}.{}` is missing, and the schema says it is always there",
                x.name
            ));
        }
    }
}

/// `doc` without its links: `[text](page.md)` is `text`, for the generated code's comments.
#[must_use]
pub fn plain(doc: &str) -> String {
    let mut out = String::new();
    let mut rest = doc;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else { break };
        let Some(end) = after[close + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&after[..close]);
        rest = &after[close + 2 + end + 1..];
    }
    out.push_str(rest);
    out
}

/// How the spec's tables say what `s` is: `a list, each a whole number`.
#[must_use]
pub fn phrase(s: &Shape) -> String {
    match s {
        Shape::Bool => "true or false".into(),
        Shape::Int => "a whole number".into(),
        Shape::Num => "a number".into(),
        Shape::Str => "text".into(),
        Shape::Any => "any value".into(),
        Shape::Bytes => "bytes".into(),
        Shape::Nil => "nil".into(),
        Shape::Opt(inner) => format!("{}, or nil", phrase(inner)),
        Shape::Words(words) if words.len() <= 12 => {
            let quoted: Vec<String> = words.iter().map(|w| format!("`{w}`")).collect();
            match quoted.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} or {last}", rest.join(", "))
                }
                _ => quoted.concat(),
            }
        }
        Shape::Words(_) => "a word".into(),
        Shape::Either(shapes) => shapes.iter().map(phrase).collect::<Vec<_>>().join(" or "),
        Shape::List(inner) => format!("a list, each {}", phrase(inner)),
        Shape::Dict(inner) => format!("a table, each value {}", phrase(inner)),
        Shape::Record(fields) | Shape::Open(fields) => format!("{{ {} }}", fields_phrase(fields)),
        Shape::Union(u) => union_phrase(u),
        Shape::Named(n) => format!("a `{}`", n.name),
    }
}

fn field_phrase(f: &Field) -> String {
    let p = match (f.shape, f.need) {
        (Shape::Opt(inner), Need::Sometimes) => format!("{}, nil or absent", phrase(inner)),
        (shape, Need::Sometimes) => format!("{}, or absent", phrase(&shape)),
        (shape, Need::Always) => phrase(&shape),
    };
    if f.doc.is_empty() {
        format!("`{}` ({p})", f.name)
    } else {
        format!("`{}` ({p}: {})", f.name, f.doc)
    }
}

/// How the spec's tables say what a map's fields are: each one's name, what it is and its doc.
#[must_use]
pub fn fields_phrase(fields: &[Field]) -> String {
    fields
        .iter()
        .map(field_phrase)
        .collect::<Vec<_>>()
        .join(", ")
}

fn union_phrase(u: &Union) -> String {
    let variants: Vec<String> = u
        .variants
        .iter()
        .map(|v| {
            let mut t = format!("`{}`", v.word);
            if !v.fields.is_empty() {
                t.push_str(&format!(" {{ {} }}", fields_phrase(v.fields)));
            }
            if !v.doc.is_empty() {
                t.push_str(&format!(" ({})", v.doc));
            }
            t
        })
        .collect();
    format!("by `{}`: {}", u.tag, variants.join("; "))
}

/// The table cell of an event's data.
fn data_cell(e: &EventDef) -> String {
    let what = match &e.data {
        Shape::Record([]) => "none".to_owned(),
        Shape::Record(fields) => fields_phrase(fields),
        Shape::Union(u) if u.common.is_empty() => union_phrase(u),
        Shape::Union(u) => format!("{}; and {}", fields_phrase(u.common), union_phrase(u)),
        other => phrase(other),
    };
    if e.doc.is_empty() {
        what
    } else {
        format!("{what}: {}", e.doc)
    }
}

fn table(out: &mut String, head: &str, rows: impl Iterator<Item = (String, String)>) {
    out.push_str(head);
    out.push_str("|---|---|\n");
    for (a, b) in rows {
        out.push_str(&format!("| {a} | {} |\n", b.replace('|', "\\|")));
    }
}

fn named_table(out: &mut String, named: &[&Named]) {
    table(
        out,
        "| shape | its fields |\n",
        named.iter().map(|n| {
            let what = match &n.shape {
                Shape::Record(fields) | Shape::Open(fields) => fields_phrase(fields),
                other => phrase(other),
            };
            (format!("`{}`", n.name), format!("{what}: {}", n.doc))
        }),
    );
}

fn row(e: &EventDef) -> (String, String) {
    (format!("`{}`", e.name), data_cell(e))
}

/// A table of events, each with the API version that added it.
fn event_table<'a>(out: &mut String, head: &str, events: impl Iterator<Item = &'a EventDef>) {
    out.push_str(head);
    out.push_str("|---|---|---|\n");
    for e in events {
        let (name, data) = row(e);
        out.push_str(&format!(
            "| {name} | {} | {} |\n",
            data.replace('|', "\\|"),
            e.since.added_in()
        ));
    }
}

/// The spec's event tables for `game`, generated from the schema: Dereth's
/// (`docs/plugins/events.md`) are the events a plugin subscribes to, the shapes they share, the
/// events of the Lua API's own dispatch and the message stream's; Auberean's
/// (`docs/plugins/auberean.md`) are the shared events its hosts deliver, the game's own, the
/// notices and the shapes they share.
#[must_use]
pub fn spec_tables(game: Game) -> String {
    match game {
        Game::Dereth => dereth_tables(),
        Game::Auberean => auberean_tables(),
    }
}

fn dereth_tables() -> String {
    let mut s = String::new();
    event_table(
        &mut s,
        "| event | the table's fields | added in |\n",
        EVENTS.iter(),
    );
    s.push_str(
        "\nThe shapes several events share. Every table may carry fields a later API version \
         adds; a plugin keeps what it does not know.\n\n",
    );
    named_table(&mut s, NAMED);
    s.push_str(
        "\nThe events a plugin does not subscribe to, which reach it without: a Lua plugin hears \
         them through the Lua interface (its timers, its commands, its reload), a compiled or \
         socket plugin as events ([wasm.md](wasm.md), [remote.md](remote.md)).\n\n",
    );
    event_table(&mut s, "| event | its data | added in |\n", INTERNAL.iter());
    s.push_str("\nThe message stream's events ([the message stream](messages.md)):\n\n");
    event_table(&mut s, "| event | its data | added in |\n", STREAM.iter());
    s.push_str("\nAn Auberean host's events are in [auberean.md](auberean.md).\n");
    s
}

fn auberean_tables() -> String {
    let mut s = String::from("The events every game shares that an Auberean host delivers:\n\n");
    event_table(
        &mut s,
        "| event | the table's fields | added in |\n",
        auberean::SHARED.iter(),
    );
    s.push_str("\nAuberean's own:\n\n");
    event_table(
        &mut s,
        "| event | the table's fields | added in |\n",
        auberean::OWN.iter(),
    );
    s.push_str(
        "\n### What the panels hear\n\nWhat the player's scripts tell the game's panels reaches a \
         plugin as one event for each part of the game, after the frame's other events and in the \
         order told. Each event's table has `about` and `what`, a word saying what it says, and \
         that word's fields. A notice the client does not read is not told.\n\n",
    );
    event_table(
        &mut s,
        "| event | the table's fields | added in |\n",
        auberean::NOTICES.iter(),
    );
    s.push_str(
        "\nThe shapes several events share. Every table may carry fields a later API version \
         adds; a plugin keeps what it does not know.\n\n",
    );
    named_table(&mut s, auberean::NAMED);
    s.push_str(
        "\nThe events a plugin does not subscribe to (its commands, its timers, its reload) are \
         as in Dereth ([events.md](events.md)). Auberean has no message stream.\n",
    );
    s
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the schema's event table as data, and its checker; the testkit holds
    //! every event the host delivers to it).

    use super::{check, def, plain, Heard, EVENTS, INTERNAL, STREAM};
    use crate::event::{Event, LIFECYCLE};
    use crate::game::Game;
    use crate::value::Value;

    fn vital() -> Value {
        Value::map()
            .with("vital", "health")
            .with("current", 50)
            .with("max", 100)
            .with("previous", 60)
    }

    #[test]
    fn a_selection_change_always_says_who_made_it_and_names_a_plugin_only_when_one_did() {
        let selection = |source| {
            Value::map()
                .with("id", 7)
                .with("previous", Value::Nil)
                .with("source", source)
        };
        let e = |data| Event::new("world.selection_changed", data);
        assert!(check(Game::Dereth, &e(selection("mouse"))).is_empty());
        assert!(check(
            Game::Dereth,
            &e(selection("plugin").with("plugin", "example.macro"))
        )
        .is_empty());
        assert_eq!(
            check(Game::Dereth, &e(selection("gamepad"))),
            ["world.selection_changed: `data.source` is \"gamepad\", not one of the words the schema names"]
        );
        assert_eq!(
            check(
                Game::Dereth,
                &e(Value::map().with("id", 7).with("previous", Value::Nil))
            ),
            ["world.selection_changed: `data.source` is missing, and the schema says it is always there"]
        );
    }

    #[test]
    fn an_event_as_declared_passes_and_each_fault_names_the_event_and_the_field() {
        assert!(check(Game::Dereth, &Event::new("character.vital", vital())).is_empty());
        let extra = check(
            Game::Dereth,
            &Event::new("character.vital", vital().with("extra", 1)),
        );
        assert_eq!(
            extra,
            ["character.vital: `data.extra` is a field the schema does not declare"]
        );
        let wrong = check(
            Game::Dereth,
            &Event::new("character.vital", vital().with("current", 0.5)),
        );
        assert_eq!(
            wrong,
            ["character.vital: `data.current` is a number, where the schema says an integer"]
        );
        let word = check(
            Game::Dereth,
            &Event::new("character.vital", vital().with("vital", "luck")),
        );
        assert_eq!(
            word,
            ["character.vital: `data.vital` is \"luck\", not one of the words the schema names"]
        );
        let Value::Map(mut m) = vital() else {
            unreachable!()
        };
        m.remove("max");
        assert_eq!(
            check(Game::Dereth, &Event::new("character.vital", Value::Map(m))),
            ["character.vital: `data.max` is missing, and the schema says it is always there"]
        );
        assert_eq!(
            check(Game::Dereth, &Event::new("character.luck", Value::map())),
            ["character.luck: not one of Dereth's events"]
        );
    }

    #[test]
    fn a_field_only_sometimes_there_may_be_absent_and_one_that_may_be_nil_must_be_there() {
        let line = Value::map()
            .with("line", 0)
            .with("text", "hi")
            .with("kind", "speech")
            .with("type", 2)
            .with("window", 1)
            .with("prefix", Value::Nil);
        assert!(check(Game::Dereth, &Event::new("chat.line", line.clone())).is_empty());
        assert!(check(
            Game::Dereth,
            &Event::new("chat.line", line.clone().with("action", 4))
        )
        .is_empty());
        assert!(check(
            Game::Dereth,
            &Event::new("chat.line", line.clone().with("kind", 99))
        )
        .is_empty());
        let Value::Map(mut m) = line else {
            unreachable!()
        };
        m.remove("prefix");
        assert_eq!(
            check(Game::Dereth, &Event::new("chat.line", Value::Map(m))),
            ["chat.line: `data.prefix` is missing, and the schema says it is always there"]
        );
    }

    #[test]
    fn a_unions_fields_are_its_variants_and_nested_faults_name_their_path() {
        let place = Value::map()
            .with("cell", 1)
            .with("x", 1.0)
            .with("y", 2.0)
            .with("z", 0.0)
            .with("heading", 90.0);
        let walk = Value::map()
            .with("id", 3)
            .with("index", 1)
            .with("kind", "walk")
            .with("to", place.clone())
            .with("path", Value::List(vec![place.clone()]));
        assert!(check(Game::Dereth, &Event::new("nav.journey_leg", walk.clone())).is_empty());
        assert_eq!(
            check(
                Game::Dereth,
                &Event::new("nav.journey_leg", walk.clone().with("token", "t"))
            ),
            ["nav.journey_leg: `data.token` is a field the schema does not declare"]
        );
        assert_eq!(
            check(
                Game::Dereth,
                &Event::new(
                    "nav.journey_leg",
                    walk.clone()
                        .with("path", Value::List(vec![place.clone().with("x", "far")]))
                )
            ),
            ["nav.journey_leg: `data.path[1].x` is text, where the schema says a number"]
        );
        assert_eq!(
            check(Game::Dereth, &Event::new("nav.journey_leg", walk.with("kind", "swim"))),
            ["nav.journey_leg: `data.kind` is \"swim\", not one of the variants the schema names"]
        );
    }

    #[test]
    fn the_message_stream_is_one_shape_for_every_message_and_bytes_for_the_raw_ones() {
        let m = Value::map()
            .with("name", "Item_SetAppraiseInfo")
            .with("opcode", 0xC9)
            .with("dir", "received")
            .with("recipient", Value::Nil)
            .with("codec", "objects::ItemSetAppraiseInfo")
            .with("fields", Value::map().with("object", 5));
        assert!(check(
            Game::Dereth,
            &Event::new("messages.Item_SetAppraiseInfo", m.clone())
        )
        .is_empty());
        assert!(check(Game::Dereth, &Event::new("messages.any", m)).is_empty());
        assert!(check(
            Game::Dereth,
            &Event::new("messages.raw.sent", Value::Bytes(vec![1, 2]))
        )
        .is_empty());
        assert_eq!(
            def(Game::Dereth, "messages.raw.received").map(|d| d.name),
            Some("messages.raw.received")
        );
        assert_eq!(
            def(Game::Dereth, "messages.0x02CD").map(|d| d.name),
            Some("messages.<name>")
        );
        assert!(def(Game::Dereth, "messages.").is_none());
        assert!(check(Game::Dereth, &Event::new("plugin.unload", Value::Nil)).is_empty());
    }

    #[test]
    fn each_event_is_declared_once_and_the_lifecycle_events_are_among_them() {
        let mut seen = std::collections::BTreeSet::new();
        for e in EVENTS.iter().chain(INTERNAL).chain(STREAM) {
            assert!(seen.insert(e.name), "{} twice", e.name);
        }
        for name in LIFECYCLE {
            assert!(EVENTS.iter().any(|e| e.name == *name), "{name}");
        }
        assert!(INTERNAL.iter().all(|e| e.heard == Heard::Internal));
        assert!(EVENTS.iter().all(|e| e.heard != Heard::Internal));
        assert_eq!(plain("see [nav](nav.md#journeys), then"), "see nav, then");
    }
}
