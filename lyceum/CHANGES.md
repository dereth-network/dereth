# Lyceum changes

What each Lyceum release brings for the people who build worlds with it, a few lines each. A
release's notes on GitHub start with its section here, as **Highlights**, and follow it with
**All changes**: the subject of every commit since the previous release that changed the editor,
the `lyceum` command or the Foundry, grouped.

Add a line under **Unreleased** when a change lands that a world builder would notice. Say what
they see, not how it was done. `cargo xtask release lyceum <version>` turns Unreleased into the
release's own section, dated, and opens a new empty one in the same commit as the version; it
refuses a release with nothing here ([`RELEASING.md`](RELEASING.md)).

## Unreleased

## 0.3.11 (2027-01-02)

- Edit Content: change the creatures, items and quests of any month of Dereth, and play it.
- Change the land and dungeons of a world made from a month of Dereth.
- Edit Land & Dungeons now asks before it closes with unsaved changes.
- New Dereth worlds open at a starting town, not over open sea.
- New Dereth worlds can have loot tables of their own.
- Fixed a world's second patch not being able to change land its first patch changed.
- Saving no longer overwrites files that changed on disk since you opened the world.
- A pack's pictures and models must now be files inside the pack.

## 0.3.10 (2026-12-30)

- Published world maps are sharper, and show the buildings.
- The World view draws and clicks every placement at its class's size and in its clothing.

## 0.3.9 (2026-12-24)

- Roads are full width on lands with a 12 or 8 m grid; build your world again to get them.

## 0.3.8 (2026-12-16)
- An exported Launch world's README now names the Infiltration data files it plays on.

## 0.3.7 (2026-12-15)
- Kept in step with Dereth 0.5.6; no new editor features.

## 0.3.6 (2026-12-07)
- macOS, wgpu renderer: the editor window no longer starts gray on multi-display Macs, and wide-color displays show true colors.
- The map fills its panel again.

## 0.3.5 (2026-12-05)
- The model browser finds models by color and by what they are: creature, building, light, emitter.
- Export land as heightmap images and import them back, heights and terrain types.
- Statics and spawns now rise and fall with the ground a brush moves.
- Stamps: copy an area of land with what stands on it, paste it turned, and keep stamps in a library.
- Go to a town, a portal's destination, a landblock or a cell from the Map tab, and keep camera bookmarks with the world.
- Draw a road as a straight line between two clicks, and fill an area of one terrain type.
- A History list of every change: jump to any point, or name one as a checkpoint.
- Worlds can no longer make dungeon cells the client can't load.

## 0.3.4 (2026-12-04)

- A world's own skills, spells, experience, creature types and character creation reach its players from its release, as contracts do.

## 0.3.3 (2026-12-03)
- Play As no longer logs your character out after an hour.
- Fixed NPCs, portals and creatures missing from world repositories with several packs.
- Fixed Play As being booted for incomplete data files on worlds with their own starting areas.
- Fixed removing a weenie you brought into a world leaving its spawns behind.
- The world's map picture now follows your land edits.
- Worlds can no longer make models the client can't load, or take a land's ids.
- Packs can add contracts, so a world's quests show in the Journal.
- New Contracts page in the Tables tab.
- Playtest characters are ordinary players unless you tick Admin.
- New Top Down view.
- AC2 dungeons keep the look they were made with, one of their kit's own.
- Fixed Play restarting when a character's kit names an item the world lacks.
- Light and building warnings skip what the world's land already has; lights warn once per landblock.
- New Dereth worlds are copies of the official one; plain ones no longer export.
- Fixed a portal destination set from the camera not facing the camera's way.
- Paint what grows, point by point, on a world with a scenery layer.
- A published world's character creation lists its own starting areas.
- New Dereth publishes over a land built by any Dereth of the world's format.
- Faster move and rotate handles, local axes, move here, and id searches sorted by id.
- Fixed key presses sometimes being ignored.

