//! The plugin API's schema: every host operation a plugin reaches, with its typed parameters and
//! result. The WIT description of the compiled-plugin interface ([`wit`]) and the Luau type
//! definitions of the Lua functions that are these operations one to one ([`luau_definitions`])
//! are both generated from it, so neither can drift from the other or from the host.
//!
//! A Lua plugin reaches the operations through the Lua-level API (its namespaces, promises and
//! libraries, which `docs/plugins/api.md` describes); a compiled plugin imports them as the WIT
//! interface `host` and exports `init` and `deliver`. Values that are tables in Lua (an object's
//! fields, an event's data, a UI tree) cross the WIT boundary as JSON text, the type `value`; what
//! such a value holds is declared for each event ([`events`]) and for many operations' results
//! ([`results`]).

use std::fmt::Write as _;

use crate::game::Game;
use crate::version::ApiVersion;

pub mod events;
pub mod results;

/// A parameter's or a result's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    Bool,
    /// A 64-bit signed integer.
    Int,
    /// A 64-bit float.
    Num,
    Str,
    /// Any value, as JSON text across the WIT boundary.
    Value,
    /// Bytes: a Luau `buffer`, a WIT `list<u8>` ([`crate::Value::Bytes`]), at most
    /// [`crate::engine::BYTES_MAX`].
    Bytes,
    /// Absent (Lua `nil`), or the inner type.
    Opt(&'static Ty),
}

impl Ty {
    /// The type as the WIT interface spells it.
    #[must_use]
    pub fn wit(self) -> String {
        wit_ty(self)
    }

    /// The type as the Luau definitions spell it.
    #[must_use]
    pub fn luau(self) -> String {
        luau_ty(self)
    }
}

/// One parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub ty: Ty,
}

/// One host operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Op {
    /// The operation's name, `namespace.name`.
    pub name: &'static str,
    /// The Lua function that is this operation one to one, when there is one.
    pub lua: Option<&'static str>,
    pub params: &'static [Param],
    /// `None` when it answers nothing. This is its type at the boundary; what a [`Ty::Value`]
    /// holds is declared in [`results`], for the operations whose answer the schema describes.
    pub result: Option<Ty>,
    /// What it does, for the generated descriptions.
    pub doc: &'static str,
    /// The contract version that added it ([`ApiVersion::FIRST_RELEASED`] for one the first
    /// released host had, whenever it came).
    pub since: ApiVersion,
}

const fn p(name: &'static str, ty: Ty) -> Param {
    Param { name, ty }
}

const FIRST: ApiVersion = ApiVersion::FIRST_RELEASED;
const V0_8: ApiVersion = ApiVersion::new(0, 8);
const V0_9: ApiVersion = ApiVersion::new(0, 9);
const V0_10: ApiVersion = ApiVersion::new(0, 10);
const V0_11: ApiVersion = ApiVersion::new(0, 11);
const V0_12: ApiVersion = ApiVersion::new(0, 12);
const V0_13: ApiVersion = ApiVersion::new(0, 13);
const V0_14: ApiVersion = ApiVersion::new(0, 14);
const V0_16: ApiVersion = ApiVersion::new(0, 16);
const V0_17: ApiVersion = ApiVersion::new(0, 17);
const V0_19: ApiVersion = ApiVersion::new(0, 19);

const OPT_STR: Ty = Ty::Opt(&Ty::Str);
const OPT_INT: Ty = Ty::Opt(&Ty::Int);
const ID: Param = p("object", Ty::Int);

/// The WIT package Dereth's interface is published as ([`Game::wit_package`] names each game's);
/// its version is the API version.
pub const WIT_PACKAGE: &str = "dereth:plugin";

/// The API version of the schema, as the WIT package's version.
pub const WIT_VERSION: &str = "0.19.0";

