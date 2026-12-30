# Administration, progression and data patching

Character progression, the personal query commands, the administrative messages, and the data-patch
exchange that keeps the client's [containers](../../formats/01-dat-container.md) up to date.

**Provenance:** from the wire format, which public readers document.

**Readers:** `dereth_protocol::admin`. Pinned by the seven tests in
`core/protocol/src/admin.rs` — notably `the_ddd_end_message_is_f7ea_both_ways`,
`the_query_plugin_messages_carry_payloads`, `the_iteration_set_is_run_length_encoded`,
`the_tagged_iteration_list_puts_the_type_first` and `the_interrogation_exchange_round_trips`.

## 1. Progression

Four training actions, two dwords each and twelve bytes with the sub-type: raise a vital (`0x0044`),
raise an attribute (`0x0045`), raise a skill (`0x0046`), and change a skill's advancement class
(`0x0047`).

## 2. Personal queries

| opcode | what it is |
|---|---|
| `0x01C2` query age | Target zero means self. |
| `0x01C3` age response | A target name — **empty means self** — and an age **already formatted by the server**. |
| `0x01C4` query birth | **There is no dedicated response**: the server answers with an ordinary system-text message. |
| `0x01E9` request ping, `0x01EA` return ping | Measures the round trip **in the game-event layer**, not the transport's own echo. |
| `0x0216`–`0x0218` consent list | Clear, display, remove. |
| `0x0219` add permission | |
| `0x021A` remove permission | **`0x021A`, not `0x0220`.** The client writes those bytes and at least one server agrees; the catalogue's value is a documentation error. |
| `0x0140` abuse report | The reported character, a status that is always 1, and the complaint. |

## 3. The plugin-audit messages

**The catalogue gives all three of these empty payloads. All three carry one.**

| opcode | direction | body |
|---|---|---|
| `0x02AE` query plugin list | S2C | **a context dword** |
| `0x02AF` plugin list response | C2S | the context echoed, plus the list |
| `0x02B1` query plugin | S2C | **a context dword and a name** |
| `0x02B2` plugin response | C2S | context, success, name, author, email, web page |
| `0x02B3` plugin response | S2C | **five consecutive strings** |

The fifth string of the last one has no name in the client, and the handler is a stub that drops all
five — **but the cursor must still be advanced past them**, or everything after the message in the
same batch is read from the wrong place. "The handler ignores it" is not the same as "it is not
there".

## 4. Administrative

| opcode | direction | notes |
|---|---|---|
| `0xF7CA` receive account data, `0xF7CB` receive player data | S2C | A context dword and a packed list of rows, each a name and an id. The client parses both and **does nothing**: the panel that consumed them was removed before this build. |
| `0xF7CC` get server version | C2S, **control queue** | Four bytes, no ordered header. The response arrives as text. |
| `0xF7D9` restore character | C2S, **control queue** | An id and two strings that the client always sends empty. |
| `0xEA60` environs | S2C | One dword. Values 0 to 6, and 9999, set a landscape override; **101 to 124 (`0x65`–`0x7C`) play a one-shot interface sound instead** and leave the landscape alone; anything else is ignored. |

## 5. Data patching

The patch exchange is framed by the archive machinery rather than the message machinery, and — as
everywhere else — **it is not word-aligned**, so nothing in this half of the family pads.

```text
server -> 0xF7E5  interrogation
client -> 0xF7E6  interrogation response
server -> 0xF7E7  begin
server -> 0xF7E2  data          (repeated)
client -> 0xF7E3  request data  (as needed)
server -> 0xF7E4  error         (on a failed request)
  both -> 0xF7EA  end
server -> 0xF7EB  patching pending, wait
```

**The correction that matters here**: the catalogue calls `0xF7EB` the client-to-server
end-of-patching message. **It is not.** The end message is **`0xF7EA` in both directions**, and
`0xF7EB` is a separate **received-only** "patching pending" message. The client never sends `0xF7EB`
at all.

### 5.1 The structures

An **iteration set** is a count followed by a run-length list: a positive value counts one iteration,
a negative value counts one fewer than its magnitude, and the list is read until the accumulated
count is reached. It is the same encoding as the [iteration file](../../formats/01-dat-container.md)
in the containers themselves.

