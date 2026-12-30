# The Lua interface

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

Every name below is a global of the plugin's VM. The tables are read-only. A function given the
wrong arguments, or one whose permission the plugin lacks, raises a Lua error.

Bytes cross between a plugin and its host as a Luau `buffer`, at most 16 MiB: a function that
takes bytes takes a buffer as an argument of its own (never inside a table), and an event whose
data is bytes hands its handler a buffer.

## Events

| function | what it does |
|---|---|
| `on(name, fn)` | calls `fn(event)` for each event `name` (see [events.md](events.md)); answers `fn` |
| `off(name, fn)` | stops that; answers whether it was registered |

## Output

| function | what it does |
|---|---|
| `print(...)` | a line in the chat window under the plugin's name, `[XP Meter] …` (the values converted with `tostring`, separated by tabs; on one line, cut to 200 characters); as many a frame as `chat.print` may print, the rest in the client's log |
| `chat.print(text [, style])` | a local line in the chat window; nothing is sent. `style` is a chat kind (`default`, `system`, `advancement`, `help`, `magic`, `combat`, …; see [events.md](events.md)); `default` when absent. Needs `chat.print` |
| `chat.hide(line)` | in a `chat.line` handler: this frame's line is not shown. `line` is the event table or its `line` field. Needs `chat.filter` |

## Commands

