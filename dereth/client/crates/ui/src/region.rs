//! The UI region — the rectangle, the child list, the blit mode and the draw order.
//!
//! This module models region fields, coordinate helpers, the nine-step draw, and
//! the inclusive box convention.
//!
//! Two things here are load-bearing and easy to get wrong:
//!
//! * **Boxes are inclusive.** Width is `x1 - x0 + 1`. Centring uses the integer
//!   halving `(x1 - x0 + 1) / 2`. An off-by-one moves every widget in the interface by a pixel.
//! * **`children` is insertion-ordered**: head = bottom-most = drawn first, tail = top-most for
//!   both drawing and hit testing. `bring_to_front` is a *list move*, not a z-level change. And
//!   **`z_level` sorts descending**: a higher z-level is
//!   further *back*. See [`Region::add_child`].

use dereth_primitives::DataId;

use crate::props::UiObjectMode;
use crate::ElemHandle;

/// The inclusive rectangle. It is valid when `x1 >= x0 && y1 >= y0`.
///
/// It lives here rather than in `dereth_primitives` because this is where the inclusive
/// convention is documented and used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Box2D {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Box2D {
    #[must_use]
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// From a position and a size, as is called from the element
    /// constructor with the desc's x, y, width and height.
    #[must_use]
    pub const fn from_xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x0: x,
            y0: y,
            x1: x + w - 1,
            y1: y + h - 1,
        }
    }

    /// The empty box returns when a region is fully clipped away.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: -1,
            y1: -1,
        }
    }

    /// Whether the box is valid.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.x1 >= self.x0 && self.y1 >= self.y0
    }

    /// The region's width — inclusive.
    #[must_use]
    pub const fn width(&self) -> i32 {
        self.x1 - self.x0 + 1
    }

    /// The region's height — inclusive.
    #[must_use]
    pub const fn height(&self) -> i32 {
        self.y1 - self.y0 + 1
    }

    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }

    /// Intersection; an empty result uses the empty-box value, not a negative-width box, because that is
    /// what the client's clip-box query produces and what callers test with `is_valid`.
    #[must_use]
    pub fn intersect(&self, o: &Self) -> Self {
        let r = Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        if r.is_valid() {
            r
        } else {
            Self::empty()
        }
    }

    /// Translate by a parent origin, i.e. child-relative -> parent-relative.
    #[must_use]
    pub const fn offset(&self, dx: i32, dy: i32) -> Self {
        Self {
            x0: self.x0 + dx,
            y0: self.y0 + dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }
}

/// The region's blitting mode.
///
/// Kept even though the dirty-rectangle machinery around it is dropped: draw-after-children,
/// `BlitMode` and the alpha blend modifier are all *visible*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlitMode {
    #[default]
    Normal,
    Alpha3,
    Alpha4,
    Colorize,
    Multiply,
    Screen,
    Grayscale,
    Nop,
}

impl BlitMode {
    #[must_use]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Alpha3,
            2 => Self::Alpha4,
            3 => Self::Colorize,
            4 => Self::Multiply,
            5 => Self::Screen,
            6 => Self::Grayscale,
            7 => Self::Nop,
            _ => Self::Normal,
        }
    }
}

/// A **runtime-generated** UI surface: a dat image with one pixel operation applied to it before it
/// is shown.
///
/// One half of the "generated surface" support — `UiFill` is the other. Two of the
/// client's UI surfaces are not a picture out of the dat and are not a flat fill either: they are a
/// *derivation* of a picture, made in a local render surface at run time.
///
/// For each appearance-page color spot, the client creates a local surface in the UI format,
/// copies the template onto it, replaces black with the spot color, and installs the generated
/// image on the region. The gradient disk instead copies the shade ring with the spot color as a
/// multiply tint.
///
/// The client makes a page of pixels; this rebuild has no CPU page and uploads a texture, so the
/// operation rides on the image reference and the host derives the texture once per distinct
/// `(DataId, SurfaceOp)` pair. That is the same caching the combined-texture builder
/// does for a `(palette, image)` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SurfaceOp {
    /// Behavior: every texel whose **whole 32-bit ARGB value**
    /// equals `from` becomes `to`. An exact match, not a tolerance and not a hue shift: the loop is
    /// `if (*p == from) *p = to;` over the locked surface.
    ReplaceColor { from: u32, to: u32 },
    /// Multiply every channel of every texel
    /// multiplied by `colour`'s, which is what turns the grey shade ring into a coloured one.
    Multiply(u32),
    /// The target indicator's image copy, selector 4:
    /// Normal copy, then an unmasked colorize blit at full strength. Retains the source
    /// alpha/value and replaces hue/saturation using retail's integer colour conversion.
    Colorize(u32),
    /// **Several** dat surfaces blitted into one local surface, which is what an inventory slot's
    /// picture actually is. See [`IconRecipe`].
    Icon(IconRecipe),
    /// One part of the picture stretched over another, the rest as it is: a map's picture of the
    /// whole world showing only the part a world's land takes. See [`Zoom`].
    Zoom(Zoom),
    /// The picture in other colors, light for light. See [`Shades`].
    Shades(Shades),
}

/// A picture's colors changed by how bright each texel is: [`SurfaceOp::Shades`].
///
/// Only a texel at least as blue as it is red is changed, so what a picture has of its own color
/// (a gem, a red mark) stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shades {
    /// The red, green and blue at nine brightnesses from black to white, evenly spaced; between
    /// two of them, the color between.
    pub table: &'static [[u8; 3]; 9],
    /// The picture inside its frame, where that is not in [`Self::table`]'s colors.
    pub middle: Option<Middle>,
    /// How wide the frame is, in texels of a picture thirty-two across, where the picture inside
    /// is drawn up to it: over the dark line between the two, one such texel wide.
    pub filled: Option<u8>,
}

/// The part of a picture inside its frame: [`Shades::middle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Middle {
    /// How wide the frame is, in texels of a picture thirty-two across.
    pub frame: u8,
    /// The middle's own colors, or none to leave it as it is.
    pub table: Option<&'static [[u8; 3]; 9]>,
}

impl Shades {
    /// `texel` in the table's color for its brightness, as opaque as it was.
    #[must_use]
    pub fn texel(self, texel: u32) -> u32 {
        let [b, g, r, a] = texel.to_le_bytes();
        if b < r {
            return texel;
        }
        // Nine colors 255 / 8 apart, in eighths of a step to stay in whole numbers.
        let at = usize::from(b.max(g)) * 8;
        let (i, part) = (at / 255, at % 255);
        let (lo, hi) = (self.table[i], self.table[(i + 1).min(8)]);
        let mix = |c: usize| {
            let v = (usize::from(lo[c]) * (255 - part) + usize::from(hi[c]) * part + 127) / 255;
            u8::try_from(v).unwrap_or(u8::MAX)
        };
        u32::from_le_bytes([mix(2), mix(1), mix(0), a])
    }

    /// `bgra`, a picture `width` texels across at four bytes a texel, changed in place.
    pub fn apply(self, width: usize, bgra: &mut [u8]) {
        let texels = bgra.as_chunks_mut::<4>().0;
        let height = texels.len() / width.max(1);
        let edge = self.middle.map(|m| usize::from(m.frame) * width / 32);
        let middle = self.middle.and_then(|m| m.table).map(|table| Self {
            table,
            middle: None,
            filled: None,
        });
        if let Some(frame) = self.filled {
            // The line's texels each take the color of the nearest one past it.
            let (line, inner) = (
                usize::from(frame) * width / 32,
                (usize::from(frame) + 1) * width / 32,
            );
            if width > 2 * inner && height > 2 * inner {
                for y in line..height - line {
                    for x in line..width - line {
                        let from = y.clamp(inner, height - 1 - inner) * width
                            + x.clamp(inner, width - 1 - inner);
                        // The texels read are never on the line, so none was changed before.
                        texels[y * width + x] = texels[from];
                    }
                }
            }
        }
        for (i, t) in texels.iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            let inside = edge.is_some_and(|e| x >= e && y >= e && x + e < width && y + e < height);
            if let Some(shades) = if inside { middle } else { Some(self) } {
                *t = shades.texel(u32::from_le_bytes(*t)).to_le_bytes();
            }
        }
    }
}

