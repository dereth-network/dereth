//! Auberean's events, as its hosts deliver them: the events every game shares that an Auberean
//! host delivers (some in shapes of its own), the game's own, and the notices its panels hear.
//!
//! An object of the game is named by its id as text, `0x` and sixteen hex digits: the game's ids
//! are 64 bits wide, more than a plugin's number holds exactly. A name the game gives only as a
//! reference to its string tables comes as `<field>_ref` in place of `<field>` ([`TEXT_REF`]).

use super::{
    f, own, some, v, EventDef, Field, Heard, Named, Shape, Union, ACTION_COMPLETED, BOOL,
    CONTEXT_BEGIN, CONTEXT_END, ID, INT, NUM, OPT_INT, OPT_STR, PLUGIN_LOADED, SERVICE_CALL, STR,
    UI_CLICKED, UI_CLOSED, UI_OPENED,
};
use crate::version::ApiVersion;

/// An object, by its id as text.
const OBJ: Shape = Shape::Str;
/// An object by its id as text, or nil for none.
const OPT_OBJ: Shape = Shape::Opt(&Shape::Str);
const REF: Shape = Shape::Named(&TEXT_REF);

const VITALS: &[&str] = &[
    "health",
    "vigor",
    "experience",
    "focus",
    "health_taken",
    "vigor_taken",
];
const CHANGES: &[&str] = &["all", "added", "removed", "failed", "under_way"];
const CONFLICTS: &[&str] = &[
    "peace",
    "controlled",
    "kingdom_against_kingdom",
    "free_for_all",
    "kingdom_against_kingdom_anywhere",
];
const PET_MODES: &[&str] = &[
    "aggressive",
    "opportunistic",
    "courageous",
    "protective",
    "assisting",
    "defensive",
    "supporting",
    "cooperative",
    "idle",
];
/// A change to a list, as a word, or its number when it has none.
const CHANGE: Shape = Shape::Either(&[Shape::Words(CHANGES), Shape::Int]);

/// A name the game gives only as a reference to its string tables.
pub const TEXT_REF: Named = Named {
    name: "text_ref",
    doc: "a name the game gives only as a reference to its string tables, in place of the text",
    shape: Shape::Record(&[f("string", INT, ""), f("table", INT, "")]),
};

/// A fellow of the player's fellowship.
#[rustfmt::skip]
pub const FELLOW: Named = Named {
    name: "fellow",
    doc: "a fellow of the player's fellowship, as `game.social` gives one",
    shape: Shape::Record(&[
        f("id", OBJ, ""),
        some("name", STR, ""),
        some("name_ref", REF, ""),
        f("level", INT, ""),
        f("health", INT, ""),
        f("max_health", INT, ""),
        f("vigor", INT, ""),
        f("max_vigor", INT, ""),
        f("health_taken", INT, "what players took of the health"),
        f("vigor_taken", INT, "what players took of the vigor"),
        f("cell", INT, "where the fellow is"),
    ]),
};

/// The player's fellowship.
#[rustfmt::skip]
pub const FELLOWSHIP: Named = Named {
    name: "fellowship",
    doc: "the player's fellowship, as `game.social` gives it",
    shape: Shape::Record(&[
        f("name", STR, ""),
        f("leader", OPT_OBJ, ""),
        f("share_experience", BOOL, ""),
        f("looting", INT, ""),
        f("fellows", Shape::List(&Shape::Named(&FELLOW)), "in the order they joined"),
    ]),
};

/// A member of an allegiance.
#[rustfmt::skip]
pub const MEMBER: Named = Named {
    name: "member",
    doc: "a member of an allegiance",
    shape: Shape::Record(&[
        f("id", OPT_OBJ, "nil for none"),
        some("name", STR, ""),
        some("name_ref", REF, ""),
        some("title", STR, ""),
        some("title_ref", REF, ""),
        f("online", BOOL, ""),
        f("level", INT, ""),
        f("rank", INT, ""),
        f("officer", BOOL, ""),
        f("faction", INT, ""),
        f("species", INT, ""),
        f("gender", INT, ""),
        f("experience_passed", INT, ""),
    ]),
};

