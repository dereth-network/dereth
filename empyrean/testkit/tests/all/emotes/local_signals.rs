//! ACE: Source/ACE.Server/Entity/Landblock.cs::EmitSignal
//! A local signal reaches the listeners on its landblock within their hearing radius. A listener
//! still listed there whose body is already gone (a character whose log-out ended earlier in the
//! landblock's tick) reads as far away, as ACE's destroyed body in cell 0 does, and is passed over
//! without a panic.
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats.

use std::sync::Arc;

use empyrean_entity::enums::{EmoteCategory, EmoteType, PropertyInt};
use empyrean_entity::models::properties_emote::PropertiesEmote;
use empyrean_entity::models::properties_emote_action::PropertiesEmoteAction;
use empyrean_entity::ObjectGuid;
use empyrean_testkit::{ClientId, TestServer};
use empyrean_world::entity::landblock;
use empyrean_world::managers::landblock_manager;
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::managers::emote_manager;
use empyrean_world::world_objects::player;
use empyrean_world::world_objects::world_object::CtorEnv;

use crate::social::fellowship::{at, join, server, stored, ALPHA, BRAVO, PLAYER_WCID};

/// The signal.
const SIGNAL: &str = "the bell rings";
/// A tell to the character (`Communication_HearDirectSpeech`'s game event).
const TELL: u32 = 0x02BD;

/// What a listener does on hearing [`SIGNAL`]: tells the emitter so at once, and again 5 s later.
fn on_signal() -> PropertiesEmote {
    let tell = |delay: f32| PropertiesEmoteAction {
        r#type: EmoteType::Tell.0.cast_unsigned(),
        delay,
        message: Some("I hear it.".to_owned()),
        ..PropertiesEmoteAction::default()
    };
    PropertiesEmote {
        category: EmoteCategory::ReceiveLocalSignal,
        probability: 1.0,
        quest: Some(SIGNAL.to_owned()),
        properties_emote_action: vec![tell(0.0), tell(5.0)],
        ..PropertiesEmote::default()
    }
}

/// `g` hears local signals within 10 m and answers [`SIGNAL`] with [`on_signal`].
fn listens(ts: &mut TestServer, g: ObjectGuid) {
    let o = ts.world.objects.get_mut(g).expect("in the store");
    o.set_property(PropertyInt::HearLocalSignals, 1);
    o.set_property(PropertyInt::HearLocalSignalsRadius, 10);
    o.biota.properties_emote = Some(Arc::new(vec![on_signal()]));
}

/// A listening creature at (`x`, `y`) on the landblock.
fn listener_at(ts: &mut TestServer, x: f32, y: f32) -> ObjectGuid {
    let w = &mut ts.world;
    let weenie = w
        .content
        .get_cached_weenie(PLAYER_WCID)
        .expect("the weenie");
    let guid = ObjectGuid::new(0x8000_0400);
    let o = CtorEnv::with_world(w, |env| {
        empyrean_world::factories::world_object_factory::create_world_object(
            env,
            Some(weenie),
            guid,
        )
    })
    .expect("constructible");
    w.objects.insert(o).expect("fresh");
    w.objects
        .get_mut(guid)
        .unwrap()
        .set_location(Some(at(x, y)));
    assert!(landblock_manager::add_object(w, guid, false), "placed");
    listens(ts, guid);
    ts.advance(0.1);
    guid
}

fn tells(ts: &TestServer, id: ClientId, from: usize) -> usize {
    ts.received_raw(id)[from..]
        .iter()
        .filter(|m| {
            m.opcode == 0xF7B0 && u32::from_le_bytes(m.body[8..12].try_into().unwrap()) == TELL
        })
        .count()
}

/// Alpha signals beside two listeners: a creature, and Bravo, whose log-out has just ended (its
/// body destroyed, still listed on the landblock until the landblock next takes stock). The
/// creature hears it and answers; Bravo is passed over.
#[test]
fn a_local_signal_passes_over_a_listener_that_has_just_left_the_world() {
    let mut ts = server();
    let (a, _) = join(&mut ts, "alpha", ALPHA, "Alpha", 3, at(20.0, 20.0));
    join(&mut ts, "bravo", BRAVO, "Bravo", 3, at(22.0, 20.0));
    stored(&mut ts, "bravo", BRAVO);
    let (alpha, bravo) = (ObjectGuid::new(ALPHA), ObjectGuid::new(BRAVO));
    listens(&mut ts, bravo);
    let bell = listener_at(&mut ts, 20.0, 22.0);
    let lb = ts
        .world
        .objects
        .get(alpha)
        .and_then(|o| o.current_landblock)
        .expect("on a landblock");

    player::finalize_logout(&mut ts.world, bravo);
    assert!(phys_ext::physics_obj(&ts.world, bravo).is_none(), "no body");
    assert!(ts.world.objects.get(bravo).is_some(), "still held");
    assert!(
        ts.world
            .landblock_manager
            .landblocks
            .get(lb)
            .expect("the landblock")
            .get_all_world_objects_for_diagnostics()
            .contains(&bravo),
        "still listed on the landblock"
    );

    let n = ts.received_raw(a).len();
    landblock::emit_signal(&mut ts.world, lb, alpha, SIGNAL);
    ts.advance(0.1);
    assert!(
        emote_manager::is_busy(&ts.world, bell),
        "the creature hears it"
    );
    assert!(!emote_manager::is_busy(&ts.world, bravo), "Bravo does not");
    assert_eq!(tells(&ts, a, n), 1, "one answer, the creature's");
}
