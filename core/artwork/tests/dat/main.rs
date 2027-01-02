//! Behaviour: none (tooling: what a world borrows from another month, over the data files)
//! Between the files of February 2005 and the end of retail, both ways: every body with motions of
//! its own, every clothing table and every table of sounds or effects is brought into the other
//! month and read back.

mod land;

use std::collections::{BTreeMap, BTreeSet};

use dereth_artwork::borrow::{make, pin, symbols, Borrow, Found, LeftOut, Target, What};
use dereth_artwork::make::Made;
use dereth_artwork::own::{number, WorldLock};
use dereth_artwork::symbol::Kind;
use dereth_assets::audio::{SoundTable, Wave};
use dereth_assets::effect_numbering::EffectNumbering;
use dereth_assets::geometry::implicit_degrade_id;
use dereth_assets::motion::PhysicsScriptTable;
use dereth_assets::{
    decode_any_in, ClothingTable, Decode, Palette, RenderSurface, Setup, SubDataIds, SurfaceTexture,
};
use dereth_dat::{divine_type_in, ContainerEra, DatFile, RetailDatStore};
use dereth_pack::borrowed::Source;
use dereth_primitives::{DataId, EraId};
use dereth_render_cpu::palette::ExpandedPalette;

fn older() -> RetailDatStore {
    dereth_dat::testing::open_classic_store_or_fail()
}

fn later() -> RetailDatStore {
    dereth_dat::testing::open_store_or_fail()
}

fn era(f: &DatFile) -> EraId {
    match f.era() {
        ContainerEra::Classic => EraId::Infiltration,
        ContainerEra::Modern => EraId::Eor,
    }
}

fn ids(f: &DatFile, kind: u32) -> Vec<DataId> {
    f.iter_ids().filter(|i| i.raw() >> 24 == kind).collect()
}

/// What `named` of `from` is in `to`, its ids, and what is left out.
fn bring(from: &DatFile, to: &DatFile, named: &[DataId]) -> (Vec<Made>, WorldLock, Vec<LeftOut>) {
    let row = Borrow {
        symbol: "test:guard".into(),
        from: "another".into(),
        named: named.to_vec(),
    };
    let found = |id| {
        let bytes = from.read(id).ok();
        Ok(bytes.map(|bytes| Found {
            bytes,
            era: from.era(),
            source: Source::Set("another".into()),
        }))
    };
    let pinned = pin(&row, &found).unwrap();
    let mut lock = WorldLock::default();
    let all = symbols(&row.symbol, &pinned);
    number(&mut lock, all.iter().map(|(k, s)| (*k, s.as_str()))).unwrap();
    let target = Target {
        era: era(to),
        below: &|id| to.read(id).ok(),
    };
    let others = |_: &_, id| Ok((from.era(), from.read(id).map_err(|e| e.to_string())?));
    let id = |kind: Kind, sym: &str| lock.get(kind, sym);
    let (made, left) = make(&row.symbol, &pinned, target, &others, &id)
        .unwrap_or_else(|e| panic!("{named:?}: {e}"));
    (made, lock, left)
}

/// Every record reads as what it is, under its own id, and all it names is there.
fn stands(made: &[Made], from: &DatFile, to: &DatFile, named: &[DataId]) {
    let layout = to.era();
    let new: BTreeSet<DataId> = made.iter().map(|m| m.id).collect();
    assert_eq!(new.len(), made.len(), "{named:?}: two records of one id");
    for m in made {
        assert!(to.read(m.id).is_err(), "{:?} is the month's own", m.id);
        let mut names = Vec::new();
        let kind = divine_type_in(layout, m.id).unwrap();
        // An image texture of the older files is its picture.
        let holds = layout == ContainerEra::Classic && m.id.raw() >> 24 == 5;
        if holds {
            let t = RenderSurface::from_classic_texture(m.id, &m.bytes).unwrap();
            assert!(t.payload(&m.bytes).is_some());
            names.extend(t.default_palette_id);
        } else {
            let asset = decode_any_in(layout, kind, m.id, &m.bytes)
                .unwrap_or_else(|e| panic!("{named:?}: {:?}: {e}", m.id));
            asset.sub_data_ids(&mut names);
            if m.id.raw() >> 24 == 0x20 {
                let t = SoundTable::decode_payload_in(layout, m.id, &m.bytes).unwrap();
                names.extend(t.nodes.iter().flat_map(|n| &n.data).map(|row| row.sound_id));
            }
        }
        if layout == ContainerEra::Classic && m.id.raw() >> 24 == 1 {
            let detail = implicit_degrade_id(m.id);
            assert!(to.read(detail).is_err(), "{detail:?} is another model's");
        }
        for n in names.into_iter().filter(|n| n.raw() != 0) {
            // A larger picture is in a file of its own, and some records name what never was.
            let there = new.contains(&n) || to.read(n).is_ok() || from.read(n).is_err();
            assert!(
                there,
                "{named:?}: {:?} names {n:?}, which isn't there",
                m.id
            );
        }
    }
}

