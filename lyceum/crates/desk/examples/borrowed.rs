//! Pictures of what a world borrows from other months, beside what it is there, drawn off screen by
//! the client's own renderer:
//!
//! ```text
//! borrowed <world.toml> --store <dir> --out <dir> [--dats <dir>]… [--captures <dir>]… [--list]
//! ```
//!
//! Each thing is a picture called by its name: on the left as the month or the set of files it is
//! from has it, on the right as the last month of the world has it. Clothing is drawn on a person,
//! and once more with all that is from one month, in `all-clothing-<month>.png`. What can't come along is
//! printed. Nothing is got from the network, and with `--list` nothing is drawn.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_artwork::borrow::summary;
use dereth_artwork::own::Own;
use dereth_artwork::symbol::Kind;
use dereth_dat::decompose::WorldRecords as _;
use dereth_dat::RetailDatStore;
use dereth_datfetch::Catalogue;
use dereth_pack::lineage::Lineage;
use dereth_primitives::asset::TextureData;
use dereth_primitives::DataId;
use dereth_render::device::Backend;
use dereth_rules::appearance::{Look, LookFiles as _};
use dereth_scene::preview::build_obj_desc;
use lyceum_annals::repository;
use lyceum_dats::{Months, Places, State};
use lyceum_foundry::dresser::{Dresser, Question};
use lyceum_looks::drawer::Drawer;
use lyceum_looks::{start, DatFiles, ObjDesc, Wardrobe};

/// How large a picture is, and the color behind it.
const SIDE: u32 = 512;
const GROUND: [u8; 3] = [96, 96, 104];
/// A person, and the palette of one.
const PERSON: (u32, u32) = (0x0200_0001, 0x0400_007E);

type Named = BTreeMap<Kind, u32>;

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let world = PathBuf::from(args.next().ok_or("which world?")?);
    let (mut places, mut out, mut list) = (Places::default(), None, false);
    while let Some(arg) = args.next() {
        let mut folder = || args.next().map(PathBuf::from).ok_or("which folder?");
        match arg.to_str() {
            Some("--store") => places.store = folder()?,
            Some("--out") => out = Some(folder()?),
            Some("--dats") => places.pairs.push(folder()?),
            Some("--captures") => places.captures.push(folder()?),
            Some("--list") => list = true,
            _ => return Err(format!("what is {}?", arg.display())),
        }
    }
    let lineage = repository::lineage(&world)?;
    let (own, wrong) = Own::of_world(&lineage, &world);
    for e in wrong {
        println!("NOT READ: {e}");
    }
    let last = own.last().ok_or("it brings nothing")?.to_owned();
    let begun = lineage.begun.as_ref();
    places.base = begun.map_or_else(|| world.clone(), |b| b.world.clone());
    let months = open(&lineage, &places);
    months.bring(own.clone());
    let at = lineage.position(&last).ok_or("its month is missing")?;
    let after = month(&months, at, &last)?;
    let brought = months.brought(at)?.ok_or("nothing is brought to it")?;
    println!("{last}: {} records", brought.len());
    for e in &brought.wrong {
        println!("NOT MADE: {e}");
    }
    for line in summary(&brought.without) {
        println!("{line}");
    }
    if list {
        return Ok(());
    }

    let out = out.ok_or("which folder for the pictures?")?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // What it is there is looked at in the world this one begins in.
    let lender = match &lineage.begun {
        Some(begun) => repository::lineage(&begun.world)?,
        None => lineage,
    };
    let lent = open(&lender, &places);
    let mut before: BTreeMap<String, Result<Arc<RetailDatStore>, String>> = BTreeMap::new();
    let mut drawer = Drawer::open(Arc::clone(&after), Backend::Vulkan, SIDE)?.on(GROUND);
    let mut all: BTreeMap<&str, [Vec<Named>; 2]> = BTreeMap::new();
    for (b, _) in own.borrows(&last) {
        let (b, from) = (&b.item, &b.item.from);
        let kinds = || b.names().map(|(kind, _)| kind);
        let there: Named = kinds().zip(b.named.iter().map(|id| id.raw())).collect();
        let ids = b
            .names()
            .filter_map(|(k, sym)| Some((k, own.lock.get(k, sym)?)));
        let here: Named = ids.collect();
        let store = before
            .entry(from.clone())
            .or_insert_with(|| their(from, &lender, &lent, &places));
        let left = match store {
            Ok(store) => drawn(&mut drawer, store, std::slice::from_ref(&there))?,
            Err(why) => {
                println!("{}: only as it is here ({why})", b.symbol);
                None
            }
        };
        let right = drawn(&mut drawer, &after, std::slice::from_ref(&here))?;
        write(&out, &b.symbol, left, right)?;
        if here.contains_key(&Kind::Clothing) && !here.contains_key(&Kind::Setup) {
            let pieces = all.entry(from.as_str()).or_default();
            pieces[0].push(there);
            pieces[1].push(here);
        }
    }
    for (from, [there, here]) in &all {
        let left = match &before[*from] {
            Ok(store) => drawn(&mut drawer, store, there)?,
            Err(_) => None,
        };
        let right = drawn(&mut drawer, &after, here)?;
        write(&out, &format!("all-clothing-{from}"), left, right)?;
    }
    Ok(())
}

