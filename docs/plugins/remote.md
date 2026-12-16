# Plugins in their own process

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin may run as a program of its own, written in any language, and reach its client over a
local connection instead of running in the client's Lua VM or WebAssembly runtime. This page is
what the two say to each other, the connection and its bytes, and what Dereth's clients offer
over it.

## Overview

- **A plugin instance** has two entries: `init`, once, and `deliver(event, data)`, for each event
  it hears. Inside an entry it calls the host's **operations**, each by name with JSON values,
  exactly as a compiled plugin does ([wasm.md](wasm.md)).
- **The host** keeps the game's state, runs the one action queue, applies the permissions and the
  world's policy, and settles every action from what the client applied.
- **Two modes:**
  - **in-frame:** the host waits for each entry, within its budget, and answers calls from that
    frame's state.
  - **mirror:** the plugin keeps its own copy of the game from the raw message stream and a
    record of each frame's facts, and asks for actions, which are answered later. It never holds
    the host's frame.
- **The connection** is local and owner-only: loopback TCP, and every connection proves a token.
  It never leaves the machine.
- **A frame** is one message: a length-prefixed JSON object, followed by the byte attachments it
  refers to. The JSON Schema of every frame, each operation's arguments and each event's data
  included, is generated from the API's schema as the WIT and Luau files are:
  [`remote/frames.schema.json`](remote/frames.schema.json). An operation's `x-result` is what its
  `result`'s `ok` holds, declared in full where the schema declares it. An event's data and a
  result's map are open: a later API version may add fields to them.
