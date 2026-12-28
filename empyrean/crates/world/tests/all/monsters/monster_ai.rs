//! ACE: Source/ACE.Server/WorldObjects/Monster_Awareness.cs::CheckTargets
//! Monster awareness, navigation, melee/missile/magic combat and tick follow ACE.
//! Fixture: ACE vectors and explicit expected values, synthetic dats, isolated world state.

#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use dereth_assets::geometry::AnimFrame;
use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::tables::{CombatManeuver, SpellBase};
use dereth_assets::{AnimHook, Animation, CombatManeuverTable, HookData, MotionTable, SpellTable};
use dereth_primitives::{DataId, Vec3};
use empyrean_common::clock::{ClockSnapshot, VirtualClock};
use empyrean_common::dotnet::datetime::TimeSpan;
use empyrean_common::dotnet::{DotNetDict, Vector3};
use empyrean_common::era::{EraExt, EraId};
use empyrean_common::not_ported::take_local;
use empyrean_common::random::DotNetRandom;
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_common::vectors;
use empyrean_dat::dat_manager::file_id;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    AttackHeight, AttackType, CharacterOption, CombatMode, CombatStyle, EquipMask,
    MotionCommand as Mc, MotionStance, PhysicsState, PositionType, PropertyAttribute,
    PropertyAttribute2nd, PropertyBool, PropertyDataId, PropertyFloat, PropertyInt, PropertyString,
    Skill, SkillAdvancementClass, TargetingTactic, WeenieError, WeenieType,
};
use empyrean_entity::models::properties_attribute::PropertiesAttribute;
use empyrean_entity::models::properties_attribute_2nd::PropertiesAttribute2nd;
use empyrean_entity::models::properties_skill::PropertiesSkill;
use empyrean_entity::{LandblockId, ObjectGuid, Position};
use empyrean_testkit::land;
use empyrean_world::dispatch::Class;
use empyrean_world::entity::actions::delay_manager;
use empyrean_world::entity::damage_event::DamageEvent;
use empyrean_world::entity::damage_history::DamageHistory;
use empyrean_world::entity::timers::{self, TimersState};
use empyrean_world::managers::guid_manager as gm;
use empyrean_world::managers::landblock_manager as lm;
use empyrean_world::managers::property_manager as pm;
use empyrean_world::network::game_event::game_event_type::GameEventType;
use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
use empyrean_world::network::game_messages::game_message_opcode::GameMessageOpcode;
use empyrean_world::network::motion::movement_data::Motion;
use empyrean_world::physics::phys_ext;
use empyrean_world::physics::trajectory;
use empyrean_world::world_objects::creature_combat::{self, CombatType};
use empyrean_world::world_objects::entity::creature_vital::CreatureVital;
use empyrean_world::world_objects::monster::{self, State};
use empyrean_world::world_objects::monster_awareness::{self as awareness, TargetDistance};
use empyrean_world::world_objects::monster_combat as combat;
use empyrean_world::world_objects::monster_navigation as nav;
use empyrean_world::world_objects::world_object::{ProjectileLinks, WorldObject};
use empyrean_world::world_objects::{
    creature_equipment, creature_missile, monster_melee, monster_missile, monster_tick,
    player_character, player_melee, player_missile, projectile_collision_helper,
};
use empyrean_world::World;

// ------------------------------------------------------------------------------------ fixtures

use empyrean_testkit::EmptyShard;

const LB: u32 = 0xA9B4_0000;
const SEED: i32 = 4747;
pub(crate) const MT: u32 = 0x0900_0300;
const CMT: u32 = 0x3000_0300;
pub(crate) const PLAYER: ObjectGuid = ObjectGuid::new(0x5000_0001);
pub(crate) const MONSTER: ObjectGuid = ObjectGuid::new(0x8000_0100);
const SESSION: empyrean_net::SessionId = empyrean_net::SessionId {
    client_id: 1,
    generation: 1,
};
const BOW: ObjectGuid = ObjectGuid::new(0x8000_0101);
const ARROWS: ObjectGuid = ObjectGuid::new(0x8000_0102);

const NC: u32 = MotionStance::NonCombat.0;
const HC: u32 = MotionStance::HandCombat.0;
const BOWC: u32 = MotionStance::BowCombat.0;

/// Every cycle's animation: 10 frames at 30/s, no root motion.
const CYCLE_ANIM: u32 = 0x0300_0200;
/// A stance change: 15 frames, 0.5 s.
const STANCE_ANIM: u32 = 0x0300_0201;
/// An attack: 30 frames (1 s) with the attack hook on frame 10 (a third of the way in).
const ATTACK_ANIM: u32 = 0x0300_0202;
/// Aim and reload: 15 frames each, 0.5 s.
const AIM_ANIM: u32 = 0x0300_0203;

const RUN_VELOCITY: f32 = 4.0;
/// `GetAnimSpeed()` with Quickness 60 and no weapon: an unarmed monster's weapon speed is 0
/// (V593), so `1 / (1 - 60/300)`.
const ANIM_SPEED: f32 = 1.25;
/// The attack's length at that speed: 1 s / 1.25.
const ANIM_LENGTH: f32 = 1.0 / ANIM_SPEED;
const TURN_OMEGA: f32 = -std::f32::consts::FRAC_PI_2;

fn anim(anim_id: u32) -> AnimData {
    AnimData {
        anim_id: DataId(anim_id),
        low_frame: 0,
        high_frame: -1,
        framerate: 30.0,
    }
}

fn data(key: u32, anims: Vec<AnimData>, velocity: Option<Vec3>, omega: Option<Vec3>) -> MotionData {
    MotionData {
        key,
        bitfield: 0,
        flags: 0,
        anims,
        velocity,
        omega,
    }
}

fn animation(id: u32, n: u32, hook_frame: Option<u32>) -> Animation {
    let part_frames = (0..n)
        .map(|i| AnimFrame {
            frames: Vec::new(),
            hooks: if Some(i) == hook_frame {
                vec![AnimHook {
                    hook_type: 3,
                    direction: 1,
                    data: HookData::Attack(dereth_primitives::records::AttackCone {
                        part_index: 0,
                        left: (0.0, 0.0),
                        right: (0.0, 0.0),
                        radius: 1.0,
                        height: 1.0,
                    }),
                }]
            } else {
                Vec::new()
            },
        })
        .collect();
    Animation {
        id: DataId(id),
        flags: 0,
        num_parts: 0,
        num_frames: n,
        has_hooks: hook_frame.is_some(),
        pos_frames: None,
        part_frames,
    }
}

fn key(style: u32, motion: u32) -> u32 {
    style.wrapping_shl(16) | (motion & 0xFF_FFFF)
}

fn motion_table() -> MotionTable {
    let mut cycles = Vec::new();
    let mut modifiers = Vec::new();
    let mut style_defaults = BTreeMap::new();
    for style in [NC, HC, BOWC] {
        style_defaults.insert(style, Mc::Ready.0);
        cycles.push(data(
            key(style, Mc::Ready.0),
            vec![anim(CYCLE_ANIM)],
            None,
            None,
        ));
        cycles.push(data(
            key(style, Mc::WalkForward.0),
            vec![anim(CYCLE_ANIM)],
            Some(Vec3::new(0.0, 3.12, 0.0)),
            None,
        ));
        cycles.push(data(
            key(style, Mc::RunForward.0),
            vec![anim(CYCLE_ANIM)],
            Some(Vec3::new(0.0, RUN_VELOCITY, 0.0)),
            None,
        ));
        cycles.push(MotionData {
            bitfield: 2,
            ..data(
                key(style, Mc::TurnRight.0),
                vec![anim(CYCLE_ANIM)],
                None,
                Some(Vec3::new(0.0, 0.0, TURN_OMEGA)),
            )
        });
        modifiers.push(data(
            key(style, Mc::TurnRight.0),
            Vec::new(),
            None,
            Some(Vec3::new(0.0, 0.0, TURN_OMEGA)),
        ));
    }
    // The aims and the reload are substates: the client plays one only when it has a cycle (V352).
    for m in [
        Mc::AimLevel,
        Mc::AimHigh15,
        Mc::AimHigh30,
        Mc::AimHigh45,
        Mc::AimLow15,
        Mc::AimLow30,
        Mc::Reload,
    ] {
        cycles.push(data(key(BOWC, m.0), vec![anim(CYCLE_ANIM)], None, None));
    }
    let mut links = BTreeMap::new();
    links.insert(
        key(NC, Mc::Ready.0),
        vec![
            data(HC, vec![anim(STANCE_ANIM)], None, None),
            data(BOWC, vec![anim(STANCE_ANIM)], None, None),
        ],
    );
    links.insert(
        key(HC, Mc::Ready.0),
        vec![
            data(NC, vec![anim(STANCE_ANIM)], None, None),
            data(Mc::AttackHigh1.0, vec![anim(ATTACK_ANIM)], None, None),
            data(Mc::AttackMed1.0, vec![anim(ATTACK_ANIM)], None, None),
            data(Mc::AttackLow1.0, vec![anim(ATTACK_ANIM)], None, None),
        ],
    );
    links.insert(
        key(BOWC, Mc::Ready.0),
        vec![
            data(NC, vec![anim(STANCE_ANIM)], None, None),
            data(Mc::AimLevel.0, vec![anim(AIM_ANIM)], None, None),
            // every elevation step (`Creature.GetAimLevel` picks one from the launch velocity)
            data(Mc::AimHigh15.0, vec![anim(AIM_ANIM)], None, None),
            data(Mc::AimHigh30.0, vec![anim(AIM_ANIM)], None, None),
            data(Mc::AimHigh45.0, vec![anim(AIM_ANIM)], None, None),
            data(Mc::AimLow15.0, vec![anim(AIM_ANIM)], None, None),
            data(Mc::AimLow30.0, vec![anim(AIM_ANIM)], None, None),
            data(Mc::Reload.0, vec![anim(AIM_ANIM)], None, None),
        ],
    );
    MotionTable {
        id: DataId(MT),
        default_style: NC,
        style_defaults,
        cycles,
        modifiers,
        links,
    }
}

/// HandCombat: a high and a medium punch and a low kick; BowCombat: the three heights too (the
/// missile attack rolls one per launch).
fn combat_table() -> CombatManeuverTable {
    let m = |style: u32, height: u32, t: AttackType, motion: Mc| CombatManeuver {
        style,
        attack_height: height,
        attack_type: t.0.cast_unsigned(),
        min_skill_level: 0,
        motion: motion.0,
    };
    CombatManeuverTable {
        id: DataId(CMT),
        maneuvers: vec![
            m(HC, 1, AttackType::Punch, Mc::AttackHigh1),
            m(HC, 2, AttackType::Punch, Mc::AttackMed1),
            m(HC, 3, AttackType::Kick, Mc::AttackLow1),
            m(BOWC, 1, AttackType::Punch, Mc::AttackHigh1),
            m(BOWC, 2, AttackType::Punch, Mc::AttackMed1),
            m(BOWC, 3, AttackType::Kick, Mc::AttackLow1),
        ],
    }
}

const VECTOR_SPELLS: [u32; 4] = [64001, 64002, 64003, 64004];
/// A War Magic spell of range 10 + 0.05 x skill (V336's casters).
pub(crate) const CLOSE_SPELL: u32 = 64010;
/// A War Magic spell of range 90, beyond ACE's cap of 75 (V336).
const FAR_SPELL: u32 = 64011;
/// A War Magic spell of range 40 that costs 50 mana.
const COSTLY_SPELL: u32 = 64012;

fn spell_base(id: u32) -> SpellBase {
    SpellBase {
        name: String::new(),
        description: String::new(),
        school: 1,
        icon: 0,
        category: 0,
        bitfield: 0,
        base_mana: 0,
        base_range_constant: 0.0,
        base_range_mod: 0.0,
        power: 0,
        spell_economy_mod: 0.0,
        formula_version: 0,
        component_loss: 0.0,
        meta_spell_type: 0,
        meta_spell_id: id,
        duration: None,
        portal_lifetime: None,
        raw_comps: [0; 8],
        comp_key: 0,
        comps: Vec::new(),
        caster_effect: 0,
        target_effect: 0,
        fizzle_effect: 0,
        recovery_interval: 0.0,
        recovery_amount: 0.0,
        display_order: 0,
        non_component_target_type: 0,
        mana_mod: 0,
    }
}

/// The arrows' weenie and dat setup (`Creature.LaunchProjectile` creates a projectile of the ammo's
/// weenie; `GetProjectileRadius` reads its setup's first sphere).
const ARROW_WCID: u32 = 300;
const ARROW_SETUP: u32 = 0x0200_1300;

fn arrow_setup() -> dereth_assets::Setup {
    let sphere = |r: f32| dereth_assets::Sphere {
        center: Vec3::new(0.0, 0.0, r),
        radius: r,
    };
    dereth_assets::Setup {
        id: DataId(ARROW_SETUP),
        flags: 0,
        parts: Vec::new(),
        parent_index: None,
        default_scale: None,
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::new(),
        cylspheres: Vec::new(),
        spheres: vec![sphere(0.05)],
        height: 0.1,
        radius: 0.05,
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere(0.05),
        selection_sphere: sphere(0.05),
        lights: BTreeMap::new(),
        default_anim_id: DataId(0),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: Default::default(),
    }
}

fn dats() -> Arc<empyrean_dat::DatManager> {
    let spells = SpellTable {
        id: DataId(file_id::SPELL_TABLE),
        spell_buckets: 64,
        spells: VECTOR_SPELLS
            .iter()
            .map(|&id| (id, spell_base(id)))
            .chain([
                (
                    CLOSE_SPELL,
                    SpellBase {
                        name: "Close Bolt".to_owned(),
                        description: "Sends a bolt a short way.".to_owned(),
                        base_range_constant: 10.0,
                        base_range_mod: 0.05,
                        school: 1,
                        ..spell_base(CLOSE_SPELL)
                    },
                ),
                (
                    FAR_SPELL,
                    SpellBase {
                        base_range_constant: 90.0,
                        school: 1,
                        ..spell_base(FAR_SPELL)
                    },
                ),
                (
                    COSTLY_SPELL,
                    SpellBase {
                        base_range_constant: 40.0,
                        base_mana: 50,
                        school: 1,
                        ..spell_base(COSTLY_SPELL)
                    },
                ),
            ])
            .collect(),
        spellset_bucket_index: 1,
        spellsets: BTreeMap::new(),
        spellset_order: Vec::new(),
    };
    empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_spell_table(spells)
        .with_portal(MT, motion_table())
        .with_portal(CMT, combat_table())
        .with_portal(CYCLE_ANIM, animation(CYCLE_ANIM, 10, None))
        .with_portal(STANCE_ANIM, animation(STANCE_ANIM, 15, None))
        .with_portal(ATTACK_ANIM, animation(ATTACK_ANIM, 30, Some(10)))
        .with_portal(AIM_ANIM, animation(AIM_ANIM, 15, None))
        .with_portal(ARROW_SETUP, arrow_setup())
        .build()
        .expect("fake dats")
}

pub(crate) struct H {
    pub(crate) w: World,
    clock: VirtualClock,
}

impl H {
    pub(crate) fn new() -> Self {
        let clock = VirtualClock::default();
        let timers = TimersState::new(&clock);
        let now = ClockSnapshot::take(&clock, timers.portal_year_ticks);
        let mut w = World::new(now, dats());
        w.timers = timers;
        gm::initialize(&mut w, &mut EmptyShard);
        land::use_flat_land_with_test_setup(&mut w, &[0xA9B4], 10);
        pm::initialize(&mut w, true);
        ThreadSafeRandom::seed(u64::from(SEED.unsigned_abs()));
        H { w, clock }
    }

    /// One world pass: the delay manager, then `LandblockManager.Tick`.
    pub(crate) fn tick(&mut self) {
        self.w.now = ClockSnapshot::take(&self.clock, self.w.timers.portal_year_ticks);
        delay_manager::run_actions(&mut self.w);
        let pyt = self.w.timers.portal_year_ticks;
        lm::tick(&mut self.w, pyt);
    }

    pub(crate) fn advance(&mut self, secs: f64) {
        let d = Duration::from_secs_f64(secs);
        self.clock.advance(d);
        timers::advance_portal_year_ticks(
            &mut self.w,
            TimeSpan::from_ticks(i64::try_from(d.as_nanos() / 100).unwrap()),
        );
        self.w.now = ClockSnapshot::take(&self.clock, self.w.timers.portal_year_ticks);
    }

    /// Ticks every 50 ms for `secs` seconds, stopping early when `until` holds.
    pub(crate) fn run_until(&mut self, secs: f64, mut until: impl FnMut(&Self) -> bool) -> bool {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred steps
        let steps = (secs / 0.05).round() as u32;
        for _ in 0..steps {
            self.advance(0.05);
            self.tick();
            if until(self) {
                return true;
            }
        }
        false
    }

    pub(crate) fn run(&mut self, secs: f64) {
        self.run_until(secs, |_| false);
    }

    pub(crate) fn o(&self, g: ObjectGuid) -> &WorldObject {
        self.w.objects.get(g).expect("object in store")
    }

    pub(crate) fn running_time(&self) -> f64 {
        timers::running_time(&self.w)
    }

    /// A creature built as the constructor would (vitals, attributes, Run, the damage history,
    /// the NonCombat motion state, `SetMonsterState`), at `x, y` in the landblock's first cell,
    /// home there too. Not placed.
    pub(crate) fn creature(&mut self, class: Class, guid: ObjectGuid, name: &str, x: f32, y: f32) {
        let mut o = WorldObject::allocate(class);
        o.guid = guid;
        o.biota.id = guid.full();
        o.biota.weenie_type = WeenieType::Creature;
        o.biota.properties_enchantment_registry = Some(Vec::new());
        let mut vitals = DotNetDict::new();
        for v in [
            PropertyAttribute2nd::MaxHealth,
            PropertyAttribute2nd::MaxStamina,
            PropertyAttribute2nd::MaxMana,
        ] {
            vitals.insert(
                v,
                PropertiesAttribute2nd {
                    init_level: 100,
                    level_from_cp: 0,
                    cp_spent: 0,
                    current_level: 100,
                },
            );
        }
        o.biota.properties_attribute_2nd = Some(vitals);
        for v in [
            PropertyAttribute2nd::MaxHealth,
            PropertyAttribute2nd::MaxStamina,
            PropertyAttribute2nd::MaxMana,
        ] {
            let cv = CreatureVital::new(&mut o, v);
            o.vitals_mut().insert(v, cv);
        }
        let mut attributes = DotNetDict::new();
        for a in [
            PropertyAttribute::Strength,
            PropertyAttribute::Endurance,
            PropertyAttribute::Coordination,
            PropertyAttribute::Quickness,
            PropertyAttribute::Focus,
            PropertyAttribute::Self_,
        ] {
            attributes.insert(
                a,
                PropertiesAttribute {
                    init_level: 60,
                    level_from_cp: 0,
                    cp_spent: 0,
                },
            );
        }
        o.biota.properties_attribute = Some(attributes);
        for a in [
            PropertyAttribute::Strength,
            PropertyAttribute::Endurance,
            PropertyAttribute::Coordination,
            PropertyAttribute::Quickness,
            PropertyAttribute::Focus,
            PropertyAttribute::Self_,
        ] {
            let ca =
                empyrean_world::world_objects::entity::creature_attribute::CreatureAttribute::new(
                    &mut o, a,
                );
            o.attributes_mut().insert(a, ca);
        }
        let mut skills = DotNetDict::new();
        skills.insert(
            Skill::Run,
            PropertiesSkill {
                init_level: 100,
                sac: SkillAdvancementClass::Trained,
                ..PropertiesSkill::default()
            },
        );
        o.biota.properties_skill = Some(skills);
        o.set_property(PropertyString::Name, name.to_owned());
        o.set_property(PropertyDataId::Setup, land::TEST_SETUP);
        o.set_property(PropertyDataId::MotionTable, MT);
        o.set_property(PropertyBool::Attackable, true);
        o.creature.as_mut().unwrap().creature_death.damage_history =
            DamageHistory::new(guid, self.w.now.utc);
        let pos = Position::from_components(LB | 0x0001, x, y, 20.0, 0.0, 0.0, 0.0, 1.0, false);
        o.set_location(Some(pos));
        o.set_position(PositionType::Home, Some(pos));
        o.wo.world_object_properties.current_motion_state =
            Some(Motion::new(MotionStance::NonCombat, Mc::Ready, 1.0));
        // no heartbeats (an object never initialised would heartbeat on every pass)
        o.set_heartbeat_interval(Some(0.0));
        empyrean_world::world_objects::world_object_tick::world_object_initialize_heartbeats(
            &mut o,
            self.w.now.unix_time,
        );
        monster::set_monster_state(&mut o);
        self.w.objects.insert(o).expect("fresh guid");
    }

