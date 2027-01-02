# Lyceum: packs and edits

How to write a Lyceum content pack by hand: its files, the records and models it adds, its changes
to landblocks, its server content, edits written as text, and what happens when two packs
disagree. The editor writes all of this for you. For the editor, worlds and the `lyceum`
command, see [README.md](README.md).

## A pack

```text
mypack/
  pack.toml                    name, version, game, authors, license, description
  art/*.png                    pictures for new textures
  records/*.toml               new records: pictures, textures, surfaces, models, pieces, clothing, looks of other months; the game's tables
  edits/landblocks/XXYY.toml   changes to one landblock
  edits/scenery/XXXYYY.toml    what grows on one tile of the world's scenery layer
  server/sql/**/*.sql          the server's content, as ACE's SQL
```

Only `pack.toml` is required; `name` is lowercase letters, digits and hyphens.

A pack, like a world, may say which game it is for: `game = "ac1"`, the default when it says
nothing, and the only game Lyceum builds.

Any row of `records/` or `edits/` may say where it came from, for tools that show it:
`prov = { from = "dat", record = 0x0200040B }`, or `from` `capture` (with `evidence`, `ref` and
`confidence`), `derived` (with `rule`) or `authored` (with `by` and `note`). It changes nothing a
build makes. A row without one was written by a person.

A new record's row, and one that changes a record, may have a `title = "Drudge Skulker"`: what people
call it. Nothing that is made has it.

Everything a pack makes has a symbol instead of a number: `stripes` inside its own pack,
`mypack:stripes` from another. Ids are given per world when it is built.

### New records

In `records/*.toml`, each with `name` (a new record) or `replace` (an id the files already hold,
written over):

```toml
[[render-surface]]           # a picture
name = "stripes"
picture = "art/stripes.png"  # sides that are powers of two, up to 2048
format = "a8r8g8b8"          # or "r8g8b8"
# dye = "art/stripes-dye.png"  # white where dyes color it: see Dyes (no format or replace then)

[[surface-texture]]          # what a model's surface, or a texture change, names
name = "stripes"
levels = ["stripes"]         # pictures, largest first: symbols or ids

[[surface]]
name = "stripes"
type = 2                     # 2 or 4 lay a texture; otherwise give color = 0xAARRGGBB
texture = "stripes"
translucency = 0.0
luminosity = 0.0
diffuse = 1.0
```

### New clothing

A clothing table says what a piece of armor or clothing, or a creature's look, puts on each body,
and the color schemes it comes in. A pack makes new ones from those the files hold:

```toml
[[palette]]                  # another palette's colors, in another color
name = "azure"
like = 0x04000BF8
tint = 0x3060C0              # 0xRRGGBB: every color takes its hue, and stays as light as it was
brightness = 1.0             # what every color's brightness is multiplied by

[[palette-set]]              # the palettes a shade from 0 to 1 chooses from
name = "azure"
palettes = ["azure"]         # symbols or ids

[[palette-set]]              # or every palette of another set, in another color
name = "azure-shades"
like = 0x0F000123
tint = 0x3060C0
brightness = 1.0

[[clothing]]
name = "azure-mail"          # or replace = 0x10000001, to change one of the files' own
like = 0x10000001            # it starts as a copy of this one; without it, as nothing

[[clothing.scheme]]          # a color scheme, by the number a weenie's PaletteTemplate names
scheme = 93
# like = 4                   # starts as another scheme of the table
# icon = "azure-mail-icon"   # the item's icon in this scheme: a render-surface of yours, or an id
# remove = true
colors = [{ set = "azure", ranges = [[0, 2048]] }]

[[clothing.body]]            # what it puts on one body
setup = 0x02000001
# like = 0x02000002          # starts as what the table puts on another body
# remove = true
parts = [
  { part = 9, model = 0x01000ABC, textures = [[0x05000001, 0x05000002]] },
  { part = 10, remove = true },
]
```

