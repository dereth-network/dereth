# World release (manifest format 2)

**Not a retail format.** A world repository (rows and recipes kept as layers: a base, then one
patch per month, listed in its `world.toml`) is released as a set of files: the packs of its base
and its checkpoints (in a world without checkpoints, of its written layers), their world SQL, the
land's recipe when its land is built by a converter, `manifest.json` and `SHA256SUMS`. This page is what a host, a
launcher or a test reads from a release, and how the release's numbers move. A world whose
release is one archive (Asheron's Call 2's world database) carries the same manifest, with one
layer (section 7).

**Writer:** `empyrean-import world release` (and `world plan`, which says what the next release
would be). **Tests:** `empyrean-import`'s `world::tests` (the manifest, the layer digests pinned on
a small world, the version rule, and fetching a layer's pack from releases).
**Reader for hosts:** `dereth-world-release` (the manifest, and what the newest release asks of a
host), which the launcher follows releases with (its `host_world`), and which Yalain reads a world
database release's minimum Yalain with.

## 1. The files

| file | what it is |
|---|---|
| `<layer>.pack` | The world at a layer, as the server loads it: the base, each checkpoint, and in a world without checkpoints each written patch. A release packs only worlds no earlier release packed: a later manifest names the earlier release's pack. |
| `<layer>.world.sql`, `<layer>.empyrean.sql` | The same world as ACE's world SQL and Empyrean's own tables, loaded in that order into an empty database. |
| `<layer>.world.sql.zip` | *Added.* The world SQL zipped, its one file `<layer>.world.sql`, for what reads the world and not the pack (a launcher's map places). A pack an earlier release made before releases zipped it has its world SQL zipped in the next release. |
| `land-recipe.json` | For a world of source format 2 whose land is built by a converter: its land's recipe on its own, so the land is built from the release without the world's repository (below). |
| `manifest.json` | Every layer of the world, in order, and where its world is. |
| `SHA256SUMS` | Every other file's SHA-256, as `sha256sum` writes it. |

Old releases are never deleted: the newest manifest may name a pack in any of them.

## 2. `manifest.json`

A JSON object, two spaces deep, its keys in order. Fields marked *added* were added within format
2: an older manifest lacks them, and a reader passes over keys it doesn't know.

| field | type | meaning |
|---|---|---|
| `format` | number | `2`. |
| `world` | string | The world's own name, its `world.toml`'s `key` (the repository's name). |
| `release` | string | The release's tag, `v<version>`. |
| `version` | string | *Added.* The release's version, `<major>.<minor>.<patch>`. |
| `previous` | string or null | *Added.* The tag of the release before, which this one was built after. |
| `format_version` | number | *Added.* The world's `format_version`. |
| `builder` | string or null | *Added.* The commit of the program that built the release. |
| `land` | object or null | *Added.* For a world whose land is built by a converter (its `[land]` names one): `digest`, the land recipe's digest (section 3); `content_sha256` and `generation`, what `[land]` says the recipe builds (each null when it doesn't say); and `recipe`, for a world of source format 2, `{ "asset": "land-recipe.json", "sha256" }`, the release's file holding the recipe and its SHA-256 (*added*; absent in a release made before releases carried it). |
| `layers` | array | Every layer, the base first. |

Each layer:

| field | type | meaning |
|---|---|---|
| `id` | string | `base`, or the patch's id, `<yyyy-mm>-<name>`. |
| `title` | string | *Added.* What its month is called: the patch's title (`patch.toml`'s `title`), and for the base, its era's name (`Launch`). |
| `date` | string | *Added.* The day its month began, `YYYY-MM-DD`: the patch's (`patch.toml`'s `date`), or the base's (the world file's `[base] date`). A base whose world file gives no date is no month of the game's, and has neither `title` nor `date`. |
| `dataset_id` | string | The world at the layer, by the hash of its rows as the builder writes them (32 hex digits). A layer that changes nothing has the world below it. |
| `era` | string | The era its world's pack records (`launch`, `infiltration`, `eor`, `newdereth`, ...). |
| `written` | bool | Whether its rows are written: the base, a checkpoint, a patch whose `patch.toml` says `status = "written"`. In a world with checkpoints a written patch has no pack: whoever hosts it builds it from the world's rows. |
| `digest` | string | *Added.* The layer's digest (section 3): what it is made of, the same whatever builds it. |
| `version` | string | *Added.* The version of the release its digest or its pack last changed in. |
| `restore` | object | *Added.* For a layer whose month's data files are built (its `restore.toml`): `recipe`, the recipe as JSON, of the shape `restore.toml` has (an object of each data file it restores, `portal`, `cell` or `local`, each `{ "base": <the base pair's file's iteration>, "steps": [...] }`, a step one of `{ "whole": <capture>, "removes": <bool> }`, `{ "partial": <capture> }`, `{ "adds": <capture> }`, `{ "up_to": <iteration>, "held": [<capture>, ...] }`, `{ "records": [<record id>, ...], "from": <capture> }` (the named records as that capture holds them, whatever their version), `{ "base_records": [<record id>, ...] }` (*added*; the named records as the base pair has them, however late, for what a later patch sent again and no capture holds as it was), `{ "landblocks": [<landblock>, ...], "from": <capture> }` (in `cell`: each block, by the upper 16 bits of its ids, whole: its land, its info and its rooms, and none the capture lacks), `{ "swaps": [[<id>, <id>], ...], "blocks": [<landblock>, ...] }` (*added*; in `cell`: those landblocks' buildings, objects and rooms have the second model, room surface or room shape of each pair where the month so far has the first, for a state no capture of those landblocks holds), `{ "swaps": [[<id>, <id>], ...] }` (*added*; in `portal`, for the files from before Throne of Destiny: both regions scatter the second scenery of each pair, the one drawn with 3D hardware has the second ground texture and the other the second palette, where the month so far has the first, for a season no capture holds), `{ "terrain_palettes": [<terrain type>, ...], "from": <capture> }` (in `portal`, for the files from before Throne of Destiny: those terrain types' colors, the region's rest unchanged), `{ "terrain_textures": [<terrain type>, ...], "from": <capture> }` (the same for the second region of those files, the one drawn with 3D hardware: those types' textures), `{ "layout": <layout id>, "picture": <picture id>, "becomes": <picture id> }` (in `local`, the language file: the layout, which names the first picture once, names the second there instead, a picture the month's portal holds), `{ "image": <picture id>, "url": <address>, "sha256": <hex>, "or": <picture id> }` (in `portal`: the picture is the JPEG at that address, whose bytes have that SHA-256, kept as it is, or with `"cut": [<left>, <top>, <width>, <height>]` that part of it as plain pixels; a host fetches it once, and one that can't get that very file builds the month all the same, with the picture `or` names in its place), `{ "add_spells": [<spell id>, ...], "from": <capture> }` (in `portal`: spells the month's table lacks, from a capture of the later files) `{ "take_spells": [<spell id>, ...], "from": <capture> }` (in `portal`: spells new or changed, from a capture of the same kind of file), `{ "take_sets": [<spell set id>, ...], "from": <capture> }` (in `portal`, from Throne of Destiny on: spell sets new or changed, whose spells the month has) or `{ "take_templates": true, "from": <capture> }` (in `portal`, for the files from before Throne of Destiny: the templates character creation offers each heritage, whose icons and descriptions the month has, with the starting areas, credits, skill costs and looks unchanged), each capture by its id in the archive's list of captures); and `digest`, the SHA-256, in lowercase hex, of `dereth-world-restore 1` and a newline, then the recipe written with no spaces and its keys in order. A host builds the month's files from the base pair and the captures the recipe names, then fills each room a landblock info claims, and each model or picture a record names, that the month lacks, from the earliest of those files that holds it. Absent for a layer with none. |
| `pack` | object or null | Where its world is packed: `release` (the tag holding it), `asset` (its file name there), `sha256`, `size` (bytes) and `sql` (its two SQL files' names); *added*, `min_empyrean`, the version of the Empyrean whose import tool made the pack, the oldest a host serves it on; *added*, `min_yalain`, for a world released as one archive (section 7), the oldest Yalain that serves it; *added*, `table_rows`, the SHA-256 of the world's own table rows the pack carries (the rows of the game's tables in its packs' `records/`, such as `[[contract]]`, which the server lays over its land and serves), absent when it carries none; *added*, `migrations`, the SHA-256 of what becomes of characters' things the pack carries (each layer's `migrations.toml` up to its own that says any, which the server applies to a character as it enters, with each layer's `title` and `date`, by which the server says which month it plays), absent when it carries none, so a layer that only migrates has a pack of its own; *added*, `world_sql`, the world SQL zipped: `release` (the tag holding the zip, which may be later than the pack's), `asset`, and the `sha256` and `size` of the SQL it holds, absent in a release made before releases zipped it. The manifest names the SQL and not the zip's own bytes, which depend on the compressor: a reader checks the SQL it unzips. Each minimum is a string, `<major>.<minor>.<patch>` with an optional pre-release suffix, and either may be absent. Null when no written layer has its world. |