/// A part of a picture stretched over another part of it: [`SurfaceOp::Zoom`].
///
/// Both parts are measured on a picture of [`Self::size`], and the result is made at that size. A
/// picture drawn larger than that (the same picture with more texels) is read as that size
/// scaled: the stretched part takes its colors from the larger picture's own texels, and the
/// rest each the mean of the texels under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Zoom {
    /// The part shown, in [`Zoom::UNIT`]ths of a texel: left, top, right and bottom.
    pub from: [i32; 4],
    /// The texels it is drawn over: left, top, and right and bottom past the last.
    pub into: [i32; 4],
    /// The picture's size the two are measured on, across and down: the element's.
    pub size: [i32; 2],
}

impl Zoom {
    /// How finely [`Self::from`] is measured: this many to a texel.
    pub const UNIT: i32 = 256;

    /// The whole of a picture of `size`, shown as it is.
    #[must_use]
    pub const fn whole(size: [i32; 2]) -> Self {
        Self {
            from: [0, 0, size[0] * Self::UNIT, size[1] * Self::UNIT],
            into: [0, 0, size[0], size[1]],
            size,
        }
    }

    /// `bgra`, a `width` by `height` picture at four bytes a texel, made [`Self::size`] with
    /// [`Self::from`] stretched over [`Self::into`]: each texel there takes the color under its
    /// middle, blended from the four texels about that point; the rest are as they were, or, of a
    /// larger picture, the mean of the texels under each. The size made, and its texels.
    #[must_use]
    pub fn apply(self, width: u32, height: u32, bgra: &[u8]) -> (u32, u32, Vec<u8>) {
        let (w, h) = (width as usize, height as usize);
        if w == 0 || h == 0 || bgra.len() < w * h * 4 {
            return (width, height, bgra.to_vec());
        }
        let size = |v: i32, own: usize| usize::try_from(v).ok().filter(|&v| v > 0).unwrap_or(own);
        let (ow, oh) = (size(self.size[0], w), size(self.size[1], h));
        // LINT-OK: a picture's size.
        #[allow(clippy::cast_precision_loss)]
        let (sx, sy) = (w as f64 / ow as f64, h as f64 / oh as f64);
        let texel = |x: usize, y: usize, c: usize| f64::from(bgra[(y * w + x) * 4 + c]);
        let mut out = if (ow, oh) == (w, h) {
            bgra.to_vec()
        } else {
            let mut out = vec![0u8; ow * oh * 4];
            // The texels whose middles fall under a texel made, at least the nearest one.
            let span = |o: usize, k: f64, n: usize| {
                // LINT-OK: inside the picture, as held below.
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )]
                let (lo, hi) = (
                    ((o as f64 * k - 0.5).ceil().max(0.0) as usize).min(n - 1),
                    (((o + 1) as f64 * k - 0.5).ceil().max(0.0) as usize).min(n),
                );
                (lo, hi.max(lo + 1))
            };
            for y in 0..oh {
                let (y0, y1) = span(y, sy, h);
                for x in 0..ow {
                    let (x0, x1) = span(x, sx, w);
                    // LINT-OK: a count of texels.
                    #[allow(clippy::cast_precision_loss)]
                    let n = ((y1 - y0) * (x1 - x0)) as f64;
                    for c in 0..4 {
                        let sum: f64 = (y0..y1)
                            .flat_map(|yy| (x0..x1).map(move |xx| (xx, yy)))
                            .map(|(xx, yy)| texel(xx, yy, c))
                            .sum();
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        // LINT-OK: a mean of bytes.
                        let mean = (sum / n).round().clamp(0.0, 255.0) as u8;
                        out[(y * ow + x) * 4 + c] = mean;
                    }
                }
            }
            out
        };
        let unit = f64::from(Self::UNIT);
        let [fx0, fy0, fx1, fy1] = self.from.map(|v| f64::from(v) / unit);
        let [ix0, iy0, ix1, iy1] = self.into;
        let (iw, ih) = (f64::from(ix1 - ix0), f64::from(iy1 - iy0));
        let made = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        if iw <= 0.0 || ih <= 0.0 {
            return (made(ow), made(oh), out);
        }
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a picture's size.
        let (last_x, last_y) = ((w - 1) as f64, (h - 1) as f64);
        for y in iy0.max(0)..iy1.min(i32::try_from(oh).unwrap_or(i32::MAX)) {
            let v = fy0 + (f64::from(y - iy0) + 0.5) * (fy1 - fy0) / ih;
            let v = (v * sy - 0.5).clamp(0.0, last_y);
            for x in ix0.max(0)..ix1.min(i32::try_from(ow).unwrap_or(i32::MAX)) {
                let u = fx0 + (f64::from(x - ix0) + 0.5) * (fx1 - fx0) / iw;
                let u = (u * sx - 0.5).clamp(0.0, last_x);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // LINT-OK: clamped inside the picture above.
                let (x0, y0) = (u.floor() as usize, v.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                #[allow(clippy::cast_precision_loss)] // LINT-OK: as above.
                let (fx, fy) = (u - x0 as f64, v - y0 as f64);
                #[allow(clippy::cast_sign_loss)] // LINT-OK: inside the picture made.
                let at = (y as usize * ow + x as usize) * 4;
                for c in 0..4 {
                    let top = texel(x0, y0, c) * (1.0 - fx) + texel(x1, y0, c) * fx;
                    let bottom = texel(x0, y1, c) * (1.0 - fx) + texel(x1, y1, c) * fx;
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    // LINT-OK: a blend of bytes.
                    let blended = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
                    out[at + c] = blended;
                }
            }
        }
        (made(ow), made(oh), out)
    }
}

/// The surface the weenie's icon accessor answers, described rather than drawn.
///
/// The icon accessor does not return a dat image directly. It builds a **32 × 32** local surface
/// in the UI's `PFID_A8R8G8B8` format, so the
/// working format is `PFID_A8R8G8B8`) that the icon renderer composites out of
/// **six** blits into **two** surfaces. A spell slot's picture is the same idea through a different
/// function, the magic system's spell-icon compositor.
///
/// For an object, the client first builds a drag surface from the icon, alpha overlay, and effect
/// color replacement. It then builds the final surface from the item-type background, underlay,
/// and the completed drag surface. For a spell, it draws the power-level background, alpha icon,
/// reversed or normal tint, and an optional fellowship or self overlay in that order.
///
/// # Why this is a recipe and not a flat layer list
///
/// The drag icon is a **separate surface** and the three blits that build it happen *before* it is
/// alpha-blended onto the icon surface as one image. Flattening the six into one ordered list would put
/// the icon's normal blit straight onto the background tile and erase it — the tile is the opaque
/// base, and it is only visible at all because the icon reaches it through the drag surface's own
/// alpha. Two stages is not an implementation detail; it is the picture.
///
/// # Why this rides on [`SurfaceOp`]
///
/// A region carries **one** `GraphicRef`, and the client's own answer to that is not a second
/// region — it is a second *surface*. The seam for a runtime-generated UI
/// surface (`GraphicRef::op` → `UiDrawCmd::image_op` → a host texture cache keyed on
/// `(DataId, Option<SurfaceOp>)`), so this is the same seam with more inputs rather than a parallel
/// one. The host composites once per distinct recipe, exactly as the client's icon data is built once per
/// object and rebuilt by the icon-data-changed hook only when one of the five fields
/// the icon update compares has moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IconRecipe {
    /// The object icon, as the icon renderer builds it.
    Object {
        /// The `0x10000004` icon-background row selected by the lowest set item-type bit plus one —
        /// the opaque base.
        background: Option<DataId>,
        /// The `0x10000005` effect-icon row selected by the lowest set effect bit plus one, with
        /// the client's row `0x21` fallback already applied.
        /// Replaces the drag icon's opaque-white pixels; x86.
        effects: Option<DataId>,
        /// The object's public icon id.
        icon: Option<DataId>,
        /// The object's public icon-overlay id.
        overlay: Option<DataId>,
        /// The object's public icon-underlay id.
        /// Blitted over the type tile, below the drag icon; x86.
        underlay: Option<DataId>,
    },
    /// The spell icon, as the magic system's compositor builds it.
    Spell {
        /// The `0x10000006` spell-background row selected by the spell's power level.
        background: Option<DataId>,
        /// The spell's icon id.
        icon: Option<DataId>,
        /// Row 1 or 2 of spell-overlay table `0x10000007`, selected by bit `0x10` — the
        /// **reversed / non-reversed** wash, applied through `ReplaceColor` and not blitted.
        tint: Option<DataId>,
        /// `0x10000007` row **4** for `FellowshipSpell (0x2000)`, row **3** for
        /// `SelfTargeted (0x8)`, and nothing otherwise.
        overlay: Option<DataId>,
    },
}