A row changes only what it names, and the rest stays as in the table it is like. A part's `model`
is the mesh put in its place, and each of `textures` is a texture of that mesh and the one laid
instead: a mesh or a texture of the pack's own works too. `colors` and `textures` are whole lists.
A range is where it starts in the palette and how many entries it has, in multiples of 8 up to
2048; without `ranges` a set colors all of it. A palette counts as 2048 entries here even in
the files from before Throne of Destiny, whose own have 256.

In a world of months, a body that a month's files don't have yet is passed over in that month, so a
look can name every body it fits. A part is not: the bodies of the months before July 2005 end at
part 16, so what is put on part 22, a crown say, goes in an update from then on.

A weenie wears it by its symbol: `{{clothing:azure-mail}}` as its ClothingBase (data id 7), and 93
as its PaletteTemplate (int 3). The editor's Clothing page writes these rows.

### Dyes

A picture of your own takes dyes when a second picture, as large as the first, says where: white
where a dye colors it, black where it keeps its own colors. It goes with a model's picture or with a
`[[render-surface]]`, and the clothing takes the color schemes of a table the files hold:

```toml
[[model]]
name = "my-plate"
file = "art/my-plate.glb"
dye = "art/my-plate-dye.png"

[[clothing]]
name = "my-plate"
dyes_like = 0x100002C3       # its color schemes, without its icons, bodies and parts

[[clothing.body]]
setup = 0x02000001
parts = [{ part = 9, model = "my-plate-part-0-lod-0" }]
```

A weenie picks a scheme with its PaletteTemplate as ever (84 to 93 are the dyes of that table).
Without one, or with 0, the piece has its own colors.

- **What a dye does:** the dyed area becomes shades of the dye, as light and dark as you painted it.
  In its own colors, the area has one color for each shade, so paint it in one hue.
- **Edges:** a pixel is dyed or it isn't. A soft edge is cut where the dye picture is half white, and
  the game's smoothing hides the cut.
- **Other colors:** each part of the body keeps its own, chosen to fit what its model shows of the
  picture: up to 48 for the hands, 64 for the feet, 512 for the chest and 128 to 192 for the rest,
  less what a dye of its own takes. Hands with a dye of their own keep 24, feet 32 and the other
  parts at least 48. Parts that show the same place in a picture share its colors.
- **See-through pixels:** less than half solid is cut out on a surface of type 4. A model's picture
  has none.
- **Models:** a model with a dye picture uses one material.
- **Which table:** pieces that take one table's dyes are all in the dye of the one put on last. To dye
  the pieces of a suit apart, give each the dyes of a table for its own part of the body. These have
  the colors of 0x100002C3 in 84 to 93: 0x10000055 for the chest, 0x10000043 the belly, 0x1000004F
  the upper arms, 0x1000000F the lower arms, 0x10000057 the legs, 0x1000001F the feet, 0x10000008 the
  hands and 0x1000000A the head. In the files from July 2005 on, 0x100007B9 dyes the upper legs apart
  from the lower.
- **One picture for a suit** does for pieces dyed apart too, as long as each shows its own places in
  it. Pieces that show the same place take their dyes from one table, or are refused with what each
  table colors.
  A trim that keeps its own colors can be anywhere on all of them. A piece that shows the trims of
  others brings more colors, though, and those can change armor of another kind worn beside it. So
  it is better to give each piece its own places in the picture, trims too.
- **An item on the ground** needs PaletteBase (data id 6) 0x0400007E and a PaletteTemplate.
- **An item's icon** follows its color only when the table also has a `[[clothing.body]]` for the
  weenie's own Setup (data id 1), which is how it lies on the ground. Name one part there, part 0,
  with the model it is worn as: `setup = 0x020000D2` for a breastplate, 0x020000DA a helm, 0x020000D7
  a girth, 0x020000D1 sleeves and legs, 0x020000D8 gloves and 0x020000DE boots.
- **An icon** is a PNG of 32 × 32. White pixels take the color of a magic item's outline. In data
  files from before Throne of Destiny black is clear, so use a very dark gray for black.