const MEMBER_S: Shape = Shape::Named(&MEMBER);

/// The player's allegiance.
#[rustfmt::skip]
pub const ALLEGIANCE: Named = Named {
    name: "allegiance",
    doc: "the player's allegiance, as `game.social` gives it",
    shape: Shape::Record(&[
        some("name", STR, ""),
        some("name_ref", REF, ""),
        some("message", STR, "of the day"),
        some("message_ref", REF, ""),
        f("faction", INT, ""),
        f("total", INT, "how many it has"),
        f("officers", Shape::List(&OBJ), ""),
        f("monarch", MEMBER_S, ""),
        f("patron", MEMBER_S, ""),
        f("member", MEMBER_S, "the player"),
        f("vassals", Shape::List(&MEMBER_S), ""),
    ]),
};

/// A friend of the player's.
pub const FRIEND: Named = Named {
    name: "friend",
    doc: "a friend of the player's",
    shape: Shape::Record(&[
        f("name", STR, ""),
        f("location", STR, ""),
        f("mode", INT, "0 offline, 1 available, 2 away, 4 busy"),
    ]),
};

/// What an examination asks about.
#[rustfmt::skip]
pub const EXAMINATION_REQUEST: Named = Named {
    name: "examination_request",
    doc: "what an examination asks about",
    shape: Shape::Record(&[
        f("kind", INT, ""),
        f("object", OPT_OBJ, ""),
        f("tabs", INT, ""),
        f("data_enum", INT, ""),
        f("data_id", INT, ""),
    ]),
};

const ICON_LAYER: Shape = Shape::Record(&[f("picture", INT, ""), f("color", INT, "")]);

/// The fields of a line of an examination, with `effect` as `effect` is.
#[rustfmt::skip]
const fn line_fields(effect: Shape, effect_doc: &'static str) -> [Field; 9] {
    [
        f("kind", INT, ""),
        f("tabs", INT, ""),
        f("appearance", INT, ""),
        f("value", INT, ""),
        f("time", NUM, ""),
        some("text", STR, ""),
        some("text_ref", REF, ""),
        f("icon", Shape::List(&ICON_LAYER), "its layers"),
        f("effect", effect, effect_doc),
    ]
}

const LINE_FIELDS: [Field; 9] = line_fields(
    Shape::List(&Shape::Named(&EFFECT_LINE)),
    "an effect's own lines",
);
const EFFECT_LINE_FIELDS: [Field; 9] =
    line_fields(Shape::List(&Shape::Any), "lines of its own, as these are");

/// A line of an examination.
pub const EXAMINATION_LINE: Named = Named {
    name: "examination_line",
    doc: "a line of an examination",
    shape: Shape::Record(&LINE_FIELDS),
};

/// A line of an effect's, within a line of an examination.
pub const EFFECT_LINE: Named = Named {
    name: "effect_line",
    doc: "an effect's own line, within a line of an examination",
    shape: Shape::Record(&EFFECT_LINE_FIELDS),
};

/// One thing a store sells.
#[rustfmt::skip]
pub const SALE: Named = Named {
    name: "sale",
    doc: "one thing a store sells",
    shape: Shape::Record(&[
        f("item", OPT_OBJ, ""),
        f("item_data", INT, ""),
        f("icon", INT, ""),
        some("description", STR, ""),
        some("description_ref", REF, ""),
        some("cost_description", STR, ""),
        some("cost_description_ref", REF, ""),
        f("cost_icon", INT, ""),
        f("cost_quantity", NUM, ""),
        f("stock", INT, ""),
        f("ordinal", INT, ""),
        f("state", INT, ""),
    ]),
};

/// A store.
#[rustfmt::skip]
pub const STORE: Named = Named {
    name: "store",
    doc: "a store",
    shape: Shape::Record(&[
        f("id", INT, ""),
        some("name", STR, ""),
        some("name_ref", REF, ""),
        some("description", STR, ""),
        some("description_ref", REF, ""),
        some("sorter", STR, ""),
        some("sorter_ref", REF, ""),
        f("portrait", INT, ""),
        f("position", INT, ""),
        f("size", INT, ""),
        f("sales", Shape::List(&Shape::Named(&SALE)), ""),
    ]),
};

