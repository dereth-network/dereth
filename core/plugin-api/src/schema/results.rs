//! What an operation answers, where its result is a value ([`Ty::Value`](super::Ty::Value)): the
//! shape of that value, in the same terms as the events' data ([`Shape`]). The operation's
//! [`result`](super::Op::result) stays the type at the boundary (JSON text across the WIT
//! boundary, a table in Lua); its shape here says what the value holds. The frames' JSON Schema,
//! the WIT records, the Luau types and the operations' reference are generated from this table,
//! and [`check`] holds what the host answered to it.
//!
//! Dereth's operations are declared here, those whose answer is built the same way every time; an
//! operation not here answers a value the schema does not describe (a field of the caller's
//! choosing, what the plugin stored, a parsed file). An Auberean host's are not declared yet.

use super::events::{
    check_shape, f, some, Field, Named, Shape, Union, Variant, BOOL, INT, INTS, NUM, OPT_INT,
    OPT_STR, PLACE, RULES, SESSION, STR,
};
use crate::game::Game;
use crate::value::Value;

/// One operation's declared result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpResult {
    /// The operation, `namespace.name`.
    pub op: &'static str,
    pub shape: Shape,
}

const fn r(op: &'static str, shape: Shape) -> OpResult {
    OpResult { op, shape }
}

const OPT_NUM: Shape = Shape::Opt(&NUM);
const STRS: Shape = Shape::List(&STR);

/// A spell of the spell table.
#[rustfmt::skip]
pub const SPELL: Named = Named {
    name: "spell",
    doc: "a spell of the spell table, as `magic.spell` gives it",
    shape: Shape::Record(&[
        f("id", INT, ""),
        f("name", STR, ""),
        f("icon", OPT_INT, "the spell's icon in the game's data"),
        f("known", BOOL, "the character knows it"),
        f("school", INT, "1 War, 2 Life, 3 Item, 4 Creature, 5 Void"),
        f("level", INT, ""),
        f("category", OPT_INT, "the spell table's category, which its levels and its higher namesakes share"),
        f("description", OPT_STR, ""),
        f("difficulty", OPT_INT, "the skill the spell is pitched at"),
        f("mana", OPT_INT, "its base mana cost"),
        f("range", OPT_NUM, "meters at the character's current skill"),
        f("duration", OPT_NUM, "seconds; nil for a spell that does not run out"),
        f("beneficial", BOOL, "the spell table marks this spell beneficial"),
    ]),
};

/// What a key given to a target would be taken from: an action by its name, or a plugin's command.
const BINDING_HOLDER: Shape = Shape::Either(&[
    STR,
    Shape::Record(&[
        f("command", STR, "the command line, as typed after the `/`"),
        f("plugin", STR, "the plugin whose command it is"),
    ]),
]);

/// `bindings.check`'s answer.
#[rustfmt::skip]
const BINDING_CHECK: Union = Union {
    tag: "state",
    common: &[],
    variants: &[
        Variant { word: "free", doc: "no action and no command has the key", fields: &[] },
        Variant { word: "unchanged", doc: "the target has the key already", fields: &[] },
        Variant { word: "taken", doc: "", fields: &[
            f("from", Shape::List(&BINDING_HOLDER), "what has the key now, and would lose it"),
        ] },
        Variant { word: "refused", doc: "", fields: &[
            f("from", Shape::List(&BINDING_HOLDER), "what has the key now; one of them is the game's own and keeps it"),
        ] },
    ],
};

/// A row of the open vendor's lists.
#[rustfmt::skip]
pub const VENDOR_ROW: Named = Named {
    name: "vendor_row",
    doc: "a row of the open vendor's stock or of a basket, as `vendor.info` gives it",
    shape: Shape::Record(&[
        f("id", INT, "the item"),
        f("name", STR, ""),
        f("price", INT, "the vendor's price for a stock or a buy basket row; what it pays for a sell basket row"),
        f("amount", INT, "-1 for a stock without end"),
        some("unlimited", BOOL, "a stock row: it sells without end"),
        some("wcid", INT, "a stock row: its kind"),
        some("icon", INT, "a stock row"),
        some("type", INT, "a stock row: its item type"),
        some("stack", INT, "a stock row: how many one row of it holds"),
        some("max_stack", INT, "a stock row"),
        some("value", INT, "a stock row: the whole stack's"),
        some("burden", INT, "a stock row"),
        some("pack_slot", BOOL, "a stock row: it takes a pack's place (a pack or a focus)"),
    ]),
};

