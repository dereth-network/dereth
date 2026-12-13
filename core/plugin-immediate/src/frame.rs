//! A frame: a plugin's whole set of windows of its own drawing, read from the frame's value and its
//! one block of bytes, and checked against the limits before anything is kept.
//!
//! The value names each window and its lists; each list's vertices and indices are byte ranges of
//! the block (`{ "at": offset, "len": length }`), so a frame crosses as one value and one piece of
//! bytes however many lists it has.
//!
//! ```text
//! { "windows": [ { "id": 1, "rect": [x, y, w, h],
//!     "captures": { "pointer": true, "keyboard": false, "text": false },
//!     "cursor": "arrow", "text_rect": [x, y, w, h],
//!     "lists": [ { "vertices": { "at": 0, "len": 400 }, "indices": { "at": 400, "len": 120 },
//!                  "commands": [ { "clip": [x0, y0, x1, y1], "texture": 3,
//!                                  "first": 0, "count": 30, "base": 0 } ] } ] } ] }
//! ```
//!
//! A vertex is 20 bytes, little-endian: `x`, `y`, `u`, `v` as 32-bit floats, then `r`, `g`, `b`,
//! `a`, a byte each (straight alpha). An index is a 32-bit unsigned integer. A command draws
//! `count` indices from its list's `first`, each added to `base`, as triangles.

use dereth_plugin_api::Value;

use crate::textures::{Texture, Textures};

/// The most windows a frame may have.
pub const MAX_WINDOWS: usize = 64;
/// The most vertices a frame may have, all its lists together.
pub const MAX_VERTICES: usize = 262_144;
/// The most indices a frame may have, all its lists together.
pub const MAX_INDICES: usize = 1_000_000;
/// The most commands a frame may have, all its lists together.
pub const MAX_COMMANDS: usize = 16_384;
/// A vertex's size in the frame's bytes.
pub const VERTEX_BYTES: usize = 20;
/// The least alpha, from 0 to 1, at which a window counts as drawn at a point: the visible
/// minimum. Fainter than this, the window is passed through there.
pub const VISIBLE_ALPHA: f64 = 0.125;

/// A rectangle in the plugin's logical pixels: its left, top, width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Whether the point is inside it (its left and top edges in, its right and bottom out).
    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// What a window takes from the player while it may: the pointer over it, the keys while it has
/// the focus, and typed text while it has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Captures {
    pub pointer: bool,
    pub keyboard: bool,
    pub text: bool,
}

/// The pointer's shape over a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cursor {
    #[default]
    Arrow,
    Text,
    Hand,
    Move,
    ResizeNs,
    ResizeEw,
    ResizeNesw,
    ResizeNwse,
    None,
}

impl Cursor {
    /// Every shape, with the name a frame spells it with.
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Arrow, "arrow"),
        (Self::Text, "text"),
        (Self::Hand, "hand"),
        (Self::Move, "move"),
        (Self::ResizeNs, "resize-ns"),
        (Self::ResizeEw, "resize-ew"),
        (Self::ResizeNesw, "resize-nesw"),
        (Self::ResizeNwse, "resize-nwse"),
        (Self::None, "none"),
    ];

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == s).map(|(c, _)| *c)
    }

    /// The name a frame spells it with.
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(c, _)| *c == self)
            .map_or("arrow", |(_, n)| n)
    }
}

/// One vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    /// Red, green, blue and alpha, straight.
    pub rgba: [u8; 4],
}

/// Triangles over one texture, inside one clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Command {
    /// Left, top, right and bottom, in logical pixels.
    pub clip: [f32; 4],
    pub texture: u32,
    pub first: u32,
    pub count: u32,
    pub base: u32,
}

/// One list: its vertices, its indices into them, and the commands that draw them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DrawList {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub commands: Vec<Command>,
}

/// One window of the plugin's own drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub id: u32,
    /// Where it takes the pointer, and the bounds its drawing is cut to.
    pub rect: Rect,
    pub captures: Captures,
    pub cursor: Cursor,
    /// Where an input method's candidate box goes, while the window takes text.
    pub text_rect: Option<Rect>,
    pub lists: Vec<DrawList>,
}