    /// The player, past login (out of the pink bubble), placed at `x, y`.
    pub(crate) fn player(&mut self, x: f32, y: f32) {
        self.creature(Class::Player, PLAYER, "Tester", x, y);
        // as `DoPlayerEnterWorld`: the session's player is set before the player joins its
        // landblock (tracking what it sees sends CreateObject through that session), and every
        // player has a Character
        self.w
            .objects
            .get_mut(PLAYER)
            .unwrap()
            .player
            .as_mut()
            .expect("a player")
            .player
            .character = Some(empyrean_store::models::shard::Character::default());
        self.w.sessions.insert(
            SESSION,
            empyrean_world::sessions::SessionData {
                state: empyrean_net::SessionState::WorldConnected,
                player: Some(PLAYER),
                ..empyrean_world::sessions::SessionData::default()
            },
        );
        self.place(PLAYER);
        phys_ext::set_physics_state(&mut self.w, PLAYER, PhysicsState::Hidden, Some(false));
    }

    /// A melee monster with the combat table, placed at `x, y`.
    pub(crate) fn monster(&mut self, x: f32, y: f32) {
        self.creature(Class::Creature, MONSTER, "Drudge", x, y);
        let o = self.w.objects.get_mut(MONSTER).unwrap();
        o.set_property(PropertyDataId::CombatTable, CMT);
        o.set_property(PropertyFloat::PowerupTime, 1.0);
        // the attacking body part (`DamageEvent.GetBaseDamage` picks it)
        let mut parts = DotNetDict::new();
        parts.insert(
            empyrean_entity::enums::CombatBodyPart::Head,
            empyrean_entity::models::PropertiesBodyPart {
                d_type: empyrean_entity::enums::DamageType::Bludgeon,
                d_val: 10,
                d_var: 0.5,
                ..Default::default()
            },
        );
        o.biota.properties_body_part = Some(Arc::new(parts));
        self.place(MONSTER);
    }

    pub(crate) fn place(&mut self, g: ObjectGuid) {
        assert!(
            lm::add_object(&mut self.w, g, false),
            "placed on the landblock"
        );
    }

    pub(crate) fn pos(&self, g: ObjectGuid) -> Position {
        self.o(g).location().expect("a location")
    }

    pub(crate) fn distance(&self) -> f32 {
        nav::get_distance_to_target(&self.w, MONSTER)
    }

    /// Moves the player's body (and its location) to `x, y`.
    pub(crate) fn move_player(&mut self, x: f32, y: f32) {
        let pos = Position::from_components(LB | 0x0001, x, y, 20.0, 0.0, 0.0, 0.0, 1.0, false);
        let h = phys_ext::physics_obj(&self.w, PLAYER).unwrap();
        assert!(phys_ext::set_position(
            &mut self.w,
            h,
            &phys_ext::to_physics_position(&pos)
        ));
        self.w
            .objects
            .get_mut(PLAYER)
            .unwrap()
            .set_location(Some(pos));
    }
}

pub(crate) fn lb_id() -> LandblockId {
    LandblockId::new(LB | 0xFFFF)
}

/// The counter property an emote table from [`count_emotes`] increments on the emote's target.
const EMOTE_COUNTER: empyrean_entity::enums::PropertyInt =
    empyrean_entity::enums::PropertyInt(0x7F00);

fn count_emotes(h: &mut H, g: ObjectGuid, category: empyrean_entity::enums::EmoteCategory) {
    use empyrean_entity::models::properties_emote::PropertiesEmote;
    use empyrean_entity::models::properties_emote_action::PropertiesEmoteAction;
    let action = PropertiesEmoteAction {
        r#type: empyrean_entity::enums::EmoteType::IncrementIntStat
            .0
            .cast_unsigned(),
        stat: Some(i32::from(EMOTE_COUNTER.0)),
        ..PropertiesEmoteAction::default()
    };
    let set = PropertiesEmote {
        category,
        probability: 1.0,
        properties_emote_action: vec![action],
        ..PropertiesEmote::default()
    };
    h.w.objects.get_mut(g).unwrap().biota.properties_emote = Some(Arc::new(vec![set]));
}

fn emote_count(h: &H, g: ObjectGuid) -> Option<i32> {
    h.w.objects.get(g).unwrap().get_property(EMOTE_COUNTER)
}

fn stance(h: &H) -> MotionStance {
    h.o(MONSTER)
        .wo
        .world_object_properties
        .current_motion_state
        .as_ref()
        .unwrap()
        .stance
}

// ------------------------------------------------------------------------------------ scenarios

/// A monster spawning next to a player is alerted by `CheckTargets` (0.75 s later), wakes up,
/// takes its attack stance, runs to melee range with a sticky MoveTo, and attacks at ACE's
/// cadence; each strike at the attack frame runs `DamageEvent.CalculateDamage`: the player takes
/// the damage, or evades.
#[test]
fn a_monster_notices_a_player_closes_to_melee_range_and_attacks_at_aces_cadence() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    let _ = take_local();

    // CheckTargets: nothing happens for 0.75 s, then the closest visible target alerts it
    awareness::check_targets(&mut h.w, MONSTER);
    h.run(0.7);
    assert!(!awareness::is_awake(&h.w, MONSTER));
    assert!(
        h.run_until(0.2, |h| awareness::is_awake(&h.w, MONSTER)),
        "alerted after 0.75 s"
    );
    assert_eq!(monster::monster_state(&h.w, MONSTER), State::Awake);
    assert_eq!(combat::attack_target(&h.w, MONSTER), Some(PLAYER));
    // (OnWakeUp is observed in `wake_up_alerts_friendly_monsters_of_its_type`: an emote table here
    // would add GetEmoteSet's RNG draws to the sequence pinned below.)

    // the first think takes the attack stance (HandCombat, unarmed)
    assert!(
        h.run_until(1.0, |h| stance(h) == MotionStance::HandCombat),
        "attack stance"
    );
    assert_eq!(
        creature_combat::combat_mode(&h.w, MONSTER),
        CombatMode::Melee
    );

    // it chooses melee (no spells, no missile weapon): MaxRange is MaxMeleeRange, 0.75 m
    assert!(
        h.run_until(1.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Melee)),
        "melee chosen"
    );
    assert_eq!(combat::fields(&h.w, MONSTER).max_range, 0.75);

    // it closes to melee range (0.75 m between the cylinders) and faces the player
    let start = h.distance();
    assert!(start > 8.0, "{start}");
    assert!(
        h.run_until(10.0, |h| h.distance() <= nav::MAX_MELEE_RANGE),
        "closed in: {}",
        h.distance()
    );
    assert!(
        h.pos(MONSTER).position_y > 105.0,
        "the monster moved, the player did not"
    );
    assert_eq!(h.pos(PLAYER).position_y, 110.0);

    // it attacks: a swing motion, then the strike at a third of the swing
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
            > 0.0),
        "attacked"
    );
    let attack_time = combat::fields(&h.w, MONSTER).prev_attack_time;
    let motion = h
        .o(MONSTER)
        .wo
        .world_object_properties
        .current_motion_state
        .clone()
        .unwrap();
    assert_eq!(motion.target_guid, PLAYER);
    assert_eq!(
        motion.motion_state.forward_speed, ANIM_SPEED,
        "GetAnimSpeed: Quickness 60, unarmed"
    );
    let next_move = nav::fields(&h.w, MONSTER).next_move_time;
    assert_eq!(
        next_move,
        attack_time + f64::from(ANIM_LENGTH) + 0.5,
        "NextMoveTime = start + animLength + 0.5"
    );
    let next_attack = combat::fields(&h.w, MONSTER).next_attack_time;

    // RNG in ACE's order since the seed: FindNextTarget's tactic roll, StartTurn's cancel time,
    // GetCombatManeuver's attack height, MeleeAttack's delay (Next(0, PowerupTime 1.0)); and
    // retail's chase reach (V541), drawn as the chase starts, before the cancel time
    let mut reference = DotNetRandom::new(SEED);
    let tactics = [
        TargetingTactic::None,
        TargetingTactic::Random,
        TargetingTactic::TopDamager,
    ];
    let tactic = tactics[usize::try_from(reference.next_range(1, 3)).unwrap()];
    let reach = 1.0 + reference.next_double();
    assert!(
        (f64::from(nav::fields(&h.w, MONSTER).chase_distance.unwrap()) - reach).abs() < 1e-6,
        "the chase reach, drawn in its place"
    );
    assert_eq!(
        awareness::fields(&h.w, MONSTER).current_targeting_tactic,
        tactic
    );
    let cancel = reference.next_range(2, 5);
    let f = nav::fields(&h.w, MONSTER);
    assert_eq!(
        f.next_cancel_time,
        f.last_move_time + f64::from(cancel),
        "NextCancelTime = LastMoveTime + Next(2, 4)"
    );
    let height = reference.next_range(1, 4);
    assert_eq!(
        combat::fields(&h.w, MONSTER).attack_height.map(|h| h.0),
        Some(height)
    );
    let expected_motion =
        [Mc::AttackHigh1, Mc::AttackMed1, Mc::AttackLow1][usize::try_from(height - 1).unwrap()];
    assert_eq!(
        motion.motion_state.forward_command, expected_motion,
        "the maneuver for the rolled height"
    );
    let delay = reference.next_double();
    assert_eq!(
        next_attack,
        attack_time + f64::from(ANIM_LENGTH) + delay,
        "NextAttackTime = start + animLength + meleeDelay"
    );

    let _ = take_local();
    let health_before = h.o(PLAYER).health().current(h.o(PLAYER));
    empyrean_world::network::game_messages::game_message::start_capture();
    assert!(h.run_until(0.5, |h| h.running_time()
        >= attack_time + f64::from(ANIM_LENGTH / 3.0) + 0.05));
    let health_after = h.o(PLAYER).health().current(h.o(PLAYER));
    let evaded = empyrean_world::network::game_messages::game_message::take_sent()
        .iter()
        .filter(|(_, _, b)| {
            b.len() >= 16
                && b[..4] == 0xF7B0u32.to_le_bytes()
                && b[12..16] == 0x01B4u32.to_le_bytes()
        })
        .count();
    assert!(
        health_after < health_before || evaded == 1,
        "the strike at the attack frame: a hit or an evade"
    );

    // the next attack waits for NextAttackTime
    assert!(
        h.run_until(3.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
            > attack_time),
        "attacks again"
    );
    let second = combat::fields(&h.w, MONSTER).prev_attack_time;
    assert!(second >= next_attack, "{second} >= {next_attack}");
    assert!(
        second < next_attack + 0.25,
        "within a monster tick of NextAttackTime"
    );
}

/// V253: each strike of a multi-strike swing hits with its own frame's
/// body part (a claw, then a bite); ACE used the first strike's for every strike.
#[test]
fn each_strike_of_a_swing_uses_its_own_body_part() {
    let hook = |part_index| AnimHook {
        hook_type: 3,
        direction: 1,
        data: HookData::Attack(dereth_primitives::records::AttackCone {
            part_index,
            left: (0.0, 0.0),
            right: (0.0, 0.0),
            radius: 1.0,
            height: 1.0,
        }),
    };
    let frames: Vec<monster_melee::AttackFrame> = vec![
        (0.2, Some(hook(3))),
        (0.5, Some(hook(3))),
        (0.8, Some(hook(0))),
    ];
    let parts: Vec<Option<u32>> = monster_melee::strike_hooks(&frames)
        .iter()
        .map(|c| c.map(|c| c.part_index))
        .collect();
    assert_eq!(parts, [Some(3), Some(3), Some(0)]);
}

/// Wakes the monster through `CheckTargets` (0.75 s after the call) and lets it think once.
pub(crate) fn wake(h: &mut H) {
    awareness::check_targets(&mut h.w, MONSTER);
    assert!(
        h.run_until(1.0, |h| awareness::is_awake(&h.w, MONSTER)),
        "alerted"
    );
}

/// The player runs out of chase range (96 m): the MoveTo is cancelled, `FindNextTarget` finds no
/// target within chase range and the monster runs home (`MoveToHome`, `State.Return`), where
/// `UpdatePosition` puts it to sleep.
#[test]
fn it_gives_up_and_returns_home_when_the_player_leaves_its_range() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 115.0);
    h.monster(100.0, 100.0);
    let home = h.pos(MONSTER);
    count_emotes(
        &mut h,
        MONSTER,
        empyrean_entity::enums::EmoteCategory::Homesick,
    );
    wake(&mut h);
    let _ = take_local();

    // chasing: it has left home
    assert!(
        h.run_until(5.0, |h| h.pos(MONSTER).position_y > 104.0),
        "chasing"
    );
    assert!(nav::fields(&h.w, MONSTER).is_moving);

    h.move_player(185.0, 190.0);
    assert!(h.distance() >= nav::MAX_CHASE_RANGE);
    assert!(
        h.run_until(1.0, |h| monster::monster_state(&h.w, MONSTER)
            == State::Return),
        "gave up"
    );
    assert_eq!(
        combat::attack_target(&h.w, MONSTER),
        None,
        "MoveToHome drops the target"
    );
    assert_eq!(
        emote_count(&h, PLAYER),
        Some(1),
        "EmoteManager.OnHomeSick: the Homesick set ran on the old target"
    );
    let body = phys_ext::physics_obj(&h.w, MONSTER).unwrap();
    assert!(
        phys_ext::is_moving_to(&h.w, body),
        "PhysicsObj.MoveToPosition(home)"
    );

    // it runs home and sleeps there
    assert!(
        h.run_until(10.0, |h| monster::monster_state(&h.w, MONSTER)
            == State::Idle),
        "home"
    );
    assert!(!awareness::is_awake(&h.w, MONSTER));
    assert_eq!(
        creature_combat::combat_mode(&h.w, MONSTER),
        CombatMode::NonCombat,
        "Sleep: peace mode"
    );
    let at = h.pos(MONSTER);
    let d = ((at.position_x - home.position_x).powi(2) + (at.position_y - home.position_y).powi(2))
        .sqrt();
    // the way home ends once its 0.5 m body is within 0.6 m of home
    assert!(d <= 0.5 + 0.6 + 0.01, "back home: {d}");
}

/// With its target gone and nobody else around, the monster's next think finds no target, is
/// already home and goes back to sleep; with no player on it the landblock then goes dormant and
/// the monster stops thinking.
#[test]
fn it_goes_to_sleep_when_no_players_are_around() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    wake(&mut h);
    assert!(awareness::is_awake(&h.w, MONSTER));

    // the player leaves (logs out): off the landblock, out of the monster's visible targets
    empyrean_world::entity::landblock::remove_world_object(
        &mut h.w,
        lb_id(),
        PLAYER,
        false,
        false,
        true,
    );
    h.w.objects.remove(PLAYER);
    assert!(
        h.run_until(1.0, |h| !awareness::is_awake(&h.w, MONSTER)),
        "asleep"
    );
    assert_eq!(monster::monster_state(&h.w, MONSTER), State::Idle);
    assert_eq!(combat::attack_target(&h.w, MONSTER), None);
    assert!(
        monster_tick::fields(&h.w, MONSTER).first_update,
        "Sleep resets firstUpdate"
    );

    // asleep, it only reschedules its think; after a minute the landblock is dormant
    let _ = take_local();
    h.run(61.0);
    assert!(h.w.landblock_manager.landblocks.expect(lb_id()).is_dormant);
    let frozen = monster_tick::fields(&h.w, MONSTER).next_monster_tick_time;
    h.run(1.0);
    assert_eq!(
        monster_tick::fields(&h.w, MONSTER).next_monster_tick_time,
        frozen,
        "a dormant landblock suppresses Monster_Tick"
    );
}

impl H {
    /// A bow (max velocity 20: 40.8 m of range) and arrows, wielded by the monster.
    pub(crate) fn arm_with_bow(&mut self) {
        self.arm_with_bow_as(MONSTER);
    }

    /// `shooter` wields the bow and the arrows, reach 40.8 m.
    fn arm_with_bow_as(&mut self, shooter: ObjectGuid) {
        let mut bow = WorldObject::allocate(Class::MissileLauncher);
        bow.guid = BOW;
        bow.biota.id = BOW.full();
        bow.biota.weenie_type = WeenieType::MissileLauncher;
        bow.biota.properties_enchantment_registry = Some(Vec::new());
        bow.set_property(PropertyString::Name, "Bow".to_owned());
        bow.set_property(
            PropertyInt::DefaultCombatStyle,
            empyrean_entity::enums::CombatStyle::Bow.0,
        );
        bow.set_property(PropertyFloat::MaximumVelocity, 20.0);
        self.w.objects.insert(bow).unwrap();
        let mut arrows = WorldObject::allocate(Class::Ammunition);
        arrows.guid = ARROWS;
        arrows.biota.id = ARROWS.full();
        arrows.biota.weenie_type = WeenieType::Ammunition;
        arrows.biota.weenie_class_id = ARROW_WCID;
        arrows.set_property(PropertyString::Name, "Arrow".to_owned());
        self.w.objects.insert(arrows).unwrap();
        self.w.content = Arc::new(empyrean_content::MemContent::new().weenie(arrow_weenie()));
        phys_ext::register_setup(&mut self.w, ARROW_SETUP, {
            let mut g = land::test_setup_geometry();
            g.spheres = vec![dereth_physics::geom::Sphere::new(
                Vec3::new(0.0, 0.0, 0.05),
                0.05,
            )];
            g.radius = 0.05;
            g.height = 0.1;
            g
        });
        assert!(creature_equipment::try_equip_object(
            &mut self.w,
            shooter,
            BOW,
            EquipMask::MissileWeapon
        ));
        assert!(creature_equipment::try_equip_object(
            &mut self.w,
            shooter,
            ARROWS,
            EquipMask::MissileAmmo
        ));
    }
}

/// A missile monster keeps its range turns and shoots.
#[test]
fn a_missile_monster_keeps_its_range_turns_and_shoots() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(115.0, 100.0);
    h.monster(100.0, 100.0);
    h.arm_with_bow();
    assert!(monster_missile::is_ranged(&h.w, MONSTER));
    let start = h.pos(MONSTER);
    wake(&mut h);
    let _ = take_local();

    assert!(
        h.run_until(2.0, |h| stance(h) == MotionStance::BowCombat),
        "bow stance"
    );
    assert_eq!(
        creature_combat::combat_mode(&h.w, MONSTER),
        CombatMode::Missile
    );
    assert!(
        h.run_until(2.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Missile)),
        "missile attack chosen"
    );
    let max_range = combat::fields(&h.w, MONSTER).max_range;
    assert!(
        (max_range - 20.0 * 20.0 * 0.102_040_82).abs() < 1e-3,
        "GetMaxMissileRange: {max_range}"
    );

    // it turns to face the player, and shoots from where it stands
    assert!(h.run_until(10.0, |h| hits_peek(h) > 0), "shot");
    let at = h.pos(MONSTER);
    assert!(
        (at.position_x - start.position_x).abs() < 0.05
            && (at.position_y - start.position_y).abs() < 0.05,
        "kept its range: {at:?}"
    );
    assert!(
        nav::is_facing(&h.w, MONSTER, Some(PLAYER)),
        "facing the player"
    );
    assert!(h.distance() > 10.0);
    // V336 (V336): with the ranged-closing option on (the default), a target already within
    // range is only turned to: no closing distance is drawn
    assert!(nav::ranged_closing_enabled(&h.w));
    assert_eq!(nav::fields(&h.w, MONSTER).closing_distance, None);
    let prev = combat::fields(&h.w, MONSTER).prev_attack_time;
    let next = combat::fields(&h.w, MONSTER).next_attack_time;
    // `EnqueueMotion`'s animation lengths: the aim (0.5 s at speed 1) and the reload (0.5 s at
    // GetAnimSpeed); the aim-to-Ready link is not in the table (0 s)
    let time_offset = 0.5f32 + 0.5f32 / ANIM_SPEED;
    let expected = prev + f64::from(time_offset) + f64::from(monster_missile::MISSILE_DELAY);
    assert!(
        (next - expected).abs() < 1e-5,
        "NextAttackTime = start + launch + reload + link + MissileDelay: {next} vs {expected}"
    );
    assert_eq!(
        nav::fields(&h.w, MONSTER).next_move_time,
        next,
        "NextMoveTime = NextAttackTime"
    );
}

/// The arrows' weenie, which a launched arrow is made from.
fn arrow_weenie() -> empyrean_content::models::world::Weenie {
    empyrean_content::models::world::Weenie::new(ARROW_WCID, "arrow", WeenieType::Ammunition)
        .with_string(PropertyString::Name, "Arrow")
        .with_did(empyrean_entity::enums::PropertyDataId::Setup, ARROW_SETUP)
}

/// A bow monster, awake, in its bow stance with the missile attack chosen, 15 m from the player.
fn bow_monster_ready() -> H {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(115.0, 100.0);
    h.monster(100.0, 100.0);
    h.arm_with_bow();
    wake(&mut h);
    let _ = take_local();
    assert!(
        h.run_until(2.0, |h| stance(h) == MotionStance::BowCombat),
        "bow stance"
    );
    assert!(
        h.run_until(2.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Missile)),
        "missile attack chosen"
    );
    h
}

/// The player leaves the world as a finished log-off does: held, but its body destroyed.
fn player_leaves_the_world(h: &mut H) {
    empyrean_world::entity::landblock::remove_world_object(
        &mut h.w,
        lb_id(),
        PLAYER,
        false,
        false,
        true,
    );
    assert!(
        h.w.objects.get(PLAYER).is_some() && phys_ext::physics_obj(&h.w, PLAYER).is_none(),
        "held, but no body"
    );
}

