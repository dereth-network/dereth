# Scenery layer (version 1)

**Not a retail format.** A world's scenery layer is this client's own record: what the land grows,
on a lattice of the layer's own, independent of the terrain's grid. A world whose portal overlay
holds a layer head grows its land by the layer; a world without one grows it by the retail
generator of [17-scene-and-particles.md](17-scene-and-particles.md), unchanged.

**Readers:** `dereth_scenery::layer` (the records), `dereth_scenery::grow` (growing a tile).
**Tests:** `dereth-scenery` unit tests (round trips, tile edges, picks, variants, a grown point).

## 1. The lattice

- **Points.** The layer's points stand `spacing` meters apart from its `origin`, in world meters,
  and are numbered globally: point `(i, j)` is at `origin + spacing · (i, j)`. Every placement hash
  takes these global numbers, so the same point grows the same objects in every client, server and
  world builder, whatever loads first.
- **Tiles.** The lattice is cut into tiles of `squares` × `squares` squares. Tile `(tx, ty)` grows
  from its `(squares + 1)²` points, `(squares · tx + i, squares · ty + j)` for `i, j` in
  `0..=squares`: its last row and column are the next tiles' first. Nothing a tile grows crosses
  the tile's edge. A tile is the unit stored, streamed, cached and repainted.
- **Kinds.** Each point names one scenery kind, by its place in the head's kind table (1 and up),
  or 0 for none. A kind is a weighted list of scenes, and the point's scene hash picks one.

## 2. Where the records are

The records lie in the portal file's material-instance range, past its one placeholder record at
`0x18000000`: the 2013 files hold nothing else there
([02-file-ids-and-types.md](02-file-ids-and-types.md), section 7).

| id | record |
|---|---|
| `0x18FFFFFF` | the head |
| `0x18001000 + tx · 0x1000 + ty` | tile `(tx, ty)`, `tx` and `ty` below `0xFFF` |

A missing tile record is a tile of no kinds and no water.

The ids below the first tile, `0x18000001` to `0x18000FFF`, are not the layer's: a converted land
keeps its own records there ([52-converted-land.md](52-converted-land.md), section 4a).

## 3. The head

Every number is little-endian; `f32` is IEEE single precision, `bool` a byte of 0 or 1, and a
`list` a `u32` count followed by its entries. A `text` is a `u32` byte count and UTF-8.

| field | type | what |
|---|---|---|
| magic | `u32` | `SCNL` (`0x4C4E4353`) |
| version | `u32` | 1 |
| spacing | `f32` | meters between points, more than 0 |
| origin | `f32` × 2 | the lattice's point `(0, 0)`, world meters east and north |
| squares | `u32` | squares along a tile's side, 1 to 255 |
| kinds | list of kind | point kind `k` is entry `k − 1` |
| scenes | list of `u32` id, scene | |
| variants | list of `u32` object, `i32` × 2 aspect, `u32` drawn | (section 6) |
| clearances | list of `u32` object, list of box, list of cylinder | (section 7) |

**Kind:** `text` name, then a list of `u32` scene id and `f32` weight. A scene id of 0 grows
nothing.

**Scene:** a list of levels (each `f32` least, ideal and greatest distance, then its members),
then `bool` has decoration, then the decoration group if it has one. The first level whose distance
at the scenery distance preference is positive is grown: below one half the preference lerps from
the least distance to the ideal, above it from the ideal to the greatest.

**Member:** a tag byte, then: 1, a `u32` object; 3, a `u32` scene; 2, a group.

**Group**, its fields in this order:

| fields | type |
|---|---|
| least and greatest offset | `f32` × 3, `f32` × 3 |
| least and greatest heading (degrees clockwise from north), frequency | `f32` × 3 |
| least and greatest scale | `f32` × 3, `f32` × 3 |
| scale depth; steepest and least slope (normal heights); least and most height above dry land, above water, below water; least and most water depth; least and most depth below ground; clearance radius; slope-check radius; least and most slope in that radius; aligned heading allowance | `f32` × 18 |
| align, orient, scale the slope-check radius, scale members' offsets, scale members' sizes, turn members' offsets, turn members' headings, scale the clearance, skip the road and clearance tests, clearance in 3D | `bool` × 10 |
| most objects (0 for no limit), height base, scale kind, and the five bounds kinds (above dry land, above water, below water, water depth, below ground) | `u32` × 8 |
| members | list of member |

Nesting deeper than 32 groups is malformed.

## 4. A tile

| field | type | what |
|---|---|---|
| has water | `bool` | |
| water | `f32` | the water surface's height, meters, when it has water |
| kinds | runs | `u8` count (1 to 255) and `u8` kind, until the tile's `squares²` points are covered exactly, x major |

The runs must cover the tile exactly; a record whose runs fall short or run over is malformed.

## 5. Growing a tile