A host compares what it serves with a release as section 5 says. `dataset_id` and a pack's `sha256`
depend on the builder as well as the rows. Fetching a layer is downloading the one asset its `pack`
names, from the release `release` names, and checking its SHA-256.

## 3. Digests

Each digest is the SHA-256, in lowercase hex, of a text of lines, each ending in a newline.

**A layer.** The base:

```text
dereth-world-layer 1
layer base
world <world.toml as canonical JSON, without lineage, its [land] cut to its *_iteration keys>
file <path> <SHA-256 of the file>
...
```

and each patch above it:

```text
dereth-world-layer 1
layer <id>
below <the digest of the layer below>
file <path> <SHA-256 of the file>
...
```

A path is from the world file's folder, with `/` between its parts. A TOML file (`world.lock`,
and every `*.toml`) is hashed as its parsed values: the SHA-256 of the whole file as canonical
JSON, so its comments, blank lines, spacing, the order of its keys and the way a value is written
(`0x1` or `1`, `'a'` or `"a"`) change nothing. Any other file is hashed as its bytes, each carriage
return and line feed pair read as a line feed. The base's files are `world.lock`,
`FEATURES.toml` and `restore.toml` when the world has them, then each base pack (`world.toml`'s `packs`) in order. A
patch's files are its own folder's `*.toml` files by name (`patch.toml`, `checkpoint.toml`,
`drift.toml`, `keys.toml`, `features.toml`, `migrations.toml`, `restore.toml`, ...), then each of its packs (`patch.toml`'s `packs`)
in order. A pack's files are every `.toml` file under its folder, its `records/` and `edits/`
among them, and every file under its `art/`, by path. So a layer's digest moves when a value it
serves moves, in its own files or a layer's below, and only then: not with a comment, the builder,
a note outside `art/`, line endings, or a layer added above it. A push that changes only comments
makes no release.

**The land.**

```text
dereth-world-land 1
land <[land] as canonical JSON>
file <path> <SHA-256 of the file>
...
```

The files are the ones `[land]` names that the world holds: its `ledger`, and each word of
`converter_args` that names a file, by path. The converter's commit, its arguments and inputs, and
lists such as an omit list all move it.

A world of source format 2 names its land by format and recipe
([52-converted-land.md](52-converted-land.md)), and its land's digest is of those alone:

```text
dereth-world-land 2
format <[land] land_format>
recipe <the recipe's digest, hex>
```

So the land a release names moves with the land format or the recipe (the converter's arguments and
the files they name), never with what `[land.authored]` records of the land it was written on; and a
host tells from a built land's land record (its format and recipe) whether it serves that land.
`content_sha256` and `generation` are `[land.authored]`'s `content_sha256` and `land`.

**The land's recipe file**, `land-recipe.json`, is a JSON object whose `files` maps each file's path
in the repository (`/`-separated, relative, never leaving it) to its text: `world.toml`, each file a
file option of `[land] converter_args` names, and the recipe ledger (`[land] recipes`). Written into
a folder of its own, it is a world the converter builds the land from as it builds it from the
repository, and the digest worked out from it as above is the manifest's land `digest`, which a
reader checks before it builds. A release made before releases carried it gives the same files from
its tag's archive.

**Canonical JSON** has no spaces. A table's keys are in order of their UTF-8 bytes. A string
escapes `"` and `\` with a backslash, the backspace, form feed, line feed, carriage return and tab
as `\b`, `\f`, `\n`, `\r` and `\t`, every other character below U+0020 as `\u00xx`, and nothing
else. An integer is written in decimal, `true` and `false` as themselves; a float is
`{"float":"<its 64 bits in hex>"}`. A date or time is `{"datetime":"<text>"}`, the text built
from its parts: the date as `YYYY-MM-DD`; the time as `HH:MM:SS`, then a point and the fraction of a
second to the microsecond with its trailing zeros dropped, when any is left; the two joined by `T`;
then the offset, `Z` when it is zero (however the file wrote it), else `+HH:MM` or `-HH:MM`. So
`1979-05-27 07:32:00.500+00:00` is `1979-05-27T07:32:00.5Z`.

## 4. The version

A release's version moves by one rule from the release before (the first is `0.1.0`):

| what changed | number |
|---|---|
| the world's `format_version` grew | major (`1.4.2` to `2.0.0`); before 1.0, minor (`0.4.2` to `0.5.0`) |
| a layer added, taken away, renamed or moved, or newly written or unwritten | minor (`1.4.2` to `1.5.0`) |
| any other layer's digest, or the land's; or a written layer's pack comes to carry other table rows (`table_rows`); or the packs' world SQL is zipped for the first time (`world_sql`) | patch (`1.4.2` to `1.4.3`) |
| nothing | no release |

A layer keeps the version it had while its digest and its pack stand, and takes the release's when
either moves: a pack whose world SQL is zipped anew keeps its layer's version. A release whose version isn't the rule's, or with a layer whose pack or digest
changed but whose version didn't move past the one it had, is refused.

## 5. A host following releases

A host serves one layer of a world: one it names, or the newest written layer with a pack of each release. It
follows the newest release (GitHub's `releases/latest`, one answer, never a list of releases): it
reads that release's `manifest.json`, checks it against the SHA-256 GitHub publishes for it and that
it names that release, and compares the layer it serves with it.

| what the newest release has for the layer | what the host does |
|---|---|
| the same pack (or, with no pack, the same `dataset_id`), the same land `digest`, the same layer `digest` | nothing |
| the same pack and land, another layer `digest` (its text changed, its world did not) | records the new release and digest; swaps nothing |
| another pack (or, with no pack, another `dataset_id`) | downloads the pack (or builds the layer from the release's rows), checks its SHA-256, and swaps it in |
| another land `digest` | builds its land again, then swaps |

A pack whose minimum for the host's server (`min_empyrean` for an Empyrean host, `min_yalain` for
a Yalain host; the other game's is passed over) is newer than the server it runs waits for the
server's own update. Both versions may carry a pre-release suffix and compare as semantic versions
do, so a pack that needs `0.4.0-dev` goes on `0.4.0`, and one that needs `0.4.0` waits on
`0.4.0-rc.1`. A minimum that isn't a version is an error; a server whose own version doesn't read
is taken for one too old. A
world that plays the host's own edits (a published Lyceum world, or changes made in the world over
the database it plays), or a world database or land of its own, is never overwritten. A swap keeps
the world database it replaces, so it can be undone; anything that fails on the way leaves the
world on the one it played.

A world on a world database that is no release's (for Launch, Infiltration and the end of retail,
ACE's, or the Launch world published before) is never moved by itself: the host is offered a
one-time move to the layer, which first checks the world's saved houses against the new pack as
the server will when it starts on it (`empyrean-import world cutover --pack`), refuses with the
rows that would move, and otherwise swaps as an update does, keeping the old world database for
Undo.

## 6. Example

A world of a base and two patches, the second written, at its second release, where only the
second patch changed:

```json
{
  "builder": "0123456789abcdef0123456789abcdef01234567",
  "format": 2,
  "format_version": 1,
  "land": null,
  "layers": [
    { "dataset_id": "11111111111111111111111111111111", "date": "1999-11-23", "digest": "aa…",
      "era": "launch", "id": "base",
      "pack": { "asset": "base.pack", "release": "v0.1.0", "sha256": "cc…", "size": 2048,
                "sql": ["base.world.sql", "base.empyrean.sql"] },
      "title": "Launch", "version": "0.1.0", "written": true },
    { "dataset_id": "11111111111111111111111111111111", "date": "2000-01-11", "digest": "ab…",
      "era": "launch",
      "id": "2000-01-first", "pack": { "asset": "base.pack", "release": "v0.1.0", "sha256": "cc…",
      "size": 2048, "sql": ["base.world.sql", "base.empyrean.sql"] },
      "title": "First", "version": "0.1.0", "written": false },
    { "dataset_id": "22222222222222222222222222222222", "date": "2000-02-08", "digest": "ad…",
      "era": "launch",
      "id": "2000-02-second", "pack": { "asset": "2000-02-second.pack", "release": "v0.1.1",
      "sha256": "dd…", "size": 2100, "sql": ["2000-02-second.world.sql", "2000-02-second.empyrean.sql"] },
      "title": "Second", "version": "0.1.1", "written": true }
  ],
  "previous": "v0.1.0",
  "release": "v0.1.1",
  "version": "0.1.1",
  "world": "example-world"
}
```

## 7. A world released as one archive

Asheron's Call 2's world database (`yalain-world`) is one flat world, released as one archive,
`yalain-world-<tag>.zip`, that holds its world file, its lock and every pack's files, with its own
`manifest.json` inside it (the archive's manifest, which this page does not describe). Beside the
archive each release publishes the manifest this page describes, as the asset `manifest.json`, so a
host follows it as it follows any other world:

- `world` is `yalain-world`, `format_version` is the world file's, `builder` is the commit of the
  program that packaged the archive, and `land` is null.
- `layers` holds one layer, `base`: `written` is true, `era` is the world file's (`eor`), `digest`
  is section 3's digest of the base over `world.toml`, `world.lock` and every pack's `*.toml`, and
  `dataset_id` is the first 32 hex digits of the archive's SHA-256.
- Its `pack` is the archive: `asset` is `yalain-world-<tag>.zip`, `sha256` and `size` are the
  archive's, `sql` is absent, and `min_yalain` is the oldest Yalain that checks and compiles its
  rows. A release from before releases carried this manifest has none, and a host serving it
  checks no minimum.

The archive's bytes are the same as without the manifest, and a host fetches the archive and holds
it to `sha256` as it holds a pack. A Yalain told to serve a release by tag (its `world_database`
and `world_database_sha256`) reads the manifest beside the archive as it fetches it, refuses a
release whose `min_yalain` is newer than itself (`This world needs Yalain <min_yalain> or newer`),
and keeps the manifest in its cache beside the release's folder, as `<tag>.manifest.json`, so it
checks it again at every start.

```json
{
  "builder": "b5a5da6…",
  "format": 2,
  "format_version": 1,
  "land": null,
  "layers": [
    { "dataset_id": "6a8f60c5…", "digest": "e1…", "era": "eor", "id": "base",
      "pack": { "asset": "yalain-world-v0.46.0.zip", "min_yalain": "0.9.2",
                "release": "v0.46.0", "sha256": "6a8f60c5…", "size": 23455540 },
      "version": "0.46.0", "written": true }
  ],
  "previous": "v0.45.0",
  "release": "v0.46.0",
  "version": "0.46.0",
  "world": "yalain-world"
}
```
