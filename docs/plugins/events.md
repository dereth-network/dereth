# Events

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin hears events by name: `on(name, handler)` registers a handler, `off(name, handler)`
removes it. An event is named `domain.event` and its handler receives one table. Subscribing to a
name this version does not define is an error, so a misspelt name is caught at once.

## Order

A plugin hears `plugin.loaded` as it loads, at once: right after its entry file has run (and after
`plugin.reload`, on a reload), before the frame's events. Every other event comes once per frame,
at the host's one point in the frame, where the host delivers the frame's events in this order:

0. **Contexts**: `context.end` to each plugin no longer active, then `context.begin` to each
   plugin now active, in load order (see [Where a plugin runs](#where-a-plugin-runs)); then
   **messages**: to a plugin listening, each of the frame's messages as
   `messages.raw.received` or `messages.raw.sent` (its bytes), `messages.<name>` and
   `messages.any` ([the message stream](messages.md)), before the changes they made.
1. **Session**: `session.login_failed` (an entry the server refused), then `session.pregame` (the
   character list is up) or `session.disconnect`; then `session.logout`, then `session.login`,
   then `session.enter_world`; then `session.portal_enter` or `session.portal_exit`.
2. **Objects**: every `world.object_created`, then every `world.object_removed`, each in id order;
   then every `world.object_changed`, then every `world.object_moved`, each in id order.
3. **Selection**: `world.selection_changed`.
4. **Character**: `character.vital` (health, stamina, mana), `character.xp`,
   `character.luminance`, `character.death`, `character.fellowship`, then
   `character.enchantment_added` and `character.enchantment_removed`; then `quests.changed`; then
   `toolbar.changed`.
5. **Inventory**: `inventory.container_closed` then `inventory.container_opened`; the player's
   items added, moved and removed, each in id order; then `items.appraised`, in id order.
6. **Commerce**: `commerce.vendor_closed` then `commerce.vendor_opened`, or
   `commerce.vendor_changed`; then the trade's
   `commerce.trade_opened`, `commerce.trade_changed` or `commerce.trade_closed`.
7. **Actions**: each move along's `nav.point_reached`, a journey's `nav.journey_planned`, `nav.journey_leg` and `nav.journey_learned`,
   in the order they happened, to the plugin whose journey it is; then `craft.confirm` and
   `game.confirm`, each to the plugin whose combine, give or use the question follows; then every
   `social.question` asked, then every `social.question_ended`; then `action.completed` and
   `action.failed`, each to the plugin whose action it was, after the state changes that settled
   it.
8. **Chat**: `quests.flags_changed`, when the frame's lines changed the server's quest flags;
   then each `chat.line` in the order the lines arrived.
9. **Commands** the player typed, each to the plugin that claimed it; then each `service.call`
   made in the frame before, to the plugin offering the service; then each `status.changed` due,
   to each plugin subscribed to its publisher ([the status board](services.md#the-status-board));
   then the commands the player ran by a hotkey, a key or the plugin panel.
10. **Policy**: `session.world_policy`, when the policy in force changed. The policy a plugin finds
    in force as it loads is not told: it reads it with `policy.info()`. A host handed its world's
    policy before its plugins' first frame tells it in that frame, so a plugin loaded for the world
    hears it before `session.login`.
11. **Peers**: each `peers.message`, in the order it arrived, to the plugin of the id that sent it.
12. **Window input**: the `ui.*` events (`ui.immediate.input`, `ui.dropped` and `ui.drag_ended`
    among them), the `map.clicked` events and the `world.picked` events since the last frame, in the
    order the player acted; then `ui.immediate.screen`, to each plugin it is told
    ([immediate.md](immediate.md#the-area-and-its-pixels)).
13. **Timers** that came due, earliest first; of those due at the same time, the plugin loaded first,
    then the timer started first.
14. **Frame facts**: `frame.facts`, last.

Within one event, handlers run in the order they were registered, and plugins in the order they
were loaded. The first frame after login sets the baseline: the values a character logs in with
are not changes, and the objects the world holds then are not announced (no `world.object_created`
for them; they are there to read). An object that arrives in a later frame is announced, even one
of the login's own.

What the player chooses not to see goes as an object that leaves the world does. When Dereth's
Players of Other Worlds option turns to Hidden, each player of another world and what they hold is
told by `world.object_removed`, and nothing more is told of them; shown again, each is told by
`world.object_created`.

The selection goes with its object. When the selected object leaves the world (it is destroyed,
or the server takes it away), nothing is selected any more, as the game's own client clears its
selection then: the frame that tells its `world.object_removed` then tells
`world.selection_changed`, `id` nil and `previous` the object's, and `game.selection()` answers nil.

## The events

The plugin API's schema declares each event's data, and these tables are generated from it, as
are [the WIT records](wit/dereth-plugin.wit) and [the Luau types](dereth.d.luau)
([wasm.md](wasm.md#the-files-generated-from-the-apis-schema)).

<!-- generated from the plugin API's schema: do not edit -->

| event | the table's fields | added in |
|---|---|---|
| `session.pregame` | `characters` (a list, each { `id` (a whole number), `name` (text) }), `world` (text, or nil), `account` (text, or nil), `phase` (`offline`, `connecting`, `character_select`, `entering`, `in_world` or `disconnected`), `portal_space` (true or false), `context` (`world`, `pregame` or `chargen`): the character list is up, after connecting and after each log-off; the same table as `session.info()` | API 0.7 or earlier |
| `session.login` | `id` (a whole number: the player's object id), `character` (text: the character's name) | API 0.7 or earlier |
| `session.login_failed` | `code` (a whole number), `reason` (a word): the server refused an entry (see [pre-game](pregame.md)) | API 0.7 or earlier |
| `session.enter_world` | `id` (a whole number) | API 0.7 or earlier |
| `session.portal_enter` | none: the character entered portal space (a teleport, or the arrival in the world at login) | API 0.7 or earlier |
| `session.portal_exit` | none: the character has been placed at the teleport's destination | API 0.7 or earlier |
| `session.logout` | none | API 0.7 or earlier |
| `session.disconnect` | none: the connection ended | API 0.7 or earlier |
| `session.world_policy` | `published` (true or false), `rules` (a table, each value `allow`, `interactive-only` or `deny`: each domain and `session` to its rule) | API 0.7 or earlier |
| `world.object_created` | `id` (a whole number), `name` (text, or nil), `class` (text, or nil: see [the Lua interface](api.md#objects)) | API 0.7 or earlier |
| `world.object_changed` | `id` (a whole number), `changed` (a list, each `name`, `stack`, `value`, `burden`, `container`, `wielder`, `icon`, `slot`, `uses`, `flags`, `appraisal` or `health`: the keys whose value differs from the last frame's, in this order; `flags` is the public description's flags, `appraisal` a new appraisal, `health` a fellow's figures or a creature's appraisal): an object's first frame sets its baseline | API 0.7 or earlier |
| `world.object_moved` | `id` (a whole number), `position` (a `place`), `moved` (a number: metres from where it was last said to be): said when an object with a place in the world is a metre or more from where the last one put it; its first place sets the baseline, and an object taken into a container is forgotten | API 0.7 or earlier |
| `world.object_removed` | `id` (a whole number) | API 0.7 or earlier |
| `world.selection_changed` | `id` (a whole number, or nil: nil when nothing is selected), `previous` (a whole number, or nil), `source` (`client`, `keyboard`, `mouse`, `plugin` or `unknown`: who changed it, from API 0.16: the client itself, the player with a key or the mouse, a plugin, or a sender the host cannot name), `plugin` (text, or absent: from API 0.16, the id of the plugin whose action changed it, when one did) | API 0.7 or earlier |
| `character.vital` | `vital` (`health`, `stamina` or `mana`), `current` (a whole number), `max` (a whole number), `previous` (a whole number) | API 0.7 or earlier |
| `character.xp` | `total` (a whole number), `unassigned` (a whole number), `gained` (a whole number: the change in `total`; 0 when only `unassigned` moved) | API 0.7 or earlier |
| `character.luminance` | `earned` (a whole number), `max` (a whole number), `gained` (a whole number) | API 0.7 or earlier |
| `character.death` | `deaths` (a whole number: the character's count of deaths): the character died (its count of deaths rose) | API 0.7 or earlier |
| `character.enchantment_added` | `spell` (a whole number), `name` (text), `remaining` (a number, or nil: seconds; nil when it does not run out) | API 0.7 or earlier |
| `character.enchantment_removed` | `spell` (a whole number), `name` (text) | API 0.7 or earlier |
| `character.fellowship` | `change` (`joined`, `left` or `changed`: `changed`: a fellow came or went, or the leader or the name changed), `name` (text, or nil: nil once left), `members` (a list, each a whole number: their ids): a fellow's vitals are `world.object_changed` with `health`, and `game.player.fellowship` | API 0.7 or earlier |
| `quests.changed` | `added` (a list, each a whole number: contracts the character holds now and did not before), `updated` (a list, each a whole number: contracts the server sent again: a stage or a timer changed, or was restated), `removed` (a list, each a whole number: contracts no longer held: abandoned, or taken away by the server): after the change: `quests.list` answers the new list. Unlike the character's other values, the contracts the server sends at login are announced, as `added`. Needs `quests` | API 0.10 |
| `quests.flags_changed` | `state` (`shared` or `unavailable`: as `quests.flags()` now answers): the server's answer about the character's quest flags changed: a request answered, or the player's own `@myquests` naming a flag; `quests.flags()` reads it. Needs `quests.flags` | API 0.10 |
| `toolbar.changed` | `slots` (a list, each a `shortcut`: every slot that holds something now, as `toolbar.get` gives them): a slot of the shortcut bar changed: something put in or taken out, by the player, a plugin or the server, or the bar arriving at login. Needs `toolbar` | API 0.10 |
| `inventory.container_opened` | `id` (a whole number: the corpse, chest or other container): its contents have arrived | API 0.7 or earlier |
| `inventory.container_closed` | `id` (a whole number) | API 0.7 or earlier |
| `inventory.item_added` | `id` (a whole number), `container` (a whole number: the player's id for the main pack and for what is worn) | API 0.7 or earlier |
| `inventory.item_removed` | `id` (a whole number) | API 0.7 or earlier |
| `inventory.item_moved` | `id` (a whole number), `container` (a whole number), `previous` (a whole number) | API 0.7 or earlier |
| `items.appraised` | `id` (a whole number): an appraisal arrived, whoever asked for it | API 0.7 or earlier |
| `craft.confirm` | `question` (a whole number: answered with `act.confirm`), `item` (a whole number), `target` (a whole number), `text` (text), `chance` (a number, or absent: the one the server gives, 0 to 1; absent when its text gives none): the server asks whether to go on with a combine this plugin sent (`act.use_on`), as it does when the character's craft dialog option is on. Only the plugin whose combine it is hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question about the player's own combine is the player's, and no plugin hears it | API 0.7 or earlier |
| `game.confirm` | `question` (a whole number: answered with `act.confirm`), `type` (`yes_no` or `augmentation`: `augmentation` for using an augmentation), `after` (`give` or `use`), `object` (a whole number: what the plugin gave to, or what it used), `text` (text): the server asks Yes or No after a give or a use this plugin sent (`items.give`, `act.use`, `act.use_on`), with nothing else given or used since. Only that plugin hears it, and answers it with `act.confirm`; one left unanswered for 10 seconds is answered No. A question after the player's own give or use is the player's, and no plugin hears it | API 0.7 or earlier |
| `social.question` | `question` (a whole number: answered with `social.answer`), `type` (`fellowship`, `allegiance` or `yes_no`: `fellowship`: someone invites the character into their fellowship; `allegiance`: someone swears allegiance to it; `yes_no`: a Yes/No after the player's own give or use), `text` (text): the server puts a question to the character: the player is asked as the game always asks, and a plugin may answer too with `social.answer`; the first answer the client sends is the answer. A question about a plugin's own give, use or combine is never one of these | API 0.16 |
| `social.question_ended` | `question` (a whole number), `by` (`player`, `plugin` or `server`: `server` when the server took it back unanswered), `yes` (true or false, or absent: the answer; absent when the server took it back), `plugin` (text, or absent: the id of the plugin that answered, when one did): a question put to the character (`social.question`) ended: answered, or taken back by the server | API 0.16 |
| `commerce.vendor_opened` | `id` (a whole number: the vendor) | API 0.7 or earlier |
| `commerce.vendor_closed` | `id` (a whole number) | API 0.7 or earlier |
| `commerce.vendor_changed` | `id` (a whole number): the open vendor's list, rates or currency changed (the server sends its list again after a purchase or a sale); `vendor.info()` reads it | API 0.9 |
| `commerce.trade_opened` | `partner` (a whole number) | API 0.7 or earlier |
| `commerce.trade_changed` | `partner` (a whole number): an item was added or taken back, or either side accepted | API 0.7 or earlier |
| `commerce.trade_closed` | none | API 0.7 or earlier |
| `chat.line` | `line` (a whole number: its place among this frame's lines, from 0, for `chat.hide`), `text` (text: the line as the chat window prints it, without a line break at either end), `kind` (a word or a whole number: below; the line's type number when it has no name), `type` (a whole number: the line's type number, which `kind` names), `window` (a whole number), `prefix` (text, or nil), `action` (a whole number, or absent: on a line the client printed itself as it carried out a plugin's action (a spell's "Casting" line), or as it reported the server turning down that action's move, gift, wield or purchase of an item: that action's id, so a plugin knows its own action's lines from the player's) | API 0.7 or earlier |
| `ui.clicked` | `window` (text), `id` (text) | API 0.7 or earlier |
| `ui.changed` | `window` (text), `id` (text), `value` (any value: the node's new value: text, a number or a boolean by its kind) | API 0.7 or earlier |
| `ui.selected` | `window` (text), `id` (text), `rows` (a list, each a whole number: the selected rows, from 1), `column` (a whole number, or nil: the list's column the pointer chose the row in, from 1; nil for a tab, or a row the pad chose) | API 0.7 or earlier |
| `ui.closed` | `window` (text): the player closed it, from its close box or the plugin bar | API 0.7 or earlier |
| `ui.opened` | `window` (text): the player opened it from the plugin bar | API 0.7 or earlier |
| `ui.resized` | `window` (text), `width` (a whole number: character cells), `height` (a whole number: lines): the player let go of a resizable window's edge, corner or grip at this size, within the bounds the window declares | API 0.7 or earlier |
| `ui.minimized` | `window` (text): the player rolled the window up to its title bar with its minimize button ([ui.md](ui.md#minimizing-a-window)) | API 0.7 or earlier |
| `ui.restored` | `window` (text): the player showed a rolled up window whole again with its minimize button | API 0.7 or earlier |
| `ui.immediate.screen` | `width` (a number: the area the plugin's windows of its own drawing are drawn in, in its logical pixels), `height` (a number), `scale` (a number: the screen's pixels to one of them): told as the plugin becomes active and whenever it changes, without subscribing, on a host with `ui.immediate` ([immediate.md](immediate.md)) | API 0.8 |
| `ui.dropped` | `window` (a whole number: the window, its own number), `object` (a whole number: what was dropped), `x` (a number: where, as the window's input gives places), `y` (a number): the player let go of a game object where one of the plugin's own windows is drawn; nothing happens in the game, on a host with `ui.drag` ([immediate.md](immediate.md#drags)) | API 0.10 |
| `ui.drag_ended` | `object` (a whole number), `outcome` (`host`, `plugin` or `cancelled`: the host's own drop took it, a plugin's window did, or it was given up): a drag the plugin started (`ui.drag`) ended | API 0.10 |
| `ui.immediate.input` | `window` (a whole number: the window, by its number); and by `kind`: `move` { `x` (a number: the pointer, in logical pixels), `y` (a number) }; `down` { `x` (a number: the pointer, in logical pixels), `y` (a number), `button` (`left`, `right` or `middle`) }; `up` { `x` (a number: the pointer, in logical pixels), `y` (a number), `button` (`left`, `right` or `middle`) }; `wheel` { `x` (a number: the pointer, in logical pixels), `y` (a number), `wheel` (a number: notches, up positive) }; `left` (the pointer left the window); `key` { `key` (text: the key's name), `down` (true or false), `ctrl` (true or false), `shift` (true or false), `alt` (true or false) }; `text` { `text` (text) } (text typed); `paste` { `text` (text) } (text pasted); `focus`; `blur`: the player's pointer, keys and text on one of the plugin's own windows ([immediate.md](immediate.md#input)) | API 0.8 |
| `ui.canvas` | `window` (text), `id` (text), `x` (a number: the pointer), `y` (a number), `wheel` (a number: notches, up positive), `dx` (a number: the drag this move), `dy` (a number): all in the canvas's own pixels: the wheel turned over a canvas declared `pointer = true`, or the pointer dragged across it ([ui.md](ui.md)) | API 0.7 or earlier |
| `map.clicked` | `position` (a `coords`: the place under the pointer), `button` (`left`, `right` or `middle`), `modifiers` ({ `ctrl` (true or false), `shift` (true or false), `alt` (true or false) }: each true while held): the player pressed the game's world map ([below](#clicks-on-the-map)) | API 0.7 or earlier |
| `world.picked` | `object` (a whole number: the object under the pointer): the player picked an object in the world for the plugins, with the host's key for it; the selection is unchanged ([below](#picks-in-the-world)) | API 0.10 |
| `action.completed` | `id` (a whole number), `action` (text: its name, `items.move`), `value` (any value: an appraisal's table, say; nil for most) | API 0.7 or earlier |
| `service.call` | `id` (a whole number), `from` (text: the calling plugin), `service` (text), `args` (any value), `gesture` (true or false: whether the call followed the player's gesture): a call to a service this plugin offers ([services.md](services.md)); the Lua interface answers it with the offered function | API 0.7 or earlier |
| `status.changed` | `plugin` (text: the plugin that publishes it), `key` (text), `value` (any value: its value at the end of the frame it changed in; nil when it was withdrawn): a value on the status board, of a plugin this one subscribes to, has changed: once for each key changed in a frame, at the next frame. Needs `status` | API 0.16 |
| `action.failed` | `id` (a whole number), `action` (text), `reason` (text: see [actions](actions.md#how-an-action-ends)), `door` (a `door`, or absent: for a journey a shut door stopped), `creature` ({ `object` (a whole number: the creature), `name` (text) }, or absent: for a journey a creature stopped ([nav](nav.md#a-creature-in-the-way))) | API 0.7 or earlier |
| `nav.point_reached` | `id` (a whole number: the move along's promise), `index` (a whole number: of the point reached, from 1): a move along of this plugin's reached one of its points ([nav](nav.md#moving-along-a-path)) | API 0.7 or earlier |
| `nav.journey_planned` | `id` (a whole number: the journey's promise), `legs` (a list, each a `leg`), `seconds` (a number), `reason` (text, or absent: why it was planned again; absent the first time): a journey of this plugin's was planned ([nav](nav.md#journeys)) | API 0.7 or earlier |
| `nav.journey_leg` | `id` (a whole number), `index` (a whole number: from 1); and by `kind`: `walk` { `to` (a `place`), `path` (a list, each a `place`: the points walked through) }; `door` { `object` (a whole number: the door), `to` (a `place`), `name` (text, or nil), `resist` (a whole number, or nil: its lock's, once appraised) }; `portal` { `name` (text), `from` (a `place`: where it stands), `source` (`hint`, `published` or `learned`: how it is known), `class` (a whole number, or absent: its class, when known), `to` (a `place`, or absent: where it sends, when known) }; `recall` { `name` (text), `recall` (text: `spell <id>`, `lifestone`, `marketplace`, `house`, `mansion` or `allegiance`), `to` (a `place`), `item` (a whole number, or absent: the item used for it, when one is) }; `hand_back` { `name` (text), `token` (text), `from` (a `place`), `to` (a `place`) }; `drop` { `from` (a `place`), `to` (a `place`), `height` (a number: metres) }: a leg of the journey began | API 0.7 or earlier |
| `nav.journey_learned` | `id` (a whole number); and by `kind`: `portal` { `name` (text), `to` (a `place`) }; `refusal` { `name` (text), `reason` (text) }; `recall` { `recall` (text), `to` (a `place`) }: what a use on the journey taught | API 0.7 or earlier |
| `peers.message` | `from` (text: the sending client's character), `channel` (text), `data` (any value): a message from this plugin in another client on the machine | API 0.7 or earlier |
| `plugin.loaded` | none: the plugin's entry file has run | API 0.7 or earlier |
| `context.begin` | `context` (`world`, `pregame` or `chargen`), `previous` (`world`, `pregame` or `chargen`, or nil: the context before; nil for a plugin just loaded): the plugin is now active | API 0.7 or earlier |
| `context.end` | `context` (`world`, `pregame` or `chargen`: the one it was active in), `next` (`world`, `pregame` or `chargen`): the plugin is no longer active, and has let go of the character | API 0.7 or earlier |
| `frame.facts` | `time` ({ `local` (a number: the host's frame clock in seconds), `server` (a number: the game's clock) }), `selection` (a whole number, nil or absent: the selected object's id), `player_place` ({ `cell` (a whole number), `x` (a number), `y` (a number), `z` (a number), `heading` (a number) }, nil or absent: as the client's own physics has it; nil with no body), `player_input` (true or false, or absent: the player moved the character themselves this frame), `pick` (a whole number, nil or absent: the object under the pointer), `drag` ({ `object` (a whole number) }, nil or absent: the game object the player carries on the pointer, on a host with `ui.drag`), `window` ({ `foreground` (true or false), `minimized` (true or false), `width` (a whole number), `height` (a whole number) }, or absent), `input` ({ `text` (true or false: the player is typing), `pointer` (true or false: the pointer is over the interface) }, or absent), `camera` ({ `view` (a list, each a number: 16 numbers), `projection` (a list, each a number: 16 numbers), `viewport` ({ `x` (a whole number), `y` (a whole number), `width` (a whole number), `height` (a whole number) }) }, nil or absent), `radar` ({ `x` (a whole number), `y` (a whole number), `width` (a whole number), `height` (a whole number) }, nil or absent: the game's radar on the screen, in pixels; nil while the interface shows none): what the frame's messages do not say, last each frame, for a plugin that keeps its own copy of the game; each but `time` only when the host fills it ([the frame facts](#the-frame-facts)), and `pick`, `window`, `input`, `camera` and `radar` only where the host draws a window | API 0.8 |

The shapes several events share. Every table may carry fields a later API version adds; a plugin keeps what it does not know.

| shape | its fields |
|---|---|
| `place` | `cell` (a whole number: the cell), `x` (a number: metres within the cell's landblock), `y` (a number), `z` (a number), `heading` (a number: degrees), `ns` (a number, or absent: north (positive) or south, on the map; outdoors only), `ew` (a number, or absent: east (positive) or west, on the map; outdoors only): a place in the world, as `world.object_moved` and the journeys give it |
| `coords` | `ns` (a number), `ew` (a number): a place on the map, to a thousandth |
| `door` | `object` (a whole number: the door), `name` (text, or nil), `why` (`locked`, `no_answer`, `no_lever` or `lever_failed`), `resist` (a whole number, or nil: its lock's, once appraised): a door that stopped a journey ([a shut door](nav.md#a-shut-door)) |
| `leg` | by `kind`: `walk` { `to` (a `place`), `path` (a list, each a `place`: the points walked through) }; `door` { `object` (a whole number: the door), `to` (a `place`) } (a door opened on the way); `portal` { `name` (text), `from` (a `place`: where it stands), `source` (`hint`, `published` or `learned`: how it is known), `class` (a whole number, or absent: its class, when known), `to` (a `place`, or absent: where it sends, when known) }; `recall` { `name` (text), `recall` (text: `spell <id>`, `lifestone`, `marketplace`, `house`, `mansion` or `allegiance`), `to` (a `place`), `item` (a whole number, or absent: the item used for it, when one is) }; `hand_back` { `name` (text), `token` (text), `from` (a `place`), `to` (a `place`) }; `drop` { `from` (a `place`), `to` (a `place`), `height` (a number: metres) } (a drop down from a height): one leg of a journey ([nav](nav.md#journeys)) |
| `shortcut` | `slot` (a whole number: 1 to 18, as `character.set_shortcut` numbers them), `kind` (`item` or `spell`: what it holds: an object, or a spell alone), `item` (a whole number, or nil: the object; nil for a spell), `spell` (a whole number, or nil: the spell a shortcut of a spell names; nil for an object), `name` (text, or nil: the object's name; nil while the client does not know it), `icon` (a whole number, or nil: the object's icon in the game's data): a slot of the game's shortcut bar that holds something, as `toolbar.get` gives it |

The events a plugin does not subscribe to, which reach it without: a Lua plugin hears them through the Lua interface (its timers, its commands, its reload), a compiled or socket plugin as events ([wasm.md](wasm.md), [remote.md](remote.md)).

| event | its data | added in |
|---|---|---|
| `command` | `name` (text: the verb), `args` (text: the rest of the line), `words` (a list, each text: the rest, in words): the player typed a command the plugin claimed, or pressed a hotkey that runs one; a Lua plugin's `commands.add` function | API 0.7 or earlier |
| `task.timer` | `id` (a whole number: the timer): a timer came due; a Lua plugin's `task.every` or `task.after` function | API 0.7 or earlier |
| `plugin.reload` | any value: the plugin was loaded again: its data is what `plugin.unload` answered | API 0.7 or earlier |
| `plugin.unload` | nil: the plugin is about to be unloaded: what it answers is handed to the next load | API 0.7 or earlier |

The message stream's events ([the message stream](messages.md)):

| event | its data | added in |
|---|---|---|
| `messages.raw.received` | bytes: a message the client received, as its bytes once reassembled, its type first and an ordered event's envelope kept | API 0.8 |
| `messages.raw.sent` | bytes: a message the client sent, as its bytes | API 0.8 |
| `messages.<name>` | `name` (text: its name, or `0x` and its type for one the table does not name), `opcode` (a whole number: its type), `dir` (`received` or `sent`), `recipient` (a whole number, or nil: the object a wrapped game event was addressed to), `codec` (text, or nil: the decoder that read it, or nil), `fields` (any value: the decoded message, its field names the decoder's own, versioned by `messages.version`; nil with no decoder): a message, decoded: `messages.<name>` by its name or its type in hexadecimal, `messages.any` for every one | API 0.7 or earlier |

An Auberean host's events are in [auberean.md](auberean.md).

<!-- end of the generated tables -->

A host that sees no plugin listening for an event does not compare what the event needs, so
subscribing late does not report what happened before.

`on(name, fn)` refuses an event this version of the API does not name, raising
`there is no event "<name>" in this version of the API`; a message of the stream is named as
[the message stream](messages.md) says, and a name its table does not have is refused too.

`chat.line`'s `kind` is one of `default`, `all_channels`, `speech`, `tell`, `tell_sent`, `system`,
`combat`, `magic`, `channel`, `channel_sent`, `social`, `social_sent`, `emote`, `advancement`,
`abuse`, `help`, `appraisal`, `spellcasting`, `allegiance`, `fellowship`, `world_broadcast`,
`combat_enemy`, `combat_self`, `recall`, `craft`, `salvaging`, `error` (types 0 to 26, in that
order), or the line's type number when it has none of these names. Lines of kind `tell` and
`tell_sent` reach every plugin
listening, as any other line does.

## The frame facts

`frame.facts`, the last event of each frame, says what the frame's messages don't. A key is
present only when the host fills it; `time` always is.

| fact | value |
|---|---|
| `time` | `local`: the host's frame clock, seconds since it started; `server`: the game's clock, once synchronized |
| `selection` | the selected object's id, or nil |
| `player_place` | the player's place as the client's own physics has it, ahead of the server's last word: `cell`, `x`, `y`, `z` (meters in the cell's landblock), `heading` (degrees) |
| `player_input` | whether the player moved the character themselves this frame (their own movement takes precedence over a plugin's) |
| `pick` | the object under the pointer, or nil |
| `window` | `foreground`, `minimized`, `width`, `height` (the client area, in pixels) |
| `input` | `text`: a text field (the chat line) has the keyboard; `pointer`: the game's own interface has the pointer |
| `drag` | on a host with `ui.drag`: `object`, the game object the player carries on the pointer, or nil ([immediate.md](immediate.md#drags)) |
| `camera` | `view` and `projection`, 16 numbers each, row by row, for column vectors: `view` takes a point in the frame of `player_place`'s landblock to the camera's (X right, Y up, Z forward), `projection` the camera's to clip space (X and Y from -1 to 1 across the viewport, Y up; depth 0 at the near plane, 1 at the far one); `viewport`: `x`, `y`, `width`, `height` in pixels, so a point lands at `x + (1 + X) × width / 2`, `y + (1 − Y) × height / 2` |
| `radar` | where the game's radar is on the screen: `x`, `y`, `width`, `height` in pixels; nil while the interface shows none |

## Clicks on the map

A host that offers `map.clicks` tells each plugin active here that listens for `map.clicked`, at
the next frame, when the player presses the game's world map: the place under the pointer, in the
map coordinates markers and movements take, with the button and the modifiers held.
`markers.arrow:set{ position = e.position }` points at the spot clicked, and a map marker at
`e.position` is drawn on the pixel pressed. On a host without `map.clicks`,
`on("map.clicked", …)` is an error: a plugin that can do without it asks `host.has("map.clicks")`
first.

- The press is told as well as, never instead of, what the map itself does with it.
- It is no gesture: the map is the game's surface, not the plugin's own, so it gives no
  activation ([permissions](permissions.md#gestures-and-automation)) and needs no permission.
  Every plugin listening hears it, as each hears the selection change.
- A press where the map shows no place in the world (its frame, its margin past the world's
  edge) is told to no one, nor is one on anything standing over the map.

## Picks in the world

A host that offers `world.picks` gives the player a key of its own for it (in Dereth, *Pick for
Plugins*, with no key until the player binds one). Pressed over the game's view,
it tells each plugin active here that listens for `world.picked`, at the next frame, the object
under the pointer. Nothing else happens: the selection stays as it was, and nothing is used. A
press over nothing, or over a window, is told to no one. On a host without `world.picks`,
`on("world.picked", …)` is an error: a plugin that can do without it asks
`host.has("world.picks")` first, and tells its player to bind the key.

- It is no gesture: the key is the host's, not the plugin's own surface, so it gives no
  activation ([permissions](permissions.md#gestures-and-automation)) and needs no permission.

A host offers `map.clicks` for the world map of each interface it has
([ui.md](ui.md#marks-in-the-world-on-the-radar-and-the-map)). A host with no map offers no
`map.clicks`; a test case presses the map with a step's `map_click`.

## Where a plugin runs

A plugin is active only in the parts of the session its manifest names in `contexts`
([manifest](manifest.md)): `world` (a character is in the world, portal space included; the default),
`pregame` (the login and character screens, entering the world, after a disconnection) and
`chargen` (the character creation screens). The session is in exactly one context at a time.

- A plugin becomes active at the first frame of one of its contexts (or the first frame after
  it loads in one) and hears `context.begin`; it stops being active at the first frame of a
  context it does not name and hears `context.end`.
- While it is not active it hears only the **lifecycle events** (`plugin.loaded`,
  `context.begin`, `context.end`, `session.pregame`, `session.login`, `session.login_failed`,
  `session.logout`, `session.disconnect`, `session.world_policy`) and the settling of its own
  actions (`action.completed`, `action.failed`). It hears no other event, its timers wait (a
  repeating timer fires once when it is active again, then keeps its period), its commands are
  answered by the host with a line saying it is not active here, and its windows, HUDs and
  markers are hidden; they come back as they were when it is active again.
- When it stops being active the host lets go of the character for it, as for a suspended
  plugin: its queued and running actions fail `stopped` (an attack of its is canceled), and
  its movement and the run lock it set end. Its HTTPS requests and pre-game requests go on.
- `session.info().context` is the context the session is in.

Where a value depends on the game's data files (a vital's maximum, for example), a host without
them reports the event only when it can compute it.
