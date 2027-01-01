//! Behaviour: none (a server's object description; the client registry holds the client's own behavior)
//! Divergence: V-umbraen-void-clothing
//! The clothing tables list an Umbraen woman's usual body and not her void one, which wears the same.
//! Fixture: the retail dats.

use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_dat::{DatManager, RealDats};
use empyrean_entity::enums::{EquipMask, ItemType, PropertyDataId, PropertyInt};
use empyrean_entity::ObjectGuid;
use empyrean_world::dispatch::Class;
use empyrean_world::world_objects::creature_networking::creature_calculate_obj_desc;
use empyrean_world::world_objects::world_object::WorldObject;
use empyrean_world::World;

const BODY: ObjectGuid = ObjectGuid::new(0x8000_0100);
const PLATE: ObjectGuid = ObjectGuid::new(0x8000_0101);
/// The looks of a platemail breastplate, which covers the chest.
const BREASTPLATE: u32 = 0x1000_0055;
const CHEST: u8 = 9;

/// The textures a breastplate puts on the chest of the body `setup`, each `(the body's, its own)`. Its
/// shape is the bare chest's.
fn chest(dats: &Arc<DatManager>, setup: u32) -> Vec<(u32, u32)> {
    let now = ClockSnapshot {
        portal_year_ticks: 0.0,
        unix_time: 0.0,
        utc: DotNetDateTime::new(2026, 1, 1),
        monotonic: Duration::ZERO,
    };
    let mut w = World::new(now, Arc::clone(dats));
    let mut plate = WorldObject::allocate(Class::Clothing);
    plate.guid = PLATE;
    plate.biota.id = PLATE.full();
    plate.set_property(PropertyInt::ItemType, ItemType::Armor.0 as i32);
    plate.set_property(
        PropertyInt::CurrentWieldedLocation,
        EquipMask::ChestArmor.0 as i32,
    );
    plate.set_property(PropertyDataId::ClothingBase, BREASTPLATE);
    w.objects.insert(plate).expect("fresh guid");

    let mut body = WorldObject::allocate(Class::Creature);
    body.guid = BODY;
    body.biota.id = BODY.full();
    body.set_property(PropertyDataId::Setup, setup);
    let equipment = &mut body.creature.as_mut().expect("creature").creature_equipment;
    equipment.equipped_objects.insert(PLATE, ());
    w.objects.insert(body).expect("fresh guid");

    let d = creature_calculate_obj_desc(&mut w, BODY);
    d.texture_changes
        .iter()
        .filter(|t| t.part_index == CHEST)
        .map(|t| (t.old_texture, t.new_texture))
        .collect()
}

#[test]
fn an_umbraen_womans_void_body_wears_the_armor_her_usual_one_does() {
    let dir = dereth_dat::testing::dat_dir();
    let real =
        RealDats::open(&dir).unwrap_or_else(|e| panic!("the dats under {}: {e}", dir.display()));
    let dats = DatManager::initialize(Arc::new(real)).expect("the dats initialize");

    let usual = chest(&dats, 0x0200_1970);
    assert!(!usual.is_empty(), "her usual body wears it");
    assert_eq!(chest(&dats, 0x0200_1A6E), usual);
}
