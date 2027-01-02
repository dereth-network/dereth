//! The view's side of the graphics card: the world it keeps there, and how a picture is made of
//! it.
//!
//! A picture is one submission. The card itself chooses what of the world is in it
//! (`choose.wgsl`), draws that in a handful of draws whose lengths it wrote itself
//! (`draw.wgsl`), and finishes it (`finish.wgsl`); the processor's part is the same however much
//! stands in the world. Beside each point's color a second target keeps the number of what is
//! drawn there, which is what the pointer asks (`point.wgsl`).

use std::num::NonZeroU64;
use std::ops::Range;
use std::time::{Duration, Instant};

use bytemuck::Pod;
use glam::DVec2;
use wgpu::util::DeviceExt as _;
use wgpu::{BindingType, ShaderStages};

use crate::color::Mask;
use crate::frame::Frame;
use crate::kept::News;
use crate::land::{Form, Land, Pictures};
use crate::thing::Record;

/// The picture's form: colors as they are stored, for a host that composes them so.
pub const PICTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Uint;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const CHOSEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// How many samples each point is drawn with, and where in the point each of them looks, which
/// is the same on every card.
const SAMPLES: u32 = 4;
const LOOKS: [DVec2; SAMPLES as usize] = [
    DVec2::new(0.375, 0.125),
    DVec2::new(0.875, 0.375),
    DVec2::new(0.125, 0.625),
    DVec2::new(0.625, 0.875),
];

/// How many faces one entry of a list draws.
const RUN: u32 = 32;
/// The lists of what is drawn, in the order of [`List`]: the name the shaders know each by, how
/// many entries it holds, and how many corners an entry draws.
const LISTS: [(&str, u32, u32); 6] = [
    ("SOLID", 1 << 20, 3 * RUN),
    ("SOFT", 1 << 18, 3 * RUN),
    ("CARRIED", 1 << 14, 3 * RUN),
    ("CHOSEN", 1 << 17, 3 * RUN),
    ("MARKS", 1 << 19, 96),
    ("PATCHES", 1 << 14, 576),
];

/// A list, by its place among them all.
#[derive(Clone, Copy)]
enum List {
    Solid,
    Soft,
    Carried,
    Chosen,
    Marks,
    Patches,
}

impl List {
    /// Where the draw of the whole list is in the tally.
    const fn draw(self) -> u64 {
        self as u64 * 16
    }
}

/// Where the counts begin in the tally, after the draws' lengths, and how many there are: one for
/// each landblock and then one for each landblock's dungeon, and each is of everything, of what is
/// new, of what is changed and of what is gone.
const COUNTS: usize = 32;
const COUNTED: u32 = 2 * 65_536;
const TALLY: u64 = COUNTS as u64 + 4 * COUNTED as u64;
/// How many patches of land there are to choose from, of all four sizes.
const ALL_PATCHES: u32 = 65_536 + 16_384 + 4_096 + 1_024;
/// How many a group of the choosing shaders does, and how many groups there are beside those of
/// the things.
const GROUP: u32 = 64;
const GROUPS: u32 = (COUNTED + ALL_PATCHES) / GROUP;
/// Into how many rows the groups are cut to add up what they have.
const ROWS: u32 = 128;
/// Where among the levels of patches begin the parts of a landblock that show its smallest squares,
/// where those are smaller than a cell.
const PARTS: u32 = 4;

/// What the shaders and the draws agree on, in the shaders' language.
fn agreed() -> String {
    let mut first = 0;
    let mut out = format!(
        "const RUN: u32 = {RUN}u;\nconst GROUP: u32 = {GROUP}u;\nconst COUNTS: u32 = {COUNTS}u;\n\
         const COUNTED: u32 = {COUNTED}u;\nconst ALL_PATCHES: u32 = {ALL_PATCHES}u;\n\
         const PARTS: u32 = {PARTS}u;\nconst ROWS: u32 = {ROWS}u;\n"
    );
    for (i, (name, room, _)) in LISTS.iter().enumerate() {
        out += &format!("const {name} = List({i}u, {first}u, {room}u);\n");
        first += room;
    }
    out
}

/// How a land of the form `form` is laid out, in the shaders' language.
fn laid_out(form: Form) -> String {
    format!(
        "const STEPS: u32 = {}u;\nconst SQUARES: u32 = {}u;\nconst SIDE: u32 = {}u;\n\
         const SPAN: f32 = {:?};\nconst ROAD: f32 = {:?};\nconst WORDS: u32 = {}u;\n\
         const LOOKS: u32 = {}u;\n",
        form.steps,
        form.squares(),
        form.side(),
        form.span(),
        form.road,
        form.words(),
        form.looks(),
    )
}