A **tagged iteration list** puts **the type dword first**, then the id dword, then the set. The two
halves are easy to swap — and the switch on the *second* dword is what settles which is which.

The **interrogation** carries the server's region, a language rule, a product id and the supported
languages. **Bit 2 of the product id asks the client to open the high-res container.**

The **response** carries the client's language, two lists of tagged iteration sets and a flag word.
The second list is empty in every observed session, and at least one server reads only the first and
skips the rest.

The **begin** message carries the total bytes to expect — the client subtracts what it already
received during interrogation before showing a figure — and a list of revision blocks, each naming a
container, an iteration, the ids to download and the ids to purge.

A **data** message carries the container's type and id, the resource's type and id, the iteration, a
compression byte, a version, a declared size and the payload. The declared size includes the version
dword, which is the same convention the containers use. A compressed payload is the inflated length
(a dword) then a zlib stream, and the client refuses one whose declared size is under 20 bytes (16
bytes of payload): it stores nothing, and the retail client stops with an error. A record that
compresses smaller than that has to go uncompressed.

The client ends the patch only once every record the begin message names is stored, and never asks
for one again, so a record it does not store ends the game rather than leave the patch waiting. One
whose save fails (no container for it, version 0, a full disk) ends it with the retail client's own
error. One it cannot read (a payload of another length than declared, a compression byte other than
0 or 1) or will not store (a stream that does not inflate, an id that belongs in another container)
ends it with a message that the world sent data the game can't read; the retail client dropped the
first kind without a word and waited forever, and stored the second.

### 5.2 The overlay extension (this client and Empyrean only)

This client never writes the data files a player installed. What a server patches goes into that
world's **overlay** (see [the container page](../../formats/01-dat-container.md#12-world-overlays)), and
the iterations it reports are the installed files' and the overlay's together, so an ordinary
server's patch logic works unchanged. A server that knows the extension can do more:

- **The capability.** The response's flag word, which the retail client sends as 0, has bit 0 set,
  and after it comes a packed list of the base files the client holds: each a type dword, an id
  dword (the tagged list's pair) and the file's 32-byte fingerprint (the SHA-256 of its header and
  directory: its layout). Bit 1 says the client also takes a base named by its records and checks
  its own files against them, so its files may be laid out otherwise than the world's. A server
  that reads only the first list sees a retail message.
- **`0xF7EC` overlay manifest** (server to client, queue 5, before `0xF7E7`; outside the client's
  `0xF7E2`–`0xF7EB` range, so a retail client never dispatches it): the world's name (a string), the
  bytes the patch will send, then a packed list of files, each with its tagged pair, its base file's
  name (a string), fingerprint and iteration count, a dword whose bit 0 says the overlay carries the
  world's own iteration list (reported as it is) rather than revisions over the base's and whose
  bit 1 says the base's 32-byte records digest follows it (sent only to a client that set bit 1 of
  its flag word; see
  [the container page](../../formats/01-dat-container.md#12-world-overlays)), the revisions (a
  packed list of dwords), the records (a packed list of id, iteration, inflated size and SHA-256)
  and the deletions (a packed list of id, mask and iteration; a mask of 0 is the one record).
- **A patch still on its way.** A relay that has to receive a world's whole patch before it can name
  the records says how much is left, to a client that set bit 9 of its flag word: a manifest with
  the world's name, no files, and the bytes still to come (never 0) where the patch's size goes.
  The first starts the client's update bar and each later one moves it; the real manifest means
  nothing is left, and the bar stays full while the relay hands the records over.
- **What the client does with it.** It refuses the world's overlay, writes nothing and ends the
  patch at once when a file's base is not the one it holds (neither the fingerprint named nor, when
  named, the records), when the world is on its blocklist, or when its overlay folder holds another
  world's overlay. Otherwise it refuses any record whose inflated bytes do not have the manifest's
  SHA-256, which ends the game as a record it will not store does (5.1), and applies the
  single-record deletions only the manifest can say (a cell purge takes a whole landblock). The
  records and deletions it kept from an earlier patch and the manifest does not name go. They stay
  when the list is only what is new: the world's own iteration list, no records digest, and an
  iteration count that is not the base's but the newest iteration the client's answer named, as a
  relay to a server that sends only what the client lacks fills it in.
