//! A view on the machine's graphics card, for one test at a time, and its picture read back.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::{DVec2, DVec3};
use lyceum_stage::{Files, Hit, Look, Stage};

/// The size of the tests' pictures.
pub const SIZE: [u32; 2] = [480, 300];

/// A view of some files, alone on the graphics card as long as it is held: a device made while
/// another test draws on its own has stalled drivers before.
pub struct Bench {
    stage: Stage,
    device: wgpu::Device,
    queue: wgpu::Queue,
    _turn: MutexGuard<'static, ()>,
}

impl Deref for Bench {
    type Target = Stage;

    fn deref(&self) -> &Stage {
        &self.stage
    }
}

impl DerefMut for Bench {
    fn deref_mut(&mut self) -> &mut Stage {
        &mut self.stage
    }
}

impl Bench {
    pub fn of(files: Arc<dyn Files>) -> Self {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let (device, queue) = hardware();
        let stage = Stage::new(&device, &queue, files);
        assert!(!stage.is_imaginary());
        Self {
            stage,
            device,
            queue,
            _turn: turn,
        }
    }

    /// Draw `look` until everything it needs is read.
    pub fn settle(&mut self, look: &Look) {
        self.settle_at(look, SIZE);
    }

    /// The same in a picture of `size` points.
    pub fn settle_at(&mut self, look: &Look, size: [u32; 2]) {
        self.draw(look, size);
        while self.busy() {
            self.wait();
            self.draw(look, size);
        }
    }

    /// Where the place `at` of the world is in the picture.
    pub fn point(&self, at: DVec3) -> [u32; 2] {
        let lens = self.lens().expect("a picture");
        let p = lens.project(at).expect("a place in sight");
        let size = DVec2::new(f64::from(SIZE[0]), f64::from(SIZE[1]));
        assert!(
            p.cmpge(DVec2::ZERO).all() && p.cmplt(size).all(),
            "{at} is at {p}, outside the picture"
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in the picture
        let point = [p.x as u32, p.y as u32];
        point
    }

    /// What the pointer finds at the place `at` of the world.
    pub fn found(&self, at: DVec3) -> Option<Hit> {
        self.pick(self.point(at))
    }

    /// The color of the picture where the place `at` of the world is, red, green and blue.
    pub fn color(&self, at: DVec3) -> [u8; 3] {
        let [x, y] = self.point(at);
        self.read_back()[(y * SIZE[0] + x) as usize]
    }

    /// The picture, row by row from its upper left.
    pub fn read_back(&self) -> Vec<[u8; 3]> {
        self.read_back_at(SIZE)
    }

    /// The same of a picture of `size` points.
    pub fn read_back_at(&self, size: [u32; 2]) -> Vec<[u8; 3]> {
        let texture = self.texture();
        let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        };
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let wait = wgpu::PollType::wait_indefinitely();
        self.device.poll(wait).expect("the card answers");
        let bytes = buffer.slice(..).get_mapped_range().expect("the picture");
        bytes
            .chunks(row as usize)
            .flat_map(|r| r[..size[0] as usize * 4].as_chunks::<4>().0)
            .map(|[r, g, b, _]| [*r, *g, *b])
            .collect()
    }
}

/// A device on the machine's graphics card; `WGPU_BACKEND` says through which of the system's
/// interfaces, as wgpu reads it.
///
/// Its shaders are optimized, as a release's are: with debug assertions on, wgpu has Direct3D
/// compile them without, and what goes wrong only in optimized ones would never be seen here.
fn hardware() -> (wgpu::Device, wgpu::Queue) {
    let mut instance = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    instance.flags.remove(wgpu::InstanceFlags::DEBUG);
    let instance = wgpu::Instance::new(instance);
    let wanted = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    };
    let adapter = pollster::block_on(instance.request_adapter(&wanted)).expect("an adapter");
    let info = adapter.get_info();
    assert_ne!(
        info.device_type,
        wgpu::DeviceType::Cpu,
        "{} is a software rasterizer",
        info.name
    );
    eprintln!("adapter: {} on {:?}", info.name, info.backend);
    // No more than any card has.
    let device = adapter.request_device(&wgpu::DeviceDescriptor::default());
    pollster::block_on(device).expect("a device")
}
