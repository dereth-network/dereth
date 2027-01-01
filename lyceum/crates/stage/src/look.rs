//! How a view looks at the world: from where, in which month, and what of it is shown.

use glam::DVec3;

use crate::thing::Edge;

/// Red, green, blue, and how strongly it is laid over what is under it.
pub type Paint = [u8; 4];

/// How a view looks at the world. Two equal looks at an unchanged world are the same picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub camera: Camera,
    pub place: Place,
    pub month: u16,
    /// How each kind of thing looks, by [`crate::Thing::kind`]. A kind past the end looks like
    /// [`KindLook::default`].
    pub kinds: Vec<KindLook>,
    /// How a thing looks by how it stands to the month, one for each of [`When::ALL`].
    pub whens: [WhenLook; When::ALL.len()],
    /// Whether ghosts are drawn: things the host calls ghosts, and things that don't stand in
    /// the month.
    pub ghosts: bool,
    pub cut: Cut,
    pub own: Own,
    /// Laid over the land of the landblocks the host marked ([`crate::Stage::mark_land`]); from
    /// afar, where a landblock is a few points, almost as solid as can be.
    pub marked: Paint,
    /// Whether only the land the host marked keeps its colors: the rest of it, and what stands
    /// there, is gray and faint, and how much stands there isn't said. The marked land has an edge
    /// then, and nothing laid over it from near. Without marked land all looks as ever.
    pub alone: bool,
    /// Whether the ground carries faint lines at its cells and landblocks.
    pub grid: bool,
    /// How many of the picture's points make one of the screen's own units, on a screen that
    /// enlarges what it shows: markers and outlines grow with it.
    pub density: f32,
}

impl Default for Look {
    /// The whole island from above in its first month, with everything that stands on it then.
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            place: Place::Outdoors,
            month: 0,
            kinds: Vec::new(),
            whens: When::ALL.map(|w| WhenLook {
                shown: !w.is_ghost(),
                tint: match w {
                    When::Before | When::Replaced | When::Past => [0; 4],
                    When::New => [255, 176, 58, 90],
                    When::Changed => [92, 190, 255, 90],
                    When::Gone => [255, 92, 92, 120],
                    When::Later => [176, 140, 255, 90],
                },
            }),
            ghosts: true,
            cut: Cut::default(),
            own: Own::default(),
            marked: [92, 190, 255, 90],
            alone: false,
            grid: true,
            density: 1.0,
        }
    }
}

/// Where the view looks from. Places are in world meters: east, north and up from the world's
/// south-west corner, 192 to a landblock ([`crate::world`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Camera {
    /// An eye in the world.
    Free {
        eye: DVec3,
        /// Where it looks, in degrees clockwise from north.
        heading: f64,
        /// How far up it looks, in degrees; level is 0.
        pitch: f64,
        /// How much it sees from top to bottom, in degrees.
        fov: f64,
    },
    /// Straight at one side of the world, near and far alike in size.
    Flat {
        side: Side,
        /// Quarter turns clockwise from how the side is first seen.
        turns: u8,
        /// What is in the middle of the picture.
        center: DVec3,
        /// How many meters the picture is high.
        height: f64,
    },
}

impl Default for Camera {
    /// The whole island from above.
    fn default() -> Self {
        Self::Flat {
            side: Side::Top,
            turns: 0,
            center: DVec3::new(24_480.0, 24_480.0, 0.0),
            height: 50_000.0,
        }
    }
}

/// Which side a flat camera looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// From above, north up; each turn brings the next direction up: east, south, west.
    Top,
    /// From the south, looking north; each turn looks further round: east, south, west.
    Front,
    /// From the east, looking west; each turn looks further round: north, east, south.
    Side,
}

/// What part of the world is shown. The rooms of different dungeons lie in one another's space,
/// so only one is ever shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    /// The land, and everything on it and in its buildings.
    #[default]
    Outdoors,
    /// The rooms of this landblock.
    Dungeon(u16),
}