## 0.2.9 (2026-11-28)
- New worlds can have finer land, down to 8 m between vertices, and every vertex can be edited.
- New worlds can start from another tool's world, such as the AC2-in-AC1 world.
- Build dungeons from AC2's dungeon kits, in AC2's looks, from your own AC2 install.
- Packs can change skills, the experience curve, spells, character creation and creature types.
- Open a server world repository as a world, edit it and play it; the new Rows tab reads any layer.
- New `lyceum publish`: build a world repository for its server in one command.
- New `lyceum layer-from`: write a patch from a newer copy of the world.
- The terrain brush paints a land's own ground variants, such as New Dereth's.
- Fixed importing Dereth dungeons, the quests filter, and where a new New Dereth world opens.
- The terrain brush paints a land's own grounds by name, such as New Dereth's.
- New Rules tab: a world repository's rules, each beside its era's.
- New Starting Areas tab: set where new characters start from the camera.
- New Tables tab: change skills, heritages, the experience curve and creature types.
- Fixed players keeping an old copy of an exported world after it changed.
- Pull an AC1 dungeon, cells and all, from another world into a world repository.
- Fixed the check calling a world repository's own weenies missing.
- `lyceum edit` writes a world repository's spawns as its rows, as the editor does.
- Generate a person's name from the world's name tables, by their heritage.
- Worlds started from another tool's world keep their packs' spawns, in exports and in Play.
- Buildings and houses dropped in a world repository now keep their doors and house objects.
- New Dereth's dungeons are named, drawn in the grid, filtered by game, and pulled by name.
- Fixed Export For on a world repository such as New Dereth: it exports for Empyrean.
- New World data menu opens Rows, Rules, Starting Areas and Tables.
- New "New Dereth only" filter for models and weenies.
- The map is cropped to the world's land, as in game.
- Spawns placed in rooms land on the floor, and the check finds ones that don't.
- Painting and shaping terrain is much faster on a large world like New Dereth.
- On New Dereth, AC2 dungeon pieces come from the land itself.

## 0.2.8 (2026-11-23)

- macOS: fixed arrow keys typing odd characters into text fields.

## 0.2.7 (2026-11-21)
- No changes of its own; built with the latest shared code.

## 0.2.6 (2026-11-20)

- Windows: the taskbar now names the editor Lyceum.

## 0.2.5 (2026-11-14)

- Just moving code around

## 0.2.4 (2026-11-09)

- Just moving code around

## 0.2.3 (2026-11-05)

- Export reports Launch worlds as unsupported before changing the output folder.
- macOS: Intel Macs are no longer supported; Apple silicon only.

## 0.2.2 (2026-10-28)

- Moving code; no material changes

## 0.2.1 (2026-10-26)

- Definition shows a weenie read only; Edit opens it in its own Editor tab.
- Each kind of weenie gets its own sections, with many more fields.
- Portals list who may use them; flag fields are dropdowns of check boxes.
- Fields changed from the server's are marked; a right click puts one back.
- Choose a weenie's model and icon from pictures.
- The weenie editor shows how a weenie looks, and picks clothing, colors and shade by sight.
- New Characters tab: choose a level, archetype, heritage and skills, then Play As.
- Characters: see and reroll the gear before playing, replace any slot, kits and carried items.
- Characters: augmentations, luminance, summoning mastery, titles and quest flags, including those a place checks.
- Characters: export a character for another world.
- The character builder is faster and laid out in tabs, with Reset beside Play As.
- New Weenie: start from a plain one of 14 kinds, or copy any weenie.
- Edit what a weenie carries, spawns and casts, with chances in percent.
- Edit a creature's attributes, vitals, skills and body parts.
- Emotes read as plain lines, each set with its chance of running.
- The editor lists a weenie's problems; a click goes to the field.
- Find usages shows what carries, spawns or gives a weenie.
- A pack's own weenies can be deleted once nothing uses them.
- Descriptions and speech are written in boxes of several lines.
- A Quests tab lists every quest, where it's used, and changes, renames or removes them.
- A Treasure tab lists every loot table, where it's used, and edits them.
- Levers, pressure plates, doors and creatures can be linked to what they set off.
- The spawn tool's New... makes every weenie, portals included.
- With Collision on, the flying camera slides along walls and floors and steps over small lips.
- Generators that run between set times get From and Until date fields.
- Pickers for palettes, sound and motion tables; long lists are fast.
- The pointer hides while turning the camera, and Play hides windows over the view.
- On macOS 26, Lyceum's icon is drawn in the system's own style, as Dereth's is.
- Fixed the grid and handles stopping short of the world view's edges above 100% UI scale.
- Fixed Play As stalling in some dungeons.
- Fixed Live losing server weenies, quests and spawns after Put back or a refused edit.
- Fixed a removed house leaving behind what was placed in its basement.