| function | what it does |
|---|---|
| `commands.add(name, help, fn)` | claims `/name` (and `@name`): when the player types it, `fn(args, words)` runs, `args` being the rest of the line and `words` it split on spaces and tabs ([a typed line](#a-typed-line)). A name is 1 to 32 letters, digits, `_` and `-`, compared without case. A command the client already has, `plugin`, or one another plugin claimed cannot be claimed: `commands.add` raises, naming the command (`/plugin is the host's own command`) |
| `commands.remove(name)` | gives it up |

### A typed line

A line the player types is a command when, spaces, tabs and line ends trimmed from its ends, it
starts with `/` or `@`. Its verb is its first word (up to a space or a tab) without the `/` or `@`
and without any commas it ends with, compared without case; `args` is the rest of the line with
spaces and tabs trimmed from both ends, and `words` that rest split on spaces and tabs, with no
empty word: `  /XP,  reset   now ` is the verb `xp`, `args` `reset   now` and `words`
`{ "reset", "now" }`. The `command` event's `name` is that verb in lower case, which is the name as
the plugin claimed it, since a claim is lower-cased too. The client's own command of that verb, where it has one, wins over a plugin's.
Which commands the client has is the host's own; `commands.add` refuses each
(`/t is one of the client's own commands`), and a name another plugin holds
(`/xp is already claimed by example.xp`).

The host's own command is `/plugin`. On its own (or `/plugin show`) it opens the plugin panel,
which lists the plugins and their state, says why the chosen one stopped, and has four buttons:
**Enable** (lit for a plugin that is not running), **Disable** (lit for one that is enabled),
**Reload** (lit for one running) and **Reload All** (lit while any runs). `/plugin list` and
`/plugin reload <id>` do the same in the chat window, and `/plugin enable <id>` and
`/plugin disable <id>` enable or disable a plugin the client found (the host remembers which are
enabled and which the player disabled; which it enables by itself is in
[the README](README.md#where-dereth-finds-plugins)). A plugin
the host was told to load as it started is enabled again after a fault, but not disabled. `/plugin policy` tells the
world's policy in force, and `/plugin huds unlock` and `/plugin huds lock` unlock and lock the
plugins' HUDs for the player to move ([ui.md](ui.md#huds)). `/plugin keys` lists the plugins'
hotkeys and their keys, and `/plugin key <id> <node> <key>` changes one's key (`none` for no key,
`default` for its plugin's own; [ui.md](ui.md#nodes)).

The chat says when a plugin is loaded, reloaded, unloaded, enabled or disabled, one line each by
its manifest's name: `[Plugins] XP Meter loaded.` A plugin enabled says `enabled.` rather than
`loaded.`, and one disabled `disabled.` rather than `unloaded.`.

## Tasks

Timers run on the host's frame clock, so a replay fires them on the same frames every time.

| function | what it does |
|---|---|
| `task.every(ms, fn)` | calls `fn()` every `ms` milliseconds (at least 50); answers an id |
| `task.after(ms, fn)` | calls `fn()` once, after `ms`; answers an id |
| `task.cancel(id)` | cancels a timer |
| `task.spawn(fn, ...)` | runs `fn(...)` as a task (a coroutine) that may sleep |
| `task.sleep(ms)` | inside a task: waits `ms`, then carries on |
| `task.checkpoint()` | in a spawned Lua task, yield after a quarter of the entry budget and resume when the host has time, possibly in this frame. Does nothing outside that task. |
| `task.budget_left()` | the milliseconds of its time budget the entry in progress has left, 0 once it has run out ([README](README.md#how-a-plugin-runs)); a compiled plugin's `task-budget-left` ([wasm.md](wasm.md)) |

Inside a task, the host's libraries split their long work (reading a large VTank meta, for one)
over the task's entries: once an entry has spent a quarter of its budget, the work sleeps and
carries on in the next. That next entry may come in the same frame: after the frame's events, the
host carries long work on while the plugin has spent less than a quarter of the time since the
last frame (and no more than its share of the frame), so a client held to a low frame rate does
not wait a frame for each piece. Call `task.checkpoint()` between pieces of a long loop in
`task.spawn`. Recheck the target and whether the operation was canceled before acting after a
yield. On older hosts use `task.budget_left()` and `task.sleep(0)` to wait for another frame.
The frame clock `os.clock()` does not move within an entry.

Timers that come due in the same frame fire earliest due first; of those due at the same time, the
plugin loaded first, then the timer started first ([events.md](events.md#order)). A repeating
timer that falls behind fires once and resumes its period from then: it does not burst.
A plugin holds at most 256 timers at once (a sleeping task holds one); past that, starting another
fails. A timer due while the plugin is past its share of the frame (see the
[README](README.md#how-a-plugin-runs)) fires at the next frame instead, in its turn.

## The stores

A plugin has three stores: `store.global` (everywhere), `store.world` (this world, whichever
character) and `store.character` (this character on this world and account). `store.X.key` reads a
value, `store.X.key = value` writes one, and `nil` deletes it. `store.global` opens when the plugin
loads; the other two open at login: reading or writing one before raises
`store.world is available once a character is logged in` (or `store.character …`). All are written out at logout,
at unload and every 60 seconds. Values are nil, booleans, numbers, strings, and tables of them: a
table whose keys are `1..n` is a list, any other a map with string keys. Each store holds at most
16 MiB (a host may set less); a write that would take it past that is an error and changes
nothing.

`files.package(path)` answers the text of a file in the plugin's own package (a loot profile, a
data table), or nil; `files.package_list()` the path of every file in it.

**The data folder.** Each plugin has a data folder of its own, where the player puts files for it
(a VTank route, loot profile, settings profile or meta) and where it saves files for the player.
`files.data(path)` answers a file's text, or nil; `files.data_list()` every file's path;
`files.save_data(path, text)` writes one (at most 4 MiB, 1,000 files; paths are `/`-separated and
stay inside the folder). It needs no permission: a plugin reaches only its own folder. Where a
host keeps it is in [the README](README.md#where-dereth-finds-plugins); a host with nowhere to keep
it answers nil and refuses the write.

For a changing status file, use `files.publish_data(path, text)`. Use a dedicated
path in the plugin's data folder, up to 512 bytes, with no hidden path components.
Each report can be up to 64 KiB. The folder limit still applies.

On desktop Dereth, the headless client and the retail host, a worker writes the file
and replaces the old copy when the new one is complete. A newer report for the same
path replaces any pending one. The queue holds four pending paths per plugin and
32 in total. Hosts with in-memory files can publish immediately.

A call returns true when accepted, or false when a previous write to this path
failed and the new report has been accepted. A full queue or invalid arguments
raise an error. A read can still see the previous report. Use `files.save_data`
when the next read needs the new text or every write matters.

**A file the player picks.** `files.import{ prompt, extensions }` is a promise of `{ name, text }`
(at most 4 MiB): the host asks the player each time, in a dialog of the interface
([permissions](permissions.md#a-file-the-player-picks)), listing the files of the player's import folder
(`import/` in the host's own data folder) with
the extensions asked for. The player picks one and gives it, or refuses (the promise fails
`refused`); with no file to give, the question says where to put one, and only a refusal answers
it. Requests wait their turn, one a plugin: a second while one waits fails `a file is already asked
for`. After a refusal the plugin's next request waits 30 seconds before it is put, doubling with
each refusal in the session, and after five refusals every request fails `refused: no more files
are asked for it until it is reloaded`. Any plugin may ask, and it learns only the file the
player gave.

**The game's own data** (`game.data`, a host with the game's data files): `game.data.landblock(id)`
is a landblock (`0xXXYY`, or any cell id inside it) as `{ id, heights, terrain, roads, cells,
buildings, objects }`: its 81 vertices, 9 by 9 and 24 meters apart (index `x * 9 + y`), as heights
in meters, terrain types and road flags, and the ids of the dungeon or building cells inside it.
`game.data.cell(id)` is one of those cells as `{ id, environment, position, portals, visible,
floor, bounds }`: its place in the landblock (`{ x, y, z }`, meters), each portal's `{ to,
outside }`, the cells seen from it, its floor as polygons of `{ x, y }` in the landblock's frame,
and its box `{ min, max }`. Both are nil for what the data does not hold. They are what a dungeon
or landscape map is drawn from (on a `canvas`).

A host may still be reading a record when it is first asked for (one that keeps its file reads off
the game's own work answers only from what it holds). Then the call answers two values, `nil` and
`"pending"`; asked again, from the next frame on, it answers the record, or plain nil where the data
has none. Pending is no error: it is not raised, never counts toward a plugin's errors and never
suspends it, and a plugin should not keep it as "no such record". A host that reads on the call never
answers pending.

```lua
local block, pending = game.data.landblock(0xA9B4)
if pending then
  -- ask again next frame
elseif block == nil then
  -- the data has no such landblock
end
```

A compiled plugin's call fails with the error `pending` ([wasm.md](wasm.md)): the same answer, asked
again later.

`require("dereth.profiles").usd(text)` reads a VTank settings profile (`.usd`): each of its tables
by name (`Settings`, `MyMonsters`, `AssistItems`, `BuffedItems`, …), as rows of columns.

## Actions

An action asks the game to do something, through the same requests the interface makes for the
same gesture, so it passes the same checks and sends the same messages. Each answers a
**promise** at once and is carried out in turn: the host sends one request at a time, for every
plugin, and only when the client is not busy with an item. The promise settles when the client
sees how the action ended, or fails when its time runs out. [actions.md](actions.md) lists every
action, what it sends, what ends it and its timeout.

| name | what it does |
|---|---|
| `await(p)` | inside a task: waits for promise `p`; answers its value, or raises its failure |
| `pawait(p)` | the same, answering `true, value` or `false, reason` instead of raising |
| `p:next(on_done [, on_failed])` | calls one of them when `p` settles (at once if it has) |
| `p.state` | `pending`, `completed` or `failed`; `p.value` and `p.reason` once settled |

| namespace | actions |
|---|---|
| `act` | `select(id)`, `clear_selection()`, `close_container([id])`, `use(id)`, `use_on(item, target [, { purpose = "heal" }])`, `appraise(id)`, `confirm(question, yes)` |
| `craft` | `recipes(items)`: what the character's items make used on one another, where the world answers (`craft.recipes`) |
| `quests` | `abandon(id)`: give up a contract the character holds, only from the player's click or command ([quests](#quests)); `refresh_flags()`: ask the server for the character's quest flags ([quest flags](#quest-flags)) |
| `items` | `move(id [, container [, slot]])`, `split(id, count [, container])`, `merge(id, target [, count])`, `drop(id)`, `give(id, target [, count])`, `wield(id)`, `unwield(id)`, `inscribe(id, text)`, `salvage(ids [, tool])` |
| `vendor` | `buy{ {id =, count =}, … }`, `sell(ids)`, `close()`, `fill_components([max_price])` |
| `trade` | `open(player)`, `add(id)`, `accept()`, `decline()`, `reset()`, `close()` |
| `social` | `fellowship_create(name [, share_xp])`, `fellowship_quit([disband])`, `fellowship_recruit(id)`, `fellowship_dismiss(id)`, `fellowship_leader(id)`, `fellowship_openness()`, `friend_add(name)`, `friend_remove(id)`, `answer(question, yes)` ([questions put to the character](#actions)) |
| `bindings` | `capture()`, `bind(target, token)`, `unbind(target, key)`: the player's keys, only after a gesture ([key bindings](#key-bindings)) |
| `character` | `raise_skill(id)`, `train_skill(id)`, `raise_attribute(id)`, `raise_vital(id)`, `set_shortcut(slot, id)`, `use_shortcut(slot)` ([the shortcut bar](#the-shortcut-bar)), `set_option(name, value)` |
| `magic` | `cast(spell [, target [, { purpose = "heal" }]])`: a Life spell cast as a heal counts as healing (`auto.heal`), not buffing |

A container is the player (the main pack) when it is not given. `items.move`'s `slot` is the
place in the container the item goes to, counting from 1, the first (the message the client sends
counts from 0, so slot 1 is its place 0); without one the item goes to the first place, and a slot
below 1 fails at the call. `act.appraise`'s value is the
appraisal (see `obj:appraisal()` below). `act.use_on` uses one item on another as the game's
interface for plugins does: a kit on the character, a lockpick on a door, a mana stone on an
item, and an item the character wields where it is, as a caster's own spell (a wand's Stamina to
Mana, a Healer's Heart's heal) is cast; `purpose = "heal"` counts a wielded item's restoring spell
as healing (`auto.heal`), as `magic.cast`'s does. Who may act, and when, is in
[permissions.md](permissions.md#gestures-and-automation).

**Crafting.** A world whose server answers it (Empyrean does, through the optional server
extension in [messages.md](messages.md#the-recipe-extension)) tells the client what the
character's items make used on one another: `craft.recipes(ids)` settles with each recipe among
them, its product, the character's chance now and what a failure destroys, so a plugin can
choose a combine before it makes it. Any other world gives no such answer, and the call fails as
`no_recipes`. When the character's craft dialog option is on, the server asks before a combine
with a chance of failing; for a combine a plugin sent, the question comes to that plugin as
`craft.confirm`, with the chance, and `act.confirm(question, yes)` answers it. Nothing is shown to
the player for it, and a question left 10 seconds is answered No.

**Questions after a give or a use.** Some gives and uses bring a Yes/No question from the server:
handing a token to a quest giver, using an augmentation gem. When the question follows the
plugin's own `items.give`, `act.use` or `act.use_on`, and the client has given or used nothing else
since, it comes to that plugin as `game.confirm` and `act.confirm(question, yes)` answers it, as a
craft question is answered. Nothing is shown to the player for it, and one left 10 seconds is
answered No. Every other question is the player's; a plugin may answer some of them too (below).

**Questions put to the character.** Someone invites the character into their fellowship, someone
swears allegiance to it, or the server asks Yes or No after the player's own give or use. The
player is asked as the game always asks, and every plugin hears the question as `social.question`.
A plugin may answer it with `social.answer(question, yes)`, an action of the `social` domain: from
a gesture, or on its own where the world's policy allows `social`. A question is answered once,
by the first answer the client sends: the player's, or one plugin's. A plugin's answer closes the
player's box, and the host tells the player which plugin answered and how. When the question
ends, answered or taken back by the server, every plugin hears `social.question_ended` with who
ended it, and an answer after that fails as `no_such_question`. A fellowship invitation the server
takes back closes the player's box, and nothing is sent for it (in the retail client, with the
client fix `fellowship-withdrawal`, on unless the player turns it off). A question about a plugin's own
give, use or combine is never a `social.question`: it is that plugin's alone, as above.

Combat (`combat.set_mode`, `combat.attack`, `combat.stop`), metas, VTank meta files, expressions,
and the heal and debuff helpers are in [automation.md](automation.md).
Movements of the character (`nav.move_to`, `nav.move_along`, `nav.follow`, `nav.face`, `nav.autorun`, `nav.stop`)
are in [nav.md](nav.md); pre-game operations (`session.select_character`, `session.logout`,
`session.quit`) in [pregame.md](pregame.md); `net.fetch` in [peers.md](peers.md). Each answers a
promise the same way.

## Chat sent

`chat.say(text)` says a line and `chat.command(line)` types a command (a leading `/` is added when
missing), as the player would in the chat bar; both need `chat.send` and are held to [the chat
allowance](#the-chat-allowance) below. A command any plugin claims, the sending plugin's own
included, or the host's own `/plugin`, is refused (`/xp is a plugin's command; call it directly`):
call that plugin's function instead. The verb is read as the client will
read the line, after it is narrowed to the client's code page (a full-width `／` or letter becomes
its plain form) and with any commas after it dropped. And a line a plugin sends is never taken for
a command, even its own or one claimed after the line went: only the player's typing is.

### A tell by id

`social.tell(id, text)` tells the object with that id, a player or a creature, one line of at most
400 characters: an NPC that answers to a word hears it, which `/tell Name, …` does not reach. It
answers nothing; what the server says to it (`You tell …`, or that the one told is not there) comes
in the chat. The text is never read as a command, whatever it begins with. A tell to an object the
client does not know, to the character itself or with no text raises an error and does not count
against the chat allowance; one that goes out does. It is covered by the permission `chat.send`.

### The chat allowance

A plugin sends at most three lines in any three seconds, its says, commands and tells together: a
line is refused while three of the plugin's lines went out less than three seconds before it, so
three may go at once and the fourth three seconds after the first. A refused line is not sent and
does not count, and the call raises the error `a plugin may send three chat lines in any three
seconds`. A request for the [quest flags](#quest-flags) spends two lines of the same allowance. The
other rate ceilings are in [permissions.md](permissions.md#rate-ceilings).

## Sounds

`audio.play(sound, volume)` plays one of the game's sounds by its id (`0x0A000123`) or a WAV file of
the package by its path (`"sounds/chime.wav"`), once, at a volume from 0 to 1 (1 when left out),
under the player's own sound settings. It needs the capability `audio.play` and the permission of
that name named in the manifest, and answers nothing. [audio.md](audio.md) has what a host plays and
what it refuses.

## Loot profiles

`require("dereth.loot")` is the host's loot profile library: the `.utl` rule files players already
have, read and matched by the host.

| name | what it does |
|---|---|
| `loot.load(text)` | reads a profile's text (`files.package("rules.utl")`); raises when it is not one |
| `profile:classify(item)` | the first rule the item meets, as `{ name, action, keep, count }` (`action` is `keep`, `salvage`, `sell`, `read`, `keep_up_to`, `user1` … `user5`; `count` for `keep_up_to`), or nil: the item is not looted |
| `profile:needs_appraisal(item)` | whether the profile can only decide the item after an appraisal |
| `profile:rules()` | the rules, in order: each `{ name, action, count, conditions }`, `count` the number a `keep_up_to` rule keeps and `conditions` its requirements in plain words (`its value at least 2500`, `its class is gem`) |
| `profile:salvage_combine()` | the profile's salvage combining, or nil when it has none: `{ default, materials }`, `default` the workmanship ranges for any material, `materials` a list of `{ material, ranges }` (a material's number, as `obj.material` gives it, and its own ranges), each range `{ from, to }` in whole workmanship, both counted (a profile's `1-6,7,8` is `{1, 6}, {7, 7}, {8, 8}`) |

`item` is an object or its id. Rules are tried in file order. A requirement the host cannot read
(the item color and palette ones, and those computed from the character's buffs) never matches.

## Reading the game

Reads are synchronous and show the game as of this frame. The game holds still while a handler
runs, so a read made again in the same run (a field of `game.player` or of an object, or
`game.inventory.items()`'s list) is answered from the first without asking the host again.

**`game.player`** (fields are nil before login):

| field | value |
|---|---|
| `id` | the player's object id |
| `name` | the character's name |
| `level` | the character's level |
| `health`, `stamina`, `mana` | `{ current, max }`, where the host has the data to compute them |
| `xp` | `{ total, unassigned, to_level }` (`to_level` nil without the experience table) |
| `luminance` | `{ earned, max }` |
| `burden` | the carried load, as a fraction of capacity |
| `coords` | `{ x, y }`, the map coordinates |
| `heading` | degrees |
| `outside` | whether the player is outdoors |
| `combat_mode` | the combat mode number |
| `vitae` | the vitae fraction |
| `skills` | the character's skills, where the host has them: `{ id, name, training, base, current }` each (`training` is `untrained`, `trained` or `specialized`; `current` counts enchantments) |
| `enchantments` | the character's enchantments: `{ spell, name, beneficial, remaining, category, caster }` each (caster object ID when the world sends one) (`remaining` in seconds, nil when it does not run out) |
| `attributes` | the six attributes, `{ id, name, base, current, cost }` each (`strength`, `endurance`, `quickness`, `coordination`, `focus`, `self`; `current` counts enchantments; `cost` the experience to raise it one) |
| `vital_stats` | the vitals' maximums as attributes, `{ id, name, base, current, cost }` each (`health`, `stamina`, `mana`) |
| `fellowship` | the fellowship, or nil: `{ name, leader, share_xp, even_split, open, locked, members }`, each member `{ id, name, level, xp_percent, health, stamina, mana }` with each vital `{ current, max }` |
| `allegiance` | the allegiance, or nil: `{ name, members, followers, rank, monarch, patron, vassals }`, each person `{ id, name, online, rank, passed_up }` |
| `monarch` | the monarch's id, or nil |
| `titles` | `{ current, current_name, list }`: the title shown, and each earned `{ id, name }` |
| `augmentations` | the augmentations held, by name (`bonus_xp`, `innate_strength`, `resistance_fire`, `luminance_damage_rating`, …) to how many times; those not held are absent |
| `quests` | the quests the client tracks (contracts): `{ id, name, status, stage, description, contact, timed, repeat_remaining }` each (`repeat_remaining` seconds until it can be done again, when the client knows). The same contracts as [`quests.list()`](#quests) gives them more fully; prefer that. Deprecated at 1.0, and it keeps working |
| `spell_bars` | the eight spell bars, each a list of spell ids in bar order |
| `options` | the character's options by name (`auto_repeat_attack`, `view_combat_target`, …: the names `character.set_option` takes) to true or false |
| `skill_credits` | the skill credits not spent |
| `info` | `{ deaths, chess_rank, fishing_skill, encumbrance, capacity }`, where the host has them |

**`game.world`**:

| function | answers |
|---|---|
| `game.world:get(id)` | the object with that id, or nil |
| `game.world:find{ ... }` | every known object matching all of `name` (exact), `name_contains` (without case), `container` (an id), `wielder` (an id), `inventory` (true for items in the player’s packs or equipped, false to exclude them), `type` (the object type number), `wcid` (its kind's number), `class` (a class name below, without case, or its number), `monster` (true: creatures the character can attack that are not players), `within` (meters from the character) and `where` (a list of property conditions, below); in id order, or nearest first with `sort = "distance"`; at most `limit` of them. `find` answers only objects in the world: an object out of it (left behind when the client lets its landblock go, or waiting for a landblock still loading) is not found until it stands in the world again, as it is not drawn; nor is one the player chose not to see (a player of another world, and what they hold, while Dereth hides those) until it is shown again. Whether `get` still answers it by id meanwhile is the host's own: a host may keep an object past its cell (Dereth's do) or let it go, so a plugin reads nil as gone for now, not gone for good |
| `game.world:find(filter, pred)` | as `find`, keeping only the objects for which `pred(obj)` is true (the filter may be left out: `game.world:find(pred)`) |
| `game.world:first(filter, pred)` | the first object `find` answers, or nil |
| `game.selection()` | the selected object, or nil |
| `game.player_int(key)` | the character's own integer property `key` (a game property number), or nil |
| `game.light()` | the ambient light the world is drawn with, on a host with `world.light`: `{ ambient, without_floor, floor }`, each `0xRRGGBB` (the light drawn now, the light without the floor, the floor; [overlays](overlays.md#the-worlds-light)), or nil while no world is drawn |
| `game.light_floor(floor)` | set a floor under that light, `0xRRGGBB`, drawn from the next frame; 0 takes it away ([overlays](overlays.md#the-worlds-light)) |
| `game.inventory.items()` | every item the player holds (main pack, side packs, worn), as objects |
| `game.inventory.open_container` | the id of the corpse or chest whose contents are open, or nil |
| `game.inventory.free_slots` | the free item slots in the main pack |
| `game.inventory.packs()` | the character's packs, the main pack first and then the side packs in the order the main pack shows them: `{ id, name, capacity, used }` each (`used`: the items in it; the side packs are not items of the main pack) |
| `vendor.info()` | the open vendor, or nil: `{ id, name, buy_rate, sell_rate, currency, money, buys, stock, buy_list, sell_list }`. `sell_rate` is what it charges and `buy_rate` what it pays, each a multiple of an item's value. `currency` is nil when it deals in pyreals, else the item it takes as payment, `{ wcid, name, server_count }` (`name` as the vendor's list gives it, singular or plural as its server wrote it; `server_count`: the count of it the vendor's list last told); `money` is what the client lets the character spend there: its pyreals, or `server_count` less what it has bought there since the vendor's list came (the server checks again). `buys` is what it buys: `{ types, min_value, max_value, magic }` (`types` an item-type mask, the value limits nil when there are none). Rows are `{ id, name, price, amount }` (`price` each, at the vendor's rate; `amount` how many, `-1` for a stock row without end); a stock row also has `unlimited`, `wcid`, `icon`, `type`, `stack` (how many one row holds), `max_stack`, `value` (the whole stack's), `burden` and `pack_slot` (it takes a pack's place: a pack or a focus) |
| `trade.info()` | the open trade, `{ partner, partner_name, mine, theirs, accepted, partner_accepted }`, or nil |
| `magic.spell(id)` | `{ id, name, icon, known, school, level, category, description, difficulty, mana, range, duration, beneficial }` (`beneficial` is true when the spell table marks the spell beneficial) (`icon`: the spell's icon in the game's data) (`difficulty`: the skill the spell is pitched at; `mana`: its base mana cost; `range`: meters at the character's current skill when known; `duration`: how long it lasts, in seconds, nil for a spell that does not run out) (`category`: the spell table's category of the spell, which its levels and its higher namesakes share, and kindred spells too; nil where there is none) (school 1 War, 2 Life, 3 Item, 4 Creature, 5 Void), or nil where the host has no spell table |
| `magic.find(name)` | every spell of the spell table with this name, case aside, each as `magic.spell` gives it: the ones the character knows first, then the rest, each in id order; an empty list when no spell has the name. One name can be several spells (a spell and the versions items and creatures cast often share it), and their icons can differ: `magic.find("Heal Self I")[1].icon` is a spell's icon by name. An item's icon by name is a known object's: `game.world:find{ name = "Pyreal", limit = 1 }[1].icon` |
| `magic.known([from, count])` | the character's spell book: `{ id, name, school, level, category, difficulty, mana }` for each spell it knows that the spell table has, in id order; with `from` and `count`, only `count` of them from the `from`th (counting from 1). A character can know thousands of spells: read the book a page at a time, a page a frame, to stay within the time budget |
| `regex.match(pattern, text [, ignore_case])` | the first match of a regular expression, `{ text, groups, named }`, or nil (the dialect: [automation.md](automation.md#patterns)) |

### The fellows' vitals

The server sends a fellow's health, stamina and mana as they change only to a client that asked for
them, and the game asks while its fellowship page is open. `social.fellowship_watch(true)` asks for
them whatever pages are open, until the plugin says `social.fellowship_watch(false)` or stops
(unloaded, reloaded or suspended). A plugin says it once: the client asks again each time a
character enters the world, in a fellowship or not. Saying `true` again fetches the whole
fellowship anew, changed or not, from a server that answers each ask with it, as ACE and Empyrean
do. The server is asked at most once a second for all plugins together: a sooner ask waits, and
several go as one. Each plugin's want is its own, and so is the
page's, so none ends it for another. The numbers are read as before: `game.player.fellowship`, or
`world.object_changed` with `health` for a fellow in sight.

### Quests

On a host with `quests`, `quests.list()` gives each contract the character holds, as the game's
quest panel shows it, in id order, and `quests.get(id)` one of them (nil for one not held). The
server says what each contract's stage is and how long its timers have left; the game's own data
gives its name, description, contact and places. `on("quests.changed", fn)` hears a change, and
`quests.abandon(id)` gives one up (only from the player's click or command,
[actions.md](actions.md)).

| field | what it is |
|---|---|
| `id` | the contract's number |
| `stage` | as the server gives it: 1 not taken, 2 under way, 3 done, 4 and up under way at step `stage - 4` |
| `state` | `available` (it can be taken, or done again), `in_progress`, `waiting` (done, until `ready_at`), `done` (done and not to be repeated), or `other` (a stage the game names nothing for) |
| `step` | `stage - 4`, for a stage of 4 and up |
| `ready_in`, `ready_at` | seconds until it can be done again, and when, on the game's clock (`os.time()`); nil when no repeat timer runs |
| `timer_left`, `timer_ends_at` | seconds left on the contract's own timer, and when it runs out; nil when none runs |
| `name`, `description` | the game's text for it; nil when this host has no record of the contract |
| `status` | the progress line the game's quest panel shows: `Available`, `In Progress`, `Done`, `Done (… to Repeat)`, or a step's own words |
| `contact`, `contact_place` | whom to see (the one who ends it while it is under way, else the one who starts it), and where they stand, when the game says |
| `area_place` | where the quest takes place, when the game says |

The places are places as [the journeys](nav.md) give them: `ns` and `ew` outdoors only. Each is
where the game's contract record puts it, its cell and its offset in the cell (not the middle of the
cell), with every figure to a thousandth, as any place is read. The server sends each timer as the
seconds it had left; `ready_in` and `timer_left` are those less the time since the client received
them, and `ready_at` and `timer_ends_at` stay the same until the server sends the contract again,
or until the timer runs out: then both of its pair read nil, and a contract waiting on its repeat
timer is `available`. `state` is the panel's own reading: stage 3 with a repeat timer
running is `waiting`; once it has run out, or with none running for a contract the game's record
says can be repeated, `available`; otherwise `done`. A contract the host has no record of (a
world's own contract before its data arrives) is still listed, with its numbers and no text. A
server may send a repeat timer far in the future for a contract that can never be done again; it is
passed through as sent.

A server that keeps no contracts (or a world whose game has none) sends none, and the list stays
empty.

### Quest flags

Some servers list every quest flag a character has when asked (`@myquests`): each flag's solves,
when it was last solved, and where the server keeps the quest's limits its text, the most solves
and the delay between them. On a host with `quests.flags`, `quests.refresh_flags()` asks, and
`quests.flags()` reads the last answer, always one of two things:

- `{ state = "shared", flags, read_at }`: each flag `{ name, solves, last_solved, message,
  max_solves, delay, ready_at }` by name (`max_solves` -1 for no limit; `message`, `max_solves` and
  `delay` nil where the server gives none; `ready_at` when it can be solved again, nil when it never
  can), and when the list was read;
- `{ state = "unavailable", why }`: the server does not share its list (`not_enabled`, as it says),
  or answered nothing within 10 seconds (`no_answer`).

Before the first answer it reads nil. `on("quests.flags_changed", fn)` hears the answer change.

The host asks once for every plugin: a plugin asking while a request is out joins it. A request
takes two of the asking plugin's chat lines: `@myquests`, and behind it `@quests-end`, a command
no server has (a server's operator who sees it in a log is seeing this request). The two go
together or not at all: a request the plugin's [chat allowance](#the-chat-allowance) (its own sends counted)
has no room for both fails at the call with the error `a plugin may send three chat lines in any
three seconds, and asking for the quest flags takes two`, and neither is sent.
A server answers a character's commands one after another, each whole before the next, so its
answer to that second command, `Unknown command: quests-end`, comes after the last line of the list
and ends it, however long the list takes. Every line of the answer, that one too, is kept out of
the chat window, and nothing else is: only lines shaped as the answer's (a flag's line, the empty
or not-shared line, of the default kind, and the end), so a line the player types meanwhile, and
whatever else the server says, stays in the chat. Only an answer naming `quests-end` ends the list.
A server whose answer to an unknown command names none (GDLE's `Unknown command!`) can't be told
answering the request from answering a command the player sent, so that line shows in the chat and
the list ends 10 seconds after the request, as it does on a server that answers no unknown command.
The player's own `@myquests` stays in the chat, and the flags its lines
name are taken in as they come; its end is not known, so it replaces nothing.

The flags are the server's own words, in its own names: a server that does not keep them (one with
no `@myquests`, or one that has it switched off) is `unavailable`, and the game's contracts
([above](#quests)) are what every server sends.


### The shortcut bar

On a host with `toolbar`, `toolbar.get()` reads the game's shortcut bar: `{ slots }`, each slot
that holds something, in slot order, with its `slot` (1 to 18, as `character.set_shortcut`
numbers them), its `kind` (`item`), the `item` it holds, and that object's `name` and `icon` (nil
while the client does not know the object). A slot that names a spell alone, which no end-of-retail
server sends, has `kind = "spell"` and its `spell` instead. Before the character is in the world
it reads nil. `on("toolbar.changed", fn)` hears every change, with the slots as `toolbar.get` would
read them: the player's own drop or removal, a plugin's `character.set_shortcut`, or the bar
arriving at login.

`character.use_shortcut(slot)` uses what slot `slot` holds as `act.use` uses an object, with its
domains and no gesture needed. It uses the object, not what the slot's key would do: in magic
stance a shortcut's key casts from the spell bar instead. An empty slot, or one out of 1 to 18,
fails at the call. Putting something in a slot or emptying one is `character.set_shortcut`, which
takes a gesture.


### Key bindings

On a host with `bindings` a plugin works with the player's keys by what they do, never by the
key: it reads a key's name and holds a token for one the player pressed, and nothing else. A
target is one of the game's actions the player may give a key, by its name (`"UseQuickSlot_5"`,
as the key-map file names it: the host's own key pages list the actions the player may give a key,
and the host takes only those), or `{ command = "go 2" }`, a line of one of the plugin's own
commands, as typed after the `/` (its verb compared without case).

- `bindings.of(target)` reads the keys on it, as the shown interface's key page names them
  (`"Ctrl+F5"`; under the classic interface its own names, `"Spacebar"`); none is an empty list.
  An action the player may not give a key is an error. A key's name is the host's text for it,
  for the plugin to show, never to take apart: the modifiers held, then the key, joined with `+`,
  in the words and the order of the interface shown.
- `bindings.capture()`, only after the player's gesture, puts up the host's own prompt for a key.
  The key the player presses there reaches nothing else; the promise settles with
  `{ key, token }`, the key's name (as `bindings.of` names keys) and a token for it, or with nil
  when the player cancels (Esc, or the prompt's Cancel). A token is the plugin's own, good while
  it runs: a whole number, which means nothing but to the host that gave it. A capture asked for
  while the host's prompt is up already (this plugin's or another's) waits its turn: the prompts
  are put up one after another, each when the one before is answered or canceled.
- `bindings.check(target, token)` reads what giving the target that key would do:
  `{ state = "free" }`, `{ state = "unchanged" }` (it has the key), `{ state = "taken", from }`
  (it would come off each of `from`), or `{ state = "refused", from }` (one of them is the game's
  own, which keeps it). Each of `from` is an action's name, or `{ command, plugin }`, a plugin's
  command (a key given to one, or a [hotkey](ui.md#nodes)).
- `bindings.bind(target, token)`, only after a gesture, gives the target the key, taken from
  whatever had it, and settles with what it was taken from; a refused key fails it. The key goes
  into the key map of the interface shown, kept as the key pages keep it.
- `bindings.unbind(target, key)`, only after a gesture, takes the key named `key` off the target.

A key given to one of the plugin's commands runs that line as the player typing it would, a
gesture, under every interface. It may be any key the key pages take, not only one with Ctrl or
Alt: the player chose it.

### Objects

An **object** reads through to the game as of the frame, so a handle to an object that has gone
reads nil: `obj.id`, `obj.name`, `obj.icon`, `obj.type`, `obj.wcid`, `obj.container`, `obj.wielder`,
`obj.stack`, `obj.value`, `obj.burden`, `obj.selected`, and `obj.class`: `Player`, `Monster`,
`Npc`, `Vendor`, `Corpse`, `Door`, `Portal`, `Lifestone`, `MeleeWeapon`, `MissileWeapon`,
`WandStaffOrb`, `Armor`, `Clothing`, `Jewelry`, `Food`, `Money`, `Container`, `Gem`,
`SpellComponent`, `Foci`, `Key`, `TradeNote`, `ManaStone`, `HealingKit`, `Lockpick`, `Salvage`,
`Ust`, `Services`, `Book`, `Scroll`, `Journal`, `BaseCooking`, `BaseAlchemy`, `BaseFletching`,
`CraftedAlchemy`, `CraftedFletching`, `Misc` or `Unknown` (`obj.class_id` is its number, as loot
profiles store it).

An object's class is the first of these that fits what every client is told of it (its public
description's flags and item type): a player (24 `Player`), a corpse (27 `Corpse`), a vendor (25
`Vendor`), a door (26 `Door`), a lifestone (28 `Lifestone`), a portal (14 `Portal`); a creature, 5
`Monster` where the character can attack it and else 37 `Npc`; a healing kit (29 `HealingKit`), a
lockpick (30 `Lockpick`); then by item type: a melee weapon 1 `MeleeWeapon`, a missile weapon 9
`MissileWeapon`, a caster 31 `WandStaffOrb`, armor 2 `Armor`, clothing 3 `Clothing`, jewelry 4
`Jewelry`, food 6 `Food`, money 7 `Money`, a container 10 `Container`, a gem 11 `Gem`, a spell
component 12 `SpellComponent` (38 `Foci` where its name holds `Foci`), a key 13 `Key`, a
promissory note 15 `TradeNote`, a mana stone 16 `ManaStone`, a cooking base 18 `BaseCooking`, an
alchemy base 19 `BaseAlchemy`, a fletching base 20 `BaseFletching`, an alchemy intermediate 22
`CraftedAlchemy`, a fletching intermediate 23 `CraftedFletching`, salvage 39 `Salvage`, a
salvaging tool 40 `Ust`, a service 41 `Services`, something written 33 `Book` (42 `Scroll` where
its name holds `Scroll`, 34 `Journal` where it holds `Journal`), misc or useless 8 `Misc`; and
otherwise 0 `Unknown`. `find`'s `class` takes the name, without case, or the number.

A player of another world of the Dereth Network, on a world that shows them, is a `Player` whose name
is its address, `Name@world`; no other player's name holds an `@`. Nothing can be done to one but
talk to it or appraise it. What one holds is found as an object of its own, naming no container or
wielder, under an id from `0x6F000000` up, and nothing can be done to it either.

| method | answers |
|---|---|
| `obj:int(key)`, `obj:float(key)`, `obj:str(key)`, `obj:bool(key)` | a property by its number: what every client is told (name, value, burden, material, …) and what the last appraisal added. Integer keys from `0x0D000000` and float keys from `0x0A000000` name figures kept outside the property tables, as loot profiles number them (`0x0D000006` the stack size, `0x0D000022` a weapon's maximum damage, `0x0A00000B` its variance, …) |
| `obj:int64(key)`, `obj:did(key)`, `obj:iid(key)` | a 64-bit integer, data-id (a number naming game data: an icon, a setup, a palette) or instance-id (another object) property: the object's own qualities (the client keeps them for the player's character), then the last appraisal, and for `iid` then the public description (its container 2, wielder 3, monarch 26, house owner 32, pet owner 44) |
| `obj:prop(type, key)` | any property by its type's name: `int`, `int64`, `float`, `string`, `bool`, `did` or `iid` |
| `obj:health()` | Returns `{ current, max, fraction }` for the player, a fellow or an appraised creature. A selected creature's live health bar takes precedence over the appraisal and returns `{ fraction }` plus `max` when known. Returns nil if health is unknown. |
| `obj:appraisal()` | the last appraisal, or nil: `{ success, ints, int64s, floats, strings, bools, spells }`, each table keyed by property number, `spells` a list of spell ids |
| `obj:properties([type])` | every property the client knows of it, `{ ints, int64s, floats, strings, bools, dids, iids }`, each table keyed by property number: what its public description told every client, under the game's own property numbers (its type 1, burden 5, stack 12, value 19, icon 8, container 2, …), then what the last appraisal added, then its own qualities (the character's); with `type` (`int`, `string`, …), that type's table alone; nil once it is gone |

The figures kept outside the property tables, by the keys loot profiles give them (integers from
`0x0D000000`, floats from `0x0A000000`, the key less that base below); any other key in those
blocks reads nil:

| key | what it reads |
|---|---|
| int 0 | its item type |
| int 1 | its icon |
| int 2 | its container (nil when none) |
| int 4, 5 | how many items, and how many packs, it holds |
| int 6, 7 | its stack, and the most a stack of it holds |
| int 8 | the spell it casts when used |
| int 10 | its wielder (nil when none) |
| int 11 | where it is worn or wielded |
| int 13 | its priority (the armor layers it covers) |
| int 14 | where it may be worn or wielded |
| int 15 | its combat use |
| int 16 | its icon's effects (1: magical) |
| int 17 | its ammunition type |
| int 18 | how it is used (the use flags) |
| int 20, 21 | the item types a hook takes, and the hook's type |
| int 23, 26, 27 | the public description's flags, all three: approximate, since what these keys name apart in the loot profiles' own numbering is not established; a profile written for one of them reads the flags |
| int 30 | how many spells its last appraisal listed |
| int 31, 32, 33, 34 | a weapon's speed, its skill, its damage type and its most damage (from its appraisal) |
| int 41, 42 | its icon's overlay and underlay |
| float 0 to 6 | armor's protection against slashing, piercing, bludgeoning, acid, electricity, fire and cold (from its appraisal) |
| float 8 | its use radius |
| float 9 | its workmanship |
| float 11, 12, 13, 14 | a weapon's damage variance, its offense, its missile's most speed and its damage modifier (from its appraisal) |

`obj.container` and `obj.wielder` are nil for an object loose in the world, and so is
`obj.slot` for one not worn or wielded, however often the server sends the object again.

Its fields also give `obj.uses` and `obj.max_uses` (a kit's or a tool's), `obj.max_stack`,
`obj.slot` (where it is worn or wielded), `obj.material`, `obj.workmanship`, `obj.plural`,
`obj.monarch`, `obj.spells` (the spell ids its last appraisal listed), `obj.appraised`
(whether the client holds an appraisal of it) and `obj.open` (whether a door stands open, as the
client's own animation of it has it: the server opens and closes a door by its motion alone).

From API 0.17, `game.slots` names the equipment slots, read only. Each is its bit of the location
mask that `obj.slot` holds (where an object is worn or wielded) and an object's int 9 holds (where
it may go), so `obj.slot == game.slots.missile_ammo` or
`bit32.band(obj:int(9) or 0, game.slots.shield) ~= 0` reads without a number to look up:

| Names | Slots |
|---|---|
| `head_wear`, `chest_wear`, `abdomen_wear`, `upper_arm_wear`, `lower_arm_wear`, `hand_wear`, `upper_leg_wear`, `lower_leg_wear`, `foot_wear` | clothing, bits 0 to 8 |
| `chest_armor`, `abdomen_armor`, `upper_arm_armor`, `lower_arm_armor`, `upper_leg_armor`, `lower_leg_armor` | armor, bits 9 to 14 |
| `neck_wear`, `wrist_wear_left`, `wrist_wear_right`, `finger_wear_left`, `finger_wear_right` | jewelry, bits 15 to 19 |
| `melee_weapon`, `shield`, `missile_weapon`, `missile_ammo`, `held`, `two_handed` | weapons, a shield, ammunition and a caster, bits 20 to 25 |
| `trinket`, `cloak`, `sigil_one`, `sigil_two`, `sigil_three` | bits 26 to 30 |
| `armor`, `clothing`, `wearable`, `weapon` | groups: the six armor slots; the nine clothing slots and the cloak; both; a melee, missile or two-handed weapon |

From API 0.17, `obj.armor_levels` gives the signed armor levels a successful
appraisal reports for the head, chest, abdomen, upper arm, lower arm, hand,
upper leg, lower leg and foot, in that order. The field is nil when unavailable.
A zero can mean that the creature lacks that part.

From API 0.17, `obj.cooldown` gives the seconds left on the item's shared cooldown.
It stays at zero while the server still holds the cooldown. It is nil when no
cooldown is known. This uses the same timer as the inventory icon.

A **property condition** in `find`'s `where` is `{ type, key, op, value }`: `type` one of `int`,
`int64`, `float`, `string`, `bool`, `did`, `iid`; `key` the property number; `op` one of `==`,
`~=`, `<`, `<=`, `>`, `>=`, `contains` (a string, without case), `exists` and `missing` (no
`value`). A condition on a property the client does not know is false, except `missing` and `~=`.

```lua
-- Every item in the pack worth a thousand or more, nearest first.
local rich = game.world:find{ container = game.player.id, sort = "distance",
  where = { { type = "int", key = 19, op = ">=", value = 1000 } } }
```

## The host

| name | value |
|---|---|
| `host.api` | the API version this host implements, `"0.17"` |
| `messages.version` | the [message stream](messages.md)'s own version, `1` |
| `game.player.busy` | whether the character is busy (an item request or a cast outstanding) |
| `game.player.animating` | whether a motion the character's body was given is still playing out (a stance change, a pickup's rise, a cast's recoil, the end of a step); the client sends a stance change only once it has. False with no body |
| `game.player.game_time` | the game's calendar: `{ ticks, year, month, month_name, day, hour, hour_name, day_fraction, is_day, minutes_until_day, minutes_until_night }` (a day is 2 h 7 min; daytime runs from Dawnsong to the end of Warmtide-and-Half) |
| `policy.info()` | the world's policy in force: `{ published, rules, peers_local, notes }` (see [policy.md](policy.md)) |
| `session.info()` | the session: `{ phase, characters, world, account, portal_space, context }` (see [pregame.md](pregame.md)) |
| `host.name` | the host's name: Dereth's are `dereth-desktop`, `dereth-web`, `dereth-headless` and `dereth-retail` ([Dereth's hosts](README.md#dereths-hosts)), and any other host names itself |
| `host.version` | the host's own version, for reports, never for feature tests |
| `host.has(capability)` | whether the host offers it |
| `host.capabilities` | each capability the host offers, by name, with how far it backs it: `"full"`; `"kept"` (it keeps what the plugin sets, answers reads of it and lets a test drive it, but draws nothing); or `{ kept = { parts } }`, full but for the node kinds or kinds of mark named, which it keeps and does not draw ([how far a host backs a capability](README.md#how-far-a-host-backs-a-capability)) |
| `permissions.has(name)` | whether the plugin may use what the permission covers: true for each but `net.http`, which its manifest must name ([permissions](permissions.md)) |
| `permissions.activation()` | seconds left of the activation the player's last gesture gave the plugin (0 when none is live) |

## Lifecycle hooks

A plugin may define two globals:

- `on_unload()`: called before the plugin is unloaded or reloaded. What it returns (a plain value)
  is handed to the next instance.
- `on_reload(state)`: called in the new instance after a reload, with what `on_unload` returned.

## Time

`os.clock()` is the seconds since the plugin loaded, on the frame clock. `os.time()` is the Unix
time the game shows. `os.date(fmt [, t])` formats `t`, or the game's time. `os.difftime` is Lua's.
