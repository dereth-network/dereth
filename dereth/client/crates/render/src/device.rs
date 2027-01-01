//! The backend-neutral device surface: the plain data both backends speak, and the one type the
//! rest of the workspace holds a device through.
//!
//! `vulkan::Gpu` (ash + gpu-allocator + naga, WGSL) is the default on every platform;
//! `d3d12::Gpu` is an option on Windows. Neither is named by
//! anything outside this module: `dereth-client` and both GPU test tiers hold a [`Gpu`], which is a
//! sealed enum over whichever backends this build compiled in.
//!
//! # Why an enum rather than a trait
//!
//! Either would work. A trait is not the cheaper shape here:
//!
//! * `Gpu::new` is a constructor returning `Self`, which no object-safe trait can express;
//! * [`Gpu::with_preview_sharp`] is generic in the closure's return type, so it is not
//!   object-safe either;
//! * the device carries five counters that were `pub` **fields** (`adapter_kind`, `adapter_name`,
//!   `frame_stamp`, `portal_stamps`, `draw_calls`), which a trait cannot have at all;
//! * `dereth-client`'s world, preview, sky and particle modules pass `&mut Gpu` through some thirty
//!   signatures and the draw path is the hot loop, which `&mut dyn` would make virtual.
//!
//! The enum keeps every one of those static, keeps the backend types themselves untouched, and
//! costs one `match` per call. Each backend module stays `pub` for its own device tests.
//!
//! # The FPU
//!
//! The backends leave the FPU control word unchanged.

#[cfg(gpu)]
pub(crate) mod terrain;

pub mod driver;
pub mod lost;

#[cfg(gpu)]
mod book;
#[cfg(gpu)]
pub(crate) use book::TextureBook;

#[cfg(gpu)]
mod upload;
#[cfg(gpu)]
pub(crate) use upload::PreparedUpload;

// The items only the device enum names are gated with it: a build with no backend compiles this
// module for its plain data alone.
#[cfg(gpu)]
use crate::descriptor::{DescriptorStats, Released, TextureKey, TextureTableStats};
#[cfg(gpu)]
use crate::pso::PipelineKey;
use crate::RenderError;
#[cfg(gpu)]
use dereth_primitives::TextureData;

pub use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

/// The frame ring depth. The client's swap chain is `BackBufferCount = 1` with
/// `D3DSWAPEFFECT_DISCARD` when it sets up presentation; an explicit-synchronisation API needs
/// the CPU to run ahead of the GPU explicitly, so this ring has three frames. The observable
/// behaviour to preserve is that each frame's dynamic data is contiguous and the buffer only
/// grows.
pub const FRAME_COUNT: usize = 3;

/// How many texture stages `bind_texture` counts binds for. The same eight in both backends.
#[cfg(gpu)]
pub(crate) const SAMPLER_COUNT: u32 = crate::sampler::SAMPLER_COUNT;

/// The two handles a window contributes: enough for `ash-window` to make a
/// surface on any of the three platforms, and enough for `CreateSwapChainForHwnd` on Windows.
///
/// Only the window that gives them and the device that takes them need these, so they are the
/// renderer's: the game's side of the client never sees a window's raw handles. A host reads
/// them off its window as it opens it and hands them to the device beside the window.
#[derive(Debug, Clone, Copy)]
pub struct WindowHandles {
    pub display: RawDisplayHandle,
    pub window: RawWindowHandle,
}

/// What `make` makes of a window's handles, its surface, on a thread the window answers. On macOS a
/// view answers the program's first thread alone, so a window drawn from another thread has it made
/// there, while that thread runs the event loop.
#[cfg(any(feature = "vulkan", all(feature = "wgpu", not(target_arch = "wasm32"))))]
pub(crate) fn make_surface<T: Send>(
    window: WindowHandles,
    make: impl FnOnce(WindowHandles) -> T + Send,
) -> T {
    #[cfg(target_os = "macos")]
    {
        struct Carried(WindowHandles);
        // SAFETY: the handles are only read on the first thread, which owns what they name.
        unsafe impl Send for Carried {}
        let carried = Carried(window);
        dispatch2::run_on_main(move |_| {
            let Carried(window) = { carried };
            make(window)
        })
    }
    #[cfg(not(target_os = "macos"))]
    make(window)
}

/// Whether the remaster may draw on an adapter of this kind. A machine that fell back to a CPU
/// rasteriser, having no working graphics driver, would take several times as long a frame as the
/// ordinary picture does there, so the remaster draws on one only when it was asked for.
#[cfg(feature = "remaster")]
#[must_use]
pub(crate) fn remaster_allowed_on(kind: AdapterKind, software_asked: bool) -> bool {
    kind == AdapterKind::Hardware || software_asked
}

/// Which adapter the device was created on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    /// A real GPU.
    Hardware,
    /// A CPU rasteriser (lavapipe, SwiftShader; **WARP** on the D3D12 backend). Deterministic,
    /// which is what makes the headless capture backend reproducible across runs and
    /// machines.
    Software,
}

/// The device configuration and presentation settings.
#[derive(Debug, Clone, Copy)]
pub struct DeviceConfig {
    pub width: u32,
    pub height: u32,
    /// Whether to create a stencil buffer — the client always asks for one.
    pub use_stencil_buffer: bool,
    /// Prefer a CPU-type device — a Vulkan `CPU` physical device, or D3D12's WARP. The capture
    /// backend does this so its output does not depend on the machine's GPU. Falls back to
    /// whatever there is; see [`Gpu::adapter_kind`].
    pub force_software: bool,
    /// Enable the Khronos validation layer / the D3D12 debug layer, when it is installed.
    pub debug: bool,
    /// The texture descriptor budget, in **descriptors** (two per texture, as the D3D12 heap
    /// counted them). `None` takes each backend's own `SRV_HEAP_SIZE`.
    ///
    /// This lets a test measure a scene's *working set* rather than only
    /// finding out that it did not fit.
    pub srv_descriptors: Option<u32>,
    /// Apply the texture-filtering preference's level-of-detail bias in the pixel shader rather
    /// than in the sampler, even on a device whose samplers can carry one. A Vulkan device whose
    /// samplers cannot always does; this lets a device that can run that path too, so the two can
    /// be compared. Only the Vulkan device reads it: the D3D12 device's samplers always carry the
    /// bias and the `wgpu` device's never do.
    pub force_shader_lod_bias: bool,
    /// Ask the device for what the remaster draws with: Vulkan 1.3, descriptor indexing,
    /// indirect counts, dynamic rendering and the second synchronization model, when it has
    /// them all. Only the Vulkan device reads it; with it off the request is exactly the
    /// ordinary one.
    #[cfg(feature = "remaster")]
    pub remaster: bool,
    /// With the remaster's features, also ask for ray queries where the device has them (on by
    /// default); off, the device is made as one without them.
    #[cfg(feature = "remaster")]
    pub remaster_ray_queries: bool,
    /// With the remaster's features, the extensions of Vulkan's instance and device an upscaler
    /// loaded beside the client asks for, those the device has; none by default.
    #[cfg(feature = "remaster")]
    pub remaster_extensions: (
        &'static [&'static std::ffi::CStr],
        &'static [&'static std::ffi::CStr],
    ),
}

