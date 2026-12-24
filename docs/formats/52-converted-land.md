# A converted land (format 2)

Not retail. A world can be served on a land a converter makes from a server owner's own installs:
New Dereth's is Asheron's Call 2's landmass, converted into an overlay over the Asheron's Call
files (`dereth-art newdereth-world`). The land is never in a world's repository: each host builds it,
and so can each player. This page says how a world names the land it needs, how a land is numbered,
and how a client and a server agree on one, from a world's source format 2. A world of format 1
pins its land's exact bytes instead, and reads as it always has.

**Readers:** `dereth_pack::land` (what a world asks for, the recipe, the land number, the land's
own records and the files older lands held instead);
the converter (`dereth-art`'s `ac2_world`); Lyceum's land check and `lyceum publish`
(`lyceum_foundry::repo_world`, `lyceum_foundry::publish`); the launcher's data set
(`dereth_launch::newdereth`); the client's world folders (`dereth_client_runtime::world_overlay`,
`dereth_client_runtime::ddd`); Empyrean's data patch (`ddd_handler`) and `empyrean-import world check
--land`. Tests: `dereth-pack`'s `land` tests, the converter's format-2 and pinned-conversion tests,
Lyceum's `a_format_2_repository_is_served_on_its_land…`, the client's
`a_land_world_starts_from_the_land_built_here…` and
`a_worlds_places_name_the_same_towns_from_its_places_record…`, and Empyrean's
`a_player_who_built_the_servers_land_is_sent_only_what_is_served_over_it` and
`a_land_streamed_to_a_player_carries_what_land_it_is_and_its_places`.

## 1. What a world asks for

A world of source format 2 (`format_version = 2` in its `world.toml`) names its land by what makes it:

| `[land]` key | what it is |
|---|---|
| `land_format` | The land format the world's rows depend on (§2). Required. |
| `converter_args` | The converter's options; those naming a file (`--vaults`, `--placements`, `--start`, `--vista`, `--scenery-omit`, `--objects`) name one of the repository. |
| `recipes` | The recipe ledger (§3), in the repository. Required. |
| `ac1_*_sha256`, `ac1_*_records`, `ac2_*_sha256` | The installs the land is made from, as in format 1: still checked. |

Format 1's exact pins (`content_sha256`, `generation`, the overlay files' hashes, `converter_commit`)
move to `[land.authored]`: the land the world was written on, as its provenance. Nothing checks them.

## 2. The land format and the converter's revision

A converter carries two numbers, which it says with `--version` (`land format <f> revision <r>`) and
before every build:

- **The land format** rises only when something a world's rows depend on changes in the land it
  makes: a cell's id, where a dungeon lies, collision, a floor. A converter builds a world's land only
  when the world names its format, and refuses otherwise (`refused format <the world's> <its own>`),
  saying which side is to update.
- **The revision** rises with any change to what the converter makes from the same installs and
  recipe, a change of look included. A test of the retail-data tier converts the test sets whole and
  pins the content it makes for the revision, so a change made without raising the revision fails it.
  The same pin holds on every system, so a host and a player who built a land with the same
  converter hold the same land.

The converter says the content it is pinned to make beside the two numbers (`pinned content
<digest>`). The pin moves with what the converter makes even where the revision did not rise, so
the launcher offers to build a player's land again when its converter is of a later revision than
the one that built it, or of the same revision with another pin: the player's land is then the one every
host with that converter holds, and a server on it sends only what it serves over it.

## 3. The recipe

A land's recipe is its world's `converter_args`, in order, and the bytes of every file they name:
`dereth_pack::land::recipe_digest`, a SHA-256 over a version line, each word, and each named file's
name and bytes. The same arguments and files give the same recipe in any checkout.

The world's recipe ledger (`[land] recipes`, a `digest<TAB>generation` file) numbers each recipe it
has been built from, from 1. A world's author adds a new recipe's line by building with
`--new-land`, and commits it with the change; a build from a recipe the ledger lacks is refused
otherwise. A world has at most 999 recipes.

## 4. The land number and its world

A land is numbered by the converter's revision and the recipe's generation:

```text
land = revision × 1000 + recipe generation
```

Either rising raises it. Its overlay names its world by it and by
what the land holds: `<world key> land <n> <c>`, `<c>` the first sixteen hex digits of the land's
content digest (§4a) (`empyrean-world-newdereth land 1001 6ebc3f0af0c06c4a`). That name is the
overlay's world alone: a character, the world's listing, its places and everything else that names
the world keep its key.