fn open(lineage: &Lineage, places: &Places) -> Months {
    let layers = lineage.layers.iter().map(|l| l.files.clone());
    Months::new(&layers.collect::<Vec<_>>(), places.clone(), || {})
}

/// The files of the month at `at`, which is called `name`.
fn month(months: &Months, at: usize, name: &str) -> Result<Arc<RetailDatStore>, String> {
    months.want(&[at]);
    months.wait();
    let state = months.state(at);
    if state != State::Own {
        return Err(format!("{name}'s files aren't here: {state:?}"));
    }
    let month = months.own(at)?.ok_or("they are gone")?;
    Ok(Arc::new(month.store()?))
}

/// The files of `from`: a month of the world `lender`, or a whole set.
fn their(
    from: &str,
    lender: &Lineage,
    lent: &Months,
    places: &Places,
) -> Result<Arc<RetailDatStore>, String> {
    if let Some(at) = lender.position(from) {
        return month(lent, at, from);
    }
    let catalogue = Catalogue::built_in();
    let set = catalogue.set(from).ok_or("it is no month and no set")?;
    let stores = places
        .pairs
        .iter()
        .filter_map(|dir| RetailDatStore::open_dir(dir).ok());
    let is = |s: &RetailDatStore| {
        s.portal_file().iterations().into_iter().max() == set.iterations.portal
    };
    let store = stores.into_iter().find(is);
    store
        .map(Arc::new)
        .ok_or_else(|| format!("no --dats has the {} files", set.label))
}

/// A picture of the body among `named`, or of a person in the clothing they are, by `store`.
fn drawn(
    drawer: &mut Drawer,
    store: &Arc<RetailDatStore>,
    named: &[Named],
) -> Result<Option<TextureData>, String> {
    let wardrobe = Wardrobe::new(Arc::clone(store), Arc::new(Dresser::new(None)));
    let scheme = |table: u32| {
        let first = wardrobe.schemes(table).into_iter().min();
        first.and_then(|s| i32::try_from(s).ok())
    };
    let one = |kind: Kind| named.iter().find_map(|n| n.get(&kind)).copied();
    let clothing = one(Kind::Clothing);
    let setup = one(Kind::Setup);
    // A creature is asked for as a thing, which has its clothing table on without a server's word.
    let look = Look {
        setup: Some(setup.unwrap_or(PERSON.0)),
        palette_base: match setup {
            Some(_) => one(Kind::Palette),
            None => Some(PERSON.1),
        },
        clothing_base: clothing.filter(|_| setup.is_some()),
        palette_template: clothing.and_then(scheme),
        ..Look::default()
    };
    let of = Question {
        look,
        wields: Vec::new(),
    };
    let Some(mut body) = wardrobe.body(&of, 1.0, one(Kind::MotionTable)) else {
        return Ok(None);
    };
    if setup.is_none() {
        let tables = named.iter().filter_map(|n| n.get(&Kind::Clothing));
        let worn: Vec<(u32, u32)> = tables
            .map(|table| {
                (
                    *table,
                    wardrobe.schemes(*table).into_iter().min().unwrap_or(0),
                )
            })
            .collect();
        body.objdesc = wardrobe.read(|files| dressed(files, &worn));
    }
    drawer.turn_to(store);
    drawer.small(&body, 150.0, SIDE)
}

/// A person in the clothing tables `worn`, each in its color scheme, the later over the earlier.
fn dressed(files: &DatFiles, worn: &[(u32, u32)]) -> ObjDesc {
    let mut out = start::on(files, PERSON.0, 0, None, None, Some(PERSON.1)).objdesc;
    for (table, scheme) in worn {
        let Some(table) = files.clothing(*table) else {
            continue;
        };
        let mut sets = |set: DataId| -> Vec<DataId> {
            let all = files.palette_set(set.raw()).into_iter();
            all.map(DataId).collect()
        };
        build_obj_desc(&table, DataId(PERSON.0), *scheme, 0.0, &mut sets, &mut out);
    }
    out
}

/// Writes the two side by side, gray where there is none.
fn write(
    out: &Path,
    name: &str,
    left: Option<TextureData>,
    right: Option<TextureData>,
) -> Result<(), String> {
    if right.is_none() {
        println!("{name}: it doesn't load");
    }
    let row = SIDE as usize * 4;
    let mut rgba = vec![0xFF; row * 2 * SIDE as usize];
    for (n, picture) in [left, right].into_iter().enumerate() {
        let Some(picture) = picture.and_then(|p| p.levels.into_iter().next()) else {
            continue;
        };
        for (y, from) in picture.chunks_exact(row).enumerate() {
            let at = y * row * 2 + n * row;
            let to = rgba[at..at + row].as_chunks_mut::<4>().0.iter_mut();
            for (to, px) in to.zip(from.as_chunks::<4>().0) {
                *to = [px[2], px[1], px[0], 0xFF];
            }
        }
    }
    let path = out.join(format!("{}.png", name.replace(':', "-")));
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), SIDE * 2, SIDE);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&rgba).map_err(|e| e.to_string())?;
    println!("{}", path.display());
    Ok(())
}