/// A contract the character holds.
#[rustfmt::skip]
pub const QUEST: Named = Named {
    name: "quest",
    doc: "a contract the character holds, as `quests.get` gives it",
    shape: Shape::Record(&[
        f("id", INT, "the contract's number"),
        f("stage", INT, "as the server gives it: 1 not taken, 2 under way, 3 done, 4 and up under way at step `stage - 4`"),
        f("state", Shape::Words(&["available", "in_progress", "waiting", "done", "other"]),
          "`available`: it can be taken, or done again; `in_progress`; `waiting`: done, until `ready_at`; `done`: done and not to be repeated; `other`: a stage the game names nothing for"),
        f("step", OPT_INT, "`stage - 4`, for a stage of 4 and up"),
        f("ready_in", OPT_NUM, "seconds until it can be done again; nil when no repeat timer runs"),
        f("ready_at", OPT_INT, "when it can be done again, on the game's clock (`time.unix`); nil with `ready_in`"),
        f("timer_left", OPT_NUM, "seconds left on the contract's own timer; nil when none runs"),
        f("timer_ends_at", OPT_INT, "when that timer runs out, on the game's clock; nil with `timer_left`"),
        f("name", OPT_STR, "the game's name for it; nil when this host has no record of the contract"),
        f("description", OPT_STR, ""),
        f("status", OPT_STR, "the progress line the game's quest panel shows: `Available`, `In Progress`, `Done`, `Done (… to Repeat)`, or a step's own words"),
        f("contact", OPT_STR, "whom to see: the one who ends it while it is under way, else the one who starts it"),
        some("contact_place", Shape::Named(&PLACE), "where the contact stands, when the game says"),
        some("area_place", Shape::Named(&PLACE), "where the quest takes place, when the game says"),
    ]),
};

/// A quest flag the server lists for the character.
#[rustfmt::skip]
pub const QUEST_FLAG: Named = Named {
    name: "quest_flag",
    doc: "a quest flag the server lists for the character, as `quests.flags` gives it",
    shape: Shape::Record(&[
        f("name", STR, "its name, as the server gives it"),
        f("solves", INT, "how many times the character has solved it"),
        f("last_solved", INT, "when it last did, in Unix seconds"),
        f("message", OPT_STR, "the server's text for it; nil when the server gives none"),
        f("max_solves", OPT_INT, "the most times it can be solved, -1 for no limit; nil when the server gives none"),
        f("delay", OPT_INT, "the seconds between solves; nil when the server gives none"),
        f("ready_at", OPT_INT, "when it can be solved again, in Unix seconds; nil when it never can (solved as many times as it may be)"),
    ]),
};

/// What the server said of the character's quest flags.
#[rustfmt::skip]
const QUEST_FLAGS: Union = Union {
    tag: "state",
    common: &[],
    variants: &[
        Variant { word: "shared", doc: "the server's list", fields: &[
            f("flags", Shape::List(&Shape::Named(&QUEST_FLAG)), "by name"),
            f("read_at", INT, "when the list was read, in Unix seconds"),
        ] },
        Variant { word: "unavailable", doc: "the server does not share its list", fields: &[
            f("why", Shape::Words(&["not_enabled", "no_answer"]), "`not_enabled`: the server says so; `no_answer`: it answered nothing"),
        ] },
    ],
};

/// The shapes several results share, in the order the reference lists them.
pub const NAMED: &[&Named] = &[&SPELL, &VENDOR_ROW, &QUEST, &QUEST_FLAG];

const VENDOR_ROWS: Shape = Shape::List(&Shape::Named(&VENDOR_ROW));