- **What the server does.** It refuses, with the reason, a client holding another base: one whose
  fingerprint is neither the one the overlay was written over nor the server's own file's, unless
  the client checks records and the overlay names them, when the client checks for itself. The
  manifest names each base by the client's own fingerprint when that is one of these. A cell
  revision downloads its records in the patch itself instead of purging them for the client to ask
  for one by one, and purges only the overlay's whole-landblock deletions.
- **The patch as one TCP stream.** Bit 3 of the flag word asks for it; the desktop client sets it
  whenever it keeps an overlay, and a server that knows no stream ignores it. A server that offers
  one sends **`0xF7ED`** (server to client, queue 5, after `0xF7E7`) in place of the records'
  `0xF7E2`s: a port (dword), a 16-byte single-use token, the record count (dword) and the bytes
  (qword). The client connects over TCP to that port at the game server's own address, from the
  address its session plays from, and sends `DBLK`, the version (a dword, 1) and the token; the
  server answers with each record as a `0xF7E2` body (without its opcode) behind a dword length,
  in the order the patch names them, then a length of 0. A server may close the connection before
  reading anything (too many streams open, or a token it does not know), and the client then falls
  back. **`0xF7EE`** (client to server, queue 5) declines: a packed list of the records still
  wanted (type dword, id dword, record id), which the server sends as `0xF7E2`s, each once however
  the list is split; an empty list declines the whole offer. The client declines whole an offer it
  did not ask for or cannot open, and with what is pending a stream that breaks, stalls or ends
  early. A server that sees no connection within 120 seconds sends the whole offer as `0xF7E2`s.
- **The manifest in the stream.** Bit 11 of the flag word says the client takes the world's manifest
  from the stream; it is set only beside bit 3 or bit 8, and with bit 6, which joins a manifest from
  parts. To such a client a server sends, ahead of `0xF7E7`, only a `0xF7EC` that names the world
  and no files, and its `0xF7ED` ends with one more dword, the stream's version, **2**. An offer
  that ends without it is of version 1, the stream above, and its manifest comes over the game
  connection. The hello names the offer's version, and a server opens nothing for another. Each
  frame of a version 2 stream is a dword length and a whole message, its opcode and its body:
  `0xF7EC` first, in parts of about 512 KiB, all ahead of the first `0xF7E2`; then a length of 0.
  Any other opcode is an error. A client whose stream ends before the manifest is whole declines at
  once, and ends its `0xF7EE` (the first, when it splits the list) with a dword of 1: the server
  then sends the manifest over the game connection, once, ahead of the records. The dword is left
  out otherwise. A server that sees no connection within the 120 seconds sends both, and one that
  cannot offer the stream after all does too.
- **The stream in the browser.** Bit 8 of the flag word asks for the same stream over the game
  server's WebSocket endpoint; the browser's client sets it whenever it keeps an overlay. A server
  whose endpoint serves the stream offers it with the same `0xF7ED` to a client that plays over
  that endpoint, and the client ignores the port: it opens a second WebSocket to the endpoint, at
  the path `/patch` (after any path of the game's own address), and sends the hello, `DBLK`, the
  version and the token, as one binary message. The server answers with the same bytes as the TCP
  stream, in binary messages of at most 64 KiB. The client paces it: the server sends 4 MiB at
  first, and then only as many bytes as the client grants, each grant a binary message of one
  dword, and never holds more than 16 MiB granted and not yet sent. The client grants what it has
  read while the records it has not yet written are few enough, and withholds it while they wait.
  A server closes a connection that sends no hello within 10 seconds, one that grants nothing for
  five minutes, and one whose token it does not know; the client then falls back as above. An
  endpoint with no stream refuses the path (HTTP 404).

### 5.3 The recipe extension (this client and Empyrean only)

The retail client learns what two items make only by combining them. A server that knows this
extension answers the question beforehand, for the client's plugins:

- **The capability.** Bit 4 of the `0xF7E6` flag word says the client asks recipe questions; the
  client always sets it. A server that answers them says so with **`0xF7EF`** (server to client,
  queue 5, once, after the interrogation): a flag word, bit 0 for recipe answers. The client asks
  no question of a server that has not said so, and a server that knows nothing of the bit reads
  the word as before.
- **`0xF7F0`** (client to server, queue 5, in the world): a request number (dword), then a packed
  list of at most 64 object ids, the character's own items (in its packs or worn).
- **`0xF7F1`** (server to client, queue 5): the request number, a status (dword: 0 answered, 1
  asked again sooner than a second after the last, 2 an item not the character's; nothing is
  looked up for 1 or 2), then a packed list of matches, one for each ordered pair of the items with
  a recipe: the source and target ids, the recipe id, the skill it checks (0 for none) and its
  difficulty (dwords), the character's chance of success now (a float, 0 to 1; 0 with the skill
  untrained), the product's weenie class id, its name (a padded string) and count (dwords), and a
  dword saying what a failure destroys (bit 0 the source, bit 1 the target). A query changes
  nothing and sends nothing else.

