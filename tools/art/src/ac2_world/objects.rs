//! AC2's objects as looks a world's rows wear (`--objects FILE`, a world repository's
//! `land/objects.tsv`): each AC2 object the list names made once as an AC1 setup, as the land's
//! statics are made ([`statics::make_model`]), in a block of ids of its own at the top of the
//! creatures' band, so a weenie names the same setup whenever the land is built again. An object
//! is a drawable entity, or a template whose look names one (AC2's shop door, say, a door that
//! takes its user elsewhere). One whose look draws nothing but an effect (AC2's portals: a clear
//! mesh and their glow) is made a setup that plays the effect's particles and has nothing to
//! collide with ([`effects::particle_setup`]). `objects.tsv` beside the overlay says the setup
//! each object became.
//!
//! The list is one AC2 object a line, in hexadecimal, then a note; `#` starts a comment. The ids
//! follow the list's order, so a new object goes at its end.

use std::fmt::Write as _;

use auberean_world::place::PlaceRecords as _;
use auberean_world::records::WorldRecords;
use dereth_ac2_convert::source::Ac2;
use dereth_primitives::DataId;

use crate::ac2_world::art::{Ids, Pictures, Records};
use crate::ac2_world::{effects, statics};

/// The first low id of the block, past the creatures' twelve families.
pub const FIRST: u16 = 0xBF00;
/// The last low id of the block, the creatures' band's last.
pub const LAST: u16 = 0xBFFF;
// The block lies past the creatures' families, inside their band and below the land's own ids.
const _: () = assert!(
    FIRST as u32 >= crate::ac2_world::creatures::FAMILIES_END
        && FIRST <= LAST
        && (LAST as u32) < dereth_dat::bands::LAND
);

/// The table beside the overlay.
pub const TABLE: &str = "objects.tsv";

/// An entity whose object is a visual description: what AC2 draws.
const DRAWABLE: u32 = 0x4000_0001;
/// A class template, whose object is its script package or another class.
const CLASS: u32 = 0x4000_0002;
/// A template derived from another, whose object is its parent.
const DERIVED: u32 = 0x4000_0007;
/// The property naming the drawable entity a template is drawn as.
const LOOK: u32 = 0x4100_020B;

/// An object of the list: its id and its note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub object: u32,
    pub note: String,
}

/// The list's objects, in order.
///
/// # Errors
/// A line whose first field is not an id, or an object listed twice.
pub fn read_list(text: &str) -> Result<Vec<Listed>, String> {
    let mut out: Vec<Listed> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(2, '\t');
        let field = fields.next().unwrap_or("").trim();
        let object = u32::from_str_radix(field.trim_start_matches("0x"), 16)
            .map_err(|_| format!("line {}: {field:?} is not an AC2 object id", n + 1))?;
        if out.iter().any(|l| l.object == object) {
            return Err(format!("line {}: {object:08X} is listed twice", n + 1));
        }
        out.push(Listed {
            object,
            note: fields.next().unwrap_or("").trim().to_owned(),
        });
    }
    Ok(out)
}

/// The drawable entity `object` is drawn as: itself when it is one; else the look its chain of
/// templates names first, a derived template's own before its parent's.
fn drawn_as(wr: &WorldRecords, object: u32) -> Option<u32> {
    let mut did = object;
    for _ in 0..16 {
        let e = wr.entity(auberean_primitives::DataId(did))?;
        if e.kind == Some(DRAWABLE) {
            return Some(did);
        }
        let look =
            e.properties
                .iter()
                .flat_map(|c| c.iter())
                .find_map(|p| match (p.id, &p.value) {
                    (LOOK, auberean_assets::property::PropertyValue::DataFile(d)) => Some(d.0),
                    _ => None,
                });
        if let Some(look) = look {
            return Some(look);
        }
        match (e.kind, e.object) {
            (Some(DERIVED), Some(o)) => did = o,
            (Some(CLASS), Some(o)) if o >> 24 == 0x47 => did = o,
            _ => return None,
        }
    }
    None
}

/// One object of the list as made: the object, the drawable entity it is drawn as and the setup
/// made of it (or why none was made), and its note.
pub type MadeRow = (u32, Result<(u32, DataId), String>, String);

/// What the list's objects became, in the list's order.
pub struct Made {
    pub rows: Vec<MadeRow>,
}

impl Made {
    /// The table beside the overlay: each object, the drawable entity it is drawn as, the setup a
    /// weenie names, and its note; an object not made says why instead.
    #[must_use]
    pub fn table(&self) -> String {
        let mut s = String::from("ac2_object\tdrawn_as\tsetup\tnote\n");
        for (object, made, note) in &self.rows {
            let _ = match made {
                Ok((drawn, setup)) => {
                    writeln!(s, "{object:08X}\t{drawn:08X}\t{:08X}\t{note}", setup.0)
                }
                Err(why) => writeln!(s, "{object:08X}\t-\t-\tnot made: {why}"),
            };
        }
        s
    }

