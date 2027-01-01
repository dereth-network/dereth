//! A record that is borrowed, read: what it names, whatever files it is from.

use dereth_assets::audio::{SoundTable, Wave};
use dereth_assets::geometry::{implicit_degrade_id, Animation};
use dereth_assets::material::PFID_INDEX16;
use dereth_assets::motion::{GfxObjDegradeInfo, PhysicsScript, PhysicsScriptTable};
use dereth_assets::tables::CombatManeuverTable;
use dereth_assets::world::ParticleEmitterInfo;
use dereth_assets::{
    AnimHook, AssetError, ClothingTable, Decode, GfxObj, MotionTable, Palette, PaletteSet,
    RenderSurface, Setup, SubDataIds, Surface, SurfaceTexture,
};
use dereth_dat::ContainerEra;
use dereth_primitives::DataId;

use crate::symbol::Kind;

/// An image and its pixels, as its record holds them.
#[derive(Clone, Debug)]
pub(super) struct Image {
    pub head: RenderSurface,
    pub pixels: Vec<u8>,
}

impl Image {
    /// Whether its pixels are numbers of a palette as the later files have them.
    pub fn is_later_indexed(&self) -> bool {
        self.head.format == PFID_INDEX16
    }
}

#[derive(Clone, Debug)]
pub(super) enum Thing {
    Model(Box<GfxObj>),
    Setup(Box<Setup>),
    Animation(Animation),
    Palette(Palette),
    Picture(Image),
    /// A texture that names its pictures.
    Texture(SurfaceTexture),
    /// One that is a picture itself, as the older files have them.
    Holding(Image),
    Surface(Surface),
    Motions(Box<MotionTable>),
    Attacks(CombatManeuverTable),
    PaletteSet(PaletteSet),
    Clothing(Box<ClothingTable>),
    Detail(GfxObjDegradeInfo),
    /// A wave and its samples.
    Wave(Wave, Vec<u8>),
    Sounds(SoundTable),
    Emitter(Box<ParticleEmitterInfo>),
    Script(PhysicsScript),
    Scripts(PhysicsScriptTable),
}

/// The kind of the records whose ids begin as `id` does, for those that can be brought.
pub(super) fn kind_of(id: DataId) -> Option<Kind> {
    Some(match id.raw() >> 24 {
        0x01 => Kind::GfxObj,
        0x02 => Kind::Setup,
        0x03 => Kind::Animation,
        0x04 => Kind::Palette,
        0x05 => Kind::SurfaceTexture,
        0x06 => Kind::RenderSurface,
        0x08 => Kind::Surface,
        0x09 => Kind::MotionTable,
        0x0F => Kind::PaletteSet,
        0x10 => Kind::Clothing,
        0x11 => Kind::Degrade,
        0x30 => Kind::CombatTable,
        0x0A => Kind::Wave,
        0x20 => Kind::SoundTable,
        0x32 => Kind::Emitter,
        0x33 => Kind::Script,
        0x34 => Kind::ScriptTable,
        _ => return None,
    })
}