/// What the picture shows in one of its points.
pub(crate) struct Seen {
    /// The number of what is drawn there.
    pub id: u32,
    /// Where in the picture exactly it was seen, and how near it is there.
    pub at: DVec2,
    pub depth: f32,
}

/// The host's device, and a count of what went to it.
#[derive(Clone)]
pub(crate) struct Line {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sent: u64,
}

impl Line {
    fn write(&mut self, buffer: &wgpu::Buffer, at: u64, bytes: &[u8]) {
        self.sent += bytes.len() as u64;
        self.queue.write_buffer(buffer, at, bytes);
    }

    /// Wait until the card has taken `part`, just written, and say how many bytes that was.
    fn send(&self, part: &[u8]) -> u64 {
        let sent = wgpu::PollType::Wait {
            submission_index: self.queue.submit([]),
            timeout: None,
        };
        // A device that is lost takes nothing more, and tells its host itself.
        let _ = self.device.poll(sent);
        part.len() as u64
    }

    /// Wait until the card has done all it was asked; nothing when it is lost. It mostly has in a
    /// tenth of a millisecond, but where every core is busy a thread that sleeps until then is
    /// woken many milliseconds later. So it is looked for first, and slept for only after that.
    fn finish(&self) -> Option<()> {
        const SOON: Duration = Duration::from_millis(2);
        let since = Instant::now();
        while since.elapsed() < SOON {
            let state = self.device.poll(wgpu::PollType::Poll).ok()?;
            if state.is_queue_empty() {
                return Some(());
            }
            std::hint::spin_loop();
        }
        let done = self.device.poll(wgpu::PollType::wait_indefinitely());
        done.ok().map(|_| ())
    }

    /// Put all of `from` at the beginning of `to`, a longer one, before anything more is written.
    fn copy(&self, from: &wgpu::Buffer, to: &wgpu::Buffer) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(from, 0, to, 0, from.size());
        self.queue.submit([encoder.finish()]);
    }

    fn storage(&self, name: &str, bytes: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::INDIRECT,
            mapped_at_creation: false,
        })
    }

    /// The most bytes a row can have.
    fn most(&self) -> usize {
        let limits = self.device.limits();
        let most = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        usize::try_from(most).unwrap_or(usize::MAX)
    }
}

/// A row of records on the card. A row that outgrows its buffer gets one twice as long, and the
/// card itself moves what it holds there.
struct Row {
    name: &'static str,
    buffer: wgpu::Buffer,
}

impl Row {
    fn new(line: &Line, name: &'static str, bytes: u64) -> Self {
        Self {
            name,
            buffer: line.storage(name, bytes),
        }
    }

    /// Bring the card's copy of `all` up to date in `runs`, which is everywhere they differ. Says
    /// whether the row is another buffer now. What the card can't hold at all is left out.
    fn write<T: Pod>(&mut self, line: &mut Line, all: &[T], runs: &[Range<usize>]) -> bool {
        let bytes = |records: usize| (records * size_of::<T>()) as u64;
        let most = line.most() / size_of::<T>();
        let len = all.len().min(most);
        let grows = bytes(len) > self.buffer.size();
        if grows {
            let room = bytes(len.next_power_of_two().min(most));
            let old = std::mem::replace(&mut self.buffer, line.storage(self.name, room));
            line.copy(&old, &self.buffer);
        }
        for run in runs {
            let part = &all[run.start.min(len)..run.end.min(len)];
            if !part.is_empty() {
                let part = bytemuck::cast_slice(part);
                line.write(&self.buffer, bytes(run.start), part);
            }
        }
        grows
    }

    /// How many records of `each` bytes it holds.
    fn room(&self, each: usize) -> usize {
        usize::try_from(self.buffer.size()).unwrap_or(usize::MAX) / each
    }
}

/// A bit for each landblock number.
pub(crate) type Blocks = [u32; 65_536 / 32];

/// How much of a land the card is given at a time, in bytes.
const PART: usize = 4 << 20;

/// A whole land on the card: its words, and its color and slope as pictures. It is put there
/// from the thread that read it and a part at a time, so that no picture waits for it.
pub(crate) struct Ground {
    words: wgpu::Buffer,
    color: wgpu::Texture,
    slope: wgpu::Texture,
    form: Form,
    /// The shaders for its form, when the land before it had another.
    means: Option<Box<Means>>,
    sent: u64,
}

impl Ground {
    /// No land yet. A shader that reads past the end of what is there finds nothing.
    fn none(line: &Line) -> Self {
        Self {
            words: line.storage("stage land", 256),
            color: whole(line, "stage ground", wgpu::TextureFormat::Rgba8Unorm, 1),
            slope: whole(line, "stage slopes", wgpu::TextureFormat::Rg16Float, 1),
            form: Form::default(),
            means: None,
            sent: 0,
        }
    }

