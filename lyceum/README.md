# Lyceum

Lyceum is the Dereth Network's world builder. Its editor draws a world as the Dereth client draws
it and saves every change as the source of a content pack. The Foundry compiles those packs into a
world that Empyrean serves, or exports it for ACE or GDLE. The `lyceum` command runs the Foundry
from a terminal. (Maila was Master of the Lyceum at Knorr, where makers learned to forge with
pyreal in the foundries.)

| Folder | Package | What it is |
|---|---|---|
| [`editor/`](editor/) | `lyceum-editor` | the editor |
| [`crates/foundry/`](crates/foundry/) | `lyceum-foundry` | the Foundry: the pack format, the compiler and its checks, the edits, the indoor cells, bake and import |
| [`cli/`](cli/) | `lyceum-cli` | the `lyceum` command |
| [`crates/annals/`](crates/annals/) | `lyceum-annals` | a world of months read whole: what everything was in any month, and a change tried over it |
| [`sample/`](sample/) | | a one-pack world to start from |

Lyceum is built on the shared crates and the client's drawing. It runs Empyrean as a separate
program when you play a world.

## Getting started

A release has the editor, the `lyceum` command, and Empyrean and its import tool beside them. The
Dereth Network launcher can download it for you and manage your worlds (its Lyceum page).

Start the editor with no world to get its start screen: recent worlds, open a world, a new world
from the sample, and the client folder worlds are drawn over. Or name a world:

```text
lyceum-editor <world.toml> [--dats <client folder>] [--classic-dats <folder>] [--landblock <XXYY>]
cargo run -p lyceum-editor -- lyceum/sample/world.toml --dats <your client folder>
```

A world built on Infiltration's files is drawn from `portal.dat` and `cell.dat`, beside the
client's files or in the folder `--classic-dats` names.

To play a world, Play and Live need its world database. Download it once with the button at the
top (you can keep editing meanwhile). It goes into Empyrean's per-user cache, and an existing one
is reused. Development builds use the server programs built beside the editor, or the folder
`--empyrean` names.