impl Default for DeviceConfig {
    fn default() -> Self {
        // Device initialization starts at 800x600, and the pre-game screens are forced to
        // exactly that.
        Self {
            width: 800,
            height: 600,
            use_stencil_buffer: true,
            force_software: false,
            debug: false,
            srv_descriptors: None,
            force_shader_lod_bias: false,
            #[cfg(feature = "remaster")]
            remaster: false,
            #[cfg(feature = "remaster")]
            remaster_ray_queries: true,
            #[cfg(feature = "remaster")]
            remaster_extensions: (&[], &[]),
        }
    }
}

impl DeviceConfig {
    /// Whether the device this config asks for should prefer a software rasteriser, after the
    /// test-only adapter override.
    ///
    /// In a test build (the `test-support` feature) every device prefers a real GPU, whatever the
    /// caller asked for: a software rasteriser is several times slower and saturates the CPU when
    /// test processes run side by side. `DERETH_TEST_GPU=software` makes every device prefer the CPU
    /// rasteriser instead, for a run that wants one. A machine with no GPU still gets a device, since
    /// each backend's ladder falls back to its software rasteriser when no hardware adapter exists.
    /// Outside a test build [`Self::force_software`] is followed as the caller set it. Both backends read the adapter preference
    /// through this, so one variable moves every device a test tier opens, including the ones a
    /// headless application makes for itself.
    ///
    /// On Vulkan "software" is a preference and not a guarantee: the ladder falls back to a real GPU
    /// when the machine has no CPU-type physical device. `Gpu::adapter_kind` says which it got.
    #[must_use]
    pub fn prefers_software(&self) -> bool {
        match test_adapter_override() {
            Some(AdapterKind::Hardware) => false,
            Some(AdapterKind::Software) => true,
            None => !cfg!(any(test, feature = "test-support")) && self.force_software,
        }
    }
}

/// The adapter the test-only `DERETH_TEST_GPU=hardware|software` names, in a test build; `None`
/// when it is unset or unrecognised (a test build then prefers hardware), and always `None` outside
/// a test build. `hardware` is a demand, not a preference: `Gpu::new_on` refuses a software
/// rasterizer then ([`hardware_refusal`]).
#[must_use]
pub fn test_adapter_override() -> Option<AdapterKind> {
    #[cfg(any(test, feature = "test-support"))]
    {
        match std::env::var("DERETH_TEST_GPU")
            .ok()?
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "hardware" | "hw" => Some(AdapterKind::Hardware),
            "software" | "sw" => Some(AdapterKind::Software),
            _ => None,
        }
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        None
    }
}

/// The start of the line a test build gives when `DERETH_TEST_GPU=hardware` gets a software
/// rasterizer. `cargo xtask sweep` reads it to report the machine as unable to host the run, so the
/// two are kept in step.
pub const HARDWARE_REFUSED: &str = "DERETH_TEST_GPU=hardware refuses";

/// Why a device on the adapter `name` of `kind` is refused, on `backend`, when the test-only
/// adapter override `asked` for hardware: a software rasterizer would answer for a GPU that was not
/// there. `None` when the device stands.
#[must_use]
pub fn hardware_refusal(
    asked: Option<AdapterKind>,
    kind: AdapterKind,
    name: &str,
    backend: Backend,
) -> Option<String> {
    (asked == Some(AdapterKind::Hardware) && kind == AdapterKind::Software).then(|| {
        format!(
            "{HARDWARE_REFUSED} {name}, a software rasterizer on {}: no hardware GPU reaches \
             this process, so nothing runs on it",
            backend.name()
        )
    })
}

/// A texture's slot in the descriptor budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureSlot(pub u32);

/// A decoded terrain source image (a terrain tile or an alpha map) resident on the device for
/// [`Gpu::merge_terrain_texture`]. Valid until [`Gpu::reset_merge_sources`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MergeSource(pub u32);

/// One overlay pass of a landscape composite: `tex` tiled `tiling` times, blended through the
/// alpha map `alpha` walked at `rotation` (0 to 3, quarter turns). `tex` is `None` to blend the
/// missing-texture debug colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainMergeOverlay {
    pub alpha: MergeSource,
    pub rotation: u32,
    pub tex: Option<MergeSource>,
    pub tiling: u32,
}

/// A landscape surface composite for the device to build: a `size x size` base tiled from `base`
/// (`None` fills the debug colour), then each overlay in order. The arithmetic is the CPU
/// compositor's, so the result is bit-identical to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerrainMergeJob {
    pub size: u32,
    pub base: Option<MergeSource>,
    pub base_tiling: u32,
    pub overlays: Vec<TerrainMergeOverlay>,
}

/// One layer of a splatted landscape cell: an ordinary texture (a terrain tile) tiled `tiling`
/// times across the cell, blended through the alpha map texture `alpha` turned `rotation`
/// quarter turns. `tex` is `None` for the missing-texture debug colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainSplatOverlay {
    pub alpha: TextureSlot,
    pub rotation: u32,
    pub tex: Option<TextureSlot>,
    pub tiling: u32,
}

/// A landscape cell drawn by blending its terrain layers in the pixel shader, rather than by
/// sampling a composite made beforehand. Same layers as a [`TerrainMergeJob`], but each is
/// filtered and mipmapped on its own before the blend, so it is close to the composite rather
/// than identical to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerrainSplat {
    pub base: Option<TextureSlot>,
    pub base_tiling: u32,
    pub overlays: Vec<TerrainSplatOverlay>,
}

/// A snapshot of descriptor occupancy, in slots (one texture each).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DescriptorUsage {
    /// Slots handed out and not yet released.
    pub live: u32,
    /// Slots ever taken from fresh space: `live + free + pending`.
    pub frontier: u32,
    /// The largest `live` ever reached.
    pub high_water: u32,
    /// Slots reusable right now.
    pub free: u32,
    /// Slots released but still behind the fence.
    pub pending: u32,
    /// Slots released inside the open frame, still counted in `live` because that frame's command
    /// buffer may have bound them and has not been submitted. They join `pending` at `end_frame`.
    pub deferred: u32,
    /// The budget.
    pub capacity: u32,
}

/// Lay a matrix out the way `legacy.hlsl` and `legacy.wgsl` read it.
///
/// The shaders multiply `vector * matrix` -- HLSL's `mul(vector, matrix)`, kept as a row-vector
/// product in the WGSL port -- and a `mat4x4` is column-major in memory, so the shader reads
/// `M[i][j]` from `data[j * 4 + i]` and computes `result[j] = sum_i v[i] * M[i][j]`, the row-vector
/// product the client's own convention uses.
///
/// `camera::view_from_frame` already returns the D3D matrix *transposed*, because glam composes
/// `M * v` down columns where D3D composes `v * M` across rows. Feeding that straight to
/// `to_cols_array` therefore hands the shader the transpose, and it computes `M * v` instead --
/// which puts `w` negative for every vertex in front of the camera and renders a black frame. The
/// only earlier consumer was the UI, whose matrices are identity and whose vertices are
/// pre-transformed, so nothing catches it until a world is drawn. The name is the D3D12
/// build's, kept because forty call sites and a test in `dereth-client` name it.
#[must_use]
pub fn hlsl_matrix(m: glam::Mat4) -> [f32; 16] {
    m.transpose().to_cols_array()
}

