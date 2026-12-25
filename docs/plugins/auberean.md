# Auberean plugins

**Provenance: design.** The plugin interface is this project's own addition, not the original game's; every statement here is what an Auberean host must do.

Auberean, the Asheron's Call 2 client, loads plugins written against the same interface as
Dereth's: the same packages and manifests ([manifest.md](manifest.md)), the same sandbox, budgets
and faults ([guide/lifecycle-and-sandbox.md](guide/lifecycle-and-sandbox.md)), the same events,
tasks, commands, stores, declared windows and services. What a plugin hears of the game and asks of
it is Auberean's own, and is described here. It covers what the game tells (its events, and what the
player's scripts tell the game's panels), what a plugin reads of it (the player, the objects around,
the selection, the inventory, the effects, the skills, the questions, where the player stands, the
fellowship, allegiance and friends, the journal, the map's markers, the pets, the shortcut bar,
crafting), and what a player asks of it through the chat, the selection, combat, the controls, the
camera, offers and trades, the fellowship, allegiance and friends, the pets, the shortcut bar and
crafting.

## A plugin for Auberean

A manifest names the game:

```toml
id = "example.effects"
name = "Effects"
version = "1.0.0"
api = "0.7"
game = "auberean"
contexts = ["pregame", "world"]
```

An Auberean host refuses a plugin for Dereth (a manifest naming no game is Dereth's), and Dereth's
hosts refuse one for Auberean, telling the player why: "it is a plugin for Dereth, not Auberean".

A plugin is active in `world` (a character is in the world) or `pregame` (the character list and
entering the world), as its `contexts` say; `world` when it names none. Auberean has no separate
`chargen` part: making a character happens at the character list, which is `pregame`.

**Ids are text.** An object of the game is named by its id as text, `0x` and sixteen lower-case hex
digits (`"0x2130000000000001"`): the game's ids are 64 bits wide, more than a Lua number holds
exactly. Every event gives ids this way, and every function that takes one accepts it (with or
without the `0x`).

## What every game shares

These work as in Dereth ([api.md](api.md)): `on` and `off`; `print` and `chat.print`; `chat.say`
and `chat.command` (said or carried out as the player's typed line); `commands.add` and
`commands.remove`; `task.every`, `task.after`, `task.spawn`, `task.sleep`, `task.cancel` and
`task.budget_left`; promises, `await` and `pawait`; `store.global`, `store.world` and
`store.character`; `files.package` and the data folder; `ui.window`, `ui.hud`, a window's handles, `ui.toast` and `ui.status`;
`services`; `permissions`; `host`; `os`; `require`; `session.info`, `session.select_character` and
`session.logout` (without a notice).

Not yet in Auberean's hosts, each failing with a message saying so: `chat.hide`, `peers.send`,
`net.fetch`, `files.import` and `session.quit`. No Auberean world publishes a plugin policy, so
`policy.info()` says none is published and every action is allowed.

A window or HUD a plugin declares opens when the player opens it, or when the plugin shows it while
answering the player (one of its commands typed, a press on one of its windows).

## Events

Each frame a plugin hears, in this order: its contexts ending and beginning; then the game's events,
in the order the client told them; then the actions that ended, the player's commands and presses
on its windows, the service calls, and the timers that came due.

The plugin API's schema declares each event's data, and these tables are generated from it, as
are the WIT records and the Luau types of Auberean's interface. An object is named by its id as
text. A name the game gives only as a string reference comes as `<field>_ref` in place of
`<field>` (a `text_ref`), as the reads give it (below).

<!-- generated from the plugin API's schema: do not edit -->

The events every game shares that an Auberean host delivers:

| event | the table's fields | added in |
|---|---|---|
| `session.pregame` | `characters` (a list, each { `id` (text), `name` (text) }: the account's characters), `world` (text, or nil), `account` (text, or nil): the account's characters are listed | API 0.7 or earlier |
| `session.login` | `id` (text, or nil: the character, when the host knows which), `character` (text, or nil: its name, when the host knows it): entering the world | API 0.7 or earlier |
| `session.login_failed` | `code` (a whole number: the server's reason), `reason` (`character_in_world`, `booted` or `refused`) | API 0.7 or earlier |
| `session.enter_world` | `id` (text, or nil: the character): the character is in the world | API 0.7 or earlier |
| `session.logout` | none: back at the character list from the world | API 0.7 or earlier |
| `session.disconnect` | none: the connection ended | API 0.7 or earlier |
| `chat.line` | `text` (text: the line as the chat window shows it, without the line break that ends it), `kind` (a whole number: the kind of text; each chat window shows some kinds), `about` (text, or nil: the object it is about) | API 0.7 or earlier |
| `ui.clicked` | `window` (text), `id` (text) | API 0.7 or earlier |
| `ui.opened` | `window` (text): the player opened it from the plugin bar | API 0.7 or earlier |
| `ui.closed` | `window` (text): the player closed it, from its close box or the plugin bar | API 0.7 or earlier |
| `action.completed` | `id` (a whole number), `action` (text: its name, `items.move`), `value` (any value: an appraisal's table, say; nil for most) | API 0.7 or earlier |
| `action.failed` | `id` (a whole number), `action` (text), `reason` (text: see [actions](actions.md#how-an-action-ends)) | API 0.7 or earlier |
| `service.call` | `id` (a whole number), `from` (text: the calling plugin), `service` (text), `args` (any value), `gesture` (true or false: whether the call followed the player's gesture): a call to a service this plugin offers ([services.md](services.md)); the Lua interface answers it with the offered function | API 0.7 or earlier |
| `plugin.loaded` | none: the plugin's entry file has run | API 0.7 or earlier |
| `context.begin` | `context` (`world`, `pregame` or `chargen`), `previous` (`world`, `pregame` or `chargen`, or nil: the context before; nil for a plugin just loaded): the plugin is now active | API 0.7 or earlier |
| `context.end` | `context` (`world`, `pregame` or `chargen`: the one it was active in), `next` (`world`, `pregame` or `chargen`): the plugin is no longer active, and has let go of the character | API 0.7 or earlier |

Auberean's own:

| event | the table's fields | added in |
|---|---|---|
| `chat.said` | `speaker` (text, or nil: nil when the server named no one), `text` (text): someone nearby said something | API 0.7 or earlier |
| `chat.told` | `teller` (text), `name` (text), `text` (text): a tell to the player | API 0.7 or earlier |
| `social.recruitment_offered` | `leader` (text), `leader_name` (text), `fellowship` (text): a place in a fellowship is offered | API 0.7 or earlier |
| `social.oath_offered` | `vassal` (text), `name` (text): another player offers their oath | API 0.7 or earlier |
| `trade.registered` | `asker` (text), `asked` (text), `partner` (text: the other side's name): a trade was set up | API 0.7 or earlier |
| `trade.opened` | none: the trade window opened on both sides | API 0.7 or earlier |
| `trade.accepted` | `by` (text): one side accepted the trade as it stands | API 0.7 or earlier |
| `effects.added` | `effect` (a whole number: by its number): an effect was put on the player | API 0.7 or earlier |
| `effects.removed` | `effect` (a whole number): an effect was taken off the player | API 0.7 or earlier |
| `craft.done` | `recipe` (a whole number), `error` (a whole number: 0: it went), `shown` (true or false): the server answered a making | API 0.7 or earlier |

### What the panels hear

What the player's scripts tell the game's panels reaches a plugin as one event for each part of the game, after the frame's other events and in the order told. Each event's table has `about` and `what`, a word saying what it says, and that word's fields. A notice the client does not read is not told.

| event | the table's fields | added in |
|---|---|---|
| `notice.player` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `vital` { `vital` (`health`, `vigor`, `experience`, `focus`, `health_taken` or `vigor_taken` or a whole number: which, or its number when it has no word), `current` (a whole number), `max` (a whole number) }; `hero` { `hero` (true or false), `focus` (a whole number), `max_focus` (a whole number) }; `vitae` { `kept` (a number), `regained` (a number), `experience` (a number) }; `conflict` { `conflict` (`peace`, `controlled`, `kingdom_against_kingdom`, `free_for_all` or `kingdom_against_kingdom_anywhere`, or nil: as `game.social` names it; nil for one it has no word for) }; `death` { `dead` (true or false) }; `mounted` { `mounted` (true or false) }; `effects_changed`; `pulse_missed` { `effect` (a whole number) }; `options_read` { `options` (a whole number, or nil: the yes-or-no options' bits, when known) }; `options_changed` { `options` (a whole number, or nil: the yes-or-no options' bits, when known) } | API 0.7 or earlier |
| `notice.selection` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `changed` { `selected` (text, or nil: nil for nothing) }; `selectable` { `selectable` (true or false) }; `vitals` { `kind` (a whole number, or absent), `health` (a whole number, or absent), `max_health` (a whole number, or absent), `health_taken` (a whole number, or absent), `vigor` (a whole number, or absent), `max_vigor` (a whole number, or absent), `vigor_taken` (a whole number, or absent) } (none of the fields when the selection has no vitals); `targeting` { `waiting` (true or false: an item waits for its target) } | API 0.7 or earlier |
| `notice.examination` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `profile` { `request` (a `examination_request`, or absent), `tabs` (a whole number, or absent), `lines` (a list, each a `examination_line`, or absent) } (none of the fields when there is no profile); `request_changed` { `request` (a `examination_request`, or nil) }; `open` | API 0.7 or earlier |
| `notice.chat` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `start_tell` { `to` (text, or absent), `to_ref` (a `text_ref`, or absent) }; `settings_read` | API 0.7 or earlier |
| `notice.dialog` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `message` { `text` (text, or absent), `text_ref` (a `text_ref`, or absent), `at_once` (true or false) }; `resurrection_offered` { `by` (text, or absent), `by_ref` (a `text_ref`, or absent) }; `effect_question` { `target` (text, or nil), `source` (text, or nil), `effect` (a whole number), `question` (text, or absent), `question_ref` (a `text_ref`, or absent) } | API 0.7 or earlier |
| `notice.world` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `look_changed`; `item_changed`; `damage` { `text` (text, or absent), `color` (a list, each a number, or absent: red, green, blue and alpha), `seconds` (a number, or absent), `scale` (a number, or absent) } (none of the fields when there is no text) | API 0.7 or earlier |
| `notice.combat` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `attacking` { `attacking` (true or false) }; `special_asked` { `skill` (a whole number), `special` (a whole number) }; `special_started` { `special` (a whole number) }; `special_ended` { `special` (a whole number) }; `special_toggled` { `skill` (a whole number), `on` (true or false) } | API 0.7 or earlier |
| `notice.skills` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `changed` { `skill` (a whole number) }; `points` { `experience` (a whole number), `credits` (a whole number), `hero_credits` (a whole number), `whole` (true or false) }; `reset_times` | API 0.7 or earlier |
| `notice.shortcuts` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `reloaded`; `recipe_gone` { `recipe` (a whole number) } | API 0.7 or earlier |
| `notice.inventory` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `worn` { `change` (`all`, `added`, `removed`, `failed` or `under_way` or a whole number), `item` (text, or nil), `location` (a whole number) }; `contents` { `container` (text, or nil), `change` (`all`, `added`, `removed`, `failed` or `under_way` or a whole number), `item` (text, or nil), `slot` (a whole number) }; `container_state` { `container` (text, or nil), `open` (true or false), `state` (a whole number) }; `pack_changed`; `money` { `amount` (a whole number) } | API 0.7 or earlier |
| `notice.fellowship` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `changed` { `fellowship` (a `fellowship`, or nil: nil while in none) }; `cleared`; `fellow` { `fellow` (text), `record` (a `fellow`, or nil) }; `fellow_gone` { `fellow` (text) }; `level` { `fellow` (text), `level` (a whole number) }; `health` { `fellow` (text), `health` (a whole number), `taken` (a whole number: what players took) }; `max_health` { `fellow` (text), `max` (a whole number) }; `vigor` { `fellow` (text), `vigor` (a whole number), `taken` (a whole number: what players took) }; `max_vigor` { `fellow` (text), `max` (a whole number) }; `leader` { `leader` (text, or nil) }; `cell` { `fellow` (text), `cell` (a whole number) }; `offered` { `leader` (text), `leader_name` (text, or absent), `leader_name_ref` (a `text_ref`, or absent), `fellowship` (text, or absent), `fellowship_ref` (a `text_ref`, or absent) }; `offer_expired` { `leader` (text) } | API 0.7 or earlier |
| `notice.allegiance` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `changed` { `allegiance` (a `allegiance`, or nil: nil for none) }; `oath_offered` { `vassal` (text), `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `oath_answered` { `patron` (text), `answer` (a whole number) } | API 0.7 or earlier |
| `notice.friends` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `list` { `friends` (a list, each a `friend`) }; `added` { `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `removed` { `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `state` { `friend` (a `friend`, or nil) }; `own_state` { `mode` (a whole number) } | API 0.7 or earlier |
| `notice.trade` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `registered` { `asker` (text), `asked` (text), `partner` (text, or absent), `partner_ref` (a `text_ref`, or absent) }; `opened`; `closed` { `by` (text, or nil), `reason` (a whole number) }; `accepted` { `by` (text, or nil) }; `declined` { `by` (text, or nil) }; `emptied`; `acceptance_cleared`; `offered` { `by` (text, or nil), `item` (text, or nil), `quantity` (a whole number) }; `withdrawn` { `by` (text, or nil), `item` (text, or nil) } | API 0.7 or earlier |
| `notice.pet` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `added` { `pet` (text), `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `icon` (a whole number), `mode` (`aggressive`, `opportunistic`, `courageous`, `protective`, `assisting`, `defensive`, `supporting`, `cooperative` or `idle`, or nil: nil for one it has no word for) }; `removed` { `pet` (text) }; `named` { `pet` (text), `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `mode` { `pet` (text), `mode` (`aggressive`, `opportunistic`, `courageous`, `protective`, `assisting`, `defensive`, `supporting`, `cooperative` or `idle`, or nil: nil for one it has no word for) }; `attacked` { `pet` (text) } | API 0.7 or earlier |
| `notice.map` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `marker_added` { `kind` (a whole number), `object` (text, or nil), `cell` (a whole number), `picture` (a whole number), `label` (text, or absent), `label_ref` (a `text_ref`, or absent) }; `marker_removed` { `kind` (a whole number), `object` (text, or nil) }; `markers_cleared` { `kind` (a whole number) } | API 0.7 or earlier |
| `notice.store` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `catalog` { `header` (text, or absent), `header_ref` (a `text_ref`, or absent), `shops` (a list, each a `store`) }; `catalog_left`; `shown` { `store` (a `store`, or nil) }; `changed` { `store` (a `store`, or nil) }; `stock` { `item` (text, or nil), `stock` (a whole number) }; `left`; `purchase` { `product` (text, or absent), `product_ref` (a `text_ref`, or absent), `quantity` (a whole number), `cost` (text, or absent), `cost_ref` (a `text_ref`, or absent), `cost_quantity` (a whole number) }; `consignments` { `store` (a `store`, or nil) }; `consignments_changed` { `store` (a `store`, or nil) }; `consignments_left`; `sale_waiting` { `waiting` (true or false) } | API 0.7 or earlier |
| `notice.craft` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `panel_changed`; `ingredient_added` { `recipe` (a whole number), `slot` (a whole number), `item` (text, or nil), `amount` (a whole number), `error` (a whole number) }; `made` { `recipe` (a whole number), `error` (a whole number) }; `open` { `recipe` (a whole number) }; `skill_changed` { `skill` (a whole number) } | API 0.7 or earlier |
| `notice.quest` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `journal` { `change` (a whole number), `quest` (a `quest`, or nil), `all` (a list, each a `quest`, or nil: every quest, when the whole list was read again) }; `acts` { `change` (a whole number), `act` (a whole number) }; `scenes` { `scenes` (a list, each a `scene`, or nil) } | API 0.7 or earlier |
| `notice.book` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `open` { `controls` (true or false), `look` (a whole number), `title` (text, or absent), `title_ref` (a `text_ref`, or absent), `text` (text, or absent), `text_ref` (a `text_ref`, or absent), `picture` (a whole number) } | API 0.7 or earlier |
| `notice.interface` | `about` (text, or nil: the object the notice is about; nil when it is for every panel); and by `what`: `through_portal` { `inside` (true or false) }; `portal_scene` { `playing` (true or false), `scenes` (a list, each a `scene`, or nil) }; `save_layout` { `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `load_layout` { `name` (text, or absent), `name_ref` (a `text_ref`, or absent) }; `chat_service_lost`; `chat_service_ticket` { `taken` (true or false) } | API 0.7 or earlier |

The shapes several events share. Every table may carry fields a later API version adds; a plugin keeps what it does not know.

| shape | its fields |
|---|---|
| `text_ref` | `string` (a whole number), `table` (a whole number): a name the game gives only as a reference to its string tables, in place of the text |
| `fellow` | `id` (text), `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `level` (a whole number), `health` (a whole number), `max_health` (a whole number), `vigor` (a whole number), `max_vigor` (a whole number), `health_taken` (a whole number: what players took of the health), `vigor_taken` (a whole number: what players took of the vigor), `cell` (a whole number: where the fellow is): a fellow of the player's fellowship, as `game.social` gives one |
| `fellowship` | `name` (text), `leader` (text, or nil), `share_experience` (true or false), `looting` (a whole number), `fellows` (a list, each a `fellow`: in the order they joined): the player's fellowship, as `game.social` gives it |
| `member` | `id` (text, or nil: nil for none), `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `title` (text, or absent), `title_ref` (a `text_ref`, or absent), `online` (true or false), `level` (a whole number), `rank` (a whole number), `officer` (true or false), `faction` (a whole number), `species` (a whole number), `gender` (a whole number), `experience_passed` (a whole number): a member of an allegiance |
| `allegiance` | `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `message` (text, or absent: of the day), `message_ref` (a `text_ref`, or absent), `faction` (a whole number), `total` (a whole number: how many it has), `officers` (a list, each text), `monarch` (a `member`), `patron` (a `member`), `member` (a `member`: the player), `vassals` (a list, each a `member`): the player's allegiance, as `game.social` gives it |
| `friend` | `name` (text), `location` (text), `mode` (a whole number: 0 offline, 1 available, 2 away, 4 busy): a friend of the player's |
| `examination_request` | `kind` (a whole number), `object` (text, or nil), `tabs` (a whole number), `data_enum` (a whole number), `data_id` (a whole number): what an examination asks about |
| `examination_line` | `kind` (a whole number), `tabs` (a whole number), `appearance` (a whole number), `value` (a whole number), `time` (a number), `text` (text, or absent), `text_ref` (a `text_ref`, or absent), `icon` (a list, each { `picture` (a whole number), `color` (a whole number) }: its layers), `effect` (a list, each a `effect_line`: an effect's own lines): a line of an examination |
| `effect_line` | `kind` (a whole number), `tabs` (a whole number), `appearance` (a whole number), `value` (a whole number), `time` (a number), `text` (text, or absent), `text_ref` (a `text_ref`, or absent), `icon` (a list, each { `picture` (a whole number), `color` (a whole number) }: its layers), `effect` (a list, each any value: lines of its own, as these are): an effect's own line, within a line of an examination |
| `sale` | `item` (text, or nil), `item_data` (a whole number), `icon` (a whole number), `description` (text, or absent), `description_ref` (a `text_ref`, or absent), `cost_description` (text, or absent), `cost_description_ref` (a `text_ref`, or absent), `cost_icon` (a whole number), `cost_quantity` (a number), `stock` (a whole number), `ordinal` (a whole number), `state` (a whole number): one thing a store sells |
| `store` | `id` (a whole number), `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `description` (text, or absent), `description_ref` (a `text_ref`, or absent), `sorter` (text, or absent), `sorter_ref` (a `text_ref`, or absent), `portrait` (a whole number), `position` (a whole number), `size` (a whole number), `sales` (a list, each a `sale`): a store |
| `quest` | `id` (a whole number), `name` (text, or absent), `name_ref` (a `text_ref`, or absent), `description` (text, or absent), `description_ref` (a `text_ref`, or absent), `journal` (text, or absent), `journal_ref` (a `text_ref`, or absent), `status` (a whole number), `challenge` (a whole number: -999: any level), `given` (a number: when, in game seconds), `maxed_out` (true or false), `seconds_remaining` (a whole number), `cancellable` (true or false): a quest of the player's, as `game.journal` gives one |
| `scene` | `id` (a whole number), `playable` (true or false), `keyframes` (a list, each { `picture` (a whole number, or nil), `music` (a whole number, or nil), `voice` (a whole number, or nil), `subtitle` (text, or absent), `subtitle_ref` (a `text_ref`, or absent), `seconds` (a number, or nil) }): a scene the game plays |

The events a plugin does not subscribe to (its commands, its timers, its reload) are as in Dereth ([events.md](events.md)). Auberean has no message stream.

<!-- end of the generated tables -->

## Reading the game

Each of these answers from the game's view as it is now: the one the game's interfaces read, as
the host last brought it up to date (once a frame). A host with no view fails them, saying so.

| function | what it answers |
|---|---|
| `game.player()` | `id`, `name`, `world`, `race`, `health`, `vigor`, `max_health`, `max_vigor`, `place` (`cell`, `x`, `y`, `z`, `heading`), whether it is `moving` and whether it is `mounted`; nil before the player's object is here |
| `game.objects()` | the objects around the player, each as `game.object` gives it |
| `game.object(id)` | `id`, `name`, `kind`, `data_id`, `place` (nil when it has none), the `parent` it hangs from, its `owner` and `container`, and whether it is `selectable`, `dead`, a `fellow` and `attackable`; nil when it is not around |
| `game.selection()` | `current` and `last` (nil for nothing), and `auto_target` |
| `game.inventory()` | `money`, and `items`, each with its `id`, `name`, `quantity`, whether it is `worn` and `stackable` |
| `game.effects()` | the effects on the player: each one's `id`, `name` and `remaining` seconds (nil when it does not run out) |
| `game.skills()` | the player's skills: each one's `id`, whether it is `trained`, its `level` and `base_level` |
| `game.clock()` | `world_time` and `game_time`, seconds |
| `game.questions()` | the game's questions open, in the order asked: each one's `id`, `kind` (`died`, `resurrection`, `effect`, `message`, `fellowship`, `oath` or `trade`), `text`, whether it has `one_answer` and goes in front (`at_once`), and who it names (`by`, `leader` and `leader_name` with the `fellowship`, `vassal` or `partner` with their `name`) |
| `game.place()` | where the player stands, as the radar's place line gives it: whether it is `inside`, its map `coordinates` outdoors (`east`, `north`; nil inside), whether it is in `portal_space`, and how far the radar reaches there (`radar_range`, meters); nil before the player is in the world |
| `game.social()` | `fellowship` (nil while in none: its `name`, `leader`, whether it shares experience, `share_experience`, its `looting`, and its `fellows` in the order they joined, each `id`, `name`, `level`, `health`, `max_health`, `vigor`, `max_vigor`, what players took of each, `health_taken` and `vigor_taken`, and `cell`); `allegiance` (nil until told: its `name`, `message`, `faction`, `total`, `officers`, and `monarch`, `patron`, the player as `member` and `vassals`, each `id`, `name`, `title`, `online`, `level`, `rank`, `officer`, `faction`, `species`, `gender`, `experience_passed`); `friends` (each `name`, `location` and `mode`: 0 offline, 1 available, 2 away, 4 busy); the player's own chat `state`; its `kingdom` (`shadow`, `order`, `dominion` or `neutral`; nil for none); the `conflict` the place allows (`peace`, `controlled`, `kingdom_against_kingdom`, `free_for_all` or `kingdom_against_kingdom_anywhere`) |
| `game.journal()` | the player's quests, newest given first: each one's `id`, `name`, `description`, `journal`, `status`, `challenge` (-999: any level), when it was `given` (game seconds), whether it is `maxed_out`, its `seconds_remaining` and whether it is `cancellable`; nil before the player is here |
| `game.markers()` | the markers on the map: each one's `kind`, the `object` it stands for (nil for none), the `cell` it marks, its `picture` and its `label` |
| `game.pets()` | the player's pets in the order they came: each one's `id`, `name` (as the game shows it, without its owner's part), `icon` and `mode` (`aggressive`, `opportunistic`, `courageous`, `protective`, `assisting`, `defensive`, `supporting`, `cooperative` or `idle`) |
| `game.toolbar()` | the shortcut bar: the `set` of ten shown (from 1), whether it is `locked`, shows its `numbers`, its `rows`, and the `slots` that hold something, each with its `slot` number (0 to 99), its `kind` (`skill`, `item`, `text`, `emote` or `recipe`), what the kind names (`skill`, `item`, `text`, `emote` or `recipe`), its `tooltip` and its `icon`; nil until the game answers for it |
| `game.craft()` | the crafting page: the player's craft `experience`; the craft `skills`, each `id`, `name`, `level`, whether it is `trained`, whether it `can_raise`, and its `recipes` (each `id`, `name`, `category`, whether it is `shown`, and the game time it may be made again, `use_again`); the recipes' `categories` (each `id` and `name`); the recipe the making window has `opened` (its `recipe`, `name`, `spinner`, `min_spinner`, `max_spinner`, `charges`, `difficulty`, `cost`, its `ingredients`, each `slot` and `description`, and the `items` that may go in), nil when none is; nil until the game answers for it |

A name the game gives only as a string of its string tables, before those have arrived, is left out
and named instead as `name_ref` (`{ string, table }`).

## Asking the game

Each of these is carried out as the frame ends, as the game's own interface would for the same
gesture; it answers nothing, and what follows arrives as events.

| function | what it asks |
|---|---|
| `act.select(id)` | select an object (nil: nothing), as a click on it in the world does |
| `act.select_next(kind, previous)` | select the next object of a kind around the player (`previous`: the one before), as the selection keys do; the kinds are `creature`, `item`, `player`, `foe`, `fellow` and `pet` |
| `act.select_nearest(kind)` | select the nearest object of a kind around the player |
| `act.select_self()` | select the player (when it is selected already, the selection before) |
| `act.select_last()` | select the selection before this one |
| `act.select_last_attacker()` | select the last to attack the player |
| `act.look_at(id)` | turn the player's head toward an object (nil: straight ahead) |
| `act.use_selected()` | use what is selected, as a double click or the use key does |
| `act.use_slot(n)` | use what shortcut slot `n` holds |
| `act.attack(start)` | start attacking what is selected (`false`: stop) |
| `act.cease_attack(id)` | stop attacking an object |
| `act.show_names(on)` | show or hide the names over heads |
| `act.control(id, extent)` | press a control of the game's action map (by its id) as a key bound to it would; `false` or `0` lets it go, a number is the press's extent |
| `act.answer(id, yes)` | answer one of the game's open questions (`false`: no), as its box in the game's interface would; one with one answer takes either |
| `act.release_controls(typing)` | let go of every control in force (with `typing`, the modifier and interface controls stay) |
| `act.camera(settings)` | choose the orbit camera, with its `movement` (`camera`: the controls run where the camera looks; `character`: the game's own steering), `reverse_x`, `reverse_y`, `mouse_turn` and `key_turn` (each left out as the default, the rates held to their ranges); nil: the game's own camera |
| `chat.window(n, settings)` | set chat window `n`'s `opacity` (0 to 1), `filter` (the kinds of text it shows, a mask) or `devote` (the kind it is given over to) |
| `chat.kind(kind, settings)` | set a kind of text's `size`, `color` or `popup` (whether it pops the chat up) |
| `chat.keep()` | send the chat windows' settings to the server to keep |
| `social.answer_fellowship(accept)` | take the place offered in a fellowship (`false`: turn it down) |
| `social.answer_oath(accept)` | take the oath offered (`false`: refuse it) |
| `trade.ask(what, partner)` | `"open"` (with the partner who asked), `"accept"`, `"decline"` or `"close"` |
| `social.create_fellowship(name, share_experience, looting)` | make a fellowship (sharing experience unless `false`; `looting` as the game numbers it, 0 when left out) |
| `social.disband_fellowship()` | break the player's fellowship up |
| `social.leave_fellowship()` | leave it |
| `social.recruit(id)` | ask a player into the fellowship |
| `social.dismiss(id)` | send a fellow out of it |
| `social.ask_allegiance(id)` | ask for the allegiance's profile about a member (nil: no longer); it comes as `notice.allegiance` and in `game.social` |
| `social.swear()` | swear an oath to the one selected |
| `social.break_with(id)` | break with a patron or a vassal |
| `social.add_friend(name)` | add a name to the friends |
| `social.remove_friend(name)` | take a name off them |
| `social.ask_friends()` | ask the chat service for the friends again |
| `social.set_state(state, location)` | set the player's own state on the chat service (`"available"`, `"away"` or `"busy"`) and where it is |
| `pets.attack(id)` | send the player's pets to attack an object |
| `pets.come_back()` | call them back |
| `pets.buff()` | have them strengthen the player |
| `pets.heal()` | have them heal the player |
| `pets.mode(id, mode)` | set a pet's mode, by its word (as `game.pets` gives it) or its number |
| `pets.rename(id, name)` | give a pet a name |
| `toolbar.show_set(n)` | show set `n` of ten slots (1 to 10) |
| `toolbar.put(slot, shortcut)` | put a shortcut in a slot (0 to 99), as `game.toolbar` gives one: `{ kind = "skill", skill = n }`, `{ kind = "item", item = id }`, `{ kind = "text", text = "…" }`, `{ kind = "emote", emote = n }` or `{ kind = "recipe", recipe = n }`; nil empties it |
| `craft.open(recipe)` | open a recipe in the making window |
| `craft.read(recipe, spinner)` | read a recipe at a spinner value, as the making window does (recipe 0: the window is closed); `game.craft().opened` says what it read |
| `craft.raise(skill)` | raise a craft skill |
| `craft.add(recipe, slot, item, spinner)` | put an item in a recipe's ingredient slot |
| `craft.make(recipe, spinner, ingredients)` | make a recipe from the items in its slots, a list of `{ slot, item }`; `craft.done` answers |

A control pressed is held, latched or single as the action map says. The player's body moves from
the controls in a client with a window, and in the headless client when it walks in the world
(`--walk`).

A camera a plugin chooses stands until the game's interface asks for another (a switch of interface
puts the interface's own back). In the headless client it turns the walk's camera, and the movement
controls move the body under it as in a client with a window.

`session.select_character(id)` enters the world with one of the listed characters; its promise
completes once the character is in the world, and fails with the reason when the server refuses the
entry. `session.logout()` completes back at the character list.

## Compiled plugins

A compiled plugin ([wasm.md](wasm.md)) for Auberean imports the operations every game shares, from the
WIT package `auberean:plugin`. Auberean's own operations above are Lua's for
now.

## Hosts

The desktop client runs plugins from the `plugins` folder beside its preferences: each package
there, a folder or a zip, is loaded as the client starts, and their stores are kept in
`plugin-data` beside it. A line the player types that a plugin claims (or `/plugin`) is the
plugin's, never said. The Horizon interface draws the plugins' windows and HUDs: a window opens
when its plugin shows it or when the player presses its button on the plugin bar (at the top
left), and closes from its close box (the plugin hears `ui.closed`); a press on a button or a
toggle is `ui.clicked`.

The headless client runs plugins: `--plugins <folder>` loads a package, or every package in a
folder; while it runs, it reads lines from its input: `plugin load <folder>`, `plugin unload <id>`,
`plugin reload <id>`, `plugin list`, `plugin console <id>`, `ui click <plugin> <window> <node>`,
`ui open <plugin> <window>`, and a line starting `/`, typed as the player would. The sample in
`auberean/plugins/effects` shows the shape of a plugin.

## What comes next

- More of the game to read: shops, the story's acts, the options.
- The plugin bar and windows drawn by the game's own interface (Horizon draws them).
- Auberean's operations for compiled plugins.
- Installing Auberean plugins from a plugin source (a list names each entry's game:
  [sources.md](sources.md)).
