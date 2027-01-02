//! Behaviour: none (tooling: the world editor's view)
//! The view over a small world in memory, on a device that checks everything it is asked to do and
//! does none of it: what a picture and an edit cost, where everything stands, and how a camera sees.

#[path = "../toy.rs"]
mod toy;

mod cameras;
mod costs;
mod lands;
mod shaders;
mod stands;
mod whens;

use std::sync::Arc;

use lyceum_stage::{Look, Stage};
use toy::Toy;

/// The size of the pictures nobody sees.
const SIZE: [u32; 2] = [320, 200];

/// A view of `files`, and everything it needs for `look` read.
fn stage(files: &Arc<Toy>, look: &Look) -> Stage {
    let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let mut stage = Stage::new(&device, &queue, files.clone());
    assert!(stage.is_imaginary());
    settle(&mut stage, look);
    stage
}

/// Draw `look` until everything it needs is read, and say how many pictures that made.
fn settle(stage: &mut Stage, look: &Look) -> usize {
    let mut pictures = usize::from(stage.draw(look, SIZE));
    while stage.busy() {
        stage.wait();
        pictures += usize::from(stage.draw(look, SIZE));
    }
    pictures
}