The editor keeps its settings in its own folder (`Dereth/lyceum` beside the client's). It reopens
where you left off: the window, the panel layout (`lyceum-layout.json`), and each world's camera,
tool and dungeon (`.lyceum-place.toml` beside the world; a world repository's in the cache), unless the command line names a
landblock. To change the words it shows, put a `lyceum-text.toml` with just the lines you want in
its settings folder; `lyceum-editor --write-text` writes every line to start from, and
`--overwrite` replaces an existing file.

## The editor

The world view takes the left three quarters of the window. On the right are the Tool, Map,
Nearby, Hierarchy, Dungeons, Quests and Loot tabs, and below them Inspector, Definition (the selected weenie)
and Log (the checks' findings and every status message). Choosing a tool brings the Tool tab
forward. Any tab can be dragged elsewhere.

The top bar has Select, Place, Spawn and Terrain; Undo and Redo; Play, Live and Settings; Save;
and the flying speed. The camera keeps two speeds, 10 m/s indoors and 100 m/s outdoors, each as you
last set it with the buttons or the wheel. Settings picks the playtest's interface, walking or
flying, the key hints and the UI scale. The status bar shows the landblock and position, the
Collision, Local Axes and View switches, and the unsaved edits or when you last saved.

The selection's handles move it along its own right, forward and up, or along east, north and up
with Local Axes off (L). H puts the selection at the point under the pointer, and C (or Move to
Camera) where the camera is; something standing on the ground stays on it. A search for an id
lists what it finds by id.

With Collision on, the camera slides along the ground, walls and objects, as a walking character
slides along a wall, stops in corners, and passes through doors. Low along the ground it steps over
small lips and up stairs, as a character does, and stays at the height it stepped to. Ctrl+D (or
Duplicate) copies the selection beside itself.

### Weenies

Definition shows the selected weenie without changing it: its kind and whose it is, its fields in
plain words, what it carries, casts, spawns and says, where it appears, and every property, folded
at the bottom. Click Edit, or double-click a value, to open it in the Editor tab. The Editor
floats over the world view, docks anywhere and closes with its ×. It stays on its weenie while the
selection moves, with Back and Forward through the weenies it has shown, and its menu makes new
weenies or puts one back as saved. Editing one of the server's weenies asks first: change it in
this world, so every copy changes, or make a copy of your own.

### Loot

The Loot tab lists every loot table: death treasures (what a creature drops) and wielded
treasures (what it is made wearing and wielding), the server's and the packs'. Each shows whose it
is, what it gives and how many weenies use it. Open one to see its fields and every weenie that
drops it, wields it or makes it as a generator's treasure; a click opens that weenie. A server's
table is changed with Change it in this world (the pack gets its own copy) and Put back the
server's. New death table and New wielded table make tables of the pack's own, and Make a copy
copies one, each named as typed beside it (the pack names it by that symbol, and the build numbers
it); Delete takes the pack's own away once nothing uses it.

A death treasure's tier, quality, heritage and each group's chance, least, most and mix are set in
place, each mix by what it makes. A wielded treasure is shown in sets, as the server draws them:
each entry's chance in its set in percent, what each set makes nothing at, and under an entry the
sets drawn when it is made. With Live running, Roll it has the editor's world draw the table, making
nothing, and lists what it would make. A generator's treasure entry shows as the loot table it
names, and opens it in the tab. In the weenie editor, a creature's Loot (in Items) and Wielded loot
(in Creature, over what it has equipped) choose its tables, each with a link to the tab.

### Characters

Characters, opened from Play's ▾, lists the world's playtest characters, one recipe each in
`characters/<name>.toml` beside the world. The top row chooses the recipe and acts on its
character: Play As, Reset, Delete and Export. Under it are the recipe's heritage, gender, level
(with the levels of the monsters around the camera), archetype (Heavy, Light, Finesse or Two
Handed melee, Dual Wield, Heavy Weapons and Shield, Archer, War Mage, Void Mage, Summoner), Save as
archetype, and where it starts. The server makes a character a player of that level could have:
the level's real experience and skill credits, spent as the archetype spends them, and gear like
the place's loot that it can wield. The archetypes share their ranks as players of each kind did
at the end of retail. The line under them says whether its numbers add up.

Build shows the skill credits and experience, then the attributes and vitals with their values, or
every skill as untrained (U), trained (T) or specialized (S) with its value. Tweak changes the
innate attributes and the weights the ranks are spent by. Save as archetype keeps the recipe's
choices as your own archetype, with your settings, so every world offers it.

Items chooses the gear: for its level (loot of the tier its level hunts, or the place's when
higher), Better (a tier up, with jewelry and a cloak), a chosen tier, Starter, or None; and the
kit. With Live on, it shows the gear the server rolls for the recipe before anything is made, and
each slot can be rolled again or filled with the weenie chosen in the spawn browser; Play As and
Reset make what it shows. The character also carries its kit and what is added under Carried: Add
picks from the weenies a player can keep in a pack, or drag one from the spawn browser onto Items.
Start at puts it at the camera, in front of the selected object, at the dungeon's entrance, or
where it was left.

Augments lists each augmentation with what its gem costs in this world's database; that experience
comes out of the build's. It says how many characters of the level had at the end of retail, and
warns past that, without refusing. From level 200 a character can earn luminance and buy auras
from Nalicana and one Seer. Quests holds the titles it has (the first is shown), Quest skill
credits, and the quests it has solved; the quests the dungeon's portals and the place's NPCs check
are listed under them, each a click from being added.

Play As plays as the character chosen. The server makes a new character itself, with no trip
through the creation screens. It makes the character again when its recipe changed; otherwise it
carries on as it was left, with what it found and learned. Reset makes it from its recipe now.
Another heritage or gender gives the character a new body where it stood. Templates from earlier
versions become recipes the first time a world opens, without their typed values.

Export writes the character, as the editor's server holds it, to
`export/characters/<name>.empyrean-character` in the world's output folder. Another Empyrean world
imports it with its console's `import-character`, when its operator allows imports, after checking
the character's era, items and stats.

### Placing scenery

The scenery browser has Recent and Favorites shelves, a search box, a filter by kind of model and
one by your own tags. The star on a tile adds or removes a favorite, and right-clicking a tile
edits its tags; these are saved in `.lyceum-browser.toml` beside the world. Click to place the model
on the ground, or on top of whatever is under the pointer.

### Buildings

Buildings are one of the browser's kinds: every building the world places, most common first,
with houses named Cottage, Villa and Mansion. A building is dropped whole, with its rooms and doors.
Its card picks the layout, where there are two, the furniture (like a town's copy, or bare), and
for a house whether players can buy it.

The ghost snaps to where the retail copy stands in its land cell (Shift places it freely, R turns it
a quarter). The land cell is outlined green where the drop is allowed and red where it isn't, with
the reason. A mansion drops with the three buildings it always stands with. The ground under a drop
is leveled and the scenery inside it cleared. Moving or deleting a dropped building takes its
doors, steps, porches, contents and level ground with it, as one step.

### Dungeons

Dungeons are a mode. Click one in the Dungeons tab to go in, at the place its portals drop you. New
dungeon starts one on the open sea floor, near a landblock you type or near the camera. Leave goes
back. Inside, the world view draws only the dungeon. The Grid tab shows it one floor at a time, and
the Cross-section under the world view shows its floors from the south. Both zoom with the wheel
and pan with a right drag. The world's own dungeons sit on a grid of 10 m squares, in quarter turns,
with floors 6 m apart.

The dungeon's card heads the Tool tab: its name, Leave and Delete, and a new name and look (the set
of textures several of the world's dungeons share). With Select, the look's pieces are listed under
it, each a whole room, drawn as a floor plan and grouped by shape: dead ends, corridors, corners, T
junctions, crossings, rooms, stairs and ramps, shafts and ceilings. A pack's own pieces show in
every look.

Click a free doorway or an empty square on the grid to list the pieces that fit there, best first.
Hovering one shows its ghost on the grid and in the world view; click to set it. Or choose a piece
and click a green square (R turns it). Delete removes the selected room with what's in it, freeing
its doorways.

Choosing another look restyles the whole dungeon. A new name renames the portals that lead in too;
quests, books and dialogue keep the old name. Deleting a dungeon removes its rooms, their contents
and the portals to it, after you confirm.

Anything you place in a room belongs to it and moves with it. A door set by a doorway stands in it,
facing through; anything else lands on the floor, or against the wall clicked. A portal's card
sends it into a dungeon or to the camera's position.

In a world repository, **Pull a dungeon from another world** (in the Dungeons tab) brings an AC1
dungeon in from a world over AC1's files: what that world places in it becomes the layer's rows,
with a portal into it where you stand. The cells aren't copied. AC2's land keeps AC1's dungeons
under it, and a dungeon whose cells differ between the two worlds is refused. What's left to you is
listed: exits that lead onto AC1's land, to re-aim. The classes the repository lacks are added to
its library list (`library.txt`), for its library to copy.

### AC2's dungeon kits

Asheron's Call 2's dungeons are built from shared pieces, and Lyceum can build with six of its
kits: `basic` (stone halls and rooms), `fancy` (a palace's), `tomb` (rough stone tunnels and
vaulted rooms), `mine` (timbered tunnels), `castle` (a castle's halls, great rooms and towers) and
`cave` (rock tunnels that bend, fork and climb), at AC2's own size. They are made from your own
Asheron's Call 2 install: start the editor with `--ac2-dats <your AC2 folder>`, and build with
`lyceum build --ac2-dats <folder>`. On New Dereth's land, which already holds every kit piece, a
world uses the land's own pieces instead: no install is needed for them, a new dungeon's rooms are
the land's, and each piece keeps the one look the land has for it. The kits' lights still come
from the install when it is given.

- **A dungeon is AC1's or AC2's**, never both. A new dungeon asks which game it is built of;
  choosing **Asheron's Call 2** asks for the kits in the pack being edited (it writes
  `records/ac2.toml`). From its first room on, its rooms decide. An AC2 dungeon offers only AC2's
  kits, the one chosen in its **Kit** row, named for what they are; at a doorway, every AC2 kit's
  pieces that fit there, as AC2 joins its kits.
- **Looks.** An AC2 dungeon is made in one of its kit's looks, those AC2's own dungeons draw it
  in: `own`, `haunted` and `emplite` for basic; `own` and `broken` for fancy; `own` for the tomb;
  `own` and `haunted` for the mine; `own` and `human` for the castle; `own`, `coldstone`,
  `seashore`, `greystone`, `carved rock`, `ice`, `volcano`, `olthoi`, `volcano 2`, `chaos`, `red`
  and `dark` for the cave (`red` and `dark` for its second set, the pieces named `a`). The
  **Look** row chooses it before the dungeon's first piece; from then on the dungeon keeps it,
  every piece added takes it, and it can't be restyled. On a land converted from AC2, the kits'
  looks are those the land lists.
- **Halls** fit like any piece. Basic's and fancy's are two 10 m squares a side, with 10 by 9 m
  doorways in the middle of their sides, and their floors are 10 m apart. The tomb's grid is 15 m
  squares, a hall a square, and its floors are 12 m apart. The mine's is 20 m squares, a tunnel a
  square; its `to basic` piece joins a mine to one of basic's halls. The castle's is 20 m squares,
  a hall a square, its floors 10 m apart; its `to tomb` and `to fancy` pieces join a castle to a
  tomb's hall and to a fancy one.
- **Caves** stand on no squares. The first piece goes where you click, and every other is set at
  a doorway, each fit marked where it would stand: bends of an eighth of a turn turn the next
  piece with them. Its tunnels are 20 m, `small` 10 m and `large` 30 m, with `wide` ones of each;
  `to small` and `to large` pieces join one size to the next, and `to tomb` a cave to a tomb's
  hall. A cave's space is the rock its pieces wall in, not their boxes, as AC2 lays them close.
  Its entrance from the land and its two great rooms are not in the kit yet.
- **Rooms** are built of tiles a square a side and a floor tall. **Room** lays a whole room in one
  step, east by north squares, floor and ceiling: against the doorway chosen on the grid, with the
  doorway tile in the middle of that wall, or from the square chosen. A tomb room is entered
  through a room entrance, as in AC2's own tombs: laid against a hall, it stands a square back
  with the entrance between, and it can meet only one hall. By hand, a tomb is offered only the
  joins AC2's own tombs make: a room tile meets another or an entrance's room side, never a hall.
  The mine has no room tiles, and the castle's rooms are whole pieces, 40 and 60 m across; its
  towers stack, bottom, middles and top, a floor apart.
- **Lights.** Each kit offers the lights its own AC2 dungeons use most, by color. Choose one and
  click in a room; it stands 3 m up. A room whose lights, with those of the rooms it sees, are more
  than the 40 the client keeps is warned of.

A dungeon of AC2's pieces is reached by portal, as any dungeon is.

### Play and Live

Start Live, then Play to take control of a character at the edit camera, in the editor's own window.
F8 goes back to editing at the same camera while the character stays connected; Escape still opens
the game's menus. Play resumes the character, and stopping Live ends the session.

While Live runs, each edit is published when the drag or brush stroke ends, and Undo publishes too.
The server and the client take the same numbered overlay, and only the affected landblocks are
rebuilt. A server's weenie, quest, loot table or spawn put back is the server's own again at once.
A publish the server or the client refuses reports its error and leaves the world as it was.

The playtest characters are in Characters (above). The server keeps its databases in
`.playtest/world` beside the world (`--live-dir` picks another), and a second editor can't open the
same playtest folder while its server runs.

## A world

```toml
# world.toml
key = "my-world"             # the world's key; the overlay records it
era = "eor"                  # eor (default), infiltration, or newdereth (on New Dereth's land)
packs = ["mypack", "other"]  # the load order, folders relative to this file
imports = []                 # overlay folders made by import, laid under the packs
out = "build"                # where build writes, relative to this file
[land]
spacing = 8                  # meters between the land's vertices: 24 (the files'), 12 or 8
[ids]
wcid = 100000                # where new weenie class ids start
[calendar]
starts_at = "2026-12-01T00:00:00Z"  # a New Dereth world's: its calendar's first day, in UTC
```

`lyceum new <folder>` makes a world from the sample; `--empty` makes an empty one,
`--era infiltration` an Infiltration one, and `--spacing 12` or `8` one on a finer land.
`--on <overlay>` starts an empty world on the world another tool made (the AC2-in-AC1 world's
overlay folder, for one): it is the world's import, its land and grid are the world's, and a build
carries its rules, place names and placements (`world.toml`, the land's places record or an older
land's `places.tsv`, `placements.tsv`) into the world's own overlay. `--era newdereth --on <New Dereth's land>` makes a New Dereth world: it
plays New Dereth's rules over the end of retail's files and world database, and its calendar starts
on the first of the month it was made in (`[calendar]`), which Live and an export for Empyrean give
the server.

**A finer land.** A landblock is always 192 m of eight 24 m land cells; a world's land spacing cuts
each cell side into 1, 2 or 3 steps, so the world keeps its size and gains detail. A world set
finer than its files is built over a copy of their land laid on the finer grid: the cell corners
are the files' own, the ground between them keeps its shape to within a meter, and every vertex can
then be raised, painted and given a road. The overlay then holds every landblock (about 75 and 140 MB
at 12 and 8 m) and a build takes longer. A world whose imports already lay a finer land
(the AC2-in-AC1 world's, for one) takes its grid from them, and a spacing it sets must match.

A world is built on one era's files and refused over another's. An Infiltration world is built over
`portal.dat` and `cell.dat` from February 2005, in those files' own layout, and its content goes
over that era's world database. A bake, and so an ACE or GDLE export, writes only end-of-retail
files.

New ids are taken above the highest the files hold in each range. Weenie class ids start at
`[ids] wcid` (100,000 by default, above every class id in the end-of-retail world database), and
instance ids count down from the top of their landblock's range. `world.lock` keeps every id it
gives, so a rebuild gives the same ones. **A world travels with its `world.lock`**: commit it, and
copy or ship it with the world. Without it a build numbers everything afresh, so a dungeon's cells,
for one, can all take other ids (cells made one at a time are numbered in the order of their names).
A lock kept after its world's sources were deleted still holds their ids, so new cells made then
take numbers after them.

A world is a list of content packs, each a folder of text and pictures: new records and models,
changes to landblocks, and the server's content as ACE's SQL. [PACKS.md](PACKS.md) is the
reference for their format, for edits written as text, and for what happens when two packs set the
same thing differently (an `[[override]]` in `world.toml` says which wins).

### Upgrading

World and pack sources declare `format_version = 1`; unversioned sources still read. `lyceum
upgrade <world.toml> --check` previews an upgrade, and `lyceum upgrade <world.toml>` does it,
keeping comments and content. It validates every pack first and saves each original beside it as
`*.toml.before-upgrade` (and `world.lock.before-upgrade`). Assigned ids don't change. A source in
a newer format needs a newer Lyceum.

## A world of months

A world of months, as the official one is, is a base and a line of dated patches. `lyceum month`
reads it as it stood in any of them, and `lyceum change` changes it from a month on. The first time
takes up to a minute; from then on it takes a second or two.

```text
lyceum month find <world.toml> 2012-02 "Weapon skill = Heavy Weapons" --show Damage --most 20
lyceum month show <world.toml> 2012-02 "weenie 339"
lyceum month faults <world.toml> 2012-02 --of missing
lyceum change add <world.toml> work.toml changes.txt
lyceum change check <world.toml> work.toml
lyceum change make <world.toml> work.toml --out bows.world-change.zip
```

where `changes.txt` says what is to be done, to which things, and why:

```text
in June 2003

# Bows cost a tenth more
for kind:weenie Weapon Skill = Bow, Crossbow
because the shops of the time asked more
Value × 1.1
```

A change is carried through the later months that change the same list, and stops where a month says
otherwise. Where a later month's world is known from a file, that stands, unless the change is held
past it. `lyceum change write` puts it in the world's own files, in a pack of the month's own.

To have a server play a month with a change in it, without waiting for every month before it to be
put together:

```text
lyceum month rows <world.toml> 2003-06 <new folder> --with work.toml
empyrean-import world host 2003-06 --rows <new folder> --out <server folder>
```

## The `lyceum` command

```text
lyceum new <folder> [--empty] [--era eor|infiltration] [--spacing 24|12|8 | --on <overlay>]
lyceum upgrade <world.toml> [--check]
lyceum build <world.toml> --dats <dir> [--out <dir>] [--after <overlay>] [--check]
lyceum validate --dats <dir> [--overlay <dir>] [--sql <file or folder>] [--world <sql>] [--schema <json>]
lyceum edit <world.toml> --dats <dir> --edits <file> [--pack <name>] [--weenies <sql>] [--dry-run]
lyceum edit <world.toml> --dats <dir> --weenies <sql> add-building <model> <landblock> <x> <y> <heading>
            [--layout <n>] [--furnished <XXYY/n> | --bare] [--plain] [--pack <name>] [--dry-run]
lyceum template --world <sql> --class <n> --name <symbol> [--blank] [--out <file>]
lyceum bake --overlay <dir> --dats <dir> --to <dir> [--touched-only]
lyceum export <world.toml> --dats <dir> --for empyrean|ace|gdle --out <dir>
              [--era eor|infiltration] [--world-sql <dump>] [--empyrean <dir>] [--gdle-quests <file>]
lyceum import --base <dir> --world <dir> --out <dir> --world-key <key> [--iterations revision|world] [--verify]
lyceum facts <world.toml>
lyceum pull-dungeon <from-world.toml> <landblock> --into <world.toml> --dats <dir> --schema <json>
            [--database <dump>] [--on <overlay>] [--pack <name>] [--alongside] [--dry-run] [--no-library]
            [--cells-only] [--entrance <cell>,<x>,<y>,<z>[,<heading>]] [--portal <class>]
lyceum month list <world.toml>
lyceum month find <world.toml> <month> <question> [--show <field>,...] [--most <n>]
lyceum month show <world.toml> <month> <thing>
lyceum month faults <world.toml> [<month>] [--of missing|not-in-game|apart|misnamed|twice|ungiven]
lyceum month rows <world.toml> <month> <new folder> [--with <change>]
lyceum change add <world.toml> <work> <text> [--month <month>] [--dry-run]
lyceum change check <world.toml> <change>
lyceum change write <world.toml> <change> [--keep-mine] [--dry-run]
lyceum change make <world.toml> <work> --out <file> [--title <text>] [--credit <name>] [--account <name>]
lyceum change answer <world.toml> <change> <said> [--out <file>] [--work <file>] [--text <words>]
lyceum layer <manifest> [--out <container>] [--check]
lyceum fit --dats <dir> --model <id> [--overlay <dir>] [--against <id>] [--grid <n>] [--directions <n>]
lyceum --version
```

It exits 0 on success, 1 when `build --check` finds the build stale or `validate` finds a fault,
and 2 for a usage or input error.

- **`build`** compiles a world's packs over the era's data files in `--dats`. It writes the overlay
  (the records the world adds and changes, kept beside the data files, never in them) to
  `<out>/overlay`, the server's SQL to `<out>/sql`, and the lockfile beside `world.toml`. Nothing is
  written while there are conflicts or a record fails the checks. `--check` builds into a scratch
  folder and says whether the output is current. The same sources and files always give the same
  bytes. `--after` names the overlay the world was last published with, so the new one is its next
  revision and a server patches players with only what changed.
- **`validate`** runs the checks over a set of files, with or without an overlay. `--sql` also
  checks that the records an SQL file or folder names are in the files. A static placed inside a
  building is a warning.
- **`edit`** applies text edits ([PACKS.md](PACKS.md)) to a world's pack (`--pack`, the last
  by default) and saves them as its sources, as the editor would. `--weenies` names ACE SQL for
  the server's weenies. `--dry-run` saves nothing. `add-building` drops one building from the
  command line; `--plain` makes a house a building players can't buy.
- **`bake`** writes an overlay into copies of the files in `--dats`, in `--to`, checking each copy.
  `--touched-only` copies only the files the overlay changes. The originals are only read.
- **`export`** writes a world out for another server (below).
- **`import`** takes any modified set of data files (another editor's output, a custom world's
  files, of either era) apart against their base, into an overlay folder a world can list under
  `imports`.
- **`month`** lists a world's months, finds what a question asks for in one of them, shows a thing
  as it stands there, tells what is wrong with it, and writes it whole for a server to be made of.
  **`change`** adds changes to a piece of work from a text, checks what they do, makes the file to
  send, answers one and writes one into the world ([A world of months](#a-world-of-months)).
- **`facts`** prints what a world changes as one line of JSON, from its sources alone: its key,
  era and packs, the landblocks with terrain edits, the statics, buildings, dungeons and rooms, the
  spawns and weenies, and the new pictures and models.
- **`pull-dungeon`** pulls a dungeon into a world repository, as the editor's Dungeons tab does:
  its cells, copied from the source's files under its own landblock (or, when the repository's
  world holds cells there, the nearest that holds none, every row it writes renumbered to match),
  and what the source places in it. A copy moved to another landblock re-aims the repository's
  weenies of the portals into it, as the layer's rows of them; the ways in it holds no weenie of
  are reported. A world that holds the same cells already keeps them.
  `--cells-only` copies the cells and places nothing.
  `--database` is the source world's server database (the newest cached one by default),
  `--schema` what `empyrean-import schema` writes, `--on` the repository's land. `--entrance`
  places a portal into the dungeon (the source's commonest, or `--portal`). `--alongside` adds to
  what the repository places there already. The classes the repository lacks are added to its
  library list (`library.txt`), unless `--no-library`. `--dry-run` writes nothing.
- **`layer`** packs Dereth's own client layer (below).
- **`fit`** compares a new model's collision with its drawing ([PACKS.md](PACKS.md), New models).
- **`template`** starts a new weenie's SQL from an existing class in the world database.

Try it on the sample, a world with one pack (statics west of Holtburg, a hill on a landblock edge,
a new texture and an NPC wearing it):

```text
cargo run -p lyceum-cli -- build lyceum/sample/world.toml --dats <your client folder>
```

## Exporting a world

`lyceum export` writes a world out for another server, into a folder that is new, empty or an
earlier export. A `README.txt` there says where each part goes and what players need.

| For | What it writes |
|---|---|
| Empyrean | `world.pack`, the era's world database with the world's content in it; `overlay/`, the world's changes to the data files; `sql/`, the world's content |
| ACE | `dats/`, the changed data files, baked; `sql/`, the world's content laid out as ACE's content folder (its loot tables to load with MySQL) |
| GDLE | `dats/`, as for ACE; `json/`, the world's weenies and spawn maps as GDLE's files; `quests.json`, the quests the world adds or changes; `wieldedTreasure.json` and `treasureLoot.json`, its loot tables, to merge into GDLE's own |

Empyrean and GDLE exports run `empyrean-import` (from `--empyrean`, or beside `lyceum`) over the
era's world database: `--world-sql`, else the newest in the download cache, downloaded if there is
none. `--era` picks the end of retail's (`eor`, the default) or Infiltration's. Retail clients read
only plain files, so their players need the baked data files; Empyrean patches Dereth clients
itself.

GDLE reads all its quests from one `quests.json`. Give the server's own with `--gdle-quests` and
the export merges the world's quests into it, listing in its README which quests were added,
replaced and removed. Without it, `quests.json` holds only the world's quests, and the README says
how to merge them.

## Dereth's own records

The same tool packs Dereth's client layer, the pictures the client draws over the portal files
beneath any world's overlay:

```text
cargo run -p lyceum-cli -- layer core/client-runtime/assets/classic-portal/pack.tsv
cargo run -p lyceum-cli -- layer <manifest> --check
```

The client builds the classic portal's layer in from `core/client-runtime/assets/classic-portal/`,
and `cargo test -p lyceum-foundry` fails while that container doesn't match its manifest.

The opt-in connected-play test runs with `--features live-server-tests --test gpu`, with
`EMPYREAN_SERVER_BIN` naming the built server (its importer beside it), `EMPYREAN_WORLD_SQL` the
world SQL dump, and `DERETH_TEST_DAT_DIR` the data files.