## 0.1.1 (2026-10-24)

- Lyceum is faster while flying, browsing scenery and with big dungeons open.
- Build worlds on the Infiltration (February 2005) data files, portal and cell alike.
- Export a world for Empyrean, ACE or GDLE with `lyceum export`.
- Fixed the start screen listing a world twice.
- Drop any retail building from Place, with its rooms and doors, then move it.
- Dropped cottages, villas and mansions are houses players can buy.
- Find rooms in Hierarchy and keep favorite scenery handy.
- Search scenery, filter it by several kinds, star favorites, and tag it by right click.
- Scenery lands on the ground, or on top of what you click.
- Terrain brushes have icons and dropdowns, and a radius in land vertices.
- The world view no longer draws behind the panels.
- Going to something in a room from Nearby takes you into that room.
- Dungeon pieces are whole rooms, drawn as floor plans and grouped by shape.
- Click a doorway or an empty square to see what fits there.
- Delete a room or a whole dungeon, with what stands in it.
- Choose a look to restyle a whole dungeon; renaming renames its portals.
- Doors snap into doorways, and Ctrl+D copies what is selected.
- Lyceum reopens where you left off, window and world.
- Add your own dungeon pieces from glTF and join them in the kit.
- Import your own models from glTF.
- Check how collision fits your model and compare replacement models.
- Playtest characters keep their progress between playtests.
- Play inside the editor's world view; Stop ends the playtest.
- Live edits update the running playtest without logging out.
- Scale the editor's panels from Settings or with Ctrl+= and Ctrl+-.
- Lay out dungeons on a grid a floor at a time, building up and down from where players arrive.
- New dungeons start on the open sea floor, near where you choose.
- Dungeons are a mode: go in from the list, name them, and choose their look.
- Things placed in a dungeon room move and go with it.
- Portals are added like any object; their card picks where they lead.
- A new default layout, with a Tool tab that follows the tool, kept as you arrange it.
- The camera keeps its own speed indoors (10 m/s to start) and outdoors (100 m/s).
- With Collision on, a camera stuck inside something passes through until it is clear.
- With Collision on, the camera passes through doors.
- Shift no longer lowers the camera while you type.
- New weenies take the name you type.
- See the server's weenies and generators in place; your first change copies them.
- Empyrean comes with Lyceum; download its world database from the editor.
- Upgrade older world sources with backups and keep their assigned IDs.
- `lyceum new` makes a world, from the sample or empty.

## 0.1.0 (2026-10-20)

- First release of Lyceum, the world builder.
- A start screen opens your recent worlds, or a new one from the sample.
- Edit a world in a window that draws it as the client does.
- Place and move statics, shape the land, add spawns and build dungeons.
- Play your world in Dereth's client on Empyrean, straight from the editor.
- Export a world's weenies, spawns and quests for GDLE.
- Every change is saved as a content pack, and packs that disagree are all listed at once.
- The `lyceum` command builds, checks, bakes and imports worlds.
