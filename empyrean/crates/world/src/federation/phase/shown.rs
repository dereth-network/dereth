//! What this world shows of another world's character: its look and what it holds, of the ids this
//! world's files have and no larger than a player, and the motions its motion table can play.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use dereth_assets::motion::MotionData;
use dereth_network_protocol::phase::{
    HeldItem, Look, PartChange, PhaseState as State, Subpalette, TextureChange, NON_COMBAT,
};
use empyrean_dat::file_types::MotionTable;
use empyrean_dat::physics::reach::{model_reach, part_places, PartPlace};
use empyrean_dat::DatManager;
use empyrean_entity::enums::MotionCommand;

use super::motion::TURN_RATE;

/// The look a phantom wears when this world's files lack its setup or its motion table, or when it
/// would stand larger than a player could: the plain human of the files.
pub const PLAIN_SETUP: u32 = 0x0200_0001;
/// See [`PLAIN_SETUP`].
pub const PLAIN_MOTION_TABLE: u32 = 0x0900_0001;
/// The plain human's sounds and effects, where the files have them, so that it is heard and plays
/// effects as a player does.
pub const PLAIN_SOUND_TABLE: u32 = 0x2000_0001;
/// See [`PLAIN_SOUND_TABLE`].
pub const PLAIN_EFFECT_TABLE: u32 = 0x3400_0004;

/// The farthest any part of a phantom's body, or of an item it holds, may reach from its origin, in
/// meters. The players of the game's files reach 3.4, dressed in the largest of its armor 4.7, and
/// the largest thing they hold 5.4.
pub const MOST_REACH: f32 = 5.5;

/// The scales a phantom's body and a held item are drawn at: another world's number is brought
/// within these.
pub const BODY_SCALE: (f64, f64) = (0.5, 2.0);
/// See [`BODY_SCALE`].
pub const HELD_SCALE: (f64, f64) = (0.1, 5.0);

/// What this world's files say of the models and motions phantoms are drawn with, each read once.
#[derive(Debug, Default)]
pub(super) struct Files {
    setups: HashMap<u32, Option<Arc<[PartPlace]>>>,
    models: HashMap<u32, f32>,
    tables: HashMap<u32, Option<Arc<Table>>>,
}

impl Files {
    /// How far a setup reaches from its origin, in meters at `scale`, with `parts` in place of its
    /// own; none when the files have no such setup.
    #[allow(clippy::cast_possible_truncation)] // within the scale bounds
    fn reach(
        &mut self,
        dats: &DatManager,
        setup: u32,
        parts: &[PartChange],
        scale: Option<f64>,
    ) -> Option<f32> {
        let places = self
            .setups
            .entry(setup)
            .or_insert_with(|| part_places(dats, setup).map(Arc::from))
            .clone()?;
        let mut most = 0.0_f32;
        for (i, p) in places.iter().enumerate() {
            let changed = parts.iter().rfind(|c| usize::from(c.part) == i);
            let model = changed.map_or(p.model, |c| c.id);
            let reach = *self
                .models
                .entry(model)
                .or_insert_with(|| model_reach(dats, model).unwrap_or(0.0));
            most = most.max(p.out + reach * p.scale);
        }
        Some(most * scale.unwrap_or(1.0) as f32)
    }

    /// What the motion table `id` plays; none when the files have no such table.
    fn table(&mut self, dats: &DatManager, id: u32) -> Option<Arc<Table>> {
        self.tables
            .entry(id)
            .or_insert_with(|| {
                dats.portal_dat()
                    .read_from_dat::<MotionTable>(id)
                    .map(|t| Arc::new(Table::of(&t)))
            })
            .clone()
    }

    /// `look` as this world shows it, with what its motion table plays.
    pub fn look(&mut self, dats: &DatManager, look: &Look) -> Shown {
        let portal = dats.portal_dat();
        let has = |id| portal.contains_file(id);
        let mut look = as_shown(look, &has);
        if self
            .reach(dats, look.setup, &look.parts, look.scale)
            .is_some_and(|r| r > MOST_REACH)
        {
            look = plain(&look, &has);
        }
        let table = self.table(dats, look.motion_table);
        Shown { look, table }
    }

