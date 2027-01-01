//! How large models are, against the faces the game draws and what the editor's own pick reads.

use std::collections::BTreeSet;

use dereth_assets::Environment;
use dereth_dat::RetailDatStore;
use dereth_primitives::frame::V3 as _;
use dereth_primitives::{DataId, EraId, Vec3};
use lyceum_foundry::pick::Models;
use lyceum_stage::{Look, Stage};

use crate::game::{self, around, Game};
use crate::{last, older, settle};

/// Every model that stands outdoors.
fn used(game: &Game) -> BTreeSet<DataId> {
    (0..=u16::MAX)
        .filter_map(|b| game.info(b))
        .flat_map(|i| {
            let objects = i.objects.into_iter().map(|o| o.id);
            objects.chain(i.buildings.into_iter().map(|b| b.id))
        })
        .collect()
}

fn sizes(stage: &mut Stage, store: &'static RetailDatStore, era: EraId) {
    let game = Game::new(store);
    let mut editor = Models::default();
    let ids = used(&game);
    for id in &ids {
        // The first time it is asked for, it is read.
        let _ = stage.bounds(*id);
    }
    settle(stage, &Look::default());
    let (mut as_drawn, mut as_picked) = (0, 0);
    for id in &ids {
        let is = stage.bounds(*id);
        let close = |other: Option<(Vec3, f32)>| match (is, other) {
            (Some((a, r)), Some((b, s))) => {
                a.sub(b).magnitude() < 1e-3 * (1.0 + s) && (r - s).abs() < 1e-3 * (1.0 + s)
            }
            (None, None) => true,
            _ => false,
        };
        let faces = game.model(*id);
        let all = around(faces.iter().flat_map(|f| f.corners));
        if close(all) {
            as_drawn += 1;
        } else {
            // Faces with nothing to see on them are left out, and none that hides what is
            // behind it.
            let (middle, reach) = is.unwrap_or((Vec3::ZERO, -1.0));
            let holds = |p: Vec3| p.sub(middle).magnitude() <= reach * 1.001 + 1e-3;
            let solid = faces.iter().filter(|f| game.hides(f.surface));
            let solid: Vec<Vec3> = solid.flat_map(|f| f.corners).collect();
            assert!(
                solid.into_iter().all(holds),
                "{id:?}: {is:?}, and the game {all:?}"
            );
            assert!(all.is_some_and(|(_, r)| reach < r * 1.001), "{id:?}");
        }
        let read = |id| store.read_portal(id).ok();
        let picked = editor.get_from(&read, era, *id);
        as_picked += usize::from(close(picked.map(|m| (m.center, m.radius))));
    }
    let n = ids.len();
    println!("{n} models, {as_drawn} with every face, {as_picked} as the editor picks them");
    assert!(n > 1_000 && as_drawn * 20 > n * 19, "{as_drawn} of {n}");
    // The editor picks on a part's own shape, not on the one that is drawn up close, and on what
    // is never drawn.
    assert!(as_picked * 10 > n * 8, "{as_picked} of {n}");
}

#[test]
fn a_room_s_shape_has_the_number_of_its_place() {
    // The view finds it by the one, the game by the other.
    for store in [game::last(), game::older()] {
        let game = Game::new(store);
        let mut shapes = 0;
        for id in 0x0D00_0000..=0x0D00_FFFF {
            let environment: Option<Environment> = game.read(DataId(id));
            for (at, cell) in (0..).zip(environment.iter().flat_map(|e| &e.cells)) {
                assert_eq!(cell.cellstruct_id, at, "{id:08X}");
                shapes += 1;
            }
        }
        assert!(shapes > 1_000, "{shapes}");
    }
}

#[test]
fn a_model_is_as_large_as_the_game_draws_it() {
    sizes(&mut last(), game::last(), EraId::Eor);
    sizes(&mut older(), game::older(), EraId::Infiltration);
}
