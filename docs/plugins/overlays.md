# Markers

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin marks things in the world rather than in a window with **markers**. There are four
kinds, each a host capability:

| kind | capability | what it is |
|---|---|---|
| world | `overlay.world` | a mark and a label on an object or a place, where it falls in the view |
| radar | `overlay.radar` | a blip on the radar |
| map | `overlay.map` | points, or a line through them, on the map |
| arrow | `overlay.arrow` | one direction indicator per plugin, toward an object or a place, with its distance |

```lua
local m = markers.world:add{ object = id, label = "Signpost", color = "#00FF00" }
markers.radar:add{ position = { ns = 42.25, ew = 33.8 }, label = "Camp" }
markers.map:add{ points = { { ns = 42.2, ew = 33.8 }, { ns = 42.3, ew = 33.9 } }, line = true }
markers.arrow:set{ object = id, label = "Signpost" }  -- replaces this plugin's arrow
m:remove()
markers.world:clear()  -- this plugin's world markers; markers.clear() takes down all of its markers
```

A world, radar or arrow marker marks an `object` (an id or an object handle) or a `position` (a
place, see [places](nav.md#places)), never both. A map marker has `points`, a list of places listed
or packed ([lists of places](nav.md#lists-of-places)), at most 4,096, and `line = true` joins
them. Every marker may have a `label`, a `color` (`"#RRGGBB"` or `0xRRGGBB`; each kind has its own
default: `#FFD700` for a world marker, the arrow and a shape, `#00FFFF` for a radar blip, `#FF4040`
for a map marker and `#FFFFFF` for nametags) and `expires`, seconds after which it goes by itself; a world or radar marker may name an
`icon` from the game's data. A misspelt field is an error.

The host keeps each plugin's markers (at most 256) and resolves them each frame: a marker on an
object is where the object is, and is not drawn while the object is out of sight or the player
chose not to see it. A plugin's markers go when it unloads. The arrow's direction is relative to
the character's heading, and its distance is from the character.

**How a host draws them.** A host that draws them draws a world marker as a dot and its
label where the place falls in the game view, hidden where the world stands in front of it unless
the marker says `on_top = true`; a radar marker as a blip on the radar (heading up, at
the radar's range), a map marker on the map when the map is open, and the arrow at the top of the
screen as a ring with its lit point toward the target, with the label and distance under it. The
dot, the labels and the arrow are drawn under every interface, and the radar and map marks on each
interface's own radar and map. A host that draws nothing offers none of the four. A host that
draws them keeps what it draws for its tests, which list it one a line ([as a test case lists
them](#as-a-test-case-lists-them)):

```text
world <plugin> #<id> label="…" color=#RRGGBB object=0x… at=42.20N 33.90E
arrow <plugin> #<id> … turn=<degrees clockwise from ahead> distance=<metres>
map <plugin> #<id> … line=[42.20N 33.80E, 42.30N 33.90E]
```

**Clicks on the map.** Where the host offers `map.clicks`, a plugin hears each press on the game's
world map as `map.clicked` ([events](events.md#clicks-on-the-map)), its `position` in the
coordinates a map marker takes: a map marker there is drawn on the pixel pressed, and the arrow set
there points at the spot clicked.

## Drawing in the world

With `overlay.world` a plugin also draws **shapes** in the 3-D view, and a **nametags** layer:

```lua
draw.line{ object = game.player.id, to_object = target, color = "#FF0000", width = 3, label = "Target" }
draw.ring{ object = target, radius = 3 }          -- a circle on the ground about it
draw.square{ position = { ns = 42.2, ew = 33.8 }, radius = 2 }   -- radius: centre to side
draw.text{ position = place, label = "Camp", height = 2 }        -- text floating there
draw.nametags{ players = true, monsters = true, health = true, within = 40, limit = 30 }
draw.nametags(nil)   -- takes the layer down
draw.clear()         -- this plugin's shapes
```

A shape is anchored as a world marker is (`object` or `position`); a line also names its other
end (`to_object` or `to_position`). `radius` and `height` (above the anchor) are meters, `height`
0.1 by default and 2 for text; `width` is the line's width in pixels, 1 to 6 (2 by default). A
shape is a marker like any other: it counts toward the 256, takes `label`, `color` and `expires`,
answers a handle with `:remove()`, and goes when the plugin unloads. The host resolves each shape
every frame to its outline in the world (a line's two ends, a ring's 32 segments, a square's
corners), where its object is now; a shape on an object out of sight is not drawn.

### Paths

`draw.path` hands the host a **path** to draw through the world, once: its points (places, two to
4,096, listed or packed: [lists of places](nav.md#lists-of-places)) and a style. The host keeps it, holds it over the ground and the floors, draws it from the
character on, and moves it as time passes; the plugin speaks again only when the way changes
(`:remove()` the old path and draw the new one).

```lua
local way = draw.path{ points = route, look = "glow" }           -- the wisp the Navigator draws
draw.path{ points = patrol, look = "dashes", color = "#FFD700", from_player = false }
draw.path{ points = route, image = "pics/footsteps.png", width = 0.6, drift = 0.8 }
way:remove()
```

| field | what | default |
|---|---|---|
| `points` | the places it goes through, in order, listed or packed (a long path packed: `{ ns = { … }, ew = { … } }`) | (needed) |
| `look` | `glow` (the faint wisp the host draws a journey's way with, which thins and fades), `ribbon` (a flat band), `dashes` (dashes moving along it) or `image` | `glow`, or `image` with an `image` |
| `image` | one of the plugin's own pictures (a PNG of its package, at most 1,024 pixels a side), repeated along the path with its width across it | |
| `width` | meters across at its widest, 0.02 to 5 | 0.48 a glow, 0.4 a ribbon, 0.3 dashes, 0.5 a picture |
| `height` | meters over the ground or the floor, 0 to 20 | the middle of the character's body for a glow, 0.05 otherwise |
| `color` | `"#RRGGBB"` or `0xRRGGBB`, multiplying its picture's own colors | white for a glow (the wisp's own colors), otherwise the shapes' color |
| `glow` | how strongly it is drawn at its strongest, 0 to 1 | 0.9 a glow, 0.85 otherwise |
| `fade` | meters along over which it fades to nothing, 0 for none | 24 a glow, 30 otherwise |
| `drift` | meters a second its picture moves along it, backward when less than 0 | 0.8 a glow, 1.2 dashes, 1 a picture, 0 a ribbon |
| `reach` | meters along it that are drawn, 1 to 200 | 30 |
| `from_player` | whether it starts at the character, from the part of it nearest the character on | `true` |

A path's pattern (its repeats, a glow's shimmer and rise and fall) is held at its places along the
path, so it stays put on the ground as the character walks along it; its reach and its fading
start at the character.

Each corner of a path is drawn turning round a curve that leaves the leg before it and joins the
leg after it at most 2.5 meters from the corner (and at most halfway along either leg), as a body
walking the path turns, rather than folding at the corner's point; a step longer than 30 meters
(a jump) is not turned round.

A point with a height of its own (`z`) above the ground is drawn over that height, and a point
without one over the ground, so a path that mixes them zigzags through the air: to lay a route on
the ground outdoors, give each point as `{ ns, ew }` alone (a VTank route's waypoints carry heights),
or pack them with no `z` list.

Like any shape it counts toward the plugin's 256 markers, and a plugin keeps at most 16 paths. A path
ends where a step between two of its points is longer than 30 meters (a portal's jump). A path of one
point, a look not known, or a picture the plugin does not have is refused. A test case lists
a path with its look, width, height and reach (`shape=path path=… look=glow width=0.48 height=body
reach=30`).

### Batches

`draw.batch` hands the host a plugin's whole **batch** of world drawing at once: lines, rings and
filled triangles, drawn until the plugin hands over the next, which replaces it. It is for a plugin
that draws its own picture of the world and draws it again as it changes (a route and the way to it,
how steep the ground about it is), where a shape each would be too many to keep or to send.

```lua
draw.batch{
  lines = { { from = a, to = b, width = 0.3, height = 1, color = 0xC0FFD700 } },
  rings = { { at = here, radius = 3, width = 0.2, height = 2, color = "#80FF0000" } },
  triangles = { { points = { p, q, r }, color = 0x4000FF00 } },
  on_top = false,
}
draw.batch(nil)   -- draws none
```

A point is a place in the frame of the player's landblock, `{ x, y, z }` in meters as the player's
place gives them, or a place on the map or in a cell ([places](nav.md#places)); a point in the
player's landblock needs the player in the world. A triangle's three `points` may be packed as any
list of places may ([lists of places](nav.md#lists-of-places)), and in the player's landblock as
`{ x = { … }, y = { … }, z = { … } }`. A line is a flat band `width` meters wide from one
point to the other, a ring a flat band `width` meters wide about its point, `radius` meters to the
band's middle; each has a wall `height` meters tall over it (none by default), fading as it rises.
A triangle is filled. `width` is 0.2 by default, `radius` 1. A color is `0xAARRGGBB`, its top byte
the opacity, or `"#RRGGBB"` (opaque) or `"#AARRGGBB"`; opaque white by default. A batch holds at
most 512 lines, 256 rings and 8,192 triangles, and doesn't count toward the plugin's markers. It is
drawn as shapes are, against what stands in front of it or, with `on_top`, over everything.

A batch the host can't take (a field it doesn't know, a point it can't place, more than it holds) is
refused, and the batch before stays. `draw.clear()` takes the batch down with the plugin's shapes,
and it goes when the plugin unloads. A test case lists a batch as `batch <plugin>
lines=… rings=… triangles=…`, with `on_top` when it is.

The **nametags** layer (one a plugin; a new one replaces the old) labels every object of the kinds
it names (`players`, `monsters`, `npcs` with vendors, `portals`) within `within` meters (35 by
default, 250 at most), the nearest first and at most `limit` of them (20 by default, 100 at most),
with its name, and with its health in percent where the client knows it (`health = true`: a fellow,
a creature it has appraised, the selected object). A tag fades out evenly over the last 10 meters of
the range (over its last half, for a range under 20 meters).

**What stands in front.** Shapes, text, world markers and nametags are part of the scene: a wall, a
building or a hill between the camera and a mark hides it. A line or an outline is hidden where it
passes behind something; a text, a label or a nametag is tested once, at the point it stands on, and
is shown or hidden whole, never cut. A shape, a world marker or a nametags layer with
`on_top = true` is drawn over everything instead, for a mark that must stay in sight.

A host that draws them draws an outline in the 3-D view itself, under every interface,
after the world and tested against its depth: a band facing the camera that keeps its width in
pixels at any distance, lifted by half that width so a ring on the ground sits on it. Text,
labels and nametags are drawn where
their place falls on the screen, under the windows and panels, each shown only when nothing in the
drawn world stands nearer the camera at its place (a nametag's place counts as 3 meters nearer, so
the thing it names does not hide it); the test reads the frame already drawn, so a label follows a
frame or two behind what hides or uncovers it. So that a crowd stays readable, the labels
are placed nearest first, a plugin's own text before nametags: a label that would lie mostly under
ones already placed is left out, and one that only clips them is drawn at half strength. A test
case lists them:

```text
shape <plugin> #<id> … at=42.20N 33.90E shape=ring path=33 span=0.6
nametag <plugin> #<id> label="Drudge Skulker" color=#FFFFFF object=0x… at=42.20N 33.90E
```

(`path` is how many points the outline has, `span` the meters between its first two; a mark drawn
on top ends its line with `on_top`.) A journey the host draws lists its way ahead as one `shape=trail`
(its places a short step apart from the character) and its end as `shape=goal`; a plugin draws
neither itself.

### As a test case lists them

A test case lists the marks in force (its `overlays`) one a line, in this
order: the plugins' markers and shapes, plugin by plugin in the order they were loaded, and a
plugin's by id, lowest first; then the nametags layers' tags, plugin by plugin, each layer's nearest
object first and at most its `limit`, each tag carrying its layer's id; then the marks of a journey
the host draws; then each plugin's batch, plugin by plugin. A line is the kind (`world`, `radar`, `map`, `arrow`, `shape` or
`nametag`), the plugin's id and `#<id>`, then each of these that applies, in this order, one space
between:

| field | when | written |
|---|---|---|
| `label="…"` | it has a label | in double quotes, with `"` and `\` written `\"` and `\\`, a line feed, a carriage return and a tab `\n`, `\r` and `\t`, and any other control character `\u{…}`, its code in lower-case hexadecimal |
| `color=#RRGGBB` | always | upper-case hexadecimal, six digits: the plugin's color or its kind's default; eight (`#AARRGGBB`) where the host draws it at less than full strength, the first two how strongly (a path fading out as another replaces it) |
| `object=0x…` | it marks an object | the id, upper-case hexadecimal, eight digits |
| `at=…` | always, but a map marker only where it stands at a place (a journey's portal) | where it stands now: outdoors `<ns>N <ew>E`, each to two decimals and negative to the south and west (`42.20N 33.90E`, `-12.50N -60.25E`); indoors the cell, upper-case hexadecimal, eight digits, and the offset in it to one decimal (`0x01D90108 10.0 20.0 0.0`); `unseen` while its object is out of sight. Text drawn at a height stands at that height; a path, at its first point drawn |
| `turn=… distance=…` | the arrow, with the character in the world | the target's bearing from the character's heading, in whole degrees clockwise, from -180 up to but not including 180 (`turn=90`, `turn=-45`), and its distance in meters to one decimal |
| `shape=… path=…` | a shape | its kind (`line`, `ring`, `square`, `text`, `path`, and the host's own `trail` and `goal`) and how many points its outline has (2 a line, 33 a ring, 5 a square, 0 text) |
| `span=…` | a shape whose outline has two points or more | the meters between its first two, to one decimal |
| `look=… width=… height=… reach=…` | a path | its look (`glow`, `ribbon`, `dashes`, or `image:<picture>`), its width to two decimals, its height to two decimals or `body` (the middle of the character's body), and its reach in whole meters |
| `along=…` | a path drawn from the character | how far along it the character is, in meters to one decimal |
| `on_top` | it is drawn on top | the word |
| `line=[…]` or `points=[…]` | a map marker | its points, as `at=` writes a place, `, ` between: `line` where they are joined, `points` where not |

A plugin's batch is one line, `batch <plugin> lines=<n> rings=<n> triangles=<n>`, and ` on_top`
where it is drawn on top.

A journey the host draws for a plugin ([nav](nav.md#journeys)) is listed under that plugin's id,
in `#40C0FF`, with ids below zero: the arrow `#-1`, labeled with the leg under way (`Walk`,
`Door`, `Portal: <name>`, `Recall: <name>`, `Hand back: <name>` or `Drop: <metres> m`); the way on
the map `#-2`, labeled `Journey`, a line from the character through the route's places; each
portal and recall still ahead, as a map point and then a radar blip labeled as its leg, numbered on
down from `#-3`; and, with `overlay.world`, its way ahead `#-100` (`shape=trail`), a way going out
as a new one comes in `#-102`, and its end `#-101` (`shape=goal`) once it is within 40 meters. Each
is listed only where the host offers its kind.

## The world's light

On a host with `world.light`, a plugin sets a **floor** under the ambient light the world is drawn
with: `game.light_floor(0xRRGGBB)`. From the next frame each channel of the world's ambient light is
drawn at least that bright, so a dark dungeon is lit evenly, walls, floors, creatures and items
alike, while a place already brighter than the floor (outdoors by day) is unchanged; the torches,
the textures and the fog stay as they are. `0` takes the floor away; a value outside `0` to
`0xFFFFFF` is refused. It is drawing only, in this client: nothing goes to the server, and nobody
else sees a difference.

There is one floor for every plugin: the last one set stands, whichever plugin set it. It goes when
the plugin that set it stops (unloaded, disabled, suspended, or its process gone); a plugin whose
floor was replaced stopping leaves the floor as it is. Where the floor applies (dungeons only, say)
is the plugin's to decide: it sets the floor as the character enters such a place and takes it away
as it leaves.

`game.light()` answers `{ ambient, without_floor, floor }`, each `0xRRGGBB`: the light the world is
drawn with now, the light it would be drawn with without the floor, and the floor in force; nil
while no world is drawn. A floor set reads back at once in `floor`, and in `ambient` from the next
frame.

The game lights the world with one ambient level: outdoors, and in a building that sees outside, from
the sky; in any other room a flat 20% white, which is why a dungeon is dark away from its torches.

`world.light` needs the world drawn. A host that draws nothing (a headless or a terminal client)
does not offer it, as it offers no overlay, and is no less a Core host for that.