/// What was left out of all of them, counted.
#[derive(Default, Debug)]
struct Count {
    things: usize,
    records: usize,
    bytes: usize,
    left: BTreeMap<&'static str, (usize, usize)>,
}

impl Count {
    fn add(&mut self, made: &[Made], left: &[LeftOut]) {
        self.things += 1;
        self.records += made.len();
        self.bytes += made.iter().map(|m| m.bytes.len()).sum::<usize>();
        let mut kinds = BTreeMap::<_, usize>::new();
        for l in left {
            *kinds
                .entry(match l.what {
                    What::Motion(_) => "motions",
                    What::Part { .. } => "parts",
                    What::Bodies(_) => "bodies",
                    What::Colors => "colors",
                    What::LargerPicture(_) => "larger pictures",
                    What::Sound(_) => "sounds",
                    What::Script(_) => "effects",
                    What::Missing(_) => "missing",
                })
                .or_default() += 1;
        }
        for (kind, n) in kinds {
            let c = self.left.entry(kind).or_default();
            *c = (c.0 + 1, c.1 + n);
        }
    }
}

fn bodies_go(from: &DatFile, to: &DatFile) -> Count {
    let (mut count, mut done) = (Count::default(), BTreeSet::new());
    for id in ids(from, 2) {
        let s = Setup::decode_payload_in(from.era(), id, &from.read(id).unwrap()).unwrap();
        let motions = s.default_mtable_id;
        if motions.raw() == 0 || !done.insert((motions, s.parts.clone())) {
            continue;
        }
        let named = [id, motions];
        let (made, _, left) = bring(from, to, &named);
        stands(&made, from, to, &named);
        let body = made.iter().find(|m| m.id.raw() >> 24 == 2).unwrap();
        let there = Setup::decode_payload_in(to.era(), body.id, &body.bytes).unwrap();
        assert_eq!(there.parts.len(), s.parts.len());
        count.add(&made, &left);
    }
    count
}

fn clothes_go(from: &DatFile, to: &DatFile) -> Count {
    let mut count = Count::default();
    for id in ids(from, 0x10) {
        let (made, _, left) = bring(from, to, &[id]);
        stands(&made, from, to, &[id]);
        count.add(&made, &left);
    }
    count
}

#[test]
fn a_body_with_its_motions_goes_into_the_other_month_and_all_it_names_is_there() {
    let (older, later) = (older(), later());
    println!("into 2005: {:?}", bodies_go(later.portal(), older.portal()));
    println!(
        "into the end: {:?}",
        bodies_go(older.portal(), later.portal())
    );
}

#[test]
fn clothing_goes_into_the_other_month_and_all_it_names_is_there() {
    let (older, later) = (older(), later());
    println!(
        "into 2005: {:?}",
        clothes_go(later.portal(), older.portal())
    );
    println!(
        "into the end: {:?}",
        clothes_go(older.portal(), later.portal())
    );
}

/// A wave's header and its samples, when there is such a wave.
type Heard = Option<(Vec<u8>, Vec<u8>)>;

/// What a sound table of `from` plays for each sound, by the number `later` gives it, where a wave
/// that is in `made` is that one.
fn played(
    (id, bytes): (DataId, &[u8]),
    from: &DatFile,
    made: &[Made],
    later: impl Fn(u32) -> u32,
) -> BTreeMap<u32, Vec<Heard>> {
    let wave = |id: DataId| {
        let new = made.iter().find(|m| m.id == id).map(|m| m.bytes.clone());
        let bytes = new.or_else(|| from.read(id).ok())?;
        let w = Wave::decode_payload_in(from.era(), id, &bytes).unwrap();
        let samples = w.payload(&bytes).unwrap().to_vec();
        Some((w.header, samples))
    };
    let t = SoundTable::decode_payload_in(from.era(), id, bytes).unwrap();
    let rows = t.nodes.iter().skip(1);
    rows.map(|n| {
        let waves = n.data.iter().map(|row| wave(row.sound_id)).collect();
        (later(n.key), waves)
    })
    .collect()
}