    /// `land`, where one of the form `was` lay.
    pub fn new(line: &Line, land: &Land, pictures: &Pictures, was: Form) -> Self {
        let words: &[u8] = bytemuck::cast_slice(&land.words);
        // LINT-OK: a few thousand points.
        #[allow(clippy::cast_possible_truncation)]
        let side = land.form.picture() as u32;
        let mut out = Self {
            words: line.storage("stage land", words.len() as u64),
            color: whole(line, "stage ground", wgpu::TextureFormat::Rgba8Unorm, side),
            slope: whole(line, "stage slopes", wgpu::TextureFormat::Rg16Float, side),
            form: land.form,
            means: (land.form != was).then(|| Box::new(Means::new(&line.device, land.form))),
            sent: 0,
        };
        for (i, part) in (0..).zip(words.chunks(PART)) {
            line.queue.write_buffer(&out.words, i * PART as u64, part);
            out.sent += line.send(part);
        }
        let color = pictures.color.iter().map(|p| bytemuck::cast_slice(p));
        let slope = pictures.slope.iter().map(|p| bytemuck::cast_slice(p));
        let color = (0..).zip(color).map(|(size, p)| (&out.color, size, p));
        let slope = (0..).zip(slope).map(|(size, p)| (&out.slope, size, p));
        for (texture, mip_level, points) in color.chain(slope) {
            let points: &[u8] = points;
            let row = 4 * (side >> mip_level);
            let mut y = 0;
            for part in points.chunks(PART - PART % row as usize) {
                // LINT-OK: some rows of a picture.
                #[allow(clippy::cast_possible_truncation)]
                let rows = part.len() as u32 / row;
                line.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level,
                        origin: wgpu::Origin3d { x: 0, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    part,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                    extent([row / 4, rows]),
                );
                out.sent += line.send(part);
                y += rows;
            }
        }
        out
    }
}