- **A plugin in its own process is full-trust code.** The host can't sandbox it, limit its memory
  or stop it mid-entry ([trust](#trust)).

## The messages

Plugin and host talk in messages, each a JSON object whose `t` names it. A compiled plugin's
entries and calls are these same messages as function calls; it has no `hello`, since the host
reads its manifest itself.

| message | from | when | fields |
|---|---|---|---|
| `hello` | plugin | first | `protocol` (a list of the protocol versions it speaks, `[1]`), `token` ([owner-only](#owner-only)), `mode` (`in-frame` or `mirror`; `fixture` is [the conformance runner](#the-conformance-runner)), `plugin` (its manifest as JSON), `feeds`, `pace`, `sdk` |
| `welcome` / `refused` | host | in answer | [below](#negotiation) / `reason` |
| `init` | host | in-frame: once | `entry` (a number, rising) |
| `deliver` | host | in-frame: per event | `entry`, `event`, `data` |
| `call` | plugin | in-frame: inside an entry; mirror: any time | `id`, `entry` (in-frame), `op`, `args` |
| `result` | host | in answer to a call | `id`, and `ok` (the answer) or `err` (`{ "kind", "text" }`) |
| `done` | plugin | in-frame: the entry finished | `entry`, and `value` or `error` (text) |
| `over` | host | in-frame: the entry ran past its budget | `entry` |
| `frame` | host | mirror: once per host frame | `n`, `messages`, `events`, `facts`, and `more` on all but the last of a host frame sent as several |
| `frame-done` | plugin | mirror, `lockstep` only | `n` |
| `bye` | host | the plugin is unloaded | `reason` |

**Values.** Every value is JSON. An operation's arguments are an object keyed by its parameter
names ([reference/operations.md](reference/operations.md)); a parameter that may be absent is left
out or `null`. Its answer is its result, `null` for none. A value is the JSON itself, never JSON
text inside a string. A plugin's SDK refuses what has no JSON form (a function, a handle) before
it sends it.
- **Bounds.** A message holds at most 262,144 values, counting each object, array, string,
  number, boolean and null but not an object's keys, and nests at most 128 deep. A message past
  either is malformed.
- **Bytes.** A value that is bytes (an operation's own argument of that type, or an event's whole
  data: a message's bytes, an image, a buffer of vertices) is written `{ "$blob": <i> }`. `<i>` is
  a whole number written without a fraction or exponent, naming one of the message's byte
  attachments from 0. They are written after the JSON ([frames](#frames)). Each attachment is at most 16 MiB.
- **Keys beginning with `$` are reserved.** An object with any such key is a bytes marker and
  nothing else. One that is not exactly `{ "$blob": <i> }`, with `<i>` naming an attachment the
  message has, is malformed. A malformed message is a protocol error, and the connection closes.
  So no other value that crosses may have a key beginning with `$`.

**Errors.** `err.kind` is `unknown` (no such operation, or one the host does not answer),
`bad_args`, `failed` (the text is what a Lua plugin would see raised), `unavailable`, or `late`
(the entry the call belongs to is over). An operation whose answer is still being read
(`data.landblock`, `data.cell`) fails `unavailable` with the text `pending`: asked again, from the
next frame on, it answers ([api.md](api.md#the-stores)).

## Negotiation

The plugin's `hello` says which protocol versions it speaks, the mode it wants and its manifest.
The host answers `welcome`, or `refused` with a reason:

```json
{ "t": "welcome", "protocol": 1, "api": "0.16", "game": "dereth",
  "host": { "name": "dereth-headless", "version": "0.5.7" },
  "plugin": { "id": "example.xp" },
  "capabilities": { "core": "full", "messages": "full", "ui.window": "kept",
                    "overlay.world": { "kept": ["shape", "text"] } },
  "ops": "all", "unavailable": ["combat.attack"],
  "extensions": {},
  "feeds": ["messages.raw", "frame.facts"],
  "facts": ["time", "selection", "player_place"],
  "limits": { "entry_ms": 4.0, "load_entries": 25, "frame_entries": 2 },
  "mode": "in-frame", "pace": "free", "session": "pregame" }
```

| field | what it is |
|---|---|
| `protocol` | the highest version both speak; with none in common, `refused` |
| `api`, `game` | the API version the host implements and the game it plays. A plugin whose manifest's `api` or `game` the host does not run is refused, as a Lua or compiled plugin would be |
| `capabilities` | each capability the host offers, and how far (below) |
| `ops` | `all`, or the operations the host answers. Any other answers `unknown` |
| `unavailable` | the actions and operations the host never carries out: each fails as `unavailable` at once |
| `extensions` | the extensions the host offers, each by name with its version: none from Dereth's hosts |
| `feeds`, `facts` | mirror mode: the feeds granted, and the frame facts the host fills |
| `limits` | the entry budget in milliseconds; the load's and the frame's shares, in entries (in mirror mode, the frame's share is how long the host answers the plugin's calls each frame); in mirror mode, `backlog_bytes`: the most the host holds for a plugin that has not read it ([falling behind](#falling-behind)) |
| `session` | where the session is: `none`, `pregame` or `world` |

### What a host says it backs

| value | meaning |
|---|---|
| `"full"` | the host does it, and the player sees it where there is something to see |
| `"kept"` | the host keeps what the plugin sets (a window's tree, a marker, an immediate-mode window's last frame), answers reads of it and lets a test drive it, but **draws nothing**: a host with no screen, or a client that can't show it |
| `{ "kept": [parts] }` | full, except the named parts, which are kept and not drawn. A part is a node kind of [ui.md](ui.md) (`image`, `canvas`, `chart`, …) or a kind of mark of [overlays.md](overlays.md) (`shape`, `text`, `path`, …) |

A capability that is absent is not offered. A plugin that must be seen checks for `"full"` and
falls back otherwise ([how far a host backs a capability](README.md#how-far-a-host-backs-a-capability)).

## In-frame mode

The plugin behaves exactly as a compiled plugin does ([wasm.md](wasm.md)).

```
host                                    plugin
 deliver {entry 7, "command", {...}} ->
                                        <- call {id 1, entry 7, "chat.print", {"text": "hi"}}
 result {id 1, ok null}               ->
                                        <- done {entry 7, value null}
```

- **Events** are those of [events.md](events.md), in its order, each with the data a Lua handler
  receives. `task.timer`, `command`, `action.completed`, `action.failed` and the `ui.*` events of
  the plugin's own windows reach it without subscribing; every other event after
  `events.subscribe`. `plugin.unload`'s `done` value is the state the next load receives.
- **The budget** is the host's clock from handing over `init` or `deliver` to receiving `done`,
  whatever carries it and the host's own answers included: `limits.entry_ms` for a `deliver`, and
  `load_entries` times that for `init` and for `context.begin`. `task.budget_left` answers what is
  left. Past it, the host fails the entry as over its budget, says `over`, answers the entry's later
  calls `late` and ignores its `done`; the faults rules of
  [how a plugin runs](README.md#how-a-plugin-runs) then apply as to any plugin.
- **Faults.** A malformed message, one out of turn (a call outside an entry, a second `done`), or
  a lost connection fails the entry in progress and ends the instance. The host suspends a plugin
  whose instance has ended at once, and lets go of everything it held, as for any suspended
  plugin: its movement, the keys and the run lock it held, its queued actions.

## Mirror mode

Once per host frame, at the point where plugins run, the host sends one `frame`:

```json
{ "t": "frame", "n": 1817,
  "messages": [ { "dir": "received", "data": { "$blob": 0 } },
                { "dir": "sent", "data": { "$blob": 1 } } ],
  "events": [ { "event": "action.completed", "data": { "id": 3, "action": "act.use", "value": null } } ],
  "facts": { "time": { "local": 60.53, "server": 3021.94 }, "selection": 2147483921 } }
```

- `messages` (the `messages.raw` feed): every game message the client applied this frame, in the
  order it applied them, then those it sent during the previous frame. Each is the message's bytes
  once reassembled from fragments, its type first, with any envelope (an ordered event's or
  action's header) kept. They are the events `messages.raw.received` and `messages.raw.sent`, one
  per message, each with the bytes as its whole data, which an in-frame plugin hears like any
  other event; a mirror frame bundles them.
- `events`: those the plugin hears, in [events.md](events.md)'s order.
- `facts` (the `frame.facts` feed): [the frame facts](events.md#the-frame-facts).
- `more`: present, and `true`, when the host frame goes on in the next `frame`. A host frame
  too large for one frame (a world's first moments can bring more messages
  than one carries) is sent as several consecutive `frame`s, every one but the last with
  `more: true`. A host sends a frame's pieces consecutively, with nothing between them. A
  plugin reads the frames up to and including the first without `more` as one host frame:
  their messages and events in order, and the last one's `n` and `facts` (the others' are
  empty). In `lockstep` it answers `frame-done` once, for that `n`, after the last.
- `snapshot`: present, and `true`, on the frames of the snapshot ([joining](#joining)), which
  come before every other frame and are no host frame: their `n` is 0, they hold received
  messages alone, and a plugin answers no `frame-done` for them.

| feed | what it carries |
|---|---|
| `messages.raw` | every game message, received and sent, as above. The server's acknowledgements (a use's done with its code, every refusal with its reason) are among them, in order |
| `frame.facts` | [the frame facts](events.md#the-frame-facts) |
| `chat.lines` | each line the client prints, as `chat.line` events among the frame's events, the lines a game error's code makes included: the text the client shows, so a plugin needs no table of its own to read them. A line the client printed as it carried out a plugin's action, or as it reported the server turning down that action's move, gift, wield or purchase of an item, carries that action's id as `action` |
| `snapshot` | for a plugin that joins after the character entered the world: the state so far, before the stream ([joining](#joining)). Granted only with `messages.raw` |

Within a frame, its messages come first and then its events, in [events.md](events.md)'s order:
the order every plugin hears them, so a chat line follows the message that made it.

The plugin's `call`s carry no `entry`. The host takes them at its plugin points, in the order
they arrived, each after the `frame` of the frame it is taken in, and answers each with `result`
as of that frame; each frame it answers them for at most the plugin's share of the frame
([falling behind](#falling-behind)). An action's request answers at once (its id, or a refusal); its end arrives among a later
frame's events as `action.completed` or `action.failed`.

- **Pace.** With `free`, the host never waits for the plugin: it takes the calls that have
  arrived, and a plugin that falls behind is held for, not waited on ([below](#falling-behind)).
  With `lockstep`, the host waits after each frame for `frame-done`, for up to
  five seconds whatever the entry budget, and counts none of that time against the plugin or the
  frame: for tests and replays, and for a plugin that must not miss a frame's moment. A frame not
  done in five seconds fails as over its budget. While it waits, the host takes the calls the
  plugin makes, answers each as of that frame, and writes every answer before it writes the next
  frame: a call made between a frame's arrival and its `frame-done` is always answered before the
  next frame reaches the plugin, so a plugin that waits for its answers before it says `frame-done`
  never sees the next frame first. A call it makes after its `frame-done` is taken with a later
  frame.
- **Joining.** A plugin that wants the whole game connects before the character enters the world;
  `welcome.session` says where the session already is. One that joins later asks for the feed
  `snapshot` with `messages.raw`, and is sent the state so far, then the stream (below).
- **The plugin's identity** is the manifest its hello names, held to the same rules as a
  package's. A `[process]` package the host starts itself ([below](#starting-a-plugin-from-its-package)) is the package
  its `plugin.toml` describes, whatever its hello names, and the `welcome` names it (`plugin`), so
  one program that serves several packages learns which it is. A mirror plugin has no `init`, so
  it subscribes to more events, claims commands and so on with calls of its own.
- **A mirror host answers at least** the actions (`act.request` and the rest of
  [actions.md](actions.md)), `chat.print`, `console.print`, `events.subscribe` and `commands.add`,
  and lists what it answers in `ops`.

### Joining

A plugin granted `snapshot` is sent, before any other frame, the snapshot: frames marked
`snapshot: true`, split with `more` like any large host frame, whose messages are the received
messages that bring a client that has just entered the world to the present, in the order the
client applied them. A client that applies them, in order, to a session just entered holds what
the host's client holds of:

- the character: its description, qualities, skills, spells, enchantments and options;
- every object the client knows: its creation, where it is, how it moves and looks, its
  properties, and the containers' contents;
- the fellowship, the allegiance, the friends, the titles, the contract tracker, a trade the
  server has open, the house, the squelches and chat rooms, a game under way, a portal storm, and
  the world's environment.

At the least it holds, of each message type below (by its name in
[messages.md](messages.md)) that the client has received since the character entered the world, what the table says; a host may hold more, and keeps a type it has no
rule for as that type's latest:

| what | the messages it holds |
|---|---|
| the character | `Login_CreatePlayer`; the latest `Login_PlayerDescription` and `Character_SetPlayerVisualDesc`; the latest of each private property's `Qualities_PrivateUpdate…` (`Int`, `Int64`, `Bool`, `Float`, `String`, `DataID`, `InstanceID`, `Position`, `Skill`, `SkillLevel`, `SkillAC`, `Attribute`, `AttributeLevel`, `Attribute2nd`, `Attribute2ndLevel`) or `Qualities_PrivateRemove…Event` since that description; the latest `Magic_UpdateSpell` or `Magic_RemoveSpell` of each spell since it |
| each object the client knows | its `Item_CreateObject` (each, where it was made again); the latest `Item_UpdateObject`, `Movement_PositionEvent`, `Inventory_PickupEvent`, `Item_ParentEvent`, `Movement_PositionAndMovementEvent`, `Movement_SetObjectMovement`, `Movement_VectorUpdate`, `Item_SetState`, `Item_ObjDescEvent` and `Item_UpdateStackSize`; the latest of each of its properties' `Qualities_Update…` (the same kinds as above) or `Qualities_Remove…Event`, but every one that moves it (`Qualities_UpdateInt` of where it is wielded, 10; `Qualities_UpdateInstanceID` of its container, 2, or wielder, 3); every `Item_ServerSaysContainID`, `Item_WearItem`, `Item_ServerSaysRemove` and `Item_ServerSaysMoveItem`; and a container's latest `Item_OnViewContents` while it is open. An object deleted is gone from it but for its `Item_DeleteObject`, and, where the description or a container still names it, its last `Item_CreateObject` before that |
| the enchantments | the last `Magic_PurgeEnchantments` and, after it, every `Magic_UpdateMultipleEnchantments`, `Magic_RemoveMultipleEnchantments`, `Magic_DispelEnchantment`, `Magic_DispelMultipleEnchantments` and `Magic_PurgeBadEnchantments`, and the latest `Magic_UpdateEnchantment` or `Magic_RemoveEnchantment` of each |
| the fellowship | the last `Fellowship_FullUpdate` and, after it, the latest `Fellowship_UpdateFellow`, `Fellowship_Quit` or `Fellowship_Dismiss` of each other fellow; none once the character leaves it or it is disbanded |
| the friends, the titles, the contracts | the last whole list and the changes after it: `Social_FriendsUpdate`; `Social_CharacterTitleTable` and `Social_AddOrSetCharacterTitle`; `Social_SendClientContractTrackerTable` and the latest `Social_SendClientContractTracker` of each contract |
| a trade, a game, a portal storm | while one is under way, the message that began it and every one since: `Trade_RegisterTrade`, `Trade_OpenTrade`, `Trade_AddToTrade_Recv`, `Trade_RemoveFromTrade`, `Trade_AcceptTrade_Recv`, `Trade_DeclineTrade_Recv`, `Trade_ResetTrade_Recv`, `Trade_TradeFailure`, `Trade_ClearTradeAcceptance`; `Game_JoinGameResponse`, `Game_StartGame`, `Game_MoveResponse`, `Game_OpponentTurn`, `Game_OpponentStalemateState`; `Misc_PortalStormBrewing`, `Misc_PortalStormImminent`, `Misc_PortalStorm` |
| the rest | the latest `Allegiance_AllegianceUpdate`, `Communication_SetSquelchDB`, `Communication_ChatRoomTracker`, `House_HouseData`, `House_HouseStatus`, `House_UpdateRentTime`, `House_UpdateRentPayment`, `House_UpdateRestrictions`, `House_UpdateHAR` and `Admin_Environs` |

What has passed is not in it: speech and tells, sounds and effects, combat notices, the answers to
the player's requests (an appraisal, a vendor's list), the messages of a server extension
(`0xF7EC` to `0xF7F3`: the data exchange's and a recipe answer, none of them the world's state), and the objects since deleted (where the
character's description or a container still names one, its creation and its deletion). It holds
no message the client sent, and no event. Its size follows what the client knows, not how long it
has played.

The snapshot is taken at the frame the plugin joins in: the first frame after it holds exactly the
messages the client applied since, none of them in the snapshot again. Outside the world the
snapshot is one frame with no messages, so a plugin that asks for it always reads one before the
stream. It waits for the plugin as any frame does ([below](#falling-behind)).

### Falling behind

A plugin busy with something else (a long first moment in the world, say) may read nothing for a
while. The host never waits for it to read, and never stops reading it:

- **Reading never waits on writing.** Every host frame the host reads the plugin's calls,
  whatever it still has to write, and whether or not it hands the plugin anything that frame (a
  plugin not active in this part of the session). Writing never waits for the plugin to read. A
  plugin may send large calls while it reads nothing, and the host's frames go on.
- **Slowed, not stopped.** Each frame the host answers a mirror plugin's calls for at most its
  share of the frame on its own clock (`limits.frame_entries` times `limits.entry_ms`), finishing
  the call it started however long that takes; the rest wait in the connection for the next
  frame. A plugin that sends faster than the host answers is slowed by its own connection
  filling, and loses nothing: it is never held to a share of the frame, never suspended for one,
  and handed every event as it comes.
- **What waits is kept in order.** The frames and answers the plugin has not read wait, in the
  order the host made them. A frame that has started going out is finished, from where it
  stopped, before anything else, and is never written twice.
- **Frames that wait merge.** A frame that follows another the plugin has not been sent any of
  joins it: its messages and events after the other's, in order, and its `facts` and `n` replacing
  the other's. So a gap in `n` says frames were merged, and every message and event still arrives
  once. A `result` between two frames keeps them apart: an answer is never merged or dropped, and
  stays exactly where it was made among the frames. A merged frame keeps within a frame's
  bounds; past them the next frame starts one of its own.
- **The bound.** When more than `limits.backlog_bytes` waits for the plugin, it has stopped
  reading: the host disconnects it, with that as the reason, and lets go of everything it held,
  as for any lost connection. The bound is counted in bytes, never by a clock.
- **Suspension.** A mirror plugin is never suspended for its share of the frame, which the above
  bound; an in-frame plugin is suspended as any plugin is (past its budget, or its share of the
  frame, again and again). A plugin the
  host suspends or that ends is sent `bye` with the reason, as far as its connection takes it, and
  its connection closes: it is never left waiting on a host that will not read it again. It stays
  listed as suspended until it is loaded again.
- In `lockstep`, the host waits for `frame-done` after each frame, so a plugin there doesn't fall
  behind; after a frame that failed as over its budget, frames not yet sent may merge as above.

## Trust

- A plugin outside the host's sandbox (in its own process, or native code in the host's) runs with
  the player's own rights. What lets one in is the [owner-only](#owner-only) endpoint and its
  token: a program that can read them already runs as the player.
- It is held to everything any plugin is held to at the action boundary: the one queue and its
  pacing ([actions.md](actions.md)), the gesture and automation rules
  ([permissions.md](permissions.md)), the world's policy ([policy.md](policy.md)) and the host's
  answer to a server that asks which plugins are running, which lists it like any other (below).
- Nothing sends a message for a plugin: the message feed is read only, and every change is an
  action.

**A server's audit** ([audit.md](audit.md)). For Dereth's game, a server asks which plugins a client runs with
`Admin_QueryPluginList` (`0x02AE`), and about one of them with `Admin_QueryPlugin` (`0x02B1`). The
host answers the first with `Admin_QueryPluginListResponse` (`0x02AF`): its text is one line a
loaded plugin, `<id> <version>` (`example.xpmeter 1.2.0`), the lines joined by a line feed, or
`3rd party API not in use.` with none loaded. It answers the second with
`Admin_QueryPluginResponse` (`0x02B2`), naming a loaded plugin by its id or its name: found, it
succeeds with the name `<name> <version> (<id>)`, the author its authors joined by `, ` (`Unknown`
with none), the email `permissions: ` and its permissions joined by `, ` (`permissions: none` with
none), and the web page its homepage (`Unknown` with none); not found, it fails, with the name as
the server asked it and `Unknown` in the other three.

## What a host provides

What a host in any client, one written apart from Dereth included, provides to run plugins in their
own process. A host may offer in-frame and mirror, or mirror alone.

### Mirror mode: the minimum

1. **The message stream.** Every game message as its bytes once reassembled, received and sent,
   in the order the client applied or sent them, grouped by the client's frame.
2. **The frame facts** it can fill, `time` at least, taken after the frame's messages are applied
   and before the client's interface draws.
3. **Actions.** Each action of [actions.md](actions.md) the host can carry out, as the game's own
   interface would ask: put in the one queue, paced, classified into its domain, checked against
   the world's policy and the gesture rules, and settled from what the client applied (that
   page's acknowledgements, refusals and timeouts), reported as `action.completed` or
   `action.failed` with the same failure names. Settling is the host's: a plugin is never asked to
   judge its own action's end.
4. **What it can't do,** said up front: the capabilities it backs and how far, the operations it
   answers (`ops`), what it never carries out (`unavailable`), the facts it fills. An action it
   can't carry out just now fails as `unavailable (why)`.
5. **The connection:** an [owner-only](#owner-only) endpoint.

Nothing here needs more than a 32-bit Windows process can produce: the messages hold JSON numbers,
strings and byte attachments, object ids are 32-bit, times are seconds as doubles, and the camera is
two matrices of numbers. The largest amounts it lets one plugin hold (64 MiB of textures for its own
drawing, a mirror's backlog of `limits.backlog_bytes`, 64 MiB by default) are bounds, not sizes a
host sets aside: they are taken only as a plugin fills them, so a 32-bit host keeps the same limits,
and a plugin that does fill them in such a process is refused past them as on any other.

### In-frame mode: the rest

Every operation of the schema, answered at once from the host's own copy of the game, and the
events of [events.md](events.md) in their order.

## The connection

### Transports

| endpoint | what it is | who can open it |
|---|---|---|
| `tcp:127.0.0.1:<port>` | loopback TCP | any account on the machine: the token decides |
| `unix:<path>` | a Unix-domain socket | the file's mode decides, and the token |
| `pipe:<name>` | a Windows named pipe | the pipe's access list decides, and the token |

A host binds loopback addresses only and refuses a connection from anything but the local machine.
Every host offers loopback TCP, which every language's standard library opens without native code.

### Owner-only

Every connection proves the **token** in its `hello` (the field `token`). The token is 32 random
bytes from the system's secure source, written as 64 lowercase hexadecimal digits, made afresh each
time the host starts listening: a host that starts a plugin listens afresh for it.

- **A child the host starts** is handed no open connection. It is given the endpoint and the
  token in its environment, `REMOTE_PLUGIN_ENDPOINT` (`tcp:127.0.0.1:<port>`) and
  `REMOTE_PLUGIN_TOKEN`, and connects; never in its command line, which other accounts can read.
  Its standard input is empty and its standard output let go; its standard error is the host's
  log.
- **A plugin the player starts** reads them from the **endpoint file**, the JSON object
  `{ "endpoint": "tcp:127.0.0.1:53817", "token": "…", "host": "<host name>", "pid": 4242 }`, which
  the host writes where only the player's account can read it, once it is listening, and removes
  when it stops. Its place is in [Dereth's hosts](#dereths-hosts).
- A Unix socket lives in a directory only its owner can enter, its mode `0600`; a named pipe's
  access list grants its owner alone, and it rejects remote clients.
- The host compares the token in constant time. A wrong or missing token, or a first frame that is
  not a `hello`, closes the connection with nothing said.

### Frames

```
u32  json_len       little-endian
u32  attach_count   little-endian
     json_len bytes: one JSON object, UTF-8
     attach_count times:
u32    len          little-endian
       len bytes
```

- `{ "$blob": i }` in the JSON is the frame's attachment `i`, from 0, as the
  [values](#the-messages) say. A malformed marker, or one naming no attachment, is a
  protocol error.
- A frame's JSON is at most 16 MiB, holds at most 262,144 values and nests at most 128 deep; the
  frame has at most 1,024 attachments, each at most 16 MiB, and is at most 32 MiB in all. A frame
  past any of these closes the connection. (A larger image goes as several updates of its parts,
  and a mirror host frame past them as several `frame`s, each but the last marked `more`. One
  game message over 16 MiB, or one event too large for a frame on its own, can't be split: the host
  disconnects the plugin. No game message comes near that.)
- In mirror mode the host holds at most `limits.backlog_bytes` of frames and answers a plugin has
  not read before it disconnects it as having stopped reading ([falling
  behind](#falling-behind)). 64 MiB is twice the largest frame, so any frame can wait
  behind another, and holds minutes of a busy world's messages once the frames that wait have
  merged. A host reads and writes the connection without blocking, so a plugin's large
  calls are read while the host's frames wait to be written.
- The plugin speaks first, with `hello`; a frame before the host's `welcome` is a protocol error.
- An in-frame entry's time runs from the host's writing `init` or `deliver` to its reading `done`:
  the connection's time is the entry's.
- A call that fails carries its `kind` and `text` as [the messages](#the-messages) give them. A
  record of `data.landblock` or `data.cell` still being read answers as `unavailable` with the
  text exactly `pending`: a plugin tells it from the host's other `unavailable` answers by that
  text, and asks again from the next frame on ([api.md](api.md)).

## Connecting before the world

A plugin that keeps its own copy of the game connects before the character enters the world
([joining](#joining)), so its hello's manifest names the pre-game among its
contexts:

```json
{ "id": "example.sidecar", "name": "Sidecar", "version": "1.0.0", "api": "0.8",
  "contexts": ["pregame", "world"] }
```

A manifest that leaves `contexts` out is active in the world alone, as any plugin's is
([manifest.md](manifest.md)): such a plugin connected before the world is loaded but hears nothing,
and sends no frame, until the character is in the world, so the messages of the login and of the
world's first moments never reach it.

## Actions over the socket

Every action is the operation `act.request`, named by `action` with its arguments as `args`:
movements, the pre-game operations and the rest of [actions.md](actions.md) alike (the Luau
library's `nav.motion(...)` or `session.logout()` is such a request). Logging the character out
is

```json
{ "t": "call", "id": 7, "op": "act.request",
  "args": { "action": "session.logout", "args": {} } }
```

answered with the action's id, its end arriving as `action.completed` or `action.failed`. An
action's name sent as an operation of its own (`"op": "session.logout"`) answers `unknown`.

## Starting a plugin from its package

A package says how it is started as a program in its manifest's `[process]` table (API 0.8,
[manifest.md](manifest.md)):

```toml
entry = "main.py"
[process]
command = ["python3", "-B", "main.py"]   # the program and its arguments, run in the package's folder
windows = ["py", "-3", "-B", "main.py"]  # optional: the same on Windows, where it differs
platforms = ["windows"]                   # optional: the systems it runs on; every one when absent
```

- Such a package may hold any kind of file, since it runs a program anyway. Every other package
  holds only the kinds [packages.md](packages.md) lists.
- It is installed from a folder the player names, or from a plugin source as any package is: the
  launcher labels it "Runs as a program" before it is installed and after, lists one for another
  system without installing it, and keeps it unpacked in a folder, which the client is offered. An
  update while the client runs its program is put in place once the client is closed.
- It is started as it is enabled, as any plugin loads.
- **The program** the command names first is found this way:
  - a path (`bin/sidecar`, `./Sidecar.exe`) is the file in the package's own folder, and is refused where it lands
    outside the folder or names no file in it;
  - a bare name is the folder's file of that name where there is one (on Windows, its `.exe` where the name has no
    extension), else the system's program of that name (`python3`, `py`);
  - an absolute path is itself.
- It opens no console window of its own. What it writes on its standard output and error goes to the
  plugin's log, line by line, on the next frame: `program.log` in the plugin's data folder, begun
  afresh each time the plugin loads (up to 4 MiB a load). It never reaches the player's chat, where
  only what the plugin says through the interface goes; the headless client prints it. At most
  1,000 lines wait: past them the oldest are let go, and the log says how many.

## The conformance runner

The plugin API's conformance runner reaches a host in a process of its own over this connection: it
connects as a plugin that starts of its own accord does, proving the host's token, and says `hello`
with the mode `fixture` and no manifest. A host started for conformance welcomes it (`welcome`, with
the mode `fixture`), and then the runner asks the host's fixture to set each case up and take its
steps, one frame each, and the host answers, as [conformance.md](conformance.md#the-fixture-over-the-plugin-connection)
says. Every other host refuses it: a fixture types lines and clicks things as the player, so a
player's own session never offers it.

## Dereth's hosts

- Dereth's hosts hold 64 MiB of frames waiting for a plugin that falls behind.
- **The desktop client** offers in-frame and mirror mode over loopback TCP, with every capability
  it backs.
  - A package's program starts as the plugin is enabled. Its start takes frames of its own: the
    plugin is listed as starting meanwhile, and fails with the reason if its program ends or does
    not connect within 10 seconds.
  - It always listens for plugins the player starts. Its endpoint file is
    `plugin-endpoints/<process id>.json` in its settings folder, one for each client running, in a
    folder only the player's account can enter (mode `0700` and files `0600` on Unix; on Windows an
    access list granting the player's account alone). Each client removes its file when it stops,
    and the files of clients no longer running when it starts. A plugin that connects with the
    token is let in.
  - Its mirror plugins are told the frame facts `time`, `selection`, `player_place`,
    `player_input`, `pick`, `window`, `input` and `camera`.
  - Started with `--conformance <file>`, it is a host started for conformance: it makes no plugins
    of its own, writes the endpoint file there, serves [the conformance runner](#the-conformance-runner)
    that connects, and plays each case the runner asks on a plugin host made for the case
    ([conformance.md](conformance.md#dereths-hosts)).
- **The headless client** offers in-frame mode over loopback TCP to the packages it starts, and
  in-frame or mirror, as its hello asks, to the plugins that connect of their own accord. Its
  welcome's capabilities are those of [its row](README.md#dereths-hosts), with `ui.window` and
  `ui.hud` `kept`; its mirror plugins are told the frame facts `time`, `selection`,
  `player_place` and `player_input`.
  - It starts a package with a `[process]` table as it loads it (`--plugins`).
  - A plugin the player starts connects to the headless client named with
    `--plugin-listen <file>`, which writes the endpoint file there, readable by the player's
    account alone, and removes it when it stops. Any plugin that proves the token is let in. The
    script's `plugin wait <id>` waits for one to connect (before `enter` or
    `login`, so it hears the whole session), and `--exit-with-plugin <id>` ends the run, logging
    the character out, once that plugin has run and gone.
  - Started with `--conformance <file>`, it is a host started for conformance: it writes the endpoint
    file there, serves [the conformance runner](#the-conformance-runner) that connects, and plays each
    case the runner asks on a client of its own ([conformance.md](conformance.md#dereths-hosts)).
- The browser client and the retail client run no plugins in their own process. The retail host
  started for conformance (`dereth-retail-start --test --conformance <file>`) serves [the
  conformance runner](#the-conformance-runner) over this connection all the same: it writes the
  endpoint file there, and plays each case the runner asks in the client.

## The reference plugin

A Python program using Python's standard library alone, with the small library it uses
(`remote_plugin.py`), is in [`examples/remote-python/`](examples/remote-python/). It answers
`/pyhello` and counts the chat lines it hears. Copied into the desktop client's plugins folder, it
starts once it is enabled; Dereth's tests run it and the library.