    /// The items of `items` this world shows, each as it shows it, by the place it is held.
    pub fn held(&mut self, dats: &DatManager, items: &[HeldItem]) -> Vec<HeldItem> {
        let portal = dats.portal_dat();
        items
            .iter()
            .filter_map(|i| held_as_shown(i, &|id| portal.contains_file(id)))
            .filter(|i| {
                self.reach(dats, i.setup, &i.parts, i.scale)
                    .is_none_or(|r| r <= MOST_REACH)
            })
            .collect()
    }
}

/// A look as this world shows it.
#[derive(Debug, Clone)]
pub(super) struct Shown {
    pub look: Look,
    /// What its motion table plays; none when this world cannot read it, which decides nothing.
    pub table: Option<Arc<Table>>,
}

impl Shown {
    /// `state` with its motion as the motion table has it: a command the table lacks is left out
    /// (forward, standing), a stance it lacks is the peaceful one, and a one-shot motion it lacks
    /// is dropped.
    pub fn playing(&self, state: &State) -> State {
        let mut state = state.clone();
        let Some(table) = &self.table else {
            return state;
        };
        let m = &mut state.motion;
        if !table.has(m.stance) {
            m.stance = NON_COMBAT;
        }
        if m.forward.is_some_and(|c| !table.has(c)) {
            (m.forward, m.forward_speed) = (None, None);
        }
        if m.side.is_some_and(|c| !table.has(c)) {
            (m.side, m.side_speed) = (None, None);
        }
        if m.turn.is_some_and(|c| !table.has(c)) {
            (m.turn, m.turn_speed) = (None, None);
        }
        state.actions.retain(|a| table.has(a.command));
        state
    }

    /// How fast a turn turns it at speed 1 in `stance`, in radians a second.
    pub fn turn_rate(&self, stance: u32) -> f64 {
        self.table
            .as_ref()
            .and_then(|t| t.turn_rate(stance))
            .unwrap_or(TURN_RATE)
    }
}

/// What a motion table plays: the commands it names, and how fast it turns a body.
#[derive(Debug, Default)]
pub struct Table {
    /// The low halves of its commands (in the final numbering, as the server reads every table):
    /// its styles, cycles, modifiers and links' motions.
    commands: HashSet<u16>,
    /// How fast its turns turn a body at speed 1, in radians a second, by their keys: those added
    /// to a motion the body already has, and those in place.
    added: HashMap<u32, f64>,
    in_place: HashMap<u32, f64>,
}

const TURN: u32 = MotionCommand::TurnRight.0 & 0x00FF_FFFF;

impl Table {
    /// What `table` plays.
    #[must_use]
    pub fn of(table: &MotionTable) -> Self {
        let low = |key: &u32| u16::try_from(key & 0xFFFF).unwrap_or_default();
        let turns = |of: &[MotionData]| {
            let mut rates = HashMap::new();
            for m in of.iter().filter(|m| m.key & 0xFFFF == TURN) {
                let rate = m.omega.map(|o| f64::from(o.z).abs()).filter(|r| *r > 0.0);
                rates.entry(m.key).or_insert(rate);
            }
            rates
                .into_iter()
                .filter_map(|(k, r)| r.map(|r| (k, r)))
                .collect()
        };
        Self {
            commands: table
                .style_defaults
                .keys()
                .map(low)
                .chain(
                    table
                        .cycles
                        .iter()
                        .chain(&table.modifiers)
                        .chain(table.links.values().flatten())
                        .map(|m| low(&m.key)),
                )
                .collect(),
            added: turns(&table.modifiers),
            in_place: turns(&table.cycles),
        }
    }

    /// Whether it names `command`.
    #[must_use]
    pub fn has(&self, command: u32) -> bool {
        u16::try_from(command & 0xFFFF).is_ok_and(|c| self.commands.contains(&c))
    }

    /// How fast its turn turns a body at speed 1 in `stance`, in radians a second: the turn the
    /// client adds to a motion it already has (the stance's own, else any stance's), else the
    /// stance's turning in place; none when it names no turn.
    #[must_use]
    pub fn turn_rate(&self, stance: u32) -> Option<f64> {
        let styled = (stance << 16) | TURN;
        self.added
            .get(&styled)
            .or_else(|| self.added.get(&TURN))
            .or_else(|| self.in_place.get(&styled))
            .copied()
    }
}