impl IconRecipe {
    /// The id this composite **is about**, which is what [`GraphicRef::did`] carries.
    ///
    /// **The object's own icon, not the surface the composite happens to start from.** The two are
    /// different — the bottom blit is the item-type tile — and the icon is the right answer for
    /// both of `did`'s jobs: a consumer that does not understand the recipe draws the object's
    /// picture rather than a bare coloured square, and a reader of a draw list (or of a failing
    /// assertion) sees the id that names the thing in the slot. Dozens of assertions across this
    /// workspace already read `did` off the icon element and mean *"this slot draws that object's
    /// icon"*; two of the quickbar's caught this the moment it was the tile instead.
    ///
    /// The **pixels** do not come from here at all: the host builds them from the whole recipe, so
    /// nothing about the composite depends on which layer this names.
    #[must_use]
    pub const fn base(self) -> Option<DataId> {
        match self {
            Self::Object {
                background, icon, ..
            }
            | Self::Spell {
                background, icon, ..
            } => match icon {
                Some(d) => Some(d),
                None => background,
            },
        }
    }

    /// The *first* of the two surfaces the icon renderer builds,
    /// as a recipe of its own.
    ///
    /// The client makes two 32×32 surfaces and keeps both. The drag surface gets the icon (blit
    /// mode 0), then the overlay (mode 2), then the effects replacement of white. The icon surface
    /// gets the item-type tile (mode 0), then the underlay (mode 1), then the finished drag surface
    /// (mode 1). Each becomes a graphic of its own.
    ///
    /// The item list's drag-icon preparation asks for the object's drag icon by name, so what
    /// follows the cursor is the icon, its overlay and the effects replacement, and
    /// **not** the item-type tile or the custom underlay. Dropping those two is therefore not an
    /// approximation of the drag surface: `composite`'s `based == false` arm blits the finished
    /// drag buffer onto an untouched local with a normal blit, which reproduces the drag surface exactly.
    ///
    /// A `Spell` recipe has no second surface in the client — the spell-icon compositor
    /// makes one — and is returned unchanged.
    #[must_use]
    pub const fn drag_surface(self) -> Self {
        match self {
            Self::Object {
                effects,
                icon,
                overlay,
                ..
            } => Self::Object {
                background: None,
                effects,
                icon,
                overlay,
                underlay: None,
            },
            Self::Spell { .. } => self,
        }
    }

    /// How many of the recipe's surfaces are present. **One** is exactly the plain image and the
    /// host may skip the compositor — but it must still key on the recipe, because the icon alone
    /// and the icon under a tile are different pictures. **Zero** is the client's
    /// null image: nothing at all.
    #[must_use]
    pub fn layer_count(self) -> usize {
        let present = |v: Option<DataId>| usize::from(v.is_some());
        match self {
            Self::Object {
                background,
                effects,
                icon,
                overlay,
                underlay,
            } => {
                present(background)
                    + present(effects)
                    + present(icon)
                    + present(overlay)
                    + present(underlay)
            }
            Self::Spell {
                background,
                icon,
                tint,
                overlay,
            } => present(background) + present(icon) + present(tint) + present(overlay),
        }
    }
}

impl SurfaceOp {
    /// The packed ARGB value of RGBA `(0, 0, 0, 1)` — the colour the colour-spot pass replaces.
    ///
    /// The `from` is built on the stack as four floats and converted, so the alpha byte is **0xFF**
    /// and the match is against opaque black rather than against transparent black.
    pub const OPAQUE_BLACK: u32 = 0xFF00_0000;

    /// The packed ARGB value of RGBA `(1, 1, 1, 1)` — the colour **both** icon composites use
    /// as the replacement source. Opaque white, by the same reasoning as
    /// [`Self::OPAQUE_BLACK`]: the four floats are converted, so the alpha byte is `0xFF`.
    pub const OPAQUE_WHITE: u32 = 0xFFFF_FFFF;

    /// The 32 × 32 `Create(0x20, 0x20, ...)` both composites make. Kept here because it is the
    /// client's constant and not the icon art's: a source surface of another size is clipped to it
    /// ( takes the smaller of the two extents on each axis).
    pub const ICON_EXTENT: u32 = 32;

