# Host operations

**Provenance: design.** Generated from the plugin interface's own code, so it cannot drift from it. Do not edit it: `DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test cpu plugins::the_plugin_reference` rewrites it.

Every operation a plugin reaches in its host, from the API's schema (API 0.19.0). A compiled plugin imports each as a function of the WIT interface `host` in [`wit/dereth-plugin.wit`](../wit/dereth-plugin.wit) ([wasm.md](../wasm.md)). A Lua plugin reaches each through the Lua API ([api.md](../api.md)); where one Lua function is the operation one to one, it is named here, and [`dereth.d.luau`](../dereth.d.luau) declares it. The rest of the Lua API (`on`, promises, window and object handles, the libraries) is built on these operations in Lua and is described in [api.md](../api.md).

An operation that fails answers an error saying why (a wrong argument says which). A Lua plugin sees it raised; a compiled one receives it as `err`.

Where the schema declares what an operation's `value` holds, it says so (*Answers*), as the WIT interface `results` and the Luau types do; a table may carry fields a later API version adds.

## Types

| schema | WIT | Luau | holds |
|---|---|---|---|
| bool | `bool` | `boolean` | true or false |
| int | `s64` | `number` | a 64-bit signed whole number |
| num | `f64` | `number` | a 64-bit floating-point number |
| str | `string` | `string` | text |
| value | `value` | `any` | any plain value: a table, a list, a string, a number, a boolean or nil; JSON text across the WIT boundary |
| optional | `option<T>` | `T?` | absent (Lua `nil`, WIT `none`), or a value of the inner type |

## Shapes the answers share