/// Whether a projectile of the monster is in the landblock now.
fn monster_projectile_flying(h: &H) -> bool {
    let l =
        h.w.landblock_manager
            .landblocks
            .get(lb_id())
            .expect("the landblock");
    l.get_all_world_objects_for_diagnostics()
        .into_iter()
        .any(|g| {
            h.w.objects
                .get(g)
                .and_then(|o| o.projectile)
                .is_some_and(|p| p.source == Some(MONSTER))
        })
}

/// A missile monster does not shoot at a target that left the world.
/// V325.
#[test]
fn a_missile_monster_does_not_shoot_at_a_target_that_left_the_world() {
    let mut h = bow_monster_ready();
    player_leaves_the_world(&mut h);
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
    monster_missile::launch_missile(&mut h.w, MONSTER);
    assert!(!h.run_until(3.0, monster_projectile_flying), "no shot");
}

/// V325 (V325, a fix): the target leaves the world during the aim motion: the release fires
/// nothing (and with the target in the world, it fires). The monster's think is held off after
/// the launch, so only the queued launch can act on the target.
#[test]
fn a_missile_monster_does_not_release_at_a_target_that_left_during_the_windup() {
    for leaves in [false, true] {
        let mut h = bow_monster_ready();
        let prev = combat::fields(&h.w, MONSTER).prev_attack_time;
        // the launch starts the aim motion; the projectile is released at its end
        assert!(
            h.run_until(10.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
                != prev),
            "the windup"
        );
        assert!(!monster_projectile_flying(&h), "not yet released");
        monster_tick::fields_mut(&mut h.w, MONSTER).next_monster_tick_time = f64::MAX;
        if leaves {
            player_leaves_the_world(&mut h);
        }
        let fired = h.run_until(2.0, monster_projectile_flying);
        assert_eq!(fired, !leaves, "a shot only at a target in the world");
    }
}

/// A creature beside the player that the monster can shoot at.
const MITE: ObjectGuid = ObjectGuid::new(0x8000_0103);
const MITE_WCID: u32 = 60_101;

/// The mite's weenie: one body part, which every quadrant can hit.
fn mite_weenie() -> empyrean_content::models::world::Weenie {
    let mut mite =
        empyrean_content::models::world::Weenie::new(MITE_WCID, "mite", WeenieType::Creature);
    mite.weenie_properties_body_part = vec![
        empyrean_content::models::world::weenie_properties_body_part::WeeniePropertiesBodyPart {
            object_id: MITE_WCID,
            key: u16::try_from(empyrean_entity::enums::CombatBodyPart::Head.0).unwrap(),
            hlf: 1.0,
            mlf: 1.0,
            llf: 1.0,
            hrf: 1.0,
            mrf: 1.0,
            lrf: 1.0,
            hlb: 1.0,
            mlb: 1.0,
            llb: 1.0,
            hrb: 1.0,
            mrb: 1.0,
            lrb: 1.0,
            ..Default::default()
        },
    ];
    mite
}

/// The monster looses an arrow at `shot_at`, then turns on `turns_on` while it flies, and the arrow
/// hits `shot_at`: the health the player and the mite each lose.
fn arrow_after_a_turn(shot_at: ObjectGuid, turns_on: ObjectGuid) -> (u32, u32) {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 115.0);
    h.monster(100.0, 100.0);
    h.arm_with_bow();
    h.creature(Class::Creature, MITE, "Mite", 103.0, 110.0);
    let mite = h.w.objects.get_mut(MITE).unwrap();
    mite.biota.weenie_class_id = MITE_WCID;
    let mut parts = DotNetDict::new();
    parts.insert(
        empyrean_entity::enums::CombatBodyPart::Head,
        empyrean_entity::models::PropertiesBodyPart::default(),
    );
    mite.biota.properties_body_part = Some(Arc::new(parts));
    h.place(MITE);
    h.w.content = Arc::new(
        empyrean_content::MemContent::new()
            .weenie(arrow_weenie())
            .weenie(mite_weenie()),
    );
    // a sure shot: the skill far above any defence here
    let skills =
        h.w.objects
            .get_mut(MONSTER)
            .unwrap()
            .biota
            .properties_skill
            .get_or_insert_with(DotNetDict::new);
    skills.insert(
        Skill::MissileWeapons,
        PropertiesSkill {
            init_level: 500,
            sac: SkillAdvancementClass::Trained,
            ..PropertiesSkill::default()
        },
    );
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_property(PropertyInt::WeaponSkill, Skill::MissileWeapons.0);

    combat::set_attack_target(&mut h.w, MONSTER, Some(shot_at));
    let origin = h.pos(MONSTER).pos();
    let arrow = creature_missile::launch_projectile(
        &mut h.w,
        MONSTER,
        Some(BOW),
        ARROWS,
        shot_at,
        origin + Vector3::new(0.0, 1.0, 1.0),
        empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
        Vector3::new(0.0, 10.0, 5.0),
    )
    .expect("an arrow");
    combat::set_attack_target(&mut h.w, MONSTER, Some(turns_on));

    let health = |h: &H, g| {
        let o = h.o(g);
        o.health().current(o)
    };
    let before = (health(&h, PLAYER), health(&h, MITE));
    projectile_collision_helper::on_collide_object(&mut h.w, arrow, shot_at);
    (before.0 - health(&h, PLAYER), before.1 - health(&h, MITE))
}

/// Divergence: V524
/// A monster's arrow damages the creature it hit, even when the monster turned on someone else
/// while it flew: an arrow at a mite, the monster now after the player, hurts the mite alone; an
/// arrow at the player, the monster now after the mite, hurts the player alone.
#[test]
fn a_monsters_arrow_damages_what_it_hit_after_the_monster_turns_on_another() {
    let (player, mite) = arrow_after_a_turn(MITE, PLAYER);
    assert_eq!(player, 0, "the player was not hit");
    assert!(mite > 0, "the mite was hit");

    let (player, mite) = arrow_after_a_turn(PLAYER, MITE);
    assert!(player > 0, "the player was hit");
    assert_eq!(mite, 0, "the mite was not hit");
}

/// Divergence: V561
/// An arrow that appears inside the creature it is aimed at (which has just closed to less than
/// the arrow's spawn distance from the shooter) hits it, instead of flying out of its far side:
/// the arrow's own sweep starts inside the body and never meets it.
#[test]
fn an_arrow_that_appears_inside_its_target_hits_it() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 101.0);
    h.monster(100.0, 100.0);
    h.arm_with_bow();
    h.w.content = Arc::new(empyrean_content::MemContent::new().weenie(arrow_weenie()));
    // a sure shot: the skill far above any defence here
    let skills =
        h.w.objects
            .get_mut(MONSTER)
            .unwrap()
            .biota
            .properties_skill
            .get_or_insert_with(DotNetDict::new);
    skills.insert(
        Skill::MissileWeapons,
        PropertiesSkill {
            init_level: 500,
            sac: SkillAdvancementClass::Trained,
            ..PropertiesSkill::default()
        },
    );
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_property(PropertyInt::WeaponSkill, Skill::MissileWeapons.0);
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));

    let health = |h: &H| {
        let o = h.o(PLAYER);
        o.health().current(o)
    };
    let before = health(&h);
    // inside the player's body, flying on away from the monster
    let inside = h.pos(PLAYER).pos() + Vector3::new(0.0, 0.1, 1.0);
    let arrow = creature_missile::launch_projectile(
        &mut h.w,
        MONSTER,
        Some(BOW),
        ARROWS,
        PLAYER,
        inside,
        empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
        Vector3::new(0.0, 20.0, 0.0),
    )
    .expect("an arrow");
    assert!(
        h.run_until(2.0, |h| h.w.objects.get(arrow).is_none()),
        "the arrow is spent"
    );
    assert!(health(&h) < before, "the player was hit");
}

fn hits_peek(h: &H) -> u64 {
    let l =
        h.w.landblock_manager
            .landblocks
            .get(lb_id())
            .expect("the landblock");
    let flying = l
        .get_all_world_objects_for_diagnostics()
        .into_iter()
        .any(|g| {
            h.w.objects
                .get(g)
                .and_then(|o| o.projectile)
                .is_some_and(|p| p.source == Some(MONSTER))
        });
    LAUNCHES.with(|c| {
        if flying {
            c.set(true);
        }
        u64::from(c.get())
    })
}

thread_local! {
    static LAUNCHES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// ------------------------------------------------------------------------------------ ACE vectors

fn int(v: &serde_json::Value) -> i64 {
    v.as_i64().expect("an integer")
}

/// `SelectTargetingTactic` over every `TargetingTactic` value: the flags in `Enum.GetValues`
/// order, one `Next(1, count - 1)` draw.
#[test]
fn select_targeting_tactic_matches_ace() {
    let mut h = H::new();
    let file = vectors::load_named("monster", "select_targeting_tactic");
    let mut failures = Vec::new();
    for (i, case) in file.cases.iter().enumerate() {
        let guid = ObjectGuid::new(0x8000_1000 + u32::try_from(i).unwrap());
        h.creature(Class::Creature, guid, "m", 10.0, 10.0);
        let tactic = i32::try_from(int(&case.input["tactic"])).unwrap();
        if tactic != 0 {
            h.w.objects
                .get_mut(guid)
                .unwrap()
                .set_property(PropertyInt::TargetingTactic, tactic);
        }
        ThreadSafeRandom::seed(u64::try_from(int(&case.input["seed"])).unwrap());
        awareness::select_targeting_tactic(&mut h.w, guid);
        let current = i64::from(awareness::fields(&h.w, guid).current_targeting_tactic.0);
        let next = ThreadSafeRandom::next_float(0.0, 1.0);
        if current != int(&case.output["current"])
            || next != vectors::f64_of(&case.output["next"]).unwrap()
        {
            failures.push(format!("{}: got {current} {next}", case.input));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ: {:?}",
        failures.len(),
        file.cases.len(),
        &failures[..failures.len().min(5)]
    );
}

/// `SelectWeightedDistance`: the roll in `[0, n - 1)`, the inverted ratios summed in float, the
/// LINQ sum of the distances in double, the first-target fallback (all distances zero).
#[test]
fn select_weighted_distance_matches_ace() {
    let mut h = H::new();
    h.creature(Class::Creature, MONSTER, "m", 10.0, 10.0);
    let file = vectors::load_named("monster", "select_weighted_distance");
    let mut failures = Vec::new();
    for case in &file.cases {
        let targets: Vec<TargetDistance> = case.input["distances"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(k, d)| {
                TargetDistance::new(
                    ObjectGuid::new(0x5000_0001 + u32::try_from(k).unwrap()),
                    vectors::f32_of(d).unwrap(),
                )
            })
            .collect();
        ThreadSafeRandom::seed(u64::try_from(int(&case.input["seed"])).unwrap());
        let chosen = awareness::select_weighted_distance(&h.w, MONSTER, &targets);
        let index =
            i64::try_from(targets.iter().position(|t| t.target == chosen).unwrap()).unwrap();
        let next = ThreadSafeRandom::next_float(0.0, 1.0);
        if index != int(&case.output["index"])
            || next != vectors::f64_of(&case.output["next"]).unwrap()
        {
            failures.push(format!("{}: got {index} {next}", case.input));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ: {:?}",
        failures.len(),
        file.cases.len(),
        &failures[..failures.len().min(5)]
    );
}

/// `GetNextAttackType`: the spellbook rolled in insertion order (one `Next(0.0f, 1.0f)` per spell
/// until one hits, `new Spell(id)` for the hit), else missile with a missile weapon, else melee.
#[test]
fn next_attack_type_matches_ace() {
    let mut h = H::new();
    let file = vectors::load_named("monster", "next_attack_type");
    let mut failures = Vec::new();
    for (i, case) in file.cases.iter().enumerate() {
        let n = u32::try_from(i).unwrap();
        let guid = ObjectGuid::new(0x8000_2000 + 2 * n);
        h.creature(Class::Creature, guid, "m", 10.0, 10.0);
        let spells = case.input["spells"].as_array().unwrap();
        // the harness gives a spellbook to every case with spells, and an empty one to i % 10 == 1
        if !spells.is_empty() || i % 10 == 1 {
            let mut book = DotNetDict::new();
            for s in spells {
                book.insert(
                    i32::try_from(int(&s[0])).unwrap(),
                    vectors::f32_of(&s[1]).unwrap(),
                );
            }
            h.w.objects
                .get_mut(guid)
                .unwrap()
                .biota
                .properties_spell_book = Some(book);
        }
        if case.input["ranged"].as_bool().unwrap() {
            let bow = ObjectGuid::new(0x8000_2001 + 2 * n);
            let mut o = WorldObject::allocate(Class::MissileLauncher);
            o.guid = bow;
            o.biota.id = bow.full();
            h.w.objects.insert(o).unwrap();
            assert!(creature_equipment::try_equip_object(
                &mut h.w,
                guid,
                bow,
                EquipMask::MissileWeapon
            ));
        }
        ThreadSafeRandom::seed(u64::try_from(int(&case.input["seed"])).unwrap());
        let t = combat::get_next_attack_type(&mut h.w, guid);
        let ty = match t {
            CombatType::Melee => 0,
            CombatType::Missile => 1,
            CombatType::Magic => 2,
        };
        let spell = empyrean_world::world_objects::monster_magic::fields(&h.w, guid)
            .current_spell
            .as_ref()
            .map(|s| i64::from(s.id()));
        let next = ThreadSafeRandom::next_float(0.0, 1.0);
        let want_spell = case.output["spell"].as_i64();
        if ty != int(&case.output["type"])
            || spell != want_spell
            || next != vectors::f64_of(&case.output["next"]).unwrap()
        {
            failures.push(format!("{}: got {ty} {spell:?} {next}", case.input));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ: {:?}",
        failures.len(),
        file.cases.len(),
        &failures[..failures.len().min(5)]
    );
}

/// `Creature.GetAngle(Vector3, Vector3)`: `Acos` of the 2D dot product in degrees, 0 for NaN.
#[test]
fn get_angle_matches_ace() {
    let file = vectors::load_named("monster", "get_angle");
    let v = |x: &serde_json::Value| {
        let a = x.as_array().unwrap();
        Vector3::new(
            vectors::f32_of(&a[0]).unwrap(),
            vectors::f32_of(&a[1]).unwrap(),
            vectors::f32_of(&a[2]).unwrap(),
        )
    };
    let mut failures = Vec::new();
    for case in &file.cases {
        let got = empyrean_world::world_objects::creature_navigation::get_angle_between(
            v(&case.input["a"]),
            v(&case.input["b"]),
        );
        if got.to_bits() != vectors::f32_of(&case.output).unwrap().to_bits() {
            failures.push(format!("{}: got {got}", case.input));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ: {:?}",
        failures.len(),
        file.cases.len(),
        &failures[..failures.len().min(5)]
    );
}

/// Rotate toward matches ace including the same point.
/// V318.
#[test]
fn rotate_toward_matches_ace_including_the_same_point() {
    let file = vectors::load_named("monster", "rotate_toward");
    let f = |x: &serde_json::Value| vectors::f32_of(x).unwrap();
    let v = |x: &serde_json::Value| {
        let a = x.as_array().unwrap();
        Vector3::new(f(&a[0]), f(&a[1]), f(&a[2]))
    };
    let mut failures = Vec::new();
    let mut same_point = 0;
    for case in &file.cases {
        let (a, b) = (v(&case.input["a"]), v(&case.input["b"]));
        let dir = empyrean_world::world_objects::creature_navigation::get_direction(a, b);
        let mut p = Position::default();
        p.rotate(dir);
        let r = p.rotation();
        let want_dir = v(&case.output["dir"]);
        let want = case.output["rot"].as_array().unwrap();
        let pairs = [
            (dir.x, want_dir.x),
            (dir.y, want_dir.y),
            (dir.z, want_dir.z),
            (r.x, f(&want[0])),
            (r.y, f(&want[1])),
            (r.z, f(&want[2])),
            (r.w, f(&want[3])),
        ];
        if !pairs.iter().all(|&(g, w)| vectors::same_f32(g, w)) {
            failures.push(format!("{}: got {dir:?} {r:?}", case.input));
        }
        if (a.x, a.y, a.z) == (b.x, b.y, b.z) {
            same_point += 1;
            assert!(
                r.w.is_nan() && r.x.is_nan() && r.y.is_nan() && r.z.is_nan(),
                "ACE's NaN rotation on the same point: {r:?}"
            );
        }
    }
    assert_eq!(same_point, 3, "the same-point cases ran");
    assert!(
        failures.is_empty(),
        "{} of {} differ: {:?}",
        failures.len(),
        file.cases.len(),
        &failures[..failures.len().min(5)]
    );
}

// ------------------------------------------------------------------------------------ unit

/// `Position.CylinderDistance(Sq)`, the shared crate's retail cylinder distance (V310, V310):
/// the vertical gap and the reach combine when both are positive or both not; a positive gap over
/// a horizontal overlap is the gap (ACE answered the reach there); the squared form is the signed
/// square.
#[test]
fn cylinder_distance_is_the_shared_crates() {
    use dereth_primitives::{CellId, Frame, Position as P, Quat};
    let at = |x: f32, z: f32| {
        P::new(
            CellId(LB | 1),
            Frame::new(Vec3::new(x, 10.0, z), Quat::IDENTITY),
        )
    };
    // the reach is the 3-D centre distance less the radii (Position.GetOffset(..).Length())
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    // side by side, 3 m apart, radii 0.5 + 0.5, same height: reach 2, the gap is negative
    assert_eq!(
        nav::cylinder_distance(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(3.0, 0.0)),
        2.0
    );
    assert_eq!(
        nav::cylinder_distance_sq(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(3.0, 0.0)),
        4.0
    );
    // 3 m apart, the other 4 m up: reach 5 - 1 = 4, gap 4 - 1 = 3, both positive: 5
    assert_eq!(
        nav::cylinder_distance(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(3.0, 4.0)),
        5.0
    );
    assert_eq!(
        nav::cylinder_distance_sq(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(3.0, 4.0)),
        25.0
    );
    // Changed quadrant (V310): radii 2 + 2, the other 2 m straight up, height 1: reach 2 - 4 = -2,
    // gap 2 - 1 = 1. The distance is the gap, 1 (ACE answered the reach, -2, and 4 squared)
    assert_eq!(
        nav::cylinder_distance(2.0, 1.0, &at(0.0, 0.0), 2.0, 1.0, &at(0.0, 2.0)),
        1.0
    );
    assert_eq!(
        nav::cylinder_distance_sq(2.0, 1.0, &at(0.0, 0.0), 2.0, 1.0, &at(0.0, 2.0)),
        1.0
    );
    // overlapping both ways (reach sqrt(0.5) - 1, gap -0.5): minus the hypotenuse, signed
    let reach = f64::from(0.5f32.hypot(0.5) - 1.0);
    assert!(close(
        nav::cylinder_distance(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(0.5, 0.5)),
        -(reach * reach + 0.25).sqrt()
    ));
    assert!(close(
        nav::cylinder_distance_sq(0.5, 1.0, &at(0.0, 0.0), 0.5, 1.0, &at(0.5, 0.5)),
        -(reach * reach + 0.25)
    ));
    // overlapping horizontally, the ends exactly level (gap 0, reach 1 - 4 = -3): the reach, and
    // its square keeps the sign (ACE's squared form answered +9)
    assert_eq!(
        nav::cylinder_distance(2.0, 1.0, &at(0.0, 0.0), 2.0, 1.0, &at(0.0, 1.0)),
        -3.0
    );
    assert_eq!(
        nav::cylinder_distance_sq(2.0, 1.0, &at(0.0, 0.0), 2.0, 1.0, &at(0.0, 1.0)),
        -9.0
    );
}

/// V310 (V310): a wide monster (radius 12 m, 1 m tall) directly below a player standing on a
/// ledge 10 m above its top. The reach is the 3-D centre distance less the radii, 11 - 12.5 =
/// -1.5, so the cylinders overlap "horizontally" and the distance is the vertical gap, 10 m: out
/// of melee range. ACE's distance was the negative reach, so the monster thought the player was
/// touching it.
#[test]
fn a_monster_directly_below_a_player_on_a_ledge_is_the_gap_away() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));

    let mb = phys_ext::physics_obj(&h.w, MONSTER).unwrap();
    let pb = phys_ext::physics_obj(&h.w, PLAYER).unwrap();
    let (monster_pos, monster_height) = {
        let o = h.w.physics.get_mut(mb).unwrap();
        Arc::make_mut(&mut o.geometry).radius = 12.0;
        (o.position, o.height())
    };
    assert_eq!(monster_height, 1.0);
    assert_eq!(h.w.physics.get(pb).unwrap().radius(), 0.5);
    let mut ledge = monster_pos;
    ledge.frame.origin.z += monster_height + 10.0;
    h.w.physics.get_mut(pb).unwrap().position = ledge;

    let dist = nav::get_distance_to_target(&h.w, MONSTER);
    assert!((dist - 10.0).abs() < 1e-4, "the vertical gap: {dist}");
    assert!(
        !nav::is_melee_range(&h.w, MONSTER),
        "10 m straight up is out of melee range"
    );

    // the player steps off the ledge to stand beside the monster: in reach again
    let mut beside = monster_pos;
    beside.frame.origin.x += 1.0;
    h.w.physics.get_mut(pb).unwrap().position = beside;
    assert!(
        nav::is_melee_range(&h.w, MONSTER),
        "beside it: {}",
        nav::get_distance_to_target(&h.w, MONSTER)
    );
}

/// `IsFacing`: 5 degrees, plus 1.5 degrees for every metre closer than 10.
#[test]
fn is_facing_threshold_widens_up_close() {
    assert!(nav::is_facing_threshold(4.9, 20.0));
    assert!(!nav::is_facing_threshold(5.0, 10.0));
    assert!(nav::is_facing_threshold(19.9, 0.0), "5 + 10 * 1.5 = 20");
    assert!(!nav::is_facing_threshold(20.0, 0.0));
    assert!(nav::is_facing_threshold(12.4, 5.0), "5 + 5 * 1.5 = 12.5");
}

/// `SetMonsterState`: attackable or with a targeting tactic is a monster; the faction flag needs a
/// monster.
#[test]
fn set_monster_state_classifies() {
    let mut h = H::new();
    h.creature(Class::Creature, MONSTER, "m", 10.0, 10.0);
    assert!(monster::fields(&h.w, MONSTER).is_monster);
    assert!(!monster::fields(&h.w, MONSTER).is_faction_mob);

    let g = ObjectGuid::new(0x8000_0200);
    h.creature(Class::Creature, g, "npc", 10.0, 10.0);
    let o = h.w.objects.get_mut(g).unwrap();
    o.set_property(PropertyBool::Attackable, false);
    o.set_property(PropertyInt::Faction1Bits, 1);
    monster::set_monster_state(o);
    assert!(!monster::fields(&h.w, g).is_monster);
    assert!(
        !monster::fields(&h.w, g).is_faction_mob,
        "a faction needs a monster"
    );
    let o = h.w.objects.get_mut(g).unwrap();
    o.set_property(PropertyInt::TargetingTactic, TargetingTactic::Random.0);
    monster::set_monster_state(o);
    assert!(
        monster::fields(&h.w, g).is_monster,
        "a targeting tactic makes a monster"
    );
    assert!(monster::fields(&h.w, g).is_faction_mob);
}

/// `Creature.TakeDamage` (non-lethal): `Math.Round`, the delta through `UpdateVitalDelta`, the
/// damage history; no source (a combined DoT tick) records nothing.
#[test]
fn take_damage_updates_health_and_the_damage_history() {
    use empyrean_entity::enums::DamageType;
    let mut h = H::new();
    h.creature(Class::Creature, MONSTER, "m", 10.0, 10.0);
    h.creature(Class::Player, PLAYER, "p", 10.0, 12.0);
    let health = |h: &H| {
        let o = h.o(MONSTER);
        o.health().current(o)
    };
    assert_eq!(
        combat::creature_take_damage(&mut h.w, MONSTER, PLAYER, DamageType::Slash, 30.5, false),
        30,
        "banker's rounding"
    );
    assert_eq!(health(&h), 70);
    let last = empyrean_world::entity::damage_history::of(&h.w, MONSTER).last_damager();
    assert_eq!(last.and_then(|d| d.try_get_attacker(&h.w)), Some(PLAYER));
    assert_eq!(
        combat::creature_take_damage(
            &mut h.w,
            MONSTER,
            ObjectGuid::INVALID,
            DamageType::Fire,
            9.6,
            false
        ),
        10
    );
    assert_eq!(health(&h), 60);
    assert_eq!(
        empyrean_world::entity::damage_history::of(&h.w, MONSTER)
            .log
            .len(),
        1,
        "no source: no history entry"
    );
}

/// A woken monster alerts the sleeping creatures of its type within their aural range, once per
/// target (recorded in `Alerted`).
#[test]
fn wake_up_alerts_friendly_monsters_of_its_type() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 120.0);
    let friend = ObjectGuid::new(0x8000_0201);
    let far = ObjectGuid::new(0x8000_0202);
    for (g, x) in [(MONSTER, 100.0), (friend, 105.0), (far, 160.0)] {
        h.creature(Class::Creature, g, "Drudge", x, 100.0);
        h.w.objects
            .get_mut(g)
            .unwrap()
            .set_property(PropertyInt::CreatureType, 1);
        h.place(g);
        count_emotes(&mut h, g, empyrean_entity::enums::EmoteCategory::Scream);
    }
    let _ = take_local();
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
    awareness::wake_up(&mut h.w, MONSTER, true);
    assert!(
        awareness::is_awake(&h.w, friend),
        "5 m away: within the 18 m aural range"
    );
    assert_eq!(combat::attack_target(&h.w, friend), Some(PLAYER));
    assert!(!awareness::is_awake(&h.w, far), "60 m away");
    assert_eq!(
        emote_count(&h, PLAYER),
        Some(2),
        "OnWakeUp: the monster, then its friend (WakeUp(false): no chain)"
    );
    assert!(awareness::fields(&h.w, MONSTER)
        .alerted
        .as_ref()
        .is_some_and(|a| a.contains_key(&PLAYER.full())));
}

