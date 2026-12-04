//! A draw, portal stamp, landscape draw, viewport or depth clear refused outside an open frame
//! names the code that made it, through the device's public face: the caller's file, and not the
//! device's own.

use crate::camera::Viewport;
use crate::device::{
    Backend, DeviceConfig, Gpu, PerDrawConstants, PerFrameConstants, TerrainSplat,
};
use crate::frame_guard::expect_refused;
use crate::pso::{portal_stamp_mask, PipelineKey};

/// This file's name, which every refusal below must give as where it was made.
const HERE: &str = "refused_draw_location.rs";

/// A device on `backend`, or `None` with a printed line where this machine has none. Direct3D 12
/// is on every Windows that builds it, so a Direct3D 12 device that can't be made fails instead.
fn device(backend: Backend) -> Option<Gpu> {
    let cfg = DeviceConfig {
        width: 16,
        height: 16,
        ..DeviceConfig::default()
    };
    match Gpu::new_on(backend, None, &cfg) {
        Ok(gpu) => Some(gpu),
        Err(e) if backend == Backend::D3d12 => panic!("a Direct3D 12 device: {e}"),
        Err(e) => {
            eprintln!("skipping {backend:?}: {e}");
            None
        }
    }
}

/// Each of the six calls, outside a frame; the messages they were refused with.
fn refusals(gpu: &mut Gpu) -> Vec<String> {
    let key = PipelineKey::portal_stamp(portal_stamp_mask::BUILDING);
    let per_frame = PerFrameConstants::default();
    let draw = PerDrawConstants::identity();
    let vertices = vec![0u8; key.vertex_format.stride() as usize * 3];
    let splat = TerrainSplat {
        base: None,
        base_tiling: 1,
        overlays: Vec::new(),
    };
    let poly = [[0.0, 0.0, 0.5, 1.0]; 3];
    let rect = Viewport {
        x: 0,
        y: 0,
        width: 8,
        height: 8,
    };
    [
        expect_refused("a draw", || {
            gpu.draw_dynamic(
                &key,
                &crate::DrawConstants::default(),
                &per_frame,
                &draw,
                &vertices,
            )
        }),
        expect_refused("a portal stamp", || {
            gpu.draw_portal_poly(&per_frame, &poly, portal_stamp_mask::BUILDING)
        }),
        expect_refused("a landscape draw", || {
            gpu.draw_terrain_splat(&key, &splat, &per_frame, &draw, &vertices)
        }),
        expect_refused("a viewport", || gpu.set_viewport(rect)),
        expect_refused("a viewport", || gpu.reset_viewport()),
        expect_refused("a depth clear", || gpu.clear_depth(rect)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A debug build's refusal names the line that drew, here, on every backend this machine runs:
/// the device passes its caller's location through, so the panic does not point into the device.
#[cfg(debug_assertions)]
#[test]
fn a_refused_draw_names_the_code_that_drew_it() {
    crate::device_thread::run(|| {
        for backend in [Backend::Vulkan, Backend::Wgpu, Backend::D3d12] {
            if !backend.compiled_in() {
                continue;
            }
            let Some(mut gpu) = device(backend) else {
                continue;
            };
            let messages = refusals(&mut gpu);
            assert_eq!(messages.len(), 6, "{backend:?}: {messages:?}");
            for message in &messages {
                assert!(message.contains(HERE), "{backend:?}: {message}");
            }
        }
    });
}