/// Every table of the kind `kind` of `from` is brought to `to`; the number each row had, by the last
/// files' numbers, is the one it has there, but for those left out.
fn tables_go(from: &DatFile, to: &DatFile, kind: u32) -> Count {
    let mut count = Count::default();
    let numbers = |f: &DatFile| EffectNumbering::read(f.era(), |id| f.read(id).ok());
    let (theirs, ours) = (numbers(from), numbers(to));
    for id in ids(from, kind) {
        let (made, _, left) = bring(from, to, &[id]);
        stands(&made, from, to, &[id]);
        let new = made.iter().find(|m| m.id.raw() >> 24 == kind).unwrap();
        let bytes = from.read(id).unwrap();
        if kind == 0x20 {
            let mut was = played((id, &bytes), from, &[], |n| theirs.sound_from_files(n));
            was.retain(|n, _| ours.sound_in_files(*n).is_some());
            let is = played((new.id, &new.bytes), to, &made, |n| {
                ours.sound_from_files(n)
            });
            assert!(was == is, "{id:?} plays something else");
        } else {
            let rows = |f: &DatFile, id, b: &[u8]| {
                PhysicsScriptTable::decode_payload_in(f.era(), id, b)
                    .unwrap()
                    .script_table
            };
            let was = rows(from, id, &bytes).into_iter().filter_map(|(n, its)| {
                let n = ours.script_in_files(theirs.script_from_files(n))?;
                Some((n, its.len()))
            });
            let is = rows(to, new.id, &new.bytes).into_iter();
            assert!(
                was.eq(is.map(|(n, its)| (n, its.len()))),
                "{id:?} has other effects"
            );
        }
        count.add(&made, &left);
    }
    count
}

#[test]
fn sounds_and_effects_go_into_the_other_month_under_its_numbers() {
    let (older, later) = (older(), later());
    let (older, later) = (older.portal(), later.portal());
    for (what, kind) in [("sound tables", 0x20), ("script tables", 0x34)] {
        println!("{what} into 2005: {:?}", tables_go(later, older, kind));
        println!("{what} into the end: {:?}", tables_go(older, later, kind));
    }
}

/// The number a borrowed record had, which its name ends in.
fn number_in(name: &str) -> DataId {
    DataId(u32::from_str_radix(&name[name.len() - 8..], 16).unwrap())
}

/// The picture the texture `id` of the later files shows, and its record.
fn shows(from: &DatFile, id: DataId) -> (RenderSurface, Vec<u8>) {
    let t = SurfaceTexture::decode_payload_in(from.era(), id, &from.read(id).unwrap()).unwrap();
    let mut levels = t.source_levels.into_iter();
    let (level, bytes) = levels.find_map(|l| Some((l, from.read(l).ok()?))).unwrap();
    let picture = RenderSurface::decode_payload_in(from.era(), level, &bytes).unwrap();
    (picture, bytes)
}

