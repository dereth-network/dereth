//! What a picture costs while a whole world is read, counted.

use lyceum_stage::{Look, Stage};

use crate::{game, SIZE};

/// The most things one picture took in until everything `stage` reads was there.
fn most(stage: &mut Stage) -> u64 {
    let mut most = 0;
    loop {
        let before = stage.work().things;
        stage.draw(&Look::default(), SIZE);
        most = most.max(stage.work().things - before);
        if !stage.busy() {
            return most;
        }
        stage.wait();
    }
}

#[test]
fn a_world_is_taken_in_a_portion_a_picture() {
    let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let mut stage = Stage::new(&device, &queue, game::last().clone());
    let first = most(&mut stage);
    let all = stage.work().things;
    assert!(all > 200_000 && first < 15_000, "{first} of {all}");
    // Another month's files, with nearly everything elsewhere or gone.
    stage.read(game::older().clone());
    let second = most(&mut stage);
    assert!(second < 15_000, "{second}");
}
