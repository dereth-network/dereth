# Host operations

**Provenance: design.** Generated from the plugin interface's own code, so it cannot drift from it. Do not edit it: `DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test cpu plugins::the_plugin_reference` rewrites it.

Every operation a plugin reaches in its host, from the API's schema (API 0.7.0). A compiled plugin imports each as a function of the WIT interface `host` in [`wit/dereth-plugin.wit`](../wit/dereth-plugin.wit) ([wasm.md](../wasm.md)). A Lua plugin reaches each through the Lua API ([api.md](../api.md)); where one Lua function is the operation one to one, it is named here, and [`dereth.d.luau`](../dereth.d.luau) declares it. The rest of the Lua API (`on`, promises, window and object handles, the libraries) is built on these operations in Lua and is described in [api.md](../api.md).

An operation that fails answers an error saying why (a wrong argument says which). A Lua plugin sees it raised; a compiled one receives it as `err`.

## Types

| schema | WIT | Luau | holds |
|---|---|---|---|
| bool | `bool` | `boolean` | true or false |
| int | `s64` | `number` | a 64-bit signed whole number |
| num | `f64` | `number` | a 64-bit floating-point number |
| str | `string` | `string` | text |
| value | `value` | `any` | any plain value: a table, a list, a string, a number, a boolean or nil; JSON text across the WIT boundary |
| optional | `option<T>` | `T?` | absent (Lua `nil`, WIT `none`), or a value of the inner type |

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
| `magic` | `magic.spell`, `magic.find`, `magic.known` |
| `files` | `files.package`, `files.package_list`, `files.data`, `files.data_list`, `files.save_data` |
| `act` | `act.request` |
| `nav` | `nav.owner`, `nav.journey`, `nav.show_journey`, `nav.search`, `nav.knowledge`, `nav.known_portals`, `nav.known_places`, `nav.recalls`, `nav.sight`, `nav.parse` |
| `meta` | `meta.parse` |
| `profile` | `profile.usd` |
| `text` | `text.match` |
| `session` | `session.info` |
| `peers` | `peers.send` |
| `overlay` | `overlay.add`, `overlay.remove`, `overlay.clear` |
| `data` | `data.landblock`, `data.cell` |
| `retail_ui` | `retail_ui.set`, `retail_ui.reset` |
| `services` | `services.offer`, `services.withdraw`, `services.reply`, `services.list` |
| `policy` | `policy.info` |
| `loot` | `loot.load`, `loot.rules`, `loot.classify`, `loot.needs_appraisal`, `loot.salvage_combine` |
| `permissions` | `permissions.activation`, `permissions.has` |
| `world` | `world.find`, `world.selection` |
| `ui` | `ui.window`, `ui.hud`, `ui.get`, `ui.set`, `ui.close`, `ui.show`, `ui.toast`, `ui.status` |
| `host` | `host.info`, `host.has` |
| `time` | `time.clock`, `time.unix` |

94 operations in 31 namespaces.

## `console`

### `console.print`

A line the plugin prints: told in the chat under its name.