Every choice is the landscape hash of the point's global numbers and a running seed (17, "the
placement hash", gives the hash itself). For each of the tile's `(squares + 1)²` points, x major,
whose kind is known and whose picked scene is not none, the scene is grown at
`((spacing − 0.0002) · i, (spacing − 0.0002) · j)` at the ground's height there, with seed
`0x923B1`:

- **A scene** multiplies its seed by `0x923B1`, keeps its point clear while its members grow, grows
  its level's members in order (member `k` with seed + `k` · `0x2D41BF19`), then its decoration
  group, seed + `0x3804309`, whose objects are frills.
- **A group** is placed only if its frequency hash (seed + `0x1191E67`) is below its frequency; it
  draws its scale (seeds + 5,332,593, `0xDE876C7`, `0x17E0784F`), its offset and heading (seeds +
  `0x28D0642D`, `0x62ADE4F`, 7,459,693), keeps off the tile's edge by its clearance radius and off
  the road, stands on the ground's triangle under it within its slopes, turns (oriented down the
  slope, aligned to the ground's plane), takes its height from the ground, the water or its frame,
  scales by the water's depth or the slope, checks its final height and the slopes within its
  radius, and must not crowd anything already kept clear. Then its members grow relative to it,
  until it has placed its most objects.
- **An object** is placed where its parent stands, at its parent's turn and scale. A frill keeps
  nothing clear; any other object keeps its spot clear. Object 0 is grown and keeps clear like any
  other, and is drawn by nothing: a layer leaves an object out by it, keeping every other member's
  seed.

The world supplies the ground: the triangle under a point, the triangles near it, the road and each
point's height. The world's placed objects keep their clearances (section 7) or their spots clear.

## 6. Objects at uneven scales

A group may scale an object differently along its axes, which an object drawn at one scale cannot
show. A variant names the object that draws `object` at a shape: its ground axes' scales over its
height's, each in thousandths to a twentieth (1000 is even). An object placed at a shape with a
variant is drawn by the variant at the scale's height; any other at the scale's height itself.

## 7. Clearances

The boxes (least and greatest corners, `f32` × 6 each) and upright cylinders (base center, height,
radius, `f32` × 5 each) an object keeps clear, in its own frame, when the world places it. An
object with no entry keeps its spot alone clear. A box with no extent on any axis, and a cylinder
of no radius, keep nothing clear.

## 8. A layer made from AC2's world

`dereth-art newdereth-world` writes New Dereth's layer from AC2's own files:

- **The lattice** is AC2's vertices: 10 m apart from the world's origin, 16 squares a tile, so a
  tile is one of AC2's landblocks and the hashes are AC2's own.
- **A point's kind** is its vertex's scenery kind, as AC2 reads it from the vertex's terrain kind
  and scene field.
- **Kind names.** AC2 names no scenery kind: each is named for the terrain kind that reaches it at
  the most points, with its scene field (`Grassland 2`), or the terrain kind alone for its default
  scenery. A name two kinds share is followed by the kind's AC2 number.
- **Water.** A point whose ground lies under its AC2 block's water grows nothing. The converted
  land keeps no sea bed below its water line, so AC2's rules would read the sea as dry land; what
  AC2 grows under its water (sea plants and boulders on the sea bed) is not grown. A tile's water
  is AC2's, lowered with the land.
- **Objects** are the AC1 setups made of AC2's, each standing at its origin. An object a world
  leaves out (`--scenery-omit`) stays in its scene as object 0, which grows and keeps clear as
  AC2's does and is drawn by nothing, so every other object keeps its place.
- **Frills** are what a decoration group places, nested scenes and all: a scene a decoration
  reaches is written again as its frill copy, under its id with the top bit set.

## 9. A layer painted

A world builder changes a layer by its points' kinds alone; the head, its kinds and its scenes stay
as the land made them. A painted tile is written whole, its water kept, and only the tiles painted
are written: the others stay the land's. Kinds are kept by name in a world's sources, so painting
survives a new land whose kinds are numbered otherwise. A painted tile regrows at once in the
client and the server alike, as any tile grows (section 5), and so do the tiles west, south and
south-west of it, whose east and north edges it holds.

## 10. Example

A layer of one kind, "Lawn", whose scene 5 places object `0x02000001` two meters east and three
north of its point, on a 10 m lattice from the world's origin with 16 squares a tile. Its head
begins:

```text
53 43 4E 4C   01 00 00 00   00 00 20 41   00 00 00 00 00 00 00 00   10 00 00 00
magic         version 1     spacing 10.0  origin (0, 0)             16 squares
01 00 00 00   04 00 00 00 4C 61 77 6E   01 00 00 00   05 00 00 00 00 00 80 3F
one kind      "Lawn"                    one scene     scene 5, weight 1.0
```

A tile whose 256 points are all that kind, with no water, is nine bytes, two runs:

```text
00   00 00 00 00   FF 01   01 01
no water           255 × kind 1, then 1 × kind 1
```
