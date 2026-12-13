# Windows of a plugin's own drawing

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin on a host with the `ui.immediate` capability (API 0.8) can draw windows itself: each frame it has
something new to show, it sends the whole set of its windows as textured triangles with clip
rectangles, over textures it uploads, and the host draws them over the game. It is for what
declared windows ([ui.md](ui.md)) can't say: a picture placed to the pixel, a look of the plugin's
own, an interface toolkit that draws immediate-mode. Declared windows remain the way to make a
window that looks native under every interface, works on a host with no screen and can be clicked
by a test; this is the other way.

Nothing in a frame names a graphics API: any host that draws textured triangles through a scissor
can draw one, with one fixed blend.

## The area, and its pixels

Everything is in the plugin's **logical pixels**, from the top left of the area the windows are
drawn in. The host tells the plugin that area with `ui.immediate.screen` (`width`, `height`, and
`scale`, the screen's pixels to one logical pixel) as the plugin becomes active and whenever it
changes, and draws a logical pixel `scale` screen pixels wide. A plugin that builds its text at
`scale` keeps it sharp. A plugin hears this event and `ui.immediate.input`, as every event of its
own windows, without subscribing. On a host with `ui.immediate`, every active plugin is told the
area, whether or not it lists the capability or has a window yet: once as it becomes active (loaded,
or its context begun), at the next frame, and again whenever the area's width, height or scale
changes; a telling still waiting is replaced by the next.

## A frame

`ui.immediate.frame(frame, data)` replaces the plugin's windows with the frame's. `frame` names the
windows, back to front; `data` is one buffer holding every list's vertices and indices, and each
list names its two ranges of it:

```lua
ui.immediate.frame({ windows = { {
    id = 1,                                  -- the plugin's own number for the window
    rect = { 10, 20, 300, 200 },             -- left, top, width, height
    captures = { pointer = true, keyboard = false, text = false },
    cursor = "arrow",
    lists = { {
        vertices = { at = 0, len = 80 },     -- bytes of `data`
        indices = { at = 80, len = 24 },
        commands = { { clip = { 10, 20, 310, 220 }, texture = 7, first = 0, count = 6 } },
    } },
} } }, data)
```

- **A vertex** is 20 bytes, little-endian: `x`, `y`, `u`, `v` as 32-bit floats, then red, green,
  blue and alpha, a byte each.
- **An index** is a 32-bit unsigned integer.
- **A command** draws `count` indices of its list from `first`, each added to `base` (0 when
  absent), as triangles, whichever way each winds, over texture `texture`, inside `clip` (left,
  top, right, bottom). The clip is cut to the window's `rect`, and nothing of a window is drawn
  outside it.
- **The blend** is fixed: the texture's color times the vertex's, laid over what is beneath with
  straight alpha. Textures are sampled linearly, clamped at their edges.
- **`captures`** and **`cursor`** say what the window takes from the player and the pointer's
  shape over it: `arrow`, `text`, `hand`, `move`, `resize-ns`, `resize-ew`, `resize-nesw`,
  `resize-nwse` or `none`. **`text_rect`**, a rectangle, is where an input method's box goes while
  the window takes text.

The host draws the last frame each of its own frames until the plugin sends another; a frame with
no windows takes them all away. A command over a texture the plugin has not made draws nothing.
The windows stand over the interface's own windows and the declared plugin windows.

**A frame is refused whole**, saying why, and the last one stays, when it is not a frame: a range
past `data`, vertices or indices that are not whole, a command past its list's indices, of no whole
triangles or naming a vertex its list lacks, two windows of one number, or past a limit:

| limit | |
|---|---|
| windows | 64 |
| vertices | 262,144 a frame, all its lists together |
| indices | 1,000,000 a frame |
| commands | 16,384 a frame |

## Textures

A texture is RGBA, 8 bits a channel, straight alpha, rows from the top, under a number of the
plugin's own:

| Lua | operation | what it does |
|---|---|---|
| `ui.immediate.texture(id, width, height, pixels)` | `ui.immediate.texture` | makes texture `id` (replacing one of that number): from `pixels`, exactly `width * height * 4` bytes, or cleared to transparent when `pixels` is `nil` |
| `ui.immediate.region(id, x, y, width, height, pixels)` | `ui.immediate.texture` with a region | replaces that part of it with `pixels` |
| `ui.immediate.release(id)` | `ui.immediate.release` | frees it |

Both go through one operation, `ui.immediate.texture(id, width, height, region, pixels)`. To make a
texture, `region` is `nil` and `width` and `height` are its size. To replace part of one, `region` is
an array of four numbers, `{ x, y, w, h }` in Lua (`[x, y, w, h]` on the wire), the part's left and
top edges and its size in pixels, and `pixels` holds exactly `w * h * 4` bytes; `width` and `height`
are not read then, and the Lua interface sends `0` for both. A region of no size, one not wholly
inside the texture, or any other shape of `region`, is refused.

A side is 1 to 4,096 pixels; a plugin's textures hold at most 64 MiB together; one call's bytes are
at most 16 MiB, so a larger texture is made cleared and filled region by region. A plugin's
textures go when it is unloaded.

## Input

The host owns the player's pointer and keys; a window's `captures` only say what it wants. What a
window takes reaches its plugin as `ui.immediate.input` at the next frame, and the game does not
see it.

- **The pointer** goes to the frontmost window drawn under it ([below](#where-a-window-is-drawn))
  whose `captures.pointer` is set; a window without it is passed through, as the game's HUDs are,
  and so is any part of a window where nothing of it is drawn. A press gives its window the focus,
  brings the plugin's windows in front of other plugins', and holds the pointer for the window until
  the last button comes up, wherever the pointer goes, so a drag works. A press outside every window
  that takes the pointer is the game's, and takes the focus away. The game still follows the
  pointer as it moves, to draw it.
- **Keys** go to the window with the focus while its `captures.keyboard` is set. Escape goes to it
  once; a second Escape takes the focus back to the game. A key let go reaches the game as well,
  which may have seen it go down.
- **Text** (on a host with `ui.immediate.textinput`) goes to the window with the focus while its
  `captures.text` is set: what the player types, control characters left out, and what they paste
  with the paste keystroke (Ctrl+V or Shift+Insert), which the host reads from the clipboard only
  then. `ui.immediate.copy(text)` puts text on the clipboard, only while one of the plugin's
  windows has the focus.

| `kind` | what | fields |
|---|---|---|
| `move` | the pointer moved over the window, or anywhere while it holds it | `x`, `y` |
| `down`, `up` | a button went down or came up | `x`, `y`, `button` (`left`, `right`, `middle`) |
| `wheel` | the wheel turned | `x`, `y`, `wheel` (notches, up positive) |
| `left` | the pointer left the window | |
| `focus`, `blur` | the window gained or lost the focus | |
| `key` | a key went down or came up | `key`, `down`, `ctrl`, `shift`, `alt` |
| `text` | the player typed text | `text` |
| `paste` | the player pasted text | `text` |

One press on a window, the pointer brought there and a button pressed and let go, is heard as
`move`, then `focus` (where the window did not have it: a `blur` to the window that had it comes
first), then `down`, then `up`; nothing more (there is no click of its own).

A press, the wheel, a key, typed or pasted text, and a drop are the player's gestures on the window,
each giving the plugin an activation ([permissions.md](permissions.md#gestures-and-automation));
the pointer moving over the window or leaving it, and the focus coming or going, are not.

Every event carries `window`, the window's own number. A key is named in lower case: a letter or
digit, `f1` to `f24`, `keypad_0` to `keypad_9`, or one of `backspace`, `tab`, `enter`, `escape`,
`space`, `page_up`, `page_down`, `end`, `home`, `left`, `up`, `right`, `down`, `insert`,
`delete`, `shift`, `ctrl`, `alt`. The rectangles, captures and drawing are those of the plugin's
last frame, so a change takes effect a frame late.

### Where a window is drawn

A window is under the pointer only where the player can see it. It is **drawn** at a point when the
point is inside one of its commands' triangles (its edges included) and inside that command's clip
(cut to the window's `rect`), over a texture the plugin has made, and what is drawn there is at
least **the visible minimum**, an alpha of `1/8` (`0.125`): the texture's alpha at that place (its
coordinates taken across the triangle from its vertices', and sampled as it is drawn, linearly and
clamped at its edges) times the alpha of the vertices' colors taken across the triangle the same
way. A part of its `rect` where it draws nothing, or nothing as solid as the visible minimum, is not
the window's: the pointer, a press, the wheel and a drop there pass through to what is drawn
beneath, another plugin's window or the game. A window no longer in the plugin's frame, and every
window of a plugin that is not active, is not drawn at all; nor is any window while the host draws
none of them (under a loading screen of its own, say), and then none takes input. A host that keeps
the windows rather than drawing them reckons where each is drawn from its frame and textures all
the same.

## Drags

On a host with `ui.drag`, game objects are dragged between the host's own windows (the inventory,
the paper doll, the world) and the plugin's windows of its own drawing, as the player drags them
between the host's windows:

- **What the player carries** on the pointer, an object picked up in the host's window or put
  there by a plugin, is the frame fact `drag`: `{ object }`, or null ([the frame facts](events.md#the-frame-facts)).
  A window can light up what it would take as the pointer passes over it.
- **Let go over a plugin's window**, where it is drawn and takes the pointer, the object is that
  plugin's: it hears `ui.dropped` with `window`, `object` and the place, `x` and `y`, as its input
  gives places. Nothing happens in the game; the plugin acts on it with the actions it has
  (`items.move`, `items.give`), a gesture of the player's. Let go over a part of a window where
  nothing of it is drawn, the drop passes through it as the pointer does: the window's plugin hears
  nothing, and has no gesture of it.
- **`ui.drag(object)`** puts an object on the pointer while the player holds a button down on one
  of the plugin's windows (the press is what starts it; at any other time it is an error). The host
  carries it as the player's own drag: let go over the host's windows or the world, it does what its
  own drop does there (into a pack, onto the paper doll, given, dropped); over a plugin's window,
  that plugin hears `ui.dropped`. Which object the host lets the player pick up is the host's rule.
- **`ui.drag_ended`** tells the plugin that started a drag how it ended: `outcome` is `host` (the
  host's own drop took it), `plugin` (a plugin's window did) or `cancelled` (it was given up). The
  end of a drag is no gesture of the plugin's: only a drop on its own window, which it hears as
  `ui.dropped`, gives it an activation.

A host carries a plugin's drag as its own interface's drag of the item from a pack or the paper
doll would be carried: only an item the character owns, while the button is still held, and
nothing while the pointer already carries something. A host that draws may offer it (a test case
scripts the drags with its `pick_up`, `hold`, `drop` and `cancel_drag` steps); a host that draws
nothing does not. Which of Dereth's hosts offer it is in [ui.md](ui.md#immediate-windows).

## The host

A host offers `ui.immediate` in one of two forms. A host with a screen **draws** the windows; a
host with none (the headless client) **keeps** them: it checks each frame and keeps it and the
textures as a drawing host does, tells the plugin a screen of its own size, and routes scripted
input by the same rules, drawing nothing. A plugin can't tell the two apart, but
`host.capabilities` says which (`"full"` or `"kept"`).

Stacked among the interface's own windows, the plugins' windows stand over every window of the
interface's and every declared plugin window, and under a question the client or the interface
asks. A host does not yet change the pointer's shape for `cursor` or place an input method's box
at `text_rect`. Which of Dereth's hosts draw and which keep is in [ui.md](ui.md#immediate-windows).
