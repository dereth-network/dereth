-- Luau definitions of the Dereth plugin API's functions that are host operations one to
-- one. Generated from the plugin API's schema, the same schema as the WIT interface.
-- Do not edit: regenerate it (`docs/plugins/wasm.md` says how).

-- The tables the functions below answer (`docs/plugins/reference/operations.md`).
-- A table may carry fields a later API version adds.

-- a spell of the spell table, as `magic.spell` gives it
type Spell = { id: number, name: string, icon: number?, known: boolean, school: number, level: number, category: number?, description: string?, difficulty: number?, mana: number?, range: number?, duration: number?, beneficial: boolean }

-- a row of the open vendor's stock or of a basket, as `vendor.info` gives it
type VendorRow = { id: number, name: string, price: number, amount: number, unlimited: boolean?, wcid: number?, icon: number?, type: number?, stack: number?, max_stack: number?, value: number?, burden: number?, pack_slot: boolean? }

-- a contract the character holds, as `quests.get` gives it
type Quest = { id: number, stage: number, state: "available" | "in_progress" | "waiting" | "done" | "other", step: number?, ready_in: number?, ready_at: number?, timer_left: number?, timer_ends_at: number?, name: string?, description: string?, status: string?, contact: string?, contact_place: Place?, area_place: Place? }

-- a quest flag the server lists for the character, as `quests.flags` gives it
type QuestFlag = { name: string, solves: number, last_solved: number, message: string?, max_solves: number?, delay: number?, ready_at: number? }

-- `vendor.info`: The open vendor, or null.
type VendorInfoResult = { id: number, name: string?, buy_rate: number, sell_rate: number, currency: { wcid: number, name: string, server_count: number }?, money: number, buys: { types: number, min_value: number?, max_value: number?, magic: boolean }, stock: { VendorRow }, buy_list: { VendorRow }, sell_list: { VendorRow } }?

-- `trade.info`: The open trade, or null.
type TradeInfoResult = { partner: number?, partner_name: string, mine: { number }, theirs: { number }, accepted: boolean, partner_accepted: boolean }?

-- `magic.known`: The character's spell book, in id order: every spell it knows that the spell table has, or `count` of them from the `from`th (from 1).
type MagicKnownResult = { { id: number, name: string, school: number, level: number, category: number?, difficulty: number?, mana: number? } }

-- `quests.flags`: The character's quest flags as the server last listed them (`{ state = "shared", flags, read_at }`), or that it does not share them (`{ state = "unavailable", why }`); null before the first answer. `quests.refresh_flags()` asks. Needs `quests.flags`.
type QuestsFlagsResult = ({ state: "shared", flags: { QuestFlag }, read_at: number } | { state: "unavailable", why: "not_enabled" | "no_answer" })?

-- `toolbar.get`: The game's shortcut bar: `{ slots }`, each slot that holds something with its `slot` (1 to 18), `kind` (`item`, or `spell` for a spell alone), `item` or `spell`, the object's `name` and `icon`; null before the character is in the world. Needs `toolbar`.
type ToolbarGetResult = { slots: { Shortcut } }?