impl Thing {
    pub fn read(era: ContainerEra, id: DataId, bytes: &[u8]) -> Result<Self, AssetError> {
        fn of<T: Decode>(era: ContainerEra, id: DataId, b: &[u8]) -> Result<T, AssetError> {
            T::decode_payload_in(era, id, b)
        }
        let image = |head: RenderSurface| {
            let pixels = head.payload(bytes).ok_or(AssetError::Unsupported {
                what: "image size",
                value: head.image_size,
            })?;
            let pixels = pixels.to_vec();
            Ok::<_, AssetError>(Image { head, pixels })
        };
        Ok(match id.raw() >> 24 {
            0x01 => Self::Model(Box::new(of(era, id, bytes)?)),
            0x02 => Self::Setup(Box::new(of(era, id, bytes)?)),
            0x03 => Self::Animation(of(era, id, bytes)?),
            0x04 => Self::Palette(of(era, id, bytes)?),
            0x05 if era == ContainerEra::Classic => {
                Self::Holding(image(RenderSurface::from_classic_texture(id, bytes)?)?)
            }
            0x05 => Self::Texture(of(era, id, bytes)?),
            0x06 => Self::Picture(image(of(era, id, bytes)?)?),
            0x08 => Self::Surface(of(era, id, bytes)?),
            0x09 => Self::Motions(Box::new(of(era, id, bytes)?)),
            0x0F => Self::PaletteSet(of(era, id, bytes)?),
            0x10 => Self::Clothing(Box::new(of(era, id, bytes)?)),
            0x11 => Self::Detail(of(era, id, bytes)?),
            0x30 => Self::Attacks(of(era, id, bytes)?),
            0x0A => {
                let wave: Wave = of(era, id, bytes)?;
                let samples = wave.payload(bytes).ok_or(AssetError::Unsupported {
                    what: "size of a wave",
                    value: wave.data_size,
                })?;
                let samples = samples.to_vec();
                Self::Wave(wave, samples)
            }
            0x20 => Self::Sounds(of(era, id, bytes)?),
            0x32 => Self::Emitter(Box::new(of(era, id, bytes)?)),
            0x33 => Self::Script(of(era, id, bytes)?),
            0x34 => Self::Scripts(of(era, id, bytes)?),
            other => {
                return Err(AssetError::Unsupported {
                    what: "kind of record to borrow",
                    value: other,
                })
            }
        })
    }

    /// What it names, but for the bodies of a clothing table: those are the month's own.
    pub fn names(&self, era: ContainerEra) -> Vec<DataId> {
        let mut out = Vec::new();
        match self {
            Self::Model(m) => {
                out.extend(&m.surfaces);
                out.extend(detail_of(m, era));
            }
            Self::Setup(s) => s.sub_data_ids(&mut out),
            Self::Animation(a) => a.sub_data_ids(&mut out),
            Self::Picture(i) | Self::Holding(i) => out.extend(i.head.default_palette_id),
            Self::Texture(t) => t.sub_data_ids(&mut out),
            Self::Surface(s) => s.sub_data_ids(&mut out),
            Self::Motions(t) => t.sub_data_ids(&mut out),
            Self::PaletteSet(s) => s.sub_data_ids(&mut out),
            Self::Clothing(t) => {
                for effect in t.clothing_bases.values().flatten() {
                    out.push(effect.object_id);
                    for t in &effect.texture_effects {
                        out.extend([t.old_texture, t.new_texture]);
                    }
                }
                for t in t.palette_templates.values() {
                    out.push(t.icon);
                    out.extend(t.subpalette_effects.iter().map(|e| e.palette_set));
                }
            }
            Self::Detail(d) => d.sub_data_ids(&mut out),
            Self::Sounds(t) => {
                let rows = t.nodes.iter().flat_map(|n| &n.data);
                out.extend(rows.map(|row| row.sound_id));
            }
            Self::Emitter(e) => e.sub_data_ids(&mut out),
            Self::Script(s) => s.sub_data_ids(&mut out),
            Self::Scripts(t) => t.sub_data_ids(&mut out),
            Self::Palette(_) | Self::Attacks(_) | Self::Wave(..) => {}
        }
        out.retain(|id| id.raw() != 0);
        out
    }
}

/// The detail record the model `m` of files of `era` reaches, if there is one of that number.
pub(super) fn detail_of(m: &GfxObj, era: ContainerEra) -> Option<DataId> {
    match era {
        ContainerEra::Classic => Some(implicit_degrade_id(m.id)),
        ContainerEra::Modern => m.did_degrade,
    }
}

/// The records `hook` names.
pub(super) fn of_hook(hook: &AnimHook) -> Vec<DataId> {
    let mut out = Vec::new();
    hook.sub_data_ids(&mut out);
    out
}