- **The files from before July 2005** have an eighth of the shades and colors: 6 to 24 shades
  where the later files have 24 to 192, and about 10 to 60 other colors for each part of the body.
  Boots and gloves with dyes of their own have four other colors each, and those are colors of a
  shirt: specks of a shirt worn with them can change color. The plain shirts show next to none.

### Looks from another month

A world made of the game's months can use a creature or an armor of another month, such as one of
2010 in a world that begins in June 2003. A world on a land of its own can't.

```toml
[[borrowed]]
name = "guard"
from = "2010-06-shifting-gears"                # a month, or a set of data files: "end-of-retail"
records = [0x02001234, 0x09000123, 0x04001EE3] # a setup, its motion table, its palette
```

One row is one thing. It names at most one of each: a setup, a palette, a motion table, a combat
table, a clothing table, a sound table, a script table (its effects) and a picture. What those need
comes along: models, textures, pictures, palettes, animations, sounds, scripts and particles.

- **For a creature,** name all that its weenie names: the setup (data id 1), the motion table (2), the
  combat table (4), the palette (6), the clothing table (7), the sound table (3) and the script
  table (22). Without its palette and its clothing it can't have other colors.
- **For armor or clothing,** name the clothing table, and the setup, which is how it lies on the
  ground. People in that month wear it too. Name its palette only when it isn't `0x0400007E`, the one
  people are in: with that one, leave the weenie's palette as it is.

Then number the world, which looks up where each of these is:

```text
empyrean-import world number --world <world.toml> --dats <dir> --captures <dir>
```

`world.lock` has the new ids, by the row's name (`"mypack:guard"` in `[setup]`, `[clothing]` and so
on): write those in the weenie. It also says which files the records are in, so everyone who plays or
changes the world gets the same ones, and those files are downloaded with the month's own. When
`from` or `records` change, number it again.

Not everything fits in an older month. The command says what is left out:

- motions that month has no number for, and body types its people can't be;
- a few sounds and effects that month has no number for;
- some colors: a picture of before Throne of Destiny (July 2005) has at most 256, and a later one up to 2,048;
- the larger versions of pictures that the last data files hold.

A few kinds of effect, such as moving textures, are in no file of the first months. They are brought
along and not listed, and a client of that time may not show them.

A world has room for about 6,800 pictures of its own, borrowed ones included. A script table brings
about 100 on average, so about 65 creatures with effects of their own fit in a world. Two rows that
name the same table each bring it.

### New models

```toml
[[model]]
name = "arch"
file = "art/arch.glb"        # .gltf with local buffers works too
collision = "mesh"           # mesh (default), cylinder, sphere, or none
# replace = 0x0200040B       # optionally replace an existing Setup
# distances = [40.0, 80.0]   # optional: one cutoff per detail level, in meters
# body = 0x02000001          # optional: a body it is made to be worn on, or another model's name
```

Place it with `model = "arch"` in a landblock's `[[static]]`, or `"pack:arch"` from another pack.
Its parts, surfaces and pictures get stable ids too. A replacement keeps `name` for those records;
place it by its numeric Setup id.

