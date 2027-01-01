//! What the converter makes, and with which ids: new ids handed out in order ([`Ids`]), the
//! records made ([`Records`]), and AC2's pictures as AC1 images and image textures, one each per
//! picture list ([`Pictures`]).
//!
//! **Pictures** keep AC2's own size and blocks: a picture's largest level becomes an AC1 image,
//! a block-compressed one in the same format, so nothing is lost or re-encoded. The client's
//! texture detail setting scales them as it does its own.

use std::collections::BTreeMap;

use dereth_assets::{RenderSurface, SurfaceTexture};
use dereth_primitives::DataId;

use crate::source::Ac2;

/// `A8R8G8B8`'s pixel format id.
pub const PFID_A8R8G8B8: u32 = 21;

/// New ids, handed out in order from the first free one of each kind the converter uses: the
/// land's band of each ([`dereth_dat::bands::land`]), or the props band ([`Ids::props`]).
#[derive(Clone, Debug)]
pub struct Ids {
    /// Each kind's next id and the last of its band.
    next: BTreeMap<u32, (u32, u32)>,
}

/// The kinds of record the converter makes.
const KINDS: [u32; 11] = [
    0x01, 0x02, 0x03, 0x05, 0x06, 0x08, 0x0D, 0x11, 0x12, 0x32, 0x33,
];

/// Those of them that a prop takes the land's next id for, and none of its own band: the emitters
/// and the script of what it plays.
const LANDS: [u32; 2] = [0x32, 0x33];

impl Default for Ids {
    fn default() -> Self {
        Self {
            next: KINDS
                .iter()
                .map(|&k| (k, dereth_dat::bands::land(k)))
                .collect(),
        }
    }
}

impl Ids {
    /// Ids for the props in a land's rooms: each kind the bands number, from its props band
    /// ([`dereth_dat::bands::props`]). A prop's record of another kind, and its emitters and
    /// script, take the land's next ([`Ids::borrowing`]).
    #[must_use]
    pub fn props() -> Self {
        Self {
            next: KINDS
                .iter()
                .filter(|k| !LANDS.contains(k))
                .filter_map(|&k| Some((k, dereth_dat::bands::props(k)?)))
                .collect(),
        }
    }

    /// `f`'s result, run with these ids numbering the kinds they do not from `other`'s next,
    /// which `other` goes on from afterwards.
    pub fn borrowing<T>(&mut self, other: &mut Self, f: impl FnOnce(&mut Self) -> T) -> T {
        let lent: Vec<u32> = other
            .next
            .keys()
            .filter(|k| !self.next.contains_key(k))
            .copied()
            .collect();
        for k in &lent {
            if let Some(n) = other.next.remove(k) {
                self.next.insert(*k, n);
            }
        }
        let r = f(self);
        for k in &lent {
            if let Some(n) = self.next.remove(k) {
                other.next.insert(*k, n);
            }
        }
        r
    }

    /// Ids in a block of their own: every kind the converter makes, from low id `first` to `last`
    /// (the low sixteen bits), in a band no other part of the land numbers in.
    #[must_use]
    pub fn block(first: u16, last: u16) -> Self {
        let (first, last) = (u32::from(first), u32::from(last));
        Self {
            next: KINDS
                .iter()
                .map(|&k| (k, ((k << 24) | first, (k << 24) | last)))
                .collect(),
        }
    }

    /// The next id of the kind whose ids start with byte `kind`.
    ///
    /// # Panics
    /// A kind these ids do not make, or one whose band is spent: the next id would be another
    /// band's, or no record of the kind's type.
    pub fn next(&mut self, kind: u32) -> DataId {
        let (n, last) = self
            .next
            .get_mut(&kind)
            .expect("a kind the converter makes");
        let id = *n;
        assert!(
            id <= *last,
            "the ids of kind {kind:#04X} are spent: {id:#010X} is past {last:#010X}"
        );
        *n += 1;
        DataId(id)
    }
}

/// Where a new record's id comes from: the next of its kind, given the record's kind (the id's
/// first byte) and a name that says what it is, the same for the same thing every time it is made
/// (`picture 40100061 256`, `surface …`, `environment 0100004A`). A builder that numbers records
/// by what they are (a lockfile) numbers them by it; [`Ids`] hands them out in order.
pub trait NewIds {
    /// The id of the new record of kind `kind` named `name`.
    fn next_for(&mut self, kind: u32, name: &str) -> DataId;
}

impl NewIds for Ids {
    fn next_for(&mut self, kind: u32, _name: &str) -> DataId {
        self.next(kind)
    }
}

/// The records the converter adds or writes over, by id.
#[derive(Debug, Default)]
pub struct Records(pub BTreeMap<DataId, Vec<u8>>);