**The craft question.** With the character's craft dialog option on, the server asks to confirm a
combine that can fail (`0x0274`, type 5), its text giving the chance ("… a 38 percent chance to
succeed."). The client holds a question about a combine its plugins sent for that plugin to answer
(`0x0275`), and answers No itself after 10 seconds, well inside the server's own 30; a question
about the player's own combine is shown as retail shows it.

### 5.4 The world's own places (this client and Empyrean only)

A world may name its own towns and landmarks, which its maps show in place of the game's map
notes: a places document its overlay holds (the form a server publishes its places in), as a record
of its portal overlay ([52-converted-land.md](../../formats/52-converted-land.md), section 4a) or, in
a folder made before that record, as `places.tsv` beside its containers. A client the server patches
gets the record with the world's data files, but not the file, so the server sends the document:

- **The capability.** Bit 5 of the `0xF7E6` flag word says the client names its maps by a world's
  own places document; the client sets it whenever it keeps the world's records in an overlay.
- **`0xF7F2`** (server to client, queue 5, once, after the interrogation, ahead of the patch): a
  dword byte count, then the document as that many bytes of UTF-8, padded to four bytes. A world
  without such a document sends nothing, and a server that knows nothing of the bit reads the word as
  before.

The client names its maps by the document's `town` and `landmark` lines, as it would its own copy
of the overlay folder's.

### 5.5 The world's lists (this client and Empyrean only)

A server may publish its portals, with where each leads and who may use it, and its places (its
lifestones, portals, vendors and people), for the client's route planner and maps: two texts, the
same its status address serves. A client connected to it reads them over the connection it plays on:

- **The capability.** Bit 10 of the `0xF7E6` flag word says the client takes the lists; the client
  always sets it. A server that publishes them says so in `0xF7EF` (section 5.3), bit 1. The client
  asks nothing of a server that has not said so, and one that publishes nothing, or that knows
  nothing of the bit, sends what it sent before.
- **`0xF7F4`** (client to server, queue 5, from the character screen on): the list (dword: 1 the
  portals, 2 the places), the part asked for (dword, from 0), and 32 bytes: for part 0 the SHA-256
  of the copy the client kept, zeros for none; for a later part that of the list the parts are of.
- **`0xF7F5`** (server to client, queue 5): the list, the part, a status (dword), the number of
  parts (dword), the text's length in bytes (dword), its SHA-256 (32 bytes), then the part's bytes
  to the message's end. The text is UTF-8 packed as one zlib stream, cut into parts of at most
  8,192 bytes. The status is 0 for a part; every other carries zeros and no bytes: 1 the copy the
  client kept is the list, 2 the server is still making its lists, 3 asked for more than 40 parts in
  a second, 4 there is no such part, or not of that list any more (start again from part 0).

The client asks once the world has named itself and the data patch is over, for one part at a time
and at most 20 a second, so the game's own messages never wait behind more than one part. It keeps
each list with its cached files, by world, and checks it by its hash: a list that has not changed
since is one short answer. A question unanswered for 15 seconds is asked again.

## 6. Where reimplementations differ

| topic | the client | common reimplementations |
|---|---|---|
| `0xF7EB` | Received only. | Listed as the client's end-of-patching message. |
| The end message | `0xF7EA` both ways. | Often only one direction. |
| The plugin-audit payloads | All three carry one. | Documented as empty. |
| The remove-permission opcode | `0x021A`. | The catalogue says `0x0220`. |
| The tagged iteration list | Type first. | Easy to reverse; the values happen to be small either way. |
| The second iteration list | Sent, empty. | Frequently skipped, which is harmless. |