`dye = "art/arch-dye.png"` lets dyes color its picture: see [Dyes](#dyes).

Models are static glTF 2.0 triangle scenes in meters, Y up. The default scene is used, or the
first. Node transforms are kept, with scale baked into the vertices, and each mesh node becomes a
part. Missing normals are generated.

- **Detail levels:** name lower-detail nodes `arch_lod1`, `arch_lod2` and so on beside a base node
  `arch`, without gaps. The default cutoffs are 40, 80, 120 meters and so on, then nothing is
  drawn. Only the base level collides.
- **Collision:** a node named `arch_collision` is that part's collision mesh and is never drawn.
  `cylinder` and `sphere` enclose the drawn model; `none` makes scenery you walk through.
- **Materials:** base-color PNG pictures, embedded or in the pack, power-of-two sides up to 2048.
  Base-color factors tint pictures in linear color. Solid colors, opaque and blended alpha, the
  first UV set and double-sided materials work, and textures repeat. Other PBR channels are
  ignored.
- **For a body:** with `body`, a setup of the game's or another model of a pack's, each mesh node is
  for one part of that body, such as a chest or a hand: a node named `part_09` is for part 9, and `parts = { "Chest Plate" = 9 }`
  says it for other names. Model the parts where the body has them when it stands at rest, Y up and
  its front toward -Z: the importer turns each into its part's own space. Clothing then names a part
  by its node:
  `{ part = 9, model = "my-plate", node = "part_09" }`. Without `body` a part is
  `my-plate-part-<n>-lod-0`, `<n>` its place from 0 among the nodes' names in order, and its
  vertices must be in the part's space already.
- **On the ground:** `ground = "lies"`, with `body`, names a node that is for no part: the piece as it
  lies there, with its vertices as the item's own setup has them. Clothing puts it on that setup:
  `{ part = 0, model = "my-plate", node = "lies" }`. It shares the picture and the dyes of the
  others.
- **Refused:** animations, skins, morphs, alpha cutoff, sparse accessors, required extensions, and
  resources outside the pack. Split meshes over 32,767 vertices or triangles per part and level.

To compare a new model's collision with its drawing, or with the model it replaces, build the world
and run:

```text
lyceum fit --dats <dir> --overlay build/overlay --model 0x02001C57 --against 0x0200040B
```

Take the new model's id from `world.lock`. `--against` always reads the original model from the
base files. The report gives the largest gap between drawing and collision, how much of the surface
is within 5 cm, and the excess collision volume (`--grid`, 4 to 64 cells per axis, 32 by default).
It also walks a player-sized sphere into both models from `--directions` approaches (4 to 128, 32
by default) and reports where each stops. The numbers are sampled, not a guarantee, and nothing in
them stops a build.

### Original dungeon pieces

A pack can add a convex indoor piece from a glTF or GLB scene:

```toml
[[piece]]
name = "hall"
file = "art/hall.glb"
```

Use meters and Y up, as for models. Walls, floor and ceiling face inward, and together with the
openings close the cell with matching edges. Name each opening's mesh `portal_0`, `portal_1` and so
on, without gaps: one flat convex shape, not drawn or collided with. Split a concave room into
convex pieces. Solid colors become small textures, and lights are placed in the room as in other
dungeons. Limits: 254 materials, 255 openings of up to 255 corners each, and under 32,768 vertices
and polygons.

The new piece shows in the editor's kit in every look, in its own materials, and is placed like any
other. The world's lockfile names its environment and surfaces, for command-line cell edits.

### AC2's dungeon kits

A pack asks for one of Asheron's Call 2's dungeon kits in `records/`:

```toml
[[ac2-kit]]
kit = "basic"                # or "fancy", "tomb", "mine", "castle", "cave"
```

A build then needs the player's AC2 install (`lyceum build --ac2-dats <folder>`): every piece of the kit
becomes an environment, each of the kit's looks a list of surfaces for it, and the kit's lights
light setups, all numbered in the world's lockfile by what they are (`ac2-environment-0100004a-bymaterial`,
`ac2-light-ffd450-12m`), so the same install gives the same ids. Rooms place them as `[[cell]]` rows
with those ids, as any piece.

On a land converted from AC2 (New Dereth's), whose overlay folder lists the environment each AC2
cell mesh became (`environments.tsv`), the kits' pieces are the land's own: nothing is made for
them, and rooms name the land's environments and surfaces. Each piece has its own look and the
rest of its kit's looks the land lists (`looks.tsv`). The install is then needed only for the
kits' lights.

A dungeon built of a kit is made in one of the looks AC2's own dungeons draw that kit in (`basic`:
haunted, emplite; `fancy`: broken; `mine`: haunted; `castle`: human; `cave`: its stones,
volcano and chaos; and every kit its own). Its landblock's file keeps it, `look = "haunted"` under `[dungeon]`, and every piece added
to it takes that look: an AC2 dungeon is not restyled. A look the dungeon's kit doesn't have stops
the build; rooms drawn in another look are warned of.