-- `bindings.check`: What giving `target` the key `token` stands for (from `bindings.capture`) would do, as `bindings.bind` would: `{ state = "free" }`, `{ state = "unchanged" }` (it has the key), `{ state = "taken", from }` (it would come off each of `from`), or `{ state = "refused", from }` (one of `from` is the game's own and keeps it). Each of `from` is an action's name, or `{ command, plugin }`. Needs `bindings`.
type BindingsCheckResult = { state: "free" } | { state: "unchanged" } | { state: "taken", from: { string | { command: string, plugin: string } } } | { state: "refused", from: { string | { command: string, plugin: string } } }

-- `text.match`: The first match of a pattern in a text, with its groups, or null.
type TextMatchResult = { text: string, groups: { string }, named: { [string]: string } }?

-- `session.info`: The session: its phase, the character list, portal space.
type SessionInfoResult = { characters: { { id: number, name: string } }, world: string?, account: string?, phase: "offline" | "connecting" | "character_select" | "entering" | "in_world" | "disconnected", portal_space: boolean, context: "world" | "pregame" | "chargen" }

-- `services.list`: The services this plugin may call: `{ plugin, service }` each.
type ServicesListResult = { { plugin: string, service: string } }

-- `policy.info`: The world's plugin policy.
type PolicyInfoResult = { published: boolean, rules: { [string]: "allow" | "interactive-only" | "deny" }, peers_local: number?, notes: string? }

-- `world.light`: The ambient light the world is drawn with now and without the floor, and the floor, each `0xRRGGBB`; null while no world is drawn. Needs `world.light`.
type WorldLightResult = { ambient: number, without_floor: number, floor: number }?

declare audio: {
	-- Play a sound once: one of the game's own by its id (`0x0AXXXXXX`), or a WAV file of the plugin's package by its path; at `volume`, from 0 to 1 (1 when absent), under the player's own sound settings. Needs `audio.play`, and the `audio.play` permission named in the manifest.
	play: (sound: any, volume: number?) -> (),
}

declare bindings: {
	-- The keys on `target` as the shown interface's key page names them (`Ctrl+F5`), in the order they were given; empty for none. `target` is one of the game's actions the player may give a key, by its name (`UseQuickSlot_5`), or `{ command = "…" }`, a line of one of the plugin's own commands as typed after the `/`. Needs `bindings`.
	of: (target: any) -> { string },
	-- What giving `target` the key `token` stands for (from `bindings.capture`) would do, as `bindings.bind` would: `{ state = "free" }`, `{ state = "unchanged" }` (it has the key), `{ state = "taken", from }` (it would come off each of `from`), or `{ state = "refused", from }` (one of `from` is the game's own and keeps it). Each of `from` is an action's name, or `{ command, plugin }`. Needs `bindings`.
	check: (target: any, token: number) -> BindingsCheckResult,
}

declare chat: {
	-- Print a line in the chat window, for the player only; `style` is a chat kind.
	print: (text: string, style: string?) -> (),
	-- Say a line, or type a command, as the player would in the chat bar.
	say: (text: string) -> (),
}

declare commands: {
	-- Give up a claimed `/verb`.
	remove: (verb: string) -> (),
}

declare files: {
	-- A text file of the plugin's own package.
	package: (path: string) -> string?,
	-- Every file of the plugin's own package, by path.
	package_list: () -> { string },
	-- A text file of the plugin's data folder (the player's files for it), or null.
	data: (path: string) -> string?,
	-- Every file in the plugin's data folder, by path.
	data_list: () -> { string },
	-- Save a text file to the plugin's data folder (at most 4 MiB, 1000 files).
	save_data: (path: string, text: string) -> boolean,
	-- Publish a replaceable snapshot in the plugin's data folder (64 KiB, visible paths up to 512 bytes). A disk host can publish in the background, keeping only the latest pending update per path. True on acceptance, false if a previous write to the path failed. Use files.save_data for immediate readback.
	publish_data: (path: string, text: string) -> boolean,
}

declare game: {
	-- The character's own integer property `key`, or null.
	player_int: (key: number) -> number?,
	-- Set a floor under the ambient light the world is drawn with, `0xRRGGBB`: each channel is drawn at least that bright from the next frame; 0 takes the floor away. One floor for every plugin, the last one set; it goes when the plugin that set it stops. Drawing only, in this client. Needs `world.light`.
	light_floor: (floor: number) -> (),
	-- The ambient light the world is drawn with now and without the floor, and the floor, each `0xRRGGBB`; null while no world is drawn. Needs `world.light`.
	light: () -> WorldLightResult,
	-- The equipment slots by name, each its bit of the location mask `obj.slot` and an object's int 9 hold (`docs/plugins/api.md`).
	slots: { head_wear: number, chest_wear: number, abdomen_wear: number, upper_arm_wear: number, lower_arm_wear: number, hand_wear: number, upper_leg_wear: number, lower_leg_wear: number, foot_wear: number, chest_armor: number, abdomen_armor: number, upper_arm_armor: number, lower_arm_armor: number, upper_leg_armor: number, lower_leg_armor: number, neck_wear: number, wrist_wear_left: number, wrist_wear_right: number, finger_wear_left: number, finger_wear_right: number, melee_weapon: number, shield: number, missile_weapon: number, missile_ammo: number, held: number, two_handed: number, trinket: number, cloak: number, sigil_one: number, sigil_two: number, sigil_three: number, armor: number, clothing: number, wearable: number, weapon: number },
}

declare magic: {
	-- A spell of the spell table, or null.
	spell: (spell: number) -> Spell?,
	-- Every spell of the spell table with this name, case aside, as `magic.spell` gives each: the ones the character knows first, then the rest, each in id order. One name can be several spells.
	find: (name: string) -> { Spell },
	-- The character's spell book, in id order: every spell it knows that the spell table has, or `count` of them from the `from`th (from 1).
	known: (from: number?, count: number?) -> MagicKnownResult,
}

declare nav: {
	-- The plugin moving the character, or none.
	owner: () -> string?,
	-- The journey this plugin has under way (its legs, the leg being carried out, where that leg goes, the way still to go, the goal), or null.
	journey: () -> any,
	-- Show or hide the host's drawing of this plugin's journey (the arrow, the way on the map and radar); false when it has none.
	show_journey: (on: boolean) -> boolean,
	-- The portals and places the client knows whose names have words beginning with each word of `text` (every one when it is empty), nearest first: `{ total, items, from }`, the nearest `limit` (8 unless given) of the `total` there are, each as `nav.known_portals` or `nav.known_places` gives it with `list` (`portal` or `place`) and `far`, its distance in meters. `opts`: `kind`, a kind or a list of kinds; `portals` and `places` (false leaves that list out); `near` and `within` as `nav.known_portals` takes them. Measured where each is in the world: what stands in a dungeon is where a portal into it stands, and from inside a dungeon what is in it comes first, measured along it; `from` is the place in the world the rest were measured from. Indexed by the host, so it costs the few it answers, not the world's thousands.
	search: (text: string, opts: any?) -> any,
	-- How many portals and places the client knows of this world, by where each was learned: `{ portals = { learned, published, hint }, places = { data, learned, published, hint } }`, a source left out when none is known from it. `hint` is the era's package; `data`, the places the game's data names.
	knowledge: () -> any,
	-- The portals this world's store knows: where each stands and sends, how it is known (learned, published, hint), its uses, failures and level range, and why it was retired. A `filter` keeps those whose name holds `name`, standing in `landblock` (a landblock id; a portal leading into it too), within `within` meters of `near` (the character when left out), nearest first when measured, at most `limit` (never more than 250) from the `from`th (counting from 1). An ask with none of `name`, `landblock` and `within` narrows nothing: it answers a page, the `limit` (100 unless given) nearest `near` or the character, from the `from`th, in name order where there is nowhere to measure from. The next page starts at `from + limit`; a page shorter than its `limit` is the last. A world knows thousands: read it a page at a time, never whole.
	known_portals: (filter: any?) -> any,
	-- The places the client knows of this world: the towns, landmarks and houses the game's data names, and each lifestone, portal, vendor, person and house it was shown or the server publishes, where it stands, how it is known, when it was seen, and a house's owner. A `filter` as `nav.known_portals` takes, paged the same way, and `kind`, a kind or a list of kinds (which narrows the list).
	known_places: (filter: any?) -> any,
	-- Where the character's recalls land it: each recall (`spell <id>`, `lifestone`, `marketplace`, `house`, `mansion`, `allegiance`) and its landing, learned from its uses and from what sets it (a tie, a lifestone, the last portal taken).
	recalls: () -> any,
}

declare permissions: {
	-- Seconds left of the activation the player's last gesture gave.
	activation: () -> number,
	-- Whether the plugin may use what a permission covers: every one but net.http, which its manifest must name.
	has: (permission: string) -> boolean,
}

declare policy: {
	-- The world's plugin policy.
	info: () -> PolicyInfoResult,
}

declare quests: {
	-- Every contract the character holds, as the game's quest tracker keeps it, in id order: each as `quests.get` gives it. Empty until the server sends some; a server sends none for a character holding none. Needs `quests`.
	list: () -> { Quest },
	-- The contract with this number the character holds, or null. Needs `quests`.
	get: (id: number) -> Quest?,
	-- The character's quest flags as the server last listed them (`{ state = "shared", flags, read_at }`), or that it does not share them (`{ state = "unavailable", why }`); null before the first answer. `quests.refresh_flags()` asks. Needs `quests.flags`.
	flags: () -> QuestsFlagsResult,
}

declare regex: {
	-- The first match of a pattern in a text, with its groups, or null.
	match: (pattern: string, text: string, ignore_case: boolean) -> TextMatchResult,
}

declare retail_ui: {
	-- Open one of the game's own pages (`inventory`, `character`, `spellbook`, `effects`, `map`, `social`, `quests`, `character_info`, `options`, `help`), after the player's click or command: false when this interface has no such page. It opens at the next frame.
	open: (page: string) -> boolean,
	-- Close one of the game's own pages: false when this interface has no such page. It closes at the next frame.
	close: (page: string) -> boolean,
	-- The game's own pages this interface has, each with whether it is open: `{ [page] = open }`.
	pages: () -> any,
}

declare services: {
	-- The services this plugin may call: `{ plugin, service }` each.
	list: () -> ServicesListResult,
}

declare session: {
	-- The session: its phase, the character list, portal space.
	info: () -> SessionInfoResult,
}

declare social: {
	-- Whether the plugin wants its fellows' vitals live, whatever pages are open: until it says false or stops, for each character it runs with. True again asks the server for the whole fellowship anew, at most once a second.
	fellowship_watch: (on: boolean) -> (),
	-- Tell an object, a player or a creature, a line by its id, so that an NPC hears it. It counts in the plugin's chat allowance and is never read as a command.
	tell: (object: number, text: string) -> (),
}

declare status: {
	-- Publish a value under one of the plugin's keys on the status board, or withdraw it with none. A key is letters, digits, `_`, `-` and `.`, at most 64 bytes; a value is a plain value (no bytes), at most 1 KiB as JSON; a plugin publishes at most 64 keys; needs `status`.
	publish: (key: string, value: any?) -> (),
	-- The value a plugin publishes under a key, or null; needs `status` and the `plugins.call` permission.
	read: (plugin: string, key: string) -> any,
	-- Every value a plugin publishes, by key (empty when it publishes none); needs `status` and the `plugins.call` permission.
	read_all: (plugin: string) -> any,
	-- Hear each change of a plugin's values as `status.changed`, at the frame after the one it changed in, once for each key with its last value. Not the plugin's own; at most 64 plugins; needs `status` and the `plugins.call` permission.
	subscribe: (plugin: string) -> (),
	-- Stop hearing a plugin's changes; needs `status` and the `plugins.call` permission.
	unsubscribe: (plugin: string) -> (),
}

declare task: {
	-- Cancel a timer.
	cancel: (timer: number) -> (),
	-- The milliseconds of its time budget the entry in progress has left; 0 once it has run out.
	budget_left: () -> number,
}

declare toolbar: {
	-- The game's shortcut bar: `{ slots }`, each slot that holds something with its `slot` (1 to 18), `kind` (`item`, or `spell` for a spell alone), `item` or `spell`, the object's `name` and `icon`; null before the character is in the world. Needs `toolbar`.
	get: () -> ToolbarGetResult,
}

declare trade: {
	-- The open trade, or null.
	info: () -> TradeInfoResult,
}

declare ui: {
	-- Put a game object on the pointer, as the player picking it up would, while the player holds a button down on one of the plugin's windows of its own drawing: let go over the host's windows or the world, the host does what its own drop does there; over a plugin's window, that plugin hears `ui.dropped`. `ui.drag_ended` tells how it ended; needs `ui.drag`.
	drag: (object: number) -> (),
	-- Show a line briefly at the top of the screen with the plugin's name (1 to 30 seconds, 5 when left out; three at once a plugin).
	toast: (text: string, seconds: number?) -> (),
	-- Press (`pressed` true) or let go of one of the game's camera controls, as its own key: `turn_left`, `turn_right`, `raise`, `lower`, `closer` and `farther` go on until let go, `default` and `first_person` act on the press; a plugin's held controls are let go of when it stops. Needs the `ui.camera` permission named in the manifest, on a host with `ui.camera`.
	camera: (control: string, pressed: boolean) -> (),
	-- What the plugin bar shows the plugin doing: running, paused or idle.
	status: (status: string) -> (),
}

declare vendor: {
	-- The open vendor, or null.
	info: () -> VendorInfoResult,
}

-- The table each event's handler receives (`docs/plugins/events.md`). A table may carry
-- fields a later API version adds.

-- a place in the world, as `world.object_moved` and the journeys give it
type Place = { cell: number, x: number, y: number, z: number, heading: number, ns: number?, ew: number? }

-- a place on the map, to a thousandth
type Coords = { ns: number, ew: number }

-- a door that stopped a journey (a shut door)
type Door = { object: number, name: string?, why: "locked" | "no_answer" | "no_lever" | "lever_failed", resist: number? }

-- one leg of a journey (nav)
type Leg = { kind: "walk", to: Place, path: { Place } } | { kind: "door", object: number, to: Place } | { kind: "portal", name: string, from: Place, source: "hint" | "published" | "learned", class: number?, to: Place? } | { kind: "recall", name: string, recall: string, to: Place, item: number? } | { kind: "hand_back", name: string, token: string, from: Place, to: Place } | { kind: "drop", from: Place, to: Place, height: number }

-- a slot of the game's shortcut bar that holds something, as `toolbar.get` gives it
type Shortcut = { slot: number, kind: "item" | "spell", item: number?, spell: number?, name: string?, icon: number? }

-- `session.pregame`: the character list is up, after connecting and after each log-off; the same table as `session.info()`
type SessionPregameEvent = { characters: { { id: number, name: string } }, world: string?, account: string?, phase: "offline" | "connecting" | "character_select" | "entering" | "in_world" | "disconnected", portal_space: boolean, context: "world" | "pregame" | "chargen" }

-- `session.login`
type SessionLoginEvent = { id: number, character: string }

-- `session.login_failed`: the server refused an entry (see pre-game)
type SessionLoginFailedEvent = { code: number, reason: "logon" | "account_login" | "server_crash" | "logoff" | "delete" | "account_invalid" | "account_missing" | "enter_game_generic" | "account_stressed" | "character_in_world" | "player_account_missing" | "character_not_owned" | "character_in_world_server" | "old_character" | "corrupt_character" | "start_server_down" | "could_not_place_character" | "server_full" | "character_locked" | "subscription_expired" | "other" }

-- `session.enter_world`
type SessionEnterWorldEvent = { id: number }

-- `session.portal_enter`: the character entered portal space (a teleport, or the arrival in the world at login)
type SessionPortalEnterEvent = {}

-- `session.portal_exit`: the character has been placed at the teleport's destination
type SessionPortalExitEvent = {}

-- `session.logout`
type SessionLogoutEvent = {}

-- `session.disconnect`: the connection ended
type SessionDisconnectEvent = {}

-- `session.world_policy`
type SessionWorldPolicyEvent = { published: boolean, rules: { [string]: "allow" | "interactive-only" | "deny" } }

-- `world.object_created`
type WorldObjectCreatedEvent = { id: number, name: string?, class: string? }

-- `world.object_changed`: an object's first frame sets its baseline
type WorldObjectChangedEvent = { id: number, changed: { "name" | "stack" | "value" | "burden" | "container" | "wielder" | "icon" | "slot" | "uses" | "flags" | "appraisal" | "health" } }

-- `world.object_moved`: said when an object with a place in the world is a metre or more from where the last one put it; its first place sets the baseline, and an object taken into a container is forgotten
type WorldObjectMovedEvent = { id: number, position: Place, moved: number }

-- `world.object_removed`
type WorldObjectRemovedEvent = { id: number }

-- `world.selection_changed`
type WorldSelectionChangedEvent = { id: number?, previous: number?, source: "client" | "keyboard" | "mouse" | "plugin" | "unknown", plugin: string? }

-- `character.vital`
type CharacterVitalEvent = { vital: "health" | "stamina" | "mana", current: number, max: number, previous: number }

-- `character.xp`
type CharacterXpEvent = { total: number, unassigned: number, gained: number }

-- `character.luminance`
type CharacterLuminanceEvent = { earned: number, max: number, gained: number }

-- `character.death`: the character died (its count of deaths rose)
type CharacterDeathEvent = { deaths: number }

-- `character.enchantment_added`
type CharacterEnchantmentAddedEvent = { spell: number, name: string, remaining: number? }

-- `character.enchantment_removed`
type CharacterEnchantmentRemovedEvent = { spell: number, name: string }

-- `character.fellowship`: a fellow's vitals are `world.object_changed` with `health`, and `game.player.fellowship`
type CharacterFellowshipEvent = { change: "joined" | "left" | "changed", name: string?, members: { number } }

-- `quests.changed`: after the change: `quests.list` answers the new list. Unlike the character's other values, the contracts the server sends at login are announced, as `added`. Needs `quests`
type QuestsChangedEvent = { added: { number }, updated: { number }, removed: { number } }

-- `quests.flags_changed`: the server's answer about the character's quest flags changed: a request answered, or the player's own `@myquests` naming a flag; `quests.flags()` reads it. Needs `quests.flags`
type QuestsFlagsChangedEvent = { state: "shared" | "unavailable" }

-- `toolbar.changed`: a slot of the shortcut bar changed: something put in or taken out, by the player, a plugin or the server, or the bar arriving at login. Needs `toolbar`
type ToolbarChangedEvent = { slots: { Shortcut } }

-- `inventory.container_opened`: its contents have arrived
type InventoryContainerOpenedEvent = { id: number }

-- `inventory.container_closed`
type InventoryContainerClosedEvent = { id: number }

-- `inventory.item_added`
type InventoryItemAddedEvent = { id: number, container: number }

-- `inventory.item_removed`
type InventoryItemRemovedEvent = { id: number }

-- `inventory.item_moved`
type InventoryItemMovedEvent = { id: number, container: number, previous: number }

-- `items.appraised`: an appraisal arrived, whoever asked for it
type ItemsAppraisedEvent = { id: number }

-- `craft.confirm`: the server asks whether to go on with a combine this plugin sent (`act.use_on`), as it does when the character's craft dialog option is on. Only the plugin whose combine it is hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question about the player's own combine is the player's, and no plugin hears it
type CraftConfirmEvent = { question: number, item: number, target: number, text: string, chance: number? }

-- `game.confirm`: the server asks Yes or No after a give or a use this plugin sent (`items.give`, `act.use`, `act.use_on`), with nothing else given or used since. Only that plugin hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question after the player's own give or use is the player's, and no plugin hears it
type GameConfirmEvent = { question: number, type: "yes_no" | "augmentation", after: "give" | "use", object: number, text: string }

-- `social.question`: the server puts a question to the character: the player is asked as the game always asks, and a plugin may answer too with `social.answer`; the first answer the client sends is the answer. A question about a plugin's own give, use or combine is never one of these
type SocialQuestionEvent = { question: number, type: "fellowship" | "allegiance" | "yes_no", text: string }

-- `social.question_ended`: a question put to the character (`social.question`) ended: answered, or taken back by the server
type SocialQuestionEndedEvent = { question: number, by: "player" | "plugin" | "server", yes: boolean?, plugin: string? }

-- `commerce.vendor_opened`
type CommerceVendorOpenedEvent = { id: number }

-- `commerce.vendor_closed`
type CommerceVendorClosedEvent = { id: number }

-- `commerce.vendor_changed`: the open vendor's list, rates or currency changed (the server sends its list again after a purchase or a sale); `vendor.info()` reads it
type CommerceVendorChangedEvent = { id: number }

-- `commerce.trade_opened`
type CommerceTradeOpenedEvent = { partner: number }

-- `commerce.trade_changed`: an item was added or taken back, or either side accepted
type CommerceTradeChangedEvent = { partner: number }

-- `commerce.trade_closed`
type CommerceTradeClosedEvent = {}

-- `chat.line`
type ChatLineEvent = { line: number, text: string, kind: "default" | "all_channels" | "speech" | "tell" | "tell_sent" | "system" | "combat" | "magic" | "channel" | "channel_sent" | "social" | "social_sent" | "emote" | "advancement" | "abuse" | "help" | "appraisal" | "spellcasting" | "allegiance" | "fellowship" | "world_broadcast" | "combat_enemy" | "combat_self" | "recall" | "craft" | "salvaging" | "error" | number, type: number, window: number, prefix: string?, action: number? }

-- `ui.clicked`
type UiClickedEvent = { window: string, id: string }

-- `ui.changed`
type UiChangedEvent = { window: string, id: string, value: any }

-- `ui.selected`
type UiSelectedEvent = { window: string, id: string, rows: { number }, column: number? }

-- `ui.closed`: the player closed it, from its close box or the plugin bar
type UiClosedEvent = { window: string }

-- `ui.opened`: the player opened it from the plugin bar
type UiOpenedEvent = { window: string }

-- `ui.resized`: the player let go of a resizable window's edge, corner or grip at this size, within the bounds the window declares
type UiResizedEvent = { window: string, width: number, height: number }

-- `ui.minimized`: the player rolled the window up to its title bar with its minimize button (ui.md)
type UiMinimizedEvent = { window: string }

-- `ui.restored`: the player showed a rolled up window whole again with its minimize button
type UiRestoredEvent = { window: string }

-- `ui.immediate.screen`: told as the plugin becomes active and whenever it changes, without subscribing, on a host with `ui.immediate` (immediate.md)
type UiImmediateScreenEvent = { width: number, height: number, scale: number }

-- `ui.dropped`: the player let go of a game object where one of the plugin's own windows is drawn; nothing happens in the game, on a host with `ui.drag` (immediate.md)
type UiDroppedEvent = { window: number, object: number, x: number, y: number }

-- `ui.drag_ended`: a drag the plugin started (`ui.drag`) ended
type UiDragEndedEvent = { object: number, outcome: "host" | "plugin" | "cancelled" }

-- `ui.immediate.input`: the player's pointer, keys and text on one of the plugin's own windows (immediate.md)
type UiImmediateInputEvent = { kind: "move", window: number, x: number, y: number } | { kind: "down", window: number, x: number, y: number, button: "left" | "right" | "middle" } | { kind: "up", window: number, x: number, y: number, button: "left" | "right" | "middle" } | { kind: "wheel", window: number, x: number, y: number, wheel: number } | { kind: "left", window: number } | { kind: "key", window: number, key: string, down: boolean, ctrl: boolean, shift: boolean, alt: boolean } | { kind: "text", window: number, text: string } | { kind: "paste", window: number, text: string } | { kind: "focus", window: number } | { kind: "blur", window: number }

-- `ui.canvas`: all in the canvas's own pixels: the wheel turned over a canvas declared `pointer = true`, or the pointer dragged across it (ui.md)
type UiCanvasEvent = { window: string, id: string, x: number, y: number, wheel: number, dx: number, dy: number }

-- `map.clicked`: the player pressed the game's world map (below)
type MapClickedEvent = { position: Coords, button: "left" | "right" | "middle", modifiers: { ctrl: boolean, shift: boolean, alt: boolean } }

-- `world.picked`: the player picked an object in the world for the plugins, with the host's key for it; the selection is unchanged (below)
type WorldPickedEvent = { object: number }

-- `action.completed`
type ActionCompletedEvent = { id: number, action: string, value: any }

-- `service.call`: a call to a service this plugin offers (services.md); the Lua interface answers it with the offered function
type ServiceCallEvent = { id: number, from: string, service: string, args: any, gesture: boolean }

-- `status.changed`: a value on the status board, of a plugin this one subscribes to, has changed: once for each key changed in a frame, at the next frame. Needs `status`
type StatusChangedEvent = { plugin: string, key: string, value: any }

-- `action.failed`
type ActionFailedEvent = { id: number, action: string, reason: string, door: Door?, creature: { object: number, name: string }? }

-- `nav.point_reached`: a move along of this plugin's reached one of its points (nav)
type NavPointReachedEvent = { id: number, index: number }

-- `nav.journey_planned`: a journey of this plugin's was planned (nav)
type NavJourneyPlannedEvent = { id: number, legs: { Leg }, seconds: number, reason: string? }

-- `nav.journey_leg`: a leg of the journey began
type NavJourneyLegEvent = { kind: "walk", id: number, index: number, to: Place, path: { Place } } | { kind: "door", id: number, index: number, object: number, to: Place, name: string?, resist: number? } | { kind: "portal", id: number, index: number, name: string, from: Place, source: "hint" | "published" | "learned", class: number?, to: Place? } | { kind: "recall", id: number, index: number, name: string, recall: string, to: Place, item: number? } | { kind: "hand_back", id: number, index: number, name: string, token: string, from: Place, to: Place } | { kind: "drop", id: number, index: number, from: Place, to: Place, height: number }

-- `nav.journey_learned`: what a use on the journey taught
type NavJourneyLearnedEvent = { kind: "portal", id: number, name: string, to: Place } | { kind: "refusal", id: number, name: string, reason: string } | { kind: "recall", id: number, recall: string, to: Place }

-- `peers.message`: a message from this plugin in another client on the machine
type PeersMessageEvent = { from: string, channel: string, data: any }

-- `plugin.loaded`: the plugin's entry file has run
type PluginLoadedEvent = {}

-- `context.begin`: the plugin is now active
type ContextBeginEvent = { context: "world" | "pregame" | "chargen", previous: ("world" | "pregame" | "chargen")? }

-- `context.end`: the plugin is no longer active, and has let go of the character
type ContextEndEvent = { context: "world" | "pregame" | "chargen", next: "world" | "pregame" | "chargen" }

-- `frame.facts`: what the frame's messages do not say, last each frame, for a plugin that keeps its own copy of the game; each but `time` only when the host fills it (the frame facts), and `pick`, `window`, `input`, `camera` and `radar` only where the host draws a window
type FrameFactsEvent = { time: { ["local"]: number, server: number }, selection: number?, player_place: { cell: number, x: number, y: number, z: number, heading: number }?, player_input: boolean?, pick: number?, drag: { object: number }?, window: { foreground: boolean, minimized: boolean, width: number, height: number }?, input: { text: boolean, pointer: boolean }?, camera: { view: { number }, projection: { number }, viewport: { x: number, y: number, width: number, height: number } }?, radar: { x: number, y: number, width: number, height: number }? }

-- `messages.raw.received`: a message the client received, as its bytes once reassembled, its type first and an ordered event's envelope kept
type MessagesRawReceivedEvent = buffer

-- `messages.raw.sent`: a message the client sent, as its bytes
type MessagesRawSentEvent = buffer

-- `messages.<name>`: a message, decoded: `messages.<name>` by its name or its type in hexadecimal, `messages.any` for every one
type MessageEvent = { name: string, opcode: number, dir: "received" | "sent", recipient: number?, codec: string?, fields: any }

-- Calls `fn(event)` for each event `name`; answers `fn`. A message's name is any other
-- `messages.<name>`.
declare on:
	((name: "session.pregame", fn: (event: SessionPregameEvent) -> ...any) -> (event: SessionPregameEvent) -> ...any)
	& ((name: "session.login", fn: (event: SessionLoginEvent) -> ...any) -> (event: SessionLoginEvent) -> ...any)
	& ((name: "session.login_failed", fn: (event: SessionLoginFailedEvent) -> ...any) -> (event: SessionLoginFailedEvent) -> ...any)
	& ((name: "session.enter_world", fn: (event: SessionEnterWorldEvent) -> ...any) -> (event: SessionEnterWorldEvent) -> ...any)
	& ((name: "session.portal_enter", fn: (event: SessionPortalEnterEvent) -> ...any) -> (event: SessionPortalEnterEvent) -> ...any)
	& ((name: "session.portal_exit", fn: (event: SessionPortalExitEvent) -> ...any) -> (event: SessionPortalExitEvent) -> ...any)
	& ((name: "session.logout", fn: (event: SessionLogoutEvent) -> ...any) -> (event: SessionLogoutEvent) -> ...any)
	& ((name: "session.disconnect", fn: (event: SessionDisconnectEvent) -> ...any) -> (event: SessionDisconnectEvent) -> ...any)
	& ((name: "session.world_policy", fn: (event: SessionWorldPolicyEvent) -> ...any) -> (event: SessionWorldPolicyEvent) -> ...any)
	& ((name: "world.object_created", fn: (event: WorldObjectCreatedEvent) -> ...any) -> (event: WorldObjectCreatedEvent) -> ...any)
	& ((name: "world.object_changed", fn: (event: WorldObjectChangedEvent) -> ...any) -> (event: WorldObjectChangedEvent) -> ...any)
	& ((name: "world.object_moved", fn: (event: WorldObjectMovedEvent) -> ...any) -> (event: WorldObjectMovedEvent) -> ...any)
	& ((name: "world.object_removed", fn: (event: WorldObjectRemovedEvent) -> ...any) -> (event: WorldObjectRemovedEvent) -> ...any)
	& ((name: "world.selection_changed", fn: (event: WorldSelectionChangedEvent) -> ...any) -> (event: WorldSelectionChangedEvent) -> ...any)
	& ((name: "character.vital", fn: (event: CharacterVitalEvent) -> ...any) -> (event: CharacterVitalEvent) -> ...any)
	& ((name: "character.xp", fn: (event: CharacterXpEvent) -> ...any) -> (event: CharacterXpEvent) -> ...any)
	& ((name: "character.luminance", fn: (event: CharacterLuminanceEvent) -> ...any) -> (event: CharacterLuminanceEvent) -> ...any)
	& ((name: "character.death", fn: (event: CharacterDeathEvent) -> ...any) -> (event: CharacterDeathEvent) -> ...any)
	& ((name: "character.enchantment_added", fn: (event: CharacterEnchantmentAddedEvent) -> ...any) -> (event: CharacterEnchantmentAddedEvent) -> ...any)
	& ((name: "character.enchantment_removed", fn: (event: CharacterEnchantmentRemovedEvent) -> ...any) -> (event: CharacterEnchantmentRemovedEvent) -> ...any)
	& ((name: "character.fellowship", fn: (event: CharacterFellowshipEvent) -> ...any) -> (event: CharacterFellowshipEvent) -> ...any)
	& ((name: "quests.changed", fn: (event: QuestsChangedEvent) -> ...any) -> (event: QuestsChangedEvent) -> ...any)
	& ((name: "quests.flags_changed", fn: (event: QuestsFlagsChangedEvent) -> ...any) -> (event: QuestsFlagsChangedEvent) -> ...any)
	& ((name: "toolbar.changed", fn: (event: ToolbarChangedEvent) -> ...any) -> (event: ToolbarChangedEvent) -> ...any)
	& ((name: "inventory.container_opened", fn: (event: InventoryContainerOpenedEvent) -> ...any) -> (event: InventoryContainerOpenedEvent) -> ...any)
	& ((name: "inventory.container_closed", fn: (event: InventoryContainerClosedEvent) -> ...any) -> (event: InventoryContainerClosedEvent) -> ...any)
	& ((name: "inventory.item_added", fn: (event: InventoryItemAddedEvent) -> ...any) -> (event: InventoryItemAddedEvent) -> ...any)
	& ((name: "inventory.item_removed", fn: (event: InventoryItemRemovedEvent) -> ...any) -> (event: InventoryItemRemovedEvent) -> ...any)
	& ((name: "inventory.item_moved", fn: (event: InventoryItemMovedEvent) -> ...any) -> (event: InventoryItemMovedEvent) -> ...any)
	& ((name: "items.appraised", fn: (event: ItemsAppraisedEvent) -> ...any) -> (event: ItemsAppraisedEvent) -> ...any)
	& ((name: "craft.confirm", fn: (event: CraftConfirmEvent) -> ...any) -> (event: CraftConfirmEvent) -> ...any)
	& ((name: "game.confirm", fn: (event: GameConfirmEvent) -> ...any) -> (event: GameConfirmEvent) -> ...any)
	& ((name: "social.question", fn: (event: SocialQuestionEvent) -> ...any) -> (event: SocialQuestionEvent) -> ...any)
	& ((name: "social.question_ended", fn: (event: SocialQuestionEndedEvent) -> ...any) -> (event: SocialQuestionEndedEvent) -> ...any)
	& ((name: "commerce.vendor_opened", fn: (event: CommerceVendorOpenedEvent) -> ...any) -> (event: CommerceVendorOpenedEvent) -> ...any)
	& ((name: "commerce.vendor_closed", fn: (event: CommerceVendorClosedEvent) -> ...any) -> (event: CommerceVendorClosedEvent) -> ...any)
	& ((name: "commerce.vendor_changed", fn: (event: CommerceVendorChangedEvent) -> ...any) -> (event: CommerceVendorChangedEvent) -> ...any)
	& ((name: "commerce.trade_opened", fn: (event: CommerceTradeOpenedEvent) -> ...any) -> (event: CommerceTradeOpenedEvent) -> ...any)
	& ((name: "commerce.trade_changed", fn: (event: CommerceTradeChangedEvent) -> ...any) -> (event: CommerceTradeChangedEvent) -> ...any)
	& ((name: "commerce.trade_closed", fn: (event: CommerceTradeClosedEvent) -> ...any) -> (event: CommerceTradeClosedEvent) -> ...any)
	& ((name: "chat.line", fn: (event: ChatLineEvent) -> ...any) -> (event: ChatLineEvent) -> ...any)
	& ((name: "ui.clicked", fn: (event: UiClickedEvent) -> ...any) -> (event: UiClickedEvent) -> ...any)
	& ((name: "ui.changed", fn: (event: UiChangedEvent) -> ...any) -> (event: UiChangedEvent) -> ...any)
	& ((name: "ui.selected", fn: (event: UiSelectedEvent) -> ...any) -> (event: UiSelectedEvent) -> ...any)
	& ((name: "ui.closed", fn: (event: UiClosedEvent) -> ...any) -> (event: UiClosedEvent) -> ...any)
	& ((name: "ui.opened", fn: (event: UiOpenedEvent) -> ...any) -> (event: UiOpenedEvent) -> ...any)
	& ((name: "ui.resized", fn: (event: UiResizedEvent) -> ...any) -> (event: UiResizedEvent) -> ...any)
	& ((name: "ui.minimized", fn: (event: UiMinimizedEvent) -> ...any) -> (event: UiMinimizedEvent) -> ...any)
	& ((name: "ui.restored", fn: (event: UiRestoredEvent) -> ...any) -> (event: UiRestoredEvent) -> ...any)
	& ((name: "ui.immediate.screen", fn: (event: UiImmediateScreenEvent) -> ...any) -> (event: UiImmediateScreenEvent) -> ...any)
	& ((name: "ui.dropped", fn: (event: UiDroppedEvent) -> ...any) -> (event: UiDroppedEvent) -> ...any)
	& ((name: "ui.drag_ended", fn: (event: UiDragEndedEvent) -> ...any) -> (event: UiDragEndedEvent) -> ...any)
	& ((name: "ui.immediate.input", fn: (event: UiImmediateInputEvent) -> ...any) -> (event: UiImmediateInputEvent) -> ...any)
	& ((name: "ui.canvas", fn: (event: UiCanvasEvent) -> ...any) -> (event: UiCanvasEvent) -> ...any)
	& ((name: "map.clicked", fn: (event: MapClickedEvent) -> ...any) -> (event: MapClickedEvent) -> ...any)
	& ((name: "world.picked", fn: (event: WorldPickedEvent) -> ...any) -> (event: WorldPickedEvent) -> ...any)
	& ((name: "action.completed", fn: (event: ActionCompletedEvent) -> ...any) -> (event: ActionCompletedEvent) -> ...any)
	& ((name: "service.call", fn: (event: ServiceCallEvent) -> ...any) -> (event: ServiceCallEvent) -> ...any)
	& ((name: "status.changed", fn: (event: StatusChangedEvent) -> ...any) -> (event: StatusChangedEvent) -> ...any)
	& ((name: "action.failed", fn: (event: ActionFailedEvent) -> ...any) -> (event: ActionFailedEvent) -> ...any)
	& ((name: "nav.point_reached", fn: (event: NavPointReachedEvent) -> ...any) -> (event: NavPointReachedEvent) -> ...any)
	& ((name: "nav.journey_planned", fn: (event: NavJourneyPlannedEvent) -> ...any) -> (event: NavJourneyPlannedEvent) -> ...any)
	& ((name: "nav.journey_leg", fn: (event: NavJourneyLegEvent) -> ...any) -> (event: NavJourneyLegEvent) -> ...any)
	& ((name: "nav.journey_learned", fn: (event: NavJourneyLearnedEvent) -> ...any) -> (event: NavJourneyLearnedEvent) -> ...any)
	& ((name: "peers.message", fn: (event: PeersMessageEvent) -> ...any) -> (event: PeersMessageEvent) -> ...any)
	& ((name: "plugin.loaded", fn: (event: PluginLoadedEvent) -> ...any) -> (event: PluginLoadedEvent) -> ...any)
	& ((name: "context.begin", fn: (event: ContextBeginEvent) -> ...any) -> (event: ContextBeginEvent) -> ...any)
	& ((name: "context.end", fn: (event: ContextEndEvent) -> ...any) -> (event: ContextEndEvent) -> ...any)
	& ((name: "frame.facts", fn: (event: FrameFactsEvent) -> ...any) -> (event: FrameFactsEvent) -> ...any)
	& ((name: "messages.raw.received", fn: (event: MessagesRawReceivedEvent) -> ...any) -> (event: MessagesRawReceivedEvent) -> ...any)
	& ((name: "messages.raw.sent", fn: (event: MessagesRawSentEvent) -> ...any) -> (event: MessagesRawSentEvent) -> ...any)
	& ((name: string, fn: (event: MessageEvent) -> ...any) -> (event: MessageEvent) -> ...any)

-- Stops that; answers whether it was registered.
declare off: (name: string, fn: (...any) -> ...any) -> boolean

-- The message stream.
declare messages: {
	-- Calls `fn(event)` for each message `name` (`any` for every one); answers `fn`.
	on:
		((name: "raw.received", fn: (event: MessagesRawReceivedEvent) -> ...any) -> (event: MessagesRawReceivedEvent) -> ...any)
		& ((name: "raw.sent", fn: (event: MessagesRawSentEvent) -> ...any) -> (event: MessagesRawSentEvent) -> ...any)
		& ((name: string, fn: (event: MessageEvent) -> ...any) -> (event: MessageEvent) -> ...any),
	-- Stops that; answers whether it was registered.
	off: (name: string, fn: (...any) -> ...any) -> boolean,
	-- The stream's own version, which follows the decoders.
	version: number,
}