    /// Apply the operation to one 32-bit ARGB texel.
    ///
    /// Little-endian BGRA8 bytes and a `u32` ARGB are the same four bytes in the same order, which
    /// is why the client's `*(ulong*)p == from` and this agree texel for texel.
    #[must_use]
    pub fn apply(self, texel: u32) -> u32 {
        match self {
            Self::ReplaceColor { from, to } => {
                if texel == from {
                    to
                } else {
                    texel
                }
            }
            Self::Multiply(c) => {
                let ch = |sh: u32| ((texel >> sh) & 0xFF) * ((c >> sh) & 0xFF) / 255;
                (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
            }
            Self::Colorize(c) => Self::colorize(texel, c),
            // A composite is a function of **several** surfaces and cannot be a function of one
            // texel. The host recognises this variant before it reaches here; see
            // [`composite`]. Returning the texel unchanged keeps a caller that
            // does not from corrupting the base image, which is what a `todo!()` here would not.
            // A zoom is a function of the whole picture too ([`Zoom::apply`]).
            Self::Icon(_) | Self::Zoom(_) => texel,
            Self::Shades(s) => s.texel(texel),
        }
    }

    /// Full-strength, unmasked ARGB colorize. The blit-and-color entry point performs the
    /// preceding Normal copy.
    /// The 1..256 channel representation, integer hue/saturation, and signed nearest
    /// division (ties toward zero) are observable on grey antialiased bracket texels.
    #[must_use]
    pub fn colorize(texel: u32, color: u32) -> u32 {
        let channel = |c: u32, shift: u32| {
            let v = ((c >> shift) & 255u32) as i32;
            v + i32::from(v != 0)
        };
        let (r, g, b) = (channel(color, 16), channel(color, 8), channel(color, 0));
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let value = channel(texel, 16)
            .max(channel(texel, 8))
            .max(channel(texel, 0));
        let (rr, gg, bb) = if delta == 0 {
            (value, value, value)
        } else {
            let hue = if r == max {
                (g - b) * 4096 / delta + if g < b { 24576 } else { 0 }
            } else if g == max {
                (b - r) * 4096 / delta + 8192
            } else {
                (r - g) * 4096 / delta + 16384
            };
            let saturation = delta * 256 / max;
            let chroma = value * saturation / 256;
            let low = value - chroma;
            let sector = hue / 4096;
            let product = (hue - ((sector + 1) / 2) * 8192) * chroma;
            let mut middle = product / 4096;
            if product % 4096 > 2048 {
                middle += 1;
            }
            if product % 4096 < -2048 {
                middle -= 1;
            }
            match sector {
                0 => (value, low + middle, low),
                1 => (low - middle, value, low),
                2 => (low, value, low + middle),
                3 => (low, low - middle, value),
                4 => (low + middle, low, value),
                _ => (value, low, low - middle),
            }
        };
        let pack = |v: i32| u32::try_from(v - i32::from(v != 0)).unwrap_or(0);
        (texel & 0xFF00_0000) | (pack(rr) << 16) | (pack(gg) << 8) | pack(bb)
    }

    /// The pair a per-texel [`Self::apply`] cannot answer: the recipe, when this operation is one.
    #[must_use]
    pub const fn icon_recipe(self) -> Option<IconRecipe> {
        match self {
            Self::Icon(r) => Some(r),
            _ => None,
        }
    }

    /// Normal-copy behavior for `A8R8G8B8 -> A8R8G8B8` at full opacity.
    ///
    /// A source copy from ARGB to ARGB is a plain 32-bit store — all four channels, alpha
    /// included. That is why the drag surface never needs clearing: the icon's own normal blit
    /// initialises every texel of it.
    #[must_use]
    pub const fn blit_normal(_dst: u32, src: u32) -> u32 {
        src
    }

    /// The three-channel alpha blit.
    ///
    /// ```text
    /// a = src >> 24;                       // the alpha modifier is 1.0 at every call site here
    /// if (a == 0) leave dst alone;
    /// if (a == 255) dst = (dst & 0xFF000000) | (src & 0x00FFFFFF);   // three channels, not four
    /// else per channel c:  d - (((d * (a+1)) >> 8) - ((s * (a+1)) >> 8))   saturated to 0..255,
    ///      and dst's own alpha byte is left where it is.
    /// ```
    ///
    /// The two separate shifts are the client's and are **not** algebraically `d + ((s-d)*k >> 8)`;
    /// they round apart by one on many texels, which is why they are transcribed rather than
    /// simplified. This is the mode that lets the background tile show around an icon's edge.
    #[must_use]
    pub fn blit_3alpha(dst: u32, src: u32) -> u32 {
        let a = src >> 24;
        if a == 0 {
            return dst;
        }
        if a == 255 {
            return (dst & 0xFF00_0000) | (src & 0x00FF_FFFF);
        }
        let k = i64::from(a + 1);
        let ch = |sh: u32| -> u32 {
            let d = i64::from((dst >> sh) & 0xFF);
            let s = i64::from((src >> sh) & 0xFF);
            let v = d - (((d * k) >> 8) - ((s * k) >> 8));
            u32::try_from(v.clamp(0, 255)).unwrap_or(0)
        };
        (dst & 0xFF00_0000) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }

    /// The four-channel alpha blit.
    ///
    /// The same lerp when the destination is opaque, the source outright when the destination is
    /// transparent, and the non-premultiplied *over* when it is neither:
    ///
    /// ```text
    /// a = src >> 24;  if (a == 0) leave dst alone;  if (a == 255) dst = src;
    /// da = dst >> 24; if (da == 0) dst = src;
    /// else if (da == 255) the blit_3alpha lerp, and the alpha byte stays 255;
    /// else { k = a + 1; dk = da + 1;
    ///        outA = dk + k - ((dk * k) >> 8);
    ///        per channel: round(d - ((d - s) * k) / outA), saturated;
    ///        alpha byte = outA - 1; }
    /// ```
    #[must_use]
    pub fn blit_4alpha(dst: u32, src: u32) -> u32 {
        let a = src >> 24;
        if a == 0 {
            return dst;
        }
        if a == 255 {
            return src;
        }
        let da = dst >> 24;
        if da == 0 {
            return src;
        }
        if da == 255 {
            // The alpha lane of the same lerp with d = 255 cannot move below 255 for any s, so the
            // result is opaque and only the three colour channels change.
            return 0xFF00_0000 | (Self::blit_3alpha(dst, src) & 0x00FF_FFFF);
        }
        let k = a + 1;
        let dk = da + 1;
        let out_a = dk + k - ((dk * k) >> 8);
        let ch = |sh: u32| -> u32 {
            let d = f64::from((dst >> sh) & 0xFF);
            let s = f64::from((src >> sh) & 0xFF);
            let v = (d - (d - s) * f64::from(k) / f64::from(out_a)).round();
            u32::try_from(dereth_primitives::num::to_i32_f64(v).clamp(0, 255)).unwrap_or(0)
        };
        ((out_a - 1) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }
}

/// A reference to a dat surface plus, when the caller has one, its decoded alpha coverage.
///
/// `Graphic` itself belongs to the render track. What the hit test needs from it is
/// the graphic's own point test: whether the texel at a point is transparent. That is modelled
/// here as an optional bitmask so the UI can be tested with no renderer at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicRef {
    pub did: DataId,
    /// Which files the picture is read from: the interface's own, or the world's. See
    /// [`ImageSource`].
    pub source: ImageSource,
    pub width: i32,
    pub height: i32,
    /// One entry per texel, row-major, `true` = opaque. `None` = "no mask, every texel hits".
    pub opaque: Option<Vec<bool>>,
    /// The pixel operation this element's picture is a *derivation* under, or `None` for the dat
    /// image itself. See [`SurfaceOp`].
    pub op: Option<SurfaceOp>,
}

/// Which files an element's picture is read from.
///
/// An interface draws two kinds of picture. Its **chrome** -- the art its layouts name: panel
/// frames, buttons, bars, the colours of its windows -- is the interface's own and comes from the
/// interface's files. Its **content** -- the pictures a world names: an item's icon, a spell's, a
/// skill's, a component's -- comes from the world's files. Both kinds share one id space, and beside
/// an older world the two sets of files answer the same id with different pictures, so a picture
/// says which it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ImageSource {
    /// The interface's own files: every picture a layout names, and every one a screen sets
    /// unless it says otherwise.
    #[default]
    Interface,
    /// The world's files: a picture a world's records name.
    World,
    /// No file: a picture the client drew itself and handed the presentation under this id. Until
    /// it has, the element draws nothing.
    Drawn,
}

impl GraphicRef {
    /// [`Self::opaque_surface`] for a picture a world's records name ([`ImageSource::World`]).
    #[must_use]
    pub const fn world_surface(did: DataId, width: i32, height: i32) -> Self {
        let mut g = Self::opaque_surface(did, width, height);
        g.source = ImageSource::World;
        g
    }

    #[must_use]
    pub const fn opaque_surface(did: DataId, width: i32, height: i32) -> Self {
        Self {
            did,
            source: ImageSource::Interface,
            width,
            height,
            opaque: None,
            op: None,
        }
    }

    /// Returns whether the texel at this *region-relative* point is opaque.
    ///
    /// A point outside the surface misses, which matters because a region can be larger than its
    /// background image.
    ///
    /// # The mask's polarity is inverted with respect to the client, and deliberately left so
    ///
    /// The client's graphic point test returns true for a **painted** texel (the colour with the
    /// alpha channel masked off is non-zero), and the region hit test treats true as a *miss*. So
    /// the alpha image is a **cut-out** mask: the point
    /// falls through where the mask is painted. This type models the opposite — `opaque` is a
    /// coverage mask, `true` = hit — and every caller and test in this crate is consistent with
    /// that reading. The difference is **unobservable in this build**, because no alpha surface's
    /// pixels are decoded anywhere: `MediaEffect::SetAlphaImage` records the `DataId` and nothing
    /// fills `opaque`. Whatever first decodes one must flip it, and this note is here so that the
    /// inversion does not have to be rediscovered.
    ///
    /// **The "no mask" case is decided first, and that ordering is load-bearing.** The graphic
    /// point test returns false when its image is null, and its one caller
    /// reads false as "this graphic does not refuse the point." A [`GraphicRef`] with
    /// `opaque: None` **is** that null surface: nothing has been
    /// decoded, so there is nothing to refuse with. Testing the extent first would make every such
    /// reference a 0×0 rectangle that answered "miss" everywhere, and
    /// [`MediaEffect::SetAlphaImage`](crate::MediaEffect::SetAlphaImage) builds exactly that —
    /// `GraphicRef::opaque_surface(did, 0, 0)`, because the alpha surface's pixels belong to the
    /// render track and are not loaded here.
    ///
    /// The consequence would be total and silent: all six buttons of the shipped
    /// character-management layout carry an alpha media step, so all six would be transparent to
    /// the mouse however mouse-visible they were, and `hit_test_screen` would return `None` over
    /// every one of them.
    #[must_use]
    pub fn point_test(&self, x: i32, y: i32) -> bool {
        let Some(mask) = &self.opaque else {
            return true;
        };
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return false;
        }
        let idx = y as usize * self.width as usize + x as usize;
        mask.get(idx).copied().unwrap_or(false)
    }
}

/// The original UI-region layout packs these flags in bits 0 through 7.
///
/// `visible` defaults **true** and everything else false, matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionFlags {
    pub mouse_over_top: bool,
    pub visible: bool,
    pub transparent: bool,
    pub erase_background: bool,
    pub mouse_over: bool,
    pub tooltip: bool,
    pub block_clicks: bool,
    pub draw_after_children: bool,
}