### The game's tables

A pack can change the skill table, the experience table, the spell table, character creation and
the contracts, which the game reads as well as the server. Each row in `records/` sets only the fields it names;
the rest stay as the player's own files have them (or the world's imports, when it has some).

```toml
[[skill]]
skill = "Melee Defense"      # a skill by its name, spaces and case aside
trained_cost = 4
specialized_cost = 8

[[skill]]
id = 1                       # a skill the table lacks, by its number
like = "Heavy Weapons"       # optional: start as a copy of another
name = "Axe"
formula = { attributes = ["Strength", "Coordination"], divisor = 3 }
# remove = true takes a skill out

[[experience]]
max_level = 50               # the highest level
attribute = [0, 110, 277]    # optional whole lists: attribute, vital, trained, specialized

[[level]]
level = 2
xp = 1000                    # experience to reach it; a level the cap adds needs one
credits = 1

[[spell]]
id = 6                       # by number: several spells can share a name
name = "Mend Self I"
mana = 10

[[starter-area]]
name = "Arwic"               # a new name is a new area; remove = true takes one out
heritages = "all"            # or a list of heritages
at = [{ cell = 0xC6A90009, at = [84.0, 141.0, "ground"], heading = 90.0 }]

[[heritage]]
heritage = "Aluvian"
skill_credits = 50           # remove = true takes a heritage out of character creation

[[heritage-skill]]           # what a skill costs a heritage at creation
heritage = "Aluvian"
skill = "Axe"
trained_cost = 6
specialized_cost = 10

[[heritage-skill]]           # a skill of a heritage's second set: only the server reads it
heritage = "Aluvian"
skill = "Assess Creature"
trained_cost = 0
specialized_cost = 0
second = true

[[heritage-template]]        # a class on the creation screen
heritage = "Aluvian"
name = "Axeman"
strength = 100               # and endurance, coordination, quickness, focus, self
trained = ["Axe", "Melee Defense"]
specialized = ["Axe"]

[[contract]]                 # a quest the Journal's Contracts tab shows
id = 2811                    # a number the files lack is a new contract; it needs a name
name = "Beetles of Kehan"
description = "Orrin Dask pays for ten beetles killed in the fields."
progress = "%d of 10 beetles killed"   # the status once the counter has a count
npc_start = "Orrin Dask"     # and npc_end, who it is handed back to
npc_start_at = { cell = 0x76970030, at = [84.0, 141.0, "ground"] }   # and npc_end_at, area_at
started = "kill_beetle"      # the quest flags it follows: stamped, started, finished,
counter = "kill_beetle"      # counter, timer and repeat
repeat = "beetle_hunt_wait"
```

A contract shows in a character's Journal once an NPC gives it with an `AddContract` emote (its
number in `stat`); the server works out its stage from the player's quest flags. A world released
from a world repository carries its table rows in its `world.pack` too, and a server serving
that pack lays the same tables over its land, so its tables reach players without a publish.

The other fields each row can set are listed in the Foundry's `tables` module. A build refuses a row
the table can't take: a skill or spell the table doesn't have, a level with no experience, a curve
that goes down. Character creation can only be written for the end of retail's files.

### Changes to a landblock

In `edits/landblocks/XXYY.toml`, one file per landblock. Positions are meters inside the landblock.