The converter writes the land in **one iteration** past its base files, and says what land it is
in its portal overlay's land record (§4a): its format, the converter's revision, the recipe's digest
and generation, its number, its world, and the digest of what it holds.

Every land over the same base files holds that same one iteration, whatever it holds, and a client
is sent only the iterations it lacks (§6). So the content is in the name: a land built again under
the same number holding other content (a converter changed without its revision rising, or another
system's converter making other bytes) is another world to a client, whose folder for it starts
empty, and never one the client is told it already holds. A land built again holding the same
content is the same world, whoever built it. A land built before its name carried its content is
named `<world key> land <n>`, and is read as that land still.
A land is its two containers, `overlay_cell.dat` and `overlay_portal.dat`, and the world's own files
the converter writes beside them (its rules, its views behind character select, its placements and
its reports for a world builder).

## 4a. The land's own records

Two records of the portal overlay say what the land is and name its places. They lie in the portal
file's material-instance range, past its one placeholder at `0x18000000` and below the scenery
layer's first tile at `0x18001000` ([50-scenery-layer.md](50-scenery-layer.md)): the game's files
hold nothing there.

| id | record |
|---|---|
| `0x18000001` | the land record: what land it is |
| `0x18000002` | the places record: the land's named places |

The land's other records of its own, which make its content look as it was made to (its sky's
tints, its dungeons' light, its rooms' light by landblock at `0x1901XXYY`), are listed in
[15-region.md](15-region.md), "A converted world's records".

Every number is little-endian; a `text` is a `u32` byte count and UTF-8. Each record starts with a
magic word and the version, 1; a record of another version is refused, never guessed at.

**The land record:**

| field | type | what |
|---|---|---|
| magic | `u32` | `LAND` (`0x444E414C`) |
| version | `u32` | 1 |
| format | `u32` | the land format it was made in (§2) |
| revision | `u32` | the converter's revision that made it (§2) |
| recipe | `text` | the recipe's digest, hex (§3) |
| recipe generation | `u32` | the recipe's generation in the world's recipe ledger (§3) |
| land | `u32` | its number (§4) |
| world | `text` | the world its overlay names: `<world key> land <n> <c>` (§4) |
| content | `text` | the digest of what it holds, hex, whose first sixteen digits its world names |

The record names the content it is written with, so the content digest (and the pinned conversion
of §2) is taken over every other record of the land.

**The places record:** the land's places document (`dereth-places-store`, the form a server
publishes its places in) whole, whose `town` and `landmark` lines a client names its maps by in
place of the game's map's notes. The converter writes it from AC2's map labels unless
`--names off`.

| field | type | what |
|---|---|---|
| magic | `u32` | `PLCS` (`0x53434C50`) |
| version | `u32` | 1 |
| document | `text` | the places document |

Both are world records like any other: a server serving the land serves them, a world published
over the land keeps them in the land's iteration, and a client sent the land, or starting its folder
from a land it built, holds them.