impl Default for RegionFlags {
    fn default() -> Self {
        Self {
            mouse_over_top: false,
            visible: true,
            transparent: false,
            erase_background: false,
            mouse_over: false,
            tooltip: false,
            block_clicks: false,
            draw_after_children: false,
        }
    }
}

/// The UI region.
#[derive(Debug, Clone, Default)]
pub struct Region {
    /// **Inclusive**, parent-relative. `w = x1 - x0 + 1`.
    pub box_: Box2D,
    /// Texture-space offset for a tiled background.
    pub tiling_offset: (i32, i32),
    /// Sort key inside the parent.
    pub z_level: i32,
    /// The region's image.
    pub image: Option<GraphicRef>,
    /// The per-pixel hit mask.
    pub alpha_image: Option<GraphicRef>,
    /// The alpha blend modifier, 0..1.
    pub alpha_blend_mod: f32,
    /// The blit mode.
    pub blit_mode: BlitMode,
    pub flags: RegionFlags,
    /// Insertion-ordered: head = bottom-most, tail = top-most.
    pub children: Vec<ElemHandle>,
    /// The parent region's element.
    pub parent: Option<ElemHandle>,
    /// The original layout's object field selects **which** UI object this region gets and how its
    /// surface is sized.
    ///
    /// It is a mode rather than a bool, because a bool is only the `!= 0` half of attribute
    /// `0xCD`. The default is [`UiObjectMode::ElementSize`] because an **absent** `0xCD` means 3
    /// at all three of retail's readers, not 0 — see [`UiObjectMode`].
    pub object_mode: UiObjectMode,
    /// The surface object's **layer diffuse alpha**, written by material-opacity updates. It is *not*
    /// [`Self::alpha_blend_mod`].
    ///
    /// The client has two alphas and a rebuild that collapses them loses the only one a player
    /// ever sees move:
    ///
    /// * the alpha blend modifier is **per region** and rides on the CPU blit this region makes
    ///   *into* a surface — this region's own picture, and
    ///   nothing else;
    /// * the material's alpha is **per UI object**, and a UI object is shared: only an element
    ///   with the should-own-object flag has one, and every descendant without one composes into the
    ///   nearest owning ancestor's surface, which is exactly what the object's ancestor walk
    ///   finds. So the material alpha
    ///   multiplies *the whole composed window*.
    ///
    /// That difference is why the chat opacity must not be wired onto `alpha_blend_mod`, which
    /// is a faithful place for a picture's own blend and the wrong place for this: the chat window root
    /// `0x10000601` draws **no picture and no fill of its own** — measured, its `UiDrawCmd` has
    /// `image: None`, `fills: []`, `glyphs: 0` — while its background `0x10000010`, its eight
    /// frame pieces `0x1000069B`…`0x100006A2`, the log and the scrollbar are all children, all
    /// owning no object, so they would all draw at alpha 1 and the slider would move a number
    /// that reached zero pixels.
    ///
    /// `1.0` for everything; [`crate::UiSystem::set_material_opacity`] is the only writer and
    /// [`crate::UiSystem::draw`] carries it down the subtree as a product.
    pub material_opacity: f32,
    /// The pixels this element wrote into its own UI surface with flat fills,
    /// which no `Graphic` produced and no `DataID` names.
    ///
    /// The other half of the "generated surface" support. Two callers in the client put pixels
    /// in a UI surface without a picture, and both use the same primitive:
    /// the generated-image path fills the whole clip box with the null colour, and the radar's
    /// eight blip shapes fill 1×1 areas. Every shape is drawn with 1×1 fills into the element's
    /// surface; there is no texture and no anti-aliasing.
    ///
    /// Coordinates are **element-relative**, matching the client's own `sx`/`sy`,
    /// which are measured from the element's screen origin.
    pub surface_fills: Vec<UiFill>,
}

/// One filled `(w, h, colour)` rectangle with no source image.
///
/// The client's UI has exactly one such primitive and it is the whole of the "generated surface"
/// that the draw list has to express. `w`/`h` are **counts**, not an inclusive
/// far edge, because the client's fill takes a width and a height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiFill {
    /// Element-relative, top-left.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Packed ARGB order, alpha in the high byte.
    pub color: u32,
}

impl UiFill {
    /// The null RGBA colour — the colour the region's background erase fills with.
    ///
    /// In retail this colour is all zero and nothing ever writes it, so the erase is a clear to
    /// fully transparent black, not a paint.
    pub const NULL: u32 = 0x0000_0000;

    /// A 1×1 fill, which is what every radar blip pixel is.
    #[must_use]
    pub const fn point(x: i32, y: i32, color: u32) -> Self {
        Self {
            x,
            y,
            w: 1,
            h: 1,
            color,
        }
    }

    /// True when this fill can change no pixel under `SRCALPHA`/`INVSRCALPHA`.
    ///
    /// The null colour is exactly this case, which is why the erase step is free here: the client
    /// clears a CPU page that is then blended over the frame, and this rebuild has no CPU page —
    /// blending a zero-alpha source leaves the destination bit for bit.
    #[must_use]
    pub const fn is_invisible(&self) -> bool {
        self.color >> 24 == 0 || self.w <= 0 || self.h <= 0
    }
}

impl Region {
    #[must_use]
    pub fn new(box_: Box2D) -> Self {
        // Both alphas start opaque: the region starts the alpha blend modifier at 1, and the material
        // layer starts with diffuse color `(1,1,1,1)`.
        Self {
            box_,
            alpha_blend_mod: 1.0,
            material_opacity: 1.0,
            ..Self::default()
        }
    }

    /// The point-is-over-region test — the inclusive box test **plus** the alpha-mask
    /// test. `x`/`y` are in the region's *parent* coordinates, as at the recursion site in
    /// the mouse hit tester.
    ///
    /// Dropping the mask makes every irregular panel frame a
    /// solid rectangle for the mouse.
    #[must_use]
    pub fn point_is_over(&self, x: i32, y: i32) -> bool {
        if !self.box_.contains(x, y) {
            return false;
        }
        match &self.alpha_image {
            None => true,
            Some(g) => g.point_test(x - self.box_.x0, y - self.box_.y0),
        }
    }

    /// Add a child — insert by `z_level`, **descending from head to tail**.
    ///
    /// **A higher `z_level` is further back, not further forward.** That is the opposite of what
    /// the name suggests, and the transcription is
    /// worth spelling out because it is the whole of it: the z comparison returns -1, 0 or 1 as
    /// the first z is less than, equal to or greater than the second. Adding walks the children
    /// from the **tail** backwards and inserts the new child after the first existing child whose
    /// z is `>=` the new one's; if there is none, the new child goes at the head. The draw
    /// iterates from the **head**.
    ///
    /// Insert into `[A]` with `A.z >= B.z` and you get `[A, B]`; with `A.z < B.z` you get `[B, A]`.
    /// So the list runs highest z at the head to lowest z at the tail, the head is drawn first, and
    /// the **lowest** z-level ends up on top. The shipped `patch` layout is the proof: its black
    /// background panel `0x1000041B` carries z-level 10 while the Cancel button and the two
    /// status labels carry 5 and the two meters carry 0. Sorted the other way the background covers
    /// the whole screen and the interface is invisible.
    ///
    /// The sort must be **stable** so that equal z-levels keep insertion order, which is what the
    /// client's "insert after the last existing with an equal z" does.
    ///
    /// # The tie-break is `read_order`, not insertion order
    ///
    /// The original walk dispatches a comparison that elements extend. The element behavior calls
    /// the region comparison first and, **only when that returns
    /// 0**, compares the description's `read_order`: it returns 1 (i.e. "insert the
    /// new child after this one") when the existing child's read order is the *smaller*. So on an
    /// equal z the list runs in **ascending authoring order**, and that is a real ordering, not a
    /// tolerance — the recursive element builder walks
    /// the children in hash order, so insertion order carries no meaning at all and this is the only
    /// thing that decides which sibling paints on top.
    ///
    /// The vitals bars are the proof. Every
    /// `Meter` in `0x21000005` holds three z-0 children: the empty trough
    /// `0x100000E7` (read order 1), the coloured fill `0x00000002` (read order 2) and the label
    /// (read order 3). This crate's child-description table is a `BTreeMap` keyed by element id, so
    /// without the tie-break creation order is `2, 0xE7, 0xEB` — the fill first, the trough painted
    /// straight over it — and **every vial draws empty at every value**. With the tie-break the order is trough, fill,
    /// label, which is what the retail client shows.
    pub fn add_child(&mut self, h: ElemHandle, key_of: impl Fn(ElemHandle) -> (i32, u32)) {
        self.children.retain(|c| *c != h);
        self.children.push(h);
        self.children.sort_by_key(|c| {
            let (z, read_order) = key_of(*c);
            (std::cmp::Reverse(z), read_order)
        });
    }

