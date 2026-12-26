//! World-profile map locations shared by map views, and a press on the map as every interface
//! reports it.

/// Which of the pointer's buttons pressed the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapButton {
    Left,
    Right,
    Middle,
}

impl MapButton {
    /// The button's name: `left`, `right` or `middle`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

/// A press on the world map: the map coordinates under the pointer (north and east positive, as
/// the radar shows them), the button, and which of Ctrl, Shift and Alt were held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapClick {
    pub ns: f64,
    pub ew: f64,
    pub button: MapButton,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// What a place on the world map is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapPlaceKind {
    /// A town the game's map marks with a town's icon.
    Town,
    /// A smaller place the game's map names, or a region.
    Landmark,
    Cottage,
    Villa,
    Mansion,
    /// A lifestone the player has seen.
    Lifestone,
    /// A portal the player has seen.
    Portal,
    /// Where a portal the player used into a dungeon stands, named for the dungeon.
    Dungeon,
    /// A vendor the player has seen.
    Vendor,
    /// A person the player has seen who is no vendor and cannot be attacked.
    Npc,
}

impl MapPlaceKind {
    /// The kind as one word: `town`, `landmark`, `cottage`, `villa`, `mansion`, `lifestone`,
    /// `portal`, `dungeon`, `vendor` or `npc`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Town => "town",
            Self::Landmark => "landmark",
            Self::Cottage => "cottage",
            Self::Villa => "villa",
            Self::Mansion => "mansion",
            Self::Lifestone => "lifestone",
            Self::Portal => "portal",
            Self::Dungeon => "dungeon",
            Self::Vendor => "vendor",
            Self::Npc => "npc",
        }
    }
}

/// A place the world map marks: what it is, its name and where it stands, in map coordinates
/// (north and east positive).
#[derive(Debug, Clone, PartialEq)]
pub struct MapPlace {
    pub kind: MapPlaceKind,
    pub name: String,
    /// Map coordinates as the world map measures them: meters from the world's corner over 240,
    /// less 101.95.
    pub ns: f64,
    pub ew: f64,
}

/// A square of the world a map shows, in map coordinates (north and east positive): its west and
/// south edges and its side.
///
/// A world whose land lies in part of the world is shown framed to its land, the same square on
/// every map: the Horizon map frames it fully zoomed out, and the map pages, which show the whole
/// world on one picture, stretch it over the part of the picture that shows the world
/// ([`Self::stretched`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFrame {
    pub west: f64,
    pub south: f64,
    pub side: f64,
}

// A frame is worked out from whole numbers of pixels and never holds a NaN.
impl Eq for MapFrame {}

impl MapFrame {
    /// Where `(ns, ew)` is drawn once this frame is stretched over `whole`, the square a map page's
    /// picture shows: the frame's corners on `whole`'s.
    #[must_use]
    pub fn stretched(self, whole: Self, (ns, ew): (f64, f64)) -> (f64, f64) {
        let k = whole.side / self.side;
        (
            whole.south + (ns - self.south) * k,
            whole.west + (ew - self.west) * k,
        )
    }

    /// The map coordinates drawn at `(ns, ew)` once this frame is stretched over `whole`: the
    /// inverse of [`Self::stretched`].
    #[must_use]
    pub fn unstretched(self, whole: Self, (ns, ew): (f64, f64)) -> (f64, f64) {
        let k = self.side / whole.side;
        (
            self.south + (ns - whole.south) * k,
            self.west + (ew - whole.west) * k,
        )
    }

    /// Whether `(ns, ew)` is inside the frame.
    #[must_use]
    pub fn contains(self, (ns, ew): (f64, f64)) -> bool {
        (self.south..=self.south + self.side).contains(&ns)
            && (self.west..=self.west + self.side).contains(&ew)
    }

    /// This frame, a part of `whole`, shown `times` as large: the place `across` and `down` it,
    /// each from 0 to 1, stays where it is as far as `whole`'s edges let it, and it grows no
    /// larger than `whole` and no smaller than a [`MOST_ZOOM`]th of it.
    #[must_use]
    pub fn zoomed(self, whole: Self, (across, down): (f64, f64), times: f64) -> Self {
        let side = (self.side / times).clamp(whole.side / MOST_ZOOM, whole.side);
        let grown = side - self.side;
        Self {
            west: self.west - grown * across,
            south: self.south - grown * (1.0 - down),
            side,
        }
        .within(whole)
    }

