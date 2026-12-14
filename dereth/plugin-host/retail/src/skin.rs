//! The skin plugin windows are drawn in inside the retail client: the game's own window art,
//! label font and icons, cut from the install's data files as the desktop client cuts them for its
//! retail skin ([`dereth_plugin_ui::skin::retail`]); an icon is read the first time a window shows
//! it ([`DatIcons`]).
//!
//! The files are opened for reading beside the client's own handles, never written. Reading them
//! takes a moment, so the host reads them away from the client's thread ([`load_in_background`])
//! and draws its windows plainly until the art is in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use dereth_client_sdk::assets::texture_lookup::TextureLookup;
use dereth_client_sdk::assets::Decode;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::primitives::{AssetSource, DataId, TextureFormat};
use dereth_plugin_ui::skin::{self, RETAIL};
use dereth_render_cpu::{decode_surface, ExpandedPalette, PixelFormatId, SourcePixels};
use dereth_ui_kit::art::{Art, ArtSource, GivenFont, Image};

/// The plain skin: the retail skin's colours with no art and no font of the game's, for a host
/// that has no data files to read (a test, or a client whose files would not open).
#[must_use]
pub fn plain() -> Art {
    skin::retail_plain(None, None)
}

/// The retail skin from the data files in `dir` (the client's own folder).
///
/// # Errors
/// The files would not open.
pub fn retail(dir: &Path) -> Result<Art, String> {
    let store =
        Arc::new(RetailDatStore::open_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?);
    let lookup = TextureLookup::new(&store, 2);
    let mut pictures: BTreeMap<u32, Option<Image>> = BTreeMap::new();
    for part in RETAIL {
        for cut in part.cuts {
            pictures
                .entry(cut.image)
                .or_insert_with(|| picture(&lookup, cut.image));
        }
    }
    let load = |id: u32| pictures.get(&id).cloned().flatten();
    let icons: Arc<dyn ArtSource> = Arc::new(DatIcons {
        store: Arc::clone(&store),
    });
    Ok(skin::retail(font(&store, &lookup), Some(icons), &load))
}

/// The game's icons from the install's data files, for a window that shows one (`ui.icons`).
#[derive(Debug)]
pub struct DatIcons {
    store: Arc<RetailDatStore>,
}

impl ArtSource for DatIcons {
    fn icon(&self, did: u32) -> Option<Image> {
        picture(&TextureLookup::new(&self.store, 2), did)
    }

    fn fresh(&self) -> Arc<dyn ArtSource> {
        Arc::new(Self {
            store: Arc::clone(&self.store),
        })
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The retail skin read from `dir` away from the caller's thread: its answer arrives on the
/// receiver once read.
#[must_use]
pub fn load_in_background(dir: PathBuf) -> Receiver<Result<Arc<Art>, String>> {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("dereth-retail-skin".to_owned())
        .spawn(move || {
            let art = std::panic::catch_unwind(|| retail(&dir).map(Arc::new))
                .unwrap_or_else(|_| Err("reading the window art met a fault".to_owned()));
            let _ = tx.send(art);
        });
    if let Err(e) = spawned {
        let (tx, rx) = channel();
        let _ = tx.send(Err(format!("no thread to read the window art: {e}")));
        return rx;
    }
    rx
}

/// The game's label font, as the kit draws it; none where the data has none.
fn font(store: &RetailDatStore, lookup: &TextureLookup<'_>) -> Option<GivenFont> {
    let did = DataId(skin::FONT);
    let bytes = store.read(did).ok()?;
    let font = dereth_client_sdk::assets::ui::Font::decode_payload(did, &bytes).ok()?;
    let sheet = picture(lookup, font.foreground_surface.0)?;
    Some(skin::retail_font(
        &font,
        sheet.width,
        sheet.height,
        &sheet.bgra,
    ))
}

/// The picture `id` names, decoded to four bytes a pixel (blue, green, red, alpha); none where
/// the data has no such picture or it will not decode.
#[must_use]
pub fn picture(lookup: &TextureLookup<'_>, id: u32) -> Option<Image> {
    let (_, rs, bytes) = lookup.resolve(DataId(id)).ok()?;
    let payload = rs.payload(&bytes)?;
    let format = PixelFormatId::from_raw(rs.format);
    let (width, height) = (rs.width, rs.height);
    let bgra = match format {
        PixelFormatId::Dxt1
        | PixelFormatId::Dxt2
        | PixelFormatId::Dxt3
        | PixelFormatId::Dxt4
        | PixelFormatId::Dxt5 => {
            dereth_render_cpu::dxt::decode(format, payload, width, height).ok()?
        }
        PixelFormatId::P8 | PixelFormatId::Index16 => {
            let palette = rs
                .default_palette_id
                .and_then(|p| lookup.palette(p).ok())
                .and_then(|p| ExpandedPalette::from_dat(&p.colors_argb))?;
            let data = if format == PixelFormatId::P8 {
                decode_surface(
                    SourcePixels::Palettised8 {
                        indices: payload,
                        palette: &palette,
                        clip_map: false,
                    },
                    width,
                    height,
                )
            } else {
                let indices: Vec<u16> = payload
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                decode_surface(
                    SourcePixels::Palettised16 {
                        indices: &indices,
                        palette: &palette,
                        clip_map: false,
                    },
                    width,
                    height,
                )
            }
            .ok()?;
            (data.format == TextureFormat::Bgra8).then_some(())?;
            data.levels.into_iter().next()?
        }
        PixelFormatId::CustomRawJpeg => {
            let data = decode_surface(SourcePixels::Jpeg(payload), width, height).ok()?;
            return Some(Image {
                width: data.width,
                height: data.height,
                bgra: data.levels.into_iter().next()?,
            });
        }
        other => {
            let data = decode_surface(
                SourcePixels::Direct {
                    format: other,
                    bits: payload,
                    pitch: 0,
                },
                width,
                height,
            )
            .ok()?;
            (data.format == TextureFormat::Bgra8).then_some(())?;
            data.levels.into_iter().next()?
        }
    };
    (bgra.len() >= width as usize * height as usize * 4).then_some(Image {
        width,
        height,
        bgra,
    })
}