**Lands built before the records** said the same in two files beside the containers, `land.toml`
(the land record's fields, in TOML) and `places.tsv` (the places document). Every reader takes the
record, and only when the portal overlay holds none reads the file. A folder a world builder made
for a world that is not a converted land may still name its places in `places.tsv`.

A host's land and a player's land are the same land exactly when their world names agree: the same
number, and the same content.

## 4b. Whose ids are whose

A land and a world built over it both add records to the same types, so each takes a type's new ids
from a band of its own (`dereth_dat::bands`, which the converter and Lyceum both read). Each band is
a span of the low sixteen bits under the type's top byte, the most the client reads for these types:

| band | from | to |
|---|---|---|
| retail's records | `0x0000` | the type's retail end |
| a world's own records | just above the retail end | the props band's start − 1 |
| the props in the land's rooms | the type's props start | `0xAFFF` |
| the land's creatures | `0xB000` | `0xBFFF` |
| the rest of the land | `0xC000` | `0xFFFF` |

| type | top byte | retail end | props start |
|---|---|---|---|
| GfxObj | `01` | `4E59` | `8000` |
| Setup | `02` | `1C56` | `6000` |
| Animation | `03` | `0E24` | `8000` |
| SurfaceTexture | `05` | `3358` | `8000` |
| RenderSurface | `06` | `7576` | `9000` |
| Surface | `08` | `194D` | `8000` |
| Environment | `0D` | `063F` | `8000` |
| GfxObjDegradeInfo | `11` | `10BF` | `8000` |

The retail ends are acclient 00.00.11.6096's highest records of each type in its portal and
high-resolution files. A world's new record takes the next id above the highest its base holds in
the world's band; a band spent is refused, never run past. A land built again keeps every band, so a
world's ids and the land's never meet.

## 5. What a server serves over the land

A server serves one overlay: the land with the world's own records at a layer over it, which
`lyceum publish` builds. Its world is the land's, and it is numbered on the host alone, in a ledger
kept in the publish's folder (`served-<land world>.tsv`):

- the land's records keep the land's own iteration (the first past the base files);
- each content the host publishes over that land takes the next iteration, in the order the host
  first served it, so a publish adds one iteration;
- a publish into the same folder follows the overlay it served there, so a record that reads as it
  did keeps its iteration. A first publish over a land, or one into a new folder, follows the land.

A host publishes into the same folder each time. A new folder numbers its publishes from 1 again: a
client that held a later publish of the same land is refused as holding newer files, until the host
publishes into its old folder or past the count that client holds.

A host that serves a world's release (its `world.pack` over the land it built, with no publish) has
the server make the world's records the pack speaks for and lay them over the land, in a folder of
its own (`served-overlay`) as the land's next iteration: the game's tables with the world's own
table rows applied over the land's in the order its layers write them (the skill, experience and
spell tables, the creature types' names, the contract table and the creation table, with their
`[[skill]]`, `[[experience]]`, `[[level]]`, `[[spell]]`, `[[creature-type]]`, `[[contract]]`,
`[[starter-area]]`, `[[heritage]]`, `[[heritage-skill]]` and `[[heritage-template]]` rows), the
creation table then listing the world's own starting areas, and the AC1 dungeons the world places
things in. These are the records `lyceum publish` writes for the same world, so a player is sent
the same either way. A `[[heritage-skill]]` row with `second = true` is of a heritage's second set of
free skills: the server alone reads it, and the creation table it serves leaves it out.

## 6. Joining

A client keeps a folder for each world each server serves. A player's launcher hands the Dereth
client each land it built, one `--dat-overlay <folder>` apiece; the first whose land is the server's
world is the one used.

1. The client answers the data patch's question from the folder of the world it played at that
   server last, naming that world, or names none.
2. A server whose world is another, or a server on a land whose client named none, sends its
   world's name and asks again.
3. Told a land's world it holds no folder for yet, the client starts that folder from the first
   land it built whose land record (§4a) names the very same world, then answers from it.
4. The server compares iterations, as for any world:
   - **the same land:** the client lacks only the iterations of what is served over the land, and is
     sent those records alone, whatever `[dat_overlay] patching` says;
   - **another land** (another converter's revision, another recipe, or other content): another
     world's name to the client, so its folder for it starts empty and it lacks the land too. With
     the server's `[dat_overlay] patching` on, the whole land is sent; off, the client is refused,
     and tells the player which side is behind (a land of a later revision is a newer Dereth's, a
     later recipe a newer world's, and other content under the same number another build of
     Dereth's).

**A land change** (the host updates Dereth, the world's recipe moves, or the land is built again
holding other content) is a new world name: every client takes the new land whole once, or its
player's own build of it, and the old land's folder stays. **A downgrade** (a host going back to an earlier Dereth) is a world name the client may still
hold a folder for: it is played from that folder again. A client keeps the folders of a world's two
lands it played last at each server, and lets the older go.

## 7. Bounds

| | at most | past it |
|---|---|---|
| recipes in a world | 999 | the converter refuses the 1000th |
| the land number | a 32-bit integer | the converter refuses a revision past it |
| publishes over one land on one host | a 32-bit integer of iterations | — |

## 8. Example

A world, `format_version = 2`, `[land] land_format = 1`, its recipe the first in its ledger, built by
a converter of revision 1:

```text
land 1001, world "empyrean-world-newdereth land 1001 6ebc3f0af0c06c4a"
cell file iterations:   base 982, land 983
portal file iterations: base 2072, land 2073
first publish over it:  2074 (and 984 where it changes the cell file)
```

A player who built the same land holds iterations up to 983 and 2073 in its folder for
`empyrean-world-newdereth land 1001 6ebc3f0af0c06c4a`, and is sent what the publish put in 984 and
2074. After the host updates to a converter of revision 2, the land is 2001: another world's name,
sent whole once. A land 1001 built again holding other records (a room's light added) is
`empyrean-world-newdereth land 1001 <other digits>`: another world's name too, sent whole once to the
player holding the land before, rather than never.