    /// How many were made.
    #[must_use]
    pub fn made(&self) -> usize {
        self.rows.iter().filter(|r| r.1.is_ok()).count()
    }
}

/// Make each of `list`'s objects into `out`, in its block of ids.
///
/// # Errors
/// A picture that will not read, or a record that will not encode.
pub fn make(
    wr: &WorldRecords,
    ac2: &Ac2,
    list: &[Listed],
    pictures: &mut Pictures,
    out: &mut Records,
    max_levels: usize,
) -> Result<Made, String> {
    let mut ids = Ids::block(FIRST, LAST);
    let mut shared = effects::Shared::default();
    let mut rows = Vec::with_capacity(list.len());
    for l in list {
        let made = match drawn_as(wr, l.object) {
            None => Err("names no look".to_owned()),
            Some(drawn) => {
                let mut m = statics::make_model(
                    wr, ac2, drawn, false, pictures, &mut ids, out, max_levels,
                )?;
                if matches!(m, Err(why) if why == statics::MOVES_BENDING) {
                    m = statics::make_frozen(wr, ac2, drawn, pictures, &mut ids, out, max_levels)?;
                }
                match m {
                    Ok(model) => Ok((
                        drawn,
                        statics::setup_for(&model, [1000, 1000, 1000], 0.0, &mut ids, out)?,
                    )),
                    // One that draws nothing may play an effect: its particles.
                    Err(why) if why == statics::DRAWS_NOTHING || why == statics::NO_MESH => {
                        effects::particle_setup(wr, ac2, drawn, &mut shared, &mut ids, out)?
                            .map(|setup| (drawn, setup))
                            .map_err(|not| format!("{why}, and {not}"))
                    }
                    Err(why) => Err(why.to_owned()),
                }
            }
        };
        rows.push((l.object, made, l.note.clone()));
    }
    Ok(Made { rows })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: AC2's objects as looks a world's rows wear)

    use super::*;

    /// The list reads an object a line with its note, in order, skipping comments and blank lines;
    /// an object listed twice or a line that names none is refused.
    #[test]
    fn the_list_reads_each_object_and_its_note_in_order_and_refuses_repeats() {
        let list =
            read_list("# a comment\n47001178\tthe shop door\n\n0x47001176\tanother door # why\n")
                .unwrap();
        assert_eq!(
            list,
            vec![
                Listed {
                    object: 0x4700_1178,
                    note: "the shop door".into()
                },
                Listed {
                    object: 0x4700_1176,
                    note: "another door".into()
                },
            ]
        );
        assert!(read_list("47001178\ta\n47001178\tb\n").is_err());
        assert!(read_list("a door\n").is_err());
    }

    /// AC2's portals draw a clear mesh and a glow. Listed, the quick exits' look is made a setup
    /// that plays the glow's particles from a part that draws nothing, with no light and nothing
    /// to collide with: not AC1's portal disk, and nothing to walk into.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the AC2 install: --features retail-dats"
    )]
    fn a_listed_portal_is_made_a_setup_that_plays_its_glow_alone() {
        use dereth_assets::hook::HookData;
        use dereth_assets::{Decode, GfxObj, PhysicsScript, Setup};
        let dir = auberean_dat::testing::require_target_install();
        let wr = statics::world_records(&dir).expect("the install");
        let ac2 = Ac2::open(&dir).expect("the install");
        let (mut pictures, mut out) = (Pictures::default(), Records::default());
        let list = read_list("47000297\tthe quick exit\n").unwrap();
        let made = make(&wr, &ac2, &list, &mut pictures, &mut out, 1).expect("made");
        for (object, row, _) in &made.rows {
            let (_, setup_id) = row
                .as_ref()
                .unwrap_or_else(|why| panic!("{object:08X}: {why}"));
            let setup = Setup::decode_payload(*setup_id, &out.0[setup_id]).expect("a setup");
            assert!(setup.lights.is_empty(), "{object:08X}");
            assert!(
                setup.cylspheres.is_empty() && setup.spheres.is_empty(),
                "{object:08X}"
            );
            for part in &setup.parts {
                let g = GfxObj::decode_payload(*part, &out.0[part]).expect("its part");
                assert!(g.polygons.is_empty() && g.physics_polygons.is_empty());
            }
            let script = setup.default_script_id;
            let ps = PhysicsScript::decode_payload(script, &out.0[&script]).expect("its script");
            assert!(
                ps.script_data
                    .iter()
                    .any(|st| matches!(st.hook.data, HookData::CreateParticle(_))),
                "{object:08X} plays its glow"
            );
        }
    }
}