/// A picture of the whole land with every smaller size of itself.
fn whole(line: &Line, name: &str, format: wgpu::TextureFormat, side: u32) -> wgpu::Texture {
    line.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size: extent([side, side]),
        mip_level_count: side.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Room for what the choosing shaders remember: a word for everything they ask, as many things
/// as `things` holds among it, and a share for each group and each row of them.
fn asked(line: &Line, things: &Row) -> [wgpu::Buffer; 2] {
    let groups =
        (things.room(size_of::<Record>()) as u64).div_ceil(GROUP.into()) + u64::from(GROUPS);
    [
        line.storage("stage ways", groups * u64::from(GROUP) * 4),
        line.storage(
            "stage shares",
            (groups + u64::from(ROWS)) * 4 * LISTS.len() as u64,
        ),
    ]
}

/// The world on the card, and the means to draw it.
pub(crate) struct Card {
    line: Line,
    things: Row,
    models: Row,
    corners: Row,
    faces: Row,
    masks: Row,
    bits: Row,
    marked: wgpu::Buffer,
    ground: Ground,
    smoothly: wgpu::Sampler,
    frame: wgpu::Buffer,
    told: Option<Frame>,
    lists: wgpu::Buffer,
    tally: wgpu::Buffer,
    /// What the choosing shaders remember of everything they ask, and of each group of it.
    ways: wgpu::Buffer,
    shares: wgpu::Buffer,
    /// The tally's draws, each with nothing to draw yet.
    blank: wgpu::Buffer,
    means: Means,
    /// The buffers as the shaders are given them; none while one was exchanged for a larger.
    groups: Option<Groups>,
    canvas: Canvas,
}

struct Groups {
    world: wgpu::BindGroup,
    choose: wgpu::BindGroup,
    draw: wgpu::BindGroup,
}

/// What a picture is drawn on.
struct Canvas {
    size: [u32; 2],
    color: wgpu::TextureView,
    drawn: wgpu::TextureView,
    ids: wgpu::TextureView,
    depth: wgpu::TextureView,
    chosen_color: wgpu::TextureView,
    chosen: wgpu::TextureView,
    picture: wgpu::Texture,
    shown: wgpu::TextureView,
    finish: wgpu::BindGroup,
}

/// The shaders, ready to run over land of one form.
struct Means {
    world: wgpu::BindGroupLayout,
    choose: wgpu::BindGroupLayout,
    draw: wgpu::BindGroupLayout,
    finish: wgpu::BindGroupLayout,
    point: wgpu::BindGroupLayout,
    ask_things: wgpu::ComputePipeline,
    ask_counts: wgpu::ComputePipeline,
    ask_land: wgpu::ComputePipeline,
    add_groups: wgpu::ComputePipeline,
    add_rows: wgpu::ComputePipeline,
    add_up: wgpu::ComputePipeline,
    begin: wgpu::ComputePipeline,
    fill: wgpu::ComputePipeline,
    find_one: wgpu::ComputePipeline,
    find_all: wgpu::ComputePipeline,
    land: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    soft: wgpu::RenderPipeline,
    carried: wgpu::RenderPipeline,
    marks: wgpu::RenderPipeline,
    chosen: wgpu::RenderPipeline,
    chosen_marks: wgpu::RenderPipeline,
    finished: wgpu::RenderPipeline,
}

impl Card {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let line = Line {
            device,
            queue,
            sent: 0,
        };
        let means = Means::new(&line.device, Form::default());
        let entries: u64 = LISTS.iter().map(|l| u64::from(l.1)).sum();
        let device = &line.device;
        let blank: Vec<u32> = LISTS
            .iter()
            .flat_map(|(_, _, corners)| [*corners, 0, 0, 0])
            .chain(std::iter::repeat(0))
            .take(COUNTS)
            .collect();
        let blank = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage blank draws"),
            contents: bytemuck::cast_slice(&blank),
            usage: wgpu::BufferUsages::COPY_SRC,
        });
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage frame"),
            size: size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let smoothly = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stage smoothly"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let canvas = Canvas::new(device, &means, &smoothly, [1, 1]);
        let things = Row::new(&line, "stage things", 48 << 16);
        let [ways, shares] = asked(&line, &things);
        Self {
            things,
            models: Row::new(&line, "stage models", 32 << 12),
            corners: Row::new(&line, "stage corners", 20 << 18),
            faces: Row::new(&line, "stage faces", 20 << 18),
            masks: Row::new(&line, "stage masks", size_of::<Mask>() as u64 * 256),
            bits: Row::new(&line, "stage bits", 4 << 17),
            marked: line.storage("stage marked", size_of::<Blocks>() as u64),
            ground: Ground::none(&line),
            smoothly,
            frame,
            told: None,
            lists: line.storage("stage lists", entries * 8),
            tally: line.storage("stage tally", TALLY * 4),
            ways,
            shares,
            blank,
            means,
            groups: None,
            canvas,
            line,
        }
    }

    /// The most bytes the card can keep of one row.
    pub fn most(&self) -> usize {
        self.line.most()
    }

    /// Whether the device takes everything and draws nothing.
    pub fn is_imaginary(&self) -> bool {
        self.line.device.adapter_info().backend == wgpu::Backend::Noop
    }

    /// The most points a picture can have along a side.
    pub fn longest(&self) -> u32 {
        self.line.device.limits().max_texture_dimension_2d
    }

    /// The device, for a thread that puts something on the card itself.
    pub fn line(&self) -> Line {
        self.line.clone()
    }

    /// How many bytes have gone to the card.
    pub const fn sent(&self) -> u64 {
        self.line.sent
    }

    /// The picture last drawn.
    pub const fn picture(&self) -> &wgpu::TextureView {
        &self.canvas.shown
    }

    /// The picture last drawn, as a texture to copy from.
    pub const fn texture(&self) -> &wgpu::Texture {
        &self.canvas.picture
    }

    /// The things of these runs of slots are `all`'s now.
    pub fn write_things(&mut self, all: &[Record], runs: &[Range<usize>]) {
        if self.things.write(&mut self.line, all, runs) {
            [self.ways, self.shares] = asked(&self.line, &self.things);
            self.groups = None;
        }
    }

    /// How many slots the card has.
    pub fn slots(&self) -> usize {
        self.things.room(size_of::<Record>())
    }

    pub fn write_models(&mut self, news: &News<'_>) {
        let line = &mut self.line;
        let grown = [
            self.models.write(line, news.models.0, &news.models.1),
            self.corners.write(line, news.corners.0, &news.corners.1),
            self.faces.write(line, news.faces.0, &news.faces.1),
            self.masks.write(line, news.masks.0, &news.masks.1),
        ];
        if grown.contains(&true) {
            self.groups = None;
        }
    }

    /// These words of `all` are otherwise now: a bit for each slot whose thing is faint, and
    /// after those which rooms belong to buildings.
    pub fn write_bits(&mut self, all: &[u32], run: Range<usize>) {
        if self.bits.write(&mut self.line, all, &[run]) {
            self.groups = None;
        }
    }

    /// The land of these landblocks is marked, and of no others.
    pub fn write_marked(&mut self, blocks: &Blocks) {
        self.line
            .write(&self.marked, 0, bytemuck::cast_slice(blocks));
    }

    /// The land is `ground` from now on.
    pub fn stand_on(&mut self, mut ground: Ground) {
        self.line.sent += ground.sent;
        if ground.form != self.ground.form {
            let means = ground.means.take().map(|m| *m);
            self.means = means.unwrap_or_else(|| Means::new(&self.line.device, ground.form));
            // The picture stays the one that is shown somewhere already.
            let (device, canvas) = (&self.line.device, &mut self.canvas);
            canvas.finish = finish(
                device,
                &self.means,
                &self.smoothly,
                [&canvas.drawn, &canvas.ids, &canvas.chosen],
            );
        }
        self.ground = ground;
        self.groups = None;
    }

    /// Draw a picture of `size` as `frame` says, `slots` things to choose from.
    pub fn draw(&mut self, frame: &Frame, size: [u32; 2], slots: usize) {
        if self.told.as_ref() != Some(frame) {
            self.line.write(&self.frame, 0, bytemuck::bytes_of(frame));
            self.told = Some(*frame);
        }
        if self.canvas.size != size {
            self.canvas = Canvas::new(&self.line.device, &self.means, &self.smoothly, size);
        }
        if self.groups.is_none() {
            self.groups = Some(self.bind());
        }
        let Some(groups) = &self.groups else { return };
        let (means, canvas) = (&self.means, &self.canvas);
        let label = Some("stage");
        let mut encoder = self
            .line
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label });

        let draws = self.blank.size();
        encoder.copy_buffer_to_buffer(&self.blank, 0, &self.tally, 0, draws);
        encoder.clear_buffer(&self.tally, draws, None);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label,
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &groups.world, &[]);
            pass.set_bind_group(1, &groups.choose, &[]);
            let things = u32::try_from(slots).unwrap_or(0).div_ceil(GROUP);
            for (means, groups) in [
                (&means.ask_things, things),
                (&means.ask_counts, COUNTED / GROUP),
                (&means.ask_land, ALL_PATCHES / GROUP),
                (&means.add_groups, (things + GROUPS).div_ceil(GROUP)),
                (&means.add_rows, 1),
                (&means.add_up, 1),
                (&means.begin, 1),
                (&means.fill, things + GROUPS),
            ] {
                pass.set_pipeline(means);
                pass.dispatch_workgroups(groups, 1, 1);
            }
        }
        {
            let clear = |view, resolve_target, store| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label,
                color_attachments: &[
                    clear(&canvas.color, Some(&canvas.drawn), wgpu::StoreOp::Discard),
                    clear(&canvas.ids, None, wgpu::StoreOp::Store),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &canvas.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &groups.world, &[]);
            pass.set_bind_group(1, &groups.draw, &[]);
            for (means, list) in [
                (&means.solid, List::Solid),
                (&means.land, List::Patches),
                (&means.soft, List::Soft),
                (&means.carried, List::Carried),
                (&means.marks, List::Marks),
            ] {
                pass.set_pipeline(means);
                pass.draw_indirect(&self.tally, list.draw());
            }
        }
        if frame.shows & crate::frame::show::OUTLINES != 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &canvas.chosen_color,
                    depth_slice: None,
                    resolve_target: Some(&canvas.chosen),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &groups.world, &[]);
            pass.set_bind_group(1, &groups.draw, &[]);
            pass.set_pipeline(&means.chosen);
            pass.draw_indirect(&self.tally, List::Chosen.draw());
            pass.set_pipeline(&means.chosen_marks);
            pass.draw_indirect(&self.tally, List::Marks.draw());
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &canvas.shown,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &groups.world, &[]);
            pass.set_bind_group(1, &canvas.finish, &[]);
            pass.set_pipeline(&means.finished);
            pass.draw(0..3, 0..1);
        }
        self.line.queue.submit([encoder.finish()]);
    }

    /// The nearest thing the picture shows in the point `at`; nothing where it shows nothing.
    pub fn find_one(&self, at: [u32; 2]) -> Option<Seen> {
        let found = self.find(&self.means.find_one, [at[0], at[1], 0, 0], 3, [1, 1])?;
        let corner = DVec2::new(f64::from(at[0]), f64::from(at[1]));
        (found[0] != 0).then(|| Seen {
            id: found[0],
            at: corner + LOOKS[found[2] as usize % LOOKS.len()],
            depth: f32::from_bits(found[1]),
        })
    }

    /// The numbers of what the picture shows in the point `at` and in those up to `reach` points
    /// beside, above or below it, the nearest points first. Where it shows nothing there is none.
    pub fn find_near(&self, at: [u32; 2], reach: u32) -> Vec<u32> {
        let side = 2 * reach + 1;
        let area = [at[0], at[1], reach, 0];
        let words = u64::from(3 + side * side);
        let found = self.find(&self.means.find_one, area, words, [1, 1]);
        let found = found.unwrap_or_default();
        let around = found.iter().skip(3).zip(0..);
        let mut near: Vec<(u32, u32)> = around
            .filter(|(id, _)| **id != 0)
            .map(|(id, i)| {
                let off = [i % side, i / side].map(|v| v.abs_diff(reach));
                (off[0] * off[0] + off[1] * off[1], *id)
            })
            .collect();
        near.sort_by_key(|n| n.0);
        let one = found.first().copied().filter(|id| *id != 0);
        one.into_iter()
            .chain(near.into_iter().map(|n| n.1))
            .collect()
    }

    /// The slots of everything that shows between `from` and `to`.
    pub fn find_all(&self, from: [u32; 2], to: [u32; 2], slots: usize) -> Vec<u32> {
        let words = slots.div_ceil(32).max(1);
        let groups = [0, 1].map(|i| (to[i] - from[i]).div_ceil(8));
        let area = [from[0], from[1], to[0], to[1]];
        let found = self.find(&self.means.find_all, area, words as u64, groups);
        let bits = |(i, word): (usize, u32)| {
            // LINT-OK: as many slots as the card has.
            #[allow(clippy::cast_possible_truncation)]
            let first = i as u32 * 32;
            (0..32)
                .filter(move |b| word >> b & 1 != 0)
                .map(move |b| first + b)
        };
        found
            .into_iter()
            .flatten()
            .enumerate()
            .flat_map(bits)
            .collect()
    }

    /// Run `means` over the last picture's points and wait for the `words` it finds.
    fn find(
        &self,
        means: &wgpu::ComputePipeline,
        area: [u32; 4],
        words: u64,
        groups: [u32; 2],
    ) -> Option<Vec<u32>> {
        let device = &self.line.device;
        let area = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage area"),
            contents: bytemuck::cast_slice(&area),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let found = self.line.storage("stage found", words * 4);
        let back = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage found, to read"),
            size: words * 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = bind(
            device,
            "stage point",
            &self.means.point,
            &[
                area.as_entire_binding(),
                wgpu::BindingResource::TextureView(&self.canvas.ids),
                wgpu::BindingResource::TextureView(&self.canvas.depth),
                found.as_entire_binding(),
            ],
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("stage point"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("stage point"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &group, &[]);
            pass.set_pipeline(means);
            pass.dispatch_workgroups(groups[0], groups[1], 1);
        }
        encoder.copy_buffer_to_buffer(&found, 0, &back, 0, words * 4);
        self.line.queue.submit([encoder.finish()]);
        let all = back.slice(..);
        all.map_async(wgpu::MapMode::Read, |_| {});
        self.line.finish()?;
        let view = all.get_mapped_range().ok()?;
        Some(bytemuck::pod_collect_to_vec(&view[..]))
    }

    fn bind(&self) -> Groups {
        let device = &self.line.device;
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (ground, slopes) = (view(&self.ground.color), view(&self.ground.slope));
        Groups {
            world: bind(
                device,
                "stage world",
                &self.means.world,
                &[
                    self.frame.as_entire_binding(),
                    self.things.buffer.as_entire_binding(),
                    self.models.buffer.as_entire_binding(),
                    self.ground.words.as_entire_binding(),
                ],
            ),
            choose: bind(
                device,
                "stage choose",
                &self.means.choose,
                &[
                    self.bits.buffer.as_entire_binding(),
                    self.lists.as_entire_binding(),
                    self.tally.as_entire_binding(),
                    self.ways.as_entire_binding(),
                    self.shares.as_entire_binding(),
                ],
            ),
            draw: bind(
                device,
                "stage draw",
                &self.means.draw,
                &[
                    self.lists.as_entire_binding(),
                    self.tally.as_entire_binding(),
                    self.faces.buffer.as_entire_binding(),
                    self.corners.buffer.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&ground),
                    wgpu::BindingResource::TextureView(&slopes),
                    wgpu::BindingResource::Sampler(&self.smoothly),
                    self.masks.buffer.as_entire_binding(),
                    self.marked.as_entire_binding(),
                ],
            ),
        }
    }
}