/// An idle guard of a faction at 100, and another creature `x` along, idle or awake, of `faction`
/// (none: no faction at all), after the guard has looked for enemies (`FactionMob_CheckMonsters`).
fn guard_beside(x: f32, faction: Option<i32>, awake: bool) -> (H, ObjectGuid) {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    let other = ObjectGuid::new(0x8000_0201);
    for (g, name, x, faction) in [
        (MONSTER, "Guard", 100.0, Some(1)),
        (other, "Other", x, faction),
    ] {
        h.creature(Class::Creature, g, name, x, 100.0);
        if let Some(bits) = faction {
            let o = h.w.objects.get_mut(g).unwrap();
            o.set_property(PropertyInt::Faction1Bits, bits);
            monster::set_monster_state(o);
        }
        h.place(g);
    }
    if awake {
        awareness::wake_up(&mut h.w, other, false);
    }
    awareness::faction_mob_check_monsters(&mut h.w, MONSTER);
    (h, other)
}

/// An idle creature of a faction that notices an enemy wakes itself and turns on it, whether the
/// enemy is awake already or idle (which it stays); one beyond its sight is left alone.
#[test]
fn a_faction_creature_wakes_itself_on_noticing_an_enemy() {
    for enemy_faction in [None, Some(2)] {
        for enemy_awake in [true, false] {
            let case = format!("enemy of {enemy_faction:?}, awake: {enemy_awake}");
            let (h, enemy) = guard_beside(105.0, enemy_faction, enemy_awake);
            assert!(awareness::is_awake(&h.w, MONSTER), "{case}");
            assert_eq!(combat::attack_target(&h.w, MONSTER), Some(enemy), "{case}");
            assert_eq!(awareness::is_awake(&h.w, enemy), enemy_awake, "{case}");

            let (h, _) = guard_beside(160.0, enemy_faction, enemy_awake);
            assert!(!awareness::is_awake(&h.w, MONSTER), "60 m away: {case}");
        }
    }
}

/// Two creatures of one faction leave each other alone, whether the other is awake or idle.
#[test]
fn creatures_of_one_faction_leave_each_other_alone() {
    for other_awake in [true, false] {
        let (h, other) = guard_beside(105.0, Some(1), other_awake);
        assert!(!awareness::is_awake(&h.w, MONSTER), "awake: {other_awake}");
        assert_eq!(combat::attack_target(&h.w, MONSTER), None);
        assert_eq!(combat::attack_target(&h.w, other), None);
    }
}

/// The ACE.Entity reductions the maneuver choice falls back on.
#[test]
fn multi_strike_and_subsequent_reductions() {
    use empyrean_entity::enums::DamageType;
    assert_eq!(
        monster_melee::attack_type_reduce_multi_strike(AttackType::TripleSlash),
        AttackType::Slash
    );
    assert_eq!(
        monster_melee::attack_type_reduce_multi_strike(AttackType::OffhandDoubleThrust),
        AttackType::OffhandThrust
    );
    assert_eq!(
        monster_melee::attack_type_reduce_multi_strike(AttackType::Punch),
        AttackType::Undef
    );
    assert_eq!(
        monster_melee::motion_command_reduce_multi_strike(Mc::TripleThrustMed),
        Mc::ThrustMed
    );
    assert_eq!(
        monster_melee::motion_command_reduce_multi_strike(Mc::OffhandDoubleSlashHigh),
        Mc::SlashHigh,
        "offhand reduces to the main hand"
    );
    assert_eq!(
        monster_melee::motion_command_reduce_multi_strike(Mc::AttackHigh1),
        Mc::Invalid
    );
    assert_eq!(
        monster_melee::motion_command_reduce_subsequent(Mc::AttackMed3),
        Mc::AttackMed1
    );
    assert_eq!(
        monster_melee::motion_command_reduce_subsequent(Mc::AttackLow5),
        Mc::AttackLow1
    );
    assert_eq!(
        monster_melee::motion_command_reduce_subsequent(Mc::AttackHigh1),
        Mc::Invalid
    );
    assert!(DamageType(3).is_multi_damage());
    assert!(!DamageType::Fire.is_multi_damage());
}

/// `GetMovementParameters`: ACE's MovementParameters without walking; a melee MoveTo adds fail
/// walk, final heading, sticky and move away; a ranged monster only turns. `GetRunRate` is the
/// Run skill's rate.
#[test]
fn movement_parameters_for_melee_and_ranged() {
    use dereth_animation::motion::flags;
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
    let mvp = nav::get_movement_parameters(&mut h.w, MONSTER);
    assert_eq!(mvp.flags & flags::CAN_WALK, 0);
    let melee = flags::FAIL_WALK | flags::USE_FINAL_HEADING | flags::STICKY | flags::MOVE_AWAY;
    assert_eq!(mvp.flags & melee, melee);
    h.arm_with_bow();
    let mvp = nav::get_movement_parameters(&mut h.w, MONSTER);
    assert_eq!(mvp.flags & flags::STICKY, 0, "ranged: a TurnTo");
    let run_rate = nav::get_run_rate(&mut h.w, MONSTER);
    let expected: f32 = empyrean_common::dotnet::CsCast::cs_cast(
        empyrean_world::physics::weenie_object::movement_system_get_run_rate(0.0, 100, 1.0),
    );
    assert_eq!(
        run_rate, expected,
        "MovementSystem.GetRunRate(0, Run 100, 1.0)"
    );
}

/// Above eight hundred run a player runs on the clients curve and a creature on aces cap.
/// V332.
#[test]
fn above_eight_hundred_run_a_player_runs_on_the_clients_curve_and_a_creature_on_aces_cap() {
    use empyrean_world::physics::weenie_object::{movement_system_get_run_rate, player_run_rate};
    // The two formulas at the edges.
    for s in [0, 100, 799, 800] {
        assert_eq!(
            player_run_rate(0.0, s).to_bits(),
            movement_system_get_run_rate(0.0, s, 1.0).to_bits(),
            "Run {s}"
        );
    }
    for s in [801, 900, 1100, 2100] {
        assert_eq!(
            movement_system_get_run_rate(0.0, s, 1.0),
            4.5,
            "ACE, Run {s}"
        );
        let p = player_run_rate(0.0, s);
        assert!(p > 3.2 && p < 3.7, "client, Run {s}: {p}");
        assert_eq!(
            p,
            f64::from(dereth_rules::skills::get_run_rate(0.0, s, 1.0))
        );
    }

    // And in the world: both at Run 900 (skill init level; no Quickness in this harness's formula
    // would take it below 800).
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    for g in [PLAYER, MONSTER] {
        let o = h.w.objects.get_mut(g).unwrap();
        let mut skills = DotNetDict::new();
        skills.insert(
            Skill::Run,
            PropertiesSkill {
                init_level: 900,
                sac: SkillAdvancementClass::Trained,
                ..PropertiesSkill::default()
            },
        );
        o.biota.properties_skill = Some(skills);
    }
    let monster = nav::get_run_rate(&mut h.w, MONSTER);
    let player = nav::get_run_rate(&mut h.w, PLAYER);
    assert_eq!(monster, 4.5, "creature: ACE's cap");
    assert!(
        player > 3.2 && player < 3.7,
        "player: the client's curve, got {player}"
    );
}

/// `GetCombatManeuver` with a three-height stance rolls the height with `Next(1, 3)` (High from a
/// stance with all three, only Medium and Low otherwise), then the maneuver for it.
#[test]
fn get_combat_maneuver_rolls_the_height_in_aces_order() {
    let mut h = H::new();
    h.creature(Class::Creature, MONSTER, "m", 10.0, 10.0);
    let o = h.w.objects.get_mut(MONSTER).unwrap();
    o.set_property(PropertyDataId::CombatTable, CMT);
    o.wo.world_object_properties.current_motion_state =
        Some(Motion::new(MotionStance::HandCombat, Mc::Ready, 1.0));
    combat::get_combat_table(&mut h.w, MONSTER);
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..40 {
        ThreadSafeRandom::seed(seed);
        let got = monster_melee::get_combat_maneuver(&mut h.w, MONSTER);
        let mut reference = DotNetRandom::new(i32::try_from(seed).unwrap());
        let height = reference.next_range(1, 4);
        let want =
            [Mc::AttackHigh1, Mc::AttackMed1, Mc::AttackLow1][usize::try_from(height - 1).unwrap()];
        assert_eq!(got, Some(want), "seed {seed}");
        assert_eq!(
            combat::fields(&h.w, MONSTER).attack_height.map(|a| a.0),
            Some(height)
        );
        let attack_type = if height == 3 {
            AttackType::Kick
        } else {
            AttackType::Punch
        };
        assert_eq!(
            creature_combat::attack_type(&h.w, MONSTER),
            attack_type,
            "unarmed: a punch, low a kick"
        );
        assert_eq!(
            ThreadSafeRandom::next_float(0.0, 1.0),
            reference.next_double(),
            "one draw (one maneuver per type)"
        );
        seen.insert(height);
    }
    assert_eq!(seen.len(), 3, "all three heights occur");
}

// ------------------------------------------------------------------------------------ V336

/// The monster's current motion: its kind, MoveTo flag word, distance, minimum and fail distance.
fn move_to(h: &H) -> (empyrean_entity::enums::MovementType, u32, f32, f32, f32) {
    let m = h
        .o(MONSTER)
        .wo
        .world_object_properties
        .current_motion_state
        .as_ref()
        .unwrap();
    let p = &m.move_to_parameters;
    (
        m.movement_type,
        p.movement_parameters.0,
        p.distance_to_object,
        p.min_distance,
        p.fail_distance,
    )
}

/// Whether the monster has sent a MoveToObject.
fn moving_to(h: &H) -> bool {
    move_to(h).0 == empyrean_entity::enums::MovementType::MoveToObject
}

/// Gives the monster a spellbook of `spell` alone, always rolled (probability 2.0 + 1.0), and War
/// Magic 200.
fn caster(h: &mut H, spell: u32) {
    let o = h.w.objects.get_mut(MONSTER).unwrap();
    let mut book = DotNetDict::new();
    book.insert(i32::try_from(spell).unwrap(), 3.0f32);
    o.biota.properties_spell_book = Some(book);
    o.biota.properties_skill.as_mut().unwrap().insert(
        Skill::WarMagic,
        PropertiesSkill {
            init_level: 200,
            sac: SkillAdvancementClass::Trained,
            ..PropertiesSkill::default()
        },
    );
    // the spell's world row (a spell with no effect)
    h.w.content = Arc::new(empyrean_content::MemContent::new().spell(
        empyrean_content::models::world::Spell {
            id: spell,
            name: "Test Spell".to_owned(),
            ..empyrean_content::models::world::Spell::default()
        },
    ));
}

/// A monster awake 15 m from the player, who then steps back to 60 m (beyond a 40.8 m bow and a
/// ~20 m spell); `setup` arms it first.
fn target_beyond_range(closing: bool, setup: impl FnOnce(&mut H)) -> H {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    if !closing {
        pm::modify_bool(&h.w, "monster_ranged_closing", false);
    }
    assert_eq!(nav::ranged_closing_enabled(&h.w), closing);
    h.player(100.0, 115.0);
    h.monster(100.0, 100.0);
    setup(&mut h);
    wake(&mut h);
    h.move_player(100.0, 160.0);
    let _ = take_local();
    h
}

/// Asserts the drawn closing distance lies in [2/3 R, 16/15 R] and the MoveTo sent is the
/// non-sticky chase to it; answers it.
fn assert_closing_move(h: &H) -> f32 {
    use empyrean_world::network::motion::move_to_parameters::RetailMoveTo;
    let r = combat::fields(&h.w, MONSTER).max_range;
    let dto = nav::fields(&h.w, MONSTER)
        .closing_distance
        .expect("a closing distance");
    assert!(
        dto >= r * 2.0 / 3.0 - 1e-4 && dto <= r * 16.0 / 15.0 + 1e-4,
        "dto {dto} in [2/3, 16/15] x R {r}"
    );
    let (_, flags, d, min, fail) = move_to(h);
    assert_eq!(
        flags,
        RetailMoveTo::AttackChaseUnstuck.flags(),
        "the non-sticky chase, 0x1EF70"
    );
    assert_eq!(flags, 0x1_EF70);
    assert_eq!(
        (d, min, fail),
        (dto, 0.0, f32::MAX),
        "to the drawn distance, min 0, fail FLT_MAX"
    );
    dto
}

/// V336 (V336, the `monster_ranged_closing` option, on by default): a bow monster whose target
/// is beyond its 40.8 m range runs toward it with the non-sticky chase (0x1EF70) to a distance
/// drawn from [2/3 R, 16/15 R], stops there, turns and shoots. ACE's would switch to melee.
#[test]
fn a_missile_monster_beyond_its_range_closes_to_a_drawn_distance_and_shoots() {
    let mut h = target_beyond_range(true, H::arm_with_bow);
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Missile)
            && moving_to(h)),
        "a MoveTo"
    );
    let r = combat::fields(&h.w, MONSTER).max_range;
    assert!(
        (r - 20.0 * 20.0 * 0.102_040_82).abs() < 1e-3,
        "R = v^2 / 9.8: {r}"
    );
    let dto = assert_closing_move(&h);
    assert!(
        h.distance() > dto,
        "the target is farther than the drawn distance"
    );

    assert!(h.run_until(20.0, |h| hits_peek(h) > 0), "shot");
    let dist = h.distance();
    // the body moves a monster tick (a quarter second, ~2 m of running) at a time
    assert!(
        dist <= dto + 0.05 && dist > dto - 2.5,
        "shot from the drawn distance: {dist} vs {dto}"
    );
    assert!(
        h.pos(MONSTER).position_y > 110.0,
        "it ran toward the player"
    );
    assert!(
        !monster_missile::fields(&h.w, MONSTER).switch_weapons_pending,
        "no switch to melee"
    );
    assert!(
        creature_equipment::get_equipped_missile_weapon(&h.w, MONSTER).is_some(),
        "still wields the bow"
    );
}

/// V336 with the option off: ACE's. The bow monster whose target is beyond its range stands
/// where it is and switches to melee.
#[test]
fn with_the_option_off_a_missile_monster_beyond_its_range_switches_to_melee() {
    let mut h = target_beyond_range(false, H::arm_with_bow);
    let start = h.pos(MONSTER);
    assert!(
        h.run_until(5.0, |h| monster_missile::fields(&h.w, MONSTER)
            .switch_weapons_pending),
        "TrySwitchToMeleeAttack"
    );
    assert_eq!(nav::fields(&h.w, MONSTER).closing_distance, None);
    let at = h.pos(MONSTER);
    assert!(
        (at.position_y - start.position_y).abs() < 0.05,
        "it did not close in"
    );
}

/// V336 (V336): a caster whose target is beyond its spell's range (10 + 0.05 x War Magic)
/// runs with the non-sticky chase to a distance drawn from [2/3 R, 16/15 R], stops there and
/// casts; ACE's chases stickily and casts on the way.
#[test]
fn a_caster_beyond_its_spell_range_closes_to_a_drawn_distance_and_casts() {
    let mut h = target_beyond_range(true, |h| caster(h, CLOSE_SPELL));
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Magic)
            && moving_to(h)),
        "a MoveTo"
    );
    let skill = empyrean_world::world_objects::monster_magic::get_magic_skill_for_range_check(
        &mut h.w, MONSTER,
    );
    let r = combat::fields(&h.w, MONSTER).max_range;
    #[allow(clippy::cast_precision_loss)]
    let want = 10.0 + skill as f32 * 0.05;
    assert_eq!(r, want, "R = constant + mod x skill ({skill})");
    let dto = assert_closing_move(&h);

    assert!(
        h.run_until(20.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
            > 0.0),
        "cast"
    );
    let dist = h.distance();
    assert!(
        dist <= dto + 0.05 && dist > dto - 2.5,
        "cast from the drawn distance: {dist} vs {dto}"
    );
    assert!(dist > 15.0, "it stopped short of the player: {dist}");
    assert!(!nav::is_sticky(&h.w, MONSTER), "not stuck to the target");
}