    pub fn remove_child(&mut self, h: ElemHandle) {
        self.children.retain(|c| *c != h);
    }

    /// Move a child to the list tail, **not** to a new z-level.
    pub fn bring_child_to_front(&mut self, h: ElemHandle) {
        if let Some(i) = self.children.iter().position(|c| *c == h) {
            let c = self.children.remove(i);
            self.children.push(c);
        }
    }
}

/// The region draw routine's nine steps, as an ordered trace.
///
/// The steps are emitted rather than executed so that a test can assert the order without a
/// renderer. The screens and the client bind [`DrawStep::DrawSelf`] to an actual blit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawStep {
    /// step 2 — `EraseSelf`, only when `erase_background`.
    EraseSelf,
    /// steps 3 and 8 — `DrawChildren`; which one runs is `draw_after_children`.
    DrawChildren,
    /// step 4 — `DrawStart`.
    DrawStart,
    /// step 5 — `PreBlit`.
    PreBlit,
    /// step 6 — `DrawSelf`: with the blit mode, the alpha
    /// blend modifier and the tiling offset.
    DrawSelf,
    /// step 7 — `PostBlit`.
    PostBlit,
    /// step 9 — `DrawDone`.
    DrawDone,
}

/// One entry of a draw trace: which element, which step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawEvent {
    pub who: ElemHandle,
    pub step: DrawStep,
}

/// The fixed step sequence for one region, given `draw_after_children` and `erase_background`.
///
/// The per-element draw's step 1 is "intersect the dirty rects with the clip box and bail out if empty"; that
/// is the caller's job (see `crate::UiSystem::draw_trace`), because it decides whether this
/// sequence runs at all.
#[must_use]
pub fn draw_steps(erase_background: bool, draw_after_children: bool) -> Vec<DrawStep> {
    let mut v = Vec::with_capacity(7);
    if erase_background {
        v.push(DrawStep::EraseSelf);
    }
    if draw_after_children {
        v.push(DrawStep::DrawChildren);
    }
    v.push(DrawStep::DrawStart);
    v.push(DrawStep::PreBlit);
    v.push(DrawStep::DrawSelf);
    v.push(DrawStep::PostBlit);
    if !draw_after_children {
        v.push(DrawStep::DrawChildren);
    }
    v.push(DrawStep::DrawDone);
    v
}