| shape | its fields |
|---|---|
| `spell` | `id` (a whole number), `name` (text), `icon` (a whole number, or nil: the spell's icon in the game's data), `known` (true or false: the character knows it), `school` (a whole number: 1 War, 2 Life, 3 Item, 4 Creature, 5 Void), `level` (a whole number), `category` (a whole number, or nil: the spell table's category, which its levels and its higher namesakes share), `description` (text, or nil), `difficulty` (a whole number, or nil: the skill the spell is pitched at), `mana` (a whole number, or nil: its base mana cost), `range` (a number, or nil: meters at the character's current skill), `duration` (a number, or nil: seconds; nil for a spell that does not run out), `beneficial` (true or false: the spell table marks this spell beneficial): a spell of the spell table, as `magic.spell` gives it |
| `vendor_row` | `id` (a whole number: the item), `name` (text), `price` (a whole number: the vendor's price for a stock or a buy basket row; what it pays for a sell basket row), `amount` (a whole number: -1 for a stock without end), `unlimited` (true or false, or absent: a stock row: it sells without end), `wcid` (a whole number, or absent: a stock row: its kind), `icon` (a whole number, or absent: a stock row), `type` (a whole number, or absent: a stock row: its item type), `stack` (a whole number, or absent: a stock row: how many one row of it holds), `max_stack` (a whole number, or absent: a stock row), `value` (a whole number, or absent: a stock row: the whole stack's), `burden` (a whole number, or absent: a stock row), `pack_slot` (true or false, or absent: a stock row: it takes a pack's place (a pack or a focus)): a row of the open vendor's stock or of a basket, as `vendor.info` gives it |
| `quest` | `id` (a whole number: the contract's number), `stage` (a whole number: as the server gives it: 1 not taken, 2 under way, 3 done, 4 and up under way at step `stage - 4`), `state` (`available`, `in_progress`, `waiting`, `done` or `other`: `available`: it can be taken, or done again; `in_progress`; `waiting`: done, until `ready_at`; `done`: done and not to be repeated; `other`: a stage the game names nothing for), `step` (a whole number, or nil: `stage - 4`, for a stage of 4 and up), `ready_in` (a number, or nil: seconds until it can be done again; nil when no repeat timer runs), `ready_at` (a whole number, or nil: when it can be done again, on the game's clock (`time.unix`); nil with `ready_in`), `timer_left` (a number, or nil: seconds left on the contract's own timer; nil when none runs), `timer_ends_at` (a whole number, or nil: when that timer runs out, on the game's clock; nil with `timer_left`), `name` (text, or nil: the game's name for it; nil when this host has no record of the contract), `description` (text, or nil), `status` (text, or nil: the progress line the game's quest panel shows: `Available`, `In Progress`, `Done`, `Done (… to Repeat)`, or a step's own words), `contact` (text, or nil: whom to see: the one who ends it while it is under way, else the one who starts it), `contact_place` (a `place`, or absent: where the contact stands, when the game says), `area_place` (a `place`, or absent: where the quest takes place, when the game says): a contract the character holds, as `quests.get` gives it |
| `quest_flag` | `name` (text: its name, as the server gives it), `solves` (a whole number: how many times the character has solved it), `last_solved` (a whole number: when it last did, in Unix seconds), `message` (text, or nil: the server's text for it; nil when the server gives none), `max_solves` (a whole number, or nil: the most times it can be solved, -1 for no limit; nil when the server gives none), `delay` (a whole number, or nil: the seconds between solves; nil when the server gives none), `ready_at` (a whole number, or nil: when it can be solved again, in Unix seconds; nil when it never can (solved as many times as it may be)): a quest flag the server lists for the character, as `quests.flags` gives it |

## By namespace

| namespace | operations |
|---|---|
| `console` | `console.print` |
| `events` | `events.subscribe`, `events.unsubscribe`, `events.bytes` |
| `chat` | `chat.print`, `chat.hide`, `chat.send` |
| `commands` | `commands.add`, `commands.remove` |
| `task` | `task.timer`, `task.soon`, `task.cancel`, `task.budget_left`, `task.error` |
| `store` | `store.get`, `store.set` |
| `player` | `player.get`, `player.int` |
| `object` | `object.exists`, `object.get`, `object.distance`, `object.int`, `object.float`, `object.string`, `object.bool`, `object.int64`, `object.did`, `object.iid`, `object.health`, `object.appraisal`, `object.properties` |
| `inventory` | `inventory.items`, `inventory.open_container`, `inventory.free_slots`, `inventory.packs` |
| `vendor` | `vendor.info` |
| `trade` | `trade.info` |
| `social` | `social.fellowship_watch`, `social.tell` |
| `magic` | `magic.spell`, `magic.find`, `magic.known` |
| `quests` | `quests.list`, `quests.get`, `quests.flags` |
| `toolbar` | `toolbar.get` |
| `bindings` | `bindings.of`, `bindings.check` |
| `files` | `files.package`, `files.package_list`, `files.data`, `files.data_list`, `files.save_data`, `files.publish_data` |
| `act` | `act.request` |
| `nav` | `nav.owner`, `nav.journey`, `nav.show_journey`, `nav.search`, `nav.knowledge`, `nav.known_portals`, `nav.known_places`, `nav.recalls`, `nav.sight`, `nav.sights`, `nav.walkable`, `nav.stand`, `nav.ray`, `nav.shot`, `nav.parse` |
| `meta` | `meta.parse` |
| `profile` | `profile.usd` |
| `text` | `text.match` |
| `session` | `session.info` |
| `peers` | `peers.send` |
| `overlay` | `overlay.add`, `overlay.remove`, `overlay.clear`, `overlay.batch` |
| `data` | `data.landblock`, `data.cell` |
| `retail_ui` | `retail_ui.set`, `retail_ui.reset`, `retail_ui.open`, `retail_ui.close`, `retail_ui.pages` |
| `services` | `services.offer`, `services.withdraw`, `services.reply`, `services.list` |
| `status` | `status.publish`, `status.read`, `status.read_all`, `status.subscribe`, `status.unsubscribe` |
| `policy` | `policy.info` |
| `loot` | `loot.load`, `loot.rules`, `loot.classify`, `loot.needs_appraisal`, `loot.salvage_combine` |
| `permissions` | `permissions.activation`, `permissions.has` |
| `world` | `world.find`, `world.selection`, `world.light_floor`, `world.light` |
| `audio` | `audio.play` |
| `ui` | `ui.window`, `ui.hud`, `ui.get`, `ui.set`, `ui.close`, `ui.show`, `ui.immediate.frame`, `ui.immediate.texture`, `ui.immediate.release`, `ui.immediate.copy`, `ui.drag`, `ui.toast`, `ui.camera`, `ui.status` |
| `host` | `host.info`, `host.has` |
| `time` | `time.clock`, `time.unix` |

126 operations in 37 namespaces.

## `console`

### `console.print`

A line the plugin prints: told in the chat under its name.

- WIT: `console-print: func(text: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `events`

### `events.subscribe`

Hear an event by name from now on (delivered to `deliver`).

- WIT: `events-subscribe: func(event: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `events.unsubscribe`

Stop hearing an event.

- WIT: `events-unsubscribe: func(event: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `events.bytes`

The bytes of the event being delivered, when its data is bytes (`deliver` is handed `null` for it); empty otherwise. A Lua handler is handed them as a `buffer` instead.

- WIT: `events-bytes: func() -> result<list<u8>, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `chat`

### `chat.print`

Print a line in the chat window, for the player only; `style` is a chat kind.

- WIT: `chat-print: func(text: string, style: option<string>) -> result<_, string>`
- Lua: `chat.print(text: string, style: string?) -> ()`
- Added in: API 0.7 or earlier

### `chat.hide`

Hide an incoming chat line (by its `chat.line` event's `line`); needs `chat.filter`.

- WIT: `chat-hide: func(line: s64) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `chat.send`

Say a line, or type a command, as the player would in the chat bar.

- WIT: `chat-send: func(text: string) -> result<_, string>`
- Lua: `chat.say(text: string) -> ()`
- Added in: API 0.7 or earlier

## `commands`

### `commands.add`

Claim a typed `/verb`; the line arrives as a `command` event.

- WIT: `commands-add: func(verb: string, help: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `commands.remove`

Give up a claimed `/verb`.

- WIT: `commands-remove: func(verb: string) -> result<_, string>`
- Lua: `commands.remove(verb: string) -> ()`
- Added in: API 0.7 or earlier

## `task`

### `task.timer`

Start a timer; each time it is due a `task.timer` event with its id arrives.

- WIT: `task-timer: func(ms: f64, repeat: bool) -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `task.soon`

Start a timer due at once, for long work waiting between its pieces: its `task.timer` event may arrive in this same frame, while the plugin has time left there for long work, else in the next.

- WIT: `task-soon: func() -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `task.cancel`

Cancel a timer.

- WIT: `task-cancel: func(timer: s64) -> result<_, string>`
- Lua: `task.cancel(timer: number) -> ()`
- Added in: API 0.7 or earlier

### `task.budget_left`

The milliseconds of its time budget the entry in progress has left; 0 once it has run out.

- WIT: `task-budget-left: func() -> result<f64, string>`
- Lua: `task.budget_left() -> number`
- Added in: API 0.7 or earlier

### `task.error`

Report an error a task raised: kept in the console as `error in a task: <message>`, its first line told in the chat, and counted toward the plugin's errors.

- WIT: `task-error: func(message: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `store`

### `store.get`

A value kept in a store scope (`global`, `world` or `character`).

- WIT: `store-get: func(scope: string, key: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `store.set`

Keep a value in a store scope; `null` removes it.

- WIT: `store-set: func(scope: string, key: string, data: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `player`

### `player.get`

A field of the player's character (`name`, `health`, `xp`, `position`, ...).

- WIT: `player-get: func(field: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `player.int`

The character's own integer property `key`, or null.

- WIT: `player-int: func(key: s64) -> result<value, string>`
- Lua: `game.player_int(key: number) -> number?`
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

## `object`

### `object.exists`

Whether the client knows the object.

- WIT: `object-exists: func(object: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `object.get`

A field of an object (`name`, `class`, `container`, `position`, ...).

- WIT: `object-get: func(object: s64, field: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `object.distance`

The object's distance from the character in metres, or null.

- WIT: `object-distance: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a number, or nil
- Added in: API 0.7 or earlier

### `object.int`

An integer property of an object, or null.

- WIT: `object-int: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `object.float`

A float property of an object, or null.

- WIT: `object-float: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a number, or nil
- Added in: API 0.7 or earlier

### `object.string`

A string property of an object, or null.

- WIT: `object-string: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: text, or nil
- Added in: API 0.7 or earlier

### `object.bool`

A boolean property of an object, or null.

- WIT: `object-bool: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: true or false, or nil
- Added in: API 0.7 or earlier

### `object.int64`

A 64-bit integer property of an object, or null.

- WIT: `object-int64: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `object.did`

A data-id property of an object (a number naming game data), or null.

- WIT: `object-did: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `object.iid`

An instance-id property of an object (another object's id): its own qualities, then the last appraisal, then its public description (container, wielder, monarch, house owner, pet owner); or null.

- WIT: `object-iid: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `object.health`

What the client knows of an object's health (`current`, `max`, `fraction`), or null.

- WIT: `object-health: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: { `current` (a whole number, or absent: when the host knows the whole figures), `max` (a whole number, or absent), `fraction` (a number, or nil: 0 to 1; nil when `max` is 0) }, or nil
- Added in: API 0.7 or earlier

### `object.appraisal`

The last appraisal of an object, or null.

- WIT: `object-appraisal: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `object.properties`

Every property the client knows of an object (`ints`, `int64s`, `floats`, `strings`, `bools`, `dids`, `iids`, each by number), or one type's, or null.

- WIT: `object-properties: func(object: s64, type: option<string>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `inventory`

### `inventory.items`

The ids of the items the character holds.

- WIT: `inventory-items: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a list, each a whole number
- Added in: API 0.7 or earlier

### `inventory.open_container`

The container the character has open, or null.

- WIT: `inventory-open-container: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `inventory.free_slots`

Free slots in the main pack, or null.

- WIT: `inventory-free-slots: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `inventory.packs`

The character's packs in the order the main pack shows them, the main pack first: `id`, `name`, `capacity`, `used` each, or null.

- WIT: `inventory-packs: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a list, each { `id` (a whole number), `name` (text), `capacity` (a whole number: the items it holds), `used` (a whole number: the items in it) }, or nil
- Added in: API 0.7 or earlier

## `vendor`

### `vendor.info`

The open vendor, or null.

- WIT: `vendor-info: func() -> result<value, string>`
- Lua: `vendor.info() -> VendorInfoResult`
- Answers: { `id` (a whole number: the vendor), `name` (text, or nil: the vendor's name), `buy_rate` (a number: what it pays, as a multiple of an item's value), `sell_rate` (a number: what it charges, as a multiple of an item's value), `currency` ({ `wcid` (a whole number: the item it takes as payment), `name` (text), `server_count` (a whole number: the count of it the vendor's list last told) }, or nil: nil when it deals in pyreals), `money` (a whole number: what the client lets the character spend there), `buys` ({ `types` (a whole number: the item type mask it buys), `min_value` (a whole number, or nil: nil: no limit), `max_value` (a whole number, or nil: nil: no limit), `magic` (true or false: it buys magic items) }: what it buys), `stock` (a list, each a `vendor_row`: what it sells), `buy_list` (a list, each a `vendor_row`: the buy basket), `sell_list` (a list, each a `vendor_row`: the sell basket) }, or nil
- Added in: API 0.7 or earlier

## `trade`

### `trade.info`

The open trade, or null.

- WIT: `trade-info: func() -> result<value, string>`
- Lua: `trade.info() -> TradeInfoResult`
- Answers: { `partner` (a whole number, or nil), `partner_name` (text), `mine` (a list, each a whole number: the items the player offers), `theirs` (a list, each a whole number: the items the partner offers), `accepted` (true or false: the player accepted), `partner_accepted` (true or false) }, or nil
- Added in: API 0.7 or earlier

## `social`

### `social.fellowship_watch`

Whether the plugin wants its fellows' vitals live, whatever pages are open: until it says false or stops, for each character it runs with. True again asks the server for the whole fellowship anew, at most once a second.

- WIT: `social-fellowship-watch: func(on: bool) -> result<_, string>`
- Lua: `social.fellowship_watch(on: boolean) -> ()`
- Added in: API 0.19

### `social.tell`

Tell an object, a player or a creature, a line by its id, so that an NPC hears it. It counts in the plugin's chat allowance and is never read as a command.

- WIT: `social-tell: func(object: s64, text: string) -> result<_, string>`
- Lua: `social.tell(object: number, text: string) -> ()`
- Added in: API 0.19

## `magic`

### `magic.spell`

A spell of the spell table, or null.

- WIT: `magic-spell: func(spell: s64) -> result<value, string>`
- Lua: `magic.spell(spell: number) -> Spell?`
- Answers: a `spell`, or nil
- Added in: API 0.7 or earlier

### `magic.find`

Every spell of the spell table with this name, case aside, as `magic.spell` gives each: the ones the character knows first, then the rest, each in id order. One name can be several spells.

- WIT: `magic-find: func(name: string) -> result<value, string>`
- Lua: `magic.find(name: string) -> { Spell }`
- Answers: a list, each a `spell`
- Added in: API 0.7 or earlier

### `magic.known`

The character's spell book, in id order: every spell it knows that the spell table has, or `count` of them from the `from`th (from 1).

- WIT: `magic-known: func(from: option<s64>, count: option<s64>) -> result<value, string>`
- Lua: `magic.known(from: number?, count: number?) -> MagicKnownResult`
- Answers: a list, each { `id` (a whole number), `name` (text), `school` (a whole number), `level` (a whole number), `category` (a whole number, or nil), `difficulty` (a whole number, or nil), `mana` (a whole number, or nil) }
- Added in: API 0.7 or earlier

## `quests`

### `quests.list`

Every contract the character holds, as the game's quest tracker keeps it, in id order: each as `quests.get` gives it. Empty until the server sends some; a server sends none for a character holding none. Needs `quests`.

- WIT: `quests-list: func() -> result<value, string>`
- Lua: `quests.list() -> { Quest }`
- Answers: a list, each a `quest`
- Added in: API 0.10

### `quests.get`

The contract with this number the character holds, or null. Needs `quests`.

- WIT: `quests-get: func(id: s64) -> result<value, string>`
- Lua: `quests.get(id: number) -> Quest?`
- Answers: a `quest`, or nil
- Added in: API 0.10

### `quests.flags`

The character's quest flags as the server last listed them (`{ state = "shared", flags, read_at }`), or that it does not share them (`{ state = "unavailable", why }`); null before the first answer. `quests.refresh_flags()` asks. Needs `quests.flags`.

- WIT: `quests-flags: func() -> result<value, string>`
- Lua: `quests.flags() -> QuestsFlagsResult`
- Answers: by `state`: `shared` { `flags` (a list, each a `quest_flag`: by name), `read_at` (a whole number: when the list was read, in Unix seconds) } (the server's list); `unavailable` { `why` (`not_enabled` or `no_answer`: `not_enabled`: the server says so; `no_answer`: it answered nothing) } (the server does not share its list), or nil
- Added in: API 0.10

## `toolbar`

### `toolbar.get`

The game's shortcut bar: `{ slots }`, each slot that holds something with its `slot` (1 to 18), `kind` (`item`, or `spell` for a spell alone), `item` or `spell`, the object's `name` and `icon`; null before the character is in the world. Needs `toolbar`.

- WIT: `toolbar-get: func() -> result<value, string>`
- Lua: `toolbar.get() -> ToolbarGetResult`
- Answers: { `slots` (a list, each a `shortcut`: the slots that hold something, in slot order) }, or nil
- Added in: API 0.10

## `bindings`

### `bindings.of`

The keys on `target` as the shown interface's key page names them (`Ctrl+F5`), in the order they were given; empty for none. `target` is one of the game's actions the player may give a key, by its name (`UseQuickSlot_5`), or `{ command = "…" }`, a line of one of the plugin's own commands as typed after the `/`. Needs `bindings`.

- WIT: `bindings-of: func(target: value) -> result<value, string>`
- Lua: `bindings.of(target: any) -> { string }`
- Answers: a list, each text
- Added in: API 0.10

### `bindings.check`

What giving `target` the key `token` stands for (from `bindings.capture`) would do, as `bindings.bind` would: `{ state = "free" }`, `{ state = "unchanged" }` (it has the key), `{ state = "taken", from }` (it would come off each of `from`), or `{ state = "refused", from }` (one of `from` is the game's own and keeps it). Each of `from` is an action's name, or `{ command, plugin }`. Needs `bindings`.

- WIT: `bindings-check: func(target: value, token: s64) -> result<value, string>`
- Lua: `bindings.check(target: any, token: number) -> BindingsCheckResult`
- Answers: by `state`: `free` (no action and no command has the key); `unchanged` (the target has the key already); `taken` { `from` (a list, each text or { `command` (text: the command line, as typed after the `/`), `plugin` (text: the plugin whose command it is) }: what has the key now, and would lose it) }; `refused` { `from` (a list, each text or { `command` (text: the command line, as typed after the `/`), `plugin` (text: the plugin whose command it is) }: what has the key now; one of them is the game's own and keeps it) }
- Added in: API 0.10

## `files`

### `files.package`

A text file of the plugin's own package.

- WIT: `files-package: func(path: string) -> result<option<string>, string>`
- Lua: `files.package(path: string) -> string?`
- Added in: API 0.7 or earlier

### `files.package_list`

Every file of the plugin's own package, by path.

- WIT: `files-package-list: func() -> result<value, string>`
- Lua: `files.package_list() -> { string }`
- Answers: a list, each text
- Added in: API 0.7 or earlier

### `files.data`

A text file of the plugin's data folder (the player's files for it), or null.

- WIT: `files-data: func(path: string) -> result<option<string>, string>`
- Lua: `files.data(path: string) -> string?`
- Added in: API 0.7 or earlier

### `files.data_list`

Every file in the plugin's data folder, by path.

- WIT: `files-data-list: func() -> result<value, string>`
- Lua: `files.data_list() -> { string }`
- Answers: a list, each text
- Added in: API 0.7 or earlier

### `files.save_data`

Save a text file to the plugin's data folder (at most 4 MiB, 1000 files).

- WIT: `files-save-data: func(path: string, text: string) -> result<bool, string>`
- Lua: `files.save_data(path: string, text: string) -> boolean`
- Added in: API 0.7 or earlier

### `files.publish_data`

Publish a replaceable snapshot in the plugin's data folder (64 KiB, visible paths up to 512 bytes). A disk host can publish in the background, keeping only the latest pending update per path. True on acceptance, false if a previous write to the path failed. Use files.save_data for immediate readback.

- WIT: `files-publish-data: func(path: string, text: string) -> result<bool, string>`
- Lua: `files.publish_data(path: string, text: string) -> boolean`
- Added in: API 0.17

## `act`

### `act.request`

Ask for an action (`act.use`, `combat.attack`, `nav.move_to`, `nav.move_along`, `net.fetch`, ...); answers its id, and its end arrives as `action.completed` or `action.failed`.

- WIT: `act-request: func(action: string, args: value) -> result<option<s64>, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `nav`

### `nav.owner`

The plugin moving the character, or none.

- WIT: `nav-owner: func() -> result<option<string>, string>`
- Lua: `nav.owner() -> string?`
- Added in: API 0.7 or earlier

### `nav.journey`

The journey this plugin has under way (its legs, the leg being carried out, where that leg goes, the way still to go, the goal), or null.

- WIT: `nav-journey: func() -> result<value, string>`
- Lua: `nav.journey() -> any`
- Added in: API 0.7 or earlier

### `nav.show_journey`

Show or hide the host's drawing of this plugin's journey (the arrow, the way on the map and radar); false when it has none.

- WIT: `nav-show-journey: func(on: bool) -> result<bool, string>`
- Lua: `nav.show_journey(on: boolean) -> boolean`
- Added in: API 0.7 or earlier

### `nav.search`

The portals and places the client knows whose names have words beginning with each word of `text` (every one when it is empty), nearest first: `{ total, items, from }`, the nearest `limit` (8 unless given) of the `total` there are, each as `nav.known_portals` or `nav.known_places` gives it with `list` (`portal` or `place`) and `far`, its distance in meters. `opts`: `kind`, a kind or a list of kinds; `portals` and `places` (false leaves that list out); `near` and `within` as `nav.known_portals` takes them. Measured where each is in the world: what stands in a dungeon is where a portal into it stands, and from inside a dungeon what is in it comes first, measured along it; `from` is the place in the world the rest were measured from. Indexed by the host, so it costs the few it answers, not the world's thousands.

- WIT: `nav-search: func(text: string, opts: option<value>) -> result<value, string>`
- Lua: `nav.search(text: string, opts: any?) -> any`
- Added in: API 0.7 or earlier

### `nav.knowledge`

How many portals and places the client knows of this world, by where each was learned: `{ portals = { learned, published, hint }, places = { data, learned, published, hint } }`, a source left out when none is known from it. `hint` is the era's package; `data`, the places the game's data names.

- WIT: `nav-knowledge: func() -> result<value, string>`
- Lua: `nav.knowledge() -> any`
- Added in: API 0.7 or earlier

### `nav.known_portals`

The portals this world's store knows: where each stands and sends, how it is known (learned, published, hint), its uses, failures and level range, and why it was retired. A `filter` keeps those whose name holds `name`, standing in `landblock` (a landblock id; a portal leading into it too), within `within` meters of `near` (the character when left out), nearest first when measured, at most `limit` (never more than 250) from the `from`th (counting from 1). An ask with none of `name`, `landblock` and `within` narrows nothing: it answers a page, the `limit` (100 unless given) nearest `near` or the character, from the `from`th, in name order where there is nowhere to measure from. The next page starts at `from + limit`; a page shorter than its `limit` is the last. A world knows thousands: read it a page at a time, never whole.

- WIT: `nav-known-portals: func(filter: option<value>) -> result<value, string>`
- Lua: `nav.known_portals(filter: any?) -> any`
- Added in: API 0.7 or earlier

### `nav.known_places`

The places the client knows of this world: the towns, landmarks and houses the game's data names, and each lifestone, portal, vendor, person and house it was shown or the server publishes, where it stands, how it is known, when it was seen, and a house's owner. A `filter` as `nav.known_portals` takes, paged the same way, and `kind`, a kind or a list of kinds (which narrows the list).

- WIT: `nav-known-places: func(filter: option<value>) -> result<value, string>`
- Lua: `nav.known_places(filter: any?) -> any`
- Added in: API 0.7 or earlier

### `nav.recalls`

Where the character's recalls land it: each recall (`spell <id>`, `lifestone`, `marketplace`, `house`, `mansion`, `allegiance`) and its landing, learned from its uses and from what sets it (a tie, a lifestone, the last portal taken).

- WIT: `nav-recalls: func() -> result<value, string>`
- Lua: `nav.recalls() -> any`
- Added in: API 0.7 or earlier

### `nav.sight`

Whether a straight line from the character (or `from`) to an object or a place is clear of the world's walls, ground and the objects that stop a body, a metre above each end; null where the host cannot tell.

- WIT: `nav-sight: func(target: value, from: option<value>) -> result<option<bool>, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `nav.sights`

Lines of sight to up to 64 objects or places in one call, each as `nav.sight` looks along it, with `opts` (`from`, `margin`, `creatures`, `height`, `target_height`): one record per target, in order, `{ clear, at, object }`, `{}` where the host cannot tell, or `{ busy = true }` past the frame's budget of sight tests.

- WIT: `nav-sights: func(targets: value, opts: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.12

### `nav.walkable`

Whether a body walking straight from one place to another (objects or places, on the ground) gets there: `{ clear = true }`, or `{ clear = false, stop, why, object }`, `why` one of `wall`, `object` and `drop`; null where the host cannot tell. Counts as four lines of sight against the frame's budget, past which it answers `{ busy = true }`.

- WIT: `nav-walkable: func(from: value, to: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.13

### `nav.stand`

The place a body is put down to stand at a place or an object, within `opts.within` metres of it (2 when absent, at most 10): `{ at, ground, distance }`, `{}` where there is none that near, null where the host cannot tell, or `{ busy = true }` past the frame's budget.

- WIT: `nav-stand: func(place: value, opts: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.13

### `nav.ray`

Where a ray from one place to another (objects or places, each as it stands, or a place at its own height) first meets something, a sphere of `opts.radius` metres (0.05 to 0.5, 0.15 when absent): `{ clear = true }`, or `{ clear = false, at, what, object, normal }`, `what` one of `ground`, `wall` and `object`; null where the host cannot tell, or `{ busy = true }` past the frame's budget.

- WIT: `nav-ray: func(from: value, to: value, opts: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.13

### `nav.shot`

Whether a projectile launched from one place (an object or a place, `opts.height` metres up, 1 when absent) at `opts.speed` metres a second reaches another (`opts.target_height` up) under gravity, along the flat arc or, with `opts.high`, the lob, or in a straight line with `opts.straight`, and whether the arc is clear: `{ reach = false }`, or `{ reach = true, angle, apex, seconds, clear }` with `at`, `what` and `object` where it is not; null where the host cannot tell, or `{ busy = true }` past the frame's budget. Each part of the arc swept counts as one line of sight.

- WIT: `nav-shot: func(from: value, to: value, opts: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.14

### `nav.parse`

A VTank route file's text, read.

- WIT: `nav-parse: func(text: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `meta`

### `meta.parse`

A VTank meta file's text, read: `{ rules }`. With `page`, one page of its rules, about 16 KiB of the text (one rule at least): `{ rules, total, next }`, `total` the meta's rule count and `next` the page to ask for after this one, unless these were the last. The first page is `{}`; after it the host holds the text until the last page, and `text` is not read again.

- WIT: `meta-parse: func(text: string, page: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `profile`

### `profile.usd`

A VTank settings profile's text, read: each table by name, as rows of columns.

- WIT: `profile-usd: func(text: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `text`

### `text.match`

The first match of a pattern in a text, with its groups, or null.

- WIT: `text-match: func(pattern: string, text: string, ignore-case: bool) -> result<value, string>`
- Lua: `regex.match(pattern: string, text: string, ignore_case: boolean) -> TextMatchResult`
- Answers: { `text` (text: the whole match), `groups` (a list, each text: each group, from 1; empty for one that took part in no match), `named` (a table, each value text: the named groups) }, or nil
- Added in: API 0.7 or earlier

## `session`

### `session.info`

The session: its phase, the character list, portal space.

- WIT: `session-info: func() -> result<value, string>`
- Lua: `session.info() -> SessionInfoResult`
- Answers: { `characters` (a list, each { `id` (a whole number), `name` (text) }), `world` (text, or nil), `account` (text, or nil), `phase` (`offline`, `connecting`, `character_select`, `entering`, `in_world` or `disconnected`), `portal_space` (true or false), `context` (`world`, `pregame` or `chargen`) }
- Added in: API 0.7 or earlier

## `peers`

### `peers.send`

Send a message to this plugin's copies in the player's other clients.

- WIT: `peers-send: func(channel: string, data: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: nil
- Added in: API 0.7 or earlier

## `overlay`

### `overlay.add`

Add a marker (`world`, `radar`, `map` or `arrow`); answers its id. A map marker's or a path's `points` are a list of places, or the same places packed: one table of parallel lists of numbers, `{ ns, ew }` or `{ cell, x, y }`, each with `z` or without, all as long, point `i` made of each list's entry `i`.

- WIT: `overlay-add: func(kind: string, marker: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number
- Added in: API 0.7 or earlier

### `overlay.remove`

Remove a marker.

- WIT: `overlay-remove: func(marker: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `overlay.clear`

Remove every marker of a kind, or all.

- WIT: `overlay-clear: func(kind: option<string>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `overlay.batch`

Replace this plugin's batch of world drawing: lines, rings and filled triangles, drawn until the next (`draw.batch`); nil draws none. A triangle's `points` may be packed as a path's are, or as `{ x, y, z }` lists in the player's landblock.

- WIT: `overlay-batch: func(batch: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.10

## `data`

### `data.landblock`

A landblock of the game's data (`0xXXYY`, or a cell within it): its 9 by 9 heights, terrain and roads, and its cells, or null. A host still reading it answers pending (Lua: `nil, "pending"`; a compiled plugin: the error `pending`; over the socket: `unavailable` with the text `pending`): asked again, from the next frame on, it answers. Pending is no error.

- WIT: `data-landblock: func(landblock: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `data.cell`

A dungeon or building cell of the game's data: its place, its portals and the cells seen from it, its floor's outline and its box, or null. A host still reading it answers pending, as `data.landblock` does.

- WIT: `data-cell: func(cell: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `retail_ui`

### `retail_ui.set`

Hide or show (`hidden`) and move (`x`, `y`) one of the game's own panels.

- WIT: `retail-ui-set: func(panel: string, state: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `retail_ui.reset`

Give one of the game's own panels back as the player had it.

- WIT: `retail-ui-reset: func(panel: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `retail_ui.open`

Open one of the game's own pages (`inventory`, `character`, `spellbook`, `effects`, `map`, `social`, `quests`, `character_info`, `options`, `help`), after the player's click or command: false when this interface has no such page. It opens at the next frame.

- WIT: `retail-ui-open: func(page: string) -> result<bool, string>`
- Lua: `retail_ui.open(page: string) -> boolean`
- Added in: API 0.10

### `retail_ui.close`

Close one of the game's own pages: false when this interface has no such page. It closes at the next frame.

- WIT: `retail-ui-close: func(page: string) -> result<bool, string>`
- Lua: `retail_ui.close(page: string) -> boolean`
- Added in: API 0.10

### `retail_ui.pages`

The game's own pages this interface has, each with whether it is open: `{ [page] = open }`.

- WIT: `retail-ui-pages: func() -> result<value, string>`
- Lua: `retail_ui.pages() -> any`
- Added in: API 0.10

## `services`

### `services.offer`

Offer a service to the other plugins in this client (only those `allow` lists, a list of plugin ids, when given); its calls arrive as `service.call` events.

- WIT: `services-offer: func(service: string, allow: option<value>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `services.withdraw`

Stop offering a service.

- WIT: `services-withdraw: func(service: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `services.reply`

Answer a `service.call`: its value, or the error it failed with.

- WIT: `services-reply: func(call: s64, data: value, error: option<string>) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `services.list`

The services this plugin may call: `{ plugin, service }` each.

- WIT: `services-list: func() -> result<value, string>`
- Lua: `services.list() -> ServicesListResult`
- Answers: a list, each { `plugin` (text), `service` (text) }
- Added in: API 0.7 or earlier

## `status`

### `status.publish`

Publish a value under one of the plugin's keys on the status board, or withdraw it with none. A key is letters, digits, `_`, `-` and `.`, at most 64 bytes; a value is a plain value (no bytes), at most 1 KiB as JSON; a plugin publishes at most 64 keys; needs `status`.

- WIT: `status-publish: func(key: string, value: option<value>) -> result<_, string>`
- Lua: `status.publish(key: string, value: any?) -> ()`
- Added in: API 0.16

### `status.read`

The value a plugin publishes under a key, or null; needs `status` and the `plugins.call` permission.

- WIT: `status-read: func(plugin: string, key: string) -> result<value, string>`
- Lua: `status.read(plugin: string, key: string) -> any`
- Added in: API 0.16

### `status.read_all`

Every value a plugin publishes, by key (empty when it publishes none); needs `status` and the `plugins.call` permission.

- WIT: `status-read-all: func(plugin: string) -> result<value, string>`
- Lua: `status.read_all(plugin: string) -> any`
- Added in: API 0.16

### `status.subscribe`

Hear each change of a plugin's values as `status.changed`, at the frame after the one it changed in, once for each key with its last value. Not the plugin's own; at most 64 plugins; needs `status` and the `plugins.call` permission.

- WIT: `status-subscribe: func(plugin: string) -> result<_, string>`
- Lua: `status.subscribe(plugin: string) -> ()`
- Added in: API 0.16

### `status.unsubscribe`

Stop hearing a plugin's changes; needs `status` and the `plugins.call` permission.

- WIT: `status-unsubscribe: func(plugin: string) -> result<_, string>`
- Lua: `status.unsubscribe(plugin: string) -> ()`
- Added in: API 0.16

## `policy`

### `policy.info`

The world's plugin policy.

- WIT: `policy-info: func() -> result<value, string>`
- Lua: `policy.info() -> PolicyInfoResult`
- Answers: { `published` (true or false), `rules` (a table, each value `allow`, `interactive-only` or `deny`: each domain and `session` to its rule), `peers_local` (a whole number, or nil), `notes` (text, or nil) }
- Added in: API 0.7 or earlier

## `loot`

### `loot.load`

Read a VTank loot profile; answers its handle.

- WIT: `loot-load: func(text: string) -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `loot.rules`

A loaded loot profile's rules.

- WIT: `loot-rules: func(profile: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `loot.classify`

The rule an item meets first, or null.

- WIT: `loot-classify: func(profile: s64, object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `loot.needs_appraisal`

Whether an item must be appraised before it can be classified.

- WIT: `loot-needs-appraisal: func(profile: s64, object: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `loot.salvage_combine`

A loaded loot profile's salvage combining: the workmanship ranges by material, or null.

- WIT: `loot-salvage-combine: func(profile: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `permissions`

### `permissions.activation`

Seconds left of the activation the player's last gesture gave.

- WIT: `permissions-activation: func() -> result<f64, string>`
- Lua: `permissions.activation() -> number`
- Added in: API 0.7 or earlier

### `permissions.has`

Whether the plugin may use what a permission covers: every one but net.http, which its manifest must name.

- WIT: `permissions-has: func(permission: string) -> result<bool, string>`
- Lua: `permissions.has(permission: string) -> boolean`
- Added in: API 0.7 or earlier

## `world`

### `world.find`

The ids of the objects a filter matches (by name, class, type, inventory, container, wielder, distance and property conditions).

- WIT: `world-find: func(filter: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a list, each a whole number
- Added in: API 0.7 or earlier

### `world.selection`

The selected object, or null.

- WIT: `world-selection: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: a whole number, or nil
- Added in: API 0.7 or earlier

### `world.light_floor`

Set a floor under the ambient light the world is drawn with, `0xRRGGBB`: each channel is drawn at least that bright from the next frame; 0 takes the floor away. One floor for every plugin, the last one set; it goes when the plugin that set it stops. Drawing only, in this client. Needs `world.light`.

- WIT: `world-light-floor: func(floor: s64) -> result<_, string>`
- Lua: `game.light_floor(floor: number) -> ()`
- Added in: API 0.10

### `world.light`

The ambient light the world is drawn with now and without the floor, and the floor, each `0xRRGGBB`; null while no world is drawn. Needs `world.light`.

- WIT: `world-light: func() -> result<value, string>`
- Lua: `game.light() -> WorldLightResult`
- Answers: { `ambient` (a whole number: the ambient light the world is drawn with now, `0xRRGGBB`), `without_floor` (a whole number: the ambient light it would be drawn with without the floor), `floor` (a whole number: the floor in force, 0 for none) }, or nil
- Added in: API 0.10

## `audio`

### `audio.play`

Play a sound once: one of the game's own by its id (`0x0AXXXXXX`), or a WAV file of the plugin's package by its path; at `volume`, from 0 to 1 (1 when absent), under the player's own sound settings. Needs `audio.play`, and the `audio.play` permission named in the manifest.

- WIT: `audio-play: func(sound: value, volume: option<f64>) -> result<_, string>`
- Lua: `audio.play(sound: any, volume: number?) -> ()`
- Added in: API 0.11

## `ui`

### `ui.window`

Declare (or replace) a window from its UI tree; a new one opens only while the plugin answers the player.

- WIT: `ui-window: func(tree: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.hud`

Declare (or replace) a HUD from its UI tree; a new one opens only while the plugin answers the player.

- WIT: `ui-hud: func(tree: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.get`

A property of a node of a declared window.

- WIT: `ui-get: func(window: string, node: string, property: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.set`

Set a property of a node of a declared window.

- WIT: `ui-set: func(window: string, node: string, property: string, data: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.close`

Close a declared window.

- WIT: `ui-close: func(window: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.show`

Show a declared window again, while the plugin answers the player; otherwise it stays closed.

- WIT: `ui-show: func(window: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `ui.immediate.frame`

The plugin's windows of its own drawing for this frame, in place of the last: `frame` names each window, its triangles and their clips, `data` holds their vertices and indices; needs `ui.immediate`.

- WIT: `ui-immediate-frame: func(frame: value, data: list<u8>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.8

### `ui.immediate.texture`

Make texture `id` `width` by `height` (cleared, or from `pixels`), or with `region` `[x, y, w, h]` replace that part of it from `pixels`: RGBA, 8 bits each; needs `ui.immediate`.

- WIT: `ui-immediate-texture: func(id: s64, width: s64, height: s64, region: option<value>, pixels: option<list<u8>>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.8

### `ui.immediate.release`

Free texture `id`.

- WIT: `ui-immediate-release: func(id: s64) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.8

### `ui.immediate.copy`

Put `text` on the clipboard, while one of the plugin's windows of its own drawing has the focus; needs `ui.immediate.textinput`.

- WIT: `ui-immediate-copy: func(text: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.8

### `ui.drag`

Put a game object on the pointer, as the player picking it up would, while the player holds a button down on one of the plugin's windows of its own drawing: let go over the host's windows or the world, the host does what its own drop does there; over a plugin's window, that plugin hears `ui.dropped`. `ui.drag_ended` tells how it ended; needs `ui.drag`.

- WIT: `ui-drag: func(object: s64) -> result<_, string>`
- Lua: `ui.drag(object: number) -> ()`
- Added in: API 0.10

### `ui.toast`

Show a line briefly at the top of the screen with the plugin's name (1 to 30 seconds, 5 when left out; three at once a plugin).

- WIT: `ui-toast: func(text: string, seconds: option<f64>) -> result<_, string>`
- Lua: `ui.toast(text: string, seconds: number?) -> ()`
- Added in: API 0.7 or earlier

### `ui.camera`

Press (`pressed` true) or let go of one of the game's camera controls, as its own key: `turn_left`, `turn_right`, `raise`, `lower`, `closer` and `farther` go on until let go, `default` and `first_person` act on the press; a plugin's held controls are let go of when it stops. Needs the `ui.camera` permission named in the manifest, on a host with `ui.camera`.

- WIT: `ui-camera: func(control: string, pressed: bool) -> result<_, string>`
- Lua: `ui.camera(control: string, pressed: boolean) -> ()`
- Added in: API 0.10

### `ui.status`

What the plugin bar shows the plugin doing: running, paused or idle.

- WIT: `ui-status: func(status: string) -> result<_, string>`
- Lua: `ui.status(status: string) -> ()`
- Added in: API 0.7 or earlier

## `host`

### `host.info`

The host's name and API version, and its capabilities.

- WIT: `host-info: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Answers: { `api` (text: the API version), `messages` (a whole number: the message stream's version), `name` (text), `version` (text), `capabilities` (a table, each value `full` or `kept` or { `kept` (a list, each text) }: each capability the host offers to how it backs it) }
- Added in: API 0.7 or earlier

### `host.has`

Whether the host offers a capability.

- WIT: `host-has: func(capability: string) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

## `time`

### `time.clock`

Seconds since the plugin loaded, on the frame clock.

- WIT: `time-clock: func() -> result<f64, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier

### `time.unix`

The game's time, as Unix seconds.

- WIT: `time-unix: func() -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))
- Added in: API 0.7 or earlier