/// V336 with the option off: ACE's. The caster beyond its spell's range chases with the sticky
/// attack chase (0x1EFF0).
#[test]
fn with_the_option_off_a_caster_beyond_its_spell_range_chases_stickily() {
    use empyrean_world::network::motion::move_to_parameters::RetailMoveTo;
    let mut h = target_beyond_range(false, |h| caster(h, CLOSE_SPELL));
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Magic)
            && moving_to(h)),
        "a MoveTo"
    );
    assert_eq!(
        move_to(&h).1,
        RetailMoveTo::AttackChase.flags(),
        "the sticky chase"
    );
    assert_eq!(nav::fields(&h.w, MONSTER).closing_distance, None);
}

/// V336 (V336): with the option on, a monster's spell range is not capped (a 90 m spell is
/// 90 m); off, ACE's cap of 75.
#[test]
fn spell_range_is_uncapped_with_the_option_and_capped_at_seventy_five_without() {
    use empyrean_world::world_objects::monster_magic;
    let mut h = H::new();
    h.creature(Class::Creature, MONSTER, "m", 10.0, 10.0);
    caster(&mut h, FAR_SPELL);
    assert_eq!(
        combat::get_next_attack_type(&mut h.w, MONSTER),
        CombatType::Magic
    );
    assert_eq!(monster_magic::get_spell_max_range(&mut h.w, MONSTER), 90.0);
    pm::modify_bool(&h.w, "monster_ranged_closing", false);
    assert_eq!(monster_magic::get_spell_max_range(&mut h.w, MONSTER), 75.0);
}

/// V336 (V336): with the option on, a melee monster still chases with the sticky attack chase
/// (0x1EFF0) and draws no closing distance.
#[test]
fn with_the_option_on_a_melee_monster_still_chases_stickily() {
    use empyrean_world::network::motion::move_to_parameters::RetailMoveTo;
    let mut h = target_beyond_range(true, |_| {});
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).current_attack
            == Some(CombatType::Melee)
            && moving_to(h)),
        "a MoveTo"
    );
    assert_eq!(
        move_to(&h).1,
        RetailMoveTo::AttackChase.flags(),
        "the sticky chase"
    );
    assert_eq!(nav::fields(&h.w, MONSTER).closing_distance, None);
    assert!(
        h.run_until(20.0, |h| h.distance() <= nav::MAX_MELEE_RANGE),
        "closed to melee range"
    );
}

/// A caster 15 m from the player, well inside its spell's range, with `probability` in its
/// spellbook and no mana to pay for the spell, and no mana coming back.
fn drained_caster(probability: f32) -> H {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 115.0);
    h.monster(100.0, 100.0);
    caster(&mut h, COSTLY_SPELL);
    let o = h.w.objects.get_mut(MONSTER).unwrap();
    o.biota
        .properties_spell_book
        .as_mut()
        .unwrap()
        .insert(i32::try_from(COSTLY_SPELL).unwrap(), probability);
    let mana = o
        .biota
        .properties_attribute_2nd
        .as_mut()
        .unwrap()
        .get_mut(&PropertyAttribute2nd::MaxMana)
        .unwrap();
    mana.init_level = 0;
    mana.current_level = 0;
    wake(&mut h);
    let _ = take_local();
    h
}

/// The reach of a bow of velocity 20.
const BOW_REACH: f32 = 20.0 * 20.0 * 0.102_040_82;

/// `shooter` looses an arrow at `target`, `share` of its reach away, on `era`: the skill behind a
/// shot from no distance, the skill behind this arrow, and what the arrow carries.
fn shot(
    era: EraId,
    shooter: ObjectGuid,
    target: ObjectGuid,
    share: f32,
) -> (u32, u32, Option<creature_missile::LaunchRange>) {
    let mut h = H::new();
    h.w.era = era.rules();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    let far = 100.0 + BOW_REACH * share;
    if shooter == MONSTER {
        h.player(100.0, far);
        h.monster(100.0, 100.0);
    } else {
        h.player(100.0, 100.0);
        h.monster(100.0, far);
    }
    h.arm_with_bow_as(shooter);
    let o = h.w.objects.get_mut(shooter).unwrap();
    let skills = o.biota.properties_skill.get_or_insert_with(DotNetDict::new);
    for skill in [Skill::Bow, Skill::MissileWeapons] {
        skills.insert(
            skill,
            PropertiesSkill {
                init_level: 300,
                sac: SkillAdvancementClass::Trained,
                ..PropertiesSkill::default()
            },
        );
    }
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_property(PropertyInt::WeaponSkill, Skill::MissileWeapons.0);
    if shooter == PLAYER {
        // the middle of the accuracy bar: a modifier of its own the range multiplies
        player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.4);
    }
    combat::set_attack_target(&mut h.w, shooter, Some(target));
    let origin = h.pos(shooter).pos();
    let arrow = creature_missile::launch_projectile(
        &mut h.w,
        shooter,
        Some(BOW),
        ARROWS,
        target,
        origin + Vector3::new(0.0, 1.0, 1.0),
        empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
        Vector3::new(0.0, 10.0, 5.0),
    )
    .expect("an arrow");
    let carried = h.o(arrow).projectile.unwrap().launch_range;
    let skill = |h: &mut H, source| {
        DamageEvent::calculate_damage(&mut h.w, shooter, target, source, None, None)
    };
    let base = skill(&mut h, None).effective_attack_skill;
    let event = skill(&mut h, Some(arrow));
    (base, event.effective_attack_skill, carried)
}

/// Divergence: V511
/// What a missile keeps of its skill: next to all of it at half its reach, 86% at 85% of reach,
/// half at the limit, and no less beyond it.
#[test]
fn a_shot_loses_14_percent_of_its_skill_at_85_percent_of_reach_and_half_at_the_limit() {
    use creature_missile::long_range_attack_mod as keeps;
    assert_eq!(keeps(0.0), 1.0);
    assert!((keeps(0.5) - 0.998_046_875).abs() < 1e-12, "{}", keeps(0.5));
    assert!((keeps(0.85) - 0.863_755).abs() < 1e-6, "{}", keeps(0.85));
    assert_eq!(keeps(1.0), 0.5);
    assert_eq!(keeps(1.5), 0.5);
    assert_eq!(keeps(-1.0), 1.0);
}

/// Divergence: V511
/// A Launch monster's arrow carries the share of its reach it had to fly when it left the bow, and
/// has that much less skill behind it when it arrives.
#[test]
fn a_launch_monsters_long_shot_has_less_attack_skill() {
    let (base, skill, carried) = shot(EraId::Launch, MONSTER, PLAYER, 0.85);
    assert!(base >= 300, "{base}");
    let ratio = carried.expect("a Launch arrow carries its range").share();
    assert!((ratio - 0.85).abs() < 1e-3, "{ratio}");
    let want = f64::from(base) * creature_missile::long_range_attack_mod(ratio);
    assert_eq!(f64::from(skill), want.round(), "{skill} of {base}");
    assert!(
        f64::from(skill) < f64::from(base) * 0.87,
        "{skill} of {base}"
    );
}

/// Divergence: V511
/// A Launch player's shot pays the same, on top of what the accuracy bar gives it.
#[test]
fn a_launch_players_long_shot_has_less_attack_skill() {
    let (base, skill, carried) = shot(EraId::Launch, PLAYER, MONSTER, 0.85);
    assert!(base > 0);
    let ratio = carried.expect("a Launch arrow carries its range").share();
    let want = f64::from(base) * creature_missile::long_range_attack_mod(ratio);
    assert_eq!(f64::from(skill), want.round(), "{skill} of {base}");
    assert!(
        f64::from(skill) < f64::from(base) * 0.87,
        "{skill} of {base}"
    );
}

/// Divergence: V511
/// A close Launch shot is all but untouched.
#[test]
fn a_launch_shot_at_half_its_reach_keeps_nearly_all_its_skill() {
    let (base, skill, _) = shot(EraId::Launch, MONSTER, PLAYER, 0.5);
    assert!(base - skill <= 1, "{skill} of {base}");
}

/// Divergence: V511
/// The same arrow at the end of retail carries nothing and loses nothing: the numbers are ACE's.
#[test]
fn a_long_shot_at_the_end_of_retail_keeps_all_its_attack_skill() {
    for (shooter, target) in [(MONSTER, PLAYER), (PLAYER, MONSTER)] {
        let (base, skill, carried) = shot(EraId::Eor, shooter, target, 0.95);
        assert_eq!(carried, None);
        assert_eq!(skill, base);
    }
}

/// Divergence: V511
/// From April 2003 a shot loses nothing to 37.5 m, half the outdoor radar's range, a tenth halfway
/// from there to the 85 yards no missile passes, and a fifth at them.
#[test]
fn the_reduced_penalty_starts_at_half_the_radar_and_ends_at_a_fifth() {
    use creature_missile::reduced_long_range_attack_mod as keeps;
    let cap = creature_missile::MISSILE_RANGE_CAP;
    assert_eq!(keeps(0.0), 1.0);
    assert_eq!(keeps(37.5), 1.0);
    assert!(keeps(38.5) < 1.0);
    let middle = keeps((37.5 + cap) / 2.0);
    assert!((middle - 0.9).abs() < 1e-6, "{middle}");
    assert!((keeps(cap) - 0.8).abs() < 1e-12, "{}", keeps(cap));
    assert_eq!(keeps(cap + 10.0), keeps(cap));
}

/// Divergence: V511
/// In February 2005 a player's and a monster's arrows both pay the reduced penalty by the meters
/// flown: nothing at 15 m, though that is over a third of the bow's reach, and a little at 40 m.
#[test]
fn an_infiltration_long_shot_pays_the_reduced_penalty() {
    for (shooter, target) in [(MONSTER, PLAYER), (PLAYER, MONSTER)] {
        let (base, skill, _) = shot(EraId::Infiltration, shooter, target, 15.0 / BOW_REACH);
        assert_eq!(skill, base, "a near shot");
        let (base, skill, carried) = shot(EraId::Infiltration, shooter, target, 40.0 / BOW_REACH);
        let range = carried.expect("an arrow carries its range");
        assert!((range.meters - 40.0).abs() < 0.1, "{range:?}");
        let want = f64::from(base) * creature_missile::reduced_long_range_attack_mod(range.meters);
        assert_eq!(f64::from(skill), want.round(), "{skill} of {base}");
        assert!(skill < base, "{skill} of {base}");
    }
}

/// Divergence: V511
/// A Launch monster that really shoots records the range at release: 15 m of a 40.8 m reach.
#[test]
fn a_launch_monsters_arrow_records_the_range_it_left_the_bow_at() {
    let mut h = bow_monster_ready();
    h.w.era = EraId::Launch.rules();
    let arrow = |h: &H| {
        let l =
            h.w.landblock_manager
                .landblocks
                .get(lb_id())
                .expect("the landblock");
        l.get_all_world_objects_for_diagnostics()
            .into_iter()
            .find_map(|g| {
                h.w.objects
                    .get(g)
                    .and_then(|o| o.projectile)
                    .filter(|p| p.source == Some(MONSTER))
            })
    };
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
    monster_missile::launch_missile(&mut h.w, MONSTER);
    assert!(h.run_until(5.0, |h| arrow(h).is_some()), "shot");
    let ratio = arrow(&h).unwrap().launch_range.expect("a range").share();
    let want = f64::from(15.0 / BOW_REACH);
    assert!((ratio - want).abs() < 0.03, "{ratio} against {want}");
}

/// `thrower` holds a thrown weapon of this burden, one with no flight speed of its own as Launch's
/// have, and its target stands `distance` away.
fn thrower_ready(era: EraId, thrower: ObjectGuid, strength: u32, burden: i32, distance: f32) -> H {
    let mut h = H::new();
    h.w.era = era.rules();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    let far = 100.0 + distance;
    if thrower == MONSTER {
        h.player(100.0, far);
        h.monster(100.0, 100.0);
    } else {
        h.player(100.0, 100.0);
        h.monster(100.0, far);
    }
    h.arm_with_bow_as(thrower);
    // a practiced shooter, whose shots do not go wild on Launch (V518)
    skilled(&mut h, thrower, 300);
    make_it_thrown(&mut h, burden);
    set_strength(&mut h, thrower, strength);
    h
}

fn make_it_thrown(h: &mut H, burden: i32) {
    let weapon = h.w.objects.get_mut(BOW).unwrap();
    weapon.set_property(
        PropertyInt::DefaultCombatStyle,
        empyrean_entity::enums::CombatStyle::ThrownWeapon.0,
    );
    weapon.set_maximum_velocity(None);
    weapon.set_stack_unit_encumbrance(Some(burden));
    weapon.biota.weenie_class_id = ARROW_WCID;
}

fn set_strength(h: &mut H, creature: ObjectGuid, strength: u32) {
    h.w.objects
        .get_mut(creature)
        .unwrap()
        .biota
        .properties_attribute
        .as_mut()
        .unwrap()
        .get_mut(&PropertyAttribute::Strength)
        .unwrap()
        .init_level = strength;
}

fn reach(strength: u32, burden: i32, player: bool) -> f32 {
    creature_missile::thrown_reach(creature_missile::thrown_velocity(strength, burden, player))
}

fn near(got: f32, want: f32) -> bool {
    (got - want).abs() < 0.05
}

/// Divergence: V515
/// A character throws a light weapon about 27 m at Strength 55 and 40 m at Strength 100, and every
/// point of Strength throws it farther.
#[test]
fn a_stronger_character_throws_a_light_weapon_farther() {
    assert!(near(reach(55, 15, true), 26.7), "{}", reach(55, 15, true));
    assert!(near(reach(100, 15, true), 39.8), "{}", reach(100, 15, true));
    for strength in 10..285 {
        assert!(reach(strength + 1, 15, true) > reach(strength, 15, true));
    }
}

/// Divergence: V515
/// Weight lowers a throw past burden 15: a dart flies as far as a javelin, burden 50 at Strength 55
/// reaches 15 m and a boulder of 500 reaches 5 m.
#[test]
fn a_heavier_weapon_falls_shorter_and_nothing_under_burden_15_flies_farther() {
    assert_eq!(reach(55, 5, true), reach(55, 15, true));
    assert_eq!(reach(55, 0, true), reach(55, 15, true));
    assert!(reach(55, 16, true) < reach(55, 15, true));
    assert!(near(reach(55, 50, true), 15.0), "{}", reach(55, 50, true));
    assert!(near(reach(55, 500, true), 5.0), "{}", reach(55, 500, true));
    assert!(
        near(reach(100, 500, true), 7.4),
        "{}",
        reach(100, 500, true)
    );
}

/// Divergence: V515
/// Nothing travels under 3 m and nothing thrown past 80 m, the strongest thrower and the lightest
/// weapon included.
#[test]
fn a_throw_reaches_at_least_3_meters_and_at_most_80() {
    assert!(near(reach(1, 500, true), 3.0), "{}", reach(1, 500, true));
    assert!(near(reach(0, 5000, true), 3.0), "{}", reach(0, 5000, true));
    assert!(near(reach(285, 15, true), 79.9), "{}", reach(285, 15, true));
    assert!(near(reach(5000, 1, true), 80.0), "{}", reach(5000, 1, true));
    assert!(
        near(reach(5000, 1, false), 80.0),
        "{}",
        reach(5000, 1, false)
    );
}

/// Divergence: V515
/// The four Lugians throw their boulder past the gear a player brings, the Gigas to the 80 m limit,
/// and a player who picks up the same boulder gets the player's number.
#[test]
fn a_lugian_throws_its_boulder_far_past_what_a_player_can() {
    for (strength, want) in [(150, 56.9), (200, 68.9), (225, 74.6), (250, 80.0)] {
        let got = reach(strength, 500, false);
        assert!(near(got, want), "{strength}: {got}");
    }
    assert!(
        near(reach(250, 500, true), 13.7),
        "{}",
        reach(250, 500, true)
    );
}

/// Divergence: V515
/// On Launch the player's and the monster's speed and reach with a thrown weapon are the formula's.
#[test]
fn a_launch_throwers_speed_and_reach_come_from_its_strength_and_the_weapons_burden() {
    for (thrower, player) in [(PLAYER, true), (MONSTER, false)] {
        for (strength, burden) in [(55, 15), (100, 50), (150, 500)] {
            let mut h = thrower_ready(EraId::Launch, thrower, strength, burden, 2.0);
            #[allow(clippy::cast_possible_truncation)] // the speed is the formula's, narrowed
            let want = (creature_missile::thrown_velocity(strength, burden, player) * 0.9) as f32;
            let speed = creature_missile::get_projectile_speed(&mut h.w, thrower);
            assert_eq!(speed, want, "{strength} {burden}");
            let got = creature_missile::get_max_missile_range(&mut h.w, thrower);
            assert_eq!(got, reach(strength, burden, player), "{strength} {burden}");
        }
    }
}

/// Divergence: V515
/// A thrown stack weighs what one of it weighs: a pile of darts flies as far as a dart. An item with
/// no unit burden uses its burden.
#[test]
fn a_stack_of_thrown_weapons_flies_as_far_as_one_of_them() {
    let mut h = thrower_ready(EraId::Launch, PLAYER, 55, 5, 2.0);
    let weapon = h.w.objects.get_mut(BOW).unwrap();
    weapon.set_encumbrance_val(Some(500));
    let got = creature_missile::get_max_missile_range(&mut h.w, PLAYER);
    assert_eq!(got, reach(55, 5, true));

    let weapon = h.w.objects.get_mut(BOW).unwrap();
    weapon.set_stack_unit_encumbrance(None);
    let got = creature_missile::get_max_missile_range(&mut h.w, PLAYER);
    assert_eq!(got, reach(55, 500, true));
}

/// Divergence: V515
/// An enchantment on the thrower's Strength moves its throw, as its Strength as it stands now.
#[test]
fn a_strength_enchantment_throws_farther() {
    use empyrean_entity::enums::{EnchantmentTypeFlags, SpellCategory};
    use empyrean_entity::models::PropertiesEnchantmentRegistry;
    let mut h = H::new();
    h.w.era = EraId::Launch.rules();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 100.0);
    h.monster(100.0, 102.0);
    set_strength(&mut h, PLAYER, 55);
    h.w.objects
        .get_mut(PLAYER)
        .unwrap()
        .biota
        .properties_enchantment_registry
        .get_or_insert_with(Vec::new)
        .push(PropertiesEnchantmentRegistry {
            spell_id: 1,
            layer_id: 1,
            spell_category: SpellCategory(1),
            stat_mod_type: EnchantmentTypeFlags::SingleStat
                | EnchantmentTypeFlags::Attribute
                | EnchantmentTypeFlags::Additive,
            stat_mod_key: u32::from(PropertyAttribute::Strength.0),
            stat_mod_value: 45.0,
            ..PropertiesEnchantmentRegistry::default()
        });
    // what the player's arrival had read and kept is out of date
    h.w.objects
        .get_mut(PLAYER)
        .unwrap()
        .wo
        .world_object
        .enchantment_manager = Default::default();
    h.arm_with_bow_as(PLAYER);
    make_it_thrown(&mut h, 15);
    let got = creature_missile::get_max_missile_range(&mut h.w, PLAYER);
    assert_eq!(got, reach(100, 15, true));
}

/// Divergence: V515
/// A Launch throw is refused by the thrower's own reach: 20 m is in reach at Strength 55 and 30 m is
/// not, where the end of retail's flat 40.8 m still takes it.
#[test]
fn a_launch_player_is_refused_past_its_own_reach() {
    let mut h = thrower_ready(EraId::Launch, PLAYER, 55, 15, 20.0);
    assert!(player_missile::target_in_range(&mut h.w, PLAYER, MONSTER));
    let mut h = thrower_ready(EraId::Launch, PLAYER, 55, 15, 30.0);
    assert!(!player_missile::target_in_range(&mut h.w, PLAYER, MONSTER));
    set_strength(&mut h, PLAYER, 100);
    assert!(player_missile::target_in_range(&mut h.w, PLAYER, MONSTER));
    let mut h = thrower_ready(EraId::Eor, PLAYER, 55, 15, 30.0);
    assert!(player_missile::target_in_range(&mut h.w, PLAYER, MONSTER));
}

/// Divergence: V515
/// A Launch monster keeps its range by what it can throw.
#[test]
fn a_launch_monster_measures_its_range_by_its_throw() {
    let mut h = thrower_ready(EraId::Launch, MONSTER, 60, 500, 2.0);
    combat::fields_mut(&mut h.w, MONSTER).current_attack = Some(CombatType::Missile);
    let got = combat::get_max_range(&mut h.w, MONSTER);
    assert_eq!(got, reach(60, 500, false));
    assert!(near(got, 30.9), "{got}");
}

/// Divergence: V515, V511
/// The long-range penalty reads the same reach: a Launch player's dart 20 m out has flown three
/// quarters of what Strength 55 reaches, not half of a flat 40.8 m.
#[test]
fn the_long_range_penalty_measures_a_throw_by_the_throwers_reach() {
    let mut h = thrower_ready(EraId::Launch, PLAYER, 55, 15, 20.0);
    let origin = h.pos(PLAYER).pos();
    let dart = creature_missile::launch_projectile(
        &mut h.w,
        PLAYER,
        Some(BOW),
        ARROWS,
        MONSTER,
        origin + Vector3::new(0.0, 1.0, 1.0),
        empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
        Vector3::new(0.0, 10.0, 5.0),
    )
    .expect("a dart");
    let ratio = h.o(dart).projectile.unwrap().launch_range.unwrap().share();
    let want = f64::from(20.0 / reach(55, 15, true));
    assert!((ratio - want).abs() < 1e-3, "{ratio} against {want}");
}

