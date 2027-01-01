//! What the view costs on a real world, on this machine's card, with pictures to look at.
//!
//! `cargo run --release -p lyceum-stage --example stage -- <data files> <pictures folder>
//! [<world.toml> <schema.json> <cache folder> <known worlds folder> [<other data files>]]`
//!
//! Every time is from the call to the moment the card is done with it.

mod placements;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{holds_modern_dats, RetailDatStore};
use dereth_primitives::Vec3;
use glam::{DVec2, DVec3};
use lyceum_stage::{world, Camera, KindLook, Look, Place, Side, Stage, Thing, What, When};

/// The size of the pictures.
const SIZE: [u32; 2] = [1600, 1000];

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let [files, pictures, rest @ ..] = args.as_slice() else {
        return Err("measure <data files> <pictures folder> [<world.toml> <schema.json> <cache folder> <known worlds folder> [<other data files>]]".to_owned());
    };
    std::fs::create_dir_all(pictures).map_err(|e| e.to_string())?;
    let (device, queue, card) = device()?;
    println!("card      {card}");
    let store = store(files)?;

    let t = Instant::now();
    let stage = Stage::new(&device, &queue, store.clone());
    println!("made      {:>8.2} ms", ms(t));
    let mut run = Run {
        stage,
        device,
        queue,
        pictures: pictures.clone(),
    };
    let t = Instant::now();
    let look = looks();
    run.stage.draw(&look, SIZE);
    println!("first     {:>8.2} ms", ms(t));
    while run.stage.ground(DVec2::splat(24_000.0)).is_none() && run.stage.wait() {
        run.stage.draw(&look, SIZE);
    }
    run.done();
    println!("land      {:>8.1} ms", ms(t));
    let (n, longest) = run.settle(&look);
    println!(
        "read      {:>8.1} ms  the data files, in {n} pictures, the longest {longest:.2} ms",
        ms(t)
    );

    let mut months = 0;
    let mut things = Vec::new();
    if let [world, schema, cache, known, ..] = rest {
        let t = Instant::now();
        let a = placements::open(world, schema, cache, known)?;
        println!("world     {:>8.1} ms  {} months", ms(t), a.layers.len());
        months = u16::try_from(a.layers.len()).unwrap_or(0) - 1;
        let t = Instant::now();
        things = placements::things(&a);
        let standing = things
            .iter()
            .filter(|t| t.first <= months && t.last >= months)
            .count();
        println!(
            "          {:>8.1} ms  {} things to stand, {standing} of them in {}",
            ms(t),
            things.len(),
            a.layers[usize::from(months)].id
        );
        for (i, (name, _)) in placements::KINDS.iter().enumerate() {
            let of = things.iter().filter(|t| usize::from(t.kind) == i).count();
            println!("                       {of} {name}");
        }
        let t = Instant::now();
        run.stage.fill((0..).zip(things.iter().copied()));
        println!("fill      {:>8.1} ms", ms(t));
        let t = Instant::now();
        let look = Look {
            month: months,
            ..look.clone()
        };
        run.stage.draw(&look, SIZE);
        run.done();
        println!("          {:>8.1} ms  the next picture", ms(t));
        let (n, longest) = run.settle(&look);
        println!(
            "          {:>8.1} ms  their models, in {n} pictures, the longest {longest:.2} ms",
            ms(t)
        );
    }
    let look = Look {
        month: months,
        ..look
    };
    run.all(&look, &things);
    if let [_, _, _, _, others] = rest {
        for (name, files) in [("others", self::store(others)?), ("back", store)] {
            let before = run.stage.work();
            let t = Instant::now();
            run.stage.read(files);
            let (n, longest) = run.settle(&look);
            let sent = (run.stage.work().bytes - before.bytes) >> 20;
            println!("{name:<9} {:>8.1} ms  in {n} pictures, the longest {longest:.2} ms, {sent} MB sent", ms(t));
            run.save(&format!("island-{name}"));
        }
    }
    Ok(())
}

/// The data files in `folder`, of either layout, with those of the folder `STAGE_OVER` names over
/// them.
fn store(folder: &Path) -> Result<Arc<RetailDatStore>, String> {
    let store = if holds_modern_dats(folder) {
        RetailDatStore::open_dir(folder)
    } else {
        RetailDatStore::open_classic_dir(folder)
    };
    let mut store = store.map_err(|e| e.to_string())?;
    if let Some(over) = std::env::var_os("STAGE_OVER").filter(|o| !o.is_empty()) {
        let over = OverlayDir::new(Path::new(&over)).map_err(|e| e.to_string())?;
        store = store.with_overlay(&over, None).map_err(|e| e.to_string())?;
    }
    Ok(Arc::new(store))
}

fn looks() -> Look {
    Look {
        kinds: placements::KINDS
            .iter()
            .enumerate()
            .map(|(i, (_, marker))| KindLook {
                shown: i != usize::from(placements::HOOK),
                marker: *marker,
                tint: [0; 4],
            })
            .collect(),
        ..Look::default()
    }
}

struct Run {
    stage: Stage,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pictures: PathBuf,
}