/// Every host operation, in the order the WIT interface lists them: Dereth's interface, of which
/// each game has its part ([`Game::ops`]).
#[rustfmt::skip]
pub const OPS: &[Op] = &[
    Op { name: "console.print", since: FIRST, lua: None, params: &[p("text", Ty::Str)], result: None,
         doc: "A line the plugin prints: told in the chat under its name." },
    Op { name: "events.subscribe", since: FIRST, lua: None, params: &[p("event", Ty::Str)], result: None,
         doc: "Hear an event by name from now on (delivered to `deliver`)." },
    Op { name: "events.unsubscribe", since: FIRST, lua: None, params: &[p("event", Ty::Str)], result: None,
         doc: "Stop hearing an event." },
    Op { name: "events.bytes", since: FIRST, lua: None, params: &[], result: Some(Ty::Bytes),
         doc: "The bytes of the event being delivered, when its data is bytes (`deliver` is handed `null` for it); empty otherwise. A Lua handler is handed them as a `buffer` instead." },
    Op { name: "chat.print", since: FIRST, lua: Some("chat.print"), params: &[p("text", Ty::Str), p("style", OPT_STR)], result: None,
         doc: "Print a line in the chat window, for the player only; `style` is a chat kind." },
    Op { name: "chat.hide", since: FIRST, lua: None, params: &[p("line", Ty::Int)], result: None,
         doc: "Hide an incoming chat line (by its `chat.line` event's `line`); needs `chat.filter`." },
    Op { name: "chat.send", since: FIRST, lua: Some("chat.say"), params: &[p("text", Ty::Str)], result: None,
         doc: "Say a line, or type a command, as the player would in the chat bar." },
    Op { name: "commands.add", since: FIRST, lua: None, params: &[p("verb", Ty::Str), p("help", Ty::Str)], result: None,
         doc: "Claim a typed `/verb`; the line arrives as a `command` event." },
    Op { name: "commands.remove", since: FIRST, lua: Some("commands.remove"), params: &[p("verb", Ty::Str)], result: None,
         doc: "Give up a claimed `/verb`." },
    Op { name: "task.timer", since: FIRST, lua: None, params: &[p("ms", Ty::Num), p("repeat", Ty::Bool)], result: Some(Ty::Int),
         doc: "Start a timer; each time it is due a `task.timer` event with its id arrives." },
    Op { name: "task.soon", since: FIRST, lua: None, params: &[], result: Some(Ty::Int),
         doc: "Start a timer due at once, for long work waiting between its pieces: its `task.timer` event may arrive in this same frame, while the plugin has time left there for long work, else in the next." },
    Op { name: "task.cancel", since: FIRST, lua: Some("task.cancel"), params: &[p("timer", Ty::Int)], result: None,
         doc: "Cancel a timer." },
    Op { name: "task.budget_left", since: FIRST, lua: Some("task.budget_left"), params: &[], result: Some(Ty::Num),
         doc: "The milliseconds of its time budget the entry in progress has left; 0 once it has run out." },
    Op { name: "task.error", since: FIRST, lua: None, params: &[p("message", Ty::Str)], result: None,
         doc: "Report an error a task raised: kept in the console as `error in a task: <message>`, its first line told in the chat, and counted toward the plugin's errors." },
    Op { name: "store.get", since: FIRST, lua: None, params: &[p("scope", Ty::Str), p("key", Ty::Str)], result: Some(Ty::Value),
         doc: "A value kept in a store scope (`global`, `world` or `character`)." },
    Op { name: "store.set", since: FIRST, lua: None, params: &[p("scope", Ty::Str), p("key", Ty::Str), p("data", Ty::Value)], result: None,
         doc: "Keep a value in a store scope; `null` removes it." },
    Op { name: "player.get", since: FIRST, lua: None, params: &[p("field", Ty::Str)], result: Some(Ty::Value),
         doc: "A field of the player's character (`name`, `health`, `xp`, `position`, ...)." },
    Op { name: "player.int", since: FIRST, lua: Some("game.player_int"), params: &[p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "The character's own integer property `key`, or null." },
    Op { name: "object.exists", since: FIRST, lua: None, params: &[ID], result: Some(Ty::Bool),
         doc: "Whether the client knows the object." },
    Op { name: "object.get", since: FIRST, lua: None, params: &[ID, p("field", Ty::Str)], result: Some(Ty::Value),
         doc: "A field of an object (`name`, `class`, `container`, `position`, ...)." },
    Op { name: "object.distance", since: FIRST, lua: None, params: &[ID], result: Some(Ty::Value),
         doc: "The object's distance from the character in metres, or null." },
    Op { name: "object.int", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "An integer property of an object, or null." },
    Op { name: "object.float", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "A float property of an object, or null." },
    Op { name: "object.string", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "A string property of an object, or null." },
    Op { name: "object.bool", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "A boolean property of an object, or null." },
    Op { name: "object.int64", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "A 64-bit integer property of an object, or null." },
    Op { name: "object.did", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "A data-id property of an object (a number naming game data), or null." },
    Op { name: "object.iid", since: FIRST, lua: None, params: &[ID, p("key", Ty::Int)], result: Some(Ty::Value),
         doc: "An instance-id property of an object (another object's id): its own qualities, then the last appraisal, then its public description (container, wielder, monarch, house owner, pet owner); or null." },
    Op { name: "object.health", since: FIRST, lua: None, params: &[ID], result: Some(Ty::Value),
         doc: "What the client knows of an object's health (`current`, `max`, `fraction`), or null." },
    Op { name: "object.appraisal", since: FIRST, lua: None, params: &[ID], result: Some(Ty::Value),
         doc: "The last appraisal of an object, or null." },
    Op { name: "object.properties", since: FIRST, lua: None, params: &[ID, p("type", OPT_STR)], result: Some(Ty::Value),
         doc: "Every property the client knows of an object (`ints`, `int64s`, `floats`, `strings`, `bools`, `dids`, `iids`, each by number), or one type's, or null." },
    Op { name: "inventory.items", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "The ids of the items the character holds." },
    Op { name: "inventory.open_container", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "The container the character has open, or null." },
    Op { name: "inventory.free_slots", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "Free slots in the main pack, or null." },
    Op { name: "inventory.packs", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "The character's packs in the order the main pack shows them, the main pack first: `id`, `name`, `capacity`, `used` each, or null." },
    Op { name: "vendor.info", since: FIRST, lua: Some("vendor.info"), params: &[], result: Some(Ty::Value),
         doc: "The open vendor, or null." },
    Op { name: "trade.info", since: FIRST, lua: Some("trade.info"), params: &[], result: Some(Ty::Value),
         doc: "The open trade, or null." },
    Op { name: "social.fellowship_watch", since: V0_19, lua: Some("social.fellowship_watch"), params: &[p("on", Ty::Bool)], result: None,
         doc: "Whether the plugin wants its fellows' vitals live, whatever pages are open: until it says false or stops, for each character it runs with. True again asks the server for the whole fellowship anew, at most once a second." },
    Op { name: "social.tell", since: V0_19, lua: Some("social.tell"), params: &[ID, p("text", Ty::Str)], result: None,
         doc: "Tell an object, a player or a creature, a line by its id, so that an NPC hears it. It counts in the plugin's chat allowance and is never read as a command." },
    Op { name: "magic.spell", since: FIRST, lua: Some("magic.spell"), params: &[p("spell", Ty::Int)], result: Some(Ty::Value),
         doc: "A spell of the spell table, or null." },
    Op { name: "magic.find", since: FIRST, lua: Some("magic.find"), params: &[p("name", Ty::Str)], result: Some(Ty::Value),
         doc: "Every spell of the spell table with this name, case aside, as `magic.spell` gives each: the ones the character knows first, then the rest, each in id order. One name can be several spells." },
    Op { name: "magic.known", since: FIRST, lua: Some("magic.known"), params: &[p("from", OPT_INT), p("count", OPT_INT)], result: Some(Ty::Value),
         doc: "The character's spell book, in id order: every spell it knows that the spell table has, or `count` of them from the `from`th (from 1)." },
    Op { name: "quests.list", since: V0_10, lua: Some("quests.list"), params: &[], result: Some(Ty::Value),
         doc: "Every contract the character holds, as the game's quest tracker keeps it, in id order: each as `quests.get` gives it. Empty until the server sends some; a server sends none for a character holding none. Needs `quests`." },
    Op { name: "quests.get", since: V0_10, lua: Some("quests.get"), params: &[p("id", Ty::Int)], result: Some(Ty::Value),
         doc: "The contract with this number the character holds, or null. Needs `quests`." },
    Op { name: "quests.flags", since: V0_10, lua: Some("quests.flags"), params: &[], result: Some(Ty::Value),
         doc: "The character's quest flags as the server last listed them (`{ state = \"shared\", flags, read_at }`), or that it does not share them (`{ state = \"unavailable\", why }`); null before the first answer. `quests.refresh_flags()` asks. Needs `quests.flags`." },
    Op { name: "toolbar.get", since: V0_10, lua: Some("toolbar.get"), params: &[], result: Some(Ty::Value),
         doc: "The game's shortcut bar: `{ slots }`, each slot that holds something with its `slot` (1 to 18), `kind` (`item`, or `spell` for a spell alone), `item` or `spell`, the object's `name` and `icon`; null before the character is in the world. Needs `toolbar`." },
    Op { name: "bindings.of", since: V0_10, lua: Some("bindings.of"), params: &[p("target", Ty::Value)], result: Some(Ty::Value),
         doc: "The keys on `target` as the shown interface's key page names them (`Ctrl+F5`), in the order they were given; empty for none. `target` is one of the game's actions the player may give a key, by its name (`UseQuickSlot_5`), or `{ command = \"…\" }`, a line of one of the plugin's own commands as typed after the `/`. Needs `bindings`." },
    Op { name: "bindings.check", since: V0_10, lua: Some("bindings.check"), params: &[p("target", Ty::Value), p("token", Ty::Int)], result: Some(Ty::Value),
         doc: "What giving `target` the key `token` stands for (from `bindings.capture`) would do, as `bindings.bind` would: `{ state = \"free\" }`, `{ state = \"unchanged\" }` (it has the key), `{ state = \"taken\", from }` (it would come off each of `from`), or `{ state = \"refused\", from }` (one of `from` is the game's own and keeps it). Each of `from` is an action's name, or `{ command, plugin }`. Needs `bindings`." },
    Op { name: "files.package", since: FIRST, lua: Some("files.package"), params: &[p("path", Ty::Str)], result: Some(OPT_STR),
         doc: "A text file of the plugin's own package." },
    Op { name: "files.package_list", since: FIRST, lua: Some("files.package_list"), params: &[], result: Some(Ty::Value),
         doc: "Every file of the plugin's own package, by path." },
    Op { name: "act.request", since: FIRST, lua: None, params: &[p("action", Ty::Str), p("args", Ty::Value)], result: Some(OPT_INT),
         doc: "Ask for an action (`act.use`, `combat.attack`, `nav.move_to`, `nav.move_along`, `net.fetch`, ...); answers its id, and its end arrives as `action.completed` or `action.failed`." },
    Op { name: "nav.owner", since: FIRST, lua: Some("nav.owner"), params: &[], result: Some(OPT_STR),
         doc: "The plugin moving the character, or none." },
    Op { name: "nav.journey", since: FIRST, lua: Some("nav.journey"), params: &[], result: Some(Ty::Value),
         doc: "The journey this plugin has under way (its legs, the leg being carried out, where that leg goes, the way still to go, the goal), or null." },
    Op { name: "nav.show_journey", since: FIRST, lua: Some("nav.show_journey"), params: &[p("on", Ty::Bool)], result: Some(Ty::Bool),
         doc: "Show or hide the host's drawing of this plugin's journey (the arrow, the way on the map and radar); false when it has none." },
    Op { name: "nav.search", since: FIRST, lua: Some("nav.search"), params: &[p("text", Ty::Str), p("opts", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "The portals and places the client knows whose names have words beginning with each word of `text` (every one when it is empty), nearest first: `{ total, items, from }`, the nearest `limit` (8 unless given) of the `total` there are, each as `nav.known_portals` or `nav.known_places` gives it with `list` (`portal` or `place`) and `far`, its distance in meters. `opts`: `kind`, a kind or a list of kinds; `portals` and `places` (false leaves that list out); `near` and `within` as `nav.known_portals` takes them. Measured where each is in the world: what stands in a dungeon is where a portal into it stands, and from inside a dungeon what is in it comes first, measured along it; `from` is the place in the world the rest were measured from. Indexed by the host, so it costs the few it answers, not the world's thousands." },
    Op { name: "nav.knowledge", since: FIRST, lua: Some("nav.knowledge"), params: &[], result: Some(Ty::Value),
         doc: "How many portals and places the client knows of this world, by where each was learned: `{ portals = { learned, published, hint }, places = { data, learned, published, hint } }`, a source left out when none is known from it. `hint` is the era's package; `data`, the places the game's data names." },
    Op { name: "nav.known_portals", since: FIRST, lua: Some("nav.known_portals"), params: &[p("filter", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "The portals this world's store knows: where each stands and sends, how it is known (learned, published, hint), its uses, failures and level range, and why it was retired. A `filter` keeps those whose name holds `name`, standing in `landblock` (a landblock id; a portal leading into it too), within `within` meters of `near` (the character when left out), nearest first when measured, at most `limit` (never more than 250) from the `from`th (counting from 1). An ask with none of `name`, `landblock` and `within` narrows nothing: it answers a page, the `limit` (100 unless given) nearest `near` or the character, from the `from`th, in name order where there is nowhere to measure from. The next page starts at `from + limit`; a page shorter than its `limit` is the last. A world knows thousands: read it a page at a time, never whole." },
    Op { name: "nav.known_places", since: FIRST, lua: Some("nav.known_places"), params: &[p("filter", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "The places the client knows of this world: the towns, landmarks and houses the game's data names, and each lifestone, portal, vendor, person and house it was shown or the server publishes, where it stands, how it is known, when it was seen, and a house's owner. A `filter` as `nav.known_portals` takes, paged the same way, and `kind`, a kind or a list of kinds (which narrows the list)." },
    Op { name: "nav.recalls", since: FIRST, lua: Some("nav.recalls"), params: &[], result: Some(Ty::Value),
         doc: "Where the character's recalls land it: each recall (`spell <id>`, `lifestone`, `marketplace`, `house`, `mansion`, `allegiance`) and its landing, learned from its uses and from what sets it (a tie, a lifestone, the last portal taken)." },
    Op { name: "nav.sight", since: FIRST, lua: None, params: &[p("target", Ty::Value), p("from", Ty::Opt(&Ty::Value))], result: Some(Ty::Opt(&Ty::Bool)),
         doc: "Whether a straight line from the character (or `from`) to an object or a place is clear of the world's walls, ground and the objects that stop a body, a metre above each end; null where the host cannot tell." },
    Op { name: "nav.sights", since: V0_12, lua: None, params: &[p("targets", Ty::Value), p("opts", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "Lines of sight to up to 64 objects or places in one call, each as `nav.sight` looks along it, with `opts` (`from`, `margin`, `creatures`, `height`, `target_height`): one record per target, in order, `{ clear, at, object }`, `{}` where the host cannot tell, or `{ busy = true }` past the frame's budget of sight tests." },
    Op { name: "nav.walkable", since: V0_13, lua: None, params: &[p("from", Ty::Value), p("to", Ty::Value)], result: Some(Ty::Value),
         doc: "Whether a body walking straight from one place to another (objects or places, on the ground) gets there: `{ clear = true }`, or `{ clear = false, stop, why, object }`, `why` one of `wall`, `object` and `drop`; null where the host cannot tell. Counts as four lines of sight against the frame's budget, past which it answers `{ busy = true }`." },
    Op { name: "nav.stand", since: V0_13, lua: None, params: &[p("place", Ty::Value), p("opts", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "The place a body is put down to stand at a place or an object, within `opts.within` metres of it (2 when absent, at most 10): `{ at, ground, distance }`, `{}` where there is none that near, null where the host cannot tell, or `{ busy = true }` past the frame's budget." },
    Op { name: "nav.ray", since: V0_13, lua: None, params: &[p("from", Ty::Value), p("to", Ty::Value), p("opts", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "Where a ray from one place to another (objects or places, each as it stands, or a place at its own height) first meets something, a sphere of `opts.radius` metres (0.05 to 0.5, 0.15 when absent): `{ clear = true }`, or `{ clear = false, at, what, object, normal }`, `what` one of `ground`, `wall` and `object`; null where the host cannot tell, or `{ busy = true }` past the frame's budget." },
    Op { name: "nav.shot", since: V0_14, lua: None, params: &[p("from", Ty::Value), p("to", Ty::Value), p("opts", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "Whether a projectile launched from one place (an object or a place, `opts.height` metres up, 1 when absent) at `opts.speed` metres a second reaches another (`opts.target_height` up) under gravity, along the flat arc or, with `opts.high`, the lob, or in a straight line with `opts.straight`, and whether the arc is clear: `{ reach = false }`, or `{ reach = true, angle, apex, seconds, clear }` with `at`, `what` and `object` where it is not; null where the host cannot tell, or `{ busy = true }` past the frame's budget. Each part of the arc swept counts as one line of sight." },
    Op { name: "meta.parse", since: FIRST, lua: None, params: &[p("text", Ty::Str), p("page", Ty::Opt(&Ty::Value))], result: Some(Ty::Value),
         doc: "A VTank meta file's text, read: `{ rules }`. With `page`, one page of its rules, about 16 KiB of the text (one rule at least): `{ rules, total, next }`, `total` the meta's rule count and `next` the page to ask for after this one, unless these were the last. The first page is `{}`; after it the host holds the text until the last page, and `text` is not read again." },
    Op { name: "files.data", since: FIRST, lua: Some("files.data"), params: &[p("path", Ty::Str)], result: Some(OPT_STR),
         doc: "A text file of the plugin's data folder (the player's files for it), or null." },
    Op { name: "files.data_list", since: FIRST, lua: Some("files.data_list"), params: &[], result: Some(Ty::Value),
         doc: "Every file in the plugin's data folder, by path." },
    Op { name: "files.save_data", since: FIRST, lua: Some("files.save_data"), params: &[p("path", Ty::Str), p("text", Ty::Str)], result: Some(Ty::Bool),
         doc: "Save a text file to the plugin's data folder (at most 4 MiB, 1000 files)." },
    Op { name: "files.publish_data", since: V0_17, lua: Some("files.publish_data"), params: &[p("path", Ty::Str), p("text", Ty::Str)], result: Some(Ty::Bool),
         doc: "Publish a replaceable snapshot in the plugin's data folder (64 KiB, visible paths up to 512 bytes). A disk host can publish in the background, keeping only the latest pending update per path. True on acceptance, false if a previous write to the path failed. Use files.save_data for immediate readback." },
    Op { name: "profile.usd", since: FIRST, lua: None, params: &[p("text", Ty::Str)], result: Some(Ty::Value),
         doc: "A VTank settings profile's text, read: each table by name, as rows of columns." },
    Op { name: "nav.parse", since: FIRST, lua: None, params: &[p("text", Ty::Str)], result: Some(Ty::Value),
         doc: "A VTank route file's text, read." },
    Op { name: "text.match", since: FIRST, lua: Some("regex.match"), params: &[p("pattern", Ty::Str), p("text", Ty::Str), p("ignore-case", Ty::Bool)], result: Some(Ty::Value),
         doc: "The first match of a pattern in a text, with its groups, or null." },
    Op { name: "session.info", since: FIRST, lua: Some("session.info"), params: &[], result: Some(Ty::Value),
         doc: "The session: its phase, the character list, portal space." },
    Op { name: "peers.send", since: FIRST, lua: None, params: &[p("channel", Ty::Str), p("data", Ty::Value)], result: Some(Ty::Value),
         doc: "Send a message to this plugin's copies in the player's other clients." },
    Op { name: "overlay.add", since: FIRST, lua: None, params: &[p("kind", Ty::Str), p("marker", Ty::Value)], result: Some(Ty::Value),
         doc: "Add a marker (`world`, `radar`, `map` or `arrow`); answers its id. A map marker's or a path's `points` are a list of places, or the same places packed: one table of parallel lists of numbers, `{ ns, ew }` or `{ cell, x, y }`, each with `z` or without, all as long, point `i` made of each list's entry `i`." },
    Op { name: "overlay.remove", since: FIRST, lua: None, params: &[p("marker", Ty::Int)], result: Some(Ty::Bool),
         doc: "Remove a marker." },
    Op { name: "overlay.clear", since: FIRST, lua: None, params: &[p("kind", OPT_STR)], result: None,
         doc: "Remove every marker of a kind, or all." },
    Op { name: "overlay.batch", since: V0_10, lua: None, params: &[p("batch", Ty::Value)], result: None,
         doc: "Replace this plugin's batch of world drawing: lines, rings and filled triangles, drawn until the next (`draw.batch`); nil draws none. A triangle's `points` may be packed as a path's are, or as `{ x, y, z }` lists in the player's landblock." },
    Op { name: "data.landblock", since: FIRST, lua: None, params: &[p("landblock", Ty::Int)], result: Some(Ty::Value),
         doc: "A landblock of the game's data (`0xXXYY`, or a cell within it): its 9 by 9 heights, terrain and roads, and its cells, or null. A host still reading it answers pending (Lua: `nil, \"pending\"`; a compiled plugin: the error `pending`; over the socket: `unavailable` with the text `pending`): asked again, from the next frame on, it answers. Pending is no error." },
    Op { name: "data.cell", since: FIRST, lua: None, params: &[p("cell", Ty::Int)], result: Some(Ty::Value),
         doc: "A dungeon or building cell of the game's data: its place, its portals and the cells seen from it, its floor's outline and its box, or null. A host still reading it answers pending, as `data.landblock` does." },
    Op { name: "retail_ui.set", since: FIRST, lua: None, params: &[p("panel", Ty::Str), p("state", Ty::Value)], result: None,
         doc: "Hide or show (`hidden`) and move (`x`, `y`) one of the game's own panels." },
    Op { name: "retail_ui.reset", since: FIRST, lua: None, params: &[p("panel", Ty::Str)], result: None,
         doc: "Give one of the game's own panels back as the player had it." },
    Op { name: "retail_ui.open", since: V0_10, lua: Some("retail_ui.open"), params: &[p("page", Ty::Str)], result: Some(Ty::Bool),
         doc: "Open one of the game's own pages (`inventory`, `character`, `spellbook`, `effects`, `map`, `social`, `quests`, `character_info`, `options`, `help`), after the player's click or command: false when this interface has no such page. It opens at the next frame." },
    Op { name: "retail_ui.close", since: V0_10, lua: Some("retail_ui.close"), params: &[p("page", Ty::Str)], result: Some(Ty::Bool),
         doc: "Close one of the game's own pages: false when this interface has no such page. It closes at the next frame." },
    Op { name: "retail_ui.pages", since: V0_10, lua: Some("retail_ui.pages"), params: &[], result: Some(Ty::Value),
         doc: "The game's own pages this interface has, each with whether it is open: `{ [page] = open }`." },
    Op { name: "services.offer", since: FIRST, lua: None, params: &[p("service", Ty::Str), p("allow", Ty::Opt(&Ty::Value))], result: None,
         doc: "Offer a service to the other plugins in this client (only those `allow` lists, a list of plugin ids, when given); its calls arrive as `service.call` events." },
    Op { name: "services.withdraw", since: FIRST, lua: None, params: &[p("service", Ty::Str)], result: None,
         doc: "Stop offering a service." },
    Op { name: "services.reply", since: FIRST, lua: None, params: &[p("call", Ty::Int), p("data", Ty::Value), p("error", OPT_STR)], result: Some(Ty::Bool),
         doc: "Answer a `service.call`: its value, or the error it failed with." },
    Op { name: "services.list", since: FIRST, lua: Some("services.list"), params: &[], result: Some(Ty::Value),
         doc: "The services this plugin may call: `{ plugin, service }` each." },
    Op { name: "status.publish", since: V0_16, lua: Some("status.publish"), params: &[p("key", Ty::Str), p("value", Ty::Opt(&Ty::Value))], result: None,
         doc: "Publish a value under one of the plugin's keys on the status board, or withdraw it with none. A key is letters, digits, `_`, `-` and `.`, at most 64 bytes; a value is a plain value (no bytes), at most 1 KiB as JSON; a plugin publishes at most 64 keys; needs `status`." },
    Op { name: "status.read", since: V0_16, lua: Some("status.read"), params: &[p("plugin", Ty::Str), p("key", Ty::Str)], result: Some(Ty::Value),
         doc: "The value a plugin publishes under a key, or null; needs `status` and the `plugins.call` permission." },
    Op { name: "status.read_all", since: V0_16, lua: Some("status.read_all"), params: &[p("plugin", Ty::Str)], result: Some(Ty::Value),
         doc: "Every value a plugin publishes, by key (empty when it publishes none); needs `status` and the `plugins.call` permission." },
    Op { name: "status.subscribe", since: V0_16, lua: Some("status.subscribe"), params: &[p("plugin", Ty::Str)], result: None,
         doc: "Hear each change of a plugin's values as `status.changed`, at the frame after the one it changed in, once for each key with its last value. Not the plugin's own; at most 64 plugins; needs `status` and the `plugins.call` permission." },
    Op { name: "status.unsubscribe", since: V0_16, lua: Some("status.unsubscribe"), params: &[p("plugin", Ty::Str)], result: None,
         doc: "Stop hearing a plugin's changes; needs `status` and the `plugins.call` permission." },
    Op { name: "policy.info", since: FIRST, lua: Some("policy.info"), params: &[], result: Some(Ty::Value),
         doc: "The world's plugin policy." },
    Op { name: "loot.load", since: FIRST, lua: None, params: &[p("text", Ty::Str)], result: Some(Ty::Int),
         doc: "Read a VTank loot profile; answers its handle." },
    Op { name: "loot.rules", since: FIRST, lua: None, params: &[p("profile", Ty::Int)], result: Some(Ty::Value),
         doc: "A loaded loot profile's rules." },
    Op { name: "loot.classify", since: FIRST, lua: None, params: &[p("profile", Ty::Int), ID], result: Some(Ty::Value),
         doc: "The rule an item meets first, or null." },
    Op { name: "loot.needs_appraisal", since: FIRST, lua: None, params: &[p("profile", Ty::Int), ID], result: Some(Ty::Bool),
         doc: "Whether an item must be appraised before it can be classified." },
    Op { name: "loot.salvage_combine", since: FIRST, lua: None, params: &[p("profile", Ty::Int)], result: Some(Ty::Value),
         doc: "A loaded loot profile's salvage combining: the workmanship ranges by material, or null." },
    Op { name: "permissions.activation", since: FIRST, lua: Some("permissions.activation"), params: &[], result: Some(Ty::Num),
         doc: "Seconds left of the activation the player's last gesture gave." },
    Op { name: "permissions.has", since: FIRST, lua: Some("permissions.has"), params: &[p("permission", Ty::Str)], result: Some(Ty::Bool),
         doc: "Whether the plugin may use what a permission covers: every one but net.http, which its manifest must name." },
    Op { name: "world.find", since: FIRST, lua: None, params: &[p("filter", Ty::Value)], result: Some(Ty::Value),
         doc: "The ids of the objects a filter matches (by name, class, type, inventory, container, wielder, distance and property conditions)." },
    Op { name: "world.selection", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "The selected object, or null." },
    Op { name: "world.light_floor", since: V0_10, lua: Some("game.light_floor"), params: &[p("floor", Ty::Int)], result: None,
         doc: "Set a floor under the ambient light the world is drawn with, `0xRRGGBB`: each channel is drawn at least that bright from the next frame; 0 takes the floor away. One floor for every plugin, the last one set; it goes when the plugin that set it stops. Drawing only, in this client. Needs `world.light`." },
    Op { name: "world.light", since: V0_10, lua: Some("game.light"), params: &[], result: Some(Ty::Value),
         doc: "The ambient light the world is drawn with now and without the floor, and the floor, each `0xRRGGBB`; null while no world is drawn. Needs `world.light`." },
    Op { name: "audio.play", since: V0_11, lua: Some("audio.play"), params: &[p("sound", Ty::Value), p("volume", Ty::Opt(&Ty::Num))], result: None,
         doc: "Play a sound once: one of the game's own by its id (`0x0AXXXXXX`), or a WAV file of the plugin's package by its path; at `volume`, from 0 to 1 (1 when absent), under the player's own sound settings. Needs `audio.play`, and the `audio.play` permission named in the manifest." },
    Op { name: "ui.window", since: FIRST, lua: None, params: &[p("tree", Ty::Value)], result: None,
         doc: "Declare (or replace) a window from its UI tree; a new one opens only while the plugin answers the player." },
    Op { name: "ui.hud", since: FIRST, lua: None, params: &[p("tree", Ty::Value)], result: None,
         doc: "Declare (or replace) a HUD from its UI tree; a new one opens only while the plugin answers the player." },
    Op { name: "ui.get", since: FIRST, lua: None, params: &[p("window", Ty::Str), p("node", Ty::Str), p("property", Ty::Str)], result: Some(Ty::Value),
         doc: "A property of a node of a declared window." },
    Op { name: "ui.set", since: FIRST, lua: None, params: &[p("window", Ty::Str), p("node", Ty::Str), p("property", Ty::Str), p("data", Ty::Value)], result: None,
         doc: "Set a property of a node of a declared window." },
    Op { name: "ui.close", since: FIRST, lua: None, params: &[p("window", Ty::Str)], result: None,
         doc: "Close a declared window." },
    Op { name: "ui.show", since: FIRST, lua: None, params: &[p("window", Ty::Str)], result: None,
         doc: "Show a declared window again, while the plugin answers the player; otherwise it stays closed." },
    Op { name: "ui.immediate.frame", since: V0_8, lua: None, params: &[p("frame", Ty::Value), p("data", Ty::Bytes)], result: None,
         doc: "The plugin's windows of its own drawing for this frame, in place of the last: `frame` names each window, its triangles and their clips, `data` holds their vertices and indices; needs `ui.immediate`." },
    Op { name: "ui.immediate.texture", since: V0_8, lua: None, params: &[p("id", Ty::Int), p("width", Ty::Int), p("height", Ty::Int), p("region", Ty::Opt(&Ty::Value)), p("pixels", Ty::Opt(&Ty::Bytes))], result: None,
         doc: "Make texture `id` `width` by `height` (cleared, or from `pixels`), or with `region` `[x, y, w, h]` replace that part of it from `pixels`: RGBA, 8 bits each; needs `ui.immediate`." },
    Op { name: "ui.immediate.release", since: V0_8, lua: None, params: &[p("id", Ty::Int)], result: None,
         doc: "Free texture `id`." },
    Op { name: "ui.immediate.copy", since: V0_8, lua: None, params: &[p("text", Ty::Str)], result: None,
         doc: "Put `text` on the clipboard, while one of the plugin's windows of its own drawing has the focus; needs `ui.immediate.textinput`." },
    Op { name: "ui.drag", since: V0_10, lua: Some("ui.drag"), params: &[p("object", Ty::Int)], result: None,
         doc: "Put a game object on the pointer, as the player picking it up would, while the player holds a button down on one of the plugin's windows of its own drawing: let go over the host's windows or the world, the host does what its own drop does there; over a plugin's window, that plugin hears `ui.dropped`. `ui.drag_ended` tells how it ended; needs `ui.drag`." },
    Op { name: "ui.toast", since: FIRST, lua: Some("ui.toast"), params: &[p("text", Ty::Str), p("seconds", Ty::Opt(&Ty::Num))], result: None,
         doc: "Show a line briefly at the top of the screen with the plugin's name (1 to 30 seconds, 5 when left out; three at once a plugin)." },
    Op { name: "ui.camera", since: V0_10, lua: Some("ui.camera"), params: &[p("control", Ty::Str), p("pressed", Ty::Bool)], result: None,
         doc: "Press (`pressed` true) or let go of one of the game's camera controls, as its own key: `turn_left`, `turn_right`, `raise`, `lower`, `closer` and `farther` go on until let go, `default` and `first_person` act on the press; a plugin's held controls are let go of when it stops. Needs the `ui.camera` permission named in the manifest, on a host with `ui.camera`." },
    Op { name: "ui.status", since: FIRST, lua: Some("ui.status"), params: &[p("status", Ty::Str)], result: None,
         doc: "What the plugin bar shows the plugin doing: running, paused or idle." },
    Op { name: "host.info", since: FIRST, lua: None, params: &[], result: Some(Ty::Value),
         doc: "The host's name and API version, and its capabilities." },
    Op { name: "host.has", since: FIRST, lua: None, params: &[p("capability", Ty::Str)], result: Some(Ty::Bool),
         doc: "Whether the host offers a capability." },
    Op { name: "time.clock", since: FIRST, lua: None, params: &[], result: Some(Ty::Num),
         doc: "Seconds since the plugin loaded, on the frame clock." },
    Op { name: "time.unix", since: FIRST, lua: None, params: &[], result: Some(Ty::Int),
         doc: "The game's time, as Unix seconds." },
];

impl Op {
    /// The operation's WIT function name: `chat.print` is `chat-print`.
    #[must_use]
    pub fn wit_name(&self) -> String {
        self.name.replace(['.', '_'], "-")
    }
}

/// Every action a plugin asks for by name (`act.request`), by name, each with the API version that
/// added it ([`ApiVersion::FIRST_RELEASED`] for one the first released host had). A name not here
/// is no action: the host answers it as no operation.
pub const ACTIONS: &[(&str, ApiVersion)] = &[
    ("act.appraise", FIRST),
    ("act.clear_selection", V0_9),
    ("act.close_container", V0_9),
    ("act.confirm", FIRST),
    ("act.select", FIRST),
    ("act.use", FIRST),
    ("act.use_on", FIRST),
    ("bindings.bind", V0_10),
    ("bindings.capture", V0_10),
    ("bindings.unbind", V0_10),
    ("character.raise_attribute", FIRST),
    ("character.raise_skill", FIRST),
    ("character.raise_vital", FIRST),
    ("character.set_option", FIRST),
    ("character.set_shortcut", V0_10),
    ("character.train_skill", V0_10),
    ("character.use_shortcut", V0_10),
    ("combat.attack", FIRST),
    ("combat.set_mode", FIRST),
    ("combat.stop", FIRST),
    ("craft.recipes", FIRST),
    ("files.import", FIRST),
    ("items.drop", FIRST),
    ("items.give", FIRST),
    ("items.inscribe", FIRST),
    ("items.merge", FIRST),
    ("items.move", FIRST),
    ("items.salvage", FIRST),
    ("items.split", FIRST),
    ("items.unwield", FIRST),
    ("items.wield", FIRST),
    ("magic.cast", FIRST),
    ("nav.autorun", FIRST),
    ("nav.face", FIRST),
    ("nav.follow", FIRST),
    ("nav.jump", FIRST),
    ("nav.motion", FIRST),
    ("nav.move_along", FIRST),
    ("nav.move_to", FIRST),
    ("nav.path", FIRST),
    ("nav.path_to", FIRST),
    ("nav.plan", FIRST),
    ("nav.release", V0_9),
    ("nav.rooms", V0_14),
    ("nav.sit", V0_17),
    ("nav.stop", FIRST),
    ("nav.where", V0_13),
    ("net.fetch", FIRST),
    ("quests.abandon", V0_10),
    ("quests.refresh_flags", V0_10),
    ("services.call", FIRST),
    ("session.logout", FIRST),
    ("session.quit", FIRST),
    ("session.select_character", FIRST),
    ("social.answer", V0_16),
    ("social.fellowship_create", FIRST),
    ("social.fellowship_dismiss", FIRST),
    ("social.fellowship_leader", FIRST),
    ("social.fellowship_openness", FIRST),
    ("social.fellowship_quit", FIRST),
    ("social.fellowship_recruit", FIRST),
    ("social.friend_add", FIRST),
    ("social.friend_remove", FIRST),
    ("trade.accept", FIRST),
    ("trade.add", FIRST),
    ("trade.close", FIRST),
    ("trade.decline", FIRST),
    ("trade.open", FIRST),
    ("trade.reset", FIRST),
    ("vendor.buy", FIRST),
    ("vendor.close", FIRST),
    ("vendor.fill_components", FIRST),
    ("vendor.sell", FIRST),
];

/// The contract version that added operation `name`; `None` when there is no such operation.
#[must_use]
pub fn op_since(name: &str) -> Option<ApiVersion> {
    OPS.iter().find(|o| o.name == name).map(|o| o.since)
}

/// The contract version that added action `name` ([`ACTIONS`]); `None` when there is no such
/// action.
#[must_use]
pub fn action_since(name: &str) -> Option<ApiVersion> {
    ACTIONS.iter().find(|(a, _)| *a == name).map(|(_, v)| *v)
}

/// The operation a WIT function name stands for.
#[must_use]
pub fn by_wit_name(name: &str) -> Option<&'static Op> {
    OPS.iter().find(|o| o.wit_name() == name)
}

/// The operation a compiled plugin's import `i` stands for: [`OPS`]'s `i`-th.
#[must_use]
pub fn import_op(i: usize) -> Option<&'static Op> {
    OPS.get(i)
}

/// The words of WIT itself: a name spelled as one is written with a `%` before it.
const WIT_KEYWORDS: &[&str] = &[
    "as",
    "async",
    "bool",
    "borrow",
    "char",
    "constructor",
    "enum",
    "export",
    "f32",
    "f64",
    "flags",
    "from",
    "func",
    "future",
    "import",
    "include",
    "interface",
    "list",
    "option",
    "own",
    "package",
    "record",
    "resource",
    "result",
    "s16",
    "s32",
    "s64",
    "s8",
    "static",
    "stream",
    "string",
    "tuple",
    "type",
    "u16",
    "u32",
    "u64",
    "u8",
    "use",
    "variant",
    "with",
    "world",
];

/// `name` as a WIT identifier: as it is, or with a `%` before it where it is one of WIT's words.
fn wit_ident(name: &str) -> String {
    if WIT_KEYWORDS.contains(&name) {
        format!("%{name}")
    } else {
        name.to_owned()
    }
}

fn wit_ty(t: Ty) -> String {
    match t {
        Ty::Bool => "bool".into(),
        Ty::Int => "s64".into(),
        Ty::Num => "f64".into(),
        Ty::Str => "string".into(),
        Ty::Value => "value".into(),
        Ty::Bytes => "list<u8>".into(),
        Ty::Opt(inner) => format!("option<{}>", wit_ty(*inner)),
    }
}

fn luau_ty(t: Ty) -> String {
    match t {
        Ty::Bool => "boolean".into(),
        Ty::Int | Ty::Num => "number".into(),
        Ty::Str => "string".into(),
        Ty::Value => "any".into(),
        Ty::Bytes => "buffer".into(),
        Ty::Opt(inner) => format!("{}?", luau_ty(*inner)),
    }
}

/// The WIT description of `game`'s compiled-plugin interface: the package, the `host` interface
/// (one function per operation, each answering `result<T, string>`, the error being what a Lua
/// plugin would see raised) and the world `plugin` a plugin's component targets.
#[must_use]
pub fn wit(game: Game) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// The {title} plugin interface for compiled plugins (WebAssembly components).\n\
         // Generated from the plugin API's schema; the Lua definitions come from the same schema.\n\
         // Do not edit: regenerate it (`docs/plugins/wasm.md` says how).\n\n\
         package {package}@{WIT_VERSION};\n\n\
         /// The host: every operation a plugin reaches. An operation that fails (a missing\n\
         /// permission, wrong arguments) answers `err` with the reason.\n\
         interface host {{\n    \
         /// Any value, as JSON text: a table, an array, a string, a number, a boolean or null.\n    \
         type value = string;",
        title = game.title(),
        package = game.wit_package(),
    );
    for op in game.ops() {
        let params: Vec<String> = op
            .params
            .iter()
            .map(|p| format!("{}: {}", wit_ident(p.name), wit_ty(p.ty)))
            .collect();
        let result = op.result.map_or_else(|| "_".to_owned(), wit_ty);
        let _ = writeln!(
            s,
            "\n    /// {}\n    {}: func({}) -> result<{}, string>;",
            op.doc,
            op.wit_name(),
            params.join(", "),
            result
        );
    }
    s.push_str("}\n\n");
    s.push_str(&wit_events(game));
    if game.declares_results() {
        s.push('\n');
        s.push_str(&wit_results(game));
    }
    let _ = writeln!(
        s,
        "\n\
         /// A compiled plugin.\n\
         world plugin {{\n    \
         import host;\n\n    \
         /// The plugin's start: what a Lua plugin's entry file does at its top level (subscribe to\n    \
         /// events, claim commands, declare windows).\n    \
         export init: func() -> result<_, string>;\n\n    \
         /// One event: its name and its data (JSON). Answers a value (JSON; `null` for none), which\n    \
         /// for `plugin.unload` is the state handed to the next load. The interface `events`\n    \
         /// describes each event's data.\n    \
         export deliver: func(event: string, data: string) -> result<string, string>;\n\
         }}"
    );
    s
}

/// `name` as a WIT name: `chat.line` is `chat-line`.
fn kebab(name: &str) -> String {
    name.replace(['.', '_'], "-")
}

/// The WIT name of an event's record: its name, the message stream's decoded messages `message`.
fn wit_event_name(e: &events::EventDef) -> String {
    if e.name == "messages.<name>" {
        "message".to_owned()
    } else {
        kebab(e.name)
    }
}

/// The records of the `events` interface: each written once, in order.
#[derive(Default)]
struct WitRecords {
    out: String,
}

impl WitRecords {
    /// The WIT type of `shape`, a field's of the record named `owner`; a map is a record of its
    /// own, named after its owner and the field.
    fn ty(&mut self, owner: &str, field: &str, shape: &events::Shape) -> String {
        use events::Shape;
        match shape {
            Shape::Bool => "bool".into(),
            Shape::Int => "s64".into(),
            Shape::Num => "f64".into(),
            Shape::Str | Shape::Words(_) => "string".into(),
            Shape::Any | Shape::Nil | Shape::Either(_) | Shape::Dict(_) => "value".into(),
            Shape::Bytes => "list<u8>".into(),
            Shape::Opt(inner) => {
                let t = self.ty(owner, field, inner);
                if t.starts_with("option<") {
                    t
                } else {
                    format!("option<{t}>")
                }
            }
            Shape::List(inner) => format!("list<{}>", self.ty(owner, field, inner)),
            Shape::Named(n) => kebab(n.name),
            Shape::Record(_) | Shape::Open(_) | Shape::Union(_) => {
                let name = format!("{owner}-{}", kebab(field));
                self.record(&name, "", shape);
                name
            }
        }
    }

    /// Field `f` of record `name` added to `fields`, once: a field two variants give different
    /// types is a `value`.
    fn field(
        &mut self,
        fields: &mut Vec<(String, String, String)>,
        name: &str,
        f: &events::Field,
        optional: bool,
    ) {
        let mut t = self.ty(name, f.name, &f.shape);
        if (optional || f.need == events::Need::Sometimes) && !t.starts_with("option<") {
            t = format!("option<{t}>");
        }
        match fields.iter_mut().find(|(n, _, _)| n == f.name) {
            Some((_, old, _)) if *old != t => *old = "option<value>".into(),
            Some(_) => {}
            None => fields.push((f.name.to_owned(), t, events::plain(f.doc))),
        }
    }

    /// The record `name` of a map shape; nothing for a map with no fields.
    fn record(&mut self, name: &str, doc: &str, shape: &events::Shape) {
        use events::Shape;
        let mut fields: Vec<(String, String, String)> = Vec::new();
        match shape {
            Shape::Record(fs) | Shape::Open(fs) => {
                for f in *fs {
                    self.field(&mut fields, name, f, false);
                }
            }
            Shape::Union(u) => {
                let words: Vec<String> =
                    u.variants.iter().map(|v| format!("`{}`", v.word)).collect();
                fields.push((
                    u.tag.to_owned(),
                    "string".into(),
                    format!(
                        "which of {}; the fields of the others are none",
                        words.join(", ")
                    ),
                ));
                for f in u.common {
                    self.field(&mut fields, name, f, false);
                }
                for v in u.variants {
                    for f in v.fields {
                        self.field(&mut fields, name, f, true);
                    }
                }
            }
            _ => return,
        }
        if fields.is_empty() {
            return;
        }
        let _ = writeln!(self.out);
        if !doc.is_empty() {
            let _ = writeln!(self.out, "    /// {doc}");
        }
        let _ = writeln!(self.out, "    record {name} {{");
        for (n, t, d) in fields {
            if !d.is_empty() {
                let _ = writeln!(self.out, "        /// {d}");
            }
            let _ = writeln!(self.out, "        {}: {t},", wit_ident(&kebab(&n)));
        }
        let _ = writeln!(self.out, "    }}");
    }
}

/// The WIT interface `events`: the shape of each event's data, which `deliver` hands as JSON. No
/// world imports it; it describes the JSON.
fn wit_events(game: Game) -> String {
    let mut r = WitRecords::default();
    for n in game.event_shapes() {
        r.record(&kebab(n.name), &events::plain(n.doc), &n.shape);
    }
    for e in game.events().chain(events::INTERNAL).chain(game.stream()) {
        let name = wit_event_name(e);
        let doc = format!("`{}`: {}", e.name, events::plain(e.doc));
        let doc = doc.trim_end_matches(": ");
        match e.data {
            events::Shape::Record([]) => {
                let _ = writeln!(r.out, "\n    // `{}` carries no fields.", e.name);
            }
            events::Shape::Record(_) | events::Shape::Open(_) | events::Shape::Union(_) => {
                r.record(&name, doc, &e.data);
            }
            events::Shape::Nil => {
                let _ = writeln!(r.out, "\n    // `{}` carries nothing (`null`).", e.name);
            }
            events::Shape::Bytes => {
                let _ = writeln!(
                    r.out,
                    "\n    // `{}` carries bytes: `deliver` is handed `null`, and `events-bytes` answers them.",
                    e.name
                );
            }
            other => {
                let t = r.ty(&name, "data", &other);
                let _ = writeln!(r.out, "\n    /// {doc}\n    type {name} = {t};");
            }
        }
    }
    format!(
        "/// The data of each event, which `deliver` hands as JSON: a record for each event, named\n\
         /// as the event is (`chat.line` is `chat-line`). An event's map may carry fields a later API\n\
         /// version adds. Nothing imports this interface; it describes the JSON.\n\
         interface events {{\n    \
         use host.{{value}};\n{}}}\n",
        r.out
    )
}

/// The WIT interface `results`: the shape of what each operation answers as a `value`, where the
/// schema declares it. No world imports it; it describes the JSON.
fn wit_results(game: Game) -> String {
    use events::Shape;
    let mut r = WitRecords::default();
    for n in results::NAMED {
        r.record(&kebab(n.name), &events::plain(n.doc), &n.shape);
    }
    for op in game.ops() {
        let Some(shape) = game.result_shape(op) else {
            continue;
        };
        let name = kebab(op.name);
        let doc = format!("`{}`: {}", op.name, op.doc);
        match shape {
            Shape::Opt(inner @ (Shape::Record(_) | Shape::Open(_))) => {
                r.record(&name, &doc, inner);
            }
            Shape::Record(_) | Shape::Open(_) => r.record(&name, &doc, shape),
            Shape::Nil => {
                let _ = writeln!(r.out, "\n    // `{}` answers nothing (`null`).", op.name);
            }
            other => {
                let t = r.ty(&name, "item", other);
                let _ = writeln!(r.out, "\n    /// {doc}\n    type {name} = {t};");
            }
        }
    }
    // The events' shapes a result holds (a place, a shortcut) are the `events` interface's records.
    let mut shared: Vec<&str> = Vec::new();
    for n in results::NAMED {
        events_named_in(&n.shape, &mut shared);
    }
    for op in game.ops() {
        if let Some(shape) = game.result_shape(op) {
            events_named_in(shape, &mut shared);
        }
    }
    let uses = if shared.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = shared.iter().map(|n| kebab(n)).collect();
        format!("    use events.{{{}}};\n", names.join(", "))
    };
    format!(
        "/// What each operation answering a `value` holds, where the schema declares it: a record or a\n\
         /// type for each, named as the operation is (`vendor.info` is `vendor-info`); for one that\n\
         /// answers a map or `null`, the map's record. A map may carry fields a later API version\n\
         /// adds. Nothing imports this interface; it describes the JSON.\n\
         interface results {{\n    \
         use host.{{value}};\n{uses}{}}}\n",
        r.out
    )
}

/// The names of the events' shared shapes ([`events::NAMED`]) that `shape` holds, each once, in
/// the order met.
fn events_named_in(shape: &events::Shape, out: &mut Vec<&'static str>) {
    use events::Shape;
    match shape {
        Shape::Named(n) => {
            if events::NAMED.iter().any(|e| e.name == n.name) && !out.contains(&n.name) {
                out.push(n.name);
            }
        }
        Shape::Opt(inner) | Shape::List(inner) | Shape::Dict(inner) => {
            events_named_in(inner, out);
        }
        Shape::Either(shapes) => shapes.iter().for_each(|s| events_named_in(s, out)),
        Shape::Record(fields) | Shape::Open(fields) => {
            fields.iter().for_each(|f| events_named_in(&f.shape, out));
        }
        Shape::Union(u) => {
            u.common.iter().for_each(|f| events_named_in(&f.shape, out));
            for v in u.variants {
                v.fields.iter().for_each(|f| events_named_in(&f.shape, out));
            }
        }
        _ => {}
    }
}

/// The Luau type definitions (for a Luau language server) of `game`'s Lua functions that are
/// host operations one to one, grouped by namespace. The rest of the Lua API (events, promises,
/// handles, the libraries) is Lua itself and described in the spec (`docs/plugins/api.md`).
#[must_use]
pub fn luau_definitions(game: Game) -> String {
    let mut by_ns: std::collections::BTreeMap<&str, Vec<(&str, &Op)>> = Default::default();
    for op in game.ops() {
        if let Some((ns, name)) = op.lua.and_then(|l| l.split_once('.')) {
            by_ns.entry(ns).or_default().push((name, op));
        }
    }
    let mut s = format!(
        "-- Luau definitions of the {} plugin API's functions that are host operations one to\n\
         -- one. Generated from the plugin API's schema, the same schema as the WIT interface.\n\
         -- Do not edit: regenerate it (`docs/plugins/wasm.md` says how).\n",
        game.title()
    );
    if game.declares_results() {
        s.push_str(&luau_results(game));
    }
    for (ns, fns) in by_ns {
        let _ = writeln!(s, "\ndeclare {ns}: {{");
        for (name, op) in fns {
            let params: Vec<String> = op
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name.replace('-', "_"), luau_ty(p.ty)))
                .collect();
            let result = luau_answer(game, op);
            let _ = writeln!(
                s,
                "\t-- {}\n\t{name}: ({}) -> {result},",
                op.doc,
                params.join(", ")
            );
        }
        if ns == "game" && game == Game::Dereth {
            let names: Vec<String> = crate::slots::EQUIPMENT_SLOTS
                .iter()
                .map(|(name, _)| format!("{name}: number"))
                .collect();
            let _ = writeln!(
                s,
                "\t-- The equipment slots by name, each its bit of the location mask `obj.slot` and \
                 an object's int 9 hold (`docs/plugins/api.md`).\n\tslots: {{ {} }},",
                names.join(", ")
            );
        }
        s.push_str("}\n");
    }
    s.push_str(&luau_events(game));
    s
}

/// The words of Lua itself: a table type's key spelled as one is written `["key"]`.
const LUA_KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local",
    "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// The Luau type name of an event's table: `chat.line` is `ChatLineEvent`.
fn luau_event_name(name: &str) -> String {
    if name == "messages.<name>" {
        return "MessageEvent".to_owned();
    }
    pascal(name) + "Event"
}

/// `name` in Luau's type case: `hand_back` is `HandBack`.
fn pascal(name: &str) -> String {
    name.split(['.', '_'])
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// The Luau type of `shape`, as a Lua handler receives it.
fn luau_shape(shape: &events::Shape) -> String {
    use events::Shape;
    match shape {
        Shape::Bool => "boolean".into(),
        Shape::Int | Shape::Num => "number".into(),
        Shape::Str => "string".into(),
        Shape::Any => "any".into(),
        Shape::Bytes => "buffer".into(),
        Shape::Nil => "nil".into(),
        Shape::Opt(inner) => {
            let t = luau_shape(inner);
            if t.ends_with('?') {
                t
            } else if t.contains(" | ") {
                format!("({t})?")
            } else {
                format!("{t}?")
            }
        }
        Shape::Words(words) => words
            .iter()
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>()
            .join(" | "),
        Shape::Either(shapes) => shapes
            .iter()
            .map(luau_shape)
            .collect::<Vec<_>>()
            .join(" | "),
        Shape::List(inner) => format!("{{ {} }}", luau_shape(inner)),
        Shape::Dict(inner) => format!("{{ [string]: {} }}", luau_shape(inner)),
        Shape::Record(fields) | Shape::Open(fields) => luau_table(&[fields], None),
        Shape::Union(u) => u
            .variants
            .iter()
            .map(|v| luau_table(&[u.common, v.fields], Some((u.tag, v.word))))
            .collect::<Vec<_>>()
            .join(" | "),
        Shape::Named(n) => pascal(n.name),
    }
}

/// A table type of these fields, with `tag` first when given.
fn luau_table(parts: &[&[events::Field]], tag: Option<(&str, &str)>) -> String {
    let mut items: Vec<String> = Vec::new();
    if let Some((k, w)) = tag {
        items.push(format!("{k}: \"{w}\""));
    }
    for f in parts.iter().flat_map(|p| p.iter()) {
        let mut t = luau_shape(&f.shape);
        if f.need == events::Need::Sometimes && !t.ends_with('?') {
            t = if t.contains(" | ") {
                format!("({t})?")
            } else {
                format!("{t}?")
            };
        }
        let key = if LUA_KEYWORDS.contains(&f.name) {
            format!("[\"{}\"]", f.name)
        } else {
            f.name.to_owned()
        };
        items.push(format!("{key}: {t}"));
    }
    if items.is_empty() {
        "{}".to_owned()
    } else {
        format!("{{ {} }}", items.join(", "))
    }
}

/// What `op`'s Lua function answers, as the Luau definitions of `game` spell it: the declared
/// shape of its result where there is one (a table's by its type's name), else its type.
#[must_use]
pub fn luau_answer(game: Game, op: &Op) -> String {
    match game.result_shape(op) {
        Some(shape) => luau_result(op, shape),
        None => op.result.map_or_else(|| "()".to_owned(), luau_ty),
    }
}

/// Whether `shape` has a map of its own fields in it, rather than by a shared shape's name.
fn holds_map(shape: &events::Shape) -> bool {
    use events::Shape;
    match shape {
        Shape::Record(_) | Shape::Open(_) | Shape::Union(_) => true,
        Shape::Opt(inner) | Shape::List(inner) | Shape::Dict(inner) => holds_map(inner),
        Shape::Either(shapes) => shapes.iter().any(holds_map),
        _ => false,
    }
}

/// The Luau type of what `op` answers, declared as `shape`: the type itself, or for one holding
/// a map the name of its type ([`luau_results`]).
fn luau_result(op: &Op, shape: &events::Shape) -> String {
    if holds_map(shape) {
        pascal(op.name) + "Result"
    } else {
        luau_shape(shape)
    }
}

/// The Luau types of the tables `game`'s Lua functions answer, where the schema declares them.
fn luau_results(game: Game) -> String {
    let mut s = String::from(
        "\n-- The tables the functions below answer (`docs/plugins/reference/operations.md`).\n\
         -- A table may carry fields a later API version adds.\n",
    );
    for n in results::NAMED {
        let _ = writeln!(
            s,
            "\n-- {}\ntype {} = {}",
            events::plain(n.doc),
            luau_shape(&events::Shape::Named(n)),
            luau_shape(&n.shape)
        );
    }
    for op in game.ops().filter(|o| o.lua.is_some()) {
        let Some(shape) = game.result_shape(op) else {
            continue;
        };
        if holds_map(shape) {
            let _ = writeln!(
                s,
                "\n-- `{}`: {}\ntype {} = {}",
                op.name,
                op.doc,
                luau_result(op, shape),
                luau_shape(shape)
            );
        }
    }
    s
}

/// The Luau types of `game`'s events' tables, and `on`, `off` and, where the game has a message
/// stream, `messages`, typed by them.
fn luau_events(game: Game) -> String {
    let spec = match game {
        Game::Dereth => "docs/plugins/events.md",
        Game::Auberean => "docs/plugins/auberean.md",
    };
    let mut s = format!(
        "\n-- The table each event's handler receives (`{spec}`). A table may carry\n\
         -- fields a later API version adds.\n",
    );
    for n in game.event_shapes() {
        let _ = writeln!(
            s,
            "\n-- {}\ntype {} = {}",
            events::plain(n.doc),
            luau_shape(&events::Shape::Named(n)),
            luau_shape(&n.shape)
        );
    }
    let stream = game.stream();
    for e in game.events().chain(stream) {
        let doc = format!("`{}`: {}", e.name, events::plain(e.doc));
        let _ = writeln!(
            s,
            "\n-- {}\ntype {} = {}",
            doc.trim_end_matches(": "),
            luau_event_name(e.name),
            luau_shape(&e.data)
        );
    }
    let overload = |name: &str, t: &str| {
        format!("((name: \"{name}\", fn: (event: {t}) -> ...any) -> (event: {t}) -> ...any)")
    };
    let mut on: Vec<String> = game
        .events()
        .chain(stream.iter().take(2))
        .map(|e| overload(e.name, &luau_event_name(e.name)))
        .collect();
    let any_message =
        "((name: string, fn: (event: MessageEvent) -> ...any) -> (event: MessageEvent) -> ...any)";
    if stream.is_empty() {
        let _ = write!(
            s,
            "\n-- Calls `fn(event)` for each event `name`; answers `fn`.\ndeclare on:\n\t{}\n\n\
             -- Stops that; answers whether it was registered.\n\
             declare off: (name: string, fn: (...any) -> ...any) -> boolean\n",
            on.join("\n\t& "),
        );
        return s;
    }
    on.push(any_message.to_owned());
    let mut on_message: Vec<String> = stream
        .iter()
        .take(2)
        .map(|e| {
            overload(
                e.name.trim_start_matches("messages."),
                &luau_event_name(e.name),
            )
        })
        .collect();
    on_message.push(any_message.to_owned());
    let _ = write!(
        s,
        "\n-- Calls `fn(event)` for each event `name`; answers `fn`. A message's name is any other\n\
         -- `messages.<name>`.\ndeclare on:\n\t{}\n\n\
         -- Stops that; answers whether it was registered.\n\
         declare off: (name: string, fn: (...any) -> ...any) -> boolean\n\n\
         -- The message stream.\ndeclare messages: {{\n\
         \t-- Calls `fn(event)` for each message `name` (`any` for every one); answers `fn`.\n\
         \ton:\n\t\t{},\n\
         \t-- Stops that; answers whether it was registered.\n\
         \toff: (name: string, fn: (...any) -> ...any) -> boolean,\n\
         \t-- The stream's own version, which follows the decoders.\n\
         \tversion: number,\n}}\n",
        on.join("\n\t& "),
        on_message.join("\n\t\t& "),
    );
    s
}

#[cfg(test)]
mod tests {
    use super::{action_since, by_wit_name, luau_definitions, op_since, wit, ACTIONS, OPS};
    use crate::game::Game;

    #[test]
    fn every_operation_has_a_distinct_wit_name_and_few_enough_flat_parameters() {
        let mut seen = std::collections::BTreeSet::new();
        for op in OPS {
            assert!(seen.insert(op.wit_name()), "{} twice", op.name);
            assert_eq!(by_wit_name(&op.wit_name()).map(|o| o.name), Some(op.name));
            // Each parameter flattens to at most three core values; sixteen is the most an import
            // takes directly.
            assert!(
                op.params.len() * 3 < 16,
                "{} has too many parameters",
                op.name
            );
        }
        assert!(wit(Game::Dereth).contains(
            "chat-print: func(text: string, style: option<string>) -> result<_, string>;"
        ));
        assert!(
            wit(Game::Dereth).contains("magic-known: func(%from: option<s64>, count: option<s64>)"),
            "a parameter named as one of WIT's words is written with a %"
        );
    }

    #[test]
    fn every_item_is_dated_between_the_first_release_and_this_version() {
        use crate::version::ApiVersion;
        let dated = |what: &str, v: ApiVersion| {
            assert!(
                v >= ApiVersion::FIRST_RELEASED && v <= ApiVersion::CURRENT,
                "{what}: {v}"
            );
        };
        for op in OPS {
            dated(op.name, op.since);
        }
        for e in crate::Game::ALL.iter().flat_map(|g| g.events()) {
            dated(e.name, e.since);
        }
        for c in crate::HostCapability::ALL {
            dated(c.name(), c.since());
        }
        for (i, (a, v)) in ACTIONS.iter().enumerate() {
            dated(a, *v);
            // By name, so each is listed once.
            assert!(
                ACTIONS[..i].iter().all(|(b, _)| b < a),
                "{a} out of order or twice"
            );
        }
        assert_eq!(op_since("ui.camera"), Some(ApiVersion::new(0, 10)));
        assert_eq!(op_since("chat.print"), Some(ApiVersion::FIRST_RELEASED));
        assert_eq!(op_since("no.such"), None);
        assert_eq!(
            action_since("character.train_skill"),
            Some(ApiVersion::new(0, 10))
        );
        assert_eq!(action_since("act.use"), Some(ApiVersion::FIRST_RELEASED));
        assert_eq!(action_since("act.teleport"), None);
    }

    #[test]
    fn each_games_interface_is_generated_under_its_own_package_with_its_own_operations() {
        let dereth = wit(Game::Dereth);
        assert!(dereth.starts_with("// The Dereth plugin interface"));
        assert!(dereth.contains("package dereth:plugin@0.19.0;"));
        let auberean = wit(Game::Auberean);
        assert!(auberean.starts_with("// The Auberean plugin interface"));
        assert!(auberean.contains("package auberean:plugin@0.19.0;"));
        assert!(auberean.contains("task-timer: func(") && !auberean.contains("magic-known: func("));
        let defs = luau_definitions(Game::Auberean);
        assert!(defs.contains("declare task:") && !defs.contains("declare magic:"));
        assert!(luau_definitions(Game::Dereth).contains("declare magic:"));
    }
}