const OPT_STORE: Shape = Shape::Opt(&Shape::Named(&STORE));

/// A quest of the player's.
#[rustfmt::skip]
pub const QUEST: Named = Named {
    name: "quest",
    doc: "a quest of the player's, as `game.journal` gives one",
    shape: Shape::Record(&[
        f("id", INT, ""),
        some("name", STR, ""),
        some("name_ref", REF, ""),
        some("description", STR, ""),
        some("description_ref", REF, ""),
        some("journal", STR, ""),
        some("journal_ref", REF, ""),
        f("status", INT, ""),
        f("challenge", INT, "-999: any level"),
        f("given", NUM, "when, in game seconds"),
        f("maxed_out", BOOL, ""),
        f("seconds_remaining", INT, ""),
        f("cancellable", BOOL, ""),
    ]),
};

/// A scene the game plays.
#[rustfmt::skip]
pub const SCENE: Named = Named {
    name: "scene",
    doc: "a scene the game plays",
    shape: Shape::Record(&[
        f("id", INT, ""),
        f("playable", BOOL, ""),
        f("keyframes", Shape::List(&Shape::Record(&[
            f("picture", OPT_INT, ""),
            f("music", OPT_INT, ""),
            f("voice", OPT_INT, ""),
            some("subtitle", STR, ""),
            some("subtitle_ref", REF, ""),
            f("seconds", Shape::Opt(&NUM), ""),
        ])), ""),
    ]),
};

const SCENES: Shape = Shape::Opt(&Shape::List(&Shape::Named(&SCENE)));

/// The shapes Auberean's events share, in the order the spec lists them.
pub const NAMED: &[&Named] = &[
    &TEXT_REF,
    &FELLOW,
    &FELLOWSHIP,
    &MEMBER,
    &ALLEGIANCE,
    &FRIEND,
    &EXAMINATION_REQUEST,
    &EXAMINATION_LINE,
    &EFFECT_LINE,
    &SALE,
    &STORE,
    &QUEST,
    &SCENE,
];

const fn ev(name: &'static str, fields: &'static [Field], doc: &'static str) -> EventDef {
    EventDef {
        name,
        doc,
        data: Shape::Record(fields),
        heard: Heard::Subscribed,
        since: ApiVersion::FIRST_RELEASED,
    }
}

const ABOUT: Field = f(
    "about",
    OPT_OBJ,
    "the object the notice is about; nil when it is for every panel",
);

/// A part of the game's notices: `about`, and what it says as the word `what` with its fields.
const fn notice(name: &'static str, u: &'static Union) -> EventDef {
    EventDef {
        name,
        doc: "",
        data: Shape::Union(u),
        heard: Heard::Subscribed,
        since: ApiVersion::FIRST_RELEASED,
    }
}

const fn said(variants: &'static [super::Variant]) -> Union {
    Union {
        tag: "what",
        common: &[ABOUT],
        variants,
    }
}

const FELLOW_ID: Field = f("fellow", OBJ, "");
const NAME: Field = some("name", STR, "");
const NAME_REF: Field = some("name_ref", REF, "");

#[rustfmt::skip]
const PLAYER: Union = said(&[
    v("vital", &[
        f("vital", Shape::Either(&[Shape::Words(VITALS), Shape::Int]), "which, or its number when it has no word"),
        f("current", INT, ""),
        f("max", INT, ""),
    ], ""),
    v("hero", &[f("hero", BOOL, ""), f("focus", INT, ""), f("max_focus", INT, "")], ""),
    v("vitae", &[f("kept", NUM, ""), f("regained", NUM, ""), f("experience", NUM, "")], ""),
    v("conflict", &[f("conflict", Shape::Opt(&Shape::Words(CONFLICTS)), "as `game.social` names it; nil for one it has no word for")], ""),
    v("death", &[f("dead", BOOL, "")], ""),
    v("mounted", &[f("mounted", BOOL, "")], ""),
    v("effects_changed", &[], ""),
    v("pulse_missed", &[f("effect", INT, "")], ""),
    v("options_read", &[f("options", OPT_INT, "the yes-or-no options' bits, when known")], ""),
    v("options_changed", &[f("options", OPT_INT, "the yes-or-no options' bits, when known")], ""),
]);

