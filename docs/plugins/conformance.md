# The conformance cases and their runner

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does, and the conformance cases pin it.

The conformance cases are what makes "works in one of Dereth's hosts" mean "works in every one".
Each is a test plugin with the scenario it runs in and what it must produce, and they are grouped
into profiles. They double as examples: each is a small plugin doing one thing, with what it prints.
The **runner** (`dereth-plugin-conformance`, in `tools/plugin-conformance/`) reads them, plays each
through a host's **fixture** and checks what came out. Each host says which profiles it claims; the
runner's report says which it passes ([the runner](#the-runner), [Dereth's hosts](#dereths-hosts)).

| profile | covers | cases |
|---|---|---|
| **Core** | loading and refusing, events and their order, chat, commands, timers, the stores and their quota, windows as trees, faults, the sandbox; actions and their promises, gestures and automation, appraisals, loot profiles | [`conformance/core/`](conformance/core/) |
| **UI** | HUDs, pictures, canvases and charts, text inputs, sliders, rich list cells, tooltips, toasts and hotkeys | [`conformance/ui/`](conformance/ui/) |
| **Overlay** | what needs the game drawn: markers of each kind, resolved each frame, removed and expiring; the arrow's turn and distance; shapes and text in the world, and nametags; a journey drawn and hidden; presses on the game's map, heard where they fall; picks in the world; the camera worked by a plugin; a floor under the world's light, the last one set standing and going with its plugin | [`conformance/overlay/`](conformance/overlay/) |
| **Nav** | moving to a place, moves chained, moving along a path, following, walking a VTank route, journeys through portals and their plans, a refused portal, stopping a journey, walking routes round walls and through doors and lines of sight, many lines of sight at once (walls, doors, creatures when asked, a margin, the frame's budget), routes from elsewhere, near a place and off the loaded ground, rays, straight walks, places to stand, what ground a place is on, shots and rooms, the lists of known places and portals a page at a time, and the automation gate for movement | [`conformance/nav/`](conformance/nav/) |
| **Pregame** | the character list, entering the world, a refused entry and its retry, a world that denies session control | [`conformance/pregame/`](conformance/pregame/) |
| **Peers** | a message between two clients (run by a scenario with two hosts on one bus) | [`conformance/peers/`](conformance/peers/) |
| **Automation** | combat actions and stopping them, the player-killer and parity rules, a meta's states, portal space and death, watchdogs, expressions, VTank meta files and meta views, the heal and debuff helpers | [`conformance/automation/`](conformance/automation/) |
| **UtilityBelt scripts** | scripts written for UtilityBelt's scripting ([ubscript.md](ubscript.md)): a script folder with no manifest, its reads of the game, its action queue, its events and chat, an ImGui HUD as a declared window, its other modules, what is refused, and a named script active before the world | [`conformance/ubscript/`](conformance/ubscript/) |
| **Immediate UI** | windows of a plugin's own drawing kept by a host with no screen: frames, textures and what is refused; a press, the focus, keys and Escape; typed and pasted text and copying ([immediate.md](immediate.md)) | [`conformance/immediate/`](conformance/immediate/) |
| **Quests** | the character's contracts: the list with the game's text for each, their timers on the game's clock, each frame's changes as one event, and abandoning one from a gesture (the case gives the scripted world's contract table) | [`conformance/quests/`](conformance/quests/) |
| **Quest flags** | the server's quest flags (`quests.flags`): asked once for every plugin, the answer kept out of the chat and ended by the answer to the command behind it; a server that does not share them, and one that answers nothing; the quest-flag expressions over them. A host offers it with `quests.flags`; its outcome depends on the server, so it stands apart from Core | [`conformance/quests-flags/`](conformance/quests-flags/) |
| **Audio** | sounds: one of the game's own and a file of the package played at a volume, every refusal, a manifest that does not name the permission, and a host without sound ([audio.md](audio.md)). A host offers it with `audio.play` | [`conformance/audio/`](conformance/audio/) |

Core also holds HTTPS to listed domains, a plugin that names no permission, a published policy
document, the message stream, objects' changes, properties and queries, and each capability the
host names being backed. The
Automation profile holds UtilityBelt's additions to the expression language.

Core needs nothing drawn: a host that draws nothing (a headless or a terminal client, offering none
of the capabilities that need the game drawn, which the [capabilities reference](reference/capabilities.md)
marks) passes every Core case, keeping its declared windows for a script to read. What needs the
game drawn is in the Overlay profile.

## A case

A case is a folder: a plugin (`plugin.toml`, Lua files, a compiled plugin's `plugin.wasm`, or a
UtilityBelt script's folder) and `expect.toml`. A compiled case's source is not in its folder (a
package holds no source but Lua's): it is beside the test kit's fixtures
(`dereth/testkit/tests/fixtures/budget-left-compiled/source` for `core/budget-left-compiled`), and
the case's module claims its hash.

```toml
says = "What the case proves, in one sentence."
[case]                     # what the case is for and what it needs of a host
profile = "core"           # its profile: the folder it is in
since = "0.10"             # the first API version whose behavior it pins
# until = "1.x"            # the last, where a later major version changes that behavior
game = "dereth"            # the game it is for: "dereth", "auberean" or "any"
# budget = "host"          # its plugin runs at the host's own time budget (below); unhurried when absent
needs = ["input.say", "world.scripted"]   # what it needs of a host (below), sorted

[scenario]                 # absent: no login; the case runs on the host's frames alone
session = "long-solo-play" # a recorded session (fixtures/packet-captures/), or
# world = "scripted"       # a scripted world: a character holding the [[object]]s below, or
# world = "any"            # any world the host can put the character in (below)
# ground = 30              # in any world: the meters of clear, level, open ground it needs about
character = "+Aldric"      # which character to enter the world with; the first when absent
seconds = 120              # seconds to run once in the world
# ambient = 0x333333       # the ambient light a scripted world is drawn with (below)
# sounds = [0x0A000001]    # the game's sounds a scripted world's data holds, by wave id
# loaded = [0xA9B4]        # the landblocks a scripted world has loaded (all when absent): a line
                           # of sight with an end off them cannot be told, and a route to a place
                           # off them ends on them, not complete
# pk = true                # the scripted character is a player killer
# repeat_attacks = true    # the server repeats attacks: each swing ends with the sequence going
                           # on, and the client swings again until the attack is cancelled
# attack_refusals = [0x001D]   # the server refuses the next attacks, one code each: a
                           # Communication_WeenieError with the code, then the sequence's end
# motions = true           # the character's body plays the server's answers (below)

[[object]]                 # a scripted world's objects (see below)
id = 0x80000011
name = "Gold Ring"
type = "jewelry"           # melee_weapon, missile_weapon, caster, armor, clothing, jewelry, gem,
                           # food, money, misc, container, creature, salvage, spell_component,
                           # salvaging_tool, or the type's bits; misc when absent
container = "player"       # "player" (the main pack) or an object id; absent: on the ground, where
                           # `place = { ns, ew }` stands it (with no place it has none the client knows)
value = 900                # its value in pyreals, the whole stack's; 0 when absent (its name: "Thing")
# stack = 25               # how many its stack holds, and `max_stack` the most one stack holds
# material = 7             # its material, `workmanship` (a number) and `structure` (its uses left:
                           # a salvage bag's units, of at most 100)
# door = "closed"          # a door: "locked", or any other word for one that opens when used
# blocks = true            # a creature that lets nobody by: a journey past it stops at it
# vendor = { buys = "gem", sell_rate = 1.5, buy_rate = 0.5, currency = { name = "Trade Note", wcid = 2621 } }
                           # a vendor: what it buys (item types, as `type`), what it charges and pays
                           # as a multiple of an item's value (1 when absent), and the item it takes as
                           # payment instead of pyreals; the objects in it are its wares
# stock = 3                # how many of it its vendor has; without end when absent
magical = true             # optional: the item is magical
# icon = 0x06001F2A        # its icon, as its public description tells every client (the
                           # property table's data id 8); 0 when absent
corpse = true              # optional: a corpse, which a use opens
player = true              # optional: a creature that is another player's character
ints = { 105 = 7 }         # what an appraisal of it tells: integer properties
spells = [2074]            # ... and spells
# int64s, floats, strings, bools, dids = { key = value }   # ... the other property tables
# health = [30, 50]        # a creature's health, current and most, as its appraisal tells it
# worn = true              # worn or wielded by the character, in the slot `locations` names
# locations = 0x01000000   # where it may be worn or wielded (the equip mask)
# spell_id = 1679          # the spell it casts when used (a wand's, a food's)
# useability = 0x000A0004  # how it is used and on what (the game's use flags); none when absent
# target_type = "creature" # the item types it may be used on

[host]                     # optional
store_quota = 64           # the bytes a store may hold
# data_pending = { landblock = 0xA9B4, frames = 3 }   # the host is still reading that landblock's
                           # record (`landblock`, or a dungeon cell's, `cell`) when it is first
                           # asked for: it answers pending (api.md's game data) to every ask in
                           # that frame and the `frames` - 1 after it, then what its data holds
# api = "1.2"              # the API version the host claims, when not its own
# later = { "time.clock" = "1.1" }   # operations, events, actions and capabilities it takes as
                           # added in a later API version than the schema says
# data_folder = true       # the plugin has a data folder of its own, kept for the run
# audio = false            # a host without sound: it offers no audio.play
# retail_ui = true         # a host that offers retail_ui, the game's own panels
# also = ["other"]         # the host's other plugins, each a folder in the case's, loaded after
                           # the case's own
policy = { vendor = "deny" }    # rules for automation domains over a world with no policy
# policy_document = """..."""  # or the world's published policy document

[bindings]                 # optional: the client's keys, for `bindings` (by name only)
kept = ["MovementForward"] # actions the player may not give a key: each keeps its keys
[bindings.keys]            # each action a plugin may give a key, and its keys
UseQuickSlot_5 = ["5"]

[[step]]                   # things the player does, in time order
after = 30                 # seconds after entering the world (or after loading)
say = "/xp reset"          # typed in the chat bar
# click = "main.reset"     # a click on window "main", node "reset"
# set = "main.auto"        # a change of window "main", node "auto" ...
# value = true             # ... to this value
# answer = "yes"           # the player answers the host's dialog for a file, "yes" or "no", ...
# pick = "a.met"           # ... with this file picked
# teleport = [42.5, 33.5]  # the character spends a second in portal space, then stands there
# die = true               # the character dies (its count of deaths rises)
# load = "conformance.x"   # the player installs that plugin now, the case's own or one of `also`,
                           # by its id (a script's folder name where it has no manifest): it is
                           # then not loaded before the world (below)
# unload = "conformance.x" # the player unloads that plugin, the case's own or one of `also` (below)
# player_moves = true      # the player moves the character themselves (a movement key worked),
                           # as nav.md's "The player and the server come first" says
# server_takes_control = true   # the server takes control of the character's movement (to walk
                           # it to something used, say): a plugin's movement ends, as nav.md says
# move_object = { id = 0x80000021, ns = 42.3, ew = 33.8 }   # a scripted object walks there
# ask = { type = 7, question = 0x92, text = "Give it?" }
                           # the server asks a question of that type (7 Yes/No, 6 an
                           # augmentation's use, 4 a fellowship invitation, 1 an allegiance
                           # sworn to the character) with that context and text
# take_back = { type = 7, question = 0x92 }
                           # the server takes back its question, unanswered, as at its timeout
# answer_question = { question = 0x92, yes = false }
                           # the player answers the server's question in the game's own box
# ask_craft = { question = 0x91, text = "You determine that you have a 95 percent chance to succeed." }
                           # the server asks the character to confirm a craft: `ask` with type 5,
                           # as before a combine that may fail (api.md's crafting)
# offer_recipes = true     # the server offers its recipe answers, as a world that answers
                           # `craft.recipes` does; before it the call fails `no_recipes`
# answer_recipes = { status = "answered", matches = [{ item = 0x80000071, target = 0x80000072,
#     recipe = 1, skill = 37, difficulty = 5, chance = 0.75, makes = "Arrow", wcid = 300,
#     count = 100, fails = true }] }
                           # the server answers the client's last recipe query: `status`
                           # "answered" (the matches are every recipe among the items),
                           # "too_soon" (asked again too soon) or "not_held" (an item is not the
                           # character's), nothing looked up for those two; each match an item used
                           # on a target, the recipe, the skill it checks (0: none) and its
                           # difficulty, the character's chance (0 to 1; 1 when absent), what
                           # success makes (its name, its kind and how many) and whether a
                           # failure destroys both items (`fails`); `craft.recipes` settles with it
# hotkey = "go"            # the player presses the plugin's hotkey node "go"
# key_for = "F5"           # the key the player presses in the host's prompt for one (`Esc`
                           # cancels it)
# press_key = "F5"         # the player presses a key given to one of a plugin's commands
# minimize = "main"        # the player presses window "main"'s minimize button: it rolls up, or,
                           # rolled up, is shown whole again
# resize = "main"          # the player resizes the case's plugin's window "main" by its edge ...
# width = 40               # ... to this many character cells wide ...
# height = 12              # ... and lines high (ui.md's "Resizable windows")
# bar = "conformance.x"    # the player clicks that plugin's button on the plugin bar (ui.md's
                           # "The plugin bar")
# canvas = "map.c"         # on the case's plugin's canvas "c" of window "map", which takes the
# x = 50                   # pointer: the pointer at x, y (the canvas's own pixels), the wheel
# y = 40                   # turned `wheel` notches (up positive), or the pointer dragged dx, dy;
# wheel = -2               # each absent is 0. The plugin hears `ui.canvas` with them (ui.md)
# dx = 10
# dy = -5
# map_click = { ns = 42.3, ew = 33.8, button = "right", shift = true }
                           # the player presses the game's map there (left, no modifier, by default)
# select = 0x80000051      # the object is selected, as a click on it in the world selects it
# world_pick = 0x80000051  # the player picks the object in the world for the plugins, with the
                           # host's key for it (`world.picks`): the selection stays as it is
# leave_world = 0x80000051 # the object leaves the world, as when the client lets its cell go: it
                           # is not drawn and `find` does not answer it
# enter_world = 0x80000051 # it stands in the world again
# choose = "main.log"      # the player chooses rows of a list (from 1), or a tab of a tabs node, ...
# rows = [2]               # ... these
# hear = { kind = "tell", from = "Bob", id = 0x50000002, text = "hi" }
                           # someone speaks to the character: a tell (the default), "say" or "emote"
# spawn = [{ id = 0x80000051, name = "Drudge", type = "creature", place = { ns = 42.2, ew = 33.8 } }]
                           # objects come into the scripted world (each as an [[object]])
# remove = 0x80000051      # an object leaves the scripted world, as one destroyed does: a
                           # selection of it is cleared (events.md)
# pointer = [120, 80]      # on the plugins' own windows, on an 800 by 600 screen: the pointer
                           # moves there
# press = [120, 80]        # a click there (the pointer moved, the button pressed and let go) ...
# button = "right"         # ... of this button ("left" when absent)
# key = "escape"           # a key pressed and let go, by its name (immediate.md), with ctrl,
                           # shift, alt = true for the modifiers held
# type = "text"            # the player types text
# paste = "text"           # the paste keystroke, with that text on the clipboard
# pick_up = 0x80000060     # the player picks up that object in the host's own window (the
                           # inventory) and carries it on the pointer (immediate.md's "Drags")
# hold = [150, 150]        # the player presses the left button there (as `pointer` places it)
                           # and holds it: on a plugin's own window, a press a drag may start from
# drop = [150, 150]        # the player lets go of the left button there, dropping what the pointer
                           # carries: where a plugin's own window is drawn, that plugin's
                           # (`ui.dropped`), anywhere else the host's own drop takes it
# cancel_drag = true       # the player gives up what the pointer carries (Escape)

[[skill]]                  # a scripted world's skills the character holds untrained, for
id = 14                    # `character.train_skill`: each an id, a name and the skill credits
name = "Arcane Lore"       # training it costs
credits = 4

[expect]                   # every key optional; each compared exactly
status = "running"         # running, faulted, suspended, or absent (not loaded)
console = ["..."]          # what the plugin printed and the errors it met, in order
printed = ["..."]          # the lines the plugins printed to the chat (`chat.print`), in order: not
                           # the host's own, nor a plugin's console a host echoes there
printed_naming = [["...", "..."]]   # the shape of a line in its host's words: for each list, some
                           # printed line, a plugin's or the host's, names each of its words, in order
events = ["..."]           # what the host did with the plugins, in order (below)
hidden = ["..."]           # the incoming lines hidden, in order
sent = ["..."]             # the messages the plugins' actions sent, in order (below)
immediate = """..."""      # the plugins' own windows as kept (below)
copied = ["..."]           # what the plugins copied to the clipboard, in order
played = ["..."]           # the sounds the host was asked to play, in order: `game <id> <volume>`
                           # (`game 0x0A000001 0.5`) or `file <path> <volume>` (`file chime.wav 1`)
keys = ["..."]             # what was done with the client's keys: `captured <key>`, `cancelled`,
                           # `bind <target> <key>`, `unbind <target> <key>`; a command is
                           # `<plugin> /<line>`
ui = """..."""             # every window, as ui.md's text form, after `window <plugin> <id> open=<bool>`
                           # (then `size=<w>x<h>` for a size the player gave it, `minimized=true`
                           # for a window rolled up)
layout = """..."""         # every open window laid out, as ui.md's layout form, after
                           # `window <plugin> <id>`
moves = ["..."]            # what the character's body, the camera and the session were asked, in
                           # order (below)
bar = ["..."]              # the plugin bar, a line a button (below)
overlays = """..."""       # the marks in force, as overlays.md lists them
place = [42.2, 33.8]       # where the character ended, `[ns, ew]`, each within 0.01 of it
```

A case prints what it observed with `print`, so its expectations are the plugin's own words.

**When steps are taken.** A step is taken at its `after`, once the frames up to that time have run,
and a step's effect is seen by the plugins in a frame at that time or after it. Steps with the same
`after` are taken in the order the case lists them; what the server sends for them that falls due
together reaches the plugins in one frame, in that order (two `contract` steps at one time are one
frame's changes). A case with no scenario ends with its last step's frame. A `minimize` or `resize`
step works the window as the host keeps it, whether or not it is open, as the window's own button or
edge would; it does not open it, but a plugin that declares the window again in answer opens it, as
[ui.md](ui.md#opening-a-window) says of a window declared while answering the player.

**Loading a plugin later** (`load`, its argument the plugin's id: the case's own, or one of
`[host] also`, named by its manifest's `id`, or by its folder's name where it has none) is the
player installing it at that step's time, in the world: the fixture loads it as it loads a plugin
before the world (`plugin.load`, [the fixture](#the-fixture-over-the-plugin-connection)), as a
player-installed package. A plugin
a `load` step names is not loaded before the world; every other is, as always. A step naming no
plugin of the case, or one a step loads already, makes the case unsound. A plugin loaded so hears
what any plugin loaded in the world hears, and not the login it missed.

**Unloading a plugin** (`unload`, its argument the plugin's id) is the player unloading it with
the host's own command, as `/plugin unload <id>` does. The host carries it out at the start of the
next frame, before that frame's events, as [a plugin's life](guide/lifecycle-and-sandbox.md#unloading-and-reloading)
says: the plugin hears `plugin.unload` (its `on_unload` runs; a UtilityBelt script's
`game.OnScriptEnd` handlers run), and hears nothing after it. Then everything it started is
withdrawn: its queued actions are dropped; its movement stops and the run lock it set is let go;
an attack it started is cancelled while the client is still attacking (a `CancelAttack` is sent);
its pending pre-game operation and HTTPS requests go; its markers, drawing and the floor it set
under the world's light go; its stores are written; and its commands, windows, timers and VM go.
The host's events say `unloaded <id>`, and a case's own plugin unloaded is collected with the
status `absent`. The other plugins run on as they were.

**What a case needs** is named by where it comes from, so a host can tell what a case asks of it
without reading the case: `world.scripted`, `world.pregame`, `world.replay` or `world.any` for its
scenario (none for the host's frames alone); `world.scripted.<key>` for each key of a scripted world
besides its character and its objects, a `[scenario]` flag (`world.scripted.motions`) or a table
(`world.scripted.wall`); `input.<kind>` and `server.<kind>` for each kind of step the player and the
server take (`input.say`, `server.teleport`); `host.<key>` for each key of `[host]`, with `host.net`
and `host.bindings` for `[net]` and `[bindings]`; `outcome.moves` and `outcome.overlays` where it
expects `moves` or `overlays`, which a host on a real client may not record; and `plugin.process`
where its plugin is a package the host starts as a program of its own ([remote.md](remote.md)). The list is written
from the case, never by hand, and a case whose list is not what it reads is not sound.

**A case in any world** (`world = "any"`) holds wherever the host can put the character: in the
scripted world with nothing in it but the character, or in a live one, a real client on a real
server, in the fresh state [a live world](#a-live-world) describes, with at least `ground` meters (30 when
absent) of clear, level, open ground about. Either way the character starts facing north, so a case
may count on that (a walk east first turns to face 90). Its plugin works from where the character
stands and the way it faces, never from a place: it reads `game.player.position` and goes so far from it. So such a
case has no world's tables and no `[scenario]` key but `world`, `seconds` and `ground`, and it is not
sound where it has a server's step, expects a `place`, expects an overlay drawn at a place (`at=…N
…E`), or its Lua names a number that looks like a place (one with a decimal point, 10 or more). That
last is a guess: a line where such a number is not a place (a radius of 20.5 meters) ends
`-- not a place`, and is let be.

**A case's `since`** is the first API version whose text requires what it checks. It is never
older than the newest item its plugins name: the API's schema dates every operation, action, event,
capability and Lua function ([the reference](reference/README.md)), and the test kit holds each case
to it (items dated at or before the first release, 0.7, bound nothing). Where a case pins behavior
that came later than any item it names (an option, a rule, words the API came to define), its
`since` is the version that behavior arrived in, found from the case's history.

**Events** are what the host did with the plugins, one a line, `<kind> <plugin id>` and then what
more the kind says; the host's own words for them in the chat are its own, and no case expects them:

| event | when |
|---|---|
| `loaded <id>` | the plugin was loaded, or loaded again when the player enabled it, and runs |
| `unloaded <id>` | it was unloaded, or disabled |
| `reloaded <id>` | it was reloaded |
| `fault <id> <file>:<line>: <message>` | an entry of it raised an error: the error's first line as the engine gives it (`fault test.x main.lua:2: always`); a compiled plugin's names no file or line, `fault <id> <message>` ([wasm.md](wasm.md)) |
| `stopped_over_budget <id>` | an entry of it was stopped for running past its time budget |
| `suspended <id> <why>` | it was suspended: `faults` (too many errors within a minute), `budget` (stopped over its budget too often), `frame` (over its share of a frame too often) or `ended` (its engine can run it no more) |
| `hotkey_unclaimed <id> /<verb>` | a hotkey of it ran a command it has not claimed |
| `key_unclaimed <id> /<verb>` | a key the player gave one of its commands ran a command it has not claimed |

**The plugins' own windows as kept** are written `screen <width>x<height> scale=<scale>`, then for
each plugin with a frame or textures `plugin <id>`, its textures (`texture <id> <width>x<height>`),
each window of its last frame (`window <id> rect=<x>,<y>,<w>,<h> captures=<pointer,keyboard,text
or none> cursor=<shape>`, and `text_rect=…` when it says), each list under it (`list vertices=<n>
indices=<n>`) and each command under that (`command clip=<l>,<t>,<r>,<b> texture=<id>
first=<n> count=<n> base=<n>`), and `focus <window>` while one of its windows has the focus.

**A scripted world** is a character in the world with a main pack, the objects the case lists,
and a server that answers the client the way a server does, a tenth of a second later: an
appraisal with the object's listed properties, a move into a container with the item's new place,
a use with its acknowledgement (after the contents, when the object is a container, or its wares,
when it is a vendor), a use on a target and a cast with their acknowledgement, a wield with the item
worn where it was asked to go, and a give with the item gone into what it was given to. A give to
an object the world does not hold (never listed, or removed) is refused as a server refuses it: the
server says `Target not found!` (`Communication_TransientString`, `0x02EB`) and that the item's
move failed (`Character_ServerSaysAttemptFailed`, `0x00A0`, the item and no reason), and the item
stays where it was. An attack's swing is answered a second after it goes. Anything else it leaves
unanswered.

The character's main pack holds 102 items and 7 packs, and a container the case lists holds 120
items. A creature the case lists is a monster the character can attack, unless it is `player = true`
(another player's character) or a vendor; a vendor and a door stand where they are, and a corpse
is a container that opens when used, none of them taken up by a use. The character starts with no
pyreals (its integer property 20). A vendor used shows its wares: each object in it at its value
times the vendor's `sell_rate`, as many as its `stock` (without end when absent), and, where the
vendor takes an item as payment, that item and how many of it the pack holds. A buy leaves out the
rows past their stock; where the character can pay for the rest, it takes the price (in pyreals, or
from the stacks of the payment item in the pack), lowers the stock, and puts each row into the pack:
an item that stacks (`max_stack` over 1) as one stack of the count, any other as one item each; a
buy the character cannot pay for changes nothing. A sale pays each item's value in pyreals and takes the items. Either way the
vendor's wares come again with the use's acknowledgement.

**Sent messages** are written one a line, in the order the client sent them. Ids, a wield's slot
and a question's context are in lower-case hexadecimal with `0x` and no leading zeros
(`0x80000011`, `0x100000`); every other number is decimal. A message is written so:

| message | line |
|---|---|
| an appraisal | `appraise <id>` |
| a use (`act.use`; UtilityBelt's `ObjectUse` with no target) | `use <id>` |
| a use on a target (`act.use_on`; `ObjectUse` with a target, `ObjectApply`) | `use_with_target <item> <target>` |
| a move into a container | `put_item_in_container <item> <container> <slot>`, the slot the place in the container as the message counts it, from 0 (`items.move`'s slot 1 is 0) |
| a wield | `wield <item> <slot>`, the slot the place on the body it goes to, as its mask (`wield 0x80000021 0x100000`) |
| a give | `give <item> <target> <count>` (`give 0x80000011 0x80000099 1`) |
| a cast | `cast <spell>` for an untargeted cast, `cast <spell> <target>` for a targeted one |
| a melee attack | `melee_attack <target>` |
| a buy | `vendor_buy <vendor> <item>x<count> …`, each item of the list |
| a sale | `vendor_sell <vendor> <item> …` |
| an item added to a trade | `trade_add <item>` |
| a trade accepted | `trade_accept` |
| a line said | `talk <text>` |
| a chat emote | `emote <text>`, the text after the command (`/e waves 1` is `emote waves 1`) |
| a tell | `tell <name>: <text>`; one to an object by its id, `tell <object>: <text>` (`tell 0x80000051: hello`) |
| a fellowship invitation | `fellowship_recruit <target>` |
| the fellows' vitals asked for, or no more | `fellowship_updates on`, `fellowship_updates off` |
| a recipe query | `recipe_query <request> <item> …` |
| a shortcut set or cleared | `add_shortcut <slot> <object>`, `remove_shortcut <slot>` |
| a contract abandoned | `abandon_contract <contract>` |
| a skill trained | `train_skill <skill> <credits>` |
| an answer to the server's question | `confirm <type> <context> yes` or `… no` |
| any other | its name as the protocol names it, without its group (`Inventory_DropItem` is `DropItem`) |

An action the client refuses itself (`refused by the client`, [actions.md](actions.md)) sends
nothing, so it writes no line.

**Moves** are what the character's body, the camera and the session were asked, one a line, in the
order they were asked; in one frame the body's first, then the session's, then the camera's, then
what a journey the host carries out did:

| line | what was asked |
|---|---|
| `face <heading>` | a turn to a heading, in whole degrees clockwise from north (`face 90`) |
| `autorun on`, `autorun off` | the run lock set, or let go |
| `hold <control>`, `let go <control>` | a movement control pressed, or let go: `forward`, `backward`, `strafe_left`, `strafe_right`, `turn_left`, `turn_right`, `walk` or `jump` |
| `leap <charge> s <way>` | after `let go jump`, the leap it made: the seconds the jump charged, to one decimal and at most 1, then the movement controls held (of `forward`, `backward`, `strafe_left` and `strafe_right`, in that order, a space between) or `up` with none (`leap 0.5 s forward strafe_left`, `leap 0.0 s up`) |
| `put down jump` | a jump still charging put down without a leap |
| `press camera <control>`, `let go camera <control>` | a camera control pressed, or let go: `default`, `turn_left`, `turn_right`, `raise`, `lower`, `closer`, `farther` or `first_person` |
| `travel portal <name>` | a journey reached a portal and used it, by the portal's name |
| `travel arrived`, `travel failed <reason>` | a journey ended, at its goal or failing with the reason its `nav.journey` failure gives ([nav](nav.md#journeys)) |
| `log_on <name>`, `log_off`, `quit` | the session asked to enter the world as that character, to log off, or to quit |
| `notice <plugin>: <text>` | the notice the character screen shows after a `log_off` of the same frame: the plugin's name as the host shows it, and the text |

**The plugin bar** is written a line a button, in the bar's order (the plugins' order of loading):
the plugin's id, what the bar shows of it (`running`, `paused`, `idle` or `error`) and whether its
main window is open (`open` or `closed`), a tab between each (`conformance.bar`, a tab, `paused`, a tab, `open`).

**Where the character ended** (`place`) is its map coordinates, `[ns, ew]`, negative to the south
and west; a case's `place` holds it to within 0.01 of each, and a character not in the world, or
indoors, has none (the outcome's `place` is null).

## The runner

The runner reads the cases, plays each through a host's **fixture**, and checks what came out; a
host writes only its fixture, so every host's results mean the same. A fixture does, in the host's
own way:

1. **begin** a case: the host configured as `[host]`, `[net]` and `[bindings]` say, its plugins
   at the case's time budget;
2. **load** the case's plugin from its folder, then each of `[host] also`, before the world (but
   one a `load` step names, which waits for that step), so that it hears the login (a case grants
   nothing: every plugin may do what each permission covers);
3. **set the scenario up**: enter the scripted world, show the scripted pre-game, or replay the
   recorded session's login and enter the world; nothing for the host's frames alone; for a case
   in any world, the scripted world with nothing in it where the host has one, or else a live
   world;
4. **advance** its frames to each step's time, then **take** the step, the player's
   (`input.<kind>`) or the server's (`server.<kind>`), and advance to the case's end;
5. **collect** the status and the console of the case's plugin, the lines printed and hidden,
   the events, the messages sent, the windows, the markers, the movements and session
   operations asked for, the keys, the sounds and where the character ended;
6. **end** the case, dropping its plugins, stores, world and windows.

A fixture that cannot do something a case needs says so, and the case is left out for what the
fixture lacks, naming it.

A host in Rust may hand the runner its fixture in the runner's own process: the test kit runs every
case so, with its plugin driver as the fixture. Every other host serves its fixture over [the plugin
connection](remote.md): the runner is a plugin that connects of its own accord, with the mode
`fixture`, and drives the host from a process of its own (the `dereth-plugin-conformance` command):

```text
dereth-plugin-conformance run [options] -- <host command, one argument {endpoint}>
dereth-plugin-conformance run [options] --host-endpoint <endpoint file>
dereth-plugin-conformance list [--cases <folder>] [--profile <a,b>]
dereth-plugin-conformance check <report.json> [--cases <folder>] [--claims <claims.toml>]
```

- **The runner starts the host** (`-- <command>`): it puts the path of a new endpoint file, in a
  folder of its own, where the command says `{endpoint}`; the host, started for conformance,
  listens and writes the file, and the runner reads it and connects. With `--fresh-host` the host is
  started anew for each case, so nothing one case leaves reaches the next.
- **The host is running already** (`--host-endpoint <file>`): it was started for conformance with
  its endpoint file there, and the runner connects.

`run` also takes `--cases <folder>` (the cases' folder: `docs/plugins/conformance` where the working
folder has one, else the tree's the runner was built from), `--profile a,b` (the profiles to run;
those the host claims when absent), `--case <profile/name>` or `--case <profile/*>` (again for
more), `--out <report.json>`, `--summary <file>` (the summary is printed too), `--hang-limit
<seconds>` (how long an answer is waited for, 600 by default: a guard against a host that hangs,
never what decides a case) and `--claims <file>` (the host's claims, [below](#a-hosts-claims)). It
exits 0 when the run passes, 1 when it does not, and 2 for a mistake in the command. `list` prints
each case with its `since` and its needs, or what makes it unsound. `check` reads a published report
back and checks it, running nothing.

`cargo xtask plugin-conformance [--host headless|desktop] [--live] [--window] [options]` builds the
runner and a client and runs the one against the other ([Dereth's hosts](#dereths-hosts)), its other
options going to `run`: the headless client by default; the desktop client drawing to no window
(`--window` in one); with `--live`, connected to an Empyrean of its own on the loopback.

### The fixture over the plugin connection

The connection is [the plugin connection](remote.md#the-connection): loopback TCP, owner-only, its
frames and their limits. The runner connects as a plugin does, proving the host's token, and says
`hello` with the mode `fixture` and no manifest:

```json
{ "t": "hello", "protocol": [1], "token": "…", "mode": "fixture" }
{ "t": "welcome", "protocol": 1, "mode": "fixture" }
```

**A host offers this only when started for it.** A fixture types lines and clicks things as the
player; a host in a player's own session refuses the hello (`refused`, saying it was not started for
conformance), as it refuses a connection that does not prove its token. A host started for
conformance welcomes the first runner alone, and refuses another while it serves one.

After the `welcome` the runner asks and the host answers, one frame each, in order. An answer is
`{ "t": "ok", … }` with what the op answers, `{ "t": "unsupported", "what": "<need>" }` (the case is
left out, naming it, and the host's verdict on its profile is *incomplete*), or `{ "t": "failed",
"why": "…" }` (the case is an error, not a failure). The runner says `{ "t": "bye" }` when it is
done, which has no answer, and closes the connection.

**A host it cannot set up is unsupported.** A fixture that cannot honor a key of a case's `[host]`
(one it does not know, or one asking for what the host does not have, as `retail_ui = true` on a
host that does not draw the game's panels), or its `[net]` or `[bindings]`, answers `case.begin`
with `unsupported`, `what` naming it as a case's needs do: `host.<key>` (`host.retail_ui`),
`host.net` or `host.bindings`. The case is then left out for what the fixture lacks, never run on a
host that is not the one it asks for.

| op (`t`) | what it carries | `ok` answers | what the host does |
|---|---|---|---|
| `describe` | | the host's description (below) | once, first |
| `case.begin` | `case` (`profile/name`), `budget` (`unhurried` or `host`), `host` (the case's `[host]`, `{}` with none), `net` (each URL of `[net]` and its answer's body, bytes), `bindings` (`[bindings]`, or null) | | drops what the last case left and sets its host up so |
| `plugin.load` | `name` (the package's folder's name: a script with no manifest is named by it), `files` (each file's path in the package, with `/` between folders, and its bytes) | `id`, the plugin's | loads the package as a player-installed one: the case's own first, then each of `[host] also`, before the world; one a case's `load` step names at that step's time instead, in the world |
| `world.scripted` | `world`: the case's `[scenario]` keys but `world`, `session`, `seconds` and `pregame`, its `character` (`"Tester"` when it names none), and its world's tables, each a list of objects; for a case in any world, `{ "character": "Tester" }` alone | | enters the [scripted world](#the-scripted-world) |
| `world.pregame` | `pregame` (`characters`, `still_in_world`) and `world`, as above | | shows the character list; the plugin logs on (the fixture never does), and then enters `world` |
| `world.replay` | `session` (a recorded session's name) and `character` (or null) | | replays the recording's login and enters the world |
| `world.live` | `ground`: meters (30 for a case that names none) | | puts the character in a [live world](#a-live-world) |
| `advance` | `to`: seconds after entering the world (after loading, with no world) | | runs its frames until then: on its own virtual clock, as fast as they go, or on a real client's, waiting |
| `input` | `step`: `{ after, kind, args }`, `args` the step's table without `after` | | takes the player's step |
| `server` | `step`, as `input` | | takes its scripted server's step |
| `collect` | `plugin`: the case's own | `outcome` (below) | |
| `case.end` | | | drops the case's plugins, stores, world and windows |

Bytes are attachments of the frame, as in every frame of the connection. An op the host does not
know it answers `unsupported`, naming it (`the op <name>`). The runner reads nothing else of an `ok`;
it reads a field of the outcome that is missing, or not of its type, as empty (an empty text or
list, or null), and refuses an event of a kind this page does not name, and a printed line with no
`by`.

**The outcome** is `{ status, console, printed, events, hidden, sent, moves, bar, copied, keys,
played, overlays, ui, layout, immediate, place }`: `printed` a list of `{ by, text }`, `by` a
plugin's id or `"host"`; `events` a list of `{ kind, plugin, detail }`, as [events](#a-case) are
named, `detail` text or absent; `place` `[ns, ew]` or null; each of the others a list of lines or a
text, as a case's expectations write them.

**The host's description** is `{ host, version, api, game, profiles, capabilities, extensions,
needs, clock }`: its name and version, the API version it implements (`"0.19"`), its game, the
profiles it claims, the capabilities it offers by name, the extensions it offers with their
versions (none of Dereth's hosts offers any), what its fixture can do, as a case's header names its
needs (a need ending in `*` covers every one it begins, `input.*`), and the clock its frames run on:
`virtual` (its own, which `advance` runs as fast as the frames go, the same on any machine; when
absent) or `real` (a real client's, which `advance` waits on). A fixture that enters a live world
says `world.live`; one that keeps the client's movement or the plugins' drawing for the outcome says
`outcome.moves` or `outcome.overlays`.

### A live world

A live world is a real client on a real server. A case in any world runs there where the host has
no scripted world; the runner says `world.live` with the clear ground the case needs, and the
fixture puts the character in a fresh state before the case: in the world, standing on clear, level,
open ground at least that far about, facing north (heading 0, as the scripted character starts), in
peace mode, with nothing selected, in no fight, no fellowship and no trade, with no vendor or panel
open, and with the character's options as the fixture found them at its start. How it gets there (a
known clear spot, an admin command on its own server to move or reset the character) is the host's
business. A fixture that cannot answers `unsupported`, and the case is left out for it.

### Which cases run

Each case of a profile the host claims (or that `--profile` names) runs unless, the first that
applies deciding:

1. its `since` is newer than the host's `api`: skipped, *newer than the host*;
2. its `until` is older: skipped, *retired*;
3. it is for another game: skipped;
4. its plugin requires a capability the host does not offer: skipped, *not offered:
   \<capability\>*, whatever the fixture can do; unless what the case expects is that refusal
   (`status = "absent"`) or it sets up what its host offers itself (with `api`, `extensions`,
   `later`, `audio` or `retail_ui` in its `[host]`), when the next rule decides. Its other `[host]`
   keys (`also`, `policy`, `store_quota` and the rest) set up nothing the host offers, and do not
   let it past;
5. it expects that refusal, and the host offers every capability its plugin requires: skipped,
   *offered: \<capabilities\>, whose lack the case is about*;
6. it needs what the fixture does not say it can do: left out, *the fixture lacks* it (`world.any`
   is met by `world.scripted` or `world.live`).

So a case for a capability the host does not offer is *not offered* on it, never *lacking*, even
where its fixture could not have played it either.

### The report

`--out` writes the report as JSON: the runner's version, the cases' folder (`path` and a `hash` of
every file in it), the host's description, a record per case (`case`, `profile`, `since`, `needs`,
the `world` it ran in, `result`: `pass`, `fail`, `error` or `skip`, its `reason` and its `diffs`,
and the seconds it took by the wall clock, which decide nothing), and a record per profile: its
cases, how many passed, failed, were errors, were skipped and were left out for what the fixture
lacks, and its verdict.

A profile the host claims **passes** when every case it ran passed and none was left out for what
the fixture lacks; it **fails** when one failed or was an error; it is **incomplete** when none
failed but the fixture lacks what some case needs, so a host cannot pass a profile by leaving out
its hard parts. A profile it does not claim is **not claimed**, and one it claims that the run left
out (`--profile`, or a `--case` naming none of its cases) is **not run**. The run passes when every
profile the host claims and the run ran passes. A case *not offered* counts as skipped, not as
lacking, so a profile can pass without it, and a host's claim of that profile holds with it only
where its claims list it with that reason.

`check report.json` holds a published report to the cases, running nothing: the folder's hash is
the report's (a case file changed since is caught); every case of each profile it ran is in it
once, with the header the folder gives it now and the world the host's description gives it; each
case the host's description selects out (by the rules above) is skipped for that reason, and no
other is skipped for a reason of its own; and each profile's counts and verdict are what its cases
add up to.

### A host's claims

A host's claims are a file it keeps with itself:

```toml
host = "dereth-testkit"         # the host, as it describes itself
api = "0.19"                    # the API version it claims at
profiles = ["core", "ui"]       # the profiles it passes
lacks = ["world.scripted"]      # what its fixture lacks, as a case's needs name it (none when absent)
[[skip]]                        # a case of them it may skip, and why, as the run says
case = "core/net"
reason = "not offered: net.http"
```

A report backs them when the host described itself as that host at that version, claiming exactly
those profiles; each passes, or is incomplete only for what `lacks` names; each need `lacks` names
left some case of them out; and its skips in them are exactly those listed, for those reasons. A
claimed profile that fails or was not run, one left incomplete for a need `lacks` does not name, a
need named that left nothing out, a skip not listed, or a listed skip that did not happen, is a claim
the report does not back: `run --claims` and `check --claims` say so, and fail. With claims, `run`
passes when the report backs them and every profile run that they do not claim passes whole; the
report still calls a profile incomplete, so what a host lacks stays in sight.

## The scripted world

A scripted world's character starts standing at 42.2N 33.8E, facing north (heading 0); its
objects stand where their places say (`place = { ns, ew }`), and a teleport step moves the character.
The scripted body is the fixture's own, not the client's physics: it carries out a movement as the
character's body would, simplified, and a case's `place` holds it to within 0.01 of each map
coordinate. It turns at 180° a second, to a heading asked for or while a turn is held. While the run
lock is on it runs straight ahead at 4 metres a second, or walks at 1.25 with the walk control held.
Forward held runs it at 4 (walks at 1.25 with walk held); backward, and either strafe alone, move it
at 1.25; forward or backward held with a strafe moves it halfway between the two (45° off its
heading, or 135° backward), at the forward or backward pace. While a jump charges it stands; let
go, it leaps 1 metre and 3 more at a full charge (a charge counts up to a second), at once, the
way the movement controls held say, or straight up, going nowhere, with none held. A case's `[[wall]]`s (each
`from` and `to`, `[ns, ew]`) stand on the ground: one stops the character, blocks a line of sight
across it, and a walking route goes round its ends; a closed door blocks a line of sight too. A
case's `[[ledge]]`s (each `from` and `to`, and its `height`) stand on the ground too: a straight walk
across one drops off it, and no walking route takes one. A `[[wall]]` with a `height` stands that
high: a line of sight, a ray or a shot passes over it. A case's `[[ceiling]]`s (each `from` and `to`,
two corners, and a `height`) are level rectangles a ray or a shot meets and nothing else does. A
case's `[[room]]`s (each `from` and `to`, two corners, a `floor` height, 0 when absent, and the `cell`
it is, if any) are what `nav.rooms` answers: the rooms joined to the one the place is in, and a way
in each edge two rooms share, or that no other room shares (out to the land), less the walls lying
along it, its widest gap; a closed door within a metre of a way's middle stands in it, and floors
more than a metre apart make it a drop from the higher. A case's `[[portal]]`s are the portals the
world's store knows (each a `name`, a `class`, where it stands, `at`, `[ns, ew]`, where it sends,
`to`, a place, its `source`, `hint` when absent, `learned` or `published`, and `refuses = true` for
one that refuses the character), and its `[[place]]`s the places the client has learned (each a
`kind`, `lifestone`, `portal`, `vendor`, `npc` or `house`, a `name`, where it stands, `at`,
`[ns, ew]`, and its `source`, `learned` when absent, or `published`). Either may stand for many
alike: with `count`, it is that many, the nth named `<name> <n>` and standing `step` (`[ns, ew]`)
on from the one before; the runner hands the fixture each of them. A case's `[[recall]]`s are the
recalls a journey may take (each its `recall`, `lifestone` when absent or `marketplace`, and `to`,
where it sends). The scripted world's ground is flat, at height 0. A scripted pre-game
(`[scenario.pregame]`) is an account's character list, its ids counting from `0x50000001` in the
list's order; entering the world as one of them enters the scripted world as that character a tenth
of a second after the plugin asks (the phase `entering` meanwhile), and a character listed
`still_in_world` is refused once as the server refuses it (`character_in_world`), the list coming
back as long after. Logging off brings the character list back a tenth of a second after it is asked
for; until then the phase is still `in_world` and the context `world`, and there is no phase of its
own for logging off. With `[host] retail_ui = true` the scripted interface has every page of
[ui.md](ui.md)'s list but `help` (for which `retail_ui.open` answers false), each closed at the
start. `[net]` answers HTTPS requests from files in the case's folder, and a
request for a URL it does not list fails; `[host]`
may give the world's published `policy_document`. The scripted world
has a small spell table (a few self buffs, a buff for another, a debuff and a bolt), so casting
is tested with no game data; each of its spells has an icon of its own. A case's `[[spell]]`s add
spells to it: each an `id`, a `name`, a `school` (1 when absent) and whether the character knows
it (`known`, not when absent). With `[scenario] motions = true` the character's body plays what
the server answers it with, simplified: a change of stance for 0.8 seconds from the server's
answer, and an item taken from the world as a stoop of 0.75 seconds at peace (1.3 in a stance) to
the item's arrival, then a rise as long; with it absent the body is always settled.

With `[scenario] ambient = 0xRRGGBB` the scripted world is drawn with that ambient light: from each
frame on, with the floor the host asked for at the frame before under it (each channel the brighter
of the two), as a client that draws the world draws the floor from the next frame. With it absent no
world is drawn, and `game.light()` answers nil.

The scripted world's contract table is empty unless a case gives one: each `[[contract]]` an `id`,
a `name`, a `description`, a step's words (`progress`, `%d` the step), who starts it and who ends
it (`start`, `finish`), where each stands and where the quest is (`start_at`, `finish_at`,
`area_at`, each a place: `{ ns, ew }` outdoors or `{ cell }`), and whether it can be done again
(`repeats`) and has a timer of its own (`timed`). `[scenario] contracts` are the contracts the
server sends after the character enters the world, each `{ id, stage }` with `done_in` (its own
timer) and `repeats_in` (until it can be done again) in seconds, none running when absent. A step
`contract = { id, stage, ... }` is the server sending one again, and `contract = { id, remove =
true }` its taking one away. The server answers an abandon of a contract it sent by taking it
away; a sent abandon is written `abandon_contract <id>`, the contract's number in decimal.

`[scenario] myquests` is the server's answer to `@myquests`: its lines, of the default kind,
`myquests_gap` seconds apart (0 when absent); a step `myquests = [...]` changes it from then on. The
server answers the commands it is sent one after another, each answer whole before the next.
`unknown_commands` is how it answers a command it does not have: `"named"` (`Unknown command:
<name>`, the default with `myquests`), `"bare"` (`Unknown command!`) or `"silent"` (the default
without). A line sent is written `talk <line>`.

The test kit's fixture replays the recordings through its own session and game model with no game
data files and no display, stepping the host 30 times a second; what the plugins ask for goes
through the client's own interaction step, as a click in the interface would.

A case's outcome never turns on how fast the machine runs it. Time is the runner's: a fixture
steps its host's frames on a virtual clock up to each time it is given. The test kit's fixture gives
each
entry into a plugin's VM ten seconds, far past what any case's plugin takes, and counts no time
against a plugin's share of a frame; only a case whose header says `budget = "host"`
(`core/budget`, about the time budget itself) runs at the host's own budget of 4 ms an entry, and
lasts long enough for the plugin to wait out the most frames a host may take from it for each entry.
Another host's fixture should do the same.

## Dereth's hosts

| host | its fixture | the profiles it claims |
|---|---|---|
| the test kit's driver (`dereth-testkit`) | in the runner's own process: the scripted world, the scripted pre-game and the recorded sessions, every step, and every key of `[host]`, on a virtual clock | every profile, passing each ([`dereth/testkit/conformance-claims.toml`](../../dereth/testkit/conformance-claims.toml)); the test kit's tests run the whole suite through the runner so, and assert each case where its behavior is registered |
| the headless client (`dereth-headless --conformance <endpoint file>`) | over the plugin connection: a client of its own for each case, on the host's frames alone or in a recorded session it replays, with the player's chat lines and their input on the plugins' windows and the plugin bar, on its own virtual clock | Core and UI, incomplete: their cases in a scripted world, and the host keys it does not set up, are what it lacks, as its claims say ([`dereth/headless/conformance-claims.toml`](../../dereth/headless/conformance-claims.toml)); every case it plays passes. It proves the connection's path; `cargo xtask plugin-conformance` runs it with those claims |
| the desktop client (`dereth-client --conformance <endpoint file>`) | over the plugin connection: a plugin host of its own for each case, made as the client makes its own but keeping nothing on disk, on the client's frames alone, with the player's chat lines and their input on the plugins' windows, the plugin bar and the windows of their own drawing, on the client's own clock (`real`) | Core, UI and Immediate UI, incomplete: their cases in a world, and the host keys it does not set up, are what it lacks, as its claims say ([`dereth/client/conformance-claims.toml`](../../dereth/client/conformance-claims.toml)); every case it plays passes. It offers the game's own panels, so `core/refused`, about a plugin refused for lacking them, is skipped there |
| the desktop client connected to a server (`dereth-client --conformance <endpoint file> -h <server> -a <account> ...`, as a character an administrator plays) | the same, and a case in any world in the live one: the character made ready before the case at a clear spot by the server's administrator command, what the last case left undone, facing north, and the client's own steering kept for `moves` | Core, UI, Immediate UI, Navigation, Automation and Overlay, incomplete: their cases in a scripted world, and the host keys it does not set up, are what it lacks, as its claims say ([`dereth/client/conformance-claims-live.toml`](../../dereth/client/conformance-claims-live.toml)); every case it plays passes. `cargo xtask plugin-conformance --host desktop --live` runs it against an Empyrean of its own on the loopback |
| the retail host (`dereth-retail-start --test --conformance <endpoint file> <client> …`) | over the plugin connection, inside acclient 00.00.11.6096: a plugin host of its own for each case, on the client's frames alone or in the live world (the character sent to a clear spot by its server's administrator command, facing north, with what the last case left undone), with the player's chat lines, movement keys and input on the plugins' windows, the movements it carried out kept for the outcome, on the client's own clock (`real`) | Core, UI, Nav, Automation and Overlay, as its live runs pass them, incomplete: their cases in a scripted world or a recorded session, the server's scripted steps, and the host keys it does not set up are what it lacks, as its claims say ([`dereth/plugin-host/retail/conformance-claims.toml`](../../dereth/plugin-host/retail/conformance-claims.toml)); every case it plays passes. A record of the game's data still being read for a case's frames of asking is among them: on the client's own clock a record is not pending for exactly the frames a case counts |

The test kit also runs every case on its driver without the capabilities that need the game drawn,
as a host that draws nothing offers it: every Core case passes there.