    /// This frame, a part of `whole`, with what it shows moved `across` and `down` by a share of
    /// its side, as far as `whole`'s edges let it.
    #[must_use]
    pub fn dragged(self, whole: Self, (across, down): (f64, f64)) -> Self {
        Self {
            west: self.west - self.side * across,
            south: self.south + self.side * down,
            ..self
        }
        .within(whole)
    }

    fn within(self, whole: Self) -> Self {
        let room = whole.side - self.side;
        if room <= 0.0 {
            return whole;
        }
        Self {
            west: self.west.clamp(whole.west, whole.west + room),
            south: self.south.clamp(whole.south, whole.south + room),
            ..self
        }
    }
}

/// How many times its whole size a map page's drawn map is shown at most: a town's streets and
/// houses can be told apart there.
pub const MOST_ZOOM: f64 = 64.0;

/// The part of the drawn map a map page shows while it is zoomed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapZoom {
    /// The square of the world the page shows.
    pub shown: MapFrame,
    /// The towns and landmarks where the world's land has them. The game's notes are as coarse as
    /// its small picture, up to three units from the places they name, which only shows zoomed in.
    pub places: WorldPlaces,
}

/// The square of the world the map page shows on `view`'s world, where it shows only part of it:
/// the part a drawn map is zoomed in on, or the part the world's map frames ([`land_frame`]).
#[must_use]
pub fn map_frame(view: &dyn crate::GameView) -> Option<MapFrame> {
    view.era().and_then(crate::EraView::map_page_frame)
}

/// The square a world's map frames on `view`'s world, where its land lies in part of the world.
#[must_use]
pub fn land_frame(view: &dyn crate::GameView) -> Option<MapFrame> {
    view.era().and_then(|era| era.map_frame)
}

/// A named rectangle in the map image's own pixel space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapNote {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub name: &'static str,
}
impl MapNote {
    /// The right and bottom edges are outside the rollover rectangle.
    #[must_use]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}
impl MapNote {
    /// The mark the game's picture has under the note, as [`mark_runs`] draws it, from the note's
    /// top-left corner: a town's or a lesser place's, by the note's size. None for an island, which
    /// is its own mark. The drawn map has none of its own, so the page draws these over it.
    #[must_use]
    pub fn mark_runs(self) -> Vec<(i32, i32, i32, u32)> {
        let kind = match (self.w, self.h) {
            (5, 5) => MapPlaceKind::Landmark,
            (7, 6) | (9, 8) => MapPlaceKind::Town,
            _ => return Vec::new(),
        };
        // A smaller town's note is a larger one's without its clear edge.
        let edge = i32::from((self.w, self.h) == (7, 6));
        mark_runs(kind)
            .into_iter()
            .map(|(x, y, w, color)| (x - edge, y - edge, w, color))
            .collect()
    }
}

/// `map`'s notes as the page on `view`'s world shows them: where the game's picture has them, or,
/// on a drawn map zoomed in, each about its place where the page now shows it, and none that it
/// does not. `place` is where the picture's pixel lies in the world, and `at` the picture's pixel
/// the page shows map coordinates `(ns, ew)` on.
pub fn page_notes(
    view: &dyn crate::GameView,
    map: GameMap,
    place: impl Fn(i32, i32) -> Option<(f64, f64)>,
    at: impl Fn(f64, f64) -> Option<(i32, i32)>,
) -> Vec<MapNote> {
    /// How far from its note a place of its name is still the one it means, in map units.
    const NEAR: f64 = 6.0;
    let Some(zoom) = view.era().and_then(|era| era.map_zoom.as_ref()) else {
        return notes(map).collect();
    };
    notes(map)
        .filter_map(|note| {
            let (w, h) = (note.w / 2, note.h / 2);
            let (ns, ew) = place(note.x + w, note.y + h)?;
            let off = |p: &MapPlace| dereth_primitives::num::math::hypot(p.ns - ns, p.ew - ew);
            let (ns, ew) = zoom
                .places
                .0
                .iter()
                .filter(|p| p.name == note.name && off(p) < NEAR)
                .min_by(|a, b| off(a).total_cmp(&off(b)))
                .map_or((ns, ew), |p| (p.ns, p.ew));
            let (x, y) = at(ns, ew)?;
            Some(MapNote {
                x: x - w,
                y: y - h,
                ..note
            })
        })
        .collect()
}

/// Whether the map page on `view`'s world shows the drawn map ([`crate::EraView::drawn_map`]).
#[must_use]
pub fn drawn_map(view: &dyn crate::GameView) -> bool {
    view.era().is_some_and(|era| era.drawn_map)
}
struct Region {
    note: MapNote,
    /// Its left edge on the pictures from before Throne of Destiny.
    earlier_x: i32,
    /// The first picture that shows the place.
    since: GameMap,
}
impl Region {
    const fn since(mut self, since: GameMap) -> Self {
        self.since = since;
        self
    }
}
const fn n(x: i32, y: i32, w: i32, h: i32, name: &'static str) -> Region {
    shifted(x, x, y, w, h, name)
}
const fn shifted(x: i32, earlier_x: i32, y: i32, w: i32, h: i32, name: &'static str) -> Region {
    Region {
        note: MapNote { x, y, w, h, name },
        earlier_x,
        since: GameMap::FIRST,
    }
}

/// One of the game's own map pictures. The game redrew its map as the world grew, fifteen times
/// that are known, from the painted map of 1999 to the parchment of the end of retail; each
/// shows the places of its time. Ordered by time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameMap(u8);

/// The pictures' fingerprints ([`GameMap::of_pixels`]), in order.
const PICTURES: [u64; 15] = [
    0x0163_03B2_3230_D92A,
    0x7000_9163_628A_D474,
    0xF411_65AC_9F3A_2E9C,
    0x5469_BE0A_47B9_6B69,
    0x45AC_B237_D14A_69B2,
    0x8E3F_0F6C_715D_C4F8,
    0xADDB_E96A_7162_A430,
    0x2A0C_6975_FE18_033D,
    0xF527_A4EA_AE99_8E4F,
    0x534E_83C4_E842_BC11,
    0xEFEA_8F2F_FC75_E490,
    0xFE71_C9E7_429B_BDBD,
    0xCED3_E137_4B08_BF5F,
    0xDA94_F034_AB87_9501,
    0x398E_B6F7_ECAE_097D,
];

impl GameMap {
    /// The map the game launched with.
    pub const FIRST: Self = Self(0);
    pub const JUL_2000: Self = Self(1);
    pub const DEC_2000: Self = Self(2);
    pub const SEP_2001: Self = Self(3);
    pub const JUN_2002: Self = Self(5);
    pub const AUG_2002: Self = Self(6);
    pub const NOV_2002: Self = Self(7);
    pub const SEP_2003: Self = Self(8);
    pub const NOV_2003: Self = Self(9);
    /// The last one before Throne of Destiny.
    pub const FEB_2005: Self = Self(10);
    /// The first parchment.
    pub const JUN_2005: Self = Self(11);
    /// The end of retail's.
    pub const LAST: Self = Self(14);