impl Run {
    /// Wait until the card has done everything.
    fn done(&self) {
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the card answers");
    }

    /// Draw `look` until everything it needs is read, then time it a hundred times, each a
    /// little different, and keep the picture.
    fn time(&mut self, name: &str, look: &Look) {
        self.settle(look);
        let mut whole = Vec::new();
        let mut own = Vec::new();
        for i in 0..100 {
            let mut look = look.clone();
            let by = f64::from(i % 10 + 1) * 0.01;
            match &mut look.camera {
                Camera::Free { heading, .. } => *heading += by,
                Camera::Flat { center, .. } => center.x += by,
            }
            let t = Instant::now();
            assert!(self.stage.draw(&look, SIZE), "a new look is a new picture");
            own.push(ms(t));
            self.done();
            whole.push(ms(t));
        }
        let (w, o) = (middle(&mut whole), middle(&mut own));
        println!(
            "{name:<24} {:>7.2} ms  worst {:>6.2}  processor {:>6.3}",
            w.0, w.1, o.0
        );
        self.settle(look);
        self.save(name);
    }

    /// Draw `look` until everything it needs is read. Says how many pictures that took, and how
    /// long the longest did.
    fn settle(&mut self, look: &Look) -> (usize, f64) {
        let (mut n, mut longest) = (0, 0.0_f64);
        loop {
            let t = Instant::now();
            n += usize::from(self.stage.draw(look, SIZE));
            self.done();
            longest = longest.max(ms(t));
            if !self.stage.busy() {
                return (n, longest);
            }
            self.stage.wait();
        }
    }

