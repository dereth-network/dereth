//! The editor: the runtime's application over the world's scratch overlay, the edit session, the
//! tools and panels, and the reload after each edit.
//!
//! **One frame.** The device events the window queued are read ([`EditorApp::read_input`]); the
//! camera flies or the body walks; the panels are built and answered; the tool of the mode acts
//! on the world under the pointer (select, move and turn with the handles, place a static, paint
//! the terrain, place a spawn); every edit is an operation of the session, and after one the
//! session writes the scratch overlay afresh, the store is laid over it again and the scene builds
//! the landblocks it reached again ([`EditorApp::reload`]); then the overlay is composed and the
//! runtime draws the frame. The scratch overlay is two folders that take turns
//! ([`lyceum_foundry::scratch`]): an edit writes only the records it reached, into the folder the
//! drawn store is not reading.
//!
//! **The modes.** Select picks statics, buildings, spawns and terrain vertices, and moves and
//! turns a selected static or spawn with its handles; Place puts the browser's model on the ground
//! (or on what is under the pointer), the browser showing each model's picture
//! ([`crate::thumbs`]) and name ([`lyceum_foundry::models`]); Terrain paints with the brush; Spawn
//! places the chosen weenie. **Dungeon mode** is the same tools inside one dungeon: its grid and its
//! floors from the south take the map's tab, and what is placed stands in the room under the pointer. A building the world
//! places, chosen in Place, is dropped whole: its rooms, doors and outdoor statics with it
//! ([`building_drop`]).

use dereth_assets::world::EnvCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_client_contract::actions::{movement, Action};
use dereth_client_runtime::app::{Platform, StartupError};
use dereth_client_runtime::config::Config;
use dereth_client_shell::gpu::Renderer;
use dereth_client_shell::present::ClientPresentation;
use dereth_input::host::HostEvent;
use dereth_input::keys::MouseButton;
use dereth_primitives::num::math;
use dereth_primitives::{DataId, Frame, Position, Vec3};
use lyceum_foundry::brush::Brush;
use lyceum_foundry::compile::{Field, StaticOrigin};
use lyceum_foundry::edit::{Fault, Op, Session, Touched, VertexSet, Weenie};
use lyceum_foundry::models::{Category, ModelNames, Placements, Tags};
use lyceum_foundry::pick::{self, Hit, Mask, Models, Ray};
use lyceum_foundry::scratch::Scratch;
use lyceum_foundry::script::{Action as Edit, StaticName};
use lyceum_foundry::source::{Height, Place, Rotation};

use crate::args::Args;
use crate::camera::{landblock_of, FlyCamera, Held, RuntimeCamera as _};
use crate::gizmo::{self, Change, Handle};
use crate::script::{Camera, Pointer, Step, WeenieChoice};
use crate::shell::EditorShell;
use crate::top_down::TopDown;
use crate::view::View;

#[path = "panels.rs"]
mod panels;

#[path = "form.rs"]
mod form;
pub use form::{quests_named, typing_key, weenie_label, FormEdit};

#[path = "embedded.rs"]
mod embedded;
pub use embedded::{screen_for, PlayCensus, PlayHost, SMALLEST_SCREEN};

#[path = "play.rs"]
mod play;
pub use play::{playtest_dir, LiveArgs, PlayInterface, PlayOptions};

#[path = "building_drop.rs"]
mod building_drop;
pub use building_drop::{building_name, DropGhost};

#[path = "dungeon.rs"]
mod dungeon;
pub use dungeon::{
    grouped as piece_groups_of, turned, Fit, Free, Game, Kit, Plan, PlanDoor, Target,
};

#[path = "dungeons.rs"]
mod dungeons;
pub use dungeons::{DungeonList, InDungeon, MapMark};

#[path = "flows.rs"]
mod flows;
pub use flows::{symbol_of, Flow};

#[path = "appears.rs"]
mod appears;
pub use appears::{Appears, PAGE as APPEARS_PAGE};

#[path = "collections.rs"]
mod collections;
#[path = "sums.rs"]
mod sums;
pub use collections::{
    decimal, draws as generator_draws, percents as generator_percents, rows_of as table_rows,
    totals as generator_totals, Draw, TableRow,
};

#[path = "kinds.rs"]
mod kinds;
pub use kinds::{Kind, Section};

#[path = "fields.rs"]
mod fields;
pub use fields::{field_key, shown as shown_fields, yes_no, Field as WeenieField, Page, FIELDS};

#[path = "fly.rs"]
mod fly;

#[path = "editor_tab.rs"]
mod editor_tab;
pub use editor_tab::{Owner, WeenieEditor};

#[path = "creator.rs"]
mod creator;
pub use creator::{Creator, NewKind};

#[path = "appearance.rs"]
mod appearance;
pub use appearance::{
    framing, Appearance, Drawn, LookPicker, SIDE as LOOK_SIDE, SPACE as LOOK_SPACE,
};

#[path = "motions.rs"]
mod motions;
pub use motions::{choices as motion_choices, stances, Ask, Choices, Stands};

#[path = "pickers.rs"]
mod pickers;
pub use pickers::{icon_list, Picker, Pickers, UsedIcon};

#[path = "definition.rs"]
mod definition;
pub use definition::{Definition, Drill};

#[path = "emotes.rs"]
mod emotes;

#[path = "conversation.rs"]
mod conversation;
pub use emotes::{chances as emote_chances, SetChance};

#[path = "findings.rs"]
mod findings;
pub use findings::{key_at_line, Finding};

#[path = "usages.rs"]
mod usages;

#[path = "generator.rs"]
mod generator;

#[path = "sets_off.rs"]
mod sets_off;
pub use sets_off::Links;

#[path = "layout.rs"]
mod layout;
pub use generator::shares as generator_shares;
pub use layout::{
    floor_label, floor_number, floor_of, floors_of, on_own_floor, opens_on, sill, Ghost, Layout,
    Lids, Lifted, PiecePlan,
};

pub use fly::{Collider, RADIUS as FLY_RADIUS};

#[path = "ghost.rs"]
mod ghost;

#[path = "decorate.rs"]
mod decorate;

#[path = "hierarchy.rs"]
mod hierarchy;

#[path = "nearby.rs"]
mod nearby;

#[path = "quests_tab.rs"]
mod quests_tab;

#[path = "loot_tab.rs"]
mod loot_tab;
#[path = "seen.rs"]
mod seen;

#[path = "content.rs"]
pub mod content;
#[path = "look_drag.rs"]
mod look_drag;
pub use crate::docks::Tab;
pub use loot_tab::{LootAction, LootTab};
pub use nearby::{Nearby, NearbyEntry, NearbyKind, NearbySort, REACH as NEARBY_REACH};
pub use panels::{saved_ago, unsaved_edits};
pub use quests_tab::{QuestAction, QuestsTab};

/// How far over the point clicked an AC2 kit's light stands in a room, in meters: where a lamp
/// would hang, not on the floor.
const AC2_LIGHT_LIFT: f32 = 3.0;
/// How high over the ground the camera is at least, where the editor puts it to look at something.
const OVER_GROUND: f32 = 6.0;

/// The runtime's application with the editor's front end in it.
pub type CoreApp = dereth_client_runtime::app::App<EditorShell>;

/// What a press in the world does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Select,
    Place,
    Terrain,
    Spawn,
}

impl Mode {
    /// The mode a script names.
    #[must_use]
    pub fn named(s: &str) -> Option<Self> {
        Some(match s {
            "select" => Self::Select,
            "place" => Self::Place,
            "terrain" => Self::Terrain,
            "spawn" => Self::Spawn,
            _ => return None,
        })
    }
}

/// The files `base` with the world's one import over them, or `base` itself with none (or more
/// than one, which a set of files can't hold, or one that will not open).
fn imported_store(
    base: &Arc<dereth_dat::RetailDatStore>,
    imports: &[PathBuf],
) -> Arc<dereth_dat::RetailDatStore> {
    let [one] = imports else {
        return Arc::clone(base);
    };
    let laid = dereth_dat::overlay::OverlayDir::new(one)
        .map_err(|e| e.to_string())
        .and_then(|dir| {
            let key = dir.world_key();
            base.as_ref()
                .clone()
                .with_overlay(&dir, key.as_deref())
                .map_err(|e| e.to_string())
        });
    match laid {
        Ok(store) => Arc::new(store),
        Err(e) => {
            tracing::warn!("{}: the pictures are drawn without it: {e}", one.display());
            Arc::clone(base)
        }
    }
}

/// Every model the world holds, by id: the base files' and those its imports and packs add (a
/// converted land's buildings and statics), each once.
/// The models the world's imports (a converted land) make: the setups and parts their portal
/// overlays hold.
fn import_models(imports: &[PathBuf]) -> BTreeSet<u32> {
    imports
        .iter()
        .filter_map(|i| dereth_dat::overlay::OverlayDir::new(i).ok())
        .filter_map(|o| o.open(dereth_dat::ModernDat::Portal).ok())
        .flat_map(|f| f.iter_ids().map(DataId::raw).collect::<Vec<_>>())
        .filter(|id| matches!(id >> 24, 0x01 | 0x02))
        .collect()
}

/// Whether weenie `w` (a pack's: `pack`) is the world's own rather than its library's: on a world
/// repository that numbers its own classes (`classes`), a class among them or a pack's named
/// weenie; elsewhere, a pack's.
#[must_use]
pub fn own_weenie(w: &Weenie, pack: bool, classes: Option<(u32, u32)>) -> bool {
    match (w, classes) {
        (Weenie::Class(c), Some((first, last))) => (first..=last).contains(c),
        _ => pack,
    }
}

/// What the checks find in the world whose overlay is in `dir`. What a month it starts from
/// (`begun`) has wrong is nobody's here, as long as the world leaves it as it is.
fn faults_of(session: &Session, dir: &Path, begun: bool) -> Result<Vec<Fault>, String> {
    let mut all = session.check(dir).map_err(|e| e.to_string())?;
    if begun {
        all.retain(|f| lyceum_foundry::validate::is_of_world(session.compiled(), &f.text));
    }
    Ok(all)
}

fn world_models(session: &Session) -> Vec<DataId> {
    let model = |id: &DataId| matches!(id.raw() >> 24, 0x01 | 0x02);
    let files = session.base().portal.iter_ids().filter(model);
    let mut all: BTreeSet<DataId> = files.filter(|id| session.has_record(*id)).collect();
    if let Some(r) = session
        .compiled()
        .records
        .get(&dereth_dat::ModernDat::Portal)
    {
        all.extend(r.keys().map(|&id| DataId(id)).filter(model));
    }
    all.into_iter().collect()
}

/// An edit that reached `touched` gathered into the write waiting (`queued`), with whether the
/// world is checked later, as the latest edit says: one write then reaches every edit made while
/// another went on.
fn gather(queued: &mut Option<(Touched, bool)>, touched: &Touched, checks_later: bool) {
    let (all, later) = queued.get_or_insert_with(Default::default);
    all.landblocks.extend(touched.landblocks.iter().copied());
    all.tiles.extend(touched.tiles.iter().copied());
    all.sql |= touched.sql;
    all.rows |= touched.rows;
    all.tables |= touched.tables;
    all.clothing.extend(&touched.clothing);
    *later = checks_later;
}

/// What is selected.
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    /// A static, by its place in its landblock's compiled statics record.
    Static {
        landblock: u16,
        index: usize,
    },
    Building {
        landblock: u16,
        index: usize,
    },
    /// A world grid vertex.
    Vertex {
        gx: u32,
        gy: u32,
    },
    /// A spawn, by the file that places it and its guid as the file writes it.
    Spawn {
        file: PathBuf,
        guid: String,
    },
    /// A static standing in an indoor cell, by its place among the cell's compiled statics.
    CellStatic {
        landblock: u16,
        cell: u16,
        index: usize,
    },
    /// An indoor cell: a building's room or a dungeon's.
    Cell {
        landblock: u16,
        cell: u16,
    },
}

impl Selection {
    /// The selection once the world holds `spawns`, each with the file that places it: a spawn is
    /// placed by another file once a pack's rows change it, or no longer do. `None` when it is gone.
    fn among(self, spawns: &[(PathBuf, String)]) -> Option<Self> {
        let Self::Spawn { file, guid } = &self else {
            return Some(self);
        };
        let its = || spawns.iter().filter(|(_, g)| g == guid);
        if its().any(|(f, _)| f == file) {
            return Some(self);
        }
        let (file, guid) = its().next()?.clone();
        Some(Self::Spawn { file, guid })
    }
}

/// What a drag on the handles moves.
#[derive(Debug, Clone, PartialEq)]
enum Dragged {
    Static {
        which: StaticOrigin,
    },
    Spawn {
        file: PathBuf,
        guid: String,
    },
    /// A building of the base: the spawns that go with it go too.
    Building {
        index: usize,
    },
    /// A static standing in an indoor cell.
    CellStatic {
        cell: u16,
        index: usize,
    },
}

/// A drag on a handle of the selected static or spawn.
#[derive(Debug, Clone)]
struct Drag {
    handle: Handle,
    /// The selection dragged, its landblock, and what the drag moves.
    selection: Selection,
    landblock: u16,
    what: Dragged,
    /// The pointer's ray when the drag began.
    from: Ray,
    /// The thing's frame when the drag began (landblock meters).
    start: Frame,
    /// The arrows' directions when the drag began.
    axes: [Vec3; 3],
    /// Whether the drag has made its first step of the history.
    stepped: bool,
    /// What the pointer asks of the drag now, and what the session holds of it.
    want: Option<Change>,
    applied: Option<Change>,
    /// The rest of the selection, each with its landblock and its frame when the drag began:
    /// moved and turned with it.
    group: Vec<(Selection, u16, Dragged, Frame)>,
}

/// Where a move of the selection puts it: the point under the pointer, or the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTo {
    Pointer,
    Camera,
}

/// Where a thing stands after a drag's change: its landblock meters, its height, its heading, and
/// whether it was turned.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Landed {
    at: Vec3,
    z: Height,
    heading: f32,
    turned: bool,
}

/// How far the pointer goes, in pixels, before a press in the world draws a box rather than
/// clicking.
const BOX_MIN: f32 = 6.0;

/// How many pictures a frame draws at most; the rest wait for the frames after.
const PICTURES_A_FRAME: u32 = 4;

/// How long a world's opening waits for the looks of its spawns; those that come later are drawn
/// as they come.
const LOOKS_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Each model's picture, as the panels' texture (kept for as long as the browser may show it).
#[derive(Default)]
struct Pictures(std::collections::HashMap<u32, egui::TextureHandle>);

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} picture(s)", self.0.len())
    }
}

/// The world map's place among the pictures: no model's or texture's id.
const MAP_PICTURE: u32 = u32::MAX;

/// The Jump skill the walking body jumps with: a trained character's.
const JUMP_SKILL: i32 = 200;

/// One frame's pointer and wheel, as the world's tools read them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Input {
    pub pointer: (f32, f32),
    /// The left button is held.
    pub down: bool,
    /// The left button went down this frame.
    pub pressed: bool,
    /// The left button came up this frame.
    pub released: bool,
    /// Wheel notches this frame, away from the player positive.
    pub wheel: f32,
}

/// The panels' state.
/// How a painting brush is put down: dabbed as the pointer moves, along a line between two
/// clicks (the road brush), or flooded from a click (the terrain brush).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Brush,
    Line,
    Fill,
}

impl Shape {
    /// Whether brush `b` can be put down this way.
    #[must_use]
    pub const fn fits(self, b: Brush) -> bool {
        match self {
            Self::Brush => true,
            Self::Line => matches!(b, Brush::Road(_)),
            Self::Fill => matches!(b, Brush::Terrain(_)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Panels {
    pub filter: String,
    pub brush: Brush,
    /// How the brush is put down, and a line's first end (world meters) while it waits for its
    /// second.
    pub shape: Shape,
    pub line_from: Option<(f32, f32)>,
    /// Whether the pack's outdoor statics and spawns follow the ground a brush moves.
    pub follow: bool,
    pub radius: f32,
    pub weenie: Option<Weenie>,
    /// The spawn browser's filter, and its category when it shows only one.
    pub weenie_filter: String,
    pub weenie_category: Option<Category>,
    /// What is being typed in the weenie form's fields, by field, until it is left.
    pub form_typing: BTreeMap<String, String>,
    pub message: String,
    /// The kinds of model the browser shows (every kind when none), its tag when it shows only
    /// one, and the tag being typed.
    pub kinds: BTreeSet<Category>,
    pub tag: Option<String>,
    /// Whether the model browser and the spawn browser show only the world's own: the models
    /// its land and packs make, and its own weenies, not the library's.
    pub own_models: bool,
    pub own_weenies: bool,
    pub new_tag: String,
    /// The terrain whose scenes the scene brush lists: the one under the brush, last it was
    /// over the world.
    pub scene_terrain: u16,
    /// How far the map is zoomed in: 1 fills its panel, the world's width along its longer side;
    /// and how far out it goes, as the panel was last drawn: the whole world in it.
    pub map_zoom: f32,
    pub map_min_zoom: f32,
    pub show_grid: bool,
    /// Whether each point of the world's scenery layer near the camera is drawn, colored by its
    /// kind.
    pub show_scenery: bool,
    /// Whether the map frames the world's land as the game's own map does, when the land does not
    /// fill it.
    pub map_crop: bool,
    pub show_bounds: bool,
    pub show_hints: bool,
    /// Whether the move handles point along the selection's own axes, or the world's.
    pub local_axes: bool,
    pub shelf: crate::browser_state::Shelf,
    /// The step the placement fields move by, in meters, and turn by, in degrees; the field
    /// being dragged and its value till it is let go; where each field (X, Y, Z, heading) was
    /// drawn last, with its minus and plus.
    pub step: f32,
    pub turn_step: f32,
    pub place_drag: Option<(usize, f32)>,
    pub place_rects: Vec<(usize, egui::Rect, egui::Rect, egui::Rect)>,
    /// What stands in the selected room, as its rows were drawn last.
    pub in_place: Vec<(Selection, egui::Rect)>,
    /// The spawn tool's New..., as drawn last.
    pub new_button: Option<egui::Rect>,
    /// The category dropdown of the model browser, and the brush's terrain or scene dropdown,
    /// as drawn last.
    pub category_combo: Option<egui::Rect>,
    pub brush_combo: Option<egui::Rect>,
    /// The category dropdown's rows while it is open, the filters' Clear, and the tags of a
    /// model's right-click menu while it is open, as drawn last.
    pub category_rows: Vec<(Option<Category>, egui::Rect)>,
    pub clear_filters: Option<egui::Rect>,
    pub tag_menu: Vec<(String, egui::Rect)>,
    /// The new tag's field of a model's right-click menu while it is open, as drawn last.
    pub tag_field: Option<egui::Rect>,
    /// The chosen building's layout, its furniture (a variant by its place in the layout's list,
    /// or none), how many quarter turns from its example it is dropped at, and for a house,
    /// whether it is one players can buy.
    pub building_layout: usize,
    pub building_furnishing: Option<usize>,
    /// The room card's Delete and the Duplicate of a selection, as drawn last.
    pub delete_room: Option<egui::Rect>,
    pub duplicate: Option<egui::Rect>,
    /// When the status bar's message stops being true: what it says goes then; the message as
    /// it was last seen.
    pub message_until: Until,
    pub message_seen: String,
    pub building_turns: u8,
    pub building_house: bool,
    /// The building card's dropdowns, the furniture's rows while that one is open, and its house
    /// check box, as drawn last.
    pub layout_combo: Option<egui::Rect>,
    pub furnishing_combo: Option<egui::Rect>,
    pub furnishing_rows: Vec<(Option<usize>, egui::Rect)>,
    pub house_box: Option<egui::Rect>,
    /// Whether the log's findings are unfolded.
    pub findings_open: bool,
    /// Each entry of a selected generator's list, as drawn last.
    pub spawn_rows: Vec<egui::Rect>,
    /// A selected portal's destination, as drawn last.
    pub destination_link: Option<egui::Rect>,
}

/// A selected generator's marks as drawn: where it is on screen and the radius it scatters
/// over (meters), the places its profiles make things at, and the instances it owns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GeneratorMarks {
    pub ring: Option<((f32, f32), f32)>,
    pub places: Vec<(f32, f32)>,
    pub children: Vec<(f32, f32)>,
}

/// When the status bar's message stops being true, and goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    /// At the next edit after this many.
    Edit(u64),
    /// Once the piece is set down, let go of, or its ghost fits where the pointer is: a refusal
    /// to set it there.
    Fits,
    /// Once the playtest is in the world, or stopped: its starting.
    Entered,
}

/// A weenie the spawn tool can place.
#[derive(Debug, Clone, PartialEq)]
pub struct WeenieEntry {
    pub weenie: Weenie,
    pub name: String,
    pub category: Category,
    /// Its weenie type, and whether it makes things (generator rows, or a most at once), when its
    /// SQL says.
    pub weenie_type: Option<u32>,
    pub generates: bool,
    /// The setup it is drawn with, and its icon, when its SQL says.
    pub setup: Option<u32>,
    pub icon: Option<u32>,
    /// The clothing table it is dressed in, when its SQL says.
    pub clothing_base: Option<u32>,
    /// Its motion table, sound table and base palette, when its SQL says.
    pub motion_table: Option<u32>,
    pub sound_table: Option<u32>,
    pub palette_base: Option<u32>,
    /// What becomes of it when whoever has it dies, when its SQL says (-2: it is destroyed).
    pub bonded: Option<i32>,
    /// Whether a player can keep it in a pack.
    pub keepable: bool,
    /// Whether it is a pack's own.
    pub pack: bool,
    /// Its name, its symbol or class id, and its category, in lower case: what the filter reads.
    words: String,
}

impl WeenieEntry {
    fn new(weenie: Weenie, f: &lyceum_foundry::sql_ids::WeenieFacts, pack: bool) -> Self {
        let category = Category::of_weenie(f);
        let name = f
            .name
            .as_deref()
            .map(str::trim)
            .map(str::to_owned)
            .unwrap_or_else(|| match &weenie {
                Weenie::Symbol(s) => s.rsplit(':').next().unwrap_or(s).to_owned(),
                Weenie::Class(c) => format!("class {c}"),
            });
        let id = match &weenie {
            Weenie::Symbol(s) => s.clone(),
            Weenie::Class(c) => c.to_string(),
        };
        let words = format!("{name} {id} {}", category.name()).to_lowercase();
        Self {
            weenie,
            name,
            category,
            weenie_type: f.kind,
            generates: f.generates,
            setup: f.setup,
            icon: f.icon,
            clothing_base: f.clothing_base,
            motion_table: f.motion_table,
            sound_table: f.sound_table,
            palette_base: f.palette_base,
            bonded: f.bonded,
            keepable: character_gear::keepable(f),
            pack,
            words,
        }
    }

    /// Whether the entry answers the filter `f` (lower case): its name, its symbol or class id,
    /// or its category holds it.
    #[must_use]
    pub fn matches(&self, f: &str) -> bool {
        f.is_empty() || self.words.contains(f)
    }
}

/// A vertex the brush covers, as drawn: the world vertex, whether a dab changes it, and where it is
/// on screen.
pub type VertexMark = ((u32, u32), bool, (f32, f32));

/// The work of the frame drawn last: how long the panels (with the input and the tools) and the
/// world took, and how much each did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Work {
    pub ui_ms: f32,
    pub world_ms: f32,
    /// The panels' triangles' corners, as drawn over the world.
    pub overlay_vertices: usize,
    /// The device's draws, the world's and the panels'.
    pub draw_calls: u64,
    /// Reads of a landblock's indoor cells.
    pub cells_read: u64,
    pub picks: u64,
}

/// What the editor did, for the tests and the status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub edits: u64,
    pub reloads: u64,
    /// Landblocks built again after an edit.
    pub blocks_reread: u64,
    pub picks: u64,
    /// Records the edits put into or took out of the scratch overlay, and whole writes of it.
    pub records_written: u64,
    pub whole_writes: u64,
    /// Model pictures shown in the browser.
    pub pictures: u64,
    /// Times the Nearby list was gathered.
    pub nearby_gathers: u64,
    /// Times a landblock's rooms were read to find the room the camera is in.
    pub room_reads: u64,
    /// Times the world was checked.
    pub checks: u64,
    /// Times the world's dungeons were looked for on the frame.
    pub dungeon_scans: u64,
    /// Times where a weenie appears was gathered.
    pub appears_gathers: u64,
}

/// A write of the scratch overlay going on off the frame: what it was for.
#[derive(Debug)]
struct InFlight {
    thread: std::thread::JoinHandle<
        Result<lyceum_foundry::scratch::Done, lyceum_foundry::error::Error>,
    >,
    touched: Touched,
    checks_later: bool,
}