/// The `PerFrame` constant buffer the shaders declare at `b0` / set 0, binding 0.
///
/// The transforms, `D3DRS_AMBIENT`, and the fog parameters become shader constants; the vertex
/// shader computes the fog factor and interpolates it.
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PerFrameConstants {
    pub view_proj: [f32; 16],
    pub view: [f32; 16],
    /// x = `D3DRS_FOGSTART`, y = `D3DRS_FOGEND`, z = `D3DRS_FOGENABLE`, w = unused.
    pub fog_params: [f32; 4],
    pub fog_color: [f32; 4],
    /// `D3DRS_AMBIENT`, unpacked.
    pub ambient: [f32; 4],
    /// x holds the clamped screen-brightness value. y, z and w are unused. See
    /// `Gpu::draw_dynamic`, which overwrites this
    /// field from the device's own live value so that it is device state here as it is there.
    pub screen: [f32; 4],
}

impl PerFrameConstants {
    /// Build the block from a [`crate::ViewParams`], applying the client's own field-of-view
    /// projection convention.
    #[must_use]
    pub fn from_view(v: &crate::ViewParams) -> Self {
        let proj = crate::camera::projection(v);
        Self {
            view_proj: hlsl_matrix(proj * v.view),
            view: hlsl_matrix(v.view),
            fog_params: [
                v.fog.near,
                v.fog.far,
                if v.fog.enabled { 1.0 } else { 0.0 },
                0.0,
            ],
            fog_color: unpack_argb(v.fog.color),
            ambient: unpack_argb(v.lights.ambient),
            // Device state, not view state: `Gpu::draw_dynamic` overwrites it from the live
            // gamma brightness value. Zero here is the ramp's identity.
            screen: [0.0; 4],
        }
    }
}

/// The `PerDraw` constant buffer the shaders declare at `b1` / set 0, binding 1.
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct PerDrawConstants {
    pub world: [f32; 16],
    /// The `D3DTS_TEXTURE0` translation built from the mesh buffer's UV delta.
    pub uv_offset: [f32; 4],
    /// `D3DRS_TEXTUREFACTOR`.
    pub texture_factor: [f32; 4],
    /// x = alpha reference / 255, y = alpha test enabled, z = fog enabled for this draw,
    /// w = use the texture factor instead of the vertex colour.
    pub draw_params: [f32; 4],
    /// The bound material's `Emissive.rgb` (x) and `Diffuse.rgb` (y), and
    /// whether a material is bound at all (z). The client hands the part's material clone to the
    /// fixed-function pipeline, whose lit colour is `Emissive + Diffuse * lights`; the vertex colour
    /// this renderer carries is that lit colour for the default material, so the shader applies
    /// `rgb * y + x` when z is set and leaves the colour alone otherwise. All-zero (the `Default`)
    /// is "no material bound". `w` = 1 says the texture factor carries a world's tint for a sky
    /// object, whose color multiplies the lit color and whose alpha the alpha.
    pub material_lighting: [f32; 4],
    /// `x` = `D3DRS_LIGHTING`, which the client turns on for every mesh
    /// subset; `y` = how many of the eight `D3DLIGHT9` slots the light-enable pass left enabled
    /// for this draw; `z` = the material's Emissive scalar (the mesh subset draw's
    /// surface luminosity when positive, else the part clone's simple luminosity), `w` =
    /// 1 when the emissive colour source is the vertex -- the burned-in env-cell branch.
    /// All-zero (the `Default`) is "lighting off", which is every path other than the mesh
    /// subset draw: the UI, text, terrain (fixed-function lighting off), the sky and the particles.
    pub lighting_params: [f32; 4],
    /// The eight `D3DLIGHT9`s, `Position` (point) or `Direction` (directional) in `xyz` with the
    /// client's y/z swap folded in as the light-configuration step folds it, and `Range`
    /// (`falloff * 1.5`) in `w`. Slots at and past `lighting_params.y` are ignored.
    pub light_pos: [[f32; 4]; 8],
    /// The same eight lights' `Diffuse` (`colour * intensity`) in `rgb` and `D3DLIGHTTYPE` in
    /// `w`: 1 point, 2 spot, 3 directional.
    pub light_diffuse: [[f32; 4]; 8],
    /// **The detail-texture pass.** `x` = the current detail tiling, the factor
    /// the client multiplies the mesh's first UV set by to produce its second
    /// (`u1 = factor * u0`, `v1 = factor * v0`);
    /// `y` = 1 when stage 1 holds a detail texture, i.e. when the mesh subset draw
    /// decided to use detail. `y == 0` (the `Default`) is every draw without detail, and
    /// the pixel shader then never samples `t1`.
    /// `z` = how much a converted world's room doubles its lit colour by
    /// (`dereth_world_render::ac2_content::ROOM_LIGHT_SCALE`); 0 (the `Default`, every other
    /// draw) leaves it as it is.
    pub detail_params: [f32; 4],
    /// **The normal transform under a per-axis scale.** Fixed-function lighting takes a normal
    /// through the inverse transpose of the world matrix. For a world matrix that is a rotation
    /// times a per-axis scale `s`, that is the world matrix itself applied to `n / s²`, so `xyz`
    /// holds `1 / s²` per model axis and `w` = 1 says to use it. `w` = 0 (the `Default`) takes
    /// the normal through the world matrix as it is, which is exact for a uniform scale.
    pub normal_scale: [f32; 4],
}

impl PerDrawConstants {
    /// An identity-world block, which is what the UI and text paths use: they set the world,
    /// view and projection matrices to the identity rather than to a camera.
    #[must_use]
    pub fn identity() -> Self {
        Self {
            world: hlsl_matrix(glam::Mat4::IDENTITY),
            ..Self::default()
        }
    }
}

/// Unpack a packed ARGB word to a float4, as the fixed-function pipeline did.
pub(crate) fn unpack_argb(c: u32) -> [f32; 4] {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        ((c >> 24) & 0xFF) as f32 / 255.0,
    ]
}

/// View a `#[repr(C)]` plain-old-data struct as bytes for the upload ring.
#[cfg(any(feature = "vulkan", all(windows, feature = "d3d12")))]
pub(crate) fn as_bytes<T: Copy>(v: &T) -> &[u8] {
    // SAFETY: `T` is a Copy, repr(C) struct of floats with no padding invariants and no interior
    // pointers, and the slice borrows `v` for exactly its own lifetime.
    unsafe {
        std::slice::from_raw_parts(std::ptr::from_ref(v).cast::<u8>(), std::mem::size_of::<T>())
    }
}

/// The depth the world left at a few back-buffer pixels, read once the frame that drew it has
/// finished: one depth a pixel asked for, in the order asked (0 at the near plane, 1 at the far
/// one), with the tag the request carried so the asker can tell which request it answers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DepthProbes {
    pub tag: u64,
    pub depths: Vec<f32>,
}

/// The most depth probes one frame reads.
pub const MAX_DEPTH_PROBES: usize = 256;

/// A D24 depth texel (the depth in the low 24 bits) as a depth from 0 to 1.
#[must_use]
pub fn unorm24_depth(texel: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // 24 bits fit an f32's mantissa
    let d = (texel & 0x00FF_FFFF) as f32 / 16_777_215.0;
    d
}

/// A back-buffer read-back. The golden-image harness consumes this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, B, G, R, A per pixel — the back buffer's own order.
    pub bgra: Vec<u8>,
}

impl CapturedImage {
    /// The same pixels as RGBA8, which is what a capture is compared as.
    #[must_use]
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = self.bgra.clone();
        for px in out.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            // COLORWRITEENABLE = 7 means the back buffer's alpha was never written, so it carries
            // whatever the clear left. Force it opaque rather than exporting an undefined channel.
            px[3] = 0xFF;
        }
        out
    }
}