/// The results of the operations that the schema declares, in the order of the operations.
#[rustfmt::skip]
pub const RESULTS: &[OpResult] = &[
    r("player.int", OPT_INT),
    r("object.distance", OPT_NUM),
    r("object.int", OPT_INT),
    r("object.float", OPT_NUM),
    r("object.string", OPT_STR),
    r("object.bool", Shape::Opt(&BOOL)),
    r("object.int64", OPT_INT),
    r("object.did", OPT_INT),
    r("object.iid", OPT_INT),
    r("object.health", Shape::Opt(&Shape::Record(&[
        some("current", INT, "when the host knows the whole figures"),
        some("max", INT, ""),
        f("fraction", OPT_NUM, "0 to 1; nil when `max` is 0"),
    ]))),
    r("inventory.items", INTS),
    r("inventory.open_container", OPT_INT),
    r("inventory.free_slots", OPT_INT),
    r("inventory.packs", Shape::Opt(&Shape::List(&Shape::Record(&[
        f("id", INT, ""),
        f("name", STR, ""),
        f("capacity", INT, "the items it holds"),
        f("used", INT, "the items in it"),
    ])))),
    r("vendor.info", Shape::Opt(&Shape::Record(&[
        f("id", INT, "the vendor"),
        f("name", OPT_STR, "the vendor's name"),
        f("buy_rate", NUM, "what it pays, as a multiple of an item's value"),
        f("sell_rate", NUM, "what it charges, as a multiple of an item's value"),
        f("currency", Shape::Opt(&Shape::Record(&[
            f("wcid", INT, "the item it takes as payment"),
            f("name", STR, ""),
            f("server_count", INT, "the count of it the vendor's list last told"),
        ])), "nil when it deals in pyreals"),
        f("money", INT, "what the client lets the character spend there"),
        f("buys", Shape::Record(&[
            f("types", INT, "the item type mask it buys"),
            f("min_value", OPT_INT, "nil: no limit"),
            f("max_value", OPT_INT, "nil: no limit"),
            f("magic", BOOL, "it buys magic items"),
        ]), "what it buys"),
        f("stock", VENDOR_ROWS, "what it sells"),
        f("buy_list", VENDOR_ROWS, "the buy basket"),
        f("sell_list", VENDOR_ROWS, "the sell basket"),
    ]))),
    r("trade.info", Shape::Opt(&Shape::Record(&[
        f("partner", OPT_INT, ""),
        f("partner_name", STR, ""),
        f("mine", INTS, "the items the player offers"),
        f("theirs", INTS, "the items the partner offers"),
        f("accepted", BOOL, "the player accepted"),
        f("partner_accepted", BOOL, ""),
    ]))),
    r("magic.spell", Shape::Opt(&Shape::Named(&SPELL))),
    r("magic.find", Shape::List(&Shape::Named(&SPELL))),
    r("magic.known", Shape::List(&Shape::Record(&[
        f("id", INT, ""),
        f("name", STR, ""),
        f("school", INT, ""),
        f("level", INT, ""),
        f("category", OPT_INT, ""),
        f("difficulty", OPT_INT, ""),
        f("mana", OPT_INT, ""),
    ]))),
    r("quests.list", Shape::List(&Shape::Named(&QUEST))),
    r("quests.get", Shape::Opt(&Shape::Named(&QUEST))),
    r("quests.flags", Shape::Opt(&Shape::Union(&QUEST_FLAGS))),
    r("toolbar.get", Shape::Opt(&Shape::Record(&[
        f("slots", super::events::SHORTCUTS, "the slots that hold something, in slot order"),
    ]))),
    r("bindings.of", STRS),
    r("bindings.check", Shape::Union(&BINDING_CHECK)),
    r("files.package_list", STRS),
    r("files.data_list", STRS),
    r("text.match", Shape::Opt(&Shape::Record(&[
        f("text", STR, "the whole match"),
        f("groups", STRS, "each group, from 1; empty for one that took part in no match"),
        f("named", Shape::Dict(&STR), "the named groups"),
    ]))),
    r("session.info", Shape::Record(SESSION)),
    r("peers.send", Shape::Nil),
    r("overlay.add", INT),
    r("services.list", Shape::List(&Shape::Record(&[
        f("plugin", STR, ""),
        f("service", STR, ""),
    ]))),
    r("policy.info", Shape::Record(&[
        f("published", BOOL, ""),
        f("rules", RULES, "each domain and `session` to its rule"),
        f("peers_local", OPT_INT, ""),
        f("notes", OPT_STR, ""),
    ])),
    r("world.find", INTS),
    r("world.selection", OPT_INT),
    r("world.light", Shape::Opt(&Shape::Record(&[
        f("ambient", INT, "the ambient light the world is drawn with now, `0xRRGGBB`"),
        f("without_floor", INT, "the ambient light it would be drawn with without the floor"),
        f("floor", INT, "the floor in force, 0 for none"),
    ]))),
    r("host.info", Shape::Record(&[
        f("api", STR, "the API version"),
        f("messages", INT, "the message stream's version"),
        f("name", STR, ""),
        f("version", STR, ""),
        f("capabilities", Shape::Dict(&Shape::Either(&[
            Shape::Words(&["full", "kept"]),
            Shape::Record(&[f("kept", STRS, "")]),
        ])), "each capability the host offers to how it backs it"),
    ])),
];

/// The declared shape of what `op` answers.
#[must_use]
pub fn of(op: &str) -> Option<&'static Shape> {
    RESULTS.iter().find(|x| x.op == op).map(|x| &x.shape)
}

/// What is wrong with `v`, an answer of `op` on `game`'s hosts, against its declared shape, each a
/// line naming the operation and the field; empty when it is as declared, or when the schema does
/// not declare what `op` answers there. Strict as [`super::events::check`] is.
#[must_use]
pub fn check(game: Game, op: &str, v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let declared = if game.declares_results() {
        of(op)
    } else {
        None
    };
    if let Some(s) = declared {
        check_shape(op, "result", s, v, &mut out);
    }
    out
}

