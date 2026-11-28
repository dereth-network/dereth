# A converted land (format 2)

Not retail. A world can be served on a land a converter makes from a server owner's own installs:
New Dereth's is Asheron's Call 2's landmass, converted into an overlay over the Asheron's Call
files (`dereth-art newdereth-world`). The land is never in a world's repository: each host builds it,
and so can each player. This page says how a world names the land it needs, how a land is numbered,
and how a client and a server agree on one, from a world's source format 2. A world of format 1
pins its land's exact bytes instead, and reads as it always has.

**Readers:** `dereth_pack::land` (what a world asks for, the recipe, the land number, `land.toml`);
the converter (`dereth-art`'s `ac2_world`); Lyceum's land check and `lyceum publish`
(`lyceum_foundry::repo_world`, `lyceum_foundry::publish`); the launcher's data set
(`dereth_launch::newdereth`); the client's world folders (`dereth_client_runtime::world_overlay`,
`dereth_client_runtime::ddd`); Empyrean's data patch (`ddd_handler`) and `empyrean-import world check
--land`. Tests: `dereth-pack`'s `land` tests, the converter's format-2 and pinned-conversion tests,
Lyceum's `a_format_2_repository_is_served_on_its_land…`, the client's
`a_land_world_starts_from_the_land_built_here…`, and Empyrean's
`a_player_who_built_the_servers_land_is_sent_only_what_is_served_over_it`.

## 1. What a world asks for

A world of source format 2 (`format_version = 2` in its `world.toml`) names its land by what makes it:

| `[land]` key | what it is |
|---|---|
| `land_format` | The land format the world's rows depend on (§2). Required. |
| `converter_args` | The converter's options; those naming a file (`--vaults`, `--placements`, `--start`, `--vista`, `--scenery-omit`) name one of the repository. |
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
  The same pin holds on every system: a land's number names its content only because the converter
  makes the same bytes everywhere.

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

Either rising raises it, and no two lands share one. Its overlay names its world by it:
`<world key> land <n>` (`empyrean-world-newdereth land 1001`). That name is the overlay's world
alone: a character, the world's listing, its places and everything else that names the world keep its
key.

The converter writes the land in **one iteration** past its base files, and says what land it is
beside its containers in `land.toml`:

```toml
format = 1
revision = 1
recipe = "…"             # the recipe's digest, hex
recipe_generation = 1
land = 1001
world = "empyrean-world-newdereth land 1001"
content = "…"            # the digest of what it holds: for notes, never compared
```

A host's land and a player's land are the same land exactly when their numbers agree, because the
same converter makes the same bytes from the same installs and recipe.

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

## 6. Joining

A client keeps a folder for each world each server serves. A player's launcher hands the Dereth
client the land it built (`--local-land <folder>`).

1. The client answers the data patch's question from the folder of the world it played at that
   server last, naming that world, or names none.
2. A server whose world is another, or a server on a land whose client named none, sends its
   world's name and asks again.
3. Told a land's world it holds no folder for yet, the client starts that folder from the land it
   built when the land's `land.toml` names the very same world, then answers from it.
4. The server compares iterations, as for any world:
   - **the same land:** the client lacks only the iterations of what is served over the land, and is
     sent those records alone, whatever `[dat_overlay] patching` says;
   - **another land** (another converter's revision, or another recipe): another world's name to the
     client, so its folder for it starts empty and it lacks the land too. With the server's
     `[dat_overlay] patching` on, the whole land is sent; off, the client is refused, and tells the
     player which side is behind (a land of a later revision is a newer Dereth's, a later recipe a
     newer world's).

**A land change** (the host updates Dereth or the world's recipe moves) is a new world name: every
client takes the new land whole once, or its player's own build of it, and the old land's folder
stays. **A downgrade** (a host going back to an earlier Dereth) is a world name the client may still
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
land 1001, world "empyrean-world-newdereth land 1001"
cell file iterations:   base 982, land 983
portal file iterations: base 2072, land 2073
first publish over it:  2074 (and 984 where it changes the cell file)
```

A player who built the same land holds iterations up to 983 and 2073 in its folder for
`empyrean-world-newdereth land 1001`, and is sent what the publish put in 984 and 2074. After the host
updates to a converter of revision 2, the land is 2001: another world's name, sent whole once.