    /// The game's picture whose pixels these are, as its files hold them; `None` for any other
    /// picture.
    #[must_use]
    pub fn of_pixels(pixels: &[u8]) -> Option<Self> {
        // FNV-1a.
        let print = pixels.iter().fold(0xCBF2_9CE4_8422_2325_u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01B3)
        });
        let i = PICTURES.iter().position(|p| *p == print)?;
        u8::try_from(i).ok().map(Self)
    }

    /// The last picture of `era`.
    #[must_use]
    pub const fn of_era(era: dereth_primitives::EraId) -> Self {
        if matches!(era, dereth_primitives::EraId::Infiltration) {
            Self::FEB_2005
        } else {
            Self::LAST
        }
    }

    /// Whether it is one of the painted maps, from before Throne of Destiny.
    #[must_use]
    pub fn before_throne_of_destiny(self) -> bool {
        self < Self::JUN_2005
    }
}

/// The game's map the connected world shows: the one its files hold, or its era's where they hold
/// none that is known. A view without a world shows the last.
#[must_use]
pub fn game_map(view: &dyn crate::GameView) -> GameMap {
    view.era().map_or(GameMap::LAST, |era| {
        era.game_map.unwrap_or_else(|| GameMap::of_era(era.era))
    })
}

/// The towns and landmarks a world names itself, which its map names in place of the game's map's
/// notes. Two lists are equal when they are one list or hold the same places.
#[derive(Debug, Clone, Default)]
pub struct WorldPlaces(pub std::sync::Arc<[MapPlace]>);

impl PartialEq for WorldPlaces {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Eq for WorldPlaces {}

/// What the map page names on a world: the notes of one of the game's maps, or the world's own
/// places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageNames {
    Notes(GameMap),
    Own(WorldPlaces),
}

