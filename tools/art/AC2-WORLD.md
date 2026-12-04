# New Dereth's land

New Dereth's land is Asheron's Call 2's landmass, rebuilt in Asheron's Call's own formats: AC2's
ground, water and roads at their true size, its trees, plants, ferns and rocks, its placed objects
and buildings, every one of its dungeons, its map names, and one starting area by Cragstone.
Asheron's Call's own landblocks are replaced, its dungeons with them: a world that wants one of
AC1's copies it in from your AC1 files (Lyceum's `pull-dungeon`). The world is a **data overlay**:
a set of records laid over the game's own files, which an Empyrean server serves and patches into
every Dereth client that joins.

AC2's dungeons under an entrance are that building's inside. Every other lies under a block of its
own beyond AC2's landmass, whether or not a portal leads there; `dungeons-ac2.tsv` beside the
overlay folder says which block each went under, and `dungeon-cells.tsv` gives each AC2 dungeon
cell's new cell, for the world to aim its portals.

Nothing of either game is distributed. `dereth-art` builds the world on your machine from your own
installs, and it stays with you and the players of your server.

## What you need

- **Asheron's Call**, the final retail client's files: `client_cell_1.dat`, `client_portal.dat`,
  `client_local_English.dat` and `client_highres.dat` from acclient 00.00.11.6096 (June 2015).
- **Asheron's Call 2**, its end-of-retail files: `cell_1.dat`, `portal.dat`, `local_English.dat`
  and `highres.dat`, as the AC Community Preservation Project archives them and Dereth's launcher
  fetches them.
- **New Dereth's world repository**, checked out. Its `world.toml` says how its land is built
  (`[land]`): the converter's options, the ledger, and the land it pins by its content.
- `dereth-art`, built from this repository at the commit `[land]` names (`converter_commit`):
  `cargo build --release -p dereth-art`. A build takes a few minutes.