/// The part of the world that is shown, a box in world meters; what is outside it is cut away.
/// A cut in height takes an upper floor off; one toward or away from a flat camera is a slice.
///
/// The cut goes through the land and what the data files stand on it. A thing of the host's is
/// shown whole when the place it stands at is, and not at all otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub low: DVec3,
    pub high: DVec3,
    /// Outdoors, how high above the ground everything on it is cut off as well, in meters: 3
    /// takes the roofs off a whole town, whatever slope it stands on. The ground itself stays.
    pub above_ground: Option<f32>,
}

impl Default for Cut {
    /// Nothing cut away.
    fn default() -> Self {
        Self {
            low: DVec3::NEG_INFINITY,
            high: DVec3::INFINITY,
            above_ground: None,
        }
    }
}

impl Cut {
    /// Only what lies between the heights `low` and `high`.
    #[must_use]
    pub fn heights(low: f64, high: f64) -> Self {
        let mut cut = Self::default();
        cut.low.z = low;
        cut.high.z = high;
        cut
    }

    /// Whether the box has `at` in it.
    pub(crate) fn has(&self, at: DVec3) -> bool {
        at.cmpge(self.low).all() && at.cmple(self.high).all()
    }
}

/// How a kind of thing looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindLook {
    pub shown: bool,
    /// The color of its markers.
    pub marker: [u8; 3],
    /// Laid over its models.
    pub tint: Paint,
}

impl Default for KindLook {
    /// Shown as it is, its markers gray.
    fn default() -> Self {
        Self {
            shown: true,
            marker: [200, 200, 200],
            tint: [0; 4],
        }
    }
}

/// How a thing stands to the month that is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum When {
    /// It stands since an earlier month.
    Before,
    /// This month brings it.
    New,
    /// This month changes it, and this is what it becomes.
    Changed,
    /// This month takes it out.
    Gone,
    /// This month changes it, and this is what it was.
    Replaced,
    /// A later month brings it.
    Later,
    /// An earlier month took it out or changed it.
    Past,
}

impl When {
    /// Every one, in the order [`Look::whens`] has them.
    pub const ALL: [Self; 7] = [
        Self::Before,
        Self::New,
        Self::Changed,
        Self::Gone,
        Self::Replaced,
        Self::Later,
        Self::Past,
    ];

    /// How something that stands from month `first` to `last`, and is `before` and `after` them
    /// what a [`crate::Thing`] says, stands to `month`.
    #[must_use]
    pub const fn of(month: u16, (first, last): (u16, u16), before: Edge, after: Edge) -> Self {
        if first > month {
            Self::Later
        } else if last >= month {
            match (first == month, before) {
                (false, _) | (true, Edge::Same) => Self::Before,
                (true, Edge::Nothing) => Self::New,
                (true, Edge::Otherwise) => Self::Changed,
            }
        } else {
            match (last + 1 == month, after) {
                (false, _) | (true, Edge::Same) => Self::Past,
                (true, Edge::Nothing) => Self::Gone,
                (true, Edge::Otherwise) => Self::Replaced,
            }
        }
    }

    /// Whether the thing doesn't stand in the month, and is drawn see-through if at all.
    #[must_use]
    pub const fn is_ghost(self) -> bool {
        matches!(self, Self::Gone | Self::Replaced | Self::Later | Self::Past)
    }
}

/// How things that stand to the month in one way look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WhenLook {
    pub shown: bool,
    /// Laid over the thing's model, and more strongly over its marker. A landblock whose things
    /// are one count takes the color of what is new, changed or gone there, if it has one.
    pub tint: Paint,
}

/// Which of the data files' own things are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Own {
    pub land: bool,
    /// The buildings of the land and their rooms.
    pub buildings: bool,
    /// Everything else the files stand on the land and in rooms.
    pub objects: bool,
    /// The plants and rocks that grow from the ground.
    pub growth: bool,
}

impl Default for Own {
    /// All of them.
    fn default() -> Self {
        Self {
            land: true,
            buildings: true,
            objects: true,
            growth: true,
        }
    }
}