/// The plain look of [`PLAIN_SETUP`], for the character of `look`, with the tables of its sounds and
/// effects the files have.
fn plain(look: &Look, has: &dyn Fn(u32) -> bool) -> Look {
    Look {
        who: look.who.clone(),
        setup: PLAIN_SETUP,
        motion_table: PLAIN_MOTION_TABLE,
        sound_table: Some(PLAIN_SOUND_TABLE).filter(|&id| has(id)),
        effect_table: Some(PLAIN_EFFECT_TABLE).filter(|&id| has(id)),
        palette: None,
        subpalettes: Vec::new(),
        textures: Vec::new(),
        parts: Vec::new(),
        scale: None,
    }
}

/// A scale within `bounds`; none for the model's own size.
fn scale_within(scale: Option<f64>, bounds: (f64, f64)) -> Option<f64> {
    scale.map(|s| s.clamp(bounds.0, bounds.1))
}

/// The ranges of a palette replaced that this world draws: none without the palette they replace.
fn ranges(
    palette: Option<u32>,
    ranges: &[Subpalette],
    has: &dyn Fn(u32) -> bool,
) -> Vec<Subpalette> {
    let known = ranges.iter().filter(|s| palette.is_some() && has(s.id));
    known.copied().collect()
}

fn textures(changes: &[TextureChange], has: &dyn Fn(u32) -> bool) -> Vec<TextureChange> {
    let known = changes.iter().filter(|c| has(c.old) && has(c.new));
    known.copied().collect()
}

fn parts(changes: &[PartChange], has: &dyn Fn(u32) -> bool) -> Vec<PartChange> {
    changes.iter().filter(|p| has(p.id)).copied().collect()
}

/// `look` as this world shows it: of the ids its files have, at a player's scale. A setup or a
/// motion table they lack makes it the plain look of [`PLAIN_SETUP`]; any other id they lack is
/// left out.
#[must_use]
pub fn as_shown(look: &Look, has: &dyn Fn(u32) -> bool) -> Look {
    if !has(look.setup) || !has(look.motion_table) {
        return plain(look, has);
    }
    let palette = look.palette.filter(|&id| has(id));
    Look {
        who: look.who.clone(),
        setup: look.setup,
        motion_table: look.motion_table,
        sound_table: look.sound_table.filter(|&id| has(id)),
        effect_table: look.effect_table.filter(|&id| has(id)),
        palette,
        subpalettes: ranges(palette, &look.subpalettes, has),
        textures: textures(&look.textures, has),
        parts: parts(&look.parts, has),
        scale: scale_within(look.scale, BODY_SCALE),
    }
}

/// `item` as this world shows it: of the ids its files have, at a held item's scale; none when they
/// lack its setup.
#[must_use]
pub fn held_as_shown(item: &HeldItem, has: &dyn Fn(u32) -> bool) -> Option<HeldItem> {
    if !has(item.setup) {
        return None;
    }
    let palette = item.palette.filter(|&id| has(id));
    Some(HeldItem {
        palette,
        subpalettes: ranges(palette, &item.subpalettes, has),
        textures: textures(&item.textures, has),
        parts: parts(&item.parts, has),
        scale: scale_within(item.scale, HELD_SCALE),
        ..item.clone()
    })
}

/// Whether two held items are drawn as the same object, created alike: the same setup, palette,
/// scale, translucency and name (how and where it is held, and its other changes, can change on an
/// object held already).
pub(super) fn same_object(a: &HeldItem, b: &HeldItem) -> bool {
    a.setup == b.setup
        && a.palette == b.palette
        && a.scale == b.scale
        && a.translucency == b.translucency
        && a.name == b.name
}