/// Divergence: V515, V511
/// A Launch monster that really throws carries the share of its own reach: 15 m of the 30.9 m that
/// Strength 60 and burden 500 give it.
#[test]
fn a_launch_monsters_real_throw_carries_its_share_of_its_own_reach() {
    let mut h = bow_monster_ready();
    h.w.era = EraId::Launch.rules();
    make_it_thrown(&mut h, 500);
    set_strength(&mut h, MONSTER, 60);
    let flying = |h: &H| {
        let l =
            h.w.landblock_manager
                .landblocks
                .get(lb_id())
                .expect("the landblock");
        l.get_all_world_objects_for_diagnostics()
            .into_iter()
            .find_map(|g| {
                h.w.objects
                    .get(g)
                    .and_then(|o| o.projectile)
                    .filter(|p| p.source == Some(MONSTER))
            })
    };
    combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
    monster_missile::launch_missile(&mut h.w, MONSTER);
    assert!(h.run_until(5.0, |h| flying(h).is_some()), "thrown");
    let ratio = flying(&h).unwrap().launch_range.expect("a range").share();
    let want = f64::from(15.0 / reach(60, 500, false));
    assert!((ratio - want).abs() < 0.03, "{ratio} against {want}");
}

/// Divergence: V515, V516
/// The arc is solved at the thrower's speed: at 90% of its reach a throw crosses the ground at
/// nine tenths of it, and past its reach it has no arc at all.
#[test]
fn a_launch_throw_flies_at_nine_tenths_of_the_throwers_speed_and_stops_at_its_limit() {
    for (share, solved) in [(0.9, true), (1.2, false)] {
        let distance = reach(60, 500, false) * share;
        let mut h = thrower_ready(EraId::Launch, MONSTER, 60, 500, distance);
        combat::fields_mut(&mut h.w, MONSTER).attack_height =
            Some(empyrean_entity::enums::AttackHeight::Medium);
        let speed = creature_missile::get_projectile_speed(&mut h.w, MONSTER);
        let (velocity, _, _) = creature_missile::calculate_projectile_velocity(
            &mut h.w,
            MONSTER,
            Vector3::ZERO,
            PLAYER,
            speed,
        );
        if solved {
            #[allow(clippy::cast_possible_truncation)] // the speed, narrowed as the server does
            let want = 0.9 * creature_missile::thrown_velocity(60, 500, false) as f32;
            let ground = velocity.x.hypot(velocity.y);
            assert!((ground - want).abs() < 0.02, "{ground} against {want}");
        } else {
            assert!(velocity.equals(Vector3::ZERO), "{velocity:?}");
        }
    }
}

/// Divergence: V515
/// The examine panel's range is the examiner's own throw, whoever else holds the weapon. At the end
/// of retail it is the weapon's own number, as ACE sends it.
#[test]
fn a_launch_thrown_weapon_shows_the_examiners_own_range() {
    let examine = |h: &mut H| {
        empyrean_world::network::structure::appraise_info::appraise_info_new(
            &mut h.w, BOW, PLAYER, true,
        )
        .weapon_profile
        .expect("a weapon profile")
        .max_velocity
    };
    let mut h = thrower_ready(EraId::Launch, MONSTER, 250, 15, 2.0);
    set_strength(&mut h, PLAYER, 55);
    assert_eq!(
        examine(&mut h),
        creature_missile::thrown_velocity(55, 15, true)
    );
    set_strength(&mut h, PLAYER, 100);
    assert_eq!(
        examine(&mut h),
        creature_missile::thrown_velocity(100, 15, true)
    );

    let mut h = thrower_ready(EraId::Eor, MONSTER, 250, 15, 2.0);
    set_strength(&mut h, PLAYER, 55);
    assert_eq!(examine(&mut h), 1.0);
    let weapon = h.w.objects.get_mut(BOW).unwrap();
    weapon.set_maximum_velocity(Some(24.9));
    assert_eq!(examine(&mut h), 24.9);
}

/// Divergence: V515
/// At the end of retail and in February 2005 Strength moves nothing: a thrown weapon's speed and
/// reach are ACE's, from its own flight speed or the default of 20.
#[test]
fn outside_launch_a_throw_keeps_aces_numbers_whatever_the_strength() {
    for era in [EraId::Eor, EraId::Infiltration] {
        for strength in [10, 55, 400] {
            let mut h = thrower_ready(era, PLAYER, strength, 500, 2.0);
            let speed = creature_missile::get_projectile_speed(&mut h.w, PLAYER);
            let got = creature_missile::get_max_missile_range(&mut h.w, PLAYER);
            assert_eq!(speed, 20.0, "{era:?}");
            assert!(near(got, 40.8), "{era:?}: {got}");

            let weapon = h.w.objects.get_mut(BOW).unwrap();
            weapon.set_maximum_velocity(Some(24.9));
            let speed = creature_missile::get_projectile_speed(&mut h.w, PLAYER);
            let got = creature_missile::get_max_missile_range(&mut h.w, PLAYER);
            assert_eq!(speed, 24.9, "{era:?}");
            assert!(near(got, 63.3), "{era:?}: {got}");
        }
    }
}

/// Divergence: V515
/// A Launch bow keeps its own flight speed and reach, whatever the archer's Strength.
#[test]
fn a_launch_bow_ignores_strength() {
    for strength in [10, 400] {
        let mut h = H::new();
        h.w.era = EraId::Launch.rules();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.player(100.0, 110.0);
        h.monster(100.0, 100.0);
        h.arm_with_bow();
        set_strength(&mut h, MONSTER, strength);
        let speed = creature_missile::get_projectile_speed(&mut h.w, MONSTER);
        let got = creature_missile::get_max_missile_range(&mut h.w, MONSTER);
        assert_eq!(speed, 18.0);
        assert_eq!(got, BOW_REACH);
    }
}

/// `shooter`'s speed and reach with Use Fast Missiles off and then on, where it can have it.
fn speeds_and_reaches(h: &mut H, shooter: ObjectGuid) -> [(f32, f32); 2] {
    [false, true].map(|fast| {
        if shooter == PLAYER {
            player_character::set_character_option(
                &mut h.w,
                PLAYER,
                CharacterOption::UseFastMissiles,
                fast,
            );
        }
        (
            creature_missile::get_projectile_speed(&mut h.w, shooter),
            creature_missile::get_max_missile_range(&mut h.w, shooter),
        )
    })
}

fn bow_ready(era: EraId, shooter: ObjectGuid, distance: f32) -> H {
    let mut h = thrower_ready(era, shooter, 100, 15, distance);
    let bow = h.w.objects.get_mut(BOW).unwrap();
    bow.set_property(
        PropertyInt::DefaultCombatStyle,
        empyrean_entity::enums::CombatStyle::Bow.0,
    );
    bow.set_maximum_velocity(Some(20.0));
    h
}

/// Divergence: V516
/// On Launch a bow of 20 m/s shoots at 18, or 25 with Use Fast Missiles, and a throw takes the same
/// factors on the thrower's own speed. A monster has no such option and always goes slow.
#[test]
fn a_launch_missile_leaves_at_0_9_of_its_speed_or_1_25_with_use_fast_missiles() {
    let mut h = bow_ready(EraId::Launch, PLAYER, 10.0);
    let [slow, fast] = speeds_and_reaches(&mut h, PLAYER);
    assert_eq!((slow.0, fast.0), (18.0, 25.0));

    let mut h = bow_ready(EraId::Launch, MONSTER, 10.0);
    let [slow, other] = speeds_and_reaches(&mut h, MONSTER);
    assert_eq!((slow.0, other.0), (18.0, 18.0));

    let mut h = thrower_ready(EraId::Launch, PLAYER, 100, 15, 10.0);
    let throw = creature_missile::thrown_velocity(100, 15, true);
    let [slow, fast] = speeds_and_reaches(&mut h, PLAYER);
    #[allow(clippy::cast_possible_truncation)] // the speeds, narrowed as the server does
    let want = ((throw * 0.9) as f32, (throw * 1.25) as f32);
    assert_eq!((slow.0, fast.0), want);
}

/// Divergence: V516
/// At the end of retail and in February 2005 the same bow shoots at 20, or 24 with Use Fast
/// Missiles, as ACE has it.
#[test]
fn outside_launch_a_missile_keeps_aces_speeds() {
    for era in [EraId::Eor, EraId::Infiltration] {
        let mut h = bow_ready(era, PLAYER, 10.0);
        let [slow, fast] = speeds_and_reaches(&mut h, PLAYER);
        assert_eq!((slow.0, fast.0), (20.0, 24.0), "{era:?}");
        let mut h = bow_ready(era, MONSTER, 10.0);
        assert_eq!(speeds_and_reaches(&mut h, MONSTER)[0].0, 20.0, "{era:?}");
    }
}

/// Divergence: V516, V515
/// The speed factor moves no weapon's reach: a bow's stays 40.8 m and a throw's the thrower's own,
/// fast or slow, and a target just inside it can be shot at and one just outside it cannot.
#[test]
fn a_launch_bow_and_throw_reach_as_far_at_either_speed() {
    let bow = bow_ready(EraId::Launch, PLAYER, 10.0);
    let thrown = thrower_ready(EraId::Launch, PLAYER, 100, 15, 10.0);
    for (mut h, want) in [(bow, BOW_REACH), (thrown, reach(100, 15, true))] {
        let [slow, fast] = speeds_and_reaches(&mut h, PLAYER);
        assert_eq!((slow.1, fast.1), (want, want));
        for on in [false, true] {
            player_character::set_character_option(
                &mut h.w,
                PLAYER,
                CharacterOption::UseFastMissiles,
                on,
            );
            for (share, within) in [(0.99, true), (1.01, false)] {
                h.move_player(100.0, 110.0 - want * share);
                assert_eq!(
                    player_missile::target_in_range(&mut h.w, PLAYER, MONSTER),
                    within,
                    "{want} {on} {share}"
                );
            }
        }
    }
}

/// Divergence: V516
/// What lets a slow missile hit anything within reach: at 99% of a bow's or a throw's reach it has an
/// arc and flies, where a fixed launch speed of 0.9 of the weapon's has none past 81%.
#[test]
fn a_launch_shot_at_99_percent_of_reach_has_an_arc_at_the_slow_speed() {
    #[allow(clippy::cast_possible_truncation)] // the speed, narrowed as the server does
    let cases = [
        (bow_ready(EraId::Launch, PLAYER, BOW_REACH * 0.99), 18.0f32),
        (
            thrower_ready(EraId::Launch, PLAYER, 100, 15, reach(100, 15, true) * 0.99),
            (creature_missile::thrown_velocity(100, 15, true) * 0.9) as f32,
        ),
    ];
    for (mut h, want_speed) in cases {
        player_melee::set_attack_height(&mut h.w, PLAYER, Some(AttackHeight::Medium));
        let speed = creature_missile::get_projectile_speed(&mut h.w, PLAYER);
        assert_eq!(speed, want_speed);
        let (velocity, _, _) = creature_missile::calculate_projectile_velocity(
            &mut h.w,
            PLAYER,
            Vector3::ZERO,
            MONSTER,
            speed,
        );
        assert!(velocity.length() > speed, "{velocity:?}");
        let (from, to) = (h.pos(PLAYER).pos(), h.pos(MONSTER).pos());
        let fixed = trajectory::solve_ballistic_arc(from, speed, to, 9.8);
        assert_eq!(fixed.num, 0, "a fixed launch speed has no arc this far");
    }
}

/// Divergence: V516
/// A Launch arc covers the straight line at the missile's speed and lands on the target.
#[test]
fn a_launch_arc_lands_on_a_still_target_in_distance_over_speed() {
    let (from, to) = (Vector3::new(1.0, 2.0, 3.0), Vector3::new(31.0, 42.0, 5.0));
    let (velocity, time) = creature_missile::missile_flight_arc(from, to, 18.0, None, 9.8);
    let want = (to - from).length() / 18.0;
    assert!((time - want).abs() < 1e-5, "{time} against {want}");
    let landed = from + velocity * time + Vector3::new(0.0, 0.0, -4.9 * time * time);
    assert!((landed - to).length() < 1e-3, "{landed:?}");
}

/// Divergence: V516
/// With a lead, the missile covers the ground at its speed and lands where the target has got to.
#[test]
fn a_launch_arc_lands_where_a_moving_target_will_be() {
    let (from, to) = (Vector3::ZERO, Vector3::new(0.0, 30.0, 0.0));
    let walking = Vector3::new(4.0, 0.0, 0.0);
    let (velocity, time) = creature_missile::missile_flight_arc(from, to, 18.0, Some(walking), 9.8);
    let there = to + walking * time;
    let landed = velocity * time + Vector3::new(0.0, 0.0, -4.9 * time * time);
    assert!(
        (landed - there).length() < 1e-3,
        "{landed:?} against {there:?}"
    );
    let ground = velocity.x.hypot(velocity.y);
    assert!((ground - 18.0).abs() < 1e-3, "{ground}");
}

/// Divergence: V516
/// A target running away faster than the missile cannot be caught, and the missile flies at where it
/// is now. Nothing comes out of the arc that is not a number.
#[test]
fn a_launch_arc_at_a_target_it_cannot_catch_flies_at_where_it_is() {
    let (from, to) = (Vector3::ZERO, Vector3::new(0.0, 30.0, 0.0));
    let still = creature_missile::missile_flight_arc(from, to, 5.0, None, 9.8);
    for fleeing in [Vector3::new(0.0, 12.0, 0.0), Vector3::new(0.0, 5.0, 0.0)] {
        let got = creature_missile::missile_flight_arc(from, to, 5.0, Some(fleeing), 9.8);
        assert_eq!(got, still, "{fleeing:?}");
    }
    assert_eq!(
        creature_missile::missile_flight_arc(to, to, 5.0, None, 9.8),
        (Vector3::ZERO, 0.0)
    );
}

/// Divergence: V516
/// Who leads a moving target stays as it was: a player only with Lead Missile Targets on, a monster
/// always.
#[test]
fn a_launch_player_leads_a_moving_target_only_with_the_option_and_a_monster_always() {
    let aim = |h: &mut H, shooter: ObjectGuid, target: ObjectGuid| {
        let from = h.pos(shooter).pos();
        let to = h.pos(target).pos();
        let body = phys_ext::physics_obj(&h.w, target).expect("a body");
        h.w.physics.get_mut(body).expect("a body").cached_velocity = Vec3::new(4.0, 0.0, 0.0);
        creature_missile::get_projectile_velocity(
            &h.w,
            shooter,
            target,
            from,
            Vector3::UNIT_Y,
            to,
            18.0,
            true,
        )
        .0
    };
    let mut h = bow_ready(EraId::Launch, PLAYER, 20.0);
    for (lead, leads) in [(false, false), (true, true)] {
        player_character::set_character_option(
            &mut h.w,
            PLAYER,
            CharacterOption::LeadMissileTargets,
            lead,
        );
        let velocity = aim(&mut h, PLAYER, MONSTER);
        assert_eq!(velocity.x > 1.0, leads, "{velocity:?}");
    }
    let mut h = bow_ready(EraId::Launch, MONSTER, 20.0);
    let velocity = aim(&mut h, MONSTER, PLAYER);
    assert!(velocity.x > 1.0, "{velocity:?}");
}

/// Divergence: V-shots-lead-along-the-ground
/// A creature lifted onto a step rose its height within one physics step. An arrow leads it by its
/// way along the ground it stands on, so it is aimed as at one that ran up without a step; on a
/// slope it leads up the slope, and in the air by the whole velocity.
#[test]
fn an_arrow_at_a_creature_that_has_just_climbed_a_step_is_not_aimed_over_its_head() {
    let down_the_slope = 4.0 / 3.0;
    let aim = |era, velocity: Vec3, ground: Option<Vec3>| {
        let mut h = bow_ready(era, PLAYER, 10.0);
        player_melee::set_attack_height(&mut h.w, PLAYER, Some(AttackHeight::Medium));
        player_character::set_character_option(
            &mut h.w,
            PLAYER,
            CharacterOption::LeadMissileTargets,
            true,
        );
        let body = phys_ext::physics_obj(&h.w, MONSTER).expect("a body");
        let o = h.w.physics.get_mut(body).expect("a body");
        o.cached_velocity = velocity;
        o.transient_state.set_contact(ground.is_some());
        if let Some(normal) = ground {
            o.contact_plane.normal = normal;
        }
        creature_missile::get_aim_velocity(&mut h.w, PLAYER, MONSTER, 20.0)
    };
    let level = Vec3::new(0.0, 0.0, 1.0);
    // rises 1 m for every 3 m north
    let slope = Vec3::new(0.0, -0.316_227_77, 0.948_683_3);
    let toward = |z| Vec3::new(0.0, -4.0, z);
    for era in [EraId::Eor, EraId::Launch] {
        let ran = aim(era, toward(0.0), Some(level));
        assert_eq!(aim(era, toward(3.5), Some(level)), ran, "{era:?}: a step");
        let falling = aim(era, toward(3.5), None);
        assert!(falling.z > ran.z + 1.0, "{era:?}: {falling:?} {ran:?}");
        let down = aim(era, toward(3.5), Some(slope));
        let want = aim(era, toward(-down_the_slope), None);
        assert!((down - want).length() < 1e-3, "{era:?}: {down:?} {want:?}");
    }
}

/// Divergence: V516
/// A Launch monster whose target stepped past the weapon's reach does not shoot; at 90% of it, where
/// a fixed launch speed of 0.9 of the weapon's has no arc, it does.
#[test]
fn a_launch_monster_shoots_at_90_percent_of_reach_and_not_past_it() {
    for (share, shoots) in [(0.9, true), (1.1, false)] {
        let mut h = bow_monster_ready();
        h.w.era = EraId::Launch.rules();
        h.move_player(100.0 + BOW_REACH * share, 100.0);
        combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
        monster_missile::launch_missile(&mut h.w, MONSTER);
        let flew = h.run_until(5.0, |h| flying(h, MONSTER).is_some());
        assert_eq!(flew, shoots, "{share}");
    }
}

/// What `source` has in flight.
fn flying(h: &H, source: ObjectGuid) -> Option<ProjectileLinks> {
    let l =
        h.w.landblock_manager
            .landblocks
            .get(lb_id())
            .expect("the landblock");
    l.get_all_world_objects_for_diagnostics()
        .into_iter()
        .find_map(|g| {
            h.w.objects
                .get(g)
                .and_then(|o| o.projectile)
                .filter(|p| p.source == Some(source))
        })
}

fn stamina_of(h: &H, g: ObjectGuid) -> u32 {
    let o = h.o(g);
    o.stamina().current(o)
}

fn set_stamina(h: &mut H, g: ObjectGuid, value: u32) {
    let o = h.w.objects.get_mut(g).unwrap();
    let vital = o.stamina();
    vital.set_current(o, value);
    assert_eq!(stamina_of(h, g), value);
}

/// Everything a throw needs but the throw: a Launch character of 200 stamina, in missile combat, at
/// the bar's middle, with the target 5 m away and a stack to throw from.
fn player_about_to_throw(era: EraId, burden: i32) -> H {
    let mut h = thrower_ready(era, PLAYER, 100, burden, 5.0);
    player_melee::set_attack_height(&mut h.w, PLAYER, Some(AttackHeight::Medium));
    let o = h.w.objects.get_mut(PLAYER).unwrap();
    let vitals = o
        .biota
        .properties_attribute_2nd
        .get_or_insert_with(DotNetDict::new);
    vitals.insert(
        PropertyAttribute2nd::MaxStamina,
        PropertiesAttribute2nd {
            init_level: 200,
            current_level: 200,
            ..PropertiesAttribute2nd::default()
        },
    );
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_stack_size_prop(Some(50));
    creature_combat::set_combat_mode_field(&mut h.w, PLAYER, CombatMode::Missile);
    player_missile::fields_mut(&mut h.w, PLAYER).missile_target = Some(MONSTER);
    player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.5);
    h
}

/// The same character, its weapon a launcher of this style and skill with the arrows to shoot.
fn player_about_to_shoot(era: EraId, style: CombatStyle, skill: Skill) -> H {
    let mut h = player_about_to_throw(era, 15);
    make_it_a_launcher(&mut h, style, skill);
    h
}

fn make_it_a_launcher(h: &mut H, style: CombatStyle, skill: Skill) {
    let weapon = h.w.objects.get_mut(BOW).unwrap();
    weapon.set_property(PropertyInt::DefaultCombatStyle, style.0);
    weapon.set_property(PropertyInt::WeaponSkill, skill.0);
    weapon.set_maximum_velocity(Some(20.0));
    weapon.set_stack_size_prop(None);
}

fn player_throws(h: &mut H) {
    player_fires(h, MotionStance::ThrownWeaponCombat);
}

fn player_fires(h: &mut H, stance: MotionStance) {
    start_capture();
    let sequence =
        empyrean_world::world_objects::player_combat::fields(&h.w, PLAYER).attack_sequence;
    player_missile::launch_missile(&mut h.w, PLAYER, MONSTER, sequence, stance, false);
    assert!(h.run_until(5.0, |h| flying(h, PLAYER).is_some()), "fired");
}

