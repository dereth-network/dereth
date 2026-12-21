# Declared windows

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin says **what** its window is, never where its pixels go. A window is a tree of typed
nodes; each host draws it its own way: in the look of the interface the player chose, as a
focus-driven window a controller moves through, or, a host with no display, not at all (it keeps
the tree, which a test can read and click). How Dereth's clients draw it is in Dereth's host
notes. A window the plugin draws itself, to the
pixel, is the other kind ([immediate.md](immediate.md)).

```lua
local win = ui.window{ id = "main", title = "Looter", width = 30,
  ui.toggle{ id = "auto", text = "Loot corpses", value = false },
  ui.button{ id = "now", text = "Loot open container" },
  ui.list{ id = "log", columns = { "Item", "Rule" }, rows = {} },
}
win:get("log").rows = { { "Pyreal", "value" } }   -- or ui.get("main.log").rows = …
on("ui.clicked", function(e) if e.id == "now" then ... end end)
```

`ui.window{...}` declares (or replaces) the window with that `id` and answers a handle:
`win:get(id)` is a node's handle, `win:close()` hides the window (keeping its tree) and
`win:show()` shows it again, while the plugin answers the player ([opening a
window](#opening-a-window)). Setting a property on a node handle changes it in the window; reading
one reads it back, `id` and `kind` the node's own. `ui.get("window.node")` is the same handle by
path. Reading or setting a property of a node the window does not hold raises
`no node "<id>"`, and of a window the plugin has not declared `no window "<id>"`. A host may show a window's
tree afresh less often than a plugin changes it (Dereth's clients at most 30 times a second): a
plugin changing it faster has its changes shown together, the latest each time (a window opened,
closed or sized shows at once).

## HUDs

`ui.hud{ id = …, anchor = …, nodes… }` declares a **HUD**: a small window that stays on the
screen, with no frame, title or close box, placed by `anchor` (`top_left`, `top`, `top_right`,
`left`, `center`, `right`, `bottom_left`, `bottom`, `bottom_right`; `top_left` when absent). Its
only controls are buttons, toggles and lists: a HUD holding an `input`, a `textbox`, a `number`, a
`choice`, a `slider` or `tabs` is refused. Only its buttons, toggles and list rows take the mouse,
and only where nothing of the game's stands: a click on one of the game's own panels (its chat,
toolbar, radar or any other) goes to the game even with a HUD drawn over it, and a click anywhere
else off the HUD's controls goes through to the game. It answers the same handle as a window, and
needs the host capability `ui.hud`.

```lua
local hud = ui.hud{ id = "xp", anchor = "top_right", ui.label{ id = "rate", text = "0 / hour" } }
hud:get("rate").text = "1.2M / hour"
```

**Unlocking the HUDs.** The player moves any plugin's HUD by unlocking the HUDs:
`/plugin huds unlock` (`/plugin huds lock` locks them again, `/plugin huds` alone toggles; the
plugin panel has no toggle for it). While they are unlocked, every plugin's HUD is outlined and a
press anywhere on one takes hold of it: it follows the pointer until let go, and its controls take no
input, so its plugin hears nothing of the press. The place the player puts it is kept for the
character, as a window's is, and the HUD stands there from then on, its anchor aside; it is kept
wholly on the screen as it is dragged, as it opens and whenever the screen or the interface's
scale changes. Locked again, the HUD stays where it was put, takes no press but on its controls,
and they answer as before. This holds under every interface a host has; an interface with a HUD
layout of its own keeps the place there, for the character, the moment the player lets go. A host
that draws no HUDs keeps the rule for their controls.

## Nodes

A node is `ui.<kind>{ properties, children... }`: named keys are properties, the list part is the
children. An unknown kind, an unknown property or a value of the wrong type is refused with an
error; ids are unique within a window; a window or HUD cannot hold a window or a HUD. A window holds at most 2,000
nodes, 16 deep; a list at most 10,000 rows; one text (a property, an entry of a list, a cell, a
drawing's words) at most 4,096 characters, and a window's text at most 64 KiB all told; a canvas
at most 1,000 draw commands. A declaration or a change past one of these is refused, the window as
it was.

| kind | properties | holds nodes |
|---|---|---|
| `window` | `title`, `width`, `height`, `resizable` (boolean), `minimize` (boolean), `min_width`, `min_height`, `max_width`, `max_height`, `gap`, `align`, `justify` | yes |
| `hud` | `anchor`, `width`, `gap`, `align`, `justify` | yes |
| `row`, `column` | `gap`, `align`, `justify` | yes |
| `group` | `title`, `gap`, `align`, `justify` | yes |
| `separator` | none | no |
| `label` | `text`, `color` (a color), `width` | no |
| `button` | `text`, `enabled`, `icon` (an icon from the game's data, by id), `color` (a color), `width` | no |
| `toggle` | `text`, `value` (boolean), `enabled`, `icon` (an icon from the game's data, by id), `color` (a color) | no |
| `meter` | `value`, `max`, `style` (`neutral`, `health`, `stamina`, `mana`), `text`, `width` | no |
| `list` | `columns` (each a heading, or `{ title, width, grow, min_width }`), `rows` (lists of cells: a string, a number, or `{ text, color, icon }`), `selected` (a row from 1, or nil), `height`, `width` | no |
| `image` | `src`, `icon` (an icon from the game's data, by id), `text`, `width`, `height` | no |
| `tabs` | `selected` (a page from 1) | only `group`s: each a page, its `title` on its tab |
| `number` | `text`, `value`, `min`, `max`, `step` (numbers), `enabled` | no |
| `choice` | `text`, `options` (strings), `value` (one of them), `enabled` | no |
| `canvas` | `width`, `height` (pixels), `background` (a color), `draw` (draw commands, below), `fit`, `pointer` | no |
| `input` | `text` (its label), `value` (the text), `placeholder`, `enabled`, `width` | no |
| `textbox` | `value` (the text, lines split at `\n`), `editable` (boolean), `height` (lines), `width` | no |
| `slider` | `text`, `value`, `min`, `max`, `step` (numbers), `enabled`, `width` | no |
| `hotkey` | `command` (a command line, as typed after the `/`), `text`, `key` (`Ctrl+…` or `Alt+…`) | no |
| `chart` | `width`, `height` (pixels), `series` (each `{ values, color, label }`), `min`, `max`, `style` (`line` or `bar`) | no |

Every node but a window and a HUD also takes `grow` (its share of the room left over, a number from
0), `min_width` and `max_width` (cells) and `min_height` and `max_height` (lines): how it is laid out
([Layout](#layout), below).

A `tabs` node shows the chosen page below its tab bar. When the page titles would be crowded,
the desktop client shows the current page name in a box that opens a scrolling list of pages.
In either layout, choosing a
tab is a `ui.selected` event (`rows = { page }`) and shows that page. A `number` shows its value
between a step down and a step up, kept between `min` and `max`; a `choice` shows its value on a
box that opens the list of its options, and the option the player picks there is its new value.
Either change is a `ui.changed` event with the new value, already set on the node. A `list` with
more rows than it shows scrolls (the wheel, its scrollbar, or the pad's focus moving through its
rows); scrolled to its end, or with every row in sight, it keeps its last row in sight as rows are
added at its end, so a log shows its newest line.

An `image` shows a PNG picture: `src` names a file in the plugin's package (`"maps/town.png"`) or
a picture the plugin fetched (the name `net.fetch{ …, as = "image" }` answered, see
[peers.md](peers.md#https-net)). It is scaled to the node's size; `text` is a caption, and is shown
in its place while there is no picture. A host that draws it draws it as a picture of its own. A
picture is looked at once, as it arrives (with its package, or fetched): one over 1,024
pixels a side, or one that would take the plugin's pictures over 32 MiB decoded, is not kept, and
the image shows its caption. For one too large, the plugin's console says `the picture <src> is
<width> by <height> pixels, over 1024 by 1024: it is not shown`, and a fetch of it fails
([peers.md](peers.md#https-net)). Pictures are
made one a frame, an image showing its caption until its turn.

An `input` is one line the player types in, a `textbox` lines of text (typed in when it is
`editable`): each change is a `ui.changed` event with the whole text, a player gesture, and stays on
the node. A host that draws them does not build the window again under the player's caret while
they type. A `slider` is a number dragged between `min` and `max` in steps of `step`: each step
it lands on is a `ui.changed` event with the new value. A list cell may be `{ text, color, icon }`:
the row is drawn in the first color one of its cells names. Every control may have a `tooltip`, a
line the host shows when the pointer rests on it.

An `image` with an `icon` shows that icon from the game's data (`obj.icon` of an object, a spell's
icon) instead of a picture, where the host has the game's data (`ui.icons`); a list cell's `icon`
is drawn at its row's start.

A `button` or `toggle` with an `icon` shows that icon on its face: with no `text`, the face is a
square a control high, so a row of them makes a narrow strip of controls; with text, the icon is in
a square at the start and the text after it. A toggle's icon stands in its check box's place: bright
while the toggle is on and dimmed while it is off. Its `color` is an accent: an icon toggle is ringed
in it while on and faintly while off, a plain toggle's text is drawn in it while on, and a button is
ringed in it. A host without the game's data draws the face without the icon.

A spell's icon by its name is `magic.find(name)[1].icon` ([api.md](api.md)). The
[mini-control example](examples/mini-control/) is a strip of icon toggles at the screen's left
edge, each showing a spell's icon found that way.

**The game's own panels** (`retail_ui`, a host that draws the game's interface): a plugin hides,
shows or moves the game's panels by name: `retail_ui.hide("radar")`,
`retail_ui.show(p)`, `retail_ui.move("chat", x, y)` (screen pixels, the panel's top left),
`retail_ui.set(p, { hidden, x, y })`, and `retail_ui.reset(p)` gives the panel back as the player
had it. The panels are `chat`, `vitals`, `side_vitals`, `toolbar`, `radar`, `panels`,
`environment`, `combat`, `power_bar`, `examination`, `fellowship`, `experience` and `target`. The last plugin to set a panel has it; a
plugin's panels are given back when it unloads.

A host applies them to what its interface has that does what the panel does, and leaves alone
what it cannot do (the call still succeeds); `show` on an interface whose panels are docked is no
more than not hiding. What each panel is:

| panel | what it is |
|---|---|
| `chat` | the chat window |
| `vitals` | the vitals: health, stamina and mana |
| `side_vitals` | the vitals shown side by side, where the interface has them apart |
| `toolbar` | the shortcut bar |
| `radar` | the radar |
| `panels` | the panels of the character, inventory, spellbook, social, allegiance, map, settings and journal |
| `environment` | what opens for a vendor, a container, a trade, salvage and maintenance |
| `combat` | the combat controls |
| `power_bar` | the power bar |
| `examination` | the examination of an item or a creature |
| `fellowship` | the fellowship's list |
| `experience` | the experience bar |
| `target` | the selected target's bar |

How each of Dereth's interfaces maps them is [below](#the-games-panels-and-pages).

**The game's own pages.** `retail_ui.open(page)` opens one of the game's pages, as its key or button
would, and `retail_ui.close(page)` closes it; each takes effect at the next frame, and answers false
when this interface has no such page. Opening one is a change the player sees, so it needs the
player's click or command (an activation, as [an action does](permissions.md#gestures-and-automation));
closing one does not. `retail_ui.pages()` gives `{ [page] = open }` for each page the interface has.

| page | what it is |
|---|---|
| `inventory` | the inventory |
| `character` | the character's attributes and skills |
| `spellbook` | the spellbook |
| `effects` | the beneficial effects |
| `map` | the map |
| `social` | the social page |
| `fellowship` | the fellowship (from API 0.15) |
| `quests` | the contracts, else the journal |
| `character_info` | the character information |
| `options` | the options |
| `help` | the urgent assistance page |

How each of Dereth's interfaces maps them, and the places an interface of its own gives a plugin's
HUDs and commands, are [below](#in-dereths-clients).

A `hotkey` declares a key for one of the plugin's commands. The plugin never sees a key: it names
the command and the key it would like, and the host binds it. Pressing it runs the command as if
the player had typed it (the plugin's command handler hears its words), and it is a player
gesture, as a click or a typed command is. The key must hold Ctrl or Alt (`Ctrl+Shift+F5`,
`Alt+K`; the keys are `F1` to `F24`, `A` to `Z` and `0` to `9`), so a key the game uses alone stays
the game's; a hotkey asking for anything else is refused. A hotkey is live while its plugin is
active, in an open window or a closed one, and shows in its window as its text and its key. The
host binds the key the hotkey asks for under every interface it has (the first plugin to ask for
a key has it), and leaves a key alone while the player types in a text box and while the host's
dialog for a file is up; a test case presses one with a step's `hotkey`. A hotkey whose command the plugin has not claimed
is told to the player.

A player may also give any key to one of a plugin's command lines through the plugin
(`bindings.bind` with `{ command = … }`, [api](api.md#key-bindings)): pressed in the host's own
prompt, it may be a key without Ctrl or Alt, and it comes off whatever had it, a hotkey included.

The key is the player's to change. `/plugin keys` lists every hotkey of the plugins active
here, its plugin, its node and its key; `/plugin key <plugin> <node> <key>` gives it a key of the
player's own, held to the same rule, `none` leaves it with no key and `default` gives it back the
key its plugin asks for. The host keeps the player's keys for every character and across a
restart, and a hotkey the player gave a key has that key whatever its plugin asks for.

`ui.toast(text [, seconds])` shows a line briefly at the top of the screen with the plugin's name:
1 to 30 seconds (5 when left out), three at once a plugin (a fourth takes the place of the oldest).
The host shows the toasts as its own HUD, `dereth.plugins/toasts`; a host that draws no plugin
windows shows each toast as a line in the chat instead, once.

`ui.camera(control, pressed)` works the game's camera as its own keys do, on a host with
`ui.camera`, for a plugin whose manifest names the `ui.camera` permission
([permissions](permissions.md)): `turn_left`, `turn_right`, `raise`, `lower`, `closer` and
`farther` go on from the press until they are let go of (`pressed` false), as a held key does;
`default` (the camera's default place) and `first_person` act on the press. A press of a control
held already, or a let go of one not held, changes nothing, and the controls a plugin holds are let
go of when it stops. It is no movement of the character and needs no gesture.

A `canvas` is a free drawing, in its own pixels from its top left: `draw` is a list of commands,
`{ op = "line", x1, y1, x2, y2, color, width }`, `{ op = "rect", x, y, w, h, color, fill }`,
`{ op = "circle", x, y, r, color, fill }` and `{ op = "text", x, y, text, color }` (colors
`"#RRGGBB"` or `0xRRGGBB`, white when left out; at most 1,000 commands). Setting `draw` again
redraws it: a map, a radar of one's own, a graph. A canvas with `fit = true` takes the room its
window has left (it grows by 1 unless it says its own `grow`, and stretches across its column) and
draws its pixels scaled the same both ways to the largest that fits that room, in its middle, over
its background filling the room: its places and sizes are scaled, its lines' widths and its text are
not, so it stays as readable at any size. In a window the player sizes, a map made larger is drawn
larger. A canvas with `pointer = true` takes the pointer: each turn of the wheel over it, and each
move of a drag begun on it with the left button (followed outside it until the button comes up),
is a `ui.canvas` event with the pointer, the notches and the drag in the canvas's own pixels, so a
map can zoom and pan; the wheel over it no longer scrolls the window's body. A `chart` draws each series as a line through
its values (or as bars side by side), between `min` and `max` (the values' own when left out),
with each series' label along its top. Both are drawn in the interface's text; a host with no
display keeps them in the tree.

`width` and `height` are a node's natural size: in character cells across and lines down (a
list's height in rows, a canvas's and a chart's size in its own pixels). The host lays the window
out by the rules of [Layout](#layout) and remembers where the player put it. Every node may have
an `id`; a node the plugin never touches does not need one.

## Layout

Every host lays a window out by these rules, so that a window fills the room it is given: a log
takes the rest of its window, a list's line column runs to the list's right edge, and a window too
short for its nodes scrolls. A host that draws lays out in its own fonts; a host
with no display lays out with the reference measures below, and Dereth's plugin test cases check
what it computes.

**Measures.** A host lays out in layout units (a screen pixel at scale 1) from its font: a
**cell** (a character's width: a tenth of `0000000000`'s), a **line** (the text's line height), a
**control** (a one-line control's height: a line and 6, rounded, and at least a check box's side
and 4), a **gap** of 3, a group's **padding** of 6, a list's **rim** of 2, a **row** of a list (a
line and 2), and its check box's side and its scrollbar's width. The reference measures are a cell
of 7, a line of 16, a check box of 11 and a scrollbar of 8 (so a control is 22 and a list's row
18), and every character is a cell wide.

**What a node asks for.** Each node has, across and down, a **least** size it is never made
smaller than, a **natural** size it asks for, and a **most** size (none unless it says). `width`
(cells) and `height` (lines) set the natural size; `min_width`, `max_width` (cells) and
`min_height`, `max_height` (lines) bound all three, over any least the node has of itself (a `max_width` under it lowers it; a `min_width` over a `max_width` wins). A labeled control's label is its text and a
cell (nothing when it has no text).

| node | natural width | natural height | least |
|---|---|---|---|
| `label` | its text and half a cell | a line | its natural size |
| `hotkey` | its text, its key and a cell | a line | its natural size |
| `button` | its label, in the face the host draws a button's label in, and at each end half a control and a gap; at least 3 cells. With an `icon`: a control with no text, else a control, a gap, its label and half a control and a gap | a control | its natural size |
| `toggle` | its check box, two gaps, its text and half a cell; with an `icon`, a control in the check box's place (and a gap and its text and half a cell, when it has text) | a control | its natural size |
| `meter` | 20 cells | 0.9 of a line, at least 12 | its natural size |
| `number` | its label and 14 cells | a control | its natural size |
| `choice` | its label and its box: the longest of its options and its value (at most 40 cells), two cells and a control; at least 8 cells | a control | its natural size |
| `input` | its label and 20 cells | a control | its natural size |
| `slider` | its label, 20 cells for its track and 7 for its value | a control | its natural size |
| `textbox` | 30 cells | its lines (4) and 8 | 10 cells; a line and 8 |
| `list` | its columns (below), a cell between each two, a line and a gap where a row has an icon, its rim and a gap at each side, and a scrollbar and a gap when it has more rows than it shows; at least 8 cells, unless its `min_width` or `max_width` is less | a line and 2 for its headings (when it has any), its rows (its `height`, else as many as it has, 1 to 8), and its rim above and below | its columns at their least; three rows, or fewer where it asks for fewer |
| `image` | 24 cells | 12 lines | its natural size |
| `canvas`, `chart` | its own pixels (160 by 80 when it gives no `width` or `height`) | its own pixels | its natural size |
| `canvas` with `fit` | its own pixels | its own pixels | a quarter of them each way, at least 16 |
| `separator` | two gaps and 1 | two gaps and 1 | its natural size |

**Columns and rows.** A `column` (and a window, a HUD, a group, each tab's page) sets its nodes one
above the other, `gap` apart (a gap when it says none); a `row` sets them side by side, `gap` apart
(two gaps when it says none). Along its direction a container asks for its nodes' sizes added up,
with the gaps; across, for the largest of them. A group adds its padding round its nodes and a line
over them for its title, and is at least as wide as its title and a cell. A window's or a HUD's title
is in its frame, and takes no room of its body. `tabs` ask for a control
and a gap for the row of tabs (each tab its title and 34, at least 70), and for the widest and the
tallest of their pages, so a window keeps its size from page to page; their least width is the
chosen tab's and 28 for each other tab (narrower, the tabs share their row), and their least height
the row of tabs and the smaller of the chosen page's least height and three lines. A page shorter
than its nodes' least height **scrolls** under its row of tabs, which stays where it is: its nodes
are laid out at their least height and as wide as the page less its scrollbar's room (the
scrollbar and a gap), and the wheel, its scrollbar and the pad's focus move through them. So a
window with tabs that is too short scrolls its page, not its tabs.

**Sharing the room.** Laid out in a size, a container gives each node its natural size along its
direction. The room left over goes to the nodes that grow, in proportion to their `grow`, none past
its most size (what one cannot take goes to the others); where none grows, it is left at the end
(`justify = "start"`, the default), or put before the nodes (`"end"`), half before and half after
(`"center"`), or between them (`"between"`). Room short is taken from the nodes above their least
size, each in proportion to how far above it it is, none below its least. Each node's edges are
whole units, rounded.

**Across.** In a column every node takes the column's whole width, within its least and most,
but an image, a canvas (unless it fits its room) and a chart, which keep their own size and stand at the column's start. In a
row a list, a text box, a separator and a container take the row's whole height; every other node
keeps its own height and stands in the row's middle. A container's `align` (`"stretch"`, the
default, or `"start"`, `"center"`, `"end"`) otherwise keeps each of its nodes at its natural size
across, at its start, middle or end.

**What grows.** A container grows as much as the most growing node it holds, so a growing list
deep in a window takes the window's room. A row grows down its column only by the nodes that take
its height (a list, a text box, a container): a field growing across a row fills the row's width
and leaves the row one control high. Where no node of a window says `grow`, its last list or text
box grows by 1; on each tab's page the same, page by page.

**A list's columns.** A column is a heading (`"Line"`) or `{ title, width, grow, min_width }`. A
column of a `width` is that many cells. Any other asks for its widest heading or cell (of its first
500 rows), at most 40 cells, and is at least its `min_width` (cells), else its heading and at least
3 cells. The list's width less its rim and gaps, its icons' room, its scrollbar's room and the cells
between its columns is shared among its columns as a row shares its room: where no column says
`grow`, the last column of no `width` grows by 1. A cell's text is cut with an ellipsis to its
column.

**Labels in line.** The labels of the `number`, `choice`, `input` and `slider` nodes with text that
a column holds are as wide as the widest of them, so their boxes start in one place.

**The window.** A window asks for its nodes' natural size, and at least its own `width` and
`height`.
Its host keeps it at least as wide as its nodes' least width and within the bounds it declares and
the screen; a body narrower than its nodes' least width has them laid out at it. A body shorter
than its nodes' least height **scrolls**: its nodes are laid out at their least height and as wide
as the body less its scrollbar's room (the scrollbar and a gap), and the wheel, its scrollbar and
the pad's focus move through them. A HUD is laid out at its natural size.

## Resizable windows

The player sizes a window by dragging its left, right or bottom edge, either bottom corner, or the
grip in its bottom right corner (its top edge is the title bar, which moves it). The grip is part of
the window's frame and takes nothing from its body: in the frame's corner, inside its border, the
interface's own mark, or none where the frame's corner is a handle already. The
frame keeps as much room round the body below it as at its sides. The window stays
within `min_width`/`max_width` (character cells) and `min_height`/`max_height` (lines) when it
declares them, and within the screen. What the new size does to the window's nodes depends on how
the window is declared:

| `resizable` | what the player's size does |
|---|---|
| `true` | The nodes are laid out again at the new size ([Layout](#layout)). On letting go, the plugin hears `ui.resized` with the size in cells and lines, and the window keeps that size when the plugin declares it again. |
| left out | The nodes are laid out again at the new size, as for `true`; the host keeps the size, and the plugin hears nothing. |
| `false` | The window keeps the size its nodes ask for, and has no grip. |

Either way the window is never narrower than its nodes' least width or its title's room, and a
window shorter than its nodes scrolls.

The host remembers each window's size for the character, with where the window was put, and opens
the window there again. A window is kept on the screen as it opens and whenever the screen or the
interface's scale changes, so at least its title bar can always be reached.

## Minimizing a window

A window declared `minimize = true` has a minimize button in its title bar, beside its close box: a
bare solid triangle in the interface's own color for it, as gold as the mark on its close box or as
its title, with no frame or edge, pointing down while the window is whole and right while it is
rolled up, and lit under the pointer. A press on it rolls the window up to its title bar: the frame
keeps its place and width, closes right under the bar, and its nodes are not shown. A press on it
again shows the window whole, at the size it had. While rolled up a window cannot be sized.

The plugin hears `ui.minimized` as the window rolls up and `ui.restored` as it is shown whole; a
plugin with a compact form of its own can declare it then. Declared again, a window stays rolled up
or whole as it was. The host remembers the state for the character, with the window's place and
size, so the window opens rolled up again. A window that does not declare `minimize` has no such
button.

## Opening a window

A window opens only when the player asks. Every window and HUD starts closed: one a plugin declares
is open only if it was open already, or if the plugin declares it while answering the player (a
press on one of its windows, one of its commands typed, bound to a key or put on a slot, the
player opening its main window from the plugin bar). `win:show()` opens a window only while the
plugin answers the player; shown of the plugin's own accord (as it loads, on a timer, on a game
event), it stays closed. The player opens a plugin's main window from the plugin bar, and a
plugin opens the rest, and its HUDs, as it answers them. Use `auto_open = false` on a window
to keep it closed when a click or command rebuilds it. An explicit `win:show()` during
that gesture still opens it. A window the player had open opens again
when its plugin is reloaded and declares it again; at the next start, every window is closed.
Logging out closes every plugin window and HUD that is open, and the plugin panel; the plugin hears
`session.logout`, and each stays closed until the player opens it again.

## The plugin bar

Outside the windows, the host shows a **plugin bar**: a button for each plugin active in the
session's part that has a window or a HUD, showing its name, what it says it is doing, and whether
its main window is open. The main window is the one with id `main`, or else the first window it
declared, or else its first HUD. A click on a button opens or closes that window, and the plugin
hears `ui.opened` or `ui.closed`. The
player moves the bar by its handle at its left end and widens or narrows it by its grip at its
right end; the host remembers where and how wide for the character. The bar is never wider than the
screen: where its buttons do not all fit, the wheel over it and its two steps scroll them along.

A window the player opened takes the pad's focus as it opens: one opened from the plugin bar or
the pad's menu, or one its plugin opens while answering the player (a press on one of its windows,
one of its commands typed, bound to a key or put on a slot). A window a plugin opens of its own
accord (as it loads, on a timer, on a game event) never takes it.

`ui.status(state)` sets what the bar shows for the plugin: `running` (the default), `paused` or
`idle`; any other value is an error. A plugin the host stopped on a fault shows `error`, whatever
it last said.

## Events

| event | when |
|---|---|
| `ui.clicked` `{ window, id }` | a button was clicked |
| `ui.changed` `{ window, id, value }` | a toggle was flipped, a number stepped, a choice picked or a slider moved; its `value` is already the new one |
| `ui.selected` `{ window, id, rows, column }` | rows of a list were selected (`column`, from 1, the column the pointer chose in), or a tab chosen |
| `ui.closed` `{ window }` | the player closed the window, from its close box or the plugin bar |
| `ui.opened` `{ window }` | the player opened the window from the plugin bar |
| `ui.resized` `{ window, width, height }` | the player resized a resizable window (cells and lines) |
| `ui.minimized` `{ window }` | the player rolled the window up to its title bar with its minimize button |
| `ui.restored` `{ window }` | the player showed a rolled up window whole again with its minimize button |
| `ui.canvas` `{ window, id, x, y, wheel, dx, dy }` | the wheel turned over a canvas that takes the pointer (`wheel` notches, up positive), or the pointer dragged across it (`dx`, `dy` this move); `x`, `y` where the pointer is; all in the canvas's own pixels |

A click is a player gesture (see [permissions.md](permissions.md)), and only where the player sees
what they click: a window takes input only while it is open, and then only on what the host draws
of it (its title bar alone while it is rolled up); a HUD only on its controls. A declared window or
HUD takes no drop: a game object the player lets go over one is the host's to drop, as anywhere off
a plugin's own window ([immediate.md](immediate.md#drags)), and its plugin hears nothing of it.

## The tree as text

A host with no display shows a window as text, one node a line, indented two spaces a level: the
kind, `#id` when there is one, then the properties in name order, each `name=` and its value as
JSON. `kind`, `id` and the nodes a node holds are not among its properties. In the JSON, text is in
double quotes, with `"`, `\`, a line feed, a carriage return and a tab written `\"`, `\\`, `\n`,
`\r` and `\t`, any other character below U+0020 as `\u` and four lower-case hexadecimal digits, and
every other character as itself; a whole number within ±2^53 is its digits, any other number
[its text](#a-numbers-text) (`0.1`, `1e-5`, `1.5e16`), and an infinity or a NaN `null`; a table is a JSON
list, or an object with its keys in name order (an empty table is `[]`).

```text
window #main title="Looter" width=30
  toggle #auto text="Loot corpses" value=false
  button #now text="Loot open container"
  list #log columns=["Item","Rule"] rows=[["Pyreal","value"]]
```

Dereth's plugin test cases compare windows in this form.

### A number's text

Where the host writes a number that is not a whole number within ±2^53 as text (a table's key,
a window's text form), it writes the shortest decimal that reads back as the same number: plain
where its magnitude is from 1e-4 up to 1e16 (`0.1`, `1.5`, `123456.25`), and otherwise in exponent
form, the digits, `e` and the exponent (`1e-5`, `2.5e-7`, `1.5e16`, `1e300`); a whole number past
2^53 in plain form keeps a `.0` (`9007199254740994.0`). The infinities are `inf` and `-inf`. No key
is NaN, for Lua allows none; a window's JSON writes an infinity or a NaN as `null`.

### A window's layout as text

A host writes a window's layout as text as it writes its tree: each node's kind and `#id`, then its place in its
parent (its top left, from the parent's; a group's nodes from the group's own top left) and its
size, `x,y wxh`; a labeled control's label width (`label=`); a list's column widths, `,` between,
and the rows it shows (`columns=` and `rows=`); for a body or a tab's page that scrolls, the height
it scrolls through (`scrolls=`); and for a canvas that fits its room, where its drawing stands in
that room and the drawing's size (`drawn=x,y wxh`). Each figure is in layout units, a whole number
written without a point (`280`) and any other number with as few digits as give it back (`4.5`).
The window's own line, `window #<id>` (or `hud #<id>`), has no place, and has its body's size: the
size its plugin keeps for it (the player's, a test case's `resize` step's), or else its
natural size; where that is narrower than its nodes' least width, the nodes are laid out at their
least width and stand wider than the window's line says. Each tab's page is a line of its own under
its `tabs`, its kind (`group`) and no id, standing under the row of tabs (at `0,25` at the reference
measures), every page as wide and as tall as the chosen one. A host with no display writes each
open window and HUD so, at the reference measures, at the size its plugin keeps for it or else its
natural size; a test case's `layout` has each after a line `window <plugin> <id>`:

```text
window #main 280x320
  label #head 0,0 280x16
  list #a 0,19 280x104 columns=270 rows=4
  list #b 0,126 280x194 columns=270 rows=9
```

A test case's `layout` expectation compares windows in this form.

## In Dereth's clients

How Dereth's clients draw what this page, [immediate.md](immediate.md) and
[overlays.md](overlays.md) describe. What each interface draws, and the pad under each, are in
[the README](README.md#what-each-interface-draws).

### Declared windows in Dereth

The desktop and browser clients draw a plugin's window tree in the look of the interface the
player chose; the headless client keeps the tree, which a script can read and click. They show a
window's tree afresh at most 30 times a second: a plugin changing it faster has its changes shown
together, the latest each time (a window opened, closed or sized shows at once). They lay out in
their own fonts, and draw a picture node as a picture of its own.

**HUDs.** Unlocking and dragging a HUD holds under every interface of the desktop and browser
clients: under Horizon the place is the HUD's in Horizon's own HUD layout, kept with it for the
character the moment the player lets go. A plugin's HUD is one of the elements of Horizon's HUD
layout editor, moved, scaled and kept like them (by plugin and window id); unlocked, it is moved by
a drag without the editor. A plugin's commands (`commands.add`) are offered on Horizon's Spellbook's
*Plugins* page, to be put on a cross hotbar slot; the slot runs the command as the player typing it
would, a gesture. Where a frame's corner is a handle already (Horizon's), a window has no mark of
its own for sizing.

**Hotkeys.** The desktop and browser clients bind the key a hotkey asks for under every interface
(the first plugin to ask for a key has it), and leave a key alone while the player types in a text
box and while the host's dialog for a file is up. The headless client's script presses one with
`ui hotkey <plugin> <node>`.

**The tree as text.** The headless client prints each open window in the text form
(`ui layout`), at the reference measures, at the size its plugin keeps for it or else its natural
size; `ui dump` prints each window's tree.

### The game's panels and pages

Each interface of the desktop and browser clients applies a plugin's panel requests to what it has
that does what the panel does, and what it cannot do it leaves alone (the call still succeeds):

| panel | modern | classic (hidden only: its panels are docked) | Horizon |
|---|---|---|---|
| `chat` | the chat window | the HUD's chat | the log window |
| `vitals` | the stacked vitals | the HUD's vitals strip | the parameter bar |
| `side_vitals` | the side-by-side vitals | none | none |
| `toolbar` | the toolbar | the HUD's toolbar | the hotbars |
| `radar` | the radar | the HUD's radar | the minimap |
| `panels` | the panel stack | the side pages | the character, inventory, spellbook, social, allegiance, map, settings and journal windows |
| `environment` | the environment panel | the windows docked for a vendor, a container, a trade, salvage and maintenance | the loot, shop, trade, salvage and housing windows |
| `combat` | the combat panel | the combat and spell bars | the stance gauge |
| `power_bar` | the power bar | none (part of the combat bar) | none (part of the stance gauge) |
| `examination` | the examination panel | the examination page | the examine window |
| `fellowship` | none | none | the party list |
| `experience` | none | none | the EXP bar |
| `target` | none | none | the target bar |

Under Horizon a panel is hidden or moved as an overlay: the player's own layout and window places
are kept, and come back when the plugin lets go. `show` under the classic interface and Horizon is
no more than not hiding.

| page | modern (the panel its key toggles) | classic | Horizon |
|---|---|---|---|
| `inventory` | the inventory | the inventory | the inventory window |
| `character` | the attributes, else the skills | the character's attributes and skills | the character window |
| `spellbook` | the spellbook | the spellbook | the spellbook window |
| `effects` | the beneficial effects | the beneficial effects | none |
| `map` | the map | the map | the map window |
| `social` | the social panel | the social page | the social window |
| `fellowship` | the fellowship panel | the fellowship panel | none |
| `quests` | the contracts, else the journal | the contracts | the journal window |
| `character_info` | the character information | the character information | none |
| `options` | the options | the options | the settings window |
| `help` | the urgent assistance panel | none | none |

Under the modern interface a page is there only when its key's panel is, as the layout has it.

### Immediate windows

Dereth's desktop and browser clients draw a plugin's immediate windows; the headless client keeps
them (its `immediate` script commands press, type and paste, and `immediate dump` prints what it
keeps). Stacked among the interface's own windows, the plugins' windows stand over every window of
the interface's and every declared plugin window, and under a question the client or the
interface asks (the classic interface's modal box, Horizon's and the client's own questions).
Dereth does not yet change the pointer's shape for `cursor`, place an input method's box at
`text_rect`, or let the controller reach these windows.

The desktop client offers `ui.drag` under each of its interfaces, carrying a plugin's drag as that
interface's own drag of the item from a pack or the paper doll: only an item the character owns,
while the button is still held, and nothing while the pointer already carries something. The
browser and headless clients don't offer it yet.

### Marks in the world, on the radar and the map

The desktop and browser clients draw a world marker as a dot and its label, and the other marks as
[overlays.md](overlays.md) describes, under every interface, on the radar and the map where the interface
has them; an outline is drawn in the 3-D view itself. The headless client draws nothing and offers
none of the four `overlay.*` capabilities.

**Presses on the map.** The desktop and browser clients tell the presses on the world map of every
interface: the modern interface's map page, the classic interface's map page (which takes no middle
button), and Horizon's map window, where the pad's A at the map's cursor is a left press there. The
headless client has no map and offers no `map.clicks`.

**Picks in the world.** Dereth's key for `world.picks` is *Pick for Plugins*, on the key page, with
no key until the player binds one.

### The retail client

The retail client draws a plugin's declared windows, HUDs and immediate windows, the plugin bar
and the host's own panel in a layer over the whole client, in the game's own window art, laid out
as the desktop client lays them out over its classic interface. A press, a move or the wheel over
one of them is the layer's, and anything else goes on to the client; keys are the layer's only
while one of its lines or boxes has the keyboard. It moves none of the game's own panels and opens
none of its pages (it offers no `retail_ui`), and it does not offer `ui.drag`.
