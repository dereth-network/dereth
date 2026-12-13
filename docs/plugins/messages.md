# The message stream

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin that needs something the typed API does not give can read the game's messages
themselves: each message the client received or sent, decoded into its fields. The stream is read
only. There is no way to send a message through it, or any other way: what a plugin does to the
game goes through [actions](actions.md), as the game's own interface would ask.

Every plugin may listen (its manifest names `messages` to tell the player it does); it needs a
host with the `messages` capability.

## Listening

```lua
messages.on("Item_SetAppraiseInfo", function(m)
  print(m.name, m.fields.object, m.fields.profile.success_flag)
end)
messages.on("any", function(m) count[m.dir] = (count[m.dir] or 0) + 1 end)
messages.on("0x02CD", function(m) end)   -- by type, in hexadecimal
```

`messages.on(name, fn)` is `on("messages." .. name, fn)`, and `messages.off(name, fn)` undoes it.
A message is named as the master opcode table names it (`Item_SetAppraiseInfo`,
`Qualities_PrivateUpdateInt`, `Movement_TurnToEvent`), by its type in hexadecimal (`0x02CD`), or
`any` for every one; `raw.received` and `raw.sent` are the bytes. The names and types are those of
[the master opcode table](../networking/messages/00-dispatch-and-queues.md#7-the-master-opcode-table).
Naming a message the table does not have is an error, and so is listening without the permission
(the error names it). The messages of a server extension beyond the retail game (the data
exchange's own and [the recipe extension](#the-recipe-extension)'s) never reach the stream, so none
is a name to listen for. A compiled plugin subscribes to the same event names.

Each message is one event, with this argument:

| field | what it is |
|---|---|
| `name` | the message's name, or `0x` and its type for one the table does not name |
| `opcode` | its type: the wrapped type of a game event or action, else the blob's first dword |
| `dir` | `received` (from the server) or `sent` (by the client) |
| `recipient` | the object a wrapped game event was addressed to, when the blob carries it |
| `codec` | the decoder that read it, by the host's own name for it (Dereth's: `objects::ItemSetAppraiseInfo`), or nil when none reads that type that way or the one that does refused the bytes |
| `fields` | the decoded message, or nil with no decoder |

`fields` uses the decoder's own field names. A nested structure is a table with its fields and
`_t`, its type's name; an identifier (an object id, a data id) is its number; an optional value is
the value or nil; a list or a tuple is a list; a map is a table keyed by the key's text; a one-value
tuple of another name is `{ Name = value }`; a word-like value (an enumeration) is its name. A
value whose decoder writes it by hand is its text.

## Order and timing

A frame's messages are delivered first among its events: those received, in the order the client
applied them, then those the client sent during the previous frame. The events the typed API
derives from the same messages (an appraisal's `items.appraised`, a settled promise) follow in the
same frame, so a plugin always hears a message before what it changed.

Messages reach a plugin only while it is active (its manifest's `contexts`). Some of a world's first messages,
such as the character's contract table (`Social_SendClientContractTrackerTable`), arrive while the character is still
entering, before the `world` context begins. A plugin that keeps its own copy of the game from the stream lists
`pregame` among its contexts too. The typed API's reads (`quests.list` among them) are whole either way.

The client keeps no copy of messages while no plugin listens to the stream.

## The bytes

A plugin that reads the messages with a decoder of its own (one that keeps its own copy of the
game) hears each as its bytes instead:
`messages.raw.received` and `messages.raw.sent`, one event per message, in the same order, each
with the bytes as its whole data (a Lua `buffer`). A received message is as it crossed the wire
once reassembled, its type first and an ordered game event's envelope (`0xF7B0`, the object, the
stamp) kept; a sent one is as it went. They are part of the stream: the same permission and
capability, and nothing can be sent through them.

## The recipe extension

The retail game has no message that tells what two items make before they are combined. A server
may answer it all the same, by an extension of its own that a host may speak, and `craft.recipes`
rests on it: a host that does not speak it, or a server that does not answer it, gives the call
`no_recipes`. Its messages are none of the retail game's, and never reach the message stream. Each is a
message of its own (not a game action or game event), on the client cache's queue (5), its type
first; a dword is 4 bytes, little-endian, a packed list a dword count and then its items, and a
string as the game writes one (a 16-bit length, or `0xFFFF` and a dword length, then its bytes in the game's code page, padded to 4).

- **Asking whether a server answers.** The client says it asks recipe questions by bit 4 (`0x10`)
  of the flag word of its `DDD_InterrogationResponseMessage` (`0xF7E6`). A server that answers
  them says so once, after the interrogation, with `ExtensionOffer` (`0xF7EF`, server to client):
  one dword of flags, bit 0 (`0x1`) for recipe answers. A client asks nothing of a server that has
  not said so, and a server that knows nothing of the bit reads the word as before.
- **`RecipeQuery`** (`0xF7F0`, client to server, in the world): a request number (dword), then a
  packed list of at most 64 object ids (dwords), each the character's own item (in its packs or
  worn).
- **`RecipeAnswer`** (`0xF7F1`, server to client): the request number (dword); a status (dword: 0
  answered, 1 asked again within a second of the last question, 2 an item not the character's;
  nothing is looked up for 1 or 2); then a packed list of matches, one for each ordered pair of
  the items that a recipe takes: the source item and the target (dwords), the recipe's id, the
  skill it checks (0 for none) and its difficulty (dwords), the character's chance of success now
  (a 32-bit float, 0 to 1), the product's weenie class id (dword), its name (a string) and how many
  it makes (dword), and what a failure destroys (dword: bit 0 the source, bit 1 the target).

A query changes nothing and the server sends nothing else for it. `craft.recipes` sends the query
for a plugin and settles with the answer to its request number ([api.md](api.md)); a test case's
`offer_recipes` and `answer_recipes` steps are the server's side.

## Versions

The stream is versioned on its own: `messages.version` (the `messages` field of `host.info`) is
`1`. Its field names come from the decoders, so they follow the protocol work rather than the API;
the version rises when a decoded message's fields change.