/// The weenie errors the player was sent since `player_throws` began.
fn errors_sent() -> Vec<i32> {
    take_sent()
        .into_iter()
        .filter_map(|(_, _, b)| {
            let word = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            (word(0) == GameMessageOpcode::GameEvent.0 && word(12) == GameEventType::WeenieError.0)
                .then(|| word(16).cast_signed())
        })
        .collect()
}

/// Divergence: V517
/// A throw costs one item's burden over 140, rounded, and never less than 1: a dart 1, a rock of 500
/// burden 4.
#[test]
fn a_throw_costs_its_burden_over_140_rounded_and_at_least_1() {
    use creature_missile::thrown_stamina_cost as cost;
    for (burden, want) in [
        (0, 1),
        (15, 1),
        (140, 1),
        (209, 1),
        (210, 2),
        (350, 3),
        (500, 4),
        (1400, 10),
    ] {
        assert_eq!(cost(burden, None, 0.5), want, "{burden}");
    }
}

/// Divergence: V517
/// A shield adds its burden over 900 in the bar's first third, over 600 in its second and over 300
/// in the last.
#[test]
fn a_shield_adds_its_burden_over_900_600_or_300_by_the_third_of_the_bar() {
    use creature_missile::thrown_stamina_cost as cost;
    for (power, want) in [
        (0.0, 2),
        (0.329, 2),
        (0.33, 3),
        (0.659, 3),
        (0.66, 6),
        (1.0, 6),
    ] {
        assert_eq!(cost(0, Some(1800), power), want, "{power}");
    }
    assert_eq!(cost(280, Some(1800), 1.0), 8);
    assert_eq!(cost(0, Some(1349), 0.0), 1);
    assert_eq!(cost(0, Some(1350), 0.0), 2);
}

/// Divergence: V517
/// The burden is one item's, not the stack's, and what has no per-item burden pays the least, however
/// heavy it is.
#[test]
fn a_launch_throw_pays_for_one_item_whatever_the_stack_weighs() {
    let mut h = thrower_ready(EraId::Launch, PLAYER, 100, 500, 10.0);
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_encumbrance_val(Some(5000));
    let cost = creature_missile::missile_stamina_cost_of;
    assert_eq!(cost(&h.w, PLAYER, BOW, 0.5), Some(4));
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_stack_unit_encumbrance(None);
    assert_eq!(cost(&h.w, PLAYER, BOW, 0.5), Some(1));
}

/// The launchers a Launch shooter may hold, and what each shot costs: a bow is known by its skill.
const LAUNCHER_COSTS: [(CombatStyle, Skill, i32); 4] = [
    (CombatStyle::Bow, Skill::Bow, 2),
    (CombatStyle::Crossbow, Skill::Crossbow, 3),
    (CombatStyle::Atlatl, Skill::ThrownWeapon, 3),
    (CombatStyle::Bow, Skill::MissileWeapons, 3),
];

/// Divergence: V517
/// On Launch a shot from a bow costs 2 and from a crossbow or atlatl 3, wherever the bar stood and
/// whatever the launcher weighs. A bow is a weapon of the Bow skill.
#[test]
fn a_launch_bow_shot_costs_2_and_a_crossbow_or_atlatl_shot_3() {
    for (style, skill, want) in LAUNCHER_COSTS {
        let mut h = bow_ready(EraId::Launch, PLAYER, 10.0);
        make_it_a_launcher(&mut h, style, skill);
        h.w.objects
            .get_mut(BOW)
            .unwrap()
            .set_encumbrance_val(Some(1300));
        for bar in [0.0, 0.5, 1.0] {
            let cost = creature_missile::missile_stamina_cost_of(&h.w, PLAYER, BOW, bar);
            assert_eq!(cost, Some(want), "{style:?} {skill:?} {bar}");
        }
    }
}

/// Divergence: V517
/// A Launch player pays its launcher's cost and no more, however heavy the launcher and high the bar
/// that would cost it more by burden, and is told nothing.
#[test]
fn a_launch_players_shot_takes_its_launchers_cost_from_stamina() {
    for (style, skill, want) in LAUNCHER_COSTS {
        let mut h = player_about_to_shoot(EraId::Launch, style, skill);
        h.w.objects
            .get_mut(BOW)
            .unwrap()
            .set_encumbrance_val(Some(1300));
        player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.9);
        player_fires(&mut h, MotionStance::BowCombat);
        assert_eq!(
            stamina_of(&h, PLAYER),
            200 - want.cast_unsigned(),
            "{skill:?}"
        );
        assert!(!flying(&h, PLAYER).unwrap().short_of_stamina);
        assert_eq!(errors_sent(), Vec::<i32>::new());
    }
}

/// Divergence: V517
/// A Launch player with less than the shot costs still shoots: what it has is gone, it is told it is
/// too tired, and the arrow is marked to arrive at half skill. Exactly the cost is enough.
#[test]
fn a_launch_player_short_of_stamina_for_a_shot_still_shoots_and_is_told_so() {
    for (skill, stamina, short) in [
        (Skill::Bow, 1, true),
        (Skill::Bow, 2, false),
        (Skill::Crossbow, 2, true),
        (Skill::Crossbow, 3, false),
    ] {
        let mut h = player_about_to_shoot(EraId::Launch, CombatStyle::Bow, skill);
        set_stamina(&mut h, PLAYER, stamina);
        player_fires(&mut h, MotionStance::BowCombat);
        assert_eq!(stamina_of(&h, PLAYER), 0, "{skill:?} {stamina}");
        assert_eq!(flying(&h, PLAYER).unwrap().short_of_stamina, short);
        let told: &[i32] = if short {
            &[WeenieError::YouAreTooTiredToDoThat.0]
        } else {
            &[]
        };
        assert_eq!(errors_sent(), told, "{skill:?} {stamina}");
    }
}

/// A bow monster on a Launch world, its bow of this skill and `stamina` of its 200.
fn launch_bow_monster(skill: Skill, stamina: u32) -> H {
    let mut h = bow_monster_ready();
    h.w.era = EraId::Launch.rules();
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_property(PropertyInt::WeaponSkill, skill.0);
    give_stamina(&mut h, MONSTER, stamina);
    // a practiced shooter, whose shots do not go wild (V518)
    skilled(&mut h, MONSTER, 300);
    h
}

fn give_stamina(h: &mut H, creature: ObjectGuid, stamina: u32) {
    let o = h.w.objects.get_mut(creature).unwrap();
    o.biota
        .properties_attribute_2nd
        .get_or_insert_with(DotNetDict::new)
        .insert(
            PropertyAttribute2nd::MaxStamina,
            PropertiesAttribute2nd {
                init_level: 200,
                current_level: stamina,
                ..PropertiesAttribute2nd::default()
            },
        );
}

/// Divergence: V517
/// A Launch monster pays for a shot as a player does, 2 for a bow and 3 for a crossbow, and shoots
/// when it cannot pay, short of stamina.
#[test]
fn a_launch_monsters_shot_takes_its_launchers_cost_and_flies_when_it_cannot_pay() {
    for (skill, stamina, left, short) in [
        (Skill::Bow, 100, 98, false),
        (Skill::Crossbow, 100, 97, false),
        (Skill::Bow, 1, 0, true),
        (Skill::Crossbow, 3, 0, false),
    ] {
        let mut h = launch_bow_monster(skill, stamina);
        combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
        monster_missile::launch_missile(&mut h.w, MONSTER);
        assert!(h.run_until(5.0, |h| flying(h, MONSTER).is_some()), "shot");
        assert_eq!(stamina_of(&h, MONSTER), left, "{skill:?} {stamina}");
        assert_eq!(flying(&h, MONSTER).unwrap().short_of_stamina, short);
    }
}

/// Divergence: V517
/// At the end of retail and in February 2005 a bow shot pays ACE's cost, by what is held and the
/// bar, and a monster's costs nothing.
#[test]
fn outside_launch_a_shot_pays_aces_stamina_and_a_monsters_nothing() {
    for era in [EraId::Eor, EraId::Infiltration] {
        let mut h = player_about_to_shoot(era, CombatStyle::Bow, Skill::Bow);
        h.w.objects
            .get_mut(BOW)
            .unwrap()
            .set_encumbrance_val(Some(1300));
        player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.9);
        let want = empyrean_world::world_objects::player_combat::get_attack_stamina(
            &h.w,
            PLAYER,
            player_missile::get_accuracy_range(&h.w, PLAYER),
        );
        assert!(want > 3, "{era:?}: {want}");
        assert_eq!(
            creature_missile::missile_stamina_cost_of(&h.w, PLAYER, BOW, 0.9),
            None,
            "{era:?}"
        );
        player_fires(&mut h, MotionStance::BowCombat);
        assert_eq!(
            stamina_of(&h, PLAYER),
            200 - want.cast_unsigned(),
            "{era:?}"
        );
        assert!(!flying(&h, PLAYER).unwrap().short_of_stamina);

        let mut h = launch_bow_monster(Skill::Bow, 1);
        h.w.era = era.rules();
        combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
        monster_missile::launch_missile(&mut h.w, MONSTER);
        assert!(h.run_until(5.0, |h| flying(h, MONSTER).is_some()), "shot");
        assert_eq!(stamina_of(&h, MONSTER), 1, "{era:?}");
        assert!(!flying(&h, MONSTER).unwrap().short_of_stamina);
    }
}

/// Divergence: V517
/// A Launch player pays what the throw costs and is told nothing.
#[test]
fn a_launch_players_throw_takes_its_cost_from_stamina() {
    for (burden, want) in [(15, 199), (500, 196)] {
        let mut h = player_about_to_throw(EraId::Launch, burden);
        player_throws(&mut h);
        assert_eq!(stamina_of(&h, PLAYER), want, "{burden}");
        assert!(!flying(&h, PLAYER).unwrap().short_of_stamina);
        assert_eq!(errors_sent(), Vec::<i32>::new());
    }
}

/// Divergence: V517
/// Exactly the cost is enough: stamina reaches 0 and the throw is not short.
#[test]
fn a_launch_player_with_exactly_the_cost_is_not_short_of_stamina() {
    let mut h = player_about_to_throw(EraId::Launch, 500);
    set_stamina(&mut h, PLAYER, 4);
    player_throws(&mut h);
    assert_eq!(stamina_of(&h, PLAYER), 0);
    assert!(!flying(&h, PLAYER).unwrap().short_of_stamina);
    assert_eq!(errors_sent(), Vec::<i32>::new());
}

/// Divergence: V517
/// A Launch player without the stamina still throws: what it has is gone, it is told it is too tired,
/// and the throw is marked to arrive at half skill.
#[test]
fn a_launch_player_short_of_stamina_still_throws_and_is_told_so() {
    let mut h = player_about_to_throw(EraId::Launch, 500);
    set_stamina(&mut h, PLAYER, 3);
    player_throws(&mut h);
    assert_eq!(stamina_of(&h, PLAYER), 0);
    assert!(flying(&h, PLAYER).unwrap().short_of_stamina);
    assert_eq!(errors_sent(), [WeenieError::YouAreTooTiredToDoThat.0]);
}

/// Divergence: V517
/// A Launch monster pays for its throw as a player does, and throws when it cannot.
#[test]
fn a_launch_monsters_throw_takes_its_cost_and_flies_when_it_cannot_pay() {
    for (stamina, left, short) in [(100, 96, false), (3, 0, true)] {
        let mut h = bow_monster_ready();
        h.w.era = EraId::Launch.rules();
        make_it_thrown(&mut h, 500);
        set_strength(&mut h, MONSTER, 60);
        let o = h.w.objects.get_mut(MONSTER).unwrap();
        o.biota
            .properties_attribute_2nd
            .get_or_insert_with(DotNetDict::new)
            .insert(
                PropertyAttribute2nd::MaxStamina,
                PropertiesAttribute2nd {
                    init_level: 200,
                    current_level: stamina,
                    ..PropertiesAttribute2nd::default()
                },
            );
        combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
        monster_missile::launch_missile(&mut h.w, MONSTER);
        assert!(h.run_until(5.0, |h| flying(h, MONSTER).is_some()), "thrown");
        assert_eq!(stamina_of(&h, MONSTER), left);
        assert_eq!(flying(&h, MONSTER).unwrap().short_of_stamina, short);
    }
}

/// Divergence: V517
/// At the end of retail and in February 2005 a throw pays ACE's cost, by what is held and the bar,
/// and nothing is marked.
#[test]
fn outside_launch_a_throw_pays_aces_stamina_and_arrives_with_all_its_skill() {
    for era in [EraId::Eor, EraId::Infiltration] {
        let mut h = player_about_to_throw(era, 500);
        h.w.objects
            .get_mut(BOW)
            .unwrap()
            .set_encumbrance_val(Some(1300));
        player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.9);
        let want = empyrean_world::world_objects::player_combat::get_attack_stamina(
            &h.w,
            PLAYER,
            player_missile::get_accuracy_range(&h.w, PLAYER),
        );
        assert!(want > 1, "{era:?}: {want}");
        assert_eq!(
            creature_missile::missile_stamina_cost_of(&h.w, PLAYER, BOW, 0.9),
            None,
            "{era:?}"
        );
        player_throws(&mut h);
        assert_eq!(
            stamina_of(&h, PLAYER),
            200 - want.cast_unsigned(),
            "{era:?}"
        );
        assert!(!flying(&h, PLAYER).unwrap().short_of_stamina);
        assert_eq!(errors_sent(), Vec::<i32>::new());
    }
}

/// Divergence: V517
/// A throw its thrower was short for has half the thrower's skill behind it, whatever the bar gave:
/// a player at a modifier of 1.5 lands at a third of its skill at that bar, a monster at half.
#[test]
fn a_throw_short_of_stamina_arrives_with_half_its_throwers_skill() {
    for (shooter, target, bar, keeps) in [
        (PLAYER, MONSTER, 0.9, 1.0 / 3.0),
        (PLAYER, MONSTER, 0.4, 0.5),
        (MONSTER, PLAYER, 0.0, 0.5),
    ] {
        let mut h = thrower_ready(EraId::Launch, shooter, 100, 15, 10.0);
        let o = h.w.objects.get_mut(shooter).unwrap();
        let skills = o.biota.properties_skill.get_or_insert_with(DotNetDict::new);
        for skill in [Skill::Bow, Skill::MissileWeapons] {
            skills.insert(
                skill,
                PropertiesSkill {
                    init_level: 300,
                    sac: SkillAdvancementClass::Trained,
                    ..PropertiesSkill::default()
                },
            );
        }
        h.w.objects
            .get_mut(BOW)
            .unwrap()
            .set_property(PropertyInt::WeaponSkill, Skill::MissileWeapons.0);
        if shooter == PLAYER {
            player_missile::set_accuracy_level(&mut h.w, PLAYER, bar);
        }
        combat::set_attack_target(&mut h.w, shooter, Some(target));
        let origin = h.pos(shooter).pos();
        let thrown = creature_missile::launch_projectile(
            &mut h.w,
            shooter,
            Some(BOW),
            ARROWS,
            target,
            origin + Vector3::new(0.0, 1.0, 1.0),
            empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
            Vector3::new(0.0, 10.0, 5.0),
        );
        let skill = |h: &mut H, source| {
            DamageEvent::calculate_damage(&mut h.w, shooter, target, source, None, None)
                .effective_attack_skill
        };
        let base = skill(&mut h, None);
        assert!(base > 0);
        creature_missile::mark_short_of_stamina(&mut h.w, thrown);
        // At 10 m of about 40 the long-range penalty is nothing to speak of.
        let got = skill(&mut h, thrown);
        let want = f64::from(base) * keeps;
        assert!((f64::from(got) - want).abs() <= 2.0, "{got} of {base}");
    }
}

/// A drained caster that can roll anything but its spell spends the refused cast and rolls again,
/// so it soon draws melee, closes in and fights. Nothing roots it.
#[test]
fn a_drained_caster_whose_spell_is_not_certain_closes_in_and_fights() {
    let mut h = drained_caster(2.5);
    let start = h.distance();
    assert!(start > 10.0, "starts well out of melee range: {start}");
    assert!(
        h.run_until(20.0, |h| h.distance() <= nav::MAX_MELEE_RANGE),
        "closed to melee range, at {}",
        h.distance()
    );
    assert!(
        h.run_until(10.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
            > 0.0),
        "and attacked"
    );
}

/// ACE's `MagicAttack` returns on an unpaid cast and `Attack` resets the attack, so a caster whose
/// only spell always rolls chooses the spell again each tick: without mana it stands where it is and
/// neither casts nor closes in.
#[test]
fn a_drained_caster_whose_only_spell_always_rolls_stands_where_it_is() {
    let mut h = drained_caster(3.0);
    let start = h.pos(MONSTER);
    h.run(20.0);
    let moved = h.pos(MONSTER).distance_to(&start);
    assert!(moved < 0.5, "stood where it was, moved {moved} m");
    assert!(
        combat::fields(&h.w, MONSTER).prev_attack_time <= 0.0,
        "and never cast"
    );

    // it was awake and choosing the spell all along: with mana it casts at once
    let o = h.w.objects.get_mut(MONSTER).unwrap();
    let mana = o
        .biota
        .properties_attribute_2nd
        .as_mut()
        .unwrap()
        .get_mut(&PropertyAttribute2nd::MaxMana)
        .unwrap();
    mana.init_level = 100;
    mana.current_level = 100;
    assert!(
        h.run_until(5.0, |h| combat::fields(&h.w, MONSTER).prev_attack_time
            > 0.0),
        "cast once it had the mana"
    );
}

mod player_awareness {
    use crate::support::player_world::*;

    /// `Player.CheckMonsters`: an idle monster 10 m away (inside its awareness range) is alerted, and
    /// targets the player (`AlertMonster`: `AttackTarget = this; WakeUp()`).
    #[test]
    fn check_monsters_alerts_an_idle_monster_in_range() {
        let mut h = H::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.monster(100.0, 100.0);
        h.run(1.0);
        h.player(100.0, 110.0);
        h.run(1.0);
        assert!(
            !monster_awareness::is_awake(&h.w, MONSTER),
            "nobody alerted it yet"
        );

        player_monster::check_monsters(&mut h.w, PLAYER);
        assert!(monster_awareness::is_awake(&h.w, MONSTER));
        assert_eq!(monster_combat::attack_target(&h.w, MONSTER), Some(PLAYER));
    }

    /// `Player.CheckMonsters` does nothing while the player is teleporting (or not attackable).
    #[test]
    fn check_monsters_does_nothing_while_teleporting() {
        let mut h = H::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.monster(100.0, 100.0);
        h.run(1.0);
        h.player(100.0, 110.0);
        h.run(1.0);
        h.w.objects
            .get_mut(PLAYER)
            .unwrap()
            .wo
            .world_object
            .teleporting = true;
        player_monster::check_monsters(&mut h.w, PLAYER);
        assert!(!monster_awareness::is_awake(&h.w, MONSTER));
    }

    /// A player with no body, which no place took as it entered the world, wakes no monster when
    /// its login completes, rather than failing on the missing body.
    /// Divergence: V592
    #[test]
    fn check_monsters_by_a_player_with_no_body_wakes_nothing() {
        let mut h = H::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.monster(100.0, 100.0);
        h.run(1.0);
        h.player(100.0, 110.0);
        h.run(1.0);
        h.w.objects.get_mut(PLAYER).unwrap().phys = None;
        player_monster::check_monsters(&mut h.w, PLAYER);
        assert!(!monster_awareness::is_awake(&h.w, MONSTER));
    }

    /// `Player.OnAttackMonster`: a monster that is not awake wakes and targets the attacker; one with
    /// `Tolerance.NoAttack` (`PlayerCombatPet_RetaliateExclude`) stays put. A null monster is ignored.
    #[test]
    fn on_attack_monster_wakes_the_monster_unless_it_never_attacks() {
        let mut h = H::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.monster(100.0, 100.0);
        h.player(100.0, 150.0);
        h.run(0.5);

        h.w.objects
            .get_mut(MONSTER)
            .unwrap()
            .set_property(PropertyInt::Tolerance, Tolerance::NoAttack.0);
        player_monster::on_attack_monster(&mut h.w, PLAYER, Some(MONSTER));
        assert!(
            !monster_awareness::is_awake(&h.w, MONSTER),
            "Tolerance.NoAttack"
        );

        h.w.objects
            .get_mut(MONSTER)
            .unwrap()
            .remove_property(PropertyInt::Tolerance);
        player_monster::on_attack_monster(&mut h.w, PLAYER, None);
        assert!(!monster_awareness::is_awake(&h.w, MONSTER));
        player_monster::on_attack_monster(&mut h.w, PLAYER, Some(MONSTER));
        assert!(monster_awareness::is_awake(&h.w, MONSTER));
        assert_eq!(monster_combat::attack_target(&h.w, MONSTER), Some(PLAYER));
    }
}

mod nearby_players {
    use crate::support::navigation_world::*;