```toml
[[static]]                   # place a model
name = "stone-1"             # optional, so a later change can name it
model = 0x0200040B           # a GfxObj (0x01...) or a Setup (0x02...)
at = [186.0, 30.0, "ground"] # the height, or "ground"
heading = 90.0               # degrees clockwise from north (or rotation = [w, x, y, z])

[[move-static]]              # one of the landblock's own statics, by its index,
index = 2                    # or a pack's by name: static = "stone-1"
at = [190.0, 30.0, "ground"]

[[remove-static]]
index = 3
model = 0x02000BCD           # optional: what must be there

[[move-cell-static]]         # a static in a building's room or a dungeon cell, by the cell's
cell = 0x0105                # number (or a pack cell's name) and its index among the cell's statics
index = 2
at = [61.5, 40.2, 94.0]
heading = 90.0

[[remove-cell-static]]
cell = 0x0105
index = 3
model = 0x02000BCD           # optional: what must be there

[[add-cell-static]]          # a static added to one of the world's own rooms
cell = 0x0105
model = 0x0200040B
at = [61.5, 40.2, 94.0]
heading = 90.0

[dungeon]                    # the landblock's dungeon: its name, and the dungeon whose
name = "Drudge Warren"       # look its pieces are drawn in (for one of AC2's kits, the kit's
look = 0x019E                # look it was made in: look = "haunted")

[[replace-cell]]             # one of the landblock's own cells, another piece in its place;
cell = 0x0103                # it keeps its number and statics
environment = 0x0D000586
piece = 1
surfaces = [0x080000A1, 0x080000A2]
at = [0.0, -20.0, 0.0]
rotation = [1.0, 0.0, 0.0, 0.0]
portals = ["keep", ""]       # per doorway: "keep" the cell's, "" free, "outside",
                             # or "<new cell>:<doorway>"

[[remove-cell]]              # one of the landblock's own cells, with its statics
cell = 0x017D

[[cell]]                     # a new indoor cell (a room the editor set in a dungeon)
name = "hall-1"
environment = 0x0D000586
piece = 1
surfaces = [0x080000A1, 0x080000A2]
at = [0.0, -30.0, 0.0]
heading = 0.0
portals = ["outside", ""]

[[move-building]]            # one of the world's own buildings, by its index; its rooms,
index = 0                    # doors and the spawns inside go with it
at = [60.0, 40.0, 94.0]
heading = 90.0

[[add-building]]             # a copy of a retail building, with its rooms
name = "cottage-1"           # its rooms are cells named cottage-1-room-000 and on
model = 0x01002228           # a set that stands together lists its models and templates
template = "3B9C/3"          # the retail copy: its landblock, and its place among the buildings there
at = [61.3, 79.8, 78.0]      # its origin; the height, or "ground"
heading = 180.0
furnished = "bare"           # or another copy's furniture, "3DC7/1"; left out, the template's
house = "cottage-1-house"    # optional: a house players can buy, owned by this spawn
spawns = ["cottage-1-door-0", "cottage-1-slumlord"]  # optional: in a world repository, the
                             # spawns that go with it (see below)

[[add-dungeon]]              # a copy of a retail dungeon, every cell of its landblock
name = "villa-1-basement"
template = 0x0398            # the retail dungeon's landblock
house = "villa-1-basement-house"  # optional: its cells belong to this spawn
spawns = ["villa-1-basement-hook-0"]  # optional: in a world repository, as for a building
from = "files"               # optional: the template read from the player's own files, under no
                             # import (a land that takes that dungeon's cells away)

[[vertex]]                   # one vertex, or every vertex from at to to
at = [4, 3]                  # 0 to 8 each; on a finer land, 0 to 8 times its steps a cell
to = [5, 4]
height = 80                  # the height table's index, 0 to 255
terrain = 1                  # the type, 0 to 31; on a land with variants, plus 32 times
                             # the variant, 0 to 15 (setting a type alone clears it)
scene = 0                    # 0 to 31
road = 0                     # 0 to 3
```

In a world repository's layer, a dropped building's doors and its house's spawns (slumlord,
storage, hooks, boot spot, house portals, and those in its basement) are the layer's
`[[placement]]` rows, its house weenie one of the repository's own classes and its house portals
`[[house_portal]]` rows. `spawns` names each of those placements by a bare symbol of the row's
landblock, as `house` names a house; the lockfile numbers it, and the placement carries that
number. Moving the building or taking it away moves or takes away the placements its row names.
A row without `spawns` keeps its spawns as the pack's SQL.