/// Compose the drag and base icon surfaces against decoded dat surfaces rather than a locked
/// render surface.
///
/// The client makes a 32 × 32 `A8R8G8B8` local surface, blits into it, and hands the result to its
/// texture cache. This does the same on the CPU and hands the result to the texture
/// uploader, which is where every other runtime-generated UI surface in this build already goes
/// (the shell's `ui_draw::derive`).
///
/// # What is faithful here and what is not
///
/// * The **order** and the **modes** are the client's, step for step, and they are
///   the part that a reader can get wrong in a way that still looks plausible: an overlay under the
///   base icon, or the background tile above it, draws a picture that is merely different rather
///   than obviously broken.
/// * The **blend arithmetic** is the client's three-channel and four-channel alpha blits — see
///   [`SurfaceOp::blit_3alpha`] and [`SurfaceOp::blit_4alpha`].
/// * The **extent** is the client's 32 × 32 surface. A source larger than that is
///   clipped, a smaller one covers its own corner and leaves the rest, which is
///   the colouring blit taking the smaller of the two extents on each axis.
/// * **Not faithful:** a source that does not decode is skipped rather than aborting the whole
///   composite. The client's icon renderer guards every blit with a null asset check and does the same.
///
/// Returns `None` when nothing in the recipe decoded, which the caller counts as a decode failure
/// exactly as it counts a missing plain image.
#[must_use]
pub fn composite(
    recipe: IconRecipe,
    fetch: &dyn Fn(DataId) -> Option<dereth_primitives::TextureData>,
) -> Option<dereth_primitives::TextureData> {
    let n = SurfaceOp::ICON_EXTENT;
    let mut got_any = false;
    // A freshly created local surface is not cleared by the client either; every recipe whose first
    // blit is present overwrites all of it with a plain blit, and one whose first blit is absent
    // is a picture the client would leave uninitialised. Transparent black is the honest stand-in
    // and it is what the alpha-blended layers above expect.
    let mut main = vec![0u32; (n * n) as usize];

    let load = |id: Option<DataId>| -> Option<Vec<u32>> {
        let d = fetch(id?)?;
        if d.format != dereth_primitives::TextureFormat::Bgra8 {
            return None;
        }
        let src = d.levels.first()?;
        let mut out = vec![0u32; (n * n) as usize];
        for y in 0..n.min(d.height) {
            for x in 0..n.min(d.width) {
                let at = ((y * d.width + x) * 4) as usize;
                let px = src.get(at..at + 4)?;
                out[(y * n + x) as usize] = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
            }
        }
        Some(out)
    };

    // `(dst, src, mode, 1.0)` over the whole 32x32.
    fn blit(dst: &mut [u32], src: &[u32], f: fn(u32, u32) -> u32) {
        for (d, s) in dst.iter_mut().zip(src.iter()) {
            *d = f(*d, *s);
        }
    }
    // `(dst, &white, src)` — the *same texel* of the source,
    // not a constant colour, wherever the destination is exactly opaque white.
    fn replace_from(dst: &mut [u32], src: &[u32]) {
        for (d, s) in dst.iter_mut().zip(src.iter()) {
            if *d == SurfaceOp::OPAQUE_WHITE {
                *d = *s;
            }
        }
    }

    match recipe {
        IconRecipe::Object {
            background,
            effects,
            icon,
            overlay,
            underlay,
        } => {
            // The drag-icon pass uses `UIEffectIcons`, not the custom underlay.
            // ---- drag icon: icon, custom overlay, effects by colour replacement --------------
            let mut drag = vec![0u32; (n * n) as usize];
            if let Some(p) = load(icon) {
                got_any = true;
                blit(&mut drag, &p, SurfaceOp::blit_normal);
            }
            if let Some(p) = load(overlay) {
                got_any = true;
                blit(&mut drag, &p, SurfaceOp::blit_4alpha);
            }
            if let Some(p) = load(effects) {
                got_any = true;
                replace_from(&mut drag, &p);
            }
            // The based-icon pass uses the custom underlay, not `UIEffectIcons`.
            // ---- icon: type tile, custom underlay, then the drag surface --------------------
            let mut based = false;
            if let Some(p) = load(background) {
                got_any = true;
                based = true;
                blit(&mut main, &p, SurfaceOp::blit_normal);
            }
            if let Some(p) = load(underlay) {
                got_any = true;
                blit(&mut main, &p, SurfaceOp::blit_3alpha);
            }
            // **One deliberate divergence, and it is in a case the client cannot reach.**
            // The three-channel alpha blit preserves the *destination's* alpha byte, so blitting the drag surface
            // onto a surface nothing has written leaves alpha 0 — an invisible icon. The client
            // blits a `0x10000004` row into the icon surface first every single time (all 34 rows of the
            // mapper resolve, which the backpack grid tests assert), so it never meets this; a
            // rebuild whose mapper lookup failed for one type would silently blank that cell
            // instead of drawing the icon. A plain blit for the un-based case keeps the failure visible as "no tile" rather than "no icon".
            blit(
                &mut main,
                &drag,
                if based {
                    SurfaceOp::blit_3alpha
                } else {
                    SurfaceOp::blit_normal
                },
            );
        }
        IconRecipe::Spell {
            background,
            icon,
            tint,
            overlay,
        } => {
            if let Some(p) = load(background) {
                got_any = true;
                blit(&mut main, &p, SurfaceOp::blit_normal);
            }
            if let Some(p) = load(icon) {
                got_any = true;
                blit(&mut main, &p, SurfaceOp::blit_4alpha);
            }
            if let Some(p) = load(tint) {
                got_any = true;
                replace_from(&mut main, &p);
            }
            if let Some(p) = load(overlay) {
                got_any = true;
                blit(&mut main, &p, SurfaceOp::blit_4alpha);
            }
        }
    }
    if !got_any {
        return None;
    }
    let mut bytes = Vec::with_capacity(main.len() * 4);
    for t in &main {
        bytes.extend_from_slice(&t.to_le_bytes());
    }
    Some(dereth_primitives::TextureData {
        width: n,
        height: n,
        format: dereth_primitives::TextureFormat::Bgra8,
        levels: vec![bytes],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: panels.fixed.the-pictures-wear-the-fixed-panels-colors
    #[test]
    fn shades_color_the_blue_of_a_picture_by_its_brightness_and_leave_the_rest() {
        static TABLE: [[u8; 3]; 9] = [
            [0, 0, 0],
            [10, 0, 0],
            [20, 0, 0],
            [30, 0, 0],
            [40, 100, 0],
            [50, 200, 0],
            [60, 0, 0],
            [70, 0, 0],
            [200, 150, 100],
        ];
        let all = Shades {
            table: &TABLE,
            middle: None,
            filled: None,
        };
        // White takes the last color, black the first, and the alpha stays.
        assert_eq!(all.texel(0x80FF_FFFF), 0x80C8_9664);
        assert_eq!(all.texel(0xFF00_0000), 0xFF00_0000);
        // Half way between the fourth and the fifth step.
        assert_eq!(all.texel(0xFF00_008F), 0xFF2D_9500);
        // More red than blue: the picture's own color.
        assert_eq!(all.texel(0xFF90_1020), 0xFF90_1020);

        // A frame one texel in eight wide, round an eight by eight picture, its middle left as it
        // is and then in colors of its own.
        static INSIDE: [[u8; 3]; 9] = [[1, 2, 3]; 9];
        for (table, inside) in [(None, [0xFF; 4]), (Some(&INSIDE), [3, 2, 1, 0xFF])] {
            let mut picture = vec![0xFF; 8 * 8 * 4];
            Shades {
                middle: Some(Middle { frame: 4, table }),
                ..all
            }
            .apply(8, &mut picture);
            let count = |c: [u8; 4]| {
                let texels = picture.as_chunks::<4>().0;
                texels.iter().filter(|t| **t == c).count()
            };
            assert_eq!(count([0x64, 0x96, 0xC8, 0xFF]), 8 * 8 - 6 * 6);
            assert_eq!(count(inside), 6 * 6);
        }

        // A white frame, a black line inside it and a gray middle: the gray reaches the frame.
        let mut picture: Vec<u8> = (0..32 * 32usize)
            .flat_map(|i| {
                let (x, y) = (i % 32, i / 32);
                match x.min(y).min(31 - x).min(31 - y) {
                    0..4 => [0xFF; 4],
                    4 => [0, 0, 0, 0xFF],
                    _ => [0x8F, 0, 0, 0xFF],
                }
            })
            .collect();
        Shades {
            filled: Some(4),
            ..all
        }
        .apply(32, &mut picture);
        let texels = picture.as_chunks::<4>().0;
        let count = |c: [u8; 4]| texels.iter().filter(|t| **t == c).count();
        assert_eq!(count([0x64, 0x96, 0xC8, 0xFF]), 32 * 32 - 24 * 24);
        assert_eq!(count([0, 0x95, 0x2D, 0xFF]), 24 * 24);
    }

    /// Oracle: the inclusive box convention and the region's own width and height accessors.
    #[test]
    fn inclusive_box_width_is_x1_minus_x0_plus_one() {
        let b = Box2D::new(0, 0, 799, 599);
        assert_eq!(b.width(), 800);
        assert_eq!(b.height(), 600);
        assert_eq!(Box2D::from_xywh(10, 20, 30, 40), Box2D::new(10, 20, 39, 59));
        assert_eq!(Box2D::from_xywh(10, 20, 30, 40).width(), 30);
    }

    /// Pinned behavior: it returns the empty box `(0,0,-1,-1)` when fully clipped.
    #[test]
    fn fully_clipped_intersection_is_the_documented_empty_box() {
        let a = Box2D::new(0, 0, 10, 10);
        let b = Box2D::new(50, 50, 60, 60);
        assert_eq!(a.intersect(&b), Box2D::new(0, 0, -1, -1));
        assert!(!a.intersect(&b).is_valid());
        // A one-pixel overlap is still valid, because the box is inclusive.
        assert_eq!(
            a.intersect(&Box2D::new(10, 10, 20, 20)),
            Box2D::new(10, 10, 10, 10)
        );
    }

    /// Oracle: the nine steps of the region's draw.
    #[test]
    fn draw_after_children_moves_the_children_step_before_drawself() {
        assert_eq!(
            draw_steps(true, false),
            vec![
                DrawStep::EraseSelf,
                DrawStep::DrawStart,
                DrawStep::PreBlit,
                DrawStep::DrawSelf,
                DrawStep::PostBlit,
                DrawStep::DrawChildren,
                DrawStep::DrawDone,
            ]
        );
        assert_eq!(
            draw_steps(false, true),
            vec![
                DrawStep::DrawChildren,
                DrawStep::DrawStart,
                DrawStep::PreBlit,
                DrawStep::DrawSelf,
                DrawStep::PostBlit,
                DrawStep::DrawDone,
            ]
        );
    }

    /// Oracle: the region's point-is-over test plus the graphic's point test.
    #[test]
    fn a_point_over_a_transparent_texel_misses() {
        // A 4x4 frame whose corners are transparent, like AC's irregular panel frames.
        let mut mask = vec![true; 16];
        for (x, y) in [(0, 0), (3, 0), (0, 3), (3, 3)] {
            mask[y * 4 + x] = false;
        }
        let mut r = Region::new(Box2D::new(10, 10, 13, 13));
        r.alpha_image = Some(GraphicRef {
            did: DataId(0x0600_0001),
            source: ImageSource::Interface,
            width: 4,
            height: 4,
            opaque: Some(mask),
            op: None,
        });
        assert!(
            !r.point_is_over(10, 10),
            "transparent corner must pass the click through"
        );
        assert!(r.point_is_over(11, 10), "opaque edge must be hit");
        assert!(
            !r.point_is_over(9, 10),
            "outside the box misses regardless of the mask"
        );
        // Without a mask the box test alone decides.
        r.alpha_image = None;
        assert!(r.point_is_over(10, 10));
    }

    /// Oracle: the z sort and bring-to-front list move.
    #[test]
    fn bring_to_front_is_a_list_move_not_a_z_change() {
        let z = |h: ElemHandle| (0, u32::try_from(h.index()).unwrap_or(0));
        let mut r = Region::default();
        let a = ElemHandle::for_test(1);
        let b = ElemHandle::for_test(2);
        let c = ElemHandle::for_test(3);
        r.add_child(a, z);
        r.add_child(b, z);
        r.add_child(c, z);
        assert_eq!(
            r.children,
            vec![a, b, c],
            "head = first added = bottom-most"
        );
        r.bring_child_to_front(a);
        assert_eq!(r.children, vec![b, c, a]);
    }

    /// An equal z level is broken by read order and not by creation order.
    #[test]
    fn an_equal_z_level_is_broken_by_read_order_and_not_by_creation_order() {
        let fill = ElemHandle::for_test(1);
        let trough = ElemHandle::for_test(2);
        let label = ElemHandle::for_test(3);
        let key = |h: ElemHandle| match h.index() {
            1 => (0, 2), // 0x00000002, read order 2
            2 => (0, 1), // 0x100000E7, read order 1
            _ => (0, 3), // 0x100000EB, read order 3
        };
        let mut r = Region::default();
        // Element-id order, which is what a `BTreeMap` walk produces.
        r.add_child(fill, key);
        r.add_child(trough, key);
        r.add_child(label, key);
        assert_eq!(
            r.children,
            vec![trough, fill, label],
            "the trough must be painted first or the fill is invisible"
        );
        // z still wins over read order: a background at z 10 stays at the head whatever its
        // authoring order.
        let back = ElemHandle::for_test(4);
        let key2 = |h: ElemHandle| if h.index() == 4 { (10, 99) } else { key(h) };
        let mut r = Region::default();
        r.add_child(fill, key2);
        r.add_child(back, key2);
        r.add_child(trough, key2);
        assert_eq!(r.children, vec![back, trough, fill]);
    }

    /// Oracle: the region's add-child and its z-level comparison,
    /// transcribed in [`Region::add_child`]: the walk is from the **tail**, the insert is *after*
    /// the first existing whose z is `>=` the new one's, and the draw iterates
    /// from the head. That orders the list **descending** by z — a higher `z_level` is further
    /// back — and the sort must be stable, or equal z-levels lose insertion order.
    ///
    /// The shipped `patch` layout (`0x21000000`) is the same statement in data: its full-screen
    /// black background carries z-level 10 and everything drawn over it carries 5 or 0.
    #[test]
    fn add_child_sorts_by_z_level_stably_with_the_highest_level_furthest_back() {
        let mut r = Region::default();
        let back = ElemHandle::for_test(1);
        let front = ElemHandle::for_test(2);
        let front2 = ElemHandle::for_test(3);
        let z = |h: ElemHandle| {
            (
                if h.index() == 1 { 100 } else { 0 },
                u32::try_from(h.index()).unwrap_or(0),
            )
        };
        r.add_child(back, z);
        r.add_child(front, z);
        r.add_child(front2, z);
        assert_eq!(
            r.children,
            vec![back, front, front2],
            "head = drawn first = furthest back"
        );

        // ...and the order the layout streams them in does not change the answer.
        let mut r = Region::default();
        r.add_child(front, z);
        r.add_child(front2, z);
        r.add_child(back, z);
        assert_eq!(r.children, vec![back, front, front2]);
    }

    /// A zoom stretches its part of the picture over the texels it names, each taking the color
    /// under its middle, and leaves the rest of the picture as it was.
    ///
    /// Behaviour: none (this client's own map pages, for a world whose land is its own)
    #[test]
    fn a_zoom_stretches_its_part_over_its_texels_and_keeps_the_rest() {
        // A four by four picture whose texel (x, y) is `x * 10 + y * 50` in every channel.
        let bgra: Vec<u8> = (0..16u8)
            .flat_map(|i| [(i % 4) * 10 + (i / 4) * 50; 4])
            .collect();
        let u = Zoom::UNIT;
        // The middle two by two over itself, moved by half a texel's sampling: unchanged.
        let zoom = Zoom {
            from: [u, u, 3 * u, 3 * u],
            into: [1, 1, 3, 3],
            size: [4, 4],
        };
        let (_, _, out) = zoom.apply(4, 4, &bgra);
        assert_eq!(out, bgra);
        // The middle two by two over the top-left two by two.
        let zoom = Zoom {
            from: [u, u, 3 * u, 3 * u],
            into: [0, 0, 2, 2],
            size: [4, 4],
        };
        let (_, _, out) = zoom.apply(4, 4, &bgra);
        let at = |x: usize, y: usize| out[(y * 4 + x) * 4];
        assert_eq!([at(0, 0), at(1, 0), at(0, 1), at(1, 1)], [60, 70, 110, 120]);
        // The rest is untouched.
        for (x, y) in [(2, 0), (3, 0), (0, 3), (3, 3), (2, 1), (3, 2)] {
            assert_eq!(at(x, y), bgra[(y * 4 + x) * 4], "({x}, {y})");
        }
        // The whole left half over the whole picture: the columns blend between their sources.
        let (_, _, half) = Zoom {
            from: [0, 0, 2 * u, 4 * u],
            into: [0, 0, 4, 4],
            size: [4, 4],
        }
        .apply(4, 4, &bgra);
        let row: Vec<u8> = (0..4).map(|x| half[x * 4]).collect();
        assert_eq!(row, [0, 3, 8, 13], "{row:?}");
        // One texel alone is no zoom.
        assert_eq!(SurfaceOp::Zoom(zoom).apply(0x1234_5678), 0x1234_5678);
    }

    /// A picture drawn twice as large as the element measures it is made the element's size:
    /// shown whole, each texel the mean of the four under it; the part stretched takes its
    /// colors from the larger picture's own texels, finer than the element's.
    ///
    /// Behaviour: none (this client's own map pages, for a world whose land is its own)
    #[test]
    fn a_zoom_of_a_larger_picture_is_made_at_the_elements_size_from_its_own_texels() {
        // An eight by eight picture whose texel (x, y) is `x * 10 + y` in every channel.
        let bgra: Vec<u8> = (0..64u8).flat_map(|i| [(i % 8) * 10 + i / 8; 4]).collect();
        let (w, h, whole) = Zoom::whole([4, 4]).apply(8, 8, &bgra);
        assert_eq!((w, h, whole.len()), (4, 4, 64));
        let at = |p: &[u8], x: usize, y: usize| p[(y * 4 + x) * 4];
        // Texel (1, 2) is the mean of (2..4, 4..6): 24, 34, 25 and 35.
        assert_eq!(at(&whole, 1, 2), 30);
        // The element's top-left texel over the whole: the larger picture's top-left two by two
        // spread over four by four, so its first row climbs ten for each texel made in two.
        let u = Zoom::UNIT;
        let (_, _, zoomed) = Zoom {
            from: [0, 0, u, u],
            into: [0, 0, 4, 4],
            size: [4, 4],
        }
        .apply(8, 8, &bgra);
        let row: Vec<u8> = (0..4).map(|x| at(&zoomed, x, 0)).collect();
        assert_eq!(row, [0, 3, 8, 13], "{row:?}");
    }

    /// The same picture made once, twice or four times as large is framed the same: the part
    /// shown over the element's whole box takes the same colors from each; and an element twice
    /// as large (an interface drawn twice as large) frames the same part, at its own size.
    ///
    /// Behaviour: none (this client's own map pages, for a world whose land is its own)
    #[test]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // LINT-OK: levels and sizes of a picture of a few texels.
    fn a_zoom_frames_the_same_part_of_a_picture_made_at_any_size_into_an_element_of_any_size() {
        // A picture four by four as the element measures it, its color climbing twenty a texel
        // across and ten down, made `k` times as large.
        let made = |k: usize| -> Vec<u8> {
            let side = 4 * k;
            (0..side * side)
                .flat_map(|i| {
                    let (x, y) = ((i % side) as f64 + 0.5, (i / side) as f64 + 0.5);
                    let v = (20.0 * x / k as f64 + 10.0 * y / k as f64).round() as u8;
                    [v; 4]
                })
                .collect()
        };
        let u = Zoom::UNIT;
        // The picture's middle half over an element's whole box, `side` across and down: measured
        // on the element, a quarter of its side in from each edge.
        let framed = |side: i32| Zoom {
            from: [
                side * u / 4,
                side * u / 4,
                3 * side * u / 4,
                3 * side * u / 4,
            ],
            into: [0, 0, side, side],
            size: [side, side],
        };
        // What the part is at the middle of each texel of an element `side` across.
        let truth = |side: i32| -> Vec<u8> {
            let s = f64::from(side);
            (0..side * side)
                .map(|i| {
                    let (x, y) = (f64::from(i % side) + 0.5, f64::from(i / side) + 0.5);
                    (20.0 * (1.0 + 2.0 * x / s) + 10.0 * (1.0 + 2.0 * y / s)).round() as u8
                })
                .collect()
        };
        let near = |got: &[u8], want: &[u8]| {
            got.chunks(4)
                .zip(want)
                .all(|(p, &w)| p.iter().all(|&c| c.abs_diff(w) <= 1))
        };
        for k in [1, 2, 4] {
            let side = (4 * k) as u32;
            let (w, h, out) = framed(4).apply(side, side, &made(k));
            assert_eq!((w, h), (4, 4), "made {k} times as large");
            assert!(near(&out, &truth(4)), "made {k} times as large: {out:?}");
        }
        let (w, h, out) = framed(8).apply(16, 16, &made(4));
        assert_eq!((w, h), (8, 8), "the element's own size");
        assert!(near(&out, &truth(8)), "an element twice as large: {out:?}");
    }
}