    /// `WorldObject.NotifyPlayers` for a monster checks its targets (`Creature.CheckTargets`): 0.75 s
    /// later the player beside it alerts it. The monster enters first (its landblock's own
    /// `NotifyPlayers` finds no one), then the player arrives, then the call. (`content::quests::kill_tasks_and_portals`
    /// covers the landblock's own call.)
    #[test]
    fn notify_players_makes_a_monster_check_its_targets() {
        let mut h = H::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.monster(100.0, 100.0);
        h.run(1.0);
        h.player(100.0, 110.0);
        h.run(1.0);
        assert!(
            !monster_awareness::is_awake(&h.w, MONSTER),
            "nobody checked the targets yet"
        );
        empyrean_world::world_objects::world_object_networking::notify_players(&mut h.w, MONSTER);
        assert!(
            h.run_until(1.0, |h| monster_awareness::is_awake(&h.w, MONSTER)),
            "alerted by NotifyPlayers' CheckTargets"
        );

        // `IsVisibleTarget` reads the monster's VisibleTargets (a player's is not maintained)
        assert!(wo::is_visible_target(&h.w, MONSTER, PLAYER));
        assert!(!wo::is_visible_target(&h.w, PLAYER, MONSTER));
    }
}

mod entering_awareness {
    use crate::support::quest_world::*;

    /// `Landblock.AddWorldObjectInternal`'s `wo.NotifyPlayers()`: a monster that enters beside a player
    /// checks its targets by itself and is alerted 0.75 s later (no direct `CheckTargets` call).
    #[test]
    fn a_monster_entering_beside_a_player_notices_it_on_its_own() {
        let mut h = Arena::new();
        lm::get_landblock(&mut h.w, lb_id(), false, false);
        h.player(100.0, 110.0);
        h.monster(100.0, 100.0);
        assert!(!monster_awareness::is_awake(&h.w, MONSTER));
        h.run(0.5);
        assert!(
            !monster_awareness::is_awake(&h.w, MONSTER),
            "CheckTargets_Inner waits 0.75 s"
        );
        assert!(
            h.run_until(1.0, |h| monster_awareness::is_awake(&h.w, MONSTER)),
            "alerted through NotifyPlayers"
        );
    }
}

// ------------------------------------------------------------------------------- wild missiles

/// `shooter` aims a bow at `target`, `share` of its reach away, on `era`, with `skill` in the bow's
/// skill.
fn aimed(era: EraId, shooter: ObjectGuid, target: ObjectGuid, share: f32, skill: u32) -> H {
    let mut h = H::new();
    h.w.era = era.rules();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    let far = 100.0 + BOW_REACH * share;
    if shooter == MONSTER {
        h.player(100.0, far);
        h.monster(100.0, 100.0);
    } else {
        h.player(100.0, 100.0);
        h.monster(100.0, far);
    }
    h.arm_with_bow_as(shooter);
    skilled(&mut h, shooter, skill);
    h.w.objects
        .get_mut(BOW)
        .unwrap()
        .set_property(PropertyInt::WeaponSkill, Skill::MissileWeapons.0);
    if shooter == PLAYER {
        player_missile::set_accuracy_level(&mut h.w, PLAYER, 0.4);
    }
    combat::set_attack_target(&mut h.w, shooter, Some(target));
    h
}

/// `who` has `level` in every missile skill.
fn skilled(h: &mut H, who: ObjectGuid, level: u32) {
    let o = h.w.objects.get_mut(who).unwrap();
    let skills = o.biota.properties_skill.get_or_insert_with(DotNetDict::new);
    for s in [
        Skill::Bow,
        Skill::Crossbow,
        Skill::ThrownWeapon,
        Skill::MissileWeapons,
    ] {
        skills.insert(
            s,
            PropertiesSkill {
                init_level: level,
                sac: SkillAdvancementClass::Trained,
                ..PropertiesSkill::default()
            },
        );
    }
}

/// The aim the wild-missile tests start from: 10 m/s along +y, rising at 5.
const AIM: Vector3 = Vector3::new(0.0, 10.0, 5.0);

/// `shooter` looses `shots` at `target` on `h`'s world, from seed 7: the velocities that went wild.
fn wild_shots(h: &mut H, shooter: ObjectGuid, target: ObjectGuid, shots: usize) -> Vec<Vector3> {
    ThreadSafeRandom::seed(7);
    (0..shots)
        .map(|_| {
            creature_missile::scatter_if_wild(&mut h.w, shooter, Some(BOW), target, false, AIM)
        })
        .filter(|v| *v != AIM)
        .collect()
}

/// The missile `source` has in flight.
fn arrow_of(h: &H, source: ObjectGuid) -> ObjectGuid {
    h.w.landblock_manager
        .landblocks
        .get(lb_id())
        .expect("the landblock")
        .get_all_world_objects_for_diagnostics()
        .into_iter()
        .find(|&g| {
            h.w.objects
                .get(g)
                .and_then(|o| o.projectile)
                .is_some_and(|p| p.source == Some(source))
        })
        .expect("a missile in flight")
}

/// How far, in degrees, `source`'s missile in flight heads off the line to `target`, along the
/// ground.
fn off_line(h: &H, source: ObjectGuid, target: ObjectGuid) -> f32 {
    let arrow = arrow_of(h, source);
    let v = phys_ext::physics_obj(&h.w, arrow)
        .map(|ph| phys_ext::velocity(&h.w, ph))
        .expect("a body");
    let (from, to) = (h.pos(source).pos(), h.pos(target).pos());
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    (v.x * dy - v.y * dx)
        .atan2(v.x * dx + v.y * dy)
        .to_degrees()
        .abs()
}

/// Divergence: V518
/// The chance a shot goes wild: half with no skill behind it, about one in eight at 25, about one in
/// a hundred at 55, and next to none at 100.
#[test]
fn a_shot_goes_wild_by_the_skill_behind_it() {
    use creature_missile::scatter_chance as chance;
    assert_eq!(chance(0.0), 0.5);
    assert_eq!(chance(-10.0), 0.5);
    assert!(
        (chance(25.0) - 0.119_202_9).abs() < 1e-6,
        "{}",
        chance(25.0)
    );
    assert!(
        (chance(55.0) - 0.012_128_4).abs() < 1e-6,
        "{}",
        chance(55.0)
    );
    assert!(chance(100.0) < 0.000_34, "{}", chance(100.0));
}

/// Divergence: V518
/// A wild shot turns about the vertical, keeping its speed along the ground, and its rise is scaled.
#[test]
fn a_wild_shot_turns_aside_at_its_ground_speed_and_rises_by_its_loft() {
    let v = creature_missile::scattered_velocity(AIM, 90.0, 1.5);
    assert!((v.x + 10.0).abs() < 1e-5, "{v:?}");
    assert!(v.y.abs() < 1e-5, "{v:?}");
    assert_eq!(v.z, 7.5);
    let v = creature_missile::scattered_velocity(AIM, -25.0, 0.5);
    assert!((v.x.hypot(v.y) - 10.0).abs() < 1e-5, "{v:?}");
    assert!((v.x.atan2(v.y).to_degrees() - 25.0).abs() < 1e-3, "{v:?}");
    assert_eq!(v.z, 2.5);
}

/// Divergence: V518, V517, V511
/// The skill a shot is judged by as it leaves is the skill the hit check gives it when it lands:
/// the bar, a shortfall of stamina and the range counted the same way.
#[test]
fn a_shot_goes_wild_by_the_skill_it_will_hit_with() {
    for (shooter, target) in [(PLAYER, MONSTER), (MONSTER, PLAYER)] {
        for short in [false, true] {
            let mut h = aimed(EraId::Launch, shooter, target, 0.95, 120);
            let at_launch = creature_missile::missile_attack_skill_at_launch(
                &mut h.w,
                shooter,
                Some(BOW),
                target,
                short,
            );
            let origin = h.pos(shooter).pos();
            let arrow = creature_missile::launch_projectile(
                &mut h.w,
                shooter,
                Some(BOW),
                ARROWS,
                target,
                origin + Vector3::new(0.0, 1.0, 1.0),
                empyrean_common::dotnet::numerics::Quaternion::IDENTITY,
                AIM,
            );
            assert!(arrow.is_some(), "an arrow");
            if short {
                creature_missile::mark_short_of_stamina(&mut h.w, arrow);
            }
            let event = DamageEvent::calculate_damage(&mut h.w, shooter, target, arrow, None, None);
            assert_eq!(
                at_launch, event.effective_attack_skill,
                "{shooter:?} {short}"
            );
            assert!(at_launch < 110, "{at_launch}");
        }
    }
}

/// Divergence: V518
/// A Launch player with no skill behind the shot sends about half its shots wild, each 15 to 35
/// degrees to one side or the other with its rise scaled by 0.5 to 1.5, and is told each misfired.
#[test]
fn a_launch_player_with_no_skill_sends_half_its_shots_wild_and_is_told_so() {
    let mut h = aimed(EraId::Launch, PLAYER, MONSTER, 0.5, 0);
    start_capture();
    let wild = wild_shots(&mut h, PLAYER, MONSTER, 400);
    assert!((150..=250).contains(&wild.len()), "{}", wild.len());
    let (mut left, mut right) = (0, 0);
    for v in &wild {
        let yaw = (-v.x).atan2(v.y).to_degrees();
        assert!((15.0..=35.0).contains(&yaw.abs()), "{yaw} {v:?}");
        if yaw > 0.0 {
            left += 1;
        } else {
            right += 1;
        }
        assert!((v.x.hypot(v.y) - 10.0).abs() < 1e-4, "{v:?}");
        assert!((2.5..=7.5).contains(&v.z), "{v:?}");
    }
    assert!(left > 50 && right > 50, "{left} {right}");
    // some land short and some long
    assert!(wild.iter().any(|v| v.z < 4.0) && wild.iter().any(|v| v.z > 6.0));
    let told = errors_sent();
    assert_eq!(told.len(), wild.len());
    assert!(
        told.iter().all(|&e| e == WeenieError::YourAttackMisfired.0),
        "{told:?}"
    );
}

/// Divergence: V518
/// A Launch monster with little skill sends its shots wild by the same chance, and nobody is told.
#[test]
fn a_launch_monster_with_little_skill_sends_shots_wild_unannounced() {
    let mut h = aimed(EraId::Launch, MONSTER, PLAYER, 0.5, 0);
    let skill = creature_missile::missile_attack_skill_at_launch(
        &mut h.w,
        MONSTER,
        Some(BOW),
        PLAYER,
        false,
    );
    let chance = creature_missile::scatter_chance(f64::from(skill));
    assert!(chance > 0.05, "{skill} {chance}");
    start_capture();
    let wild = wild_shots(&mut h, MONSTER, PLAYER, 400);
    let expected = 400.0 * chance;
    let spread = 3.0 * (expected * (1.0 - chance)).sqrt();
    #[allow(clippy::cast_precision_loss)] // a count under 400
    let got = wild.len() as f64;
    assert!((got - expected).abs() <= spread, "{got} of {expected}");
    assert_eq!(errors_sent(), Vec::<i32>::new());
}

/// Divergence: V518
/// A practiced archer's shot as good as never goes wild.
#[test]
fn a_launch_archer_with_skill_does_not_send_shots_wild() {
    let mut h = aimed(EraId::Launch, PLAYER, MONSTER, 0.5, 300);
    start_capture();
    assert_eq!(
        wild_shots(&mut h, PLAYER, MONSTER, 400),
        Vec::<Vector3>::new()
    );
    assert_eq!(errors_sent(), Vec::<i32>::new());
}

/// Divergence: V518
/// At the end of retail and in February 2005 no shot goes wild, however little skill is behind it.
#[test]
fn outside_launch_no_shot_goes_wild() {
    for era in [EraId::Eor, EraId::Infiltration] {
        for (shooter, target) in [(PLAYER, MONSTER), (MONSTER, PLAYER)] {
            let mut h = aimed(era, shooter, target, 0.5, 0);
            start_capture();
            assert_eq!(
                wild_shots(&mut h, shooter, target, 100),
                Vec::<Vector3>::new(),
                "{era:?}"
            );
            assert_eq!(errors_sent(), Vec::<i32>::new(), "{era:?}");
        }
    }
}

/// Divergence: V518
/// A Launch player with no skill who really shoots sends some arrows off the line to its target and
/// is told each one misfired; at the end of retail the same seeds never do.
#[test]
fn a_launch_players_real_shot_can_go_wild() {
    let wild = |era: EraId| {
        let mut seen = 0;
        for seed in 0..20u64 {
            let mut h = player_about_to_shoot(era, CombatStyle::Bow, Skill::Bow);
            skilled(&mut h, PLAYER, 0);
            ThreadSafeRandom::seed(seed);
            player_fires(&mut h, MotionStance::BowCombat);
            let told = errors_sent().contains(&WeenieError::YourAttackMisfired.0);
            let off = off_line(&h, PLAYER, MONSTER) > 10.0;
            assert_eq!(told, off, "{era:?} {seed}");
            seen += usize::from(off);
        }
        seen
    };
    assert!(wild(EraId::Launch) > 0);
    assert_eq!(wild(EraId::Eor), 0);
}

/// Divergence: V518
/// A Launch monster with no skill that really shoots sends some arrows off the line to its target.
#[test]
fn a_launch_monsters_real_shot_can_go_wild() {
    let wild = |era: EraId| {
        (0..40u64)
            .filter(|&seed| {
                let mut h = launch_bow_monster(Skill::Bow, 100);
                h.w.era = era.rules();
                skilled(&mut h, MONSTER, 0);
                combat::set_attack_target(&mut h.w, MONSTER, Some(PLAYER));
                ThreadSafeRandom::seed(seed);
                monster_missile::launch_missile(&mut h.w, MONSTER);
                assert!(h.run_until(5.0, |h| flying(h, MONSTER).is_some()), "shot");
                off_line(&h, MONSTER, PLAYER) > 10.0
            })
            .count()
    };
    assert!(wild(EraId::Launch) > 0);
    assert_eq!(wild(EraId::Eor), 0);
}

// ------------------------------------------------------------------------------------ V541 reach

/// A board with a nail (class 47248): a weapon the chase reach table measured.
const BOARD: ObjectGuid = ObjectGuid::new(0x8000_0105);
const BOARD_WCID: u32 = 47248;

/// `n` chase distances drawn for the monster as it stands.
fn chase_draws(h: &H, n: usize) -> Vec<f32> {
    (0..n)
        .map(|_| nav::draw_chase_distance(&h.w, MONSTER))
        .collect()
}

/// Asserts `draws` fill `[lo, 2 lo]`: none outside, the two ends both reached near, and fresh draws.
fn assert_fills_band(draws: &[f32], lo: f32) {
    let hi = 2.0 * lo;
    for d in draws {
        assert!(
            *d >= lo - 1e-4 && *d <= hi + 1e-4,
            "{d} outside [{lo}, {hi}]"
        );
    }
    let min = draws.iter().copied().fold(f32::MAX, f32::min);
    let max = draws.iter().copied().fold(0.0, f32::max);
    assert!(
        min < lo * 1.1 && max > hi * 0.95,
        "the band is filled: {min}..{max}"
    );
    let mut seen: Vec<u32> = draws.iter().map(|d| d.to_bits()).collect();
    seen.sort_unstable();
    seen.dedup();
    assert!(
        seen.len() > draws.len() * 9 / 10,
        "drawn afresh: {} distinct",
        seen.len()
    );
}

/// V541 (retail's chase reach): an unarmed monster's attack chase stops between its scale and
/// twice it, drawn afresh for each chase (retail's 279,551 unarmed chases all lay within it), and
/// the chase sent to the clients and walked by the server's body carries the distance drawn.
#[test]
fn an_unarmed_monsters_chase_stops_between_its_scale_and_twice_it_drawn_afresh() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 115.0);
    h.monster(100.0, 100.0);
    assert_fills_band(&chase_draws(&h, 400), 1.0);

    let _ = take_local();
    wake(&mut h);
    assert!(h.run_until(5.0, moving_to), "a chase");
    let drawn = nav::fields(&h.w, MONSTER)
        .chase_distance
        .expect("a distance drawn for the chase");
    assert!((1.0..=2.0).contains(&drawn), "{drawn}");
    assert!(
        (move_to(&h).2 - drawn).abs() < 1e-6,
        "the chase sent carries it: {}",
        move_to(&h).2
    );
    assert!(
        (nav::get_movement_parameters(&mut h.w, MONSTER).distance_to_object - drawn).abs() < 1e-6,
        "the body chases to it"
    );
}

/// V541: a monster at scale 2.5 draws its chase between 2.5 and 5 m.
#[test]
fn a_scaled_monsters_chase_reach_scales_with_it() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.monster(100.0, 100.0);
    h.w.objects
        .get_mut(MONSTER)
        .unwrap()
        .set_property(PropertyFloat::DefaultScale, 2.5);
    assert_fills_band(&chase_draws(&h, 400), 2.5);
}

/// V541: a monster wielding a measured weapon draws its chase between the weapon's factor and twice
/// it (a board with a nail, 1.571, from 479 retail chases).
#[test]
fn a_monster_with_a_measured_weapon_stretches_its_chase_by_the_weapons_factor() {
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.monster(100.0, 100.0);
    let mut board = WorldObject::allocate(Class::MeleeWeapon);
    board.guid = BOARD;
    board.biota.id = BOARD.full();
    board.biota.weenie_type = WeenieType::MeleeWeapon;
    board.biota.weenie_class_id = BOARD_WCID;
    board.biota.properties_enchantment_registry = Some(Vec::new());
    board.set_property(PropertyString::Name, "Board with Nail".to_owned());
    h.w.objects.insert(board).unwrap();
    assert!(creature_equipment::try_equip_object(
        &mut h.w,
        MONSTER,
        BOARD,
        EquipMask::MeleeWeapon
    ));
    let f = empyrean_content::corrections::chase_reach::weapon_factor(BOARD_WCID);
    assert!((f - 1.571).abs() < 1e-6, "{f}");
    assert_fills_band(&chase_draws(&h, 400), f);
}

/// The player's body leaves without the monster in its known objects, so its own destruction
/// leaves the monster's entries naming the old body.
fn leave_without_telling(h: &mut H) -> dereth_physics::PhysHandle {
    use empyrean_world::physics::object_maint;
    let m = phys_ext::physics_obj(&h.w, MONSTER).unwrap();
    let old = phys_ext::physics_obj(&h.w, PLAYER).unwrap();
    object_maint::remove_known_object(&mut h.w, old, m, false);
    object_maint::remove_visible_object(&mut h.w, old, m, false);
    phys_ext::destroy_object(&mut h.w, old);
    h.w.objects.remove(PLAYER);
    old
}

/// A player who logs out and back in under the same guid replaces the monster's entries for the
/// old body (who knows the monster, whom it targets and retaliates against), so the monster's
/// broadcasts reach the new session.
#[test]
fn a_monster_follows_a_player_who_logged_back_in_to_the_new_body() {
    use empyrean_world::physics::object_maint;
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    let m = phys_ext::physics_obj(&h.w, MONSTER).unwrap();
    let first = phys_ext::physics_obj(&h.w, PLAYER).unwrap();
    object_maint::add_retaliate_target(&mut h.w, m, first);
    assert_eq!(object_maint::get_known_players_values(&h.w, m), vec![first]);
    assert_eq!(
        object_maint::get_visible_targets_values(&h.w, m),
        vec![first]
    );

    let old = leave_without_telling(&mut h);
    assert_eq!(
        object_maint::get_known_players_values(&h.w, m),
        vec![old],
        "the stale entry outlives the body"
    );

    h.player(100.0, 110.0);
    let new = phys_ext::physics_obj(&h.w, PLAYER).unwrap();
    assert_ne!(new, old);
    object_maint::add_retaliate_target(&mut h.w, m, new);
    assert_eq!(object_maint::get_known_players_values(&h.w, m), vec![new]);
    assert_eq!(object_maint::get_visible_targets_values(&h.w, m), vec![new]);
    assert_eq!(
        object_maint::get_retaliate_targets_values(&h.w, m),
        vec![new]
    );
}

/// A monster that changes cell drops a known player whose world object is gone for good, from
/// every table it keeps about players.
#[test]
fn a_monster_changing_cell_forgets_a_player_who_is_gone() {
    use empyrean_world::physics::object_maint;
    let mut h = H::new();
    lm::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0, 110.0);
    h.monster(100.0, 100.0);
    let m = phys_ext::physics_obj(&h.w, MONSTER).unwrap();
    let first = phys_ext::physics_obj(&h.w, PLAYER).unwrap();
    object_maint::add_retaliate_target(&mut h.w, m, first);
    let old = leave_without_telling(&mut h);
    assert_eq!(object_maint::get_known_players_values(&h.w, m), vec![old]);

    let to = Position::from_components(LB | 0x0001, 130.0, 100.0, 20.0, 0.0, 0.0, 0.0, 1.0, false);
    let cell = phys_ext::cur_cell(&h.w, m);
    assert!(phys_ext::set_position(
        &mut h.w,
        m,
        &phys_ext::to_physics_position(&to)
    ));
    assert_ne!(phys_ext::cur_cell(&h.w, m), cell, "another cell");

    assert!(object_maint::get_known_players_values(&h.w, m).is_empty());
    assert!(object_maint::get_visible_targets_values(&h.w, m).is_empty());
    assert!(object_maint::get_retaliate_targets_values(&h.w, m).is_empty());
}