/// Whether two held items differ in their changes to their palette, textures or parts.
pub(super) fn other_changes(a: &HeldItem, b: &HeldItem) -> bool {
    a.subpalettes != b.subpalettes || a.textures != b.textures || a.parts != b.parts
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use dereth_assets::common::{SwVertex, VertexArray};
    use dereth_assets::geometry::{Placement, SetupOrder};
    use dereth_assets::{GfxObj, Setup, Sphere};
    use dereth_network_protocol::phase::Motion;
    use dereth_network_protocol::Address;
    use dereth_primitives::{DataId, Frame, Quat, Vec3};
    use empyrean_dat::FakeDats;
    use empyrean_entity::enums::MotionStance;

    use super::*;

    fn look() -> Look {
        Look {
            who: Address::parse("Ann@frost").expect("an address"),
            setup: 0x0200_0004,
            motion_table: 0x0900_0001,
            sound_table: Some(0x2000_0001),
            effect_table: Some(0x3400_0004),
            palette: Some(0x0400_007E),
            subpalettes: vec![
                Subpalette {
                    id: 0x0400_02BD,
                    offset: 0x18,
                    length: 0x08,
                },
                Subpalette {
                    id: 0x0400_9999,
                    offset: 0,
                    length: 0x18,
                },
            ],
            textures: vec![TextureChange {
                part: 16,
                old: 0x0500_0CAD,
                new: 0x0500_0CB2,
            }],
            parts: vec![PartChange {
                part: 1,
                id: 0x0100_0E5C,
            }],
            scale: None,
        }
    }

    /// Divergence: V-phasing
    ///
    /// A look is shown with the ids this world's files have: one they lack is left out, a palette
    /// range without its palette goes with it, and a setup or motion table they lack makes the
    /// phantom wear the plain look, with the human's sounds and effects where the files have them.
    #[test]
    fn a_look_shows_only_the_ids_this_worlds_files_have() {
        let l = look();
        let all = as_shown(&l, &|_| true);
        assert_eq!(all, l, "every id known: the look as it came");
        let some = as_shown(&l, &|id| id != 0x0400_9999 && id != 0x2000_0001);
        assert_eq!(some.subpalettes, vec![l.subpalettes[0]]);
        assert_eq!(some.sound_table, None);
        assert_eq!(some.effect_table, l.effect_table);
        let no_palette = as_shown(&l, &|id| id != 0x0400_007E);
        assert!(no_palette.palette.is_none() && no_palette.subpalettes.is_empty());
        let no_setup = as_shown(&l, &|id| id != 0x0200_0004);
        assert_eq!(
            (no_setup.setup, no_setup.motion_table),
            (PLAIN_SETUP, PLAIN_MOTION_TABLE)
        );
        assert!(no_setup.subpalettes.is_empty() && no_setup.parts.is_empty());
        assert_eq!(
            (no_setup.sound_table, no_setup.effect_table),
            (Some(PLAIN_SOUND_TABLE), Some(PLAIN_EFFECT_TABLE)),
            "heard and playing effects as a player is"
        );
        let silent = as_shown(&l, &|id| id != 0x0200_0004 && id != PLAIN_SOUND_TABLE);
        assert_eq!(silent.sound_table, None, "only tables the files have");
        let no_table = as_shown(&l, &|id| id != 0x0900_0001);
        assert_eq!(no_table.setup, PLAIN_SETUP);
    }

    /// A setup of the models named, each so many meters above its origin.
    fn setup(id: u32, parts: &[(u32, f32)]) -> Setup {
        let none = DataId(0);
        let nothing = Sphere {
            center: Vec3::default(),
            radius: 0.0,
        };
        let frames = parts
            .iter()
            .map(|(_, z)| Frame::new(Vec3::new(0.0, 0.0, *z), Quat::IDENTITY))
            .collect();
        Setup {
            id: DataId(id),
            flags: 0,
            parts: parts.iter().map(|(p, _)| DataId(*p)).collect(),
            parent_index: None,
            default_scale: None,
            allow_free_heading: false,
            has_physics_bsp: false,
            holding_locations: BTreeMap::new(),
            connection_points: BTreeMap::new(),
            placement_frames: [(
                0,
                Placement {
                    frames,
                    hooks: Vec::new(),
                },
            )]
            .into(),
            cylspheres: Vec::new(),
            spheres: Vec::new(),
            height: 0.0,
            radius: 0.0,
            step_up_height: 0.0,
            step_down_height: 0.0,
            sorting_sphere: nothing,
            selection_sphere: nothing,
            lights: BTreeMap::new(),
            default_anim_id: none,
            default_script_id: none,
            default_mtable_id: none,
            default_stable_id: none,
            default_phstable_id: none,
            written_order: SetupOrder::default(),
        }
    }

    /// A model whose farthest vertex is `reach` meters from its origin.
    fn model(id: u32, reach: f32) -> GfxObj {
        let vertex = |x: f32| SwVertex {
            id: 0,
            position: Vec3::new(x, 0.0, 0.0),
            normal: Vec3::default(),
            uvs: Vec::new(),
        };
        GfxObj {
            id: DataId(id),
            flags: 0,
            surfaces: Vec::new(),
            vertex_array: VertexArray {
                vertex_type: 1,
                vertices: vec![vertex(0.1), vertex(-reach)],
            },
            physics_polygons: Vec::new(),
            physics_bsp: None,
            sort_center: Vec3::default(),
            polygons: Vec::new(),
            drawing_bsp: None,
            did_degrade: None,
        }
    }

    /// Divergence: V-phasing
    ///
    /// Whatever scale and parts another world names, a phantom stands no larger than a player: its
    /// scale is brought within half and twice its size, and one any part of which would still reach
    /// past five and a half meters wears the plain look. An item is held the same: at most five
    /// times its size, and one that reaches farther is not shown.
    /// Spec: world behavior: what a phantom looks like: no larger than a player.
    #[test]
    fn a_phantom_stands_no_larger_than_a_player() {
        let body = &[(0x0100_0001, 1.0), (0x0100_0002, 1.5)];
        let dats = FakeDats::new()
            .with_portal(0x0200_0004, setup(0x0200_0004, body))
            .with_portal(0x0100_0001, model(0x0100_0001, 0.25))
            .with_portal(0x0100_0002, model(0x0100_0002, 0.5))
            .with_portal(0x0100_0E5C, model(0x0100_0E5C, 1.2))
            .with_portal(0x0100_0FFF, model(0x0100_0FFF, 30.0))
            .with_portal(0x0900_0001, table(Vec::new(), Vec::new()))
            .build()
            .expect("fake files");
        let mut files = Files::default();
        let mut show = |scale: Option<f64>, part: u32| {
            let l = Look {
                parts: vec![PartChange { part: 1, id: part }],
                scale,
                ..look()
            };
            files.look(&dats, &l).look
        };
        let own = show(None, 0x0100_0002);
        assert_eq!((own.setup, own.scale), (0x0200_0004, None));
        assert_eq!(show(Some(0.02), 0x0100_0002).scale, Some(0.5));
        assert_eq!(show(Some(80.0), 0x0100_0002).scale, Some(2.0));
        assert_eq!(
            show(Some(2.0), 0x0100_0E5C).setup,
            0x0200_0004,
            "5.4 m, its largest armor at twice its size"
        );
        let giant = show(None, 0x0100_0FFF);
        assert_eq!((giant.setup, giant.scale), (PLAIN_SETUP, None), "31.5 m");
        assert!(giant.parts.is_empty());

        let item = |part: u32, scale: Option<f64>| HeldItem {
            location: 1,
            placement: 1,
            setup: 0x0200_0004,
            palette: None,
            subpalettes: Vec::new(),
            textures: Vec::new(),
            parts: vec![PartChange { part: 1, id: part }],
            scale,
            translucency: None,
            name: "Staff".into(),
        };
        let held = files.held(
            &dats,
            &[
                item(0x0100_0002, None),
                item(0x0100_0002, Some(70.0)),
                item(0x0100_0FFF, None),
            ],
        );
        assert_eq!(held.len(), 1, "the one five times its size reaches 10 m");
        assert_eq!(held[0].scale, None);
    }

    fn data(key: u32) -> MotionData {
        MotionData {
            key,
            bitfield: 0,
            flags: 0,
            anims: Vec::new(),
            velocity: None,
            omega: None,
        }
    }

    fn table(cycles: Vec<MotionData>, modifiers: Vec<MotionData>) -> MotionTable {
        MotionTable {
            id: DataId(0x0900_0001),
            default_style: NON_COMBAT,
            style_defaults: BTreeMap::new(),
            cycles,
            modifiers,
            links: BTreeMap::new(),
        }
    }

    /// Divergence: V-phasing
    ///
    /// A motion table names a command as a style, a cycle, a modifier or a link's motion, by its
    /// low word; one it names nowhere is not its.
    #[test]
    fn a_motion_table_names_its_styles_cycles_modifiers_and_links() {
        let non_combat = MotionStance::NonCombat.0;
        let table = Table::of(&MotionTable {
            style_defaults: [(non_combat, MotionCommand::Ready.0)].into(),
            links: [(
                (non_combat << 16) | (MotionCommand::Ready.0 & 0xFFFF),
                vec![data(MotionCommand::Wave.0)],
            )]
            .into(),
            ..table(
                vec![data(
                    (non_combat << 16) | (MotionCommand::RunForward.0 & 0x00FF_FFFF),
                )],
                vec![data(MotionCommand::Jump.0)],
            )
        });
        for c in [
            non_combat,
            MotionCommand::RunForward.0,
            MotionCommand::Jump.0,
            MotionCommand::Wave.0,
        ] {
            assert!(table.has(c), "{c:08X}");
        }
        assert!(!table.has(MotionCommand::Cheer.0));
        assert!(!table.has(MotionStance::SwordCombat.0));
    }

    /// Divergence: V-phasing
    ///
    /// A phantom plays what its motion table has: a stance the table lacks is the peaceful one, a
    /// motion it lacks (forward, aside or turning) is left out with its speed, and so is a one-shot
    /// motion.
    #[test]
    fn a_phantom_plays_only_what_its_motion_table_has() {
        use dereth_network_protocol::phase::Action;
        let run = MotionCommand::RunForward.0;
        let shown = Shown {
            look: look(),
            table: Some(Arc::new(Table::of(&table(
                vec![data((NON_COMBAT << 16) | (run & 0x00FF_FFFF))],
                vec![data(MotionCommand::Wave.0)],
            )))),
        };
        let action = |command: MotionCommand| Action {
            command: command.0,
            speed: None,
        };
        let state = State {
            who: look().who,
            cell: 0xA9B4_0019,
            x: 84.0,
            y: 12.0,
            z: 94.0,
            heading: 0.0,
            motion: Motion {
                stance: MotionStance::SwordCombat.0,
                forward: Some(run),
                forward_speed: Some(2.5),
                side: Some(MotionCommand::SideStepRight.0),
                side_speed: Some(1.5),
                ..Motion::standing()
            },
            grounded: true,
            actions: vec![action(MotionCommand::Cheer), action(MotionCommand::Wave)],
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            age: 0.0,
        };
        let playing = shown.playing(&state);
        assert_eq!(playing.motion.stance, NON_COMBAT);
        assert_eq!(playing.motion.forward, Some(run));
        assert_eq!(playing.motion.forward_speed, Some(2.5));
        assert_eq!(
            (playing.motion.side, playing.motion.side_speed),
            (None, None)
        );
        assert_eq!(playing.actions, vec![action(MotionCommand::Wave)]);
        let other = State {
            motion: Motion {
                forward: Some(MotionCommand::WalkForward.0),
                forward_speed: Some(1.5),
                turn: Some(MotionCommand::TurnLeft.0),
                turn_speed: Some(1.5),
                ..Motion::standing()
            },
            ..state.clone()
        };
        assert_eq!(shown.playing(&other).motion, Motion::standing());
        let sword = Table::of(&table(
            [
                MotionCommand::RunForward,
                MotionCommand::SideStepRight,
                MotionCommand::TurnLeft,
            ]
            .map(|c| data((MotionStance::SwordCombat.0 << 16) | (c.0 & 0x00FF_FFFF)))
            .into(),
            vec![
                data(MotionStance::SwordCombat.0),
                data(MotionCommand::Wave.0),
                data(MotionCommand::Cheer.0),
            ],
        ));
        let turning = State {
            motion: Motion {
                turn: Some(MotionCommand::TurnLeft.0),
                turn_speed: Some(1.5),
                ..state.motion.clone()
            },
            ..state.clone()
        };
        let all = Shown {
            table: Some(Arc::new(sword)),
            ..shown.clone()
        };
        assert_eq!(all.playing(&turning), turning, "a table that has them all");
        let unread = Shown {
            table: None,
            ..shown
        };
        assert_eq!(unread.playing(&state), state, "no table decides nothing");
    }

    /// Divergence: V-phasing
    ///
    /// A turn turns a body as its motion table says: the turn the table adds to a motion the body
    /// already has, in its stance or any, else the stance's turning in place; a table that names
    /// no turn says nothing.
    #[test]
    fn a_turn_turns_a_body_as_its_motion_table_says() {
        let turn = |key: u32, z: f32| MotionData {
            flags: 2,
            omega: Some(Vec3::new(0.0, 0.0, z)),
            ..data(key)
        };
        let styled = (NON_COMBAT << 16) | 0x0D;
        let both = Table::of(&table(
            vec![turn(styled, -1.0)],
            vec![turn(styled, -1.5), turn(0x0D, -3.0)],
        ));
        assert_eq!(both.turn_rate(NON_COMBAT), Some(1.5), "its stance's");
        assert_eq!(both.turn_rate(0x8000_003C), Some(3.0), "any stance's");
        let cycle = Table::of(&table(vec![turn(styled, -1.25)], Vec::new()));
        assert_eq!(cycle.turn_rate(NON_COMBAT), Some(1.25), "turning in place");
        let none = Table::of(&table(Vec::new(), Vec::new()));
        assert_eq!(none.turn_rate(NON_COMBAT), None);
    }
}