    fn all(&mut self, look: &Look, things: &[Thing]) {
        let town = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
        self.time("island", look);
        // Holtburg.
        let center = town(
            0xA9 as f64 * 192.0 + 100.0,
            0xB4 as f64 * 192.0 + 20.0,
            94.0,
        );
        let top = |height: f64| Look {
            camera: Camera::Flat {
                side: Side::Top,
                turns: 0,
                center,
                height,
            },
            ..look.clone()
        };
        self.time("region-from-above", &top(6_000.0));
        self.time("town-from-above", &top(420.0));
        self.time("houses-from-above", &top(110.0));
        let free = Look {
            camera: Camera::Free {
                eye: center + DVec3::new(-150.0, -170.0, 75.0),
                heading: 40.0,
                pitch: -18.0,
                fov: 60.0,
            },
            ..look.clone()
        };
        self.time("town", &free);
        let street = Look {
            camera: Camera::Free {
                eye: center + DVec3::new(-20.0, -40.0, 4.5),
                heading: 20.0,
                pitch: -4.0,
                fov: 60.0,
            },
            ..look.clone()
        };
        self.time("street", &street);
        let mut front = Look {
            camera: Camera::Flat {
                side: Side::Front,
                turns: 0,
                center,
                height: 90.0,
            },
            ..look.clone()
        };
        front.cut.low.y = center.y - 45.0;
        self.time("town-from-the-south", &front);
        // The most crowded landblock outdoors.
        let mut crowd = std::collections::HashMap::<u32, usize>::new();
        for t in things
            .iter()
            .filter(|t| t.kind != placements::HOOK && t.cell & 0xFFFF < 0x100)
        {
            if t.first <= look.month && t.last >= look.month {
                *crowd.entry(t.cell >> 16).or_default() += 1;
            }
        }
        if let Some((&block, n)) = crowd.iter().max_by_key(|(b, n)| (**n, **b)) {
            println!("crowded   {block:04X} with {n} things outdoors");
            let at = world(block << 16, Vec3::new(96.0, 96.0, 0.0));
            let z = things
                .iter()
                .filter(|t| t.cell >> 16 == block && t.cell & 0xFFFF < 0x100)
                .map(|t| f64::from(t.frame.origin.z))
                .fold(0.0, f64::max);
            let eye = DVec3::new(at.x - 130.0, at.y - 150.0, z + 70.0);
            let crowded = Look {
                camera: Camera::Free {
                    eye,
                    heading: 41.0,
                    pitch: -22.0,
                    fov: 60.0,
                },
                ..look.clone()
            };
            self.time("crowd", &crowded);
        }
        let high = Look {
            camera: Camera::Free {
                eye: center + DVec3::new(-3_000.0, -4_000.0, 2_200.0),
                heading: 35.0,
                pitch: -25.0,
                fov: 60.0,
            },
            ..look.clone()
        };
        self.time("high", &high);
        for block in [0x00D1, 0x8803, 0x01D9, 0x0007] {
            let mut below = Look {
                place: Place::Dungeon(block),
                ..look.clone()
            };
            let t = Instant::now();
            self.settle(&below);
            println!("read      {:>8.1} ms  dungeon {block:04X}", ms(t));
            let Some((low, high)) = self.stage.dungeon(block) else {
                continue;
            };
            let size = high - low;
            below.camera = Camera::Flat {
                side: Side::Top,
                turns: 0,
                center: (low + high) * 0.5,
                height: size.y.max(size.x * 0.625) * 1.1,
            };
            self.time(&format!("dungeon-{block:04X}"), &below);
        }

        println!("--");
        // Nothing changed.
        self.settle(&free);
        let t = Instant::now();
        let mut drawn = 0;
        for _ in 0..10_000 {
            drawn += u32::from(self.stage.draw(&free, SIZE));
        }
        println!(
            "idle      {:>8.3} us  a call, {drawn} pictures drawn",
            ms(t) / 10.0
        );
        // One edit.
        if let Some((i, thing)) = things
            .iter()
            .enumerate()
            .find(|(_, t)| t.cell >> 16 == 0xA9B4 && t.model.is_some() && t.cell & 0xFFFF < 0x100)
        {
            let before = self.stage.work();
            let mut times = Vec::new();
            for k in 0..100u8 {
                let mut thing = *thing;
                thing.frame.origin.x += f32::from(k) * 0.1 + 0.1;
                let t = Instant::now();
                self.stage.set(i as u64, Some(thing));
                assert!(self.stage.draw(&free, SIZE), "an edit is a new picture");
                self.done();
                times.push(ms(t));
            }
            let after = self.stage.work();
            let (m, worst) = middle(&mut times);
            println!(
                "edit      {m:>8.2} ms  worst {worst:.2}; {} things in {} writes, {} bytes for {} edits",
                after.things - before.things,
                after.writes - before.writes,
                after.bytes - before.bytes,
                times.len()
            );
            self.stage.set(i as u64, Some(*thing));
        }
        // Another month.
        for (name, look) in [("town", &free), ("island", look)] {
            self.settle(look);
            let mut times = Vec::new();
            for month in 0..=look.month {
                let look = Look {
                    month,
                    ..look.clone()
                };
                let t = Instant::now();
                self.stage.draw(&look, SIZE);
                self.done();
                times.push(ms(t));
            }
            let (m, worst) = middle(&mut times);
            println!(
                "month     {m:>8.2} ms  worst {worst:.2}  over the {name}, all months in turn"
            );
        }
        // Picks.
        self.settle(&free);
        let mut times = Vec::new();
        for i in 0..200 {
            let at = [40 + i * 7, 300 + (i * 37) % 600];
            let t = Instant::now();
            let _ = self.stage.pick(at);
            times.push(ms(t));
        }
        let (m, worst) = middle(&mut times);
        println!("pick      {m:>8.2} ms  worst {worst:.2}");
        let t = Instant::now();
        let some = self.stage.pick_box([200, 200], [1400, 900]);
        println!("box       {:>8.2} ms  {} things", ms(t), some.len());
        // A month's work, seen on the whole island.
        let mut news = look.clone();
        for (month, name) in [(look.month, "last-month"), (look.month / 2, "middle-month")] {
            news.month = month;
            news.whens[When::Gone as usize].shown = true;
            self.settle(&news);
            self.save(&format!("island-{name}"));
        }
        // Houses with their roofs off, and what stands in one selected.
        let mut open = top(110.0);
        open.cut.above_ground = Some(3.0);
        self.settle(&open);
        self.save("houses-without-roofs");
        for what in self.stage.pick_box([780, 250], [980, 460]) {
            if let What::Thing(number) = what {
                let thing = usize::try_from(number).ok().and_then(|i| things.get(i));
                let selected = thing.map(|t| Thing {
                    selected: true,
                    ..*t
                });
                self.stage.set(number, selected);
            } else {
                self.stage.mark(what, true, false);
            }
        }
        self.settle(&open);
        self.save("selected-from-above");
        self.settle(&free);
        self.save("selected");
        // The same street with half of it see-through.
        for (i, thing) in things
            .iter()
            .enumerate()
            .filter(|(i, t)| i % 2 == 0 && t.cell >> 16 == 0xA9B4)
        {
            self.stage.set(
                i as u64,
                Some(Thing {
                    ghost: true,
                    ..*thing
                }),
            );
        }
        self.settle(&street);
        self.save("ghosts");
    }

    /// Keep the picture last drawn as `<name>.png`.
    fn save(&self, name: &str) {
        let path = self.pictures.join(format!("{name}.png"));
        save(&self.device, &self.queue, self.stage.texture(), &path);
    }
}

/// The middle of `times` and the longest.
fn middle(times: &mut [f64]) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[times.len() - 1])
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// The machine's graphics card, with no more than wgpu's default limits.
fn device() -> Result<(wgpu::Device, wgpu::Queue, String), String> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu {
        return Err("only a graphics card's times say anything".to_owned());
    }
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|e| e.to_string())?;
    Ok((device, queue, format!("{} ({:?})", info.name, info.backend)))
}

fn save(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, path: &Path) {
    let (w, h) = (texture.width(), texture.height());
    let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("picture"),
        size: u64::from(row) * u64::from(h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the card answers");
    let bytes = buffer.slice(..).get_mapped_range().expect("read back");
    let tight: Vec<u8> = bytes
        .chunks(row as usize)
        .flat_map(|r| &r[..w as usize * 4])
        .copied()
        .collect();
    let file = std::fs::File::create(path).expect("a file for the picture");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&tight))
        .expect("write the picture");
}