The tool checks each file by its SHA-256 (AC1's English strings come in two layouts, the
launcher's and another, and either is taken), and an AC1 file laid out otherwise by the records it
holds, and refuses any other version, so a world built anywhere from the same files is the same
world, byte for byte.

## Build it

```text
dereth-art newdereth-world --world <checkout>/world.toml --dats <your AC1 install> --ac2-dats <your AC2 install> --out ac2-world/overlay
```

It reads its options, the ledger and the files they name from the repository, and refuses a land
that isn't the one the repository pins. It refuses installs whose files are not the expected ones
unless given `--any-install`; the world it makes may then match no one else's. On its standard
output it says first which converter it is, `converter <version>`, its land format and revision
and the content it is pinned to make (`--version` says only those), then what it is doing a line
at a time, `step <what>`, and last `built <folder> <generation>`.

It writes the overlay folder `ac2-world/overlay`:

| File | What |
|---|---|
| `overlay_cell.dat`, `overlay_portal.dat` | The world's records over the two game files. The portal overlay also holds AC2's towns and landmarks, which the map shows, and for a world of format 2 what land it is (below). |
| `world.toml` | The world's own rules: its dungeons are told apart by cell, and it places its own things. |
| `creatures.tsv` | AC2's creatures, each family the creature tables name and every look of it, made into the portal overlay at ids of their own (`0xB000` and on, a block of `0x100` a family): the setup, motion table, combat table, sound table and texture swaps a world's weenie names for each look. |
| `environments.tsv` | Each AC2 cell mesh a building's rooms or a dungeon is drawn with, the environment made of it, and the surfaces its cells name. |
| `looks.tsv` | Each dungeon mesh's surfaces in every look AC2's dungeons dress their kits in, by appearance key (`mesh appearance surfaces`, in the slots of its dungeon environment, the clear one last): a world builder dresses a new room in an olthoi hive's or a haunted hall's look with no AC2 files. A key with no line for a mesh draws it in its own surfaces. |

Beside the folder go `generations.tsv` (the ledger, below), a `README.txt` saying how the world was
made, `stats.txt` and a set of reports in tab-separated text: how the ground was rounded, which
placed objects were left out and why, where ledges were made climbable, and more. The reports are
the same bytes on every build from the same files.

The repository's `converter_args` choose these options:

- `--names off` leaves out the towns and landmarks.
- The land grows by AC2's own scenery as its scenery layer (`docs/formats/50-scenery-layer.md`):
  AC2's scenes on AC2's 10 m vertices, grown by the client and the server alike. `--scenery
  scenes` grows AC1 scenes made of samples of AC2's cover instead.
- `--scenery-omit FILE` lists the AC2 objects the land does not grow (New Dereth's lists the grass
  and the small plants that spread over the ground); with one, every other frill grows. A line
  naming one placement instead, `XXYY/N` (AC2 block `XXYY`'s `N`th placed entity), leaves out
  that one of AC2's statics alone: a stray standing apart from everything it belongs with.
- `--objects FILE` lists AC2 objects (a template, or a drawable entity) to make into setups the
  world's rows wear, in a block of ids of their own so a weenie names the same setup whenever the
  land is built again; `objects.tsv` beside the overlay says which setup each became (New
  Dereth's lists its market shop doors).
- `--frills on` grows all of AC2's small plants with the cover, and `--frills off` none of them. By
  default the cover is AC2's trees, bushes and rocks, and those of its small plants that stand on
  one stem or a narrow foot: its grass, leaf litter, roots and the plants that spread over the
  ground are left out, as they would float or sink where the ground bends under them.
- `--sky ac1` keeps AC1's own sky. By default the world has AC2's: its seven days, its sun, moon,
  stars and clouds, colored by the hour as AC2 colors them (the overlay's sky tints, which Dereth
  draws). `--sky-day 1` to `7` keeps one of AC2's days alone.
- `--levels 2` or `3` gives placed objects more levels of detail (one by default).
- `--table ac2` keeps AC2's own height table instead of one fitted to the converted land.
- `--vaults <list>` puts the AC2 dungeons the list names under the AC1 blocks it says (Arwic's
  vault under its entrance), and `--placements <file>` writes the things the world places itself
  as `placements.tsv`, which the server places.
- `--start <file>` puts the starting area near the point the file gives.
- `--any-install` builds from other files than the expected ones, as on the command line.

### A new land: the ledger

A client keeps a world's records and is sent them again only when the world holds newer ones. So
every build that changes the world's content must be numbered past the last. The repository's
ledger (`[land] ledger`) lists each content built so far with its number. A build of other content
than the one the repository pins is refused unless `--new-land` says it is a new land: the ledger
then numbers it the next generation. Commit the ledger with the new pins, so every later build
numbers it alike; a changed world numbered from an older ledger can't reach the clients that hold
the old one.

### A land by format (worlds of format 2)

A world of source format 2 names its land by what makes it, not by its bytes: the land format its
rows need (`[land] land_format`) and its recipe, the converter's arguments and the files they name,
numbered in its recipe ledger (`[land] recipes`). The converter builds the land only in the format
the world names, numbers it by its own revision and the recipe's generation (land `revision × 1000 +
recipe`), names its overlay's world by that number and the first sixteen hex digits of what the
land holds (`<world key> land <n> <c>`), and says what land it is in a record of its portal overlay.
Any host's build, and any player's, of the same recipe by a converter of the same revision makes
the same land, so a player who built it is sent only what the server serves over it; a land built
again holding other content is another world, which a player holding the land before is sent. A new recipe is added to the ledger by its author's `--new-land` build.
`newdereth-world --version` says the converter's land format and revision, and the content it is
pinned to make of the test sets.
[docs/formats/52-converted-land.md](../../docs/formats/52-converted-land.md) has the whole of it.

## Serve it

Point Empyrean at the overlay folder in `empyrean.toml` ([SETUP.md](../../empyrean/SETUP.md),
"Serving a converted world"), beside your usual world database:

```toml
[server]
dat_files_directory = "<your AC1 install>"

[dat_overlay]
path = "ac2-world/overlay"
patching = true
```

The server reads the world as your AC1 files with the overlay over them, reads the world's rules
from `world.toml` (it places no world-database content on this world's land, only what the world
places itself), and publishes the world's towns and landmarks to the map. Players' clients take the overlay from the
server the first time they join: about 125 MB, a minute or so on a local network. Open the server's
TCP port as well as its UDP ports so the stream can use it (SETUP.md, section 3.5).

## Play it

Connect with the Dereth client as to any Empyrean server. The first login streams the world, then
puts you in it. A new character starts at Cragstone. The map shows AC2's towns and landmarks.

A client keeps each world's records in its own folder for that server, so the AC2-in-AC1 world
never changes your client's AC1 files. If a server rebuilt its world without its ledger, clear the
client's kept copy for that server to take the new one.

To look round the world with no server, give the client the overlay folder:

```text
dereth-client --dat-dir <your AC1 install> --overlay-dat-dir ac2-world/overlay --explore "camera 0x5C8C [96 96 110] yaw 0 pitch -1.2"
```

That starts the camera over Cragstone.