/// How far the pictures of the later body `id` are from what they become in 2005, of 255: on the
/// whole, and the part of their pixels that is off by more than 16.
fn how_far(
    id: DataId,
    motions: DataId,
    older: &RetailDatStore,
    later: &RetailDatStore,
) -> (f64, f64) {
    let (from, to) = (later.portal(), older.portal());
    let (made, lock, _) = bring(from, to, &[id, motions]);
    let made: BTreeMap<DataId, &Made> = made.iter().map(|m| (m.id, m)).collect();
    let palette = |era, id, bytes: &[u8]| {
        let p = Palette::decode_payload_in(era, id, bytes).unwrap();
        ExpandedPalette::from_dat(&p.colors_argb).unwrap()
    };
    let (mut sum, mut off, mut all) = (0u64, 0u64, 0u64);
    for (name, new) in lock.of(Kind::SurfaceTexture) {
        let Some(m) = made.get(&DataId(new)) else {
            continue;
        };
        let (was, bytes) = shows(from, number_in(name));
        let is = RenderSurface::from_classic_texture(m.id, &m.bytes).unwrap();
        let (Some(p), Some(q), 101) = (was.default_palette_id, is.default_palette_id, was.format)
        else {
            continue;
        };
        let p = palette(from.era(), p, &from.read(p).unwrap());
        let q = match made.get(&q) {
            Some(m) => palette(to.era(), q, &m.bytes),
            None => palette(to.era(), q, &to.read(q).unwrap()),
        };
        let wide = was.payload(&bytes).unwrap().as_chunks::<2>().0;
        for (n, k) in wide.iter().zip(is.payload(&m.bytes).unwrap()) {
            let a = p.get_color32(u16::from_le_bytes(*n)).to_le_bytes();
            let b = q.get_color32(u16::from(*k) * 8).to_le_bytes();
            let far = (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            sum += u64::from(far);
            off += u64::from(far > 16);
            all += 1;
        }
    }
    let all = all.max(1) as f64;
    (sum as f64 / all, off as f64 / all)
}

#[test]
fn a_body_of_the_end_of_retail_keeps_its_colors_in_2005() {
    let (older, later) = (older(), later());
    let from = later.portal();
    let (mut worst, mut seen) = ((0.0, 0.0), BTreeSet::new());
    for id in ids(from, 2) {
        let s = Setup::decode_payload_in(from.era(), id, &from.read(id).unwrap()).unwrap();
        if s.default_mtable_id.raw() == 0 || !seen.insert((s.default_mtable_id, s.parts)) {
            continue;
        }
        let far = how_far(id, s.default_mtable_id, &older, &later);
        assert!(far.0 < 5.0 && far.1 < 0.02, "{id:?}: {far:?}");
        worst = (far.0.max(worst.0), far.1.max(worst.1));
    }
    println!("the most off: {worst:?}");
}

#[test]
fn clothing_for_people_stays_in_the_palette_of_their_body() {
    /// The palette of people's bodies in every month.
    const PEOPLE: DataId = DataId(0x0400_007E);
    let (older, later) = (older(), later());
    let (from, to) = (later.portal(), older.portal());
    let mut textures = [0usize; 2];
    for id in ids(from, 0x10) {
        let t = ClothingTable::decode_payload_in(from.era(), id, &from.read(id).unwrap()).unwrap();
        if !t.clothing_bases.contains_key(&DataId(0x0200_0001)) {
            continue;
        }
        let (made, lock, _) = bring(from, to, &[id]);
        let made: BTreeMap<u32, &Made> = made.iter().map(|m| (m.id.raw(), m)).collect();
        for (name, new) in lock.of(Kind::SurfaceTexture) {
            let Some(m) = made.get(&new) else { continue };
            let (was, _) = shows(from, number_in(name));
            let Some(was) = was.default_palette_id.filter(|_| was.format == 101) else {
                continue;
            };
            let is = RenderSurface::from_classic_texture(m.id, &m.bytes).unwrap();
            textures[usize::from(was == PEOPLE)] += 1;
            let stays = is.default_palette_id == Some(PEOPLE);
            assert_eq!(stays, was == PEOPLE, "{id:?}: {name}");
        }
    }
    println!("in a palette of their own, in people's: {textures:?}");
    assert!(textures[1] > textures[0]);
}

/// A garment's row may name all that its weenie does: the model that lies on the ground, which its
/// clothing has too, and the palette, which for most is people's own.
#[test]
fn a_garment_with_its_model_and_palette_is_worn_as_it_is_without_them() {
    const PEOPLE: DataId = DataId(0x0200_0001);
    const PALETTE: DataId = DataId(0x0400_007E);
    let (older, later) = (older(), later());
    let mut seen = 0;
    for (from, to) in [(&later, &older), (&older, &later)] {
        let (from, to) = (from.portal(), to.portal());
        let table = |f: &DatFile, id, bytes: &[u8]| {
            ClothingTable::decode_payload_in(f.era(), id, bytes).unwrap()
        };
        for id in ids(from, 0x10) {
            let t = table(from, id, &from.read(id).unwrap());
            let lies = |id: &&DataId| {
                let setup = from.read(**id).ok();
                let setup = setup.map(|b| Setup::decode_payload_in(from.era(), **id, &b).unwrap());
                setup.is_some_and(|s| s.parts.len() == 1)
            };
            let Some(model) = t.clothing_bases.keys().find(lies) else {
                continue;
            };
            if !t.clothing_bases.contains_key(&PEOPLE) {
                continue;
            }
            seen += 1;
            let worn = |named: &[DataId]| {
                let (made, lock, _) = bring(from, to, named);
                stands(&made, from, to, named);
                let its = |kind| lock.get(kind, "test:guard").map(DataId);
                let id = its(Kind::Clothing).unwrap();
                let bytes = |id| made.iter().find(|m| m.id == id).map(|m| m.bytes.clone());
                let t = table(to, id, &bytes(id).unwrap());
                let (own, palette) = (its(Kind::Setup), its(Kind::Palette));
                let in_it = made.iter().filter(|m| m.id.raw() >> 24 == 5);
                let in_it = in_it.filter(|m| {
                    to.era() == ContainerEra::Classic && {
                        let i = RenderSurface::from_classic_texture(m.id, &m.bytes).unwrap();
                        i.default_palette_id.is_some() && i.default_palette_id == palette
                    }
                });
                let parts = t.clothing_bases.get(&PEOPLE).map(Vec::len);
                let ground = own.map(|o| t.clothing_bases.contains_key(&o));
                let mut bodies = t.clothing_bases.into_keys().collect::<BTreeSet<_>>();
                bodies.retain(|b| Some(*b) != own && b != model);
                (bodies, parts, ground, in_it.count())
            };
            let (bodies, parts, _, _) = worn(&[id]);
            assert_eq!(
                worn(&[id, *model, PALETTE]),
                (bodies, parts, Some(true), 0),
                "{id:?} with {model:?}"
            );
        }
    }
    println!("garments with a model of their own: {seen}");
    assert!(seen > 1000);
}