impl Canvas {
    fn new(device: &wgpu::Device, means: &Means, smoothly: &wgpu::Sampler, size: [u32; 2]) -> Self {
        let texture = |name, format, sample_count, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(name),
                size: extent(size),
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let none = wgpu::TextureUsages::empty();
        let drawn = view(&texture("stage drawn", PICTURE_FORMAT, 1, read));
        let ids = view(&texture("stage ids", ID_FORMAT, SAMPLES, read));
        let chosen = view(&texture("stage chosen", CHOSEN_FORMAT, 1, read));
        let picture = texture(
            "stage picture",
            PICTURE_FORMAT,
            1,
            read | wgpu::TextureUsages::COPY_SRC,
        );
        Self {
            size,
            color: view(&texture("stage color", PICTURE_FORMAT, SAMPLES, none)),
            depth: view(&texture("stage depth", DEPTH_FORMAT, SAMPLES, read)),
            chosen_color: view(&texture("stage chosen", CHOSEN_FORMAT, SAMPLES, none)),
            finish: finish(device, means, smoothly, [&drawn, &ids, &chosen]),
            shown: view(&picture),
            drawn,
            ids,
            chosen,
            picture,
        }
    }
}

/// What the last step puts together, as `means` are given it.
fn finish(
    device: &wgpu::Device,
    means: &Means,
    smoothly: &wgpu::Sampler,
    [drawn, ids, chosen]: [&wgpu::TextureView; 3],
) -> wgpu::BindGroup {
    bind(
        device,
        "stage finish",
        &means.finish,
        &[
            wgpu::BindingResource::TextureView(drawn),
            wgpu::BindingResource::TextureView(ids),
            wgpu::BindingResource::TextureView(chosen),
            wgpu::BindingResource::Sampler(smoothly),
        ],
    )
}