// =================================================================================================
// Backend selection
// =================================================================================================

/// Which device implementation a [`Gpu`] is.
///
/// The *selection* is [`dereth_client_contract::RendererChoice`], which is the
/// same two names with no opinion about what this build compiled; [`Backend::parse`] is that
/// type's parser plus a conversion, and [`Backend::compiled_in`] reads this crate's own
/// cargo features, which is why this type lives here rather than in the contract crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    /// `dereth_render::vulkan` — the default on every platform.
    Vulkan,
    /// `dereth_render::d3d12` — Windows only, and only when this build compiled the `d3d12`
    /// feature.
    D3d12,
    /// `dereth_render::wgpu` — the platform's own API through `wgpu`, and the browser's.
    Wgpu,
}

impl Backend {
    /// The name the command line and the preferences file both spell.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Vulkan => "vulkan",
            Self::D3d12 => "d3d12",
            Self::Wgpu => "wgpu",
        }
    }

    /// Parse one of those spellings, case-insensitively. `None` for anything else.
    ///
    /// The spellings are [`dereth_client_contract::RendererChoice::parse`]'s, so that the
    /// client's `--renderer` switch and this function cannot drift apart.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        dereth_client_contract::RendererChoice::parse(s).map(Self::from)
    }

    /// Whether this build can actually create this backend.
    #[must_use]
    pub const fn compiled_in(self) -> bool {
        match self {
            Self::Vulkan => cfg!(feature = "vulkan"),
            Self::D3d12 => cfg!(all(windows, feature = "d3d12")),
            Self::Wgpu => cfg!(feature = "wgpu"),
        }
    }

    /// The backends this build compiled in, in preference order. The default is first.
    #[must_use]
    pub fn compiled() -> Vec<Self> {
        [Self::Vulkan, Self::D3d12, Self::Wgpu]
            .into_iter()
            .filter(|b| b.compiled_in())
            .collect()
    }

    /// The default — Vulkan everywhere — falling back to whatever *is* compiled in when
    /// a build left Vulkan out.
    #[must_use]
    pub fn default_backend() -> Option<Self> {
        Self::compiled().first().copied()
    }

    /// In a test build (the `test-support` feature), the backend the test-only
    /// `DERETH_TEST_RENDERER=vulkan|d3d12|wgpu` names, when this build has it; otherwise `None`.
    ///
    /// An unset, empty or unparseable value is `None`, and so is a value naming a backend this
    /// build did not compile; the caller then takes the default.
    #[must_use]
    pub fn test_selection() -> Option<Self> {
        #[cfg(any(test, feature = "test-support"))]
        {
            let raw = std::env::var("DERETH_TEST_RENDERER").ok()?;
            Self::parse(&raw).filter(|b| b.compiled_in())
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            None
        }
    }

    /// The backend a device made without a named one comes up on: [`Self::test_selection`] in a
    /// test build, else the default.
    ///
    /// # Errors
    /// [`RenderError::Unsupported`] when this build compiled no device at all.
    pub fn resolve_default() -> Result<Self, RenderError> {
        Self::test_selection()
            .or_else(Self::default_backend)
            .ok_or(RenderError::Unsupported(
                "this build compiled no graphics backend",
            ))
    }
}

/// The selection becomes the backend by name; whether this build can create it is
/// [`Backend::compiled_in`]'s question, asked at the one site that makes a device.
impl From<dereth_client_contract::RendererChoice> for Backend {
    fn from(c: dereth_client_contract::RendererChoice) -> Self {
        match c {
            dereth_client_contract::RendererChoice::Vulkan => Self::Vulkan,
            dereth_client_contract::RendererChoice::D3d12 => Self::D3d12,
            dereth_client_contract::RendererChoice::Wgpu => Self::Wgpu,
        }
    }
}

// =================================================================================================
// The device
// =================================================================================================

/// The device. One variant per backend this build compiled in; the surface below is the whole of
/// what `dereth-client` and both GPU test tiers ask of a device.
///
/// Each arm forwards to the backend type unchanged: no method here adds, reorders or reinterprets
/// anything a backend does.
///
/// A build with neither backend has no device at all, and this type is then absent rather than
/// uninhabited -- which is what keeps `dereth-client`'s no-device build free of dead arms.
#[cfg(gpu)]
#[allow(clippy::large_enum_variant)] // one device per process, never moved in bulk
#[derive(Debug)]
#[non_exhaustive]
pub enum Gpu {
    /// The Vulkan device (the default).
    #[cfg(feature = "vulkan")]
    Vulkan(crate::vulkan::Gpu),
    /// The Direct3D 12 device (Windows only).
    #[cfg(all(windows, feature = "d3d12"))]
    D3d12(crate::d3d12::Gpu),
    /// The `wgpu` device.
    #[cfg(feature = "wgpu")]
    Wgpu(crate::wgpu::Gpu),
}

/// Forward a method to whichever backend this device is. Only compiled when there is one.
#[cfg(gpu)]
macro_rules! dispatch {
    ($self:expr, $g:ident => $body:expr) => {{
        match $self {
            #[cfg(feature = "vulkan")]
            Gpu::Vulkan($g) => $body,
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12($g) => $body,
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu($g) => $body,
        }
    }};
}

#[cfg(gpu)]
impl Gpu {
    /// Create a device on [`Backend::resolve_default`]: the default backend (in a test build, the
    /// one `DERETH_TEST_RENDERER` names, when it does).
    ///
    /// `window` is `None` for the headless path, which renders to an offscreen texture; that is
    /// what makes the capture tests runnable without a display.
    ///
    /// # Errors
    /// [`RenderError`] when the selected backend cannot create a device, or when this build
    /// compiled none.
    pub fn new(window: Option<WindowHandles>, cfg: &DeviceConfig) -> Result<Self, RenderError> {
        Self::new_on(Backend::resolve_default()?, window, cfg)
    }

    /// Create the device on a named backend. The caller has already chosen; a backend this build
    /// does not have is an error here rather than a silent substitution, so the caller logs its
    /// own fallback line.
    ///
    /// # Errors
    /// [`RenderError::Unsupported`] when `backend` is not in this build, else the backend's own
    /// creation error.
    #[allow(unreachable_patterns)]
    pub fn new_on(
        backend: Backend,
        window: Option<WindowHandles>,
        cfg: &DeviceConfig,
    ) -> Result<Self, RenderError> {
        let gpu = match backend {
            #[cfg(feature = "vulkan")]
            Backend::Vulkan => Self::Vulkan(crate::vulkan::Gpu::new(window, cfg)?),
            #[cfg(all(windows, feature = "d3d12"))]
            Backend::D3d12 => Self::D3d12(crate::d3d12::Gpu::new(window, cfg)?),
            #[cfg(feature = "wgpu")]
            Backend::Wgpu => Self::Wgpu(crate::wgpu::Gpu::new(window, cfg)?),
            Backend::Vulkan => {
                return Err(RenderError::Unsupported("this build has no Vulkan backend"))
            }
            Backend::D3d12 => {
                return Err(RenderError::Unsupported(
                    "this build has no Direct3D 12 backend",
                ))
            }
            Backend::Wgpu => {
                return Err(RenderError::Unsupported("this build has no wgpu backend"))
            }
        };
        // A run that asked for hardware is never answered by a software rasterizer.
        match hardware_refusal(
            test_adapter_override(),
            gpu.adapter_kind(),
            gpu.adapter_name(),
            backend,
        ) {
            Some(why) => Err(RenderError::Device(why)),
            None => Ok(gpu),
        }
    }