/// A texture's alpha at `(u, v)`, from 0 to 1, sampled as the windows are drawn: linearly, clamped
/// at its edges.
fn alpha_at(t: &Texture, u: f64, v: f64) -> f64 {
    let (w, h) = (i64::from(t.width), i64::from(t.height));
    #[allow(clippy::cast_precision_loss)] // a side is at most 4,096
    let (tx, ty) = (u * w as f64 - 0.5, v * h as f64 - 0.5);
    let (x0, y0) = (tx.floor(), ty.floor());
    let (fx, fy) = (tx - x0, ty - y0);
    #[allow(clippy::cast_possible_truncation)] // clamped to the texture below
    let (x0, y0) = (x0 as i64, y0 as i64);
    let texel = |x: i64, y: i64| {
        let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        // LINT-OK: within the texture by the clamps above.
        let at = (y as usize * t.width as usize + x as usize) * 4 + 3;
        f64::from(t.rgba.get(at).copied().unwrap_or(0)) / 255.0
    };
    let top = texel(x0, y0) * (1.0 - fx) + texel(x0 + 1, y0) * fx;
    let bottom = texel(x0, y0 + 1) * (1.0 - fx) + texel(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// The weights of `a`, `b` and `c` at `p`, when `p` is inside their triangle or on its edge.
fn weights(p: (f64, f64), [a, b, c]: [&Vertex; 3]) -> Option<[f64; 3]> {
    let at = |v: &Vertex| (f64::from(v.x), f64::from(v.y));
    let (a, b, c) = (at(a), at(b), at(c));
    let cross = |o: (f64, f64), s: (f64, f64), e: (f64, f64)| {
        (s.0 - o.0) * (e.1 - o.1) - (e.0 - o.0) * (s.1 - o.1)
    };
    let whole = cross(a, b, c);
    if whole == 0.0 || !whole.is_finite() {
        return None;
    }
    let w = [cross(p, b, c), cross(p, c, a), cross(p, a, b)].map(|x| x / whole);
    w.iter().all(|x| *x >= 0.0).then_some(w)
}

impl Window {
    /// Whether the window is drawn at `(x, y)`: inside one of its commands' triangles, within that
    /// command's clip cut to the window's rectangle, over one of `textures`, where what is drawn
    /// can be seen (the texture's alpha there, sampled as it is drawn, times the vertex color's
    /// alpha, at least [`VISIBLE_ALPHA`]). Only there does the window take the pointer.
    #[must_use]
    pub fn drawn_at(&self, x: f32, y: f32, textures: &Textures) -> bool {
        let r = self.rect;
        let inside = |clip: [f32; 4]| {
            x >= clip[0].max(r.x)
                && y >= clip[1].max(r.y)
                && x < clip[2].min(r.x + r.w)
                && y < clip[3].min(r.y + r.h)
        };
        let p = (f64::from(x), f64::from(y));
        self.lists.iter().any(|list| {
            let corner = |i: u32, base: u32| {
                let i = usize::try_from(i.checked_add(base)?).ok()?;
                list.vertices.get(i)
            };
            list.commands.iter().any(|cmd| {
                let Some(texture) = textures.get(cmd.texture).filter(|_| inside(cmd.clip)) else {
                    return false;
                };
                let first = cmd.first as usize;
                let Some(indices) = list.indices.get(first..first + cmd.count as usize) else {
                    return false;
                };
                indices.as_chunks::<3>().0.iter().any(|&[i, j, k]| {
                    let corners = (
                        corner(i, cmd.base),
                        corner(j, cmd.base),
                        corner(k, cmd.base),
                    );
                    let (Some(a), Some(b), Some(c)) = corners else {
                        return false;
                    };
                    let Some([wa, wb, wc]) = weights(p, [a, b, c]) else {
                        return false;
                    };
                    let mix = |f: fn(&Vertex) -> f64| wa * f(a) + wb * f(b) + wc * f(c);
                    let alpha = mix(|v| f64::from(v.rgba[3]) / 255.0);
                    let (u, v) = (mix(|v| f64::from(v.u)), mix(|v| f64::from(v.v)));
                    alpha >= VISIBLE_ALPHA && alpha * alpha_at(texture, u, v) >= VISIBLE_ALPHA
                })
            })
        })
    }
}

/// A plugin's whole set of windows, in the order it drew them (the last on top).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    pub windows: Vec<Window>,
}

fn refuse(why: impl Into<String>) -> String {
    why.into()
}

fn int(v: &Value, what: &str) -> Result<u64, String> {
    v.as_i64()
        .and_then(|i| u64::try_from(i).ok())
        .ok_or_else(|| refuse(format!("{what} is not a whole number of 0 or more")))
}

fn u32_of(v: &Value, what: &str) -> Result<u32, String> {
    u32::try_from(int(v, what)?).map_err(|_| refuse(format!("{what} is too large")))
}

fn num(v: &Value, what: &str) -> Result<f32, String> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    // LINT-OK: pixel coordinates; a float's precision is the frame's own.
    let n = v.as_f64().map(|n| n as f32);
    n.filter(|n| n.is_finite())
        .ok_or_else(|| refuse(format!("{what} is not a number")))
}