impl Means {
    #[allow(clippy::too_many_lines)] // one list of what there is
    fn new(device: &wgpu::Device, form: Form) -> Self {
        let agreed = laid_out(form) + &agreed();
        let shaders = |name, parts: &[&str]| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(parts.concat().into()),
            })
        };
        let world_text = concat!(include_str!("shaders/world.wgsl"), "\n");
        let choose_text = shaders(
            "stage choose",
            &[world_text, &agreed, include_str!("shaders/choose.wgsl")],
        );
        let draw_text = shaders(
            "stage draw",
            &[world_text, &agreed, include_str!("shaders/draw.wgsl")],
        );
        let finish_text = shaders(
            "stage finish",
            &[world_text, &agreed, include_str!("shaders/finish.wgsl")],
        );
        let point_text = shaders("stage point", &[include_str!("shaders/point.wgsl")]);

        let (vertex, both, compute) = (
            ShaderStages::VERTEX,
            ShaderStages::VERTEX_FRAGMENT,
            ShaderStages::COMPUTE,
        );
        let fragment = ShaderStages::FRAGMENT;
        let all = both | compute;
        let world = layout(
            device,
            "stage world",
            &[
                (all, uniform(size_of::<Frame>())),
                (vertex | compute, storage(true)),
                (vertex | compute, storage(true)),
                (all, storage(true)),
            ],
        );
        let choose = layout(
            device,
            "stage choose",
            &[
                (compute, storage(true)),
                (compute, storage(false)),
                (compute, storage(false)),
                (compute, storage(false)),
                (compute, storage(false)),
            ],
        );
        let draw = layout(
            device,
            "stage draw",
            &[
                (vertex, storage(true)),
                (vertex, storage(true)),
                (vertex, storage(true)),
                (vertex, storage(true)),
                (fragment, PICTURE_BINDING),
                (fragment, PICTURE_BINDING),
                (fragment, SMOOTHLY),
                (fragment, storage(true)),
                (both, storage(true)),
            ],
        );
        let finish = layout(
            device,
            "stage finish",
            &[
                (fragment, PICTURE_BINDING),
                (fragment, samples(wgpu::TextureSampleType::Uint)),
                (fragment, PICTURE_BINDING),
                (fragment, SMOOTHLY),
            ],
        );
        let point = layout(
            device,
            "stage point",
            &[
                (compute, uniform(16)),
                (compute, samples(wgpu::TextureSampleType::Uint)),
                (compute, samples(wgpu::TextureSampleType::Depth)),
                (compute, storage(false)),
            ],
        );

        let choosing = together(device, &[&world, &choose]);
        let compute = |layout: &wgpu::PipelineLayout, module, entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(layout),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pointing = together(device, &[&point]);
        let drawing = together(device, &[&world, &draw]);
        let finishing = together(device, &[&world, &finish]);
        let render = |a: &Drawing<'_>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(a.vertex),
                layout: Some(a.layout),
                vertex: wgpu::VertexState {
                    module: a.module,
                    entry_point: Some(a.vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: a.one_sided.then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: a.deep.then(|| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: a.samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: a.module,
                    entry_point: Some(a.fragment),
                    compilation_options: Default::default(),
                    targets: a.targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let target = |format, write_mask| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask,
            })
        };
        let every = wgpu::ColorWrites::ALL;
        let numbered = [target(PICTURE_FORMAT, every), target(ID_FORMAT, every)];
        // What is held is seen, but the pointer finds what is behind it.
        let unnumbered = [
            target(PICTURE_FORMAT, every),
            target(ID_FORMAT, wgpu::ColorWrites::empty()),
        ];
        let mask = [target(CHOSEN_FORMAT, every)];
        let shown = [target(PICTURE_FORMAT, every)];
        let base = Drawing {
            layout: &drawing,
            module: &draw_text,
            vertex: "vs_solid",
            fragment: "fs_side",
            targets: &numbered,
            samples: SAMPLES,
            one_sided: true,
            deep: true,
        };
        let land = Drawing {
            vertex: "vs_land",
            fragment: "fs_land",
            one_sided: false,
            ..base
        };
        let soft = Drawing {
            vertex: "vs_soft",
            fragment: "fs_soft",
            ..base
        };
        let carried = Drawing {
            vertex: "vs_carried",
            targets: &unnumbered,
            ..soft
        };
        let marks = Drawing {
            vertex: "vs_mark",
            fragment: "fs_mark",
            one_sided: false,
            ..base
        };
        let chosen = Drawing {
            vertex: "vs_chosen",
            fragment: "fs_chosen",
            targets: &mask,
            one_sided: false,
            deep: false,
            ..base
        };
        let chosen_marks = Drawing {
            vertex: "vs_mark_chosen",
            fragment: "fs_mark_chosen",
            ..chosen
        };
        let finished = Drawing {
            layout: &finishing,
            module: &finish_text,
            vertex: "vs_finish",
            fragment: "fs_finish",
            targets: &shown,
            samples: 1,
            one_sided: false,
            deep: false,
        };
        let to_compute = [
            (&choosing, &choose_text, "ask_things"),
            (&choosing, &choose_text, "ask_counts"),
            (&choosing, &choose_text, "ask_land"),
            (&choosing, &choose_text, "add_groups"),
            (&choosing, &choose_text, "add_rows"),
            (&choosing, &choose_text, "add_up"),
            (&choosing, &choose_text, "begin"),
            (&choosing, &choose_text, "fill"),
            (&pointing, &point_text, "find_one"),
            (&pointing, &point_text, "find_all"),
        ];
        let to_render = [
            base,
            land,
            soft,
            carried,
            marks,
            chosen,
            chosen_marks,
            finished,
        ];
        // At the same time, each on a thread of its own: some systems take a tenth of a second
        // for a shader.
        let (compute, render) = (&compute, &render);
        let (computed, rendered) = std::thread::scope(|s| {
            let computed = to_compute.map(|(a, b, c)| s.spawn(move || compute(a, b, c)));
            let rendered = to_render.map(|a| s.spawn(move || render(&a)));
            (computed.map(made), rendered.map(made))
        });
        let [ask_things, ask_counts, ask_land, add_groups, add_rows, add_up, begin, fill, find_one, find_all] =
            computed;
        let [solid, land, soft, carried, marks, chosen, chosen_marks, finished] = rendered;
        Self {
            world,
            choose,
            draw,
            finish,
            point,
            ask_things,
            ask_counts,
            ask_land,
            add_groups,
            add_rows,
            add_up,
            begin,
            fill,
            find_one,
            find_all,
            land,
            solid,
            soft,
            carried,
            marks,
            chosen,
            chosen_marks,
            finished,
        }
    }
}