    /// Which backend this device is. Spelled out rather than dispatched, because the macro cannot
    /// name the variant it matched.
    #[must_use]
    pub fn backend(&self) -> Backend {
        match self {
            #[cfg(feature = "vulkan")]
            Gpu::Vulkan(_) => Backend::Vulkan,
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(_) => Backend::D3d12,
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(_) => Backend::Wgpu,
        }
    }

    // --- the adapter -------------------------------------------------------------------------

    /// Hardware or software. **The pixel-convention instruments read this**: the half-pixel POINT
    /// case is asserted on software devices only, and D3D12's WARP is one.
    #[must_use]
    pub fn adapter_kind(&self) -> AdapterKind {
        dispatch!(self, g => g.adapter_kind)
    }

    /// The adapter's name, for the startup line.
    #[must_use]
    pub fn adapter_name(&self) -> &str {
        dispatch!(self, g => g.adapter_name.as_str())
    }

    /// The adapter's driver, where the backend can say; empty where it cannot.
    #[must_use]
    pub fn adapter_driver(&self) -> String {
        dispatch!(self, g => g.adapter_driver())
    }

    /// The compiler the `wgpu` device builds its shaders with, when it is on Direct3D 12; `None`
    /// on any other graphics API, and on the other devices.
    #[cfg(feature = "wgpu")]
    #[must_use]
    pub fn shader_compiler(&self) -> Option<crate::wgpu::ShaderCompiler> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Wgpu(g) => g.shader_compiler(),
            _ => None,
        }
    }

    /// How frames are presented, in the backend's words: the swap chain's mode, or how often the
    /// device waits for the screen; `offscreen` without a window.
    #[must_use]
    pub fn present_mode(&self) -> String {
        dispatch!(self, g => g.present_mode())
    }

    /// The frame stamp, bumped once per presented frame.
    #[must_use]
    pub fn frame_stamp(&self) -> u64 {
        dispatch!(self, g => g.frame_stamp)
    }

    /// How many portal depth stamps this device has issued.
    #[must_use]
    pub fn portal_stamps(&self) -> u64 {
        dispatch!(self, g => g.portal_stamps)
    }

    /// How many `draw_dynamic` batches this device has issued.
    #[must_use]
    pub fn draw_calls(&self) -> u64 {
        dispatch!(self, g => g.draw_calls)
    }

    // --- the frame bracket -------------------------------------------------------------------

    /// # Errors
    /// The backend's own.
    pub fn begin_frame(&mut self) -> Result<(), RenderError> {
        dispatch!(self, g => g.begin_frame())?;
        // A frame drawn into a region starts with the whole region as its viewport.
        if self.inset().is_some() {
            self.reset_viewport();
        }
        Ok(())
    }

    /// # Errors
    /// The backend's own.
    pub fn end_frame(&mut self) -> Result<(), RenderError> {
        dispatch!(self, g => g.end_frame())
    }

    /// Whether the last frame found its window can't be seen, so nothing waited for the display.
    #[must_use]
    pub fn window_hidden(&self) -> bool {
        dispatch!(self, g => g.window_hidden())
    }

    /// # Errors
    /// The backend's own.
    pub fn wait_idle(&mut self) -> Result<(), RenderError> {
        dispatch!(self, g => g.wait_idle())
    }

    /// Settle with the device for a frame that draws nothing: what was handed to it since the last
    /// submission goes out, and what it has finished with is freed, without waiting.
    ///
    /// # Errors
    /// The backend's own.
    pub fn settle(&mut self) -> Result<(), RenderError> {
        dispatch!(self, g => g.settle())
    }

    /// Whether a frame's command list/buffer is open.
    #[must_use]
    pub fn frame_open(&self) -> bool {
        dispatch!(self, g => g.frame_open())
    }

    // --- the back buffer ---------------------------------------------------------------------

    /// The extent the frames draw at: the back buffer's, or while a region is set
    /// ([`Self::set_inset`]) the extent of the screen the region stands for.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.inset()
            .map_or_else(|| self.target_size(), |region| region.extent)
    }

    /// The back buffer's own extent, whatever region is set.
    #[must_use]
    pub fn target_size(&self) -> (u32, u32) {
        dispatch!(self, g => g.size())
    }

    /// Draw what follows into part of the back buffer as though it were a whole screen: every
    /// viewport, depth clear and size read is then the region's screen's, placed and scaled into
    /// `region.rect` (see [`dereth_primitives::Inset`]). `None` draws over the whole back
    /// buffer again. Taken at once inside a frame: the viewport becomes the new whole.
    pub fn set_inset(&self, region: Option<dereth_primitives::Inset>) {
        let cell: &std::cell::Cell<Option<dereth_primitives::Inset>> =
            dispatch!(self, g => &g.inset);
        if cell.replace(region) != region && self.frame_open() {
            self.reset_viewport();
        }
    }

    /// The region set, if any.
    #[must_use]
    pub fn inset(&self) -> Option<dereth_primitives::Inset> {
        dispatch!(self, g => g.inset.get())
    }

    /// A presentation change, and the device reset it drives.
    ///
    /// # Errors
    /// The backend's own.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        dispatch!(self, g => g.resize(width, height))
    }

    pub fn set_presentation_sync(&mut self, full_screen: bool, sync_to_refresh: bool) {
        dispatch!(self, g => g.set_presentation_sync(full_screen, sync_to_refresh));
    }

    #[must_use]
    pub fn present_sync_interval(&self) -> u32 {
        dispatch!(self, g => g.present_sync_interval())
    }

    #[must_use]
    pub fn last_present_sync_interval(&self) -> Option<u32> {
        dispatch!(self, g => g.last_present_sync_interval())
    }

    pub fn set_gamma(&mut self, brightness: f32) {
        dispatch!(self, g => g.set_gamma(brightness));
    }

    /// The color a frame has where nothing is drawn, `[r, g, b]`: black until it is set.
    pub fn set_ground(&mut self, ground: [u8; 3]) {
        dispatch!(self, g => g.set_ground(ground));
    }

    #[must_use]
    pub fn gamma(&self) -> f32 {
        dispatch!(self, g => g.gamma())
    }

    /// A back-buffer read-back.
    ///
    /// # Errors
    /// The backend's own.
    pub fn capture(&mut self) -> Result<CapturedImage, RenderError> {
        dispatch!(self, g => g.capture())
    }

    /// Read the depth at these back-buffer pixels once the frame now being drawn is finished
    /// (at most [`MAX_DEPTH_PROBES`]; a pixel outside the back buffer reads its nearest edge
    /// pixel). The answer comes back through [`Self::take_depth_probes`] a frame or two later,
    /// carrying `tag`; nothing waits for it. A later request in the same frame replaces this one.
    pub fn request_depth_probes(&mut self, tag: u64, mut pixels: Vec<(u32, u32)>) {
        if let Some(region) = self.inset() {
            for p in &mut pixels {
                let placed = region.place(crate::camera::Viewport {
                    x: p.0,
                    y: p.1,
                    width: 1,
                    height: 1,
                });
                *p = (placed.x, placed.y);
            }
        }
        dispatch!(self, g => g.request_depth_probes(tag, pixels));
    }

    /// The newest answer to [`Self::request_depth_probes`] that has arrived since the last call.
    pub fn take_depth_probes(&mut self) -> Option<DepthProbes> {
        dispatch!(self, g => g.take_depth_probes())
    }

    /// Whether [`Self::request_depth_probes`] is answered: by every device.
    #[must_use]
    pub fn depth_probes_answered(&self) -> bool {
        match self {
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(g) => g.depth_probes_answered(),
            #[allow(unreachable_patterns)]
            _ => true,
        }
    }

    // --- drawing -----------------------------------------------------------------------------

    /// A draw that fails is skipped, counted and logged ([`Self::failed_draws`]), and the rest
    /// of the frame is drawn.
    ///
    /// # Errors
    /// [`RenderError::DeviceLost`] when the device is gone.
    #[track_caller]
    pub fn draw_dynamic(
        &mut self,
        key: &PipelineKey,
        constants: &crate::DrawConstants,
        per_frame: &PerFrameConstants,
        per_draw: &PerDrawConstants,
        vertices: &[u8],
    ) -> Result<(), RenderError> {
        let at = std::panic::Location::caller();
        dispatch!(self, g => {
            let r = g.draw_dynamic(key, constants, per_frame, per_draw, vertices);
            g.failed_draws.skip(r, g.frame_stamp, "a draw", at)
        })
    }

    /// The portal depth stamp. One that fails is skipped as a failed draw is
    /// ([`Self::draw_dynamic`]).
    ///
    /// # Errors
    /// [`RenderError::DeviceLost`] when the device is gone.
    #[track_caller]
    pub fn draw_portal_poly(
        &mut self,
        per_frame: &PerFrameConstants,
        clip: &[[f32; 4]],
        mask: u8,
    ) -> Result<(), RenderError> {
        let at = std::panic::Location::caller();
        dispatch!(self, g => {
            let r = g.draw_portal_poly(per_frame, clip, mask);
            g.failed_draws.skip(r, g.frame_stamp, "a portal stamp", at)
        })
    }

    /// How many draws this device skipped because they failed ([`Self::draw_dynamic`]).
    #[must_use]
    pub fn failed_draws(&self) -> u64 {
        dispatch!(self, g => g.failed_draws.failed())
    }

    /// # Errors
    /// The backend's own.
    pub fn upload_bytes(&mut self, data: &[u8]) -> Result<u64, RenderError> {
        dispatch!(self, g => g.upload_bytes(data))
    }

    /// The high-water mark of the per-frame upload arena.
    #[must_use]
    pub fn upload_high_water(&self) -> u64 {
        dispatch!(self, g => g.upload_high_water())
    }

    /// Build every pipeline in the catalogue up front.
    ///
    /// # Errors
    /// The backend's own.
    pub fn build_whole_catalogue(&mut self) -> Result<usize, RenderError> {
        dispatch!(self, g => g.build_whole_catalogue())
    }

    #[track_caller]
    pub fn set_viewport(&self, v: crate::camera::Viewport) {
        let v = self.inset().map_or(v, |region| region.place(v));
        dispatch!(self, g => g.set_viewport(v));
    }

    /// Draw only inside `clip` (back-buffer pixels, placed as a viewport is) until the next
    /// scissor or viewport; `None` takes the clip away, back to the viewport's own edges. A clip
    /// outside the viewport draws nothing.
    #[track_caller]
    pub fn set_scissor(&self, clip: Option<crate::camera::Viewport>) {
        let clip = clip.map(|c| self.inset().map_or(c, |region| region.place(c)));
        dispatch!(self, g => g.set_scissor(clip));
    }

    #[track_caller]
    pub fn reset_viewport(&self) {
        match self.inset() {
            Some(region) => dispatch!(self, g => g.set_viewport(region.rect)),
            None => dispatch!(self, g => g.reset_viewport()),
        }
    }

    #[track_caller]
    pub fn clear_depth(&self, v: crate::camera::Viewport) {
        let v = self.inset().map_or(v, |region| region.place(v));
        dispatch!(self, g => g.clear_depth(v));
    }

    // --- textures ----------------------------------------------------------------------------

    /// # Errors
    /// The backend's own.
    pub fn upload_texture(&mut self, t: &TextureData) -> Result<TextureSlot, RenderError> {
        dispatch!(self, g => g.upload_texture(t))
    }

    /// # Errors
    /// The backend's own.
    pub fn upload_texture_keyed(
        &mut self,
        key: TextureKey,
        t: &TextureData,
    ) -> Result<TextureSlot, RenderError> {
        dispatch!(self, g => g.upload_texture_keyed(key, t))
    }

    /// # Errors
    /// The backend's own.
    pub fn upload_imgtex_keyed(
        &mut self,
        key: TextureKey,
        t: &TextureData,
    ) -> Result<TextureSlot, RenderError> {
        dispatch!(self, g => g.upload_imgtex_keyed(key, t))
    }

    #[must_use]
    pub fn imgtex_autogen_supported(&self) -> bool {
        dispatch!(self, g => g.imgtex_autogen_supported())
    }

    /// Whether an upload under `key` would be a cache hit, without taking a link.
    #[must_use]
    pub fn has_texture_key(&self, key: TextureKey) -> bool {
        dispatch!(self, g => g.has_texture_key(key))
    }

    /// How many compressed system-memory mip chains this device's uploads have built.
    #[must_use]
    pub fn system_chains_built(&self) -> u64 {
        dispatch!(self, g => g.system_chains_built())
    }

    /// The slot holding the texture uploaded under `key`, while one is resident, without taking
    /// a link.
    #[must_use]
    pub fn texture_slot_of(&self, key: TextureKey) -> Option<TextureSlot> {
        dispatch!(self, g => g.texture_slot_of(key))
    }

    // --- landscape surfaces on the device ----------------------------------------------------

    /// Whether [`Self::merge_terrain_texture`] is available on this device.
    #[must_use]
    pub fn terrain_merge_supported(&self) -> bool {
        dispatch!(self, g => g.terrain_merge_supported())
    }

    /// Make a decoded BGRA8 terrain source resident for [`Self::merge_terrain_texture`].
    ///
    /// # Errors
    /// The backend's own, or unsupported.
    pub fn upload_merge_source(
        &mut self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> Result<MergeSource, RenderError> {
        dispatch!(self, g => g.upload_merge_source(width, height, bgra))
    }

    /// Forget every resident merge source.
    pub fn reset_merge_sources(&mut self) {
        dispatch!(self, g => g.reset_merge_sources());
    }

    /// Build a landscape composite on the device, as a texture with the same levels an uploaded
    /// CPU composite gets. One link, owned by the caller.
    ///
    /// # Errors
    /// The backend's own, or unsupported.
    pub fn merge_terrain_texture(
        &mut self,
        key: TextureKey,
        job: &TerrainMergeJob,
    ) -> Result<TextureSlot, RenderError> {
        dispatch!(self, g => g.merge_terrain_texture(key, job))
    }

    /// Whether [`Self::draw_terrain_splat`] is available on this device.
    #[must_use]
    pub fn terrain_splat_supported(&self) -> bool {
        dispatch!(self, g => g.terrain_splat_supported())
    }

    /// Draw landscape triangles with `key`'s fixed-function state, blending `splat`'s layers in
    /// the pixel shader in place of the bound composite. Otherwise as [`Self::draw_dynamic`].
    ///
    /// One that fails is skipped as a failed draw is ([`Self::draw_dynamic`]).
    ///
    /// # Errors
    /// [`RenderError::DeviceLost`] when the device is gone.
    #[track_caller]
    pub fn draw_terrain_splat(
        &mut self,
        key: &PipelineKey,
        splat: &TerrainSplat,
        per_frame: &PerFrameConstants,
        per_draw: &PerDrawConstants,
        vertices: &[u8],
    ) -> Result<(), RenderError> {
        let at = std::panic::Location::caller();
        dispatch!(self, g => {
            let r = g.draw_terrain_splat(key, splat, per_frame, per_draw, vertices);
            g.failed_draws.skip(r, g.frame_stamp, "a landscape draw", at)
        })
    }

    /// Drop every cached splat binding. Call before releasing textures a splat named.
    pub fn reset_terrain_splat(&mut self) {
        dispatch!(self, g => g.reset_terrain_splat());
    }

    /// Take another link on a texture.
    pub fn retain_texture(&mut self, slot: TextureSlot) -> Option<u32> {
        dispatch!(self, g => g.retain_texture(slot))
    }

    /// Drop one link on a texture, freeing it at zero.
    pub fn release_texture(&mut self, slot: TextureSlot) -> Released {
        dispatch!(self, g => g.release_texture(slot))
    }

    #[must_use]
    pub fn texture_keys(&self) -> Vec<TextureKey> {
        dispatch!(self, g => g.texture_keys())
    }

    #[must_use]
    pub fn texture_table_stats(&self) -> TextureTableStats {
        dispatch!(self, g => g.texture_table_stats())
    }

    #[must_use]
    pub fn texture_mip_levels(&self, slot: TextureSlot) -> Option<u16> {
        dispatch!(self, g => g.texture_mip_levels(slot))
    }

    #[must_use]
    pub fn live_textures(&self) -> usize {
        dispatch!(self, g => g.live_textures())
    }

    #[must_use]
    pub fn descriptor_stats(&self) -> DescriptorStats {
        dispatch!(self, g => g.descriptor_stats())
    }

    #[must_use]
    pub fn descriptor_usage(&self) -> DescriptorUsage {
        dispatch!(self, g => g.descriptor_usage())
    }

    /// Read one resident BGRA8 subresource back.
    ///
    /// # Errors
    /// The backend's own.
    pub fn capture_texture_level(
        &mut self,
        slot: TextureSlot,
        level: u16,
    ) -> Result<CapturedImage, RenderError> {
        dispatch!(self, g => g.capture_texture_level(slot, level))
    }

    /// Read one resident subresource back, keeping compressed block bytes.
    ///
    /// # Errors
    /// The backend's own.
    pub fn capture_texture_level_data(
        &mut self,
        slot: TextureSlot,
        level: u16,
    ) -> Result<TextureData, RenderError> {
        dispatch!(self, g => g.capture_texture_level_data(slot, level))
    }

    // --- binding and samplers ------------------------------------------------------------------

    pub fn bind_texture(&self, slot: TextureSlot, sampler: u32) {
        dispatch!(self, g => g.bind_texture(slot, sampler));
    }

    pub fn bind_stage1_texture(&self, slot: TextureSlot) {
        dispatch!(self, g => g.bind_stage1_texture(slot));
    }

    #[must_use]
    pub fn stage1_binds(&self) -> u64 {
        dispatch!(self, g => g.stage1_binds())
    }

    pub fn clear_stage1_binds(&self) {
        dispatch!(self, g => g.clear_stage1_binds());
    }

    #[must_use]
    pub fn sampler_binds(&self) -> [u64; SAMPLER_COUNT as usize] {
        dispatch!(self, g => g.sampler_binds())
    }

    pub fn clear_sampler_binds(&self) {
        dispatch!(self, g => g.clear_sampler_binds());
    }

    /// The live UInt32 `Render.TextureFiltering`.
    pub fn set_texture_filtering(&mut self, preference: u32) {
        dispatch!(self, g => g.set_texture_filtering(preference));
    }

    #[must_use]
    pub fn texture_filtering(&self) -> u32 {
        dispatch!(self, g => g.texture_filtering())
    }

    /// Sharp-preview sampler bracket around a draw.
    ///
    /// This is the backend's own `with_preview_sharp`, re-expressed on the enum because a closure
    /// typed `FnOnce(&mut Self)` cannot be handed a backend reference. The two statements it
    /// brackets the draw with are the backend's, unchanged.
    pub fn with_preview_sharp<T>(&mut self, enabled: bool, draw: impl FnOnce(&mut Self) -> T) -> T {
        let changed = dispatch!(self, g => g.begin_preview_sharp(enabled));
        let result = draw(self);
        if changed {
            dispatch!(self, g => g.end_preview_sharp());
        }
        result
    }
}

