//! A Vulkan device drawing into a window follows the window's size when it changes without the
//! device being told: within two frames it presents through a swap chain made again at the
//! window's new size, and again when the window gets its first size back. A window with no size,
//! as a minimized one has, counts as hidden: its frames are drawn and not presented, and its
//! chain is kept until it has a size again.
//!
//! Fixture: the process's invisible native window, given a new size on its own thread as a
//! player dragging its edge would, and a Vulkan device on it whose own size is left alone, made
//! with the validation layer where it is installed. Only the Windows fixture can be given a new
//! size from a test.
//! Behaviour: none (a device contract: the swap chain follows the window it presents to)

#![cfg(all(gpu, windows))]

use dereth_render::device::{Backend, DeviceConfig, Gpu};

/// The frames a new window size may take to reach the swap chain: the one that finds the chain
/// out of date makes it again at once, and one that finds it suboptimal shows its image first.
const FRAMES_TO_FOLLOW: usize = 2;

/// The window's first size, which the device is made at.
const FIRST_SIZE: (u32, u32) = (800, 600);

/// A Vulkan device on the window at its first size, or `None` where there is no Vulkan.
fn vulkan_on_the_window() -> Option<Gpu> {
    let handles = crate::common::invisible_window();
    let cfg = DeviceConfig {
        width: FIRST_SIZE.0,
        height: FIRST_SIZE.1,
        use_stencil_buffer: true,
        debug: true,
        ..DeviceConfig::default()
    };
    // What the validation layer said before this test is another test's.
    let _ = dereth_render::vulkan::take_validation_errors();
    match Gpu::new_on(Backend::Vulkan, Some(handles), &cfg) {
        Ok(gpu) => Some(gpu),
        Err(dereth_render::RenderError::Unsupported(why)) => {
            eprintln!("Vulkan: {why}");
            None
        }
        Err(e) => panic!("a Vulkan device on the window: {e}"),
    }
}

/// The size of the device's swap chain.
fn chain_extent(gpu: &Gpu) -> Option<(u32, u32)> {
    match gpu {
        Gpu::Vulkan(g) => g.swap_chain_extent(),
        _ => unreachable!("the device is a Vulkan one"),
    }
}

fn frames(gpu: &mut Gpu, n: usize) {
    for _ in 0..n {
        gpu.begin_frame().expect("begin");
        gpu.end_frame().expect("end and present");
    }
}

/// Close the device and check the validation layer said nothing about it.
fn close(gpu: Gpu) {
    drop(gpu);
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(errors.is_empty(), "the validation layer: {errors:#?}");
}

/// Gives the window its first size back however the test ends.
struct FirstSizeBack;

impl Drop for FirstSizeBack {
    fn drop(&mut self) {
        crate::common::resize_invisible_window(FIRST_SIZE.0, FIRST_SIZE.1);
    }
}

#[test]
fn a_vulkan_window_given_a_new_size_is_presented_at_that_size_without_the_device_being_told() {
    let _gpu = crate::common::gpu_lock();
    let Some(mut gpu) = vulkan_on_the_window() else {
        return;
    };
    let _first_size_back = FirstSizeBack;
    frames(&mut gpu, 1);
    assert_eq!(chain_extent(&gpu), Some(FIRST_SIZE));

    for asked in [(640, 480), (1024, 640), FIRST_SIZE] {
        let size = crate::common::resize_invisible_window(asked.0, asked.1);
        assert_eq!(size, asked, "the window takes the size asked of it");
        frames(&mut gpu, FRAMES_TO_FOLLOW);
        assert_eq!(
            chain_extent(&gpu),
            Some(size),
            "the swap chain follows the window within {FRAMES_TO_FOLLOW} frames"
        );
        assert!(!gpu.window_hidden(), "a window with a size is not hidden");
    }
    close(gpu);
}

#[test]
fn a_vulkan_window_with_no_size_is_hidden_and_keeps_its_chain_until_it_has_one() {
    let _gpu = crate::common::gpu_lock();
    let Some(mut gpu) = vulkan_on_the_window() else {
        return;
    };
    let _first_size_back = FirstSizeBack;
    frames(&mut gpu, 1);
    assert!(!gpu.window_hidden());

    let none = crate::common::resize_invisible_window(0, 0);
    assert_eq!(none, (0, 0), "the window takes no size");
    frames(&mut gpu, FRAMES_TO_FOLLOW);
    assert!(gpu.window_hidden(), "a window with no size is hidden");
    frames(&mut gpu, 3);
    assert!(gpu.window_hidden(), "and stays hidden while it has none");
    assert_eq!(
        chain_extent(&gpu),
        Some(FIRST_SIZE),
        "its chain is kept while it has no size"
    );

    let size = crate::common::resize_invisible_window(640, 480);
    frames(&mut gpu, FRAMES_TO_FOLLOW);
    assert!(
        !gpu.window_hidden(),
        "a window given a size again is not hidden"
    );
    assert_eq!(chain_extent(&gpu), Some(size));
    close(gpu);
}