/// What a thread made, waited for.
fn made<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|failed| std::panic::resume_unwind(failed))
}

/// How one kind of thing is drawn.
#[derive(Clone, Copy)]
struct Drawing<'a> {
    layout: &'a wgpu::PipelineLayout,
    module: &'a wgpu::ShaderModule,
    vertex: &'static str,
    fragment: &'static str,
    targets: &'a [Option<wgpu::ColorTargetState>],
    samples: u32,
    one_sided: bool,
    /// Whether what is nearer hides it.
    deep: bool,
}

const fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

fn uniform(bytes: usize) -> BindingType {
    BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: NonZeroU64::new(bytes as u64),
    }
}

const fn storage(read_only: bool) -> BindingType {
    BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

const PICTURE_BINDING: BindingType = BindingType::Texture {
    sample_type: wgpu::TextureSampleType::Float { filterable: true },
    view_dimension: wgpu::TextureViewDimension::D2,
    multisampled: false,
};
const SMOOTHLY: BindingType = BindingType::Sampler(wgpu::SamplerBindingType::Filtering);

const fn samples(sample_type: wgpu::TextureSampleType) -> BindingType {
    BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: true,
    }
}

fn layout(
    device: &wgpu::Device,
    name: &str,
    entries: &[(ShaderStages, BindingType)],
) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(entries)
        .map(|(binding, &(visibility, ty))| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(name),
        entries: &entries,
    })
}

fn together(device: &wgpu::Device, groups: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
    let groups: Vec<_> = groups.iter().map(|&g| Some(g)).collect();
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("stage"),
        bind_group_layouts: &groups,
        immediate_size: 0,
    })
}

fn bind(
    device: &wgpu::Device,
    name: &str,
    layout: &wgpu::BindGroupLayout,
    what: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(what)
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &entries,
    })
}
