# Host capabilities

**Provenance: design.** Generated from the plugin interface's own code, so it cannot drift from it. Do not edit it: `DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test cpu plugins::the_plugin_reference` rewrites it.

Every capability a host may offer. A plugin lists the ones it cannot run without in `capabilities.required` (a host without one refuses to load it) and the ones it uses when they are there in `capabilities.optional`, checking them at run time with `host.has(name)` (an optional one the host does not know is left out, and `host.has` answers false for it). Which host offers which is in the [README](../README.md#dereths-hosts). A host that draws nothing (a headless or a terminal client) offers none of those that need the game drawn, and every other one may be offered without drawing. `core` needs nothing drawn: a host that draws nothing may still offer the declared windows (`ui.window`, `ui.hud`) as `kept`, holding what a plugin sets and answering its reads, and that counts. The events a capability brings are those a host that offers it lets a plugin hear; a host withholds no event from a plugin for not listing the capability, and `session.login` reaches every plugin, whatever its host offers.

| capability | what it is | the events it brings | needs the game drawn | added in |
|---|---|---|---|---|
| `core` | Reads, events, chat, actions, the store and tasks. Every host has it. |  |  | API 0.7 or earlier |
| `ui.window` | Declared windows. | `ui.clicked`, `ui.closed` |  | API 0.7 or earlier |
| `ui.hud` | Always-on-screen declared HUDs. |  |  | API 0.7 or earlier |
| `ui.icons` | Icons from the game's data by id. |  | yes | API 0.7 or earlier |
| `overlay.world` | Markers and labels on objects or positions in the world. |  | yes | API 0.7 or earlier |
| `overlay.arrow` | A direction arrow toward a target. |  | yes | API 0.7 or earlier |
| `overlay.radar` | Extra radar blips. |  | yes | API 0.7 or earlier |
| `overlay.map` | Points and lines on the world or dungeon map. |  | yes | API 0.7 or earlier |
| `map.clicks` | Where the player presses the game's world map, heard as `map.clicked`. | `map.clicked` | yes | API 0.7 or earlier |
| `world.picks` | The objects the player picks in the world for the plugins, with a key of their own, heard as `world.picked`. | `world.picked` | yes | API 0.10 |
| `ui.camera` | The game's camera, turned, raised, lowered and zoomed by a plugin as its own keys do it (`ui.camera`). |  | yes | API 0.10 |
| `world.light` | A floor under the ambient light the world is drawn with (`world.light_floor`), and the ambient light it is drawn with now, with and without the floor (`world.light`). |  | yes | API 0.10 |
| `audio.play` | Sounds a plugin plays once (`audio.play`): one of the game's own by its id, or a WAV file of its package, at a volume, under the player's own sound settings. |  |  | API 0.11 |
| `nav.moveto` | The client's own move-to machine. | `nav.point_reached` |  | API 0.7 or earlier |
| `nav.sit` | Sit for a rest (`nav.sit`) and stand again on stopping or interruption. |  |  | API 0.17 |
| `nav.journey` | Journeys the client plans and carries out: walking round what is in the way, portals and the character's recalls. | `nav.journey_planned`, `nav.journey_leg`, `nav.journey_learned` |  | API 0.7 or earlier |
| `nav.path` | The client's walking route to a place or an object, round walls and through doors, from elsewhere or to near it; and its questions of the world: lines of sight, rays, straight walks, places to stand, what ground a place is on, missile arcs and rooms: answered without moving. |  |  | API 0.7 or earlier |
| `session.pregame` | The character list, and logging in and out. | `session.pregame`, `session.login`, `session.login_failed` |  | API 0.7 or earlier |
| `session.notice` | A short notice with a log-out (`session.logout{ notice = … }`), shown on the character screen after the plugin's name. |  |  | API 0.18 |
| `peers.local` | The bus between the clients on one machine. | `peers.message` |  | API 0.7 or earlier |
| `net.http` | The plugin's own HTTPS fetches. |  |  | API 0.7 or earlier |
| `messages` | The read-only decoded message stream. | `messages.any` |  | API 0.7 or earlier |
| `retail_ui` | Moving and hiding the retail interface's panels, and opening and closing its pages. |  | yes | API 0.7 or earlier |
| `game.data` | The game's own data, read only: landblocks and dungeon cells. |  |  | API 0.7 or earlier |
| `craft.recipes` | What the character's items make used on one another, with the chance of each, where the world answers. |  |  | API 0.7 or earlier |
| `ui.immediate` | Windows of the plugin's own drawing: the triangles it sends each frame, over textures it uploads, drawn over the game. | `ui.immediate.screen`, `ui.immediate.input` |  | API 0.8 |
| `ui.immediate.textinput` | Typed and pasted text for the plugin's windows of its own drawing, and copying text to the clipboard while one of them has the focus. |  |  | API 0.8 |
| `ui.drag` | Game objects dragged between the host's windows and the plugin's windows of its own drawing: what the player carries, a drop on the plugin's window, and a drag the plugin starts. | `ui.dropped`, `ui.drag_ended` | yes | API 0.10 |
| `quests` | The character's quests as the game's quest tracker keeps them: each contract it holds, its stage and timers, as the server sends them, with the game's own text for it; and abandoning one. | `quests.changed` |  | API 0.10 |
| `quests.flags` | The character's quest flags as the server lists them when asked (its `@myquests` answer): each flag's solves, when it was last solved and when it can be solved again; or that the server does not share them. | `quests.flags_changed` |  | API 0.10 |
| `toolbar` | The game's shortcut bar: what each of its slots holds, heard as `toolbar.changed` when that changes, and using what a slot holds (`character.use_shortcut`). | `toolbar.changed` |  | API 0.10 |
| `bindings` | The player's keys, by what they do: the keys on each of the game's actions and on the plugin's own commands, as text; and, after the player's gesture, a key the player presses in the host's own prompt, given to one of them and taken from whatever had it. A plugin never sees a key, only its name. |  |  | API 0.10 |
| `status` | The status board between the plugins in one client: short values each plugin publishes under keys of its own, which the others read, or subscribe to and hear each change of as `status.changed`. | `status.changed` |  | API 0.16 |