#[rustfmt::skip]
const SELECTION: Union = said(&[
    v("changed", &[f("selected", OPT_OBJ, "nil for nothing")], ""),
    v("selectable", &[f("selectable", BOOL, "")], ""),
    v("vitals", &[
        some("kind", INT, ""),
        some("health", INT, ""),
        some("max_health", INT, ""),
        some("health_taken", INT, ""),
        some("vigor", INT, ""),
        some("max_vigor", INT, ""),
        some("vigor_taken", INT, ""),
    ], "none of the fields when the selection has no vitals"),
    v("targeting", &[f("waiting", BOOL, "an item waits for its target")], ""),
]);

#[rustfmt::skip]
const EXAMINATION: Union = said(&[
    v("profile", &[
        some("request", Shape::Named(&EXAMINATION_REQUEST), ""),
        some("tabs", INT, ""),
        some("lines", Shape::List(&Shape::Named(&EXAMINATION_LINE)), ""),
    ], "none of the fields when there is no profile"),
    v("request_changed", &[f("request", Shape::Opt(&Shape::Named(&EXAMINATION_REQUEST)), "")], ""),
    v("open", &[], ""),
]);

#[rustfmt::skip]
const CHAT: Union = said(&[
    v("start_tell", &[some("to", STR, ""), some("to_ref", REF, "")], ""),
    v("settings_read", &[], ""),
]);

#[rustfmt::skip]
const DIALOG: Union = said(&[
    v("message", &[some("text", STR, ""), some("text_ref", REF, ""), f("at_once", BOOL, "")], ""),
    v("resurrection_offered", &[some("by", STR, ""), some("by_ref", REF, "")], ""),
    v("effect_question", &[
        f("target", OPT_OBJ, ""),
        f("source", OPT_OBJ, ""),
        f("effect", INT, ""),
        some("question", STR, ""),
        some("question_ref", REF, ""),
    ], ""),
]);

#[rustfmt::skip]
const WORLD: Union = said(&[
    v("look_changed", &[], ""),
    v("item_changed", &[], ""),
    v("damage", &[
        some("text", STR, ""),
        some("color", Shape::List(&NUM), "red, green, blue and alpha"),
        some("seconds", NUM, ""),
        some("scale", NUM, ""),
    ], "none of the fields when there is no text"),
]);

#[rustfmt::skip]
const COMBAT: Union = said(&[
    v("attacking", &[f("attacking", BOOL, "")], ""),
    v("special_asked", &[f("skill", INT, ""), f("special", INT, "")], ""),
    v("special_started", &[f("special", INT, "")], ""),
    v("special_ended", &[f("special", INT, "")], ""),
    v("special_toggled", &[f("skill", INT, ""), f("on", BOOL, "")], ""),
]);

#[rustfmt::skip]
const SKILLS: Union = said(&[
    v("changed", &[f("skill", INT, "")], ""),
    v("points", &[
        f("experience", INT, ""),
        f("credits", INT, ""),
        f("hero_credits", INT, ""),
        f("whole", BOOL, ""),
    ], ""),
    v("reset_times", &[], ""),
]);

#[rustfmt::skip]
const SHORTCUTS: Union = said(&[
    v("reloaded", &[], ""),
    v("recipe_gone", &[f("recipe", INT, "")], ""),
]);

#[rustfmt::skip]
const INVENTORY: Union = said(&[
    v("worn", &[f("change", CHANGE, ""), f("item", OPT_OBJ, ""), f("location", INT, "")], ""),
    v("contents", &[
        f("container", OPT_OBJ, ""),
        f("change", CHANGE, ""),
        f("item", OPT_OBJ, ""),
        f("slot", INT, ""),
    ], ""),
    v("container_state", &[f("container", OPT_OBJ, ""), f("open", BOOL, ""), f("state", INT, "")], ""),
    v("pack_changed", &[], ""),
    v("money", &[f("amount", INT, "")], ""),
]);