/// What the map page names on `view`'s world: its own places where it names them, none on a world
/// that brings its own map picture and names none (the notes name the game's places, which are
/// not on that picture), else the notes of its [`game_map`].
#[must_use]
pub fn page_names(view: &dyn crate::GameView) -> PageNames {
    match view.era() {
        Some(crate::EraView {
            own_places: Some(own),
            ..
        }) => PageNames::Own(own.clone()),
        Some(era) if era.own_map_picture => PageNames::Own(WorldPlaces(Vec::new().into())),
        _ => PageNames::Notes(game_map(view)),
    }
}

/// A note for one of a world's own places on the map page: the rectangle of the map picture's own
/// pixels the pointer names it in, its name, and its kind, which the page marks it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnNote {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub name: String,
    pub kind: MapPlaceKind,
}

impl OwnNote {
    /// The right and bottom edges are outside the rollover rectangle, as a note's are.
    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// The pixels a place of `kind` is marked with on the map page, a row a string: `Y` the rim, `N`
/// the inside, anything else left clear; the mark's size is its note's, and its edge is left clear
/// for the frame a note under the pointer draws there. A town is marked as the game's picture
/// marks its towns, in a note nine by eight as its largest towns' are; anything else with the
/// small cross the picture marks its lesser places with, in a note five by five as its smaller
/// places' are.
#[must_use]
#[rustfmt::skip]
pub const fn mark(kind: MapPlaceKind) -> &'static [&'static str] {
    match kind {
        MapPlaceKind::Town => &[
            ".........",
            "...YYY...",
            "..YYNYY..",
            ".YYNNNYY.",
            ".YNNNNNY.",
            ".YNYNYNY.",
            ".YYYYYYY.",
            ".........",
        ],
        _ => &[
            ".....",
            "..Y..",
            ".YYY.",
            "..Y..",
            ".....",
        ],
    }
}

/// The color of a mark's rim, as the game's picture draws its places' rims.
pub const MARK_RIM: u32 = 0xFFD7_C315;
/// The color of a mark's inside.
pub const MARK_INSIDE: u32 = 0xFF13_0F3C;

/// A mark's pixels as runs along its rows: `(x, y, length, color)` from its top-left corner.
#[must_use]
pub fn mark_runs(kind: MapPlaceKind) -> Vec<(i32, i32, i32, u32)> {
    let mut runs = Vec::new();
    for (y, row) in (0..).zip(mark(kind)) {
        let mut x = 0;
        for chunk in row.as_bytes().chunk_by(|a, b| a == b) {
            let len = i32::try_from(chunk.len()).unwrap_or(0);
            let color = match chunk[0] {
                b'Y' => Some(MARK_RIM),
                b'N' => Some(MARK_INSIDE),
                _ => None,
            };
            if let Some(color) = color {
                runs.push((x, y, len, color));
            }
            x += len;
        }
    }
    runs
}

/// The notes of a world's own `places`, each the size of its kind's [`mark`] and centered on the
/// pixel `at` puts its map coordinates `(ns, ew)` on; a place the pixel is `None` for has none.
/// The towns come last, so that they are drawn over the rest and found first under the pointer;
/// otherwise in `places`' order.
pub fn own_notes(places: &[MapPlace], at: impl Fn(f64, f64) -> Option<(i32, i32)>) -> Vec<OwnNote> {
    let (towns, rest): (Vec<&MapPlace>, Vec<&MapPlace>) =
        places.iter().partition(|p| p.kind == MapPlaceKind::Town);
    rest.into_iter()
        .chain(towns)
        .filter_map(|p| {
            let rows = mark(p.kind);
            let h = i32::try_from(rows.len()).unwrap_or(0);
            let w = i32::try_from(rows.first().map_or(0, |r| r.len())).unwrap_or(0);
            let (x, y) = at(p.ns, p.ew)?;
            Some(OwnNote {
                x: x - w / 2,
                y: y - h / 2,
                w,
                h,
                name: p.name.clone(),
                kind: p.kind,
            })
        })
        .collect()
}

/// The places `map` shows, in name order, independent of interface artwork.
pub fn notes(map: GameMap) -> impl DoubleEndedIterator<Item = MapNote> {
    REGIONS
        .iter()
        .filter(move |region| region.since <= map)
        .map(move |region| {
            let mut note = region.note;
            if map.before_throne_of_destiny() {
                note.x = region.earlier_x;
            }
            note
        })
}