/// The fields of a declared result that is a map, or a map or nothing.
#[must_use]
pub fn fields(shape: &Shape) -> &'static [Field] {
    match shape {
        Shape::Record(f) | Shape::Open(f) => f,
        Shape::Opt(inner) => fields(inner),
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the schema's table of results as data, and its checker; the testkit holds
    //! every declared result the host answers to it).

    use super::{check, of, RESULTS};
    use crate::game::Game;
    use crate::schema::{Ty, OPS};
    use crate::value::Value;

    fn row() -> Value {
        Value::map()
            .with("id", 7)
            .with("name", "Taper")
            .with("price", 5)
            .with("amount", -1)
    }

    fn shop() -> Value {
        Value::map()
            .with("id", 3)
            .with("name", "Tester")
            .with("buy_rate", 0.5)
            .with("sell_rate", 1.5)
            .with("currency", Value::Nil)
            .with("money", 100)
            .with(
                "buys",
                Value::map()
                    .with("types", 0x20)
                    .with("min_value", Value::Nil)
                    .with("max_value", Value::Nil)
                    .with("magic", true),
            )
            .with(
                "stock",
                Value::List(vec![row().with("unlimited", true).with("wcid", 9)]),
            )
            .with("buy_list", Value::List(vec![]))
            .with("sell_list", Value::List(vec![]))
    }

    #[test]
    fn each_declared_result_is_an_operation_that_answers_a_value_and_is_declared_once() {
        let mut seen = std::collections::BTreeSet::new();
        for x in RESULTS {
            assert!(seen.insert(x.op), "{} twice", x.op);
            let op = OPS.iter().find(|o| o.name == x.op);
            assert_eq!(
                op.and_then(|o| o.result),
                Some(Ty::Value),
                "{} answers a value",
                x.op
            );
        }
        // In the operations' order.
        let order: Vec<&str> = OPS
            .iter()
            .filter(|o| of(o.name).is_some())
            .map(|o| o.name)
            .collect();
        let declared: Vec<&str> = RESULTS.iter().map(|x| x.op).collect();
        assert_eq!(order, declared);
    }

    #[test]
    fn an_open_map_lets_fields_it_does_not_declare_by_and_still_holds_the_ones_it_does() {
        use super::super::events::{check_shape, f, Shape, INT};
        const OPEN: Shape = Shape::Open(&[f("id", INT, "")]);
        let mut out = Vec::new();
        check_shape(
            "x",
            "result",
            &OPEN,
            &Value::map().with("id", 1).with("more", "yes"),
            &mut out,
        );
        assert!(out.is_empty(), "{out:?}");
        check_shape(
            "x",
            "result",
            &OPEN,
            &Value::map().with("id", "one"),
            &mut out,
        );
        assert_eq!(
            out,
            ["x: `result.id` is text, where the schema says an integer"]
        );
    }

    #[test]
    fn the_open_vendor_is_every_declared_field_and_no_other() {
        assert!(
            check(Game::Dereth, "vendor.info", &shop()).is_empty(),
            "{:?}",
            check(Game::Dereth, "vendor.info", &shop())
        );
        assert!(check(Game::Dereth, "vendor.info", &Value::Nil).is_empty());
        assert_eq!(
            check(Game::Dereth, "vendor.info", &shop().with("colour", "red")),
            ["vendor.info: `result.colour` is a field the schema does not declare"]
        );
        let rows = Value::List(vec![row().with("wcid", 9), row().with("price", "five")]);
        assert_eq!(
            check(Game::Dereth, "vendor.info", &shop().with("stock", rows)),
            ["vendor.info: `result.stock[2].price` is text, where the schema says an integer"]
        );
        let Value::Map(mut m) = shop() else {
            unreachable!()
        };
        m.remove("sell_list");
        assert_eq!(
            check(Game::Dereth, "vendor.info", &Value::Map(m)),
            ["vendor.info: `result.sell_list` is missing, and the schema says it is always there"]
        );
    }

    #[test]
    fn a_closed_map_is_strict_and_an_undeclared_operation_is_not_checked() {
        let trade = Value::map()
            .with("partner", Value::Nil)
            .with("partner_name", "")
            .with("mine", Value::List(vec![Value::from(4)]))
            .with("theirs", Value::List(vec![]))
            .with("accepted", false)
            .with("partner_accepted", false);
        assert!(check(Game::Dereth, "trade.info", &trade).is_empty());
        assert_eq!(
            check(Game::Dereth, "trade.info", &trade.with("money", 1)),
            ["trade.info: `result.money` is a field the schema does not declare"]
        );
        assert_eq!(
            check(
                Game::Dereth,
                "inventory.items",
                &Value::List(vec![Value::from("a")])
            ),
            ["inventory.items: `result[1]` is text, where the schema says an integer"]
        );
        assert!(check(Game::Dereth, "player.get", &Value::from("anything")).is_empty());
    }
}