#[rustfmt::skip]
const FELLOWSHIP_NOTICE: Union = said(&[
    v("changed", &[f("fellowship", Shape::Opt(&Shape::Named(&FELLOWSHIP)), "nil while in none")], ""),
    v("cleared", &[], ""),
    v("fellow", &[FELLOW_ID, f("record", Shape::Opt(&Shape::Named(&FELLOW)), "")], ""),
    v("fellow_gone", &[FELLOW_ID], ""),
    v("level", &[FELLOW_ID, f("level", INT, "")], ""),
    v("health", &[FELLOW_ID, f("health", INT, ""), f("taken", INT, "what players took")], ""),
    v("max_health", &[FELLOW_ID, f("max", INT, "")], ""),
    v("vigor", &[FELLOW_ID, f("vigor", INT, ""), f("taken", INT, "what players took")], ""),
    v("max_vigor", &[FELLOW_ID, f("max", INT, "")], ""),
    v("leader", &[f("leader", OPT_OBJ, "")], ""),
    v("cell", &[FELLOW_ID, f("cell", INT, "")], ""),
    v("offered", &[
        f("leader", OBJ, ""),
        some("leader_name", STR, ""),
        some("leader_name_ref", REF, ""),
        some("fellowship", STR, ""),
        some("fellowship_ref", REF, ""),
    ], ""),
    v("offer_expired", &[f("leader", OBJ, "")], ""),
]);

#[rustfmt::skip]
const ALLEGIANCE_NOTICE: Union = said(&[
    v("changed", &[f("allegiance", Shape::Opt(&Shape::Named(&ALLEGIANCE)), "nil for none")], ""),
    v("oath_offered", &[f("vassal", OBJ, ""), NAME, NAME_REF], ""),
    v("oath_answered", &[f("patron", OBJ, ""), f("answer", INT, "")], ""),
]);

#[rustfmt::skip]
const FRIENDS: Union = said(&[
    v("list", &[f("friends", Shape::List(&Shape::Named(&FRIEND)), "")], ""),
    v("added", &[NAME, NAME_REF], ""),
    v("removed", &[NAME, NAME_REF], ""),
    v("state", &[f("friend", Shape::Opt(&Shape::Named(&FRIEND)), "")], ""),
    v("own_state", &[f("mode", INT, "")], ""),
]);

#[rustfmt::skip]
const TRADE: Union = said(&[
    v("registered", &[
        f("asker", OBJ, ""),
        f("asked", OBJ, ""),
        some("partner", STR, ""),
        some("partner_ref", REF, ""),
    ], ""),
    v("opened", &[], ""),
    v("closed", &[f("by", OPT_OBJ, ""), f("reason", INT, "")], ""),
    v("accepted", &[f("by", OPT_OBJ, "")], ""),
    v("declined", &[f("by", OPT_OBJ, "")], ""),
    v("emptied", &[], ""),
    v("acceptance_cleared", &[], ""),
    v("offered", &[f("by", OPT_OBJ, ""), f("item", OPT_OBJ, ""), f("quantity", INT, "")], ""),
    v("withdrawn", &[f("by", OPT_OBJ, ""), f("item", OPT_OBJ, "")], ""),
]);

const PET_ID: Field = f("pet", OBJ, "");
const PET_MODE: Field = f(
    "mode",
    Shape::Opt(&Shape::Words(PET_MODES)),
    "nil for one it has no word for",
);

#[rustfmt::skip]
const PET: Union = said(&[
    v("added", &[PET_ID, NAME, NAME_REF, f("icon", INT, ""), PET_MODE], ""),
    v("removed", &[PET_ID], ""),
    v("named", &[PET_ID, NAME, NAME_REF], ""),
    v("mode", &[PET_ID, PET_MODE], ""),
    v("attacked", &[PET_ID], ""),
]);