fn four(v: &Value, what: &str) -> Result<[f32; 4], String> {
    match v {
        Value::List(l) if l.len() == 4 => Ok([
            num(&l[0], what)?,
            num(&l[1], what)?,
            num(&l[2], what)?,
            num(&l[3], what)?,
        ]),
        _ => Err(refuse(format!("{what} is not four numbers"))),
    }
}

fn rect(v: &Value, what: &str) -> Result<Rect, String> {
    let [x, y, w, h] = four(v, what)?;
    if w < 0.0 || h < 0.0 {
        return Err(refuse(format!("{what} has a negative size")));
    }
    Ok(Rect { x, y, w, h })
}

fn flag(v: &Value, key: &str) -> Result<bool, String> {
    match v.get(key) {
        Value::Nil => Ok(false),
        Value::Bool(b) => Ok(*b),
        _ => Err(refuse(format!("captures.{key} is not true or false"))),
    }
}

/// The bytes a `{ at, len }` range of `data` names.
fn range<'a>(v: &Value, data: &'a [u8], what: &str) -> Result<&'a [u8], String> {
    let at = usize::try_from(int(v.get("at"), &format!("{what}.at"))?).unwrap_or(usize::MAX);
    let len = usize::try_from(int(v.get("len"), &format!("{what}.len"))?).unwrap_or(usize::MAX);
    data.get(at..at.saturating_add(len))
        .filter(|_| at.checked_add(len).is_some())
        .ok_or_else(|| refuse(format!("{what} reaches past the frame's bytes")))
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Frame {
    /// The frame `value` names over `data`, or why it is refused. Nothing of a refused frame is
    /// kept: the plugin's last frame stays.
    ///
    /// # Errors
    /// A value that is not a frame, a range past the bytes, a command past its list, a frame past
    /// a limit ([`MAX_WINDOWS`], [`MAX_VERTICES`], [`MAX_INDICES`], [`MAX_COMMANDS`]), or two
    /// windows with one id.
    pub fn read(value: &Value, data: &[u8]) -> Result<Self, String> {
        let Value::List(windows) = value.get("windows") else {
            return Err(refuse("a frame has a list of windows"));
        };
        if windows.len() > MAX_WINDOWS {
            return Err(refuse(format!("a frame has at most {MAX_WINDOWS} windows")));
        }
        let (mut vertices, mut indices, mut commands) = (0usize, 0usize, 0usize);
        let mut out = Vec::with_capacity(windows.len());
        for (wi, w) in windows.iter().enumerate() {
            let what = format!("window {wi}");
            let id = u32_of(w.get("id"), &format!("{what}'s id"))?;
            if out.iter().any(|o: &Window| o.id == id) {
                return Err(refuse(format!("two windows are numbered {id}")));
            }
            let caps = w.get("captures");
            let captures = Captures {
                pointer: flag(caps, "pointer")?,
                keyboard: flag(caps, "keyboard")?,
                text: flag(caps, "text")?,
            };
            let cursor = match w.get("cursor") {
                Value::Nil => Cursor::Arrow,
                Value::Str(s) => Cursor::parse(s)
                    .ok_or_else(|| refuse(format!("{what} has no cursor called {s:?}")))?,
                _ => return Err(refuse(format!("{what}'s cursor is not a name"))),
            };
            let text_rect = match w.get("text_rect") {
                Value::Nil => None,
                r => Some(rect(r, &format!("{what}'s text_rect"))?),
            };
            let lists_value = match w.get("lists") {
                Value::Nil => &[][..],
                Value::List(l) => l.as_slice(),
                _ => return Err(refuse(format!("{what}'s lists are not a list"))),
            };
            let mut lists = Vec::with_capacity(lists_value.len());
            for (li, l) in lists_value.iter().enumerate() {
                let what = format!("{what}'s list {li}");
                let vb = range(l.get("vertices"), data, &format!("{what}'s vertices"))?;
                let ib = range(l.get("indices"), data, &format!("{what}'s indices"))?;
                if vb.len() % VERTEX_BYTES != 0 {
                    return Err(refuse(format!("{what}'s vertices are not whole vertices")));
                }
                if ib.len() % 4 != 0 {
                    return Err(refuse(format!("{what}'s indices are not whole indices")));
                }
                vertices += vb.len() / VERTEX_BYTES;
                indices += ib.len() / 4;
                if vertices > MAX_VERTICES {
                    return Err(refuse(format!(
                        "a frame has at most {MAX_VERTICES} vertices"
                    )));
                }
                if indices > MAX_INDICES {
                    return Err(refuse(format!("a frame has at most {MAX_INDICES} indices")));
                }
                let verts: Vec<Vertex> = vb
                    .as_chunks::<VERTEX_BYTES>()
                    .0
                    .iter()
                    .map(|b| Vertex {
                        x: f32_at(b, 0),
                        y: f32_at(b, 4),
                        u: f32_at(b, 8),
                        v: f32_at(b, 12),
                        rgba: [b[16], b[17], b[18], b[19]],
                    })
                    .collect();
                if verts.iter().any(|v| {
                    !(v.x.is_finite() && v.y.is_finite() && v.u.is_finite() && v.v.is_finite())
                }) {
                    return Err(refuse(format!("{what} has a vertex that is not a number")));
                }
                let idx: Vec<u32> = ib
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| u32::from_le_bytes(*b))
                    .collect();
                let cmds_value = match l.get("commands") {
                    Value::List(c) => c.as_slice(),
                    _ => return Err(refuse(format!("{what}'s commands are not a list"))),
                };
                commands += cmds_value.len();
                if commands > MAX_COMMANDS {
                    return Err(refuse(format!(
                        "a frame has at most {MAX_COMMANDS} commands"
                    )));
                }
                let mut cmds = Vec::with_capacity(cmds_value.len());
                for (ci, c) in cmds_value.iter().enumerate() {
                    let what = format!("{what}'s command {ci}");
                    let cmd = Command {
                        clip: four(c.get("clip"), &format!("{what}'s clip"))?,
                        texture: u32_of(c.get("texture"), &format!("{what}'s texture"))?,
                        first: u32_of(c.get("first"), &format!("{what}'s first"))?,
                        count: u32_of(c.get("count"), &format!("{what}'s count"))?,
                        base: match c.get("base") {
                            Value::Nil => 0,
                            b => u32_of(b, &format!("{what}'s base"))?,
                        },
                    };
                    if !cmd.count.is_multiple_of(3) {
                        return Err(refuse(format!("{what} draws no whole triangles")));
                    }
                    let first = cmd.first as usize;
                    let end = first.saturating_add(cmd.count as usize);
                    let Some(used) = idx.get(first..end) else {
                        return Err(refuse(format!("{what} reaches past its list's indices")));
                    };
                    if used
                        .iter()
                        .any(|&i| (u64::from(i) + u64::from(cmd.base)) >= verts.len() as u64)
                    {
                        return Err(refuse(format!("{what} names a vertex its list lacks")));
                    }
                    cmds.push(cmd);
                }
                lists.push(DrawList {
                    vertices: verts,
                    indices: idx,
                    commands: cmds,
                });
            }
            out.push(Window {
                id,
                rect: rect(w.get("rect"), &format!("{what}'s rect"))?,
                captures,
                cursor,
                text_rect,
                lists,
            });
        }
        Ok(Self { windows: out })
    }

    /// The frame as text, as a host with no screen keeps it: each window's number, rectangle,
    /// captures and cursor (and where an input method's box goes), and each list's sizes and
    /// commands, a line each, indented under it.
    #[must_use]
    pub fn dump(&self) -> String {
        use std::fmt::Write;
        let n = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
        let mut out = String::new();
        for w in &self.windows {
            let r = w.rect;
            let caps: Vec<&str> = [
                (w.captures.pointer, "pointer"),
                (w.captures.keyboard, "keyboard"),
                (w.captures.text, "text"),
            ]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
            let _ = write!(
                out,
                "window {} rect={},{},{},{} captures={} cursor={}",
                w.id,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h),
                if caps.is_empty() {
                    "none".to_owned()
                } else {
                    caps.join(",")
                },
                w.cursor.name()
            );
            if let Some(t) = w.text_rect {
                let _ = write!(
                    out,
                    " text_rect={},{},{},{}",
                    n(t.x),
                    n(t.y),
                    n(t.w),
                    n(t.h)
                );
            }
            out.push('\n');
            for l in &w.lists {
                let _ = writeln!(
                    out,
                    "  list vertices={} indices={}",
                    l.vertices.len(),
                    l.indices.len()
                );
                for c in &l.commands {
                    let [a, b, cc, d] = c.clip;
                    let _ = writeln!(
                        out,
                        "    command clip={},{},{},{} texture={} first={} count={} base={}",
                        n(a),
                        n(b),
                        n(cc),
                        n(d),
                        c.texture,
                        c.first,
                        c.count,
                        c.base
                    );
                }
            }
        }
        out
    }

    /// The window on top at the point, if any: the last drawn whose rectangle holds it.
    #[must_use]
    pub fn window_at(&self, x: f32, y: f32) -> Option<&Window> {
        self.windows.iter().rev().find(|w| w.rect.contains(x, y))
    }
}