- WIT: `console-print: func(text: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `events`

### `events.subscribe`

Hear an event by name from now on (delivered to `deliver`).

- WIT: `events-subscribe: func(event: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `events.unsubscribe`

Stop hearing an event.

- WIT: `events-unsubscribe: func(event: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `events.bytes`

The bytes of the event being delivered, when its data is bytes (`deliver` is handed `null` for it); empty otherwise. A Lua handler is handed them as a `buffer` instead.

- WIT: `events-bytes: func() -> result<list<u8>, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `chat`

### `chat.print`

Print a line in the chat window, for the player only; `style` is a chat kind.

- WIT: `chat-print: func(text: string, style: option<string>) -> result<_, string>`
- Lua: `chat.print(text: string, style: string?) -> ()`

### `chat.hide`

Hide an incoming chat line (by its `chat.line` event's `line`); needs `chat.filter`.

- WIT: `chat-hide: func(line: s64) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `chat.send`

Say a line, or type a command, as the player would in the chat bar.

- WIT: `chat-send: func(text: string) -> result<_, string>`
- Lua: `chat.say(text: string) -> ()`

## `commands`

### `commands.add`

Claim a typed `/verb`; the line arrives as a `command` event.

- WIT: `commands-add: func(verb: string, help: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `commands.remove`

Give up a claimed `/verb`.

- WIT: `commands-remove: func(verb: string) -> result<_, string>`
- Lua: `commands.remove(verb: string) -> ()`

## `task`

### `task.timer`

Start a timer; each time it is due a `task.timer` event with its id arrives.

- WIT: `task-timer: func(ms: f64, repeat: bool) -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `task.soon`

Start a timer due at once, for long work waiting between its pieces: its `task.timer` event may arrive in this same frame, while the plugin has time left there for long work, else in the next.

- WIT: `task-soon: func() -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `task.cancel`

Cancel a timer.

- WIT: `task-cancel: func(timer: s64) -> result<_, string>`
- Lua: `task.cancel(timer: number) -> ()`

### `task.budget_left`

The milliseconds of its time budget the entry in progress has left; 0 once it has run out.

- WIT: `task-budget-left: func() -> result<f64, string>`
- Lua: `task.budget_left() -> number`

### `task.error`

Report an error the plugin caught: told in the chat, the whole of it in the log.

- WIT: `task-error: func(message: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `store`

### `store.get`

A value kept in a store scope (`global`, `world` or `character`).

- WIT: `store-get: func(scope: string, key: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `store.set`

Keep a value in a store scope; `null` removes it.

- WIT: `store-set: func(scope: string, key: string, data: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `player`

### `player.get`

A field of the player's character (`name`, `health`, `xp`, `position`, ...).

- WIT: `player-get: func(field: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `player.int`

The character's own integer property `key`, or null.

- WIT: `player-int: func(key: s64) -> result<value, string>`
- Lua: `game.player_int(key: number) -> any`

## `object`

### `object.exists`

Whether the client knows the object.

- WIT: `object-exists: func(object: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.get`

A field of an object (`name`, `class`, `container`, `position`, ...).

- WIT: `object-get: func(object: s64, field: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.distance`

The object's distance from the character in metres, or null.

- WIT: `object-distance: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.int`

An integer property of an object, or null.

- WIT: `object-int: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.float`

A float property of an object, or null.

- WIT: `object-float: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.string`

A string property of an object, or null.

- WIT: `object-string: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.bool`

A boolean property of an object, or null.

- WIT: `object-bool: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.int64`

A 64-bit integer property of an object, or null.

- WIT: `object-int64: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.did`

A data-id property of an object (a number naming game data), or null.

- WIT: `object-did: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.iid`

An instance-id property of an object (another object's id), or null.

- WIT: `object-iid: func(object: s64, key: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.health`

What the client knows of an object's health (`current`, `max`, `fraction`), or null.

- WIT: `object-health: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.appraisal`

The last appraisal of an object, or null.

- WIT: `object-appraisal: func(object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `object.properties`

Every property the client knows of an object (`ints`, `int64s`, `floats`, `strings`, `bools`, `dids`, `iids`, each by number), or one type's, or null.

- WIT: `object-properties: func(object: s64, type: option<string>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `inventory`

### `inventory.items`

The ids of the items the character holds.

- WIT: `inventory-items: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `inventory.open_container`

The container the character has open, or null.

- WIT: `inventory-open-container: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `inventory.free_slots`

Free slots in the main pack, or null.

- WIT: `inventory-free-slots: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `inventory.packs`

The character's packs in the order the main pack shows them, the main pack first: `id`, `name`, `capacity`, `used` each, or null.

- WIT: `inventory-packs: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `vendor`

### `vendor.info`

The open vendor, or null.

- WIT: `vendor-info: func() -> result<value, string>`
- Lua: `vendor.info() -> any`

## `trade`

### `trade.info`

The open trade, or null.

- WIT: `trade-info: func() -> result<value, string>`
- Lua: `trade.info() -> any`

## `magic`

### `magic.spell`

A spell of the spell table, or null.

- WIT: `magic-spell: func(spell: s64) -> result<value, string>`
- Lua: `magic.spell(spell: number) -> any`

### `magic.find`

Every spell of the spell table with this name, case aside, as `magic.spell` gives each: the ones the character knows first, then the rest, each in id order. One name can be several spells.

- WIT: `magic-find: func(name: string) -> result<value, string>`
- Lua: `magic.find(name: string) -> any`

### `magic.known`

The character's spell book, in id order: every spell it knows that the spell table has, or `count` of them from the `from`th (from 1).

- WIT: `magic-known: func(from: option<s64>, count: option<s64>) -> result<value, string>`
- Lua: `magic.known(from: number?, count: number?) -> any`

## `files`

### `files.package`

A text file of the plugin's own package.

- WIT: `files-package: func(path: string) -> result<option<string>, string>`
- Lua: `files.package(path: string) -> string?`

### `files.package_list`

Every file of the plugin's own package, by path.

- WIT: `files-package-list: func() -> result<value, string>`
- Lua: `files.package_list() -> any`

### `files.data`

A text file of the plugin's data folder (the player's files for it), or null.

- WIT: `files-data: func(path: string) -> result<option<string>, string>`
- Lua: `files.data(path: string) -> string?`

### `files.data_list`

Every file in the plugin's data folder, by path.

- WIT: `files-data-list: func() -> result<value, string>`
- Lua: `files.data_list() -> any`

### `files.save_data`

Save a text file to the plugin's data folder (at most 4 MiB, 1000 files).

- WIT: `files-save-data: func(path: string, text: string) -> result<bool, string>`
- Lua: `files.save_data(path: string, text: string) -> boolean`

## `act`

### `act.request`

Ask for an action (`act.use`, `combat.attack`, `nav.move_to`, `nav.move_along`, `net.fetch`, ...); answers its id, and its end arrives as `action.completed` or `action.failed`.

- WIT: `act-request: func(action: string, args: value) -> result<option<s64>, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `nav`

### `nav.owner`

The plugin moving the character, or none.

- WIT: `nav-owner: func() -> result<option<string>, string>`
- Lua: `nav.owner() -> string?`

### `nav.journey`

The journey this plugin has under way (its legs, the leg being carried out, where that leg goes, the way still to go, the goal), or null.

- WIT: `nav-journey: func() -> result<value, string>`
- Lua: `nav.journey() -> any`

### `nav.show_journey`

Show or hide the host's drawing of this plugin's journey (the arrow, the way on the map and radar); false when it has none.

- WIT: `nav-show-journey: func(on: bool) -> result<bool, string>`
- Lua: `nav.show_journey(on: boolean) -> boolean`

### `nav.search`

The portals and places the client knows whose names have words beginning with each word of `text` (every one when it is empty), nearest first: `{ total, items, from }`, the nearest `limit` (8 unless given) of the `total` there are, each as `nav.known_portals` or `nav.known_places` gives it with `list` (`portal` or `place`) and `far`, its distance in meters. `opts`: `kind`, a kind or a list of kinds; `portals` and `places` (false leaves that list out); `near` and `within` as `nav.known_portals` takes them. Measured where each is in the world: what stands in a dungeon is where a portal into it stands, and from inside a dungeon what is in it comes first, measured along it; `from` is the place in the world the rest were measured from. Indexed by the host, so it costs the few it answers, not the world's thousands.

- WIT: `nav-search: func(text: string, opts: option<value>) -> result<value, string>`
- Lua: `nav.search(text: string, opts: any?) -> any`

### `nav.knowledge`

How many portals and places the client knows of this world, by where each was learned: `{ portals = { learned, published, hint }, places = { data, learned, published, hint } }`, a source left out when none is known from it. `hint` is the era's package; `data`, the places the game's data names.

- WIT: `nav-knowledge: func() -> result<value, string>`
- Lua: `nav.knowledge() -> any`

### `nav.known_portals`

The portals this world's store knows: where each stands and sends, how it is known (learned, published, hint), its uses, failures and level range, and why it was retired. A `filter` keeps those whose name holds `name`, standing in `landblock` (a landblock id; a portal leading into it too), within `within` meters of `near` (the character when left out), nearest first when measured, at most `limit`.

- WIT: `nav-known-portals: func(filter: option<value>) -> result<value, string>`
- Lua: `nav.known_portals(filter: any?) -> any`

### `nav.known_places`

The places the client knows of this world: the towns, landmarks and houses the game's data names, and each lifestone, portal, vendor, person and house it was shown or the server publishes, where it stands, how it is known, when it was seen, and a house's owner. A `filter` as `nav.known_portals` takes, and `kind`, a kind or a list of kinds.

- WIT: `nav-known-places: func(filter: option<value>) -> result<value, string>`
- Lua: `nav.known_places(filter: any?) -> any`

### `nav.recalls`

Where the character's recalls land it: each recall (`spell <id>`, `lifestone`, `marketplace`, `house`, `mansion`, `allegiance`) and its landing, learned from its uses and from what sets it (a tie, a lifestone, the last portal taken).

- WIT: `nav-recalls: func() -> result<value, string>`
- Lua: `nav.recalls() -> any`

### `nav.sight`

Whether a straight line from the character (or `from`) to an object or a place is clear of the world's walls, ground and the objects that stop a body, a metre above each end; null where the host cannot tell.

- WIT: `nav-sight: func(target: value, from: option<value>) -> result<option<bool>, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `nav.parse`

A VTank route file's text, read.

- WIT: `nav-parse: func(text: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `meta`

### `meta.parse`

A VTank meta file's text, read: `{ rules }`. With `page`, one page of its rules, about 16 KiB of the text (one rule at least): `{ rules, total, next }`, `total` the meta's rule count and `next` the page to ask for after this one, unless these were the last. The first page is `{}`; after it the host holds the text until the last page, and `text` is not read again.

- WIT: `meta-parse: func(text: string, page: option<value>) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `profile`

### `profile.usd`

A VTank settings profile's text, read: each table by name, as rows of columns.

- WIT: `profile-usd: func(text: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `text`

### `text.match`

The first match of a pattern in a text, with its groups, or null.

- WIT: `text-match: func(pattern: string, text: string, ignore-case: bool) -> result<value, string>`
- Lua: `regex.match(pattern: string, text: string, ignore_case: boolean) -> any`

## `session`

### `session.info`

The session: its phase, the character list, portal space.

- WIT: `session-info: func() -> result<value, string>`
- Lua: `session.info() -> any`

## `peers`

### `peers.send`

Send a message to this plugin's copies in the player's other clients.

- WIT: `peers-send: func(channel: string, data: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `overlay`

### `overlay.add`

Add a marker (`world`, `radar`, `map` or `arrow`); answers its id.

- WIT: `overlay-add: func(kind: string, marker: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `overlay.remove`

Remove a marker.

- WIT: `overlay-remove: func(marker: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `overlay.clear`

Remove every marker of a kind, or all.

- WIT: `overlay-clear: func(kind: option<string>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `data`

### `data.landblock`

A landblock of the game's data (`0xXXYY`, or a cell within it): its 9 by 9 heights, terrain and roads, and its cells, or null.

- WIT: `data-landblock: func(landblock: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `data.cell`

A dungeon or building cell of the game's data: its place, its portals and the cells seen from it, its floor's outline and its box, or null.

- WIT: `data-cell: func(cell: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `retail_ui`

### `retail_ui.set`

Hide or show (`hidden`) and move (`x`, `y`) one of the game's own panels.

- WIT: `retail-ui-set: func(panel: string, state: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `retail_ui.reset`

Give one of the game's own panels back as the player had it.

- WIT: `retail-ui-reset: func(panel: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `services`

### `services.offer`

Offer a service to the other plugins in this client (only those `allow` lists, a list of plugin ids, when given); its calls arrive as `service.call` events.

- WIT: `services-offer: func(service: string, allow: option<value>) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `services.withdraw`

Stop offering a service.

- WIT: `services-withdraw: func(service: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `services.reply`

Answer a `service.call`: its value, or the error it failed with.

- WIT: `services-reply: func(call: s64, data: value, error: option<string>) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `services.list`

The services this plugin may call: `{ plugin, service }` each.

- WIT: `services-list: func() -> result<value, string>`
- Lua: `services.list() -> any`

## `policy`

### `policy.info`

The world's plugin policy.

- WIT: `policy-info: func() -> result<value, string>`
- Lua: `policy.info() -> any`

## `loot`

### `loot.load`

Read a VTank loot profile; answers its handle.

- WIT: `loot-load: func(text: string) -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `loot.rules`

A loaded loot profile's rules.

- WIT: `loot-rules: func(profile: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `loot.classify`

The rule an item meets first, or null.

- WIT: `loot-classify: func(profile: s64, object: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `loot.needs_appraisal`

Whether an item must be appraised before it can be classified.

- WIT: `loot-needs-appraisal: func(profile: s64, object: s64) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `loot.salvage_combine`

A loaded loot profile's salvage combining: the workmanship ranges by material, or null.

- WIT: `loot-salvage-combine: func(profile: s64) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `permissions`

### `permissions.activation`

Seconds left of the activation the player's last gesture gave.

- WIT: `permissions-activation: func() -> result<f64, string>`
- Lua: `permissions.activation() -> number`

### `permissions.has`

Whether the plugin may use what a permission covers: every one but net.http, which its manifest must name.

- WIT: `permissions-has: func(permission: string) -> result<bool, string>`
- Lua: `permissions.has(permission: string) -> boolean`

## `world`

### `world.find`

The ids of the objects a filter matches (by name, class, type, container, wielder, distance and property conditions).

- WIT: `world-find: func(filter: value) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `world.selection`

The selected object, or null.

- WIT: `world-selection: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `ui`

### `ui.window`

Declare (or replace) a window from its UI tree; a new one opens only while the plugin answers the player.

- WIT: `ui-window: func(tree: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.hud`

Declare (or replace) a HUD from its UI tree; a new one opens only while the plugin answers the player.

- WIT: `ui-hud: func(tree: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.get`

A property of a node of a declared window.

- WIT: `ui-get: func(window: string, node: string, property: string) -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.set`

Set a property of a node of a declared window.

- WIT: `ui-set: func(window: string, node: string, property: string, data: value) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.close`

Close a declared window.

- WIT: `ui-close: func(window: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.show`

Show a declared window again, while the plugin answers the player; otherwise it stays closed.

- WIT: `ui-show: func(window: string) -> result<_, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `ui.toast`

Show a line briefly at the top of the screen with the plugin's name (1 to 30 seconds, 5 when left out; three at once a plugin).

- WIT: `ui-toast: func(text: string, seconds: option<f64>) -> result<_, string>`
- Lua: `ui.toast(text: string, seconds: number?) -> ()`

### `ui.status`

What the plugin bar shows the plugin doing: running, paused or idle.

- WIT: `ui-status: func(status: string) -> result<_, string>`
- Lua: `ui.status(status: string) -> ()`

## `host`

### `host.info`

The host's name and API version.

- WIT: `host-info: func() -> result<value, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `host.has`

Whether the host offers a capability.

- WIT: `host-has: func(capability: string) -> result<bool, string>`
- Lua: through the Lua API ([api.md](../api.md))

## `time`

### `time.clock`

Seconds since the plugin loaded, on the frame clock.

- WIT: `time-clock: func() -> result<f64, string>`
- Lua: through the Lua API ([api.md](../api.md))

### `time.unix`

The game's time, as Unix seconds.

- WIT: `time-unix: func() -> result<s64, string>`
- Lua: through the Lua API ([api.md](../api.md))