#[rustfmt::skip]
const MAP: Union = said(&[
    v("marker_added", &[
        f("kind", INT, ""),
        f("object", OPT_OBJ, ""),
        f("cell", INT, ""),
        f("picture", INT, ""),
        some("label", STR, ""),
        some("label_ref", REF, ""),
    ], ""),
    v("marker_removed", &[f("kind", INT, ""), f("object", OPT_OBJ, "")], ""),
    v("markers_cleared", &[f("kind", INT, "")], ""),
]);

const SHOP: &[Field] = &[f("store", OPT_STORE, "")];

#[rustfmt::skip]
const STORE_NOTICE: Union = said(&[
    v("catalog", &[
        some("header", STR, ""),
        some("header_ref", REF, ""),
        f("shops", Shape::List(&Shape::Named(&STORE)), ""),
    ], ""),
    v("catalog_left", &[], ""),
    v("shown", SHOP, ""),
    v("changed", SHOP, ""),
    v("stock", &[f("item", OPT_OBJ, ""), f("stock", INT, "")], ""),
    v("left", &[], ""),
    v("purchase", &[
        some("product", STR, ""),
        some("product_ref", REF, ""),
        f("quantity", INT, ""),
        some("cost", STR, ""),
        some("cost_ref", REF, ""),
        f("cost_quantity", INT, ""),
    ], ""),
    v("consignments", SHOP, ""),
    v("consignments_changed", SHOP, ""),
    v("consignments_left", &[], ""),
    v("sale_waiting", &[f("waiting", BOOL, "")], ""),
]);

#[rustfmt::skip]
const CRAFT: Union = said(&[
    v("panel_changed", &[], ""),
    v("ingredient_added", &[
        f("recipe", INT, ""),
        f("slot", INT, ""),
        f("item", OPT_OBJ, ""),
        f("amount", INT, ""),
        f("error", INT, ""),
    ], ""),
    v("made", &[f("recipe", INT, ""), f("error", INT, "")], ""),
    v("open", &[f("recipe", INT, "")], ""),
    v("skill_changed", &[f("skill", INT, "")], ""),
]);

#[rustfmt::skip]
const QUEST_NOTICE: Union = said(&[
    v("journal", &[
        f("change", INT, ""),
        f("quest", Shape::Opt(&Shape::Named(&QUEST)), ""),
        f("all", Shape::Opt(&Shape::List(&Shape::Named(&QUEST))), "every quest, when the whole list was read again"),
    ], ""),
    v("acts", &[f("change", INT, ""), f("act", INT, "")], ""),
    v("scenes", &[f("scenes", SCENES, "")], ""),
]);

#[rustfmt::skip]
const BOOK: Union = said(&[
    v("open", &[
        f("controls", BOOL, ""),
        f("look", INT, ""),
        some("title", STR, ""),
        some("title_ref", REF, ""),
        some("text", STR, ""),
        some("text_ref", REF, ""),
        f("picture", INT, ""),
    ], ""),
]);

#[rustfmt::skip]
const INTERFACE: Union = said(&[
    v("through_portal", &[f("inside", BOOL, "")], ""),
    v("portal_scene", &[f("playing", BOOL, ""), f("scenes", SCENES, "")], ""),
    v("save_layout", &[NAME, NAME_REF], ""),
    v("load_layout", &[NAME, NAME_REF], ""),
    v("chat_service_lost", &[], ""),
    v("chat_service_ticket", &[f("taken", BOOL, "")], ""),
]);

