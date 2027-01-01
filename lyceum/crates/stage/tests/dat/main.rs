//! Behaviour: none (tooling: the world editor's view over the retail data files)
//! Everything the data files stand in the world stands in the view where the game's own code
//! stands it, turned, sized and as the same model. The device is one that draws nothing.
//! Fixture: the retail files (`DERETH_TEST_DAT_DIR`) and those of February 2005
//! (`DERETH_TEST_PRETOD_DAT_DIR`).

#[path = "../game.rs"]
mod game;

mod costs;
mod land;
mod models;
mod places;

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use dereth_dat::RetailDatStore;
use lyceum_stage::{Look, Stage};

/// The size of the pictures nobody sees.
const SIZE: [u32; 2] = [320, 200];

type Shared = OnceLock<Mutex<Stage>>;

/// The view of the files of the last month, with the whole world read.
fn last() -> MutexGuard<'static, Stage> {
    static STAGE: Shared = OnceLock::new();
    shared(&STAGE, game::last())
}

/// The view of the files of February 2005.
fn older() -> MutexGuard<'static, Stage> {
    static STAGE: Shared = OnceLock::new();
    shared(&STAGE, game::older())
}

fn shared(stage: &'static Shared, files: &Arc<RetailDatStore>) -> MutexGuard<'static, Stage> {
    let made = stage.get_or_init(|| {
        let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let mut stage = Stage::new(&device, &queue, files.clone());
        settle(&mut stage, &Look::default());
        Mutex::new(stage)
    });
    made.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Draw `look` until everything it needs is read.
fn settle(stage: &mut Stage, look: &Look) {
    stage.draw(look, SIZE);
    while stage.busy() {
        stage.wait();
        stage.draw(look, SIZE);
    }
}