const REGIONS: [Region; 53] = [
    n(178, 20, 11, 12, "Aerlinthe Island").since(GameMap::DEC_2000),
    n(18, 74, 5, 5, "Ahurenga").since(GameMap::JUN_2002),
    n(141, 166, 7, 6, "Al-Arqas"),
    n(129, 121, 7, 6, "Al-Jalima"),
    n(190, 88, 9, 8, "Arwic"),
    n(19, 201, 7, 6, "Ayan Baqur").since(GameMap::JUL_2000),
    n(200, 190, 7, 6, "Baishi"),
    n(184, 53, 5, 5, "Bandit Castle").since(GameMap::NOV_2003),
    n(34, 84, 5, 5, "Bluespire").since(GameMap::JUN_2002),
    n(44, 235, 5, 5, "Candeth Keep").since(GameMap::SEP_2003),
    n(180, 97, 9, 8, "Cragstone"),
    n(91, 102, 5, 5, "Danby's Outpost").since(GameMap::AUG_2002),
    n(211, 138, 9, 8, "Dryreach"),
    n(199, 106, 9, 8, "Eastham"),
    n(56, 13, 5, 5, "Fiun Outpost").since(GameMap::JUN_2005),
    n(37, 127, 9, 8, "Fort Tethana").since(GameMap::JUN_2002),
    n(156, 94, 9, 8, "Glenden Wood"),
    n(43, 79, 5, 5, "Greenspire").since(GameMap::JUN_2002),
    n(224, 177, 7, 6, "Hebian-to"),
    n(164, 77, 9, 8, "Holtburg"),
    n(182, 230, 7, 6, "Kara").since(GameMap::JUN_2002),
    n(155, 185, 7, 6, "Khayyaban"),
    n(224, 218, 7, 6, "Kryst").since(GameMap::DEC_2000),
    n(212, 195, 7, 6, "Lin"),
    n(159, 224, 5, 5, "Linvak Tukal").since(GameMap::SEP_2003),
    n(185, 126, 9, 8, "Lytelthorpe"),
    n(235, 220, 7, 6, "MacNiall's Freehold").since(GameMap::DEC_2000),
    n(223, 203, 7, 6, "Mayoi"),
    n(141, 53, 5, 5, "Mt Esper-Crater Village").since(GameMap::JUN_2002),
    n(224, 191, 7, 6, "Nanto"),
    n(142, 46, 5, 5, "Neydisa").since(GameMap::NOV_2003),
    n(240, 128, 5, 5, "Oolutanga's Refuge").since(GameMap::NOV_2002),
    n(74, 79, 5, 5, "Plateau Village").since(GameMap::JUN_2002),
    n(148, 218, 7, 6, "Qalaba'r"),
    n(26, 83, 5, 5, "Redspire").since(GameMap::JUN_2002),
    n(193, 114, 9, 8, "Rithwic"),
    n(146, 133, 7, 6, "Samsur"),
    n(50, 42, 5, 5, "Sanamar").since(GameMap::JUN_2005),
    n(195, 163, 7, 6, "Sawato"),
    n(213, 171, 7, 6, "Shoushi"),
    n(41, 25, 5, 5, "Silyun").since(GameMap::JUN_2005),
    n(6, 239, 15, 16, "Singularity Caul Island").since(GameMap::SEP_2001),
    n(100, 48, 5, 5, "Stonehold").since(GameMap::JUN_2002),
    n(32, 76, 5, 5, "Timaru").since(GameMap::JUN_2002),
    n(239, 163, 7, 6, "Tou-Tou"),
    n(131, 148, 7, 6, "Tufa"),
    n(112, 244, 5, 5, "Ulgrim's Island").since(GameMap::SEP_2003),
    n(159, 160, 7, 6, "Uziz"),
    n(63, 203, 7, 6, "Wai Jhou").since(GameMap::JUN_2002),
    n(144, 181, 7, 6, "Xarabydun").since(GameMap::DEC_2000),
    shifted(175, 179, 145, 7, 6, "Yanshi"),
    n(121, 156, 7, 6, "Yaraq"),
    n(123, 112, 7, 6, "Zaikhal"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_primitives::num::to_i32_f64;
    use dereth_primitives::EraId;

    /// Zoomed, the place under the pointer stays where it is, the frame never shows past the
    /// world's edge, and it is never larger than the world or smaller than the closest zoom.
    ///
    /// Behaviour: map.drawn.zooms-with-the-wheel-and-moves-with-a-drag
    #[test]
    fn zooming_keeps_the_place_under_the_pointer_and_stays_in_the_world() {
        let whole = MapFrame {
            west: -102.4,
            south: -102.5,
            side: 204.8,
        };
        let under = |f: MapFrame, (across, down): (f64, f64)| {
            (f.south + f.side * (1.0 - down), f.west + f.side * across)
        };
        let near =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        let at = (0.7, 0.2);
        let part = whole.zoomed(whole, at, 8.0);
        assert!((part.side - 25.6).abs() < 1e-9);
        assert!(near(under(part, at), under(whole, at)));
        let closest = whole.zoomed(whole, at, 1.0e9);
        assert!((closest.side - whole.side / MOST_ZOOM).abs() < 1e-9);
        // Out about another place: the world's edge stops it.
        let out = part.zoomed(whole, (1.0, 0.0), 0.25);
        assert!((out.side - 102.4).abs() < 1e-9);
        assert!((out.west - whole.west).abs() < 1e-9 || out.west > whole.west);
        assert!(out.south + out.side <= whole.south + whole.side + 1e-9);
        assert_eq!(part.zoomed(whole, at, 1.0e-9), whole);
        // Dragged right and down, the map shows what lies west and north.
        let moved = part.dragged(whole, (0.5, 0.25));
        assert!((moved.west - (part.west - 12.8)).abs() < 1e-9);
        assert!((moved.south - (part.south + 6.4)).abs() < 1e-9);
        assert_eq!(whole.dragged(whole, (0.5, 0.25)), whole);
    }

    /// Zoomed in, a note stands about its place in the world's land, which the picture's own spot
    /// is only near; one the land names nowhere near keeps the picture's spot, and one off the part
    /// shown is left out. On the whole map every note is where the picture has it.
    ///
    /// Behaviour: map.drawn.zooms-with-the-wheel-and-moves-with-a-drag
    #[test]
    fn zoomed_in_the_notes_stand_about_their_places_in_the_land() {
        // A picture a unit a pixel, north up, seen as it is and four times as large about (170, 80).
        let spot = |x: i32, y: i32| Some((f64::from(-y), f64::from(x)));
        let at = |ns: f64, ew: f64| {
            let (x, y) = ((ew - 150.0) * 4.0, (-ns - 60.0) * 4.0);
            let on = (0.0..160.0).contains(&x) && (0.0..160.0).contains(&y);
            on.then(|| (to_i32_f64(x), to_i32_f64(y)))
        };
        let town = |name: &str, x: f64, y: f64| place(MapPlaceKind::Town, name, -y, x);
        let mut view = World(crate::EraView::default());
        let shown = |view: &World| page_notes(view, GameMap::LAST, spot, at);
        assert_eq!(shown(&view), notes(GameMap::LAST).collect::<Vec<_>>());
        view.0.map_zoom = Some(MapZoom {
            shown: MapFrame {
                west: 150.0,
                south: -100.0,
                side: 40.0,
            },
            places: WorldPlaces(
                vec![
                    town("Holtburg", 169.0, 82.0),
                    town("Cragstone", 160.0, 200.0),
                ]
                .into(),
            ),
        });
        let close = shown(&view);
        assert!(close.len() < 20 && !close.iter().any(|n| n.name == "Kara"));
        let note = |name: &str| *close.iter().find(|n| n.name == name).expect(name);
        // Its middle, four pixels each way from its corner, on the place.
        let holtburg = note("Holtburg");
        assert_eq!((holtburg.x + 4, holtburg.y + 4), (76, 88));
        assert_eq!((holtburg.w, holtburg.h), (9, 8));
        let on_picture = notes(GameMap::LAST)
            .find(|n| n.name == "Cragstone")
            .expect("the note");
        let kept = close
            .iter()
            .find(|n| n.name == "Cragstone")
            .map(|n| n.x + 4);
        let expected =
            at(f64::from(-(on_picture.y + 4)), f64::from(on_picture.x + 4)).map(|(x, _)| x);
        assert_eq!(kept, expected);
    }

    /// Behaviour: map.regions.follow-world-profile
    #[test]
    fn profiles_select_regions_and_yanshi_position() {
        let early: Vec<_> = notes(GameMap::of_era(EraId::Infiltration)).collect();
        let later: Vec<_> = notes(GameMap::of_era(EraId::Eor)).collect();
        assert_eq!((early.len(), later.len()), (50, 53));
        for (name, x, y) in [
            ("Fiun Outpost", 56, 13),
            ("Sanamar", 50, 42),
            ("Silyun", 41, 25),
        ] {
            assert!(!early.iter().any(|n| n.name == name));
            let n = later.iter().find(|n| n.name == name).unwrap();
            assert_eq!((n.x, n.y, n.w, n.h), (x, y, 5, 5));
            assert!(n.contains(x, y));
            assert!(!n.contains(x + 5, y));
            assert!(!n.contains(x, y + 5));
        }
        assert_eq!(early.iter().find(|n| n.name == "Yanshi").unwrap().x, 179);
        assert_eq!(later.iter().find(|n| n.name == "Yanshi").unwrap().x, 175);
        assert_eq!(game_map(&crate::EmptyGameView), GameMap::LAST);
    }

    /// Every note has its mark inside it, a town's at either size and a lesser place's cross, but
    /// for the two islands.
    ///
    /// Behaviour: map.drawn.lies-inside-the-game-s-frame-with-its-places-marked
    #[test]
    fn every_note_but_an_islands_has_a_mark_inside_it() {
        for n in notes(GameMap::LAST) {
            let runs = n.mark_runs();
            let island = ["Aerlinthe Island", "Singularity Caul Island"].contains(&n.name);
            assert_eq!(runs.is_empty(), island, "{}", n.name);
            for (x, y, w, _) in runs {
                assert!(
                    x >= 0 && y >= 0 && x + w <= n.w && y < n.h,
                    "{}: {x} {y} {w}",
                    n.name
                );
            }
        }
    }

    /// Behaviour: map.regions.follow-world-profile
    #[test]
    fn each_of_the_games_maps_names_the_places_it_shows() {
        let named = |map: GameMap| -> Vec<&str> { notes(map).map(|n| n.name).collect() };
        let counts: Vec<usize> = (0..15).map(|i| named(GameMap(i)).len()).collect();
        assert_eq!(
            counts,
            [26, 27, 31, 32, 32, 43, 44, 45, 48, 50, 50, 53, 53, 53, 53]
        );
        for (name, since) in [
            ("Holtburg", GameMap::FIRST),
            ("Ayan Baqur", GameMap::JUL_2000),
            ("Xarabydun", GameMap::DEC_2000),
            ("Singularity Caul Island", GameMap::SEP_2001),
            ("Timaru", GameMap::JUN_2002),
            ("Danby's Outpost", GameMap::AUG_2002),
            ("Oolutanga's Refuge", GameMap::NOV_2002),
            ("Candeth Keep", GameMap::SEP_2003),
            ("Neydisa", GameMap::NOV_2003),
            ("Sanamar", GameMap::JUN_2005),
        ] {
            for map in (0..15).map(GameMap) {
                assert_eq!(named(map).contains(&name), map >= since, "{name} {map:?}");
            }
        }
        // A world whose files hold one of them shows it, whatever era it plays.
        let world = World(crate::EraView {
            era: EraId::Infiltration,
            game_map: Some(GameMap::DEC_2000),
            ..Default::default()
        });
        assert_eq!(page_names(&world), PageNames::Notes(GameMap::DEC_2000));
        assert_eq!(GameMap::of_pixels(&[0; 9]), None);
    }

    #[derive(Debug)]
    struct World(crate::EraView);
    impl crate::GameView for World {
        fn era(&self) -> Option<&crate::EraView> {
            Some(&self.0)
        }
    }

    fn place(kind: MapPlaceKind, name: &str, ns: f64, ew: f64) -> MapPlace {
        MapPlace {
            kind,
            name: name.to_owned(),
            ns,
            ew,
        }
    }

    /// Behaviour: none (this client's own map pages, for a world that names its own places)
    #[test]
    fn a_world_naming_its_own_places_has_them_on_its_map_pages_in_place_of_the_notes() {
        let own = WorldPlaces(
            vec![
                place(MapPlaceKind::Town, "Kehan", 10.0, 20.0),
                place(MapPlaceKind::Landmark, "Drudge Windmill", -5.0, 3.0),
            ]
            .into(),
        );
        let world = World(crate::EraView {
            own_places: Some(own.clone()),
            ..Default::default()
        });
        assert_eq!(page_names(&world), PageNames::Own(own.clone()));
        // A world naming none of its own has its era's notes.
        let retail = World(crate::EraView {
            era: EraId::Infiltration,
            era_announced: true,
            ..Default::default()
        });
        assert_eq!(page_names(&retail), PageNames::Notes(GameMap::FEB_2005));
        assert_eq!(
            page_names(&crate::EmptyGameView),
            PageNames::Notes(GameMap::LAST)
        );
        // Equal by their places, whichever list holds them.
        let copy = WorldPlaces(own.0.to_vec().into());
        assert_eq!(copy, own);
        assert_ne!(WorldPlaces(own.0[..1].into()), own);
    }

    /// Behaviour: none (this client's own map pages, for a world that brings its own map picture)
    #[test]
    fn a_world_bringing_its_own_map_picture_names_none_of_the_games_places_on_it() {
        let world = World(crate::EraView {
            own_map_picture: true,
            ..Default::default()
        });
        assert!(world.0.draws_own_map());
        assert_eq!(
            page_names(&world),
            PageNames::Own(WorldPlaces(Vec::new().into()))
        );
        // Its own places, where it names them, are on the picture.
        let own = WorldPlaces(vec![place(MapPlaceKind::Town, "Kehan", 10.0, 20.0)].into());
        let named = World(crate::EraView {
            own_places: Some(own.clone()),
            own_map_picture: true,
            ..Default::default()
        });
        assert_eq!(page_names(&named), PageNames::Own(own));
        // A retail world draws the game's picture and names its notes.
        let retail = World(crate::EraView::default());
        assert!(!retail.0.draws_own_map());
        assert_eq!(page_names(&retail), PageNames::Notes(GameMap::LAST));
    }

    /// Behaviour: none (this client's own map pages, for a world that names its own places)
    #[test]
    fn a_world_s_own_notes_are_centered_on_their_places_sized_by_kind_with_the_towns_last() {
        let places = [
            place(MapPlaceKind::Town, "Kehan", 10.0, 20.0),
            place(MapPlaceKind::Landmark, "Drudge Windmill", -5.0, 3.0),
            place(MapPlaceKind::Landmark, "Off the picture", 99.0, 99.0),
            place(MapPlaceKind::Landmark, "Wasp Hive", 1.0, 1.0),
        ];
        // A pixel a unit, the middle at (100, 100), north up; nothing past 50 units.
        let at = |ns: f64, ew: f64| {
            (ns.abs() < 50.0 && ew.abs() < 50.0)
                .then(|| (100 + to_i32_f64(ew), 100 - to_i32_f64(ns)))
        };
        let notes = own_notes(&places, at);
        let got: Vec<(&str, i32, i32, i32, i32)> = notes
            .iter()
            .map(|n| (n.name.as_str(), n.x, n.y, n.w, n.h))
            .collect();
        assert_eq!(
            got,
            [
                ("Drudge Windmill", 103 - 2, 105 - 2, 5, 5),
                ("Wasp Hive", 101 - 2, 99 - 2, 5, 5),
                ("Kehan", 120 - 4, 90 - 4, 9, 8),
            ]
        );
        assert_eq!(notes[2].kind, MapPlaceKind::Town);
        assert!(notes[2].contains(116, 86) && notes[2].contains(124, 93));
        assert!(!notes[2].contains(125, 86) && !notes[2].contains(116, 94));
    }

    /// Behaviour: none (this client's own map pages, for a world that names its own places)
    #[test]
    fn a_town_is_marked_rimmed_and_filled_and_anything_else_with_a_small_cross_inside_the_frame() {
        let pixels = |kind| {
            let rows = mark(kind);
            let mut grid = vec![vec!['.'; rows[0].len()]; rows.len()];
            for (x, y, len, color) in mark_runs(kind) {
                for i in x..x + len {
                    grid[y as usize][i as usize] = if color == MARK_RIM { 'Y' } else { 'N' };
                }
            }
            grid
        };
        let town = pixels(MapPlaceKind::Town);
        assert_eq!((town[0].len(), town.len()), (9, 8));
        for (row, want) in town.iter().zip(mark(MapPlaceKind::Town)) {
            assert_eq!(row.iter().collect::<String>(), *want);
        }
        assert!(town.iter().flatten().any(|c| *c == 'N'), "filled");
        let landmark = pixels(MapPlaceKind::Landmark);
        assert_eq!((landmark[0].len(), landmark.len()), (5, 5));
        let rims = landmark.iter().flatten().filter(|c| **c == 'Y').count();
        assert_eq!(rims, 5, "a cross of five");
        assert!(landmark.iter().flatten().all(|c| *c != 'N'));
        assert_eq!(mark(MapPlaceKind::Dungeon), mark(MapPlaceKind::Landmark));
        // The edge, where a hovered note's frame is drawn, is clear.
        for grid in [town, landmark] {
            let (w, h) = (grid[0].len(), grid.len());
            for (y, row) in grid.iter().enumerate() {
                for (x, c) in row.iter().enumerate() {
                    if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                        assert_eq!(*c, '.', "({x}, {y})");
                    }
                }
            }
        }
    }
}
