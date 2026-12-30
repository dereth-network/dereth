# Dereth plugins: the specification (0.19)

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A **plugin** is a package of Lua scripts (or a compiled WebAssembly component, [wasm.md](wasm.md))
that a client loads to add to the game: a meter, a log, a timer, a window of its own, a looter. This
document and its companions are the plugin interface: what a package holds, what a plugin may do,
what it hears, what it reads and what it can show.

Every Dereth client runs the same plugin API: the desktop client, the browser client, the headless
client and the retail client ([Dereth's hosts](#dereths-hosts)). Each says which capabilities it
backs, and a plugin reads that rather than assuming.

**The API version is `0.19`.** A plugin written for `0.1` to `0.18` runs unchanged. From 0.7 on, a
minor version only adds; only a major removes or changes anything, and 1.0 will run every 0.x
plugin. A plugin written for a newer API is refused, and the player is told why
([API versions](manifest.md#api-versions)).

A plugin loads only while it is ticked in the plugin panel (`/plugin`): the ones the player
installs or adds through the launcher start ticked, and the others wait for the player. Its
windows and HUDs open only when the player asks ([ui.md](ui.md#opening-a-window)).
`/plugin enable <id>` and `/plugin disable <id>` work on a plugin the client found: one the
launcher offers starts enabled, and any other is listed `disabled` until enabled
([install-and-update](guide/install-and-update.md)). A plugin named to load (`--plugins`) is
enabled again after a fault, but not disabled.

While a plugin runs, the desktop client runs at least thirty frames a second, even in the
background where its window draws about ten: the frames between run the network, the world and
the plugins without drawing. The headless client runs thirty a second too. Left to run, it steps
ten times a second while its character stands about and no plugin acts, and sixty times while a
plugin runs in a process of its own.

To write a plugin, start with [the guide](guide/README.md): getting started in Lua and in
WebAssembly, a plugin's lifecycle and sandbox, installing and updating, publishing, and each
sample walked through. To look something up, [the reference](reference/README.md) lists every
operation, permission, capability, UI node and limit, generated from the code.

| document | what it covers |
|---|---|
| [manifest.md](manifest.md) | `plugin.toml`: a package's identity, entry file, permissions and capabilities, and API versions |
| [changes.md](changes.md) | what each API version added and changed |
| [packages.md](packages.md) | folders and zips, a release's hash, installing from a source in the launcher and the browser client, the `dereth-plugin` tool |
| [sources.md](sources.md) | plugin sources: `plugins.json`, a list of plugins at their latest release, and how a release is checked |
| [permissions.md](permissions.md) | what a plugin may do, a file the player picks, gestures and automation |
| [events.md](events.md) | what a plugin hears, and in what order |
| [api.md](api.md) | the Lua functions: reading the game, chat, commands, tasks, the stores, actions, loot profiles |
| [actions.md](actions.md) | every action: what it sends, what ends it, its timeout and its domain |
| [ui.md](ui.md) | declared windows and HUDs: the node types, their properties and their events, and how each of Dereth's interfaces draws them |
| [immediate.md](immediate.md) | windows of the plugin's own drawing: its frames of triangles, their textures and their limits |
| [overlays.md](overlays.md) | markers in the world, on the radar and the map, the arrow, shapes and floating text in the world, and nametags |
| [messages.md](messages.md) | the read-only message stream: each message received or sent, decoded |
| [audio.md](audio.md) | sounds: one of the game's own or a file of the package, played once at a volume |
| [services.md](services.md) | services one plugin offers the others in the same client, and the status board |
| [nav.md](nav.md) | places, moving the character, and routes (`dereth.nav`, VTank `.nav` files) |
| [pregame.md](pregame.md) | the character list, entering the world, logging off, and why an entry failed |
| [peers.md](peers.md) | the player's other clients on the machine, and HTTPS to listed domains |
| [policy.md](policy.md) | a world's plugin policy |
| [automation.md](automation.md) | combat actions, the player-killer and parity rules, and metas (`dereth.meta`) |
| [ubscript.md](ubscript.md) | scripts written for UtilityBelt's scripting, run as they are: its script API, HUDs and ImGui, and what it answers |
| [ubscript-messages.md](ubscript-messages.md) | the messages and fields of the message stream the UtilityBelt library reads |
| [wasm.md](wasm.md) | compiled plugins: WebAssembly components against [`wit/dereth-plugin.wit`](wit/dereth-plugin.wit), generated with [`dereth.d.luau`](dereth.d.luau) from the API's schema, and building one |
| [remote.md](remote.md) | plugins in their own process, in any language: the messages, the two modes, the local socket, and what Dereth's clients offer over it |
| [audit.md](audit.md) | the answer to a server that asks which plugins are running |
| [auberean.md](auberean.md) | plugins for Auberean, the Asheron's Call 2 client: what they hear of the game and ask of it |
| [parity.md](parity.md) | Dereth's samples beside the plugins players know, feature by feature |
| [THIRD-PARTY.md](THIRD-PARTY.md) | the third-party code in Dereth's plugin host and its samples |
| [guide/](guide/README.md) | the guide: getting started in Lua and WebAssembly, lifecycle and sandbox, install and update, publishing, running the samples, each sample walked through |
| [reference/](reference/README.md) | the reference, generated from the code: operations, permissions, capabilities, UI nodes, limits |
| [conformance.md](conformance.md) | the conformance cases: what a case holds, the scripted world, and the runner that plays them through any host's fixture, in its own process or over the plugin connection, and reports the profiles a host passes |
| [conformance/](conformance/) | Dereth's plugin test cases: each a test plugin and what it must produce |

## A plugin in one page

```lua
-- main.lua
local earned = 0
local win = ui.window{ id = "main", title = "XP",
  ui.label{ id = "earned", text = "0" },
  ui.button{ id = "reset", text = "Reset" },
}
on("character.xp", function(e)
  earned = earned + e.gained
  win:get("earned").text = tostring(earned)
end)
on("ui.clicked", function(e)
  if e.id == "reset" then earned = 0; win:get("earned").text = "0" end
end)
commands.add("xp", "shows the experience earned", function()
  chat.print("Earned " .. earned .. " this session.")
end)
```

```toml
# plugin.toml
id = "example.xp"
name = "XP"
version = "1.0.0"
api = "0.1"
```

Larger working plugins to read are Dereth's samples (an XP meter, a looter driven by a loot
profile, a navigator, a buffbot, an unattended macro in the manner of VTank and more), each walked
through in [the guide](guide/samples/README.md).

## How a plugin runs

**Lifecycle.** A host finds packages, checks each manifest (its API version against the host's,
its required host capabilities against what the host offers), makes a fresh sandboxed VM for it and runs its entry file. The entry file's top level registers handlers and
declares windows. A plugin is unloaded by running its global `on_unload` function (if it defines
one), writing its store, and dropping its windows, timers, commands and VM. A reload unloads and
loads again; what `on_unload` returned is handed to the new instance's `on_reload`.

**Where it runs.** A plugin is active only in the parts of the session its manifest names in
`contexts`: `world` (the default), `pregame` (the login and character screens) and `chargen`
(character creation). Outside them it hears only the session's comings and goings, its timers
wait, its windows are hidden, and the host lets go of the character for it; it hears
`context.begin` and `context.end` as it becomes active and stops being so. See
[events](events.md#where-a-plugin-runs).

**One point in the frame.** Plugins run on the client's own thread, once per frame, after the
frame's messages from the server have been applied and before the interface's own frame. A plugin
always sees a game state consistent with the events it is handed, and what it changes in its
windows is drawn in the same frame.

**Order.** Events are delivered in the order the client applied the messages behind them, so a
replayed recording yields the same events in the same order. This is what lets Dereth's plugin
tests replay a recorded session and check what a plugin heard and did.

**Faults.** A failing handler is told in the chat, its first line under the plugin's name, and
written whole, with its traceback, to the client's log; the other handlers of the same event still
run. Each entry into a plugin (loading it, or delivering one
event) has a time budget, 4 ms by default, and a VM has a memory cap, 64 MiB by default. The
time is the entry's, the host's answers to its calls included (a search, a pattern matched, a file
written). An entry reads what is left of its budget with `task.budget_left()`
([api.md](api.md#tasks)), a compiled plugin with `task-budget-left` ([wasm.md](wasm.md)), and long
work yields when it runs low (`task.checkpoint()`). An entry past its budget is not stopped: it
runs to its end, and its time comes out of the plugin's share of the frames after (below), so a
plugin that is sometimes slow makes a slow frame now and then and is never turned off for it.
An entry is stopped only at its **stop**, the larger of its budget and 100 ms, the guard against a
plugin that never returns (a Lua script is told where it was, and has a millisecond to handle the
error. A caught stop still counts). On Windows, macOS and Linux, Dereth checks
an apparent Lua overrun against the game thread's CPU time. A pause of at least
20 ms outside host calls can move the stop once per entry. The plugin log reports
the pause. The elapsed time still counts toward `task.budget_left()` and the
plugin's share of the frame. Loading a plugin (its entry
file's top level) has twenty-five entries' budgets, and so has the entry telling it it is active
(`context.begin`), where it sets itself up for that part of the session; neither is held to the
plugin's share of the frame, and compiling its own source is not counted.
A plugin's entries in one frame together have a share of the frame, two entries' budgets, and all
plugins' together three: past either, the events still due for a plugin wait, in order, for the
next frame. Time a plugin spends past its share is carried into the frames after, up to 64 frames'
shares: its events wait until it has paid it back. Long work the host's libraries carry on between their pieces (see
[api.md](api.md)) may take a quarter of the time since the last frame, up to that share; an
entry of it that ends past the share is not counted against the plugin. Ten failures within a
minute, or three entries stopped within a minute, suspend the plugin and the player is told. A value a plugin hands the host is copied
within bounds (at most 262,144 values and 16 MiB, a table that appears twice counted twice, and
one that holds itself refused), and the host keeps at most 200 lines and 256 KiB of what a plugin
printed, each line cut at 4 KiB.

**The sandbox.** A VM has Lua's safe libraries (`string`, `table`, `math`, `utf8`, `bit32`,
`coroutine`, and `os.clock`, `os.time`, `os.date`, `os.difftime` on the host's clock). It has no
file, process or network functions and cannot compile code except through `require`, which loads
only modules from the plugin's own package. The libraries and the plugin interface are read-only;
a plugin's own globals live in a table of its own. Plugins never share a VM; one reaches another
only through a [service](services.md) it offers.

**The language.** The language is Luau, a Lua 5.1 derivative with optional type annotations. A
plugin that must also run in a host with plain Lua 5.1 keeps to the portable subset: no type
annotations, no compound assignment (`+=`), no string interpolation, no `continue`, no `//`.

## Host capabilities

A host says what it can do; a plugin lists what it needs (`capabilities.required`, and the load is
refused without them) and checks the rest at run time with `host.has(name)`.

| capability | what it is |
|---|---|
| `core` | reading the game, events, chat, commands, tasks, the store: every host |
| `ui.window` | declared windows (a host with no display keeps the tree for tests) |
| `ui.hud` | always-on-screen declared windows with no frame |
| `ui.icons` | icons from the game's data |
| `overlay.world`, `overlay.arrow`, `overlay.radar`, `overlay.map` | markers, shapes, text and nametags in the world, a direction arrow, radar blips, map marks |
| `map.clicks` | where the player presses the game's world map, heard as `map.clicked` ([events](events.md#clicks-on-the-map)) |
| `world.picks` | the objects the player picks in the world with the host's key for it, heard as `world.picked` ([events](events.md#picks-in-the-world)) |
| `world.light` | a floor under the ambient light the world is drawn with, and the light it is drawn with ([overlays](overlays.md#the-worlds-light)) |
| `audio.play` | sounds a plugin plays once: one of the game's own, or a WAV file of its package, under the player's own sound settings ([audio](audio.md)) |
| `nav.sit` | sitting to rest in peace mode and standing again |
| `nav.moveto` | moving the character (turning, the run lock and, with `nav.journey`, running along a path) |
| `nav.journey` | journeys the client plans and carries out: walking, portals and recalls ([nav](nav.md#journeys)) |
| `nav.path` | the client's walking route to a target, from elsewhere or to near it, whether straight lines to many targets are clear, rays, straight walks, places to stand, what ground a place is on, shots and rooms, answered without moving ([nav](nav.md#paths-and-lines-of-sight)) |
| `session.pregame` | the character list, logging in and out |
| `session.notice` | a short notice with a log-out, shown on the character screen ([pregame](pregame.md#a-notice-with-the-log-out)) |
| `peers.local` | the bus between clients on one machine |
| `net.http` | the plugin's own HTTPS fetches |
| `messages` | a read-only stream of decoded messages |
| `retail_ui` | moving and hiding the game's own panels, and opening and closing its pages |
| `game.data` | the game's own data, read only: landblocks and dungeon cells |
| `ui.immediate` | windows of the plugin's own drawing: the triangles it sends, over textures it uploads, and the pointer and keys on them ([immediate.md](immediate.md)) |
| `ui.camera` | the game's camera, worked by a plugin as its own keys work it ([ui](ui.md)) |
| `ui.immediate.textinput` | typed and pasted text for those windows, and copying to the clipboard ([immediate.md](immediate.md#input)) |
| `ui.drag` | game objects dragged between the host's windows and the plugin's own: what the player carries, a drop on the plugin's window, and a drag the plugin starts ([immediate.md](immediate.md#drags)) |
| `quests` | the character's contracts as the game's quest tracker keeps them, their timers, and abandoning one ([api](api.md#quests)) |
| `quests.flags` | the character's quest flags as the server lists them, where it does ([api](api.md#quest-flags)) |
| `toolbar` | the game's shortcut bar: what each slot holds, its changes, and using a slot ([api](api.md#the-shortcut-bar)) |
| `craft.recipes` | what the character's items make used on one another, with the chance of each, where the world answers ([api](api.md#actions)) |
| `bindings` | the player's keys, by what they do: the keys on an action or a plugin's command, and, after a gesture, a key the player presses in the host's prompt given to one ([api](api.md#key-bindings)) |
| `status` | the status board: short values each plugin publishes for the others in the client, read or heard as they change ([services](services.md#the-status-board)) |

0.19 defines every capability. A host says which it offers, and how far, in `host.capabilities`
([below](#how-far-a-host-backs-a-capability)). A host that draws nothing (the headless client)
offers none of the capabilities that need the game drawn ([reference](reference/capabilities.md));
a host without sound does not offer `audio.play`.

A file a plugin asks for is always the host's own dialog
([permissions](permissions.md#a-file-the-player-picks)), with the plugin windows still drawn beside
it. Nothing else is asked: a plugin the player turns on loads at once.

Scripts written for UtilityBelt's scripting run as they are: [ubscript.md](ubscript.md).

### How far a host backs a capability

`host.capabilities` names each capability the host offers with how far it backs it:

| value | meaning |
|---|---|
| `"full"` | the host does it, and the player sees it where there is something to see |
| `"kept"` | the host keeps what the plugin sets (a window's tree, a marker, an immediate-mode window's last frame), answers reads of it and lets a test drive it, but **draws nothing**: a host with no screen, or a client that can't show it |
| `{ kept = { parts } }` | full, except the named parts, which are kept and not drawn. A part is a node kind of [ui.md](ui.md) (`image`, `canvas`, `chart`, …) or a kind of mark of [overlays.md](overlays.md) (`shape`, `text`, `path`, …) |

A capability that is absent is not offered. A plugin that must be seen checks for `"full"` and
falls back otherwise.

## Dereth's hosts

| host | `host.name` | capabilities (0.19) |
|---|---|---|
| Dereth, desktop | `dereth-desktop` | `core`, `ui.window`, `ui.hud`, `ui.icons`, the four `overlay.*`, `map.clicks`, `world.picks`, `ui.camera`, `world.light`, `audio.play` (with sound), `nav.moveto`, `nav.sit`, `nav.journey`, `nav.path`, `session.pregame`, `session.notice`, `peers.local`, `net.http`, `messages`, `retail_ui`, `game.data`, `craft.recipes`, `quests`, `quests.flags`, `toolbar`, `bindings`, `ui.immediate`, `ui.immediate.textinput`, `ui.drag`, `status` |
| Dereth in a browser | `dereth-web` | as the desktop but `ui.drag` (`audio.play`, `peers.local` and `net.http` where the page offers them) |
| Dereth, headless | `dereth-headless` | `core`, `ui.window`, `ui.hud` (the trees are kept and can be clicked by a script; nothing is drawn), `ui.immediate` and `ui.immediate.textinput` (kept on an 800 by 600 screen, input scripted; nothing is drawn), `session.pregame`, `peers.local` (a bus inside its process, or with `--peers <dir>` the other headless clients naming that folder), `messages`, `quests` (the game's text for a contract where it has the game's data), `quests.flags`, `toolbar`, `status`, and `nav.moveto`, `nav.sit`, `nav.journey`, `nav.path`, `game.data` and `craft.recipes` with `--world`; it draws nothing, so it offers none of the capabilities that need the game drawn |
| the retail client | `dereth-retail` | `core`, `session.pregame`, `messages`, `ui.window`, `ui.hud`, `ui.immediate`, `ui.immediate.textinput`, `quests`, `quests.flags`, `nav.moveto`, `nav.journey`, `nav.path` (walking routes, where a place is and a dungeon's rooms, read from the game's data files; lines of sight, rays, straight walks and places to stand answer that the host cannot tell), `net.http`, `peers.local` (with the player's desktop and other retail clients on the machine, when started from the launcher), `status` and `toolbar`; `ui.camera`, `overlay.arrow`, `overlay.world`, `overlay.radar`, `overlay.map` and `map.clicks` where it finds the parts of the client they need; `game.data` and `ui.icons` where it read the game's data files; and `craft.recipes` once the server offers to answer recipe queries. It tells who changed the selection as the desktop does: the player's mouse or key, a plugin, or the client |

A plugin's sounds (`audio.play`) play as the game's interface sounds do, under the player's sound
settings. A desktop or browser client with no sound (`--no-sound`, or no sound device it could open
at the start) does not offer `audio.play`, and the headless client never does.

## What each interface draws

The capabilities a host offers do not change with the interface the player chooses, and every
interface of the desktop and browser clients draws everything: windows, HUDs, toasts, the plugin
bar, the host's own windows, labels, nametags, floating text, the arrow, world markers and shapes,
and marks on the radar and the map where the interface has them; and each interface's world map
tells the plugins where the player presses it. In every one the player unlocks the HUDs from the
plugin panel to drag any plugin's HUD where they want it.

| interface | plugin windows | the host's dialog for a file and its own windows |
|---|---|---|
| modern | in the game's own window art (its panels' frame and tab, its buttons, check boxes, scrollbars, sliders, fields and dividers), font, icons and colors, standing among the interface's own windows (a press brings one forward) | as the plugin windows, over them |
| classic | in the classic interface's own art (its pages' ground and title strip, its buttons, check boxes, scrollbar, choices and dividers), text and colors, over the interface's windows and under its own message box | as the plugin windows, over them |
| Horizon | as Horizon's own windows, in its art: framed, stacked and closed like them, the pad's focus, cancel, tabs and on-screen keyboard working on them, an entry each on the pad's menu; HUDs placed in its HUD layout editor, or dragged while unlocked; commands on its cross hotbars | as Horizon's own windows and dialogs |

Where a part of the game's art is missing from the data (an older or a trimmed set of files), that
part is drawn plainly in the interface's colors and the rest from the art. Under the modern and
the classic interface, which take no pad of their own, the pad drives the plugins' surfaces: the
d-pad moves a focus among their controls, A presses, B closes the window or refuses the host's
dialog, the shoulder buttons turn tabs and View moves from window to window and to the plugin bar.
The focus is the player's: a window a plugin opens of its own accord never takes it.

A file a plugin asks for is the host's dialog under every interface, drawn as a dialog of that
interface. The headless client has no player to pick one: a request for a file waits there,
unanswered. [ui.md](ui.md) has the rest of what each interface does with a plugin's windows.

**The retail client** draws a plugin's windows, HUDs, plugin bar and the host's own panel in a layer
over the whole client, in the game's own window art, as the desktop client draws them over its
classic interface; they stand over everything the client drew, its own panels and the character
list included. It draws the arrow under the client's interface, the marks and shapes in the world
over its view, and the marks on its radar and map, where it finds those parts of the client.

## Where Dereth finds plugins

The desktop and browser clients load the plugins that are on in the plugin panel (`/plugin`). The
desktop client finds every package in the `plugins` folder of its settings folder and beside the
program, each off until the player turns it on, and in each folder named with
`--offer-plugins <dir>` (the launcher's installs and the player's folders it lists), each on the
first time the client finds it; a folder named with `--plugins <dir>` loads at once. `--no-plugins`
starts it with none, and `--plugin-dev` reloads a plugin whenever one of its files changes,
checked once a second.

The retail client, started from the launcher, uses the desktop client's settings folder: it finds
every package in its `plugins` folder, each off until the player turns it on, and the launcher's
installs and folders, each on the first time it finds them, as the desktop client does; the
player's choices, the plugins' stores (`plugin-store`) and their data folders
(`plugin-data/<id>`) are the same ones the desktop client keeps. A folder named to it as it starts
loads at once.

The headless client loads the folders named with `--plugins`. The browser client finds the plugin
folders and zips the player added on its start page (*Add a plugin folder…*), and the plugins
installed there from plugin sources, which it keeps in the browser's private storage with the
stores. Players install plugins from plugin sources through the launcher, which keeps them for the
desktop and retail clients, and on the browser client's start page ([packages.md](packages.md)).

Scripts written for UtilityBelt's scripting run as they are, a script's folder dropped in the
plugins folder, in every Dereth host that runs Lua plugins, the browser's included.

**Where a plugin's things are kept.** The desktop client keeps stores in the `plugin-store` folder
beside the plugins, a plugin's data folder at `plugin-data/<id>` in the settings folder, and the
import folder at `plugin-data/dereth.plugins/import/`. The headless client keeps stores where
`--plugin-store` says, or in memory, and data folders at `--plugin-data <dir>/<id>`. The ids under
`dereth.plugins` are kept for the client itself (its plugin panel, its stores and its import
folder), and the launcher refuses a manifest naming one, as the host does.

**The world's policy.** The launcher hands the world's policy (`plugin_policy`) to the desktop
client (`--plugin-policy <file or URL>`). The browser client takes the URL from its page
(`?plugin_policy=https://…`), and the headless client from `--plugin-policy <file>`.

**A profile of a plugin's time.** To see where a Lua plugin's time goes, start the desktop client
with `DERETH_PLUGIN_PROFILE=1`. Every half minute each plugin writes to the client's log
(`dereth::plugin` at debug) its entries by event (count, total, longest), the host calls it made by
operation, and the time its own Lua spent by function and by line.

**The headless client's script** has the plugin panel's controls as verbs: `plugin load <folder or
zip>`, `plugin unload`, `plugin reload`, `plugin list` and `plugin console`. `dereth-headless
--help` lists every verb.

## The samples

Thirteen sample plugins are in `dereth/plugins/` of the repository, each walked through in
[the guide](guide/samples/README.md): an XP meter, a chat logger and filter, a looter driven by a
loot profile, combat and corpse trackers, ID notices that appraise what drops, a navigator that
points the way and walks there, a quest tracker, auto-login, multi-client follow, a buffbot, an inventory log and
tools in the manner of Mag-Tools, an administrator's commands as a window, and an unattended macro
in the manner of VTank (the Tank), as a reference for automation. [parity.md](parity.md) sets them
beside the plugins players know, feature by feature.

Parts of the plugin interface follow, and parts of the plugin host and the samples are ported
from, MIT-licensed plugins for the retail client; their notices are in
[THIRD-PARTY.md](THIRD-PARTY.md).