A dropped building is an exact copy of its template: the same rooms, ways and lists, moved to where
it stands and numbered after the landblock's own cells. A building whose origin is outside its
landblock, or in a land cell another building stands in, stops the build: the client draws one
building per land cell.

On a world with a finer land (`[land]` in `world.toml`), a landblock's vertices run from 0 to 16
or 24 at 12 or 8 m, and a world vertex (`vertex 1354,1440 height`) counts on that grid.

A vertex on a landblock's edge is shared with its neighbors, and the build changes every copy. Two
packs that set the same vertex differently stop the build, naming both files.

### In a world that starts from a month

Each of the world's own updates may have packs with `records/`, `art/` and `edits/`. What they hold is
in the month of that update and in every later one, and a later update's stands in place of an earlier
one's. An `edits/` in one of Dereth's own months is refused, as is a row that names a record its
month's files don't have, with its file and line.

Each new record and each new room needs an id in `world.lock`. Edit Land & Dungeons gives them when it
saves. For packs written by hand, `empyrean-import world number --world <world.toml>` does, with
`--dats` and `--captures` (the folders the month's files are made from) for rooms and where a palette
set is another in a new color.

### What grows: the scenery layer

A world whose land has a scenery layer (`docs/formats/50-scenery-layer.md`) grows its trees,
rocks and plants from the layer's own lattice of points, not from the land's vertices: each point
has a kind, and each kind its scenes. Lyceum paints the points' kinds; the layer's spacing
(10 m on New Dereth) is the brush's step, whatever the land's is.

In `edits/scenery/XXXYYY.toml`, one file per tile of the layer, named for the tile's two numbers
in three hex digits each (`01A03F.toml`). Points count from the tile's south-west corner.

```toml
[[point]]                    # one point, or every point from at to to
at = [4, 3]                  # 0 to the tile's squares less one (15 on a tile of 16)
to = [5, 4]
kind = "Grassland 2"         # a kind of the layer, by its name; "none" grows nothing there
```

Kinds are named, not numbered, so a pack's points keep their kinds over a new land generation.
A later row of a file wins for the points it sets. Two packs that set the same point differently
stop the build, naming both files. A tile the land has no record of starts with no kinds and no
water. The build writes only the tiles a pack changes.

### The server's content

ACE's SQL, one file per object as ACE's `export-sql` writes it, with `{{kind:symbol}}` wherever an
id goes:

| Token | Becomes |
|---|---|
| `{{wcid:guide}}` | the weenie's class id (decimal) |
| `{{guid:guide@A9B4}}` | an instance's id in landblock A9B4 (hex) |
| `{{treasure:drudge-hoard}}` | a loot table's id (decimal), from 100000 up |
| `{{surface-texture:stripes}}` | a record's id (hex); also `render-surface`, `surface`, `palette`, `palette-set`, `clothing` |

Write a spawn as one instance (`DELETE FROM landblock_instance WHERE guid = ...`), not a whole
landblock, so the landblock's other instances stay. A link between two spawns of one landblock is a
row of `landblock_instance_link` written after its parent's rows, the child marked `is_Link_Child`:
a lever or a pressure plate linked as the child of a door, a switch or a pressure plate sets it off,
and a creature does through an Activate step of its emotes.
`lyceum template --world <sql> --class <n> --name <symbol>` starts a new weenie's SQL from an
existing class. The built SQL goes to Empyrean (`empyrean-import --patches <out>/sql`) or into
ACE's content folder.

## Edits as text

What `lyceum edit --edits` reads, and what the editor does:

```toml
[[edit]]
do = "place-static"              # also move-static, remove-static
landblock = "A9B4"
model = 0x0200040B
at = [30.0, 60.0, "ground"]
heading = 45.0

[[edit]]
do = "move-static"
landblock = "A9B4"
static = "stone-west"            # a pack's static by its symbol, or: index = 3 (the base's)
at = [20.0, 26.0, "ground"]

[[edit]]
do = "brush"                     # raise, lower, flatten, smooth, terrain, scene, road, scenery
brush = "raise"
amount = 3                       # raise and lower; flatten, terrain, scene and road take value;
                                 # scenery takes a kind of the layer by its number, 0 for none
landblock = "A9B4"
at = [0.0, 72.0]                 # the center, landblock meters
radius = 30.0

[[edit]]
do = "spawn"
weenie = "guide"                 # a pack's weenie by its symbol, or a class id
landblock = "A8B4"
at = [170.0, 36.0, "ground"]
heading = 270.0

[[edit]]
do = "move-building"             # one of the world's own buildings, by its index
landblock = "A9B4"
index = 0
at = [60.0, 40.0, 94.0]
heading = 90.0

[[edit]]
do = "add-building"              # a copy of a retail building, from the building catalog
model = 0x01002228
landblock = "A9AD"
at = [61.3, 79.8]                # its origin, landblock meters
heading = 180.0
layout = 0                       # left out, the model's most common layout
furnished = "bare"               # or another copy's furniture, "3DC7/1"; left out, its own
house = false                    # a house as a plain building; left out, one players can buy
```

An edit changes the pack's files in place, keeping everything it doesn't touch, comments included.
A new static gets a name (`static-1`) so later edits can find it. A vertex goes into the file that
already sets it, else the landblock where it is 0 to 7 from the corner (0 to one short of the
block's steps on a finer land). A spawn is a file of its
own, `server/sql/landblocks/A8B4 guide.sql`. A loot table is a file of its own too: a server's
changed in the pack by its kind and id, `server/sql/treasure_death/00037.sql` or
`server/sql/treasure_wielded/00037.sql`, and a new one by its name,
`server/sql/treasure_death/drudge-hoard.sql`, its id the symbol `{{treasure:drudge-hoard}}`.

A dropped building comes with its doors from the world database, the steps and porches most of its
copies have (statics named after it, `cottage-1-outdoor-0`), level ground at the height under its
origin, and the scenery inside it cleared. A drop that reaches further into the next land cell than
any retail copy of its model gets a warning. Moving a dropped building rewrites its
`[[add-building]]` row; removing it removes the row, and the ground goes back to what the world and
earlier packs make it.

## When packs disagree

Packs that change different things merge. Two that set one thing differently are a conflict, and
`build` lists every conflict, with each pack, file and line, and writes nothing. The editor lists
them with its checks and refuses an edit that would make a new one.

| Item | What |
|---|---|
| `record 0x0E000123` | a record of the files, replaced |
| `vertex 1354,1440 height` | one field of a terrain vertex (`height`, `terrain`, `scene`, `road`) |
| `static A9B4 12`, `static A9B4 mypack:post` | a static, the files' by index or a pack's by symbol |
| `building A9B4 2` | a building of the files, moved |
| `cell 019E 0103` | a cell of the files, replaced by another piece |
| `cell-static A9B4 0105 2` | a static in a cell, by its place among the cell's own |
| `weenie 1234` | a weenie class, compared row by row (its date aside) |
| `spawn 0x7A9B4001` | an instance and its links |
| `quest drudgekills` | a quest's registration |
| `death-treasure 37`, `wielded-treasure 37` | a loot table, every row of it |
| `skill 6 trained-cost`, `level 20 xp`, `spell 6 name` | one field of one of the game's tables |
| `starter-area arwic at`, `heritage aluvian skill-credits` | one field of character creation |
| `contract 2811 name` | one field of a contract |

A world says which pack wins:

```toml
[[override]]
pack = "other"                             # the pack that wins
over = "mypack"                            # the pack it wins over
items = ["weenie 1234", "landblock A9B4"]  # what it wins; without a list, everything both set
```

`landblock A9B4` covers that landblock's vertices, statics, buildings and spawns. Where overrides
in both directions cover one item, the most specific wins: the item, then its landblock, then an
override with no list. Two files of one pack that disagree must be fixed in the pack.