/// The remaster's seam, on the devices that have it: the Vulkan and Direct3D 12 ones. On the
/// `wgpu` device the world's end is ignored and a hook is refused.
#[cfg(all(gpu, feature = "remaster"))]
impl Gpu {
    /// Whether the device was asked for the remaster's features.
    #[must_use]
    pub fn remaster_requested(&self) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.remaster_requested(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.remaster_requested(),
            _ => false,
        }
    }

    /// Whether the device has them on: only then does it take a world hook.
    #[must_use]
    pub fn remaster_supported(&self) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.remaster_supported(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.remaster_supported(),
            _ => false,
        }
    }

    /// The Vulkan device's handles, for the remaster to adopt.
    #[must_use]
    pub fn remaster_device(&self) -> Option<crate::vulkan::world_hook::RemasterDevice> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.remaster_device(),
            _ => None,
        }
    }

    /// The Direct3D 12 device's handles, for the remaster to adopt.
    #[cfg(all(windows, feature = "d3d12"))]
    #[must_use]
    pub fn remaster_d3d12_device(&self) -> Option<crate::d3d12::world_hook::RemasterDevice> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::D3d12(g) => g.remaster_device(),
            _ => None,
        }
    }

    /// Install `hook`, which draws the world from the next frame on.
    ///
    /// # Errors
    /// [`WorldHookRefused`](crate::vulkan::world_hook::WorldHookRefused) on a device other than
    /// Vulkan, one made without the remaster's request or without its features, or one with a
    /// hook already.
    pub fn install_world_hook(
        &mut self,
        hook: Box<dyn crate::vulkan::world_hook::WorldHook>,
    ) -> Result<(), crate::vulkan::world_hook::WorldHookRefused> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.install_world_hook(hook),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.install_world_hook(hook),
            _ => Err(crate::vulkan::world_hook::WorldHookRefused::NotVulkan),
        }
    }

    /// Uninstall the hook and hand it back; the device draws its ordinary frame again. It must
    /// be dropped before the device.
    pub fn take_world_hook(&mut self) -> Option<Box<dyn crate::vulkan::world_hook::WorldHook>> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.take_world_hook(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.take_world_hook(),
            _ => None,
        }
    }

    /// The installed hook.
    pub fn world_hook_mut(&mut self) -> Option<&mut dyn crate::vulkan::world_hook::WorldHook> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.world_hook_mut(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.world_hook_mut(),
            _ => None,
        }
    }

    /// Why the last hook was uninstalled, if one failed.
    #[must_use]
    pub fn world_hook_failed(&self) -> Option<String> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.world_hook_failed(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.world_hook_failed(),
            _ => None,
        }
    }

    /// Test builds: the last frame's depth, a value a pixel, on the Vulkan or Direct3D 12 device;
    /// on Vulkan only a frame drawn with a world hook installed keeps it.
    ///
    /// # Errors
    /// The device's own; [`RenderError::Unsupported`] on another device.
    #[cfg(feature = "test-support")]
    pub fn capture_depth(&mut self) -> Result<Vec<f32>, RenderError> {
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.capture_depth(),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.capture_depth(),
            _ => Err(RenderError::Unsupported(
                "only the Vulkan and Direct3D 12 devices read their depth back",
            )),
        }
    }

    /// The frame's world, drawn in `viewport`, has ended: what follows is the interface. With a
    /// hook installed it draws the world now; with none, nothing happens.
    pub fn world_end(&mut self, viewport: crate::camera::Viewport) {
        let viewport = self
            .inset()
            .map_or(viewport, |region| region.place(viewport));
        #[allow(unreachable_patterns)]
        match self {
            Gpu::Vulkan(g) => g.world_end(viewport),
            #[cfg(all(windows, feature = "d3d12"))]
            Gpu::D3d12(g) => g.world_end(viewport),
            _ => {}
        }
    }
}

