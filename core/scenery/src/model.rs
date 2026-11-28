//! What a scenery layer grows: its kinds, each a weighted choice of scenes, and the scenes, each
//! a list of members (objects, nested scenes and scatter groups) with their placement rules.
//!
//! Objects and scenes are named by plain ids: a world's own records, or whatever the layer's
//! source means by them. Nothing here names a game.

use dereth_primitives::Vec3;

/// A scenery kind: the scenes a lattice point of the kind may grow, each with its weight. The
/// point's scene hash picks one: the first whose running total passes the hash times the total,
/// else the last. A scene id of 0 grows nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneryKind {
    pub scenes: Vec<WeightedScene>,
}

/// One scene of a kind and its weight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeightedScene {
    pub scene: u32,
    pub frequency: f32,
}

/// A scene: its levels of detail (the first whose distance at the scenery distance preference is
/// positive is grown) and its decoration group, which places frills.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub levels: Vec<SceneLevel>,
    pub decoration: Option<Group>,
}

/// One level of a scene: its distances and its members, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneLevel {
    pub min_distance: f32,
    pub ideal_distance: f32,
    pub max_distance: f32,
    pub members: Vec<Member>,
}

/// A member of a scene or a group.
#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    /// An object placed where its parent stands, at its parent's scale.
    Object(u32),
    /// A nested scene, grown where its parent stands.
    Scene(u32),
    /// A scatter group, placed by its own rules about its parent.
    Group(Box<Group>),
}

/// Where a group's base height is measured from ([`Group::height_relative`]).
pub mod height {
    /// The ground under it.
    pub const LAND: u32 = 0;
    /// The water's surface; a group with no water under it is not placed.
    pub const WATER: u32 = 1;
    /// Its parent's frame: its offset's height is taken as it is.
    pub const FRAME: u32 = 9;
}

/// A scatter group: placed at a hashed spot about its parent, turned and scaled by hash, kept only
/// where its rules allow, then its members placed relative to it.
///
/// The bounds kinds ([`Group::above_dry_land_type`] and the others) are 0 to forbid, 1 for at
/// least the least, 2 for between the least and the most, anything else to allow.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// The offset's bounds, each axis lerped by its own hash.
    pub min_location: Vec3,
    pub max_location: Vec3,
    /// The heading's bounds, degrees clockwise from north.
    pub min_rotation: f32,
    pub max_rotation: f32,
    /// The chance it is placed at all.
    pub frequency: f32,
    pub min_scale: Vec3,
    pub max_scale: Vec3,
    /// What the water's depth is divided by, for the depth scale kinds.
    pub scale_depth: f32,
    /// The ground's normal height it accepts, the steepest bound first: `max_slope <= n.z <=
    /// min_slope`.
    pub min_slope: f32,
    pub max_slope: f32,
    /// Tilted onto the ground's plane.
    pub align: bool,
    /// Turned to face down the ground's slope.
    pub orient: bool,
    pub min_above_dry_land: f32,
    pub max_above_dry_land: f32,
    pub min_above_water: f32,
    pub max_above_water: f32,
    pub min_below_water: f32,
    pub max_below_water: f32,
    pub min_water_depth: f32,
    pub max_water_depth: f32,
    pub min_below_ground: f32,
    pub max_below_ground: f32,
    /// How far it keeps other placements away, and how far from it they must keep.
    pub clearance_radius: f32,
    /// The radius of ground whose slopes it checks (0 for none), and whether the radius scales.
    pub check_slope_radius: f32,
    pub scale_check_radius: bool,
    pub min_slope_in_radius: f32,
    pub max_slope_in_radius: f32,
    /// For an aligned group, how far each piece of ground in the radius may turn from its own
    /// heading, degrees.
    pub align_max_heading_offset: f32,
    /// The most objects it places (0 for no limit).
    pub max_objects: u32,
    pub scale_subobject_locations: bool,
    pub scale_subobject_sizes: bool,
    pub rotate_subobjects_for_location: bool,
    pub rotate_subobjects_for_orientation: bool,
    pub scale_clearance: bool,
    /// Placed without the road test or the clearance test.
    pub skip_position_check: bool,
    /// Its clearance is a sphere rather than a circle across the ground.
    pub radius_in_3d: bool,
    /// [`height`].
    pub height_relative: u32,
    /// How its scale is drawn and changed: 0 to 6 draw it between its bounds (0 each axis apart, 1
    /// x with y, 2 x with z, 3 y with z, 4 all together, 5 x and y apart and 6 together, both
    /// leaving z its parent's); 7 and 8 take the least bound; 5 to 7 then set its height (7 all
    /// three) to the water's depth over [`Group::scale_depth`]; 8 and 9 stretch it across the slope
    /// (9 its height too). Another kind with bounds that differ places nothing of its scene.
    pub scale_type: u32,
    pub above_dry_land_type: u32,
    pub above_water_type: u32,
    pub below_water_type: u32,
    pub water_depth_type: u32,
    pub below_ground_type: u32,
    pub members: Vec<Member>,
}
