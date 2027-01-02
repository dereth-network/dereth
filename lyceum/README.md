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
| [`crates/desk/`](crates/desk/) | `lyceum-desk` | the workspace such a world is changed in |
| [`crates/window/`](crates/window/), [`crates/widgets/`](crates/widgets/) | `lyceum-window`, `lyceum-widgets` | its window, its tables and its forms |
| [`crates/stage/`](crates/stage/), [`crates/dats/`](crates/dats/) | `lyceum-stage`, `lyceum-dats` | its map, and each month's own data files |
| [`crates/looks/`](crates/looks/) | `lyceum-looks` | how a weenie looks and moves, and pictures of it |
| [`crates/play/`](crates/play/) | `lyceum-play` | a month played while it is being changed |
| [`sample/`](sample/) | | a one-pack world to start from, and a world with armor of its own (`old-yalaini-plate/`) |

Lyceum is built on the shared crates and the client's drawing. It runs Empyrean as a separate
program when you play a world.

## Getting started

A release has the editor, the `lyceum` command, and Empyrean and its import tool beside them. The
Dereth Network launcher can download it for you and manage your worlds (its Lyceum page).

Lyceum has two windows, and a world may be open in both at once. Each shows what the other saves
within a few seconds:

- **[Edit Land & Dungeons](#edit-land--dungeons)** changes the ground, scenery, buildings and dungeons.
- **[Edit Content](#edit-content)** changes creatures, items, quests and where they are, month by month.

| Your world | Opens in |
|---|---|
| starts from a month of Dereth, such as May 2014 | both |
| is on New Dereth's land | both |
| has Dereth's own months | Edit Content; its land can't be changed |
| is made of packs, as the sample is | Edit Land & Dungeons |

The launcher has a button for each. From a terminal:

```text
lyceum-editor <world.toml> [--dats <client folder>]... [--classic-dats <folder>] [--landblock <XXYY>]
lyceum-editor --months <world folder>
cargo run -p lyceum-editor -- lyceum/sample/world.toml --dats <your client folder>
```

The first opens Edit Land & Dungeons and the second Edit Content. A world that starts from a month
may need `--dats` more than once: its land is made from the last client's files and that month's own.
Started with no world, the editor shows its start screen, with your recent worlds and the sample.

### Change the land of a world that starts from a month

1. In the launcher, make the world: Lyceum, **New World**, **A Month of Dereth**.
2. Press **Edit Land & Dungeons**. Or, in Edit Content, right-click a place on the map and choose
   **Edit Land Here**.
3. Change [the ground](#the-ground), [scenery](#placing-scenery), [buildings](#buildings) and
   [dungeons](#dungeons).
4. Press Play to walk there. It saves first.
5. Everyone who stands on ground you move goes with it, while **Things follow the ground** is on. If
   somebody was left behind, open **Possible Problems** in Edit Content, choose **Above or below
   ground**, and press **Put All on the Ground**.
6. To play it with others, press **Host This** in the launcher.

Your changes are in your world's own update, which comes after the month you started from: a world
from May 2014 has them in its **First Update**, in June 2014. May 2014 itself stays as it was, so host
First Update to see them.

Dereth clients can play such a world from any month. The retail client can only when the world starts
from May 2014.

### Files and settings

A world built on Infiltration's files is drawn from `portal.dat` and `cell.dat`, beside the
client's files or in the folder `--classic-dats` names.

Play needs a world database. In a world that starts from a month, Lyceum downloads it itself. In
others, download it once with the button at the top; you can keep editing meanwhile. Development builds
use the server programs built beside the editor, or the folder `--empyrean` names.

The editor keeps its settings in its own folder (`Dereth/lyceum` beside the client's). It reopens
where you left off: the window, the panel layout (`lyceum-layout.json`), and each world's camera,
tool and dungeon (`.lyceum-place.toml` beside the world; a world repository's in the cache), unless the command line names a
landblock. To change the words it shows, put a `lyceum-text.toml` with just the lines you want in
its settings folder; `lyceum-editor --write-text` writes every line to start from, and
`--overwrite` replaces an existing file.

## Edit Land & Dungeons

The world view takes the left three quarters of the window. On the right are the Tool, Map,
Nearby, Hierarchy, Dungeons, Quests and Loot tabs, and below them Inspector, Definition (the selected weenie)
and Log (the checks' findings and every status message). Choosing a tool brings the Tool tab
forward. Any tab can be dragged elsewhere.

The top bar has Select, Place, Spawn and Terrain; Undo and Redo; Play, Live and Settings; Save;
and the flying speed. The camera keeps two speeds, 10 m/s indoors and 100 m/s outdoors, each as you
last set it with the buttons or the wheel. Settings picks the playtest's interface, walking or
flying, the key hints and the UI scale. The status bar shows the landblock and position, the
Collision, Local Axes and View switches, and the unsaved edits or when you last saved. Closing with
unsaved changes asks whether to save them.

In a world that starts from a month, creatures, items, quests and loot are changed in Edit Content.
Definition still shows a weenie, with a button that opens it there. There are no Quests and Loot tabs,
no World data menu, no Characters and no Live, so the sections on those below don't apply. On New
Dereth's land only the weenie editor and the Quests and Loot tabs are missing, until you turn on
**Show Content Tools** in Settings.

The selection's handles move it along its own right, forward and up, or along east, north and up
with Local Axes off (L). H puts the selection at the point under the pointer, and C (or Move to
Camera) where the camera is; something standing on the ground stays on it. A search for an id
lists what it finds by id.

With Collision on, the camera slides along the ground, walls and objects, as a walking character
slides along a wall, stops in corners, and passes through doors. Low along the ground it steps over
small lips and up stairs, as a character does, and stays at the height it stepped to. Ctrl+D (or
Duplicate) copies the selection beside itself.

### The ground

Press Terrain at the top (the mountains, or 3), choose a brush in the Tool tab, and drag over the
ground with the left button:

| Brush | What it does |
|---|---|
| **Raise**, **Lower** | moves the ground up or down, by **Steps** each time |
| **Flatten** | levels it |
| **Smooth** | evens out bumps |
| **Terrain** | paints grass, sand and so on; **Fill** covers all joined ground of one kind |
| **Scenery** | chooses what grows there |
| **Road** | **Add Road** or **Remove Road**; **Line** lays one between two clicks |

**Radius** sets how wide the brush is. With **Things follow the ground** on, statics and spawns you
added move with it, and in a world that starts from a month everyone who stands there. Buildings stay
where they are, with their doors and signs.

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

### Clothing

A weenie's clothing look is chosen by picture on its Appearance page. Make a copy to change, under
it, makes the look the pack's own, and opens it on the Clothing page of the Tables tab, drawn on a
body it dresses. There each of its color schemes takes another color and brightness, or a new
scheme is made like one of them, and each part of the body takes its model and textures from
another look, by its picture or by their ids, or is left bare. As it was takes a change back. The
page lists all the pack's clothing, starts more from any look, by who wears it, and deletes what
nothing wears. The rows are in `records/clothing.toml` ([`PACKS.md`](PACKS.md#new-clothing)).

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

**In a world that starts from a month**, Play saves, builds your update, and opens the game in a
window of its own where the camera is. The button becomes Stop. There is no Live: press Play again to
see later changes.

**In other worlds,** start Live, then Play to take control of a character at the edit camera, in the editor's own window.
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

**A world that starts from a month of another.** `lyceum new <folder> --from <world.toml> --month
2003-06 --title "My Realm"` makes a world that begins where that month of the other world ends, and
prints its `world.toml`. The other world isn't copied: the new one's `[from]` says which world it is,
which release it was and which month, and everything up to that month is read from there. Where it is on
your computer isn't in the new world, whose folder you can give to others as it is, but in a file of yours,
`world-origins.toml` in `%LOCALAPPDATA%\Dereth` (`~/Library/Application Support/Dereth` on macOS,
`~/.local/share/dereth` on Linux). Someone who gets the world opens it from Dereth Network, which uses the
Dereth in their Library, or adds `world = "<path of the other world.toml>"` under `[from]`. The folder holds
only the new world's own updates, a first one to work in among them. Edit Content shows every month and
changes only the new world's own; `empyrean-import world host` runs any of them. When the other world's folder gets
another name, open the new world from Dereth Network once, which finds it. Another release of it still
opens, and the editor says so.

**The sample world.** `lyceum new <folder> --sample --from <world.toml> --title "My Armor"` copies
Old Yalaini Plate, which comes with Lyceum: nine pieces of armor with models, icons and dyes of their
own, in an update after May 2014 of Dereth, whose `world.toml` is the one to name.

Give others its folder: it holds what you changed and none of the game's own land.
`empyrean-import world release` refuses a world with land, textures, models or looks of its own for now.
To write those by hand, see [PACKS.md](PACKS.md#in-a-world-that-starts-from-a-month).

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

## Edit Content

Edit Content opens a world of months. A world of months is a base and a line of dated patches. You work **in** one month, chosen on the
line at the top; everything you see is the world as it stood then, and everything you change is
changed from then on. `lyceum-editor --months <world folder>` opens one: a clone of the official
world, or any folder with a `world.toml` that has a `lineage`. The first time it reads every month,
which takes a minute or so; from then on about a second. What you change is kept in the editor's
settings folder (`changes/<world>`) until you write it into the world or send it for review.

- **Search.** The box takes a name, an ID, or a search: `Weapon skill = Axe, Sword`,
  `is:added kind:spell`, `Level >= 100 not drudge`. The `?` beside it shows what can be searched for.
  `is:added why:guess` lists what the world itself only guesses was added that month, which is where
  someone who remembers helps most.
- **Edit.** Type into a list or into the details at the right. Beside each value is the month it is
  from, or how long it applies: a later month with another value ends it. Click it to see the value's
  history, with the world's reasons and the pages they name.
- **Bulk Edit.** `Edit All` changes everything a list shows, with a line for each change:
  `Damage x 1.1`, `Value + 10%`, `Weapon Skill: Axe, Mace -> Light Weapons`,
  `Emote: recieve -> receive` (what is said, not the names of quests, events and signals),
  `remove Icon`. The results are shown while you type.
- **Recipes.** `Recipes`, beside an item, shows what it is used on and what is made with it. A
  recipe's page has the items that are used, the chance of success at each skill, and what happens on
  success and on failure, all to be changed there. `New Recipe`, among the commands, starts a new one.
- **Move.** `Move to This Month` has something from a later month exist in this one, and offers the
  related content: whatever gives it, where that is placed, and what they need.
- **Later months.** A change is also applied to later months that change the same list, and ends
  where a month has another value. Where a reference world has another value for a later month, that
  value stays, unless you keep your change in reference worlds too.
- **New Update**, after the last month at the top, adds an update to a world of your own. It asks for a
  name and a month, and you go on in the new one. Changes you haven't saved stay.
- **Possible Problems** lists what the month refers to but doesn't have, has too early, or gives
  nowhere. What a reference world has the same way is left out until you ask for it.
- **Play** opens the month in the real game, with your changes, and with what you added or changed in
  the test character's inventory if it can be carried. `View in Game`, in the details or the menu of
  something, puts your character where it is placed; `Play from Here`, in the map's menu, at that
  place. After more changes, `Restart` has the game show them.
- **Give reasons.** `Your Changes` lists each change, the problems it causes and how long it applies,
  and takes your reason for it; several selected changes can get one reason together.
- **Send for Review** saves your changes as one file. Whoever maintains the world opens it with
  `lyceum-editor --months <world folder> --open <file>`, accepts or rejects each change, and merges it
  into the world's files or replies with a file of their own.

All of it can be done without the mouse. Keys go where you last clicked: that part of the window has a
colored line at its top. What you just added gets its name typed first. `Commands` (Ctrl+K) finds
everything by a word of it and shows its key.

| Keys | |
| --- | --- |
| Ctrl+K | Run any command, or go to any month, by a few letters of it |
| Ctrl+F, Enter | Search, and go to the results; with no results, to what would find some |
| F4, Shift+F4 | To the details and back; to the sidebar and back |
| Tab, Shift+Tab | To the next line, button or link, and to the one before; Enter or Space presses it |
| Shift+F10, or the menu key | The menu of what is selected; arrows and Enter choose |
| Ctrl+Page Down, Ctrl+Page Up | The next month, the month before |
| Ctrl+T, Ctrl+W, Ctrl+Tab | Another tab, close it, the next one; Alt+← goes back in it |
| Ctrl+N, Ctrl+Shift+D | Create content, or duplicate what is selected |
| Ctrl+Shift+F | Add a field to what is selected, or go to one it has: `text`, `price`, `speed` |
| Ctrl+D, Delete | In a table: fill down; empty a cell, or remove the selected rows |
| Ctrl+Delete, Ctrl+Z, Ctrl+Y | Remove what is selected from this month onward; undo; redo |
| Ctrl+R, then Ctrl+Enter | Change everything the list shows, or the rows selected with Shift, at once: Enter starts another line, Ctrl+Enter applies it |
| Ctrl+M, Ctrl+Shift+M | The results on the map and back; what is selected on the map |
| Ctrl+G | Place another one on the map: arrows move it (Shift for more, Ctrl to rotate), + and − zoom, Enter places it, Shift+Enter goes on with the next |
| N, Shift+N | On the map: the next place where the month changed the terrain, and the one before |
| L, held | On the map: the terrain as the month before had it |
| Ctrl+U | Find references to what is selected |
| F6, held | The world without your changes |
| Ctrl+Shift+Y, Ctrl+Shift+S | Your changes; send them for review |

The same from the command line, for a script or a long list of changes. `play` opens the game in
that month with the changes made and a character beside what you name:

```text
lyceum month find <world.toml> 2012-02 "Weapon skill = Heavy Weapons" --show Damage --most 20
lyceum change add <world.toml> work.toml changes.txt
lyceum change check <world.toml> work.toml
lyceum month play <world.toml> 2003-06 --with work.toml --at "Bowyer Tentou" --kind archer
lyceum change make <world.toml> work.toml --out bows.world-change.zip
```

where `changes.txt` says what to change, in the same words as Bulk Edit:

```text
in June 2003

# Bows cost a tenth more
for kind:weenie Weapon Skill = Bow, Crossbow
because the shops of the time asked more
Value x 1.1
```

What people have made for ACE can be imported into a month as well: weenies, quests and treasure as ACE's
SQL, weenies as JSON, and emotes as EmoteScript (`.es`). Drop the files or a folder on the window, or
choose `Import Files…` among the commands. You see what each would add or change, and each line that can't
be imported with the reason, before you import anything. A script is for the weenie whose ID its name
begins with, or for the one you have selected; its emotes replace those the weenie has, or are added after
them. Recipes, spells, events and landblocks can't be imported yet.

```text
lyceum change take <world.toml> work.toml my-npcs --month 2012-02
lyceum change take <world.toml> work.toml "greeting.es" --month 2012-02 --into "weenie 694" --add
```

When the world gets a new release, changes still in the window carry over by themselves. For those you
have written into your own copy, open the new release and choose `Import from Older Copy…` among the
commands. Say where your copy is, and which release you made it from if it doesn't say so itself: keep that
release as it was. Your changes are then made again in the new one, and where both changed the same value you
choose which one to keep. Your older copy isn't touched.

The same without the window:

```text
lyceum change of my-copy --release old-release --out mine.world-change.zip
lyceum change check new-release mine.world-change.zip
lyceum change write new-release mine.world-change.zip
```

The first finds what you changed, the second says what becomes of it in the new release, and the third
merges it. While something still needs a decision it writes nothing, unless `--keep-mine` keeps your values.

## The `lyceum` command

```text
lyceum new <folder> [--empty] [--era eor|infiltration] [--spacing 24|12|8 | --on <overlay>]
lyceum new <folder> --from <world.toml> --month <id or yyyy-mm> --title <name>
lyceum new <folder> --sample --from <world.toml> --title <name>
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
lyceum month faults <world.toml> [<month>] [--of missing|not-in-game|apart|misnamed|twice|no-model|unfinished|ungiven]
lyceum month rows <world.toml> <month> <new folder> [--with <change> | --yours <editor's settings folder>] [--fetch] [--json]
lyceum month get <world.toml> [--json]
lyceum month play <world.toml> <month> [--with <change>] [--at <where>] [--kind <kind>] [--level <n>]
            [--unseen] [--things <class>,...] [--files <folder>]... [--fetch] [--picture <png>]
lyceum change add <world.toml> <work> <text> [--month <month>] [--dry-run]
lyceum change take <world.toml> <work> <file or folder>... --month <month> [--into <thing>] [--add]
            [--dry-run]
lyceum change check <world.toml> <change>
lyceum change write <world.toml> <change> [--keep-mine] [--dry-run]
lyceum change make <world.toml> <work> --out <file> [--title <text>] [--credit <name>] [--account <name>]
lyceum change answer <world.toml> <change> <said> [--out <file>] [--work <file>] [--text <words>]
lyceum change of <world.toml> [--release <world.toml>] --out <file> [--title <text>]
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
- **`month`** lists a world's months, searches one of them, shows an entry as it is there, lists the
  month's possible problems, and writes all of it for a server to be made from.
  **`change`** adds changes to a change set from a text or from files people share, checks what they
  do, makes the file to send, reviews one and merges one into the world
  ([Edit Content](#edit-content)). What `change answer --work` writes is the change file with
  your decisions in it, and beside it the file as it was sent (`<file>.world-change.zip`): keep the two
  together. Without the second, the first counts as sent, and decisions it claims about its own changes
  are reported but not applied.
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