/// Test builds: what a recorded frame was, as one number, so two builds or two settings can be
/// shown to have recorded the same frame.
#[cfg(all(gpu, feature = "test-support"))]
impl Gpu {
    /// Start or stop digesting each frame: what the `wgpu` device records, and what the Vulkan
    /// device submits. The Direct3D 12 device digests nothing.
    pub fn set_frame_digest(&mut self, on: bool) {
        #[allow(unreachable_patterns)]
        match self {
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(g) => g.set_frame_digest(on),
            #[cfg(feature = "vulkan")]
            Gpu::Vulkan(g) => g.set_frame_digest(on),
            _ => {
                let _ = on;
            }
        }
    }

    /// The digest of the last ended frame's recording, while digesting is on.
    #[must_use]
    pub fn last_frame_digest(&self) -> Option<u64> {
        #[allow(unreachable_patterns)]
        match self {
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(g) => g.last_frame_digest(),
            #[cfg(feature = "vulkan")]
            Gpu::Vulkan(g) => g.last_frame_digest(),
            _ => None,
        }
    }

    /// How many render passes the device has encoded, on the `wgpu` device.
    #[must_use]
    pub fn passes_encoded(&self) -> Option<u64> {
        #[allow(unreachable_patterns)]
        match self {
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(g) => Some(g.passes_encoded()),
            _ => None,
        }
    }