impl Records {
    pub fn add(&mut self, id: DataId, bytes: Vec<u8>) {
        self.0.insert(id, bytes);
    }
}

/// AC2's pictures as AC1 images and image textures, one each per picture list.
#[derive(Debug, Default)]
pub struct Pictures {
    made: BTreeMap<u32, (DataId, String)>,
}

impl Pictures {
    /// Picture list `list`'s largest level as an AC1 image texture: its id, and a note of its
    /// size and format.
    pub fn texture(
        &mut self,
        ac2: &Ac2,
        list: u32,
        category: u32,
        ids: &mut dyn NewIds,
        out: &mut Records,
    ) -> Result<(DataId, String), String> {
        if let Some(m) = self.made.get(&list) {
            return Ok(m.clone());
        }
        let (format, w, h, px) =
            ac2_image(ac2, list).ok_or_else(|| format!("AC2 picture {list:08X} will not read"))?;
        let name = format!("picture {list:08X}");
        let (rs_id, st_id) = (ids.next_for(0x06, &name), ids.next_for(0x05, &name));
        let rs = RenderSurface {
            id: rs_id,
            data_category: category,
            width: w,
            height: h,
            format,
            image_size: u32::try_from(px.len()).unwrap_or(u32::MAX),
            data_offset: 0x18,
            default_palette_id: None,
        };
        out.add(rs_id, rs.encode(&px));
        let st = SurfaceTexture {
            id: st_id,
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![rs_id],
        };
        out.add(st_id, st.encode());
        let note = format!("{w}x{h} {}", format_name(format));
        self.made.insert(list, (st_id, note.clone()));
        Ok((st_id, note))
    }
}

fn format_name(format: u32) -> String {
    match format {
        0x3154_5844 => "DXT1".into(),
        0x3354_5844 => "DXT3".into(),
        0x3554_5844 => "DXT5".into(),
        PFID_A8R8G8B8 => "A8R8G8B8".into(),
        f => format!("{f:#X}"),
    }
}

/// An AC2 picture list's largest level, as an AC1 image: its pixel format, size and pixels.
/// Block-compressed pictures keep their blocks; any other is expanded to 32 bits a texel.
fn ac2_image(ac2: &Ac2, list: u32) -> Option<(u32, u32, u32, Vec<u8>)> {
    use auberean_assets::picture::{Picture, Texture};
    use dereth_render_cpu::pixel_format::PixelFormatId;
    let t: Texture = ac2.record(list)?;
    let p: Picture = t
        .levels
        .iter()
        .filter_map(|l| ac2.record::<Picture>(l.0))
        .max_by_key(|p| p.width.max(p.height))?;
    let f = PixelFormatId::from_raw(p.format);
    match f {
        PixelFormatId::Dxt1 | PixelFormatId::Dxt3 | PixelFormatId::Dxt5 => {
            let blocks = (p.width.div_ceil(4) * p.height.div_ceil(4)) as usize;
            let per = if f == PixelFormatId::Dxt1 { 8 } else { 16 };
            let bytes = p.bytes.get(..blocks * per)?.to_vec();
            Some((p.format, p.width, p.height, bytes))
        }
        _ => {
            let rgba = ac2.largest_picture(list)?;
            let bgra = rgba
                .texels
                .chunks(4)
                .flat_map(|t| [t[2], t[1], t[0], t[3]])
                .collect();
            Some((PFID_A8R8G8B8, rgba.width, rgba.height, bgra))
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the converter's ids)
    use super::*;

    #[test]
    fn ids_are_handed_out_in_order_per_kind() {
        let mut ids = Ids::default();
        assert_eq!(ids.next(0x06), DataId(0x0600_C000));
        assert_eq!(ids.next(0x05), DataId(0x0500_C000));
        assert_eq!(ids.next(0x06), DataId(0x0600_C001));
        assert_eq!(ids.next(0x01), DataId(0x0100_C000));
        assert_eq!(ids.next(0x08), DataId(0x0800_C000));
    }

    /// A prop numbers its setups from the props band and its emitters from the land's, where the
    /// land goes on numbering them, so no two records share an id.
    #[test]
    fn props_borrow_the_lands_kinds_they_do_not_number() {
        let (mut props, mut land) = (Ids::props(), Ids::default());
        assert_eq!(land.next(0x32), DataId(0x3200_C000));
        let (setup, emitter) = props.borrowing(&mut land, |ids| (ids.next(0x02), ids.next(0x32)));
        assert_eq!(setup, DataId(0x0200_6000));
        assert_eq!(emitter, DataId(0x3200_C001));
        assert_eq!(land.next(0x32), DataId(0x3200_C002));
        assert_eq!(land.next(0x02), DataId(0x0200_C000));
    }
}