/// The editor.
#[derive(Debug)]
pub struct EditorApp {
    pub core: CoreApp,
    pub shell: EditorShell,
    pub session: Session,
    scratch: Scratch,
    pub camera: FlyCamera,
    pub walking: bool,
    /// Whether the flying camera meets the ground, walls and things, sliding along them
    /// ([`Collider`]).
    pub collide: bool,
    /// The physics world it is swept through, once it has flown.
    pub collider: Option<Collider>,
    pub mode: Mode,
    /// What is selected: the one the handles and the inspector show, and the rest of a selection
    /// of several statics and spawns.
    pub selection: Option<Selection>,
    pub also: Vec<Selection>,
    /// Where a press in the world began, until it ends as a click or a box.
    pub box_from: Option<(f32, f32)>,
    drag: Option<Drag>,
    /// A brush stroke in progress, which the next dab joins; whether a dab is being made now,
    /// and whether the world is to be checked when the stroke ends.
    stroke: bool,
    /// How many of the pack's statics and spawns the stroke's dabs moved with the ground.
    stroke_moved: usize,
    dabbing: bool,
    checks_due: bool,
    /// The scratch overlay's write going on off the frame, and whether writes go off it: in a
    /// window, where the frame never waits on one; off screen, where each is done before the next
    /// step, they do not.
    writing: Option<InFlight>,
    /// What the edits made while a write went on reached, written once it is done: one write for
    /// them all, however many a stroke makes meanwhile; and whether the world is checked later.
    queued: Option<(Touched, bool)>,
    pub write_off_frame: bool,
    pub models: Models,
    /// The model the place tool places.
    pub model: Option<DataId>,
    all_models: Vec<DataId>,
    /// The models the world's imports make ([`import_models`]).
    import_models: BTreeSet<u32>,
    /// How many of them each category holds, as the model names last said.
    model_counts: BTreeMap<Category, usize>,
    /// What each model is called, for the browser.
    pub names: ModelNames,
    /// Where the data files place each model, once gathered, and the gathering while it runs.
    placements: Option<Placements>,
    /// The world from above, once drawn, with every edit in it (its texture is among the
    /// pictures); where the map tab drew it last, and the part of it (in map pixels) it showed.
    pub world_map: Option<lyceum_foundry::map::WorldMap>,
    /// Where on the map the world's land lies, when it has land.
    pub map_land: Option<lyceum_foundry::map::LandBounds>,
    pub map_rect: Option<egui::Rect>,
    /// The map tab's whole panel, the map drawn in its middle.
    pub map_panel: Option<egui::Rect>,
    pub map_view: egui::Rect,
    /// Each terrain type's color on the map: its texture's mean.
    terrain_colors: Vec<[u8; 3]>,
    /// The landblock the server's spawns were last shown around, and how many landblocks
    /// either side are shown.
    shown_around: Option<u16>,
    radius: u32,
    catalog: Option<crate::catalog::Catalog>,
    /// What names the town a landblock is in: the world's own places, else the game's map's.
    pub towns: crate::catalog::Towns,
    /// The Map tab's Go to box, and the world's camera bookmarks.
    pub goto: goto::GotoView,
    fetching: Option<crate::database::Fetch>,
    /// The tags the user gives models, kept beside the world.
    pub tags: Tags,
    pub browser_state: crate::browser_state::BrowserState,
    browser_path: Option<PathBuf>,
    /// The view from straight above, while it is shown.
    pub top_down: Option<TopDown>,
    pub hierarchy_rects: Vec<(Selection, egui::Rect)>,
    /// The top bar's Play (or Stop) button and its menu's arrow, each tool's button and the
    /// settings' button, as last drawn.
    pub play_button: Option<egui::Rect>,
    pub play_menu_button: Option<egui::Rect>,
    pub tool_rects: Vec<(Mode, egui::Rect)>,
    pub settings_button: Option<egui::Rect>,
    /// Whether the settings menu was open at the last pass: its button is lit only then.
    pub settings_open: bool,
    /// The World data menu's button, as laid out last: `None` while the menu is hidden.
    pub world_data_button: Option<egui::Rect>,
    /// Whether the World data menu offers rows and rules ([`panels::rows_switch`]).
    pub show_rows: bool,
    /// The names the world's land gives its grounds, read once ([`lyceum_foundry::land::ground_names`]).
    ground_names: std::cell::OnceCell<BTreeMap<u16, String>>,
    /// The history's place and the clock when the world was last saved.
    pub saved: Option<(usize, f64)>,
    /// Whether it is asked which is kept of the files another program changed too
    /// ([`Self::which_is_kept_question`]).
    pub asks_which: bool,
    /// The window was to close with something not saved: what is done with it is asked
    /// ([`Self::close_question`]); once that is settled, it closes.
    pub asks_close: bool,
    leaves: bool,
    /// What Edit Content does in the place of the forms here.
    pub content: content::Content,
    /// That question's answers as they are drawn, by their texts' keys.
    pub which_rects: Vec<(&'static str, egui::Rect)>,
    pub close_rects: Vec<(&'static str, egui::Rect)>,
    /// Every message the status bar has shown, the newest last, and the last one logged.
    pub log: Vec<String>,
    log_last: String,
    /// The browser's pictures: opened when first shown, with the folder they are kept in.
    thumbs: Option<crate::thumbs::Worker>,
    thumbs_root: PathBuf,
    /// The files the pictures are drawn from: the player's with the world's import over them (a
    /// converted land's models and pictures), without the packs' changes.
    base_store: Arc<dereth_dat::RetailDatStore>,
    /// What asks the server's tools what each weenie looks like.
    dresser: Arc<lyceum_foundry::dresser::Dresser>,
    /// Each model's picture, as the panels' texture.
    pictures: Pictures,
    /// The icons the weenie editor's Icon picker shows, read off the frame.
    icons: pickers::Icons,
    /// The weenie editor's preview of its weenie's look, and its clothing, color and shade
    /// pickers.
    pub appearance: Appearance,
    /// The panels, and their docked layout (taken out while the panels are drawn).
    gui: crate::gui::Gui,
    dock: Option<egui_dock::DockState<Tab>>,
    dungeon_dock: Option<egui_dock::DockState<Tab>>,
    /// The floating windows taken out of a layout while a playtest shows in the world view, each
    /// with whether it is the dungeon mode's layout's.
    hidden_windows: Vec<(bool, crate::docks::Hidden)>,
    /// The default layout outdoors, not yet fitted to the map: its upper right part is made as
    /// tall as the map is wide once it is laid out.
    fit_map: bool,
    /// The Tool tab's body, as laid out last.
    tool_body: Option<egui::Rect>,
    /// Where the layouts are kept, in the editor's settings folder.
    layout_file: Option<PathBuf>,
    /// Where each of the checks' findings is listed on screen, as last drawn.
    pub fault_rects: Vec<egui::Rect>,
    /// The world tab's rectangle, as last drawn.
    pub world_rect: Option<egui::Rect>,
    /// The Nearby list: what stands round the camera.
    pub nearby: Nearby,
    /// The Quests tab.
    pub quests: QuestsTab,
    /// The Loot tab.
    pub loot: LootTab,
    /// The talk being tried over a weenie's emotes.
    pub trying: conversation::Trying,
    /// The dungeon list.
    pub dungeon_list: DungeonList,
    /// Dungeon mode: the dungeon being edited, and where the camera was before going in.
    pub dungeon: Option<InDungeon>,
    /// The landblock whose rooms the camera is looked for in first: the dungeon gone into, or the
    /// room gone to. Most of a dungeon's rooms lie outside its landblock's square.
    pub dungeon_block: Option<u16>,
    /// Whether the camera is in a room of that dungeon, as last looked.
    pub in_dungeon: bool,
    /// The rooms of the landblocks the flying camera was last looked for in (the dungeon's and the
    /// one it is over), for which one it is in: read again after every edit.
    rooms: Vec<(u16, Vec<lyceum_foundry::walk::CellShape>)>,
    /// Where the browser drew each model's picture, and its favorite star, as last drawn.
    pub picture_rects: Vec<(DataId, egui::Rect)>,
    pub picture_stars: Vec<(DataId, egui::Rect)>,
    /// The vertices the brush covers, as drawn last.
    pub vertex_marks: Vec<VertexMark>,
    /// Every weenie the spawn tool can place: the packs' and the server's.
    pub weenies: Vec<WeenieEntry>,
    /// Each weenie's place in [`Self::weenies`].
    weenie_at: std::collections::HashMap<Weenie, usize>,
    /// The server's names for the forms, when given; the server SQL its weenies were read from;
    /// the spell table's names, read the first time a form names a spell.
    pub schema: Option<lyceum_foundry::content::Schema>,
    pub server_sql: Option<PathBuf>,
    spells: Option<BTreeMap<u32, String>>,
    /// Each spawn's landblock and setup as last drawn, so a change of a weenie's SQL redraws
    /// what it changes.
    looks: Looks,
    /// Where each field of the weenie form was drawn last, by its key.
    pub form_fields: Vec<(String, egui::Rect)>,
    /// The weenie editor, and the Definition pane.
    pub editor: WeenieEditor,
    pub definition: Definition,
    /// Where each weenie's cell is in the spawn browser, as drawn last.
    pub weenie_rects: Vec<(Weenie, egui::Rect)>,
    /// Where each terrain type's picture is in the terrain brush's list, and each scene value's
    /// row in the scene brush's, as drawn last.
    pub terrain_rects: Vec<(u16, egui::Rect)>,
    pub scene_rects: Vec<(u16, egui::Rect)>,
    /// Where each brush's button was drawn last.
    pub brush_rects: Vec<(Brush, egui::Rect)>,
    /// A selected generator's marks, as drawn last.
    pub generator_marks: GeneratorMarks,
    /// What the selected spawn sets off and what sets it off: picked, and drawn.
    pub links: Links,
    /// The projection the marks on the world were drawn with last.
    pub marks_view: Option<View>,
    /// What each terrain's scenes grow, read the first time the scene brush shows it.
    scenes: BTreeMap<u16, Vec<Vec<DataId>>>,
    input: Input,
    held: Held,
    /// Where the pointer was last as the right button turns the camera, and the window's hold on
    /// the pointer meanwhile.
    look: Option<(f32, f32)>,
    look_drag: look_drag::LookDrag,
    ctrl: bool,
    /// The flying camera's keys (Shift among them); and whether the body is walking because
    /// Shift is held.
    keys: crate::camera::FlyKeys,
    shift_walking: bool,
    /// Device events a script queued for the frames to come, one batch a frame.
    later: std::collections::VecDeque<Vec<HostEvent>>,
    last_time: Option<f64>,
    pub panels: Panels,
    pub faults: Vec<Fault>,
    pub stats: Stats,
    /// The work of the frame drawn last.
    pub work: Work,
    /// Each landblock's indoor cells as read since the world last changed.
    cell_cache: std::cell::RefCell<BTreeMap<u16, std::rc::Rc<BTreeMap<u16, EnvCell>>>>,
    /// The editor's own world: where its parts are, the server while it starts and once it is
    /// up, whether an edit waits to reach it, how far its log is read, and a client playing it.
    live_args: LiveArgs,
    starting: Option<crate::live::Starting>,
    live: Option<crate::live::Live>,
    live_dirty: bool,
    live_read: usize,
    playing: Option<embedded::Embedded>,
    /// A playtest asked for, waiting for the world to be ready for it.
    waiting_play: Option<play::WaitingPlay>,
    /// The month played, of a world that starts from another's.
    month_play: Option<month_play::MonthPlay>,
    /// The folders with the game's data files that the command line named.
    data_folders: Vec<PathBuf>,
    /// The places other windows ask this one to show.
    asked: Option<std::sync::mpsc::Receiver<lyceum_desk::Land>>,
    /// The panels' scale: where it is kept, and when its change stops being shown.
    ui_scale_file: Option<PathBuf>,
    ui_scale_note: u32,
    /// How the playtest client starts (the Play options), kept in its own settings.
    pub play_options: play::PlayOptions,
    /// GDLE's own quests.json, as a script names it, which an export for GDLE merges the
    /// world's quests into; empty for none.
    pub gdle_quests: String,
    pub characters: crate::characters::Characters,
    /// The Rows tab: a world repository's rows, read only.
    pub rows: rows_tab::RowsView,
    /// The History tab: the session's steps, to jump to and name.
    pub history: history_tab::HistoryView,
    /// The terrain tool's stamps.
    pub stamps: stamps::StampView,
    /// The terrain tool's heightmap range.
    pub heightmaps: heightmaps::HeightmapView,
    /// The Rules tab: a world repository's rules at the layer edits go into.
    pub rules: rules_tab::RulesView,
    /// The Starting Areas tab: the character-creation table's starting areas.
    pub areas: areas_tab::AreasView,
    /// The Tables tab: the game's tables.
    pub tables: tables_tab::TablesView,
    pub pull: pull_dungeon::PullView,
    /// Whether the world itself is a world repository, opened at its newest layer.
    pub repo_world: bool,
    /// Its check going on after a save, and what the last one found.
    repo_checking: Option<repo_check::Checking>,
    repo_found: Option<repo_check::Checked>,
    character_work: Option<characters_tab::Work>,
    /// Frames counted while the Characters tab shows, for when the creatures round the camera
    /// are gathered again.
    place_ticks: u64,
    /// Every word the editor shows, read from the creator's file and again when it changes.
    pub text: crate::text::Text,
    /// The world being written out for a server, off the frame loop: the server, and where it
    /// went or why not.
    export: Option<(
        lyceum_foundry::export::Target,
        std::sync::mpsc::Receiver<Result<String, String>>,
    )>,
    /// The dungeon kit's browser and its choices.
    pub kit: Kit,
    /// The server's classes the forms show, read from its database as they are asked for.
    server_classes: form::ServerClasses,
    /// The dungeon laid out from above: the plan view and its ghost.
    pub layout: Layout,
    /// The field of view the world view is drawn with, in degrees, as last set.
    field_of_view: f32,
    /// The flying speeds indoors and outdoors, each kept apart.
    pub speeds: crate::camera::Speeds,
    /// This frame's window events and seconds for the camera's step, and what it read from them.
    frame_input: panels::FrameInput,
    /// The camera as last handed to the world.
    given_camera: Option<FlyCamera>,
    /// The chosen building's ghost under the pointer, as last worked out; each model's edges as
    /// a ghost draws them; and the words beside the ghost, where they were drawn last.
    ghost: Option<DropGhost>,
    ghost_edges: building_drop::GhostEdges,
    pub ghost_note: Option<(egui::Rect, Vec<String>)>,
    /// The dungeon piece's ghost as the world view draws it.
    pub ghost_draw: ghost::GhostDraw,
    /// The world's file, where it is left is kept beside; and the window's place and size as last
    /// seen, kept when the editor closes.
    world_path: PathBuf,
    window_seen: Option<(i32, i32, u32, u32)>,
}

/// The folder holding the files of `era`, which the world is built on, among the folders `cfg`
/// names: the files from before Throne of Destiny where the client finds them (its classic
/// folder, or beside the later files), the later files in its data folder.
fn world_dats(cfg: &Config, era: dereth_primitives::EraId) -> PathBuf {
    match era.container_era() {
        dereth_dat::ContainerEra::Classic => dereth_client_runtime::assets::classic_set_dir(
            &cfg.dat_dir,
            cfg.classic_dat_dir.as_deref(),
        )
        .unwrap_or_else(|| cfg.dat_dir.clone()),
        dereth_dat::ContainerEra::Modern => cfg.dat_dir.clone(),
    }
}

/// The landblock a world opens at: the one `asked` for, else where a world repository's characters
/// start, else the first its packs edit, else `otherwise`.
fn opening_landblock(
    asked: Option<u16>,
    starts_at: Option<u16>,
    edited: Option<u16>,
    otherwise: u16,
) -> u16 {
    asked.or(starts_at).or(edited).unwrap_or(otherwise)
}

/// A landblock's coordinates in the window's terms.
fn block_xy(lb: u16) -> (i32, i32) {
    (i32::from(lb >> 8), i32::from(lb & 0xFF))
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

/// What a person is told of a start that failed. What the graphics card's driver said goes to the log.
fn said(e: &StartupError) -> String {
    let Some(cause) = e.cause() else {
        return e.to_string();
    };
    tracing::error!("no graphics device: {cause}");
    "Lyceum needs a graphics card and found none it can use. Updating the graphics driver may help."
        .to_owned()
}

/// The device the editor draws on: the backend asked for (the default otherwise), on the
/// machine's own graphics card whether or not there is a window. `handles` are the raw handles of
/// the editor's window; `None` without one.
fn device(
    handles: Option<dereth_render::device::WindowHandles>,
    w: u32,
    h: u32,
    cfg: &Config,
) -> Result<Box<dyn ClientPresentation>, StartupError> {
    use dereth_render::device::{Backend, DeviceConfig, Gpu};
    let fallback = Backend::default_backend().ok_or_else(|| StartupError::Device {
        cause: "this build has no graphics backend".into(),
    })?;
    let backend = cfg.renderer.map_or(fallback, Backend::from);
    let device_cfg = DeviceConfig {
        width: w,
        height: h,
        force_software: false,
        ..DeviceConfig::default()
    };
    let gpu = Gpu::new_on(backend, handles, &device_cfg).map_err(|e| StartupError::Device {
        cause: format!("graphics engine: {e}"),
    })?;
    let scene =
        dereth_scene::gpu::SceneRenderer::on_device(gpu).map_err(|e| StartupError::Device {
            cause: format!("graphics engine: {e}"),
        })?;
    if scene.software() {
        return Err(StartupError::Device {
            cause: "the device is a software rasterizer; the editor draws on a graphics card"
                .into(),
        });
    }
    tracing::info!(
        "graphics backend {} on {}",
        backend.name(),
        scene.adapter_name()
    );
    Ok(Box::new(Renderer::around(scene)))
}

impl EditorApp {
    /// Open the world `args` names over the data files `cfg` names (the client's configuration
    /// for the runtime under the editor, from [`Args::runtime_argv`]), and draw it.
    ///
    /// # Errors
    /// The world, the data files or the device, with the reason.
    pub fn open(args: &Args, mut cfg: Config) -> Result<Self, String> {
        // The editor's own settings folder, when it has one (a script's run has none).
        let cfg_settings = cfg
            .preferences_file
            .parent()
            .filter(|_| !cfg.preferences_file.as_os_str().is_empty())
            .map(Path::to_path_buf);
        let text = match &args.text {
            Some(p) => crate::text::Text::open(p),
            // Beside the editor's settings; a run with none (a script's) has the built-in text.
            None => cfg
                .preferences_file
                .parent()
                .filter(|_| !cfg.preferences_file.as_os_str().is_empty())
                .map_or_else(crate::text::Text::built_in, |d| {
                    crate::text::Text::open(&d.join(crate::text::FILE_NAME))
                }),
        };
        let browser_file = crate::world_home::world_home(&args.world).join(".lyceum-browser.toml");
        let (browser_state, browser_path, browser_problem) =
            match crate::browser_state::BrowserState::read(&browser_file) {
                Ok(state) => (state, Some(browser_file), String::new()),
                Err(e) => (crate::browser_state::BrowserState::default(), None, e),
            };
        let ac2 = args
            .ac2
            .as_deref()
            .map(lyceum_foundry::ac2_kit::open)
            .transpose()?;
        // A world repository is the world of its layers' packs over its land, edited at its
        // newest layer; any other world file is Lyceum's own.
        let out = crate::world_home::world_home(&args.world).join("build");
        let begun = match lyceum_foundry::repo_world::is_repository(&args.world) {
            true => lyceum_foundry::repo_world::begun_world(
                &args.world,
                (args.era.unwrap_or_default(), args.on.as_deref()),
                &out,
            )?,
            false => None,
        };
        let repo_world = begun.is_none() && lyceum_foundry::repo_world::is_repository(&args.world);
        let mut starts_at = None;
        let mut session = if let Some(begun) = begun {
            let dats = world_dats(&cfg, begun.world.era);
            Session::open_begun(begun, &dats, args.pack.as_deref())
        } else if repo_world {
            let repo = lyceum_foundry::repo::Repo::open(&args.world)?;
            starts_at = lyceum_foundry::repo_world::start_landblock(&repo);
            let land = args
                .on
                .clone()
                .or_else(|| crate::world_home::remembered_land(&args.world));
            lyceum_foundry::repo_world::check_lock(&repo, land.as_deref())?;
            let world = lyceum_foundry::repo_world::world_of(
                &repo,
                repo.shown_layers() - 1,
                land.as_deref(),
                &out,
            )?;
            lyceum_foundry::repo_world::check_inputs(
                &repo,
                &world_dats(&cfg, dereth_primitives::EraId::Eor),
            )?;
            if let Some(l) = &land {
                crate::world_home::remember_land(&args.world, l);
            }
            Session::open_world(
                world,
                &world_dats(&cfg, dereth_primitives::EraId::Eor),
                args.pack.as_deref(),
                ac2,
            )
        } else {
            Session::open_with(
                &args.world,
                &world_dats(&cfg, args.world_era()),
                args.pack.as_deref(),
                ac2,
            )
        }
        .map_err(|e| e.to_string())?;
        let world_files = (
            session.base().dir.clone(),
            session.base().era,
            session.world().imports.clone(),
            session.is_begun(),
        );
        if let Some(w) = &args.weenies {
            let text = std::fs::read_to_string(w).map_err(|e| format!("{}: {e}", w.display()))?;
            session.learn_weenies(&text);
        }
        let edited = session
            .packs()
            .iter()
            .flat_map(|p| p.edits.iter().map(|e| e.landblock))
            .next();
        let landblock = opening_landblock(args.landblock, starts_at, edited, cfg.landblock);
        cfg.landblock = landblock;
        cfg.width = args.size.0;
        cfg.height = args.size.1;
        // The files as the player has them; the runtime lays the overlay over them, and again
        // after every edit.
        let base_cfg = Config {
            overlay_dat_dir: None,
            connect: false,
            ..cfg.clone()
        };
        let base = Arc::new(
            dereth_client_runtime::assets::open_store(&base_cfg).map_err(|e| e.cause.clone())?,
        );
        let base_store = imported_store(&base, &session.world().imports);
        let dresser = Arc::new(lyceum_foundry::dresser::Dresser::new(crate::live::program(
            args.empyrean.as_deref(),
            "empyrean-import",
        )));
        session.draw_from(Arc::clone(&base_store), Arc::clone(&dresser));
        session.settle_looks(LOOKS_WAIT);
        let scratch_root = session.world().out.join(".editor");
        let _ = std::fs::remove_dir_all(&scratch_root);
        let (scratch, first) =
            Scratch::create(&scratch_root, &session).map_err(|e| e.to_string())?;
        let first = first.dir;
        cfg.overlay_dat_dir = Some(first.clone());
        let mut shell = EditorShell::default();
        let events = std::rc::Rc::clone(&shell.events);
        let headless = cfg.headless;
        let (w, h) = args.size;
        // The raw handles of the editor's window, carried from its opening to the device.
        let render_handles = std::cell::Cell::new(None);
        let mut core = CoreApp::bring_up_with_store(
            cfg,
            Some(base),
            |cfg| {
                if headless {
                    Ok(Platform::headless(w, h))
                } else {
                    dereth_desktop::launch::open_platform::<crate::Lyceum>(cfg, events).map(
                        |opened| {
                            render_handles.set(opened.render_handles);
                            opened.platform
                        },
                    )
                }
            },
            |_window, client_w, client_h, cfg| {
                device(render_handles.take(), client_w, client_h, cfg)
            },
        )
        .map_err(|e| said(&e))?;
        core.start_shell(&mut shell).map_err(|e| e.to_string())?;
        // Always day and no weather: a world is edited in a clear light, and a scripted run's
        // frames do not depend on the rain.
        {
            use dereth_client_model::player::option;
            let options = &mut core.objects.world.player_system.options;
            options.set(option::PERSISTENT_AT_DAY, true);
            options.set(option::DISABLE_MOST_WEATHER_EFFECTS, true);
            // The body runs, as a character does by default; Shift walks it.
            options.set(option::TOGGLE_RUN, true);
        }
        if let Some(r) = core.present.as_any_mut().downcast_mut::<Renderer>() {
            r.dress_models(session.worn_by_models());
        }
        let scene = core.cfg.scene_config();
        core.load_static_scene(scene).map_err(|e| e.to_string())?;
        let block = core
            .world
            .as_ref()
            .and_then(dereth_client_runtime::world_state::WorldState::viewer_block)
            .unwrap_or_else(|| block_xy(landblock));
        let camera = core
            .world
            .as_ref()
            .map_or(FlyCamera::new(Vec3::ZERO, 0.0, 0.0), |w| {
                FlyCamera::from_free(&w.camera, block, 3)
            });
        let all_models = world_models(&session);
        let import_models = import_models(&session.world().imports);
        let thumbs_root = args
            .thumbnails
            .clone()
            .unwrap_or_else(crate::thumbs::default_root);
        let schema = read_schema(args, &thumbs_root)?;
        session.set_schema(schema.clone());
        let faults = faults_of(&session, &first, crate::begun::is_begun(&args.world))?;
        // What each model is, gathered on a thread of its own; the server database in the
        // user's cache is read there too, when the command line named no SQL.
        let database = args
            .weenies
            .is_none()
            .then(|| {
                args.server_database
                    .then(|| crate::catalog::server_database(session.world().era))
            })
            .flatten()
            .flatten();
        if let Some(d) = &database {
            tracing::info!("the model browser names models by {}", d.display());
        }
        // What stands in a world that starts from a month of another is for its months to say.
        let (database, months) = match dereth_pack::begun::from_of(
            &std::fs::read_to_string(&args.world).unwrap_or_default(),
        ) {
            None => (database, None),
            Some(_) => {
                let pack = &session.packs()[session.target()];
                let import = crate::live::program(args.empyrean.as_deref(), "empyrean-import");
                let months =
                    import
                        .zip(schema.clone())
                        .map(|(import, names)| crate::catalog::Months {
                            world: args.world.clone(),
                            kept: crate::world_home::kept(&args.world),
                            import,
                            names,
                            pack: (pack.name.clone(), pack.dir.clone()),
                        });
                (None, months)
            }
        };
        // A script's run reads them once: what it draws doesn't hang on when a file is saved.
        let months = months.map(|m| crate::catalog::Reader::new(move || m.read()));
        let follows = months.clone().filter(|_| !args.headless);
        let follows = follows.map(|m| (m, content::rows_of(&args.world)));
        let terrain_colors = session
            .region()
            .map(|r| terrain_colors(&base_store, r))
            .unwrap_or_default();
        let towns = crate::catalog::Towns::of_imports(&session.world().imports);
        let catalog = crate::catalog::Catalog::start(
            world_files,
            session.region().cloned(),
            (database, months),
            args.weenies.clone(),
            thumbs_root.clone(),
            terrain_colors.clone(),
        );
        let tags = Tags::read(&args.world)?;
        let mut characters = crate::characters::Characters::open(&args.world, |class| {
            session
                .compiled()
                .lock
                .of(lyceum_foundry::symbol::Kind::Wcid)
                .find(|(_, id)| *id == class)
                .map(|(s, _)| s.to_owned())
        });
        for line in &characters.upgraded {
            tracing::info!("{line}");
        }
        characters.tables = crate::characters::OwnedTables::read(session.base()).ok();
        characters.archetypes_dir = cfg_settings.as_ref().map(|d| d.join("archetypes"));
        characters.read_own();
        // The window's hold on the pointer while the right button turns the camera; a headless
        // run's holds nothing.
        let look_drag = look_drag::LookDrag::new(dereth_desktop::cursor::desktop_pointer(
            core.window.raw_handle(),
        ));
        let mut app = Self {
            core,
            shell,
            session,
            scratch,
            camera,
            walking: false,
            collide: true,
            collider: None,
            mode: Mode::Select,
            selection: None,
            also: Vec::new(),
            box_from: None,
            drag: None,
            stroke: false,
            stroke_moved: 0,
            dabbing: false,
            writing: None,
            queued: None,
            write_off_frame: !args.headless,
            checks_due: false,
            models: Models::default(),
            model: None,
            all_models,
            import_models,
            names: ModelNames::default(),
            model_counts: BTreeMap::new(),
            placements: None,
            world_map: None,
            map_land: None,
            map_rect: None,
            map_panel: None,
            map_view: egui::Rect::NOTHING,
            terrain_colors,
            shown_around: None,
            radius: args.radius,
            catalog: Some(catalog),
            towns,
            goto: goto::GotoView::of_world(&args.world),
            browser_state,
            browser_path,
            top_down: None,
            hierarchy_rects: Vec::new(),
            play_button: None,
            tool_rects: Vec::new(),
            settings_button: None,
            play_menu_button: None,
            settings_open: false,
            world_data_button: None,
            show_rows: panels::rows_switch(|n| std::env::var_os(n)),
            ground_names: std::cell::OnceCell::new(),
            saved: None,
            asks_which: false,
            asks_close: false,
            leaves: false,
            content: content::Content::of(&args.world, cfg_settings.as_deref())
                .keeping(args.keep.clone())
                .following(follows),
            which_rects: Vec::new(),
            close_rects: Vec::new(),
            log: Vec::new(),
            log_last: String::new(),
            fetching: None,
            tags,
            thumbs: None,
            thumbs_root,
            base_store,
            dresser,
            pictures: Pictures::default(),
            icons: pickers::Icons::default(),
            appearance: Appearance::default(),
            gui: crate::gui::Gui::new(),
            dock: Some(crate::docks::outdoors()),
            dungeon_dock: Some(crate::docks::in_dungeon()),
            hidden_windows: Vec::new(),
            fit_map: true,
            tool_body: None,
            layout_file: cfg_settings
                .as_ref()
                .map(|d| d.join(crate::docks::FILE_NAME)),
            fault_rects: Vec::new(),
            world_rect: None,
            rooms: Vec::new(),
            nearby: Nearby::default(),
            quests: QuestsTab::default(),
            loot: LootTab::default(),
            trying: conversation::Trying::default(),
            dungeon_list: DungeonList::default(),
            dungeon: None,
            dungeon_block: None,
            in_dungeon: false,
            picture_rects: Vec::new(),
            picture_stars: Vec::new(),
            vertex_marks: Vec::new(),
            weenies: Vec::new(),
            weenie_at: std::collections::HashMap::new(),
            schema,
            server_sql: args.weenies.clone(),
            spells: None,
            looks: BTreeMap::new(),
            form_fields: Vec::new(),
            editor: WeenieEditor::default(),
            definition: Definition::default(),
            weenie_rects: Vec::new(),
            terrain_rects: Vec::new(),
            scene_rects: Vec::new(),
            brush_rects: Vec::new(),
            generator_marks: GeneratorMarks::default(),
            links: Links::default(),
            marks_view: None,
            scenes: BTreeMap::new(),
            input: Input::default(),
            held: Held::default(),
            look: None,
            look_drag,
            ctrl: false,
            keys: crate::camera::FlyKeys::default(),
            shift_walking: false,
            later: std::collections::VecDeque::new(),
            last_time: None,
            panels: Panels {
                filter: String::new(),
                brush: Brush::Raise(1),
                shape: Shape::Brush,
                line_from: None,
                follow: true,
                radius: 24.0,
                weenie: None,
                weenie_filter: String::new(),
                weenie_category: None,
                form_typing: BTreeMap::new(),
                message: browser_problem,
                kinds: BTreeSet::new(),
                tag: None,
                own_models: false,
                own_weenies: false,
                new_tag: String::new(),
                scene_terrain: 1,
                map_zoom: 1.0,
                map_min_zoom: 1.0,
                show_grid: false,
                show_scenery: false,
                map_crop: true,
                show_bounds: true,
                show_hints: true,
                local_axes: true,
                shelf: crate::browser_state::Shelf::All,
                step: 0.5,
                turn_step: 15.0,
                place_drag: None,
                place_rects: Vec::new(),
                in_place: Vec::new(),
                new_button: None,
                category_combo: None,
                brush_combo: None,
                category_rows: Vec::new(),
                clear_filters: None,
                tag_menu: Vec::new(),
                tag_field: None,
                building_layout: 0,
                building_furnishing: Some(0),
                building_turns: 0,
                delete_room: None,
                duplicate: None,
                message_until: Until::Edit(0),
                message_seen: String::new(),
                building_house: true,
                layout_combo: None,
                furnishing_combo: None,
                furnishing_rows: Vec::new(),
                house_box: None,
                findings_open: false,
                spawn_rows: Vec::new(),
                destination_link: None,
            },
            faults,
            stats: Stats::default(),
            work: Work::default(),
            cell_cache: std::cell::RefCell::new(BTreeMap::new()),
            live_args: LiveArgs {
                empyrean: args.empyrean.clone(),
                dir: args.live_dir.clone(),
                playtest: play::playtest_dir(&args.world),
            },
            characters,
            rows: rows_tab::RowsView::default(),
            history: history_tab::HistoryView::default(),
            stamps: stamps::StampView::new(None),
            heightmaps: heightmaps::HeightmapView::default(),
            rules: rules_tab::RulesView::default(),
            areas: areas_tab::AreasView::default(),
            tables: tables_tab::TablesView::default(),
            pull: pull_dungeon::PullView::default(),
            repo_world: false,
            repo_checking: None,
            repo_found: None,
            character_work: None,
            place_ticks: 0,
            play_options: play::read_play_options(&play::playtest_dir(&args.world).join("client")),
            gdle_quests: String::new(),
            text,
            starting: None,
            live: None,
            live_dirty: false,
            live_read: 0,
            playing: None,
            waiting_play: None,
            month_play: None,
            data_folders: args.folders.clone(),
            asked: None,
            ui_scale_file: cfg_settings.map(|d| d.join(UI_SCALE_FILE)),
            ui_scale_note: 0,
            export: None,
            kit: Kit::default(),
            server_classes: form::ServerClasses::default(),
            layout: Layout::default(),
            field_of_view: dereth_client_contract::camera::DEFAULT_FOV_DEGREES,
            speeds: crate::camera::Speeds::default(),
            frame_input: panels::FrameInput::None,
            given_camera: None,
            ghost: None,
            ghost_edges: building_drop::GhostEdges::default(),
            ghost_note: None,
            ghost_draw: ghost::GhostDraw::default(),
            world_path: args.world.clone(),
            window_seen: None,
        };
        app.count_models();
        app.rebuild_weenies();
        app.looks = app.spawn_looks();
        let scale = app
            .ui_scale_file
            .as_deref()
            .and_then(crate::gui::read_scale)
            .unwrap_or_else(|| app.monitor_scale());
        app.gui.set_scale(scale);
        if let Some(path) = &app.layout_file {
            let (out, dungeon) = crate::docks::read_file(path);
            app.fit_map = crate::docks::is_new_outdoors(&out);
            app.dock = Some(out);
            app.dungeon_dock = Some(dungeon);
        }
        app.fit_content_tabs();
        // A world repository the command line names, open in the Rows tab.
        if let Some(repo) = &args.repo {
            app.rows_open(repo);
            app.open_rows();
        } else if repo_world {
            // The world is a repository: its newest layer edited, its rows in the Rows tab.
            app.repo_world = true;
            app.rows_open(&args.world);
        }
        // The window where it was left, and the world where it was left (unless the command line
        // names where to start).
        if !headless {
            if let Some((x, y, w, h)) = app
                .ui_scale_file
                .as_deref()
                .and_then(crate::gui::read_window)
            {
                app.core.window.request_inner_size(w, h);
                app.core.window.set_outer_position(x, y);
            }
        }
        if let (Some(block), at @ Some(_)) = (args.landblock, args.at) {
            app.show_land(&lyceum_desk::Land { block, at });
        } else if args.landblock.is_none() {
            if let Some(left) = crate::place::read(&args.world) {
                app.take_place(&left);
            }
        }
        if !headless && app.content.elsewhere {
            app.asked = Some(crate::beside::asked(app.content.meets.clone()));
        }
        if args.live {
            app.set_live(true)?;
        }
        Ok(app)
    }

    /// Where the world is left now: the camera (outside a dungeon, the one Leave goes back to),
    /// the tool, and the dungeon gone into.
    #[must_use]
    pub fn left(&self) -> crate::place::Left {
        let mode = match self.mode {
            Mode::Select => "select",
            Mode::Place => "place",
            Mode::Terrain => "terrain",
            Mode::Spawn => "spawn",
        };
        crate::place::Left {
            camera: self.top_down.map_or(self.camera, |t| t.back),
            mode: mode.to_owned(),
            dungeon: self.dungeon.map(|d| (d.landblock, d.back)),
            speeds: Some((self.speeds.indoors, self.speeds.outdoors)),
        }
    }

    /// Take up the world where it was left: the camera, the tool and the dungeon gone into.
    pub fn take_place(&mut self, left: &crate::place::Left) {
        if let Some((lb, back)) = left.dungeon {
            self.camera = back;
            if self.enter_dungeon(lb).is_ok() {
                if let Some(d) = self.dungeon.as_mut() {
                    d.back = back;
                }
            }
        }
        self.camera = left.camera;
        if let Some((indoors, outdoors)) = left.speeds {
            self.speeds = crate::camera::Speeds::kept(indoors, outdoors);
        }
        if let Some(m) = Mode::named(&left.mode) {
            self.mode = m;
        }
    }

    /// Goes to the ground at `land`, or into the dungeon that is there, as long as nobody plays in
    /// the world's view.
    pub fn show_land(&mut self, land: &lyceum_desk::Land) {
        if self.playing.is_some() {
            return;
        }
        if self.dungeon.is_some() {
            self.leave_dungeon();
        }
        if self.walking {
            let _ = self.set_walking(false);
        }
        if self.session.is_dungeon(land.block) && self.enter_dungeon(land.block).is_ok() {
            return;
        }
        let middle = f64::from(lyceum_foundry::pick::BLOCK / 2.0);
        #[allow(clippy::cast_possible_truncation)]
        let [x, y] = land.at.unwrap_or([middle; 2]).map(|n| n as f32);
        let ground = self.session.ground(land.block, x, y).unwrap_or_default();
        self.go_outdoors(land.block, Vec3::new(x, y, ground), 60.0);
    }

    /// Goes where another window asked to be taken, in front of the others.
    fn take_asked(&mut self) {
        let asked = self.asked.as_ref().and_then(|a| a.try_iter().last());
        if let Some(land) = asked {
            self.show_land(&land);
            self.core.window.bring_to_front();
        }
    }

    /// Keep where the world is left beside it, and the window's place and size in the editor's
    /// settings.
    ///
    /// # Errors
    /// A file would not write.
    pub fn keep_place(&self) -> Result<(), String> {
        crate::place::write(&self.world_path, &self.left())?;
        if let (Some(path), Some(out), Some(dungeon)) =
            (&self.layout_file, &self.dock, &self.dungeon_dock)
        {
            // With the windows a playtest hides, as they were.
            let whole = |dock: &egui_dock::DockState<Tab>, in_dungeon: bool| {
                let mut dock = dock.clone();
                for (_, h) in self.hidden_windows.iter().filter(|(d, _)| *d == in_dungeon) {
                    crate::docks::put_back(&mut dock, h.clone());
                }
                // A layout that is kept holds every tab, hidden or not.
                crate::docks::show_content(&mut dock, true);
                dock
            };
            crate::docks::write_file(path, &whole(out, false), &whole(dungeon, true))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        if let (Some(w), Some(path)) = (self.window_seen, &self.ui_scale_file) {
            crate::gui::write_window(path, w).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// The window's place and size now, when there is a window.
    fn window_place(&self) -> Option<(i32, i32, u32, u32)> {
        let r = self.core.window.window_rect()?;
        let (w, h) = self.core.window.client_size();
        Some((r.left, r.top, w, h))
    }

    // ---------------------------------------------------------------------------------------
    // the world as drawn
    // ---------------------------------------------------------------------------------------

    /// The block the drawn window is centered on.
    #[must_use]
    pub fn viewer_block(&self) -> Option<(i32, i32)> {
        self.core.world.as_ref()?.viewer_block()
    }

    /// This frame's projection: the world as drawn into the world view, in the window's pixels.
    #[must_use]
    pub fn view(&self) -> Option<View> {
        let vp = self.world_view();
        let block = self.viewer_block()?;
        let scene = self.core.present.scene(self.core.world.as_ref())?;
        // The world is drawn as a screen of the world view's size, placed where the view is.
        let mut params = scene.view_params(vp.width, vp.height);
        params.viewport = vp;
        Some(View::new(&params, block))
    }

    /// The layout the panels are arranged by outdoors, as a drag of a tab or a pane's edge
    /// changes it.
    pub fn layout_mut(&mut self) -> Option<&mut egui_dock::DockState<Tab>> {
        self.dock.as_mut()
    }

    /// The world view's rectangle in the window's pixels, as the panels laid it out: the whole
    /// window before they have.
    #[must_use]
    pub fn world_view(&self) -> dereth_primitives::Viewport {
        let (w, h) = self.core.present.size();
        let whole = dereth_primitives::Viewport {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        if self.playing.is_some() {
            return whole;
        }
        self.play_view().unwrap_or(whole)
    }

    /// Fly the camera for `dt` seconds with the keys held: through everything, or with
    /// [`Self::collide`] on, sliding along the ground, walls and things.
    fn fly(&mut self, dt: f32) {
        let from = self.camera.position;
        self.camera.fly(self.held, dt);
        if !self.collide || self.camera.position == from {
            return;
        }
        let to = self.camera.position;
        let Some(region) = self.session.region().cloned() else {
            return;
        };
        if self.collider.is_none() {
            let cfg = self.core.cfg.scene_config();
            let doors = fly::door_models(&self.session.weenies_by_setup());
            match Collider::new(&self.core.store, &region, &cfg, doors) {
                Ok(c) => self.collider = Some(c),
                Err(e) => {
                    self.panels.message = e;
                    self.collide = false;
                    return;
                }
            }
        }
        let indoor = self.camera_cell().map(|(c, _)| c);
        let Some((lb, ..)) = self.work_block() else {
            return;
        };
        let session = &self.session;
        let store = std::sync::Arc::clone(&self.core.store);
        let Some(c) = self.collider.as_mut() else {
            return;
        };
        c.reach(&store, &region, &|b| session.terrain(b), lb);
        self.camera.position = c.sweep(from, to, indoor);
    }

    /// The camera's eye, in world meters.
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        let Some(view) = self.view() else {
            return self.camera.position;
        };
        let vp = view.viewport();
        #[allow(clippy::cast_precision_loss)]
        let r = view.ray(
            vp.x as f32 + vp.width as f32 * 0.5,
            vp.y as f32 + vp.height as f32 * 0.5,
        );
        r.origin
    }

    /// The landblocks around the camera a pick looks in.
    fn near_blocks(&self) -> Vec<u16> {
        let Some((lb, _, _)) = self.work_block() else {
            return Vec::new();
        };
        let (bx, by) = block_xy(lb);
        let mut out = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let (x, y) = (bx + dx, by + dy);
                if (0..0xFF).contains(&x) && (0..0xFF).contains(&y) {
                    out.push(u16::try_from((x << 8) | y).unwrap_or(0));
                }
            }
        }
        out
    }

    /// What the pointer at `(x, y)` is over.
    pub fn pick_at(&mut self, x: f32, y: f32, mask: Mask) -> Option<pick::Picked> {
        let ray = self.view()?.ray(x, y);
        let blocks = self.near_blocks();
        self.stats.picks += 1;
        pick::pick(&self.session, &mut self.models, &ray, &blocks, mask)
    }

    /// A static's frame in its landblock, as compiled.
    fn static_frame(&self, lb: u16, index: usize) -> Option<(DataId, Frame)> {
        let o = *self.session.statics(lb)?.objects.get(index)?;
        Some((o.id, o.frame))
    }

    /// The model and frame (landblock meters) of static `index` standing in indoor cell `cell`
    /// of landblock `lb`, as compiled.
    pub(crate) fn cell_static_frame(
        &self,
        lb: u16,
        cell: u16,
        index: usize,
    ) -> Option<(DataId, Frame)> {
        let cells = self.cells_of(lb);
        let o = cells.get(&cell)?.static_objects.get(index)?;
        Some((o.id, o.frame))
    }

    /// Landblock `lb`'s indoor cells as compiled, read once until the world changes.
    pub fn cells_of(&self, lb: u16) -> std::rc::Rc<BTreeMap<u16, EnvCell>> {
        std::rc::Rc::clone(
            self.cell_cache
                .borrow_mut()
                .entry(lb)
                .or_insert_with(|| std::rc::Rc::new(self.session.cells(lb))),
        )
    }

    // ---------------------------------------------------------------------------------------
    // edits and the reload
    // ---------------------------------------------------------------------------------------

    /// Do `edit`, then show what it reached.
    ///
    /// # Errors
    /// The session's refusal, or a reload that failed.
    pub fn edit(&mut self, edit: &Edit) -> Result<lyceum_foundry::edit::Applied, String> {
        let applied = self.session.act(edit);
        let applied = applied.map_err(|e| self.refused(e.to_string()))?;
        self.after(&applied.touched)?;
        Ok(applied)
    }

    /// Apply `op` as a new step, or into the last one (a drag or a stroke going on).
    fn apply(&mut self, op: &Op, into_last: bool) -> Result<lyceum_foundry::edit::Applied, String> {
        let applied = if into_last {
            self.session.apply_into_last(op)
        } else {
            self.session.apply(op)
        };
        let applied = applied.map_err(|e| self.refused(e.to_string()))?;
        self.after(&applied.touched)?;
        Ok(applied)
    }

    /// The landblocks of the spawns whose look has changed since they were drawn, drawn again:
    /// after a world repository is opened or closed, whose rows bring or take away spawns.
    pub(crate) fn redraw_changed_spawns(&mut self) -> Result<(), String> {
        let landblocks = looks_changed(&self.looks, &self.spawn_looks());
        if landblocks.is_empty() {
            return Ok(());
        }
        self.reload_spawns(&Touched {
            landblocks,
            sql: false,
            rows: false,
            tables: false,
            clothing: std::collections::BTreeSet::new(),
            tiles: std::collections::BTreeSet::new(),
        })
    }

    /// Each spawn's landblock and the model it is drawn as, by its file and guid.
    fn spawn_looks(&self) -> Looks {
        self.session
            .spawns()
            .into_iter()
            .map(|s| ((s.file.clone(), s.guid.clone()), (s.landblock(), s.drawn)))
            .collect()
    }

    /// What is selected stays so wherever it is written now, as far as it is still there.
    pub(super) fn keep_selected(&mut self) {
        let all: Vec<Selection> = self.selection.take().into_iter().collect();
        let all: Vec<Selection> = all.into_iter().chain(self.also.drain(..)).collect();
        let is_spawn = |s: &Selection| matches!(s, Selection::Spawn { .. });
        let mut kept = if all.iter().any(is_spawn) {
            let spawns = self.session.spawns();
            let spawns: Vec<_> = spawns.into_iter().map(|s| (s.file, s.guid)).collect();
            (all.into_iter().filter_map(|s| s.among(&spawns))).collect()
        } else {
            all
        };
        self.also = kept.split_off(kept.len().min(1));
        self.selection = kept.pop();
    }

    fn after(&mut self, touched: &Touched) -> Result<(), String> {
        self.stats.edits += 1;
        self.keep_selected();
        self.rooms.clear();
        self.nearby.stale();
        self.live_dirty = true;
        let mut more = touched.clone();
        if touched.sql {
            // A change of a weenie's SQL redraws the landblocks of the spawns it changes the look
            // of: their setups, or spawns come or gone.
            more.landblocks
                .extend(looks_changed(&self.looks, &self.spawn_looks()));
            self.rebuild_weenies();
        }
        if !touched.clothing.is_empty() {
            // What wears clothing that changed is drawn again.
            let spawns = self.session.spawns();
            more.landblocks.extend(spawns.iter().filter_map(|s| {
                let w = self.weenie_written(&s.weenie)?;
                let wears = self.session.wears(&w, &touched.clothing);
                wears.then(|| s.landblock())
            }));
        }
        if !more.landblocks.is_empty() || !more.clothing.is_empty() {
            return self.reload(&more);
        }
        // Nothing to draw again: the SQL is checked again all the same.
        if touched.sql {
            return self.recheck();
        }
        Ok(())
    }

    /// Save the world; when another program changed a file it would write over, ask which is kept.
    fn save(&mut self) -> Result<(), String> {
        self.alone(Self::save_alone)
    }

    fn save_alone(&mut self) -> Result<(), String> {
        if self.session.rows_unsaved() {
            // What a person types there isn't written over.
            self.fix_first()?;
        }
        let saved = self.session.save();
        self.asks_which = !self.session.changed_elsewhere().is_empty();
        if self.asks_which || saved.is_ok() {
            // A repository is checked as it is saved.
            self.start_repo_check();
        }
        if self.asks_which {
            let n = self.session.changed_elsewhere().len();
            return Err(self.say_with("elsewhere.title", &[("n", &n)]));
        }
        let written = saved.map_err(|e| e.to_string())?;
        self.saved = Some((self.session.history().0, self.core.timer.local_time));
        self.panels.message = self.say_with("messages.saved", &[("n", &written.len())]);
        Ok(())
    }

    /// The files another program changed, read from the disk in place of what was changed here.
    fn take_disk(&mut self) -> Result<(), String> {
        self.asks_which = false;
        let touched = self.session.take_disk().map_err(|e| e.to_string())?;
        self.saved = None;
        if touched.rows {
            if let Some(path) = self.rows.repo.as_ref().map(|r| r.path.clone()) {
                self.rows_open(&path);
            }
        }
        self.after(&touched)
    }

    /// The question after a save that left files another program changed too: whose are kept.
    fn which_is_kept_question(&mut self, ctx: &egui::Context, out: &mut Vec<UiAction>) {
        self.which_rects.clear();
        if !self.asks_which {
            return;
        }
        const SHOWN: usize = 12;
        let files = self.session.changed_elsewhere();
        let names: Vec<String> = files.iter().map(|p| self.session.shown_path(p)).collect();
        let t = self.text.table();
        let shown = egui::Modal::new(egui::Id::new("which is kept")).show(ctx, |ui| {
            ui.strong(t.fill("elsewhere.title", &[("n", &names.len())]));
            ui.label(t.get("elsewhere.about"));
            ui.add_space(4.0);
            for name in names.iter().take(SHOWN) {
                ui.label(format!("• {name}"));
            }
            if names.len() > SHOWN {
                ui.weak(t.fill("usages.more", &[("n", &(names.len() - SHOWN))]));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (key, action) in [
                    ("mine", UiAction::SaveMine),
                    ("disk", UiAction::TakeDisk),
                    ("cancel", UiAction::LeaveUnsaved),
                ] {
                    let mut r = ui.button(t.get(&format!("elsewhere.{key}")));
                    let about = format!("elsewhere.{key}_about");
                    if t.has(&about) {
                        r = r.on_hover_text(t.get(&about));
                    }
                    self.which_rects.push((key, r.rect));
                    if r.clicked() {
                        out.push(action);
                    }
                }
            });
        });
        if shown.should_close() {
            out.push(UiAction::LeaveUnsaved);
        }
    }

    /// The question before the window closes with something not saved.
    fn close_question(&mut self, ctx: &egui::Context, out: &mut Vec<UiAction>) {
        self.close_rects.clear();
        if !self.asks_close {
            return;
        }
        let t = self.text.table();
        let shown = egui::Modal::new(egui::Id::new("close unsaved")).show(ctx, |ui| {
            ui.strong(t.get("closing.title"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (key, action) in [
                    ("save", UiAction::SaveAndClose),
                    ("lose", UiAction::CloseUnsaved),
                    ("cancel", UiAction::KeepOpen),
                ] {
                    let r = ui.button(t.get(&format!("closing.{key}")));
                    self.close_rects.push((key, r.rect));
                    if r.clicked() {
                        out.push(action);
                    }
                }
            });
        });
        if shown.should_close() {
            out.push(UiAction::KeepOpen);
        }
    }

    /// Bring the scratch overlay up to the edit (the records it reached, into the folder the
    /// store is not reading), lay the store over it, and build the landblocks `touched` names
    /// again; then check the world. With [`Self::write_off_frame`] the records are written on a
    /// thread of their own and the rest is done in the frame after they are
    /// ([`Self::finish_write`]).
    ///
    /// # Errors
    /// An overlay that will not write or open.
    /// AC2's dungeon kits asked for in the pack being edited and made, the scratch overlay written
    /// whole with their records, and the kit gathered again with their pieces.
    ///
    /// # Errors
    /// No install given, or a kit that will not make.
    pub fn add_ac2_kits(&mut self) -> Result<(), String> {
        if !self.session.add_ac2_kits().map_err(|e| e.to_string())? {
            return Ok(());
        }
        self.scratch.invalidate();
        self.kit.pieces = None;
        self.reload(&Touched::default())
    }

    pub fn reload(&mut self, touched: &Touched) -> Result<(), String> {
        self.reload_with(touched, true)
    }

    /// [`Self::reload`] for `touched` with the server's own spawns there shown or hidden, the
    /// packs as they were: the rooms, read and laid out on the grid, are left as they are.
    fn reload_spawns(&mut self, touched: &Touched) -> Result<(), String> {
        self.reload_with(touched, false)
    }

    fn reload_with(&mut self, touched: &Touched, edited: bool) -> Result<(), String> {
        if edited {
            self.cell_cache.borrow_mut().clear();
            self.kit.look_of = None;
            self.layout.invalidate();
        } else {
            self.layout.spawns_changed();
        }
        self.ghost = None;
        self.dungeon_list.entrances = None;
        self.looks = self.spawn_looks();
        if let Some(map) = self.world_map.as_mut() {
            map.redraw(
                &self.session,
                touched.landblocks.iter().copied(),
                &self.terrain_colors,
            );
            if let Some(t) = self.pictures.0.get_mut(&MAP_PICTURE) {
                for lb in &touched.landblocks {
                    let (x, y) = lyceum_foundry::map::WorldMap::block_corner(*lb);
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([8, 8], &map.block_pixels(*lb));
                    t.set_partial([x, y], image, egui::TextureOptions::LINEAR);
                }
            }
        }
        let checks_later = self.dabbing;
        // A write still going on takes this edit after it, with every other edit made meanwhile:
        // the folders take turns, and the next write reaches them all at once.
        if self.write_off_frame
            && self
                .writing
                .as_ref()
                .is_some_and(|w| !w.thread.is_finished())
        {
            gather(&mut self.queued, touched, checks_later);
            return Ok(());
        }
        // A write begun before is finished first, and anything left waiting goes with this one.
        self.finish_write(true)?;
        gather(&mut self.queued, touched, checks_later);
        let (all, later) = self.queued.take().unwrap_or_default();
        self.start_write(&all, later)
    }

    /// Write the scratch overlay up to the edits that reached `touched`: on a thread of its own
    /// ([`Self::write_off_frame`]), else now.
    ///
    /// # Errors
    /// An overlay that will not write or open.
    fn start_write(&mut self, touched: &Touched, checks_later: bool) -> Result<(), String> {
        self.scratch.pend_tiles(&touched.tiles);
        self.scratch.pend_records(&touched.clothing);
        let writing = self
            .scratch
            .begin(&self.session, &touched.landblocks)
            .map_err(|e| e.to_string())?;
        if self.write_off_frame {
            // Written on a thread of its own; the world is built again from it once it is done,
            // a frame or two later.
            let thread = std::thread::Builder::new()
                .name("lyceum overlay".into())
                .spawn(move || writing.run())
                .map_err(|e| e.to_string())?;
            self.writing = Some(InFlight {
                thread,
                touched: touched.clone(),
                checks_later,
            });
            return Ok(());
        }
        let done = writing.run();
        self.written(done, touched, checks_later)
    }

    /// Take the scratch overlay's write going on, if any, once it is done (or, `wait`, waiting
    /// for it), and build the world again from it.
    ///
    /// # Errors
    /// The write's, or a store that will not open.
    pub fn finish_write(&mut self, wait: bool) -> Result<(), String> {
        loop {
            if !self
                .writing
                .as_ref()
                .is_some_and(|w| wait || w.thread.is_finished())
            {
                return Ok(());
            }
            let Some(w) = self.writing.take() else {
                return Ok(());
            };
            let done = w.thread.join().unwrap_or_else(|_| {
                Err(lyceum_foundry::error::Error::Dat(
                    "the overlay's write stopped".into(),
                ))
            });
            self.written(done, &w.touched, w.checks_later)?;
            // The edits made while it was written, written together now.
            let Some((touched, later)) = self.queued.take() else {
                return Ok(());
            };
            self.start_write(&touched, later)?;
        }
    }

    /// The rest of a reload once the scratch overlay is written: the store laid over it, the
    /// landblocks `touched` built again, and the world checked (or, `checks_later`, when the
    /// stroke ends).
    fn written(
        &mut self,
        done: Result<lyceum_foundry::scratch::Done, lyceum_foundry::error::Error>,
        touched: &Touched,
        checks_later: bool,
    ) -> Result<(), String> {
        let written = self.scratch.finish(done).map_err(|e| e.to_string())?;
        if written.whole {
            self.stats.whole_writes += 1;
        } else {
            self.stats.records_written += (written.put + written.reverted) as u64;
        }
        let dir = written.dir;
        // The flying camera's world is built again over what the edit changed, and after a change
        // of the SQL, which may make a model a door's.
        if self.collider.as_ref().is_some_and(|c| {
            touched.sql || touched.landblocks.iter().any(|lb| c.blocks.contains(lb))
        }) {
            self.collider = None;
        }
        self.core.cfg.overlay_dat_dir = Some(dir.clone());
        let fresh = Arc::new(self.core.reopen_store().map_err(|e| e.cause)?);
        self.core.adopt_store(Arc::clone(&fresh));
        let blocks: Vec<(i32, i32)> = touched.landblocks.iter().map(|lb| block_xy(*lb)).collect();

        let ids: Vec<DataId> = touched
            .landblocks
            .iter()
            .map(|lb| DataId((u32::from(*lb) << 16) | 0xFFFF))
            .collect();
        if let Some(c) = self.core.world.as_ref().and_then(|w| w.character.as_ref()) {
            c.land().resupply(Arc::clone(&fresh), &ids);
        }
        let present = &mut self.core.present;
        let world = &mut self.core.world;
        if let (Some(r), Some(ws)) = (
            present.as_any_mut().downcast_mut::<Renderer>(),
            world.as_mut(),
        ) {
            r.dress_models(self.session.worn_by_models());
            if let Some(draw) = r.world_mut() {
                if !touched.clothing.is_empty() {
                    let palettes = touched.clothing.iter().map(|id| DataId(*id)).collect();
                    draw.forget_palettes(&palettes);
                }
                self.stats.blocks_reread += draw.reread_blocks(ws, &blocks) as u64;
            }
        }
        self.stats.reloads += 1;
        if checks_later {
            self.dungeon_list.entrances = None;
            self.dungeon_list.listed = None;
            self.checks_due = true;
            return Ok(());
        }
        self.recheck()
    }

    /// Check the world again, as the scratch overlay holds it now.
    fn recheck(&mut self) -> Result<(), String> {
        self.dungeon_list.entrances = None;
        self.dungeon_list.listed = None;
        let Some(dir) = self.core.cfg.overlay_dat_dir.clone() else {
            return Ok(());
        };
        self.checks_due = false;
        self.stats.checks += 1;
        self.faults = faults_of(&self.session, &dir, self.content.begun)?;
        // A preview standing in a statics record past the compiled ones is not a static.
        let session = &self.session;
        self.faults.retain(|f| {
            let Some((lb, _)) = f.at.filter(|_| f.text.starts_with("0x")) else {
                return true;
            };
            let n = session.statics(lb).map_or(0, |i| i.objects.len());
            !f.text
                .split_once("static ")
                .and_then(|(_, r)| r.split_whitespace().next())
                .and_then(|i| i.parse::<usize>().ok())
                .is_some_and(|i| i >= n)
        });
        Ok(())
    }

    /// Write the frame drawn last as a PNG.
    ///
    /// # Errors
    /// The device's.
    pub fn capture(&mut self, path: &Path) -> Result<(), String> {
        self.core
            .present
            .capture_png(path)
            .map_err(|e| e.to_string())
    }

    // ---------------------------------------------------------------------------------------
    // the frame
    // ---------------------------------------------------------------------------------------

    /// One frame: the editor's step, then the runtime's. False when the window closed.
    pub fn frame(&mut self) -> bool {
        if self.leaves {
            return false;
        }
        self.shell.unsaved = self.session.unsaved();
        if std::mem::take(&mut self.shell.closing) {
            self.asks_close = true;
            self.core.window.bring_to_front();
        }
        if self.playing.is_some() {
            self.live_frame();
            if self.playing.is_some() {
                self.settle_message();
                return self.play_frame();
            }
        }
        let started = std::time::Instant::now();
        let (cells, picks, draws) = (
            self.session.cells_read(),
            self.stats.picks,
            self.draw_calls(),
        );
        self.seen_the_world();
        self.update();
        let ui = started.elapsed();
        self.stats.frames += 1;
        // The world is drawn into the world view only, as a screen of its own; the panels over
        // the whole window ([`EditorShell`]).
        let view = self.play_view().map(|rect| dereth_primitives::Inset {
            rect,
            extent: (rect.width, rect.height),
        });
        if let Some(v) = view {
            self.hold_field_of_view(v.rect);
        }
        self.core.present.set_inset(view);
        // The flying camera's own landblock is built off the frame as the rest are, a dungeon's
        // rooms filling in over a few frames; the walking body's at once, to stand on.
        let flying = !self.walking;
        if let Some(draw) = self
            .core
            .present
            .as_any_mut()
            .downcast_mut::<Renderer>()
            .and_then(|r| r.world_mut())
        {
            draw.cfg.viewer_block_off_frame = flying;
        }
        let going = self.core.frame(&mut self.shell);
        self.core.present.set_inset(None);
        self.work = Work {
            ui_ms: ui.as_secs_f32() * 1000.0,
            world_ms: (started.elapsed() - ui).as_secs_f32() * 1000.0,
            overlay_vertices: self.work.overlay_vertices,
            draw_calls: self.draw_calls() - draws,
            cells_read: self.session.cells_read() - cells,
            picks: self.stats.picks - picks,
        };
        going
    }

    /// Keep the world view's field of view as tall as a 4:3 view's, whatever its shape: the
    /// client widens its field of view as its view narrows, which a tall, narrow world view
    /// would stretch.
    fn hold_field_of_view(&mut self, view: dereth_primitives::Viewport) {
        use dereth_client_contract::camera::{DEFAULT_FOV_DEGREES, FOV_ASPECT_BIAS};
        let Some(aspect) = self
            .core
            .present
            .scene(self.core.world.as_ref())
            .map(|s| s.view_params(view.width, view.height).aspect)
        else {
            return;
        };
        let tall = DEFAULT_FOV_DEGREES / (4.0 / 3.0 - FOV_ASPECT_BIAS);
        let wanted = tall * (aspect - FOV_ASPECT_BIAS).max(0.05);
        if (wanted - self.field_of_view).abs() < 0.01 {
            return;
        }
        self.field_of_view = wanted;
        let _ = self.core.present.apply_render_preference_requests(vec![
            dereth_client_contract::UiRequest::SetPreference(
                dereth_client_contract::options::names::FIELD_OF_VIEW,
                dereth_client_contract::PrefValue::Float(wanted),
            ),
        ]);
    }

    /// The device's draws so far.
    fn draw_calls(&mut self) -> u64 {
        self.core
            .present
            .as_any_mut()
            .downcast_mut::<Renderer>()
            .map_or(0, |r| r.world_mut_and_gpu().1.draw_calls())
    }

    /// The drawn world's textures of rebuilt or departed blocks given back to the device so far.
    pub fn block_textures_freed(&mut self) -> u64 {
        self.core
            .present
            .as_any_mut()
            .downcast_mut::<Renderer>()
            .and_then(|r| r.world_mut())
            .map_or(0, |w| w.stats.block_textures_freed)
    }

    /// How many landblocks' objects the drawn world has baked on the frame and off it, and how
    /// many of their surfaces took a picture decoded off the frame.
    pub fn bakes(&mut self) -> ((u64, u64), u64) {
        self.core
            .present
            .as_any_mut()
            .downcast_mut::<Renderer>()
            .and_then(|r| r.world_mut())
            .map_or(((0, 0), 0), |w| {
                (w.objects_baked(), w.pictures_decoded_off_frame())
            })
    }

    /// The bytes of the panels' textures handed to the device so far.
    #[must_use]
    pub fn panel_texture_bytes(&self) -> u64 {
        self.gui.texture_bytes
    }

    /// Run the main loop until the window closes.
    pub fn run(&mut self) {
        while !self.content.again && self.frame() {
            if let Some(w) = self.window_place() {
                self.window_seen = Some(w);
            }
        }
        if let Err(e) = self.keep_place() {
            tracing::warn!("{e}");
        }
    }

    /// Read this frame's device events for the world: the pointer and its buttons (unless the
    /// panels took them: `over`), the held keys and the shortcuts (unless a field takes the typing:
    /// `typing`). Answers each key pressed, with whether Ctrl was held as it went down.
    fn read_input(&mut self, events: Vec<HostEvent>, over: bool, typing: bool) -> Vec<(u32, bool)> {
        let mut keys = Vec::new();
        let last = self.input.pointer;
        let down = self.input.down;
        self.input = Input {
            pointer: last,
            down,
            ..Input::default()
        };
        for e in events {
            match e {
                HostEvent::CursorMoved { x, y } => {
                    #[allow(clippy::cast_possible_truncation)]
                    let p = (x as f32, y as f32);
                    if let Some(from) = self.look {
                        self.look_by(from, p);
                        self.look = Some(p);
                    }
                    self.input.pointer = p;
                }
                HostEvent::PointerMotion { dx, dy } => {
                    let at = self.input.pointer;
                    #[allow(clippy::cast_possible_truncation)]
                    self.look_by(at, (at.0 + dx as f32, at.1 + dy as f32));
                }
                HostEvent::MouseInput { button, pressed } => match button {
                    MouseButton::Left => {
                        // A press the panels took is theirs; a release always ends what the
                        // world was doing.
                        if pressed && over {
                            continue;
                        }
                        if pressed {
                            self.keys.clicked();
                        }
                        self.input.down = pressed;
                        if pressed {
                            self.input.pressed = true;
                        } else {
                            self.input.released = true;
                        }
                    }
                    MouseButton::Right => {
                        self.look = self
                            .look_drag
                            .right_button(pressed, over, self.input.pointer);
                    }
                    _ => {}
                },
                HostEvent::MouseWheel { notches } if !over => self.input.wheel += notches,
                HostEvent::KeyboardInput { key, pressed, .. } => {
                    let vk = u32::try_from(key.virtual_key).unwrap_or(0);
                    if matches!(vk, 0x11 | 0xA2 | 0xA3) {
                        self.ctrl = pressed;
                    }
                    // Keys typed into a field are the field's, Shift too; a key let go always
                    // lets go.
                    if !self.keys.key(vk, pressed, typing, self.ctrl) {
                        continue;
                    }
                    // Shift lowers the flying camera, and walks the body (the run key held); a
                    // click with it held adds to the selection instead, and stops the camera for
                    // the rest of the hold.
                    if self.walking && self.keys.shift != self.shift_walking {
                        self.shift_walking = self.keys.shift;
                        self.core.inject_action(if self.shift_walking {
                            Action::begin(movement::TOGGLE_RUN_WALK)
                        } else {
                            Action::end(movement::TOGGLE_RUN_WALK)
                        });
                    }
                    if self.walking {
                        let id = match vk {
                            0x57 => Some(movement::MOVE_FORWARD),
                            0x53 => Some(movement::MOVE_BACKWARD),
                            0x41 => Some(movement::TURN_LEFT),
                            0x44 => Some(movement::TURN_RIGHT),
                            0x51 => Some(movement::STRAFE_LEFT),
                            0x45 => Some(movement::STRAFE_RIGHT),
                            0x20 => Some(movement::JUMP),
                            _ => None,
                        };
                        if let Some(id) = id {
                            self.core.inject_action(if pressed {
                                Action::begin(id)
                            } else {
                                Action::end(id)
                            });
                        }
                    }
                    if pressed {
                        keys.push((vk, self.ctrl));
                    }
                }
                _ => {}
            }
        }
        // Shift lowers the camera, but while it places a building freely.
        let freely = self.dropping_building();
        self.held = self.keys.held(freely);
        keys
    }

    /// The editor's step of one frame, before the runtime's.
    fn update(&mut self) {
        // The world built again from a write of the overlay finished since.
        if let Err(e) = self.finish_write(false) {
            self.panels.message = e;
        }
        // The spawns whose looks have come since they were drawn.
        if self.session.looks_came() {
            if let Err(e) = self.redraw_changed_spawns() {
                self.panels.message = e;
            }
        }
        // The creator's text, read again when they save it.
        self.text.refresh();
        self.take_asked();
        self.tell_month();
        if let Err(e) = self.take_catalog(false) {
            self.panels.message = e;
        }
        self.take_rows();
        // The server's own spawns around the camera, as it goes.
        let shown = self.show_server_spawns_around();
        if !shown.is_empty() {
            if let Err(e) = self.reload_spawns(&Touched {
                landblocks: shown,
                sql: false,
                rows: false,
                tables: false,
                clothing: std::collections::BTreeSet::new(),
                tiles: std::collections::BTreeSet::new(),
            }) {
                self.panels.message = e;
            }
        }
        if let Some(batch) = self.later.pop_front() {
            self.shell.inbox.extend(batch);
        }
        let events = std::mem::take(&mut self.shell.inbox);
        let now = self.core.timer.local_time;
        // The camera flies by the frame's own time: the clock's in a window, and a headless run's
        // fixed step, so a headless run flies the same way however fast the machine draws.
        let frame_time = self.core.timer.elapsed_time();
        #[allow(clippy::cast_possible_truncation)]
        let dt = self
            .last_time
            .map_or(0.0, |t| (frame_time - t) as f32)
            .clamp(0.0, 0.25);
        self.last_time = Some(frame_time);
        // The panels first: what they take, the world does not. The camera moves within their
        // pass, once the world view is laid out and before the marks on it are drawn, so the
        // marks and the world are drawn from the same place.
        let (w, h) = self.core.present.size();
        let raw = self.gui.input(&events, (w, h), now);
        self.frame_input = panels::FrameInput::Unread(events, dt);
        let ctx = self.gui.ctx.clone();
        let mut pass = panels::Pass::default();
        let out = ctx.run_ui(raw, |ui| pass = self.panels_ui(ui));
        self.world_rect = pass.world;
        if matches!(self.frame_input, panels::FrameInput::Unread(..)) {
            self.camera_step(&ctx, &mut pass);
        }
        self.frame_input = panels::FrameInput::None;
        let (keys, over) = (std::mem::take(&mut pass.keys), pass.over);
        self.shell.items = self.gui.paint(out, (w, h));
        // The weenie editor's preview, put in its space before the frame draws it.
        self.appearance_frame();
        // The dungeon piece's ghost, under the panels and the marks.
        let mut items = self.ghost_items();
        if !items.is_empty() {
            items.append(&mut self.shell.items);
            self.shell.items = items;
        }
        self.work.overlay_vertices = self
            .shell
            .items
            .iter()
            .map(|i| match i {
                dereth_client_contract::overlay::OverlayItem::Triangles { vertices, .. } => {
                    vertices.len()
                }
                _ => 0,
            })
            .sum();
        self.shell.uploads.append(&mut self.gui.uploads);
        let mut actions = Vec::new();
        for (vk, ctrl) in keys {
            if let Some(a) = self.scale_key(vk, ctrl) {
                actions.push(a);
                continue;
            }
            match vk {
                0x5A if ctrl => actions.push(UiAction::Undo),
                0x59 if ctrl => actions.push(UiAction::Redo),
                0x53 if ctrl => actions.push(UiAction::Save),
                0x2E => actions.push(UiAction::Delete),
                0x44 if ctrl => actions.push(UiAction::Duplicate),
                0x1B => actions.push(UiAction::Deselect),
                0x46 => actions.push(UiAction::ToggleWalk),
                0x54 if !ctrl => actions.push(UiAction::TopDown),
                0x47 => actions.push(UiAction::Snap),
                0x4C if !ctrl => actions.push(UiAction::Axes),
                0x48 if !ctrl => actions.push(UiAction::MoveTo(MoveTo::Pointer)),
                0x43 if !ctrl => actions.push(UiAction::MoveTo(MoveTo::Camera)),
                0x31 => actions.push(UiAction::Mode(Mode::Select)),
                0x32 => actions.push(UiAction::Mode(Mode::Place)),
                0x33 => actions.push(UiAction::Mode(Mode::Terrain)),
                0x34 => actions.push(UiAction::Mode(Mode::Spawn)),
                0x52 if self.stamps.mode == StampMode::Pasting => {
                    actions.push(UiAction::StampTurn);
                }
                0x52 if self.grid_shown() => actions.push(UiAction::GhostTurn),
                0x52 if self.dropping_building() => actions.push(UiAction::BuildingTurn),
                0x21 if self.grid_shown() => actions.push(UiAction::FloorStep(1)),
                0x22 if self.grid_shown() => actions.push(UiAction::FloorStep(-1)),
                _ => {}
            }
        }
        actions.append(&mut pass.actions);
        for a in actions {
            self.ui_action(a);
        }
        if !over && self.look.is_none() {
            if self.input.wheel != 0.0 && self.top_down.is_some() {
                self.zoom_top_down(self.input.wheel);
            } else if self.input.wheel != 0.0 {
                let mut c = self.camera;
                #[allow(clippy::cast_possible_truncation)]
                c.change_speed(self.input.wheel.signum() as i32);
                self.set_speed(c.speed);
            }
            self.world_tool();
        } else if self.drag.is_some() || self.box_from.is_some() {
            // A drag or a box begun in the world goes on, and ends, over the panels too.
            self.world_tool();
        }
        // A drag's last edit, made as the button comes up, wherever the pointer is.
        if self.input.released {
            if let Err(e) = self.finish_drag() {
                self.panels.message = e;
            }
        }
        // A stroke's dabs, or a drag's steps, are checked together once the button is let go.
        if self.checks_due && !self.input.down {
            if let Err(e) = self.recheck() {
                self.panels.message = e;
            }
        }
        if self.input.released {
            self.drag = None;
            self.stroke = false;
            self.stroke_moved = 0;
            self.box_from = None;
        }
        self.settle_message();
        // A camera put somewhere since (gone to, or out of a dungeon) is drawn from there now.
        if !self.walking && self.given_camera != Some(self.camera) {
            self.camera_to_world();
        }
        self.live_frame();
    }

    /// The camera's step of the frame, within the panels' pass once the world view is laid out:
    /// the window's events read, the camera flown and handed to the world, and the world view's
    /// field of view kept; what is over the panels and what the keys asked for, into `pass`. A pass
    /// egui runs again in the same frame is given what the first read, and the camera stays put.
    fn camera_step(&mut self, ctx: &egui::Context, pass: &mut panels::Pass) {
        let Some((events, dt)) = self.frame_input.take(pass) else {
            return;
        };
        let world = self.world_rect;
        pass.over = ctx.egui_is_using_pointer()
            || ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                !world.is_some_and(|r| r.contains(p))
                    || ctx
                        .layer_id_at(p)
                        .is_some_and(|l| l.order != egui::Order::Background)
            });
        let typing = ctx.egui_wants_keyboard_input();
        pass.keys = self.read_input(events, pass.over, typing);
        self.frame_input.read(pass);
        if self.walking {
            return;
        }
        match self.top_down {
            Some(t) => t.slide(&mut self.camera, self.held, dt),
            None => self.fly(dt),
        }
        self.camera_to_world();
        if let Some(v) = self.play_view() {
            self.hold_field_of_view(v);
        }
    }

    /// Hand the flying camera to the world: the world draws from it, in the room it is in. It
    /// flies at the speed of where it is, indoors or outdoors.
    fn camera_to_world(&mut self) {
        // From above, the camera stands over the ground it has moved over; one put somewhere
        // else (gone to a thing, or into a dungeon) no longer looks down, and the view is left.
        match self.top_down {
            Some(_) if !TopDown::holds(&self.camera) => self.top_down = None,
            Some(t) if self.given_camera != Some(self.camera) => {
                let ground = self.ground_under(self.camera.position, t.back.position.z);
                t.stand(&mut self.camera, ground);
            }
            _ => {}
        }
        let cell = self.camera_cell();
        // Indoors, in a dungeon or a room, the camera flies at the speed it flies at indoors.
        let indoors = self.dungeon.is_some() || cell.is_some();
        if self.speeds.arrive(&mut self.camera, indoors) {
            self.walk_speed();
        }
        // In dungeon mode, outside its rooms, the dungeon alone, every room it reaches.
        let (cell, whole) = match cell {
            None if self.dungeon.is_some() => (self.dungeon_view_cell(), true),
            c => (c, false),
        };
        self.draw_every_room(whole);
        if let (Some(block), Some(ws)) = (self.viewer_block(), self.core.world.as_mut()) {
            ws.camera = self.camera.to_free(block);
            // In a room, the world draws it from inside, as from a body's camera there.
            ws.free_camera_cell = cell;
            ws.ortho_height = self.top_down.map(|t| t.height);
        }
        self.given_camera = Some(self.camera);
    }

    /// Answer one action of the panels or the keys.
    fn ui_action(&mut self, a: UiAction) {
        let refusal = matches!(
            a,
            UiAction::PlaceOnSquare(_) | UiAction::PlaceFit(_) | UiAction::Piece(_)
        );
        let result = match a {
            UiAction::Select(selection) => {
                self.selection = Some(selection);
                self.also.clear();
                self.links.picking = None;
                self.show_tab(Tab::Inspector);
                Ok(())
            }
            UiAction::SelectHere(selection) => {
                self.selection = Some(selection);
                self.also.clear();
                Ok(())
            }
            UiAction::OpenModel(m) => {
                // Shown in the Place tool whatever it was filtered to.
                self.panels.filter = format!("{:#010X}", m.raw());
                self.panels.kinds.clear();
                self.panels.tag = None;
                self.panels.shelf = crate::browser_state::Shelf::All;
                self.show_tab(Tab::Tool);
                self.choose_model(m)
            }
            UiAction::AskDeleteDungeon(lb) => {
                self.dungeon_list.confirm = Some(lb);
                Ok(())
            }
            UiAction::Favorite(model) => self.toggle_favorite(model),
            UiAction::Mode(m) => {
                self.mode = m;
                // The tool chosen is brought forward.
                self.show_tab(Tab::Tool);
                Ok(())
            }
            UiAction::Undo => self.edit(&Edit::Undo).map(|_| ()),
            UiAction::Redo => self.edit(&Edit::Redo).map(|_| ()),
            UiAction::JumpTo(steps) => self.edit(&Edit::JumpTo(steps)).map(|_| ()),
            UiAction::NameCheckpoint(name) => self.edit(&Edit::Checkpoint(name)).map(|_| ()),
            UiAction::Piece(i) => self.choose_piece(i),
            UiAction::DungeonGame(lb, game) => self.choose_dungeon_game(lb, game),
            UiAction::ChooseCell(lb, n) => self.choose_cell(lb, n),
            UiAction::PlaceOnSquare(sq) => self.place_on_square(sq),
            UiAction::Target(t) => {
                self.layout.target = t;
                self.layout.turn = 0;
                self.kit.chosen = None;
                self.kit.hover_fit = None;
                Ok(())
            }
            UiAction::PlaceFit(k) => self.place_fit(k),
            UiAction::DeleteDungeon(lb) => self.delete_dungeon(lb),
            UiAction::KeepDungeon => {
                self.dungeon_list.confirm = None;
                Ok(())
            }
            UiAction::Duplicate => self.duplicate_selected(),
            UiAction::GhostTurn => {
                self.layout.turn = self.layout.turn.wrapping_add(1);
                Ok(())
            }
            UiAction::BuildingTurn => {
                self.panels.building_turns = (self.panels.building_turns + 1) % 4;
                Ok(())
            }
            UiAction::BuildingLayout(k) => {
                self.panels.building_layout = k;
                self.panels.building_furnishing = Some(0);
                Ok(())
            }
            UiAction::BuildingFurnishing(k) => {
                self.panels.building_furnishing = k;
                Ok(())
            }
            UiAction::BuildingHouse(on) => {
                self.panels.building_house = on;
                Ok(())
            }
            UiAction::LiftRoom(lb, n) => self.lift_room(lb, n),
            UiAction::SetPlace(sel, lb, at, heading) => self.set_place(&sel, lb, at, heading),
            UiAction::Floor(f) => {
                self.choose_floor(f);
                Ok(())
            }
            UiAction::FloorStep(by) => {
                self.step_floor(by);
                Ok(())
            }
            UiAction::Live(on) => self.set_live(on),
            UiAction::FetchDatabase => self.fetch_database(),
            UiAction::Play if self.content.begun => self.play_month(),
            UiAction::Play => self.play(&[], false).map(|_| ()),
            UiAction::StopPlay => {
                self.stop_month();
                self.stop_play();
                Ok(())
            }
            UiAction::UiScale(scale) => {
                self.set_ui_scale(scale);
                Ok(())
            }
            UiAction::Nearby(i) => self.nearby_go(i),
            UiAction::Quest(a) => self.quest_action(a),
            UiAction::Loot(a) => self.loot_action(a),
            UiAction::Talk(w) => self.try_talk(&w),
            UiAction::NewWeenie(copy_of) => {
                self.open_creator(copy_of);
                Ok(())
            }
            UiAction::MakeWeenie => {
                // Why it made nothing is said in the dialog.
                let _ = self.make_weenie();
                Ok(())
            }
            UiAction::DestinationHere(w) => self.destination_here(&w),
            UiAction::DestinationDungeon(w, lb) => self.destination_dungeon(&w, lb),
            // The form is hidden: Edit Content has it.
            UiAction::EditWeenie(w, _) if self.content.hides() => self.weenie_in_content(&w),
            UiAction::EditWeenie(w, field) => {
                self.edit_weenie(&w, field);
                Ok(())
            }
            UiAction::PutBackSaved(w) => self.put_back_saved(&w),
            UiAction::PutBackServer(c) => self.put_back_server(c),
            UiAction::DeleteWeenie(w) => self.delete_weenie(&w),
            UiAction::DeleteWeenieWithUses(w) => self.delete_weenie_with_uses(&w),
            UiAction::KeepWeenie => {
                self.definition.delete_asking = None;
                Ok(())
            }
            UiAction::RemoveInPatch(c, gone) => {
                self.rows_remove(&rows_edit::Removable::Weenie(c), gone)
            }
            UiAction::EditorBack => {
                self.editor.back();
                Ok(())
            }
            UiAction::EditorForward => {
                self.editor.forward();
                Ok(())
            }
            UiAction::FindUsages(w) => {
                self.find_usages(&w);
                Ok(())
            }
            UiAction::FindingAt(w, line) => {
                self.jump_to_line(&w, line);
                Ok(())
            }
            UiAction::Link(child, target) => self.link_spawn(&child, target.as_ref()),
            UiAction::PickLinkTarget(child) => {
                self.links.picking = child;
                Ok(())
            }
            UiAction::GoToSpawn(file, guid) => {
                // Wherever it stands: its landblock's spawns are shown once the camera is there.
                if let Some(s) = self.session.spawn(&file, &guid) {
                    self.selection = Some(Selection::Spawn { file, guid });
                    self.also.clear();
                    let cell = u16::try_from(s.cell & 0xFFFF).ok();
                    self.go_to(s.landblock(), s.frame.origin, cell, 12.0);
                }
                Ok(())
            }
            UiAction::EnterDungeon(lb) => self.enter_dungeon(lb),
            UiAction::NewDungeon(near) => self.new_dungeon(near).map(|_| ()),
            UiAction::LeaveDungeon => {
                self.leave_dungeon();
                Ok(())
            }
            UiAction::NameDungeon(lb, name) => {
                self.dungeon_list.naming = None;
                self.name_dungeon(lb, &name)
            }
            UiAction::DungeonLook(lb, of) => self.choose_dungeon_look(lb, of),
            UiAction::OpenCharacters => {
                self.open_characters();
                Ok(())
            }
            UiAction::EditContent(w) => match w {
                Some(w) => self.weenie_in_content(&w),
                None => self.edit_content(None),
            },
            UiAction::ContentTools(shown) => self.show_content_tools(shown),
            UiAction::ReadAgain => self.read_world_again(),
            UiAction::ReadLater => {
                self.read_world_later();
                Ok(())
            }
            UiAction::OpenTab(tab) => {
                match tab {
                    Tab::Rows => self.open_rows(),
                    Tab::Rules => self.open_rules(),
                    Tab::Areas => self.open_areas(),
                    Tab::Tables => self.open_tables(),
                    Tab::History => self.open_history(),
                    _ => {}
                }
                Ok(())
            }
            UiAction::ChooseRecipe(name) => self.characters.select(&name),
            UiAction::NewRecipe(name) => self.new_character(&name),
            UiAction::DeleteRecipe(name) => self.characters.delete(&name),
            UiAction::RecipeChanged => self.characters.save(),
            UiAction::ResetCharacter => self.reset_character(),
            UiAction::SaveArchetype(name) => self.characters.save_own(&name).map(|_| {
                self.characters.own_name.clear();
                self.panels.message = self.say_with("characters.own_saved", &[("name", &name)]);
            }),
            UiAction::ExportCharacter => self.export_character(),
            UiAction::ReplaceCharacter(name) => {
                self.characters.replace_asked = None;
                self.characters.replace_ok = Some(name);
                self.play(&[], false).map(|_| ())
            }
            UiAction::PlayOptions(o) => {
                self.play_options = o;
                play::write_play_options(&self.live_args.playtest.join("client"), o)
            }
            UiAction::Save => self.save(),
            UiAction::SaveMine => {
                self.session.keep_mine();
                self.save()
            }
            UiAction::TakeDisk => self.take_disk(),
            UiAction::SaveAndClose => {
                self.asks_close = false;
                let saved = self.save();
                self.leaves = saved.is_ok();
                saved
            }
            UiAction::CloseUnsaved => {
                self.leaves = true;
                Ok(())
            }
            UiAction::KeepOpen => {
                self.asks_close = false;
                Ok(())
            }
            UiAction::LeaveUnsaved => {
                self.asks_which = false;
                Ok(())
            }
            UiAction::Delete => self.delete_selected(),
            // Escape lets go of a picking first.
            UiAction::Deselect if self.links.picking.is_some() => {
                self.links.picking = None;
                Ok(())
            }
            UiAction::Deselect => {
                self.selection = None;
                self.also.clear();
                self.panels.line_from = None;
                self.stamps.mode = StampMode::Off;
                self.stamps.start = None;
                // In dungeon mode, the chosen piece, the choice of where to build and a lifted room
                // are let go too: a click selects again.
                if self.dungeon.is_some() {
                    self.kit.chosen = None;
                    self.kit.hover_fit = None;
                    self.layout.target = None;
                    self.layout.moving = None;
                }
                Ok(())
            }
            UiAction::ToggleWalk => self.set_walking(!self.walking),
            UiAction::TopDown => self.toggle_top_down(),
            UiAction::Speed(steps) => {
                let mut c = self.camera;
                c.change_speed(steps);
                self.set_speed(c.speed);
                Ok(())
            }
            UiAction::Collide => {
                self.collide = !self.collide;
                Ok(())
            }
            UiAction::Axes => {
                self.panels.local_axes = !self.panels.local_axes;
                Ok(())
            }
            UiAction::MoveTo(to) => self.move_selection_to(to),
            UiAction::Snap => {
                if let Some((lb, x, y)) = landblock_of(self.camera.position) {
                    if let Some(g) = self.session.ground(lb, x, y) {
                        self.camera.snap(g);
                    }
                }
                Ok(())
            }
            UiAction::Model(m) => self.choose_model(m),
            UiAction::Brush(b) => {
                self.panels.radius = match (self.scenery_spacing(), b) {
                    (Some(spacing), Brush::Scenery(_)) => {
                        lyceum_foundry::brush::step_scenery_radius(spacing, self.panels.radius, 0)
                    }
                    _ => lyceum_foundry::brush::chosen_radius(
                        &self.session.grid(),
                        self.panels.brush,
                        b,
                        self.panels.radius,
                    ),
                };
                self.panels.brush = b;
                if !self.panels.shape.fits(b) {
                    self.panels.shape = Shape::Brush;
                }
                self.panels.line_from = None;
                self.mode = Mode::Terrain;
                Ok(())
            }
            UiAction::StampMode(mode) => {
                self.stamps.mode = mode;
                if mode != StampMode::Selecting {
                    self.stamps.start = None;
                }
                self.mode = Mode::Terrain;
                Ok(())
            }
            UiAction::StampCopy(clone) => self.copy_stamp(clone),
            UiAction::StampTurn => {
                self.stamps.turns = (self.stamps.turns + 1) % 4;
                Ok(())
            }
            UiAction::StampSave(name) => self.save_stamp(&name),
            UiAction::StampLoad(name) => self.load_stamp(&name),
            UiAction::StampDelete(name) => self.delete_stamp(&name),
            UiAction::HeightmapExport => self.export_heightmap(),
            UiAction::HeightmapImport => self.import_heightmap(),
            UiAction::Shape(shape) => {
                self.panels.shape = if shape.fits(self.panels.brush) {
                    shape
                } else {
                    Shape::Brush
                };
                self.panels.line_from = None;
                Ok(())
            }
            UiAction::Radius(steps) => {
                self.panels.radius = match (self.scenery_spacing(), self.panels.brush) {
                    (Some(spacing), Brush::Scenery(_)) => {
                        lyceum_foundry::brush::step_scenery_radius(
                            spacing,
                            self.panels.radius,
                            steps,
                        )
                    }
                    _ => lyceum_foundry::brush::step_radius(
                        &self.session.grid(),
                        self.panels.brush,
                        self.panels.radius,
                        steps,
                    ),
                };
                Ok(())
            }
            UiAction::Amount(d) => {
                self.panels.brush = step_brush(self.panels.brush, d);
                Ok(())
            }
            UiAction::Category(c) => {
                match c {
                    Some(c) => {
                        if !self.panels.kinds.remove(&c) {
                            self.panels.kinds.insert(c);
                        }
                    }
                    None => self.panels.kinds.clear(),
                }
                Ok(())
            }
            UiAction::Tag(t) => {
                self.panels.tag = t;
                Ok(())
            }
            UiAction::TagModel(m, t, on) => self.tag_model(m, &t, on),
            UiAction::Form(w, e) => self.form_edit(&w, &e),
            UiAction::Forms(w, e) => self.form_edits(&w, &e),
            UiAction::ShowWeenie => {
                self.show_weenie();
                Ok(())
            }
            UiAction::WeenieCategory(c) => {
                self.panels.weenie_category = c;
                Ok(())
            }
            UiAction::FlyTo(x, y) => self.fly_to(x, y),
            UiAction::MapZoom(f) => {
                self.panels.map_zoom =
                    (self.panels.map_zoom * f).clamp(self.panels.map_min_zoom, 64.0);
                Ok(())
            }
            UiAction::Weenie(wn) => {
                self.panels.weenie = Some(wn);
                self.mode = Mode::Spawn;
                // The form shows the spawn tool's weenie, not a spawn that happens to be chosen.
                if matches!(self.selection, Some(Selection::Spawn { .. })) {
                    self.selection = None;
                    self.also.clear();
                }
                Ok(())
            }
            UiAction::Vertex(field, d) => self.step_vertex(field, d),
            UiAction::SnapStatic => self.snap_selected(),
            UiAction::GoToPlace(place) => {
                self.go_to_place(&place);
                Ok(())
            }
            UiAction::GoToText(text) => {
                if self.go_to_text(&text) {
                    Ok(())
                } else {
                    Err(self.say_with("goto.nothing", &[("text", &text)]))
                }
            }
            UiAction::AddBookmark(name) => {
                self.add_bookmark(&name);
                Ok(())
            }
            UiAction::RemoveBookmark(i) => {
                self.remove_bookmark(i);
                Ok(())
            }
            UiAction::GoTo(lb, at) => {
                self.look_at(lb, at, 40.0, self.camera.yaw.to_degrees(), -35.0);
                Ok(())
            }
        };
        if let Err(e) = result {
            self.panels.message.clone_from(&e);
            self.panels.message_seen = e;
            self.panels.message_until = if refusal {
                Until::Fits
            } else {
                Until::Edit(self.stats.edits)
            };
        }
    }

    /// Write `line` to the editor's log (and the program's), without showing it in the status
    /// bar.
    pub(super) fn log_line(&mut self, line: String) {
        tracing::info!("{line}");
        self.log.push(line);
        if self.log.len() > LOG_LINES {
            self.log.remove(0);
        }
    }

    /// The status bar's message, gone once what it says stops being true: a refusal to set a
    /// piece down once its ghost fits (or it is let go), the playtest starting once it is in the
    /// world, anything else at the next edit.
    fn settle_message(&mut self) {
        if !self.panels.message.is_empty() && self.panels.message != self.log_last {
            self.log_last.clone_from(&self.panels.message);
            self.log.push(self.panels.message.clone());
            if self.log.len() > LOG_LINES {
                self.log.remove(0);
            }
        }
        if self.panels.message != self.panels.message_seen {
            self.panels.message_seen.clone_from(&self.panels.message);
            self.panels.message_until = if self.panels.message == self.say("play.waiting") {
                Until::Entered
            } else {
                Until::Edit(self.stats.edits)
            };
            return;
        }
        let gone = match self.panels.message_until {
            Until::Edit(n) => self.stats.edits != n,
            Until::Fits => {
                self.dungeon.is_none()
                    || (self.kit.chosen.is_none() && self.layout.target.is_none())
                    || self.layout.ghost.as_ref().is_some_and(layout::Ghost::fits)
            }
            Until::Entered => {
                self.play_in_world() || (self.playing.is_none() && self.waiting_play.is_none())
            }
        };
        if gone && !self.panels.message.is_empty() {
            self.panels.message.clear();
            self.panels.message_seen.clear();
        }
    }

    /// The indoor cells the drawn world holds, and how many meshes the body's cell is drawn
    /// with (none while the camera flies or the body is outdoors).
    pub fn cells_drawn(&mut self) -> (BTreeSet<u32>, usize) {
        let r = self.core.present.as_any_mut().downcast_mut::<Renderer>();
        match (
            r.and_then(|r| r.world_mut_and_gpu().0),
            self.core.world.as_ref(),
        ) {
            (Some(draw), Some(ws)) => (
                draw.interior_looks().keys().map(|c| c.0).collect(),
                draw.env_cell_counts(ws).1,
            ),
            _ => (BTreeSet::new(), 0),
        }
    }

    /// Hold the pointer by `host` while the right button turns the camera, in place of the
    /// window's hold.
    pub fn hold_pointer_by(&mut self, host: Box<dyn dereth_client_shell::pointer::HostPointer>) {
        self.end_look();
        self.look_drag = look_drag::LookDrag::new(host);
    }

    /// Whether the pointer is held while the right button turns the camera.
    #[must_use]
    pub fn holds_pointer(&self) -> bool {
        self.look_drag.holds()
    }

    /// End the right button's turn of the camera, if one goes on: the pointer shown again where
    /// it began.
    pub(super) fn end_look(&mut self) {
        self.look_drag.end();
        self.look = None;
    }

    /// The panels' scale the monitor the window is on asks for: its scale factor, as the nearest
    /// of the editor's scales; 100% with no window.
    #[must_use]
    pub fn monitor_scale(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a scale factor, a small number
        self.core
            .window
            .raw_handle()
            .and_then(dereth_desktop::platform::window::cursor_window)
            .and_then(|w| w.upgrade())
            .map_or(1.0, |w| crate::gui::nearest_scale(w.scale_factor() as f32))
    }

    /// The panels' scale, pixels to the point.
    #[must_use]
    pub fn ui_scale(&self) -> f32 {
        self.gui.scale()
    }

    /// Draw the panels at `scale` (the nearest of the editor's scales), say so in the status bar
    /// for a moment, and keep it for the next start.
    pub fn set_ui_scale(&mut self, scale: f32) {
        let scale = crate::gui::nearest_scale(scale);
        self.gui.set_scale(scale);
        self.ui_scale_note = UI_SCALE_NOTE_FRAMES;
        if let Some(path) = &self.ui_scale_file {
            if let Err(e) = crate::gui::write_scale(path, scale) {
                tracing::warn!("{}: {e}", path.display());
            }
        }
    }

    /// The panels' scale as the status bar shows it while it has just changed.
    #[must_use]
    pub fn ui_scale_note(&self) -> Option<String> {
        (self.ui_scale_note > 0)
            .then(|| self.say_with("status.ui_scale", &[("n", &percent(self.gui.scale()))]))
    }

    /// What a key pressed with Ctrl does to the panels' scale: `=` (or the keypad's `+`) a step
    /// bigger, `-` a step smaller, `0` back to the monitor's.
    fn scale_key(&self, vk: u32, ctrl: bool) -> Option<UiAction> {
        if !ctrl {
            return None;
        }
        let now = self.gui.scale();
        Some(UiAction::UiScale(match vk {
            0xBB | 0x6B => crate::gui::step_scale(now, 1),
            0xBD | 0x6D => crate::gui::step_scale(now, -1),
            0x30 | 0x60 => self.monitor_scale(),
            _ => return None,
        }))
    }

    /// A message of the editor's, in its text.
    pub(crate) fn say(&self, key: &str) -> String {
        self.text.table().get(key).to_owned()
    }

    /// A message of the editor's, in its text, with what it names filled in.
    pub(crate) fn say_with(&self, key: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
        self.text.table().fill(key, values)
    }

    /// The indoor cells the last frame drew, each with the screen area (pixels) it was drawn
    /// through: from outdoors its building's doorways, from inside the room around the camera.
    pub fn cells_seen(&mut self) -> BTreeMap<u32, f32> {
        let Some(r) = self.core.present.as_any_mut().downcast_mut::<Renderer>() else {
            return BTreeMap::new();
        };
        let Some(draw) = r.world_mut_and_gpu().0 else {
            return BTreeMap::new();
        };
        let area = |poly: &[(f32, f32)]| {
            let n = poly.len();
            (0..n)
                .map(|i| {
                    let (a, b) = (poly[i], poly[(i + 1) % n]);
                    a.0 * b.1 - b.0 * a.1
                })
                .sum::<f32>()
                .abs()
                / 2.0
        };
        draw.drawn_cells()
            .unwrap_or_default()
            .into_iter()
            .map(|c| {
                let seen = draw
                    .cell_view_polys(dereth_primitives::CellId(c))
                    .iter()
                    .map(|p| area(p))
                    .sum();
                (c, seen)
            })
            .collect()
    }

    /// The indoor cell the flying camera is in, and whether it is seen from outside; `None`
    /// outdoors.
    pub fn camera_cell(&mut self) -> Option<(dereth_primitives::CellId, bool)> {
        let mut blocks = Vec::new();
        if let Some(d) = self.dungeon_block {
            blocks.push(d);
        }
        if let Some((lb, ..)) = landblock_of(self.camera.position) {
            blocks.push(lb);
        }
        for (k, lb) in blocks.into_iter().enumerate() {
            // The two landblocks asked of last, the dungeon's and the camera's, kept.
            let i = match self.rooms.iter().position(|(at, _)| *at == lb) {
                Some(i) => i,
                None => {
                    if self.rooms.len() >= 2 {
                        self.rooms.remove(0);
                    }
                    self.stats.room_reads += 1;
                    self.rooms.push((lb, self.session.cell_shapes(lb)));
                    self.rooms.len() - 1
                }
            };
            let o = pick::block_origin(lb);
            let p = self.camera.position;
            let local = Vec3::new(p.x - o.x, p.y - o.y, p.z - o.z);
            let room = self.rooms[i]
                .1
                .iter()
                .find(|r| r.holds(local))
                .map(|r| (r.index, r.seen_outside));
            if k == 0 && self.dungeon_block == Some(lb) {
                self.in_dungeon = room.is_some();
            }
            if let Some((index, seen)) = room {
                return Some((
                    dereth_primitives::CellId((u32::from(lb) << 16) | u32::from(index)),
                    seen,
                ));
            }
        }
        None
    }

    /// What a click in the world may select: in a dungeon, its rooms and what stands in them,
    /// never the land (a dungeon's landblock has ground the world view does not draw there, often
    /// at the height of its floors); elsewhere everything.
    #[must_use]
    pub fn pick_mask(&self) -> Mask {
        if self.dungeon.is_some() {
            Mask {
                ground: false,
                statics: false,
                buildings: false,
                ..Mask::ALL
            }
        } else {
            Mask::ALL
        }
    }

    /// The room the world view draws the dungeon being edited from while the camera is outside
    /// its rooms: the one nearest the camera, so every room it reaches is drawn and nothing else.
    fn dungeon_view_cell(&mut self) -> Option<(dereth_primitives::CellId, bool)> {
        let lb = self.dungeon_mode()?;
        let o = pick::block_origin(lb);
        let p = self.camera.position;
        let local = Vec3::new(p.x - o.x, p.y - o.y, p.z - o.z);
        let cells = self.cells_of(lb);
        let n = cells
            .iter()
            .filter(|(_, c)| c.frame.origin.z > lyceum_foundry::cells::CLOSED_DEPTH + 1.0)
            .min_by(|a, b| {
                let d = |c: &EnvCell| {
                    let o = c.frame.origin;
                    (o.x - local.x).powi(2) + (o.y - local.y).powi(2) + (o.z - local.z).powi(2)
                };
                d(a.1).total_cmp(&d(b.1))
            })
            .map(|(n, _)| *n)?;
        Some((
            dereth_primitives::CellId((u32::from(lb) << 16) | u32::from(n)),
            false,
        ))
    }

    /// Whether the world view draws every room the room it draws from reaches, whatever the camera
    /// sees through its doorways: a dungeon seen from outside, all of it.
    fn draw_every_room(&mut self, every: bool) {
        if let Some(draw) = self
            .core
            .present
            .as_any_mut()
            .downcast_mut::<Renderer>()
            .and_then(|r| r.world_mut())
        {
            draw.cfg.whole_interior = every;
        }
    }

    /// The cell the walking body is in.
    #[must_use]
    pub fn body_cell(&self) -> Option<u32> {
        self.core
            .world
            .as_ref()
            .and_then(|ws| ws.character.as_ref())
            .map(|c| c.position().cell.0)
    }

    /// Fly or walk.
    ///
    /// # Errors
    /// The body will not build.
    pub fn set_walking(&mut self, walk: bool) -> Result<(), String> {
        if walk == self.walking {
            return Ok(());
        }
        if walk {
            // The body walks from where the camera was before it looked down from above.
            if self.top_down.is_some() {
                self.toggle_top_down()?;
            }
            let Some((lb, x, y)) = self.work_block() else {
                return Err(self.say("messages.off_world"));
            };
            // In the cell the camera is in, on its floor; else on the ground under it.
            let local_z = self.camera.position.z - lyceum_foundry::pick::block_origin(lb).z;
            let (cell, z) = match self.session.cell_at(lb, Vec3::new(x, y, local_z)) {
                Some((c, floor)) => ((u32::from(lb) << 16) | u32::from(c), floor),
                None => (
                    (u32::from(lb) << 16) | lyceum_foundry::edit::outdoor_cell(x, y),
                    self.session
                        .ground(lb, x, y)
                        .unwrap_or(self.camera.position.z),
                ),
            };
            let region = self
                .session
                .region()
                .cloned()
                .ok_or("the world has no region")?;
            let store = Arc::clone(&self.core.store);
            let present = &mut self.core.present;
            let world = &mut self.core.world;
            let (Some(r), Some(ws)) = (
                present.as_any_mut().downcast_mut::<Renderer>(),
                world.as_mut(),
            ) else {
                return Err("no world is drawn".into());
            };
            let (draw, gpu) = r.world_mut_and_gpu();
            let draw = draw.ok_or("no world is drawn")?;
            draw.attach_character(ws, &store, &region, gpu)
                .map_err(|e| e.to_string())?;
            if let Some(c) = ws.character.as_mut() {
                c.teleport(Position::new(
                    dereth_primitives::CellId(cell),
                    Frame::new(
                        Vec3::new(x, y, z),
                        lyceum_foundry::compile::heading_quat(-self.camera.yaw.to_degrees()),
                    ),
                ));
            }
            self.walking = true;
            self.walk_speed();
            // The run word set from the run-by-default option, as taking control does: the body
            // runs, and Shift held walks it.
            self.core
                .inject_action(Action::end(movement::TOGGLE_RUN_WALK));
        } else {
            self.held = Held::default();
            self.keys.held = Held::default();
            if self.shift_walking {
                self.shift_walking = false;
                self.core
                    .inject_action(Action::end(movement::TOGGLE_RUN_WALK));
            }
            let eye = self.eye();
            if let Some(ws) = self.core.world.as_mut() {
                ws.character = None;
            }
            self.camera.position = eye;
            self.walking = false;
        }
        Ok(())
    }

    /// Fly at speed `step` of [`crate::camera::SPEEDS`] where the camera is now, indoors or
    /// outdoors: kept for there.
    pub fn set_speed(&mut self, step: usize) {
        self.speeds.set(&mut self.camera, step);
        self.walk_speed();
    }

    /// Give the walking body the speed the camera flies at, as its run rate, and a Jump skill,
    /// as the editor's body has no character behind it.
    fn walk_speed(&self) {
        if let Some(c) = self.core.world.as_ref().and_then(|w| w.character.as_ref()) {
            c.hold_run_rate(Some(self.camera.run_rate()));
            c.hold_jump_skill(Some(JUMP_SKILL));
        }
    }

    /// The camera `distance` meters back from `at` (landblock meters of `lb`) along its heading,
    /// outdoors.
    fn go_outdoors(&mut self, lb: u16, at: Vec3, distance: f32) {
        // No room is looked for the camera in first any more.
        self.dungeon_block = None;
        self.in_dungeon = false;
        self.rooms.clear();
        let yaw = self.camera.yaw.to_degrees();
        self.look_at(lb, at, distance, yaw, -30.0);
        // Over a hill that is between, looking down at it all the same.
        let Some((lb, x, y)) = self.work_block() else {
            return;
        };
        let Some(ground) = self.session.ground(lb, x, y) else {
            return;
        };
        let lowest = pick::block_origin(lb).z + ground + OVER_GROUND;
        let rise = lowest - self.camera.position.z;
        if rise > 0.0 {
            let down = 30f32.to_radians();
            let (out, up) = (distance * math::cosf(down), distance * math::sinf(down));
            self.camera.position.z = lowest;
            self.camera.pitch = -math::atan2f(up + rise, out);
        }
    }

    /// Put the camera `distance` meters from `at` (landblock meters of `lb`), looking at it along
    /// `yaw` and `pitch` (degrees).
    pub fn look_at(&mut self, lb: u16, at: Vec3, distance: f32, yaw: f32, pitch: f32) {
        let target = add(pick::block_origin(lb), at);
        let mut c = FlyCamera::new(target, yaw.to_radians(), pitch.to_radians());
        c.speed = self.camera.speed;
        let f = c.forward();
        c.position = Vec3::new(
            target.x - f.x * distance,
            target.y - f.y * distance,
            target.z - f.z * distance,
        );
        self.camera = c;
    }

    /// Go to what stands at `at` (landblock meters of `lb`): outdoors, the camera `distance` meters
    /// back from it along the camera's heading, looking down at it; in a room (`cell`, else the
    /// room the point is in), the camera in that room, as far back from it as the room allows,
    /// so the world is drawn from inside the room round it.
    pub fn go_to(&mut self, lb: u16, at: Vec3, cell: Option<u16>, distance: f32) {
        if self.walking {
            let _ = self.set_walking(false);
        }
        let cell = cell
            .filter(|c| *c >= lyceum_foundry::cells::FIRST_CELL)
            .or_else(|| {
                self.session
                    .cell_at(lb, Vec3::new(at.x, at.y, at.z + 0.3))
                    .map(|(c, _)| c)
            });
        let Some(cell) = cell else {
            self.go_outdoors(lb, at, distance);
            return;
        };
        self.dungeon_block = Some(lb);
        self.rooms.clear();
        let shapes = self.session.cell_shapes(lb);
        let room = shapes.iter().find(|s| s.index == cell);
        let (s, c) = (
            dereth_primitives::num::math::sinf(self.camera.yaw),
            dereth_primitives::num::math::cosf(self.camera.yaw),
        );
        // Back along the camera's heading, and up: the farthest the room holds.
        let eye = room.and_then(|r| {
            [6.0f32, 4.5, 3.0, 2.0, 1.2, 0.6]
                .into_iter()
                .find_map(|back| {
                    [1.8f32, 1.2, 0.6].into_iter().find_map(|up| {
                        let e = Vec3::new(at.x + s * back, at.y - c * back, at.z + up);
                        r.holds(e).then_some(e)
                    })
                })
        });
        let eye = match eye {
            Some(e) => e,
            None => {
                // The middle of the room, when no place near the thing is in it.
                if self.fly_into_cell(lb, cell).is_err() {
                    let yaw = self.camera.yaw.to_degrees();
                    self.look_at(lb, at, distance, yaw, -30.0);
                    return;
                }
                let (p, o) = (self.camera.position, pick::block_origin(lb));
                Vec3::new(p.x - o.x, p.y - o.y, p.z - o.z)
            }
        };
        let look = Vec3::new(at.x - eye.x, at.y - eye.y, at.z + 0.5 - eye.z);
        let flat = (look.x * look.x + look.y * look.y).sqrt();
        let yaw = if flat > 1e-3 {
            dereth_primitives::num::math::atan2f(-look.x, look.y)
        } else {
            self.camera.yaw
        };
        let pitch = dereth_primitives::num::math::atan2f(look.z, flat.max(1e-3));
        let mut camera = FlyCamera::new(add(pick::block_origin(lb), eye), yaw, pitch);
        camera.speed = self.camera.speed;
        self.camera = camera;
    }

    /// Take every selected static and spawn away, as one step. A pack's own statics in one file
    /// go from the last entry back, so each names its entry as it still is.
    fn delete_selected(&mut self) -> Result<(), String> {
        // In dungeon mode, a room: its piece, with what stands in it.
        if let (Some(Selection::Cell { landblock, cell }), true) =
            (self.selection.clone(), self.dungeon.is_some())
        {
            return self.delete_room(landblock, cell);
        }
        // A building: a dropped one is taken away with everything that came with it.
        if let Some(Selection::Building { landblock, index }) = self.selection {
            self.apply(&Op::RemoveBuilding { landblock, index }, false)?;
            self.selection = None;
            self.also.clear();
            return Ok(());
        }
        let all: Vec<Selection> = self.selection.iter().chain(&self.also).cloned().collect();
        let mut statics: Vec<(u16, StaticOrigin)> = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        let mut server: Vec<(PathBuf, String)> = Vec::new();
        let mut in_cells: Vec<(u16, u16, usize)> = Vec::new();
        for s in all {
            match s {
                Selection::CellStatic {
                    landblock,
                    cell,
                    index,
                } => in_cells.push((landblock, cell, index)),
                Selection::Static { landblock, index } => {
                    let which = self
                        .session
                        .origins(landblock)
                        .get(index)
                        .cloned()
                        .ok_or_else(|| self.say("messages.static_gone"))?;
                    statics.push((landblock, which));
                }
                Selection::Spawn { file, guid }
                    if self.session.override_landblock(&file).is_some() =>
                {
                    server.push((file, guid));
                }
                Selection::Spawn { file, .. } if !files.contains(&file) => files.push(file),
                _ => {}
            }
        }
        let entry = |w: &StaticOrigin| match w {
            StaticOrigin::Pack { entry, .. } => *entry,
            StaticOrigin::Base(_) => 0,
        };
        statics.sort_by_key(|(lb, w)| (*lb, std::cmp::Reverse(entry(w))));
        let mut ops: Vec<Op> = statics
            .into_iter()
            .map(|(landblock, which)| Op::RemoveStatic { landblock, which })
            .collect();
        // A cell's from its last: each one's place is the same after the ones past it go.
        in_cells.sort_by_key(|(lb, cell, index)| (*lb, *cell, std::cmp::Reverse(*index)));
        ops.extend(
            in_cells
                .into_iter()
                .map(|(landblock, cell, index)| Op::RemoveCellStatic {
                    landblock,
                    cell,
                    index,
                }),
        );
        ops.extend(files.into_iter().map(|file| Op::RemoveSpawn { file }));
        ops.extend(
            server
                .into_iter()
                .map(|(file, guid)| Op::RemoveServerSpawn { file, guid }),
        );
        if ops.is_empty() {
            return Ok(());
        }
        let op = if ops.len() == 1 {
            ops.remove(0)
        } else {
            Op::Batch(ops)
        };
        self.apply(&op, false)?;
        self.selection = None;
        self.also.clear();
        Ok(())
    }

    /// Set `sel` (in landblock `lb`) to stand at `at` (landblock meters), facing `heading`
    /// degrees clockwise from north: one step.
    ///
    /// # Errors
    /// What the session refuses.
    pub fn set_place(
        &mut self,
        sel: &Selection,
        lb: u16,
        at: Vec3,
        heading: f32,
    ) -> Result<(), String> {
        let op = match sel {
            Selection::Static { index, .. } => {
                let which = self
                    .session
                    .origins(lb)
                    .get(*index)
                    .cloned()
                    .ok_or_else(|| self.say("messages.static_gone"))?;
                Op::MoveStatic {
                    landblock: lb,
                    which,
                    at: Some(Place {
                        x: at.x,
                        y: at.y,
                        z: Height::At(at.z),
                    }),
                    rotation: Some(Rotation::Heading(heading)),
                }
            }
            Selection::CellStatic { cell, index, .. } => Op::MoveCellStatic {
                landblock: lb,
                cell: *cell,
                index: *index,
                at: [at.x, at.y, at.z],
                rotation: Some(Rotation::Heading(heading)),
            },
            Selection::Spawn { file, guid } => Op::MoveSpawn {
                file: file.clone(),
                guid: guid.clone(),
                origin: at,
                heading,
            },
            Selection::Building { index, .. } => self
                .session
                .move_building(lb, *index, [at.x, at.y, at.z], Rotation::Heading(heading))
                .ok_or_else(|| self.say("messages.building_gone"))?,
            _ => return Ok(()),
        };
        self.apply(&op, false)?;
        Ok(())
    }

    fn snap_selected(&mut self) -> Result<(), String> {
        let Some(Selection::Static { landblock, index }) = self.selection.clone() else {
            return Ok(());
        };
        let (_, f) = self
            .static_frame(landblock, index)
            .ok_or_else(|| self.say("messages.static_gone"))?;
        let which = self
            .session
            .origins(landblock)
            .get(index)
            .cloned()
            .ok_or_else(|| self.say("messages.static_gone"))?;
        self.apply(
            &Op::MoveStatic {
                landblock,
                which,
                at: Some(Place {
                    x: f.origin.x,
                    y: f.origin.y,
                    z: Height::Ground,
                }),
                rotation: None,
            },
            false,
        )?;
        Ok(())
    }

    fn step_vertex(&mut self, field: Field, d: i32) -> Result<(), String> {
        let Some(Selection::Vertex { gx, gy }) = self.selection else {
            return Ok(());
        };
        let v = self
            .session
            .vertex(gx, gy)
            .ok_or_else(|| self.say("messages.vertex_gone"))?;
        let (now, max) = match field {
            Field::Height => (i32::from(v.height), 255),
            Field::Terrain => (
                i32::from(v.terrain),
                i32::from(lyceum_foundry::land::GROUND_MAX),
            ),
            Field::Scene => (i32::from(v.scene), 31),
            Field::Road => (i32::from(v.road), 3),
        };
        let value = u16::try_from((now + d).clamp(0, max)).unwrap_or(0);
        if i32::from(value) == now {
            return Ok(());
        }
        self.apply(
            &Op::SetVertices(vec![VertexSet {
                gx,
                gy,
                field,
                value,
            }]),
            false,
        )?;
        Ok(())
    }

    /// The tool of the mode, on the world under the pointer.
    fn world_tool(&mut self) {
        let p = self.input.pointer;
        let result = match self.mode {
            // In dungeon mode too a click only selects: pieces are set down on the grid.
            Mode::Select => self.select_tool(p),
            Mode::Place => {
                if self.input.pressed {
                    self.place_at(p)
                } else {
                    Ok(())
                }
            }
            Mode::Terrain if self.stamps.mode != StampMode::Off => self.stamp_pointer(p),
            Mode::Terrain => match self.panels.shape {
                Shape::Line | Shape::Fill if self.input.pressed => self.shape_at(p),
                Shape::Line | Shape::Fill => Ok(()),
                Shape::Brush if self.input.down => self.brush_at(p),
                Shape::Brush => Ok(()),
            },
            Mode::Spawn => {
                if self.input.pressed {
                    self.spawn_at(p)
                } else {
                    Ok(())
                }
            }
        };
        if let Err(e) = result {
            self.panels.message = e;
        }
    }

    /// The handles of the selected static or spawn, as drawn now.
    #[must_use]
    pub fn handles(&self) -> Option<gizmo::Handles> {
        self.selected_handles().map(|(h, ..)| h)
    }

    /// The selected spawn, as the session reads it now.
    fn selected_spawn(&self) -> Option<lyceum_foundry::edit::Spawn> {
        let Some(Selection::Spawn { file, guid }) = &self.selection else {
            return None;
        };
        self.session
            .spawns()
            .into_iter()
            .find(|s| s.file == *file && s.guid == *guid)
    }

    /// The selected static, spawn or building: its landblock, what a drag moves, and its frame
    /// there now.
    fn selected_member(&self) -> Option<(Selection, u16, Dragged, Frame)> {
        let sel = self.selection.clone()?;
        let (landblock, what, f) = match &sel {
            Selection::Building { landblock, index } => {
                let b = self
                    .session
                    .statics(*landblock)?
                    .buildings
                    .get(*index)?
                    .clone();
                (*landblock, Dragged::Building { index: *index }, b.frame)
            }
            Selection::Vertex { .. } | Selection::Cell { .. } => return None,
            other => self.member(other)?,
        };
        Some((sel, landblock, what, f))
    }

    /// The handles of the selected static or spawn as drawn now, its landblock, its frame there,
    /// and what a drag on them moves. While a drag goes on they are drawn where the drag has put
    /// it, whether or not the world has caught up.
    fn selected_handles(&self) -> Option<(gizmo::Handles, u16, Frame, Dragged)> {
        let (sel, landblock, f, what) = self
            .selected_member()
            .map(|(sel, lb, what, f)| (sel, lb, f, what))?;
        let view = self.view()?;
        let shown = self.shown_frame(&sel, f);
        let origin = add(pick::block_origin(landblock), shown.origin);
        let axes = gizmo::axes(shown.rotation, self.panels.local_axes);
        let h = gizmo::handles(&view, self.eye(), origin, &axes)?;
        Some((h, landblock, f, what))
    }

    /// Where selection `sel` (frame `f` in its landblock now) is drawn: where a drag going on has
    /// put it, else where it stands.
    pub(crate) fn shown_frame(&self, sel: &Selection, f: Frame) -> Frame {
        let Some(drag) = &self.drag else {
            return f;
        };
        let Some(change) = drag.want else {
            return f;
        };
        let pivot = add(pick::block_origin(drag.landblock), drag.start.origin);
        let member = std::iter::once((&drag.selection, drag.landblock, &drag.what, &drag.start))
            .chain(drag.group.iter().map(|(s, l, w, st)| (s, *l, w, st)))
            .find(|(s, ..)| *s == sel);
        let Some((_, lb, what, start)) = member else {
            return f;
        };
        let Some(l) = self.landed(lb, what, start, pivot, change) else {
            return f;
        };
        let z = match l.z {
            Height::At(z) => z,
            Height::Ground => self.session.ground(lb, l.at.x, l.at.y).unwrap_or(l.at.z),
        };
        let rotation = if l.turned {
            lyceum_foundry::compile::heading_quat(l.heading)
        } else {
            start.rotation
        };
        Frame::new(Vec3::new(l.at.x, l.at.y, z), rotation)
    }

    /// The dragged things whose drawing in the world has not caught up with the drag, each with
    /// its model and the frame (landblock meters) the drag has put it at: drawn as their edges.
    pub(crate) fn drag_ghosts(&self) -> Vec<(u16, DataId, Frame)> {
        let Some(drag) = &self.drag else {
            return Vec::new();
        };
        if drag.want.is_none() || (drag.want == drag.applied && !self.overlay_busy()) {
            return Vec::new();
        }
        std::iter::once((&drag.selection, drag.landblock, &drag.start))
            .chain(drag.group.iter().map(|(s, l, _, st)| (s, *l, st)))
            .filter_map(|(sel, lb, start)| {
                let model = match sel {
                    Selection::Static { landblock, index } => {
                        self.static_frame(*landblock, *index)?.0
                    }
                    Selection::CellStatic {
                        landblock,
                        cell,
                        index,
                    } => self.cell_static_frame(*landblock, *cell, *index)?.0,
                    Selection::Building { landblock, index } => {
                        self.session.statics(*landblock)?.buildings.get(*index)?.id
                    }
                    Selection::Spawn { .. } => self.selected_spawn_of(sel)?.drawn?,
                    _ => return None,
                };
                Some((lb, model, self.shown_frame(sel, *start)))
            })
            .collect()
    }

    /// The spawn `sel` names, as the session reads it now.
    fn selected_spawn_of(&self, sel: &Selection) -> Option<lyceum_foundry::edit::Spawn> {
        let Selection::Spawn { file, guid } = sel else {
            return None;
        };
        self.session
            .spawns()
            .into_iter()
            .find(|s| s.file == *file && s.guid == *guid)
    }

    /// Whether a write of the scratch overlay is still going on: the world drawn is not yet built
    /// from the last edit.
    fn overlay_busy(&self) -> bool {
        self.write_off_frame
            && self
                .writing
                .as_ref()
                .is_some_and(|w| !w.thread.is_finished())
    }

    fn select_tool(&mut self, p: (f32, f32)) -> Result<(), String> {
        if self.input.pressed {
            if let Some((h, landblock, f, what)) = self.selected_handles() {
                if let Some(handle) = gizmo::handle_at(&h, p) {
                    let from = self.view().ok_or("no view")?.ray(p.0, p.1);
                    let group = self.group_frames();
                    let selection = self.selection.clone().ok_or("no selection")?;
                    self.drag = Some(Drag {
                        handle,
                        selection,
                        landblock,
                        what,
                        from,
                        start: f,
                        axes: gizmo::axes(f.rotation, self.panels.local_axes),
                        stepped: false,
                        want: None,
                        applied: None,
                        group,
                    });
                    return Ok(());
                }
            }
            // A click or a box: which, when the button comes up.
            self.box_from = Some(p);
            return Ok(());
        }
        if self.input.released {
            if let Some(from) = self.box_from.take() {
                let add = self.ctrl || self.keys.shift;
                let (dx, dy) = (p.0 - from.0, p.1 - from.1);
                if dx * dx + dy * dy < BOX_MIN * BOX_MIN {
                    self.click_select(p, add);
                } else {
                    self.box_select(from, p, add);
                }
            }
            // A drag takes the pointer's last place; its edit is made as it ends.
            return self.drag_follow(p);
        }
        if !self.input.down {
            return Ok(());
        }
        self.drag_follow(p)?;
        // What is drawn of the selection follows the pointer every frame; the edit is made once
        // the world is built from the one before, so the edits never queue up behind the drag.
        if let Some(d) = &self.drag {
            if gizmo::step_now(d.want, d.applied, self.overlay_busy(), false) {
                self.drag_step()?;
            }
        }
        Ok(())
    }

    /// Take the drag going on, if any, to the pointer at `p`: what it asks of the selection now.
    fn drag_follow(&mut self, p: (f32, f32)) -> Result<(), String> {
        let Some(drag) = self.drag.clone() else {
            return Ok(());
        };
        let to = self.view().ok_or("no view")?.ray(p.0, p.1);
        let pivot = add(pick::block_origin(drag.landblock), drag.start.origin);
        // What the drag does to the primary, as a move (world meters) or a turn (degrees): every
        // other selected static and spawn takes the same.
        let change = match drag.handle {
            Handle::Turn => gizmo::drag_turn(pivot, &drag.from, &to).map(Change::Turn),
            axis => axis.index().and_then(|i| {
                let dir = drag.axes[i];
                gizmo::drag_along_axis(dir, pivot, &drag.from, &to).map(|d| {
                    Change::Move(
                        Vec3::new(dir.x * d, dir.y * d, dir.z * d),
                        axis == Handle::Z,
                    )
                })
            }),
        };
        if let (Some(change), Some(d)) = (change, self.drag.as_mut()) {
            d.want = Some(change);
        }
        Ok(())
    }

    /// Make the edit the drag asks for now, into the drag's own step of the history. The world is
    /// checked once, when the drag ends.
    fn drag_step(&mut self) -> Result<(), String> {
        let Some(drag) = self.drag.clone() else {
            return Ok(());
        };
        let Some(change) = drag.want else {
            return Ok(());
        };
        let pivot = add(pick::block_origin(drag.landblock), drag.start.origin);
        let mut ops = Vec::new();
        let members = std::iter::once((drag.landblock, drag.what.clone(), drag.start))
            .chain(drag.group.iter().map(|(_, lb, w, f)| (*lb, w.clone(), *f)));
        for (lb, what, start) in members {
            if let Some(op) = self.moved(lb, &what, &start, pivot, change) {
                ops.push(op);
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        let op = if ops.len() == 1 {
            ops.remove(0)
        } else {
            Op::Batch(ops)
        };
        self.dabbing = true;
        let applied = self.apply(&op, drag.stepped);
        self.dabbing = false;
        applied?;
        if let Some(d) = self.drag.as_mut() {
            d.stepped = true;
            d.applied = Some(change);
        }
        Ok(())
    }

    /// End the drag going on, if any: the last of what it asked for made, whatever the world is
    /// doing.
    fn finish_drag(&mut self) -> Result<(), String> {
        let result = match &self.drag {
            Some(d) if gizmo::step_now(d.want, d.applied, self.overlay_busy(), true) => {
                self.drag_step()
            }
            _ => Ok(()),
        };
        self.drag = None;
        result
    }

    /// Put the selection (and the rest of a selection of several, by the same move) at the point
    /// under the pointer, or at the camera, as one step of the history. A thing standing on the
    /// ground stays on it, at the camera on the ground below it; anything else takes the point's
    /// height.
    ///
    /// # Errors
    /// Nothing selected that moves, nothing under the pointer, or a place outside the selection's
    /// landblock.
    pub fn move_selection_to(&mut self, to: MoveTo) -> Result<(), String> {
        let (_, lb, what, f) = self
            .selected_member()
            .ok_or_else(|| self.say("messages.nothing_to_move"))?;
        let (point, exact) = match to {
            MoveTo::Camera => (self.eye(), false),
            MoveTo::Pointer => {
                let p = self.input.pointer;
                let scale = self.gui.scale();
                let in_world = self
                    .world_rect
                    .is_none_or(|r| r.contains(egui::pos2(p.0 / scale, p.1 / scale)));
                let found = if in_world { self.move_point(p) } else { None };
                found.ok_or_else(|| self.say("messages.nothing_under_pointer"))?
            }
        };
        let pivot = add(pick::block_origin(lb), f.origin);
        let change = gizmo::move_to(pivot, point, exact);
        let first = self
            .moved(lb, &what, &f, pivot, change)
            .ok_or_else(|| self.say("messages.outside_landblock"))?;
        let mut ops = vec![first];
        for (_, l, w, start) in self.group_frames() {
            if let Some(op) = self.moved(l, &w, &start, pivot, change) {
                ops.push(op);
            }
        }
        let op = if ops.len() == 1 {
            ops.remove(0)
        } else {
            Op::Batch(ops)
        };
        self.apply(&op, false)?;
        Ok(())
    }

    /// The point under pointer `p` a move puts the selection at (world meters), and whether it
    /// keeps that height exactly: a room's floor, or the top of a static or building, does; the
    /// ground leaves a thing standing on the ground on it.
    fn move_point(&mut self, p: (f32, f32)) -> Option<(Vec3, bool)> {
        if let Some((lb, _, at, _)) = self.cell_point(p) {
            return Some((add(pick::block_origin(lb), at), true));
        }
        let (lb, at, z) = self.place_point(p)?;
        let base = pick::block_origin(lb);
        Some((
            Vec3::new(base.x + at.x, base.y + at.y, at.z),
            matches!(z, Height::At(_)),
        ))
    }

    /// Where `what` (whose frame was `start` in landblock `lb` when the drag began) stands after
    /// `change`, a turn going about `pivot` (world meters). `None` when it would leave its
    /// landblock.
    fn landed(
        &self,
        lb: u16,
        what: &Dragged,
        start: &Frame,
        pivot: Vec3,
        change: Change,
    ) -> Option<Landed> {
        let o = start.origin;
        let base = pick::block_origin(lb);
        let heading = gizmo::heading_of(start.rotation);
        let ground_now = self.session.ground(lb, o.x, o.y);
        let on_ground = ground_now.is_some_and(|g| (o.z - g).abs() < 0.01);
        let (moved, turn) = gizmo::changed_origin(o, base, pivot, change);
        let upright = matches!(change, Change::Move(_, true));
        // What stands in an indoor cell keeps its cell, which may lie outside its landblock's
        // square; what stands outdoors stays in its landblock.
        let indoor = match what {
            Dragged::CellStatic { .. } => true,
            Dragged::Spawn { file, guid } => self
                .session
                .spawns()
                .iter()
                .find(|s| s.file == *file && s.guid == *guid)
                .is_some_and(|s| s.cell & 0xFFFF >= u32::from(lyceum_foundry::cells::FIRST_CELL)),
            _ => false,
        };
        if !indoor && (!(0.0..192.0).contains(&moved.x) || !(0.0..192.0).contains(&moved.y)) {
            return None;
        }
        // One that stood on the ground goes over it; one up or down keeps its height.
        let z = if upright || !on_ground || indoor {
            Height::At(moved.z)
        } else {
            Height::Ground
        };
        Some(Landed {
            at: moved,
            z,
            heading: (heading + turn + 360.0) % 360.0,
            turned: matches!(change, Change::Turn(_)),
        })
    }

    /// The operation that moves or turns `what` (whose frame was `start` in landblock `lb` when
    /// the drag began) by `change`, a turn going about `pivot` (world meters). `None` when it would
    /// leave its landblock.
    fn moved(
        &self,
        lb: u16,
        what: &Dragged,
        start: &Frame,
        pivot: Vec3,
        change: Change,
    ) -> Option<Op> {
        let o = start.origin;
        let Landed {
            at: moved,
            z,
            heading: h,
            turned,
        } = self.landed(lb, what, start, pivot, change)?;
        Some(match what {
            Dragged::Static { which } => Op::MoveStatic {
                landblock: lb,
                which: which.clone(),
                at: (moved != o).then_some(Place {
                    x: moved.x,
                    y: moved.y,
                    z,
                }),
                rotation: turned.then_some(Rotation::Heading(h)),
            },
            // The building, and everything that goes with it, by the same move.
            Dragged::Building { index } => {
                let to_z = match z {
                    Height::At(z) => z,
                    Height::Ground => self.session.ground(lb, moved.x, moved.y).unwrap_or(o.z),
                };
                let rotation = if turned {
                    Rotation::Heading(h)
                } else {
                    let q = start.rotation;
                    Rotation::Quat([q.w, q.x, q.y, q.z])
                };
                self.session
                    .move_building(lb, *index, [moved.x, moved.y, to_z], rotation)?
            }
            Dragged::CellStatic { cell, index } => Op::MoveCellStatic {
                landblock: lb,
                cell: *cell,
                index: *index,
                at: [moved.x, moved.y, moved.z],
                rotation: turned.then_some(Rotation::Heading(h)),
            },
            // A spawn's SQL holds its height, never "on the ground": the ground's is taken now.
            Dragged::Spawn { file, guid } => Op::MoveSpawn {
                file: file.clone(),
                guid: guid.clone(),
                origin: Vec3::new(
                    moved.x,
                    moved.y,
                    match z {
                        Height::At(z) => z,
                        Height::Ground => self.session.ground(lb, moved.x, moved.y).unwrap_or(o.z),
                    },
                ),
                heading: h,
            },
        })
    }

    /// Every selected static and spawn but the primary, with its landblock and its frame now.
    fn group_frames(&self) -> Vec<(Selection, u16, Dragged, Frame)> {
        self.also
            .iter()
            .filter_map(|s| {
                let (lb, what, f) = self.member(s)?;
                Some((s.clone(), lb, what, f))
            })
            .collect()
    }

    /// A selected static's or spawn's landblock, what a drag moves, and its frame now.
    fn member(&self, s: &Selection) -> Option<(u16, Dragged, Frame)> {
        match s {
            Selection::Static { landblock, index } => {
                let (_, f) = self.static_frame(*landblock, *index)?;
                let which = self.session.origins(*landblock).get(*index).cloned()?;
                Some((*landblock, Dragged::Static { which }, f))
            }
            Selection::Spawn { file, guid } => {
                let sp = self
                    .session
                    .spawns()
                    .into_iter()
                    .find(|x| x.file == *file && x.guid == *guid)?;
                Some((
                    sp.landblock(),
                    Dragged::Spawn {
                        file: file.clone(),
                        guid: guid.clone(),
                    },
                    sp.frame,
                ))
            }
            Selection::CellStatic {
                landblock,
                cell,
                index,
            } => {
                let (_, f) = self.cell_static_frame(*landblock, *cell, *index)?;
                Some((
                    *landblock,
                    Dragged::CellStatic {
                        cell: *cell,
                        index: *index,
                    },
                    f,
                ))
            }
            _ => None,
        }
    }

    /// What the pointer at `p` is over, as a selection.
    fn picked(&mut self, p: (f32, f32)) -> Option<Selection> {
        let picked = self.pick_at(p.0, p.1, self.pick_mask())?;
        Some(match picked.hit {
            Hit::Static {
                landblock, index, ..
            } => Selection::Static { landblock, index },
            Hit::Building {
                landblock, index, ..
            } => Selection::Building { landblock, index },
            Hit::Ground { vertex, .. } => Selection::Vertex {
                gx: vertex.0,
                gy: vertex.1,
            },
            Hit::Spawn { index } => {
                let s = &self.session.spawns()[index];
                Selection::Spawn {
                    file: s.file.clone(),
                    guid: s.guid.clone(),
                }
            }
            Hit::CellStatic {
                landblock,
                cell,
                index,
                ..
            } => Selection::CellStatic {
                landblock,
                cell,
                index,
            },
            Hit::Cell {
                landblock, cell, ..
            } => Selection::Cell { landblock, cell },
        })
    }

    /// A click at `p`: what is under it selected, or `adding` (Ctrl or Shift held) a static or
    /// spawn added to the selection, or taken out of it when it is in it already.
    fn click_select(&mut self, p: (f32, f32), adding: bool) {
        if self.pick_link_target(p) {
            return;
        }
        let picked = self.picked(p);
        let groupable = |s: &Selection| {
            matches!(
                s,
                Selection::Static { .. } | Selection::Spawn { .. } | Selection::CellStatic { .. }
            )
        };
        match picked {
            Some(s) if adding && groupable(&s) => {
                if self.selection.as_ref() == Some(&s) {
                    // The primary taken out: the next becomes it.
                    self.selection = if self.also.is_empty() {
                        None
                    } else {
                        Some(self.also.remove(0))
                    };
                } else if let Some(i) = self.also.iter().position(|x| *x == s) {
                    self.also.remove(i);
                } else {
                    if let Some(old) = self.selection.take().filter(groupable) {
                        self.also.push(old);
                    }
                    self.selection = Some(s);
                }
            }
            Some(_) | None if adding => {}
            other => {
                self.selection = other;
                self.also.clear();
            }
        }
    }

    /// A box from `a` to `b` on screen: every static and spawn around the camera standing inside
    /// it selected, or `adding` them to the selection.
    fn box_select(&mut self, a: (f32, f32), b: (f32, f32), adding: bool) {
        let Some(view) = self.view() else {
            return;
        };
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let inside = |p: Vec3| {
            view.project(p)
                .is_some_and(|(x, y)| (x0..=x1).contains(&x) && (y0..=y1).contains(&y))
        };
        let mut found = Vec::new();
        for lb in self.near_blocks() {
            let o = pick::block_origin(lb);
            if let Some(info) = self.session.statics(lb) {
                let n = self.session.origins(lb).len().min(info.objects.len());
                for (index, obj) in info.objects.iter().enumerate().take(n) {
                    if inside(add(o, obj.frame.origin)) {
                        found.push(Selection::Static {
                            landblock: lb,
                            index,
                        });
                    }
                }
            }
            for (cell, c) in self.cells_of(lb).iter() {
                let cell = *cell;
                for (index, obj) in c.static_objects.iter().enumerate() {
                    if inside(add(o, obj.frame.origin)) {
                        found.push(Selection::CellStatic {
                            landblock: lb,
                            cell,
                            index,
                        });
                    }
                }
            }
        }
        for s in self.session.spawns() {
            if inside(add(pick::block_origin(s.landblock()), s.frame.origin)) {
                found.push(Selection::Spawn {
                    file: s.file.clone(),
                    guid: s.guid.clone(),
                });
            }
        }
        if !adding {
            self.selection = None;
            self.also.clear();
        }
        for s in found {
            if self.selection.as_ref() == Some(&s) || self.also.contains(&s) {
                continue;
            }
            match &self.selection {
                Some(
                    Selection::Static { .. }
                    | Selection::Spawn { .. }
                    | Selection::CellStatic { .. },
                ) => self.also.push(s),
                _ => self.selection = Some(s),
            }
        }
    }

    /// The ground under the pointer: its landblock, its meters there, and its height.
    fn ground_at(&mut self, p: (f32, f32)) -> Option<(u16, Vec3)> {
        let hit = self.pick_at(p.0, p.1, Mask::GROUND)?;
        let Hit::Ground { point, .. } = hit.hit else {
            return None;
        };
        let (lb, x, y) = landblock_of(point)?;
        Some((lb, Vec3::new(x, y, point.z)))
    }

    /// With the body or the flying camera in an indoor cell, or in dungeon mode: the cell and the
    /// point (landblock meters) the pointer's ray meets first on a floor or wall of the
    /// landblock's cells, from inside its room, and the way that wall or floor faces into it.
    fn cell_point(&mut self, p: (f32, f32)) -> Option<(u16, u16, Vec3, Vec3)> {
        let lb = match (self.body_cell(), self.dungeon_mode()) {
            (_, Some(lb)) => lb,
            (Some(c), None) if c & 0xFFFF >= 0x0100 => u16::try_from(c >> 16).ok()?,
            (Some(_), None) => return None,
            (None, None) => {
                let eye = self.eye();
                let (lb, x, y) = self.work_block()?;
                let base = pick::block_origin(lb);
                self.session.cell_at(lb, Vec3::new(x, y, eye.z - base.z))?;
                lb
            }
        };
        let base = pick::block_origin(lb);
        let ray = self.view()?.ray(p.0, p.1);
        let from = Vec3::new(
            ray.origin.x - base.x,
            ray.origin.y - base.y,
            ray.origin.z - base.z,
        );
        let (cell, at, facing) = self.session.cell_hit_facing(lb, from, ray.dir)?;
        Some((lb, cell, at, facing))
    }

    fn place_at(&mut self, p: (f32, f32)) -> Result<(), String> {
        let model = self
            .model
            .ok_or_else(|| self.say("messages.choose_model"))?;
        // Indoors: in the room under the pointer, its own static: in the pack's new room's
        // entry, or added to one of the world's rooms; a door into its doorway, anything else on
        // its floor or against its wall.
        if let Some((lb, cell, at, facing)) = self.cell_point(p) {
            let door = self.names.category(model) == Category::Door;
            let (mut at, heading) = self.snapped(lb, cell, at, facing, door, false);
            // An AC2 kit's light stands where a lamp would hang, not on the floor.
            if self.session.ac2_lights().iter().any(|l| l.setup == model) {
                at.z += AC2_LIGHT_LIFT;
            }
            let op = match self.session.cell_names(lb).remove(&cell) {
                Some(name) => Op::PlaceCellStatic {
                    landblock: lb,
                    cell: name,
                    model,
                    at: [at.x, at.y, at.z],
                    rotation: Rotation::Heading(heading),
                },
                None => Op::AddCellStatic {
                    landblock: lb,
                    cell,
                    model,
                    at: [at.x, at.y, at.z],
                    rotation: Rotation::Heading(heading),
                },
            };
            self.apply(&op, false)?;
            // Selected: the room's last static.
            let n = self
                .cells_of(lb)
                .get(&cell)
                .map_or(0, |c| c.static_objects.len());
            if n > 0 {
                self.selection = Some(Selection::CellStatic {
                    landblock: lb,
                    cell,
                    index: n - 1,
                });
                self.also.clear();
            }
            return Ok(());
        }
        // A building, outdoors: dropped whole.
        if self.dropping_building() {
            return self.drop_at(p);
        }
        // A model that may be a building, before the world's buildings are read: nothing yet.
        if self.session.buildings().is_none() && self.naming() && model.raw() >> 24 == 0x01 {
            return Err(self.say("messages.buildings_reading"));
        }
        // On the ground, or on top of the static or building under the pointer (a cup on a
        // table).
        let Some((lb, at, z)) = self.place_point(p) else {
            return Ok(());
        };
        let applied = self.apply(
            &Op::PlaceStatic {
                landblock: lb,
                model,
                at: Place {
                    x: at.x,
                    y: at.y,
                    z,
                },
                rotation: Rotation::Heading(0.0),
                name: None,
            },
            false,
        )?;
        if let Some((lb, origin)) = applied.placed {
            if let Some(index) = self.session.origins(lb).iter().position(|o| *o == origin) {
                self.selection = Some(Selection::Static {
                    landblock: lb,
                    index,
                });
                self.also.clear();
            }
        }
        Ok(())
    }

    /// Where the place tool puts a model with the pointer at `p`: on the ground, or on top of a
    /// static or building the pointer is over, where the pointer's ray meets it. Its landblock,
    /// its meters there, and its height.
    fn place_point(&mut self, p: (f32, f32)) -> Option<(u16, Vec3, Height)> {
        let ray = self.view()?.ray(p.0, p.1);
        let mask = Mask {
            statics: true,
            buildings: true,
            spawns: false,
            ground: true,
            cell_statics: false,
            cells: false,
        };
        let picked = self.pick_at(p.0, p.1, mask)?;
        let on = matches!(picked.hit, Hit::Static { .. } | Hit::Building { .. });
        let w = Vec3::new(
            ray.origin.x + ray.dir.x * picked.distance,
            ray.origin.y + ray.dir.y * picked.distance,
            ray.origin.z + ray.dir.z * picked.distance,
        );
        let (lb, x, y) = landblock_of(w)?;
        let z = if on {
            Height::At(w.z - pick::block_origin(lb).z)
        } else {
            Height::Ground
        };
        Some((lb, Vec3::new(x, y, w.z), z))
    }

    /// Where the brush under pointer `p` is centered, in world meters: the ground there, or for
    /// a brush that sets each vertex, the vertex nearest it.
    #[must_use]
    pub fn brush_center(&mut self, p: (f32, f32)) -> Option<(f32, f32)> {
        let (lb, at) = self.ground_at(p)?;
        let o = pick::block_origin(lb);
        let (x, y) = (o.x + at.x, o.y + at.y);
        if let Brush::Scenery(_) = self.panels.brush {
            let layer = self.session.scenery_layer()?;
            let point = lyceum_foundry::brush::nearest_point(&layer, x, y)?;
            return Some(lyceum_foundry::brush::point_meters(&layer, point));
        }
        Some(if self.panels.brush.by_vertex() {
            lyceum_foundry::brush::nearest_vertex(&self.session.grid(), x, y)
        } else {
            (x, y)
        })
    }

    /// The spacing of the world's scenery lattice, when it has a scenery layer.
    pub fn scenery_spacing(&self) -> Option<f32> {
        self.session.scenery_layer().map(|l| l.head.spacing)
    }

    fn brush_at(&mut self, p: (f32, f32)) -> Result<(), String> {
        let Some((x, y)) = self.brush_center(p) else {
            return Ok(());
        };
        let op = if let Brush::Scenery(kind) = self.panels.brush {
            let sets =
                lyceum_foundry::brush::scenery_dab(&self.session, kind, x, y, self.panels.radius);
            if sets.is_empty() {
                return Ok(());
            }
            Op::SetPoints(sets)
        } else {
            let sets = lyceum_foundry::brush::dab(
                &self.session,
                self.panels.brush,
                x,
                y,
                self.panels.radius,
            );
            if sets.is_empty() {
                return Ok(());
            }
            Op::SetVertices(sets)
        };
        let into = self.stroke;
        // The world is checked once, when the stroke ends, not after every dab.
        self.dabbing = true;
        let applied = if self.panels.follow && matches!(op, Op::SetVertices(_)) {
            self.session
                .apply_following(&op, into)
                .map_err(|e| e.to_string())
                .and_then(|(applied, moved)| {
                    self.after(&applied.touched)?;
                    Ok(moved)
                })
        } else {
            self.apply(&op, into).map(|_| 0)
        };
        self.dabbing = false;
        let moved = applied?;
        self.stroke = true;
        self.stroke_moved += moved;
        if self.stroke_moved > 0 {
            self.panels.message = self.say_with("brush.moved", &[("n", &self.stroke_moved)]);
        }
        Ok(())
    }

    /// A click with a line or a fill: a line's first end kept, or its second end and the road
    /// along it; a fill from the vertex clicked. Each is one step of the history.
    fn shape_at(&mut self, p: (f32, f32)) -> Result<(), String> {
        let Some((x, y)) = self.brush_center(p) else {
            return Ok(());
        };
        let off = self.say("brush.off_world");
        let local = |x: f32, y: f32| {
            crate::camera::landblock_of(Vec3::new(x, y, 0.0)).ok_or_else(|| off.clone())
        };
        match (self.panels.shape, self.panels.brush) {
            (Shape::Line, Brush::Road(road)) => {
                let Some(from) = self.panels.line_from.take() else {
                    self.panels.line_from = Some((x, y));
                    return Ok(());
                };
                let (lb, fx, fy) = local(from.0, from.1)?;
                let o = pick::block_origin(lb);
                self.edit(&Edit::RoadLine {
                    road,
                    landblock: lb,
                    from: [fx, fy],
                    to: [x - o.x, y - o.y],
                })
                .map(|_| ())
            }
            (Shape::Fill, Brush::Terrain(terrain)) => {
                let (lb, lx, ly) = local(x, y)?;
                self.edit(&Edit::Fill {
                    terrain,
                    landblock: lb,
                    at: [lx, ly],
                })
                .map(|_| ())
            }
            _ => Ok(()),
        }
    }

    fn spawn_at(&mut self, p: (f32, f32)) -> Result<(), String> {
        let weenie = self
            .panels
            .weenie
            .clone()
            .ok_or_else(|| self.say("messages.choose_weenie"))?;
        // Indoors: in the cell under the pointer; a door in its doorway, anything else on its
        // floor.
        let op = if let Some((lb, cell, at, facing)) = self.cell_point(p) {
            let door = self
                .weenie_entry(&weenie)
                .is_some_and(|w| w.category == Category::Door);
            let (at, heading) = self.snapped(lb, cell, at, facing, door, true);
            Op::PlaceSpawnInCell {
                landblock: lb,
                cell,
                weenie,
                origin: at,
                heading,
            }
        } else {
            let Some((lb, at)) = self.ground_at(p) else {
                return Ok(());
            };
            Op::PlaceSpawn {
                landblock: lb,
                weenie,
                origin: at,
                heading: 0.0,
            }
        };
        // A world repository places only classes its world has: one only the server's database
        // has is written into the layer with it.
        let class = match &op {
            Op::PlaceSpawn {
                weenie: Weenie::Class(c),
                ..
            }
            | Op::PlaceSpawnInCell {
                weenie: Weenie::Class(c),
                ..
            } => Some(*c),
            _ => None,
        };
        let op = match &class {
            Some(c) if self.session.repository_lacks(*c) => match self.database_class_now(*c) {
                Some(text) => {
                    let name = self
                        .session
                        .server_weenies()
                        .get(c)
                        .and_then(|f| f.name.clone())
                        .unwrap_or_else(|| format!("weenie-{c}"));
                    let file = self.session.class_file(*c, &name);
                    Op::Batch(vec![
                        Op::WriteSql {
                            file,
                            text: Some(text),
                        },
                        op,
                    ])
                }
                None => op,
            },
            _ => op,
        };
        let applied = self.apply(&op, false)?;
        if let Some(file) = applied.spawned {
            if let Some(s) = self.session.spawns().into_iter().find(|s| s.file == file) {
                self.selection = Some(Selection::Spawn { file, guid: s.guid });
                self.also.clear();
            }
        }
        Ok(())
    }

    /// Bring the log forward, its findings unfolded.
    pub fn show_findings(&mut self) {
        self.panels.findings_open = true;
        self.show_tab(Tab::Log);
    }

    /// Bring the Definition tab forward.
    pub fn show_weenie(&mut self) {
        self.show_tab(Tab::Definition);
    }

    /// Whether `tab` is in front in the layout shown now.
    #[must_use]
    pub fn tab_in_front(&self, tab: Tab) -> bool {
        let dock = if self.dungeon.is_some() {
            self.dungeon_dock.as_ref()
        } else {
            self.dock.as_ref()
        };
        dock.and_then(|d| {
            let at = d.find_tab(&tab)?;
            d[at.surface][at.node]
                .get_leaf()
                .map(|l| l.active == at.tab)
        })
        .unwrap_or(false)
    }

    /// Tab `tab` brought forward in its dock, its floating window put back first if a playtest
    /// hid it.
    pub fn show_tab(&mut self, tab: Tab) {
        self.bring_back(tab);
        let dock = if self.dungeon.is_some() {
            self.dungeon_dock.as_mut()
        } else {
            self.dock.as_mut()
        };
        if let Some(dock) = dock {
            if let Some(at) = dock.find_tab(&tab) {
                let _ = dock.set_active_tab(at);
            }
        }
    }

    /// The browser's models, in its order: those standing around the camera first, then every
    /// other, each answering the filter (an id or a name); those whose own name holds the filter
    /// before those only one of whose weenies' names does. Its buildings, once the world's are
    /// read, are the catalog's gallery: the most placed first, a set by its lead.
    #[must_use]
    pub fn browser_list(&self) -> Vec<DataId> {
        let filter = self.panels.filter.trim();
        let f = filter.to_lowercase();
        // Buildings among the kinds: the gallery's, before the models of the other kinds.
        let mut gallery: Vec<DataId> = Vec::new();
        if self.panels.kinds.contains(&Category::Building) {
            if let Some(c) = self.session.buildings() {
                gallery = c
                    .gallery()
                    .into_iter()
                    .filter(|e| {
                        self.answers(e.model, &f)
                            || building_drop::building_name(e, None)
                                .to_lowercase()
                                .contains(&f)
                    })
                    .map(|e| e.model)
                    .filter(|m| self.panels.tag.as_ref().is_none_or(|t| self.has_tag(*m, t)))
                    .collect();
                self.shelve(&mut gallery);
                if self.panels.kinds.len() == 1 {
                    crate::catalog::order_for_search(&mut gallery, &f, |m| {
                        Some(u64::from(m.raw()))
                    });
                    return gallery;
                }
            }
        }
        let nearby = self.nearby_models();
        let near: BTreeSet<DataId> = nearby.iter().copied().collect();
        let mut list: Vec<DataId> = nearby
            .iter()
            .copied()
            .chain(
                self.all_models
                    .iter()
                    .copied()
                    .filter(|m| !near.contains(m)),
            )
            .filter(|m| self.in_shelf(*m))
            .filter(|m| !self.panels.own_models || self.own_model(*m))
            .filter(|m| self.answers(*m, &f))
            .collect();
        self.shelve(&mut list);
        let (mut named, rest): (Vec<DataId>, Vec<DataId>) = list
            .into_iter()
            .partition(|m| f.is_empty() || self.names.label_holds(*m, &f));
        named.extend(rest);
        if gallery.is_empty() {
            crate::catalog::order_for_search(&mut named, &f, |m| Some(u64::from(m.raw())));
            return named;
        }
        let shown: BTreeSet<DataId> = gallery.iter().copied().collect();
        named.retain(|m| !shown.contains(m));
        gallery.extend(named);
        crate::catalog::order_for_search(&mut gallery, &f, |m| Some(u64::from(m.raw())));
        gallery
    }

    /// `list` kept to the browser's shelf: every model, the recent ones (the newest first), or the
    /// favorites.
    fn shelve(&self, list: &mut Vec<DataId>) {
        match self.panels.shelf {
            crate::browser_state::Shelf::All => {}
            crate::browser_state::Shelf::Recent => {
                list.retain(|m| self.browser_state.recent.contains(&m.raw()));
                list.sort_by_key(|m| {
                    self.browser_state
                        .recent
                        .iter()
                        .position(|id| *id == m.raw())
                });
            }
            crate::browser_state::Shelf::Favorites => {
                list.retain(|m| self.browser_state.favorites.contains(&m.raw()));
            }
        }
    }

    /// Choose scenery and remember it in the world's recent models.
    ///
    /// # Errors
    /// The browser settings cannot be saved.
    pub fn choose_model(&mut self, model: DataId) -> Result<(), String> {
        if self.model != Some(model) {
            self.panels.building_layout = 0;
            self.panels.building_furnishing = Some(0);
            self.panels.building_house = true;
        }
        self.model = Some(model);
        self.mode = Mode::Place;
        self.browser_state.choose(model);
        self.save_browser()
    }

    /// Add or remove a saved favorite.
    ///
    /// # Errors
    /// The browser settings cannot be saved.
    pub fn toggle_favorite(&mut self, model: DataId) -> Result<(), String> {
        self.browser_state.toggle_favorite(model);
        self.save_browser()
    }

    /// Look straight down from above the camera, drawn orthographically ([`crate::top_down`]),
    /// or go back to the camera it was entered from.
    ///
    /// # Errors
    /// The walking body cannot return control to the flying camera.
    pub fn toggle_top_down(&mut self) -> Result<(), String> {
        if self.walking {
            self.set_walking(false)?;
        }
        if let Some(t) = self.top_down.take() {
            self.camera = t.leave();
        } else {
            let p = self.camera.position;
            let (t, camera) = TopDown::enter(self.camera, self.ground_under(p, p.z));
            self.top_down = Some(t);
            self.camera = camera;
        }
        self.camera_to_world();
        Ok(())
    }

    /// The view from above zoomed by the wheel's `notches`, and stood as high as it is now tall.
    fn zoom_top_down(&mut self, notches: f32) {
        if let Some(t) = self.top_down.as_mut() {
            t.zoom(notches);
            let t = *t;
            let ground = self.ground_under(self.camera.position, t.back.position.z);
            t.stand(&mut self.camera, ground);
            self.camera_to_world();
        }
    }

    /// The right button's drag from `from` to `to` (window pixels): from above, it slides the
    /// world under the pointer; otherwise it turns the camera.
    fn look_by(&mut self, from: (f32, f32), to: (f32, f32)) {
        if self.top_down.is_none() {
            self.camera.look(to.0 - from.0, to.1 - from.1);
        } else if let Some(view) = self.view() {
            crate::top_down::pan(&view, &mut self.camera, from, to);
        }
    }

    /// The height of the ground under world meters `p` for the view from above to stand over:
    /// `level` in a dungeon, or off the land.
    fn ground_under(&self, p: Vec3, level: f32) -> f32 {
        if self.dungeon.is_some() {
            return level;
        }
        landblock_of(p)
            .and_then(|(lb, x, y)| self.session.ground(lb, x, y))
            .unwrap_or(level)
    }

    fn save_browser(&self) -> Result<(), String> {
        if let Some(path) = &self.browser_path {
            self.browser_state.save(path)?;
        }
        Ok(())
    }

    /// Whether model `m` is on the browser's shelf: of one of its kinds (any, when none is
    /// chosen; a building of the gallery's only from the gallery), and with its tag, when it
    /// shows only one.
    fn in_shelf(&self, m: DataId) -> bool {
        let k = self.names.category(m);
        (self.panels.kinds.is_empty() || self.panels.kinds.contains(&k))
            && self.panels.tag.as_ref().is_none_or(|t| self.has_tag(m, t))
    }

    /// Model `m`'s colors, once its picture has been seen.
    pub(crate) fn colors_of(&self, m: DataId) -> &[&'static str] {
        self.thumbs.as_ref().map_or(&[], |w| w.colors_of(m))
    }

    /// The tags the editor finds of model `m` itself, beside those the user gives it: what its
    /// record makes it, then its picture's colors.
    pub(crate) fn seen_tags(&self, m: DataId) -> Vec<&'static str> {
        self.names
            .traits(m)
            .into_iter()
            .map(lyceum_foundry::models::Trait::name)
            .chain(self.colors_of(m).iter().copied())
            .collect()
    }

    /// Whether model `m` has tag `tag`, the user's or one the editor finds.
    pub(crate) fn has_tag(&self, m: DataId, tag: &str) -> bool {
        self.tags.of(m).iter().any(|t| t == tag) || self.seen_tags(m).contains(&tag)
    }

    /// Whether model `m` answers the browser's search `f` (trimmed, in lower case): as
    /// [`ModelNames::matches_lower`] finds it, or by one of its picture's colors.
    pub(crate) fn answers(&self, m: DataId, f: &str) -> bool {
        self.names.matches_lower(m, f, self.tags.of(m))
            || (!f.is_empty() && self.colors_of(m).iter().any(|c| c.contains(f)))
    }

    /// The tags the editor finds of the models, with how many have each: the traits', then the
    /// colors'.
    pub(crate) fn seen_tag_counts(&self) -> Vec<(&'static str, usize)> {
        let traits = self
            .names
            .trait_counts()
            .iter()
            .map(|(t, n)| (t.name(), *n));
        let colors = self
            .thumbs
            .as_ref()
            .map(|w| {
                w.color_counts()
                    .iter()
                    .map(|(c, n)| (*c, *n))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        traits.chain(colors).collect()
    }

    /// Every weenie the spawn tool can place, from the packs' SQL and the server's: the packs'
    /// first, then the server's by name.
    fn rebuild_weenies(&mut self) {
        let mut out: Vec<WeenieEntry> = self
            .session
            .pack_weenies()
            .iter()
            .map(|(s, f)| WeenieEntry::new(Weenie::Symbol(s.clone()), f, true))
            .collect();
        // The server's classes, a pack's copy of one in its place; and a class only a pack
        // writes.
        let copies = self.session.pack_classes();
        let mut server: Vec<WeenieEntry> = self
            .session
            .server_weenies()
            .iter()
            .map(|(c, f)| match copies.get(c) {
                Some(copy) => WeenieEntry::new(Weenie::Class(*c), copy, true),
                None => WeenieEntry::new(Weenie::Class(*c), f, false),
            })
            .collect();
        server.extend(
            copies
                .iter()
                .filter(|(c, _)| !self.session.server_weenies().contains_key(c))
                .map(|(c, f)| WeenieEntry::new(Weenie::Class(*c), f, true)),
        );
        server.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(server);
        self.weenie_at.clear();
        for (i, e) in out.iter().enumerate() {
            self.weenie_at.entry(e.weenie.clone()).or_insert(i);
        }
        self.weenies = out;
    }

    /// Whether model `m` is the world's own: its land's, or a pack's.
    #[must_use]
    pub fn own_model(&self, m: DataId) -> bool {
        self.import_models.contains(&m.raw())
            || self
                .session
                .compiled()
                .records
                .get(&dereth_dat::ModernDat::Portal)
                .is_some_and(|r| r.contains_key(&m.raw()))
    }

    /// Whether the browsers offer to show only the world's own: on a world over a land.
    #[must_use]
    pub fn offers_own_only(&self) -> bool {
        !self.session.world().imports.is_empty()
    }

    /// Weenie `w` as the spawn tool lists it.
    #[must_use]
    pub fn weenie_entry(&self, w: &Weenie) -> Option<&WeenieEntry> {
        self.weenie_at.get(w).and_then(|i| self.weenies.get(*i))
    }

    /// The spawn browser's weenies, by their place in [`Self::weenies`]: those answering its
    /// filter in its category.
    #[must_use]
    pub fn spawn_list(&self) -> Vec<usize> {
        let f = self.panels.weenie_filter.trim().to_lowercase();
        let mut list: Vec<usize> = self
            .weenies
            .iter()
            .enumerate()
            .filter(|(_, w)| self.panels.weenie_category.is_none_or(|c| w.category == c))
            .filter(|(_, w)| {
                !self.panels.own_weenies
                    || own_weenie(
                        &w.weenie,
                        w.pack,
                        self.session.mirror().and_then(|m| m.classes),
                    )
            })
            .filter(|(_, w)| w.matches(&f))
            .map(|(i, _)| i)
            .collect();
        // By class id for a search of one; alphabetical otherwise.
        crate::catalog::order_for_search(&mut list, &f, |i| match &self.weenies[*i].weenie {
            Weenie::Class(c) => Some(u64::from(*c)),
            Weenie::Symbol(_) => None,
        });
        list
    }

    /// How many models each category holds.
    #[must_use]
    pub fn category_counts(&self) -> BTreeMap<Category, usize> {
        let mut out = self.model_counts.clone();
        // The buildings, once read, as the gallery has them.
        if let Some(c) = self.session.buildings() {
            out.insert(Category::Building, c.gallery().len());
        }
        out
    }

    /// Count the models of each category again, after the model names change.
    fn count_models(&mut self) {
        self.model_counts.clear();
        for m in &self.all_models {
            *self
                .model_counts
                .entry(self.names.category(*m))
                .or_default() += 1;
        }
    }

    /// Gathers once more what is known of the models and who stands in the world, now that its rows
    /// read.
    pub(super) fn gather_again(&mut self) {
        let world = self.session.world().imports.clone();
        let base = self.session.base();
        self.catalog = Some(crate::catalog::Catalog::start(
            (base.dir.clone(), base.era, world, self.session.is_begun()),
            self.session.region().cloned(),
            (None, self.content.reader()),
            self.server_sql.clone(),
            self.thumbs_root.clone(),
            self.terrain_colors.clone(),
        ));
    }

    /// Take in what the gathering found once it has finished: the server's weenies, so its
    /// spawns are drawn, and every model's name and category.
    fn take_catalog(&mut self, wait: bool) -> Result<(), String> {
        let Some(c) = self.catalog.as_mut() else {
            return Ok(());
        };
        let Some(ready) = (if wait { c.wait() } else { c.poll() }) else {
            if !c.running() {
                self.catalog = None;
            }
            return Ok(());
        };
        self.catalog = None;
        if let Some(p) = &ready.problem {
            tracing::warn!("the model browser: {p}");
        }
        let learned = !ready.server.weenies.is_empty() || ready.standing.is_some();
        if let Some(read) = ready.standing {
            self.hear_mistakes(&read);
            if let Ok(standing) = read.stands {
                self.session
                    .open_standing(*standing)
                    .map_err(|e| e.to_string())?;
                self.after_repository();
            }
            self.follow_rows();
        }
        if self.server_sql.is_none() {
            self.server_sql.clone_from(&ready.database);
        }
        if learned {
            if !ready.server.weenies.is_empty() {
                self.session.learn_server_beside(ready.server);
            }
            self.dungeon_list.listed = None;
            // The flying camera's world is built again, without the doors now known.
            self.collider = None;
        }
        if let Some(b) = ready.buildings {
            self.session.learn_buildings(b);
            self.ghost = None;
        }
        if let Some(d) = ready
            .dungeons
            .filter(|_| self.dungeon_list.retail.is_none())
        {
            self.dungeon_list.retail = Some(d);
            self.dungeon_list.place_names = ready.dungeon_names;
            self.pull.dungeons = ready.files_dungeons;
            self.dungeon_list.listed = None;
        }
        self.names = ModelNames::new(&ready.placements, &self.session.weenies_by_setup());
        self.count_models();
        self.rebuild_weenies();
        self.placements = Some(ready.placements);
        if let Some(mut map) = ready.map {
            // The packs' own landblocks, as the world holds them.
            let edited: Vec<u16> = lyceum_foundry::map::terrain_blocks(
                self.session
                    .compiled()
                    .records
                    .get(&dereth_dat::ModernDat::Cell),
            )
            .collect();
            map.redraw(&self.session, edited, &self.terrain_colors);
            self.world_map = Some(map);
            self.map_land = ready.map_land;
            self.pictures.0.remove(&MAP_PICTURE);
        }
        if learned {
            // Spawns of the server's weenies are drawn now that their setups are known, and
            // the server's own around the camera.
            let mut landblocks: BTreeSet<u16> = self
                .session
                .spawns()
                .iter()
                .filter(|s| s.setup.is_some())
                .map(lyceum_foundry::edit::Spawn::landblock)
                .collect();
            self.shown_around = None;
            landblocks.extend(self.show_server_spawns_around());
            if !landblocks.is_empty() {
                self.reload_spawns(&Touched {
                    landblocks,
                    sql: false,
                    rows: false,
                    tables: false,
                    clothing: std::collections::BTreeSet::new(),
                    tiles: std::collections::BTreeSet::new(),
                })?;
            }
        }
        Ok(())
    }

    /// Show the server's own spawns of the landblocks drawn around the camera, when it has
    /// moved to another landblock: the landblocks newly shown that have some.
    fn show_server_spawns_around(&mut self) -> BTreeSet<u16> {
        // The landblock worked in: a dungeon's, though its rooms lie outside its square.
        let Some((lb, ..)) = self.work_block() else {
            return BTreeSet::new();
        };
        if self.shown_around == Some(lb) {
            return BTreeSet::new();
        }
        self.shown_around = Some(lb);
        let r = i32::try_from(self.radius).unwrap_or(2);
        let (bx, by) = (i32::from(lb >> 8), i32::from(lb & 0xFF));
        let near = (-r..=r).flat_map(|dx| (-r..=r).map(move |dy| (bx + dx, by + dy)));
        let near: Vec<u16> = near
            .filter(|(x, y)| (0..0xFF).contains(x) && (0..0xFF).contains(y))
            .filter_map(|(x, y)| u16::try_from((x << 8) | y).ok())
            .collect();
        self.session.show_server_spawns(near)
    }

    /// Wait for the model browser's names, as a script or a test that reads them does.
    ///
    /// # Errors
    /// The world would not draw the spawns it learned of again.
    pub fn wait_for_names(&mut self) -> Result<(), String> {
        self.take_catalog(true)
    }

    /// Whether the model browser's names are still being gathered.
    #[must_use]
    pub fn naming(&self) -> bool {
        self.catalog.is_some()
    }

    /// Give model `m` the tag `tag`, or take it away, and keep the tags.
    ///
    /// # Errors
    /// The tags file cannot be written.
    pub fn tag_model(&mut self, m: DataId, tag: &str, on: bool) -> Result<(), String> {
        if on {
            self.tags.add(m, tag)?;
        } else {
            self.tags.remove(m, tag)?;
            if self.panels.tag.as_deref() == Some(tag)
                && !self.tags.all().contains_key(tag)
                && !self.seen_tag_counts().iter().any(|(t, _)| *t == tag)
            {
                self.panels.tag = None;
            }
        }
        Ok(())
    }

    /// Model `m`'s picture as the panels' texture: held, else read from the cache, or drawn while
    /// `budget` lasts.
    fn picture(&mut self, m: DataId, budget: &mut u32) -> Option<egui::TextureId> {
        if let Some(t) = self.pictures.0.get(&m.raw()) {
            return Some(t.id());
        }
        if self.thumbs.is_none() {
            let backend = self.backend();
            self.thumbs = Some(crate::thumbs::Worker::open(
                Arc::clone(&self.base_store),
                backend,
                &self.thumbs_root,
            ));
        }
        let data = self.thumbs.as_mut()?.get(m, budget)?.clone();
        let mut rgba = data.levels.first().cloned().unwrap_or_default();
        for px in rgba.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [data.width as usize, data.height as usize],
            &rgba,
        );
        let handle = self.gui.ctx.load_texture(
            format!("model {:08X}", m.raw()),
            image,
            egui::TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.pictures.0.insert(m.raw(), handle);
        self.stats.pictures += 1;
        Some(id)
    }

    /// The region's terrain types, in order: each one's value, its name, and the texture its
    /// ground is drawn with.
    #[must_use]
    pub fn terrain_types(&self) -> Vec<(u16, String, Option<DataId>)> {
        let Some(region) = self.session.region() else {
            return Vec::new();
        };
        let descs = region
            .land_surf
            .tex_merge
            .as_ref()
            .map(|t| t.terrain_desc.as_slice())
            .unwrap_or_default();
        lyceum_foundry::land::grounds(
            region.terrain_types.len(),
            descs.iter().map(|d| (d.terrain_type, d.tex_gid)),
        )
        .into_iter()
        .map(|(v, tex)| {
            // The land's own name for it, else the type's (and its variant's number).
            if let Some(name) = self.land_ground_names().get(&v) {
                return (v, name.clone(), tex);
            }
            let ty = usize::from(lyceum_foundry::land::ground_type(v));
            let name = lyceum_foundry::models::words(&region.terrain_types[ty].terrain_name);
            let variant = v >> 5;
            let name = if variant == 0 {
                name
            } else {
                self.say_with(
                    "brush.terrain_variant",
                    &[("terrain", &name), ("n", &variant)],
                )
            };
            (v, name, tex)
        })
        .collect()
    }

    /// The names the world's land gives its grounds, by terrain value: empty for a land that names
    /// none.
    fn land_ground_names(&self) -> &BTreeMap<u16, String> {
        self.ground_names.get_or_init(|| {
            lyceum_foundry::land::ground_names(&self.session.world().imports).unwrap_or_else(|e| {
                tracing::warn!("the grounds go unnamed by the land: {e}");
                BTreeMap::new()
            })
        })
    }

    /// What each scene value grows on terrain `terrain`: the models its scenes place.
    pub fn scenes_of(&mut self, terrain: u16) -> &[Vec<DataId>] {
        let session = &self.session;
        self.scenes
            .entry(terrain)
            .or_insert_with(|| session.scenery(terrain))
    }

    /// A few words for what a scene grows: how many of each kind of thing, or nothing.
    #[must_use]
    pub fn scene_words(&self, models: &[DataId]) -> String {
        let mut counts: BTreeMap<Category, usize> = BTreeMap::new();
        for m in models {
            *counts.entry(self.names.category(*m)).or_default() += 1;
        }
        if counts.is_empty() {
            return "Nothing grows".into();
        }
        let mut counts: Vec<(Category, usize)> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        counts
            .iter()
            .map(|(c, n)| {
                let word = match c {
                    Category::Other => "thing".to_owned(),
                    c => c.name().to_lowercase(),
                };
                format!("{n} {word}{}", if *n == 1 { "" } else { "s" })
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The world map's texture in the panels, made the first time it is shown.
    fn map_texture(&mut self) -> Option<egui::TextureId> {
        if let Some(t) = self.pictures.0.get(&MAP_PICTURE) {
            return Some(t.id());
        }
        let map = self.world_map.as_ref()?;
        let side = lyceum_foundry::map::SIDE;
        let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &map.rgba);
        let handle = self
            .gui
            .ctx
            .load_texture("world map", image, egui::TextureOptions::LINEAR);
        let id = handle.id();
        self.pictures.0.insert(MAP_PICTURE, handle);
        Some(id)
    }

    /// Where world meters `(x, y)` are in the map tab, as it was drawn last.
    #[must_use]
    pub fn map_point(&self, x: f32, y: f32) -> Option<egui::Pos2> {
        let rect = self.map_rect?;
        let (px, py) = lyceum_foundry::map::pixel_of(x, y);
        let v = self.map_view;
        let p = egui::pos2(
            rect.min.x + (px - v.min.x) / v.width() * rect.width(),
            rect.min.y + (py - v.min.y) / v.height() * rect.height(),
        );
        rect.contains(p).then_some(p)
    }

    /// Fly the camera to world meters `(x, y)`, as high over the ground there as it is over the
    /// ground now (ten meters at least); a walking body is put away first.
    ///
    /// # Errors
    /// The body would not be put away.
    pub fn fly_to(&mut self, x: f32, y: f32) -> Result<(), String> {
        self.dungeon = None;
        self.dungeon_block = None;
        self.in_dungeon = false;
        if self.walking {
            self.set_walking(false)?;
        }
        let ground = |s: &Session, wx: f32, wy: f32| {
            let (lb, lx, ly) = landblock_of(Vec3::new(wx, wy, 0.0))?;
            s.ground(lb, lx, ly)
        };
        let p = self.camera.position;
        let over = ground(&self.session, p.x, p.y).map_or(30.0, |g| p.z - g);
        let z = ground(&self.session, x, y).unwrap_or(0.0) + over.max(10.0);
        self.camera.position = Vec3::new(x, y, z);
        Ok(())
    }

    /// Texture `tex` as a small picture for the panels, read the first time.
    fn texture_picture(&mut self, tex: DataId) -> Option<egui::TextureId> {
        if let Some(t) = self.pictures.0.get(&tex.raw()) {
            return Some(t.id());
        }
        let img = dereth_scene::textures::TextureStore::new(&self.base_store)
            .bgra8(tex)
            .ok()?;
        let (w, h) = (img.width as usize, img.height as usize);
        if w == 0 || h == 0 {
            return None;
        }
        // Each picture pixel the mean of the texels it covers.
        let side = crate::thumbs::SIZE as usize;
        let mut rgba = vec![0u8; side * side * 4];
        for py in 0..side {
            for px in 0..side {
                let (x0, x1) = (px * w / side, ((px + 1) * w / side).max(px * w / side + 1));
                let (y0, y1) = (py * h / side, ((py + 1) * h / side).max(py * h / side + 1));
                let mut sum = [0u32; 3];
                let mut n = 0u32;
                for y in y0..y1.min(h) {
                    for x in x0..x1.min(w) {
                        let [b, g, r, _] = img.pixels[y * w + x];
                        sum[0] += u32::from(r);
                        sum[1] += u32::from(g);
                        sum[2] += u32::from(b);
                        n += 1;
                    }
                }
                let o = (py * side + px) * 4;
                for (k, v) in sum.iter().enumerate() {
                    rgba[o + k] = u8::try_from(v / n.max(1)).unwrap_or(u8::MAX);
                }
                rgba[o + 3] = 255;
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba);
        let handle = self.gui.ctx.load_texture(
            format!("texture {:08X}", tex.raw()),
            image,
            egui::TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.pictures.0.insert(tex.raw(), handle);
        Some(id)
    }

    /// The device backend the editor draws with.
    fn backend(&self) -> dereth_render::device::Backend {
        use dereth_render::device::Backend;
        let fallback = Backend::default_backend().unwrap_or(Backend::Vulkan);
        self.core.cfg.renderer.map_or(fallback, Backend::from)
    }

    /// Where finding `i` of the checks is listed on screen, as last drawn: a click there goes to
    /// the place it names.
    #[must_use]
    pub fn fault_rect(&self, i: usize) -> Option<egui::Rect> {
        self.fault_rects.get(i).copied()
    }

    /// The pictures drawn and read from the cache so far.
    #[must_use]
    pub fn pictures(&self) -> (u64, u64) {
        self.thumbs.as_ref().map_or((0, 0), |t| (t.drawn, t.read))
    }

    /// Wait until every picture the browser has asked for has been read or drawn, so the next
    /// frame shows it.
    pub fn wait_for_pictures(&mut self) {
        if let Some(t) = self.thumbs.as_mut() {
            t.wait();
        }
    }

    /// Where model `m`'s picture is kept, when the browser has opened its pictures.
    #[must_use]
    pub fn picture_path(&self, m: DataId) -> Option<PathBuf> {
        self.thumbs.as_ref().map(|t| t.path(m))
    }

    /// The models the statics around the camera stand as, most used first.
    fn nearby_models(&self) -> Vec<DataId> {
        let mut count: std::collections::BTreeMap<DataId, usize> =
            std::collections::BTreeMap::new();
        for lb in self.near_blocks() {
            if let Some(i) = self.session.statics(lb) {
                for o in &i.objects {
                    *count.entry(o.id).or_default() += 1;
                }
            }
        }
        let mut v: Vec<(usize, DataId)> = count.into_iter().map(|(m, n)| (n, m)).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.raw().cmp(&b.1.raw())));
        v.into_iter().map(|(_, m)| m).take(40).collect()
    }

    // ---------------------------------------------------------------------------------------
    // the scripted mode
    // ---------------------------------------------------------------------------------------

    /// Queue a device event, as the window would.
    pub fn queue(&mut self, e: HostEvent) {
        self.shell.inbox.push(e);
    }

    /// The window resized to `width` by `height`, as the window system says it: the back buffer
    /// follows at the next frame, and the panels and the world view are laid out again in it.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.shell
            .events
            .borrow_mut()
            .push(HostEvent::Resized { width, height });
    }

    /// Do one step of a script, before its frame.
    ///
    /// # Errors
    /// An edit the session refuses, or a step that cannot be done.
    pub fn step(&mut self, s: &Step) -> Result<(), String> {
        match s.camera {
            Some(Camera::At {
                landblock,
                at,
                yaw,
                pitch,
            }) => {
                let mut c = FlyCamera::new(
                    add(pick::block_origin(landblock), at),
                    yaw.to_radians(),
                    pitch.to_radians(),
                );
                c.speed = self.camera.speed;
                self.camera = c;
            }
            Some(Camera::LookAt {
                landblock,
                at,
                distance,
                yaw,
                pitch,
            }) => self.look_at(landblock, at, distance, yaw, pitch),
            None => {}
        }
        if let Some(walk) = s.walk {
            self.set_walking(walk)?;
        }
        if let Some(m) = &s.mode {
            self.mode = Mode::named(m).ok_or_else(|| format!("{m:?} is not a mode"))?;
        }
        if let Some(m) = s.model {
            self.model = Some(DataId(m));
        }
        if let Some(f) = &s.filter {
            f.clone_into(&mut self.panels.filter);
        }
        if let Some(tab) = &s.show {
            match tab.as_str() {
                "definition" | "weenie" => self.show_weenie(),
                "characters" => self.open_characters(),
                "rows" => self.open_rows(),
                "rules" => self.open_rules(),
                "areas" => self.open_areas(),
                "tables" => self.open_tables(),
                "history" => self.open_history(),
                "quests" => self.show_tab(Tab::Quests),
                "loot" => self.show_tab(Tab::Loot),
                "dungeons" => self.show_tab(Tab::Dungeons),
                "grid" => self.show_tab(Tab::Grid),
                "map" => self.show_tab(Tab::Map),
                other => return Err(format!("{other:?} is not a tab to show")),
            }
        }
        if let Some(text) = &s.goto {
            text.clone_into(&mut self.goto.query);
            if !self.go_to_text(text) {
                return Err(self.say_with("goto.nothing", &[("text", text)]));
            }
        }
        if let Some(name) = &s.bookmark {
            self.add_bookmark(name);
        }
        if let Some(item) = &s.rows_item {
            item.clone_into(&mut self.rows.filter);
            self.rows.selected = Some(item.clone());
        }
        if let Some(name) = &s.add_area {
            self.add_area_here(name)?;
        }
        if let Some(page) = &s.tables_page {
            self.tables.page = match page.as_str() {
                "skills" => tables_tab::Page::Skills,
                "heritages" => tables_tab::Page::Heritages,
                "experience" => tables_tab::Page::Experience,
                "creature-types" => tables_tab::Page::CreatureTypes,
                "contracts" => tables_tab::Page::Contracts,
                "clothing" => tables_tab::Page::Clothing,
                other => return Err(format!("{other:?} is not a page of the Tables tab")),
            };
        }
        if let Some(find) = &s.tables_find {
            find.clone_into(&mut self.tables.filter);
        }
        if let Some(name) = &s.tables_clothing {
            self.open_clothing(name);
        }
        if let Some(id) = s.tables_contract {
            let target = self.session.target();
            let pack = lyceum_foundry::contract_views::contracts(self.session.packs())
                .iter()
                .filter(|c| c.id() == id)
                .min_by_key(|c| c.pack != target)
                .map(|c| c.pack)
                .ok_or_else(|| format!("no pack writes contract {id}"))?;
            self.tables.contract = Some((pack, id));
        }
        if let Some(shown) = &s.dungeons_shown {
            self.dungeon_list.game_shown = match shown.as_str() {
                "ac2" => Some(dungeon::Game::Ac2),
                "ac1" => Some(dungeon::Game::Ac1),
                "all" => None,
                other => return Err(format!("{other:?} is not ac2, ac1 or all")),
            };
        }
        if let Some(find) = &s.pull_find {
            find.clone_into(&mut self.pull.find);
        }
        if let Some(c) = s.edit_weenie {
            self.edit_weenie(&Weenie::Class(c), None);
        }
        if let Some(name) = &s.shelf {
            self.panels.kinds.clear();
            if !name.eq_ignore_ascii_case("all") {
                self.panels.kinds.insert(
                    Category::ALL
                        .into_iter()
                        .find(|c| c.name().eq_ignore_ascii_case(name))
                        .ok_or_else(|| format!("{name:?} is not a shelf"))?,
                );
            }
        }
        if let Some(w) = &s.weenie {
            self.panels.weenie = Some(match w {
                WeenieChoice::Symbol(s) => Weenie::Symbol(s.clone()),
                WeenieChoice::Class(c) => Weenie::Class(*c),
            });
        }
        if let Some(d) = &s.dungeon {
            match d.as_str() {
                "new" => {
                    self.wait_for_pieces();
                    self.new_dungeon(None)?;
                }
                "leave" => self.leave_dungeon(),
                other => {
                    let lb = u16::from_str_radix(other, 16)
                        .ok()
                        .filter(|_| other.len() == 4)
                        .ok_or_else(|| format!("{other:?} is not new, leave or a landblock"))?;
                    self.enter_dungeon(lb)?;
                }
            }
        }
        if let Some(look) = s.look {
            let lb = self
                .dungeon_mode()
                .ok_or_else(|| self.say("messages.off_world"))?;
            self.choose_dungeon_look(lb, Some(look))?;
        }
        if s.add_ac2_kits {
            self.add_ac2_kits()?;
        }
        if let Some(game) = &s.game {
            let lb = self
                .dungeon_mode()
                .ok_or_else(|| self.say("messages.off_world"))?;
            let game = match game.as_str() {
                "ac1" => dungeon::Game::Ac1,
                "ac2" => dungeon::Game::Ac2,
                other => return Err(format!("{other:?} is not ac1 or ac2")),
            };
            self.choose_dungeon_game(lb, game)?;
        }
        if let Some((east, north, square)) = s.ac2_room {
            self.wait_for_pieces();
            let lb = self
                .dungeon_mode()
                .ok_or_else(|| self.say("messages.off_world"))?;
            if let Some(s) = square {
                self.layout.target = Some(Target::Square(s));
                self.lay_ac2_room(east, north)?;
            } else {
                // Against the first free doorway that takes it.
                let mut refused = self.say("messages.no_free_portal");
                let mut laid = false;
                for d in self.side_doorways(lb) {
                    self.layout.target = Some(Target::Doorway(d.link));
                    match self.lay_ac2_room(east, north) {
                        Ok(()) => {
                            laid = true;
                            break;
                        }
                        Err(e) => refused = e,
                    }
                }
                if !laid {
                    return Err(refused);
                }
            }
        }
        if let Some(look) = &s.ac2_look {
            self.wait_for_pieces();
            let lb = self
                .dungeon_mode()
                .ok_or_else(|| self.say("messages.off_world"))?;
            if self
                .session
                .ac2_dungeon_look(lb)
                .is_some_and(|l| l != *look)
            {
                return Err(self.say("dungeon.ac2_look_kept"));
            }
            let kit = self.palette_ac2_kit(lb).unwrap_or_default();
            let n = self
                .ac2_kit_looks()
                .into_iter()
                .find(|(k, _)| *k == kit)
                .and_then(|(_, names)| names.into_iter().find(|n| n == look))
                .ok_or_else(|| format!("{look:?} is not a look of the {kit} kit"))?;
            self.kit.ac2_looks.insert(lb, n);
        }
        if let Some(kind) = &s.fit {
            self.fit_kind(kind)?;
        }
        if let Some(label) = &s.piece {
            self.wait_for_pieces();
            let named = |p: &lyceum_foundry::kit::KitPiece| {
                p.label() == *label
                    || p.ac2
                        .as_ref()
                        .is_some_and(|a| format!("{}/{}", a.kit, a.label) == *label)
            };
            let i = self
                .kit
                .pieces
                .as_ref()
                .and_then(|ps| ps.iter().position(named))
                .ok_or_else(|| format!("{label:?} is not a piece"))?;
            self.choose_piece(i)?;
        }
        if let Some(n) = s.extend {
            self.extend(n)?;
        }
        if let Some(name) = &s.inside {
            self.go_inside(name)?;
        }
        if let Some(b) = s.brush {
            self.panels.brush = b.brush;
            self.panels.radius = b.radius;
        }
        if let Some(spawns) = s.stamp_spawns {
            self.stamps.spawns = spawns;
        }
        if let Some(mode) = &s.stamp {
            self.stamps.mode = match mode.as_str() {
                "select" => StampMode::Selecting,
                "paste" => StampMode::Pasting,
                "off" => StampMode::Off,
                other => {
                    return Err(format!(
                        "{other:?} is not what stamps do: select, paste or off"
                    ))
                }
            };
            self.mode = Mode::Terrain;
        }
        if let Some(how) = &s.stamp_copy {
            self.copy_stamp(how == "clone")?;
        }
        if let Some(n) = s.stamp_turn {
            self.stamps.turns = (self.stamps.turns + n) % 4;
        }
        if let Some(name) = &s.stamp_save {
            self.save_stamp(name)?;
        }
        if let Some(name) = &s.stamp_load {
            self.load_stamp(name)?;
        }
        if let Some((how, from, to)) = &s.heightmap {
            from.clone_into(&mut self.heightmaps.from);
            to.clone_into(&mut self.heightmaps.to);
            if how == "export" {
                self.export_heightmap()?;
            } else {
                self.import_heightmap()?;
            }
        }
        if let Some(shape) = &s.shape {
            let shape = match shape.as_str() {
                "brush" => Shape::Brush,
                "line" => Shape::Line,
                "fill" => Shape::Fill,
                other => return Err(format!("{other:?} is not a shape: brush, line or fill")),
            };
            if !shape.fits(self.panels.brush) {
                return Err(format!(
                    "{shape:?} does not fit the brush {:?}",
                    self.panels.brush
                ));
            }
            self.panels.shape = shape;
            self.panels.line_from = None;
        }
        if let Some((lb, name)) = &s.select {
            let origin = self
                .session
                .static_named(*lb, name)
                .map_err(|e| e.to_string())?;
            let index = self
                .session
                .origins(*lb)
                .iter()
                .position(|o| *o == origin)
                .ok_or_else(|| self.say("messages.static_gone"))?;
            self.selection = Some(Selection::Static {
                landblock: *lb,
                index,
            });
            self.also.clear();
        }
        if let Some(p) = s.pointer {
            let (x, y) = match p {
                Pointer::Pixel(x, y) => (x, y),
                Pointer::At {
                    landblock,
                    at,
                    lift,
                } => {
                    let at = match lift {
                        Some(l) => Vec3::new(
                            at.x,
                            at.y,
                            self.session.ground(landblock, at.x, at.y).unwrap_or(0.0) + l,
                        ),
                        None => at,
                    };
                    self.view()
                        .and_then(|v| v.project(add(pick::block_origin(landblock), at)))
                        .ok_or("that place is not on screen")?
                }
            };
            self.queue(HostEvent::CursorMoved {
                x: f64::from(x),
                y: f64::from(y),
            });
        }
        if let Some(press) = s.press {
            self.queue(HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed: press,
            });
        }
        if let Some(d) = s.drag {
            self.queue_drag(d)?;
        }
        if let Some(k) = &s.key {
            let (vk, ctrl) = match k.as_str() {
                "delete" => (0x2E, false),
                "escape" => (0x1B, false),
                "undo" => (0x5A, true),
                "redo" => (0x59, true),
                "save" => (0x53, true),
                "floor_up" => (0x21, false),
                "floor_down" => (0x22, false),
                "axes" => (0x4C, false),
                "move_here" => (0x48, false),
                "to_camera" => (0x43, false),
                other => return Err(format!("{other:?} is not a key a script presses")),
            };
            let key = |vk: usize| dereth_input::keys::Key::new(vk, 0);
            if ctrl {
                self.queue(HostEvent::KeyboardInput {
                    key: key(0x11),
                    pressed: true,
                    text: None,
                });
            }
            for pressed in [true, false] {
                self.queue(HostEvent::KeyboardInput {
                    key: key(vk),
                    pressed,
                    text: None,
                });
            }
            if ctrl {
                self.queue(HostEvent::KeyboardInput {
                    key: key(0x11),
                    pressed: false,
                    text: None,
                });
            }
        }
        if let Some((name, from, blank)) = &s.new_weenie {
            self.new_weenie(name, *from, *blank)?;
        }
        if let Some(t) = &s.edit {
            let pack = self.session.packs()[self.session.target()].name.clone();
            let edit = lyceum_foundry::script::action(t, &pack)?;
            self.edit(&edit)?;
        }
        match s.live {
            Some(true) => {
                self.set_live(true)?;
                self.wait_live()?;
            }
            Some(false) if s.play.is_none() => self.set_live(false)?,
            _ => {}
        }
        if let Some(name) = &s.character {
            self.characters.select(name)?;
        }
        if s.reset_character == Some(true) {
            self.make_character()?;
        }
        if let Some(q) = &s.gdle_quests {
            self.gdle_quests.clone_from(q);
        }
        if let Some(target) = s.export {
            self.export_world(target, true)?;
        }
        if let Some(extra) = &s.play {
            let code = self.play(extra, true)?;
            tracing::info!("the client ended: {code:?}");
            if code != Some(0) {
                return Err(format!("the client ended with {code:?}"));
            }
            if s.live == Some(false) {
                self.set_live(false)?;
            }
        }
        Ok(())
    }

    /// Queue a drag of the selected static's or spawn's handle over the next four frames: the
    /// press, two moves, the release.
    ///
    /// # Errors
    /// Nothing is selected, or the handle is not on screen.
    pub fn queue_drag(&mut self, d: crate::script::Drag) -> Result<(), String> {
        let h = self
            .handles()
            .ok_or("a drag needs a selected static or spawn")?;
        let (from, to, mid) = if d.handle == Handle::Turn {
            let n = h.ring.len().max(2) - 1;
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let at = |deg: f32| {
                let i = ((deg.rem_euclid(360.0) / 360.0) * n as f32).round() as usize;
                h.ring[i.min(n)]
            };
            // Taken on the side of the ring nearest the camera, below the static on screen.
            let start = 270.0;
            (at(start), at(start + d.by), at(start + d.by * 0.5))
        } else {
            let tip = h
                .arrows
                .iter()
                .find(|(k, _)| *k == d.handle)
                .ok_or("that arrow is not on screen")?
                .1;
            let (dx, dy) = (tip.0 - h.origin.0, tip.1 - h.origin.1);
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let from = (h.origin.0 + dx * 0.6, h.origin.1 + dy * 0.6);
            let to = (from.0 + dx / len * d.by, from.1 + dy / len * d.by);
            (from, to, ((from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5))
        };
        let moved = |p: (f32, f32)| HostEvent::CursorMoved {
            x: f64::from(p.0),
            y: f64::from(p.1),
        };
        let button = |pressed| HostEvent::MouseInput {
            button: MouseButton::Left,
            pressed,
        };
        self.later.push_back(vec![moved(from), button(true)]);
        self.later.push_back(vec![moved(mid)]);
        self.later.push_back(vec![moved(to)]);
        self.later.push_back(vec![button(false)]);
        Ok(())
    }

    /// Run `steps` over `frames` frames, writing `captures` as their frames are drawn.
    ///
    /// # Errors
    /// A step that fails, or a capture that will not write.
    pub fn run_script(
        &mut self,
        steps: &[Step],
        frames: u64,
        captures: &[(u64, PathBuf)],
    ) -> Result<(), String> {
        // The model browser's names first, so a capture shows them whatever the machine; and
        // each frame the pictures the frame before asked for, for the same reason.
        self.wait_for_names()?;
        for n in 1..=frames {
            self.wait_for_pictures();
            for s in steps.iter().filter(|s| s.frame == n) {
                self.step(s).map_err(|e| format!("frame {n}: {e}"))?;
            }
            if !self.frame() {
                break;
            }
            for (_, path) in captures.iter().filter(|(f, _)| *f == n) {
                self.capture(path)?;
            }
        }
        Ok(())
    }

    /// The static `name` of landblock `lb`, as selected.
    ///
    /// # Errors
    /// No such static.
    pub fn select_static(&mut self, lb: u16, name: &StaticName) -> Result<(), String> {
        self.step(&Step {
            select: Some((lb, name.clone())),
            ..Step::default()
        })
    }
}

/// What a click on the panels or a key asks for.
#[derive(Debug, Clone, PartialEq)]
enum UiAction {
    Select(Selection),
    /// A selection made where it shows already (the dungeon's grid): no other tab brought forward.
    SelectHere(Selection),
    /// A model chosen in the Place tool.
    OpenModel(DataId),
    /// The question before a dungeon is taken away.
    AskDeleteDungeon(u16),
    Favorite(DataId),
    Mode(Mode),
    Undo,
    Redo,
    /// The world taken to the point after the history's first steps, this many ([`Edit::JumpTo`]).
    JumpTo(usize),
    /// The point the world stands at named, or its name taken away.
    NameCheckpoint(Option<String>),
    Save,
    Delete,
    Deselect,
    ToggleWalk,
    /// The view from straight above shown, or left.
    TopDown,
    Snap,
    /// The move handles switched between the selection's own axes and the world's.
    Axes,
    /// The selection put at the point under the pointer, or at the camera.
    MoveTo(MoveTo),
    /// The flying camera made to stop at things, or to pass through them.
    Collide,
    /// The flying speed a step faster or slower.
    Speed(i32),
    Model(DataId),
    Brush(Brush),
    /// How the brush is put down: dabbed, along a line, or flooded.
    Shape(Shape),
    /// What the stamps do with the pointer; an area copied (and with `true` straight to putting it
    /// down); the stamp turned; kept in the library, taken from it, or taken out of it.
    StampMode(StampMode),
    StampCopy(bool),
    StampTurn,
    StampSave(String),
    StampLoad(String),
    StampDelete(String),
    /// The heightmap range's land written as its images, or set from them.
    HeightmapExport,
    HeightmapImport,
    /// The brush's radius a step bigger or smaller.
    Radius(i32),
    Amount(i32),
    Weenie(Weenie),
    Vertex(Field, i32),
    SnapStatic,
    GoTo(u16, Vec3),
    /// The camera to a place the Go to box named, or to a bookmark's view.
    GoToPlace(goto::Place),
    /// The camera to what the Go to box's text names: a landblock, a cell, or a place's name.
    GoToText(String),
    /// The camera as it stands kept as a bookmark of this name; a bookmark taken away.
    AddBookmark(String),
    RemoveBookmark(usize),
    /// The browser's shelf: one category (or all), one tag (or any).
    Category(Option<Category>),
    Tag(Option<String>),
    /// A tag given to a model, or taken from it.
    TagModel(DataId, String, bool),
    /// The spawn browser's category, or all.
    WeenieCategory(Option<Category>),
    /// A change of a weenie's form, named by the weenie; several made together, as one step.
    Form(Weenie, FormEdit),
    Forms(Weenie, Vec<FormEdit>),
    /// The weenie tab brought forward.
    ShowWeenie,
    /// The camera flown to world meters.
    FlyTo(f32, f32),
    /// The map zoomed in (`> 1`) or out by a factor.
    MapZoom(f32),
    /// The dungeon kit's piece chosen (its place in the kit).
    Piece(usize),
    /// The chosen piece set down on a square of the grid; where to build chosen (or let go) for
    /// the palette to offer what fits there, and one of those put in; the ghost turned (or the
    /// next placement at its square).
    PlaceOnSquare((i32, i32)),
    Target(Option<Target>),
    PlaceFit(usize),
    GhostTurn,
    /// The chosen building turned a quarter; its layout and its furniture chosen (a variant by its
    /// place in the layout's list, or none).
    BuildingTurn,
    BuildingLayout(usize),
    BuildingFurnishing(Option<usize>),
    /// The chosen house dropped as one players can buy, or as a plain building.
    BuildingHouse(bool),
    /// A room of the pack lifted to be set down elsewhere.
    LiftRoom(u16, u16),
    /// The selection set to a place (landblock meters of the landblock) and a heading, typed or
    /// stepped.
    SetPlace(Selection, u16, Vec3, f32),
    /// The grid showing a floor, by its height; a floor up or down.
    Floor(f32),
    FloorStep(i32),
    /// Build an empty dungeon of a game's pieces.
    DungeonGame(u16, dungeon::Game),
    /// A cell of a landblock selected, and flown into.
    ChooseCell(u16, u16),
    /// The editor's own world started, or stopped; the client started in it, and how.
    Live(bool),
    FetchDatabase,
    Play,
    PlayOptions(play::PlayOptions),
    /// The Characters tab shown; a recipe selected, made new, deleted, changed; a character on
    /// the server the builder said to replace.
    OpenCharacters,
    /// A tab of the world's data shown: Rows, Rules, Starting Areas or Tables.
    OpenTab(Tab),
    /// Edit Content, at a weenie when one is given.
    EditContent(Option<Weenie>),
    /// The forms Edit Content covers shown here too, or hidden.
    ContentTools(bool),
    /// The world another program changed is read again, or stays as it was read.
    ReadAgain,
    ReadLater,
    ChooseRecipe(String),
    NewRecipe(String),
    DeleteRecipe(String),
    RecipeChanged,
    ReplaceCharacter(String),
    /// The selected recipe's character made from its recipe now; exported.
    ResetCharacter,
    ExportCharacter,
    /// The selected recipe's choices kept as the builder's own archetype of this name.
    SaveArchetype(String),
    /// Entry of the Nearby list as shown: selected, and flown to.
    Nearby(usize),
    /// A change asked of the Quests tab.
    Quest(QuestAction),
    /// A change asked of the Loot tab.
    Loot(LootAction),
    /// The talk chosen over a weenie's emotes, asked of the editor's world.
    Talk(Weenie),
    /// Into a dungeon, in dungeon mode; a new one (near a landblock, else the camera); back out;
    /// its name and its look (the world's dungeon whose look it takes).
    EnterDungeon(u16),
    NewDungeon(Option<u16>),
    LeaveDungeon,
    NameDungeon(u16, String),
    DungeonLook(u16, Option<u16>),
    /// A dungeon taken away (one of the world's own once the creator confirms it); the question
    /// answered no.
    DeleteDungeon(u16),
    /// Of the files another program changed too: mine saved over them, theirs read in place of
    /// mine, or neither yet.
    SaveMine,
    TakeDisk,
    LeaveUnsaved,
    /// The window closed with what isn't saved saved first, or lost; or left open.
    SaveAndClose,
    CloseUnsaved,
    KeepOpen,
    KeepDungeon,
    /// The selected statics and spawns copied beside themselves.
    Duplicate,
    /// New Weenie opened, plain or a copy of a weenie; its Make it pressed.
    NewWeenie(Option<Weenie>),
    MakeWeenie,
    /// A portal sent where the camera is, or into a dungeon.
    DestinationHere(Weenie),
    DestinationDungeon(Weenie, u16),
    /// Edit asked of a weenie (at a field of its form, by its key): the editor opened on it.
    EditWeenie(Weenie, Option<String>),
    /// A weenie's file put back as saved; the pack's change of a server's class taken away.
    PutBackSaved(Weenie),
    PutBackServer(u32),
    /// A pack's own weenie deleted, once nothing names it; one a repository's layer makes, asked
    /// about first while anything does: deleted with what names it, or kept.
    DeleteWeenie(Weenie),
    DeleteWeenieWithUses(Weenie),
    KeepWeenie,
    /// A world repository's weenie taken away in the patch being edited (`true`), or no longer.
    RemoveInPatch(u32, bool),
    /// The editor back to the weenie it showed before, or forward again.
    EditorBack,
    EditorForward,
    /// The weenies that name a weenie, listed in the Definition pane.
    FindUsages(Weenie),
    /// The editor at the field a finding of its weenie's file is about, by the finding's line.
    FindingAt(Weenie, usize),
    /// A spawn selected and flown to.
    GoToSpawn(PathBuf, String),
    /// A spawn made to set off another, or nothing; the next click in the world picking what a
    /// spawn sets off, or that picking let go of.
    Link(sets_off::SpawnRef, Option<sets_off::SpawnRef>),
    PickLinkTarget(Option<sets_off::SpawnRef>),
    /// The playtest stopped.
    StopPlay,
    /// The panels drawn at this scale (pixels to the point).
    UiScale(f32),
}

/// A scale as a whole percentage.
#[must_use]
pub fn percent(scale: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a percentage
    let p = (scale * 100.0).round().max(0.0) as u32;
    p
}

/// How many of the status bar's messages the log keeps.
const LOG_LINES: usize = 500;

/// How many frames the status bar shows a new panels' scale for: three seconds at 60 a second.
const UI_SCALE_NOTE_FRAMES: u32 = 180;

/// The file in the editor's settings folder that keeps the panels' scale.
const UI_SCALE_FILE: &str = "lyceum-view.toml";

fn amount_of(b: Brush) -> u8 {
    match b {
        Brush::Raise(n) | Brush::Lower(n) => n,
        _ => 1,
    }
}

fn value_of(b: Brush) -> u16 {
    match b {
        Brush::Terrain(v) | Brush::Scene(v) | Brush::Road(v) => v,
        _ => 0,
    }
}

/// The brush with its amount or value moved by `d`.
fn step_brush(b: Brush, d: i32) -> Brush {
    let n = |v: u8| u8::try_from((i32::from(v) + d).clamp(1, 40)).unwrap_or(1);
    let v = |x: u16, max: i32| u16::try_from((i32::from(x) + d).clamp(0, max)).unwrap_or(0);
    match b {
        Brush::Raise(a) => Brush::Raise(n(a)),
        Brush::Lower(a) => Brush::Lower(n(a)),
        // A step moves among the types; a variant chosen goes with it.
        Brush::Terrain(x) => Brush::Terrain(v(lyceum_foundry::land::ground_type(x), 31)),
        Brush::Scene(x) => Brush::Scene(v(x, 31)),
        Brush::Road(x) => Brush::Road(v(x, 3)),
        other => other,
    }
}

/// Each terrain type's color on the map: the mean of the texture its ground is drawn with (a
/// gray where it has none).
fn terrain_colors(
    store: &dereth_dat::RetailDatStore,
    region: &dereth_assets::Region,
) -> Vec<[u8; 3]> {
    let textures = dereth_scene::textures::TextureStore::new(store);
    let descs = region
        .land_surf
        .tex_merge
        .as_ref()
        .map(|t| t.terrain_desc.as_slice())
        .unwrap_or_default();
    (0..region.terrain_types.len().max(33))
        .map(|i| {
            let tex = descs
                .iter()
                .find(|d| usize::try_from(d.terrain_type).ok() == Some(i))
                .map(|d| d.tex_gid);
            tex.and_then(|t| textures.bgra8(t).ok())
                .filter(|img| !img.pixels.is_empty())
                .map_or([128, 128, 128], |img| {
                    let mut sum = [0u64; 3];
                    for [b, g, r, _] in &img.pixels {
                        sum[0] += u64::from(*r);
                        sum[1] += u64::from(*g);
                        sum[2] += u64::from(*b);
                    }
                    let n = img.pixels.len() as u64;
                    sum.map(|v| u8::try_from(v / n).unwrap_or(u8::MAX))
                })
        })
        .collect()
}

/// The server's names the forms show: from `--schema`, else written by `empyrean-import schema`
/// when the server's tools are found (`--empyrean`, else beside the editor; kept under `cache`); none
/// otherwise.
fn read_schema(
    args: &Args,
    cache: &Path,
) -> Result<Option<lyceum_foundry::content::Schema>, String> {
    let read = |p: &Path| -> Result<lyceum_foundry::content::Schema, String> {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        lyceum_foundry::content::Schema::read(&text).map_err(|e| format!("{}: {e}", p.display()))
    };
    if let Some(p) = &args.schema {
        return read(p).map(Some);
    }
    let Some(tool) = crate::live::program(args.empyrean.as_deref(), "empyrean-import") else {
        return Ok(None);
    };
    let out = cache.join("schema.json");
    let _ = std::fs::create_dir_all(cache);
    let ran = std::process::Command::new(&tool)
        .args(["schema", "--out"])
        .arg(&out)
        .status();
    match ran {
        Ok(s) if s.success() => read(&out).map(Some),
        _ => {
            tracing::warn!("{} wrote no schema: the forms show numbers", tool.display());
            Ok(None)
        }
    }
}

#[path = "rows_tab.rs"]
mod rows_tab;

#[path = "stamps.rs"]
mod stamps;

#[path = "heightmaps.rs"]
mod heightmaps;
pub use stamps::StampMode;

#[path = "history_tab.rs"]
mod history_tab;

#[path = "month_play.rs"]
pub mod month_play;

#[path = "goto.rs"]
pub mod goto;

#[path = "rules_tab.rs"]
mod rules_tab;

#[path = "start_points_tab.rs"]
mod start_points_tab;

#[path = "areas_tab.rs"]
mod areas_tab;

#[path = "clothing_page.rs"]
pub mod clothing_page;
#[path = "tables_tab.rs"]
mod tables_tab;

#[path = "contracts_page.rs"]
mod contracts_page;

#[path = "pull_dungeon.rs"]
mod pull_dungeon;

#[path = "rows_edit.rs"]
mod rows_edit;

#[path = "repo_check.rs"]
mod repo_check;

#[path = "characters_tab.rs"]
mod characters_tab;

#[path = "character_gear.rs"]
mod character_gear;

#[path = "character_build.rs"]
mod character_build;

#[path = "character_extras_tab.rs"]
mod character_extras_tab;

/// The spawns' looks the editor draws by: each spawn's landblock and setup, by its file and guid.
type Looks = BTreeMap<(PathBuf, String), (u16, Option<DataId>)>;

/// The landblocks whose spawns look otherwise in `now` than in `drawn`: a spawn's setup changed,
/// or a spawn come or gone (the landblock it stood in, as drawn).
fn looks_changed(drawn: &Looks, now: &Looks) -> BTreeSet<u16> {
    let mut landblocks = BTreeSet::new();
    for (k, v) in now {
        if drawn.get(k) != Some(v) {
            landblocks.insert(v.0);
        }
    }
    for (k, v) in drawn {
        if !now.contains_key(k) {
            landblocks.insert(v.0);
        }
    }
    landblocks
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: which landblocks the editor draws again when its spawns change)
    use super::*;

    /// A line is the road brush's alone, and a fill the terrain brush's; every brush dabs.
    #[test]
    fn a_line_is_for_roads_and_a_fill_for_terrain() {
        for b in [
            Brush::Road(1),
            Brush::Terrain(3),
            Brush::Raise(1),
            Brush::Scene(2),
        ] {
            assert!(Shape::Brush.fits(b));
            assert_eq!(Shape::Line.fits(b), matches!(b, Brush::Road(_)), "{b:?}");
            assert_eq!(Shape::Fill.fits(b), matches!(b, Brush::Terrain(_)), "{b:?}");
        }
    }

    fn key(guid: &str) -> (PathBuf, String) {
        (PathBuf::from("landblock/0101.toml"), guid.to_owned())
    }

    /// Edits made while a write of the overlay goes on are gathered into one write: every
    /// landblock any reached, SQL if any changed it, and checked later as the last says.
    #[test]
    fn the_edits_made_while_a_write_goes_on_make_one_write() {
        let edit = |lbs: &[u16], sql: bool| Touched {
            landblocks: lbs.iter().copied().collect(),
            sql,
            ..Touched::default()
        };
        let mut queued = None;
        gather(&mut queued, &edit(&[0x6498], false), true);
        gather(&mut queued, &edit(&[0x6498, 0x6499], false), true);
        gather(&mut queued, &edit(&[0x6598], true), false);
        let (all, later) = queued.take().expect("one write waiting");
        assert_eq!(
            all.landblocks.into_iter().collect::<Vec<_>>(),
            [0x6498, 0x6499, 0x6598]
        );
        assert!(all.sql);
        assert!(!later, "the last edit's word");
        assert!(queued.is_none());
    }

    /// On a world repository that numbers its own classes, its own weenies are those classes and
    /// its packs' named ones, not the library's classes its packs carry; elsewhere, the packs'.
    #[test]
    fn a_worlds_own_weenies_are_its_own_classes_not_its_librarys() {
        let own = Some((2_000_000, 2_999_999));
        assert!(own_weenie(&Weenie::Class(2_400_000), true, own));
        assert!(
            !own_weenie(&Weenie::Class(2082), true, own),
            "the library's"
        );
        assert!(own_weenie(
            &Weenie::Symbol("emergence:guard".into()),
            true,
            own
        ));
        assert!(
            own_weenie(&Weenie::Class(2082), true, None),
            "a pack's copy"
        );
        assert!(
            !own_weenie(&Weenie::Class(2082), false, None),
            "the server's"
        );
    }

    /// A world repository opens where its characters start, though its packs change dungeons far
    /// from there; a world with no start opens at its first edit.
    #[test]
    fn a_world_opens_where_its_characters_start_before_its_first_edit() {
        let start = Some(0x629A);
        let edit = Some(0x018E);
        assert_eq!(opening_landblock(None, start, edit, 0xA9B4), 0x629A);
        assert_eq!(opening_landblock(Some(0x7697), start, edit, 0xA9B4), 0x7697);
        assert_eq!(opening_landblock(None, None, edit, 0xA9B4), 0x018E);
        assert_eq!(opening_landblock(None, None, None, 0xA9B4), 0xA9B4);
    }

    /// A spawn a world repository's rows bring, one whose setup is learned or changed, and one
    /// taken away each draw their landblock again; a spawn as it was draws nothing again.
    #[test]
    fn a_spawn_come_gone_or_given_its_setup_draws_its_landblock_again() {
        let drawn: Looks = BTreeMap::from([
            (key("0x70101800"), (0x0101, Some(DataId(0x0200_0001)))),
            (key("0x70102800"), (0x0102, None)),
            (key("0x70103800"), (0x0103, Some(DataId(0x0200_0002)))),
        ]);
        assert!(looks_changed(&drawn, &drawn).is_empty());
        let now: Looks = BTreeMap::from([
            (key("0x70101800"), (0x0101, Some(DataId(0x0200_0001)))),
            (key("0x70102800"), (0x0102, Some(DataId(0x0200_07DD)))),
            (key("0x70104800"), (0x0104, Some(DataId(0x0200_07DD)))),
        ]);
        assert_eq!(
            looks_changed(&drawn, &now),
            BTreeSet::from([0x0102, 0x0103, 0x0104])
        );
        assert_eq!(
            looks_changed(&BTreeMap::new(), &now),
            BTreeSet::from([0x0101, 0x0102, 0x0104]),
            "a repository opened over nothing drawn draws every landblock its rows place in"
        );
    }

    /// A month's spawn stays selected once it is moved, which writes it in a file of its own, and
    /// once that is taken back.
    #[test]
    fn a_spawn_stays_selected_wherever_it_is_written_now_and_not_once_it_is_gone() {
        let spawn = |file: &str, guid: &str| Selection::Spawn {
            file: file.into(),
            guid: guid.into(),
        };
        let world = |all: &[(&str, &str)]| -> Vec<(PathBuf, String)> {
            let of = |(f, g): &(&str, &str)| (PathBuf::from(f), (*g).to_owned());
            all.iter().map(of).collect()
        };
        let month = world(&[("A9B4.sql", "0x7A9B4050"), ("A9B4.sql", "0x7A9B4051")]);
        let moved = world(&[("spawn.sql", "0x7A9B4050"), ("A9B4.sql", "0x7A9B4051")]);
        let (was, is) = (
            spawn("A9B4.sql", "0x7A9B4050"),
            spawn("spawn.sql", "0x7A9B4050"),
        );
        assert_eq!(was.clone().among(&month), Some(was.clone()));
        assert_eq!(was.clone().among(&moved), Some(is.clone()));
        assert_eq!(is.among(&month), Some(was.clone()));
        assert_eq!(was.among(&moved[1..]), None);
        let ground = Selection::Vertex { gx: 1, gy: 2 };
        assert_eq!(ground.clone().among(&[]), Some(ground));
    }
}