    /// The objects the device holds by its own count, once it has finished its work and let go of
    /// what was dropped: on the `wgpu` device.
    pub fn device_objects(&mut self) -> Option<DeviceObjects> {
        #[allow(unreachable_patterns)]
        match self {
            #[cfg(feature = "wgpu")]
            Gpu::Wgpu(g) => Some(g.device_objects()),
            _ => None,
        }
    }
}

/// Test builds: the objects a device holds, by its own count. Every object anything made on the
/// device is counted, whoever made it, so a test sees what the renderer's own tables do not.
/// Textures are counted by the memory they hold (the `wgpu` device's own count of textures leaves
/// out the ones it allocates itself), and buffers by number and memory both.
#[cfg(all(gpu, feature = "test-support"))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceObjects {
    pub buffers: isize,
    pub buffer_memory: isize,
    pub texture_memory: isize,
    pub memory_allocations: isize,
    pub texture_views: isize,
    pub bind_groups: isize,
    pub bind_group_layouts: isize,
    pub render_pipelines: isize,
    pub compute_pipelines: isize,
    pub pipeline_layouts: isize,
    pub samplers: isize,
    pub shader_modules: isize,
    pub query_sets: isize,
    pub acceleration_structure_memory: isize,
}

#[cfg(test)]
mod tests {
    /// Behaviour: none (the test harness's own guard: a run that asked for a hardware GPU is
    /// refused a software rasterizer, in one line the sweep recognizes).
    #[test]
    fn a_run_that_asked_for_hardware_refuses_a_software_rasterizer_by_name() {
        use super::{hardware_refusal, AdapterKind, Backend, HARDWARE_REFUSED};
        let why = hardware_refusal(
            Some(AdapterKind::Hardware),
            AdapterKind::Software,
            "llvmpipe (LLVM 20.1.2, 256 bits)",
            Backend::Vulkan,
        )
        .expect("refused");
        assert!(why.starts_with(HARDWARE_REFUSED), "{why}");
        assert!(
            why.contains("llvmpipe (LLVM 20.1.2, 256 bits)") && why.contains("vulkan"),
            "{why}"
        );
        assert!(!why.contains('\n'), "one line: {why}");
        // A hardware device stands; so does any device when hardware was not asked for.
        let hw = hardware_refusal(
            Some(AdapterKind::Hardware),
            AdapterKind::Hardware,
            "RTX",
            Backend::Vulkan,
        );
        assert_eq!(hw, None);
        for asked in [None, Some(AdapterKind::Software)] {
            assert_eq!(
                hardware_refusal(asked, AdapterKind::Software, "WARP", Backend::D3d12),
                None
            );
        }
    }

    /// Behaviour: none (when the device lets the remaster draw).
    #[test]
    #[cfg(feature = "remaster")]
    fn the_remaster_draws_on_a_cpu_only_when_that_cpu_was_asked_for() {
        use super::{remaster_allowed_on, AdapterKind};
        assert!(remaster_allowed_on(AdapterKind::Hardware, false));
        assert!(remaster_allowed_on(AdapterKind::Hardware, true));
        assert!(!remaster_allowed_on(AdapterKind::Software, false));
        assert!(remaster_allowed_on(AdapterKind::Software, true));
    }

    use super::*;

    /// A backend is named and parsed by the same three spellings.
    #[test]
    fn a_backend_is_named_and_parsed_by_the_same_three_spellings() {
        assert_eq!(Backend::parse("vulkan"), Some(Backend::Vulkan));
        assert_eq!(Backend::parse(" D3D12 "), Some(Backend::D3d12));
        assert_eq!(Backend::parse("dx12"), Some(Backend::D3d12));
        assert_eq!(Backend::parse("vk"), Some(Backend::Vulkan));
        assert_eq!(Backend::parse("opengl"), None);
        assert_eq!(Backend::parse(""), None);
        for b in [Backend::Vulkan, Backend::D3d12] {
            assert_eq!(
                Backend::parse(b.name()),
                Some(b),
                "{b:?} round trips through its name"
            );
        }
    }

    /// Vulkan is the default wherever it is compiled in.
    #[test]
    fn vulkan_is_the_default_wherever_it_is_compiled_in() {
        let compiled = Backend::compiled();
        assert_eq!(compiled.first().copied(), Backend::default_backend());
        if Backend::Vulkan.compiled_in() {
            assert_eq!(Backend::default_backend(), Some(Backend::Vulkan));
        }
        for b in [Backend::Vulkan, Backend::D3d12] {
            assert_eq!(compiled.contains(&b), b.compiled_in(), "{b:?}");
        }
        assert_eq!(
            Backend::D3d12.compiled_in(),
            cfg!(all(windows, feature = "d3d12"))
        );
    }
}