/// The events every game shares that an Auberean host delivers, in the order the spec lists them.
#[rustfmt::skip]
pub const SHARED: &[EventDef] = &[
    ev("session.pregame", &[
        f("characters", Shape::List(&Shape::Record(&[f("id", OBJ, ""), f("name", STR, "")])), "the account's characters"),
        f("world", OPT_STR, ""),
        f("account", OPT_STR, ""),
    ], "the account's characters are listed"),
    ev("session.login", &[
        f("id", OPT_OBJ, "the character, when the host knows which"),
        f("character", OPT_STR, "its name, when the host knows it"),
    ], "entering the world"),
    ev("session.login_failed", &[
        f("code", INT, "the server's reason"),
        f("reason", Shape::Words(&["character_in_world", "booted", "refused"]), ""),
    ], ""),
    ev("session.enter_world", &[f("id", OPT_OBJ, "the character")], "the character is in the world"),
    ev("session.logout", &[], "back at the character list from the world"),
    ev("session.disconnect", &[], "the connection ended"),
    ev("chat.line", &[
        f("text", STR, "the line as the chat window shows it, without the line break that ends it"),
        f("kind", INT, "the kind of text; each chat window shows some kinds"),
        f("about", OPT_OBJ, "the object it is about"),
    ], ""),
    UI_CLICKED,
    UI_OPENED,
    UI_CLOSED,
    ACTION_COMPLETED,
    own("action.failed", &[
        ID,
        f("action", STR, ""),
        f("reason", STR, "see [actions](actions.md#how-an-action-ends)"),
    ], ""),
    SERVICE_CALL,
    PLUGIN_LOADED,
    CONTEXT_BEGIN,
    CONTEXT_END,
];

/// Auberean's own events, in the order the spec lists them.
#[rustfmt::skip]
pub const OWN: &[EventDef] = &[
    ev("chat.said", &[f("speaker", OPT_OBJ, "nil when the server named no one"), f("text", STR, "")], "someone nearby said something"),
    ev("chat.told", &[f("teller", OBJ, ""), f("name", STR, ""), f("text", STR, "")], "a tell to the player"),
    ev("social.recruitment_offered", &[
        f("leader", OBJ, ""),
        f("leader_name", STR, ""),
        f("fellowship", STR, ""),
    ], "a place in a fellowship is offered"),
    ev("social.oath_offered", &[f("vassal", OBJ, ""), f("name", STR, "")], "another player offers their oath"),
    ev("trade.registered", &[
        f("asker", OBJ, ""),
        f("asked", OBJ, ""),
        f("partner", STR, "the other side's name"),
    ], "a trade was set up"),
    ev("trade.opened", &[], "the trade window opened on both sides"),
    ev("trade.accepted", &[f("by", OBJ, "")], "one side accepted the trade as it stands"),
    ev("effects.added", &[f("effect", INT, "by its number")], "an effect was put on the player"),
    ev("effects.removed", &[f("effect", INT, "")], "an effect was taken off the player"),
    ev("craft.done", &[
        f("recipe", INT, ""),
        f("error", INT, "0: it went"),
        f("shown", BOOL, ""),
    ], "the server answered a making"),
];

/// What the player's scripts tell the game's panels, one event for each part of the game, in the
/// order the spec lists them.
pub const NOTICES: &[EventDef] = &[
    notice("notice.player", &PLAYER),
    notice("notice.selection", &SELECTION),
    notice("notice.examination", &EXAMINATION),
    notice("notice.chat", &CHAT),
    notice("notice.dialog", &DIALOG),
    notice("notice.world", &WORLD),
    notice("notice.combat", &COMBAT),
    notice("notice.skills", &SKILLS),
    notice("notice.shortcuts", &SHORTCUTS),
    notice("notice.inventory", &INVENTORY),
    notice("notice.fellowship", &FELLOWSHIP_NOTICE),
    notice("notice.allegiance", &ALLEGIANCE_NOTICE),
    notice("notice.friends", &FRIENDS),
    notice("notice.trade", &TRADE),
    notice("notice.pet", &PET),
    notice("notice.map", &MAP),
    notice("notice.store", &STORE_NOTICE),
    notice("notice.craft", &CRAFT),
    notice("notice.quest", &QUEST_NOTICE),
    notice("notice.book", &BOOK),
    notice("notice.interface", &INTERFACE),
];

/// Every event an Auberean plugin subscribes to: the shared ones, the game's own, the notices.
pub fn events() -> impl Iterator<Item = &'static EventDef> {
    SHARED.iter().chain(OWN).chain(NOTICES)
}
